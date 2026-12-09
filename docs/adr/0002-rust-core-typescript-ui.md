# ADR-0002: Rust for the core and CLI, TypeScript for the UI

- Status: accepted
- Date: 2026-12-09

## Context

MAAT runs on every commit and in CI, walks and hashes repositories, parses source code for architecture rules, and should eventually host isolated plugins. It also needs a human-friendly UI, a feature map and state machine views. Candidates: Rust, Go, Python, TypeScript.

## Decision

- Core, CLI and MCP server in **Rust**, shipped as a single static binary.
- UI in **TypeScript** (Vite + React), embedded in the binary.
- Plugins in any language through the subprocess protocol (ADR-0006).
- State machines use the XState v5 JSON format, analyzed in Rust, without executing XState in the core.

## Consequences

- Millisecond startup in hooks; the fastest available parsing and walking libraries (oxc, tree-sitter, `ignore`, blake3); wasmtime available for future WASM plugins.
- Exhaustive `match` over enums makes fail-closed handling a compiler guarantee.
- Slower iteration than Go or TypeScript; mitigated by keeping the core small, avoiding unnecessary async and lifetimes, and pushing non-critical work into plugins.
- Two languages; contract drift is prevented by ADR-0005.

## Revisit when

Iteration speed becomes the main bottleneck and runtime performance stops mattering.
