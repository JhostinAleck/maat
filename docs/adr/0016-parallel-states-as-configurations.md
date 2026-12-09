# ADR-0016: Parallel states as configurations

- Status: accepted
- Date: 2026-12-09
- Extends: ADR-0015

## Context

ADR-0015 left parallel states unsupported. Real flows (a form and an upload, a player and a download) need them, and their bugs are often combinations of states that should never be active together.

## Decision

- A node of the graph is a configuration: the set of active atomic states, named by joining their paths sorted, with ` | `.
- Transitions follow XState v5's algorithm: per active atomic state, the innermost enabled transition (guards treated as possibly true); the transition domain, exit set and entry set as in `getTransitionDomain`, `computeExitSet` and `computeEntrySet`, including re-entering the other regions of a parallel domain; `onDone` when `isInFinalState` holds.
- XState breaks conflicts between transitions from unrelated regions by document order. MAAT reads JSON without preserving key order, so it treats both outcomes as reachable: another over-approximation, consistent with guards.
- Property patterns accept `&` to require several states at once.
- Exploration stops at 10,000 configurations or 512 simultaneous choices; beyond that the result is `unknown`.

## Consequences

- Invariants across regions can be stated and checked, with counterexamples.
- State spaces grow multiplicatively with regions; large products become `unknown` rather than silently partial.
- History states remain unsupported.

## Revisit when

Document-order precision matters in practice, or machines routinely exceed the bounds.
