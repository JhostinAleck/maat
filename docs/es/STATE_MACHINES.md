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
| `always` u `onDone` sin guard | La configuración es transitoria: XState sale de ella en el mismo macropaso, así que no acepta eventos externos |
| Varias transiciones para un evento cuyas salidas se solapan | Se resuelven como en XState y SCXML: gana la del estado más profundo y, si no, la primera en orden de documento |
| `guard` | Se registra en la transición y se trata como posiblemente verdadero |
| `type: "final"` | Terminal; nunca es un callejón sin salida |
| `type: "parallel"`, transiciones con varios targets, `reenter` | Se analizan como configuraciones: el conjunto de estados atómicos activos a la vez, con nombres como `editor.form.valid \| editor.upload.idle`. Un evento puede mover varias regiones; una transición entre regiones reinicia las demás; `onDone` se dispara cuando todas las regiones son finales ([ADR-0016](adr/0016-parallel-states-as-configurations.md)) |
| Estados de historia (`type: "history"`, `history: "shallow"` o `"deep"`, `target` opcional) | Se graban al salir exactamente como en XState (superficial: hijos activos; profunda: descendientes atómicos activos) y se restauran al entrar; sin registro, se usa el `target` de la historia, el `initial` del padre o todas las regiones de un padre paralelo. Como el registro cambia el comportamiento futuro, forma parte del nodo: `paused @ playing.hist=playing.fast` ([ADR-0018](adr/0018-history-as-recorded-memory.md)) |
| Espacios de más de 10,000 configuraciones o 512 elecciones simultáneas | No se analizan: el resultado es `unknown`, nunca `passed` |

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

## Model checking con TLA+

`maat machine export machines/order.json --out tla --forbidden shipped` escribe `Maat_order.tla` y `Maat_order.cfg`: las configuraciones que encontró MAAT como valores de `state`, un `Step` por transición, los estados finales que se quedan quietos, `Allowed` como invariante construido a partir de los patrones `forbidden`, y la verificación de deadlocks para los callejones sin salida. Luego `java -cp tla2tools.jar tlc2.TLC -config Maat_order.cfg Maat_order.tla` verifica el mismo grafo de forma independiente. Los guards son no deterministas, igual que en MAAT. La CI de MAAT ejecuta TLC 1.7.4 sobre cada fixture y exige que encuentre exactamente tantos estados distintos como MAAT y que reporte un `Allowed` violado cuando un estado alcanzable está prohibido. La alcanzabilidad (`must_reach`) sigue siendo una verificación de MAAT, porque pregunta si existe algún camino y no qué se cumple en todos.

## En el mapa de features y en la UI

El ancla `anchors.machines` de una feature debe ser una máquina de estado estructuralmente válida, no solo JSON válido. En `maat ui`, cada feature muestra sus máquinas como un diagrama (estado inicial resaltado, estados finales con doble borde, estados con hallazgos en rojo y transiciones ejercidas por los caminos de prueba generados en verde), seguido de una tabla de transiciones con la cantidad de caminos de prueba que cubre cada una. Los mismos datos están disponibles en `/api/machine?path=<archivo>`.

## Conformidad con la app en ejecución

Un modelo solo sirve si la implementación lo sigue. El paquete `@maat/playwright` (en `packages/maat-playwright`) y el plugin `conformance` cierran el ciclo:

1. La app pasa `maatInspector()` a XState: `createActor(machine, { inspect: maatInspector() })`. Cada transición real queda registrada con los nombres de configuración de MAAT.
2. `replayPaths()` convierte `maat machine paths` en una prueba de Playwright por transición; solo hay que asociar cada evento con una acción del usuario.
3. El fixture de `@maat/playwright/fixture` escribe las transiciones registradas en cada prueba en `MAAT_TRACE_DIR`.
4. El plugin `conformance` ejecuta las pruebas con un directorio de trazas nuevo, sigue cada ejecución registrada a través del modelo (llevando todos los nodos del modelo en los que podría estar la app, incluida la historia grabada), rechaza cualquier transición que ninguno de esos nodos permita (los eventos internos de XState como `xstate.done.actor.*` se traducen a `invoke.done:*`; las transiciones `always` y `done` se permiten dentro de un mismo paso) y mide la cobertura de transiciones.

```toml
[plugins.conformance]
command = ["maat", "plugin", "exec", "conformance"]

[rules."conformance.checkout"]
plugin = "conformance"
requirement = "mandatory"
config = { machine = "machines/checkout.json", run = ["pnpm", "exec", "playwright", "test"], cwd = "web", min_coverage = 1.0 }
```

| Resultado | Cuándo |
|---|---|
| `failed` | Las pruebas fallan, la app hace una transición que el modelo no permite o la cobertura queda por debajo de `min_coverage` |
| `unknown` | Las pruebas no registraron transiciones de la máquina (el inspector o el fixture no están conectados) |
| `passed` | Toda transición observada está en el modelo y la cobertura cumple el mínimo |

El nivel de garantía es `tested`. La CI del propio MAAT ejecuta esta cadena sobre una app de demostración con XState real y Chromium al 100% de cobertura, y una prueba diferencial ejecuta actores reales de XState con eventos y guards aleatorios para comprobar que el modelo de MAAT permite cada transición que XState realmente hace.

El crate de Rust no depende de Node para esta garantía: `crates/maat-machines/tests/fixtures/xstate-golden.json` guarda miles de trazas grabadas con XState real, y una prueba en Rust las reproduce en ambas direcciones. Cada paso que dio XState debe estar permitido por el modelo de MAAT, y cada transición del modelo de MAAT debe aparecer en alguna traza real. Las pruebas del paquete fallan si el corpus queda desactualizado; se regenera con `MAAT_UPDATE_GOLDEN=1 pnpm test` en `packages/maat-playwright`. Las trazas registran cada evento enviado, incluidos los que XState ignora, así que también se atrapa un movimiento que MAAT forzaría y XState no hace. Este corpus encontró dos bugs semánticos: MAAT aceptaba eventos externos en configuraciones transitorias, y trataba las transiciones en conflicto como una elección libre, cuando XState, igual que SCXML, prefiere la transición cuyo origen es más profundo y, si no, la primera en orden de documento.

## Conformidad en producción

Las pruebas muestran lo que ejercitó una suite; la telemetría muestra lo que hicieron los usuarios. Registra las transiciones como eventos de spans de OpenTelemetry y verifica los spans exportados contra el modelo:

```ts
import { trace } from "@opentelemetry/api";
import { maatInspector, spanSink } from "@maat/playwright/trace";

createActor(orderMachine, { inspect: maatInspector(spanSink(() => trace.getActiveSpan())) });
```

```toml
[rules."conformance.production"]
plugin = "conformance"
requirement = "recommended"
config = { machine = "src/order.json", otlp = ["telemetry/"] }
```

Cada transición se convierte en un evento `maat.transition` con `maat.machine`, `maat.from`, `maat.event`, `maat.to` y `maat.session`. `otlp` nombra archivos OTLP/JSON, o directorios de archivos `.json` y `.jsonl`, como los que escribe el exportador de archivos del OpenTelemetry Collector. Las ejecuciones se agrupan por sesión (o por trace id) y se ordenan por tiempo, y luego se siguen a través del modelo igual que las ejecuciones grabadas en pruebas. Una divergencia hace fallar la regla; sin transiciones el resultado es `unknown`; el nivel de garantía de la evidencia es `runtime_observed`. Las pruebas de MAAT producen el OTLP/JSON con el propio SDK de OpenTelemetry. Una regla usa `run` u `otlp`, nunca ambos.

