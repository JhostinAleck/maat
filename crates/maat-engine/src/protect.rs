use maat_policy::{FileDiff, FileStatus, ResolvedProtection, is_protected};

use crate::error::EngineError;
use crate::subject::git;
use crate::workspace::Workspace;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn merge_base(workspace: &Workspace, base: &str) -> Result<String, EngineError> {
    let commit = format!("{base}^{{commit}}");
    let sha = git(
        &workspace.root,
        &["rev-parse", "--verify", "--quiet", &commit],
    )?;
    Ok(git(&workspace.root, &["merge-base", base, "HEAD"])
        .map_or_else(|_| text(&sha), |b| text(&b))
        .trim()
        .to_owned())
}

fn statuses(raw: &[u8]) -> Vec<(String, FileStatus)> {
    let mut tokens = raw.split(|b| *b == 0).filter(|t| !t.is_empty()).map(text);
    let mut out = Vec::new();
    while let Some(status) = tokens.next() {
        let Some(first) = tokens.next() else {
            break;
        };
        let entry = match status.chars().next() {
            Some('R') => tokens
                .next()
                .map(|to| (to, FileStatus::Renamed { from: first })),
            Some('A' | 'C') => Some((first, FileStatus::Added)),
            Some('D') => Some((first, FileStatus::Deleted)),
            Some(_) | None => Some((first, FileStatus::Modified)),
        };
        if status.starts_with('C') {
            tokens.next();
        }
        out.extend(entry);
    }
    out
}

struct Lines {
    removed: Vec<String>,
    added: Vec<String>,
    hunks: Vec<Vec<String>>,
}

fn lines(raw: &[u8]) -> Lines {
    let mut out = Lines {
        removed: Vec::new(),
        added: Vec::new(),
        hunks: Vec::new(),
    };
    let mut in_hunk = false;
    for line in text(raw).lines() {
        if line.starts_with("diff --git ") {
            in_hunk = false;
        } else if line.starts_with("@@") {
            in_hunk = true;
            out.hunks.push(Vec::new());
        } else if in_hunk {
            if let Some(rest) = line.strip_prefix('+') {
                out.added.push(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix('-') {
                out.removed.push(rest.to_owned());
            } else if !line.starts_with(' ') {
                continue;
            }
            if let Some(hunk) = out.hunks.last_mut() {
                hunk.push(line.to_owned());
            }
        }
    }
    out
}

pub fn protected_diff(
    workspace: &Workspace,
    base: &str,
    protections: &[ResolvedProtection],
) -> Result<Vec<FileDiff>, EngineError> {
    if protections.is_empty() {
        return Ok(Vec::new());
    }
    let since = merge_base(workspace, base)?;
    let raw = git(
        &workspace.root,
        &[
            "-c",
            "core.quotePath=false",
            "diff",
            "--name-status",
            "-z",
            "-M",
            "--no-color",
            "--no-ext-diff",
            &since,
        ],
    )?;
    let mut out = Vec::new();
    for (path, status) in statuses(&raw) {
        let from = match &status {
            FileStatus::Renamed { from } => Some(from.clone()),
            FileStatus::Added | FileStatus::Modified | FileStatus::Deleted => None,
        };
        let touched = is_protected(protections, &path)
            || from
                .as_deref()
                .is_some_and(|f| is_protected(protections, f));
        if !touched {
            continue;
        }
        let mut args = vec![
            "diff",
            "--function-context",
            "-M",
            "--no-color",
            "--no-ext-diff",
            since.as_str(),
            "--",
        ];
        if let Some(from) = &from {
            args.push(from);
        }
        args.push(&path);
        let Lines {
            removed,
            added,
            hunks,
        } = lines(&git(&workspace.root, &args)?);
        out.push(FileDiff {
            path,
            status,
            removed,
            added,
            hunks,
        });
    }
    Ok(out)
}
