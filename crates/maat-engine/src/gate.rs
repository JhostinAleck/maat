use maat_domain::{Evidence, GateId, Subject};
use maat_policy::{
    Date, ProtectedChange, ResolvedPolicy, Weakening, protected_changes, resolve, weakenings,
};
use maat_trust::{Decision, evaluate_with_approvals};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use std::path::Path;

use crate::check::{Selection, check};
use crate::error::EngineError;
use crate::protect::protected_diff;
use crate::store::EvidenceStore;
use crate::subject::git;
use crate::workspace::{CONFIG_FILE, Workspace, load_layers};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GateReport {
    pub decision: Decision,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weakenings: Vec<Weakening>,
    pub policy_changes_approved: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected_changes: Vec<ProtectedChange>,
    pub verification_changes_approved: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected_evidence_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<Evidence>,
    pub fresh: bool,
}

#[derive(Debug)]
pub enum EvidenceSource<'a> {
    Store,
    Fresh { maat_exe: Option<&'a Path> },
}

#[derive(Debug)]
pub struct GateRequest<'a> {
    pub gate: &'a GateId,
    pub base: Option<&'a str>,
    pub policy_changes_approved: bool,
    pub verification_changes_approved: bool,
    pub source: EvidenceSource<'a>,
}

pub fn evaluate_gate(
    workspace: &Workspace,
    policy: &ResolvedPolicy,
    subject: &Subject,
    request: &GateRequest<'_>,
    today: Date,
) -> Result<GateReport, EngineError> {
    let spec = policy
        .gate_spec(request.gate)
        .ok_or_else(|| EngineError::UnknownGate(request.gate.to_string()))?;
    let (evidence, rejected_files) = match request.source {
        EvidenceSource::Store => {
            let loaded = EvidenceStore::open(&workspace.root).for_subject(subject)?;
            let mut rejected = loaded.rejected;
            let evidence = if policy.signing.required {
                let trusted = &policy.signing.trusted_keys;
                loaded
                    .evidence
                    .into_iter()
                    .filter(|e| match crate::signing::verify(e, trusted) {
                        Ok(()) => true,
                        Err(reason) => {
                            rejected.push(format!("{} for {}: {reason}", e.id, e.rule));
                            false
                        }
                    })
                    .collect()
            } else {
                loaded.evidence
            };
            (evidence, rejected)
        }
        EvidenceSource::Fresh { maat_exe } => {
            let rules = spec.requires.iter().map(|r| r.rule.clone()).collect();
            let report = check(
                workspace,
                policy,
                subject,
                &Selection::Rules(rules),
                maat_exe,
            )?;
            (
                report.results.into_iter().map(|r| r.evidence).collect(),
                Vec::new(),
            )
        }
    };
    let (found, protected) = match request.base {
        Some(base) => {
            let before = base_policy(workspace, base, today)?;
            let mut protections = policy.protected.clone();
            for p in before.iter().flat_map(|b| b.protected.iter()) {
                if !protections.contains(p) {
                    protections.push(p.clone());
                }
            }
            let diffs = protected_diff(workspace, base, &protections)?;
            (
                before.map_or_else(Vec::new, |b| weakenings(&b, policy)),
                protected_changes(&protections, &diffs),
            )
        }
        None => (Vec::new(), Vec::new()),
    };
    let mut reasons: Vec<String> = Vec::new();
    if !request.policy_changes_approved {
        reasons.extend(found.iter().map(ToString::to_string));
    }
    if !request.verification_changes_approved {
        reasons.extend(protected.iter().map(ToString::to_string));
    }
    let decision = evaluate_with_approvals(&spec, subject, &evidence, reasons);
    let findings = evidence
        .iter()
        .filter(|e| e.validate().is_ok() && !e.outcome.is_satisfying())
        .filter(|e| decision.results.iter().any(|r| r.rule == e.rule))
        .cloned()
        .collect();
    Ok(GateReport {
        decision,
        findings,
        weakenings: found,
        policy_changes_approved: request.policy_changes_approved,
        protected_changes: protected,
        verification_changes_approved: request.verification_changes_approved,
        rejected_evidence_files: rejected_files,
        fresh: matches!(request.source, EvidenceSource::Fresh { .. }),
    })
}

pub fn base_policy(
    workspace: &Workspace,
    base: &str,
    today: Date,
) -> Result<Option<ResolvedPolicy>, EngineError> {
    let commit = format!("{base}^{{commit}}");
    git(
        &workspace.root,
        &["rev-parse", "--verify", "--quiet", &commit],
    )?;
    let config_at_base = format!("{base}:{CONFIG_FILE}");
    if git(&workspace.root, &["cat-file", "-e", &config_at_base]).is_err() {
        return Ok(None);
    }
    let root = workspace.root.clone();
    let layers = load_layers(&|rel| {
        let object = format!("{base}:{rel}");
        let bytes = git(&root, &["show", &object])?;
        String::from_utf8(bytes).map_err(|e| EngineError::Git {
            args: format!("show {object}"),
            message: e.to_string(),
        })
    })?;
    resolve(&layers, today)
        .map(Some)
        .map_err(EngineError::Policy)
}
