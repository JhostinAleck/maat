use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Failed,
    Skipped,
    Unknown,
    Error,
    NotApplicable,
}

impl Outcome {
    pub const fn is_satisfying(self) -> bool {
        match self {
            Self::Passed | Self::NotApplicable => true,
            Self::Failed | Self::Skipped | Self::Unknown | Self::Error => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Assurance {
    Proven,
    BoundedChecked,
    StaticAnalysis,
    Tested,
    RuntimeObserved,
    AgentAssessed,
    HumanAttested,
}

impl Assurance {
    pub const fn is_deterministic(self) -> bool {
        match self {
            Self::Proven | Self::BoundedChecked | Self::StaticAnalysis | Self::Tested => true,
            Self::RuntimeObserved | Self::AgentAssessed | Self::HumanAttested => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_passed_and_not_applicable_satisfy() {
        let satisfying: Vec<_> = [
            Outcome::Passed,
            Outcome::Failed,
            Outcome::Skipped,
            Outcome::Unknown,
            Outcome::Error,
            Outcome::NotApplicable,
        ]
        .into_iter()
        .filter(|o| o.is_satisfying())
        .collect();
        assert_eq!(satisfying, [Outcome::Passed, Outcome::NotApplicable]);
    }

    #[test]
    fn agent_assessment_is_not_deterministic() {
        assert!(!Assurance::AgentAssessed.is_deterministic());
        assert!(Assurance::Proven.is_deterministic());
    }

    #[test]
    fn serializes_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&Outcome::NotApplicable).unwrap(),
            "\"not_applicable\""
        );
        assert_eq!(
            serde_json::to_string(&Assurance::BoundedChecked).unwrap(),
            "\"bounded_checked\""
        );
    }
}
