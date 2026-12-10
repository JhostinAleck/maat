# ADR-0022: Las políticas compartidas se fijan por commit y por digest del contenido

> Versión en inglés (principal): [../../adr/0022-pinned-policy-packages.md](../../adr/0022-pinned-policy-packages.md)

- Estado: aceptado
- Fecha: 2026-12-10

## Contexto

Una organización quiere una sola política para muchos repositorios, mantenida fuera de ellos, para que un repositorio, o un agente que trabaja en él, no pueda editar las reglas compartidas. Copiar el archivo en cada repositorio lo vuelve editable; seguir una rama vuelve silencioso cada cambio de la política compartida.

## Decisión

- Una entrada de `extends` puede ser un paquete: un repositorio git, un commit completo de 40 caracteres, una ruta dentro de él y el sha256 del archivo. Las ramas y los tags se rechazan en la política; `maat policy pin` los resuelve a un commit e imprime la entrada.
- Al cargar, MAAT usa una copia en caché cuyo digest coincida o descarga el commit fijado con `git` en un espejo bare y verifica el digest. Cualquier discrepancia o fallo es un error, nunca un respaldo.
- Git se ejecuta con el transporte `ext` deshabilitado, sin credenciales interactivas y con `--` antes de la ubicación; las ubicaciones que empiezan con `-` se rechazan.
- Un paquete solo puede extender paquetes fijados, así que su significado no depende del repositorio que lo usa.
- Cambiar el pin es un cambio de política normal: la detección de debilitamiento compara las políticas efectivas antes y después.

## Consecuencias

- Actualizar la política compartida es un cambio deliberado en cada repositorio, visible en la revisión.
- La primera carga necesita acceso al repositorio del paquete con las credenciales git del usuario; las cargas siguientes, incluidas las comparaciones con una revisión base, funcionan sin conexión desde la caché.
- Solo se soportan fuentes git; una fuente HTTP necesitaría un cliente en MAAT.

## Revisar cuando

Las organizaciones necesiten publicar una actualización de política en muchos repositorios a la vez, o los paquetes necesiten firmas además de digests.
