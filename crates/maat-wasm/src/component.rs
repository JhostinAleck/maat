use std::path::Path;

use wasmtime::component::{Component, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, Trap};
use wasmtime_wasi::p2::pipe::MemoryOutputPipe;
use wasmtime_wasi::{FsPerms, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use crate::{GUEST_ROOT, MAX_MEMORY, MAX_OUTPUT, NAME};

const MAX_STDERR: usize = 64 * 1024;
const PULLEY: &str = if cfg!(target_pointer_width = "64") {
    "pulley64"
} else {
    "pulley32"
};

struct Host {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
}

impl WasiView for Host {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

pub(crate) fn is_component(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\0asm\x0d\0\x01\0")
}

fn context(root: &Path, stderr: &MemoryOutputPipe) -> Result<WasiCtx, String> {
    let mut builder = WasiCtxBuilder::new();
    builder
        .stderr(stderr.clone())
        .arg(NAME)
        .allow_tcp(false)
        .allow_udp(false)
        .allow_ip_name_lookup(false)
        .preopened_dir(root, GUEST_ROOT, FsPerms::ReadOnly)
        .map_err(|e| format!("cannot open {}: {e}", root.display()))?;
    Ok(builder.build())
}

fn guest_stderr(pipe: &MemoryOutputPipe) -> String {
    let text = String::from_utf8_lossy(&pipe.contents()).trim().to_owned();
    if text.is_empty() {
        text
    } else {
        format!(" (stderr: {text})")
    }
}

pub(crate) fn run(bytes: &[u8], root: &Path, input: &[u8], fuel: u64) -> Result<Vec<u8>, String> {
    let request = std::str::from_utf8(input).map_err(|e| format!("request is not UTF-8: {e}"))?;
    let mut config = Config::new();
    config.consume_fuel(true);
    config.target(PULLEY).map_err(|e| e.to_string())?;
    let engine = Engine::new(&config).map_err(|e| e.to_string())?;
    let component = Component::new(&engine, bytes)
        .map_err(|e| format!("invalid WebAssembly component: {e}"))?;
    let stderr = MemoryOutputPipe::new(MAX_STDERR);
    let host = Host {
        wasi: context(root, &stderr)?,
        table: ResourceTable::new(),
        limits: StoreLimitsBuilder::new().memory_size(MAX_MEMORY).build(),
    };
    let mut store = Store::new(&engine, host);
    store.limiter(|host| &mut host.limits);
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<Host>::new(&engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(|e| e.to_string())?;
    let instance = linker
        .instantiate(&mut store, &component)
        .map_err(|e| format!("cannot instantiate: {e}"))?;
    let verify = instance
        .get_typed_func::<(&str,), (Result<String, String>,)>(&mut store, "verify")
        .map_err(|e| format!("the component does not export `verify`: {e}"))?;
    let (result,) = verify.call(&mut store, (request,)).map_err(|e| {
        if e.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
            format!("ran out of fuel after {fuel} units")
        } else {
            format!("trapped: {e}{}", guest_stderr(&stderr))
        }
    })?;
    let response = result.map_err(|reason| {
        format!(
            "the component could not verify: {reason}{}",
            guest_stderr(&stderr)
        )
    })?;
    if response.len() > MAX_OUTPUT {
        return Err(format!(
            "the response exceeds {MAX_OUTPUT} bytes ({} bytes)",
            response.len()
        ));
    }
    Ok(response.into_bytes())
}
