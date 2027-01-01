//! The module engine of part 1.1, run as a plugin runs: the WAT probe of
//! `tests/module_laws/probe.wat` calls `wasm.load`, the module methods
//! and `run.module` through the canonical ABI into `tehas_operator`'s
//! real rows. The rows answer only the modules the ask carried, so every
//! law hands the run its own `Entries`; the operator reads no repository.
//! The laws here need no JavaScript engine: a row's answer is the
//! operator's own, so all of them run always.

use std::sync::{Arc, Mutex, PoisonError};

use tehas_operator::{add_run, add_wasm, Entries, Exports, Imports, Limits, Operator};
use tehas_plugin_api::bindings::tehas::plugin::run::Exit;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::grant::Grants;
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::Log;
use wasmtime::component::Component;

/// The run's log port: the lines that arrived, for the laws that hold
/// `fd_write` of 1 and 2 to the run's log.
#[derive(Clone, Default)]
struct Ports {
    logged: Arc<Mutex<Vec<String>>>,
}

impl Log for Ports {
    fn log(&mut self, line: String) {
        self.logged
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line);
    }
}

/// One law's run: the probe, the real rows over the modules named here,
/// and the body that drives it. The modules are WAT text, compiled to
/// bytes here: the audit reads bytes, and text is not a module.
fn laws<R>(
    modules: &[(&str, &str)],
    limits: Limits,
    body: impl FnOnce(&mut Exports<'_, Host<Ports>>) -> wasmtime::Result<R>,
) -> Result<R, tehas_operator::Ended> {
    let operator = Operator::new(1).expect("an operator");
    laws_with(&operator, modules, limits, body)
}

/// The same on an operator the law keeps: the laws of the module
/// compile caps drive several runs of one operator, whose places,
/// counters and stand-in delay it reads.
fn laws_with<R>(
    operator: &Operator,
    modules: &[(&str, &str)],
    limits: Limits,
    body: impl FnOnce(&mut Exports<'_, Host<Ports>>) -> wasmtime::Result<R>,
) -> Result<R, tehas_operator::Ended> {
    let entries = Entries::of(
        &modules
            .iter()
            .map(|(name, text)| tehas_core::plugin::door::ModuleBytes {
                name: name.to_string(),
                bytes: wat::parse_str(text).expect("the module compiles"),
            })
            .collect::<Vec<_>>(),
    );
    let component = Component::new(operator.engine(), include_str!("../module_laws/probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(operator);
    add_wasm(&mut imports, entries.clone()).expect("the rows link");
    add_run(&mut imports, entries).expect("the run row links");
    operator.run(
        &component,
        &imports,
        limits,
        Host::new(Grants::new(Vec::new()), Ports::default()),
        body,
    )
}

/// The same, answering with the lines the run logged too.
fn laws_logging<R>(
    modules: &[(&str, &str)],
    body: impl FnOnce(&mut Exports<'_, Host<Ports>>) -> wasmtime::Result<R>,
) -> Result<(R, Vec<String>), tehas_operator::Ended> {
    let ports = Ports::default();
    let entries = Entries::of(
        &modules
            .iter()
            .map(|(name, text)| tehas_core::plugin::door::ModuleBytes {
                name: name.to_string(),
                bytes: wat::parse_str(text).expect("the module compiles"),
            })
            .collect::<Vec<_>>(),
    );
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), include_str!("../module_laws/probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    add_wasm(&mut imports, entries.clone()).expect("the rows link");
    add_run(&mut imports, entries).expect("the run row links");
    let answer = operator.run(
        &component,
        &imports,
        Limits::for_timeout(std::time::Duration::from_secs(30)),
        Host::new(Grants::new(Vec::new()), ports.clone()),
        body,
    )?;
    let lines = {
        let held = ports.logged.lock().unwrap_or_else(PoisonError::into_inner);
        held.clone()
    };
    Ok((answer, lines))
}

fn limits() -> Limits {
    Limits::for_timeout(std::time::Duration::from_secs(30))
}

/// A module of pure compute: a memory, numbers over numbers, one export
/// of another shape, and a trap. Named, so it holds a name section.
const PURE: &str = "
(module $score
  (memory (export \"memory\") 1)
  (func (export \"double\") (param f64) (result f64) local.get 0 f64.const 2 f64.mul)
  (func (export \"score\") (param f64) (param f64) (result f64) local.get 0 local.get 1 f64.add)
  (func (export \"bad\") (param i32) (result i32) local.get 0)
  (func (export \"boom\") unreachable))
";

#[test]
fn a_name_the_ask_did_not_carry_is_refused_by_name() {
    laws(&[("score", PURE)], limits(), |exports| {
        let answer = exports.call::<_, (Result<(), Error>,)>("load", ("map",))?.0;
        match answer {
            Err(Error::Missing(why)) => assert!(
                why.contains("map") && why.contains("wasm.load"),
                "the refusal names nothing: {why}"
            ),
            other => panic!("an uncarried name answered {other:?}"),
        }
        // And the run goes on after a refusal.
        assert_eq!(exports.call::<(), (i32,)>("after", ())?.0, 7);
        Ok(())
    })
    .expect("no name ends a run");
}

#[test]
fn a_run_of_an_entry_the_ask_did_not_carry_is_refused_by_name() {
    laws(&[("score", PURE)], limits(), |exports| {
        let answer = exports
            .call::<_, (Result<Exit, Error>,)>(
                "run-module",
                (
                    "dist/wasm/map.wasm".to_string(),
                    Vec::<String>::new(),
                    Vec::<(String, String)>::new(),
                ),
            )?
            .0;
        match answer {
            Err(Error::Missing(why)) => assert!(
                why.contains("run.module") && why.contains("map"),
                "the refusal names nothing: {why}"
            ),
            other => panic!("an uncarried entry answered {other:?}"),
        }
        Ok(())
    })
    .expect("no entry ends a run");
}

#[test]
fn a_module_importing_beyond_the_pure_set_is_refused_by_name_at_load() {
    // fd_write is allowed; fd_read is not, and the refusal says so before
    // the module ever instantiates (part 1.1's audit, the one audit).
    let reader = "
(module $reader
  (import \"wasi_snapshot_preview1\" \"fd_read\"
    (func (param i32 i32 i32 i32) (result i32)))
  (memory (export \"memory\") 1))
";
    laws(&[("reader", reader)], limits(), |exports| {
        let answer = exports
            .call::<_, (Result<(), Error>,)>("load", ("reader",))?
            .0;
        match answer {
            Err(Error::Refused(why)) => assert!(
                why.contains("fd_read"),
                "the refusal does not name the import: {why}"
            ),
            other => panic!("a refused import answered {other:?}"),
        }
        Ok(())
    })
    .expect("no module ends a run");
}

#[test]
fn a_module_of_no_name_section_is_refused() {
    // The same audit vetting answers with, run always: a stripped module
    // is refused, bytes and all.
    let stripped = "(module (memory (export \"memory\") 1))";
    laws(&[("stripped", stripped)], limits(), |exports| {
        let answer = exports
            .call::<_, (Result<(), Error>,)>("load", ("stripped",))?
            .0;
        match answer {
            Err(Error::Refused(why)) => assert!(
                why.contains("name section"),
                "the refusal does not name the rule: {why}"
            ),
            other => panic!("a stripped module answered {other:?}"),
        }
        Ok(())
    })
    .expect("no module ends a run");
}

#[test]
fn a_module_of_the_ask_loads_calls_and_copies_within_the_caps() {
    laws(&[("score", PURE)], limits(), |exports| {
        exports
            .call::<_, (Result<(), Error>,)>("load", ("score",))?
            .0?;
        let called = exports
            .call::<_, (Result<Vec<f64>, Error>,)>("call", ("score", vec![1.0, 2.0]))?
            .0?;
        assert_eq!(called, vec![3.0], "score(1, 2) did not add");
        exports
            .call::<_, (Result<(), Error>,)>("copy-in", (1024u32, vec![7u8, 8, 9]))?
            .0?;
        let back = exports
            .call::<_, (Result<Vec<u8>, Error>,)>("copy-out", (1024u32, 3u32))?
            .0?;
        assert_eq!(back, vec![7, 8, 9], "the copy did not round-trip");
        Ok(())
    })
    .expect("the pure module ran");
}

#[test]
fn a_call_of_another_shape_and_of_nothing_are_answered_by_name() {
    laws(&[("score", PURE)], limits(), |exports| {
        exports
            .call::<_, (Result<(), Error>,)>("load", ("score",))?
            .0?;
        match exports
            .call::<_, (Result<Vec<f64>, Error>,)>("call", ("bad", Vec::<f64>::new()))?
            .0
        {
            Err(Error::Refused(why)) => assert!(
                why.contains("numbers"),
                "the refusal does not name the rule: {why}"
            ),
            other => panic!("a call over i32 answered {other:?}"),
        }
        match exports
            .call::<_, (Result<Vec<f64>, Error>,)>("call", ("nothing", vec![1.0]))?
            .0
        {
            Err(Error::Missing(why)) => {
                assert!(why.contains("nothing"), "the refusal names nothing: {why}")
            }
            other => panic!("a call of nothing answered {other:?}"),
        }
        match exports
            .call::<_, (Result<Vec<f64>, Error>,)>("call", ("double", vec![1.0, 2.0]))?
            .0
        {
            Err(Error::Refused(why)) => {
                assert!(why.contains("double"), "the refusal names nothing: {why}")
            }
            other => panic!("a call of the wrong shape answered {other:?}"),
        }
        Ok(())
    })
    .expect("a call of another shape ends nothing");
}

#[test]
fn a_copy_past_the_modules_memory_is_refused() {
    laws(&[("score", PURE)], limits(), |exports| {
        exports
            .call::<_, (Result<(), Error>,)>("load", ("score",))?
            .0?;
        match exports
            .call::<_, (Result<(), Error>,)>("copy-in", (u32::MAX - 1, vec![1u8, 2, 3, 4]))?
            .0
        {
            Err(Error::Refused(why)) => assert!(
                why.contains("past"),
                "the refusal does not name the bound: {why}"
            ),
            other => panic!("a copy past the memory answered {other:?}"),
        }
        match exports
            .call::<_, (Result<Vec<u8>, Error>,)>("copy-out", (0u32, 1u32 << 20))?
            .0
        {
            Err(Error::Refused(why)) => assert!(
                why.contains("past"),
                "the refusal does not name the bound: {why}"
            ),
            other => panic!("a read past the memory answered {other:?}"),
        }
        Ok(())
    })
    .expect("a copy past the memory ends nothing");
}

#[test]
fn the_module_budget_holds_at_its_cap() {
    // One name, sixteen loads: the seventeenth is the named `budget`,
    // and the run that made them goes on.
    laws(&[("score", PURE)], limits(), |exports| {
        for _ in 0..tehas_plugin_api::budget::MODULES {
            exports
                .call::<_, (Result<(), Error>,)>("load", ("score",))?
                .0
                .expect("a load within the cap");
        }
        match exports
            .call::<_, (Result<(), Error>,)>("load", ("score",))?
            .0
        {
            Err(Error::Budget(why)) => {
                assert!(why.contains("modules"), "the refusal names nothing: {why}")
            }
            other => panic!("the seventeenth load answered {other:?}"),
        }
        Ok(())
    })
    .expect("a spent module budget ends no run");
}

#[test]
fn the_host_call_cap_holds_over_the_module_rows() {
    // load, call and copy-in spend the run's three calls; the copy-out
    // is refused `budget`, and a refusal of the rules still answers by
    // name after that, spending nothing.
    let limits = Limits {
        host_calls: 3,
        ..limits()
    };
    laws(&[("score", PURE)], limits, |exports| {
        exports
            .call::<_, (Result<(), Error>,)>("load", ("score",))?
            .0?;
        exports
            .call::<_, (Result<Vec<f64>, Error>,)>("call", ("double", vec![1.0]))?
            .0?;
        exports
            .call::<_, (Result<(), Error>,)>("copy-in", (1024u32, vec![1u8]))?
            .0?;
        match exports
            .call::<_, (Result<Vec<u8>, Error>,)>("copy-out", (1024u32, 1u32))?
            .0
        {
            Err(Error::Budget(why)) => assert!(
                why.contains("host calls"),
                "the refusal names nothing: {why}"
            ),
            other => panic!("a call past the cap answered {other:?}"),
        }
        match exports.call::<_, (Result<(), Error>,)>("load", ("map",))?.0 {
            Err(Error::Missing(_)) => {}
            other => panic!("a refusal past the cap answered {other:?}"),
        }
        Ok(())
    })
    .expect("a spent call cap ends no run");
}

#[test]
fn a_module_over_the_runs_memory_cap_is_a_named_budget() {
    // The probe's own memory is one page; a module of eight past a cap of
    // two is the named `budget`, before the run traps.
    let big = "(module $big (memory (export \"memory\") 8))";
    let limits = Limits {
        memory: 2 * 64 * 1024,
        ..limits()
    };
    laws(&[("big", big)], limits, |exports| {
        match exports.call::<_, (Result<(), Error>,)>("load", ("big",))?.0 {
            Err(Error::Budget(why)) => {
                assert!(why.contains("memory"), "the refusal names nothing: {why}")
            }
            other => panic!("a module over the cap answered {other:?}"),
        }
        Ok(())
    })
    .expect("an over-sized module ends no run");
}

/// A program of a counted loop, the fuel burn of the two laws below.
/// The write before the growth writes nothing (an empty iovec), but the
/// call it is stands between the count and the growth: wasmtime writes
/// the fuel a function spent back to its store at a wasm call, a
/// function return and the out-of-gas check, and a trapped growth does
/// none of those.
fn count_program(name: &str, count: u32, grow: bool) -> String {
    let grow = if grow {
        " (drop (call $fd_write (i32.const 2) (i32.const 8) (i32.const 1) (i32.const 32))) \
         (drop (memory.grow (i32.const 4)))"
    } else {
        ""
    };
    format!(
        "(module ${name} \
         (import \"wasi_snapshot_preview1\" \"fd_write\" \
           (func $fd_write (param i32 i32 i32 i32) (result i32))) \
         (memory (export \"memory\") 1) \
         (func (export \"_start\") (local $i i32) \
         (loop $l (local.set $i (i32.add (local.get $i) (i32.const 1))) \
         (br_if $l (i32.lt_u (local.get $i) (i32.const {count})))){grow}))"
    )
}

/// The fuel of the two laws below: one count of 200 000 turns with room,
/// and less than two. The count's cost is fixed by the pinned wasmtime:
/// a scan measured eight fuel a turn, so the burn spends 1.6M and the
/// second program of 400 000 turns needs the rest and more.
const BURN_FUEL: u64 = 4_000_000;

fn burn_limits() -> Limits {
    Limits {
        memory: 2 * 64 * 1024,
        fuel: BURN_FUEL,
        ..limits()
    }
}

fn run_module(
    exports: &mut Exports<'_, Host<Ports>>,
    entry: &str,
) -> wasmtime::Result<Result<Exit, Error>> {
    Ok(exports
        .call::<_, (Result<Exit, Error>,)>(
            "run-module",
            (
                entry.to_string(),
                Vec::<String>::new(),
                Vec::<(String, String)>::new(),
            ),
        )?
        .0)
}

#[test]
fn a_program_that_grows_past_the_cap_is_a_named_budget_not_the_runs_end() {
    // The burn answers `budget` and the run lives: this pins the fuel of
    // the law below, where the same burn must instead end the run on the
    // second program's fuel. If the count's cost ever outgrows the room
    // of `BURN_FUEL`, this law says so by name, and not by an ending.
    let burn = count_program("burn", 200_000, true);
    laws(&[("burn", &burn)], burn_limits(), |exports| {
        match run_module(exports, "dist/wasm/burn.wasm")? {
            Err(Error::Budget(why)) => {
                assert!(why.contains("memory"), "the refusal names nothing: {why}")
            }
            other => panic!("a program past the cap answered {other:?}"),
        }
        assert_eq!(exports.call::<(), (i32,)>("after", ())?.0, 7);
        Ok(())
    })
    .expect("a burn past the cap ends no run");
}

#[test]
fn a_program_that_grows_past_the_cap_leaves_the_run_the_fuel_it_spent() {
    // The burn spent a count's fuel and trapped past the cap: the named
    // `budget` answer must not give that fuel back, or a plugin could
    // burn fuel and grow past the cap to undo the spend, up to the host
    // call cap. The second program counts twice as long: its fuel is
    // twice what the burn spent, so it stands only in fuel the burn
    // never took. Its fuel ending the run is the law; the law above
    // holds that the burn itself ends nothing.
    let burn = count_program("burn", 200_000, true);
    let spend = count_program("spend", 400_000, false);
    let r = laws(
        &[("burn", &burn), ("spend", &spend)],
        burn_limits(),
        |exports| -> wasmtime::Result<()> {
            match run_module(exports, "dist/wasm/burn.wasm")? {
                Err(Error::Budget(why)) => {
                    assert!(why.contains("memory"), "the refusal names nothing: {why}")
                }
                other => panic!("a program past the cap answered {other:?}"),
            }
            let answer = run_module(exports, "dist/wasm/spend.wasm")?;
            panic!("the second program answered {answer:?}, with the run still whole");
        },
    );
    match r {
        Err(tehas_operator::Ended::Trapped(_)) | Err(tehas_operator::Ended::Failed(_)) => {}
        other => panic!("the pair ended as {other:?}, not on the second program's fuel"),
    }
}

#[test]
fn a_program_exits_with_the_code_it_asked_for_and_its_writes_come_back() {
    let program = "
(module $program
  (import \"wasi_snapshot_preview1\" \"fd_write\"
    (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (import \"wasi_snapshot_preview1\" \"proc_exit\" (func $proc_exit (param i32)))
  (memory (export \"memory\") 1)
  (data (i32.const 4) \"hi\\n\")
  (data (i32.const 8) \"\\04\\00\\00\\00\\03\\00\\00\\00\")
  (func (export \"_start\")
    (drop (call $fd_write (i32.const 1) (i32.const 8) (i32.const 1) (i32.const 32)))
    (call $proc_exit (i32.const 3))))
";
    let (answer, lines) = laws_logging(&[("program", program)], |exports| {
        Ok(exports
            .call::<_, (Result<Exit, Error>,)>(
                "run-module",
                (
                    "dist/wasm/program.wasm".to_string(),
                    Vec::<String>::new(),
                    Vec::<(String, String)>::new(),
                ),
            )?
            .0?)
    })
    .expect("the program ended well");
    assert_eq!(
        answer,
        Exit {
            stdout: "hi\n".to_string(),
            code: 3,
        }
    );
    assert!(lines.is_empty(), "fd 1 wrote to the log: {lines:?}");
}

#[test]
fn a_programs_other_file_descriptors_are_the_run_log() {
    let logger = "
(module $logger
  (import \"wasi_snapshot_preview1\" \"fd_write\"
    (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (memory (export \"memory\") 1)
  (data (i32.const 4) \"one\\ntwo\\n\")
  (data (i32.const 16) \"\\04\\00\\00\\00\\08\\00\\00\\00\")
  (func (export \"_start\")
    (drop (call $fd_write (i32.const 2) (i32.const 16) (i32.const 1) (i32.const 32)))))
";
    let (answer, lines) = laws_logging(&[("logger", logger)], |exports| {
        Ok(exports
            .call::<_, (Result<Exit, Error>,)>(
                "run-module",
                (
                    "dist/wasm/logger.wasm".to_string(),
                    Vec::<String>::new(),
                    Vec::<(String, String)>::new(),
                ),
            )?
            .0?)
    })
    .expect("the logger ended well");
    assert_eq!(
        answer,
        Exit {
            stdout: String::new(),
            code: 0,
        }
    );
    assert_eq!(lines, ["one", "two"], "the log holds what it should not");
}

#[test]
fn a_loaded_module_writes_are_the_run_log() {
    let writer = "
(module $writer
  (import \"wasi_snapshot_preview1\" \"fd_write\"
    (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (memory (export \"memory\") 1)
  (data (i32.const 4) \"loaded\\n\")
  (data (i32.const 16) \"\\04\\00\\00\\00\\07\\00\\00\\00\")
  (func (export \"say\")
    (drop (call $fd_write (i32.const 2) (i32.const 16) (i32.const 1) (i32.const 32)))))
";
    let ((), lines) = laws_logging(&[("writer", writer)], |exports| {
        exports
            .call::<_, (Result<(), Error>,)>("load", ("writer",))?
            .0?;
        exports
            .call::<_, (Result<Vec<f64>, Error>,)>("call", ("say", Vec::<f64>::new()))?
            .0?;
        Ok(())
    })
    .expect("the writer ran");
    assert_eq!(lines, ["loaded"], "a loaded module's write went elsewhere");
}

#[test]
fn a_loaded_module_of_a_start_section_is_refused() {
    // A loaded module runs no entry: the start section is one.
    let starter = "(module $starter (memory (export \"memory\") 1) (start $nop) (func $nop))";
    laws(&[("starter", starter)], limits(), |exports| {
        match exports
            .call::<_, (Result<(), Error>,)>("load", ("starter",))?
            .0
        {
            Err(Error::Refused(why)) => assert!(
                why.contains("start section"),
                "the refusal does not name the rule: {why}"
            ),
            other => panic!("a start section answered {other:?}"),
        }
        Ok(())
    })
    .expect("a start section ends no run");
}

#[test]
fn a_programs_start_section_runs_on_its_own_store_and_not_the_runs() {
    // A program's initialisers may stand in a start section: a good one
    // runs before `_start`, and a trapping one ends only the program,
    // refused by name, with the run going on.
    let good = "
(module $good
  (memory (export \"memory\") 1)
  (global $g (mut i32) (i32.const 0))
  (func $init (global.set $g (i32.const 5)))
  (start $init)
  (func (export \"_start\") (if (i32.eqz (global.get $g)) (then (unreachable)))))
";
    let (answer, _) = laws_logging(&[("good", good)], |exports| {
        Ok(exports
            .call::<_, (Result<Exit, Error>,)>(
                "run-module",
                (
                    "dist/wasm/good.wasm".to_string(),
                    Vec::<String>::new(),
                    Vec::<(String, String)>::new(),
                ),
            )?
            .0?)
    })
    .expect("the initialiser ran");
    assert_eq!(answer.code, 0, "the start section did not run");
    let bad =
        "(module $bad (memory (export \"memory\") 1) (start $boom) (func $boom unreachable) (func (export \"_start\")))";
    laws(&[("bad", bad)], limits(), |exports| {
        match exports
            .call::<_, (Result<Exit, Error>,)>(
                "run-module",
                (
                    "dist/wasm/bad.wasm".to_string(),
                    Vec::<String>::new(),
                    Vec::<(String, String)>::new(),
                ),
            )?
            .0
        {
            Err(Error::Refused(why)) => {
                assert!(why.contains("bad"), "the refusal names nothing: {why}")
            }
            other => panic!("a trapping start section answered {other:?}"),
        }
        // The run is whole: the trap stayed on the program's own store.
        assert_eq!(exports.call::<(), (i32,)>("after", ())?.0, 7);
        Ok(())
    })
    .expect("a trapping start section ends no run");
}

#[test]
fn a_module_of_no_entry_is_a_refusal_not_a_zero_exit() {
    // The manifest's module is no program: `_start` is the convention,
    // and its absence is named, never an exit of code 0.
    let none = "(module $none (memory (export \"memory\") 1))";
    laws(&[("none", none)], limits(), |exports| {
        match exports
            .call::<_, (Result<Exit, Error>,)>(
                "run-module",
                (
                    "dist/wasm/none.wasm".to_string(),
                    Vec::<String>::new(),
                    Vec::<(String, String)>::new(),
                ),
            )?
            .0
        {
            Err(Error::Missing(why)) => {
                assert!(why.contains("_start"), "the refusal names nothing: {why}")
            }
            other => panic!("a module of no entry answered {other:?}"),
        }
        Ok(())
    })
    .expect("a module of no entry ends no run");
}

#[test]
fn an_entry_of_an_unprintable_shape_is_refused_before_anything_is_read() {
    laws(&[("score", PURE)], limits(), |exports| {
        match exports
            .call::<_, (Result<Exit, Error>,)>(
                "run-module",
                (
                    "/abs/path.wasm".to_string(),
                    Vec::<String>::new(),
                    Vec::<(String, String)>::new(),
                ),
            )?
            .0
        {
            Err(Error::Refused(_)) => {}
            other => panic!("an absolute entry answered {other:?}"),
        }
        Ok(())
    })
    .expect("a malformed entry ends no run");
}

#[test]
fn a_module_that_traps_ends_the_run_and_not_just_the_call() {
    // `env.abort` and any other trap of the module are the run's own end,
    // as the engine's traps are: a refusal is an answer, a trap is not.
    let r = laws(&[("score", PURE)], limits(), |exports| {
        exports
            .call::<_, (Result<(), Error>,)>("load", ("score",))?
            .0?;
        // The trap ends the run before the row can answer; an answer,
        // were one made, is read and dropped here on purpose.
        let answer = exports
            .call::<_, (Result<Vec<f64>, Error>,)>("call", ("boom", Vec::<f64>::new()))?
            .0;
        drop(answer);
        Ok(())
    });
    match r {
        Err(tehas_operator::Ended::Trapped(_)) | Err(tehas_operator::Ended::Failed(_)) => {}
        other => panic!("a trapping call ended as {other:?}, not as the run's end"),
    }
}

#[test]
fn a_program_that_never_ends_is_cut_by_the_runs_own_limits() {
    let spin = "
(module $spin
  (memory (export \"memory\") 1)
  (func (export \"_start\") (loop $l (br $l))))
";
    let limits = Limits {
        time: std::time::Duration::from_millis(500),
        fuel: 1 << 20,
        ..limits()
    };
    let r = laws(&[("spin", spin)], limits, |exports| {
        // The fuel ends the run before the row can answer; an answer,
        // were one made, is read and dropped here on purpose.
        let answer = exports
            .call::<_, (Result<Exit, Error>,)>(
                "run-module",
                (
                    "dist/wasm/spin.wasm".to_string(),
                    Vec::<String>::new(),
                    Vec::<(String, String)>::new(),
                ),
            )?
            .0;
        drop(answer);
        Ok(())
    });
    match r {
        Err(tehas_operator::Ended::Trapped(_)) => {}
        other => panic!("a spinning program ended as {other:?}, not trapped"),
    }
}

/// Load one named module through the real `wasm.load` row.
fn load(exports: &mut Exports<'_, Host<Ports>>, name: &str) -> wasmtime::Result<Result<(), Error>> {
    Ok(exports.call::<_, (Result<(), Error>,)>("load", (name,))?.0)
}

/// Hold until `what` holds, with a fixed bound: the laws wait on
/// counters, never on a sleep they take as proof.
fn wait_until(what: impl Fn() -> bool) {
    let ends = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !what() {
        assert!(
            std::time::Instant::now() < ends,
            "the wait for the counter ran past ten seconds"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Bytes the one audit lets through and `Module::new` refuses: a core
/// module of the gc proposal, which wasmparser validates by default and
/// wasmtime's engine does not carry.
const REFUSED_BYTES: &str = "
(module $refused
  (type $s (struct (field i32)))
  (memory (export \"memory\") 1)
  (func (export \"f\") (result (ref $s)) (struct.new $s (i32.const 1))))
";

#[test]
fn a_repeated_load_of_one_name_compiles_once_and_the_budget_still_ends_at_the_same_load() {
    // Sixteen loads of one name: the run keeps the one compile, and the
    // seventeenth is still the named `budget` at the same load, because
    // a load that reuses a kept module still takes its module place.
    let operator = Operator::new(1).expect("an operator");
    laws_with(&operator, &[("score", PURE)], limits(), |exports| {
        for _ in 0..tehas_plugin_api::budget::MODULES {
            load(exports, "score")?.expect("a load within the cap");
        }
        match load(exports, "score")? {
            Err(Error::Budget(why)) => {
                assert!(why.contains("modules"), "the refusal names nothing: {why}")
            }
            other => panic!("the seventeenth load answered {other:?}"),
        }
        Ok(())
    })
    .expect("a spent module budget ends no run");
    assert_eq!(
        operator.module_compiles(),
        1,
        "a repeated load of one name compiled again"
    );
}

#[test]
fn three_runs_never_hold_more_than_two_module_compiles_and_all_three_finish() {
    // Three runs, three names, one slow machine (the stand-in delay):
    // the peak counter says no moment held more than two compiles, and
    // the third run waited for a place rather than being refused it.
    let operator = Operator::new(3).expect("an operator");
    operator.set_module_compile_delay(std::time::Duration::from_millis(300));
    std::thread::scope(|scope| {
        let mut runs = Vec::new();
        for name in ["one", "two", "three"] {
            let text = PURE.to_string();
            let operator = &operator;
            runs.push(scope.spawn(move || {
                laws_with(operator, &[(name, &text)], limits(), move |exports| {
                    load(exports, name)?.expect("the module loaded");
                    Ok(())
                })
            }));
        }
        for run in runs {
            run.join()
                .expect("a run thread")
                .expect("the run ended well");
        }
    });
    assert_eq!(operator.module_compiles(), 3, "a run compiled nothing");
    assert_eq!(
        operator.module_compiles_peak(),
        2,
        "the compiles in flight did not reach the cap, or passed it"
    );
    assert_eq!(operator.module_compiling(), 0, "a place was never freed");
}

#[test]
fn a_run_out_of_time_while_it_waits_starts_no_compile_and_leaves_the_place_usable() {
    // Two runs hold both places under the stand-in delay; a third, cut
    // to a shorter time than the wait needs, is answered the plugin
    // world's `timeout` before its own end, compiles nothing, and its
    // run goes on whole. Once the holders end, a later run compiles:
    // the waiting never cost a place.
    let operator = Operator::new(3).expect("an operator");
    operator.set_module_compile_delay(std::time::Duration::from_millis(600));
    std::thread::scope(|scope| {
        let mut holders = Vec::new();
        for name in ["held-a", "held-b"] {
            let text = PURE.to_string();
            let operator = &operator;
            holders.push(scope.spawn(move || {
                laws_with(operator, &[(name, &text)], limits(), move |exports| {
                    load(exports, name)?.expect("the module loaded");
                    Ok(())
                })
            }));
        }
        wait_until(|| operator.module_compiling() == 2);
        let late = Limits {
            time: std::time::Duration::from_millis(150),
            ..limits()
        };
        laws_with(&operator, &[("late", PURE)], late, |exports| {
            match load(exports, "late")? {
                Err(Error::Timeout(why)) => assert!(
                    why.contains("late") && why.contains("compile"),
                    "the refusal names nothing: {why}"
                ),
                other => panic!("a compile with no time left answered {other:?}"),
            }
            assert_eq!(exports.call::<(), (i32,)>("after", ())?.0, 7);
            Ok(())
        })
        .expect("a refused compile ends no run");
        assert_eq!(
            operator.module_compiles(),
            0,
            "the run out of time started a compile"
        );
        for holder in holders {
            holder
                .join()
                .expect("a holder thread")
                .expect("the holder ended well");
        }
        assert_eq!(operator.module_compiles(), 2, "a holder compiled nothing");
        laws_with(&operator, &[("after", PURE)], limits(), |exports| {
            load(exports, "after")?.expect("the module loaded");
            Ok(())
        })
        .expect("the place freed by the waiting run was usable");
        assert_eq!(
            operator.module_compiles(),
            3,
            "the later run compiled nothing"
        );
    });
    assert_eq!(operator.module_compiling(), 0, "a place was never freed");
}

#[test]
fn a_module_that_fails_to_compile_frees_its_place_and_answers_as_it_always_did() {
    // The one audit lets these bytes through and the engine refuses
    // them: the answer is the named refusal it always was, the module
    // place is free again, and the run loads its other module.
    let operator = Operator::new(1).expect("an operator");
    laws_with(
        &operator,
        &[("refused", REFUSED_BYTES), ("score", PURE)],
        limits(),
        |exports| {
            match load(exports, "refused")? {
                Err(Error::Refused(why)) => assert!(
                    why.contains("does not compile") && why.contains("refused"),
                    "the refusal names nothing: {why}"
                ),
                other => panic!("bytes the engine refuses answered {other:?}"),
            }
            assert_eq!(
                operator.module_compiling(),
                0,
                "a refused compile kept its place"
            );
            load(exports, "score")?.expect("the good module loaded");
            Ok(())
        },
    )
    .expect("a refused compile ends no run");
    assert_eq!(
        operator.module_compiles(),
        1,
        "the refused bytes counted as a compile"
    );
}

#[test]
fn a_refused_module_answers_from_the_run_and_starts_no_second_compile() {
    // The bytes the one audit lets through and the engine refuses:
    // the first load compiles them once, answers the refusal, and
    // gives its place back. Every load of that name after answers the
    // same words from the set the run keeps beside its compiled
    // modules, with no place and no compile: attempts are counted,
    // not only the compiles that ended well. The budgets answer as
    // they do for a refused load, and the run's programs of that name
    // share the refusal.
    let operator = Operator::new(1).expect("an operator");
    laws_with(
        &operator,
        &[("refused", REFUSED_BYTES), ("score", PURE)],
        limits(),
        |exports| {
            let mut words = String::new();
            for round in 0..8 {
                match load(exports, "refused")? {
                    Err(Error::Refused(why)) => {
                        assert!(
                            why.contains("does not compile") && why.contains("refused"),
                            "the refusal of round {round} names nothing: {why}"
                        );
                        if round > 0 {
                            assert_eq!(
                                why, words,
                                "a load of a refused name answered another word"
                            );
                        }
                        words = why;
                    }
                    other => panic!("bytes the engine refuses answered {other:?}"),
                }
                assert_eq!(
                    operator.module_compiling(),
                    0,
                    "a refused load kept a compile place"
                );
            }
            assert_eq!(
                operator.module_compile_attempts(),
                1,
                "refused bytes began a compile again"
            );
            assert_eq!(
                operator.module_compiles(),
                0,
                "the refused bytes compiled well"
            );
            // The refusal answers from the run's memory at once: the
            // load took no place, so the run's next load of good
            // bytes compiles with no wait.
            load(exports, "score")?.expect("the good module loaded");
            assert_eq!(
                operator.module_compile_attempts(),
                2,
                "the good module started no compile"
            );
            // The run's programs share the set: a `run.module` of the
            // refused name answers the same refusal with no compile.
            match run_module(exports, "refused.wasm")? {
                Err(Error::Refused(why)) => assert!(
                    why.contains("does not compile") && why.contains("refused"),
                    "the program refusal names nothing: {why}"
                ),
                other => panic!("a program of refused bytes answered {other:?}"),
            }
            assert_eq!(
                operator.module_compile_attempts(),
                2,
                "a program of a refused name began a compile"
            );
            Ok(())
        },
    )
    .expect("refused bytes end no run");
}

#[test]
fn no_module_is_kept_between_two_runs() {
    // Two runs of the same entries: the second loads anew, and the first
    // run's copy is nowhere in the second's memory.
    laws(&[("score", PURE)], limits(), |exports| {
        exports
            .call::<_, (Result<(), Error>,)>("load", ("score",))?
            .0?;
        exports
            .call::<_, (Result<(), Error>,)>("copy-in", (1024u32, vec![42u8]))?
            .0?;
        Ok(())
    })
    .expect("the first run");
    laws(&[("score", PURE)], limits(), |exports| {
        exports
            .call::<_, (Result<(), Error>,)>("load", ("score",))?
            .0?;
        let back = exports
            .call::<_, (Result<Vec<u8>, Error>,)>("copy-out", (1024u32, 1u32))?
            .0?;
        assert_eq!(back, vec![0], "a module's bytes passed between two runs");
        Ok(())
    })
    .expect("the second run");
}
