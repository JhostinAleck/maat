# ADR-0006: Plugins como subprocesos que hablan JSON

> Versión en inglés (principal): [../../adr/0006-subprocess-plugins.md](../../adr/0006-subprocess-plugins.md)

- Estado: propuesto
- Fecha: 2026-12-09

## Contexto

MAAT no debe conocer todos los lenguajes ni herramientas. Opciones: subproceso + JSON, JSON-RPC persistente, componentes WASM, bibliotecas dinámicas. Ver [PLUGIN_PROTOCOL.md](../PLUGIN_PROTOCOL.md).

## Decisión

Empezar con subproceso + JSON sobre stdin/stdout, un protocolo versionado con un entero y solo plugins explícitamente confiables. El motor, no el plugin, construye la evidencia. Una salida malformada, un código de salida distinto de cero o un timeout producen `error`.

## Consecuencias

- Los plugins pueden escribirse en cualquier lenguaje y envolver directamente herramientas existentes.
- El aislamiento depende del sistema operativo hasta que lleguen WASM o el sandboxing.

## Revisar cuando

Los plugins de terceros no confiables se vuelvan un requisito, o el costo de arranque por llamada domine.
