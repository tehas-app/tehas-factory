//! The `tehas:pause` label grants nothing. The control issue is gone and
//! pause is the host flag alone; a `tehas:pause` a person left on an issue
//! holds no start and pauses no factory. The answers are the fixtures under
//! tests/fixtures/templates, as the labels live in the data and not here.

mod common;

use common::*;

#[test]
fn a_pause_label_on_a_ready_issue_starts_it_and_pauses_nothing() {
    let w = World::new("pl-grants-nothing");
    w.fx(
        "ready.json",
        include_str!("fixtures/templates/pause-ready.json"),
    );
    w.fx(
        "events-7.json",
        include_str!("fixtures/templates/pause-events.json"),
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    lacks(&r.out, "paused");
}

#[test]
fn a_pause_label_on_its_own_holds_nothing_back() {
    let w = World::new("pl-grants-nothing-alone");
    w.fx(
        "ready.json",
        include_str!("fixtures/templates/pause-only-ready.json"),
    );
    w.fx(
        "events-7.json",
        include_str!("fixtures/templates/pause-only-events.json"),
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    lacks(&r.out, "paused");
}
