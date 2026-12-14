use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use maat_engine::domain::{GateId, RuleId};
use maat_engine::policy::{HookEvent, weakenings};
use maat_engine::protocol::VerifyRequest;
use maat_engine::trust::Verdict;
use maat_engine::{
    CheckReport, EvidenceSource, GateRequest, Selection, Workspace, current_subject, evaluate_gate,
    gate::base_policy, today,
};
use serde::Serialize;

use crate::{render, schema};

pub const EXIT_OK: u8 = 0;
pub const EXIT_FAILURE: u8 = 1;
pub const EXIT_BLOCK: u8 = 10;
pub const EXIT_REQUIRE_VERIFICATION: u8 = 11;
pub const EXIT_REQUIRE_APPROVAL: u8 = 12;

#[derive(Debug, Parser)]
#[command(
    name = "maat",
    version,
    about = "Engineering governance and verification engine"
)]
struct Cli {
    #[arg(
        short = 'C',
        long,
        global = true,
        help = "Run as if started in this directory"
    )]
    directory: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = Format::Human, global = true)]
    format: Format,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Format {
    Human,
    Json,
    Sarif,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(about = "Create .maat/maat.toml and ignore the evidence store")]
    Init {
        #[arg(long)]
        force: bool,
    },
    #[command(about = "Run verifications, store evidence and report the results")]
    Check {
        #[arg(long = "rule")]
        rules: Vec<String>,
    },
    #[command(
        about = "Explain a rule: where it comes from, where it applies and its latest result"
    )]
    Explain { rule: String },
    #[command(
        subcommand,
        about = "Run outer-loop routines: long verifications, findings and remediation"
    )]
    Routine(RoutineCommand),
    #[command(about = "List findings recorded by routines")]
    Findings {
        #[arg(long, value_parser = ["open", "escalated", "fixed", "all"], default_value = "open")]
        status: String,
    },
    #[command(about = "Serve the Model Context Protocol over stdio for agents")]
    Mcp,
    #[command(about = "Serve the read-only web UI on 127.0.0.1")]
    Ui {
        #[arg(long, default_value_t = 7357)]
        port: u16,
        #[arg(
            long,
            help = "Allow editing the repository policy from the UI (requests carry a per-session token)"
        )]
        edit: bool,
    },
    #[command(subcommand, about = "Analyze XState v5 JSON state machines")]
    Machine(MachineCommand),
    #[command(subcommand, about = "Navigate the feature map")]
    Feature(FeatureCommand),
    #[command(subcommand, about = "Run or install hooks")]
    Hook(HookCommand),
    #[command(subcommand, about = "Evaluate trust gates")]
    Gate(GateCommand),
    #[command(subcommand, about = "Inspect policies")]
    Policy(PolicyCommand),
    #[command(subcommand, hide = true)]
    Plugin(PluginCommand),
    #[command(subcommand, hide = true)]
    Sandbox(SandboxCommand),
    #[command(subcommand, about = "Manage the key that signs evidence")]
    Key(KeyCommand),
    #[command(about = "Print the JSON Schema of a MAAT document")]
    Schema {
        #[arg(value_parser = clap::builder::PossibleValuesParser::new(schema::NAMES))]
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum RoutineCommand {
    #[command(
        about = "Run a routine's rules, update the findings ledger and optionally dispatch or escalate"
    )]
    Run {
        routine: String,
        #[arg(
            long,
            help = "Send remediation tasks to the routine's dispatch and escalate commands"
        )]
        dispatch: bool,
        #[arg(
            long,
            help = "Skip the verifications when this exact code was already verified by the routine"
        )]
        skip_if_unchanged: bool,
    },
}

#[derive(Debug, Subcommand)]
enum MachineCommand {
    #[command(about = "Show states, transitions and structural problems")]
    Inspect { file: PathBuf },
    #[command(
        about = "Generate event sequences that cover every transition, for model-based tests"
    )]
    Paths { file: PathBuf },
    #[command(
        about = "Export the state graph as a TLA+ module and TLC configuration for model checking"
    )]
    Export {
        file: PathBuf,
        #[arg(
            long,
            default_value = ".",
            help = "Directory for <Module>.tla and <Module>.cfg"
        )]
        out: PathBuf,
        #[arg(long, help = "State pattern that must never be reached (repeatable)")]
        forbidden: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
enum FeatureCommand {
    #[command(about = "List features with their verification status")]
    List,
    #[command(about = "Show a feature: anchors, rules, evidence and problems")]
    Inspect { id: String },
}

#[derive(Debug, Subcommand)]
enum PluginCommand {
    #[command(
        about = "Run a bundled plugin: reads a VerifyRequest on stdin, writes a VerifyResponse"
    )]
    Exec {
        #[arg(value_parser = ["alloy", "architecture", "command", "conformance", "features", "lean", "machines", "smt"])]
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum KeyCommand {
    #[command(
        about = "Create a signing key (never commit it) and print the public key to trust in policy"
    )]
    Generate {
        #[arg(
            long,
            help = "Where to write the private key (default: ~/.config/maat/signing.key)"
        )]
        out: Option<PathBuf>,
        #[arg(long)]
        force: bool,
    },
    #[command(about = "Print the public key of the configured signing key")]
    Show,
}

#[derive(Debug, Subcommand)]
enum SandboxCommand {
    #[command(
        about = "Run a plugin command confined: Landlock and seccomp on Linux, an AppContainer on Windows"
    )]
    Exec {
        #[arg(long)]
        read: Vec<std::path::PathBuf>,
        #[arg(long)]
        write: Vec<std::path::PathBuf>,
        #[arg(long)]
        network: bool,
        #[arg(long)]
        required: bool,
        #[arg(last = true, required = true)]
        command: Vec<std::ffi::OsString>,
    },
}

#[derive(Debug, Subcommand)]
enum HookCommand {
    #[command(about = "Run the rules attached to a hook event")]
    Run {
        #[arg(value_parser = ["commit.before", "merge.before"])]
        event: String,
    },
    #[command(about = "Install a git pre-commit hook that runs commit.before")]
    Install {
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Subcommand)]
enum GateCommand {
    #[command(about = "Decide whether a gate allows the current code")]
    Evaluate {
        gate: String,
        #[arg(
            long,
            help = "Git revision to compare policies against, e.g. origin/main"
        )]
        base: Option<String>,
        #[arg(
            long,
            help = "A trusted reviewer approved policy changes (set by CI, never by agents)"
        )]
        policy_changes_approved: bool,
        #[arg(
            long,
            help = "A trusted reviewer approved changes to protected tests and verifier files (set by CI, never by agents)"
        )]
        verification_changes_approved: bool,
        #[arg(
            long,
            help = "Run the gate's verifications now and ignore stored evidence (use in CI)"
        )]
        fresh: bool,
    },
}

#[derive(Debug, Subcommand)]
enum PolicyCommand {
    #[command(about = "Show the effective policy and where each rule comes from")]
    Resolve,
    #[command(about = "List policy changes since a base revision that weaken governance")]
    Diff {
        #[arg(long)]
        base: String,
    },
    #[command(
        about = "Pin a shared policy package: print the `extends` entry with its commit and sha256"
    )]
    Pin {
        #[arg(long, help = "Git repository that holds the policy package")]
        git: String,
        #[arg(long, default_value = "HEAD", help = "Branch, tag or commit to pin")]
        rev: String,
        #[arg(long, help = "Path of the policy file inside the repository")]
        path: String,
    },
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

fn emit<T: Serialize>(format: Format, value: &T, human: impl FnOnce(&T) -> String) -> Result<()> {
    let text = match format {
        Format::Json => serde_json::to_string_pretty(value)? + "\n",
        Format::Human => human(value),
        Format::Sarif => {
            anyhow::bail!("--format sarif is only supported by `check` and `hook run`")
        }
    };
    std::io::stdout().lock().write_all(text.as_bytes())?;
    Ok(())
}

fn start_dir(cli: &Cli) -> Result<PathBuf> {
    match &cli.directory {
        Some(dir) => Ok(dir.clone()),
        None => std::env::current_dir().context("cannot read current directory"),
    }
}

fn run(cli: Cli) -> Result<u8> {
    let dir = start_dir(&cli)?;
    let format = cli.format;
    match cli.command {
        Command::Init { force } => {
            let written = maat_engine::init(&dir, force)?;
            let paths: Vec<String> = written.iter().map(|p| p.display().to_string()).collect();
            emit(format, &paths, |p| {
                p.iter().map(|l| ["wrote ", l, "\n"].concat()).collect()
            })?;
            Ok(EXIT_OK)
        }
        Command::Check { rules } => {
            let selection = if rules.is_empty() {
                Selection::All
            } else {
                Selection::Rules(
                    rules
                        .into_iter()
                        .map(RuleId::new)
                        .collect::<Result<_, _>>()?,
                )
            };
            run_check(&dir, &selection, format)
        }
        Command::Hook(HookCommand::Run { event }) => {
            let event = if event == "commit.before" {
                HookEvent::CommitBefore
            } else {
                HookEvent::MergeBefore
            };
            run_check(&dir, &Selection::Hook(event), format)
        }
        Command::Hook(HookCommand::Install { force }) => {
            let workspace = Workspace::discover(&dir)?;
            let path = maat_engine::install_hook(&workspace.root, force)?;
            emit(format, &path.display().to_string(), |p| {
                format!("installed {p}\n")
            })?;
            Ok(EXIT_OK)
        }
        Command::Gate(command) => run_gate_command(&dir, command, format),
        Command::Policy(command) => run_policy(&dir, command, format),
        Command::Explain { rule } => {
            let workspace = Workspace::discover(&dir)?;
            let policy = workspace.load_policy(today())?;
            let subject = current_subject(&workspace.root)?;
            let explanation =
                maat_engine::explain(&workspace, &policy, &subject, &RuleId::new(rule)?)?;
            emit(format, &explanation, render::explanation)?;
            Ok(EXIT_OK)
        }
        Command::Plugin(PluginCommand::Exec { name }) => run_bundled_plugin(&name),
        Command::Key(command) => run_key(command),
        Command::Sandbox(SandboxCommand::Exec {
            read,
            write,
            network,
            required,
            command,
        }) => crate::sandbox::exec(&read, &write, network, required, &command),
        Command::Feature(command) => run_feature(&dir, command, format),
        Command::Machine(command) => run_machine(&dir, &command, format),
        Command::Routine(RoutineCommand::Run {
            routine,
            dispatch,
            skip_if_unchanged,
        }) => run_routine(
            &dir,
            &routine,
            maat_engine::RunOptions {
                dispatch,
                skip_if_unchanged,
            },
            format,
        ),
        Command::Findings { status } => run_findings(&dir, &status, format),
        Command::Mcp => {
            maat_mcp::run_stdio(dir, std::env::current_exe().ok())?;
            Ok(EXIT_OK)
        }
        Command::Ui { port, edit } => {
            crate::ui::serve(&dir, port, edit)?;
            Ok(EXIT_OK)
        }
        Command::Schema { name } => {
            let schema =
                schema::by_name(&name).with_context(|| format!("unknown schema {name}"))?;
            emit(Format::Json, &schema, |_| String::new())?;
            Ok(EXIT_OK)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Approvals {
    policy: bool,
    verification: bool,
}

fn run_gate_command(dir: &Path, command: GateCommand, format: Format) -> Result<u8> {
    match command {
        GateCommand::Evaluate {
            gate,
            base,
            policy_changes_approved,
            verification_changes_approved,
            fresh,
        } => {
            let gate = GateId::new(gate)?;
            let approvals = Approvals {
                policy: policy_changes_approved,
                verification: verification_changes_approved,
            };
            run_gate(dir, &gate, base.as_deref(), approvals, fresh, format)
        }
    }
}

fn run_gate(
    dir: &Path,
    gate: &GateId,
    base: Option<&str>,
    approvals: Approvals,
    fresh: bool,
    format: Format,
) -> Result<u8> {
    let workspace = Workspace::discover(dir)?;
    let today = today();
    let policy = workspace.load_policy(today)?;
    let subject = current_subject(&workspace.root)?;
    let exe = std::env::current_exe().ok();
    let source = if fresh {
        EvidenceSource::Fresh {
            maat_exe: exe.as_deref(),
        }
    } else {
        EvidenceSource::Store
    };
    let request = GateRequest {
        gate,
        base,
        policy_changes_approved: approvals.policy,
        verification_changes_approved: approvals.verification,
        source,
    };
    let report = evaluate_gate(&workspace, &policy, &subject, &request, today)?;
    emit(format, &report, render::gate)?;
    Ok(exit_for_verdict(report.decision.verdict))
}

fn run_key(command: KeyCommand) -> Result<u8> {
    let mut out = std::io::stdout().lock();
    match command {
        KeyCommand::Generate { out: path, force } => {
            let path = path.unwrap_or_else(maat_engine::signing::default_key_file);
            let public = maat_engine::signing::generate(&path, force)?;
            writeln!(
                out,
                "wrote {}\ntrust it in policy:\n[signing]\ntrusted_keys = [\"{public}\"]",
                path.display()
            )?;
        }
        KeyCommand::Show => match maat_engine::signing::load_signer()? {
            Some(signer) => writeln!(out, "{}", signer.public())?,
            None => anyhow::bail!(
                "no signing key: set {} or run `maat key generate`",
                maat_engine::signing::KEY_ENV
            ),
        },
    }
    Ok(EXIT_OK)
}

fn run_policy(dir: &Path, command: PolicyCommand, format: Format) -> Result<u8> {
    if let PolicyCommand::Pin { git, rev, path } = &command {
        let pinned = maat_engine::packages::pin(git, rev, path)?;
        emit(format, &pinned, render::package)?;
        return Ok(EXIT_OK);
    }
    let workspace = Workspace::discover(dir)?;
    let today = today();
    let head = workspace.load_policy(today)?;
    match command {
        PolicyCommand::Resolve => {
            emit(format, &head, render::policy)?;
            Ok(EXIT_OK)
        }
        PolicyCommand::Diff { base } => {
            let found = base_policy(&workspace, &base, today)?
                .map_or_else(Vec::new, |b| weakenings(&b, &head));
            emit(format, &found, |f| render::weakenings(f))?;
            Ok(if found.is_empty() {
                EXIT_OK
            } else {
                EXIT_REQUIRE_APPROVAL
            })
        }
        PolicyCommand::Pin { .. } => Ok(EXIT_OK),
    }
}

fn run_routine(
    dir: &Path,
    routine: &str,
    options: maat_engine::RunOptions,
    format: Format,
) -> Result<u8> {
    let workspace = Workspace::discover(dir)?;
    let policy = workspace.load_policy(today())?;
    let subject = current_subject(&workspace.root)?;
    let routine = maat_engine::domain::RoutineId::new(routine)?;
    let exe = std::env::current_exe().ok();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let report = maat_engine::run_routine(
        &workspace,
        &policy,
        &routine,
        &subject,
        exe.as_deref(),
        now,
        options,
    )?;
    emit(format, &report, render::routine)?;
    Ok(if report.open + report.escalated == 0 {
        EXIT_OK
    } else {
        EXIT_BLOCK
    })
}

fn run_findings(dir: &Path, status: &str, format: Format) -> Result<u8> {
    use maat_engine::routines::Status;
    let workspace = Workspace::discover(dir)?;
    let ledger = maat_engine::load_ledger(&workspace)?;
    let wanted = |s: Status| {
        status == "all"
            || match s {
                Status::Open => status == "open",
                Status::Escalated => status == "escalated",
                Status::Fixed => status == "fixed",
            }
    };
    let findings: Vec<_> = ledger
        .findings
        .into_values()
        .filter(|f| wanted(f.status))
        .collect();
    emit(format, &findings, |f| render::findings(f))?;
    Ok(EXIT_OK)
}

fn run_machine(dir: &Path, command: &MachineCommand, format: Format) -> Result<u8> {
    let file = match command {
        MachineCommand::Inspect { file }
        | MachineCommand::Paths { file }
        | MachineCommand::Export { file, .. } => dir.join(file),
    };
    let text =
        std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let json: serde_json::Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", file.display()))?;
    match command {
        MachineCommand::Inspect { .. } => {
            let report =
                maat_engine::machine::analyze(&json, &maat_engine::machine::Properties::default());
            emit(format, &report, render::machine)?;
            Ok(if report.has_blocking() {
                EXIT_BLOCK
            } else if report.is_clean() {
                EXIT_OK
            } else {
                EXIT_REQUIRE_VERIFICATION
            })
        }
        MachineCommand::Paths { .. } => {
            let paths = maat_engine::machine::test_paths(&json).map_err(|e| anyhow::anyhow!(e))?;
            emit(format, &paths, |p| render::test_paths(p))?;
            Ok(EXIT_OK)
        }
        MachineCommand::Export { out, forbidden, .. } => {
            let props = maat_engine::machine::Properties {
                forbidden: forbidden.clone(),
                ..maat_engine::machine::Properties::default()
            };
            let export =
                maat_engine::machine::to_tla(&json, &props).map_err(|e| anyhow::anyhow!(e))?;
            let out = dir.join(out);
            std::fs::create_dir_all(&out)?;
            std::fs::write(out.join(format!("{}.tla", export.module)), &export.spec)?;
            std::fs::write(out.join(format!("{}.cfg", export.module)), &export.config)?;
            emit(format, &export, |e| {
                format!(
                    "wrote {m}.tla and {m}.cfg: {} states, {} transitions\nrun: java -cp tla2tools.jar tlc2.TLC -config {m}.cfg {m}.tla\n",
                    e.states,
                    e.transitions,
                    m = e.module
                )
            })?;
            Ok(EXIT_OK)
        }
    }
}

fn run_feature(dir: &Path, command: FeatureCommand, format: Format) -> Result<u8> {
    let workspace = Workspace::discover(dir)?;
    let policy = workspace.load_policy(today())?;
    let subject = current_subject(&workspace.root)?;
    let report = maat_engine::feature_map(&workspace, &policy, &subject)?;
    match command {
        FeatureCommand::List => {
            emit(format, &report, render::feature_map)?;
            Ok(EXIT_OK)
        }
        FeatureCommand::Inspect { id } => {
            let id = maat_engine::domain::FeatureId::new(id)?;
            let feature = report
                .features
                .iter()
                .find(|f| f.feature.id == id)
                .with_context(|| format!("unknown feature `{id}`"))?;
            emit(format, feature, render::feature)?;
            Ok(EXIT_OK)
        }
    }
}

fn run_bundled_plugin(name: &str) -> Result<u8> {
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
    let request: VerifyRequest = serde_json::from_str(&input).context("invalid VerifyRequest")?;
    let response = match name {
        "features" => maat_engine::feature::verify(&request),
        "command" => maat_plugin_command::verify(&request),
        "conformance" => maat_plugin_command::conformance::verify(&request),
        "smt" => maat_plugin_command::smt::verify(&request),
        "lean" => maat_plugin_command::lean::verify(&request),
        "alloy" => maat_plugin_command::alloy::verify(&request),
        "machines" => maat_engine::machine::verify(&request),
        _ => maat_plugin_architecture::verify(&request),
    };
    std::io::stdout()
        .lock()
        .write_all(&serde_json::to_vec(&response)?)?;
    Ok(EXIT_OK)
}

fn run_check(dir: &Path, selection: &Selection, format: Format) -> Result<u8> {
    let workspace = Workspace::discover(dir)?;
    let policy = workspace.load_policy(today())?;
    let subject = current_subject(&workspace.root)?;
    let exe = std::env::current_exe().ok();
    let report = maat_engine::check(&workspace, &policy, &subject, selection, exe.as_deref())?;
    if matches!(format, Format::Sarif) {
        let sarif = maat_engine::to_sarif(&report, env!("CARGO_PKG_VERSION"));
        std::io::stdout()
            .lock()
            .write_all((serde_json::to_string_pretty(&sarif)? + "\n").as_bytes())?;
    } else {
        emit(format, &report, render::check)?;
    }
    Ok(exit_for_check(&report))
}

pub fn exit_for_check(report: &CheckReport) -> u8 {
    let mandatory: Vec<_> = report.mandatory().collect();
    if mandatory
        .iter()
        .any(|r| r.evidence.outcome == maat_engine::domain::Outcome::Failed)
    {
        EXIT_BLOCK
    } else if mandatory.iter().all(|r| r.evidence.outcome.is_satisfying()) {
        EXIT_OK
    } else {
        EXIT_REQUIRE_VERIFICATION
    }
}

pub const fn exit_for_verdict(verdict: Verdict) -> u8 {
    match verdict {
        Verdict::Allow => EXIT_OK,
        Verdict::Block => EXIT_BLOCK,
        Verdict::RequireVerification => EXIT_REQUIRE_VERIFICATION,
        Verdict::RequireApproval => EXIT_REQUIRE_APPROVAL,
    }
}
