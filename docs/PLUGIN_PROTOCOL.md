# Plugin protocol

> Spanish version: [es/PLUGIN_PROTOCOL.md](es/PLUGIN_PROTOCOL.md)

**Status: proposal, not implemented.**

## Initial decision

Plugins are **external processes** exchanging JSON over stdin and stdout. Language-agnostic, easy to debug, and it does not tie the core to any runtime. See [ADR-0006](adr/0006-subprocess-plugins.md).

Alternatives considered:

| Mechanism | For | Against |
|---|---|---|
| Subprocess + JSON (chosen) | Any language; reuses existing tools; simple | Startup cost per call; isolation left to the OS |
| Persistent JSON-RPC | No startup cost; streaming | More complex lifecycle and concurrency |
| WASM (component model) | Real isolation and fine-grained permissions | Few verification tools compile to WASM; young ecosystem |
| Dynamic libraries | Fast | No isolation; fragile ABI |

Persistent JSON-RPC and WASM remain compatible evolutions: the message contract stays, only the transport changes.

## Manifest

```json
{
  "protocol": 1,
  "id": "architecture",
  "version": "0.1.0",
  "command": ["maat-plugin-architecture"],
  "capabilities": {
    "rules": ["architecture.layers", "architecture.cycles"]
  },
  "permissions": { "read": ["**"], "network": false, "env": [] }
}
```

## Verification lifecycle

1. MAAT writes a `VerifyRequest` to the plugin's stdin: protocol, rule, effective configuration, repository root, subject, changed files and time limits.
2. The plugin answers with a `VerifyResponse` on stdout: outcome, assurance, diagnostics, artifacts and reproduction.
3. The engine wraps the response into an `Evidence`: it adds policy, verifier, subject, input digest, timing and identifier. **A plugin never builds the full evidence**, so it cannot lie about the subject or the policy.
4. Non-JSON stdout, a non-zero exit code or a timeout produce `outcome: error`, never `passed`.

## Versioning

`protocol` is an integer. MAAT supports an explicit range of versions; a plugin outside it is rejected with a clear diagnostic. Messages are defined as Rust types with generated schemas, like evidence.
