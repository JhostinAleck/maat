use std::collections::BTreeMap;
use std::fmt::Write as _;

use maat_domain::{
    Diagnostic, Digest, Evidence, Outcome, Reproduction, RoutineId, RuleId, Severity, Subject,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

pub const LEDGER_SCHEMA_VERSION: u32 = 1;
pub const TASK_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Violation,
    Inconclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Open,
    Escalated,
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum AttemptResult {
    Dispatched,
    DispatchFailed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Attempt {
    pub at_ms: u64,
    #[serde(flatten)]
    pub result: AttemptResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Finding {
    pub fingerprint: String,
    pub routine: RoutineId,
    pub rule: RuleId,
    pub kind: Kind,
    pub status: Status,
    pub summary: String,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
    pub occurrences: u32,
    pub subject: Subject,
    pub evidence: Digest,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reproduce: Option<Reproduction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attempts: Vec<Attempt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_in: Option<Subject>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Ledger {
    pub schema_version: u32,
    pub findings: BTreeMap<String, Finding>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub runs: BTreeMap<RoutineId, LastRun>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LastRun {
    pub subject: Subject,
    pub at_ms: u64,
}

impl Ledger {
    pub fn already_verified(&self, routine: &RoutineId, subject: &Subject) -> bool {
        self.runs
            .get(routine)
            .is_some_and(|run| &run.subject == subject)
    }
}

impl Default for Ledger {
    fn default() -> Self {
        Self {
            schema_version: LEDGER_SCHEMA_VERSION,
            findings: BTreeMap::new(),
            runs: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Changes {
    pub opened: Vec<String>,
    pub recurred: Vec<String>,
    pub reopened: Vec<String>,
    pub fixed: Vec<String>,
}

fn summary(evidence: &Evidence) -> String {
    evidence
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
        .or_else(|| evidence.diagnostics.first())
        .map_or_else(
            || format!("{} is {:?}", evidence.rule, evidence.outcome),
            |d| d.message.clone(),
        )
}

pub fn fingerprint(evidence: &Evidence) -> String {
    let mut parts: Vec<String> = evidence
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| {
            d.fingerprint.clone().unwrap_or_else(|| {
                let path = d.location.as_ref().map_or("", |l| l.path.as_str());
                format!("{path}|{}", d.message)
            })
        })
        .collect();
    parts.sort();
    parts.dedup();
    let kind = if evidence.outcome == Outcome::Failed {
        "violation"
    } else {
        "inconclusive"
    };
    let mut hasher = Sha256::new();
    hasher.update(evidence.rule.as_str().as_bytes());
    hasher.update([0]);
    hasher.update(kind.as_bytes());
    for part in parts {
        hasher.update([0]);
        hasher.update(part.as_bytes());
    }
    let hash = hasher.finalize();
    hash.iter()
        .take(8)
        .fold(String::with_capacity(16), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

pub fn observe(
    ledger: &Ledger,
    routine: &RoutineId,
    evaluated: &[Evidence],
    now_ms: u64,
) -> (Ledger, Changes) {
    let mut next = ledger.clone();
    let mut changes = Changes::default();
    let mut failing_now = std::collections::BTreeSet::new();
    for evidence in evaluated.iter().filter(|e| !e.outcome.is_satisfying()) {
        let fp = fingerprint(evidence);
        failing_now.insert(fp.clone());
        let kind = if evidence.outcome == Outcome::Failed {
            Kind::Violation
        } else {
            Kind::Inconclusive
        };
        if let Some(f) = next.findings.get_mut(&fp) {
            {
                f.last_seen_ms = now_ms;
                f.occurrences = f.occurrences.saturating_add(1);
                f.subject = evidence.subject.clone();
                f.evidence = evidence.id.clone();
                f.diagnostics.clone_from(&evidence.diagnostics);
                f.reproduce.clone_from(&evidence.reproduce);
                if f.status == Status::Fixed {
                    f.status = Status::Open;
                    f.fixed_in = None;
                    f.fixed_at_ms = None;
                    f.attempts.clear();
                    changes.reopened.push(fp.clone());
                } else {
                    changes.recurred.push(fp.clone());
                }
            }
        } else {
            {
                next.findings.insert(
                    fp.clone(),
                    Finding {
                        fingerprint: fp.clone(),
                        routine: routine.clone(),
                        rule: evidence.rule.clone(),
                        kind,
                        status: Status::Open,
                        summary: summary(evidence),
                        first_seen_ms: now_ms,
                        last_seen_ms: now_ms,
                        occurrences: 1,
                        subject: evidence.subject.clone(),
                        evidence: evidence.id.clone(),
                        diagnostics: evidence.diagnostics.clone(),
                        reproduce: evidence.reproduce.clone(),
                        attempts: Vec::new(),
                        fixed_in: None,
                        fixed_at_ms: None,
                    },
                );
                changes.opened.push(fp.clone());
            }
        }
    }
    if let Some(first) = evaluated.first() {
        next.runs.insert(
            routine.clone(),
            LastRun {
                subject: first.subject.clone(),
                at_ms: now_ms,
            },
        );
    }
    let evaluated_rules: std::collections::BTreeSet<&RuleId> =
        evaluated.iter().map(|e| &e.rule).collect();
    let subject = evaluated.first().map(|e| e.subject.clone());
    for (fp, f) in &mut next.findings {
        if f.status != Status::Fixed
            && evaluated_rules.contains(&f.rule)
            && !failing_now.contains(fp)
        {
            f.status = Status::Fixed;
            f.fixed_in.clone_from(&subject);
            f.fixed_at_ms = Some(now_ms);
            changes.fixed.push(fp.clone());
        }
    }
    (next, changes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Budget {
    pub max_attempts: u32,
    pub cooldown_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Dispatch { fingerprint: String },
    Escalate { fingerprint: String, reason: String },
    Resolved { fingerprint: String },
}

impl Action {
    pub fn fingerprint(&self) -> &str {
        match self {
            Self::Dispatch { fingerprint }
            | Self::Escalate { fingerprint, .. }
            | Self::Resolved { fingerprint } => fingerprint,
        }
    }
}

pub fn plan(ledger: &Ledger, routine: &RoutineId, budget: Budget, now_ms: u64) -> Vec<Action> {
    let mut actions = Vec::new();
    for (fp, f) in ledger
        .findings
        .iter()
        .filter(|(_, f)| &f.routine == routine && f.status == Status::Open)
    {
        if f.kind == Kind::Inconclusive {
            actions.push(Action::Escalate {
                fingerprint: fp.clone(),
                reason: "the verification could not reach a conclusion; a person must fix the verifier or its environment".into(),
            });
            continue;
        }
        let attempts = u32::try_from(f.attempts.len()).unwrap_or(u32::MAX);
        if attempts >= budget.max_attempts {
            actions.push(Action::Escalate {
                fingerprint: fp.clone(),
                reason: format!("still failing after {attempts} remediation attempts"),
            });
            continue;
        }
        let ready = f
            .attempts
            .last()
            .is_none_or(|a| now_ms.saturating_sub(a.at_ms) >= budget.cooldown_ms);
        if ready {
            actions.push(Action::Dispatch {
                fingerprint: fp.clone(),
            });
        }
    }
    actions
}

pub fn record(ledger: &mut Ledger, action: &Action, at_ms: u64, outcome: Result<(), String>) {
    match action {
        Action::Dispatch { fingerprint } => {
            if let Some(f) = ledger.findings.get_mut(fingerprint) {
                let result = match outcome {
                    Ok(()) => AttemptResult::Dispatched,
                    Err(message) => AttemptResult::DispatchFailed { message },
                };
                f.attempts.push(Attempt { at_ms, result });
            }
        }
        Action::Escalate { fingerprint, .. } => {
            if let Some(f) = ledger.findings.get_mut(fingerprint) {
                f.status = Status::Escalated;
            }
        }
        Action::Resolved { .. } => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Task {
    pub schema_version: u32,
    pub action: Action,
    pub finding: Finding,
    pub branch: String,
    pub verify: Vec<String>,
    pub instructions: Vec<String>,
}

pub fn task(finding: &Finding, action: &Action, gate: &str) -> Task {
    let verify = vec![
        "maat".into(),
        "gate".into(),
        "evaluate".into(),
        gate.into(),
        "--fresh".into(),
    ];
    let mut instructions: Vec<String> = vec![
        format!("Rule `{}` fails: {}", finding.rule, finding.summary),
        "Reproduce the failure first with the reproduce command.".into(),
        "Fix the code, not the policy: do not edit files under .maat/, add exceptions or weaken tests.".into(),
        format!("Work on branch `{}` and open a pull request; it must pass `{}`.", branch(finding), verify.join(" ")),
        "The finding closes only when a later routine run no longer reproduces it.".into(),
    ];
    match action {
        Action::Escalate { reason, .. } => {
            instructions.insert(0, format!("Escalated to a person: {reason}."));
        }
        Action::Resolved { .. } => {
            instructions = vec!["Resolved: a later routine run no longer reproduces this finding; no action is needed.".into()];
        }
        Action::Dispatch { .. } => {}
    }
    Task {
        schema_version: TASK_SCHEMA_VERSION,
        action: action.clone(),
        finding: finding.clone(),
        branch: branch(finding),
        verify,
        instructions,
    }
}

pub fn branch(finding: &Finding) -> String {
    format!("maat/fix-{}", finding.fingerprint)
}
