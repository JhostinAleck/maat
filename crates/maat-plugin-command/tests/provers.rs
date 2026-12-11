#![allow(clippy::unwrap_used, clippy::panic)]

use maat_domain::{Assurance, Outcome, RuleId};
use maat_plugin_command::{alloy, lean};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde_json::{Value, json};

fn request(dir: &std::path::Path, rule: &str, config: Value) -> VerifyRequest {
    VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new(rule).unwrap(),
        config,
        root: dir.to_string_lossy().into_owned(),
        exclude: vec![],
    }
}

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn messages(r: &VerifyResponse) -> String {
    r.diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn lean_output_and_axioms_are_read() {
    let out = lean::read_output(
        "Proofs.lean:3:8: warning: declaration uses 'sorry'\nProofs.lean:5:0: error: type mismatch\nok\n",
    );
    assert_eq!(out.sorries.len(), 1);
    assert_eq!(out.errors, ["Proofs.lean:5:0: error: type mismatch"]);
    assert_eq!(
        lean::read_output("a.lean:1:8: warning: declaration uses `sorry`")
            .sorries
            .len(),
        1
    );
    assert_eq!(
        lean::sorries(
            "theorem t : True := by\n  sorry -- sorry here\n/- a sorry in /- nested -/ comment -/\ndef sorry_count := 1\n"
        ),
        1
    );
    assert_eq!(lean::sorries("-- sorry\ntheorem t : True := trivial"), 0);
    assert_eq!(
        lean::axioms("theorem a : True := trivial\naxiom cheat : 1 = 2\n  private axiom x : False"),
        ["axiom cheat :", "private axiom x"]
    );
}

#[test]
fn alloy_receipts_turn_into_verdicts() {
    let receipt = json!({ "commands": {
        "NoSelfLoop": { "type": "check", "solution": [], "expects": -1 },
        "Broken": { "type": "check", "solution": [{ "instances": [{ "Node": ["Node$0"] }] }], "expects": -1 },
        "Chain": { "type": "run", "solution": [{}], "expects": -1 },
        "Impossible": { "type": "run", "solution": [], "expects": -1 },
        "ExpectedNone": { "type": "run", "solution": [], "expects": 0 }
    }});
    let verdicts = alloy::read_receipt(&receipt);
    let holds = |name: &str| verdicts.iter().find(|v| v.command == name).unwrap().holds;
    assert!(holds("NoSelfLoop"));
    assert!(!holds("Broken"));
    assert!(
        verdicts
            .iter()
            .find(|v| v.command == "Broken")
            .unwrap()
            .instance
            .as_deref()
            .unwrap()
            .contains("Node$0")
    );
    assert!(holds("Chain"));
    assert!(!holds("Impossible"));
    assert!(holds("ExpectedNone"));
    assert_eq!(alloy::read_receipt(&json!({})), []);
}

fn lean_available() -> bool {
    let present = std::process::Command::new("lean")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(
        present || std::env::var_os("MAAT_REQUIRE_LEAN").is_none(),
        "MAAT_REQUIRE_LEAN is set but lean is missing"
    );
    present
}

#[test]
fn lean_proofs_pass_and_sorry_errors_or_axioms_fail() {
    if !lean_available() {
        return;
    }
    let dir = repo(&[
        (
            "proofs/Good.lean",
            "theorem add_zero' (n : Nat) : n + 0 = n := rfl\n",
        ),
        (
            "open/Sorry.lean",
            "theorem later (n : Nat) : n + 1 > n := by sorry\n",
        ),
        ("wrong/Bad.lean", "theorem bad : 1 = 2 := rfl\n"),
        (
            "cheat/Axiom.lean",
            "axiom cheat : 1 = 2\ntheorem t : 1 = 2 := cheat\n",
        ),
    ]);
    let run = |files: &str, extra: Value| {
        let mut config = json!({ "files": [files] });
        for (k, v) in extra.as_object().unwrap() {
            config[k] = v.clone();
        }
        lean::verify(&request(dir.path(), "proofs.lean", config))
    };
    let good = run("proofs", json!({}));
    assert_eq!(
        (good.outcome, good.assurance),
        (Outcome::Passed, Assurance::Proven),
        "{}",
        messages(&good)
    );
    let sorry = run("open", json!({}));
    assert_eq!(sorry.outcome, Outcome::Failed);
    assert!(
        messages(&sorry).contains("unfinished proof"),
        "{}",
        messages(&sorry)
    );
    assert_eq!(run("wrong", json!({})).outcome, Outcome::Failed);
    let axiom = run("cheat", json!({}));
    assert_eq!(axiom.outcome, Outcome::Failed);
    assert!(messages(&axiom).contains("assumes a statement"));
    assert_eq!(
        run("cheat", json!({ "allow_axioms": true })).outcome,
        Outcome::Passed
    );
}

const MODEL: &str = "sig Node { next: lone Node }\nfact Acyclic { no n: Node | n in n.^next }\nassert NoSelfLoop { no n: Node | n.next = n }\ncheck NoSelfLoop for 5\npred Chain { some n: Node | some n.next }\nrun Chain for 3\n";

fn alloy_command() -> Option<Vec<String>> {
    let jar = std::env::var("MAAT_ALLOY_JAR").ok();
    assert!(
        jar.is_some() || std::env::var_os("MAAT_REQUIRE_ALLOY").is_none(),
        "MAAT_REQUIRE_ALLOY is set but MAAT_ALLOY_JAR is not"
    );
    jar.map(|j| vec!["java".into(), "-jar".into(), j])
}

#[test]
fn alloy_checks_hold_within_scope_or_report_a_counterexample() {
    let Some(command) = alloy_command() else {
        return;
    };
    let broken = MODEL.replace("fact Acyclic { no n: Node | n in n.^next }\n", "");
    let dir = repo(&[("models/list.als", MODEL), ("broken/list.als", &broken)]);
    let run = |files: &str| {
        alloy::verify(&request(
            dir.path(),
            "models.list",
            json!({ "files": [files], "command": command }),
        ))
    };
    let good = run("models");
    assert_eq!(
        (good.outcome, good.assurance),
        (Outcome::Passed, Assurance::BoundedChecked),
        "{}",
        messages(&good)
    );
    let bad = run("broken");
    assert_eq!(bad.outcome, Outcome::Failed, "{}", messages(&bad));
    assert!(messages(&bad).contains("found a counterexample"));
    assert!(
        bad.diagnostics
            .iter()
            .any(|d| d.help.as_deref().is_some_and(|h| h.contains("instance")))
    );
}
