# ADR-0027: Los componentes WebAssembly corren en el intérprete Pulley de Wasmtime

> Versión en inglés (principal): [../../adr/0027-webassembly-components.md](../../adr/0027-webassembly-components.md)

- Estado: aceptado
- Fecha: 2026-12-14

## Contexto

[ADR-0024](0024-webassembly-plugins.md) corre módulos WASI preview 1 en wasmi y pedía revisarlo cuando los componentes de preview 2 estuvieran ampliamente soportados. Ya lo están: Rust publica `wasm32-wasip2` como objetivo de nivel 2 que enlaza componentes directamente, y otras cadenas de herramientas lo usan. Un componente además declara en WIT exactamente qué exporta e importa, lo que da a los plugins un punto de entrada tipado en lugar de una convención de proceso.

wasmi 2.0 no implementa el modelo de componentes. Las capas de terceros sobre él (`wasm_component_layer`, `waclay`) ofrecen el ABI canónico pero no WASI preview 2, tienen uno o dos mantenedores y pocos usuarios. Wasmtime implementa ambos y es la implementación de referencia de WASI.

## Decisión

- Un `.wasm` de plugin cuya cabecera es la de un componente (`\0asm` con capa 1) corre en Wasmtime 51 con WASI preview 2 (`wasmtime-wasi`); un módulo preview 1 sigue corriendo en wasmi, sin cambios.
- Wasmtime se configura para su intérprete Pulley: Cranelift compila el componente a bytecode de Pulley, nunca a código nativo, así que, como con wasmi, MAAT no mapea memoria ejecutable para los plugins y se comporta igual en todas las plataformas.
- Los componentes implementan el mundo `maat:plugin/verifier@1.0.0` de `crates/maat-wasm/wit/verifier.wit`: `verify(request: string) -> result<string, string>`. Las cadenas son el `VerifyRequest` y el `VerifyResponse` del protocolo en JSON, de modo que el protocolo mantiene una sola definición (sus esquemas y su versión) para todos los transportes; un `err` se registra como resultado `error` con su motivo. La versión del paquete sigue la versión del protocolo.
- Las capacidades son las mismas que para los módulos: el repositorio abierto de antemano en `/repo` con los permisos de solo lectura de directorios y archivos de Wasmtime, TCP, UDP y resolución de nombres deshabilitados, sin variables de entorno, stdin cerrado, stdout descartado y stderr capturado (64 KiB) para los mensajes de error. Se proveen relojes y números aleatorios, como en preview 1. El componente puede importar cualquier interfaz de WASI preview 2; lo que no puede hacer lo impone el host, no el rechazo de importaciones, porque la biblioteca estándar de Rust importa sockets aunque el plugin no los use.
- Los límites son los mismos: combustible derivado de `timeout_ms`, 512 MiB de memoria y una respuesta de 16 MiB; quedarse sin combustible es un `error`. La evidencia registra la misma suposición de WebAssembly.
- Wasmtime y `wasmtime-wasi` son Apache-2.0 con la excepción de LLVM, ya permitida. Sus scripts de compilación compilan C para el objetivo, así que `cargo xtask ci` revisa los otros objetivos con `--cfg maat_cross_check`, que deja fuera a Wasmtime; cada runner de CI revisa y prueba su propia plataforma por completo.
- `crates/maat-wasm-component-example` compila el plugin de ejemplo como componente con `wit-bindgen` y `cargo build --target wasm32-wasip2`, agregado a los objetivos de la toolchain fijada; no hace falta ninguna otra herramienta.

## Consecuencias

- Quien escribe plugins puede apuntar a `wasm32-wasip2` y obtener un punto de entrada tipado; los módulos escritos para ADR-0024 siguen funcionando.
- MAAT lleva dos runtimes de WebAssembly. El binario de release crece unos 11 MB (de 8,8 MB a 20 MB en macOS arm64), sobre todo por Cranelift, y una compilación limpia tarda más.
- Cada ejecución compila el componente a bytecode de Pulley antes de correrlo; para el ejemplo (300 KB) una verificación tarda unos 0,25 s en un build de release, frente a 0,05 s del mismo plugin como módulo.
- Wasmtime publica versiones mensuales y avisos de seguridad; `cargo deny` los reporta en cada CI.

## Revisar cuando

wasmi implemente el modelo de componentes, para que baste un runtime; o los módulos preview 1 sean tan raros que convenga correrlos con el adaptador preview 1 de `wasmtime-wasi` y quitar wasmi; o WASI 0.3 haga que valga la pena soportar plugins asíncronos.
