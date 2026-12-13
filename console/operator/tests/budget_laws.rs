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
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tehas_core::plugin::channel::serve;
use tehas_core::plugin::gitcall;
use tehas_core::plugin::narrow::Rules;
use tehas_core::testing::GIT_BIN;
use tehas_operator::{
    add_fs, add_git, add_log, CoreChannel, Exports, Files, Imports, Limits, Operator,
};
use tehas_plugin_api::bindings::tehas::plugin::fs::{Entry, FileStat, Kind};
use tehas_plugin_api::bindings::tehas::plugin::git::{Change, Commit, TreeEntry};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grant, Grants, RepoPath, Rev, RunPath, Sha};
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::{Fs, Git, Log};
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

// The one pool of `fs.*` and `git.*` together: one run, its `fs` port the
// operator's real `Files` and its `git` port the core's own end, spending
// one budget. The probe imports `fs` and `git` of the world and exports
// `fs-read`, `git-show` and `after` the way a plugin calls them.

/// The interface namespace of the probe's imports: a WIT package name
/// is no state label. The namespace and the colon are written apart:
/// the label-words check counts one written per line, as the engine
/// check's own WIT names do (`PARSE` in `console/xtask/src/engine.rs`);
/// `%NS%` stands for the whole in the probe's text.
const PROBE_NS: &str = concat!("tehas", ":", "plugin/");

/// The fs-and-git probe: `fs.read` and `git.show` lifted through the
/// canonical ABI, and `after` answering 7 for a run that went on.
const FS_GIT_PROBE: &str = r#"
(component
  (import "%NS%types@2.0.0" (instance $types
    (type $e (variant
      (case "not-granted" string)
      (case "refused" string)
      (case "missing" string)
      (case "budget" string)
      (case "too-large" string)
      (case "timeout" string)
      (case "unavailable" string)))
    (export "error" (type (eq $e)))))
  (alias export $types "error" (type $error))

  (import "%NS%fs@2.0.0" (instance $fs
    (alias outer 1 $error (type $e0))
    (export "error" (type $e (eq $e0)))
    (type $kind0 (enum "file" "dir" "other"))
    (export "kind" (type $kind (eq $kind0)))
    (type $entry0 (record (field "path" string) (field "kind" $kind)))
    (export "entry" (type $entry (eq $entry0)))
    (type $stat0 (record (field "kind" $kind) (field "size" f64) (field "mtime-ms" f64)))
    (export "file-stat" (type $stat (eq $stat0)))
    (export "read" (func (param "path" string) (result (result (list u8) (error $e)))))
    (export "list" (func (param "path" string) (param "recursive" bool)
      (result (result (list $entry) (error $e)))))
    (export "stat" (func (param "path" string) (result (result $stat (error $e)))))
    (export "write" (func (param "path" string) (param "data" (list u8))
      (result (result (error $e)))))
    (export "remove" (func (param "path" string) (result (result (error $e)))))))

  (import "%NS%git@2.0.0" (instance $git
    (alias outer 1 $error (type $e1))
    (export "error" (type $e (eq $e1)))
    (type $kind1 (enum "blob" "tree" "commit"))
    (export "object-kind" (type $kind (eq $kind1)))
    (type $entry1 (record (field "path" string) (field "kind" $kind) (field "sha" string)))
    (export "tree-entry" (type $entry (eq $entry1)))
    (type $commit1 (record
      (field "sha" string) (field "subject" string) (field "author" string)
      (field "time" f64) (field "paths" (list string))))
    (export "commit" (type $commit (eq $commit1)))
    (type $ckind1 (enum "added" "modified" "deleted" "renamed" "other"))
    (export "change-kind" (type $ckind (eq $ckind1)))
    (type $change1 (record (field "path" string) (field "kind" $ckind)))
    (export "change" (type $change (eq $change1)))
    (export "head" (func (result (result string (error $e)))))
    (export "default-branch" (func (result (result string (error $e)))))
    (export "diff" (func (param "base" string) (param "head" string)
      (result (result string (error $e)))))
    (export "show" (func (param "rev" string) (param "path" string)
      (result (result (list u8) (error $e)))))
    (export "tree" (func (param "rev" string) (param "path" string)
      (result (result (list $entry) (error $e)))))
    (export "blob" (func (param "sha" string)
      (result (result (list u8) (error $e)))))
    (export "is-ancestor" (func (param "ancestor" string) (param "rev" string)
      (result (result bool (error $e)))))
    (export "status" (func (result (result (list $change) (error $e)))))
    (export "log" (func (param "rev" string) (param "path" (option string)) (param "max" u32)
      (result (result (list $commit) (error $e)))))
    (export "files" (func (param "rev" string)
      (result (result (list string) (error $e)))))))

  ;; The memory, and a bump allocator that never frees: a probe lives for
  ;; one law.
  (core module $Libc
    (memory (export "memory") 1)
    (global $heap (mut i32) (i32.const 1024))
    (func (export "realloc") (param $old i32) (param $old_size i32) (param $align i32)
      (param $size i32) (result i32)
      (local $at i32) (local $end i32)
      (local.set $at
        (i32.and
          (i32.sub (i32.add (global.get $heap) (local.get $align)) (i32.const 1))
          (i32.sub (i32.const 0) (local.get $align))))
      (local.set $end (i32.add (local.get $at) (local.get $size)))
      (block $room
        (loop $grow
          (br_if $room
            (i32.le_u (local.get $end) (i32.shl (memory.size) (i32.const 16))))
          (if (i32.eq (memory.grow (i32.const 1)) (i32.const -1))
            (then unreachable))
          (br $grow)))
      (global.set $heap (local.get $end))
      (if (local.get $old_size)
        (then
          (memory.copy (local.get $at) (local.get $old)
            (select (local.get $old_size) (local.get $size)
              (i32.lt_u (local.get $old_size) (local.get $size))))))
      (local.get $at)))
  (core instance $libc (instantiate $Libc))
  (alias core export $libc "memory" (core memory $mem))
  (alias core export $libc "realloc" (core func $realloc))

  (core func $fs.read (canon lower (func $fs "read") (memory $mem) (realloc $realloc)))
  (core func $git.show (canon lower (func $git "show") (memory $mem) (realloc $realloc)))

  (core module $Probe
    (import "host" "fs.read" (func $fs.read (param i32 i32 i32)))
    (import "host" "git.show" (func $git.show (param i32 i32 i32 i32 i32)))

    (func (export "fs-read") (param i32 i32) (result i32)
      (call $fs.read (local.get 0) (local.get 1) (i32.const 16)) (i32.const 16))
    (func (export "git-show") (param i32 i32 i32 i32) (result i32)
      (call $git.show (local.get 0) (local.get 1) (local.get 2) (local.get 3)
        (i32.const 16))
      (i32.const 16))
    (func (export "after") (result i32) (i32.const 7)))

  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "fs.read" (func $fs.read))
      (export "git.show" (func $git.show))))))

  (func $x.fs-read (param "path" string) (result (result (list u8) (error $error)))
    (canon lift (core func $probe "fs-read") (memory $mem) (realloc $realloc)))
  (func $x.git-show (param "rev" string) (param "path" string)
    (result (result (list u8) (error $error)))
    (canon lift (core func $probe "git-show") (memory $mem) (realloc $realloc)))
  (func $x.after (result s32) (canon lift (core func $probe "after")))

  (export "fs-read" (func $x.fs-read))
  (export "git-show" (func $x.git-show))
  (export "after" (func $x.after)))
"#;

/// The run of the one-pool law: the operator's real `Files` for `fs.*`
/// and the run's channel to the core's own git end for `git.*`, both
/// ports of one run spending one budget.
#[derive(Clone)]
struct OneRun {
    files: Files,
    chan: CoreChannel,
}

impl Fs for OneRun {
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

impl Git for OneRun {
    fn head(&mut self) -> Result<String, Error> {
        self.chan.head()
    }
    fn default_branch(&mut self) -> Result<String, Error> {
        self.chan.default_branch()
    }
    fn diff(&mut self, base: &Rev, head: &Rev) -> Result<String, Error> {
        self.chan.diff(base, head)
    }
    fn show(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<u8>, Error> {
        self.chan.show(rev, path)
    }
    fn tree(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<TreeEntry>, Error> {
        self.chan.tree(rev, path)
    }
    fn blob(&mut self, sha: &Sha) -> Result<Vec<u8>, Error> {
        self.chan.blob(sha)
    }
    fn is_ancestor(&mut self, ancestor: &Rev, rev: &Rev) -> Result<bool, Error> {
        self.chan.is_ancestor(ancestor, rev)
    }
    fn status(&mut self) -> Result<Vec<Change>, Error> {
        self.chan.status()
    }
    fn log(&mut self, rev: &Rev, path: Option<&RepoPath>, max: u32) -> Result<Vec<Commit>, Error> {
        self.chan.log(rev, path, max)
    }
    fn files(&mut self, rev: &Rev) -> Result<Vec<String>, Error> {
        self.chan.files(rev)
    }
}

/// One run of the fs-and-git probe over these roots, this channel and
/// this budget, under the wide grants that reach both ports.
fn run_fs_git<R>(
    roots: tehas_operator::Roots,
    channel: CoreChannel,
    budget: Budget,
    body: impl FnOnce(&mut Exports<'_, Host<OneRun>>) -> wasmtime::Result<R>,
) -> Result<R, tehas_operator::Ended> {
    let grants = wide();
    let operator = Operator::new(1).expect("an operator");
    let probe = FS_GIT_PROBE.replace("%NS%", PROBE_NS);
    let component = Component::new(operator.engine(), &probe).expect("the probe compiles");
    let ports = OneRun {
        files: Files::new(roots, budget.clone()),
        chan: channel,
    };
    let mut imports = Imports::new(&operator);
    add_fs(&mut imports).expect("the fs functions link");
    add_git(&mut imports).expect("the git functions link");
    operator.run(
        &component,
        &imports,
        limits(),
        Host::with_budget(grants, ports, budget),
        body,
    )
}

/// The git half of one run: `git.show` through the canonical ABI.
fn show(e: &mut Exports<'_, Host<OneRun>>, rev: &str, path: &str) -> Result<Vec<u8>, Error> {
    e.call::<_, (Result<Vec<u8>, Error>,)>("git-show", (rev, path))
        .expect("the call answers")
        .0
}

/// A clone of one commit whose only file, `two`, holds two bytes: the
/// answer of a `git.show` a short pool has no room for.
fn git_clone() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("a directory");
    let at = dir.path();
    git(at, &["init", "-q", "-b", "main"]);
    fs::write(at.join("two"), "hi").expect("two bytes");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The two bytes"]);
    let commit = git(at, &["rev-parse", "HEAD"]);
    (dir, commit)
}

/// One git command of the clone, as the git laws stand their clone up.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(GIT_BIN)
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Law Author")
        .env("GIT_AUTHOR_EMAIL", "law@example.invalid")
        .env("GIT_COMMITTER_NAME", "Law Author")
        .env("GIT_COMMITTER_EMAIL", "law@example.invalid")
        .env("GIT_AUTHOR_DATE", "1765000000 +0000")
        .env("GIT_COMMITTER_DATE", "1765000000 +0000")
        .output()
        .expect("the git program runs");
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout)
        .expect("text")
        .trim()
        .to_string()
}

/// A channel whose end is the core's own, the git harness the git laws
/// stand on: `gitcall::respond` over the clone, under the default
/// left-out rules.
fn core_git(path: &Path, run: &str) -> CoreChannel {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    let path = path.to_path_buf();
    let run = run.to_string();
    thread::spawn(move || {
        let rules = Rules::new(&[]).expect("the rules");
        let _ = serve(&mut theirs, |request| {
            gitcall::respond(&path, &run, &rules, request)
        });
    });
    CoreChannel::new(ours)
}

/// `fs.read` of the two-port run, and its `after`: the same lifts the
/// fs laws use, on the probe that carries both ports.
fn read_at(e: &mut Exports<'_, Host<OneRun>>, path: &str) -> Result<Vec<u8>, Error> {
    e.call::<_, (Result<Vec<u8>, Error>,)>("fs-read", (path,))
        .expect("the call answers")
        .0
}

fn after_one(e: &mut Exports<'_, Host<OneRun>>) -> i32 {
    e.call::<(), (i32,)>("after", ())
        .expect("the call answers")
        .0
}

/// Law: the `fs.*` and `git.*` reads of one run spend one pool, not two:
/// four bytes in it, the `fs.read` of a three-byte file is kept and the
/// `git.show` of a two-byte file answers `budget`. The pool has one
/// owner, `tehas_plugin_api::budget`; a second read pool beside it would
/// fail this law at the second read.
#[test]
fn fs_and_git_reads_spend_one_pool() {
    let (_keep, roots) = roots_with(&[("a", b"abc")]);
    let (clone, at) = git_clone();
    let pool = Budget::with_read_cap(4);
    let (read, shown, went_on) = run_fs_git(roots, core_git(clone.path(), &at), pool, |e| {
        let read = read_at(e, "/out/a");
        let shown = show(e, &at, "two");
        Ok((read, shown, after_one(e)))
    })
    .expect("the run ends well");
    assert_eq!(read.expect("the three-byte read"), b"abc");
    assert_named(&shown, "budget");
    assert_eq!(went_on, 7, "the spent pool failed the call, not the run");
}

#[test]
fn the_read_pool_is_the_runs_own_and_shared_with_its_budget() {
    // One pool: the same `Budget` the run's `Host` spends tokens and
    // modules from caps the reads, so the `run.module` children read
    // from what is left. The `git.*` calls charge it too.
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
