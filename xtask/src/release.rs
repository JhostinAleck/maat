use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use sha2::{Digest as _, Sha256};

fn run(program: &str, args: &[&str], dir: &Path, env: &[(&str, String)]) -> Result<()> {
    println!("$ (cd {} && {program} {})", dir.display(), args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(dir)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .status()
        .with_context(|| format!("cannot run {program}"))?;
    if !status.success() {
        bail!("{program} {} failed in {}", args.join(" "), dir.display());
    }
    Ok(())
}

fn cargo_home() -> PathBuf {
    std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")))
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".cargo")))
        .unwrap_or_default()
}

pub(crate) fn sha256_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        }))
}

pub(crate) fn build(src: &Path, target: &Path) -> Result<PathBuf> {
    let src = std::fs::canonicalize(src)?;
    std::fs::create_dir_all(target)?;
    let target = std::fs::canonicalize(target)?;
    let pnpm = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    let ui = src.join("ui");
    run(
        pnpm,
        &["install", "--frozen-lockfile", "--silent"],
        &ui,
        &[],
    )?;
    run(pnpm, &["run", "build"], &ui, &[])?;
    let flags = [
        (src.clone(), "/maat"),
        (target.clone(), "/target"),
        (cargo_home(), "/cargo"),
    ]
    .iter()
    .map(|(from, to)| format!("--remap-path-prefix={}={to}", from.display()))
    .collect::<Vec<_>>()
    .join(" ");
    run(
        env!("CARGO"),
        &["build", "--release", "--locked", "-p", "maat-cli"],
        &src,
        &[
            ("CARGO_TARGET_DIR", target.display().to_string()),
            ("RUSTFLAGS", flags),
            ("SOURCE_DATE_EPOCH", "0".into()),
        ],
    )?;
    Ok(target
        .join("release")
        .join(format!("maat{}", std::env::consts::EXE_SUFFIX)))
}

pub(crate) fn release() -> Result<()> {
    let root = crate::root();
    let exe = build(&root, &root.join("target").join("reproducible"))?;
    println!("{}  {}", sha256_file(&exe)?, exe.display());
    Ok(())
}

fn worktree(root: &Path, dir: &Path) -> Result<()> {
    run(
        "git",
        &[
            "worktree",
            "add",
            "--detach",
            "--quiet",
            &dir.display().to_string(),
            "HEAD",
        ],
        root,
        &[],
    )
}

pub(crate) fn repro() -> Result<()> {
    let root = std::fs::canonicalize(crate::root())?;
    let scratch = std::env::temp_dir().join(format!("maat-repro-{}", std::process::id()));
    let a = scratch.join("a");
    let b = scratch.join("second").join("checkout");
    std::fs::create_dir_all(b.parent().unwrap_or(&scratch))?;
    let result = (|| -> Result<(String, String)> {
        worktree(&root, &a)?;
        worktree(&root, &b)?;
        let first = sha256_file(&build(&a, &scratch.join("target-a"))?)?;
        let second = sha256_file(&build(&b, &scratch.join("target-b"))?)?;
        Ok((first, second))
    })();
    for dir in [&a, &b] {
        let _ = Command::new("git")
            .args(["worktree", "remove", "--force", &dir.display().to_string()])
            .current_dir(&root)
            .status();
    }
    let _ = std::fs::remove_dir_all(&scratch);
    let (first, second) = result?;
    if first != second {
        bail!("the two builds differ: {first} and {second}");
    }
    println!("reproducible: both builds are sha256 {first}");
    Ok(())
}
