//! What tehas work left beside a cycle's result: the notes of a container
//! that never started, of the stops of tehas and of a person, and of a
//! signal. Each file is read once, and [`Notes`] is never changed after.

use super::{iso, re};
use crate::facts::{two_lines, words, Facts, File};
use crate::runner::{cut, kept};

/// A count of seconds as the notes write one.
pub(super) fn is_secs(s: &str) -> bool {
    re(r"^(0|[1-9][0-9]{0,8})$", s)
}

/// The notes of one cycle.
pub(super) struct Notes {
    /// The container never started: its exit status, empty when the note
    /// could not be read.
    pub(super) nostart: Option<String>,
    /// The seconds of a stall, "0" for none, and the step it was seen at.
    pub(super) stalled: (String, String),
    /// The seconds of the time limit, "0" for none, who stopped the cycle
    /// and the step.
    pub(super) timed: (String, String, String),
    /// The signal's name, empty when not known, and the step.
    pub(super) signal: Option<(String, String)>,
    /// The disk stop (src/scratch.rs): `cap <held> <max>` or
    /// `floor <held> <free> <floor>`, then the step in flight.
    pub(super) disk: Option<(String, Vec<u64>, String)>,
    /// Who ran `tehas stop`, and when.
    pub(super) stopped: Option<(String, String)>,
}

impl Notes {
    /// Why tehas stopped the cycle for the disk, in words.
    pub(super) fn disk_why(&self) -> Option<String> {
        let mib = |b: u64| b >> 20;
        self.disk.as_ref().map(|(word, n, _)| match word.as_str() {
            "cap" => format!(
                "its scratch held {} MiB, over TEHAS_SCRATCH_MAX of {} MiB",
                mib(n[0]),
                mib(n[1])
            ),
            _ => format!(
                "the scratch's disk had {} MiB free, under TEHAS_CYCLE_STOP_FREE of {} MiB, and its scratch was the largest there ({} MiB)",
                mib(n[1]),
                mib(n[2]),
                mib(n[0])
            ),
        })
    }
}

/// The notes of `f`. What cannot be read of them is said in `log`: of a
/// container that never started only for a cycle with no result.
pub(super) fn read(f: &Facts, no_result: bool, log: &mut Vec<String>) -> Notes {
    let issue = f.issue;
    let mut warn = |s: String| log.push(format!("WARN: {s}"));
    // The note of a container that never started. A regular file that could
    // not be read is still the note, with its status not known. A link or a
    // text out of shape is no note, and is said.
    let mut nostart_rc = String::new();
    let mut nostart_seen = false;
    match f.file("nostart") {
        File::Text(t) => {
            nostart_rc = words(t, Some(100)).first().cloned().unwrap_or_default();
            if re(r"^[1-9][0-9]{0,2}$", &nostart_rc) {
                nostart_seen = true;
            } else {
                nostart_rc.clear();
                if no_result {
                    warn(
                        format!("the note of #{issue} that its container never started holds no exit status of 1 to 999, so it is not read"),
                    );
                }
            }
        }
        File::Link if no_result => warn(format!(
            "the note of #{issue} that its container never started is a link, it is not read"
        )),
        File::Unreadable if no_result => {
            nostart_seen = true;
            warn(
                format!("the note of #{issue} that its container never started could not be read, so its exit status is not known"),
            );
        }
        _ => {}
    }
    // The two stop files of tehas work, each read ONCE: its seconds go with
    // its step, so the step below and the stop below cannot disagree. A first
    // word that is no count of seconds is no stop there and here, so neither
    // the step nor the stop of that file counts.
    // A stop file that is there but unusable is said: it is the only account of
    // why tehas stopped the container.
    for (name, what) in [
        ("stalled", "stall"),
        ("timed", "time limit"),
        ("stopped", "tehas stop"),
    ] {
        if f.file(name) == &File::Unreadable {
            warn(format!(
                "the {what} note of #{issue} could not be read, so a stop for it is not recorded"
            ));
        }
    }
    let stalled = match f.file("stalled").text() {
        Some(t) => {
            let (a, b) = two_lines(t);
            let at = cut(
                &kept(&b, |c| c.is_ascii_alphanumeric() || "_.-".contains(c)),
                40,
            );
            if !is_secs(&a) {
                warn(
                    format!("the stall note of #{issue} holds no count of seconds, so the stall is not recorded"),
                );
                ("0".to_string(), String::new())
            } else {
                let s = if at.is_empty() || at == "-" {
                    String::new()
                } else {
                    at
                };
                (a, s)
            }
        }
        None => ("0".into(), String::new()),
    };
    let timed = match f.file("timed").text() {
        Some(t) => {
            let ws = words(t, Some(200));
            let n = ws.first().cloned().unwrap_or_default();
            let by = ws.get(1).cloned().unwrap_or_default();
            let at = ws.get(2).cloned().unwrap_or_default();
            if !is_secs(&n) {
                warn(
                    format!("the time limit note of #{issue} holds no count of seconds, so the stop is not recorded"),
                );
                ("0".to_string(), String::new(), String::new())
            } else {
                let s = if re(r"^[A-Za-z0-9_.:-]{1,40}$", &at) && at != "-" {
                    at
                } else {
                    String::new()
                };
                (n, by, s)
            }
        }
        None => ("0".into(), String::new(), String::new()),
    };
    // The signal note: the signal's name, or - when not known, and the step.
    let signal = f.file("signal").text().map(|t| {
        let ws = words(t, Some(200));
        let word = |i: usize| ws.get(i).cloned().unwrap_or_default();
        let (name, at) = (word(0), word(1));
        let name = if re(r"^(TERM|INT|HUP)$", &name) {
            name
        } else {
            String::new()
        };
        let at = if re(r"^[A-Za-z0-9_.:-]{1,40}$", &at) && at != "-" {
            at
        } else {
            String::new()
        };
        (name, at)
    });
    // The disk stop (src/scratch.rs): `cap <held> <max>` or
    // `floor <held> <free> <floor>`, then the step in flight.
    let disk: Option<(String, Vec<u64>, String)> = f.file("disk").text().and_then(|t| {
        let (a, b) = two_lines(t);
        let ws: Vec<&str> = a.split(' ').collect();
        let figures: Option<Vec<u64>> = ws.iter().skip(1).map(|w| w.parse().ok()).collect();
        let figures = figures?;
        let shaped = matches!((ws[0], figures.len()), ("cap", 2) | ("floor", 3));
        let at = cut(
            &kept(&b, |c| c.is_ascii_alphanumeric() || "_.-".contains(c)),
            40,
        );
        let at = if at == "-" { String::new() } else { at };
        shaped.then(|| (ws[0].to_string(), figures, at))
    });
    // The marker of `tehas stop`.
    let stopped = f.file("stopped").text().and_then(|t| {
        let ws = words(t, Some(200));
        let at = ws.first().cloned().unwrap_or_default();
        let mut by = ws.get(1).cloned().unwrap_or_default();
        if !re(r"^[A-Za-z0-9._-]{1,64}$", &by) {
            by = "name not recorded".into();
        }
        re(r"^(0|[1-9][0-9]{0,9})$", &at).then(|| (by, iso(at.parse().unwrap_or(0))))
    });
    Notes {
        nostart: nostart_seen.then_some(nostart_rc),
        stalled,
        timed,
        signal,
        disk,
        stopped,
    }
}
