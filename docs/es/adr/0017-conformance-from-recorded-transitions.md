# ADR-0017: Conformidad a partir de transiciones registradas durante las pruebas

> Versión en inglés (principal): [../../adr/0017-conformance-from-recorded-transitions.md](../../adr/0017-conformance-from-recorded-transitions.md)

- Estado: aceptado
- Fecha: 2026-12-09
- Amplía: ADR-0015, ADR-0016

## Contexto

El model checking dice qué permite el diseño; no dice nada de si la app lo hace. Los caminos de prueba generados solo sirven si algo verifica lo que realmente ocurrió mientras se ejecutaban.

## Decisión

- Las apps registran las transiciones reales mediante la opción `inspect` de XState con `maatInspector()`, que emite solo cuando el snapshot cambia de verdad y nombra las configuraciones exactamente como MAAT.
- Un fixture automático de Playwright escribe las transiciones de cada prueba en `MAAT_TRACE_DIR`; `replayPaths()` genera una prueba por transición a partir de `maat machine paths`.
- El plugin `conformance` ejecuta él mismo el comando de pruebas con un directorio de trazas temporal nuevo, para que las trazas no puedan venir de una ejecución anterior; luego exige que cada transición observada se explique con una arista del modelo más aristas sin evento o `done`, y calcula la cobertura de transiciones. El nivel de garantía es `tested`.
- Los nombres de eventos internos de XState se traducen a eventos del modelo por prefijo (`xstate.done.actor.*` → `invoke.done:*`, `xstate.error.actor.*` → `invoke.error:*`, `xstate.after.<delay>.*` → `after:<delay>`, `xstate.done.state.*` → `done`).
- Una prueba diferencial ejecuta XState real con eventos y guards aleatorios y exige que el modelo de MAAT permita cada transición que XState realiza. Detectó una mutación de la semántica de estados paralelos de MAAT cuando se probó.

## Consecuencias

- Una divergencia entre la implementación y el modelo bloquea el merge, con la transición exacta que divergió.
- Comparar actores invocados por prefijo acepta cualquier invoke del mismo estado; los modelos con varios invokes por estado se verifican con menos precisión.
- La cobertura cuenta transiciones, no caminos ni datos.

## Revisar cuando

Las apps usen librerías de statecharts distintas de XState, o haga falta comparar los ids de invoke exactamente.
