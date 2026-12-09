# Architecture

> Spanish version: [es/ARCHITECTURE.md](es/ARCHITECTURE.md)

A modular monolith: a single `maat` binary (Rust) with the UI (TypeScript) embedded, and plugins as external processes.

## Core separation

Each concept lives in its own place and never mixes with the others:

| Concept | Where |
|---|---|
| Rule definition | policies (`maat-policy`, pending) |
| Execution mechanism | plugins (`maat-plugin`, pending) |
| Evaluation result | `Outcome` in `maat-domain` |
| Generated evidence | `Evidence` in `maat-domain`, store in `maat-evidence` (pending) |
| Allow/block decision | `maat-trust` |

## Crates

```text
maat-domain    pure types: identifiers, Outcome, Assurance, Evidence, Diagnostic
maat-trust     gate evaluation; pure and fail-closed
maat-policy    policy loading and resolution           (pending)
maat-plugin    subprocess plugin protocol and host     (pending)
maat-evidence  evidence store, SARIF export            (pending)
maat-engine    hook and verification orchestration     (pending)
maat-cli       the `maat` binary
xtask          automation for this repository
ui             web application (Vite + React + TypeScript)
```

## Dependency rules

Checked on every `cargo xtask arch` run from `cargo metadata`. A new crate or a new dependency not declared in `xtask/src/arch.rs` breaks CI.

```text
maat-cli ──► maat-trust ──► maat-domain
   └──────────────────────────► maat-domain
```

- `maat-domain` may depend only on `serde`, `schemars` and `thiserror`: no I/O, no clock, no processes.
- `maat-trust` is pure: same input, same decision.
- Once they exist, `maat-engine` will be the only crate combining policies, plugins, evidence and gates, and the CLI will depend only on it and the domain.

## Public contracts

Documents that cross boundaries (evidence, gate, decision, later the plugin protocol and configuration) are versioned contracts:

1. They are defined as Rust types.
2. `cargo xtask schemas` generates JSON Schema into `schemas/`.
3. `pnpm types` generates TypeScript types into `ui/src/generated/`.
4. CI fails if either is out of date.

The core and the UI cannot drift apart, and a contract change always shows up in the diff.

## Regression guards

`cargo xtask ci` is the single entry point, identical locally and in CI (Linux, macOS and Windows):

1. `cargo fmt --check`
2. `cargo clippy -D warnings` with strict lints: no `unwrap`, `panic` or `unsafe`, and no wildcard arms when matching enums.
3. `cargo test`: unit, property-based (proptest), snapshot (insta) and end-to-end CLI tests.
4. Schema drift.
5. Architecture rules.
6. Documentation parity between English and Spanish.
7. UI: generated-type drift, Prettier, type-aware ESLint, `tsc`, Vitest and build.

Pinned toolchains: Rust in `rust-toolchain.toml`, Node and pnpm in `ui/package.json`, GitHub Actions by SHA.
