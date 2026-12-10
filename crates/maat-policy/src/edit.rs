use maat_domain::{Requirement, RuleId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

use crate::date::Date;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PolicyChange {
    SetRequirement {
        rule: RuleId,
        requirement: Requirement,
    },
    AddException {
        rule: RuleId,
        paths: Vec<String>,
        reason: String,
        expires: Date,
    },
}

const fn requirement_name(r: Requirement) -> &'static str {
    match r {
        Requirement::Mandatory => "mandatory",
        Requirement::Recommended => "recommended",
    }
}

fn table<'a>(parent: &'a mut Table, key: &str, implicit: bool) -> Result<&'a mut Table, String> {
    let item = parent.entry(key).or_insert_with(|| {
        let mut t = Table::new();
        t.set_implicit(implicit);
        Item::Table(t)
    });
    item.as_table_mut()
        .ok_or_else(|| format!("`{key}` is not a table in the policy file"))
}

fn apply(doc: &mut DocumentMut, change: &PolicyChange) -> Result<(), String> {
    match change {
        PolicyChange::SetRequirement { rule, requirement } => {
            let rules = table(doc.as_table_mut(), "rules", true)?;
            let entry = table(rules, rule.as_str(), false)?;
            entry["requirement"] = value(requirement_name(*requirement));
        }
        PolicyChange::AddException {
            rule,
            paths,
            reason,
            expires,
        } => {
            if paths.is_empty() || paths.iter().any(|p| p.trim().is_empty()) {
                return Err("an exception needs at least one non-empty path".into());
            }
            if reason.trim().is_empty() {
                return Err("an exception needs a reason".into());
            }
            let exceptions = doc
                .as_table_mut()
                .entry("exceptions")
                .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
            let list = exceptions
                .as_array_of_tables_mut()
                .ok_or("`exceptions` is not an array of tables in the policy file")?;
            let mut t = Table::new();
            t["rule"] = value(rule.as_str());
            t["paths"] = value(paths.iter().map(String::as_str).collect::<Array>());
            t["reason"] = value(reason.as_str());
            t["expires"] = value(expires.to_string());
            list.push(t);
        }
    }
    Ok(())
}

pub fn apply_changes(text: &str, changes: &[PolicyChange]) -> Result<String, String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("cannot parse the policy file: {e}"))?;
    for change in changes {
        apply(&mut doc, change)?;
    }
    Ok(doc.to_string())
}
