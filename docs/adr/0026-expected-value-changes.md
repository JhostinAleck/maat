# ADR-0026: Changing what an assertion expects needs verification approval

- Status: accepted
- Date: 2026-12-14

## Context

[ADR-0020](0020-protected-verification.md) counts test declarations, assertions and skip markers in `weakening` mode. An agent that keeps every assertion but edits the value it compares, `assert_eq!(total, 3)` to `assert_eq!(total, 4)` or a recorded snapshot, passes the count unchanged. That was the one gap T2 declared.

## Decision

- In `weakening` mode, the gate also reports `expected_changed` when a changed line belongs to an assertion and the literal values of that assertion change: strings, numbers and the keywords `true`, `false`, `null`, `None`, `True`, `False`, `nil`, `undefined`, `NaN` and `Infinity`. The report lists the values that disappeared and the ones that took their place.
- A line belongs to an assertion when it is an assertion line itself, or when an assertion line above it still has an open bracket that encloses it, so an expected value on its own line inside a multi-line `assert_eq!(…)`, `expect(…).toEqual({…})` or inline snapshot is covered. Lines in a still open call that is not an assertion, such as test setup, are inputs and are not reported.
- The gate reads the diff with git's function context, so the enclosing assertion is visible even when only one line changed. Values are compared per contiguous block of changed lines, and lines moved verbatim anywhere within a protection cancel out first, so moving an assertion is not a change.
- Renaming, reformatting or splitting an assertion over several lines keeps its literals and needs no approval. Deleting a whole assertion is already `assertions_removed` and is not reported twice. Removing a value from an expected list is a change.
- Snapshot files (`*.snap`, `*.ambr` and files under `__snapshots__/`) inside a `weakening` protection report `snapshot_changed` when a line is removed or the file is deleted. Adding a snapshot, or a new entry to an existing snapshot file, needs no approval.
- Both kinds join `require_approval` like the other protected changes and are approved with `maat:verification-approved`.

## Consequences

- Values are judged syntactically: an expected value held in a variable or constant defined outside the assertion is not seen, nor is a matcher replaced by a weaker one without literals (`toBe(3)` to `toBeDefined()`). Files where any edit matters keep using `changes = "any"`.
- Editing an assertion's message, or the input on the actual side of an assertion, also requires approval. Both change what the test proves, so a reviewer looks at them.
- An unusual quote style can make the line scanner misread a literal and miss or invent a change; it handles escaped quotes, Rust lifetimes and line comments.
- A change that also adds an identical assertion with the old value elsewhere in the protection cancels out as a move; the reviewer still sees the diff.

## Revisit when

A verifier can report the expected values it compared, or false positives on messages and inputs become frequent enough to separate the expected side by language.
