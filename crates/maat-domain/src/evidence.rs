use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::diagnostic::{Diagnostic, Severity};
use crate::id::{FeatureId, PluginId, PolicyId, RuleId};
use crate::outcome::{Assurance, Outcome};

pub const EVIDENCE_SCHEMA_VERSION: u32 = 1;

pub const DIGEST_PATTERN: &str = r"^[a-z0-9]+:[0-9a-f]+$";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid digest {value:?}: expected `<algorithm>:<lowercase hex>`")]
pub struct InvalidDigest {
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Digest(String);

impl Digest {
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidDigest> {
        let value = value.into();
        let valid = value.split_once(':').is_some_and(|(algorithm, hex)| {
            !algorithm.is_empty()
                && algorithm
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                && !hex.is_empty()
                && hex.len() % 2 == 0
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        });
        if valid {
            Ok(Self(value))
        } else {
            Err(InvalidDigest { value })
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn from_sha256(hash: &[u8; 32]) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(7 + 64);
        out.push_str("sha256:");
        for byte in hash {
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        Self(out)
    }
}

impl TryFrom<String> for Digest {
    type Error = InvalidDigest;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Digest> for String {
    fn from(digest: Digest) -> Self {
        digest.0
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

impl JsonSchema for Digest {
    fn schema_name() -> Cow<'static, str> {
        "Digest".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "pattern": DIGEST_PATTERN })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Subject {
    GitCommit {
        #[schemars(regex(pattern = r"^([0-9a-f]{40}|[0-9a-f]{64})$"))]
        sha: String,
    },
    WorkingTree {
        digest: Digest,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyRef {
    pub id: PolicyId,
    pub digest: Digest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifierRef {
    pub plugin: PluginId,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<FeatureId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub name: String,
    pub path: String,
    pub digest: Digest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reproduction {
    #[schemars(length(min = 1))]
    pub command: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub schema_version: u32,
    pub id: Digest,
    pub rule: RuleId,
    pub policy: PolicyRef,
    pub verifier: VerifierRef,
    pub subject: Subject,
    pub inputs: Digest,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assurance: Option<Assurance>,
    #[serde(default)]
    pub scope: Scope,
    pub duration_ms: u64,
    pub recorded_at_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<Artifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reproduce: Option<Reproduction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<EvidenceSignature>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvidenceSignature {
    pub key: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EvidenceViolation {
    #[error("unsupported schema_version {found}; expected {EVIDENCE_SCHEMA_VERSION}")]
    UnsupportedSchemaVersion { found: u32 },
    #[error("outcome `failed` requires at least one diagnostic with severity `error`")]
    FailureWithoutError,
    #[error("outcome `{0:?}` requires at least one diagnostic explaining why")]
    InconclusiveWithoutReason(Outcome),
    #[error("outcome `passed` cannot carry diagnostics with severity `error`")]
    PassWithError,
    #[error("outcome `failed` requires reproduction instructions")]
    FailureWithoutReproduction,
    #[error("a satisfying outcome must declare its assurance")]
    SatisfyingWithoutAssurance,
}

impl Evidence {
    pub fn validate(&self) -> Result<(), Vec<EvidenceViolation>> {
        let has_error = self
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error);
        let mut violations = Vec::new();
        if self.schema_version != EVIDENCE_SCHEMA_VERSION {
            violations.push(EvidenceViolation::UnsupportedSchemaVersion {
                found: self.schema_version,
            });
        }
        if self.outcome.is_satisfying() && self.assurance.is_none() {
            violations.push(EvidenceViolation::SatisfyingWithoutAssurance);
        }
        match self.outcome {
            Outcome::Failed => {
                if !has_error {
                    violations.push(EvidenceViolation::FailureWithoutError);
                }
                if self.reproduce.is_none() {
                    violations.push(EvidenceViolation::FailureWithoutReproduction);
                }
            }
            Outcome::Unknown | Outcome::Error => {
                if self.diagnostics.is_empty() {
                    violations.push(EvidenceViolation::InconclusiveWithoutReason(self.outcome));
                }
            }
            Outcome::Passed => {
                if has_error {
                    violations.push(EvidenceViolation::PassWithError);
                }
            }
            Outcome::Skipped | Outcome::NotApplicable => {}
        }
        if violations.is_empty() {
            Ok(())
        } else {
            Err(violations)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_constructor_produces_valid_digests() {
        let d = Digest::from_sha256(&[0xab; 32]);
        assert!(Digest::new(d.as_str()).is_ok());
        assert_eq!(d.as_str().len(), "sha256:".len() + 64);
    }

    fn evidence(outcome: Outcome, severity: Option<Severity>) -> Evidence {
        Evidence {
            schema_version: EVIDENCE_SCHEMA_VERSION,
            id: Digest::from_sha256(&[1; 32]),
            rule: crate::RuleId::new("tests.unit").unwrap_or_else(|_| unreachable!()),
            policy: PolicyRef {
                id: crate::PolicyId::repository(),
                digest: Digest::from_sha256(&[2; 32]),
            },
            verifier: VerifierRef {
                plugin: crate::PluginId::new("command").unwrap_or_else(|_| unreachable!()),
                version: "1".into(),
                engine: None,
            },
            subject: Subject::GitCommit {
                sha: "ab".repeat(20),
            },
            inputs: Digest::from_sha256(&[3; 32]),
            outcome,
            assurance: outcome.is_satisfying().then_some(Assurance::Tested),
            scope: Scope::default(),
            duration_ms: 1,
            recorded_at_ms: 1,
            diagnostics: severity
                .map(|severity| Diagnostic {
                    severity,
                    message: "why".into(),
                    location: None,
                    help: None,
                    fingerprint: None,
                })
                .into_iter()
                .collect(),
            artifacts: Vec::new(),
            reproduce: Some(Reproduction {
                command: vec!["maat".into()],
                cwd: None,
            }),
            signature: None,
        }
    }

    fn violations(e: &Evidence) -> Vec<EvidenceViolation> {
        e.validate().err().unwrap_or_default()
    }

    #[test]
    fn honest_evidence_is_valid() {
        for (outcome, severity) in [
            (Outcome::Passed, None),
            (Outcome::Passed, Some(Severity::Warning)),
            (Outcome::Failed, Some(Severity::Error)),
            (Outcome::Unknown, Some(Severity::Warning)),
            (Outcome::Error, Some(Severity::Error)),
            (Outcome::Skipped, None),
            (Outcome::NotApplicable, None),
        ] {
            assert_eq!(violations(&evidence(outcome, severity)), [], "{outcome:?}");
        }
    }

    #[test]
    fn contradictory_evidence_is_rejected() {
        assert_eq!(
            violations(&evidence(Outcome::Passed, Some(Severity::Error))),
            [EvidenceViolation::PassWithError]
        );
        assert_eq!(
            violations(&evidence(Outcome::Failed, Some(Severity::Warning))),
            [EvidenceViolation::FailureWithoutError]
        );
        let mut silent = evidence(Outcome::Failed, Some(Severity::Error));
        silent.reproduce = None;
        assert_eq!(
            violations(&silent),
            [EvidenceViolation::FailureWithoutReproduction]
        );
        for outcome in [Outcome::Unknown, Outcome::Error] {
            assert_eq!(
                violations(&evidence(outcome, None)),
                [EvidenceViolation::InconclusiveWithoutReason(outcome)]
            );
        }
        let mut unqualified = evidence(Outcome::Passed, None);
        unqualified.assurance = None;
        unqualified.schema_version = 99;
        assert_eq!(
            violations(&unqualified),
            [
                EvidenceViolation::UnsupportedSchemaVersion { found: 99 },
                EvidenceViolation::SatisfyingWithoutAssurance
            ]
        );
    }

    #[test]
    fn digests_render_and_describe_themselves() {
        let d = Digest::from_sha256(&[0xab; 32]);
        assert_eq!(d.to_string(), d.as_str());
        assert_eq!(String::from(d.clone()), d.as_str());
        assert_eq!(Digest::schema_name(), "Digest");
        let schema = serde_json::to_value(schemars::schema_for!(Digest)).unwrap_or_default();
        assert_eq!(schema["pattern"], DIGEST_PATTERN);
    }

    #[test]
    fn digest_validation() {
        assert!(Digest::new("sha256:00ff").is_ok());
        for bad in [
            "",
            "sha256",
            "sha256:",
            ":00",
            "SHA256:00",
            "sha256:0",
            "sha256:GG",
            "sha256:00FF",
        ] {
            assert!(Digest::new(bad).is_err(), "{bad}");
        }
    }
}
