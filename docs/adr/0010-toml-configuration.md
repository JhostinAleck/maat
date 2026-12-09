# ADR-0010: TOML for policy and configuration files

- Status: accepted
- Date: 2026-12-09

## Context

The original sketch used YAML. YAML has implicit typing pitfalls (`no` becoming `false`, unquoted dates, octal numbers), and the Rust YAML ecosystem went through deprecations. Policies are security-relevant, so ambiguity is a defect.

## Decision

Policy and configuration files are TOML (`.maat/maat.toml` and any file it `extends`), parsed with the `toml` crate into strict types (`deny_unknown_fields`, explicit `version`). Dates are quoted `YYYY-MM-DD` strings validated by MAAT. A JSON Schema (`maat schema policy`) is published for editor support.

## Consequences

- No implicit typing surprises; unknown keys are errors.
- Teams used to YAML need to learn TOML's table syntax for nested configuration.

## Revisit when

There is strong adoption demand for YAML and a well-maintained strict YAML parser for Rust.
