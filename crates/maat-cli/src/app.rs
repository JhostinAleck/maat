use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use maat_domain::{Digest, Evidence, Subject};
use maat_trust::{Decision, GateSpec, RequirementStatus, Verdict, evaluate};

use crate::schema;

pub const EXIT_ALLOW: u8 = 0;
pub const EXIT_FAILURE: u8 = 1;
pub const EXIT_BLOCK: u8 = 10;
pub const EXIT_REQUIRE_VERIFICATION: u8 = 11;

#[derive(Debug, Parser)]
#[command(
    name = "maat",
    version,
    about = "Engineering governance and verification engine"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(subcommand, about = "Evaluate trust gates")]
    Gate(GateCommand),
    #[command(about = "Print the JSON Schema of a MAAT document")]
    Schema {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(schema::NAMES))]
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum GateCommand {
    #[command(about = "Decide whether a gate allows an operation, given evidence")]
    Evaluate {
        #[arg(long, help = "Gate definition (JSON)")]
        gate: PathBuf,
        #[arg(
            long,
            conflicts_with = "subject_tree",
            required_unless_present = "subject_tree"
        )]
        subject_commit: Option<String>,
        #[arg(long)]
        subject_tree: Option<String>,
        #[arg(long, num_args = 0.., help = "Evidence documents (JSON)")]
        evidence: Vec<PathBuf>,
        #[arg(long, value_enum, default_value_t = Format::Human)]
        format: Format,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Format {
    Human,
    Json,
}

pub fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            let _ = writeln!(std::io::stderr(), "error: {err:#}");
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

fn run(cli: Cli) -> Result<u8> {
    match cli.command {
        Command::Schema { name } => {
            let schema =
                schema::by_name(&name).with_context(|| format!("unknown schema {name}"))?;
            emit(&serde_json::to_string_pretty(&schema)?)?;
            Ok(EXIT_ALLOW)
        }
        Command::Gate(GateCommand::Evaluate {
            gate,
            subject_commit,
            subject_tree,
            evidence,
            format,
        }) => {
            let gate: GateSpec = read_json(&gate)?;
            let subject = parse_subject(subject_commit, subject_tree)?;
            let evidence = evidence
                .iter()
                .map(|p| read_json::<Evidence>(p))
                .collect::<Result<Vec<_>>>()?;
            let decision = evaluate(&gate, &subject, &evidence);
            let rendered = match format {
                Format::Json => serde_json::to_string_pretty(&decision)?,
                Format::Human => render_human(&decision),
            };
            emit(&rendered)?;
            Ok(exit_code(decision.verdict))
        }
    }
}

pub const fn exit_code(verdict: Verdict) -> u8 {
    match verdict {
        Verdict::Allow => EXIT_ALLOW,
        Verdict::Block => EXIT_BLOCK,
        Verdict::RequireVerification => EXIT_REQUIRE_VERIFICATION,
    }
}

fn parse_subject(commit: Option<String>, tree: Option<String>) -> Result<Subject> {
    match (commit, tree) {
        (Some(sha), None) => {
            let valid = matches!(sha.len(), 40 | 64)
                && sha
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            if !valid {
                bail!("--subject-commit must be a full lowercase commit hash");
            }
            Ok(Subject::GitCommit { sha })
        }
        (None, Some(digest)) => Ok(Subject::WorkingTree {
            digest: Digest::new(digest)?,
        }),
        (Some(_), Some(_)) | (None, None) => {
            bail!("exactly one of --subject-commit or --subject-tree is required")
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

fn emit(text: &str) -> Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{text}")?;
    Ok(())
}

pub fn render_human(decision: &Decision) -> String {
    let mut out = String::new();
    let verdict = match decision.verdict {
        Verdict::Allow => "ALLOW",
        Verdict::Block => "BLOCK",
        Verdict::RequireVerification => "REQUIRE VERIFICATION",
    };
    let _ = writeln!(out, "gate {}: {verdict}", decision.gate);
    for result in &decision.results {
        let status = match &result.status {
            RequirementStatus::Satisfied { .. } => "satisfied",
            RequirementStatus::Violated { .. } => "violated",
            RequirementStatus::Untrusted { .. } => {
                "untrusted (non-deterministic evidence not accepted)"
            }
            RequirementStatus::Inconclusive { .. } => "inconclusive",
            RequirementStatus::Missing => "missing evidence",
        };
        let level = match result.requirement {
            maat_domain::Requirement::Mandatory => "mandatory",
            maat_domain::Requirement::Recommended => "recommended",
        };
        let _ = writeln!(out, "  {} [{level}]: {status}", result.rule);
    }
    for id in &decision.rejected_evidence {
        let _ = writeln!(out, "  rejected invalid evidence {id}");
    }
    out
}
