# ADR-0001: Record architectural decisions as ADRs

- Status: accepted
- Date: 2026-12-09

## Context

MAAT is built largely by coding agents across many sessions. Decisions that live only in a conversation are lost, and agents re-litigate them.

## Decision

Every decision that is costly to reverse is recorded as a numbered ADR in `docs/adr/` (English, primary) with a Spanish counterpart in `docs/es/adr/`. ADRs are immutable once accepted; a change of mind is a new ADR that supersedes the old one.

## Consequences

- Agents get the rationale from the repository instead of guessing.
- Some overhead per decision, kept low by a short template.

## Revisit when

ADRs stop being read or written.
