pub mod check;
pub mod error;
pub mod explain;
pub mod features;
pub mod gate;
mod hash;
pub mod host;
pub mod init;
pub mod sarif;
pub mod store;
pub mod subject;
pub mod workspace;

pub use check::{CheckReport, RuleResult, Selection, check, evidence_id};
pub use error::EngineError;
pub use explain::{Explanation, explain};
pub use features::{FeatureMapReport, FeatureReport, FeatureRule, feature_map};
pub use gate::{EvidenceSource, GateReport, GateRequest, evaluate_gate};
pub use init::{init, install_hook};
pub use sarif::to_sarif;
pub use subject::current_subject;
pub use workspace::{Workspace, today};

pub use maat_domain as domain;
pub use maat_features as feature;
pub use maat_machines as machine;
pub use maat_policy as policy;
pub use maat_protocol as protocol;
pub use maat_trust as trust;
