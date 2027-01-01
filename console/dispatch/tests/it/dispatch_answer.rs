//! An answer `tehas answer` gave (#2782): the poll acts on it as on the box
//! of the same choice ticked by its account, and takes away one it cannot
//! take. The answers are given through the real store, as the command gives
//! them; the site answers from the ports' fake, served as the operator's
//! site. A person's lift of a gate's hold is spent where an answer is, and is
//! tried here on the same stops.

use crate::common;

use common::{
    add_account, bot_by_login, credited_mark, has, jq, lacks, park_body, patched_of, pins_saved,
    plan_body, said_of, served_world, PLAN_PIN, READY_PIN,
};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use tehas_ports::{AccountKind, At, Mark, Standing, State, Write};

/// The time of the fixture's question, and of a reply one hour after it.
const AT: i64 = 1767225600;

/// The issues a cycle was started for, one per line.
fn started(w: &common::World) -> String {
    w.calls("fake-start").trim_end().to_string()
}

/// #7 answered through the store, for `by`.
fn answered(w: &common::World, by: &str, choice: &[&str]) {
    let mut args = vec!["answer-record", "7", "--by", by, "--choice"];
    args.extend(choice);
    w.store_ok(&args);
}

/// The choice of the answer on record of #7's question 4001, or "none".
fn waiting(w: &common::World) -> String {
    match &w.row(&["question-known", "7", "--id", "4001"])["answer"]["choice"] {
        serde_json::Value::String(c) => c.clone(),
        _ => "none".into(),
    }
}

/// Where the planning turns of #7 keep what they carry: named after the
/// site's own project.
fn keep(w: &common::World, world: &tehas_ports::fake::World) -> PathBuf {
    let slug = world
        .project()
        .as_str()
        .rsplit('/')
        .next()
        .unwrap()
        .to_string();
    w.home.join(format!("work/{slug}-plan-7.keep"))
}

/// What the planning turn was given.
fn turn_text(w: &common::World, world: &tehas_ports::fake::World) -> String {
    fs::read_to_string(keep(w, world).join("answer.md"))
        .unwrap_or_default()
        .trim_end_matches('\n')
        .to_string()
}

/// Whether a note the served fake took on #7 contains `text`.
fn said(world: &tehas_ports::fake::World, text: &str) {
    assert!(
        said_of(world, 7).iter().any(|b| b.contains(text)),
        "{text:?} is not in: {:?}",
        said_of(world, 7)
    );
}

/// Nothing of #7 was edited: neither its own text nor a comment, so no
/// box of the question was unticked.
fn unedited(w: &common::World, world: &tehas_ports::fake::World) {
    assert!(patched_of(world, 7).is_empty(), "the issue text was edited");
    assert!(
        !w.writes_of(7)
            .iter()
            .any(|x| matches!(x, Write::EditComment { .. })),
        "a comment was edited: {:?}",
        w.writes_of(7)
    );
}

/// The site: #7 stopped, its park question 4001 asked with no box ticked.
/// `tick`, when given, is the reply of `who` naming the choice `words` at
/// the time the tick was saved.
fn park_site(tick: Option<(&str, &str, i64)>) -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    world.ticket(7, |t| {
        let t = t
            .title("Seven")
            .text(common::WORDS)
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(4001, "tehas-bot", At::new(AT), &park_body(&[" ", " "]));
        match tick {
            Some((who, words, at)) => t.note(4002, who, At::new(at), words),
            None => t,
        }
    })
}

/// The same, the issue no longer stopped: the asking list holds it, but the
/// site leaves off the attention mark, as the asking list of before held it
/// with no labels.
fn park_site_unasked() -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    world.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(Mark::State(State::Question))
            .note(4001, "tehas-bot", At::new(AT), &park_body(&[" ", " "]))
    })
}

/// #7 stopped on record: its last cycle, on alice's approval, ended parked
/// with its question 4001 asked.
fn stopped(w: &common::World) {
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
}

/// The site: #7 asking its planning question of turn 1, its boxes unticked.
fn plan_site() -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    world.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(Mark::State(State::Question))
            .note(
                4001,
                "tehas-bot",
                At::new(AT),
                &plan_body(" ", " ", " ", 1, ""),
            )
    })
}

/// #7's planning session open on record, its turn 1 asked as comment 4001.
fn planning(w: &common::World) {
    w.t_plan(
        7,
        json!({"session": "abc-123", "turns": 1, "options": ["Adopt all", "Change some"],
            "pending": false, "failed": false, "comment": 4001}),
    );
}

/// The usual host: served over the fake, the bot known by its login alone,
/// the plan pin saved.
fn host(
    world: &tehas_ports::fake::World,
    name: &str,
) -> (common::World, tehas_adapter_api::serve::Served) {
    let (w, served) = served_world(world, name, 1);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    (w, served)
}

/// The usual host, with `more` instance lines after the served ones: the
/// same settings `served_world` wrote, with the extras last, as the
/// approval laws write them.
fn host_more(
    world: &tehas_ports::fake::World,
    name: &str,
    more: &[&str],
) -> (common::World, tehas_adapter_api::serve::Served) {
    let (w, served) = host(world, name);
    let repo = world.project().as_str().to_string();
    let mut lines = vec![
        format!("TEHAS_REPO={repo}"),
        format!("TEHAS_WORK_REPO={}", w.checkout().display()),
    ];
    lines.extend(more.iter().map(|l| l.to_string()));
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(1, &refs);
    (w, served)
}

/// The site of a stopped #7 whose talk holds three authors besides the
/// bot's question: a writer, a reader, and one the site knows no account
/// of. Their words stand before the question's time, so each is of the
/// tick's window.
fn park_site_writers() -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    world.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(4001, "tehas-bot", At::new(AT), &park_body(&[" ", " "]))
            .note(4002, "alice", At::new(AT - 600), "write words")
            .note(4003, "bob", At::new(AT - 540), "read words")
            .note(4004, "carol", At::new(AT - 480), "unread words")
    })
}

#[test]
fn an_answered_retry_starts_a_cycle_as_a_tick_does_and_counts_once() {
    let world = park_site(None);
    let (w, served) = host(&world, "answer-retry");
    stopped(&w);
    answered(&w, "alice", &["retry"]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7");
    has(&r.out, "start #7 (retry answered by alice)");
    said(&world, "authorized by @alice's answer");
    // No box was ticked, so none is unticked.
    unedited(&w, &world);
    // The start is the retry of the question, by the account of the answer:
    // the approval the start rests on, read from the store.
    let cur = w.row(&["approval-current", "7"]);
    let held = if cur["approval"].is_null() {
        &cur["current"]
    } else {
        &cur["approval"]
    };
    assert_eq!(
        jq("[.by, .how, .comment_id]", &held.to_string()),
        r#"["alice","answer",4001]"#
    );
    assert_eq!(w.park_q(7), "none");
    w.clear_calls();
    w.poll();
    assert_eq!(started(&w), "");
    common::no_pinned_tool_ran(&w);
}

#[test]
fn an_answer_to_leave_it_parked_answers_the_question_and_starts_nothing() {
    let world = park_site(None);
    let (w, served) = host(&world, "answer-park");
    stopped(&w);
    answered(&w, "alice", &["park"]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "");
    assert_eq!(w.park_q(7), "none");
    assert_eq!(
        w.row(&["question-known", "7", "--id", "4001"])["answered"],
        true
    );
    common::no_pinned_tool_ran(&w);
}

#[test]
fn a_dry_run_says_what_the_answer_would_do_and_keeps_it() {
    let world = park_site(None);
    let (w, served) = host(&world, "answer-dry");
    stopped(&w);
    answered(&w, "alice", &["retry"]);
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    has(&r.out, "would run a cycle for #7 (retry answered by alice)");
    assert_eq!(started(&w), "");
    assert_eq!(waiting(&w), "retry");
    common::no_pinned_tool_ran(&w);
}

#[test]
fn a_retry_the_stop_does_not_offer_is_taken_away_and_said() {
    // The stop of before #1492 offers one retry, with the comments.
    let world = park_site(None);
    let (w, served) = host(&world, "answer-unoffered");
    stopped(&w);
    answered(&w, "alice", &["retry-text"]);
    let r = w.poll();
    drop(served);
    assert_eq!(started(&w), "");
    has(
        &r.out,
        "skip #7: the answer of alice asks to retry with the issue text only, which its question does not offer",
    );
    said(&world, "The answer given for this question was not taken");
    assert_eq!(waiting(&w), "none");
    assert_eq!(w.park_q(7), "4001");
    common::no_pinned_tool_ran(&w);
}

#[test]
fn an_answer_for_an_account_that_may_not_authorise_work_starts_nothing() {
    let world = park_site(None);
    let (w, served) = host(&world, "answer-stranger");
    stopped(&w);
    // The command refuses such an account; one on record is refused again.
    answered(&w, "mallory", &["retry"]);
    let r = w.poll();
    drop(served);
    assert_eq!(started(&w), "");
    has(
        &r.out,
        "the account may not authorise work for this factory",
    );
    assert_eq!(waiting(&w), "none");
    common::no_pinned_tool_ran(&w);
}

/// The write question of an answered retry decides who counts
/// (tehas-app/tehas-factory#5587): the writer rides the record, the
/// reader whose standing is read drops without a word, and the author
/// whose permission cannot be read is left out with the WARN that says
/// so. The three are asked as the shipped files give the dispatcher:
/// over the served site, by the accounts of the served world.
#[test]
fn an_answered_retry_keeps_the_writer_and_leaves_out_the_reader_and_the_unread() {
    let world = park_site_writers();
    add_account(&world, "alice", AccountKind::Person, Standing::Write);
    add_account(&world, "bob", AccountKind::Person, Standing::Read);
    // carol stands with no account at all: her permission cannot be read.
    let (w, served) = host_more(
        &world,
        "answer-writers",
        &[r#"TEHAS_ALLOWED_LABELERS="alice bob carol""#],
    );
    stopped(&w);
    answered(&w, "alice", &["retry"]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7");
    // Only the writer's comment rides the retry: the reader's no and
    // the unread's failure both keep their authors out of the record.
    assert_eq!(
        w.approval("[.retry_context[].by]", 7),
        r#"["alice"]"#,
        "the writer alone is kept: the reader drops and the unread is left out"
    );
    // The unreadable author is said; the reader's no needs no word.
    let repo = world.project().as_str().to_string();
    has(
        &r.out,
        &format!(
            "the permission of carol on {repo} could not be read, so its comments are left out of the retry"
        ),
    );
    assert!(
        !r.out.contains("the permission of bob"),
        "a no of the write answer says nothing: {:?}",
        r.out
    );
    common::no_pinned_tool_ran(&w);
}

#[test]
fn an_answer_on_an_issue_no_longer_stopped_is_taken_away() {
    let world = park_site_unasked();
    let (w, served) = host(&world, "answer-not-parked");
    stopped(&w);
    answered(&w, "alice", &["retry"]);
    w.poll();
    drop(served);
    assert_eq!(started(&w), "");
    said(&world, "this issue is not parked, so nothing was started");
    assert_eq!(waiting(&w), "none");
    common::no_pinned_tool_ran(&w);
}

#[test]
fn an_answered_option_goes_to_the_planning_session_as_a_ticked_one() {
    let world = plan_site();
    let (w, served) = host(&world, "answer-option");
    planning(&w);
    answered(&w, "alice", &["option", "--option", "2"]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(turn_text(&w, &world), "The operator chose: Change some");
    assert_eq!(w.rec()["turns"], json!(2));
    common::no_pinned_tool_ran(&w);
}

#[test]
fn an_answered_end_ends_the_planning_session() {
    let world = plan_site();
    let (w, served) = host(&world, "answer-end");
    planning(&w);
    answered(&w, "alice", &["end"]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    said(&world, "Planning session ended by alice.");
    assert_eq!(w.rec_open(), "none");
    common::no_pinned_tool_ran(&w);
}

#[test]
fn an_answer_in_words_is_the_reply_the_turn_is_given() {
    let world = plan_site();
    let (w, served) = host(&world, "answer-text");
    planning(&w);
    let file = w.t().join("reply.md");
    fs::write(&file, "Split it in two.\n").unwrap();
    answered(
        &w,
        "alice",
        &["text", "--text-file", file.to_str().unwrap()],
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        turn_text(&w, &world),
        "The operator replied on the issue:\n\nSplit it in two."
    );
    common::no_pinned_tool_ran(&w);
}

#[test]
fn a_persons_tick_after_the_answer_stands_and_the_answer_goes() {
    // The tick of alice (01:00) is after the answer, given at 00:00.
    let world = park_site(Some(("alice", "retry", AT + 3600)));
    let (w, served) = host(&world, "answer-later-tick");
    stopped(&w);
    w.store_at(
        AT,
        &["answer-record", "7", "--by", "alice", "--choice", "park"],
    );
    let r = w.poll();
    drop(served);
    has(
        &r.out,
        "the answer of alice is no answer: alice answered the question after it",
    );
    assert_eq!(started(&w), "7");
    assert_eq!(waiting(&w), "none");
    common::no_pinned_tool_ran(&w);
}

#[test]
fn a_reply_before_the_answer_gives_way_to_it() {
    // The reply of alice (01:00) is before an answer given now.
    let world = park_site(Some(("alice", "park", AT + 3600)));
    let (w, served) = host(&world, "answer-earlier-tick");
    stopped(&w);
    answered(&w, "alice", &["retry"]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7");
    unedited(&w, &world);
    assert_eq!(waiting(&w), "none");
    common::no_pinned_tool_ran(&w);
}

#[test]
fn a_refused_answer_leaves_a_valid_reply_to_count() {
    // The reply of alice (01:00) stands before an answer given now; the
    // answer asks for a choice the stop does not offer.
    let world = park_site(Some(("alice", "retry", AT + 3600)));
    let (w, served) = host(&world, "answer-refused-tick");
    stopped(&w);
    answered(&w, "alice", &["retry-text"]);
    let r = w.poll();
    drop(served);
    has(&r.out, "which its question does not offer");
    assert_eq!(started(&w), "7");
    has(&r.out, "start #7 (retry answered by alice)");
    common::no_pinned_tool_ran(&w);
}

const HOLD: &str = "<!-- industry:hold by=alice -->\nHeld by alice: not yet.";
const RELEASE: &str = "alice released the hold.";
const TOP: &str = "alice moved this to the top of the queue.";

/// How a law of the presses goes on beside the notes.
#[derive(Clone, Copy, PartialEq)]
enum Beside {
    Nothing,
    /// `tehas answer` gives a retry now.
    Store,
    /// Alice puts the ready label on, 200 seconds after the question.
    Label,
    /// The same, on a text that changed since the stop.
    LabelAndText,
}

/// #7 stopped, with alice's `notes` on its question, each so many seconds
/// after it. What a poll started, and what it said.
fn pressed(notes: &[(i64, &str)], beside: Beside) -> (String, String) {
    let mut world = park_site(None).ticket(7, |t| {
        let mut id = 4001;
        notes.iter().fold(t, |t, (after, words)| {
            id += 1;
            t.note(id, "alice", At::new(AT + after), words)
        })
    });
    if matches!(beside, Beside::Label | Beside::LabelAndText) {
        let ready = Mark::Act(tehas_ports::Act::Approve);
        world.board_id(&ready, READY_PIN);
        let on = credited_mark(&world, ready.clone(), "alice", AT + 200, READY_PIN);
        world = world.ticket(7, |t| t.mark(ready).seeded(on));
    }
    if beside == Beside::LabelAndText {
        world = world.ticket(7, |t| t.text(&common::with_spec("Other words.")));
    }
    let (w, served) = host(&world, "answer-pressed");
    let words = tehas_core::label_pins::GRANTING;
    pins_saved(&w, &[(words[0], READY_PIN), (words[1], PLAN_PIN)]);
    stopped(&w);
    if beside == Beside::Store {
        answered(&w, "alice", &["retry"]);
    }
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{notes:?}: {}", r.out);
    (started(&w), r.out)
}

/// A Hold after the answer ends it until a new answer. In one second nobody
/// knows which came first.
#[test]
fn a_hold_after_an_answered_retry_ends_it_until_a_new_answer() {
    let not = "skip #7: the retry that alice answered is not started: ";
    let ended = format!("{not}alice put the issue on hold after it");
    let doubt = format!("{not}whether alice put the issue on hold before or after it");
    for (notes, line) in [
        (&[(60, "retry"), (120, HOLD)][..], Some(&ended)),
        (&[(60, "retry"), (120, HOLD), (180, TOP)], Some(&ended)),
        (&[(60, "retry"), (60, HOLD)], Some(&doubt)),
        (&[(60, "retry"), (120, HOLD), (180, "retry")], None),
    ] {
        let (ran, out) = pressed(notes, Beside::Nothing);
        assert_eq!(
            ran,
            if line.is_some() { "" } else { "7" },
            "{notes:?}: {out}"
        );
        if let Some(line) = line {
            assert_eq!(out.matches(line.as_str()).count(), 1, "{notes:?}: {out}");
        }
    }
    let later = tehas_core::time::now() - AT + 60;
    let (ran, out) = pressed(&[(later, HOLD)], Beside::Store);
    assert_eq!(ran, "", "{out}");
    has(&out, &ended);
}

/// On a host that a program manages any hold that counts ends the answer, by
/// whom it is: one with rights on the repository, and not a reader of it.
#[test]
fn another_account_s_hold_after_an_answered_retry_ends_it() {
    use tehas_ports::{AccountKind::Person, Standing};
    for (right, after, starts) in [
        (Standing::Write, 120, false),
        (Standing::Write, 30, true),
        (Standing::Read, 120, true),
    ] {
        let world = park_site(None).ticket(7, |t| {
            t.note(4002, "alice", At::new(AT + 60), "retry").note(
                4003,
                "dana",
                At::new(AT + after),
                HOLD,
            )
        });
        common::add_account(&world, "dana", Person, right);
        common::ready_known(&world);
        let (w, served) = host(&world, "answer-held");
        w.env_always("TEHAS_MANAGER_NAME", "industry");
        pins_saved(&w, &[(tehas_core::label_pins::GRANTING[0], READY_PIN)]);
        stopped(&w);
        let r = w.poll();
        drop(served);
        let want = if starts { "7" } else { "" };
        assert_eq!(started(&w), want, "{right:?} {after}: {}", r.out);
        let line = "is not started: a comment by 'dana' holds the issue since";
        assert_eq!(r.out.contains(line), !starts, "{right:?}: {}", r.out);
    }
}

/// The comment of a Release alone leaves the old answer ended. The ready
/// label that a Release puts on is a new approval, which goes the way of any:
/// held while the text is the one the cycle stopped on, and started once it
/// changed.
#[test]
fn a_release_after_the_hold_brings_no_old_answer_back() {
    let notes = [(60, "retry"), (120, HOLD), (180, RELEASE)];
    let (ran, out) = pressed(&notes, Beside::Nothing);
    assert_eq!(ran, "", "{out}");
    has(
        &out,
        "skip #7: the retry that alice answered is not started: ",
    );
    let (ran, out) = pressed(&notes, Beside::Label);
    assert_eq!(ran, "", "{out}");
    has(&out, "hold #7: its last cycle parked on failed");
    let (ran, out) = pressed(&notes, Beside::LabelAndText);
    assert_eq!(ran, "7", "{out}");
    lacks(&out, "start #7 (retry answered by");
}

/// Whoever answers after a Hold knows of it.
#[test]
fn a_hold_older_than_the_answered_retry_stops_nothing() {
    let (ran, out) = pressed(&[(60, HOLD), (120, "retry")], Beside::Nothing);
    assert_eq!(ran, "7", "{out}");
    let (ran, out) = pressed(&[(60, HOLD)], Beside::Store);
    assert_eq!(ran, "7", "{out}");
}

/// The other presses name no choice of a stop and end none, and no press is
/// an answer to it.
#[test]
fn a_release_or_a_move_to_the_top_changes_nothing_on_a_stopped_issue() {
    for press in [RELEASE, TOP] {
        let (ran, out) = pressed(&[(60, "retry"), (120, press)], Beside::Nothing);
        assert_eq!(ran, "7", "{press}: {out}");
    }
    for press in [HOLD, RELEASE, TOP] {
        let (ran, out) = pressed(&[(60, press)], Beside::Nothing);
        assert_eq!(ran, "", "{press}: {out}");
    }
}

/// #7 with a retry answered and #8 ready, on a host with the container `folder` of #7.
fn answered_beside_eight(
    name: &str,
    folder: &str,
) -> (common::World, tehas_adapter_api::serve::Served) {
    let world = common::eight_ready(&park_site(None));
    let (w, served) = host(&world, name);
    common::pin_ready(&w);
    stopped(&w);
    answered(&w, "alice", &["retry"]);
    common::docker_with(&w, &[("tehas-work-7", folder)]);
    (w, served)
}

/// The answer goes where the start went and nowhere else: an issue that waits for its
/// container keeps it, its place goes to the next, and it starts once the container is
/// gone. So with a container of another factory.
#[test]
fn an_answered_retry_that_waits_for_a_container_keeps_its_answer() {
    for folder in ["widget-7", "/other/work/widget-7"] {
        let (w, _served) = answered_beside_eight("answer-container", folder);
        fs::write(w.t().join("stays"), "").unwrap();
        let r = w.poll();
        assert_eq!(
            (started(&w).as_str(), waiting(&w).as_str()),
            ("8", "retry"),
            "{}",
            r.out
        );
        assert_eq!(w.park_q(7), "4001");
        fs::write(w.t().join("left"), "").unwrap();
        w.clear_calls();
        let r = w.poll();
        assert_eq!(
            (started(&w).as_str(), waiting(&w).as_str()),
            ("7", "none"),
            "{}",
            r.out
        );
    }
}

/// A gate that holds #7, by an answer of the store or by a comment, holds no other issue:
/// #8, which a person lifted, starts in the same poll, and the one place is filled once.
/// The answer stands, and starts #7 once when the gate lets it through.
#[test]
fn an_answered_retry_that_the_gate_holds_leaves_its_place_to_the_next() {
    let by_comment = Some(("alice", "retry", AT + 3600));
    for reply in [None, by_comment] {
        let world = common::eight_ready(&park_site(reply));
        let (w, _served) = host(&world, "answer-gate");
        common::pin_ready(&w);
        stopped(&w);
        if reply.is_none() {
            answered(&w, "alice", &["retry"]);
        }
        let kept = waiting(&w);
        common::gate_unasked(&w, &world);
        common::lifted(&w, 8);
        let r = w.poll();
        assert_eq!(
            (started(&w), waiting(&w), w.park_q(7)),
            ("8".to_string(), kept, "4001".to_string()),
            "{reply:?}: {}",
            r.out
        );
        let waits = "wait #7: the gate did not let its retry through, so nothing starts; the next poll looks again";
        has(&r.out, waits);
        let booked = tehas_core::plugin::gate::read_book_file(&w.home).0;
        assert_eq!(booked.issues(), [7], "{reply:?}: {}", r.out);
        common::lifted(&w, 7);
        for poll in 1..=3 {
            w.clear_calls();
            let r = w.poll();
            let starts = if poll == 1 { "7" } else { "" };
            assert_eq!(started(&w), starts, "{reply:?}, poll {poll}: {}", r.out);
        }
        assert_eq!(waiting(&w), "none", "{reply:?}");
    }
}

/// Docker is silent when the poll asks, or only when the start asks once more: each
/// costs that poll alone.
#[test]
fn an_answered_retry_outlasts_a_docker_that_is_silent_for_one_poll() {
    for late in [false, true] {
        let (w, _served) = answered_beside_eight("answer-silent", "widget-7");
        if late {
            fs::write(w.t().join("left"), "").unwrap();
            let docker = fs::read_to_string(w.t().join("bin/docker")).unwrap();
            let docker = docker.split_once('\n').unwrap().1.to_string();
            let once = "[ \"$1\" != ps ] || [ -e \"$T/was-late\" ] || { [ ! -e \"$T/looked\" ] || { : >\"$T/was-late\"; exit 1; }; : >\"$T/looked\"; }";
            w.stub(
                tehas_core::testing::DOCKER_BIN,
                &format!("{once}\n{docker}"),
            );
        } else {
            fs::write(w.t().join("silent"), "").unwrap();
        }
        let before = w.approval(".", 7);
        let r = w.poll();
        assert_eq!(
            (started(&w).as_str(), waiting(&w).as_str()),
            ("", "retry"),
            "{late}: {}",
            r.out
        );
        assert_eq!((w.park_q(7).as_str(), w.approval(".", 7)), ("4001", before));
        assert_eq!(w.marks(None), 0, "{late}: {}", r.out);
        let _ = fs::remove_file(w.t().join("silent"));
        let r = w.poll();
        assert_eq!(
            (started(&w).as_str(), waiting(&w).as_str()),
            ("7", "none"),
            "{late}: {}",
            r.out
        );
    }
}

/// So do the other things that hold a start behind the decision: here the sandbox image
/// that an update still owes.
#[test]
fn an_answered_retry_outlasts_an_update_that_owes_its_image() {
    let (w, _served) = answered_beside_eight("answer-owed-image", "widget-7");
    let owed = tehas_core::home::Home::new(&w.home).state(tehas_core::home::State::UpdatePending);
    fs::write(&owed, "sandbox\n").unwrap();
    let r = w.poll();
    assert_eq!(
        (started(&w).as_str(), waiting(&w).as_str()),
        ("", "retry"),
        "{}",
        r.out
    );
    fs::remove_file(&owed).unwrap();
    let r = w.poll();
    assert_eq!(
        (started(&w).as_str(), waiting(&w).as_str()),
        ("7", "none"),
        "{}",
        r.out
    );
}

/// #7 parked with a retry answered, on a site that answers its first claim with `fault`.
fn answered_on(
    name: &str,
    fault: Option<tehas_ports::fake::Fault>,
) -> (common::World, common::Stand) {
    use tehas_ports::fake::{Op, TicketsOp};
    let site = park_site(None);
    // The mark that is pinned is one of the site's.
    let _ = common::ready_credit(&site);
    common::ready_known(&site);
    let w = common::World::new(name);
    let s = w.serve_with(site, |f| match fault {
        Some(fault) => f.on(Op::Tickets(TicketsOp::Mark), fault).times(1),
        None => f,
    });
    bot_by_login(&w);
    w.env("TEHAS_BOT_LOGIN", "tehas-bot");
    common::pin_ready(&w);
    stopped(&w);
    answered(&w, "alice", &["retry"]);
    common::docker_with(&w, &[]);
    (w, s)
}

/// In front of the stand-in for docker: what its second list of containers does, which is
/// the one that the start itself asks for.
fn at_the_start(w: &common::World, does: &str) {
    let docker = fs::read_to_string(w.t().join("bin/docker")).unwrap();
    let docker = docker.split_once('\n').unwrap().1.to_string();
    let second = format!(
        "if [ \"$1\" = ps ] && [ ! -e \"$T/second\" ]; then if [ -e \"$T/first\" ]; then : >\"$T/second\"; {does}; else : >\"$T/first\"; fi; fi"
    );
    w.stub(
        tehas_core::testing::DOCKER_BIN,
        &format!("{second}\n{docker}"),
    );
}

/// The answers of the stand-in store and of docker as they were.
fn all_answer(w: &common::World) {
    for f in ["store-answers", "store-answers.n", "silent"] {
        let _ = fs::remove_file(w.t().join(f));
    }
    fs::write(w.t().join("left"), "").unwrap();
}

const BUSY: &str = "store: busy #7: the database is locked";

/// What stands in the way of a start of #7 behind the decision, and how it goes away.
struct Stop {
    what: &'static str,
    /// The site's answer to the first claim.
    claim: Option<tehas_ports::fake::Fault>,
    set: fn(&common::World, &common::Stand),
    clear: fn(&common::World),
}

/// A plugin with a gate, pinned and served here, whose record of the fetch is damaged:
/// it holds every start.
fn gate_shut(w: &common::World, s: &common::Stand) {
    common::gate_unasked(w, &s.world);
}

const SHUT: &str = "a gate that cannot be asked";

fn stops() -> Vec<Stop> {
    use tehas_core::home::{Home, State};
    use tehas_ports::fake::Fault;
    let stop = |what, set, clear| Stop {
        what,
        claim: None,
        set,
        clear,
    };
    let refused = |what, fault| Stop {
        what,
        claim: Some(fault),
        set: |_, _| {},
        clear: |_| {},
    };
    vec![
        stop(SHUT, gate_shut, |w| {
            fs::remove_file(w.home.join("plugins/guard/enablement.json")).unwrap()
        }),
        stop(
            "an image that an update owes",
            |w, _| fs::write(Home::new(&w.home).state(State::UpdatePending), "sandbox\n").unwrap(),
            |w| fs::remove_file(Home::new(&w.home).state(State::UpdatePending)).unwrap(),
        ),
        stop(
            "an image without the helper",
            |w, _| {
                w.env("PI_ENSEMBLE_IMAGE", "tehas-sandbox:test");
                w.fs("fx/image.old", "");
            },
            |w| fs::remove_file(w.t().join("fx/image.old")).unwrap(),
        ),
        stop(
            "a docker that is silent",
            |w, _| fs::write(w.t().join("silent"), "").unwrap(),
            all_answer,
        ),
        stop(
            "a docker that is silent when the start asks",
            |w, _| at_the_start(w, "exit 1"),
            |_| {},
        ),
        stop(
            "a container of another factory",
            |w, _| common::docker_with(w, &[("tehas-work-7", "/other/work/widget-7")]),
            all_answer,
        ),
        stop(
            "a container that came since the poll looked",
            |w, _| at_the_start(w, "echo tehas-work-7; exit 0"),
            |_| {},
        ),
        stop(
            "an approval that the store does not take",
            |w, _| w.store_refuses("approval-record 7", 1, BUSY),
            all_answer,
        ),
        stop(
            "a store that does not say the attempt",
            |w, _| w.store_refuses("cycle-show 7", 1, BUSY),
            all_answer,
        ),
        stop(
            "a lock that was taken since the poll looked",
            |w, _| {
                let nap = "command -p sleep 0.05";
                at_the_start(w, &format!("setsid flock \"$T_CYCLES/7.lock\" sh -c ': >\"$T/locked\"; while [ ! -e \"$T/let-go\" ]; do {nap}; done' >/dev/null 2>&1 & while [ ! -e \"$T/locked\" ]; do {nap}; done"));
            },
            |w| {
                fs::write(w.t().join("let-go"), "").unwrap();
                let lock = fs::File::open(w.cycles_dir().join("7.lock")).unwrap();
                lock.lock().unwrap();
            },
        ),
        refused("a claim that timed out", Fault::Timeout),
        refused(
            "a claim that the site failed",
            Fault::Server { applied: false },
        ),
        refused("a claim that is forbidden", Fault::Forbidden),
        refused(
            "a claim that may have landed",
            Fault::TimeoutMaybe { applied: false },
        ),
    ]
}

/// Every stop of a start behind the decision and before its claim, with a retry that a
/// person answered: the question and the answer stand as they were, and the first poll
/// with nothing in its way starts #7 by them, once.
#[test]
fn an_answer_outlasts_every_stop_before_the_claim_and_starts_one_cycle() {
    for stop in stops() {
        let (w, s) = answered_on("answer-stops", stop.claim);
        (stop.set)(&w, &s);
        let out = w.poll().out;
        let state = (started(&w), waiting(&w), w.park_q(7));
        let as_before = (String::new(), "retry".to_string(), "4001".to_string());
        assert_eq!(state, as_before, "{}: {out}", stop.what);
        let approval = &w.row(&["approval-current", "7"])["approval"];
        assert!(approval.is_null(), "{}: {approval}", stop.what);
        (stop.clear)(&w);
        for poll in 1..=3 {
            let out = w.poll().out;
            let state = (started(&w), waiting(&w));
            let once = ("7".to_string(), "none".to_string());
            assert_eq!(state, once, "{}, poll {poll}: {out}", stop.what);
        }
    }
}

/// The person's lift of the gate's hold of #7, as `tehas phase lift` writes it.
fn lifted(w: &common::World) {
    use tehas_core::plugin::gate;
    let (_, mut book) = gate::read_book_file(&w.home);
    assert!(gate::lift(&mut book, 7), "#7 is held: {book:?}");
    gate::write_book(&w.home, &book).unwrap();
}

/// What the gate's book has of #7: whether its hold is lifted, or nothing.
fn hold_of_7(w: &common::World) -> Option<bool> {
    let (_, book) = tehas_core::plugin::gate::read_book_file(&w.home);
    book.iter().find(|e| e.issue == 7).map(|e| e.lifted)
}

/// A gate that holds #7 for good, and a person's lift of it: every other stop of a start
/// before its claim leaves the lift, and the first poll with nothing in its way starts #7
/// by it, once.
fn a_lift_outlasts(stops: impl Iterator<Item = Stop>) {
    for stop in stops.filter(|s| s.what != SHUT) {
        let (w, s) = answered_on("lift-stops", stop.claim);
        gate_shut(&w, &s);
        let out = w.poll().out;
        let state = (started(&w), hold_of_7(&w));
        assert_eq!(state, (String::new(), Some(false)), "{}: {out}", stop.what);
        lifted(&w);
        (stop.set)(&w, &s);
        let out = w.poll().out;
        let state = (started(&w), hold_of_7(&w));
        assert_eq!(state, (String::new(), Some(true)), "{}: {out}", stop.what);
        (stop.clear)(&w);
        for poll in 1..=3 {
            let out = w.poll().out;
            let state = (started(&w), hold_of_7(&w));
            assert_eq!(
                state,
                ("7".into(), None),
                "{}, poll {poll}: {out}",
                stop.what
            );
        }
    }
}

// Every stop, in two halves that run side by side.
#[test]
fn a_lift_outlasts_every_stop_before_the_claim_and_starts_one_cycle() {
    a_lift_outlasts(stops().into_iter().step_by(2));
}

#[test]
fn a_lift_outlasts_every_other_stop_before_the_claim_and_starts_one_cycle() {
    a_lift_outlasts(stops().into_iter().skip(1).step_by(2));
}

/// Four polls of #7, each of which has started `starts` cycles of it since the first.
fn four_polls(what: &str, w: &common::World, starts: &str) -> String {
    let mut said = String::new();
    for poll in 1..=4 {
        let out = w.poll().out;
        assert_eq!(started(w), starts, "{what}, poll {poll}: {out}");
        said += &out;
    }
    said
}

/// A question that does not go off the record behind the claim: its answer starts nothing
/// more, whether the cycle comes, its unit fails, it puts no attempt on record, or it is
/// refused.
#[test]
fn an_answer_that_cannot_be_spent_starts_no_second_cycle() {
    for how in ["", "start-fails", "start-silent", "start-refused"] {
        let (w, _s) = answered_on("answer-unspent", None);
        w.store_refuses("question-answered 7", 1, BUSY);
        if !how.is_empty() {
            w.fs(&format!("fx/{how}"), "");
        }
        let said = four_polls(how, &w, "7");
        let line = "WARN: #7: the question of its park could not be taken off the record (busy)";
        assert_eq!(said.matches(line).count(), 1, "{how}: {said}");
    }
}

/// A poll that is killed when it has the issue and has not spent the answer yet: the next
/// one parks the issue and takes the answer away with a word to the person.
#[test]
fn a_poll_cut_off_behind_the_claim_starts_nothing_later_and_the_person_is_told() {
    let (w, s) = answered_on("answer-cut", None);
    let (bin, store) = (w.home.join("libexec/store"), w.t().join("store-bin"));
    let cut = w.t().join("cut");
    fs::remove_file(&bin).unwrap();
    let body = format!(
        "#!/usr/bin/env bash\n[ \"${{1:-}}\" != question-answered ] || {{ : >'{}'; exec sleep 60; }}\nexec '{}' \"$@\"\n",
        cut.display(),
        store.display()
    );
    tehas_core::testing::write_exe(&bin, body).unwrap();
    let mut poll = w.poll_begun();
    for _ in 0..1200 {
        if cut.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    poll.kill().unwrap();
    poll.wait().unwrap();
    assert!(cut.exists());
    fs::remove_file(&bin).unwrap();
    tehas_core::testing::copy_exe(&store, &bin).unwrap();
    assert_eq!((waiting(&w), w.park_q(7)), ("retry".into(), "4001".into()));
    let said = four_polls("cut", &w, "");
    has(&said, "park #7: it is marked ");
    assert_eq!(waiting(&w), "none");
    let notes = s.notes_on(7).join("\n");
    let told = "Retry was asked for, but this issue is not parked, so nothing was started.";
    assert_eq!(notes.matches(told).count(), 1, "{notes}");
    assert!(s.marks_of(7).contains(&Mark::State(State::NeedsPerson)));
}

/// A start that rests on no answer takes the question off the record as well, so an
/// answer that comes while it is on its way starts nothing behind it.
#[test]
fn an_answer_beside_a_start_of_the_host_starts_no_second_cycle() {
    let (w, s) = answered_on("answer-other", None);
    w.store_ok(&["answer-drop", "7", "--id", "4001"]);
    // An issue that was stopped starts anew once its text is another.
    let text = common::with_spec("Another text.");
    s.world.clone().ticket(7, |t| t.text(&text));
    let sum = tehas_core::sum::sha256_hex(text.as_bytes());
    let now = tehas_core::time::now();
    w.t_approve(7, "host", "host", now - 5, &["--body-sha", &sum]);
    let answer = "\"$T/store-bin\" answer-record 7 --by alice --choice retry >\"$T/came\" 2>&1";
    at_the_start(&w, answer);
    let said = four_polls("host", &w, "7");
    has(&said, "start #7 (");
    lacks(&said, "retry answered");
    let came = fs::read_to_string(w.t().join("came")).unwrap();
    assert!(came.contains(r#""ok":true"#), "{came}");
}
