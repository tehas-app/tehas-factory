//! Starting a cycle, the poll's own lock, issues marked as running with no
//! cycle and the wait for a start. The pure rules of the same suite are the
//! fixtures of tests/fixtures/start.json. The poll of 2.2 answers through
//! the operator's site alone, so every law here stands on the served world
//! of the ports' fake, as every started law of the suite already did.

mod common;

use common::*;
use std::fs::{self, File, OpenOptions};
use std::time::{SystemTime, UNIX_EPOCH};
use tehas_core::home::{self, Home};
use tehas_ports::fake::{Fault, Op, TicketsOp};
use tehas_ports::{CloseReason, Mark, State};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn exists(w: &World, rel: &str) -> bool {
    w.t().join(rel).exists()
}

/// One ready issue, #7 credited to alice, as every served start law plants
/// it: the board answers the ready mark by the id the ready laws pin.
fn ready_one() -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    })
}

#[test]
fn with_no_owner_the_claim_assigns_nobody() {
    let (w, served) = served_world(&ready_one(), "st-no-owner", 1);
    pin_ready(&w);
    w.poll();
    drop(served);
    assert!(!w.assigned(7), "{:?}", w.writes_of(7));
}

#[test]
fn the_polls_lock_is_not_passed_on_to_the_cycle_it_starts() {
    let (w, served) = served_world(&ready_one(), "st-fd8", 1);
    pin_ready(&w);
    w.poll();
    drop(served);
    assert!(!exists(&w, "calls/start.fd8"));
}

#[test]
fn a_real_poll_records_when_it_took_the_lock() {
    let (w, served) = served_world(&ready_one(), "st-taken", 1);
    pin_ready(&w);
    w.poll();
    drop(served);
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

/// The poll said that the lock is held, and nothing else.
#[track_caller]
fn held_alone(out: &str) {
    let lines: Vec<&str> = out.lines().collect();
    assert!(
        matches!(lines.as_slice(), [l] if l.ends_with(" another poll holds the dispatcher's lock")),
        "{out}"
    );
}

#[test]
fn a_poll_that_finds_the_lock_held_for_longer_than_a_turn_may_take_says_so_once_and_exits_0() {
    let w = World::new("st-stuck");
    let s = w.serve(tehas_ports::fake::World::new());
    let _lock = lock_held(&w, 6000);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "WARN: the dispatcher's lock has been held since");
    has(
        &r.out,
        "more than 1800s: a poll hangs, and no poll runs until it ends",
    );
    // Nothing ran: no denied tool was called, and the site was never asked,
    // as the poll found the lock held and left before its first read.
    no_gh_ran(&w);
    assert!(
        s.asked().is_empty(),
        "the held poll called the site: {:?}",
        s.asked()
    );
    assert_eq!(
        w.read_home(Home::new(&w.home).state(home::State::DispatchStuck)),
        w.read_home(Home::new(&w.home).state(home::State::DispatchTaken))
    );
    let r = w.poll();
    drop(s);
    assert_eq!(r.rc, 0, "{}", r.out);
    held_alone(&r.out);
}

#[test]
fn a_poll_that_finds_the_lock_held_for_a_short_while_says_only_that_it_is_held() {
    let (w, served) = served_world(&tehas_ports::fake::World::new(), "st-held-short", 1);
    let _lock = lock_held(&w, 60);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    held_alone(&r.out);
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    has(&r.out, "another poll holds the dispatcher's lock");
    lacks(&r.out, "WARN");
}

#[test]
fn a_poll_that_finds_the_lock_held_does_not_change_when_it_was_taken() {
    let (w, served) = served_world(&tehas_ports::fake::World::new(), "st-held-taken", 1);
    let _lock = lock_held(&w, 60);
    let stamp = w.read_home(Home::new(&w.home).state(home::State::DispatchTaken));
    w.poll();
    w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(
        w.read_home(Home::new(&w.home).state(home::State::DispatchTaken)),
        stamp
    );
}

#[test]
fn a_poll_that_finds_the_lock_held_leaves_the_ended_cycles_request_so_the_path_unit_starts_a_poll_when_the_running_one_ends(
) {
    let (w, served) = served_world(&tehas_ports::fake::World::new(), "st-held-again", 1);
    let _lock = lock_held(&w, 60);
    w.home_file(Home::new(&w.home).state(home::State::DispatchAgain), "");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(Home::new(&w.home)
        .state(home::State::DispatchAgain)
        .exists());
}

#[test]
fn the_issue_is_read_again_before_it_is_parked_and_a_failed_read_ends_the_poll() {
    // #9 stands closed and still carries the running mark: before the poll
    // parks it, it reads the issue again through the tickets port, and the
    // refusal of that read ends the poll. Nothing is marked and nothing
    // starts on this road.
    let site = tehas_ports::fake::World::new().ticket(9, |t| {
        t.title("Nine")
            .text(common::WORDS)
            .mark(Mark::State(State::Running))
            .closed(CloseReason::Done)
    });
    // The pass makes exactly two several calls on this road: the own read
    // of the ends (read/build.rs known_of, through read/own.rs) and the
    // mark read again by the apply (apply.rs, the reread branch). A
    // several call names no item to the fake (faulty.rs: the method
    // wrapper fills About::none for it), so the arming counts calls, and
    // the second one is the re-read.
    let w = World::new("st-marked-read-fails");
    let s = w.serve_with(site, |f| {
        f.on(Op::Tickets(TicketsOp::Several), Fault::Unreachable)
            .after(1)
    });
    let r = w.poll();
    drop(s);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "the adapter's answer for #9 could not be read");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.started(), "");
}
