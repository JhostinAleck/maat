# ADR-0011: Policy weakening requires human approval

- Status: accepted
- Date: 2026-12-09
- Extends: ADR-0004, ADR-0007

## Context

Policies live in the repository an agent edits. An agent could pass a gate by relaxing the policy that governs it (threat T1).

## Decision

- A rule marked `locked = true` cannot be changed, and cannot receive exceptions, by any later layer. Trying is a configuration error, not a conflict to resolve.
- Plugin definitions are immutable once defined, so a later layer cannot point a plugin to a fake command.
- `maat gate evaluate --base <rev>` resolves the policy at the base revision and lists every weakening: removed or lowered rules, unlocked rules, changed rule configuration or plugin, new exceptions, removed gate or hook requirements, changed or removed plugins. Configuration changes count as weakening because MAAT cannot know whether they relax the rule.
- Any weakening turns the verdict into `require_approval` (exit code 12) unless `--policy-changes-approved` is passed. Only a trusted signal may set it; in GitHub Actions, the `maat:policy-approved` label on the pull request.
- Precedence: `block` > `require_approval` > `require_verification` > `allow`.

## Consequences

- An agent cannot merge a weaker policy on its own.
- The approval signal is only as trustworthy as whoever can apply the label; branch protection and repository permissions remain prerequisites.

## Revisit when

Policies move to digest-pinned packages outside the repository.
