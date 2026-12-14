# ADR-0020: Weakening the verification needs the same approval as weakening the policy

- Status: accepted
- Date: 2026-12-10

## Context

Locked rules and weakening detection stop an agent from lowering the policy, but the policy only says which verifications run. An agent that cannot change the rule can still delete an assertion, mark a test as skipped, regenerate a golden file or relax a test runner's configuration, and the gate would then allow a change that is not correct.

## Decision

- Policy declares `[[protected]]` paths with a reason and a mode. With `changes = "weakening"`, a change needs approval when it removes more test declarations or assertions than it adds, or adds a skip or focus marker. With `changes = "any"`, any modification, deletion or move of an existing file needs approval. Adding files never does.
- With `--base`, the gate compares the code with the merge base of the base revision and reports each protected change. Each one adds a reason to `require_approval`.
- The protections that apply are the union of those at the base and at the head, so removing a protection and weakening a test in the same change does not escape. Removing or relaxing a protection is itself a policy weakening.
- A separate flag, `--verification-changes-approved`, set by CI from the `maat:verification-approved` label, records the approval. A policy approval does not cover tests, and the MCP server exposes neither flag.
- Detection is line-based and language-agnostic: test declarations, assertions and skip markers are recognized by common forms in Rust, TypeScript, Python, Go and Java. Counts are summed over every file of a protection, so moving tests between protected files is not a weakening. Markers inside string literals are ignored.

## Consequences

- Changing an expected value without removing the assertion was not detected in `weakening` mode until [ADR-0026](0026-expected-value-changes.md). Files where any edit matters, such as fixtures, golden data and verifier configuration, use `changes = "any"`.
- Legitimate refactors that delete tests need a reviewer, which is the intent.
- Local hooks do not compare against a base; the protection applies where the gate counts, in CI.

## Revisit when

Line counts produce frequent false positives, or a verifier can report which tests ran so that MAAT can compare test inventories instead of diff lines.
