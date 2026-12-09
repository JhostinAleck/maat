# ADR-0008: English first, Spanish second; no code comments

- Status: accepted
- Date: 2026-12-09

## Context

MAAT targets any developer and agent, and its maintainer works in Spanish.

## Decision

- Code, identifiers, CLI messages, schemas and UI default to English.
- Documentation is written in English under `docs/` with a Spanish counterpart under `docs/es/`, and `README.md` has `README.es.md`. `cargo xtask docs` fails if a document exists in only one language.
- The UI ships English and Spanish strings with a typed message catalog; English is the default.
- No comments in code, including doc comments. Names carry intent; rationale lives in `docs/` and ADRs.

## Consequences

- Two documentation trees to maintain; the parity check prevents silent omissions, not content drift.
- Clippy's doc-section lints are disabled.

## Revisit when

Spanish documentation proves too costly to keep in sync.
