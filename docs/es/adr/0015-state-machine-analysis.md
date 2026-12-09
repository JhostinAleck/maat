# ADR-0015: Analizar JSON de XState en Rust como una sobreaproximación

> Versión en inglés (principal): [../../adr/0015-state-machine-analysis.md](../../adr/0015-state-machine-analysis.md)

- Estado: aceptado
- Fecha: 2026-12-09

## Contexto

Los flujos de producto (checkout, pagos, onboarding) suelen diseñarse como statecharts. MAAT debería verificar propiedades de negocio de esos flujos y generar pruebas a partir de ellos, sin depender de un runtime de JavaScript en el núcleo (ADR-0002).

## Decisión

- El formato de entrada es la configuración JSON de máquinas de XState v5, leída directamente; MAAT no ejecuta XState.
- La resolución de targets sigue las reglas de `resolveTarget` de XState v5 (`#id`, `.child`, rutas de hermanos desde el padre).
- La máquina se aplana a un grafo de estados atómicos. Los guards se tratan como posiblemente verdaderos; el contexto, las acciones y los tiempos no se modelan. Estos supuestos se escriben en cada evidencia.
- Las propiedades (`forbidden`, `must_reach`, `must_pass_through`) se verifican con una búsqueda exhaustiva sobre ese grafo, y los fallos incluyen el contraejemplo más corto con sus guards.
- Las construcciones que aún no se analizan (estados paralelos y de historia, varios targets) hacen que el resultado sea `unknown`.
- El nivel de garantía es `static_analysis`.

## Consecuencias

- Que pasen las propiedades de seguridad (`forbidden`, `must_pass_through`) es correcto; los contraejemplos pueden ser espurios cuando dependen de guards, por eso se muestran los guards.
- Los statecharts con regiones paralelas no se pueden verificar hasta implementar la exploración del producto de estados.
- Los caminos de prueba dan cobertura de transiciones que un adaptador (Playwright, pruebas de API) puede reproducir.

## Revisar cuando

Se necesiten estados paralelos o haya que modelar la semántica de los guards (entonces considerar exportar a TLA+ para model checking acotado).
