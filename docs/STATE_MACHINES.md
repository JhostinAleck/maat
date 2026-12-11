# State machines

> Spanish version: [es/STATE_MACHINES.md](es/STATE_MACHINES.md)

**Status: implemented in `maat-machines`.** Schemas: `maat schema machine-report` and `maat schema test-paths`. See [ADR-0015](adr/0015-state-machine-analysis.md).

MAAT reads state machines in the **XState v5 JSON configuration format**, the same objects you pass to `createMachine` or design in Stately, and turns them into a graph that can be checked and used to generate tests. It does not run XState.

## What MAAT understands

| Construct | Treatment |
|---|---|
| Nested (compound) states, `initial` | Flattened to atomic states; entering a compound state follows `initial` |
| `on`, `always`, `after`, `invoke.onDone`, `invoke.onError`, `onDone` | Transitions, named after their event (`always`, `after:<delay>`, `invoke.done:<src>`, `invoke.error:<src>`, `done`) |
| Targets `"x"`, `".child"`, `"#id"`, `"#id.path"` | Resolved with XState's rules: sibling, child, or state id |
| Transitions on ancestor states | Apply to descendants; an unguarded transition in a child shadows its ancestors for the same event |
| `guard` | Recorded on the transition and treated as possibly true |
| Several transitions for one event whose exits overlap | Resolved as XState and SCXML do: the one from the deeper state wins, otherwise the earlier one in document order |
| Unguarded `always` or `onDone` | The configuration is transient: XState leaves it within the same macrostep, so it accepts no external events |
| `type: "final"` | Terminal; never a dead end |
| `type: "parallel"`, transitions with several targets, `reenter` | Analyzed as configurations: the set of atomic states active at once, named like `editor.form.valid \| editor.upload.idle`. One event can move several regions; a transition across regions re-enters the others; `onDone` fires when every region is final ([ADR-0016](adr/0016-parallel-states-as-configurations.md)) |
| History states (`type: "history"`, `history: "shallow"` or `"deep"`, optional `target`) | Recorded on exit exactly as XState does (shallow: active children; deep: active atomic descendants) and restored on entry; without a record, the history `target`, the parent's `initial`, or all regions of a parallel parent. Because the record changes future behavior, it is part of the node: `paused @ playing.hist=playing.fast` ([ADR-0018](adr/0018-history-as-recorded-memory.md)) |
| State spaces over 10,000 configurations or 512 simultaneous choices | Not analyzed: the result is `unknown`, never `passed` |

## Checks

Always:

- every target, `initial` and property names an existing state;
- every state is reachable from the initial state;
- every reachable non-final state has a way out.

Properties declared in policy:

```toml
[plugins.machines]
command = ["maat", "plugin", "exec", "machines"]

[rules."machines.order"]
plugin = "machines"
requirement = "mandatory"

[rules."machines.order".config]
machine = "machines/order.json"
forbidden = ["refunded_without_payment"]
must_reach = ["delivered", "cancelled"]
must_pass_through = [{ to = "shipped", via = "paid" }]
```

| Property | Fails when |
|---|---|
| `forbidden` | A listed state (or any state inside it) is reachable |
| `must_reach` | A listed state cannot be reached |
| `must_pass_through` | `to` is reachable without entering `via` |

A state name matches itself and every state nested inside it (`payment` covers `payment.failed`). Join names with `&` to require several states to be active at once, which is how invariants across parallel regions are written: `forbidden = ["editor.form.submitting & editor.upload.uploading"]`.

Every failure comes with a **counterexample**: the shortest event sequence from the initial state, including the guards it relies on, for example `CHECKOUT → payment.pending, invoke.done:charge → paid, SHIP [inStock] → shipped`.

## What a pass means

The analysis is exhaustive over the graph, but the graph is an **over-approximation**: guards may be true or false, and context, actions and timing are not modeled. These assumptions are recorded in the evidence's `scope.assumptions`. Consequences:

- `forbidden` and `must_pass_through` passes are sound: if no path exists in the over-approximation, none exists in the real machine.
- A counterexample may rely on a guard that is never true in practice; it lists those guards so a person can judge.
- `must_reach` passes only show that a path exists if the guards along it allow it.

The assurance level is `static_analysis`, not `proven`.

## Model-based tests

`maat machine paths <file>` (and the MCP tool `maat_machine`) returns, for every transition, the shortest event sequence from the initial state that ends with it. Replaying each sequence against the real implementation, for example with Playwright for UI flows, gives transition coverage. A property test checks that every generated sequence replays on the graph.

```bash
maat machine inspect machines/order.json
maat machine paths machines/order.json --format json
```

## Model checking with TLA+

`maat machine export machines/order.json --out tla --forbidden shipped` writes `Maat_order.tla` and `Maat_order.cfg`: the configurations MAAT found as the values of `state`, one `Step` per transition, final states that stay put, `Allowed` as an invariant built from the `forbidden` patterns, and deadlock checking for dead ends. `java -cp tla2tools.jar tlc2.TLC -config Maat_order.cfg Maat_order.tla` then checks the same graph independently. Guards are nondeterministic, as in MAAT. MAAT's CI runs TLC 1.7.4 on every fixture and requires it to find exactly as many distinct states as MAAT and to report a violated `Allowed` when a reachable state is forbidden. Reachability (`must_reach`) stays MAAT's check, because it asks whether some path exists rather than what holds on every path.

## In the feature map and the UI

A feature's `anchors.machines` must be a structurally valid state machine, not only valid JSON. In `maat ui`, each feature shows its machines as a diagram (initial state highlighted, final states with a double border, states with findings in red, transitions exercised by generated test paths in green) followed by a transition table with the number of test paths that cover each transition. The same data is available at `/api/machine?path=<file>`.

## Conformance with the running app

A model only helps if the implementation follows it. The `@maat/playwright` package (in `packages/maat-playwright`) and the `conformance` plugin close the loop:

1. The app passes `maatInspector()` to XState: `createActor(machine, { inspect: maatInspector() })`. Every real transition is recorded with MAAT's configuration names.
2. `replayPaths()` turns `maat machine paths` into one Playwright test per transition; you only map each event to a user action.
3. The fixture from `@maat/playwright/fixture` writes the recorded transitions of every test to `MAAT_TRACE_DIR`.
4. The `conformance` plugin runs the tests with a fresh trace directory, follows each recorded run through the model (tracking every model node the app could be in, including recorded history), rejects any transition no such node allows (XState's internal events such as `xstate.done.actor.*` map to `invoke.done:*`; `always` and `done` transitions are allowed within one step) and measures transition coverage.

```toml
[plugins.conformance]
command = ["maat", "plugin", "exec", "conformance"]

[rules."conformance.checkout"]
plugin = "conformance"
requirement = "mandatory"
config = { machine = "machines/checkout.json", run = ["pnpm", "exec", "playwright", "test"], cwd = "web", min_coverage = 1.0 }
```

| Result | When |
|---|---|
| `failed` | The tests fail, the app takes a transition the model does not allow, or coverage is below `min_coverage` |
| `unknown` | The tests recorded no transitions for the machine (the inspector or fixture is not wired) |
| `passed` | Every observed transition is in the model and coverage meets the minimum |

The assurance is `tested`. MAAT's own CI runs this chain on a demo app with real XState and Chromium at 100% coverage, and a differential test drives real XState actors with random events and random guards to check that MAAT's model allows every transition XState actually takes.

The Rust crate does not depend on Node for this guarantee: `crates/maat-machines/tests/fixtures/xstate-golden.json` holds thousands of traces recorded from real XState, and a Rust test replays them in both directions. Every step XState took must be allowed by MAAT's model, and every transition in MAAT's model must appear in some real trace. The package's tests fail when the corpus is stale; regenerate it with `MAAT_UPDATE_GOLDEN=1 pnpm test` in `packages/maat-playwright`. The traces record every event sent, including those XState ignores, so a move MAAT would force but XState does not make is caught too. This corpus found two semantic bugs: MAAT accepted external events in transient configurations, and it treated conflicting transitions as a free choice where XState, like SCXML, prefers the transition whose source is deeper and otherwise the earlier one in document order.

## Conformance in production

Tests show what a test suite exercised; telemetry shows what users did. Record transitions as OpenTelemetry span events and check exported spans against the model:

```ts
import { trace } from "@opentelemetry/api";
import { maatInspector, spanSink } from "@maat/playwright/trace";

createActor(orderMachine, { inspect: maatInspector(spanSink(() => trace.getActiveSpan())) });
```

```toml
[rules."conformance.production"]
plugin = "conformance"
requirement = "recommended"
config = { machine = "src/order.json", otlp = ["telemetry/"] }
```

Each transition becomes a `maat.transition` event with `maat.machine`, `maat.from`, `maat.event`, `maat.to` and `maat.session`. `otlp` names OTLP/JSON files, or directories of `.json` and `.jsonl` files, such as those written by the OpenTelemetry Collector's file exporter. Runs are grouped by session (or trace id) and ordered by time, then followed through the model exactly as recorded test runs are. A divergence fails the rule; no transition is `unknown`; the evidence's assurance is `runtime_observed`. MAAT's tests produce the OTLP/JSON with the OpenTelemetry SDK itself. A rule uses either `run` or `otlp`, never both.

