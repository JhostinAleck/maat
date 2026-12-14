#![allow(clippy::print_stdout, clippy::print_stderr)]

mod arch;
mod docs;
mod release;
mod schemas;

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use anyhow::{Result, bail};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn cargo(args: &[&str]) -> Result<()> {
    cargo_with(args, &[])
}

fn cargo_with(args: &[&str], env: &[(&str, &str)]) -> Result<()> {
    let shown: Vec<String> = env.iter().map(|(k, v)| format!("{k}='{v}' ")).collect();
    println!("$ {}cargo {}", shown.concat(), args.join(" "));
    let status = Command::new(env!("CARGO"))
        .args(args)
        .envs(env.iter().copied())
        .current_dir(root())
        .status()?;
    if !status.success() {
        bail!("cargo {} failed", args.join(" "));
    }
    Ok(())
}

fn pnpm_in(dir: &str, args: &[&str], env: &[(&str, &std::path::Path)]) -> Result<()> {
    println!("$ (cd {dir} && pnpm {})", args.join(" "));
    let program = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    let status = Command::new(program)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .current_dir(root().join(dir))
        .status()?;
    if !status.success() {
        bail!("pnpm {} failed in {dir}", args.join(" "));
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

fn built_maat() -> Result<PathBuf> {
    cargo(&["build", "--quiet", "--locked", "-p", "maat-cli"])?;
    let exe = format!("maat{}", std::env::consts::EXE_SUFFIX);
    Ok(target_dir()?.join("debug").join(exe))
}

fn self_gate(extra: &[&str]) -> Result<()> {
    let built = built_maat()?;
    let exe = format!("maat{}", std::env::consts::EXE_SUFFIX);
    let target = target_dir()?;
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

fn node(args: &[&str]) -> Result<()> {
    println!("$ node {}", args.join(" "));
    let status = Command::new("node")
        .args(args)
        .current_dir(root())
        .status()?;
    if !status.success() {
        bail!("node {} failed", args.join(" "));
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
    let mut others = Vec::new();
    if !cfg!(windows) {
        others.push("x86_64-pc-windows-msvc");
    }
    if !cfg!(target_os = "linux") {
        others.push("x86_64-unknown-linux-gnu");
    }
    for target in others {
        cargo_with(
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--locked",
                "--target",
                target,
                "--",
                "-D",
                "warnings",
            ],
            &[("RUSTFLAGS", "--cfg maat_cross_check")],
        )?;
    }
    cargo(&["test", "--workspace", "--locked"])?;
    schemas::run(true)?;
    arch::run()?;
    cargo(&["deny", "--log-level", "error", "check"]).map_err(|e| {
        anyhow::anyhow!(
            "{e}; install cargo-deny (brew install cargo-deny or cargo install cargo-deny)"
        )
    })?;
    docs::run()?;
    pnpm_in("ui", &["install", "--frozen-lockfile"], &[])?;
    pnpm_in("ui", &["run", "check"], &[])?;
    let maat = built_maat()?;
    let package = "packages/maat-playwright";
    pnpm_in(package, &["install", "--frozen-lockfile"], &[])?;
    pnpm_in(package, &["run", "check"], &[("MAAT_BIN", &maat)])?;
    pnpm_in(package, &["exec", "playwright", "install", "chromium"], &[])?;
    node(&[
        "--test",
        "scripts/routines/gesso-dispatch.test.mjs",
        "scripts/routines/audit-main.test.mjs",
    ])?;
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
        ["release"] => release::release(),
        ["repro"] => release::repro(),
        _ => {
            eprintln!(
                "usage: cargo xtask <ci | schemas [--check] | arch | docs | gate [args] | release | repro>"
            );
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
