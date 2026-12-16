//! Starting a cycle, the poll's own lock, issues marked as running with no
//! cycle and the wait for a start. The pure rules of the same suite are the
//! fixtures of tests/fixtures/start.json.

mod common;

use common::*;
use std::fs::{self, File, OpenOptions};
use std::time::{SystemTime, UNIX_EPOCH};
use tehas_core::home::{self, Home};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn exists(w: &World, rel: &str) -> bool {
    w.t().join(rel).exists()
}

#[test]
fn with_no_owner_the_claim_assigns_nobody() {
    let w = World::new("st-no-owner");
    w.poll();
    assert!(!w.assigned(7), "{:?}", w.writes_of(7));
}

#[test]
fn the_polls_lock_is_not_passed_on_to_the_cycle_it_starts() {
    let w = World::new("st-fd8");
    w.poll();
    assert!(!exists(&w, "calls/start.fd8"));
}

#[test]
fn a_real_poll_records_when_it_took_the_lock() {
    let w = World::new("st-taken");
    w.poll();
    let taken: u64 = w
        .read_home(Home::new(&w.home).state(home::State::DispatchTaken))
        .trim()
        .parse()
        .unwrap();
    assert!(now() - taken < 60);
}

/// The dispatcher's lock, held by the test, as taken `ago` seconds since.
fn lock_held(w: &World, ago: u64) -> File {
    let _ = fs::remove_file(Home::new(&w.home).state(home::State::DispatchStuck));
    w.home_file(
        Home::new(&w.home).state(home::State::DispatchTaken),
        &format!("{}\n", now() - ago),
    );
    let f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(Home::new(&w.home).state(home::State::DispatchLock))
        .unwrap();
    f.try_lock().unwrap();
    f
}

#[test]
fn a_poll_that_finds_the_lock_held_for_longer_than_a_turn_may_take_says_so_once_and_exits_0() {
    let w = World::new("st-stuck");
    let _lock = lock_held(&w, 6000);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "WARN: the dispatcher's lock has been held since");
    has(
        &r.out,
        "more than 1800s: a poll hangs, and no poll runs until it ends",
    );
    assert_eq!(w.gh(), "");
    assert_eq!(
        w.read_home(Home::new(&w.home).state(home::State::DispatchStuck)),
        w.read_home(Home::new(&w.home).state(home::State::DispatchTaken))
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "");
}

#[test]
fn a_poll_that_finds_the_lock_held_for_a_short_while_says_nothing() {
    let w = World::new("st-held-short");
    let _lock = lock_held(&w, 60);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "");
    let r = w.dispatch(&["--dry-run"]);
    has(&r.out, "another poll holds the dispatcher's lock");
    lacks(&r.out, "WARN");
}

#[test]
fn a_poll_that_finds_the_lock_held_does_not_change_when_it_was_taken() {
    let w = World::new("st-held-taken");
    let _lock = lock_held(&w, 60);
    let stamp = w.read_home(Home::new(&w.home).state(home::State::DispatchTaken));
    w.poll();
    w.dispatch(&["--dry-run"]);
    assert_eq!(
        w.read_home(Home::new(&w.home).state(home::State::DispatchTaken)),
        stamp
    );
}

#[test]
fn a_poll_that_finds_the_lock_held_leaves_the_ended_cycles_request_so_the_path_unit_starts_a_poll_when_the_running_one_ends(
) {
    let w = World::new("st-held-again");
    let _lock = lock_held(&w, 60);
    w.home_file(Home::new(&w.home).state(home::State::DispatchAgain), "");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(Home::new(&w.home)
        .state(home::State::DispatchAgain)
        .exists());
}

#[test]
fn the_issue_is_read_again_before_it_is_parked_and_a_failed_read_ends_the_poll() {
    let w = World::new("st-marked-read-fails");
    w.fx("marked.json", r#"[{"number":9}]"#);
    w.touch("work-fails");
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    lacks(&w.gh(), "issue edit");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.started(), "");
}
