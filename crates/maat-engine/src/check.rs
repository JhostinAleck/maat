use std::time::{Instant, SystemTime, UNIX_EPOCH};

use maat_domain::{
    Diagnostic, Digest, Evidence, Outcome, PolicyRef, Reproduction, Requirement, RuleId, Scope,
    Severity, Subject, VerifierRef, evidence::EVIDENCE_SCHEMA_VERSION,
};
use maat_policy::{HookEvent, Origin, ResolvedPolicy, ResolvedRule};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::EngineError;
use crate::hash::sha256;
use crate::host::run_plugin;
use crate::store::EvidenceStore;
use crate::workspace::Workspace;

#[derive(Debug, Clone)]
pub enum Selection {
    All,
    Hook(HookEvent),
    Rules(Vec<RuleId>),
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RuleResult {
    pub requirement: Requirement,
    pub defined_by: Origin,
    pub last_changed_by: Origin,
    pub stored_at: String,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CheckReport {
    pub subject: Subject,
    pub results: Vec<RuleResult>,
}

impl CheckReport {
    pub fn mandatory(&self) -> impl Iterator<Item = &RuleResult> {
        self.results
            .iter()
            .filter(|r| r.requirement == Requirement::Mandatory)
    }
}

fn selected<'p>(
    policy: &'p ResolvedPolicy,
    selection: &Selection,
) -> Result<Vec<&'p ResolvedRule>, EngineError> {
    match selection {
        Selection::All => Ok(policy.rules.values().collect()),
        Selection::Hook(event) => Ok(policy.hooks.get(event).map_or_else(Vec::new, |ids| {
            ids.iter().filter_map(|id| policy.rules.get(id)).collect()
        })),
        Selection::Rules(ids) => ids
            .iter()
            .map(|id| {
                policy
                    .rules
                    .get(id)
                    .ok_or_else(|| EngineError::UnknownRule(id.to_string()))
            })
            .collect(),
    }
}

pub fn check(
    workspace: &Workspace,
    policy: &ResolvedPolicy,
    subject: &Subject,
    selection: &Selection,
    maat_exe: Option<&std::path::Path>,
) -> Result<CheckReport, EngineError> {
    let rules = selected(policy, selection)?;
    let evidence: Vec<Evidence> = std::thread::scope(|scope| {
        let handles: Vec<_> = rules
            .iter()
            .map(|rule| scope.spawn(|| evaluate_rule(workspace, policy, rule, subject, maat_exe)))
            .collect();
        handles
            .into_iter()
            .zip(&rules)
            .map(|(h, rule)| {
                h.join()
                    .unwrap_or_else(|_| failure(rule, subject, "plugin runner panicked".into(), 0))
            })
            .collect()
    });

    let store = EvidenceStore::open(&workspace.root);
    let signer = crate::signing::load_signer()?;
    let mut results = Vec::with_capacity(rules.len());
    for (rule, mut evidence) in rules.iter().zip(evidence) {
        if let Some(signer) = &signer {
            signer.sign(&mut evidence);
        }
        let stored = store.put(&evidence)?;
        let stored_at = stored
            .strip_prefix(&workspace.root)
            .unwrap_or(&stored)
            .to_string_lossy()
            .replace('\\', "/");
        results.push(RuleResult {
            requirement: rule.requirement,
            defined_by: rule.defined_by.clone(),
            last_changed_by: rule.last_changed_by.clone(),
            stored_at,
            evidence,
        });
    }
    Ok(CheckReport {
        subject: subject.clone(),
        results,
    })
}

fn evaluate_rule(
    workspace: &Workspace,
    policy: &ResolvedPolicy,
    rule: &ResolvedRule,
    subject: &Subject,
    maat_exe: Option<&std::path::Path>,
) -> Evidence {
    let started = Instant::now();
    let Some(plugin) = policy.plugins.get(&rule.plugin) else {
        return failure(
            rule,
            subject,
            format!("plugin `{}` is not defined", rule.plugin),
            0,
        );
    };
    let request = VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: rule.id.clone(),
        config: rule.config.clone(),
        root: workspace.root.to_string_lossy().into_owned(),
        exclude: rule.excluded_paths(),
    };
    let elapsed = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match run_plugin(&workspace.root, &plugin.spec, &request, maat_exe) {
        Ok(response) => from_response(rule, subject, response, elapsed()),
        Err(message) => failure(
            rule,
            subject,
            format!("plugin `{}` {message}", rule.plugin),
            elapsed(),
        ),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn placeholder() -> Digest {
    Digest::from_sha256(&[0; 32])
}

pub fn evidence_id(evidence: &Evidence) -> Digest {
    let mut unsealed = evidence.clone();
    unsealed.id = placeholder();
    unsealed.signature = None;
    let bytes = serde_json::to_vec(&unsealed).unwrap_or_default();
    sha256(&[&bytes])
}

fn seal(mut evidence: Evidence) -> Evidence {
    evidence.id = evidence_id(&evidence);
    evidence
}

fn base(
    rule: &ResolvedRule,
    subject: &Subject,
    version: String,
    engine: Option<String>,
    duration_ms: u64,
) -> Evidence {
    let subject_json = serde_json::to_vec(subject).unwrap_or_default();
    let inputs = sha256(&[
        rule.digest.as_str().as_bytes(),
        version.as_bytes(),
        engine.as_deref().unwrap_or("").as_bytes(),
        &subject_json,
    ]);
    Evidence {
        schema_version: EVIDENCE_SCHEMA_VERSION,
        id: placeholder(),
        rule: rule.id.clone(),
        policy: PolicyRef {
            id: rule.last_changed_by.policy.clone(),
            digest: rule.digest.clone(),
        },
        verifier: VerifierRef {
            plugin: rule.plugin.clone(),
            version,
            engine,
        },
        subject: subject.clone(),
        inputs,
        outcome: Outcome::Error,
        assurance: None,
        scope: Scope::default(),
        duration_ms,
        recorded_at_ms: now_ms(),
        diagnostics: Vec::new(),
        artifacts: Vec::new(),
        reproduce: Some(Reproduction {
            command: vec![
                "maat".into(),
                "check".into(),
                "--rule".into(),
                rule.id.to_string(),
            ],
            cwd: None,
        }),
        signature: None,
    }
}

fn failure(rule: &ResolvedRule, subject: &Subject, message: String, duration_ms: u64) -> Evidence {
    let mut evidence = base(rule, subject, "unknown".into(), None, duration_ms);
    evidence.diagnostics.push(Diagnostic {
        severity: Severity::Error,
        message,
        location: None,
        help: None,
        fingerprint: None,
    });
    seal(evidence)
}

fn from_response(
    rule: &ResolvedRule,
    subject: &Subject,
    response: VerifyResponse,
    duration_ms: u64,
) -> Evidence {
    let mut evidence = base(
        rule,
        subject,
        response.version,
        response.engine,
        duration_ms,
    );
    evidence.outcome = response.outcome;
    evidence.assurance = Some(response.assurance);
    evidence.scope = response.scope;
    evidence.scope.paths.retain(|p| !p.is_empty());
    evidence.diagnostics = response.diagnostics;
    if let Err(violations) = evidence.validate() {
        let reasons = violations
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        evidence.outcome = Outcome::Error;
        evidence.assurance = None;
        evidence.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            message: format!(
                "plugin `{}` returned an inconsistent result: {reasons}",
                rule.plugin
            ),
            location: None,
            help: None,
            fingerprint: None,
        });
    }
    seal(evidence)
}
