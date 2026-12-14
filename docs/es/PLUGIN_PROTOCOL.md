# Protocolo de plugins

> Versión en inglés (principal): [../PLUGIN_PROTOCOL.md](../PLUGIN_PROTOCOL.md)

**Estado: versión 1 implementada.** Esquemas: `maat schema verify-request` y `maat schema verify-response`.

## Transporte

Los plugins son **procesos externos** que intercambian un documento JSON en cada sentido por stdin y stdout ([ADR-0006](adr/0006-subprocess-plugins.md)). Los plugins propios se compilan dentro de `maat` y se ejecutan como `maat plugin exec <name>`, siempre como subproceso ([ADR-0012](adr/0012-bundled-plugins.md)).

Alternativas consideradas:

| Mecanismo | A favor | En contra |
|---|---|---|
| Subproceso + JSON (elegido) | Cualquier lenguaje; reutiliza herramientas existentes; simple | Costo de arranque por llamada; el aislamiento depende de los sandboxes del SO |
| JSON-RPC persistente | Sin costo de arranque; streaming | Ciclo de vida y concurrencia más complejos |
| WASM (component model) | Aislamiento real y permisos de grano fino | Pocas herramientas de verificación compilan a WASM; soportado como opción, ver abajo |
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

## Aislamiento

Cada plugin declara cómo se confina:

```toml
[plugins.lint]
command = ["tools/lint-plugin"]
isolation = "sandbox"
read = ["~/.config/lint"]
write = ["target/lint"]
network = false
```

| `isolation` | Significado |
|---|---|
| `sandbox` (por defecto) | Confinado; si la plataforma no puede confinarlo, el resultado es `error`. |
| `sandbox_if_available` | Confinado donde sea posible; si no, se ejecuta y la evidencia registra la suposición `the plugin ran without isolation`. |
| `none` | Sin confinar; la evidencia lo registra. Para plugins que ejecutan toolchains completas, como `command` y `conformance`. |

Dentro del sandbox, un plugin puede leer el repositorio, el binario `maat`, los directorios del sistema y las rutas de `read`; solo puede escribir en un directorio temporal privado, creado en cada ejecución y expuesto como `TMPDIR`, `TMP` y `TEMP`, y en las rutas de `write`; no puede usar la red salvo con `network = true`. El directorio home, `/Users` y `/Volumes` quedan ocultos salvo lo declarado. Las rutas relativas son relativas al repositorio y `~/` al directorio home. Las definiciones de plugins son inmutables entre capas y cambiar una es un debilitamiento de la política, así que relajar el aislamiento necesita aprobación.

| Plataforma | Mecanismo |
|---|---|
| macOS | `sandbox-exec` con un perfil generado; además oculta los demás procesos y niega los servicios Mach fuera del registro de logs, las notificaciones y las consultas de usuarios (incluidos el llavero y el portapapeles), la memoria compartida, el IPC de System V, los Apple events y las señales a otros procesos. |
| Linux | Landlock (ABI v4, kernel 6.7 o posterior) aplicado por `maat sandbox exec` antes de ejecutar el plugin; de `/proc` solo es visible el propio proceso del plugin. Sin `network`, un filtro seccomp permite después solo sockets Unix, así que UDP y los sockets raw también quedan cerrados. Un kernel que no puede aplicar alguno de los dos por completo cuenta como no disponible. |
| Windows | Un AppContainer iniciado por `maat sandbox exec` dentro de un job object: MAAT concede al contenedor lectura sobre el repositorio y las rutas `read` y escritura sobre el directorio temporal y las rutas `write`; el job mata el árbol de procesos cuando el plugin termina, lo limita a 128 procesos y deniega el portapapeles. El programa debe ser un `.exe`; los scripts se ejecutan a través de su intérprete, por ejemplo `cmd.exe /d /c script.cmd`. |

Límites: en Linux, las señales y los sockets Unix abstractos no se restringen antes de Landlock ABI v6; en macOS se permiten los semáforos POSIX. ([ADR-0021](adr/0021-plugin-isolation.md), [ADR-0028](adr/0028-native-isolation-on-every-platform.md))

## Plugins WebAssembly

Un plugin cuyo `command` empieza con un archivo `.wasm` dentro del repositorio corre dentro de MAAT, interpretado, en todas las plataformas. El archivo puede ser un módulo WASI preview 1 o un componente WASI preview 2; MAAT los distingue por la cabecera binaria:

```toml
[plugins.markdown]
command = ["plugins/markdown.wasm"]
timeout_ms = 30000
```

| Tipo | Compilado para | Runtime | Protocolo |
|---|---|---|---|
| Módulo | `wasm32-wasip1` | wasmi | `VerifyRequest` por stdin, `VerifyResponse` por stdout, como cualquier plugin |
| Componente | `wasm32-wasip2` | El intérprete Pulley de Wasmtime | La exportación `verify` del mundo de abajo |

Un componente implementa el mundo `maat:plugin/verifier` de [`crates/maat-wasm/wit/verifier.wit`](../../crates/maat-wasm/wit/verifier.wit):

```wit
package maat:plugin@1.0.0;

world verifier {
  export verify: func(request: string) -> result<string, string>;
}
```

`request` y la cadena `ok` son el `VerifyRequest` y el `VerifyResponse` en JSON, los mismos documentos que por stdin y stdout; un `err` es el motivo por el que el plugin no pudo verificar y se vuelve un resultado `error`. La versión del paquete sigue la versión del protocolo.

Ambos tipos reciben las mismas capacidades. Un plugin ve el repositorio en solo lectura en `/repo` (el `root` de la petición), y nada más: ni otros archivos, ni red, ni variables de entorno, ni escritura, borrado o renombrado. La ejecución está acotada por un combustible derivado de `timeout_ms` y por 512 MiB de memoria; quedarse sin combustible es un `error`. Un componente puede importar cualquier interfaz de WASI preview 2, pero los sockets y la resolución de nombres fallan y su salida estándar se descarta; su salida de error aparece en el mensaje cuando falla. La evidencia registra la suposición de que el plugin corrió como WebAssembly. `crates/maat-wasm-example` es un plugin escrito en Rust y compilado con `cargo build --target wasm32-wasip1`; `crates/maat-wasm-component-example` compila el mismo plugin como componente con `wit-bindgen` y `cargo build --target wasm32-wasip2`. Las pruebas de MAAT compilan ambos y demuestran que no pueden escribir, salir del repositorio, leer el entorno ni alcanzar la red ([ADR-0024](adr/0024-webassembly-plugins.md), [ADR-0027](adr/0027-webassembly-components.md)).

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

## El plugin smt

`maat plugin exec smt` ejecuta archivos SMT-LIB2 con un solver y exige que cada `(check-sat)` devuelva la respuesta esperada, registrando evidencia `proven`:

```toml
[plugins.smt]
command = ["maat", "plugin", "exec", "smt"]
isolation = "sandbox_if_available"

[rules."proofs.discount"]
plugin = "smt"
requirement = "mandatory"
config = { files = ["proofs"] }
```

| Clave | Significado |
|---|---|
| `files` | Archivos `.smt2` o directorios donde buscarlos recursivamente, relativos al repositorio. |
| `solver` | Comando del solver; se le agrega la ruta del archivo. Por defecto `["z3", "-smt2", "-model"]`. |
| `expect` | `unsat` (por defecto: la propiedad negada no tiene solución, así que se cumple) o `sat` (un escenario debe ser posible). |
| `timeout_ms` | Por archivo; por defecto 120 s. |

Un `sat` inesperado falla con el modelo del solver como contraejemplo. `unknown` hace que el resultado sea `unknown`; un error del solver, un comando no soportado, la ausencia de respuesta o una ruta fuera del repositorio lo hacen `error`. `examples/layered-app/proofs/discount.smt2` demuestra que un descuento de como máximo la mitad del subtotal nunca deja un total negativo; la rutina nocturna de MAAT lo verifica.

## Los plugins lean y alloy

`maat plugin exec lean` verifica demostraciones de Lean 4 y registra evidencia `proven`:

```toml
[rules."proofs.pricing"]
plugin = "lean"
requirement = "mandatory"
config = { files = ["proofs"] }
```

Usa `files` (archivos o directorios de Lean, cada uno verificado con `lean`) o `project` (un proyecto Lake, compilado con `lake build`). Los errores hacen fallar la regla, y también `sorry`, porque Lean acepta un enunciado con `sorry` sin demostración; MAAT lo detecta tanto en la salida de Lean como en el código fuente fuera de los comentarios, porque Lean ya cambió antes el texto de ese aviso. Un `axiom` de nivel superior también falla, porque asume lo que debería demostrar, salvo con `allow_axioms = true`.

`maat plugin exec alloy` ejecuta todos los comandos de modelos de Alloy 6 y registra evidencia `bounded_checked`, porque Alloy solo busca hasta el alcance de cada comando:

```toml
[rules."models.accounts"]
plugin = "alloy"
requirement = "recommended"
config = { files = ["models"], command = ["java", "-jar", "/opt/alloy/org.alloytools.alloy.dist.jar"] }
```

Un `check` no debe encontrar contraejemplos y un `run` debe encontrar una instancia (o ninguna, cuando el modelo dice `expect 0`). Un contraejemplo hace fallar la regla y se adjunta como la instancia que encontró Alloy. La CI de MAAT instala Lean (elan 4.5.0, Lean 4.36.0) y Alloy 6.2.0 fijados y verificados por sha256, y exige estas pruebas.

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
