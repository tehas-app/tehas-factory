//! The laws of `mergeStateStatus`. A driver merges on CLEAN: it is said only
//! of a head whose own checks passed, or that has none, and that was still
//! the head once they were read.

use serde_json::Value;
use tehas_adapter_api::typed::decode;
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::fake::World;
use tehas_ports::{
    self as p, ChangeState, CheckStatus, Conclusion, Mergeable, NotMergeable, Outcome, Overall,
    Passing, Refusal, Sent, Unread,
};

use crate::asks::{asks, bad, good};
use crate::common::run_gh;
use crate::gh_change::{change, commit, list, merged};
use crate::listener::{listen, Then};
use crate::served::Forge;

const LINE: [&str; 5] = ["pr", "view", "7", "--json", "headRefOid,mergeStateStatus"];
pub const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const B: &str = "cccccccccccccccccccccccccccccccccccccccc";

pub const PASSED: CheckStatus = CheckStatus::Done(Conclusion::Passed);
pub const FAILED: CheckStatus = CheckStatus::Done(Conclusion::Failed);

pub fn at(head: &str) -> p::ChangeDigest {
    let mut c = change(7);
    c.head_commit = commit(head);
    c
}

pub fn one(c: p::ChangeDigest) -> Vec<u8> {
    list(vec![c])
}

pub fn runs(all: &[CheckStatus]) -> Vec<p::Check> {
    let named = |(n, s): (usize, &CheckStatus)| p::Check::new(format!("c{n}"), *s);
    all.iter().enumerate().map(named).collect()
}

pub fn checks(all: &[CheckStatus]) -> Vec<u8> {
    let sum = Overall::of(&runs(all));
    summed(all, sum)
}

pub fn summed(all: &[CheckStatus], sum: Overall) -> Vec<u8> {
    let mut checks = p::Checks::default();
    (checks.runs, checks.overall) = (runs(all), sum);
    good(checks)
}

/// The head and the state that are printed, and the head each read of the
/// checks was for, None for a read of the change.
fn told(answers: Vec<Vec<u8>>) -> (String, String, Vec<Option<String>>) {
    let (head, state, asked, err) = printed(say(answers));
    assert_eq!(err, "");
    (head, state, asked)
}

/// The same, and what stands on standard error.
fn printed(end: Vec<Then>) -> (String, String, Vec<Option<String>>, String) {
    let on = listen(end);
    let (status, out, err) = run_gh(&on.sock, &LINE);
    assert_eq!(status, 0, "{err}");
    let read: Value = serde_json::from_str(&out).unwrap();
    let said = |name: &str| read[name].as_str().unwrap().to_string();
    let asked = asks(&on.came()).into_iter().map(|ask| {
        (ask.method == "checks").then(|| {
            let (at, named): (p::CommitId, Option<String>) = decode(&ask.args).unwrap();
            assert_eq!(named, None, "a read of some of the checks");
            at.as_str().to_string()
        })
    });
    let asked = asked.collect();
    (said("headRefOid"), said("mergeStateStatus"), asked, err)
}

fn state(answers: Vec<Vec<u8>>) -> String {
    told(answers).1
}

#[test]
fn clean_is_for_checks_that_passed_or_none() {
    for (all, said) in [
        (&[][..], "CLEAN"),
        (&[PASSED], "CLEAN"),
        (&[PASSED, CheckStatus::Done(Conclusion::Skipped)], "CLEAN"),
        (&[FAILED], "UNSTABLE"),
        (&[PASSED, FAILED], "UNSTABLE"),
        (&[CheckStatus::Queued], "UNSTABLE"),
        (&[PASSED, CheckStatus::Running], "UNSTABLE"),
        (&[CheckStatus::Done(Conclusion::Cancelled)], "UNSTABLE"),
        (
            &[PASSED, CheckStatus::Done(Conclusion::Unknown)],
            "UNSTABLE",
        ),
    ] {
        let got = told(vec![one(at(A)), checks(all), one(at(A))]);
        let want = (
            A.to_string(),
            said.to_string(),
            vec![None, Some(A.into()), None],
        );
        assert_eq!(got, want, "{all:?}");
    }
}

/// The checks of one head say nothing of the next.
#[test]
fn a_head_that_moved_is_told_by_its_own_checks() {
    let read = vec![None, Some(A.to_string()), None, Some(B.to_string()), None];
    for (first, then, said) in [
        (PASSED, FAILED, "UNSTABLE"),
        (PASSED, CheckStatus::Queued, "UNSTABLE"),
        (FAILED, PASSED, "CLEAN"),
    ] {
        let got = told(vec![
            one(at(A)),
            checks(&[first]),
            one(at(B)),
            checks(&[then]),
            one(at(B)),
        ]);
        assert_eq!(got, (B.to_string(), said.to_string(), read.clone()));
    }
}

#[test]
fn a_head_that_keeps_moving_is_unknown() {
    let heads = [A, B, A, B];
    let mut answers = vec![one(at(heads[0]))];
    for head in &heads[1..] {
        answers.extend([checks(&[PASSED]), one(at(head))]);
    }
    let (head, said, asked, err) = printed(say(answers.clone()));
    assert_eq!((head.as_str(), said.as_str()), (B, "UNKNOWN"));
    assert_eq!(asked.len(), 7);
    let moved = "the head of the pull request moved each time its checks were read";
    assert!(err.contains(moved), "{err}");
    assert_eq!(unknown(say(answers)), moved);
}

/// The reads that this state is asked with, which end with `end`: it is
/// UNKNOWN, and one line on standard error says why.
fn unknown(end: Vec<Then>) -> String {
    let (_, said, _, err) = printed(end);
    assert_eq!(said, "UNKNOWN", "{err}");
    let line = LINE.join(" ");
    let why = err
        .strip_prefix(&format!("gh: {line}: mergeStateStatus is UNKNOWN: "))
        .and_then(|rest| rest.strip_suffix(" (tehas-forge)\n"));
    let why = why.unwrap_or_else(|| panic!("{err}"));
    assert_eq!(err.lines().count(), 1, "{err}");
    why.to_string()
}

fn say(answers: Vec<Vec<u8>>) -> Vec<Then> {
    answers.into_iter().map(Then::Say).collect()
}

const NO_RIGHT: &str = "forbidden: this container may not ask this, or this actor may not do it";
const INCONSISTENT: &str = "unread inconsistent: the answer does not agree with itself";

#[test]
fn checks_that_may_not_be_read_are_said_to_be() {
    let typed = bad(Outcome::Forbidden);
    let frame = wire::reply(&Reply::Outcome(Outcome::Forbidden, None));
    for answer in [typed, frame] {
        let why = unknown(say(vec![one(at(A)), answer]));
        assert!(
            why.starts_with("the checks may not be read here: forbidden: "),
            "{why}"
        );
    }
    let frame = wire::reply(&Reply::Outcome(Outcome::Forbidden, None));
    let why = unknown(say(vec![one(at(A)), frame]));
    assert_eq!(why, format!("the checks may not be read here: {NO_RIGHT}"));
}

/// A read that failed is never taken for no checks, nor for passed ones.
#[test]
fn checks_that_could_not_be_read_are_unknown_and_said() {
    let away = Outcome::Unavailable {
        why: Passing::Timeout,
        sent: Sent::No,
    };
    for (why, name) in [
        (away, "unavailable not-sent timeout"),
        (Outcome::NotFound, "not-found"),
        (Outcome::SignedOut, "signed-out"),
        (Outcome::Unread(Unread::Cut), "unread cut"),
        (
            Outcome::Refused(Refusal::Unsupported),
            "refused unsupported",
        ),
    ] {
        let said = unknown(say(vec![one(at(A)), bad(why)]));
        let begin = format!("the checks could not be read: {name}: ");
        assert!(said.starts_with(&begin), "{said}");
    }
    // The connection breaks, or the answer is of another call.
    let cut = vec![Then::Say(one(at(A))), Then::Cut(Vec::new())];
    for end in [cut, say(vec![one(at(A)), one(at(A))])] {
        let said = unknown(end);
        assert!(
            said.starts_with("the checks could not be read: no-reply: "),
            "{said}"
        );
    }
}

#[test]
fn a_second_read_that_failed_is_unknown_and_said() {
    let what = "the pull request could not be read again after its checks";
    let mut other = at(A);
    other.no = p::ChangeNo::new(8).unwrap();
    for (answer, name) in [
        (bad(Outcome::Forbidden), "forbidden"),
        (bad(Outcome::Unread(Unread::Malformed)), "unread malformed"),
        (list(vec![]), "not-found"),
        (one(other), "unread inconsistent"),
    ] {
        let said = unknown(say(vec![one(at(A)), checks(&[PASSED]), answer]));
        assert!(said.starts_with(&format!("{what}: {name}: ")), "{said}");
    }
}

/// Neither the sum nor the checks are believed against the other.
#[test]
fn a_sum_that_is_not_of_its_checks_is_unknown_and_said() {
    for (all, overall) in [
        (&[FAILED][..], Overall::Pass),
        (&[CheckStatus::Running], Overall::None),
        (&[], Overall::Pass),
        (&[PASSED], Overall::Fail),
        (&[PASSED], Overall::Unknown),
    ] {
        let said = unknown(say(vec![one(at(A)), summed(all, overall)]));
        let want = format!("the checks could not be read: {INCONSISTENT}");
        assert_eq!(said, want, "{all:?} {overall:?}");
    }
}

/// The site has not decided yet, or ended the change: there is nothing to
/// say beside it.
#[test]
fn the_sites_own_unknown_says_nothing() {
    let mut open = at(A);
    open.merge_state = Mergeable::Unknown;
    let mut ended = at(A);
    ended.state = merged();
    for c in [open, ended] {
        for before in [vec![], vec![one(at(A)), checks(&[PASSED])]] {
            let (_, said, _, err) = printed(say([before, vec![one(c.clone())]].concat()));
            assert_eq!((said.as_str(), err.as_str()), ("UNKNOWN", ""));
        }
    }
}

/// What the change itself says goes before its checks, which are then not
/// asked for.
#[test]
fn a_change_that_cannot_merge_is_never_clean() {
    let closed = ChangeState::Closed { at: p::At::new(1) };
    let mut ended = Vec::new();
    for state in [merged(), closed] {
        let mut c = at(A);
        c.state = state;
        ended.push((c, "UNKNOWN"));
    }
    let mut draft = at(A);
    draft.draft = true;
    ended.push((draft, "DRAFT"));
    for (state, said) in [
        (Mergeable::Unknown, "UNKNOWN"),
        (Mergeable::No(NotMergeable::Conflict), "DIRTY"),
        (Mergeable::No(NotMergeable::Behind), "BEHIND"),
        (Mergeable::No(NotMergeable::Draft), "DRAFT"),
        (Mergeable::No(NotMergeable::Blocked), "BLOCKED"),
        (Mergeable::No(NotMergeable::ChecksFailing), "BLOCKED"),
        (Mergeable::No(NotMergeable::ReviewWanted), "BLOCKED"),
        (Mergeable::No(NotMergeable::Unknown), "UNKNOWN"),
    ] {
        let mut c = at(A);
        c.merge_state = state;
        ended.push((c, said));
    }
    for (c, said) in ended {
        let first = told(vec![one(c.clone())]);
        assert_eq!((first.1.as_str(), first.2.len()), (said, 1), "{c:?}");
        // And where it came to that while the checks were read.
        let after = state(vec![one(at(A)), checks(&[PASSED]), one(c)]);
        assert_eq!(after, said);
    }
}

#[test]
fn the_checks_are_read_only_where_the_state_is_asked() {
    let on = listen(vec![Then::Say(one(at(A)))]);
    let (status, _, err) = run_gh(&on.sock, &["pr", "view", "7", "--json", "mergeable"]);
    assert_eq!((status, err.as_str()), (0, ""));
    assert_eq!(on.came().frames.len(), 1);
}

#[test]
fn the_state_through_a_supervisor_follows_the_head() {
    let world = World::new()
        .named("acme/widget")
        .change(7, "fix/x", |c| c.merge_state(Mergeable::Yes));
    let old = world.head("fix/x").unwrap();
    let world = world.check(&old, p::Check::new("ci".to_string(), PASSED));
    let forge = Forge::on(&world);
    let said = || -> Value { serde_json::from_str(&forge.gh(&LINE)).unwrap() };
    let clean = serde_json::json!({ "headRefOid": old.as_str(), "mergeStateStatus": "CLEAN" });
    assert_eq!(said(), clean);
    let new = world.push("fix/x", "more", "alice");
    let world = world.check(&new, p::Check::new("ci".to_string(), CheckStatus::Running));
    let unstable =
        serde_json::json!({ "headRefOid": new.as_str(), "mergeStateStatus": "UNSTABLE" });
    assert_eq!(said(), unstable);
    drop(world);
}
