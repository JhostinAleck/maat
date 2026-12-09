#![allow(clippy::unwrap_used)]

use maat_domain::{Assurance, Outcome, RuleId};
use maat_plugin_command::verify;
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};

fn run(config: serde_json::Value) -> VerifyResponse {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    verify(&VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new("tests.unit").unwrap(),
        config,
        root: dir.path().to_string_lossy().into_owned(),
        exclude: vec![],
    })
}

#[test]
fn zero_exit_is_tested_pass() {
    let res = run(serde_json::json!({ "run": [env!("CARGO"), "--version"], "cwd": "sub" }));
    assert_eq!(
        (res.outcome, res.assurance),
        (Outcome::Passed, Assurance::Tested)
    );
}

#[test]
fn non_zero_exit_fails_with_output_tail() {
    let res = run(serde_json::json!({ "run": [env!("CARGO"), "definitely-not-a-subcommand"] }));
    assert_eq!(res.outcome, Outcome::Failed);
    let d = &res.diagnostics[0];
    assert!(d.message.contains("exited with code"), "{}", d.message);
    assert!(
        d.help
            .as_ref()
            .unwrap()
            .contains("definitely-not-a-subcommand")
    );
}

#[test]
fn missing_program_is_an_error_not_a_failure() {
    let res = run(serde_json::json!({ "run": ["maat-no-such-program-xyz"] }));
    assert_eq!(res.outcome, Outcome::Error);
}

#[test]
fn cwd_cannot_escape_the_repository() {
    let res = run(serde_json::json!({ "run": [env!("CARGO"), "--version"], "cwd": "../.." }));
    assert_eq!(res.outcome, Outcome::Error);
}

#[test]
fn empty_or_unknown_configuration_is_an_error() {
    assert_eq!(
        run(serde_json::json!({ "run": [] })).outcome,
        Outcome::Error
    );
    assert_eq!(
        run(serde_json::json!({ "run": ["x"], "shell": true })).outcome,
        Outcome::Error
    );
}

#[cfg(unix)]
#[test]
fn timeouts_are_errors() {
    let res = run(serde_json::json!({ "run": ["sleep", "5"], "timeout_ms": 100 }));
    assert_eq!(res.outcome, Outcome::Error);
    assert!(res.diagnostics[0].message.contains("timed out"));
}
