//! tehas:lean through the real read of a poll. The rules are in
//! tests/fixtures/lean.json.

mod common;

use common::words::label_of;
use common::{has, lacks, park_body, World};
use serde_json::json;
use tehas_core::driver::Driver;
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

/// lean on by its switch, as a release instance has it since 2.2.
fn lean_on(w: &World) {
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
fn a_retry_tick_of_a_record_that_names_the_old_driver_starts_nothing_and_says_why() {
    // The record door closed in 2.2 too: a tick follows the record, and the
    // record that names the old driver is refused with the line.
    let w = World::new("lean");
    lean_parked(&w, r#"{"links":[],"driver":"classic"}"#, "failed");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    has(
        &r.out,
        "skip #7: the approval on record names driver classic, which has been refused since 2.2; nothing starts until the approval is raised again",
    );
    has(
        &w.gh(),
        "Retry was asked for and nothing was started: the approval on record for this issue names driver `classic`, and the lean driver is the only driver since 2.2. An account named in `TEHAS_ALLOWED_LABELERS` raises the approval again, then answers retry again.",
    );
}

#[test]
fn a_retry_tick_of_a_record_that_names_no_driver_runs_lean() {
    // A record from before every start wrote its driver reads lean: that is
    // what a record that names none says in 2.2.
    let w = World::new("lean");
    lean_parked(&w, r#"{"links":[]}"#, "failed");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "lean");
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
        "wait #7: a retry was answered on the park of a lean start this tehas cannot run; the lean driver is the only driver since 2.2, and no answer of the retry box starts it",
    );
    lacks(&w.gh(), "api -X PATCH");
    assert_eq!(w.notes(7), 0);
}

#[test]
fn the_same_tick_stays_after_the_tehas_lean_label_comes_off() {
    // Since 2.2 the label opens no door back: there is no classic to start.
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
    assert_eq!(w.started(), "");
    has(
        &r.out,
        "wait #7: a retry was answered on the park of a lean start this tehas cannot run; the lean driver is the only driver since 2.2, and no answer of the retry box starts it",
    );
    lacks(&w.gh(), "api -X PATCH");
    assert_eq!(w.notes(7), 0);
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
fn a_lean_start_of_a_world_that_leaves_the_switch_out_starts() {
    let w = World::new("lean");
    w.slots(1, &[]);
    w.fx_json(
        "ready.json",
        &json!([{"number": 7, "labels": [{"name": READY}, {"name": lean()}]}]),
    );
    w.label_events(7, &[format!("{}=alice", lean()).as_str()]);
    w.fx("issue-7.json", BLOCK_BODY);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ");
    assert_eq!(w.approval(".driver", 7), "lean");
}

#[test]
fn tehas_lean_off_stops_the_poll_with_78_before_it_calls_github() {
    let w = World::new("lean");
    w.slots(1, &["TEHAS_LEAN=off"]);
    w.fx_json(
        "ready.json",
        &json!([{"number": 7, "labels": [{"name": READY}, {"name": lean()}]}]),
    );
    w.label_events(7, &[format!("{}=alice", lean()).as_str()]);
    w.fx("issue-7.json", BLOCK_BODY);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "TEHAS_LEAN is off and lean has been the only driver since 2.2: take the line out or set it to on",
    );
    assert_eq!(w.gh(), "");
    assert_eq!(w.started(), "");
}

#[test]
fn a_lean_default_no_longer_stops_the_poll() {
    let w = World::new("lean");
    w.slots(1, &["TEHAS_DRIVER=lean"]);
    w.fx("ready.json", "[]");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "TEHAS_DRIVER=lean needs the feature lean");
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
fn a_fresh_ready_under_a_lean_default_over_a_standing_tehas_classic_starts_nothing_and_says_why() {
    // `tehas:classic` is kept as an inert name: the poll reads it only to
    // refuse it, the ask comes off so the line is said once, and the label
    // stays on the issue.
    let w = World::new("lean");
    w.slots(1, &["TEHAS_LEAN=on", "TEHAS_DRIVER=lean"]);
    w.fx_json(
        "ready.json",
        &json!([{"number": 7, "labels": [{"name": READY}, {"name": classic()}]}]),
    );
    w.label_events(7, &[format!("{}=alice", classic()).as_str()]);
    w.fx("issue-7.json", BLOCK_BODY);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    has(
        &r.out,
        &format!(
            "skip #7: {c} asks for the classic driver, which has been refused since 2.2; nothing starts until it comes off",
            c = classic()
        ),
    );
    assert!(w.off(7, Mark::Act(Act::Approve)), "{:?}", w.writes_of(7));
    assert!(
        w.said_on(
            7,
            &format!(
                "Tehas took `{READY}` off this issue and started nothing: `{c}` asks for the classic driver, and the lean driver is the only driver since 2.2. An account named in `TEHAS_ALLOWED_LABELERS` takes `{c}` off, then applies `{READY}`.",
                c = classic()
            )
        ),
        "{:?}",
        w.said(7)
    );
    lacks(&w.gh(), &format!("remove-label {}", classic()));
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

// --- What a lean refusal parks with -----------------------------------------

/// When #7's lean cycle began: 2026-01-01T02:00:00Z.
const BEGAN: i64 = 1_767_232_800;

/// The park's label.
const ATTENTION: &str = "needs-human-attention";

const BY_DEFAULT: &str = r#"{"links":[],"driver":"lean","driver_by":"default"}"#;

/// Under TEHAS_DRIVER=lean, #7's lean cycle on `by`'s approval of `how` with
/// the inputs `input` ended parked on `reason`, with no question. The issue
/// is open with the park's label and `more`, its text unchanged.
fn parked_refusal(w: &World, by: &str, how: &str, input: &str, reason: &str, more: &[&str]) {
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

/// A lean run the host's default chose that lean refused before any model
/// call parks with its own reason and waits for a person: the poll starts
/// nothing in its place, spends nothing and says nothing. What the park
/// says, and the words it says, are the cycle report's, tested in
/// `cycle/tests/lean.rs`.
#[test]
fn a_park_with_a_lean_refusal_reason_starts_nothing_spends_nothing_and_says_nothing() {
    let w = World::new("lean");
    parked_refusal(&w, "alice", "approved", BY_DEFAULT, "not-ready", &[]);
    assert_eq!(w.park_of()["automatic"], json!(false));
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "", "{}", r.out);
    assert_eq!(w.park_of()["retries"], json!(0));
    assert_eq!(w.said(7), Vec::<String>::new());
}

/// Rule 4a takes the park a provider outage owes a retry, and leaves a park
/// with a refusal's reason where it is: only the outage's word is owed.
#[test]
fn rule_4a_starts_the_outage_park_and_leaves_a_refused_lean_park() {
    let w = World::new("lean");
    parked_refusal(&w, "alice", "approved", BY_DEFAULT, "provider-outage", &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    assert_eq!(w.approval(".how", 7), "outage-retry");
    parked_refusal(&w, "alice", "approved", BY_DEFAULT, "not-ready", &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "", "{}", r.out);
    assert_eq!(w.park_of()["retries"], json!(0));
    lacks(&w.gh(), "provider outage");
}

// --- What a retry follows ------------------------------------------------------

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

/// With no driver label on, a retry runs the default, whatever the start it
/// follows ran: under `TEHAS_DRIVER=lean` and a text with the block, the
/// retry of a record that named no driver runs lean.
#[test]
fn an_unlabelled_retry_tick_under_the_lean_default_runs_the_default_driver() {
    let w = World::new("lean");
    parked_lean_default(&w, "approved", r#"{"links":[]}"#, &[]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    assert_eq!(
        w.approval("[.how, .driver] | tostring", 7),
        r#"["reply","lean"]"#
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
