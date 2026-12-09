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
pub const BASE_ENV: [&str; 25] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "USERPROFILE",
    "USERNAME",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "TEMP",
    "TMP",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
];

pub fn plugin_env(
    spec: &PluginSpec,
    lookup: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Vec<(String, std::ffi::OsString)> {
    let mut names: Vec<&str> = BASE_ENV
        .iter()
        .copied()
        .chain(spec.env.iter().map(String::as_str))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .filter_map(|name| lookup(name).map(|value| (name.to_owned(), value)))
        .collect()
}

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
        .envs(plugin_env(spec, |name| std::env::var_os(name)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_receive_base_and_declared_variables_only() {
        let spec = PluginSpec {
            command: vec!["x".into()],
            timeout_ms: None,
            env: vec!["CARGO_HOME".into(), "PATH".into()],
        };
        let present = [
            "PATH",
            "PROGRAMFILES(X86)",
            "CARGO_HOME",
            "AWS_SECRET_ACCESS_KEY",
            "GITHUB_TOKEN",
        ];
        let env = plugin_env(&spec, |name| {
            present.contains(&name).then(|| name.to_lowercase().into())
        });
        let names: Vec<&str> = env.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["CARGO_HOME", "PATH", "PROGRAMFILES(X86)"]);
    }
}
