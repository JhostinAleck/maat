use std::path::Path;

use maat_domain::{Assurance, Outcome, Scope, Severity};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde::Deserialize;

use crate::document::DEFAULT_DIR;
use crate::map::{check_all, load, problem};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(default = "default_dir")]
    dir: String,
}

fn default_dir() -> String {
    DEFAULT_DIR.to_owned()
}

fn respond(
    outcome: Outcome,
    scope: Scope,
    diagnostics: Vec<maat_domain::Diagnostic>,
) -> VerifyResponse {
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

pub fn verify(request: &VerifyRequest) -> VerifyResponse {
    if request.protocol != PROTOCOL_VERSION {
        let message = format!(
            "unsupported protocol {}; this plugin speaks {PROTOCOL_VERSION}",
            request.protocol
        );
        return respond(Outcome::Error, Scope::default(), vec![problem("", message)]);
    }
    let config: Config = match serde_json::from_value(request.config.clone()) {
        Ok(c) => c,
        Err(e) => {
            let message = format!("invalid configuration for `{}`: {e}", request.rule);
            return respond(Outcome::Error, Scope::default(), vec![problem("", message)]);
        }
    };
    let root = Path::new(&request.root);
    let map = load(root, &config.dir);
    let scope = Scope {
        paths: vec![config.dir.clone()],
        features: map.features.iter().map(|f| f.feature.id.clone()).collect(),
        ..Scope::default()
    };
    if !map.present {
        return respond(Outcome::NotApplicable, scope, Vec::new());
    }
    let diagnostics = check_all(root, &map);
    let outcome = if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        Outcome::Failed
    } else {
        Outcome::Passed
    };
    respond(outcome, scope, diagnostics)
}
