# Hoja de ruta

> Versión en inglés (principal): [../ROADMAP.md](../ROADMAP.md)

Cada iteración debe dejar `cargo xtask ci` en verde y algo demostrable de extremo a extremo.

## 0. Fundamentos (hecho)

- Workspace de Rust con lints estrictos, toolchain fijada y reglas de dependencia entre crates.
- Dominio: identificadores, `Outcome`, `Assurance`, `Evidence` con invariantes.
- Gate puro y fail-closed verificado con propiedades.
- JSON Schemas generados y tipos de TypeScript derivados, con verificación de deriva.
- UI mínima que muestra una decisión, en inglés y español.
- CI en Linux y Windows; macOS cubierto en local.

## 1. MVP vertical (hecho)

1. `maat init` crea `.maat/maat.toml` e ignora el almacén de evidencia.
2. Configuración TOML validada por tipos estrictos y un esquema publicado.
3. Resolución de políticas a través de capas `extends`, con reglas bloqueadas y excepciones que vencen.
4. Host de plugins por subproceso con entorno limpiado, timeouts y límites de salida.
5. Plugin architecture para límites de importación JS/TS usando oxc.
6. Hooks `commit.before` y `merge.before`, y `maat hook install`.
7. Almacén local de evidencia con integridad por hash de contenido.
8. Detección de debilitamiento de políticas → `require_approval`.
9. `maat check --format json` le da al agente qué falló, dónde, por qué aplica, dónde se define la regla y cómo reproducirlo.
10. Repositorio de ejemplo con una violación deliberada, y pruebas de extremo a extremo de todo el ciclo: bloquear → corregir → permitir, además de intentos de rebajar una regla bloqueada, debilitar una política, romper un plugin y falsificar evidencia.
11. MAAT verifica las capas de su propia UI en su CI con `--fresh`.

12. `maat check --format sarif` emite SARIF 2.1.0, validado en las pruebas contra el esquema oficial de OASIS.
13. `maat explain <rule>` le dice a un agente de dónde viene una regla, dónde aplica y su último resultado.

## 2. Mapa de features y UI (hecho)

- Hecho: `.maat/features/*.toml` con anclas verificables (archivos, pruebas, texto, máquinas, dependencias y reglas), el plugin `features`, `maat feature list` y `maat feature inspect`, y el mapa de features del propio MAAT. Ver [FEATURE_MAP.md](FEATURE_MAP.md).
- Hecho: el plugin `command` ejecuta suites de pruebas y registra evidencia `tested`. Las features del propio MAAT quedan `verified` gracias a sus pruebas de Rust y de la UI.
- Hecho: `maat ui`, un servidor de solo lectura en 127.0.0.1 con la UI embebida en el binario: mapa de features, detalle de cada feature con los diagnósticos de las reglas que fallan y estado del gate, en inglés y español.
- Hecho: `maat mcp`, un servidor MCP de doble era (2026-07-28, y 2025-11-25 y anteriores) con tools para reglas, features, verificaciones y gates, probado contra los esquemas oficiales. Ver [MCP.md](MCP.md).

## 3. Máquinas de estado (hecho)

- Hecho: análisis de JSON de XState v5 con verificaciones estructurales, propiedades `forbidden`, `must_reach` y `must_pass_through` con contraejemplos, caminos de prueba que cubren cada transición, el plugin `machines`, `maat machine`, la tool MCP `maat_machine` y la validación de máquinas en las anclas de features. Ver [STATE_MACHINES.md](STATE_MACHINES.md).
- Hecho: vista de diagrama en `maat ui` con las transiciones cubiertas por los caminos de prueba generados.
- Hecho: estados paralelos analizados como configuraciones, con invariantes `&` entre regiones.
- Hecho: `@maat/playwright` (inspector de XState, fixture de trazas y `replayPaths`) y el plugin `conformance`, que compara las transiciones registradas con el modelo y exige cobertura de transiciones; una prueba diferencial contra XState real.
- Hecho: estados de historia superficial y profunda, con la conformidad verificada a lo largo de ejecuciones completas para respetar la historia grabada.

Alcance original:

- Formato JSON de XState v5.
- Validación estática: estados inalcanzables, estados prohibidos alcanzables, callejones sin salida.
- Generación de rutas para pruebas basadas en modelos; un plugin de Playwright que las ejecute.
- Vista de diagrama con cobertura de transiciones.

## 4. Bucle exterior (hecho)

- Rutinas en la política, un registro de hallazgos con huellas estables que solo se cierra cuando el fallo deja de reproducirse, despacho a agentes con presupuesto, escalamiento a personas, la tool MCP `maat_findings` y un workflow manual de GitHub. La rutina `nightly` del propio MAAT hace fuzzing de sus crates puros y de la prueba diferencial contra XState. Ver [OUTER_LOOP.md](OUTER_LOOP.md).

Alcance original:

Solo después de que las iteraciones 1–3 bloqueen de forma confiable los cambios malos: rutinas programadas que ejecutan verificadores y fuzzers de manera continua, almacenan contraejemplos y abren PRs de corrección mediante agentes, con cada PR pasando los mismos gates.

## 5. Endurecimiento (hecho)

- `cargo deny check` en cada CI: vulnerabilidades, licencias y orígenes.
- Mutation testing con `cargo mutants` sobre los crates del núcleo, ejecutado cada semana como rutina; se atrapan todos los mutantes viables.
- Un corpus dorado de trazas reales de XState que las pruebas de Rust reproducen en ambas direcciones; encontró y corrigió eventos externos aceptados en configuraciones transitorias.
- Las rutinas nocturna y semanal corren en una máquina propia con prioridad de fondo, se saltan el código sin cambios y convierten los hallazgos en misiones de Gesso, a las que se avisa cuando el hallazgo se resuelve.

## 6. Verificación protegida (hecho)

- Rutas `[[protected]]`: debilitar pruebas, aserciones, fixtures o la configuración de los verificadores requiere una aprobación distinta de la de política, también aplicada al propio MAAT ([ADR-0020](adr/0020-protected-verification.md)).

## 7. Aislamiento de plugins (hecho)

- Los plugins corren confinados por defecto (`sandbox-exec` en macOS, Landlock en Linux): sin directorio home, sin otros procesos, sin red y escribiendo solo en un directorio temporal privado; correr sin aislamiento es una decisión visible de la política que queda registrada en la evidencia ([ADR-0021](adr/0021-plugin-isolation.md)).

## 8. Paquetes de políticas compartidos (hecho)

- `extends` acepta paquetes de otros repositorios git fijados por commit y sha256, cacheados y verificados en cada carga; `maat policy pin` escribe la entrada ([ADR-0022](adr/0022-pinned-policy-packages.md)).

## 9. Builds reproducibles (hecho)

- `cargo xtask release` compila con rutas reasignadas e imprime el sha256; `cargo xtask repro` demuestra que dos compilaciones desde rutas distintas son idénticas, cada semana en el Mac mini y en el workflow `reproducible` ([ADR-0023](adr/0023-reproducible-builds.md)).

## 10. Verificación formal, en ejecución e interactiva (hecho)

- TLA+: `maat machine export` escribe un módulo y una configuración de TLC; la CI exige que TLC encuentre exactamente los estados de MAAT y atrape los prohibidos.
- Z3: el plugin `smt` demuestra propiedades SMT-LIB2 y reporta el modelo del solver como contraejemplo.
- OpenTelemetry: `spanSink` registra las transiciones como eventos de spans, y el plugin `conformance` verifica exportaciones OTLP/JSON contra el modelo con evidencia `runtime_observed`.
- Edición en la UI: `maat ui --edit` cambia el nivel de las reglas y agrega excepciones con una vista previa de los debilitamientos, detrás de un token por sesión.
- Plugins WebAssembly: corren en wasmi con WASI, con el repositorio en solo lectura y nada más, en todas las plataformas ([ADR-0024](adr/0024-webassembly-plugins.md)).

## 11. Evidencia firmada (hecho)

- `maat key generate`, firmas Ed25519 sobre la evidencia y `[signing]` en la política, para que los gates acepten evidencia producida en una máquina de confianza sin recalcularla ([ADR-0025](adr/0025-signed-evidence.md)).

## 12. Lean y Alloy (hecho)

- El plugin `lean` verifica demostraciones y rechaza `sorry` y los axiomas no intencionados; el plugin `alloy` verifica modelos dentro de su alcance y adjunta los contraejemplos. Ambos corren contra las herramientas reales en la CI.

## 13. Valores esperados (hecho)

- En el modo `weakening`, cambiar los valores literales que compara una aserción, también en su propia línea dentro de una aserción de varias líneas o de un snapshot en línea, o cambiar un archivo de snapshot grabado, requiere `maat:verification-approved`; renombrar, reformatear o mover aserciones no ([ADR-0026](adr/0026-expected-value-changes.md)).

## 14. Componentes WebAssembly (hecho)

- Los plugins pueden ser componentes WASI preview 2 del mundo WIT `maat:plugin/verifier`, compilados para `wasm32-wasip2`; corren en el intérprete Pulley de Wasmtime con el mismo repositorio en solo lectura, sin red y con los mismos límites que los módulos preview 1, que se quedan en wasmi ([ADR-0027](adr/0027-webassembly-components.md)).

## 15. Aislamiento de plugins nativos en todas las plataformas (hecho)

- Los plugins en Windows corren en un AppContainer dentro de un job object; en Linux un filtro seccomp deja a los plugins sin acceso a la red solo con sockets Unix, lo que cierra UDP; en macOS el perfil deniega los servicios Mach fuera de una lista corta, la memoria compartida, el IPC de System V, los Apple events y las señales a otros procesos ([ADR-0028](adr/0028-native-isolation-on-every-platform.md)).
