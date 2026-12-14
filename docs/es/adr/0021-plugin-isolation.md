# ADR-0021: Los plugins corren confinados salvo que la política diga lo contrario

> Versión en inglés (principal): [../../adr/0021-plugin-isolation.md](../../adr/0021-plugin-isolation.md)

- Estado: aceptado; enmendado por [ADR-0028](0028-native-isolation-on-every-platform.md)
- Fecha: 2026-12-10

## Contexto

Los plugins son subprocesos con los permisos del usuario. Un entorno limpio mantiene los secretos fuera de sus variables, pero un plugin malicioso o comprometido todavía podría leer credenciales del directorio home, leer otros procesos, modificar el repositorio que verifica o enviar datos por la red. WASM daría un aislamiento fino, pero pocas herramientas de verificación compilan a WASM.

## Decisión

- Cada plugin declara `isolation`: `sandbox` (por defecto), `sandbox_if_available` o `none`, además de `read`, `write` y `network`. Las definiciones de plugins son inmutables entre capas, así que relajar el aislamiento es un debilitamiento de la política que necesita aprobación.
- El sandbox permite leer el repositorio, el binario `maat`, los directorios del sistema y las rutas declaradas; escribir solo en un directorio temporal privado nuevo y en las rutas declaradas; y no permite la red. El directorio home y los demás procesos quedan ocultos.
- macOS usa `sandbox-exec` con un perfil generado. Linux usa Landlock a través de `maat sandbox exec`, que se confina a sí mismo y luego ejecuta el plugin, así que MAAT no necesita código `unsafe`. Los programas se lanzan por su ruta real, porque el sandbox verifica las rutas antes de resolver los enlaces.
- Donde no hay sandbox disponible (Windows, un kernel antiguo o un lanzador ausente), `sandbox` falla cerrado con `error` y `sandbox_if_available` ejecuta el plugin y registra la suposición en la evidencia. `none` también lo registra.
- Los analizadores de MAAT (`architecture`, `features`, `machines`) usan `sandbox_if_available`; `command` y `conformance` ejecutan toolchains y navegadores completos y usan `none`.

## Consecuencias

- Un plugin que necesita una caché o configuración fuera del repositorio debe declararla, lo que hace revisable su alcance.
- Las suites de pruebas que se ejecutan con `command` no están confinadas; el modelo de confianza lo mantiene explícito.
- `sandbox-exec` está obsoleto según Apple pero existe en todas las versiones de macOS soportadas; el perfil parte de `allow default`, así que la comunicación entre procesos no se restringe. Landlock no restringe UDP.

## Revisar cuando

Windows tenga un mecanismo de confinamiento utilizable para subprocesos, Apple elimine `sandbox-exec`, o las herramientas de verificación se distribuyan habitualmente como componentes WASM.
