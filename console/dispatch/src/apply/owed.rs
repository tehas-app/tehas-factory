//! The notes an ended cycle's report sent and got no answer for, and a park's
//! question the poll sent so (`tehas_core::owed`,
//! tehas-app/tehas-factory#5844): each is looked for on the issue, and one
//! that is not there after the site's settle time is sent again, as a write
//! of this poll with a row of its own. A park's question that is there goes
//! on record, or no reply to it would count.
//!
//! While the journal has an open row of a note, the row decides. Its end is
//! kept with the note before the row closes (`settle.rs`), so what a person
//! or a read said of it holds until the note went on.

use super::{ticket, word, write_key, Looked, Writer};
use std::path::PathBuf;
use tehas_core::cycle_notes::Note;
use tehas_core::home::Home;
use tehas_core::journal::settle::{self as rules, Settles};
use tehas_core::journal::{Found, Wrote};
use tehas_core::lock::{probe, Probe};
use tehas_core::owed::{self, Known, Owed, TRIED};
use tehas_core::question::question_sum;
use tehas_core::verb::Verb;
use tehas_ports::{At, Body, Bound, Mark, Outcome, State, TicketState, Write};

/// What a read says of a note.
enum Seen {
    /// There, with its comment's id where the read gives it.
    There(String),
    NotThere,
    /// The read was whole and cannot tell: why.
    CannotTell(&'static str),
    Failed,
}

impl Writer {
    /// Every note owed, each issue's in the order they were written.
    pub(crate) fn owed_notes(&mut self, log: &mut Vec<String>) {
        let home = PathBuf::from(&self.home);
        for n in owed::issues(&home) {
            // A cycle that runs drops them itself as it reports.
            let lock = Home::new(&home).cycle_note(n, Note::Lock);
            if matches!(probe(&lock), Probe::Held | Probe::Unknown(_)) {
                continue;
            }
            match owed::read(&home, n) {
                Ok(notes) => self.owed_on(n, notes, log),
                Err(why) => {
                    log.push(format!(
                        "WARN: the notes the cycle of #{n} left for the poll do not read, so they are dropped: {why}"
                    ));
                    if let Err(why) = owed::keep(&home, n, &[]) {
                        log.push(format!("WARN: {why}"));
                    }
                }
            }
        }
    }

    /// What a dry poll says of the notes that cycles left owed. A cycle that runs
    /// drops them itself.
    pub(crate) fn would_send_owed(&mut self) -> Vec<String> {
        let home = PathBuf::from(&self.home);
        let free = |n: &u64| {
            let lock = Home::new(&home).cycle_note(*n, Note::Lock);
            !matches!(probe(&lock), Probe::Held | Probe::Unknown(_))
        };
        let line = |n: u64| {
            match owed::read(&home, n) {
            Ok(notes) if notes.is_empty() => None,
            Ok(notes) => Some(format!(
                "would send on #{n} each note that its last cycle left owed, where it still counts ({})",
                notes.len()
            )),
            Err(_) => Some(format!(
                "would drop the notes that the last cycle of #{n} left owed, for they do not read"
            )),
        }
        };
        owed::issues(&home)
            .into_iter()
            .filter(free)
            .filter_map(line)
            .collect()
    }

    /// Keeps `left` as the notes owed on `n`, in place of those of `attempt`.
    /// False, and said, when they could not be kept, or when a newer cycle
    /// left its own since they were read.
    fn owed_kept(&self, n: u64, attempt: u64, left: &[Owed], log: &mut Vec<String>) -> bool {
        let home = PathBuf::from(&self.home);
        let there = owed::read(&home, n).unwrap_or_default();
        if there.first().map(|o| o.attempt) != Some(attempt) {
            log.push(format!(
                "#{n}: the notes of its cycle were replaced while the poll went over them, so they are left as they are"
            ));
            return false;
        }
        if there == left {
            return true;
        }
        match owed::keep(&home, n, left) {
            Ok(()) => true,
            Err(why) => {
                log.push(format!("WARN: {why}"));
                false
            }
        }
    }

    fn owed_on(&mut self, n: u64, mut notes: Vec<Owed>, log: &mut Vec<String>) {
        let Some(of) = notes.first().map(|o| o.attempt) else {
            let _ = owed::keep(&PathBuf::from(&self.home), n, &[]);
            return;
        };
        // An open row may be of one of them.
        if self.open_unread {
            return;
        }
        let (attempt, started) = self.cycle_on_record(n);
        let read = ticket(n).and_then(|key| {
            let h = self.ports.as_mut()?;
            Some(h.tickets.several(std::slice::from_ref(&key)).pop()?.1)
        });
        let (attempt, marks) = match (attempt, read) {
            (Some(attempt), Some(Ok(issue))) => {
                let open = matches!(issue.state, TicketState::Open);
                (attempt, open.then_some(issue.marks))
            }
            (Some(_), Some(Err(Outcome::NotFound))) => {
                let was = notes.clone();
                notes.retain_mut(|o| {
                    !self.tried_out(n, o, "the site shows no issue of that number", log)
                });
                if notes != was {
                    self.owed_kept(n, of, &notes, log);
                }
                return;
            }
            _ => {
                log.push(format!(
                    "WARN: #{n} or its last cycle could not be read, so a note its cycle left waits for the next poll"
                ));
                return;
            }
        };
        let mut i = 0;
        while i < notes.len() {
            let over = match &marks {
                None => Some("the issue is closed"),
                Some(_)
                    if notes[i].attempt != attempt
                        || started.is_some_and(|at| notes[i].of_another(at)) =>
                {
                    Some("a newer cycle has started")
                }
                Some(m) if notes[i].offers.is_some() && !parked(m) => {
                    Some("the issue is no longer parked")
                }
                Some(_) => None,
            };
            let gone = match over {
                Some(why) => {
                    log.push(format!(
                        "#{n}: a note of its cycle that got no answer is dropped: {why}"
                    ));
                    true
                }
                None => {
                    let Some(gone) =
                        self.owed_note(n, &mut notes, i, marks.as_deref().unwrap_or_default(), log)
                    else {
                        return;
                    };
                    gone
                }
            };
            match gone {
                true => {
                    notes.remove(i);
                }
                false => i += 1,
            }
            if !self.owed_kept(n, of, &notes, log) {
                return;
            }
        }
    }

    /// Note `i` of `notes`: Some(true) once nothing is owed of it any more,
    /// None when the file is no longer this poll's to write.
    fn owed_note(
        &mut self,
        n: u64,
        notes: &mut [Owed],
        i: usize,
        marks: &[Mark],
        log: &mut Vec<String>,
    ) -> Option<bool> {
        // Before the read: what lands while it runs may be missing in it.
        let began = tehas_core::time::now();
        // Written while the clock was ahead: its call may run as long from now.
        let most = began + rules::CALL_WHOLE;
        notes[i].ended = notes[i].ended.min(most);
        let key = write_key(n, &notes[i].note)?;
        let open = matches!(self.looked.get(&key), Some(Looked::Unread(_)))
            || self.unclosed.contains(&key);
        let seen = self.look_for(&notes[i]);
        if open && !matches!(seen, Seen::There(_)) {
            return Some(false);
        }
        let over = began >= Settles::of(notes[i].ended, self.settle_seconds).from();
        let id = match (seen, notes[i].known.clone()) {
            (Seen::There(id), _) => id,
            (_, Some(k)) if k.made => {
                if k.person && notes[i].offers.is_none() {
                    log.push(format!(
                        "#{n}: a note of its cycle that got no answer is dropped: a person said that it is there"
                    ));
                }
                if k.person && notes[i].offers.is_some() {
                    let said = "WARN: a person said that the question of";
                    return Some(self.no_question(n, marks, log, &format!(
                        "{said} #{n}'s park is there. The factory does not know its comment, so a reply to it does not count"
                    )));
                }
                k.id
            }
            (seen, Some(_)) => return self.owed_again(n, notes, i, marks, &seen, log),
            (Seen::NotThere, None) if over => {
                return self.owed_again(n, notes, i, marks, &Seen::NotThere, log)
            }
            (Seen::CannotTell(why), None) if over => {
                let out = self.tried_out(n, &mut notes[i], why, log);
                return Some(out && self.question_over(n, &notes[i], marks, log));
            }
            (Seen::Failed, None) => {
                log.push(format!(
                    "WARN: the comments of #{n} could not be read, so a note its cycle left waits for the next poll"
                ));
                return Some(false);
            }
            _ => return Some(false),
        };
        Some(self.owed_question(n, &notes[i], &id, marks, log))
    }

    /// Note `i` sent again. What was known of its last send is taken off
    /// first: this one has an end of its own.
    fn owed_again(
        &mut self,
        n: u64,
        notes: &mut [Owed],
        i: usize,
        marks: &[Mark],
        seen: &Seen,
        log: &mut Vec<String>,
    ) -> Option<bool> {
        let was = notes[i].clone();
        notes[i].known = None;
        notes[i].ended = rules::ended_of(tehas_core::time::now(), None);
        if !self.owed_kept(n, was.attempt, notes, log) {
            return None;
        }
        let known = |made, id: String| {
            Some(Known {
                row: 0,
                made,
                id,
                person: false,
            })
        };
        // This note is known not made: a "done" is of an older row of its text.
        if let Some(key) = write_key(n, &was.note) {
            if matches!(self.looked.get(&key), Some(Looked::Done(_))) {
                self.looked.remove(&key);
            }
        }
        match self.send(n, &was.note) {
            Wrote::Done(id) => {
                log.push(format!(
                    "#{n}: a note of its cycle was not made and is sent again"
                ));
                notes[i].known = known(true, id.clone());
                Some(self.owed_question(n, &notes[i], &id, marks, log))
            }
            Wrote::Unknown(why, row) => {
                match row {
                    Some(_) => {
                        notes[i].ended = rules::ended_of(tehas_core::time::now(), None);
                        notes[i].tried_since = None;
                        log.extend(Self::unknown(n, "note of the cycle", &why));
                    }
                    // Not sent: a row holds it.
                    None => notes[i] = was,
                }
                Some(false)
            }
            Wrote::Failed(why) => {
                notes[i] = was;
                notes[i].known = known(false, String::new());
                // A site that is down or an account that is signed out does
                // not count, and nor does a poll that could not read.
                if !self.turned_down || matches!(seen, Seen::Failed) {
                    log.push(format!(
                        "WARN: a note of the cycle of #{n} could not be sent{why}; the next poll tries again"
                    ));
                    return Some(false);
                }
                let out =
                    self.tried_out(n, &mut notes[i], &format!("the site refused it{why}"), log);
                Some(out && self.question_over(n, &notes[i], marks, log))
            }
            Wrote::Unrecorded | Wrote::Held(_) => {
                notes[i] = was;
                log.push(Self::unrecorded(n));
                Some(false)
            }
        }
    }

    /// Whether the day of a note that cannot go on is over, said either way.
    fn tried_out(&self, n: u64, owed: &mut Owed, why: &str, log: &mut Vec<String>) -> bool {
        let now = tehas_core::time::now();
        let since = *owed.tried_since.get_or_insert(now);
        let out = now - since >= TRIED;
        log.push(match out {
            true => format!(
                "WARN: a note of the cycle of #{n} that got no answer is dropped after a day: {why}"
            ),
            false => format!(
                "WARN: a note of the cycle of #{n} got no answer and cannot go on: {why}. The next poll tries again, and it is dropped after {}",
                tehas_core::time::iso(since + TRIED)
            ),
        });
        out
    }

    fn look_for(&mut self, owed: &Owed) -> Seen {
        let (since, Some(bound)) = (At::new(owed.since), Bound::new(100)) else {
            return Seen::Failed;
        };
        let Some(h) = self.ports.as_mut() else {
            return Seen::Failed;
        };
        if let Write::TicketNote { ticket, .. } = &owed.note {
            if let Some(notes) = rules::notes(ticket, h, bound) {
                return match rules::landed_id(&owed.note, &notes, since) {
                    Some(Some(id)) => Seen::There(id),
                    Some(None) => Seen::NotThere,
                    None => Seen::CannotTell(
                        "a comment with the same text is there, by an account the site does not vouch for",
                    ),
                };
            }
        }
        match rules::read(&owed.note, h, since, bound) {
            Some(Found::Landed) => Seen::There(String::new()),
            Some(Found::NotSent) => Seen::NotThere,
            Some(found) => found.for_person().map_or(Seen::Failed, Seen::CannotTell),
            None => Seen::Failed,
        }
    }

    /// The end of a dropped note: a question leaves its park to go on.
    fn question_over(
        &mut self,
        n: u64,
        owed: &Owed,
        marks: &[Mark],
        log: &mut Vec<String>,
    ) -> bool {
        owed.offers.is_none()
            || self.no_question(
                n,
                marks,
                log,
                &format!(
                    "WARN: as far as the factory knows, no question was asked for #{n}'s park"
                ),
            )
    }

    /// The park of `n` goes on with no question on record: the person's mark
    /// on, the running one off. False when one did not go.
    fn no_question(&mut self, n: u64, marks: &[Mark], log: &mut Vec<String>, said: &str) -> bool {
        let has = |s| marks.contains(&Mark::State(s));
        let gone = (has(State::NeedsPerson) || self.state_mark(n, State::NeedsPerson, true, log))
            && (!has(State::Running) || self.state_mark(n, State::Running, false, log));
        if gone {
            log.push(format!(
                "{said}. {} starts the issue again",
                crate::decide::READY
            ));
        }
        gone
    }

    /// A park's question on the issue, put on record with its mark. False
    /// when the next poll has to go on with it; a note that asks nothing has
    /// nothing to do.
    fn owed_question(
        &mut self,
        n: u64,
        owed: &Owed,
        id: &str,
        marks: &[Mark],
        log: &mut Vec<String>,
    ) -> bool {
        let (Some(offers), Write::TicketNote { body, .. }) = (&owed.offers, &owed.note) else {
            return true;
        };
        let (Ok(_), Body::Text(text)) = (id.trim().parse::<u64>(), body) else {
            return self.no_question(n, marks, log, &format!(
                "WARN: the question of #{n}'s park was asked and its id is not known, a reply to it will not count"
            ));
        };
        let asked = self.store_try(
            3,
            &Verb::QuestionAsked {
                issue: n,
                id: id.trim().to_string(),
                kind: "park".to_string(),
                body_sha: question_sum(text),
                offers: offers.clone(),
            },
        );
        match asked {
            Ok(v) => {
                self.raise_asked(n, &v.to_string(), log);
                self.state_mark(n, State::Question, true, log)
            }
            Err(f) => {
                log.push(format!(
                    "WARN: could not record the park question of #{n} ({}); the next poll tries again",
                    word(&f)
                ));
                false
            }
        }
    }

    /// The attempt of `n`'s last cycle and when it started, as the store has
    /// them.
    fn cycle_on_record(&mut self, n: u64) -> (Option<u64>, Option<i64>) {
        let shown = self.calls.store(&Verb::CycleShow { issue: n });
        let cycle = shown.ok().and_then(|v| v.get("cycle").cloned());
        let of = |k: &str| cycle.as_ref()?.get(k)?.as_i64();
        let attempt = of("attempt").and_then(|a| a.try_into().ok());
        (attempt, of("started_at"))
    }

    /// Leaves the question of `n`'s park, whose answer was lost, to the polls
    /// after this one. False when it could not be kept.
    pub(super) fn owe_question(&mut self, n: u64, note: &Write, since: i64, offers: &str) -> bool {
        let (Some(attempt), started) = self.cycle_on_record(n) else {
            return false;
        };
        let one = Owed {
            attempt,
            started,
            note: note.clone(),
            since,
            ended: rules::ended_of(tehas_core::time::now(), None),
            offers: Some(offers.to_string()),
            known: None,
            tried_since: None,
        };
        owed::keep(&PathBuf::from(&self.home), n, &[one]).is_ok()
    }
}

/// Whether `marks` are those of a parked issue, or of one about to be.
fn parked(marks: &[Mark]) -> bool {
    [State::NeedsPerson, State::Running]
        .iter()
        .any(|s| marks.contains(&Mark::State(*s)))
}
