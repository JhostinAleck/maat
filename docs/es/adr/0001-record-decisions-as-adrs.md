# ADR-0001: Registrar las decisiones de arquitectura como ADR

> Versión en inglés (principal): [../../adr/0001-record-decisions-as-adrs.md](../../adr/0001-record-decisions-as-adrs.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

MAAT lo construyen en buena parte agentes de código a lo largo de muchas sesiones. Las decisiones que viven solo en una conversación se pierden, y los agentes vuelven a discutirlas.

## Decisión

Toda decisión costosa de revertir se registra como un ADR numerado en `docs/adr/` (en inglés, principal) con una contraparte en español en `docs/es/adr/`. Los ADR son inmutables una vez aceptados; un cambio de opinión es un ADR nuevo que reemplaza al anterior.

## Consecuencias

- Los agentes obtienen la justificación desde el repositorio en lugar de adivinar.
- Algo de sobrecarga por decisión, que se mantiene baja con una plantilla corta.

## Revisar cuando

Los ADR dejen de leerse o de escribirse.
