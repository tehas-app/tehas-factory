//! What holds the writes of a dev session on a person's own login, beside
//! the methods such a session is lent (`lend`).
//!
//! The person is on the list of accounts whose word the factory acts on,
//! and the dispatcher cannot tell the person from an agent that writes in
//! their name. So nothing sent from such a session may approve or start
//! work: a label of the factory's is set and taken off only where it is on
//! [`MAY`], and a comment that the dispatcher would act on is refused by
//! its text (`tehas_core::asks`). A cycle's, a turn's and an App session's
//! writes are the bot's, which is on no such list, and are not held here.
//!
//! Every write that was sent leaves one line in a log of the host's
//! (`tehas_core::person_log`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use tehas_adapter_api::caller::{end_of, End};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::typed::decode;
use tehas_core::asks::{of_comment, Asks};
use tehas_core::label_pins::OURS;
use tehas_core::{opened_changes, person_log, read_only};
use tehas_ports::{
    Act, BlueprintNo, Body, ChangeNo, Got, Mark, MarkName, MarkSpec, Marker, NewChange, Outcome,
    Posted, Refusal, Sent, TicketKey,
};

use crate::wire::Cause;

/// The factory's marks a person's session may set and take off. Neither
/// starts a cycle: a refining session always asks before it files, and a
/// finish opens a stopped cycle's draft. A mark that is added to the
/// factory later is refused until it is put here.
pub const MAY: [Mark; 2] = [Mark::Act(Act::Refine), Mark::Act(Act::Finish)];

/// What a write is judged by before it is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Judged {
    /// The mark it sets, takes off or makes.
    Mark(Mark),
    /// The text of the comment it posts.
    Comment(String),
    /// Neither: it can carry no mark and posts no comment.
    Free,
}

/// What `method`, a write with the arguments `args`, is judged by. None is
/// a write nobody judged, and it is not sent.
pub fn judged(method: &str, args: &Item) -> Option<Judged> {
    Some(match method {
        "mark" | "unmark" => {
            let (_, mark): (TicketKey, Mark) = decode(args).ok()?;
            Judged::Mark(mark)
        }
        "ensure-mark" => {
            let (spec,): (MarkSpec,) = decode(args).ok()?;
            Judged::Mark(Mark::Project(spec.name))
        }
        "comment" => {
            let (_, text, _): (BlueprintNo, String, Vec<Marker>) = decode(args).ok()?;
            Judged::Comment(text)
        }
        // A change's comments are its issue's: the number may be either's.
        "comment-change" => {
            let (_, text, _): (ChangeNo, String, Vec<Marker>) = decode(args).ok()?;
            Judged::Comment(text)
        }
        "open-blueprint" | "open-change" | "edit-change" | "set-draft" | "merge-as" => Judged::Free,
        _ => return None,
    })
}

/// Why a comment's text is not posted from a person's session.
pub fn comment_refused(text: &str) -> Option<Cause> {
    of_comment(text).map(|asks| match asks {
        Asks::Start => Cause::PersonStart,
        Asks::Retry => Cause::PersonRetry,
    })
}

/// A label's name as the code host compares it.
fn folded(name: &str) -> String {
    name.trim().to_lowercase()
}

/// The factory's marks by the name the instance gives each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names(BTreeMap<String, Vec<Mark>>);

impl Names {
    /// The names `name` gives every mark of the factory's, or its first
    /// failure. A mark the site has no name for has none here.
    pub fn read<E>(mut name: impl FnMut(&Mark) -> Result<String, E>) -> Result<Names, E> {
        let mut names: BTreeMap<String, Vec<Mark>> = BTreeMap::new();
        for mark in Mark::closed() {
            let word = folded(&name(&mark)?);
            if !word.is_empty() {
                names.entry(word).or_default().push(mark);
            }
        }
        Ok(Names(names))
    }

    /// Whether a person's session may set, take off or make the label
    /// `name`: one of [`MAY`], or one that is not the factory's. A name
    /// that begins as the factory's do is the factory's, known or not.
    fn may(&self, name: &MarkName) -> bool {
        let name = folded(name.as_str());
        match self.0.get(&name) {
            Some(marks) => marks.iter().all(|m| MAY.contains(m)),
            None => !name.starts_with(OURS),
        }
    }
}

/// Whether a person's session may write `mark`, where that needs no name of
/// the instance's; Err is the label whose name decides.
pub fn may_mark(mark: &Mark) -> Result<bool, &MarkName> {
    match mark {
        Mark::Project(name) => Err(name),
        ours => Ok(MAY.contains(ours)),
    }
}

/// One session's own on this host: the names a person's was told, and what
/// it left there.
#[derive(Debug, Default)]
pub struct Own {
    /// The home the logs are kept under; none keeps no line.
    home: Option<PathBuf>,
    names: OnceLock<Names>,
    /// The writes a read-only instance held back whose line is kept.
    held: Mutex<BTreeSet<String>>,
    /// The failure to keep a line was said.
    said: AtomicBool,
}

impl Own {
    pub fn new(home: PathBuf) -> Own {
        Own {
            home: Some(home),
            ..Own::default()
        }
    }

    /// Whether the label `name` may be written, the instance's names asked
    /// with `ask` once a session and kept only whole.
    pub fn may_name<E>(
        &self,
        name: &MarkName,
        ask: impl FnMut(&Mark) -> Result<String, E>,
    ) -> Result<bool, E> {
        if let Some(names) = self.names.get() {
            return Ok(names.may(name));
        }
        let names = Names::read(ask)?;
        let may = names.may(name);
        let _ = self.names.set(names);
        Ok(may)
    }

    /// A write a read-only instance held back: one line for each method
    /// however often the session asks it, so a loop does not grow the log.
    /// The container hears it from the answer, and the terminal, which is
    /// the session's own, is told nothing.
    pub fn held_back(&self, method: &str) {
        let first = {
            let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            held.insert(method.to_string())
        };
        if let (true, Some(home)) = (first, &self.home) {
            let kept = read_only::keep(home, &format!("send {method}"));
            self.kept(kept.map_err(|why| (read_only::log_path(home), why)));
        }
    }

    /// The change a read-only cycle of `issue` asked to open, kept for the
    /// person who reads what the cycle would have done.
    pub fn would_open(&self, issue: u64, args: &Item) {
        let (Some(home), Ok((new,))) = (&self.home, decode::<(NewChange,)>(args)) else {
            return;
        };
        let body = match &new.body {
            Body::Text(body) => body.as_str(),
            _ => "",
        };
        let ours = [new.title.as_str(), new.head.as_str(), body];
        if let Err(why) = read_only::keep_change(home, issue, ours) {
            eprintln!(
                "tehas work: the pull request of #{issue} is not kept for the status ({why})"
            );
        }
    }

    /// The change `no` a cycle of `issue` opened, kept for its later attempts.
    /// One that is not kept is a person's to merge after this attempt.
    pub fn opened(&self, issue: u64, no: u64) {
        let Some(home) = &self.home else { return };
        if let Err(why) = opened_changes::add(home, issue, no) {
            eprintln!(
                "tehas work: pull request #{no} of #{issue} is not kept as its own, so a later attempt may not merge it ({why})"
            );
        }
    }

    /// The line of a write whose call left for the host: the time, the
    /// login, the method, the number and how it ended. No title, body or
    /// token is in it.
    pub fn sent(&self, login: &str, method: &str, args: &Item, end: &Result<End, Outcome>) {
        let (Some(home), Some(ended)) = (&self.home, ended(end)) else {
            return;
        };
        let line = format!(
            "{}\t{}\t{method}\t{}\t{ended}",
            tehas_core::time::iso(tehas_core::time::now()),
            plain(login),
            number(method, args, end)
        );
        let kept = person_log::append(home, &line);
        self.kept(kept.map_err(|why| (person_log::path(home), why)));
    }

    /// Whether a line could not be kept, and that was said.
    pub fn unkept(&self) -> bool {
        self.said.load(Ordering::SeqCst)
    }

    /// A line that could not be kept stops no write and is said once.
    fn kept(&self, kept: Result<(), (PathBuf, std::io::Error)>) {
        if let Err((path, why)) = kept {
            if !self.said.swap(true, Ordering::SeqCst) {
                eprintln!(
                    "tehas dev: {} could not be written ({why}): this session's writes go on, and some leave no line there",
                    path.display()
                );
            }
        }
    }
}

/// The word of how a sent write ended, or None where nothing of it was
/// sent to the site after all.
fn ended(end: &Result<End, Outcome>) -> Option<String> {
    let (done, outcome) = match end {
        Ok(End::Answer(item)) => match failed(item) {
            None => return Some("ok".to_string()),
            Some(failed) => failed,
        },
        Ok(End::Outcome(outcome, _)) | Err(outcome) => (false, outcome.clone()),
    };
    let word = match &outcome {
        Outcome::Unavailable { sent: Sent::No, .. } | Outcome::Refused(Refusal::Unsupported)
            if !done =>
        {
            return None
        }
        Outcome::Unavailable { sent: Sent::No, .. } => "not-sent".to_string(),
        Outcome::Unavailable { .. } | Outcome::Unread(_) => "maybe-sent".to_string(),
        other => {
            let end = end_of(other, None);
            let mut word = end.text("outcome").unwrap_or("unknown").to_string();
            if let Some(why) = end.text("why") {
                word = format!("{word} {why}");
            }
            word
        }
    };
    Some(if done {
        format!("in part, {word}")
    } else {
        word
    })
}

/// The outcome of an answer that is a failure, and whether a part of the
/// write was made before it.
fn failed(answer: &Item) -> Option<(bool, Outcome)> {
    let why = answer.get("Err")?;
    let made = why
        .get("done")
        .and_then(Item::list)
        .is_some_and(|done| !done.is_empty());
    let why = why.get("stopped").unwrap_or(why);
    // A part is named beside its outcome.
    let why = why.list().and_then(<[Item]>::last).unwrap_or(why);
    let unread = Outcome::Unread(tehas_ports::Unread::Malformed);
    Some((made, decode(why).unwrap_or(unread)))
}

/// What the write was of: the number it names, or of what it opened.
fn number(method: &str, args: &Item, end: &Result<End, Outcome>) -> String {
    let answer = match end {
        Ok(End::Answer(item)) => Some(item),
        _ => None,
    };
    let made = |no: Option<u64>| no.map(|n| n.to_string());
    let no = match method {
        "open-blueprint" => made(answer.and_then(|a| {
            let posted: Got<Posted<BlueprintNo>> = decode(a).ok()?;
            posted.ok().map(|p| p.id.get())
        })),
        "open-change" => made(answer.and_then(|a| {
            let posted: Got<Posted<ChangeNo>> = decode(a).ok()?;
            posted.ok().map(|p| p.id.get())
        })),
        "mark" | "unmark" => {
            let read: Option<(TicketKey, Mark)> = decode(args).ok();
            read.map(|(key, _)| match key {
                TicketKey::Number(n) => n.to_string(),
                TicketKey::Key(key) => plain(key.as_str()),
            })
        }
        _ => match args.list().and_then(<[Item]>::first) {
            Some(Item::Int(n)) => Some(n.to_string()),
            _ => None,
        },
    };
    no.map_or_else(|| "-".to_string(), |n| format!("#{n}"))
}

/// A word as the log takes it: letters, digits, `-`, `_` and `.`, and no
/// more than 64 of them.
fn plain(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .take(64)
        .collect()
}
