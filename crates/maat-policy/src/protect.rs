use std::collections::BTreeMap;
use std::fmt;

use globset::{Glob, GlobSet, GlobSetBuilder};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::document::ProtectedChanges;
use crate::expected::{is_snapshot, value_changes};
use crate::resolve::ResolvedProtection;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed { from: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileDiff {
    pub path: String,
    #[serde(flatten)]
    pub status: FileStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    /// Unified diff hunks with context, each line prefixed by ` `, `-` or `+`.
    /// Without them, `removed` and `added` are judged as a single hunk.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hunks: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProtectedChange {
    Changed {
        path: String,
        reason: String,
    },
    MovedOut {
        from: String,
        to: String,
        reason: String,
    },
    SkipAdded {
        path: String,
        line: String,
        reason: String,
    },
    TestsRemoved {
        removed: usize,
        added: usize,
        paths: Vec<String>,
        reason: String,
    },
    AssertionsRemoved {
        removed: usize,
        added: usize,
        paths: Vec<String>,
        reason: String,
    },
    ExpectedChanged {
        path: String,
        before: Vec<String>,
        after: Vec<String>,
        reason: String,
    },
    SnapshotChanged {
        path: String,
        reason: String,
    },
}

impl fmt::Display for ProtectedChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Changed { path, reason } => {
                write!(f, "protected file `{path}` changed ({reason})")
            }
            Self::MovedOut { from, to, reason } => {
                write!(
                    f,
                    "protected file `{from}` moved out of protection to `{to}` ({reason})"
                )
            }
            Self::SkipAdded { path, line, reason } => {
                write!(
                    f,
                    "`{path}` now skips or narrows tests: `{line}` ({reason})"
                )
            }
            Self::TestsRemoved {
                removed,
                added,
                paths,
                reason,
            } => write!(
                f,
                "{removed} tests removed and {added} added in {} ({reason})",
                paths.join(", ")
            ),
            Self::AssertionsRemoved {
                removed,
                added,
                paths,
                reason,
            } => write!(
                f,
                "{removed} assertions removed and {added} added in {} ({reason})",
                paths.join(", ")
            ),
            Self::ExpectedChanged {
                path,
                before,
                after,
                reason,
            } => {
                let list = |values: &[String]| {
                    if values.is_empty() {
                        "nothing".to_owned()
                    } else {
                        values.join(", ")
                    }
                };
                write!(
                    f,
                    "`{path}` changes the values its assertions expect: {} became {} ({reason})",
                    list(before),
                    list(after)
                )
            }
            Self::SnapshotChanged { path, reason } => {
                write!(f, "snapshot `{path}` changed ({reason})")
            }
        }
    }
}

const TEST_DECLARATIONS: &[&str] = &[
    "#[test]",
    "#[tokio::test",
    "#[rstest",
    "#[test_case",
    "test(",
    "it(",
    "test.each",
    "it.each",
    "test.concurrent(",
    "def test_",
    "async def test_",
    "@Test",
    "@ParameterizedTest",
    "func Test",
];

const ASSERTIONS: &[&str] = &[
    "assert", "expect(", "expect.", ".should", "t.Error", "t.Fatal",
];

const SKIP_MARKERS: &[&str] = &[
    "#[ignore",
    ".skip(",
    ".skipIf(",
    ".todo(",
    ".only(",
    ".fails(",
    "xit(",
    "xdescribe(",
    "xtest(",
    "@pytest.mark.skip",
    "@pytest.mark.xfail",
    "pytest.skip(",
    "unittest.skip",
    "@Disabled",
    "@Ignore",
    "t.Skip(",
];

pub(crate) fn is_test(line: &str) -> bool {
    let line = line.trim_start();
    TEST_DECLARATIONS.iter().any(|d| line.starts_with(d))
}

pub(crate) fn is_assertion(line: &str) -> bool {
    ASSERTIONS.iter().any(|a| line.contains(a))
}

fn in_string(line: &str, at: usize) -> bool {
    let before = line.get(..at).unwrap_or_default();
    let quotes = |q: char| {
        before
            .char_indices()
            .filter(|(i, c)| *c == q && !before.get(..*i).is_some_and(|b| b.ends_with('\\')))
            .count()
    };
    quotes('"') % 2 == 1 || quotes('`') % 2 == 1
}

pub fn is_skip_marker(line: &str) -> bool {
    SKIP_MARKERS
        .iter()
        .any(|m| line.match_indices(m).any(|(at, _)| !in_string(line, at)))
}

pub fn matcher(paths: &[String]) -> Result<GlobSet, String> {
    let mut builder = GlobSetBuilder::new();
    for path in paths {
        let glob = Glob::new(path).map_err(|e| format!("invalid path pattern `{path}`: {e}"))?;
        builder.add(glob);
    }
    builder.build().map_err(|e| e.to_string())
}

pub fn is_protected(protections: &[ResolvedProtection], path: &str) -> bool {
    protections
        .iter()
        .filter_map(|p| matcher(&p.paths).ok())
        .any(|m| m.is_match(path))
}

fn count(lines: &[String], pred: fn(&str) -> bool) -> usize {
    lines.iter().filter(|l| pred(l)).count()
}

fn assess(
    protection: &ResolvedProtection,
    set: &GlobSet,
    diffs: &[FileDiff],
) -> Vec<ProtectedChange> {
    let reason = protection.reason.clone();
    let mut out = Vec::new();
    let mut inside: Vec<&FileDiff> = Vec::new();
    for diff in diffs {
        let here = set.is_match(&diff.path);
        match &diff.status {
            FileStatus::Renamed { from } if set.is_match(from) && !here => {
                out.push(ProtectedChange::MovedOut {
                    from: from.clone(),
                    to: diff.path.clone(),
                    reason: reason.clone(),
                });
            }
            FileStatus::Renamed { from } if here || set.is_match(from) => inside.push(diff),
            FileStatus::Added | FileStatus::Modified | FileStatus::Deleted if here => {
                inside.push(diff);
            }
            FileStatus::Renamed { .. }
            | FileStatus::Added
            | FileStatus::Modified
            | FileStatus::Deleted => {}
        }
    }
    match protection.changes {
        ProtectedChanges::Any => {
            out.extend(
                inside
                    .iter()
                    .filter(|d| d.status != FileStatus::Added)
                    .map(|d| ProtectedChange::Changed {
                        path: d.path.clone(),
                        reason: reason.clone(),
                    }),
            );
        }
        ProtectedChanges::Weakening => {
            let paths: Vec<String> = inside.iter().map(|d| d.path.clone()).collect();
            let removed: Vec<String> = inside.iter().flat_map(|d| d.removed.clone()).collect();
            let added: Vec<String> = inside.iter().flat_map(|d| d.added.clone()).collect();
            let (tests_removed, tests_added) = (count(&removed, is_test), count(&added, is_test));
            if tests_removed > tests_added {
                out.push(ProtectedChange::TestsRemoved {
                    removed: tests_removed,
                    added: tests_added,
                    paths: paths.clone(),
                    reason: reason.clone(),
                });
            }
            let (asserts_removed, asserts_added) =
                (count(&removed, is_assertion), count(&added, is_assertion));
            if asserts_removed > asserts_added {
                out.push(ProtectedChange::AssertionsRemoved {
                    removed: asserts_removed,
                    added: asserts_added,
                    paths,
                    reason: reason.clone(),
                });
            }
            let (snapshots, code): (Vec<&FileDiff>, Vec<&FileDiff>) =
                inside.iter().partition(|d| is_snapshot(&d.path));
            out.extend(
                snapshots
                    .iter()
                    .filter(|d| d.status == FileStatus::Deleted || !d.removed.is_empty())
                    .map(|d| ProtectedChange::SnapshotChanged {
                        path: d.path.clone(),
                        reason: reason.clone(),
                    }),
            );
            out.extend(value_changes(&code).into_iter().map(|c| {
                ProtectedChange::ExpectedChanged {
                    path: c.path,
                    before: c.before,
                    after: c.after,
                    reason: reason.clone(),
                }
            }));
            let mut existing: BTreeMap<&str, usize> = BTreeMap::new();
            for line in removed.iter().filter(|l| is_skip_marker(l)) {
                *existing.entry(line.trim()).or_default() += 1;
            }
            for diff in &inside {
                for line in diff.added.iter().filter(|l| is_skip_marker(l)) {
                    match existing.get_mut(line.trim()) {
                        Some(n) if *n > 0 => *n -= 1,
                        Some(_) | None => out.push(ProtectedChange::SkipAdded {
                            path: diff.path.clone(),
                            line: line.trim().to_owned(),
                            reason: reason.clone(),
                        }),
                    }
                }
            }
        }
    }
    out
}

pub fn protected_changes(
    protections: &[ResolvedProtection],
    diffs: &[FileDiff],
) -> Vec<ProtectedChange> {
    let mut out: Vec<ProtectedChange> = protections
        .iter()
        .filter_map(|p| matcher(&p.paths).ok().map(|set| assess(p, &set, diffs)))
        .flatten()
        .collect();
    out.sort();
    out.dedup();
    out
}
