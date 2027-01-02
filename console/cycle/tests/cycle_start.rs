//! What `tehas-cycle cycle` refuses to start, its lock and the notes it
//! leaves. The words and the settings the console checks in front of it are
//! console/src/commands.rs's tests and test/cycle_front_test.sh.

mod common;

use common::{count_lines, has, lacks, Faulted, SiteStand, World};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::Path;
use tehas_core::home::{Home, State};
use tehas_core::testing::write_exe;
use tehas_ports::fake::{BlueprintsOp, Clock, Fault, Op, TicketsOp, World as FakeWorld};
use tehas_ports::{At, ChangeState, CloseReason, Mark, State as Word, TicketKey};

/// What tehas work was called with.
fn work_calls(w: &World) -> String {
    w.calls("fake-work").trim_end().to_string()
}

/// No gh stands on the PATH: the recorder of a denial takes its place, so a
/// call to GitHub is a call that failed and a line in the recorder. These
/// cycles are refused before any call, so the recorder must stay empty.
fn deny_gh(w: &World) {
    write_exe(
        w.t().join("bin/gh"),
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n",
    )
    .unwrap();
}

/// Nothing was asked of GitHub and tehas work never ran.
#[track_caller]
fn nothing_ran(w: &World) {
    let denied = fs::read_to_string(w.t().join("denied")).unwrap_or_default();
    assert_eq!(format!("{denied}{}", work_calls(w)), "");
}

fn cycle(w: &World, n: &str) -> Value {
    w.row(&["cycle-show", n])["cycle"].clone()
}

/// Outsource was dropped in 2.0 and the runner seam with it: `--runner`, with
/// either of its old words, is an argument tehas-cycle does not know.
#[test]
fn the_runner_flag_is_refused_as_an_unknown_argument_and_nothing_runs() {
    for runner in ["job", "work"] {
        let w = World::new("no-runner-flag");
        deny_gh(&w);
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

#[test]
fn a_second_cycle_for_the_same_issue_runs_nothing_exit_3() {
    let w = World::new("start-second");
    deny_gh(&w);
    let _lock = held(&w.state().join("7.lock"));
    let r = w.run7();
    assert_eq!(r.rc, 3);
    has(&r.out, "a cycle for #7 is already running");
    nothing_ran(&w);
    assert_eq!(cycle(&w, "7"), Value::Null);
}

#[test]
fn systemds_invocation_id_is_a_start_from_the_unit_too() {
    let mut w = World::new("start-invocation");
    deny_gh(&w);
    w.env("INVOCATION_ID", "0123456789abcdef");
    let r = w.run7();
    assert_eq!(r.rc, 77);
    assert_eq!(work_calls(&w), "");
}

/// The live view names the console of a cycle from its start on.
// Harm: the lines of an earlier attempt are read as those of this one.
#[test]
fn a_cycle_begins_with_an_empty_console() {
    let mut w = World::new("start-console");
    deny_gh(&w);
    w.env("TEHAS_CYCLE_FROM", "unit");
    let console = Home::new(&w.home).live_console(7);
    fs::create_dir_all(console.parent().unwrap()).unwrap();
    fs::write(&console, "a line of the attempt before\n").unwrap();
    // A start that is refused is no attempt, and leaves the file.
    assert_eq!(w.run7().rc, 77);
    assert_ne!(fs::read_to_string(&console).unwrap(), "");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    let r = w.run7();
    assert_eq!(cycle(&w, "7")["attempt"], 1, "{}", r.out);
    assert_eq!(fs::read_to_string(&console).unwrap(), "");
}

/// A row whose proof is a comment starts nothing, whatever the instance sets.
#[test]
fn a_start_from_the_unit_refuses_a_comment_row() {
    let mut w = World::new("start-comment");
    deny_gh(&w);
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.env("TEHAS_COMMENT_APPROVAL", "on");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    w.by_comment();
    let r = w.run7();
    assert_eq!(r.rc, 77, "{:?}", r.out);
    has(
        &r.out,
        "refuse #7: the approval on record is a comment, which starts no cycle",
    );
    nothing_ran(&w);
    assert_eq!(cycle(&w, "7"), Value::Null);
    assert_eq!(starts(&w), 0);
}

/// So does a refresh's row over it, which holds no proof of its own.
#[test]
fn a_start_from_the_unit_refuses_a_refresh_over_a_comment_row() {
    let mut w = World::new("start-comment-refresh");
    deny_gh(&w);
    w.env("TEHAS_CYCLE_FROM", "unit");
    started_on(&w, "alice", "approved");
    w.by_comment();
    w.approve("alice", "refresh", 1_760_000_000, REFRESH);
    let before = w.attempt();
    let r = w.run7();
    assert_eq!(w.attempt(), before, "{:?}", r.out);
    assert_eq!(r.rc, 77, "{:?}", r.out);
    has(
        &r.out,
        "refuse #7: the approval on record is a comment, which starts no cycle",
    );
    nothing_ran(&w);
}

/// A start from the unit asks the proof of the row a derived one rests on.
#[test]
fn a_start_from_the_unit_asks_the_proof_of_the_first_row() {
    for how in ["refresh", "millwright"] {
        for (proof, starts) in [("'event'", true), ("NULL", false)] {
            let mut w = World::new("start-first-proof");
            deny_gh(&w);
            w.env("TEHAS_CYCLE_FROM", "unit");
            started_on(&w, "alice", "approved");
            let changed = rusqlite::Connection::open(Home::new(&w.home).state(State::StoreDb))
                .unwrap()
                .execute(&format!("UPDATE approvals SET proof = {proof}"), [])
                .unwrap();
            assert_eq!(changed, 1);
            let extra = if how == "refresh" { REFRESH } else { &[] };
            w.approve("alice", how, 1_760_000_000, extra);
            let before = w.attempt();
            let r = w.run7();
            assert_eq!(w.attempt() != before, starts, "{how} {proof}: {}", r.out);
            if starts {
                continue;
            }
            assert_eq!(r.rc, 77, "{how}: {}", r.out);
            has(
                &r.out,
                "refuse #7: the approval on record rests on one with no proof a start may rest on",
            );
            nothing_ran(&w);
        }
    }
}

/// A derived row with no root on record rests on nothing a person gave: it
/// starts nothing.
#[test]
fn a_start_from_the_unit_refuses_a_derived_row_with_no_root() {
    let mut w = World::new("start-no-root");
    deny_gh(&w);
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
    deny_gh(&w);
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
    deny_gh(&w);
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
fn a_store_that_cannot_be_used_or_is_not_installed_stops_the_cycle_at_78_before_github_is_asked() {
    let w = World::new("start-corrupt");
    deny_gh(&w);
    w.store_answers(
        "cycle-start",
        78,
        "store: corrupt: the file is not a database",
        0,
    );
    assert_eq!(w.run7().rc, 78);
    nothing_ran(&w);

    let w = World::new("start-no-store");
    deny_gh(&w);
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
        deny_gh(&w);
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

// --- The starts that ask the site ---------------------------------------------
// The launched cycle on the fake served on its sockets: what the site was
// asked, in order, and what it was sent stand in its own log.

const READ: Op = Op::Blueprints(BlueprintsOp::Blueprint);
const LABELS: Op = Op::Tickets(TicketsOp::Ticket);
const WHAT_IS: Op = Op::Tickets(TicketsOp::WhatIs);
const UNMARK: Op = Op::Tickets(TicketsOp::Unmark);

/// A site that failed on its own side.
const FAILED: Fault = Fault::Server { applied: false };

/// The answers that are no answer, in the ports' words.
const UNREAD: [Fault; 4] = [
    Fault::Malformed,
    Fault::Inconsistent,
    Fault::TooLarge,
    Fault::Cut,
];

/// The line of a write that takes needs-human-attention off.
const ATTENTION_OFF: &str = "unmark State(NeedsPerson)";

/// #7 as the site holds it, open and running, with these marks beside.
fn issue_7(marks: &[Word]) -> FakeWorld {
    FakeWorld::new()
        .named("acme/widget")
        .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
        .ticket(7, |t| {
            marks.iter().fold(
                t.title("Install.sh checks the instance env")
                    .mark(Mark::State(Word::Running)),
                |t, m| t.mark(Mark::State(*m)),
            )
        })
}

/// A host of its own on #7 open, none of its calls faulted.
fn on_open(name: &str) -> (World, SiteStand) {
    let mut w = World::new(name);
    let s = w.stand_on(&issue_7(&[]), |f| f);
    (w, s)
}

/// A host of its own on #7 with needs-human-attention on it.
fn on_attention(name: &str, wrap: impl FnOnce(Faulted) -> Faulted) -> (World, SiteStand) {
    let mut w = World::new(name);
    let s = w.stand_on(&issue_7(&[Word::NeedsPerson]), wrap);
    (w, s)
}

/// The cycle's attempt and whether it ended.
fn attempt_ended(w: &World, n: &str) -> (Option<u64>, bool) {
    let c = cycle(w, n);
    (c["attempt"].as_u64(), !c["ended_at"].is_null())
}

/// The start refused its number: no tehas work, and no write sent.
#[track_caller]
fn no_work_no_write(w: &World, s: &SiteStand) {
    assert_eq!(work_calls(w), "");
    assert_eq!(s.sent(), "");
}

/// The start went nowhere: no tehas work, and the site was asked nothing.
#[track_caller]
fn nothing_asked(w: &World, s: &SiteStand) {
    assert_eq!(work_calls(w), "");
    assert_eq!(s.ops(), []);
}

/// How often the site was sent the write that takes the attention label off.
fn attention_offs(s: &SiteStand) -> usize {
    count_lines(&s.sent(), ATTENTION_OFF)
}

// The factory works on open issues only. What the number is decides it, and
// it is asked before a label is changed, a comment is posted or a container
// starts.
#[test]
fn a_closed_issue_is_asked_for_and_refused_no_cycle_no_label_no_comment() {
    let mut w = World::new("start-closed");
    let closed = FakeWorld::new().ticket(7, |t| t.closed(CloseReason::Done));
    let s = w.stand_on(&closed, |f| f);
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(&r.out, "refuse #7: the issue is closed");
    assert_eq!(s.ops(), [READ]);
    no_work_no_write(&w, &s);
    // It still said it came up, and its record is ended as a refusal.
    let c = cycle(&w, "7");
    assert_eq!(
        json!([c["attempt"], !c["ended_at"].is_null(), c["end_reason"]]),
        json!([1, true, null])
    );
    // Its line of history says it was refused, with the unit's exit status.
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

#[test]
fn a_refused_start_whose_end_the_store_will_not_take_is_an_error_and_the_next_start_replaces_its_row(
) {
    let mut w = World::new("start-refused-end");
    let closed = FakeWorld::new().ticket(7, |t| t.closed(CloseReason::Done));
    let _closed = w.stand_on(&closed, |f| f);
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
    let _open = w.stand_on(&issue_7(&[]), |f| f);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(cycle(&w, "7")["attempt"], 2);
}

#[test]
fn the_number_of_a_pull_request_is_refused_open_merged_or_closed() {
    let at = At::new(tehas_core::time::now());
    let merged = ChangeState::Merged {
        at,
        by: None,
        commit: None,
    };
    for state in [ChangeState::Open, merged, ChangeState::Closed { at }] {
        let mut w = World::new("start-pr");
        let world = FakeWorld::new().change(9, "feature/x", |c| c.state(state.clone()));
        let s = w.stand_on(&world, |f| f);
        let r = w.cycle(&["9"]);
        assert_eq!(r.rc, 65, "{state:?}");
        has(
            &r.out,
            "refuse #9: it is a pull request, not an issue the factory works on",
        );
        no_work_no_write(&w, &s);
        assert_eq!(attempt_ended(&w, "9"), (Some(1), true));
    }
}

#[test]
fn an_answer_that_cannot_be_read_is_a_refusal_not_a_guess() {
    for fault in UNREAD {
        let mut w = World::new("start-unread");
        let s = w.stand_on(&issue_7(&[]), |f| f.on(READ, fault));
        let r = w.run7();
        assert_eq!(r.rc, 65, "{fault:?}");
        has(
            &r.out,
            "refuse #7: the adapter's answer for it could not be read",
        );
        // An answer that is no answer asks no second time.
        assert_eq!(s.ops(), [READ], "{fault:?}");
        no_work_no_write(&w, &s);
    }

    // The site could not be reached at all: three tries, then a refusal that
    // says the ask failed, which is not an answer that is unreadable.
    let mut w = World::new("start-unreached");
    let s = w.stand_on(&issue_7(&[]), |f| f.on(READ, FAILED));
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: the adapter could not be asked what the number is (3 tries, the last: the site failed; it may have been sent)",
    );
    lacks(&r.out, "could not be read");
    assert_eq!(s.ops(), [READ; 3]);
    no_work_no_write(&w, &s);
    assert_eq!(attempt_ended(&w, "7"), (Some(1), true));

    // A call that only failed is retried: the cycle the dispatcher already
    // authorized still starts.
    let mut w = World::new("start-retried");
    let s = w.stand_on(&issue_7(&[]), |f| f.on(READ, FAILED).times(2));
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    // Three asks of what the number is, then the one read of its labels.
    assert_eq!(s.ops()[..4], [READ, READ, READ, LABELS]);
    assert_eq!(s.count(READ), 3);
    assert_eq!(work_calls(&w), "7");
    lacks(&r.out, "refuse #7");
}

/// Who edited the body comes with the one read of what the number is: the
/// start makes it once, before the read of the labels, and asks for no
/// history of the body, and the report asks for neither, whether the issue was
/// touched since it was opened or not.
#[test]
fn who_edited_the_body_is_read_once_before_the_labels_and_never_by_the_report() {
    for (name, touched) in [("start-untouched", false), ("start-touched", true)] {
        let mut w = World::new(name);
        let world = issue_7(&[]);
        if touched {
            world.add_comment(7, "alice", "A word on it.");
        }
        let s = w.stand_on(&world, |f| f);
        let r = w.run7();
        assert_eq!(r.rc, 0, "{name}: {}", r.out);
        assert_eq!(s.ops()[..2], [READ, LABELS], "{name}");
        assert_eq!(s.count(READ), 1, "{name}");
        for op in [BlueprintsOp::BodyEdits, BlueprintsOp::BodyEditsOf] {
            assert_eq!(s.count(Op::Blueprints(op)), 0, "{name}");
        }
        assert_eq!(work_calls(&w), "7");
        lacks(&r.out, "refuse #7");
    }
}

#[test]
fn labels_the_site_cannot_be_asked_about_refuse_the_start_after_three_tries() {
    let mut w = World::new("start-labels-unasked");
    let s = w.stand_on(&issue_7(&[]), |f| f.on(LABELS, FAILED));
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: the adapter could not be asked for its labels (3 tries, the last: the site failed; it may have been sent)",
    );
    lacks(&r.out, "could not be read");
    // The read of the number came through; only the labels ask failed,
    // three times, and nothing ran.
    assert_eq!(s.ops(), [READ, LABELS, LABELS, LABELS]);
    no_work_no_write(&w, &s);
    assert_eq!(attempt_ended(&w, "7"), (Some(1), true));
}

#[test]
fn an_unreadable_answer_of_the_labels_read_is_a_refusal_not_a_guess() {
    for fault in UNREAD {
        let mut w = World::new("start-labels-unread");
        let s = w.stand_on(&issue_7(&[]), |f| f.on(LABELS, fault));
        let r = w.run7();
        assert_eq!(r.rc, 65, "{fault:?}");
        has(
            &r.out,
            "refuse #7: the adapter's answer for its labels could not be read",
        );
        // An answer that is no answer asks no second time.
        assert_eq!(s.ops(), [READ, LABELS], "{fault:?}");
        no_work_no_write(&w, &s);
    }
}

#[test]
fn a_number_that_is_no_issue_is_asked_what_it_is_and_is_taken_on_the_answer() {
    // The read says #7 is no issue, a pull request among them: the number
    // is then asked what it is, and that answer decides. It is an answer,
    // not a failure: the read is not tried again.
    let change_7 = || FakeWorld::new().change(7, "feature/x", |c| c);
    let mut w = World::new("start-no-issue");
    let s = w.stand_on(&change_7(), |f| f);
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: it is a pull request, not an issue the factory works on",
    );
    assert_eq!(s.ops(), [READ, WHAT_IS]);
    no_work_no_write(&w, &s);

    // When that ask answers nothing at all, the start refuses as an
    // unreadable answer: the number is not taken as a pull request on a
    // guess, and it is not taken as an issue either.
    let mut w = World::new("start-no-issue-ask");
    let s = w.stand_on(&change_7(), |f| f.on(WHAT_IS, FAILED));
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: the adapter's answer for it could not be read",
    );
    lacks(&r.out, "it is a pull request");
    assert_eq!(s.ops(), [READ, WHAT_IS]);
    no_work_no_write(&w, &s);
    assert_eq!(attempt_ended(&w, "7"), (Some(1), true));
}

#[test]
fn a_number_that_names_nothing_is_refused_on_its_null_answer() {
    // That the number names nothing is an answer, not a failure: the start
    // takes it neither as a pull request nor as an issue, and asks once.
    let mut w = World::new("start-no-issue-null");
    let s = w.stand_on(&FakeWorld::new(), |f| f);
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "refuse #7: the adapter's answer for it could not be read",
    );
    lacks(&r.out, "it is a pull request");
    assert_eq!(s.ops(), [READ, WHAT_IS]);
    no_work_no_write(&w, &s);
}

#[test]
fn an_open_issue_is_asked_for_first_before_its_cycle_starts() {
    let (w, s) = on_open("start-first");
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(s.ops()[0], READ);
    assert_eq!(work_calls(&w), "7");
}

// --restart is the answer to a handoff: pi-rukas's attention gate lets it
// through. The cycle's container cannot take a label off (the relay refuses
// it), so the cycle takes needs-human-attention off on the host before the
// runner starts.
#[test]
fn a_cycle_restarts_only_an_issue_that_carries_needs_human_attention() {
    let mut w = World::new("start-restart");
    // Twice on an issue without the label, each time as the site holds it
    // before the cycle.
    for _ in 0..2 {
        let _plain = w.stand_on(&issue_7(&[]), |f| f);
        assert_eq!(w.run7().rc, 0);
        assert_eq!(work_calls(&w), "7");
        w.clear_calls();
    }
    let s = w.stand_on(&issue_7(&[Word::NeedsPerson]), |f| f);
    w.run7();
    assert_eq!(work_calls(&w), "7 --restart");
    assert_eq!(attention_offs(&s), 1);
    // Taken off right after the reads of what the number is and of its
    // labels, and the first write of them all.
    assert_eq!(s.ops()[..3], [READ, LABELS, UNMARK]);
    assert_eq!(s.sent().lines().next(), Some(ATTENTION_OFF));
}

#[test]
fn a_restart_whose_label_cannot_be_taken_off_still_runs_and_the_log_says_so() {
    let (w, s) = on_attention("start-restart-fails", |f| {
        f.on(UNMARK, FAILED).mark(Mark::State(Word::NeedsPerson))
    });
    let r = w.run7();
    assert_eq!(work_calls(&w), "7 --restart");
    assert_eq!(attention_offs(&s), 3);
    has(
        &r.out,
        "WARN: #7: needs-human-attention could not be taken off before its restart",
    );
}

/// A person took the label off between the read and the write: the site
/// answers that it is done, or that it finds no such thing, and either is
/// what the restart wants.
#[test]
fn a_restart_whose_label_a_person_took_off_already_is_not_tried_again() {
    let seven = || TicketKey::Number(7.try_into().unwrap());
    let off = move |w: &FakeWorld| {
        use tehas_ports::{Actor, Caller, Scope, Site};
        let site = tehas_ports::fake::FakeSite::new(w);
        let by = Actor::Ours(Scope::Full);
        let mut h = site.ticket_writes(&by, Caller::new("person")).unwrap();
        h.unmark(&seven(), &Mark::State(Word::NeedsPerson)).unwrap();
    };
    let gone = move |w: &FakeWorld| {
        assert!(w.move_ticket(&seven(), TicketKey::Number(70.try_into().unwrap())));
    };
    type Change = Box<dyn Fn(&FakeWorld) + Send + Sync>;
    let cases: [(&str, Change); 2] = [("off", Box::new(off)), ("gone", Box::new(gone))];
    for (name, change) in cases {
        let (w, s) = on_attention(&format!("start-restart-{name}"), |f| {
            f.when(UNMARK, 1, change)
        });
        let r = w.run7();
        assert_eq!(work_calls(&w), "7 --restart", "{name}");
        assert_eq!(attention_offs(&s), 1, "{name}");
        lacks(&r.out, "could not be taken off");
    }
}

/// From the unit, the attention label comes off only on a start whose
/// decision saw it on a list read whole and answered it, as its approval
/// says. One found only at the cycle's start refuses the start: no label
/// comes off and nothing runs.
#[test]
fn a_hold_the_starts_decision_did_not_see_refuses_the_start() {
    let (mut w, s) = on_attention("start-attention-unseen", |f| f);
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    let r = w.run7();
    assert_eq!(r.rc, 65);
    has(
        &r.out,
        "is on it, and the decision that started it did not see it there",
    );
    assert_eq!(attention_offs(&s), 0);
    no_work_no_write(&w, &s);

    let (mut w, s) = on_attention("start-attention-seen", |f| f);
    w.env("TEHAS_CYCLE_FROM", "unit");
    let input = w.fx.join("attention.json");
    fs::write(&input, r#"{"attention":true}"#).unwrap();
    w.approve(
        "alice",
        "approved",
        1_760_000_000,
        &["--input-file", &input.display().to_string()],
    );
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(work_calls(&w), "7 --restart");
    assert_eq!(attention_offs(&s), 1);
}

/// The arguments that point an outage retry at the root [`started_on`]
/// records: the approval of the first start of #7.
const ROOT: &[&str] = &["--rests-issue-at", "1700000000"];

/// A refresh row carries its pull request and head, as approval-record
/// requires of that kind.
const REFRESH: &[&str] = &[
    "--refresh-pr",
    "40",
    "--refresh-head",
    "0123456789abcdef0123456789abcdef01234567",
];

/// #7 started once on `by`'s approval of `how`, and that cycle ended: the
/// root a millwright, refresh or retry row rests on.
fn started_on(w: &World, by: &str, how: &str) {
    w.t_ended(by, how, &[]);
}

/// The check covers new starts only. The park retries read the hold on
/// purpose when they decide to start, and the outage retry and the refresh
/// continue a cycle that was already granted: each kind passes with no
/// attention mark on its approval, starts with --restart and takes the
/// label off.
#[test]
fn each_park_retry_passes_the_attention_check() {
    for (how, tag, extra) in [
        ("answer", "answer", &[][..]),
        ("reply", "reply", &[][..]),
        ("outage-retry", "outage", ROOT),
        ("refresh", "refresh", REFRESH),
    ] {
        let (mut w, s) = on_attention(&format!("start-attention-{tag}"), |f| f);
        w.env("TEHAS_CYCLE_FROM", "unit");
        // A derived row rests on the person's approval of a start before it.
        if matches!(how, "outage-retry" | "refresh") {
            started_on(&w, "alice", "approved");
        }
        w.approve("alice", how, 1_760_000_000, extra);
        let r = w.run7();
        assert_eq!(r.rc, 0, "{how}: {}", r.out);
        assert_eq!(work_calls(&w), "7 --restart", "{how}");
        assert_eq!(attention_offs(&s), 1, "{how}");
    }
}

#[test]
fn a_start_of_an_issue_without_needs_human_attention_takes_no_label_off() {
    let (w, s) = on_open("start-no-label");
    w.run7();
    assert_eq!(work_calls(&w), "7");
    assert_eq!(attention_offs(&s), 0);
}

#[test]
fn it_says_that_it_holds_its_lock_and_lets_go_of_it_at_the_end() {
    let (w, _s) = on_open("start-lock");
    // While tehas work runs, no other holder gets the issue's lock.
    w.work(
        r#"flock -n "$T_CYCLES/7.lock" true && echo free >>"$T/calls/lock" || echo held >>"$T/calls/lock""#,
    );
    for _ in 0..6 {
        assert_eq!(w.run7().rc, 0);
    }
    assert_eq!(w.calls("lock"), "held\n".repeat(6));
    assert_eq!(attempt_ended(&w, "7"), (Some(6), true));
    let f = File::create(w.state().join("7.lock")).unwrap();
    assert!(f.try_lock().is_ok(), "the lock is still held");
}

// A run leaves its lock and the carriers kept to the next start beside it;
// its record and its line of history are on the store.
#[test]
fn a_cycle_leaves_its_lock_and_the_suffixed_notes_and_its_history_on_the_store() {
    let (w, _s) = on_open("start-notes");
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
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
fn a_cycle_for_another_issue_is_not_held_back() {
    let (w, _s) = on_open("start-other");
    let _lock = held(&w.state().join("8.lock"));
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(work_calls(&w), "7");
}

// --- The start on the state store ---------------------------------------------
#[test]
fn a_cycle_run_by_hand_is_on_record_as_one_uses_no_approval_and_runs_work_with_its_attempt() {
    let (w, _s) = on_open("start-hand");
    w.work(r#"printf "%s\n" "${TEHAS_CYCLE_ATTEMPT:-none}" >"$T/calls/attempt""#);
    w.approve("alice", "approved", 1_760_000_000, &[]);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("attempt"), "1\n");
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
    let (w, _s) = on_open("start-attempt");
    w.work(r#"printf "%s\n" "${TEHAS_CYCLE_ATTEMPT:-none}" >"$T/calls/attempt""#);
    w.run7();
    assert_eq!(w.calls("attempt"), "1\n");
    w.run7();
    assert_eq!(w.calls("attempt"), "2\n");
}

#[test]
fn from_the_unit_a_start_uses_the_approval_the_dispatcher_recorded_and_the_account_is_on_record() {
    let (mut w, _s) = on_open("start-unit");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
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
fn from_the_unit_no_approval_waiting_starts_nothing_exit_77_before_any_label_comment_or_call() {
    let (mut w, s) = on_open("start-unapproved");
    w.env("TEHAS_CYCLE_FROM", "unit");
    record_store_calls(&w);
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
    nothing_asked(&w, &s);
    assert_eq!(cycle(&w, "7"), Value::Null);
    // A used approval is no approval for a second start (A3).
    w.approve("alice", "approved", 1_760_000_000, &[]);
    assert_eq!(w.run7().rc, 0);
    assert_eq!(starts(&w), 1);
    w.clear_calls();
    let asked = s.ops().len();
    assert_eq!(w.run7().rc, 77);
    assert_eq!(work_calls(&w), "");
    assert_eq!(s.ops().len(), asked, "the site was asked");
    assert_eq!(cycle(&w, "7")["attempt"], 1);
}

/// The store of the runs keeps each of its calls on record.
fn record_store_calls(w: &World) {
    let bin = w.home.join("libexec/store");
    fs::remove_file(&bin).unwrap();
    let store = w.t().join("store-bin");
    let body = format!(
        "#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >>\"$T/calls/store\"\nexec '{}' \"$@\"\n",
        store.display()
    );
    write_exe(&bin, body).unwrap();
}

/// A person's approval starts a cycle only while its account stands on the
/// list now, and the supervisor is where that is read: a row the poll took
/// up before the list changed refuses the start. The host's own row names
/// no account and needs no list.
#[test]
fn a_start_from_the_unit_refuses_an_approval_by_an_account_off_the_list() {
    let (mut w, s) = on_open("start-off-list");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("mallory", "approved", 1_760_000_000, &[]);
    let r = w.run7();
    assert_eq!(r.rc, 77, "{:?}", r.out);
    has(
        &r.out,
        "refuse #7: the approval on record is by mallory, not on the list of accounts that may label",
    );
    nothing_asked(&w, &s);
    assert_eq!(cycle(&w, "7"), Value::Null);
    // The host's own row is its kind, not an account's: the same start runs.
    w.approve("host", "host", 1_760_000_060, &[]);
    assert_eq!(w.run7().rc, 0);
    assert_eq!(cycle(&w, "7")["attempt"], 1);
}

/// The rows a person gave that are not label approvals are checked against
/// the list as the approved row is: an answer or a reply by an account off
/// the list starts nothing, and by an account on it starts.
#[test]
fn a_start_from_the_unit_refuses_an_answer_or_a_reply_by_an_account_off_the_list() {
    for how in ["answer", "reply"] {
        let (mut w, s) = on_open(&format!("start-off-list-{how}"));
        w.env("TEHAS_CYCLE_FROM", "unit");
        w.approve("mallory", how, 1_760_000_000, &[]);
        let r = w.run7();
        assert_eq!(r.rc, 77, "{how}: {}", r.out);
        has(
            &r.out,
            "refuse #7: the approval on record is by mallory, not on the list of accounts that may label",
        );
        nothing_asked(&w, &s);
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
    for (by, how, extra) in [
        ("alice", "outage-retry", ROOT),
        ("tehas-bot", "millwright", &[][..]),
        ("alice", "refresh", REFRESH),
    ] {
        let (mut w, s) = on_open(&format!("start-root-off-{how}"));
        w.env("TEHAS_CYCLE_FROM", "unit");
        started_on(&w, "mallory", "approved");
        w.approve(by, how, 1_760_000_000, extra);
        let r = w.run7();
        assert_eq!(r.rc, 77, "{how}: {}", r.out);
        has(
            &r.out,
            "refuse #7: the approval on record rests on one by mallory, not on the list of accounts that may label",
        );
        nothing_asked(&w, &s);
        assert_eq!(cycle(&w, "7")["attempt"], 1, "{how}");

        for (root_by, root_how) in [("alice", "approved"), ("host", "host")] {
            let (mut w, _s) = on_open(&format!("start-root-{root_how}-{how}"));
            w.env("TEHAS_CYCLE_FROM", "unit");
            started_on(&w, root_by, root_how);
            w.approve(by, how, 1_760_000_000, extra);
            let r = w.run7();
            assert_eq!(r.rc, 0, "{how} on {root_how}: {}", r.out);
            assert_eq!(cycle(&w, "7")["attempt"], 2, "{how} on {root_how}");
        }
    }
}

#[test]
fn a_start_that_timed_out_before_the_store_took_it_is_asked_again() {
    let (mut w, _s) = on_open("start-again");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    start_times_out(&w, false);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(starts(&w), 2);
    assert_eq!(cycle(&w, "7")["attempt"], 1);
}

#[test]
fn the_account_on_record_is_the_approvals_whatever_is_approved_after_the_start() {
    let (mut w, _s) = on_open("start-account");
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.approve("alice", "approved", 1_760_000_000, &[]);
    // While the cycle runs, a poll records bob's approval of a later label.
    w.work(r#"TEHAS_HOME=$T/home/tehas "$T/store-bin" approval-record 7 --at 1760000100 --by bob --how approved --label tehas:ready --body-sha "$(printf a%.0s {1..64})" >/dev/null"#);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(cycle(&w, "7")["started_by"], "alice");
    assert_eq!(w.history0()["by"], "alice");
    let a = w.row(&["approval-current", "7"]);
    assert_eq!(
        json!([a["approval"]["by"], a["current"]["by"]]),
        json!(["bob", "alice"])
    );
}
