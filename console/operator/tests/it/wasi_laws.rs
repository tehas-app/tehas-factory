//! The hand-linked WASI of a component ask (`tehas_operator::wasi`),
//! run as the door runs one: the fixture `wasi_laws/wasidemo.wasm` is
//! a real `std` driver built with `wit-bindgen` (its source and recipe
//! are beside it), so its imports are the shapes of guests people
//! ship, not shapes written to agree with the host. The laws: the
//! driver runs and its streams reach the run's log the way the null
//! WASI's writes do, under the same caps; the stdin of a run reads as
//! ended; the timers of the clocks are refused by name; the exit ends
//! the run as a named ending; and what the door does not give a run
//! (files, sockets) fails to link and is named.

use std::time::Duration;

use tehas_operator::module::{flush, Sink};
use tehas_operator::wasi::add_wasi;
use tehas_operator::{add_log, Ended, Imports, Lines, Operator};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::ctx::Ctx;
use tehas_plugin_api::grant::{Grant, Grants};
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::Log;
use wasmtime::component::Component;

/// The fixture's bytes: built from the crate beside it, committed as
/// the branch commits its other probe binaries.
const WASI_PROBE: &[u8] = include_bytes!("../wasi_laws/wasidemo.wasm");

/// The run's ports: a log the test reads back. The guest imports no fs,
/// git or model function, so only the log port is reached.
#[derive(Clone)]
struct Ports<L> {
    lines: L,
}

impl<L: Log + Clone> Log for Ports<L> {
    fn log(&mut self, line: String) {
        self.lines.log(line);
    }
}

fn limits() -> tehas_operator::Limits {
    tehas_operator::Limits::for_timeout(Duration::from_secs(30))
}

/// One run of the fixture with `ctx` as its world's ctx: the answer of
/// its driver, and every line that reached the run's log, the driver's
/// `log` calls and its standard streams alike.
fn wasi_run(ctx: &str) -> (Result<Result<String, Error>, Ended>, Vec<String>) {
    let ctx = Ctx::read(ctx).expect("the ctx reads");
    let operator = Operator::new(1).expect("an operator");
    let component =
        Component::new(operator.engine(), WASI_PROBE).expect("the fixture is a component");
    let mut imports = Imports::new(&operator);
    add_log(&mut imports).expect("the log function links");
    let sink = Sink::new();
    add_wasi(&mut imports, sink.clone()).expect("the WASI functions link");
    let log = Lines::new();
    let seen = log.clone();
    let answer = operator.run(
        &component,
        &imports,
        limits(),
        Host::new(Grants::new([Grant::Product]), Ports { lines: log }),
        |exports| {
            // The streams drain the way the service drains them: after
            // the driver's call, whole lines to the log port.
            let answer = exports.drive(&ctx);
            flush(&sink, exports.data_mut());
            answer
        },
    );
    (answer, seen.taken())
}

/// The sink probe: a hand-written component that writes its standard
/// output through the door's own `wasi:io/streams`, its text beside it.
const SINK_PROBE: &[u8] = include_bytes!("../wasi_laws/sink_probe.wat");

/// One run of the sink probe with `ctx`, and the sink its writes went
/// into: the law reads what the run did to the host's memory from the
/// sink itself.
fn sink_run(ctx: &str) -> (Result<Result<String, Error>, Ended>, Sink) {
    let ctx = Ctx::read(ctx).expect("the ctx reads");
    let operator = Operator::new(1).expect("an operator");
    let text = std::str::from_utf8(SINK_PROBE).expect("the probe is text");
    let wat = wat::parse_str(text).expect("the probe is a component");
    if std::env::var_os("DUMP_SINK_PROBE").is_some() {
        std::fs::write("/tmp/sink_probe.bin", &wat).expect("dump");
    }
    let component = Component::new(operator.engine(), wat).expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    add_log(&mut imports).expect("the log function links");
    let sink = Sink::new();
    add_wasi(&mut imports, sink.clone()).expect("the WASI functions link");
    let answer = operator.run(
        &component,
        &imports,
        limits(),
        Host::new(
            Grants::new([Grant::Product]),
            Ports {
                lines: Lines::new(),
            },
        ),
        |exports| {
            let answer = exports.drive(&ctx);
            flush(&sink, exports.data_mut());
            answer
        },
    );
    (answer, sink)
}

/// The answer of a run that ended with one: the driver's own result.
fn answered(runs: Result<Result<String, Error>, Ended>) -> String {
    match runs {
        Ok(Ok(answer)) => answer,
        Ok(Err(error)) => panic!("the driver refused: {error:?}"),
        Err(ended) => panic!("the run did not answer: {ended:?}"),
    }
}

/// The ending of a run that must not answer: its words.
fn ended(runs: Result<Result<String, Error>, Ended>) -> String {
    match runs {
        Ok(answer) => panic!("the run answered instead: {answer:?}"),
        // The whole chain, the words of the ending being the cause of
        // wasmtime's execution error, not its top line.
        Err(ended) => format!("{ended:?}"),
    }
}

#[test]
fn the_wasi_probe_links_and_its_streams_reach_the_log() {
    let (answer, lines) = wasi_run(r#"{"trigger":"hello"}"#);
    assert!(answered(answer).contains("hello"), "the driver answers");
    assert!(
        lines.iter().any(|l| l == "one line to the log"),
        "stdout reaches the log: {lines:?}"
    );
    assert!(
        lines.iter().any(|l| l == "a line on stderr"),
        "stderr reaches the log too: {lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("demo hello")),
        "the driver's own log lines arrive as well: {lines:?}"
    );
}

#[test]
fn the_stdin_of_a_run_reads_as_ended() {
    let (answer, lines) = wasi_run(r#"{"trigger":"read"}"#);
    assert!(answered(answer).contains("read"), "the driver answers");
    assert!(
        lines.iter().any(|l| l == r#"stdin read 0 bytes of """#),
        "every read of the input stream is at its end: {lines:?}"
    );
}

#[test]
fn one_long_line_is_cut_to_the_cap_of_one_field() {
    let (answer, lines) = wasi_run(r#"{"trigger":"long"}"#);
    assert!(answered(answer).contains("long"), "the driver answers");
    let long = lines
        .iter()
        .find(|l| l.starts_with('s'))
        .expect("the long line is kept");
    assert_eq!(
        long.len(),
        tehas_operator::LINE_MAX,
        "the line is cut to the cap of one output field"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("demo long")),
        "the log goes on after the cut line: {lines:?}"
    );
}

#[test]
fn a_flood_of_output_stops_at_the_run_total() {
    let (answer, lines) = wasi_run(r#"{"trigger":"flood"}"#);
    assert!(answered(answer).contains("flood"), "the run still answers");
    let total: usize = lines.iter().map(|l| l.len() + 1).sum();
    assert!(!lines.is_empty(), "the flood starts into the log");
    // The driver's own log line reaches the port during the call and
    // the streamed flood at its end; either way the kept bytes stop at
    // the total, exactly, with the crossing line cut to what was left.
    assert_eq!(
        total,
        tehas_operator::TOTAL_MAX,
        "the flood stops at the total of the run's output"
    );
    let kept = lines.iter().filter(|l| l.starts_with("flood ")).count();
    assert!(
        kept > 10_000 && kept < 200_000,
        "the flood is cut short: {kept} kept"
    );
}

/// A write longer than what `check-write` answered is refused as the
/// stream error names it, never taken: the bytes of such a write never
/// stand in the host's memory at all, and the run reads the refusal and
/// goes on.
#[test]
fn a_write_longer_than_check_write_answered_is_refused() {
    let (runs, sink) = sink_run(r#"{"trigger":"big"}"#);
    let answer = answered(runs);
    assert_eq!(answer, "err", "the big write was not refused: {answer}");
    assert_eq!(sink.held(), 0, "a refused write stood in the host");
}

/// The words of the door's error reach the guest under the name the
/// interface gives them: `wasi:io/error` 0.2's `to-debug-string`. A
/// guest that asks the refused write's error what it is hears the
/// sentence the door says of it — a method linked under another name,
/// or answering another shape, ends the run in a link failure or a
/// trap, not in these words.
#[test]
fn the_words_of_a_refused_writes_error_reach_the_guest() {
    let (runs, sink) = sink_run(r#"{"trigger":"d"}"#);
    assert_eq!(
        answered(runs),
        "the write was longer than check-write answered",
        "the error does not tell the guest its own words"
    );
    assert_eq!(sink.held(), 0, "the refused write still stood in the host");
}

/// A loop of writes of all that `check-write` answers holds the host
/// under the sink's bound: the twelve mebibytes the loop offers leave
/// what will not fit, the run goes on to answer, and what the sink
/// holds is the bytes it took — each of them scanned once, the buffer
/// with no line end never looked at twice.
#[test]
fn a_loop_of_writes_holds_the_host_under_the_sink_bound() {
    let (runs, sink) = sink_run(r#"{"trigger":"many"}"#);
    let answer = answered(runs);
    assert_eq!(answer, "ok", "the loop did not go on to answer: {answer}");
    assert!(
        sink.held() <= tehas_operator::module::SINK_MAX,
        "the sink holds past its bound: {}",
        sink.held()
    );
    assert_eq!(
        sink.held(),
        tehas_operator::module::SINK_MAX,
        "the loop did not reach the bound it must stop at"
    );
    assert_eq!(
        sink.scanned(),
        sink.held(),
        "a byte of the stream was looked at twice"
    );
}

/// A poll of one pollable answers, and the run ends clean: the handle
/// the list lent is given back by the answer itself. A host that kept
/// the borrow would end the run in a trap when the store closed, with
/// the handles still in its hands.
#[test]
fn a_poll_of_one_pollable_answers_and_the_run_ends_clean() {
    let (runs, _sink) = sink_run(r#"{"trigger":"poll"}"#);
    let answer = answered(runs);
    assert_eq!(
        answer, "ok",
        "the poll of one ready handle did not answer: {answer}"
    );
}

#[test]
fn the_exit_ends_the_run_by_its_code() {
    let words = ended(wasi_run(r#"{"trigger":"exit"}"#).0);
    assert!(
        words.contains("the run ended by exit before answering, with code 2"),
        "the exit is the run's named ending, with the code: {words}"
    );
}

/// An exit taken in the middle of the driver's call is an end before
/// the answer, said in those words, and the status tells the code: ok
/// ends with 0 and err with 1, though the status itself carries no
/// payload. A host that mapped both cases to one code, or that let the
/// exit return, breaks one law or the other.
#[test]
fn an_exit_before_answering_is_named_and_carries_its_status_code() {
    let (runs, _sink) = sink_run(r#"{"trigger":"x"}"#);
    let words = ended(runs);
    assert!(
        words.contains("before answering") && words.contains("code 0"),
        "the ok status did not end the run as its own code, before answering: {words}"
    );
    let (runs, _sink) = sink_run(r#"{"trigger":"r"}"#);
    let words = ended(runs);
    assert!(
        words.contains("before answering") && words.contains("code 1"),
        "the err status did not end the run as code 1, before answering: {words}"
    );
}

#[test]
fn the_clock_timers_are_refused_by_name() {
    let words = ended(wasi_run(r#"{"trigger":"sleep"}"#).0);
    assert!(
        words.contains("a run has no timers"),
        "the subscribe of a clock is refused, named: {words}"
    );
}

/// The words of a run that must not instantiate: the import the door
/// cannot answer, named by the link itself.
fn refused(wat: &str) -> String {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), wat).expect("the wat is a component");
    let mut imports = Imports::new(&operator);
    let sink = Sink::new();
    add_wasi(&mut imports, sink.clone()).expect("the WASI functions link");
    let ended = operator
        .run(
            &component,
            &imports,
            limits(),
            Host::new(
                Grants::new([Grant::Product]),
                Ports {
                    lines: Lines::new(),
                },
            ),
            |_| Ok(()),
        )
        .expect_err("the door gives no such import");
    format!("{ended}")
}

#[test]
fn a_file_import_is_refused_by_name() {
    // The import asks a named function of the files' interface: an
    // empty instance would link of itself, a asked-for answer must
    // come from the door, and the door has none.
    let words = refused(
        r#"(component (import "wasi:filesystem/types@0.2.12" (instance (export "hello" (func (result u32))))))"#,
    );
    assert!(
        words.contains("wasi:filesystem/types"),
        "the link names the file import it cannot answer: {words}"
    );
}

/// A host function is never reached by a call its type does not fit.
/// The door's WASI functions are linked typed, so the link compares the
/// shape the component declares with the WIT shape the answer carries
/// before the run begins: a `get-environment` with no answer fails to
/// link, named, where an untyped answer would take the call and panic
/// on the result its type has no room for.
#[test]
fn a_wrongly_shaped_wasi_import_is_refused_at_the_link() {
    let words = refused(
        r#"(component (import "wasi:cli/environment@0.2.12" (instance (export "get-environment" (func)))))"#,
    );
    assert!(
        words.contains("environment"),
        "the link names the import whose shape it refused: {words}"
    );
}

#[test]
fn a_socket_import_is_refused_by_name() {
    let words = refused(
        r#"(component (import "wasi:sockets/instance@0.2.12" (instance (export "hello" (func (result u32))))))"#,
    );
    assert!(
        words.contains("wasi:sockets/instance"),
        "the link names the socket import it cannot answer: {words}"
    );
}

#[test]
fn a_semver_compatible_wasi_import_links_and_another_line_does_not() {
    // The door answers every WASI interface at 0.2.12; a guest that
    // names a semver-compatible version of one links to those answers,
    // and a guest of another line fails to link and says so.
    let operator = Operator::new(1).expect("an operator");
    let mut imports = Imports::new(&operator);
    let sink = Sink::new();
    add_wasi(&mut imports, sink.clone()).expect("the WASI functions link");
    // The instance asks for the random function by name, so a link is
    // a real one: the item resolves to the door's own answer.
    let run_of = |name: &str| {
        let wat = format!(
            r#"(component (import "{name}" (instance (export "get-random-u64" (func (result u64))))))"#
        );
        let component = Component::new(operator.engine(), &wat).expect("the wat is a component");
        operator.run(
            &component,
            &imports,
            limits(),
            Host::new(
                Grants::new([Grant::Product]),
                Ports {
                    lines: Lines::new(),
                },
            ),
            |_| Ok(()),
        )
    };
    let compatible = run_of("wasi:random/random@0.2.0");
    assert!(
        compatible.is_ok(),
        "0.2.0 links to the 0.2.12 answers: {compatible:?}"
    );
    let other_line = run_of("wasi:random/random@0.3.0");
    let words = format!("{:?}", other_line.expect_err("another line does not link"));
    assert!(
        words.contains("wasi:random/random@0.3.0"),
        "the refusal names the import of the other line: {words}"
    );
}
