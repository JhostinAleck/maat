# Mapa de features

> Versión en inglés (principal): [../FEATURE_MAP.md](../FEATURE_MAP.md)

**Estado: implementado en `maat-features`.** Esquemas: `maat schema feature` y `maat schema feature-map`.

El mapa de features es una descripción navegable de lo que hace el producto, para que los agentes no tengan que inferir la estructura del negocio leyendo archivos al azar. Cada feature conecta la intención (título, actores, riesgo, responsable), la implementación (anclas) y la verificación (reglas y su evidencia).

## Declarar una feature

Un archivo TOML por feature en `.maat/features/`, con el nombre de su id:

```toml
version = 1
id = "orders.place"
title = "Place an order"
description = "A customer confirms an order and it is persisted."
owner = "team-orders"
risk = "high"
actors = ["customer"]
depends_on = ["cart.view"]
rules = ["architecture.layers"]

[anchors]
files = ["src/domain/order.ts", "src/application/place-order.ts"]
tests = ["tests/place-order.test.ts"]
contains = [{ path = "src/routes.ts", text = "/orders" }]
machines = ["machines/order.json"]
```

## Anclas verificables

Un mapa que no se verifica se desactualiza. Cada ancla se comprueba de forma objetiva:

| Ancla | Se cumple cuando |
|---|---|
| `files`, `tests` | Cada glob coincide con al menos un archivo que git no ignora |
| `contains` | El archivo existe dentro del repositorio y contiene el texto |
| `machines` | El archivo existe y es una máquina de estado de XState v5 estructuralmente válida (ver [STATE_MACHINES.md](STATE_MACHINES.md)) |
| `depends_on` | Toda feature referenciada existe, sin ciclos |
| `rules` | Toda regla está definida por la política |

El plugin `features`, incluido en el binario, revisa todo el mapa. Agrégalo a una política para que un mapa roto bloquee un gate:

```toml
[plugins.features]
command = ["maat", "plugin", "exec", "features"]

[rules."features.anchors"]
plugin = "features"
requirement = "mandatory"
```

## Estado

`maat feature list` y `maat feature inspect <id>` calculan el estado de cada feature para el código actual:

| Estado | Significado |
|---|---|
| `broken` | Al menos un ancla no se cumple |
| `failing` | Las anclas se cumplen y la última evidencia de al menos una de sus reglas falló |
| `verified` | Las anclas se cumplen, cita al menos una regla y la última evidencia de cada regla la satisface |
| `unverified` | Cualquier otro caso: sin reglas, o con evidencia ausente o no concluyente |

`unverified` es el valor honesto por defecto: una feature sin evidencia no se da por buena.

## Límites

- Las anclas demuestran que las piezas declaradas existen, no que implementen bien la feature. Eso les corresponde a las reglas que la feature cita.
- Las rutas se expresan como anclas `contains`; no hay descubrimiento de rutas que conozca cada framework.
