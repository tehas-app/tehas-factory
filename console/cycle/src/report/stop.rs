//! How a cycle stands when it has ended: [`Stop`], which the phases of the
//! report change one after another, and the [`Counts`] they read.

use super::{limit_of, Notes};

/// What was counted in the cycle's container. Never changed once made.
pub(super) struct Counts {
    /// The processes killed for memory, "0" for none.
    pub(super) kills: String,
    /// The refused starts of a process, "0" for none, and the limit that
    /// refused them where it is known.
    pub(super) forks: String,
    pub(super) pids: Option<String>,
}

/// How the run stands, in the order the phases set it, since a later one
/// relies on what an earlier one set:
///
/// 1. `report` makes it from the result, the run log and the progress.
/// 2. [`stopped`] sets `status`, `step` and `step_from` for a stop from
///    outside the runner, and adds to `killed`.
/// 3. `report` sets the cap and the reason of that stop.
///
/// After that the arms of the report alone write `status`.
pub(super) struct Stop {
    pub(super) status: String,
    /// The last step, "-" for none known, and what it was read from.
    pub(super) step: String,
    pub(super) step_from: &'static str,
    /// The sentences on what ended the cycle's processes.
    pub(super) killed: String,
    /// The cap it stopped on, empty for none, and the reason in words.
    pub(super) cap: String,
    pub(super) reason: String,
    pub(super) park_reason: String,
    pub(super) failure_kind: String,
    pub(super) failure_cause: String,
    /// The model provider failed, by the result's own word.
    pub(super) provider: bool,
}

/// The stops tehas work and a person made, and refused starts of a process.
/// Changes `status`, `step`, `step_from` and `killed`.
pub(super) fn stopped(notes: &Notes, counts: &Counts, stop: &mut Stop) {
    let Notes {
        stalled: (stalled_secs, _),
        timed: (timed_secs, timed_by, timed_step),
        disk,
        stopped,
        ..
    } = notes;
    let Counts { forks, pids, .. } = counts;
    let Stop {
        status,
        step,
        step_from,
        killed,
        ..
    } = stop;
    let disk_step = disk.as_ref().map_or("", |d| d.2.as_str());
    let s60 = |s: &str| s.parse::<i64>().unwrap_or(0) / 60;
    if stalled_secs != "0" {
        if ["running", "unknown", "interrupted"].contains(&status.as_str()) {
            *status = "stalled".into();
        }
        *killed += &format!(
            " None of its logs changed for {} min at step `{step}`, so tehas stopped it before its time limit.",
            s60(stalled_secs)
        );
    }
    // The time limit, from the one read of the timed file above.
    if timed_secs != "0" {
        if ["running", "unknown", "interrupted"].contains(&status.as_str()) {
            *status = "timeout".into();
        }
        if step == "-" && !timed_step.is_empty() {
            *step = timed_step.clone();
            *step_from = "timed";
        }
        if timed_by == "runner" {
            *killed += &format!(
                " It reached its time limit of {} min at step `{step}`, and the runner stopped there.",
                s60(timed_secs)
            );
        } else {
            *killed += &format!(
                " It ran past its time limit of {} min at step `{step}`, and the runner did not stop on its own, so tehas stopped it.",
                s60(timed_secs)
            );
        }
    }
    if let Some(why) = notes.disk_why() {
        if ["running", "unknown", "interrupted"].contains(&status.as_str()) {
            *status = "stopped".into();
        }
        if step == "-" && !disk_step.is_empty() {
            *step = disk_step.to_string();
            *step_from = "disk";
        }
        *killed += &format!(" At step `{step}` {why}, so tehas stopped it.");
    }
    if let Some((by, at)) = stopped {
        *killed += &format!(" A person stopped it with `tehas stop` ({by}, at {at}).");
    }
    if forks != "0" {
        *killed += &format!(
            " Its container reached its {} (`--pids-limit`, which follows `TEHAS_MAX_CYCLES` and `TEHAS_SLICE_CONTAINERS`) and {forks} starts of a process were refused: what the cycle ran after that may not have run.",
            limit_of(pids)
        );
    }
}
