//! The poll finishes a cycle whose push or pull request failed on the code
//! host's side (#1726, part 5 of #823): the same `tehas-cycle finish` the ask
//! of `tehas:finish` runs (src/finish.rs), from the kept workspace, with no
//! ask.
//!
//! The cycle's report keeps the record (`tehas_core::end_fault`). A try is
//! made at the first poll after the failure, the next at least ten minutes
//! after the one before, three at most, all within the hour after the failure.
//! A try that opens the draft removes the record and tells the issue. A try
//! the finish could not wait through is counted. A refusal of anything else, the tries
//! spent or the hour over leave the cycle stopped for the ask, and the issue is
//! told so once.
//!
//! The finish runs only on a base that holds: the approval its cycle rests
//! on must carry proof and come from an account the list names now, or be
//! the host's own. Without one the cycle stops for the ask, told once. So it
//! does once `tehas:ready` was taken off the issue, or the epic that approval
//! came from, or a comment holds either; while that was not read it waits, and
//! no try is counted.
//!
//! Nothing else is finished: a step the host did not see fail, which only the
//! cycle's own result names, a request's own 4xx, a handoff comment, a failed
//! test, a review or a park. An issue that carries `tehas:finish` is the ask's,
//! which takes the record over, so a finish is never run twice. A running
//! issue waits, and so does one whose own read shows the finish label, or
//! does not show the parked label: a label missing from a read is no
//! evidence. An issue read closed, or carrying a label of one taken on
//! again, has its record removed: a person took it on.

use crate::decide::Halt;
use crate::finish::Reply;
use crate::snapshot::{Approval, Base};
use crate::Settings;
use serde_json::Value;
use tehas_core::end_fault::{Due, EndFault, TRIES};
use tehas_core::text::disarm;
use tehas_ports::FinishResult;

/// The most records one poll reads the issue of and finishes. The rest wait
/// for the next poll.
pub const PER_POLL: usize = 3;

const PARKED: &str = "needs-human-attention";
/// A label that says a person or the factory took the issue on again.
const TAKEN: [&str; 3] = ["tehas:ready", "tehas:running", "tehas:awaiting-merge"];

/// What the step knows of one record.
pub struct Case {
    pub rec: EndFault,
    /// The issue carries `tehas:finish`, or a cycle of it runs or starts in
    /// this poll.
    pub held: bool,
    /// The issue as its site gives it; None when it was not read or
    /// the read failed.
    pub issue: Option<Value>,
    /// The issue's approval on record, read as [`Approval`]; Err when the
    /// store did not answer. Only read for a case this poll would try.
    pub approval: Result<Option<Approval>, ()>,
}

/// What the step needs of the host.
pub trait Hands {
    /// Whether the approval `root` that the cycle rests on still stands, asked
    /// last, for a finish that would run now.
    fn stands(&mut self, n: u64, root: &Base) -> Result<(), Halt>;
    /// Whether the finish runs. The hands of a dry poll say `would` in its place
    /// and answer no.
    fn goes(&mut self, would: String) -> bool;
    /// The draft's URL, or the one line of why not.
    fn finish(&mut self, n: u64, reason: &str) -> Result<String, String>;
    fn say(&mut self, n: u64, reply: Reply);
    fn log(&mut self, line: String);
    /// Write the record; false when it was not written.
    fn keep(&mut self, r: &EndFault) -> bool;
    fn drop(&mut self, n: u64);
}

/// Whether a refusal of `tehas-cycle finish` is one to try again: only the
/// command that did not end within its bound, where the code host may have
/// taken the time. The words a refusal said decide nothing.
pub fn githubs(why: &str) -> bool {
    why.starts_with("tehas-cycle finish did not end within")
}

fn labels(issue: &Value) -> Vec<&str> {
    issue["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l["name"].as_str())
        .collect()
}

/// What the issue's own read says of its record.
enum Verdict {
    /// The record no longer stands: a person took the issue on.
    Drop(String),
    /// Nothing is finished this poll, and the record stays.
    Wait(String),
    Go,
}

/// The verdict on the issue as its own read gives it: closed, or a label of
/// one taken on present, drops the record. The finish label present holds
/// it for the ask, and the parked label absent holds it too.
fn verdict(issue: &Value) -> Verdict {
    if issue["state"]
        .as_str()
        .is_some_and(|s| !s.eq_ignore_ascii_case("open"))
    {
        return Verdict::Drop("the issue is closed".into());
    }
    let l = labels(issue);
    if let Some(t) = TAKEN.iter().find(|t| l.contains(t)) {
        return Verdict::Drop(format!("the issue carries {t}"));
    }
    if l.contains(&crate::finish::LABEL) {
        return Verdict::Wait(format!("the issue carries {}", crate::finish::LABEL));
    }
    if !l.contains(&PARKED) {
        return Verdict::Wait(format!("the issue does not carry {PARKED}"));
    }
    Verdict::Go
}

/// The reply of a try that opened the draft.
pub fn opened(r: &EndFault, url: &str) -> Reply {
    let text = format!(
        "The last cycle of this issue stopped because {}. Tehas finished it from the kept workspace on its own and opened a draft pull request: {}\n\nNothing in the draft is vouched for by the cycle's gate: the finish rebased its branch onto the default branch and ran no gate after that. The checks and the review decide on it as on any other pull request.",
        r.failure(),
        disarm(url)
    );
    Reply::new(r.issue, FinishResult::Opened, true, text)
}

/// The reply once the poll stops trying.
pub fn stopped(r: &EndFault) -> Reply {
    let text = format!(
        "The last cycle of this issue stopped because {}. Tehas tried to finish it on its own and stopped: {}. It waits for `{}`: write a comment that starts with the millwright's finish marker for this issue, the reason after it, and apply the label: {}.",
        r.failure(),
        disarm(&r.stopped),
        crate::finish::LABEL,
        crate::finish::ASK_FORM
    );
    Reply::new(r.issue, FinishResult::Stopped, true, text)
}

fn stop(r: &mut EndFault, why: String, hands: &mut dyn Hands) {
    r.stopped = why;
    r.said = true;
    let n = r.issue;
    hands.log(format!("auto-finish #{n}: stopped: {}", r.stopped));
    if hands.keep(r) {
        hands.say(n, stopped(r));
    }
}

/// The log says that the record waits for `why`, which is not its approval: what
/// it waited for before is over, and the record keeps that no longer.
fn wait(r: &mut EndFault, why: &str, hands: &mut dyn Hands) {
    hands.log(format!("auto-finish #{}: waits: {why}", r.issue));
    if !r.waits.is_empty() {
        r.waits.clear();
        hands.keep(r);
    }
}

/// The order the poll at `now` takes the records of `cases` in: those that
/// waited when a poll last looked come after the others, and the last place goes
/// round as for the asks ([`crate::finish::turns`]).
pub fn order(cases: &mut [Case], now: i64) {
    let of = |waited: bool| {
        let c = cases.iter().filter(|c| c.rec.waits.is_empty() != waited);
        c.map(|c| c.rec.issue).collect()
    };
    let first = crate::finish::turns(of(false), of(true), now);
    let place = |c: &Case| first.iter().position(|n| *n == c.rec.issue);
    cases.sort_by_key(|c| place(c).unwrap_or(PER_POLL));
}

/// Whether the step reads the issue of `r` at `now`: a try is due and nothing
/// holds it.
pub fn wants(c: &Case, now: i64) -> bool {
    !c.held && c.rec.due(now) == Due::Now
}

/// The step over the records, in order.
pub fn step(cases: Vec<Case>, now: i64, hands: &mut dyn Hands, settings: &Settings) {
    let mut seen = 0;
    for c in cases {
        let mut r = c.rec;
        let n = r.issue;
        match r.due(now) {
            Due::At(_) => continue,
            // Said once, and only for a failure the poll would have finished.
            Due::Never(why) => {
                if r.github && r.host && r.step != "handoff" && !r.said {
                    stop(&mut r, why, hands);
                }
                continue;
            }
            Due::Now => {}
        }
        if c.held || seen >= PER_POLL {
            continue;
        }
        seen += 1;
        let Some(issue) = c.issue else {
            wait(&mut r, "the issue could not be read", hands);
            continue;
        };
        match verdict(&issue) {
            Verdict::Drop(why) => {
                hands.log(format!("auto-finish #{n}: dropped: {why}"));
                hands.drop(n);
                continue;
            }
            Verdict::Wait(why) => {
                wait(&mut r, &why, hands);
                continue;
            }
            Verdict::Go => {}
        }
        // H1: the automatic finish runs on a base that holds: a proven row
        // whose account the list names now, or the host's own. Without one
        // the cycle stops for the ask, told once.
        let by_comment = matches!(&c.approval, Ok(Some(rec)) if rec.by_comment());
        let root = match &c.approval {
            Err(()) => {
                wait(&mut r, "its approval could not be read", hands);
                continue;
            }
            Ok(Some(rec)) => rec.base(),
            Ok(None) => None,
        };
        let Some(root) = root.filter(|b| b.stands(settings)) else {
            if !r.said {
                let why = match by_comment {
                    true => "the approval its cycle rests on is a comment, which lets nothing new begin",
                    false => "the approval its cycle rests on has no proof, or is by an account that no longer may label",
                };
                stop(&mut r, why.to_string(), hands);
            }
            continue;
        };
        // No person acts here: a removal or a hold since ends the approval, as
        // it does for a retry.
        match hands.stands(n, &root) {
            Ok(()) => {}
            Err(Halt::Ended(why)) => {
                stop(&mut r, why, hands);
                continue;
            }
            Err(Halt::Unread(why)) => {
                hands.log(format!(
                    "auto-finish #{n}: waits: {why}; {} by an allowed account finishes it without that",
                    crate::finish::LABEL
                ));
                // Kept for the reply of a record that waits out its hour.
                if r.waits != why {
                    r.waits = why;
                    hands.keep(&r);
                }
                continue;
            }
        }
        r.waits.clear();
        let k = r.tries.len() + 1;
        let reason = format!(
            "The cycle stopped because {}. The poll finished it from the kept workspace on its own, try {k} of {TRIES}.",
            r.failure()
        );
        let would = format!(
            "would finish #{n} on its own, try {k} of {TRIES}, which may open its pull request, and say there what came of it: {}",
            r.failure()
        );
        if !hands.goes(would) {
            continue;
        }
        match hands.finish(n, &reason) {
            Ok(url) => {
                hands.log(format!(
                    "auto-finish #{n}: opened {url}, try {k} of {TRIES}: {}",
                    r.failure()
                ));
                hands.drop(n);
                hands.say(n, opened(&r, &url));
            }
            Err(why) if githubs(&why) => {
                r.tries.push(now);
                match r.due(now) {
                    Due::Never(stop_why) => {
                        stop(&mut r, format!("{stop_why}, the last: {why}"), hands)
                    }
                    _ => {
                        hands.log(format!(
                            "auto-finish #{n}: try {k} of {TRIES} failed on the code host's side: {why}"
                        ));
                        if !hands.keep(&r) {
                            hands.log(format!("WARN: the try of #{n} is not on record"));
                        }
                    }
                }
            }
            Err(why) => {
                r.tries.push(now);
                stop(&mut r, format!("its finish was refused: {why}"), hands);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Default)]
    struct Fake {
        /// The answers of `finish`, in order; the URL once they run out.
        answers: Vec<Result<String, String>>,
        finished: Vec<(u64, String)>,
        said: Vec<(u64, Reply)>,
        log: Vec<String>,
        kept: Vec<EndFault>,
        dropped: Vec<u64>,
        /// Why the approval does not let the finish begin.
        over: Option<Halt>,
    }

    impl Hands for Fake {
        fn goes(&mut self, _: String) -> bool {
            true
        }
        fn stands(&mut self, _: u64, _: &Base) -> Result<(), Halt> {
            self.over.clone().map_or(Ok(()), Err)
        }
        fn finish(&mut self, n: u64, reason: &str) -> Result<String, String> {
            self.finished.push((n, reason.to_string()));
            if self.answers.is_empty() {
                Ok("https://github.com/acme/widget/pull/90".into())
            } else {
                self.answers.remove(0)
            }
        }
        fn say(&mut self, n: u64, reply: Reply) {
            self.said.push((n, reply));
        }
        fn log(&mut self, line: String) {
            self.log.push(line);
        }
        fn keep(&mut self, r: &EndFault) -> bool {
            self.kept.push(r.clone());
            true
        }
        fn drop(&mut self, n: u64) {
            self.dropped.push(n);
        }
    }

    const AT: i64 = 1_000_000;
    /// The fixed line the typed server answer gives the record, quoted
    /// beside the failure where the laws read it.
    const SITE_FAILED: &str = "the site failed; it may have been sent";

    /// The answer of a site that failed the call itself.
    fn site_failed() -> tehas_ports::Outcome {
        tehas_ports::Outcome::Unavailable {
            why: tehas_ports::Passing::Server,
            sent: tehas_ports::Sent::Maybe,
        }
    }

    fn settings() -> Settings {
        Settings::parse(&json!({
            "TEHAS_ALLOWED_LABELERS": "alice bob",
            "TEHAS_MILLWRIGHT_LOGIN": "acme-millwright[bot]",
        }))
    }

    /// A shaped approval whose base is a proven person's row by `by`.
    fn approval(by: &str, proof: Option<&str>) -> Approval {
        let mut a = json!({"at": "2026-11-01T10:00:00Z", "by": by, "how": "approved",
            "body_sha256": "a".repeat(64), "links": []});
        if let Some(p) = proof {
            a["proof"] = json!(p);
        }
        Approval::of(&a)
    }

    fn parked() -> Value {
        json!({"number": 7, "state": "open", "labels": [{"name": PARKED}]})
    }

    /// A record of a code-host failure the host saw itself, made from the
    /// typed answer as the cycle's report makes it.
    fn seen(n: u64, step: &str, at: i64) -> EndFault {
        EndFault {
            host: true,
            ..EndFault::of_outcome(n, 1, step, &site_failed(), at)
        }
    }

    fn case(step: &str) -> Case {
        Case {
            rec: seen(7, step, AT),
            held: false,
            issue: Some(parked()),
            approval: Ok(Some(approval("alice", Some("event")))),
        }
    }

    /// The finish label on the issue's own read holds the record for the
    /// ask: nothing is finished, and the record stays.
    #[test]
    fn the_automatic_finish_holds_for_a_finish_mark_on_its_own_read() {
        let mut f = Fake::default();
        let c = Case {
            issue: Some(json!({"number": 7, "state": "open",
                "labels": [{"name": PARKED}, {"name": crate::finish::LABEL}]})),
            ..case("push")
        };
        step(vec![c], AT + 60, &mut f, &settings());
        assert!(f.finished.is_empty(), "{:?}", f.finished);
        assert!(f.dropped.is_empty(), "{:?}", f.dropped);
        assert_eq!(
            f.log,
            vec![format!(
                "auto-finish #7: waits: the issue carries {}",
                crate::finish::LABEL
            )]
        );
    }

    #[test]
    fn a_failure_only_the_cycles_result_names_is_never_finished_or_said() {
        for at in [AT + 60, AT + 3700] {
            let mut f = Fake::default();
            let c = Case {
                rec: EndFault::of_outcome(7, 1, "push", &site_failed(), AT),
                held: false,
                issue: Some(parked()),
                approval: Ok(Some(approval("alice", Some("event")))),
            };
            assert!(!wants(&c, at));
            step(vec![c], at, &mut f, &settings());
            assert!(f.finished.is_empty() && f.said.is_empty() && f.kept.is_empty());
        }
    }

    /// One poll at `now` over the record, as the last poll left it.
    fn poll(rec: EndFault, now: i64, answers: Vec<Result<String, String>>) -> (Fake, EndFault) {
        let mut f = Fake {
            answers,
            ..Fake::default()
        };
        let c = Case {
            rec: rec.clone(),
            held: false,
            issue: Some(parked()),
            approval: Ok(Some(approval("alice", Some("event")))),
        };
        step(vec![c], now, &mut f, &settings());
        let next = f.kept.last().cloned().unwrap_or(rec);
        (f, next)
    }

    /// An approval that ended stops the record, told once. One that was not
    /// read leaves it as it is, with no try counted.
    #[test]
    fn a_finish_asks_last_whether_its_approval_still_stands() {
        let over = |halt| {
            let mut f = Fake {
                over: Some(halt),
                ..Fake::default()
            };
            step(vec![case("push")], AT + 60, &mut f, &settings());
            assert!(f.finished.is_empty(), "{:?}", f.finished);
            f
        };
        let f = over(Halt::Ended("it ended".into()));
        assert_eq!(f.kept[0].stopped, "it ended");
        assert!(f.kept[0].tries.is_empty());
        assert_eq!(f.said.len(), 1);
        let f = over(Halt::Unread("nobody knows".into()));
        assert!(f.said.is_empty() && f.dropped.is_empty());
        let line = "auto-finish #7: waits: nobody knows; ";
        assert!(f.log[0].starts_with(line), "{:?}", f.log);
        assert!(f.log[0].contains(crate::finish::LABEL), "{:?}", f.log);
        // What it waited for is on record, once, and nothing else is.
        let kept = f.kept[0].clone();
        let mut rec = case("push").rec;
        rec.waits = "nobody knows".into();
        assert_eq!(f.kept, [rec]);
        // The issue is told of it when the hour is over.
        let (f, told) = poll(kept.clone(), AT + 3700, vec![]);
        assert!(f.finished.is_empty());
        assert!(
            told.stopped.ends_with("it waited: nobody knows"),
            "{told:?}"
        );
        assert!(f.said[0].1.text.contains("nobody knows"));
        // A try that began waits for nothing more.
        let late = "tehas-cycle finish did not end within 300 seconds";
        let (_, tried) = poll(kept, AT + 120, vec![Err(late.into())]);
        assert_eq!((tried.tries.len(), &*tried.waits), (1, ""));
    }

    /// The issue is told of no reason that was gone when a poll last looked.
    #[test]
    fn a_record_that_waits_for_something_else_keeps_no_older_reason() {
        let other = json!({"number": 7, "state": "open", "labels": []});
        for (issue, approval) in [
            (None, Ok(None)),
            (Some(other), Ok(None)),
            (Some(parked()), Err(())),
        ] {
            let mut c = Case {
                issue,
                approval,
                ..case("push")
            };
            c.rec.waits = "an old reason".into();
            let mut f = Fake::default();
            step(vec![c], AT + 60, &mut f, &settings());
            assert_eq!((f.kept.len(), &*f.kept[0].waits), (1, ""));
            let (f, _) = poll(f.kept[0].clone(), AT + 3700, vec![]);
            assert!(!f.said[0].1.text.contains("an old"), "{:?}", f.said);
        }
    }

    /// Records that waited come after those that did not, and each gets its turn.
    #[test]
    fn a_record_that_waited_is_taken_after_the_others() {
        let mut turned = std::collections::BTreeSet::new();
        for now in 0..200 {
            let of = |n| {
                let mut rec = seen(n, "push", AT);
                rec.waits = if n < 5 { "something" } else { "" }.into();
                Case {
                    rec,
                    ..case("push")
                }
            };
            let mut cases: Vec<_> = (1..=6).map(of).collect();
            order(&mut cases, now);
            let took: Vec<u64> = cases.iter().map(|c| c.rec.issue).collect();
            assert_eq!(took.len(), 6);
            assert_eq!(took[..2], [5, 6], "{now}");
            turned.insert(took[2]);
        }
        assert_eq!(turned.into_iter().collect::<Vec<_>>(), [1, 2, 3, 4]);
    }

    #[test]
    fn a_push_the_site_failed_once_is_finished_on_the_next_poll() {
        let mut f = Fake::default();
        step(vec![case("push")], AT + 60, &mut f, &settings());
        assert_eq!(f.finished.len(), 1);
        assert!(f.finished[0].1.contains(&format!(
            "its push failed on the code host's side ({SITE_FAILED})"
        )));
        assert!(f.finished[0].1.contains("try 1 of 3"));
        assert_eq!(f.dropped, vec![7]);
        assert_eq!(f.said[0].1.markers, [finish(7, FinishResult::Opened)]);
        assert!(f.said[0]
            .1
            .text
            .contains("https://github.com/acme/widget/pull/90"));
        assert_eq!(
            f.log,
            vec![format!(
                "auto-finish #7: opened https://github.com/acme/widget/pull/90, try 1 of 3: its push failed on the code host's side ({SITE_FAILED})"
            )]
        );
    }

    #[test]
    fn a_pull_request_the_finish_times_out_on_three_times_is_left_for_the_ask() {
        let again = || {
            vec![Err(
                "tehas-cycle finish did not end within 300 seconds".to_string()
            )]
        };
        let rec = case("pr").rec;
        let (f, rec) = poll(rec, AT + 60, again());
        assert_eq!((f.finished.len(), rec.tries.len(), f.said.len()), (1, 1, 0));
        // Too soon: the next try is ten minutes after the first.
        let (f, rec) = poll(rec, AT + 600, again());
        assert!(f.finished.is_empty());
        let (f, rec) = poll(rec, AT + 660, again());
        assert_eq!((f.finished.len(), rec.tries.len()), (1, 2));
        let (f, rec) = poll(rec, AT + 1260, again());
        assert_eq!((f.finished.len(), rec.tries.len()), (1, 3));
        assert!(rec.said);
        assert!(rec.stopped.starts_with("3 tries failed, the last: "));
        assert_eq!(f.said.len(), 1);
        assert_eq!(f.said[0].1.markers, [finish(7, FinishResult::Stopped)]);
        assert!(f.said[0].1.text.contains("tehas:finish"));
        // Said once: the polls after it run and say nothing.
        let (f, _) = poll(rec, AT + 1900, again());
        assert!(f.finished.is_empty() && f.said.is_empty() && f.kept.is_empty());
    }

    /// A record whose answer was the request's own: a 4xx of the request,
    /// told typed, is never tried.
    #[test]
    fn a_request_the_site_refused_is_not_retried_and_nothing_is_said() {
        let mut f = Fake::default();
        let own = tehas_ports::Outcome::Refused(tehas_ports::Refusal::Invalid);
        step(
            vec![Case {
                rec: EndFault::of_outcome(7, 1, "pr", &own, AT),
                ..case("pr")
            }],
            AT + 60,
            &mut f,
            &settings(),
        );
        assert!(f.finished.is_empty() && f.said.is_empty() && f.kept.is_empty());
    }

    #[test]
    fn a_refusal_that_is_not_githubs_stops_at_once() {
        let rec = case("push").rec;
        let (f, rec) = poll(
            rec,
            AT + 60,
            vec![Err("the rebase onto main stopped on a conflict".into())],
        );
        assert_eq!(f.finished.len(), 1);
        assert_eq!(
            rec.stopped,
            "its finish was refused: the rebase onto main stopped on a conflict"
        );
        assert_eq!(f.said.len(), 1);
    }

    #[test]
    fn an_issue_asked_with_tehas_finish_or_running_is_not_run() {
        let mut c = case("push");
        c.held = true;
        assert!(!wants(&c, AT + 60));
        let mut f = Fake::default();
        step(vec![c], AT + 60, &mut f, &settings());
        assert!(f.finished.is_empty() && f.dropped.is_empty());
    }

    #[test]
    fn an_issue_a_person_took_on_has_its_record_removed() {
        for issue in [
            json!({"state": "closed", "labels": [{"name": PARKED}]}),
            json!({"state": "open", "labels": [{"name": PARKED}, {"name": "tehas:ready"}]}),
        ] {
            let mut c = case("push");
            c.issue = Some(issue);
            let mut f = Fake::default();
            step(vec![c], AT + 60, &mut f, &settings());
            assert!(f.finished.is_empty());
            assert_eq!(f.dropped, vec![7]);
        }
    }

    /// The parked label missing from the issue's own read is no evidence
    /// that a person took it on: the record stays, and nothing is finished.
    #[test]
    fn the_automatic_finish_keeps_its_record_when_the_parked_mark_is_only_absent() {
        let mut f = Fake::default();
        let c = Case {
            issue: Some(json!({"number": 7, "state": "open", "labels": []})),
            ..case("push")
        };
        step(vec![c], AT + 60, &mut f, &settings());
        assert!(f.finished.is_empty(), "{:?}", f.finished);
        assert!(f.dropped.is_empty(), "{:?}", f.dropped);
        assert_eq!(
            f.log,
            vec![format!(
                "auto-finish #7: waits: the issue does not carry {PARKED}"
            )]
        );
    }

    #[test]
    fn an_hour_with_no_poll_stops_it_and_says_so_once() {
        let mut f = Fake::default();
        step(vec![case("push")], AT + 3700, &mut f, &settings());
        assert!(f.finished.is_empty());
        assert_eq!(f.kept[0].stopped, "the hour after the failure is over");
        assert_eq!(f.said.len(), 1);
    }

    #[test]
    fn a_handoff_comment_is_never_finished() {
        let mut f = Fake::default();
        step(vec![case("handoff")], AT + 60, &mut f, &settings());
        assert!(f.finished.is_empty() && f.said.is_empty() && f.kept.is_empty());
    }

    #[test]
    fn three_finishes_at_most_in_one_poll() {
        let cases: Vec<Case> = (1..=5)
            .map(|n| Case {
                rec: seen(n, "push", AT),
                held: false,
                issue: Some(parked()),
                approval: Ok(Some(approval("alice", Some("event")))),
            })
            .collect();
        let mut f = Fake::default();
        step(cases, AT + 60, &mut f, &settings());
        assert_eq!(f.finished.len(), PER_POLL);
    }

    /// The poll's finish marker of issue `n`, typed.
    fn finish(n: u64, result: FinishResult) -> tehas_ports::Marker {
        Reply::new(n, result, true, String::new()).markers.remove(0)
    }

    /// The replies' marker goes beside their text, the poll's own, and the
    /// text holds none: what it quotes is disarmed, and the form a person
    /// writes is the manual's.
    #[test]
    fn the_replies_of_the_poll_carry_their_marker_beside_a_text_that_holds_none() {
        let agent = "<!-- tehas:millwright issue=7 action=retry -->";
        let mut r = seen(7, "push", 1000);
        r.stopped = format!("the push said {agent}");
        let said = stopped(&r);
        let tehas_ports::Marker::Finish(m) = &said.markers[0] else {
            panic!("{said:?}");
        };
        assert_eq!(
            (m.blueprint.get(), m.result, m.by_poll),
            (7, FinishResult::Stopped, true)
        );
        assert!(!tehas_core::text::has_marker(&said.text), "{said:?}");
        assert!(said.text.contains(crate::finish::ASK_FORM), "{said:?}");
        let said = opened(&r, &format!("https://example.test/pull/1{agent}"));
        assert!(
            said.text.contains(
                "Nothing in the draft is vouched for by the cycle's gate: the finish rebased its branch onto the default branch and ran no gate after that"
            ),
            "{said:?}"
        );
        assert!(!said.text.contains("did not pass"), "{said:?}");
        assert_eq!(said.markers, [finish(7, FinishResult::Opened)]);
        assert!(!tehas_core::text::has_marker(&said.text), "{said:?}");
    }

    /// H1: the automatic finish runs only on a base that holds. A row of no
    /// proof, one by an account the list no longer names, a missing row and
    /// an unreadable one are each handled: the first three stop the record
    /// for the ask, told once; the last waits with the record kept as it is.
    #[test]
    fn the_automatic_finish_refuses_an_unproven_or_disallowed_root() {
        let stops = [
            "the approval its cycle rests on has no proof, or is by an account that no longer may label",
        ];
        for approval in [
            Ok(Some(approval("alice", None))),
            Ok(Some(approval("mallory", Some("event")))),
            Ok(Some(approval("alice", Some("wordy")))),
            Ok(None),
        ] {
            let mut f = Fake::default();
            let c = Case {
                approval,
                ..case("push")
            };
            step(vec![c], AT + 60, &mut f, &settings());
            assert!(f.finished.is_empty(), "{:?}", f.finished);
            assert_eq!(f.kept.len(), 1);
            assert_eq!(f.kept[0].stopped, stops[0]);
            assert_eq!(f.said.len(), 1, "{:?}", f.said);
            assert!(f.log[0].contains(stops[0]), "{:?}", f.log);
        }
        // Told once: the next poll of a record already said says nothing.
        let mut f = Fake::default();
        let mut rec = seen(7, "push", AT);
        rec.said = true;
        let c = Case {
            rec,
            held: false,
            issue: Some(parked()),
            approval: Ok(Some(approval("alice", None))),
        };
        step(vec![c], AT + 60, &mut f, &settings());
        assert!(f.said.is_empty() && f.kept.is_empty(), "{:?}", f.said);
        // Unreadable: it waits, the record untouched and nothing said.
        let mut f = Fake::default();
        let c = Case {
            approval: Err(()),
            ..case("push")
        };
        step(vec![c], AT + 60, &mut f, &settings());
        assert!(f.finished.is_empty() && f.said.is_empty() && f.kept.is_empty());
        assert_eq!(
            f.log,
            vec!["auto-finish #7: waits: its approval could not be read".to_string()]
        );
        // The host's own row needs no account on the list: the finish runs.
        let mut f = Fake::default();
        let host = json!({"at": "2026-11-01T10:00:00Z", "by": "host",
            "how": "host", "body_sha256": "a".repeat(64), "links": [],
            "proof": "host"});
        let c = Case {
            approval: Ok(Some(Approval::of(&host))),
            ..case("push")
        };
        step(vec![c], AT + 60, &mut f, &settings());
        assert_eq!(f.finished.len(), 1, "{:?}", f.log);
    }

    /// The retry row of a parked cycle is no base of its own: the automatic
    /// finish reads the root it rests on, and a root off the list stops it
    /// as much as a row of no proof.
    #[test]
    fn the_automatic_finish_reads_the_root_of_a_derived_row() {
        let sum = "a".repeat(64);
        let retry = |root_proof: Option<&str>, root_by: &str| {
            let mut root = json!({"at": "2026-11-01T09:00:00Z", "by": root_by,
                "how": "approved", "body_sha256": sum});
            if let Some(p) = root_proof {
                root["proof"] = json!(p);
            }
            Approval::of(&json!({"at": "2026-11-01T10:00:00Z", "by": "tehas-bot",
                "how": "outage-retry", "body_sha256": sum, "links": [],
                "proof": "event", "rests_on": root}))
        };
        let mut f = Fake::default();
        let c = Case {
            approval: Ok(Some(retry(Some("event"), "alice"))),
            ..case("push")
        };
        step(vec![c], AT + 60, &mut f, &settings());
        assert_eq!(f.finished.len(), 1, "the root holds: {:?}", f.log);
        for (proof, by) in [(None, "alice"), (Some("event"), "mallory")] {
            let mut f = Fake::default();
            let c = Case {
                approval: Ok(Some(retry(proof, by))),
                ..case("push")
            };
            step(vec![c], AT + 60, &mut f, &settings());
            assert!(f.finished.is_empty(), "{proof:?} {by}");
            assert_eq!(f.kept[0].stopped, "the approval its cycle rests on has no proof, or is by an account that no longer may label");
        }
    }
}
