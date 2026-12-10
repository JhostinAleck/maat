#![allow(clippy::unwrap_used)]

mod common;

use common::{commit, evidence, rule};
use maat_domain::{Assurance, Evidence, GateId, Outcome, Requirement};
use maat_trust::{
    GateRequirement, GateSpec, RequirementStatus, Verdict, evaluate, evaluate_with_approvals,
};
use proptest::prelude::*;

const RULES: [&str; 3] = ["arch.layers", "arch.cycles", "contracts.api"];

fn outcome() -> impl Strategy<Value = Outcome> {
    prop_oneof![
        Just(Outcome::Passed),
        Just(Outcome::Failed),
        Just(Outcome::Skipped),
        Just(Outcome::Unknown),
        Just(Outcome::Error),
        Just(Outcome::NotApplicable),
    ]
}

fn assurance() -> impl Strategy<Value = Assurance> {
    prop_oneof![
        Just(Assurance::Proven),
        Just(Assurance::BoundedChecked),
        Just(Assurance::StaticAnalysis),
        Just(Assurance::Tested),
        Just(Assurance::RuntimeObserved),
        Just(Assurance::AgentAssessed),
        Just(Assurance::HumanAttested),
    ]
}

fn requirement() -> impl Strategy<Value = Requirement> {
    prop_oneof![Just(Requirement::Mandatory), Just(Requirement::Recommended)]
}

fn gate() -> impl Strategy<Value = GateSpec> {
    prop::collection::vec((0..RULES.len(), requirement(), any::<bool>()), 0..6).prop_map(|reqs| {
        GateSpec {
            id: GateId::new("merge").unwrap(),
            requires: reqs
                .into_iter()
                .map(
                    |(i, requirement, accept_non_deterministic)| GateRequirement {
                        rule: rule(RULES[i]),
                        requirement,
                        accept_non_deterministic,
                    },
                )
                .collect(),
        }
    })
}

fn evidence_set() -> impl Strategy<Value = Vec<Evidence>> {
    prop::collection::vec(
        (
            0..RULES.len(),
            0u8..2,
            outcome(),
            assurance(),
            any::<bool>(),
        ),
        0..12,
    )
    .prop_map(|items| {
        items
            .into_iter()
            .enumerate()
            .map(|(n, (i, subject, outcome, assurance, corrupt))| {
                let mut e = evidence(
                    u32::try_from(n).unwrap(),
                    RULES[i],
                    commit(subject),
                    outcome,
                    assurance,
                );
                if corrupt {
                    e.diagnostics.clear();
                    e.reproduce = None;
                }
                e
            })
            .collect()
    })
}

proptest! {
    #[test]
    fn acceptable_evidence_for_every_mandatory_rule_allows(gate in gate(), assurance in assurance()) {
        let subject = commit(0);
        let evidence: Vec<Evidence> = gate
            .requires
            .iter()
            .enumerate()
            .map(|(n, r)| {
                let deterministic = if assurance.is_deterministic() { assurance } else { Assurance::Tested };
                evidence(u32::try_from(n).unwrap(), r.rule.as_str(), subject.clone(), Outcome::Passed, deterministic)
            })
            .collect();
        prop_assert_eq!(evaluate(&gate, &subject, &evidence).verdict, Verdict::Allow);
    }

    #[test]
    fn allow_requires_acceptable_valid_evidence_for_every_mandatory_rule(gate in gate(), ev in evidence_set()) {
        let subject = commit(0);
        let decision = evaluate(&gate, &subject, &ev);
        if decision.verdict == Verdict::Allow {
            for req in gate.requires.iter().filter(|r| r.requirement == Requirement::Mandatory) {
                let strict = gate.requires.iter().any(|r| r.rule == req.rule && !r.accept_non_deterministic);
                prop_assert!(ev.iter().any(|e| e.rule == req.rule
                    && e.subject == subject
                    && e.validate().is_ok()
                    && e.outcome.is_satisfying()
                    && e.assurance.is_some_and(|a| !strict || a.is_deterministic())));
                prop_assert!(!ev.iter().any(|e| e.rule == req.rule
                    && e.subject == subject
                    && e.validate().is_ok()
                    && e.outcome == Outcome::Failed));
            }
        }
    }

    #[test]
    fn a_valid_failure_on_a_mandatory_rule_always_blocks(gate in gate(), mut ev in evidence_set(), pick in 0..RULES.len(), a in assurance()) {
        let subject = commit(0);
        let mut gate = gate;
        gate.requires.push(GateRequirement { rule: rule(RULES[pick]), requirement: Requirement::Mandatory, accept_non_deterministic: false });
        ev.push(evidence(9_999, RULES[pick], subject.clone(), Outcome::Failed, a));
        prop_assert_eq!(evaluate(&gate, &subject, &ev).verdict, Verdict::Block);
    }

    #[test]
    fn evidence_order_does_not_matter(gate in gate(), ev in evidence_set().prop_shuffle()) {
        let subject = commit(0);
        let mut reversed = ev.clone();
        reversed.reverse();
        prop_assert_eq!(evaluate(&gate, &subject, &ev), evaluate(&gate, &subject, &reversed));
    }

    #[test]
    fn evidence_about_other_subjects_is_ignored(gate in gate(), ev in evidence_set()) {
        let subject = commit(0);
        let only_this: Vec<_> = ev.iter().filter(|e| e.subject == subject).cloned().collect();
        let mut a = evaluate(&gate, &subject, &ev);
        let mut b = evaluate(&gate, &subject, &only_this);
        a.rejected_evidence.clear();
        b.rejected_evidence.clear();
        prop_assert_eq!(a, b);
    }

    #[test]
    fn recommended_rules_never_change_the_verdict(gate in gate(), ev in evidence_set()) {
        let subject = commit(0);
        let mandatory_rules: Vec<_> = gate.requires.iter().filter(|r| r.requirement == Requirement::Mandatory).map(|r| r.rule.clone()).collect();
        let only_mandatory = GateSpec {
            id: gate.id.clone(),
            requires: gate.requires.iter().filter(|r| mandatory_rules.contains(&r.rule)).cloned().collect(),
        };
        prop_assert_eq!(evaluate(&gate, &subject, &ev).verdict, evaluate(&only_mandatory, &subject, &ev).verdict);
    }

    #[test]
    fn pending_approvals_never_allow(gate in gate(), ev in evidence_set(), reasons in prop::collection::vec("[a-z]{1,8}", 1..3)) {
        let subject = commit(0);
        let plain = evaluate(&gate, &subject, &ev);
        let approved = evaluate_with_approvals(&gate, &subject, &ev, reasons);
        prop_assert_ne!(approved.verdict, Verdict::Allow);
        if plain.verdict == Verdict::Block {
            prop_assert_eq!(approved.verdict, Verdict::Block);
        } else {
            prop_assert_eq!(approved.verdict, Verdict::RequireApproval);
        }
    }

    #[test]
    fn invalid_evidence_never_counts(gate in gate(), ev in evidence_set()) {
        let subject = commit(0);
        let decision = evaluate(&gate, &subject, &ev);
        for result in &decision.results {
            let cited = match &result.status {
                RequirementStatus::Satisfied { evidence }
                | RequirementStatus::Violated { evidence }
                | RequirementStatus::Untrusted { evidence }
                | RequirementStatus::Inconclusive { evidence } => evidence.clone(),
                RequirementStatus::Missing => std::collections::BTreeSet::default(),
            };
            prop_assert!(cited.is_disjoint(&decision.rejected_evidence));
        }
    }
}

#[test]
fn empty_gate_allows() {
    let gate = GateSpec {
        id: GateId::new("merge").unwrap(),
        requires: vec![],
    };
    assert_eq!(evaluate(&gate, &commit(0), &[]).verdict, Verdict::Allow);
}

#[test]
fn missing_mandatory_evidence_requires_verification() {
    let gate = GateSpec {
        id: GateId::new("merge").unwrap(),
        requires: vec![GateRequirement {
            rule: rule("arch.layers"),
            requirement: Requirement::Mandatory,
            accept_non_deterministic: false,
        }],
    };
    assert_eq!(
        evaluate(&gate, &commit(0), &[]).verdict,
        Verdict::RequireVerification
    );
}

#[test]
fn agent_assessment_alone_does_not_satisfy_a_strict_requirement() {
    let gate = GateSpec {
        id: GateId::new("merge").unwrap(),
        requires: vec![GateRequirement {
            rule: rule("arch.layers"),
            requirement: Requirement::Mandatory,
            accept_non_deterministic: false,
        }],
    };
    let ev = [evidence(
        1,
        "arch.layers",
        commit(0),
        Outcome::Passed,
        Assurance::AgentAssessed,
    )];
    let decision = evaluate(&gate, &commit(0), &ev);
    assert_eq!(decision.verdict, Verdict::RequireVerification);
    assert!(matches!(
        decision.results[0].status,
        RequirementStatus::Untrusted { .. }
    ));
}
