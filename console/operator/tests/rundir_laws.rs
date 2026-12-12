//! The run directories of the operator: each run gets its own fresh
//! directories under the operator's own var directory, standing at 0700,
//! and they are gone when the invocation returns, on every path it ends
//! by. The cleaning walks the tree by handle and never follows a link
//! out of the run directory.

use std::fs;
use std::os::unix::fs as unix_fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tehas_operator::rundirs::RunDirs;
use tehas_operator::{Cause, Ended, Files, Imports, Limits, Operator};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grant, Grants, Name, RunPath};
use tehas_plugin_api::port::Fs;
use wasmtime::component::Component;

/// The bytes that mark what stands outside a run directory.
const OUTSIDE: &[u8] = b"OUTSIDE_SENTINEL";

/// A component with the three ends an invocation takes: an answer, a
/// fault of its own, and a loop the time limit cuts.
const PROBE: &str = r#"(component
    (core module $M
        (func (export "done"))
        (func (export "boom") unreachable)
        (func (export "spin") (loop $l (br $l))))
    (core instance $i (instantiate $M))
    (func (export "done") (canon lift (core func $i "done")))
    (func (export "boom") (canon lift (core func $i "boom")))
    (func (export "spin") (canon lift (core func $i "spin"))))"#;

/// The operator's own var directory, standing in a temp folder.
fn var() -> (tempfile::TempDir, PathBuf) {
    let keep = tempfile::tempdir().expect("a place for the operator's var");
    let op = keep.path().join("var");
    fs::create_dir_all(&op).expect("the operator's var directory");
    (keep, op)
}

fn ask(text: &str) -> RunPath {
    RunPath::parse(text).expect("a run path")
}

fn port(dirs: &RunDirs) -> Files {
    Files::new(dirs.roots(), Budget::new(&Grants::default()))
}

/// One invocation of the probe on directories made by the invocation
/// itself: its end, the place it made, and whether it made anything.
fn invocation(
    op: &Path,
    run: u64,
    export: &str,
    time: Duration,
) -> (Result<(), Ended>, Option<PathBuf>, bool) {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), PROBE).expect("the probe compiles");
    let imports = Imports::new(&operator);
    let made = Arc::new(AtomicBool::new(false));
    let base: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let ended = operator.run_made(
        &component,
        &imports,
        Limits {
            time,
            fuel: u64::MAX,
            ..Limits::for_timeout(Duration::from_secs(30))
        },
        || {
            made.store(true, Ordering::SeqCst);
            let dirs = RunDirs::fresh(op, "p1", run, true).map_err(|e| Ended::Failed(e.into()))?;
            *base.lock().expect("the place") = Some(dirs.path().to_path_buf());
            Ok(dirs)
        },
        |exports| exports.call::<(), ()>(export, ()),
    );
    let found = base.lock().expect("the place").take();
    let made = made.load(Ordering::SeqCst);
    (ended, found, made)
}

#[test]
fn each_run_gets_new_out_and_work_and_finds_nothing_of_an_earlier_run() {
    let (keep, op) = var();
    let feeds = keep.path().join("feeds");
    fs::create_dir_all(&feeds).expect("core's feed directory");
    fs::write(feeds.join("host.json"), b"host").expect("a feed at the first start");
    let grants = Grants::new([Grant::Feed(Name::parse("host").expect("a name"))]);
    {
        let mut one = RunDirs::fresh(&op, "p1", 1, true).expect("the first run's directories");
        one.place_feeds(&feeds, &grants).expect("the feeds placed");
        let mut files = port(&one);
        files
            .write(&ask("/out/report.json"), b"{}".to_vec())
            .expect("the run writes its out");
        files
            .write(&ask("/work/scratch.txt"), b"scratch".to_vec())
            .expect("the run writes its work");
        fs::write(
            one.roots()
                .feed
                .expect("the feed copy")
                .join("advisories.json"),
            b"left by the first run",
        )
        .expect("a stray file in the feed copy");
    }
    // The next run of the same plugin, under the same name, finds a
    // whole set of directories: none of the earlier run's files, and a
    // feed copy of its own.
    let mut two = RunDirs::fresh(&op, "p1", 1, true)
        .expect("the next run gets fresh directories under the same name");
    fs::write(feeds.join("late.json"), b"late").expect("a feed after the first start");
    two.place_feeds(&feeds, &grants).expect("the feeds placed");
    let mut files = port(&two);
    for root in ["/out", "/work"] {
        let entries = files
            .list(&ask(root), true)
            .expect("a fresh directory lists");
        assert!(entries.is_empty(), "{root} kept something: {entries:?}");
    }
    assert!(
        matches!(files.read(&ask("/out/report.json")), Err(Error::Missing(_))),
        "the out of the earlier run was still there"
    );
    assert!(
        matches!(
            files.read(&ask("/work/scratch.txt")),
            Err(Error::Missing(_))
        ),
        "the work of the earlier run was still there"
    );
    let feed: Vec<String> = files
        .list(&ask("/feed"), false)
        .expect("the fresh feed copy lists")
        .into_iter()
        .map(|e| e.path)
        .collect();
    assert_eq!(
        feed,
        ["/feed/host.json"],
        "the feed copy is not the one's own"
    );
}

#[test]
fn the_run_dirs_are_gone_when_the_invocation_returns() {
    let (_keep, op) = var();
    for (run, export, time, want) in [
        (1u64, "done", Duration::from_secs(30), "answered"),
        (2, "boom", Duration::from_secs(30), "failed"),
        (3, "spin", Duration::from_millis(300), "timed out"),
    ] {
        let (ended, base, made) = invocation(&op, run, export, time);
        assert!(made, "the invocation made no directories");
        let base = base.expect("the invocation knows where it stands");
        match want {
            "answered" => assert!(ended.is_ok(), "the run ended {ended:?}"),
            "failed" => assert!(
                matches!(ended, Err(Ended::Failed(_))),
                "the run ended {ended:?}"
            ),
            _ => assert!(
                matches!(ended, Err(Ended::Trapped(Cause::Time))),
                "the run ended {ended:?}"
            ),
        }
        assert!(!base.exists(), "the invocation left {:?} behind", base);
    }
    // A run refused `Full` leaves no directory at all: the invocation
    // makes its directories only once the run has taken its slot.
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), PROBE).expect("the probe compiles");
    let idle = Imports::new(&operator);
    let busy: Imports<RunDirs> = Imports::new(&operator);
    // The holder keeps its slot until the law lets it go, so the refused
    // run is refused while the slot is certainly taken.
    let (hold, release) = std::sync::mpsc::channel::<()>();
    let (operator, component) = (&operator, &component);
    thread::scope(|scope| {
        scope.spawn(move || {
            let _ = operator.run(
                component,
                &idle,
                Limits::for_timeout(Duration::from_secs(30)),
                (),
                |_| {
                    let _ = release.recv_timeout(Duration::from_secs(5));
                    Ok(())
                },
            );
        });
        while operator.running() == 0 {
            thread::sleep(Duration::from_millis(2));
        }
        let made = Arc::new(AtomicBool::new(false));
        let ended = operator.run_made(
            component,
            &busy,
            Limits::for_timeout(Duration::from_secs(30)),
            || {
                made.store(true, Ordering::SeqCst);
                RunDirs::fresh(&op, "p1", 4, true).map_err(|e| Ended::Failed(e.into()))
            },
            |exports| exports.call::<(), ()>("done", ()),
        );
        assert!(
            matches!(ended, Err(Ended::Full)),
            "the second run: {ended:?}"
        );
        assert!(
            !made.load(Ordering::SeqCst),
            "a refused run made directories"
        );
        assert!(
            !op.join("runs").join("p1_4").exists(),
            "a refused run left its directories behind"
        );
        let left: Vec<String> = fs::read_dir(op.join("runs"))
            .map(|read| {
                read.map(|e| {
                    e.expect("an entry")
                        .file_name()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
            })
            .unwrap_or_default();
        assert!(
            left.is_empty(),
            "a refused run left {left:?} in the runs directory"
        );
        drop(hold);
    });
}

#[test]
fn cleaning_never_follows_a_link_out_of_the_run_dir() {
    let (_keep, op) = var();
    let sentinel = Path::new(&op)
        .parent()
        .expect("the var folder")
        .join("sentinel");
    fs::write(&sentinel, OUTSIDE).expect("the sentinel file");
    let linked = Path::new(&op)
        .parent()
        .expect("the var folder")
        .join("linked");
    fs::create_dir_all(&linked).expect("the sentinel directory");
    fs::write(linked.join("keep.txt"), OUTSIDE).expect("a file in it");
    let dirs = RunDirs::fresh(&op, "p1", 5, true).expect("the run directories");
    let out = dirs.roots().out;
    fs::write(out.join("f"), b"x").expect("a file of the run");
    fs::create_dir_all(out.join("deep/er")).expect("deep directories");
    fs::write(out.join("deep/er/g"), b"g").expect("a file at the bottom");
    unix_fs::symlink(&sentinel, out.join("x")).expect("a link to a file outside");
    unix_fs::symlink(&linked, out.join("y")).expect("a link to a directory outside");
    let shut = out.join("shut");
    fs::create_dir_all(shut.join("in")).expect("a directory the owner cannot enter");
    fs::write(shut.join("in/kept"), b"kept").expect("a file in it");
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).expect("shut it");
    let ro = out.join("ro");
    fs::create_dir_all(&ro).expect("a directory no one may write");
    fs::write(ro.join("kept"), b"kept").expect("a file in it");
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).expect("read only");
    let base = dirs.path().to_path_buf();
    drop(dirs);
    assert!(!base.exists(), "the cleaning left {:?} behind", base);
    assert_eq!(
        fs::read(&sentinel).expect("the sentinel stays a file"),
        OUTSIDE,
        "the cleaning came through a link"
    );
    assert!(
        linked.join("keep.txt").is_file(),
        "the cleaning entered a link"
    );
    let left: Vec<String> = fs::read_dir(op.join("runs"))
        .map(|read| {
            read.map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
        })
        .unwrap_or_default();
    assert!(
        left.is_empty(),
        "the cleaning left {left:?} in the runs directory"
    );
}

#[test]
fn run_dirs_are_0700_and_made_new() {
    let (_keep, op) = var();
    let one = RunDirs::fresh(&op, "p1", 9, true).expect("fresh directories");
    assert_eq!(
        one.path(),
        op.join("runs").join("p1_9").as_path(),
        "the run directories stand under the operator's own runs directory"
    );
    let roots = one.roots();
    let mut dirs: Vec<(&str, PathBuf)> = vec![
        ("base", one.path().to_path_buf()),
        ("out", roots.out.clone()),
        ("work", roots.work.expect("the run gets a work directory")),
        (
            "state",
            roots.state.expect("the run gets a state directory"),
        ),
        (
            "given",
            roots.given.expect("the run gets a given directory"),
        ),
        ("view", roots.product.expect("the run with a view gets one")),
    ];
    let mut modes: Vec<(&str, u32)> = Vec::new();
    for (name, dir) in dirs.drain(..) {
        assert!(dir.is_dir(), "the {name} directory was not made");
        modes.push((
            name,
            fs::metadata(&dir)
                .expect("the directory")
                .permissions()
                .mode()
                & 0o777,
        ));
    }
    for (name, mode) in modes {
        assert_eq!(mode, 0o700, "the {name} run directory is not made 0700");
    }
    // Another plugin's run stands beside it, with no view directory.
    let two = RunDirs::fresh(&op, "p2", 1, false).expect("a second run");
    assert!(two.roots().product.is_none(), "a run with no view got one");
    // Made new: the same name is not made a second time, and only once
    // the first has been cleaned can it be had again.
    assert!(
        RunDirs::fresh(&op, "p1", 9, true).is_err(),
        "the same name was made twice"
    );
    drop(one);
    let again = RunDirs::fresh(&op, "p1", 9, true).expect("a cleaned name is fresh again");
    let mut files = port(&again);
    let entries = files.list(&ask("/out"), true).expect("the fresh out lists");
    assert!(entries.is_empty(), "the name came back with {entries:?}");
}
