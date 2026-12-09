# ADR-0010: TOML para los archivos de políticas y configuración

> Versión en inglés (principal): [../../adr/0010-toml-configuration.md](../../adr/0010-toml-configuration.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

El borrador original usaba YAML. YAML tiene trampas de tipado implícito (`no` que se vuelve `false`, fechas sin comillas, números octales), y el ecosistema YAML de Rust pasó por varias deprecaciones. Las políticas son relevantes para la seguridad, así que la ambigüedad es un defecto.

## Decisión

Los archivos de políticas y configuración son TOML (`.maat/maat.toml` y cualquier archivo que este `extends`), analizados con el crate `toml` hacia tipos estrictos (`deny_unknown_fields`, `version` explícita). Las fechas son cadenas `YYYY-MM-DD` entre comillas, validadas por MAAT. Se publica un JSON Schema (`maat schema policy`) para dar soporte a los editores.

## Consecuencias

- Sin sorpresas de tipado implícito; las claves desconocidas son errores.
- Los equipos acostumbrados a YAML deben aprender la sintaxis de tablas de TOML para la configuración anidada.

## Revisar cuando

Haya una fuerte demanda de adopción de YAML y exista un parser YAML estricto y bien mantenido para Rust.
