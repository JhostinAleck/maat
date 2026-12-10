# ADR-0022: Shared policies are pinned by commit and content digest

- Status: accepted
- Date: 2026-12-10

## Context

An organization wants one policy for many repositories, maintained outside them, so that a repository, or an agent working in it, cannot edit the shared rules. Copying the file into each repository makes it editable; following a branch makes every change of the shared policy silent.

## Decision

- An `extends` entry can be a package: a git repository, a full 40-character commit, a path inside it and the sha256 of the file. Branches and tags are rejected in policy; `maat policy pin` resolves them to a commit and prints the entry.
- On load, MAAT uses a cached copy whose digest matches or fetches the pinned commit with `git` into a bare mirror and verifies the digest. Any mismatch or failure is an error, never a fallback.
- Git runs with the `ext` transport disabled, no interactive credentials and `--` before the location; locations starting with `-` are rejected.
- A package can extend only pinned packages, so its meaning does not depend on the repository that uses it.
- Changing the pin is an ordinary policy change: weakening detection compares the effective policies before and after.

## Consequences

- Updating the shared policy is a deliberate change in each repository, visible in review.
- The first load needs access to the package repository with the user's git credentials; later loads, including comparisons with a base revision, work offline from the cache.
- Only git sources are supported; an HTTP source would need a client in MAAT.

## Revisit when

Organizations need to push a policy update to many repositories at once, or packages need signatures in addition to digests.
