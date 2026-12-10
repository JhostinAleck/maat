use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use maat_policy::PackageRef;
use sha2::{Digest as _, Sha256};

use crate::error::EngineError;

pub const CACHE_ENV: &str = "MAAT_CACHE_DIR";

pub fn cache_root() -> PathBuf {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var(CACHE_ENV)
        .or_else(|| var("XDG_CACHE_HOME").map(|d| d.join("maat")))
        .or_else(|| var("LOCALAPPDATA").map(|d| d.join("maat")))
        .or_else(|| var("HOME").map(|d| d.join(".cache").join("maat")))
        .unwrap_or_else(|| std::env::temp_dir().join("maat-cache"))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

fn failure(pkg: &str, message: impl Into<String>) -> EngineError {
    EngineError::Package {
        package: pkg.to_owned(),
        message: message.into(),
    }
}

fn git(repo: Option<&Path>, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command
        .args([
            "-c",
            "protocol.ext.allow=never",
            "-c",
            "credential.interactive=false",
        ])
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(repo) = repo {
        command.arg("-C").arg(repo);
    }
    let output = command
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn mirror(url: &str) -> Result<PathBuf, String> {
    let repo = cache_root()
        .join("git")
        .join(&sha256_hex(url.as_bytes())[..16]);
    if !repo.join("HEAD").exists() {
        std::fs::create_dir_all(&repo).map_err(|e| format!("{}: {e}", repo.display()))?;
        git(Some(&repo), &["init", "--bare", "--quiet"])?;
    }
    Ok(repo)
}

fn fetch(pkg: &PackageRef) -> Result<Vec<u8>, String> {
    let repo = mirror(&pkg.git)?;
    let commit = format!("{}^{{commit}}", pkg.rev);
    if git(Some(&repo), &["cat-file", "-e", &commit]).is_err()
        && git(
            Some(&repo),
            &["fetch", "--quiet", "--depth", "1", "--", &pkg.git, &pkg.rev],
        )
        .is_err()
    {
        git(
            Some(&repo),
            &[
                "fetch",
                "--quiet",
                "--",
                &pkg.git,
                "+refs/heads/*:refs/maat/heads/*",
                "+refs/tags/*:refs/maat/tags/*",
            ],
        )?;
    }
    git(Some(&repo), &["cat-file", "-e", &commit])
        .map_err(|_| format!("commit {} is not in {}", pkg.rev, pkg.git))?;
    git(Some(&repo), &["show", &format!("{}:{}", pkg.rev, pkg.path)])
}

pub fn load(pkg: &PackageRef) -> Result<String, EngineError> {
    let source = pkg.source();
    pkg.validate().map_err(|m| failure(&source, m))?;
    let cached = cache_root()
        .join("packages")
        .join(format!("{}.toml", pkg.sha256));
    let bytes = match std::fs::read(&cached) {
        Ok(bytes) if sha256_hex(&bytes) == pkg.sha256 => bytes,
        Ok(_) | Err(_) => {
            let bytes = fetch(pkg).map_err(|m| failure(&source, m))?;
            let found = sha256_hex(&bytes);
            if found != pkg.sha256 {
                return Err(failure(
                    &source,
                    format!(
                        "content has sha256 {found}, but the policy pins {}",
                        pkg.sha256
                    ),
                ));
            }
            if let Some(dir) = cached.parent() {
                let _ = std::fs::create_dir_all(dir);
                let tmp = cached.with_extension(format!("tmp{}", std::process::id()));
                if std::fs::write(&tmp, &bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, &cached);
                }
            }
            bytes
        }
    };
    String::from_utf8(bytes).map_err(|e| failure(&source, e.to_string()))
}

fn resolve_rev(url: &str, rev: &str) -> Result<String, String> {
    let is_commit = rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit());
    if is_commit {
        return Ok(rev.to_ascii_lowercase());
    }
    let listing = String::from_utf8_lossy(&git(None, &["ls-remote", "--", url, rev])?).into_owned();
    let lines: Vec<(&str, &str)> = listing.lines().filter_map(|l| l.split_once('\t')).collect();
    lines
        .iter()
        .find(|(_, r)| r.ends_with("^{}"))
        .or_else(|| lines.first())
        .map(|(sha, _)| (*sha).to_owned())
        .ok_or_else(|| format!("`{rev}` is not a branch or tag of {url}"))
}

pub fn pin(git_url: &str, rev: &str, path: &str) -> Result<PackageRef, EngineError> {
    let source = format!("{git_url}:{path}");
    let commit = resolve_rev(git_url, rev).map_err(|m| failure(&source, m))?;
    let mut pkg = PackageRef {
        git: git_url.to_owned(),
        rev: commit,
        path: path.to_owned(),
        sha256: "0".repeat(64),
    };
    pkg.validate().map_err(|m| failure(&source, m))?;
    let bytes = fetch(&pkg).map_err(|m| failure(&source, m))?;
    pkg.sha256 = sha256_hex(&bytes);
    Ok(pkg)
}
