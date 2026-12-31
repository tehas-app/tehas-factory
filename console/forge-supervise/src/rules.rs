//! The relay's rules (console/cycle/src/relay.rs), held on forge.sock for
//! a cycle's writes: a session of `Ours(Cycle)`, its merge among them.
//! A planning turn's and an App session's writes have their texts masked
//! ([`told`]) and no other rule; a person's session has none.
//!
//! In the relay's own order, for each write:
//!
//! 1. The text as it will be posted ([`posted`]): masked as the console
//!    masks a log, every `@` mention broken by a zero-width space. The
//!    checks read that text, never the text as given.
//! 2. On blueprint-writes: a marker in the title or the body is refused,
//!    then a text that reads as a used approval mark, then the shape of
//!    the op (an edit names a title or a body). On code-host-writes the
//!    text is masked and its mentions broken, and no marker is refused:
//!    pi-rukas v1.0.0 writes its own spec block into a change's body. A
//!    merge's subject is masked, its mentions as they came.
//! 3. The cycle's scope ([`State::permits`]): at most [`MAX_WRITES`]
//!    writes across every write port, a comment only on the cycle's own
//!    issue or one it created, an edit only on one it created.
//! 4. A read-only run writes nothing and counts nothing.
//! 5. A write is begun only with [`LEAST`] of its time left, its time
//!    [`ANSWER_BY`] from the frame's arrival ([`ends_by`]).
//! 6. Counted, then made ([`make`]), the count given back only where the
//!    upstream does not know the write's scope word: a second open of a title whose first
//!    open's end is not known is not made until the first is found or
//!    known not made; an edit is made at the revision the supervisor read,
//!    with no marker set or dropped; a new blueprint joins the scope.
//!
//! The state sits behind one lock from the permit through the make
//! ([`Rules::hold`]): forge.sock serves several connections at once, and
//! the count and the dedupe hold across all of them.
//!
//! The parity of each relay check with its test here is in
//! docs/specs/2026-12-22-forge-relay-rules.md.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::sync::{Mutex, MutexGuard};

use tehas_adapter_api::frame::Item;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::approval::used_mark_of;
use tehas_core::text::{has_marker, is_refused_unseen, masked, posted};
use tehas_ports as p;
use tehas_ports::{
    AccountKind, Blueprint, BlueprintHit, BlueprintNo, CommentId, Depth, Got, MarkerEdit,
    NewBlueprint, Outcome, Posted, Refusal, Revision, Sent, Took, WebLink, Within,
};

/// The most writes one cycle makes, on every write port together.
pub const MAX_WRITES: usize = 50;

/// How long after its arrival the calls of a write may run, in seconds:
/// the container's wait of 120 less what the answer's way back takes.
pub const ANSWER_BY: i64 = 110;

/// The least of that a write is begun with, in seconds: the write and the
/// look whether it was made.
pub const LEAST: i64 = 60;

/// The hits a search for an open whose end is not known reads.
const HITS: u32 = 20;

/// A blueprint write as the rules planned it, its text as it is posted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Write {
    Open {
        title: String,
        body: String,
    },
    Edit {
        no: BlueprintNo,
        title: Option<String>,
        body: Option<String>,
    },
    Comment {
        no: BlueprintNo,
        body: String,
    },
}

impl Write {
    /// The op the scope reads it as.
    pub fn op(&self) -> Op {
        match self {
            Write::Open { .. } => Op::Open,
            Write::Edit { no, .. } => Op::Edit(no.get()),
            Write::Comment { no, .. } => Op::Comment(no.get()),
        }
    }
}

/// A write as the scope reads it: a blueprint's op and its number, or a
/// write of another port, which the count alone holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Open,
    Edit(u64),
    Comment(u64),
    Other,
}

/// Why a write is not made: one for each refusal of the relay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The posted text holds a marker.
    Marker,
    /// The posted text reads as a used approval mark.
    UsedMark,
    /// An edit with neither a title nor a body.
    NoText,
    /// The cycle has made [`MAX_WRITES`].
    Spent,
    /// A comment on an issue neither the cycle's nor one it created.
    CommentScope,
    /// An edit of an issue the cycle did not create.
    EditScope,
    /// A read-only run: nothing is written.
    ReadOnly,
    /// Less than [`LEAST`] of the write's time is left.
    Late,
    /// An earlier open of the title may have opened it, and its end is
    /// not known.
    Held,
    /// The arguments do not read as the method's.
    Unread,
    /// A merge the instance's setting does not allow.
    MergeSetting,
    /// A merge the repository's file does not ask for.
    MergeFile,
    /// A merge neither of the two lets through.
    MergeBoth,
    /// A merge into another branch than the one it is allowed for.
    MergeBase,
    /// A merge of a pull request that is not known as the cycle's own.
    MergeOwn,
}

/// The one grammar for a branch pi-rukas makes for an issue: feature/issue-<n>
/// with an optional slug of up to 80 characters.
pub fn branch_of(issue: u64, b: &str) -> bool {
    let rest = match b.strip_prefix(&format!("feature/issue-{issue}")) {
        Some(r) => r,
        None => return false,
    };
    rest.is_empty()
        || rest.strip_prefix('-').is_some_and(|s| {
            (1..=80).contains(&s.len())
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
}

/// The head branches a cycle of `issue` may merge: lean's one name and the
/// older ones of [`branch_of`], never a name the run reports.
pub fn branch_of_cycle(issue: u64, b: &str) -> bool {
    b == format!("lean/issue-{issue}") || branch_of(issue, b)
}

/// Whether a cycle may merge: settled once, on the host, before its container
/// runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Merging {
    /// Its own pull requests, into this branch alone.
    Into(p::Branch),
    /// None, and which of the two places said no.
    No(Why),
}

impl Merging {
    /// The instance's setting and the repository's file, both needed, for a
    /// merge into `base`, the branch the cycle starts from.
    pub fn of(setting: bool, file: bool, base: p::Branch) -> Merging {
        match (setting, file) {
            (true, true) => Merging::Into(base),
            (false, true) => Merging::No(Why::MergeSetting),
            (true, false) => Merging::No(Why::MergeFile),
            (false, false) => Merging::No(Why::MergeBoth),
        }
    }
}

impl Why {
    /// The outcome the container is answered with.
    pub fn outcome(self) -> Outcome {
        match self {
            Why::Marker | Why::UsedMark | Why::NoText | Why::Unread => {
                Outcome::Refused(Refusal::Invalid)
            }
            Why::Spent
            | Why::CommentScope
            | Why::EditScope
            | Why::MergeSetting
            | Why::MergeFile
            | Why::MergeBoth
            | Why::MergeBase
            | Why::MergeOwn => Outcome::Forbidden,
            Why::ReadOnly => Outcome::Refused(Refusal::ReadOnly),
            Why::Late => Outcome::Unavailable {
                why: p::Passing::Timeout,
                sent: Sent::No,
            },
            Why::Held => Outcome::Refused(Refusal::Exists),
        }
    }

    /// The supervisor's own word beside a `forbidden`: which rule it was.
    pub fn cause(self) -> Option<crate::wire::Cause> {
        use crate::wire::Cause;
        match self {
            Why::Spent => Some(Cause::Spent),
            Why::CommentScope => Some(Cause::CommentScope),
            Why::EditScope => Some(Cause::EditScope),
            Why::MergeSetting => Some(Cause::MergeSetting),
            Why::MergeFile => Some(Cause::MergeFile),
            Why::MergeBoth => Some(Cause::MergeBoth),
            Why::MergeBase => Some(Cause::MergeBase),
            Why::MergeOwn => Some(Cause::MergeOwn),
            _ => None,
        }
    }
}

/// The checks of a blueprint's posted texts: no marker, then no used
/// approval mark. A release before 2.4 posts a used mark: until 3.0 one from a
/// cycle, posted as the bot, would spend a person's approval there.
fn checked(given: &[Option<&str>], texts: &[Option<&str>]) -> Result<(), Why> {
    let unseen = |(given, text): (&Option<&str>, &Option<&str>)| {
        (given.zip(*text)).is_some_and(|(given, text)| is_refused_unseen(given, text))
    };
    if given.iter().zip(texts).any(unseen) {
        return Err(Why::Marker);
    }
    let texts = || texts.iter().flatten();
    if texts().any(|t| has_marker(t)) {
        return Err(Why::Marker);
    }
    if texts().any(|t| used_mark_of(t.trim_start()).is_some()) {
        return Err(Why::UsedMark);
    }
    Ok(())
}

/// An open, planned.
pub fn plan_open(title: &str, body: &str) -> Result<Write, Why> {
    let given = [Some(title), Some(body)];
    let (title, body) = (posted(title), posted(body));
    checked(&given, &[Some(&title), Some(&body)])?;
    Ok(Write::Open { title, body })
}

/// An edit, planned: a title, a body, or both.
pub fn plan_edit(no: BlueprintNo, title: Option<&str>, body: Option<&str>) -> Result<Write, Why> {
    let given = [title, body];
    let (title, body) = (title.map(posted), body.map(posted));
    checked(&given, &[title.as_deref(), body.as_deref()])?;
    if title.is_none() && body.is_none() {
        return Err(Why::NoText);
    }
    Ok(Write::Edit { no, title, body })
}

/// A comment, planned.
pub fn plan_comment(no: BlueprintNo, body: &str) -> Result<Write, Why> {
    let given = [Some(body)];
    let body = posted(body);
    checked(&given, &[Some(&body)])?;
    Ok(Write::Comment { no, body })
}

/// A blueprint write of `method`, its arguments read as the supervisor
/// sends them (`crate::args`): an open's body is its text, and an
/// edit's revision is the supervisor's own read.
pub fn plan_blueprint(method: &str, call: &crate::args::Call) -> Result<Write, Why> {
    use crate::args::Call;
    match (method, call) {
        ("open-blueprint", Call::Args(item)) => {
            let (new,): (NewBlueprint,) = decode(item).map_err(|_| Why::Unread)?;
            match &new.body {
                p::Body::Text(body) => plan_open(&new.title, body),
                p::Body::Summed(_) => Err(Why::Unread),
            }
        }
        ("comment", Call::Args(item)) => {
            let (no, body, _): (BlueprintNo, String, Vec<p::Marker>) =
                decode(item).map_err(|_| Why::Unread)?;
            plan_comment(no, &body)
        }
        ("edit", Call::EditAt { no, title, body }) => {
            plan_edit(*no, title.as_deref(), body.as_deref())
        }
        _ => Err(Why::Unread),
    }
}

/// The arguments of `method`, a write of a session of the factory's own, with
/// every text in them as it goes out: each title, body and comment as `say`
/// gives it, [`posted`] for a cycle and [`masked`] for any other session; the
/// subject of a merge and the words of a label masked, their mentions as they
/// came. A label's name that the mask changes is refused: what it leaves is no
/// name. No marker is refused: a cycle's own spec block rides in a change's
/// body. A method that is not named here is not sent, so one that
/// joins the list goes out only once its texts are looked at.
pub fn told(method: &str, args: &Item, say: fn(&str) -> String) -> Result<Item, Why> {
    fn again<T: serde::Serialize + serde::de::DeserializeOwned>(
        args: &Item,
        write: impl FnOnce(&mut T) -> Result<(), Why>,
    ) -> Result<Item, Why> {
        let mut typed: T = decode(args).map_err(|_| Why::Unread)?;
        write(&mut typed)?;
        encode(&typed).map_err(|_| Why::Unread)
    }
    let whole = |t: &mut String| *t = say(t);
    let some = |t: &mut Option<String>| {
        if let Some(t) = t.as_mut() {
            *t = say(t);
        }
    };
    let body = |b: &mut p::Body| {
        if let p::Body::Text(t) = b {
            *t = say(t);
        }
    };
    fn name(n: &mut p::MarkName) -> Result<(), Why> {
        *n = p::MarkName::new(masked(n.as_str())).map_err(|_| Why::Unread)?;
        Ok(())
    }
    match method {
        "open-blueprint" => again(args, |(new,): &mut (NewBlueprint,)| {
            whole(&mut new.title);
            body(&mut new.body);
            Ok(())
        }),
        "comment" => again(
            args,
            |(_, text, _): &mut (BlueprintNo, String, Vec<p::Marker>)| {
                whole(text);
                Ok(())
            },
        ),
        "edit" => again(
            args,
            |(_, title, text, _, _): &mut (
                BlueprintNo,
                Option<String>,
                Option<String>,
                MarkerEdit,
                Revision,
            )| {
                some(title);
                some(text);
                Ok(())
            },
        ),
        "open-change" => again(args, |(new,): &mut (p::NewChange,)| {
            whole(&mut new.title);
            body(&mut new.body);
            Ok(())
        }),
        "edit-change" => again(
            args,
            |(_, title, text, _): &mut (
                p::ChangeNo,
                Option<String>,
                Option<String>,
                MarkerEdit,
            )| {
                some(title);
                some(text);
                Ok(())
            },
        ),
        "comment-change" => again(
            args,
            |(_, text, _): &mut (p::ChangeNo, String, Vec<p::Marker>)| {
                whole(text);
                Ok(())
            },
        ),
        "merge-as" => again(
            args,
            |(_, _, _, _, subject, _): &mut (
                p::ChangeNo,
                p::CommitId,
                p::Branch,
                p::MergeHow,
                Option<String>,
                bool,
            )| {
                *subject = subject.as_deref().map(masked);
                Ok(())
            },
        ),
        "ensure-mark" => again(args, |(spec,): &mut (p::MarkSpec,)| {
            name(&mut spec.name)?;
            spec.about = spec.about.as_deref().map(masked);
            Ok(())
        }),
        // A label that is not there is made by some sites as it is set.
        "mark" | "unmark" => again(args, |(_, mark): &mut (p::TicketKey, p::Mark)| match mark {
            p::Mark::Project(own) => name(own),
            _ => Ok(()),
        }),
        // A number and a yes or no.
        "set-draft" => Ok(args.clone()),
        _ => Err(Why::Unread),
    }
}

/// Whether the rules hold the calls of a session: a cycle's.
pub fn ruled(scope: Option<p::Scope>) -> bool {
    scope == Some(p::Scope::Cycle)
}

/// Whether `port` is one of the write ports whose writes the rules hold.
pub fn writes_on(port: Port) -> bool {
    matches!(
        port,
        Port::BlueprintWrites | Port::TicketWrites | Port::CodeHostWrites
    )
}

/// Whether a write of `op` may be made with `run` made: under the count,
/// a comment on the cycle's issue `own` or one it created, an edit on one
/// it created. `created` says whether the op's number is one it created.
pub fn permitted(run: usize, op: Op, own: u64, created: bool) -> Result<(), Why> {
    if run >= MAX_WRITES {
        return Err(Why::Spent);
    }
    match op {
        Op::Open | Op::Other => Ok(()),
        Op::Comment(no) if no == own || created => Ok(()),
        Op::Comment(_) => Err(Why::CommentScope),
        Op::Edit(_) if created => Ok(()),
        Op::Edit(_) => Err(Why::EditScope),
    }
}

/// When the calls of a write that arrived at `arrived` end by. An arrival
/// to come counts as now, so no write is given more than [`ANSWER_BY`].
pub fn ends_by(arrived: i64, now: i64) -> i64 {
    arrived.min(now).saturating_add(ANSWER_BY)
}

/// Whether a write that ends by `until` may be begun at `now`.
pub fn in_time(until: i64, now: i64) -> bool {
    until.saturating_sub(now) >= LEAST
}

/// What a search for an open whose end is not known found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// The factory's own open of it.
    Ours,
    /// None, and no more hits: not made.
    None,
    /// A read that cannot tell.
    Cannot,
}

/// What a second open of a title whose first open's end is not known does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settle {
    /// Answer with the first open's issue, and write nothing.
    Answer,
    /// Refuse it, and write nothing.
    Held,
}

/// The second open's way, by what the search found. One not found may still
/// land, and no cycle waits for a site's settle time: it is never opened
/// again in that cycle.
pub fn settle(found: Found) -> Settle {
    match found {
        Found::Ours => Settle::Answer,
        Found::None | Found::Cannot => Settle::Held,
    }
}

/// Which issues a cycle's writes may touch, how many it has made, and the
/// opens whose end is not known.
#[derive(Debug, Default)]
pub struct State {
    /// The cycle's own issue.
    pub own: u64,
    /// The issues it created.
    pub created: HashSet<u64>,
    /// The pull requests that are its own: those it opened through forge.sock,
    /// in this attempt or an earlier one, and the one it continues.
    pub changes: HashSet<u64>,
    /// The writes made so far.
    pub run: usize,
    /// The opens whose end is not known, by their posted title.
    pub unknown: HashMap<String, Unknown>,
}

/// An open whose end is not known: its posted body and when it was asked.
#[derive(Clone, Debug)]
pub struct Unknown {
    pub body: String,
    pub since: i64,
}

impl State {
    pub fn new(own: u64) -> State {
        State {
            own,
            ..State::default()
        }
    }

    /// Whether a write of `op` may be made now.
    pub fn permits(&self, op: Op) -> Result<(), Why> {
        let created = match op {
            Op::Edit(no) | Op::Comment(no) => self.created.contains(&no),
            Op::Open | Op::Other => false,
        };
        permitted(self.run, op, self.own, created)
    }

    /// The checks between the plan and the make, in the relay's order:
    /// the scope, the read-only run, the time; then the write counted.
    pub fn admit(&mut self, op: Op, read_only: bool, until: i64, now: i64) -> Result<(), Why> {
        self.permits(op)?;
        if read_only {
            return Err(Why::ReadOnly);
        }
        if !in_time(until, now) {
            return Err(Why::Late);
        }
        self.run += 1;
        Ok(())
    }

    /// The count of the write last admitted given back, the state held since:
    /// for one the upstream refused because it does not know its scope word,
    /// with nothing of it sent on. Every other end of a write keeps its count.
    pub fn uncount(&mut self) {
        self.run = self.run.saturating_sub(1);
    }
}

/// One cycle's rules: its state, and whether its run writes nothing.
#[derive(Debug)]
pub struct Rules {
    state: Mutex<State>,
    read_only: bool,
    merging: Merging,
}

impl Rules {
    /// The rules of the cycle of issue `own`, which may merge nothing
    /// ([`Rules::merging`]). `read_only` is the run's own answer, taken once
    /// where the supervisor stands up.
    pub fn new(own: u64, read_only: bool) -> Rules {
        Rules {
            state: Mutex::new(State::new(own)),
            read_only,
            merging: Merging::No(Why::MergeBoth),
        }
    }

    /// The same rules with what the cycle may merge, `own` the pull requests
    /// the host knows as its own at the start.
    pub fn merging(self, merging: Merging, own: impl IntoIterator<Item = u64>) -> Rules {
        let mut state = self.state;
        if let Ok(state) = state.get_mut() {
            state.changes.extend(own);
        }
        Rules {
            state,
            merging,
            ..self
        }
    }

    /// Whether the cycle may ask the merge `args` of [`crate::lend::MERGE`]:
    /// whether it may merge at all, then the base it names, then whose the
    /// pull request is.
    pub fn may_merge(&self, state: &State, args: &Item) -> Result<(), Why> {
        let into = match &self.merging {
            Merging::Into(base) => base,
            Merging::No(why) => return Err(*why),
        };
        let write = crate::merges::write_of(args);
        let Some(p::Write::MergeAs { no, base, .. }) = write else {
            return Err(Why::Unread);
        };
        if base != *into {
            return Err(Why::MergeBase);
        }
        if !state.changes.contains(&no.get()) {
            return Err(Why::MergeOwn);
        }
        Ok(())
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// The state, held from a write's permit through its make. A lock a
    /// panic left is refused: its count is not known.
    pub fn hold(&self) -> Result<MutexGuard<'_, State>, Outcome> {
        self.state.lock().map_err(|_| Outcome::Forbidden)
    }

    /// The state where no write holds it now; None where one does, or where
    /// a panic left it.
    pub fn free(&self) -> Option<MutexGuard<'_, State>> {
        self.state.try_lock().ok()
    }
}

/// What a blueprint write is made through: the blueprint-writes handle's
/// five calls the rules ask.
pub trait Writer {
    fn open(&mut self, new: &NewBlueprint) -> Got<Posted<BlueprintNo>>;
    /// The edit at `since`, no marker set or dropped.
    fn edit(
        &mut self,
        no: BlueprintNo,
        title: Option<&str>,
        body: Option<&str>,
        since: &Revision,
    ) -> Got<WebLink>;
    /// A comment with no marker.
    fn comment(&mut self, no: BlueprintNo, body: &str) -> Got<Posted<CommentId>>;
    fn blueprint(&mut self, no: BlueprintNo, depth: Depth) -> Got<Blueprint>;
    /// The open blueprints whose title holds `title`, the first `first`.
    fn search(&mut self, title: &str, first: NonZeroU32) -> Got<Took<BlueprintHit>>;
}

/// A port's blueprint-writes handle as a [`Writer`].
pub struct Through<'a>(pub &'a mut dyn p::BlueprintWrites);

impl Writer for Through<'_> {
    fn open(&mut self, new: &NewBlueprint) -> Got<Posted<BlueprintNo>> {
        self.0.open(new)
    }
    fn edit(
        &mut self,
        no: BlueprintNo,
        title: Option<&str>,
        body: Option<&str>,
        since: &Revision,
    ) -> Got<WebLink> {
        self.0.edit(no, title, body, &MarkerEdit::default(), since)
    }
    fn comment(&mut self, no: BlueprintNo, body: &str) -> Got<Posted<CommentId>> {
        self.0.comment(no, body, &[])
    }
    fn blueprint(&mut self, no: BlueprintNo, depth: Depth) -> Got<Blueprint> {
        self.0.blueprint(no, depth)
    }
    fn search(&mut self, title: &str, first: NonZeroU32) -> Got<Took<BlueprintHit>> {
        self.0.search(title, Within::Titles, Some(true), first)
    }
}

/// The answer of a blueprint write made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Made {
    Opened(Got<Posted<BlueprintNo>>),
    Edited(Got<WebLink>),
    Commented(Got<Posted<CommentId>>),
}

impl Made {
    /// Whether the write was made.
    pub fn is_ok(&self) -> bool {
        self.failed().is_none()
    }

    /// Why the write was not made, or may not have been.
    pub fn failed(&self) -> Option<&Outcome> {
        match self {
            Made::Opened(got) => got.as_ref().err(),
            Made::Edited(got) => got.as_ref().err(),
            Made::Commented(got) => got.as_ref().err(),
        }
    }

    /// The answer as the profile's item, the host's own form of it.
    pub fn item(&self) -> Option<Item> {
        match self {
            Made::Opened(got) => encode(got).ok(),
            Made::Edited(got) => encode(got).ok(),
            Made::Commented(got) => encode(got).ok(),
        }
    }
}

/// The site may have taken a write that did not answer as made.
pub fn maybe_sent(e: &Outcome) -> bool {
    matches!(
        e,
        Outcome::Unavailable {
            sent: Sent::Maybe,
            ..
        } | Outcome::Unread(_)
    )
}

/// `write` made through `w` at `now`; a new blueprint joins the scope.
pub fn make(w: &mut dyn Writer, write: &Write, state: &mut State, now: i64) -> Made {
    match write {
        Write::Open { title, body } => Made::Opened(open(w, title, body, state, now)),
        Write::Comment { no, body } => Made::Commented(w.comment(*no, body)),
        Write::Edit { no, title, body } => {
            let read = match w.blueprint(*no, Depth::Cut { notes: 0 }) {
                Ok(read) => read,
                // Not edited: the edit was never sent.
                Err(Outcome::Unavailable { why, .. }) => {
                    return Made::Edited(Err(Outcome::Unavailable {
                        why,
                        sent: Sent::No,
                    }))
                }
                Err(e) => return Made::Edited(Err(e)),
            };
            Made::Edited(w.edit(*no, title.as_deref(), body.as_deref(), &read.revision))
        }
    }
}

fn open(
    w: &mut dyn Writer,
    title: &str,
    body: &str,
    state: &mut State,
    now: i64,
) -> Got<Posted<BlueprintNo>> {
    if let Some(first) = state.unknown.get(title).cloned() {
        let (found, posted) = opened(w, title, &first.body, first.since, state);
        match settle(found) {
            Settle::Answer => {
                if let Some(posted) = posted {
                    state.created.insert(posted.id.get());
                    state.unknown.remove(title);
                    return Ok(posted);
                }
                return Err(Why::Held.outcome());
            }
            Settle::Held => return Err(Why::Held.outcome()),
        }
    }
    let new = NewBlueprint {
        title: title.to_string(),
        body: p::Body::Text(body.to_string()),
        markers: Vec::new(),
    };
    match w.open(&new) {
        Ok(posted) => {
            state.created.insert(posted.id.get());
            Ok(posted)
        }
        Err(e) if maybe_sent(&e) => match opened(w, title, body, now, state) {
            (Found::Ours, Some(posted)) => {
                state.created.insert(posted.id.get());
                Ok(posted)
            }
            // A list that answers without ours settles nothing either:
            // the index lags a write the site may have taken.
            _ => {
                state.unknown.insert(
                    title.to_string(),
                    Unknown {
                        body: body.to_string(),
                        since: now,
                    },
                );
                Err(e)
            }
        },
        Err(e) => Err(e),
    }
}

/// Whether an open the site may have taken is there: an open issue with
/// `title` and `body`, made since `since` and not one the cycle has
/// already, by the factory's own account. A person's copy is not ours; an
/// account the site does not vouch for, or a read that fails, cannot tell.
fn opened(
    w: &mut dyn Writer,
    title: &str,
    body: &str,
    since: i64,
    state: &State,
) -> (Found, Option<Posted<BlueprintNo>>) {
    let first = NonZeroU32::new(HITS).unwrap_or(NonZeroU32::MIN);
    let Ok(hits) = w.search(title, first) else {
        return (Found::Cannot, None);
    };
    for hit in hits.items.iter().filter(|h| h.title == title) {
        if state.created.contains(&hit.no.get()) {
            continue;
        }
        // Its whole body: a cut one would match nothing.
        let Ok(b) = w.blueprint(
            hit.no,
            Depth::Last {
                notes: NonZeroU32::MIN,
            },
        ) else {
            return (Found::Cannot, None);
        };
        let fresh = b.created.secs() >= since.saturating_sub(60);
        if !(fresh && b.body.trim_end() == body.trim_end()) {
            continue;
        }
        match b.author.as_ref().map(|a| a.kind) {
            Some(AccountKind::Ours) => return (Found::Ours, Some(Posted::new(hit.no, b.link))),
            Some(AccountKind::Person) => continue,
            _ => return (Found::Cannot, None),
        }
    }
    if hits.more {
        (Found::Cannot, None)
    } else {
        (Found::None, None)
    }
}

#[cfg(test)]
mod tests;

#[cfg(any(kani, test))]
mod proofs;
