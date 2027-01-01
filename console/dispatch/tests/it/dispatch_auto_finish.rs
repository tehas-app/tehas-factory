//! The poll finishes a cycle whose push or pull request failed on the code
//! host's side, from the record the cycle left (console/cycle/tests/
//! cycle_end_failed.rs), with tehas-cycle finish stubbed. The rules of the
//! tries are the Rust tests of src/auto_finish.rs. The issue answers from
//! the ports' fake, served as the operator's site.

use crate::common;

use common::*;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use tehas_ports::{Act, At, CloseReason, FinishResult, Mark, Marker, State, Write};

/// The id the served fake gives the finish label at first sight, made
/// from the fake's own name for the act, clean of `:` as the store keeps
/// it: the ask's laws pin the label to it.
const FINISH_PIN: &str = "LA_act_finish";

/// The `tehas:finish` label of the served fake, with the board answering
/// it by [`FINISH_PIN`]: the table's own name for the act, as the served
/// site spells it, so the host's word map answers the same mark the
/// ticket carries.
fn finish_mark(world: &tehas_ports::fake::World) -> Mark {
    let m = Mark::Act(Act::Finish);
    world.board_id(&m, FINISH_PIN);
    m
}

fn record(w: &World) -> PathBuf {
    w.cycles_dir().join("7.end-failed.json")
}

fn read_record(w: &World) -> Value {
    serde_json::from_str(&fs::read_to_string(record(w)).unwrap()).unwrap()
}

/// The host of a stopped cycle: `fake-finish` standing in for
/// tehas-cycle finish, and the record of the failure a minute ago with
/// `why`, the code host's fault or not, as the host saw it fail when
/// `host`. The finish prints the URL, or the line of finish-says after
/// that of finish-said.
fn stopped_host(w: &World, step: &str, github: bool, why: &str, host: bool) {
    w.stub(
        "fake-finish",
        r#"if [ -s "$T/fx/finish-says" ]; then
  if [ -s "$T/fx/finish-said" ]; then
    echo "tehas-cycle: finish: #$2: the command said: $(cat "$T/fx/finish-said")" >&2; fi
  echo "tehas-cycle: finish: #$2: $(cat "$T/fx/finish-says")" >&2; exit 1; fi
echo "https://github.com/acme/widget/pull/90""#,
    );
    w.env("TEHAS_FINISH_CMD", "fake-finish");
    fs::create_dir_all(w.cycles_dir()).unwrap();
    let at = tehas_core::time::now() - 60;
    let r = json!({"issue": 7, "attempt": 1, "step": step, "adapter": github, "host": host,
        "why": why, "at": at, "tries": [], "stopped": "", "said": false});
    fs::write(record(w), format!("{r}\n")).unwrap();
}

/// The site: issue 7 parked and open, its text as the laws read it.
fn parked_site() -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new()
        .named("acme/widget")
        .ticket(7, |t| {
            t.title("Seven")
                .text(common::WORDS)
                .mark(Mark::State(State::NeedsPerson))
                .seeded(approved_event())
                .seeded(taken_event())
        });
    ready_known(&world);
    world
}

/// The world of a stopped cycle: issue 7 parked on the served site, and the
/// host of `stopped_host`. Keep the returned site alive to just after the
/// last poll.
fn stopped(
    step: &str,
    github: bool,
    why: &str,
    host: bool,
) -> (
    World,
    tehas_adapter_api::serve::Served,
    tehas_ports::fake::World,
) {
    let world = parked_site();
    let (w, served) = served_world(&world, "auto-finish", 1);
    stopped_host(&w, step, github, why, host);
    pin_ready(&w);
    (w, served, world)
}

/// Eleven minutes pass: the failure and every try are moved back.
fn later(w: &World) {
    let mut r = read_record(w);
    r["at"] = json!(r["at"].as_i64().unwrap() - 660);
    let tries: Vec<Value> = r["tries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!(t.as_i64().unwrap() - 660))
        .collect();
    r["tries"] = json!(tries);
    fs::write(record(w), format!("{r}\n")).unwrap();
}

/// The poll's finish replies on #7, by the result of the marker typed
/// beside each text.
fn replies(w: &World) -> Vec<FinishResult> {
    w.writes_of(7)
        .into_iter()
        .filter_map(|write| match write {
            Write::TicketNote { markers, .. } => match markers.as_slice() {
                [Marker::Finish(m)] if m.by_poll => Some(m.result),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Whether a note the site took on #7 holds `text`.
fn said(world: &tehas_ports::fake::World, text: &str) -> bool {
    said_of(world, 7).iter().any(|b| b.contains(text))
}

fn finishes(w: &World) -> usize {
    count_lines(&w.calls("fake-finish"), "finish 7 ")
}

#[test]
fn a_dry_run_says_the_finish_of_a_failed_push_and_leaves_its_record() {
    let (w, served, world) = stopped("push", true, "the site was busy", true);
    w.t_ended(7, "alice", "approved", &[]);
    let before = read_record(&w);
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "would finish #7 on its own, try 1 of 3, which may open its pull request, and say there what came of it: its push failed on the code host's side (the site was busy)",
    );
    assert_eq!(w.calls("fake-finish"), "");
    assert!(replies(&w).is_empty() && said_of(&world, 7).is_empty());
    assert_eq!(read_record(&w), before);
    no_pinned_tool_ran(&w);
}

#[test]
fn a_push_that_failed_502_once_is_finished_on_the_next_poll() {
    let (w, served, world) = stopped("push", true, "HTTP 502", true);
    // The finished cycle ran on alice's proven approval: what the poll's
    // own finish now rests on.
    w.t_ended(7, "alice", "approved", &[]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &w.calls("fake-finish"),
        &format!(
            "finish 7 --home {} --repo acme/widget --default main --reason The cycle stopped because its push failed on the code host's side (HTTP 502). The poll finished it from the kept workspace on its own, try 1 of 3.",
            w.home.display()
        ),
    );
    assert_eq!(replies(&w), [FinishResult::Opened]);
    assert!(
        said(&world, "https://github.com/acme/widget/pull/90"),
        "{:?}",
        said_of(&world, 7)
    );
    has(&r.out, "auto-finish #7: opened https://github.com/acme/widget/pull/90, try 1 of 3: its push failed on the code host's side (HTTP 502)");
    assert!(!record(&w).exists());
    assert_eq!(w.calls("fake-start"), "");
    // The wiring: one note of the ports, done, and no gh ran. What the
    // site was asked for the comments is the served read's own business.
    let notes: Vec<_> = w
        .sent(7)
        .into_iter()
        .filter(|(write, _)| matches!(write, Write::TicketNote { .. }))
        .collect();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].1, "done");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_pull_request_the_finish_times_out_on_three_times_stops_after_3_tries_and_is_left_for_the_ask()
{
    let (w, served, world) = stopped("pr", true, "HTTP 429", true);
    // The finished cycle ran on alice's proven approval: what the poll's
    // own finish now rests on.
    w.t_ended(7, "alice", "approved", &[]);
    // The stub stands in for a finish the bound ended: the line a timed-out
    // finish leaves, so the poll counts the try and asks again. The words a
    // refusal says name nothing.
    w.fx(
        "finish-says",
        "tehas-cycle finish did not end within 600 seconds\n",
    );
    let r = w.poll();
    has(
        &r.out,
        "auto-finish #7: try 1 of 3 failed on the code host's side: tehas-cycle finish did not end within 600 seconds",
    );
    assert_eq!(read_record(&w)["tries"].as_array().unwrap().len(), 1);
    // Too soon for the second.
    w.poll();
    assert_eq!(finishes(&w), 1);
    later(&w);
    w.poll();
    assert_eq!(finishes(&w), 2);
    assert!(replies(&w).is_empty(), "{:?}", replies(&w));
    later(&w);
    let r = w.poll();
    assert_eq!(finishes(&w), 3);
    let rec = read_record(&w);
    assert_eq!(rec["tries"].as_array().unwrap().len(), 3);
    assert_eq!(rec["said"], json!(true));
    assert!(rec["stopped"]
        .as_str()
        .unwrap()
        .starts_with("3 tries failed"));
    let stopped_once = |w: &World| {
        replies(w)
            .iter()
            .filter(|r| **r == FinishResult::Stopped)
            .count()
    };
    assert_eq!(stopped_once(&w), 1);
    assert!(
        said(&world, "It waits for `tehas:finish`"),
        "{:?}",
        said_of(&world, 7)
    );
    has(&r.out, "auto-finish #7: stopped: 3 tries failed");
    later(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(finishes(&w), 3);
    assert_eq!(stopped_once(&w), 1);
    no_pinned_tool_ran(&w);
    lacks(&r.out, "gh ");
}

#[test]
fn a_push_only_the_cycle_s_own_result_names_is_not_finished_and_nothing_is_said() {
    let (w, served, world) = stopped("push", true, "HTTP 502", false);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("fake-finish"), "");
    assert!(replies(&w).is_empty(), "{:?}", replies(&w));
    assert!(said_of(&world, 7).is_empty(), "{:?}", said_of(&world, 7));
    let rec = read_record(&w);
    assert_eq!(
        json!([rec["tries"], rec["stopped"], rec["said"]]),
        json!([[], "", false])
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_refusal_tells_the_issue_the_rule_s_words_and_the_log_what_the_command_said() {
    let (w, served, world) = stopped("push", true, "HTTP 502", true);
    // The finished cycle ran on alice's proven approval: what the poll's
    // own finish now rests on.
    w.t_ended(7, "alice", "approved", &[]);
    w.fx("finish-says", "the rebase onto origin/main conflicts\n");
    w.fx(
        "finish-said",
        "error: could not apply 1a2b... @alice look here\n",
    );
    let r = w.poll();
    drop(served);
    assert_eq!(replies(&w), [FinishResult::Stopped]);
    assert!(
        said(
            &world,
            "its finish was refused: the rebase onto origin/main conflicts"
        ),
        "{:?}",
        said_of(&world, 7)
    );
    assert!(!said(&world, "@alice"), "{:?}", said_of(&world, 7));
    has(
        &r.out,
        "the finish of #7 was refused, the command said: error: could not apply 1a2b... @alice look here",
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_422_is_not_retried() {
    let (w, served, world) = stopped("pr", false, "HTTP 422", true);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("fake-finish"), "");
    assert!(replies(&w).is_empty(), "{:?}", replies(&w));
    assert!(said_of(&world, 7).is_empty(), "{:?}", said_of(&world, 7));
    let rec = read_record(&w);
    assert_eq!(json!([rec["tries"], rec["stopped"]]), json!([[], ""]));
    no_pinned_tool_ran(&w);
}

#[test]
fn a_finish_already_asked_for_is_not_run_twice() {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let finish = finish_mark(&site);
    // alice applied tehas:finish after her marked comment: the ask.
    let asked = credited_mark(
        &site,
        finish.clone(),
        "alice",
        epoch("2026-10-02T00:00:00Z"),
        FINISH_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(Mark::State(State::NeedsPerson))
            .mark(finish)
            .note(
                71,
                "alice",
                At::new(epoch("2026-10-01T23:59:00Z")),
                "<!-- tehas:millwright issue=7 action=finish -->\nGitHub failed the push.",
            )
            .seeded(asked)
    });
    let (w, served) = served_world(&world, "auto-finish", 1);
    pins_saved(&w, &[("tehas:finish", FINISH_PIN)]);
    stopped_host(&w, "push", true, "HTTP 502", true);
    w.past(7, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(finishes(&w), 1, "{}", r.out);
    has(
        &r.out,
        "finish #7: opened https://github.com/acme/widget/pull/90, asked by alice (label)",
    );
    lacks(&r.out, "auto-finish #7");
    assert!(!record(&w).exists());
    no_pinned_tool_ran(&w);
}

#[test]
fn an_issue_a_person_took_on_again_has_its_record_removed_and_nothing_run() {
    let world = tehas_ports::fake::World::new()
        .named("acme/widget")
        .ticket(7, |t| {
            t.title("Seven")
                .text(common::WORDS)
                .mark(Mark::State(State::NeedsPerson))
                .closed(CloseReason::Done)
        });
    let (w, served) = served_world(&world, "auto-finish", 1);
    stopped_host(&w, "push", true, "HTTP 502", true);
    let r = w.poll();
    drop(served);
    assert_eq!(w.calls("fake-finish"), "");
    has(&r.out, "auto-finish #7: dropped: the issue is closed");
    assert!(!record(&w).exists());
    no_pinned_tool_ran(&w);
}
