# ADR-0024: WebAssembly plugins run in an interpreter with capabilities only

- Status: accepted
- Date: 2026-12-10

## Context

Native plugins are confined by operating-system sandboxes, which differ by platform and do not exist on Windows. WebAssembly with WASI gives a portable sandbox in which a module can only use what the host hands it.

## Decision

- A plugin whose command starts with a `.wasm` file inside the repository runs in-process in wasmi, an interpreter with no native code generation, with WASI preview 1.
- The host preopens the repository at `/repo` through a wrapper that refuses every write, create, truncate, append, delete, rename, link and timestamp change; WASI paths cannot escape a preopened directory. No other directory, no environment variables and no sockets are provided. Standard input and output are in-memory pipes carrying the plugin protocol.
- Execution is bounded by fuel, derived from `timeout_ms`, and by a memory limit; exhausting fuel is an error.
- The evidence records that the plugin ran as WebAssembly. The policy's `isolation` setting does not apply, because the module has no ambient authority to restrict.
- wasmi is chosen over wasmtime for a smaller dependency tree and build cost; its WASI support (wasi-common, cap-std) is Apache-2.0 with the LLVM exception, added to the allowed licenses.

## Consequences

- Plugins written in Rust, C, Go or other languages that target `wasm32-wasip1` get the same confinement on macOS, Linux and Windows.
- Interpretation is slower than native code; heavy analyzers may prefer native plugins with an OS sandbox.
- Preview 1 has no component model; the protocol stays JSON over stdin and stdout.

## Revisit when

WASI preview 2 components are widely supported by verification tools, or interpreter speed becomes the bottleneck.

Revisited in [ADR-0027](0027-webassembly-components.md): components run in Wasmtime's Pulley interpreter; modules stay in wasmi.
