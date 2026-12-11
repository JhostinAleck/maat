use std::path::{Path, PathBuf};
use std::time::Duration;

use maat_domain::{Assurance, Diagnostic, Location, Outcome, Scope, Severity};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde::Deserialize;
use serde_json::Value;

use crate::{Run, confined, diagnostic, execute, respond_with};

const DEFAULT_TIMEOUT_MS: u64 = 600_000;
const INSTANCE_CHARS: usize = 4000;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    files: Vec<String>,
    command: Vec<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Verdict {
    pub command: String,
    pub holds: bool,
    pub message: String,
    pub instance: Option<String>,
}

pub fn read_receipt(receipt: &Value) -> Vec<Verdict> {
    let Some(commands) = receipt.get("commands").and_then(Value::as_object) else {
        return Vec::new();
    };
    commands
        .iter()
        .map(|(label, c)| {
            let check = c.get("type").and_then(Value::as_str) == Some("check");
            let solutions = c.get("solution").and_then(Value::as_array).map_or(0, Vec::len);
            let expects = c.get("expects").and_then(Value::as_i64).unwrap_or(-1);
            let found = solutions > 0;
            let (holds, message) = match (check, found, expects) {
                (true, false, _) => (true, format!("check `{label}`: no counterexample within the scope")),
                (true, true, _) => (false, format!("check `{label}` found a counterexample: the assertion does not hold within the scope")),
                (false, true, 0) => (false, format!("run `{label}` found an instance, but the model expects none")),
                (false, false, 0) => (true, format!("run `{label}`: no instance, as expected")),
                (false, true, _) => (true, format!("run `{label}`: an instance exists")),
                (false, false, _) => (false, format!("run `{label}` found no instance: the scenario is impossible within the scope")),
            };
            let instance = found.then(|| {
                let text = c.get("solution").map_or_else(String::new, Value::to_string);
                text.chars().take(INSTANCE_CHARS).collect()
            });
            Verdict { command: label.clone(), holds, message, instance }
        })
        .collect()
}

fn model_files(root: &Path, rel: &str, out: &mut Vec<String>) {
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
            if entry.is_dir() || entry.extension().is_some_and(|e| e == "als") {
                model_files(root, &child, out);
            }
        }
    } else {
        out.push(rel.to_owned());
    }
}

fn at(path: &str, severity: Severity, message: String) -> Diagnostic {
    let mut d = diagnostic(severity, message);
    d.location = Some(Location {
        path: path.to_owned(),
        start: None,
        end: None,
    });
    d
}

fn scratch() -> std::io::Result<PathBuf> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("maat-alloy-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn check(
    root: &Path,
    config: &Config,
    timeout: Duration,
    file: &str,
) -> (Outcome, Vec<Diagnostic>) {
    if confined(root, file).is_none_or(|p| !p.is_file()) {
        return (
            Outcome::Error,
            vec![at(
                file,
                Severity::Error,
                format!("`{file}` is not a file inside the repository"),
            )],
        );
    }
    let out = match scratch() {
        Ok(dir) => dir,
        Err(e) => {
            return (
                Outcome::Error,
                vec![at(
                    file,
                    Severity::Error,
                    format!("cannot create an output directory: {e}"),
                )],
            );
        }
    };
    let mut command = config.command.clone();
    command.extend([
        "exec".into(),
        "-q".into(),
        "-f".into(),
        "-o".into(),
        out.display().to_string(),
        file.to_owned(),
    ]);
    let run = Run {
        command: &command,
        cwd: root.to_path_buf(),
        env: Vec::new(),
        timeout,
    };
    let finished = execute(&run);
    let receipt = std::fs::read(out.join("receipt.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let _ = std::fs::remove_dir_all(&out);
    let finished = match finished {
        Ok(f) => f,
        Err(message) => return (Outcome::Error, vec![at(file, Severity::Error, message)]),
    };
    let verdicts = receipt.map_or_else(Vec::new, |r| read_receipt(&r));
    if verdicts.is_empty() {
        let mut d = at(
            file,
            Severity::Error,
            format!("Alloy produced no results (exited with {})", finished.code),
        );
        d.help = Some(finished.tail);
        return (Outcome::Error, vec![d]);
    }
    let mut outcome = Outcome::Passed;
    let diagnostics = verdicts
        .into_iter()
        .map(|v| {
            if v.holds {
                at(file, Severity::Note, v.message)
            } else {
                outcome = Outcome::Failed;
                let mut d = at(file, Severity::Error, v.message);
                d.help = v.instance.map(|i| format!("instance:\n{i}"));
                d
            }
        })
        .collect();
    (outcome, diagnostics)
}

pub fn verify(request: &VerifyRequest) -> VerifyResponse {
    let fail = |message: String| {
        respond_with(
            Outcome::Error,
            Assurance::BoundedChecked,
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
    if config.command.is_empty() {
        return fail("`command` must start Alloy's command line, e.g. [\"java\", \"-jar\", \"/opt/alloy.jar\"]".into());
    }
    let root = Path::new(&request.root);
    let mut files = Vec::new();
    for entry in &config.files {
        model_files(root, entry, &mut files);
    }
    if files.is_empty() {
        return fail("`files` names no .als model".into());
    }
    let timeout = Duration::from_millis(config.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS));
    let mut outcome = Outcome::Passed;
    let mut diagnostics = Vec::new();
    for file in &files {
        let (result, found) = check(root, &config, timeout, file);
        outcome = match (outcome, result) {
            (Outcome::Failed, _) | (_, Outcome::Failed) => Outcome::Failed,
            (Outcome::Error, _) | (_, Outcome::Error) => Outcome::Error,
            (current, _) => current,
        };
        diagnostics.extend(found);
    }
    let scope = Scope {
        paths: files,
        assumptions: vec!["Alloy checks every command only up to its declared scope".into()],
        ..Scope::default()
    };
    respond_with(outcome, Assurance::BoundedChecked, scope, diagnostics)
}
