# ADR-0026: Cambiar lo que espera una aserción exige aprobación de verificación

> Versión en inglés (principal): [../../adr/0026-expected-value-changes.md](../../adr/0026-expected-value-changes.md)

- Estado: aceptado
- Fecha: 2026-12-14

## Contexto

[ADR-0020](0020-protected-verification.md) cuenta declaraciones de prueba, aserciones y marcadores de omisión en el modo `weakening`. Un agente que conserva todas las aserciones pero edita el valor que comparan, `assert_eq!(total, 3)` por `assert_eq!(total, 4)` o un snapshot grabado, pasa el conteo sin cambios. Ese era el único hueco que declaraba T2.

## Decisión

- En el modo `weakening`, el gate también reporta `expected_changed` cuando una línea cambiada pertenece a una aserción y cambian los valores literales de esa aserción: strings, números y las palabras clave `true`, `false`, `null`, `None`, `True`, `False`, `nil`, `undefined`, `NaN` e `Infinity`. El reporte lista los valores que desaparecieron y los que tomaron su lugar.
- Una línea pertenece a una aserción cuando es ella misma una línea de aserción, o cuando una línea de aserción anterior todavía tiene abierto un paréntesis o llave que la encierra, así que un valor esperado en su propia línea dentro de un `assert_eq!(…)` de varias líneas, un `expect(…).toEqual({…})` o un snapshot en línea queda cubierto. Las líneas dentro de una llamada abierta que no es una aserción, como la preparación de la prueba, son entradas y no se reportan.
- El gate lee el diff con el contexto de función de git, así que la aserción que encierra el cambio es visible aunque solo cambie una línea. Los valores se comparan por bloque contiguo de líneas cambiadas, y las líneas movidas sin cambios a cualquier parte de una protección se cancelan primero, así que mover una aserción no es un cambio.
- Renombrar, reformatear o partir una aserción en varias líneas conserva sus literales y no necesita aprobación. Borrar una aserción completa ya es `assertions_removed` y no se reporta dos veces. Quitar un valor de una lista esperada es un cambio.
- Los archivos de snapshot (`*.snap`, `*.ambr` y archivos bajo `__snapshots__/`) dentro de una protección `weakening` reportan `snapshot_changed` cuando se quita una línea o se borra el archivo. Agregar un snapshot, o una entrada nueva a un archivo de snapshots existente, no necesita aprobación.
- Ambos tipos se suman a `require_approval` como los demás cambios protegidos y se aprueban con `maat:verification-approved`.

## Consecuencias

- Los valores se juzgan por su sintaxis: no se ve un valor esperado guardado en una variable o constante definida fuera de la aserción, ni un matcher reemplazado por otro más débil sin literales (`toBe(3)` por `toBeDefined()`). Los archivos donde cualquier edición importa siguen usando `changes = "any"`.
- Editar el mensaje de una aserción, o la entrada del lado del valor real, también requiere aprobación. Ambos cambian lo que la prueba demuestra, así que los mira un revisor.
- Un estilo de comillas poco común puede hacer que el escáner de líneas lea mal un literal y pierda o invente un cambio; maneja comillas escapadas, lifetimes de Rust y comentarios de línea.
- Un cambio que además agrega en otra parte de la protección una aserción idéntica con el valor viejo se cancela como un movimiento; el revisor sigue viendo el diff.

## Revisar cuando

Un verificador pueda reportar los valores esperados que comparó, o los falsos positivos en mensajes y entradas sean tan frecuentes que convenga separar el lado esperado por lenguaje.
