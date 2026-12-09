# Servidor MCP

> Versión en inglés (principal): [../MCP.md](../MCP.md)

`maat mcp` sirve el [Model Context Protocol](https://modelcontextprotocol.io) por stdio, para que los agentes de programación le pregunten a MAAT qué gobierna un repositorio y si su trabajo puede avanzar. Ver [ADR-0014](adr/0014-dual-era-mcp-server.md).

## Conectar un cliente

Claude Code:

```bash
claude mcp add maat -- maat mcp
```

Cualquier cliente stdio funciona igual: ejecuta `maat mcp` con el repositorio (o cualquier directorio dentro de él) como directorio de trabajo.

## Versiones del protocolo

El servidor es de doble era, como permite la especificación:

| Era | Versiones | Cómo lo usa un cliente |
|---|---|---|
| Moderna | `2026-07-28` | Cada petición lleva `_meta["io.modelcontextprotocol/protocolVersion"]`; `server/discover` anuncia versiones y capacidades |
| Legacy | `2025-11-25`, `2025-06-18`, `2025-03-26` | Handshake `initialize` y luego peticiones sin `_meta` |

Una petición con una versión moderna no soportada devuelve `UnsupportedProtocolVersionError` (`-32022`) con las versiones soportadas. Las respuestas se prueban contra los esquemas JSON oficiales de `2026-07-28` y `2025-11-25`, guardados en `crates/maat-mcp/tests/fixtures/`.

## Tools

| Tool | Solo lectura | Para qué sirve |
|---|---|---|
| `maat_rules` | sí | Reglas efectivas: nivel, bloqueo, plugin, origen, gates, hooks y rutas excluidas |
| `maat_explain_rule` | sí | Una regla: origen, configuración, excepciones, gates, hooks y último resultado |
| `maat_features` | sí | Mapa de features con el estado de cada una |
| `maat_features_for_paths` | sí | Qué features afecta un conjunto de rutas cambiadas |
| `maat_machine` | sí | Analiza una máquina de estado y devuelve secuencias de eventos que cubren cada transición, para pruebas basadas en el modelo |
| `maat_findings` | sí | Hallazgos abiertos de las rutinas del bucle exterior como tareas de remediación; no puede cerrarlos |
| `maat_check` | no | Ejecuta verificaciones y almacena evidencia; devuelve diagnósticos, ubicaciones, ayuda y reproducción |
| `maat_gate` | no | Decide si un gate permite el código actual; `fresh` (por defecto true) ejecuta las verificaciones en el momento; `base` reporta debilitamientos de política |

Cada tool devuelve `structuredContent` conforme a su `outputSchema` declarado, y el mismo JSON como texto. Los fallos de una tool (argumentos inválidos, reglas desconocidas, un repositorio sin inicializar) vuelven como resultados con `isError: true` para que el modelo pueda corregirse; una tool desconocida es un error de protocolo.

## Lo que el servidor no puede hacer, a propósito

No hay ninguna tool para editar políticas, agregar excepciones ni aprobar cambios de política, y `maat_gate` rechaza el argumento `policy_changes_approved`. Un agente puede averiguar qué lo bloquea y corregir el código, pero no puede darse permiso a sí mismo. Las instrucciones del servidor le indican al agente que una tarea solo está terminada cuando `maat_gate` devuelve `allow` para `merge`.
