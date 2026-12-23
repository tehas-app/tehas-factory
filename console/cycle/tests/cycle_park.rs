//! A park by a provider outage or a failure, the marker of a park, the park
//! question, and what is reduced before it is posted.

mod common;

use common::{count_lines, has, issue_answer, lacks, said, site_of, through, Tried, World};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, Live};
use tehas_cycle::end_failed::Failure;
use tehas_ports::fake::{
    BlueprintsOp, Clock, FakeSite, Fault, Faulty, Op, TicketsOp, World as FakeWorld,
};
use tehas_ports::{At, LastAttemptMarker, Marker, Outcome, Refusal};

/// The cycles that ran: launched with the served fake answering their calls,
/// the recorder of a denial standing where the gh on the PATH would be.
fn serve(w: &mut World, world: &FakeWorld) -> (Served, Arc<Faulty<FakeSite>>) {
    let site = Arc::new(Faulty::new(FakeSite::new(world)));
    let served = Served::temp(site.clone()).expect("the sockets bind");
    let (name, dir) = served.env();
    w.env(name, &dir.to_string_lossy());
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    fs::create_dir_all(w.home.join("libexec")).unwrap();
    fs::write(w.home.join("libexec/tehas-adapter"), "").unwrap();
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    tehas_core::testing::write_exe(w.t().join("bin/gh"), recorder).unwrap();
    (served, site)
}

/// #7 as the site holds it: running, with a change of the bot on `branch`
/// and another of its own, as the cases' site holds them.
fn plain_world(branch: &str) -> FakeWorld {
    FakeWorld::new()
        .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(tehas_ports::Mark::State(tehas_ports::State::Running))
        })
        .change(9, branch, |c| c.body("Fixes #7"))
        .change(347, "feature/issue-7-b", |c| c.body("Fixes #7"))
}

/// What a launched report wrote to the site, all of it: the note and
/// comment bodies and the marks, one write per line.
fn dump(world: &FakeWorld) -> String {
    world
        .wrote()
        .into_iter()
        .map(|x| format!("{:?}", x.what))
        .collect::<Vec<_>>()
        .join("\n")
}

const OUTAGE: &str = r#"{"kind":"dispatch-failed-provider","step":"adversarial","at":2,"providerMessage":"Connection error."}"#;
const LOG: &str = r#"echo "{}" >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl""#;
/// 2026-01-01T00:00:00Z.
const NEW_YEAR: u64 = 1_767_225_600;
/// 2026-10-24T12:00:00Z.
const DECIDED: u64 = 1_792_843_200;

/// A handoff at `cap`, and the failure the runner named before it, which
/// tehas work wrote into the progress as a schema 5 run does.
fn capped(w: &World, cap: &str, failure: &str) {
    w.ended("handoff", "handoff", "feature/issue-7-x", "");
    w.entry(|e| e["cap"] = json!(cap));
    let f: Value = serde_json::from_str(failure).unwrap();
    let reason = f["providerMessage"]
        .as_str()
        .or(f["errorTail"].as_str())
        .unwrap_or("");
    let kind = match f["kind"].as_str() {
        Some("dispatch-failed-provider") => json!("provider"),
        _ => f["kind"].clone(),
    };
    let mut fail = serde_json::Map::new();
    for (k, v) in [
        ("kind", kind),
        ("step", f["step"].clone()),
        ("role", f["role"].clone()),
        ("cause", f["cause"].clone()),
    ] {
        if !v.is_null() {
            fail.insert(k.into(), v);
        }
    }
    w.progress(json!({"roles": [], "reason": reason, "failure": fail,
        "from": {"roles": "result", "failure": "result"}}));
}

/// The unit's start, on alice's approval.
fn from_unit(w: &mut World, how: &str, at: u64, extra: &[&str]) {
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", how, at, extra);
}

/// The park's fields named, as one array.
fn park_of(w: &World, keys: &[&str]) -> Value {
    let p = w.park();
    Value::Array(keys.iter().map(|k| p[*k].clone()).collect())
}

fn count(text: &str, needle: &str) -> usize {
    text.lines().filter(|l| l.contains(needle)).count()
}

fn starts(text: &str, prefix: &str) -> usize {
    text.lines().filter(|l| l.starts_with(prefix)).count()
}

/// A handoff no pull request carries.
fn handed_off(w: &World, cap: &str, failure: &str) {
    capped(w, cap, failure);
    w.entry(|e| {
        e["handoff"] = json!({"channel": "host",
            "body": "<!-- pi-rukas:handoff issue=7 cap=fix-pass-park -->\n## Cap hit\nThe branch is consolidated locally, not pushed."})
    });
}

/// The failure of a schema 5 run as tehas work writes it into the progress.
fn failed(w: &World, cap: &str, kind: &str, reason: &str) {
    w.ended("handoff", "handoff", "feature/issue-7-x", "");
    w.entry(|e| e["cap"] = json!(cap));
    w.progress(json!({"roles": [], "reason": reason,
        "failure": {"kind": kind, "step": "develop", "role": "developer", "cause": ""},
        "from": {"roles": "result", "failure": "result"}}));
}

/// A park whose failure the result gives: step develop, its kind and cause.
fn park_failed(w: &World, cap: &str, reason: &str) {
    w.ended("handoff", "develop", "feature/x", cap);
    w.entry(|e| e["parkReason"] = json!(reason));
    w.fx(
        "progress.json",
        r#"{"roles":[],"reason":"3 tests failed","failure":{"kind":"verify-failed","step":"develop","role":"developer","cause":"exit-1"},"from":{"roles":"result","failure":"result"}}"#,
    );
}

/// The park markers beside the notes `said` says, each with its fields.
fn park_markers(said: &str) -> Vec<String> {
    let re = Regex::new(r"Park\([^)]*\)").unwrap();
    said.lines()
        .filter(|l| l.starts_with("markers: "))
        .flat_map(|l| {
            re.find_iter(l)
                .map(|m| m.as_str().to_string())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The sig of each park marker, one a line.
fn park_sig(said: &str) -> String {
    let re = Regex::new(r" sig=([0-9a-f]{64})\)$").unwrap();
    park_markers(said)
        .iter()
        .filter_map(|m| re.captures(m).map(|c| c[1].to_string()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The kinds of our markers beside each note that has any, one entry a note.
fn marker_kinds(said: &str) -> Vec<String> {
    let re = Regex::new(r"(?:^|, )([A-Za-z]+)\(").unwrap();
    said.lines()
        .filter_map(|l| l.strip_prefix("markers: "))
        .map(|l| {
            re.captures_iter(l)
                .map(|c| c[1].to_string())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect()
}

/// Only the factory's own markers are posted: these beside the notes, and
/// none in any text, whole or broken.
#[track_caller]
fn own_markers_only(said: &str, kinds: &[&str]) {
    assert_eq!(marker_kinds(said), kinds, "{said}");
    let texts: Vec<&str> = said
        .lines()
        .filter(|l| !l.starts_with("markers: ") && l.contains("<!--"))
        .collect();
    assert!(texts.is_empty(), "{texts:?}");
}

/// #7's report in process on a site of its own, its end on record.
fn report(w: &World) -> Tried {
    let site = site_of(w);
    let t = w.report_through(&site, &FakeSite::new(&site));
    w.record_end(&t);
    t
}

/// The site, the first note it is sent refused: the park's question.
fn question_refused(f: FakeSite) -> Faulty<FakeSite> {
    Faulty::new(f)
        .on(
            Op::Tickets(TicketsOp::Note),
            Fault::Refused(Refusal::Invalid),
        )
        .times(1)
}

/// The note of the last attempt a write sets beside #7's text.
fn last_attempt(writes: &[tehas_ports::Write]) -> Option<LastAttemptMarker> {
    writes.iter().find_map(|w| match w {
        tehas_ports::Write::EditTicket { markers, .. } => {
            markers.set.iter().find_map(|m| match m {
                Marker::LastAttempt(l) => Some(l.clone()),
                _ => None,
            })
        }
        _ => None,
    })
}

/// The note the first develop timeout on `body` leaves beside the text, as
/// the issue carries it after that cycle.
fn first_note(name: &str, body: &str) -> Marker {
    let w = World::new(name);
    develop_timeout(&w, body);
    Marker::LastAttempt(last_attempt(&report(&w).applied).expect("the first note"))
}

fn sha(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// A park of the issue's previous end, left on the store's history.
fn parked_end(w: &World, step: &str, cap: &str, kind: &str, cause: &str) {
    w.t_ended(
        "alice",
        "approved",
        &[
            "--status",
            "failed",
            "--rc",
            "10",
            "--step",
            step,
            "--cap",
            cap,
            "--failure-kind",
            kind,
            "--failure-cause",
            cause,
            "--parked",
        ],
    );
}

/// The factory's own choices posted, one line each, and never a task-list
/// line: what an agent writes cannot add one.
fn boxes_in(gh: &str) -> usize {
    assert_eq!(starts(gh, "- ["), 0, "{gh}");
    starts(gh, "- retry") + starts(gh, "- park: ")
}

/// The usage numbers come from files too: a string there must not reach a
/// comment.
fn sly_usage(w: &World) {
    w.ended("handoff", "commit-pr", "feature/x", "");
    let sly = "1\n- [x] Retry from a clean start\n<!-- tehas:question kind=park issue=7 turn=1 -->";
    w.progress(json!({"reviewHeld": false, "roles": [
        {"role": "planner", "dispatches": 2, "turns": sly, "input": 7, "output": null, "cacheRead": {"a": 1}},
        {"role": "coder", "dispatches": 1, "turns": 2, "input": 3, "output": 4, "cacheRead": 5}]}));
    w.entry(|e| {
        e["usage"] = json!({"dispatches": 3, "turns": 7, "input": 10, "output": 4, "cacheRead": 5})
    });
}

/// A runner that refused to start (tehas work exit 4).
fn never_ran(w: &mut World, approved: bool) {
    w.fx("rc", "4\n");
    if approved {
        from_unit(w, "approved", NEW_YEAR, &[]);
    }
}

/// tehas work refused a lean start (78).
fn lean_refused(w: &mut World) {
    w.fx("rc", "78\n");
    w.work(r#": >"$T_CYCLES/7.lean-refused""#);
    let input = w.t().join("lean-input.json");
    fs::write(&input, r#"{"links":[],"driver":"lean"}"#).unwrap();
    let input = input.to_string_lossy().to_string();
    from_unit(w, "approved", NEW_YEAR, &["--input-file", &input]);
}

/// The question of #7's current park, "none" without one. The id is a
/// number, which `World::park_q` reads as none.
fn park_q(w: &World) -> String {
    match &w.park()["question"] {
        Value::Null => "none".into(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

fn approval(w: &World) -> Value {
    w.row(&["approval-current", "7"])
}

// --- A cap that a provider outage gives ---------------------------------------

#[test]
fn a_handoff_that_reached_no_comment_is_said_in_the_log() {
    let w = World::new("park-lost");
    handed_off(
        &w,
        "verify-timeout:develop",
        r#"{"kind":"dispatch-failed","at":2,"errorTail":"exit 1"}"#,
    );
    w.work(LOG);
    // The question and the comment in its place: the site takes neither.
    let site = site_of(&w);
    let t = w.report_through(
        &site,
        &Faulty::new(FakeSite::new(&site)).on(
            Op::Tickets(TicketsOp::Note),
            Fault::Refused(Refusal::Invalid),
        ),
    );
    has(&said(&t.sent), "pi-rukas:handoff issue=7 cap=");
    assert_eq!(said(&t.applied).matches("note: ").count(), 0);
    has(
        &w.report_log(),
        "WARN: the handoff of #7 reached no comment: it is only in the run log",
    );
    assert!(!t.written.handed_off);
    assert_eq!(
        t.written.handoff_failed,
        Some(Failure::Answered(Outcome::Refused(Refusal::Invalid)))
    );
    assert!(!t.written.handoff_maybe);
}

#[test]
fn a_cycle_with_no_handoff_warns_of_no_lost_handoff() {
    let mut w = World::new("park-nohandoff");
    capped(
        &w,
        "step-failed:develop",
        r#"{"kind":"dispatch-failed","at":2,"errorTail":"exit 1"}"#,
    );
    w.work(LOG);
    let (_served, _site) = serve(&mut w, &plain_world("feature/issue-7-x"));
    let r = w.run7();
    lacks(&r.out, "reached no comment");
}

#[test]
fn the_park_comment_names_the_results_failure_and_not_for_a_caps_own_rule() {
    let w = World::new("park-names");
    failed(&w, "step-failed:develop", "process", "child exited 1");
    has(
        &w.report_said(),
        "It failed: kind `process`, role `developer`: child exited 1.",
    );
    for reason in ["round-cap", "the driver stopped"] {
        let w = World::new("park-names-cap");
        failed(&w, "round-cap", "cap", reason);
        let said = w.report_said();
        has(&said, "Tehas cycle");
        lacks(&said, "It failed:");
    }
}

fn develop_sig() -> String {
    sha("develop|step-failed:develop||verify-failed|exit-1")
}

#[test]
fn the_plain_comment_when_the_boxes_cannot_be_posted_carries_the_same_marker() {
    let (_, applied, _) = through(
        "park-plain-marker",
        |w| park_failed(w, "step-failed:develop", ""),
        question_refused,
    );
    // The question is not on the issue; the plain comment is, with the
    // park's marker alone.
    assert_eq!(marker_kinds(&applied), ["Park"]);
    has(&applied, "To retry, apply");
    assert_eq!(
        park_markers(&applied),
        [format!(
            "Park(blueprint=7 step=develop kind=verify-failed provider=false sig={})",
            develop_sig()
        )]
    );
}

#[test]
fn a_park_that_repeats_the_issues_previous_end_says_so_with_the_step_and_the_cap() {
    let w = World::new("park-repeats");
    park_failed(&w, "step-failed:develop", "");
    assert_eq!(count(&w.report_said(), "repeats the one before it"), 0);
    // The park before this one, left on the same store by the cycle above.
    let said = w.report_said();
    assert_eq!(count(&said, "repeats the one before it"), 1);
    has(&said, "number 1 of the parks in a row that stopped at step `develop` on the cap `step-failed:develop`");
    has(&said, "change the issue first");
}

#[test]
fn a_park_that_does_not_repeat_the_end_before_it_says_nothing_of_a_run() {
    let w = World::new("park-norun");
    park_failed(&w, "verify-failed:develop", "");
    w.report_said();
    park_failed(&w, "step-failed:develop", "");
    // Another cap before: no run, and the count starts again.
    assert_eq!(count(&w.report_said(), "repeats the one before it"), 0);
    park_failed(&w, "step-failed:develop", "");
    assert_eq!(count(&w.report_said(), "repeats the one before it"), 1);
    // A merge between two parks alike breaks the run.
    let w = World::new("park-norun-merge");
    park_failed(&w, "step-failed:develop", "");
    w.report_said();
    w.ended("merged", "review", "feature/x", "");
    w.merged_pr();
    w.fx("rc", "0\n");
    w.report_said();
    // The merged pull request is gone from the branch's answer: the next
    // cycle is a park again.
    fs::remove_file(w.fx.join("pr.txt")).unwrap();
    park_failed(&w, "step-failed:develop", "");
    let said = w.report_said();
    has(&said, "Tehas cycle stopped");
    assert_eq!(count(&said, "repeats the one before it"), 0);
}

#[test]
fn a_park_of_a_provider_outage_never_says_it_repeats_a_run() {
    let w = World::new("park-outage-run");
    capped(&w, "step-failed:adversarial", OUTAGE);
    parked_end(&w, "handoff", "step-failed:adversarial", "", "");
    let said = w.report_said();
    has(&said, "Tehas cycle parked by a provider outage");
    assert_eq!(count(&said, "repeats the one before it"), 0);
}

#[test]
fn two_parks_with_the_same_facts_have_the_same_sig_a_different_cap_a_different_one() {
    let w = World::new("park-sig1");
    park_failed(&w, "step-failed:develop", "");
    let first = park_sig(&w.report_said());
    assert_eq!(first.len(), 64);
    let w = World::new("park-sig2");
    park_failed(&w, "step-failed:develop", "");
    assert_eq!(park_sig(&w.report_said()), first);
    let w = World::new("park-sig3");
    park_failed(&w, "verify-failed:develop", "");
    let said = w.report_said();
    assert_eq!(park_markers(&said).len(), 1);
    assert_ne!(park_sig(&said), first, "a different cap gave the same sig");
}

#[test]
fn a_provider_outage_says_so_in_the_marker_with_the_kind_of_its_failure() {
    let w = World::new("park-outage-marker");
    capped(&w, "step-failed:adversarial", OUTAGE);
    has(
        &park_markers(&w.report_said()).join("\n"),
        "Park(blueprint=7 step=handoff kind=provider provider=true sig=",
    );
}

#[test]
fn a_cycle_that_left_a_pull_request_leaves_no_park_on_record_and_an_earlier_one_is_not_current() {
    let mut w = World::new("park-pr");
    // An earlier attempt parked by an outage, with its question on record.
    w.t_ended("alice", "approved", &["--provider", "--parked"]);
    w.t_park("provider-outage", "4001", &[]);
    assert_eq!(park_of(&w, &["automatic", "question"]), json!([true, 4001]));
    w.ended("handoff", "commit-pr", "feature/x", "");
    let (_served, _site) = serve(&mut w, &plain_world("feature/x"));
    w.run7();
    assert_eq!(w.park(), Value::Null);
    assert_eq!(
        w.row(&["question-known", "7", "--id", "4001"])["known"],
        false
    );
}

#[test]
fn a_cycle_that_stops_asks_what_to_do_next_with_boxes() {
    let w = World::new("park-boxes");
    let said = w.report_said();
    has(&said, "mark State(NeedsPerson)\nunmark State(Running)");
    // The question's mark is a write of its own, after the park's.
    has(&said, "unmark State(Running)\nnote: ");
    has(&said, "\nmark State(Question)");
    assert_eq!(count_lines(&said, "mark State(Question)"), 1);
    has(&said, "- retry-text: Retry with the issue text only");
    // The question is a note with its marker beside it, after the park's.
    has(
        &said,
        "\nmarkers: Park(blueprint=7 step= kind= provider=false sig=",
    );
    has(
        &said,
        "), Question(kind=Park blueprint=7 turn=1)\nmark State(Question)",
    );
}

#[test]
fn a_cycle_on_an_image_that_gives_a_retry_the_comments_offers_the_comments_retry() {
    let w = World::new("park-comments");
    w.work(r#"echo native >"$T_CYCLES/7.comments""#);
    let said = w.report_said();
    has(&said, "- retry: Retry with the issue and all its comments");
    has(&said, "- retry-text: Retry with the issue text only");
    has(
        &said,
        "given what allowed accounts wrote on this issue and on its pull requests",
    );
    let w = World::new("park-comments2");
    let said = w.report_said();
    has(&said, "- retry-text: Retry with the issue text only");
    lacks(&said, "Retry with the issue and all its comments");
}

#[test]
fn the_host_keeps_the_id_of_the_park_question_it_posted_as_the_question_of_this_park() {
    let w = World::new("park-keeps-id");
    report(&w);
    assert_eq!(park_q(&w), "4002");
    let q = w.row(&["question-known", "7", "--id", "4002"]);
    assert_eq!(
        json!([q["known"], q["kind"], q["answered"]]),
        json!([true, "park", false])
    );
    assert_eq!(park_of(&w, &["attempt", "reason"]), json!([1, "unknown"]));
}

/// A comment id that is no number, as no id GitHub gives is: the store
/// cannot keep it, so the question is not on record and nothing more is said.
#[test]
fn a_question_whose_id_is_no_number_is_not_on_record_and_nothing_more_is_said() {
    let (w, applied, _) = through("park-unnumbered", |w| w.unnumbered(), |f| f);
    assert_eq!(marker_kinds(&applied), ["Park, Question"]);
    assert_eq!(applied.matches("note: ").count(), 1);
    lacks(&applied, "State(Question)");
    let log = w.report_log();
    has(
        &log,
        "WARN: the park question of #7 got a comment id the store cannot keep, so it is not on record and no reply to it counts",
    );
    assert_eq!(count(&log, "WARN"), 1, "{log}");
    assert_eq!(park_q(&w), "none");
    assert_eq!(w.park()["reason"], "unknown");
}

#[test]
fn the_body_of_the_question_goes_when_it_is_posted() {
    let mut w = World::new("park-body-goes");
    let (_served, _site) = serve(&mut w, &plain_world("feature/issue-7-a"));
    w.run7();
    let left = w
        .files(&w.home.join("tmp"))
        .into_iter()
        .filter(|f| f.starts_with("park-question."))
        .count();
    assert_eq!(left, 0);
}

#[test]
fn when_the_question_cannot_be_posted_the_old_comment_is_used_and_no_question_label_is_added() {
    let (w, applied, sent) = through("park-nopost", |_| {}, question_refused);
    assert_eq!(marker_kinds(&sent), ["Park, Question", "Park"]);
    assert_eq!(applied.matches("note: ").count(), 1);
    has(&applied, "note: Tehas cycle stopped without a pull request");
    has(&applied, "To retry, apply");
    lacks(&applied, "State(Question)");
    assert_eq!(park_q(&w), "none");
    // The park is on record all the same: it asks nothing.
    assert_eq!(w.park()["reason"], "unknown");
}

/// A note is looked for among those made since the send: on a site whose
/// clock stands still, a slow host would take its own question for lost.
#[test]
fn the_site_of_a_report_follows_the_hosts_clock() {
    for site in [
        common::site(),
        site_of(&World::new("park-clock")),
        plain_world("feature/x"),
    ] {
        let made = site.now();
        while tehas_core::time::now() <= made.secs() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(site.now() > made);
    }
}

#[test]
fn a_question_github_answered_with_a_5xx_and_took_is_read_back_and_asked() {
    let (w, applied, sent) = through(
        "park-5xx-took",
        |_| {},
        |f| {
            Faulty::new(f)
                .on(
                    Op::Tickets(TicketsOp::Note),
                    Fault::Server { applied: true },
                )
                .times(1)
        },
    );
    // Sent once, read back, and asked: no plain comment after it.
    assert_eq!(sent.matches("note: ").count(), 1);
    assert_eq!(marker_kinds(&applied), ["Park, Question"]);
    lacks(&w.report_log(), "may have been posted");
    assert_eq!(park_q(&w), "4002");
    has(&applied, "mark State(Question)");
}

#[test]
fn a_question_github_answered_with_a_5xx_and_did_not_take_gets_the_plain_comment() {
    let (w, applied, sent) = through(
        "park-5xx-not",
        |_| {},
        |f| {
            Faulty::new(f)
                .on(
                    Op::Tickets(TicketsOp::Note),
                    Fault::Server { applied: false },
                )
                .times(1)
        },
    );
    // The question once, then the plain comment once.
    assert_eq!(marker_kinds(&sent), ["Park, Question", "Park"]);
    assert_eq!(marker_kinds(&applied), ["Park"]);
    lacks(&w.report_log(), "may have been posted");
    assert_eq!(park_q(&w), "none");
}

#[test]
fn a_question_github_answered_with_a_5xx_that_no_read_settles_is_not_posted_again_nor_followed_by_the_plain_comment(
) {
    let (w, _, sent) = through(
        "park-5xx-unknown",
        |_| {},
        |f| {
            Faulty::new(f)
                .on(
                    Op::Tickets(TicketsOp::Note),
                    Fault::Server { applied: true },
                )
                .times(1)
                .on(Op::Blueprints(BlueprintsOp::Comments), Fault::Unreachable)
        },
    );
    assert_eq!(marker_kinds(&sent), ["Park, Question"]);
    has(&w.report_log(), "may have been posted");
    // The row stays open for the poll's read to settle.
    let open = w.store_ok(&["journal-open"]);
    let rows: Vec<Value> = open["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| json!([a["kind"], a["state"]]))
        .collect();
    assert_eq!(rows, [json!(["comment-post", "unknown"])]);
}

#[test]
fn an_outage_park_the_store_would_not_take_does_not_say_tehas_starts_it_again() {
    let mut w = World::new("park-outage-busy");
    capped(&w, "step-failed:adversarial", OUTAGE);
    from_unit(&mut w, "approved", 1_760_000_000, &[]);
    w.store_answers("park", 1, "store: busy #7: the database is locked", 0);
    // The park record is refused by the store; the writes still reach the
    // site, so the park text is read off what the site took. No change of
    // the bot carries this cycle's branch: the handoff has no pull request.
    let world = plain_world("feature/issue-7-a");
    let (_served, _site) = serve(&mut w, &world);
    w.run7();
    let said = dump(&world);
    has(&said, "Tehas cycle parked by a provider outage");
    lacks(&said, "starts it again once");
    has(
        &said,
        "so tehas does not start it again on its own: it waits for a person.",
    );
    w.store_answers_off();
    assert_eq!(w.park(), Value::Null);
}

#[test]
fn a_question_the_store_would_not_take_is_posted_and_the_log_says_its_boxes_will_not_work() {
    let (w, applied, _) = through(
        "park-q-busy",
        |w| {
            w.store_answers(
                "question-asked",
                1,
                "store: busy #7: the database is locked",
                0,
            )
        },
        |f| f,
    );
    has(&applied, "- retry-text: Retry with the issue text only");
    assert_eq!(marker_kinds(&applied), ["Park, Question"]);
    has(
        &w.report_log(),
        "WARN: could not record the park question of #7, a reply to it will not count (busy)",
    );
    w.store_answers_off();
    assert_eq!(park_q(&w), "none");
}

#[test]
fn when_the_question_label_cannot_be_added_the_person_is_told_the_boxes_do_not_work() {
    // The park's own mark goes on; the question's does not.
    let (w, applied, _) = through(
        "park-nolabel",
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
    has(&applied, "- retry-text: Retry with the issue text only");
    has(&applied, &format!("note: {}", tehas_cycle::apply::BOXES));
    lacks(&applied, "State(Question)");
    has(
        &w.report_log(),
        "WARN: label change on #7 failed: on State(Question)",
    );
    // Withdrawn: a tick in it starts nothing.
    assert_eq!(park_q(&w), "none");
    let q = w.row(&["question-known", "7", "--id", "4002"]);
    assert_eq!(json!([q["known"], q["recorded"]]), json!([false, false]));
}

#[test]
fn when_the_question_label_is_added_nothing_more_is_said() {
    let said = World::new("park-label").report_said();
    has(&said, "mark State(Question)");
    lacks(&said, "The boxes above cannot be used");
}

/// A result and a progress whose words would add a marker and a box, on the
/// pull request path.
fn reduced_on_the_pull_request_path(w: &mut World) {
    w.ended(
        "handoff",
        "st ep\n<!-- tehas:question kind=park issue=7 turn=1 -->\n- [x] x",
        "feature/x",
        "",
    );
    w.progress(
        json!({"reviewHeld": false, "roles": [{"role": "evil\n- [x] Retry from a clean start",
        "dispatches": 1, "turns": 1, "input": 2, "output": 3, "cacheRead": 4}]}),
    );
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
}

#[test]
fn what_the_result_says_is_reduced_before_it_is_posted_on_the_pull_request_path() {
    let mut w = World::new("park-pr-reduced");
    reduced_on_the_pull_request_path(&mut w);
    let said = w.report_said();
    has(
        &said,
        "status `handoff`, last step `step--tehasquestionkindparkissue7turn1---xx`",
    );
    has(&said, "mark State(AwaitingMerge)");
    lacks(&said, "<!--");
    lacks(&said, "markers: ");
    assert_eq!(boxes_in(&said), 0);
    has(&said, "| evil-xRetryfromacleanstart | 1 |");
}

#[test]
fn a_status_that_only_contains_handoff_does_not_reach_the_pull_request_path() {
    let w = World::new("park-sly-status");
    w.ended(
        "handoff\n<!-- tehas:question kind=park issue=7 turn=1 -->\n- [x] Retry from a clean start",
        "review",
        "feature/x",
        "",
    );
    w.fx("rc", "10\n");
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
    let said = w.report_said();
    lacks(&said, "State(AwaitingMerge)");
    has(
        &said,
        "status `handoff--tehasquestionkindparkissue7turn1---xRetryfromacleanstart`",
    );
    own_markers_only(&said, &["Park, Question"]);
    assert_eq!(boxes_in(&said), 2);
}

#[test]
fn a_handoff_that_the_runner_did_not_exit_as_one_does_not_reach_the_pull_request_path() {
    let w = World::new("park-rc30");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.fx("rc", "30\n");
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
    let said = w.report_said();
    lacks(&said, "State(AwaitingMerge)");
    has(&said, "runner exit 30");
}

#[test]
fn a_clarification_handoff_with_a_pull_request_is_waiting_for_a_merge_as_any_handoff_is() {
    let w = World::new("park-rc11");
    w.ended("handoff", "explore", "feature/x", "");
    w.fx("rc", "11\n");
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
    let said = w.report_said();
    has(&said, "mark State(AwaitingMerge)");
}

#[test]
fn a_string_in_place_of_every_usage_number_is_not_posted_on_either_path() {
    let sly = |w: &mut World| {
        sly_usage(w);
        let sly = "1\n- [x] Retry\n<!-- x -->";
        w.entry(|e| {
            e["usage"] = json!({"dispatches": sly, "turns": sly, "input": sly, "output": sly, "cacheRead": sly})
        });
    };
    let mut w = World::new("park-sly-all");
    sly(&mut w);
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
    let said = w.report_said();
    lacks(&said, "<!--");
    assert_eq!(boxes_in(&said), 0);
    has(&said, "| planner | 2 | 0 | 7 | 0 | 0 |");
    has(&said, "| **total, all dispatches** | 0 | 0 | 0 | 0 | 0 |");
    // With no pull request: the question, which the site refuses, and the
    // plain comment in its place.
    let (_, applied, sent) = through("park-sly-all-plain", sly, question_refused);
    has(&applied, "To retry, apply");
    assert_eq!(boxes_in(&sent), 2);
    own_markers_only(&sent, &["Park, Question", "Park"]);
}

#[test]
fn a_usage_number_that_is_not_a_number_counts_as_nothing_on_the_pull_request_path() {
    let w = World::new("park-sly-pr");
    sly_usage(&w);
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
    let said = w.report_said();
    has(&said, "change 9 comment: ");
    lacks(&said, "<!--");
    assert_eq!(boxes_in(&said), 0);
    has(&said, "| planner | 2 | 0 | 7 | 0 | 0 |");
    has(&said, "| coder | 1 | 2 | 3 | 4 | 5 |");
    has(&said, "| **total, all dispatches** | 3 | 7 | 10 | 4 | 5 |");
}

#[test]
fn and_in_the_park_question_where_only_the_factorys_own_boxes_and_marker_are_posted() {
    let w = World::new("park-sly-q");
    sly_usage(&w);
    w.fx("rc", "30\n");
    let said = w.report_said();
    has(&said, "| **total, all dispatches** | 3 | 7 | 10 | 4 | 5 |");
    assert_eq!(boxes_in(&said), 2);
    own_markers_only(&said, &["Park, Question"]);
}

#[test]
fn and_in_the_comment_that_is_used_when_the_question_cannot_be_posted() {
    let (_, applied, sent) = through(
        "park-sly-plain",
        |w| {
            sly_usage(w);
            w.fx("rc", "30\n");
        },
        question_refused,
    );
    has(&applied, "To retry, apply");
    assert_eq!(
        count(&sent, "| **total, all dispatches** | 3 | 7 | 10 | 4 | 5 |"),
        2
    );
    // The question that could not be posted was sent all the same.
    assert_eq!(boxes_in(&sent), 2);
    own_markers_only(&sent, &["Park, Question", "Park"]);
}

#[test]
fn a_lean_start_tehas_work_refused_is_parked_with_what_to_do_and_its_approval_goes() {
    let mut w = World::new("park-lean");
    lean_refused(&mut w);
    let (r, said) = w.run_on(&plain_world("feature/issue-7-a"));
    assert_eq!(r.rc, 0);
    has(&said, "Tehas started no cycle: this start's driver is `lean`, and the sandbox image cannot run it as this start asks (runner exit 78), and nothing of it ran. The log names what the image lacks. Rebuild the sandbox image on a pi-rukas that supports this, then apply `tehas:ready` again;");
    has(&said, "mark State(NeedsPerson)\nunmark State(Running)");
    assert!(!said.contains("classic"), "{said}");
    // One line names the refusal, and no warning of a missing result.
    has(&r.out, "#7: tehas work refused the start before its runner ran (exit 78): the sandbox image cannot run lean as this start asks");
    lacks(
        &r.out,
        "holds nothing, so its step is read from its run log",
    );
    let live: Value =
        serde_json::from_str(&fs::read_to_string(Home::new(&w.home).live(Live::Running)).unwrap())
            .unwrap();
    assert_eq!(
        live["last"]["statusText"],
        "the sandbox image cannot run lean as this start asks"
    );
    has(&said, "- retry-text: Retry with the issue text only");
    lacks(&said, "stopped without a pull request");
    lacks(&said, "mark Act(Approve)");
    assert_eq!(w.park()["reason"], "lean-refused");
    let a = approval(&w);
    assert_eq!(
        json!([a["approval"], a["current"], a["rests_on"]]),
        json!([null, null, null])
    );
    let h = w.history0();
    assert_eq!(
        json!([h["rc"], h["how"], h["by"]]),
        json!([78, "approved", "alice"])
    );
    assert_eq!(w.park()["automatic"], false);
}

#[test]
fn a_78_on_a_lean_start_that_tehas_work_did_not_say_was_leans_is_a_stopped_cycle_with_its_approval_on_record(
) {
    let mut w = World::new("park-78-lean");
    lean_refused(&mut w);
    fs::remove_file(w.fx.join("work.sh")).unwrap();
    let world = plain_world("feature/issue-7-a");
    let (_served, _site) = serve(&mut w, &world);
    w.run7();
    let said = dump(&world);
    has(&said, "stopped without a pull request");
    lacks(&said, "tehas:lean");
    assert_eq!(approval(&w)["current"]["by"], "alice");
}

#[test]
fn a_refused_lean_start_of_an_earlier_cycle_says_nothing_of_this_one() {
    let mut w = World::new("park-lean-earlier");
    lean_refused(&mut w);
    fs::remove_file(w.fx.join("work.sh")).unwrap();
    fs::create_dir_all(w.state()).unwrap();
    fs::write(w.state().join("7.lean-refused"), "").unwrap();
    let (_, said) = w.run_on(&plain_world("feature/issue-7-a"));
    has(&said, "stopped without a pull request");
    lacks(&said, "tehas:lean");
}

#[test]
fn a_refresh_that_never_ran_names_the_persons_approval_it_rests_on_not_the_time_the_poll_decided_it(
) {
    let mut w = World::new("park-never-refresh");
    never_ran(&mut w, false);
    w.t_ended("alice", "approved", &["--status", "handoff"]);
    let head = "a".repeat(40);
    from_unit(
        &mut w,
        "refresh",
        DECIDED,
        &["--refresh-pr", "50", "--refresh-head", &head],
    );
    let said = w.report_said();
    has(&said, "alice approved this start at 2023-11-14T22:13:20Z");
    lacks(&said, "2026-10-24T12:00:00Z");
}

#[test]
fn the_retry_after_an_outage_that_never_ran_names_no_time_of_approval_the_poll_decided_it() {
    let mut w = World::new("park-never-outage");
    never_ran(&mut w, false);
    from_unit(&mut w, "outage-retry", DECIDED, &[]);
    let said = w.report_said();
    has(&said, "alice approved this start;");
    lacks(&said, "2026-10-24T12:00:00Z");
}

#[test]
fn a_cycle_that_ran_keeps_its_approval_record() {
    let mut w = World::new("park-ran-keeps");
    from_unit(&mut w, "approved", NEW_YEAR, &[]);
    w.ended("handoff", "commit-pr", "feature/x", "");
    let (_served, _site) = serve(&mut w, &plain_world("feature/x"));
    w.run7();
    let a = approval(&w);
    assert_eq!(
        json!([a["current"]["by"], a["current"]["used_by"]]),
        json!(["alice", 1])
    );
}

// --- A develop timeout (#832, #833) --------------------------------------------

/// A cycle stopped at its developer's bound, the driver's work-state in the
/// workspace, and the issue's body.
fn develop_timeout(w: &World, body: &str) {
    w.ended(
        "aborted",
        "develop",
        "feature/issue-7-x",
        "child-timeout:develop",
    );
    w.entry(|e| {
        e["failure"] = json!({"errorTail": "[pi-rukas] killed after 5400000ms child-bound"})
    });
    let ws = w.workdir().join(".pi/work-state");
    fs::create_dir_all(&ws).unwrap();
    fs::write(
        ws.join("7.json"),
        json!({"pipelineState": {"normalisedSpec": {"deliverables": [{"id": "d1", "paths": ["libexec/drain"]}]}}}).to_string(),
    )
    .unwrap();
    w.fx(
        "issue-7.json",
        &issue_answer(7, &json!({ "body": body }).to_string()),
    );
}

/// A stop with nothing to decide asks nothing (#2782): the park offers no
/// retry, so its comment holds no question, no choice and no question marker,
/// no question is on record, and `tehas:question` is not put on.
#[test]
fn a_second_develop_timeout_on_the_same_text_writes_nothing_asks_nothing_and_names_tehasplan() {
    let w = World::new("park-timeout-twice");
    develop_timeout(&w, "Fix the drain.");
    w.ticket_marker(first_note("park-timeout-twice-first", "Fix the drain."));
    let said = w.report_said();
    lacks(&said, "edit: ");
    lacks(&said, "Retry with the issue text only");
    lacks(&said, "- park: Leave it parked");
    lacks(&said, "Reply in a comment");
    // Neither the question's marker nor its mark.
    assert_eq!(marker_kinds(&said), ["Park"]);
    lacks(&said, "State(Question)");
    lacks(&said, "To retry, apply");
    has(
        &said,
        "ran out of time in develop twice on the same text: split it with `tehas:plan`",
    );
    has(&said, "markers: Park(blueprint=7 step=develop");
    assert_eq!(park_q(&w), "none");
    assert_eq!(w.park()["reason"], "child-timeout:develop");
}

#[test]
fn a_timeout_after_the_text_changed_outside_the_note_writes_a_fresh_note_and_offers_a_retry() {
    let w = World::new("park-timeout-changed");
    develop_timeout(&w, "Fix only the drain's check.");
    w.ticket_marker(first_note("park-timeout-changed-first", "Fix the drain."));
    let said = w.report_said();
    has(
        &said,
        &format!(
            "edit: set LastAttempt(base={} ",
            sha("Fix only the drain's check.")
        ),
    );
    has(&said, "- retry-text: Retry with the issue text only");
}

#[test]
fn a_note_github_will_not_take_is_a_warning_and_the_park_is_posted_as_before() {
    let (w, applied, _) = through(
        "park-timeout-patch",
        |w| develop_timeout(w, "Fix the drain."),
        |f| {
            Faulty::new(f).on(
                Op::Tickets(TicketsOp::Edit),
                Fault::Refused(Refusal::Invalid),
            )
        },
    );
    has(
        &w.report_log(),
        "WARN: could not leave the last attempt's note in the body of #7",
    );
    lacks(&applied, "edit: ");
    has(&applied, "- retry-text: Retry with the issue text only");
    assert_eq!(park_q(&w), "4002");
}

#[test]
fn another_cap_leaves_the_body_alone() {
    let w = World::new("park-timeout-cap");
    develop_timeout(&w, "Fix the drain.");
    w.entry(|e| e["cap"] = json!("child-timeout:explore"));
    let said = w.report_said();
    lacks(&said, "edit: ");
    has(&said, "- retry-text: Retry with the issue text only");
}
