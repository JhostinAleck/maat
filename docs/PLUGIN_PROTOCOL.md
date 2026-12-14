# Plugin protocol

> Spanish version: [es/PLUGIN_PROTOCOL.md](es/PLUGIN_PROTOCOL.md)

**Status: version 1 implemented.** Schemas: `maat schema verify-request` and `maat schema verify-response`.

## Transport

Plugins are **external processes** exchanging one JSON document each way over stdin and stdout ([ADR-0006](adr/0006-subprocess-plugins.md)). First-party plugins are compiled into `maat` and run as `maat plugin exec <name>`, still as a subprocess ([ADR-0012](adr/0012-bundled-plugins.md)).

Alternatives considered:

| Mechanism | For | Against |
|---|---|---|
| Subprocess + JSON (chosen) | Any language; reuses existing tools; simple | Startup cost per call; isolation relies on OS sandboxes |
| Persistent JSON-RPC | No startup cost; streaming | More complex lifecycle and concurrency |
| WASM (component model) | Real isolation and fine-grained permissions | Few verification tools compile to WASM; supported as an option, see below |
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

- Environment cleared to a base allowlist of non-secret system variables (`PATH`, `HOME`, `TMPDIR`, `LANG`, `USERPROFILE`, `SYSTEMROOT`, `ProgramFiles`, `ProgramFiles(x86)`, `APPDATA` and similar; see `BASE_ENV` in `crates/maat-engine/src/host.rs`) plus the variables a plugin declares in `env`, e.g. `env = ["CARGO_HOME"]`. Toolchains need the system variables: without them MSVC linking fails on Windows.
- Working directory is the repository root.
- Timeout (default 60 s), after which the process is killed.
- Stdout capped at 16 MiB, stderr at 64 KiB.
- Failure to start, a non-zero exit code, invalid JSON, a protocol mismatch or a timeout produce `outcome: error`, never `passed`.
- Rules run in parallel; results are reported in rule order.

## Isolation

Every plugin declares how it is confined:

```toml
[plugins.lint]
command = ["tools/lint-plugin"]
isolation = "sandbox"
read = ["~/.config/lint"]
write = ["target/lint"]
network = false
```

| `isolation` | Meaning |
|---|---|
| `sandbox` (default) | Confined; if the platform cannot confine it, the result is `error`. |
| `sandbox_if_available` | Confined where possible; otherwise it runs and the evidence records the assumption `the plugin ran without isolation`. |
| `none` | Not confined; the evidence records it. For plugins that run whole toolchains, such as `command` and `conformance`. |

Inside the sandbox a plugin can read the repository, the `maat` binary, system directories and the paths in `read`; it can write only to a private temporary directory, created for each run and exposed as `TMPDIR`, `TMP` and `TEMP`, and to the paths in `write`; it cannot use the network unless `network = true`. The home directory, `/Users` and `/Volumes` are hidden except what is declared. Relative paths are relative to the repository and `~/` to the home directory. Plugin definitions are immutable across layers and changing one is a policy weakening, so loosening isolation needs approval.

| Platform | Mechanism |
|---|---|
| macOS | `sandbox-exec` with a generated profile; it also hides other processes, denies Mach services outside logging, notifications and user lookups (the keychain and pasteboard included), shared memory, System V IPC, Apple events and signals to other processes. |
| Linux | Landlock (ABI v4, kernel 6.7 or later) applied by `maat sandbox exec` before it runs the plugin; of `/proc`, only the plugin's own process is visible. Without `network`, a seccomp filter then allows only Unix sockets, so UDP and raw sockets are closed too. A kernel that cannot enforce either fully counts as unavailable. |
| Windows | An AppContainer started by `maat sandbox exec` inside a job object: MAAT grants the container read access to the repository and `read` paths and write access to the temporary directory and `write` paths; the job kills the process tree when the plugin ends, caps it at 128 processes and denies the clipboard. The program must be an `.exe`; run scripts through their interpreter, e.g. `cmd.exe /d /c script.cmd`. |

Limits: on Linux, signals and abstract Unix sockets are not restricted before Landlock ABI v6; on macOS, POSIX semaphores are allowed. ([ADR-0021](adr/0021-plugin-isolation.md), [ADR-0028](adr/0028-native-isolation-on-every-platform.md))

## WebAssembly plugins

A plugin whose `command` starts with a `.wasm` file inside the repository runs inside MAAT, interpreted, on every platform. The file may be a WASI preview 1 module or a WASI preview 2 component; MAAT tells them apart by the binary header:

```toml
[plugins.markdown]
command = ["plugins/markdown.wasm"]
timeout_ms = 30000
```

| Kind | Built for | Runtime | Protocol |
|---|---|---|---|
| Module | `wasm32-wasip1` | wasmi | `VerifyRequest` on stdin, `VerifyResponse` on stdout, as any plugin |
| Component | `wasm32-wasip2` | Wasmtime's Pulley interpreter | `verify` export of the world below |

A component implements the world `maat:plugin/verifier` in [`crates/maat-wasm/wit/verifier.wit`](../crates/maat-wasm/wit/verifier.wit):

```wit
package maat:plugin@1.0.0;

world verifier {
  export verify: func(request: string) -> result<string, string>;
}
```

`request` and the `ok` string are the `VerifyRequest` and `VerifyResponse` as JSON, the same documents as on stdin and stdout; an `err` is the reason the plugin could not verify and becomes an `error` outcome. The package version follows the protocol version.

Both kinds get the same capabilities. A plugin sees the repository read-only at `/repo` (the request's `root`), and nothing else: no other files, no network, no environment variables, no write, delete or rename. Execution is bounded by fuel derived from `timeout_ms` and by 512 MiB of memory; running out of fuel is an `error`. A component may import any WASI preview 2 interface, but sockets and name lookup fail and its standard output is discarded; its standard error appears in the message when it fails. The evidence records the assumption that the plugin ran as WebAssembly. `crates/maat-wasm-example` is a plugin written in Rust and built with `cargo build --target wasm32-wasip1`; `crates/maat-wasm-component-example` builds the same plugin as a component with `wit-bindgen` and `cargo build --target wasm32-wasip2`. MAAT's tests build both and prove they cannot write, leave the repository, read the environment or reach the network ([ADR-0024](adr/0024-webassembly-plugins.md), [ADR-0027](adr/0027-webassembly-components.md)).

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

## The smt plugin

`maat plugin exec smt` runs SMT-LIB2 files with a solver and requires every `(check-sat)` to return the expected answer, recording `proven` evidence:

```toml
[plugins.smt]
command = ["maat", "plugin", "exec", "smt"]
isolation = "sandbox_if_available"

[rules."proofs.discount"]
plugin = "smt"
requirement = "mandatory"
config = { files = ["proofs"] }
```

| Key | Meaning |
|---|---|
| `files` | `.smt2` files or directories searched recursively for them, relative to the repository. |
| `solver` | Solver command; the file path is appended. Default `["z3", "-smt2", "-model"]`. |
| `expect` | `unsat` (default: the negated property has no solution, so it holds) or `sat` (a scenario must be possible). |
| `timeout_ms` | Per file; default 120 s. |

An unexpected `sat` fails with the solver's model as the counterexample. `unknown` makes the result `unknown`; a solver error, an unsupported command, no answer, or a path outside the repository make it `error`. `examples/layered-app/proofs/discount.smt2` proves that a discount of at most half the subtotal never makes a total negative; MAAT's nightly routine checks it.

## The lean and alloy plugins

`maat plugin exec lean` checks Lean 4 proofs and records `proven` evidence:

```toml
[rules."proofs.pricing"]
plugin = "lean"
requirement = "mandatory"
config = { files = ["proofs"] }
```

Use `files` (Lean files or directories, each checked with `lean`) or `project` (a Lake project, built with `lake build`). Errors fail the rule, and so does `sorry`, because Lean accepts a statement with `sorry` without a proof; MAAT detects it both in Lean's output and in the source outside comments, since Lean has changed the wording of that warning before. A top-level `axiom` fails too, since it assumes what it should prove, unless `allow_axioms = true`.

`maat plugin exec alloy` runs every command of Alloy 6 models and records `bounded_checked` evidence, because Alloy searches only up to each command's scope:

```toml
[rules."models.accounts"]
plugin = "alloy"
requirement = "recommended"
config = { files = ["models"], command = ["java", "-jar", "/opt/alloy/org.alloytools.alloy.dist.jar"] }
```

A `check` must find no counterexample and a `run` must find an instance (or none, when the model says `expect 0`). A counterexample fails the rule and is attached as the instance Alloy found. MAAT's CI installs pinned Lean (elan 4.5.0, Lean 4.36.0) and Alloy 6.2.0, verified by sha256, and requires these tests.

## The command plugin

`maat plugin exec command` runs a declared command, typically a test suite, and records `tested` evidence:

```toml
[plugins.command]
command = ["maat", "plugin", "exec", "command"]
timeout_ms = 1800000

[rules."tests.ui"]
plugin = "command"
requirement = "mandatory"
config = { run = ["pnpm", "test"], cwd = "ui", timeout_ms = 600000 }
```

| Key | Meaning |
|---|---|
| `run` | Program and arguments. Not interpreted by a shell. On Windows, `PATHEXT` resolves names such as `pnpm` to `pnpm.cmd`. |
| `cwd` | Working directory relative to the repository root; it cannot leave the repository. |
| `timeout_ms` | Defaults to 10 minutes. Keep the plugin's own `timeout_ms` larger. |
| `env` | Literal variables for the command, e.g. `env = { PROPTEST_CASES = "4096" }`. Do not put secrets here: policy files are committed. |

The command receives `MAAT_BIN`, the path of the running `maat`, so tests can call it. The `conformance` plugin runs a test command the same way and checks the transitions it records against a state machine; see [STATE_MACHINES.md](STATE_MACHINES.md).

Exit code 0 is `passed`; any other code is `failed`, with the last 40 lines of output in the diagnostic. A command that cannot start or times out is `error`. The command runs with the host's cleared environment, so tools must be reachable through `PATH`.
