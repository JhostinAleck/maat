# ADR-0023: Los binarios de release son reproducibles y se verifican dos veces

> Versión en inglés (principal): [../../adr/0023-reproducible-builds.md](../../adr/0023-reproducible-builds.md)

- Estado: aceptado
- Fecha: 2026-12-10

## Contexto

MAAT decide si un código puede mergearse, así que quien distribuya su binario podría debilitar todos los gates. Las toolchains fijadas y los lockfiles dicen qué entra en una compilación; no demuestran que un binario dado salió de un commit dado.

## Decisión

- `cargo xtask release` compila la UI con las dependencias de pnpm bloqueadas y `maat` con la toolchain fijada, `--locked` y `--remap-path-prefix` para los directorios del código, de la compilación y de Cargo, e imprime el sha256. El `trim-paths` de Cargo reemplazaría la reasignación, pero todavía no es estable.
- `cargo xtask repro` crea dos worktrees del commit actual en rutas distintas, compila cada uno en su propio directorio de compilación y falla salvo que los binarios sean idénticos byte a byte.
- Corre cada semana en la rutina del Mac mini, que se salta si `main` no se movió, y en el workflow `reproducible` de GitHub con tags o a pedido, que publica el binario de Linux con `SHA256SUMS`. No forma parte de cada ejecución de CI porque cuesta dos compilaciones release completas.

## Consecuencias

- Cualquiera con la misma toolchain y plataforma puede recompilar un release y comparar su hash.
- La reproducibilidad se verifica por plataforma; los binarios para targets distintos difieren por naturaleza.
- Una dependencia que incruste estado del momento de compilación haría fallar `repro`, que es justamente la señal buscada.

## Revisar cuando

Cargo estabilice `trim-paths`, o los releases necesiten firmas además de checksums.
