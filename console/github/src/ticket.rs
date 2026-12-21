//! The tickets port's reads past an issue's digest: one ticket to the depth
//! asked, a history of every kind of event, a ticket's parts, and the list
//! a filter takes. Each is a GraphQL question paged here, to the whole or
//! one past the bound, and answered in the ports' types.
//!
//! gh says nothing of a question GitHub refused but that it failed, so a
//! question about one issue that fails that way is settled by the issue's
//! REST read: not there, or a pull request, is `NotFound`.

use std::num::NonZeroU32;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

use crate::corpus::Vars;
use crate::items::PER_QUESTION;
use crate::tickets::{account, number, take, Bot};
use crate::{gh, markers, table, ForgeError, GitHub};
use tehas_ports::{
    Account, At, Blocker, BlockerState, Bound, ChangeNo, CloseReason, Closer, CommitId, Depth,
    EventId, Filter, Got, Happened, HappenedKind, Item, ItemName, Mark, MarkHeld, MarkId, Outcome,
    Part, ProjectName, Ref, Refusal, Revision, TargetId, TargetName, Ticket, TicketDigest,
    TicketEvent, TicketKey, TicketState, Took, Unread, WebLink, Whole, Window, ALL_MAX,
};

pub(crate) const MALFORMED: Outcome = Outcome::Unread(Unread::Malformed);
pub(crate) const INCONSISTENT: Outcome = Outcome::Unread(Unread::Inconsistent);
pub(crate) const CUT: Outcome = Outcome::Unread(Unread::Cut);

/// How many characters of a ticket's text `Depth::Cut` keeps, as the ports'
/// fake cuts it.
pub const CUT_TEXT: usize = 200;

/// The most pages one read asks for after its first, a hundred items each.
/// A list longer than that is `Unread(Cut)`.
pub(crate) const PAGES_MAX: usize = 100;

/// An account, with the user id the vouch reads beside every login.
pub(crate) const ACTOR: &str =
    "__typename login ...on User { databaseId } ...on Bot { databaseId }";

const ASSIGNEE: &str =
    "assignee { __typename ...on User { login databaseId } ...on Bot { login databaseId } }";

const CLOSER: &str = "stateReason closer { __typename ...on PullRequest { number merged url repository { databaseId nameWithOwner } } ...on Commit { oid } }";

const BLOCKING: &str = "blockingIssue { number repository { databaseId nameWithOwner } }";

/// An issue another names: a part, a blocker.
pub(crate) const NAMED: &str = "number state repository { databaseId nameWithOwner }";

/// Each kind of event the history reads: the ports' kind, GitHub's item
/// type, its node, and the fields asked of it beside its time and actor.
const EVENTS: [(HappenedKind, &str, &str, &str); 14] = [
    (
        HappenedKind::Marked,
        "LABELED_EVENT",
        "LabeledEvent",
        // The label's id beside its name: a mark renamed keeps its old id,
        // and a caller that pins a mark reads the event's id against the pin.
        // The event's own id before it. The label events' REST read
        // (`mark_events`) gives its node id, the same text where GitHub
        // gives the current form of id, as recorded on tehas-app
        // (`tests/recorded/issue-2824`). An older repository's legacy ids
        // may differ between the two reads.
        "id label { id name }",
    ),
    (
        HappenedKind::Unmarked,
        "UNLABELED_EVENT",
        "UnlabeledEvent",
        "id label { id name }",
    ),
    (
        HappenedKind::Assigned,
        "ASSIGNED_EVENT",
        "AssignedEvent",
        ASSIGNEE,
    ),
    (
        HappenedKind::Unassigned,
        "UNASSIGNED_EVENT",
        "UnassignedEvent",
        ASSIGNEE,
    ),
    (
        HappenedKind::Targeted,
        "MILESTONED_EVENT",
        "MilestonedEvent",
        "milestoneTitle",
    ),
    (
        HappenedKind::Targeted,
        "DEMILESTONED_EVENT",
        "DemilestonedEvent",
        "milestoneTitle",
    ),
    (
        HappenedKind::Retitled,
        "RENAMED_TITLE_EVENT",
        "RenamedTitleEvent",
        "previousTitle currentTitle",
    ),
    (HappenedKind::Closed, "CLOSED_EVENT", "ClosedEvent", CLOSER),
    (
        HappenedKind::Reopened,
        "REOPENED_EVENT",
        "ReopenedEvent",
        "",
    ),
    (
        HappenedKind::Kind,
        "ISSUE_TYPE_ADDED_EVENT",
        "IssueTypeAddedEvent",
        "issueType { name }",
    ),
    (
        HappenedKind::Kind,
        "ISSUE_TYPE_CHANGED_EVENT",
        "IssueTypeChangedEvent",
        "issueType { name }",
    ),
    (
        HappenedKind::Kind,
        "ISSUE_TYPE_REMOVED_EVENT",
        "IssueTypeRemovedEvent",
        "",
    ),
    (
        HappenedKind::BlockerAdded,
        "BLOCKED_BY_ADDED_EVENT",
        "BlockedByAddedEvent",
        BLOCKING,
    ),
    (
        HappenedKind::BlockerRemoved,
        "BLOCKED_BY_REMOVED_EVENT",
        "BlockedByRemovedEvent",
        BLOCKING,
    ),
];

/// The events that read as `Happened::Unknown` when GitHub leaves out what
/// they name: an account that is gone, a milestone not the issue's now, an
/// issue type or a blocking issue that is gone.
const MAY_BE_UNKNOWN: [&str; 7] = [
    "AssignedEvent",
    "UnassignedEvent",
    "MilestonedEvent",
    "IssueTypeAddedEvent",
    "IssueTypeChangedEvent",
    "BlockedByAddedEvent",
    "BlockedByRemovedEvent",
];

/// A question of one issue of the repository, named `name`. `asks` uses
/// `$cursor`, and `$types` when `typed`: the item types of a history.
fn of_issue(name: &str, asks: &str, typed: bool) -> String {
    let types = if typed { TYPES_VAR } else { "" };
    format!("query {name}($owner: String!, $name: String!, $number: Int!, $cursor: String{types}) {{ repository(owner: $owner, name: $name) {{ databaseId issue(number: $number) {{ number {asks} }} }} }}")
}

/// The declaration of the item types a history asks.
pub(crate) const TYPES_VAR: &str = ", $types: [IssueTimelineItemsItemType!]!";

/// The question of the first page of a ticket's history, the oldest first
/// for a whole read, the newest for the last n, beside what else the
/// ticket holds; and its later pages, alone.
fn history_question(window: Window, first: bool) -> String {
    let (name, page) = match (window, first) {
        (Window::Whole(_), true) => (
            "IssueFirstWhole",
            format!("{} {}", beside(), events(window)),
        ),
        (Window::Last(_), true) => ("IssueFirstLast", format!("{} {}", beside(), events(window))),
        (Window::Whole(_), false) => ("IssueEvents", events(window)),
        (Window::Last(_), false) => ("IssueEventsLast", events(window)),
    };
    of_issue(name, &page, true)
}

/// The question of what a ticket holds beside its history, when no history
/// is read.
fn first_question() -> String {
    of_issue("IssueFirst", &beside(), false)
}

/// The question of a page of a ticket's parts.
fn parts_question() -> String {
    of_issue("IssueParts", &parts(true), false)
}

/// The question of what a ticket waits on.
fn blockers_question() -> String {
    of_issue("IssueBlockers", &blocked_by(true), false)
}

/// The question of a page of the changes that name a ticket.
fn mentions_question() -> String {
    of_issue("IssueMentions", &mentions(true), false)
}

/// The events of the item types `$types` holds, a page of them: the oldest
/// first for a whole read, the newest for the last n. A milestone's event
/// names its title alone, so the issue's milestone is asked beside it; one
/// this read cannot name is `Unknown`.
fn events(window: Window) -> String {
    format!("milestone {{ number title }} {}", timeline(window, true))
}

/// GitHub's item types of the kinds asked, or of every kind: in the order
/// of [`EVENTS`]. `Unknown` asks every event that can read as it. Empty
/// when GitHub has no event of those kinds.
pub(crate) fn item_types(kinds: Option<&[HappenedKind]>) -> Vec<&'static str> {
    EVENTS
        .iter()
        .filter(|(k, _, node, _)| {
            kinds.is_none_or(|ks| {
                ks.contains(k)
                    || (ks.contains(&HappenedKind::Unknown) && MAY_BE_UNKNOWN.contains(node))
            })
        })
        .map(|(_, ty, _, _)| *ty)
        .collect()
}

/// The fields `$types` asks a history page with: the item types of the
/// kinds asked, as [`item_types`] names them.
pub(crate) fn types_of(kinds: Option<&[HappenedKind]>) -> Vars {
    let mut vars = Vars::default();
    vars.list("types", &item_types(kinds));
    vars
}

/// The page of events of the item types `$types` holds, without the
/// milestone: from `$cursor` when `paged`, else the first page alone, for
/// a question whose `$cursor` pages something else. Every kind's fields
/// are asked; GitHub answers the types asked alone.
pub(crate) fn timeline(window: Window, paged: bool) -> String {
    let nodes: Vec<String> = EVENTS
        .iter()
        .map(|(_, _, node, fields)| {
            format!("... on {node} {{ createdAt actor {{ {ACTOR} }} {fields} }}")
        })
        .collect();
    // A first page alone says how many there are, so a page cut short
    // without a word is seen.
    let count = if paged { "" } else { "totalCount " };
    let (page, info) = match (window, paged) {
        (Window::Whole(_), true) => ("first: 100, after: $cursor", "hasNextPage endCursor"),
        (Window::Whole(_), false) => ("first: 100", "hasNextPage endCursor"),
        (Window::Last(_), true) => ("last: 100, before: $cursor", "hasPreviousPage startCursor"),
        (Window::Last(_), false) => ("last: 100", "hasPreviousPage startCursor"),
    };
    format!(
        "events: timelineItems(itemTypes: $types, {page}) {{ {count}pageInfo {{ {info} }} nodes {{ __typename {} }} }}",
        nodes.join(" ")
    )
}

/// The changes that name the issue, a page of them, from `$cursor` when
/// `paged`.
pub(crate) fn mentions(paged: bool) -> String {
    let after = if paged { ", after: $cursor" } else { "" };
    format!("mentions: timelineItems(itemTypes: [CROSS_REFERENCED_EVENT], first: 100{after}) {{ totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ __typename ... on CrossReferencedEvent {{ source {{ __typename ...on PullRequest {{ number repository {{ databaseId nameWithOwner }} }} }} }} }} }}")
}

/// The issue's parts, a page of them, from `$cursor` when `paged`.
pub(crate) fn parts(paged: bool) -> String {
    let after = if paged { ", after: $cursor" } else { "" };
    format!("subIssues(first: 100{after}) {{ totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ {NAMED} }} }}")
}

/// The issue's newest close, what `Ticket.closer` is read from.
pub(crate) fn closes() -> String {
    format!("closes: timelineItems(itemTypes: [CLOSED_EVENT], last: 1) {{ nodes {{ __typename ... on ClosedEvent {{ createdAt actor {{ {ACTOR} }} {CLOSER} }} }} }}")
}

/// What the issue waits on, whole up to a hundred: past that the ticket is
/// `Unread(Cut)`. GitHub holds no more than fifty. From `$cursor` when
/// `paged`, which a question of one issue declares and must use.
pub(crate) fn blocked_by(paged: bool) -> String {
    let after = if paged { ", after: $cursor" } else { "" };
    format!("blockedBy(first: 100{after}) {{ totalCount nodes {{ {NAMED} }} }}")
}

/// What a ticket holds beside its REST digest and its history: its newest
/// close, what it waits on, its parts, the changes that name it and the
/// ticket it is a part of, which the REST read leaves out where there is
/// none.
fn beside() -> String {
    format!(
        "{} {} {} {} {PARENT}",
        closes(),
        blocked_by(true),
        parts(true),
        mentions(true)
    )
}

/// The list question: the repository's issues, oldest filed first, a page
/// of them, each with what its digest holds. The states, the labels and
/// the milestone number are GitHub's filter, which only narrows: every
/// ticket is held to the caller's filter again. One not given is no filter.
fn listed() -> String {
    format!("query IssueList($owner: String!, $name: String!, $cursor: String, $states: [IssueState!], $labels: [String!], $milestone: String) {{ repository(owner: $owner, name: $name) {{ databaseId issues(first: 100, after: $cursor, orderBy: {{field: CREATED_AT, direction: ASC}}, filterBy: {{states: $states, labels: $labels, milestoneNumber: $milestone}}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ {} }} }} }} }}", digest_fields())
}

/// What an issue's digest is read from, as [`GitHub::digest_from`] reads
/// a [`Node`].
pub(crate) fn digest_fields() -> String {
    format!("number title body state stateReason url createdAt updatedAt author {{ {ACTOR} }} authorAssociation issueType {{ name }} milestone {{ number title }} labels(first: 100) {{ totalCount nodes {{ id name }} }} {PARENT}")
}

/// The ticket an issue is a part of, if any.
const PARENT: &str = "parent { number repository { databaseId nameWithOwner } }";

/// The question of the ticket each issue is a part of, a slot a number.
fn parents_question() -> String {
    format!(
        "query IssueParents($owner: String!, $name: String!{}) {{ repository(owner: $owner, name: $name) {{ databaseId{} }} }}",
        crate::corpus::slot_vars(),
        crate::corpus::slotted("issue", &format!("number {PARENT}"))
    )
}

/// The documents this module sends.
pub(crate) fn corpus() -> Vec<String> {
    let whole = Window::Whole(Bound::from(NonZeroU32::MIN));
    let last = Window::Last(NonZeroU32::MIN);
    vec![
        first_question(),
        history_question(whole, true),
        history_question(last, true),
        history_question(whole, false),
        history_question(last, false),
        parts_question(),
        blockers_question(),
        mentions_question(),
        listed(),
        parents_question(),
        paged_search_question(),
        search_question(false),
        search_question(true),
    ]
}

#[derive(Deserialize)]
pub(crate) struct Who {
    #[serde(rename = "__typename")]
    is: Option<String>,
    login: Option<String>,
    #[serde(rename = "databaseId")]
    id: Option<u64>,
}

impl Who {
    pub(crate) fn account(&self, bot: Option<&Bot>) -> Option<Account> {
        let facts = gh::Facts {
            id: self.id,
            kind: self.is.clone(),
        };
        account(self.login.as_deref()?, &facts, bot)
    }
}

#[derive(Deserialize)]
pub(crate) struct Name {
    pub(crate) name: String,
    /// The site's id of the named thing, when the question asked it.
    #[serde(default)]
    pub(crate) id: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Milestone {
    number: u64,
    title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repo {
    #[serde(rename = "databaseId")]
    database_id: Option<u64>,
    name_with_owner: String,
}

/// An issue or a pull request another item names.
#[derive(Deserialize)]
pub(crate) struct Named {
    #[serde(rename = "__typename")]
    is: Option<String>,
    number: Option<u64>,
    state: Option<String>,
    merged: Option<bool>,
    url: Option<String>,
    oid: Option<String>,
    repository: Option<Repo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Info {
    pub(crate) has_next_page: Option<bool>,
    end_cursor: Option<String>,
    pub(crate) has_previous_page: Option<bool>,
    start_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Page<T> {
    pub(crate) total_count: Option<u64>,
    pub(crate) page_info: Option<Info>,
    pub(crate) nodes: Vec<Option<T>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Event {
    #[serde(rename = "__typename")]
    pub(crate) is: String,
    /// The event's own id, where the question asked it.
    id: Option<String>,
    pub(crate) created_at: Option<String>,
    pub(crate) actor: Option<Who>,
    pub(crate) label: Option<Name>,
    assignee: Option<Who>,
    milestone_title: Option<String>,
    previous_title: Option<String>,
    current_title: Option<String>,
    state_reason: Option<String>,
    /// None where the answer holds no closer at all, which a close's never
    /// does: an empty one is a close by hand.
    #[serde(default, deserialize_with = "given")]
    closer: Option<Option<Named>>,
    issue_type: Option<Name>,
    blocking_issue: Option<Named>,
    source: Option<Named>,
}

/// One issue's answer: the parts of it the question asked.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    milestone: Option<Milestone>,
    events: Option<Page<Event>>,
    closes: Option<Page<Event>>,
    mentions: Option<Page<Event>>,
    sub_issues: Option<Page<Named>>,
    blocked_by: Option<Page<Named>>,
    /// None where the question did not ask it; `Some(None)` for a ticket
    /// that is a part of none.
    #[serde(default, deserialize_with = "given")]
    parent: Option<Option<Named>>,
}

/// An issue of the parents' question.
#[derive(Deserialize)]
struct Parented {
    number: Option<u64>,
    #[serde(default, deserialize_with = "given")]
    parent: Option<Option<Named>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Node {
    pub(crate) number: Option<u64>,
    pub(crate) title: String,
    /// The text, markers in; the revision sums it with the title.
    pub(crate) body: String,
    state: String,
    state_reason: Option<String>,
    pub(crate) url: String,
    created_at: String,
    updated_at: String,
    pub(crate) author: Option<Who>,
    /// How its author stands to the project, as the site records it with
    /// the item: the answer of the standing asked beside the author node.
    /// An answer that carries no word is the site not saying.
    #[serde(default)]
    author_association: Option<String>,
    issue_type: Option<Name>,
    pub(crate) milestone: Option<Milestone>,
    pub(crate) labels: Page<Name>,
    #[serde(deserialize_with = "present")]
    parent: Option<Named>,
}

/// What the issue's REST read holds beside its digest. Each is there in
/// every issue, empty or not: an answer without one is no issue.
#[derive(Deserialize)]
struct Rest {
    #[serde(deserialize_with = "present")]
    body: Option<String>,
    assignees: Vec<RestUser>,
    #[serde(deserialize_with = "present")]
    closed_at: Option<String>,
}

/// A field that may be empty and may not be left out.
pub(crate) fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

/// A field that says whether it was there: `Some(None)` for an empty one.
pub(crate) fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct RestUser {
    login: Option<String>,
    id: Option<u64>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

/// The part of an answer at `at`, its accounts vouched, in the type asked.
/// An answer that is not that is `Unread(Malformed)`.
fn part<T: DeserializeOwned>(out: &str, at: &str) -> Got<T> {
    let mut all: serde_json::Value = serde_json::from_str(out.trim()).map_err(|_| MALFORMED)?;
    tehas_core::accounts::vouch(&mut all);
    let part = all.pointer_mut(at).map(std::mem::take).ok_or(MALFORMED)?;
    serde_json::from_value(part).map_err(|_| MALFORMED)
}

pub(crate) fn time(iso: &str) -> Got<At> {
    tehas_core::time::from_iso(iso)
        .map(At::new)
        .ok_or(MALFORMED)
}

/// The pages of one list, by the cursors GitHub hands back.
#[derive(Default)]
pub(crate) struct Pages {
    seen: Vec<String>,
    back: bool,
}

impl Pages {
    /// The pages of a list read forward, or back from its end.
    pub(crate) fn new(back: bool) -> Self {
        Pages {
            seen: Vec::new(),
            back,
        }
    }

    /// The cursor of the page after this one, None after the last. A page
    /// that does not say whether there is more, or says so with no cursor
    /// or one already used, is `Unread(Inconsistent)`. Past `PAGES_MAX`
    /// cursors the list is `Unread(Cut)`.
    pub(crate) fn next(&mut self, info: Option<Info>) -> Got<Option<String>> {
        match self.after(info)? {
            None => Ok(None),
            Some(cursor) => self.turn(cursor, PAGES_MAX)?.ok_or(CUT).map(Some),
        }
    }

    /// The cursor of the page after this one as the page says it, None
    /// after the last: `Unread(Inconsistent)` where it does not say whether
    /// there is more, or says so with no cursor.
    pub(crate) fn after(&self, info: Option<Info>) -> Got<Option<String>> {
        let info = info.ok_or(INCONSISTENT)?;
        let (more, cursor) = match self.back {
            true => (info.has_previous_page, info.start_cursor),
            false => (info.has_next_page, info.end_cursor),
        };
        match more.ok_or(INCONSISTENT)? {
            false => Ok(None),
            true => cursor.map(Some).ok_or(INCONSISTENT),
        }
    }

    /// Turns to the page at `cursor`: `Unread(Inconsistent)` for a cursor
    /// already used, None without turning once `most` cursors are used.
    pub(crate) fn turn(&mut self, cursor: String, most: usize) -> Got<Option<String>> {
        if self.seen.contains(&cursor) {
            return Err(INCONSISTENT);
        }
        if self.seen.len() >= most {
            return Ok(None);
        }
        self.seen.push(cursor.clone());
        Ok(Some(cursor))
    }
}

/// Oldest first; of two events in one second an addition before a removal,
/// and of two of one kind the order of the site's answer.
pub(crate) fn order(events: &mut [TicketEvent]) {
    let removal = |e: &TicketEvent| {
        matches!(
            e.what,
            Happened::Unmarked(_) | Happened::Unassigned(_) | Happened::BlockerRemoved(_)
        )
    };
    events.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| removal(a).cmp(&removal(b))));
}

fn reason(word: Option<&str>) -> CloseReason {
    match word {
        // No original of a duplicate is asked: it reads as the digest's.
        Some("NOT_PLANNED" | "DUPLICATE") => CloseReason::NotPlanned,
        _ => CloseReason::Done,
    }
}

impl GitHub {
    /// One ticket, to the depth asked: the issue's REST read for its
    /// digest, text, assignees and close, one question for what stands
    /// beside them with the first page of its history, and a question more
    /// for each page past the first.
    pub(crate) fn ticket(
        &mut self,
        key: &TicketKey,
        depth: Depth,
        history: Option<Window>,
    ) -> Got<Ticket> {
        let issue = number(key)?;
        let out = self.issue_answer(issue).map_err(|e| self.visible_or(&e))?;
        let mut digest = self.digest_of(key, &out)?;
        let rest: Rest = part(&out, "")?;
        let window = history.or(depth.history());
        let (question, vars) = match window {
            Some(w) => (history_question(w, true), types_of(None)),
            None => (first_question(), Vars::default()),
        };
        let mut first: Answer = self.ask_issue(issue, &question, &vars, None, false, false)?;

        digest.parent = self.parent_of(first.parent.take())?;
        let closer = self.newest_closer(&digest.state, first.closes.take())?;
        let blockers = self.blockers_from(first.blocked_by.take().ok_or(MALFORMED)?)?;
        let subs = first.sub_issues.take().ok_or(MALFORMED)?;
        let parts = self.parts_from(issue, subs)?;
        let named = first.mentions.take().ok_or(MALFORMED)?;
        let mentioned_by = self.mentions_from(issue, named)?;
        let history = match window {
            None => {
                let mut cut = Took::default();
                cut.more = true;
                cut
            }
            Some(w) => self.pages(issue, None, w, Some(first), false, false)?,
        };

        // `present` refused an answer with no body: None is its null.
        let raw = rest.body.unwrap_or_default();
        let read = markers::read(&raw, key.same_item());
        let text = match depth {
            Depth::Cut { .. } => read.text.chars().take(CUT_TEXT).collect(),
            _ => read.text,
        };
        let closed = rest.closed_at.as_deref().map(time).transpose()?;
        let mut ticket = Ticket::new(digest);
        ticket.text = text;
        ticket.raw = Some(raw);
        ticket.closed = closed;
        ticket.closer = closer;
        ticket.parts = parts;
        ticket.blockers = blockers;
        ticket.assignees = rest
            .assignees
            .iter()
            .filter_map(|u| {
                let facts = gh::Facts {
                    id: u.id,
                    kind: u.kind.clone(),
                };
                account(u.login.as_deref()?, &facts, self.bot.as_ref())
            })
            .collect();
        ticket.markers = read.markers;
        ticket.mentioned_by = mentioned_by;
        ticket.history = history;
        Ok(ticket)
    }

    /// A ticket's history of the kinds asked, or of every kind: the
    /// `Tickets::history` of a read past the marks.
    pub(crate) fn timeline(
        &mut self,
        key: &TicketKey,
        window: Window,
        only: Option<&[HappenedKind]>,
    ) -> Got<Took<TicketEvent>> {
        let issue = number(key)?;
        if item_types(only).is_empty() {
            // GitHub keeps no event of these kinds: the issue's read alone
            // says whether it is there.
            let out = self.issue_answer(issue).map_err(|e| self.visible_or(&e))?;
            if gh::is_pull(&out) {
                return Err(Outcome::NotFound);
            }
            part::<Rest>(&out, "")?;
            return take(Vec::new(), window);
        }
        self.pages(issue, only, window, None, true, true)
    }

    /// The ticket an issue is a part of, from an answer that asked it: one
    /// that left it out is `Unread(Malformed)`.
    fn parent_of(&self, asked: Option<Option<Named>>) -> Got<Option<Ref<TicketKey>>> {
        asked.ok_or(MALFORMED)?.map(|p| self.named(&p)).transpose()
    }

    /// The ticket each issue is a part of, in the order asked: one aliased
    /// question for up to a hundred distinct numbers. A digest read over
    /// REST needs it, since REST leaves `parent_issue_url` out of an issue
    /// that is a part of none, so its absence cannot be told from an answer
    /// cut short.
    pub(crate) fn parents(&mut self, numbers: &[u64]) -> Vec<Got<Option<Ref<TicketKey>>>> {
        let mut got = Vec::with_capacity(numbers.len());
        // A spent budget spends the questions after it: they are not asked.
        let mut spent: Option<Outcome> = None;
        for chunk in numbers.chunks(PER_QUESTION) {
            if let Some(o) = &spent {
                got.extend(chunk.iter().map(|_| Err(o.clone())));
                continue;
            }
            let nodes: Vec<Got<Parented>> =
                self.ask_slots("the parents' question", &parents_question(), chunk);
            if let Some(Err(first @ Outcome::Spent { .. })) = nodes.first() {
                let first = first.clone();
                if nodes.iter().all(|n| n.as_ref().err() == Some(&first)) {
                    spent = Some(first);
                }
            }
            got.extend(chunk.iter().zip(nodes).map(|(n, node)| {
                let node = node?;
                if node.number != Some(*n) {
                    return Err(INCONSISTENT);
                }
                self.parent_of(node.parent)
            }));
        }
        got
    }

    /// A ticket's parts, whole: `Tickets::parts`.
    pub(crate) fn parts(&mut self, key: &TicketKey) -> Got<Whole<Part>> {
        let issue = number(key)?;
        let none = Vars::default();
        let first: Answer = self.ask_issue(issue, &parts_question(), &none, None, true, false)?;
        let subs = first.sub_issues.ok_or(MALFORMED)?;
        Ok(Whole::new(self.parts_from(issue, subs)?))
    }

    /// What a ticket waits on, whole: `Tickets::blockers`, the same read
    /// and rule as `Ticket.blockers`.
    pub(crate) fn blockers(&mut self, key: &TicketKey) -> Got<Whole<Blocker>> {
        let issue = number(key)?;
        let none = Vars::default();
        let first: Answer =
            self.ask_issue(issue, &blockers_question(), &none, None, true, false)?;
        let blocked = first.blocked_by.ok_or(MALFORMED)?;
        Ok(Whole::new(self.blockers_from(blocked)?))
    }

    /// The tickets the filter takes, whole, oldest filed first:
    /// `Tickets::list`. More than `bound` is `Unread(Cut)`. A filter that
    /// names marks goes onto the search, which narrows at the site: the
    /// read is then bounded by the tickets the marks name, not by every
    /// ticket of the project.
    pub(crate) fn list(&mut self, filter: &Filter, bound: Bound) -> Got<Whole<TicketDigest>> {
        no_shapes(filter)?;
        if !filter.carrying_any.is_empty() {
            return self.list_marked(filter, bound);
        }
        let invalid = Outcome::Refused(Refusal::Invalid);
        let mut narrow = Vars::default();
        if let Some(open) = filter.open {
            narrow.list("states", &[if open { "OPEN" } else { "CLOSED" }]);
        }
        let labels = filter
            .carrying
            .iter()
            .map(|m| table::label(m).ok_or(invalid.clone()))
            .collect::<Got<Vec<String>>>()?;
        narrow.list("labels", &labels);
        if let Some(target) = &filter.target {
            let no = target.as_str();
            if no.is_empty() || !no.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid);
            }
            narrow.text("milestone", no);
        }
        let question = listed();

        let mut all: Vec<TicketDigest> = Vec::new();
        let mut pages = Pages::default();
        let mut cursor: Option<String> = None;
        loop {
            let got = self.ask_answer("the list of issues", &question, &narrow, cursor.as_deref());
            let out = self.judged(got, Self::outcome_queue_read)?;
            let page: Page<Node> =
                crate::graphql::part(&out, "/data/repository/issues", (self.now)())?;
            for node in page.nodes {
                let digest = self.digest_from(node.ok_or(INCONSISTENT)?)?;
                if all.iter().any(|d| d.key == digest.key) {
                    return Err(INCONSISTENT);
                }
                if filter_takes(filter, &digest) {
                    all.push(digest);
                }
            }
            if all.len() > bound.get() as usize {
                return Err(CUT);
            }
            match pages.next(page.page_info)? {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        all.sort_by(|a, b| {
            let no = |d: &TicketDigest| number(&d.key).unwrap_or_default();
            a.created.cmp(&b.created).then_with(|| no(a).cmp(&no(b)))
        });
        Ok(Whole::new(all))
    }

    /// The marked `list`: the tickets the marks name, through the search,
    /// oldest filed first by its sort, a page at a time. Every page's
    /// tickets are held to the caller's filter again; more than `bound` of
    /// them is `Unread(Cut)`, one past it: a partial list is never whole.
    fn list_marked(&mut self, filter: &Filter, bound: Bound) -> Got<Whole<TicketDigest>> {
        let words = format!("{} sort:created-asc", search_words(self, filter)?);
        let query = paged_search_question();
        let mut all: Vec<TicketDigest> = Vec::new();
        let mut pages = Pages::default();
        let mut cursor: Option<String> = None;
        loop {
            let out = self.search_paged("the list of issues", &query, &words, cursor.as_deref())?;
            let page: Page<Node> = crate::graphql::part(&out, "/data/search", (self.now)())?;
            for node in page.nodes {
                let digest = self.digest_from(node.ok_or(INCONSISTENT)?)?;
                if all.iter().any(|d| d.key == digest.key) {
                    return Err(INCONSISTENT);
                }
                if filter_takes(filter, &digest) {
                    all.push(digest);
                }
            }
            if all.len() > bound.get() as usize {
                return Err(CUT);
            }
            match pages.next(page.page_info)? {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        all.sort_by(|a, b| {
            let no = |d: &TicketDigest| number(&d.key).unwrap_or_default();
            a.created.cmp(&b.created).then_with(|| no(a).cmp(&no(b)))
        });
        Ok(Whole::new(all))
    }

    /// The newest `first` tickets the filter takes, newest `updated`
    /// first: `Tickets::recent`. The state, the marks and the order are
    /// the search's own, asked in the one question; `more` when GitHub
    /// says a ticket waits past what the question took. The answer is
    /// never `Unread(Cut)`: the newest `first` is all the caller asked.
    /// GitHub gives at most [`SEARCH_PAGE`] hits a page, so more than that
    /// is read a page at a time, up to [`PAGES_MAX`] pages after the first:
    /// past them the hits read so far, with `more`.
    pub(crate) fn recent(&mut self, filter: &Filter, first: NonZeroU32) -> Got<Took<TicketDigest>> {
        let q = format!("{} sort:updated-desc", search_words(self, filter)?);
        let (hits, more) = if first.get() <= SEARCH_PAGE {
            let out = self.search("the recent issues", &q, first.get())?;
            let page: Page<Node> = crate::graphql::part(&out, "/data/search", (self.now)())?;
            let more = page
                .page_info
                .and_then(|i| i.has_next_page)
                .unwrap_or(false);
            let mut hits = Vec::new();
            for node in page.nodes {
                hits.push(self.digest_from(node.ok_or(INCONSISTENT)?)?);
            }
            (hits, more)
        } else {
            self.recent_pages(&q, first.get() as usize)?
        };
        let mut took = Took::default();
        for digest in hits {
            if filter_takes(filter, &digest) {
                took.items.push(digest);
            }
        }
        took.more = more;
        Ok(took)
    }

    /// The first `want` hits of the search `words`, a page at a time, and
    /// whether the site holds more: `more` past [`PAGES_MAX`] pages too.
    /// A hit read twice is `Unread(Inconsistent)`, as in `list_marked`:
    /// the order moved between pages, so a hit may be missed as well.
    fn recent_pages(&mut self, words: &str, want: usize) -> Got<(Vec<TicketDigest>, bool)> {
        let question = paged_search_question();
        let mut hits: Vec<TicketDigest> = Vec::new();
        let mut pages = Pages::default();
        let mut cursor: Option<String> = None;
        loop {
            let out =
                self.search_paged("the recent issues", &question, words, cursor.as_deref())?;
            let page: Page<Node> = crate::graphql::part(&out, "/data/search", (self.now)())?;
            for node in page.nodes {
                let digest = self.digest_from(node.ok_or(INCONSISTENT)?)?;
                if hits.iter().any(|d| d.key == digest.key) {
                    return Err(INCONSISTENT);
                }
                hits.push(digest);
            }
            if hits.len() >= want {
                let more = hits.len() > want || pages.after(page.page_info)?.is_some();
                hits.truncate(want);
                return Ok((hits, more));
            }
            let Some(next) = pages.after(page.page_info)? else {
                return Ok((hits, false));
            };
            match pages.turn(next, PAGES_MAX)? {
                Some(next) => cursor = Some(next),
                // Past the page cap the newest part is the answer, never Cut.
                None => return Ok((hits, true)),
            }
        }
    }

    /// How many tickets the filter takes, as the site counts them:
    /// `Tickets::count`. The search's figure, so it keeps rising past any
    /// list's bound. A kind or a target is a filter the search cannot
    /// express: `Refused(Unsupported)`.
    pub(crate) fn count(&mut self, filter: &Filter) -> Got<u64> {
        let q = search_words(self, filter)?;
        let out = self.search("the count of issues", &q, 0)?;
        let held: Count = crate::graphql::part(&out, "/data/search", (self.now)())?;
        Ok(held.issue_count)
    }

    /// The one search question of the two reads: the first `first` hits
    /// of the search `query` holds; `0` asks the whole figure alone.
    fn search(&mut self, call: &str, query: &str, first: u32) -> Got<String> {
        let q = format!("q={query}");
        let question = format!("query={}", search_question(first > 0));
        let mut args = vec!["api", "graphql", "-f", &q];
        let hits = format!("first={first}");
        if first > 0 {
            args.extend(["-F", &hits]);
        }
        args.extend(["-f", &question]);
        let got = self.call_answer(call, &args);
        self.judged(got, Self::outcome_queue_read)
    }

    /// A page of the bounded search reads: the hits `words` ask, from
    /// `cursor` on, with `question`'s fields; the outcome's words are the
    /// queue read's, as the list's are.
    pub(crate) fn search_paged(
        &mut self,
        call: &str,
        question: &str,
        words: &str,
        cursor: Option<&str>,
    ) -> Got<String> {
        let q = format!("q={words}");
        let query = format!("query={question}");
        let mut args = vec![
            "api".to_string(),
            "graphql".to_string(),
            "-f".to_string(),
            q,
            "-f".to_string(),
            query,
        ];
        if let Some(c) = cursor {
            args.extend(["-f".to_string(), format!("cursor={c}")]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let got = self.call_answer(call, &args);
        self.judged(got, Self::outcome_queue_read)
    }

    /// A GraphQL read's answer as `got` gives it. A question GitHub refused
    /// whole, in an answer or in what gh printed as it failed, is
    /// `Refused(Invalid)`, its line kept for [`GitHub::take_lines`]: never
    /// a site that did not answer. Any other failure is `judge`'s.
    pub(crate) fn judged(
        &mut self,
        got: Result<String, (ForgeError, Option<String>)>,
        judge: fn(&Self, &ForgeError) -> Outcome,
    ) -> Got<String> {
        let (answer, failed) = match got {
            Ok(out) => (Some(out), None),
            Err((e, answer)) => (answer, Some(e)),
        };
        if let Some(line) = answer.as_deref().and_then(crate::graphql::refused_line) {
            self.line_once(&line);
            return Err(Outcome::Refused(Refusal::Invalid));
        }
        match failed {
            Some(e) => Err(judge(self, &e)),
            None => Ok(answer.unwrap_or_default()),
        }
    }
}

/// The hits one page of a bounded search read asks. The search names a
/// hundred at once.
pub(crate) const SEARCH_PAGE: u32 = 100;

/// The search question of the bounded reads: a page of the hits the words
/// ask, [`SEARCH_PAGE`] of them from `$cursor` on, each read by
/// [`GitHub::digest_from`]. The page says whether another waits and names
/// its cursor.
fn paged_search_question() -> String {
    format!(
        "query SearchIssuesPage($q: String!, $cursor: String) {{ search(type: ISSUE, query: $q, first: {SEARCH_PAGE}, after: $cursor) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ ... on Issue {{ {} }} }} }} }}",
        digest_fields()
    )
}

/// The three shapes of the list, the ask of tehas-app/tehas-factory#4898:
/// a blocker, a part and a mention name no word this port can ask of the
/// site, of the search or of the list question, so a filter naming one is
/// `Refused(Unsupported)` before any request. The plugin that reads the
/// shapes answers them itself, on the routes its own table names.
pub(crate) fn no_shapes(filter: &Filter) -> Got<()> {
    if filter.blocker.is_some() || filter.part.is_some() || filter.mention.is_some() {
        return Err(Outcome::Refused(Refusal::Unsupported));
    }
    Ok(())
}

/// Does the filter take this digest? The page is the site's, so every
/// item of it is held to the caller's filter again.
pub(crate) fn filter_takes(filter: &Filter, digest: &TicketDigest) -> bool {
    filter
        .open
        .is_none_or(|o| o == (digest.state == TicketState::Open))
        && filter.carrying.iter().all(|m| digest.marks.contains(m))
        && (filter.carrying_any.is_empty()
            || filter.carrying_any.iter().any(|m| digest.marks.contains(m)))
        && filter
            .kind
            .as_ref()
            .is_none_or(|k| digest.kind.as_ref() == Some(k))
        && filter
            .target
            .as_ref()
            .is_none_or(|t| digest.target.as_ref().is_some_and(|d| d.id == *t))
}

/// The site's search words a filter is: this project's issues, open or
/// closed when the filter says, every `carrying` mark as a word a hit
/// must hold and the `carrying_any` marks as one word any of which
/// matches. A kind or a target is no search word: `Refused(Unsupported)`,
/// as `Tickets::count` promises.
pub(crate) fn search_words(gh: &GitHub, filter: &Filter) -> Got<String> {
    if filter.kind.is_some() || filter.target.is_some() {
        return Err(Outcome::Refused(Refusal::Unsupported));
    }
    no_shapes(filter)?;
    let invalid = Outcome::Refused(Refusal::Invalid);
    let named = |m: &Mark| -> Got<String> {
        let word = table::label(m).ok_or_else(|| invalid.clone())?;
        serde_json::to_string(&word).map_err(|_| invalid.clone())
    };
    let mut q = format!("repo:{} is:issue", gh.repo);
    match filter.open {
        Some(true) => q.push_str(" is:open"),
        Some(false) => q.push_str(" is:closed"),
        None => {}
    }
    for m in &filter.carrying {
        q.push_str(&format!(" label:{}", named(m)?));
    }
    if !filter.carrying_any.is_empty() {
        let names: Got<Vec<String>> = filter.carrying_any.iter().map(named).collect();
        q.push_str(&format!(" label:{}", names?.join(",")));
    }
    Ok(q)
}

/// The search question: `$first` hits of the search `$q` holds, each read
/// by [`GitHub::digest_from`], when `hits`; else the figure alone.
fn search_question(hits: bool) -> String {
    if !hits {
        "query SearchCount($q: String!) { search(type: ISSUE, query: $q, first: 0) { issueCount } }"
            .to_string()
    } else {
        format!(
            "query SearchIssues($q: String!, $first: Int!) {{ search(type: ISSUE, query: $q, first: $first) \
             {{ pageInfo {{ hasNextPage }} nodes {{ ... on Issue {{ {} }} }} }} }}",
            digest_fields()
        )
    }
}

/// The figure of a count answer.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Count {
    issue_count: u64,
}

impl GitHub {
    /// Ask GitHub a question of the repository, of one issue of it when
    /// `issue` is given, from `cursor` on.
    pub(crate) fn ask(
        &mut self,
        call: &str,
        question: &str,
        vars: &Vars,
        issue: Option<u64>,
        cursor: Option<&str>,
    ) -> Result<String, ForgeError> {
        let args = self.question_args(question, vars, issue, cursor);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.call(call, &args)
    }

    /// [`GitHub::ask`] of the repository, and on a failure what gh answered,
    /// if the runner kept it.
    pub(crate) fn ask_answer(
        &mut self,
        call: &str,
        question: &str,
        vars: &Vars,
        cursor: Option<&str>,
    ) -> Result<String, (ForgeError, Option<String>)> {
        let args = self.question_args(question, vars, None, cursor);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.call_answer(call, &args)
    }

    fn question_args(
        &self,
        question: &str,
        vars: &Vars,
        issue: Option<u64>,
        cursor: Option<&str>,
    ) -> Vec<String> {
        let (owner, name) = self.owner_name();
        let mut args = vec!["api".to_string(), "graphql".to_string()];
        args.extend(["-F".to_string(), owner, "-F".to_string(), name]);
        if let Some(n) = issue {
            args.extend(["-F".to_string(), format!("number={n}")]);
        }
        args.extend(vars.words().map(str::to_string));
        args.extend(["-f".to_string(), format!("query={question}")]);
        if let Some(c) = cursor {
            args.extend(["-f".to_string(), format!("cursor={c}")]);
        }
        args
    }

    /// One issue's answer to a question. With `settle`, a failure gh gives
    /// no reason for is settled by the issue's REST read, which says
    /// whether the issue is there; a caller that has read it passes false.
    /// With `probe`, a settled 404 is judged against the repository's own
    /// read before it may answer absence (`GitHub::visible_or`); only the
    /// tickets' reads ask it, so a parts or blockers read keeps its plain
    /// answer and its one call.
    fn ask_issue(
        &mut self,
        issue: u64,
        question: &str,
        vars: &Vars,
        cursor: Option<&str>,
        settle: bool,
        probe: bool,
    ) -> Got<Answer> {
        match self.ask("the issue's question", question, vars, Some(issue), cursor) {
            Ok(out) => crate::graphql::part(&out, "/data/repository/issue", (self.now)()),
            Err(e) => {
                let was = self.outcome(&e);
                if !settle || !e.why.contains("exited") {
                    return Err(was);
                }
                Err(match self.issue_answer(issue) {
                    Ok(out) if gh::is_pull(&out) => Outcome::NotFound,
                    Err(e) if self.outcome(&e) == Outcome::NotFound && probe => self.visible_or(&e),
                    Err(e) if self.outcome(&e) == Outcome::NotFound => Outcome::NotFound,
                    _ => was,
                })
            }
        }
    }

    /// A history, read page by page: a whole one from its oldest event to
    /// its end or one past the bound, the newest n from the end back until
    /// n are sure. `first` is a first page already asked. At least one kind
    /// asked has events on GitHub.
    fn pages(
        &mut self,
        issue: u64,
        kinds: Option<&[HappenedKind]>,
        window: Window,
        mut first: Option<Answer>,
        settle: bool,
        probe: bool,
    ) -> Got<Took<TicketEvent>> {
        let question = history_question(window, false);
        let vars = types_of(kinds);
        let mut pages = Pages::new(matches!(window, Window::Last(_)));
        let mut all: Vec<TicketEvent> = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let answer = match first.take() {
                Some(a) => a,
                None => {
                    self.ask_issue(issue, &question, &vars, cursor.as_deref(), settle, probe)?
                }
            };
            let page = answer.events.ok_or(MALFORMED)?;
            let mut read = Vec::new();
            for e in page.nodes.into_iter().flatten() {
                let Some(what) = self.happened(&e, answer.milestone.as_ref())? else {
                    continue;
                };
                if kinds.is_some_and(|ks| !ks.contains(&what.kind())) {
                    continue;
                }
                read.push(self.ticket_event(&e, what)?);
            }
            let next = pages.next(page.page_info)?;
            match window {
                Window::Whole(bound) => {
                    all.append(&mut read);
                    if all.len() > bound.get() as usize {
                        return Err(CUT);
                    }
                }
                Window::Last(n) => {
                    read.append(&mut all);
                    all = read;
                    order(&mut all);
                    // The newest n are sure once the event before them is
                    // older than they are: one more of the same second
                    // could sort among them.
                    let n = n.get() as usize;
                    if all.len() > n && all[all.len() - n - 1].at < all[all.len() - n].at {
                        return take(all, window).map(|mut t| {
                            t.more = true;
                            t
                        });
                    }
                }
            }
            match next {
                Some(c) => cursor = Some(c),
                None => break,
            }
        }
        order(&mut all);
        take(all, window)
    }

    /// A page's event as the ticket event `what` names: its account, its
    /// time, its label's id and its own, each where the page gave it.
    pub(crate) fn ticket_event(&self, e: &Event, what: Happened) -> Got<TicketEvent> {
        let mut event = TicketEvent::new(what);
        event.by = e.actor.as_ref().and_then(|w| w.account(self.bot.as_ref()));
        event.at = e.created_at.as_deref().map(time).transpose()?;
        event.mark_id = e.label.as_ref().and_then(|l| l.id.clone()).map(MarkId::new);
        // An empty id is no id: a proof needs one.
        event.event_id = e.id.clone().filter(|i| !i.is_empty()).map(EventId::new);
        Ok(event)
    }

    /// What one event of GitHub's is in the ports' words. None for a label
    /// event whose name no mark can have, which is kept to report.
    pub(crate) fn happened(
        &mut self,
        e: &Event,
        target: Option<&Milestone>,
    ) -> Got<Option<Happened>> {
        let mark = |gh: &mut GitHub| -> Got<Option<tehas_ports::Mark>> {
            let label = e.label.as_ref().ok_or(MALFORMED)?.name.clone();
            Ok(gh.read_marks(&[label]).pop().flatten())
        };
        let who = e
            .assignee
            .as_ref()
            .and_then(|w| w.account(self.bot.as_ref()));
        let blocker = |gh: &GitHub| -> Got<Option<Ref<Item>>> {
            e.blocking_issue
                .as_ref()
                .map(|b| gh.named(b).map(ticket_item))
                .transpose()
        };
        Ok(Some(match e.is.as_str() {
            "LabeledEvent" => match mark(self)? {
                Some(m) => Happened::Marked(m),
                None => return Ok(None),
            },
            "UnlabeledEvent" => match mark(self)? {
                Some(m) => Happened::Unmarked(m),
                None => return Ok(None),
            },
            "AssignedEvent" => who.map_or(Happened::Unknown, Happened::Assigned),
            "UnassignedEvent" => who.map_or(Happened::Unknown, Happened::Unassigned),
            "MilestonedEvent" => match target {
                Some(m) if Some(&m.title) == e.milestone_title.as_ref() => {
                    Happened::Targeted(Some(TargetId::new(m.number.to_string())))
                }
                _ => Happened::Unknown,
            },
            "DemilestonedEvent" => Happened::Targeted(None),
            "RenamedTitleEvent" => Happened::Retitled {
                from: e.previous_title.clone().ok_or(MALFORMED)?,
                to: e.current_title.clone().ok_or(MALFORMED)?,
            },
            "ClosedEvent" => Happened::Closed {
                reason: reason(e.state_reason.as_deref()),
                closer: self.closer(e)?,
            },
            "ReopenedEvent" => Happened::Reopened,
            "IssueTypeAddedEvent" | "IssueTypeChangedEvent" => match &e.issue_type {
                Some(t) => Happened::Kind(Some(tehas_ports::Kind::named(&t.name))),
                None => Happened::Unknown,
            },
            "IssueTypeRemovedEvent" => Happened::Kind(None),
            "BlockedByAddedEvent" => {
                blocker(self)?.map_or(Happened::Unknown, Happened::BlockerAdded)
            }
            "BlockedByRemovedEvent" => {
                blocker(self)?.map_or(Happened::Unknown, Happened::BlockerRemoved)
            }
            _ => Happened::Unknown,
        }))
    }

    /// What closed a ticket in `state`, from its newest close: None while
    /// it is open, or where its history holds no close.
    pub(crate) fn newest_closer(
        &self,
        state: &TicketState,
        closes: Option<Page<Event>>,
    ) -> Got<Option<Closer>> {
        match (state, closes) {
            (TicketState::Open, _) => Ok(None),
            (_, None) => Err(MALFORMED),
            (_, Some(closes)) => match closes.nodes.into_iter().flatten().next_back() {
                Some(e) => self.closer(&e),
                None => Ok(None),
            },
        }
    }

    /// What closed the ticket at this close: the change or the commit it
    /// names, else the account that closed it by hand. A change of another
    /// repository has no number here: it is named as GitHub names it
    /// there, with its link (Decided 100, 109).
    fn closer(&self, e: &Event) -> Got<Option<Closer>> {
        let by = match &e.closer {
            None => return Err(MALFORMED),
            Some(None) => {
                return Ok(e
                    .actor
                    .as_ref()
                    .and_then(|w| w.account(self.bot.as_ref()))
                    .map(Closer::Account))
            }
            Some(Some(by)) => by,
        };
        match by.is.as_deref() {
            Some("PullRequest") => {
                let repo = by.repository.as_ref().ok_or(MALFORMED)?;
                if !self.is_here(repo)? {
                    let no = by.number.filter(|n| *n > 0).ok_or(MALFORMED)?;
                    let link = by.url.clone().ok_or(MALFORMED)?;
                    return Ok(Some(Closer::change_elsewhere(
                        ProjectName::new(repo.name_with_owner.clone()),
                        ItemName::new(no.to_string()),
                        WebLink::new(link).map_err(|_| MALFORMED)?,
                    )));
                }
                Ok(Some(Closer::Change {
                    no: by.number.and_then(ChangeNo::new).ok_or(MALFORMED)?,
                    merged: by.merged.ok_or(MALFORMED)?,
                }))
            }
            Some("Commit") => {
                let oid = by.oid.as_deref().ok_or(MALFORMED)?;
                Ok(Some(Closer::Commit(
                    CommitId::new(oid).map_err(|_| MALFORMED)?,
                )))
            }
            _ => Ok(None),
        }
    }

    /// Whether a repository an answer names is this project's: by its
    /// database id (`GitHub::is_here_id`), never by its name.
    fn is_here(&self, repo: &Repo) -> Got<bool> {
        self.is_here_id(repo.database_id)
    }

    /// The ticket an issue of GitHub's names: of this project by its
    /// number, of another by its name. One with no number or no repository
    /// is `Unread(Inconsistent)`.
    pub(crate) fn named(&self, n: &Named) -> Got<Ref<TicketKey>> {
        let no = n.number.ok_or(INCONSISTENT)?;
        let repo = n.repository.as_ref().ok_or(INCONSISTENT)?;
        if self.is_here(repo)? {
            let no = std::num::NonZeroU64::new(no).ok_or(INCONSISTENT)?;
            return Ok(Ref::Here(TicketKey::Number(no)));
        }
        Ok(Ref::Elsewhere {
            project: ProjectName::new(repo.name_with_owner.clone()),
            item: ItemName::new(no.to_string()),
        })
    }

    /// What a ticket waits on from the first page of its links: one page
    /// is all GitHub holds, so a count past it is `Unread(Cut)`.
    pub(crate) fn blockers_from(&self, page: Page<Named>) -> Got<Vec<Blocker>> {
        if page.total_count.ok_or(INCONSISTENT)? != page.nodes.len() as u64 {
            return Err(CUT);
        }
        page.nodes
            .into_iter()
            .map(|n| self.blocker(&n.ok_or(INCONSISTENT)?))
            .collect()
    }

    fn blocker(&self, n: &Named) -> Got<Blocker> {
        let on = ticket_item(self.named(n)?);
        let state = match open(n)? {
            true => BlockerState::Open,
            false => BlockerState::Closed,
        };
        Ok(Blocker::new(on, state))
    }

    /// A ticket's parts from their first page on, whole: every page, and a
    /// count that agrees with GitHub's.
    pub(crate) fn parts_from(&mut self, issue: u64, first: Page<Named>) -> Got<Vec<Part>> {
        let total = first.total_count.ok_or(INCONSISTENT)?;
        let question = parts_question();
        let none = Vars::default();
        let mut out = Vec::new();
        let mut pages = Pages::default();
        let mut page = first;
        loop {
            for n in page.nodes {
                let n = n.ok_or(INCONSISTENT)?;
                let key = self.named(&n)?;
                out.push(Part::new(key, open(&n)?));
            }
            if out.len() > ALL_MAX.get() as usize {
                return Err(CUT);
            }
            let Some(cursor) = pages.next(page.page_info)? else {
                break;
            };
            let more = self.ask_issue(issue, &question, &none, Some(&cursor), false, false)?;
            page = more.sub_issues.ok_or(MALFORMED)?;
        }
        if out.len() as u64 != total {
            return Err(INCONSISTENT);
        }
        Ok(out)
    }

    /// The changes that name a ticket, from their first page on, each once,
    /// in the order GitHub recorded them.
    pub(crate) fn mentions_from(
        &mut self,
        issue: u64,
        first: Page<Event>,
    ) -> Got<Vec<Ref<ChangeNo>>> {
        let question = mentions_question();
        let none = Vars::default();
        let total = first.total_count;
        let mut out: Vec<Ref<ChangeNo>> = Vec::new();
        let mut pages = Pages::default();
        let mut page = first;
        let mut nodes = 0u64;
        loop {
            nodes += page.nodes.len() as u64;
            for e in page.nodes.into_iter().flatten() {
                let Some(pull) = e
                    .source
                    .as_ref()
                    .filter(|s| s.is.as_deref() == Some("PullRequest"))
                else {
                    continue;
                };
                let change = match self.named(pull)? {
                    Ref::Here(key) => Ref::Here(ChangeNo::new(number(&key)?).ok_or(INCONSISTENT)?),
                    Ref::Elsewhere { project, item } => Ref::Elsewhere { project, item },
                };
                if !out.contains(&change) {
                    out.push(change);
                }
            }
            if out.len() > ALL_MAX.get() as usize {
                return Err(CUT);
            }
            let Some(cursor) = pages.next(page.page_info)? else {
                break;
            };
            let more = self.ask_issue(issue, &question, &none, Some(&cursor), false, false)?;
            page = more.mentions.ok_or(MALFORMED)?;
        }
        // GitHub's count of them, where the question asked it: fewer read
        // is a list cut short.
        match total {
            Some(t) if nodes < t => Err(CUT),
            Some(t) if nodes > t => Err(INCONSISTENT),
            _ => Ok(out),
        }
    }

    /// A ticket's digest from a node of a question (the list's, the
    /// closed reads'), as the issue's REST read gives it for
    /// `Tickets::several`. A label node without an id parses on too:
    /// none of these reads' digests feeds a check that reads the ids.
    pub(crate) fn digest_from(&mut self, n: Node) -> Got<TicketDigest> {
        self.digest_of_node(n, false)
    }

    /// A ticket's digest from a node of the board's open-work answer.
    /// The board's consumers read ids from this answer alone, so a label
    /// the board answers without one is refused, as the repository's
    /// marks read refuses it: the check cannot switch itself off in
    /// silence (#4049).
    pub(crate) fn digest_from_board(&mut self, n: Node) -> Got<TicketDigest> {
        self.digest_of_node(n, true)
    }

    /// The digest both reads share; `need_ids` is the board's refusal.
    fn digest_of_node(&mut self, n: Node, need_ids: bool) -> Got<TicketDigest> {
        let no = n
            .number
            .and_then(std::num::NonZeroU64::new)
            .ok_or(INCONSISTENT)?;
        if n.labels.total_count.ok_or(INCONSISTENT)? != n.labels.nodes.len() as u64 {
            return Err(CUT);
        }
        let labels = n
            .labels
            .nodes
            .into_iter()
            .map(|l| {
                let l = l.ok_or(INCONSISTENT)?;
                let id = l.id.filter(|i| !i.is_empty());
                if need_ids && id.is_none() {
                    return Err(MALFORMED);
                }
                Ok((l.name, id))
            })
            .collect::<Got<Vec<(String, Option<String>)>>>()?;
        let names: Vec<String> = labels.iter().map(|(n, _)| n.clone()).collect();
        let marks = self.read_marks(&names);
        let marks_held: Vec<MarkHeld> = labels
            .iter()
            .zip(&marks)
            .filter_map(|((_, id), m)| {
                Some(MarkHeld::new(
                    m.as_ref()?.clone(),
                    MarkId::new(id.as_ref()?.clone()),
                ))
            })
            .collect();
        let marks = marks.into_iter().flatten().collect();
        let labels = names;
        let state = match n.state.as_str() {
            "OPEN" => TicketState::Open,
            "CLOSED" => TicketState::Closed(reason(n.state_reason.as_deref())),
            _ => return Err(MALFORMED),
        };
        let author = n.author.as_ref().and_then(|w| w.account(self.bot.as_ref()));
        let created = time(&n.created_at)?;
        let updated = time(&n.updated_at)?;
        let link = WebLink::new(n.url).map_err(|_| MALFORMED)?;
        let sums = serde_json::json!({ "title": n.title, "body": n.body }).to_string();
        let revision = gh::text_revision(&sums).ok_or(MALFORMED)?;
        let mut digest = TicketDigest::new(
            TicketKey::Number(no),
            state,
            created,
            updated,
            Revision::new(revision),
            link,
        );
        digest.title = n.title;
        digest.kind = n.issue_type.map(|t| tehas_ports::Kind::named(&t.name));
        digest.marks = marks;
        digest.labels = labels;
        digest.marks_held = marks_held;
        digest.target = n
            .milestone
            .map(|m| TargetName::new(TargetId::new(m.number.to_string()), m.title));
        digest.author = author;
        digest.author_relation = n.author_association.as_deref().map(crate::port::relation);
        digest.parent = n.parent.as_ref().map(|p| self.named(p)).transpose()?;
        Ok(digest)
    }
}

/// Whether an issue another names is open. One that does not say is
/// `Unread(Malformed)`.
fn open(n: &Named) -> Got<bool> {
    match n.state.as_deref() {
        Some("OPEN") => Ok(true),
        Some("CLOSED") => Ok(false),
        _ => Err(MALFORMED),
    }
}

fn ticket_item(key: Ref<TicketKey>) -> Ref<Item> {
    match key {
        Ref::Here(k) => Ref::Here(Item::Ticket(k)),
        Ref::Elsewhere { project, item } => Ref::Elsewhere { project, item },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The vouch reads a user id beside a login, so a question that asked a
    /// login without it would let a renamed account pass for a listed one.
    #[test]
    fn every_account_a_question_reads_comes_with_its_user_id() {
        for q in corpus() {
            for (at, _) in q.match_indices("login") {
                let rest = &q[at..];
                let close = rest.find('}').unwrap();
                let after = &rest[..rest.len().min(close + 60)];
                assert!(after.contains("databaseId"), "{after}");
            }
        }
    }

    /// GitHub refuses a question that declares a variable it does not use.
    #[test]
    fn every_question_uses_each_variable_it_declares() {
        for q in corpus() {
            let (head, body) = q.split_once(')').unwrap();
            for var in head.split('$').skip(1) {
                let name = &var[..var.find(':').unwrap()];
                assert!(body.contains(&format!("${name}")), "${name}: {q}");
            }
        }
        // A kind GitHub keeps no event of asks nothing.
        assert!(item_types(Some(&[HappenedKind::Priority])).is_empty());
    }

    #[test]
    fn a_history_asks_for_the_kinds_named_and_no_other() {
        let closes = types_of(Some(&[HappenedKind::Closed, HappenedKind::Reopened]));
        assert_eq!(
            closes.words().collect::<Vec<_>>(),
            ["-f", "types[]=CLOSED_EVENT", "-f", "types[]=REOPENED_EVENT"]
        );
        // GitHub has no priority: nothing is asked for.
        assert_eq!(types_of(Some(&[HappenedKind::Priority])).words().count(), 0);
        // Every event that can read as unknown is asked for the unknown.
        assert_eq!(
            item_types(Some(&[HappenedKind::Unknown])),
            [
                "ASSIGNED_EVENT",
                "UNASSIGNED_EVENT",
                "MILESTONED_EVENT",
                "ISSUE_TYPE_ADDED_EVENT",
                "ISSUE_TYPE_CHANGED_EVENT",
                "BLOCKED_BY_ADDED_EVENT",
                "BLOCKED_BY_REMOVED_EVENT"
            ]
        );
        assert_eq!(item_types(None).len(), EVENTS.len());
        let whole = history_question(Window::Whole(ALL_MAX), false);
        assert!(whole.contains("itemTypes: $types, first: 100, after: $cursor"));
        let last = history_question(Window::Last(std::num::NonZeroU32::MIN), false);
        assert!(last.contains("itemTypes: $types, last: 100, before: $cursor"));
        assert!(last.contains("hasPreviousPage startCursor"));
    }

    struct NoAsk;

    impl tehas_core::forge::GhRunner for NoAsk {
        fn run(&mut self, _: &[&str]) -> Result<String, String> {
            unreachable!()
        }
        fn run_answer(&mut self, _: &[&str]) -> Result<String, tehas_core::forge::Failed> {
            unreachable!()
        }
    }

    /// A label node of an answer: the name always, the id only where the
    /// read carries one.
    struct Label {
        name: &'static str,
        id: Option<&'static str>,
    }

    /// A board node carrying the labels given, as the question answers it.
    fn answer_with(labels: &[Label]) -> String {
        let nodes: Vec<serde_json::Value> = labels
            .iter()
            .map(|l| match l.id {
                Some(id) => serde_json::json!({ "id": id, "name": l.name }),
                None => serde_json::json!({ "name": l.name }),
            })
            .collect();
        answer_from(&nodes)
    }

    /// A board node answering the label nodes given as they are, for an
    /// answer no `Label` can spell: one carrying `"id": null` or a value
    /// of another type.
    fn answer_from<T: serde::Serialize>(nodes: &[T]) -> String {
        serde_json::json!({
            "number": 7,
            "title": "t",
            "body": "b",
            "state": "OPEN",
            "stateReason": null,
            "url": "https://github.test/acme/widget/issues/7",
            "createdAt": "2026-12-01T00:00:00Z",
            "updatedAt": "2026-12-01T00:00:00Z",
            "author": null,
            "issueType": null,
            "milestone": null,
            "labels": {
                "totalCount": nodes.len(),
                "pageInfo": null,
                "nodes": nodes,
            },
            "parent": null,
        })
        .to_string()
    }

    fn digest_of(labels: &[Label]) -> Got<TicketDigest> {
        let n: Node = serde_json::from_str(&answer_with(labels)).expect("a node");
        GitHub::new("acme/widget", Box::new(NoAsk)).digest_from_board(n)
    }

    fn digest_of_other_read(labels: &[Label]) -> Got<TicketDigest> {
        let n: Node = serde_json::from_str(&answer_with(labels)).expect("a node");
        GitHub::new("acme/widget", Box::new(NoAsk)).digest_from(n)
    }

    /// The board's label selection must ask for the node ids: the judge
    /// checks the pin against what the board saw, and an answer without
    /// ids keeps that check off. If the query drops the id, this is red
    /// (#4049).
    #[test]
    fn the_board_query_asks_the_label_nodes_for_their_ids() {
        assert!(
            digest_fields().contains("labels(first: 100) { totalCount nodes { id name } }"),
            "{}",
            digest_fields()
        );
    }

    /// The standing is asked beside the author node, exactly where and
    /// how the pull documents of the corpus ask it: every document of
    /// these fields answers its digest's standing (#4911).
    #[test]
    fn the_digest_fields_ask_the_standing_beside_the_author() {
        assert!(
            digest_fields().contains(&format!("author {{ {ACTOR} }} authorAssociation")),
            "{}",
            digest_fields()
        );
    }

    /// The word beside the author fills the digest's standing through the
    /// table the change digest road uses; an answer without the word
    /// answers the standing absent, the site not saying (#4911).
    #[test]
    fn the_standing_word_fills_the_digest_and_its_absence_leaves_it() {
        let read = |word: Option<&str>| {
            let mut answer = serde_json::json!({
                "number": 7,
                "title": "t",
                "body": "b",
                "state": "OPEN",
                "stateReason": null,
                "url": "https://github.test/acme/widget/issues/7",
                "createdAt": "2026-12-01T00:00:00Z",
                "updatedAt": "2026-12-01T00:00:00Z",
                "author": { "__typename": "User", "login": "alice", "databaseId": 9 },
                "issueType": null,
                "milestone": null,
                "labels": { "totalCount": 0, "nodes": [] },
                "parent": null,
            });
            if let Some(w) = word {
                answer["authorAssociation"] = serde_json::json!(w);
            }
            let n: Node = serde_json::from_value(answer).expect("a node");
            GitHub::new("acme/widget", Box::new(NoAsk))
                .digest_from(n)
                .expect("the answer parses")
        };
        assert_eq!(
            read(Some("MEMBER")).author_relation,
            Some(tehas_ports::Relation::Member)
        );
        assert_eq!(
            read(Some("NONE")).author_relation,
            Some(tehas_ports::Relation::Outside)
        );
        assert_eq!(
            read(Some("STRANGE")).author_relation,
            Some(tehas_ports::Relation::Unknown),
            "a word the adapter does not know counts as none of these"
        );
        assert_eq!(
            read(None).author_relation,
            None,
            "no word is the site not saying"
        );
    }

    /// The ids the board answers ride into the digest beside the names:
    /// what the pin's board check reads (#4049).
    #[test]
    fn the_board_answer_carries_the_label_ids_into_the_digest() {
        let d = digest_of(&[Label {
            name: crate::table::APPROVAL_LABEL,
            id: Some("LA_ready"),
        }])
        .expect("the answer parses");
        let names: Vec<tehas_ports::Mark> = d.marks_held.iter().map(|h| h.mark.clone()).collect();
        assert_eq!(d.marks, names);
        assert_eq!(d.marks_held[0].id.as_str(), "LA_ready");
    }

    /// A label the board answers without an id is refused, as the
    /// repository's marks read refuses it: the check is never switched
    /// off in silence (#4049).
    #[test]
    fn a_label_the_board_answers_without_an_id_is_refused() {
        for label in [
            Label {
                name: crate::table::APPROVAL_LABEL,
                id: None,
            },
            Label {
                name: crate::table::APPROVAL_LABEL,
                id: Some(""),
            },
        ] {
            let got = digest_of(&[label]);
            assert!(
                matches!(&got, Err(o) if o.line() == MALFORMED.line()),
                "{got:?}"
            );
        }
    }

    /// The other digest reads keep the id optional: their digests feed
    /// no check that reads the ids, so only the board's answer is
    /// refused for one (#4049).
    #[test]
    fn a_label_without_an_id_reads_on_the_other_reads() {
        let d = digest_of_other_read(&[Label {
            name: crate::table::APPROVAL_LABEL,
            id: None,
        }])
        .expect("the answer parses");
        assert_eq!(d.labels, [crate::table::APPROVAL_LABEL]);
        assert!(d.marks_held.is_empty(), "{:?}", d.marks_held);
    }

    /// A label node that answers `"id": null` names no id either: the
    /// board's read refuses the answer as it refuses the one that omits
    /// the key, and the other read takes the label without an id
    /// (#4050).
    #[test]
    fn a_label_node_answering_id_null_is_refused_by_the_board_read() {
        let answer = answer_from(&[serde_json::json!({
            "id": null,
            "name": crate::table::APPROVAL_LABEL,
        })]);
        let n: Node = serde_json::from_str(&answer).expect("a node");
        let got = GitHub::new("acme/widget", Box::new(NoAsk)).digest_from_board(n);
        assert!(
            matches!(&got, Err(o) if o.line() == MALFORMED.line()),
            "{got:?}"
        );
        let n: Node = serde_json::from_str(&answer).expect("a node");
        let d = GitHub::new("acme/widget", Box::new(NoAsk))
            .digest_from(n)
            .expect("the other read takes it");
        assert_eq!(d.labels, [crate::table::APPROVAL_LABEL]);
        assert!(d.marks_held.is_empty(), "{:?}", d.marks_held);
    }

    /// A numeric label id is no id either: the node does not parse, so
    /// no read gets a digest from it; the answer's parse maps that to
    /// the same MALFORMED (#4050).
    #[test]
    fn a_numeric_label_id_is_no_answer() {
        let answer = answer_from(&[serde_json::json!({
            "id": 42,
            "name": crate::table::APPROVAL_LABEL,
        })]);
        assert!(
            serde_json::from_str::<Node>(&answer).is_err(),
            "a numeric id does not parse as a label id"
        );
    }
}
