use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Result, bail};
use maat_engine::sandbox::UNAVAILABLE_MARKER;

#[cfg(target_os = "linux")]
const SYSTEM: &[&str] = &[
    "/usr",
    "/lib",
    "/lib32",
    "/lib64",
    "/bin",
    "/sbin",
    "/etc",
    "/opt",
    "/nix",
    "/sys",
    "/dev",
    "/proc/self",
];

#[cfg(target_os = "linux")]
fn restrict(read: &[PathBuf], write: &[PathBuf], network: bool) -> Result<(), String> {
    use landlock::{
        ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
        path_beneath_rules,
    };
    let abi = ABI::V4;
    let existing = |paths: Vec<PathBuf>| -> Vec<PathBuf> {
        paths
            .into_iter()
            .filter_map(|p| std::fs::canonicalize(p).ok())
            .collect()
    };
    let readable = existing(
        SYSTEM
            .iter()
            .map(PathBuf::from)
            .chain(read.iter().cloned())
            .collect(),
    );
    let writable = existing(
        write
            .iter()
            .cloned()
            .chain([PathBuf::from("/dev/null")])
            .collect(),
    );
    let status = (|| {
        let mut ruleset = Ruleset::default().handle_access(AccessFs::from_all(abi))?;
        if !network {
            ruleset = ruleset.handle_access(AccessNet::from_all(abi))?;
        }
        ruleset
            .create()?
            .add_rules(path_beneath_rules(&readable, AccessFs::from_read(abi)))?
            .add_rules(path_beneath_rules(&writable, AccessFs::from_all(abi)))?
            .restrict_self()
    })()
    .map_err(|e: landlock::RulesetError| format!("Landlock failed: {e}"))?;
    match status.ruleset {
        RulesetStatus::FullyEnforced => Ok(()),
        RulesetStatus::PartiallyEnforced => {
            Err("this kernel supports only part of Landlock ABI v4".into())
        }
        RulesetStatus::NotEnforced => Err("this kernel does not enforce Landlock".into()),
    }
}

#[cfg(not(target_os = "linux"))]
fn restrict(_read: &[PathBuf], _write: &[PathBuf], _network: bool) -> Result<(), String> {
    Err("`maat sandbox exec` applies Landlock and is only available on Linux".into())
}

pub fn exec(
    read: &[PathBuf],
    write: &[PathBuf],
    network: bool,
    required: bool,
    command: &[OsString],
) -> Result<u8> {
    let Some((program, args)) = command.split_first() else {
        bail!("no command to run");
    };
    if let Err(reason) = restrict(read, write, network) {
        if required {
            bail!("plugin isolation is required but {reason}");
        }
        eprintln!("{UNAVAILABLE_MARKER} {reason}");
    }
    run(program, args)
}

#[cfg(unix)]
fn run(program: &OsString, args: &[OsString]) -> Result<u8> {
    use std::os::unix::process::CommandExt as _;
    let error = std::process::Command::new(program).args(args).exec();
    bail!("cannot start {}: {error}", program.to_string_lossy())
}

#[cfg(not(unix))]
fn run(program: &OsString, args: &[OsString]) -> Result<u8> {
    let status = std::process::Command::new(program).args(args).status()?;
    Ok(status
        .code()
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(1))
}
