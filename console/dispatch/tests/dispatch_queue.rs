//! tehas:blocked, the demand and the fault of a sandbox that cannot push,
//! where the poll's process says more than its decision: what gh is asked,
//! the store's record of a start, the files the poll writes, the console
//! that reads them and the push probe.

mod common;

use common::*;
use serde_json::{json, Value};

/// One comment, written at second `id` (10-59), edited by `editor` when
/// one is named (bnote).
fn bnote(id: u64, author: &str, body: &str, editor: &str) -> Value {
    let ed = !editor.is_empty();
    json!({"databaseId": id, "author": {"login": author}, "body": body,
        "createdAt": format!("2026-10-01T01:00:{id}Z"),
        "lastEditedAt": if ed { json!("2026-10-01T02:00:00Z") } else { Value::Null },
        "editor": if ed { json!({"login": editor}) } else { Value::Null }})
}

fn notes(w: &World, n: u64, list: &[Value]) {
    w.fx_json(
        &format!("comments-{n}.json"),
        &json!({"data": {"repository": {"issue": {"comments": {"nodes": list}}}}}),
    );
}

/// The blockers as GitHub gives them, each in its slot, in the order the
/// question asks them; an empty state is a number it does not know.
fn states(w: &World, list: &[(u64, &str)]) {
    let mut repo = serde_json::Map::new();
    for (k, (n, s)) in list.iter().enumerate() {
        let v = if s.is_empty() {
            Value::Null
        } else {
            json!({"__typename": "Issue", "number": n, "state": s})
        };
        repo.insert(format!("s{k}"), v);
    }
    w.fx_json("blockers.json", &json!({"data": {"repository": repo}}));
}

/// The issue carries tehas:blocked and these labels, and no tehas:ready.
fn alone(w: &World, n: u64, labels: &[&str]) {
    w.fx("ready.json", "[]");
    let mut all = vec![json!({"name": "tehas:blocked"})];
    all.extend(labels.iter().map(|l| json!({"name": l})));
    w.fx_json("blocked.json", &json!([{"number": n, "labels": all}]));
}

/// tehas:blocked by `login` is the issue's only label event.
fn blocked_by(w: &World, n: u64, login: &str) {
    w.fx_json(
        &format!("events-{n}.json"),
        &json!([{"event": "labeled", "label": {"name": "tehas:blocked"},
            "actor": {"login": login}, "created_at": "2026-10-01T00:01:00Z"}]),
    );
}

#[test]
fn tehas_blocked_alone_from_the_millwright_holds_the_issue_but_does_not_start_it() {
    let w = World::new("queue-alone-millwright");
    w.slots(1, &[]);
    alone(&w, 7, &[]);
    blocked_by(&w, 7, "tehas-bot");
    notes(
        &w,
        7,
        &[bnote(10, "tehas-bot", "<!-- tehas:blocked by=12 -->", "")],
    );
    states(&w, &[(12, "CLOSED")]);
    w.poll();
    assert_eq!(w.started(), "");
    lacks(&w.gh(), "issue edit 7 ");
}

// The fault of a minute ago is well inside the ten minutes the poll holds
// on; one of an hour ago is past the wait, so the poll asks the sandbox
// again.
