# Vision

> Spanish version: [es/VISION.md](es/VISION.md)

MAAT is a governance and verification engine for repositories where autonomous coding agents and people write code together. Its principle is **autonomy through verifiable correctness**: the more that can be shown deterministically, the less manual review is needed.

GESSO manages intent (missions, criteria, ownership). MAAT manages constraints, verification and guarantees. They are independent: MAAT does not depend on GESSO.

## What makes MAAT different

Most building blocks already exist, and MAAT integrates them instead of reimplementing them: Semgrep, dependency-cruiser, ArchUnit, OPA, TLC, Lean, Playwright, SARIF, in-toto. What is new:

1. **An agent-facing contract.** An agent can ask which rules apply, what is missing to finish a task, what failed and how to reproduce it, and get stable, structured answers.
2. **Evidence with honest semantics.** Every result states the exact subject it evaluated, the tool, the assumptions and the kind of guarantee (proven, bounded-checked, tested, observed, agent-assessed). A verification that could not run never counts as passed.
3. **Gates the agent cannot weaken.** The final decision runs in a trusted environment, under policies the agent does not control.

## Principles

- Deterministic first. An LLM is not deterministic evidence.
- Fail closed on every mandatory requirement.
- A documented rule is not an enforced rule: whatever can become a check, becomes a check.
- Upper layers of the trust pyramid never replace the lower ones.
- Local-first, with no distributed infrastructure until it is needed.
- MAAT governs itself.

## Inner loop before outer loop

Automating a process that produces slop only amplifies it and spends more tokens on corrections. MAAT first hardens the **inner loop** (lint rules, architecture constraints, tests, trustworthy evidence) for one agent and one change. Only once that loop reliably rejects bad changes does the **outer loop** make sense: routines that orchestrate many agents, continuous fuzzing, and fix PRs opened without constant human intervention. Every outer-loop feature must consume inner-loop gates, never bypass them.

## Trust pyramid

| Level | `Assurance` | Deterministic |
|---|---|---|
| Formal proof | `proven` | yes |
| Bounded model checking | `bounded_checked` | yes |
| Types and static analysis | `static_analysis` | yes |
| Tests, including property-based | `tested` | yes |
| Runtime verification | `runtime_observed` | no |
| Agent assessment | `agent_assessed` | no |
| Human judgment | `human_attested` | no |

## Measuring success

- Share of agent PRs merged without human corrections.
- Architectural regressions reaching `main` (target: zero on mandatory rules).
- Time from a blocking gate to the agent fixing it unaided.
- Adoption cost: minutes from `maat init` to the first useful gate.

## Out of scope for now

SaaS, multi-user dashboard, plugin marketplace and distributed orchestration.
