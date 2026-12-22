//! A cycle on #9 that holds its lock and has gone quiet, as the sweep tests
//! make one, and what the store has of its episode.

use crate::common::*;

pub fn now() -> i64 {
    tehas_core::time::now()
}

#[track_caller]
fn must(w: &World, at: i64, args: &[&str], what: &str) {
    let r = w.store_at(at, args);
    assert_eq!(r.rc, 0, "the store did not take {what}: {}", r.out);
}

/// #9 was last heard from `age` seconds ago.
pub fn heard_at(w: &World, age: i64) {
    let at = now() - age;
    w.fs("heard-9", &format!("{at}\n"));
    must(
        w,
        at,
        &[
            "cycle-heartbeat",
            "9",
            "--running",
            "--status",
            "running",
            "--step",
            "develop",
        ],
        "the heartbeat of #9",
    );
}

/// A cycle on #9 heard from `age` seconds ago that took its lock `taken`
/// seconds ago, the lock held by the test.
pub fn quiet_cycle(w: &World, age: i64, taken: i64) {
    w.hold(9);
    must(
        w,
        now() - taken,
        &["cycle-start", "9", "--by-hand"],
        "the start of #9",
    );
    heard_at(w, age);
}

/// The stop command of a cycle is the stub fake-stop, running `body`.
pub fn stop_stub(w: &World, body: &str) {
    w.stub("fake-stop", body);
    w.env("TEHAS_CYCLE_STOP_CMD", "fake-stop");
}

/// The issues fake-stop was asked to stop, each followed by a space.
pub fn stops(w: &World) -> String {
    w.calls("fake-stop")
        .lines()
        .map(|l| format!("{l} "))
        .collect()
}
