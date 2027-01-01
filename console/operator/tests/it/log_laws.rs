//! The `log` host function of the operator, run as a plugin runs: the WAT
//! probe of `tests/fs_laws/probe.wat` calls `log.log` through the
//! canonical ABI into `tehas_operator::add_log`. `log.log` answers
//! nothing, so its laws are the lines that arrive, the caps of part 1.4
//! (H4) at each level, and its deadline.

use std::thread;
use std::time::{Duration, Instant};

use tehas_operator::{
    add_fs, add_log, Ended, Exports, Imports, Limits, Lines, Operator, LINE_MAX, TOTAL_MAX,
};
use tehas_plugin_api::bindings::tehas::plugin::fs::{Entry, FileStat};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::grant::{Grant, Grants, RunPath};
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::{Fs, Log};
use wasmtime::component::Component;

/// The run's ports: a log the test reads back. The probe imports `fs`
/// too, so its functions answer `missing`: the laws that fail them stay
/// in `fs_laws.rs`.
#[derive(Clone)]
pub struct Ports<L> {
    pub lines: L,
}

impl<L: Log + Clone> Log for Ports<L> {
    fn log(&mut self, line: String) {
        self.lines.log(line);
    }
}

impl<L: Log + Clone> Fs for Ports<L> {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error> {
        let _ = path;
        Err(Error::Missing("the log laws call no fs function".into()))
    }

    fn list(&mut self, path: &RunPath, _recursive: bool) -> Result<Vec<Entry>, Error> {
        let _ = path;
        Err(Error::Missing("the log laws call no fs function".into()))
    }

    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error> {
        let _ = path;
        Err(Error::Missing("the log laws call no fs function".into()))
    }

    fn write(&mut self, path: &RunPath, _data: Vec<u8>) -> Result<(), Error> {
        let _ = path;
        Err(Error::Missing("the log laws call no fs function".into()))
    }

    fn remove(&mut self, path: &RunPath) -> Result<(), Error> {
        let _ = path;
        Err(Error::Missing("the log laws call no fs function".into()))
    }

    fn is_link(&mut self, _path: &RunPath) -> Result<bool, Error> {
        Ok(false)
    }
}

/// A log that holds its call for six seconds: past any deadline.
#[derive(Clone)]
struct SlowLog;

impl Log for SlowLog {
    fn log(&mut self, _line: String) {
        thread::sleep(Duration::from_secs(6));
    }
}

/// A log whose call panics: a port's bug, which the plugin must never see.
#[derive(Clone)]
struct BoomLog;

impl Log for BoomLog {
    fn log(&mut self, _line: String) {
        panic!("a port's own bug");
    }
}

fn limits() -> Limits {
    Limits::for_timeout(Duration::from_secs(30))
}

fn log_run<L: Log + Clone + Send + Sync + 'static, R>(
    log: L,
    limits: Limits,
    body: impl FnOnce(&mut Exports<'_, Host<Ports<L>>>) -> wasmtime::Result<R>,
) -> Result<R, Ended> {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), include_str!("../fs_laws/probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    add_fs::<Ports<L>>(&mut imports).expect("the fs functions link");
    add_log(&mut imports).expect("the log function links");
    operator.run(
        &component,
        &imports,
        limits,
        Host::new(Grants::new([Grant::Product]), Ports { lines: log }),
        body,
    )
}

fn call_log<L: Log + Clone + Send + Sync + 'static>(
    e: &mut Exports<'_, Host<Ports<L>>>,
    line: &str,
) {
    e.call::<_, ()>("log-log", (line,))
        .expect("the log call answers");
}

fn after<L: Log + Clone + Send + Sync + 'static>(e: &mut Exports<'_, Host<Ports<L>>>) -> i32 {
    e.call::<(), (i32,)>("after", ())
        .expect("the call answers")
        .0
}

#[test]
fn the_run_logs_lines_in_order() {
    let answer = log_run(Lines::new(), limits(), |e| {
        call_log(e, "hello");
        call_log(e, "");
        call_log(e, "a\tb\u{7}");
        Ok(after(e))
    })
    .expect("the run ends well");
    assert_eq!(answer, 7, "a log line never fails the run");
    let logged = log_run(Lines::new(), limits(), |e| {
        call_log(e, "first");
        call_log(e, "");
        call_log(e, "a\tb\u{7}");
        Ok(e.data().ports().lines.taken())
    })
    .expect("the run ends well");
    assert_eq!(logged, ["first", "", "a\tb\u{7}"]);
}

#[test]
fn a_line_is_cut_to_the_cap_of_one_output_field() {
    let at_the_cap = "y".repeat(LINE_MAX);
    let past = "x".repeat(LINE_MAX + 100);
    let logged = log_run(Lines::new(), limits(), |e| {
        call_log(e, &past);
        call_log(e, &at_the_cap);
        Ok(e.data().ports().lines.taken())
    })
    .expect("the run ends well");
    assert_eq!(logged.len(), 2, "a line past the cap is cut, not refused");
    assert_eq!(logged[0].len(), LINE_MAX);
    assert!(past.starts_with(&logged[0]), "the cut keeps the head");
    assert_eq!(logged[1], at_the_cap, "a line at the cap stays whole");
}

#[test]
fn a_run_logs_at_most_the_total_of_its_output_fields() {
    let big = "z".repeat(LINE_MAX);
    let logged = log_run(Lines::new(), limits(), |e| {
        for _ in 0..(TOTAL_MAX / LINE_MAX + 10) {
            call_log(e, &big);
        }
        Ok(e.data().ports().lines.taken())
    })
    .expect("the run ends well");
    let whole = TOTAL_MAX / (LINE_MAX + 1);
    assert_eq!(logged.len(), whole + 1, "the line that crosses is cut");
    assert!(logged[..whole].iter().all(|line| line.len() == LINE_MAX));
    let cost: usize = logged.iter().map(|line| line.len() + 1).sum();
    assert_eq!(cost, TOTAL_MAX, "each line and its separator, never past");
}

#[test]
fn a_log_call_past_its_deadline_does_not_hold_the_run() {
    let start = Instant::now();
    let answer = log_run(
        SlowLog,
        Limits {
            time: Duration::from_secs(3),
            ..limits()
        },
        |e| {
            call_log(e, "held");
            Ok(after(e))
        },
    )
    .expect("the run ends well");
    assert_eq!(answer, 7, "the run went on past the held call");
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "the deadline was not held: {:?}",
        start.elapsed()
    );
}

#[test]
fn a_port_that_panics_cannot_fail_the_run() {
    let answer = log_run(BoomLog, limits(), |e| {
        call_log(e, "boom");
        Ok(after(e))
    })
    .expect("the run ends well");
    assert_eq!(answer, 7, "the panic stayed in the abandoned call");
}
