# ADR-0013: Trusted gates run verifications themselves

- Status: accepted
- Date: 2026-12-09
- Extends: ADR-0004

## Context

The local evidence store (`.maat/evidence/`) is writable by anyone with access to the working tree, including agents. Evidence ids are content hashes, which detect corruption and naive edits, but anyone can recompute a hash for forged content.

## Decision

- The store rejects files whose content does not match their id.
- `maat gate evaluate --fresh` runs the verifications the gate requires in the same process and evaluates only that evidence, ignoring the store. CI uses `--fresh`; the store is a cache for fast local feedback.

## Consequences

- CI decisions do not depend on files an agent could have written.
- CI pays the verification cost on every run until signed, CI-produced evidence exists.

## Revisit when

Evidence is signed by a trusted CI identity (attestations).
