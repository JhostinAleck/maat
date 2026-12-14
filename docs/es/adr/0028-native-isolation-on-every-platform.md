# ADR-0028: Los plugins nativos se confinan en Windows, y se cierran el IPC y UDP

> Versión en inglés (principal): [../../adr/0028-native-isolation-on-every-platform.md](../../adr/0028-native-isolation-on-every-platform.md)

- Estado: aceptado
- Fecha: 2026-12-14

## Contexto

[ADR-0021](0021-plugin-isolation.md) confinó los plugins nativos en macOS y Linux y dejó tres huecos: Windows no tenía sandbox, así que `sandbox` fallaba cerrado ahí y los analizadores de MAAT corrían sin confinar; el perfil de macOS partía de `allow default` y no restringía la comunicación entre procesos, así que un plugin podía leer el portapapeles o enviar señales a otros procesos; y Landlock restringe TCP pero no UDP, así que un plugin en Linux sin acceso a la red todavía podía enviar datagramas.

## Decisión

- **Windows.** `maat sandbox exec` inicia el plugin en el AppContainer `maat.plugin` con `CreateProcessW`, suspendido, lo asigna a un job object y luego lo reanuda. El contenedor puede leer lo que le concede acceso: los directorios del sistema, que lo conceden a todos los paquetes de aplicación, y el repositorio, el binario `maat` y las rutas `read` declaradas, a las que MAAT concede lectura y ejecución para el SID del contenedor; solo puede escribir en el directorio temporal privado y en las rutas `write` declaradas, a las que MAAT concede acceso total. El directorio home y los demás archivos del usuario no le conceden nada. Sin `network` el contenedor no tiene capacidades y por tanto no tiene red; con ella recibe `internetClient` y `privateNetworkClientServer` (Windows sigue bloqueando el loopback). Solo se heredan los handles estándar (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`). El job mata todo el árbol cuando `maat sandbox exec` termina, también por timeout, lo limita a 128 procesos y deniega el portapapeles, los átomos globales, los handles de ventana de otros procesos y la configuración del escritorio. Se rechazan los archivos batch y los scripts: un plugin confinado debe nombrar un `.exe`, como `cmd.exe /d /c script.cmd`, porque MAAT no reproduce las reglas de comillas del intérprete.
- Las concesiones son entradas de control de acceso solo para el SID del contenedor, heredadas por todo lo que hay bajo un directorio. Se escriben una vez: una ruta cuyos permisos ya incluyen la concesión no se toca, así que la actualización recursiva sobre un repositorio grande ocurre en la primera ejecución confinada. Permanecen después y no conceden nada a ningún otro proceso; `icacls <ruta> /remove *<SID>` las elimina.
- El código de Windows vive en `maat-sandbox-windows`, el único crate que puede usar `unsafe`. Mantiene los lints del workspace y rechaza los bloques unsafe sin un comentario `SAFETY` y los bloques con más de una operación unsafe. Su dependencia es `windows-sys`, que ya estaba en el lock file.
- **Linux.** Sin `network`, después de Landlock, un filtro seccomp hace que `socket` falle con `EAFNOSUPPORT` para toda familia salvo `AF_UNIX`, y que `io_uring_setup`, que puede crear sockets por su cuenta, falle con `ENOSYS`. Está escrito como BPF clásico para poder matar también la ABI x32, que comparte la arquitectura de auditoría de x86-64 y se saltaría un filtro por número de llamada al sistema; una llamada desde otra arquitectura también se mata. `seccompiler` solo lo instala. Una arquitectura sin filtro (distinta de x86-64, AArch64 y RISC-V 64) deja el aislamiento no disponible, lo que falla cerrado con `sandbox`.
- **macOS.** El perfil deniega todo lookup Mach salvo el registro de logs, las notificaciones de cambios y las consultas de usuarios y grupos (y, con `network`, la resolución de nombres y la evaluación de certificados), el registro de servicios Mach, escribir memoria compartida POSIX y leerla salvo la del centro de notificaciones, el IPC de System V, los Apple events, las notificaciones distribuidas y las señales a procesos fuera del sandbox.
- Cada plataforma tiene una prueba con un plugin hostil: intenta leer un secreto del directorio home, escribir en el repositorio, conectarse por TCP y enviar un datagrama UDP y, en macOS, leer el portapapeles y enviar una señal a su padre. La misma sonda ejecutada con `isolation = "none"` debe lograrlo, así que la propia sonda queda verificada.

## Consecuencias

- Los analizadores de MAAT (`sandbox_if_available`) ahora también corren confinados en Windows.
- La primera ejecución confinada sobre un repositorio grande en Windows es más lenta mientras se propaga la concesión.
- Un plugin en Windows que necesite archivos fuera del repositorio debe declararlos, como en las demás plataformas; un plugin iniciado mediante un shim `.cmd` o `.bat` debe nombrar su intérprete.
- Windows Server le niega a los AppContainers el dispositivo `NUL`, así que allí un plugin confinado que redirige a `nul` recibe "Access is denied"; debe descartar la salida en su directorio temporal.
- Un plugin en Linux sin acceso a la red no puede usar netlink, así que las herramientas que listan interfaces de red no ven ninguna.
- Sigue abierto: en Linux, las señales y los sockets Unix abstractos, que Landlock acota solo desde la ABI v6, y en macOS los semáforos POSIX, que usan herramientas como `multiprocessing` de Python; en Windows, los datagramas UDP hacia loopback, que Windows entrega desde un AppContainer sin capacidades aunque bloquea TCP hacia loopback y toda conexión a otros hosts (observado en Windows Server 2025). La prueba de Windows comprueba en cambio que falla DNS por UDP hacia otro host.

## Revisar cuando

Los kernels de la CI soporten Landlock ABI v6 o una restricción de UDP en Landlock, Apple elimine `sandbox-exec`, o Windows ofrezca una forma soportada de confinar un árbol de procesos sin cambiar permisos de archivos.
