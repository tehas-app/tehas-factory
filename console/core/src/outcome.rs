//! The one vocabulary of how a cycle stands and how a run ended, and the one
//! decision of a work line's end. The store keeps a cycle's status and end
//! reason in these words, the MCP server promises them in its schemas, and
//! analytics counts runs by the ends `end` decides.

use crate::exit;
use tehas_ports::events::FaultClass;

/// The word for a status no writer of this vocabulary said.
pub const UNKNOWN: &str = "unknown";

/// The runner's status of an issue in its result: pi-rukas's pipeline states,
/// and `not-started` for a group member it never ran.
pub const RUNNER: [&str; 6] = [
    "running",
    "merged",
    "handoff",
    "aborted",
    "interrupted",
    "not-started",
];

/// The step in which the lean driver gives a run back to a person, the last of
/// every run that it gives back.
const HANDBACK: &str = "handback";

/// The step a run stopped in, of the steps of its result in their order: the
/// last, or the one before it where lean gave the run back. Empty when the
/// result names none. The cycle signs a park's marker with it, and analytics
/// keeps it, from which `factory_park` gives the same signature.
pub fn stopped_at<S: AsRef<str>>(steps: &[S]) -> &str {
    let mut back = steps.iter().rev().map(AsRef::as_ref);
    match back.next() {
        Some(HANDBACK) => back.next().filter(|s| !s.is_empty()).unwrap_or(HANDBACK),
        last => last.unwrap_or(""),
    }
}

/// tehas's own words: for a cycle it stopped (`killed`, `stalled`,
/// `timeout`, `stopped`), whose issue closed under it, that never ran
/// (`refused`), or that died without saying so (`lost`).
pub const TEHAS: [&str; 7] = [
    "killed", "stalled", "timeout", "stopped", "closed", "refused", "lost",
];

/// What `cycles.end_reason` can hold: the CHECK list of the store's schema.
/// A status word outside it ends as `unknown`.
pub const END_REASONS: [&str; 12] = [
    "closed",
    "merged",
    "handoff",
    "parked",
    "failed",
    "stopped",
    "timeout",
    "killed",
    "lost",
    "interrupted",
    "stalled",
    UNKNOWN,
];

/// Every status word a cycle can carry: the runner's, tehas's, the end
/// reasons the store keeps, and `unknown`.
pub const STATUSES: [&str; 16] = [
    "running",
    "merged",
    "handoff",
    "aborted",
    "interrupted",
    "not-started",
    "killed",
    "stalled",
    "timeout",
    "stopped",
    "closed",
    "refused",
    "lost",
    "parked",
    "failed",
    UNKNOWN,
];

/// The word itself when a cycle can carry it, `unknown` for any other.
pub fn status(word: &str) -> &str {
    if STATUSES.contains(&word) {
        word
    } else {
        UNKNOWN
    }
}

/// The end reason of a status word: the word when `cycles.end_reason` takes
/// it, `unknown` for any other.
pub fn end_reason(word: &str) -> &str {
    if END_REASONS.contains(&word) {
        word
    } else {
        UNKNOWN
    }
}

/// How a run ended, in the words of the runs table: `offered` an open
/// change, not parked; `merged`; `handoff` to a person; `parked`; `failed`;
/// `refused`, no cycle ran; `stopped`, closed, interrupted or stopped. `end`
/// decides which. The set is closed: a new word is a major change.
pub const OUTCOMES: [&str; 7] = [
    "offered", "merged", "handoff", "parked", "failed", "refused", "stopped",
];

/// The outcomes of a run that stopped for a person: the ones a park comment
/// follows.
pub const STOPS: [&str; 4] = ["handoff", "parked", "failed", "refused"];

/// The runner's exit status when it refused the issue.
pub const RUNNER_REFUSED: u8 = 40;

/// The exit statuses of a start that ran no cycle: the runner refused, or
/// `tehas work` started none.
pub const REFUSED_EXITS: [u8; 6] = [
    exit::work::NO_PUSH,
    exit::work::NOT_STARTED,
    exit::work::BUSY,
    RUNNER_REFUSED,
    exit::USAGE,
    exit::SETTINGS,
];

/// The status words of a cycle that failed: tehas stopped it (`killed`,
/// `stalled`, `timeout`), the runner aborted, it said nothing readable, or
/// it died without a word (`lost`).
pub const FAILED: [&str; 7] = [
    "killed", "stalled", "timeout", "aborted", UNKNOWN, "failed", "lost",
];

/// What decides a work line's end. `outcome` is the status word, `None`
/// when the line has none, which counts as `unknown`; `status` the exit
/// status; `change` whether the line names a change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Line<'a> {
    pub outcome: Option<&'a str>,
    pub status: Option<i64>,
    pub change: bool,
    pub parked: bool,
    pub failure_kind: Option<&'a str>,
}

/// The caps of a handoff whose open pull request waits only for a merge.
/// `lens-fix-reposition` is a second review round whose fix could not be laid
/// on the branch: the branch already holds the first round's fix, reviewed and
/// pushed, so a park there threw a finished pull request back to a person. It
/// was the top cap from 2026-10-31, 32 parks, all with the pull request open.
pub fn waits_only_for_a_merge(cap: &str) -> bool {
    matches!(cap, "awaiting-human-merge" | "lens-fix-reposition")
}

/// The end of a work line, a word of `OUTCOMES`: the first row that
/// matches.
///
/// 1. `merged`, not parked: `merged`
/// 2. `closed`, `interrupted` or `stopped`, not parked: `stopped`
/// 3. `refused`: `refused`
/// 4. an exit status of `REFUSED_EXITS`: `refused`
/// 5. a change, not parked: `offered`
/// 6. `handoff`: `handoff`
/// 7. a word of `FAILED`, or a failure kind other than `cap`: `failed`
/// 8. any other line: `parked`
///
/// A parked line never ends `merged`, `stopped` or `offered`, so every
/// parked line ends with a word of `STOPS`.
pub fn end(line: &Line) -> &'static str {
    let outcome = line.outcome.unwrap_or(UNKNOWN);
    let free = !line.parked;
    if outcome == "merged" && free {
        "merged"
    } else if matches!(outcome, "closed" | "interrupted" | "stopped") && free {
        "stopped"
    } else if outcome == "refused"
        || line
            .status
            .is_some_and(|s| REFUSED_EXITS.iter().any(|&r| i64::from(r) == s))
    {
        "refused"
    } else if line.change && free {
        "offered"
    } else if outcome == "handoff" {
        "handoff"
    } else if FAILED.contains(&outcome)
        || line
            .failure_kind
            .is_some_and(|k| !k.is_empty() && k != "cap")
    {
        "failed"
    } else {
        "parked"
    }
}

/// Who ended a run, as the industry's platform port tells it. No caller has
/// one yet: a cycle runs in the factory's own container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndedBy {
    Command,
    Bound,
    Platform,
    Unknown,
}

/// Whose fault an end was, and whether a retry may help. The flag is advice
/// to a reader and starts nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    pub class: FaultClass,
    pub retry: bool,
}

/// The caps that say a limit the cycle was given ended it, without the step
/// a cap may name after `:`. `fault_tests` holds every other cap the runner
/// or tehas names to a list of those that are none, each with its reason.
const LIMIT_CAPS: [&str; 13] = [
    "wall-clock",
    "stall",
    "disk",
    "process-limit",
    "turns",
    "deadline",
    "child-timeout",
    "spawn-backstop",
    "verify-timeout",
    "lens-review-timeout",
    "plan-timeout",
    "dependency-timeout",
    "token-budget",
];

/// The failure kind that says a time the cycle was given ended it, whatever
/// the cap. `fault_tests` holds every other kind the runner names.
const LIMIT_KIND: &str = "timeout";

fn limit_cap(cap: &str) -> bool {
    LIMIT_CAPS.contains(&cap.split(':').next().unwrap_or(cap))
}

/// Whose fault the end of a work line was, None for an end with no such word:
/// `failed` always has one, `handoff` and `parked` only `provider`, any other
/// end none. `provider` says that the model's provider was out. The first row
/// that matches:
///
/// 1. the provider was out, or the failure kind is `provider`: `provider`
/// 2. the platform ended the run: `platform`
/// 3. its bound ended the run, the cap is one of `LIMIT_CAPS`, or the failure
///    kind is `LIMIT_KIND`: `limit`
/// 4. its command ended the run, or nobody says who did, and the failure kind
///    is another than `cap`: `model`
/// 5. anything else: `unknown`
pub fn fault(
    line: &Line,
    cap: Option<&str>,
    provider: bool,
    ended_by: Option<EndedBy>,
) -> Option<Fault> {
    let end = end(line);
    let kind = line.failure_kind.filter(|k| !k.is_empty());
    let class = if !matches!(end, "failed" | "handoff" | "parked") {
        return None;
    } else if provider || kind == Some("provider") {
        FaultClass::Provider
    } else if end != "failed" {
        return None;
    } else if ended_by == Some(EndedBy::Platform) {
        FaultClass::Platform
    } else if ended_by == Some(EndedBy::Bound)
        || cap.is_some_and(limit_cap)
        || kind == Some(LIMIT_KIND)
    {
        FaultClass::Limit
    } else if matches!(ended_by, None | Some(EndedBy::Command)) && kind.is_some_and(|k| k != "cap")
    {
        FaultClass::Model
    } else {
        FaultClass::Unknown
    };
    let retry = match class {
        FaultClass::Provider | FaultClass::Platform => true,
        FaultClass::Model | FaultClass::Limit | FaultClass::Unknown => false,
    };
    Some(Fault { class, retry })
}

/// A history line as far as a run of the same parks goes. `how` is the step,
/// the cap, the park's reason and the failure's kind and cause, each `None`
/// when the line has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParkLine<'a> {
    pub issue: u64,
    pub work: bool,
    pub parked: bool,
    pub provider: bool,
    pub how: [Option<&'a str>; 5],
}

impl ParkLine<'_> {
    // A park, and not the park of a provider outage, which has its own rule
    // of retries.
    fn park(&self) -> bool {
        self.parked && !self.provider
    }
}

/// The count of the parks in a row that stopped exactly as each line did, 0
/// on a line that has none. `lines` are in the order the store wrote them. A
/// run is the parks of one issue with all of `how` equal, each the end
/// written just after the other, the parks of an outage skipped. A merge, a
/// handoff or any other end breaks a run. Only these lines count: a list
/// that begins partway through a run gives its first line no count.
pub fn repeats(lines: &[ParkLine]) -> Vec<u64> {
    use std::collections::HashMap;
    let mut counts = vec![0u64; lines.len()];
    // By issue: its end written last, outages skipped, and its park seen last.
    let (mut end, mut park): (HashMap<u64, usize>, HashMap<u64, usize>) = Default::default();
    for (i, line) in lines.iter().enumerate() {
        if line.park() {
            let run = end
                .get(&line.issue)
                .map(|&e| &lines[e])
                .is_some_and(|before| before.park() && before.how == line.how);
            if run {
                counts[i] = park.get(&line.issue).map_or(0, |&p| counts[p]) + 1;
            }
            park.insert(line.issue, i);
        } else if line.work && !line.parked {
            park.remove(&line.issue);
        }
        if line.work && !line.provider {
            end.insert(line.issue, i);
        }
    }
    counts
}

#[cfg(test)]
mod end_tests;
#[cfg(test)]
mod fault_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn set(words: &[&'static str]) -> BTreeSet<&'static str> {
        let s: BTreeSet<_> = words.iter().copied().collect();
        assert_eq!(s.len(), words.len(), "a word twice in {words:?}");
        s
    }

    #[test]
    fn a_run_stopped_in_its_last_step_or_the_one_before_it_was_given_back() {
        for (steps, at) in [
            (&["ready", "ci", "handback"][..], "ci"),
            (&["ready", "decline"][..], "decline"),
            (&["handback", "review"][..], "review"),
            (&["handback"][..], "handback"),
            (&["", "handback"][..], "handback"),
            (&[][..], ""),
        ] {
            assert_eq!(super::stopped_at(steps), at, "{steps:?}");
        }
    }

    #[test]
    fn the_statuses_are_the_runner_tehas_and_the_end_reasons() {
        let mut want = set(&RUNNER);
        want.extend(set(&TEHAS));
        want.extend(set(&END_REASONS));
        want.insert(UNKNOWN);
        assert_eq!(set(&STATUSES), want);
    }

    #[test]
    fn a_word_outside_is_unknown() {
        for w in STATUSES {
            assert_eq!(status(w), w);
        }
        for w in ["", "completed", "crash", "Merged", "not an end", "landed"] {
            assert_eq!(status(w), UNKNOWN, "{w}");
        }
    }

    #[test]
    fn an_end_reason_is_a_status_and_the_rest_end_as_unknown() {
        for w in END_REASONS {
            assert!(STATUSES.contains(&w), "{w}");
            assert_eq!(end_reason(w), w);
        }
        for w in ["running", "aborted", "refused", "not-started", ""] {
            assert_eq!(end_reason(w), UNKNOWN, "{w}");
        }
    }

    #[test]
    fn the_stops_are_outcomes() {
        set(&OUTCOMES);
        for w in STOPS {
            assert!(OUTCOMES.contains(&w), "{w}");
        }
    }

    // A new outcome word is a stop or not by a decision, not by being left out
    // of the stops: the outcomes that are no stop are exactly these three.
    #[test]
    fn the_outcomes_that_are_no_stop_are_an_offer_a_merge_and_stopped() {
        let rest: BTreeSet<_> = set(&OUTCOMES).difference(&set(&STOPS)).copied().collect();
        assert_eq!(rest, set(&["offered", "merged", "stopped"]));
    }

    #[test]
    fn a_run_of_the_same_parks_counts_from_its_second() {
        let park = |issue, cap| ParkLine {
            issue,
            work: true,
            parked: true,
            provider: false,
            how: [Some("develop"), Some(cap), None, None, None],
        };
        let outage = ParkLine {
            provider: true,
            ..park(7, "x")
        };
        let offered = ParkLine {
            parked: false,
            ..park(7, "x")
        };
        let lines = [
            park(7, "a"),
            park(8, "a"),
            outage,
            park(7, "a"),
            park(7, "a"),
            park(7, "b"),
            offered,
            park(7, "b"),
        ];
        assert_eq!(repeats(&lines), [0, 0, 0, 1, 2, 0, 0, 0]);
    }

    #[test]
    fn every_failed_word_is_a_status() {
        for w in set(&FAILED) {
            assert!(STATUSES.contains(&w), "{w}");
        }
    }
}
