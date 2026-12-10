#![allow(clippy::unwrap_used, clippy::panic)]

use maat_domain::{Assurance, Outcome, RuleId};
use maat_plugin_command::smt::{Answer, read_transcript, verify};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde_json::json;

const HOLDS: &str = "(declare-const price Int)\n(declare-const quantity Int)\n(declare-const discount Int)\n(define-fun subtotal () Int (* price quantity))\n(assert (>= price 0))\n(assert (>= quantity 1))\n(assert (and (>= discount 0) (<= (* 2 discount) subtotal)))\n(assert (< (- subtotal discount) 0))\n(check-sat)\n";

#[test]
fn transcripts_keep_answers_models_and_errors() {
    let t = read_transcript(
        "unsat\nsat\n(\n  (define-fun x () Int\n    3)\n)\nunknown\n(error \"line 4: bad\")\nunsupported\n",
    );
    assert_eq!(t.answers.len(), 3);
    assert_eq!(t.answers[0], Answer::Unsat);
    assert!(
        matches!(&t.answers[1], Answer::Sat { model } if model.contains("(define-fun x () Int") && model.contains("3)"))
    );
    assert_eq!(t.answers[2], Answer::Unknown);
    assert_eq!(
        t.errors,
        ["(error \"line 4: bad\")", "an unsupported command"]
    );
    assert_eq!(read_transcript("").answers, []);
}

fn z3() -> bool {
    let present = std::process::Command::new("z3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(
        present || std::env::var_os("MAAT_REQUIRE_Z3").is_none(),
        "MAAT_REQUIRE_Z3 is set but z3 is missing"
    );
    present
}

fn run(files: &[(&str, &str)], config: serde_json::Value) -> VerifyResponse {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    verify(&VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new("proofs.discount").unwrap(),
        config,
        root: dir.path().to_string_lossy().into_owned(),
        exclude: vec![],
    })
}

#[test]
fn a_proven_property_passes_with_proven_assurance() {
    if !z3() {
        return;
    }
    let r = run(
        &[("proofs/discount.smt2", HOLDS), ("proofs/notes.txt", "x")],
        json!({ "files": ["proofs"] }),
    );
    assert_eq!(
        (r.outcome, r.assurance),
        (Outcome::Passed, Assurance::Proven),
        "{:?}",
        r.diagnostics
    );
    assert_eq!(r.scope.paths, ["proofs/discount.smt2"]);
}

#[test]
fn a_property_that_does_not_hold_fails_with_a_counterexample() {
    if !z3() {
        return;
    }
    let broken = HOLDS
        .replace("(* 2 discount)", "discount")
        .replace("(< (- subtotal discount) 0)", "(< (- subtotal discount) 1)");
    let r = run(&[("p.smt2", &broken)], json!({ "files": ["p.smt2"] }));
    assert_eq!(r.outcome, Outcome::Failed);
    assert!(
        r.diagnostics[0]
            .message
            .contains("returned sat; expected unsat")
    );
    assert!(
        r.diagnostics[0]
            .help
            .as_deref()
            .unwrap()
            .contains("define-fun"),
        "{:?}",
        r.diagnostics
    );
    assert_eq!(r.diagnostics[0].location.as_ref().unwrap().path, "p.smt2");

    let scenario = run(
        &[("p.smt2", &broken)],
        json!({ "files": ["p.smt2"], "expect": "sat" }),
    );
    assert_eq!(scenario.outcome, Outcome::Passed);
}

#[test]
fn solver_errors_and_missing_answers_are_never_a_pass() {
    if !z3() {
        return;
    }
    let bad = run(
        &[("p.smt2", "(check-sat) (foo)\n")],
        json!({ "files": ["p.smt2"] }),
    );
    assert_eq!(bad.outcome, Outcome::Error);
    let silent = run(
        &[("p.smt2", "(declare-const x Int)\n")],
        json!({ "files": ["p.smt2"] }),
    );
    assert_eq!(silent.outcome, Outcome::Error);
    let missing = run(&[], json!({ "files": ["nope.smt2"] }));
    assert_eq!(missing.outcome, Outcome::Error);
    let escape = run(&[], json!({ "files": ["../x.smt2"] }));
    assert_eq!(escape.outcome, Outcome::Error);
    let none = run(
        &[("proofs/readme.txt", "x")],
        json!({ "files": ["proofs"] }),
    );
    assert_eq!(none.outcome, Outcome::Error);
    let typo = run(&[], json!({ "file": ["x"] }));
    assert_eq!(typo.outcome, Outcome::Error);
}
