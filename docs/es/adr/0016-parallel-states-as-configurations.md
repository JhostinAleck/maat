# ADR-0016: Estados paralelos como configuraciones

> Versión en inglés (principal): [../../adr/0016-parallel-states-as-configurations.md](../../adr/0016-parallel-states-as-configurations.md)

- Estado: aceptado
- Fecha: 2026-12-09
- Amplía: ADR-0015

## Contexto

ADR-0015 dejó sin soporte los estados paralelos. Los flujos reales (un formulario y una subida, un reproductor y una descarga) los necesitan, y sus errores suelen ser combinaciones de estados que nunca deberían estar activos a la vez.

## Decisión

- Un nodo del grafo es una configuración: el conjunto de estados atómicos activos, nombrado uniendo sus rutas ordenadas con ` | `.
- Las transiciones siguen el algoritmo de XState v5: por cada estado atómico activo, la transición habilitada más interna (con los guards tratados como posiblemente verdaderos); el dominio de la transición, el conjunto de salida y el de entrada como en `getTransitionDomain`, `computeExitSet` y `computeEntrySet`, incluido el reingreso a las otras regiones de un dominio paralelo; `onDone` cuando se cumple `isInFinalState`.
- XState resuelve los conflictos entre transiciones de regiones no relacionadas por orden del documento. MAAT lee el JSON sin conservar el orden de las claves, así que trata ambos resultados como alcanzables: otra sobreaproximación, coherente con los guards.
- Los patrones de las propiedades aceptan `&` para exigir varios estados a la vez.
- La exploración se detiene en 10,000 configuraciones o 512 elecciones simultáneas; más allá, el resultado es `unknown`.

## Consecuencias

- Se pueden expresar y verificar invariantes entre regiones, con contraejemplos.
- El espacio de estados crece multiplicativamente con las regiones; los productos grandes quedan en `unknown` en lugar de parciales en silencio.
- Los estados de historia siguen sin soporte.

## Revisar cuando

La precisión del orden del documento importe en la práctica, o las máquinas superen los límites con frecuencia.
