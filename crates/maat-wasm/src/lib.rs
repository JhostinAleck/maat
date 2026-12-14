use std::any::Any;
use std::path::{Path, PathBuf};

use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};
use wasmi_wasi::wasi_common::dir::{OpenResult, ReaddirCursor, ReaddirEntity, WasiDir};
use wasmi_wasi::wasi_common::file::{FdFlags, Filestat, OFlags};
use wasmi_wasi::wasi_common::pipe::{ReadPipe, WritePipe};
use wasmi_wasi::wasi_common::{Error as WasiError, ErrorExt as _, SystemTimeSpec, WasiCtx};
use wasmi_wasi::{Dir, WasiCtxBuilder, ambient_authority};

#[cfg(not(maat_cross_check))]
mod component;

#[cfg(maat_cross_check)]
mod component {
    pub(crate) fn is_component(_: &[u8]) -> bool {
        false
    }

    pub(crate) fn run(_: &[u8], _: &std::path::Path, _: &[u8], _: u64) -> Result<Vec<u8>, String> {
        Err("built for a cross-target lint without component support".to_owned())
    }
}

pub const GUEST_ROOT: &str = "/repo";
pub const DEFAULT_FUEL: u64 = 20_000_000_000;
const MAX_MEMORY: usize = 512 * 1024 * 1024;
const MAX_OUTPUT: usize = 16 * 1024 * 1024;
const NAME: &str = "plugin.wasm";

struct ReadOnly(Box<dyn WasiDir>);

#[wiggle::async_trait]
impl WasiDir for ReadOnly {
    fn as_any(&self) -> &dyn Any {
        self
    }

    async fn open_file(
        &self,
        symlink_follow: bool,
        path: &str,
        oflags: OFlags,
        read: bool,
        write: bool,
        fdflags: FdFlags,
    ) -> Result<OpenResult, WasiError> {
        let changes = oflags.intersects(OFlags::CREATE | OFlags::TRUNCATE | OFlags::EXCLUSIVE);
        if write || changes || fdflags.contains(FdFlags::APPEND) {
            return Err(WasiError::perm());
        }
        match self
            .0
            .open_file(symlink_follow, path, oflags, read, false, fdflags)
            .await?
        {
            OpenResult::Dir(dir) => Ok(OpenResult::Dir(Box::new(Self(dir)))),
            OpenResult::File(file) => Ok(OpenResult::File(file)),
        }
    }

    async fn create_dir(&self, _path: &str) -> Result<(), WasiError> {
        Err(WasiError::perm())
    }

    async fn readdir(
        &self,
        cursor: ReaddirCursor,
    ) -> Result<Box<dyn Iterator<Item = Result<ReaddirEntity, WasiError>> + Send>, WasiError> {
        self.0.readdir(cursor).await
    }

    async fn symlink(&self, _old: &str, _new: &str) -> Result<(), WasiError> {
        Err(WasiError::perm())
    }

    async fn remove_dir(&self, _path: &str) -> Result<(), WasiError> {
        Err(WasiError::perm())
    }

    async fn unlink_file(&self, _path: &str) -> Result<(), WasiError> {
        Err(WasiError::perm())
    }

    async fn read_link(&self, path: &str) -> Result<PathBuf, WasiError> {
        self.0.read_link(path).await
    }

    async fn get_filestat(&self) -> Result<Filestat, WasiError> {
        self.0.get_filestat().await
    }

    async fn get_path_filestat(&self, path: &str, follow: bool) -> Result<Filestat, WasiError> {
        self.0.get_path_filestat(path, follow).await
    }

    async fn rename(&self, _path: &str, _dir: &dyn WasiDir, _dest: &str) -> Result<(), WasiError> {
        Err(WasiError::perm())
    }

    async fn hard_link(
        &self,
        _path: &str,
        _dir: &dyn WasiDir,
        _dest: &str,
    ) -> Result<(), WasiError> {
        Err(WasiError::perm())
    }

    async fn set_times(
        &self,
        _path: &str,
        _atime: Option<SystemTimeSpec>,
        _mtime: Option<SystemTimeSpec>,
        _follow: bool,
    ) -> Result<(), WasiError> {
        Err(WasiError::perm())
    }
}

type Pipe = WritePipe<std::io::Cursor<Vec<u8>>>;

struct Host {
    wasi: WasiCtx,
    limits: StoreLimits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub exit_code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

fn context(root: &Path, input: &[u8], name: &str) -> Result<(WasiCtx, Pipe, Pipe), String> {
    let stdout = WritePipe::new_in_memory();
    let stderr = WritePipe::new_in_memory();
    let wasi = WasiCtxBuilder::new()
        .stdin(Box::new(ReadPipe::from(input.to_vec())))
        .stdout(Box::new(stdout.clone()))
        .stderr(Box::new(stderr.clone()))
        .args(&[name.to_owned()])
        .map_err(|e| e.to_string())?
        .build();
    let dir = Dir::open_ambient_dir(root, ambient_authority())
        .map_err(|e| format!("cannot open {}: {e}", root.display()))?;
    let dir = Box::new(wasmi_wasi::wasi_common::sync::dir::Dir::from_cap_std(dir));
    wasi.push_preopened_dir(Box::new(ReadOnly(dir)), GUEST_ROOT)
        .map_err(|e| e.to_string())?;
    Ok((wasi, stdout, stderr))
}

fn drain(pipe: Pipe) -> Vec<u8> {
    let mut bytes = pipe
        .try_into_inner()
        .map_or_else(|_| Vec::new(), std::io::Cursor::into_inner);
    bytes.truncate(MAX_OUTPUT);
    bytes
}

/// Runs a WASI preview 1 module (JSON over stdin and stdout) or a WASI
/// preview 2 component of the `maat:plugin/verifier` world (JSON through
/// `verify`), told apart by the binary header.
pub fn run(module: &Path, root: &Path, input: &[u8], fuel: u64) -> Result<Finished, String> {
    let bytes =
        std::fs::read(module).map_err(|e| format!("cannot read {}: {e}", module.display()))?;
    if component::is_component(&bytes) {
        return Ok(Finished {
            exit_code: 0,
            stdout: component::run(&bytes, root, input, fuel)?,
            stderr: Vec::new(),
        });
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module =
        Module::new(&engine, &bytes).map_err(|e| format!("invalid WebAssembly module: {e}"))?;
    let (wasi, stdout, stderr) = context(root, input, NAME)?;
    let limits = StoreLimitsBuilder::new().memory_size(MAX_MEMORY).build();
    let mut store = Store::new(&engine, Host { wasi, limits });
    store.limiter(|host| &mut host.limits);
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<Host>::new(&engine);
    wasmi_wasi::add_to_linker(&mut linker, |host| &mut host.wasi).map_err(|e| e.to_string())?;
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| format!("cannot instantiate: {e}"))?;
    let start = instance
        .get_typed_func::<(), ()>(&store, "_start")
        .map_err(|e| format!("the module has no WASI `_start`: {e}"))?;
    let exit_code = match start.call(&mut store, ()) {
        Ok(()) => 0,
        Err(e) => match e.i32_exit_status() {
            Some(code) => code,
            None if store.get_fuel().is_ok_and(|f| f == 0) => {
                return Err(format!("ran out of fuel after {fuel} units"));
            }
            None => return Err(format!("trapped: {e}")),
        },
    };
    drop(store);
    Ok(Finished {
        exit_code,
        stdout: drain(stdout),
        stderr: drain(stderr),
    })
}
