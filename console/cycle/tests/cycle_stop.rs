//! A stop or a hangup while a cycle runs, and the calls to GitHub it makes
//! again when they are refused.

mod common;

use common::{count_lines, has, lacks, through, World};
use serde_json::{json, Value};
use tehas_ports::fake::{Fault, Faulty, Op, TicketsOp};
use tehas_ports::Refusal;

const PR9: &str = "https://github.com/acme/widget/pull/9";

fn pr9(w: &World) {
    w.fx("pr.txt", &format!("{PR9}\n"));
}

/// A handoff on feature/x with pull request #9 open.
fn handed_off(w: &mut World) {
    w.ended("handoff", "commit-pr", "feature/x", "");
    pr9(w);
}

/// The fake, refusing every mark taken off the issue.
fn refuse_unmark(f: tehas_ports::fake::FakeSite) -> Faulty<tehas_ports::fake::FakeSite> {
    Faulty::new(f).on(
        Op::Tickets(TicketsOp::Unmark),
        Fault::Refused(Refusal::Invalid),
    )
}

#[test]
fn a_label_change_that_github_refuses_once_is_made_again() {
    let (_, applied, sent) = through("st-label-once", handed_off, |f| refuse_unmark(f).times(1));
    assert_eq!(count_lines(&sent, "unmark State(Running)"), 2);
    has(&applied, "unmark State(Running)\nmark State(AwaitingMerge)");
    lacks(&applied, "could not be changed");
    has(&applied, "Pull request waiting for a human");
}

#[test]
fn after_three_refusals_it_gives_up_says_so_in_the_log_and_still_reports() {
    let (w, applied, sent) = through("st-label-three", handed_off, refuse_unmark);
    assert_eq!(count_lines(&sent, "unmark State(Running)"), 3);
    has(
        &w.report_log(),
        "WARN: label change on #7 failed: off State(Running), on State(AwaitingMerge)",
    );
    lacks(&sent, "mark State(AwaitingMerge)");
    has(&applied, "Pull request waiting for a human");
}

/// The kinds and states of the journal's open actions.
fn journal_open(w: &World) -> Value {
    let open = w.store_ok(&["journal-open"]);
    let rows: Vec<Value> = open["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| json!([a["kind"], a["state"]]))
        .collect();
    json!(rows)
}

/// The report's note on the issue, as `said` says it.
const NOTE: &str = "note: ";

/// The fake, its notes on the issue failing as `fault` says, `times` times.
fn notes_fail(
    fault: Fault,
    times: u32,
) -> impl Fn(tehas_ports::fake::FakeSite) -> Faulty<tehas_ports::fake::FakeSite> {
    move |f| {
        let site = Faulty::new(f).on(Op::Tickets(TicketsOp::Note), fault);
        if times > 0 {
            site.times(times)
        } else {
            site
        }
    }
}

#[test]
fn a_comment_github_answered_with_a_5xx_and_did_not_take_is_posted_again_after_the_read() {
    let (w, applied, sent) = through(
        "st-5xx-not-taken",
        handed_off,
        notes_fail(Fault::Server { applied: false }, 1),
    );
    assert_eq!(count_lines(&sent, NOTE), 2);
    assert_eq!(count_lines(&applied, NOTE), 1);
    // The row of the note that did not land is closed as not sent.
    assert_eq!(journal_open(&w), json!([]));
}

#[test]
fn a_comment_github_answered_with_a_5xx_and_took_is_not_posted_again() {
    let (w, applied, sent) = through(
        "st-5xx-taken",
        handed_off,
        notes_fail(Fault::Server { applied: true }, 1),
    );
    assert_eq!(count_lines(&sent, NOTE), 1);
    assert_eq!(count_lines(&applied, NOTE), 1);
    // Read back and settled: no row is left open.
    assert_eq!(journal_open(&w), json!([]));
}

#[test]
fn when_the_label_cannot_be_changed_the_comment_says_so() {
    let (_, applied, _) = through("st-label-said", handed_off, refuse_unmark);
    has(&applied, "Pull request waiting for a human: https://github.com/acme/widget/pull/9 The label of this issue could not be changed");
}

#[test]
fn and_a_comment_after_a_label_change_that_worked_does_not() {
    let w = World::new("st-label-fine");
    w.ended("handoff", "commit-pr", "feature/x", "");
    pr9(&w);
    let said = w.report_said();
    has(&said, "Pull request waiting for a human");
    lacks(&said, "could not be changed");
}

#[test]
fn the_question_label_is_tried_three_times() {
    // The park's own mark goes on; the question's does not.
    let (_, applied, sent) = through(
        "st-question",
        |_| {},
        |f| {
            Faulty::new(f)
                .on(
                    Op::Tickets(TicketsOp::Mark),
                    Fault::Refused(Refusal::Invalid),
                )
                .after(1)
        },
    );
    assert_eq!(count_lines(&sent, "mark State(Question)"), 3);
    has(&applied, "A reply to the choices above does nothing");
}
