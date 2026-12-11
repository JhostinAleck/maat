# ADR-0025: Se puede exigir que la evidencia almacenada lleve una firma de confianza

> Versión en inglés (principal): [../../adr/0025-signed-evidence.md](../../adr/0025-signed-evidence.md)

- Estado: aceptado
- Fecha: 2026-12-11

## Contexto

Los ids de la evidencia son hashes del contenido, así que un archivo editado se detecta, pero cualquiera que pueda escribir en `.maat/evidence` puede producir un archivo nuevo y consistente. Por eso la CI recalcula todo con `--fresh`. Las verificaciones costosas, como las rutinas nocturnas del Mac mini, valdría la pena reutilizarlas si se pudiera demostrar su origen.

## Decisión

- `maat check` firma cada evidencia con Ed25519 cuando hay una llave configurada. El mensaje firmado es `maat-evidence-v1:` seguido del id de la evidencia, y el id se calcula sin la firma, así que la evidencia existente conserva su id.
- Las llaves privadas viven fuera del repositorio: `MAAT_SIGNING_KEY` (hex, para secretos de CI), `MAAT_SIGNING_KEY_FILE`, o `~/.config/maat/signing.key`, creada por `maat key generate` con modo 0600 y aleatoriedad del sistema.
- La política lista `trusted_keys` y puede establecer `required`. Cuando es obligatorio, los gates que leen el almacén conservan solo la evidencia cuyo id coincide con su contenido y cuya firma se verifica con una llave de confianza; todo lo demás se reporta como rechazado.
- Entre capas, `required` solo se puede activar y las llaves se acumulan. Desactivar las firmas, o confiar en una llave nueva mientras son obligatorias, es un debilitamiento.

## Consecuencias

- Un gate puede aceptar evidencia de una máquina de confianza sin volver a ejecutar las verificaciones; quien tenga una llave privada de confianza puede respaldar cualquier resultado, así que las llaves merecen el mismo cuidado que las credenciales de despliegue.
- Los gates con `--fresh` no se ven afectados: la evidencia que calculan dentro del proceso es confiable por construcción.
- Todavía no hay lista de revocación; quitar una llave de la política deja de confiar en ella desde esa revisión.

## Revisar cuando

Las llaves necesiten rotación con solapamiento, revocación o almacenamiento en hardware, o las firmas deban seguir un formato estándar como in-toto.
