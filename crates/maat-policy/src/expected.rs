use std::collections::BTreeMap;

use crate::protect::{FileDiff, is_assertion, is_test};

const KEYWORDS: &[&str] = &[
    "true",
    "false",
    "null",
    "None",
    "True",
    "False",
    "nil",
    "undefined",
    "NaN",
    "Infinity",
];

const SCAN_LIMIT: usize = 400;

/// A diff line on one side of a hunk: unchanged context or a changed line.
#[derive(Clone, Copy)]
struct Side<'a> {
    context: bool,
    text: &'a str,
}

/// The literal values a line contains and how many brackets it leaves open.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub literals: Vec<String>,
    pub depth: i64,
}

fn consume_quoted(chars: &mut std::str::CharIndices<'_>, quote: char) -> bool {
    while let Some((_, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if c == quote {
            return true;
        }
    }
    false
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn decimal_point(tail: &str) -> bool {
    tail.strip_prefix('.')
        .is_some_and(|digits| digits.starts_with(|c: char| c.is_ascii_digit()))
}

/// Extracts string, numeric and keyword literals outside line comments, and the
/// bracket balance of the code around them. Line-based and language-agnostic.
pub fn scan(line: &str) -> Scan {
    let mut out = Scan::default();
    let mut chars = line.char_indices();
    // Always consume a character before classifying it. Even a malformed token
    // or an unmatched quote must leave the cursor past its starting position.
    while let Some((mut start, c)) = chars.next() {
        let prefix = &line[..start];
        match c {
            '\'' if prefix.ends_with(['&', '<'])
                || chars.as_str().trim_start_matches(word).starts_with('>') => {}
            '"' | '`' | '\'' => {
                let after_quote = chars.clone();
                if !consume_quoted(&mut chars, c) && c == '\'' {
                    // A lone apostrophe may introduce a lifetime. Keep looking
                    // for literals in the rest of the line.
                    chars = after_quote;
                    continue;
                }
                out.literals.push(line[start..chars.offset()].to_owned());
            }
            '/' if chars.as_str().starts_with('/') => break,
            '(' | '[' | '{' => out.depth += 1,
            ')' | ']' | '}' => out.depth -= 1,
            c if word(c) => {
                let number = c.is_ascii_digit() && !prefix.ends_with('.');
                while let Some((_, next)) = chars.clone().next() {
                    if word(next) || (number && decimal_point(chars.as_str())) {
                        chars.next();
                    } else {
                        break;
                    }
                }
                if number
                    && let Some(before) = prefix.strip_suffix('-')
                    && before
                        .trim_end()
                        .chars()
                        .next_back()
                        .is_none_or(|b| "([{,=:".contains(b))
                {
                    start -= 1;
                }
                let token = &line[start..chars.offset()];
                if number || KEYWORDS.contains(&token) {
                    out.literals.push(token.to_owned());
                }
            }
            _ => {}
        }
    }
    out
}

/// The line that opens the assertion `at` belongs to: the line itself when it is
/// an assertion, or an earlier assertion whose brackets enclose it. Walking back,
/// a line encloses `at` when it opens more brackets than every line after it closed.
fn opener(side: &[Side<'_>], at: usize) -> Option<usize> {
    let text = side.get(at)?.text;
    if is_test(text) {
        return None;
    }
    if is_assertion(text) {
        return Some(at);
    }
    let (mut depth, mut enclosing) = (0, 0);
    for j in (0..at).rev().take(SCAN_LIMIT) {
        let text = side.get(j)?.text;
        if is_test(text) {
            return None;
        }
        depth += scan(text).depth;
        if depth > enclosing {
            enclosing = depth;
            if is_assertion(text) {
                return Some(j);
            }
        }
    }
    None
}

fn normalize(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Literal values an assertion lost and gained in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueChange {
    pub path: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Default)]
struct Block {
    lost: BTreeMap<String, i64>,
    assertion_survives: bool,
}

impl Block {
    fn finish(self, path: &str) -> Option<ValueChange> {
        let list = |positive: bool| -> Vec<String> {
            self.lost
                .iter()
                .flat_map(|(lit, n)| {
                    let times = if positive { *n } else { -*n };
                    std::iter::repeat_n(lit.clone(), usize::try_from(times).unwrap_or(0))
                })
                .collect()
        };
        let before = list(true);
        (self.assertion_survives && !before.is_empty()).then(|| ValueChange {
            path: path.to_owned(),
            before,
            after: list(false),
        })
    }
}

fn hunks(diff: &FileDiff) -> Vec<Vec<String>> {
    if diff.hunks.is_empty() {
        let lines = diff
            .removed
            .iter()
            .map(|l| format!("-{l}"))
            .chain(diff.added.iter().map(|l| format!("+{l}")))
            .collect();
        vec![lines]
    } else {
        diff.hunks.clone()
    }
}

/// Assertions that keep their place but change the literal values they compare,
/// in files that are not snapshots. Lines moved verbatim anywhere in `diffs` are
/// not changes; the values of a change are judged within its contiguous block.
pub fn value_changes(diffs: &[&FileDiff]) -> Vec<ValueChange> {
    let mut moved: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for diff in diffs {
        for line in &diff.removed {
            moved.entry(normalize(line)).or_default().0 += 1;
        }
        for line in &diff.added {
            moved.entry(normalize(line)).or_default().1 += 1;
        }
    }
    let mut cancel_removed: BTreeMap<String, usize> = moved
        .iter()
        .map(|(l, (r, a))| (l.clone(), *r.min(a)))
        .collect();
    let mut cancel_added = cancel_removed.clone();
    let take = |map: &mut BTreeMap<String, usize>, line: &str| {
        map.get_mut(&normalize(line)).is_some_and(|n| {
            *n > 0 && {
                *n -= 1;
                true
            }
        })
    };

    let mut out = Vec::new();
    for diff in diffs {
        for hunk in hunks(diff) {
            let (mut base, mut head) = (Vec::new(), Vec::new());
            let mut blocks: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
            let mut in_block = false;
            for raw in &hunk {
                let (mark, text) = raw.split_at(raw.chars().next().map_or(0, char::len_utf8));
                match mark {
                    "-" | "+" => {
                        if !in_block {
                            blocks.push((Vec::new(), Vec::new()));
                            in_block = true;
                        }
                        let side = if mark == "-" { &mut base } else { &mut head };
                        side.push(Side {
                            context: false,
                            text,
                        });
                        if let Some(block) = blocks.last_mut() {
                            let list = if mark == "-" {
                                &mut block.0
                            } else {
                                &mut block.1
                            };
                            list.push(side.len() - 1);
                        }
                    }
                    _ => {
                        in_block = false;
                        let line = Side {
                            context: true,
                            text,
                        };
                        base.push(line);
                        head.push(line);
                    }
                }
            }
            for (removed, added) in blocks {
                let mut block = Block::default();
                for at in removed {
                    let Some(line) = base.get(at) else { continue };
                    if take(&mut cancel_removed, line.text) {
                        continue;
                    }
                    let Some(open) = opener(&base, at) else {
                        continue;
                    };
                    if base.get(open).is_some_and(|o| o.context) {
                        block.assertion_survives = true;
                    }
                    for lit in scan(line.text).literals {
                        *block.lost.entry(lit).or_default() += 1;
                    }
                }
                for at in added {
                    let Some(line) = head.get(at) else { continue };
                    if take(&mut cancel_added, line.text) || opener(&head, at).is_none() {
                        continue;
                    }
                    block.assertion_survives = true;
                    for lit in scan(line.text).literals {
                        *block.lost.entry(lit).or_default() -= 1;
                    }
                }
                out.extend(block.finish(&diff.path));
            }
        }
    }
    out
}

/// Snapshot files hold expected values recorded by a test runner.
pub fn is_snapshot(path: &str) -> bool {
    let path = path.replace('\\', "/");
    std::path::Path::new(&path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("snap") || ext.eq_ignore_ascii_case("ambr"))
        || path.starts_with("__snapshots__/")
        || path.contains("/__snapshots__/")
}
