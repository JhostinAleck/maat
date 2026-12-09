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
    cargo(&[
        "run", "--quiet", "--locked", "-p", "maat-cli", "--", "gate", "evaluate", "merge",
        "--fresh",
    ])?;
    pnpm(&["install", "--frozen-lockfile"])?;
    pnpm(&["run", "check"])?;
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
        _ => {
            eprintln!("usage: cargo xtask <ci | schemas [--check] | arch | docs>");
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
