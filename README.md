# MAAT

> Spanish version: [README.es.md](README.es.md)

**Engineering governance and verification engine.** Autonomy through verifiable correctness.

MAAT decides whether an operation (commit, merge, release, finishing an agent task) may proceed, based on policies and on evidence with honest semantics: what exactly was verified, how, under which assumptions and with what kind of guarantee. Anything that could not be verified fails closed.

Status: foundations. See [docs/ROADMAP.md](docs/ROADMAP.md).

## Try it

```bash
cargo run -p maat-cli -- gate evaluate \
  --gate crates/maat-cli/tests/fixtures/gate.json \
  --subject-commit abababababababababababababababababababab \
  --evidence crates/maat-cli/tests/fixtures/evidence-failed.json
echo $?   # 10: blocked

cargo run -p maat-cli -- schema evidence
```

## Develop

Requirements: rustup (the toolchain in `rust-toolchain.toml` installs itself), Node 22+ and pnpm.

```bash
cargo xtask ci        # everything CI runs, in the same order
cargo xtask schemas   # regenerate JSON Schemas after changing contract types
cd ui && pnpm types   # regenerate TypeScript types from the schemas
cd ui && pnpm dev     # run the UI
```

## Documentation

- [Vision](docs/VISION.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Domain model](docs/DOMAIN_MODEL.md)
- [Trust and threat model](docs/TRUST_MODEL.md)
- [Policy model](docs/POLICY_MODEL.md) (proposal)
- [Plugin protocol](docs/PLUGIN_PROTOCOL.md) (proposal)
- [Roadmap](docs/ROADMAP.md)
- [Architecture decision records](docs/adr/)

## License

Apache-2.0
