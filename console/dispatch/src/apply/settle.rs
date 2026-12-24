//! The journal settled at the start of a poll (section 5 of the state store's
//! spec): an action a poll intended and did not settle, because it died
//! between two writes, is read again and settled from what the code host
//! says now. Never replayed: the poll that settles it decides afresh whether
//! anything is still owed. A write never attempted made no call, and is
//! abandoned. A row that does not describe itself is left open with one
//! WARN, as is a row of the ports no read can tell of: those rows are read
//! by their write, through the ports. A row written by 1.x has no write to
//! read: no read of 2.2 tells whether it landed, so it is left open with its
//! line, which says so each poll and gates nothing. A write that is not there
//! was not made only by a read that began after the site's settle time
//! (tehas-app/tehas-factory#5844): before it the row stays open, said once,
//! and the write is not sent again. A row of a cycle whose
//! lock is held is that cycle's own, and is left alone: a poll that
//! abandoned it would have the cycle's write refused.

use super::{looked_key, text, word, Looked, Writer};
use serde_json::{json, Value};
use tehas_core::home::{Home, State};
use tehas_core::journal::settle::{self as rules, Settles, Told};
use tehas_core::journal::Found as Settled;
use tehas_core::lock::{probe, Probe};
use tehas_core::verb::Verb;
use tehas_ports::{At, Bound, Write};

/// How a fresh read settles one action.
enum Found {
    Done(Value),
    Abandoned(&'static str),
    /// An edit is not there, and the item is not as it was when it was sent.
    Changed,
    /// The read failed: the action stays for the next poll.
    Unread(String),
    /// The read came too early to settle it: the write may still land, or be
    /// under way a second time. Whether it is there now, whether the same
    /// write may go again at once, and in how many seconds a read settles it.
    Early {
        there: bool,
        again: bool,
        left: i64,
    },
}

/// Why a write that may still land is not sent again.
pub(super) const MAY_LAND: &str = "it may still land";

/// The field of an open action as a positive integer, or None when it is
/// missing, not a number, or not above zero.
fn positive(a: &Value, k: &str) -> Option<u64> {
    a.get(k).and_then(Value::as_u64).filter(|n| *n > 0)
}

/// A word of a journal row for one log line: control characters become '?'
/// and it is cut at 300, as `Calls::store` cuts a store's answer. `kind` and
/// `state` have no CHECK of their own, so a hand-edited row could otherwise
/// put arbitrary bytes into the log.
fn word_of(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(300)
        .collect()
}

/// One open action, read once: its number, its issue, and the time it was
/// attempted (0 for an intended row, which has no time yet).
struct Row {
    id: u64,
    issue: u64,
    attempted_at: u64,
}

impl Row {
    /// The numbers of an open action, or the field that fails to be one. The
    /// store asks for these on the write side, so a row that fails here is a
    /// corrupt one: substituting 0 would settle an unknown row, read issue 0
    /// for ever, or take the epoch as the start of the window and call an old
    /// comment the evidence. So the row is left open instead, and the caller
    /// says so once. `attempted_at` is 0 for an intended row, which is never
    /// read, and above 0 for an attempted one, so the window it opens cannot
    /// be the epoch.
    fn of(a: &Value) -> Result<Row, &'static str> {
        let id = positive(a, "id").ok_or("id")?;
        let issue = positive(a, "issue").ok_or("issue")?;
        let attempted_at = if intended(a) {
            0
        } else {
            positive(a, "attempted_at").ok_or("attempted_at")?
        };
        Ok(Row {
            id,
            issue,
            attempted_at,
        })
    }
}

/// The state the store gives a row whose write has not been answered: it has
/// no time and no read to make. The other open states are 'attempted' and
/// 'unknown', a write the code host may have taken (#1754): a row of the
/// ports is read, a 1.x row is left open with its line.
fn intended(a: &Value) -> bool {
    text(a, "state") == "intended"
}

/// Whether an action names a cycle that is still running. A lock no reader
/// may read as free counts as held: the row waits for the next poll.
fn live_cycle(home: &std::path::Path, a: &Value) -> bool {
    let Some(n) = a.pointer("/args/cycle/issue").and_then(Value::as_u64) else {
        return false;
    };
    matches!(
        probe(
            &tehas_core::home::Home::new(home).cycle_note(n, tehas_core::cycle_notes::Note::Lock)
        ),
        Probe::Held | Probe::Unknown(_)
    )
}

impl Writer {
    /// The actions left open, each settled or said: the read, then the list.
    /// The poll takes the two steps itself, so that a journal it could not
    /// read is not mistaken for an empty one; this is the whole of them, for
    /// the tests.
    #[cfg(test)]
    pub(super) fn settle(&mut self, now: i64, log: &mut Vec<String>) {
        let Some(open) = self.journal_open(log) else {
            return;
        };
        self.settle_actions(now, open, log);
    }

    /// The actions the journal holds open, or None when it could not be read
    /// at all: a caller that skips work on an empty journal must not skip the
    /// work of a poll whose journal it never saw.
    pub(crate) fn journal_open(&mut self, log: &mut Vec<String>) -> Option<Vec<Value>> {
        let why = match self.store_try(3, &Verb::JournalOpen) {
            Ok(v) => match v.get("actions").and_then(Value::as_array) {
                Some(open) => return Some(open.clone()),
                None => "its answer holds no list".to_string(),
            },
            Err(f) => word(&f).to_string(),
        };
        self.open_unread = true;
        log.push(format!(
            "WARN: the journal's open actions could not be read ({why}), so this poll writes nothing to the code host: one of them may be a write that got no answer; the next poll tries again"
        ));
        None
    }

    /// The read list of actions, each settled or said.
    pub(crate) fn settle_actions(&mut self, now: i64, open: Vec<Value>, log: &mut Vec<String>) {
        // Each row that waits is said once: the last poll left the ids it said.
        let waits = Home::new(&self.home).state(State::JournalWaits);
        self.waited = std::fs::read_to_string(&waits).unwrap_or_default();
        // What was said of a row that is still open stays said.
        let ids: Vec<String> = open
            .iter()
            .filter_map(|a| positive(a, "id"))
            .map(|id| id.to_string())
            .collect();
        self.waits = self
            .waited
            .lines()
            .filter(|l| {
                let row = l.split_once(' ').map(|(row, _)| row);
                row.is_some_and(|row| ids.iter().any(|id| id == row))
            })
            .map(|l| format!("{l}\n"))
            .collect();
        for a in open {
            let state = word_of(text(&a, "state"));
            let kind = word_of(text(&a, "kind"));
            let row = match Row::of(&a) {
                Ok(row) => row,
                Err(field) => {
                    // Named by the numbers it does have: any of them may be
                    // the missing one. It stays in the journal for a person.
                    let known = match (positive(&a, "id"), positive(&a, "issue")) {
                        (Some(id), Some(issue)) => format!("id {id}, #{issue}"),
                        (Some(id), None) => format!("id {id}"),
                        (None, Some(issue)) => format!("#{issue}"),
                        (None, None) => "no number".into(),
                    };
                    log.push(format!(
                        "WARN: the journal's {state} action {kind} is malformed ({field} is not a positive integer; {known}); it is left open for a person to settle with store journal-settle --action N"
                    ));
                    continue;
                }
            };
            if live_cycle(&self.home, &a) {
                continue;
            }
            let id = row.id.to_string();
            let n = row.issue;
            let age = match a.get("intended_at").and_then(Value::as_i64) {
                Some(t) => format!("{}s old", now - t),
                None => "of unknown age".into(),
            };
            let what = format!("action {id} ({kind} on #{n}, {age})");
            // A row of `Journal::send` is read by its write, through the
            // ports, by the rule of its kind. A row with no write was
            // written by 1.x: no read of 2.2 tells whether it landed, so it
            // is left open with its line, said each poll, gating nothing;
            // the rules decide from the issue as it is now.
            let write = a.pointer("/args/write");
            let found = match (intended(&a), write) {
                (true, _) => Found::Abandoned("it was never attempted"),
                (false, Some(write)) => self.found(write, &a, row.attempted_at),
                (false, None) => {
                    log.push(format!(
                        "WARN: the journal's {what} could not be settled: it was written by 1.x and no read of 2.2 tells whether it landed; settle it with store journal-settle --action {id} --result ok, or --abandoned"
                    ));
                    continue;
                }
            };
            // What the read found, for a write this poll decides again: done
            // is not sent twice, unread is not sent at all. A row of the
            // ports is looked up by its write alone, as a send asks it
            // (`Writer::send`).
            if let Some(write) = write {
                let key = looked_key(n, write);
                match &found {
                    Found::Done(e) => {
                        let out = e
                            .get("comment")
                            .filter(|c| !c.is_null())
                            .map(Value::to_string)
                            .unwrap_or_default();
                        self.looked.insert(key, Looked::Done(out));
                    }
                    Found::Unread(why) => {
                        self.looked.insert(key, Looked::Unread(why.clone()));
                    }
                    Found::Early { there: true, .. } => {
                        self.looked.insert(key, Looked::Done(String::new()));
                    }
                    Found::Early { again: true, .. } => {
                        self.looked.insert(key, Looked::Again);
                    }
                    Found::Early { .. } => {
                        self.looked.insert(key, Looked::Unread(MAY_LAND.into()));
                    }
                    Found::Abandoned(_) | Found::Changed => {}
                }
            }
            let settled = match &found {
                Found::Done(evidence) => {
                    let e = evidence.to_string();
                    self.calls.store(&Verb::JournalSettle {
                        action: id.clone(),
                        result: Some("ok".into()),
                        evidence: Some(e),
                        abandoned: false,
                    })
                }
                Found::Abandoned(_) | Found::Changed => self.calls.store(&Verb::JournalSettle {
                    action: id.clone(),
                    result: None,
                    evidence: None,
                    abandoned: true,
                }),
                Found::Unread(why) => {
                    log.push(format!("WARN: the journal's {what} could not be settled: {why}; the next poll tries again"));
                    continue;
                }
                Found::Early { left, .. } => {
                    if !self.waited.lines().any(|l| l == id) {
                        log.push(format!(
                            "journal: {what} got no answer and may still land: it stays open until a poll reads it {left}s from now or later"
                        ));
                    }
                    self.waits.push_str(&format!("{id}\n"));
                    continue;
                }
            };
            match (found, settled) {
                (_, Err(f)) => log.push(format!(
                    "WARN: the journal's {what} could not be settled ({}); the next poll tries again",
                    word(&f)
                )),
                (Found::Done(evidence), Ok(_)) => {
                    // A close this host sent and never saw answered: this
                    // settle is the process that read it landed, so it
                    // raises `ticket.closed`, keyed on the site's time of
                    // the close from the same read (T11.9). The settle's
                    // store call settling first is what makes it once.
                    if let Some(at) = evidence.get("closed").and_then(Value::as_i64) {
                        if let Some(w) = write {
                            if let Ok(Write::Close { ticket, .. }) =
                                serde_json::from_value::<Write>(w.clone())
                            {
                                // The reason is the site's, from the read
                                // that settled the row, not the row's.
                                let reason = evidence.get("reason").cloned().and_then(|v| {
                                    serde_json::from_value::<tehas_ports::CloseReason>(v).ok()
                                });
                                if let Some(reason) = reason {
                                    self.raise_closed(ticket, reason, at, log);
                                }
                            }
                        }
                    }
                    log.push(format!("journal: {what} was done"));
                }
                (Found::Changed, Ok(_)) => log.push(format!(
                    "journal: {what} is not there now: the item was changed since, by this write or after it; this poll decides it again"
                )),
                (Found::Abandoned(why), Ok(_)) => log.push(format!(
                    "journal: {what} did not happen ({why}); this poll decides it again"
                )),
                (Found::Unread(_) | Found::Early { .. }, Ok(_)) => {}
            }
        }
        if self.waits != self.waited {
            self.waits_kept(log);
        }
    }

    /// Writes `waits` where the next poll finds it.
    pub(super) fn waits_kept(&self, log: &mut Vec<String>) {
        let waits = Home::new(&self.home).state(State::JournalWaits);
        let kept = match self.waits.is_empty() {
            true => std::fs::remove_file(&waits),
            false => std::fs::write(&waits, &self.waits),
        };
        if kept.is_err() {
            log.push(format!("WARN: could not write {}", waits.display()));
        }
    }

    /// When the call of row `id` ended. A time further off than a call takes
    /// was stamped by a clock that was ahead: the call may then run as long
    /// from the first poll that saw it, and the row waits no longer.
    fn ended_seen(&mut self, id: u64, ended: i64) -> i64 {
        let now = tehas_core::time::now();
        let ahead = format!("{id} ahead ");
        let seen = self
            .waits
            .lines()
            .find_map(|l| l.strip_prefix(&ahead)?.parse::<i64>().ok())
            .filter(|seen| *seen <= now);
        if let Some(seen) = seen {
            return ended.min(seen + rules::CALL_WHOLE);
        }
        if ended <= now + rules::CALL_WHOLE {
            return ended;
        }
        self.waits = self
            .waits
            .lines()
            .filter(|l| !l.starts_with(&ahead))
            .map(|l| format!("{l}\n"))
            .collect();
        self.waits.push_str(&format!("{ahead}{now}\n"));
        now + rules::CALL_WHOLE
    }

    /// What the site says now of a write of the ports attempted at
    /// `attempted`: the read its kind names, decided by core's rule
    /// (`journal::settle::read`). A row no read can tell of stays open: the
    /// write may have landed, so it is never sent again on a guess. So does
    /// one whose call `settles` later than this read began; `again`: the same
    /// write went twice.
    fn found_write(
        &mut self,
        write: &Write,
        attempted: u64,
        settles: Settles,
        again: bool,
    ) -> Found {
        let Some(h) = self.ports.as_mut() else {
            return Found::Unread("the poll has no handles of the code host".into());
        };
        let bound = Bound::new(100).expect("100 is a bound");
        // The clock itself: the poll's own time is older than this read.
        let began = tehas_core::time::now();
        let found = match rules::read(write, h, At::new(attempted as i64), bound) {
            Some(found) => match settles.told(found, began, again) {
                Told::Settled(found) => Some(found),
                Told::Early(found) => {
                    return Found::Early {
                        there: matches!(found, Settled::Landed | Settled::Closed { .. }),
                        again: write.sets_state(),
                        left: settles.from() - began,
                    }
                }
            },
            None => None,
        };
        match found {
            Some(Settled::Landed) => Found::Done(json!({"landed": true})),
            Some(Settled::Closed { at, reason }) => {
                // The site's own time of the close and its reason, from the
                // one read that settled the row: the `ticket.closed` this
                // settle raises keys on them. A site that names no time
                // leaves the fact unraised here too, as at the send.
                let mut e = json!({"landed": true, "reason": reason});
                if let Some(a) = at {
                    e["closed"] = json!(a.secs());
                }
                Found::Done(e)
            }
            Some(Settled::NotSent) => Found::Abandoned("it is not there"),
            Some(Settled::Changed) => Found::Changed,
            None => Found::Unread("no read could tell whether it landed".into()),
        }
    }

    /// What the site says now of one attempted write of the ports, kept as
    /// the journal keeps it: the read its kind names, decided by core's
    /// rule (`journal::settle::read`). A row no read can tell of stays open.
    /// `row` says when its call ended; one written before rows kept that
    /// counts from its attempt.
    fn found(&mut self, write: &Value, row: &Value, attempted: u64) -> Found {
        let said = row.pointer("/evidence/ended").and_then(Value::as_i64);
        let ended = rules::ended_of(attempted as i64, said);
        let ended = self.ended_seen(positive(row, "id").unwrap_or_default(), ended);
        let settles = Settles::of(ended, self.settle_seconds);
        let again = row.get("again") == Some(&Value::Bool(true));
        match serde_json::from_value::<Write>(write.clone()) {
            Ok(Write::Unknown) => Found::Unread("its write is of no kind this poll knows".into()),
            Ok(write) => self.found_write(&write, attempted, settles, again && write.sets_state()),
            Err(_) => Found::Unread("its write could not be read".into()),
        }
    }
}
