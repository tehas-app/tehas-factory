//! A planning session as its laws start it: the site's asking issue, the
//! question and its replies, the record of a turn, and what the store and
//! the site then hold.

use super::{jq, plan_body, said_of, World};
use serde_json::{json, Value};
use tehas_ports::{At, Mark, State};

pub fn v(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// `filter` of #7's session on record, through jq.
pub fn rec_jq(w: &World, filter: &str) -> Value {
    v(&jq(filter, &w.rec().to_string()))
}

/// `filter` of what a read verb of the store answers, through jq.
pub fn row_jq(w: &World, args: &[&str], filter: &str) -> Value {
    v(&jq(filter, &w.row(args).to_string()))
}

/// The words of a note the served fake took on issue 7, markers beside them.
pub fn said(site: &tehas_ports::fake::World, text: &str) -> usize {
    said_of(site, 7).iter().filter(|b| b.contains(text)).count()
}

/// How many writes the site holds now: the mark for counting what a later
/// poll added.
pub fn writes(site: &tehas_ports::fake::World) -> usize {
    site.wrote().len()
}

/// A note the site holds: its id, its author, its time and its body.
pub type Note = (u64, String, i64, String);

/// The question comment of `turn`, unticked, with `extra` above its boxes,
/// and one reply of alice naming each word of `words` after it.
pub fn asked(turn: u64, extra: &str, words: &[&str]) -> Vec<Note> {
    let now = tehas_core::time::now();
    let mut v = vec![(
        4001u64,
        "tehas-bot".to_string(),
        now - 60,
        plan_body(" ", " ", " ", turn, extra),
    )];
    for (i, word) in words.iter().enumerate() {
        v.push((
            4002 + i as u64,
            "alice".to_string(),
            now - 30 + i as i64,
            word.to_string(),
        ));
    }
    v
}

/// Issue 7 as the site's asking issue: it carries the question mark, `notes`
/// are its comments, and its text is the brief's issue.
pub fn asking_world(notes: &[Note]) -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    site.ticket(7, |t| {
        let mut t = t
            .title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(State::Question));
        for (id, who, at, body) in notes {
            t = t.note(*id, who, At::new(*at), body);
        }
        t
    })
}

/// #7's open session after one turn, as `planning` left it.
pub fn planning_record() -> Value {
    json!({"session": "abc-123", "turns": 1, "options": ["Adopt all", "Change some"],
        "pending": false, "failed": false, "comment": 4001})
}
