# ADR-0018: Estados de historia como memoria grabada en el grafo

> Versión en inglés (principal): [../../adr/0018-history-as-recorded-memory.md](../../adr/0018-history-as-recorded-memory.md)

- Estado: aceptado
- Fecha: 2026-12-09
- Amplía: ADR-0016, ADR-0017

## Contexto

Los estados de historia hacen que una máquina recuerde dónde estaba. Dos momentos con los mismos estados activos pueden comportarse distinto por lo que se grabó antes, así que un grafo solo de estados activos no puede representarlos.

## Decisión

- Un nodo del grafo es la configuración activa más la historia grabada hasta ese momento, con el nombre `<configuración> @ <historia>=<estados grabados>`.
- La grabación y la restauración siguen a XState v5: al salir, la historia superficial guarda los hijos directos activos y la profunda los descendientes atómicos activos; al entrar, se entra a los estados grabados con sus ancestros; sin registro, se usa el `target` de la historia, si no el `initial` del padre, y si el padre es paralelo, todas sus regiones. `history: true` significa superficial, como en XState.
- Las propiedades y los caminos comparan la parte activa del nombre; el sufijo de historia no cambia lo que significa "el estado X está activo".
- La conformidad sigue cada ejecución registrada, agrupada por sesión del actor, a través del conjunto de nodos del modelo en los que podría estar la app. Primero se probó revisar cada paso por separado comparando solo nombres activos, y eso no detectó una implementación de historia rota a propósito; seguir las ejecuciones sí la detectó.

## Consecuencias

- Las máquinas con historia se analizan con precisión, a costa de más nodos.
- Los diagramas muestran el sufijo de historia; las trazas de las apps nunca lo contienen.

## Revisar cuando

La historia haga que máquinas comunes superen el límite del espacio de estados.
