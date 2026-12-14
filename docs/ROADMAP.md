# Roadmap

> Spanish version: [es/ROADMAP.md](es/ROADMAP.md)

Every iteration must leave `cargo xtask ci` green and something demonstrable end to end.

## 0. Foundations (done)

- Rust workspace with strict lints, pinned toolchain and crate dependency rules.
- Domain: identifiers, `Outcome`, `Assurance`, `Evidence` with invariants.
- Pure, fail-closed gate verified with properties.
- Generated JSON Schemas and derived TypeScript types, with drift checks.
- Minimal UI showing a decision, in English and Spanish.
- CI on Linux and Windows; macOS covered locally.

## 1. Vertical MVP (done)

1. `maat init` creates `.maat/maat.toml` and ignores the evidence store.
2. TOML configuration validated by strict types and a published schema.
3. Policy resolution across `extends` layers, with locked rules and expiring exceptions.
4. Subprocess plugin host with a cleared environment, timeouts and output limits.
5. Architecture plugin for JS/TS import boundaries using oxc.
6. `commit.before` and `merge.before` hooks, and `maat hook install`.
7. Local evidence store with content-hash integrity.
8. Policy weakening detection → `require_approval`.
9. `maat check --format json` gives the agent what failed, where, why it applies, where the rule is defined and how to reproduce it.
10. Example repository with a deliberate violation, and end-to-end tests of the whole loop: block → fix → allow, plus attempts to lower a locked rule, weaken a policy, break a plugin and forge evidence.
11. MAAT verifies its own UI layers in its CI with `--fresh`.

12. `maat check --format sarif` emits SARIF 2.1.0, validated in tests against the official OASIS schema.
13. `maat explain <rule>` tells an agent where a rule comes from, where it applies and its latest result.

## 2. Feature map and UI (done)

- Done: `.maat/features/*.toml` with verifiable anchors (files, tests, text, machines, dependencies, rules), the `features` plugin, `maat feature list` and `maat feature inspect`, and MAAT's own feature map. See [FEATURE_MAP.md](FEATURE_MAP.md).
- Done: the `command` plugin runs test suites and records `tested` evidence. MAAT's own features are `verified` by its Rust and UI tests.
- Done: `maat ui`, a read-only server on 127.0.0.1 with the UI embedded in the binary: feature map, feature detail with the diagnostics of failing rules, and gate status, in English and Spanish.
- Done: `maat mcp`, a dual-era MCP server (2026-07-28 and 2025-11-25 and earlier) with tools for rules, features, checks and gates, tested against the official schemas. See [MCP.md](MCP.md).

## 3. State machines (done)

- Done: XState v5 JSON analysis with structural checks, `forbidden`, `must_reach` and `must_pass_through` properties with counterexamples, test paths covering every transition, the `machines` plugin, `maat machine`, the `maat_machine` MCP tool, and machine validation in feature anchors. See [STATE_MACHINES.md](STATE_MACHINES.md).
- Done: diagram view in `maat ui` with the transitions covered by generated test paths.
- Done: parallel states analyzed as configurations, with `&` invariants across regions.
- Done: `@maat/playwright` (XState inspector, trace fixture, `replayPaths`) and the `conformance` plugin, which checks recorded transitions against the model and enforces transition coverage; a differential test against real XState.
- Done: shallow and deep history states, with conformance checked along whole runs so recorded history is respected.

Original scope:

- XState v5 JSON format.
- Static validation: unreachable states, reachable forbidden states, dead ends.
- Path generation for model-based tests; a Playwright plugin that runs them.
- Diagram view with transition coverage.

## 4. Outer loop (done)

- Routines in policy, a findings ledger with stable fingerprints that closes only on non-reproduction, budgeted dispatch to agents, escalation to people, the `maat_findings` MCP tool and a manual GitHub workflow. MAAT's own `nightly` routine fuzzes its pure crates and the XState differential test. See [OUTER_LOOP.md](OUTER_LOOP.md).

Original scope:

Only after iterations 1–3 reliably block bad changes: scheduled routines that run verifiers and fuzzers continuously, store counterexamples, and open fix PRs through agents, each PR still passing the same gates.

## 5. Hardening (done)

- `cargo deny check` in every CI: vulnerabilities, licenses and sources.
- Mutation testing with `cargo mutants` on the core crates, run weekly as a routine; every viable mutant is caught.
- A golden corpus of real XState traces replayed by the Rust tests in both directions; it found and fixed external events accepted in transient configurations.
- The nightly and weekly routines run on a machine you control at background priority, skip unchanged code and turn findings into Gesso missions that are told when the finding is resolved.

## 6. Protected verification (done)

- `[[protected]]` paths: weakening tests, assertions, fixtures or verifier configuration requires an approval separate from policy approval, also enforced on MAAT itself ([ADR-0020](adr/0020-protected-verification.md)).

## 7. Plugin isolation (done)

- Plugins run confined by default (`sandbox-exec` on macOS, Landlock on Linux): no home directory, no other processes, no network, writes only to a private temporary directory; running without isolation is a visible policy decision recorded in evidence ([ADR-0021](adr/0021-plugin-isolation.md)).

## 8. Shared policy packages (done)

- `extends` accepts packages from other git repositories pinned by commit and sha256, cached and verified on every load; `maat policy pin` writes the entry ([ADR-0022](adr/0022-pinned-policy-packages.md)).

## 9. Reproducible builds (done)

- `cargo xtask release` builds with remapped paths and prints the sha256; `cargo xtask repro` proves two builds from different paths are identical, weekly on the Mac mini and in the `reproducible` workflow ([ADR-0023](adr/0023-reproducible-builds.md)).

## 10. Formal, runtime and interactive verification (done)

- TLA+: `maat machine export` writes a module and TLC configuration; CI requires TLC to find exactly MAAT's states and to catch forbidden ones.
- Z3: the `smt` plugin proves SMT-LIB2 properties and reports the solver's model as the counterexample.
- OpenTelemetry: `spanSink` records transitions as span events, and the `conformance` plugin checks OTLP/JSON exports against the model with `runtime_observed` evidence.
- UI editing: `maat ui --edit` changes rule levels and adds exceptions with a preview of weakenings, behind a per-session token.
- WebAssembly plugins: run in wasmi with WASI, read-only repository and nothing else, on every platform ([ADR-0024](adr/0024-webassembly-plugins.md)).

## 11. Signed evidence (done)

- `maat key generate`, Ed25519 signatures on evidence and `[signing]` in policy, so gates can accept evidence produced on a trusted machine without recomputing it ([ADR-0025](adr/0025-signed-evidence.md)).

## 12. Lean and Alloy (done)

- The `lean` plugin checks proofs and rejects `sorry` and unintended axioms; the `alloy` plugin checks models within scope and attaches counterexamples. Both run against real tools in CI.

## 13. Expected values (done)

- In `weakening` mode, changing the literal values an assertion compares, also on their own line inside a multi-line assertion or an inline snapshot, or changing a recorded snapshot file, requires `maat:verification-approved`; renaming, reformatting or moving assertions does not ([ADR-0026](adr/0026-expected-value-changes.md)).

## 14. WebAssembly components (done)

- Plugins can be WASI preview 2 components of the `maat:plugin/verifier` WIT world, built for `wasm32-wasip2`; they run in Wasmtime's Pulley interpreter with the same read-only repository, no network and the same limits as preview 1 modules, which stay in wasmi ([ADR-0027](adr/0027-webassembly-components.md)).

## 15. Native plugin isolation everywhere (done)

- Windows plugins run in an AppContainer inside a job object; on Linux a seccomp filter leaves plugins without network access with only Unix sockets, closing UDP; on macOS the profile denies Mach services outside a short list, shared memory, System V IPC, Apple events and signals to other processes ([ADR-0028](adr/0028-native-isolation-on-every-platform.md)).
