use maat_domain::{Evidence, GateId, RuleId, Subject};
use maat_policy::{HookEvent, ResolvedPlugin, ResolvedPolicy, ResolvedRule};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::EngineError;
use crate::store::EvidenceStore;
use crate::workspace::Workspace;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Explanation {
    pub rule: ResolvedRule,
    pub plugin: ResolvedPlugin,
    pub gates: Vec<GateId>,
    pub hooks: Vec<HookEvent>,
    pub subject: Subject,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<Evidence>,
}

pub fn explain(
    workspace: &Workspace,
    policy: &ResolvedPolicy,
    subject: &Subject,
    rule: &RuleId,
) -> Result<Explanation, EngineError> {
    let resolved = policy
        .rules
        .get(rule)
        .ok_or_else(|| EngineError::UnknownRule(rule.to_string()))?;
    let plugin = policy
        .plugins
        .get(&resolved.plugin)
        .ok_or_else(|| EngineError::UnknownRule(rule.to_string()))?;
    let gates = policy
        .gates
        .iter()
        .filter(|(_, rules)| rules.contains(rule))
        .map(|(g, _)| g.clone())
        .collect();
    let hooks = policy
        .hooks
        .iter()
        .filter(|(_, rules)| rules.contains(rule))
        .map(|(e, _)| *e)
        .collect();
    let latest = EvidenceStore::open(&workspace.root)
        .for_subject(subject)?
        .evidence
        .into_iter()
        .filter(|e| &e.rule == rule)
        .max_by_key(|e| e.recorded_at_ms);
    Ok(Explanation {
        rule: resolved.clone(),
        plugin: plugin.clone(),
        gates,
        hooks,
        subject: subject.clone(),
        latest,
    })
}
