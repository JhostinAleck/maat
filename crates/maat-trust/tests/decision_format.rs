#![allow(clippy::unwrap_used)]

mod common;

use common::{commit, evidence, rule};
use maat_domain::{Assurance, GateId, Outcome, Requirement};
use maat_trust::{GateRequirement, GateSpec, evaluate};

#[test]
fn decision_json_is_stable() {
    let gate = GateSpec {
        id: GateId::new("merge").unwrap(),
        requires: vec![
            GateRequirement {
                rule: rule("arch.layers"),
                requirement: Requirement::Mandatory,
                accept_non_deterministic: false,
            },
            GateRequirement {
                rule: rule("arch.cycles"),
                requirement: Requirement::Mandatory,
                accept_non_deterministic: false,
            },
            GateRequirement {
                rule: rule("style.naming"),
                requirement: Requirement::Recommended,
                accept_non_deterministic: true,
            },
        ],
    };
    let ev = [
        evidence(
            1,
            "arch.layers",
            commit(0),
            Outcome::Failed,
            Assurance::StaticAnalysis,
        ),
        evidence(
            2,
            "arch.cycles",
            commit(0),
            Outcome::Passed,
            Assurance::StaticAnalysis,
        ),
        evidence(
            3,
            "arch.cycles",
            commit(1),
            Outcome::Failed,
            Assurance::StaticAnalysis,
        ),
    ];
    insta::assert_json_snapshot!(evaluate(&gate, &commit(0), &ev));
}

#[test]
fn decision_round_trips_through_json() {
    let gate = GateSpec {
        id: GateId::new("merge").unwrap(),
        requires: vec![
            GateRequirement {
                rule: rule("arch.layers"),
                requirement: Requirement::Mandatory,
                accept_non_deterministic: false,
            },
            GateRequirement {
                rule: rule("style.naming"),
                requirement: Requirement::Recommended,
                accept_non_deterministic: true,
            },
        ],
    };
    let ev = [evidence(
        1,
        "arch.layers",
        commit(0),
        Outcome::Passed,
        Assurance::Tested,
    )];
    let decision = evaluate(&gate, &commit(0), &ev);
    let json = serde_json::to_string(&decision).unwrap();
    let back: maat_trust::Decision = serde_json::from_str(&json).unwrap();
    assert_eq!(back, decision);
}
