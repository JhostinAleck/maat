use std::collections::{BTreeMap, BTreeSet};

use maat_domain::{Digest, GateId, PluginId, PolicyId, Requirement, RoutineId, RuleId};
use maat_trust::{GateRequirement, GateSpec};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::date::Date;
use crate::document::{
    ExceptionSpec, HookEvent, PluginSpec, PolicyDocument, ProtectedChanges, RoutineSpec, RuleSpec,
};

#[derive(Debug, Clone)]
pub struct Layer {
    pub source: String,
    pub document: PolicyDocument,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Origin {
    pub policy: PolicyId,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResolvedException {
    pub paths: Vec<String>,
    pub reason: String,
    pub expires: Date,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ResolvedRule {
    pub id: RuleId,
    pub plugin: PluginId,
    pub requirement: Requirement,
    pub locked: bool,
    pub config: serde_json::Value,
    pub defined_by: Origin,
    pub last_changed_by: Origin,
    pub exceptions: Vec<ResolvedException>,
    pub expired_exceptions: Vec<ResolvedException>,
    pub digest: Digest,
}

impl ResolvedRule {
    pub fn excluded_paths(&self) -> Vec<String> {
        self.exceptions
            .iter()
            .flat_map(|e| e.paths.iter().cloned())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResolvedPlugin {
    pub spec: PluginSpec,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResolvedProtection {
    pub paths: Vec<String>,
    pub changes: ProtectedChanges,
    pub reason: String,
    pub origin: Origin,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResolvedSigning {
    pub required: bool,
    pub trusted_keys: BTreeSet<String>,
}

impl ResolvedSigning {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ResolvedPolicy {
    pub plugins: BTreeMap<PluginId, ResolvedPlugin>,
    pub rules: BTreeMap<RuleId, ResolvedRule>,
    pub gates: BTreeMap<GateId, BTreeSet<RuleId>>,
    pub hooks: BTreeMap<HookEvent, BTreeSet<RuleId>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub routines: BTreeMap<RoutineId, RoutineSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected: Vec<ResolvedProtection>,
    #[serde(default, skip_serializing_if = "ResolvedSigning::is_default")]
    pub signing: ResolvedSigning,
}

impl ResolvedPolicy {
    pub fn gate_spec(&self, id: &GateId) -> Option<GateSpec> {
        let rules = self.gates.get(id)?;
        Some(GateSpec {
            id: id.clone(),
            requires: rules
                .iter()
                .filter_map(|rule| self.rules.get(rule))
                .map(|rule| GateRequirement {
                    rule: rule.id.clone(),
                    requirement: rule.requirement,
                    accept_non_deterministic: false,
                })
                .collect(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PolicyError {
    #[error("{source_name}: rule `{rule}` is locked by {locked_by} and cannot be changed")]
    LockedRuleChanged {
        rule: RuleId,
        source_name: String,
        locked_by: String,
    },
    #[error("{source_name}: rule `{rule}` is locked by {locked_by} and cannot receive exceptions")]
    ExceptionOnLockedRule {
        rule: RuleId,
        source_name: String,
        locked_by: String,
    },
    #[error("{source_name}: rule `{rule}` is defined without `{field}`")]
    MissingField {
        rule: RuleId,
        source_name: String,
        field: &'static str,
    },
    #[error(
        "{source_name}: plugin `{plugin}` is already defined by {defined_by} and cannot be redefined"
    )]
    PluginRedefined {
        plugin: PluginId,
        source_name: String,
        defined_by: String,
    },
    #[error("{source_name}: rule `{rule}` uses undefined plugin `{plugin}`")]
    UnknownPlugin {
        rule: RuleId,
        plugin: PluginId,
        source_name: String,
    },
    #[error("{source_name}: `{context}` references undefined rule `{rule}`")]
    UnknownRule {
        rule: RuleId,
        context: String,
        source_name: String,
    },
    #[error(
        "{source_name}: routine `{routine}` is already defined by {defined_by} and cannot be redefined"
    )]
    RoutineRedefined {
        routine: RoutineId,
        source_name: String,
        defined_by: String,
    },
    #[error("{source_name}: exception for `{rule}` needs a non-empty reason")]
    ExceptionWithoutReason { rule: RuleId, source_name: String },
    #[error("{source_name}: `{key}` is not a trusted key of the form ed25519:<64 lowercase hex>")]
    InvalidSigningKey { source_name: String, key: String },
    #[error("{source_name}: invalid protection: {message}")]
    InvalidProtection {
        source_name: String,
        message: String,
    },
}

fn origin(layer: &Layer) -> Origin {
    Origin {
        policy: layer
            .document
            .id
            .clone()
            .unwrap_or_else(PolicyId::repository),
        source: layer.source.clone(),
    }
}

struct Draft {
    plugin: Option<PluginId>,
    requirement: Option<Requirement>,
    locked: bool,
    locked_by: Option<String>,
    config: serde_json::Value,
    defined_by: Origin,
    last_changed_by: Origin,
}

fn rule_digest(
    rule: &RuleId,
    plugin: &PluginId,
    spec: &PluginSpec,
    requirement: Requirement,
    config: &serde_json::Value,
    excluded: &[String],
) -> Digest {
    let canonical = serde_json::json!({
        "rule": rule,
        "plugin": plugin,
        "command": spec.command,
        "requirement": requirement,
        "config": config,
        "exclude": excluded,
    });
    Digest::from_sha256(&Sha256::digest(canonical.to_string().as_bytes()).into())
}

#[derive(Default)]
struct Resolver {
    errors: Vec<PolicyError>,
    plugins: BTreeMap<PluginId, ResolvedPlugin>,
    drafts: BTreeMap<RuleId, Draft>,
    active: BTreeMap<RuleId, Vec<ResolvedException>>,
    expired: BTreeMap<RuleId, Vec<ResolvedException>>,
    gates: BTreeMap<GateId, BTreeSet<RuleId>>,
    hooks: BTreeMap<HookEvent, BTreeSet<RuleId>>,
    routines: BTreeMap<RoutineId, (RoutineSpec, String)>,
    protected: Vec<ResolvedProtection>,
    signing: ResolvedSigning,
}

impl Resolver {
    fn apply(&mut self, layer: &Layer, today: Date) {
        let here = origin(layer);
        self.apply_plugins(layer, &here);
        for (id, spec) in &layer.document.rules {
            self.apply_rule(layer, &here, id, spec);
        }
        for exception in &layer.document.exceptions {
            self.apply_exception(layer, &here, exception, today);
        }
        self.apply_protections(layer, &here);
        if let Some(signing) = &layer.document.signing {
            self.signing.required |= signing.required;
            for key in &signing.trusted_keys {
                if crate::document::valid_key(key) {
                    self.signing.trusted_keys.insert(key.clone());
                } else {
                    self.errors.push(PolicyError::InvalidSigningKey {
                        source_name: layer.source.clone(),
                        key: key.clone(),
                    });
                }
            }
        }
        for (gate, def) in &layer.document.gates {
            self.gates
                .entry(gate.clone())
                .or_default()
                .extend(def.require.iter().cloned());
        }
        for (event, rules) in &layer.document.hooks {
            self.hooks
                .entry(*event)
                .or_default()
                .extend(rules.iter().cloned());
        }
        for (id, spec) in &layer.document.routines {
            match self.routines.get(id) {
                Some((existing, defined_by)) if existing != spec => {
                    self.errors.push(PolicyError::RoutineRedefined {
                        routine: id.clone(),
                        source_name: layer.source.clone(),
                        defined_by: defined_by.clone(),
                    });
                }
                Some(_) => {}
                None => {
                    self.routines
                        .insert(id.clone(), (spec.clone(), layer.source.clone()));
                }
            }
        }
    }

    fn apply_plugins(&mut self, layer: &Layer, here: &Origin) {
        for (id, spec) in &layer.document.plugins {
            match self.plugins.get(id) {
                Some(existing) if existing.spec != *spec => {
                    self.errors.push(PolicyError::PluginRedefined {
                        plugin: id.clone(),
                        source_name: layer.source.clone(),
                        defined_by: existing.origin.source.clone(),
                    });
                }
                Some(_) => {}
                None => {
                    self.plugins.insert(
                        id.clone(),
                        ResolvedPlugin {
                            spec: spec.clone(),
                            origin: here.clone(),
                        },
                    );
                }
            }
        }
    }

    fn apply_rule(&mut self, layer: &Layer, here: &Origin, id: &RuleId, spec: &RuleSpec) {
        let Some(draft) = self.drafts.get_mut(id) else {
            let locked = spec.locked == Some(true);
            self.drafts.insert(
                id.clone(),
                Draft {
                    plugin: spec.plugin.clone(),
                    requirement: spec.requirement,
                    locked,
                    locked_by: locked.then(|| layer.source.clone()),
                    config: spec.config.clone().unwrap_or_else(|| serde_json::json!({})),
                    defined_by: here.clone(),
                    last_changed_by: here.clone(),
                },
            );
            return;
        };
        if let Some(locked_by) = &draft.locked_by {
            if draft.would_change(spec) {
                self.errors.push(PolicyError::LockedRuleChanged {
                    rule: id.clone(),
                    source_name: layer.source.clone(),
                    locked_by: locked_by.clone(),
                });
            }
            return;
        }
        if let Some(p) = &spec.plugin {
            draft.plugin = Some(p.clone());
        }
        if let Some(r) = spec.requirement {
            draft.requirement = Some(r);
        }
        if let Some(c) = &spec.config {
            draft.config = c.clone();
        }
        if spec.locked == Some(true) {
            draft.locked = true;
            draft.locked_by = Some(layer.source.clone());
        }
        draft.last_changed_by = here.clone();
    }

    fn apply_protections(&mut self, layer: &Layer, here: &Origin) {
        for spec in &layer.document.protected {
            let invalid = |message: String| PolicyError::InvalidProtection {
                source_name: layer.source.clone(),
                message,
            };
            if spec.paths.is_empty() {
                self.errors.push(invalid("`paths` is empty".into()));
                continue;
            }
            if spec.reason.trim().is_empty() {
                self.errors.push(invalid("`reason` is empty".into()));
                continue;
            }
            if let Err(message) = crate::protect::matcher(&spec.paths) {
                self.errors.push(invalid(message));
                continue;
            }
            self.protected.push(ResolvedProtection {
                paths: spec.paths.clone(),
                changes: spec.changes,
                reason: spec.reason.clone(),
                origin: here.clone(),
            });
        }
    }

    fn apply_exception(
        &mut self,
        layer: &Layer,
        here: &Origin,
        exception: &ExceptionSpec,
        today: Date,
    ) {
        let rule = exception.rule.clone();
        let source_name = layer.source.clone();
        let Some(draft) = self.drafts.get(&rule) else {
            self.errors.push(PolicyError::UnknownRule {
                rule,
                context: "exceptions".into(),
                source_name,
            });
            return;
        };
        if let Some(locked_by) = &draft.locked_by {
            let locked_by = locked_by.clone();
            self.errors.push(PolicyError::ExceptionOnLockedRule {
                rule,
                source_name,
                locked_by,
            });
            return;
        }
        if exception.reason.trim().is_empty() {
            self.errors
                .push(PolicyError::ExceptionWithoutReason { rule, source_name });
            return;
        }
        let resolved = ResolvedException {
            paths: exception.paths.clone(),
            reason: exception.reason.clone(),
            expires: exception.expires,
            origin: here.clone(),
        };
        let bucket = if exception.expires < today {
            &mut self.expired
        } else {
            &mut self.active
        };
        bucket.entry(rule).or_default().push(resolved);
    }

    fn finish(mut self, last_source: &str) -> Result<ResolvedPolicy, Vec<PolicyError>> {
        let mut rules = BTreeMap::new();
        for (id, draft) in std::mem::take(&mut self.drafts) {
            if let Some(rule) = self.finish_rule(id, draft) {
                rules.insert(rule.id.clone(), rule);
            }
        }
        let gate_refs = self.gates.iter().map(|(g, r)| (format!("gates.{g}"), r));
        let hook_refs = self
            .hooks
            .iter()
            .map(|(e, r)| (format!("hooks.{}", e.as_str()), r));
        let routine_rules: Vec<(String, BTreeSet<RuleId>)> = self
            .routines
            .iter()
            .map(|(id, (spec, _))| {
                (
                    format!("routines.{id}"),
                    spec.rules.iter().cloned().collect(),
                )
            })
            .collect();
        let routine_refs = routine_rules.iter().map(|(c, r)| (c.clone(), r));
        for (context, required) in gate_refs.chain(hook_refs).chain(routine_refs) {
            for rule in required.iter().filter(|r| !rules.contains_key(*r)) {
                self.errors.push(PolicyError::UnknownRule {
                    rule: rule.clone(),
                    context: context.clone(),
                    source_name: last_source.to_owned(),
                });
            }
        }
        if self.errors.is_empty() {
            Ok(ResolvedPolicy {
                plugins: self.plugins,
                rules,
                gates: self.gates,
                hooks: self.hooks,
                routines: self
                    .routines
                    .into_iter()
                    .map(|(id, (spec, _))| (id, spec))
                    .collect(),
                protected: self.protected,
                signing: self.signing,
            })
        } else {
            Err(self.errors)
        }
    }

    fn finish_rule(&mut self, id: RuleId, draft: Draft) -> Option<ResolvedRule> {
        let source_name = draft.defined_by.source.clone();
        let Some(plugin) = draft.plugin else {
            self.errors.push(PolicyError::MissingField {
                rule: id,
                source_name,
                field: "plugin",
            });
            return None;
        };
        let Some(requirement) = draft.requirement else {
            self.errors.push(PolicyError::MissingField {
                rule: id,
                source_name,
                field: "requirement",
            });
            return None;
        };
        let Some(plugin_spec) = self.plugins.get(&plugin).map(|p| p.spec.clone()) else {
            self.errors.push(PolicyError::UnknownPlugin {
                rule: id,
                plugin,
                source_name,
            });
            return None;
        };
        let exceptions = self.active.remove(&id).unwrap_or_default();
        let expired_exceptions = self.expired.remove(&id).unwrap_or_default();
        let excluded: Vec<String> = exceptions
            .iter()
            .flat_map(|e| e.paths.iter().cloned())
            .collect();
        let digest = rule_digest(
            &id,
            &plugin,
            &plugin_spec,
            requirement,
            &draft.config,
            &excluded,
        );
        Some(ResolvedRule {
            id,
            plugin,
            requirement,
            locked: draft.locked,
            config: draft.config,
            defined_by: draft.defined_by,
            last_changed_by: draft.last_changed_by,
            exceptions,
            expired_exceptions,
            digest,
        })
    }
}

impl Draft {
    fn would_change(&self, spec: &RuleSpec) -> bool {
        spec.plugin
            .as_ref()
            .is_some_and(|p| Some(p) != self.plugin.as_ref())
            || spec
                .requirement
                .is_some_and(|r| Some(r) != self.requirement)
            || spec.locked.is_some_and(|l| l != self.locked)
            || spec.config.as_ref().is_some_and(|c| *c != self.config)
    }
}

pub fn resolve(layers: &[Layer], today: Date) -> Result<ResolvedPolicy, Vec<PolicyError>> {
    let mut resolver = Resolver::default();
    for layer in layers {
        resolver.apply(layer, today);
    }
    resolver.finish(layers.last().map_or("", |l| l.source.as_str()))
}
