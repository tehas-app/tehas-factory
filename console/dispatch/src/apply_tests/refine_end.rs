//! The end of a session of `tehas:refine`: one comment with all that no other
//! comment holds, and nothing left on the issue that starts a cycle.

use super::*;

const REFINE: &str = crate::decide::refine_gone::REFINE;
const ENDED: &str = "Tehas ended this planning session of `tehas:refine`: the label starts nothing, and this session files nothing more. To plan this issue, an account named in `TEHAS_ALLOWED_LABELERS` applies `tehas:plan`. If it is too large for one cycle, split it into smaller issues.";
const IN_COMMENT: &str = "The plan it drafted is in an earlier comment on this issue and was not filed. To use it, copy it into a new issue or into this one.";
const FILED: &str = "https://fake.test/example-owner/example-product/t/9";

/// What a text that asks for the label says of a hold comment.
fn hold() -> String {
    format!(
        "If a hold comment holds this issue too, `{READY}` lifts that hold: look for one first."
    )
}

/// A session on record that waits for the answer to its question.
fn waiting() -> Value {
    json!({"turns": 1, "session": "s-1", "label": REFINE, "by": "alice", "comment_id": 4001,
        "options": [TICK, "File as a new issue", "End this planning session"]})
}

/// Its files beside the session: the draft, and what else `more` names.
fn kept(t: &World, more: &[&str]) {
    let keep = t.dir.join("works/tehas-work-plan-7.keep");
    fs::create_dir_all(&keep).unwrap();
    fs::write(keep.join("draft.json"), plan_draft()).unwrap();
    for f in more {
        fs::write(keep.join(f), "s-1\n").unwrap();
    }
}

fn carries(t: &mut World, labels: &[&str]) {
    reads_issue(t, 7, |i| labels.iter().fold(i, |i, l| i.mark(mark(l))));
}

/// Issue 7 with `labels`, each put on at the time beside it, if its record
/// shows one.
fn carries_since(t: &mut World, labels: &[(&str, Option<i64>)]) {
    reads_from(t, &site_with(None, labels));
}

/// The site of [`carries_since`], with the first comment of an ending on the
/// issue where it was made at `said`, by the site's clock.
fn site_with(said: Option<i64>, labels: &[(&str, Option<i64>)]) -> tehas_ports::fake::World {
    use tehas_ports::{At, Happened};
    open_issues().ticket(7, |i| {
        let i = match said {
            Some(at) => i.note(4001, "tehas-bot", At::new(at), ENDED),
            None => i,
        };
        labels.iter().fold(i, |i, (l, at)| {
            let i = i.mark(mark(l));
            let Some(at) = at else { return i };
            i.event(Happened::Marked(mark(l)), Some("alice"), Some(At::new(*at)))
        })
    })
}

/// The world's reads of the ports, from `site`.
fn reads_site(t: &mut World, site: &impl tehas_ports::Site) {
    let writes = t.w.ports.take().unwrap().writes;
    t.w.ports = Some(Handles {
        writes,
        ..site_handles(site)
    });
}

fn approved_on_the_host(t: &World, at: &[i64]) {
    let waiting: Vec<Value> = at.iter().map(|at| json!({"issue": 7, "at": at})).collect();
    let hosts = json!({"api": 1, "verb": "approval-hosts", "ok": true, "waiting": waiting});
    fs::write(t.dir.join("hosts"), hosts.to_string()).unwrap();
}

/// The outcome of the last turn, which waits to be posted.
fn left(t: &World, out: &str) {
    let path = Home::new(&t.w.home).plan_file(7, ".out");
    fs::write(path, out).unwrap();
}

/// Every comment so far.
fn comments(t: &World) -> Vec<String> {
    let w = t.writes();
    let notes = w.iter().filter(|c| noted(c, None));
    notes.map(|c| note_text(c)).collect()
}

/// One poll over the session.
fn poll(t: &mut World) -> Applied {
    t.apply(json!([{"plan_post": 7}]))
}

/// One poll that a kill ends where `fail-send` says.
fn killed(t: &mut World) {
    let dead = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| poll(t)));
    assert!(dead.is_err(), "the poll was not stopped");
}

fn nothing_fails(t: &World) {
    for program in ["send", "store"] {
        let _ = fs::remove_file(t.dir.join(format!("fail-{program}")));
    }
}

fn closed(t: &World) -> bool {
    let w = t.writes();
    w.last().is_some_and(|c| c == "store plan-end 7 --close")
}

/// The one comment of the poll, and that nothing on the issue starts a cycle
/// or asks for an answer.
#[track_caller]
fn over(t: &World) -> String {
    let w = t.writes();
    let said = comments(t);
    assert_eq!(said.len(), 1, "{w:?}");
    assert!(said[0].starts_with(ENDED), "{}", said[0]);
    assert!(!w.iter().any(|c| asked(c, 7)), "{w:?}");
    assert!(changed(&w, 7, "--add-label needs-human-attention --remove-label tehas:question --remove-label tehas:planning"), "{w:?}");
    assert!(!w.contains(&marked(7, READY, true)), "{w:?}");
    assert!(!edited(&w, 7), "{w:?}");
    assert_eq!(w.last().unwrap(), "store plan-end 7 --close");
    said[0].clone()
}

#[test]
fn a_session_that_waits_ends_with_one_comment_and_its_draft_is_not_filed() {
    let mut t = world();
    plan_row(&t, waiting());
    kept(&t, &[]);
    carries(&mut t, &[QUESTION, PLAN]);
    let a = t.apply(json!([{"plan_post": 7}]));
    assert_eq!(
        a.log,
        vec!["planning #7 ended: a session of tehas:refine does not go on"]
    );
    assert_eq!(over(&t), format!("{ENDED}\n\n{IN_COMMENT}"));
    // What a person put on during the session is theirs.
    assert!(!t.writes().contains(&marked(7, PLAN, false)));
}

/// What waited behind the session starts no cycle by its end, and the comment
/// names each.
#[test]
fn what_would_start_a_cycle_comes_off_and_is_named() {
    let mut t = world();
    plan_row(&t, waiting());
    carries(&mut t, &[READY, "tehas:blocked"]);
    let hosts = json!({"api": 1, "verb": "approval-hosts", "ok": true, "waiting": [
        {"issue": 7, "at": 990}, {"issue": 8, "at": 991}]});
    fs::write(t.dir.join("hosts"), hosts.to_string()).unwrap();
    t.apply(json!([{"plan_post": 7}]));
    assert_eq!(over(&t), format!("{ENDED}\n\nTehas took `tehas:ready` and `tehas:blocked` and the approval of `tehas start` off this issue, so no cycle starts by the end of this session. To start one, an account named in `TEHAS_ALLOWED_LABELERS` applies `tehas:ready`.\n\n{}", hold()));
    let w = t.writes();
    assert!(changed(
        &w,
        7,
        "--remove-label tehas:ready --remove-label tehas:blocked"
    ));
    let undone: Vec<&String> = (w.iter().filter(|c| c.contains(" --undo "))).collect();
    assert_eq!(undone.len(), 1, "{w:?}");
    assert_eq!(undone[0], "store approval-record 7 --undo --at 990");
}

/// The comment calls nothing the plan that is not: beside the words of a turn
/// that failed or only asked, the plan of an earlier turn is in an earlier
/// comment, and one that this turn kept before it failed is in this one.
#[test]
fn only_a_plan_that_this_turn_drafted_follows() {
    let now = tehas_core::time::now();
    let failed = json!({"session": "s-1", "text": "Its last turn did not finish."});
    let asked = json!({"session": "s-1", "text": "Which index?", "question": null});
    for (out, began, own) in [
        (&failed, now + 60, false),
        (&asked, now + 60, false),
        (&failed, now - 60, true),
    ] {
        let mut t = world();
        let mut row = waiting();
        row["comment_id"] = Value::Null;
        row["started_at"] = json!(began);
        plan_row(&t, row);
        kept(&t, &[]);
        left(&t, &out.to_string());
        poll(&mut t);
        let said = over(&t);
        assert_eq!(said.contains(IN_COMMENT), !own, "{said}");
        assert_eq!(said.contains("The plan it drafted follows"), own, "{said}");
        assert_eq!(said.contains(PLAN_BODY), own, "{said}");
    }
}

/// "Update this issue" was chosen and nothing says that it was written: the
/// session writes nothing, says that a person should look, never that the
/// issue holds the plan, and gives the issue's older text. A plan that no
/// question showed is in the comment.
#[test]
fn a_chosen_update_that_was_not_written_is_said_to_be_uncertain() {
    let draft = json!({"title": PLAN_TITLE, "spec": PLAN_BODY});
    let was = json!({"title": "search", "body": "make it fast"});
    let made = tehas_core::plan::made(&draft, &was, tehas_core::plan::APPLY_READY).unwrap();
    for shown in [true, false] {
        let mut t = world();
        let mut row = waiting();
        row["comment_id"] = Value::Null;
        row["pending"] = json!(true);
        plan_row(&t, row);
        kept(&t, &[]);
        carries(&mut t, &[READY]);
        let mut out = json!({"session": "s-1", "text": made.text, "question": null,
            "update": {"title": made.title, "body": made.body}});
        if !shown {
            out["start"] = json!({"by": "alice"});
        }
        left(&t, &out.to_string());
        poll(&mut t);
        let said = over(&t);
        assert!(!said.contains("now holds the plan"), "{said}");
        assert!(!said.contains(&format!("Apply `{READY}`")), "{said}");
        assert!(!said.contains("The text it replaced"), "{said}");
        assert!(said.contains("It is not certain that this was carried out"));
        assert!(said.contains("should look whether this issue holds the plan"));
        let place = "The plan is in an earlier comment on this issue.";
        assert_eq!(said.contains(place), shown, "{said}");
        assert_eq!(said.contains(PLAN_BODY), !shown, "{said}");
        assert!(said.contains("see that this issue holds the text you want; then"));
        assert!(said.contains("as the session read it</summary>\n\n> # search\n"));
    }
}

/// A question that was not posted is in the comment, beside the turn's text.
/// How to choose an option is not: no choice is read any more.
#[test]
fn a_question_that_was_not_posted_is_in_the_comment() {
    let points = "Open points, with the planner's proposals:\n\n1. Which index?\n   Proposed: The code index.";
    for (question, says) in [
        (
            json!({"question": "Which index?", "options": []}),
            "Which index?",
        ),
        (
            json!({"question": format!("{points}\n\nReply `1` to choose."), "options": [{"label": TICK}]}),
            points,
        ),
    ] {
        let mut t = world();
        let mut row = waiting();
        row["comment_id"] = Value::Null;
        plan_row(&t, row);
        let out = json!({"session": "s-1", "text": "I read the code.", "question": question});
        left(&t, &out.to_string());
        poll(&mut t);
        assert_eq!(over(&t), format!("{ENDED}\n\nThe last words of the session:\n\nI read the code.\n\nIt asked this as well, and an answer to it is not read any more:\n\n{says}"));
    }
}

/// What the comment cuts is said to be cut: an answer, and a plan, with the
/// file of the runner's answer that holds all of it where there is one.
#[test]
fn what_the_comment_cuts_is_said_to_be_cut() {
    let mut t = world();
    plan_row(&t, waiting());
    let long = "x".repeat(15_001);
    for (answer, cut) in [(&long[1..], false), (&long, true)] {
        let known = json!({"api": 1, "verb": "question-known", "ok": true, "known": true,
            "answer": {"text": answer}});
        fs::write(t.dir.join("known"), known.to_string()).unwrap();
        poll(&mut t);
        let said = comments(&t).pop().unwrap();
        let line = "\n\n(cut: the answer is longer than this comment holds)";
        assert_eq!(said.ends_with(line), cut, "{}", said.len());
    }

    let spec = format!("{PLAN_BODY}{}", "y".repeat(40_000));
    let whole = json!({"text": "Drafted.", "title": PLAN_TITLE, "spec": spec});
    let other = json!({"text": "Drafted.", "title": "another", "spec": "Do it."});
    for (files, names) in [(false, false), (true, true)] {
        let mut t = world();
        plan_row(&t, waiting());
        kept(&t, &[]);
        let draft = json!({"title": PLAN_TITLE, "spec": spec}).to_string();
        let keep = t.dir.join("works/tehas-work-plan-7.keep");
        fs::write(keep.join("draft.json"), draft).unwrap();
        let logs = t.w.home.join("logs");
        fs::create_dir_all(&logs).unwrap();
        if files {
            fs::write(logs.join("plan-7-261220-100000.json"), whole.to_string()).unwrap();
        }
        fs::write(logs.join("plan-7-261220-110000.json"), other.to_string()).unwrap();
        fs::write(logs.join("plan-70-261220-120000.json"), whole.to_string()).unwrap();
        poll(&mut t);
        let said = over(&t);
        assert!(said.contains("its end is cut there."), "{said}");
        let host = &t.w.host.name;
        let file = format!("`~/tehas/logs/plan-7-261220-100000.json` on `{host}`.");
        assert_eq!(said.contains(&file), names, "{said}");
        assert_eq!(said.contains("runner's answer"), names, "{said}");
    }
}

/// Every text at its longest at once: the comment is one a site takes, each
/// sentence of it is whole, each text it cuts is said to be cut, and the
/// session ends.
#[test]
fn a_comment_of_every_long_text_is_one_a_site_takes() {
    for fence in ["", "```\n", &format!("{}\n", "`".repeat(9_000))] {
        let mut t = world();
        let mut row = waiting();
        row["comment_id"] = Value::Null;
        row["pending"] = json!(true);
        row["failed"] = json!(true);
        row["started_at"] = json!(tehas_core::time::now() - 60);
        row["unused_answer"] = json!(format!("{fence}{}", "a".repeat(20_000)));
        plan_row(&t, row);
        kept(&t, &[]);
        let spec = format!("{fence}{}", "p".repeat(30_000));
        let keep = t.dir.join("works/tehas-work-plan-7.keep");
        let draft = json!({"title": PLAN_TITLE, "spec": spec});
        fs::write(keep.join("draft.json"), draft.to_string()).unwrap();
        carries(&mut t, &[READY]);
        let out = json!({"session": "s-1", "text": format!("{fence}{}", "t".repeat(50_000)),
            "question": {"question": format!("{fence}{}", "q".repeat(5_000)), "options": []}});
        left(&t, &out.to_string());
        poll(&mut t);
        let said = over(&t);
        let long = said.chars().count();
        assert!(long <= 62_000, "{long}");
        assert!(long > 40_000, "{long}");
        for sentence in [
            "The plan it drafted follows and was not filed. To use it, copy it into a new issue or into this one. Its end is cut in this comment.",
            &format!("Tehas took `{READY}` off this issue, so no cycle starts by the end of this session. To start one, an account named in `TEHAS_ALLOWED_LABELERS` applies `{READY}`."),
            "\n\nThe last words of the session:\n\n",
            "\n\nIt asked this as well, and an answer to it is not read any more:\n\n",
            "\n\nThe last answer whose turn did not finish:\n\n",
        ] {
            assert!(said.contains(sentence), "{sentence}");
        }
        for what in ["the text", "the plan", "the question", "the earlier answer"] {
            let line = format!("(cut: {what} is longer than this comment holds)");
            let at = said.find(&line).expect(what);
            // No fence is open where the line stands.
            let before = &said[..at];
            assert_eq!(tehas_core::question::close_open_fence(before), before);
        }
    }
}

const RETRY: &str = "An outage of the model's provider stopped the last cycle of this issue, and that cycle does not go on by itself. To start it, an account named in `TEHAS_ALLOWED_LABELERS` applies `";

/// Issue 7 is owed the start again after an outage.
fn owed(t: &World) {
    fs::write(t.dir.join("park"), r#"{"automatic": true}"#).unwrap();
}

/// The start again after an outage that the issue is owed is spent before the
/// label it goes on comes on, and named once, wherever a poll stops. While it
/// cannot be read or spent the session stays open.
#[test]
fn an_owed_start_after_an_outage_is_spent_before_the_session_closes() {
    let spend = "store park-retry 7";
    for (program, fails, said_first) in [
        ("", "", 1),
        ("store", "park-show 7", 0),
        ("send", r#"{"type":"TicketNote""#, 1),
        ("store", "park-retry 7", 1),
        ("send", r#"{"type":"Mark""#, 1),
        ("store", "plan-end 7 --close", 1),
    ] {
        let mut t = world();
        plan_row(&t, waiting());
        owed(&t);
        if !fails.is_empty() {
            t.fail(program, fails);
            poll(&mut t);
            assert_eq!(comments(&t).len(), said_first, "{fails}");
            if fails.starts_with("park-") {
                let w = t.writes();
                assert!(
                    !w.iter().any(|c| c.contains("needs-human-attention")),
                    "{w:?}"
                );
                assert!(!closed(&t), "{w:?}");
            }
            nothing_fails(&t);
        }
        poll(&mut t);
        let said = comments(&t);
        let sent_twice = usize::from(fails.contains("TicketNote"));
        assert_eq!(said.len(), 1 + sent_twice, "{fails}: {said:?}");
        let want = format!("{ENDED}\n\n{RETRY}{READY}`.\n\n{}", hold());
        assert!(said.iter().all(|s| *s == want), "{fails}: {said:?}");
        let w = t.writes();
        assert!(closed(&t), "{fails}: {w:?}");
        let at = |what: &str| w.iter().rposition(|c| c.contains(what)).expect(what);
        assert!(at(spend) < at("needs-human-attention"), "{fails}: {w:?}");
    }
}

#[test]
fn a_park_that_is_owed_no_start_is_not_spent_and_not_named() {
    for park in [json!(null), json!({"automatic": false})] {
        let mut t = world();
        plan_row(&t, waiting());
        fs::write(t.dir.join("park"), park.to_string()).unwrap();
        poll(&mut t);
        assert_eq!(over(&t), ENDED);
        assert!(!t.writes().iter().any(|c| c.contains("park-retry")));
    }
}

/// All that waits on issue 7 to go on by itself: the start again after an
/// outage, a refresh of pull request 50, the finish of a push that failed a
/// minute ago, and the question of its park.
fn waits(t: &World) {
    owed(t);
    owe(t, 60, 0, Some("retry"));
    asked_refresh(t, 100);
    let failed = tehas_ports::Outcome::Unavailable {
        why: tehas_ports::Passing::Server,
        sent: tehas_ports::Sent::Maybe,
    };
    let at = tehas_core::time::now() - 60;
    let rec = tehas_core::end_fault::EndFault {
        host: true,
        ..tehas_core::end_fault::EndFault::of_outcome(7, 1, "push", &failed, at)
    };
    tehas_core::end_fault::write(&t.w.home, &rec).unwrap();
}

/// A refresh of pull request 50 for issue 7, asked for `ago` seconds back.
fn asked_refresh(t: &World, ago: i64) {
    let path = Home::new(&t.w.home).refresh_request(7);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, r#"{"pr": 50}"#).unwrap();
    let at = (tehas_core::time::now() - ago) as u64;
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at);
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(at).unwrap();
}

/// Which of the three that are files still wait: the refresh, the finish and
/// the question.
fn still(t: &World) -> [bool; 3] {
    let now = tehas_core::time::now();
    let finish = tehas_core::end_fault::read(&t.w.home, 7);
    let notes = tehas_core::owed::read(&t.w.home, 7).unwrap();
    [
        Home::new(&t.w.home).refresh_request(7).exists(),
        finish.is_some_and(|r| r.due(now) == tehas_core::end_fault::Due::Now),
        notes.iter().any(|o| o.offers.is_some()),
    ]
}

/// What the comments say of each of the four, in their order.
const GIVEN_UP: [&str; 4] = [
    RETRY,
    "A refresh of pull request #50 was asked for and waited. It is not made any more. To have it made, ask again on the host: `tehas refresh --pr 50`. None is made on an approval by a comment: there a person resolves the conflict.",
    "Tehas does not finish that cycle by itself. To have it finished, write a comment that starts with the millwright's finish marker for this issue, the reason after it, and apply `",
    "The question that the last cycle of this issue left is not asked any more.",
];

/// All that would go on by itself once the person's mark is on is taken away
/// before that mark goes on, and named once, wherever a poll stops.
#[test]
fn what_waited_is_given_up_before_the_mark_goes_on_and_is_named() {
    for (program, fails, before) in [
        ("", "", None),
        ("store", "park-show 7", Some([true; 3])),
        ("send", r#"{"type":"TicketNote""#, Some([true; 3])),
        ("store", "park-retry 7", Some([true; 3])),
        ("send", r#"{"type":"Mark""#, Some([false; 3])),
        ("store", "plan-end 7 --close", Some([false; 3])),
    ] {
        let mut t = world();
        plan_row(&t, waiting());
        waits(&t);
        if let Some(before) = before {
            t.fail(program, fails);
            poll(&mut t);
            assert_eq!(still(&t), before, "{fails}");
            // The close that failed is the last call too.
            assert!(!closed(&t) || fails.starts_with("plan-end"), "{fails}");
            nothing_fails(&t);
        }
        poll(&mut t);
        assert_eq!(still(&t), [false; 3], "{fails}");
        assert!(closed(&t), "{fails}: {:?}", t.writes());
        let said = comments(&t);
        let sent_twice = usize::from(fails.contains("TicketNote"));
        assert_eq!(said.len(), 1 + sent_twice, "{fails}: {said:?}");
        for given_up in GIVEN_UP {
            assert!(said[0].contains(given_up), "{fails}: {given_up}: {said:?}");
        }
        // Two of them ask for the label, and its warning stands once.
        assert_eq!(said[0].matches(&hold()).count(), 1, "{fails}: {said:?}");
    }
}

/// One that cannot be taken away keeps the session open and the mark off.
#[test]
fn what_cannot_be_given_up_leaves_the_session_open() {
    use std::os::unix::fs::PermissionsExt;
    let mut t = world();
    plan_row(&t, waiting());
    asked_refresh(&t, 100);
    let dir = Home::new(&t.w.home).refresh_request(7);
    let dir = dir.parent().unwrap();
    let mode = |mode| fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let a = poll(&mut t);
    mode(0o755);
    assert!(!closed(&t), "{:?}", a.log);
    let w = t.writes();
    let on = |c: &String| c.contains(crate::decide::ATTENTION);
    assert!(!w.iter().any(on), "{w:?}");
    poll(&mut t);
    assert!(closed(&t) && !still(&t)[0]);
    assert_eq!(comments(&t).len(), 1);
}

/// While the end is tried again, a refresh asked for after its comment is a new
/// one and stays. One from before it that the comment does not name goes, and a
/// second comment names it.
#[test]
fn a_refresh_asked_for_after_the_comment_stays() {
    for (ago, stays) in [(-60, true), (100, false)] {
        let mut t = world();
        plan_row(&t, waiting());
        t.fail("store", "plan-end 7 --close");
        poll(&mut t);
        nothing_fails(&t);
        asked_refresh(&t, ago);
        poll(&mut t);
        assert!(closed(&t), "{ago}");
        assert_eq!(still(&t)[0], stays, "{ago}");
        let said = comments(&t);
        assert_eq!(said[0], ENDED, "{ago}");
        assert_eq!(said.len(), if stays { 1 } else { 2 }, "{ago}: {said:?}");
        assert!(stays || said[1] == GIVEN_UP[1], "{said:?}");
    }
}

/// An answer that comes while the comment cannot be made is on no comment: a
/// second one holds it, once.
#[test]
fn an_answer_that_comes_after_the_comment_was_kept_is_told() {
    let mut t = world();
    plan_row(&t, waiting());
    t.fail("send", r#"{"type":"TicketNote""#);
    poll(&mut t);
    nothing_fails(&t);
    let known = json!({"api": 1, "verb": "question-known", "ok": true, "known": true,
        "answer": {"text": "Use the new index."}});
    fs::write(t.dir.join("known"), known.to_string()).unwrap();
    t.fail("store", "plan-end 7 --close");
    poll(&mut t);
    nothing_fails(&t);
    poll(&mut t);
    let said = comments(&t);
    let late = "This answer came while the planning session ended, and no turn used it:\n\nUse the new index.";
    assert_eq!(said, [ENDED, ENDED, late]);
    assert!(closed(&t));
}

/// What tehas says of a label it takes off stands before a late answer, which
/// could fold away what is behind it.
#[test]
fn a_late_answer_stands_behind_all_that_tehas_says() {
    let mut t = world();
    plan_row(&t, waiting());
    t.fail("store", "plan-end 7 --close");
    poll(&mut t);
    nothing_fails(&t);
    let known = json!({"api": 1, "verb": "question-known", "ok": true, "known": true,
        "answer": {"text": "<details>Use the new index."}});
    fs::write(t.dir.join("known"), known.to_string()).unwrap();
    carries_since(&mut t, &[(READY, None)]);
    poll(&mut t);
    let said = comments(&t).pop().unwrap();
    let at = |what: &str| said.find(what).expect(what);
    assert!(said.starts_with(&format!("Tehas took `{READY}` off this issue as well.")));
    assert!(at(&hold()) < at("This answer came while"), "{said}");
    assert!(closed(&t));
}

/// What it filed was to close this issue, which is open: a person is told.
#[test]
fn an_issue_that_was_to_be_closed_and_was_not_is_said() {
    let mut t = world();
    let mut row = waiting();
    row["filed"] = json!([FILED]);
    plan_row(&t, row);
    left(&t, r#"{"session": "s-1", "close": true}"#);
    poll(&mut t);
    assert_eq!(over(&t), format!("{ENDED}\n\nFiled in this session: {FILED}. This issue was to be closed with it and was not: close it by hand if nothing is left to do here."));
}

/// Links are left out whole, and how many is said.
#[test]
fn more_links_than_the_comment_holds_are_counted() {
    let mut t = world();
    let mut row = waiting();
    row["filed"] = json!(vec![FILED; 2_000]);
    plan_row(&t, row);
    poll(&mut t);
    let said = over(&t);
    let shown = said.matches(FILED).count();
    assert!(shown > 10 && said.chars().count() <= 62_000, "{shown}");
    let left = format!(
        "{FILED} (cut: {} more than this comment holds).",
        2_000 - shown
    );
    assert!(said.contains(&left), "{said}");
}

/// What it filed is linked, and a try to file that got no answer is said.
#[test]
fn what_the_session_filed_is_named() {
    let mut t = world();
    let mut row = waiting();
    row["filed"] = json!([FILED]);
    plan_row(&t, row);
    kept(&t, &[]);
    t.apply(json!([{"plan_post": 7}]));
    assert_eq!(
        over(&t),
        format!("{ENDED}\n\nFiled in this session: {FILED}.")
    );

    let mut t = world();
    plan_row(&t, waiting());
    kept(&t, &["filing"]);
    t.apply(json!([{"plan_post": 7}]));
    assert_eq!(over(&t), format!("{ENDED}\n\n{IN_COMMENT} A try to file it got no answer from the site, so look for an issue with its title first."));
}

/// An answer that `tehas answer` recorded is on no comment: the end quotes it.
#[test]
fn an_answer_that_no_turn_used_is_in_the_comment() {
    let mut t = world();
    plan_row(&t, waiting());
    let known = json!({"api": 1, "verb": "question-known", "ok": true, "known": true,
        "answer": {"text": "Use the new index."}});
    fs::write(t.dir.join("known"), known.to_string()).unwrap();
    t.apply(json!([{"plan_post": 7}]));
    let said = over(&t);
    let quoted = "The last answer it was given, which no finished turn used:\n\nUse the new index.";
    assert!(said.ends_with(quoted), "{said}");
}

/// A poll that said the end and could not finish it goes on from there: the
/// comment is not said twice.
#[test]
fn an_end_that_stopped_half_way_goes_on_and_says_nothing_twice() {
    let now = tehas_core::time::now();
    let label = [(READY, Some(now - 100))];
    for (program, fails) in [
        ("store", "plan-end 7 --close"),
        ("send", r#"{"type":"Unmark""#),
    ] {
        let mut t = world();
        plan_row(&t, waiting());
        carries_since(&mut t, &label);
        t.fail(program, fails);
        poll(&mut t);
        assert!(!t.w.asked_again || program == "store");
        nothing_fails(&t);
        reads_from(&mut t, &site_with(Some(now), &label));
        poll(&mut t);
        assert!(over(&t).contains("`tehas:ready`"), "{program}");
    }
}

/// A poll that is killed before the comment, or after it and before that is
/// kept, loses no word of it: the next one makes the same comment, once more
/// at the most.
#[test]
fn a_poll_killed_around_the_comment_never_leaves_it_out() {
    for (stops, times) in [("stops-before", 1), ("stops-after", 2)] {
        let mut t = world();
        plan_row(&t, waiting());
        kept(&t, &[]);
        carries(&mut t, &[READY]);
        t.fail("send", &format!(r#"{{"type":"TicketNote"|{stops}"#));
        killed(&mut t);
        assert!(!closed(&t), "{stops}");
        nothing_fails(&t);
        // What the comment is made of is gone or changed since.
        fs::remove_dir_all(t.dir.join("works/tehas-work-plan-7.keep")).unwrap();
        poll(&mut t);
        let said = comments(&t);
        let want = format!("{ENDED}\n\n{IN_COMMENT}\n\nTehas took `{READY}` off this issue, so no cycle starts by the end of this session. To start one, an account named in `TEHAS_ALLOWED_LABELERS` applies `{READY}`.\n\n{}", hold());
        assert_eq!(said[..times], vec![want; times], "{stops}: {said:?}");
        assert!(closed(&t), "{stops}");
    }
}

/// The first comment is on the issue and the poll does not know it: its answer
/// was lost, or the poll was killed before it kept the answer. The next one
/// finds it there, says nothing twice, and leaves on what a person gave since:
/// an edit of the comment does not make it younger. A label of the very second
/// of the comment is not newer.
#[test]
fn what_a_person_gave_after_a_comment_whose_answer_was_lost_stays() {
    use tehas_ports::{At, Happened};
    for lost in ["maybe", "stops-after"] {
        for (after, edited, stays) in [(1, None, true), (30, Some(60), true), (0, None, false)] {
            let case = format!("{lost}, {after} s after, edited {edited:?}");
            let mut t = world();
            plan_row(&t, waiting());
            t.fail("send", &format!(r#"{{"type":"TicketNote"|{lost}"#));
            match lost {
                "maybe" => drop(poll(&mut t)),
                _ => killed(&mut t),
            }
            nothing_fails(&t);
            let said = comments(&t);
            assert_eq!(said.len(), 1, "{case}");
            // The try was a while ago.
            let now = tehas_core::time::now() - 600;
            let out = Home::new(&t.w.home).plan_file(7, ".out");
            let mut kept: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
            kept["over"]["tried"] = json!(now);
            fs::write(&out, kept.to_string()).unwrap();
            let site = open_issues().ticket(7, |i| {
                let i = match edited {
                    Some(on) => i.note_edited(
                        4001,
                        tehas_ports::fake::FACTORY,
                        At::new(now),
                        At::new(now + on),
                        &said[0],
                    ),
                    None => i.note(4001, tehas_ports::fake::FACTORY, At::new(now), &said[0]),
                };
                let put_on = Some(At::new(now + after));
                i.mark(mark(READY))
                    .event(Happened::Marked(mark(READY)), Some("alice"), put_on)
            });
            reads_from(&mut t, &site);
            approved_on_the_host(&t, &[now + after]);
            let before = t.writes().len();
            let a = poll(&mut t);
            let w = t.writes()[before..].to_vec();
            assert!(closed(&t), "{case}: {w:?} {:?}", a.log);
            assert_eq!(
                !w.contains(&marked(7, READY, false)),
                stays,
                "{case}: {w:?}"
            );
            let undone = w.iter().any(|c| c.contains(" --undo "));
            assert_eq!(!undone, stays, "{case}: {w:?}");
            let again = comments(&t)[1..].to_vec();
            assert_eq!(again.is_empty(), stays, "{case}: {again:?}");
            assert!(!again.contains(&said[0]), "{case}");
        }
    }
}

/// A refresh that a person asked for after the comment stays, whether the poll
/// knew of its comment or finds it only now. One from before goes, and is told.
#[test]
fn a_refresh_asked_for_after_the_comment_stays_when_its_answer_was_lost() {
    use tehas_ports::At;
    for fails in [r#"{"type":"Unmark""#, r#"{"type":"TicketNote"|stops-after"#] {
        for (ago, stays) in [(300, true), (900, false)] {
            let case = format!("{fails}, asked {ago} s ago");
            let mut t = world();
            plan_row(&t, waiting());
            t.fail("send", fails);
            let known = !fails.ends_with("stops-after");
            match known {
                true => drop(poll(&mut t)),
                false => killed(&mut t),
            }
            nothing_fails(&t);
            let said = comments(&t);
            assert_eq!(said.len(), 1, "{case}");
            // The comment was made ten minutes ago.
            let at = tehas_core::time::now() - 600;
            let out = Home::new(&t.w.home).plan_file(7, ".out");
            let mut kept: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
            kept["over"]["tried"] = json!(at);
            if known {
                kept["over"]["said"] = json!(at);
            }
            fs::write(&out, kept.to_string()).unwrap();
            let site = open_issues().ticket(7, |i| {
                i.note(4001, tehas_ports::fake::FACTORY, At::new(at), &said[0])
            });
            reads_from(&mut t, &site);
            asked_refresh(&t, ago);
            let a = poll(&mut t);
            assert!(closed(&t), "{case}: {:?}", a.log);
            let there = Home::new(&t.w.home).refresh_request(7).exists();
            assert_eq!(there, stays, "{case}: {:?}", a.log);
            assert_eq!(comments(&t).len(), if stays { 1 } else { 2 }, "{case}");
        }
    }
}

/// While the issue cannot be read, a comment that may be there is not said
/// again and nothing comes off.
#[test]
fn a_comment_whose_answer_was_lost_waits_for_the_read_of_the_issue() {
    use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op};
    let mut t = world();
    plan_row(&t, waiting());
    t.fail("send", r#"{"type":"TicketNote"|stops-after"#);
    killed(&mut t);
    nothing_fails(&t);
    let comments_read = Op::Blueprints(BlueprintsOp::Comments);
    let site = FakeSite::new(&site_with(None, &[(READY, None)]));
    reads_site(
        &mut t,
        &Faulty::new(site).on(comments_read, Fault::Unreachable),
    );
    let before = t.writes().len();
    poll(&mut t);
    let w = t.writes()[before..].to_vec();
    assert!(!w.iter().any(|c| c.starts_with("send ")), "{w:?}");
    assert!(!closed(&t));
}

/// An end that is tried again takes off what its comment named and no more: a
/// label and an approval that a person gave after the comment stay. The label
/// is newer by the site's clock, wherever the host's stands beside it.
#[test]
fn an_end_tried_again_leaves_what_a_person_gave_after_the_comment() {
    let now = tehas_core::time::now();
    for (named, site) in [
        (true, now),
        (false, now),
        (true, now - 600),
        (false, now - 600),
        (true, now + 600),
    ] {
        let case = format!("named {named}, the site's clock {} on", site - now);
        let mut t = world();
        plan_row(&t, waiting());
        if named {
            carries_since(&mut t, &[(READY, Some(site - 100))]);
        }
        approved_on_the_host(&t, &[990]);
        t.fail("store", "plan-end 7 --close");
        poll(&mut t);
        nothing_fails(&t);
        let before = t.writes().len();
        let label = [(READY, Some(site + 60))];
        reads_from(&mut t, &site_with(Some(site), &label));
        approved_on_the_host(&t, &[now + 60]);
        let a = poll(&mut t);
        let w = t.writes()[before..].to_vec();
        assert!(!w.contains(&marked(7, READY, false)), "{case}: {w:?}");
        assert!(!w.iter().any(|c| c.contains(" --undo ")), "{case}: {w:?}");
        assert!(closed(&t), "{case}: {w:?}");
        assert_eq!(comments(&t).len(), 1, "{case}");
        let stays = format!("planning #7: `{READY}` and the approval of `tehas start` came after the comment that ends its session, so it stays");
        assert!(a.log.contains(&stays), "{case}: {:?}", a.log);
    }
}

/// With the host's clock behind the site's, a poll that stops between the
/// comment and the labels leaves none on that was there before the comment:
/// not the one it names, nor one it does not, which a second comment names.
/// The first comment stays the one that counts for the polls after it.
#[test]
fn a_label_from_before_the_comment_comes_off_when_the_host_clock_is_behind() {
    let site = tehas_core::time::now() + 600;
    let named = (READY, Some(site - 100));
    let unnamed = (crate::decide::BLOCKED, Some(site - 5));
    let mut t = world();
    plan_row(&t, waiting());
    carries_since(&mut t, &[named]);
    t.fail("send", r#"{"type":"Mark"|stops-before"#);
    killed(&mut t);
    nothing_fails(&t);
    assert_eq!(comments(&t).len(), 1);
    reads_from(&mut t, &site_with(Some(site), &[named, unnamed]));
    t.fail("store", "plan-end 7 --close");
    let a = poll(&mut t);
    let w = t.writes();
    for (label, _) in [named, unnamed] {
        assert!(
            w.contains(&marked(7, label, false)),
            "{label}: {:?} {w:?}",
            a.log
        );
    }
    let said = comments(&t);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains(&format!("Tehas took `{READY}` off this issue, so")));
    let late = format!("Tehas took `{}` off this issue as well.", unnamed.0);
    assert!(said[1].starts_with(&late), "{said:?}");
    nothing_fails(&t);
    let newer = [(READY, Some(site + 60))];
    reads_from(&mut t, &site_with(Some(site), &newer));
    poll(&mut t);
    let since = t.writes()[w.len()..].to_vec();
    assert!(!since.contains(&marked(7, READY, false)), "{since:?}");
    assert_eq!(comments(&t).len(), 2);
    assert!(closed(&t), "{since:?}");
}

/// Where nothing shows when the comment was made, nothing shows a label to be
/// newer: it comes off, and that is told once. So it is when the comment is
/// gone, when the site refuses to read it, and for an ending that names none.
#[test]
fn a_label_comes_off_when_the_time_of_the_comment_is_not_known() {
    use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op};
    let now = tehas_core::time::now();
    for case in ["gone", "refused", "no id"] {
        let mut t = world();
        plan_row(&t, waiting());
        carries_since(&mut t, &[(READY, Some(now - 100))]);
        t.fail("store", "plan-end 7 --close");
        poll(&mut t);
        let before = t.writes().len();
        let said = (case != "gone").then_some(now);
        let site = site_with(said, &[(READY, Some(now + 60))]);
        reads_from(&mut t, &site);
        if case == "refused" {
            let refusal = Fault::Refused(tehas_ports::Refusal::Unsupported);
            let by_id = Op::Blueprints(BlueprintsOp::CommentsById);
            reads_site(
                &mut t,
                &Faulty::new(FakeSite::new(&site)).on(by_id, refusal),
            );
        }
        if case == "no id" {
            let out = Home::new(&t.w.home).plan_file(7, ".out");
            let mut kept: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
            let over = kept["over"].as_object_mut().unwrap();
            assert_eq!(over.remove("comment"), Some(json!("4001")));
            fs::write(&out, kept.to_string()).unwrap();
        }
        poll(&mut t);
        nothing_fails(&t);
        poll(&mut t);
        let w = t.writes()[before..].to_vec();
        assert!(w.contains(&marked(7, READY, false)), "{case}: {w:?}");
        assert!(closed(&t), "{case}: {w:?}");
        let said = comments(&t);
        assert_eq!(said.len(), 2, "{case}: {said:?}");
        let late = format!("Tehas took `{READY}` off this issue as well.");
        assert!(said[1].starts_with(&late), "{case}: {said:?}");
    }
}

/// Where the comment gives no time, the second one names a label by the time it
/// was put on. A person who puts it on again after that keeps it. One whose
/// time shows only later could be either: it comes off, and that is told.
#[test]
fn a_label_put_on_again_after_the_second_comment_stays() {
    let now = tehas_core::time::now();
    for (first, stays) in [(Some(now - 60), true), (None, false)] {
        let mut t = world();
        plan_row(&t, waiting());
        t.fail("store", "plan-end 7 --close");
        poll(&mut t);
        // The comment is gone from the site.
        reads_from(&mut t, &site_with(None, &[(READY, first)]));
        for _ in 0..2 {
            poll(&mut t);
            assert_eq!(comments(&t).len(), 2, "{first:?}");
        }
        let before = t.writes().len();
        nothing_fails(&t);
        reads_from(&mut t, &site_with(None, &[(READY, Some(now + 60))]));
        let a = poll(&mut t);
        let w = t.writes()[before..].to_vec();
        assert_eq!(!w.contains(&marked(7, READY, false)), stays, "{w:?}");
        assert!(closed(&t), "{first:?}: {w:?}");
        assert_eq!(comments(&t).len(), if stays { 2 } else { 3 }, "{first:?}");
        let said = a.log.iter().any(|l| l.contains("so it stays"));
        assert_eq!(said, stays, "{:?}", a.log);
    }
}

/// While the comment cannot be read, an end tried again takes nothing off and
/// the open session holds every start. It goes on once the comment reads. With
/// no label to judge by it, it is not read.
#[test]
fn an_end_tried_again_waits_for_the_time_of_its_comment() {
    use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op};
    let now = tehas_core::time::now();
    let by_id = Op::Blueprints(BlueprintsOp::CommentsById);
    for (labels, waits) in [
        (vec![(READY, Some(now + 60))], true),
        (vec![(READY, None)], false),
        (vec![], false),
    ] {
        let mut t = world();
        plan_row(&t, waiting());
        t.fail("send", r#"{"type":"Unmark""#);
        poll(&mut t);
        nothing_fails(&t);
        let site = site_with(Some(now), &labels);
        let faulty = Faulty::new(FakeSite::new(&site)).on(by_id, Fault::Unreachable);
        reads_site(&mut t, &faulty);
        let before = t.writes().len();
        let a = poll(&mut t);
        assert_eq!(faulty.calls(by_id), u32::from(waits), "{labels:?}");
        assert_eq!(closed(&t), !waits, "{labels:?}: {:?}", a.log);
        if !waits {
            continue;
        }
        let w = t.writes()[before..].to_vec();
        assert!(!w.iter().any(|c| c.starts_with("send ")), "{w:?}");
        let line = "WARN: the comment on the end of the planning session of #7 could not be read";
        let told = a.log.iter().find(|l| l.starts_with(line)).expect(line);
        let out = format!("take `{READY}` off the issue or delete that comment");
        assert!(told.ends_with(&out), "{told}");
        reads_from(&mut t, &site);
        poll(&mut t);
        let w = t.writes()[before..].to_vec();
        assert!(closed(&t), "{w:?}");
        assert!(!w.contains(&marked(7, READY, false)), "{w:?}");
    }
}

/// What the record does not show to be newer than the comment starts nothing,
/// and a second comment names it, once however often the end is tried again.
#[test]
fn an_approval_that_is_not_shown_to_be_newer_comes_off_and_is_told() {
    let now = tehas_core::time::now();
    for (label, at, first) in [
        // Given while the comment did not go.
        (crate::decide::BLOCKED, Some(now - 5), READY),
        // The same label, and the record has no event of it.
        (READY, None, READY),
    ] {
        let mut t = world();
        plan_row(&t, waiting());
        carries_since(&mut t, &[(first, Some(now - 100))]);
        t.fail("send", r#"{"type":"TicketNote""#);
        poll(&mut t);
        nothing_fails(&t);
        reads_from(&mut t, &site_with(Some(now), &[(label, at)]));
        approved_on_the_host(&t, &[now - 5]);
        t.fail("send", r#"{"type":"Unmark""#);
        let before = comments(&t).len();
        for _ in 0..2 {
            poll(&mut t);
        }
        nothing_fails(&t);
        poll(&mut t);
        let said = comments(&t)[before..].to_vec();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].contains(&format!("Tehas took `{first}` off this issue, so")));
        assert!(
            said[1].starts_with(&format!(
                "Tehas took `{label}` and the approval of `tehas start` off this issue as well."
            )),
            "{said:?}"
        );
        let w = t.writes();
        assert!(w.contains(&marked(7, label, false)), "{w:?}");
        let undo = format!("store approval-record 7 --undo --at {}", now - 5);
        assert!(w.contains(&undo), "{w:?}");
        assert!(closed(&t), "{w:?}");
    }
}

/// While the record of the labels cannot be read, an end tried again takes
/// nothing off and the open session holds every start. One that is longer than
/// a read holds is a record that does not show it.
#[test]
fn an_end_tried_again_waits_for_the_record_of_the_labels() {
    use tehas_ports::fake::{Fault, Op, TicketsOp};
    for (fault, waits) in [(Fault::Unreachable, true), (Fault::Cut, false)] {
        let mut t = world();
        plan_row(&t, waiting());
        carries(&mut t, &[READY]);
        t.fail("send", r#"{"type":"Unmark""#);
        poll(&mut t);
        nothing_fails(&t);
        let site = open_issues().ticket(7, |i| i.mark(mark(READY)));
        let faulty = tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(&site))
            .on(Op::Tickets(TicketsOp::History), fault);
        reads_site(&mut t, &faulty);
        let before = t.writes().len();
        let a = poll(&mut t);
        let off = t.writes()[before..].contains(&marked(7, READY, false));
        assert_eq!((off, closed(&t)), (!waits, !waits), "{:?}", a.log);
        assert_eq!(comments(&t).len(), if waits { 1 } else { 2 });
    }
}

/// While the end is not said, or what is on the issue could not be read, the
/// session stays open and with it holds every start.
#[test]
fn an_end_that_could_not_be_said_leaves_the_session_open() {
    let mut t = world();
    plan_row(&t, waiting());
    carries(&mut t, &[READY]);
    t.fail("send", r#"{"type":"TicketNote""#);
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(a.log.contains(&"WARN: the end of the planning session of #7 could not be said; the next poll tries again".to_string()), "{:?}", a.log);
    let stays = |t: &World| {
        let w = t.writes();
        assert!(
            !w.contains(&"store plan-end 7 --close".to_string()),
            "{w:?}"
        );
        assert!(!w.contains(&marked(7, READY, false)), "{w:?}");
    };
    stays(&t);
    let mut t = world();
    plan_row(&t, waiting());
    t.fail("store", "approval-hosts");
    t.apply(json!([{"plan_post": 7}]));
    stays(&t);
    assert!(!t.writes().iter().any(|c| noted(c, None)));
}

/// An issue that is not there is told of once a session and not at each poll.
/// The session stays open, and what its last turn left stays as it was.
#[test]
fn an_issue_that_cannot_be_read_is_told_of_once() {
    for out in [None, Some(json!({"session": "s-1", "text": "Read this."}))] {
        let mut t = world();
        let mut row = waiting();
        row["comment_id"] = Value::Null;
        plan_row(&t, row);
        if let Some(out) = &out {
            left(&t, &out.to_string());
        }
        reads_from(&mut t, &tehas_ports::fake::World::new());
        let logs = [poll(&mut t).log, poll(&mut t).log];
        let line = "WARN: the labels of #7 could not be read, so its session is not ended yet";
        assert_eq!(logs.concat(), [line]);
        assert!(!closed(&t));
        carries(&mut t, &[]);
        poll(&mut t);
        assert_eq!(over(&t).contains("Read this."), out.is_some());
    }
}

/// A session that the planner lost is collected again at each poll, and is told
/// of once all the same.
#[test]
fn a_lost_session_whose_issue_cannot_be_read_is_told_of_once() {
    let mut t = world();
    let mut row = waiting();
    row["running"] = json!(true);
    row["lost"] = json!(true);
    plan_row(&t, row);
    // What the turn that was cut off left is no outcome.
    left(&t, r#"{"session": "s-1", "text": "Half a word"}"#);
    reads_from(&mut t, &tehas_ports::fake::World::new());
    let mut collected = || t.apply(json!([{"plan_collect": 7}])).log;
    let logs = [collected(), collected(), collected()].concat();
    let line = "WARN: the labels of #7 could not be read, so its session is not ended yet";
    assert_eq!(logs.iter().filter(|l| *l == line).count(), 1, "{logs:?}");
    assert!(!closed(&t));
    carries(&mut t, &[]);
    t.apply(json!([{"plan_collect": 7}]));
    assert!(!over(&t).contains("Half a word"));
}

/// An outcome that does not read is left as it is: the line comes again.
#[test]
fn an_outcome_that_does_not_read_is_kept_while_the_issue_is_not_read() {
    let mut t = world();
    plan_row(&t, waiting());
    left(&t, "not json");
    reads_from(&mut t, &tehas_ports::fake::World::new());
    for _ in 0..2 {
        assert_eq!(poll(&mut t).log.len(), 1);
    }
    let out = Home::new(&t.w.home).plan_file(7, ".out");
    assert_eq!(fs::read_to_string(out).unwrap(), "not json");
}

/// The comment is kept before it goes, and with nothing kept no comment goes.
/// One that did not go is made to the letter by the next poll; where it cannot
/// be kept that it went, it is made once more.
#[test]
fn a_comment_goes_only_as_it_is_kept() {
    let mut t = world();
    plan_row(&t, waiting());
    carries(&mut t, &[READY]);
    let out = Home::new(&t.w.home).plan_file(7, ".out");
    let was = json!({"session": "s-1", "text": "Read this."});
    fs::write(&out, was.to_string()).unwrap();
    // A directory of the name the outcome is written under stops it.
    let new = Home::new(&t.w.home).plan_file(7, ".out.new");
    fs::create_dir_all(&new).unwrap();
    poll(&mut t);
    assert_eq!(comments(&t), Vec::<String>::new());
    assert!(!closed(&t));
    fs::remove_dir_all(&new).unwrap();
    t.fail("send", r#"{"type":"TicketNote""#);
    poll(&mut t);
    nothing_fails(&t);
    let kept: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(kept["text"], "Read this.");
    let tried = comments(&t);
    assert_eq!(kept["over"]["say"], json!(tried[0]));
    // The label is gone since, and the comment is what was kept.
    carries(&mut t, &[]);
    poll(&mut t);
    assert_eq!(comments(&t), [&tried[..], &tried[..]].concat());
    assert!(closed(&t));
}

/// What `tehas:refine` does is told once. A comment that was not written is on
/// no record, and with no record no comment goes.
#[test]
fn what_the_label_does_is_told_once() {
    let mut t = world();
    let file = Home::new(&t.w.home).refine_said(7);
    let tell = || json!([{"refine_said": true, "issue": 7, "say": "It starts nothing."}]);
    // A file of the name the records stand under stops them.
    let dir = file.parent().unwrap().to_path_buf();
    fs::write(&dir, "").unwrap();
    let a = t.apply(tell());
    assert_eq!(comments(&t), Vec::<String>::new());
    assert!(
        a.log[0].starts_with("WARN: could not write "),
        "{:?}",
        a.log
    );
    fs::remove_file(&dir).unwrap();
    t.fail("send", r#"{"type":"TicketNote""#);
    t.apply(tell());
    assert!(crate::read::host::refine_told(&t.w.home).is_empty());
    nothing_fails(&t);
    let before = comments(&t).len();
    t.apply(tell());
    assert_eq!(crate::read::host::refine_told(&t.w.home), [7]);
    t.apply(tell());
    assert_eq!(comments(&t).len(), before + 1);
}

/// A turn that was running: it is recorded, its words are in the ending
/// comment, and nothing of it is asked, filed or written on the issue.
#[test]
fn a_turn_that_ended_well_says_its_words_and_asks_nothing() {
    let mut t = world();
    let mut row = waiting();
    row["comment_id"] = Value::Null;
    clear_plan(&mut t, row);
    let plan = format!("Drafted.\n\n### {PLAN_TITLE}\n\n{PLAN_BODY}");
    let out = json!({"session": "s-2", "text": plan, "clear": true,
        "question": {"question": "Tick.", "options": [{"label": TICK}]}});
    turn_ended(&t, 7, "0", out);
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(a.log.contains(&"done planning #7 turn=2 rc=0".to_string()));
    assert_eq!(over(&t), format!("{ENDED}\n\nThe plan it drafted follows and was not filed. To use it, copy it into a new issue or into this one.\n\nThe last words of the session:\n\n{plan}"));
    let w = t.writes();
    assert!(w.iter().any(|c| c.starts_with("store plan-end 7 --turn 2")));
    assert!(!the_record(&t).exists());
}

#[test]
fn a_turn_that_failed_says_why() {
    for (row, rc, out, says) in [
        (
            waiting(),
            "1",
            json!({"session": "s-1", "why": "the model did not answer"}),
            "Its last turn did not finish: it exited with status 1: the model did not answer.",
        ),
        (
            json!({"turns": 0, "session": null, "label": REFINE, "by": "alice"}),
            "1",
            json!({"why": "the model did not answer"}),
            "Its first turn did not finish: the runner exited with status 1.",
        ),
    ] {
        let mut t = world();
        let mut row = row;
        row["comment_id"] = Value::Null;
        plan_row(&t, row);
        turn_ended(&t, 7, rc, out);
        t.apply(json!([{"plan_collect": 7}]));
        let said = over(&t);
        assert!(said.contains(says), "{said}");
        assert!(said.contains("dispatch-plan-7.log"), "{said}");
        // Those are Tehas's words, not the session's.
        assert!(!said.contains("The last words of the session:"), "{said}");
    }
}

#[test]
fn a_session_that_the_planner_lost_ends_the_same_way() {
    let mut t = world();
    plan_row(&t, waiting());
    turn_ended(&t, 7, "1", json!({"session": "s-1", "lost": true}));
    t.apply(json!([{"plan_collect": 7}]));
    over(&t);
}

/// The poll that collects a turn again leaves the ending an earlier poll kept.
#[test]
fn a_turn_collected_again_does_not_say_its_end_twice() {
    for cut_off in [false, true] {
        let mut t = world();
        plan_row(
            &t,
            json!({"turns": 0, "session": null, "label": REFINE, "by": "alice", "running": true}),
        );
        turn_ended(&t, 7, "1", json!({"why": "the model did not answer"}));
        if cut_off {
            fs::remove_file(Home::new(&t.w.home).plan_file(7, ".rc")).unwrap();
        }
        t.fail("store", "plan-end 7 --close");
        t.apply(json!([{"plan_collect": 7}]));
        nothing_fails(&t);
        t.apply(json!([{"plan_collect": 7}]));
        over(&t);
    }
}

/// A turn that never ran, taken back while it waited for its token or refused
/// its lock, ends its session the same way: what waited behind it comes off.
#[test]
fn a_turn_that_did_not_run_ends_its_session_and_starts_nothing() {
    for refused in [false, true] {
        let mut t = world();
        let mut row = waiting();
        row["running"] = json!(true);
        plan_row(&t, row);
        carries(&mut t, &[READY, PLANNING]);
        let file = |end| Home::new(&t.w.home).plan_file(7, end);
        if refused {
            fs::write(file(".refused"), "plan\0--session\0s-1\0").unwrap();
        } else {
            let rc = tehas_core::exit::plan::WITHDRAWN.to_string();
            fs::write(file(".rc"), rc).unwrap();
        }
        t.apply(json!([{"plan_collect": 7}]));
        let said = over(&t);
        assert!(
            said.contains(&format!("Tehas took `{READY}` off this issue")),
            "{said}"
        );
        assert!(!t.w.status_due, "a unit was started");
    }
}
