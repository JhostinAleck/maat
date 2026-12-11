use std::collections::BTreeMap;

use maat_domain::{GateId, PluginId, PolicyId, Requirement, RoutineId, RuleId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::date::Date;

pub const POLICY_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyDocument {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<PolicyId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extends: Vec<Extends>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plugins: BTreeMap<PluginId, PluginSpec>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<RuleId, RuleSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<ExceptionSpec>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gates: BTreeMap<GateId, GateDef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hooks: BTreeMap<HookEvent, Vec<RuleId>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub routines: BTreeMap<RoutineId, RoutineSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected: Vec<ProtectionSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing: Option<SigningSpec>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SigningSpec {
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted_keys: Vec<String>,
}

pub fn valid_key(key: &str) -> bool {
    key.strip_prefix("ed25519:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProtectedChanges {
    Weakening,
    Any,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProtectionSpec {
    #[schemars(length(min = 1))]
    pub paths: Vec<String>,
    pub changes: ProtectedChanges,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Extends {
    File(String),
    Package(PackageRef),
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct PackageRef {
    pub git: String,
    #[schemars(regex(pattern = r"^[0-9a-f]{40}$"))]
    pub rev: String,
    pub path: String,
    #[schemars(regex(pattern = r"^[0-9a-f]{64}$"))]
    pub sha256: String,
}

impl PackageRef {
    pub fn validate(&self) -> Result<(), String> {
        let hex = |s: &str, n: usize| {
            s.len() == n
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if !hex(&self.rev, 40) {
            return Err(format!(
                "`rev` must be a full 40-character commit id, not `{}`",
                self.rev
            ));
        }
        if !hex(&self.sha256, 64) {
            return Err(format!(
                "`sha256` must be 64 lowercase hex characters, not `{}`",
                self.sha256
            ));
        }
        if self.git.is_empty() || self.git.starts_with('-') || self.git.starts_with("ext::") {
            return Err(format!(
                "`git` is not an acceptable repository location: `{}`",
                self.git
            ));
        }
        if self.path.is_empty()
            || self.path.starts_with('/')
            || self.path.split('/').any(|p| p == "..")
        {
            return Err(format!(
                "`path` must be relative inside the package repository: `{}`",
                self.path
            ));
        }
        Ok(())
    }

    pub fn source(&self) -> String {
        format!(
            "{}@{}:{}",
            self.git,
            &self.rev[..12.min(self.rev.len())],
            self.path
        )
    }
}

pub const DEFAULT_MAX_ATTEMPTS: u32 = 3;
pub const DEFAULT_COOLDOWN_MINUTES: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoutineSpec {
    pub rules: Vec<RuleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_attempts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown_minutes: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dispatch: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub escalate: Vec<String>,
}

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Isolation {
    #[default]
    Sandbox,
    SandboxIfAvailable,
    None,
}

impl Isolation {
    pub fn is_default(&self) -> bool {
        *self == Self::Sandbox
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PluginSpec {
    #[schemars(length(min = 1))]
    pub command: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<String>,
    #[serde(default, skip_serializing_if = "Isolation::is_default")]
    pub isolation: Isolation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub write: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub network: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuleSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirement: Option<Requirement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExceptionSpec {
    pub rule: RuleId,
    #[schemars(length(min = 1))]
    pub paths: Vec<String>,
    pub reason: String,
    pub expires: Date,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GateDef {
    pub require: Vec<RuleId>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum HookEvent {
    #[serde(rename = "commit.before")]
    CommitBefore,
    #[serde(rename = "merge.before")]
    MergeBefore,
}

impl HookEvent {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommitBefore => "commit.before",
            Self::MergeBefore => "merge.before",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("{source_name}: {error}")]
    Toml {
        source_name: String,
        error: toml::de::Error,
    },
    #[error("{source_name}: unsupported version {found}; expected {POLICY_FORMAT_VERSION}")]
    Version { source_name: String, found: u32 },
}

pub fn parse(source_name: &str, text: &str) -> Result<PolicyDocument, ParseError> {
    let doc: PolicyDocument = toml::from_str(text).map_err(|error| ParseError::Toml {
        source_name: source_name.to_owned(),
        error,
    })?;
    if doc.version != POLICY_FORMAT_VERSION {
        return Err(ParseError::Version {
            source_name: source_name.to_owned(),
            found: doc.version,
        });
    }
    Ok(doc)
}
