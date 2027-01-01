//! Issue #2214: a planning turn whose issue was closed is dropped. The
//! issue answers from the ports' fake, served as the operator's site.

use crate::common;

use common::{has, lacks, plan_body, said_of, served_world, World};
use serde_json::json;
use std::fs;
use tehas_ports::{At, Mark, State};

/// A planning turn that ended and waits to be posted: the poll has one
/// thing to do, post that turn or drop it. The record is set pending here,
/// as a turn on a running or closed-out session is not scheduled for the
/// post.
fn turn_pending(w: &World) {
    w.t_plan(
        7,
        json!({"session": "abc-123", "turns": 1, "pending": true, "comment": null}),
    );
    // The outcome the turn handed back, where the post reads it.
    let record = w.record().to_string_lossy().into_owned();
    fs::copy(w.fx.join("plan-result.json"), format!("{record}.out")).unwrap();
    fs::write(format!("{record}.rc"), "0\n").unwrap();
    w.clear_calls();
}

/// The site's issue 7, open or closed, with `more` built on it.
fn issue7(
    closed: bool,
    more: impl FnOnce(tehas_ports::fake::TicketSpec) -> tehas_ports::fake::TicketSpec,
) -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    world.ticket(7, |t| {
        let t = t.title("Seven").text(common::WORDS);
        let t = if closed {
            t.closed(tehas_ports::CloseReason::NotPlanned)
        } else {
            t
        };
        more(t)
    })
}

#[test]
fn a_turn_that_ends_after_its_issue_was_closed_posts_nothing_and_its_session_ends() {
    let site = issue7(true, |t| t);
    let (w, served) = served_world(&site, "closed-issue", 1);
    turn_pending(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    // Nothing of the turn reached the site: no outcome, no boxes, no question label.
    assert_eq!(said_of(&site, 7), Vec::<String>::new(), "the turn posted");
    assert_eq!(w.marks(Some(7)), 0, "{:?}", w.writes_of(7));
    has(&r.out, "planning #7 dropped: the issue is closed");
    assert_eq!(w.rec_open(), "none");
}

#[test]
fn a_waiting_turn_of_a_closed_issue_is_dropped_with_no_line_of_its_own() {
    // The question of the first turn went out and the issue carries its
    // label: what remains is the write of the plan's boxes.
    let note = plan_body(" ", "x", " ", 1, "");
    let site = issue7(true, |t| {
        t.mark(Mark::State(State::Question))
            .note(4001, "tehas-bot", At::new(1), &note)
    });
    let (w, served) = served_world(&site, "closed-issue", 1);
    turn_pending(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        common::patched_of(&site, 7).is_empty(),
        "the site was edited"
    );
    has(&r.out, "planning #7 dropped: the issue is closed");
    assert_eq!(w.rec_open(), "none");
}

#[test]
fn a_turn_that_ends_while_its_issue_is_open_posts_as_before() {
    let site = issue7(false, |t| t);
    let (w, served) = served_world(&site, "closed-issue", 1);
    turn_pending(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    // The question went out as a note of the ports, its marker typed beside
    // the text: the box of turn 1 of #7's planning question.
    assert!(
        said_of(&site, 7)
            .iter()
            .any(|b| b.contains("tehas:question kind=plan issue=7 turn=1")),
        "{:?}",
        said_of(&site, 7)
    );
    lacks(&r.out, "dropped: the issue is closed");
}

/// A person who closes an issue may write a comment first. Read closed, the
/// issue runs no turn on it: its session ends.
#[test]
fn a_comment_on_a_closed_issue_whose_question_waited_runs_no_turn() {
    let question = plan_body(" ", " ", " ", 1, "");
    for closed in [true, false] {
        let site = issue7(closed, |t| {
            t.mark(Mark::State(State::Question))
                .note(4001, "tehas-bot", At::new(1), &question)
                .note(4002, "alice", At::new(2), "Withdrawn by alice: not needed.")
        });
        let (w, served) = served_world(&site, "closed-issue", 1);
        common::bot_by_login(&w);
        w.t_plan(
            7,
            json!({"turns": 1, "options": ["Adopt all", "Change some"], "comment": 4001}),
        );
        w.clear_calls();
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(w.plan_calls().is_empty(), closed, "{}", r.out);
        assert_eq!(w.rec_open() == "none", closed, "{}", r.out);
    }
}
