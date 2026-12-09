use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use maat_domain::{RoutineId, Subject};
use maat_policy::{DEFAULT_COOLDOWN_MINUTES, DEFAULT_MAX_ATTEMPTS, ResolvedPolicy};
use maat_routines::{Action, Budget, Changes, Ledger, Status, Task, observe, plan, record, task};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::{CheckReport, Selection, check};
use crate::error::{EngineError, io};
use crate::workspace::Workspace;

pub const LEDGER_FILE: &str = ".maat/ledger/findings.json";
pub const LEDGER_ENV: &str = "MAAT_LEDGER";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ActionOutcome {
    pub action: Action,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RoutineReport {
    pub routine: RoutineId,
    pub subject: Subject,
    pub check: CheckReport,
    pub changes: Changes,
    pub actions: Vec<ActionOutcome>,
    pub open: usize,
    pub escalated: usize,
    pub skipped: bool,
}

pub fn ledger_path(workspace: &Workspace) -> PathBuf {
    std::env::var_os(LEDGER_ENV).map_or_else(|| workspace.root.join(LEDGER_FILE), PathBuf::from)
}

pub fn load_ledger(workspace: &Workspace) -> Result<Ledger, EngineError> {
    let path = ledger_path(workspace);
    match std::fs::read(&path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ledger::default()),
        Err(e) => Err(io(path.display().to_string())(e)),
    }
}

fn save_ledger(workspace: &Workspace, ledger: &Ledger) -> Result<(), EngineError> {
    let path = ledger_path(workspace);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io(dir.display().to_string()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(ledger)?)
        .map_err(io(tmp.display().to_string()))?;
    std::fs::rename(&tmp, &path).map_err(io(path.display().to_string()))
}

fn run_with_input(command: &[String], cwd: &Path, input: &[u8]) -> Result<(), String> {
    let (program, args) = command.split_first().ok_or("command is empty")?;
    let shown = command.join(" ");
    let mut child = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start `{shown}`: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input)
            .map_err(|e| format!("cannot write the task to `{shown}`: {e}"))?;
    }
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("`{shown}` exited with {status}")),
            Ok(None) if started.elapsed() > COMMAND_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("`{shown}` timed out"));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("cannot wait for `{shown}`: {e}")),
        }
    }
}

fn verify_gate(policy: &ResolvedPolicy) -> String {
    policy
        .gates
        .keys()
        .find(|g| g.as_str() == "merge")
        .or_else(|| policy.gates.keys().next())
        .map_or_else(|| "merge".to_owned(), ToString::to_string)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RunOptions {
    pub dispatch: bool,
    pub skip_if_unchanged: bool,
}

pub fn run_routine(
    workspace: &Workspace,
    policy: &ResolvedPolicy,
    routine: &RoutineId,
    subject: &Subject,
    maat_exe: Option<&Path>,
    now_ms: u64,
    options: RunOptions,
) -> Result<RoutineReport, EngineError> {
    let spec = policy
        .routines
        .get(routine)
        .ok_or_else(|| EngineError::UnknownRoutine(routine.to_string()))?;
    let previous = load_ledger(workspace)?;
    let skipped = options.skip_if_unchanged && previous.already_verified(routine, subject);
    let (report, mut ledger, changes) = if skipped {
        (
            CheckReport {
                subject: subject.clone(),
                results: Vec::new(),
            },
            previous,
            Changes::default(),
        )
    } else {
        let report = check(
            workspace,
            policy,
            subject,
            &Selection::Rules(spec.rules.clone()),
            maat_exe,
        )?;
        let evidence: Vec<_> = report.results.iter().map(|r| r.evidence.clone()).collect();
        let (ledger, changes) = observe(&previous, routine, &evidence, now_ms);
        (report, ledger, changes)
    };

    let budget = Budget {
        max_attempts: spec.max_attempts.unwrap_or(DEFAULT_MAX_ATTEMPTS),
        cooldown_ms: spec
            .cooldown_minutes
            .unwrap_or(DEFAULT_COOLDOWN_MINUTES)
            .saturating_mul(60_000),
    };
    let gate = verify_gate(policy);
    let mut actions = Vec::new();
    if options.dispatch {
        let resolved = changes
            .fixed
            .iter()
            .filter(|fp| {
                ledger
                    .findings
                    .get(*fp)
                    .is_some_and(|f| !f.attempts.is_empty())
            })
            .map(|fp| Action::Resolved {
                fingerprint: fp.clone(),
            });
        let planned: Vec<Action> = resolved
            .chain(plan(&ledger, routine, budget, now_ms))
            .collect();
        for action in planned {
            let command = match &action {
                Action::Dispatch { .. } | Action::Resolved { .. } => &spec.dispatch,
                Action::Escalate { .. } => &spec.escalate,
            };
            if command.is_empty() && !matches!(action, Action::Escalate { .. }) {
                continue;
            }
            let fingerprint = action.fingerprint().to_owned();
            let Some(finding) = ledger.findings.get(&fingerprint).cloned() else {
                continue;
            };
            let payload: Task = task(&finding, &action, &gate);
            let result = if command.is_empty() {
                Ok(())
            } else {
                serde_json::to_vec(&payload)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| run_with_input(command, &workspace.root, &bytes))
            };
            record(&mut ledger, &action, now_ms, result.clone());
            actions.push(ActionOutcome {
                action,
                ok: result.is_ok(),
                message: result.err(),
            });
        }
    }
    save_ledger(workspace, &ledger)?;
    let mine = ledger.findings.values().filter(|f| &f.routine == routine);
    let open = mine.clone().filter(|f| f.status == Status::Open).count();
    let escalated = mine.filter(|f| f.status == Status::Escalated).count();
    Ok(RoutineReport {
        routine: routine.clone(),
        subject: subject.clone(),
        check: report,
        changes,
        actions,
        open,
        escalated,
        skipped,
    })
}
