# Hoja de ruta

> Versión en inglés (principal): [../ROADMAP.md](../ROADMAP.md)

Cada iteración debe dejar `cargo xtask ci` en verde y algo demostrable de extremo a extremo.

## 0. Fundamentos (hecho)

- Workspace de Rust con lints estrictos, toolchain fijada y reglas de dependencia entre crates.
- Dominio: identificadores, `Outcome`, `Assurance`, `Evidence` con invariantes.
- Gate puro y fail-closed con seis propiedades verificadas.
- CLI `maat gate evaluate` y `maat schema`, con códigos de salida y pruebas de extremo a extremo.
- JSON Schemas generados y tipos de TypeScript derivados, con verificaciones de divergencia.
- UI mínima que muestra una decisión, en inglés y español.
- CI en Linux, macOS y Windows.

## 1. MVP vertical

1. `maat init` crea `.maat/maat.yaml`.
2. Carga y validación de la configuración contra su esquema.
3. Resolución de políticas: organización → repositorio → ruta, con `locked` y excepciones que expiran.
4. Host de plugins por subproceso.
5. Primer plugin real: límites de imports de TypeScript/JavaScript usando oxc.
6. Hooks `commit.before` y `merge.before`.
7. Almacén local de evidencia y exportación SARIF.
8. Detección de debilitamiento de políticas → `require_approval`.
9. `maat explain --json`: qué falló, por qué aplica, dónde se define y cómo reproducirlo.
10. Repositorio de ejemplo con violaciones deliberadas y una prueba que recorre todo el ciclo: bloquear → corregir → permitir.
11. MAAT verificándose a sí mismo en su propio CI.

## 2. Mapa de funcionalidades y UI

- `.maat/features/*.yaml` con anclas verificables: rutas, archivos, máquinas y pruebas etiquetadas.
- Anclas faltantes → `failed`; funcionalidades sin evidencia reciente → `unknown`.
- `maat ui`: servidor local con la UI embebida (mapa de funcionalidades, detalle y estado del gate).
- Servidor MCP para agentes.

## 3. Máquinas de estados

- Formato JSON de XState v5.
- Validación estática: estados inalcanzables, estados prohibidos alcanzables, callejones sin salida.
- Generación de caminos para pruebas basadas en modelos; un plugin de Playwright que las ejecuta.
- Vista de diagrama con cobertura de transiciones.

## 4. Bucle exterior

Solo cuando las iteraciones 1 a 3 bloqueen los cambios malos de forma fiable: rutinas programadas que ejecutan verificadores y fuzzers de forma continua, guardan contraejemplos y abren PRs de corrección mediante agentes, y cada PR sigue pasando por los mismos gates.

## Más adelante

Conformidad en ejecución (OpenTelemetry, navegador), exportación a TLA+, adaptadores para Lean, Alloy y Z3, plugins WASM, evidencia firmada, `cargo-deny`, pruebas de mutación con `cargo-mutants` y edición desde la UI.
