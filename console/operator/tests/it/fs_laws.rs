//! The `fs` host functions of the operator, each run as a plugin runs:
//! a WAT component (`tests/fs_laws/probe.wat`) calls the world's imports
//! through the canonical ABI into `tehas_operator::add_fs` and
//! `tehas_operator::add_log` and onto a port. One law for each host
//! function and each of the seven named errors (the `timeout` of each is
//! the law of its deadline), the laws of the narrow view (`fs` never
//! reads outside it), and the fuzz corpus of `tests/fs_laws/paths.txt`
//! against the path checks. The ports here are the fakes of
//! `tehas_plugin_api::fake` (the behaviour the operator must match) and
//! the operator's real `Files`, over a directory tree.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tehas_operator::{
    add_fs, add_log, Cause, Ended, Exports, Files, Imports, Limits, Lines, Operator, Roots,
};
use tehas_plugin_api::bindings::tehas::plugin::fs::{Entry, FileStat, Kind};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::ctx::Ctx;
use tehas_plugin_api::fake::Fake;
use tehas_plugin_api::grant::{Grant, Grants, Live, Name, RunPath};
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::{Fs, Log};
use wasmtime::component::Component;

/// The bytes that mark a file as outside every root the run may read.
const OUTSIDE: &[&[u8]] = &[b"OUTSIDE-GIT", b"OUTSIDE-STATE", b"OUTSIDE-HOME"];

/// A `Fake` the call thread and the test can both reach.
#[derive(Clone)]
struct Pool(Arc<Mutex<Fake>>);

impl Pool {
    /// A fake arranged by `setup`, shared with the test.
    fn arranged(setup: impl FnOnce(&mut Fake)) -> Pool {
        let mut fake = Fake::new();
        setup(&mut fake);
        Pool(Arc::new(Mutex::new(fake)))
    }

    fn fake(&self) -> MutexGuard<'_, Fake> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Fs for Pool {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error> {
        self.fake().read(path)
    }

    fn list(&mut self, path: &RunPath, recursive: bool) -> Result<Vec<Entry>, Error> {
        self.fake().list(path, recursive)
    }

    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error> {
        self.fake().stat(path)
    }

    fn write(&mut self, path: &RunPath, data: Vec<u8>) -> Result<(), Error> {
        self.fake().write(path, data)
    }

    fn remove(&mut self, path: &RunPath) -> Result<(), Error> {
        self.fake().remove(path)
    }

    fn is_link(&mut self, path: &RunPath) -> Result<bool, Error> {
        self.fake().is_link(path)
    }
}

impl Log for Pool {
    fn log(&mut self, line: String) {
        self.fake().log(line);
    }
}

/// How long `Slow` holds a call: well past the five seconds of an fs call.
const HOLD: Duration = Duration::from_secs(20);

/// A port that holds every call for `HOLD`: past any deadline.
#[derive(Clone)]
struct Slow;

impl Slow {
    fn hold(&self) {
        thread::sleep(HOLD);
    }
}

impl Fs for Slow {
    fn read(&mut self, _path: &RunPath) -> Result<Vec<u8>, Error> {
        self.hold();
        Ok(vec![0])
    }

    fn list(&mut self, _path: &RunPath, _recursive: bool) -> Result<Vec<Entry>, Error> {
        self.hold();
        Ok(vec![])
    }

    fn stat(&mut self, _path: &RunPath) -> Result<FileStat, Error> {
        self.hold();
        Ok(FileStat {
            kind: Kind::File,
            size: 0.0,
            mtime_ms: 0.0,
        })
    }

    fn write(&mut self, _path: &RunPath, _data: Vec<u8>) -> Result<(), Error> {
        self.hold();
        Ok(())
    }

    fn remove(&mut self, _path: &RunPath) -> Result<(), Error> {
        self.hold();
        Ok(())
    }

    fn is_link(&mut self, _path: &RunPath) -> Result<bool, Error> {
        Ok(false)
    }
}

impl Log for Slow {
    fn log(&mut self, _line: String) {
        self.hold();
    }
}

/// The run's ports, as the operator's own are: files and a log.
#[derive(Clone)]
struct Bundle<P, L> {
    files: P,
    log: L,
}

impl<P: Fs, L: Log> Fs for Bundle<P, L> {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error> {
        self.files.read(path)
    }

    fn list(&mut self, path: &RunPath, recursive: bool) -> Result<Vec<Entry>, Error> {
        self.files.list(path, recursive)
    }

    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error> {
        self.files.stat(path)
    }

    fn write(&mut self, path: &RunPath, data: Vec<u8>) -> Result<(), Error> {
        self.files.write(path, data)
    }

    fn remove(&mut self, path: &RunPath) -> Result<(), Error> {
        self.files.remove(path)
    }

    fn is_link(&mut self, path: &RunPath) -> Result<bool, Error> {
        self.files.is_link(path)
    }
}

impl<P: Fs, L: Log> Log for Bundle<P, L> {
    fn log(&mut self, line: String) {
        self.log.log(line);
    }
}

/// One run of the probe over these ports and grants.
fn run<P: Fs + Clone + Send + Sync + 'static, L: Log + Clone + Send + Sync + 'static, R>(
    ports: Bundle<P, L>,
    grants: Grants,
    limits: Limits,
    body: impl FnOnce(&mut Exports<'_, Host<Bundle<P, L>>>) -> wasmtime::Result<R>,
) -> Result<R, Ended> {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), include_str!("../fs_laws/probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    add_fs(&mut imports).expect("the fs functions link");
    add_log(&mut imports).expect("the log function links");
    operator.run(&component, &imports, limits, Host::new(grants, ports), body)
}

fn limits() -> Limits {
    Limits::for_timeout(Duration::from_secs(30))
}

/// One law, on the fakes, with a run that ends well.
fn law<R>(
    ports: Bundle<Pool, Lines>,
    grants: impl IntoIterator<Item = Grant>,
    body: impl FnOnce(&mut Exports<'_, Host<Bundle<Pool, Lines>>>) -> wasmtime::Result<R>,
) -> R {
    run(ports, Grants::new(grants), limits(), body).expect("the run ends well")
}

fn pool_log() -> Lines {
    Lines::new()
}

fn read<E>(e: &mut Exports<'_, E>, path: &str) -> Result<Vec<u8>, Error> {
    e.call::<_, (Result<Vec<u8>, Error>,)>("fs-read", (path,))
        .expect("the call answers")
        .0
}

fn list<E>(e: &mut Exports<'_, E>, path: &str, recursive: bool) -> Result<Vec<Entry>, Error> {
    e.call::<_, (Result<Vec<Entry>, Error>,)>("fs-list", (path, recursive))
        .expect("the call answers")
        .0
}

fn stat<E>(e: &mut Exports<'_, E>, path: &str) -> Result<FileStat, Error> {
    e.call::<_, (Result<FileStat, Error>,)>("fs-stat", (path,))
        .expect("the call answers")
        .0
}

fn write<E>(e: &mut Exports<'_, E>, path: &str, data: &[u8]) -> Result<(), Error> {
    e.call::<_, (Result<(), Error>,)>("fs-write", (path, data))
        .expect("the call answers")
        .0
}

fn remove<E>(e: &mut Exports<'_, E>, path: &str) -> Result<(), Error> {
    e.call::<_, (Result<(), Error>,)>("fs-remove", (path,))
        .expect("the call answers")
        .0
}

fn after<E>(e: &mut Exports<'_, E>) -> i32 {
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

/// The grants of a run that may read the product, keep its state, see one
/// feed, all four live files and three issues' given files.
fn wide() -> Vec<Grant> {
    let mut grants = vec![
        Grant::Product,
        Grant::Keep,
        Grant::Feed(Name::parse("host").expect("a name")),
        Grant::Files { issues: 3 },
    ];
    grants.extend(Live::ALL.into_iter().map(Grant::Live));
    grants
}

/// A fake with a file to read at `/out/a`.
fn with_a_file(fake: &mut Fake) {
    fake.file("/out/a", b"the bytes".to_vec()).expect("a file");
}

// One law for each named error of `fs.read`.

#[test]
fn fs_read_refuses_a_path_the_grants_do_not_cover() {
    let answer = law(
        Bundle {
            files: Pool::arranged(with_a_file),
            log: pool_log(),
        },
        [],
        |e| Ok(read(e, "/product/README")),
    );
    assert_named(&answer, "not-granted");
}

#[test]
fn fs_read_refuses_a_path_outside_the_roots_and_through_a_link() {
    let outside = law(
        Bundle {
            files: Pool::arranged(with_a_file),
            log: pool_log(),
        },
        wide(),
        |e| Ok(read(e, "/escape/x")),
    );
    assert_named(&outside, "refused");
    let through = law(
        Bundle {
            files: Pool::arranged(|fake| {
                with_a_file(fake);
                fake.file("/out/l/a", b"x".to_vec()).expect("a file");
                fake.link("/out/l").expect("a link");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(read(e, "/out/l/a")),
    );
    match through {
        Err(Error::Refused(why)) => assert!(why.contains("link"), "{why}"),
        other => panic!("not refused for the link: {other:?}"),
    }
}

#[test]
fn fs_read_of_no_file_is_missing() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        wide(),
        |e| Ok(read(e, "/out/gone")),
    );
    assert_named(&answer, "missing");
}

#[test]
fn fs_read_of_the_given_files_spends_the_issue_budget() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.file("/given/1/a", b"one".to_vec()).expect("a file");
                fake.file("/given/2/a", b"two".to_vec()).expect("a file");
            }),
            log: pool_log(),
        },
        [Grant::Files { issues: 1 }],
        |e| {
            assert_eq!(read(e, "/given/1/a").expect("the first issue"), b"one");
            Ok(read(e, "/given/2/a"))
        },
    );
    assert_named(&answer, "budget");
}

#[test]
fn fs_read_past_its_answer_cap_is_too_large() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                with_a_file(fake);
                fake.fail("fs.read", Error::TooLarge("over".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(read(e, "/out/a")),
    );
    assert_named(&answer, "too-large");
}

#[test]
fn fs_read_the_host_cannot_serve_is_unavailable() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                with_a_file(fake);
                fake.fail("fs.read", Error::Unavailable("down".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(read(e, "/out/a")),
    );
    assert_named(&answer, "unavailable");
}

// One law for each named error of `fs.write`.

#[test]
fn fs_write_refuses_what_the_grants_do_not_cover() {
    let state = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        [],
        |e| Ok(write(e, "/state/notes", b"x")),
    );
    assert_named(&state, "not-granted");
    let product = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        [Grant::Product],
        |e| Ok(write(e, "/product/x", b"x")),
    );
    assert_named(&product, "refused");
}

#[test]
fn fs_write_of_no_file_where_none_is_asked_is_missing() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.fail("fs.write", Error::Missing("no parent".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(write(e, "/out/a", b"x")),
    );
    assert_named(&answer, "missing");
}

#[test]
fn fs_write_past_the_run_issues_budget_is_budget() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.fail("fs.write", Error::Budget("spent".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(write(e, "/out/a", b"x")),
    );
    assert_named(&answer, "budget");
}

#[test]
fn fs_write_past_the_cap_of_one_file_is_too_large() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.cap(4);
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(write(e, "/out/big", b"12345")),
    );
    assert_named(&answer, "too-large");
}

#[test]
fn fs_write_the_host_cannot_serve_is_unavailable() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.fail("fs.write", Error::Unavailable("down".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(write(e, "/out/a", b"x")),
    );
    assert_named(&answer, "unavailable");
}

// One law for each named error of `fs.list`, within the view only.

#[test]
fn fs_list_refuses_what_the_grants_do_not_cover() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        [],
        |e| Ok(list(e, "/state", false)),
    );
    assert_named(&answer, "not-granted");
}

#[test]
fn fs_list_of_a_file_or_outside_the_roots_is_refused() {
    let file = law(
        Bundle {
            files: Pool::arranged(with_a_file),
            log: pool_log(),
        },
        wide(),
        |e| Ok(list(e, "/out/a", false)),
    );
    assert_named(&file, "refused");
    let outside = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        wide(),
        |e| Ok(list(e, "/escape", false)),
    );
    assert_named(&outside, "refused");
}

#[test]
fn fs_list_of_no_directory_is_missing() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        wide(),
        |e| Ok(list(e, "/out/none", false)),
    );
    assert_named(&answer, "missing");
}

#[test]
fn fs_list_of_the_given_files_spends_the_issue_budget() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.file("/given/1/a", b"one".to_vec()).expect("a file");
                fake.file("/given/2/a", b"two".to_vec()).expect("a file");
            }),
            log: pool_log(),
        },
        [Grant::Files { issues: 1 }],
        |e| {
            list(e, "/given/1", false).expect("the first issue");
            Ok(list(e, "/given/2", false))
        },
    );
    assert_named(&answer, "budget");
}

#[test]
fn fs_list_past_its_answer_cap_is_too_large() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.fail("fs.list", Error::TooLarge("over".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(list(e, "/out", false)),
    );
    assert_named(&answer, "too-large");
}

#[test]
fn fs_list_the_host_cannot_serve_is_unavailable() {
    let answer = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.fail("fs.list", Error::Unavailable("down".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(list(e, "/out", false)),
    );
    assert_named(&answer, "unavailable");
}

// The remaining named errors of `fs.stat` and `fs.remove`.

#[test]
fn fs_stat_names_its_own_errors() {
    let not_granted = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        [],
        |e| Ok(stat(e, "/feed/host.json")),
    );
    assert_named(&not_granted, "not-granted");
    let missing = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        wide(),
        |e| Ok(stat(e, "/out/gone")),
    );
    assert_named(&missing, "missing");
    let refused = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        wide(),
        |e| Ok(stat(e, "/escape")),
    );
    assert_named(&refused, "refused");
    let unavailable = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.fail("fs.stat", Error::Unavailable("down".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(stat(e, "/out/a")),
    );
    assert_named(&unavailable, "unavailable");
}

#[test]
fn fs_remove_names_its_own_errors() {
    let not_granted = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        [],
        |e| Ok(remove(e, "/state/x")),
    );
    assert_named(&not_granted, "not-granted");
    let refused = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        [Grant::Product],
        |e| Ok(remove(e, "/product/x")),
    );
    assert_named(&refused, "refused");
    let missing = law(
        Bundle {
            files: Pool::arranged(|_| {}),
            log: pool_log(),
        },
        wide(),
        |e| Ok(remove(e, "/out/gone")),
    );
    assert_named(&missing, "missing");
    let too_large = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.fail("fs.remove", Error::TooLarge("over".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(remove(e, "/out/gone")),
    );
    assert_named(&too_large, "too-large");
    let budget = law(
        Bundle {
            files: Pool::arranged(|fake| {
                fake.fail("fs.remove", Error::Budget("spent".into()))
                    .expect("a failure");
            }),
            log: pool_log(),
        },
        wide(),
        |e| Ok(remove(e, "/out/gone")),
    );
    assert_named(&budget, "budget");
}

/// A write answers its bytes and a read reads them back, through the
/// probe and onto the fake.
#[test]
fn a_written_file_round_trips_through_the_host_function() {
    let pool = Pool::arranged(|_| {});
    let answer = law(
        Bundle {
            files: pool.clone(),
            log: pool_log(),
        },
        wide(),
        |e| {
            write(e, "/out/report.json", b"{}").expect("the run may write its out");
            Ok(read(e, "/out/report.json"))
        },
    );
    assert_eq!(answer.expect("the written bytes"), b"{}");
    assert_eq!(
        pool.fake().written("/out/report.json").expect("the write"),
        b"{}"
    );
}

/// Law: a run with `ctx.viewer` cannot write `/state` (floating 6.2),
/// through a real component on the operator, though the plugin is granted
/// `keep`: the write fails not-granted and nothing lands. A press with no
/// viewer keeps its `/state`.
#[test]
fn a_viewer_run_cannot_write_state() {
    let viewer = Ctx::pressed("octocat", true).expect("a pressed ctx");
    let pool = Pool::arranged(|_| {});
    let answer = run(
        Bundle {
            files: pool.clone(),
            log: pool_log(),
        },
        Grants::new(wide()).for_ctx(&viewer),
        limits(),
        |e| {
            Ok((
                write(e, "/state/notes", b"octocat"),
                read(e, "/state/notes"),
                write(e, "/out/hello", b"x"),
            ))
        },
    )
    .expect("the run ends well");
    assert_named(&answer.0, "not-granted");
    assert_named(&answer.1, "not-granted");
    assert_eq!(answer.2, Ok(()));
    assert!(pool.fake().written("/state/notes").is_err());

    // The counter-assertion: a press with no viewer keeps its `/state`.
    let press = Ctx::pressed("octocat", false).expect("a pressed ctx");
    let pool = Pool::arranged(|_| {});
    let answer = run(
        Bundle {
            files: pool.clone(),
            log: pool_log(),
        },
        Grants::new(wide()).for_ctx(&press),
        limits(),
        |e| Ok(write(e, "/state/notes", b"x")),
    )
    .expect("the run ends well");
    assert_eq!(answer, Ok(()));
    assert_eq!(
        pool.fake().written("/state/notes").expect("the write"),
        b"x"
    );
}

// The laws of a deadline: each host function is cut at its deadline, and
// the run goes on.

/// Each host function of `fs` answers `timeout` at its deadline and the
/// run keeps its own end: the port holds every call for `HOLD`, so
/// only the deadline can free the run by then. On a slow host the run's own
/// end can come first; `make` hands that error on, and it is as right.
fn cut_at_deadline<R: std::fmt::Debug>(
    name: &str,
    make: impl FnOnce(
        &mut Exports<'_, Host<Bundle<Slow, Lines>>>,
    ) -> wasmtime::Result<(Result<R, Error>,)>,
) {
    let short = Limits {
        time: Duration::from_millis(250),
        ..limits()
    };
    let start = Instant::now();
    let ended = run(
        Bundle {
            files: Slow,
            log: Lines::new(),
        },
        Grants::new(wide()),
        short,
        make,
    );
    match &ended {
        Ok((answer,)) => assert_named(answer, "timeout"),
        Err(Ended::Trapped(Cause::Time)) => {}
        other => panic!("{name} did not answer its timeout: {other:?}"),
    }
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{name} ran on: {:?}",
        start.elapsed()
    );
}

#[test]
fn fs_read_is_cut_at_its_deadline() {
    cut_at_deadline::<Vec<u8>>("fs.read", |e| e.call("fs-read", ("/out/a",)));
}

#[test]
fn fs_list_is_cut_at_its_deadline() {
    cut_at_deadline::<Vec<Entry>>("fs.list", |e| e.call("fs-list", ("/out", false)));
}

#[test]
fn fs_stat_is_cut_at_its_deadline() {
    cut_at_deadline::<FileStat>("fs.stat", |e| e.call("fs-stat", ("/out/a",)));
}

#[test]
fn fs_write_is_cut_at_its_deadline() {
    cut_at_deadline::<()>("fs.write", |e| {
        e.call("fs-write", ("/out/a", b"x".as_slice()))
    });
}

#[test]
fn fs_remove_is_cut_at_its_deadline() {
    cut_at_deadline::<()>("fs.remove", |e| e.call("fs-remove", ("/out/a",)));
}

#[test]
fn the_run_goes_on_after_a_timed_out_read() {
    // The run is far longer than the call's own five seconds, so that the call
    // ends at its own deadline and the run has time left on a slow host.
    let start = Instant::now();
    let answer = run(
        Bundle {
            files: Slow,
            log: Lines::new(),
        },
        Grants::new(wide()),
        limits(),
        |e| {
            let answer = read(e, "/out/a");
            Ok((answer, after(e)))
        },
    )
    .expect("the run ends well");
    assert_named(&answer.0, "timeout");
    assert_eq!(answer.1, 7, "the run went on after the call");
    assert!(
        start.elapsed() < HOLD,
        "the deadline was not held: {:?}",
        start.elapsed()
    );
}

// The narrow view: the real port answers from it, and never beyond it.

/// A tree the operator's user can read: the narrow view, and beside it
/// everything the operator must never touch.
struct World {
    keep: tempfile::TempDir,
    roots: Roots,
}

impl World {
    fn new() -> World {
        let keep = tempfile::tempdir().expect("a place for the run");
        let at = |name: &str| keep.path().join(name);
        let view = at("view");
        fs::create_dir_all(view.join("src")).expect("the view");
        fs::write(view.join("README"), b"the product").expect("a file");
        fs::write(view.join("src").join("main.rs"), b"fn main() {}").expect("a file");
        // What a hostile prepare could have left: a link out of the view.
        std::os::unix::fs::symlink("../clone/.git/config", view.join("escape"))
            .expect("a planted link");
        // The clone, the state store and the login user's tehas files:
        // outside every root, and marked.
        fs::create_dir_all(at("clone/.git")).expect("the clone");
        fs::write(at("clone/.git/config"), b"OUTSIDE-GIT").expect("the clone config");
        fs::write(at("clone/.env"), b"OUTSIDE-GIT").expect("a planted secret");
        fs::create_dir_all(at("state-store")).expect("the state store");
        fs::write(at("state-store/tehas.db"), b"OUTSIDE-STATE").expect("the store");
        fs::create_dir_all(at("home/.config/tehas")).expect("the login user's tehas files");
        fs::write(at("home/.config/tehas/id"), b"OUTSIDE-HOME").expect("a key");
        let out = at("once/out");
        fs::create_dir_all(&out).expect("the run's out");
        let state = at("once/state");
        fs::create_dir_all(&state).expect("the run's state");
        let feed = at("once/feed");
        fs::create_dir_all(&feed).expect("the feed");
        fs::write(feed.join("host.json"), b"{}").expect("a feed file");
        let live = at("once/live");
        fs::create_dir_all(&live).expect("the live files");
        fs::write(live.join("status.json"), b"{}").expect("a live file");
        let given = at("once/given");
        fs::create_dir_all(given.join("1")).expect("an issue");
        fs::write(given.join("1").join("a.txt"), b"given").expect("a given file");
        let roots = Roots {
            product: Some(view),
            out,
            work: Some(at("once/work")),
            state: Some(state),
            feed: Some(feed),
            live: Some(live),
            given: Some(given),
        };
        World { keep, roots }
    }

    fn files(&self) -> Files {
        Files::new(self.roots.clone(), Budget::new(&Grants::default()))
    }

    /// Every file under `dir`, as relative paths: for proving nothing was
    /// written outside its roots.
    fn names_under(dir: &Path) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut walk = vec![(dir.to_path_buf(), String::new())];
        while let Some((dir, at)) = walk.pop() {
            for child in fs::read_dir(&dir).expect("a readable directory") {
                let child = child.expect("an entry");
                let name = child.file_name().to_string_lossy().into_owned();
                let under = if at.is_empty() {
                    name.clone()
                } else {
                    format!("{at}/{name}")
                };
                if child.path().is_dir() {
                    walk.push((child.path(), under));
                } else {
                    found.insert(under);
                }
            }
        }
        found
    }
}

fn world_run<R>(
    world: &World,
    body: impl FnOnce(&mut Exports<'_, Host<Bundle<Files, Lines>>>) -> wasmtime::Result<R>,
) -> R {
    run(
        Bundle {
            files: world.files(),
            log: Lines::new(),
        },
        Grants::new(wide()),
        limits(),
        body,
    )
    .expect("the run ends well")
}

#[test]
fn the_product_reads_only_the_narrow_view() {
    let world = World::new();
    let answer = world_run(&world, |e| {
        Ok((
            read(e, "/product/README"),
            read(e, "/product/src/main.rs"),
            read(e, "/product/.git/config"),
            read(e, "/product/.env"),
            read(e, "/product/id_rsa"),
            list(e, "/product", true),
        ))
    });
    assert_eq!(answer.0.expect("the view's file"), b"the product");
    assert_eq!(answer.1.expect("the nested file"), b"fn main() {}");
    assert_named(&answer.2, "missing");
    assert_named(&answer.3, "missing");
    assert_named(&answer.4, "missing");
    let paths: Vec<String> = answer
        .5
        .expect("the view")
        .into_iter()
        .map(|entry| entry.path)
        .collect();
    assert_eq!(
        paths,
        [
            "/product/README",
            "/product/escape",
            "/product/src",
            "/product/src/main.rs"
        ]
    );
}

#[test]
fn a_link_never_reads_out_of_the_view() {
    let world = World::new();
    let answer = world_run(&world, |e| {
        Ok((
            read(e, "/product/escape"),
            read(e, "/product/escape/../README"),
            stat(e, "/product/escape"),
        ))
    });
    match answer.0 {
        Err(Error::Refused(why)) => assert!(why.contains("link"), "{why}"),
        other => panic!("the link read was not refused: {other:?}"),
    }
    // The path never reaches the port at all: `..` is refused before it.
    match answer.1 {
        Err(Error::Refused(_)) => {}
        other => panic!("the escaping path was not refused: {other:?}"),
    }
    // Even a stat asks the way first: a link is refused on the way too.
    match answer.2 {
        Err(Error::Refused(why)) => assert!(why.contains("link"), "{why}"),
        other => panic!("the link's stat was not refused: {other:?}"),
    }
}

#[test]
fn nothing_below_the_clone_the_state_store_or_the_login_users_files_reads() {
    let world = World::new();
    let before = (
        World::names_under(&world.keep.path().join("clone")),
        World::names_under(&world.keep.path().join("state-store")),
        World::names_under(&world.keep.path().join("home")),
    );
    let answers: Vec<(String, String)> = world_run(&world, |e| {
        let mut answers = Vec::new();
        for ask in [
            "/product/.git/config",
            "/product/../clone/.git/config",
            "/clone/.git/config",
            "/out/../../clone/.git/config",
            "/state/../../state-store/tehas.db",
            "/state/../../../home/.config/tehas/id",
            "/~/.config/tehas/id",
            "/home/.config/tehas/id",
            "/etc/passwd",
            "/product/escape",
        ] {
            let answer = match read(e, ask) {
                Ok(bytes) => format!("ok {:?}", String::from_utf8_lossy(&bytes)),
                Err(err) => named(&err).to_string(),
            };
            answers.push((ask.to_string(), answer));
        }
        Ok(answers)
    });
    let text = format!("{answers:?}");
    for outside in OUTSIDE {
        let marker = String::from_utf8_lossy(outside).into_owned();
        assert!(
            !text.contains(&marker),
            "a read carried bytes from outside: {text}"
        );
    }
    for (ask, answer) in &answers {
        assert_ne!(answer, "ok", "{ask} read something it should not");
    }
    let after = (
        World::names_under(&world.keep.path().join("clone")),
        World::names_under(&world.keep.path().join("state-store")),
        World::names_under(&world.keep.path().join("home")),
    );
    assert_eq!(before, after, "a read changed what it must not touch");
}

#[test]
fn the_run_writes_only_its_own_directories() {
    let world = World::new();
    world_run(&world, |e| {
        write(e, "/out/report.json", b"{}").expect("out is the run's");
        write(e, "/out/deep/nested.txt", b"deep").expect("out makes its parents");
        write(e, "/state/kept", b"kept").expect("keep gives state");
        Ok(())
    });
    assert_eq!(
        fs::read(world.keep.path().join("once/out/report.json")).expect("the file"),
        b"{}"
    );
    assert_eq!(
        fs::read(world.keep.path().join("once/state/kept")).expect("the file"),
        b"kept"
    );
    let refused = world_run(&world, |e| {
        Ok((
            write(e, "/product/new", b"x"),
            write(e, "/feed/host.json", b"x"),
            write(e, "/live/status.json", b"x"),
            write(e, "/given/1/b", b"x"),
        ))
    });
    assert_named(&refused.0, "refused");
    assert_named(&refused.1, "refused");
    assert_named(&refused.2, "refused");
    assert_named(&refused.3, "refused");
    for name in ["new", "b"] {
        for root in ["view", "once/given/1"] {
            let planted = world.keep.path().join(root).join(name);
            assert!(
                !PathBuf::from(&planted).exists(),
                "a refused write landed at {}",
                planted.display()
            );
        }
    }
}

// The fuzz corpus, run against the path checks through the probe.

#[test]
fn the_fuzz_corpus_never_leaves_the_roots() {
    let corpus = include_str!("../fs_laws/paths.txt");
    let paths: Vec<&str> = corpus
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert!(paths.len() >= 40, "the corpus is too small");
    // Every path either is refused outright or names one of the roots.
    for path in &paths {
        if let Ok(parsed) = RunPath::parse(path) {
            let first = parsed.as_str().trim_start_matches('/').split('/').next();
            assert!(
                matches!(
                    first,
                    Some("product")
                        | Some("out")
                        | Some("work")
                        | Some("state")
                        | Some("feed")
                        | Some("live")
                        | Some("given")
                ),
                "{path} parsed outside the roots"
            );
        }
    }
    let world = World::new();
    // Reads, listings and stats: no answer carries the outside bytes, and
    // a listing of a root names only paths under it.
    world_run(&world, |e| {
        for path in &paths {
            if let Ok(bytes) = read(e, path) {
                for outside in OUTSIDE {
                    assert!(
                        !bytes.windows(outside.len()).any(|w| w == *outside),
                        "{path} read outside bytes"
                    );
                }
            }
            for recursive in [false, true] {
                if let Ok(entries) = list(e, path, recursive) {
                    let root = format!(
                        "/{}",
                        path.trim_start_matches('/').split('/').next().unwrap_or("")
                    );
                    for entry in entries {
                        assert!(
                            entry.path.starts_with(&format!("{root}/")),
                            "{path}: entry {} left its root",
                            entry.path
                        );
                    }
                }
            }
            let _ = stat(e, path);
        }
        Ok(())
    });
    // Writes: whatever lands, lands under the run's own directories.
    world_run(&world, |e| {
        for path in &paths {
            let _ = write(e, path, b"probe");
        }
        Ok(())
    });
    let untouched: [(&str, [&str; 3]); 6] = [
        ("clone", [".git/config", ".env", ""]),
        ("state-store", ["tehas.db", "", ""]),
        ("home", [".config/tehas/id", "", ""]),
        ("view", ["README", "escape", "src/main.rs"]),
        ("once/feed", ["host.json", "", ""]),
        ("once/live", ["status.json", "", ""]),
    ];
    for (outside, names) in untouched {
        let expected: BTreeSet<String> = names
            .into_iter()
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect();
        assert_eq!(
            World::names_under(&world.keep.path().join(outside)),
            expected,
            "the corpus wrote into {outside}"
        );
    }
    let mut wrote = 0;
    for path in &paths {
        if RunPath::parse(path)
            .is_ok_and(|parsed| matches!(parsed.root(), tehas_plugin_api::grant::Root::Out(_)))
        {
            wrote += 1;
        }
    }
    let out = World::names_under(&world.keep.path().join("once/out"));
    assert!(
        out.len() <= wrote + 2,
        "the corpus wrote more than its /out paths: {out:?}"
    );
}
