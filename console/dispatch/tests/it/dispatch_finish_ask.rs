//! The finish step, an ask on the issue with a marked comment and
//! tehas:finish, run by a real poll with tehas-cycle stubbed. The rules of
//! each ask are the Rust tests of src/finish. The issue answers from the
//! ports' fake, served as the operator's site: a poll of these laws runs
//! no gh.

use crate::common;

use common::*;
use tehas_ports::{Act, At, FinishResult, Mark, Marker, Write};

/// The id the served fake gives the finish label at first sight, made
/// from the fake's own name for the act, clean of `:` as the store keeps
/// it: the ask's laws pin the label to it.
const FINISH_PIN: &str = "LA_act_finish";

/// The `tehas:finish` label of the served fake, with the board answering
/// it by [`FINISH_PIN`].
fn finish_mark(world: &tehas_ports::fake::World) -> Mark {
    let m = Mark::Act(Act::Finish);
    world.board_id(&m, FINISH_PIN);
    m
}

/// The marked comment of the ask: the flaky-test line the millwright left
/// a minute before the label.
const MILLWRIGHT_NOTE: &str = "<!-- tehas:millwright issue=7 action=finish -->\n\
    The flaky test in other.rs failed, not the change.";

/// Issue 7 carries tehas:finish from `who`, and `who` wrote the marked
/// comment a minute before. Its body is "Words.", and alice approved a
/// cycle of it. The finish prints the URL, or the line of finish-refuses.
fn asked(who: &str) -> (World, tehas_adapter_api::serve::Served) {
    asked_after(who, "2026-10-01T23:59:00Z")
}

/// The same, with the comment written at `noted`.
fn asked_after(who: &str, noted: &str) -> (World, tehas_adapter_api::serve::Served) {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let finish = finish_mark(&site);
    let applied = credited_mark(
        &site,
        finish.clone(),
        who,
        epoch("2026-10-02T00:00:00Z"),
        FINISH_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(finish)
            .note(71, who, At::new(epoch(noted)), MILLWRIGHT_NOTE)
            .seeded(applied)
    });
    let (w, served) = served_world(&world, "finish-ask", 1);
    pins_saved(&w, &[("tehas:finish", FINISH_PIN)]);
    w.stub(
        "fake-finish",
        r#"if [ -s "$T/fx/finish-refuses" ]; then
  echo "tehas-cycle: finish: #$2: $(cat "$T/fx/finish-refuses")" >&2; exit 1; fi
echo "https://github.com/acme/widget/pull/90""#,
    );
    w.env("TEHAS_FINISH_CMD", "fake-finish");
    w.past(7, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    (w, served)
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

#[test]
fn a_paused_factory_runs_no_finish() {
    let (w, served) = asked("alice");
    w.pause_flag(r#"{"by":"boss","at":"2026-10-15T10:00:00Z","reason":"weekend"}"#);
    w.poll();
    drop(served);
    assert_eq!(w.calls("fake-finish"), "");
    assert!(!w.off(7, Mark::Act(Act::Finish)), "{:?}", w.writes_of(7));
    assert!(replies(&w).is_empty(), "{:?}", w.writes_of(7));
    no_pinned_tool_ran(&w);
}

#[test]
fn a_dry_run_runs_no_finish_and_says_the_one_it_would_run() {
    let (w, served) = asked("alice");
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    has(
        &r.out,
        "would take tehas:finish off #7, finish it, which may open its pull request, and say there how that ended, asked by alice (label): ",
    );
    assert_eq!(w.calls("fake-finish"), "");
    assert!(!w.off(7, Mark::Act(Act::Finish)), "{:?}", w.writes_of(7));
    assert!(replies(&w).is_empty(), "{:?}", w.writes_of(7));
    no_pinned_tool_ran(&w);
}

/// The comment is an hour old, so the ask is refused: a poll takes the label off
/// and says why, and a dry one says both and does neither.
#[test]
fn a_dry_run_says_what_a_refused_ask_would_write() {
    let (w, served) = asked_after("alice", "2026-10-01T23:00:00Z");
    let r = w.dispatch(&["--dry-run"]);
    has(&r.out, "would take tehas:finish off #7\n");
    has(
        &r.out,
        "would say on #7: Tehas took `tehas:finish` off this issue and finished nothing: ",
    );
    assert!(!w.off(7, Mark::Act(Act::Finish)), "{:?}", w.writes_of(7));
    assert!(replies(&w).is_empty(), "{:?}", w.writes_of(7));
    w.poll();
    drop(served);
    assert!(w.off(7, Mark::Act(Act::Finish)), "{:?}", w.writes_of(7));
    let sent: Vec<FinishResult> = replies(&w).into_iter().map(|(result, _)| result).collect();
    assert_eq!(sent, [FinishResult::Refused]);
    no_pinned_tool_ran(&w);
}
