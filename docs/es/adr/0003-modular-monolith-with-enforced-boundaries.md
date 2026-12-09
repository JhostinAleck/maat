# ADR-0003: Monolito modular con límites de crates forzados

> Versión en inglés (principal): [../../adr/0003-modular-monolith-with-enforced-boundaries.md](../../adr/0003-modular-monolith-with-enforced-boundaries.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

El producto abarca varios contextos delimitados (políticas, plugins, evidencia, confianza, orquestación). Los microservicios son prematuros; un crate sin estructura invita a que el dominio dependa de I/O.

## Decisión

Un workspace de Cargo, un crate por contexto delimitado, creado solo cuando tiene contenido real. Las dependencias permitidas (internas y externas) se declaran en `xtask/src/arch.rs` y `cargo xtask arch` las verifica contra `cargo metadata`. Los crates o dependencias no declarados hacen fallar CI. `maat-domain` y `maat-trust` se mantienen puros.

## Consecuencias

- Los límites son ejecutables, no aspiracionales.
- Agregar una dependencia es un cambio explícito y revisable.
- Cuando MAAT pueda expresar esta regla por sí mismo, la verificación pasa a las propias políticas de MAAT (dogfooding).

## Revisar cuando

El plugin de arquitectura de MAAT pueda reemplazar la verificación de xtask.
