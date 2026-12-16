//! The record of a cycle whose last GitHub step failed,
//! state/cycles/<issue>.end-failed.json: the step and whether the failure was
//! GitHub's. The poll that finishes it is console/dispatch/tests/dispatch_auto_finish.rs.

mod common;

use common::{has, lacks, said as said_of, site_of, World};
use serde_json::json;
use std::fs;
use tehas_cycle::end_failed::{self, Failure, Left};
use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op, TicketsOp};

/// A park whose handoff is pi-rukas's, which the host posts.
fn handoff(w: &World) {
    w.ended(
        "handoff",
        "develop",
        "feature/issue-7",
        "verify-timeout:develop",
    );
    w.entry(|e| {
        e["handoff"] = json!({"channel": "host",
            "body": "<!-- pi-rukas:handoff issue=7 cap=verify-timeout -->\nNot pushed."})
    });
}

#[test]
fn a_handoff_comment_that_failed_503_is_on_record_as_githubs() {
    let w = World::new("ef-503");
    handoff(&w);
    // The park's question and the comment in its place both fail 503, and
    // the read after each finds no comment.
    let site = site_of(&w);
    let t = w.report_through(
        &site,
        &Faulty::new(FakeSite::new(&site)).on(
            Op::Tickets(TicketsOp::Note),
            Fault::Server { applied: false },
        ),
    );
    // The question once, then the plain comment with the handoff, three
    // tries; none of them is on the issue.
    let notes = |ws: &[tehas_ports::Write]| {
        ws.iter()
            .filter(|w| matches!(w, tehas_ports::Write::TicketNote { .. }))
            .count()
    };
    assert_eq!(notes(&t.sent), 4);
    assert_eq!(notes(&t.applied), 0);
    has(
        &said_of(&t.sent),
        "note: <!-- pi-rukas:handoff issue=7 cap=verify-timeout:develop -->",
    );
    assert!(!t.written.handed_off);
    has(
        &w.report_log(),
        "WARN: the handoff of #7 reached no comment: it is only in the run log",
    );
    let failed = t.written.handoff_failed.expect("the handoff failed");
    // What tehas-cycle keeps of it: a failure of GitHub's at the handoff,
    // in the words of the site's answer.
    let Failure::Answered(answer) = &failed else {
        panic!("{failed:?}")
    };
    assert_eq!(answer.line(), "the site failed; it may have been sent");
    let result = fs::read_to_string(w.state().join("7.result.json")).unwrap();
    let left = Left {
        issue: 7,
        attempt: 1,
        result: Some(&result),
        progress: None,
        pr: false,
        handoff_failed: Some(&failed),
    };
    let r = end_failed::of(&left, 1).expect("on record");
    assert_eq!(
        json!([r.step, r.github, r.host, r.why, r.tries, r.stopped]),
        json!(["handoff", true, true, answer.line(), [], ""])
    );
}

#[test]
fn a_handoff_comment_that_may_have_been_posted_is_no_failed_end() {
    let w = World::new("ef-maybe");
    handoff(&w);
    // The question with the handoff fails 503 and no read tells whether
    // GitHub took it: it is not sent again, nor followed by the comment.
    let site = site_of(&w);
    let t = w.report_through(
        &site,
        &Faulty::new(FakeSite::new(&site))
            .on(
                Op::Tickets(TicketsOp::Note),
                Fault::Server { applied: false },
            )
            .on(Op::Blueprints(BlueprintsOp::Comments), Fault::Unreachable),
    );
    has(&w.report_log(), "WARN: a write on #7 may have been posted");
    has(
        &w.report_log(),
        "WARN: the handoff of #7 may not have reached a comment: the next poll reads it",
    );
    lacks(&w.report_log(), "reached no comment");
    assert!(!t.written.handed_off);
    assert!(t.written.handoff_maybe);
    assert!(t.written.handoff_failed.is_none());
    let result = fs::read_to_string(w.state().join("7.result.json")).unwrap();
    let left = Left {
        issue: 7,
        attempt: 1,
        result: Some(&result),
        progress: None,
        pr: false,
        handoff_failed: t.written.handoff_failed.as_ref(),
    };
    assert!(end_failed::of(&left, 1).is_none());
}
