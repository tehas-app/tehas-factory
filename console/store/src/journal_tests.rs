//! poll-begin and the journal verbs.

use crate::verbs_tests::*;
use serde_json::json;

const ARGS: &str = r#"{"repo":"example-owner/example-product","add":["tehas:running"]}"#;

fn intend(home: &std::path::Path, now: i64, issue: &str) -> i64 {
    ok_at(home, now, &["poll-begin"]);
    ok_at(
        home,
        now,
        &[
            "journal-record",
            "--poll",
            &now.to_string(),
            "--kind",
            "label-add",
            "--issue",
            issue,
            "--args",
            ARGS,
            "--before",
            &(now - 5).to_string(),
        ],
    )["action"]
        .as_i64()
        .unwrap()
}

#[test]
fn the_arguments_are_strict() {
    let rec = |kind: &str, args: &str| {
        usage(&[
            "journal-record",
            "--poll",
            "1",
            "--kind",
            kind,
            "--issue",
            "7",
            "--args",
            args,
            "--before",
            "1",
        ])
    };
    assert!(rec("label-paint", "{}").contains("--kind is not one of label-add"));
    assert!(rec("label-add", "[1]").contains("--args is not a JSON object"));
    assert!(rec("label-add", "{").contains("--args is not a JSON object"));
    assert!(usage(&["journal-record", "--kind", "label-add"]).contains("is required"));
    assert!(usage(&["journal-settle", "--action", "1"]).contains("--result or --abandoned"));
    assert!(usage(&[
        "journal-settle",
        "--action",
        "1",
        "--result",
        "ok",
        "--abandoned"
    ])
    .contains("--abandoned is not taken with --result"));
    assert!(
        usage(&["journal-settle", "--action", "1", "--result", "fine"])
            .contains("--result is not one of ok, empty, read-failed, timed-out, unknown")
    );
    assert!(usage(&["journal-attempt", "--action", "x"]).contains("is not an action number"));
    assert!(usage(&["poll-begin", "--at", "1"]).contains("unknown flag"));
}

#[test]
fn an_action_is_intended_attempted_and_settled_once() {
    let home = home("journal-life");
    let id = intend(&home, 1000, "7");
    let open = ok(&home, &["journal-open"]);
    assert_eq!(open["actions"][0]["id"], id);
    assert_eq!(open["actions"][0]["state"], "intended");
    assert_eq!(open["actions"][0]["poll_at"], 1000);
    assert_eq!(open["actions"][0]["before"], 995);
    assert_eq!(open["actions"][0]["args"]["add"], json!(["tehas:running"]));

    let a = ok_at(
        &home,
        1001,
        &["journal-attempt", "--action", &id.to_string()],
    );
    assert_eq!(a["state"], "attempted");
    assert_eq!(
        refused(&home, &["journal-attempt", "--action", &id.to_string()]),
        (1, "action".into())
    );

    let s = ok_at(
        &home,
        1002,
        &[
            "journal-settle",
            "--action",
            &id.to_string(),
            "--result",
            "ok",
            "--evidence",
            r#"{"labels":["tehas:running"]}"#,
        ],
    );
    assert_eq!(s["state"], "done");
    assert_eq!(ok(&home, &["journal-open"])["actions"], json!([]));
    assert_eq!(
        one::<String>(&home, "SELECT evidence_json FROM actions"),
        r#"{"labels":["tehas:running"]}"#
    );
    assert_eq!(
        one::<String>(
            &home,
            "SELECT group_concat(step, ',') FROM journal ORDER BY id"
        ),
        "intended,attempt,settle"
    );
    // Settled is settled: a second answer is refused, not written over.
    assert_eq!(
        refused(
            &home,
            &[
                "journal-settle",
                "--action",
                &id.to_string(),
                "--result",
                "timed-out"
            ]
        ),
        (1, "action".into())
    );
}

#[test]
fn a_failed_call_is_failed_and_an_abandoned_one_needs_no_attempt() {
    let home = home("journal-fail");
    let a = intend(&home, 2000, "8");
    let b = intend(&home, 2000, "9");
    ok(&home, &["journal-attempt", "--action", &a.to_string()]);
    let f = ok(
        &home,
        &[
            "journal-settle",
            "--action",
            &a.to_string(),
            "--result",
            "read-failed",
        ],
    );
    assert_eq!(f["state"], "failed");
    let g = ok(
        &home,
        &["journal-settle", "--action", &b.to_string(), "--abandoned"],
    );
    assert_eq!(g["state"], "abandoned");
    assert_eq!(g["result"], json!(null));
    assert_eq!(count(&home, "actions WHERE settled_at IS NOT NULL"), 2);
}

#[test]
fn an_action_names_a_poll_on_record_and_an_unknown_one_is_refused() {
    let home = home("journal-poll");
    assert_eq!(
        refused(
            &home,
            &[
                "journal-record",
                "--poll",
                "5",
                "--kind",
                "comment-post",
                "--issue",
                "7",
                "--args",
                "{}",
                "--before",
                "1"
            ]
        ),
        (1, "poll".into())
    );
    assert_eq!(count(&home, "actions"), 0);
    assert_eq!(
        refused(&home, &["journal-attempt", "--action", "41"]),
        (1, "action".into())
    );
    // Two polls in one second share their row.
    ok_at(&home, 3000, &["poll-begin"]);
    assert_eq!(ok_at(&home, 3000, &["poll-begin"])["at"], 3000);
    assert_eq!(count(&home, "polls"), 1);
}

#[test]
fn open_lists_the_unsettled_oldest_first() {
    let home = home("journal-order");
    let late = intend(&home, 5000, "3");
    let early = intend(&home, 4000, "4");
    let done = intend(&home, 4500, "5");
    ok(&home, &["journal-attempt", "--action", &done.to_string()]);
    ok(
        &home,
        &[
            "journal-settle",
            "--action",
            &done.to_string(),
            "--result",
            "ok",
        ],
    );
    ok(&home, &["journal-attempt", "--action", &late.to_string()]);
    let ids: Vec<i64> = ok(&home, &["journal-open"])["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, vec![early, late]);
}

/// #1754: a write GitHub may have taken (a timeout, a 5xx) is not settled. The
/// row stays open as `unknown`, with no time and no result, until a read says
/// what happened.
#[test]
fn an_unknown_write_stays_open_until_a_read_settles_it() {
    let home = home("journal-unknown");
    let id = intend(&home, 8000, "7").to_string();
    // Only a call has an unknown end, and a call is made once attempted.
    assert_eq!(
        refused(
            &home,
            &["journal-settle", "--action", &id, "--result", "unknown"]
        ),
        (1, "action".into())
    );
    ok_at(&home, 8001, &["journal-attempt", "--action", &id]);
    let u = ok_at(
        &home,
        8002,
        &[
            "journal-settle",
            "--action",
            &id,
            "--result",
            "unknown",
            "--evidence",
            r#"{"ended":8031}"#,
        ],
    );
    assert_eq!(u["state"], "unknown");
    assert_eq!(u["result"], json!(null));
    assert_eq!(
        count(
            &home,
            "actions WHERE state = 'unknown' AND settled_at IS NULL AND result IS NULL"
        ),
        1
    );
    let open = ok(&home, &["journal-open"]);
    assert_eq!(open["actions"][0]["state"], "unknown");
    assert_eq!(open["actions"][0]["attempted_at"], 8001);
    // When its call ended is given back: the settle counts from it.
    assert_eq!(open["actions"][0]["evidence"], json!({"ended": 8031}));
    // Unknown is said once; the next answer is a read's.
    assert_eq!(
        refused(
            &home,
            &["journal-settle", "--action", &id, "--result", "unknown"]
        ),
        (1, "action".into())
    );
    let d = ok_at(
        &home,
        8100,
        &["journal-settle", "--action", &id, "--result", "ok"],
    );
    assert_eq!(d["state"], "done");
    assert_eq!(ok(&home, &["journal-open"])["actions"], json!([]));
    assert_eq!(
        one::<String>(
            &home,
            "SELECT group_concat(detail, ',') FROM journal WHERE step = 'settle' ORDER BY id"
        ),
        "unknown,ok"
    );
    // A read that finds it did not happen abandons it.
    let other = intend(&home, 8200, "8").to_string();
    ok(&home, &["journal-attempt", "--action", &other]);
    ok(
        &home,
        &["journal-settle", "--action", &other, "--result", "unknown"],
    );
    assert_eq!(
        ok(
            &home,
            &["journal-settle", "--action", &other, "--abandoned"]
        )["state"],
        "abandoned"
    );
}

#[test]
fn an_action_never_attempted_has_no_result_and_is_only_abandoned() {
    let home = home("journal-unattempted");
    let id = intend(&home, 6000, "6").to_string();
    assert_eq!(
        refused(
            &home,
            &["journal-settle", "--action", &id, "--result", "ok"]
        ),
        (1, "action".into())
    );
    assert_eq!(
        ok(&home, &["journal-settle", "--action", &id, "--abandoned"])["state"],
        "abandoned"
    );
}

/// The poll closes a row as never sent only while it is intended, and the
/// writer that goes on is then refused its attempt. A row attempted meanwhile
/// is the site's to tell of: it stays open.
#[test]
fn a_row_is_closed_as_never_sent_from_intended_alone() {
    let home = home("journal-never-sent");
    let closed = intend(&home, 6000, "6").to_string();
    let said = ok(
        &home,
        &["journal-settle", "--action", &closed, "--never-sent"],
    );
    assert_eq!(said["state"], "abandoned");
    let refuses = |id: &str, args: &[&str]| {
        let what = [&[args[0], "--action", id][..], &args[1..]].concat();
        assert_eq!(refused(&home, &what), (1, "action".into()), "{what:?}");
    };
    refuses(&closed, &["journal-attempt"]);
    refuses(&closed, &["journal-settle", "--never-sent"]);
    let sent = intend(&home, 6010, "7").to_string();
    ok(&home, &["journal-attempt", "--action", &sent]);
    refuses(&sent, &["journal-settle", "--never-sent"]);
    ok(
        &home,
        &["journal-settle", "--action", &sent, "--result", "unknown"],
    );
    refuses(&sent, &["journal-settle", "--never-sent"]);
    let open = ok(&home, &["journal-open"]);
    assert_eq!(open["actions"].as_array().unwrap().len(), 1, "{open}");
    assert_eq!(open["actions"][0]["state"], "unknown");
    assert!(usage(&[
        "journal-settle",
        "--action",
        "1",
        "--never-sent",
        "--abandoned"
    ])
    .contains("--never-sent is taken with --action alone"));
}

/// A write is not recorded while an open row of its project holds it, an
/// intended one too, and the answer names the row that ends last, wherever it
/// stands. The same state, another ticket and another project wait for
/// nobody, and a row that is closed holds nothing.
#[test]
fn a_held_write_is_not_recorded_and_hears_the_latest_end() {
    let home = home("journal-held");
    ok_at(&home, 1000, &["poll-begin"]);
    let mark = |n: u64, on: bool| {
        let mark = tehas_ports::Mark::State(tehas_ports::State::Running);
        write_json(&match on {
            true => tehas_ports::Write::Mark {
                ticket: ticket(n),
                mark,
            },
            false => tehas_ports::Write::Unmark {
                ticket: ticket(n),
                mark,
            },
        })
    };
    let record = |at: i64, write: &str, repo: &str| {
        let args = json!({ "repo": repo }).to_string();
        let mut said = ok_at(
            &home,
            at,
            &[
                "journal-record",
                "--poll",
                "1000",
                "--write",
                write,
                "--args",
                &args,
                "--before",
                "995",
            ],
        );
        (said["action"].take(), said["held"].take())
    };
    let row = |at: i64, write: &str| {
        let (id, held) = record(at, write, "a/b");
        assert_eq!(held, json!(null));
        id.to_string()
    };
    // Three of one state: they wait for nobody, and each holds its opposite.
    let long = row(1000, &mark(7, true));
    ok_at(&home, 1001, &["journal-attempt", "--action", &long]);
    let ended = r#"{"ended":5000}"#;
    let lost = ["journal-settle", "--action", &long, "--result", "unknown"];
    ok(&home, &[&lost[..], &["--evidence", ended]].concat());
    let early = row(1010, &mark(7, true));
    ok_at(&home, 1011, &["journal-attempt", "--action", &early]);
    let intended = row(1020, &mark(7, true));
    let held = |row: &str, ended: i64| {
        let row: i64 = row.parse().unwrap();
        (json!(null), json!({"action": row, "ended": ended}))
    };
    let off = mark(7, false);
    assert_eq!(record(1030, &off, "a/b"), held(&long, 5000));
    for other in [
        record(1030, &off, "a/c"),
        record(1030, &mark(8, false), "a/b"),
    ] {
        assert_eq!(other.1, json!(null));
    }
    ok(
        &home,
        &["journal-settle", "--action", &long, "--result", "ok"],
    );
    assert_eq!(record(1030, &off, "a/b"), held(&intended, 1080));
    let never = ["journal-settle", "--action", &intended, "--never-sent"];
    ok(&home, &never);
    assert_eq!(record(1030, &off, "a/b"), held(&early, 1071));
    ok(
        &home,
        &["journal-settle", "--action", &early, "--result", "ok"],
    );
    assert_eq!(record(1030, &off, "a/b").1, json!(null));
}

#[test]
fn the_kinds_of_a_planning_sessions_end_and_of_a_changes_mark_are_taken() {
    let home = home("journal-kinds");
    ok_at(&home, 7000, &["poll-begin"]);
    // refresh-begin and refresh-end are the 1.x words of change-mark and
    // change-unmark, kept for the rows written before the update.
    let kinds = [
        "issue-edit",
        "sub-issue-add",
        "issue-close",
        "change-mark",
        "change-unmark",
        "refresh-begin",
        "refresh-end",
    ];
    for kind in kinds {
        let v = ok_at(
            &home,
            7000,
            &[
                "journal-record",
                "--poll",
                "7000",
                "--kind",
                kind,
                "--issue",
                "7",
                "--args",
                "{}",
                "--before",
                "6990",
            ],
        );
        assert!(v["action"].as_i64().is_some(), "{kind}");
    }
    assert_eq!(count(&home, "actions"), kinds.len() as i64);
}

#[test]
fn open_marks_a_row_whose_arguments_are_not_an_object() {
    // The write path takes only a JSON object, so such a row comes from a
    // directly-written or older store. It is said, not read as null: a reader
    // cannot tell an unreadable blob from an action that took no arguments.
    let home = home("journal-args-unreadable");
    ok_at(&home, 8000, &["poll-begin"]);
    let readable = intend(&home, 8000, "7");
    for (i, body) in ["not JSON", "[1,2]", "null", r#""a string""#]
        .into_iter()
        .enumerate()
    {
        conn(&home)
            .execute(
                "INSERT INTO actions (poll_at, kind, issue, args_json, before_snapshot,
                    state, intended_at)
                 VALUES (8000, 'comment-post', 7, ?1, 7990, 'intended', ?2)",
                rusqlite::params![body, 8001 + i as i64],
            )
            .unwrap();
    }
    let open = ok(&home, &["journal-open"]);
    let actions = open["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 5);
    let good = actions.iter().find(|a| a["id"] == readable).unwrap();
    assert_eq!(good["args"]["repo"], "example-owner/example-product");
    assert_eq!(good["args_unreadable"], serde_json::Value::Null);
    for a in actions.iter().filter(|a| a["id"] != readable) {
        assert_eq!(a["args_unreadable"], json!(true), "{a}");
        assert_eq!(a["args"], serde_json::Value::Null, "{a} has args");
    }
}

/// A write as `Journal::send` records it, by its JSON.
fn write_json(w: &tehas_ports::Write) -> String {
    serde_json::to_string(w).unwrap()
}

fn ticket(n: u64) -> tehas_ports::TicketKey {
    tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap())
}

fn record_write(home: &std::path::Path, now: i64, write: &str, args: &str) {
    ok_at(home, now, &["poll-begin"]);
    ok_at(
        home,
        now,
        &[
            "journal-record",
            "--poll",
            &now.to_string(),
            "--write",
            write,
            "--args",
            args,
            "--before",
            &(now - 5).to_string(),
        ],
    );
}

/// T4.4: a write row keeps its `Write` as the `write` field of its
/// arguments, beside what the caller gave; its kind is the write's word and
/// its issue the ticket it names.
#[test]
fn a_write_is_recorded_by_its_word_and_the_number_it_names() {
    let home = home("journal-write");
    let close = tehas_ports::Write::Close {
        ticket: ticket(7),
        reason: tehas_ports::CloseReason::Done,
    };
    let args = r#"{"repo":"example-owner/example-product","cycle":{"issue":7,"attempt":2}}"#;
    record_write(&home, 1000, &write_json(&close), args);
    let row = &ok(&home, &["journal-open"])["actions"][0];
    assert_eq!(row["kind"], "issue-close");
    assert_eq!(row["issue"], 7);
    assert_eq!(row["args"]["repo"], "example-owner/example-product");
    assert_eq!(row["args"]["cycle"]["attempt"], 2);
    let kept: tehas_ports::Write = serde_json::from_value(row["args"]["write"].clone()).unwrap();
    assert_eq!(kept, close);
}

/// The issue column holds what `--issue` takes, a number of one to ten
/// digits, which is what a settle reads. A write that names none is
/// refused, and so not sent, rather than kept on issue 0.
#[test]
fn a_write_on_no_issue_number_is_refused() {
    let rec = |w: &tehas_ports::Write| {
        usage(&[
            "journal-record",
            "--poll",
            "1",
            "--write",
            &write_json(w),
            "--args",
            "{}",
            "--before",
            "1",
        ])
    };
    let none = "--write names no issue the journal keys a row by";
    assert!(rec(&tehas_ports::Write::Prepare).contains(none));
    let big = tehas_ports::Write::Close {
        ticket: ticket(10_000_000_000),
        reason: tehas_ports::CloseReason::Done,
    };
    assert!(rec(&big).contains(none));
    let keyed: tehas_ports::Write = serde_json::from_str(
        r#"{"type":"Close","value":{"ticket":{"Key":"OPS-7"},"reason":"NotPlanned"}}"#,
    )
    .unwrap();
    assert!(rec(&keyed).contains(none));
    let home = home("journal-write-max");
    let max = tehas_ports::Write::Close {
        ticket: ticket(9_999_999_999),
        reason: tehas_ports::CloseReason::Done,
    };
    record_write(&home, 1000, &write_json(&max), "{}");
    assert_eq!(
        ok(&home, &["journal-open"])["actions"][0]["issue"],
        9_999_999_999_i64
    );
}

/// A comment's edit names no issue: its caller names the item the comment
/// is on with `--issue`, which no other write takes.
#[test]
fn a_comments_edit_is_recorded_on_the_issue_its_caller_names() {
    let edit = tehas_ports::Write::EditComment {
        id: tehas_ports::CommentId::new("2101"),
        body: tehas_ports::Body::Summed(tehas_ports::Sum {
            sha256: tehas_ports::Sha256::new("a".repeat(64)).unwrap(),
            len: 3,
        }),
        markers: tehas_ports::MarkerEdit::default(),
        since: tehas_ports::Revision::new("r1"),
    };
    let rec = |extra: &[&str], w: &tehas_ports::Write| {
        let json = write_json(w);
        let mut a = vec!["journal-record", "--poll", "1", "--write", &json];
        a.extend_from_slice(extra);
        a.extend(["--args", "{}", "--before", "1"]);
        usage(&a)
    };
    assert!(rec(&[], &edit).contains("--write names no issue the journal keys a row by"));
    assert!(rec(&["--issue", "0"], &edit).contains("--issue is not an issue number"));
    assert!(rec(&["--issue", "21"], &tehas_ports::Write::Prepare)
        .contains("--issue is taken only with a comment's edit"));
    let home = home("journal-write-edit");
    ok_at(&home, 1000, &["poll-begin"]);
    ok_at(
        &home,
        1000,
        &[
            "journal-record",
            "--poll",
            "1000",
            "--write",
            &write_json(&edit),
            "--issue",
            "21",
            "--args",
            "{}",
            "--before",
            "995",
        ],
    );
    let row = &ok(&home, &["journal-open"])["actions"][0];
    assert_eq!(row["kind"], "comment-edit");
    assert_eq!(row["issue"], 21);
    let kept: tehas_ports::Write = serde_json::from_value(row["args"]["write"].clone()).unwrap();
    assert_eq!(kept, edit);
}

#[test]
fn a_write_row_takes_no_kind_no_issue_and_no_body_in_text() {
    let close = write_json(&tehas_ports::Write::Close {
        ticket: ticket(7),
        reason: tehas_ports::CloseReason::Done,
    });
    let rec = |extra: &[&str], write: &str, args: &str| {
        let mut a = vec!["journal-record", "--poll", "1", "--write", write];
        a.extend_from_slice(extra);
        a.extend(["--args", args, "--before", "1"]);
        usage(&a)
    };
    assert!(
        rec(&["--kind", "label-add"], &close, "{}").contains("--kind is not taken with --write")
    );
    assert!(rec(&["--issue", "7"], &close, "{}")
        .contains("--issue is not taken with a write that names its issue"));
    assert!(rec(&[], "[1]", "{}").contains("--write is not a write the journal records"));
    assert!(rec(&[], r#"{"type":"Paint"}"#, "{}")
        .contains("--write is not a write the journal records"));
    // The row keeps a body by its sum alone.
    let note = write_json(&tehas_ports::Write::TicketNote {
        ticket: ticket(7),
        body: tehas_ports::Body::Text("text".into()),
        markers: vec![],
    });
    assert!(rec(&[], &note, "{}").contains("--write is not a write the journal records"));
    assert!(rec(&[], &close, r#"{"write":{}}"#).contains("--args holds a write already"));
}

/// A merge held to its base and a change made a draft or ready are recorded
/// on their change, and given back as they were recorded.
#[test]
fn a_merge_as_and_a_draft_are_rows_of_their_change() {
    let home = home("journal-merge-as");
    ok_at(&home, 8000, &["poll-begin"]);
    let no = tehas_ports::ChangeNo::new(9).unwrap();
    let merge = tehas_ports::Write::MergeAs {
        no,
        head: tehas_ports::CommitId::new("a".repeat(40)).unwrap(),
        base: tehas_ports::Branch::new("main").unwrap(),
        how: tehas_ports::MergeHow::Squash,
        subject: None,
        drop_head: true,
    };
    let draft = tehas_ports::Write::SetDraft { no, draft: true };
    for (write, kind) in [(merge, "change-merge-as"), (draft, "change-draft")] {
        let write = serde_json::to_string(&write).unwrap();
        ok_at(
            &home,
            8000,
            &[
                "journal-record",
                "--poll",
                "8000",
                "--write",
                &write,
                "--args",
                r#"{"repo":"a/b"}"#,
                "--before",
                "7999",
            ],
        );
        let open = ok(&home, &["journal-open"]);
        let row = open["actions"].as_array().unwrap().last().unwrap();
        assert_eq!((&row["kind"], &row["issue"]), (&json!(kind), &json!(9)));
        assert_eq!(
            row["args"]["write"],
            serde_json::from_str::<serde_json::Value>(&write).unwrap()
        );
    }
}

/// An open row says when the same write went again: after it, though that
/// one is settled, or beside it. One of before it that is settled, and
/// another write of the issue, are not the same.
#[test]
fn an_open_row_says_that_its_write_went_again() {
    let home = home("journal-again");
    ok_at(&home, 8000, &["poll-begin"]);
    let sent = |at: i64, state: tehas_ports::State, result: &str| {
        let write = serde_json::to_string(&tehas_ports::Write::Mark {
            ticket: tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
            mark: tehas_ports::Mark::State(state),
        })
        .unwrap();
        let r = ok_at(
            &home,
            at,
            &[
                "journal-record",
                "--poll",
                "8000",
                "--write",
                &write,
                "--args",
                r#"{"repo":"a/b"}"#,
                "--before",
                "7999",
            ],
        );
        let id = r["action"].to_string();
        ok_at(&home, at, &["journal-attempt", "--action", &id]);
        ok_at(
            &home,
            at,
            &["journal-settle", "--action", &id, "--result", result],
        );
    };
    let again = || -> Vec<bool> {
        let open = ok(&home, &["journal-open"]);
        let rows = open["actions"].as_array().unwrap().iter();
        rows.map(|r| r["again"] == json!(true)).collect()
    };
    use tehas_ports::State::{Planning, Running};
    sent(8001, Running, "ok");
    sent(8002, Running, "unknown");
    sent(8003, Planning, "ok");
    assert_eq!(again(), [false]);
    sent(8004, Running, "ok");
    assert_eq!(again(), [true]);
    sent(8005, Running, "unknown");
    assert_eq!(again(), [true, true]);
}

/// Every word a write is recorded by is one of `KINDS`, and no two kinds
/// share one but the two notes and the two edits, as 1.x wrote them. A
/// change's edit has no word, so it is not here.
#[test]
fn each_write_kind_has_its_own_word_in_kinds() {
    use tehas_ports::WriteKind as K;
    let all = [
        K::Mark,
        K::Unmark,
        K::Close,
        K::TicketNote,
        K::FileTicket,
        K::EditTicket,
        K::SetKind,
        K::WaitOn,
        K::StopWaiting,
        K::Assign,
        K::AddPart,
        K::NewTarget,
        K::EditTarget,
        K::SetTarget,
        K::Prepare,
        K::EnsureMark,
        K::OpenBlueprint,
        K::EditBlueprint,
        K::Comment,
        K::EditComment,
        K::OpenChange,
        K::CommentChange,
        K::MarkChange,
        K::UnmarkChange,
        K::CloseChange,
        K::Merge,
        K::MergeAs,
        K::SetDraft,
        K::Propose,
        K::Tag,
    ];
    let mut words: Vec<&str> = all
        .iter()
        .map(|k| crate::journal::word(*k).unwrap_or_else(|| panic!("{k:?} has no word")))
        .collect();
    for w in &words {
        assert!(crate::journal::KINDS.contains(w), "{w}");
    }
    assert_eq!(
        crate::journal::word(K::TicketNote),
        crate::journal::word(K::Comment)
    );
    assert_eq!(
        crate::journal::word(K::EditTicket),
        crate::journal::word(K::EditBlueprint)
    );
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), all.len() - 2);
    assert_eq!(crate::journal::word(K::EditChange), None);
    assert_eq!(crate::journal::word(K::Unknown), None);
}

/// Two writes that undo each other, recorded at the same moment: one row
/// stands, and the other write hears of it. Both on record, each would be
/// sent, and the later to land would win.
#[test]
fn of_two_opposite_writes_recorded_at_once_one_is_on_record() {
    let home = home("journal-opposite");
    ok_at(&home, 1000, &["poll-begin"]);
    let mark = tehas_ports::Mark::State(tehas_ports::State::Running);
    let on = tehas_ports::Write::Mark {
        ticket: ticket(7),
        mark: mark.clone(),
    };
    let off = tehas_ports::Write::Unmark {
        ticket: ticket(7),
        mark,
    };
    let args = r#"{"repo":"example-owner/example-product"}"#;
    let both = std::sync::Barrier::new(2);
    let (home, both) = (&home, &both);
    std::thread::scope(|s| {
        for write in [write_json(&on), write_json(&off)] {
            s.spawn(move || {
                let record = [
                    "journal-record",
                    "--poll",
                    "1000",
                    "--write",
                    &write,
                    "--args",
                    args,
                    "--before",
                    "995",
                ];
                both.wait();
                let _ = call_at(home, 1000, &record);
            });
        }
    });
    let open = ok(home, &["journal-open"]);
    assert_eq!(open["actions"].as_array().unwrap().len(), 1, "{open}");
}
