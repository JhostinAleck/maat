# Architecture

> Spanish version: [es/ARCHITECTURE.md](es/ARCHITECTURE.md)

A modular monolith: a single `maat` binary (Rust) that bundles the first-party plugins and, later, the UI (TypeScript). Plugins run as subprocesses speaking a versioned JSON protocol.

## Core separation

Each concept lives in its own place and never mixes with the others:

| Concept | Where |
|---|---|
| Rule definition | policy files, resolved by `maat-policy` |
| Execution mechanism | plugins, run by the host in `maat-engine` |
| Evaluation result | `Outcome` in `maat-domain` |
| Generated evidence | `Evidence` in `maat-domain`, built and stored by `maat-engine` |
| Allow/block decision | `maat-trust` |

## Crates

```text
maat-domain               pure types: identifiers, Outcome, Assurance, Evidence, Diagnostic
maat-trust                gate evaluation; pure and fail-closed
maat-policy               TOML policy documents, layered resolution, weakening detection; pure
maat-protocol             plugin protocol messages (VerifyRequest, VerifyResponse)
maat-plugin-architecture  import boundaries between layers for JS/TS, using oxc
maat-plugin-command       runs a declared command, such as a test suite, as tested evidence; the conformance plugin
maat-machines             XState v5 JSON state machines: graph, checks, counterexamples, test paths
maat-routines             outer loop: findings ledger, fingerprints, remediation tasks, dispatch planning; pure
maat-features             feature map: documents, verifiable anchors, status, and the features plugin
maat-mcp                  Model Context Protocol server over stdio for agents
maat-engine               workspace loading, git subject, plugin host, evidence store, check and gate
maat-sandbox-windows      runs a plugin in an AppContainer and a job object on Windows; the only crate allowed `unsafe`
maat-cli                  the `maat` binary, including the `maat ui` server with the UI embedded at build time
xtask                     automation for this repository
packages/maat-playwright  TypeScript: XState inspector, Playwright trace fixture and replayPaths
ui                        web application (Vite + React + TypeScript)
```

## Dependency rules

Checked on every `cargo xtask arch` run from `cargo metadata`. A new crate or a new dependency not declared in `xtask/src/arch.rs` breaks CI.

```text
maat-cli ──► maat-engine ──► maat-policy ──► maat-trust ──► maat-domain
   │              ├────────► maat-protocol ─────────────────► maat-domain
   └──► maat-plugin-architecture ──► maat-protocol
```

- `maat-domain`, `maat-trust` and `maat-policy` are pure: no I/O, no clock, no processes. The engine passes them the date and the files.
- `maat-engine` is the only crate that touches the file system, git and subprocesses.
- The CLI depends on the engine (which re-exports the domain, policy, protocol and trust crates) and on the bundled plugin.

## Flow of a check

1. `Workspace::discover` finds `.maat/maat.toml` and loads every file it `extends`.
2. `maat-policy` resolves the layers into effective rules with their origin.
3. `current_subject` identifies exactly what is being verified: the commit when the tree is clean, otherwise a digest of the working tree.
4. For each selected rule, the host runs the plugin with a `VerifyRequest`.
5. The engine turns the `VerifyResponse` into `Evidence`, adding the policy digest, the subject and the timing, and stores it in `.maat/evidence/`.
6. A gate evaluates the stored evidence, or with `--fresh` runs the checks itself, and compares policies with a base revision when `--base` is given.

## Public contracts

Documents that cross boundaries are versioned contracts: evidence, gate, decision, policy, plugin messages, check report and gate report.

1. They are defined as Rust types.
2. `cargo xtask schemas` generates JSON Schema into `schemas/`.
3. `pnpm types` generates TypeScript types into `ui/src/generated/`.
4. CI fails if either is out of date.

## Regression guards

`cargo xtask ci` is the single entry point, identical locally and in CI. CI runs on Linux and Windows; macOS, the development platform, runs it locally because hosted macOS runners are scarce and costly for private repositories:

1. `cargo fmt --check`
2. `cargo clippy -D warnings` with strict lints: no `unwrap`, `panic` or `unsafe`, and no wildcard arms when matching enums. Outside Windows it also runs for the Windows target, to catch code that only compiles there.
3. `cargo test`: unit, property-based (proptest), snapshot (insta), plugin and end-to-end CLI tests.
4. Schema drift.
5. Architecture rules between crates.
6. Documentation parity between English and Spanish.
7. MAAT governing itself: `maat gate evaluate merge --fresh` against `.maat/maat.toml`, which enforces layers in the UI.
8. UI: generated-type drift, Prettier, type-aware ESLint, `tsc`, Vitest and build.

`cargo deny check` also runs in every CI: known vulnerabilities, allowed licenses and crates.io as the only source.

Tests are themselves tested. The `weekly` routine runs `cargo mutants` on the core crates (`maat-domain`, `maat-trust`, `maat-routines`, `maat-policy`, `maat-machines`): it injects small bugs and requires the tests to catch every one. A surviving mutant becomes a finding like any other.

`cargo xtask repro` checks that two release builds of the same commit from different paths are identical ([ADR-0023](adr/0023-reproducible-builds.md)).

On pull requests, CI also runs the gate with `--base` to require approval for policy weakening.

Pinned toolchains: Rust in `rust-toolchain.toml`, Node and pnpm in `ui/package.json`, GitHub Actions by SHA.
