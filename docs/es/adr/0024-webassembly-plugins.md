# ADR-0024: Los plugins WebAssembly corren en un intérprete solo con capacidades

> Versión en inglés (principal): [../../adr/0024-webassembly-plugins.md](../../adr/0024-webassembly-plugins.md)

- Estado: aceptado
- Fecha: 2026-12-10

## Contexto

Los plugins nativos se confinan con sandboxes del sistema operativo, que difieren por plataforma y no existen en Windows. WebAssembly con WASI ofrece un sandbox portable en el que un módulo solo puede usar lo que el host le entrega.

## Decisión

- Un plugin cuyo comando empieza con un archivo `.wasm` dentro del repositorio corre dentro del proceso en wasmi, un intérprete sin generación de código nativo, con WASI preview 1.
- El host abre de antemano el repositorio en `/repo` a través de un envoltorio que rechaza toda escritura, creación, truncado, agregado, borrado, renombrado, enlace y cambio de fechas; las rutas WASI no pueden escapar de un directorio abierto de antemano. No se entrega ningún otro directorio, ni variables de entorno, ni sockets. La entrada y la salida estándar son pipes en memoria que transportan el protocolo de plugins.
- La ejecución está acotada por combustible, derivado de `timeout_ms`, y por un límite de memoria; agotar el combustible es un error.
- La evidencia registra que el plugin corrió como WebAssembly. La configuración `isolation` de la política no aplica, porque el módulo no tiene autoridad ambiental que restringir.
- Se eligió wasmi frente a wasmtime por un árbol de dependencias y un costo de compilación menores; su soporte de WASI (wasi-common, cap-std) es Apache-2.0 con la excepción de LLVM, agregada a las licencias permitidas.

## Consecuencias

- Los plugins escritos en Rust, C, Go u otros lenguajes que compilan a `wasm32-wasip1` obtienen el mismo confinamiento en macOS, Linux y Windows.
- La interpretación es más lenta que el código nativo; los analizadores pesados pueden preferir plugins nativos con un sandbox del sistema operativo.
- Preview 1 no tiene modelo de componentes; el protocolo sigue siendo JSON por stdin y stdout.

## Revisar cuando

Los componentes de WASI preview 2 estén ampliamente soportados por las herramientas de verificación, o la velocidad del intérprete se vuelva el cuello de botella.

Revisado en [ADR-0027](0027-webassembly-components.md): los componentes corren en el intérprete Pulley de Wasmtime; los módulos se quedan en wasmi.
