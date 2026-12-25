//! What a planning session rests on, and whether that still stands with no
//! new act of a person: the one rule of a turn that waited, for its lock or
//! for its token. The dispatcher asks it of what a poll read, and a turn of
//! what it reads itself. Nothing is read here.

use crate::credit::{AskedBy, Credits, Ended, EndedOn, GrantLabel, Why};
use serde::{Deserialize, Deserializer};

/// What a planning session was opened on, as its record says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opened {
    pub at: Option<i64>,
    /// The label, empty when the record names none.
    pub label: String,
    /// The factory opened it itself, for the park of a cycle.
    pub auto: bool,
    /// The label event it was opened on, None on a record of before 2.3's
    /// store and of a session opened by hand, and the epic that one is on.
    pub event: Option<String>,
    pub epic: Option<u64>,
}

/// A planning session as `plan-show` gives it, as far as its turn's right to
/// run goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub running: bool,
    /// When its last turn began on record.
    pub started: Option<i64>,
    /// When the site says the person's reply was given that began that turn,
    /// None where none did or the record does not say.
    pub replied: Option<i64>,
    pub opened: Opened,
}

/// The fields of a row of `plan-show` that a [`Record`] is made of.
#[derive(Deserialize)]
struct Row {
    running: Option<bool>,
    started_at: Option<i64>,
    turns: Option<i64>,
    answers: Option<Vec<Answer>>,
    opened_at: Option<i64>,
    label: Option<String>,
    auto: Option<bool>,
    event_id: Option<String>,
    epic_issue: Option<u64>,
}

#[derive(Deserialize)]
struct Answer {
    turn: Option<i64>,
    millwright: Option<bool>,
    at: Option<i64>,
}

impl Record {
    /// The record of a row; an error where it cannot be read as one.
    pub fn of<'de, D: Deserializer<'de>>(row: D) -> Result<Record, D::Error> {
        let row = Row::deserialize(row)?;
        let next = row.turns.map(|t| t + 1);
        let mut answers = row.answers.into_iter().flatten();
        let answer = answers.find(|a| next.is_some() && a.turn == next);
        let person = answer.filter(|a| a.millwright == Some(false));
        Ok(Record {
            running: row.running == Some(true),
            started: row.started_at,
            replied: person.and_then(|a| a.at),
            opened: Opened {
                at: row.opened_at,
                label: row.label.unwrap_or_default(),
                auto: row.auto == Some(true),
                event: row.event_id,
                epic: row.epic_issue,
            },
        })
    }
}

/// The approval a cycle rests on, for a session the factory opened for its
/// park.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Root {
    /// When it was given.
    pub at: Option<i64>,
    /// Where it was given with a label: the label event.
    pub event: Option<String>,
}

/// A planning session of `issue`, as its records and the site say it now.
#[derive(Clone, Copy, Debug)]
pub struct Session<'a> {
    pub issue: u64,
    pub opened: &'a Opened,
    /// The epic the issue is a part of now.
    pub parent: Option<u64>,
    /// The approval its cycle rests on, None where the record holds none, and
    /// an error where it was not read.
    pub root: Result<Option<&'a Root>, ()>,
    /// The host only reads (`TEHAS_READ_ONLY`), so it took no label off.
    pub read_only: bool,
}

/// What is known of a hold on an approval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeldBy {
    /// Whether a comment holds this issue is still to ask.
    Open(u64),
    Ended(EndedOn),
}

impl Credits {
    /// Whether the label the session `s` rests on still stands with no act of
    /// a person: no removal ended it since it was given. The answer is the
    /// epic it came from, if one, and since when a hold counts against it. A
    /// person's reply was given at `replied`, and what a record names the
    /// label event of when the site says of that. One opened for a park whose
    /// cycle began on no label goes by when that approval was given: a comment
    /// by the site's time, and `tehas start` by the host's own, which no other
    /// clock knows of. For any other record that names no event, of before
    /// 2.3's store or of a session opened by hand, the host's time `kept`
    /// stands in.
    pub fn session_stands(
        &self,
        s: &Session<'_>,
        kept: Option<i64>,
        replied: Option<i64>,
    ) -> Result<(Option<u64>, i64), EndedOn> {
        let n = s.issue;
        let from = self.session_from(s)?;
        let since = match (replied, &s.opened.event) {
            (Some(at), _) => at,
            (None, Some(event)) => {
                let given = from.unwrap_or(n);
                let since = match s.read_only {
                    true => self.begun_since_read_only(given, event),
                    false => self.begun_since(given, event),
                };
                since.map_err(|e| (given, e))?
            }
            (None, None) => {
                (s.unlabelled_at().or(kept)).ok_or((n, Ended::Unread(Why::Unordered)))?
            }
        };
        self.outlasts_from(n, from, since)?;
        Ok((from.filter(|p| *p != n), since))
    }

    /// The issue whose label a planning session rests on, its own or an
    /// epic: the one the label event is on that the record names, wherever the
    /// issue is a part now. A record that names none is one of before 2.3's
    /// store, or of a session opened by hand, and for those alone the rest is
    /// asked. One the factory opened for a park has no label behind it and
    /// rests on what the cycle rests on, whether or not the host takes an
    /// approval of that kind still. A person's label behind any other is
    /// on the issue itself. The rest came from the epic, the one the issue is a
    /// part of now, and for one the millwright asked for there is no answer
    /// where there is none.
    fn session_from(&self, s: &Session<'_>) -> Result<Option<u64>, EndedOn> {
        let (n, on) = (s.issue, s.opened);
        if on.event.is_some() {
            return Ok(Some(on.epic.unwrap_or(n)));
        }
        let at = on.at.ok_or((n, Ended::Unread(Why::Unordered)))?;
        if on.auto {
            let Ok(root) = s.root else {
                return Ok(None);
            };
            if let Some(root) = root {
                return Ok(self.given_on(n, s.parent, root.event.as_deref()));
            }
        }
        let label = GrantLabel::named(&on.label).filter(|_| !on.auto);
        let asked = label.map_or(AskedBy::Unsaid, |l| self.asked_by(n, l, at));
        Ok(match (asked, s.parent) {
            (AskedBy::Person, _) | (AskedBy::Unsaid, None) => Some(n),
            (_, Some(epic)) => Some(epic),
            (AskedBy::Millwright, None) => None,
        })
    }

    /// The issue the label event `event` of an approval of `n`, a part of
    /// `parent` now, is on, `n` where it names none. None when it is found on
    /// neither `n` nor an epic.
    pub fn given_on(&self, n: u64, parent: Option<u64>, event: Option<&str>) -> Option<u64> {
        let Some(id) = event else {
            return Some(n);
        };
        self.event_on(id).or_else(|| {
            // Not found: on the issue itself or on its epic now, where that
            // one's history was not read whole.
            let mut may = [Some(n), parent].into_iter().flatten();
            may.find(|i| self.holds_event(*i, id).is_none())
        })
    }

    /// Whether an approval that `n` has from the issue `from`, itself or an
    /// epic, still stands since `since`: the epic, and when, if only that one
    /// was approved anew. Where the epic it came from is not known, only a
    /// person's own label on `n` since stands.
    pub fn outlasts_from(
        &self,
        n: u64,
        from: Option<u64>,
        since: i64,
    ) -> Result<Option<(u64, i64)>, EndedOn> {
        let own = || self.outlasts(n, since).map_err(|e| (n, e));
        match from {
            Some(epic) if epic != n => {
                let anew = self.outlasts_epic(n, epic, since)?;
                Ok(anew.map(|at| (epic, at)))
            }
            Some(_) => own().map(|()| None),
            None => {
                own()?;
                match self.approved_since(n, since) {
                    true => Ok(None),
                    false => Err((n, Ended::Unread(Why::EventUnfound))),
                }
            }
        }
    }

    /// What is known of a hold on `n`, or on `epic` where its approval of
    /// `since` came from that one. The epic is asked first: one read of it
    /// answers for all its parts, and a part of a held one is not read. The
    /// answer is the epic, and when, if only that one was approved anew. An
    /// epic's comments count where a program manages the host, `managed`.
    pub fn hold_on(
        &self,
        n: u64,
        epic: Option<u64>,
        since: i64,
        managed: bool,
    ) -> Result<Option<(u64, i64)>, HeldBy> {
        let part = self.unheld(n, since).map_err(|e| (n, e));
        let open = self.holds_open(n, since);
        // A person's own label on `n` since is past the epic.
        let epic = epic.filter(|_| managed && !self.approved_since(n, since));
        let Some(epic) = epic else {
            if open {
                return Err(HeldBy::Open(n));
            }
            return part.map(|()| None).map_err(HeldBy::Ended);
        };
        match part {
            // This poll passes over the part or could not read it.
            Err(ended @ (_, Ended::Unread(_))) if !open => return Err(HeldBy::Ended(ended)),
            _ => {}
        }
        if self.holds_open(epic, since) {
            return Err(HeldBy::Open(epic));
        }
        match self.unheld_epic(n, epic, since) {
            Err(ended) if ended.0 == epic => Err(HeldBy::Ended(ended)),
            _ if open => Err(HeldBy::Open(n)),
            Err(ended) => Err(HeldBy::Ended(ended)),
            Ok(anew) => Ok(anew.map(|at| (epic, at))),
        }
    }
}

impl Session<'_> {
    /// When the approval was given that a session opened for a park rests on,
    /// where that one was given with no label. A comment counts whether or not
    /// the host takes an approval by comment still.
    fn unlabelled_at(&self) -> Option<i64> {
        let root = self.root.ok()??;
        root.at.filter(|_| self.opened.auto && root.event.is_none())
    }
}
