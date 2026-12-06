//! approval-record and approval-current.

use crate::verbs_tests::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn record(home: &Path, issue: i64, at: i64, by: &str, how: &str) -> Value {
    let refresh: &[&str] = if how == "refresh" {
        &[
            "--refresh-pr",
            "40",
            "--refresh-head",
            "0123456789abcdef0123456789abcdef01234567",
        ]
    } else {
        &[]
    };
    let mut extra: Vec<String> = refresh.iter().map(|s| s.to_string()).collect();
    with_retry_root(home, issue, by, how, at, &mut extra);
    let refs: Vec<&str> = extra.iter().map(String::as_str).collect();
    let args = record_args(issue, at, by, how, &refs);
    ok(home, &args.iter().map(String::as_str).collect::<Vec<_>>())
}

/// `record` with the caller's own extra arguments, and no refresh of its own.
fn record_extra(home: &Path, issue: i64, at: i64, by: &str, how: &str, extra: &[&str]) {
    let mut extra: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
    with_retry_root(home, issue, by, how, at, &mut extra);
    let refs: Vec<&str> = extra.iter().map(String::as_str).collect();
    let args = record_args(issue, at, by, how, &refs);
    ok(home, &args.iter().map(String::as_str).collect::<Vec<_>>());
}

/// A retry row rests on a proven root, as the claim gives it: record the
/// root the cycle's start used and name it, unless the caller named one.
fn with_retry_root(home: &Path, issue: i64, by: &str, how: &str, at: i64, extra: &mut Vec<String>) {
    if how != "outage-retry" || extra.iter().any(|a| a == "--rests-issue-at") {
        return;
    }
    // The root sits a minute before the row; a test's small times stay
    // non-negative, which a Unix time must be.
    let root = if at >= 120 { at - 60 } else { 1 };
    let root_args = record_args(issue, root, by, "approved", &[]);
    let mut root_row: Vec<&str> = root_args.iter().map(String::as_str).collect();
    root_row.extend(["--event-id", "LE_1", "--label-id", "LA_1"]);
    ok(home, &root_row);
    extra.push("--rests-issue-at".into());
    extra.push(root.to_string());
}

fn record_args(issue: i64, at: i64, by: &str, how: &str, extra: &[&str]) -> Vec<String> {
    let (n, a) = (issue.to_string(), at.to_string());
    let mut args = vec![
        "approval-record",
        &n,
        "--at",
        &a,
        "--by",
        by,
        "--how",
        how,
        "--body-sha",
        SHA,
    ];
    if how == "approved" || crate::approval::is_millwright(how) {
        args.extend(["--label", READY]);
    }
    args.extend(extra);
    strings(&args)
}

const READY: &str = "tehas:ready";
const BLOCKED: &str = "tehas:blocked";

fn current(home: &Path, issue: i64) -> Value {
    ok(home, &["approval-current", &issue.to_string()])
}

#[test]
fn a_plan_with_no_open_points_is_recorded_as_the_tehas_plan_that_approved_it() {
    let home = home("approval-planned");
    let v = ok(
        &home,
        &[
            "approval-record",
            "10",
            "--at",
            "1791000000",
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            "tehas:plan",
            "--body-sha",
            SHA,
        ],
    );
    assert_eq!(v["approval"]["label"], "tehas:plan");
    assert_eq!(v["approval"]["by"], "alice");
    assert_eq!(v["approval"]["how"], "approved");
}

#[test]
fn approval_record_stores_every_field() {
    let home = home("approval");
    let v = ok(
        &home,
        &[
            "approval-record",
            "10",
            "--at",
            "1791000000",
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            "tehas:ready",
            "--body-sha",
            SHA,
            "--title-sha",
            SHA_B,
            "--comment-id",
            "123456",
        ],
    );
    assert_eq!(
        v["approval"],
        json!({"issue":10,"at":1791000000,"by":"alice","how":"approved","label":"tehas:ready",
               "body_sha256":SHA,"title_sha256":SHA_B,"comment_id":123456,"refresh_pr":null,
               "refresh_head":null,"used_at":null,"used_by":null,"input":null,"easy":false})
    );
    let v = record(&home, 11, 5, "bob", "refresh");
    assert_eq!(v["approval"]["refresh_pr"], 40);
    assert_eq!(v["approval"]["label"], "refresh");
    assert_eq!(
        record(&home, 12, 5, "bob", "reply")["approval"]["label"],
        "reply"
    );
    assert_eq!(
        record(&home, 13, 5, "bob", "outage-retry")["approval"]["label"],
        "outage-retry"
    );
    assert_eq!(
        record(&home, 14, 5, "bob", "millwright")["approval"]["label"],
        "tehas:ready"
    );
    assert_eq!(count(&home, "issues"), 5);
}

#[test]
fn a_millwright_start_is_written_under_its_word_and_the_old_one_is_refused() {
    let home = home("approval-millwright");
    let v = record(&home, 41, 5, "tehas-millwright", "millwright");
    assert_eq!(v["approval"]["how"], "millwright");
    assert_eq!(v["approval"]["label"], "tehas:ready");
    let (rc, line) = call(
        &home,
        &[
            "approval-record",
            "42",
            "--at",
            "5",
            "--by",
            "tehas-millwright",
            "--how",
            "fixer",
            "--body-sha",
            SHA,
        ],
    )
    .unwrap_err();
    assert_eq!(rc, 64);
    assert!(line.contains("--how is not one of millwright,"), "{line}");
}

#[test]
fn a_millwright_start_rests_on_the_person_and_is_a_base_of_its_own() {
    // The row's own word is the new one, so rests_on still steps over it.
    let home = home("approval-millwright-base");
    let (l, a) = start_by(&home, 44, "alice", "approved", NOW);
    end(&home, 44, a, "failed");
    drop(l);
    let (l, b) = start_by(&home, 44, "tehas-millwright", "millwright", NOW);
    end(&home, 44, b, "failed");
    drop(l);
    let (_l, _) = start_by(&home, 44, "alice", "refresh", NOW);
    let v = current(&home, 44);
    assert_eq!(v["current"]["how"], "refresh");
    assert_eq!(v["rests_on"]["by"], "alice");
    assert_eq!(v["rests_on"]["used_by"], a);
    assert_eq!(b, a + 1);
}

#[test]
fn approval_record_refuses_bad_arguments() {
    let base = [
        "approval-record",
        "1",
        "--at",
        "5",
        "--by",
        "a",
        "--body-sha",
        SHA,
    ];
    let with = |extra: &[&str]| {
        let mut v = base.to_vec();
        v.extend(extra);
        usage(&v)
    };
    assert!(with(&["--how", "approved"]).contains("--label is required with --how approved"));
    assert!(with(&["--how", "reply", "--label", "tehas:ready"]).contains("--label is not taken"));
    assert!(
        with(&["--how", "approved", "--label", "ready"]).contains("--label is not a tehas:* label")
    );
    assert!(with(&["--how", "refresh"]).contains("--refresh-pr and --refresh-head"));
    assert!(with(&["--how", "refresh", "--refresh-pr", "4"]).contains("--refresh-head is required"));
    assert!(with(&[
        "--how",
        "approved",
        "--label",
        "tehas:ready",
        "--refresh-pr",
        "4",
        "--refresh-head",
        &"a".repeat(40)
    ])
    .contains("exactly with --how refresh"));
    assert!(with(&[
        "--how",
        "millwright",
        "--label",
        "tehas:ready",
        "--comment-id",
        "0"
    ])
    .contains("--comment-id"));
    assert!(with(&[
        "--how",
        "millwright",
        "--label",
        "tehas:ready",
        "--title-sha",
        "x"
    ])
    .contains("--title-sha"));
    for args in [
        &[
            "approval-record",
            "1",
            "--by",
            "a",
            "--how",
            "approved",
            "--label",
            "tehas:ready",
            "--body-sha",
            SHA,
        ][..],
        &[
            "approval-record",
            "1",
            "--at",
            "5",
            "--how",
            "approved",
            "--label",
            "tehas:ready",
            "--body-sha",
            SHA,
        ][..],
        &[
            "approval-record",
            "1",
            "--at",
            "5",
            "--by",
            "a",
            "--how",
            "approved",
            "--label",
            "tehas:ready",
        ][..],
        &[
            "approval-record",
            "1",
            "--at",
            "5",
            "--by",
            "a",
            "--label",
            "tehas:ready",
            "--body-sha",
            SHA,
        ][..],
        &["approval-record", "1", "--undo"][..],
        &["approval-record", "1", "--undo", "--at", "5", "--by", "a"][..],
        &["approval-current"][..],
        &["approval-current", "1", "--at", "5"][..],
    ] {
        assert!(usage(args).starts_with("usage approval-"), "{args:?}");
    }
}

#[test]
fn approval_record_keeps_one_unused_row() {
    let home = home("approval-one");
    record(&home, 20, 5, "alice", "approved");
    record(&home, 20, 9, "bob", "approved");
    assert_eq!(count(&home, "approvals WHERE issue = 20"), 1);
    assert_eq!(
        one::<String>(&home, "SELECT by_account FROM approvals"),
        "bob"
    );
    // The same at again replaces its fields.
    record(&home, 20, 9, "carol", "approved");
    assert_eq!(
        one::<String>(&home, "SELECT by_account FROM approvals"),
        "carol"
    );
}

#[test]
fn approval_record_over_a_used_approval_is_refused() {
    let home = home("approval-used");
    let (_l, _) = start(&home, 21);
    let at = one::<i64>(&home, "SELECT at FROM approvals WHERE issue = 21").to_string();
    assert_eq!(
        refused(
            &home,
            &[
                "approval-record",
                "21",
                "--at",
                &at,
                "--by",
                "bob",
                "--how",
                "approved",
                "--label",
                "tehas:ready",
                "--body-sha",
                SHA
            ]
        ),
        (1, "used".into())
    );
    assert_eq!(
        one::<String>(&home, "SELECT by_account FROM approvals WHERE issue = 21"),
        "alice"
    );
}

#[test]
fn approval_undo_removes_only_the_unused_row() {
    let home = home("approval-undo");
    let (_l, _) = start(&home, 22);
    let used_at = one::<i64>(&home, "SELECT at FROM approvals WHERE issue = 22");
    record(&home, 22, 5, "bob", "approved");
    assert_eq!(
        ok(
            &home,
            &[
                "approval-record",
                "22",
                "--undo",
                "--at",
                &used_at.to_string()
            ]
        )["undone"],
        false
    );
    assert_eq!(
        ok(&home, &["approval-record", "22", "--undo", "--at", "5"])["undone"],
        true
    );
    assert_eq!(
        ok(&home, &["approval-record", "22", "--undo", "--at", "5"])["undone"],
        false
    );
    assert_eq!(count(&home, "approvals WHERE issue = 22"), 1);
    assert_eq!(current(&home, 22)["current"]["at"], used_at);
}

#[test]
fn approval_current_approval_is_null_once_used() {
    let home = home("approval-current");
    assert_eq!(
        current(&home, 23),
        json!({"api":1,"verb":"approval-current","ok":true,"approval":null,"current":null,
               "rests_on":null,"refreshes":0,"easy":false})
    );
    approve(&home, 23, "alice", "approved");
    let v = current(&home, 23);
    assert_eq!(v["approval"]["by"], "alice");
    assert_eq!(v["current"], Value::Null);
    let _lock = hold(&home, 23);
    ok(&home, &["cycle-start", "23"]);
    let v = current(&home, 23);
    assert_eq!(v["approval"], Value::Null);
    assert_eq!(v["current"]["used_by"], 1);
    assert_eq!(v["rests_on"]["by"], "alice");
    assert_eq!(v["rests_on"]["used_by"], 1);
}

#[test]
fn approval_current_rests_only_on_used_rows() {
    let home = home("approval-rests");
    let (l, a) = start_by(&home, 24, "alice", "approved", NOW);
    end(&home, 24, a, "failed");
    drop(l);
    let (l, b) = start_by(&home, 24, "millbot", "millwright", NOW);
    end(&home, 24, b, "failed");
    drop(l);
    let (_l, c) = start_by(&home, 24, "alice", "refresh", NOW);
    let v = current(&home, 24);
    assert_eq!(v["current"]["how"], "refresh");
    assert_eq!(v["current"]["used_by"], c);
    assert_eq!(v["rests_on"]["how"], "approved");
    assert_eq!(v["rests_on"]["used_by"], a);
    assert_eq!(v["refreshes"], 1);
}

#[test]
fn an_unused_label_approval_is_never_a_base() {
    let home = home("approval-unused-base");
    let (l, a) = start_by(&home, 25, "millbot", "millwright", NOW);
    end(&home, 25, a, "failed");
    drop(l);
    approve(&home, 25, "mallory", "approved");
    let v = current(&home, 25);
    assert_eq!(v["rests_on"], Value::Null);
    assert_eq!(v["approval"]["by"], "mallory");
}

#[test]
fn a_start_taken_by_the_unit_but_not_yet_ended_still_names_its_base() {
    // The dispatcher records the approval of a start before the unit writes the start
    // itself, and `cycle-end` writes the row of the history that names it. A record
    // whose newest used row has no row of the history is such a record: the row of a
    // start taken and not yet ended. `approval-current` answers its base off the row and
    // the history together; read off the history alone it would name no start at all,
    // and the dispatcher drops a refresh whose record names no base -- the request goes
    // and nothing starts it again (#1751).
    let home = home("approval-start-not-yet-ended");
    let (l, a) = start(&home, 34);
    end(&home, 34, a, "handoff");
    drop(l);
    let (l, tick) = {
        let lock = hold(&home, 34);
        approve(&home, 34, "alice", "reply");
        let v = ok(&home, &["cycle-start", "34"]);
        assert_eq!(v["how"], "reply", "the start ran on the tick: {v}");
        (lock, v["attempt"].as_i64().unwrap())
    };
    // The row of the tick's cycle is the one the record does not hold: the row of the
    // start, taken and not yet ended. This is the state a poll reads
    // `approval-current` in while the cycle of a start runs.
    let c = conn(&home);
    c.execute(
        "DELETE FROM cycle_history WHERE issue = 34 AND attempt = 2",
        [],
    )
    .unwrap();
    drop(c);
    let v = current(&home, 34);
    assert_eq!(
        v["current"]["used_by"], tick,
        "the tick is the current approval, its cycle not on the history: {v}"
    );
    assert_eq!(
        v["rests_on"]["how"], "approved",
        "and the start the tick made rests on the person's approval, read before the row          of its own cycle exists: {v}"
    );
    assert_eq!(
        v["rests_on"]["used_by"], 1,
        "the base is the labelled start: {v}"
    );
    end(&home, 34, tick, "handoff");
    drop(l);
    // The same question once the end has written the row of the tick's cycle. A retry
    // tick is a base of its own, so the base the record names from here is the tick; the
    // point this case pins is that the read of the window names the base the record held
    // before it, and not no base at all (#1751).
    let v = current(&home, 34);
    assert_eq!(
        v["rests_on"]["how"], "reply",
        "with the row of the tick on record the tick is itself the base: {v}"
    );
}

#[test]
fn a_refresh_after_a_tick_that_is_not_yet_taken_rests_on_that_tick() {
    // The same record one step on: the tick's cycle has ended, and the dispatcher has
    // recorded the approval of a refresh on that tick which no start has taken. The
    // poll asks before the cycle of the refresh is on record, so the record holds no
    // history row of the refresh itself: a read that named no base would make the poll
    // drop the refresh request for good (#1751).
    let home = home("approval-refresh-on-untaken-tick");
    let (l, a) = start(&home, 35);
    end(&home, 35, a, "handoff");
    drop(l);
    // The tick of the merge, and the cycle of the merge that ran on it.
    approve(&home, 35, "alice", "reply");
    let (l, a) = {
        let lock = hold(&home, 35);
        let v = ok(&home, &["cycle-start", "35"]);
        (lock, v["attempt"].as_i64().unwrap())
    };
    end(&home, 35, a, "merged");
    drop(l);
    let refresh_at = approve(&home, 35, "alice", "refresh");
    let v = current(&home, 35);
    // The approval of the refresh the poll is about to start is not the current row:
    // `current` is the last start the record holds. It is the row the poll reads as the
    // approval of its refresh, unused and newer than the merge's start.
    assert_eq!(
        v["approval"]["at"], refresh_at,
        "the record holds the refresh the poll is owed, unused: {v}"
    );
    assert_eq!(
        v["approval"]["used_by"],
        serde_json::json!(null),
        "no start has taken it: {v}"
    );
    assert_eq!(
        v["rests_on"]["how"], "reply",
        "and the refresh rests on the tick of the merge, not on the label before it: {v}"
    );
}

#[test]
fn approvals_keep_only_the_base_and_its_starts() {
    let home = home("approval-retain");
    for (by, how) in [
        ("alice", "approved"),
        ("millbot", "millwright"),
        ("bob", "approved"),
        ("millbot", "millwright"),
        ("alice", "refresh"),
    ] {
        let (l, a) = start_by(&home, 26, by, how, NOW);
        end(&home, 26, a, "failed");
        drop(l);
    }
    // What stays: bob's label (used_by 3) and the millwright's and refresh on it.
    let rows: Vec<(i64, String)> = {
        let c = conn(&home);
        let mut q = c
            .prepare("SELECT used_by, how FROM approvals WHERE issue = 26 ORDER BY used_by")
            .unwrap();
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(
        rows,
        vec![
            (3, "approved".into()),
            (4, "millwright".into()),
            (5, "refresh".into())
        ]
    );
    let v = current(&home, 26);
    assert_eq!(v["rests_on"]["by"], "bob");
    assert_eq!(v["refreshes"], 1);
    // A start with no base keeps only itself.
    let (l, a) = start_by(&home, 27, "millbot", "millwright", NOW);
    end(&home, 27, a, "failed");
    drop(l);
    let (_l, _) = start_by(&home, 27, "millbot", "millwright", NOW);
    assert_eq!(count(&home, "approvals WHERE issue = 27"), 1);
}

// --- inputs ----------------------------------------------------------------------

const INPUT: &str = r#"{"links":["https://github.com/user-attachments/assets/1"],"retry_context":[{"source":"pr-comment:9","text":"fix the test"}],"refresh_of":{"pr":40,"head_sha":"0123456789abcdef0123456789abcdef01234567","base_sha":"89abcdef0123456789abcdef0123456789abcdef","branch":"feature/issue-30"}}"#;

fn record_with(home: &Path, issue: i64, at: i64, input: &Path) -> Result<Value, (u8, String)> {
    call(
        home,
        &[
            "approval-record",
            &issue.to_string(),
            "--at",
            &at.to_string(),
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            "tehas:ready",
            "--body-sha",
            SHA,
            "--input-file",
            input.to_str().unwrap(),
        ],
    )
}

#[test]
fn approval_record_keeps_its_inputs_and_current_returns_them() {
    let home = home("approval-input");
    let file = write_file(&home, "input.json", INPUT.as_bytes());
    let want: Value = serde_json::from_str(INPUT).unwrap();
    // The row the start runs on is the claim's credited approval: it carries
    // the event pair, as the claim gives one.
    let v = call(
        &home,
        &[
            "approval-record",
            "30",
            "--at",
            "5",
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            READY,
            "--body-sha",
            SHA,
            "--event-id",
            "LE_1",
            "--label-id",
            "LA_1",
            "--input-file",
            file.to_str().unwrap(),
        ],
    )
    .unwrap();
    assert_eq!(v["approval"]["input"], want);
    let v = current(&home, 30);
    assert_eq!(v["approval"]["input"], want);
    let _lock = hold(&home, 30);
    ok(&home, &["cycle-start", "30"]);
    let v = current(&home, 30);
    assert_eq!(v["approval"], Value::Null);
    assert_eq!(v["current"]["input"], want);
    // An approval given without inputs has none, and the next one replaces
    // the unused row with its own.
    let v = record(&home, 30, 6, "bob", "approved");
    assert_eq!(v["approval"]["input"], Value::Null);
    assert_eq!(current(&home, 30)["current"]["input"], want);
    // A record made again at the same time takes the inputs it is given now.
    record_with(&home, 31, 7, &file).unwrap();
    assert_eq!(
        record(&home, 31, 7, "alice", "approved")["approval"]["input"],
        Value::Null
    );
    let empty = write_file(&home, "empty.json", b"{}");
    assert_eq!(
        record_with(&home, 32, 7, &empty).unwrap()["approval"]["input"],
        json!({})
    );
}

#[test]
fn approval_record_refuses_an_input_file_it_cannot_take() {
    let home = home("approval-input-refused");
    let good = write_file(&home, "good.json", INPUT.as_bytes());
    let link = home.join("link.json");
    std::os::unix::fs::symlink(&good, &link).unwrap();
    let big = home.join("big.json");
    // Within the bound by whitespace alone, then one byte over it.
    let mut text = br#"{"links":[]}"#.to_vec();
    text.resize(tehas_core::file::READ_BOUND_LEN, b' ');
    std::fs::write(&big, &text).unwrap();
    assert!(record_with(&home, 40, 5, &big).is_ok());
    text.push(b' ');
    std::fs::write(&big, &text).unwrap();
    let cases: Vec<(PathBuf, &str)> = vec![
        (link, "not a regular file"),
        (home.join("none.json"), "not a regular file"),
        (home.to_path_buf(), "not a regular file"),
        (big, "over 1 MiB"),
        (write_file(&home, "bytes.json", &[0xff, 0xfe]), "not UTF-8"),
        (write_file(&home, "text.json", b"links"), "not JSON"),
        (write_file(&home, "list.json", b"[]"), "not a JSON object"),
        (
            write_file(&home, "key.json", br#"{"links":[],"branch":"main"}"#),
            "holds a key it may not: \"branch\"",
        ),
        (
            write_file(
                &home,
                "comments.json",
                br#"{"links":[],"comment_links":[]}"#,
            ),
            "holds a key it may not: \"comment_links\"",
        ),
        (
            write_file(&home, "type.json", br#"{"links":"a"}"#),
            "holds links of another type",
        ),
        (
            write_file(&home, "of.json", br#"{"refresh_of":[]}"#),
            "holds refresh_of of another type",
        ),
        (
            write_file(&home, "driver.json", br#"{"driver":"classic"}"#),
            "holds driver of another type",
        ),
        (
            write_file(&home, "number.json", br#"{"driver":1}"#),
            "holds driver of another type",
        ),
    ];
    for (file, says) in cases {
        let (code, line) = record_with(&home, 41, 5, &file).unwrap_err();
        assert_eq!(code, 1, "{}: {line}", file.display());
        assert!(line.starts_with("input #41: "), "{line}");
        assert!(line.contains(says), "{}: {line}", file.display());
    }
    assert_eq!(count(&home, "approvals WHERE issue = 41"), 0);
    assert_eq!(count(&home, "issues WHERE issue = 41"), 0);
    let null_of = write_file(&home, "null.json", br#"{"refresh_of":null}"#);
    assert!(record_with(&home, 41, 5, &null_of).is_ok());
    let note =
        json!({"park_lifted": {"source": "millwright:9", "by": "a", "at": "b", "text": "c"}});
    let lifted = write_file(&home, "lifted.json", note.to_string().as_bytes());
    let (code, line) = record_with(&home, 42, 5, &lifted).unwrap_err();
    assert_eq!(code, 1);
    assert!(
        line.contains(r#"holds a key it may not: "park_lifted""#),
        "{line}"
    );
}

#[test]
fn approval_record_input_file_usage() {
    let base = [
        "approval-record",
        "1",
        "--at",
        "5",
        "--by",
        "a",
        "--how",
        "approved",
        "--label",
        "tehas:ready",
        "--body-sha",
        SHA,
    ];
    let with = |extra: &[&str]| {
        let mut v = base.to_vec();
        v.extend(extra);
        usage(&v)
    };
    assert!(with(&["--input-file", "input.json"]).contains("--input-file is not an absolute path"));
    assert!(
        with(&["--input-file", "/a", "--input-file", "/b"]).contains("--input-file given twice")
    );
    assert!(with(&["--input-file"]).contains("--input-file needs a value"));
    assert!(usage(&[
        "approval-record",
        "1",
        "--undo",
        "--at",
        "5",
        "--input-file",
        "/a"
    ])
    .contains("--input-file is not taken with --undo"));
}

/// The driver lives in the inputs, so no schema changes: a record with none is
/// classic and the store answers it as it always has.
#[test]
fn the_driver_is_kept_with_the_inputs_and_a_record_without_one_names_none() {
    let home = home("approval-driver");
    let lean = write_file(&home, "lean.json", br#"{"links":[],"driver":"lean"}"#);
    record_with(&home, 43, 5, &lean).unwrap();
    assert_eq!(current(&home, 43)["approval"]["input"]["driver"], "lean");
    let classic = write_file(&home, "classic.json", br#"{"links":[]}"#);
    record_with(&home, 44, 5, &classic).unwrap();
    assert_eq!(current(&home, 44)["approval"]["input"].get("driver"), None);
    record(&home, 45, 5, "alice", "approved");
    assert_eq!(current(&home, 45)["approval"]["input"], Value::Null);
}

#[test]
fn approval_undo_removes_the_inputs_with_the_row() {
    let home = home("approval-input-undo");
    let file = write_file(&home, "input.json", INPUT.as_bytes());
    record_with(&home, 42, 5, &file).unwrap();
    assert_eq!(count(&home, "approvals WHERE input_json IS NOT NULL"), 1);
    let v = ok(&home, &["approval-record", "42", "--undo", "--at", "5"]);
    assert_eq!(v["undone"], true);
    assert_eq!(count(&home, "approvals"), 0);
    assert_eq!(current(&home, 42)["approval"], Value::Null);
}

/// A refresh start recorded as an easy merge: the row keeps the mark, and
/// approval-current answers the dispatcher's question, "has this approval had
/// its one easy merge".
#[test]
fn an_easy_refresh_start_is_marked_and_counted() {
    let home = home("approval-easy");
    let n = "51";
    ok(
        &home,
        &[
            "approval-record",
            n,
            "--at",
            "1791000000",
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            "tehas:ready",
            "--body-sha",
            SHA,
            "--event-id",
            "LE_1",
            "--label-id",
            "LA_1",
        ],
    );
    let lock = hold(&home, 51);
    ok(&home, &["cycle-start", n]);
    end(&home, 51, 1, "failed");
    drop(lock);

    ok(
        &home,
        &[
            "approval-record",
            n,
            "--at",
            "1791000001",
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
    let lock = hold(&home, 51);
    ok_at(&home, NOW + 1, &["cycle-start", n]);
    let v = current(&home, 51);
    assert_eq!(v["current"]["how"], "refresh", "{v}");
    assert_eq!(v["easy"], true, "{v}");
    assert_eq!(v["refreshes"], 1, "{v}");
    end(&home, 51, 2, "failed");
    drop(lock);

    // A start on the same base that is not a refresh does not spend it again,
    // and a refresh of a later base answers for its own base.
    let v = current(&home, 51);
    assert_eq!(v["easy"], true, "{v}");
}

/// The mark belongs to a refresh alone, and a row without it answers `easy`
/// false: what a refresh of an older store ran was a full cycle.
#[test]
fn the_easy_mark_is_a_refresh_switch_and_defaults_to_no() {
    let home = home("approval-easy-usage");
    approve(&home, 52, "alice", "approved");
    let v = current(&home, 52);
    assert_eq!(v["approval"]["easy"], false);

    let (n, a) = ("53".to_string(), "1791000002".to_string());
    assert!(usage(&[
        "approval-record",
        &n,
        "--at",
        &a,
        "--by",
        "alice",
        "--how",
        "approved",
        "--label",
        "tehas:ready",
        "--body-sha",
        SHA,
        "--easy",
    ])
    .contains("--easy is given only with --how refresh"));
    assert_eq!(
        count(&home, "approvals WHERE issue = 53"),
        0,
        "a refused row was written"
    );

    // A refresh row recorded without the switch keeps 0, which reads as "no
    // easy merge spent".
    record(&home, 54, 5, "alice", "refresh");
    let _lock = hold(&home, 54);
    ok(&home, &["cycle-start", "54"]);
    let v = current(&home, 54);
    assert_eq!(v["current"]["how"], "refresh");
    assert_eq!(v["easy"], false, "{v}");
}

/// The view of the start `attempt`, or of the newest when none is given.
fn view(home: &Path, issue: i64, attempt: Option<i64>) -> Value {
    let (n, a) = (issue.to_string(), attempt.map(|a| a.to_string()));
    let mut args = vec!["approval-view", &n];
    if let Some(a) = &a {
        args.extend(["--attempt", a]);
    }
    ok(home, &args)["view"].clone()
}

/// The approval on record used by a start, and that start's attempt.
fn used(home: &Path, issue: i64) -> i64 {
    let _lock = hold(home, issue);
    ok(home, &["cycle-start", &issue.to_string()])["attempt"]
        .as_i64()
        .unwrap()
}

fn input(home: &Path, text: &str) -> String {
    write_file(home, "input.json", text.as_bytes())
        .to_str()
        .unwrap()
        .to_string()
}

#[test]
fn a_view_is_the_record_file_key_for_key_and_in_its_order() {
    let answer = json!({
        "current": {"at": 1792497600, "by": "alice", "how": "approved", "body_sha256": "s",
            "title_sha256": "t", "used_by": 1,
            "input": {"links": ["l"], "comment_links": null, "driver": "lean",
                "retry_context": ["r"]}},
        "rests_on": null, "refreshes": 0
    });
    assert_eq!(
        crate::approval::view_of(&answer, None).unwrap(),
        concat!(
            r#"{"at":"2026-10-20T12:00:00Z","by":"alice","how":"approved","body_sha256":"s","#,
            r#""links":["l"],"title_sha256":"t","driver":"lean","#,
            r#""retry_context":["r"]}"#
        )
    );
}

#[test]
fn a_view_leaves_out_what_is_not_on_record() {
    let home = home("approval-view-empty");
    assert_eq!(view(&home, 7, None), Value::Null);
    record_extra(
        &home,
        7,
        1792497600,
        "alice",
        "approved",
        &["--event-id", "LE_1", "--label-id", "LA_1"],
    );
    // Recorded, and started nothing yet.
    assert_eq!(view(&home, 7, None), Value::Null);
    used(&home, 7);
    // A forced assertion change (STOP, for the PM): the row is the claim's
    // credited approval now, so its proof reads with it.
    assert_eq!(
        view(&home, 7, None),
        json!({"at": "2026-10-20T12:00:00Z", "by": "alice", "how": "approved",
            "body_sha256": SHA, "links": [], "proof": "event"})
    );
}

#[test]
fn a_view_with_an_attempt_is_the_approval_of_that_start_only() {
    let home = home("approval-view-attempt");
    record_extra(
        &home,
        7,
        1792497600,
        "alice",
        "approved",
        &["--event-id", "LE_1", "--label-id", "LA_1"],
    );
    used(&home, 7);
    let asked =
        |attempt: &str| ok(&home, &["approval-view", "7", "--attempt", attempt])["view"].clone();
    assert_eq!(asked("1")["by"], "alice");
    assert_eq!(asked("2"), Value::Null);
}

#[test]
fn a_view_takes_only_the_number_of_a_start() {
    let home = home("approval-view-args");
    for bad in ["", "0", "x", "null", "01", "1234567890"] {
        let (rc, line) = call(&home, &["approval-view", "7", "--attempt", bad]).unwrap_err();
        assert_eq!(rc, 64, "{bad}");
        assert!(line.contains("is not the number of a start"), "{line}");
    }
}

#[test]
fn a_millwright_start_in_a_view_says_millwright_and_rests_on_the_person() {
    let home = home("approval-view-millwright");
    record_extra(
        &home,
        7,
        1792497600,
        "alice",
        "approved",
        &["--event-id", "LE_1", "--label-id", "LA_1"],
    );
    let first = used(&home, 7);
    end(&home, 7, first, "merged");
    record(&home, 7, 1792584000, "tehas-millwright", "millwright");
    used(&home, 7);
    let v = view(&home, 7, None);
    assert_eq!(v["how"], "millwright");
    assert_eq!(v["by"], "tehas-millwright");
    assert_eq!(v["at"], "2026-10-21T12:00:00Z");
    assert_eq!(
        v["rests_on"],
        json!({"at": "2026-10-20T12:00:00Z", "by": "alice", "how": "approved",
            "body_sha256": SHA, "proof": "event"})
    );
}

#[test]
fn a_refresh_in_a_view_names_the_person_s_approval() {
    let answer = json!({
        "current": {"at": 1792584000, "by": "tehas-bot", "how": "refresh", "body_sha256": "s",
            "used_by": 2, "input": {"links": []}},
        "rests_on": {"at": 1792497600, "by": "alice", "how": "approved", "body_sha256": "p",
            "used_by": 1},
        "refreshes": 1
    });
    assert_eq!(
        crate::approval::view_of(&answer, None).unwrap(),
        concat!(
            r#"{"at":"2026-10-20T12:00:00Z","by":"alice","how":"refresh","body_sha256":"s","#,
            r#""links":[],"rests_on":{"at":"2026-10-20T12:00:00Z","by":"alice","how":"approved","#,
            r#""body_sha256":"p"},"refreshes":1,"refresh_of":null}"#
        )
    );
}

// Moved from test/store_lib_test.sh: a time that is no time was the shape's
// refusal there, 2 from a reader of approval-view.
#[test]
fn a_view_refuses_what_is_no_approval() {
    for current in [
        json!({"at": "soon", "how": "approved"}),
        json!({"at": 1792497600, "how": "approved", "input": ["a"]}),
        json!({"at": 1792497600, "how": "approved", "input": {"retry_context": true}}),
        json!({"at": 1792497600}),
        json!("an approval"),
    ] {
        let answer = json!({"current": current, "rests_on": null});
        let (rc, line) = crate::approval::view_of(&answer, None).unwrap_err();
        assert_eq!(rc, 78, "{line}");
        assert!(line.starts_with("corrupt"), "{line}");
    }
}

#[test]
fn a_retry_context_with_nothing_in_it_is_no_key_of_a_view() {
    let home = home("approval-view-retry");
    let file = input(&home, r#"{"links":[],"retry_context":[]}"#);
    ok(
        &home,
        &[
            "approval-record",
            "7",
            "--at",
            "1792497600",
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            "tehas:ready",
            "--body-sha",
            SHA,
            "--event-id",
            "LE_1",
            "--label-id",
            "LA_1",
            "--input-file",
            &file,
        ],
    );
    used(&home, 7);
    assert_eq!(view(&home, 7, None).get("retry_context"), None);
}

/// #1967: the host's approval is a kind of its own. It takes no label, the
/// list names it while it waits and the cycle it starts while that runs, and a
/// millwright's start rests on it as on a person's label.
#[test]
fn the_hosts_approval_waits_starts_a_cycle_and_is_a_base() {
    let home = home("approval-host");
    let v = record(&home, 31, 1_791_000_000, "host", "host");
    assert_eq!(v["approval"]["how"], "host");
    assert_eq!(v["approval"]["label"], "host");
    let v = ok(&home, &["approval-hosts"]);
    assert_eq!(
        v["waiting"],
        json!([{"issue": 31, "at": 1_791_000_000, "body_sha256": SHA, "title_sha256": null}])
    );
    assert_eq!(v["running"], json!([]));
    let (rc, line) = call(
        &home,
        &[
            "approval-record",
            "31",
            "--at",
            "1791000001",
            "--by",
            "host",
            "--how",
            "host",
            "--label",
            "tehas:ready",
            "--body-sha",
            SHA,
        ],
    )
    .unwrap_err();
    assert_eq!(rc, 64, "{line}");
    let _lock = hold(&home, 31);
    let s = ok(&home, &["cycle-start", "31"]);
    assert_eq!(s["how"], "host");
    let v = ok(&home, &["approval-hosts"]);
    assert_eq!(v["waiting"], json!([]));
    assert_eq!(v["running"][0]["issue"], 31);
    assert_eq!(v["running"][0]["lock"], "held");
    record(&home, 31, 1_791_000_100, "tehas-millwright", "millwright");
    let v = current(&home, 31);
    assert_eq!(v["rests_on"]["how"], "host");
    assert_eq!(v["rests_on"]["by"], "host");
}

/// `--undo` takes back a host approval that has not started a cycle.
#[test]
fn a_waiting_host_approval_is_undone() {
    let home = home("approval-host-undo");
    record(&home, 32, 1_791_000_000, "host", "host");
    let v = ok(
        &home,
        &["approval-record", "32", "--undo", "--at", "1791000000"],
    );
    assert_eq!(v["undone"], true);
    assert_eq!(ok(&home, &["approval-hosts"])["waiting"], json!([]));
}

/// A cycle killed outright leaves its record open with its lock free: the
/// list says so, for `tehas status` to say it is not running.
#[test]
fn a_host_start_whose_cycle_was_killed_is_listed_with_its_lock_free() {
    let home = home("approval-host-killed");
    record(&home, 33, 1_791_000_000, "host", "host");
    let lock = hold(&home, 33);
    ok(&home, &["cycle-start", "33"]);
    drop(lock);
    let v = ok(&home, &["approval-hosts"]);
    assert_eq!(v["running"][0]["issue"], 33);
    assert_eq!(v["running"][0]["lock"], "free");
}

// --- moved from test/store_approval_test.sh ------------------------------------

#[test]
fn a_view_names_the_driver_on_record_and_no_driver_when_none() {
    let home = home("approval-view-driver");
    let lean = input(&home, r#"{"links":[],"driver":"lean"}"#);
    record_extra(
        &home,
        7,
        1760000000,
        "alice",
        "approved",
        &[
            "--input-file",
            &lean,
            "--event-id",
            "LE_1",
            "--label-id",
            "LA_1",
        ],
    );
    record_extra(
        &home,
        8,
        1760000000,
        "alice",
        "approved",
        &["--event-id", "LE_1", "--label-id", "LA_1"],
    );
    used(&home, 7);
    used(&home, 8);
    let v = view(&home, 7, None);
    assert_eq!(
        (v["how"].clone(), v["driver"].clone()),
        (json!("approved"), json!("lean"))
    );
    let v8 = view(&home, 8, None);
    assert!(v8.is_object(), "no view of issue 8: {v8}");
    assert_eq!(v8.get("driver"), None);
}

/// Who chose lean is kept beside the driver (#3551): `driver_by` says
/// `default` when the host's default chose it, the one word it takes, and the
/// view gives it back. A label's choice writes no key.
#[test]
fn the_default_s_choice_of_lean_is_kept_and_no_other_word_is() {
    let home = home("approval-driver-by");
    for (name, body) in [
        (
            "label.json",
            r#"{"links":[],"driver":"lean","driver_by":"label"}"#,
        ),
        (
            "number.json",
            r#"{"links":[],"driver":"lean","driver_by":1}"#,
        ),
    ] {
        let file = write_file(&home, name, body.as_bytes());
        let (code, line) = record_with(&home, 9, 5, &file).unwrap_err();
        assert_eq!(code, 1, "{line}");
        assert!(line.contains("holds driver_by of another type"), "{line}");
    }
    let by_default = input(
        &home,
        r#"{"links":[],"driver":"lean","driver_by":"default"}"#,
    );
    record_extra(
        &home,
        9,
        1760000000,
        "alice",
        "approved",
        &[
            "--input-file",
            &by_default,
            "--event-id",
            "LE_1",
            "--label-id",
            "LA_1",
        ],
    );
    assert_eq!(
        current(&home, 9)["approval"]["input"]["driver_by"],
        "default"
    );
    used(&home, 9);
    let v = view(&home, 9, None);
    assert_eq!(
        (v["driver"].clone(), v["driver_by"].clone()),
        (json!("lean"), json!("default"))
    );
}

#[test]
fn a_view_of_a_person_s_label_is_field_for_field_what_the_dispatcher_wrote() {
    let home = home("approval-view-label");
    let file = input(
        &home,
        r#"{"links":["https://github.com/user-attachments/assets/1"]}"#,
    );
    record_extra(
        &home,
        7,
        1792497600,
        "alice",
        "approved",
        &[
            "--title-sha",
            SHA_B,
            "--input-file",
            &file,
            "--event-id",
            "LE_1",
            "--label-id",
            "LA_1",
        ],
    );
    used(&home, 7);
    let v = view(&home, 7, None);
    assert_eq!(
        v,
        json!({"at":"2026-10-20T12:00:00Z","by":"alice","how":"approved","body_sha256":SHA,
            "links":["https://github.com/user-attachments/assets/1"],"title_sha256":SHA_B,
            "proof":"event"})
    );
    assert_eq!(v.get("driver"), None);

    // The millwright's start rests on the person's approval.
    let file = input(
        &home,
        r#"{"links":[],"retry_context":[{"source":"comment:9","by":"tehas-millwright","at":"2026-10-21T11:59:00Z","text":"Try the other way."}]}"#,
    );
    record_extra(
        &home,
        7,
        1792584000,
        "tehas-millwright",
        "millwright",
        &["--input-file", &file],
    );
    assert_eq!(used(&home, 7), 2);
    assert_eq!(
        view(&home, 7, Some(2)),
        json!({"at":"2026-10-21T12:00:00Z","by":"tehas-millwright","how":"millwright","body_sha256":SHA,
            "links":[],"retry_context":[{"source":"comment:9","by":"tehas-millwright","at":"2026-10-21T11:59:00Z","text":"Try the other way."}],
            "rests_on":{"at":"2026-10-20T12:00:00Z","by":"alice","how":"approved","body_sha256":SHA,"proof":"event"}})
    );
}

/// A start the store ended with no report (a refused start, `tehas stop`, a
/// lost cycle) writes a line of history since T11.3, and that line is no start
/// to the record: `approval-current` and the keeping of the next start read
/// the last line a report wrote, as they did before 2.0. The base stays the
/// earlier real start's, a refresh on it still counts, and the keeping leaves
/// the base's row. That start's report ended `stopped` with a signal, a word a
/// short end also writes, so the line is told by who wrote it, not by its
/// word: read by its word, the base would fall back to the start before it.
#[test]
fn a_start_with_no_report_is_no_start_to_the_record() {
    for (i, short) in ["--refused", "--stopped", "--lost"].into_iter().enumerate() {
        let issue = 81 + i as i64;
        let n = issue.to_string();
        let home = home(&format!("approval-short{i}"));
        let (l, a) = start_by(&home, issue, "alice", "approved", NOW);
        end(&home, issue, a, "handoff");
        drop(l);
        // Bob's start, the base, ended by its report: stopped by a signal.
        let (l, a) = start_by(&home, issue, "bob", "approved", NOW);
        drop(l);
        let at = a.to_string();
        let args = [
            "cycle-end",
            &n,
            "--attempt",
            &at,
            "--status",
            "stopped",
            "--signalled",
        ];
        ok(&home, &args);
        let want = current(&home, issue);
        assert_eq!(
            (&want["rests_on"]["by"], &want["rests_on"]["used_by"]),
            (&json!("bob"), &json!(2)),
            "{short}: {want}"
        );
        // Carol's approval starts a cycle the store ends with no report.
        let (l, b) = start_by(&home, issue, "carol", "approved", NOW);
        let at = b.to_string();
        let args = ["cycle-end", &n, "--attempt", &at, short];
        if short == "--refused" {
            ok(&home, &args);
            drop(l);
        } else {
            drop(l);
            ok_at(&home, NOW + 1000, &args);
        }
        assert_eq!(
            count(
                &home,
                &format!("cycle_history WHERE issue = {issue} AND reported = 0")
            ),
            1,
            "{short}"
        );
        let v = current(&home, issue);
        for k in ["rests_on", "refreshes", "easy"] {
            assert_eq!(v[k], want[k], "{short} {k}: {v}");
        }
        // A refresh starts on bob's base, which a record reading carol's start
        // as the last would have let go, and counts on it.
        let (_l, _) = start_by(&home, issue, "bob", "refresh", NOW + 2000);
        assert_eq!(
            count(
                &home,
                &format!("approvals WHERE issue = {issue} AND used_by = 2")
            ),
            1,
            "{short}"
        );
    }
}

/// The approval-record call for issue `issue` at `at`, parsed as the verb takes it.
fn record_call(issue: i64, at: i64) -> crate::approval::Record {
    let args = record_args(issue, at, "alice", "approved", &[]);
    match crate::approval::parse("approval-record", &args[1..]) {
        Some(Ok(crate::approval::Call::Record(r))) => *r,
        other => panic!("{other:?}"),
    }
}

fn form(home: &Path, issue: i64) -> Option<String> {
    one(
        home,
        &format!("SELECT body_form FROM approvals WHERE issue = {issue}"),
    )
}

/// Schema 34: approval-record writes no form; nothing says what the sum sums
/// until a later step writes one.
#[test]
fn approval_record_writes_no_form() {
    let home = home("approval-form-none");
    record(&home, 60, 1791000000, "alice", "approved");
    assert_eq!(count(&home, "approvals WHERE issue = 60"), 1);
    assert_eq!(form(&home, 60), None);
}

/// The writer sets the form it is given, and a record again of the same
/// approval keeps the form of the later record, NULL included.
#[test]
fn approval_record_again_keeps_the_later_form() {
    let home = home("approval-form-conflict");
    let r = record_call(61, 1791000000);
    crate::approval::record(&home, &r, Some("raw")).unwrap();
    assert_eq!(form(&home, 61).as_deref(), Some("raw"));
    crate::approval::record(&home, &r, None).unwrap();
    assert_eq!(form(&home, 61), None);
    crate::approval::record(&home, &r, Some("raw")).unwrap();
    assert_eq!(form(&home, 61).as_deref(), Some("raw"));
    assert_eq!(count(&home, "approvals WHERE issue = 61"), 1);
}

/// A form the CHECK does not take is refused and writes nothing.
#[test]
fn approval_record_refuses_a_form_the_schema_does_not_take() {
    let home = home("approval-form-refused");
    let r = record_call(62, 1791000000);
    for word in ["board", "rendered", "visible", "RAW", ""] {
        assert!(
            crate::approval::record(&home, &r, Some(word)).is_err(),
            "{word:?}"
        );
    }
    assert_eq!(count(&home, "approvals WHERE issue = 62"), 0);
}

/// A program of schema 33 writing to a store of 34: its INSERT, word for word
/// as it was, names no form. The row lands with NULL, which the CHECK takes, and
/// its ON CONFLICT leaves the form alone.
#[test]
fn an_older_writer_records_into_a_store_of_34_with_no_form() {
    let home = home("approval-form-older-writer");
    // The issue's row, which the approval's foreign key needs.
    record(&home, 63, 1, "alice", "approved");
    let c = conn(&home);
    c.execute("DELETE FROM approvals WHERE issue = 63", [])
        .unwrap();
    let old = |by: &str| {
        c.execute(
            "INSERT INTO approvals (issue, at, by_account, how, label, body_sha256, title_sha256,
               comment_id, refresh_pr, refresh_head, used_at, used_by, input_json, easy)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, NULL, ?11, ?12)
             ON CONFLICT (issue, at) DO UPDATE SET by_account = excluded.by_account,
               how = excluded.how, label = excluded.label, body_sha256 = excluded.body_sha256,
               title_sha256 = excluded.title_sha256, comment_id = excluded.comment_id,
               refresh_pr = excluded.refresh_pr, refresh_head = excluded.refresh_head,
               used_at = NULL, used_by = NULL, input_json = excluded.input_json,
               easy = excluded.easy",
            rusqlite::params![
                63,
                1791000000,
                by,
                "approved",
                "the label",
                SHA,
                None::<String>,
                None::<i64>,
                None::<i64>,
                None::<String>,
                None::<String>,
                false,
            ],
        )
    };
    old("alice").unwrap();
    assert_eq!(form(&home, 63), None);
    c.execute(
        "UPDATE approvals SET body_form = 'raw' WHERE issue = 63",
        [],
    )
    .unwrap();
    old("bob").unwrap();
    assert_eq!(form(&home, 63).as_deref(), Some("raw"));
    assert_eq!(
        one::<String>(&home, "SELECT by_account FROM approvals WHERE issue = 63"),
        "bob"
    );
}

/// A reader of schema 33 against a store of 34: the columns it selected are
/// all there, and approval-current answers the fields it answered before,
/// whatever the form says.
#[test]
fn an_older_reader_reads_a_store_of_34_as_before() {
    let home = home("approval-form-older-reader");
    record(&home, 64, 1791000000, "alice", "approved");
    let label = current(&home, 64)["approval"]["label"].clone();
    let before = json!({"issue":64,"at":1791000000,"by":"alice","how":"approved",
        "label":label,"body_sha256":SHA,"title_sha256":null,"comment_id":null,
        "refresh_pr":null,"refresh_head":null,"used_at":null,"used_by":null,"input":null,
        "easy":false});
    assert_eq!(current(&home, 64)["approval"], before);
    conn(&home)
        .execute(
            "UPDATE approvals SET body_form = 'raw' WHERE issue = 64",
            [],
        )
        .unwrap();
    assert_eq!(current(&home, 64)["approval"], before);
    let old: (String, bool) = conn(&home)
        .query_row(
            "SELECT by_account, easy FROM (SELECT issue, at, by_account, how, label, body_sha256,
               title_sha256, comment_id, refresh_pr, refresh_head, used_at, used_by,
               input_json, easy FROM approvals WHERE issue = 64)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(old, ("alice".to_string(), false));
}

// --- proof (schema 35) -----------------------------------------------------------

/// The line of a call the store refuses.
fn fail(home: &Path, args: &[&str]) -> String {
    call(home, args).expect_err("the call was refused").1
}

/// The proof columns of the issue's newest approval: the event id, the
/// label id, the proof, the consumed mark and the label.
type ProofRow = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    String,
);

fn proof_row(home: &Path, issue: i64) -> ProofRow {
    conn(home)
        .query_row(
            "SELECT event_id, label_id, proof, consumed_through, label FROM approvals
             WHERE issue = ?1 ORDER BY at DESC LIMIT 1",
            [issue],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap()
}

/// A label start keeps the event and the label it rests on, with how far it
/// used the issue's applications up; the host's start is a proof of its own;
/// any other how keeps none.
#[test]
fn approval_record_keeps_the_proof_it_is_given() {
    let home = home("approval-proof");
    let mut args = record_args(70, 1791000000, "alice", "approved", &[]);
    for a in args.iter_mut() {
        if a == READY {
            *a = BLOCKED.to_string();
        }
    }
    args.extend(strings(&[
        "--event-id",
        "LE_one",
        "--label-id",
        "LA_blocked",
        "--consumed-through",
        "1791000005",
    ]));
    ok(&home, &args.iter().map(String::as_str).collect::<Vec<_>>());
    let some = |s: &str| Some(s.to_string());
    assert_eq!(
        proof_row(&home, 70),
        (
            some("LE_one"),
            some("LA_blocked"),
            some("event"),
            Some(1791000005),
            BLOCKED.to_string()
        )
    );
    record(&home, 71, 1791000000, "host", "host");
    assert_eq!(proof_row(&home, 71).2, some("host"));
    record(&home, 72, 1791000000, "alice", "approved");
    record(&home, 73, 1791000000, "alice", "reply");
    for issue in [72, 73] {
        let (event, label, proof, through, _) = proof_row(&home, issue);
        assert_eq!(
            (event, label, proof, through),
            (None, None, None, None),
            "{issue}"
        );
    }
}

/// The event and the label's id go together, on a label start alone, and a
/// consumed mark only with them.
#[test]
fn approval_record_refuses_a_proof_out_of_place() {
    let base = [
        "approval-record",
        "1",
        "--at",
        "5",
        "--by",
        "a",
        "--body-sha",
        SHA,
    ];
    let with = |extra: &[&str]| {
        let mut v = base.to_vec();
        v.extend(extra);
        usage(&v)
    };
    fn both<'a>(extra: &[&'a str]) -> Vec<&'a str> {
        [&["--how", "approved", "--label", READY][..], extra].concat()
    }
    assert!(with(&both(&["--event-id", "LE_1"])).contains("--label-id is required with --event-id"));
    assert!(with(&both(&["--label-id", "LA_1"])).contains("--event-id is required with --label-id"));
    assert!(
        with(&["--how", "host", "--event-id", "LE_1", "--label-id", "LA_1"])
            .contains("--event-id is given only with --how approved")
    );
    assert!(with(&both(&["--consumed-through", "9"]))
        .contains("--consumed-through is given only with --event-id"));
    assert!(with(&both(&["--event-id", "LE 1", "--label-id", "LA_1"])).contains("--event-id"));
    assert!(with(&both(&["--event-id", "", "--label-id", "LA_1"])).contains("--event-id"));
}

/// The consumed mark of each issue is the newest a start wrote.
#[test]
fn approval_consumed_answers_the_newest_mark_of_each_issue() {
    let home = home("approval-consumed");
    assert_eq!(ok(&home, &["approval-consumed"])["consumed"], json!([]));
    let mark = |issue: i64, at: i64, through: &str| {
        record_extra(
            &home,
            issue,
            at,
            "alice",
            "approved",
            &[
                "--event-id",
                "LE_1",
                "--label-id",
                "LA_1",
                "--consumed-through",
                through,
            ],
        );
    };
    mark(80, 1791000000, "1791000000");
    mark(81, 1791000000, "1791000000");
    let lock = hold(&home, 81);
    ok(&home, &["cycle-start", "81"]);
    drop(lock);
    mark(81, 1791000100, "1791000090");
    record(&home, 82, 1791000000, "alice", "approved");
    assert_eq!(
        ok(&home, &["approval-consumed"])["consumed"],
        json!([{"issue": 80, "through": 1791000000}, {"issue": 81, "through": 1791000090}])
    );
}

/// The issue's consumed mark and whether a start may use a row: the newest
/// mark's row read off approval-consumed, and what a start may take.
fn mark_and_unused(home: &Path, issue: i64) -> (Option<i64>, bool) {
    let marks = ok(home, &["approval-consumed"])["consumed"].clone();
    let mark = marks
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["issue"] == issue)
        .and_then(|m| m["through"].as_i64());
    (mark, !current(home, issue)["approval"].is_null())
}

/// C1: a start that ran nothing gives back no approval, and what it used up
/// stays used up. The row of the mark stays out of every start's reach: no
/// approval waits, none is current and none is a base.
#[test]
fn a_start_that_never_ran_keeps_what_it_used_up() {
    let home = home("approval-consumed-never-ran");
    record_extra(
        &home,
        90,
        1791000000,
        "alice",
        "approved",
        &[
            "--event-id",
            "LE_1",
            "--label-id",
            "LA_1",
            "--consumed-through",
            "1791000000",
        ],
    );
    let lock = hold(&home, 90);
    let a = ok(&home, &["cycle-start", "90"])["attempt"].clone();
    ok(
        &home,
        &[
            "cycle-end",
            "90",
            "--attempt",
            &a.to_string(),
            "--status",
            "failed",
            "--never-ran",
        ],
    );
    drop(lock);
    assert_eq!(mark_and_unused(&home, 90), (Some(1791000000), false));
    let v = current(&home, 90);
    assert_eq!(
        (&v["current"], &v["rests_on"]),
        (&Value::Null, &Value::Null)
    );
    let _lock = hold(&home, 90);
    assert!(fail(&home, &["cycle-start", "90"]).contains("no unused approval"));
    // The same approval is not recorded again: it started a cycle.
    let again = record_args(90, 1791000000, "alice", "approved", &[]);
    let again: Vec<&str> = again.iter().map(String::as_str).collect();
    assert!(fail(&home, &again).contains("started a cycle"));
}

/// C1: the keeping after a start never deletes the newest consumed mark,
/// and an older one goes.
#[test]
fn the_keeping_after_a_start_keeps_the_newest_consumed_mark() {
    let home = home("approval-consumed-retain");
    for (at, through) in [(1791000000, "1791000000"), (1791000100, "1791000100")] {
        record_extra(
            &home,
            91,
            at,
            "alice",
            "approved",
            &[
                "--event-id",
                "LE_1",
                "--label-id",
                "LA_1",
                "--consumed-through",
                through,
            ],
        );
        let lock = hold(&home, 91);
        let a = ok(&home, &["cycle-start", "91"])["attempt"].clone();
        end(&home, 91, a.as_i64().unwrap(), "failed");
        drop(lock);
    }
    // A start of no label rests on nothing and keeps only itself before.
    for _ in 0..2 {
        let (l, a) = start_by(&home, 91, "millbot", "millwright", NOW);
        end(&home, 91, a, "failed");
        drop(l);
    }
    assert_eq!(mark_and_unused(&home, 91), (Some(1791000100), false));
    assert_eq!(
        count(
            &home,
            "approvals WHERE issue = 91 AND consumed_through IS NOT NULL"
        ),
        1
    );
}

/// Ruling 4: the undo after a unit that did not come up keeps the mark of
/// what the start used up. The row of the mark stays out of every start's
/// reach as the keeping leaves it: no approval waits, none is current and
/// none is a base, so a failed unmark cannot start again on one approval.
#[test]
fn an_undo_after_a_unit_that_never_came_up_keeps_the_mark_out_of_reach() {
    let home = home("approval-undo-mark");
    let marked = |issue: i64| {
        record_extra(
            &home,
            issue,
            1791000000,
            "alice",
            "approved",
            &[
                "--event-id",
                "LE_1",
                "--label-id",
                "LA_1",
                "--consumed-through",
                "1791000000",
            ],
        );
    };
    marked(95);
    let v = ok(
        &home,
        &[
            "approval-record",
            "95",
            "--undo",
            "--at",
            "1791000000",
            "--keep-mark",
        ],
    );
    assert_eq!(v["undone"], json!(true));
    assert_eq!(mark_and_unused(&home, 95), (Some(1791000000), false));
    let v = current(&home, 95);
    assert_eq!(
        (&v["approval"], &v["current"], &v["rests_on"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    let lock = hold(&home, 95);
    assert!(fail(&home, &["cycle-start", "95"]).contains("no unused approval"));
    drop(lock);
    // The same approval is not recorded again: it started a cycle.
    let again = record_args(95, 1791000000, "alice", "approved", &[]);
    let again: Vec<&str> = again.iter().map(String::as_str).collect();
    assert!(fail(&home, &again).contains("started a cycle"));
    // An undo that asks for no keep takes the row and its mark, as before.
    marked(96);
    let v = ok(
        &home,
        &["approval-record", "96", "--undo", "--at", "1791000000"],
    );
    assert_eq!(v["undone"], json!(true));
    assert_eq!(mark_and_unused(&home, 96), (None, false));
}

/// approval-record writes the form it is given, `raw` alone, and refuses any
/// other word before it writes.
#[test]
fn approval_record_writes_the_form_it_is_given() {
    let home = home("approval-form-given");
    record_extra(
        &home,
        65,
        1791000000,
        "alice",
        "approved",
        &["--body-form", "raw"],
    );
    assert_eq!(form(&home, 65).as_deref(), Some("raw"));
    for word in ["board", "RAW", ""] {
        let args = record_args(66, 1791000000, "alice", "approved", &["--body-form", word]);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        assert!(call(&home, &refs).is_err(), "{word:?}");
    }
    assert_eq!(count(&home, "approvals WHERE issue = 66"), 0);
}

// Design step 5: a use of an approval rests on a row that holds proof.

/// H2: an approved row of no proof is no base a cycle starts from, and the
/// store is where the proof lives. The host's own row needs no event: its
/// proof is the host's.
#[test]
fn a_record_without_proof_is_no_base_of_a_cycle_start() {
    let home = home("proof-no-base");
    // The row as it stands on a store written before the proof existed.
    record(&home, 61, 1_792_497_600, "alice", "approved");
    let _lock = hold(&home, 61);
    let (rc, line) = refused(&home, &["cycle-start", "61"]);
    assert_eq!(rc, 1, "{line}");
    assert_eq!(word(&line), "unapproved");
    let (_, full) = call(&home, &["cycle-start", "61"]).unwrap_err();
    assert!(
        full.contains("an approval with no proof cannot start a cycle"),
        "{full}"
    );
    drop(_lock);
    // The same row with the proof the claim gives it starts.
    approve(&home, 62, "alice", "approved");
    let _lock = hold(&home, 62);
    ok(&home, &["cycle-start", "62"]);
    // And so does the host's own row, which names no event.
    record(&home, 63, 1_792_497_600, "host", "host");
    let _lock = hold(&home, 63);
    ok(&home, &["cycle-start", "63"]);
}

/// A retry row is no base of its own: it names the root it rests on, and
/// the store keeps the root's proof, event id and label id on it, as the
/// claim read them off the root.
#[test]
fn a_retry_row_copies_the_proof_of_the_root_it_rests_on() {
    let home = home("retry-root");
    record_extra(
        &home,
        64,
        1000,
        "alice",
        "approved",
        &["--event-id", "LE_1", "--label-id", "LA_1"],
    );
    record_extra(
        &home,
        64,
        1060,
        "alice",
        "outage-retry",
        &["--rests-issue-at", "1000"],
    );
    let row: (Option<String>, Option<String>, Option<String>, Option<i64>) = conn(&home)
        .query_row(
            "SELECT proof, event_id, label_id, rests_issue_at FROM approvals
             WHERE issue = 64 AND at = 1060",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        (
            Some("event".into()),
            Some("LE_1".into()),
            Some("LA_1".into()),
            Some(1000),
        )
    );
    // The pair belongs to the root, not to the row of a derived how: the
    // claim read it off the root, and a caller may not give it again.
    let (rc, line) = refused(
        &home,
        &[
            "approval-record",
            "65",
            "--at",
            "1060",
            "--by",
            "alice",
            "--how",
            "outage-retry",
            "--body-sha",
            SHA,
            "--rests-issue-at",
            "1000",
            "--event-id",
            "LE_9",
            "--label-id",
            "LA_9",
        ],
    );
    assert_eq!(rc, 64, "{line}");
    let (_, full) = call(
        &home,
        &[
            "approval-record",
            "65",
            "--at",
            "1060",
            "--by",
            "alice",
            "--how",
            "outage-retry",
            "--body-sha",
            SHA,
            "--rests-issue-at",
            "1000",
            "--event-id",
            "LE_9",
            "--label-id",
            "LA_9",
        ],
    )
    .unwrap_err();
    assert!(full.contains("--event-id"), "{full}");
}

/// A retry row names the root its cycle ran on; with none given there is
/// nothing to rest on, and the claim reads it off the store.
#[test]
fn a_retry_row_without_a_root_is_refused() {
    let home = home("retry-no-root");
    let (rc, line) = refused(
        &home,
        &[
            "approval-record",
            "66",
            "--at",
            "1060",
            "--by",
            "alice",
            "--how",
            "outage-retry",
            "--body-sha",
            SHA,
        ],
    );
    assert_eq!(rc, 64, "{line}");
    let (_, full) = call(
        &home,
        &[
            "approval-record",
            "66",
            "--at",
            "1060",
            "--by",
            "alice",
            "--how",
            "outage-retry",
            "--body-sha",
            SHA,
        ],
    )
    .unwrap_err();
    assert!(full.contains("--rests-issue-at"), "{full}");
    assert!(full.contains("outage-retry"), "{full}");
}

/// The root must stand and must hold proof: a retry rests on a row that is
/// there, and on a row whose account was credited.
#[test]
fn a_retry_row_rests_on_a_row_that_stands_and_holds_proof() {
    let home = home("retry-root-refused");
    // No row at that time.
    let line = fail(
        &home,
        &[
            "approval-record",
            "67",
            "--at",
            "1060",
            "--by",
            "alice",
            "--how",
            "outage-retry",
            "--body-sha",
            SHA,
            "--rests-issue-at",
            "1000",
        ],
    );
    assert!(word(&line) == "unproven", "{line}");
    assert!(
        line.contains("there is no row to rest on at 1000"),
        "{line}"
    );
    // A row of no proof is no root.
    record(&home, 68, 1000, "alice", "approved");
    let line = fail(
        &home,
        &[
            "approval-record",
            "68",
            "--at",
            "1060",
            "--by",
            "alice",
            "--how",
            "outage-retry",
            "--body-sha",
            SHA,
            "--rests-issue-at",
            "1000",
        ],
    );
    assert!(
        line.contains("the row it would rest on has no proof"),
        "{line}"
    );
    // A row that stands and holds proof is one: the same call on it is
    // taken.
    record_extra(
        &home,
        69,
        1000,
        "alice",
        "approved",
        &["--event-id", "LE_1", "--label-id", "LA_1"],
    );
    record_extra(
        &home,
        69,
        1060,
        "alice",
        "outage-retry",
        &["--rests-issue-at", "1000"],
    );
}

/// Only a row that rests on another may name a root: on another row the
/// flag would write a fact no one can read back. A retry row and the classic
/// start a lean run lean declined (#3551) both rest on the approval of the
/// start before them.
#[test]
fn only_a_retry_row_may_name_the_row_it_rests_on() {
    let home = home("rests-place");
    let line = fail(
        &home,
        &[
            "approval-record",
            "70",
            "--at",
            "1000",
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            READY,
            "--body-sha",
            SHA,
            "--rests-issue-at",
            "900",
        ],
    );
    assert!(
        line.contains(
            "--rests-issue-at is given only with --how outage-retry or --how lean-fallback"
        ),
        "{line}"
    );
}

/// The base the record rests on skips the retry rows: they are no bases of
/// their own. The root it names still reads, with its proof, and the record
/// row itself carries the proof the root gave it.
#[test]
fn current_rests_on_skips_an_outage_retry_row() {
    let home = home("rests-skip-retry");
    let at = approve(&home, 71, "alice", "approved");
    let lock = hold(&home, 71);
    ok(&home, &["cycle-start", "71"]);
    drop(lock);
    end(&home, 71, 1, "failed");
    record_extra(
        &home,
        71,
        at + 60,
        "alice",
        "outage-retry",
        &["--rests-issue-at", &at.to_string()],
    );
    let lock = hold(&home, 71);
    ok(&home, &["cycle-start", "71"]);
    drop(lock);
    end(&home, 71, 2, "failed");
    let v = current(&home, 71);
    assert_eq!(v["current"]["how"], "outage-retry");
    assert_eq!(v["current"]["proof"], "event");
    assert_eq!(v["rests_on"]["how"], "approved");
    assert_eq!(v["rests_on"]["proof"], "event");
}

/// The classic start a lean run lean declined (#3551) names the approval of
/// the start before it the way a retry row does: the store keeps the root's
/// proof, event id and label id on it, and the row starts with the proof.
#[test]
fn a_fallback_row_copies_the_proof_of_the_root_it_rests_on() {
    let home = home("fallback-root");
    record_extra(
        &home,
        73,
        1000,
        "alice",
        "approved",
        &["--event-id", "LE_1", "--label-id", "LA_1"],
    );
    record_extra(
        &home,
        73,
        1060,
        "alice",
        "lean-fallback",
        &["--rests-issue-at", "1000"],
    );
    let row: (Option<String>, Option<String>, Option<String>, Option<i64>) = conn(&home)
        .query_row(
            "SELECT proof, event_id, label_id, rests_issue_at FROM approvals
             WHERE issue = 73 AND at = 1060",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        (
            Some("event".into()),
            Some("LE_1".into()),
            Some("LA_1".into()),
            Some(1000),
        )
    );
    // And the record reads the root the row names, as a retry row's reads.
    let lock = hold(&home, 73);
    ok(&home, &["cycle-start", "73"]);
    drop(lock);
    let v = current(&home, 73);
    assert_eq!(v["current"]["how"], "lean-fallback");
    assert_eq!(v["current"]["proof"], "event");
    // The row itself carries the proof the root gave it, as a retry row's
    // does; the record's base is its own row, which stands as a base with
    // its proof.
    assert_eq!(v["rests_on"]["how"], "lean-fallback");
    assert_eq!(v["rests_on"]["proof"], "event");
}

/// A fallback row names the root its cycle ran on; with none given there is
/// nothing to rest on, and the record is refused the way a retry's is.
#[test]
fn a_fallback_row_without_a_root_is_refused() {
    let home = home("fallback-no-root");
    let (rc, line) = refused(
        &home,
        &[
            "approval-record",
            "74",
            "--at",
            "1060",
            "--by",
            "alice",
            "--how",
            "lean-fallback",
            "--body-sha",
            SHA,
        ],
    );
    assert_eq!(rc, 64, "{line}");
    let (_, full) = call(
        &home,
        &[
            "approval-record",
            "74",
            "--at",
            "1060",
            "--by",
            "alice",
            "--how",
            "lean-fallback",
            "--body-sha",
            SHA,
        ],
    )
    .unwrap_err();
    assert!(
        full.contains(
            "--rests-issue-at is required with --how outage-retry or --how lean-fallback"
        ),
        "{full}"
    );
}

/// The record's answer names the proof its row holds, and says nothing of
/// one it does not: a reader of no proof and a reader of an older store
/// both read its absence as no proof.
#[test]
fn the_answer_names_the_proof_a_row_holds() {
    let home = home("proof-answer");
    let args = record_args(
        72,
        1000,
        "alice",
        "approved",
        &["--event-id", "LE_1", "--label-id", "LA_1"],
    );
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let v = ok(&home, &args);
    assert_eq!(v["approval"]["proof"], "event");
    let v = record(&home, 73, 1000, "alice", "approved");
    assert_eq!(v["approval"].get("proof"), None);
    let v = record(&home, 74, 1000, "host", "host");
    assert_eq!(v["approval"]["proof"], "host");
}

// --- the comment approval --------------------------------------------------------

/// A row of the comment proof keeps its word, the comment id in the event
/// column, and no consumed mark: a comment start uses up no label
/// application, and the store takes the comment's word with the event and
/// the label it names.
#[test]
fn a_comment_approval_is_recorded_with_its_word_and_the_comment_id() {
    let home = home("approval-comment");
    ok(
        &home,
        &[
            "approval-record",
            "80",
            "--at",
            "555",
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            READY,
            "--body-sha",
            SHA,
            "--event-id",
            "C_12345",
            "--label-id",
            "LA_1",
            "--proof",
            "comment",
        ],
    );
    assert_eq!(
        proof_row(&home, 80),
        (
            Some("C_12345".to_string()),
            Some("LA_1".to_string()),
            Some("comment".to_string()),
            None,
            READY.to_string()
        )
    );
    // The row stands as a base and starts a cycle: its proof is proven.
    let _l = hold(&home, 80);
    let v = ok(&home, &["cycle-start", "80", "--approval-at", "555"]);
    assert_eq!(v["attempt"], 1);
    // The comment that started it is now on the used list.
    assert_eq!(
        ok(&home, &["approval-used"])["used"],
        json!([{"issue": 80, "id": "C_12345"}])
    );
}

/// The comment word goes with an approved row of an event alone: with no
/// event, on the host's row, or beside a consumed mark it is refused, and
/// a word outside the three is refused as no proof at all.
#[test]
fn the_comment_proof_is_refused_out_of_its_place() {
    let base = |extra: &[&str]| -> Vec<String> {
        let mut v = strings(&[
            "approval-record",
            "1",
            "--at",
            "5",
            "--by",
            "a",
            "--how",
            "approved",
            "--label",
            READY,
            "--body-sha",
            SHA,
        ]);
        v.extend(extra.iter().map(|s| s.to_string()));
        v
    };
    let line = |extra: &[&str]| {
        let v = base(extra);
        call(
            &home("comment-proof-refused"),
            &v.iter().map(String::as_str).collect::<Vec<_>>(),
        )
        .expect_err("the call was refused")
        .1
    };
    // The event and the label's id go together as ever, the word needing
    // both beside it; the word of the host is the host row's alone.
    assert!(line(&["--proof", "comment", "--label-id", "LA_1"])
        .contains("--event-id is required with --label-id"));
    assert!(line(&["--proof", "comment", "--event-id", "C_1"])
        .contains("--label-id is required with --event-id"));
    assert!(line(&["--proof", "host"]).contains("host is given only with --how host"));
    assert!(line(&[
        "--proof",
        "comment",
        "--event-id",
        "C_1",
        "--label-id",
        "LA_1",
        "--consumed-through",
        "4",
    ])
    .contains("--consumed-through is given only with a label event"));
    assert!(line(&["--proof", "wordy"]).contains("--proof is not event, host or comment"));
}

/// `approval-used` answers the comment ids of the rows a start ran on, and
/// nothing else: an unused comment row waits, a label row of any proof is
/// none of its business, and the rows come lowest issue first.
#[test]
fn approval_used_names_the_comments_that_started_something() {
    let home = home("approval-used");
    let mark = |issue: i64, at: i64, extra: &[&str]| {
        let mut a = strings(&[
            "approval-record",
            &issue.to_string(),
            "--at",
            &at.to_string(),
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            READY,
            "--body-sha",
            SHA,
        ]);
        a.extend(extra.iter().map(|s| s.to_string()));
        ok(&home, &a.iter().map(String::as_str).collect::<Vec<_>>());
    };
    // Issue 5: one comment row the cycle ran on, one it never took; issue 4:
    // a label row a cycle ran on.
    mark(
        5,
        100,
        &[
            "--event-id",
            "C_one",
            "--label-id",
            "LA_1",
            "--proof",
            "comment",
        ],
    );
    mark(
        5,
        200,
        &[
            "--event-id",
            "C_two",
            "--label-id",
            "LA_1",
            "--proof",
            "comment",
        ],
    );
    // The newest unused row is the one at 200; the one at 100 stays unused.
    let _l5 = hold(&home, 5);
    ok(&home, &["cycle-start", "5", "--approval-at", "200"]);
    mark(
        4,
        100,
        &[
            "--event-id",
            "LE_9",
            "--label-id",
            "LA_1",
            "--consumed-through",
            "99",
        ],
    );
    let _l4 = hold(&home, 4);
    ok(&home, &["cycle-start", "4", "--approval-at", "100"]);
    assert_eq!(
        ok(&home, &["approval-used"])["used"],
        json!([{"issue": 5, "id": "C_two"}])
    );
    // Each issue's newest start, which spends every comment written before
    // it, whatever started it.
    let started = |n: &str| ok(&home, &["cycle-show", n])["cycle"]["started_at"].clone();
    assert_eq!(
        ok(&home, &["approval-used"])["starts"],
        json!([{"issue": 4, "at": started("4")}, {"issue": 5, "at": started("5")}])
    );
}

/// The start names the approval row the decision was checked on, and
/// takes no other: a row that is no longer the unused one is refused, so
/// the row that starts is the row that was checked.
#[test]
fn a_start_refuses_an_approval_that_is_no_longer_the_unused_one() {
    let home = home("cycle-start-checked-row");
    ok(
        &home,
        &[
            "approval-record",
            "60",
            "--at",
            "100",
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            READY,
            "--body-sha",
            SHA,
            "--event-id",
            "LE_1",
            "--label-id",
            "LA_1",
        ],
    );
    let _l = hold(&home, 60);
    // The newest unused row is 200: a start checked on 100 takes nothing.
    ok(
        &home,
        &[
            "approval-record",
            "60",
            "--at",
            "200",
            "--by",
            "bob",
            "--how",
            "approved",
            "--label",
            READY,
            "--body-sha",
            SHA,
            "--event-id",
            "LE_2",
            "--label-id",
            "LA_1",
        ],
    );
    let (_, line) = call(&home, &["cycle-start", "60", "--approval-at", "100"])
        .expect_err("the start was refused");
    assert!(
        line.contains("the approval this start was checked on is no longer the unused one"),
        "{line}"
    );
    // The row that is the unused one starts.
    let v = ok(&home, &["cycle-start", "60", "--approval-at", "200"]);
    assert_eq!(v["attempt"], 1);
    // A hand start names no row.
    let (_, line) = call(
        &home,
        &["cycle-start", "61", "--by-hand", "--approval-at", "100"],
    )
    .expect_err("the arguments refused");
    assert!(line.contains("--approval-at"), "{line}");
}

/// A used comment's id outlives the keeping: the cycle it started ends,
/// label starts follow and keep only what they rest on, and `approval-used`
/// still names the comment. The id is never left to the mark on the issue.
#[test]
fn a_used_comment_stays_on_the_used_list_after_its_cycle_ends_and_a_later_start() {
    let home = home("approval-used-kept");
    let record = |at: &str, extra: &[&str]| {
        let mut a = strings(&[
            "approval-record",
            "5",
            "--at",
            at,
            "--by",
            "alice",
            "--how",
            "approved",
            "--label",
            READY,
            "--body-sha",
            SHA,
        ]);
        a.extend(extra.iter().map(|s| s.to_string()));
        ok(&home, &a.iter().map(String::as_str).collect::<Vec<_>>());
    };
    let named = json!([{"issue": 5, "id": "C_one"}]);
    record(
        "100",
        &[
            "--event-id",
            "C_one",
            "--label-id",
            "LA_1",
            "--proof",
            "comment",
        ],
    );
    {
        let _l = hold(&home, 5);
        ok(&home, &["cycle-start", "5", "--approval-at", "100"]);
    }
    ok(
        &home,
        &["cycle-end", "5", "--attempt", "1", "--status", "failed"],
    );
    assert_eq!(ok(&home, &["approval-used"])["used"], named);
    record(
        "200",
        &[
            "--event-id",
            "LE_9",
            "--label-id",
            "LA_1",
            "--consumed-through",
            "199",
        ],
    );
    {
        let _l = hold(&home, 5);
        ok(&home, &["cycle-start", "5", "--approval-at", "200"]);
    }
    assert_eq!(ok(&home, &["approval-used"])["used"], named);
    ok(
        &home,
        &["cycle-end", "5", "--attempt", "2", "--status", "failed"],
    );
    record(
        "300",
        &[
            "--event-id",
            "LE_10",
            "--label-id",
            "LA_1",
            "--consumed-through",
            "299",
        ],
    );
    {
        let _l = hold(&home, 5);
        ok(&home, &["cycle-start", "5", "--approval-at", "300"]);
    }
    assert_eq!(ok(&home, &["approval-used"])["used"], named);
    ok(
        &home,
        &["cycle-end", "5", "--attempt", "3", "--status", "failed"],
    );
    assert_eq!(ok(&home, &["approval-used"])["used"], named);
    // A kept comment row starts nothing and is rested on by none.
    assert_eq!(
        ok(&home, &["approval-current", "5"])["approval"],
        json!(null)
    );
}

/// Issue 72 with an unused approval on record and two rows of history for the
/// same attempt 1: the newer is a reported start of `approved`, the older a row
/// not reported whose word is `older` (written as SQL). No used approval names
/// the attempt, so the base is read off the history.
fn history_twice(name: &str, older: &str) -> TestDir {
    let home = home(name);
    approve(&home, 72, "alice", "approved");
    conn(&home)
        .execute_batch(&format!(
            "INSERT INTO cycle_history (issue, attempt, at, status, how, reported)
               VALUES (72, 1, 100, 'failed', {older}, 0);
             INSERT INTO cycle_history (issue, attempt, at, status, how, reported)
               VALUES (72, 1, 200, 'failed', 'approved', 1);"
        ))
        .unwrap();
    home
}

#[test]
fn a_failed_read_of_the_history_fails_approval_current() {
    // The word of the start is not text: the read of it fails, and the verb
    // says so instead of answering no base (#1751).
    let home = history_twice("approval-history-unreadable", "X'00'");
    let (code, line) = call(&home, &["approval-current", "72"]).unwrap_err();
    assert_ne!(code, 0, "{line}");
    assert_eq!(word(&line), "unreadable", "{line}");
}

#[test]
fn a_start_with_no_word_in_the_history_still_rests_on_nothing() {
    let home = history_twice("approval-history-null-word", "NULL");
    assert_eq!(current(&home, 72)["rests_on"], Value::Null);
}

#[test]
fn a_start_whose_approval_is_gone_rests_on_nothing() {
    let home = home("approval-history-no-row");
    approve(&home, 73, "alice", "approved");
    conn(&home)
        .execute(
            "INSERT INTO cycle_history (issue, attempt, at, status, how, reported)
             VALUES (73, 1, 200, 'failed', 'approved', 1)",
            [],
        )
        .unwrap();
    assert_eq!(current(&home, 73)["rests_on"], Value::Null);
}

#[test]
fn a_failed_read_of_the_used_row_fails_approval_current() {
    // A start taken and not yet ended: no history names it, so the base is
    // read off the newest used row. Its word is not text: the read of it
    // fails, and the verb says so instead of answering no base (#1751).
    let home = home("approval-used-unreadable");
    approve(&home, 74, "alice", "approved");
    {
        let _l = hold(&home, 74);
        ok(&home, &["cycle-start", "74"]);
    }
    conn(&home)
        .execute(
            "UPDATE approvals SET how = X'00' WHERE issue = 74 AND used_by IS NOT NULL",
            [],
        )
        .unwrap();
    let (code, line) = call(&home, &["approval-current", "74"]).unwrap_err();
    assert_ne!(code, 0, "{line}");
    assert_eq!(word(&line), "unreadable", "{line}");
}
