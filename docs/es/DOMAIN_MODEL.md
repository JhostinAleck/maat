# Modelo de dominio

> Versión en inglés (principal): [../DOMAIN_MODEL.md](../DOMAIN_MODEL.md)

Implementado en `crates/maat-domain` y `crates/maat-trust`. Los JSON Schemas en `schemas/` son la referencia exacta.

## Identificadores

`RuleId`, `PolicyId`, `PluginId`, `FeatureId`, `GateId`: nombres en minúsculas separados por puntos (`architecture.layers`), de máximo 128 caracteres. Se validan al construirse y al deserializarse, por lo que dentro del dominio siempre son válidos.

`Digest`: `<algoritmo>:<hex en minúsculas>`, p. ej. `sha256:9f86…`.

## Outcome

| Valor | Significado | ¿Satisface un requisito obligatorio? |
|---|---|---|
| `passed` | La regla se evaluó y se cumple | sí |
| `not_applicable` | El verificador determinó que la regla no aplica | sí |
| `failed` | La regla se evaluó y no se cumple | no |
| `skipped` | Deliberadamente no evaluada | no |
| `unknown` | Se ejecutó pero no llegó a ninguna conclusión | no |
| `error` | Falló el propio verificador | no |

## Subject

Exactamente lo que se evaluó: `git_commit` (hash completo) o `working_tree` (digest de las entradas sin commit). La evidencia sobre otro sujeto no dice nada sobre este.

## Evidence

El registro de la evaluación de una regla sobre un sujeto: regla, política (id y digest), verificador (plugin, versión y motor), sujeto, digest de la entrada, outcome, assurance, alcance (rutas, funcionalidades, límites, supuestos), duración, diagnósticos, artefactos e instrucciones de reproducción.

Invariantes que el esquema no puede expresar, aplicadas por `Evidence::validate`:

- `failed` requiere al menos un diagnóstico `error` y una forma de reproducirlo.
- `unknown` y `error` requieren al menos un diagnóstico que explique el motivo.
- `passed` no puede incluir diagnósticos `error`.
- `schema_version` debe ser la soportada.

## Gate

Un `GateSpec` lista requisitos: regla, nivel (`mandatory` o `recommended`) y si se acepta evidencia no determinista (por defecto: no).

`maat_trust::evaluate(gate, subject, evidence) -> Decision`. Para cada regla, considerando solo la evidencia **válida** sobre **este** sujeto:

1. Si alguna es `failed`, la regla está `violated`.
2. En caso contrario, si alguna la satisface con una garantía aceptable, está `satisfied`.
3. En caso contrario, si alguna la satisface pero es no determinista y no se acepta, está `untrusted`.
4. En caso contrario, si hay alguna evidencia, está `inconclusive`.
5. Si no hay ninguna, está `missing`.

Veredicto: `block` si alguna regla obligatoria está `violated`; `allow` si todas las reglas obligatorias están `satisfied`; `require_verification` en cualquier otro caso. Las reglas recomendadas se reportan pero nunca cambian el veredicto. La evidencia inválida se descarta y se lista en `rejected_evidence`.

Propiedades verificadas con proptest en `crates/maat-trust/tests/properties.rs`:

- `allow` implica evidencia válida y aceptable y ningún fallo para cada regla obligatoria.
- Un fallo válido en una regla obligatoria siempre bloquea.
- El orden de la evidencia no cambia la decisión.
- La evidencia sobre otros sujetos se ignora.
- Las reglas recomendadas nunca cambian el veredicto.
- La evidencia inválida nunca se cita como base de una decisión.

## Aún no modelado

`Policy`, `Rule`, `Exception`, `Plugin`, `Hook`, `Feature` y `StateMachine`. Ver [POLICY_MODEL.md](POLICY_MODEL.md), [PLUGIN_PROTOCOL.md](PLUGIN_PROTOCOL.md) y [ROADMAP.md](ROADMAP.md).
