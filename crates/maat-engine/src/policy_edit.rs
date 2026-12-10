use maat_domain::{Requirement, RuleId};
use maat_policy::{
    Date, PolicyChange, ResolvedPolicy, Weakening, apply_changes, resolve, weakenings,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::{EngineError, io};
use crate::workspace::{CONFIG_FILE, Workspace, load_layers};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExceptionView {
    pub paths: Vec<String>,
    pub reason: String,
    pub expires: String,
    pub source: String,
    pub expired: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RuleView {
    pub id: RuleId,
    pub plugin: String,
    pub requirement: Requirement,
    pub locked: bool,
    pub defined_by: String,
    pub last_changed_by: String,
    pub exceptions: Vec<ExceptionView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PolicyView {
    pub file: String,
    pub editable: bool,
    pub rules: Vec<RuleView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyEditRequest {
    pub changes: Vec<PolicyChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PolicyEditResult {
    pub valid: bool,
    pub applied: bool,
    pub errors: Vec<String>,
    pub weakenings: Vec<Weakening>,
    pub descriptions: Vec<String>,
}

pub fn policy_view(policy: &ResolvedPolicy, editable: bool) -> PolicyView {
    let exception = |e: &maat_policy::ResolvedException, expired: bool| ExceptionView {
        paths: e.paths.clone(),
        reason: e.reason.clone(),
        expires: e.expires.to_string(),
        source: e.origin.source.clone(),
        expired,
    };
    PolicyView {
        file: CONFIG_FILE.to_owned(),
        editable,
        rules: policy
            .rules
            .values()
            .map(|r| RuleView {
                id: r.id.clone(),
                plugin: r.plugin.to_string(),
                requirement: r.requirement,
                locked: r.locked,
                defined_by: r.defined_by.source.clone(),
                last_changed_by: r.last_changed_by.source.clone(),
                exceptions: r
                    .exceptions
                    .iter()
                    .map(|e| exception(e, false))
                    .chain(r.expired_exceptions.iter().map(|e| exception(e, true)))
                    .collect(),
            })
            .collect(),
    }
}

fn evaluate(
    workspace: &Workspace,
    changes: &[PolicyChange],
    today: Date,
) -> Result<(Option<String>, PolicyEditResult), EngineError> {
    let path = workspace.root.join(CONFIG_FILE);
    let current = std::fs::read_to_string(&path).map_err(io(CONFIG_FILE.to_owned()))?;
    let before = workspace.load_policy(today)?;
    let text = match apply_changes(&current, changes) {
        Ok(text) => text,
        Err(message) => {
            return Ok((
                None,
                PolicyEditResult {
                    valid: false,
                    applied: false,
                    errors: vec![message],
                    weakenings: Vec::new(),
                    descriptions: Vec::new(),
                },
            ));
        }
    };
    let root = workspace.root.clone();
    let layers = load_layers(&|rel| {
        if rel == CONFIG_FILE {
            Ok(text.clone())
        } else {
            std::fs::read_to_string(root.join(rel)).map_err(io(rel.to_owned()))
        }
    });
    let outcome = match layers {
        Ok(layers) => resolve(&layers, today)
            .map_err(|errors| errors.iter().map(ToString::to_string).collect()),
        Err(e) => Err(vec![e.to_string()]),
    };
    Ok(match outcome {
        Ok(after) => (
            Some(text.clone()),
            PolicyEditResult {
                valid: true,
                applied: false,
                errors: Vec::new(),
                descriptions: weakenings(&before, &after)
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
                weakenings: weakenings(&before, &after),
            },
        ),
        Err(errors) => (
            None,
            PolicyEditResult {
                valid: false,
                applied: false,
                errors,
                weakenings: Vec::new(),
                descriptions: Vec::new(),
            },
        ),
    })
}

pub fn preview_policy_edit(
    workspace: &Workspace,
    changes: &[PolicyChange],
    today: Date,
) -> Result<PolicyEditResult, EngineError> {
    evaluate(workspace, changes, today).map(|(_, result)| result)
}

pub fn apply_policy_edit(
    workspace: &Workspace,
    changes: &[PolicyChange],
    today: Date,
) -> Result<PolicyEditResult, EngineError> {
    let (text, mut result) = evaluate(workspace, changes, today)?;
    if let Some(text) = text {
        let path = workspace.root.join(CONFIG_FILE);
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(io(CONFIG_FILE.to_owned()))?;
        std::fs::rename(&tmp, &path).map_err(io(CONFIG_FILE.to_owned()))?;
        result.applied = true;
    }
    Ok(result)
}
