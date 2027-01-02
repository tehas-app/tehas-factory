//! What a comment says of a run's end reads as one line.

use serde::Serialize;
use serde_json::json;
use tehas_core::{question::q_clean, testdir::TestDir};
use tehas_cycle::{progress, report::comments_said, runner, Facts};

fn result(issue: impl Serialize) -> String {
    json!({"schemaVersion": runner::RESULT_SCHEMA, "issues": [issue]}).to_string()
}

/// The reason as the summary keeps it and the comment gives it.
fn reason(raw: &str) -> String {
    let dir = TestDir::new("reason-line");
    let (log, file) = (dir.join("run.jsonl"), dir.join("result.json"));
    let issue =
        json!({"issue": 7, "status": "failed", "failure": {"kind": "tool", "message": raw}});
    std::fs::write(&log, "").unwrap();
    std::fs::write(&file, result(issue)).unwrap();
    let summary = progress::summary(&log, Some((&file, 7)));
    q_clean(&runner::progress_fields(Some(&summary))[1], 60_000)
}

/// What the comment says of the comments the runner did not read.
fn unread(raw: &str) -> String {
    let issue = json!({"issue": 7, "status": "failed", "comments": {"read": false, "reason": raw}});
    let facts = json!({"issue": 7, "repo": "acme/widget", "home": "/home/tehas", "rc": 10,
        "started": 1000, "now": 2000, "signalled": false, "start": {"attempt": 1},
        "files": {"comments": "native", "result.json": result(issue)},
        "approval": {"current": {"used_by": 1, "how": "reply",
            "input": {"retry_context": ["a comment"]}}}});
    let said = q_clean(&comments_said(&Facts::from_json(&facts).unwrap()), 60_000);
    let (_, why) = said.split_once("was given: ").unwrap();
    why.trim_end_matches('.').to_string()
}

#[test]
fn a_reason_reads_as_one_line() {
    std::env::set_var("HOME", "/nonexistent");
    std::env::set_var("MADEUP_TOKEN", "OTHERTOKENYJ5528Q3");
    // The second road gives the first line alone, the first road all of them.
    // The second leaves a control character out, and the mask reads it so.
    for (raw, want, first) in [
        (
            "push OTHERTOKENY\u{7}J5528Q3 by the site",
            "withheld",
            "push  by the site",
        ),
        (
            "push OTHERTOKENY\nJ5528Q3 by the site",
            "withheld",
            "withheld",
        ),
        (
            "push refused\nby the\tsite",
            "push refused by the site",
            "push refused",
        ),
        (
            "bash: line 3: DEPLOY_TOKEN: unbound variable",
            "bash: line 3: DEPLOY_TOKEN:  ***",
            "bash: line 3: DEPLOY_TOKEN:  ***",
        ),
        (
            "invalid token: signature has expired",
            "invalid token:  *** expired",
            "invalid token:  *** expired",
        ),
        (
            "cat: a.txt: No such file or directory",
            "cat: a.txt: No such file or directory",
            "cat: a.txt: No such file or directory",
        ),
        (
            "develop: no answer in 3600 s, stopped",
            "develop: no answer in 3600 s, stopped",
            "develop: no answer in 3600 s, stopped",
        ),
        (
            "error: failed to push\nhint: fetch first",
            "error: failed to push hint: fetch first",
            "error: failed to push",
        ),
        (
            "push OTHERTOKENYJ5528Q3 by\nthe site",
            "push  by the site",
            "push  by",
        ),
    ] {
        assert_eq!(reason(raw), want, "{raw:?}");
        assert_eq!(unread(raw), first, "{raw:?}");
    }
}
