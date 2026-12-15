//! The plugin engine (plugin spec 2.0.0, part 1): StarlingMonkey as one
//! component of the plugin world, into which a plugin's JavaScript is
//! loaded as text, one script an instance. The release carries its bytes
//! (`libexec/engine/engine.wasm`) and the repository pins their sha256
//! (`api/engine/pin`); the operator compiles no other.
//!
//! It asks the operator for more than the plugin world: random bytes, the
//! wall clock and a steady clock. The steady clock is a counter that moves
//! 10 ms each time it is read, so what the engine's collector does, and the
//! memory a run takes, depend on the run and not on how busy the host is.
//! There are no timers.

use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use tehas_core::sum::sha256_hex;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::bindings::tehas::plugin::wasm::Module;
use wasmtime::component::{Component, ComponentType, Lower, Resource, ResourceType};
use wasmtime::StoreContextMut;

use crate::imports::{interface, Imports};
use crate::run::{Exports, Operator, Run};

/// The pin, `key=value` lines among its comments.
const PIN: &str = include_str!("../../../api/engine/pin");

/// The most bytes read of an engine file: the pinned one is 14 MB.
const ENGINE_MAX: u64 = 64 << 20;

/// What the steady clock moves on by at each read, in nanoseconds.
const STEP: u64 = 10_000_000;

/// The most random bytes one call gives: the world's own cap on a call of
/// `crypto.getRandomValues`.
const RANDOM_MAX: u64 = 65_536;

const LOADER: &str = "jco:script-engine/script-loader@0.1.0";
const RANDOM: &str = "wasi:random/random@0.2.12";
const WALL_CLOCK: &str = "wasi:clocks/wall-clock@0.2.12";
const STEADY_CLOCK: &str = "wasi:clocks/monotonic-clock@0.2.12";
const POLL: &str = "wasi:io/poll@0.2.12";

/// The engine, compiled once for every run of an operator.
pub struct Script {
    component: Component,
}

impl Script {
    /// The engine at `path`, held to the pin and compiled for `operator`.
    /// Compiling takes many seconds of one processor.
    pub fn open(operator: &Operator, path: &Path) -> Result<Script, String> {
        let shown = path.display();
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(ENGINE_MAX + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("the engine {shown} does not read: {e}"))?;
        let (got, want) = (sha256_hex(&bytes), pinned());
        if got != want {
            return Err(format!(
                "the engine {shown} is not the one api/engine/pin names: its sha256 is {got}, not {want}"
            ));
        }
        let component = Component::new(operator.engine(), &bytes)
            .map_err(|e| format!("the engine {shown} does not compile: {e}"))?;
        Ok(Script { component })
    }

    pub(crate) fn component(&self) -> &Component {
        &self.component
    }
}

/// The sha256 the pin names. The pin is in the program, and a test reads
/// it, so one without the line never ships.
fn pinned() -> &'static str {
    PIN.lines()
        .find_map(|l| l.strip_prefix("sha256="))
        .unwrap_or("no sha256 in the pin")
}

/// Loads `source` into a run's fresh instance, under `name`, which the
/// engine's own errors use. The outer error is the run's failure, the inner
/// why the engine would not take the script.
pub(crate) fn load<T: 'static>(
    exports: &mut Exports<'_, T>,
    name: &str,
    source: &str,
) -> wasmtime::Result<Result<(), String>> {
    exports
        .call_in::<(&str, &str), (Result<(), String>,)>(LOADER, "load", (name, source))
        .map(|(loaded,)| loaded)
}

#[derive(ComponentType, Lower)]
#[component(record)]
struct Datetime {
    seconds: u64,
    nanoseconds: u32,
}

/// The host's side of `pollable`, of which it never makes one.
struct Pollable;

/// Links what the engine imports beside the functions of the world.
pub(crate) fn add_engine<T: 'static>(imports: &mut Imports<T>) -> wasmtime::Result<()> {
    let linker = imports.linker_mut();
    // Types alone, which the engine names and calls nothing of.
    linker.instance(&world("types")?)?;

    linker.instance(RANDOM)?.func_wrap(
        "get-random-bytes",
        |_: StoreContextMut<'_, Run<T>>, (len,): (u64,)| {
            if len > RANDOM_MAX {
                wasmtime::bail!("{len} random bytes asked at once, over {RANDOM_MAX}");
            }
            let mut bytes = vec![0u8; len as usize];
            random(&mut bytes)?;
            Ok((bytes,))
        },
    )?;
    linker.instance(RANDOM)?.func_wrap(
        "get-random-u64",
        |_: StoreContextMut<'_, Run<T>>, ()| {
            let mut bytes = [0u8; 8];
            random(&mut bytes)?;
            Ok((u64::from_le_bytes(bytes),))
        },
    )?;

    linker
        .instance(WALL_CLOCK)?
        .func_wrap("now", |_: StoreContextMut<'_, Run<T>>, ()| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
            Ok((Datetime {
                seconds: now.as_secs(),
                nanoseconds: now.subsec_nanos(),
            },))
        })?;

    linker
        .instance(POLL)?
        .resource("pollable", ResourceType::host::<Pollable>(), |_, _| Ok(()))?;
    let mut clock = linker.instance(STEADY_CLOCK)?;
    clock.func_wrap("now", |mut run: StoreContextMut<'_, Run<T>>, ()| {
        Ok((run.data_mut().steady(STEP),))
    })?;
    clock.func_wrap("resolution", |_: StoreContextMut<'_, Run<T>>, ()| {
        Ok((STEP,))
    })?;
    for timer in ["subscribe-instant", "subscribe-duration"] {
        clock.func_wrap(
            timer,
            |_: StoreContextMut<'_, Run<T>>,
             (_,): (u64,)|
             -> wasmtime::Result<(Resource<Pollable>,)> {
                wasmtime::bail!("a run has no timers")
            },
        )?;
    }
    Ok(())
}

/// Links `wasm` for the engine, which names its `module` resource: loading
/// one answers that modules are not linked yet, so none is ever held.
pub(crate) fn add_modules_standin<T: 'static>(imports: &mut Imports<T>) -> wasmtime::Result<()> {
    type Answer<R> = wasmtime::Result<(Result<R, Error>,)>;
    fn absent<R>() -> Answer<R> {
        Ok((Err(Error::Unavailable(
            crate::service::NO_MODULES.to_string(),
        )),))
    }
    let mut wasm = imports.linker_mut().instance(&world("wasm")?)?;
    wasm.resource("module", ResourceType::host::<Module>(), |_, _| Ok(()))?;
    wasm.func_wrap("load", |_: StoreContextMut<'_, Run<T>>, (_,): (String,)| {
        absent::<Resource<Module>>()
    })?;
    type Held = Resource<Module>;
    wasm.func_wrap(
        "[method]module.call",
        |_: StoreContextMut<'_, Run<T>>, (_, _, _): (Held, String, Vec<f64>)| absent::<Vec<f64>>(),
    )?;
    wasm.func_wrap(
        "[method]module.copy-in",
        |_: StoreContextMut<'_, Run<T>>, (_, _, _): (Held, u32, Vec<u8>)| absent::<()>(),
    )?;
    wasm.func_wrap(
        "[method]module.copy-out",
        |_: StoreContextMut<'_, Run<T>>, (_, _, _): (Held, u32, u32)| absent::<Vec<u8>>(),
    )
}

fn world(name: &str) -> wasmtime::Result<String> {
    interface(name).ok_or_else(|| wasmtime::format_err!("the world has no name for {name}"))
}

/// Fills `bytes` from the kernel.
fn random(bytes: &mut [u8]) -> wasmtime::Result<()> {
    let mut at = 0;
    while at < bytes.len() {
        at += rustix::rand::getrandom(&mut bytes[at..], rustix::rand::GetRandomFlags::empty())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pin_names_one_sha256() {
        let of: Vec<&str> = PIN.lines().filter(|l| l.starts_with("sha256=")).collect();
        assert_eq!(of, [format!("sha256={}", pinned())]);
        assert!(pinned().len() == 64 && pinned().bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn an_engine_that_is_not_the_pinned_one_is_never_compiled() {
        let operator = Operator::new(1).expect("an operator");
        let keep = tempfile::tempdir().expect("a place");
        let file = keep.path().join("engine.wasm");
        let why = |path: &Path| Script::open(&operator, path).err().expect("it is refused");
        assert!(
            why(&file).contains("does not read"),
            "a file that is not there"
        );
        std::fs::write(&file, "(component)").expect("the file stands");
        assert!(why(&file).contains("is not the one api/engine/pin names"));
    }
}
