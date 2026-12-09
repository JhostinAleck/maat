# Plugin protocol

> Spanish version: [es/PLUGIN_PROTOCOL.md](es/PLUGIN_PROTOCOL.md)

**Status: version 1 implemented.** Schemas: `maat schema verify-request` and `maat schema verify-response`.

## Transport

Plugins are **external processes** exchanging one JSON document each way over stdin and stdout ([ADR-0006](adr/0006-subprocess-plugins.md)). First-party plugins are compiled into `maat` and run as `maat plugin exec <name>`, still as a subprocess ([ADR-0012](adr/0012-bundled-plugins.md)).

Alternatives considered:

| Mechanism | For | Against |
|---|---|---|
| Subprocess + JSON (chosen) | Any language; reuses existing tools; simple | Startup cost per call; isolation left to the OS |
| Persistent JSON-RPC | No startup cost; streaming | More complex lifecycle and concurrency |
| WASM (component model) | Real isolation and fine-grained permissions | Few verification tools compile to WASM; young ecosystem |
| Dynamic libraries | Fast | No isolation; fragile ABI |

## Declaring a plugin

```toml
[plugins.architecture]
command = ["maat", "plugin", "exec", "architecture"]
timeout_ms = 30000
```

A command that starts with `maat` runs the currently executing binary. A command containing `/` or `\` is relative to the repository root. Anything else is looked up in `PATH`.

## Lifecycle of a verification

1. MAAT writes a `VerifyRequest` to stdin: `protocol`, `rule`, effective `config`, repository `root` and the `exclude` globs from active exceptions.
2. The plugin writes a `VerifyResponse` to stdout: `protocol`, `version`, optional `engine`, `outcome`, `assurance`, `scope` and `diagnostics`.
3. The engine wraps the response into an `Evidence`: it adds the policy reference, verifier, subject, input digest, timing, reproduction command and content-derived id. **A plugin never builds the full evidence**, so it cannot lie about the subject or the policy.
4. If the response is inconsistent (for example `failed` without an error diagnostic), the engine records `error` and explains why.

## Host guarantees

- Environment cleared except `PATH`, `HOME`, `USERPROFILE`, `SYSTEMROOT`, `TEMP`, `TMP`, `LANG` and `PATHEXT`.
- Working directory is the repository root.
- Timeout (default 60 s), after which the process is killed.
- Stdout capped at 16 MiB, stderr at 64 KiB.
- Failure to start, a non-zero exit code, invalid JSON, a protocol mismatch or a timeout produce `outcome: error`, never `passed`.
- Rules run in parallel; results are reported in rule order.

## Versioning

`protocol` is an integer, currently `1`. Messages reject unknown fields, so any change to them is a new protocol version.

## The architecture plugin

Configuration of `maat plugin exec architecture`:

| Key | Meaning |
|---|---|
| `layers` | Layer name → glob or list of globs (repository-relative). Files in no layer are ignored. |
| `allow` | Layer → layers it may import. Imports within the same layer are always allowed. |
| `deny_packages` | Layer → npm packages it must not import (`pg`, `@scope/pkg`). |
| `ignore_dynamic_imports` | When `false` (default), `import()` with a computed specifier makes the result `unknown`. |

It parses `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs` and `.cjs` files with oxc, respects `.gitignore`, and checks static imports, re-exports and literal dynamic imports. Relative specifiers resolve to files, including `.js` → `.ts` and `index` files. Files that do not parse make the result `unknown`. Not supported yet: `require()`, and path aliases from `tsconfig.json`.
