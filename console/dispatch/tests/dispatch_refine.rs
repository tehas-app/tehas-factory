//! A cycle parked as underspecified or too-large is refined once on its own
//! (rule 5a), and what a refine that files does to the original issue and the
//! filed one. The questions of the site answer from the ports' fake, served
//! as the operator's site; the cycle's record is the store's.

mod common;

use common::*;
use sha2::{Digest, Sha256};
use std::fs;
use tehas_core::label_pins::GRANTING;
use tehas_ports::fake::{BlueprintsOp, Op, TicketsOp};
use tehas_ports::{At, Mark, State};

const PLAN: &str = GRANTING[1];

/// An ended planning session of #7 on record, of `status`, its end at `end`
/// (t_plan_end).
fn plan_ended(w: &World, end: i64, status: &str) {
    let brief = w.t().join("plan-brief.md");
    fs::write(&brief, "# Faster search\n").unwrap();
    let brief = brief.to_string_lossy().into_owned();
    let begun = w.store_at(
        end - 60,
        &[
            "plan-begin",
            "7",
            "--by",
            "alice",
            "--label",
            PLAN,
            "--brief-file",
            &brief,
        ],
    );
    assert_eq!(begun.rc, 0, "{}", begun.out);
    let ended = w.store_at(end, &["plan-end", "7", "--turn", "1", "--outcome", status]);
    assert_eq!(ended.rc, 0, "{}", ended.out);
}

#[test]
fn an_issue_that_had_a_planning_session_before_is_not_refined() {
    // #7 is the parked cycle's issue: it needs a person, carries the
    // question mark, and holds the bot's park comment 4001 with its boxes
    // unticked. Its cycle ended parked at intent-park, underspecified, on
    // alice's approved start, and the store also holds an ended planning
    // session of its own that began before the park: the poll refines
    // nothing.
    let body = "Make it good.";
    let world = default_world().ticket(7, |t| {
        t.title("Faster search")
            .text(body)
            .mark(Mark::State(State::NeedsPerson))
            .mark(Mark::State(State::Question))
            .note(
                4001,
                "tehas-bot",
                At::new(tehas_core::time::now() - 60),
                &park_body(&[" ", " "]),
            )
    });
    let w = World::new("refine");
    let s = w.serve(world);
    let sum = format!("{:x}", Sha256::digest(body.as_bytes()));
    w.t_approve(7, "alice", "approved", 1_700_000_001, &["--body-sha", &sum]);
    w.t_started(7, None, &[]);
    let ended = w.sh(
        "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 --status parked \
         --cap intent-park --park-reason underspecified --parked",
    );
    assert_eq!(ended.rc, 0, "the store refused the end: {}", ended.out);
    w.t_park(7, "intent-park", "4001", &[]);
    plan_ended(&w, 1_700_000_100, "not-started");
    let r = w.poll();
    assert_eq!(w.plan_calls(), "");
    // The served poll refuses each pinned label it did not read, and one
    // refusal speaks the label tehas:refine without refining anything; a
    // refine of this issue would have opened a planning turn, and the
    // output carries no turn at all.
    lacks(&r.out, "plan_turn");
    // Nothing ran, and the park stood on the site as told: the park
    // question reached the poll through the record of the issue and the
    // comments of the site, and the poll wrote nothing.
    no_gh_ran(&w);
    assert!(
        s.calls(Op::Tickets(TicketsOp::History)) >= 1,
        "the poll never read the record of the issue: {:?}",
        s.asked()
    );
    assert!(
        s.calls(Op::Blueprints(BlueprintsOp::Comments)) >= 1,
        "the poll never read the comments of the site: {:?}",
        s.asked()
    );
    assert_eq!(
        s.writes(),
        [],
        "the poll wrote to the site: {:?}",
        s.asked()
    );
}
