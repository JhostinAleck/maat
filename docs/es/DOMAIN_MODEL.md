# Modelo de dominio

> Versión en inglés (principal): [../DOMAIN_MODEL.md](../DOMAIN_MODEL.md)

Implementado en `crates/maat-domain` y `crates/maat-trust`. Los JSON Schemas en `schemas/` son la referencia exacta.

## Identificadores

`RuleId`, `PolicyId`, `PluginId`, `FeatureId`, `GateId`: nombres en minúsculas separados por puntos (`architecture.layers`), de máximo 128 caracteres. Se validan al construirse y al deserializarse, así que dentro del dominio siempre son válidos.

`Digest`: `<algorithm>:<lowercase hex>`, p. ej. `sha256:9f86…`.

## Outcome

| Valor | Significado | ¿Satisface un requisito obligatorio? |
|---|---|---|
| `passed` | La regla se evaluó y se cumple | sí |
| `not_applicable` | El verificador determinó que la regla no aplica | sí |
| `failed` | La regla se evaluó y no se cumple | no |
| `skipped` | Deliberadamente no evaluada | no |
| `unknown` | Se ejecutó pero no llegó a una conclusión | no |
| `error` | El propio verificador falló | no |

## Subject

Exactamente lo que se evaluó: `git_commit` (hash completo) o `working_tree` (digest de las entradas sin commit). La evidencia sobre otro sujeto no dice nada sobre este.

## Evidence

El registro de evaluar una regla contra un sujeto: regla, política (id y digest), verificador (plugin, versión y motor), sujeto, digest de entrada, outcome, assurance, alcance (rutas, features, límites, supuestos), duración, diagnósticos, artefactos e instrucciones de reproducción. Su `id` es un hash de su contenido; el almacén rechaza los archivos cuyo contenido no coincide.

Invariantes que el esquema no puede expresar, aplicadas por `Evidence::validate`:

- `failed` requiere al menos un diagnóstico `error` y una forma de reproducirlo.
- `unknown` y `error` requieren al menos un diagnóstico que explique por qué.
- `passed` no puede incluir diagnósticos `error`.
- `passed` y `not_applicable` deben declarar su `assurance`. Cuando un verificador no pudo ejecutarse no hay assurance que reportar, por lo que el campo es opcional.
- `schema_version` debe ser la soportada.

## Gate

Un `GateSpec` lista requisitos: regla, nivel (`mandatory` o `recommended`) y si se acepta evidencia no determinista (por defecto: no).

`maat_trust::evaluate(gate, subject, evidence) -> Decision`. Para cada regla, considerando solo evidencia **válida** sobre **este** sujeto:

1. Si alguna es `failed`, la regla está `violated`.
2. Si no, si alguna la satisface con un assurance aceptable, está `satisfied`.
3. Si no, si alguna la satisface pero es no determinista y no se acepta, está `untrusted`.
4. Si no, si hay alguna evidencia, está `inconclusive`.
5. Si no hay ninguna, está `missing`.

Veredicto, en orden de precedencia: `block` si alguna regla obligatoria está `violated`; `require_approval` si hay motivos de aprobación pendientes (debilitamiento de políticas, ver [POLICY_MODEL.md](POLICY_MODEL.md)); `allow` si toda regla obligatoria está `satisfied`; `require_verification` en cualquier otro caso. Las reglas recomendadas se reportan pero nunca cambian el veredicto. La evidencia inválida se descarta y se lista en `rejected_evidence`.

Propiedades verificadas con proptest en `crates/maat-trust/tests/properties.rs`:

- `allow` implica evidencia válida y aceptable, y ningún fallo, para cada regla obligatoria.
- Un fallo válido en una regla obligatoria siempre bloquea.
- El orden de la evidencia no cambia la decisión.
- La evidencia sobre otros sujetos se ignora.
- Las reglas recomendadas nunca cambian el veredicto.
- La evidencia inválida nunca se cita como base de una decisión.
- Las aprobaciones pendientes nunca permiten, y nunca ocultan un bloqueo.

## Aún sin modelar

`Feature` y `StateMachine`. Las políticas, reglas, excepciones, plugins y hooks se describen en [POLICY_MODEL.md](POLICY_MODEL.md) y [PLUGIN_PROTOCOL.md](PLUGIN_PROTOCOL.md).
