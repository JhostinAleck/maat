pub mod alloy;
pub mod conformance;
pub mod lean;
pub mod otlp;
pub mod smt;

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use maat_domain::{Assurance, Diagnostic, Outcome, Scope, Severity};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde::Deserialize;

const DEFAULT_TIMEOUT_MS: u64 = 600_000;
const TAIL_LINES: usize = 40;
const MAX_CAPTURE: u64 = 4 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    run: Vec<String>,
    #[serde(default)]
    env: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

pub fn diagnostic(severity: Severity, message: String) -> Diagnostic {
    Diagnostic {
        severity,
        message,
        location: None,
        help: None,
        fingerprint: None,
    }
}

pub fn respond_with(
    outcome: Outcome,
    assurance: Assurance,
    scope: Scope,
    diagnostics: Vec<Diagnostic>,
) -> VerifyResponse {
    VerifyResponse {
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: None,
        outcome,
        assurance,
        scope,
        diagnostics,
    }
}

fn respond(outcome: Outcome, scope: Scope, diagnostics: Vec<Diagnostic>) -> VerifyResponse {
    VerifyResponse {
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: None,
        outcome,
        assurance: Assurance::Tested,
        scope,
        diagnostics,
    }
}

fn error(message: String) -> VerifyResponse {
    respond(
        Outcome::Error,
        Scope::default(),
        vec![diagnostic(Severity::Error, message)],
    )
}

fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for component in Path::new(rel).components() {
        match component {
            Component::Normal(p) => path.push(p),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(path)
}

#[cfg(windows)]
fn resolve(program: &str) -> PathBuf {
    if Path::new(program).extension().is_some() || program.contains(['/', '\\']) {
        return program.into();
    }
    let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let dirs = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&dirs)
        .flat_map(|dir| {
            exts.split(';')
                .map(move |ext| dir.join(format!("{program}{ext}")))
        })
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| program.into())
}

#[cfg(not(windows))]
fn resolve(program: &str) -> PathBuf {
    program.into()
}

fn capture(stream: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stream.take(MAX_CAPTURE).read_to_end(&mut buf);
        buf
    })
}

fn tail(stdout: &[u8], stderr: &[u8]) -> String {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(stdout),
        String::from_utf8_lossy(stderr)
    );
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}

#[derive(Debug)]
pub struct Run<'a> {
    pub command: &'a [String],
    pub cwd: PathBuf,
    pub env: Vec<(String, std::ffi::OsString)>,
    pub timeout: Duration,
}

#[derive(Debug)]
pub struct Finished {
    pub success: bool,
    pub code: String,
    pub tail: String,
    pub stdout: String,
}

pub fn execute(run: &Run<'_>) -> Result<Finished, String> {
    let (program, args) = run
        .command
        .split_first()
        .ok_or("`run` must name a command")?;
    let shown = run.command.join(" ");
    let mut child = Command::new(resolve(program))
        .args(args)
        .current_dir(&run.cwd)
        .envs(run.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start `{shown}`: {e}"))?;
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        return Err("command output unavailable".into());
    };
    let (out, err) = (capture(out), capture(err));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > run.timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "`{shown}` timed out after {} ms",
                    run.timeout.as_millis()
                ));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("cannot wait for `{shown}`: {e}")),
        }
    };
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    let code = status
        .code()
        .map_or_else(|| "a signal".to_owned(), |c| format!("code {c}"));
    Ok(Finished {
        success: status.success(),
        code,
        tail: tail(&stdout, &stderr),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
    })
}

pub fn failure(command: &[String], finished: &Finished) -> Diagnostic {
    let mut d = diagnostic(
        Severity::Error,
        format!("`{}` exited with {}", command.join(" "), finished.code),
    );
    if !finished.tail.is_empty() {
        d.help = Some(format!("last output lines:\n{}", finished.tail));
    }
    d
}

pub fn confined(root: &Path, rel: &str) -> Option<PathBuf> {
    inside(root, rel)
}

pub fn verify(request: &VerifyRequest) -> VerifyResponse {
    if request.protocol != PROTOCOL_VERSION {
        return error(format!(
            "unsupported protocol {}; this plugin speaks {PROTOCOL_VERSION}",
            request.protocol
        ));
    }
    let config: Config = match serde_json::from_value(request.config.clone()) {
        Ok(c) => c,
        Err(e) => return error(format!("invalid configuration for `{}`: {e}", request.rule)),
    };
    let root = Path::new(&request.root);
    let cwd_rel = config.cwd.as_deref().unwrap_or(".");
    let Some(cwd) = inside(root, cwd_rel) else {
        return error(format!("`cwd` {cwd_rel:?} must stay inside the repository"));
    };
    let scope = Scope {
        paths: vec![cwd_rel.to_owned()],
        ..Scope::default()
    };
    let run = Run {
        command: &config.run,
        cwd,
        env: config
            .env
            .iter()
            .map(|(k, v)| (k.clone(), std::ffi::OsString::from(v)))
            .chain(
                std::env::current_exe()
                    .ok()
                    .map(|exe| ("MAAT_BIN".to_owned(), exe.into_os_string())),
            )
            .collect(),
        timeout: Duration::from_millis(config.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS)),
    };
    match execute(&run) {
        Ok(finished) if finished.success => respond(Outcome::Passed, scope, Vec::new()),
        Ok(finished) => respond(
            Outcome::Failed,
            scope,
            vec![failure(&config.run, &finished)],
        ),
        Err(message) => error(message),
    }
}
