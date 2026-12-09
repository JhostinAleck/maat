# MCP server

> Spanish version: [es/MCP.md](es/MCP.md)

`maat mcp` serves the [Model Context Protocol](https://modelcontextprotocol.io) over stdio, so coding agents can ask MAAT what governs a repository and whether their work may proceed. See [ADR-0014](adr/0014-dual-era-mcp-server.md).

## Connecting a client

Claude Code:

```bash
claude mcp add maat -- maat mcp
```

Any stdio client works the same way: run `maat mcp` with the repository (or any directory inside it) as the working directory.

## Protocol versions

The server is dual-era, as the specification allows:

| Era | Versions | How a client uses it |
|---|---|---|
| Modern | `2026-07-28` | Every request carries `_meta["io.modelcontextprotocol/protocolVersion"]`; `server/discover` advertises versions and capabilities |
| Legacy | `2025-11-25`, `2025-06-18`, `2025-03-26` | `initialize` handshake, then requests without `_meta` |

A request for an unsupported modern version returns `UnsupportedProtocolVersionError` (`-32022`) with the supported versions. Responses are tested against the official JSON schemas of `2026-07-28` and `2025-11-25`, vendored in `crates/maat-mcp/tests/fixtures/`.

## Tools

| Tool | Read-only | Purpose |
|---|---|---|
| `maat_rules` | yes | Effective rules: level, lock, plugin, origin, gates, hooks, excluded paths |
| `maat_explain_rule` | yes | One rule: origin, configuration, exceptions, gates, hooks, latest result |
| `maat_features` | yes | Feature map with each feature's status |
| `maat_features_for_paths` | yes | Which features a set of changed paths affects |
| `maat_machine` | yes | Analyze a state machine and get event sequences covering every transition, for model-based tests |
| `maat_findings` | yes | Open findings from outer-loop routines as remediation tasks; cannot close them |
| `maat_check` | no | Run verifications and store evidence; returns diagnostics, locations, help and reproduction |
| `maat_gate` | no | Decide whether a gate allows the current code; `fresh` (default true) runs the verifications now; `base` reports policy weakening |

Every tool returns `structuredContent` that conforms to its declared `outputSchema`, plus the same JSON as text. Tool failures (bad arguments, unknown rules, an uninitialized repository) come back as results with `isError: true` so the model can correct itself; an unknown tool is a protocol error.

## What the server deliberately cannot do

There is no tool to edit policies, add exceptions or approve policy changes, and `maat_gate` rejects a `policy_changes_approved` argument. An agent can find out what blocks it and fix the code, but it cannot grant itself permission. The server's instructions tell the agent that a task is done only when `maat_gate` returns `allow` for `merge`.
