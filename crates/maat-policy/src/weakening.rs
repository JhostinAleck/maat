use std::collections::BTreeSet;

use maat_domain::{GateId, PluginId, Requirement, RuleId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::document::HookEvent;
use crate::resolve::ResolvedPolicy;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Weakening {
    RuleRemoved {
        rule: RuleId,
    },
    RequirementLowered {
        rule: RuleId,
        from: Requirement,
        to: Requirement,
    },
    RuleUnlocked {
        rule: RuleId,
    },
    RulePluginChanged {
        rule: RuleId,
        from: PluginId,
        to: PluginId,
    },
    RuleConfigChanged {
        rule: RuleId,
    },
    ExceptionAdded {
        rule: RuleId,
        paths: Vec<String>,
        reason: String,
    },
    PluginChanged {
        plugin: PluginId,
    },
    PluginRemoved {
        plugin: PluginId,
    },
    GateRemoved {
        gate: GateId,
    },
    GateRequirementRemoved {
        gate: GateId,
        rule: RuleId,
    },
    HookRuleRemoved {
        event: HookEvent,
        rule: RuleId,
    },
}

pub fn weakenings(base: &ResolvedPolicy, head: &ResolvedPolicy) -> Vec<Weakening> {
    let mut found = BTreeSet::new();

    for (id, before) in &base.rules {
        let Some(after) = head.rules.get(id) else {
            found.insert(Weakening::RuleRemoved { rule: id.clone() });
            continue;
        };
        if after.requirement < before.requirement {
            found.insert(Weakening::RequirementLowered {
                rule: id.clone(),
                from: before.requirement,
                to: after.requirement,
            });
        }
        if before.locked && !after.locked {
            found.insert(Weakening::RuleUnlocked { rule: id.clone() });
        }
        if before.plugin != after.plugin {
            found.insert(Weakening::RulePluginChanged {
                rule: id.clone(),
                from: before.plugin.clone(),
                to: after.plugin.clone(),
            });
        }
        if before.config != after.config {
            found.insert(Weakening::RuleConfigChanged { rule: id.clone() });
        }
        for exception in &after.exceptions {
            let existed = before.exceptions.iter().any(|e| {
                e.paths == exception.paths
                    && e.reason == exception.reason
                    && e.expires >= exception.expires
            });
            if !existed {
                found.insert(Weakening::ExceptionAdded {
                    rule: id.clone(),
                    paths: exception.paths.clone(),
                    reason: exception.reason.clone(),
                });
            }
        }
    }

    for (id, before) in &base.plugins {
        match head.plugins.get(id) {
            None => {
                found.insert(Weakening::PluginRemoved { plugin: id.clone() });
            }
            Some(after) if after.spec != before.spec => {
                found.insert(Weakening::PluginChanged { plugin: id.clone() });
            }
            Some(_) => {}
        }
    }

    for (gate, before) in &base.gates {
        let Some(after) = head.gates.get(gate) else {
            found.insert(Weakening::GateRemoved { gate: gate.clone() });
            continue;
        };
        for rule in before.difference(after) {
            found.insert(Weakening::GateRequirementRemoved {
                gate: gate.clone(),
                rule: rule.clone(),
            });
        }
    }

    for (event, before) in &base.hooks {
        let after = head.hooks.get(event).cloned().unwrap_or_default();
        for rule in before.difference(&after) {
            found.insert(Weakening::HookRuleRemoved {
                event: *event,
                rule: rule.clone(),
            });
        }
    }

    found.into_iter().collect()
}
