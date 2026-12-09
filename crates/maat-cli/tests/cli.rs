#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::Command;

const SHA: &str = "abababababababababababababababababababab";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn gate(evidence: &[&str], extra: &[&str]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_maat"));
    cmd.args(["gate", "evaluate", "--gate"])
        .arg(fixture("gate.json"));
    cmd.args(["--subject-commit", SHA, "--evidence"]);
    for e in evidence {
        cmd.arg(fixture(e));
    }
    cmd.args(extra);
    let out = cmd.output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

#[test]
fn no_evidence_requires_verification() {
    let (code, out) = gate(&[], &[]);
    assert_eq!(code, 11);
    assert!(out.contains("REQUIRE VERIFICATION"));
}

#[test]
fn failure_blocks_even_with_a_pass() {
    let (code, out) = gate(&["evidence-failed.json", "evidence-passed.json"], &[]);
    assert_eq!(code, 10);
    assert!(out.contains("architecture.layers [mandatory]: violated"));
}

#[test]
fn pass_allows() {
    let (code, _) = gate(&["evidence-passed.json"], &[]);
    assert_eq!(code, 0);
}

#[test]
fn json_output_matches_snapshot() {
    let (code, out) = gate(&["evidence-failed.json"], &["--format", "json"]);
    assert_eq!(code, 10);
    insta::assert_snapshot!(out);
}

#[test]
fn malformed_subject_is_an_error() {
    let out = Command::new(env!("CARGO_BIN_EXE_maat"))
        .args(["gate", "evaluate", "--gate"])
        .arg(fixture("gate.json"))
        .args(["--subject-commit", "HEAD"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}
