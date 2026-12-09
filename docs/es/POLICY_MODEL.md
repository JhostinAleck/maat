# Modelo de políticas

> Versión en inglés (principal): [../POLICY_MODEL.md](../POLICY_MODEL.md)

**Estado: propuesta, no implementada.** Se convertirá en `maat-policy` y un esquema de configuración versionado.

## Alcance inicial

Tres niveles, no nueve: **organización → repositorio → ruta**. Las unidades de negocio, dominios, lenguajes y frameworks se expresan como paquetes de políticas compuestos con `extends`, no como niveles fijos del motor.

```yaml
version: 1
extends:
  - org/base@sha256:…
  - architectures/layered@sha256:…
rules:
  architecture.layers:
    requirement: mandatory
    with:
      layers: [domain, application, infrastructure]
paths:
  "legacy/**":
    architecture.layers:
      requirement: recommended
      exception:
        reason: "Migración en curso, ver ADR-0042"
        expires: 2027-03-01
```

## Resolución

1. Los paquetes de `extends` se cargan en orden, luego el archivo del repositorio; los paquetes se fijan por digest.
2. Para cada regla se calcula la configuración efectiva por ruta. Gana la ruta más específica; ante igual especificidad, el orden de declaración.
3. **Reglas obligatorias monótonas:** si un nivel superior marca una regla como `locked`, ningún nivel inferior puede bajarla de `mandatory` ni desactivarla. Hacerlo no es un conflicto por resolver: es un error de configuración.
4. Las excepciones requieren `reason` y `expires`. Una excepción vencida deja de aplicarse por sí sola.
5. Cada valor efectivo conserva su origen (archivo, línea y paquete), de modo que `maat policy explain` pueda decir por qué aplica.

## Detección de debilitamiento

Dado el conjunto de políticas efectivas en la base de un PR y en su cabeza, MAAT calcula si alguna regla perdió nivel, perdió alcance, fue desactivada o ganó una excepción. Si es así, el gate devuelve `require_approval`. Esto mitiga la amenaza T1.

## Preguntas abiertas

- ¿Rego (OPA embebido) para reglas complejas, o solo configuración declarativa más plugins?
- Formato de paquete compartido: ¿repositorio git con etiqueta y digest, o OCI?
