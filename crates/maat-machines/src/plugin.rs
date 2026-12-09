use std::path::{Component, Path};

use maat_domain::{Assurance, Diagnostic, Location, Outcome, Scope, Severity};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde::Deserialize;

use crate::analysis::{FindingKind, Properties, analyze};

pub const ASSUMPTIONS: [&str; 3] = [
    "guards are treated as possibly true (over-approximation); a counterexample lists the guards it relies on",
    "context, actions and timing are not modeled",
    "delayed, invoked and eventless transitions are treated as events",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    machine: String,
    #[serde(flatten)]
    properties: Properties,
}

fn diagnostic(severity: Severity, path: &str, message: String, help: Option<String>) -> Diagnostic {
    Diagnostic {
        severity,
        message,
        location: Some(Location {
            path: path.to_owned(),
            start: None,
            end: None,
        }),
        help,
        fingerprint: None,
    }
}

fn respond(outcome: Outcome, scope: Scope, diagnostics: Vec<Diagnostic>) -> VerifyResponse {
    VerifyResponse {
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: None,
        outcome,
        assurance: Assurance::StaticAnalysis,
        scope,
        diagnostics,
    }
}

fn inside(rel: &str) -> bool {
    Path::new(rel)
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn help(kind: FindingKind) -> String {
    let text = match kind {
        FindingKind::Invalid => {
            "Fix the machine definition so every target, initial state and property names an existing state."
        }
        FindingKind::Unsupported => {
            "MAAT cannot analyze this construct yet; the result stays unknown rather than passing."
        }
        FindingKind::Unreachable => {
            "Add a transition that leads to this state, or remove the state."
        }
        FindingKind::DeadEnd => {
            "Add a transition out of this state, or mark it `type: \"final\"` if the flow ends here."
        }
        FindingKind::Forbidden => {
            "Guard or remove the transitions in the counterexample so the forbidden state cannot be entered."
        }
        FindingKind::NotReachable => {
            "Add transitions so the required state can be reached from the initial state."
        }
        FindingKind::Bypass => {
            "Route the transitions in the counterexample through the required state."
        }
    };
    text.to_owned()
}

pub fn verify(request: &VerifyRequest) -> VerifyResponse {
    if request.protocol != PROTOCOL_VERSION {
        let message = format!(
            "unsupported protocol {}; this plugin speaks {PROTOCOL_VERSION}",
            request.protocol
        );
        return respond(
            Outcome::Error,
            Scope::default(),
            vec![diagnostic(Severity::Error, "", message, None)],
        );
    }
    let config: Config = match serde_json::from_value(request.config.clone()) {
        Ok(c) => c,
        Err(e) => {
            let message = format!("invalid configuration for `{}`: {e}", request.rule);
            return respond(
                Outcome::Error,
                Scope::default(),
                vec![diagnostic(Severity::Error, "", message, None)],
            );
        }
    };
    let file = config.machine.as_str();
    let scope = Scope {
        paths: vec![file.to_owned()],
        assumptions: ASSUMPTIONS.iter().map(|s| (*s).to_owned()).collect(),
        ..Scope::default()
    };
    if !inside(file) {
        let message = format!("`machine` {file:?} must be a path inside the repository");
        return respond(
            Outcome::Error,
            scope,
            vec![diagnostic(Severity::Error, file, message, None)],
        );
    }
    let text = match std::fs::read_to_string(Path::new(&request.root).join(file)) {
        Ok(t) => t,
        Err(e) => {
            let message = format!("cannot read state machine: {e}");
            return respond(
                Outcome::Failed,
                scope,
                vec![diagnostic(Severity::Error, file, message, None)],
            );
        }
    };
    let json: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            let message = format!("state machine is not valid JSON: {e}");
            return respond(
                Outcome::Failed,
                scope,
                vec![diagnostic(Severity::Error, file, message, None)],
            );
        }
    };
    let report = analyze(&json, &config.properties);
    let diagnostics: Vec<Diagnostic> = report
        .findings
        .iter()
        .map(|f| {
            let severity = if f.blocks() {
                Severity::Error
            } else {
                Severity::Warning
            };
            diagnostic(
                severity,
                file,
                format!("{}: {}", f.state, f.message),
                Some(help(f.kind)),
            )
        })
        .collect();
    let outcome = if report.has_blocking() {
        Outcome::Failed
    } else if report.is_clean() {
        Outcome::Passed
    } else {
        Outcome::Unknown
    };
    respond(outcome, scope, diagnostics)
}
