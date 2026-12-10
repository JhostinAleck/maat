use std::fmt::Write as _;

use maat_engine::domain::{Diagnostic, Outcome, Requirement, Severity};
use maat_engine::feature::FeatureStatus;
use maat_engine::machine::{Report as MachineReport, TestPath, describe};
use maat_engine::policy::{ResolvedPolicy, Weakening};
use maat_engine::routines::{Finding, Status};
use maat_engine::trust::{RequirementStatus, Verdict};
use maat_engine::{
    CheckReport, Explanation, FeatureMapReport, FeatureReport, GateReport, RoutineReport,
};

const fn outcome_label(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Passed => "PASS",
        Outcome::Failed => "FAIL",
        Outcome::Skipped => "SKIP",
        Outcome::Unknown => "UNKNOWN",
        Outcome::Error => "ERROR",
        Outcome::NotApplicable => "N/A",
    }
}

const fn requirement_label(requirement: Requirement) -> &'static str {
    match requirement {
        Requirement::Mandatory => "mandatory",
        Requirement::Recommended => "recommended",
    }
}

const fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Note => "note",
        Severity::Warning => "warning",
        Severity::Error => "error",
    }
}

pub const fn verdict_label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Allow => "ALLOW",
        Verdict::Block => "BLOCK",
        Verdict::RequireApproval => "REQUIRE APPROVAL",
        Verdict::RequireVerification => "REQUIRE VERIFICATION",
    }
}

fn diagnostic(out: &mut String, d: &Diagnostic) {
    let place = d
        .location
        .as_ref()
        .map_or_else(String::new, |l| match l.start {
            Some(p) => format!("{}:{}:{}: ", l.path, p.line, p.column),
            None => format!("{}: ", l.path),
        });
    let _ = writeln!(
        out,
        "    {place}{}: {}",
        severity_label(d.severity),
        d.message
    );
    if let Some(help) = &d.help {
        let _ = writeln!(out, "      help: {help}");
    }
}

pub fn check(report: &CheckReport) -> String {
    let mut out = String::new();
    if report.results.is_empty() {
        out.push_str("no rules selected\n");
    }
    for r in &report.results {
        let e = &r.evidence;
        let _ = writeln!(
            out,
            "{} {} [{}] ({} {}, {} ms)",
            outcome_label(e.outcome),
            e.rule,
            requirement_label(r.requirement),
            e.verifier.plugin,
            e.verifier.version,
            e.duration_ms
        );
        for d in &e.diagnostics {
            diagnostic(&mut out, d);
        }
        if !e.outcome.is_satisfying() {
            let _ = writeln!(out, "    defined in {}", r.defined_by.source);
            if r.last_changed_by.source != r.defined_by.source {
                let _ = writeln!(out, "    last changed in {}", r.last_changed_by.source);
            }
            if let Some(rep) = &e.reproduce {
                let _ = writeln!(out, "    reproduce: {}", rep.command.join(" "));
            }
            let _ = writeln!(out, "    evidence: {}", r.stored_at);
        }
    }
    out
}

pub fn gate(report: &GateReport) -> String {
    let mut out = String::new();
    let d = &report.decision;
    let _ = writeln!(out, "gate {}: {}", d.gate, verdict_label(d.verdict));
    for r in &d.results {
        let status = match &r.status {
            RequirementStatus::Satisfied { .. } => "satisfied",
            RequirementStatus::Violated { .. } => "violated",
            RequirementStatus::Untrusted { .. } => {
                "untrusted (non-deterministic evidence not accepted)"
            }
            RequirementStatus::Inconclusive { .. } => "inconclusive",
            RequirementStatus::Missing => "missing evidence (run `maat check`)",
        };
        let _ = writeln!(
            out,
            "  {} [{}]: {status}",
            r.rule,
            requirement_label(r.requirement)
        );
    }
    for e in &report.findings {
        let _ = writeln!(out, "  {} {}:", outcome_label(e.outcome), e.rule);
        for d in &e.diagnostics {
            diagnostic(&mut out, d);
        }
    }
    for w in &report.weakenings {
        let _ = writeln!(out, "  policy change needs approval: {w}");
    }
    if report.policy_changes_approved && !report.weakenings.is_empty() {
        let _ = writeln!(out, "  policy changes were approved");
    }
    for c in &report.protected_changes {
        let _ = writeln!(out, "  verification change needs approval: {c}");
    }
    if report.verification_changes_approved && !report.protected_changes.is_empty() {
        let _ = writeln!(out, "  verification changes were approved");
    }
    for id in &d.rejected_evidence {
        let _ = writeln!(out, "  rejected invalid evidence {id}");
    }
    for reason in &report.rejected_evidence_files {
        let _ = writeln!(out, "  rejected evidence file {reason}");
    }
    out
}

pub fn policy(policy: &ResolvedPolicy) -> String {
    let mut out = String::new();
    for rule in policy.rules.values() {
        let lock = if rule.locked { ", locked" } else { "" };
        let _ = writeln!(
            out,
            "{} [{}{lock}] plugin {} — defined in {}, last changed in {}",
            rule.id,
            requirement_label(rule.requirement),
            rule.plugin,
            rule.defined_by.source,
            rule.last_changed_by.source
        );
        for e in &rule.exceptions {
            let _ = writeln!(
                out,
                "  exception {} until {}: {}",
                e.paths.join(", "),
                e.expires,
                e.reason
            );
        }
        for e in &rule.expired_exceptions {
            let _ = writeln!(
                out,
                "  expired exception {} ({}), no longer applies",
                e.paths.join(", "),
                e.expires
            );
        }
    }
    for (gate, rules) in &policy.gates {
        let names: Vec<String> = rules.iter().map(ToString::to_string).collect();
        let _ = writeln!(out, "gate {gate}: {}", names.join(", "));
    }
    out
}

pub fn weakenings(found: &[Weakening]) -> String {
    if found.is_empty() {
        return "no policy weakening\n".into();
    }
    found.iter().fold(String::new(), |mut out, w| {
        let _ = writeln!(out, "{w}");
        out
    })
}

pub fn explanation(e: &Explanation) -> String {
    let mut out = String::new();
    let rule = &e.rule;
    let lock = if rule.locked { ", locked" } else { "" };
    let _ = writeln!(
        out,
        "{} [{}{lock}]",
        rule.id,
        requirement_label(rule.requirement)
    );
    let _ = writeln!(
        out,
        "  plugin: {} ({})",
        rule.plugin,
        e.plugin.spec.command.join(" ")
    );
    let _ = writeln!(out, "  defined in {}", rule.defined_by.source);
    if rule.last_changed_by.source != rule.defined_by.source {
        let _ = writeln!(out, "  last changed in {}", rule.last_changed_by.source);
    }
    let gates: Vec<String> = e.gates.iter().map(ToString::to_string).collect();
    let hooks: Vec<&str> = e.hooks.iter().map(|h| h.as_str()).collect();
    let _ = writeln!(
        out,
        "  required by gates: {}",
        if gates.is_empty() {
            "none".into()
        } else {
            gates.join(", ")
        }
    );
    let _ = writeln!(
        out,
        "  run by hooks: {}",
        if hooks.is_empty() {
            "none".into()
        } else {
            hooks.join(", ")
        }
    );
    let _ = writeln!(out, "  config: {}", rule.config);
    for x in &rule.exceptions {
        let _ = writeln!(
            out,
            "  exception {} until {}: {}",
            x.paths.join(", "),
            x.expires,
            x.reason
        );
    }
    match &e.latest {
        Some(ev) => {
            let _ = writeln!(
                out,
                "  latest result for this code: {}",
                outcome_label(ev.outcome)
            );
            for d in &ev.diagnostics {
                diagnostic(&mut out, d);
            }
        }
        None => {
            let _ = writeln!(
                out,
                "  no evidence for this code yet; run `maat check --rule {}`",
                rule.id
            );
        }
    }
    out
}

const fn status_label(status: FeatureStatus) -> &'static str {
    match status {
        FeatureStatus::Broken => "BROKEN",
        FeatureStatus::Failing => "FAILING",
        FeatureStatus::Verified => "VERIFIED",
        FeatureStatus::Unverified => "UNVERIFIED",
    }
}

pub fn feature_map(report: &FeatureMapReport) -> String {
    let mut out = String::new();
    if report.features.is_empty() {
        out.push_str("no features declared in .maat/features\n");
    }
    for f in &report.features {
        let owner = f.feature.owner.as_deref().unwrap_or("-");
        let _ = writeln!(
            out,
            "{:<11} {:<28} {:<16} {}",
            status_label(f.status),
            f.feature.id,
            owner,
            f.feature.title
        );
    }
    for d in &report.problems {
        diagnostic(&mut out, d);
    }
    out
}

pub fn feature(f: &FeatureReport) -> String {
    let mut out = String::new();
    let feature = &f.feature;
    let _ = writeln!(
        out,
        "{} — {} [{}]",
        feature.id,
        feature.title,
        status_label(f.status)
    );
    if let Some(description) = &feature.description {
        let _ = writeln!(out, "  {description}");
    }
    let _ = writeln!(out, "  defined in {}", f.path);
    if let Some(owner) = &feature.owner {
        let _ = writeln!(out, "  owner: {owner}");
    }
    if let Some(risk) = feature.risk {
        let _ = writeln!(out, "  risk: {risk:?}");
    }
    if !feature.depends_on.is_empty() {
        let deps: Vec<String> = feature.depends_on.iter().map(ToString::to_string).collect();
        let _ = writeln!(out, "  depends on: {}", deps.join(", "));
    }
    for r in &f.rules {
        let result = match (r.defined, r.outcome) {
            (false, _) => "not defined by the policy",
            (true, None) => "no evidence for this code (run `maat check`)",
            (true, Some(o)) => outcome_label(o),
        };
        let _ = writeln!(out, "  rule {}: {result}", r.rule);
    }
    for d in &f.problems {
        diagnostic(&mut out, d);
    }
    out
}

pub fn machine(report: &MachineReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "machine {} (initial: {})",
        report.machine,
        report.initial.as_deref().unwrap_or("-")
    );
    let _ = writeln!(
        out,
        "  {} states, {} transitions",
        report.states.len(),
        report.edges.len()
    );
    for e in &report.edges {
        let guard = e
            .guard
            .as_ref()
            .map_or_else(String::new, |g| format!(" [{g}]"));
        let _ = writeln!(out, "  {} --{}{guard}--> {}", e.from, e.event, e.to);
    }
    for f in &report.findings {
        let _ = writeln!(out, "  {:?} {}: {}", f.kind, f.state, f.message);
    }
    out
}

pub fn test_paths(paths: &[TestPath]) -> String {
    paths.iter().fold(String::new(), |mut out, p| {
        let _ = writeln!(
            out,
            "{} --{}--> {}: {}",
            p.covers.from,
            p.covers.event,
            p.covers.to,
            describe(&p.steps)
        );
        out
    })
}

const fn status_word(status: Status) -> &'static str {
    match status {
        Status::Open => "OPEN",
        Status::Escalated => "ESCALATED",
        Status::Fixed => "FIXED",
    }
}

pub fn findings(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "no findings\n".into();
    }
    findings.iter().fold(String::new(), |mut out, f| {
        let _ = writeln!(
            out,
            "{:<10} {} {} (seen {}x, {} attempts): {}",
            status_word(f.status),
            f.fingerprint,
            f.rule,
            f.occurrences,
            f.attempts.len(),
            f.summary
        );
        out
    })
}

pub fn routine(report: &RoutineReport) -> String {
    let mut out = if report.skipped {
        format!(
            "routine {}: this code was already verified; verifications skipped\n",
            report.routine
        )
    } else {
        check(&report.check)
    };
    let c = &report.changes;
    let _ = writeln!(
        out,
        "routine {}: {} opened, {} recurred, {} reopened, {} fixed; {} open, {} escalated",
        report.routine,
        c.opened.len(),
        c.recurred.len(),
        c.reopened.len(),
        c.fixed.len(),
        report.open,
        report.escalated
    );
    for a in &report.actions {
        let what = match &a.action {
            maat_engine::routines::Action::Dispatch { fingerprint } => {
                format!("dispatched {fingerprint}")
            }
            maat_engine::routines::Action::Escalate {
                fingerprint,
                reason,
            } => format!("escalated {fingerprint}: {reason}"),
            maat_engine::routines::Action::Resolved { fingerprint } => {
                format!("resolved {fingerprint}")
            }
        };
        let result = if a.ok {
            String::new()
        } else {
            format!(" (failed: {})", a.message.as_deref().unwrap_or(""))
        };
        let _ = writeln!(out, "  {what}{result}");
    }
    out
}

pub fn package(pkg: &maat_engine::policy::PackageRef) -> String {
    let quote = |s: &str| serde_json::to_string(s).unwrap_or_default();
    format!(
        "extends = [{{ git = {}, rev = {}, path = {}, sha256 = {} }}]\n",
        quote(&pkg.git),
        quote(&pkg.rev),
        quote(&pkg.path),
        quote(&pkg.sha256)
    )
}
