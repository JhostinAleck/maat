# Roadmap

> Spanish version: [es/ROADMAP.md](es/ROADMAP.md)

Every iteration must leave `cargo xtask ci` green and something demonstrable end to end.

## 0. Foundations (done)

- Rust workspace with strict lints, pinned toolchain and crate dependency rules.
- Domain: identifiers, `Outcome`, `Assurance`, `Evidence` with invariants.
- Pure, fail-closed gate with six verified properties.
- `maat gate evaluate` and `maat schema` CLI, with exit codes and end-to-end tests.
- Generated JSON Schemas and derived TypeScript types, with drift checks.
- Minimal UI showing a decision, in English and Spanish.
- CI on Linux, macOS and Windows.

## 1. Vertical MVP

1. `maat init` creates `.maat/maat.yaml`.
2. Configuration loading and validation against its schema.
3. Policy resolution: organization → repository → path, with `locked` and expiring exceptions.
4. Subprocess plugin host.
5. First real plugin: TypeScript/JavaScript import boundaries using oxc.
6. `commit.before` and `merge.before` hooks.
7. Local evidence store and SARIF export.
8. Policy weakening detection → `require_approval`.
9. `maat explain --json`: what failed, why it applies, where it is defined and how to reproduce it.
10. Example repository with deliberate violations and a test that walks the whole loop: block → fix → allow.
11. MAAT verifying itself in its own CI.

## 2. Feature map and UI

- `.maat/features/*.yaml` with verifiable anchors: routes, files, machines and tagged tests.
- Missing anchors → `failed`; features without recent evidence → `unknown`.
- `maat ui`: local server with the embedded UI (feature map, detail and gate status).
- MCP server for agents.

## 3. State machines

- XState v5 JSON format.
- Static validation: unreachable states, reachable forbidden states, dead ends.
- Path generation for model-based tests; a Playwright plugin that runs them.
- Diagram view with transition coverage.

## 4. Outer loop

Only after iterations 1–3 reliably block bad changes: scheduled routines that run verifiers and fuzzers continuously, store counterexamples, and open fix PRs through agents, each PR still passing the same gates.

## Later

Runtime conformance (OpenTelemetry, browser), TLA+ export, adapters for Lean, Alloy and Z3, WASM plugins, signed evidence, `cargo-deny`, mutation testing with `cargo-mutants` and editing from the UI.
