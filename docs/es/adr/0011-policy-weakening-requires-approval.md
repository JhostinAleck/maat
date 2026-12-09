# ADR-0011: Debilitar una política requiere aprobación humana

> Versión en inglés (principal): [../../adr/0011-policy-weakening-requires-approval.md](../../adr/0011-policy-weakening-requires-approval.md)

- Estado: aceptado
- Fecha: 2026-12-09
- Amplía: ADR-0004, ADR-0007

## Contexto

Las políticas viven en el repositorio que edita un agente. Un agente podría superar un gate relajando la política que lo gobierna (amenaza T1).

## Decisión

- Una regla marcada con `locked = true` no puede ser modificada, ni recibir excepciones, por ninguna capa posterior. Intentarlo es un error de configuración, no un conflicto por resolver.
- Las definiciones de plugins son inmutables una vez definidas, de modo que una capa posterior no pueda apuntar un plugin a un comando falso.
- `maat gate evaluate --base <rev>` resuelve la política en la revisión base y lista cada debilitamiento: reglas eliminadas o rebajadas, reglas desbloqueadas, cambios en la configuración o el plugin de una regla, nuevas excepciones, requisitos de gate o de hook eliminados, y plugins modificados o eliminados. Los cambios de configuración cuentan como debilitamiento porque MAAT no puede saber si relajan la regla.
- Cualquier debilitamiento convierte el veredicto en `require_approval` (código de salida 12), salvo que se pase `--policy-changes-approved`. Solo una señal confiable puede establecerlo; en GitHub Actions, la etiqueta `maat:policy-approved` en el pull request.
- Precedencia: `block` > `require_approval` > `require_verification` > `allow`.

## Consecuencias

- Un agente no puede hacer merge de una política más débil por sí solo.
- La señal de aprobación es tan confiable como quien pueda aplicar la etiqueta; la protección de ramas y los permisos del repositorio siguen siendo requisitos previos.

## Revisar cuando

Las políticas pasen a paquetes fijados por digest fuera del repositorio.
