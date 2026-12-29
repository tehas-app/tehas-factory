//! Rules 4, 4a and 4b: a cycle started by a retry ticked in a park's
//! question, by the one retry a provider outage is owed, and by a refresh
//! request. Each takes the room rules 2 and 3 left, as the bash dispatcher did.

use super::clean::{iso, RUNNING};
use super::known::Known;
use super::Fault;
use super::{
    has, held_one, of_epic, on_epic, or_unknown, refusal_words, Action, Choice, End, LabelChange,
    Over, Poll, RefreshOf, RetryTick, Room, Start, StartExtra, Step, ATTENTION, CLASSIC, READY,
};
use crate::answer::{self, Overlay};
use crate::questions::{self, Answer, Asked, Pressed};
#[cfg(test)]
use crate::snapshot::refresh_count;
use crate::snapshot::{CycleRow, Given, Labels, OwedPark, PlanRow, PullNode, PullRead, View};
use crate::text;
#[cfg(test)]
use serde_json::json;
#[cfg(test)]
use serde_json::Value;
use tehas_core::credit::Ended;
use tehas_core::log_line;

const ISSUE_MAX: u64 = 9_999_999_999;
const TIME_MAX: u64 = 99_999_999_999;

/// Why the labels `have` of an issue keep its refresh from starting, None
/// when they do not.
fn refresh_labels_why(have: &[String]) -> Option<String> {
    if !has(have, "tehas:awaiting-merge") && !has(have, "needs-human-attention") {
        return Some("it carries neither tehas:awaiting-merge nor needs-human-attention".into());
    }
    if has(have, "needs-human-attention") && has(have, "tehas:ready") {
        return Some("it was handed off and carries tehas:ready".into());
    }
    ["tehas:millwright-escalated", "tehas:plan", "tehas:planning"]
        .into_iter()
        .find(|l| has(have, l))
        .map(|l| format!("it carries {l}"))
}

/// tehas_refresh_rule's refresh_why: what keeps a pull request from being
/// refreshed, empty when nothing does. The bot's are those of `bot`.
pub(crate) fn refresh_why(pr: &PullRead, bot: &str, repo: &str) -> String {
    let Some(num) = pr.number else {
        return "it cannot be read".into();
    };
    if !tehas_core::accounts::factorys(&pr.author, bot) {
        "it is not the bot's".into()
    } else if pr.cross_repository != Some(false) || !pr.head_repository.eq_ignore_ascii_case(repo) {
        format!("its branch is not in {repo}")
    } else if pr.draft.is_none() {
        "its draft state cannot be read".into()
    } else if pr.closing_count != 1.0 || pr.closing.len() != 1 {
        "it does not close exactly one issue".into()
    } else {
        let i = &pr.closing[0];
        let Some(n) = i.number else {
            return "the issue it closes cannot be read".into();
        };
        let l = &i.labels;
        if i.state != "OPEN" {
            format!("#{n} is not open")
        } else if !has(l, "tehas:awaiting-merge") && !has(l, "needs-human-attention") {
            format!("#{n} carries neither tehas:awaiting-merge nor needs-human-attention")
        } else if has(l, "tehas:running") {
            format!("#{n} carries tehas:running")
        } else if i.open_prs != [Some(num)] {
            format!("it is not the one open pull request that closes #{n}")
        } else {
            String::new()
        }
    }
}

/// The largest start this rule can put a date on, as the other rules that
/// read a start from the store take it: 9999-12-31T23:59:59Z.
const MAX_START: u64 = 99_999_999_999;

/// The shape `iso` writes: 20 bytes of `%FT%TZ`, so that the park rule below
/// may order a formatted start against the approval's stamp as text. An empty
/// stamp is no instant, and an approval that names none is not held on it.
fn is_instant(s: &str) -> bool {
    tehas_core::time::iso_shaped(s)
}

/// A cycle_history row: the parked start of a refresh since `at`, the approval
/// its pull request rests on. Tells apart whether a park since `at` holds the
/// refresh, and whether any park it held rests on a start the store did not
/// give. `at` is the approval's `%FT%TZ` stamp, as
/// `read::store::approval_shape` renders it: a start is ordered against it as
/// text, so a stamp of any other shape holds rather than orders wrongly. A
/// start the row does not give is one this rule cannot date, and a park of a
/// row it cannot date is held: unknown is not old, and the second answer lets
/// the poll say so instead of reading as a park it dated. A `parked` that is
/// not JSON true is no park; the store answers that column as a bool or NULL,
/// and the importer takes only a boolean for it.
fn parked_rows(history: &[CycleRow], at: &str) -> (bool, bool) {
    // No instant on the record is no date to measure a park from; the rule of
    // the approval itself has already said what to do with such a record.
    if at.is_empty() {
        return (false, false);
    }
    // A stamp that is not the shape of an instant orders nothing. A park is
    // held on it: holding is the side this rule is for, and the row is not the
    // unread part of it, so it is not named as one.
    if !is_instant(at) {
        return (true, false);
    }
    let mut held = false;
    let mut unread = false;
    for h in history {
        if !h.refresh || !h.parked {
            continue;
        }
        match h.started.filter(|s| *s <= MAX_START) {
            // A park from the approval's second on holds the refresh.
            Some(started) => held |= iso(started).as_str() >= at,
            // No start on record, one that is not a count of seconds this rule
            // can date, or one past the last date it can write: held, and
            // named as one the store did not give.
            None => {
                held = true;
                unread = true;
            }
        }
    }
    (held, unread)
}

/// [`parked_rows`] of cycle_history rows as the store gives them.
#[cfg(test)]
fn parked(history: &[Value], at: &str) -> (bool, bool) {
    let s = crate::snapshot::Snapshot::parse(&json!({"issues": {"1": {"history": history}}}));
    match &s.issues[&1].history {
        Some(Ok(rows)) => parked_rows(rows, at),
        _ => unreachable!("an array of rows is a history"),
    }
}

/// The label of an issue that waits on its question.
pub(crate) const ASKS: [&str; 1] = ["tehas:question"];

/// The labels of `ASKS` that `have` carries, which an owed start takes off.
fn asks_on(have: &[String]) -> Vec<String> {
    ASKS.iter()
        .filter(|l| has(have, l))
        .map(|l| l.to_string())
        .collect()
}

/// A question on record and the answer read of it.
struct Open {
    ans: Box<Asked>,
    /// The question's id and kind, empty for one of neither kind.
    id: String,
    kind: String,
    /// The park's reason, when it is text.
    reason: Option<String>,
    plan: PlanRow,
}

/// A retry a person answered, which stands.
struct Retry {
    with_comments: bool,
    lean_refused: bool,
}

/// What a retry owed after a provider outage comes to.
enum Owed {
    Start(u64, Box<Start>),
    /// A check holds it, or it is spent.
    Held,
    /// A read the rule needs is not there: the rule ends.
    Unread,
}

impl Poll<'_> {
    /// A choice the poll does not act on: an answer of `tehas answer` is
    /// taken away with the note, and a reply's choice is answered by the
    /// note, which the next poll sees after it and reads the reply no more.
    pub(super) fn decline(&mut self, n: u64, ans: &Asked, note: Option<&str>) {
        self.decline_failing(n, ans, note, None);
    }

    /// A decline whose failure to take an answer away logs `fail`, or the
    /// default line when None.
    fn decline_failing(&mut self, n: u64, ans: &Asked, note: Option<&str>, fail: Option<String>) {
        if ans.tick.answered {
            let question = match &ans.comment {
                Some(Given::Number(c)) => c.as_u64().unwrap_or(0),
                _ => 0,
            };
            self.drop_answer_failing(n, question, note, fail);
            return;
        }
        if let (Some(note), false) = (note, self.dry) {
            let question = tehas_ports::CommentId::new(Given::said(ans.comment.as_ref()));
            self.act(Action::Say {
                issue: n,
                say: note.to_string(),
                markers: vec![tehas_ports::Marker::Declined { question }],
            });
        }
    }

    /// The question `id` on record of `n`, its sum of before T4.7 (the
    /// comment as posted, its markers in), takes 2.0's form (the lead's
    /// ruling). The store compares the sum of the comment as `ans` reads it
    /// now with the sum on record: the same, the comment is unchanged since
    /// it was posted and its sum becomes its visible text's; another, or no
    /// visible text, and it keeps no sum. A question with no sum is nothing
    /// to compare, never a reason to ask again.
    fn adopt(&mut self, n: u64, id: &str, ans: &Asked) {
        use tehas_core::question::{q_text, question_sum};
        if self.dry {
            self.log(format!(
                "would adopt the sum of #{n}'s question as its visible text's"
            ));
            return;
        }
        self.act(Action::Adopt {
            issue: n,
            id: id.to_string(),
            posted: tehas_core::approval::body_sum(&ans.body),
            sum: q_text(&ans.body, n).map(|t| question_sum(&t)),
        });
    }

    /// The question of before 2.0 in `ans` asked again in 2.0's words.
    fn reask(&mut self, n: u64, ans: &Asked) {
        use tehas_core::question::{reasked, Kind};
        let kind = if ans.kind == "park" {
            Kind::Park
        } else {
            Kind::Plan
        };
        let turn = ans.turn.parse().unwrap_or(1);
        let Some(r) = reasked(kind, n, turn, &ans.body) else {
            self.log(log_line::skip(
                n,
                "its question of before 2.0 holds no choice to ask again",
            ));
            return;
        };
        if self.dry {
            self.log(format!(
                "would ask #{n}'s question again in the words of 2.0"
            ));
            return;
        }
        let offers: Vec<&str> = r.offers.iter().map(|c| c.word()).collect();
        // A stop closed with nothing to ask waits on no question any more.
        let unlabel = r.body.is_none().then(|| ASKS[0].to_string());
        self.act(Action::Reask {
            unlabel,
            issue: n,
            kind: ans.kind.clone(),
            old: Given::said(ans.comment.as_ref()),
            old_body: ans.body.clone(),
            since: ans.revision.clone(),
            body: r.body,
            offers: offers.join(","),
        });
    }

    /// The answer `tehas answer` gave to question `question` taken away, as a
    /// box is unticked, with its note. A dry run takes nothing away.
    pub(super) fn drop_answer(&mut self, n: u64, question: u64, note: Option<&str>) {
        self.drop_answer_failing(n, question, note, None);
    }

    /// A drop of an answer whose failure logs `fail`, or the default line
    /// when None.
    fn drop_answer_failing(
        &mut self,
        n: u64,
        question: u64,
        note: Option<&str>,
        fail: Option<String>,
    ) {
        if self.dry {
            return;
        }
        self.act(Action::AnswerDrop {
            issue: n,
            id: question,
            fail: fail.unwrap_or_else(|| {
                format!("WARN: could not take away the answer to the question on #{n}")
            }),
            say: note.map(str::to_string),
        });
    }

    /// The hold of a ticked retry: the pull request of `holds_on_pr` read the
    /// same way, and the box taken off with the note that names it. The issue
    /// keeps `tehas:question` and stays parked, so the park's comment is still
    /// there to tick once the pull request is gone.
    pub(super) fn holds_on_pr_tick(&mut self, n: u64, ans: &Asked, url: &str) {
        self.log(log_line::skip(
            n,
            format!("pull request {url} is open and closes it"),
        ));
        if self.dry {
            return;
        }
        let note = format!(
            "Retry was asked for and nothing was started: {url} is open and closes this issue. Merge or close that pull request, then answer retry again."
        );
        self.decline(n, ans, Some(&note));
    }

    /// Rule 4: the questions that wait for an answer. A box ticked to retry
    /// a parked cycle starts it, and the poll ends there. A list that cannot
    /// be read skips only this rule, as refreshing() does for the history of
    /// refreshes: only the questions need it, and the poll goes on. plan_over()
    /// is not reached, so an open session is not closed on a read the poll
    /// could not make.
    pub(super) fn questions(&mut self, room: &Room, bot: &str) -> Step {
        let fresh = self.plan_turns(room);
        let Some(asking) = self.s.asking.clone() else {
            self.need("asking");
            return Ok(());
        };
        let Some(list) = asking else {
            self.log("WARN: the issues with a question could not be read, so no question is answered this poll");
            return Ok(());
        };
        let mut numbers: Vec<(u64, Vec<String>)> = Vec::new();
        for i in list {
            let Some(n) = i.number else {
                return Err(self.fail("ERROR: unreadable list of issues with a question", 1));
            };
            numbers.push((n, i.labels));
        }
        numbers.sort_by_key(|(n, _)| *n);
        let asked: Vec<u64> = numbers.iter().map(|(n, _)| *n).collect();
        self.plan_over(&fresh, &asked);
        for (n, have) in numbers {
            let Some(q) = self.question_of(n, bot)? else {
                continue;
            };
            if q.ans.kind == "plan" {
                // A turn this poll collects or posts asks a new question: the
                // one read before it answers nothing. A turn still in flight
                // posts none, and its issue is read as the bash reads it,
                // unless the session refines it: that one takes no answer.
                let reads = |s: &crate::snapshot::Session| s.in_flight && !s.refine;
                let in_flight = self.s.sessions.iter().any(|s| s.issue == n && reads(s));
                if fresh.contains(&n) && !in_flight {
                    continue;
                }
                let tick = q.ans.tick.status.word();
                self.plan_answer(n, &q.ans, tick, &q.plan, room)?;
                continue;
            }
            let Some(retry) = self.retry_stands(n, &have, &q)? else {
                continue;
            };
            if room.want == 0 {
                if self.dry {
                    self.log(room.hold.clone());
                }
                continue;
            }
            self.mesh_ok()?;
            let Some(start) = self.retry_start(n, &have, &q, &retry)? else {
                continue;
            };
            if self.dry {
                self.log(format!(
                    "would run a cycle for #{n} (retry answered by {})",
                    start.starter
                ));
                return Err(End(0));
            }
            self.d.picked.push(n);
            self.act_gates(n);
            self.act_start(n, start);
            // The answer of `tehas answer` is spent; a reply needs nothing: its
            // question is no longer on record.
            self.decline_failing(n, &q.ans, None, Some(format!("WARN: could not take away the answer to the retry on #{n}; its question is no longer on record, so it starts nothing more")));
            return Err(End(0));
        }
        Ok(())
    }

    /// The question `n` waits on with the answer it has, or None with the line
    /// of why nothing of it is read this poll.
    fn question_of(&mut self, n: u64, bot: &str) -> Step<Option<Open>> {
        if self.unread(n) {
            return Ok(None);
        }
        let Some(q) = self.s.issues.get(&n).and_then(|i| i.question.clone()) else {
            self.need("question");
            return Ok(None);
        };
        let q = match q {
            Ok(q) => q,
            Err(e) if e.rc == 1 => {
                self.log(log_line::skip(
                    n,
                    format!("its question on record could not be read ({})", e.word),
                ));
                return Ok(None);
            }
            Err(e) => {
                return Err(self.fail(
                    format!("ERROR: the state store cannot be used: {}", e.line),
                    78,
                ))
            }
        };
        let mut qkind = q.kind.clone();
        let mut qid = q.id.clone();
        if qkind != "park" && qkind != "plan" {
            qid.clear();
            qkind.clear();
        }
        let Some(comments) = self.s.issues.get(&n).and_then(|i| i.comments.clone()) else {
            return Err(self.comments_unread(n));
        };
        let Some(ans) = comments.or_none().and_then(|c| {
            questions::answer_of(
                c,
                bot,
                self.s.bot_id,
                &self.c.allowed,
                &qid,
                &self.c.millwright,
            )
        }) else {
            return Err(self.fail(format!("ERROR: unreadable comments of #{n}"), 1));
        };
        let mut ans = match ans {
            Answer::Asked(a) => a,
            Answer::NotAsked { written_by } => {
                if let Some(by) = written_by {
                    self.log(log_line::skip(
                        n,
                        format!(
                            "its question was written by '{}', not the bot '{bot}'",
                            or_unknown(&by)
                        ),
                    ));
                } else if !qid.is_empty() {
                    // The line names the hold and what clears it: the label
                    // is the hold, not the read's bound, and a new comment
                    // lifts nothing while the question on record stays open.
                    self.log(log_line::skip(n, "its question is not among the last 100 comments; tehas:question is set and no comment carries the question, so the issue waits until its open points are answered or the label is taken off"));
                }
                return Ok(None);
            }
        };
        // A question asked before 2.0 and open at the upgrade is asked
        // again in 2.0's words, once: nothing of the old comment is read
        // as an answer this poll.
        if q.reask && !qid.is_empty() && ans.kind == qkind && ans.issue_number() == Some(n) {
            self.reask(n, &ans);
            return Ok(None);
        }
        // A sum on record of the comment as posted (before T4.7) is
        // adopted as its visible text's, in place, on this first read:
        // nothing is written to the code host and nothing asked again,
        // and the answer is read as it is.
        if q.old_sum && !qid.is_empty() && ans.kind == qkind && ans.issue_number() == Some(n) {
            self.adopt(n, &qid, &ans);
        }
        // An answer `tehas answer` gave reads as the box it stands for.
        // One the question does not offer is taken away, and said.
        // One a person's later tick or reply stands over is taken away
        // without a word. Either way the tick of the comment is read as
        // it is.
        let given = self.s.issues.get(&n).and_then(|i| i.answer.clone());
        let allowed = |by: &str| self.c.allowed(by);
        match (answer::overlay(&mut ans, given.as_ref(), allowed), &given) {
            (Overlay::Refused(why), Some(a)) => {
                self.log(log_line::skip(n, &why));
                let note = format!("The answer given for this question was not taken: {why}.");
                self.drop_answer(n, a.question, Some(&note));
            }
            (Overlay::Later(who), Some(a)) => {
                self.log(log_line::skip(
                    n,
                    format!(
                        "the answer of {} is no answer: {who} answered the question after it",
                        a.by
                    ),
                ));
                self.drop_answer(n, a.question, None);
            }
            _ => {}
        }
        if !qid.is_empty() && (ans.issue_number() != Some(n) || ans.kind != qkind) {
            self.log(log_line::skip(
                n,
                "the question on record does not belong to this issue",
            ));
            return Ok(None);
        }
        self.uncounted_replies(n, &ans);
        Ok(Some(Open {
            ans,
            id: qid,
            kind: qkind,
            reason: q.reason,
            plan: q.plan,
        }))
    }

    /// The retry answered in the park question `q` of `n`, which carries
    /// `have`, when it stands: every check of rule 4 before the room.
    fn retry_stands(&mut self, n: u64, have: &[String], q: &Open) -> Step<Option<Retry>> {
        let ans = &q.ans;
        let tick = ans.tick.status.word();
        let by = ans.tick.by.clone();
        if ans.kind == "park" && tick == "unoffered" {
            self.log(log_line::skip(
                n,
                format!("{by} answered a choice its question does not offer"),
            ));
            if !self.dry {
                self.decline(n, ans, Some("The reply names a choice this question does not offer, so nothing was started. Reply with the word of one of the choices it lists."));
            }
            return Ok(None);
        }
        if ans.kind != "park" || tick != "one" {
            return Ok(None);
        }
        if q.kind != "park" {
            self.log(log_line::skip(
                n,
                "a choice was made in a question this host has no record of",
            ));
            if !self.dry {
                self.decline(n, ans, Some("This question is not one the factory is waiting on. To retry, apply `tehas:ready`."));
            }
            return Ok(None);
        }
        // What was ticked is read from the label of the ticked box, which
        // questions::answer read from the comment's own line: the order of
        // the boxes decides nothing, and the two polls read the same list.
        // The text-only box is a retry as the comments one is; what
        // differs is that its record names no comment of the issue or of
        // the pull request. A comment posted before #1492 carries the old
        // labels, read as the retries they stand for.
        let retry = ans.ticked_label().and_then(tehas_core::question::retry_of);
        let Some(with_comments) = retry else {
            if !self.dry {
                let mut l = LabelChange::new(n, &ASKS, Self::label_fail(n, &ASKS, &[]));
                l.answered = Some((q.id.clone(), by.clone()));
                self.act(Action::Label(l));
            }
            return Ok(None);
        };
        // A press of Hold after the answer ends it, and a press of Release
        // brings it back to no life: the question waits as it did.
        if let Some(pressed) = ans.pressed() {
            let what = match pressed {
                Pressed::Ended(who) => format!("{who} put the issue on hold after it"),
                Pressed::Unknown(who) => {
                    format!("whether {who} put the issue on hold before or after it is not known")
                }
            };
            self.log(log_line::skip(n, format!("the retry that {by} answered is not started: {what}; answer `retry` again to start it")));
            return Ok(None);
        }
        let parked = !has(have, "tehas:running")
            && !has(have, "tehas:awaiting-merge")
            && has(have, "needs-human-attention");
        if !parked {
            self.log(log_line::skip(
                n,
                "a retry was answered but the issue is not parked",
            ));
            if !self.dry {
                self.decline(
                    n,
                    ans,
                    Some("Retry was asked for, but this issue is not parked, so nothing was started."),
                );
            }
            return Ok(None);
        }
        // The park of a lean start tehas work refused: the same start
        // would be refused again, and the lean driver is the only driver
        // since 2.4, so no answer of the box starts it. With
        // `tehas:classic` on the issue the tick is refused as a choice
        // of the label, which starts nothing; with it off the tick just
        // stays.
        let lean_refused = q.reason.as_deref() == Some(tehas_core::question::LEAN_REFUSED);
        if lean_refused && !has(have, CLASSIC) {
            self.log(log_line::wait(n, "a retry was answered on the park of a lean start this tehas cannot run; the lean driver is the only driver since 2.4, and no answer of the retry box starts it"));
            return Ok(None);
        }
        if !self.work_ok(n)? || !self.epic_ok(n, "tehas:ready", have) {
            return Ok(None);
        }
        let at = ans.tick.at.clone();
        if !self.unchanged_since(n, &at, &by, &format!("{by} answered retry"), "answer again")? {
            return Ok(None);
        }
        // The same hold the `tehas:ready` path applies before it starts
        // anything: while an open pull request closes the issue a cycle
        // would only stop at `existing-pr-detected`, so the tick is held
        // here. What comes off is the box, not a label.
        let url = match self.open_pr(n)? {
            Some(url) => Some(url),
            None => self.named_pr(n),
        };
        if let Some(url) = url {
            self.holds_on_pr_tick(n, ans, &url);
            return Ok(None);
        }
        Ok(Some(Retry {
            with_comments,
            lean_refused,
        }))
    }

    /// The start of a retry that stands, or None when a check after the room
    /// holds it.
    fn retry_start(
        &mut self,
        n: u64,
        have: &[String],
        q: &Open,
        retry: &Retry,
    ) -> Step<Option<Start>> {
        let ans = &q.ans;
        let by = ans.tick.by.clone();
        if !self.image_ok(n)? || !self.image_missing_ok(n) {
            return Ok(None);
        }
        // A person's tehas:ready that park_holds held comes off with this
        // start: it is the new approval the driver reads the label for.
        let held = has(have, "tehas:ready") && {
            self.events(n)?;
            matches!(
                self.standing(n, "tehas:ready"),
                tehas_core::credit::Credit::Credited(_)
            )
        };
        let follows = !held && !retry.lean_refused;
        let driver = match self.driver(n, have, follows)? {
            Choice::Wait => return Ok(None),
            Choice::Stranger(s) => {
                self.lean_deny(n, &s);
                if !self.dry {
                    let note = format!(
                        "Retry was asked for and nothing was started: {}, then answers retry again.",
                        s.said()
                    );
                    self.decline(n, ans, Some(&note));
                }
                return Ok(None);
            }
            d => d,
        };
        match self.block_there(n, follows) {
            None => return Ok(None),
            Some(true) => {}
            Some(false) => {
                let why = text::no_spec();
                self.log(log_line::skip(
                    n,
                    format!("the retry that {by} answered is not started: {why}"),
                ));
                if !self.dry {
                    let note = format!("Retry was asked for and nothing was started: {why}. A person writes that block, then answers retry again.");
                    self.decline(n, ans, Some(&note));
                }
                return Ok(None);
            }
        }
        // Any hold that counts ends the answer as a press of Hold does.
        if let Err(ended) = self.unheld_at(n, &ans.tick.at) {
            let what = match &ended {
                Ended::Held(who) | Ended::TakenOff(_, who) => {
                    format!("a comment by '{}' holds the issue since", or_unknown(who))
                }
                Ended::Unread(why) => refusal_words(*why).to_string(),
            };
            self.log(log_line::skip(n, format!("the retry that {by} answered is not started: {what}; answer `retry` again to start it")));
            return Ok(None);
        }
        let mut remove = vec!["tehas:question".to_string()];
        for l in ["tehas:ready", "tehas:millwright-escalated"] {
            if has(have, l) {
                remove.push(l.into());
            }
        }
        let mut extra = StartExtra {
            retry: Some(RetryTick {
                comment: ans.comment.clone(),
                since: ans.asked_at.clone(),
                issue_alone: !retry.with_comments,
            }),
            ..StartExtra::default()
        };
        driver.bind(&mut extra, &mut remove, have);
        let how = if ans.tick.answered { "answer" } else { "reply" };
        Ok(Some(Start {
            starter: by,
            verb: "retry answered".into(),
            how: how.into(),
            given_at: ans.tick.at.clone(),
            given_how: how.into(),
            remove,
            extra,
        }))
    }

    /// Whether the retry answered on the park of `n` starts, None when none is
    /// answered.
    pub(super) fn by_retry(&mut self, n: u64) -> Step<Option<bool>> {
        let asking = self.s.asking.iter().flatten().flatten();
        let Some(i) = asking.into_iter().find(|i| i.number == Some(n)) else {
            return Ok(None);
        };
        let bot = self.bot.clone();
        let Some(q) = self.question_of(n, &bot)? else {
            return Ok(None);
        };
        let ticked = q
            .ans
            .ticked_label()
            .and_then(tehas_core::question::retry_of);
        let asked = q.ans.kind == "park" && q.ans.tick.status.word() == "one" && ticked.is_some();
        let start = match self.retry_stands(n, &i.labels, &q)? {
            Some(retry) => self.retry_start(n, &i.labels, &q, &retry)?,
            None => None,
        };
        Ok((asked || start.is_some()).then_some(start.is_some()))
    }

    /// mesh_ok: a model endpoint that does not answer ends the poll; a dry
    /// run says why.
    pub(super) fn mesh_ok(&mut self) -> Step {
        if self.s.endpoint_hold.is_empty() {
            return Ok(());
        }
        if self.dry {
            let h = self.s.endpoint_hold.clone();
            self.log(h);
        }
        Err(End(0))
    }

    /// Rule 4a: a cycle a provider outage parked starts again once, on the
    /// word of whoever started it, unless that approval ended since.
    pub(super) fn outage(&mut self, room: &Room) -> Step {
        if room.want <= 0 {
            return Ok(());
        }
        let Some(owed) = self.owed_parks()? else {
            return Ok(());
        };
        for p in owed {
            let (n, start) = match self.owed_start(&p)? {
                Owed::Start(n, start) => (n, start),
                Owed::Held => continue,
                Owed::Unread => return Ok(()),
            };
            if self.dry {
                self.log(format!(
                    "would run a cycle for #{n} (retry after a provider outage, started by {})",
                    start.starter
                ));
                return Err(End(0));
            }
            self.act_gates(n);
            self.d.picked.push(n);
            self.act_start(n, *start);
            return Err(End(0));
        }
        Ok(())
    }

    /// The parks owed a retry, None when they are not read yet.
    fn owed_parks(&mut self) -> Step<Option<Vec<OwedPark>>> {
        match self.s.owed.clone() {
            None => {
                self.need("owed");
                Ok(None)
            }
            Some(Err(e)) => {
                let rc = if e.rc == 1 { 1 } else { 78 };
                Err(self.fail(
                    format!(
                        "ERROR: the state store could not list the parks owed a retry ({})",
                        e.word
                    ),
                    rc,
                ))
            }
            Some(Ok(o)) => Ok(Some(o)),
        }
    }

    /// Whether the retry `n` is owed after a provider outage starts, None when
    /// it is owed none.
    pub(super) fn by_outage(&mut self, n: u64) -> Step<Option<bool>> {
        let owed = self.owed_parks()?.unwrap_or_default();
        let Some(p) = owed.iter().find(|p| p.issue == Some(n)) else {
            return Ok(None);
        };
        Ok(Some(matches!(self.owed_start(p)?, Owed::Start(..))))
    }

    /// Says on `n` that its text is not the one its retry rests on.
    /// The retry is spent with it, so it is said once.
    fn outage_text_changed(&mut self, n: u64) {
        self.act(Action::Say {
            issue: n,
            say: format!("Tehas did not start this issue again after the provider outage: its title or text was changed after it was first approved. To start it, an account named in `TEHAS_ALLOWED_LABELERS` applies `{READY}` to this issue itself."),
            markers: Vec::new(),
        });
    }

    /// What the retry the park `p` is owed comes to: every check of rule 4a
    /// but the room.
    fn owed_start(&mut self, p: &OwedPark) -> Step<Owed> {
        // A row of a shape the store never writes is said: one with no
        // issue cannot be spent, one with no start is spent once.
        let Some(n) = p.issue.filter(|n| (1..=ISSUE_MAX).contains(n)) else {
            self.log(format!(
                "WARN: a park owed a retry after a provider outage names no issue tehas can read (issue={})",
                p.issue_said
            ));
            return Ok(Owed::Held);
        };
        if self.unread(n) {
            return Ok(Owed::Held);
        }
        let Some(started) = p.started_at.filter(|t| *t <= TIME_MAX) else {
            self.log(log_line::skip(n, format!("its retry after a provider outage is not started: its park record has no time its cycle began (started_at={})",
                p.started_said
            )));
            if !self.dry {
                self.act(Action::ParkRetry(n));
            }
            return Ok(Owed::Held);
        };
        let by = p.started_by.text_or_empty().to_string();
        if self.running(n) {
            return Ok(Owed::Held);
        }
        let view = match self.owed_view(n) {
            None => {
                self.log(log_line::skip(n, "its retry after a provider outage waits: its issue could not be read this poll"));
                return Ok(Owed::Held);
            }
            Some(View::Failed) => {
                return Err(self.fail(format!("ERROR: the labels of #{n} could not be read"), 1))
            }
            Some(View::Read(v)) => v,
        };
        let have = view.labels;
        if has(&have, "tehas:ready") || self.refine_holds(n, &have) {
            return Ok(Owed::Held);
        }
        let driver = self.driver(n, &have, true)?;
        if matches!(driver, Choice::Wait) {
            return Ok(Owed::Held);
        }
        // The retry rests on the root approval the parked cycle started
        // from: the row its own start used, which must hold proof and
        // come from an account the list names now. A row of no proof is
        // no base: the retry stops for a person, said once.
        let record = match self.s.issues.get(&n).and_then(|i| i.approval.clone()) {
            None => {
                self.need("approval");
                return Ok(Owed::Unread);
            }
            Some(Err(())) => {
                self.log(log_line::skip(n, "its retry after a provider outage waits: its approval could not be read this poll"));
                return Ok(Owed::Held);
            }
            Some(Ok(None)) => {
                self.log(log_line::skip(n, "its retry after a provider outage is not started: it rests on no approval on record; it waits for a person"));
                if !self.dry {
                    self.act(Action::ParkRetry(n));
                }
                return Ok(Owed::Held);
            }
            Some(Ok(Some(r))) => r,
        };
        // The row read must be the one the parked cycle ran on: a stale
        // decision that names another cycle starts nothing.
        if record.used_by != p.attempt {
            self.log(log_line::skip(n, "its retry after a provider outage waits: its approval names a different cycle than its park"));
            return Ok(Owed::Held);
        }
        // The end of a session that refines the issue spends the retry and says
        // on it how a cycle starts, so nothing here says it as well.
        if record.by_comment() && (self.s.sessions.iter()).any(|s| s.issue == n && s.refine) {
            self.log(log_line::skip(
                n,
                "its retry after a provider outage waits: a planning session that ends is open",
            ));
            return Ok(Owed::Held);
        }
        let root = match record.base().filter(|b| self.c.allowed(&b.by)) {
            Some(b) => b,
            None => {
                self.log(log_line::skip(n, "its retry after a provider outage is not started: it rests on no approval of a person the list names now; it waits for a person"));
                self.tell_ready_on(n, &record, super::comment_gone::OUTAGE);
                if !self.dry {
                    self.act(Action::ParkRetry(n));
                }
                return Ok(Owed::Held);
            }
        };
        let mut changed = false;
        let held = matches!(driver, Choice::Stranger(_))
            || view.state.as_deref() != Some("OPEN")
            || !has(&have, ATTENTION)
            || has(&have, RUNNING)
            || self.plan_open(n)
            || !self.c.allowed(&by)
            || {
                let (what, again) = ("its last cycle began", "apply tehas:ready");
                match self.text_since(n, &root.at, root.approver(), what, again)? {
                    super::Since::Same => false,
                    super::Since::Changed => {
                        changed = true;
                        true
                    }
                    super::Since::Unjudged => {
                        let out = format!("to go on with it, a person must {again}");
                        self.unjudged(n, &format!("after {what}"), &out);
                        return Ok(Owed::Held);
                    }
                }
            };
        if held {
            if let Choice::Stranger(s) = &driver {
                self.lean_deny(n, s);
            }
            self.log(log_line::skip(
                n,
                "its retry after a provider outage is not started; it waits for a person",
            ));
            if !self.dry {
                self.act(Action::ParkRetry(n));
                if let Choice::Stranger(s) = &driver {
                    let say = format!("Tehas did not start this issue again after the provider outage: {}, then applies `tehas:ready`.", s.said());
                    self.act(Action::Say {
                        issue: n,
                        say,
                        markers: Vec::new(),
                    });
                }
                if changed {
                    self.outage_text_changed(n);
                }
            }
            return Ok(Owed::Held);
        }
        // No person acts at this start: a removal of the label since the
        // approval ends it here as it does at any other.
        let stands = self.root_outlasts(n, &root);
        let stands = stands.and_then(|()| self.root_unheld(n, &root));
        let over = match stands {
            Ok(()) => None,
            Err(Over::Ended(on, Ended::TakenOff(label, who))) => {
                let (label, who, on) = (label.name(), or_unknown(&who), of_epic(n, on));
                Some(format!(
                    "{label} was taken off{on} by '{who}' after its approval"
                ))
            }
            Err(Over::Ended(on, Ended::Held(who))) => {
                let (who, it) = (or_unknown(&who), held_one(n, on, "it"));
                Some(format!("a comment by '{who}' held {it} after its approval"))
            }
            Err(Over::Changed(epic, what)) => {
                Some(format!("its epic #{epic} was approved again, but {what}"))
            }
            Err(Over::Ended(on, Ended::Unread(why))) => {
                let (why, on) = (refusal_words(why), on_epic(n, on));
                self.log(log_line::skip(n, format!("its retry after a provider outage waits: whether its approval still stands could not be read{on}: {why}; {READY} by an allowed account starts it")));
                return Ok(Owed::Held);
            }
        };
        if let Some(what) = over {
            self.log(log_line::skip(n, format!("its retry after a provider outage is not started: {what}; it waits for a person")));
            if !self.dry {
                self.act(Action::ParkRetry(n));
            }
            return Ok(Owed::Held);
        }
        // Whoever changed it: the text is the one approved, as a refresh and a
        // finish ask.
        match text::is_approved(&self.text(n), &root.body_sha256) {
            Some(true) => {}
            None => {
                self.text_waits(n, None);
                return Ok(Owed::Held);
            }
            Some(false) => {
                let by = &root.by;
                self.log(log_line::skip(n, format!("its retry after a provider outage is not started: its text is not the text {by} first approved; it waits for a person")));
                if !self.dry {
                    self.act(Action::ParkRetry(n));
                    self.outage_text_changed(n);
                }
                return Ok(Owed::Held);
            }
        }
        match self.block_there(n, true) {
            None => return Ok(Owed::Held),
            Some(true) => {}
            Some(false) => {
                self.log(log_line::skip(n, format!("its retry after a provider outage is not started: {}; it waits for a person",
                    text::no_spec()
                )));
                if !self.dry {
                    self.act(Action::ParkRetry(n));
                    let why = text::no_spec_said(READY);
                    self.act(Action::Say {
                        issue: n,
                        say: format!(
                            "Tehas did not start this issue again after the provider outage: {why}"
                        ),
                        markers: Vec::new(),
                    });
                }
                return Ok(Owed::Held);
            }
        }
        let mut remove = asks_on(&have);
        let mut extra = StartExtra::default();
        driver.bind(&mut extra, &mut remove, &have);
        extra.rests_attempt = p.attempt;
        let start = Start {
            starter: by,
            verb: "requeued".into(),
            how: "start of the cycle a provider outage parked".into(),
            given_at: iso(started),
            given_how: "outage-retry".into(),
            remove,
            extra,
        };
        Ok(Owed::Start(n, Box::new(start)))
    }

    /// refresh_held: why the sandbox image lets no refresh start on this
    /// host, empty when it lets one.
    pub(super) fn refresh_held(&mut self) -> Option<String> {
        match self.s.continues {
            None => {
                self.need("continues");
                None
            }
            Some(true) => Some(String::new()),
            Some(false) => Some(format!(
                "the pi-rukas in the sandbox image {} does not take --continue-pr",
                self.c.image
            )),
        }
    }

    /// Why the refresh `n` asks for waits for a person, or for a read: the
    /// approval its pull request rests on ended when `tehas:ready` was taken
    /// off the issue or a comment held it since, or whether it was could not be
    /// read. A hold is known once the refresh would start. No person
    /// acts at a refresh. None while nothing of that keeps it, and where the
    /// record names no approval, which drops the request.
    pub(super) fn refresh_ended(&self, n: u64) -> Option<String> {
        let approval = self.s.issues.get(&n)?.approval.as_ref()?;
        let record = approval.as_ref().ok()?.as_ref()?;
        let rests = record.base().filter(|b| b.stands(self.c))?;
        let over = self.root_outlasts(n, &rests).err().or_else(|| {
            let hold = self.known_hold_of(n, &rests);
            hold.filter(|over| self.keeps_refresh(n, over))
        })?;
        // The label drops the request there: `refresh_labels_why`.
        let labels = self.work(n).map(|w| &w.labels);
        let handed = matches!(labels, Some(Labels::Names(have)) if has(have, ATTENTION));
        let but = match handed {
            true => format!("; on this issue, which carries {ATTENTION}, it drops the request"),
            false => String::new(),
        };
        let why = match over {
            Over::Changed(epic, what) => {
                format!("the refresh of #{n} waits: its epic #{epic} was approved again, but {what}; {READY} by an allowed account frees it")
            }
            Over::Ended(on, Ended::Held(who)) => {
                let (who, held) = (or_unknown(&who), held_one(n, on, "the issue"));
                format!("the refresh of #{n} waits: a comment by '{who}' holds {held} since the approval it rests on; {READY} by an allowed account frees it")
            }
            Over::Ended(on, Ended::TakenOff(label, who)) => {
                let (label, who, on) = (label.name(), or_unknown(&who), of_epic(n, on));
                format!("the refresh of #{n} waits: {label} was taken off{on} by '{who}' after the approval it rests on; {READY} by an allowed account frees it")
            }
            Over::Ended(on, Ended::Unread(why)) => {
                let (why, on) = (refusal_words(why), on_epic(n, on));
                format!("the refresh of #{n} waits until a poll can read whether its approval still stands{on}: {why}; {READY} by an allowed account frees it too")
            }
        };
        // Left out where the next poll would not read the whole of it back.
        let whole = why.len() + but.len() <= crate::snapshot::HELD_MAX;
        Some(if whole { why + &but } else { why })
    }

    /// Whether what is known of a hold on `n` keeps its refresh: one that was
    /// read does, unless an allowed account's label is newer, and one that
    /// could not be read does while no such label stands.
    fn keeps_refresh(&self, n: u64, over: &Over) -> bool {
        !matches!(over, Over::Ended(_, Ended::Unread(_))) || !self.own_ready(n)
    }

    /// What `tehas status` says of the requests in `waits`, each with its
    /// words of [`Poll::refresh_ended`]: the first in full, the others by
    /// number, within what the next poll reads of it.
    pub(super) fn refresh_waiting(waits: &[(u64, String)]) -> String {
        let Some(((_, first), more)) = waits.split_first() else {
            return String::new();
        };
        let mut said = first.clone();
        for (i, (n, _)) in more.iter().enumerate() {
            let next = format!("{} #{n}", if i == 0 { "; so does that of" } else { "," });
            if said.len() + next.len() > crate::snapshot::HELD_MAX {
                break;
            }
            said.push_str(&next);
        }
        said
    }

    /// What of pull request `node` keeps the refresh of `n` that `req` asks
    /// for from starting: "wait" while GitHub has not said whether it
    /// conflicts, "busy" while it carries tehas:refreshing, empty when
    /// nothing does, and otherwise why the request goes.
    fn refresh_pull_why(&self, n: u64, node: &PullRead, head_sha: &str, bot: &str) -> String {
        let number = &node.number_said;
        let rule = refresh_why(node, bot, &self.c.repo);
        let merge = node.merge.as_deref().unwrap_or("");
        if node.state != "OPEN" {
            format!("pull request #{number} is not open")
        } else if !rule.is_empty() {
            format!("pull request #{number}: {rule}")
        } else if node.closing.first().and_then(|i| i.number) != Some(n) {
            format!("pull request #{number} does not close #{n}")
        } else if node.head_oid.as_deref() != Some(head_sha) {
            format!("pull request #{number} moved since the request")
        } else if merge == "UNKNOWN" {
            "wait".into()
        } else if merge != "CONFLICTING" {
            format!("pull request #{number} no longer conflicts")
        } else if has(&node.labels, "tehas:refreshing") {
            "busy".into()
        } else {
            String::new()
        }
    }

    fn refresh_drop(&mut self, n: u64, why: &str) -> Step<Option<Start>> {
        self.log(format!("drop the refresh of #{n}: {why}"));
        if !self.dry {
            self.act(Action::RefreshDrop(n));
            self.refresh_gone(n);
        }
        Ok(None)
    }

    /// The demand no longer tells the dropped request of `n` as waiting. The
    /// next poll logs what the others wait for, where that was not said yet.
    fn refresh_gone(&mut self, n: u64) {
        let told = self.refresh_waits.len();
        self.refresh_waits.retain(|(waits, _)| *waits != n);
        if told == self.refresh_waits.len() {
            return;
        }
        if let Some(super::Demand::Counted(c)) = &mut self.d.demand {
            let held = Self::refresh_waiting(&self.refresh_waits);
            c.refresh_hold = (!held.is_empty()).then_some(held);
        }
    }

    /// refresh_say: a hold a person can act on, said once for each key.
    fn refresh_say(&mut self, n: u64, key: &str, why: &str) -> Step<Option<Start>> {
        self.refresh_drop(n, why)?;
        let Some(said) = self.s.issues.get(&n).and_then(|i| i.refresh_said.clone()) else {
            self.need("refresh_said");
            return Ok(None);
        };
        if !self.dry && said != key {
            self.act(Action::SayOnce {
                issue: n,
                key: key.to_string(),
                say: format!("Tehas does not refresh this issue's pull request on its own: {why}. It conflicts with the branch: a person resolves the conflict, or closes the pull request and then applies `tehas:ready` to start a fresh cycle."),
            });
        }
        Ok(None)
    }

    /// A refresh request that stays for a later poll.
    fn refresh_later(&mut self, n: u64, why: &str) -> Step<Option<Start>> {
        self.log(log_line::wait(n, format!("its refresh waits: {why}")));
        Ok(None)
    }

    /// Rule 4b, refresh_ok: the start of a refresh request, or None when it
    /// waits or goes.
    pub(super) fn refresh_ok(&mut self, n: u64, bot: &str) -> Step<Option<Start>> {
        let Some(held) = self.refresh_held() else {
            return Ok(None);
        };
        if !held.is_empty() {
            if !self.refresh_said {
                self.log(format!("hold refreshes: {held}"));
            }
            self.refresh_said = true;
            return Ok(None);
        }
        let Some(req) = self.s.issues.get(&n).and_then(|i| i.request.clone()) else {
            self.need("request");
            return Ok(None);
        };
        let Some(req) = req.target else {
            return self.refresh_drop(n, "its request cannot be read");
        };
        let pr = req.pr;
        if self.running(n) {
            // A refresh that ran nothing writes its request before it ends.
            return self.refresh_later(n, "a cycle runs on it");
        }
        if self.plan_open(n) {
            return self.refresh_drop(n, "a planning session is open on it");
        }
        // An issue the page left out is dropped only when read closed by
        // itself; one missing or unread keeps its request.
        if self.s.issues.get(&n).is_none_or(|i| i.work.is_none()) {
            match self.known(n) {
                Known::Closed(_) => return self.refresh_drop(n, "it is not an open issue"),
                Known::Unread(_) => return Ok(None),
                _ => {
                    self.log(log_line::skip(
                        n,
                        "its refresh request waits: its issue could not be read this poll",
                    ));
                    return Ok(None);
                }
            }
        }
        if !self.work_ok(n)? {
            return self.refresh_drop(n, "it is not an open issue");
        }
        let have = self
            .work(n)
            .map(|w| w.labels.names().to_vec())
            .unwrap_or_default();
        // The labels are read before the cycles, so one that ended between
        // the two reads is seen here only.
        if has(&have, "tehas:running") {
            return self.refresh_later(n, "it carries tehas:running");
        }
        if let Some(why) = refresh_labels_why(&have) {
            return self.refresh_drop(n, &why);
        }
        let none = "this host has no approval of a person's that its pull request rests on";
        let record = match self.s.issues.get(&n).and_then(|i| i.approval.clone()) {
            None => {
                self.need("approval");
                return Ok(None);
            }
            Some(Err(())) => {
                self.log(log_line::wait(n, "its approval could not be read"));
                return Ok(None);
            }
            Some(Ok(None)) => return self.refresh_drop(n, none),
            Some(Ok(Some(r))) => r,
        };
        let Some(rests) = record.base().filter(|b| b.stands(self.c)) else {
            self.tell_ready_on(n, &record, super::comment_gone::REFRESH);
            return self.refresh_drop(n, none);
        };
        let count = record.refresh_count(&rests);
        let by = rests.by.clone();
        let at = rests.at.clone();
        let approver = rests.approver().to_string();
        let what = format!("{by} approved it");
        let since = self.text_since(n, &at, &approver, &what, "a person applies tehas:ready")?;
        if since == super::Since::Changed {
            return self.refresh_drop(
                n,
                &format!("its title or text was changed since {by} approved it"),
            );
        }
        let Some(same) = text::is_approved(&self.text(n), &rests.body_sha256) else {
            self.text_waits(n, None);
            return Ok(None);
        };
        if !same {
            return self.refresh_drop(n, &format!("its text is not the text {by} approved"));
        }
        let node = match self.s.pulls.get(&pr).cloned() {
            None => {
                self.need("pull");
                return Ok(None);
            }
            Some(PullNode::Failed { line, unread }) => {
                let end = self.unreadable(&format!("pull request #{pr}"), line.as_deref());
                return Err(match unread {
                    true => self.held(n, end, Fault::Item),
                    false => end,
                });
            }
            Some(PullNode::Unreadable) => {
                return self.refresh_drop(n, &format!("pull request #{pr} cannot be read"));
            }
            Some(PullNode::Read(node)) => node,
        };
        let why = self.refresh_pull_why(n, &node, &req.head_sha, bot);
        match why.as_str() {
            "" => {}
            "wait" => {
                self.log(log_line::wait(
                    n,
                    format!("GitHub has not said yet whether pull request #{pr} conflicts"),
                ));
                return Ok(None);
            }
            "busy" => {
                self.log(log_line::wait(
                    n,
                    format!("pull request #{pr} carries tehas:refreshing"),
                ));
                return Ok(None);
            }
            w => return self.refresh_drop(n, w),
        }
        // Asked after the pull request: the request of one that a person
        // made ready to merge goes.
        if since == super::Since::Unjudged {
            let out = format!(
                "a person resolves the conflict, or closes the pull request and applies `{}`",
                super::READY
            );
            self.unjudged(n, &format!("after {what}"), &out);
            return Ok(None);
        }
        let Some(count) = count else {
            return self.refresh_drop(
                n,
                "its approval record does not say how many refreshes there were",
            );
        };
        if count as i64 >= self.c.refresh_max {
            return self.refresh_say(
                n,
                &format!("cap {at} {count}"),
                &format!("it was refreshed {count} times since {by} approved it, the limit"),
            );
        }
        let history = match self.s.issues.get(&n).and_then(|i| i.history.clone()) {
            None => {
                self.need("history");
                return Ok(None);
            }
            Some(Err(())) => {
                self.log(log_line::wait(n, "its history could not be read"));
                return Ok(None);
            }
            Some(Ok(h)) => h,
        };
        // The last of the holds: a refresh that parked since the approval is
        // not offered again. One whose history cannot be read waits, above.
        let (parked, unread) = parked_rows(&history, &at);
        if parked {
            let why = if unread {
                format!("a refresh of it since {by} approved it parked, its start unread, so it is held")
            } else {
                format!("a refresh of it since {by} approved it parked")
            };
            return self.refresh_say(n, &format!("park {at}"), &why);
        }
        // It waits and keeps its request. The demand said why, once; where
        // it counted nothing this poll, the line is here.
        if let Some(why) = self.refresh_ended(n) {
            if !self.refresh_said {
                self.log(log_line::wait(n, &why));
            }
            return Ok(None);
        }
        if !self.image_ok(n)? || !self.image_missing_ok(n) {
            return Ok(None);
        }
        let driver = match self.driver(n, &have, true)? {
            Choice::Wait => return Ok(None),
            Choice::Stranger(s) => {
                return self.refresh_say(n, &format!("lean {}", s.who), &s.said());
            }
            d => d,
        };
        match self.block_there(n, true) {
            None => return Ok(None),
            Some(true) => {}
            Some(false) => return self.refresh_say(n, &format!("spec {at}"), &text::no_spec()),
        }
        let branch: String = node
            .base_ref
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
            .collect();
        let url = Some(node.url.as_str())
            .filter(|u| {
                u.starts_with("https://")
                    && u[8..].bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'.' | b'/' | b'_' | b'-')
                    })
                    && u.len() > 8
            })
            .unwrap_or("");
        let mut remove = Vec::new();
        for l in ["tehas:awaiting-merge", "tehas:question", "tehas:ready"] {
            if has(&have, l) {
                remove.push(l.to_string());
            }
        }
        let mut extra = StartExtra {
            refresh: Some(RefreshOf {
                pr,
                url: url.to_string(),
                head_sha: req.head_sha.clone(),
                base_sha: req.base_sha.clone(),
                branch: if branch.is_empty() {
                    self.c.branch.clone()
                } else {
                    branch
                },
            }),
            // A lean refresh takes the label off as it starts: the cycle that
            // puts it back is told it was there.
            attention: has(&have, "needs-human-attention"),
            ..StartExtra::default()
        };
        // It waits and keeps its request; the demand says why.
        let hold = self.root_unheld(n, &rests).err();
        if hold.is_some_and(|over| self.keeps_refresh(n, &over)) {
            return Ok(None);
        }
        driver.bind(&mut extra, &mut remove, &have);
        Ok(Some(Start {
            starter: by,
            verb: "refresh".into(),
            how: format!("approval of {at}"),
            given_at: at,
            given_how: "refresh".into(),
            remove,
            extra,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_counts_on_the_same_approval_only() {
        let base = json!({"at": "2026-10-01T00:00:00Z", "by": "alice"});
        let r = json!({"how": "refresh", "refreshes": 2, "rests_on": {"at": "2026-10-01T00:00:00Z", "by": "alice"}});
        assert_eq!(refresh_count(&r, &base), Some(2));
        assert_eq!(refresh_count(&json!({"how": "approved"}), &base), Some(0));
        let other = json!({"how": "refresh", "refreshes": 2, "rests_on": {"at": "2026-09-01T00:00:00Z", "by": "alice"}});
        assert_eq!(refresh_count(&other, &base), Some(0));
        // The last start was a refresh whose push check was refused.
        let none = json!({"how": "refresh", "refreshes": 0, "rests_on": base});
        assert_eq!(refresh_count(&none, &base), Some(0));
        let bad = json!({"how": "refresh", "refreshes": -1, "rests_on": base});
        assert_eq!(refresh_count(&bad, &base), None);
    }

    #[test]
    fn a_park_holds_a_refresh_only_from_the_approval_on() {
        let at = "2026-10-01T00:00:00Z";
        let park = |started: Value| json!({"how": "refresh", "parked": true, "started": started});
        // [why, row, holds]: one row, and whether it holds a refresh.
        let cases: &[(&str, Value, bool)] = &[
            (
                "a park from the approval's second on",
                park(json!(1790899201)),
                true,
            ),
            (
                "a park before the approval: of an older call",
                park(json!(1790769600)),
                false,
            ),
            ("a park with no start on record", park(Value::Null), true),
            (
                "a park whose row has no start at all",
                json!({"how": "refresh", "parked": true}),
                true,
            ),
            (
                "a start that is not a count of seconds",
                park(json!("1790899201")),
                true,
            ),
            ("a start that is negative", park(json!(-1)), true),
            (
                "a start past the last date iso writes",
                park(json!(100_000_000_000u64)),
                true,
            ),
            (
                "a park that is not JSON true",
                json!({"how": "refresh", "parked": "true", "started": 1790899201}),
                false,
            ),
            (
                "a park that is not parked",
                json!({"how": "refresh", "parked": false, "started": 1790899201}),
                false,
            ),
            (
                "the park of a cycle that was no refresh",
                json!({"how": "approved", "parked": true, "started": 1790899201}),
                false,
            ),
        ];
        for (why, row, holds) in cases {
            // A park held on a start the rule cannot read is told apart from
            // one it dated, so the poll can say which it answered: a row that
            // gives no start, or one the bound has just struck out.
            let readable = row
                .get("started")
                .and_then(Value::as_u64)
                .is_some_and(|s| s <= MAX_START);
            assert_eq!(
                parked(std::slice::from_ref(row), at),
                (*holds, *holds && !readable),
                "{why}"
            );
        }
        assert!(!parked(&[], at).0);
    }

    #[test]
    fn an_approval_that_names_no_instant_orders_no_park() {
        // The rule orders a park's start against the approval's stamp as text,
        // so a stamp of any other shape holds, and none at all is no date to
        // measure a park from.
        let row = |started| json!({"how": "refresh", "parked": true, "started": started});
        for at in ["2026-10-01Z", "2026-10-1", "Z", "2026-10-01T00:00:00"] {
            assert!(parked(&[row(1790769600)], at).0, "{at}");
        }
        assert!(!parked(&[row(1790769600)], "").0);
    }
}
