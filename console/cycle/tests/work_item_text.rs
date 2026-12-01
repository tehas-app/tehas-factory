//! The check of an issue's text as its cycle starts.

mod work;

use serde_json::json;
use tehas_core::question::question_marker;
use work::World;

const READ: &str = "Read the old export.";

/// The exit of a start where GitHub gives `text`, with `approved` on record: 2 from the stub runner when it starts, 4 when the texts differ.
fn start(name: &str, approved: &str, text: &str) -> i32 {
    let w = World::new(name);
    w.stub_github();
    w.images_off();
    w.issue_is(text, "NONE", "");
    w.record_is("alice", approved, &[]);
    w.work7().rc
}

#[test]
fn start_runs_on_the_marked_text_and_refuses_a_changed_one() {
    for kind in ["park", "other"] {
        let text = format!("{READ}\n\n{}", question_marker(kind, 7, 1));
        let other = format!("{READ}\n\n{}", question_marker(kind, 7, 2));
        assert_eq!(start("it-1", &text, &text), 2, "{kind}");
        assert_eq!(start("it-2", READ, &text), 4, "{kind}");
        assert_eq!(start("it-3", &text, READ), 4, "{kind}");
        assert_eq!(start("it-4", &text, &other), 4, "{kind}");
    }
    assert_eq!(start("it-5", READ, READ), 2);
}

/// GitHub gives no text as an empty one, as null, or not at all. Each has the
/// sum `printf '' | sha256sum` gives, and other line ends change no sum.
#[test]
fn start_sums_an_absent_text_empty_and_ignores_line_ends() {
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    for body in [Some(json!("")), Some(json!(null)), None] {
        let w = World::new("it-6");
        w.stub_github();
        w.images_off();
        w.issue_is("", "NONE", "");
        let read = std::fs::read_to_string(w.fx.join("issue.json")).unwrap();
        let mut answer: serde_json::Value = serde_json::from_str(&read).unwrap();
        match body {
            Some(b) => answer["body"] = b,
            None => drop(answer.as_object_mut().unwrap().remove("body")),
        }
        w.fx("issue.json", format!("{answer}\n"));
        w.record_is("alice", "Words.", &[]);
        w.record_edit(|r| r["body_sha256"] = json!(empty));
        let r = w.work7();
        assert_eq!(r.rc, 2, "{answer}: {}", r.out);
    }
    assert_eq!(start("it-7", "One.\nTwo.\n", "One.\r\nTwo.\r\n"), 2);
}
