# ADR-0027: WebAssembly components run in Wasmtime's Pulley interpreter

- Status: accepted
- Date: 2026-12-14

## Context

[ADR-0024](0024-webassembly-plugins.md) runs WASI preview 1 modules in wasmi and asked to revisit once preview 2 components were widely supported. They now are: Rust ships `wasm32-wasip2` as a tier 2 target that links components directly, and other toolchains target it. A component also declares in WIT exactly what it exports and imports, which gives plugins a typed entry point instead of a process convention.

wasmi 2.0 does not implement the component model. Third-party layers over it (`wasm_component_layer`, `waclay`) provide the canonical ABI but no WASI preview 2, have one or two maintainers and few users. Wasmtime implements both and is the reference implementation of WASI.

## Decision

- A plugin `.wasm` whose header is a component (`\0asm` with layer 1) runs in Wasmtime 51 with WASI preview 2 (`wasmtime-wasi`); a preview 1 module keeps running in wasmi, unchanged.
- Wasmtime is configured for its Pulley interpreter: Cranelift compiles the component to Pulley bytecode, never to native code, so, as with wasmi, MAAT maps no executable memory for plugins and behaves the same on every platform.
- Components implement the world `maat:plugin/verifier@1.0.0` in `crates/maat-wasm/wit/verifier.wit`: `verify(request: string) -> result<string, string>`. The strings are the protocol's `VerifyRequest` and `VerifyResponse` as JSON, so the protocol keeps one definition (its schemas and version) for every transport; an `err` is recorded as an `error` outcome with its reason. The package version follows the protocol version.
- Capabilities are the same as for modules: the repository preopened at `/repo` with Wasmtime's read-only directory and file permissions, TCP, UDP and name lookup disabled, no environment variables, stdin closed, stdout discarded and stderr captured (64 KiB) for error messages. Clocks and random numbers are provided, as in preview 1. The component may import any WASI preview 2 interface; what it cannot do is enforced by the host, not by refusing imports, because Rust's standard library imports sockets whether or not a plugin uses them.
- Limits are the same: fuel derived from `timeout_ms`, 512 MiB of memory, and a 16 MiB response; running out of fuel is an `error`. The evidence records the same WebAssembly assumption.
- Wasmtime and `wasmtime-wasi` are Apache-2.0 with the LLVM exception, already allowed. Their build scripts compile C for the target, so `cargo xtask ci` lints other targets with `--cfg maat_cross_check`, which leaves Wasmtime out; each CI runner lints and tests its own platform in full.
- `crates/maat-wasm-component-example` builds the example plugin as a component with `wit-bindgen` and `cargo build --target wasm32-wasip2`, added to the pinned toolchain's targets; no other tool is needed.

## Consequences

- Plugin authors can target `wasm32-wasip2` and get a typed entry point; modules written for ADR-0024 keep working.
- MAAT carries two WebAssembly runtimes. The release binary grows by about 11 MB (8.8 MB to 20 MB on macOS arm64), mostly Cranelift, and a clean build takes longer.
- Each run compiles the component to Pulley bytecode before running it; for the example (300 KB) a check takes about 0.25 s in a release build, against 0.05 s for the same plugin as a module.
- Wasmtime releases monthly and publishes security advisories; `cargo deny` reports them in every CI.

## Revisit when

wasmi implements the component model, so one runtime suffices; or preview 1 modules are rare enough to run them through `wasmtime-wasi`'s preview 1 adapter and drop wasmi; or WASI 0.3 makes asynchronous plugins worth supporting.
