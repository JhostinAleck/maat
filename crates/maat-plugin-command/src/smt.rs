use std::path::{Path, PathBuf};
use std::time::Duration;

use maat_domain::{Assurance, Diagnostic, Location, Outcome, Scope, Severity};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde::Deserialize;

use crate::{Run, confined, diagnostic, execute, respond_with};

const DEFAULT_TIMEOUT_MS: u64 = 120_000;
const MODEL_CHARS: usize = 4000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Expect {
    #[default]
    Unsat,
    Sat,
}

impl Expect {
    const fn word(self) -> &'static str {
        match self {
            Self::Unsat => "unsat",
            Self::Sat => "sat",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    files: Vec<String>,
    #[serde(default)]
    solver: Option<Vec<String>>,
    #[serde(default)]
    expect: Expect,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Sat { model: String },
    Unsat,
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Transcript {
    pub answers: Vec<Answer>,
    pub errors: Vec<String>,
}

pub fn read_transcript(stdout: &str) -> Transcript {
    let mut answers = Vec::new();
    let mut errors = Vec::new();
    for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match line {
            "sat" => answers.push(Answer::Sat {
                model: String::new(),
            }),
            "unsat" => answers.push(Answer::Unsat),
            "unknown" => answers.push(Answer::Unknown),
            "unsupported" => errors.push("an unsupported command".to_owned()),
            _ if line.starts_with("(error") => errors.push(line.to_owned()),
            _ => {
                if let Some(Answer::Sat { model }) = answers.last_mut() {
                    if !model.is_empty() {
                        model.push('\n');
                    }
                    model.push_str(line);
                }
            }
        }
    }
    Transcript { answers, errors }
}

fn collect(root: &Path, rel: &str, out: &mut Vec<String>) {
    let Some(path) = confined(root, rel) else {
        out.push(rel.to_owned());
        return;
    };
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&path)
            .map_or_else(|_| Vec::new(), |d| d.flatten().map(|e| e.path()).collect());
        entries.sort();
        for entry in entries {
            let Ok(child) = entry.strip_prefix(root) else {
                continue;
            };
            let child = child.to_string_lossy().replace('\\', "/");
            if entry.is_dir() || entry.extension().is_some_and(|e| e == "smt2") {
                collect(root, &child, out);
            }
        }
    } else {
        out.push(rel.to_owned());
    }
}

fn located(severity: Severity, path: &str, message: String) -> Diagnostic {
    let mut d = diagnostic(severity, message);
    d.location = Some(Location {
        path: path.to_owned(),
        start: None,
        end: None,
    });
    d
}

fn check(
    root: &Path,
    solver: &[String],
    expect: Expect,
    timeout: Duration,
    file: &str,
) -> (Outcome, Vec<Diagnostic>) {
    if confined(root, file).is_none_or(|p| !p.is_file()) {
        return (
            Outcome::Error,
            vec![located(
                Severity::Error,
                file,
                format!("`{file}` is not a file inside the repository"),
            )],
        );
    }
    let mut command = solver.to_vec();
    command.push(file.to_owned());
    let run = Run {
        command: &command,
        cwd: root.to_path_buf(),
        env: Vec::new(),
        timeout,
    };
    let finished = match execute(&run) {
        Ok(f) => f,
        Err(message) => {
            return (
                Outcome::Error,
                vec![located(Severity::Error, file, message)],
            );
        }
    };
    let transcript = read_transcript(&finished.stdout);
    if !transcript.errors.is_empty() {
        return (
            Outcome::Error,
            transcript
                .errors
                .into_iter()
                .map(|e| located(Severity::Error, file, format!("the solver reported {e}")))
                .collect(),
        );
    }
    if transcript.answers.is_empty() {
        let mut d = located(
            Severity::Error,
            file,
            format!(
                "no (check-sat) result; the solver exited with {}",
                finished.code
            ),
        );
        d.help = Some(finished.tail);
        return (Outcome::Error, vec![d]);
    }
    let mut outcome = Outcome::Passed;
    let mut diagnostics = Vec::new();
    for (n, answer) in transcript.answers.iter().enumerate() {
        let index = n + 1;
        match (answer, expect) {
            (Answer::Unsat, Expect::Unsat) | (Answer::Sat { .. }, Expect::Sat) => {}
            (Answer::Unknown, _) => {
                if outcome == Outcome::Passed {
                    outcome = Outcome::Unknown;
                }
                diagnostics.push(located(
                    Severity::Warning,
                    file,
                    format!(
                        "check-sat #{index} returned unknown; expected {}",
                        expect.word()
                    ),
                ));
            }
            (Answer::Sat { model }, Expect::Unsat) => {
                outcome = Outcome::Failed;
                let mut d = located(
                    Severity::Error,
                    file,
                    format!(
                        "check-sat #{index} returned sat; expected unsat: the property does not hold"
                    ),
                );
                if !model.is_empty() {
                    d.help = Some(format!(
                        "counterexample:\n{}",
                        model.chars().take(MODEL_CHARS).collect::<String>()
                    ));
                }
                diagnostics.push(d);
            }
            (Answer::Unsat, Expect::Sat) => {
                outcome = Outcome::Failed;
                diagnostics.push(located(Severity::Error, file, format!("check-sat #{index} returned unsat; expected sat: the scenario is impossible")));
            }
        }
    }
    (outcome, diagnostics)
}

fn rank(outcome: Outcome) -> u8 {
    match outcome {
        Outcome::Failed => 4,
        Outcome::Error => 3,
        Outcome::Unknown => 2,
        Outcome::Passed => 1,
        Outcome::Skipped | Outcome::NotApplicable => 0,
    }
}

pub fn verify(request: &VerifyRequest) -> VerifyResponse {
    let fail = |message: String| {
        respond_with(
            Outcome::Error,
            Assurance::Proven,
            Scope::default(),
            vec![diagnostic(Severity::Error, message)],
        )
    };
    if request.protocol != PROTOCOL_VERSION {
        return fail(format!(
            "unsupported protocol {}; this plugin speaks {PROTOCOL_VERSION}",
            request.protocol
        ));
    }
    let config: Config = match serde_json::from_value(request.config.clone()) {
        Ok(c) => c,
        Err(e) => return fail(format!("invalid configuration for `{}`: {e}", request.rule)),
    };
    let root = Path::new(&request.root);
    let mut files = Vec::new();
    for entry in &config.files {
        collect(root, entry, &mut files);
    }
    if files.is_empty() {
        return fail("`files` names no .smt2 file".into());
    }
    let solver = config
        .solver
        .unwrap_or_else(|| vec!["z3".into(), "-smt2".into(), "-model".into()]);
    let timeout = Duration::from_millis(config.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS));
    let mut outcome = Outcome::Passed;
    let mut diagnostics = Vec::new();
    for file in &files {
        let (result, found) = check(root, &solver, config.expect, timeout, file);
        if rank(result) > rank(outcome) {
            outcome = result;
        }
        diagnostics.extend(found);
    }
    let scope = Scope {
        paths: files,
        assumptions: vec![format!(
            "each (check-sat) is expected to return {}",
            config.expect.word()
        )],
        ..Scope::default()
    };
    respond_with(outcome, Assurance::Proven, scope, diagnostics)
}
