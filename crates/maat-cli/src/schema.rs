use maat_domain::Evidence;
use maat_trust::{Decision, GateSpec};
use schemars::{Schema, schema_for};

pub const NAMES: [&str; 3] = ["evidence", "gate", "decision"];

pub fn by_name(name: &str) -> Option<Schema> {
    match name {
        "evidence" => Some(schema_for!(Evidence)),
        "gate" => Some(schema_for!(GateSpec)),
        "decision" => Some(schema_for!(Decision)),
        _ => None,
    }
}

pub fn all() -> Vec<(&'static str, Schema)> {
    NAMES
        .iter()
        .filter_map(|n| by_name(n).map(|s| (*n, s)))
        .collect()
}
