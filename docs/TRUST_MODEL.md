# Trust and threat model

> Spanish version: [es/TRUST_MODEL.md](es/TRUST_MODEL.md)

## Central question

When can we trust that an operation (commit, merge, release, closing an agent task) complies with policy, if whoever proposes it is an agent able to modify the repository?

## Actors and boundaries

| Actor | Trust |
|---|---|
| Coding agent | Untrusted: can edit any file in the repository, including `.maat/`, hooks, tests and CI |
| Developer | Trusted to approve, fallible |
| Local machine and git hooks | Untrusted: can be skipped (`--no-verify`) or edited |
| CI with required checks on the protected branch | Trusted, provided the agent does not control its configuration |
| Third-party plugins | Untrusted by default |
| Organization policy packages | Trusted when pinned by digest |

**Consequence:** local hooks give fast feedback; they are not a guarantee. The gate that counts runs in CI.

## Threats and mitigations

| # | Threat | Mitigation |
|---|---|---|
| T1 | The agent weakens or deletes a mandatory policy to pass the gate | Mandatory policies come from digest-pinned packages outside the agent's reach; changes that relax a policy require human approval (CODEOWNERS on `.maat/` plus semantic weakening detection). *Pending: MVP.* |
| T2 | The agent edits tests or the verifier so they pass | Evidence records the digest of inputs and policy; changes to protected tests and verifier configuration require review. *Pending.* |
| T3 | The agent skips local hooks | The mandatory gate runs in CI as a required branch check. |
| T4 | Evidence from another commit is reused | `evaluate` only considers evidence whose `subject` matches exactly. **Implemented and tested.** |
| T5 | Malformed or hand-crafted evidence | Structural (schema) and invariant (`validate`) checks; invalid evidence is discarded. **Implemented.** Later: signed evidence (in-toto/attestations) produced by CI. |
| T6 | A verifier does not run and is read as a pass | `skipped`, `unknown`, `error` and missing evidence never satisfy a mandatory requirement. **Implemented and tested.** |
| T7 | An LLM opinion is presented as proof | Explicit `Assurance`; gates reject non-deterministic evidence unless the requirement accepts it. **Implemented and tested.** |
| T8 | A flaky verifier is retried until it passes | A `failed` on a subject blocks even if a later `passed` exists for the same subject. **Implemented and tested.** |
| T9 | A malicious plugin reads secrets or the network | Explicitly trusted plugins only in the first version; later, declared permissions, a secret-free environment and isolation (WASM or OS sandbox). *Pending.* |
| T10 | MAAT's own supply chain | Pinned toolchains, `Cargo.lock` and `pnpm-lock.yaml` enforced with `--locked`/`--frozen-lockfile`, GitHub Actions pinned by SHA. Pending: `cargo-deny` and reproducible builds. |

## Accepted residual risks for now

- Whoever controls CI configuration or branch protection can bypass MAAT. That is beyond what MAAT can guarantee and is documented as an installation requirement.
- Evidence is unsigned until the evidence store runs in CI.
