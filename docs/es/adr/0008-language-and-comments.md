# ADR-0008: Inglés primero, español después; sin comentarios en el código

> Versión en inglés (principal): [../../adr/0008-language-and-comments.md](../../adr/0008-language-and-comments.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

MAAT apunta a cualquier desarrollador y agente, y su mantenedor trabaja en español.

## Decisión

- El código, los identificadores, los mensajes de la CLI, los esquemas y la UI usan inglés por defecto.
- La documentación se escribe en inglés bajo `docs/` con una contraparte en español bajo `docs/es/`, y `README.md` tiene `README.es.md`. `cargo xtask docs` falla si un documento existe en un solo idioma.
- La UI incluye cadenas en inglés y español con un catálogo de mensajes tipado; el inglés es el predeterminado.
- Sin comentarios en el código, incluidos los comentarios de documentación. Los nombres expresan la intención; la justificación vive en `docs/` y en los ADR.

## Consecuencias

- Dos árboles de documentación que mantener; la verificación de paridad evita omisiones silenciosas, no la divergencia de contenido.
- Las reglas de Clippy sobre secciones de documentación están deshabilitadas.

## Revisar cuando

Mantener la documentación en español sincronizada resulte demasiado costoso.
