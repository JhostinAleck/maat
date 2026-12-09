# ADR-0002: Rust para el núcleo y la CLI, TypeScript para la UI

> Versión en inglés (principal): [../../adr/0002-rust-core-typescript-ui.md](../../adr/0002-rust-core-typescript-ui.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

MAAT se ejecuta en cada commit y en CI, recorre y calcula hashes de repositorios, analiza código fuente para las reglas de arquitectura y, con el tiempo, debería alojar plugins aislados. También necesita una UI amigable para personas, un mapa de funcionalidades y vistas de máquinas de estados. Candidatos: Rust, Go, Python, TypeScript.

## Decisión

- Núcleo, CLI y servidor MCP en **Rust**, distribuidos como un único binario estático.
- UI en **TypeScript** (Vite + React), embebida en el binario.
- Plugins en cualquier lenguaje mediante el protocolo de subprocesos (ADR-0006).
- Las máquinas de estados usan el formato JSON de XState v5, se analizan en Rust y no se ejecuta XState en el núcleo.

## Consecuencias

- Arranque en milisegundos en los hooks; las bibliotecas de análisis y recorrido más rápidas disponibles (oxc, tree-sitter, `ignore`, blake3); wasmtime disponible para futuros plugins WASM.
- El `match` exhaustivo sobre enums hace que el manejo fail-closed sea una garantía del compilador.
- Iteración más lenta que con Go o TypeScript; se mitiga manteniendo el núcleo pequeño, evitando async y lifetimes innecesarios y delegando el trabajo no crítico a plugins.
- Dos lenguajes; la divergencia de contratos se evita con el ADR-0005.

## Revisar cuando

La velocidad de iteración se convierta en el principal cuello de botella y el rendimiento en ejecución deje de importar.
