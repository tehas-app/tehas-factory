//! Planning sessions: the turns already under way (rule 4), the answers to a
//! planning question (rule 4 and 5) and new sessions (rule 5). Each turn is
//! the caller's to run (apply/turn.rs); this decides which, with what answer,
//! and says it.

use super::known::{Known, Reason};
use tehas_core::log_line;

/// Why the millwright may not answer this session's question, empty when it may.
fn millwright_why(c: &Settings, view: Option<&PlanView>) -> String {
    if c.millwright.is_empty() {
        return "there is no millwright".into();
    }
    let Some(view) = view else {
        return "the session has no record on this host".into();
    };
    let by = view.by.as_str();
    if by.is_empty() || !c.allowed(by) {
        return "no person's tehas:plan started this session, as far as its record says".into();
    }
    let Some(answers) = &view.millwrights else {
        return "its record does not say who answered its turns".into();
    };
    let had = answers.iter().filter(|f| **f).count();
    if answers.last() == Some(&true) {
        return "the millwright answered the question before this one; a person answers this one"
            .into();
    }
    if had as i64 >= c.millwright_max_plan_answers {
        return format!("the millwright has answered {had} questions in this session, the limit");
    }
    String::new()
}
/// millwright_why of a session in `shape`'s JSON.
#[cfg(test)]
fn millwright_answer_why(c: &Settings, view: &Value) -> String {
    millwright_why(c, crate::snapshot::plan_view(view).as_ref())
}
use super::{
    ended_words, has, held_one, issue_unread, of_epic, on_epic, or_unknown, refusal_words, Action,
    End, LabelChange, NoteKind, Poll, Room, Step, Turn, READY,
};
use crate::questions::Asked;
use crate::settings::Settings;
#[cfg(test)]
use crate::snapshot::shape;
use crate::snapshot::{Given, PlanList, PlanRow, PlanView, Raw, Session, View};
#[cfg(test)]
use serde_json::json;
#[cfg(test)]
use serde_json::Value;
use tehas_core::credit::{Credit, Ended, EndedOn, GrantLabel};
use tehas_core::session_credit::{self, Opened};

/// What a session is told that had all its turns.
pub(crate) fn limit_reached(max: u64) -> String {
    format!("This planning session reached its limit of {max} turns and was ended. Apply `tehas:plan` to start a new one.")
}

/// The label that asks for a planning session.
pub(super) const PLAN: &str = tehas_core::label_pins::GRANTING[1];

fn digits(v: Option<&Given>) -> Option<String> {
    let s = match v? {
        Given::Number(n) => n.to_string(),
        Given::Text(s) => s.clone(),
        Given::Other(_) => return None,
    };
    (!s.is_empty() && s.len() <= 16 && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
        .then_some(s)
}

/// The time of a reply as the site gave it.
fn when_of(at: Option<&Given>) -> Option<String> {
    at.and_then(Given::text).map(str::to_string)
}

/// Whether a list of the record holds the id, a number as jq's index finds
/// it. A list that is not one holds every id.
fn listed(ids: &Option<Vec<u64>>, id: &str) -> bool {
    ids.as_ref()
        .is_none_or(|a| a.iter().any(|v| v.to_string() == id))
}

/// The words that say since when a lock is held, none where it is not known.
fn since_words(at: &str) -> String {
    match at {
        "" => String::new(),
        at => format!(" since {at}"),
    }
}

/// The line of a poll that begins no turn of issue `n` now.
pub(crate) fn held_by_hand(n: u64, since: &str) -> String {
    let since = since_words(since);
    format!("planning #{n} waits: a turn run by hand holds its lock{since}")
}

/// The line of a poll whose turn of issue `n` was refused the lock of
/// another one, which still holds it: said at every such poll, so one that
/// hangs is seen.
pub(crate) fn waits_behind(n: u64, since: &str) -> String {
    let since = since_words(since);
    format!("planning #{n} waits: its own turn stands behind another planning turn of the issue, which holds the lock{since}")
}

/// The marks of an issue tehas works on: a planning session is open, or a
/// cycle runs.
const AT_WORK: [&str; 2] = ["tehas:planning", "tehas:running"];

impl Poll<'_> {
    /// The open sessions whose turn is running or waits to be posted, before
    /// any question is read. Returns the sessions this step took. A turn that
    /// waits behind another one of its issue is said and keeps no other
    /// issue's turn waiting.
    pub(super) fn plan_turns(&mut self, room: &Room) -> Vec<u64> {
        let mut fresh = Vec::new();
        let running: Vec<_> = self
            .s
            .sessions
            .iter()
            .filter(|s| s.running)
            .cloned()
            .collect();
        self.plan_busy = running
            .iter()
            .rfind(|s| s.in_flight && !s.refused)
            .map(|s| s.issue);
        for s in running {
            let n = s.issue;
            if self.unread(n) {
                fresh.push(n);
                continue;
            }
            if s.in_flight {
                if s.refused {
                    let since = self
                        .s
                        .plan_locks
                        .get(&n)
                        .cloned()
                        .flatten()
                        .unwrap_or_default();
                    self.log(waits_behind(n, &since));
                }
            } else if s.refine && s.refused && !s.rc {
                self.refine_over(n);
            } else if s.refused && !s.rc {
                if let Some(why) = self.waited_turn_held(room, s.first) {
                    self.log(format!(
                        "planning #{n} waits: its own turn has not run yet, and now {why}"
                    ));
                } else if self.waited_turn_goes(&s) {
                    self.act_as(
                        Action::PlanCollect(n),
                        format!("would run the planning turn of #{n} that waited"),
                    );
                }
            } else {
                let would = match s.rc {
                    true => format!("would post the planning turn of #{n} that ended"),
                    false => format!("would report the cut-off planning turn of #{n}"),
                };
                self.act_as(Action::PlanCollect(n), would);
            }
            fresh.push(n);
        }
        for s in self.s.sessions.clone().iter().filter(|s| s.pending) {
            let n = s.issue;
            if self.unread(n) {
                continue;
            }
            if fresh.contains(&n) {
                continue;
            }
            let would = format!("would post the waiting planning turn of #{n}");
            self.act_as(Action::PlanPost(n), would);
            fresh.push(n);
        }
        // A session that refines asks and answers nothing: it ends.
        for s in self.s.sessions.clone().iter().filter(|s| s.refine) {
            if self.unread(s.issue) {
                continue;
            }
            if !fresh.contains(&s.issue) {
                self.refine_over(s.issue);
                fresh.push(s.issue);
            }
        }
        fresh
    }

    /// What holds the start of a turn that waited: what holds an answer's, and
    /// for the `first` turn of a session the limit's word on new ones.
    fn waited_turn_held(&self, room: &Room, first: bool) -> Option<String> {
        if let Some(busy) = self.plan_busy {
            return Some(format!("the turn of #{busy} is still running"));
        }
        let held = if !room.limit_ok {
            "the limit holds every start"
        } else if first && !room.limit_plan_ok {
            "the limit holds new planning turns"
        } else if !room.slice_ok {
            "the slice holds every start"
        } else if !self.s.endpoint_hold.is_empty() {
            "a model endpoint does not answer"
        } else {
            return None;
        };
        Some(held.to_string())
    }

    /// Whether the turn that waited may still run: a person's reply is asked
    /// from the moment on that it was given. No person acts when it goes on: a removal of the ready label
    /// or a hold since ends its session, and it waits while that was not read.
    fn waited_turn_goes(&mut self, s: &Session) -> bool {
        let n = s.issue;
        let why = match self.session_goes(n, &s.opened, s.started, s.replied) {
            Ok(()) => return true,
            Err((on, Ended::TakenOff(label, who))) => {
                let (label, who, on) = (label.name(), or_unknown(&who), of_epic(n, on));
                format!("{label} was taken off{on} by '{who}'")
            }
            Err((on, Ended::Held(who))) => {
                let (who, it) = (or_unknown(&who), held_one(n, on, "it"));
                format!("a comment by '{who}' holds {it}")
            }
            Err((on, Ended::Unread(why))) => {
                let (why, on) = (refusal_words(why), on_epic(n, on));
                self.log(format!("planning #{n} waits: its own turn has not run yet, and whether its approval still stands could not be read{on}: {why}"));
                return false;
            }
        };
        self.log(format!(
            "planning #{n} ended: {why} while its turn waited, so the turn does not run"
        ));
        let [planning, _] = AT_WORK;
        self.act(Action::PlanClose {
            issue: n,
            why: Reason::Withdrawn { issue: n },
        });
        self.act(Action::Label(LabelChange::new(
            n,
            &[planning],
            Self::label_fail(n, &[planning], &[]),
        )));
        self.plan_closed.push(n);
        false
    }

    /// Whether the session of `n`, opened on `on`, may go on with no act of a
    /// person: what it rests on still stands
    /// ([`tehas_core::credit::Credits::session_stands`]), and no comment holds
    /// the issue.
    fn session_goes(
        &mut self,
        n: u64,
        on: &Opened,
        kept: Option<i64>,
        replied: Option<i64>,
    ) -> Result<(), EndedOn> {
        let session = session_credit::Session {
            issue: n,
            opened: on,
            parent: self.parent(n),
            read_only: self.c.read_only,
        };
        let (epic, since) = self.credits.session_stands(&session, kept, replied)?;
        self.unheld_from(n, epic, since).map(drop)
    }

    /// The one road to a turn of issue `n`, and the poll ends there; `would`
    /// is the line of a dry run. A turn whose lock another one holds waits:
    /// it says so, and the poll goes on to the other issues.
    fn begin_turn(&mut self, n: u64, would: String, turn: Turn) -> Step {
        if let Some(lock) = self.s.plan_locks.get(&n) {
            let line = match lock.as_deref() {
                Some(at) => held_by_hand(n, at),
                None => format!("ERROR: planning #{n} waits: its lock could not be read"),
            };
            self.log(line);
            return Ok(());
        }
        self.act_as(Action::PlanTurn { issue: n, turn }, would);
        Err(End(0))
    }

    /// A session whose issue was read closed this poll, or read open with
    /// its history saying the question mark came off, is over. One whose
    /// issue is missing, unread, or open with no such word stays open.
    pub(super) fn plan_over(&mut self, fresh: &[u64], asking: &[u64]) {
        for s in self.s.sessions.clone() {
            let n = s.issue;
            if fresh.contains(&n) || asking.contains(&n) {
                continue;
            }
            let why = match self.known(n) {
                Known::Closed(r) => Reason::IssueClosed(r),
                Known::Open(r) => match r.question_off().map(str::to_string) {
                    Some(at) => Reason::QuestionOff { read: r, at },
                    None => continue,
                },
                Known::Missing | Known::Unread(_) => continue,
            };
            self.act(Action::PlanClose { issue: n, why });
            self.plan_closed.push(n);
        }
    }

    fn plan_end(&mut self, n: u64, text: &str) {
        self.act(Action::PlanEnd {
            issue: n,
            say: text.to_string(),
        });
    }

    /// millwright_answer_ok: whether the millwright's reply may run the turn.
    /// No person acts at it, so it is not taken once `tehas:ready` was taken
    /// off the issue, or a comment held it, since the session was opened, and
    /// it waits while that could not be read.
    fn millwright_answer_ok(&mut self, n: u64, view: &PlanView, ans: &Asked) -> bool {
        let mut why = millwright_why(self.c, Some(view));
        if why.is_empty() {
            match self.session_goes(n, &view.opened, view.opened.at, None) {
                Ok(()) => return true,
                Err((on, Ended::Held(who))) => {
                    let (who, it) = (or_unknown(&who), held_one(n, on, "it"));
                    why = format!("a comment by '{who}' holds {it} since this session was opened");
                }
                Err((on, Ended::TakenOff(_, who))) => {
                    let (who, on) = (or_unknown(&who), of_epic(n, on));
                    why = format!(
                        "{READY} was taken off{on} by '{who}' since this session was opened"
                    );
                }
                Err((on, Ended::Unread(unread))) => {
                    let (unread, on) = (refusal_words(unread), of_epic(n, on));
                    self.log(log_line::skip(n, format!("the millwright's answer waits: whether {READY} was taken off{on} or a comment holds it since the session was opened could not be read: {unread}; a person's own answer goes on")));
                    return false;
                }
            }
        }
        let Some(id) = digits(ans.millwright_reply.as_ref().and_then(|f| f.id.as_ref())) else {
            return false;
        };
        if listed(&view.refused, &id) {
            return false;
        }
        self.log(log_line::skip(
            n,
            format!("the millwright's answer runs no turn: {why}"),
        ));
        self.act(Action::PlanNote {
            issue: n,
            kind: NoteKind::MillwrightRefused,
            id,
            say: format!("Tehas did not take the millwright's reply as an answer: {why}. A person answers this question."),
        });
        false
    }

    /// The answer to a planning question: the next turn runs with it, and
    /// the poll ends there.
    pub(super) fn plan_answer(
        &mut self,
        n: u64,
        ans: &Asked,
        tick: &str,
        row: &PlanRow,
        room: &Room,
    ) -> Step {
        let mut by = ans.tick.by.clone();
        let mut reply = ans
            .reply
            .as_ref()
            .and_then(|r| r.text.as_ref())
            .and_then(Given::text)
            .unwrap_or("")
            .trim_end_matches('\n')
            .to_string();
        let mut reply_id = String::new();
        let mut said_at = Some(ans.tick.at.clone());
        let mut millwright_said = "";
        if !reply.is_empty() {
            let r = ans.reply.as_ref();
            by = r.map(|r| r.by.clone()).unwrap_or_default();
            reply_id = digits(r.and_then(|r| r.id.as_ref())).unwrap_or_default();
            said_at = when_of(r.and_then(|r| r.at.as_ref()));
        } else if tick == "one" {
        } else if ans.millwright_reply.is_some() {
            millwright_said = "reply";
        } else {
            return Ok(());
        }
        if *row == PlanRow::None {
            self.plan_end(n, "The record of this planning session is gone from the host, so it cannot continue. Apply `tehas:plan` to start a new one.");
            return Ok(());
        }
        let open = match row {
            PlanRow::Open(p) => Some(&**p),
            _ => None,
        };
        let wanted = open.map_or("", |p| p.comment_id.as_str());
        let answered = Given::said(ans.comment.as_ref());
        if wanted != answered {
            self.log(log_line::skip(
                n,
                "the question answered is not the one this session is waiting on",
            ));
            return Ok(());
        }
        let mut speaker = "The operator";
        if !millwright_said.is_empty() {
            let Some(p) = open else {
                self.log(log_line::skip(
                    n,
                    "its planning session on record could not be read",
                ));
                return Ok(());
            };
            if !self.millwright_answer_ok(n, &p.view, ans) {
                return Ok(());
            }
            speaker = "The millwright";
            by = self.c.millwright.clone();
            if millwright_said == "reply" {
                let f = ans.millwright_reply.as_ref();
                reply = f
                    .map_or("", |f| f.text.as_str())
                    .trim_end_matches('\n')
                    .to_string();
                reply_id = digits(f.and_then(|f| f.id.as_ref())).unwrap_or_default();
                said_at = when_of(f.and_then(|f| f.at.as_ref()));
            }
        }
        let boxes = ans.boxes as u64;
        let mut index = ans.tick.index.map(|i| i as u64);
        // The millwright's reply that names a choice makes it, as a person's does.
        if millwright_said == "reply" {
            if let Some(i) = crate::questions::choice_of(&reply, "plan", &ans.labels) {
                index = Some(i as u64);
                reply.clear();
            }
        }
        // As `$(jq -r ...)` leaves it: no final newlines.
        let option = |i: u64| {
            open.and_then(|p| p.options.get(i as usize))
                .cloned()
                .unwrap_or_default()
        };
        let text = if !reply.is_empty() {
            format!("{speaker} replied on the issue:\n\n{reply}")
        } else {
            let i = index.unwrap_or(u64::MAX);
            let choice = option(i);
            // The end line, the last of the question, ends the session.
            let ends = ans
                .labels
                .get(i as usize)
                .is_some_and(|l| l == tehas_core::question::BOX_END)
                || (i.checked_add(1) == Some(boxes) && choice.is_empty());
            if ends {
                if !millwright_said.is_empty() {
                    self.log(log_line::skip(n, "the millwright's answer runs no turn: it would end the session, which only a person may"));
                    return Ok(());
                }
                self.plan_end(n, &format!("Planning session ended by {by}."));
                return Ok(());
            }
            if choice.is_empty() {
                self.log(log_line::skip(
                    n,
                    "the choice made matches no option on record",
                ));
                return Ok(());
            }
            format!("{speaker} chose: {choice}")
        };
        if let Some(busy) = self.plan_busy {
            self.log(format!(
                "planning #{n} waits: the turn of #{busy} is still running"
            ));
            return Ok(());
        }
        if !self.work_ok(n)? || !room.slice_ok || !room.limit_ok {
            return Ok(());
        }
        self.mesh_ok()?;
        let from = if millwright_said.is_empty() {
            by.clone()
        } else {
            format!("{by}, the millwright")
        };
        // Its line is logged once the answer is written, as the bash does.
        let turn = Turn::Next {
            answer: text,
            by,
            at: said_at.and_then(|at| tehas_core::time::from_iso(&at)),
            log: format!("planning #{n} continues (answer from {from})"),
            reply: (!reply_id.is_empty()).then_some(reply_id),
        };
        let max = self.c.plan_max_turns;
        if open.is_some_and(|p| p.view.turns >= max) {
            let next = Box::new(turn);
            let would = format!("would end the planning session of #{n}: it had its {max} turns");
            return self.begin_turn(n, would, Turn::Over { next, max });
        }
        let would = format!("would run a planning turn for #{n} (answer from {from})");
        self.begin_turn(n, would, turn)
    }

    /// The title and the text as the site holds it of the view the poll
    /// read, which a first turn's brief is written from. None when the view
    /// gave no such text: the turn waits.
    fn brief_text(&self, n: u64) -> Option<(Option<String>, String)> {
        match self.s.issues.get(&n).and_then(|i| i.view.clone()) {
            Some(View::Read(v)) => match v.raw {
                Raw::Text(raw) => Some((v.title, raw)),
                Raw::Missing | Raw::Unreadable => None,
            },
            _ => None,
        }
    }

    /// Rule 5: a tehas:plan of an allowed account starts a session, and the
    /// poll ends there. A list that failed or is no list
    /// starts no session; the poll goes on, as with a failed history of
    /// refreshes in `refreshing`.
    pub(super) fn plan_new(&mut self, room: &Room) -> Step {
        let list = match self.s.plans.clone() {
            None => {
                self.need("plans");
                return Ok(());
            }
            Some(PlanList::Read(a)) => a,
            Some(PlanList::Unreadable) => {
                self.log(
                    "WARN: the issues to plan could not be read, so no planning session starts this poll"
                        .to_string(),
                );
                return Ok(());
            }
        };
        let mut entries: Vec<u64> = Vec::new();
        for i in &list {
            if AT_WORK.iter().any(|mark| has(&i.labels, mark)) {
                continue;
            }
            let Some(n) = i.number else {
                return Err(self.fail("ERROR: unreadable list of issues to plan", 1));
            };
            entries.push(n);
        }
        entries.sort_unstable();
        entries.dedup();
        self.hold_order(entries.iter().copied());
        for n in entries {
            if let Some(busy) = self.plan_busy {
                self.log(format!(
                    "planning #{n} waits: the turn of #{busy} is still running"
                ));
                break;
            }
            if !room.slice_ok {
                break;
            }
            if self.unread(n) {
                continue;
            }
            if self.read_only_ran(n) {
                continue;
            }
            if !room.limit_plan_ok {
                if self.dry {
                    self.log(format!(
                        "planning #{n} waits: the limit holds new planning turns"
                    ));
                }
                break;
            }
            match self.s.issues.get(&n).and_then(|i| i.view.as_ref()) {
                None => {
                    self.need("view");
                    return Ok(());
                }
                Some(View::Failed) => {
                    return Err(self.fail(issue_unread(n, "before its planning turn"), 1));
                }
                Some(View::Read(_)) => {}
            }
            let mut on_epic = String::new();
            let mut epic = None;
            let mut epic_at = None;
            // The label event's moment, carried to the turn so its act is
            // keyed on the time the tickets port's history gives it. The
            // epic path asks the millwright, so no label of the issue's own
            // stands behind its turn.
            let mut at = None;
            let who = match self.approval(n, PLAN)? {
                Ok((who, when)) => {
                    at = Some(when);
                    who
                }
                Err(Some(refused)) if !refused.is_empty() && self.millwright_applied(n, PLAN) => {
                    match self.epic_plan(n, &refused)? {
                        Some((g, said)) => {
                            on_epic = said;
                            epic = Some(g.epic);
                            epic_at = Some((g.epic, g.at, refused));
                            g.by
                        }
                        None => continue,
                    }
                }
                Err(Some(refused)) => {
                    self.clear_unauthorised(n, PLAN, or_unknown(&refused));
                    continue;
                }
                Err(None) => continue,
            };
            if !self.work_ok(n)? {
                continue;
            }
            self.mesh_ok()?;
            // The text the label approved goes in the brief; the line is
            // logged once the brief is written, as the bash does.
            let Some((title, body)) = self.brief_text(n) else {
                self.text_waits(n, None);
                continue;
            };
            let rests = match (epic, self.standing(n, PLAN)) {
                (Some(p), _) => self.credit_ref(n, false, epic).map(|c| (c.event_id, p)),
                (None, Credit::Credited(c)) => Some((c.event_id().to_string(), n)),
                (None, Credit::Not(_)) => None,
            };
            // Asked last: the comments are read for work that begins now.
            if let Some((p, at, millwright)) = epic_at {
                if let Err(ended) = self.epic_unheld(n, p, &at) {
                    self.log(log_line::skip(
                        n,
                        format!(
                            "{PLAN} from the millwright starts nothing: {}",
                            ended_words(n, &ended)
                        ),
                    ));
                    if let (_, Ended::Held(_)) = ended {
                        self.clear_unauthorised(n, PLAN, &millwright);
                    }
                    continue;
                }
            }
            let would =
                format!("would start a planning session for #{n} (labelled by {who}{on_epic})");
            let turn = Turn::First {
                log: format!("start planning #{n} (labelled by {who}{on_epic})"),
                by: who,
                title,
                body: Some(body),
                epic,
                rests,
                at,
            };
            self.begin_turn(n, would, turn)?;
        }
        Ok(())
    }

    /// epic_plan: the millwright's planning label on a sub-issue of an epic
    /// a person made ready, under TEHAS_MILLWRIGHT_EPICS. The session is on
    /// record as that person's, as the start of a cycle on the epic's
    /// approval is, so the millwright answers its questions within its
    /// grant. The epic's approval and what the log says of it, or
    /// None with the label off and the reason said, or with the label kept
    /// while its epic is not read.
    fn epic_plan(&mut self, n: u64, millwright: &str) -> Step<Option<(super::EpicGrant, String)>> {
        match self.epic_part(n)? {
            super::EpicPart::Granted(g) => {
                self.events(n)?;
                let (who, at) = self
                    .credits
                    .applier(n, GrantLabel::Plan)
                    .map(|(who, at)| (who, tehas_core::time::iso(at)))
                    .unwrap_or_default();
                if !self.unchanged_since(
                    n,
                    &at,
                    &who,
                    &format!("the millwright applied {PLAN}"),
                    "the millwright or a person applies it again",
                )? {
                    return Ok(None);
                }
                let said = format!(
                    " as the millwright, on {}'s `tehas:ready` on epic #{} at {}",
                    g.by, g.epic, g.at
                );
                Ok(Some((g, said)))
            }
            super::EpicPart::Refused(why) => {
                self.log(log_line::skip(
                    n,
                    format!("{PLAN} from the millwright starts nothing: {why}"),
                ));
                self.clear_unauthorised(n, PLAN, millwright);
                Ok(None)
            }
            super::EpicPart::Unread(p) => {
                self.epic_waits(n, PLAN, p);
                Ok(None)
            }
            super::EpicPart::Off(p) => {
                self.epic_off(n, PLAN, p);
                Ok(None)
            }
            super::EpicPart::Waits(why) => {
                self.part_waits(n, PLAN, &why);
                Ok(None)
            }
            super::EpicPart::Unjudged => Ok(None),
            super::EpicPart::None => {
                self.deny("skip", n, PLAN, millwright);
                self.clear_unauthorised(n, PLAN, millwright);
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_millwright(max: &str) -> Settings {
        Settings::parse(&json!({
            "TEHAS_ALLOWED_LABELERS": "alice bob",
            "TEHAS_MILLWRIGHT_LOGIN": "tehas-millwright",
            "TEHAS_MILLWRIGHT_MAX_PLAN_ANSWERS": max,
        }))
    }

    /// A session alice started, with the millwright flags of its answers, oldest
    /// first.
    fn turns(flags: &[bool]) -> Value {
        let answers: Vec<Value> = flags
            .iter()
            .enumerate()
            .map(|(i, f)| {
                json!({"turn": i + 2, "by": if *f { "tehas-millwright" } else { "alice" }, "millwright": f})
            })
            .collect();
        json!({"session": "s", "turns": flags.len() + 1, "by": "alice", "answers": answers})
    }

    use super::super::Room;
    use crate::snapshot::Snapshot;

    fn planning_poll(v: Value) -> (Snapshot, Settings, tehas_core::credit::Credits) {
        let c = Settings::parse(&json!({
            "TEHAS_REPO": "acme/widget",
            "TEHAS_BOT_LOGIN": "tehas-bot",
            "TEHAS_ALLOWED_LABELERS": "alice",
        }));
        let credits = crate::case_credits::of_snapshot(
            &v.to_string(),
            &crate::case_credits::Who {
                allowed: &c.allowed,
                bot: &c.bot_login,
                millwright: &c.millwright,
            },
            &Default::default(),
        );
        (Snapshot::parse(&v), c, credits)
    }

    fn room() -> Room {
        Room {
            want: 1,
            want_all: 1,
            want_refresh: None,
            hold: String::new(),
            slice_ok: true,
            limit_ok: true,
            limit_plan_ok: true,
        }
    }

    #[test]
    fn unread_planning_sessions_take_no_action_beside_readable_ones() {
        let sessions = json!([
            {"issue": 1, "running": true, "rc": true},
            {"issue": 2, "running": true, "rc": true},
            {"issue": 3, "pending": true},
            {"issue": 4, "pending": true},
            {"issue": 5, "label": "tehas:refine"},
            {"issue": 6, "label": "tehas:refine"}
        ]);
        let (snap, c, credits) = planning_poll(json!({
            "plan_open": sessions.clone(),
            "unread": {"1": "no read", "3": "no read", "5": "no read"},
            "known": {"2": "open", "4": "open", "6": "open"}
        }));
        let mut p = Poll::new(&snap, &c, &credits, false);
        let fresh = p.plan_turns(&room());
        p.plan_over(&fresh, &[]);
        p.net();
        assert_eq!(p.d.exit, 0);
        assert!(!p.d.actions.iter().any(|a| {
            matches!(
                a,
                Action::PlanClose {
                    issue: 1 | 3 | 5,
                    ..
                }
            )
        }));
        let acted: Vec<_> = p.d.actions.iter().filter_map(Action::issue).collect();
        assert_eq!(acted, [2, 4, 6]);

        let (snap, c, credits) = planning_poll(json!({
            "plan_open": sessions,
            "known": {"1": "open", "2": "open", "3": "open", "4": "open", "5": "open", "6": "open"}
        }));
        let mut p = Poll::new(&snap, &c, &credits, false);
        let fresh = p.plan_turns(&room());
        p.plan_over(&fresh, &[]);
        p.net();
        assert_eq!(p.d.exit, 0);
        let acted: Vec<_> = p.d.actions.iter().filter_map(Action::issue).collect();
        assert_eq!(acted, [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn an_unread_running_turn_still_holds_the_planning_lock() {
        let sessions = json!([
            {"issue": 1, "running": true, "rc": true},
            {"issue": 2, "running": true, "rc": true},
            {"issue": 3, "running": true, "in_flight": true}
        ]);
        let (snap, c, credits) = planning_poll(json!({
            "plan_open": sessions.clone(),
            "unread": {"1": "no read", "3": "no read"},
            "known": {"2": "open"}
        }));
        let mut p = Poll::new(&snap, &c, &credits, false);
        p.plan_turns(&room());
        assert_eq!(p.plan_busy, Some(3));
        p.net();
        assert_eq!(p.d.exit, 0);
        let acted: Vec<_> = p.d.actions.iter().filter_map(Action::issue).collect();
        assert_eq!(acted, [2]);

        let (snap, c, credits) = planning_poll(json!({
            "plan_open": sessions,
            "known": {"1": "open", "2": "open", "3": "open"}
        }));
        let mut p = Poll::new(&snap, &c, &credits, false);
        p.plan_turns(&room());
        let acted: Vec<_> = p.d.actions.iter().filter_map(Action::issue).collect();
        assert_eq!(acted, [1, 2]);
    }

    #[test]
    fn the_millwright_may_answer_in_a_session_a_person_started() {
        let c = with_millwright("3");
        let (p, f) = (false, true);
        let one = json!({"session": "s", "turns": 1, "by": "alice"});
        assert_eq!(millwright_answer_why(&c, &one), "");
        assert_eq!(millwright_answer_why(&c, &turns(&[p, f, p])), "");
    }

    #[test]
    fn a_session_no_allowed_account_started_takes_no_millwright_answer() {
        let c = with_millwright("3");
        for bad in [
            json!({"session": "s", "turns": 1}),
            json!({"session": "s", "turns": 1, "by": "mallory"}),
            json!({"session": "s", "turns": 1, "by": 7}),
        ] {
            assert_eq!(
                millwright_answer_why(&c, &bad),
                "no person's tehas:plan started this session, as far as its record says"
            );
        }
    }

    #[test]
    fn the_millwright_never_answers_two_turns_in_a_row() {
        assert_eq!(
            millwright_answer_why(&with_millwright("3"), &turns(&[false, true])),
            "the millwright answered the question before this one; a person answers this one"
        );
    }

    #[test]
    fn at_the_limit_the_millwright_answers_no_more_in_the_session() {
        let (p, f) = (false, true);
        let view = turns(&[f, p, f, p, f, p]);
        assert_eq!(
            millwright_answer_why(&with_millwright("3"), &view),
            "the millwright has answered 3 questions in this session, the limit"
        );
        assert_eq!(millwright_answer_why(&with_millwright("4"), &view), "");
    }

    #[test]
    fn answers_of_a_shape_tehas_does_not_know_take_no_millwright_answer() {
        let c = with_millwright("3");
        for bad in [
            json!("lots"),
            json!([{"turn": 2, "by": "alice"}]),
            json!([1]),
            json!({}),
        ] {
            let view = json!({"session": "s", "turns": 1, "by": "alice", "answers": bad});
            assert_eq!(
                millwright_answer_why(&c, &view),
                "its record does not say who answered its turns"
            );
        }
    }

    #[test]
    fn no_record_or_no_millwright_takes_no_millwright_answer() {
        assert_eq!(
            millwright_answer_why(&with_millwright("3"), &Value::Null),
            "the session has no record on this host"
        );
        let none = Settings::parse(&json!({"TEHAS_ALLOWED_LABELERS": "alice bob"}));
        assert_eq!(
            millwright_answer_why(&none, &json!({"session": "s", "turns": 1, "by": "alice"})),
            "there is no millwright"
        );
    }

    #[test]
    fn a_mark_that_is_no_boolean_is_not_read_as_the_millwrights() {
        assert_eq!(
            shape(&json!({"answers": [{"turn": 1, "by": "alice", "millwright": "yes"}]})),
            json!({"answers": [{"turn": 1, "by": "alice", "millwright": "yes"}]})
        );
        assert_eq!(
            shape(&json!({"answers": [{"turn": 2, "by": "tehas-millwright", "millwright": true}]})),
            json!({"answers": [{"turn": 2, "by": "tehas-millwright", "millwright": true}]})
        );
    }
}
