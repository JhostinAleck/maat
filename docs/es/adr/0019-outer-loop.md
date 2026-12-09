# ADR-0019: Un bucle exterior que puede dirigir trabajo pero no puede declarar el éxito

> Versión en inglés (principal): [../../adr/0019-outer-loop.md](../../adr/0019-outer-loop.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

Algunas verificaciones son demasiado lentas para cada merge, y algunos fallos deberían corregirse sin que una persona inicie el trabajo. La visión exige que el bucle exterior se construya solo sobre gates que bloqueen los cambios malos de forma fiable, y que nunca se los salte.

## Decisión

- Las rutinas se declaran en la política como conjuntos de reglas con un presupuesto (`max_attempts`, `cooldown_minutes`) y comandos opcionales `dispatch` y `escalate`. Las definiciones de rutinas son inmutables entre capas, igual que los plugins.
- Los resultados alimentan un registro de hallazgos indexado por una huella estable. La única transición a `fixed` es una ejecución posterior de una rutina que evalúa la regla y ya no reproduce el fallo.
- El despacho envía una tarea de remediación por stdin y solo aplica a violaciones. Los resultados no concluyentes y los presupuestos agotados se escalan a una persona.
- Los agentes pueden leer los hallazgos abiertos por MCP, pero no tienen ninguna operación que cierre, descarte o apruebe nada.
- El registro vive fuera del control de versiones; la CI lo conserva en su caché. El workflow de GitHub es manual hasta que se le agregue una programación de forma deliberada.

## Consecuencias

- Un agente que dice haber corregido algo sin hacerlo ve que el hallazgo sigue abierto, que sus intentos se consumen y que se avisa a una persona.
- Las huellas dependen de los mensajes de error; un verificador que cambia su redacción crea un hallazgo nuevo y da por resuelto el anterior.
- Los comandos de despacho reciben el entorno completo; elegirlos es una decisión de política con impacto en la seguridad.

## Revisar cuando

Varias máquinas compartan un registro, o los hallazgos necesiten asignación y responsables más allá del escalamiento.
