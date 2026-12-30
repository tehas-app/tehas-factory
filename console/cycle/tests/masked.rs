//! What the cycle writes of a run's texts, by its functions of each place: a
//! made-up secret of the environment is in none of them, whole or in part, and
//! the words beside it stay.

use serde::Serialize;
use serde_json::json;
use std::sync::Once;
use tehas_core::testdir::TestDir;
use tehas_cycle::{
    progress,
    report::{comments_said, Park},
    runner, Facts,
};

const TWO_LINES: &str = "first-half-4417\nsecond-half-9026";
const SIGNS: &str = "Tr0ub4dor!&3x$zz9";
/// One a step could be named by.
const NAME: &str = "quiet-harbor-lantern";
const PIECES: [&str; 8] = [
    "bolt", "harbor", "first-h", "4417", "second-h", "9026", "Tr0ub", "zz9",
];

/// One longer than what is read past the bound of a text for its own sake,
/// with white space, where a text can be cut.
fn long() -> String {
    let words: Vec<String> = (100..250).map(|n| format!("bolt{n}")).collect();
    words.join(" ")
}

fn secrets() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        std::env::set_var("HOME", "/nonexistent");
        std::env::set_var("MADEUP_SECRET", TWO_LINES);
        std::env::set_var("MADEUP_TOKEN", SIGNS);
        std::env::set_var("MADEUP_KEY", NAME);
        std::env::set_var("MADEUP_PASSWORD", long());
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
            "failedStep": secret, "parkReason": secret, "steps": [{"step": secret}],
            "prState": secret, "handoff": {"channel": secret}});
        let mut text: serde_json::Value = serde_json::from_str(&result(&entry)).unwrap();
        text["buildCommit"] = secret.into();
        text["buildVersion"] = secret.into();
        let o = runner::outcome(&text.to_string(), 7).unwrap();
        clean(&format!("{o:?}"));
        // The comment of a park names the state.
        let made = [
            &o.pr_state,
            &o.handoff_channel,
            &o.build_commit,
            &o.build_version,
        ];
        assert_eq!(made, ["withheld"; 4]);
        let words = [&o.status, &o.failed_step, &o.last_step, &o.park_reason];
        assert_eq!(words, ["withheld"; 4]);
        assert_eq!(o.cap, "withheld");
    }
}

/// The program knows how long the longest value is, and reads so far past the
/// bound of a text that one across it is found whole.
#[test]
fn a_long_secret_across_the_bound_of_a_word_leaves_no_half() {
    secrets();
    let long = long();
    for before in (0..190).step_by(10) {
        let step = format!("{0} {0} {0} {1} {0} and more", long, "x".repeat(before));
        let entry = json!({"failedStep": step});
        let o = runner::outcome(&result(&entry), 7).unwrap();
        clean(&o.failed_step);
    }
}

#[test]
fn a_secret_is_not_in_a_handoff_whatever_its_line_ends_are() {
    secrets();
    for end in ["\n", "\r\n", r"\n", r"\r\n"] {
        let shown = TWO_LINES.replace('\n', end);
        let body = format!("# Work\r\n\n- [ ] login with {shown} refused\n\n```\nx\n```\n");
        let entry = json!({"handoff": {"body": body}});
        let got = runner::outcome(&result(&entry), 7).unwrap().handoff_body;
        let want = "# Work\r\n\n- [ ] login with *** refused\n\n```\nx\n```\n";
        assert_eq!(got, want, "{end:?}");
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
        let read = progress::summary(&log, None);
        clean(&read);
        assert!(read.contains(r#""role":"withheld""#), "{read}");
    }
}

/// What the report and the end's record read of the progress: its words are
/// masked as they came, so no filter and no cut leaves a part of a secret.
#[test]
fn a_secret_is_in_no_word_read_of_the_progress() {
    secrets();
    for secret in [TWO_LINES, SIGNS] {
        for before in [0, 28, 34, 52, 1_990] {
            let words = format!("{}{secret} refused", "x".repeat(before));
            let text = json!({"reason": words, "failure": {"kind": words, "role": words,
                "cause": words}, "roles": [{"role": words, "dispatches": 1}]})
            .to_string();
            let read = runner::progress_fields(Some(&text));
            clean(&read.join("|"));
            assert_eq!(read[4..], ["withheld", "withheld"]);
            let (table, _) = runner::usage(None, Some(&text));
            assert!(table.contains("withheld"), "{table}");
            clean(&table);
        }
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
        assert!(said.contains("withheld"), "{said}");
        clean(&said);
    }
}

/// The comment of a park and its question quote what the report says; their
/// markers stand outside the words and read back.
#[test]
fn a_secret_is_not_in_the_comment_of_a_park() {
    secrets();
    let marker = "<!-- pi-rukas:handoff issue=7 cap=verify-failed:develop -->";
    for end in ["\n", "\r\n"] {
        let words = format!("login {} refused", TWO_LINES.replace('\n', end));
        let park = Park {
            text: words.clone(),
            handoff: words.clone(),
            usage: format!("```\n{words}"),
            marker: marker.into(),
            ..Park::default()
        };
        let comment = park.comment(false, true);
        let (_, question, markers) = park.question_parts(7, false).unwrap();
        assert_eq!(markers.len(), 1);
        for said in [comment, question] {
            clean(&said);
            assert_eq!(said.matches("login *** refused").count(), 3, "{said}");
            assert_eq!(said.lines().next(), Some(marker));
            assert_eq!(said.matches("```").count(), 2, "{said}");
        }
    }
}
