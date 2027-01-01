//! The question on a parked issue: retry and leave it parked, as the poll
//! writes them to the site and the store. The decisions are fixtures in
//! tests/fixtures/park.json; the answers of the site are the ports' fake,
//! served as the operator's site.
//!
//! A ticked box is served as it reads after #2782: the question comment
//! with no box ticked, and the reply of the account naming the choice it
//! ticked, as `common::replies::as_reply` turns one into the other.

use crate::common;

use common::{park_body, World};
use tehas_ports::fake;
use tehas_ports::{At, Mark, State};

/// The issues a cycle was started for, one per line.
fn started(w: &World) -> String {
    w.calls("fake-start").trim_end().to_string()
}

fn now() -> i64 {
    tehas_core::time::now()
}

/// The words of the reply that answers the one box of `boxes` that is
/// ticked: the choice `as_reply` names at the place it ticked.
fn tick_words(boxes: &[&str]) -> &'static str {
    let i = boxes.iter().position(|b| *b == "x").unwrap_or(0);
    if i == 0 {
        "retry"
    } else if i + 1 == boxes.len() {
        "park"
    } else {
        "retry-text"
    }
}

/// #7 parked, its question answered by `editor`: the world `ticked` handed
/// the stub, seeded on the fake. A question with exactly one tick is
/// served unticked, its choice named by the reply of `editor`; a question
/// with more than one tick is served as it is, since it answers nothing.
fn park_world(boxes: &[&str], editor: &str) -> fake::World {
    let world = common::default_world();
    let ticks = boxes.iter().filter(|b| **b == "x").count();
    let question = if ticks == 1 {
        park_body(&vec![" "; boxes.len()])
    } else {
        park_body(boxes)
    };
    world.ticket(7, |t| {
        let t = t
            .title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(4001, "tehas-bot", At::new(now() - 60), &question);
        if ticks == 1 {
            t.note(4002, editor, At::new(now() - 30), tick_words(boxes))
        } else {
            t
        }
    })
}

/// #7 stopped on record: its last cycle, on alice's approval, ended parked
/// with its question 4001 asked. The store half of what `ticked` made.
fn record_park(w: &World) {
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
}

/// The usual host: served over the fake, the bot known by its login alone,
/// the plan pin saved. The stand holds the served sockets: keep it while
/// the case polls.
fn host(world: &fake::World, name: &str) -> (World, common::Stand) {
    let w = World::new(name);
    common::bot_by_login(&w);
    common::pins_saved(&w, &[(common::PLAN_MARK, common::PLAN_PIN)]);
    let s = w.serve(world.clone());
    (w, s)
}

#[test]
fn a_retry_answered_by_the_bot_or_a_stranger_starts_nothing() {
    for other in ["tehas-bot", "mallory"] {
        let world = park_world(&["x", " "], other);
        let (w, s) = host(&world, "park-stranger");
        record_park(&w);
        w.poll();
        assert_eq!(started(&w), "", "{other}");
        // Nothing was written: not the tick off, not the question edit.
        assert_eq!(s.writes(), [], "{other}: {:?}", s.asked());
    }
}

#[test]
fn the_issue_alone_answer_by_the_bot_or_a_stranger_starts_nothing() {
    for other in ["tehas-bot", "mallory"] {
        let world = park_world(&[" ", "x", " "], other);
        let (w, s) = host(&world, "park-alone-stranger");
        record_park(&w);
        w.poll();
        assert_eq!(started(&w), "", "{other}");
        assert_eq!(s.writes(), [], "{other}: {:?}", s.asked());
    }
}

#[test]
fn both_retry_boxes_ticked_answer_nothing() {
    let world = park_world(&["x", "x"], "alice");
    let (w, s) = host(&world, "park-both-retry");
    record_park(&w);
    w.poll();
    assert_eq!(started(&w), "");
    assert_eq!(w.notes_any(), 0);
    assert_eq!(s.writes(), [], "{:?}", s.asked());
}

#[test]
fn a_retry_tick_of_the_issue_alone_waits_while_every_slot_is_taken_and_the_tick_stays() {
    let world = park_world(&[" ", "x", " "], "alice");
    let (w, s) = host(&world, "park-alone-slots");
    record_park(&w);
    w.hold(9);
    w.poll();
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.park_q(7), "4001");
    assert_eq!(s.writes_on(7), [], "{:?}", s.writes());
    w.release();
}

#[test]
fn a_dry_run_of_leave_it_parked_changes_nothing() {
    let world = park_world(&[" ", " ", "x"], "alice");
    let (w, s) = host(&world, "park-leave-dry");
    record_park(&w);
    w.dispatch(&["--dry-run"]);
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.park_q(7), "4001");
    assert_eq!(s.writes(), [], "{:?}", s.asked());
}
