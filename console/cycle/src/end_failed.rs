//! Which step of a cycle's end failed, and whose fault the failure was
//! (#1726): the record `tehas_core::end_fault` keeps, made from what the
//! cycle left and what its report could not post.
//!
//! The push and the pull request are pi-rukas's, in its `commit-pr` step: a
//! cycle that stopped there with no pull request, on words that name a push,
//! a pull request or GitHub, failed one of them. The handoff comment is the
//! host's: a handoff that reached no comment failed it. The words are read
//! only for the fixed list of `end_fault::words`, so nothing the agent wrote
//! goes on record. The result is the container's, so a push or a pull request
//! it names is on record as one the host did not see fail, and the poll
//! finishes nothing on it.

use crate::runner::{Entry, Progress};
use tehas_core::end_fault::EndFault;
use tehas_ports::Outcome;

/// Why a write of the report failed: the site's typed answer of it. Nothing
/// failed with words of its own any more: every write goes through the
/// ports, and the ports answer is the whole of what is kept.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    Answered(Outcome),
}

/// The step pi-rukas pushes and opens its pull request in.
const COMMIT_PR: &str = "commit-pr";

/// The issue's entry of a result, as the runner wrote it.
pub(crate) fn entry(result: &str, issue: u64) -> Option<Entry> {
    let all = crate::runner::results(result).unwrap_or_default();
    crate::runner::last_issue_entry(&all, issue).cloned()
}

/// What a cycle left: its result, its progress summary and whether it has a
/// pull request; and what the report's handoff comment failed with, when it
/// failed.
pub struct Left<'a> {
    pub issue: u64,
    pub attempt: u64,
    pub result: Option<&'a str>,
    pub progress: Option<&'a str>,
    pub pr: bool,
    pub handoff_failed: Option<&'a Failure>,
}

/// The record of a failed end, or None for an end with no failed step.
pub fn of(l: &Left, now: i64) -> Option<EndFault> {
    if !l.pr {
        if let Some((step, said)) = commit_pr(l) {
            return Some(EndFault::new(l.issue, l.attempt, step, &said, now));
        }
    }
    l.handoff_failed.map(|failed| {
        let Failure::Answered(o) = failed;
        let fault = EndFault {
            github: o.sites_fault(),
            why: o.line().to_string(),
            ..EndFault::new(l.issue, l.attempt, "handoff", "", now)
        };
        EndFault {
            host: true,
            ..fault
        }
    })
}

/// The push or the pull request of `commit-pr`, and what it said.
fn commit_pr(l: &Left) -> Option<(&'static str, String)> {
    let e = l.result.and_then(|r| entry(r, l.issue)).unwrap_or_default();
    let p = l.progress.and_then(Progress::of).unwrap_or_default();
    let ef = e.failure.object().cloned().unwrap_or_default();
    let pf = p.failure.object().cloned().unwrap_or_default();
    let there = e.failed_step.str() == COMMIT_PR
        || ef.step.str() == COMMIT_PR
        || e.cap.str() == format!("step-failed:{COMMIT_PR}")
        || pf.step.str() == COMMIT_PR;
    if !there {
        return None;
    }
    let said: String = [
        ef.message.str(),
        ef.provider_message.str(),
        ef.cause.str(),
        p.reason.str(),
        pf.cause.str(),
    ]
    .iter()
    .filter(|t| !t.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join("\n");
    let low = said.to_ascii_lowercase();
    let pr = ["pull request", "pr create", "createpullrequest", "/pulls"]
        .iter()
        .any(|w| low.contains(w));
    let push = low.contains("push") || low.contains("returned error");
    if push {
        Some(("push", said))
    } else if pr {
        Some(("pr", said))
    } else if low.contains("github") || !tehas_core::end_fault::words(&said).is_empty() {
        // A failure of GitHub that names neither: the push comes first.
        Some(("push", said))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(failure: &str) -> String {
        format!(
            r#"{{"schemaVersion":5,"issues":[{{"issue":7,"status":"handoff","failedStep":"commit-pr","failure":{failure}}}]}}"#
        )
    }

    fn left<'a>(result: &'a str, pr: bool, handoff: Option<&'a Failure>) -> Left<'a> {
        Left {
            issue: 7,
            attempt: 2,
            result: Some(result),
            progress: None,
            pr,
            handoff_failed: handoff,
        }
    }

    #[test]
    fn a_push_that_failed_is_on_record_on_the_results_words() {
        let r = result(
            r#"{"kind":"tooling","step":"commit-pr","message":"git push failed: The requested URL returned error: 502"}"#,
        );
        let f = of(&left(&r, false, None), 100).unwrap();
        // The words name the step and hold only the fixed list: whose fault
        // the failure was is told by a typed answer alone, so a record made
        // from the results says none.
        assert_eq!(
            (f.step.as_str(), f.github, f.why.as_str(), f.at, f.attempt),
            ("push", false, "returned error: 502", 100, 2)
        );
        // The host did not see it fail, so the sentence names no side and
        // the poll does not finish it.
        assert!(!f.host);
        assert_eq!(f.failure(), "its push failed (returned error: 502)");
        assert!(matches!(f.due(101), tehas_core::end_fault::Due::Never(_)));
    }

    #[test]
    fn a_pull_request_failure_is_told_by_its_step_words_alone() {
        let r = result(
            r#"{"kind":"tooling","message":"gh pr create: HTTP 422: Validation Failed (a pull request already exists)"}"#,
        );
        let f = of(&left(&r, false, None), 100).unwrap();
        assert_eq!((f.step.as_str(), f.github), ("pr", false));
        let r = result(r#"{"message":"gh pr create: HTTP 429: Too Many Requests"}"#);
        let f = of(&left(&r, false, None), 100).unwrap();
        assert_eq!((f.step.as_str(), f.github), ("pr", false));
    }

    #[test]
    fn a_step_that_is_not_githubs_is_no_record() {
        let r = result(r#"{"message":"cargo test failed in other.rs"}"#);
        assert_eq!(of(&left(&r, false, None), 100), None);
        let r = r#"{"schemaVersion":5,"issues":[{"issue":7,"failedStep":"develop","failure":{"message":"HTTP 502"}}]}"#;
        assert_eq!(of(&left(r, false, None), 100), None);
    }

    #[test]
    fn a_cycle_with_its_pull_request_failed_only_what_came_after() {
        let r = result(r#"{"message":"git push: HTTP 502"}"#);
        assert_eq!(of(&left(&r, true, None), 100), None);
        let failed = Failure::Answered(Outcome::Unavailable {
            why: tehas_ports::Passing::Server,
            sent: tehas_ports::Sent::Maybe,
        });
        let f = of(&left(&r, true, Some(&failed)), 100).unwrap();
        assert_eq!((f.step.as_str(), f.github, f.host), ("handoff", true, true));
    }

    #[test]
    fn a_handoff_the_site_did_not_take_is_its_fault_and_one_it_refused_is_not() {
        use tehas_ports::{Passing, Refusal, Sent};
        let r = result(r#"{"message":"git push: connection refused"}"#);
        let failed = Failure::Answered(Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::No,
        });
        let f = of(&left(&r, true, Some(&failed)), 100).unwrap();
        assert_eq!((f.step.as_str(), f.github, f.host), ("handoff", true, true));
        assert_eq!(f.why, "the site failed");
        for (o, github) in [
            (Outcome::Refused(Refusal::Invalid), false),
            (Outcome::NotFound, false),
            (Outcome::Forbidden, false),
            (
                Outcome::Unavailable {
                    why: Passing::Timeout,
                    sent: Sent::Maybe,
                },
                true,
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::No,
                },
                true,
            ),
        ] {
            let failed = Failure::Answered(o.clone());
            let f = of(&left(&r, true, Some(&failed)), 100).unwrap();
            assert_eq!(f.github, github, "{o:?}");
        }
    }

    #[test]
    fn the_progress_names_the_step_when_the_result_does_not() {
        let l = Left {
            issue: 7,
            attempt: 1,
            result: None,
            progress: Some(
                r#"{"reason":"push rejected: HTTP 503","failure":{"step":"commit-pr"}}"#,
            ),
            pr: false,
            handoff_failed: None,
        };
        let f = of(&l, 5).unwrap();
        assert_eq!((f.step.as_str(), f.github), ("push", false));
    }
}
