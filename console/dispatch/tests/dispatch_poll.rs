//! `tehas-dispatch poll` (src/poll.rs), run as `tehasbot dispatch` runs it once
//! its settings are loaded. Its frame: the dispatcher's lock, the checks
//! before any call, what it publishes and the end of every poll that held
//! the lock.

mod common;

use common::{has, lacks, root, Run, World};
use std::fs::{self, File, OpenOptions};
use tehas_core::home::{Home, State};

/// The world, with the health a host runs built beside it; `$dispatch` runs
/// keep the fake one.
fn world() -> World {
    let w = World::new("poll");
    w.real_health();
    w.env_always("TEHAS_HEALTH_CMD", "fake-health");
    w
}

fn health(w: &World) -> String {
    w.t()
        .join("health-tree/libexec/health")
        .to_string_lossy()
        .into_owned()
}

/// The poll with the instance loaded and the real health named, as a host
/// runs it: `rpoll` of the shell.
fn rpoll(w: &World, args: &str) -> Run {
    w.sh(&format!(
        ". \"{}/lib/config.sh\" && tehas_load && TEHAS_HEALTH_CMD=\"{}\" \"{}\" poll {args}",
        root().display(),
        health(w),
        w.dispatcher().display()
    ))
}

/// The dispatcher's lock, held by the test until the file is dropped.
fn hold_dispatch(w: &World) -> File {
    fs::create_dir_all(Home::new(&w.home).state_dir()).unwrap();
    let f = OpenOptions::new()
        .append(true)
        .create(true)
        .open(Home::new(&w.home).state(State::DispatchLock))
        .unwrap();
    f.try_lock().unwrap();
    f
}

fn exists(w: &World, s: State) -> bool {
    Home::new(&w.home).state(s).exists()
}

fn now() -> i64 {
    tehas_core::time::now()
}

#[test]
fn a_poll_that_finds_the_lock_held_changes_nothing() {
    let w = world();
    let lock = hold_dispatch(&w);
    let r = rpoll(&w, "");
    drop(lock);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.gh(), "");
    assert!(!exists(&w, State::DispatchTaken));
}

#[test]
fn a_lock_held_for_longer_than_half_an_hour_is_said_once() {
    let w = world();
    w.home_file(
        Home::new(&w.home).state(State::DispatchTaken),
        &format!("{}\n", now() - 4000),
    );
    let lock = hold_dispatch(&w);
    let r = rpoll(&w, "");
    has(&r.out, "WARN: the dispatcher's lock has been held since");
    let r = rpoll(&w, "");
    drop(lock);
    lacks(&r.out, "WARN: the dispatcher's lock");
}

#[test]
fn a_store_that_is_not_installed_or_records_of_an_older_tehas_end_the_poll_with_78() {
    let w = world();
    fs::remove_file(w.home.join("libexec/store")).unwrap();
    let r = rpoll(&w, "");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "ERROR: the state store is not installed (run install.sh)",
    );
    w.reset();
    w.home_file(Home::new(&w.home).cycle_note(7, "approved.json"), "");
    let r = rpoll(&w, "");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, &format!("ERROR: records of an older tehas at {}/state/cycles/7.approved.json; this release does not import them: move them out of state/", w.home.display()));
    fs::remove_file(Home::new(&w.home).cycle_note(7, "approved.json")).unwrap();
}

#[test]
fn a_planning_bound_the_poll_cannot_read_ends_it_with_78_before_the_lock_and_any_call() {
    // A poll started with no load reads both bounds itself; the load refuses
    // the same words first (test/config_test.sh).
    let w = world();
    let _ = fs::remove_file(Home::new(&w.home).state(State::DispatchTaken));
    let loaded = |var: &str| {
        w.sh(&format!(
            ". \"{}/lib/config.sh\" && tehas_load >/dev/null 2>&1; TEHAS_HEALTH_CMD=\"{}\" {var} \"{}\" poll",
            root().display(),
            health(&w),
            w.dispatcher().display()
        ))
    };
    let r = loaded("TEHAS_PLAN_MAX_TURNS=two");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "ERROR: TEHAS_PLAN_MAX_TURNS is not valid: expected a positive whole number",
    );
    assert_eq!(w.gh(), "");
    assert!(!exists(&w, State::DispatchTaken));
    let r = loaded("TEHAS_PLAN_TIMEOUT=7201");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "ERROR: TEHAS_PLAN_TIMEOUT (7201) is more than 7200");
    assert_eq!(w.gh(), "");
}

#[test]
fn a_poll_takes_the_ask_for_it_and_a_dry_run_leaves_it() {
    let w = world();
    w.fx("ready.json", "[]");
    w.home_file(Home::new(&w.home).state(State::DispatchAgain), "");
    rpoll(&w, "--dry-run");
    assert!(exists(&w, State::DispatchAgain));
    rpoll(&w, "");
    assert!(!exists(&w, State::DispatchAgain));
}

// A poll's runner keeps only a status and the words of its list from what
// gh printed (`why` of `core/src/forge.rs`), so the named 403 and the ones
// carrying limit headers can only be armed on the adapter's scripted
// answers: the cases are pinned there, beside `outcome_queue_read` in
// `github/src/tickets.rs` and on `list` in `github/tests/ticket.rs`.
