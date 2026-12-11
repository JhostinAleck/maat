use std::collections::BTreeSet;

use maat_domain::{GateId, PluginId, Requirement, RuleId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::document::{HookEvent, ProtectedChanges};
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
    ProtectionRelaxed {
        paths: Vec<String>,
        changes: ProtectedChanges,
    },
    SignaturesNoLongerRequired,
    SignerTrusted {
        key: String,
    },
}

impl std::fmt::Display for Weakening {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RuleRemoved { rule } => write!(f, "rule `{rule}` was removed"),
            Self::RequirementLowered { rule, from, to } => {
                write!(f, "rule `{rule}` was lowered from {from:?} to {to:?}")
            }
            Self::RuleUnlocked { rule } => write!(f, "rule `{rule}` was unlocked"),
            Self::RulePluginChanged { rule, from, to } => {
                write!(
                    f,
                    "rule `{rule}` now runs plugin `{to}` instead of `{from}`"
                )
            }
            Self::RuleConfigChanged { rule } => write!(f, "configuration of rule `{rule}` changed"),
            Self::ExceptionAdded {
                rule,
                paths,
                reason,
            } => {
                write!(
                    f,
                    "new exception for `{rule}` on {} ({reason})",
                    paths.join(", ")
                )
            }
            Self::PluginChanged { plugin } => write!(f, "plugin `{plugin}` definition changed"),
            Self::PluginRemoved { plugin } => write!(f, "plugin `{plugin}` was removed"),
            Self::GateRemoved { gate } => write!(f, "gate `{gate}` was removed"),
            Self::GateRequirementRemoved { gate, rule } => {
                write!(f, "gate `{gate}` no longer requires `{rule}`")
            }
            Self::HookRuleRemoved { event, rule } => {
                write!(f, "hook `{}` no longer runs `{rule}`", event.as_str())
            }
            Self::SignaturesNoLongerRequired => {
                write!(f, "stored evidence no longer has to be signed")
            }
            Self::SignerTrusted { key } => write!(f, "evidence signed by `{key}` is now trusted"),
            Self::ProtectionRelaxed { paths, changes } => write!(
                f,
                "protection of {} ({changes:?} changes) was removed or relaxed",
                paths.join(", ")
            ),
        }
    }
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

    verification_weakenings(base, head, &mut found);

    found.into_iter().collect()
}

fn verification_weakenings(
    base: &ResolvedPolicy,
    head: &ResolvedPolicy,
    found: &mut BTreeSet<Weakening>,
) {
    if base.signing.required && !head.signing.required {
        found.insert(Weakening::SignaturesNoLongerRequired);
    }
    if base.signing.required {
        for key in head
            .signing
            .trusted_keys
            .difference(&base.signing.trusted_keys)
        {
            found.insert(Weakening::SignerTrusted { key: key.clone() });
        }
    }

    for before in &base.protected {
        let mut wanted = before.paths.clone();
        wanted.sort();
        let kept = head.protected.iter().any(|after| {
            let mut paths = after.paths.clone();
            paths.sort();
            paths == wanted && after.changes >= before.changes
        });
        if !kept {
            found.insert(Weakening::ProtectionRelaxed {
                paths: before.paths.clone(),
                changes: before.changes,
            });
        }
    }
}
