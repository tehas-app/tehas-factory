//! A comment approves no start: what this host's work of before
//! `State::CommentsEnded` waits for, told once on each issue it concerns.
//!
//! The record of what was told is `state/approval/<n>.said`, one key for
//! every text here: an issue told once is told no more, whoever comments on
//! it, edits it, or puts a label on it that approves nothing.

use super::{Poll, BLOCKED, READY};
use crate::snapshot::Approval;
use tehas_core::credit::{Credit, Ended, Why as Refused};
use tehas_core::events::{label_state, Event, Events};

/// The key `state/approval/<n>.said` holds of an issue that was told.
pub(super) const READY_WANTED: &str = "wants-ready";

/// What an issue is told whose start no label of an allowed account asks for.
const START: &str = "Tehas starts nothing on this issue as it stands: a comment approves no start.";

/// The same of an issue whose cycle a provider outage parked.
pub(super) const OUTAGE: &str = "Tehas did not start this issue again after the provider outage: the approval it rests on is a comment, and a comment approves no start.";

/// The same of an issue marked as running whose start got no cycle.
pub(super) const UNCLAIMED: &str = "Tehas did not start this issue: the approval on record is a comment, and a comment approves no start.";

/// The same of an issue whose open pull request conflicts.
pub(super) const REFRESH: &str = "Tehas does not refresh this issue's pull request on its own: the approval it rests on is a comment, and a comment approves no start. The pull request conflicts with the branch: a person resolves the conflict, or closes the pull request.";

/// Whether an issue whose label starts nothing was told what it wants.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Told {
    /// Nothing here concerns it.
    No,
    /// This poll tells it.
    Now,
    Before,
}

impl Poll<'_> {
    /// Tells `n` that it wants `tehas:ready`, where the label that asks for
    /// its start was on it when the host's record was made and starts
    /// nothing by the account that applied it. A read that failed says
    /// nothing: a later poll knows more.
    pub(super) fn wants_ready(&mut self, n: u64) -> Told {
        if self.ready_told(n) {
            return Told::Before;
        }
        let (Some(ended), Some(Events::Read(events))) = (
            self.s.comments_ended,
            self.s.issues.get(&n).map(|i| &i.events),
        ) else {
            return Told::No;
        };
        let refused = matches!(
            self.credits.start_credit(n),
            Credit::Not(
                Refused::NotAllowed
                    | Refused::Factory
                    | Refused::Millwright
                    | Refused::NoId
                    | Refused::OtherLabel
                    | Refused::Unordered
                    | Refused::Ambiguous
                    | Refused::Spent
            )
        );
        if !refused || !asked_at(events, ended) {
            return Told::No;
        }
        self.tell_ready(n, START);
        Told::Now
    }

    /// Tells `n` with these words, and how a cycle starts, what it wants,
    /// unless it was told. The label it asks for lifts a hold comment, so one
    /// that holds the issue is named.
    pub(super) fn tell_ready(&mut self, n: u64, say: &'static str) {
        if self.ready_told(n) {
            return;
        }
        self.ready_wanted.push((n, say));
        let say = format!("{say} To start a cycle, an account named in `TEHAS_ALLOWED_LABELERS` applies `{READY}`, and takes it off first where it is on the issue already.{}", self.hold_beside(n));
        if self.dry {
            self.log(format!("would say on #{n}: {say}"));
        } else {
            self.act(super::Action::ApprovalSaid {
                issue: n,
                key: READY_WANTED.to_string(),
                say,
            });
        }
    }

    /// What the notice says of a hold comment on `n`, empty where none counts.
    /// The comments are asked for first, and the poll decides again.
    fn hold_beside(&mut self, n: u64) -> &'static str {
        if !self.c.managed && self.s.comments_ended.is_none() && !self.s.comments_ended_unread {
            return "";
        }
        if self.credits.holds_open(n, 0) {
            self.d.hold_asks.push(super::HoldAsk::own(n, 0));
        }
        match self.credits.unheld(n, 0) {
            Ok(()) => "",
            Err(Ended::Unread(_)) => " If a hold comment holds this issue too, the same label lifts that hold: look for one first.",
            Err(_) => " A hold comment on this issue holds it as well, and the same label lifts that hold: read the comment first.",
        }
    }

    /// The same where the approval `record` of `n` rests on a comment.
    pub(super) fn tell_ready_on(&mut self, n: u64, record: &Approval, say: &'static str) {
        if record.by_comment() {
            self.tell_ready(n, say);
        }
    }

    fn ready_told(&self, n: u64) -> bool {
        self.s.approval_said.get(&n).map(String::as_str) == Some(READY_WANTED)
            || self.ready_wanted.iter().any(|(told, _)| *told == n)
    }

    /// Says that the host's record is missing or does not read, and what holds
    /// until it does. A host that a program manages counts hold comments anyway.
    pub(super) fn record_unread(&mut self) {
        if self.s.comments_ended_unread && !self.c.managed {
            let file = tehas_core::home::Home::of_text(&self.c.home)
                .state(tehas_core::home::State::CommentsEnded);
            self.log(format!(
                "WARN: {} is not there, or holds neither a time nor `none`: a hold comment counts on this host until it does; see \"When the record is missing\" in the manual",
                file.display()
            ));
        }
    }

    /// Whether hold comments count for a start of `n` on a host no program
    /// manages: on one whose record does not say `none`, for an issue that a
    /// label asks for.
    pub(super) fn label_holds(&self, n: u64) -> bool {
        (self.s.comments_ended.is_some() || self.s.comments_ended_unread)
            && self.work(n).is_some_and(|w| {
                let on = w.labels.names();
                super::has(on, READY) || super::has(on, BLOCKED)
            })
    }
}

/// Whether a label that asks for a start was on at `then`, by its events.
fn asked_at(events: &[Event], then: i64) -> bool {
    let before = |e: &&Event| {
        let at = e.at.as_deref().and_then(tehas_core::time::from_iso);
        at.is_some_and(|at| at <= then)
    };
    let before: Vec<Event> = events.iter().filter(before).cloned().collect();
    [READY, BLOCKED]
        .iter()
        .any(|l| label_state(&before, l).event() == "labeled")
}
