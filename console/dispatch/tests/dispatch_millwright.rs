//! The millwright's labels and its planning answers, through a real poll: the
//! approval records the store keeps, the answer a turn is given, the notes the
//! host reads of the site. The site answers from the ports' fake, served as
//! the operator's site; the millwright is the bot, so every note the host
//! writes is a comment of the millwright's account.

mod common;

use common::*;
use serde_json::json;
use tehas_core::home::{Home, State};
use tehas_core::label_pins::GRANTING;
use tehas_ports::{Act, At, CommentId, Mark, State as PState};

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
                .text("Words.")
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
                .text("Words.")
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

/// One poll with TEHAS_MILLWRIGHT_EPICS on, over epic 5, that alice approved
/// and tehas took the label off, and its part 7, that carries the
/// millwright's `ready`. `epic` changes the epic. What started, what the poll
/// said, and the notes on the part.
fn epic_part(
    epic: fn(tehas_ports::fake::TicketSpec) -> tehas_ports::fake::TicketSpec,
) -> (String, String, Vec<String>) {
    let now = tehas_core::time::now();
    let site = default_world();
    let ready = Mark::Act(Act::Approve);
    site.board_id(&ready, READY_PIN);
    let on = |who: &str, at: i64| credited_mark(&site, ready.clone(), who, at, READY_PIN);
    let mut off = on("tehas-bot[bot]", now - 590);
    off.what = tehas_ports::Happened::Unmarked(ready.clone());
    let approved = on("alice", now - 600);
    let carried = on("mill[bot]", now - 100);
    let world = site.ticket(7, |t| {
        let t = t.title("Seven").text("Words.").author("alice");
        t.mark(ready.clone()).seeded(carried)
    });
    let part = world.key(7);
    let world = world.ticket(5, |t| {
        let t = t.title("Five").text("The epic.").part(part);
        epic(t.seeded(approved).seeded(off))
    });
    let (w, _served) = served_world(&world, "millwright-epic", 1);
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    let epics = [
        repo.as_str(),
        tree.as_str(),
        "TEHAS_MILLWRIGHT_APP=mill[bot]",
        "TEHAS_MILLWRIGHT_EPICS=on",
    ];
    w.slots(1, &epics);
    pins_saved(&w, &[(READY, READY_PIN)]);
    let ids = Home::new(&w.home).state(State::AccountIds);
    let mut kept = std::fs::read_to_string(&ids).unwrap();
    kept.push_str(&format!("mill[bot] {}\n", uid("mill[bot]")));
    std::fs::write(&ids, kept).unwrap();
    let r = w.poll();
    (w.started(), r.out, said_of(&world, 7))
}

#[test]
fn a_part_of_an_epic_a_person_approved_starts() {
    let (started, out, _) = epic_part(|t| t);
    assert_eq!(started, "7 ", "{out}");
}

/// A read of the epic that failed decides nothing: the part keeps the label
/// and waits, the log names both, and the part is told nothing.
#[test]
fn a_part_waits_with_its_label_on_while_its_epic_cannot_be_read() {
    let (started, out, said) = epic_part(|t| t.mark(Mark::Unknown));
    assert_eq!(started, "", "{out}");
    has(
        &out,
        &format!(
            "skip #7: {READY} from the millwright waits: its epic #5 could not be read this poll"
        ),
    );
    assert_eq!(said, Vec::<String>::new(), "{out}");
}

/// A closed epic was read, and it approves nothing: the label comes off.
#[test]
fn a_part_of_a_closed_epic_loses_the_millwright_s_label() {
    let (started, out, said) = epic_part(|t| t.closed(tehas_ports::CloseReason::Done));
    assert_eq!(started, "", "{out}");
    assert_eq!(said.len(), 1, "{said:?}");
}
