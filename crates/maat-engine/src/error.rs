use std::path::PathBuf;

use maat_policy::PolicyError;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("no .maat/maat.toml found in {0} or any parent directory; run `maat init`")]
    NotInitialized(PathBuf),
    #[error("{path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error(transparent)]
    Parse(#[from] maat_policy::document::ParseError),
    #[error("policy file {0} extends itself through a cycle")]
    ExtendsCycle(String),
    #[error("policy file {0} is outside the repository")]
    OutsideRepository(String),
    #[error("evidence signing: {0}")]
    Signing(String),
    #[error("policy package {package}: {message}")]
    Package { package: String, message: String },
    #[error("invalid policy:\n  {}", .0.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n  "))]
    Policy(Vec<PolicyError>),
    #[error("git {args}: {message}")]
    Git { args: String, message: String },
    #[error("unknown rule `{0}`")]
    UnknownRule(String),
    #[error("unknown routine `{0}`")]
    UnknownRoutine(String),
    #[error("unknown gate `{0}`")]
    UnknownGate(String),
    #[error("{0} already exists; use --force to overwrite")]
    AlreadyInitialized(String),
    #[error("cannot serialize evidence: {0}")]
    Serialize(#[from] serde_json::Error),
}

pub(crate) fn io(path: impl Into<String>) -> impl FnOnce(std::io::Error) -> EngineError {
    let path = path.into();
    move |source| EngineError::Io { path, source }
}
