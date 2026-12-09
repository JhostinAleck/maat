# ADR-0013: Los gates confiables ejecutan las verificaciones por sí mismos

> Versión en inglés (principal): [../../adr/0013-fresh-gates-in-ci.md](../../adr/0013-fresh-gates-in-ci.md)

- Estado: aceptado
- Fecha: 2026-12-09
- Amplía: ADR-0004

## Contexto

El almacén local de evidencia (`.maat/evidence/`) es escribible por cualquiera con acceso al árbol de trabajo, incluidos los agentes. Los ids de evidencia son hashes de contenido, que detectan corrupción y ediciones ingenuas, pero cualquiera puede recalcular un hash para contenido falsificado.

## Decisión

- El almacén rechaza los archivos cuyo contenido no coincide con su id.
- `maat gate evaluate --fresh` ejecuta en el mismo proceso las verificaciones que requiere el gate y evalúa solo esa evidencia, ignorando el almacén. CI usa `--fresh`; el almacén es un caché para obtener retroalimentación local rápida.

## Consecuencias

- Las decisiones de CI no dependen de archivos que un agente pudo haber escrito.
- CI paga el costo de las verificaciones en cada ejecución hasta que exista evidencia firmada producida por CI.

## Revisar cuando

La evidencia sea firmada por una identidad de CI confiable (attestations).
