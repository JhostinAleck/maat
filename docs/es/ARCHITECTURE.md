# Arquitectura

> Versión en inglés (principal): [../ARCHITECTURE.md](../ARCHITECTURE.md)

Un monolito modular: un único binario `maat` (Rust) que incluye los plugins propios y, más adelante, la UI (TypeScript). Los plugins se ejecutan como subprocesos que hablan un protocolo JSON versionado.

## Separación central

Cada concepto vive en su propio lugar y nunca se mezcla con los demás:

| Concepto | Dónde |
|---|---|
| Definición de reglas | archivos de políticas, resueltos por `maat-policy` |
| Mecanismo de ejecución | plugins, ejecutados por el host en `maat-engine` |
| Resultado de la evaluación | `Outcome` en `maat-domain` |
| Evidencia generada | `Evidence` en `maat-domain`, construida y almacenada por `maat-engine` |
| Decisión de permitir/bloquear | `maat-trust` |

## Crates

```text
maat-domain               tipos puros: identificadores, Outcome, Assurance, Evidence, Diagnostic
maat-trust                evaluación de gates; pura y fail-closed
maat-policy               documentos de políticas TOML, resolución por capas, detección de debilitamiento; pura
maat-protocol             mensajes del protocolo de plugins (VerifyRequest, VerifyResponse)
maat-plugin-command       ejecuta un comando declarado, como una suite de pruebas, como evidencia tested; el plugin conformance
maat-machines             máquinas de estado JSON de XState v5: grafo, verificaciones, contraejemplos y caminos de prueba
maat-routines             bucle exterior: registro de hallazgos, huellas, tareas de remediación y planificación de despachos; puro
maat-features             mapa de features: documentos, anclas verificables, estado y el plugin features
maat-plugin-architecture  límites de importación entre capas para JS/TS, usando oxc
maat-mcp                  servidor Model Context Protocol por stdio para agentes
maat-engine               carga del workspace, sujeto git, host de plugins, almacén de evidencia, check y gate
maat-sandbox-windows      ejecuta un plugin en un AppContainer y un job object en Windows; el único crate al que se le permite `unsafe`
maat-cli                  el binario `maat`, incluido el servidor `maat ui` con la UI embebida al compilar
packages/maat-playwright  TypeScript: inspector de XState, fixture de trazas de Playwright y replayPaths
xtask                     automatización de este repositorio
ui                        aplicación web (Vite + React + TypeScript)
```

## Reglas de dependencia

Se verifican en cada ejecución de `cargo xtask arch` a partir de `cargo metadata`. Un crate nuevo o una dependencia nueva no declarada en `xtask/src/arch.rs` rompe CI.

```text
maat-cli ──► maat-engine ──► maat-policy ──► maat-trust ──► maat-domain
   │              ├────────► maat-protocol ─────────────────► maat-domain
   └──► maat-plugin-architecture ──► maat-protocol
```

- `maat-domain`, `maat-trust` y `maat-policy` son puros: sin E/S, sin reloj, sin procesos. El motor les pasa la fecha y los archivos.
- `maat-engine` es el único crate que toca el sistema de archivos, git y los subprocesos.
- La CLI depende del motor (que reexporta los crates de dominio, políticas, protocolo y confianza) y del plugin incluido.

## Flujo de un check

1. `Workspace::discover` encuentra `.maat/maat.toml` y carga cada archivo que este `extends`.
2. `maat-policy` resuelve las capas en reglas efectivas con su origen.
3. `current_subject` identifica exactamente qué se está verificando: el commit cuando el árbol está limpio; de lo contrario, un digest del árbol de trabajo.
4. Para cada regla seleccionada, el host ejecuta el plugin con un `VerifyRequest`.
5. El motor convierte el `VerifyResponse` en `Evidence`, agregando el digest de la política, el sujeto y los tiempos, y la almacena en `.maat/evidence/`.
6. Un gate evalúa la evidencia almacenada o, con `--fresh`, ejecuta los checks por sí mismo, y compara las políticas con una revisión base cuando se indica `--base`.

## Contratos públicos

Los documentos que cruzan fronteras son contratos versionados: evidencia, gate, decisión, política, mensajes de plugins, reporte de check y reporte de gate.

1. Se definen como tipos de Rust.
2. `cargo xtask schemas` genera JSON Schema en `schemas/`.
3. `pnpm types` genera los tipos de TypeScript en `ui/src/generated/`.
4. CI falla si alguno de los dos está desactualizado.

## Guardas contra regresiones

`cargo xtask ci` es el único punto de entrada, idéntico en local y en CI. La CI corre en Linux y Windows; macOS, la plataforma de desarrollo, lo ejecuta en local porque los runners de macOS alojados escasean y son caros en repositorios privados:

1. `cargo fmt --check`
2. `cargo clippy -D warnings` con lints estrictos: sin `unwrap`, `panic` ni `unsafe`, y sin ramas comodín al hacer match de enums. Fuera de Windows también se ejecuta para el target de Windows, para atrapar código que solo compila allí.
3. `cargo test`: pruebas unitarias, basadas en propiedades (proptest), de snapshots (insta), de plugins y de CLI de extremo a extremo.
4. Deriva de esquemas.
5. Reglas de arquitectura entre crates.
6. Paridad de la documentación entre inglés y español.
7. MAAT gobernándose a sí mismo: `maat gate evaluate merge --fresh` contra `.maat/maat.toml`, que hace cumplir las capas en la UI.
8. UI: deriva de tipos generados, Prettier, ESLint con información de tipos, `tsc`, Vitest y build.

`cargo deny check` también corre en cada CI: vulnerabilidades conocidas, licencias permitidas y crates.io como único origen.

Las pruebas también se prueban. La rutina `weekly` ejecuta `cargo mutants` sobre los crates del núcleo (`maat-domain`, `maat-trust`, `maat-routines`, `maat-policy`, `maat-machines`): inyecta pequeños bugs y exige que las pruebas atrapen cada uno. Un mutante que sobrevive se convierte en un hallazgo como cualquier otro.

`cargo xtask repro` verifica que dos compilaciones release del mismo commit desde rutas distintas sean idénticas ([ADR-0023](adr/0023-reproducible-builds.md)).

En los pull requests, CI también ejecuta el gate con `--base` para exigir aprobación ante un debilitamiento de políticas.

Toolchains fijadas: Rust en `rust-toolchain.toml`, Node y pnpm en `ui/package.json`, GitHub Actions por SHA.
