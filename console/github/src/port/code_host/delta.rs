//! `CodeHost::delta`: the changes that changed since the site's cursor,
//! and the comments on changes written or edited since it, each list
//! oldest first, with bodies.
//!
//! Two reads, each answered whole and cut here, so `bound` can count the
//! two lists together and a page past it holds the first of them with
//! `more` and a `next` that resumes after the last item of either list:
//! never `Unread(Cut)`.
//!
//! The changes: one GraphQL question a page of the repository's pull
//! requests, newest updated first, read to the first pull request older
//! than the cursor. GitHub moves a pull request to the front of that
//! order when it touches it, so every change that changed since the
//! cursor stands before every one it has not touched. Each pull request
//! is read whole, its body as `change` reads a body.
//!
//! The comments: REST's list of the repository's issue comments since the
//! cursor's time, pages read to the first one short of a full page. Only
//! a comment whose link names a pull request of this project stands here:
//! a comment of a ticket or a blueprint is never in a change's delta. A
//! comment whose `updated_at` moved asks its last edit and its editor as
//! `change` asks them, in one question of the page's moved comments.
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
use super::change::{author, is_node_id, on_pull, parse, says_closes, time, User};
use crate::markers;
use crate::GitHub;
use tehas_ports::{
    At, BlueprintNo, Bound, ChangeDelta, ChangeDigest, ChangeNo, ChangeStates, Comment, CommentId,
    Cursor, Got, Outcome, Refusal, Unread, WebLink,
};

/// What one page of a REST list asks for, the most GitHub gives.
use super::change::PER_PAGE;

/// The most pages of pull requests one delta read of the changes takes.
/// A longer list is `Unread(TooLarge)`: a delta never answers `Cut`.
const PULL_PAGES_MAX: usize = 50;

/// The most pages of the repository's comments one delta read takes, the
/// count the change read holds its review notes to. A read that reaches
/// it on a full page is `Unread(TooLarge)`: a delta never answers `Cut`.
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

/// What one repository comment reads: its id and link, its times, the
/// pull request it stands on, its node id when its `updated_at` moved,
/// and its author.
#[derive(Deserialize)]
struct NoteFields {
    id: Option<u64>,
    html_url: Option<String>,
    body: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
    node_id: Option<String>,
    user: Option<User>,
    pull_request_url: Option<String>,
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
    let fields = pull_fields_of(delta_ask());
    format!(
        "query DeltaPulls($owner: String!, $name: String!, $cursor: String) {{ repository(owner: $owner, name: $name) {{ databaseId pullRequests(first: 100, after: $cursor, states: [OPEN, MERGED, CLOSED], orderBy: {{field: UPDATED_AT, direction: DESC}}) {{ totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ {fields} }} }} }} }}"
    )
}

/// The documents this module sends.
pub(super) fn corpus() -> Vec<String> {
    vec![delta_question()]
}

/// The number a comment's pull request link names: None for a last
/// segment that is no plain number. [`on_pull`] holds the rest of the
/// link to this project's pull request of that number.
fn pull_no(url: &str) -> Option<u64> {
    digits(url.rsplit_once('/')?.1)
}

impl GitHub {
    /// The delta from `from` to `bound`: the two lists read whole from
    /// the cursor, merged oldest first, the first `bound` of them
    /// answered with `more` when more wait. See the module.
    pub(super) fn changes_delta(
        &mut self,
        from: Option<&Cursor>,
        bound: Bound,
    ) -> Got<ChangeDelta> {
        let after = from
            .map(|c| key_of(c).ok_or(Outcome::Refused(Refusal::Invalid)))
            .transpose()?;
        let mut merged: Vec<(Key, Item)> = self
            .delta_changes(after)?
            .into_iter()
            .map(|(k, d)| (k, Item::Change(Box::new(d))))
            .collect();
        merged.extend(
            self.delta_comments(after)?
                .into_iter()
                .map(|(k, no, c)| (k, Item::Comment(Box::new((no, c))))),
        );
        merged.sort_by_key(|(k, _)| *k);
        let more = merged.len() > bound.get() as usize;
        if more {
            merged.truncate(bound.get() as usize);
        }
        let next = merged
            .last()
            .map(|(k, _)| cursor_of(*k))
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

    /// The changes that changed since `after`, oldest first: the pull
    /// requests newest updated first, to the first one older than the
    /// cursor. Its times must not rise down the pages, its count must
    /// hold on every page, each number must stand once, and a page that
    /// says more holds none never reads as done.
    fn delta_changes(&mut self, after: Option<Key>) -> Got<Vec<(Key, ChangeDigest)>> {
        let question = delta_question();
        let mut taken = Vec::new();
        let mut numbers = BTreeSet::new();
        let mut cursors = BTreeSet::new();
        let mut cursor: Option<String> = None;
        let mut total: Option<u64> = None;
        let mut last: Option<At> = None;
        for _ in 0..PULL_PAGES_MAX {
            let out = self
                .ask(
                    "the changes since the cursor",
                    &question,
                    &Default::default(),
                    None,
                    cursor.as_deref(),
                )
                .map_err(|e| self.query_outcome(&e, false))?;
            let page = self.read_delta_page(&out)?;
            if *total.get_or_insert(page.total) != page.total {
                return Err(Outcome::Unread(Unread::Inconsistent));
            }
            let mut older = false;
            for node in &page.nodes {
                let (key, digest) = self.delta_digest(node)?;
                if last.is_some_and(|l| key.at > l) {
                    return Err(Outcome::Unread(Unread::Inconsistent));
                }
                last = Some(key.at);
                if !numbers.insert(key.id) {
                    return Err(Outcome::Unread(Unread::Inconsistent));
                }
                if let Some(a) = after {
                    if key <= a {
                        if key.at < a.at {
                            older = true;
                            break;
                        }
                        continue;
                    }
                }
                taken.push((key, digest));
            }
            if older {
                return Ok(taken);
            }
            match page.next {
                None => return Ok(taken),
                Some(c) if cursors.insert(c.clone()) => cursor = Some(c),
                Some(_) => return Err(Outcome::Unread(Unread::Inconsistent)),
            }
        }
        Err(Outcome::Unread(Unread::TooLarge))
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

    /// The comments on changes written or edited since `after`, oldest
    /// first: REST's list of the repository's issue comments, pages read
    /// to the first one short of a full page. Each comment once, its id
    /// rising, its times in order; else `Unread(Inconsistent)`. A comment
    /// with no pull request link is a ticket's or a blueprint's note:
    /// never here.
    fn delta_comments(&mut self, after: Option<Key>) -> Got<Vec<(Key, ChangeNo, Comment)>> {
        let since = after
            .map(|k| format!("&since={}", tehas_core::time::iso(k.at.secs())))
            .unwrap_or_default();
        let mut all: Vec<(Key, ChangeNo, Comment)> = Vec::new();
        let mut last: Option<u64> = None;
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
                let Some(url) = f.pull_request_url.as_deref() else {
                    continue;
                };
                let no = ChangeNo::new(pull_no(url).ok_or(Outcome::Unread(Unread::Inconsistent))?)
                    .ok_or(Outcome::Unread(Unread::Inconsistent))?;
                self.as_here(|repo| on_pull(Some(url), repo, no))?;
                let created = time(f.created_at.as_deref())?;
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
                let link_url = f.html_url.ok_or(malformed())?;
                self.as_here(|repo| {
                    if repo.ends(
                        &link_url,
                        "",
                        &format!("/pull/{}#issuecomment-{id}", no.get()),
                    ) {
                        Ok(())
                    } else {
                        Err(Outcome::Unread(Unread::Inconsistent))
                    }
                })?;
                let raw = f.body.as_deref().unwrap_or_default();
                let item = BlueprintNo::new(no.get()).ok_or(malformed())?;
                let read = markers::read(raw, Some(item));
                let mut comment = Comment::new(
                    CommentId::new(id.to_string()),
                    created,
                    comment_revision(raw),
                    WebLink::new(link_url).map_err(|_| malformed())?,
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
        if full {
            return Err(Outcome::Unread(Unread::TooLarge));
        }
        Ok(all)
    }
}

fn malformed() -> Outcome {
    Outcome::Unread(Unread::Malformed)
}
