# ADR-0020: Debilitar la verificación exige la misma aprobación que debilitar la política

> Versión en inglés (principal): [../../adr/0020-protected-verification.md](../../adr/0020-protected-verification.md)

- Estado: aceptado
- Fecha: 2026-12-10

## Contexto

Las reglas bloqueadas y la detección de debilitamiento impiden que un agente rebaje la política, pero la política solo dice qué verificaciones se ejecutan. Un agente que no puede cambiar la regla todavía puede borrar una aserción, marcar una prueba como omitida, regenerar un archivo dorado o relajar la configuración del ejecutor de pruebas, y entonces el gate permitiría un cambio que no es correcto.

## Decisión

- La política declara rutas `[[protected]]` con un motivo y un modo. Con `changes = "weakening"`, un cambio necesita aprobación cuando quita más declaraciones de prueba o aserciones de las que agrega, o cuando agrega un marcador de omisión o de foco. Con `changes = "any"`, cualquier modificación, borrado o movimiento de un archivo existente necesita aprobación. Agregar archivos nunca la necesita.
- Con `--base`, el gate compara el código con la base de merge de la revisión base y reporta cada cambio protegido. Cada uno agrega un motivo a `require_approval`.
- Las protecciones que se aplican son la unión de las de la base y las del head, así que quitar una protección y debilitar una prueba en el mismo cambio no sirve para escapar. Quitar o relajar una protección es en sí un debilitamiento de la política.
- Un flag aparte, `--verification-changes-approved`, que la CI activa a partir de la etiqueta `maat:verification-approved`, registra la aprobación. Una aprobación de política no cubre las pruebas, y el servidor MCP no expone ninguno de los dos flags.
- La detección se basa en líneas y no depende del lenguaje: las declaraciones de prueba, las aserciones y los marcadores de omisión se reconocen por sus formas comunes en Rust, TypeScript, Python, Go y Java. Los conteos se suman sobre todos los archivos de una protección, así que mover pruebas entre archivos protegidos no es un debilitamiento. Los marcadores dentro de literales de string se ignoran.

## Consecuencias

- Cambiar un valor esperado sin quitar la aserción no se detectaba en el modo `weakening` hasta [ADR-0026](0026-expected-value-changes.md). Los archivos donde cualquier edición importa, como fixtures, datos dorados y configuración de verificadores, usan `changes = "any"`.
- Las refactorizaciones legítimas que borran pruebas necesitan un revisor, que es justamente la intención.
- Los hooks locales no comparan contra una base; la protección se aplica donde el gate cuenta, en la CI.

## Revisar cuando

Los conteos por líneas produzcan falsos positivos frecuentes, o un verificador pueda informar qué pruebas se ejecutaron para que MAAT compare inventarios de pruebas en lugar de líneas del diff.
