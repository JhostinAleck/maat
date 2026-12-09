# ADR-0006: Plugins as subprocesses speaking JSON

- Status: proposed
- Date: 2026-12-09

## Context

MAAT must not know every language or tool. Options: subprocess + JSON, persistent JSON-RPC, WASM components, dynamic libraries. See [PLUGIN_PROTOCOL.md](../PLUGIN_PROTOCOL.md).

## Decision

Start with subprocess + JSON over stdin/stdout, a versioned integer protocol, and explicitly trusted plugins only. The engine, not the plugin, builds the evidence. Malformed output, non-zero exit or timeout yield `error`.

## Consequences

- Plugins can be written in any language and wrap existing tools directly.
- Isolation relies on the OS until WASM or sandboxing arrives.

## Revisit when

Untrusted third-party plugins become a requirement, or per-call startup cost dominates.
