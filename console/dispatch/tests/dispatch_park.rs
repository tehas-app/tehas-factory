//! The question on a parked issue: retry and leave it parked, as the poll
//! writes them to GitHub and the store. The decisions are fixtures in
//! tests/fixtures/park.json.

mod common;

use common::{lacks, park_body, World};
use serde_json::json;

/// The issues a cycle was started for, one per line.
fn started(w: &World) -> String {
    w.calls("fake-start").trim_end().to_string()
}

/// #7 parked with its question ticked by `editor`.
fn ticked(w: &World, boxes: &[&str], editor: &str) {
    w.parked("failed", "alice");
    w.comments(7, &park_body(boxes), editor, json!([]));
}

#[test]
fn a_retry_answered_by_the_bot_or_a_stranger_starts_nothing() {
    let w = World::new("park-stranger");
    for other in ["tehas-bot", "mallory"] {
        ticked(&w, &["x", " "], other);
        w.poll();
        assert_eq!(started(&w), "", "{other}");
        lacks(&w.gh(), "api -X PATCH");
    }
}

#[test]
fn the_issue_alone_answer_by_the_bot_or_a_stranger_starts_nothing() {
    let w = World::new("park-alone-stranger");
    for other in ["tehas-bot", "mallory"] {
        ticked(&w, &[" ", "x", " "], other);
        w.poll();
        assert_eq!(started(&w), "", "{other}");
        lacks(&w.gh(), "api -X PATCH");
    }
}

#[test]
fn both_retry_boxes_ticked_answer_nothing() {
    let w = World::new("park-both-retry");
    ticked(&w, &["x", "x"], "alice");
    w.poll();
    assert_eq!(started(&w), "");
    assert_eq!(w.notes_any(), 0);
    lacks(&w.gh(), "api -X PATCH");
}

#[test]
fn a_retry_tick_of_the_issue_alone_waits_while_every_slot_is_taken_and_the_tick_stays() {
    let w = World::new("park-alone-slots");
    ticked(&w, &[" ", "x", " "], "alice");
    w.hold(9);
    w.poll();
    assert_eq!(started(&w), "");
    lacks(&w.gh(), "issue edit");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.park_q(7), "4001");
    w.release();
}

#[test]
fn a_dry_run_of_leave_it_parked_changes_nothing() {
    let w = World::new("park-leave-dry");
    ticked(&w, &[" ", " ", "x"], "alice");
    w.dispatch(&["--dry-run"]);
    lacks(&w.gh(), "issue edit");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.park_q(7), "4001");
}
