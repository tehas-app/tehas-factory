//! The limits of a run (docs/specs/2026-11-25-plugins-2.0.0-operator.md,
//! parts 1 and 1.4), each on a WAT component in `tests/limits/`: memory,
//! time and fuel trap the run and name their cause, a host call past its
//! deadline answers the world's `timeout` and the run goes on, each run has
//! its own instance, and runs past the cap are refused.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use tehas_operator::{Cause, Ended, Limits, Operator, Run, MAX_TIME, MEMORY};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use wasmtime::component::{Component, Linker};
use wasmtime::StoreContextMut;

const MIB: usize = 1 << 20;
const PAGE: usize = 64 * 1024;

fn component(operator: &Operator, wat: &str) -> Component {
    Component::new(operator.engine(), wat).expect("the component compiles")
}

fn limits() -> Limits {
    Limits::for_timeout(Duration::from_secs(30))
}

/// Runs `export` of the memory component with one argument, under `limits`.
fn grow(export: &str, arg: u32, limits: Limits) -> Result<i32, Ended> {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, include_str!("limits/memory.wat"));
    let linker = Linker::new(operator.engine());
    operator.run(&component, &linker, limits, (), |store, instance| {
        let f = instance.get_typed_func::<(u32,), (i32,)>(&mut *store, export)?;
        Ok(f.call(&mut *store, (arg,))?.0)
    })
}

fn cause(ended: Result<impl std::fmt::Debug, Ended>) -> Cause {
    match ended {
        Err(Ended::Trapped(cause)) => cause,
        other => panic!("not trapped: {other:?}"),
    }
}

// The memory component starts with two pages, one in each core instance,
// and a table of one element in each: 16 bytes past the two pages.

#[test]
fn memory_up_to_the_cap_grows() {
    let pages = (MEMORY / PAGE - 3) as u32;
    assert_eq!(grow("grow", pages, limits()).expect("within the cap"), 1);
}

#[test]
fn memory_past_the_cap_traps_naming_memory() {
    let pages = (MEMORY / PAGE - 2) as u32;
    assert_eq!(cause(grow("grow", pages, limits())), Cause::Memory);
    assert_eq!(Cause::Memory.to_string(), "memory");
}

#[test]
fn memory_of_every_instance_counts_in_the_one_cap() {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, include_str!("limits/memory.wat"));
    let linker = Linker::new(operator.engine());
    let half = (MEMORY / PAGE / 2) as u32;
    let ended = operator.run(&component, &linker, limits(), (), |store, instance| {
        let a = instance.get_typed_func::<(u32,), (i32,)>(&mut *store, "grow")?;
        let b = instance.get_typed_func::<(u32,), (i32,)>(&mut *store, "grow-other")?;
        assert_eq!(a.call(&mut *store, (half,))?.0, 1, "the first half fits");
        Ok(b.call(&mut *store, (half,))?.0)
    });
    assert_eq!(cause(ended), Cause::Memory);
}

#[test]
fn a_table_counts_in_the_memory_cap() {
    assert_eq!(grow("grow-table", 16, limits()).expect("a small table"), 1);
    let elements = (MEMORY / 8) as u32;
    assert_eq!(cause(grow("grow-table", elements, limits())), Cause::Memory);
}

#[test]
fn a_smaller_memory_cap_holds() {
    let limits = Limits {
        memory: 4 * MIB,
        ..limits()
    };
    assert_eq!(cause(grow("grow", 64, limits)), Cause::Memory);
}

fn spin(limits: Limits) -> (Result<(), Ended>, Duration) {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, include_str!("limits/spin.wat"));
    let linker = Linker::new(operator.engine());
    let start = Instant::now();
    let ended = operator.run(&component, &linker, limits, (), |store, instance| {
        let f = instance.get_typed_func::<(), ()>(&mut *store, "spin")?;
        f.call(&mut *store, ())
    });
    (ended, start.elapsed())
}

#[test]
fn a_spin_past_the_time_traps_naming_time() {
    let (ended, took) = spin(Limits {
        time: Duration::from_millis(200),
        fuel: u64::MAX,
        ..limits()
    });
    assert_eq!(cause(ended), Cause::Time);
    assert_eq!(Cause::Time.to_string(), "time");
    assert!(
        took >= Duration::from_millis(200),
        "trapped early: {took:?}"
    );
    assert!(took < Duration::from_secs(5), "trapped late: {took:?}");
}

#[test]
fn a_spin_past_its_fuel_traps_naming_fuel() {
    let (ended, took) = spin(Limits {
        fuel: 100_000,
        ..limits()
    });
    assert_eq!(cause(ended), Cause::Fuel);
    assert_eq!(Cause::Fuel.to_string(), "fuel");
    assert!(took < Duration::from_secs(5), "fuel ran long: {took:?}");
}

#[test]
fn the_time_is_the_manifests_timeout_at_most_600_seconds() {
    assert_eq!(MAX_TIME, Duration::from_secs(600));
    let short = Limits::for_timeout(Duration::from_secs(30));
    assert_eq!(short.time, Duration::from_secs(30));
    assert_eq!(short.memory, 128 * MIB);
    assert_eq!(Limits::for_timeout(Duration::from_secs(900)).time, MAX_TIME);
    // Fuel is a backstop: it outlasts the time, so time traps first.
    assert!(short.fuel > 30 * 1_000_000_000);
    assert!(Limits::for_timeout(Duration::from_secs(60)).fuel > short.fuel);
}

/// What the stub host functions of `stub.wat` do.
struct Stub {
    /// How long `wait` blocks before its call, in the host function, which
    /// no epoch reaches.
    before: Duration,
    /// How long `wait`'s call blocks, and its own deadline.
    sleep: Duration,
    deadline: Duration,
    /// Set once `wait`'s call has run.
    ran: Arc<AtomicBool>,
    /// `hold` waits on `entered`, then on `release`.
    gates: Option<(Arc<Barrier>, Arc<Barrier>)>,
}

impl Stub {
    fn wait(sleep: Duration, deadline: Duration) -> Stub {
        Stub {
            before: Duration::ZERO,
            sleep,
            deadline,
            ran: Arc::new(AtomicBool::new(false)),
            gates: None,
        }
    }
}

fn stub_linker(operator: &Operator) -> Linker<Run<Stub>> {
    let mut linker = Linker::new(operator.engine());
    let mut root = linker.root();
    root.func_wrap(
        "wait",
        |store: StoreContextMut<'_, Run<Stub>>, (): ()| -> wasmtime::Result<(Result<(), Error>,)> {
            let run = store.data();
            thread::sleep(run.data().before);
            let sleep = run.data().sleep;
            let ran = run.data().ran.clone();
            Ok((run.call(run.data().deadline, move || {
                thread::sleep(sleep);
                ran.store(true, Ordering::Release);
                Ok(())
            }),))
        },
    )
    .expect("wait links");
    root.func_wrap("hold", |store: StoreContextMut<'_, Run<Stub>>, (): ()| {
        if let Some((entered, release)) = &store.data().data().gates {
            entered.wait();
            release.wait();
        }
        Ok(())
    })
    .expect("hold links");
    linker
}

/// The answer of `wait`, then of `after`.
type Waited = Result<(Result<(), Error>, i32), Ended>;

fn wait(stub: Stub, limits: Limits) -> (Waited, Duration) {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, include_str!("limits/stub.wat"));
    let linker = stub_linker(&operator);
    let start = Instant::now();
    let ended = operator.run(&component, &linker, limits, stub, |store, instance| {
        let wait = instance.get_typed_func::<(), (Result<(), Error>,)>(&mut *store, "wait")?;
        let after = instance.get_typed_func::<(), (i32,)>(&mut *store, "after")?;
        let answer = wait.call(&mut *store, ())?.0;
        Ok((answer, after.call(&mut *store, ())?.0))
    });
    (ended, start.elapsed())
}

#[test]
fn a_host_call_within_its_deadline_answers() {
    let (ended, _) = wait(Stub::wait(Duration::ZERO, Duration::from_secs(5)), limits());
    assert_eq!(ended.expect("the run ends well"), (Ok(()), 7));
}

#[test]
fn a_host_call_past_its_deadline_answers_timeout_and_the_run_goes_on() {
    let (ended, took) = wait(
        Stub::wait(Duration::from_secs(3), Duration::from_millis(100)),
        limits(),
    );
    let (answer, after) = ended.expect("the run goes on");
    match answer {
        Err(Error::Timeout(why)) => assert!(why.contains("100 ms"), "{why}"),
        other => panic!("not a timeout: {other:?}"),
    }
    assert_eq!(after, 7, "the run went on after the call");
    assert!(
        took < Duration::from_secs(2),
        "the call was waited for: {took:?}"
    );
}

#[test]
fn a_host_calls_deadline_is_within_the_runs_time() {
    let (ended, took) = wait(
        Stub::wait(Duration::from_secs(3), Duration::from_secs(10)),
        Limits {
            time: Duration::from_millis(150),
            ..limits()
        },
    );
    // The call is cut at the run's end; the run then traps on its time at
    // the next instruction, or ends first.
    match ended {
        Ok((answer, _)) => assert!(matches!(answer, Err(Error::Timeout(_))), "{answer:?}"),
        Err(Ended::Trapped(Cause::Time)) => {}
        Err(other) => panic!("{other:?}"),
    }
    assert!(
        took < Duration::from_secs(2),
        "the call outlived the run: {took:?}"
    );
}

#[test]
fn a_host_call_made_after_the_runs_end_answers_timeout_and_never_runs() {
    let stub = Stub {
        before: Duration::from_millis(100),
        ..Stub::wait(Duration::ZERO, Duration::from_secs(5))
    };
    let ran = stub.ran.clone();
    let (ended, _) = wait(
        stub,
        Limits {
            time: Duration::from_millis(20),
            ..limits()
        },
    );
    // The call is made 80 ms past the run's end: it answers `timeout`, and
    // the run then traps on its time or ends first.
    match ended {
        Ok((answer, _)) => assert!(matches!(answer, Err(Error::Timeout(_))), "{answer:?}"),
        Err(Ended::Trapped(Cause::Time)) => {}
        Err(other) => panic!("{other:?}"),
    }
    thread::sleep(Duration::from_millis(100));
    assert!(!ran.load(Ordering::Acquire), "the call ran after the run");
}

#[test]
fn a_run_past_the_cap_is_refused_and_a_freed_slot_takes_the_next() {
    let operator = Operator::new(2).expect("an operator");
    let component = component(&operator, include_str!("limits/stub.wat"));
    let linker = stub_linker(&operator);
    let entered = Arc::new(Barrier::new(3));
    let release = Arc::new(Barrier::new(3));
    let held = |operator: &Operator| {
        let stub = Stub {
            gates: Some((entered.clone(), release.clone())),
            ..Stub::wait(Duration::ZERO, Duration::ZERO)
        };
        operator.run(&component, &linker, limits(), stub, |store, instance| {
            let hold = instance.get_typed_func::<(), ()>(&mut *store, "hold")?;
            hold.call(&mut *store, ())
        })
    };
    let after = |operator: &Operator| {
        let stub = Stub::wait(Duration::ZERO, Duration::ZERO);
        operator.run(&component, &linker, limits(), stub, |store, instance| {
            let after = instance.get_typed_func::<(), (i32,)>(&mut *store, "after")?;
            Ok(after.call(&mut *store, ())?.0)
        })
    };
    thread::scope(|s| {
        let one = s.spawn(|| held(&operator));
        let two = s.spawn(|| held(&operator));
        entered.wait();
        let running = operator.running();
        let third = after(&operator);
        // Let the held runs go before any assertion, so a failure fails
        // rather than hangs.
        release.wait();
        assert_eq!(running, 2);
        assert!(matches!(third, Err(Ended::Full)), "a third run ran");
        one.join().expect("one").expect("the first held run ends");
        two.join().expect("two").expect("the second held run ends");
    });
    assert_eq!(operator.running(), 0, "the slots are freed");
    assert_eq!(after(&operator).expect("a freed slot takes the next"), 7);
}

#[test]
fn a_cap_of_zero_is_refused() {
    assert!(Operator::new(0).is_err());
}

#[test]
fn each_run_has_its_own_instance() {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, include_str!("limits/counter.wat"));
    let linker = Linker::new(operator.engine());
    let bump = || {
        operator.run(&component, &linker, limits(), (), |store, instance| {
            let f = instance.get_typed_func::<(), (i32,)>(&mut *store, "bump")?;
            let first = f.call(&mut *store, ())?.0;
            Ok((first, f.call(&mut *store, ())?.0))
        })
    };
    assert_eq!(bump().expect("a run"), (1, 2));
    assert_eq!(
        bump().expect("the next run"),
        (1, 2),
        "a run saw another's state"
    );
}

#[test]
fn a_trap_of_the_plugins_own_is_a_failure_not_a_limit() {
    let operator = Operator::new(1).expect("an operator");
    let wat = r#"(component
      (core module $M (func (export "boom") unreachable))
      (core instance $m (instantiate $M))
      (func (export "boom") (canon lift (core func $m "boom"))))"#;
    let component = component(&operator, wat);
    let linker = Linker::new(operator.engine());
    let ended = operator.run(&component, &linker, limits(), (), |store, instance| {
        instance
            .get_typed_func::<(), ()>(&mut *store, "boom")?
            .call(&mut *store, ())
    });
    assert!(matches!(ended, Err(Ended::Failed(_))), "{ended:?}");
}

#[test]
fn memory64_and_shared_memory_are_refused() {
    let operator = Operator::new(1).expect("an operator");
    for memory in ["(memory i64 1)", "(memory 1 1 shared)"] {
        let wat =
            format!("(component (core module $M {memory}) (core instance $m (instantiate $M)))");
        assert!(
            Component::new(operator.engine(), &wat).is_err(),
            "{memory} compiled"
        );
    }
    let plain = "(component (core module $M (memory 1)) (core instance $m (instantiate $M)))";
    Component::new(operator.engine(), plain).expect("a plain memory compiles");
}

/// A component of `instances` core instances of a module that declares
/// `memories` memories and `tables` tables, each of size 0: none of them
/// counts a byte against the memory cap.
fn empty_parts(instances: usize, memories: usize, tables: usize) -> String {
    let mut wat = String::from("(component (core module $M");
    wat.push_str(&" (memory 0)".repeat(memories));
    wat.push_str(&" (table 0 funcref)".repeat(tables));
    wat.push(')');
    wat.push_str(&" (core instance (instantiate $M))".repeat(instances));
    wat.push(')');
    wat
}

fn instantiate(wat: &str) -> Result<(), Ended> {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, wat);
    let linker = Linker::new(operator.engine());
    operator.run(&component, &linker, limits(), (), |_, _| Ok(()))
}

// Each memory reserves gigabytes of address space however small it is, so
// a run of thousands of empty memories took the address space the other
// runs need (the reviewers' probe: 1,000 instances of ten 0-page memories).
#[test]
fn thousands_of_empty_memories_trap_naming_memory() {
    assert_eq!(cause(instantiate(&empty_parts(1000, 10, 0))), Cause::Memory);
}

#[test]
fn thousands_of_empty_tables_trap_naming_memory() {
    assert_eq!(cause(instantiate(&empty_parts(1000, 0, 10))), Cause::Memory);
}

#[test]
fn thousands_of_instances_trap_naming_memory() {
    assert_eq!(cause(instantiate(&empty_parts(4000, 0, 0))), Cause::Memory);
}

#[test]
fn a_few_memories_tables_and_instances_run() {
    instantiate(&empty_parts(4, 1, 1)).expect("an engine's worth runs");
}
