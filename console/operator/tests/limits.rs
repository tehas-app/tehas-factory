//! The limits of a run (docs/specs/2026-11-25-plugins-2.0.0-operator.md,
//! parts 1 and 1.4), each on a WAT component in `tests/limits/`: memory,
//! time and fuel trap the run and name their cause, every host function of
//! the world has the deadline of the H2 table and is held to it, a call
//! abandoned at its deadline keeps its run's slot until it ends, each run
//! has its own instance, and runs past the cap are refused.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tehas_operator::{
    Cause, Ended, Imports, Limits, Operator, FS_CALL, GIT_CALL, HOST_CALLS, MAX_TIME, MEMORY,
    MODEL_CALL,
};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use wasmtime::component::Component;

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
    let imports = Imports::new(&operator).expect("the imports");
    operator.run(&component, &imports, limits, (), |exports| {
        Ok(exports.call::<(u32,), (i32,)>(export, (arg,))?.0)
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
    let imports = Imports::new(&operator).expect("the imports");
    let half = (MEMORY / PAGE / 2) as u32;
    let ended = operator.run(&component, &imports, limits(), (), |exports| {
        let first = exports.call::<(u32,), (i32,)>("grow", (half,))?.0;
        assert_eq!(first, 1, "the first half fits");
        Ok(exports.call::<(u32,), (i32,)>("grow-other", (half,))?.0)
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
    let imports = Imports::new(&operator).expect("the imports");
    let start = Instant::now();
    let ended = operator.run(&component, &imports, limits, (), |exports| {
        exports.call::<(), ()>("spin", ())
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

/// What the stub's host functions do. They are linked through `Imports`,
/// so each call runs under the deadline of its row in `HOST_CALLS`.
#[derive(Clone, Default)]
struct Stub {
    /// How long `git.head` takes before its call, on the run's own thread,
    /// which no deadline reaches.
    before: Duration,
    /// How long `git.head`'s call and `log.log`'s call block.
    sleep: Duration,
    /// Set once `git.head`'s call has run.
    ran: Arc<AtomicBool>,
    /// `git.default-branch`'s call waits on `entered`, then on `release`.
    gates: Option<(Arc<Barrier>, Arc<Barrier>)>,
    /// What `log.log` wrote.
    lines: Arc<Mutex<Vec<String>>>,
}

fn stub_imports(operator: &Operator) -> Imports<Stub> {
    let mut imports = Imports::new(operator).expect("the imports");
    imports
        .func("git.head", |stub: &mut Stub, (): ()| {
            thread::sleep(stub.before);
            let (sleep, ran) = (stub.sleep, stub.ran.clone());
            Ok(move || {
                thread::sleep(sleep);
                ran.store(true, Ordering::Release);
                Ok(String::from("head"))
            })
        })
        .expect("git.head links");
    imports
        .func("git.default-branch", |stub: &mut Stub, (): ()| {
            let gates = stub.gates.clone();
            Ok(move || {
                if let Some((entered, release)) = gates {
                    entered.wait();
                    release.wait();
                }
                Ok(String::from("main"))
            })
        })
        .expect("git.default-branch links");
    imports
        .quiet("log.log", |stub: &mut Stub, (line,): (String,)| {
            let (sleep, lines) = (stub.sleep, stub.lines.clone());
            Ok(move || {
                thread::sleep(sleep);
                lines.lock().expect("the lines").push(line);
                Ok(())
            })
        })
        .expect("log.log links");
    imports
}

fn stub_run<R>(
    operator: &Operator,
    stub: Stub,
    limits: Limits,
    body: impl FnOnce(&mut tehas_operator::Exports<'_, Stub>) -> wasmtime::Result<R>,
) -> Result<R, Ended> {
    let component = component(operator, include_str!("limits/stub.wat"));
    let imports = stub_imports(operator);
    operator.run(&component, &imports, limits, stub, body)
}

/// The answer of `wait`, then of `after`.
type Waited = Result<(Result<String, Error>, i32), Ended>;

fn wait(stub: Stub, limits: Limits) -> (Waited, Duration) {
    let operator = Operator::new(1).expect("an operator");
    let start = Instant::now();
    let ended = stub_run(&operator, stub, limits, |exports| {
        let answer = exports.call::<(), (Result<String, Error>,)>("wait", ())?.0;
        Ok((answer, exports.call::<(), (i32,)>("after", ())?.0))
    });
    (ended, start.elapsed())
}

#[test]
fn a_host_call_within_its_deadline_answers() {
    let (ended, _) = wait(Stub::default(), limits());
    assert_eq!(
        ended.expect("the run ends well"),
        (Ok(String::from("head")), 7)
    );
}

#[test]
fn a_call_is_held_to_the_deadline_of_its_row() {
    // `git.head` has GIT_CALL and `log.log` FS_CALL, whatever the stub's
    // call takes: the operator chooses, not the host function.
    let slow = Stub {
        sleep: Duration::from_secs(15),
        ..Stub::default()
    };
    let log = slow.clone();
    let logged = thread::spawn(move || {
        let operator = Operator::new(1).expect("an operator");
        let start = Instant::now();
        let ended = stub_run(&operator, log, limits(), |exports| {
            exports.call::<(), ()>("log", ())?;
            Ok(exports.call::<(), (i32,)>("after", ())?.0)
        });
        (ended, start.elapsed())
    });
    let (ended, took) = wait(slow, limits());
    let (answer, after) = ended.expect("the run goes on");
    match answer {
        Err(Error::Timeout(why)) => assert!(why.contains("10000 ms"), "{why}"),
        other => panic!("not a timeout: {other:?}"),
    }
    assert_eq!(after, 7, "the run went on after the call");
    assert!(took >= GIT_CALL, "cut early: {took:?}");
    assert!(took < GIT_CALL + Duration::from_secs(3), "late: {took:?}");
    let (ended, took) = logged.join().expect("the log run");
    assert_eq!(ended.expect("the run goes on"), 7);
    assert!(took >= FS_CALL, "cut early: {took:?}");
    assert!(took < FS_CALL + Duration::from_secs(3), "late: {took:?}");
}

#[test]
fn a_host_calls_deadline_is_within_the_runs_time() {
    let (ended, took) = wait(
        Stub {
            sleep: Duration::from_secs(3),
            ..Stub::default()
        },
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
        ..Stub::default()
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
fn a_function_that_answers_nothing_runs_as_a_call() {
    let operator = Operator::new(1).expect("an operator");
    let stub = Stub::default();
    let lines = stub.lines.clone();
    let after = stub_run(&operator, stub, limits(), |exports| {
        exports.call::<(), ()>("log", ())?;
        Ok(exports.call::<(), (i32,)>("after", ())?.0)
    });
    assert_eq!(after.expect("the run ends well"), 7);
    assert_eq!(*lines.lock().expect("the lines"), ["a line"]);
}

/// Runs `hold`: its call waits on the stub's gates.
fn hold(
    operator: &Operator,
    gates: (Arc<Barrier>, Arc<Barrier>),
    limits: Limits,
) -> Result<(), Ended> {
    let stub = Stub {
        gates: Some(gates),
        ..Stub::default()
    };
    stub_run(operator, stub, limits, |exports| {
        exports.call::<(), ()>("hold", ())
    })
}

fn after(operator: &Operator) -> Result<i32, Ended> {
    stub_run(operator, Stub::default(), limits(), |exports| {
        Ok(exports.call::<(), (i32,)>("after", ())?.0)
    })
}

#[test]
fn a_run_past_the_cap_is_refused_and_a_freed_slot_takes_the_next() {
    let operator = Operator::new(2).expect("an operator");
    let entered = Arc::new(Barrier::new(3));
    let release = Arc::new(Barrier::new(3));
    let gates = || (entered.clone(), release.clone());
    thread::scope(|s| {
        let one = s.spawn(|| hold(&operator, gates(), limits()));
        let two = s.spawn(|| hold(&operator, gates(), limits()));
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
    settle(&operator);
    assert_eq!(operator.running(), 0, "the slots are freed");
    assert_eq!(after(&operator).expect("a freed slot takes the next"), 7);
}

/// Waits a little for calls that answered to end their threads.
fn settle(operator: &Operator) {
    let start = Instant::now();
    while operator.running() > 0 && start.elapsed() < Duration::from_secs(2) {
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_call_abandoned_at_the_runs_end_keeps_its_slot_until_it_ends() {
    let operator = Operator::new(1).expect("an operator");
    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let short = Limits {
        time: Duration::from_millis(200),
        ..limits()
    };
    thread::scope(|s| {
        let held = s.spawn(|| hold(&operator, (entered.clone(), release.clone()), short));
        entered.wait();
        let ended = held.join().expect("the held run");
        // The run is over, but its call still runs: the slot is the call's.
        let running = operator.running();
        let next = after(&operator);
        release.wait();
        match ended {
            Ok(()) | Err(Ended::Trapped(Cause::Time)) => {}
            Err(other) => panic!("{other:?}"),
        }
        assert_eq!(running, 1, "the abandoned call let its slot go");
        assert!(
            matches!(next, Err(Ended::Full)),
            "a run took the call's slot"
        );
    });
    settle(&operator);
    assert_eq!(operator.running(), 0, "the call's end frees the slot");
    assert_eq!(after(&operator).expect("the freed slot takes the next"), 7);
}

#[test]
fn every_function_of_the_world_has_the_deadline_of_its_h2_row() {
    let functions: BTreeSet<&str> = include_str!("../../../api/wit/functions.txt")
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let named: BTreeSet<&str> = HOST_CALLS.iter().map(|(name, _)| *name).collect();
    assert_eq!(named, functions, "the table and the world's functions");
    assert_eq!(named.len(), HOST_CALLS.len(), "a function twice");

    // Part 1.4's rows of a host call's deadline: `Each <names> ... | <n> s`.
    let spec = include_str!("../../../docs/specs/2026-11-25-plugins-2.0.0-operator.md");
    let part = &spec[spec.find("### 1.4 Default limits").expect("part 1.4")..];
    let part = &part[..part.find("### 1.5").expect("part 1.5")];
    let mut rows = 0;
    let mut covered = BTreeSet::new();
    for row in part.lines().filter(|l| l.starts_with("| Each `")) {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let secs: u64 = cells[2]
            .split_whitespace()
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|w| w[1] == "s")
            .map(|w| w[0].parse().expect("seconds"))
            .last()
            .unwrap_or_else(|| panic!("no seconds in {row}"));
        rows += 1;
        for name in cells[1].split('`').skip(1).step_by(2) {
            let prefix = name.trim_end_matches('*').trim_end_matches('.');
            let mut matched = 0;
            for (function, deadline) in HOST_CALLS {
                let whole = function == prefix;
                let within = function
                    .strip_prefix(prefix)
                    .is_some_and(|r| r.starts_with('.'));
                // `wasm.load` is its row's; the module's methods are not.
                if whole || (within && name != "wasm.load") {
                    assert_eq!(deadline, Duration::from_secs(secs), "{function}: {row}");
                    covered.insert(function);
                    matched += 1;
                }
            }
            assert!(matched > 0, "`{name}` names no function: {row}");
        }
    }
    assert_eq!(rows, 3, "part 1.4's rows of a call's deadline");
    // The functions part 1.4 has no row for: a run of the plugin's own
    // entry and a module's calls take the run's own time, as its limits
    // cover them (part 1.1), and a log line is a write of the run's.
    let rest: BTreeSet<&str> = functions.difference(&covered).copied().collect();
    assert_eq!(
        rest,
        BTreeSet::from([
            "log.log",
            "run.module",
            "wasm.module.call",
            "wasm.module.copy-in",
            "wasm.module.copy-out",
        ])
    );
    for (function, deadline) in HOST_CALLS {
        let want = match function {
            "log.log" => FS_CALL,
            f if rest.contains(f) => MAX_TIME,
            _ => continue,
        };
        assert_eq!(deadline, want, "{function}");
    }
    assert_eq!(MODEL_CALL, Duration::from_secs(300));
}

#[test]
fn only_the_worlds_functions_link() {
    let operator = Operator::new(1).expect("an operator");
    let mut imports: Imports<()> = Imports::new(&operator).expect("the imports");
    for name in [
        "fs.chmod",
        "wasi:clocks/monotonic-clock.now",
        "head",
        "git",
        "",
    ] {
        let linked = imports.func(name, |_: &mut (), (): ()| Ok(|| Ok(String::new())));
        assert!(linked.is_err(), "{name} linked");
        let linked = imports.quiet(name, |_: &mut (), (): ()| Ok(|| Ok(())));
        assert!(linked.is_err(), "{name} linked quietly");
    }
    imports
        .func("git.head", |_: &mut (), (): ()| Ok(|| Ok(String::new())))
        .expect("a function of the world links");
}

#[test]
fn a_cap_of_zero_is_refused() {
    assert!(Operator::new(0).is_err());
}

#[test]
fn each_run_has_its_own_instance() {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, include_str!("limits/counter.wat"));
    let imports = Imports::new(&operator).expect("the imports");
    let bump = || {
        operator.run(&component, &imports, limits(), (), |exports| {
            let first = exports.call::<(), (i32,)>("bump", ())?.0;
            Ok((first, exports.call::<(), (i32,)>("bump", ())?.0))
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
    let imports = Imports::new(&operator).expect("the imports");
    let ended = operator.run(&component, &imports, limits(), (), |exports| {
        exports.call::<(), ()>("boom", ())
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
    let imports = Imports::new(&operator).expect("the imports");
    operator.run(&component, &imports, limits(), (), |_| Ok(()))
}

// Each memory reserves gigabytes of address space however small it is, so
// a run of thousands of empty memories took the address space the other
// runs need (a probe: 1,000 instances of ten 0-page memories).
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

// Only an error of the instantiation is read as a count past its limit: an
// error of the body or of a host function, whatever its words, is the run's
// own failure.
#[test]
fn an_error_of_the_body_that_reads_as_a_count_is_the_runs_own_failure() {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, include_str!("limits/counter.wat"));
    let imports = Imports::new(&operator).expect("the imports");
    let ended: Result<(), Ended> = operator.run(&component, &imports, limits(), (), |_| {
        wasmtime::bail!("resource limit exceeded: memory count too high at 1")
    });
    assert!(matches!(ended, Err(Ended::Failed(_))), "{ended:?}");
}

#[test]
fn a_time_past_the_most_is_held_to_it() {
    let operator = Operator::new(1).expect("an operator");
    let component = component(&operator, include_str!("limits/counter.wat"));
    let imports = Imports::new(&operator).expect("the imports");
    let forever = Limits {
        time: Duration::MAX,
        ..limits()
    };
    let bumped = operator.run(&component, &imports, forever, (), |exports| {
        Ok(exports.call::<(), (i32,)>("bump", ())?.0)
    });
    assert_eq!(bumped.expect("a run with no end runs"), 1);
}

#[test]
fn the_body_reads_and_keeps_the_runs_data() {
    let operator = Operator::new(1).expect("an operator");
    let stub = Stub::default();
    let lines = stub.lines.clone();
    let kept = stub_run(&operator, stub, limits(), |exports| {
        exports.call::<(), ()>("log", ())?;
        exports.data_mut().before = Duration::from_millis(1);
        Ok((
            exports.data().lines.lock().expect("the lines").len(),
            exports.data().before,
        ))
    });
    assert_eq!(
        kept.expect("the run ends well"),
        (1, Duration::from_millis(1))
    );
    assert_eq!(lines.lock().expect("the lines").len(), 1);
}
