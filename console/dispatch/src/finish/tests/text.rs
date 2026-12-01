//! The finish and the issue's text, as GitHub gives it.

use super::*;
use tehas_core::question::question_marker;

const MILLWRIGHT: &str = "acme-millwright[bot]";
const PARK: &str = "park";
const OTHER: &str = "other";

fn marked(kind: &str) -> String {
    format!("{BODY}\n\n{}", question_marker(kind, 7, 1))
}

fn sum(text: &str) -> String {
    tehas_core::sum::sha256_hex(text.as_bytes())
}

/// The millwright's ask, with `approved` on record, `text` as the issue's
/// text and `editor` as its last editor, if any.
fn asked(approved: &str, text: &str, editor: Option<&str>) -> Ask {
    let mut a = ask(MILLWRIGHT);
    let mut record = super::approved();
    record["body_sha256"] = json!(sum(approved));
    a.approval = Ok(Some(record));
    a.edit["rawBody"] = json!(text);
    if let Some(who) = editor {
        let at = "2026-10-31T00:00:00Z";
        let editor = json!({"login": who});
        a.edit["lastEditedAt"] = json!(at);
        a.edit["userContentEdits"] =
            json!({"totalCount": 1, "nodes": [{"editedAt": at, "editor": editor}]});
        a.edit["editor"] = editor;
    }
    a
}

/// `a` with no `rawBody`.
fn no_key(mut a: Ask) -> Ask {
    a.edit.as_object_mut().unwrap().remove("rawBody");
    a
}

/// `a` with `rawBody` null.
fn null(mut a: Ask) -> Ask {
    a.edit["rawBody"] = json!(null);
    a
}

/// The step over the asks as they are.
fn stepped(asks: &[Ask]) -> Fake {
    let mut f = Fake::default();
    let mut issues = serde_json::Map::new();
    for a in asks {
        let Events::Read(v) = &a.events else {
            continue;
        };
        let events: Vec<Value> = v
            .iter()
            .map(|e| {
                json!({"event": e.event, "label": {"name": e.label},
                    "actor": {"login": e.actor}, "created_at": e.at})
            })
            .collect();
        let work = json!({"labels": [{"name": LABEL}]});
        issues.insert(a.n.to_string(), json!({"events": events, "work": work}));
    }
    let snap = json!({ "issues": issues });
    step(&settings(), &credits_of(&snap.to_string()), asks, &mut f);
    f
}

fn finishes(a: Ask) {
    let f = stepped(&[a]);
    assert_eq!(f.finished.len(), 1, "{:?}", f.lines);
    assert_eq!(f.unlabelled, [7]);
}

/// One line is logged, and nothing else is done.
fn waits(a: Ask) {
    let f = stepped(&[a]);
    assert!(f.unlabelled.is_empty(), "{:?}", f.lines);
    assert!(f.finished.is_empty() && f.said.is_empty() && f.acted.is_empty());
    let line = format!("wait #7: {LABEL} waits: its text could not be read");
    assert_eq!(f.lines, [line]);
}

fn refuses(a: Ask, why: &str) {
    let f = stepped(&[a]);
    assert!(f.finished.is_empty(), "{:?}", f.lines);
    assert_eq!(f.unlabelled, [7]);
    assert!(f.lines[0].contains(why), "{:?}", f.lines);
}

#[test]
fn the_fill_copies_the_raw_text_onto_the_edit() {
    let cases = [
        (json!({"body": "a\r\nb"}), json!("a\r\nb")),
        (json!({"body": 42}), json!(42)),
        (json!({"body": null}), json!("")),
        (json!({"title": "T"}), json!("")),
        (json!({"body": "b", "rawBody": null}), json!(null)),
        (json!({"body": "b", "rawBody": "a"}), json!("a")),
    ];
    for (edit, want) in cases {
        let said = edit.to_string();
        let a = filled(Ask {
            edit,
            ..ask(MILLWRIGHT)
        });
        assert_eq!(a.edit["rawBody"], want, "{said}");
    }
    for edit in [json!({}), json!({"failed": true}), json!(null)] {
        let a = filled(Ask {
            edit: edit.clone(),
            ..ask(MILLWRIGHT)
        });
        assert_eq!(a.edit, edit);
    }
}

#[test]
fn finish_completes_a_park_marker_text_as_approved() {
    finishes(asked(&marked(PARK), &marked(PARK), None));
}

#[test]
fn finish_completes_another_marker_text_as_approved() {
    finishes(asked(&marked(OTHER), &marked(OTHER), None));
}

/// The adapter would not give this pair. It tests which text the rule reads.
#[test]
fn finish_accepts_the_rendered_text_of_a_crlf_raw_text() {
    let mut a = asked("One.\nTwo.", "One.\r\nTwo.", None);
    a.edit["body"] = json!("One.\nTwo.");
    finishes(a);
}

#[test]
fn finish_refuses_a_moved_park_text_after_its_editor() {
    let a = asked(BODY, &marked(PARK), Some("alice"));
    refuses(a, "its text is not the text alice approved");
}

#[test]
fn finish_refuses_a_moved_other_text_after_its_editor() {
    let a = asked(BODY, &marked(OTHER), Some("alice"));
    refuses(a, "its text is not the text alice approved");
}

#[test]
fn finish_refuses_a_moved_text_from_another_person() {
    for kind in [PARK, OTHER] {
        let a = asked(BODY, &marked(kind), Some("carol"));
        refuses(a, "the millwright may not ask it");
    }
}

#[test]
fn a_park_waits_when_the_raw_text_is_null() {
    waits(null(asked(&marked(PARK), "", None)));
}

#[test]
fn a_plain_text_waits_when_the_raw_text_is_null() {
    waits(null(asked(BODY, "", None)));
}

#[test]
fn a_park_waits_when_the_raw_key_is_gone() {
    waits(no_key(asked(&marked(PARK), "", None)));
}

#[test]
fn a_plain_text_waits_when_the_raw_key_is_gone() {
    waits(no_key(asked(BODY, "", None)));
}

#[test]
fn a_plain_text_waits_when_the_raw_text_is_not_text() {
    let mut a = asked(BODY, "", None);
    a.edit["rawBody"] = json!(42);
    waits(a);
}

#[test]
fn an_empty_body_waits_when_the_raw_text_is_not_text() {
    let mut a = asked("", "", None);
    a.edit["body"] = json!("");
    a.edit["rawBody"] = json!(42);
    waits(a);
}

#[test]
fn the_wait_keeps_the_label_and_a_later_finish_clears_it() {
    let f = stepped(&[null(asked(&marked(PARK), "", None))]);
    assert!(f.unlabelled.is_empty(), "{:?}", f.lines);
    finishes(asked(&marked(PARK), &marked(PARK), None));
}

#[test]
fn a_waiting_ask_does_not_stop_another_ask() {
    for first in [null(asked(BODY, "", None)), no_key(asked(BODY, "", None))] {
        let mut next = ask("bob");
        next.n = 8;
        let mark = marker(8);
        let said = format!("{mark}\n{REASON}");
        next.comments = comments(vec![comment("bob", "2026-11-01T09:58:00Z", &said)]);
        let f = stepped(&[first, next]);
        assert_eq!(f.finished, [(8, REASON.to_string())], "{:?}", f.lines);
        assert_eq!(f.unlabelled, [8]);
    }
}

#[test]
fn a_person_ask_finishes_though_the_raw_text_is_gone() {
    let person = || ask("bob");
    let mut other = person();
    other.edit["rawBody"] = json!(42);
    for a in [null(person()), no_key(filled(person())), other] {
        let f = stepped(&[a]);
        assert_eq!(f.finished, [(7, REASON.to_string())], "{:?}", f.lines);
        assert_eq!(f.unlabelled, [7]);
    }
}

#[test]
fn the_other_checks_are_made_before_the_text() {
    for missing in [null, no_key] {
        let mut a = missing(asked(BODY, "", None));
        a.running = true;
        refuses(a, "a cycle of it is running");
        let mut a = missing(asked(BODY, "", None));
        a.comments = comments(vec![]);
        refuses(a, "no comment of acme-millwright");
        let mut a = missing(asked(BODY, "", None));
        a.approval = Ok(None);
        refuses(a, "no person approved a cycle of it");
    }
}

#[test]
fn an_edited_plain_waits_when_the_raw_text_is_null() {
    waits(null(asked(BODY, "", Some("carol"))));
}

#[test]
fn an_edited_plain_waits_when_the_raw_key_is_gone() {
    waits(no_key(asked(BODY, "", Some("carol"))));
}

/// An ask whose issue was renamed after the approval.
fn renamed() -> Ask {
    let mut a = asked(BODY, "", None);
    let Events::Read(events) = &mut a.events else {
        unreachable!()
    };
    let event = Event {
        event: "renamed".into(),
        label: String::new(),
        actor: "carol".into(),
        at: Some("2026-10-31T00:00:00Z".into()),
    };
    events.insert(0, event);
    a
}

#[test]
fn a_renamed_issue_waits_when_the_raw_text_is_null() {
    waits(null(renamed()));
}

#[test]
fn a_renamed_issue_waits_when_the_raw_key_is_gone() {
    waits(no_key(renamed()));
}

/// An ask whose edit history was not read.
fn unread_history() -> Ask {
    let mut a = asked(BODY, "", Some("alice"));
    a.edit["userContentEdits"] = json!({"failed": true});
    a
}

#[test]
fn an_unreadable_history_waits_when_the_raw_text_is_null() {
    waits(null(unread_history()));
}

#[test]
fn an_unreadable_history_waits_when_the_raw_key_is_gone() {
    waits(no_key(unread_history()));
}

/// The approval was taken before the site kept its own text: the sum on
/// record is the rendered text, and the raw text holds its marker.
#[test]
fn finish_completes_an_old_form_approval_on_a_marked_body() {
    finishes(asked(BODY, &marked(PARK), None));
}
