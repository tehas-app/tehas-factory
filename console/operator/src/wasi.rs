//! The WASI 0.2.12 names a component ask may import, linked by hand
//! rather than by a wasi crate: the door gives a run clocks, random and
//! its output streams, nothing else. `wasi:io` answers poll and the
//! streams, `wasi:clocks` the wall clock and a stepped monotonic,
//! `wasi:random` the host's fill, and `wasi:cli` the environment, the
//! exit and the terminal questions. What a run is not given has no
//! definition to link: a component importing a file or a socket fails
//! to link, and the link names the import it could not answer.
//!
//! The output streams reach the run's log the way the null WASI's
//! `fd_write` does: bytes gather in the run's sink, whole lines go to
//! the log port, and the log port keeps the line's and the run's caps
//! (`crate::lines`). The input stream reads as ended: a run has no
//! terminal and no stdin to wait on. The clock timers are refused by
//! name, as the engine's are: a run has no timers to subscribe to.
//!
//! The shapes here are the shapes the probes' guests embed, read from
//! the fixtures (`tests/wasi_laws.rs`): `wasm-tools component wit` of
//! the componentize-js and wit-bindgen builds, which prune each
//! interface to the names the guest calls. A guest that embeds another
//! shape of one of these interfaces fails to link and says so, exactly
//! as a guest that imports a file does.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use wasmtime::component::types::ComponentFunc;
use wasmtime::component::{ResourceType, Val};
use wasmtime::StoreContextMut;

use crate::engine::random;
use crate::imports::{interface, Imports};
use crate::module::{self, Sink};
use crate::run::Run;

/// The version of every WASI interface the door answers. The linker
/// matches semver-compatible import names to it; a guest of another
/// line fails to link, and the refusal names it.
const WASI: &str = "0.2.12";

/// The step of the monotonic clock, the null WASI's own: each read of
/// a run's clock moves it on by ten milliseconds, so a run that times
/// itself twice sees time pass and never sees it run back.
const STEP_NS: u64 = 10 * 1_000_000;

/// The bytes one `check-write` says may go without blocking: the sink
/// always takes them, so the guest never waits.
const CHECK_WRITABLE: u64 = 65_536;

/// Why a subscribe of the clocks is refused, in the engine's own words.
const NO_TIMERS: &str = "a run has no timers";

/// A pollable of a run: handles are numbers the guest round-trips, and
/// every one is always ready, since nothing a run waits on can block.
pub(crate) struct Pollable;
/// The input stream of a run: the one the guest reads, and every read
/// answers at the end of the stream.
pub(crate) struct Input;
/// The standard output of a run, and its standard error: reps 1 and 2,
/// both gathered into the run's sink.
pub(crate) struct Output;
/// The `wasi:io/error` type: named so the streams' types match, and
/// never answered with a value: nothing the door gives a run fails.
pub(crate) struct IoError;
/// The terminals' input and output types: named, and never given.
pub(crate) struct TermIn;
/// See [`TermIn`].
pub(crate) struct TermOut;

/// Links every WASI name of [`WASI`] the door answers to the imports of
/// a run whose data is `T`, gathering the run's output into `sink`. The
/// sink's whole lines go to the run's log when the driver's call ends
/// (the drain `crate::module` keeps for a loaded module's writes too).
pub fn add_wasi<T: 'static>(imports: &mut Imports<T>, sink: Sink) -> wasmtime::Result<()> {
    let made = std::sync::Arc::new(AtomicU32::new(0));
    let face = |name: &str| format!("wasi:{name}@{WASI}");
    // The world's own types first: a driver that names `error` in its
    // signature imports the interface, which answers nothing but must
    // stand for the link to close.
    let types = interface("types")
        .ok_or_else(|| wasmtime::format_err!("the world has no name for types"))?;
    imports.linker_mut().instance(&types)?;
    // The shapes below are the guests' own; see the module's words.

    let mut poll = imports.linker_mut().instance(&face("io/poll"))?;
    poll.resource("pollable", ResourceType::host::<Pollable>(), |_, _| Ok(()))?;
    // The method's own handle arrives as its first parameter and is
    // lent for the call: the block answers nothing and waits for
    // nothing, every pollable being already ready.
    poll.func_new("[method]pollable.block", |mut store, _, params, _| {
        drop_self(&mut store, params)
    })?;
    poll.func_new("poll", |_, _, params, results| {
        // Nothing a run waits on can block: everything it polls is
        // ready at once, and a poll of nothing answers nothing.
        let n = match params.first() {
            Some(Val::List(handles)) => handles.len(),
            _ => 0,
        };
        results[0] = Val::List((0..n as u32).map(Val::U32).collect());
        Ok(())
    })?;

    let mut error = imports.linker_mut().instance(&face("io/error"))?;
    error.resource("error", ResourceType::host::<IoError>(), |_, _| Ok(()))?;

    let mut streams = imports.linker_mut().instance(&face("io/streams"))?;
    streams.resource("input-stream", ResourceType::host::<Input>(), |_, _| Ok(()))?;
    streams.resource("output-stream", ResourceType::host::<Output>(), |_, _| {
        Ok(())
    })?;
    // Every read of the input stream answers at its end: the run has no
    // stdin to fill it. Every write takes its bytes whole into the
    // sink; the log port keeps the run's caps over them. Each method
    // gives back the handle the call lent it (`drop_self`), as the
    // typed host functions do of themselves.
    let read = end_of_stream::<T>;
    streams.func_new("[method]input-stream.read", read)?;
    streams.func_new("[method]input-stream.blocking-read", read)?;
    let made_read = made.clone();
    streams.func_new(
        "[method]input-stream.subscribe",
        move |mut store, _, params, results| {
            drop_self(&mut store, params)?;
            ready(&mut store, &made_read, results)
        },
    )?;
    streams.func_new(
        "[method]output-stream.check-write",
        |mut store, _, params, results| {
            drop_self(&mut store, params)?;
            results[0] = Val::Result(Ok(Some(Box::new(Val::U64(CHECK_WRITABLE)))));
            Ok(())
        },
    )?;
    let sink_write = sink.clone();
    let write =
        move |mut store: Store<'_, T>, _: ComponentFunc, params: &[Val], results: &mut [Val]| {
            drop_self(&mut store, params)?;
            // A write longer than `check-write` answered is refused as
            // the stream error names it, never taken: the guest was
            // told how far it might go without blocking, and the host
            // keeps its word by holding no more than that at once.
            let len = match params.get(1) {
                Some(Val::List(plain)) => plain.len(),
                _ => 0,
            };
            if len as u64 > CHECK_WRITABLE {
                results[0] = stream_error("last-operation-failed", Some("permanent"));
                return Ok(());
            }
            let bytes = match params.get(1) {
                Some(Val::List(plain)) => plain
                    .iter()
                    .map(|b| match b {
                        Val::U8(byte) => *byte,
                        _ => 0,
                    })
                    .collect::<Vec<u8>>(),
                _ => Vec::new(),
            };
            // What passes the sink's bound is left, the way the log
            // port leaves what passes the run's total: the write
            // answers well and the bytes never stand in the host.
            let _ = module::push(&sink_write, &bytes);
            // The guest's own shape: `write` answers with no payload, the
            // sink having taken what it could.
            results[0] = Val::Result(Ok(None));
            Ok(())
        };
    streams.func_new("[method]output-stream.write", write.clone())?;
    streams.func_new("[method]output-stream.blocking-write-and-flush", write)?;
    let flush = flush::<T>;
    streams.func_new("[method]output-stream.flush", flush)?;
    streams.func_new("[method]output-stream.blocking-flush", flush)?;
    let made_write = made.clone();
    streams.func_new(
        "[method]output-stream.subscribe",
        move |mut store, _, params, results| {
            drop_self(&mut store, params)?;
            ready(&mut store, &made_write, results)
        },
    )?;

    let mut clocks = imports
        .linker_mut()
        .instance(&face("clocks/monotonic-clock"))?;
    clocks.func_wrap("now", |mut store: Store<'_, T>, ()| {
        Ok((store.data_mut().steady(STEP_NS),))
    })?;
    let no_timers = no_timers::<T>;
    clocks.func_new("subscribe-instant", no_timers)?;
    clocks.func_new("subscribe-duration", no_timers)?;
    let mut wall = imports.linker_mut().instance(&face("clocks/wall-clock"))?;
    wall.func_new("now", |_, _, _, results| {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        results[0] = Val::Record(vec![
            ("seconds".to_string(), Val::U64(at.as_secs())),
            ("nanoseconds".to_string(), Val::U32(at.subsec_nanos())),
        ]);
        Ok(())
    })?;

    let mut rng = imports.linker_mut().instance(&face("random/random"))?;
    rng.func_new("get-random-bytes", |_, _, params, results| {
        let len = match params.first() {
            Some(Val::U64(len)) => *len,
            _ => 0,
        };
        if len > crate::engine::RANDOM_MAX {
            wasmtime::bail!(
                "{len} random bytes asked at once, over {}",
                crate::engine::RANDOM_MAX
            );
        }
        let mut bytes = vec![0u8; len as usize];
        random(&mut bytes)?;
        results[0] = Val::List(bytes.into_iter().map(Val::U8).collect());
        Ok(())
    })?;
    rng.func_new("get-random-u64", |_, _, _, results| {
        let mut bytes = [0u8; 8];
        random(&mut bytes)?;
        results[0] = Val::U64(u64::from_le_bytes(bytes));
        Ok(())
    })?;

    // The cli set: one environment of nothing, one exit the run names,
    // and the three standard streams of the run's own.
    let mut env = imports.linker_mut().instance(&face("cli/environment"))?;
    env.func_new("get-environment", |_, _, _, results| {
        results[0] = Val::List(Vec::new());
        Ok(())
    })?;
    env.func_new("get-arguments", |_, _, _, results| {
        results[0] = Val::List(Vec::new());
        Ok(())
    })?;
    let mut exit = imports.linker_mut().instance(&face("cli/exit"))?;
    exit.func_new("exit", |_, _, params, _| {
        // The code the run ended with, read from its status; the error
        // ends the run as a Failed the door already names.
        let code = match params.first() {
            Some(Val::Result(Err(Some(boxed)))) => match **boxed {
                Val::U32(code) => code,
                _ => 0,
            },
            Some(Val::Result(Ok(_))) => 0,
            _ => 0,
        };
        Err(wasmtime::format_err!(
            "the run ended by exit with code {code}"
        ))
    })?;
    exit.func_new("exit-with-code", |_, _, params, _| {
        let code = match params.first() {
            Some(Val::U8(code)) => *code,
            _ => 0,
        };
        Err(wasmtime::format_err!(
            "the run ended by exit with code {code}"
        ))
    })?;
    let mut stdout = imports.linker_mut().instance(&face("cli/stdout"))?;
    stdout.func_new("get-stdout", |mut store, _, _, results| {
        results[0] = Val::Resource(
            wasmtime::component::Resource::<Output>::new_own(1)
                .try_into_resource_any(&mut store)?,
        );
        Ok(())
    })?;
    let mut stderr = imports.linker_mut().instance(&face("cli/stderr"))?;
    stderr.func_new("get-stderr", |mut store, _, _, results| {
        results[0] = Val::Resource(
            wasmtime::component::Resource::<Output>::new_own(2)
                .try_into_resource_any(&mut store)?,
        );
        Ok(())
    })?;
    let mut stdin = imports.linker_mut().instance(&face("cli/stdin"))?;
    stdin.func_new("get-stdin", |mut store, _, _, results| {
        results[0] = Val::Resource(
            wasmtime::component::Resource::<Input>::new_own(1).try_into_resource_any(&mut store)?,
        );
        Ok(())
    })?;

    // The terminals: the types stand, and every question about them
    // answers none. A guest that tries to use one asks of a method the
    // door never gave, and fails to link.
    let mut inst = imports.linker_mut().instance(&face("cli/terminal-input"))?;
    inst.resource("terminal-input", ResourceType::host::<TermIn>(), |_, _| {
        Ok(())
    })?;
    let mut inst = imports
        .linker_mut()
        .instance(&face("cli/terminal-output"))?;
    inst.resource(
        "terminal-output",
        ResourceType::host::<TermOut>(),
        |_, _| Ok(()),
    )?;
    let mut get = |name: &str, item: &str| -> wasmtime::Result<()> {
        let mut inst = imports.linker_mut().instance(&face(name))?;
        inst.func_new(item, |_, _, _, results| {
            results[0] = Val::Option(None);
            Ok(())
        })?;
        Ok(())
    };
    get("cli/terminal-stdin", "get-terminal-stdin")?;
    get("cli/terminal-stdout", "get-terminal-stdout")?;
    get("cli/terminal-stderr", "get-terminal-stderr")?;
    Ok(())
}

/// The store of a WASI call: a run's store, of the run's data.
type Store<'a, T> = StoreContextMut<'a, Run<T>>;

/// A method gives back the handle the call lent it: the dynamic host
/// functions do by hand what the typed ones do of themselves, or the
/// call would end with a borrow still held.
fn drop_self<T: 'static>(store: &mut Store<'_, T>, params: &[Val]) -> wasmtime::Result<()> {
    if let Some(Val::Resource(any)) = params.first() {
        any.drop_borrow(store)?;
    }
    Ok(())
}

/// The stream error of a refusal: the `closed` case for a stream that
/// will take no more, and `last-operation-failed` with the error-code
/// of the operation that failed.
fn stream_error(case: &str, code: Option<&str>) -> Val {
    Val::Result(Err(Some(Box::new(Val::Variant(
        case.to_string(),
        code.map(|c| Box::new(Val::Enum(c.to_string()))),
    )))))
}

/// A read of the input stream, answered at its end.
fn end_of_stream<T: 'static>(
    mut store: Store<'_, T>,
    _: ComponentFunc,
    params: &[Val],
    results: &mut [Val],
) -> wasmtime::Result<()> {
    drop_self(&mut store, params)?;
    // The end of the stream is the `closed` case of its error, not an
    // empty read: a guest reads an empty list as "none now, ask again"
    // and would ask forever.
    results[0] = stream_error("closed", None);
    Ok(())
}

/// A flush of an output stream: the sink holds no state that waits, so
/// the flush has nothing left to do.
fn flush<T: 'static>(
    mut store: Store<'_, T>,
    _: ComponentFunc,
    params: &[Val],
    results: &mut [Val],
) -> wasmtime::Result<()> {
    drop_self(&mut store, params)?;
    results[0] = Val::Result(Ok(None));
    Ok(())
}

/// A subscribe of the clocks: refused by name, as the engine's are.
fn no_timers<T: 'static>(
    _: Store<'_, T>,
    _: ComponentFunc,
    params: &[Val],
    _: &mut [Val],
) -> wasmtime::Result<()> {
    let when = match params.first() {
        Some(Val::U64(when)) => *when,
        _ => 0,
    };
    Err(wasmtime::format_err!(
        "{NO_TIMERS}: subscribe of a clock at instant {when}"
    ))
}

/// The own handle of a pollable made now: every pollable is ready, so
/// nothing but its number is kept.
fn ready<T: 'static>(
    store: &mut Store<'_, T>,
    made: &AtomicU32,
    results: &mut [Val],
) -> wasmtime::Result<()> {
    let rep = made.fetch_add(1, Ordering::Relaxed);
    results[0] = Val::Resource(
        wasmtime::component::Resource::<Pollable>::new_own(rep).try_into_resource_any(store)?,
    );
    Ok(())
}
