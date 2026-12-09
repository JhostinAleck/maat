use std::collections::BTreeMap;

use maat_domain::{Diagnostic, Digest, Outcome, RuleId, Subject};
use maat_features::{DEFAULT_DIR, Feature, FeatureStatus, Repository, check_feature, load, status};
use maat_policy::ResolvedPolicy;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::EngineError;
use crate::store::EvidenceStore;
use crate::workspace::Workspace;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FeatureRule {
    pub rule: RuleId,
    pub defined: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Digest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FeatureReport {
    pub path: String,
    pub status: FeatureStatus,
    pub feature: Feature,
    pub rules: Vec<FeatureRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FeatureMapReport {
    pub subject: Subject,
    pub features: Vec<FeatureReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Diagnostic>,
}

pub fn feature_map(
    workspace: &Workspace,
    policy: &ResolvedPolicy,
    subject: &Subject,
) -> Result<FeatureMapReport, EngineError> {
    let map = load(&workspace.root, DEFAULT_DIR);
    let repo = Repository::scan(&workspace.root);
    let stored = EvidenceStore::open(&workspace.root)
        .for_subject(subject)?
        .evidence;
    let mut latest: BTreeMap<&RuleId, &maat_domain::Evidence> = BTreeMap::new();
    for e in &stored {
        let newer = latest
            .get(&e.rule)
            .is_none_or(|current| e.recorded_at_ms > current.recorded_at_ms);
        if newer {
            latest.insert(&e.rule, e);
        }
    }

    let features = map
        .features
        .iter()
        .map(|loaded| {
            let mut problems = check_feature(&repo, &map, loaded);
            let rules: Vec<FeatureRule> = loaded
                .feature
                .rules
                .iter()
                .map(|rule| {
                    let defined = policy.rules.contains_key(rule);
                    if !defined {
                        problems.push(Diagnostic {
                            severity: maat_domain::Severity::Error,
                            message: format!(
                                "`{}` cites rule `{rule}`, which the policy does not define",
                                loaded.feature.id
                            ),
                            location: Some(maat_domain::Location {
                                path: loaded.path.clone(),
                                start: None,
                                end: None,
                            }),
                            help: None,
                            fingerprint: None,
                        });
                    }
                    let evidence = latest.get(rule);
                    FeatureRule {
                        rule: rule.clone(),
                        defined,
                        outcome: evidence.map(|e| e.outcome),
                        evidence: evidence.map(|e| e.id.clone()),
                        diagnostics: evidence
                            .filter(|e| !e.outcome.is_satisfying())
                            .map_or_else(Vec::new, |e| e.diagnostics.clone()),
                    }
                })
                .collect();
            let outcomes: BTreeMap<RuleId, Option<Outcome>> =
                rules.iter().map(|r| (r.rule.clone(), r.outcome)).collect();
            FeatureReport {
                path: loaded.path.clone(),
                status: status(problems.len(), &outcomes),
                feature: loaded.feature.clone(),
                rules,
                problems,
            }
        })
        .collect();

    let mut problems = map.problems.clone();
    problems.extend(maat_features::map::dependency_cycles(&map));
    Ok(FeatureMapReport {
        subject: subject.clone(),
        features,
        problems,
    })
}
