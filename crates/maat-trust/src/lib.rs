use std::collections::{BTreeMap, BTreeSet};

use maat_domain::{Digest, Evidence, GateId, Outcome, Requirement, RuleId, Subject};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GateSpec {
    pub id: GateId,
    pub requires: Vec<GateRequirement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GateRequirement {
    pub rule: RuleId,
    pub requirement: Requirement,
    #[serde(default)]
    pub accept_non_deterministic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Allow,
    Block,
    RequireApproval,
    RequireVerification,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RequirementStatus {
    Satisfied { evidence: BTreeSet<Digest> },
    Violated { evidence: BTreeSet<Digest> },
    Untrusted { evidence: BTreeSet<Digest> },
    Inconclusive { evidence: BTreeSet<Digest> },
    Missing,
}

impl RequirementStatus {
    pub const fn is_satisfied(&self) -> bool {
        match self {
            Self::Satisfied { .. } => true,
            Self::Violated { .. }
            | Self::Untrusted { .. }
            | Self::Inconclusive { .. }
            | Self::Missing => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RequirementResult {
    pub rule: RuleId,
    pub requirement: Requirement,
    pub accept_non_deterministic: bool,
    #[serde(flatten)]
    pub status: RequirementStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub gate: GateId,
    pub subject: Subject,
    pub verdict: Verdict,
    pub results: Vec<RequirementResult>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub rejected_evidence: BTreeSet<Digest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approval_reasons: Vec<String>,
}

struct Effective {
    requirement: Requirement,
    accept_non_deterministic: bool,
}

fn effective_requirements(gate: &GateSpec) -> BTreeMap<&RuleId, Effective> {
    let mut merged: BTreeMap<&RuleId, Effective> = BTreeMap::new();
    for req in &gate.requires {
        merged
            .entry(&req.rule)
            .and_modify(|e| {
                e.requirement = e.requirement.max(req.requirement);
                e.accept_non_deterministic &= req.accept_non_deterministic;
            })
            .or_insert(Effective {
                requirement: req.requirement,
                accept_non_deterministic: req.accept_non_deterministic,
            });
    }
    merged
}

fn status_for(relevant: &[&Evidence], accept_non_deterministic: bool) -> RequirementStatus {
    let ids = |pred: &dyn Fn(&Evidence) -> bool| -> BTreeSet<Digest> {
        relevant
            .iter()
            .filter(|e| pred(e))
            .map(|e| e.id.clone())
            .collect()
    };

    let violated = ids(&|e| e.outcome == Outcome::Failed);
    if !violated.is_empty() {
        return RequirementStatus::Violated { evidence: violated };
    }
    let satisfied = ids(&|e| {
        e.outcome.is_satisfying()
            && e.assurance
                .is_some_and(|a| accept_non_deterministic || a.is_deterministic())
    });
    if !satisfied.is_empty() {
        return RequirementStatus::Satisfied {
            evidence: satisfied,
        };
    }
    let untrusted = ids(&|e| e.outcome.is_satisfying());
    if !untrusted.is_empty() {
        return RequirementStatus::Untrusted {
            evidence: untrusted,
        };
    }
    let inconclusive = ids(&|_| true);
    if !inconclusive.is_empty() {
        return RequirementStatus::Inconclusive {
            evidence: inconclusive,
        };
    }
    RequirementStatus::Missing
}

pub fn evaluate(gate: &GateSpec, subject: &Subject, evidence: &[Evidence]) -> Decision {
    evaluate_with_approvals(gate, subject, evidence, Vec::new())
}

pub fn evaluate_with_approvals(
    gate: &GateSpec,
    subject: &Subject,
    evidence: &[Evidence],
    approval_reasons: Vec<String>,
) -> Decision {
    let (valid, rejected): (Vec<&Evidence>, Vec<&Evidence>) =
        evidence.iter().partition(|e| e.validate().is_ok());

    let results: Vec<RequirementResult> = effective_requirements(gate)
        .into_iter()
        .map(|(rule, eff)| {
            let relevant = valid
                .iter()
                .copied()
                .filter(|e| &e.rule == rule && &e.subject == subject)
                .collect::<Vec<_>>();
            RequirementResult {
                rule: rule.clone(),
                requirement: eff.requirement,
                accept_non_deterministic: eff.accept_non_deterministic,
                status: status_for(&relevant, eff.accept_non_deterministic),
            }
        })
        .collect();

    let mandatory = results
        .iter()
        .filter(|r| r.requirement == Requirement::Mandatory);
    let verdict = if mandatory
        .clone()
        .any(|r| matches!(r.status, RequirementStatus::Violated { .. }))
    {
        Verdict::Block
    } else if !approval_reasons.is_empty() {
        Verdict::RequireApproval
    } else if mandatory.clone().all(|r| r.status.is_satisfied()) {
        Verdict::Allow
    } else {
        Verdict::RequireVerification
    };

    Decision {
        gate: gate.id.clone(),
        subject: subject.clone(),
        verdict,
        results,
        rejected_evidence: rejected.into_iter().map(|e| e.id.clone()).collect(),
        approval_reasons,
    }
}
