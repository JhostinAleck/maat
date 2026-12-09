#![allow(clippy::print_stdout, clippy::print_stderr)]

mod arch;
mod docs;
mod schemas;

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use anyhow::{Result, bail};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn cargo(args: &[&str]) -> Result<()> {
    println!("$ cargo {}", args.join(" "));
    let status = Command::new(env!("CARGO"))
        .args(args)
        .current_dir(root())
        .status()?;
    if !status.success() {
        bail!("cargo {} failed", args.join(" "));
    }
    Ok(())
}

fn pnpm(args: &[&str]) -> Result<()> {
    println!("$ pnpm {}", args.join(" "));
    let program = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    let status = Command::new(program)
        .args(args)
        .current_dir(root().join("ui"))
        .status()?;
    if !status.success() {
        bail!("pnpm {} failed", args.join(" "));
    }
    Ok(())
}

fn target_dir() -> Result<PathBuf> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
        .current_dir(root())
        .output()?;
    if !output.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    metadata["target_directory"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("cargo metadata has no target_directory"))
}

fn self_gate(extra: &[&str]) -> Result<()> {
    cargo(&["build", "--quiet", "--locked", "-p", "maat-cli"])?;
    let exe = format!("maat{}", std::env::consts::EXE_SUFFIX);
    let target = target_dir()?;
    let built = target.join("debug").join(&exe);
    let copy_dir = target.join("xtask");
    std::fs::create_dir_all(&copy_dir)?;
    let copy = copy_dir.join(&exe);
    std::fs::copy(&built, &copy)?;
    let mut args = vec!["gate", "evaluate", "merge", "--fresh"];
    args.extend_from_slice(extra);
    println!("$ {} {}", copy.display(), args.join(" "));
    let status = Command::new(&copy)
        .args(&args)
        .current_dir(root())
        .status()?;
    if !status.success() {
        bail!("self gate failed");
    }
    Ok(())
}

fn ci() -> Result<()> {
    cargo(&["fmt", "--all", "--check"])?;
    cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ])?;
    if !cfg!(windows) {
        cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--target",
            "x86_64-pc-windows-msvc",
            "--",
            "-D",
            "warnings",
        ])?;
    }
    cargo(&["test", "--workspace", "--locked"])?;
    schemas::run(true)?;
    arch::run()?;
    docs::run()?;
    pnpm(&["install", "--frozen-lockfile"])?;
    pnpm(&["run", "check"])?;
    self_gate(&[])?;
    println!("ci: ok");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["ci"] => ci(),
        ["schemas"] => schemas::run(false),
        ["schemas", "--check"] => schemas::run(true),
        ["arch"] => arch::run(),
        ["docs"] => docs::run(),
        ["gate", rest @ ..] => self_gate(rest),
        _ => {
            eprintln!("usage: cargo xtask <ci | schemas [--check] | arch | docs | gate [args]>");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask: {err:#}");
            ExitCode::FAILURE
        }
    }
}
