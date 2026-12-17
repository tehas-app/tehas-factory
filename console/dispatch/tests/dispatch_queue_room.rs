//! What the slots and the room under the review cap reach in
//! live/dispatch.json. The issues awaiting merge answer from the ports'
//! fake, served as the operator's site.

mod common;

use common::{served_world, slot_lines, World};
use serde_json::{json, Value};
use tehas_ports::{Mark, State};

/// The two figures of live/dispatch.json this file reads.
fn room(w: &World) -> Value {
    let d = w.dispatch_state();
    json!({"free": d["free"], "awaitRoom": d["awaitRoom"]})
}

#[test]
fn the_slots_and_the_room_under_the_review_cap_reach_live_dispatch_json() {
    let world = tehas_ports::fake::World::new()
        // #5 is the held cycle's issue: an issue the poll cannot read may
        // await merge, so it must answer as the running cycle it is.
        .ticket(5, |t| t.title("Five").mark(Mark::State(State::Running)))
        .ticket(20, |t| {
            t.title("Twenty").mark(Mark::State(State::AwaitingMerge))
        })
        .ticket(21, |t| {
            t.title("Twenty-one")
                .mark(Mark::State(State::AwaitingMerge))
        });
    let (w, served) = served_world(&world, "queue-room", 3);
    let lines = slot_lines(&world, &w);
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.hold(5);
    let r = w.poll();
    w.release();
    assert_eq!(
        room(&w),
        json!({"free": 2, "awaitRoom": 2}),
        "{}\n{}",
        r.out,
        w.dispatch_state()
    );
    // The same site with the factory down to its one slot: the poll holds
    // on the cycle ceiling and never asks the site for the awaiting list.
    w.slots(1, &words);
    w.hold(5);
    w.poll();
    w.release();
    assert_eq!(room(&w), json!({"free": 0, "awaitRoom": null}));
    drop(served);
}
