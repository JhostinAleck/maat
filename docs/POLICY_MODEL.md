# Policy model

> Spanish version: [es/POLICY_MODEL.md](es/POLICY_MODEL.md)

**Status: implemented in `maat-policy`.** Format: TOML ([ADR-0010](adr/0010-toml-configuration.md)). Schema: `maat schema policy`.

## Files and layers

`.maat/maat.toml` is the entry point. It may `extends` other policy files, with paths relative to the file that declares them. Files load depth-first, parents before children, each file once; cycles and paths outside the repository are errors. The repository file is the last layer.

```toml
version = 1
id = "organization.base"

[plugins.architecture]
command = ["maat", "plugin", "exec", "architecture"]
timeout_ms = 30000

[rules."architecture.layers"]
plugin = "architecture"
requirement = "mandatory"
locked = true

[rules."architecture.layers".config.layers]
domain = "src/domain/**"
application = "src/application/**"
infrastructure = "src/infrastructure/**"

[rules."architecture.layers".config.allow]
application = ["domain"]
infrastructure = ["domain", "application"]

[gates.merge]
require = ["architecture.layers"]

[hooks]
"commit.before" = ["architecture.layers"]
```

```toml
version = 1
extends = ["policies/organization.toml"]

[[exceptions]]
rule = "architecture.naming"
paths = ["src/legacy/**"]
reason = "Migration in progress, see ADR-0042"
expires = "2027-03-01"
```

## Resolution

1. A rule is defined the first time it appears; it must end up with a `plugin` and a `requirement`.
2. Later layers may override `plugin`, `requirement`, `config` (replaced as a whole) and `locked` of an unlocked rule.
3. **Locked rules:** once a layer sets `locked = true`, any later attempt to change the rule or add an exception to it is an error. Restating identical values is allowed.
4. **Plugins are immutable:** a later layer cannot redefine a plugin with a different command.
5. Exceptions require a non-empty `reason` and an `expires` date. Their paths are excluded from the rule. Expired exceptions stop applying and are reported.
6. Gates and hooks are the union of all layers; a layer cannot remove a requirement added by an earlier one.
7. Every rule keeps where it was defined and last changed, and a digest of its effective definition that evidence records.
8. Dangling references (unknown plugin, rule, gate or hook entry) are errors.

## Weakening detection

Given the effective policy at a base revision and at the current code, MAAT lists every weakening. Any weakening makes the gate return `require_approval` ([ADR-0011](adr/0011-policy-weakening-requires-approval.md)).

## Protected verification

A policy can protect the files that make verification meaningful:

```toml
[[protected]]
paths = ["tests/**"]
changes = "weakening"
reason = "tests are the evidence that the code works"

[[protected]]
paths = ["machines/**", "tests/fixtures/**", "vitest.config.ts"]
changes = "any"
reason = "the specification, ground truth and runner configuration"
```

With `--base`, the gate reports protected changes since the merge base: removed tests or assertions, added skip or focus markers (`weakening`), or any modification, deletion or move (`any`). Each one requires approval, recorded with `--verification-changes-approved`. Adding files never needs approval. The protections at the base and at the head both apply, and removing or relaxing one is a weakening ([ADR-0020](adr/0020-protected-verification.md)).

## Not implemented yet

- Path-level overrides of a rule's level (exceptions cover the common case).
- Shared packages pinned by digest outside the repository.
- Rego (embedded OPA) for complex rules.
