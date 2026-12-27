//! The module engine of part 1.1: what `wasm.load` answers and what
//! `run.module` runs. The operator reads no repository: the ask carries the
//! modules of the manifest, and these rows answer only the modules of the
//! run's own ask, by name; any other name is the named `missing` refusal.
//! Each loaded module is its own wasmtime instance of the run's own store,
//! so the run's memory cap, fuel and epoch cover it, and it shares no
//! memory, no table and no global with the engine, another module or
//! another run; a `run.module` program shares even the store with nothing.
//!
//! The audit of part 1.1, `audit`, runs before a module compiles, here and
//! in vetting alike (R1: one owner): a module validates, holds its name
//! section, and imports nothing outside the pure-compute set. Instantiation
//! then gives it exactly that set and nothing else: no imports, `env.abort`
//! which traps, and the null WASI preview 1: `fd_write` of 1 and 2 to the
//! run's log (or, for a `run.module` program, 1 to its answer's stdout),
//! `random_get` from the operator, `clock_time_get` monotonic only, and
//! `proc_exit` which ends the program with its code. An import of another
//! name is refused by name, never given. A loaded module runs no entry: it
//! holds no start section, and `run.module` alone calls a module's
//! `_start`, with no arguments and no environment. A module's calls carry
//! only numbers; its memory is reached only through `copy-in` and
//! `copy-out`, and `alloc` and the packing of a pointer and a length
//! belong to the module's own exports, which a `call` reaches like any
//! other.
//!
//! A `run.module` program runs on a store of its own, made for it and
//! ended by it: a `proc_exit` is a trap, and a trap on the run's store
//! would end the run itself, so the program's end must not touch it. The
//! run's fuel is handed to the program and comes back with what is left:
//! one budget, spent in turn.
//!
//! The rows answer on the run's own thread, so the run's limits hold them:
//! unlike the rows of `hostfns`, none of theirs spawns onto a deadline
//! thread. Each counts itself against the run's cap of host calls when it
//! makes a call; a refusal answered before a call is made counts nothing.
//!
//! A run keeps each module it compiled, by the name in its ask ([`Entries`]
//! is the key set): a repeated `wasm.load` or `run.module` of one name
//! compiles nothing, and the run's children use the same kept set. The
//! run keeps its refusals the same way: bytes the engine refused answer
//! the next load of that name with the same words, with no place and no
//! compile, so a run cannot be made to compile refused bytes again and
//! again. Only refusals that belong to the bytes are kept: a shortage
//! of the host is tried again. The kept sets end with the run. Compiles
//! themselves are capped across all runs at [`MODULE_COMPILES_MAX`] at
//! once ([`ModuleCompiles`]): a run whose compile finds no place waits
//! for one, but never past its own time, and starts no compile when
//! none is left. A run can pass its time by at most one module compile,
//! the one whose place it held.

use std::collections::BTreeMap;
use std::fmt;
#[cfg(any(test, feature = "testing"))]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tehas_core::plugin::door::ModuleBytes;
use tehas_plugin_api::bindings::tehas::plugin::run::Exit;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::bindings::tehas::plugin::wasm::Module as Handle;
use tehas_plugin_api::grant::EntryPath;
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::Log;
use wasmparser::{Parser, Payload, TypeRef, Validator, WasmFeatures};
use wasmtime::component::{Resource, ResourceType};
use wasmtime::{
    AsContextMut, Caller, Engine, Extern, ExternType, Func, Instance, Module, Store,
    StoreContextMut, Val, ValType,
};

use crate::engine::{random, RANDOM_MAX, STEP};
use crate::imports::{interface, Imports};
use crate::limits::Memory;
use crate::run::Run;

/// The null WASI preview 1 of part 1.1: no preopened directories and no
/// sockets, output to 1 and 2 logged, random and a monotonic clock from
/// the operator, and an exit that traps.
const WASI: &str = "wasi_snapshot_preview1";
const WASI_CALLS: [&str; 4] = ["fd_write", "random_get", "clock_time_get", "proc_exit"];

/// The errors of preview 1 that the null set answers with.
const EBADF: i32 = 8;
const EFAULT: i32 = 14;
const EINVAL: i32 = 22;
const E2BIG: i32 = 1;

/// The most bytes one `fd_write` gathers: a host write has a file's cap,
/// as the log line's holds. Past it the call answers `E2BIG` with what
/// fit written.
const WRITE_MAX: usize = 1 << 20;

/// The most bytes a `run.module` program's answer carries on stdout.
const STDOUT_MAX: usize = 1 << 20;

/// The one clock of the null set: monotonic.
const CLOCK_MONOTONIC: i32 = 1;

/// Why a `run.module` program ended by `proc_exit`, which the row turns
/// into the exit it answers; any other trap ends the run.
#[derive(Debug)]
struct ProcExit(i32);

impl fmt::Display for ProcExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the program exited with {}", self.0)
    }
}

impl std::error::Error for ProcExit {}

/// The modules one ask carried, by the name the manifest gives each. The
/// rows answer only these; the operator reads no repository and no pin.
#[derive(Clone, Default)]
pub struct Entries(Arc<BTreeMap<String, Vec<u8>>>);

impl Entries {
    /// The ask's modules, keyed by name.
    pub fn of(modules: &[ModuleBytes]) -> Entries {
        Entries(Arc::new(
            modules
                .iter()
                .map(|m| (m.name.clone(), m.bytes.clone()))
                .collect(),
        ))
    }
}

/// The most module compiles this operator may have running at once,
/// across all runs: room for two runs to come up at once, and the bound
/// on what any number of loading runs can hold in Cranelift's hands at
/// one moment. A run whose compile finds no place waits for one, but
/// never past its own time: a run can pass its time by at most one
/// module compile, the one whose place it held when its time came.
pub(crate) const MODULE_COMPILES_MAX: usize = 2;

/// The module compiles of one operator: the places under
/// [`MODULE_COMPILES_MAX`], the count of compiles it has done, and the
/// laws' stand-in for a slow machine. A place frees on every way out of
/// a compile, a panic among them, and a waiting run wakes on the
/// [`Condvar`] the moment one frees; no waiting is a polling loop.
#[derive(Default)]
pub(crate) struct ModuleCompiles {
    at: Mutex<usize>,
    freed: Condvar,
    /// The counters of the laws, one cell of each: the run writes them
    /// and reads nothing. With the feature off the cells are gone and
    /// the notes below are nothing.
    #[cfg(any(test, feature = "testing"))]
    laws: ModuleLawCounters,
}

/// What the laws read of the module compiles: the compiles begun and
/// the compiles that ended well, the most seen in flight at one
/// moment, and the law's wait before `Module::new` (the stand-in for a
/// slow machine). The door of an instance sets none of them.
#[cfg(any(test, feature = "testing"))]
#[derive(Default)]
struct ModuleLawCounters {
    attempted: AtomicUsize,
    compiled: AtomicUsize,
    peak: AtomicUsize,
    delay: AtomicU64,
}

/// One compile's place in the caps: freed when the compile ends,
/// however it ended, which is what holds [`MODULE_COMPILES_MAX`] past
/// the panic of a compile that never answered.
pub(crate) struct ModulePlace<'a> {
    set: &'a ModuleCompiles,
}

impl Drop for ModulePlace<'_> {
    fn drop(&mut self) {
        let mut at = self.set.at.lock().unwrap_or_else(PoisonError::into_inner);
        *at -= 1;
        self.set.freed.notify_all();
    }
}

impl ModuleCompiles {
    /// Take the place of one module compile, waiting for one to free
    /// no longer than `left`, the time left to the asking run: None
    /// when the run is out of time, or goes out of time while it
    /// waits, so a run that has no time left starts no compile.
    pub(crate) fn take(&self, left: Duration) -> Option<ModulePlace<'_>> {
        let mut at = self.at.lock().unwrap_or_else(PoisonError::into_inner);
        let ends = Instant::now() + left;
        while *at >= MODULE_COMPILES_MAX {
            let now = Instant::now();
            if now >= ends {
                return None;
            }
            let (guard, wait) = self
                .freed
                .wait_timeout(at, ends - now)
                .unwrap_or_else(PoisonError::into_inner);
            at = guard;
            if wait.timed_out() && Instant::now() >= ends {
                return None;
            }
        }
        // The clock is read again before the compile starts: none left,
        // no compile. This is the bound of the one compile a run may
        // pass its time by: the one whose place it held.
        if Instant::now() >= ends {
            return None;
        }
        *at += 1;
        self.note_peak(*at);
        Some(ModulePlace { set: self })
    }

    /// A compile of these places has begun: the number the laws read
    /// to count attempts, refused ones among them, not only the
    /// compiles that ended well.
    pub(crate) fn note_attempted(&self) {
        #[cfg(any(test, feature = "testing"))]
        self.laws.attempted.fetch_add(1, Ordering::Relaxed);
    }

    /// How many compiles have begun, refused ones among them.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn attempted(&self) -> usize {
        self.laws.attempted.load(Ordering::Relaxed)
    }

    /// A compile of these places has ended well.
    pub(crate) fn note_compiled(&self) {
        #[cfg(any(test, feature = "testing"))]
        self.laws.compiled.fetch_add(1, Ordering::Relaxed);
    }

    /// How many compiles have ended well: the number the laws read to
    /// see a repeated load compiled nothing.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn compiled(&self) -> usize {
        self.laws.compiled.load(Ordering::Relaxed)
    }

    /// How many compiles stand in flight now: the number the laws of
    /// the cap read.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn in_flight(&self) -> usize {
        *self.at.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The most compiles ever seen in flight at one moment: the counter
    /// the law of the cap reads, so no sleep is its proof.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn peak(&self) -> usize {
        self.laws.peak.load(Ordering::Relaxed)
    }

    /// One place more stands in flight: the peak the law of the cap
    /// reads, so no sleep is its proof.
    fn note_peak(&self, at: usize) {
        #[cfg(any(test, feature = "testing"))]
        self.laws.peak.fetch_max(at, Ordering::Relaxed);
        #[cfg(not(any(test, feature = "testing")))]
        let _ = at;
    }

    /// The law's stand-in for a slow machine: every fresh compile waits
    /// this long before `Module::new`, holding its place the while. No
    /// row of an instance waits: a door of an instance carries no delay,
    /// and with the feature off nothing to wait on.
    pub(crate) fn stand_in(&self) {
        #[cfg(any(test, feature = "testing"))]
        {
            let wait = self.laws.delay.load(Ordering::Relaxed);
            if wait > 0 {
                std::thread::sleep(Duration::from_nanos(wait));
            }
        }
    }

    /// Set the stand-in delay, for a law.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn set_delay(&self, at: Duration) {
        self.laws
            .delay
            .store(at.as_nanos() as u64, Ordering::Relaxed);
    }
}

/// The most bytes one sink holds in host memory at once: the run's whole
/// output plus one line's cap. The log port keeps the run's total and
/// the line's cap over the words that reach the person; the sink's own
/// bound is the host's: a guest that writes past it is refused, and
/// nothing it writes stands in the operator's memory beyond this.
pub const SINK_MAX: usize = crate::lines::TOTAL_MAX + crate::lines::LINE_MAX;

/// Where one instance's writes of 1 and 2 gather, kept between calls:
/// whole lines wait to be handed to the log by the row that ran the code,
/// the tail of a burst waits until it is whole, and the instance's own
/// monotonic clock counts its reads. The sink is the guest's words in
/// the host's memory, so it is bound: at most [`SINK_MAX`] bytes stand
/// in it at once, a write past that is refused rather than gathered,
/// and the search for a line end never looks at a byte twice.
#[derive(Clone)]
pub struct Sink {
    lines: Arc<Mutex<Vec<String>>>,
    pending: Arc<Mutex<Pending>>,
    clock: Arc<Mutex<u64>>,
    kept: Arc<AtomicUsize>,
    /// The counters of the laws, one cell of each: the run writes them
    /// and reads nothing. With the feature off the cells are gone and
    /// the notes below are nothing.
    #[cfg(any(test, feature = "testing"))]
    laws: Arc<SinkLaws>,
}

/// What the laws read of one sink's search: the bytes it has looked at
/// for line ends, and the bytes it has moved through the host's
/// memory. Nothing of the run reads them.
#[cfg(any(test, feature = "testing"))]
#[derive(Default)]
struct SinkLaws {
    scanned: AtomicUsize,
    moved: AtomicUsize,
}

/// The waiting tail, and how far of it the line search has already seen:
/// the bytes before the offset hold no line end, so a write of a buffer
/// that ends in none is answered without looking at them again.
struct Pending {
    bytes: Vec<u8>,
    seen: usize,
}

impl Sink {
    pub fn new() -> Sink {
        Sink {
            lines: Arc::new(Mutex::new(Vec::new())),
            pending: Arc::new(Mutex::new(Pending {
                bytes: Vec::new(),
                seen: 0,
            })),
            clock: Arc::new(Mutex::new(0)),
            kept: Arc::new(AtomicUsize::new(0)),
            #[cfg(any(test, feature = "testing"))]
            laws: Arc::new(SinkLaws::default()),
        }
    }

    /// The bytes the sink holds in host memory right now: the whole
    /// lines waiting for the log and the tail that is no line yet. The
    /// bound the search keeps itself by is read from this cell; a law
    /// reads it to see what the run does not.
    #[cfg(any(test, feature = "testing"))]
    pub fn held(&self) -> usize {
        self.kept.load(Ordering::Relaxed)
    }

    /// The bytes the sink has looked at for line ends, all told: what a
    /// run writes is looked at once, so this grows with the bytes
    /// written and never with their square.
    #[cfg(any(test, feature = "testing"))]
    pub fn scanned(&self) -> usize {
        self.laws.scanned.load(Ordering::Relaxed)
    }

    /// The bytes the sink has moved through the host's memory: the
    /// bytes a write laid into the buffer, and the tail a drain
    /// shifted. A line that leaves takes its own bytes once and shifts
    /// nothing, so this grows with the bytes written and never with
    /// their square.
    #[cfg(any(test, feature = "testing"))]
    pub fn moved(&self) -> usize {
        self.laws.moved.load(Ordering::Relaxed)
    }

    /// The line search looked at `bytes` more, for the laws.
    fn note_scanned(&self, bytes: usize) {
        #[cfg(any(test, feature = "testing"))]
        self.laws.scanned.fetch_add(bytes, Ordering::Relaxed);
        #[cfg(not(any(test, feature = "testing")))]
        let _ = bytes;
    }

    /// `bytes` more went through the host's memory, for the laws.
    fn note_moved(&self, bytes: usize) {
        #[cfg(any(test, feature = "testing"))]
        self.laws.moved.fetch_add(bytes, Ordering::Relaxed);
        #[cfg(not(any(test, feature = "testing")))]
        let _ = bytes;
    }

    /// The sink has let go of `bytes` worth of what it held.
    fn release(&self, bytes: usize) {
        let _ = self
            .kept
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |k| {
                Some(k.saturating_sub(bytes))
            });
    }

    /// The tail of a last write burst goes with the module: no line of
    /// a dropped module is ever logged late.
    fn discard(&self) {
        let mut held = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let gone = held.bytes.len();
        held.bytes.clear();
        held.seen = 0;
        self.release(gone);
    }
}

impl Default for Sink {
    fn default() -> Sink {
        Sink::new()
    }
}

/// One loaded module: its instance and where its writes gather.
struct Loaded {
    instance: Instance,
    sink: Sink,
}

/// Where one instance's writes of 1 and 2 go.
#[derive(Clone)]
enum Out {
    /// A module loaded by `wasm.load`: both are the run's log.
    Log { sink: Sink },
    /// A `run.module` program: 1 is its answer's stdout, 2 the log.
    Program {
        sink: Sink,
        stdout: Arc<Mutex<Vec<u8>>>,
    },
}

impl Out {
    fn sink(&self) -> &Sink {
        match self {
            Out::Log { sink } | Out::Program { sink, .. } => sink,
        }
    }
}

/// Links `wasm`, naming its `module` resource: a handle is the run's place
/// of a module it loaded. Each row answers only the ask's own modules, and
/// every module is an instance of the run's own store.
pub fn add_wasm<P: Log + 'static>(
    imports: &mut Imports<Host<P>>,
    entries: Entries,
) -> wasmtime::Result<()> {
    let table: Arc<Mutex<Vec<Option<Loaded>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut wasm = imports.linker_mut().instance(
        &interface("wasm")
            .ok_or_else(|| wasmtime::format_err!("the world has no name for wasm"))?,
    )?;
    // Dropping the guest's handle frees the run's place; a method on a
    // handle the run already dropped answers `missing`, never a call.
    wasm.resource("module", ResourceType::host::<Handle>(), {
        let table = table.clone();
        move |_store: StoreContextMut<'_, Run<Host<P>>>, rep: u32| {
            let mut table = table.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(slot) = table.get_mut(rep as usize) {
                // The tail of a last write burst goes with the module:
                // no line of a dropped module is ever logged late.
                if let Some(loaded) = slot.as_mut() {
                    loaded.sink.discard();
                }
                *slot = None;
            }
            Ok(())
        }
    })?;
    let table_load = table.clone();
    wasm.func_wrap(
        "load",
        move |mut store: StoreContextMut<'_, Run<Host<P>>>,
              (name,): (String,)|
              -> wasmtime::Result<(Result<Resource<Handle>, Error>,)> {
            let bytes = match entries.0.get(&name) {
                Some(bytes) => bytes,
                None => {
                    return Ok((Err(Error::Missing(format!(
                        "wasm.load: the ask carried no module {name}"
                    ))),))
                }
            };
            let whys = audit(bytes, false);
            if !whys.is_empty() {
                return Ok((Err(Error::Refused(format!(
                    "wasm.load: the module {name} {}",
                    whys.join("; ")
                ))),));
            }
            if holds_start(bytes) {
                return Ok((Err(Error::Refused(format!(
                    "wasm.load: the module {name} holds a start section: a loaded module runs no entry"
                ))),));
            }
            let need = declared_memory(bytes);
            let run = store.data_mut();
            if need > run.memory_left() {
                return Ok((Err(Error::Budget(format!(
                    "wasm.load: the module {name} holds {need} bytes of memory \
                     and the run has {} left of its cap",
                    run.memory_left()
                ))),));
            }
            let budget = run.data_mut().budget();
            if let Err(why) = budget.reserve_module() {
                return Ok((Err(why),));
            }
            if let Err(why) = run.take_call() {
                budget.give_module_back();
                return Ok((Err(why),));
            }
            let engine = store.engine().clone();
            // The run keeps every module it compiled, and every
            // refusal of a name it tried, by the name the ask gave
            // each: a repeated load of one name compiles nothing,
            // whether it answers the kept module or the kept refusal.
            // The budget is unchanged: a load that reuses a kept
            // module still took its module place, its call and its
            // memory above, and a refusal gives the place back as it
            // always did.
            let module =
                match held_or_compile(&mut store, &engine, &name, bytes, "wasm.load") {
                    Ok(module) => module,
                    Err(why) => {
                        budget.give_module_back();
                        return Ok((Err(why),));
                    }
                };
            let sink = Sink::new();
            let given = match core_imports(&mut store, &module, Out::Log { sink: sink.clone() }) {
                Ok(given) => given,
                Err(why) => {
                    budget.give_module_back();
                    return Ok((Err(Error::Refused(format!(
                        "wasm.load: the module {name}: {why}"
                    ))),));
                }
            };
            let instance = match Instance::new(&mut store, &module, &given) {
                Ok(instance) => instance,
                Err(why) => {
                    budget.give_module_back();
                    return Ok((Err(Error::Refused(format!(
                        "wasm.load: the module {name} does not instantiate: {why}"
                    ))),));
                }
            };
            let mut table = table_load.lock().unwrap_or_else(PoisonError::into_inner);
            let rep = table.len() as u32;
            table.push(Some(Loaded { instance, sink }));
            Ok((Ok(Resource::new_own(rep)),))
        },
    )?;
    let table_call = table.clone();
    wasm.func_wrap(
        "[method]module.call",
        move |mut store: StoreContextMut<'_, Run<Host<P>>>,
              (held, name, args): (Resource<Handle>, String, Vec<f64>)|
              -> wasmtime::Result<(Result<Vec<f64>, Error>,)> {
            let (instance, sink) = match held_instance(&table_call, rep_of(&held)) {
                Some(held) => held,
                None => {
                    return Ok((Err(Error::Missing(
                        "wasm.call: the run holds no module under that handle".to_string(),
                    )),))
                }
            };
            if let Err(why) = store.data_mut().take_call() {
                return Ok((Err(why),));
            }
            let f = match instance.get_func(&mut store, &name) {
                Some(f) => f,
                None => {
                    return Ok((Err(Error::Missing(format!(
                        "wasm.call: the module exports no {name}"
                    ))),))
                }
            };
            let (params, results, numbers) = {
                let types: Vec<ValType> = f
                    .ty(&store)
                    .params()
                    .chain(f.ty(&store).results())
                    .collect();
                let numbers = types.iter().all(|t| matches!(t, ValType::F64));
                let params = f.ty(&store).params().len();
                let results = f.ty(&store).results().len();
                (params, results, numbers)
            };
            if !numbers {
                return Ok((Err(Error::Refused(format!(
                    "wasm.call: {name} is not a function over numbers"
                ))),));
            }
            if args.len() != params {
                return Ok((Err(Error::Refused(format!(
                    "wasm.call: {name} takes {params} numbers, the call gave {}",
                    args.len()
                ))),));
            }
            let given: Vec<Val> = args.into_iter().map(|x| Val::F64(x.to_bits())).collect();
            let mut taken = vec![Val::F64(0.0f64.to_bits()); results];
            match f.call(&mut store, &given, &mut taken) {
                Ok(()) => {
                    // What the call wrote to 1 and 2 is the run's log,
                    // handed over now the call has ended.
                    drain(&sink, store.data_mut());
                    Ok((Ok(taken.into_iter().map(number).collect()),))
                }
                // The module's own trap ends the run, as the engine's
                // does: it is the module that asked to abort or ran out
                // of fuel, not the call to refuse.
                Err(why) => Err(why),
            }
        },
    )?;
    let table_in = table.clone();
    wasm.func_wrap(
        "[method]module.copy-in",
        move |mut store: StoreContextMut<'_, Run<Host<P>>>,
              (held, offset, data): (Resource<Handle>, u32, Vec<u8>)| {
            let memory = match held_memory(&table_in, &mut store, &held) {
                Ok(memory) => memory,
                Err(refusal) => return Ok((Err(refusal),)),
            };
            if let Err(why) = store.data_mut().take_call() {
                return Ok((Err(why),));
            }
            let size = memory.data_size(&store);
            let past = match (offset as usize).checked_add(data.len()) {
                Some(end) => end > size,
                None => true,
            };
            if past {
                return Ok((Err(Error::Refused(format!(
                    "{} bytes at {offset} are past the module's {size} bytes of memory",
                    data.len()
                ))),));
            }
            match memory.write(&mut store, offset as usize, &data) {
                Ok(()) => Ok((Ok(()),)),
                Err(why) => Ok((Err(Error::Refused(format!("copy-in: {why}"))),)),
            }
        },
    )?;
    wasm.func_wrap(
        "[method]module.copy-out",
        move |mut store: StoreContextMut<'_, Run<Host<P>>>,
              (held, offset, len): (Resource<Handle>, u32, u32)| {
            let memory = match held_memory(&table.clone(), &mut store, &held) {
                Ok(memory) => memory,
                Err(refusal) => return Ok((Err(refusal),)),
            };
            if let Err(why) = store.data_mut().take_call() {
                return Ok((Err(why),));
            }
            let size = memory.data_size(&store);
            let past = match (offset as usize).checked_add(len as usize) {
                Some(end) => end > size,
                None => true,
            };
            if past {
                return Ok((Err(Error::Refused(format!(
                    "{len} bytes at {offset} are past the module's {size} bytes of memory"
                ))),));
            }
            let mut data = vec![0u8; len as usize];
            match memory.read(&mut store, offset as usize, &mut data) {
                Ok(()) => Ok((Ok(data),)),
                Err(why) => Ok((Err(Error::Refused(format!("copy-out: {why}"))),)),
            }
        },
    )?;
    Ok(())
}

/// Links `run`'s `module`: a manifest module the ask carried runs as a
/// program of the run's own store, with no arguments and no environment,
/// and its `_start` answers the WIT's exit.
pub fn add_run<P: Log + 'static>(
    imports: &mut Imports<Host<P>>,
    entries: Entries,
) -> wasmtime::Result<()> {
    let mut run = imports.linker_mut().instance(
        &interface("run").ok_or_else(|| wasmtime::format_err!("the world has no name for run"))?,
    )?;
    run.func_wrap(
        "module",
        move |mut store: StoreContextMut<'_, Run<Host<P>>>,
              (entry, _argv, _env): (String, Vec<String>, Vec<(String, String)>)| {
            // The row runs what the manifest lists: argv and env reach
            // the module nowhere, as the null set has no args_get.
            let entry = match EntryPath::parse(&entry) {
                Ok(entry) => entry,
                Err(why) => return Ok((Err(why),)),
            };
            let joined = entry.as_rel().joined();
            let name = match joined.rsplit('/').next() {
                Some(last) => last.strip_suffix(".wasm").unwrap_or(last).to_string(),
                None => String::new(),
            };
            let bytes = match entries.0.get(&name) {
                Some(bytes) => bytes,
                None => {
                    return Ok((Err(Error::Missing(format!(
                        "run.module: the ask carried no module for {joined}"
                    ))),))
                }
            };
            let whys = audit(bytes, false);
            if !whys.is_empty() {
                return Ok((Err(Error::Refused(format!(
                    "run.module: the module {name} {}",
                    whys.join("; ")
                ))),));
            }
            let need = declared_memory(bytes);
            let run = store.data_mut();
            if need > run.memory_left() {
                return Ok((Err(Error::Budget(format!(
                    "run.module: the module {name} holds {need} bytes of memory \
                     and the run has {} left of its cap",
                    run.memory_left()
                ))),));
            }
            let budget = run.data_mut().budget();
            if let Err(why) = budget.reserve_module() {
                return Ok((Err(why),));
            }
            if let Err(why) = run.take_call() {
                budget.give_module_back();
                return Ok((Err(why),));
            }
            let engine = store.engine().clone();
            // The run's kept set is the load's own, refusals among
            // it: a `run.module` program of a name the run has
            // already compiled starts from that compile and
            // instantiates its own instance of it as always, and a
            // program of a name the engine refused answers the same
            // refusal with no compile. The budget is unchanged: the
            // program still took its module place, its call and its
            // memory above.
            let module = match held_or_compile(&mut store, &engine, &name, bytes, "run.module") {
                Ok(module) => module,
                Err(why) => {
                    budget.give_module_back();
                    return Ok((Err(why),));
                }
            };
            // The program's own store: a `proc_exit` is a trap, and a
            // trap on the run's store would end the run itself. The
            // program takes the run's remaining fuel and time, and what
            // it leaves returns to the run: one budget, spent in turn.
            let fuel = match store.get_fuel() {
                Ok(fuel) => fuel,
                Err(why) => {
                    budget.give_module_back();
                    return Err(why);
                }
            };
            let ticks = store.data().ticks_left();
            let cap = store.data().memory_left();
            let stdout = Arc::new(Mutex::new(Vec::new()));
            let sink = Sink::new();
            let mut prog = Store::new(
                &engine,
                Prog {
                    memory: Memory::new(cap),
                },
            );
            prog.limiter(|prog| &mut prog.memory);
            if let Err(why) = prog.set_fuel(fuel) {
                budget.give_module_back();
                return Err(why);
            }
            prog.set_epoch_deadline(ticks);
            prog.epoch_deadline_trap();
            let given = match core_imports(
                &mut prog.as_context_mut(),
                &module,
                Out::Program {
                    stdout: stdout.clone(),
                    sink: sink.clone(),
                },
            ) {
                Ok(given) => given,
                Err(why) => {
                    budget.give_module_back();
                    return Ok((Err(Error::Refused(format!(
                        "run.module: the module {name}: {why}"
                    ))),));
                }
            };
            let instance = match Instance::new(&mut prog, &module, &given) {
                Ok(instance) => instance,
                Err(why) => {
                    budget.give_module_back();
                    return Ok((Err(Error::Refused(format!(
                        "run.module: the module {name} does not instantiate: {why}"
                    ))),));
                }
            };
            let code = match instance.get_func(&mut prog, "_start") {
                Some(start) => match start.call(&mut prog, &[], &mut []) {
                    Ok(()) => 0,
                    Err(why) => match why.downcast_ref::<ProcExit>() {
                        Some(exit) => exit.0,
                        None => {
                            // A growth past the run's cap is the named
                            // budget; any other trap is the run's own end,
                            // on its fuel or its time, or of the code.
                            // What the program left is the run's on every
                            // end: a trap that gave the fuel back would
                            // let a program grow past the cap to undo
                            // what it spent.
                            let over = prog.data().memory.over;
                            let left = prog.get_fuel().unwrap_or(0);
                            drop(prog);
                            store.set_fuel(left)?;
                            if over {
                                budget.give_module_back();
                                return Ok((Err(Error::Budget(format!(
                                    "run.module: the program {name} grew past the run's memory cap"
                                ))),));
                            }
                            return Err(why);
                        }
                    },
                },
                None => {
                    // A program of no entry is a refusal, never a run
                    // that exited well with nothing done.
                    budget.give_module_back();
                    return Ok((Err(Error::Missing(format!(
                        "run.module: the module {name} exports no _start"
                    ))),));
                }
            };
            // What the program left of the run's fuel is the run's now.
            let left = prog.get_fuel().unwrap_or(0);
            drop(prog);
            store.set_fuel(left)?;
            drain(&sink, store.data_mut());
            let mut stdout = stdout.lock().unwrap_or_else(PoisonError::into_inner);
            let text = String::from_utf8_lossy(&stdout).into_owned();
            stdout.clear();
            Ok((Ok(Exit { stdout: text, code }),))
        },
    )
}

/// The module of `name` for the rows of `wasm.load` and `run.module`,
/// which hold this one road: the module the run kept when it compiled
/// this name already, else its bytes compiled once under the
/// [`MODULE_COMPILES_MAX`] places and kept for every load after; and
/// the refusal the run kept when the engine refused these bytes
/// before, answered again at once, with no place and no compile.
/// Nothing is kept for a refusal that did not belong to the bytes
/// ([`belongs_to_the_bytes`](crate::compile::belongs_to_the_bytes)):
/// a host that was short of memory, threads or descriptors grows
/// back, and the next load of that name compiles again. `row` names
/// the calling row for its words: the row answers exactly what it
/// always answered, and only this road is shared.
fn held_or_compile<P: Log + 'static>(
    store: &mut StoreContextMut<'_, Run<Host<P>>>,
    engine: &Engine,
    name: &str,
    bytes: &[u8],
    row: &str,
) -> Result<Module, Error> {
    if let Some(module) = store.data().held_module(name) {
        return Ok(module);
    }
    if let Some(why) = store.data().held_refusal(name) {
        return Err(Error::Refused(format!(
            "{row}: the module {name} does not compile: {why}"
        )));
    }
    let compiles = store.data().module_compiles();
    let taken = compiles.take(store.data().time_left());
    match taken {
        Some(_place) => {
            compiles.stand_in();
            compiles.note_attempted();
            match Module::new(engine, bytes) {
                Ok(module) => {
                    compiles.note_compiled();
                    store.data_mut().keep_module(name, &module);
                    Ok(module)
                }
                Err(why) => {
                    if crate::compile::belongs_to_the_bytes(&why) {
                        store.data_mut().keep_refusal(name, &why.to_string());
                    }
                    Err(Error::Refused(format!(
                        "{row}: the module {name} does not compile: {why}"
                    )))
                }
            }
        }
        None => Err(Error::Timeout(format!(
            "{row}: the module {name} had no time left to compile"
        ))),
    }
}

/// The store data of one `run.module` program: the run's cap, handed to
/// the program's own store as its limiter's share.
struct Prog {
    memory: Memory,
}

/// The handle's place, or `missing` for one the run no longer holds.
fn held_instance(table: &Mutex<Vec<Option<Loaded>>>, rep: u32) -> Option<(Instance, Sink)> {
    table
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(rep as usize)
        .and_then(Option::as_ref)
        .map(|loaded| (loaded.instance, loaded.sink.clone()))
}

/// Whole lines the instance wrote, to the run's log: the row that ran
/// its code hands them over once the call has ended.
fn drain<P: Log + 'static>(sink: &Sink, run: &mut Run<Host<P>>) {
    flush(sink, run.data_mut());
}

/// [`drain`]'s work over the host alone, for the writes of a component
/// ask's WASI streams (`crate::wasi`), whose lines go to the same log
/// port the module rows hand theirs to.
pub fn flush<P: Log + 'static>(sink: &Sink, host: &mut Host<P>) {
    let lines: Vec<String> = {
        let mut held = sink.lines.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *held)
    };
    // The lines leave the host's memory with the call: the sink's bound
    // counts what stands in it, and the log port takes these on.
    let gone: usize = lines.iter().map(|l| l.len() + 1).sum();
    sink.release(gone);
    for line in lines {
        host.ports_mut().log(line);
    }
}

/// The handle is a number the guest cannot forge: it is the rep the row
/// answered, and a drop of it freed the place.
fn rep_of(held: &Resource<Handle>) -> u32 {
    held.rep()
}

/// The memory a handle's module exports, or the refusal the method answers.
fn held_memory<P: Log + 'static>(
    table: &Mutex<Vec<Option<Loaded>>>,
    store: &mut StoreContextMut<'_, Run<Host<P>>>,
    held: &Resource<Handle>,
) -> Result<wasmtime::Memory, Error> {
    let (instance, _) = match held_instance(table, rep_of(held)) {
        Some(held) => held,
        None => {
            return Err(Error::Missing(
                "the run holds no module under that handle".to_string(),
            ))
        }
    };
    instance
        .get_memory(store, "memory")
        .ok_or_else(|| Error::Missing("the module exports no memory".to_string()))
}

/// The number a result slot of a checked call holds.
fn number(value: Val) -> f64 {
    match value {
        Val::F64(bits) => f64::from_bits(bits),
        _ => 0.0,
    }
}

/// The imports instantiation gives the module: exactly what part 1.1's
/// audit lets it name, and nothing else. A name the audit let through and
/// this does not know is impossible; it refuses the load all the same.
/// The store is the instance's own: the run's, for a loaded module, and
/// the program's own for a `run.module`.
fn core_imports<S: 'static>(
    store: &mut StoreContextMut<'_, S>,
    module: &Module,
    out: Out,
) -> wasmtime::Result<Vec<Extern>> {
    let mut given = Vec::new();
    for import in module.imports() {
        let ExternType::Func(ty) = import.ty() else {
            wasmtime::bail!(
                "imports {}.{}, which is not a function part 1.1 gives",
                import.module(),
                import.name()
            );
        };
        let func = match (import.module(), import.name()) {
            ("env", "abort") => Func::new(&mut *store, ty.clone(), |_, _, _| {
                wasmtime::bail!("env.abort: the module asked to stop")
            }),
            (WASI, "fd_write") => {
                let out = out.clone();
                Func::new(&mut *store, ty.clone(), move |caller, args, results| {
                    fd_write(&out, caller, args, results)
                })
            }
            (WASI, "random_get") => Func::new(&mut *store, ty.clone(), |caller, args, results| {
                random_get(caller, args, results)
            }),
            (WASI, "clock_time_get") => {
                let clock = out.sink().clock.clone();
                Func::new(&mut *store, ty.clone(), move |caller, args, results| {
                    clock_time_get(&clock, caller, args, results)
                })
            }
            (WASI, "proc_exit") => Func::new(&mut *store, ty.clone(), |_, args, _| {
                let code = match args {
                    [Val::I32(code)] => *code,
                    _ => wasmtime::bail!("proc_exit of another shape"),
                };
                Err(wasmtime::Error::new(ProcExit(code)))
            }),
            (iface, name) => {
                wasmtime::bail!("imports {iface}.{name}, which part 1.1 does not give")
            }
        };
        given.push(Extern::Func(func));
    }
    Ok(given)
}

/// `fd_write(iovs, iovs_len, nwritten) -> errno`: of 1 and 2, what the
/// iovecs hold, with the preview 1 shapes; any other fd is `EBADF`.
fn fd_write<S: 'static>(
    out: &Out,
    mut caller: Caller<'_, S>,
    args: &[Val],
    results: &mut [Val],
) -> wasmtime::Result<()> {
    let (fd, iovs, iovs_len, nwritten) = match args {
        [Val::I32(fd), Val::I32(iovs), Val::I32(iovs_len), Val::I32(nwritten)] => {
            (*fd, *iovs, *iovs_len, *nwritten)
        }
        _ => return Err(wasmtime::format_err!("fd_write of another shape")),
    };
    if fd != 1 && fd != 2 {
        results[0] = Val::I32(EBADF);
        return Ok(());
    }
    let memory = match caller.get_export("memory") {
        Some(Extern::Memory(memory)) => memory,
        _ => {
            results[0] = Val::I32(EFAULT);
            return Ok(());
        }
    };
    let mut gathered: Vec<u8> = Vec::new();
    let mut too_much = false;
    for i in 0..iovs_len.max(0) as usize {
        let at = match i
            .checked_mul(8)
            .and_then(|o| (iovs as usize).checked_add(o))
        {
            Some(at) => at,
            None => {
                results[0] = Val::I32(EFAULT);
                return Ok(());
            }
        };
        let mut head = [0u8; 8];
        if !read(&memory, &mut caller, at, &mut head) {
            results[0] = Val::I32(EFAULT);
            return Ok(());
        }
        let base = u32::from_le_bytes(head[..4].try_into().expect("four bytes")) as usize;
        let len = u32::from_le_bytes(head[4..].try_into().expect("four bytes")) as usize;
        let room = WRITE_MAX - gathered.len();
        let take = len.min(room);
        if len > take {
            // Past a write's cap the rest is left unread and the call
            // answers `E2BIG` with what fit counted in `nwritten`.
            too_much = true;
        }
        if take > 0 {
            let was = gathered.len();
            gathered.resize(was + take, 0u8);
            if !read(&memory, &mut caller, base, &mut gathered[was..]) {
                gathered.truncate(was);
                results[0] = Val::I32(EFAULT);
                return Ok(());
            }
        }
    }
    // The sink takes what fits its bound and leaves the rest, the way
    // the log port leaves what passes the run's total; `nwritten` says
    // what was taken, and a write past the sink's bound reads as the
    // too-big call it is.
    let taken = match out {
        Out::Log { sink } => emit(sink, &gathered),
        Out::Program { stdout, sink } => {
            if fd == 1 {
                let mut held = stdout.lock().unwrap_or_else(PoisonError::into_inner);
                let room = STDOUT_MAX.saturating_sub(held.len());
                let take = gathered.len().min(room);
                held.extend_from_slice(&gathered[..take]);
                gathered.len()
            } else {
                emit(sink, &gathered)
            }
        }
    };
    let kept = taken as i32;
    if !write(&memory, &mut caller, nwritten as usize, &kept.to_le_bytes()) {
        results[0] = Val::I32(EFAULT);
        return Ok(());
    }
    results[0] = Val::I32(if too_much || taken < gathered.len() {
        E2BIG
    } else {
        0
    });
    Ok(())
}

/// `random_get(buf, len) -> errno`: bytes from the operator, of at most
/// what one call of the world's own random gives.
fn random_get<S: 'static>(
    mut caller: Caller<'_, S>,
    args: &[Val],
    results: &mut [Val],
) -> wasmtime::Result<()> {
    let (buf, len) = match args {
        [Val::I32(buf), Val::I32(len)] => (*buf, *len),
        _ => return Err(wasmtime::format_err!("random_get of another shape")),
    };
    if len < 0 || len as u64 > RANDOM_MAX {
        results[0] = Val::I32(EINVAL);
        return Ok(());
    }
    let memory = match caller.get_export("memory") {
        Some(Extern::Memory(memory)) => memory,
        _ => {
            results[0] = Val::I32(EFAULT);
            return Ok(());
        }
    };
    let mut bytes = vec![0u8; len as usize];
    random(&mut bytes)?;
    if !write(&memory, &mut caller, buf as usize, &bytes) {
        results[0] = Val::I32(EFAULT);
        return Ok(());
    }
    results[0] = Val::I32(0);
    Ok(())
}

/// `clock_time_get(id, precision, out) -> errno`: the monotonic clock of
/// the run, which moves on by the engine's step at each read; the rest
/// the null set does not hold is `EINVAL`.
fn clock_time_get<S: 'static>(
    clock: &Mutex<u64>,
    mut caller: Caller<'_, S>,
    args: &[Val],
    results: &mut [Val],
) -> wasmtime::Result<()> {
    let (id, out) = match args {
        [Val::I32(id), Val::I64(_), Val::I32(out)] => (*id, *out),
        _ => return Err(wasmtime::format_err!("clock_time_get of another shape")),
    };
    if id != CLOCK_MONOTONIC {
        results[0] = Val::I32(EINVAL);
        return Ok(());
    }
    let memory = match caller.get_export("memory") {
        Some(Extern::Memory(memory)) => memory,
        _ => {
            results[0] = Val::I32(EFAULT);
            return Ok(());
        }
    };
    // The instance's own monotonic clock: it counts its reads and
    // nothing of the host's time, as the engine's steady clock does.
    let ns = {
        let mut at = clock.lock().unwrap_or_else(PoisonError::into_inner);
        *at = at.saturating_add(STEP);
        *at
    };
    if !write(&memory, &mut caller, out as usize, &ns.to_le_bytes()) {
        results[0] = Val::I32(EFAULT);
        return Ok(());
    }
    results[0] = Val::I32(0);
    Ok(())
}

/// Whole lines of `bytes` to the sink, the tail held until whole, and
/// the count of bytes it took: what will not fit the sink's bound is
/// left, the way the log port leaves what will not fit the run's
/// total. The write itself still answers well; the run goes on.
pub(crate) fn push(sink: &Sink, bytes: &[u8]) -> usize {
    emit(sink, bytes)
}

/// [`push`]'s work: the bytes join the tail up to the sink's bound and
/// whole lines leave for the log. The search for a line end starts
/// where the last one stopped, so no byte is looked at twice, and every
/// line is taken from the buffer as a slice with the search moving
/// forward through it: one pass over the write's bytes, then one drain
/// of the consumed prefix. Draining per line, as this once did, shifts
/// the whole tail once per line — a write of a mebibyte of line ends
/// moves half a terabyte inside one host call, past any epoch tick.
fn emit(sink: &Sink, bytes: &[u8]) -> usize {
    let mut held = sink.pending.lock().unwrap_or_else(PoisonError::into_inner);
    let room = SINK_MAX.saturating_sub(sink.kept.load(Ordering::Relaxed));
    let take = bytes.len().min(room);
    if take == 0 {
        return 0;
    }
    sink.kept.fetch_add(take, Ordering::Relaxed);
    let mut lines = sink.lines.lock().unwrap_or_else(PoisonError::into_inner);
    held.bytes.extend_from_slice(&bytes[..take]);
    sink.note_moved(take);
    let mut at = held.seen.min(held.bytes.len());
    let mut consumed = 0usize;
    let mut rest = &held.bytes[at..];
    while let Some(rel) = rest.iter().position(|b| *b == b'\n') {
        sink.note_scanned(rel + 1);
        let end = at + rel;
        lines.push(String::from_utf8_lossy(&held.bytes[consumed..end]).into_owned());
        consumed = end + 1;
        at = consumed;
        rest = &held.bytes[at..];
    }
    // The tail from here to the end has no line end either: the whole
    // of it is now seen, and the next write starts its search at its
    // own first byte.
    sink.note_scanned(held.bytes.len() - at);
    if consumed > 0 {
        // The one shift of the write: only what stands behind the last
        // line end moves, and it moves once.
        sink.note_moved(held.bytes.len() - consumed);
        held.bytes.drain(..consumed);
    }
    held.seen = held.bytes.len();
    take
}

/// `memory.read` over the store of a caller, `false` when the bytes are
/// not there: the bounds of a preview 1 guest are its own to break, and
/// the answer is `EFAULT`, never a trap.
fn read<T: 'static>(
    memory: &wasmtime::Memory,
    caller: &mut Caller<'_, T>,
    at: usize,
    into: &mut [u8],
) -> bool {
    match at.checked_add(into.len()) {
        Some(end) if end <= memory.data_size(&*caller) => memory.read(caller, at, into).is_ok(),
        _ => false,
    }
}

/// `memory.write` over the store of a caller, `false` out of bounds.
fn write<T: 'static>(
    memory: &wasmtime::Memory,
    caller: &mut Caller<'_, T>,
    at: usize,
    from: &[u8],
) -> bool {
    match at.checked_add(from.len()) {
        Some(end) if end <= memory.data_size(&*caller) => memory.write(caller, at, from).is_ok(),
        _ => false,
    }
}

/// The features part 1.1 allows: wasmtime's defaults, the proposals
/// common toolchains emit for pure compute. Threads, shared memory and
/// memory64 are refused.
fn features() -> WasmFeatures {
    WasmFeatures::default()
        - WasmFeatures::THREADS
        - WasmFeatures::SHARED_EVERYTHING_THREADS
        - WasmFeatures::MEMORY64
}

/// Part 1.1's audit of one module's bytes: its header, what it validates
/// to, its imports against the list of part 1.1, its features (shared
/// memory and memory64 are refused) and its name section (a stripped
/// module is refused). `component` is true for an adapter's one component,
/// which part 10.1 shapes: the audit holds it to validating. Each rule it
/// breaks, named; empty when the module is kept. The audit is what vetting
/// answers with (`crate::vet`) and what these rows hold every module to
/// before one compiles: the one audit, with one owner.
pub fn audit(bytes: &[u8], component: bool) -> Vec<String> {
    const COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";
    const MODULE: &[u8] = b"\0asm\x01\0\0\0";
    if bytes.len() < 8 {
        return vec!["not a WebAssembly module: too short for a header".to_string()];
    }
    let is_component = &bytes[..8] == COMPONENT;
    let is_module = &bytes[..8] == MODULE;
    if !is_component && !is_module {
        return vec!["not a WebAssembly module: no header wasmtime reads".to_string()];
    }
    if is_component && !component {
        return vec!["a component, which only an adapter's one module may be".to_string()];
    }
    if !is_component && component {
        return vec!["a core module where the adapter's component stands".to_string()];
    }
    if let Err(why) = Validator::new_with_features(features()).validate_all(bytes) {
        return vec![format!("does not validate: {why}")];
    }
    if is_component {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    let mut named = false;
    // Nothing parses after it has validated, but bytes off a wire are
    // refused with a word on any reading, never with a panic of the
    // door's own thread.
    'parse: for payload in Parser::new(0).parse_all(bytes) {
        let Ok(payload) = payload else {
            out.push("does not parse after validating".to_string());
            break 'parse;
        };
        match payload {
            Payload::ImportSection(s) => {
                for group in s {
                    let Ok(group) = group else {
                        out.push("does not parse after validating".to_string());
                        break 'parse;
                    };
                    for one in group {
                        let Ok((_, i)) = one else {
                            out.push("does not parse after validating".to_string());
                            break 'parse;
                        };
                        let held = (i.module == "env" && i.name == "abort")
                            || (i.module == WASI && WASI_CALLS.contains(&i.name));
                        if !held {
                            out.push(format!(
                                "imports {}.{}, which part 1.1 does not allow",
                                i.module, i.name
                            ));
                        }
                        if let TypeRef::Memory(m) = i.ty {
                            if m.shared {
                                out.push(
                                    "imports shared memory, which part 1.1 refuses".to_string(),
                                );
                            }
                            if m.memory64 {
                                out.push(
                                    "imports a 64-bit memory, which part 1.1 refuses".to_string(),
                                );
                            }
                        }
                    }
                }
            }
            Payload::MemorySection(s) => {
                for m in s.into_iter().flatten() {
                    if m.shared {
                        out.push("holds shared memory, which part 1.1 refuses".to_string());
                    }
                    if m.memory64 {
                        out.push("holds a 64-bit memory, which part 1.1 refuses".to_string());
                    }
                }
            }
            // Read by bytes: the reader's own name is text, and a
            // section named in no UTF-8 text is a module without a
            // name section, not a panic on a reader of it.
            Payload::CustomSection(c) => {
                let at = c.range().start as usize..c.data_offset() as usize;
                let head = bytes.get(at);
                if matches!(head, Some(head) if head.split_first() == Some((&4, b"name".as_slice())))
                {
                    named = true;
                }
            }
            _ => {}
        }
    }
    if !named {
        out.push("has no name section: a stripped module is refused".to_string());
    }
    out
}

/// Whether the module holds a start section. `wasm.load` refuses one: a
/// loaded module runs no entry. A `run.module` program's entry is its
/// `_start` export, and its initialisers may stand in a start section;
/// the program runs on a store of its own, so what it runs there is the
/// program's own affair.
fn holds_start(bytes: &[u8]) -> bool {
    Parser::new(0)
        .parse_all(bytes)
        .flatten()
        .any(|p| matches!(p, Payload::StartSection { .. }))
}

/// The bytes a module's own memories hold at their least: the run's cap
/// is read before the instance is made, so a module over it is a named
/// budget error, never a trap of the run. (A module of part 1.1 may hold
/// no memory it shares: the audit refused that above.)
fn declared_memory(bytes: &[u8]) -> usize {
    let mut total: usize = 0;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload {
            Ok(Payload::MemorySection(section)) => {
                for m in section.into_iter().flatten() {
                    total = total.saturating_add((m.initial as usize).saturating_mul(64 * 1024));
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::{audit, push, Sink, SINK_MAX};
    use std::sync::PoisonError;

    /// No number of writes raises what the sink holds of the host's
    /// memory past its bound: what will not fit is left out whole, the
    /// way the log port leaves what passes the run's total, and the
    /// host stands holding the bound and nothing beyond it.
    #[test]
    fn the_sink_holds_no_more_than_its_bound() {
        let sink = Sink::new();
        let chunk = vec![b'x'; 4096];
        let mut taken = 0usize;
        for _ in 0..10_000 {
            taken += push(&sink, &chunk);
            assert!(sink.held() <= SINK_MAX, "the sink grew past its bound");
        }
        assert_eq!(taken, SINK_MAX, "the sink did not fill to its bound");
        assert_eq!(sink.held(), SINK_MAX, "bytes beyond the bound stood");
        assert_eq!(sink.scanned(), taken, "a byte was looked at twice");
    }

    /// A stream with no line ends is looked at once through: the search
    /// for a line end starts where the last one stopped, so ten
    /// mebibytes of newless writing cost ten mebibytes of scanning, not
    /// their square, and nothing is kept past the drain.
    #[test]
    fn a_stream_with_no_line_ends_is_scanned_once_through() {
        let sink = Sink::new();
        let chunk = vec![b'y'; 64 << 10];
        let mut written = 0usize;
        for round in 0..160 {
            let got = push(&sink, &chunk);
            assert_eq!(got, chunk.len(), "the sink left bytes at {round}");
            written += got;
            if round % 16 == 15 {
                drain_all(&sink);
            }
        }
        assert_eq!(written, 10 << 20, "the law wrote its ten mebibytes");
        assert_eq!(
            sink.scanned(),
            written,
            "the scan was not one pass over the written bytes"
        );
        assert_eq!(sink.held(), 0, "the drains did not free the host");
    }

    /// A single write of a mebibyte of line ends is work linear in the
    /// bytes it takes: the lines leave with one pass over the buffer
    /// and one shift of what stands behind the last line end. Drained
    /// line by line, the same write shifted the whole tail once per
    /// line: a million drains of a mebibyte, minutes of host CPU
    /// inside one host call that no epoch tick can interrupt. The scan
    /// and the move are both counted: a write's bytes are looked at
    /// once and moved a bounded few times, not their own number.
    #[test]
    fn a_write_of_little_but_line_ends_moves_its_bytes_once() {
        for pattern in [
            vec![b'\n'; 1 << 20],
            "a\n".repeat((1 << 20) / 2).into_bytes(),
        ] {
            let sink = Sink::new();
            let len = pattern.len();
            assert_eq!(
                push(&sink, &pattern),
                len,
                "the sink left bytes of the write"
            );
            assert_eq!(sink.scanned(), len, "a byte was looked at twice");
            assert!(
                sink.moved() <= 2 * len,
                "the write moved {} bytes for {len} taken",
                sink.moved()
            );
        }
    }

    /// What the row does when the code has ended, over the sink alone:
    /// the whole lines leave and the tail goes with them, so the next
    /// burst starts a host of its own.
    fn drain_all(sink: &Sink) -> Vec<String> {
        let lines = {
            let mut held = sink.lines.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *held)
        };
        let mut tail = sink.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let gone = lines.iter().map(|l| l.len() + 1).sum::<usize>() + tail.bytes.len();
        tail.bytes.clear();
        tail.seen = 0;
        drop(tail);
        sink.release(gone);
        lines
    }

    /// The audit answers any bytes at all with a word, never a panic.
    /// These are the shapes that reach it from a wire: a custom section
    /// whose name is no UTF-8 text, a component's header where a module
    /// was sent, a section cut short, and bytes that are no module.
    /// The name is read by bytes and the parse is answered with words;
    /// whatever the validator catches first, the audit's own reading
    /// falls on none of it.
    #[test]
    fn the_audit_answers_any_bytes_with_a_word_and_never_a_panic() {
        for bytes in [
            b"\0asm\x01\0\0\0\x00\x02\x01\xff".as_slice(),
            b"\0asm\x0d\0\x01\0".as_slice(),
            b"\0asm\x01\0\0\0\x00\x05\x04n".as_slice(),
            b"nonsense".as_slice(),
            b"".as_slice(),
        ] {
            let whys = audit(bytes, false);
            assert!(!whys.is_empty(), "the audit answered nothing for {bytes:?}");
        }
    }
}
