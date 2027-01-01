//! The run directories of the operator: each run gets its own fresh
//! directories under the operator's own var directory, standing at 0700,
//! and they are gone when the invocation returns, on every path it ends
//! by. The cleaning walks the tree by handle and never follows a link
//! out of the run directory.

use std::collections::VecDeque;
use std::fs;
use std::io::Write;
use std::os::unix::fs as unix_fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tehas_core::plugin::channel::{read_frame, Answer, Frame, Reply};
use tehas_core::plugin::door::{self, Ended as DoorEnded, Forget, Grant as DoorGrant};
use tehas_operator::rundirs::RunDirs;
use tehas_operator::service::{self, Ask, Peer, Service, Stopped};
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
/// Where the operator keeps the files of its plugins.
const KEPT: &str = "state";
/// The repository of the laws' plugins.
const REPO: &str = "https://code.example.org/acme/law";
/// Another one, whose plugin may have the same name.
const OTHER_REPO: &str = "https://code.example.org/else/law";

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
    fs::set_permissions(&linked, fs::Permissions::from_mode(0o755))
        .expect("the sentinel directory stands open to all");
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
    // The cleaning made no change even to the mode of what a link
    // named: what stands outside is never chmodded through a name.
    assert_eq!(
        fs::metadata(&linked)
            .expect("the sentinel directory stands")
            .permissions()
            .mode()
            & 0o777,
        0o755,
        "the cleaning changed what a link named from the run"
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

/// A bind mounted directory inside a run's `/out` survives the cleaning
/// with its contents: the walk enters its own mount only, takes the
/// run's own files, and leaves the mount and what stands on it where
/// they are. Making the mount without privilege is what the host may
/// refuse: when it does, the law says so.
#[test]
fn cleaning_leaves_a_bind_mounted_directory_and_its_contents() {
    let (_keep, op) = var();
    let outside = Path::new(&op)
        .parent()
        .expect("the var folder")
        .join("mount-side");
    fs::create_dir_all(&outside).expect("the other side");
    fs::write(outside.join("keep.txt"), OUTSIDE).expect("a file on the other side");
    let dirs = RunDirs::fresh(&op, "p1", 11, true).expect("the run directories");
    let out = dirs.roots().out.clone();
    fs::write(out.join("mine"), b"x").expect("a file of the run");
    let mnt = out.join("mnt");
    fs::create_dir_all(&mnt).expect("the mount point");
    if let Err(e) = rustix::mount::mount_bind(outside.as_os_str(), mnt.as_os_str()) {
        eprintln!(
            "skipped: the host refused an unprivileged mount ({e}); \
             the cleaning's mount check stands its unit law in src"
        );
        return;
    }
    let base = dirs.path().to_path_buf();
    drop(dirs);
    // The mount is still up: what stands on it is what the walk must
    // not have entered, and the set stands under it.
    assert_eq!(
        fs::read(mnt.join("keep.txt")).expect("the file on the mount stands"),
        OUTSIDE,
        "the cleaning entered another mount"
    );
    assert!(
        !out.join("mine").exists(),
        "the cleaning stopped at the mount and left the run's own file"
    );
    assert!(
        base.exists(),
        "the cleaning took the set out from under a mount it had not entered"
    );
    let _ = rustix::mount::unmount(mnt.as_os_str(), rustix::mount::UnmountFlags::DETACH);
    // With the mount down, nothing of the run's own is left of the set
    // but the empty mount point the walk refused to enter.
    assert_eq!(
        fs::read_dir(&out).expect("the out dir stands").count(),
        1,
        "the cleaning left more than the mount point"
    );
    let _ = fs::remove_dir_all(&base);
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
    // The kept files are no longer part of the set: a run's own
    // directory holds none.
    assert!(
        roots.state.is_none(),
        "the run set carries a state directory of its own"
    );
    assert_eq!(
        list_names(one.path()),
        ["given", "out", "view", "work"],
        "the run's own directory holds no more than its four places"
    );
    let mut dirs: Vec<(&str, PathBuf)> = vec![
        ("base", one.path().to_path_buf()),
        ("out", roots.out.clone()),
        ("work", roots.work.expect("the run gets a work directory")),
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

// ----------------------------------------------- the door's placement
//
// The laws above hold the sets in the hand. What the factory leans on
// is what the door places, so these laws ask the door and never a
// helper: an asked run gets a new `/out` and `/work` and finds nothing
// of an earlier run; they are gone when the invocation returns, on a
// normal end, on a failed one and on a time trap; a run refused `Full`
// makes none; one run's kept files are read by the next run of that
// plugin and by no other plugin's run; and the cleaning never follows a
// link out. The probe below writes what it found and what it was told
// to write, so the answers carry the proof: it answers its own error
// when `/out` still carries what an earlier run wrote there.

/// The probe that writes its marks and answers the gate's allow.
const PROBE_ALLOW: &str = include_str!("../rundir_laws/door_probe.wat");
/// The probe that fails at once: the run's end is a failure of its own.
const PROBE_FAIL: &str = include_str!("../rundir_laws/fail_probe.wat");
/// The probe that spins after its head call, so the time limit is what
/// ends the run.
const PROBE_SPIN: &str = include_str!("../rundir_laws/trap_probe.wat");
/// The gate's allow, as the probe's driver answers it.
const ALLOW: &[u8] = br#"{"api":1,"answer":"allow"}"#;
/// The run's ctx, a gate's own.
const CTX: &str = r#"{"trigger":"gate"}"#;
/// The sha the scripted core answers `git.head` with.
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

/// A door the law can release: every held call waits here.
#[derive(Clone)]
struct Release(Arc<(Mutex<bool>, Condvar)>);

impl Release {
    fn new() -> Release {
        Release(Arc::new((Mutex::new(false), Condvar::new())))
    }

    fn hold(&self) {
        let (lock, cv) = &*self.0;
        let mut held = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while !*held {
            held = cv.wait(held).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn go(&self) {
        let (lock, cv) = &*self.0;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = true;
        cv.notify_all();
    }
}

/// What the scripted core does with the next call it is sent.
#[derive(Clone, Copy)]
enum Script {
    /// Answers it at once.
    Say,
    /// Takes it, holds it until the law releases, then answers it.
    Hold,
}

/// What the scripted core side of a run was sent.
type Seen = Arc<Mutex<Vec<Frame>>>;

/// The core's end of a run's channel: it answers every call with the
/// head sha and holds each scripted `Hold` until the release. The door
/// end closing is its end; no law needs its joining.
fn core_side(scripts: Vec<Script>, release: Release, mut theirs: UnixStream, seen: Seen) {
    thread::spawn(move || {
        let mut scripts: VecDeque<Script> = scripts.into();
        while let Ok(frame) = read_frame(&mut theirs) {
            seen.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(frame.clone());
            if matches!(scripts.pop_front(), Some(Script::Hold)) {
                release.hold();
            }
            let body = Reply::Answer(Answer::Text(SHA.to_string()))
                .encode(frame.call)
                .expect("the script's reply");
            let answer = Frame {
                call: frame.call,
                id: frame.id,
                body,
            };
            let _ = theirs.write_all(&answer.encode().expect("a frame"));
        }
    });
}

/// Our uid and gid, read as the door reads a peer's.
fn me() -> (u32, u32) {
    let (_ours, theirs) = UnixStream::pair().expect("a connection");
    let cred = service::cred_of(&theirs).expect("the kernel reads its peer");
    (cred.uid, cred.gid)
}

/// The peer the door of a law admits: this process, with its own group.
fn my_peer() -> Peer {
    let (uid, gid) = me();
    Peer::new(uid, "law".to_string(), "lawgrp".to_string(), gid)
}

/// A door serving its own socket in a thread of its own, building its
/// runs under `op`. The keeper holds the socket.
fn open_door(op: &Path) -> (PathBuf, tempfile::TempDir) {
    open_door_for(op, my_peer())
}

/// The same door for another peer.
fn open_door_for(op: &Path, peer: Peer) -> (PathBuf, tempfile::TempDir) {
    let keep = tempfile::tempdir().expect("the door's place");
    let path = keep.path().join("op.sock");
    let listener = UnixListener::bind(&path).expect("the door's socket");
    let service = Arc::new(Service::new(
        Operator::new(4).expect("an operator"),
        peer,
        String::new(),
        op.to_path_buf(),
    ));
    let door = service.clone();
    thread::spawn(move || {
        let _ = door.serve(&listener);
    });
    (path, keep)
}

/// One ask of the door probe: the plugin's grants, this text made a
/// binary component (the audit reads binary, so the law's wat becomes
/// bytes here, before the ask is built), this timeout. The asker's roots
/// carry only what the asker may give.
fn door_ask(plugin: &str, key: u64, wat_text: &str, timeout_ms: u64) -> Ask {
    let mut a = Ask::new(
        plugin.to_string(),
        vec![DoorGrant::Product, DoorGrant::History, DoorGrant::Keep],
        timeout_ms,
        CTX.to_string(),
        wat::parse_str(wat_text).expect("the probe is a component"),
    );
    a.key = key;
    a.id = 1;
    a.repo = Some(REPO.to_string());
    a
}

/// One full ask of the door on a connection of its own: the asker's
/// answer, with the core side answering as `scripts` says.
fn ask_the_door(
    path: &Path,
    a: &Ask,
    scripts: Vec<Script>,
    release: &Release,
    seen: Seen,
    limit: Duration,
) -> Result<Vec<u8>, Stopped> {
    let mut stream = UnixStream::connect(path).expect("the door's socket");
    let (ours, theirs) = UnixStream::pair().expect("the run's channel");
    core_side(scripts, release.clone(), theirs, seen);
    let answer = tehas_operator::ask::ask(&mut stream, a, &ours, limit);
    drop(ours);
    answer
}

/// Whether the asker got the gate's allow bytes as its answer.
fn allowed(answer: &Result<Vec<u8>, Stopped>) -> bool {
    matches!(answer, Ok(bytes) if *bytes == ALLOW)
}

/// The run directory names under the operator directory, sorted.
fn run_names(op: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(op.join("runs"))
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
    names.sort();
    names
}

/// The entry names of one directory, sorted.
fn list_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("the directory reads")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// Wait until `test` holds, or fail: a law never spins forever.
fn wait_until(label: &str, test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{label} never held"
        );
        thread::yield_now();
    }
}

/// An asked run gets a new `/out` and `/work` and finds nothing of an
/// earlier run. The probe answers its own error when `/out` carries
/// what an earlier run wrote, so two allowed runs of one plugin are
/// the proof; the held run shows what stands while it runs.
#[test]
fn an_asked_run_gets_new_out_and_work_and_finds_nothing_of_an_earlier_run() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let release = Release::new();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let held = {
        let path = path.clone();
        let release = release.clone();
        let seen = seen.clone();
        thread::spawn(move || {
            ask_the_door(
                &path,
                &door_ask("law", 1, PROBE_ALLOW, 30_000),
                vec![Script::Hold],
                &release,
                seen,
                Duration::from_secs(30),
            )
        })
    };
    wait_until("the held run's head call", || {
        !seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    });
    // While the run stands: one run directory, carrying this plugin,
    // its out and work carrying only what this run wrote.
    let names = run_names(&op);
    assert_eq!(names.len(), 1, "one run stands: {names:?}");
    assert!(
        names[0].starts_with("law_"),
        "the run directory carries the plugin's name: {names:?}"
    );
    let base = op.join("runs").join(&names[0]);
    assert_eq!(
        list_names(&base.join("out")),
        vec!["seen.txt".to_string()],
        "the run's out carries more than it wrote"
    );
    assert_eq!(
        list_names(&base.join("work")),
        vec!["scratch.txt".to_string()],
        "the run's work carries more than it wrote"
    );
    for part in ["", "out", "work"] {
        let mode = fs::metadata(if part.is_empty() {
            base.clone()
        } else {
            base.join(part)
        })
        .expect("the directory stands")
        .permissions()
        .mode()
            & 0o777;
        assert_eq!(mode, 0o700, "the run's {part} is not the door's own 0700");
    }
    release.go();
    let answer = held.join().expect("the asker ends");
    assert!(allowed(&answer), "the first run did not answer");
    assert!(
        run_names(&op).is_empty(),
        "the run outlived its normal end: {:?}",
        run_names(&op)
    );
    // The first run found no kept file: it left the first mark.
    let kept = RunDirs::plugin_state(&op, "law", REPO).expect("the kept directory opens");
    assert_eq!(
        fs::read(kept.join("kept.txt")).expect("the kept file reads"),
        b"first".to_vec(),
        "the first run did not find a kept directory empty"
    );
    assert!(
        !kept.join("saw.txt").exists(),
        "the first run found kept files it should not have"
    );
    // A second run of the same plugin: fresh again. Had the door let
    // the earlier run's out stand, the probe would answer its error.
    let answer = ask_the_door(
        &path,
        &door_ask("law", 2, PROBE_ALLOW, 30_000),
        vec![Script::Say],
        &release,
        Arc::new(Mutex::new(Vec::new())),
        Duration::from_secs(30),
    );
    assert!(allowed(&answer), "the second run did not answer");
    assert_eq!(
        fs::read(kept.join("saw.txt")).expect("the kept file of the second run reads"),
        b"yes".to_vec(),
        "the kept directory did not stand between runs of the plugin"
    );
}

/// The run directories are gone when the invocation returns, on a
/// failed end and on a time trap (a normal end, above).
#[test]
fn the_run_dirs_are_gone_when_the_door_invocation_returns() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let release = Release::new();
    // A failed end: the probe traps in its own code.
    let answer = ask_the_door(
        &path,
        &door_ask("law", 1, PROBE_FAIL, 30_000),
        vec![Script::Say],
        &release,
        Arc::new(Mutex::new(Vec::new())),
        Duration::from_secs(30),
    );
    assert!(
        matches!(answer, Err(Stopped::Ended(DoorEnded::Failed(_)))),
        "a probe that fails in its code did not fail its run: {answer:?}"
    );
    assert!(
        run_names(&op).is_empty(),
        "a run's directories outlived its failure: {:?}",
        run_names(&op)
    );
    // A time trap: the run is held inside the call past its deadline.
    let waiting: Seen = Arc::new(Mutex::new(Vec::new()));
    let join = {
        let path = path.clone();
        let release = release.clone();
        let seen = waiting.clone();
        thread::spawn(move || {
            ask_the_door(
                &path,
                &door_ask("law", 2, PROBE_SPIN, 3_000),
                vec![Script::Hold],
                &release,
                seen,
                Duration::from_secs(30),
            )
        })
    };
    wait_until("the held run's head call", || {
        !waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    });
    let answer = join.join().expect("the asker ends");
    assert!(
        matches!(answer, Err(Stopped::Ended(DoorEnded::Trapped(Cause::Time)))),
        "a run held past its deadline did not trap: {answer:?}"
    );
    // The run's data waits on the host call that was still in flight
    // when the time cut it: the call ends when the core is let go, and
    // the places go with it.
    release.go();
    wait_until("the trapped run's cleaning", || run_names(&op).is_empty());
    assert!(
        run_names(&op).is_empty(),
        "a run's directories outlived its trap: {:?}",
        run_names(&op)
    );
}

/// A run refused `Full` makes no run directories: asks for different
/// plugins fill the door's cap, and the ask past it is refused by the
/// cap while only the runs that took their places stand.
#[test]
fn a_full_refusal_from_the_door_makes_no_run_directories() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let release = Release::new();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let mut held = Vec::new();
    // One run per plugin: the plugin's own guard passes every one of
    // them, so the refusal below can only come from the cap.
    for at in 1..=4u64 {
        let path = path.clone();
        let release = release.clone();
        let seen = seen.clone();
        held.push(thread::spawn(move || {
            ask_the_door(
                &path,
                &door_ask(&format!("law{at}"), at, PROBE_ALLOW, 30_000),
                vec![Script::Hold],
                &release,
                seen,
                Duration::from_secs(30),
            )
        }));
        let want = at as usize;
        wait_until(&format!("the held run {at} of four plugins"), || {
            run_names(&op).len() == want
        });
    }
    let standing = run_names(&op);
    let refused = ask_the_door(
        &path,
        &door_ask("late", 9, PROBE_ALLOW, 30_000),
        vec![Script::Say],
        &release,
        Arc::new(Mutex::new(Vec::new())),
        Duration::from_secs(30),
    );
    assert!(
        matches!(refused, Err(Stopped::Ended(DoorEnded::Full))),
        "the ask past the cap was not refused Full: {refused:?}"
    );
    assert_eq!(
        run_names(&op),
        standing,
        "the refused run made a directory of its own"
    );
    release.go();
    for one in held {
        let answer = one.join().expect("the asker ends");
        assert!(allowed(&answer), "a held run did not answer");
    }
    assert!(
        run_names(&op).is_empty(),
        "the runs outlived their ends: {:?}",
        run_names(&op)
    );
}

/// A second ask of a running plugin is refused while the first run
/// stands, and the refused ask makes no run directory: the plugin's
/// one place at the door is the guard here, beside the cap.
#[test]
fn a_second_ask_of_a_running_plugin_makes_no_run_directories() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let release = Release::new();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let held = {
        let path = path.clone();
        let release = release.clone();
        let seen = seen.clone();
        thread::spawn(move || {
            ask_the_door(
                &path,
                &door_ask("law", 1, PROBE_ALLOW, 30_000),
                vec![Script::Hold],
                &release,
                seen,
                Duration::from_secs(30),
            )
        })
    };
    wait_until("the held run's head call", || {
        !seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    });
    let standing = run_names(&op);
    assert_eq!(standing.len(), 1, "the held run stands: {standing:?}");
    let refused = ask_the_door(
        &path,
        &door_ask("law", 2, PROBE_ALLOW, 30_000),
        vec![Script::Say],
        &release,
        Arc::new(Mutex::new(Vec::new())),
        Duration::from_secs(30),
    );
    assert!(
        matches!(refused, Err(Stopped::Ended(DoorEnded::Full))),
        "the second run of the plugin was not refused Full: {refused:?}"
    );
    assert_eq!(
        run_names(&op),
        standing,
        "the refused run made a directory of its own"
    );
    release.go();
    let answer = held.join().expect("the asker ends");
    assert!(allowed(&answer), "the held run did not answer");
    assert!(
        run_names(&op).is_empty(),
        "the runs outlived their ends: {:?}",
        run_names(&op)
    );
}

/// One run's kept files are read by the next run of that plugin and by
/// no other plugin's run. The probe writes `first` into its kept
/// directory when the read finds nothing, and marks `yes` when it does.
#[test]
fn the_door_keeps_one_plugin_files_from_another() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let release = Release::new();
    for (plugin, key) in [("law", 1u64), ("law", 2), ("other", 3)] {
        let answer = ask_the_door(
            &path,
            &door_ask(plugin, key, PROBE_ALLOW, 30_000),
            vec![Script::Say],
            &release,
            Arc::new(Mutex::new(Vec::new())),
            Duration::from_secs(30),
        );
        assert!(
            allowed(&answer),
            "the run of {plugin} did not answer: {answer:?}"
        );
    }
    let law = RunDirs::plugin_state(&op, "law", REPO).expect("the kept directory opens");
    let other = RunDirs::plugin_state(&op, "other", REPO).expect("the kept directory opens");
    assert_ne!(law, other, "two plugins share one kept directory");
    // The second run of `law` found the first one's mark and wrote its
    // own; `other` found nothing and left the first mark of its own.
    assert_eq!(
        fs::read(law.join("saw.txt")).expect("the mark of the second run reads"),
        b"yes".to_vec(),
        "the next run of the plugin did not read the kept file"
    );
    assert_eq!(
        fs::read(other.join("kept.txt")).expect("the other plugin's mark reads"),
        b"first".to_vec(),
        "another plugin's run read the first plugin's kept file"
    );
    assert!(
        !other.join("saw.txt").exists(),
        "another plugin's run found the first plugin's kept file"
    );
    // The runs are cleaned and the kept directories stand.
    assert!(
        run_names(&op).is_empty(),
        "the runs outlived their ends: {:?}",
        run_names(&op)
    );
    assert!(
        law.exists() && other.exists(),
        "a cleaning took a kept directory"
    );
}

/// Cleaning never follows a link out: a link planted in the run's out
/// during a held run goes with the run, and what it named outside is
/// untouched.
#[test]
fn the_door_cleaning_never_follows_a_link_out() {
    let (_keep, op) = var();
    let outside = op.parent().expect("the keeper's place").join("outside");
    fs::create_dir_all(&outside).expect("the outside stands");
    fs::write(outside.join("keep.txt"), OUTSIDE).expect("a file outside");
    let (path, _door) = open_door(&op);
    let release = Release::new();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let held = {
        let path = path.clone();
        let release = release.clone();
        let seen = seen.clone();
        thread::spawn(move || {
            ask_the_door(
                &path,
                &door_ask("law", 1, PROBE_ALLOW, 30_000),
                vec![Script::Hold],
                &release,
                seen,
                Duration::from_secs(30),
            )
        })
    };
    wait_until("the held run's head call", || {
        !seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    });
    let names = run_names(&op);
    assert_eq!(names.len(), 1, "one run stands: {names:?}");
    let base = op.join("runs").join(&names[0]);
    unix_fs::symlink(&outside, base.join("out").join("link")).expect("a link into the outside");
    release.go();
    let answer = held.join().expect("the asker ends");
    assert!(allowed(&answer), "the held run did not answer");
    assert!(
        run_names(&op).is_empty(),
        "the run outlived its end: {:?}",
        run_names(&op)
    );
    assert!(
        !base.exists(),
        "the run directory stands where the link was"
    );
    assert_eq!(
        fs::read(outside.join("keep.txt")).expect("the outside file reads"),
        OUTSIDE,
        "the cleaning came through a link"
    );
}

/// The kept directory is the plugin's own: made at 0700 at its first
/// use, standing after the runs of that name are cleaned, standing
/// apart per plugin, and refused by a name that is no plugin.
#[test]
fn the_kept_directory_belongs_to_the_plugin_and_outlives_the_runs() {
    let (_keep, op) = var();
    let kept = RunDirs::plugin_state(&op, "law", REPO).expect("the kept directory opens");
    assert!(
        kept.parent() == Some(&op.join(KEPT)) && state_named("law", &kept),
        "the kept directory does not stand under the operator's own place, named for the plugin and a digest: {kept:?}"
    );
    assert_eq!(
        fs::metadata(&kept)
            .expect("the kept directory stands")
            .permissions()
            .mode()
            & 0o777,
        0o700,
        "the kept directory is not the door's own 0700"
    );
    // Standing again changes nothing.
    RunDirs::plugin_state(&op, "law", REPO).expect("the kept directory opens again");
    // A run of the same name comes and goes: the kept file stands.
    fs::write(kept.join("kept.txt"), b"keep").expect("the kept file writes");
    let dirs = RunDirs::fresh(&op, "law", 9, false).expect("a run places");
    drop(dirs);
    assert!(
        kept.join("kept.txt").exists(),
        "the cleaning of a run reached the kept files"
    );
    // Another plugin keeps elsewhere.
    let other = RunDirs::plugin_state(&op, "other", REPO).expect("the other kept directory opens");
    assert_ne!(kept, other, "two plugins share one kept directory");
    // A name that is no plugin opens none.
    assert!(
        RunDirs::plugin_state(&op, "../escape", REPO).is_err(),
        "a kept directory opened for a name that is no plugin"
    );
    // Nothing stands where a refused name would have put it: no entry
    // of any depth under the operator's place carries the name.
    let mut stack = vec![op.clone()];
    let mut found = false;
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if entry.file_name() == "escape" {
                found = true;
            }
            if entry.path().is_dir() {
                stack.push(entry.path());
            }
        }
    }
    assert!(
        !found,
        "a refused name still made a kept directory under the operator's place"
    );
}

/// Whether the folder at `kept` is named for `plugin` and a sha256.
fn state_named(plugin: &str, kept: &Path) -> bool {
    let name = kept.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let digest = name.strip_prefix(plugin).and_then(|n| n.strip_prefix('_'));
    digest.is_some_and(|d| {
        d.len() == 64
            && d.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// What an ask to forget `plugin` of `repo` at the door comes back with.
fn forget(path: &Path, plugin: &str, repo: &str) -> Result<(), Stopped> {
    let mut stream = UnixStream::connect(path).expect("the door's socket");
    let f = Forget {
        key: 77,
        id: 1,
        plugin: plugin.to_string(),
        repo: repo.to_string(),
    };
    door::forget(&mut stream, &f, Duration::from_secs(30))
}

/// A run of the door probe: whether it found a file of an earlier one.
fn found_kept(path: &Path, op: &Path, key: u64, repo: Option<&str>) -> bool {
    let mut a = door_ask("law", key, PROBE_ALLOW, 30_000);
    a.repo = repo.map(str::to_string);
    let answer = ask_the_door(
        path,
        &a,
        vec![Script::Say],
        &Release::new(),
        Arc::new(Mutex::new(Vec::new())),
        Duration::from_secs(30),
    );
    assert!(allowed(&answer), "the run did not answer: {answer:?}");
    repo.is_some_and(|repo| {
        let kept = RunDirs::plugin_state(op, "law", repo).expect("the kept directory opens");
        kept.join("saw.txt").exists()
    })
}

/// The folder is the plugin's and its repository's: a plugin of the same name
/// from another one finds nothing. The address is never a path, and another
/// spelling of one address is the same folder.
#[test]
fn the_door_keeps_one_repository_files_from_another() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    assert!(!found_kept(&path, &op, 1, Some(REPO)));
    assert!(!found_kept(&path, &op, 2, Some(OTHER_REPO)));
    assert!(found_kept(
        &path,
        &op,
        3,
        Some("https://Code.Example.org/acme/law/")
    ));
    let at = |repo: &str| RunDirs::plugin_state(&op, "law", repo).expect("it opens");
    assert_ne!(at(REPO), at("https://code.example.org/Acme/law"));
    assert!(state_named("law", &at("https://h/a/b/c/d/e")));
    for bad in ["", "/etc", "../law", "https://h/a/../../b"] {
        assert!(RunDirs::plugin_state(&op, "law", bad).is_err(), "{bad:?}");
    }
}

/// A folder named by the plugin alone, as builds before this one made it, is
/// not read, not moved and not deleted.
#[test]
fn a_folder_of_the_old_name_is_left_alone() {
    let (_keep, op) = var();
    let old = op.join(KEPT).join("law");
    fs::create_dir_all(&old).expect("the old folder");
    fs::write(old.join("kept.txt"), b"old").expect("an old file");
    let (path, _door) = open_door(&op);
    assert!(!found_kept(&path, &op, 1, Some(REPO)));
    forget(&path, "law", REPO).expect("it is gone");
    assert_eq!(fs::read(old.join("kept.txt")).expect("it stands"), b"old");
    assert!(!old.join("saw.txt").exists());
}

/// An ask that grants `keep` and names no repository is refused with why,
/// and makes no folder. Without the grant, or in a run whose login takes it
/// away, the address is not missed.
#[test]
fn a_run_that_keeps_files_needs_the_name_of_their_repository() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let asked = |a: &Ask| {
        ask_the_door(
            &path,
            a,
            vec![Script::Say],
            &Release::new(),
            Arc::new(Mutex::new(Vec::new())),
            Duration::from_secs(30),
        )
    };
    let mut a = door_ask("law", 1, PROBE_ALLOW, 30_000);
    a.repo = None;
    match asked(&a) {
        Err(Stopped::Ended(DoorEnded::Failed(why))) => {
            assert!(
                why.contains("does not name the plugin's repository"),
                "{why}"
            );
        }
        other => panic!("the run was not refused: {other:?}"),
    }
    // An ask that takes no records has no place for the address. It is
    // never sent, and one that leaves it out is refused.
    let mut old = door_ask("law", 3, PROBE_ALLOW, 30_000);
    old.takes_reports = false;
    let sent = asked(&old);
    assert!(matches!(sent, Err(Stopped::Crashed)), "{sent:?}");
    old.repo = None;
    match asked(&old) {
        Err(Stopped::Ended(DoorEnded::Failed(why))) => {
            assert!(
                why.contains("does not name the plugin's repository"),
                "{why}"
            );
        }
        other => panic!("the run was not refused: {other:?}"),
    }
    a.key = 2;
    a.grants.retain(|g| *g != DoorGrant::Keep);
    let answer = asked(&a);
    assert!(allowed(&answer), "the run did not answer: {answer:?}");
    assert!(!op.join(KEPT).exists(), "a folder of nobody's was made");
}

/// To forget deletes that one folder and nothing beside it. Where there is
/// none the answer is the same, so it can be asked again.
#[test]
fn the_door_forgets_one_plugin_and_nothing_else() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let mine = RunDirs::plugin_state(&op, "law", REPO).expect("it opens");
    fs::create_dir_all(mine.join("deep/er")).expect("a tree");
    fs::write(mine.join("deep/er/kept.txt"), b"mine").expect("a file");
    let others = [
        RunDirs::plugin_state(&op, "law", OTHER_REPO).expect("it opens"),
        RunDirs::plugin_state(&op, "other", REPO).expect("it opens"),
    ];
    for other in &others {
        fs::write(other.join("kept.txt"), b"theirs").expect("a file");
    }
    for _ in 0..2 {
        forget(&path, "law", REPO).expect("the operator says it is gone");
        assert!(!mine.exists());
        let left = fs::read_dir(op.join("forgotten")).expect("it reads");
        assert_eq!(left.count(), 0, "something is left aside");
    }
    for other in &others {
        assert_eq!(
            fs::read(other.join("kept.txt")).expect("it stands"),
            b"theirs"
        );
    }
    assert!(matches!(
        forget(&path, "../law", REPO),
        Err(Stopped::Ended(_))
    ));
}

/// A link in the folder's place goes as the link it is, and what it leads to
/// stays. A run does not start on one.
#[test]
fn a_link_in_the_place_of_the_kept_files_is_not_followed() {
    let (_keep, op) = var();
    let outside = op.parent().expect("the keeper's place").join("outside");
    fs::create_dir_all(&outside).expect("the outside stands");
    fs::write(outside.join("keep.txt"), OUTSIDE).expect("a file outside");
    let (path, _door) = open_door(&op);
    let mine = RunDirs::plugin_state(&op, "law", REPO).expect("it opens");
    fs::remove_dir(&mine).expect("it was empty");
    unix_fs::symlink(&outside, &mine).expect("a link in its place");
    assert!(RunDirs::plugin_state(&op, "law", REPO).is_err());
    forget(&path, "law", REPO).expect("the link is gone");
    assert!(fs::symlink_metadata(&mine).is_err(), "the link stands");
    assert_eq!(
        fs::read(outside.join("keep.txt")).expect("it stands"),
        OUTSIDE
    );
}

/// While a run of the plugin goes on nothing of it is deleted, and the answer
/// says that it is busy. After the run it goes.
#[test]
fn a_plugin_that_runs_is_not_forgotten_under_its_run() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let mine = RunDirs::plugin_state(&op, "law", REPO).expect("it opens");
    fs::write(mine.join("mark"), b"mine").expect("a file");
    let release = Release::new();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let held = {
        let (path, release, seen) = (path.clone(), release.clone(), seen.clone());
        thread::spawn(move || {
            ask_the_door(
                &path,
                &door_ask("law", 1, PROBE_ALLOW, 30_000),
                vec![Script::Hold],
                &release,
                seen,
                Duration::from_secs(30),
            )
        })
    };
    wait_until("the held run's head call", || {
        !seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    });
    let busy = forget(&path, "law", REPO);
    assert!(
        matches!(busy, Err(Stopped::Ended(DoorEnded::Full))),
        "{busy:?}"
    );
    assert!(mine.join("mark").exists());
    release.go();
    assert!(allowed(&held.join().expect("the asker ends")));
    // The place is given back just after the answer.
    wait_until("the run's place is free", || {
        forget(&path, "law", REPO).is_ok()
    });
    assert!(!mine.exists());
}

/// A call past its deadline is given up and its run goes on, so the run can
/// answer and end while the call is at work. The kept files are not deleted
/// under it: the answer is busy until the call has ended.
#[test]
fn a_call_that_outlives_its_run_holds_the_forget_back() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let mine = RunDirs::plugin_state(&op, "law", REPO).expect("it opens");
    fs::write(mine.join("mark"), b"mine").expect("a file");
    let release = Release::new();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let ended = ask_the_door(
        &path,
        &door_ask("law", 1, PROBE_ALLOW, 1_000),
        vec![Script::Hold],
        &release,
        seen.clone(),
        Duration::from_secs(30),
    );
    assert!(allowed(&ended), "{ended:?}");
    assert_eq!(seen.lock().unwrap_or_else(PoisonError::into_inner).len(), 1);
    // The run gives its place back soon after its answer, so one busy answer
    // could be the place's. Over a second it is the call's.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(1) {
        let busy = forget(&path, "law", REPO);
        assert!(
            matches!(busy, Err(Stopped::Ended(DoorEnded::Full))),
            "{busy:?} after {:?}",
            start.elapsed()
        );
        assert!(mine.join("mark").exists());
        thread::sleep(Duration::from_millis(20));
    }
    release.go();
    wait_until("the call has ended", || forget(&path, "law", REPO).is_ok());
    assert!(!mine.exists());
}

/// What a stop halfway left is no run's to read, does not stand in the way of
/// the next files, and goes with the next ask.
#[test]
fn a_forget_that_stopped_halfway_is_finished_by_the_next() {
    let (_keep, op) = var();
    let (path, _door) = open_door(&op);
    let mine = RunDirs::plugin_state(&op, "law", REPO).expect("it opens");
    fs::write(mine.join("kept.txt"), b"half").expect("a file");
    let aside = op.join("forgotten");
    fs::create_dir(&aside).expect("the place aside");
    let aside = aside.join(mine.file_name().expect("its name"));
    fs::rename(&mine, &aside).expect("the first step was done");
    assert!(!found_kept(&path, &op, 1, Some(REPO)));
    forget(&path, "law", REPO).expect("the operator says it is gone");
    assert!(!mine.exists() && !aside.exists());
}

/// A peer that is not the instance's is refused before its ask is read.
#[test]
fn only_the_instances_own_user_may_ask_to_forget() {
    let (_keep, op) = var();
    let mine = RunDirs::plugin_state(&op, "law", REPO).expect("it opens");
    let not_me = Peer::new(u32::MAX - 7, "law".to_string(), "law".to_string(), 0);
    let (path, _door) = open_door_for(&op, not_me);
    assert!(matches!(forget(&path, "law", REPO), Err(Stopped::Peer(_))));
    assert!(mine.exists());
}
