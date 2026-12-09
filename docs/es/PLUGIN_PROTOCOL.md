# Protocolo de plugins

> Versión en inglés (principal): [../PLUGIN_PROTOCOL.md](../PLUGIN_PROTOCOL.md)

**Estado: versión 1 implementada.** Esquemas: `maat schema verify-request` y `maat schema verify-response`.

## Transporte

Los plugins son **procesos externos** que intercambian un documento JSON en cada sentido por stdin y stdout ([ADR-0006](adr/0006-subprocess-plugins.md)). Los plugins propios se compilan dentro de `maat` y se ejecutan como `maat plugin exec <name>`, siempre como subproceso ([ADR-0012](adr/0012-bundled-plugins.md)).

Alternativas consideradas:

| Mecanismo | A favor | En contra |
|---|---|---|
| Subproceso + JSON (elegido) | Cualquier lenguaje; reutiliza herramientas existentes; simple | Costo de arranque por llamada; el aislamiento queda en manos del SO |
| JSON-RPC persistente | Sin costo de arranque; streaming | Ciclo de vida y concurrencia más complejos |
| WASM (component model) | Aislamiento real y permisos de grano fino | Pocas herramientas de verificación compilan a WASM; ecosistema joven |
| Bibliotecas dinámicas | Rápidas | Sin aislamiento; ABI frágil |

## Declarar un plugin

```toml
[plugins.architecture]
command = ["maat", "plugin", "exec", "architecture"]
timeout_ms = 30000
```

Un comando que empieza con `maat` ejecuta el binario que se está ejecutando en ese momento. Un comando que contiene `/` o `\` es relativo a la raíz del repositorio. Cualquier otro se busca en el `PATH`.

## Ciclo de vida de una verificación

1. MAAT escribe un `VerifyRequest` en stdin: `protocol`, `rule`, `config` efectiva, `root` del repositorio y los globs `exclude` de las excepciones activas.
2. El plugin escribe un `VerifyResponse` en stdout: `protocol`, `version`, `engine` opcional, `outcome`, `assurance`, `scope` y `diagnostics`.
3. El motor envuelve la respuesta en un `Evidence`: agrega la referencia a la política, el verificador, el sujeto, el digest de entrada, los tiempos, el comando de reproducción y el id derivado del contenido. **Un plugin nunca construye la evidencia completa**, así que no puede mentir sobre el sujeto ni sobre la política.
4. Si la respuesta es inconsistente (por ejemplo `failed` sin un diagnóstico de error), el motor registra `error` y explica por qué.

## Garantías del host

- Entorno reducido a una lista base de variables de sistema que no son secretos (`PATH`, `HOME`, `TMPDIR`, `LANG`, `USERPROFILE`, `SYSTEMROOT`, `ProgramFiles`, `ProgramFiles(x86)`, `APPDATA` y similares; ver `BASE_ENV` en `crates/maat-engine/src/host.rs`), más las variables que un plugin declara en `env`, por ejemplo `env = ["CARGO_HOME"]`. Las toolchains necesitan las variables de sistema: sin ellas, el enlazado con MSVC falla en Windows.
- El directorio de trabajo es la raíz del repositorio.
- Timeout (60 s por defecto), tras el cual el proceso se termina.
- Stdout limitado a 16 MiB, stderr a 64 KiB.
- Un fallo al iniciar, un código de salida distinto de cero, JSON inválido, una discrepancia de protocolo o un timeout producen `outcome: error`, nunca `passed`.
- Las reglas se ejecutan en paralelo; los resultados se reportan en el orden de las reglas.

## Versionado

`protocol` es un entero, actualmente `1`. Los mensajes rechazan campos desconocidos, así que cualquier cambio en ellos es una nueva versión del protocolo.

## El plugin architecture

Configuración de `maat plugin exec architecture`:

| Clave | Significado |
|---|---|
| `layers` | Nombre de capa → glob o lista de globs (relativos al repositorio). Los archivos que no están en ninguna capa se ignoran. |
| `allow` | Capa → capas que puede importar. Las importaciones dentro de la misma capa siempre se permiten. |
| `deny_packages` | Capa → paquetes npm que no debe importar (`pg`, `@scope/pkg`). |
| `ignore_dynamic_imports` | Cuando es `false` (por defecto), un `import()` con un especificador calculado hace que el resultado sea `unknown`. |

Analiza archivos `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs` y `.cjs` con oxc, respeta `.gitignore` y verifica importaciones estáticas, reexportaciones e importaciones dinámicas literales. Los especificadores relativos se resuelven a archivos, incluidos `.js` → `.ts` y archivos `index`. Los archivos que no se pueden analizar hacen que el resultado sea `unknown`. Aún no soportado: `require()` y los alias de rutas de `tsconfig.json`.

## El plugin command

`maat plugin exec command` ejecuta un comando declarado, normalmente una suite de pruebas, y registra evidencia `tested`:

```toml
[plugins.command]
command = ["maat", "plugin", "exec", "command"]
timeout_ms = 1800000

[rules."tests.ui"]
plugin = "command"
requirement = "mandatory"
config = { run = ["pnpm", "test"], cwd = "ui", timeout_ms = 600000 }
```

| Clave | Significado |
|---|---|
| `run` | Programa y argumentos. No los interpreta una shell. En Windows, `PATHEXT` resuelve nombres como `pnpm` a `pnpm.cmd`. |
| `cwd` | Directorio de trabajo relativo a la raíz del repositorio; no puede salir del repositorio. |
| `timeout_ms` | Por defecto, 10 minutos. Mantén mayor el `timeout_ms` del propio plugin. |
| `env` | Variables literales para el comando, por ejemplo `env = { PROPTEST_CASES = "4096" }`. No pongas secretos aquí: los archivos de política se versionan. |

El comando recibe `MAAT_BIN`, la ruta del `maat` en ejecución, para que las pruebas puedan invocarlo. El plugin `conformance` ejecuta un comando de pruebas de la misma forma y compara con una máquina de estado las transiciones que registra; ver [STATE_MACHINES.md](STATE_MACHINES.md).

El código de salida 0 es `passed`; cualquier otro es `failed`, con las últimas 40 líneas de la salida en el diagnóstico. Un comando que no puede arrancar o que agota el tiempo es `error`. El comando corre con el entorno depurado del host, así que las herramientas deben estar disponibles en el `PATH`.
