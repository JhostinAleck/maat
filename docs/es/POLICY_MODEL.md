# Modelo de políticas

> Versión en inglés (principal): [../POLICY_MODEL.md](../POLICY_MODEL.md)

**Estado: implementado en `maat-policy`.** Formato: TOML ([ADR-0010](adr/0010-toml-configuration.md)). Esquema: `maat schema policy`.

## Archivos y capas

`.maat/maat.toml` es el punto de entrada. Puede usar `extends` para heredar otros archivos de políticas, con rutas relativas al archivo que los declara. Los archivos se cargan en profundidad, los padres antes que los hijos, cada archivo una sola vez; los ciclos y las rutas fuera del repositorio son errores. El archivo del repositorio es la última capa.

```toml
version = 1
id = "organization.base"

[plugins.architecture]
command = ["maat", "plugin", "exec", "architecture"]
timeout_ms = 30000

[rules."architecture.layers"]
plugin = "architecture"
requirement = "mandatory"
locked = true

[rules."architecture.layers".config.layers]
domain = "src/domain/**"
application = "src/application/**"
infrastructure = "src/infrastructure/**"

[rules."architecture.layers".config.allow]
application = ["domain"]
infrastructure = ["domain", "application"]

[gates.merge]
require = ["architecture.layers"]

[hooks]
"commit.before" = ["architecture.layers"]
```

```toml
version = 1
extends = ["policies/organization.toml"]

[[exceptions]]
rule = "architecture.naming"
paths = ["src/legacy/**"]
reason = "Migración en curso, ver ADR-0042"
expires = "2027-03-01"
```

## Paquetes compartidos

Una política de organización puede vivir en su propio repositorio y fijarse por commit y por digest del contenido:

```toml
extends = [
  { git = "https://github.com/org/policies", rev = "4f1c…(40 hex)", path = "maat/base.toml", sha256 = "9b2e…(64 hex)" },
]
```

`maat policy pin --git https://github.com/org/policies --rev main --path maat/base.toml` resuelve la rama o el tag a un commit, descarga el archivo e imprime esta entrada. Al cargar, MAAT usa una copia en caché cuyo digest coincida, o descarga el commit fijado con `git` y verifica el digest; cualquier discrepancia, una rama en lugar de un commit o una fuente inaccesible es un error. Los commits nuevos en el repositorio del paquete no cambian nada hasta que cambia el pin, y el cambio de pin se revisa como cualquier otro cambio de política. Un paquete solo puede extender otros paquetes fijados. La caché vive en `MAAT_CACHE_DIR`, `XDG_CACHE_HOME/maat`, `LOCALAPPDATA\maat` o `~/.cache/maat`, y funciona sin conexión ([ADR-0022](adr/0022-pinned-policy-packages.md)).

## Evidencia firmada

```toml
[signing]
required = true
trusted_keys = ["ed25519:3f9c…(64 hex)"]
```

`maat key generate` escribe una llave privada fuera del repositorio (por defecto `~/.config/maat/signing.key`, con modo 0600) e imprime la llave pública que hay que listar aquí; la CI puede entregar la llave privada a través del secreto `MAAT_SIGNING_KEY`. Con una llave configurada, `maat check` firma cada evidencia sobre su id derivado del contenido. Con `required = true`, los gates que leen evidencia almacenada ignoran la evidencia sin firma, firmada por una llave no confiable, falsificada o editada, y la listan en `rejected_evidence_files`. `required` es verdadero cuando cualquier capa lo establece, `trusted_keys` es la unión de todas las capas, y confiar en otra llave mientras las firmas son obligatorias necesita aprobación ([ADR-0025](adr/0025-signed-evidence.md)).

## Resolución

1. Una regla se define la primera vez que aparece; debe terminar con un `plugin` y un `requirement`.
2. Las capas posteriores pueden sobrescribir `plugin`, `requirement`, `config` (reemplazada como un todo) y `locked` de una regla no bloqueada.
3. **Reglas bloqueadas:** una vez que una capa establece `locked = true`, cualquier intento posterior de modificar la regla o agregarle una excepción es un error. Repetir valores idénticos está permitido.
4. **Los plugins son inmutables:** una capa posterior no puede redefinir un plugin con un comando distinto.
5. Las excepciones requieren un `reason` no vacío y una fecha `expires`. Sus rutas se excluyen de la regla. Las excepciones vencidas dejan de aplicarse y se reportan.
6. Los gates y los hooks son la unión de todas las capas; una capa no puede eliminar un requisito agregado por una anterior.
7. Cada regla conserva dónde se definió y dónde se cambió por última vez, y un digest de su definición efectiva que la evidencia registra.
8. Las referencias colgantes (plugin, regla, gate o entrada de hook desconocidos) son errores.

## Detección de debilitamiento

Dadas la política efectiva en una revisión base y en el código actual, MAAT lista cada debilitamiento. Cualquier debilitamiento hace que el gate devuelva `require_approval` ([ADR-0011](adr/0011-policy-weakening-requires-approval.md)).

## Verificación protegida

Una política puede proteger los archivos que dan sentido a la verificación:

```toml
[[protected]]
paths = ["tests/**"]
changes = "weakening"
reason = "las pruebas son la evidencia de que el código funciona"

[[protected]]
paths = ["machines/**", "tests/fixtures/**", "vitest.config.ts"]
changes = "any"
reason = "la especificación, los datos de referencia y la configuración del ejecutor"
```

Con `--base`, el gate reporta los cambios protegidos desde la base de merge: pruebas o aserciones quitadas, marcadores de omisión o de foco agregados, valores esperados cambiados en aserciones o snapshots cambiados (`weakening`), o cualquier modificación, borrado o movimiento (`any`). Cada uno requiere aprobación, que se registra con `--verification-changes-approved`. Agregar archivos nunca requiere aprobación. Se aplican tanto las protecciones de la base como las del head, y quitar o relajar una es un debilitamiento ([ADR-0020](adr/0020-protected-verification.md), [ADR-0026](adr/0026-expected-value-changes.md)).

## Aún no implementado

- Sobrescrituras a nivel de ruta del nivel de una regla (las excepciones cubren el caso común).
- Rego (OPA embebido) para reglas complejas.
