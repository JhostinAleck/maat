# ADR-0005: Contracts generated from Rust types

- Status: accepted
- Date: 2026-12-09

## Context

Evidence, gates, decisions, plugin messages and configuration are read by agents, plugins, CI and the UI. Hand-written schemas and types drift.

## Decision

Rust types are the source of truth. `cargo xtask schemas` writes JSON Schema (draft 2020-12, via schemars) to `schemas/`. `pnpm types` generates TypeScript from those schemas into `ui/src/generated/`. Both outputs are committed and CI fails on drift. JSON output formats are additionally pinned by insta snapshots and round-trip tests.

## Consequences

- Any contract change is visible in review.
- Breaking changes are not yet detected automatically; a compatibility check between schema versions is a later step.

## Revisit when

External consumers need a stability guarantee; then add semver checks on schemas.
