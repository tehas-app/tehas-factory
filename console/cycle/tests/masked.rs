//! What the cycle writes of a run's texts, by its functions of each place: a
//! made-up secret of the environment is in none of them, whole or in part, and
//! the words beside it stay.

use serde::Serialize;
use serde_json::json;
use std::sync::Once;
use tehas_core::testdir::TestDir;
use tehas_cycle::{progress, report::comments_said, runner, Facts};

const TWO_LINES: &str = "first-half-4417\nsecond-half-9026";
const SIGNS: &str = "Tr0ub4dor!&3x$zz9";
/// One a step could be named by.
const NAME: &str = "quiet-harbor-lantern";
const PIECES: [&str; 7] = [
    "harbor", "first-h", "4417", "second-h", "9026", "Tr0ub", "zz9",
];

fn secrets() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        std::env::set_var("HOME", "/nonexistent");
        std::env::set_var("MADEUP_SECRET", TWO_LINES);
        std::env::set_var("MADEUP_TOKEN", SIGNS);
        std::env::set_var("MADEUP_KEY", NAME);
    });
}

fn clean(text: &str) {
    for piece in PIECES {
        assert!(!text.contains(piece), "{piece} is in {text}");
    }
}

fn result(entry: impl Serialize) -> String {
    let mut issue = json!({"issue": 7, "status": "handoff"});
    for (key, value) in json!(entry).as_object().unwrap() {
        issue[key] = value.clone();
    }
    json!({"schemaVersion": runner::RESULT_SCHEMA, "issues": [issue]}).to_string()
}

#[test]
fn a_secret_is_in_no_word_of_the_outcome() {
    secrets();
    for secret in [TWO_LINES, SIGNS] {
        let entry = json!({"status": secret, "cap": format!("step-failed:{secret}"),
            "failedStep": secret, "parkReason": secret, "steps": [{"step": secret}]});
        let text = result(&entry);
        let o = runner::outcome(&text, 7).unwrap();
        clean(&format!("{o:?}"));
        let words = [&o.status, &o.failed_step, &o.last_step, &o.park_reason];
        assert_eq!(words, ["withheld"; 4]);
        assert_eq!(o.cap, "step-failed:");
    }
}

#[test]
fn a_secret_across_the_end_of_a_handoff_leaves_no_half() {
    secrets();
    for before in 29_960..30_001 {
        let body = format!("{}{TWO_LINES} and more", "x".repeat(before));
        let entry = json!({"handoff": {"body": body}});
        let text = result(&entry);
        clean(&runner::outcome(&text, 7).unwrap().handoff_body);
    }
}

#[test]
fn a_secret_is_not_in_the_last_step_of_a_stream() {
    secrets();
    let line = |step: &str| {
        let line = json!({"v": 1, "kind": "step-started", "issue": 7, "event": {"step": step}});
        format!("{line}\n")
    };
    assert_eq!(runner::run(&line("develop"), 7).step, "develop");
    assert_eq!(runner::run(&line(NAME), 7).step, "withheld");
}

#[test]
fn a_secret_is_not_in_the_summary_of_the_progress() {
    secrets();
    let dir = TestDir::new("cycle-masked-summary");
    let (log, file) = (dir.join("run.jsonl"), dir.join("result.json"));
    for (secret, before) in [(TWO_LINES, 0), (SIGNS, 0), (TWO_LINES, 3_990)] {
        let why = format!("{}{secret} refused", "x ".repeat(before / 2));
        let entry = json!({"status": "aborted", "error": why,
            "failure": {"kind": secret, "cause": why, "message": why, "role": secret}});
        std::fs::write(&file, result(&entry)).unwrap();
        let done = json!({"v": 1, "kind": "dispatch-completed", "issue": 7,
            "event": {"role": secret, "step": "develop", "usage": {"turns": 1}, "ms": 5}});
        std::fs::write(&log, format!("{done}\n")).unwrap();
        clean(&progress::summary(&log, Some((&file, 7))));
        clean(&progress::summary(&log, None));
    }
}

#[test]
fn a_secret_is_not_in_why_the_comments_were_not_read() {
    secrets();
    for before in [0, 180, 190] {
        let reason = format!("{}{TWO_LINES}", "x ".repeat(before / 2));
        let entry = json!({"comments": {"read": false, "reason": reason}});
        let facts = json!({"issue": 7, "repo": "acme/widget", "home": "/home/tehas", "rc": 10, "started": 1000, "now": 2000, "signalled": false, "start": {"attempt": 1},
            "files": {"comments": "native",
                "result.json": result(&entry)},
            "approval": {"current": {"used_by": 1, "how": "reply",
                "input": {"retry_context": ["a comment"]}}}});
        let said = comments_said(&Facts::from_json(&facts).unwrap());
        assert!(
            said.contains(if before == 0 { "withheld" } else { "x x" }),
            "{said}"
        );
        clean(&said);
    }
}
