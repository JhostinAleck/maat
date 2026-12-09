# ADR-0019: An outer loop that can route work but cannot declare success

- Status: accepted
- Date: 2026-12-09

## Context

Some verifications are too slow for every merge, and some failures should be fixed without a person starting the work. The vision requires that the outer loop be built only on gates that reliably block bad changes, and that it never bypass them.

## Decision

- Routines are declared in policy as sets of rules plus a budget (`max_attempts`, `cooldown_minutes`) and optional `dispatch` and `escalate` commands. Routine definitions are immutable across layers, like plugins.
- Results feed a findings ledger keyed by a stable fingerprint. The only transition to `fixed` is a later routine run that evaluates the rule and no longer reproduces the failure.
- Dispatch sends a remediation task on stdin; it targets violations only. Inconclusive results and exhausted budgets escalate to a person.
- Agents can read open findings over MCP but have no operation that closes, dismisses or approves anything.
- The ledger lives outside version control; CI persists it in its cache. The GitHub workflow is manual until a schedule is deliberately added.

## Consequences

- An agent that claims a fix without one sees the finding stay open, its attempts consumed and a person notified.
- Fingerprints depend on error messages; a verifier that changes its wording creates a new finding and fixes the old one.
- Dispatch commands receive the full environment; choosing them is a policy decision with security impact.

## Revisit when

Several machines share one ledger, or findings need assignment and ownership beyond escalation.
