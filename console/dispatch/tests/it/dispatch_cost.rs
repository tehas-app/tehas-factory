//! Each poll records what it cost in the state store. The site answers
//! from the ports' fake, served as the operator's site: a poll of this law
//! runs no gh.

use crate::common;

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
    Home::new(&w.home).state(State::AdapterWrites)
}

fn paused(w: &World) {
    w.pause_flag(r#"{"by":"boss","at":"2026-10-15T10:00:00Z","reason":"waiting for the gate"}"#);
}

#[test]
fn a_poll_that_starts_no_cycle_says_0_starts_and_is_one_of_the_idle_polls() {
    let site = tehas_ports::fake::World::new();
    let (w, served) = served_world(&site, "cost", 1);
    paused(&w);
    w.poll();
    drop(served);
    assert_eq!(w.started(), "");
    assert_eq!(cost(&w)["last"]["starts"].as_u64(), Some(0));
    let hour = idle(&w, "3600");
    assert_eq!(hour["polls"].as_u64(), Some(1));
    assert_eq!(hour["writes"].as_u64(), Some(0), "{hour}");
    assert_eq!(idle(&w, "60")["polls"].as_u64(), Some(1));
    // A window of no seconds holds nothing, and a window that stops before
    // the poll ended holds nothing either.
    assert_eq!(idle(&w, "0")["polls"].as_u64(), Some(0));
    assert_eq!(idle_at(&w, 1, "3600")["polls"].as_u64(), Some(0));
}

/// The tidy at the poll's end is a program of its own, and the labels it
/// takes off are writes of the poll: the record holds them by kind, its
/// calls hold them too, and the line of `tehas status` says them. The log
/// an older tehas left, which nothing writes any more, counts for nothing.
#[test]
fn the_labels_the_tidy_takes_off_are_writes_of_the_poll() {
    use tehas_ports::{CloseReason, Mark, State as At};
    let mut site = tehas_ports::fake::World::new();
    for n in [19, 25, 27, 29] {
        site = site.ticket(n, |t| {
            t.closed(CloseReason::Done).mark(Mark::State(At::Question))
        });
    }
    let (w, served) = served_world(&site, "cost-tidy", 1);
    // The console's own tidy, beside the dispatcher as an install has it.
    let console = w.t().join("dispatch/libexec/console");
    if !console.exists() {
        std::os::unix::fs::symlink(w.console(), &console).unwrap();
    }
    w.env("TEHAS_TIDY_CMD", "");
    fs::write(log(&w), "").unwrap();
    paused(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.out.matches(": removed ").count(), 4, "{}", r.out);
    let cost = cost(&w);
    assert_eq!(cost["last"]["writes"].as_u64(), Some(4), "{cost}");
    assert_eq!(cost["last"]["kinds"]["label"].as_u64(), Some(4), "{cost}");
    assert!(cost["last"]["calls"].as_u64() >= Some(6), "{cost}");
    let line = cost["line"].as_str().unwrap();
    assert!(
        line.contains(" calls (4 writes); last hour 1 poll, "),
        "{line}"
    );
}
