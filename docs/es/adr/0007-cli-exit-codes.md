# ADR-0007: Códigos de salida de la CLI

> Versión en inglés (principal): [../../adr/0007-cli-exit-codes.md](../../adr/0007-cli-exit-codes.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

Los sistemas de CI, los hooks y los agentes ramifican según los códigos de salida. clap ya usa `2` para errores de uso.

## Decisión

| Código | Significado |
|---|---|
| 0 | Éxito / el gate permite |
| 1 | Falló MAAT mismo (I/O, entrada inválida) |
| 2 | Error de uso (clap) |
| 10 | El gate bloquea |
| 11 | El gate requiere verificación |

## Consecuencias

Quien llama puede distinguir "tu código está mal" (10) de "falta evidencia" (11) y de "MAAT se rompió" (1). Los códigos están cubiertos por pruebas de extremo a extremo.

## Revisar cuando

Se agregue un nuevo veredicto.
