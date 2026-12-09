# ADR-0003: Modular monolith with enforced crate boundaries

- Status: accepted
- Date: 2026-12-09

## Context

The product spans several bounded contexts (policy, plugins, evidence, trust, orchestration). Microservices are premature; an unstructured crate invites the domain to depend on I/O.

## Decision

One Cargo workspace, one crate per bounded context, created only when it has real content. Allowed dependencies (internal and external) are declared in `xtask/src/arch.rs` and checked by `cargo xtask arch` against `cargo metadata`. Undeclared crates or dependencies fail CI. `maat-domain` and `maat-trust` stay pure.

## Consequences

- Boundaries are executable, not aspirational.
- Adding a dependency is an explicit, reviewable change.
- Once MAAT can express this rule itself, the check moves into MAAT's own policies (dogfooding).

## Revisit when

MAAT's own architecture plugin can replace the xtask check.
