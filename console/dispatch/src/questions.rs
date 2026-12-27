//! The bot's questions on an issue and the answers it takes.

use crate::snapshot::{Account, Comment, Comments, Given};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::OnceLock;
use tehas_ports::Revision;

/// The newest question of the bot among the comments (the one
/// with id `id` when it is given), what was ticked in it and the replies
/// after it. None when the comments cannot be read.
///
/// A marker proves nothing unless the bot wrote the comment: anyone can paste
/// one on a public issue. An agent in a container posts as the bot too, so a
/// caller that starts work names the comment the host has on record. Without
/// an id it is the newest comment of the bot with a marker: good enough to
/// tell a person something, never to start work. The marker's issue number
/// is reported for the caller to compare.
///
/// A tick the millwright saved has the status "millwright", or "held" when anyone but
/// the bot and the millwright edited the question too, or the edits read are not
/// all of them: GitHub names who saved a comment, not who ticked which box,
/// so the tick may be a person's. It is "unread" when the question's edit
/// history could not be read this poll: the rules wait for the next poll
/// without acting. The millwright's newest reply, edited by nobody
/// else, is millwright_reply, and only a comment whose first line is
/// <!-- tehas:millwright issue=<n> action=answer --> is a reply: the millwright is
/// the bot, so every note the host writes is the millwright's comment too, and none
/// starts with that line. Its text leaves the marker out; a reply with nothing
/// after the marker is none. Whether either counts is the caller's to decide.
///
/// The bot is the account with `bot_id`, its user id on record, when one is:
/// an id survives a rename of the app and the vouch of an unrecorded login,
/// a login neither. With no id on record it is the login `bot`. When the
/// comment `id` is there but another account wrote it, the answer is
/// `{"asked": false, "written_by": <login>}`.
pub fn answer(
    comments: &Value,
    bot: &str,
    bot_id: Option<u64>,
    allowed: &[String],
    id: &str,
    millwright: &str,
) -> Option<Value> {
    let c = Comments::parse(comments);
    let a = answer_of(c.or_none()?, bot, bot_id, allowed, id, millwright)?;
    let q = match a {
        Answer::NotAsked {
            written_by: Some(by),
        } => return Some(json!({"asked": false, "written_by": by})),
        Answer::NotAsked { written_by: None } => return Some(json!({"asked": false})),
        Answer::Asked(q) => q,
    };
    // jq's tonumber: digits too many for an integer are a float, never an
    // error.
    let num = |d: &str| -> Value {
        d.parse::<u64>()
            .map(Value::from)
            .unwrap_or_else(|_| json!(d.parse::<f64>().unwrap_or(f64::MAX)))
    };
    let t = &q.tick;
    let tick = match t.status {
        Status::None => json!({"status": "none"}),
        Status::One | Status::Unoffered => {
            json!({"status": t.status.word(), "by": t.by, "index": t.index, "at": t.at})
        }
    };
    let mut out = json!({
        "asked": true, "comment": Given::json(q.comment.as_ref()),
        "asked_at": q.asked_at,
        "body": q.body, "kind": q.kind, "issue": num(&q.issue),
        "turn": num(&q.turn),
        "boxes": q.boxes, "labels": q.labels, "tick": tick,
        "reply": q.reply.map(|r| json!({"by": r.by, "text": Given::json(r.text.as_ref()),
            "at": Given::json(r.at.as_ref()), "id": Given::json(r.id.as_ref())})),
    });
    if !millwright.is_empty() {
        out["millwright_reply"] = match q.millwright_reply {
            None => Value::Null,
            Some(f) => json!({"by": f.by, "text": f.text, "at": Given::json(f.at.as_ref()),
                "id": Given::json(f.id.as_ref()), "marked": true}),
        };
    }
    Some(out)
}

/// What `answer` reads of the comments.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// No question of the bot's is there; `written_by` names who wrote the
    /// comment with the id asked for, when another account did.
    NotAsked {
        written_by: Option<String>,
    },
    Asked(Box<Asked>),
}

/// The bot's question and what was answered to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    /// The question's databaseId as GitHub gave it.
    pub comment: Option<Given>,
    /// createdAt, empty when it is not text.
    pub asked_at: String,
    pub body: String,
    /// The question comment's revision as the code host's edit of a comment
    /// compares it: the sum of `body` as read, markers in.
    pub revision: Revision,
    pub kind: String,
    /// The marker's issue and turn, as digits.
    pub issue: String,
    pub turn: String,
    pub boxes: usize,
    /// The label of each box.
    pub labels: Vec<String>,
    pub tick: Tick,
    pub reply: Option<Reply>,
    /// None also when no millwright was named.
    pub millwright_reply: Option<MillwrightReply>,
    /// Who pressed Hold last in industry's workshop since the question, and
    /// when, empty when that is not text.
    pub held: Option<(String, String)>,
    /// When the newest reply was written that would decide the question and may
    /// be a listed person's (`Account::unsettled`), where none that counts is
    /// newer. No older answer acts then: it may have been taken back.
    pub in_doubt: Option<String>,
}

/// What a press of Hold does to the choice made of a question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// This account pressed it after the choice, which ended with it.
    Ended(String),
    /// Whether this account pressed it before or after is not known: the two
    /// share a second, or a time is missing.
    Unknown(String),
}

impl Asked {
    /// What the last press of Hold does to the choice, None when it does
    /// nothing: whoever chose after it knew of it.
    pub fn pressed(&self) -> Option<Pressed> {
        let (by, at) = self.held.as_ref()?;
        let secs = tehas_core::time::from_iso;
        match (secs(at), secs(&self.tick.at)) {
            (Some(hold), Some(chosen)) if hold < chosen => None,
            (Some(hold), Some(chosen)) if hold > chosen => Some(Pressed::Ended(by.clone())),
            _ => Some(Pressed::Unknown(by.clone())),
        }
    }

    /// The marker's issue as a number, None when it is too big for one.
    pub fn issue_number(&self) -> Option<u64> {
        self.issue.parse().ok()
    }

    /// The label of the choice made, when one was.
    pub fn ticked_label(&self) -> Option<&str> {
        self.labels.get(self.tick.index?).map(String::as_str)
    }
}

/// The choice made of the question: its index among the choices, who made
/// it and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    pub status: Status,
    /// Who chose, empty for none.
    pub by: String,
    /// The choice, counted from the top, for One.
    pub index: Option<usize>,
    /// When it was chosen, for One; empty otherwise.
    pub at: String,
    /// The tick is an answer of `tehas answer`, written in by
    /// `answer::overlay`.
    pub answered: bool,
}

impl Tick {
    /// No box ticked.
    pub fn none() -> Tick {
        Tick {
            status: Status::None,
            by: String::new(),
            index: None,
            at: String::new(),
            answered: false,
        }
    }
}

/// Whether a choice was made: by a reply that names one of the question's
/// choices, or by an answer of `tehas answer` (`answer::overlay`). A box
/// ticked in a comment is no choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    None,
    One,
    /// A stop's newest choosing reply names a choice its question does not
    /// offer: it is declined, and acts on nothing.
    Unoffered,
}

impl Status {
    /// The status as the answer writes it.
    pub fn word(self) -> &'static str {
        match self {
            Status::None => "none",
            Status::One => "one",
            Status::Unoffered => "unoffered",
        }
    }
}

/// The newest reply of an allowed account, its values as GitHub gave them.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub by: String,
    pub text: Option<Given>,
    pub at: Option<Given>,
    pub id: Option<Given>,
}

/// The first line of a reply the millwright writes to a question of `issue`.
pub fn answer_mark(issue: impl std::fmt::Display) -> String {
    format!("<!-- tehas:millwright issue={issue} action=answer -->")
}

/// The millwright's marked reply: its text leaves the marker out.
#[derive(Clone, Debug, PartialEq)]
pub struct MillwrightReply {
    pub by: String,
    pub text: String,
    pub at: Option<Given>,
    pub id: Option<Given>,
}

/// `answer` of comments already read.
pub fn answer_of(
    c: &[Comment],
    bot: &str,
    bot_id: Option<u64>,
    allowed: &[String],
    id: &str,
    millwright: &str,
) -> Option<Answer> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"<!-- tehas:question kind=(?<kind>[a-z]+) issue=(?<issue>[0-9]+) turn=(?<turn>[0-9]+) -->").unwrap()
    });
    let bot = bot.strip_suffix("[bot]").unwrap_or(bot);
    let people = allowed;
    let listed = |l: &str| on_list(people, l);
    let bots = |a: &Account| bots(a, bot, bot_id);
    let mut q = None;
    let mut stranger = None;
    for (k, x) in c.iter().enumerate() {
        if !bots(&x.author) {
            if !id.is_empty()
                && x.id.as_ref().and_then(Given::number).map(|d| d.to_string())
                    == Some(id.to_string())
            {
                stranger = Some(x.author.claimed().to_string());
            }
            continue;
        }
        // A bot comment with no text is an answer jq cannot read.
        let body = x.body_text()?;
        let did = Given::said(x.id.as_ref());
        if re.is_match(body) && (id.is_empty() || did == id) {
            q = Some(k);
        }
    }
    let Some(k) = q else {
        return Some(Answer::NotAsked {
            written_by: stranger,
        });
    };
    let qv = &c[k];
    let body = qv.body_text().unwrap_or("");
    let m = re.captures(body)?;
    // A comment of before 2.0 lists its choices as boxes, one now as plain
    // lines (`listed`). Either names the choices an answer may pick by its
    // label. Whether a box is ticked is not read: a tick is no answer. Lines
    // are read as `lines` reads them, so a body GitHub's web editor saved with
    // CRLF reads as one saved with LF.
    let box_lines: Vec<&str> = body
        .lines()
        .filter(|l| l.starts_with("- [") && matches!(l.get(3..6), Some(" ] " | "x] " | "X] ")))
        .collect();
    let labels: Vec<String> = if box_lines.is_empty() {
        tehas_core::question::listed(body).unwrap_or_default()
    } else {
        box_lines
            .iter()
            .map(|l| l.get(6..).unwrap_or("").to_string())
            .collect()
    };
    let after = &c[k + 1..];
    // A press in industry's workshop writes a comment of the person's: it is
    // no answer, and the question goes on waiting.
    let pressed = |x: &Comment| {
        let press = |b| tehas_core::issue_hold::is_press(&x.author.login, b);
        x.body_text().is_some_and(press)
    };
    let theirs = |x: &Comment| {
        let e = x.editor_login();
        listed(&x.author.login) && (e.is_empty() || listed(e))
    };
    // A hold is as strong from an account whose id does not fit: it starts
    // nothing, and a person who meant to hold the issue is obeyed.
    let claimed = |x: &Comment| {
        let e = x.editor.as_ref().map_or("", Account::claimed);
        listed(x.author.claimed()) && (e.is_empty() || listed(e))
    };
    let allowed = |x: &Comment| theirs(x) && !pressed(x);
    // A press of Hold ends a choice made before it, too (`Asked::pressed`).
    let held = after
        .iter()
        .rfind(|x| {
            claimed(x)
                && x.body_text()
                    .is_some_and(tehas_core::issue_hold::opens_hold)
        })
        .map(|x| {
            let at = x.created_text().unwrap_or("").to_string();
            (x.author.claimed().to_string(), at)
        });
    let reply_at = after.iter().rposition(allowed);
    let reply = reply_at.map(|i| &after[i]);
    let kind = &m["kind"];
    let chose = |i: usize, index: usize| Tick {
        status: Status::One,
        by: after[i].author.login.clone(),
        index: Some(index),
        at: after[i].created_text().unwrap_or("").to_string(),
        answered: false,
    };
    // A reply that names one of the choices makes that choice. A planning
    // question's is its newest reply: other words are the answer as they
    // are. A park's is its newest reply that names a choice, so a later
    // comment in other words takes nothing away; and once this rule's own
    // note declined it, it is read no more, so the note is said once. No
    // other comment of the bot's takes it away.
    let mark = declined_marker(&Given::said(qv.id.as_ref()));
    let declined = |i: usize| {
        after[i + 1..]
            .iter()
            .any(|x| bots(&x.author) && x.body_text().is_some_and(|b| b.contains(&mark)))
    };
    let named = after
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, x)| allowed(x))
        .find_map(|(i, r)| Some((i, park_named(r.body_text()?, &labels)?)));
    let chosen = if kind == "park" {
        named
            .filter(|(i, _)| !declined(*i))
            .map(|(i, named)| match named {
                Some(index) => chose(i, index),
                // The newest choice names one not offered: the older replies
                // do not act in its place.
                None => Tick {
                    status: Status::Unoffered,
                    index: None,
                    ..chose(i, 0)
                },
            })
    } else {
        reply_at.and_then(|i| {
            let text = after[i].body_text()?;
            choice_of(text, kind, &labels).map(|index| chose(i, index))
        })
    };
    // The newest word decides, so one that may be a listed person's leaves no
    // older one to decide in its place.
    let doubted_at = after.iter().rposition(|x| {
        let decides = || {
            x.body_text()
                .is_some_and(|b| park_named(b, &labels).is_some())
        };
        unsettled(x, people) && (kind != "park" || decides())
    });
    let counted_at = match kind {
        "park" => named.as_ref().map(|(i, _)| *i),
        _ => reply_at,
    };
    let in_doubt = doubted_at.filter(|i| counted_at.is_none_or(|c| *i > c));
    let (chosen, reply) = match in_doubt {
        None => (chosen, reply),
        Some(_) => (None, None),
    };
    let reply = if chosen.is_some() || kind == "park" {
        None
    } else {
        reply
    };
    let tick = chosen.unwrap_or_else(Tick::none);
    let issue = &m["issue"];
    // A person's reply goes before the millwright's, so one in doubt does too.
    let millwright_reply = if millwright.is_empty() || in_doubt.is_some() {
        None
    } else {
        // A person may have the app's bare name, so the kind says who it is.
        let its = |l: &str, a: &Account| l.eq_ignore_ascii_case(millwright) && a.app != Some(false);
        let mills = |a: &Account| its(&a.login, a);
        let may_be = |a: &Account| mills(a) || (a.unsettled() && its(a.claimed(), a));
        // The newest that is its own, or may be: one in doubt leaves no older
        // one to act.
        after
            .iter()
            .rfind(|x| {
                may_be(&x.author)
                    && x.editor.as_ref().is_none_or(may_be)
                    && marked(x.body_text().unwrap_or(""), issue)
            })
            .filter(|x| mills(&x.author) && x.editor.as_ref().is_none_or(mills))
            .and_then(|f| {
                let b = f.body_text().unwrap_or("");
                let text = b.split_once('\n').map_or("", |(_, rest)| rest);
                (!text.trim().is_empty()).then(|| MillwrightReply {
                    by: f.author.login.clone(),
                    text: text.to_string(),
                    at: f.created_at.clone(),
                    id: f.id.clone(),
                })
            })
    };
    Some(Answer::Asked(Box::new(Asked {
        comment: qv.id.clone(),
        asked_at: qv.created_text().unwrap_or("").to_string(),
        body: body.to_string(),
        revision: Revision::new(crate::text::body_sum(body)),
        kind: m["kind"].to_string(),
        issue: issue.to_string(),
        turn: m["turn"].to_string(),
        boxes: labels.len(),
        labels,
        tick,
        reply: reply.map(|r| Reply {
            by: r.author.login.clone(),
            text: r.body.clone(),
            at: r.created_at.clone(),
            id: r.id.clone(),
        }),
        millwright_reply,
        held,
        in_doubt: in_doubt.map(|i| after[i].created_text().unwrap_or("").to_string()),
    })))
}

/// Whether a list of logins holds `login`, in any ASCII case.
pub(crate) fn on_list(allowed: &[String], login: &str) -> bool {
    allowed.iter().any(|a| a.eq_ignore_ascii_case(login))
}

/// Whether a comment is a reply that may be a listed person's: its writer and
/// its editor each count or may, and one of them is not settled. A press in
/// the workshop is no reply.
fn unsettled(x: &Comment, allowed: &[String]) -> bool {
    let may = |a: &Account| match a.doubt {
        None => on_list(allowed, &a.login),
        Some(d) => d.unsettled() && on_list(allowed, a.claimed()),
    };
    let press = |b: &str| tehas_core::issue_hold::is_press(x.author.claimed(), b);
    may(&x.author)
        && x.editor.as_ref().is_none_or(may)
        && (x.author.unsettled() || x.editor.as_ref().is_some_and(Account::unsettled))
        && x.body_text().is_none_or(|b| !press(b))
}

/// Whether `a` is the bot: by its user id, or, with none on record, by its
/// login where the site does not say that a person has it.
fn bots(a: &Account, bot: &str, bot_id: Option<u64>) -> bool {
    match bot_id {
        Some(i) => a.id == Some(i),
        None => a.claimed().eq_ignore_ascii_case(bot) && a.app != Some(false),
    }
}

/// Whether `body` starts with the mark of the millwright's answer on `issue`.
fn marked(body: &str, issue: &str) -> bool {
    let first = body.split('\n').next().unwrap_or("");
    first.strip_suffix('\r').unwrap_or(first) == answer_mark(issue)
}

/// The accounts whose replies to the question of `ans` would have answered it
/// and do not count, the newest of each once: a doubted writer, or a doubted
/// editor of a counted writer's reply. Each with whether it is its own doubt
/// that keeps the older answers from acting; that one stands first.
pub fn doubted<'c>(
    c: &'c [Comment],
    ans: &Asked,
    bot: &str,
    bot_id: Option<u64>,
    allowed: &[String],
    millwright: &str,
) -> Vec<(&'c Account, bool)> {
    let bot = bot.strip_suffix("[bot]").unwrap_or(bot);
    let after = c.iter().skip_while(|x| x.id != ans.comment).skip(1);
    let mut out: Vec<(&Account, bool)> = Vec::new();
    for x in after.filter(|x| !bots(&x.author, bot, bot_id)) {
        let doubted = [Some(&x.author), x.editor.as_ref()];
        let Some(who) = doubted.into_iter().flatten().find(|a| a.doubt.is_some()) else {
            continue;
        };
        let body = x.body_text().unwrap_or("");
        let by = x.author.claimed();
        let answers = match ans.kind.as_str() {
            "park" => park_named(body, &ans.labels).is_some(),
            _ => !tehas_core::issue_hold::is_press(by, body),
        };
        let theirs = on_list(allowed, by) && answers;
        let mills = !millwright.is_empty()
            && by.eq_ignore_ascii_case(millwright)
            && marked(body, &ans.issue);
        if theirs || mills {
            let holds = ans.in_doubt.is_some()
                && ans.in_doubt.as_deref() == x.created_text()
                && unsettled(x, allowed);
            let held = out.iter().any(|(a, held)| *a == who && *held);
            out.retain(|(a, _)| *a != who);
            out.push((who, holds || held));
        }
    }
    out.sort_by_key(|(_, holds)| !holds);
    out
}

/// The index of the choice a reply names: a planning option by its number
/// (or `option:<k>`), a park's choice by its word, or either by its label,
/// the case and a closing full stop aside. None for a reply in other words.
/// The choice a reply's text names among `labels`, for a question of `kind`.
pub fn choice_of(text: &str, kind: &str, labels: &[String]) -> Option<usize> {
    let lower = tehas_core::question::reply_word(text);
    if kind == "plan" {
        // The end of the session is named by `end` or by its words. It is
        // the last line unless an answer stands after it: the answer that
        // files and closes, listed behind the end so a person who knows the
        // end's number cannot file and close by it. With it, a bare number
        // reaches every listed line; without it, a number names an option of
        // the question's own only, and a question with none takes it as words.
        let after = labels
            .last()
            .is_some_and(|l| tehas_core::plan::after_end(l));
        let end = labels.len().checked_sub(if after { 2 } else { 1 })?;
        if lower == "end" || lower == labels[end].to_lowercase() {
            return Some(end);
        }
        if let Some(k) = lower.strip_prefix("option:") {
            let k: usize = k.trim().parse().ok()?;
            return (1..=labels.len()).contains(&k).then(|| k - 1);
        }
        if let Ok(k) = lower.parse::<usize>() {
            let last = if after { labels.len() } else { end };
            return (1..=last).contains(&k).then(|| k - 1);
        }
        return labels
            .iter()
            .enumerate()
            .position(|(i, l)| i != end && l.to_lowercase() == lower);
    }
    if let Some(i) = labels.iter().position(|l| l.to_lowercase() == lower) {
        return Some(i);
    }
    // A park's choice by its word, among the labels of either shape.
    use tehas_core::question::{retry_of, Choice, BOX_PARKED};
    let c = Choice::of(&lower)?;
    labels.iter().position(|l| match c {
        Choice::Retry => retry_of(l) == Some(true),
        Choice::RetryText => retry_of(l) == Some(false),
        Choice::Park => l == BOX_PARKED,
        _ => false,
    })
}

/// What a stop's reply names: Some(Some(index)) a choice its question
/// offers, Some(None) a stop's choice it does not offer, None no choice.
fn park_named(text: &str, labels: &[String]) -> Option<Option<usize>> {
    if let Some(i) = choice_of(text, "park", labels) {
        return Some(Some(i));
    }
    use tehas_core::question::{park_label, Choice, CHOICES};
    let lower = tehas_core::question::reply_word(text);
    let named = Choice::of(&lower).is_some()
        || CHOICES
            .iter()
            .any(|c| !park_label(*c).is_empty() && park_label(*c).to_lowercase() == lower);
    named.then_some(None)
}

/// The marker of the note that declines a reply's choice to the question
/// `question`: a reply the note follows is read no more.
pub fn declined_marker(question: &str) -> String {
    format!("<!-- tehas:declined question={question} -->")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::question::{q_render, Kind, BOX_ALONE, BOX_COMMENTS, BOX_END, BOX_PARKED};

    fn nodes(list: Value) -> Value {
        json!({"data": {"repository": {"issue": {"comments": {"nodes": list}}}}})
    }

    /// With no user id of the bot on record its login decides, and a person of
    /// the app's bare name is still not it: what that person writes is no
    /// question of the factory's.
    #[test]
    fn a_person_named_as_the_bot_asks_no_question_where_no_id_is_recorded() {
        let text = q_render(Kind::Park, 7, 1, &json!({"text": "Which?"}), "");
        for (app, asked) in [
            (json!(true), true),
            (Value::Null, true),
            (json!(false), false),
        ] {
            let page = nodes(json!([{"databaseId": 5, "body": text,
                "author": {"login": "tehas-bot", "databaseId": 990001, "app": app}}]));
            let c = Comments::parse(&page);
            let c = c.or_none().unwrap();
            let got = answer_of(c, "tehas-bot[bot]", None, &["alice".into()], "5", "");
            let got = got.unwrap();
            assert_eq!(matches!(got, Answer::Asked(_)), asked, "{app}: {got:?}");
        }
    }

    /// The millwright's mark counts from its app: not from a person of the
    /// app's bare name, even one whose own login and id are on record.
    #[test]
    fn a_person_named_as_the_millwright_s_app_writes_no_answer_of_the_millwrights() {
        let text = q_render(Kind::Plan, 7, 1, &json!({"text": "Which?"}), "");
        let marked = format!("{}\nAdopt all.", answer_mark(7));
        for (app, counts) in [
            (json!(true), true),
            (Value::Null, true),
            (json!(false), false),
        ] {
            let page = nodes(json!([
                {"databaseId": 5, "body": text, "author": {"login": "tehas-bot", "databaseId": 932}},
                {"databaseId": 6, "body": marked, "author": {"login": "mill", "app": app}},
            ]));
            let c = Comments::parse(&page);
            let c = c.or_none().unwrap();
            let got = answer_of(
                c,
                "tehas-bot[bot]",
                Some(932),
                &["mill".into()],
                "5",
                "mill",
            );
            let Some(Answer::Asked(asked)) = got else {
                panic!("{app}: no question");
            };
            assert_eq!(asked.millwright_reply.is_some(), counts, "{app}: {asked:?}");
        }
    }

    /// The millwright's newest marked reply decides, also one with no user id:
    /// no older one acts then. A person's reply goes before both, so one that
    /// may be a listed person's leaves none of the millwright's to act.
    #[test]
    fn a_reply_in_doubt_leaves_no_older_one_of_the_millwright_to_act() {
        let text = q_render(Kind::Plan, 7, 1, &json!({"text": "Which?"}), "");
        let marked = format!("{}\nAdopt all.", answer_mark(7));
        let named = |login: &str, doubt: &str| json!({"login": format!("{login}#"), "claims": login, "doubt": doubt});
        let mill = json!({"login": "mill", "app": true});
        for (author, body, acts) in [
            (mill.clone(), &marked, true),
            (named("mill", "no-id"), &marked, false),
            (named("mill", "unrecorded"), &marked, false),
            (named("mill", "other-id"), &marked, true),
            (named("alice", "no-id"), &"end".to_string(), false),
            (named("alice", "unreadable"), &"end".to_string(), false),
            (named("alice", "other-id"), &"end".to_string(), true),
            (named("mallory", "no-id"), &"end".to_string(), true),
        ] {
            let page = nodes(json!([
                {"databaseId": 5, "body": text, "author": {"login": "tehas-bot", "databaseId": 932}},
                {"databaseId": 6, "body": marked, "author": mill},
                {"databaseId": 7, "body": body, "author": author},
            ]));
            let c = Comments::parse(&page);
            let c = c.or_none().unwrap();
            let got = answer_of(
                c,
                "tehas-bot[bot]",
                Some(932),
                &["alice".into()],
                "5",
                "mill",
            );
            let Some(Answer::Asked(asked)) = got else {
                panic!("{author}: no question");
            };
            assert_eq!(
                asked.millwright_reply.is_some(),
                acts,
                "{author}: {asked:?}"
            );
        }
    }

    /// A press of Hold or Release in the workshop is a comment of the person's
    /// and no reply, so one that may be a listed person's puts no answer in
    /// doubt. Words of theirs do.
    #[test]
    fn a_press_in_the_workshop_is_no_reply_in_doubt() {
        let text = q_render(Kind::Plan, 7, 1, &json!({"text": "Which?"}), "");
        let bob = json!({"login": "bob#", "claims": "bob", "doubt": "no-id"});
        for (body, doubts) in [
            ("end", true),
            ("alice released the hold.", true),
            ("bob released the hold.", false),
            ("bob moved this to the top of the queue.", false),
            ("<!-- industry:hold by=bob -->\nHeld by bob.", false),
        ] {
            let page = nodes(json!([
                {"databaseId": 5, "body": text, "author": {"login": "tehas-bot", "databaseId": 932}},
                {"databaseId": 6, "body": "Adopt all.", "author": {"login": "alice", "databaseId": 1}},
                {"databaseId": 7, "body": body, "author": bob},
            ]));
            let c = Comments::parse(&page);
            let c = c.or_none().unwrap();
            let listed = ["alice".to_string(), "bob".to_string()];
            let got = answer_of(c, "tehas-bot[bot]", Some(932), &listed, "5", "");
            let Some(Answer::Asked(asked)) = got else {
                panic!("{body}: no question");
            };
            assert_eq!(asked.in_doubt.is_some(), doubts, "{body}: {asked:?}");
            assert_eq!(asked.reply.is_none(), doubts, "{body}: {asked:?}");
        }
    }

    /// Whatever reply starts a cycle on a park's question asks a retry of
    /// forge.sock's supervisor, which refuses it from a session on a
    /// person's own login (tehas_core::asks), and no other reply does. A
    /// number chooses nothing there.
    #[test]
    fn every_reply_that_retries_a_park_asks_a_retry() {
        use tehas_core::asks::{of_comment, Asks};
        use tehas_core::question::{park_label, retry_of, CHOICES, RETRY_LABELS};
        let mut said: Vec<String> = RETRY_LABELS.map(String::from).to_vec();
        for c in CHOICES {
            said.push(c.word().to_string());
            said.push(park_label(c).to_string());
        }
        for n in 0..=20 {
            said.push(n.to_string());
            said.push(format!("option:{n}"));
        }
        let mut lists: Vec<Vec<String>> = vec![
            vec![BOX_COMMENTS.into(), BOX_ALONE.into(), BOX_PARKED.into()],
            vec![BOX_ALONE.into(), BOX_PARKED.into()],
            vec![BOX_PARKED.into()],
        ];
        lists.push(RETRY_LABELS.map(String::from).to_vec());
        let mut retried = 0;
        for word in &said {
            for text in [
                word.clone(),
                word.to_uppercase(),
                format!(" \n{word}. \n"),
                format!("{word}..."),
                format!("> {word}"),
                format!("{word} please"),
            ] {
                for labels in &lists {
                    let chosen = choice_of(&text, "park", labels);
                    let starts = chosen.is_some_and(|i| retry_of(&labels[i]).is_some());
                    if starts {
                        retried += 1;
                        assert_eq!(of_comment(&text), Some(Asks::Retry), "{text:?}");
                    }
                    if word.ends_with(|c: char| c.is_ascii_digit()) {
                        assert_eq!(chosen, None, "a number chose: {text:?}");
                    }
                }
            }
        }
        assert!(retried > 20, "only {retried} replies retried");
    }

    const BOT: &str = "tehas-bot";
    const MILLWRIGHT: &str = "tehas-millwright";
    const MARK: &str = "<!-- tehas:millwright issue=7 action=answer -->";
    const BODY: &str = "Adopt?\n\n- [ ] Adopt all\n  Apply all five\n- [ ] Change some\n- [ ] End this planning session\n\nTick one box, or reply in a comment. Only an answer from an account that may authorise work counts.\n\n<!-- tehas:question kind=plan issue=7 turn=2 -->";
    const TURN_3: &str =
        "Which branch?\n\n- [ ] End this planning session\n\n<!-- tehas:question kind=plan issue=7 turn=3 -->";

    fn people() -> Vec<String> {
        vec!["alice".into(), "bob".into()]
    }

    /// The issue's comments: a stranger's comment that copies the marker, the
    /// bot's question, then whatever came later.
    fn asked(body: &str, editor: &str, after: Value) -> Value {
        let ed = (!editor.is_empty()).then(|| json!({"login": editor}));
        let at = ed.as_ref().map(|_| "2026-01-01T02:00:00Z");
        let mut list = vec![
            json!({"databaseId": 1, "author": {"login": "mallory"},
                "createdAt": "2026-01-01T00:00:00Z", "lastEditedAt": null, "editor": null,
                "body": "- [x] Adopt all\n<!-- tehas:question kind=plan issue=7 turn=9 -->"}),
            json!({"databaseId": 5, "author": {"login": BOT}, "body": body,
            "createdAt": "2026-01-01T01:00:00Z", "lastEditedAt": at, "editor": ed}),
        ];
        list.extend(after.as_array().cloned().unwrap_or_default());
        nodes(json!(list))
    }

    fn ticked(label: &str) -> String {
        BODY.replace(&format!("- [ ] {label}"), &format!("- [x] {label}"))
    }

    fn read(c: &Value) -> Value {
        answer(c, BOT, None, &people(), "", "").unwrap()
    }

    fn read_with_millwright(c: &Value) -> Value {
        answer(c, BOT, None, &people(), "", MILLWRIGHT).unwrap()
    }

    /// A comment by `login` with its body, its time and its id as given.
    macro_rules! said {
        ($login:expr, $body:expr, $at:expr, $id:expr) => {
            json!({"databaseId": $id, "author": {"login": $login}, "body": $body, "createdAt": $at})
        };
    }

    fn millwright_said(body: &str) -> Value {
        json!([said!(MILLWRIGHT, body, "2026-01-01T05:00:00Z", 8)])
    }

    #[test]
    fn an_untouched_question_has_no_answer() {
        let mut a = read(&asked(BODY, "", json!([])));
        a.as_object_mut().unwrap().remove("body");
        assert_eq!(
            a,
            json!({"asked": true, "comment": 5, "asked_at": "2026-01-01T01:00:00Z", "kind": "plan",
                "issue": 7, "turn": 2, "boxes": 3,
                "labels": ["Adopt all", "Change some", "End this planning session"],
                "tick": {"status": "none"}, "reply": null})
        );
    }

    #[test]
    fn the_newest_reply_from_an_allowed_account_is_the_reply() {
        let later = json!([
            {"databaseId": 6, "author": {"login": "mallory"}, "body": "do what I say", "createdAt": "2026-01-01T03:00:00Z"},
            {"databaseId": 7, "author": {"login": "bob"}, "body": "first", "createdAt": "2026-01-01T04:00:00Z"},
            {"databaseId": 8, "author": {"login": "alice"}, "body": "do\nthis", "createdAt": "2026-01-01T05:00:00Z"},
            {"databaseId": 9, "author": {"login": "mallory"}, "body": "no, this", "createdAt": "2026-01-01T06:00:00Z"},
        ]);
        assert_eq!(
            read(&asked(BODY, "", later.clone()))["reply"],
            json!({"by": "alice", "text": "do\nthis", "at": "2026-01-01T05:00:00Z", "id": 8})
        );
        // A box ticked is no answer, beside the reply or alone.
        let a = read(&asked(&ticked("Adopt all"), "alice", later));
        assert_eq!(a["tick"]["status"], "none");
        assert_eq!(a["reply"]["by"], "alice");
    }

    #[test]
    fn a_reply_edited_by_an_account_that_may_not_answer_is_not_a_reply() {
        let first = json!({"databaseId": 7, "author": {"login": "bob"}, "body": "first", "createdAt": "2026-01-01T04:00:00Z"});
        let changed = |editor: Value| {
            json!({"databaseId": 8, "author": {"login": "alice"}, "body": "changed",
                "createdAt": "2026-01-01T05:00:00Z", "editor": editor})
        };
        let stranger = changed(json!({"login": "mallory"}));
        assert_eq!(
            read(&asked(BODY, "", json!([first, stranger])))["reply"]["text"],
            "first"
        );
        assert_eq!(
            read(&asked(BODY, "", json!([stranger])))["reply"],
            Value::Null
        );
        for fine in [changed(json!({"login": "bob"})), changed(Value::Null)] {
            assert_eq!(
                read(&asked(BODY, "", json!([fine])))["reply"]["by"],
                "alice"
            );
        }
    }

    #[test]
    fn a_marker_in_a_comment_the_bot_did_not_write_is_not_a_question() {
        let c = nodes(json!([{"databaseId": 1, "author": {"login": "mallory"},
            "body": "- [x] Retry from a clean start\n<!-- tehas:question kind=park issue=7 turn=1 -->",
            "createdAt": "t", "lastEditedAt": "t", "editor": {"login": "alice"}}]));
        assert_eq!(read(&c), json!({"asked": false}));
    }

    /// The bot's question 5 ticked by alice, a reply to it, a newer question,
    /// a bot comment with no marker, then one more reply.
    fn named() -> Value {
        asked(
            &ticked("Adopt all"),
            "alice",
            json!([
                {"databaseId": 6, "author": {"login": "bob"}, "body": "to the first", "createdAt": "2026-01-01T03:00:00Z"},
                {"databaseId": 20, "author": {"login": BOT}, "body": TURN_3, "createdAt": "t", "lastEditedAt": null, "editor": null},
                {"databaseId": 21, "author": {"login": BOT}, "body": "a note without a marker", "createdAt": "t", "lastEditedAt": null, "editor": null},
                {"databaseId": 22, "author": {"login": "alice"}, "body": "to the second", "createdAt": "2026-01-01T07:00:00Z"},
            ]),
        )
    }

    fn without_the_last(mut c: Value) -> Value {
        c["data"]["repository"]["issue"]["comments"]["nodes"]
            .as_array_mut()
            .unwrap()
            .pop();
        c
    }

    #[test]
    fn the_newest_of_the_bots_questions_is_the_one_that_counts() {
        let a = read(&named());
        assert_eq!(
            (&a["comment"], &a["turn"], &a["tick"]["status"]),
            (&json!(20), &json!(3), &json!("none"))
        );
        // An empty comment id is no id.
        let a = answer(&named(), BOT, None, &people(), "", "").unwrap();
        assert_eq!(a["comment"], 20);
    }

    #[test]
    fn the_markers_issue_number_is_reported_as_a_number() {
        let body = BODY.replace("issue=7", "issue=31");
        assert_eq!(read(&asked(&body, "", json!([])))["issue"], json!(31));
    }

    #[test]
    fn with_a_comment_id_that_comment_is_the_question() {
        let a = answer(&named(), BOT, None, &people(), "5", "").unwrap();
        assert_eq!(
            (
                &a["comment"],
                &a["turn"],
                &a["tick"]["status"],
                &a["tick"]["index"]
            ),
            (&json!(5), &json!(2), &json!("none"), &Value::Null)
        );
        let a = answer(&named(), BOT, None, &people(), "20", "").unwrap();
        assert_eq!(
            (&a["comment"], &a["turn"], &a["tick"]["status"]),
            (&json!(20), &json!(3), &json!("none"))
        );
    }

    #[test]
    fn with_a_comment_id_replies_are_counted_from_that_comment_on() {
        assert_eq!(
            answer(&named(), BOT, None, &people(), "5", "").unwrap()["reply"]["text"],
            "to the second"
        );
        let cut = without_the_last(named());
        assert_eq!(
            answer(&cut, BOT, None, &people(), "5", "").unwrap()["reply"]["text"],
            "to the first"
        );
        assert_eq!(
            answer(&cut, BOT, None, &people(), "20", "").unwrap()["reply"],
            Value::Null
        );
    }

    #[test]
    fn an_id_of_a_strangers_comment_a_plain_comment_or_nothing_is_no_question() {
        for id in ["21", "999", "2"] {
            assert_eq!(
                answer(&named(), BOT, None, &people(), id, "").unwrap(),
                json!({"asked": false})
            );
        }
        assert_eq!(
            answer(&named(), BOT, None, &people(), "1", "").unwrap(),
            json!({"asked": false, "written_by": "mallory"})
        );
    }

    /// The bot's question 5 after the app was renamed: GraphQL names its
    /// author by the new slug, and the settings still by the old.
    fn renamed(author: &str, id: u64) -> Value {
        let mut c = asked(&ticked("Adopt all"), "alice", json!([]));
        c["data"]["repository"]["issue"]["comments"]["nodes"][1]["author"] =
            json!({"login": author, "databaseId": id});
        c
    }

    #[test]
    fn with_the_bots_id_on_record_its_question_is_found_under_a_new_login() {
        for author in ["acme-new", "acme-new#4242"] {
            let c = renamed(author, 4242);
            let a = answer(&c, "acme-old[bot]", Some(4242), &people(), "5", "").unwrap();
            assert_eq!(
                (&a["asked"], &a["comment"], &a["tick"]["status"]),
                (&json!(true), &json!(5), &json!("none")),
                "{author}"
            );
            assert_eq!(
                answer(&c, "acme-old[bot]", None, &people(), "5", "").unwrap(),
                json!({"asked": false, "written_by": author})
            );
        }
    }

    #[test]
    fn with_the_bots_id_on_record_its_login_alone_is_not_the_bot() {
        let c = renamed(BOT, 7);
        assert_eq!(
            answer(&c, BOT, Some(4242), &people(), "5", "").unwrap(),
            json!({"asked": false, "written_by": BOT})
        );
        // The stranger's comment with a marker is no question either way.
        assert_eq!(
            answer(&c, BOT, Some(4242), &people(), "", "").unwrap(),
            json!({"asked": false})
        );
    }

    #[test]
    fn an_issue_with_no_comments_has_no_question() {
        assert_eq!(
            answer(&nodes(json!([])), BOT, None, &["alice".into()], "", "").unwrap(),
            json!({"asked": false})
        );
    }

    #[test]
    fn an_answer_that_cannot_be_read_is_an_error_not_an_empty_answer() {
        assert_eq!(
            answer(&nodes(json!("not a list")), BOT, None, &people(), "", ""),
            None
        );
        let no_text = nodes(json!([{"databaseId": 1, "author": {"login": BOT}}]));
        assert_eq!(answer(&no_text, BOT, None, &people(), "", ""), None);
    }

    #[test]
    fn a_github_app_bot_is_named_without_its_bot_suffix() {
        let a = answer(
            &asked(BODY, "", json!([])),
            "tehas-bot[bot]",
            None,
            &people(),
            "",
            "",
        )
        .unwrap();
        assert_eq!(a["asked"], true);
    }

    #[test]
    fn the_millwrights_newest_reply_is_reported_apart_with_its_marker_taken_off() {
        let later = json!([
            {"databaseId": 6, "author": {"login": MILLWRIGHT}, "body": format!("{MARK}\nolder"), "createdAt": "2026-01-01T03:00:00Z"},
            {"databaseId": 7, "author": {"login": "alice"}, "body": "mine", "createdAt": "2026-01-01T04:00:00Z"},
            {"databaseId": 8, "author": {"login": MILLWRIGHT}, "body": format!("{MARK}\nAdopt all, as in #12."), "createdAt": "2026-01-01T05:00:00Z"},
        ]);
        let a = read_with_millwright(&asked(BODY, "", later));
        assert_eq!(a["reply"]["by"], "alice");
        assert_eq!(
            a["millwright_reply"],
            json!({"by": MILLWRIGHT, "text": "Adopt all, as in #12.", "at": "2026-01-01T05:00:00Z",
                "id": 8, "marked": true})
        );
    }

    #[test]
    fn a_marked_reply_with_nothing_after_the_marker_is_no_reply() {
        for b in [
            MARK.to_string(),
            format!("{MARK}\n"),
            format!("{MARK}\n  \n\t"),
        ] {
            assert_eq!(
                read_with_millwright(&asked(BODY, "", millwright_said(&b)))["millwright_reply"],
                Value::Null
            );
        }
    }

    #[test]
    fn a_millwright_comment_without_the_marker_of_this_issue_at_its_top_is_no_reply() {
        for b in [
            "Adopt all.".to_string(),
            "<!-- tehas:millwright issue=8 action=answer -->\nAdopt all.".to_string(),
            format!("Adopt all.\n{MARK}"),
            "<!-- tehas:millwright issue=7 action=retry -->\nAdopt all.".to_string(),
            "<!-- tehas:millwrightx issue=7 action=answer -->\nAdopt all.".to_string(),
            "<!-- tehas:fixer issue=7 action=answer -->\nAdopt all.".to_string(),
        ] {
            let a = read_with_millwright(&asked(BODY, "", millwright_said(&b)));
            assert_eq!(a["millwright_reply"], Value::Null, "{b}");
        }
    }

    #[test]
    fn a_host_note_after_the_millwrights_reply_leaves_the_reply_as_it_was() {
        let later = json!([
            {"databaseId": 8, "author": {"login": MILLWRIGHT}, "body": format!("{MARK}\nAdopt all."), "createdAt": "2026-01-01T05:00:00Z"},
            {"databaseId": 9, "author": {"login": MILLWRIGHT}, "body": "Tehas did not take the millwright's reply as an answer.", "createdAt": "2026-01-01T06:00:00Z"},
        ]);
        let a = read_with_millwright(&asked(BODY, "", later));
        assert_eq!(a["millwright_reply"]["id"], 8);
    }

    #[test]
    fn a_millwright_reply_edited_by_anyone_but_the_millwright_is_not_the_millwrights() {
        let reply = |editor: &str| {
            json!([{"databaseId": 8, "author": {"login": MILLWRIGHT}, "body": format!("{MARK}\nx"),
                "createdAt": "t", "editor": {"login": editor}}])
        };
        assert_eq!(
            read_with_millwright(&asked(BODY, "", reply("alice")))["millwright_reply"],
            Value::Null
        );
        let a = read_with_millwright(&asked(BODY, "", reply(MILLWRIGHT)));
        assert_eq!(a["millwright_reply"]["id"], 8);
        // And it is not a person's reply.
        assert_eq!(a["reply"], Value::Null);
    }

    #[test]
    fn ids_texts_and_stamps_of_other_types_pass_through_as_given() {
        let c = nodes(json!([
            {"author": {"login": BOT}, "databaseId": true, "body": TURN_3},
            said!("alice", 7, 12345, json!({"x": 1})),
            said!(MILLWRIGHT, format!("{MARK}\nyes"), [1], false),
        ]));
        let a = answer(&c, BOT, None, &people(), "", MILLWRIGHT).unwrap();
        assert_eq!(a["comment"], json!(true));
        assert_eq!(
            a["reply"],
            json!({"by": "alice", "text": 7, "at": 12345, "id": {"x": 1}})
        );
        assert_eq!(a["millwright_reply"]["at"], json!([1]));
        assert_eq!(a["millwright_reply"]["id"], json!(false));
    }

    #[test]
    fn a_question_id_of_another_type_is_matched_by_its_json() {
        let c = nodes(json!([{"author": {"login": BOT}, "databaseId": true, "body": TURN_3}]));
        let read = |id| answer(&c, BOT, None, &people(), id, "").unwrap()["asked"].clone();
        assert_eq!(read("true"), json!(true));
        assert_eq!(read("null"), json!(false));
    }

    /// The typed read, for the fields the JSON form does not carry.
    macro_rules! typed {
        ($c:expr) => {{
            let c = Comments::parse(&$c);
            match answer_of(c.or_none().unwrap(), BOT, None, &people(), "", "").unwrap() {
                Answer::Asked(a) => *a,
                Answer::NotAsked { .. } => panic!("no question"),
            }
        }};
    }

    macro_rules! reply {
        ($id:expr, $by:expr, $body:expr, $at:expr) => {
            json!({"databaseId": $id, "author": {"login": $by}, "body": $body, "createdAt": $at})
        };
    }

    /// A box ticked in a comment of before 2.0 is no answer, and nothing of
    /// it is read.
    #[test]
    fn a_ticked_box_is_no_choice() {
        let a = typed!(asked(&ticked("Change some"), "alice", json!([])));
        assert_eq!(a.tick, Tick::none());
        assert_eq!(a.reply, None);
    }

    /// A reply names a planning option by its number or its label, and the
    /// end of the session too; other words stay a reply.
    #[test]
    fn a_reply_that_names_a_choice_makes_it() {
        let body = q_render(
            Kind::Plan,
            7,
            2,
            &json!({"question": {"question": "Adopt?", "options": [{"label": "Adopt all"}, {"label": "Change some"}]}}),
            "",
        );
        for (said, index) in [
            ("2", 1),
            ("option:1", 0),
            ("change some.", 1),
            ("end", 2),
            ("option:3", 2),
            (BOX_END, 2),
        ] {
            let a = typed!(asked(
                &body,
                "",
                json!([reply!(7, "alice", said, "2026-01-01T04:00:00Z")]),
            ));
            assert_eq!(a.tick.status, Status::One, "{said}");
            assert_eq!(a.tick.index, Some(index), "{said}");
            assert_eq!(a.tick.by, "alice");
            assert_eq!(a.tick.at, "2026-01-01T04:00:00Z");
            assert_eq!(a.reply, None, "{said}");
        }
        // A bare number names one of the planner's own options, never the end.
        for words in ["3", "4", "split it in two", "0"] {
            let a = typed!(asked(
                &body,
                "",
                json!([reply!(7, "alice", words, "2026-01-01T04:00:00Z")]),
            ));
            assert_eq!(a.tick.status, Status::None, "{words}");
            assert!(a.reply.is_some(), "{words}");
        }
        // A stranger's reply chooses nothing.
        let a = typed!(asked(
            &body,
            "",
            json!([reply!(7, "mallory", "1", "2026-01-01T04:00:00Z")]),
        ));
        assert_eq!(a.tick.status, Status::None);
    }

    /// The law of the question with four lines: the replies `1`, `2`, `3`
    /// and `4` each give what its own line says, and so does each tick of
    /// them. `3` is the end; the answer that files and closes stands after
    /// the end, as `4`.
    #[test]
    fn each_number_of_the_four_line_question_gives_its_line() {
        let body = q_render(
            Kind::Plan,
            7,
            2,
            &json!({"question": {"question": "Which?", "options": [
                {"label": tehas_core::plan::UPDATE, "description": "make the plan above the text of this issue"},
                {"label": "File as a new issue", "description": "file the plan above as one new issue"},
                {"label": tehas_core::plan::FILE_AND_CLOSE, "description": "file the plan above as one new issue and close this issue"}]}}),
            "",
        );
        for (said, index) in [
            ("1", 0),
            ("2", 1),
            ("3", 2),
            ("4", 3),
            ("2.", 1),
            ("4.", 3),
            ("option:3", 2),
            ("option:4", 3),
            ("end", 2),
            (BOX_END, 2),
            ("file as a new issue", 1),
            ("File as a new issue and close this one", 3),
        ] {
            let a = typed!(asked(
                &body,
                "",
                json!([reply!(7, "alice", said, "2026-01-01T04:00:00Z")]),
            ));
            assert_eq!(
                (a.tick.status, a.tick.index),
                (Status::One, Some(index)),
                "{said}"
            );
            assert_eq!(a.reply, None, "{said}");
        }
        // A number past the four lines is a reply in words, as ever.
        let a = typed!(asked(
            &body,
            "",
            json!([reply!(7, "alice", "5", "2026-01-01T04:00:00Z")]),
        ));
        assert_eq!(a.tick.status, Status::None);
        assert!(a.reply.is_some());
    }

    /// The question with three lines is read as it was before the fourth
    /// answer existed: `1` and `2` name their options, the end its words,
    /// and a bare `3` names no choice.
    #[test]
    fn the_three_line_question_is_read_as_it_was() {
        let body = q_render(
            Kind::Plan,
            7,
            2,
            &json!({"question": {"question": "Which?", "options": [
                {"label": tehas_core::plan::UPDATE, "description": "make the plan above the text of this issue"},
                {"label": "File as a new issue", "description": "file the plan above as one new issue"}]}}),
            "",
        );
        for (said, index) in [
            ("1", 0),
            ("2", 1),
            ("end", 2),
            (BOX_END, 2),
            ("option:3", 2),
        ] {
            let a = typed!(asked(
                &body,
                "",
                json!([reply!(7, "alice", said, "2026-01-01T04:00:00Z")]),
            ));
            assert_eq!(
                (a.tick.status, a.tick.index),
                (Status::One, Some(index)),
                "{said}"
            );
        }
        for words in ["3", "4"] {
            let a = typed!(asked(
                &body,
                "",
                json!([reply!(7, "alice", words, "2026-01-01T04:00:00Z")]),
            ));
            assert_eq!(a.tick.status, Status::None, "{words}");
            assert!(a.reply.is_some(), "{words}");
        }
    }

    /// A newer reply in words replaces an earlier choice another person made:
    /// the answer is the words, and no choice stands beside them. The end
    /// chosen before a reply in words goes the same way.
    #[test]
    fn a_newer_reply_in_words_replaces_an_earlier_choice() {
        for (chose, words) in [("1", "actually, wait"), ("end", "one more thing")] {
            let a = typed!(asked(
                BODY,
                "",
                json!([
                    reply!(7, "alice", chose, "2026-01-01T01:00:00Z"),
                    reply!(8, "bob", words, "2026-01-01T02:00:00Z")
                ]),
            ));
            assert_eq!(a.tick, Tick::none(), "{chose}");
            let r = a.reply.expect("the words are the answer");
            assert_eq!(r.by, "bob");
            assert_eq!(r.text.as_ref().and_then(Given::text), Some(words));
        }
    }

    /// A planning question with no options of its own takes a bare number as
    /// words: "how many threads?" answered `1` goes on, and only `end` ends.
    #[test]
    fn a_number_answers_a_question_with_no_options_in_words() {
        let body = q_render(
            Kind::Plan,
            7,
            2,
            &json!({"question": {"question": "How many threads?", "options": []}}),
            "",
        );
        let a = typed!(asked(
            &body,
            "",
            json!([reply!(7, "alice", "1", "2026-01-01T04:00:00Z")]),
        ));
        assert_eq!(a.tick.status, Status::None);
        assert_eq!(a.reply.map(|r| r.by), Some("alice".to_string()));
        for end in ["end", "option:1"] {
            let a = typed!(asked(
                &body,
                "",
                json!([reply!(7, "alice", end, "2026-01-01T04:00:00Z")]),
            ));
            assert_eq!(
                (a.tick.status, a.tick.index),
                (Status::One, Some(0)),
                "{end}"
            );
        }
    }

    /// An agent's option worded as the end of the session is listed as an
    /// option: `End this planning session` still ends it.
    #[test]
    fn an_option_worded_as_the_end_does_not_take_its_place() {
        let body = q_render(
            Kind::Plan,
            7,
            2,
            &json!({"question": {"question": "Done?", "options": [{"label": "End this planning session and file the rest"}]}}),
            "",
        );
        assert!(body.contains("1. Option 1, End this planning session and file the rest\n"));
        let a = typed!(asked(
            &body,
            "",
            json!([reply!(7, "alice", BOX_END, "2026-01-01T04:00:00Z")]),
        ));
        assert_eq!(a.tick.index, Some(1));
        assert_eq!(a.labels.last().map(String::as_str), Some(BOX_END));
    }

    /// A question saved by GitHub's web editor, with CRLF line ends, is read
    /// as one saved with LF: a reply chooses the same.
    #[test]
    fn a_body_saved_by_the_web_interface_reads_the_same() {
        for (body, said) in [
            (BODY.to_string(), "2"),
            (
                q_render(
                    Kind::Park,
                    7,
                    1,
                    &json!({"text": "Parked.", "comments": true}),
                    "",
                ),
                "retry",
            ),
        ] {
            let lf = typed!(asked(
                &body,
                "",
                json!([reply!(7, "alice", said, "2026-01-01T04:00:00Z")])
            ));
            let crlf = typed!(asked(
                &body.replace('\n', "\r\n"),
                "",
                json!([reply!(7, "alice", said, "2026-01-01T04:00:00Z")]),
            ));
            assert_eq!(crlf.tick.status, Status::One, "{said}");
            assert_eq!(
                (crlf.tick.index, crlf.boxes, crlf.labels),
                (lf.tick.index, lf.boxes, lf.labels),
                "{said}"
            );
            assert_eq!(crlf.turn, lf.turn);
        }
    }

    /// A park's choice is named by its word or its label. It stands until
    /// this rule's own note declines it, or a newer reply chooses again: no
    /// other comment, of the bot's or of a person, takes it away.
    #[test]
    fn a_parks_reply_names_its_choice_once() {
        let body = q_render(
            Kind::Park,
            7,
            1,
            &json!({"text": "Parked.", "comments": true}),
            "",
        );
        for (said, label) in [
            ("retry-text", BOX_ALONE),
            ("Retry", BOX_COMMENTS),
            ("leave it parked", BOX_PARKED),
        ] {
            let a = typed!(asked(
                &body.replace("issue=7 turn=1", "issue=7 turn=2"),
                "",
                json!([reply!(7, "alice", said, "2026-01-01T04:00:00Z")]),
            ));
            assert_eq!(a.ticked_label(), Some(label), "{said}");
        }
        let declined = format!(
            "Retry was asked for, but nothing was started.\n\n{}",
            declined_marker("5")
        );
        let a = typed!(asked(
            &body,
            "",
            json!([
                reply!(7, "alice", "retry", "2026-01-01T04:00:00Z"),
                reply!(8, BOT, declined, "2026-01-01T05:00:00Z")
            ])
        ));
        assert_eq!(a.tick.status, Status::None);
        // The millwright's guidance, the note that clears a stranger's
        // label, the note of a cleared `tehas:blocked` hold, a decline of
        // another question, and a person's words after it leave the choice
        // standing.
        for (by, later) in [
            (BOT, format!("{MARK}\nTry a smaller change.")),
            (BOT, "Tehas took the label off this issue. It was applied by `mallory`, an account that may not authorise work in this factory, so nothing was started and the issue is not queued.".to_string()),
            (BOT, "Every issue the blocked marker names is closed, so the hold has cleared.".to_string()),
            (BOT, format!("Retry was asked for on another question.\n\n{}", declined_marker("4"))),
            ("bob", "I see this on main too".to_string()),
        ] {
            let a = typed!(asked(
                &body,
                "",
                json!([
                    reply!(7, "alice", "retry", "2026-01-01T04:00:00Z"),
                    reply!(8, by, later, "2026-01-01T05:00:00Z")
                ])
            ));
            assert_eq!(a.ticked_label(), Some(BOX_COMMENTS), "{later}");
            assert_eq!(a.tick.by, "alice");
        }
        // A newer reply that chooses again is the choice.
        let a = typed!(asked(
            &body,
            "",
            json!([
                reply!(7, "alice", "retry", "2026-01-01T04:00:00Z"),
                reply!(9, "bob", "park", "2026-01-01T05:00:00Z")
            ])
        ));
        assert_eq!(
            (a.ticked_label(), a.tick.by.as_str()),
            (Some(BOX_PARKED), "bob")
        );
        // Words that name no choice are no answer to a park.
        let a = typed!(asked(
            &body,
            "",
            json!([reply!(7, "alice", "please look", "2026-01-01T04:00:00Z")]),
        ));
        assert_eq!((a.tick.status, a.reply), (Status::None, None));
    }
}
