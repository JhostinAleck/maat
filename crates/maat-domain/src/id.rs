use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

pub const ID_PATTERN: &str = r"^[a-z][a-z0-9_-]*(\.[a-z][a-z0-9_-]*)*$";

pub const ID_MAX_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "invalid identifier {value:?}: must match {ID_PATTERN} and be at most {ID_MAX_LEN} characters"
)]
pub struct InvalidId {
    pub value: String,
}

pub fn is_valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= ID_MAX_LEN
        && value.split('.').all(|segment| {
            let mut chars = segment.chars();
            chars.next().is_some_and(|c| c.is_ascii_lowercase())
                && chars
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        })
}

macro_rules! identifier {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, InvalidId> {
                let value = value.into();
                if is_valid_id(&value) {
                    Ok(Self(value))
                } else {
                    Err(InvalidId { value })
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = InvalidId;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.pad(&self.0)
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                json_schema!({
                    "type": "string",
                    "pattern": ID_PATTERN,
                    "maxLength": ID_MAX_LEN,
                })
            }
        }
    };
}

identifier!(RuleId);
identifier!(PolicyId);
identifier!(PluginId);
identifier!(FeatureId);
identifier!(GateId);
identifier!(RoutineId);

impl PolicyId {
    pub fn repository() -> Self {
        Self("repository".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_respects_width() {
        assert_eq!(format!("{:<6}|", RuleId::new("a.b").unwrap()), "a.b   |");
    }

    #[test]
    fn repository_policy_id_is_valid() {
        assert!(is_valid_id(PolicyId::repository().as_str()));
    }

    #[test]
    fn accepts_dotted_lowercase_names() {
        for ok in ["a", "architecture.layers", "checkout.pay-v2", "x1.y_2.z-3"] {
            assert!(is_valid_id(ok), "{ok}");
        }
    }

    #[test]
    fn rejects_malformed_names() {
        for bad in [
            "", ".", "a.", ".a", "A", "1a", "a..b", "a.1b", "a b", "á", "a/b",
        ] {
            assert!(!is_valid_id(bad), "{bad}");
        }
        assert!(!is_valid_id(&"a".repeat(ID_MAX_LEN + 1)));
    }

    #[test]
    fn deserialization_validates() {
        let err = serde_json::from_str::<RuleId>("\"Not.Valid\"").unwrap_err();
        assert!(err.to_string().contains("invalid identifier"));
        let ok: RuleId = serde_json::from_str("\"architecture.layers\"").unwrap();
        assert_eq!(ok.as_str(), "architecture.layers");
    }
}
