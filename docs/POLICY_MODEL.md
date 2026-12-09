# Policy model

> Spanish version: [es/POLICY_MODEL.md](es/POLICY_MODEL.md)

**Status: proposal, not implemented.** It will become `maat-policy` and a versioned configuration schema.

## Initial scope

Three levels, not nine: **organization → repository → path**. Business units, domains, languages and frameworks are expressed as policy packages composed with `extends`, not as fixed engine levels.

```yaml
version: 1
extends:
  - org/base@sha256:…
  - architectures/layered@sha256:…
rules:
  architecture.layers:
    requirement: mandatory
    with:
      layers: [domain, application, infrastructure]
paths:
  "legacy/**":
    architecture.layers:
      requirement: recommended
      exception:
        reason: "Migration in progress, see ADR-0042"
        expires: 2027-03-01
```

## Resolution

1. `extends` packages load in order, then the repository file; packages are pinned by digest.
2. For each rule, the effective configuration is computed per path. The most specific path wins; on equal specificity, declaration order.
3. **Monotonic mandatory rules:** if a higher level marks a rule as `locked`, no lower level can lower it from `mandatory` or disable it. Doing so is not a conflict to resolve: it is a configuration error.
4. Exceptions require `reason` and `expires`. An expired exception stops applying on its own.
5. Every effective value keeps its origin (file, line and package), so `maat policy explain` can say why it applies.

## Weakening detection

Given the effective policy set at the PR base and at its head, MAAT computes whether any rule lost level, lost scope, was disabled or gained an exception. If so, the gate returns `require_approval`. This mitigates threat T1.

## Open questions

- Rego (embedded OPA) for complex rules, or only declarative configuration plus plugins?
- Shared package format: git repository with tag and digest, or OCI?
