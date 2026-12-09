# Feature map

> Spanish version: [es/FEATURE_MAP.md](es/FEATURE_MAP.md)

**Status: implemented in `maat-features`.** Schemas: `maat schema feature` and `maat schema feature-map`.

The feature map is a navigable description of what the product does, so agents do not have to infer the business structure by reading arbitrary files. Each feature connects intent (title, actors, risk, owner), implementation (anchors) and verification (rules and their evidence).

## Declaring a feature

One TOML file per feature in `.maat/features/`, named after its id:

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

## Verifiable anchors

A map that is not checked drifts. Every anchor is checked objectively:

| Anchor | Holds when |
|---|---|
| `files`, `tests` | Each glob matches at least one file that git does not ignore |
| `contains` | The file exists inside the repository and contains the text |
| `machines` | The file exists and is a structurally valid XState v5 state machine (see [STATE_MACHINES.md](STATE_MACHINES.md)) |
| `depends_on` | Every referenced feature exists, without cycles |
| `rules` | Every rule is defined by the policy |

The bundled `features` plugin checks the whole map. Add it to a policy to make a broken map block a gate:

```toml
[plugins.features]
command = ["maat", "plugin", "exec", "features"]

[rules."features.anchors"]
plugin = "features"
requirement = "mandatory"
```

## Status

`maat feature list` and `maat feature inspect <id>` compute each feature's status for the current code:

| Status | Meaning |
|---|---|
| `broken` | At least one anchor does not hold |
| `failing` | Anchors hold, and the latest evidence of at least one of its rules failed |
| `verified` | Anchors hold, it cites at least one rule, and every rule's latest evidence satisfies it |
| `unverified` | Anything else: no rules, or evidence missing or inconclusive |

`unverified` is the honest default: a feature without evidence is not assumed to work.

## Limits

- Anchors prove that the declared pieces exist, not that they implement the feature correctly. That is the job of the rules the feature cites.
- Routes are expressed as `contains` anchors; framework-aware route discovery is not implemented.
