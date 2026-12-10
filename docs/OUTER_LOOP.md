# Outer loop

> Spanish version: [es/OUTER_LOOP.md](es/OUTER_LOOP.md)

**Status: implemented in `maat-routines` and `maat-engine`.** Schemas: `maat schema ledger`, `maat schema remediation-task`, `maat schema routine-report`. See [ADR-0019](adr/0019-outer-loop.md).

The inner loop (rules, gates, evidence) decides whether one change may merge. The outer loop runs the verifications that are too slow or too broad for every merge (fuzzing, property tests with thousands of cases, conformance runs) on a schedule, remembers what they find, and routes each finding to an agent or a person. It never bypasses a gate: anything an agent produces still has to pass the same gates.

## Routines

```toml
[routines.nightly]
rules = ["fuzz.properties", "fuzz.xstate-differential", "conformance.order-demo"]
max_attempts = 3
cooldown_minutes = 720
dispatch = ["my-agent", "--task-from-stdin"]
escalate = ["notify-maintainers"]
```

`maat routine run nightly` runs the rules on the current code, with fresh evidence, and updates the findings ledger. Add `--dispatch` to act on the findings. Exit code `0` means no open or escalated findings for the routine.

## Findings ledger

Stored in `.maat/ledger/findings.json` (ignored by git), or wherever `MAAT_LEDGER` points, which is how CI keeps it between runs.

- A finding is identified by a **stable fingerprint** of its rule, kind and error diagnostics, so the same failure is recognized across runs and commits regardless of timing.
- It records occurrences, first and last seen, the latest evidence, diagnostics (including counterexamples) and how to reproduce it.
- A finding is **fixed only when a later run of a routine that evaluates its rule no longer reproduces it.** Nothing else can close it: not an agent, not a dispatch, not an escalation. If it comes back, it reopens.

## Dispatch and escalation

With `--dispatch`, for each open finding of the routine:

| Situation | Action |
|---|---|
| The verifier itself failed or was inconclusive | Escalate to a person; agents cannot fix missing tools or infrastructure |
| Fewer than `max_attempts` attempts and the cooldown has passed | Dispatch to an agent |
| `max_attempts` reached | Escalate to a person |

Dispatch and escalation run the configured command with a remediation task as JSON on stdin: the finding, its reproduction, the branch to work on (`maat/fix-<fingerprint>`), the gate command it must pass and instructions that forbid editing policies. Without a `dispatch` command, findings stay open and are not counted as attempts; without an `escalate` command, escalation only changes the status. These commands run with MAAT's full environment, because agents usually need credentials; they come from policy, like plugin commands.

Agents can also pull work through the MCP tool `maat_findings`, which returns open findings as remediation tasks and has no way to close them.

## Scheduling

### On a machine you control

`scripts/routines/nightly.sh` is built to cost as little as possible:

- it refreshes a separate worktree of `origin/main`, so your working copy and its builds are untouched, and uses its own `CARGO_TARGET_DIR`, so builds are incremental and never contend with development builds;
- it runs `maat routine run nightly --dispatch --skip-if-unchanged`: when `main` has not moved since the last verified run, the verifications are skipped and only pending dispatches and escalations advance;
- it exits quietly when a path it needs lives on a volume that is not mounted;
- on Sundays it also runs the `weekly` routine (mutation testing), which takes tens of minutes and is skipped as well when `main` has not moved since its last run.

A launchd agent runs it once a day at a low priority (`ProcessType` `Background`, `LowPriorityIO`, `Nice`), with machine-specific paths in the agent's environment rather than in the repository.

### Auditing the branch

The nightly routine includes `audit.main-gated` (`scripts/routines/audit-main.mjs`): the newest commit on `main` older than two hours must have a successful run of the `ci` workflow. Runs cancelled because a later push superseded them do not count against it. A push that skipped or failed the merge gate becomes a finding, which matters when the repository host cannot require the check before merging.

### Gesso

`scripts/routines/gesso-dispatch.mjs` turns tasks into Gesso missions: one mission per finding, created on the first dispatch; later attempts, escalation and resolution are logged to that same mission through `GESSO_MISSION`. When a run no longer reproduces a dispatched finding, the dispatch command receives a `resolved` task once. It always runs `gesso` from its own directory with no `GESSO_SESSION`, because Gesso otherwise attaches CLI calls to any live agent session whose directory matches.

### On GitHub Actions


`.github/workflows/routines.yml` runs a routine on demand on GitHub Actions, keeps the ledger in the Actions cache between runs and uploads the report and ledger as artifacts. It has no schedule until one is added. On a machine you control, any scheduler can run `maat routine run nightly --dispatch` in the repository.

## MAAT's own routine

`nightly` runs the property tests of the pure crates with 4,096 cases each, the differential test against real XState with 3,000 random runs, and the Playwright conformance demo. It dispatches and escalates to Gesso with two attempts, 24 hours apart.
