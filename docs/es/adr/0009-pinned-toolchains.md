# ADR-0009: Toolchains y dependencias fijadas

> Versión en inglés (principal): [../../adr/0009-pinned-toolchains.md](../../adr/0009-pinned-toolchains.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

Los compiladores, paquetes o acciones de CI sin versión fija cambian el comportamiento en silencio y son riesgos de cadena de suministro.

## Decisión

- Rust fijado en `rust-toolchain.toml` (1.100.1); las compilaciones usan `--locked`.
- pnpm fijado mediante `packageManager`; las dependencias se guardan con versión exacta; las instalaciones usan `--frozen-lockfile`.
- TypeScript fijado en 6.0.3 porque typescript-eslint 8.75 soporta `<6.1`; TypeScript 7 espera hasta que el linter lo soporte.
- Las GitHub Actions se fijan por SHA de commit con la etiqueta como nota al final.

## Consecuencias

Las actualizaciones son cambios explícitos y revisables. Los PR automáticos de actualización (Renovate o Dependabot) son un paso posterior.

## Revisar cuando

typescript-eslint soporte TypeScript 7.
