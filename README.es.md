# MAAT

> Versión en inglés (principal): [README.md](README.md)

**Motor de gobernanza y verificación de ingeniería.** Autonomía mediante corrección verificable.

MAAT decide si una operación (commit, merge, release, cierre de una tarea de agente) puede continuar, con base en políticas y en evidencia con semántica honesta: qué se verificó exactamente, cómo, bajo qué supuestos y con qué tipo de garantía. Todo lo que no pudo verificarse falla de forma cerrada (fail closed).

Estado: fundamentos. Ver [docs/es/ROADMAP.md](docs/es/ROADMAP.md).

## Pruébalo

```bash
cargo run -p maat-cli -- gate evaluate \
  --gate crates/maat-cli/tests/fixtures/gate.json \
  --subject-commit abababababababababababababababababababab \
  --evidence crates/maat-cli/tests/fixtures/evidence-failed.json
echo $?   # 10: blocked

cargo run -p maat-cli -- schema evidence
```

## Desarrollo

Requisitos: rustup (la toolchain de `rust-toolchain.toml` se instala sola), Node 22+ y pnpm.

```bash
cargo xtask ci        # todo lo que ejecuta CI, en el mismo orden
cargo xtask schemas   # regenera los JSON Schemas tras cambiar los tipos de contrato
cd ui && pnpm types   # regenera los tipos de TypeScript a partir de los esquemas
cd ui && pnpm dev     # ejecuta la UI
```

## Documentación

- [Visión](docs/es/VISION.md)
- [Arquitectura](docs/es/ARCHITECTURE.md)
- [Modelo de dominio](docs/es/DOMAIN_MODEL.md)
- [Modelo de confianza y amenazas](docs/es/TRUST_MODEL.md)
- [Modelo de políticas](docs/es/POLICY_MODEL.md) (propuesta)
- [Protocolo de plugins](docs/es/PLUGIN_PROTOCOL.md) (propuesta)
- [Hoja de ruta](docs/es/ROADMAP.md)
- [Registros de decisiones de arquitectura](docs/es/adr/)

## Licencia

Apache-2.0
