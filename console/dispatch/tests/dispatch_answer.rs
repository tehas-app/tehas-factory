//! An answer `tehas answer` gave (#2782): the poll acts on it as on the box
//! of the same choice ticked by its account, and takes away one it cannot
//! take. The answers are given through the real store, as the command gives
//! them; the site answers from the ports' fake, served as the operator's
//! site.

mod common;

use common::{
    add_account, bot_by_login, has, jq, park_body, patched_of, pins_saved, plan_body, said_of,
    served_world, PLAN_PIN,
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
