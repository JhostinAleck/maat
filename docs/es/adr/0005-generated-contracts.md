# ADR-0005: Contratos generados a partir de tipos de Rust

> Versión en inglés (principal): [../../adr/0005-generated-contracts.md](../../adr/0005-generated-contracts.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

La evidencia, los gates, las decisiones, los mensajes de plugins y la configuración los leen agentes, plugins, CI y la UI. Los esquemas y tipos escritos a mano divergen.

## Decisión

Los tipos de Rust son la fuente de verdad. `cargo xtask schemas` escribe JSON Schema (draft 2020-12, mediante schemars) en `schemas/`. `pnpm types` genera TypeScript a partir de esos esquemas en `ui/src/generated/`. Ambas salidas se versionan en el repositorio y CI falla ante divergencias. Además, los formatos de salida JSON se fijan con snapshots de insta y pruebas de ida y vuelta.

## Consecuencias

- Cualquier cambio de contrato es visible en la revisión.
- Los cambios incompatibles aún no se detectan automáticamente; una verificación de compatibilidad entre versiones de esquema es un paso posterior.

## Revisar cuando

Los consumidores externos necesiten una garantía de estabilidad; entonces se agregan verificaciones de semver sobre los esquemas.
