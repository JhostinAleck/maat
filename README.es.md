# MAAT

> Versión en inglés (principal): [README.md](README.md)

**Motor de gobernanza y verificación de ingeniería.** Autonomía mediante corrección verificable.

MAAT decide si una operación (commit, merge, release, cierre de una tarea de agente) puede continuar, con base en políticas y en evidencia con semántica honesta: qué se verificó exactamente, cómo, bajo qué supuestos y con qué tipo de garantía. Todo lo que no pudo verificarse falla de forma cerrada (fail closed).

Estado: MVP vertical. Ver [docs/es/ROADMAP.md](docs/es/ROADMAP.md).

## Pruébalo

```bash
cargo install --path crates/maat-cli --locked

cp -R examples/layered-app /tmp/layered-app && cd /tmp/layered-app
git init -q && git add -A && git commit -qm init
maat check                  # exit 10: el dominio importa infraestructura
maat check --format json    # lo mismo, estructurado para agentes
maat gate evaluate merge    # BLOCK
```

| Comando | Propósito |
|---|---|
| `maat init` | Crea `.maat/maat.toml` e ignora el almacén de evidencia |
| `maat check [--rule R] [--format sarif]` | Ejecuta verificaciones, almacena evidencia y reporta resultados (SARIF 2.1.0 para herramientas de code scanning) |
| `maat explain <rule>` | De dónde viene una regla, qué gates y hooks la usan, sus excepciones y su último resultado |
| `maat hook run <event>` / `maat hook install` | Ejecuta las reglas de un hook / instala el hook pre-commit de git |
| `maat gate evaluate <gate> [--fresh] [--base REV]` | Decide si el código actual puede continuar |
| `maat policy resolve` / `maat policy diff --base REV` | Muestra las reglas efectivas y su origen / lista los debilitamientos de políticas |
| `maat feature list` / `maat feature inspect <id>` | Recorre el mapa de features y el estado de verificación de cada una |
| `maat machine inspect <file>` / `maat machine paths <file>` | Analiza una máquina de estado JSON de XState v5 / genera secuencias de eventos que cubren cada transición |
| `maat machine export <file> --out DIR [--forbidden P]` | Exporta el grafo de estados como módulo TLA+ y configuración de TLC |
| `maat policy pin --git URL --rev REV --path P` | Imprime una entrada de `extends` fijada por commit y sha256 |
| Plugin `conformance` + `@maat/playwright` | Reproduce cada transición con Playwright y verifica que la app en ejecución siga su máquina de estado |
| `maat routine run <id> [--dispatch]` / `maat findings` | Bucle exterior: ejecuta verificaciones largas, registra hallazgos, los despacha a agentes con presupuesto y escala a personas |
| `maat mcp` | Servidor Model Context Protocol por stdio para agentes (`claude mcp add maat -- maat mcp`) |
| `maat ui [--port 7357] [--edit]` | UI web en 127.0.0.1: mapa de features, cada feature con el motivo de sus fallos, el estado del gate y la política; con `--edit`, cambia el nivel de las reglas y agrega excepciones con vencimiento, con una vista previa de lo que se debilita |
| `maat schema <name>` | Imprime el JSON Schema de un documento de MAAT |

Códigos de salida: `0` allow, `1` error de MAAT, `2` uso, `10` block, `11` se requiere verificación, `12` se requiere aprobación.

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
- [Modelo de políticas](docs/es/POLICY_MODEL.md)
- [Protocolo de plugins](docs/es/PLUGIN_PROTOCOL.md)
- [Mapa de features](docs/es/FEATURE_MAP.md)
- [Servidor MCP](docs/es/MCP.md)
- [Máquinas de estado](docs/es/STATE_MACHINES.md)
- [Bucle exterior](docs/es/OUTER_LOOP.md)
- [Hoja de ruta](docs/es/ROADMAP.md)
- [Registros de decisiones de arquitectura](docs/es/adr/)

## Licencia

Apache-2.0
