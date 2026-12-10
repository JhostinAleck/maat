# Bucle exterior

> Versión en inglés (principal): [../OUTER_LOOP.md](../OUTER_LOOP.md)

**Estado: implementado en `maat-routines` y `maat-engine`.** Esquemas: `maat schema ledger`, `maat schema remediation-task`, `maat schema routine-report`. Ver [ADR-0019](adr/0019-outer-loop.md).

El bucle interior (reglas, gates y evidencia) decide si un cambio puede integrarse. El bucle exterior ejecuta de forma programada las verificaciones demasiado lentas o amplias para cada merge (fuzzing, pruebas de propiedades con miles de casos, ejecuciones de conformidad), recuerda lo que encuentran y dirige cada hallazgo a un agente o a una persona. Nunca se salta un gate: todo lo que produzca un agente tiene que pasar por los mismos gates.

## Rutinas

```toml
[routines.nightly]
rules = ["fuzz.properties", "fuzz.xstate-differential", "conformance.order-demo"]
max_attempts = 3
cooldown_minutes = 720
dispatch = ["my-agent", "--task-from-stdin"]
escalate = ["notify-maintainers"]
```

`maat routine run nightly` ejecuta las reglas sobre el código actual, con evidencia nueva, y actualiza el registro de hallazgos. Agrega `--dispatch` para actuar sobre los hallazgos. El código de salida `0` significa que la rutina no tiene hallazgos abiertos ni escalados.

## Registro de hallazgos

Se guarda en `.maat/ledger/findings.json` (ignorado por git), o donde apunte `MAAT_LEDGER`, que es como la CI lo conserva entre ejecuciones.

- Un hallazgo se identifica por una **huella estable** de su regla, su tipo y sus diagnósticos de error, así el mismo fallo se reconoce entre ejecuciones y commits sin importar el momento.
- Registra las ocurrencias, la primera y la última vez que se vio, la evidencia más reciente, los diagnósticos (incluidos los contraejemplos) y cómo reproducirlo.
- Un hallazgo **solo se marca como resuelto cuando una ejecución posterior de una rutina que evalúa su regla deja de reproducirlo.** Nada más puede cerrarlo: ni un agente, ni un despacho, ni un escalamiento. Si vuelve a aparecer, se reabre.

## Despacho y escalamiento

Con `--dispatch`, para cada hallazgo abierto de la rutina:

| Situación | Acción |
|---|---|
| El verificador falló o no llegó a una conclusión | Escalar a una persona; los agentes no pueden arreglar herramientas o infraestructura que faltan |
| Menos de `max_attempts` intentos y ya pasó el tiempo de espera | Despachar a un agente |
| Se alcanzó `max_attempts` | Escalar a una persona |

El despacho y el escalamiento ejecutan el comando configurado con una tarea de remediación en JSON por stdin: el hallazgo, cómo reproducirlo, la rama en la que trabajar (`maat/fix-<huella>`), el comando de gate que debe pasar e instrucciones que prohíben editar políticas. Sin un comando `dispatch`, los hallazgos quedan abiertos y no cuentan como intentos; sin un comando `escalate`, el escalamiento solo cambia el estado. Estos comandos corren con el entorno completo de MAAT, porque los agentes suelen necesitar credenciales; vienen de la política, igual que los comandos de los plugins.

Los agentes también pueden tomar trabajo mediante la tool MCP `maat_findings`, que devuelve los hallazgos abiertos como tareas de remediación y no tiene forma de cerrarlos.

## Programación

### En una máquina propia

`scripts/routines/nightly.sh` está pensado para gastar lo mínimo:

- actualiza un worktree aparte de `origin/main`, así que tu copia de trabajo y sus compilaciones no se tocan, y usa su propio `CARGO_TARGET_DIR`, así que las compilaciones son incrementales y nunca compiten con las de desarrollo;
- ejecuta `maat routine run nightly --dispatch --skip-if-unchanged`: si `main` no se movió desde la última ejecución verificada, las verificaciones se saltan y solo avanzan los despachos y escalamientos pendientes;
- termina sin hacer nada si una ruta que necesita está en un volumen que no está montado;
- los domingos ejecuta además la rutina `weekly` (mutation testing), que tarda decenas de minutos y también se salta si `main` no se movió desde su última ejecución.

Un agente de launchd lo ejecuta una vez al día con prioridad baja (`ProcessType` `Background`, `LowPriorityIO`, `Nice`), con las rutas propias de la máquina en el entorno del agente y no en el repositorio.

### Auditoría de la rama

La rutina nocturna incluye `audit.main-gated` (`scripts/routines/audit-main.mjs`): el commit más reciente de `main` con más de dos horas debe tener una ejecución exitosa del workflow `ci`. Las ejecuciones canceladas porque un push posterior las reemplazó no cuentan en su contra. Un push que se saltó o no pasó el gate de merge se convierte en un hallazgo, lo que importa cuando el host del repositorio no puede exigir el check antes del merge.

### Gesso

`scripts/routines/gesso-dispatch.mjs` convierte las tareas en misiones de Gesso: una misión por hallazgo, creada en el primer despacho; los intentos siguientes, el escalamiento y la resolución se registran en esa misma misión mediante `GESSO_MISSION`. Cuando una ejecución deja de reproducir un hallazgo ya despachado, el comando de despacho recibe una única tarea `resolved`. Siempre ejecuta `gesso` desde su propio directorio y sin `GESSO_SESSION`, porque de lo contrario Gesso asocia las llamadas de la CLI a cualquier sesión de agente activa cuyo directorio coincida.

### En GitHub Actions


`.github/workflows/routines.yml` ejecuta una rutina a demanda en GitHub Actions, conserva el registro en la caché de Actions entre ejecuciones y sube el reporte y el registro como artefactos. No tiene programación hasta que se le agregue una. En una máquina propia, cualquier programador de tareas puede ejecutar `maat routine run nightly --dispatch` en el repositorio.

## La rutina del propio MAAT

`nightly` ejecuta las pruebas de propiedades de los crates puros con 4,096 casos cada una, la prueba diferencial contra XState real con 3,000 ejecuciones aleatorias y la demo de conformidad con Playwright. Despacha y escala a Gesso con dos intentos, separados por 24 horas.
