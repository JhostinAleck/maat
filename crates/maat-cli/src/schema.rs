use maat_engine::domain::Evidence;
use maat_engine::feature::Feature;
use maat_engine::policy::PolicyDocument;
use maat_engine::protocol::{VerifyRequest, VerifyResponse};
use maat_engine::trust::{Decision, GateSpec};
use maat_engine::{CheckReport, Explanation, FeatureMapReport, GateReport};
use schemars::{Schema, schema_for};

pub const NAMES: [&str; 20] = [
    "evidence",
    "gate",
    "decision",
    "policy",
    "verify-request",
    "verify-response",
    "check-report",
    "gate-report",
    "explanation",
    "feature",
    "feature-map",
    "machine-report",
    "test-paths",
    "machine-overview",
    "ledger",
    "remediation-task",
    "routine-report",
    "policy-view",
    "policy-edit-request",
    "policy-edit-result",
];

pub fn by_name(name: &str) -> Option<Schema> {
    match name {
        "evidence" => Some(schema_for!(Evidence)),
        "gate" => Some(schema_for!(GateSpec)),
        "decision" => Some(schema_for!(Decision)),
        "policy" => Some(schema_for!(PolicyDocument)),
        "verify-request" => Some(schema_for!(VerifyRequest)),
        "verify-response" => Some(schema_for!(VerifyResponse)),
        "check-report" => Some(schema_for!(CheckReport)),
        "gate-report" => Some(schema_for!(GateReport)),
        "explanation" => Some(schema_for!(Explanation)),
        "feature" => Some(schema_for!(Feature)),
        "feature-map" => Some(schema_for!(FeatureMapReport)),
        "machine-report" => Some(schema_for!(maat_engine::machine::Report)),
        "test-paths" => Some(schema_for!(Vec<maat_engine::machine::TestPath>)),
        "machine-overview" => Some(schema_for!(maat_engine::machine::Overview)),
        "ledger" => Some(schema_for!(maat_engine::routines::Ledger)),
        "remediation-task" => Some(schema_for!(maat_engine::routines::Task)),
        "routine-report" => Some(schema_for!(maat_engine::RoutineReport)),
        "policy-view" => Some(schema_for!(maat_engine::PolicyView)),
        "policy-edit-request" => Some(schema_for!(maat_engine::PolicyEditRequest)),
        "policy-edit-result" => Some(schema_for!(maat_engine::PolicyEditResult)),
        _ => None,
    }
}

pub fn all() -> Vec<(&'static str, Schema)> {
    NAMES
        .iter()
        .filter_map(|n| by_name(n).map(|s| (*n, s)))
        .collect()
}
