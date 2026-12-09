# Máquinas de estado

> Versión en inglés (principal): [../STATE_MACHINES.md](../STATE_MACHINES.md)

**Estado: implementado en `maat-machines`.** Esquemas: `maat schema machine-report` y `maat schema test-paths`. Ver [ADR-0015](adr/0015-state-machine-analysis.md).

MAAT lee máquinas de estado en el **formato de configuración JSON de XState v5**, los mismos objetos que pasas a `createMachine` o diseñas en Stately, y las convierte en un grafo que se puede verificar y usar para generar pruebas. No ejecuta XState.

## Qué entiende MAAT

| Construcción | Tratamiento |
|---|---|
| Estados anidados (compuestos), `initial` | Se aplanan a estados atómicos; entrar a un estado compuesto sigue su `initial` |
| `on`, `always`, `after`, `invoke.onDone`, `invoke.onError`, `onDone` | Transiciones, con el nombre de su evento (`always`, `after:<delay>`, `invoke.done:<src>`, `invoke.error:<src>`, `done`) |
| Targets `"x"`, `".child"`, `"#id"`, `"#id.path"` | Se resuelven con las reglas de XState: hermano, hijo o id de estado |
| Transiciones en estados ancestros | Aplican a los descendientes; una transición sin guard en un hijo oculta a las de sus ancestros para el mismo evento |
| `guard` | Se registra en la transición y se trata como posiblemente verdadero |
| `type: "final"` | Terminal; nunca es un callejón sin salida |
| `type: "parallel"`, transiciones con varios targets, `reenter` | Se analizan como configuraciones: el conjunto de estados atómicos activos a la vez, con nombres como `editor.form.valid \| editor.upload.idle`. Un evento puede mover varias regiones; una transición entre regiones reinicia las demás; `onDone` se dispara cuando todas las regiones son finales ([ADR-0016](adr/0016-parallel-states-as-configurations.md)) |
| Estados de historia | Aún no se analizan: el resultado es `unknown`, nunca `passed` |

## Verificaciones

Siempre:

- todo target, `initial` y propiedad nombra un estado existente;
- todo estado es alcanzable desde el estado inicial;
- todo estado alcanzable que no es final tiene una salida.

Propiedades declaradas en la política:

```toml
[plugins.machines]
command = ["maat", "plugin", "exec", "machines"]

[rules."machines.order"]
plugin = "machines"
requirement = "mandatory"

[rules."machines.order".config]
machine = "machines/order.json"
forbidden = ["refunded_without_payment"]
must_reach = ["delivered", "cancelled"]
must_pass_through = [{ to = "shipped", via = "paid" }]
```

| Propiedad | Falla cuando |
|---|---|
| `forbidden` | Un estado listado (o cualquier estado dentro de él) es alcanzable |
| `must_reach` | Un estado listado no se puede alcanzar |
| `must_pass_through` | `to` es alcanzable sin entrar a `via` |

El nombre de un estado coincide consigo mismo y con todos los estados anidados en él (`payment` cubre `payment.failed`). Une nombres con `&` para exigir que varios estados estén activos a la vez; así se escriben los invariantes entre regiones paralelas: `forbidden = ["editor.form.submitting & editor.upload.uploading"]`.

Cada fallo trae un **contraejemplo**: la secuencia de eventos más corta desde el estado inicial, con los guards de los que depende, por ejemplo `CHECKOUT → payment.pending, invoke.done:charge → paid, SHIP [inStock] → shipped`.

## Qué significa que pase

El análisis es exhaustivo sobre el grafo, pero el grafo es una **sobreaproximación**: los guards pueden ser verdaderos o falsos, y el contexto, las acciones y los tiempos no se modelan. Estos supuestos quedan registrados en `scope.assumptions` de la evidencia. Consecuencias:

- Que `forbidden` y `must_pass_through` pasen es correcto: si no existe un camino en la sobreaproximación, tampoco existe en la máquina real.
- Un contraejemplo puede depender de un guard que en la práctica nunca es verdadero; por eso lista esos guards, para que una persona lo evalúe.
- Que `must_reach` pase solo muestra que existe un camino si los guards a lo largo de él lo permiten.

El nivel de garantía es `static_analysis`, no `proven`.

## Pruebas basadas en el modelo

`maat machine paths <archivo>` (y la tool MCP `maat_machine`) devuelve, para cada transición, la secuencia de eventos más corta desde el estado inicial que termina en ella. Reproducir cada secuencia contra la implementación real, por ejemplo con Playwright para flujos de UI, da cobertura de transiciones. Una prueba de propiedades comprueba que cada secuencia generada se puede reproducir sobre el grafo.

```bash
maat machine inspect machines/order.json
maat machine paths machines/order.json --format json
```

## En el mapa de features y en la UI

El ancla `anchors.machines` de una feature debe ser una máquina de estado estructuralmente válida, no solo JSON válido. En `maat ui`, cada feature muestra sus máquinas como un diagrama (estado inicial resaltado, estados finales con doble borde, estados con hallazgos en rojo y transiciones ejercidas por los caminos de prueba generados en verde), seguido de una tabla de transiciones con la cantidad de caminos de prueba que cubre cada una. Los mismos datos están disponibles en `/api/machine?path=<archivo>`.
