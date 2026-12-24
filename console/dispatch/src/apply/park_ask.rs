//! The question of a cycle that parked on record and could not reach its
//! issue, asked by the poll. The running mark comes off last: while it is on,
//! the next poll goes on from what the store then holds. A question whose
//! answer was lost is left to the owed notes (`owed.rs`), as one the cycle
//! itself lost is: they keep what a person says of it.

use super::{ticket, word, write_key, Looked, Writer};
use tehas_core::journal::settle as rules;
use tehas_core::journal::Wrote;
use tehas_core::question::{q_typed, question_sum};
use tehas_core::verb::Verb;
use tehas_ports::{At, Body, Bound, Mark, State, Write};

/// What the action carries: the line of the park, the question as `q_render`
/// made it, the words of its choices, and the time of the end.
pub(super) struct ParkAsk<'a> {
    pub first: &'a str,
    pub body: &'a str,
    pub offers: &'a str,
    pub since: i64,
}

/// Where the park's question stands after [`Writer::park_question`].
enum Asked {
    /// On the issue, with its comment's id.
    Id(u64),
    /// On the issue, and the site gave no id: it is not asked again.
    NoId,
    /// Not asked, or not known to be: the next poll looks again. Its line
    /// is said.
    Owed,
}

impl Writer {
    pub(super) fn park_ask(&mut self, n: u64, a: &ParkAsk, log: &mut Vec<String>) {
        // Asked before, with no answer: that one comes first (owed.rs), or it
        // would stand on the issue twice.
        if tehas_core::owed::path(std::path::Path::new(&self.home), n).exists() {
            return;
        }
        let running = Mark::State(State::Running);
        let there = self.still_marked(n, &running);
        if !self.still_due(n, "its running mark", there, log) {
            return;
        }
        log.push(a.first.to_string());
        if !self.state_mark(n, State::NeedsPerson, true, log) {
            return;
        }
        let id = match self.park_question(n, a, log) {
            Asked::Id(id) => id,
            Asked::NoId => {
                log.push(format!(
                    "WARN: the question of #{n}'s park was asked and its id is not known, a reply to it will not count"
                ));
                self.state_mark(n, State::Running, false, log);
                return;
            }
            Asked::Owed => return,
        };
        let asked = self.store_try(
            3,
            &Verb::QuestionAsked {
                issue: n,
                id: id.to_string(),
                kind: "park".to_string(),
                body_sha: question_sum(&q_typed(a.body, n).unwrap_or_default().0),
                offers: a.offers.to_string(),
            },
        );
        match asked {
            Ok(v) => {
                self.raise_asked(n, &v.to_string(), log);
                if !self.state_mark(n, State::Question, true, log) {
                    return;
                }
            }
            // Asked again it would stand on the issue twice: the park goes on
            // with no question on record, which holds no new label.
            Err(f) => log.push(format!(
                "WARN: could not record the park question of #{n}, a reply to it will not count ({})",
                word(&f)
            )),
        }
        self.state_mark(n, State::Running, false, log);
    }

    /// The park's question on issue `n`: the one made since `since` that the
    /// journal's rule finds on the issue, else posted. A post the site may
    /// have taken is found by the next poll's read, never sent on a guess.
    fn park_question(&mut self, n: u64, a: &ParkAsk, log: &mut Vec<String>) -> Asked {
        let owed = format!(
            "WARN: the question of #{n}'s park could not be asked; the next poll tries again"
        );
        let Some(((text, markers), ticket)) = q_typed(a.body, n).zip(ticket(n)) else {
            log.push(owed);
            return Asked::Owed;
        };
        let note = Write::TicketNote {
            ticket: ticket.clone(),
            body: Body::Text(text),
            markers,
        };
        // An open row says that it was sent, whatever a read can tell.
        let sent = write_key(n, &note)
            .is_some_and(|k| matches!(self.looked.get(&k), Some(Looked::Unread(_))));
        let Some(h) = self.ports.as_mut() else {
            self.unposted += 1;
            log.push(owed);
            return Asked::Owed;
        };
        let bound = Bound::new(100).expect("100 is a bound");
        let notes = rules::notes(&ticket, h, bound);
        if notes.is_none() && !sent {
            log.push(format!(
                "WARN: the comments of #{n} could not be read, so the question of its park is not asked; the next poll tries again"
            ));
            return Asked::Owed;
        }
        let id = |s: &str| s.trim().parse().map_or(Asked::NoId, Asked::Id);
        let found = notes.and_then(|notes| rules::landed_id(&note, &notes, At::new(a.since)));
        match found {
            Some(Some(found)) => return id(&found),
            Some(None) => {}
            // No read can tell, or an account not known as ours copied it.
            None => {
                self.keep_owed(n, a, &note, log);
                return Asked::Owed;
            }
        }
        match self.send(n, &note) {
            Wrote::Done(said) => id(&said),
            Wrote::Unknown(why, _) => {
                log.extend(Self::unknown(n, "question of the park", &why));
                self.keep_owed(n, a, &note, log);
                Asked::Owed
            }
            Wrote::Failed(_) | Wrote::Held(_) => {
                log.push(owed);
                Asked::Owed
            }
            Wrote::Unrecorded => {
                log.push(Self::unrecorded(n));
                Asked::Owed
            }
        }
    }

    fn keep_owed(&mut self, n: u64, a: &ParkAsk, note: &Write, log: &mut Vec<String>) {
        if !self.owe_question(n, note, a.since, a.offers) {
            log.push(format!(
                "WARN: the question of #{n}'s park got no answer and could not be kept; the next poll tries again"
            ));
        }
    }

    /// One state mark of issue `n` put on or taken off; false, and said, when
    /// it did not go.
    pub(super) fn state_mark(
        &mut self,
        n: u64,
        state: State,
        on: bool,
        log: &mut Vec<String>,
    ) -> bool {
        let fail = format!("WARN: label change on #{n} failed");
        let Some(ticket) = ticket(n) else {
            log.push(fail);
            return false;
        };
        let mark = Mark::State(state);
        let write = if on {
            Write::Mark { ticket, mark }
        } else {
            Write::Unmark { ticket, mark }
        };
        let wrote = self.send(n, &write);
        self.label_landed(n, wrote, &fail, log)
    }
}
