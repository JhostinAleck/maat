use std::path::Path;
use std::process::Command;

use maat_domain::Subject;

use crate::error::{EngineError, io};
use crate::hash::sha256;
use crate::workspace::EVIDENCE_DIR;

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, EngineError> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| EngineError::Git {
            args: args.join(" "),
            message: e.to_string(),
        })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(EngineError::Git {
            args: args.join(" "),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

fn head(root: &Path) -> Option<String> {
    let out = git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).ok()?;
    let sha = String::from_utf8(out).ok()?.trim().to_owned();
    (!sha.is_empty()).then_some(sha)
}

pub fn current_subject(root: &Path) -> Result<Subject, EngineError> {
    git(root, &["rev-parse", "--is-inside-work-tree"])?;
    let exclude = format!(":(exclude){EVIDENCE_DIR}");
    let exclude_ledger = ":(exclude).maat/ledger".to_owned();
    let head = head(root);
    let status = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--",
            ".",
            &exclude,
            &exclude_ledger,
        ],
    )?;
    if let Some(sha) = &head
        && status.is_empty()
    {
        return Ok(Subject::GitCommit { sha: sha.clone() });
    }

    let diff = match &head {
        Some(_) => git(
            root,
            &[
                "diff",
                "HEAD",
                "--binary",
                "--",
                ".",
                &exclude,
                &exclude_ledger,
            ],
        )?,
        None => Vec::new(),
    };
    let listed = if head.is_some() {
        git(
            root,
            &[
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                ".",
                &exclude,
                &exclude_ledger,
            ],
        )?
    } else {
        git(
            root,
            &[
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                ".",
                &exclude,
                &exclude_ledger,
            ],
        )?
    };
    let mut files: Vec<&[u8]> = listed
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .collect();
    files.sort_unstable();

    let mut contents = Vec::with_capacity(files.len());
    for file in &files {
        let rel = String::from_utf8_lossy(file).into_owned();
        let data = std::fs::read(root.join(&rel)).map_err(io(rel))?;
        contents.push(data);
    }
    let head_bytes = head.unwrap_or_default();
    let mut parts: Vec<&[u8]> = vec![head_bytes.as_bytes(), &diff];
    for (file, data) in files.iter().zip(&contents) {
        parts.push(file);
        parts.push(data);
    }
    Ok(Subject::WorkingTree {
        digest: sha256(&parts),
    })
}
