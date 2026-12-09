# ADR-0014: A dual-era MCP server without approval powers

- Status: accepted
- Date: 2026-12-09

## Context

Agents need structured access to rules, features and gates. The MCP revision `2026-07-28` removed the `initialize` handshake in favor of per-request metadata and `server/discover`, while most clients in use still speak `2025-11-25` or earlier. Rust SDKs track the protocol with their own release cadence and an async runtime MAAT does not otherwise need.

## Decision

- Implement the stdio transport and the few methods MAAT needs directly (`server/discover`, `initialize`, `ping`, `tools/list`, `tools/call`), synchronously, in `maat-mcp`.
- Support modern `2026-07-28` and legacy `2025-11-25`, `2025-06-18` and `2025-03-26`, as the specification allows for dual-era servers.
- Validate responses in tests against the official JSON schemas of both eras, vendored as fixtures, and validate every tool's structured output against its declared output schema.
- Expose only tools that read state or run verifications. No tool edits policies or approves policy changes.

## Consequences

- No async runtime or SDK dependency; the protocol surface is small and fully tested.
- New protocol revisions require updating `maat-mcp` and its fixtures by hand.
- An agent can run `maat_check` and `maat_gate`, which execute the commands declared by policy, exactly as the CLI would.

## Revisit when

MAAT needs resources, prompts, subscriptions or the Streamable HTTP transport.
