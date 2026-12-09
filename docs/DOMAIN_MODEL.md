# Domain model

> Spanish version: [es/DOMAIN_MODEL.md](es/DOMAIN_MODEL.md)

Implemented in `crates/maat-domain` and `crates/maat-trust`. The JSON Schemas in `schemas/` are the exact reference.

## Identifiers

`RuleId`, `PolicyId`, `PluginId`, `FeatureId`, `GateId`: lowercase, dot-separated names (`architecture.layers`), at most 128 characters. They are validated on construction and deserialization, so inside the domain they are always valid.

`Digest`: `<algorithm>:<lowercase hex>`, e.g. `sha256:9f86…`.

## Outcome

| Value | Meaning | Satisfies a mandatory requirement? |
|---|---|---|
| `passed` | The rule was evaluated and holds | yes |
| `not_applicable` | The verifier determined the rule does not apply | yes |
| `failed` | The rule was evaluated and does not hold | no |
| `skipped` | Deliberately not evaluated | no |
| `unknown` | Ran but reached no conclusion | no |
| `error` | The verifier itself failed | no |

## Subject

Exactly what was evaluated: `git_commit` (full hash) or `working_tree` (digest of uncommitted inputs). Evidence about another subject says nothing about this one.

## Evidence

The record of evaluating one rule against one subject: rule, policy (id and digest), verifier (plugin, version and engine), subject, input digest, outcome, assurance, scope (paths, features, bounds, assumptions), duration, diagnostics, artifacts and reproduction instructions. Its `id` is a hash of its content; the store rejects files whose content does not match.

Invariants the schema cannot express, enforced by `Evidence::validate`:

- `failed` requires at least one `error` diagnostic and a way to reproduce it.
- `unknown` and `error` require at least one diagnostic explaining why.
- `passed` cannot carry `error` diagnostics.
- `passed` and `not_applicable` must declare their `assurance`. When a verifier could not run there is no assurance to report, so the field is optional.
- `schema_version` must be the supported one.

## Gate

A `GateSpec` lists requirements: rule, level (`mandatory` or `recommended`) and whether non-deterministic evidence is accepted (default: no).

`maat_trust::evaluate(gate, subject, evidence) -> Decision`. For each rule, considering only **valid** evidence about **this** subject:

1. If any is `failed`, the rule is `violated`.
2. Otherwise, if any satisfies it with acceptable assurance, it is `satisfied`.
3. Otherwise, if any satisfies it but is non-deterministic and not accepted, it is `untrusted`.
4. Otherwise, if there is any evidence, it is `inconclusive`.
5. If there is none, it is `missing`.

Verdict, in order of precedence: `block` if any mandatory rule is `violated`; `require_approval` if there are pending approval reasons (policy weakening, see [POLICY_MODEL.md](POLICY_MODEL.md)); `allow` if every mandatory rule is `satisfied`; `require_verification` otherwise. Recommended rules are reported but never change the verdict. Invalid evidence is discarded and listed in `rejected_evidence`.

Properties checked with proptest in `crates/maat-trust/tests/properties.rs`:

- `allow` implies valid, acceptable evidence and no failure for every mandatory rule.
- A valid failure on a mandatory rule always blocks.
- Evidence order does not change the decision.
- Evidence about other subjects is ignored.
- Recommended rules never change the verdict.
- Invalid evidence is never cited as the basis of a decision.
- Pending approvals never allow, and never hide a block.

## Not modeled yet

`Feature` and `StateMachine`. Policies, rules, exceptions, plugins and hooks are described in [POLICY_MODEL.md](POLICY_MODEL.md) and [PLUGIN_PROTOCOL.md](PLUGIN_PROTOCOL.md).
