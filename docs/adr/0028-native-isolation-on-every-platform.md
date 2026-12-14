# ADR-0028: Native plugins are confined on Windows, and IPC and UDP are closed

- Status: accepted
- Date: 2026-12-14

## Context

[ADR-0021](0021-plugin-isolation.md) confined native plugins on macOS and Linux and left three gaps: Windows had no sandbox, so `sandbox` failed closed there and MAAT's analyzers ran unconfined; the macOS profile started from `allow default` and did not restrict inter-process communication, so a plugin could read the pasteboard or signal other processes; and Landlock restricts TCP but not UDP, so a Linux plugin without network access could still send datagrams.

## Decision

- **Windows.** `maat sandbox exec` starts the plugin in the `maat.plugin` AppContainer with `CreateProcessW`, suspended, assigns it to a job object and then resumes it. The container can read what grants it access: system directories, which grant all application packages, and the repository, the `maat` binary and declared `read` paths, which MAAT grants read and execute to the container's SID; it can write only to the private temporary directory and declared `write` paths, which MAAT grants full access. The home directory and other user files grant nothing to the container. Without `network` the container has no capabilities and therefore no network; with it, it gets `internetClient` and `privateNetworkClientServer` (loopback stays blocked by Windows). Only the standard handles are inherited (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`). The job kills the whole tree when `maat sandbox exec` exits, including on timeout, caps it at 128 processes, and denies the clipboard, global atoms, other processes' window handles and desktop settings. Batch files and scripts are refused: a confined plugin must name an `.exe`, such as `cmd.exe /d /c script.cmd`, because MAAT does not reproduce the interpreter's quoting.
- Grants are access control entries for the container's SID only, inherited by everything under a directory. They are written once: a path whose permissions already include the grant is left untouched, so the recursive update over a large repository runs on the first confined run. They stay afterwards and grant nothing to any other process; `icacls <path> /remove *<SID>` removes them.
- The Windows code lives in `maat-sandbox-windows`, the only crate that may use `unsafe`. It keeps the workspace lints and denies unsafe blocks without a `SAFETY` comment and blocks with more than one unsafe operation. Its dependency is `windows-sys`, already in the lock file.
- **Linux.** Without `network`, after Landlock, a seccomp filter makes `socket` fail with `EAFNOSUPPORT` for every family but `AF_UNIX`, and `io_uring_setup`, which can create sockets on its own, fail with `ENOSYS`. It is written as classic BPF so that it can also kill the x32 ABI, which shares the x86-64 audit architecture and would bypass a filter by system call number; a call from another architecture is killed too. `seccompiler` only installs it. An architecture without a filter (other than x86-64, AArch64 and RISC-V 64) makes isolation unavailable, which fails closed under `sandbox`.
- **macOS.** The profile denies every Mach lookup except logging, change notifications and user and group lookups (and, with `network`, name resolution and certificate evaluation), Mach service registration, writing POSIX shared memory and reading it except the notification center's, System V IPC, Apple events, distributed notifications, and signals to processes outside the sandbox.
- Each platform has a hostile plugin test: it tries to read a secret in the home directory, write to the repository, connect over TCP and send a UDP datagram, and, on macOS, read the pasteboard and signal its parent. The same probe run with `isolation = "none"` must succeed, so the probe itself is checked.

## Consequences

- MAAT's analyzers (`sandbox_if_available`) now run confined on Windows too.
- The first confined run over a large repository on Windows is slower while the grant propagates.
- A Windows plugin that needs files outside the repository must declare them, as on the other platforms; a plugin started through a `.cmd` or `.bat` shim must name its interpreter.
- Windows Server denies AppContainers the `NUL` device, so a confined plugin that redirects to `nul` gets "Access is denied" there; it should discard output into its temporary directory.
- A Linux plugin without network access cannot use netlink, so tools that list network interfaces see none.
- Still open: on Linux, signals and abstract Unix sockets, which Landlock scopes only from ABI v6, and on macOS POSIX semaphores, which tools such as Python's `multiprocessing` use; on Windows, UDP datagrams to loopback, which Windows delivers from an AppContainer without capabilities although it blocks loopback TCP and every connection to other hosts (observed on Windows Server 2025). The Windows test checks that DNS over UDP to another host fails instead.

## Revisit when

CI kernels support Landlock ABI v6 or a Landlock UDP restriction, Apple removes `sandbox-exec`, or Windows offers a supported way to confine a process tree without changing file permissions.
