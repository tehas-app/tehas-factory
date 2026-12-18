//! tehas:lean through the real read of a poll. The rules are in
//! tests/fixtures/lean.json.

mod common;

use common::words::label_of;
use common::{has, lacks, park_body, World};
use serde_json::json;
use tehas_core::label_pins::GRANTING;
use tehas_ports::{Act, Mark};

const READY: &str = GRANTING[0];

fn lean() -> &'static str {
    label_of("Choice::Lean")
}

fn needs() -> &'static str {
    label_of("State::NeedsPerson")
}

fn question() -> &'static str {
    label_of("State::Question")
}

/// lean is still being built: a test build turns it on, after reset().
fn lean_on(w: &World) {
    w.env("TEHAS_TEST_FEATURES", "lean");
    w.slots(1, &["TEHAS_LEAN=on"]);
}

/// Issue 7 parked with its Retry box ticked by alice. Its last start named
/// the driver given, and it carries tehas:lean from alice.
fn lean_parked(w: &World, input: &str, reason: &str) {
    w.reset();
    lean_on(w);
    w.fx("ready.json", "[]");
    w.fx_json(
        "asking.json",
        &json!([{"number": 7, "labels": [{"name": needs()}, {"name": question()}, {"name": lean()}]}]),
    );
    w.fs("lean-input.json", input);
    let file = w.t().join("lean-input.json");
    w.t_approve(
        7,
        "alice",
        "approved",
        1_700_000_000,
        &["--input-file", &file.to_string_lossy()],
    );
    w.t_started(7, None, &[]);
    let r = w.sh(
        r#"flock -w 5 "$T_CYCLES/7.lock" "$T/store-bin" cycle-end 7 --attempt 1 --status failed --parked >/dev/null"#,
    );
    assert_eq!(r.rc, 0, "the store refused the end of #7: {}", r.out);
    w.t_park(7, reason, "4001", &[]);
    w.label_events(7, &[format!("{}=alice", lean()).as_str()]);
    w.comments(7, &park_body(&["x", " "]), "alice", json!([]));
}

const BLOCK_BODY: &str = r#"{"title":"Faster search","body":"```pi-spec v1\n{\"intent\":\"faster search\"}\n```\n\nMake it fast."}"#;

#[test]
fn a_retry_tick_reads_the_record_of_an_issue_that_is_no_candidate_and_keeps_its_driver() {
    let w = World::new("lean");
    lean_parked(&w, r#"{"links":[],"driver":"lean"}"#, "failed");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "lean");
}

#[test]
fn a_retry_tick_of_a_classic_start_stays_classic_through_the_same_read() {
    let w = World::new("lean");
    lean_parked(&w, r#"{"links":[]}"#, "failed");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "null");
}

#[test]
fn a_retry_tick_on_the_park_of_a_refused_lean_start_waits_while_tehas_lean_is_on_and_the_tick_stays(
) {
    let w = World::new("lean");
    lean_parked(&w, r#"{"links":[],"driver":"lean"}"#, "lean-refused");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    has(
        &r.out,
        &format!("wait #7: a retry was answered on the park of a lean start this tehas cannot run; take {} off first", lean()),
    );
    lacks(&w.gh(), "api -X PATCH");
    assert_eq!(w.notes(7), 0);
}

#[test]
fn the_same_tick_starts_the_cycle_on_classic_once_tehas_lean_is_off() {
    let w = World::new("lean");
    // The world the case above leaves: the tick waited.
    lean_parked(&w, r#"{"links":[],"driver":"lean"}"#, "lean-refused");
    assert_eq!(w.poll().rc, 0);
    assert_eq!(w.started(), "");
    w.fx_json(
        "asking.json",
        &json!([{"number": 7, "labels": [{"name": needs()}, {"name": question()}]}]),
    );
    w.label_events(
        7,
        &[
            format!("{}=alice", lean()).as_str(),
            format!("-{}=alice", lean()).as_str(),
        ],
    );
    w.clear_calls();
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "null");
}

#[test]
fn a_lean_start_whose_body_holds_no_pi_spec_block_starts_nothing_and_says_why_once() {
    let w = World::new("lean");
    lean_on(&w);
    w.fx_json(
        "ready.json",
        &json!([{"number": 7, "labels": [{"name": READY}, {"name": lean()}]}]),
    );
    w.label_events(7, &[format!("{}=alice", lean()).as_str()]);
    w.fx(
        "issue-7.json",
        r#"{"title":"Faster search","body":"Make it fast, with no block."}"#,
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    // The ask comes off, so this is said once, and tehas:lean stays: with it
    // off the next tehas:ready would run classic in lean's place.
    let gh = w.gh();
    assert!(w.off(7, Mark::Act(Act::Approve)), "{:?}", w.writes_of(7));
    assert!(w.said_on(7, &format!("Tehas took `{READY}` off this issue and started nothing: its text holds no `pi-spec v1` block for the lean driver to read: it is not there, or it is not the one block of valid JSON lean needs. A person writes that block, and applies `{READY}` again.")), "{:?}", w.said(7));
    assert_eq!(w.notes(7), 1, "{gh}");
}

#[test]
fn a_lean_start_whose_body_holds_the_block_is_started() {
    let w = World::new("lean");
    lean_on(&w);
    w.fx_json(
        "ready.json",
        &json!([{"number": 7, "labels": [{"name": READY}, {"name": lean()}]}]),
    );
    w.label_events(7, &[format!("{}=alice", lean()).as_str()]);
    w.fx("issue-7.json", BLOCK_BODY);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.notes(7), 1, "{}", w.gh());
}

#[test]
fn with_lean_off_tehas_lean_starts_nothing_classic_included_and_says_why_once() {
    let w = World::new("lean");
    w.fx_json(
        "ready.json",
        &json!([{"number": 7, "labels": [{"name": READY}, {"name": lean()}]}]),
    );
    w.label_events(7, &[format!("{}=alice", lean()).as_str()]);
    w.fx("issue-7.json", BLOCK_BODY);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    has(
        &r.out,
        &format!(
            "skip #7: {} asks for the lean driver, still being built in this release",
            lean()
        ),
    );
    let gh = w.gh();
    assert!(w.off(7, Mark::Act(Act::Approve)), "{:?}", w.writes_of(7));
    lacks(&gh, &format!("--remove-label {}", lean()));
    assert!(w.said_on(7, &format!("Tehas took `{READY}` off this issue and started nothing: `{}` asks for the lean driver, which is still being built in this release, and tehas does not run classic in its place.", lean())), "{:?}", w.said(7));
    assert_eq!(w.notes(7), 1, "{gh}");
}

#[test]
fn with_lean_off_a_lean_default_stops_the_poll_with_78_before_it_calls_github() {
    let w = World::new("lean");
    w.slots(1, &["TEHAS_DRIVER=lean"]);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "TEHAS_DRIVER=lean needs the feature lean, and lean is still being built in this release",
    );
    assert_eq!(w.gh(), "");
}

fn classic() -> &'static str {
    label_of("Choice::Classic")
}

/// What the poll said when a start had used the driver label up.
fn spent_line(label: &str) -> String {
    format!("a start used the application up, so {label} chooses no driver")
}

/// Issue 7 carries tehas:ready and `driver` from alice, and its text holds
/// the block lean reads. The first poll starts it, which marks every label
/// event up to then used, the driver label's included, and the cycle ends.
fn started_once(w: &World, driver: &str) {
    w.fx_json(
        "ready.json",
        &json!([{"number": 7, "labels": [{"name": READY}, {"name": driver}]}]),
    );
    w.label_events(7, &[format!("{driver}=alice").as_str()]);
    w.fx("issue-7.json", BLOCK_BODY);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    let r = w.sh(
        r#"flock -w 5 "$T_CYCLES/7.lock" "$T/store-bin" cycle-end 7 --attempt 1 --status failed >/dev/null"#,
    );
    assert_eq!(r.rc, 0, "the store refused the end of #7: {}", r.out);
    // A person applies tehas:ready again; the driver label stays on.
    w.label_events(
        7,
        &[
            format!("{driver}=alice").as_str(),
            format!("-{READY}=alice").as_str(),
            format!("{READY}=alice").as_str(),
        ],
    );
    w.clear_calls();
}

#[test]
fn a_fresh_ready_after_a_lean_cycle_starts_on_lean_again() {
    let w = World::new("lean");
    lean_on(&w);
    started_once(&w, lean());
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, &spent_line(lean()));
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "lean");
}

#[test]
fn a_fresh_ready_after_a_classic_cycle_under_a_lean_default_starts_on_classic_again() {
    let w = World::new("lean");
    w.env("TEHAS_TEST_FEATURES", "lean");
    w.slots(1, &["TEHAS_LEAN=on", "TEHAS_DRIVER=lean"]);
    started_once(&w, classic());
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, &spent_line(classic()));
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "null");
}

/// lean_parked, but the start on record used up every label event of #7
/// up to the time of its tehas:lean.
fn lean_parked_used(w: &World, reason: &str) {
    lean_parked_used_unanswered(w, reason);
    w.comments(7, &park_body(&["x", " "]), "alice", json!([]));
}

/// lean_parked_used with no answer under the park, as a park of a provider
/// outage stands.
fn lean_parked_used_unanswered(w: &World, reason: &str) {
    w.reset();
    lean_on(w);
    w.fx("ready.json", "[]");
    w.fx_json(
        "asking.json",
        &json!([{"number": 7, "labels": [{"name": needs()}, {"name": question()}, {"name": lean()}]}]),
    );
    w.fs("lean-input.json", r#"{"links":[],"driver":"lean"}"#);
    let file = w.t().join("lean-input.json");
    // 2026-10-01T00:01:00Z, the time label_events gives tehas:lean.
    w.t_approve(
        7,
        "alice",
        "approved",
        1_700_000_000,
        &[
            "--input-file",
            &file.to_string_lossy(),
            "--consumed-through",
            "1790812860",
        ],
    );
    w.t_started(7, None, &[]);
    let r = w.sh(
        r#"flock -w 5 "$T_CYCLES/7.lock" "$T/store-bin" cycle-end 7 --attempt 1 --status failed --parked >/dev/null"#,
    );
    assert_eq!(r.rc, 0, "the store refused the end of #7: {}", r.out);
    w.t_park(7, reason, "4001", &[]);
}

#[test]
fn a_retry_tick_after_a_start_used_the_labels_up_still_runs_lean() {
    let w = World::new("lean");
    lean_parked_used(&w, "failed");
    w.label_events(7, &[format!("{}=alice", lean()).as_str()]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, &spent_line(lean()));
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "lean");
}

/// The retry after a provider outage reads the driver label through the
/// same choice as the retry tick: a start that used the labels up leaves
/// tehas:lean choosing lean.
#[test]
fn an_outage_retry_after_a_start_used_the_labels_up_still_runs_lean() {
    let w = World::new("lean");
    lean_parked_used_unanswered(&w, "provider-outage");
    w.label_events(7, &[format!("{}=alice", lean()).as_str()]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, &spent_line(lean()));
    has(&r.out, "start #7 (requeued by alice)");
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "lean");
}

#[test]
fn a_retry_tick_after_a_start_still_refuses_a_lean_label_of_an_account_off_the_list() {
    let w = World::new("lean");
    lean_parked_used(&w, "failed");
    w.label_events(7, &[format!("{}=mallory", lean()).as_str()]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, &spent_line(lean()));
    assert_eq!(w.started(), "");
    has(
        &r.out,
        &format!(
            "skip #7: {} was applied by 'mallory', not an allowed account",
            lean()
        ),
    );
}
