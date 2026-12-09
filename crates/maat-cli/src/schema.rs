use maat_engine::domain::Evidence;
use maat_engine::policy::PolicyDocument;
use maat_engine::protocol::{VerifyRequest, VerifyResponse};
use maat_engine::trust::{Decision, GateSpec};
use maat_engine::{CheckReport, GateReport};
use schemars::{Schema, schema_for};

pub const NAMES: [&str; 8] = [
    "evidence",
    "gate",
    "decision",
    "policy",
    "verify-request",
    "verify-response",
    "check-report",
    "gate-report",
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
        _ => None,
    }
}

pub fn all() -> Vec<(&'static str, Schema)> {
    NAMES
        .iter()
        .filter_map(|n| by_name(n).map(|s| (*n, s)))
        .collect()
}
