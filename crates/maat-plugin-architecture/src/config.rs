use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(one) => vec![one],
            Self::Many(many) => many,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayersConfig {
    pub layers: BTreeMap<String, OneOrMany>,
    #[serde(default)]
    pub allow: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub deny_packages: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub ignore_dynamic_imports: bool,
}

impl LayersConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.layers.is_empty() {
            return Err("`layers` must declare at least one layer".into());
        }
        let known = |name: &String| self.layers.contains_key(name);
        for (from, targets) in &self.allow {
            if !known(from) {
                return Err(format!("`allow` refers to unknown layer `{from}`"));
            }
            if let Some(unknown) = targets.iter().find(|t| !known(t)) {
                return Err(format!(
                    "`allow.{from}` refers to unknown layer `{unknown}`"
                ));
            }
        }
        if let Some(unknown) = self.deny_packages.keys().find(|l| !known(l)) {
            return Err(format!(
                "`deny_packages` refers to unknown layer `{unknown}`"
            ));
        }
        Ok(())
    }
}
