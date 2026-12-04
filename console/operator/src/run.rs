//! The operator: one engine for every run, an epoch ticker for the time
//! limit, and the cap on runs at once. Each run gets a store and an
//! instance of its own, which end with it, so nothing passes between two
//! runs or two plugins.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use wasmtime::component::{Component, Instance, Linker};
use wasmtime::{Config, Engine, Store, Trap};

use crate::deadline;
use crate::limits::{over_count, Cause, Limits, Memory};
use crate::slots::Slots;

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

impl fmt::Display for Ended {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ended::Full => f.write_str("every run slot is taken"),
            Ended::Trapped(cause) => write!(f, "trapped on its {cause} limit"),
            Ended::Failed(e) => write!(f, "failed: {e}"),
        }
    }
}

/// A run's store data: its memory count, its end, and what the host
/// functions keep (`data`).
pub struct Run<T> {
    memory: Memory,
    end: Instant,
    data: T,
}

impl<T> Run<T> {
    pub fn data(&self) -> &T {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut T {
        &mut self.data
    }

    /// A host call under its own deadline, cut to what is left of the run:
    /// past it the call answers `timeout` and is abandoned.
    pub fn call<R: Send + 'static>(
        &self,
        own: Duration,
        call: impl FnOnce() -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        deadline::call(deadline::within_run(own, self.end, Instant::now()), call)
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

/// The engine every run shares, and the runs' slots.
pub struct Operator {
    engine: Engine,
    slots: Slots,
    _ticker: Ticker,
}

impl Operator {
    /// An operator that runs at most `cap` runs at once.
    pub fn new(cap: usize) -> wasmtime::Result<Operator> {
        if cap == 0 {
            wasmtime::bail!("a cap of 0 runs runs nothing");
        }
        let mut config = Config::new();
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
            _ticker: ticker,
        })
    }

    /// The engine a component is compiled with.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The runs running now.
    pub fn running(&self) -> usize {
        self.slots.taken()
    }

    /// Runs `component` once under `limits`: a fresh store holding `data`,
    /// one instance, then `body` on it. The store and the instance end
    /// with the run.
    pub fn run<T, R>(
        &self,
        component: &Component,
        linker: &Linker<Run<T>>,
        limits: Limits,
        data: T,
        body: impl FnOnce(&mut Store<Run<T>>, &Instance) -> wasmtime::Result<R>,
    ) -> Result<R, Ended> {
        let _slot = self.slots.take().ok_or(Ended::Full)?;
        let run = Run {
            memory: Memory::new(limits.memory),
            end: Instant::now() + limits.time,
            data,
        };
        let mut store = Store::new(&self.engine, run);
        store.limiter(|run| &mut run.memory);
        store.set_fuel(limits.fuel).map_err(Ended::Failed)?;
        store.set_epoch_deadline(ticks(limits.time));
        store.epoch_deadline_trap();
        let answer = linker
            .instantiate(&mut store, component)
            .and_then(|instance| body(&mut store, &instance));
        answer.map_err(|e| ended(e, store.data().memory.over))
    }
}

/// The ticks of `time`, rounded up, and one more: the first tick may come
/// at once, so a run is never trapped before its time.
fn ticks(time: Duration) -> u64 {
    let ticks = time.as_nanos().div_ceil(TICK.as_nanos()) + 1;
    u64::try_from(ticks).unwrap_or(u64::MAX)
}

/// Why a run's call failed: a limit, named, or the run's own failure. An
/// instance, memory or table past the counts is the memory limit.
fn ended(e: wasmtime::Error, over_memory: bool) -> Ended {
    if over_memory || over_count(&e) {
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
        let imports = Imports::new(&operator).expect("the imports");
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
    fn the_end_reads_as_its_cause() {
        assert_eq!(
            Ended::Trapped(Cause::Fuel).to_string(),
            "trapped on its fuel limit"
        );
        assert_eq!(Ended::Full.to_string(), "every run slot is taken");
    }
}
