# Modelo de confianza y amenazas

> Versión en inglés (principal): [../TRUST_MODEL.md](../TRUST_MODEL.md)

## Pregunta central

¿Cuándo podemos confiar en que una operación (commit, merge, release, cierre de una tarea de agente) cumple la política, si quien la propone es un agente capaz de modificar el repositorio?

## Actores y fronteras

| Actor | Confianza |
|---|---|
| Agente de programación | No confiable: puede editar cualquier archivo del repositorio, incluidos `.maat/`, hooks, pruebas y CI |
| Desarrollador | Confiable para aprobar, falible |
| Máquina local y hooks de git | No confiables: pueden omitirse (`--no-verify`) o editarse |
| CI con checks requeridos en la rama protegida | Confiable, siempre que el agente no controle su configuración |
| Plugins de terceros | No confiables por defecto |
| Paquetes de políticas de la organización | Confiables cuando están fijados por digest |

**Consecuencia:** los hooks locales dan retroalimentación rápida; no son una garantía. El gate que cuenta se ejecuta en CI.

## Amenazas y mitigaciones

| # | Amenaza | Mitigación |
|---|---|---|
| T1 | El agente debilita o elimina una política obligatoria para pasar el gate | Las reglas bloqueadas (locked) no pueden ser modificadas por capas posteriores; las definiciones de plugins son inmutables; CI compara las políticas con la rama base y cualquier debilitamiento devuelve `require_approval` hasta que un revisor confiable aplique la etiqueta `maat:policy-approved`. **Implementado y probado** ([ADR-0011](adr/0011-policy-weakening-requires-approval.md)). Los paquetes de políticas compartidos fuera del repositorio se fijan por commit y sha256, se verifican en cada carga y no se pueden editar desde el repositorio ([ADR-0022](adr/0022-pinned-policy-packages.md)). |
| T2 | El agente edita las pruebas o el verificador para que pasen | Rutas `[[protected]]` en la política: con `--base`, quitar pruebas o aserciones, agregar marcadores de omisión o de foco, o cambiar fixtures y la configuración de los verificadores devuelve `require_approval` hasta que un revisor aplica `maat:verification-approved`; una aprobación de política no lo cubre. Las protecciones de la base siguen aplicándose, y quitar una es un debilitamiento de la política. Cambiar los valores literales que compara una aserción, incluso en su propia línea dentro de una aserción de varias líneas, o cambiar un snapshot grabado también requiere esa aprobación. **Implementado y probado** ([ADR-0020](adr/0020-protected-verification.md), [ADR-0026](adr/0026-expected-value-changes.md)). No se detecta: valores esperados guardados en variables definidas fuera de la aserción, o un matcher cambiado por otro más débil sin literales. |
| T3 | El agente se salta los hooks locales | Prevención: el gate corre en la CI y debe ser un status check obligatorio de la rama protegida, un requisito de instalación (GitHub lo exige con un plan pago o un repositorio público). Detección: la regla `audit.main-gated` de la rutina nocturna verifica que el head asentado de `main` haya pasado el workflow `ci`; un head que nunca lo ejecutó o nunca lo pasó se convierte en un hallazgo y en una misión de Gesso. **Implementado y probado** (detección); la prevención depende del host del repositorio. |
| T4 | Se reutiliza evidencia de otro commit | `evaluate` solo considera evidencia cuyo `subject` coincide exactamente. **Implementado y probado.** |
| T5 | Evidencia malformada o fabricada a mano | Las verificaciones estructurales y de invariantes descartan la evidencia inválida; el almacén rechaza los archivos cuyo contenido no coincide con su id; los gates de CI usan `--fresh` e ignoran el almacén. **Implementado y probado** ([ADR-0013](adr/0013-fresh-gates-in-ci.md)). Más adelante: evidencia firmada producida por CI. |
| T6 | Un verificador no se ejecuta y se interpreta como un pase | `skipped`, `unknown`, `error` y la ausencia de evidencia nunca satisfacen un requisito obligatorio. **Implementado y probado.** |
| T7 | Una opinión de un LLM se presenta como prueba | `Assurance` explícito; los gates rechazan evidencia no determinista salvo que el requisito la acepte. **Implementado y probado.** |
| T8 | Un verificador inestable se reintenta hasta que pasa | Un `failed` sobre un sujeto bloquea incluso si existe un `passed` posterior para el mismo sujeto. **Implementado y probado.** |
| T9 | Un plugin malicioso lee secretos o la red | Los plugins son explícitamente de confianza; el host limpia el entorno a una lista permitida, aplica timeouts y limita la salida; los comandos `maat` ejecutan el binario actual, no uno encontrado en `PATH`. Cada plugin declara `isolation`: por defecto corre en un sandbox (`sandbox-exec` en macOS, Landlock en Linux) que oculta el directorio home y los demás procesos, permite escribir solo en un directorio temporal privado y bloquea la red; donde no hay sandbox el resultado es `error` salvo que la política acepte correr sin él, lo que queda registrado en la evidencia. **Implementado y probado** ([ADR-0021](adr/0021-plugin-isolation.md)). Los plugins WebAssembly corren en un intérprete dentro del proceso con acceso de solo lectura al repositorio y nada más, en todas las plataformas, incluido Windows ([ADR-0024](adr/0024-webassembly-plugins.md)). No cubierto para plugins nativos: Windows, la comunicación entre procesos en macOS y UDP en Linux. |
| T11 | Un sitio web lee datos del repositorio a través de `maat ui` | El servidor escucha solo en 127.0.0.1, rechaza las peticiones cuyo `Host` no sea `127.0.0.1` o `localhost` (DNS rebinding), acepta solo `GET` salvo que se inicie con `--edit`, no envía encabezados CORS y define una Content Security Policy restrictiva. Con `--edit`, los cambios de política son `POST` que deben llevar `application/json` y un token aleatorio por sesión que solo se entrega dentro de la página (`X-Maat-Token`), así que otro sitio no puede enviarlos ni leer el token; los cambios se validan con la resolución completa y el debilitamiento sigue requiriendo aprobación en la CI. **Implementado y probado.** |
| T12 | Un agente usa su acceso a tools para aprobar sus propios cambios | El servidor MCP no tiene ninguna tool que edite políticas, agregue excepciones o apruebe cambios de política; `maat_gate` rechaza `policy_changes_approved` y `verification_changes_approved`. **Implementado y probado** ([ADR-0014](adr/0014-dual-era-mcp-server.md)). |
| T13 | Un agente cierra o descarta un hallazgo que no corrigió | Los hallazgos solo se cierran cuando una ejecución posterior de la rutina deja de reproducirlos; el despacho, el escalamiento y el MCP no tienen operación de cierre; los presupuestos agotados se escalan a una persona. **Implementado y probado** ([ADR-0019](adr/0019-outer-loop.md)). |
| T10 | La cadena de suministro del propio MAAT | Toolchains fijadas, `Cargo.lock` y `pnpm-lock.yaml` aplicados con `--locked`/`--frozen-lockfile`, GitHub Actions fijadas por SHA. `cargo deny check` corre en cada CI: vulnerabilidades conocidas (RustSec), licencias permitidas (MIT, Apache-2.0 con o sin la excepción de LLVM, Unicode-3.0, Zlib) y crates.io como único origen. **Implementado.** `cargo xtask repro` compila el commit actual dos veces desde rutas y directorios de compilación distintos, con las rutas del código, de la compilación y de Cargo reasignadas, y falla salvo que los binarios sean idénticos; corre en la rutina semanal y en el workflow `reproducible`, que publica el binario con su `SHA256SUMS` ([ADR-0023](adr/0023-reproducible-builds.md)). **Implementado.** |
| T14 | Se confía en evidencia producida en otra máquina sin prueba | `maat check` firma la evidencia con una llave Ed25519 cuando hay una configurada (`maat key generate`, `MAAT_SIGNING_KEY` o `MAAT_SIGNING_KEY_FILE`); con `[signing] required = true`, un gate que lee evidencia almacenada solo acepta la evidencia cuyo contenido coincide con su id y cuya firma se verifica con una llave en la que la política confía. Las capas posteriores no pueden desactivar el requisito, y confiar en una llave nueva mientras las firmas son obligatorias es un debilitamiento. Los gates con `--fresh` siguen recalculando ([ADR-0025](adr/0025-signed-evidence.md)). **Implementado y probado.** |

## Riesgos residuales aceptados por ahora

- Quien controle la configuración de CI o la protección de ramas puede eludir MAAT. Eso excede lo que MAAT puede garantizar y se documenta como requisito de instalación.
