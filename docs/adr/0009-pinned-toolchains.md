# ADR-0009: Pinned toolchains and dependencies

- Status: accepted
- Date: 2026-12-09

## Context

Unpinned compilers, packages or CI actions change behavior silently and are supply-chain risks.

## Decision

- Rust pinned in `rust-toolchain.toml` (1.100.1); builds use `--locked`.
- pnpm pinned through `packageManager`; dependencies saved exact; installs use `--frozen-lockfile`.
- TypeScript pinned to 6.0.3 because typescript-eslint 8.75 supports `<6.1`; TypeScript 7 waits until the linter supports it.
- GitHub Actions pinned by commit SHA with the tag as a trailing note.

## Consequences

Upgrades are explicit, reviewable changes. Automated update PRs (Renovate or Dependabot) are a later step.

## Revisit when

typescript-eslint supports TypeScript 7.
