# ADR-0014: Un servidor MCP de doble era sin poder de aprobación

> Versión en inglés (principal): [../../adr/0014-dual-era-mcp-server.md](../../adr/0014-dual-era-mcp-server.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

Los agentes necesitan acceso estructurado a reglas, features y gates. La revisión `2026-07-28` de MCP eliminó el handshake `initialize` a favor de metadatos por petición y `server/discover`, mientras que la mayoría de los clientes en uso todavía hablan `2025-11-25` o anteriores. Los SDK de Rust siguen el protocolo a su propio ritmo y requieren un runtime asíncrono que MAAT no necesita para nada más.

## Decisión

- Implementar directamente el transporte stdio y los pocos métodos que MAAT necesita (`server/discover`, `initialize`, `ping`, `tools/list`, `tools/call`), de forma síncrona, en `maat-mcp`.
- Soportar la versión moderna `2026-07-28` y las legacy `2025-11-25`, `2025-06-18` y `2025-03-26`, como permite la especificación para servidores de doble era.
- Validar las respuestas en las pruebas contra los esquemas JSON oficiales de ambas eras, guardados como fixtures, y validar la salida estructurada de cada tool contra su esquema de salida declarado.
- Exponer solo tools que leen estado o ejecutan verificaciones. Ninguna tool edita políticas ni aprueba cambios de política.

## Consecuencias

- Sin runtime asíncrono ni dependencia de un SDK; la superficie del protocolo es pequeña y está probada por completo.
- Las nuevas revisiones del protocolo exigen actualizar `maat-mcp` y sus fixtures a mano.
- Un agente puede ejecutar `maat_check` y `maat_gate`, que corren los comandos declarados en la política, exactamente como lo haría la CLI.

## Revisar cuando

MAAT necesite resources, prompts, suscripciones o el transporte Streamable HTTP.
