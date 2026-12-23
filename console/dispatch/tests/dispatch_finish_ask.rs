//! The finish step, an ask on the issue with a marked comment and
//! tehas:finish, run by a real poll with tehas-cycle stubbed. The rules of
//! each ask are the Rust tests of src/finish. The issue answers from the
//! ports' fake, served as the operator's site: a poll of these laws runs
//! no gh.

mod common;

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
            .note(
                71,
                who,
                At::new(epoch("2026-10-01T23:59:00Z")),
                MILLWRIGHT_NOTE,
            )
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
fn a_dry_run_runs_no_finish() {
    let (w, served) = asked("alice");
    w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(w.calls("fake-finish"), "");
    assert!(!w.off(7, Mark::Act(Act::Finish)), "{:?}", w.writes_of(7));
    assert!(replies(&w).is_empty(), "{:?}", w.writes_of(7));
    no_pinned_tool_ran(&w);
}
