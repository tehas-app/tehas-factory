//! `tehas-dispatch poll` (src/poll.rs), run as `tehasbot dispatch` runs it once
//! its settings are loaded. Its frame: the dispatcher's lock, the checks
//! before any call, what it publishes and the end of every poll that held
//! the lock. The answers of the site are the ports' fake, served as the
//! operator's site.

mod common;

use common::{has, lacks, no_pinned_tool_ran, root, Run, World};
use std::fs::{self, File, OpenOptions};
use tehas_core::home::{Home, State};

/// The world on the served fake, with the health a host runs built beside
/// it; `$dispatch` runs keep the fake one. Keep the returned stand alive
/// while the case runs its polls: it holds the served sockets.
fn world() -> (World, common::Stand) {
    let w = World::new("poll");
    w.real_health();
    w.env_always("TEHAS_HEALTH_CMD", "fake-health");
    let s = w.serve(common::default_world());
    (w, s)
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

/// Every program a world starts is given the tests' resolver, an address
/// that reads, and git a mail address, so none asks the machine's resolver
/// or reaches the network (tehas-app/tehas-factory#5771).
#[test]
fn every_run_of_a_world_names_the_tests_resolver_and_a_mail_address() {
    let w = World::new("poll-resolver");
    let name = tehas_adapter_api::names::TEST_RESOLVER;
    let r = w.sh(&format!(
        "printf '%s|%s' \"${{{name}-unset}}\" \"${{EMAIL-unset}}\""
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    let (resolver, email) = r.out.split_once('|').expect("two words");
    assert_eq!(resolver, tehas_core::testing::RESOLVER, "the run's {name}");
    assert!(resolver.parse::<std::net::IpAddr>().is_ok(), "{resolver}");
    assert_eq!(email, tehas_core::testing::EMAIL, "the run's EMAIL");
}

#[test]
fn a_poll_that_finds_the_lock_held_changes_nothing() {
    let (w, s) = world();
    let lock = hold_dispatch(&w);
    let r = rpoll(&w, "");
    drop(lock);
    assert_eq!(r.rc, 0, "{}", r.out);
    no_pinned_tool_ran(&w);
    assert!(!exists(&w, State::DispatchTaken));
    drop(s);
}

#[test]
fn a_lock_held_for_longer_than_half_an_hour_is_said_once() {
    let (w, s) = world();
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
    drop(s);
}

#[test]
fn a_store_that_is_not_installed_or_records_of_an_older_tehas_end_the_poll_with_78() {
    let (w, s) = world();
    fs::remove_file(w.home.join("libexec/store")).unwrap();
    let r = rpoll(&w, "");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "ERROR: the state store is not installed (run install.sh)",
    );
    drop(s);
    w.reset();
    // The reset restores the store binary and the plain settings, the
    // checkout's origin with the rest. As production is, the world stands
    // served again before the old record is planted: the guard of the
    // records ends the poll at 78.
    let plain = common::default_world();
    let origin = format!("https://example.test/{}.git", plain.project().as_str());
    let config = w.checkout().join(".git/config");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        text.replace(&origin, &w.upstream().display().to_string()),
    )
    .unwrap();
    let s = w.serve(plain);
    w.home_file(Home::new(&w.home).cycle_note(7, "approved.json"), "");
    let r = rpoll(&w, "");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, &format!("ERROR: records of an older tehas at {}/state/cycles/7.approved.json; this release does not import them: move them out of state/", w.home.display()));
    fs::remove_file(Home::new(&w.home).cycle_note(7, "approved.json")).unwrap();
    drop(s);
    // And without a site, with old records still in the way, the poll ends
    // at 78 and changes nothing: the guard of the records speaks before the
    // site is ever asked for, and the record it refused stands where it was.
    w.reset();
    w.home_file(Home::new(&w.home).cycle_note(7, "approved.json"), "");
    let r = rpoll(&w, "");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "ERROR: records of an older tehas");
    no_pinned_tool_ran(&w);
    assert_eq!(w.started(), "");
    assert!(Home::new(&w.home).cycle_note(7, "approved.json").exists());
    fs::remove_file(Home::new(&w.home).cycle_note(7, "approved.json")).unwrap();
}

#[test]
fn a_planning_bound_the_poll_cannot_read_ends_it_with_78_before_the_lock_and_any_call() {
    // A poll started with no load reads both bounds itself; the load refuses
    // the same words first (test/config_test.sh).
    let (w, s) = world();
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
    no_pinned_tool_ran(&w);
    assert!(!exists(&w, State::DispatchTaken));
    let r = loaded("TEHAS_PLAN_TIMEOUT=7201");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "ERROR: TEHAS_PLAN_TIMEOUT (7201) is more than 7200");
    no_pinned_tool_ran(&w);
    drop(s);
}

#[test]
fn a_poll_takes_the_ask_for_it_and_a_dry_run_leaves_it() {
    let (w, s) = world();
    w.home_file(Home::new(&w.home).state(State::DispatchAgain), "");
    rpoll(&w, "--dry-run");
    assert!(exists(&w, State::DispatchAgain));
    rpoll(&w, "");
    assert!(!exists(&w, State::DispatchAgain));
    drop(s);
}

// The named 403 and the ones carrying limit headers can only be armed on the
// adapter's scripted answers: the cases are pinned there, beside
// `outcome_queue_read` in `github/src/tickets.rs` and on `list` in
// `github/tests/ticket.rs`.
