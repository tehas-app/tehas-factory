//! The end of a planning session of `tehas:refine`: one comment with what is
//! left of it, then no label and no approval on the issue that would start a
//! cycle now that no session holds it, then the session's record closed.

use super::refine_waits::Waits;
use super::{text, word, Writer};
use crate::decide::refine_gone::{INSTEAD, REFINE};
use crate::decide::READY;
use crate::read::queue_shapes::{PLANNING, QUESTION};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::UNIX_EPOCH;
use tehas_core::file::{read_regular, write_atomic, Temp, READ_BOUND};
use tehas_core::plan::{clip_plan, text_of, CLIP};
use tehas_core::question::{close_open_fence, q_clean, QUESTION_MAX, TURN_TEXT_MAX};
use tehas_core::verb::{Plans, Verb};
use tehas_ports::{
    CommentId, Happened, HappenedKind, Outcome, TicketDigest, TicketState, Unread, Window, ALL_MAX,
};

/// The labels that start a cycle.
const STARTS: [&str; 2] = ["tehas:ready", "tehas:blocked"];

/// How much of an answer the comment holds beside a whole turn's text.
const ANSWER_MAX: usize = 15_000;

/// How much of the links to what the session filed.
const LINKS_MAX: usize = 4_000;

/// How long the comment may be: a site takes 65,536 characters.
const SAY_MAX: usize = 62_000;

/// The key of the outcome that keeps that [`Writer::refine_unread`] said its line.
const UNREAD: &str = "unread_said";

/// The key of an outcome whose text is Tehas's own and not the session's.
pub(super) const OWN: &str = "own_words";

/// How a start is made once the session is over.
pub(super) const TO_START: &str =
    "an account named in `TEHAS_ALLOWED_LABELERS` applies `tehas:ready`.";

/// `words`, and where they ask for that label what it does to a
/// hold comment: said once, however often they ask.
fn hold_said(words: String) -> String {
    match words.contains(TO_START) {
        true => format!("{words}\n\nIf a hold comment holds this issue too, `{READY}` lifts that hold: look for one first."),
        false => words,
    }
}

/// The ending as the turn's outcome keeps it, under `over`, from before the
/// comment goes until the session is closed: a poll that stops anywhere
/// between goes on from it.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Ending {
    /// The comment still to be made, to the letter.
    say: Option<String>,
    /// When the first comment was first tried, by the clock of this host.
    tried: Option<i64>,
    /// When the first comment was on the issue, by the clock of this host.
    said: Option<i64>,
    /// The id of that comment, None where none was named: when it was made by
    /// the site's clock is on the site alone.
    comment: Option<String>,
    /// The labels and the approvals of `tehas start`, by their times, that
    /// the comments name.
    labels: Vec<String>,
    hosts: Vec<i64>,
    /// The labels a second comment named, each with the site's time it was put
    /// on at, None where the record did not show one.
    again: Vec<(String, Option<i64>)>,
    /// What waited on the issue to go on by itself, as the comments name it.
    waits: Vec<Waits>,
    /// The answer to its question that the comments hold, as they hold it.
    answer: String,
}

/// What a session's record and its last turn's outcome hold for the comment.
struct Left {
    /// The question on the issue that waits for its answer, "" where none does.
    question: String,
    /// The last answer whose turn did not end well, "" for one that is a
    /// comment on the issue.
    unused: String,
    filed: Vec<String>,
    /// Whether this issue was to be closed with the filing.
    closes: bool,
    /// When the last turn began.
    began: Option<i64>,
    /// The last turn's text and its question.
    text: String,
    /// Whether that text is Tehas's own, on a turn that did not finish.
    own: bool,
    asked: String,
    /// The title and the body of a chosen "Update this issue", and whether the
    /// plan of it is on the issue already.
    update: Option<(String, String)>,
    shown: bool,
    /// The ending that an earlier poll began.
    over: Option<Ending>,
}

/// `labels`, and the approval of `tehas start` where there is a `host`'s, as a
/// comment names them.
fn named(labels: &[String], host: bool) -> String {
    let mut all: Vec<String> = labels.iter().map(|l| format!("`{l}`")).collect();
    if host {
        all.push("the approval of `tehas start`".into());
    }
    all.join(" and ")
}

/// `words` safe to post, in `max` characters at the most, and where they are
/// cut a line that says so of `what`.
fn quoted(words: &str, max: usize, what: &str) -> String {
    let whole = close_open_fence(&q_clean(words, max + 1));
    if whole.chars().count() <= max {
        return whole;
    }
    let line = format!("\n\n(cut: {what} is longer than this comment holds)");
    let room = max.saturating_sub(line.chars().count());
    // What closes a fence is as long as what opened it, so half of the room
    // always holds a text and its end.
    let half = (room / 2).saturating_sub(1);
    let mut take = room;
    loop {
        let cut = close_open_fence(&q_clean(words, take));
        let over = cut.chars().count().saturating_sub(room);
        if over == 0 || take <= half {
            return cut + &line;
        }
        take = take.saturating_sub(over).max(half);
    }
}

/// A text of the session that is on no comment yet.
struct Quote {
    /// The sentence above it, "" where it needs none.
    lead: &'static str,
    words: String,
    /// The most characters of it, and what it is where it is cut.
    max: usize,
    what: &'static str,
}

impl Quote {
    /// How many characters it takes where nothing else needs the room.
    fn wants(&self) -> usize {
        let whole = close_open_fence(&q_clean(&self.words, self.max + 1));
        whole.chars().count().min(self.max)
    }
}

/// What each of `wants` gets of `room`: a small one all it wants, and the
/// others the same share of the rest.
fn shares(wants: &[usize], mut room: usize) -> Vec<usize> {
    let mut by_size: Vec<usize> = (0..wants.len()).collect();
    by_size.sort_by_key(|i| wants[*i]);
    let mut out = vec![0; wants.len()];
    for (done, i) in by_size.into_iter().enumerate() {
        out[i] = wants[i].min(room / (wants.len() - done));
        room -= out[i];
    }
    out
}

/// The links to what the session filed, whole ones, and how many are left out.
fn links(filed: &[String]) -> String {
    let mut out = String::new();
    for (i, link) in filed.iter().enumerate() {
        let link = match i {
            0 => link.clone(),
            _ => format!(", {link}"),
        };
        if out.chars().count() + link.chars().count() > LINKS_MAX {
            return format!(
                "{out} (cut: {} more than this comment holds)",
                filed.len() - i
            );
        }
        out += &link;
    }
    out
}

impl Writer {
    /// Whether the outcome kept of `n` holds the ending of its session.
    pub(super) fn refine_ending(&self, n: u64) -> bool {
        self.outcome_has(n, "over")
    }

    /// Whether the outcome kept of `n` holds that [`Writer::refine_unread`] said
    /// its line.
    pub(super) fn unread_said(&self, n: u64) -> bool {
        self.outcome_has(n, UNREAD)
    }

    fn outcome_has(&self, n: u64, key: &str) -> bool {
        let out = read_regular(&self.st(n, ".out"), READ_BOUND).ok();
        let out = out.and_then(|(bytes, _)| serde_json::from_slice::<Value>(&bytes).ok());
        out.is_some_and(|out| out.get(key).is_some())
    }

    /// The end of the session of `n`, one of `tehas:refine` whose issue is
    /// open. False while it is not ended.
    pub(super) fn refine_post(&mut self, n: u64, log: &mut Vec<String>) -> bool {
        let left = match self.refine_left(n) {
            Ok(Some(left)) => left,
            Ok(None) => return false,
            Err(why) => {
                log.push(format!(
                    "WARN: the planning record of #{n} could not be read ({why}); the next poll tries again"
                ));
                return false;
            }
        };
        match self.digest(n) {
            Some(now) if matches!(now.state, TicketState::Closed(_)) => false,
            Some(now) => self.refine_end(n, &now, &left, log),
            None => self.refine_unread(n, log),
        }
    }

    /// The end of the session of `n` waits, for its issue could not be read:
    /// said once a session. The last turn's outcome keeps that it was said, and
    /// one that does not read is left as it is.
    pub(super) fn refine_unread(&self, n: u64, log: &mut Vec<String>) -> bool {
        let at = self.st(n, ".out");
        let mut doc = match read_regular(&at, READ_BOUND) {
            Ok((bytes, _)) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) if at.symlink_metadata().is_err() => json!({}),
            Err(_) => Value::Null,
        };
        if doc.get(UNREAD) == Some(&json!(true)) {
            return false;
        }
        log.push(format!(
            "WARN: the labels of #{n} could not be read, so its session is not ended yet"
        ));
        if doc.is_object() {
            doc[UNREAD] = json!(true);
            let doc = format!("{doc}\n");
            let _ = write_atomic(&at, doc.as_bytes(), 0o644, &Temp::Predictable);
        }
        false
    }

    /// What the session of `n` left, None where it is no session of
    /// `tehas:refine`.
    fn refine_left(&mut self, n: u64) -> Result<Option<Left>, String> {
        let show = self.calls.store(&Verb::PlanShow(Plans::Issue(n)));
        let show = show.map_err(|f| word(&f).to_string())?;
        let Some(p) = show.get("planning").filter(|p| text(p, "label") == REFINE) else {
            return Ok(None);
        };
        let out = read_regular(&self.st(n, ".out"), READ_BOUND).ok();
        let out: Value = out
            .and_then(|(bytes, _)| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let question = match p.get("comment_id") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(id)) => id.clone(),
            Some(id) => id.to_string(),
        };
        let filed = p.get("filed").and_then(Value::as_array).into_iter();
        let began = p.get("started_at").and_then(|at| {
            at.as_i64()
                .or_else(|| tehas_core::time::from_iso(at.as_str()?))
        });
        // The last paragraph of a question that offers options says how to
        // choose one, which nobody can any more.
        let asked = out.pointer("/question/question").and_then(Value::as_str);
        let asked = asked.unwrap_or_default();
        let options = out.pointer("/question/options").and_then(Value::as_array);
        let asked = match options.is_some_and(|o| !o.is_empty()) {
            true => asked.rsplit_once("\n\n").map_or("", |(points, _)| points),
            false => asked,
        };
        let update = out.get("update").filter(|u| u.is_object());
        Ok(Some(Left {
            question,
            unused: text(p, "unused_answer").to_string(),
            closes: out.get("close") == Some(&json!(true)),
            filed: (filed.flatten().filter_map(Value::as_str))
                .map(str::to_string)
                .collect(),
            began,
            text: text(&out, "text").to_string(),
            own: out.get(OWN) == Some(&json!(true)),
            asked: asked.to_string(),
            update: update.map(|u| (text(u, "title").into(), text(u, "body").into())),
            shown: out.get("start").is_none(),
            over: (out.get("over")).map(|kept| Ending::deserialize(kept).unwrap_or_default()),
        }))
    }

    /// The issue as the site has it now, None where it gave no answer.
    fn digest(&mut self, n: u64) -> Option<TicketDigest> {
        let key = super::ticket(n)?;
        let tickets = &mut self.ports.as_mut()?.tickets;
        tickets.several(std::slice::from_ref(&key)).pop()?.1.ok()
    }

    /// Ends the session of issue `n`, read as `now`, which left `left`. The comment
    /// goes first, so a poll that fails after it goes on from there and the
    /// open session holds every start until the labels are off. What a person
    /// put on after the comment stays.
    fn refine_end(
        &mut self,
        n: u64,
        now: &TicketDigest,
        left: &Left,
        log: &mut Vec<String>,
    ) -> bool {
        let on = |l: &&str| (self.mark_of)(l).is_none_or(|m| now.marks.contains(&m));
        let starts = STARTS.into_iter().filter(on).map(str::to_string);
        let mut labels: Vec<String> = starts.collect();
        let Some(mut hosts) = self.host_approvals(n, log) else {
            return false;
        };
        // The comment first: what came after it is told by when it was made.
        let mut over = left.over.clone();
        if let Some(end) = &mut over {
            if !self.ending_said(n, end, log) {
                return false;
            }
        }
        let said = over.as_ref().and_then(|end| end.said);
        let Some(waits) = self.waits_on(n, said.unwrap_or(i64::MAX), log) else {
            return false;
        };
        let Some(answer) = self.refine_answer(n, left, log) else {
            return false;
        };
        if let Some(mut end) = over {
            let Some(late) = self.ending_late(n, &mut end, &mut labels, &mut hosts, log) else {
                return false;
            };
            let mut more = Vec::from_iter(late);
            for waits in &waits {
                if !end.waits.contains(waits) {
                    end.waits.push(*waits);
                    more.push(self.waits_said(n, *waits));
                }
            }
            // Before the answer: a text of a person's could fold away what
            // stands behind it.
            let mut more = match more.is_empty() {
                true => more,
                false => vec![hold_said(more.join("\n\n"))],
            };
            if !answer.is_empty() && answer != end.answer {
                more.push(format!("This answer came while the planning session ended, and no turn used it:\n\n{answer}"));
                end.answer = answer;
            }
            if !more.is_empty() {
                end.say = Some(more.join("\n\n"));
                if !self.ending_said(n, &mut end, log) {
                    return false;
                }
            }
        } else {
            let off = named(&labels, !hosts.is_empty());
            let mut end = Ending {
                say: Some(self.refine_words(n, left, &off, &waits, &answer)),
                labels: labels.clone(),
                hosts: hosts.clone(),
                waits: waits.clone(),
                answer,
                ..Ending::default()
            };
            if !self.ending_said(n, &mut end, log) {
                return false;
            }
        }
        for at in hosts {
            if !self.restore(n, at, false, log) {
                return false;
            }
        }
        // Before the label below, on which each of them goes on.
        for waits in waits {
            if !self.waits_end(n, waits, log) {
                return false;
            }
        }
        let mut flags = vec![("--add-label", "needs-human-attention")];
        let off = labels.iter().map(String::as_str);
        flags.extend(
            off.chain([QUESTION, PLANNING])
                .map(|l| ("--remove-label", l)),
        );
        if !self.edit_labels(n, &flags, log) {
            log.push(format!(
                "WARN: could not take the planning labels off #{n}, so its session is not ended yet"
            ));
            return false;
        }
        if !self.plan_close(n, log) {
            return false;
        }
        log.push(format!(
            "planning #{n} ended: a session of {REFINE} does not go on"
        ));
        true
    }

    /// Makes the comment that `end` still has to make, if it has one. The
    /// ending is kept before each try, so no comment goes that a later poll
    /// could not know of, and it is marked as made only after. The first one is
    /// looked for on the issue before it is tried again, for its answer can be
    /// lost, and a poll can stop before it keeps the answer.
    fn ending_said(&mut self, n: u64, end: &mut Ending, log: &mut Vec<String>) -> bool {
        let Some(say) = end.say.clone() else {
            return true;
        };
        let first = end.said.is_none();
        let found = match end.tried.filter(|_| first) {
            Some(tried) => self.said_since(n, &say, tried),
            None => Some(None),
        };
        let made = match found {
            Some(Some(found)) => Some(found),
            Some(None) => {
                end.tried.get_or_insert_with(tehas_core::time::now);
                let made = match self.ending_kept(n, end) {
                    true => self.say_marked(n, &say, Vec::new(), log),
                    false => None,
                };
                made.map(|id| (id, tehas_core::time::now()))
            }
            None => None,
        };
        let Some((id, said)) = made else {
            log.push(format!(
                "WARN: the end of the planning session of #{n} could not be said; the next poll tries again"
            ));
            return false;
        };
        end.say = None;
        if first {
            end.said = Some(said);
            end.comment = Some(id).filter(|id| !id.is_empty());
        }
        let kept = self.ending_kept(n, end);
        if !kept {
            log.push(format!(
                "WARN: that the end of the planning session of #{n} was said could not be kept; the next poll says it again"
            ));
        }
        kept
    }

    /// Keeps `end` beside what the last turn left.
    fn ending_kept(&self, n: u64, end: &Ending) -> bool {
        let at = self.st(n, ".out");
        let was = read_regular(&at, READ_BOUND).ok();
        let was = was.and_then(|(bytes, _)| serde_json::from_slice(&bytes).ok());
        let mut doc = was.filter(Value::is_object).unwrap_or_else(|| json!({}));
        doc["over"] = json!(end);
        let doc = format!("{doc}\n");
        write_atomic(&at, doc.as_bytes(), 0o644, &Temp::Predictable).is_ok()
    }

    /// Leaves in `labels` and `hosts` what still has to come off issue `n` by
    /// an ending an earlier poll began. What the record shows to be newer than
    /// the comment stays on the issue: a label by the site's times of both, an
    /// approval by this host's. What is on it from before and is not named, and
    /// a label that nothing shows to be newer or older, comes off too: the
    /// words that tell so are the answer. None where the record or the comment
    /// could not be read now.
    fn ending_late(
        &mut self,
        n: u64,
        end: &mut Ending,
        labels: &mut Vec<String>,
        hosts: &mut Vec<i64>,
        log: &mut Vec<String>,
    ) -> Option<Option<String>> {
        let said = end.said.unwrap_or(i64::MAX);
        let times = match labels.is_empty() {
            true => Vec::new(),
            false => self.put_on(n, labels, log)?,
        };
        let made = match times.iter().any(Option::is_some) {
            true => self.ending_made(n, end.comment.as_deref(), labels, log)?,
            false => None,
        };
        let mut late = Vec::new();
        let mut stay = Vec::new();
        for (label, at) in std::mem::take(labels).into_iter().zip(times) {
            // Where the first comment gives no time, one put on again since the
            // second named it is newer by the site's times of both.
            let told = end.again.iter().rev().find(|(l, _)| *l == label);
            let told = told.map(|(_, at)| *at);
            let since = made.or(told.flatten());
            let newer = at.zip(since).map(|(at, since)| at > since);
            if newer == Some(true) {
                stay.push(label);
                continue;
            }
            let known = newer.is_some() && end.labels.contains(&label);
            if !known && told != Some(at) {
                late.push((label.clone(), at));
            }
            labels.push(label);
        }
        let newer = hosts.iter().any(|at| *at > said);
        hosts.retain(|at| *at <= said);
        if !stay.is_empty() || newer {
            let what = named(&stay, newer);
            log.push(format!(
                "planning #{n}: {what} came after the comment that ends its session, so it stays"
            ));
        }
        let unnamed: Vec<i64> = (hosts.iter().filter(|at| !end.hosts.contains(at)))
            .copied()
            .collect();
        if late.is_empty() && unnamed.is_empty() {
            return Some(None);
        }
        let names: Vec<String> = late.iter().map(|(l, _)| l.clone()).collect();
        let off = named(&names, !unnamed.is_empty());
        end.again.extend(late);
        end.hosts.extend(unnamed);
        Some(Some(format!("Tehas took {off} off this issue as well. It was put on before the comment on the end of the planning session was made, or the record of this issue does not show that it came later, so no cycle starts by it. To start one, {TO_START}")))
    }

    /// When the first comment of the ending of `n`, of this `id`, was made, by
    /// the site's clock. None for one that the site does not have or give, and
    /// for no id; no answer where it could not be read now. `labels` are what
    /// waits for it.
    fn ending_made(
        &mut self,
        n: u64,
        id: Option<&str>,
        labels: &[String],
        log: &mut Vec<String>,
    ) -> Option<Option<i64>> {
        let Some(id) = id.map(CommentId::new) else {
            return Some(None);
        };
        let blueprints = &mut self.ports.as_mut()?.blueprints;
        let (_, read) = blueprints.comments_by_id(std::slice::from_ref(&id)).pop()?;
        match read {
            Ok(comment) => Some(Some(comment.created.secs())),
            Err(Outcome::NotFound | Outcome::Refused(_)) => Some(None),
            Err(o) => {
                log.push(format!(
                    "WARN: the comment on the end of the planning session of #{n} could not be read ({}), so its session is not ended yet; if this stays so, take {} off the issue or delete that comment",
                    tehas_adapter_api::caller::said_briefly(&o),
                    named(labels, false)
                ));
                None
            }
        }
    }

    /// When each of `labels`, which issue `n` carries, was last put on. None
    /// for one that the record does not show; no answer where the record could
    /// not be read now.
    fn put_on(
        &mut self,
        n: u64,
        labels: &[String],
        log: &mut Vec<String>,
    ) -> Option<Vec<Option<i64>>> {
        let marks: Vec<_> = labels.iter().map(|l| (self.mark_of)(l)).collect();
        let only = [HappenedKind::Marked, HappenedKind::Unmarked];
        let key = super::ticket(n)?;
        let tickets = &mut self.ports.as_mut()?.tickets;
        let took = match tickets.history(&key, Window::Whole(ALL_MAX), Some(&only)) {
            Ok(took) => took.items,
            // A record longer than one read holds stays so.
            Err(Outcome::Unread(Unread::Cut) | Outcome::Refused(_)) => Vec::new(),
            Err(o) => {
                log.push(format!("WARN: {}", crate::read::own::marks_unread(n, &o)));
                return None;
            }
        };
        let last = |mark: &Option<tehas_ports::Mark>| {
            let mark = mark.as_ref()?;
            let newest = took.iter().rev().find(
                |e| matches!(&e.what, Happened::Marked(m) | Happened::Unmarked(m) if m == mark),
            )?;
            match newest.what {
                Happened::Marked(_) => newest.at.map(|at| at.secs()),
                _ => None,
            }
        };
        Some(marks.iter().map(last).collect())
    }

    /// When each approval of `tehas start` that waits for `n` was given. None
    /// where the store did not say.
    fn host_approvals(&mut self, n: u64, log: &mut Vec<String>) -> Option<Vec<i64>> {
        match self.calls.store(&Verb::ApprovalHosts) {
            Ok(v) => Some(
                (v.get("waiting").and_then(Value::as_array).into_iter())
                    .flatten()
                    .filter(|w| w.get("issue").and_then(Value::as_u64) == Some(n))
                    .filter_map(|w| w.get("at").and_then(Value::as_i64))
                    .collect(),
            ),
            Err(f) => {
                log.push(format!(
                    "WARN: the approvals of #{n} could not be read ({}), so its session is not ended yet",
                    word(&f)
                ));
                None
            }
        }
    }

    /// The comment: what it filed, where its draft is, what comes `off` the
    /// issue, what `waits` and does not go on, and every text of the session
    /// that is on no comment yet, with the `answer` to its question.
    fn refine_words(
        &self,
        n: u64,
        left: &Left,
        off: &str,
        waits: &[Waits],
        answer: &str,
    ) -> String {
        let unasked = left.question.is_empty();

        let mut say = format!("Tehas ended this planning session of `{REFINE}`: the label starts nothing, and this session files nothing more. {INSTEAD}");
        if !left.filed.is_empty() {
            say += &format!("\n\nFiled in this session: {}.", links(&left.filed));
            if left.closes {
                say += " This issue was to be closed with it and was not: close it by hand if nothing is left to do here.";
            }
        }
        let quote = |lead, words: &str, max, what| Quote {
            lead,
            words: words.to_string(),
            max,
            what,
        };
        let mut texts: Vec<Quote> = Vec::new();
        let mut before = String::new();
        // What the comment says where the plan is cut in it alone.
        let mut cut_here = String::new();
        if let Some((title, body)) = &left.update {
            // The text beside a chosen plan says that the issue holds it.
            // Only the issue's own older text is taken from there.
            let old = left
                .text
                .find("<details>")
                .map_or("", |at| &left.text[at..]);
            before = old.replacen(OLD_TEXT, "The text of this issue as the session read it", 1);
            // A plan that no question showed is on no comment.
            let place = if left.shown {
                "is in an earlier comment on this issue"
            } else {
                let plan = format!("### {title}\n\n{body}");
                texts.push(quote("", &plan, TURN_TEXT_MAX, "the plan"));
                "follows"
            };
            say += &format!("\n\n\"Update this issue\" was chosen for the plan it drafted. It is not certain that this was carried out, and Tehas does not do it any more: a person should look whether this issue holds the plan. The plan {place}. To use it, copy it into this issue or into a new one.");
        } else {
            let turn = match unasked {
                true => left.text.as_str(),
                false => "",
            };
            if !turn.is_empty() {
                let lead = match left.own {
                    true => "",
                    false => "The last words of the session:\n\n",
                };
                texts.push(quote(lead, turn, TURN_TEXT_MAX, "the text"));
            }
            if left.filed.is_empty() {
                if let Some(draft) = self.refine_draft(n, left.began, turn) {
                    say += &draft.says;
                    cut_here = draft.cut_here;
                    if let Some(plan) = draft.plan {
                        texts.push(quote("", &plan, TURN_TEXT_MAX, "the plan"));
                    }
                }
            }
        }
        // The plan is in the last of these, or in none.
        let plan = texts.len().checked_sub(1);
        if unasked {
            let lead = "It asked this as well, and an answer to it is not read any more:\n\n";
            texts.push(quote(lead, &left.asked, QUESTION_MAX, "the question"));
        }
        let lead = "The last answer it was given, which no finished turn used:\n\n";
        texts.push(quote(lead, answer, ANSWER_MAX, "the answer"));
        let lead = "The last answer whose turn did not finish:\n\n";
        texts.push(quote(lead, &left.unused, ANSWER_MAX, "the earlier answer"));
        let mut off = match off {
            "" => String::new(),
            _ => {
                let first = match left.update {
                    Some(_) => "To start one, see that this issue holds the text you want; then",
                    None => "To start one,",
                };
                format!("\n\nTehas took {off} off this issue, so no cycle starts by the end of this session. {first} {TO_START}")
            }
        };

        for waits in waits {
            off += "\n\n";
            off += &self.waits_said(n, *waits);
        }
        let off = hold_said(off);

        // The sentences are never cut: the texts share the room they leave.
        let wants: Vec<usize> = texts.iter().map(Quote::wants).collect();
        let leads = texts.iter().map(|t| 2 + t.lead.chars().count());
        let fixed: usize = [&say, &cut_here, &off]
            .into_iter()
            .map(|t| t.chars().count())
            .chain(leads)
            .sum();
        let gets = shares(&wants, SAY_MAX.saturating_sub(fixed));
        if plan.is_some_and(|i| gets[i] < wants[i]) {
            say += &cut_here;
        }
        say += &off;
        for (t, max) in texts.iter().zip(gets).filter(|(_, max)| *max > 0) {
            say += &format!("\n\n{}{}", t.lead, quoted(&t.words, max, t.what));
        }
        let room = SAY_MAX.saturating_sub(say.chars().count() + 2);
        if !before.is_empty() && room > 1_000 {
            let whole = q_clean(&before, room + 1);
            let end = "\n\n</details>\n\n(cut: the older text is longer than this comment holds)";
            say += "\n\n";
            say += &match whole.chars().count() > room {
                true => q_clean(&before, room - end.chars().count()) + end,
                false => whole,
            };
        }
        say
    }

    /// The answer on record to the question that waits, "" for none. None
    /// where the store did not say.
    fn refine_answer(&mut self, n: u64, left: &Left, log: &mut Vec<String>) -> Option<String> {
        if left.question.is_empty() {
            return Some(String::new());
        }
        let known = Verb::QuestionKnown {
            issue: n,
            id: left.question.clone(),
        };
        match self.calls.store(&known) {
            Ok(v) => {
                let answer = v.pointer("/answer/text").and_then(Value::as_str);
                Some(quoted(answer.unwrap_or_default(), ANSWER_MAX, "the answer"))
            }
            Err(f) => {
                log.push(format!(
                    "WARN: the answer to the question of #{n} could not be read ({}), so its session is not ended yet",
                    word(&f)
                ));
                None
            }
        }
    }

    /// Where the plan is that the session of `n` drafted last, None where it
    /// drafted none. `turn` is the last turn's text where it is on no comment, and
    /// `began` when that turn did.
    fn refine_draft(&self, n: u64, began: Option<i64>, turn: &str) -> Option<Draft> {
        let keep = self.keep(n);
        let draft = std::fs::read_to_string(keep.join("draft.json")).ok()?;
        let draft: Value = serde_json::from_str(&draft).unwrap_or(Value::Null);
        let (title, spec) = (text(&draft, "title"), text(&draft, "spec"));
        let drafted = !spec.is_empty() && turn.ends_with(&clip_plan(spec));
        // A turn can fail after its plan was kept: nobody was shown that one.
        let kept = std::fs::metadata(keep.join("draft.json")).and_then(|m| m.modified());
        let kept = kept.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        let unshown = !drafted
            && !turn.is_empty()
            && !spec.is_empty()
            && matches!((kept, began), (Some(k), Some(b)) if k.as_secs() as i64 >= b);
        let mut says = String::from("\n\nThe plan it drafted ");
        says += match drafted || unshown {
            true => "follows and was not filed.",
            false => "is in an earlier comment on this issue and was not filed.",
        };
        says += " To use it, copy it into a new issue or into this one.";
        if keep.join("filing").is_file() {
            says += " A try to file it got no answer from the site, so look for an issue with its title first.";
        }
        let answer = self.runner_answer(n, title);
        let long = |t: &str| t.chars().count() > TURN_TEXT_MAX;
        let shown = match &answer {
            _ if drafted => long(turn),
            Some((_, said)) => long(&format!("{said}\n\n### {title}\n\n{spec}")),
            None => false,
        };
        let whole = answer.map_or(String::new(), |(file, _)| {
            format!(
                " The whole of it is in the runner's answer, `~/tehas/logs/{file}` on `{}`.",
                self.host.name
            )
        });
        let mut cut_here = String::new();
        if shown || spec.chars().count() > CLIP {
            says += " It is longer than a comment holds, so its end is cut there.";
            says += &whole;
        } else if drafted || unshown {
            cut_here = format!(" Its end is cut in this comment.{whole}");
        }
        let plan = unshown.then(|| format!("### {title}\n\n{}", clip_plan(spec)));
        Some(Draft {
            says,
            cut_here,
            plan,
        })
    }

    /// The name of the newest file in `logs` that holds a runner's answer on
    /// `n` with a plan of `title`, and that answer's text.
    fn runner_answer(&self, n: u64, title: &str) -> Option<(String, String)> {
        let logs = self.home.join("logs");
        let names = std::fs::read_dir(&logs).ok()?.flatten();
        let mut names: Vec<String> = names
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|f| f.starts_with(&format!("plan-{n}-")) && f.ends_with(".json"))
            .collect();
        names.sort_unstable();
        names.into_iter().rev().find_map(|f| {
            let (bytes, _) = read_regular(&logs.join(&f), READ_BOUND).ok()?;
            let all = String::from_utf8_lossy(&bytes);
            let mut docs = serde_json::Deserializer::from_str(&all).into_iter::<Value>();
            let d = docs.find_map(|d| d.ok().filter(Value::is_object))?;
            let its = !text(&d, "spec").is_empty() && text_of(d.get("title")) == title;
            its.then(|| (f, text_of(d.get("text"))))
        })
    }
}

/// The summary [`tehas_core::plan::made`] puts over the text a plan replaces.
const OLD_TEXT: &str = "The text it replaced";

/// What the comment says of a draft.
struct Draft {
    says: String,
    /// What it says too where the plan is cut for the texts beside it, "" for
    /// a plan that is not in this comment or is cut anyway.
    cut_here: String,
    /// The draft where the turn's own text does not hold it.
    plan: Option<String>,
}
