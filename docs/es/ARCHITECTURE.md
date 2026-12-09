# Arquitectura

> Versión en inglés (principal): [../ARCHITECTURE.md](../ARCHITECTURE.md)

Un monolito modular: un único binario `maat` (Rust) con la UI (TypeScript) embebida, y plugins como procesos externos.

## Separación central

Cada concepto vive en su propio lugar y nunca se mezcla con los demás:

| Concepto | Dónde |
|---|---|
| Definición de reglas | políticas (`maat-policy`, pendiente) |
| Mecanismo de ejecución | plugins (`maat-plugin`, pendiente) |
| Resultado de la evaluación | `Outcome` en `maat-domain` |
| Evidencia generada | `Evidence` en `maat-domain`, almacén en `maat-evidence` (pendiente) |
| Decisión de permitir/bloquear | `maat-trust` |

## Crates

```text
maat-domain    tipos puros: identificadores, Outcome, Assurance, Evidence, Diagnostic
maat-trust     evaluación de gates; pura y fail-closed
maat-policy    carga y resolución de políticas           (pendiente)
maat-plugin    protocolo de plugins por subproceso y host (pendiente)
maat-evidence  almacén de evidencia, exportación SARIF    (pendiente)
maat-engine    orquestación de hooks y verificaciones     (pendiente)
maat-cli       el binario `maat`
xtask          automatización de este repositorio
ui             aplicación web (Vite + React + TypeScript)
```

## Reglas de dependencia

Se verifican en cada ejecución de `cargo xtask arch` a partir de `cargo metadata`. Un crate nuevo o una dependencia nueva no declarada en `xtask/src/arch.rs` rompe CI.

```text
maat-cli ──► maat-trust ──► maat-domain
   └──────────────────────────► maat-domain
```

- `maat-domain` solo puede depender de `serde`, `schemars` y `thiserror`: sin I/O, sin reloj, sin procesos.
- `maat-trust` es puro: misma entrada, misma decisión.
- Una vez que existan, `maat-engine` será el único crate que combine políticas, plugins, evidencia y gates, y la CLI dependerá solo de él y del dominio.

## Contratos públicos

Los documentos que cruzan fronteras (evidencia, gate, decisión y, más adelante, el protocolo de plugins y la configuración) son contratos versionados:

1. Se definen como tipos de Rust.
2. `cargo xtask schemas` genera JSON Schema en `schemas/`.
3. `pnpm types` genera tipos de TypeScript en `ui/src/generated/`.
4. CI falla si alguno de los dos está desactualizado.

El núcleo y la UI no pueden divergir, y un cambio de contrato siempre aparece en el diff.

## Protecciones contra regresiones

`cargo xtask ci` es el único punto de entrada, idéntico en local y en CI (Linux, macOS y Windows):

1. `cargo fmt --check`
2. `cargo clippy -D warnings` con lints estrictos: sin `unwrap`, `panic` ni `unsafe`, y sin brazos comodín al hacer match sobre enums.
3. `cargo test`: pruebas unitarias, basadas en propiedades (proptest), de snapshots (insta) y de extremo a extremo de la CLI.
4. Divergencia de esquemas.
5. Reglas de arquitectura.
6. Paridad de documentación entre inglés y español.
7. UI: divergencia de tipos generados, Prettier, ESLint con información de tipos, `tsc`, Vitest y build.

Toolchains fijadas: Rust en `rust-toolchain.toml`, Node y pnpm en `ui/package.json`, GitHub Actions por SHA.
