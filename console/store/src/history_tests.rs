//! history-show.

use crate::verbs_tests::*;
use serde_json::{json, Value};
use std::path::Path;

fn rows(home: &Path, args: &[&str]) -> Vec<Value> {
    let mut all = vec!["history-show"];
    all.extend(args);
    ok(home, &all)["rows"].as_array().unwrap().clone()
}

/// `(kind, issue, at)` of each row, in the order answered.
fn keys(rows: &[Value]) -> Vec<(String, i64, i64)> {
    rows.iter()
        .map(|r| {
            (
                r["kind"].as_str().unwrap().to_string(),
                r["issue"].as_i64().unwrap(),
                r["at"].as_i64().unwrap(),
            )
        })
        .collect()
}

/// A cycle of `issue` started by `how` and ended at `at`.
fn cycle(home: &Path, issue: i64, how: &str, at: i64) {
    let (_l, a) = start_by(home, issue, "alice", how, at - 10);
    ok_at(
        home,
        at,
        &[
            "cycle-end",
            &issue.to_string(),
            "--attempt",
            &a.to_string(),
            "--status",
            "failed",
            "--step",
            "review",
            "--rc",
            "3",
            "--pr",
            "40",
            "--provider",
        ],
    );
}

/// A refresh of `issue` that ran as an easy merge and ended at `at`. The
/// approval of its start carries `--easy`, which is where `history-show` reads
/// the mark from (#1751).
fn easy_refresh(home: &Path, issue: i64, at: i64) {
    let at_s = (at - 10).to_string();
    ok_at(
        home,
        at - 10,
        &[
            "approval-record",
            &issue.to_string(),
            "--at",
            &at_s,
            "--by",
            "alice",
            "--how",
            "refresh",
            "--body-sha",
            SHA,
            "--refresh-pr",
            "40",
            "--refresh-head",
            "0123456789abcdef0123456789abcdef01234567",
            "--easy",
        ],
    );
    let (_l, a) = {
        let lock = hold(home, issue);
        let v = ok_at(home, at - 5, &["cycle-start", &issue.to_string()]);
        (lock, v["attempt"].as_i64().unwrap())
    };
    end(home, issue, a, "failed");
}

/// A planning turn of `issue` that finished at `at`, filing one issue.
fn turn(home: &Path, issue: i64, at: i64) {
    let brief = write_file(home, &format!("brief-{issue}.md"), b"brief");
    ok_at(
        home,
        at - 10,
        &[
            "plan-begin",
            &issue.to_string(),
            "--by",
            "bob",
            "--label",
            "tehas:plan",
            "--brief-file",
            brief.to_str().unwrap(),
        ],
    );
    // A record of `tehas:refine` is read as it is.
    conn(home)
        .execute("UPDATE planning SET label = 'tehas:refine'", [])
        .unwrap();
    ok_at(
        home,
        at,
        &[
            "plan-end",
            &issue.to_string(),
            "--turn",
            "1",
            "--outcome",
            "finished",
            "--rc",
            "0",
            "--session",
            "s1",
            "--filed",
            "9=https://example.test/o/r/issues/9",
        ],
    );
}

#[test]
fn history_show_with_nothing_is_an_empty_list() {
    let home = home("history-empty");
    let v = ok(&home, &["history-show"]);
    assert_eq!(
        v,
        json!({"api":1,"verb":"history-show","ok":true,"rows":[]})
    );
    assert_eq!(rows(&home, &["5"]), Vec::<Value>::new());
}

#[test]
fn history_show_lists_every_column_in_the_order_written() {
    let home = home("history-order");
    cycle(&home, 11, "approved", NOW + 30);
    turn(&home, 10, NOW + 20);
    cycle(&home, 10, "approved", NOW + 20);
    cycle(&home, 10, "millwright", NOW + 40);
    let all = rows(&home, &[]);
    // In the order the ends were written, whatever their times and issues:
    // one sequence across both tables.
    assert_eq!(
        keys(&all),
        vec![
            ("cycle".to_string(), 11, NOW + 30),
            ("plan".to_string(), 10, NOW + 20),
            ("cycle".to_string(), 10, NOW + 20),
            ("cycle".to_string(), 10, NOW + 40),
        ]
    );
    let seqs: Vec<i64> = all.iter().map(|r| r["seq"].as_i64().unwrap()).collect();
    assert_eq!(seqs, vec![1, 2, 3, 4]);
    let c = all[2].clone();
    let id = c["id"].clone();
    assert_eq!(
        c,
        json!({"kind":"cycle","id":id,"issue":10,"attempt":1,"at":NOW + 20,"status":"failed",
               "step":"review","by":"alice","how":"approved","pr":40,"started_at":NOW + 10,"rc":3,
               "cap":null,"park_reason":null,"failure_kind":null,"failure_cause":null,
               "provider":true,"parked":false,"easy":false,"seq":3})
    );
    let p = all[1].clone();
    let id = p["id"].clone();
    assert_eq!(
        p,
        json!({"kind":"plan","id":id,"issue":10,"turn":1,"at":NOW + 20,"outcome":"finished",
               "session":"s1","started_at":NOW + 10,"rc":0,"by":"bob","label":"tehas:refine","seq":2,
               "filed":["https://example.test/o/r/issues/9"],"auto":false})
    );
}

#[test]
fn history_show_takes_an_issue_a_kind_and_a_how() {
    let home = home("history-filter");
    cycle(&home, 10, "approved", NOW + 20);
    cycle(&home, 10, "refresh", NOW + 30);
    cycle(&home, 11, "refresh", NOW + 35);
    turn(&home, 10, NOW + 25);
    assert_eq!(rows(&home, &["10"]).len(), 3);
    assert_eq!(rows(&home, &["11"]).len(), 1);
    assert_eq!(
        keys(&rows(&home, &["10", "--kind", "plan"])),
        vec![("plan".to_string(), 10, NOW + 25)]
    );
    assert_eq!(
        keys(&rows(&home, &["10", "--kind", "cycle"])),
        vec![
            ("cycle".to_string(), 10, NOW + 20),
            ("cycle".to_string(), 10, NOW + 30)
        ]
    );
    // --how keeps the cycles started that way; a plan row has no how.
    assert_eq!(
        keys(&rows(&home, &["--how", "refresh"])),
        vec![
            ("cycle".to_string(), 10, NOW + 30),
            ("cycle".to_string(), 11, NOW + 35)
        ]
    );
    assert_eq!(
        keys(&rows(&home, &["10", "--kind", "cycle", "--how", "refresh"])),
        vec![("cycle".to_string(), 10, NOW + 30)]
    );
    assert_eq!(rows(&home, &["10", "--how", "hand"]), Vec::<Value>::new());
}

#[test]
fn history_show_takes_the_millwright_under_its_word() {
    let home = home("history-millwright");
    // A person's label and two millwright starts: a read of the millwright's
    // word keeps the two and no other, and the old word is no filter.
    cycle(&home, 12, "approved", NOW);
    cycle(&home, 12, "millwright", NOW + 30);
    cycle(&home, 12, "millwright", NOW + 60);
    assert_eq!(
        keys(&rows(
            &home,
            &["12", "--kind", "cycle", "--how", "millwright"]
        )),
        vec![
            ("cycle".to_string(), 12, NOW + 30),
            ("cycle".to_string(), 12, NOW + 60),
        ]
    );
    assert_eq!(
        keys(&rows(
            &home,
            &["12", "--kind", "cycle", "--how", "approved"]
        )),
        vec![("cycle".to_string(), 12, NOW)]
    );
    let (rc, line) = call(&home, &["history-show", "12", "--how", "fixer"]).unwrap_err();
    assert_eq!(rc, 64);
    assert!(line.contains("--how is not one of millwright,"), "{line}");
}

#[test]
fn history_show_refuses_bad_arguments() {
    for (args, says) in [
        (&["history-show", "x"][..], "<issue> is not a number"),
        (&["history-show", "0"][..], "<issue> is not a number"),
        (&["history-show", "1", "2"][..], "\"2\" unexpected"),
        (
            &["history-show", "--kind", "run"][..],
            "--kind is not one of cycle, plan: \"run\"",
        ),
        (
            &["history-show", "--how", "ready"][..],
            "--how is not one of",
        ),
        (
            &["history-show", "--kind", "plan", "--how", "approved"][..],
            "--how is not taken with --kind plan",
        ),
        (&["history-show", "--kind"][..], "--kind needs a value"),
        (
            &["history-show", "--kind", "cycle", "--kind", "cycle"][..],
            "--kind given twice",
        ),
        (&["history-show", "--all"][..], "unknown flag"),
    ] {
        let why = usage(args);
        assert!(why.starts_with("usage history-show: "), "{args:?}: {why}");
        assert!(why.contains(says), "{args:?}: {why}");
    }
}

#[test]
fn history_show_keeps_the_easy_mark_of_a_pruned_approval() {
    // The read of #1751. A refresh that ran as an easy merge keeps its mark on the
    // row `history-show` answers even after the row of its approval is gone: a
    // second refresh on the same base is what makes it go, because the keeping that
    // follows a start keeps the base and the starts on it and deletes the rest. The
    // start that merged leaves no row of its own -- an easy merge runs no container --
    // so the newest row of such a record is the row of the merge, and the rules of
    // #1031 read the mark off it to hold a second easy merge back.
    let home = home("history-easy-pruned");
    start(&home, 31);
    easy_refresh(&home, 31, NOW + 40);
    let marked = rows(&home, &["31", "--kind", "cycle"]);
    assert_eq!(
        marked
            .iter()
            .filter(|r| r["how"] == "refresh" && r["easy"] == json!(true))
            .count(),
        1,
        "the row of the easy merge says so: {marked:?}"
    );
    // The next refresh of the same base, whose start's keeping deletes the approval
    // of the start of the easy merge.
    easy_refresh(&home, 31, NOW + 200);
    let after = rows(&home, &["31", "--kind", "cycle"]);
    assert_eq!(
        after
            .iter()
            .filter(|r| r["how"] == "refresh" && r["easy"] == json!(true))
            .count(),
        2,
        "both rows of the easy merges still say so after the keeping: {after:?}"
    );
}

#[test]
fn history_show_keeps_the_easy_mark_past_a_cycle_that_never_ran() {
    // The same read, on the other path that deletes used approvals: a cycle whose
    // runner started no container ends `--never-ran`, which takes every used approval
    // of the issue with it so no later start rests on an approval that started nothing
    // -- the easy merge's row among them, and that row is what the row of its cycle
    // answers `easy` off. With it gone the history would answer a plain `false` for a
    // merge that ran, and the poll, reading no easy merge on the record, would choose
    // that very merge again (#1751). A merge is one merge whether the container it
    // asked for ever ran.
    let home = home("history-easy-never-ran");
    // The easy merge, and the start of the refresh after it, which the runner never
    // started. `--never-ran` is what the unit passes for such a run, with the exit of
    // the runner that made no container.
    start(&home, 33);
    easy_refresh(&home, 33, NOW + 40);
    let (l, a) = {
        let lock = hold(&home, 33);
        // The row of this start is written with its own time and its own head: the
        // helpers share one `at`, and `cycle-start` takes the newest unused row, so a
        // row of a stale `at` would overwrite the approval of the easy merge whose
        // mark this case reads.
        let at = (NOW + 200).to_string();
        let head = "b".repeat(40);
        ok_at(
            &home,
            NOW + 200,
            &[
                "approval-record",
                "33",
                "--at",
                &at,
                "--by",
                "alice",
                "--how",
                "refresh",
                "--body-sha",
                SHA,
                "--refresh-pr",
                "40",
                "--refresh-head",
                &head,
            ],
        );
        let v = ok_at(&home, NOW + 205, &["cycle-start", "33"]);
        assert_eq!(
            one::<i64>(&home, "SELECT started_easy FROM approvals WHERE issue = 33"),
            0,
            "this start is not the easy merge: its row is its own"
        );
        (lock, v["attempt"].as_i64().unwrap())
    };
    ok_at(
        &home,
        NOW + 210,
        &[
            "cycle-end",
            "33",
            "--attempt",
            &a.to_string(),
            "--status",
            "unknown",
            "--rc",
            "4",
            "--parked",
            "--never-ran",
        ],
    );
    drop(l);
    let after = rows(&home, &["33", "--kind", "cycle"]);
    assert_eq!(
        after
            .iter()
            .filter(|r| r["how"] == "refresh" && r["easy"] == json!(true))
            .count(),
        1,
        "the row of the merge that ran says so although a later end deleted the \
         used rows: {after:?}"
    );
    // Of the used approvals the end leaves one: the marked row. The record still holds
    // no base for a later start to rest on, which is what `--never-ran` is for.
    assert_eq!(
        count(&home, "approvals WHERE issue = 33 AND used_by IS NOT NULL"),
        1,
        "the approval of the easy merge is the only used row the end leaves"
    );
}

#[test]
fn history_show_makes_no_issues_row() {
    let home = home("history-reads");
    rows(&home, &["12"]);
    assert_eq!(count(&home, "issues"), 0);
}

/// The word and the flag of the last row of `issue`, None for a field the row
/// leaves out. A null is no field left out.
fn fault_of(home: &Path, issue: i64) -> (Option<String>, Option<bool>) {
    let row = rows(home, &[&issue.to_string()]).pop().unwrap();
    let class = row.get("fault_class").map(|v| v.as_str().unwrap());
    let retry = row.get("retry").map(|v| v.as_bool().unwrap());
    (class.map(str::to_string), retry)
}

/// Ends a cycle of `issue` with `args`, and reads its row.
fn ended_with(home: &Path, issue: i64, args: &[&str]) -> (Option<String>, Option<bool>) {
    let (_l, attempt) = start(home, issue);
    let (n, attempt) = (issue.to_string(), attempt.to_string());
    let mut all = vec!["cycle-end", &n, "--attempt", &attempt];
    all.extend(args);
    ok(home, &all);
    fault_of(home, issue)
}

fn said(class: &str, retry: bool) -> (Option<String>, Option<bool>) {
    (Some(class.to_string()), Some(retry))
}

#[test]
fn a_cycles_row_says_whose_fault_its_end_was() {
    let home = home("history-fault");
    let cases: [(&[&str], &str, bool); 9] = [
        (
            &["aborted", "--failure-kind", "verify-failed"],
            "model",
            false,
        ),
        (&["aborted", "--provider"], "provider", true),
        (&["handoff", "--parked", "--provider"], "provider", true),
        (&["parked", "--parked", "--provider"], "provider", true),
        (&["timeout", "--cap", "wall-clock"], "limit", false),
        (&["killed", "--cap", "process-limit:commit"], "limit", false),
        (&["killed", "--cap", "container-killed"], "unknown", false),
        (&["killed", "--cap", "signal"], "unknown", false),
        (&["aborted"], "unknown", false),
    ];
    for (issue, (args, class, retry)) in (20..).zip(cases) {
        let mut all = vec!["--rc", "10", "--status"];
        all.extend(args);
        let got = ended_with(&home, issue, &all);
        assert_eq!(got, said(class, retry), "{args:?}");
    }
}

#[test]
fn a_row_of_an_end_that_is_nobodys_fault_leaves_the_fields_out() {
    let home = home("history-no-fault");
    let cases: [&[&str]; 7] = [
        &["handoff", "--rc", "10", "--pr", "4", "--provider"],
        &["merged", "--rc", "0", "--pr", "5"],
        &["stopped", "--cap", "disk"],
        &["refused", "--rc", "78", "--failure-kind", "setup"],
        &["handoff", "--rc", "10", "--parked", "--cap", "deadline"],
        &["parked", "--rc", "10", "--parked", "--cap", "turns"],
        &["parked", "--rc", "10", "--parked", "--failure-kind", "cap"],
    ];
    for (issue, args) in (40..).zip(cases) {
        let mut all = vec!["--status"];
        all.extend(args);
        assert_eq!(ended_with(&home, issue, &all), (None, None), "{args:?}");
    }
    turn(&home, 60, NOW + 20);
    assert_eq!(fault_of(&home, 60), (None, None), "a planning turn");
}

/// The ends no report writes: a lost cycle failed and nobody can say why; one
/// `tehas stop` stopped and a refused start are nobody's fault.
#[test]
fn a_row_no_report_wrote_says_unknown_of_a_lost_cycle_alone() {
    let home = home("history-short-fault");
    let cases: [(&[&str], _); 3] = [
        (&["--lost"], said("unknown", false)),
        (&["--stopped"], (None, None)),
        (&["--refused", "--rc", "78"], (None, None)),
    ];
    for (issue, (how, want)) in (70..).zip(cases) {
        let (lock, attempt) = start(&home, issue);
        // Only a refusal is written by the process that holds the lock.
        let lock = (how[0] == "--refused").then_some(lock);
        let (n, attempt) = (issue.to_string(), attempt.to_string());
        let mut all = vec!["cycle-end", &n, "--attempt", &attempt];
        all.extend(how);
        ok_at(&home, NOW + 7200, &all);
        drop(lock);
        assert_eq!(fault_of(&home, issue), want, "{how:?}");
    }
}
