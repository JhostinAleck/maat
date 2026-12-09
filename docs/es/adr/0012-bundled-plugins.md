# ADR-0012: Los plugins propios se distribuyen dentro del binario maat

> Versión en inglés (principal): [../../adr/0012-bundled-plugins.md](../../adr/0012-bundled-plugins.md)

- Estado: aceptado
- Fecha: 2026-12-09
- Amplía: ADR-0006

## Contexto

Un ejecutable separado por cada plugin propio complica la instalación y permite que un binario plantado antes en el `PATH` suplante a un verificador.

## Decisión

Los plugins propios se compilan dentro de `maat` y se exponen mediante el comando oculto `maat plugin exec <name>`. Siguen ejecutándose como subproceso que habla el mismo protocolo, de modo que el host se ejercita exactamente igual que con plugins de terceros. Cuando el comando de un plugin empieza con `maat`, el host ejecuta el binario que se está ejecutando en ese momento en lugar de buscar en el `PATH`.

El host también limpia el entorno salvo por una lista de permitidos (`PATH`, `HOME`, `USERPROFILE`, `SYSTEMROOT`, `TEMP`, `TMP`, `LANG`, `PATHEXT`), aplica un timeout y limita stdout a 16 MiB.

## Consecuencias

- Un solo binario que instalar; las versiones del plugin y del motor siempre coinciden.
- Aún falta aislamiento del sistema de archivos y de la red (amenaza T9).

## Revisar cuando

Se introduzca WASM o aislamiento a nivel del sistema operativo.
