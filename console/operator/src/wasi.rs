//! The WASI 0.2.12 names a component ask may import, linked by hand
//! rather than by a wasi crate: the door gives a run clocks, random and
//! its output streams, nothing else. `wasi:io` answers poll and the
//! streams, `wasi:clocks` the wall clock and a stepped monotonic,
//! `wasi:random` the host's fill, and `wasi:cli` the environment, the
//! exit and the terminal questions. What a run is not given has no
//! definition to link: a component importing a file or a socket fails
//! to link, and the link names the import it could not answer.
//!
//! Every host function is linked typed, as the engine's own are: its
//! Rust signature carries the WIT type, and the link compares that with
//! the shape the component declares before the run begins. A component
//! that names one of these interfaces with the wrong shape — a
//! `get-environment` with no answer, say — fails to link and says so;
//! a host function is never reached by a call its type does not fit.
//! A typed method gives back the handle the call lent it of itself,
//! borrows included.
//!
//! The output streams reach the run's log the way the null WASI's
//! `fd_write` does: bytes gather in the run's sink, whole lines go to
//! the log port, and the log port keeps the line's and the run's caps
//! (`crate::lines`). The input stream reads as ended: a run has no
//! terminal and no stdin to wait on. The clock timers are refused by
//! name, as the engine's are: a run has no timers to subscribe to.
//!
//! The shapes here are the shapes the probes' guests embed, read from
//! the fixtures (`tests/it/wasi_laws.rs`): `wasm-tools component wit` of
//! the componentize-js and wit-bindgen builds, which prune each
//! interface to the names the guest calls.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use wasmtime::component::{ComponentType, Lower, Resource, ResourceType};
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

/// The error a stream's call answers with, the variant the line's WIT
/// declares: the handle of a `wasi:io/error` for an operation that
/// failed, or the end of a stream that will take no more. The door
/// makes one of these only for a write longer than `check-write`
/// allowed; the shape is compared with the one the component declares,
/// so the case names here are the names of the WIT.
#[derive(ComponentType, Lower)]
#[component(variant)]
pub(crate) enum StreamError {
    #[component(name = "last-operation-failed")]
    LastOperationFailed(Resource<IoError>),
    #[component(name = "closed")]
    Closed,
}

/// The `wasi:clocks/wall-clock` datetime, the fields the WIT names.
#[derive(ComponentType, Lower)]
#[component(record)]
struct DateTime {
    seconds: u64,
    nanoseconds: u32,
}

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
    // A method's handle is its first parameter and is lent for the
    // call: the typed link gives it back of itself. The block answers
    // nothing and waits for nothing, every pollable being already
    // ready.
    poll.func_wrap(
        "[method]pollable.block",
        |_: StoreContextMut<'_, Run<T>>, (_pollable,): (Resource<Pollable>,)| Ok(()),
    )?;
    poll.func_wrap(
        "poll",
        |_: StoreContextMut<'_, Run<T>>, (lists,): (Vec<Resource<Pollable>>,)| {
            // Nothing a run waits on can block: everything it polls is
            // ready at once. The handles the list lent are given back as
            // the typed answer returns.
            let ready = (0..lists.len() as u32).collect::<Vec<u32>>();
            Ok((ready,))
        },
    )?;

    let mut error = imports.linker_mut().instance(&face("io/error"))?;
    error.resource("error", ResourceType::host::<IoError>(), |_, _| Ok(()))?;
    // The one thing a guest can ask of the door's error: its words, in
    // the name the interface gives them (wasi:io/error 0.2's
    // to-debug-string). The door makes an error only for a write the
    // stream refused, and this is what it says of itself.
    error.func_wrap(
        "[method]error.to-debug-string",
        |_: StoreContextMut<'_, Run<T>>, (_err,): (Resource<IoError>,)| {
            Ok(("the write was longer than check-write answered".to_string(),))
        },
    )?;

    let mut streams = imports.linker_mut().instance(&face("io/streams"))?;
    // The error stands here as well: the stream-error variant names its
    // handle, and a guest that prunes the `wasi:io/error` import of its
    // own still declares the one type the streams' answers carry.
    streams.resource("error", ResourceType::host::<IoError>(), |_, _| Ok(()))?;
    streams.resource("input-stream", ResourceType::host::<Input>(), |_, _| Ok(()))?;
    streams.resource("output-stream", ResourceType::host::<Output>(), |_, _| {
        Ok(())
    })?;
    // Every read of the input stream answers at its end: the run has no
    // stdin to fill it. The end of the stream is the `closed` case of
    // its error, not an empty read: a guest reads an empty list as
    // "none now, ask again" and would ask forever.
    let read = |_: StoreContextMut<'_, Run<T>>,
                (_stream, _len): (Resource<Input>, u64)|
     -> wasmtime::Result<(Result<Vec<u8>, StreamError>,)> {
        Ok((Err(StreamError::Closed),))
    };
    streams.func_wrap("[method]input-stream.read", read)?;
    streams.func_wrap("[method]input-stream.blocking-read", read)?;
    let made_read = made.clone();
    streams.func_wrap(
        "[method]input-stream.subscribe",
        move |_: StoreContextMut<'_, Run<T>>, (_stream,): (Resource<Input>,)| ready(&made_read),
    )?;
    streams.func_wrap(
        "[method]output-stream.check-write",
        |_: StoreContextMut<'_, Run<T>>,
         (_stream,): (Resource<Output>,)|
         -> wasmtime::Result<(Result<u64, StreamError>,)> { Ok((Ok(CHECK_WRITABLE),)) },
    )?;
    let sink_write = sink.clone();
    let write = move |_: StoreContextMut<'_, Run<T>>,
                      (_stream, contents): (Resource<Output>, Vec<u8>)|
          -> wasmtime::Result<(Result<(), StreamError>,)> {
        // A write longer than `check-write` answered is refused as the
        // stream error names it, never taken: the guest was told how
        // far it might go without blocking, and the host keeps its
        // word by holding no more than that at once.
        if contents.len() as u64 > CHECK_WRITABLE {
            // The handle of the door's one error shape: its words are
            // the `to-debug-string` answer above, the only question a
            // guest may ask of it.
            let err = Resource::<IoError>::new_own(1);
            return Ok((Err(StreamError::LastOperationFailed(err)),));
        }
        // What passes the sink's bound is left, the way the log port
        // leaves what passes the run's total: the write answers well
        // and the bytes never stand in the host.
        let _ = module::push(&sink_write, &contents);
        Ok((Ok(()),))
    };
    streams.func_wrap("[method]output-stream.write", write.clone())?;
    streams.func_wrap("[method]output-stream.blocking-write-and-flush", write)?;
    let flush = |_: StoreContextMut<'_, Run<T>>,
                 (_stream,): (Resource<Output>,)|
     -> wasmtime::Result<(Result<(), StreamError>,)> {
        // The sink holds no state that waits, so the flush has nothing
        // left to do.
        Ok((Ok(()),))
    };
    streams.func_wrap("[method]output-stream.flush", flush)?;
    streams.func_wrap("[method]output-stream.blocking-flush", flush)?;
    let made_write = made.clone();
    streams.func_wrap(
        "[method]output-stream.subscribe",
        move |_: StoreContextMut<'_, Run<T>>, (_stream,): (Resource<Output>,)| ready(&made_write),
    )?;

    let mut clocks = imports
        .linker_mut()
        .instance(&face("clocks/monotonic-clock"))?;
    clocks.func_wrap("now", |mut store: StoreContextMut<'_, Run<T>>, ()| {
        Ok((store.data_mut().steady(STEP_NS),))
    })?;
    for timer in ["subscribe-instant", "subscribe-duration"] {
        let no_timers = |_: StoreContextMut<'_, Run<T>>,
                         (when,): (u64,)|
         -> wasmtime::Result<(Resource<Pollable>,)> {
            wasmtime::bail!("{NO_TIMERS}: subscribe of a clock at instant {when}")
        };
        clocks.func_wrap(timer, no_timers)?;
    }
    let mut wall = imports.linker_mut().instance(&face("clocks/wall-clock"))?;
    wall.func_wrap("now", |_: StoreContextMut<'_, Run<T>>, ()| {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Ok((DateTime {
            seconds: at.as_secs(),
            nanoseconds: at.subsec_nanos(),
        },))
    })?;

    let mut rng = imports.linker_mut().instance(&face("random/random"))?;
    rng.func_wrap(
        "get-random-bytes",
        |_: StoreContextMut<'_, Run<T>>, (len,): (u64,)| {
            if len > crate::engine::RANDOM_MAX {
                wasmtime::bail!(
                    "{len} random bytes asked at once, over {}",
                    crate::engine::RANDOM_MAX
                );
            }
            let mut bytes = vec![0u8; len as usize];
            random(&mut bytes)?;
            Ok((bytes,))
        },
    )?;
    rng.func_wrap("get-random-u64", |_: StoreContextMut<'_, Run<T>>, ()| {
        let mut bytes = [0u8; 8];
        random(&mut bytes)?;
        Ok((u64::from_le_bytes(bytes),))
    })?;

    // The cli set: one environment of nothing, one exit the run names,
    // and the three standard streams of the run's own.
    let mut env = imports.linker_mut().instance(&face("cli/environment"))?;
    env.func_wrap("get-environment", |_: StoreContextMut<'_, Run<T>>, ()| {
        Ok((Vec::<(String, String)>::new(),))
    })?;
    env.func_wrap("get-arguments", |_: StoreContextMut<'_, Run<T>>, ()| {
        Ok((Vec::<String>::new(),))
    })?;
    let mut exit = imports.linker_mut().instance(&face("cli/exit"))?;
    exit.func_wrap(
        "exit",
        |_: StoreContextMut<'_, Run<T>>, (status,): (Result<(), ()>,)| -> wasmtime::Result<()> {
            // The status has no payloads, so the code is read from its
            // case alone: ok ends with 0, err with 1. An exit taken in
            // the middle of the driver's call is an end before the
            // answer: the run is Failed for having none, and says so in
            // those words, with the code it named beside them.
            let code = match status {
                Ok(()) => 0,
                Err(()) => 1,
            };
            Err(wasmtime::format_err!(
                "the run ended by exit before answering, with code {code}"
            ))
        },
    )?;
    exit.func_wrap(
        "exit-with-code",
        |_: StoreContextMut<'_, Run<T>>, (code,): (u8,)| -> wasmtime::Result<()> {
            Err(wasmtime::format_err!(
                "the run ended by exit before answering, with code {code}"
            ))
        },
    )?;
    let mut stdout = imports.linker_mut().instance(&face("cli/stdout"))?;
    stdout.func_wrap("get-stdout", |_: StoreContextMut<'_, Run<T>>, ()| {
        Ok((Resource::<Output>::new_own(1),))
    })?;
    let mut stderr = imports.linker_mut().instance(&face("cli/stderr"))?;
    stderr.func_wrap("get-stderr", |_: StoreContextMut<'_, Run<T>>, ()| {
        Ok((Resource::<Output>::new_own(2),))
    })?;
    let mut stdin = imports.linker_mut().instance(&face("cli/stdin"))?;
    stdin.func_wrap("get-stdin", |_: StoreContextMut<'_, Run<T>>, ()| {
        Ok((Resource::<Input>::new_own(1),))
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
    let mut inst = imports.linker_mut().instance(&face("cli/terminal-stdin"))?;
    inst.func_wrap(
        "get-terminal-stdin",
        |_: StoreContextMut<'_, Run<T>>, ()| Ok((None::<Resource<TermIn>>,)),
    )?;
    let mut inst = imports
        .linker_mut()
        .instance(&face("cli/terminal-stdout"))?;
    inst.func_wrap(
        "get-terminal-stdout",
        |_: StoreContextMut<'_, Run<T>>, ()| Ok((None::<Resource<TermOut>>,)),
    )?;
    let mut inst = imports
        .linker_mut()
        .instance(&face("cli/terminal-stderr"))?;
    inst.func_wrap(
        "get-terminal-stderr",
        |_: StoreContextMut<'_, Run<T>>, ()| Ok((None::<Resource<TermOut>>,)),
    )?;
    Ok(())
}

/// The own handle of a pollable made now: every pollable is ready, so
/// nothing but its number is kept.
fn ready(made: &AtomicU32) -> wasmtime::Result<(Resource<Pollable>,)> {
    let rep = made.fetch_add(1, Ordering::Relaxed);
    Ok((Resource::<Pollable>::new_own(rep),))
}
