# ADR-0025: Stored evidence can be required to carry a trusted signature

- Status: accepted
- Date: 2026-12-11

## Context

Evidence ids are content hashes, so an edited file is detected, but anyone who can write `.maat/evidence` can produce a new, internally consistent file. CI therefore recomputes everything with `--fresh`. Expensive verifications, such as the nightly routines on the Mac mini, would be worth reusing if their origin could be proven.

## Decision

- `maat check` signs each piece of evidence with Ed25519 when a key is configured. The signed message is `maat-evidence-v1:` followed by the evidence id, and the id is computed without the signature, so existing evidence keeps its id.
- Private keys live outside the repository: `MAAT_SIGNING_KEY` (hex, for CI secrets), `MAAT_SIGNING_KEY_FILE`, or `~/.config/maat/signing.key` created by `maat key generate` with mode 0600 and system randomness.
- Policy lists `trusted_keys` and may set `required`. When required, gates reading the store keep only evidence whose id matches its content and whose signature verifies against a trusted key; everything else is reported as rejected.
- Across layers `required` can only be turned on and keys accumulate. Turning signatures off, or trusting a new key while they are required, is a weakening.

## Consequences

- A gate can accept evidence from a trusted machine without running the verifications again; whoever holds a trusted private key can vouch for any result, so keys deserve the same care as deployment credentials.
- Fresh gates are unaffected: evidence they compute in-process is trusted by construction.
- There is no revocation list yet; removing a key from policy stops trusting it from that revision on.

## Revisit when

Keys need rotation with overlap, revocation, or hardware-backed storage, or signatures should follow a standard envelope such as in-toto.
