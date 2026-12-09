use std::collections::BTreeMap;

use maat_domain::{Outcome, RuleId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FeatureStatus {
    Broken,
    Failing,
    Verified,
    Unverified,
}

pub fn status(anchor_problems: usize, rules: &BTreeMap<RuleId, Option<Outcome>>) -> FeatureStatus {
    if anchor_problems > 0 {
        FeatureStatus::Broken
    } else if rules.values().any(|o| *o == Some(Outcome::Failed)) {
        FeatureStatus::Failing
    } else if !rules.is_empty()
        && rules
            .values()
            .all(|o| o.is_some_and(Outcome::is_satisfying))
    {
        FeatureStatus::Verified
    } else {
        FeatureStatus::Unverified
    }
}
