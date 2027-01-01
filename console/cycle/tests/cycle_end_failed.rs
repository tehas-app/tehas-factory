//! The record of a cycle whose last step of the end failed,
//! state/cycles/<issue>.end-failed.json: the step and whose fault the
//! failure was, told by the typed answer. The poll that finishes it is
//! console/dispatch/tests/it/dispatch_auto_finish.rs.

mod common;

use common::{has, lacks, said as said_of, site_of, World};
use serde_json::json;
use std::fs;
use tehas_core::end_fault::EndFault;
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
    // What tehas-cycle keeps of it: the handoff failure as the site's
    // typed answer gave it, its own line beside it.
    let Failure::Answered(answer) = &failed;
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
    // The question with the handoff fails and no read tells whether the
    // site took it: it is not sent again, nor followed by the comment.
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
    has(&w.report_log(), "WARN: a write on #7 may have been made");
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

/// A cycle that stopped in commit-pr with no pull request, on `message`.
fn in_commit_pr(w: &World, message: &str) {
    w.ended(
        "handoff",
        "commit-pr",
        "feature/issue-7",
        "step-failed:commit-pr",
    );
    w.entry(|e| e["failure"] = json!({"kind": "tooling", "step": "commit-pr", "message": message}));
}

/// The record of #7's failed end, as the poll reads it.
fn record(w: &World) -> Option<EndFault> {
    tehas_core::end_fault::read(&w.home, 7)
}

/// The report of the cycle puts its failed step on record, in the fixed words
/// alone. The words are the container's: the host saw nothing fail, and no
/// side is blamed for them.
#[test]
fn a_push_or_a_pull_request_that_failed_is_on_record_at_the_end_of_its_cycle() {
    // What the site answered the request, as the runner's message carries it.
    let refused = "HTTP 422";
    let cases = [
        (
            "ef-push",
            "the push of feature/issue-7: fatal: unable to access: The requested URL returned error: 502".to_string(),
            json!([7, 1, "push", false, false, "returned error: 502", [], ""]),
            "#7: its push failed (returned error: 502): on record".to_string(),
        ),
        (
            "ef-pr",
            format!("the pull request was not opened: {refused}: Validation Failed"),
            json!([7, 1, "pr", false, false, refused, [], ""]),
            format!("#7: its pull request failed ({refused}): on record"),
        ),
    ];
    for (name, message, kept, line) in cases {
        let w = World::new(name);
        in_commit_pr(&w, &message);
        let r = w.run7();
        assert_eq!(r.rc, 0, "{}", r.out);
        let f = record(&w).expect("no record");
        assert_eq!(
            json!([f.issue, f.attempt, f.step, f.github, f.host, f.why, f.tries, f.stopped]),
            kept
        );
        has(&r.out, &line);
    }
}

#[test]
fn a_step_that_failed_for_anything_else_is_no_record_and_the_record_an_earlier_cycle_left_goes() {
    let w = World::new("ef-other");
    fs::create_dir_all(w.state()).unwrap();
    fs::write(
        w.state().join("7.end-failed.json"),
        r#"{"issue":7,"attempt":1,"step":"push","github":true,"why":"connection reset","at":1,"tries":[],"stopped":"","said":false}"#,
    )
    .unwrap();
    in_commit_pr(&w, "cargo test failed in other.rs");
    assert!(record(&w).is_some(), "the earlier record does not read");
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(record(&w).is_none());
    assert!(!w.state().join("7.end-failed.json").exists());
    lacks(&r.out, ": on record");
}
