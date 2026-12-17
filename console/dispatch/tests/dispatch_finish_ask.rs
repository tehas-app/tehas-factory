//! The finish step, an ask on the issue with a marked comment and
//! tehas:finish, run by a real poll with tehas-cycle stubbed. The rules of
//! each ask are the Rust tests of src/finish.

mod common;

use common::*;
use serde_json::json;
use tehas_ports::{Act, FinishResult, Mark, Marker, Write};

/// Issue 7 carries tehas:finish from `who`, and `who` wrote the marked
/// comment a minute before. Its body is "Words.", and alice approved a cycle
/// of it. The finish prints the URL, or the line of finish-refuses.
fn asked(who: &str) -> World {
    let w = World::new("finish-ask");
    w.stub(
        "fake-finish",
        r#"if [ -s "$T/fx/finish-refuses" ]; then
  echo "tehas-cycle: finish: #$2: $(cat "$T/fx/finish-refuses")" >&2; exit 1; fi
echo "https://github.com/acme/widget/pull/90""#,
    );
    w.env("TEHAS_FINISH_CMD", "fake-finish");
    w.slots(1, &[]);
    w.fx("ready.json", "[]");
    w.fx(
        "work-7.json",
        r#"{"number":7,"state":"open","labels":[{"name":"tehas:finish"}]}"#,
    );
    words_of_seven(&w, "Words.");
    w.fx_json(
        "events-7.json",
        &json!([{"event": "labeled", "label": {"name": "tehas:finish"}, "actor": {"login": who},
            "created_at": "2026-10-02T00:00:00Z"}]),
    );
    w.fx_json(
        "icomments-7.json",
        &json!([icomment(71, who, "2026-10-01T23:59:00Z", "2026-10-01T23:59:00Z",
            "<!-- tehas:millwright issue=7 action=finish -->\nThe flaky test in other.rs failed, not the change.")]),
    );
    w.past(7, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    w
}

/// The finish replies the poll sent on #7, by the result of the marker
/// typed beside each text, with the state of its row.
fn replies(w: &World) -> Vec<(FinishResult, String)> {
    w.sent(7)
        .into_iter()
        .filter_map(|(write, state)| match write {
            Write::TicketNote { markers, .. } => match markers.as_slice() {
                [Marker::Finish(m)] if !m.by_poll => Some((m.result, state)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn words_of_seven(w: &World, body: &str) {
    w.fx_json(
        "edit-7.json",
        &json!({"data": {"repository": {"issue": {"lastEditedAt": null, "editor": null,
            "body": body, "title": "Seven"}}}}),
    );
}

#[test]
fn a_paused_factory_runs_no_finish() {
    let w = asked("alice");
    w.pause_flag(r#"{"by":"boss","at":"2026-10-15T10:00:00Z","reason":"weekend"}"#);
    w.poll();
    assert_eq!(w.calls("fake-finish"), "");
    assert!(!w.off(7, Mark::Act(Act::Finish)), "{:?}", w.writes_of(7));
    assert!(replies(&w).is_empty(), "{:?}", w.writes_of(7));
}

#[test]
fn a_dry_run_runs_no_finish() {
    let w = asked("alice");
    w.dispatch(&["--dry-run"]);
    assert_eq!(w.calls("fake-finish"), "");
    assert!(!w.off(7, Mark::Act(Act::Finish)), "{:?}", w.writes_of(7));
    assert!(replies(&w).is_empty(), "{:?}", w.writes_of(7));
}
