# ADR-0021: Plugins run confined unless policy says otherwise

- Status: accepted; amended by [ADR-0028](0028-native-isolation-on-every-platform.md)
- Date: 2026-12-10

## Context

Plugins are subprocesses with the user's permissions. A cleared environment keeps secrets out of their variables, but a malicious or compromised plugin could still read credentials in the home directory, read other processes, modify the repository it verifies or send data over the network. WASM would give fine-grained isolation, but few verification tools compile to it.

## Decision

- Each plugin declares `isolation`: `sandbox` (default), `sandbox_if_available` or `none`, plus `read`, `write` and `network`. Plugin definitions are immutable across layers, so loosening isolation is a policy weakening that needs approval.
- The sandbox allows reading the repository, the `maat` binary, system directories and declared paths; writing only to a fresh private temporary directory and declared paths; and no network. The home directory and other processes are hidden.
- macOS uses `sandbox-exec` with a generated profile. Linux uses Landlock through `maat sandbox exec`, which confines itself and then runs the plugin, so MAAT needs no `unsafe` code. Programs are launched by their real path, because the sandbox checks paths before resolving links.
- Where a sandbox is not available (Windows, an older kernel or a missing launcher), `sandbox` fails closed with `error` and `sandbox_if_available` runs the plugin and records the assumption in the evidence. `none` also records it.
- MAAT's analyzers (`architecture`, `features`, `machines`) use `sandbox_if_available`; `command` and `conformance` run whole toolchains and browsers and use `none`.

## Consequences

- A plugin that needs a cache or configuration outside the repository must declare it, which makes its reach reviewable.
- Test suites run through `command` are not confined; the trust model keeps that explicit.
- `sandbox-exec` is deprecated by Apple but present on every supported macOS version; the profile starts from `allow default`, so inter-process communication is not restricted. Landlock does not restrict UDP.

## Revisit when

Windows gets a usable confinement mechanism for subprocesses, Apple removes `sandbox-exec`, or verification tools commonly ship as WASM components.
