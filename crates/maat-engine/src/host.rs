use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use maat_policy::PluginSpec;
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};

pub const DEFAULT_TIMEOUT_MS: u64 = 60_000;
const MAX_STDOUT: u64 = 16 * 1024 * 1024;
const MAX_STDERR: u64 = 64 * 1024;
const PASSTHROUGH_ENV: [&str; 8] = [
    "PATH",
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "LANG",
    "PATHEXT",
];

fn program(root: &Path, name: &str, maat_exe: Option<&Path>) -> std::path::PathBuf {
    if let Some(exe) = maat_exe.filter(|_| name == "maat") {
        return exe.to_path_buf();
    }
    if name.contains('/') || name.contains('\\') {
        root.join(name)
    } else {
        name.into()
    }
}

pub fn run_plugin(
    root: &Path,
    spec: &PluginSpec,
    request: &VerifyRequest,
    maat_exe: Option<&Path>,
) -> Result<VerifyResponse, String> {
    let (name, args) = spec
        .command
        .split_first()
        .ok_or("plugin command is empty")?;
    let input = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    let mut command = Command::new(program(root, name, maat_exe));
    command
        .args(args)
        .current_dir(root)
        .env_clear()
        .envs(
            PASSTHROUGH_ENV
                .iter()
                .filter_map(|k| std::env::var_os(k).map(|v| (k, v))),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start `{name}`: {e}"))?;

    let mut stdin = child.stdin.take().ok_or("plugin stdin unavailable")?;
    let writer = thread::spawn(move || stdin.write_all(&input));
    let stdout = child.stdout.take().ok_or("plugin stdout unavailable")?;
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        stdout
            .take(MAX_STDOUT + 1)
            .read_to_end(&mut buf)
            .map(|_| buf)
    });
    let stderr = child.stderr.take().ok_or("plugin stderr unavailable")?;
    let err_reader = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.take(MAX_STDERR).read_to_end(&mut buf);
        buf
    });

    let timeout = Duration::from_millis(spec.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("timed out after {} ms", timeout.as_millis()));
        }
        thread::sleep(Duration::from_millis(5));
    };

    let _ = writer.join();
    let stdout = reader
        .join()
        .map_err(|_| "plugin stdout reader panicked".to_owned())?
        .map_err(|e| e.to_string())?;
    let stderr = err_reader.join().unwrap_or_default();

    if !status.success() {
        let detail = String::from_utf8_lossy(&stderr).trim().to_owned();
        return Err(format!("exited with {status}: {detail}"));
    }
    if stdout.len() as u64 > MAX_STDOUT {
        return Err(format!("wrote more than {MAX_STDOUT} bytes to stdout"));
    }
    let response: VerifyResponse =
        serde_json::from_slice(&stdout).map_err(|e| format!("invalid response: {e}"))?;
    if response.protocol != PROTOCOL_VERSION {
        return Err(format!(
            "speaks protocol {}; expected {PROTOCOL_VERSION}",
            response.protocol
        ));
    }
    Ok(response)
}
