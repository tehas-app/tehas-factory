//! A cycle parked as underspecified or too-large is refined once on its own
//! (rule 5a), and what a refine that files does to the original issue and the
//! filed one.

mod common;

use common::words::label_of;
use common::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use tehas_core::label_pins::GRANTING;

const PLAN: &str = GRANTING[1];
fn needs() -> &'static str {
    label_of("State::NeedsPerson")
}

fn question() -> &'static str {
    label_of("State::Question")
}

/// Issue 7's cycle was started on `who`'s tehas:ready of `body` and parked at
/// explore as intent-park, its question 4001 on record and unanswered. The
/// text has not been edited since. Nothing else is queued.
fn refine_park(w: &World, reason: &str, extra: &str, body: &str, who: &str) {
    w.reset();
    w.fx("ready.json", "[]");
    let labels: Vec<Value> = [needs(), question(), extra]
        .iter()
        .filter(|l| !l.is_empty())
        .map(|l| json!({"name": l}))
        .collect();
    w.fx_json("asking.json", &json!([{"number": 7, "labels": labels}]));
    w.fx_json(
        "issue-7.json",
        &json!({"title": "Faster search", "body": body, "state": "OPEN", "labels": labels}),
    );
    let sum = format!("{:x}", Sha256::digest(body.as_bytes()));
    w.t_approve(7, who, "approved", 1_700_000_001, &["--body-sha", &sum]);
    w.t_started(7, None, &[]);
    let r = w.sh(&format!(
        "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 --status parked \
         --cap intent-park --park-reason {reason} --parked"
    ));
    assert_eq!(r.rc, 0, "refine_park: the store refused the end: {}", r.out);
    w.t_park(7, "intent-park", "4001", &[]);
    w.comments(7, &park_body(&[" ", " "]), "", json!([]));
}

fn parked_underspecified(w: &World) {
    refine_park(w, "underspecified", "", "Make it good.", "alice");
}

/// An ended planning session of #7 on record, of `status`, its end at `end`
/// (t_plan_end).
fn plan_ended(w: &World, end: i64, status: &str) {
    let brief = w.t().join("plan-brief.md");
    fs::write(&brief, "# Faster search\n").unwrap();
    let brief = brief.to_string_lossy().into_owned();
    let begun = w.store_at(
        end - 60,
        &[
            "plan-begin",
            "7",
            "--by",
            "alice",
            "--label",
            PLAN,
            "--brief-file",
            &brief,
        ],
    );
    assert_eq!(begun.rc, 0, "{}", begun.out);
    let ended = w.store_at(end, &["plan-end", "7", "--turn", "1", "--outcome", status]);
    assert_eq!(ended.rc, 0, "{}", ended.out);
}

#[test]
fn an_issue_that_had_a_planning_session_before_is_not_refined() {
    let w = World::new("refine");
    parked_underspecified(&w);
    plan_ended(&w, 1_700_000_100, "not-started");
    let r = w.poll();
    assert_eq!(w.plan_calls(), "");
    lacks(&r.out, "refin");
}
