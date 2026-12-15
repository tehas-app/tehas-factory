//! `CodeHost::delta`: the changes that changed since the site's cursor,
//! and the comments on changes written or edited since it, each list
//! oldest first, with bodies.
//!
//! Two reads, each cut at its cap of pages here, so `bound` can count
//! the two lists together and a page past it holds the first of them with
//! `more` and a `next` that resumes after the last item of either list:
//! never `Unread(Cut)`. A list that reaches its cap of pages stops there
//! and the page holds only items older than every item it did not read,
//! so `more` waits and the next read resumes where it stopped: no list
//! size answers `Unread(TooLarge)`.
//!
//! The changes: one GraphQL question a page of the repository's pull
//! requests, newest updated first, read to the first pull request older
//! than the cursor. GitHub moves a pull request to the front of that
//! order when it touches it, so every change that changed since the
//! cursor stands before every one it has not touched. A newest-first
//! read that reaches its cap before the cursor asks the same question
//! oldest updated first, so a reader far behind is read from its oldest
//! side and moves. (A reader more than the cap's worth of pages behind
//! on both sides of one of these lists waits for the site's order to
//! move: the page holds nothing and `more` says so.) Each pull request
//! is read whole, its body as `change` reads a body.
//!
//! The comments: REST's list of the repository's issue comments since the
//! cursor's time, pages read to the first one short of a full page. A
//! comment stands on a change when its own `html_url` ends
//! `/pull/N#issuecomment-<id>` with N taken from its `issue_url`
//! (`.../repos/{owner}/{repo}/issues/N`), the shape the host answers
//! issue comments in: a comment of a ticket or a blueprint is never in a
//! change's delta. A comment whose `updated_at` moved asks its last edit
//! and its editor as `change` asks them, in one question of the page's
//! moved comments.
//!
//! One instant is taken before the first read: the page holds no item
//! newer than it and no `next` names a time after it, so a change
//! written between the two reads is never passed over by the other
//! list's cursor: it stays for the next delta, as do the items a list's
//! cap holds back.
//!
//! The cursor is the site's own: the time, the list and the id of the
//! last item the page holds, `<secs>-c<no>` of a change and
//! `<secs>-m<id>` of a comment. A cursor of words the site did not write
//! is `Refused(Invalid)`, never a silent restart from the start.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::Value;

use super::super::blueprint_writes::comment_revision;
use super::super::board::{pull_fields_of, Pull, PullAsk};
use super::super::named::Named;
use super::change::{author, is_node_id, parse, says_closes, time, User};
use crate::markers;
use crate::GitHub;
use tehas_ports::{
    At, BlueprintNo, Bound, ChangeDelta, ChangeDigest, ChangeNo, ChangeStates, Comment, CommentId,
    Cursor, Got, Outcome, Refusal, Unread, WebLink,
};

/// What one page of a REST list asks for, the most GitHub gives.
use super::change::PER_PAGE;

/// The most pages of pull requests one delta read of the changes takes
/// on each side of the order it reads. A read that reaches it hands back
/// what it read with a `next` that resumes: a delta never answers
/// `Unread(TooLarge)` for the size of a list.
const PULL_PAGES_MAX: usize = 50;

/// The most pages of the repository's comments one delta read takes, the
/// count the change read holds its review notes to. A read that reaches
/// it on a full page hands back what it read with a `next` that resumes:
/// a delta never answers `Unread(TooLarge)` for the size of a list.
const COMMENT_PAGES_MAX: usize = 30;

/// Which list a delta item stands in: its place after its time.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum List {
    Change,
    Comment,
}

/// An item's place in the delta's order: its time, then its list, then
/// its id. Two items of one list never share it: the ids of one list are
/// unique, and the two lists tell each other apart by their tag.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    at: At,
    list: List,
    id: u64,
}

/// The cursor word of the item at `k`: the site's own.
fn cursor_of(k: Key) -> Cursor {
    let tag = match k.list {
        List::Change => 'c',
        List::Comment => 'm',
    };
    Cursor::new(format!("{}-{}{}", k.at.secs(), tag, k.id))
}

/// The key a cursor word names: None for words the site did not write.
fn key_of(c: &Cursor) -> Option<Key> {
    let (secs, rest) = c.as_str().split_once('-')?;
    let (tag, id) = rest.split_at_checked(1)?;
    let list = match tag {
        "c" => List::Change,
        "m" => List::Comment,
        _ => return None,
    };
    Some(Key {
        at: At::new(digits(secs)? as i64),
        list,
        id: digits(id)?,
    })
}

/// The word of ASCII digits as a number: None for anything else, empty,
/// signed or with a leading zero. No such word stands in a cursor the
/// site wrote, so none reads as one.
fn digits(w: &str) -> Option<u64> {
    let plain = !w.is_empty()
        && w.bytes().all(|b| b.is_ascii_digit())
        && (w.len() == 1 || !w.starts_with('0'));
    plain.then(|| w.parse().ok()).flatten()
}

/// One list of changes read by the delta: the items it took and the
/// ceiling its reading stopped under, None when it read the list to its
/// end.
type ChangeRead = (Vec<(Key, ChangeDigest)>, Option<At>);

/// One list of comments read by the delta, as `ChangeRead`, with the id
/// of the last note the reading read: the list is ordered by the
/// ceiling's time and its ids rise down it, so no unread note shares
/// that second under that id.
type NoteRead = (Vec<(Key, ChangeNo, Comment)>, Option<At>, Option<u64>);

/// One item of the merged page: which list it answers in.
enum Item {
    Change(Box<ChangeDigest>),
    Comment(Box<(ChangeNo, Comment)>),
}

/// One page of the pull requests question.
struct Page {
    /// How many pull requests the question takes, on every page.
    total: u64,
    /// The cursor of the next page, None on the last.
    next: Option<String>,
    /// The nodes, as GitHub answered them.
    nodes: Vec<Value>,
}

/// What one repository comment reads: its id and links, its times, the
/// issue it stands under, its node id when its `updated_at` moved, and
/// its author. The host gives issue comments an `issue_url`, never a
/// `pull_request_url`: that key belongs to review comments.
#[derive(Deserialize)]
struct NoteFields {
    id: Option<u64>,
    html_url: Option<String>,
    body: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
    node_id: Option<String>,
    user: Option<User>,
    issue_url: Option<String>,
}

/// What the delta question asks of each pull request: the fields of the
/// code host's list, with its body and head repository. Labels or closed
/// issues past what one question asks are `Unread(TooLarge)`: a delta
/// never answers `Cut`.
fn delta_ask() -> PullAsk {
    PullAsk {
        retitles: false,
        head_repo: true,
        author_relation: true,
        body: true,
        past: Unread::TooLarge,
    }
}

/// The question of one page of the repository's pull requests, newest
/// updated first, every state, each with what the code host's list asks.
fn delta_question() -> String {
    delta_question_at("DESC")
}

/// The same question oldest updated first: what a reader far behind is
/// read from when the newest-first read reaches its cap before the
/// cursor.
fn delta_question_oldest() -> String {
    delta_question_at("ASC")
}

/// The question of one page of the repository's pull requests, every
/// state, in the given updated order.
fn delta_question_at(direction: &str) -> String {
    let fields = pull_fields_of(delta_ask());
    format!(
        "query DeltaPulls{tag}($owner: String!, $name: String!, $cursor: String) {{ repository(owner: $owner, name: $name) {{ databaseId pullRequests(first: 100, after: $cursor, states: [OPEN, MERGED, CLOSED], orderBy: {{field: UPDATED_AT, direction: {direction}}}) {{ totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ {fields} }} }} }} }}",
        tag = if direction == "DESC" { "" } else { "Oldest" }
    )
}

/// The documents this module sends.
pub(super) fn corpus() -> Vec<String> {
    vec![delta_question(), delta_question_oldest()]
}

/// The number the last segment of a link names: None for one that is no
/// plain number. A comment's `issue_url` names the issue or the pull
/// request it stands under.
fn issue_no(url: &str) -> Option<u64> {
    digits(url.rsplit_once('/')?.1)
}

impl GitHub {
    /// The delta from `from` to `bound`: the two lists read from the
    /// cursor to their caps, merged oldest first, the first `bound` of
    /// them answered with `more` when more wait. See the module.
    pub(super) fn changes_delta(
        &mut self,
        from: Option<&Cursor>,
        bound: Bound,
    ) -> Got<ChangeDelta> {
        let after = from
            .map(|c| key_of(c).ok_or(Outcome::Refused(Refusal::Invalid)))
            .transpose()?;
        // One instant before the first read: no item newer than it
        // stands in this page, so no `next` can name a time after it and
        // pass over a change the other read never saw.
        let started = At::new((self.now)());
        let (changes, pull_ceil) = self.delta_changes(after)?;
        let (notes, note_ceil, last_read) = self.delta_comments(after)?;
        // An item stands in the page only when nothing unread can be
        // older than it. The newest-first side read down to its ceiling
        // and may have left a pull request unread at or newer than it,
        // so only items strictly under the ceiling stand. The notes list
        // stopped at its ceiling of `created_at`: an unread note is
        // newer than it, or shares its second under a higher id, which
        // the cursor's key keeps above any key it hands back.
        let stands = |k: Key| {
            started > k.at
                && pull_ceil.is_none_or(|c| k.at < c)
                && note_ceil.is_none_or(|c| k.at <= c)
        };
        let mut merged: Vec<(Key, Item)> = Vec::new();
        let mut held = false;
        // Whether the clock or the pulls ceiling holds an item: an item
        // the notes ceiling alone holds waits on the notes list only,
        // but one the pulls side or the clock holds waits on the other
        // read too, and a cursor standing past it would pass it over.
        let mut held_by_pulls = false;
        for (k, d) in changes {
            if stands(k) {
                merged.push((k, Item::Change(Box::new(d))));
            } else {
                held = true;
                if started <= k.at || pull_ceil.is_some_and(|c| k.at >= c) {
                    held_by_pulls = true;
                }
            }
        }
        for (k, no, c) in notes {
            if stands(k) {
                merged.push((k, Item::Comment(Box::new((no, c)))));
            } else {
                held = true;
                if started <= k.at || pull_ceil.is_some_and(|c| k.at >= c) {
                    held_by_pulls = true;
                }
            }
        }
        merged.sort_by_key(|(k, _)| *k);
        let more = held || pull_ceil.is_some() || note_ceil.is_some();
        let more = more || merged.len() > bound.get() as usize;
        if more {
            merged.truncate(bound.get() as usize);
        }
        let next = merged
            .last()
            .map(|(k, _)| cursor_of(*k))
            .or_else(|| {
                // An empty page under a notes ceiling must not hold the
                // cursor where it is when the pulls side read all it
                // had and the clock holds nothing: the pages would be
                // read again forever and the unread tail would never be
                // reached. Every unread note is newer than the ceiling,
                // or shares its second under a higher id than the last
                // note read, and nothing was delivered, so the cursor
                // may stand at the last note read itself: the next
                // read's since filter returns the tail and it moves.
                // Only then: while the pulls ceiling stands or the
                // clock holds an item, a change may wait under the
                // ceiling and this jump would pass it over for good —
                // the cursor then stays, stuck and honest, as the
                // module text says.
                note_ceil
                    .filter(|_| pull_ceil.is_none() && !held_by_pulls)
                    .filter(|c| after.is_none_or(|a| *c > a.at))
                    .zip(last_read)
                    .map(|(c, id)| {
                        cursor_of(Key {
                            at: c,
                            list: List::Comment,
                            id,
                        })
                    })
            })
            .or(after.map(cursor_of))
            .unwrap_or_else(|| {
                cursor_of(Key {
                    at: At::new(0),
                    list: List::Change,
                    id: 0,
                })
            });
        let mut delta = ChangeDelta::new(next);
        for (_, item) in merged {
            match item {
                Item::Change(d) => delta.changes.push(*d),
                Item::Comment(pair) => delta.comments.push(*pair),
            }
        }
        delta.more = more;
        Ok(delta)
    }

    /// The changes that changed since `after`, with the ceiling the
    /// reading stopped under: the pull requests newest updated first, to
    /// the first one older than the cursor; when that read reaches its
    /// cap of pages short of the cursor, the same question oldest
    /// updated first. The ceiling is None when every pull request of the
    /// repository has been read, else the newest time the oldest-first
    /// side read: an item at or newer than it may wait unread.
    fn delta_changes(&mut self, after: Option<Key>) -> Got<ChangeRead> {
        let mut numbers = BTreeSet::new();
        let mut total: Option<u64> = None;
        let (mut taken, capped) =
            self.pull_pages(after, &delta_question(), false, &mut numbers, &mut total)?;
        if capped.is_none() {
            return Ok((taken, None));
        }
        // Far behind: the newest side read its cap without reaching the
        // cursor, so the oldest side is read too and the reader moves up
        // from its oldest changes.
        let (older_side, ceil) = self.pull_pages(
            after,
            &delta_question_oldest(),
            true,
            &mut numbers,
            &mut total,
        )?;
        taken.extend(older_side);
        Ok((taken, ceil))
    }

    /// One side of the pull requests reading: the pages of `question`,
    /// newest updated first (`oldest_first` false) or oldest first, with
    /// their numbers held in `numbers` so a pull request read on one
    /// side and met again on the other is taken once. Its times must not
    /// rise down a newest-first page nor fall down an oldest-first one,
    /// its count must hold on every page of both sides, each number must
    /// stand once on one side, and a page that says more holds none
    /// never reads as done. The newest-first side stops at the first
    /// pull request older than the cursor. Answers the items taken and
    /// the time of the last one read when the cap of pages stopped it
    /// short, None when it read to the end or to the cursor.
    fn pull_pages(
        &mut self,
        after: Option<Key>,
        question: &str,
        oldest_first: bool,
        numbers: &mut BTreeSet<u64>,
        total: &mut Option<u64>,
    ) -> Got<ChangeRead> {
        let mut taken = Vec::new();
        let mut cursors = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut cursor: Option<String> = None;
        let mut last: Option<At> = None;
        for _ in 0..PULL_PAGES_MAX {
            let out = self
                .ask(
                    "the changes since the cursor",
                    question,
                    &Default::default(),
                    None,
                    cursor.as_deref(),
                )
                .map_err(|e| self.query_outcome(&e, false))?;
            let page = self.read_delta_page(&out)?;
            if total.get_or_insert(page.total) != &page.total {
                return Err(Outcome::Unread(Unread::Inconsistent));
            }
            let mut older = false;
            for node in &page.nodes {
                let (key, digest) = self.delta_digest(node)?;
                if last.is_some_and(|l| if oldest_first { key.at < l } else { key.at > l }) {
                    return Err(Outcome::Unread(Unread::Inconsistent));
                }
                last = Some(key.at);
                if !seen.insert(key.id) {
                    return Err(Outcome::Unread(Unread::Inconsistent));
                }
                if !numbers.insert(key.id) {
                    if !oldest_first {
                        return Err(Outcome::Unread(Unread::Inconsistent));
                    }
                    continue;
                }
                if let Some(a) = after {
                    if key <= a {
                        if !oldest_first && key.at < a.at {
                            older = true;
                            break;
                        }
                        continue;
                    }
                }
                taken.push((key, digest));
            }
            if older {
                return Ok((taken, None));
            }
            match page.next {
                None => return Ok((taken, None)),
                Some(c) if cursors.insert(c.clone()) => cursor = Some(c),
                Some(_) => return Err(Outcome::Unread(Unread::Inconsistent)),
            }
        }
        Ok((taken, last))
    }

    /// One page of the pull requests question: its count, its next
    /// cursor and its nodes. An answer that holds errors, lacks a field
    /// every list has, or says more follows and holds none, does not add
    /// up. The logins are vouched as the code host's list vouches them.
    fn read_delta_page(&mut self, out: &str) -> Got<Page> {
        if let Some(refused) = crate::graphql::refusal(out, (self.now)()) {
            return Err(refused);
        }
        let malformed = Outcome::Unread(Unread::Malformed);
        let mut v: Value = serde_json::from_str(out.trim()).map_err(|_| malformed.clone())?;
        match &self.accounts {
            Some(a) => a.vouch(&mut v),
            None => tehas_core::accounts::vouch(&mut v),
        }
        if v.get("errors")
            .and_then(Value::as_array)
            .is_some_and(|e| !e.is_empty())
        {
            return Err(Outcome::Unread(Unread::Inconsistent));
        }
        let list = v
            .pointer("/data/repository/pullRequests")
            .ok_or(malformed.clone())?;
        let total = list
            .get("totalCount")
            .and_then(Value::as_u64)
            .ok_or(malformed.clone())?;
        let more = list
            .pointer("/pageInfo/hasNextPage")
            .and_then(Value::as_bool)
            .ok_or(malformed.clone())?;
        let next = match (more, list.pointer("/pageInfo/endCursor")) {
            (false, _) => None,
            (true, Some(Value::String(c))) => Some(c.clone()),
            (true, _) => return Err(malformed),
        };
        let nodes = list
            .get("nodes")
            .and_then(Value::as_array)
            .ok_or(malformed.clone())?
            .clone();
        if more && nodes.is_empty() {
            return Err(Outcome::Unread(Unread::Inconsistent));
        }
        Ok(Page { total, next, nodes })
    }

    /// One pull request node of the delta question: its key and its
    /// digest, read as the board reads one, its body as `change` reads a
    /// body and its author's relation as the code host's list reads it.
    fn delta_digest(&mut self, node: &Value) -> Got<(Key, ChangeDigest)> {
        let malformed = Outcome::Unread(Unread::Malformed);
        let mut pull = Pull::deserialize(node).map_err(|_| malformed.clone())?;
        let no = node
            .get("number")
            .and_then(Value::as_u64)
            .and_then(ChangeNo::new)
            .ok_or(Outcome::Unread(Unread::Inconsistent))?;
        let updated = node
            .get("updatedAt")
            .and_then(Value::as_str)
            .ok_or(malformed.clone())?;
        let at = time(Some(updated))?;
        let body = pull.body.take().ok_or(malformed.clone())?;
        let mut digest = self.pull_read(pull, ChangeStates::All, delta_ask())?;
        digest.author_relation = node
            .get("authorAssociation")
            .and_then(Value::as_str)
            .map(super::change::relation);
        let item = BlueprintNo::new(no.get()).ok_or(malformed.clone())?;
        let read = markers::read(&body, Some(item));
        digest.says_closes = says_closes(&read.text);
        digest.body = Some(read.text);
        Ok((
            Key {
                at,
                list: List::Change,
                id: no.get(),
            },
            digest,
        ))
    }

    /// The comments on changes written or edited since `after`, with the
    /// ceiling the reading stopped under: REST's list of the
    /// repository's issue comments, pages read to the first one short of
    /// a full page. Each comment once, its id rising, its times in
    /// order; else `Unread(Inconsistent)`. A comment stands on a change
    /// when its own `html_url` ends the issue-comment tail of the pull
    /// request its `issue_url` names: a comment of a ticket or a
    /// blueprint is never here. The ceiling is None when the list ended,
    /// else the `created_at` of the last note read: its list is ordered
    /// by that time and its ids rise, so every unread note is newer than
    /// it or shares its second under a higher id.
    fn delta_comments(&mut self, after: Option<Key>) -> Got<NoteRead> {
        let since = after
            .map(|k| format!("&since={}", tehas_core::time::iso(k.at.secs())))
            .unwrap_or_default();
        let mut all: Vec<(Key, ChangeNo, Comment)> = Vec::new();
        let mut last: Option<u64> = None;
        let mut last_created: Option<At> = None;
        let mut full = false;
        for page in 1..=COMMENT_PAGES_MAX {
            let path = format!(
                "repos/{}/issues/comments?per_page={PER_PAGE}&page={page}{since}",
                self.repo
            );
            let out = self
                .call("the comments since the cursor", &["api", &path])
                .map_err(|e| self.outcome(&e))?;
            let items: Vec<NoteFields> = parse(&out)?;
            if items.len() > PER_PAGE {
                return Err(Outcome::Unread(Unread::Inconsistent));
            }
            full = items.len() == PER_PAGE;
            let mut touched: Vec<(usize, String, At)> = Vec::new();
            for f in items {
                let id = f.id.ok_or(malformed())?;
                if last.is_some_and(|l| id <= l) {
                    return Err(Outcome::Unread(Unread::Inconsistent));
                }
                last = Some(id);
                // The ceiling of the read comes from EVERY note it
                // read, standing or not: the list is ordered by this
                // time, so it bounds the unread tail whether or not
                // this note stands on a change. A note of no issue at
                // all is read too, and its time counts; one without a
                // created_at is malformed, as the order says nothing
                // without it.
                let created = time(f.created_at.as_deref())?;
                last_created = Some(created);
                let (Some(issue), Some(link)) = (f.issue_url.as_deref(), f.html_url.as_deref())
                else {
                    continue;
                };
                let Some(no) = issue_no(issue).and_then(ChangeNo::new) else {
                    continue;
                };
                let tail = format!("/pull/{}#issuecomment-{id}", no.get());
                let issue_tail = format!("/issues/{}", no.get());
                let shape = |repo: Named| {
                    repo.ends(link, "", &tail) && repo.ends(issue, "/repos", &issue_tail)
                };
                let stands = self.as_here(|repo| {
                    if shape(repo) {
                        return Ok(true);
                    }
                    // A note of another repository is dropped, as any
                    // name would drop it; one whose name alone fails is
                    // refused, so `as_here` may learn this project's
                    // name from its id.
                    if shape(Named::Any) {
                        Err(Outcome::Unread(Unread::Inconsistent))
                    } else {
                        Ok(false)
                    }
                })?;
                if !stands {
                    continue;
                }
                let updated = time(f.updated_at.as_deref())?;
                if updated < created {
                    return Err(Outcome::Unread(Unread::Inconsistent));
                }
                let key = Key {
                    at: updated,
                    list: List::Comment,
                    id,
                };
                if after.is_some_and(|a| key <= a) {
                    continue;
                }
                let raw = f.body.as_deref().unwrap_or_default();
                let item = BlueprintNo::new(no.get()).ok_or(malformed())?;
                let read = markers::read(raw, Some(item));
                let mut comment = Comment::new(
                    CommentId::new(id.to_string()),
                    created,
                    comment_revision(raw),
                    WebLink::new(link).map_err(|_| malformed())?,
                );
                comment.author = author(f.user.as_ref(), self.bot.as_ref());
                comment.raw = Some(raw.to_string());
                comment.body = read.text;
                comment.markers = read.markers;
                if updated > created {
                    let node = f.node_id.filter(|n| is_node_id(n)).ok_or(malformed())?;
                    touched.push((all.len(), node, updated));
                }
                all.push((key, no, comment));
            }
            if !touched.is_empty() {
                let ids: Vec<String> = touched.iter().map(|(_, n, _)| n.clone()).collect();
                let on = all[touched[0].0].1;
                let (_, edits) = self.ask_change(on, &ids, false)?;
                for ((at, _, updated), (when, editor)) in touched.iter().zip(edits) {
                    if when.is_some_and(|w| w > *updated) {
                        return Err(Outcome::Unread(Unread::Inconsistent));
                    }
                    all[*at].2.edited = when;
                    all[*at].2.editor = editor;
                }
            }
            if !full {
                break;
            }
        }
        let ceil = if full { last_created } else { None };
        Ok((all, ceil, last))
    }
}

fn malformed() -> Outcome {
    Outcome::Unread(Unread::Malformed)
}
