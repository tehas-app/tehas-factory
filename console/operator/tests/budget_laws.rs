//! The H3 budgets of a run (part 1.4), each run as a plugin runs: the
//! probe component (`tests/fs_laws/probe.wat`) calls the world's imports
//! through the canonical ABI into `tehas_operator::add_fs` and
//! `tehas_operator::add_log`, and the run's `Run::call` holds the
//! counters. A host call past the cap answers `budget` before the port is
//! asked anything, and the run goes on (part 1.4: a spent budget fails
//! the call, not the operator). The bytes read share one pool with the
//! run's tokens and modules: `fs.read` reads at most what the pool has
//! left plus one byte, and a read past the cap answers `budget`.

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tehas_operator::{add_fs, add_log, Exports, Files, Imports, Limits, Operator};
use tehas_plugin_api::bindings::tehas::plugin::fs::{Entry, FileStat, Kind};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grant, Grants, RunPath};
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::{Fs, Log};
use wasmtime::component::Component;

/// The port: the operator's real `Files` over a run's own directories,
/// counting every call that reaches it, so a law can say a refused call
/// did no work.
#[derive(Clone)]
struct Ports {
    files: Files,
    reached: Arc<AtomicUsize>,
    logged: Arc<AtomicUsize>,
}

impl Ports {
    fn reached(&self) -> usize {
        self.reached.load(Ordering::Acquire)
    }

    fn logged(&self) -> usize {
        self.logged.load(Ordering::Acquire)
    }
}

impl Fs for Ports {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error> {
        self.reached.fetch_add(1, Ordering::AcqRel);
        self.files.read(path)
    }
    fn list(&mut self, path: &RunPath, recursive: bool) -> Result<Vec<Entry>, Error> {
        self.reached.fetch_add(1, Ordering::AcqRel);
        self.files.list(path, recursive)
    }
    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error> {
        self.reached.fetch_add(1, Ordering::AcqRel);
        self.files.stat(path)
    }
    fn write(&mut self, path: &RunPath, data: Vec<u8>) -> Result<(), Error> {
        self.reached.fetch_add(1, Ordering::AcqRel);
        self.files.write(path, data)
    }
    fn remove(&mut self, path: &RunPath) -> Result<(), Error> {
        self.reached.fetch_add(1, Ordering::AcqRel);
        self.files.remove(path)
    }
    fn is_link(&mut self, path: &RunPath) -> Result<bool, Error> {
        self.files.is_link(path)
    }
}

impl Log for Ports {
    fn log(&mut self, line: String) {
        self.logged.fetch_add(1, Ordering::AcqRel);
        let _ = line;
    }
}

/// The run's files: an `out` directory holding `files`, nothing else.
fn roots_with(files: &[(&str, &[u8])]) -> (tempfile::TempDir, tehas_operator::Roots) {
    let keep = tempfile::tempdir().expect("a place for the run");
    let out = keep.path().join("once/out");
    fs::create_dir_all(&out).expect("the run's out");
    for (name, bytes) in files {
        let at = out.join(name);
        if let Some(parent) = at.parent() {
            fs::create_dir_all(parent).expect("the parent");
        }
        fs::write(at, bytes).expect("a file");
    }
    (keep, tehas_operator::Roots::new(out))
}

/// One run of the probe over these files, grants, budgets and limits.
fn run<R>(
    roots: tehas_operator::Roots,
    budget: Budget,
    grants: Grants,
    limits: Limits,
    body: impl FnOnce(&mut Exports<'_, Host<Ports>>, &Ports) -> wasmtime::Result<R>,
) -> (Result<R, tehas_operator::Ended>, Ports) {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), include_str!("fs_laws/probe.wat"))
        .expect("the probe compiles");
    let ports = Ports {
        files: Files::new(roots, budget.clone()),
        reached: Arc::new(AtomicUsize::new(0)),
        logged: Arc::new(AtomicUsize::new(0)),
    };
    let mut imports = Imports::new(&operator);
    add_fs(&mut imports).expect("the fs functions link");
    add_log(&mut imports).expect("the log function links");
    let seen = ports.clone();
    let ended = operator.run(
        &component,
        &imports,
        limits,
        Host::with_budget(grants, ports, budget),
        |exports| body(exports, &seen),
    );
    (ended, seen)
}

fn limits() -> Limits {
    Limits::for_timeout(Duration::from_secs(30))
}

fn wide() -> Grants {
    Grants::new([Grant::Product, Grant::Keep])
}

/// The probe's exports, as a plugin calls the world.
fn read(e: &mut Exports<'_, Host<Ports>>, path: &str) -> Result<Vec<u8>, Error> {
    e.call::<_, (Result<Vec<u8>, Error>,)>("fs-read", (path,))
        .expect("the call answers")
        .0
}

fn stat(e: &mut Exports<'_, Host<Ports>>, path: &str) -> Result<FileStat, Error> {
    e.call::<_, (Result<FileStat, Error>,)>("fs-stat", (path,))
        .expect("the call answers")
        .0
}

fn list(e: &mut Exports<'_, Host<Ports>>, path: &str) -> Result<Vec<Entry>, Error> {
    e.call::<_, (Result<Vec<Entry>, Error>,)>("fs-list", (path, false))
        .expect("the call answers")
        .0
}

fn log_line(e: &mut Exports<'_, Host<Ports>>, line: &str) {
    e.call::<_, ()>("log-log", (line,))
        .expect("the log answers");
}

fn after(e: &mut Exports<'_, Host<Ports>>) -> i32 {
    e.call::<(), (i32,)>("after", ())
        .expect("the call answers")
        .0
}

/// The name of an error, as the world names it.
fn named(err: &Error) -> &'static str {
    match err {
        Error::NotGranted(_) => "not-granted",
        Error::Refused(_) => "refused",
        Error::Missing(_) => "missing",
        Error::Budget(_) => "budget",
        Error::TooLarge(_) => "too-large",
        Error::Timeout(_) => "timeout",
        Error::Unavailable(_) => "unavailable",
    }
}

fn assert_named(answer: &Result<impl std::fmt::Debug, Error>, want: &str) {
    match answer {
        Err(err) => assert_eq!(named(err), want, "{err:?}"),
        Ok(answer) => panic!("not an error: {answer:?}"),
    }
}

// The cap on host calls per run (part 1.4, H3): the call past it answers
// `budget` before it runs, and the run goes on.

#[test]
fn the_calls_to_the_cap_answer_and_the_one_past_it_answers_budget() {
    let (_keep, roots) = roots_with(&[("a", b"the bytes")]);
    let (ended, ports) = run(
        roots,
        Budget::new(&wide()),
        wide(),
        Limits {
            host_calls: 3,
            ..limits()
        },
        |e, _| {
            let first = stat(e, "/out/a");
            let second = stat(e, "/out/a");
            let third = stat(e, "/out/a");
            let fourth = stat(e, "/out/a");
            let goes_on = after(e);
            Ok((first, second, third, fourth, goes_on))
        },
    );
    let (first, second, third, fourth, goes_on) = ended.expect("the run ends well");
    for answer in [&first, &second, &third] {
        assert!(answer.is_ok(), "a call to the cap failed: {answer:?}");
    }
    assert_named(&fourth, "budget");
    assert_eq!(ports.reached(), 3, "the refused call reached the port");
    assert_eq!(goes_on, 7, "the run went on after the refusal");
}

#[test]
fn a_cap_of_nothing_refuses_the_first_call_and_holds_the_port() {
    let (_keep, roots) = roots_with(&[("a", b"the bytes")]);
    let (ended, ports) = run(
        roots,
        Budget::new(&wide()),
        wide(),
        Limits {
            host_calls: 0,
            ..limits()
        },
        |e, _| {
            let answer = stat(e, "/out/a");
            let goes_on = after(e);
            Ok((answer, goes_on))
        },
    );
    let (answer, goes_on) = ended.expect("the run ends well");
    assert_named(&answer, "budget");
    assert_eq!(ports.reached(), 0, "the refused call reached the port");
    assert_eq!(goes_on, 7, "a spent budget failed the call, not the run");
}

#[test]
fn a_call_the_rules_refuse_spends_no_call() {
    // Five reads the grants do not cover are refused by the rules before
    // the counter; the cap still holds two whole calls.
    let (_keep, roots) = roots_with(&[("a", b"the bytes")]);
    let (ended, ports) = run(
        roots,
        Budget::new(&Grants::default()),
        Grants::default(),
        Limits {
            host_calls: 2,
            ..limits()
        },
        |e, _| {
            let refused: Vec<_> = (0..5)
                .map(|_| read(e, "/product/README"))
                .map(|answer| named(answer.as_ref().expect_err("not granted")).to_string())
                .collect();
            let first = stat(e, "/out/a");
            let second = stat(e, "/out/a");
            let third = stat(e, "/out/a");
            Ok((refused, first, second, third))
        },
    );
    let (refused, first, second, third) = ended.expect("the run ends well");
    assert!(
        refused.iter().all(|name| name == "not-granted"),
        "{refused:?}"
    );
    assert!(first.is_ok() && second.is_ok(), "the cap cut short");
    assert_named(&third, "budget");
    assert_eq!(ports.reached(), 2, "the not-granted reads reached the port");
}

#[test]
fn every_function_of_the_world_counts_against_the_cap() {
    // A log line is a host call too (`Imports::quiet` holds it the way
    // `func` holds one): two calls, then the third of any kind answers
    // `budget`.
    let (_keep, roots) = roots_with(&[("a", b"the bytes")]);
    let (ended, ports) = run(
        roots,
        Budget::new(&wide()),
        wide(),
        Limits {
            host_calls: 2,
            ..limits()
        },
        |e, _| {
            log_line(e, "one");
            let first = stat(e, "/out/a");
            log_line(e, "two");
            let second = stat(e, "/out/a");
            Ok((first, second))
        },
    );
    let (first, second) = ended.expect("the run ends well");
    assert!(first.is_ok(), "{first:?}");
    assert_named(&second, "budget");
    assert_eq!(ports.reached(), 1, "a refused call reached the port");
    assert_eq!(ports.logged(), 1, "the refused log line reached the port");
}

// The read budget (part 1.4, H3): one pool of bytes for the whole run,
// edges at the cap, a read past it `budget`, metadata uncharged, and
// a refused call doing no work.

fn read_law(bytes: &[u8], cap: usize) -> Result<Vec<u8>, Error> {
    let (_keep, roots) = roots_with(&[("a", bytes)]);
    let (ended, _ports) = run(
        roots,
        Budget::with_read_cap(cap),
        wide(),
        limits(),
        |e, _| Ok(read(e, "/out/a")),
    );
    ended.expect("the run ends well")
}

#[test]
fn a_read_one_byte_under_the_cap_is_kept_whole() {
    assert_eq!(read_law(b"1234567", 8).expect("under the cap"), b"1234567");
}

#[test]
fn a_read_to_the_cap_is_kept_whole() {
    assert_eq!(read_law(b"12345678", 8).expect("at the cap"), b"12345678");
}

#[test]
fn a_read_past_the_cap_answers_budget_and_the_run_goes_on() {
    let (_keep, roots) = roots_with(&[("a", b"123456789")]);
    let (ended, ports) = run(roots, Budget::with_read_cap(8), wide(), limits(), |e, _| {
        let answer = read(e, "/out/a");
        let goes_on = after(e);
        Ok((answer, goes_on))
    });
    let (answer, goes_on) = ended.expect("the run ends well");
    assert_named(&answer, "budget");
    assert_eq!(
        goes_on, 7,
        "a read past the cap failed the call, not the run"
    );
    assert_eq!(ports.reached(), 1, "the read was asked twice");
}

#[test]
fn the_bytes_a_read_earned_are_spent_and_no_more_comes() {
    // Two reads of four take the eight: the third of anything with bytes
    // is past the pool, while the empty file (no bytes to earn) still
    // reads.
    let (_keep, roots) = roots_with(&[("a", b"1234"), ("b", b"5678"), ("c", b"x"), ("empty", b"")]);
    let pool = Budget::with_read_cap(8);
    let (ended, _ports) = run(roots, pool.clone(), wide(), limits(), |e, _| {
        let first = read(e, "/out/a");
        let second = read(e, "/out/b");
        let third = read(e, "/out/c");
        let empty = read(e, "/out/empty");
        Ok((first, second, third, empty))
    });
    let (first, second, third, empty) = ended.expect("the run ends well");
    assert_eq!(first.expect("the first read"), b"1234");
    assert_eq!(second.expect("the second read"), b"5678");
    assert_named(&third, "budget");
    assert_eq!(
        empty.expect("the empty file still reads on a spent pool"),
        b"",
        "a read that earns no bytes spends nothing"
    );
}

#[test]
fn metadata_answers_after_the_reads_are_spent() {
    // The pool holds bytes read, not names and dates: a spent pool still
    // stats and lists.
    let (_keep, roots) = roots_with(&[("a", b"12345678")]);
    let (ended, _ports) = run(roots, Budget::with_read_cap(8), wide(), limits(), |e, _| {
        let whole = read(e, "/out/a");
        let size = stat(e, "/out/a");
        let names = list(e, "/out");
        Ok((whole, size, names))
    });
    let (whole, size, names) = ended.expect("the run ends well");
    assert_eq!(whole.expect("the read"), b"12345678");
    assert_eq!(size.expect("the stat").kind, Kind::File);
    let names: Vec<String> = names
        .expect("the listing")
        .into_iter()
        .map(|e| e.path)
        .collect();
    assert!(names.contains(&"/out/a".to_string()), "{names:?}");
}

#[test]
fn the_read_pool_is_the_runs_own_and_shared_with_its_budget() {
    // One pool: the same `Budget` the run's `Host` spends tokens and
    // modules from caps the reads, so the `run.module` children read
    // from what is left. The `git.*` calls do not charge it yet.
    let (_keep, roots) = roots_with(&[("a", b"12345678")]);
    let grants = Grants::new([Grant::Model { tokens: 10 }]);
    let pool = Budget::with_read_cap_of(&grants, 8);
    let (ended, _ports) = run(roots, pool.clone(), grants, limits(), |e, _| {
        let whole = read(e, "/out/a");
        let again = read(e, "/out/a");
        Ok((whole, again))
    });
    let (whole, again) = ended.expect("the run ends well");
    assert_eq!(whole.expect("the read"), b"12345678");
    assert_named(&again, "budget");
    assert_eq!(pool.tokens_left(), 10, "the reads spent no tokens");
}
