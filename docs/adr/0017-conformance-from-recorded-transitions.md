# ADR-0017: Conformance from transitions recorded during tests

- Status: accepted
- Date: 2026-12-09
- Extends: ADR-0015, ADR-0016

## Context

Model checking says what the design allows; it says nothing about whether the app does it. Generated test paths only help if something checks what actually happened while they ran.

## Decision

- Apps record real transitions through XState's `inspect` option with `maatInspector()`, which emits only when the snapshot actually changes and names configurations exactly as MAAT does.
- A Playwright auto fixture writes each test's transitions to `MAAT_TRACE_DIR`; `replayPaths()` generates one test per transition from `maat machine paths`.
- The `conformance` plugin runs the test command itself with a new temporary trace directory, so traces cannot come from an earlier run, then requires every observed transition to be explained by one model edge plus eventless or done edges, and computes transition coverage. The assurance is `tested`.
- XState internal event names are mapped to model events by prefix (`xstate.done.actor.*` → `invoke.done:*`, `xstate.error.actor.*` → `invoke.error:*`, `xstate.after.<delay>.*` → `after:<delay>`, `xstate.done.state.*` → `done`).
- A differential test runs real XState with random events and guards and requires MAAT's model to allow every transition XState takes. It caught a mutation of MAAT's parallel-state semantics when tried.

## Consequences

- Divergence between implementation and model blocks merges with the exact transition that diverged.
- Matching invoked actors by prefix accepts any invoke from the same state; models with several invokes per state are checked less precisely.
- Coverage counts transitions, not paths or data.

## Revisit when

Apps use statechart libraries other than XState, or invoke ids need exact matching.
