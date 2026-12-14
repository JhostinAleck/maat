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
| T1 | The agent weakens or deletes a mandatory policy to pass the gate | Locked rules cannot be changed by later layers; plugin definitions are immutable; CI compares policies with the base branch and any weakening returns `require_approval` until a trusted reviewer applies the `maat:policy-approved` label. **Implemented and tested** ([ADR-0011](adr/0011-policy-weakening-requires-approval.md)). Shared policy packages outside the repository are pinned by commit and sha256, verified on every load, and cannot be edited from the repository ([ADR-0022](adr/0022-pinned-policy-packages.md)). |
| T2 | The agent edits tests or the verifier so they pass | `[[protected]]` paths in policy: with `--base`, removing tests or assertions, adding skip or focus markers, or changing fixtures and verifier configuration returns `require_approval` until a reviewer applies `maat:verification-approved`; a policy approval does not cover it. Protections from the base still apply, and removing one is a policy weakening. Changing the literal values an assertion compares, including on its own line inside a multi-line assertion, or changing a recorded snapshot also requires that approval. **Implemented and tested** ([ADR-0020](adr/0020-protected-verification.md), [ADR-0026](adr/0026-expected-value-changes.md)). Not detected: expected values held in variables defined outside the assertion, or a matcher swapped for a weaker one without literals. |
| T3 | The agent skips local hooks | Prevention: the gate runs in CI and must be a required status check of the protected branch, an installation requirement (GitHub needs a paid plan or a public repository for it). Detection: the `audit.main-gated` rule in the nightly routine checks that the settled head of `main` passed the `ci` workflow; a head that never ran or never passed it becomes a finding and a Gesso mission. **Implemented and tested** (detection); prevention depends on the repository host. |
| T4 | Evidence from another commit is reused | `evaluate` only considers evidence whose `subject` matches exactly. **Implemented and tested.** |
| T5 | Malformed or hand-crafted evidence | Structural and invariant checks discard invalid evidence; the store rejects files whose content does not match their id; CI gates use `--fresh` and ignore the store. **Implemented and tested** ([ADR-0013](adr/0013-fresh-gates-in-ci.md)). Later: signed evidence produced by CI. |
| T6 | A verifier does not run and is read as a pass | `skipped`, `unknown`, `error` and missing evidence never satisfy a mandatory requirement. **Implemented and tested.** |
| T7 | An LLM opinion is presented as proof | Explicit `Assurance`; gates reject non-deterministic evidence unless the requirement accepts it. **Implemented and tested.** |
| T8 | A flaky verifier is retried until it passes | A `failed` on a subject blocks even if a later `passed` exists for the same subject. **Implemented and tested.** |
| T9 | A malicious plugin reads secrets or the network | Plugins are explicitly trusted; the host clears the environment to an allowlist, enforces timeouts and caps output; `maat` commands run the current binary, not one found on `PATH`. Each plugin declares `isolation`: by default it runs in a sandbox (`sandbox-exec` on macOS, Landlock and seccomp on Linux, an AppContainer inside a job object on Windows) that hides the home directory and other processes, allows writes only to a private temporary directory and blocks the network, UDP included; on macOS it also denies Mach services outside a short list, shared memory, System V IPC, Apple events and signals to other processes, and on Windows the clipboard and more than 128 processes; where no sandbox exists the result is `error` unless the policy accepts running without one, which the evidence records. **Implemented and tested** ([ADR-0021](adr/0021-plugin-isolation.md)). WebAssembly plugins run in an in-process interpreter with read-only access to the repository and nothing else, on every platform including Windows, whether they are WASI preview 1 modules or preview 2 components, which also have sockets and name lookup disabled ([ADR-0024](adr/0024-webassembly-plugins.md), [ADR-0027](adr/0027-webassembly-components.md)). Windows, macOS IPC and Linux UDP are covered since [ADR-0028](adr/0028-native-isolation-on-every-platform.md). Not covered for native plugins: signals and abstract Unix sockets on Linux kernels before Landlock ABI v6 and POSIX semaphores on macOS; UDP datagrams to loopback on Windows. |
| T11 | A website reads repository data through `maat ui` | The server binds only to 127.0.0.1, rejects requests whose `Host` is not `127.0.0.1` or `localhost` (DNS rebinding), accepts only `GET` unless started with `--edit`, sends no CORS headers and sets a restrictive Content Security Policy. With `--edit`, policy changes are `POST`s that must carry `application/json` and a random per-session token served only inside the page (`X-Maat-Token`), so another site can neither send them nor read the token; changes are validated by full resolution and weakening still requires approval in CI. **Implemented and tested.** |
| T12 | An agent uses its tool access to approve its own changes | The MCP server has no tool that edits policies, adds exceptions or approves policy changes; `maat_gate` rejects `policy_changes_approved` and `verification_changes_approved`. **Implemented and tested** ([ADR-0014](adr/0014-dual-era-mcp-server.md)). |
| T13 | An agent closes or dismisses a finding it did not fix | Findings close only when a later routine run no longer reproduces them; dispatch, escalation and MCP have no closing operation; exhausted budgets escalate to a person. **Implemented and tested** ([ADR-0019](adr/0019-outer-loop.md)). |
| T10 | MAAT's own supply chain | Pinned toolchains, `Cargo.lock` and `pnpm-lock.yaml` enforced with `--locked`/`--frozen-lockfile`, GitHub Actions pinned by SHA. `cargo deny check` runs in every CI: known vulnerabilities (RustSec), allowed licenses (MIT, Apache-2.0 with or without the LLVM exception, Unicode-3.0, Zlib), crates.io as the only source. **Implemented.** `cargo xtask repro` builds the current commit twice from different paths and target directories, with source, target and Cargo paths remapped, and fails unless the binaries are identical; it runs in the weekly routine and in the `reproducible` workflow, which publishes the binary with its `SHA256SUMS` ([ADR-0023](adr/0023-reproducible-builds.md)). **Implemented.** |
| T14 | Evidence produced on another machine is trusted without proof | `maat check` signs evidence with an Ed25519 key when one is configured (`maat key generate`, `MAAT_SIGNING_KEY` or `MAAT_SIGNING_KEY_FILE`); with `[signing] required = true`, a gate that reads stored evidence accepts only evidence whose content matches its id and whose signature verifies against a key the policy trusts. Later layers cannot turn the requirement off, and trusting a new key while signatures are required is a weakening. Gates with `--fresh` keep recomputing ([ADR-0025](adr/0025-signed-evidence.md)). **Implemented and tested.** |

## Accepted residual risks for now

- Whoever controls CI configuration or branch protection can bypass MAAT. That is beyond what MAAT can guarantee and is documented as an installation requirement.
