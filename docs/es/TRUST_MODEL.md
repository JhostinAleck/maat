# Modelo de confianza y amenazas

> Versión en inglés (principal): [../TRUST_MODEL.md](../TRUST_MODEL.md)

## Pregunta central

¿Cuándo podemos confiar en que una operación (commit, merge, release, cierre de una tarea de agente) cumple la política, si quien la propone es un agente capaz de modificar el repositorio?

## Actores y fronteras

| Actor | Confianza |
|---|---|
| Agente de código | No confiable: puede editar cualquier archivo del repositorio, incluidos `.maat/`, hooks, pruebas y CI |
| Desarrollador | Confiable para aprobar, falible |
| Máquina local y git hooks | No confiables: pueden omitirse (`--no-verify`) o editarse |
| CI con checks obligatorios en la rama protegida | Confiable, siempre que el agente no controle su configuración |
| Plugins de terceros | No confiables por defecto |
| Paquetes de políticas de la organización | Confiables cuando se fijan por digest |

**Consecuencia:** los hooks locales dan retroalimentación rápida; no son una garantía. El gate que cuenta se ejecuta en CI.

## Amenazas y mitigaciones

| # | Amenaza | Mitigación |
|---|---|---|
| T1 | El agente debilita o elimina una política obligatoria para pasar el gate | Las políticas obligatorias provienen de paquetes fijados por digest fuera del alcance del agente; los cambios que relajan una política requieren aprobación humana (CODEOWNERS sobre `.maat/` más detección semántica de debilitamiento). *Pendiente: MVP.* |
| T2 | El agente edita las pruebas o el verificador para que pasen | La evidencia registra el digest de las entradas y de la política; los cambios en pruebas protegidas y en la configuración del verificador requieren revisión. *Pendiente.* |
| T3 | El agente omite los hooks locales | El gate obligatorio se ejecuta en CI como check obligatorio de la rama. |
| T4 | Se reutiliza evidencia de otro commit | `evaluate` solo considera evidencia cuyo `subject` coincide exactamente. **Implementado y probado.** |
| T5 | Evidencia malformada o fabricada a mano | Verificaciones estructurales (esquema) y de invariantes (`validate`); la evidencia inválida se descarta. **Implementado.** Más adelante: evidencia firmada (in-toto/atestaciones) producida por CI. |
| T6 | Un verificador no se ejecuta y se lee como un acierto | `skipped`, `unknown`, `error` y la evidencia ausente nunca satisfacen un requisito obligatorio. **Implementado y probado.** |
| T7 | Se presenta la opinión de un LLM como prueba | `Assurance` explícita; los gates rechazan evidencia no determinista a menos que el requisito la acepte. **Implementado y probado.** |
| T8 | Se reintenta un verificador inestable hasta que pasa | Un `failed` sobre un sujeto bloquea aunque exista un `passed` posterior para el mismo sujeto. **Implementado y probado.** |
| T9 | Un plugin malicioso lee secretos o la red | En la primera versión, solo plugins explícitamente confiables; más adelante, permisos declarados, un entorno sin secretos y aislamiento (WASM o sandbox del SO). *Pendiente.* |
| T10 | La cadena de suministro del propio MAAT | Toolchains fijadas, `Cargo.lock` y `pnpm-lock.yaml` exigidos con `--locked`/`--frozen-lockfile`, GitHub Actions fijadas por SHA. Pendiente: `cargo-deny` y compilaciones reproducibles. |

## Riesgos residuales aceptados por ahora

- Quien controle la configuración de CI o la protección de ramas puede eludir MAAT. Eso excede lo que MAAT puede garantizar y se documenta como requisito de instalación.
- La evidencia no está firmada hasta que el almacén de evidencia se ejecute en CI.
