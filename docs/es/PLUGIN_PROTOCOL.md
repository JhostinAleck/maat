# Protocolo de plugins

> Versión en inglés (principal): [../PLUGIN_PROTOCOL.md](../PLUGIN_PROTOCOL.md)

**Estado: propuesta, no implementada.**

## Decisión inicial

Los plugins son **procesos externos** que intercambian JSON por stdin y stdout. Agnóstico al lenguaje, fácil de depurar y no ata el núcleo a ningún runtime. Ver [ADR-0006](adr/0006-subprocess-plugins.md).

Alternativas consideradas:

| Mecanismo | A favor | En contra |
|---|---|---|
| Subproceso + JSON (elegido) | Cualquier lenguaje; reutiliza herramientas existentes; simple | Costo de arranque por llamada; el aislamiento queda en manos del SO |
| JSON-RPC persistente | Sin costo de arranque; streaming | Ciclo de vida y concurrencia más complejos |
| WASM (component model) | Aislamiento real y permisos de grano fino | Pocas herramientas de verificación compilan a WASM; ecosistema joven |
| Bibliotecas dinámicas | Rápidas | Sin aislamiento; ABI frágil |

JSON-RPC persistente y WASM siguen siendo evoluciones compatibles: el contrato de mensajes se mantiene, solo cambia el transporte.

## Manifiesto

```json
{
  "protocol": 1,
  "id": "architecture",
  "version": "0.1.0",
  "command": ["maat-plugin-architecture"],
  "capabilities": {
    "rules": ["architecture.layers", "architecture.cycles"]
  },
  "permissions": { "read": ["**"], "network": false, "env": [] }
}
```

## Ciclo de vida de la verificación

1. MAAT escribe un `VerifyRequest` en el stdin del plugin: protocolo, regla, configuración efectiva, raíz del repositorio, sujeto, archivos modificados y límites de tiempo.
2. El plugin responde con un `VerifyResponse` por stdout: outcome, assurance, diagnósticos, artefactos y reproducción.
3. El motor envuelve la respuesta en un `Evidence`: agrega política, verificador, sujeto, digest de la entrada, tiempos e identificador. **Un plugin nunca construye la evidencia completa**, por lo que no puede mentir sobre el sujeto ni sobre la política.
4. Un stdout que no sea JSON, un código de salida distinto de cero o un timeout producen `outcome: error`, nunca `passed`.

## Versionado

`protocol` es un entero. MAAT soporta un rango explícito de versiones; un plugin fuera de él se rechaza con un diagnóstico claro. Los mensajes se definen como tipos de Rust con esquemas generados, igual que la evidencia.
