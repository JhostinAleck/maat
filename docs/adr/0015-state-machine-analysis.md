# ADR-0015: Analyze XState JSON in Rust as an over-approximation

- Status: accepted
- Date: 2026-12-09

## Context

Product flows (checkout, payments, onboarding) are often designed as statecharts. MAAT should check business properties of those flows and generate tests from them, without depending on a JavaScript runtime in the core (ADR-0002).

## Decision

- The input format is the XState v5 JSON machine configuration, read directly; MAAT does not execute XState.
- Target resolution follows XState v5's `resolveTarget` rules (`#id`, `.child`, sibling paths from the parent).
- The machine is flattened into a graph of atomic states. Guards are treated as possibly true; context, actions and timing are not modeled. These assumptions are written into each piece of evidence.
- Properties (`forbidden`, `must_reach`, `must_pass_through`) are checked by exhaustive search over that graph, and failures carry a shortest counterexample with its guards.
- Constructs not analyzed yet (parallel and history states, multiple targets) make the result `unknown`.
- The assurance level is `static_analysis`.

## Consequences

- Safety-style passes (`forbidden`, `must_pass_through`) are sound; counterexamples may be spurious when they depend on guards, which is why the guards are shown.
- Statecharts with parallel regions cannot be verified until product-state exploration is implemented.
- Test paths give transition coverage that an adapter (Playwright, API tests) can replay.

## Revisit when

Parallel states are needed, or guard semantics must be modeled (then consider exporting to TLA+ for bounded model checking).
