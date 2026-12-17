//! Each poll records what it cost in the state store. The site answers
//! from the ports' fake, served as the operator's site: a poll of this law
//! runs no gh.

mod common;

use common::{served_world, World};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use tehas_core::home::{Home, State};

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// What the last poll recorded, as poll-show answers now.
fn cost(w: &World) -> Value {
    let r = w.store_at(now(), &["poll-show"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    serde_json::from_str(&r.out).unwrap()
}

/// The idle polls of the last `since` seconds, as the health check reads
/// them, at `at`.
fn idle_at(w: &World, at: i64, since: &str) -> Value {
    let r = w.store_at(at, &["poll-idle", "--since", since]);
    assert_eq!(r.rc, 0, "{}", r.out);
    serde_json::from_str(&r.out).unwrap()
}

fn idle(w: &World, since: &str) -> Value {
    idle_at(w, now(), since)
}

fn log(w: &World) -> PathBuf {
    Home::new(&w.home).state(State::GithubWrites)
}

fn paused(w: &World) {
    w.pause_flag(r#"{"by":"boss","at":"2026-10-15T10:00:00Z","reason":"waiting for the gate"}"#);
}

#[test]
fn a_poll_that_starts_no_cycle_says_0_starts_and_is_one_of_the_idle_polls() {
    let site = tehas_ports::fake::World::new();
    let (w, served) = served_world(&site, "cost", 1);
    // No write log: the host has no GitHub App, so the idle polls have no
    // writes.
    let _ = fs::remove_file(log(&w));
    paused(&w);
    w.poll();
    drop(served);
    assert_eq!(w.started(), "");
    assert_eq!(cost(&w)["last"]["starts"].as_u64(), Some(0));
    // No write figure with no write log: the figure is left out rather than
    // said as 0.
    let hour = idle(&w, "3600");
    assert_eq!(hour["polls"].as_u64(), Some(1));
    assert!(hour.get("writes").is_none(), "{hour}");
    assert_eq!(idle(&w, "60")["polls"].as_u64(), Some(1));
    // A window of no seconds holds nothing, and a window that stops before
    // the poll ended holds nothing either.
    assert_eq!(idle(&w, "0")["polls"].as_u64(), Some(0));
    assert_eq!(idle_at(&w, 1, "3600")["polls"].as_u64(), Some(0));
}
