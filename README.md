# MAAT

> Spanish version: [README.es.md](README.es.md)

**Engineering governance and verification engine.** Autonomy through verifiable correctness.

MAAT decides whether an operation (commit, merge, release, finishing an agent task) may proceed, based on policies and on evidence with honest semantics: what exactly was verified, how, under which assumptions and with what kind of guarantee. Anything that could not be verified fails closed.

Status: vertical MVP. See [docs/ROADMAP.md](docs/ROADMAP.md).

## Try it

```bash
cargo install --path crates/maat-cli --locked

cp -R examples/layered-app /tmp/layered-app && cd /tmp/layered-app
git init -q && git add -A && git commit -qm init
maat check                  # exit 10: the domain imports infrastructure
maat check --format json    # the same, structured for agents
maat gate evaluate merge    # BLOCK
```

| Command | Purpose |
|---|---|
| `maat init` | Create `.maat/maat.toml` and ignore the evidence store |
| `maat check [--rule R] [--format sarif]` | Run verifications, store evidence, report results (SARIF 2.1.0 for code scanning tools) |
| `maat explain <rule>` | Where a rule comes from, which gates and hooks use it, its exceptions and latest result |
| `maat hook run <event>` / `maat hook install` | Run the rules of a hook / install the git pre-commit hook |
| `maat gate evaluate <gate> [--fresh] [--base REV]` | Decide whether the current code may proceed |
| `maat policy resolve` / `maat policy diff --base REV` | Show effective rules and their origin / list policy weakening |
| `maat feature list` / `maat feature inspect <id>` | Navigate the feature map and each feature's verification status |
| `maat machine inspect <file>` / `maat machine paths <file>` | Analyze an XState v5 JSON state machine / generate event sequences covering every transition |
| `maat machine export <file> --out DIR [--forbidden P]` | Export the state graph as a TLA+ module and TLC configuration |
| `maat policy pin --git URL --rev REV --path P` | Print an `extends` entry pinned by commit and sha256 |
| Plugin `conformance` + `@maat/playwright` | Replay every transition with Playwright and check the running app follows its state machine |
| `maat routine run <id> [--dispatch]` / `maat findings` | Outer loop: run long verifications, record findings, dispatch to agents within a budget, escalate to people |
| `maat mcp` | Model Context Protocol server over stdio for agents (`claude mcp add maat -- maat mcp`) |
| `maat ui [--port 7357] [--edit]` | Web UI on 127.0.0.1: feature map, each feature with why it fails, gate status and the policy; with `--edit`, change rule levels and add expiring exceptions with a preview of what weakens |
| `maat schema <name>` | Print the JSON Schema of a MAAT document |

Exit codes: `0` allow, `1` MAAT error, `2` usage, `10` block, `11` verification required, `12` approval required.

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
- [Policy model](docs/POLICY_MODEL.md)
- [Plugin protocol](docs/PLUGIN_PROTOCOL.md)
- [Feature map](docs/FEATURE_MAP.md)
- [MCP server](docs/MCP.md)
- [State machines](docs/STATE_MACHINES.md)
- [Outer loop](docs/OUTER_LOOP.md)
- [Roadmap](docs/ROADMAP.md)
- [Architecture decision records](docs/adr/)

## License

Apache-2.0
