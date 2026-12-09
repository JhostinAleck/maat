# ADR-0004: Fail-closed gate semantics

- Status: accepted
- Date: 2026-12-09

## Context

A gate turns evidence into allow or block. Ambiguous cases (no evidence, verifier crash, AI opinion, stale evidence, conflicting reruns) decide whether MAAT can be trusted.

## Decision

- Only `passed` and `not_applicable` satisfy a requirement.
- Only evidence about the exact current subject counts.
- Evidence that fails structural or invariant validation is discarded and reported.
- Non-deterministic assurance (`runtime_observed`, `agent_assessed`, `human_attested`) does not satisfy a requirement unless it explicitly opts in.
- `failed` is sticky per subject: any valid failure blocks, even with a later pass. Inconclusive outcomes are not sticky.
- When a rule appears twice in a gate, the stricter combination applies.
- Three verdicts: `allow`, `block`, `require_verification`. `require_approval` arrives with policy weakening detection.

These rules are verified as properties in `crates/maat-trust/tests/properties.rs`.

## Consequences

- Retrying a flaky check until green does not work; the fix is a new commit.
- A verifier outage blocks merges instead of silently passing them.

## Revisit when

Real usage shows sticky failures causing more harm than retry abuse.
