use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use maat_domain::{Assurance, Diagnostic, Location, Outcome, Scope, Severity};
use maat_machines::{Edge, Properties, active_part, analyze};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde::Deserialize;

use crate::{Run, confined, diagnostic, execute, failure};

pub const TRACE_DIR_ENV: &str = "MAAT_TRACE_DIR";
pub const MAAT_BIN_ENV: &str = "MAAT_BIN";
const DEFAULT_TIMEOUT_MS: u64 = 600_000;
const MAX_REPORTED: usize = 20;

pub const ASSUMPTIONS: [&str; 3] = [
    "only the runs executed by the test command were observed",
    "a transition counts as covered when an observed step matched it",
    "eventless (always) and done transitions are allowed within one observed step",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    machine: String,
    #[serde(default)]
    run: Vec<String>,
    #[serde(default)]
    otlp: Vec<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    min_coverage: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Step {
    pub machine: String,
    pub from: String,
    pub event: String,
    pub to: String,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(skip)]
    pub run: String,
}

pub const RUNTIME_ASSUMPTIONS: [&str; 3] = [
    "only the transitions present in the exported telemetry were observed",
    "a run is the sequence of maat.transition events of one session, ordered by time",
    "eventless (always) and done transitions are allowed within one observed step",
];

fn respond(outcome: Outcome, scope: Scope, diagnostics: Vec<Diagnostic>) -> VerifyResponse {
    VerifyResponse {
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: None,
        outcome,
        assurance: Assurance::Tested,
        scope,
        diagnostics,
    }
}

fn runtime(config: &Config, root: &Path, model: &maat_machines::Report) -> VerifyResponse {
    let mut scope = Scope {
        paths: std::iter::once(config.machine.clone())
            .chain(config.otlp.iter().cloned())
            .collect(),
        assumptions: RUNTIME_ASSUMPTIONS
            .iter()
            .map(|a| (*a).to_owned())
            .collect(),
        ..Scope::default()
    };
    let observed = match crate::otlp::read(root, &config.otlp) {
        Ok(o) => o,
        Err(message) => {
            let mut r = error(scope, message);
            r.assurance = Assurance::RuntimeObserved;
            return r;
        }
    };
    scope.paths = std::iter::once(config.machine.clone())
        .chain(observed.files)
        .collect();
    let mut r = judge(
        config,
        &model.machine,
        &model.edges,
        &observed.steps,
        observed.malformed,
        scope,
        Source::Runtime,
    );
    r.assurance = Assurance::RuntimeObserved;
    r
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Tests,
    Runtime,
}

fn error(scope: Scope, message: String) -> VerifyResponse {
    respond(
        Outcome::Error,
        scope,
        vec![diagnostic(Severity::Error, message)],
    )
}

fn at(file: &str, severity: Severity, message: String) -> Diagnostic {
    Diagnostic {
        severity,
        message,
        location: Some(Location {
            path: file.to_owned(),
            start: None,
            end: None,
        }),
        help: None,
        fingerprint: None,
    }
}

pub fn event_matches(model: &str, observed: &str) -> bool {
    if model == observed {
        return true;
    }
    if let Some(after) = observed.strip_prefix("xstate.after.") {
        let delay = after.split('.').next().unwrap_or_default();
        return model.strip_prefix("after:") == Some(delay);
    }
    (observed.starts_with("xstate.done.actor.") && model.starts_with("invoke.done:"))
        || (observed.starts_with("xstate.error.actor.") && model.starts_with("invoke.error:"))
        || (observed.starts_with("xstate.done.state.") && model == "done")
}

fn automatic(edge: &Edge) -> bool {
    edge.event == "always" || edge.event == "done"
}

pub fn advance(edges: &[Edge], node: &str, step: &Step) -> Vec<(String, Vec<Edge>)> {
    let mut out = Vec::new();
    for first in edges
        .iter()
        .filter(|e| e.from == node && event_matches(&e.event, &step.event))
    {
        let mut queue = VecDeque::from([(first.to.clone(), vec![first.clone()])]);
        let mut seen = BTreeSet::from([first.to.clone()]);
        while let Some((state, path)) = queue.pop_front() {
            if active_part(&state) == step.to {
                out.push((state.clone(), path.clone()));
            }
            for next in edges.iter().filter(|e| e.from == state && automatic(e)) {
                if seen.insert(next.to.clone()) {
                    let mut longer = path.clone();
                    longer.push(next.clone());
                    queue.push_back((next.to.clone(), longer));
                }
            }
        }
    }
    out
}

fn nodes_named(edges: &[Edge], active: &str) -> BTreeSet<String> {
    edges
        .iter()
        .flat_map(|e| [&e.from, &e.to])
        .filter(|n| active_part(n) == active)
        .cloned()
        .collect()
}

pub fn follow(edges: &[Edge], run: &[&Step]) -> (BTreeSet<Edge>, Vec<Step>) {
    let mut covered = BTreeSet::new();
    let mut violations = Vec::new();
    let Some(first) = run.first() else {
        return (covered, violations);
    };
    let mut current = nodes_named(edges, &first.from);
    for step in run {
        let mut next = BTreeSet::new();
        for node in &current {
            for (end, path) in advance(edges, node, step) {
                covered.extend(path);
                next.insert(end);
            }
        }
        if next.is_empty() {
            violations.push((*step).clone());
            next = nodes_named(edges, &step.to);
        }
        current = next;
    }
    (covered, violations)
}

fn read_steps(dir: &Path) -> (Vec<Step>, usize) {
    let mut steps = Vec::new();
    let mut malformed = 0;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (steps, malformed);
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    files.sort();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let name = file
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<Step>(line) {
                Ok(mut step) => {
                    step.run = format!("{name}#{}", step.session.as_deref().unwrap_or(""));
                    steps.push(step);
                }
                Err(_) => malformed += 1,
            }
        }
    }
    (steps, malformed)
}

static NEXT_TRACE_DIR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn trace_dir() -> std::io::Result<std::path::PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    loop {
        let n = NEXT_TRACE_DIR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("maat-trace-{}-{nanos}-{n}", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

fn from_telemetry(config: &Config, root: &Path) -> VerifyResponse {
    let Some(machine_path) = confined(root, &config.machine) else {
        return error(
            Scope::default(),
            "`machine` must stay inside the repository".into(),
        );
    };
    match load_model(&machine_path) {
        Ok(model) => runtime(config, root, &model),
        Err(message) => respond(
            Outcome::Failed,
            Scope {
                paths: vec![config.machine.clone()],
                ..Scope::default()
            },
            vec![at(&config.machine, Severity::Error, message)],
        ),
    }
}

pub fn verify(request: &VerifyRequest) -> VerifyResponse {
    if request.protocol != PROTOCOL_VERSION {
        let message = format!(
            "unsupported protocol {}; this plugin speaks {PROTOCOL_VERSION}",
            request.protocol
        );
        return error(Scope::default(), message);
    }
    let config: Config = match serde_json::from_value(request.config.clone()) {
        Ok(c) => c,
        Err(e) => {
            return error(
                Scope::default(),
                format!("invalid configuration for `{}`: {e}", request.rule),
            );
        }
    };
    let root = Path::new(&request.root);
    if config.run.is_empty() == config.otlp.is_empty() {
        return error(
            Scope::default(),
            "set exactly one of `run` (tests to execute) or `otlp` (exported telemetry to read)"
                .into(),
        );
    }
    if !config.otlp.is_empty() {
        return from_telemetry(&config, root);
    }
    let cwd_rel = config.cwd.as_deref().unwrap_or(".");
    let scope = Scope {
        paths: vec![config.machine.clone(), cwd_rel.to_owned()],
        assumptions: ASSUMPTIONS.iter().map(|a| (*a).to_owned()).collect(),
        ..Scope::default()
    };
    let (Some(machine_path), Some(cwd)) =
        (confined(root, &config.machine), confined(root, cwd_rel))
    else {
        return error(
            scope,
            "`machine` and `cwd` must stay inside the repository".into(),
        );
    };
    let model = match load_model(&machine_path) {
        Ok(model) => model,
        Err(message) => {
            return respond(
                Outcome::Failed,
                scope,
                vec![at(&config.machine, Severity::Error, message)],
            );
        }
    };

    let dir = match trace_dir() {
        Ok(dir) => dir,
        Err(e) => return error(scope, format!("cannot create a trace directory: {e}")),
    };
    let mut env = vec![(TRACE_DIR_ENV.to_owned(), dir.clone().into_os_string())];
    if let Ok(exe) = std::env::current_exe() {
        env.push((MAAT_BIN_ENV.to_owned(), exe.into_os_string()));
    }
    let run = Run {
        command: &config.run,
        cwd,
        env,
        timeout: Duration::from_millis(config.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS)),
    };
    let finished = execute(&run);
    let (steps, malformed) = read_steps(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    let finished = match finished {
        Ok(f) => f,
        Err(message) => return error(scope, message),
    };
    if !finished.success {
        return respond(
            Outcome::Failed,
            scope,
            vec![failure(&config.run, &finished)],
        );
    }
    judge(
        &config,
        &model.machine,
        &model.edges,
        &steps,
        malformed,
        scope,
        Source::Tests,
    )
}

fn load_model(path: &Path) -> Result<maat_machines::Report, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read: {e}"))?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("not valid JSON: {e}"))?;
    let model = analyze(&json, &Properties::default());
    if let Some(f) = model.findings.iter().find(|f| f.blocks()) {
        let message = format!(
            "the model is invalid ({}: {}); fix it before checking conformance",
            f.state, f.message
        );
        return Err(message);
    }
    Ok(model)
}

fn judge(
    config: &Config,
    machine: &str,
    edges: &[Edge],
    steps: &[Step],
    malformed: usize,
    scope: Scope,
    source: Source,
) -> VerifyResponse {
    let (who, wiring) = match source {
        Source::Tests => (
            "tests",
            "wire maatInspector and the @maat/playwright fixture",
        ),
        Source::Runtime => (
            "the running app",
            "wire maatInspector(spanSink(...)) and export spans as OTLP JSON",
        ),
    };
    let file = config.machine.as_str();
    let observed: Vec<&Step> = steps.iter().filter(|s| s.machine == machine).collect();
    let mut diagnostics = Vec::new();
    if malformed > 0 {
        diagnostics.push(at(
            file,
            Severity::Warning,
            format!("{malformed} malformed trace lines were ignored"),
        ));
    }
    if observed.is_empty() {
        diagnostics.push(at(
            file,
            Severity::Warning,
            format!("{who} recorded no transitions for machine `{machine}`; {wiring}"),
        ));
        return respond(Outcome::Unknown, scope, diagnostics);
    }

    let mut runs: std::collections::BTreeMap<&str, Vec<&Step>> = std::collections::BTreeMap::new();
    for step in &observed {
        runs.entry(step.run.as_str()).or_default().push(step);
    }
    let mut covered = BTreeSet::new();
    let mut violations = BTreeSet::new();
    for run in runs.values() {
        let (c, v) = follow(edges, run);
        covered.extend(c);
        violations.extend(v.into_iter().map(|s| (s.from, s.event, s.to)));
    }
    for (from, event, to) in violations.iter().take(MAX_REPORTED) {
        let mut d = at(
            file,
            Severity::Error,
            format!(
                "the app went from `{from}` to `{to}` on `{event}`, which the model does not allow"
            ),
        );
        d.help = Some("Either the implementation diverges from the model, or the model is missing this transition.".into());
        diagnostics.push(d);
    }

    let total = edges.len();
    let ratio = if total == 0 {
        1.0
    } else {
        f64_from(covered.len()) / f64_from(total)
    };
    let uncovered: Vec<String> = edges
        .iter()
        .filter(|e| !covered.contains(*e))
        .take(MAX_REPORTED)
        .map(|e| format!("{} --{}--> {}", e.from, e.event, e.to))
        .collect();
    let mut summary = format!(
        "{who} exercised {}/{total} transitions ({:.0}%) in {} observed steps",
        covered.len(),
        ratio * 100.0,
        observed.len()
    );
    if !uncovered.is_empty() {
        let _ = write!(summary, "; not exercised: {}", uncovered.join(", "));
    }
    let minimum = config.min_coverage.unwrap_or(0.0);
    let below = ratio + f64::EPSILON < minimum;
    diagnostics.push(at(
        file,
        if below {
            Severity::Error
        } else {
            Severity::Note
        },
        summary,
    ));
    if below {
        diagnostics.push(at(
            file,
            Severity::Error,
            format!(
                "transition coverage {:.0}% is below the required {:.0}%",
                ratio * 100.0,
                minimum * 100.0
            ),
        ));
    }
    let outcome = if violations.is_empty() && !below {
        Outcome::Passed
    } else {
        Outcome::Failed
    };
    respond(outcome, scope, diagnostics)
}

fn f64_from(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}
