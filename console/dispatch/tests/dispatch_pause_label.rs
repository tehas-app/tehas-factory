//! The `tehas:pause` label grants nothing. The control issue is gone and
//! pause is the host flag alone; a `tehas:pause` a person left on an issue
//! holds no start and pauses no factory.

mod common;

use common::*;
use serde_json::json;

#[test]
fn a_pause_label_on_a_ready_issue_starts_it_and_pauses_nothing() {
    let w = World::new("pl-grants-nothing");
    w.fx_json(
        "ready.json",
        &json!([{"number": 7,
            "labels": [{"name": READY_MARK}, {"name": "tehas:pause"}]}]),
    );
    w.fx_json(
        "events-7.json",
        &json!([
            {"event": "labeled", "label": {"name": READY_MARK}, "actor": {"login": "alice"}},
            {"event": "labeled", "label": {"name": "tehas:pause"}, "actor": {"login": "alice"}},
        ]),
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    lacks(&r.out, "paused");
}

#[test]
fn a_pause_label_on_its_own_holds_nothing_back() {
    let w = World::new("pl-grants-nothing-alone");
    w.fx_json(
        "ready.json",
        &json!([{"number": 7, "labels": [{"name": "tehas:pause"}]}]),
    );
    w.fx_json(
        "events-7.json",
        &json!([{"event": "labeled", "label": {"name": "tehas:pause"},
            "actor": {"login": "alice"}}]),
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    lacks(&r.out, "paused");
}
