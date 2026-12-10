use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use maat_policy::PluginSpec;
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};

use crate::sandbox::{self, Launch, UNAVAILABLE_MARKER};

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

struct PrivateTmp(PathBuf);

impl PrivateTmp {
    fn create() -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "maat-plugin-{}-{}-{nanos}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for PrivateTmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn prepare(
    root: &Path,
    spec: &PluginSpec,
    name: &str,
    args: &[String],
    maat_exe: Option<&Path>,
    tmp: &PrivateTmp,
) -> Result<(Command, Option<String>), String> {
    let named = program(root, name, maat_exe);
    let target = if cfg!(unix) {
        std::fs::canonicalize(&named).unwrap_or(named)
    } else {
        named
    };
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let exe = maat_exe.filter(|_| name == "maat");
    let confinement = sandbox::confinement(spec, root, exe, &tmp.0, home.as_deref());
    let launch = sandbox::launch(
        sandbox::platform(),
        spec.isolation,
        &confinement,
        &target,
        args,
        maat_exe,
    );
    let (mut command, assumption) = match launch {
        Launch::Direct { assumption } => {
            let mut command = Command::new(&target);
            command.args(args);
            (command, assumption)
        }
        Launch::Wrapped { program, args } => {
            let mut command = Command::new(program);
            command.args(args);
            (command, None)
        }
        Launch::Unavailable(message) => return Err(message),
    };
    command
        .current_dir(root)
        .env_clear()
        .envs(plugin_env(spec, |name| std::env::var_os(name)))
        .env("TMPDIR", &tmp.0)
        .env("TMP", &tmp.0)
        .env("TEMP", &tmp.0);
    Ok((command, assumption))
}

pub const WASM_ASSUMPTION: &str = "the plugin ran as WebAssembly with read-only access to the repository and no network, environment or other files";
const FUEL_PER_MS: u64 = 250_000;

fn run_wasm(
    root: &Path,
    spec: &PluginSpec,
    module: &str,
    request: &VerifyRequest,
) -> Result<VerifyResponse, String> {
    let inside = Path::new(module).components().all(|c| {
        matches!(
            c,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    });
    if !inside {
        return Err(format!(
            "WebAssembly module `{module}` must be inside the repository"
        ));
    }
    let mut guest = request.clone();
    maat_wasm::GUEST_ROOT.clone_into(&mut guest.root);
    let input = serde_json::to_vec(&guest).map_err(|e| e.to_string())?;
    let fuel = spec
        .timeout_ms
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .saturating_mul(FUEL_PER_MS);
    let finished = maat_wasm::run(&root.join(module), root, &input, fuel)?;
    if finished.exit_code != 0 {
        let detail = String::from_utf8_lossy(&finished.stderr).trim().to_owned();
        return Err(format!("exited with code {}: {detail}", finished.exit_code));
    }
    let mut response: VerifyResponse =
        serde_json::from_slice(&finished.stdout).map_err(|e| format!("invalid response: {e}"))?;
    if response.protocol != PROTOCOL_VERSION {
        return Err(format!(
            "speaks protocol {}; expected {PROTOCOL_VERSION}",
            response.protocol
        ));
    }
    response.scope.assumptions.push(WASM_ASSUMPTION.to_owned());
    Ok(response)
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
    if Path::new(name).extension().is_some_and(|e| e == "wasm") {
        return run_wasm(root, spec, name, request);
    }
    let input = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    let tmp = PrivateTmp::create()?;
    let (mut command, mut assumption) = prepare(root, spec, name, args, maat_exe, &tmp)?;
    command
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
    if let Some(reason) = String::from_utf8_lossy(&stderr)
        .lines()
        .find_map(|l| l.strip_prefix(UNAVAILABLE_MARKER))
    {
        assumption = Some(format!("the plugin ran without isolation:{reason}"));
    }

    if !status.success() {
        let detail = String::from_utf8_lossy(&stderr).trim().to_owned();
        return Err(format!("exited with {status}: {detail}"));
    }
    if stdout.len() as u64 > MAX_STDOUT {
        return Err(format!("wrote more than {MAX_STDOUT} bytes to stdout"));
    }
    let mut response: VerifyResponse =
        serde_json::from_slice(&stdout).map_err(|e| format!("invalid response: {e}"))?;
    response.scope.assumptions.extend(assumption);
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
            isolation: maat_policy::Isolation::Sandbox,
            read: vec![],
            write: vec![],
            network: false,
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
