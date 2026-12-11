#![allow(dead_code, unreachable_pub, clippy::unwrap_used)]

use maat_domain::{
    Assurance, Diagnostic, Digest, Evidence, Outcome, PluginId, PolicyId, PolicyRef, Reproduction,
    RuleId, Scope, Severity, Subject, VerifierRef,
};

pub fn rule(name: &str) -> RuleId {
    RuleId::new(name).unwrap()
}

pub fn commit(n: u8) -> Subject {
    Subject::GitCommit {
        sha: format!("{n:02x}").repeat(20),
    }
}

pub fn evidence(
    id: u32,
    rule_name: &str,
    subject: Subject,
    outcome: Outcome,
    assurance: Assurance,
) -> Evidence {
    let explain = |severity| Diagnostic {
        severity,
        message: "explanation".into(),
        location: None,
        help: None,
        fingerprint: None,
    };
    let diagnostics = match outcome {
        Outcome::Failed => vec![explain(Severity::Error)],
        Outcome::Unknown | Outcome::Error => vec![explain(Severity::Warning)],
        Outcome::Passed | Outcome::Skipped | Outcome::NotApplicable => vec![],
    };
    Evidence {
        schema_version: maat_domain::evidence::EVIDENCE_SCHEMA_VERSION,
        id: Digest::new(format!("sha256:{id:08x}")).unwrap(),
        rule: rule(rule_name),
        policy: PolicyRef {
            id: PolicyId::new("organization.base").unwrap(),
            digest: Digest::new("sha256:aa").unwrap(),
        },
        verifier: VerifierRef {
            plugin: PluginId::new("architecture").unwrap(),
            version: "0.1.0".into(),
            engine: None,
        },
        subject,
        inputs: Digest::new("sha256:bb").unwrap(),
        outcome,
        assurance: Some(assurance),
        scope: Scope::default(),
        duration_ms: 1,
        recorded_at_ms: u64::from(id),
        diagnostics,
        artifacts: vec![],
        reproduce: Some(Reproduction {
            command: vec!["maat".into(), "check".into()],
            cwd: None,
        }),
        signature: None,
    }
}
