//! tehas:lean through the real read of a poll. The rules are in
//! tests/fixtures/lean.json.

mod common;

use common::words::label_of;
use common::{has, lacks, park_body, World};
use serde_json::json;
use tehas_core::driver::Driver;
use tehas_core::label_pins::GRANTING;
use tehas_ports::{Act, Mark, State};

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

/// The text of `BLOCK_BODY`.
const SPEC_BODY: &str = "```pi-spec v1\n{\"intent\":\"faster search\"}\n```\n\nMake it fast.";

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
// --- Who chose lean (#3551) --------------------------------------------------

/// The queue of the ready label on #7 with `more`, its text `BLOCK_BODY`.
fn ready_with_block(w: &World, more: &[&str]) {
    let labels: Vec<_> = std::iter::once(READY)
        .chain(more.iter().copied())
        .map(|l| json!({"name": l}))
        .collect();
    w.fx_json("ready.json", &json!([{"number": 7, "labels": labels}]));
    w.fx("issue-7.json", BLOCK_BODY);
}

#[test]
fn a_lean_start_the_default_chose_says_so_on_its_record() {
    let w = World::new("lean");
    lean_on(&w);
    w.slots(1, &["TEHAS_LEAN=on", "TEHAS_DRIVER=lean"]);
    ready_with_block(&w, &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    assert_eq!(
        w.approval("[.driver, .driver_by] | tostring", 7),
        r#"["lean","default"]"#
    );
}

#[test]
fn a_lean_start_a_label_chose_names_no_default() {
    let w = World::new("lean");
    lean_on(&w);
    let lean = Driver::Lean.label();
    ready_with_block(&w, &[lean]);
    w.label_events(7, &[&format!("{lean}=alice")]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    assert_eq!(
        w.approval("[.driver, .driver_by] | tostring", 7),
        r#"["lean",null]"#
    );
}

// --- Rule 4c: a lean run the default chose that lean declined (#3551) -------

/// When #7's lean cycle began: 2026-01-01T02:00:00Z.
const BEGAN: i64 = 1_767_232_800;

/// The park of a lean run lean declined before any model call.
const DECLINED: &str = "lean-declined";

/// Under TEHAS_DRIVER=lean, #7's lean cycle on alice's approval with the
/// inputs `input` ended parked on `reason`, with no question. The issue is
/// open with the park's label and `more`, its text unchanged.
fn declined(w: &World, input: &str, reason: &str, more: &[&str]) {
    declined_as(w, "alice", "approved", input, reason, more);
}

/// The same, the lean cycle started on `by`'s approval of `how`.
fn declined_as(w: &World, by: &str, how: &str, input: &str, reason: &str, more: &[&str]) {
    w.reset();
    lean_on(w);
    w.slots(1, &["TEHAS_LEAN=on", "TEHAS_DRIVER=lean"]);
    w.fx("ready.json", "[]");
    w.fs("lean-input.json", input);
    let file = w.t().join("lean-input.json");
    w.t_approve(
        7,
        by,
        how,
        BEGAN - 60,
        &["--input-file", &file.to_string_lossy()],
    );
    w.t_started(7, Some(BEGAN), &[]);
    let r = w.sh(
        r#"flock -w 5 "$T_CYCLES/7.lock" "$T/store-bin" cycle-end 7 --attempt 1 --status failed --parked >/dev/null"#,
    );
    assert_eq!(r.rc, 0, "the store refused the end of #7: {}", r.out);
    w.t_park(7, reason, "-", &[]);
    let labels: Vec<_> = std::iter::once(ATTENTION)
        .chain(more.iter().copied())
        .map(|l| json!({"name": l}))
        .collect();
    w.fx_json(
        "issue-7.json",
        &json!({"title": "Faster search", "body": SPEC_BODY, "state": "OPEN", "labels": labels}),
    );
    w.fx_json("asking.json", &json!([{"number": 7, "labels": labels}]));
    w.clear_calls();
}

/// The park's label.
const ATTENTION: &str = "needs-human-attention";

const BY_DEFAULT: &str = r#"{"links":[],"driver":"lean","driver_by":"default"}"#;

/// The line rule 4c says when it holds the classic start back.
const HELD: &str = "Tehas did not run this issue on classic: ";

#[test]
fn a_park_lean_declined_of_the_default_s_start_runs_classic_once_and_says_nothing_more() {
    let w = World::new("lean");
    declined(&w, BY_DEFAULT, DECLINED, &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    has(&r.out, "start #7 (requeued by alice)");
    assert_eq!(
        w.approval("[.how, .by, .driver, .driver_by] | tostring", 7),
        r#"["lean-fallback","alice",null,null]"#
    );
    // The record reads the root the row rests on: the fallback row is no
    // base of its own, and the store copied the root's proof to it.
    let cur = w.row(&["approval-current", "7"]);
    assert_eq!(
        cur["current"]["proof"].as_str(),
        Some("event"),
        "the fallback row carries no proof: {cur}"
    );
    assert_eq!(
        w.approval("[.rests_on.how, .rests_on.proof] | tostring", 7),
        r#"["approved","event"]"#
    );
    assert_eq!(
        w.row(&["cycle-show", "7"])["cycle"]["requeued"],
        json!(true)
    );
    assert!(
        w.off(7, Mark::State(State::NeedsPerson)),
        "{:?}",
        w.writes_of(7)
    );
    // The start's own comment, and no other.
    let said = w.said(7);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("Tehas cycle started"), "{said:?}");
    assert!(
        said[0]
            .contains("@alice's start of the lean cycle that lean declined before any model call"),
        "{said:?}"
    );
    assert!(w.park_of().is_null(), "{}", w.park_of());
}

#[test]
fn an_allowed_tehas_lean_since_holds_the_classic_start_and_says_so_once() {
    let w = World::new("lean");
    let lean = Driver::Lean.label();
    declined(&w, BY_DEFAULT, DECLINED, &[lean]);
    w.label_events(7, &[&format!("{lean}=alice")]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "", "{}", r.out);
    assert_eq!(w.park_of()["retries"], json!(1));
    let held: Vec<_> = w
        .said(7)
        .into_iter()
        .filter(|b| b.starts_with(HELD))
        .collect();
    assert_eq!(held.len(), 1, "{:?}", w.said(7));
    assert!(held[0].contains(&format!("`{lean}`")), "{}", held[0]);
    assert!(
        held[0].ends_with(&format!("Apply `{READY}` to start it again.")),
        "{}",
        held[0]
    );
    // Spent: the next poll says nothing again.
    w.clear_calls();
    assert_eq!(w.poll().rc, 0);
    assert_eq!(w.said(7), Vec::<String>::new());
}

#[test]
fn a_text_changed_since_the_lean_cycle_began_holds_the_classic_start() {
    let w = World::new("lean");
    declined(&w, BY_DEFAULT, DECLINED, &[]);
    w.fx(
        "edit-7.json",
        r#"{"data":{"repository":{"issue":{"lastEditedAt":"2026-01-01T02:05:00Z","editor":{"login":"mallory"}}}}}"#,
    );
    w.fx(
        "edits-7.json",
        r#"{"totalCount":1,"nodes":[{"editedAt":"2026-01-01T02:05:00Z","editor":{"__typename":"User","login":"mallory"},"diff":"a"}]}"#,
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "", "{}", r.out);
    has(&r.out, "its text was changed by 'mallory'");
    assert_eq!(w.park_of()["retries"], json!(1));
    assert_eq!(
        w.said(7).iter().filter(|b| b.starts_with(HELD)).count(),
        1,
        "{:?}",
        w.said(7)
    );
}

#[test]
fn rule_4a_takes_no_park_lean_declined_and_rule_4c_no_outage() {
    let w = World::new("lean");
    declined(&w, BY_DEFAULT, "provider-outage", &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    assert_eq!(w.approval(".how", 7), "outage-retry");
    declined(&w, BY_DEFAULT, DECLINED, &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.approval(".how", 7), "lean-fallback");
    lacks(&w.gh(), "provider outage");
}

// --- What a retry follows (#3551) --------------------------------------------

/// Under TEHAS_DRIVER=lean, issue 7 parked with its Retry box ticked by
/// alice. Its last start was `how` with the inputs `input`, on its text
/// `SPEC_BODY`, and it carries the park's labels and `more`.
fn parked_lean_default(w: &World, how: &str, input: &str, more: &[&str]) {
    use sha2::{Digest, Sha256};
    w.reset();
    lean_on(w);
    w.slots(1, &["TEHAS_LEAN=on", "TEHAS_DRIVER=lean"]);
    w.fx("ready.json", "[]");
    let labels: Vec<_> = [ATTENTION, "tehas:question"]
        .into_iter()
        .chain(more.iter().copied())
        .map(|l| json!({"name": l}))
        .collect();
    w.fx_json("asking.json", &json!([{"number": 7, "labels": labels}]));
    w.fx_json(
        "issue-7.json",
        &json!({"title": "Faster search", "body": SPEC_BODY}),
    );
    w.fs("lean-input.json", input);
    let file = w.t().join("lean-input.json");
    let sum = format!("{:x}", Sha256::digest(SPEC_BODY.as_bytes()));
    w.t_approve(
        7,
        "alice",
        how,
        1_700_000_000,
        &["--input-file", &file.to_string_lossy(), "--body-sha", &sum],
    );
    w.t_started(7, None, &[]);
    let r = w.sh(
        r#"flock -w 5 "$T_CYCLES/7.lock" "$T/store-bin" cycle-end 7 --attempt 1 --status failed --parked >/dev/null"#,
    );
    assert_eq!(r.rc, 0, "the store refused the end of #7: {}", r.out);
    w.t_park(7, "failed", "4001", &[]);
    w.comments(7, &park_body(&["x", " "]), "alice", json!([]));
}

#[test]
fn a_retry_tick_on_the_park_of_a_classic_start_after_lean_declined_stays_classic() {
    let w = World::new("lean");
    parked_lean_default(&w, "lean-fallback", r#"{"links":[]}"#, &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    assert_eq!(
        w.approval("[.how, .driver] | tostring", 7),
        r#"["reply",null]"#
    );
}

#[test]
fn a_retry_with_an_allowed_tehas_lean_on_a_default_s_lean_record_says_the_label_chose() {
    let w = World::new("lean");
    let lean = Driver::Lean.label();
    parked_lean_default(&w, "approved", BY_DEFAULT, &[lean]);
    w.label_events(7, &[&format!("{lean}=alice")]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    assert_eq!(
        w.approval("[.driver, .driver_by] | tostring", 7),
        r#"["lean",null]"#
    );
}

/// A start `tehas start` made is owed no classic start: the park waits for a
/// person, and rule 4c spends nothing and says nothing.
#[test]
fn a_park_lean_declined_of_a_host_start_is_not_owed_and_starts_nothing() {
    let w = World::new("lean");
    declined_as(&w, "host", "host", BY_DEFAULT, DECLINED, &[]);
    assert_eq!(w.park_of()["automatic"], json!(false));
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "", "{}", r.out);
    assert_eq!(w.park_of()["retries"], json!(0));
    assert_eq!(
        w.said(7).iter().filter(|b| b.starts_with(HELD)).count(),
        0,
        "{:?}",
        w.said(7)
    );
}

#[test]
fn an_issue_marked_running_holds_the_classic_start_and_says_so() {
    let w = World::new("lean");
    declined(&w, BY_DEFAULT, DECLINED, &["tehas:running"]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "", "{}", r.out);
    assert_eq!(w.park_of()["retries"], json!(1));
    let held: Vec<_> = w
        .said(7)
        .into_iter()
        .filter(|b| b.starts_with(HELD))
        .collect();
    assert_eq!(
        held,
        [format!(
            "{HELD}it carries `tehas:running`. Apply `{READY}` to start it again."
        )]
    );
}

/// The one line rule 4c said on #7, which holds the classic start back.
#[track_caller]
fn held_once(w: &World, why: &str) {
    assert_eq!(w.started(), "");
    assert_eq!(w.park_of()["retries"], json!(1));
    let held: Vec<_> = w
        .said(7)
        .into_iter()
        .filter(|b| b.starts_with(HELD))
        .collect();
    assert_eq!(held.len(), 1, "{:?}", w.said(7));
    assert!(held[0].contains(why), "{}", held[0]);
}

/// A person's `tehas:ready` asks for its own start, which the default's
/// driver runs: rule 4c starts nothing in its place and says nothing.
#[test]
fn a_park_lean_declined_that_carries_the_ready_label_is_left_to_that_label() {
    let w = World::new("lean");
    declined(&w, BY_DEFAULT, DECLINED, &[READY]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    assert_ne!(w.approval(".how", 7), "lean-fallback");
    assert_eq!(w.approval(".driver", 7), "lean");
    assert_eq!(
        w.said(7).iter().filter(|b| b.starts_with(HELD)).count(),
        0,
        "{:?}",
        w.said(7)
    );
}

#[test]
fn a_stranger_s_driver_label_holds_the_classic_start() {
    let w = World::new("lean");
    let lean = Driver::Lean.label();
    declined(&w, BY_DEFAULT, DECLINED, &[lean]);
    w.label_events(7, &[&format!("{lean}=mallory")]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    held_once(&w, "mallory");
}

#[test]
fn an_allowed_tehas_classic_lets_the_classic_start_run() {
    let w = World::new("lean");
    let classic = Driver::Classic.label();
    declined(&w, BY_DEFAULT, DECLINED, &[classic]);
    w.label_events(7, &[&format!("{classic}=alice")]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    assert_eq!(
        w.approval("[.how, .driver] | tostring", 7),
        r#"["lean-fallback",null]"#
    );
}

#[test]
fn a_closed_issue_holds_the_classic_start() {
    let w = World::new("lean");
    declined(&w, BY_DEFAULT, DECLINED, &[]);
    w.fx_json(
        "issue-7.json",
        &json!({"title": "Faster search", "body": SPEC_BODY, "state": "CLOSED",
                "labels": [{"name": ATTENTION}]}),
    );
    w.fx("state-7.json", r#"{"state":"CLOSED"}"#);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    held_once(&w, "it is not open");
}

#[test]
fn an_approver_no_longer_allowed_holds_the_classic_start() {
    let w = World::new("lean");
    declined_as(&w, "mallory", "approved", BY_DEFAULT, DECLINED, &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    held_once(
        &w,
        "`mallory`, who started its lean cycle, may not approve a start in this factory",
    );
}

/// An approval by a GitHub account named `host` is not the host's word
/// (#2571): the account must be allowed.
#[test]
fn an_approver_named_host_who_is_not_allowed_holds_the_classic_start() {
    let w = World::new("lean");
    declined_as(&w, "host", "approved", BY_DEFAULT, DECLINED, &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    held_once(
        &w,
        "`host`, who started its lean cycle, may not approve a start in this factory",
    );
}

#[test]
fn a_dry_run_says_the_classic_start_and_spends_nothing() {
    let w = World::new("lean");
    declined(&w, BY_DEFAULT, DECLINED, &[]);
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "would run a cycle for #7 on classic (lean declined it, started by alice)",
    );
    assert_eq!(w.started(), "");
    assert_eq!(w.park_of()["retries"], json!(0));
    assert_eq!(w.said(7), Vec::<String>::new());
}

/// The park's reason is the report's word that the default chose lean: a
/// record without `driver_by` changes nothing.
#[test]
fn a_park_lean_declined_whose_record_names_no_default_still_runs_classic() {
    let w = World::new("lean");
    declined(&w, r#"{"links":[],"driver":"lean"}"#, DECLINED, &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    assert_eq!(w.approval(".how", 7), "lean-fallback");
}
