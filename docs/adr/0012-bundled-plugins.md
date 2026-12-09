# ADR-0012: First-party plugins ship inside the maat binary

- Status: accepted
- Date: 2026-12-09
- Extends: ADR-0006

## Context

A separate executable per first-party plugin complicates installation and lets a binary planted earlier on `PATH` impersonate a verifier.

## Decision

First-party plugins are compiled into `maat` and exposed through the hidden command `maat plugin exec <name>`. They still run as a subprocess speaking the same protocol, so the host is exercised exactly as for third-party plugins. When a plugin command starts with `maat`, the host runs the currently executing binary instead of searching `PATH`.

The host also clears the environment except for an allowlist (`PATH`, `HOME`, `USERPROFILE`, `SYSTEMROOT`, `TEMP`, `TMP`, `LANG`, `PATHEXT`), enforces a timeout, and caps stdout at 16 MiB.

## Consequences

- One binary to install; plugin and engine versions always match.
- File system and network isolation are still missing (threat T9).

## Revisit when

WASM or OS-level sandboxing is introduced.
