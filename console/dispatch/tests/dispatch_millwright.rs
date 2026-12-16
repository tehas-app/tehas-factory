//! The millwright's labels and its planning answers, through a real poll: the
//! approval records the store keeps, the answer a turn is given, the notes on
//! the issue. The decisions are the fixtures of fixer.json.

mod common;

use common::*;
use serde_json::{json, Value};
use std::fs;
use tehas_core::label_pins::GRANTING;

const READY: &str = GRANTING[0];

// --- The millwright ---------------------------------------------------------------

// --- The millwright's planning answers ---------------------------------------

/// Issue 7 has a planning question open in a session `by` started, with as
/// many turns as the last of `answers` on record names.
fn millwright_planning(w: &World, answers: Value, by: &str) {
    w.planning();
    w.slots(1, &[]);
    let turns = answers
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["turn"].as_u64())
        .chain([1])
        .max()
        .unwrap();
    w.t_plan(
        7,
        json!({"by": by, "turns": turns, "options": ["Adopt all", "Change some"],
            "comment": 4001, "answers": answers}),
    );
}

/// One comment by the millwright, as the comments after the question.
fn freply(body: &str, id: u64) -> Value {
    serde_json::from_str(&words::render(
        include_str!("fixtures/templates/freply.json"),
        &[
            ("@ID@", &id.to_string()),
            ("@BODY@", &json!(body).to_string()),
        ],
    ))
    .unwrap()
}

fn unticked() -> String {
    plan_body(" ", " ", " ", 1, "")
}

/// The question, comment 4001, as GitHub gives it, changed by `f`.
fn edit_question(w: &World, f: impl FnOnce(&mut Value)) {
    let mut v: Value =
        serde_json::from_str(&fs::read_to_string(w.fx.join("comments-7.json")).unwrap()).unwrap();
    f(&mut v["data"]["repository"]["issue"]["comments"]["nodes"][0]);
    w.fx_json("comments-7.json", &v);
}

/// alice saved the question, then the millwright did.
fn saved_after_alice(q: &mut Value) {
    q["userContentEdits"] = json!({"totalCount": 2, "nodes": [{"editor": {"login": "alice"}},
        {"editor": {"login": "tehas-bot"}}]});
}

#[test]
fn a_held_tick_on_a_parked_cycle_s_question_starts_nothing_and_stays() {
    let w = World::new("millwright");
    w.parked("failed", "alice");
    w.slots(1, &[]);
    w.comments(7, &park_body(&["x", " "]), "tehas-bot", json!([]));
    edit_question(&w, saved_after_alice);
    w.poll();
    assert_eq!(w.calls("fake-start"), "");
    lacks(&w.gh(), "api -X PATCH");
}

// The millwright is the bot, so every note the host writes is a comment of the
// millwright's account. None starts with the answer marker, so none is a reply.
#[test]
fn a_host_note_after_a_plan_question_is_no_millwright_reply_two_polls_post_nothing() {
    let w = World::new("millwright");
    for note in [
        "The millwright's tick was not taken as an answer: it was unticked. A person answers this question.",
        "Tehas did not take the box ticked in this question as an answer: the millwright saved the comment after another account did.",
        format!("The label `{READY}` was removed: mallory is not an account that may authorise work.").as_str(),
    ] {
        millwright_planning(&w, json!([]), "alice");
        w.comments(7, &unticked(), "", freply(note, 4010));
        w.clear_calls();
        w.poll();
        let r = w.poll();
        assert_eq!(w.plan_calls(), "", "{note}");
        assert_eq!(w.notes_any(), 0);
        lacks(&r.out, "the millwright's answer runs no turn");
    }
}
