use std::path::{Path, PathBuf};
use std::time::Duration;

use maat_domain::{Assurance, Diagnostic, Location, Outcome, Scope, Severity};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde::Deserialize;

use crate::{Run, confined, diagnostic, execute, respond_with};

const DEFAULT_TIMEOUT_MS: u64 = 900_000;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    allow_axioms: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LeanOutput {
    pub errors: Vec<String>,
    pub sorries: Vec<String>,
}

pub fn read_output(text: &str) -> LeanOutput {
    let mut out = LeanOutput::default();
    for line in text.lines().map(str::trim) {
        if line.contains("declaration uses") && line.contains("sorry") {
            out.sorries.push(line.to_owned());
        } else if line.contains(": error:") || line.starts_with("error:") {
            out.errors.push(line.to_owned());
        }
    }
    out
}

fn code(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut depth = 0usize;
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek().copied()) {
            ('/', Some('-')) => {
                chars.next();
                depth += 1;
            }
            ('-', Some('/')) if depth > 0 => {
                chars.next();
                depth -= 1;
            }
            ('-', Some('-')) if depth == 0 => {
                for skipped in chars.by_ref() {
                    if skipped == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            _ if depth > 0 => {}
            _ => out.push(c),
        }
    }
    out
}

pub fn sorries(source: &str) -> usize {
    code(source)
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '\''))
        .filter(|word| *word == "sorry")
        .count()
}

pub fn axioms(source: &str) -> Vec<String> {
    source
        .lines()
        .map(str::trim_start)
        .filter(|l| l.starts_with("axiom ") || l.starts_with("private axiom "))
        .map(|l| l.split_whitespace().take(3).collect::<Vec<_>>().join(" "))
        .collect()
}

fn lean_files(root: &Path, rel: &str, out: &mut Vec<String>) {
    let Some(path) = confined(root, rel) else {
        out.push(rel.to_owned());
        return;
    };
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&path)
            .map_or_else(|_| Vec::new(), |d| d.flatten().map(|e| e.path()).collect());
        entries.sort();
        for entry in entries {
            let hidden = entry
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            let Ok(child) = entry.strip_prefix(root) else {
                continue;
            };
            let child = child.to_string_lossy().replace('\\', "/");
            if entry.is_dir() && !hidden {
                lean_files(root, &child, out);
            } else if entry.extension().is_some_and(|e| e == "lean") {
                out.push(child);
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

fn judge(
    scope_path: &str,
    text: &str,
    finished_ok: bool,
    code: &str,
) -> (Outcome, Vec<Diagnostic>) {
    let output = read_output(text);
    let mut diagnostics: Vec<Diagnostic> = output
        .errors
        .iter()
        .map(|e| at(scope_path, Severity::Error, e.clone()))
        .collect();
    diagnostics.extend(output.sorries.iter().map(|s| {
        let mut d = at(
            scope_path,
            Severity::Error,
            format!("unfinished proof: {s}"),
        );
        d.help = Some(
            "`sorry` makes Lean accept a statement without a proof; replace it with one.".into(),
        );
        d
    }));
    if !finished_ok && diagnostics.is_empty() {
        diagnostics.push(at(
            scope_path,
            Severity::Error,
            format!("Lean exited with {code}"),
        ));
    }
    let outcome = if diagnostics.is_empty() {
        Outcome::Passed
    } else {
        Outcome::Failed
    };
    (outcome, diagnostics)
}

fn source_findings(root: &Path, sources: &[String], allow_axioms: bool) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for file in sources {
        match confined(root, file).map(std::fs::read_to_string) {
            Some(Ok(text)) => {
                if sorries(&text) > 0 {
                    let mut d = at(
                        file,
                        Severity::Error,
                        format!(
                            "`{file}` contains `sorry`: a statement is accepted without a proof"
                        ),
                    );
                    d.help = Some("Replace every `sorry` with a proof.".into());
                    diagnostics.push(d);
                }
                if allow_axioms {
                    continue;
                }
                diagnostics.extend(axioms(&text).into_iter().map(|a| {
                    let mut d = at(file, Severity::Error, format!("`{a}` assumes a statement instead of proving it"));
                    d.help = Some("Prove it as a theorem, or set allow_axioms = true if the assumption is intended.".into());
                    d
                }));
            }
            Some(Err(_)) | None => diagnostics.push(at(
                file,
                Severity::Error,
                format!("`{file}` is not a readable file inside the repository"),
            )),
        }
    }
    diagnostics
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
    let timeout = Duration::from_millis(config.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS));
    let mut sources = Vec::new();
    let mut jobs: Vec<(String, Vec<String>, PathBuf)> = Vec::new();
    match (&config.project, config.files.is_empty()) {
        (Some(project), true) => {
            let Some(dir) = confined(root, project).filter(|d| d.is_dir()) else {
                return fail(format!(
                    "`project` {project:?} must be a directory inside the repository"
                ));
            };
            lean_files(root, project, &mut sources);
            jobs.push((project.clone(), vec!["lake".into(), "build".into()], dir));
        }
        (None, false) => {
            for entry in &config.files {
                lean_files(root, entry, &mut sources);
            }
            for file in &sources {
                jobs.push((
                    file.clone(),
                    vec!["lean".into(), file.clone()],
                    root.to_path_buf(),
                ));
            }
        }
        (Some(_), false) | (None, true) => {
            return fail("set exactly one of `files` (Lean files or directories) or `project` (a Lake project)".into());
        }
    }
    if sources.is_empty() {
        return fail("no .lean file to check".into());
    }
    let mut diagnostics = source_findings(root, &sources, config.allow_axioms);
    let mut outcome = if diagnostics.is_empty() {
        Outcome::Passed
    } else {
        Outcome::Failed
    };
    for (label, command, cwd) in &jobs {
        let run = Run {
            command,
            cwd: cwd.clone(),
            env: Vec::new(),
            timeout,
        };
        match execute(&run) {
            Ok(finished) => {
                let text = format!("{}\n{}", finished.stdout, finished.tail);
                let (result, found) = judge(label, &text, finished.success, &finished.code);
                if result == Outcome::Failed {
                    outcome = Outcome::Failed;
                }
                diagnostics.extend(found);
            }
            Err(message) => return fail(message),
        }
    }
    diagnostics.dedup_by(|a, b| a.message == b.message);
    let scope = Scope {
        paths: sources,
        assumptions: vec!["Lean's kernel and the declared imports are trusted".into()],
        ..Scope::default()
    };
    respond_with(outcome, Assurance::Proven, scope, diagnostics)
}
