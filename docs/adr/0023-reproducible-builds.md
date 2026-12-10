# ADR-0023: Release binaries are reproducible and checked twice

- Status: accepted
- Date: 2026-12-10

## Context

MAAT decides whether code may merge, so whoever distributes its binary could weaken every gate. Pinned toolchains and lockfiles say what goes into a build; they do not show that a given binary came from a given commit.

## Decision

- `cargo xtask release` builds the UI with the locked pnpm dependencies and `maat` with the pinned toolchain, `--locked`, and `--remap-path-prefix` for the source, target and Cargo home directories, then prints the sha256. Cargo's `trim-paths` would replace the remapping but is not stable yet.
- `cargo xtask repro` creates two worktrees of the current commit at different paths, builds each into its own target directory and fails unless the binaries are byte-identical.
- It runs weekly in the Mac mini routine, skipped when `main` has not moved, and in the `reproducible` GitHub workflow on tags or on demand, which publishes the Linux binary with `SHA256SUMS`. It is not part of every CI run because it costs two full release builds.

## Consequences

- Anyone with the same toolchain and platform can rebuild a release and compare its hash.
- Reproducibility is checked per platform; binaries for different targets differ by nature.
- A dependency that embeds build-time state would make `repro` fail, which is the intended signal.

## Revisit when

Cargo stabilizes `trim-paths`, or releases need signatures in addition to checksums.
