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
        t.title("Seven").text("Words.").mark(ready).seeded(asked)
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

#[test]
fn a_poll_that_finds_the_lock_held_for_longer_than_a_turn_may_take_says_so_once_and_exits_0() {
    let (w, served) = served_world(&tehas_ports::fake::World::new(), "st-stuck", 1);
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
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "");
}

#[test]
fn a_poll_that_finds_the_lock_held_for_a_short_while_says_nothing() {
    let (w, served) = served_world(&tehas_ports::fake::World::new(), "st-held-short", 1);
    let _lock = lock_held(&w, 60);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "");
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
fn the_parked_clear_rests_on_the_parked_set_read_and_a_failed_read_ends_the_poll() {
    // #9 stands closed and still carries the running mark. The clear rests
    // on the pass's reads alone: the closed running list read names the
    // parked issue and the one own read remembers its state and marks, and
    // the apply asks the site nothing more. Refuse the read behind the
    // parked set and the poll ends there: nothing is marked and nothing
    // starts on this road.
    let site = tehas_ports::fake::World::new().ticket(9, |t| {
        t.title("Nine")
            .text("Words.")
            .mark(Mark::State(State::Running))
            .closed(CloseReason::Done)
    });
    let w = World::new("st-marked-read-fails");
    let s = w.serve_with(site, |f| {
        f.on(Op::Tickets(TicketsOp::List), Fault::Unreachable)
    });
    let r = w.poll();
    drop(s);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "ERROR: the issues marked as running could not be read",
    );
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.started(), "");
}
