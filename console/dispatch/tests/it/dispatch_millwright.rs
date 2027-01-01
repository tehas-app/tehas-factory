//! The millwright's labels and its planning answers, through a real poll: the
//! approval records the store keeps, the answer a turn is given, the notes the
//! host reads of the site. The site answers from the ports' fake, served as
//! the operator's site; the millwright is the bot, so every note the host
//! writes is a comment of the millwright's account.

use crate::common;

use common::*;
use serde_json::json;
use tehas_core::label_pins::GRANTING;
use tehas_ports::{At, CommentId, Mark, State as PState};

const READY: &str = GRANTING[0];

/// The time of the park's question.
const AT: i64 = 1767225600;

/// The park question of #7, its clean-start box holding the tick `x`.
fn held_question() -> String {
    park_body(&["x", " "])
}

fn unticked() -> String {
    plan_body(" ", " ", " ", 1, "")
}

#[test]
fn a_held_tick_on_a_parked_cycle_s_question_starts_nothing_and_stays() {
    let body = held_question();
    let world = tehas_ports::fake::World::new()
        .named("acme/widget")
        .ticket(7, |t| {
            t.title("Seven")
                .text(common::WORDS)
                .mark(Mark::State(PState::Question))
                .mark(Mark::State(PState::NeedsPerson))
                .note(4001, "tehas-bot", At::new(AT), &body)
        });
    // alice saved the question, then the millwright did: the last save is the
    // bot's, made after another account saved it.
    let id = CommentId::new("4001");
    world.edit_comment_elsewhere(&id, &body, "alice");
    world.edit_comment_elsewhere(&id, &body, "tehas-bot");
    let (w, served) = served_world(&world, "millwright", 1);
    bot_by_login(&w);
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
    let r = w.poll();
    assert_eq!(w.calls("fake-start"), "", "{}", r.out);
    // Nothing was taken away: the question's text stands, no box was
    // unticked, and no label was put on or taken off.
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
    assert!(
        !w.writes_of(7)
            .iter()
            .any(|x| matches!(x, tehas_ports::Write::EditComment { .. })),
        "a comment was edited: {:?}",
        w.writes_of(7)
    );
    assert_eq!(w.marks(None), 0, "{:?}", world.wrote());
    drop(served);
}

// The millwright is the bot, so every note the host writes is a comment of the
// millwright's account. None starts with the answer marker, so none is a reply.
/// The site of one round: #7 asking its planning question of turn 1, its
/// boxes unticked, with the host's own note `note` posted after it.
fn plan_site(note: &str) -> tehas_ports::fake::World {
    let body = unticked();
    tehas_ports::fake::World::new()
        .named("acme/widget")
        .ticket(7, |t| {
            t.title("Seven")
                .text(common::WORDS)
                .mark(Mark::State(PState::Question))
                .mark(Mark::State(PState::NeedsPerson))
                .note(4001, "tehas-bot", At::new(AT), &body)
                .note(4010, "tehas-bot", At::new(AT + 60), note)
        })
}

#[test]
fn a_host_note_after_a_plan_question_is_no_millwright_reply_two_polls_post_nothing() {
    let (w, _first) = served_world(&plan_site("x"), "millwright-plan", 1);
    bot_by_login(&w);
    for note in [
        "The millwright's tick was not taken as an answer: it was unticked. A person answers this question.",
        "Tehas did not take the box ticked in this question as an answer: the millwright saved the comment after another account did.",
        format!("The label `{READY}` was removed: mallory is not an account that may authorise work.").as_str(),
    ] {
        let world = plan_site(note);
        let served = re_serve(&w, &world);
        w.t_plan(
            7,
            json!({"by": "alice", "turns": 1, "options": ["Adopt all", "Change some"],
                "comment": 4001, "answers": []}),
        );
        w.clear_calls();
        w.poll();
        let r = w.poll();
        drop(served);
        assert_eq!(w.plan_calls(), "", "{note}");
        assert_eq!(w.notes_any(), 0);
        lacks(&r.out, "the millwright's answer runs no turn");
    }
}
