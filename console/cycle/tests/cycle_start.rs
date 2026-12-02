//! What `tehas-cycle cycle` refuses to start, its lock and the notes it
//! leaves. The words and the settings the console checks in front of it are
//! console/src/commands.rs's tests and test/cycle_front_test.sh.

mod common;

use common::{count_having, count_lines, has, issue_answer, lacks, World};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::Path;
use tehas_core::home::{Home, State};
use tehas_core::testing::write_exe;

/// What tehas work was called with.
fn work_calls(w: &World) -> String {
    w.calls("fake-work").trim_end().to_string()
}

/// Nothing was asked of GitHub and tehas work never ran.
#[track_caller]
fn nothing_ran(w: &World) {
    assert_eq!(format!("{}{}", w.gh(), w.calls("fake-work")), "");
}

fn cycle(w: &World, n: &str) -> Value {
    w.row(&["cycle-show", n])["cycle"].clone()
}

/// The cycle's attempt and whether it ended.
fn attempt_ended(w: &World, n: &str) -> Value {
    let c = cycle(w, n);
    json!([c["attempt"], !c["ended_at"].is_null()])
}

/// Outsource was dropped in 2.0 and the runner seam with it: `--runner`, with
/// either of its old words, is an argument tehas-cycle does not know.
#[test]
fn the_runner_flag_is_refused_as_an_unknown_argument_and_nothing_runs() {
    for runner in ["job", "work"] {
        let w = World::new("no-runner-flag");
        let r = w.cycle(&["7", "--runner", runner]);
        assert_eq!(r.rc, 64, "{runner}: {}", r.out);
        has(&r.out, "tehas-cycle: unknown invocation: cycle 7 --runner");
        lacks(&r.out, "[--runner");
        nothing_ran(&w);
        let r = w.exec(&[
            "report",
            "7",
            "--attempt",
            "1",
            "--rc",
            "0",
            "--started",
            "1",
            "--signalled",
            "0",
            "--by",
            "alice",
            "--how",
            "approved",
            "--approval-at",
            "1",
            "--requeued",
            "0",
            "--console",
            "fake-console",
            "--status-cmd",
            "true",
            "--runner",
            runner,
        ]);
        assert_eq!(r.rc, 64, "{runner}: {}", r.out);
        has(&r.out, "tehas-cycle: unknown invocation: report 7");
        nothing_ran(&w);
    }
}

/// `path` locked, as another cycle holds it, until the file drops.
fn held(path: &Path) -> File {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let f = File::create(path).unwrap();
    f.try_lock().unwrap();
    f
}

const DELETE: &str = "api -X DELETE repos/acme/widget/issues/7/labels/needs-human-attention";

fn deletes(w: &World) -> usize {
    w.gh().lines().filter(|l| *l == DELETE).count()
}

fn needs_attention(w: &World) {
    w.fx(
        "issue-7.json",
        &issue_answer(
            7,
            r#"{"labels":[{"name":"tehas:running"},{"name":"needs-human-attention"}]}"#,
        ),
    );
}

// The factory works on open issues only. What the number is decides it, and
// it is asked before a label is changed, a comment is posted or a container
// starts.
#[test]
fn a_closed_issue_is_asked_for_and_refused_no_cycle_no_label_no_comment() {
    {
        let w = World::new("start-closed");
        w.fx("issue-7.json", &issue_answer(7, r#"{"state":"closed"}"#));
        let r = w.run7();
        assert_eq!(r.rc, 65);
        has(&r.out, "refuse #7: the issue is closed");
        has(&w.gh(), "api repos/acme/widget/issues/7");
        assert_eq!(work_calls(&w), "");
        lacks(&w.gh(), "issue edit");
        lacks(&w.gh(), "issue comment");
        // It still said it came up, and its record is ended as a refusal.
        let c = cycle(&w, "7");
        assert_eq!(
            json!([c["attempt"], !c["ended_at"].is_null(), c["end_reason"]]),
            json!([1, true, null])
        );
        // Its line of history says it was refused, with the unit's exit
        // status (T11.3).
        let rows = w.row(&["history-show", "7"])["rows"].clone();
        assert_eq!(
            json!([
                rows.as_array().unwrap().len(),
                rows[0]["status"],
                rows[0]["rc"]
            ]),
            json!([1, "refused", 65])
        );
    }
}

#[test]
fn a_refused_start_whose_end_the_store_will_not_take_is_an_error_and_the_next_start_replaces_its_row(
) {
    let w = World::new("start-refused-end");
    w.fx("issue-7.json", &issue_answer(7, r#"{"state":"closed"}"#));
    w.store_answers("cycle-end", 1, "store: busy #7: the database is locked", 0);
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "ERROR: the refused start of #7 is not on record (busy): cycle-end 7 --attempt 1 --refused",
    );
    assert_eq!(w.store_answered(), 5);
    let c = cycle(&w, "7");
    assert_eq!(json!([c["attempt"], c["ended_at"]]), json!([1, null]));
    w.store_answers_off();
    fs::remove_file(w.fx.join("issue-7.json")).unwrap();
    let r = w.run7();
    assert_eq!(r.rc, 0);
    assert_eq!(cycle(&w, "7")["attempt"], 2);
}

#[test]
fn the_number_of_a_pull_request_is_refused_open_merged_or_closed() {
    for state in ["open", "closed"] {
        let w = World::new("start-pr");
        let pull = format!(r#"{{"state":"{state}","pull_request":{{"url":"u"}}}}"#);
        w.fx("issue-9.json", &issue_answer(9, &pull));
        let r = w.cycle(&["9"]);
        assert_eq!(r.rc, 65);
        has(
            &r.out,
            "refuse #9: it is a pull request, not an issue the factory works on",
        );
        assert_eq!(work_calls(&w), "");
        lacks(&w.gh(), "issue edit");
        assert_eq!(attempt_ended(&w, "9"), json!([1, true]));
    }
}

#[test]
fn an_answer_that_cannot_be_read_is_a_refusal_not_a_guess() {
    for answer in ["", "not json", "null", "[]", r#"{"message":"Not Found"}"#] {
        let w = World::new("start-unread");
        w.fx("issue-7.json", answer);
        let r = w.run7();
        assert_eq!(r.rc, 65, "{answer}");
        has(
            &r.out,
            "refuse #7: GitHub's answer for it could not be read",
        );
        assert_eq!(work_calls(&w), "");
        lacks(&w.gh(), "issue edit");
    }

    // GitHub could not be reached at all: three tries, then a refusal that
    // says the ask failed, which is not an answer that is unreadable.
    let w = World::new("start-unreached");
    w.touch("issue-fails");
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: GitHub could not be asked what the number is (3 tries, the last: the site failed; it may have been sent)",
    );
    lacks(&r.out, "could not be read");
    let asks = |gh: &str| {
        gh.lines()
            .filter(|l| *l == "api repos/acme/widget/issues/7")
            .count()
    };
    assert_eq!(asks(&w.gh()), 3);
    assert_eq!(work_calls(&w), "");
    lacks(&w.gh(), "issue edit");
    assert_eq!(attempt_ended(&w, "7"), json!([1, true]));

    // A call that only failed is retried: the cycle the dispatcher already
    // authorized still starts.
    let w = World::new("start-retried");
    w.fx("issue-fails-times", "2\n");
    // The calls made before tehas work ran are the start's: the report's
    // writes and reads come after.
    w.work(r#"wc -l <"$T/calls/gh" >"$T/calls/gh-before-work""#);
    let r = w.run7();
    assert_eq!(r.rc, 0);
    let before: usize = w.calls("gh-before-work").trim().parse().unwrap();
    let start = w.gh().lines().take(before).collect::<Vec<_>>().join("\n");
    // Three asks of what the number is, then the one read of its labels.
    assert_eq!(asks(&start), 4);
    assert_eq!(work_calls(&w), "7");
    lacks(&r.out, "refuse #7");
}

/// How many times the body editor of #7 was asked of the site, among the
/// calls made before tehas work ran, from the `before`-th line on.
fn editor_asks(w: &World, before: usize) -> usize {
    let text = w.gh();
    let taken: Vec<&str> = text.lines().take(before).collect();
    count_having(&taken.join("\n"), "lastEditedAt")
}

/// The line of the first call asking the body editor of #7, in the calls
/// made before tehas work ran. None when none asks.
fn editor_ask_line(w: &World, before: usize) -> Option<usize> {
    w.gh()
        .lines()
        .take(before)
        .position(|l| l.contains("lastEditedAt"))
}

/// The line of the first beside question, in the calls made before tehas
/// work ran.
fn beside_ask_line(w: &World, before: usize) -> Option<usize> {
    w.gh()
        .lines()
        .take(before)
        .position(|l| l.contains("subIssues(first: 100"))
}

/// How many times the beside question of the labels read was asked.
fn beside_asks(w: &World) -> usize {
    count_having(&w.gh(), "subIssues(first: 100")
}

#[test]
fn the_body_editor_of_a_touched_issue_is_asked_once_and_of_an_untouched_never() {
    // An issue touched by a label or a comment, its body never edited: the
    // start asks who edited the body, once, before it reads its labels.
    for (name, touched) in [("start-untouched", false), ("start-touched", true)] {
        let w = World::new(name);
        if touched {
            w.fx(
                "issue-7.json",
                &issue_answer(7, r#"{"updated_at":"2026-01-02T00:00:00Z"}"#),
            );
        }
        // The calls of the start, before the report reads.
        w.work(r#"wc -l <"$T/calls/gh" >"$T/calls/gh-before-work""#);
        let r = w.run7();
        assert_eq!(r.rc, 0, "{name}: {}", r.out);
        let before: usize = w.calls("gh-before-work").trim().parse().unwrap();
        assert_eq!(editor_asks(&w, before), usize::from(touched), "{name}");
        if touched {
            // The one ask comes first: the read of the labels, beside
            // questions and all, follows it.
            let asked = editor_ask_line(&w, before).expect("the touched issue is asked");
            let beside = beside_ask_line(&w, before).expect("the labels are read");
            assert!(
                asked < beside,
                "{name}: the editor ask is not before the labels read"
            );
        }
        // The report asks the body editor no second time, touched or not:
        // only the adapter's blueprint read asks it, of an issue changed
        // since it was opened, and the report's one blueprint read is the
        // develop timeout's for the last attempt. This cycle is no develop
        // timeout; what its report reads of the issue goes through the
        // ticket and the comments, whose fields name no editor.
        let text = w.gh();
        let rest: Vec<&str> = text.lines().skip(before).collect();
        assert_eq!(
            count_having(&rest.join("\n"), "lastEditedAt"),
            0,
            "{name}: the report asks the body editor"
        );
        assert_eq!(work_calls(&w), "7");
        lacks(&r.out, "refuse #7");
    }
}

#[test]
fn labels_the_site_cannot_be_asked_about_refuse_the_start_after_three_tries() {
    let w = World::new("start-labels-unasked");
    w.touch("ticket-fails");
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: GitHub could not be asked for its labels (3 tries, the last: the site failed; it may have been sent)",
    );
    lacks(&r.out, "could not be read");
    // The read of the number came through; only the labels ask failed,
    // three times, and nothing ran.
    assert_eq!(beside_asks(&w), 3);
    assert_eq!(work_calls(&w), "");
    lacks(&w.gh(), "issue edit");
    assert_eq!(attempt_ended(&w, "7"), json!([1, true]));
}

#[test]
fn an_unreadable_answer_of_the_labels_read_is_a_refusal_not_a_guess() {
    for answer in [
        "",
        "not json",
        "null",
        "[]",
        r#"{"data":{"repository":{"issue":{}}}}"#,
    ] {
        let w = World::new("start-labels-unread");
        w.fx("ticket-answer.json", answer);
        let r = w.run7();
        assert_eq!(r.rc, 65, "{answer}");
        has(
            &r.out,
            "refuse #7: GitHub's answer for its labels could not be read",
        );
        // An answer that is no answer asks no second time.
        assert_eq!(beside_asks(&w), 1, "{answer}");
        assert_eq!(work_calls(&w), "");
        lacks(&w.gh(), "issue edit");
    }
}

#[test]
fn a_number_that_is_no_issue_is_asked_what_it_is_and_is_taken_on_the_answer() {
    // The read says #7 is no issue, a pull request among them: the number
    // is then asked what it is, as GitHub answers for it, and that answer
    // decides. It is an answer, not a failure: the read is not tried again.
    let w = World::new("start-no-issue");
    w.fx(
        "issue-7.json",
        &issue_answer(7, r#"{"pull_request":{"url":"u"}}"#),
    );
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: it is a pull request, not an issue the factory works on",
    );
    has(&w.gh(), "issueOrPullRequest(number: 7");
    assert_eq!(
        w.gh()
            .lines()
            .filter(|l| *l == "api repos/acme/widget/issues/7")
            .count(),
        1
    );
    assert_eq!(work_calls(&w), "");
    lacks(&w.gh(), "issue edit");

    // When that ask answers nothing at all, the start refuses as an
    // unreadable answer: the number is not taken as a pull request on a
    // guess, and it is not taken as an issue either.
    let w = World::new("start-no-issue-ask");
    w.fx(
        "issue-7.json",
        &issue_answer(7, r#"{"pull_request":{"url":"u"}}"#),
    );
    w.touch("what-is-fails");
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: GitHub's answer for it could not be read",
    );
    lacks(&r.out, "it is a pull request");
    has(&w.gh(), "issueOrPullRequest(number: 7");
    assert_eq!(work_calls(&w), "");
    lacks(&w.gh(), "issue edit");
    assert_eq!(attempt_ended(&w, "7"), json!([1, true]));
}

#[test]
fn a_number_that_names_nothing_is_refused_on_its_null_answer() {
    // The ask of what the number is answers as GitHub does for a number
    // that names nothing: the alias null with its NOT_FOUND, and gh exited
    // 1. That is an answer, not a failure: the start takes the number
    // neither as a pull request nor as an issue, and the adapter asks it
    // once and not three times over.
    let w = World::new("start-no-issue-null");
    w.fx(
        "issue-7.json",
        &issue_answer(7, r#"{"pull_request":{"url":"u"}}"#),
    );
    w.touch("what-is-null");
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: GitHub's answer for it could not be read",
    );
    lacks(&r.out, "it is a pull request");
    has(&w.gh(), "issueOrPullRequest(number: 7");
    assert_eq!(count_having(&w.gh(), "issueOrPullRequest(number: 7"), 1);
    assert_eq!(work_calls(&w), "");
    lacks(&w.gh(), "issue edit");
}

#[test]
fn an_open_issue_is_asked_for_first_before_its_cycle_starts() {
    let w = World::new("start-first");
    let r = w.run7();
    assert_eq!(r.rc, 0);
    assert_eq!(
        w.gh().lines().next().unwrap(),
        "api repos/acme/widget/issues/7"
    );
    assert_eq!(work_calls(&w), "7");
}

// --restart is the answer to a handoff: pi-rukas's attention gate lets it
// through. The cycle's container cannot take a label off (the relay refuses
// it), so the cycle takes needs-human-attention off on the host before the
// runner starts.
#[test]
fn a_cycle_restarts_only_an_issue_that_carries_needs_human_attention() {
    let w = World::new("start-restart");
    let r = w.run7();
    assert_eq!(r.rc, 0);
    assert_eq!(work_calls(&w), "7");
    w.clear_calls();
    w.run7();
    assert_eq!(work_calls(&w), "7");
    w.clear_calls();
    needs_attention(&w);
    w.run7();
    assert_eq!(work_calls(&w), "7 --restart");
    assert_eq!(deletes(&w), 1);
    // Taken off right after the reads of what the number is and of its
    // labels: the issue's read, then the ticket's, REST and its question.
    let gh = w.gh();
    let calls: Vec<&str> = gh.lines().collect();
    assert_eq!(calls[..2], ["api repos/acme/widget/issues/7"; 2]);
    assert!(calls[2].contains("subIssues(first: 100"), "{gh}");
    assert_eq!(calls[3], DELETE);
}

#[test]
fn a_restart_whose_label_cannot_be_taken_off_still_runs_and_the_log_says_so() {
    let w = World::new("start-restart-fails");
    needs_attention(&w);
    w.touch("unmark-fails");
    let r = w.run7();
    assert_eq!(work_calls(&w), "7 --restart");
    assert_eq!(deletes(&w), 3);
    has(
        &r.out,
        "WARN: #7: needs-human-attention could not be taken off before its restart",
    );
}

#[test]
fn a_restart_whose_label_a_person_took_off_already_is_not_tried_again() {
    let w = World::new("start-restart-gone");
    needs_attention(&w);
    w.touch("label-missing");
    let r = w.run7();
    assert_eq!(work_calls(&w), "7 --restart");
    assert_eq!(deletes(&w), 1);
    lacks(&r.out, "could not be taken off");
}

/// N4: from the unit, the attention label comes off only on a start whose
/// decision saw it on a list read whole and answered it, as its approval
/// says. One found only at the cycle's start refuses the start: no label
/// comes off and nothing runs.
#[test]
fn a_hold_the_starts_decision_did_not_see_refuses_the_start() {
    let mut w = World::new("start-attention-unseen");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    needs_attention(&w);
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "is on it, and the decision that started it did not see it there",
    );
    assert_eq!(deletes(&w), 0);
    assert_eq!(work_calls(&w), "");

    let mut w = World::new("start-attention-seen");
    w.env("TEHAS_CYCLE_FROM", "unit");
    let input = w.fx.join("attention.json");
    fs::write(&input, r#"{"attention":true}"#).unwrap();
    w.approve(
        "alice",
        "approved",
        1_760_000_000,
        &["--input-file", &input.display().to_string()],
    );
    needs_attention(&w);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(work_calls(&w), "7 --restart");
    assert_eq!(deletes(&w), 1);
}

/// The check covers new starts only. The park retries read the hold on
/// purpose when they decide to start, and the outage retry and the refresh
/// continue a cycle that was already granted: each kind passes with no
/// attention mark on its approval, starts with --restart and takes the
/// label off. A refresh row carries its pr and head, as approval-record
/// requires of that kind.
#[test]
fn each_park_retry_passes_the_attention_check() {
    let refresh: &[&str] = &[
        "--refresh-pr",
        "40",
        "--refresh-head",
        "0123456789abcdef0123456789abcdef01234567",
    ];
    for (how, tag, extra) in [
        ("answer", "answer", &[][..]),
        ("reply", "reply", &[][..]),
        ("outage-retry", "outage", ROOT),
        ("refresh", "refresh", refresh),
    ] {
        let mut w = World::new(&format!("start-attention-{tag}"));
        w.env("TEHAS_CYCLE_FROM", "unit");
        // A derived row rests on the person's approval of a start before it.
        if matches!(how, "outage-retry" | "refresh") {
            started_on(&mut w, "alice", "approved");
        }
        w.approve("alice", how, 1_760_000_000, extra);
        needs_attention(&w);
        let r = w.run7();
        assert_eq!(r.rc, 0, "{how}: {}", r.out);
        assert_eq!(work_calls(&w), "7 --restart", "{how}");
        assert_eq!(deletes(&w), 1, "{how}");
    }
}

#[test]
fn a_start_of_an_issue_without_needs_human_attention_takes_no_label_off() {
    let w = World::new("start-no-label");
    w.run7();
    assert_eq!(work_calls(&w), "7");
    // The report's own writes are asserted on the ports' fake in its tests.
    assert_eq!(deletes(&w), 0);
}

#[test]
fn it_says_that_it_holds_its_lock_and_lets_go_of_it_at_the_end() {
    // As the shell file had it: the sixth run of the restart cases above.
    let w = World::new("start-lock");
    for _ in 0..6 {
        assert_eq!(w.run7().rc, 0);
    }
    assert_eq!(attempt_ended(&w, "7"), json!([6, true]));
    let f = File::create(w.state().join("7.lock")).unwrap();
    assert!(f.try_lock().is_ok(), "the lock is still held");
}

// A run leaves its lock and the carriers kept to the next start beside it;
// its record and its line of history are on the store.
#[test]
fn a_cycle_leaves_its_lock_and_the_suffixed_notes_and_its_history_on_the_store() {
    let w = World::new("start-notes");
    let r = w.run7();
    assert_eq!(r.rc, 0);
    assert_eq!(w.files(&w.state()), ["7.lock", "7.progress.json"]);
    let rows: Vec<Value> = w.row(&["history-show", "7"])["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| json!([r["attempt"], r["status"], r["how"]]))
        .collect();
    assert_eq!(json!(rows), json!([[1, "unknown", "hand"]]));
}

#[test]
fn a_second_cycle_for_the_same_issue_runs_nothing_exit_3() {
    let w = World::new("start-second");
    let _lock = held(&w.state().join("7.lock"));
    let r = w.run7();
    assert_eq!(r.rc, 3);
    has(&r.out, "a cycle for #7 is already running");
    nothing_ran(&w);
    assert_eq!(cycle(&w, "7"), Value::Null);
}

// --- The start on the state store ---------------------------------------------
#[test]
fn a_cycle_run_by_hand_is_on_record_as_one_uses_no_approval_and_runs_work_with_its_attempt() {
    let w = World::new("start-hand");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    let r = w.run7();
    assert_eq!(r.rc, 0);
    let c = cycle(&w, "7");
    assert_eq!(
        json!([c["how"], c["started_by"], c["requeued"]]),
        json!(["hand", null, false])
    );
    // The approval stays for the start it was recorded for.
    let a = w.row(&["approval-current", "7"]);
    assert_eq!(
        json!([a["approval"]["by"], a["current"]]),
        json!(["alice", null])
    );
    let h = w.history0();
    assert_eq!(json!([h["by"], h["how"]]), json!([null, "hand"]));
}

#[test]
fn work_is_given_the_attempt_of_the_start_and_nothing_new_reaches_it() {
    let w = World::new("start-attempt");
    w.work(r#"printf "%s\n" "${TEHAS_CYCLE_ATTEMPT:-none}" >"$T/calls/attempt""#);
    w.run7();
    assert_eq!(w.calls("attempt"), "1\n");
    w.run7();
    assert_eq!(w.calls("attempt"), "2\n");
}

#[test]
fn from_the_unit_a_start_uses_the_approval_the_dispatcher_recorded_and_the_account_is_on_record() {
    let mut w = World::new("start-unit");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    let r = w.run7();
    assert_eq!(r.rc, 0);
    assert_eq!(work_calls(&w), "7");
    let c = cycle(&w, "7");
    assert_eq!(
        json!([c["how"], c["started_by"]]),
        json!(["approved", "alice"])
    );
    let a = w.row(&["approval-current", "7"]);
    assert_eq!(
        json!([a["approval"], a["current"]["used_by"]]),
        json!([null, 1])
    );
    let h = w.history0();
    assert_eq!(json!([h["by"], h["how"]]), json!(["alice", "approved"]));
}

#[test]
fn systemds_invocation_id_is_a_start_from_the_unit_too() {
    let mut w = World::new("start-invocation");
    w.env("INVOCATION_ID", "0123456789abcdef");
    let r = w.run7();
    assert_eq!(r.rc, 77);
    assert_eq!(work_calls(&w), "");
}

#[test]
fn from_the_unit_no_approval_waiting_starts_nothing_exit_77_before_any_label_comment_or_call() {
    let mut w = World::new("start-unapproved");
    w.env("TEHAS_CYCLE_FROM", "unit");
    let r = w.run7();
    assert_eq!(r.rc, 77);
    // With no unused row on record the supervisor checked no account, so it
    // does not ask the store to start: a row recorded after its read would
    // start with no check that its account may approve now.
    has(
        &r.out,
        "refuse #7: there is no approval on record to start on",
    );
    assert_eq!(starts(&w), 0);
    nothing_ran(&w);
    assert_eq!(cycle(&w, "7"), Value::Null);
    // A used approval is no approval for a second start (A3).
    w.approve("alice", "approved", 1_760_000_000, &[]);
    assert_eq!(w.run7().rc, 0);
    w.clear_calls();
    assert_eq!(w.run7().rc, 77);
    nothing_ran(&w);
    assert_eq!(cycle(&w, "7")["attempt"], 1);
}

/// H2: a person's approval starts a cycle only while its account stands on
/// the list now, and the supervisor is where that is read: a row the poll
/// took up before the list changed refuses the start. The host's own row
/// names no account and needs no list.
#[test]
fn a_start_from_the_unit_refuses_an_approval_by_an_account_off_the_list() {
    let mut w = World::new("start-off-list");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("mallory", "approved", 1_760_000_000, &[]);
    let r = w.run7();
    assert_eq!(r.rc, 77, "{:?}", r.out);
    has(
        &r.out,
        "refuse #7: the approval on record is by mallory, not on the list of accounts that may label",
    );
    nothing_ran(&w);
    assert_eq!(cycle(&w, "7"), Value::Null);
    // The host's own row is its kind, not an account's: the same start runs.
    w.approve("host", "host", 1_760_000_060, &[]);
    assert_eq!(w.run7().rc, 0);
    assert_eq!(cycle(&w, "7")["attempt"], 1);
}

/// A row whose proof is an approval comment, recorded by the poll while
/// comment approval was on.
fn comment_row(w: &World) {
    w.approve(
        "alice",
        "approved",
        1_760_000_000,
        &[
            "--event-id",
            "C_12345",
            "--label-id",
            "LA_7",
            "--proof",
            "comment",
        ],
    );
}

/// A comment row starts a cycle while the instance has comment approval on.
#[test]
fn a_start_from_the_unit_takes_a_comment_row_with_comment_approval_on() {
    let mut w = World::new("start-comment-on");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.env("TEHAS_COMMENT_APPROVAL", "on");
    comment_row(&w);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{:?}", r.out);
    assert_eq!(work_calls(&w), "7");
    assert_eq!(cycle(&w, "7")["started_by"], "alice");
}

/// A comment row recorded while comment approval was on starts nothing once
/// it is off: the supervisor reads the setting as the unit holds it now.
#[test]
fn a_start_from_the_unit_refuses_a_comment_row_with_comment_approval_off() {
    let mut w = World::new("start-comment-off");
    w.env("TEHAS_CYCLE_FROM", "unit");
    comment_row(&w);
    let r = w.run7();
    assert_eq!(r.rc, 77, "{:?}", r.out);
    has(
        &r.out,
        "refuse #7: the approval on record is a comment, and comment approval is off",
    );
    nothing_ran(&w);
    assert_eq!(cycle(&w, "7"), Value::Null);
    assert_eq!(starts(&w), 0);
}

/// The arguments that point an outage retry at the root [`started_on`]
/// records: the approval of the first start of #7.
const ROOT: &[&str] = &["--rests-issue-at", "1700000000"];

/// #7 started once on `by`'s approval of `how`, and that cycle ended: the
/// root a millwright, refresh or retry row rests on.
fn started_on(w: &mut World, by: &str, how: &str) {
    w.t_ended(by, how, &[]);
}

/// The rows a person gave that are not label approvals are checked against
/// the list as the approved row is: an answer or a reply by an account off
/// the list starts nothing, and by an account on it starts.
#[test]
fn a_start_from_the_unit_refuses_an_answer_or_a_reply_by_an_account_off_the_list() {
    for how in ["answer", "reply"] {
        let mut w = World::new(&format!("start-off-list-{how}"));
        w.env("TEHAS_CYCLE_FROM", "unit");
        w.approve("mallory", how, 1_760_000_000, &[]);
        let r = w.run7();
        assert_eq!(r.rc, 77, "{how}: {}", r.out);
        has(
            &r.out,
            "refuse #7: the approval on record is by mallory, not on the list of accounts that may label",
        );
        nothing_ran(&w);
        assert_eq!(cycle(&w, "7"), Value::Null, "{how}");
        w.approve("alice", how, 1_760_000_060, &[]);
        let r = w.run7();
        assert_eq!(r.rc, 0, "{how}: {}", r.out);
        assert_eq!(cycle(&w, "7")["attempt"], 1, "{how}");
    }
}

/// The derived rows of a millwright, a refresh and an outage retry name no
/// person of their own: the root they rest on is what must stand on the list
/// now. A root by an account that has left the list starts nothing; a root
/// by an account on it, or the host's own root, starts.
#[test]
fn a_start_from_the_unit_refuses_a_derived_row_whose_root_is_off_the_list() {
    let refresh: &[&str] = &[
        "--refresh-pr",
        "40",
        "--refresh-head",
        "0123456789abcdef0123456789abcdef01234567",
    ];
    for (by, how, extra) in [
        ("alice", "outage-retry", ROOT),
        ("tehas-bot", "millwright", &[][..]),
        ("alice", "refresh", refresh),
    ] {
        let mut w = World::new(&format!("start-root-off-{how}"));
        w.env("TEHAS_CYCLE_FROM", "unit");
        started_on(&mut w, "mallory", "approved");
        w.approve(by, how, 1_760_000_000, extra);
        let r = w.run7();
        assert_eq!(r.rc, 77, "{how}: {}", r.out);
        has(
            &r.out,
            "refuse #7: the approval on record rests on one by mallory, not on the list of accounts that may label",
        );
        nothing_ran(&w);
        assert_eq!(cycle(&w, "7")["attempt"], 1, "{how}");

        for (root_by, root_how) in [("alice", "approved"), ("host", "host")] {
            let mut w = World::new(&format!("start-root-{root_how}-{how}"));
            w.env("TEHAS_CYCLE_FROM", "unit");
            started_on(&mut w, root_by, root_how);
            w.approve(by, how, 1_760_000_000, extra);
            let r = w.run7();
            assert_eq!(r.rc, 0, "{how} on {root_how}: {}", r.out);
            assert_eq!(cycle(&w, "7")["attempt"], 2, "{how} on {root_how}");
        }
    }
}

/// A derived row with no root on record rests on nothing a person gave: it
/// starts nothing.
#[test]
fn a_start_from_the_unit_refuses_a_derived_row_with_no_root() {
    let mut w = World::new("start-no-root");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve(
        "alice",
        "refresh",
        1_760_000_000,
        &[
            "--refresh-pr",
            "40",
            "--refresh-head",
            "0123456789abcdef0123456789abcdef01234567",
        ],
    );
    let r = w.run7();
    assert_eq!(r.rc, 77, "{}", r.out);
    has(
        &r.out,
        "refuse #7: the approval on record rests on no approval of a person",
    );
    nothing_ran(&w);
    assert_eq!(cycle(&w, "7"), Value::Null);
}

#[test]
fn a_busy_store_is_asked_three_times_then_the_cycle_exits_75_and_changes_nothing() {
    let mut w = World::new("start-busy");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    w.store_answers(
        "cycle-start",
        1,
        "store: busy #7: the database is locked",
        0,
    );
    let r = w.run7();
    assert_eq!(r.rc, 75);
    assert_eq!(w.store_answered(), 3);
    nothing_ran(&w);
    let a = w.row(&["approval-current", "7"]);
    assert_eq!(
        json!([a["approval"]["by"], a["current"]]),
        json!(["alice", null])
    );
}

/// The store's first cycle-start ends as a store killed at its bound does
/// (124), after it committed the start or before; every other call runs the
/// real store.
fn start_times_out(w: &World, commit: bool) {
    let store = w.t().join("store-bin");
    let first = if commit {
        format!("'{}' \"$@\" >/dev/null 2>&1; exit 124", store.display())
    } else {
        "exit 124".to_string()
    };
    let bin = w.home.join("libexec/store");
    fs::remove_file(&bin).unwrap();
    let body = format!(
        "#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >>\"$T/calls/store\"\nif [ \"${{1:-}}\" = cycle-start ] && [ ! -e \"$T/start.n\" ]; then\n  : >\"$T/start.n\"\n  {first}\nfi\nexec '{}' \"$@\"\n",
        store.display()
    );
    write_exe(&bin, body).unwrap();
}

fn starts(w: &World) -> usize {
    count_lines(&w.calls("store"), "cycle-start")
}

#[test]
fn a_start_the_store_took_before_it_timed_out_is_not_asked_again_it_is_ended_as_refused_exit_75() {
    let mut w = World::new("start-took");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    start_times_out(&w, true);
    let r = w.run7();
    assert_eq!(r.rc, 75);
    assert_eq!(starts(&w), 1);
    has(
        &r.out,
        "the state store took the start only after it timed out",
    );
    let c = cycle(&w, "7");
    assert_eq!(
        json!([c["attempt"], !c["ended_at"].is_null(), c["end_reason"]]),
        json!([1, true, null])
    );
    nothing_ran(&w);
}

#[test]
fn a_start_that_timed_out_before_the_store_took_it_is_asked_again() {
    let mut w = World::new("start-again");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    start_times_out(&w, false);
    let r = w.run7();
    assert_eq!(r.rc, 0);
    assert_eq!(starts(&w), 2);
    assert_eq!(cycle(&w, "7")["attempt"], 1);
}

#[test]
fn a_store_that_cannot_be_used_or_is_not_installed_stops_the_cycle_at_78_before_github_is_asked() {
    let w = World::new("start-corrupt");
    w.store_answers(
        "cycle-start",
        78,
        "store: corrupt: the file is not a database",
        0,
    );
    assert_eq!(w.run7().rc, 78);
    nothing_ran(&w);

    let w = World::new("start-no-store");
    fs::remove_file(w.home.join("libexec/store")).unwrap();
    let r = w.run7();
    assert_eq!(r.rc, 78);
    has(
        &r.out,
        "ERROR: the state store is not installed (run install.sh)",
    );
    nothing_ran(&w);
    assert!(!w.state().join("7.lock").exists());

    // A database that is a link or a directory is no store either.
    for link in [true, false] {
        let w = World::new("start-db");
        let db = Home::new(&w.home).state(State::StoreDb);
        let kept = w.t().join("tehas.db.kept");
        fs::rename(&db, &kept).unwrap();
        if link {
            std::os::unix::fs::symlink(&kept, &db).unwrap();
        } else {
            fs::create_dir(&db).unwrap();
        }
        let r = w.run7();
        assert_eq!(r.rc, 78);
        has(
            &r.out,
            "ERROR: the state store is not installed (run install.sh)",
        );
        assert!(!w.state().join("7.lock").exists());
        if link {
            fs::remove_file(&db).unwrap();
        } else {
            fs::remove_dir(&db).unwrap();
        }
        fs::rename(&kept, &db).unwrap();
    }
}

#[test]
fn the_account_on_record_is_the_approvals_whatever_is_approved_after_the_start() {
    let mut w = World::new("start-account");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    // While the cycle runs, a poll records bob's approval of a later label.
    w.work(r#"TEHAS_HOME=$T/home/tehas "$T/store-bin" approval-record 7 --at 1760000100 --by bob --how approved --label tehas:ready --body-sha "$(printf a%.0s {1..64})" >/dev/null"#);
    let r = w.run7();
    assert_eq!(r.rc, 0);
    assert_eq!(cycle(&w, "7")["started_by"], "alice");
    assert_eq!(w.history0()["by"], "alice");
    let a = w.row(&["approval-current", "7"]);
    assert_eq!(
        json!([a["approval"]["by"], a["current"]["by"]]),
        json!(["bob", "alice"])
    );
}

#[test]
fn a_cycle_for_another_issue_is_not_held_back() {
    let w = World::new("start-other");
    let _lock = held(&w.state().join("8.lock"));
    let r = w.run7();
    assert_eq!(r.rc, 0);
    assert_eq!(work_calls(&w), "7");
}
