# ADR-0018: History states as recorded memory in the graph

- Status: accepted
- Date: 2026-12-09
- Extends: ADR-0016, ADR-0017

## Context

History states make a machine remember where it was. Two moments with the same active states can behave differently because of what was recorded earlier, so a graph over active states alone cannot represent them.

## Decision

- A graph node is the active configuration plus the history recorded so far, named `<configuration> @ <history>=<recorded states>`.
- Recording and restoring follow XState v5: on exit, shallow history keeps the active direct children and deep history the active atomic descendants; on entry, recorded states are entered with their ancestors; without a record, the history `target`, else the parent's `initial`, else all regions when the parent is parallel. `history: true` means shallow, as in XState.
- Properties and paths match the active part of a name; the history suffix does not change what "state X is active" means.
- Conformance follows each recorded run, keyed by actor session, through the set of model nodes the app could be in. Checking steps one at a time against active names alone was tried first and missed a deliberately broken history implementation; following runs caught it.

## Consequences

- Machines with history are analyzed precisely, at the cost of more nodes.
- Diagrams show the history suffix; traces from apps never contain it.

## Revisit when

History makes common machines exceed the state-space bound.
