use maat_domain::{Assurance, Diagnostic, Outcome, RuleId, Scope};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyRequest {
    pub protocol: u32,
    pub rule: RuleId,
    pub config: serde_json::Value,
    pub root: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyResponse {
    pub protocol: u32,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    pub outcome: Outcome,
    pub assurance: Assurance,
    #[serde(default)]
    pub scope: Scope,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_rejects_unknown_fields() {
        let json =
            r#"{"protocol":1,"version":"1","outcome":"passed","assurance":"tested","extra":1}"#;
        assert!(serde_json::from_str::<VerifyResponse>(json).is_err());
    }
}
