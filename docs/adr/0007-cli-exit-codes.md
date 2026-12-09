# ADR-0007: CLI exit codes

- Status: accepted
- Date: 2026-12-09

## Context

CI systems, hooks and agents branch on exit codes. clap already uses `2` for usage errors.

## Decision

| Code | Meaning |
|---|---|
| 0 | Success / gate allows |
| 1 | MAAT itself failed (I/O, invalid input) |
| 2 | Usage error (clap) |
| 10 | Gate blocks |
| 11 | Gate requires verification |

## Consequences

Callers can tell "your code is wrong" (10) from "evidence is missing" (11) and from "MAAT broke" (1). Codes are covered by end-to-end tests.

## Revisit when

A new verdict is added.
