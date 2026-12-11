#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::needless_pass_by_value,
    clippy::cloned_ref_to_slice_refs
)]

use maat_domain::{
    Assurance, Diagnostic, Digest, Evidence, Location, Outcome, PluginId, PolicyId, PolicyRef,
    Reproduction, RoutineId, RuleId, Scope, Severity, Subject, VerifierRef,
};
use maat_routines::{
    Action, Budget, Kind, Ledger, Status, fingerprint, observe, plan, record, task,
};
use proptest::prelude::*;

fn routine() -> RoutineId {
    RoutineId::new("nightly").unwrap()
}

fn evidence(rule: &str, outcome: Outcome, message: &str, id: u8, commit: u8) -> Evidence {
    let diagnostics = if outcome.is_satisfying() {
        vec![]
    } else {
        vec![Diagnostic {
            severity: if outcome == Outcome::Failed {
                Severity::Error
            } else {
                Severity::Warning
            },
            message: message.into(),
            location: Some(Location {
                path: "src/a.rs".into(),
                start: None,
                end: None,
            }),
            help: None,
            fingerprint: None,
        }]
    };
    Evidence {
        schema_version: 1,
        id: Digest::new(format!("sha256:{id:02x}")).unwrap(),
        rule: RuleId::new(rule).unwrap(),
        policy: PolicyRef {
            id: PolicyId::repository(),
            digest: Digest::new("sha256:aa").unwrap(),
        },
        verifier: VerifierRef {
            plugin: PluginId::new("command").unwrap(),
            version: "1".into(),
            engine: None,
        },
        subject: Subject::GitCommit {
            sha: format!("{commit:02x}").repeat(20),
        },
        inputs: Digest::new("sha256:bb").unwrap(),
        outcome,
        assurance: outcome.is_satisfying().then_some(Assurance::Tested),
        scope: Scope::default(),
        duration_ms: 1,
        recorded_at_ms: 1,
        diagnostics,
        artifacts: vec![],
        reproduce: Some(Reproduction {
            command: vec!["maat".into(), "check".into()],
            cwd: None,
        }),
        signature: None,
    }
}

const HOUR: u64 = 3_600_000;
const BUDGET: Budget = Budget {
    max_attempts: 2,
    cooldown_ms: HOUR,
};

#[test]
fn fingerprints_are_stable_across_runs_and_change_with_the_failure() {
    let a = evidence(
        "fuzz.props",
        Outcome::Failed,
        "minimal failing input: x = 3",
        1,
        1,
    );
    let b = evidence(
        "fuzz.props",
        Outcome::Failed,
        "minimal failing input: x = 3",
        9,
        2,
    );
    let c = evidence(
        "fuzz.props",
        Outcome::Failed,
        "minimal failing input: x = 4",
        1,
        1,
    );
    assert_eq!(fingerprint(&a), fingerprint(&b));
    assert_ne!(fingerprint(&a), fingerprint(&c));
    let inconclusive = evidence(
        "fuzz.props",
        Outcome::Error,
        "minimal failing input: x = 3",
        1,
        1,
    );
    assert_ne!(fingerprint(&a), fingerprint(&inconclusive));
}

#[test]
fn findings_open_recur_close_only_when_not_reproduced_and_reopen() {
    let failing = evidence("fuzz.props", Outcome::Failed, "boom", 1, 1);
    let fp = fingerprint(&failing);
    let (l1, c1) = observe(&Ledger::default(), &routine(), &[failing.clone()], 10);
    assert_eq!(c1.opened, [fp.clone()]);
    assert_eq!(l1.findings[&fp].status, Status::Open);

    let (l2, c2) = observe(&l1, &routine(), &[failing.clone()], 20);
    assert_eq!(c2.recurred, [fp.clone()]);
    assert_eq!(l2.findings[&fp].occurrences, 2);

    let (l3, c3) = observe(
        &l2,
        &routine(),
        &[evidence("other.rule", Outcome::Passed, "", 2, 3)],
        30,
    );
    assert!(
        c3.fixed.is_empty(),
        "a run that did not evaluate the rule cannot close the finding"
    );
    assert_eq!(l3.findings[&fp].status, Status::Open);

    let (l4, c4) = observe(
        &l3,
        &routine(),
        &[evidence("fuzz.props", Outcome::Passed, "", 3, 4)],
        40,
    );
    assert_eq!(c4.fixed, [fp.clone()]);
    assert_eq!(l4.findings[&fp].status, Status::Fixed);
    assert_eq!(l4.findings[&fp].fixed_at_ms, Some(40));

    let (l5, c5) = observe(&l4, &routine(), &[failing], 50);
    assert_eq!(c5.reopened, [fp.clone()]);
    assert_eq!(l5.findings[&fp].status, Status::Open);
    assert_eq!(l5.findings[&fp].attempts.len(), 0);
}

#[test]
fn dispatch_respects_cooldown_and_escalates_when_the_budget_runs_out() {
    let failing = evidence("fuzz.props", Outcome::Failed, "boom", 1, 1);
    let fp = fingerprint(&failing);
    let (mut ledger, _) = observe(&Ledger::default(), &routine(), &[failing], 0);

    let first = plan(&ledger, &routine(), BUDGET, 0);
    assert_eq!(
        first,
        [Action::Dispatch {
            fingerprint: fp.clone()
        }]
    );
    record(&mut ledger, &first[0], 0, Ok(()));
    assert_eq!(
        plan(&ledger, &routine(), BUDGET, HOUR - 1),
        [],
        "cooldown not over"
    );

    let second = plan(&ledger, &routine(), BUDGET, HOUR);
    record(
        &mut ledger,
        &second[0],
        HOUR,
        Err("agent unavailable".into()),
    );
    let third = plan(&ledger, &routine(), BUDGET, 2 * HOUR);
    assert!(
        matches!(&third[..], [Action::Escalate { reason, .. }] if reason.contains("after 2 remediation attempts"))
    );
    record(&mut ledger, &third[0], 2 * HOUR, Ok(()));
    assert_eq!(ledger.findings[&fp].status, Status::Escalated);
    assert_eq!(plan(&ledger, &routine(), BUDGET, 10 * HOUR), []);
}

#[test]
fn inconclusive_findings_go_to_a_person_not_an_agent() {
    let broken = evidence("fuzz.props", Outcome::Error, "cargo not found", 1, 1);
    let (ledger, _) = observe(&Ledger::default(), &routine(), &[broken], 0);
    let actions = plan(&ledger, &routine(), BUDGET, 0);
    assert!(matches!(&actions[..], [Action::Escalate { .. }]));
    assert_eq!(
        ledger.findings.values().next().unwrap().kind,
        Kind::Inconclusive
    );
}

#[test]
fn tasks_tell_the_agent_to_fix_code_not_policy_and_how_to_verify() {
    let failing = evidence("fuzz.props", Outcome::Failed, "boom", 1, 1);
    let (ledger, _) = observe(&Ledger::default(), &routine(), &[failing], 0);
    let finding = ledger.findings.values().next().unwrap();
    let t = task(
        finding,
        &Action::Dispatch {
            fingerprint: finding.fingerprint.clone(),
        },
        "merge",
    );
    assert_eq!(t.verify, ["maat", "gate", "evaluate", "merge", "--fresh"]);
    assert!(t.branch.starts_with("maat/fix-"));
    assert!(
        t.instructions
            .iter()
            .any(|i| i.contains("do not edit files under .maat/"))
    );
}

fn outcome() -> impl Strategy<Value = Outcome> {
    prop_oneof![
        Just(Outcome::Passed),
        Just(Outcome::Failed),
        Just(Outcome::Error),
        Just(Outcome::Unknown)
    ]
}

proptest! {
    #[test]
    fn only_a_run_that_stops_reproducing_can_fix(runs in prop::collection::vec(prop::collection::vec((0usize..3, outcome(), 0u8..3), 0..4), 1..6)) {
        let rules = ["a.x", "b.y", "c.z"];
        let mut ledger = Ledger::default();
        for (i, run) in runs.iter().enumerate() {
            let now = u64::try_from(i).unwrap() * 10 * HOUR;
            let evaluated: Vec<Evidence> = run.iter().map(|(r, o, m)| evidence(rules[*r], *o, &format!("m{m}"), 1, 1)).collect();
            let before = ledger.clone();
            let (next, changes) = observe(&before, &routine(), &evaluated, now);
            for fp in &changes.fixed {
                let rule = &before.findings[fp].rule;
                prop_assert!(evaluated.iter().any(|e| &e.rule == rule));
                prop_assert!(!evaluated.iter().any(|e| !e.outcome.is_satisfying() && &fingerprint(e) == fp));
            }
            ledger = next;
            let statuses: Vec<Status> = ledger.findings.values().map(|f| f.status).collect();
            for action in plan(&ledger, &routine(), BUDGET, now) {
                record(&mut ledger, &action, now, Ok(()));
            }
            for (status, f) in statuses.iter().zip(ledger.findings.values()) {
                prop_assert!(!(f.status == Status::Fixed && *status != Status::Fixed), "dispatch and escalation never fix");
            }
        }
    }
}

#[test]
fn a_routine_remembers_which_subject_it_verified() {
    let (ledger, _) = observe(
        &Ledger::default(),
        &routine(),
        &[evidence("tests.rust", Outcome::Passed, "", 1, 1)],
        0,
    );
    let verified = evidence("tests.rust", Outcome::Passed, "", 1, 1).subject;
    let moved = evidence("tests.rust", Outcome::Passed, "", 1, 2).subject;
    assert!(ledger.already_verified(&routine(), &verified));
    assert!(!ledger.already_verified(&routine(), &moved));
    assert!(!ledger.already_verified(&RoutineId::new("weekly").unwrap(), &verified));
    assert!(!Ledger::default().already_verified(&routine(), &verified));
}

#[test]
fn findings_are_summarized_by_their_first_error() {
    let mut failed = evidence("tests.rust", Outcome::Failed, "x = 3 breaks it", 1, 1);
    failed.diagnostics.insert(
        0,
        Diagnostic {
            severity: Severity::Warning,
            message: "slow test".into(),
            location: None,
            help: None,
            fingerprint: None,
        },
    );
    let (ledger, _) = observe(&Ledger::default(), &routine(), &[failed], 0);
    let finding = ledger.findings.values().next().unwrap();
    assert_eq!(finding.summary, "x = 3 breaks it");
    let (ledger, _) = observe(
        &Ledger::default(),
        &routine(),
        &[evidence(
            "tests.rust",
            Outcome::Unknown,
            "runner crashed",
            1,
            1,
        )],
        0,
    );
    assert_eq!(
        ledger.findings.values().next().unwrap().summary,
        "runner crashed"
    );
}

#[test]
fn violations_and_inconclusive_runs_never_share_a_fingerprint() {
    let failed = evidence("tests.rust", Outcome::Failed, "boom", 1, 1);
    let mut inconclusive = evidence("tests.rust", Outcome::Error, "boom", 1, 1);
    inconclusive.diagnostics[0].severity = Severity::Error;
    assert_ne!(fingerprint(&failed), fingerprint(&inconclusive));
}

#[test]
fn every_action_names_its_finding() {
    for action in [
        Action::Dispatch {
            fingerprint: "a1".into(),
        },
        Action::Escalate {
            fingerprint: "a1".into(),
            reason: "r".into(),
        },
        Action::Resolved {
            fingerprint: "a1".into(),
        },
    ] {
        assert_eq!(action.fingerprint(), "a1");
    }
}

#[test]
fn fingerprints_are_stable_across_versions() {
    assert_eq!(
        fingerprint(&evidence("tests.rust", Outcome::Failed, "boom", 1, 1)),
        "bcdaf1cd0f5d2a63"
    );
}
