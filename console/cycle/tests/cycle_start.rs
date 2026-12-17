//! What `tehas-cycle cycle` refuses to start, its lock and the notes it
//! leaves. The words and the settings the console checks in front of it are
//! console/src/commands.rs's tests and test/cycle_front_test.sh.

mod common;

use common::{count_lines, has, lacks, World};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::Path;
use tehas_core::home::{Home, State};
use tehas_core::testing::write_exe;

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

/// A comment row recorded while comment approval was on starts nothing once
/// it is off: the supervisor reads the setting as the unit holds it now.
#[test]
fn a_start_from_the_unit_refuses_a_comment_row_with_comment_approval_off() {
    let mut w = World::new("start-comment-off");
    deny_gh(&w);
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
