//! `tehas drain` end to end: the limit of no new work it sets, and its wait
//! for the running cycles to end and for a poll that holds the dispatcher's
//! lock. A cycle here is its lock, held by this process; a poll is the
//! dispatcher's lock, held by a thread. The host is served: its programs
//! reach the ports' fake over the real sockets, and a drain asks it for
//! nothing.

use crate::common;

use common::*;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};
use tehas_core::home::State;

fn host(name: &str) -> (World, Stand) {
    let w = World::new(&format!("drain-{name}"));
    let s = w.serve(served_world());
    fs::create_dir_all(w.at().cycles_dir()).unwrap();
    (w, s)
}

/// A law of the served host: the drain took nothing to the site, and no
/// denied program ran. The harness's Drop checks the record of denied
/// runs, so a case cannot forget that part.
#[track_caller]
fn wrote_nothing(s: &Stand) {
    assert!(s.writes().is_empty(), "the drain wrote: {:?}", s.writes());
    assert!(
        s.asked().iter().all(|c| !c.op.is_write()),
        "the drain asked a write: {:?}",
        s.asked()
    );
}

fn file(w: &World) -> PathBuf {
    w.at().state(State::Limit)
}

fn drain(w: &World, words: &[&str]) -> Run {
    w.tehas("drain", words)
}

/// The file of the limit, as JSON text.
fn kept(w: &World) -> String {
    fs::read_to_string(file(w)).unwrap()
}

/// What an answer says of `drained` and `running`.
fn said(text: &str) -> [String; 2] {
    ["/drained", "/running"].map(|k| json_at(text, k))
}

fn locked(path: &Path) -> File {
    let f = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    f.lock().unwrap();
    f
}

/// A running cycle of `n`: its lock, held until the value drops.
fn running(w: &World, n: u32) -> File {
    locked(&w.at().cycle_note(n, "lock"))
}

/// A running cycle of `n` that ends `after` from now.
fn ends_in(w: &World, n: u32, after: Duration) -> thread::JoinHandle<()> {
    let f = running(w, n);
    thread::spawn(move || {
        thread::sleep(after);
        drop(f);
    })
}

/// A poll of the dispatcher: its lock, taken now and held for `hold`. With
/// an issue, it starts that issue's cycle `after` in: the cycle's lock is
/// taken before the poll's is let go, and outlives the poll by a minute, as
/// a cycle outlives the poll that started it. The limit holds only a poll
/// that has yet to read it, so only the take of the poll's lock counts a
/// cycle such a poll starts (#795).
fn poll(w: &World, after: Duration, hold: Duration, n: Option<u32>) -> thread::JoinHandle<()> {
    let lock = locked(&w.at().state(State::DispatchLock));
    let cycle = n.map(|n| w.at().cycle_note(n, "lock"));
    thread::spawn(move || {
        thread::sleep(after);
        let Some(cycle) = cycle else {
            thread::sleep(hold.saturating_sub(after));
            return drop(lock);
        };
        let started = locked(&cycle);
        drop(lock);
        thread::sleep(Duration::from_secs(60).min(hold));
        drop(started);
    })
}

#[test]
fn with_nothing_running_the_limit_is_set_and_drain_is_done_at_once() {
    let (w, s) = host("idle");
    let r = drain(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "limit     0 cycles at once, planning off, until cleared: draining",
    );
    has(&r.out, "drained: no cycle is running");
    assert_eq!(
        json_without(&kept(&w), "/set"),
        r#"{"cycles":0,"plan":false,"reason":"draining","until":null,"v":1}"#
    );

    w.reset();
    let r = drain(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(json_at(&r.out, "/limit/set"), json_at(&kept(&w), "/set"));
    assert_eq!(
        json_without(&r.out, "/limit/set"),
        r#"{"api":1,"drained":true,"limit":{"cycles":0,"plan":false,"reason":"draining","state":"ok"},"running":[]}"#
    );
    wrote_nothing(&s);
}

/// The harm: a person updates or stops a factory whose cycles run, for the
/// folder of their locks could not be read and that was taken for none.
#[test]
fn a_folder_of_locks_that_cannot_be_read_is_not_drained() {
    let (w, _) = host("unread");
    let dir = w.at().cycles_dir();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::write(&dir, "").unwrap();
    let r = drain(&w, &["--wait", "60"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "not drained: which cycles run could not be read: ");
    assert!(!r.out.contains("drained: no cycle"), "{}", r.out);
    let r = drain(&w, &["--json"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, r#""drained":false,"running":[]"#);
}

/// A cycle of `n` on record as running, whose lock nobody holds any more.
fn killed(w: &World, n: u32) {
    let issue = n.to_string();
    let r = w.store_locked(n.into(), &["cycle-start", &issue, "--by-hand"]);
    assert_eq!(r.rc, 0, "{}", r.out);
}

fn ended(w: &World, n: u32) {
    let words = ["cycle-end", "--attempt", "1", "--status", "killed"];
    let issue = n.to_string();
    let r = w.store_locked(n.into(), &[&[words[0], &issue], &words[1..]].concat());
    assert_eq!(r.rc, 0, "{}", r.out);
}

/// The harm: the folder of the locks is gone while a cycle runs, and an
/// update or a restart takes the empty look for a factory at rest.
#[test]
fn a_cycle_the_store_has_open_is_not_drained_with_no_lock_to_be_seen() {
    let (w, s) = host("open");
    killed(&w, 7);
    let says = "not drained: no cycle holds its lock, but the state store has no end of #7; tehas stop <issue> ends";
    // Its lock is free, then the whole folder is gone.
    for gone in [false, true] {
        if gone {
            fs::remove_dir_all(w.at().cycles_dir()).unwrap();
        }
        let r = drain(&w, &[]);
        assert_eq!(r.rc, 3, "gone {gone}: {}", r.out);
        has(&r.out, says);
        assert!(!r.out.contains("drained: no cycle is"), "{}", r.out);
        let r = drain(&w, &["--json"]);
        assert_eq!(r.rc, 3, "gone {gone}: {}", r.out);
        assert_eq!(said(&r.out), ["false", "[]"]);
    }
    wrote_nothing(&s);
    // What it names is the cure, with the folder still gone. docker answers that
    // it has no container, and systemd has a word for a unit that does not run.
    w.stub(DOCKER_BIN, "exit 0");
    w.stub(SYSTEMCTL_BIN, "echo inactive");
    let r = w.tehas("stop", &["7"]);
    has(&r.out, "ended the record of the cycle of #7 as stopped");
    let r = drain(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(said(&r.out), ["true", "[]"]);
}

#[test]
fn with_the_folder_of_locks_gone_and_no_cycle_open_it_is_drained() {
    let (w, _) = host("never");
    killed(&w, 7);
    ended(&w, 7);
    fs::remove_dir_all(w.at().cycles_dir()).unwrap();
    let r = drain(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(said(&r.out), ["true", "[]"]);
}

#[test]
fn an_open_record_that_ends_during_the_wait_is_exit_0() {
    let (w, _) = host("late-end");
    killed(&w, 7);
    let mut end = std::process::Command::new("sh")
        .args(["-c", r#"sleep 1; exec flock "$0" "$@""#])
        .arg(w.at().cycle_note(7, "lock"))
        .arg(w.home.join("libexec/store"))
        .args(["cycle-end", "7", "--attempt", "1", "--status", "killed"])
        .env("TEHAS_HOME", &w.home)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let r = drain(&w, &["--wait", "30", "--json"]);
    assert!(end.wait().unwrap().success());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(said(&r.out), ["true", "[]"]);
}

/// The harm: a store that does not answer is taken for one with no cycle.
#[test]
fn a_store_that_cannot_be_asked_is_not_drained() {
    let (w, _) = host("no-answer");
    let line = "store: unreadable: the disk";
    w.store_answers("cycle-show --running", 78, line, 0);
    let r = drain(&w, &["--wait", "60"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    let says =
        "not drained: no cycle holds its lock, but the state store could not say which run: ";
    has(
        &r.out,
        &format!(
            "{says}{line}; tehas state check looks at the store, and tehas help drain says how"
        ),
    );
    let r = drain(&w, &["--json"]);
    assert_eq!((r.rc, said(&r.out)), (3, ["false", "[]"].map(String::from)));
}

/// A drain that wrote its limit asks for a poll, so `tehas status` says
/// the drain at once and not at the next timer; the same drain again asks
/// for none (tehas-app/tehas-factory#5735).
#[test]
fn a_drain_that_wrote_its_limit_asks_for_a_poll() {
    let (w, s) = host("asks");
    let again = w.at().state(State::DispatchAgain);
    let r = drain(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(again.exists(), "the drain waits for the timer");
    fs::remove_file(&again).unwrap();
    let r = drain(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!again.exists(), "the same drain asked for a poll");
    wrote_nothing(&s);
}

#[test]
fn a_cycle_still_running_is_exit_3_and_named() {
    let (w, s) = host("running");
    let _cycle = running(&w, 7);
    let r = drain(&w, &["--json"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(said(&r.out), ["false", "[7]"]);
    let r = drain(&w, &[]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "still running: #7");
    let start = Instant::now();
    assert_eq!(drain(&w, &["--wait", "1"]).rc, 3);
    assert!(start.elapsed() < Duration::from_secs(30));
    wrote_nothing(&s);
}

#[test]
fn a_cycle_that_ends_during_the_wait_is_exit_0() {
    let (w, s) = host("ends");
    let cycle = ends_in(&w, 7, Duration::from_secs(1));
    let r = drain(&w, &["--wait", "20", "--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(said(&r.out), ["true", "[]"]);
    cycle.join().unwrap();
    wrote_nothing(&s);
}

#[test]
fn drain_replaces_a_limit_with_an_expiry_by_one_until_cleared() {
    let (w, s) = host("replace");
    fs::write(
        file(&w),
        r#"{"v":1,"cycles":3,"plan":true,"until":"2036-01-01T00:00:00Z","reason":"industry"}"#,
    )
    .unwrap();
    assert_eq!(drain(&w, &[]).rc, 0);
    let limit = kept(&w);
    let got = ["/cycles", "/plan", "/until", "/reason"].map(|k| json_at(&limit, k));
    assert_eq!(got, ["0", "false", "null", r#""draining""#]);
    wrote_nothing(&s);
}

#[test]
fn bad_arguments_are_64_and_write_nothing() {
    let (w, s) = host("bad");
    let mut last = String::new();
    for words in [
        &["--wait"][..],
        &["--wait", "x"],
        &["--wait", "-1"],
        &["--wait", "1", "--wait", "2"],
        &["--json", "--json"],
        &["now"],
        &["--bogus"],
    ] {
        let r = drain(&w, words);
        assert_eq!(r.rc, 64, "{words:?}: {}", r.out);
        assert!(!file(&w).exists(), "{words:?} wrote the limit");
        last = r.out;
    }
    has(&last, "usage: tehas drain");
    wrote_nothing(&s);
}

#[test]
fn a_limit_that_cannot_be_written_is_exit_1_and_prints_no_object() {
    let (w, s) = host("unwritable");
    let state = w.at().state_dir();
    fs::remove_dir_all(&state).unwrap();
    fs::write(&state, "").unwrap();
    let r = drain(&w, &["--wait", "0", "--json"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "tehas limit: could not create");
    assert!(!r.out.lines().any(|l| l.starts_with('{')), "{}", r.out);
    wrote_nothing(&s);
}

#[test]
fn without_an_instance_nothing_is_written_exit_78() {
    let (w, s) = host("noinstance");
    w.no_instance();
    assert_eq!(drain(&w, &[]).rc, 78);
    assert!(!file(&w).exists());
    wrote_nothing(&s);
}

#[test]
fn a_cycle_a_running_poll_starts_after_the_limit_was_written_is_counted() {
    let (w, s) = host("race");
    // The poll outlives the drain, so the drain cannot have counted a cycle of
    // a poll it had already let go: the take of the lock is what waits for it.
    let _poll = poll(
        &w,
        Duration::from_millis(400),
        Duration::from_secs(30),
        Some(7),
    );
    let r = drain(&w, &["--wait", "4", "--json"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(said(&r.out), ["false", "[7]"]);
    wrote_nothing(&s);
}

#[test]
fn a_poll_that_starts_nothing_is_waited_for_then_no_cycle_is_said() {
    let (w, s) = host("quietpoll");
    let held = poll(&w, Duration::ZERO, Duration::from_secs(1), None);
    let start = Instant::now();
    let r = drain(&w, &["--wait", "4", "--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        json_without(&r.out, "/limit/set"),
        r#"{"api":1,"drained":true,"limit":{"cycles":0,"plan":false,"reason":"draining","state":"ok"},"running":[]}"#
    );
    // It waited for the poll, which held the lock a second, not for its --wait.
    assert!(start.elapsed() < Duration::from_secs(4));
    held.join().unwrap();
    wrote_nothing(&s);
}

#[test]
fn a_poll_that_holds_its_lock_through_the_wait_is_exit_3_with_one_answer() {
    let (w, s) = host("heldpoll");
    let _poll = poll(&w, Duration::ZERO, Duration::from_secs(30), None);
    let r = drain(&w, &["--wait", "1", "--json"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(said(&r.out), ["false", "[]"]);
    assert_eq!(json_at(&r.out, "/limit/reason"), r#""draining""#);
    let r = drain(&w, &["--wait", "1"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        "not drained: a poll held its lock for the whole wait",
    );
    wrote_nothing(&s);
}
