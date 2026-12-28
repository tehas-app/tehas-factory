//! How a cycle stands when it has ended: [`Stop`], which the phases of the
//! report change one after another, and the [`Counts`] they read.

use super::{limit_of, Notes};
use crate::runner::{self, cut, kept};

/// What was counted in the cycle's container. Never changed once made.
pub(super) struct Counts {
    /// The processes killed for memory, "0" for none.
    pub(super) kills: String,
    /// The refused starts of a process, "0" for none, and the limit that
    /// refused them where it is known.
    pub(super) forks: String,
    pub(super) pids: Option<String>,
    /// The runner's own status, where tehas work saw it end.
    pub(super) runner_exit: Option<i64>,
    /// Tehas work saw the container killed.
    pub(super) host_saw: bool,
}

/// How the run stands, in the order the phases set it, since a later one
/// relies on what an earlier one set:
///
/// 1. `report` makes it from the result, the run log and the progress.
/// 2. [`stopped`] sets `status`, `step` and `step_from` for a stop from
///    outside the runner, and adds to `killed`.
/// 3. [`own_cap`] sets `cap` and `reason` where tehas or the container ended
///    the run.
///
/// After that it is only read: the arms of the report write the status of the
/// record's [`End`](super::record::End).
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

/// Who the cap of a cycle comes from.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum CapFrom {
    /// The runner's result, or there is none.
    Runner,
    /// A stop of tehas's own, or a container that never started.
    Tehas,
    /// The container: its limit of processes, or a kill from outside.
    Container,
}

/// The cap and the reason of an end tehas or the container made. Changes
/// `cap` and `reason`; relies on the `status` and the `step` of [`stopped`].
pub(super) fn own_cap(notes: &Notes, counts: &Counts, stop: &mut Stop, no_result: bool) -> CapFrom {
    let Notes {
        nostart,
        stalled: (stalled_secs, _),
        timed: (timed_secs, timed_by, _),
        signal,
        stopped,
        ..
    } = notes;
    let Counts {
        kills, forks, pids, ..
    } = counts;
    let Stop {
        status,
        step,
        cap,
        reason,
        ..
    } = stop;
    // A stop of tehas's own is its own cap.
    let mut own = "";
    let mut stop_why = String::new();
    if let Some(rc) = nostart.as_ref().filter(|_| no_result) {
        own = "runner-never-started";
        let ended = if rc.is_empty() {
            "with an exit status that could not be read".to_string()
        } else {
            format!("with the exit status {rc}")
        };
        stop_why = format!("the container ended {ended} and wrote no line of its stream, so the driver wrote no event and no step started");
    } else if timed_secs != "0" && (cap.is_empty() || status == "timeout") {
        own = "wall-clock";
        stop_why = if timed_by == "runner" {
            format!("the cycle reached its time limit, TEHAS_WORK_TIMEOUT={timed_secs}s, at step {step}")
        } else {
            format!("tehas work stopped the container at the time limit of {timed_secs}s")
        };
    } else if stalled_secs != "0" && (cap.is_empty() || status == "stalled") {
        own = "stall";
        stop_why =
            format!("tehas work stopped the container when no log changed for {stalled_secs}s");
    } else if let Some(why) = notes
        .disk_why()
        .filter(|_| cap.is_empty() || status == "stopped")
    {
        own = "disk";
        stop_why = format!("tehas work stopped the container: {why}");
    } else if let Some((by, at)) = stopped.as_ref().filter(|_| cap.is_empty()) {
        let tail = if reason.is_empty() {
            String::new()
        } else {
            format!("; {reason}")
        };
        *reason = runner::cut_reason(&format!(
            "tehas stop ended the cycle, run by {by} at {at}, step {step} in flight{tail}"
        ));
    } else if let Some((name, _)) = signal.as_ref().filter(|_| {
        cap.is_empty() && ["running", "unknown", "interrupted"].contains(&status.as_str())
    }) {
        own = "signal";
        stop_why = if name.is_empty() {
            "a stop signal came to tehas work and it stopped the container".to_string()
        } else {
            format!("SIG{name} came to tehas work and it stopped the container")
        };
    }
    if !own.is_empty() {
        if !((own == "wall-clock" && timed_by == "runner") || own == "runner-never-started") {
            stop_why += &format!(", step {step} in flight");
        }
        if !cap.is_empty() {
            stop_why += &format!("; the runner had named the cap {cap}");
        }
        let tail = if reason.is_empty() {
            String::new()
        } else {
            format!("; {reason}")
        };
        *reason = runner::cut_reason(&format!("{stop_why}{tail}"));
        *cap = own.to_string();
    }
    // #1411: refused starts of a process are the cause of a stop that names
    // none. A cap the run had, and a person's stop, come first.
    let process_limit = cap.is_empty() && forks != "0" && stopped.is_none();
    if process_limit {
        let at = kept(step, |c| c.is_ascii_alphanumeric() || "_.-".contains(c));
        *cap = if at.is_empty() || at == "-" {
            "process-limit".to_string()
        } else {
            cut(&format!("process-limit:{at}"), 80)
        };
        let tail = if reason.is_empty() {
            String::new()
        } else {
            format!("; {reason}")
        };
        let in_flight = if step == "-" {
            String::new()
        } else {
            format!(", step {step} in flight")
        };
        *reason = runner::cut_reason(
            &format!(
                "its container reached its {} (--pids-limit, which follows TEHAS_MAX_CYCLES and TEHAS_SLICE_CONTAINERS) and refused {forks} starts of a process{in_flight}{tail}",
                limit_of(pids)
            ),
        );
    }
    // A container killed from outside the cycle, out of memory or by a kill
    // nobody here sent, with no cap of its own: the kill is its end.
    let container_killed =
        cap.is_empty() && status == "killed" && stopped.is_none() && !process_limit;
    if container_killed {
        *cap = "container-killed".into();
        let in_flight = if step == "-" {
            String::new()
        } else {
            format!(", step {step} in flight")
        };
        let memory = if kills == "0" {
            "no process in it was counted as killed for memory".to_string()
        } else {
            format!("{kills} processes in it were killed for memory")
        };
        let tail = if reason.is_empty() {
            String::new()
        } else {
            format!("; {reason}")
        };
        *reason = runner::cut_reason(&format!(
            "the container was killed with the exit status 137 and tehas did not stop it{in_flight}; {memory}{tail}"
        ));
    }
    if !own.is_empty() {
        CapFrom::Tehas
    } else if process_limit || container_killed {
        CapFrom::Container
    } else {
        CapFrom::Runner
    }
}
