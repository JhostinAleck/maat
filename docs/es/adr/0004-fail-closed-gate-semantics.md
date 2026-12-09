# ADR-0004: Semántica fail-closed de los gates

> Versión en inglés (principal): [../../adr/0004-fail-closed-gate-semantics.md](../../adr/0004-fail-closed-gate-semantics.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

Un gate convierte evidencia en permitir o bloquear. Los casos ambiguos (sin evidencia, caída del verificador, opinión de una IA, evidencia obsoleta, reejecuciones contradictorias) determinan si se puede confiar en MAAT.

## Decisión

- Solo `passed` y `not_applicable` satisfacen un requisito.
- Solo cuenta la evidencia sobre el sujeto actual exacto.
- La evidencia que no supera la validación estructural o de invariantes se descarta y se reporta.
- Una garantía no determinista (`runtime_observed`, `agent_assessed`, `human_attested`) no satisface un requisito a menos que este lo acepte explícitamente.
- `failed` es persistente por sujeto: cualquier fallo válido bloquea, incluso con un acierto posterior. Los resultados no concluyentes no son persistentes.
- Cuando una regla aparece dos veces en un gate, se aplica la combinación más estricta.
- Tres veredictos: `allow`, `block`, `require_verification`. `require_approval` llega con la detección de debilitamiento de políticas.

Estas reglas se verifican como propiedades en `crates/maat-trust/tests/properties.rs`.

## Consecuencias

- Reintentar una verificación inestable hasta que pase no funciona; la solución es un commit nuevo.
- Una caída del verificador bloquea los merges en lugar de dejarlos pasar en silencio.

## Revisar cuando

El uso real muestre que los fallos persistentes causan más daño que el abuso de reintentos.
