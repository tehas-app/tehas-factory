//! What the slots and the room under the review cap reach in
//! live/dispatch.json. The issues awaiting merge answer from the ports'
//! fake, served as the operator's site.

use crate::common;

use common::{no_gh_ran, slot_lines, World};
use serde_json::{json, Value};
use tehas_ports::fake::{BoardOp, Op};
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
    let w = World::new("queue-room");
    let s = w.serve(world);
    let lines = slot_lines(&s.world, &w);
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(3, &words);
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
    // The awaiting figure came from a read of the open work: the site was
    // asked for the queue once over the poll that had room.
    let asked = s.calls(Op::Board(BoardOp::OpenWork));
    assert!(asked >= 1, "the free poll never read the open work");
    // The same site with the factory down to its one slot: the poll holds
    // on the cycle ceiling and never asks the site for the awaiting list.
    w.slots(1, &words);
    w.hold(5);
    w.poll();
    w.release();
    assert_eq!(room(&w), json!({"free": 0, "awaitRoom": null}));
    // Nothing ran. The full poll read the open work once more, as every
    // poll does, and still its room read as unknown: with no free slot
    // there is no figure to give.
    assert_eq!(
        s.calls(Op::Board(BoardOp::OpenWork)),
        asked + 1,
        "the full poll did not read the open work once more: {:?}",
        s.asked()
    );
    no_gh_ran(&w);
    drop(s);
}
