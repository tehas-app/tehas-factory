//! The operator: one engine for every run, an epoch ticker for the time
//! limit, and the cap on runs at once. Each run gets a store and an
//! instance of its own, which end with it, so nothing passes between two
//! runs or two plugins. Only the operator holds a run's store: the host
//! functions get the run's data (`Imports`), and the body its exports
//! (`Exports`), so neither can change the run's limits.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(test, feature = "testing"))]
use std::sync::atomic::{AtomicU64, AtomicUsize};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tehas_core::plugin::door::Cause;
use tehas_core::plugin::gate::NoAnswer;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::ctx::Ctx;
use wasmtime::component::{Component, ComponentNamedList, Instance, Lift, Lower};
use wasmtime::{Config, Engine, Module, Store, Trap};

use crate::deadline;
use crate::imports::{interface, Imports};
use crate::limits::{over_count, Limits, Memory, MAX_TIME};
use crate::module::ModuleCompiles;
use crate::slots::{Slot, Slots};

/// Runs at once by default: 8 runs at the 128 MiB cap are 1 GiB, half of
/// the operator's `MemoryMax` of 2 GiB (part 1.4), which leaves the rest
/// to the compiled code and the operator itself.
pub const RUNS: usize = 8;

/// How often the epoch moves: the grain of the time limit.
const TICK: Duration = Duration::from_millis(10);

/// How a run ended other than with its answer.
#[derive(Debug)]
pub enum Ended {
    /// Every slot was taken; the run did not start.
    Full,
    /// The run passed a limit and was trapped.
    Trapped(Cause),
    /// The run failed on its own: a trap of its code, or a component that
    /// does not link or instantiate.
    Failed(wasmtime::Error),
}

impl Ended {
    /// The way a gate asking this run got no answer: each ending holds the
    /// gate (part 1.2), and none reads as an answer.
    pub fn no_answer(&self) -> NoAnswer {
        match self {
            Ended::Full => NoAnswer::Busy,
            Ended::Trapped(_) => NoAnswer::Trapped,
            Ended::Failed(_) => NoAnswer::Failed,
        }
    }
}

impl fmt::Display for Ended {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ended::Full => f.write_str("every run slot is taken"),
            Ended::Trapped(cause) => write!(f, "trapped on its {cause} limit"),
            Ended::Failed(e) => write!(f, "failed: {e}"),
        }
    }
}

/// A run's store data: its memory count, its end, its slot, which its host
/// calls hold too, its host-call count, and the data of its host
/// functions.
pub(crate) struct Run<T> {
    memory: Memory,
    end: Instant,
    slot: Arc<Slot>,
    data: T,
    /// Host calls made (part 1.4, H3).
    calls: u32,
    /// The cap [`call`](Self::call) refuses the past with `budget`.
    host_calls: u32,
    /// Where the engine's steady clock stands, in nanoseconds.
    steady: u64,
    /// What the engine's steady clock moves on by at a read, copied from
    /// the operator when the run is made so no clock moves mid-run. Only a
    /// law moves the operator's step; production runs the constant.
    #[cfg(any(test, feature = "testing"))]
    step: u64,
    /// The modules this run has compiled, by the name the ask gave
    /// each: a repeated `wasm.load` or `run.module` of one name compiles
    /// nothing, and the run's children share the set. The set ends with
    /// the run; its whole is bounded by the modules one ask can carry
    /// (the door's `MODULES_MAX` names of `MODULE_BYTES_MAX` bytes), and
    /// the compile places of `MODULE_COMPILES_MAX` hold the operator's
    /// memory against any number of runs.
    kept: BTreeMap<String, Module>,
    /// The modules this run tried to compile and the engine refused,
    /// by name, with the words of the refusal kept to
    /// [`FAILED_WORDS_MAX`](crate::compile::FAILED_WORDS_MAX): the next
    /// load or program of that name answers the same refusal from here,
    /// takes no compile place and starts no compile, so refused bytes
    /// cannot make a run compile them again and again. Only a refusal
    /// that belongs to the bytes stands
    /// ([`belongs_to_the_bytes`](crate::compile::belongs_to_the_bytes));
    /// a shortage of the host is tried again. The set ends with the
    /// run and holds at most the ask's names.
    refused: BTreeMap<String, String>,
    /// The operator's module compile places, for the rows of
    /// `crate::module`.
    compiles: Arc<ModuleCompiles>,
}

impl<T> Run<T> {
    pub(crate) fn data_mut(&mut self) -> &mut T {
        &mut self.data
    }

    /// The steady clock of the run, moved on by `step` and read: it counts
    /// its own reads and nothing of the host's time.
    pub(crate) fn steady(&mut self, step: u64) -> u64 {
        self.steady = self.steady.saturating_add(step);
        self.steady
    }

    /// What the run's engine clock moves on by at a read: the constant in
    /// production, the operator's step where a law runs, so the operator's
    /// answer to `wasi:clocks/monotonic-clock` stands under the step a law
    /// sets with `Operator::set_steady_step`.
    pub(crate) fn steady_step(&self) -> u64 {
        #[cfg(any(test, feature = "testing"))]
        {
            self.step
        }
        #[cfg(not(any(test, feature = "testing")))]
        {
            crate::engine::STEP
        }
    }

    /// A host call under its own deadline, cut to what is left of the run:
    /// past it the call answers `timeout` and is abandoned. This thread
    /// runs `handed` once it has received the answer inside the deadline;
    /// an abandoned call never runs it. The call past the run's cap answers
    /// `budget` before the port is asked anything (part 1.4, H3): a spent
    /// budget fails the call, not the run. This thread runs
    /// `never_started` instead, on each path where the call never starts:
    /// no time left, no host call place free, and no thread for the call
    /// (`crate::deadline`); the call counts against the cap there too, as
    /// it always has. This method's own early return on the cap is reached
    /// only before anything is reserved: the import of the call checks the
    /// cap before it prepares.
    pub(crate) fn call<R: Send + 'static>(
        &mut self,
        own: Duration,
        call: impl FnOnce() -> Result<R, Error> + Send + 'static,
        handed: impl FnOnce(),
        never_started: impl FnOnce(),
    ) -> Result<R, Error> {
        self.call_left()?;
        self.calls += 1;
        let limit = deadline::within_run(own, self.end, Instant::now());
        deadline::call_never_started(limit, &self.slot, call, handed, never_started)
    }

    /// Whether a host call may still be made: `Ok` while the run has one
    /// left, the `budget` error `call` refuses the past with once it has
    /// made them all. It counts nothing; only `call` reaches the counter.
    pub(crate) fn call_left(&self) -> Result<(), Error> {
        if self.calls >= self.host_calls {
            return Err(Error::Budget(format!(
                "the run has made its {} host calls",
                self.host_calls
            )));
        }
        Ok(())
    }

    /// Count one host call a row makes itself, on the run's own thread:
    /// the rows of `crate::module` answer in place, so they count here
    /// where `call` counts for the rows that spawn onto a deadline
    /// thread. Past the cap it refuses as `call` does.
    pub(crate) fn take_call(&mut self) -> Result<(), Error> {
        self.call_left()?;
        self.calls += 1;
        Ok(())
    }

    /// The bytes of memory the run's cap still holds, for a module about
    /// to be instantiated (part 1.1).
    pub(crate) fn memory_left(&self) -> usize {
        self.memory.left()
    }

    /// The epoch ticks of the time left to the run: a `run.module` program
    /// runs on a store of its own and is cut by the same end (`crate::module`).
    pub(crate) fn ticks_left(&self) -> u64 {
        ticks(self.end.saturating_duration_since(Instant::now()))
    }

    /// The module this run already compiled under this name, if its kept
    /// set holds one: the rows of `crate::module` reuse it and compile
    /// nothing.
    pub(crate) fn held_module(&self, name: &str) -> Option<Module> {
        self.kept.get(name).cloned()
    }

    /// Keep one newly compiled module of the run, by the name the ask
    /// gave it.
    pub(crate) fn keep_module(&mut self, name: &str, module: &Module) {
        self.kept.insert(name.to_string(), module.clone());
    }

    /// The words the run answered last for a module of this name the
    /// engine refused, if it holds one: the rows of `crate::module`
    /// answer it again and start no compile.
    pub(crate) fn held_refusal(&self, name: &str) -> Option<String> {
        self.refused.get(name).cloned()
    }

    /// Keep the words of one refusal of these bytes the run met, by
    /// the name the ask gave them, within the refusal memory's bound.
    pub(crate) fn keep_refusal(&mut self, name: &str, why: &str) {
        self.refused
            .insert(name.to_string(), crate::compile::cut_words(why));
    }

    /// The operator's module compile places, for the rows of
    /// `crate::module`.
    pub(crate) fn module_compiles(&self) -> Arc<ModuleCompiles> {
        self.compiles.clone()
    }

    /// The time left to the run: the rows of `crate::module` read it
    /// before a compile starts, and start none with none left.
    pub(crate) fn time_left(&self) -> Duration {
        self.end.saturating_duration_since(Instant::now())
    }
}

/// What a run's body gets: its exports to call, and its data. Not its
/// store, so it cannot set the run's fuel, its epoch deadline or its
/// limiter, nor make a second instance:
///
/// ```compile_fail
/// fn refuel(exports: &mut tehas_operator::Exports<'_, ()>) {
///     exports.set_fuel(u64::MAX);
/// }
/// ```
///
/// ```compile_fail
/// fn no_deadline(exports: &mut tehas_operator::Exports<'_, ()>) {
///     exports.set_epoch_deadline(u64::MAX);
/// }
/// ```
///
/// ```compile_fail
/// use wasmtime::AsContextMut;
/// fn into_the_store(exports: &mut tehas_operator::Exports<'_, ()>) {
///     exports.as_context_mut().set_fuel(u64::MAX);
/// }
/// ```
pub struct Exports<'a, T: 'static> {
    store: &'a mut Store<Run<T>>,
    instance: &'a Instance,
}

impl<T: 'static> Exports<'_, T> {
    /// Calls the export `name` of the run's instance.
    pub fn call<P, R>(&mut self, name: &str, params: P) -> wasmtime::Result<R>
    where
        P: ComponentNamedList + Lower,
        R: ComponentNamedList + Lift,
    {
        let f = self
            .instance
            .get_typed_func::<P, R>(&mut *self.store, name)?;
        f.call(&mut *self.store, params)
    }

    /// Calls the driver: `driver.run` of the world with the run's
    /// context as its JSON text (api/plugin-ctx.schema.json). The outer
    /// error is the run's failure, the inner the driver's own answer.
    pub fn drive(&mut self, ctx: &Ctx) -> wasmtime::Result<Result<String, Error>> {
        let driver = interface("driver").expect("the world names its package");
        let text = ctx.text();
        self.call_in::<(&str,), (Result<String, Error>,)>(&driver, "run", (text.as_str(),))
            .map(|(answer,)| answer)
    }

    /// Calls the function `name` of the exported interface `face`, by its
    /// full name (`tehas:plugin/driver@2.0.0`).
    pub fn call_in<P, R>(&mut self, face: &str, name: &str, params: P) -> wasmtime::Result<R>
    where
        P: ComponentNamedList + Lower,
        R: ComponentNamedList + Lift,
    {
        let store = &mut *self.store;
        let Some(at) = self.instance.get_export_index(&mut *store, None, face) else {
            wasmtime::bail!("the component exports no {face}");
        };
        let Some(f) = self.instance.get_export_index(&mut *store, Some(&at), name) else {
            wasmtime::bail!("{face} has no {name}");
        };
        let f = self.instance.get_typed_func::<P, R>(&mut *store, &f)?;
        f.call(&mut *store, params)
    }

    /// The run's data, as the laws read what a run wrote: the rows of
    /// the run take their own data through the host functions, and no
    /// production body reads it whole.
    #[cfg(any(test, feature = "testing"))]
    pub fn data(&self) -> &T {
        &self.store.data().data
    }

    pub fn data_mut(&mut self) -> &mut T {
        &mut self.store.data_mut().data
    }
}

/// Moves the engine's epoch each tick until dropped.
struct Ticker {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Ticker {
    fn start(engine: Engine) -> std::io::Result<Ticker> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = thread::Builder::new()
            .name("tehas-epoch".into())
            .spawn(move || {
                while !stopped.load(Ordering::Acquire) {
                    thread::sleep(TICK);
                    engine.increment_epoch();
                }
            })?;
        Ok(Ticker {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The engine every run shares, the runs' slots, and the module compile
/// places every run shares: [`MODULE_COMPILES_MAX`](crate::module::MODULE_COMPILES_MAX)
/// compiles run at once across all runs.
pub struct Operator {
    engine: Engine,
    slots: Slots,
    module_compiles: Arc<ModuleCompiles>,
    _ticker: Ticker,
    /// What the engine's steady clock moves on by at a read. A law lowers
    /// it to hold the step past its knee, as the L43 and L44 laws of
    /// `tools/engine/laws.mjs` do for the harness's own face; every
    /// production run moves by [`STEP`](crate::engine::STEP). Each run
    /// copies it when it is made.
    #[cfg(any(test, feature = "testing"))]
    step: AtomicU64,
    /// The bytes the last finished run's memory limiter had counted: the
    /// peak of linear memory the law of the stepped clock reads (a linear
    /// memory never shrinks). Each run that ends writes it.
    #[cfg(any(test, feature = "testing"))]
    last_memory: AtomicUsize,
}

impl Operator {
    /// An operator that runs at most `cap` runs at once.
    pub fn new(cap: usize) -> wasmtime::Result<Operator> {
        if cap == 0 {
            wasmtime::bail!("a cap of 0 runs runs nothing");
        }
        let mut config = Config::new();
        // Wasm backtraces stay on: the adapter shim tells an import-argument
        // fault from an answer past its budget by the frames a fault carries
        // (`the_engine_keeps_wasm_backtraces_on`).
        config
            .wasm_component_model(true)
            .consume_fuel(true)
            .epoch_interruption(true)
            .wasm_memory64(false)
            .shared_memory(false);
        let engine = Engine::new(&config)?;
        let ticker = Ticker::start(engine.clone())?;
        Ok(Operator {
            engine,
            slots: Slots::new(cap),
            module_compiles: Arc::new(ModuleCompiles::default()),
            _ticker: ticker,
            #[cfg(any(test, feature = "testing"))]
            step: AtomicU64::new(crate::engine::STEP),
            #[cfg(any(test, feature = "testing"))]
            last_memory: AtomicUsize::new(0),
        })
    }

    /// The engine a component is compiled with.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The slots taken now: the runs running, and those whose host calls,
    /// abandoned at their deadline, have not ended. The number the laws
    /// read to see a run hold its slot and give it back.
    #[cfg(any(test, feature = "testing"))]
    pub fn running(&self) -> usize {
        self.slots.taken()
    }

    /// How many modules this operator has compiled, not kept from a
    /// run's earlier load: the number the laws read to see a repeated
    /// load compiled nothing.
    #[cfg(any(test, feature = "testing"))]
    pub fn module_compiles(&self) -> usize {
        self.module_compiles.compiled()
    }

    /// How many module compiles this operator has begun, the refused
    /// ones among them: the number the laws read to see refused bytes
    /// compiled once and the loads since then compiled nothing.
    #[cfg(any(test, feature = "testing"))]
    pub fn module_compile_attempts(&self) -> usize {
        self.module_compiles.attempted()
    }

    /// How many module compiles stand in flight now, each holding one
    /// of the places: the number the laws of the cap read. A run that
    /// waits for a place holds none and is not counted here.
    #[cfg(any(test, feature = "testing"))]
    pub fn module_compiling(&self) -> usize {
        self.module_compiles.in_flight()
    }

    /// The most module compiles ever seen in flight at one moment: the
    /// counter the law of the cap reads, so no sleep is its proof.
    #[cfg(any(test, feature = "testing"))]
    pub fn module_compiles_peak(&self) -> usize {
        self.module_compiles.peak()
    }

    /// The law's stand-in for a slow machine: every fresh module
    /// compile of this operator waits `at` before `Module::new`,
    /// holding its place the while. No row of an instance sets it.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_module_compile_delay(&self, at: Duration) {
        self.module_compiles.set_delay(at);
    }

    /// The law's step for the engine's steady clock: what `now` moves on
    /// by at each read, where `resolution` answers the same, for every
    /// run made after this word. A production build stands no setter and
    /// no step to move: the clock runs
    /// [`STEP`](crate::engine::STEP) alone.
    /// A step of zero would freeze the clock: the law's loads would spin
    /// against their time bound instead of pacing, which is a broken
    /// test, not a law.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_steady_step(&self, step: u64) {
        debug_assert!(step > 0, "a step of zero freezes the clock");
        self.step.store(step, Ordering::Relaxed);
    }

    /// The bytes the last finished run's memory limiter had counted: the
    /// peak of linear memory the run's own limiter saw. Read it after
    /// your own ask's run has ended, on an operator that runs nothing
    /// else the while: the counter names the last run, whoever's it was.
    #[cfg(any(test, feature = "testing"))]
    pub fn run_memory_peak(&self) -> usize {
        self.last_memory.load(Ordering::Relaxed)
    }

    /// Note the bytes the run's limiter has counted, for
    /// [`run_memory_peak`](Self::run_memory_peak) to read after the run.
    #[cfg(any(test, feature = "testing"))]
    fn note_memory<T: 'static>(&self, store: &Store<Run<T>>) {
        self.last_memory
            .store(store.data().memory.used(), Ordering::Relaxed);
    }

    /// Runs `component` once under `limits`: a fresh store holding `data`,
    /// one instance linked to `imports`, then `body` on its exports. The
    /// store and the instance end with the run.
    pub fn run<T: 'static, R>(
        &self,
        component: &Component,
        imports: &Imports<T>,
        limits: Limits,
        data: T,
        body: impl FnOnce(&mut Exports<'_, T>) -> wasmtime::Result<R>,
    ) -> Result<R, Ended> {
        let slot = Arc::new(self.slots.take().ok_or(Ended::Full)?);
        self.run_taken(slot, component, imports, limits, data, body)
    }

    /// Runs `component` once as [`run`](Self::run) does, but makes the
    /// store's data only once the run has its slot: a run refused `Full`
    /// makes nothing, so the invocation that builds the run's
    /// directories through `make` leaves no directory behind.
    pub fn run_made<T: 'static, R>(
        &self,
        component: &Component,
        imports: &Imports<T>,
        limits: Limits,
        make: impl FnOnce() -> Result<T, Ended>,
        body: impl FnOnce(&mut Exports<'_, T>) -> wasmtime::Result<R>,
    ) -> Result<R, Ended> {
        let slot = Arc::new(self.slots.take().ok_or(Ended::Full)?);
        let data = make()?;
        self.run_taken(slot, component, imports, limits, data, body)
    }

    fn run_taken<T: 'static, R>(
        &self,
        slot: Arc<Slot>,
        component: &Component,
        imports: &Imports<T>,
        limits: Limits,
        data: T,
        body: impl FnOnce(&mut Exports<'_, T>) -> wasmtime::Result<R>,
    ) -> Result<R, Ended> {
        let time = run_time(limits.time);
        let run = Run {
            memory: Memory::new(limits.memory),
            end: Instant::now() + time,
            slot,
            data,
            calls: 0,
            host_calls: limits.host_calls,
            steady: 0,
            #[cfg(any(test, feature = "testing"))]
            step: self.step.load(Ordering::Relaxed),
            kept: BTreeMap::new(),
            refused: BTreeMap::new(),
            compiles: self.module_compiles.clone(),
        };
        let mut store = Store::new(&self.engine, run);
        store.limiter(|run| &mut run.memory);
        store.set_fuel(limits.fuel).map_err(Ended::Failed)?;
        store.set_epoch_deadline(ticks(time));
        store.epoch_deadline_trap();
        let instance = imports
            .linker()
            .instantiate(&mut store, component)
            .map_err(|e| {
                #[cfg(any(test, feature = "testing"))]
                self.note_memory(&store);
                not_instantiated(e, store.data().memory.over)
            })?;
        let answer = body(&mut Exports {
            store: &mut store,
            instance: &instance,
        });
        #[cfg(any(test, feature = "testing"))]
        self.note_memory(&store);
        answer.map_err(|e| ended(e, store.data().memory.over))
    }
}

/// A run's time: its limit's, at most `MAX_TIME`.
fn run_time(time: Duration) -> Duration {
    time.min(MAX_TIME)
}

/// The ticks of `time`, rounded up, and one more: the first tick may come
/// at once, so a run is never trapped before its time.
fn ticks(time: Duration) -> u64 {
    let ticks = time.as_nanos().div_ceil(TICK.as_nanos()) + 1;
    u64::try_from(ticks).unwrap_or(u64::MAX)
}

/// Why a run's instantiation failed: an instance, memory or table past
/// the counts is the memory limit, and the rest as `ended` says. Only
/// wasmtime's instantiation speaks of the counts, so no other error is
/// read for their words.
fn not_instantiated(e: wasmtime::Error, over_memory: bool) -> Ended {
    if over_count(&e) {
        return Ended::Trapped(Cause::Memory);
    }
    ended(e, over_memory)
}

/// Why a run's call failed: a limit, named, or the run's own failure.
fn ended(e: wasmtime::Error, over_memory: bool) -> Ended {
    if over_memory {
        return Ended::Trapped(Cause::Memory);
    }
    match e.downcast_ref::<Trap>() {
        Some(Trap::Interrupt) => Ended::Trapped(Cause::Time),
        Some(Trap::OutOfFuel) => Ended::Trapped(Cause::Fuel),
        _ => Ended::Failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::{INSTANCES, MEMORIES, TABLES};

    /// Instantiates `instances` core instances of a module of `memories`
    /// empty memories and `tables` empty tables.
    fn parts(instances: usize, memories: usize, tables: usize) -> Result<(), Ended> {
        let operator = Operator::new(1).expect("an operator");
        let wat = format!(
            "(component (core module $M{}{}){})",
            " (memory 0)".repeat(memories),
            " (table 0 funcref)".repeat(tables),
            " (core instance (instantiate $M))".repeat(instances),
        );
        let component = Component::new(operator.engine(), wat).expect("it compiles");
        let imports = Imports::new(&operator);
        let limits = Limits::for_timeout(Duration::from_secs(30));
        operator.run(&component, &imports, limits, (), |_| Ok(()))
    }

    fn over(ended: Result<(), Ended>) -> bool {
        matches!(ended, Err(Ended::Trapped(Cause::Memory)))
    }

    #[test]
    fn the_counts_hold_up_to_their_limit_and_no_further() {
        parts(INSTANCES, 0, 0).expect("every instance");
        assert!(over(parts(INSTANCES + 1, 0, 0)), "one instance past");
        parts(MEMORIES, 1, 0).expect("every memory");
        assert!(over(parts(MEMORIES + 1, 1, 0)), "one memory past");
        parts(1, MEMORIES, 0).expect("every memory in one instance");
        assert!(over(parts(1, MEMORIES + 1, 0)), "one memory past in one");
        parts(TABLES, 0, 1).expect("every table");
        assert!(over(parts(TABLES + 1, 0, 1)), "one table past");
    }

    #[test]
    fn time_is_whole_ticks_rounded_up_and_one_more() {
        assert_eq!(ticks(Duration::ZERO), 1);
        assert_eq!(ticks(Duration::from_millis(1)), 2);
        assert_eq!(ticks(Duration::from_millis(10)), 2);
        assert_eq!(ticks(Duration::from_millis(11)), 3);
        assert_eq!(ticks(Duration::from_secs(600)), 60_001);
        assert_eq!(ticks(Duration::MAX), u64::MAX);
    }

    #[test]
    fn the_end_names_the_limit() {
        let fuel = wasmtime::Error::new(Trap::OutOfFuel);
        assert!(matches!(ended(fuel, false), Ended::Trapped(Cause::Fuel)));
        let time = wasmtime::Error::new(Trap::Interrupt);
        assert!(matches!(ended(time, false), Ended::Trapped(Cause::Time)));
        let own = wasmtime::Error::new(Trap::UnreachableCodeReached);
        assert!(matches!(ended(own, false), Ended::Failed(_)));
        let any = wasmtime::Error::new(Trap::UnreachableCodeReached);
        assert!(matches!(ended(any, true), Ended::Trapped(Cause::Memory)));
        let words = wasmtime::format_err!("resource limit exceeded: memory count too high at 1");
        assert!(matches!(ended(words, false), Ended::Failed(_)));
    }

    #[test]
    fn only_the_instantiation_names_a_count_past_its_limit() {
        let count =
            || wasmtime::format_err!("resource limit exceeded: memory count too high at 19");
        assert!(matches!(
            not_instantiated(count(), false),
            Ended::Trapped(Cause::Memory)
        ));
        let own = wasmtime::format_err!("unknown import");
        assert!(matches!(not_instantiated(own, false), Ended::Failed(_)));
        let grown = wasmtime::format_err!("unknown import");
        assert!(matches!(
            not_instantiated(grown, true),
            Ended::Trapped(Cause::Memory)
        ));
        assert!(matches!(ended(count(), false), Ended::Failed(_)));
    }

    #[test]
    fn a_runs_time_is_at_most_max_time() {
        assert_eq!(run_time(Duration::MAX), MAX_TIME);
        assert_eq!(run_time(MAX_TIME + Duration::from_nanos(1)), MAX_TIME);
        assert_eq!(run_time(Duration::from_secs(3)), Duration::from_secs(3));
        assert_eq!(run_time(Duration::ZERO), Duration::ZERO);
    }

    #[test]
    fn every_end_is_no_answer_to_a_gate() {
        let failed = || Ended::Failed(wasmtime::format_err!("boom"));
        assert_eq!(Ended::Full.no_answer(), NoAnswer::Busy);
        for cause in [Cause::Memory, Cause::Time, Cause::Fuel] {
            assert_eq!(Ended::Trapped(cause).no_answer(), NoAnswer::Trapped);
        }
        assert_eq!(failed().no_answer(), NoAnswer::Failed);
    }

    #[test]
    fn the_end_reads_as_its_cause() {
        assert_eq!(
            Ended::Trapped(Cause::Fuel).to_string(),
            "trapped on its fuel limit"
        );
        assert_eq!(Ended::Full.to_string(), "every run slot is taken");
    }

    /// The engine keeps wasm backtraces on. The adapter shim tells an
    /// import-argument fault from an answer past its budget by the frames
    /// wasmtime attaches to a fault that rises while the wasm runs
    /// (`Fault::of`): an engine built with no backtrace frames would report
    /// an import overrun as a cut, not a trap. The engine is built here, so
    /// the law is pinned here: a fault of the wasm's own carries frames.
    #[test]
    fn the_engine_keeps_wasm_backtraces_on() {
        let operator = Operator::new(1).expect("an operator");
        let wat = r#"(component
            (core module $M (func (export "f") unreachable))
            (core instance $m (instantiate $M))
            (func (export "f") (canon lift (core func $m "f"))))"#;
        let component = Component::new(operator.engine(), wat).expect("it compiles");
        let imports = Imports::new(&operator);
        let limits = Limits::for_timeout(Duration::from_secs(30));
        let ended = operator.run(&component, &imports, limits, (), |exports| {
            exports.call::<(), ()>("f", ())
        });
        let Ended::Failed(e) = ended.expect_err("unreachable traps") else {
            panic!("the run did not fail on its code's own fault");
        };
        assert!(
            e.downcast_ref::<wasmtime::WasmBacktrace>().is_some(),
            "the engine was built with no backtrace frames: the shim would \
             report an import overrun as a cut, not a trap"
        );
    }
}
