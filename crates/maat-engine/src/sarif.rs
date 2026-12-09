use maat_domain::{Diagnostic, Evidence, Outcome, Severity};
use serde_json::{Map, Value, json};

use crate::check::CheckReport;

pub const SARIF_VERSION: &str = "2.1.0";
pub const SARIF_SCHEMA: &str =
    "https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/schemas/sarif-schema-2.1.0.json";
pub const INFORMATION_URI: &str = "https://github.com/JhostinAleck/maat";

const fn level(severity: Severity) -> &'static str {
    match severity {
        Severity::Note => "note",
        Severity::Warning => "warning",
        Severity::Error => "error",
    }
}

const fn outcome_name(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Passed => "passed",
        Outcome::Failed => "failed",
        Outcome::Skipped => "skipped",
        Outcome::Unknown => "unknown",
        Outcome::Error => "error",
        Outcome::NotApplicable => "not_applicable",
    }
}

fn location(d: &Diagnostic) -> Option<Value> {
    let loc = d.location.as_ref()?;
    let mut physical = Map::new();
    physical.insert(
        "artifactLocation".into(),
        json!({ "uri": loc.path, "uriBaseId": "%SRCROOT%" }),
    );
    if let Some(start) = loc.start {
        let mut region = Map::new();
        region.insert("startLine".into(), json!(start.line));
        region.insert("startColumn".into(), json!(start.column));
        if let Some(end) = loc.end {
            region.insert("endLine".into(), json!(end.line));
            region.insert("endColumn".into(), json!(end.column));
        }
        physical.insert("region".into(), Value::Object(region));
    }
    Some(json!([{ "physicalLocation": physical }]))
}

fn result(index: usize, evidence: &Evidence, d: &Diagnostic) -> Value {
    let mut out = Map::new();
    out.insert("ruleId".into(), json!(evidence.rule));
    out.insert("ruleIndex".into(), json!(index));
    out.insert("level".into(), json!(level(d.severity)));
    out.insert("message".into(), json!({ "text": d.message }));
    if let Some(locations) = location(d) {
        out.insert("locations".into(), locations);
    }
    if let Some(fingerprint) = &d.fingerprint {
        out.insert(
            "partialFingerprints".into(),
            json!({ "maat/v1": fingerprint }),
        );
    }
    let mut properties = Map::new();
    properties.insert("outcome".into(), json!(outcome_name(evidence.outcome)));
    properties.insert("evidence".into(), json!(evidence.id));
    if let Some(help) = &d.help {
        properties.insert("help".into(), json!(help));
    }
    out.insert("properties".into(), Value::Object(properties));
    Value::Object(out)
}

pub fn to_sarif(report: &CheckReport, tool_version: &str) -> Value {
    let rules: Vec<Value> = report
        .results
        .iter()
        .map(|r| {
            json!({
                "id": r.evidence.rule,
                "shortDescription": { "text": format!("{} (plugin {})", r.evidence.rule, r.evidence.verifier.plugin) },
                "properties": { "requirement": r.requirement, "definedBy": r.defined_by.source },
            })
        })
        .collect();
    let results: Vec<Value> = report
        .results
        .iter()
        .enumerate()
        .flat_map(|(i, r)| {
            r.evidence
                .diagnostics
                .iter()
                .map(move |d| result(i, &r.evidence, d))
        })
        .collect();
    let execution_successful = report
        .results
        .iter()
        .all(|r| r.evidence.outcome != Outcome::Error);
    json!({
        "version": SARIF_VERSION,
        "$schema": SARIF_SCHEMA,
        "runs": [{
            "tool": { "driver": {
                "name": "maat",
                "version": tool_version,
                "informationUri": INFORMATION_URI,
                "rules": rules,
            }},
            "invocations": [{ "executionSuccessful": execution_successful }],
            "results": results,
        }],
    })
}
