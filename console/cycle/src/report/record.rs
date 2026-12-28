//! What the end of a cycle leaves behind: the call that ends it on record,
//! its line of history, the arguments of the analytics and what follows the
//! end. Each is made from what the phases before it found.

use super::{number_of, Counts, Notes, Pulls, Report, Stop};
use crate::after::{After, Ended};
use crate::facts::Facts;
use serde_json::{json, Map, Value};
use tehas_core::verb::{EndByReport, Verb};

/// What the arm of the report made of the cycle.
pub(super) struct End {
    /// The runner's exit, or 0 for a pull request that was merged.
    pub(super) rc: i64,
    pub(super) status: String,
    /// The address of the pull request the cycle ends with, empty for none.
    pub(super) pr: String,
    /// The runner's reason of a park, or that the dispatcher heard nothing.
    pub(super) park_reason: String,
    pub(super) parked: bool,
    pub(super) never_ran: bool,
    /// Whether the handoff reached a comment, None for no handoff.
    pub(super) handoff_delivered: Option<bool>,
}

/// The value where it says something.
fn some(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

/// The end on the cycle's record. The paths of the result and the progress
/// are the caller's to add, for each of the report's `files`, when it records
/// the end.
pub(super) fn end_call(
    f: &Facts,
    notes: &Notes,
    counts: &Counts,
    stop: &Stop,
    pulls: &Pulls,
    end: &End,
    branch: &str,
) -> Verb {
    let (stalled_secs, _) = &notes.stalled;
    let (timed_secs, ..) = &notes.timed;
    Verb::CycleEndByReport(Box::new(EndByReport {
        issue: f.issue,
        attempt: f.attempt.to_string(),
        status: end.status.clone(),
        step: stop.step.to_string(),
        rc: end.rc.to_string(),
        oom: counts.kills.clone(),
        forks: counts.forks.clone(),
        runner_exit: counts.runner_exit.map(|rc| rc.to_string()),
        host_saw: counts.host_saw,
        stalled: (stalled_secs != "0").then(|| stalled_secs.clone()),
        timed: timed_secs != "0",
        branch: some(branch),
        pr: number_of(&pulls.numbers, &end.pr).map(|n| n.to_string()),
        result: None,
        progress: None,
        cap: some(&stop.cap),
        park_reason: some(&end.park_reason),
        failure_kind: some(&stop.failure_kind),
        failure_cause: some(&stop.failure_cause),
        provider: stop.provider,
        parked: end.parked,
        // A signal stopped the cycle: its line of history says so (T11.3).
        never_ran: end.never_ran,
        signalled: f.signalled,
    }))
}

/// The line of history, without its time, in the report.
pub(super) fn history(f: &Facts, stop: &Stop, end: &End, r: &mut Report) {
    let mut h = Map::new();
    h.insert("started".into(), json!(f.started));
    h.insert("rc".into(), json!(end.rc));
    for (k, val) in [
        ("status", &*end.status),
        ("step", &*stop.step),
        ("cap", &stop.cap),
        ("park_reason", &end.park_reason),
        ("failure_kind", &stop.failure_kind),
        ("failure_cause", &stop.failure_cause),
    ] {
        if !val.is_empty() {
            h.insert(k.into(), json!(val));
        }
    }
    h.insert("provider".into(), json!(stop.provider));
    h.insert("parked".into(), json!(end.parked));
    for (k, val) in [("pr", &end.pr), ("by", &f.start_by), ("how", &f.start_how)] {
        if !val.is_empty() {
            h.insert(k.into(), json!(val));
        }
    }
    r.history = Value::Object(h);
}

/// The arguments of the analytics: the image on record, with the pi-rukas
/// commit of its label, and the counts.
pub(super) fn analytics(f: &Facts, counts: &Counts, image: &(String, String)) -> Vec<String> {
    let (id, rukas) = image;
    let mut out = vec![];
    if !id.is_empty() {
        out.extend(["--image".into(), id.clone()]);
        if !f.image_built.is_empty() {
            out.extend(["--image-built".into(), f.image_built.clone()]);
        }
    }
    if !rukas.is_empty() {
        out.extend(["--rukas-image".into(), rukas.clone()]);
    }
    out.extend([
        "--oom".into(),
        counts.kills.clone(),
        "--forks".into(),
        counts.forks.clone(),
    ]);
    out
}

/// What follows the end; the caller adds the approval and its programs.
pub(super) fn after(
    f: &Facts,
    counts: &Counts,
    stop: &Stop,
    end: &End,
    image: &(String, String),
) -> After {
    let (id, rukas) = image;
    After {
        ended: Ended {
            issue: f.issue,
            started: f.started,
            rc: end.rc,
            status: end.status.clone(),
            step: stop.step.to_string(),
            pr: end.pr.clone(),
            kills: counts.kills.clone(),
            image: id.clone(),
            rukas: rukas.clone(),
            cap: stop.cap.clone(),
            reason: stop.reason.clone(),
            handoff_delivered: end.handoff_delivered,
        },
        attempt: f.attempt,
        park_reason: end.park_reason.clone(),
        failure_kind: stop.failure_kind.clone(),
        failure_cause: stop.failure_cause.clone(),
        provider: stop.provider,
        parked: end.parked,
        by: f.start_by.clone(),
        how: f.start_how.clone(),
        image_built: f.image_built.clone(),
        forks: counts.forks.clone(),
        signalled: f.signalled,
        ..After::default()
    }
}
