//! The seam between the board port's answer and the shapes the snapshot
//! reads today: `OpenWork` as the queue's page, each `WorkItem` as one open
//! issue of it, each `ChangeDigest` as a pull request of it, a body's
//! edits as the history beside its last edit (`history`). Pure. No read
//! moves here: the poll still reads the page, and each read moves onto the
//! ports in a pull request of its own, through this mapping.
//!
//! What the board does not answer is given beside it (the open pull
//! requests, the owner's issue types) or stays read apart: the closed issues
//! that still carry the running mark and the repository's marks with their
//! ids (`Tickets::list`, `Tickets::marks`).

use super::queue_shapes::{Open, Queue, CREATED, TIMELINE};
use super::who::{Node, Who};
use crate::snapshot::{FailedRead, UNSEEN};
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::{json, Value};
use tehas_core::events::RAW_BODY;
use tehas_core::time::iso;
use tehas_ports::{
    At, BlockerState, BlueprintNo, ChangeDigest, ChangeEvent, ChangeHappened, ChangeItem,
    ChangeState, Edit, Got, Happened, Kind, Mark, Mergeable, NotMergeable, OpenWork, Outcome, Ref,
    Refusal, Ticket, TicketEvent, TicketKey, TicketState, Unread, Whole, WorkItem,
};

/// How the site spells what today's shapes name by text.
pub struct Words<'a> {
    /// The repository, `owner/name`: a change not from a fork has its head
    /// here, which is what `own_pull` asks of a pull request.
    pub repo: &'a str,
    /// A mark's label: the site's `Site::mark_name`, `""` for a mark it
    /// cannot name.
    pub mark: &'a dyn Fn(&Mark) -> String,
    /// Who an issue's author, its editors and the accounts of its events
    /// count as. A pull request that may hold an issue is by its author's
    /// login: it starts nothing.
    pub who: &'a Who,
}

/// The board's answer in today's shapes.
pub struct Mapped {
    /// The open issues, in the board's order, and the open pull requests
    /// when they were given.
    pub queue: Queue,
    /// The open tickets this seam cannot give as an issue, with why: the
    /// ticket's own read failed, its key is no number, or it carries a mark
    /// the site cannot name. Each may be running and may be blocked, so it
    /// holds a slot and is never started.
    pub unread: Vec<(TicketKey, Outcome)>,
}

/// What this seam cannot carry: a key that is no number, a mark with no
/// label.
const UNSUPPORTED: Outcome = Outcome::Refused(Refusal::Unsupported);

/// An account as the page names one, or null for none.
macro_rules! account {
    ($a:expr) => {
        match $a {
            Some(a) => json!({"login": a.login.as_str(), "databaseId": a.id.as_ref().map(|id| {
                id.as_str().parse::<u64>().map_or_else(|_| json!(id.as_str()), |n| json!(n))
            })}),
            None => json!(null),
        }
    };
}

/// The open work, the open pull requests (`pulls`, None when they were not
/// read) and the owner's issue types (`kinds`, None when not asked).
pub fn queue(
    work: &OpenWork,
    pulls: Option<&[ChangeDigest]>,
    kinds: Option<&[Kind]>,
    words: &Words,
) -> Mapped {
    let mut open = Vec::new();
    let mut unread = Vec::new();
    for (key, item) in work.items.items() {
        match item
            .as_ref()
            .map_err(Outcome::clone)
            .and_then(|i| issue(i, words))
        {
            Ok(o) => open.push(o),
            Err(why) => unread.push((key.clone(), why)),
        }
    }
    let open_pulls = pulls.map(|all| {
        json!(all
            .iter()
            .map(|c| {
                json!({"number": c.no.get(), "body": c.body, "isCrossRepository": c.from_fork,
                    "author": account!(&c.author),
                    "headRepository": {"nameWithOwner": head_repo(c, words)}})
            })
            .collect::<Vec<_>>())
    });
    Mapped {
        queue: Queue {
            open,
            closed_running: Vec::new(),
            open_pulls,
            issue_types: kinds.map(|k| k.iter().filter_map(kind_name).collect()),
            labels: None,
        },
        unread,
    }
}

/// One open work item as an issue of the page: the ticket, its edit record
/// from the blueprint that is the same item, and the changes that close it.
pub fn issue(item: &WorkItem, words: &Words) -> Got<Open> {
    let mut o = ticket(&item.ticket, words)?;
    let same = (item.ticket.digest.key.same_item())
        .and_then(|no| item.blueprints.iter().find(|b| b.no == no));
    if let Some(b) = same {
        o.node["body"] = json!(b.body);
        if let Some(raw) = &b.raw {
            o.node[RAW_BODY] = json!(raw);
        }
        o.node["lastEditedAt"] = json!(b.edited.map(stamp));
        o.node["editor"] = json!(words.who.actor(b.editor.as_ref()));
    }
    // Open first, then the newest ended, as the board orders them: past its
    // window an open change makes the item unread, so what `more` leaves out
    // is ended changes alone.
    let prs: Vec<_> = (item.changes.items.iter())
        .map(|c| {
            json!({"url": c.link.as_str(), "state": state_word(&c.state), "isCrossRepository": c.from_fork,
                "author": account!(&c.author),
                "headRepository": {"nameWithOwner": head_repo(c, words)}})
        })
        .collect();
    o.node["closedByPullRequestsReferences"] = json!({ "nodes": prs });
    Ok(o)
}

/// The page's word for a change's state: `OPEN`, `MERGED` or `CLOSED`.
pub fn state_word(state: &ChangeState) -> &'static str {
    match state {
        ChangeState::Open => "OPEN",
        ChangeState::Merged { .. } => "MERGED",
        ChangeState::Closed { .. } => "CLOSED",
    }
}

/// A ticket as an issue of the page, without what its blueprints and
/// changes give.
fn ticket(t: &Ticket, words: &Words) -> Got<Open> {
    let d = &t.digest;
    let TicketKey::Number(number) = &d.key else {
        return Err(UNSUPPORTED);
    };
    let labels = (d.marks.iter())
        .map(|m| Some((words.mark)(m)).filter(|l| !l.is_empty()))
        .collect::<Option<Vec<String>>>()
        .ok_or(UNSUPPORTED)?;
    let events = event_nodes(&t.history.items, words.who, &|m| (words.mark)(m));
    let parts = t.parts.len();
    let done = t.parts.iter().filter(|p| !p.open).count();
    let blocked_by = (t.blockers.iter())
        .filter(|b| b.state == BlockerState::Open)
        .count();
    // How many of the open ones this factory cannot see: each entry is one
    // more, though all are equal. Left out when there is none.
    let unseen_parts = (t.parts.iter())
        .filter(|p| p.open && p.key.is_unseen())
        .count();
    let unseen_blockers = (t.blockers.iter())
        .filter(|b| b.state == BlockerState::Open && b.on.is_unseen())
        .count();
    let parent = match &d.parent {
        Some(Ref::Here(TicketKey::Number(p))) => json!({"number": p.get()}),
        _ => json!(null),
    };
    // Its parts of this repository, by number: the list is whole at every
    // depth, so a part it does not name is none of its own, and an empty
    // list says it has none. The rules wait on a missing list, as on one
    // that was not read.
    let own_parts: Vec<u64> = (t.parts.iter())
        .filter_map(|p| match &p.key {
            Ref::Here(TicketKey::Number(n)) => Some(n.get()),
            _ => None,
        })
        .collect();
    let mut node = json!({
        "parts": own_parts,
        "number": number.get(), "title": d.title, "body": t.text,
        CREATED: stamp(d.created), "author": words.who.actor(d.author.as_ref()),
        "lastEditedAt": null, "editor": null,
        "labels": {"nodes": labels.iter().map(|l| json!({"name": l})).collect::<Vec<_>>()},
        "subIssuesSummary": {"total": parts, "completed": done},
        "issueDependenciesSummary": {"blockedBy": blocked_by},
        "parent": parent,
        "closedByPullRequestsReferences": {"nodes": []},
    });
    if unseen_parts > 0 {
        node["subIssuesSummary"][UNSEEN] = json!(unseen_parts);
    }
    if unseen_blockers > 0 {
        node["issueDependenciesSummary"][UNSEEN] = json!(unseen_blockers);
    }
    // A history the port says may be cut is left out, as a page that dropped
    // it: the guard then reads it whole by name.
    if !t.history.more {
        node[TIMELINE] = json!({ "nodes": events });
    }
    if let Some(name) = d.kind.as_ref().and_then(kind_name) {
        node["issueType"] = json!({ "name": name });
    }
    Ok(Open {
        number: number.get(),
        labels,
        node,
    })
}

/// The page's timeline nodes of one issue: the board's page and the
/// snapshot's answer of a cut issue write the same array with it.
pub(crate) struct TimelineNodes(Vec<TimelineNode>);

impl Serialize for TimelineNodes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

/// One timeline event as the page writes it.
struct TimelineNode {
    kind: &'static str,
    created: Option<String>,
    by: Option<Node>,
    label: Option<TimelineLabel>,
}

/// The label a timeline event carries: the site's id when the read gave
/// one, and the name.
struct TimelineLabel {
    id: Option<String>,
    name: String,
}

impl Serialize for TimelineNode {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        m.serialize_entry("__typename", &self.kind)?;
        m.serialize_entry(CREATED, &self.created)?;
        m.serialize_entry("actor", &self.by)?;
        if let Some(l) = &self.label {
            m.serialize_entry("label", l)?;
        }
        m.end()
    }
}

impl Serialize for TimelineLabel {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(2))?;
        m.serialize_entry("id", &self.id)?;
        m.serialize_entry("name", &self.name)?;
        m.end()
    }
}

/// The typed events as the page's timeline nodes: labeled, unlabeled,
/// renamed and reopened, each with its label, actor and stamp. An event of a mark with
/// no label authorises nothing and is left out. The board's page and the
/// snapshot's answer of a cut issue are written with it, the one owner of
/// the mapping.
pub(crate) fn event_nodes(
    events: &[TicketEvent],
    who: &Who,
    mark: &dyn Fn(&Mark) -> String,
) -> TimelineNodes {
    TimelineNodes(
        events
            .iter()
            .filter_map(|e| {
                let (kind, m) = match &e.what {
                    Happened::Marked(m) => ("LabeledEvent", Some(m)),
                    Happened::Unmarked(m) => ("UnlabeledEvent", Some(m)),
                    Happened::Retitled { .. } => ("RenamedTitleEvent", None),
                    Happened::Reopened => ("ReopenedEvent", None),
                    _ => return None,
                };
                let label = match m {
                    None => None,
                    Some(m) => {
                        let name = mark(m);
                        if name.is_empty() {
                            return None;
                        }
                        Some(TimelineLabel {
                            id: e.mark_id.as_ref().map(|i| i.as_str().to_string()),
                            name,
                        })
                    }
                };
                Some(TimelineNode {
                    kind,
                    created: e.at.map(stamp),
                    by: who.actor(e.by.as_ref()),
                    label,
                })
            })
            .collect(),
    )
}

/// A time as the page writes it.
fn stamp(at: At) -> String {
    iso(at.secs())
}

/// The blueprints port's answer of several bodies' edits read together.
pub type EditsRead = Got<Vec<(BlueprintNo, Got<Whole<Edit>>)>>;

/// Issue `n`'s body edits, from the blueprints port's read of several
/// together (`Blueprints::body_edits_together`), as the history
/// `edit_holds` reads beside the issue's last edit: its nodes newest
/// first, each its stamp and editor. One the site cannot name
/// (`Account::names_nobody`) is nobody: it holds whatever the allowed list
/// names. A history the port says is cut,
/// or whose own parts disagree (a version deleted from it among them), has
/// no nodes: it holds that issue as one by nobody known and the poll goes
/// on, so no edit of a history stops the poll. A read the port fails
/// whole, an `Unread(Inconsistent)` among them, is no issue's own: it is a
/// failed read of each, as is any other failure and an issue the read
/// gives no answer for. A failed read carries the outcome's line and ends
/// the poll when the rules need it.
pub fn history(read: &EditsRead, n: u64, who: &Who) -> Value {
    let malformed = Err(Outcome::Unread(Unread::Malformed));
    let own = match read {
        Ok(each) => (each.iter().find(|(no, _)| no.get() == n)).map_or(&malformed, |(_, got)| got),
        Err(whole) => return json!(FailedRead::of(whole)),
    };
    match own {
        Ok(edits) => {
            let nodes: Vec<Value> = (edits.items().iter().rev())
                .map(|e| {
                    let by = e.by.as_ref().filter(|a| !a.names_nobody());
                    json!({"editedAt": stamp(e.at), "editor": who.actor(by)})
                })
                .collect();
            json!({"totalCount": nodes.len(), "nodes": nodes})
        }
        Err(Outcome::Unread(why)) if past_judging(why) => json!({"unjudged": true}),
        Err(o) => json!(FailedRead::of(o)),
    }
}

/// Whether an edit history that could not be read whole will read no better
/// at the next poll: it holds as an edit by nobody.
pub(super) fn past_judging(why: &Unread) -> bool {
    matches!(why, Unread::Cut | Unread::Inconsistent | Unread::TooLarge)
}

/// The repository a change's head is in, as far as this project knows: its
/// own, or none for a fork's.
pub(super) fn head_repo<'a>(c: &ChangeDigest, words: &Words<'a>) -> Option<&'a str> {
    (!c.from_fork).then_some(words.repo)
}

/// The open changes carrying the refreshing mark, as the list the clean-up
/// of the marks reads them: each its number and its labels by name. A mark
/// with no label names nothing and is left out.
pub(super) fn refreshing_items(items: &[ChangeItem], mark: &dyn Fn(&Mark) -> String) -> Vec<Value> {
    items
        .iter()
        .map(|i| {
            let labels = (i.change.marks.iter())
                .map(mark)
                .filter(|l| !l.is_empty())
                .map(|l| json!({"name": l}))
                .collect::<Vec<_>>();
            json!({"number": i.change.no.get(), "labels": labels})
        })
        .collect()
}

/// A change's events as the REST events list gives them, the shape
/// `queue_shapes::events` writes from a page's timeline: labeled and unlabeled,
/// each with its label, actor and stamp. An event of a mark with no label
/// is left out there and here.
pub(super) fn change_activity(events: &[ChangeEvent], mark: &dyn Fn(&Mark) -> String) -> Value {
    Value::Array(
        events
            .iter()
            .filter_map(|e| {
                let event = match &e.what {
                    ChangeHappened::Marked(m) => ("labeled", Some(m)),
                    ChangeHappened::Unmarked(m) => ("unlabeled", Some(m)),
                    _ => return None,
                };
                let label = match event.1 {
                    None => None,
                    Some(m) => {
                        let name = mark(m);
                        if name.is_empty() {
                            return None;
                        }
                        Some(json!({"name": name}))
                    }
                };
                Some(json!({
                    "event": event.0,
                    "label": label,
                    "actor": e.by.as_ref().map(|a| json!({"login": a.login.as_str()})),
                    "created_at": stamp(e.at),
                }))
            })
            .collect(),
    )
}

/// Whether a ticket is open, in the page's word: the word the pull
/// request's closing nodes carry the state in.
fn ticket_state_word(state: &TicketState) -> &'static str {
    match state {
        TicketState::Open => "OPEN",
        _ => "CLOSED",
    }
}

/// One change as the pull request node the refresh rules read: the fields
/// of GraphQL's pull request, the closing information taken from the
/// board's `work` the queue read of the same poll (the state of each issue
/// it closes, its labels by name, and the open changes that close it). A
/// closing issue whose item the board failed, or whose open list came back
/// holding more than it took, fails the node: a closing list that cannot
/// be trusted is no answer about conflicts. `refresh` reads one pull request
/// with it too, from its own two reads of the site.
pub(crate) fn pull(c: &ChangeDigest, work: &OpenWork, words: &Words) -> Value {
    let named = |marks: &[Mark]| -> Vec<Value> {
        marks
            .iter()
            .map(words.mark)
            .filter(|l| !l.is_empty())
            .map(|l| json!({"name": l}))
            .collect()
    };
    let mut nodes = Vec::new();
    for r in &c.closes {
        let Ref::Here(no) = r else { continue };
        let n = no.get();
        let item = (work.items.items().iter())
            .find(|(k, _)| matches!(k, TicketKey::Number(k) if k.get() == n));
        match item {
            // An issue the open page does not name is closed, as the page
            // reads every issue it does not hold.
            None => nodes.push(json!({
                "number": n, "state": "CLOSED", "labels": {"nodes": []},
                "closedByPullRequestsReferences": {"nodes": []},
            })),
            Some((_, Err(_))) => return json!({"failed": true}),
            Some((_, Ok(i))) => {
                if i.changes.more {
                    return json!({"failed": true});
                }
                let open: Vec<Value> = (i.changes.items.iter())
                    .filter(|d| d.state == ChangeState::Open)
                    .map(|d| json!({"number": d.no.get(), "state": "OPEN"}))
                    .collect();
                nodes.push(json!({
                    "number": n,
                    "state": ticket_state_word(&i.ticket.digest.state),
                    "labels": {"nodes": named(&i.ticket.digest.marks)},
                    "closedByPullRequestsReferences": {"nodes": open},
                }));
            }
        }
    }
    let mergeable = match c.merge_state {
        Mergeable::Yes => "MERGEABLE",
        Mergeable::No(NotMergeable::Conflict) => "CONFLICTING",
        Mergeable::No(_) => "MERGEABLE",
        Mergeable::Unknown => "UNKNOWN",
    };
    json!({
        "number": c.no.get(),
        "url": c.link.as_str(),
        "state": state_word(&c.state),
        "isDraft": c.draft,
        "isCrossRepository": c.from_fork,
        "headRefOid": c.head_commit.as_str(),
        "baseRefName": c.base.as_str(),
        "baseRefOid": c.base_commit.as_str(),
        "mergeable": mergeable,
        "author": words.who.actor(c.author.as_ref()),
        "headRepository": {"nameWithOwner": head_repo(c, words)},
        "labels": {"nodes": named(&c.marks)},
        "closingIssuesReferences": {"totalCount": nodes.len(), "nodes": nodes},
    })
}

/// An issue type's name as the site writes it, as `Kind::named` reads it.
fn kind_name(k: &Kind) -> Option<String> {
    let name = match k {
        Kind::Feature => "Feature",
        Kind::Bug => "Bug",
        Kind::Task => "Task",
        Kind::Epic => "Epic",
        Kind::Other(n) => n.as_str(),
        _ => return None,
    };
    Some(name.to_string())
}

/// The page of a world of the ports' fake, for the tests of the reads: the
/// world through the fake's board and this mapping, each mark spelt as
/// `host/labels.tsv` names it, as GitHub's site spells it.
#[cfg(test)]
pub(crate) mod fake {
    use super::super::who::nobody;
    use super::{queue, Mapped, Open, Words};
    use std::num::NonZeroU32;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{
        Actor, BoardAsk, Bound, Caller, ChangeDigest, ChangeStates, Depth, Got, HappenedKind, Mark,
        OpenWork, Scope, Site, Window, ALL_MAX,
    };

    const THE_TABLE: &str = include_str!("../../../../host/labels.tsv");

    /// The repository the tests' worlds are.
    pub(crate) const REPO: &str = "acme/widget";

    /// The label whose latest column is the port word `word`. The one
    /// lookup the tests of this crate share: they hold a word, not a mark.
    pub(crate) fn label_of_word(word: &str) -> Option<String> {
        THE_TABLE.lines().find_map(|l| {
            let cols: Vec<&str> = l.split('\t').collect();
            (cols.last() == Some(&word)).then(|| cols[0].to_string())
        })
    }

    /// A mark's label as `host/labels.tsv` names it, a project's own mark
    /// by its name.
    pub(crate) fn label(m: &Mark) -> String {
        let word = match m {
            Mark::Act(a) => format!("Act::{a:?}"),
            Mark::State(s) => format!("State::{s:?}"),
            Mark::Choice(c) => format!("Choice::{c:?}"),
            Mark::Epic => "Mark::Epic".to_string(),
            Mark::Project(name) => return name.as_str().to_string(),
            _ => return String::new(),
        };
        label_of_word(&word).unwrap_or_default()
    }

    /// The open work of `world` as the queue asks the board for it.
    pub(crate) fn work(world: &World) -> OpenWork {
        try_open_work(world).expect("the queue read answers the test world")
    }

    /// `work` with its own answer: the page carries items the board read
    /// refused for their own keys, and Err is what stopped the read
    /// whole, so a test can see either instead of unwrapping it (#4050).
    pub(crate) fn try_open_work(world: &World) -> Got<OpenWork> {
        let site = FakeSite::new(world);
        let mut board = site
            .board(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history_by_kind = vec![
            (HappenedKind::Marked, Window::Whole(ALL_MAX)),
            (HappenedKind::Unmarked, Window::Whole(ALL_MAX)),
            (HappenedKind::Retitled, Window::Whole(ALL_MAX)),
        ];
        ask.changes = Some((
            ChangeStates::All,
            Window::Last(NonZeroU32::new(20).unwrap()),
        ));
        board.open_work(&ask, Bound::new(100).unwrap())
    }

    /// The board's answer and the open changes mapped, each mark spelt by the
    /// table.
    pub(crate) fn mapped(work: &OpenWork, pulls: Option<&[ChangeDigest]>) -> Mapped {
        let words = Words {
            repo: REPO,
            mark: &label,
            who: nobody(),
        };
        queue(work, pulls, None, &words)
    }

    /// The open issues of the work, as the queue's page gives them. Every
    /// item maps: a test world holds none the seam refuses.
    pub(crate) fn page_of(work: &OpenWork) -> Vec<Open> {
        let m = mapped(work, None);
        assert!(m.unread.is_empty(), "{:?}", m.unread);
        m.queue.open
    }

    /// The open issues of `world` in the board's order, as the queue's page
    /// gives them.
    pub(crate) fn page(world: &World) -> Vec<Open> {
        page_of(&work(world))
    }
}

#[cfg(test)]
mod tests {
    use super::super::who::nobody;
    use super::*;
    use crate::read::queue_shapes;
    use std::num::NonZeroU32;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::AccountKind;
    use tehas_ports::{
        Act, Actor, BoardAsk, Bound, Caller, ChangeStates, Depth, HappenedKind, Item, Scope, Site,
        Unread, Window, ALL_MAX,
    };

    const REPO: &str = "acme/widget";

    /// The ask the queue makes of the board: no notes, every mark's events
    /// whole with the reopenings and the newest rename, and the changes that
    /// close each item.
    fn ask(history: Option<Window>) -> BoardAsk {
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        match history {
            Some(window) => ask.history = Some(window),
            None => {
                ask.history_by_kind = vec![
                    (HappenedKind::Marked, Window::Whole(ALL_MAX)),
                    (HappenedKind::Unmarked, Window::Whole(ALL_MAX)),
                    (HappenedKind::Retitled, Window::Last(NonZeroU32::MIN)),
                    (HappenedKind::Reopened, Window::Whole(ALL_MAX)),
                ];
            }
        }
        ask.changes = Some((
            ChangeStates::All,
            Window::Last(NonZeroU32::new(20).unwrap()),
        ));
        ask
    }

    /// The world through the fake's board, mapped, with the fake's spelling
    /// of a mark as the site's.
    fn mapped(world: &World, history: Option<Window>) -> Mapped {
        let site = FakeSite::new(world);
        let mut board = site
            .board(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let work = board
            .open_work(&ask(history), Bound::new(100).unwrap())
            .unwrap();
        let name = |m: &Mark| site.mark_name(m);
        queue(
            &work,
            None,
            None,
            &Words {
                repo: REPO,
                mark: &name,
                who: nobody(),
            },
        )
    }

    /// An issue opened again twice stands on the page whole, both times
    /// with it, so it costs no read of its own.
    #[test]
    fn every_reopening_stands_on_the_page() {
        let world = [900, 950].into_iter().fold(blocked(), |w, at| {
            w.ticket(21, |t| {
                t.event(Happened::Reopened, Some("bob"), Some(At::new(at)))
            })
        });
        let m = mapped(&world, None);
        let one = m.queue.open.iter().find(|o| o.number == 21).unwrap();
        let events = queue_shapes::events(&one.node);
        let again: Vec<&Value> = (events.as_array().unwrap().iter())
            .filter(|e| e["event"] == "reopened")
            .collect();
        assert_eq!(again.len(), 2, "{events}");
        assert_eq!(again[1]["actor"]["login"], json!("bob"));
        assert_eq!(again[1]["created_at"], json!(stamp(At::new(950))));
    }

    fn numbers(m: &Mapped) -> Vec<u64> {
        m.queue.open.iter().map(|o| o.number).collect()
    }

    /// The blocked world of `read::build`'s poll tests: #21, #22 and #23,
    /// each "issue n" with "a body", filed by alice and blocked by her.
    fn blocked() -> World {
        let world = World::new();
        [21, 22, 23].into_iter().fold(world, |w, n| {
            w.ticket(n, |t| {
                t.title(&format!("issue {n}"))
                    .text("a body")
                    .author("alice")
                    .act(Act::Block, "alice")
            })
        })
    }

    /// `TicketDigest.labels` is for display alone, never a decision input
    /// (ports Decided 130): this seam is the dispatcher's one reader of a
    /// digest, and `decide` reads only what it maps. A world whose tickets
    /// carry label names their marks do not give maps the same as one
    /// without them.
    #[test]
    fn the_label_names_of_a_digest_are_never_read() {
        let page = |m: &Mapped| {
            m.queue
                .open
                .iter()
                .map(|o| (o.number, o.labels.clone(), o.node.clone()))
                .collect::<Vec<_>>()
        };
        let named_world = blocked();
        for n in [21, 22, 23] {
            let key = TicketKey::Number(n.try_into().unwrap());
            for name in ["act:approve", "state:running", "anything"] {
                named_world.label(&key, name);
            }
        }
        let none = mapped(&blocked(), None);
        let named = mapped(&named_world, None);
        assert_eq!(numbers(&none), [21, 22, 23]);
        assert_eq!(page(&named), page(&none));
        assert_eq!(named.unread.len(), none.unread.len());
    }

    #[test]
    fn each_open_ticket_is_an_issue_of_the_page_as_the_snapshot_reads_it() {
        let world = blocked();
        let at = iso(world.now().secs());
        let m = mapped(&world, None);
        assert_eq!(numbers(&m), [21, 22, 23], "the board's order");
        assert!(m.unread.is_empty());
        let o = &m.queue.open[0];
        assert_eq!(o.labels, ["act:block"]);
        let i = queue_shapes::issue(o);
        assert_eq!(
            i["work"],
            json!({"number": 21, "state": "open", "title": "issue 21", "body": "a body",
                "rawBody": "a body",
                "labels": [{"name": "act:block"}],
                "parts": [],
                "sub_issues_summary": {"total": 0, "completed": 0},
                "issue_dependencies_summary": {"blocked_by": 0}})
        );
        assert_eq!(
            i["view"],
            json!({"title": "issue 21", "body": "a body", "rawBody": "a body", "state": "OPEN",
                "labels": [{"name": "act:block"}]})
        );
        let alice = json!({"login": "alice", "databaseId": "id-alice"});
        assert_eq!(
            i["edit"],
            json!({"lastEditedAt": null, "editor": null, "body": "a body", "rawBody": "a body", "title": "issue 21",
                CREATED: at, "author": alice})
        );
        assert_eq!(
            i["events"],
            json!([{"event": "labeled", "label": {"id": "LA_act:block", "name": "act:block"},
                "actor": {"login": "alice"}, "created_at": at}])
        );
        assert_eq!(i["prs"], json!([]));
        assert!(
            !queue_shapes::dropped_events(o, &[]),
            "the guard vouches for it"
        );
        assert!(queue_shapes::has_event_of(o, "act:block"));
    }

    /// #21 of the fake's board with its ticket's raw text, its blueprint's
    /// kept as `blueprint` makes it.
    fn raw_page(blueprint: impl Fn(&mut Vec<tehas_ports::Blueprint>)) -> Open {
        page_for(nobody(), blueprint)
    }

    /// The same page as `who` names the accounts on it.
    fn page_for(who: &Who, blueprint: impl Fn(&mut Vec<tehas_ports::Blueprint>)) -> Open {
        let world = blocked();
        let site = FakeSite::new(&world);
        let mut board = site
            .board(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let work = board
            .open_work(&ask(None), Bound::new(100).unwrap())
            .unwrap();
        let mut item = (work.items.into_items().into_iter())
            .find(|(k, _)| *k == TicketKey::Number(21.try_into().unwrap()))
            .and_then(|(_, i)| i.ok())
            .unwrap();
        item.ticket.raw = Some("the ticket's raw text".into());
        blueprint(&mut item.blueprints);
        let name = |m: &Mark| site.mark_name(m);
        let words = Words {
            repo: REPO,
            mark: &name,
            who,
        };
        issue(&item, &words).unwrap()
    }

    /// The last editor counts by the number on record: another account of a
    /// listed login, or one of no number, is named so that no list holds it.
    #[test]
    fn the_last_editor_of_the_page_counts_by_the_id_on_record() {
        let d = tehas_core::testdir::TestDir::new("last-editor");
        let ids = d.path().join(tehas_core::accounts::FILE);
        std::fs::create_dir_all(ids.parent().unwrap()).unwrap();
        std::fs::write(ids, "alice 510\n").unwrap();
        let who = Who::new(d.path(), &["alice".to_string()], "", "acme-factory[bot]");
        for (id, name) in [
            (Some("510"), "alice"),
            (Some("999"), "alice#999"),
            (None, "alice#"),
        ] {
            let page = page_for(&who, |b| {
                let mut by = tehas_ports::Account::new(
                    tehas_ports::Realm::CodeHost,
                    tehas_ports::Login::new("alice"),
                    AccountKind::Person,
                );
                by.id = id.map(tehas_ports::AccountId::new);
                b[0].editor = Some(by);
            });
            assert_eq!(page.node["editor"]["login"], json!(name));
        }
    }

    /// The body and the raw body of each record, None where it has no such
    /// key.
    fn bodies(open: &Open) -> [(&'static str, [Option<String>; 2]); 3] {
        let page = queue_shapes::issue(open);
        ["work", "edit", "view"].map(|record| {
            let of = |key| page[record].get(key).map(|v| v.to_string());
            (record, [of("body"), of(RAW_BODY)])
        })
    }

    /// The raw body stands beside the body in the three records, whole, from
    /// the blueprint that is the same item.
    #[test]
    fn the_page_carries_the_raw_body_of_the_same_item() {
        let long = format!("{}\r\nthe end\r\n", "word ".repeat(60));
        let page = |raw: &str| raw_page(|b| b[0].raw = Some(raw.into()));
        let want = |raw: &str| {
            let held = [json!("a body"), json!(raw)].map(|v| Some(v.to_string()));
            ["work", "edit", "view"].map(|record| (record, held.clone()))
        };
        assert_eq!(
            [bodies(&page("")), bodies(&page(&long))],
            [want(""), want(&long)]
        );
    }

    /// With no blueprint that is the same item, or one with no raw body, the
    /// records have no `rawBody` key.
    #[test]
    fn the_raw_body_is_left_out_where_the_same_item_has_none() {
        let other = |b: &mut Vec<tehas_ports::Blueprint>| {
            b[0].no = tehas_ports::BlueprintNo::new(99).unwrap();
            b[0].raw = Some("another item's".into());
        };
        let pages = [
            raw_page(Vec::clear),
            raw_page(other),
            raw_page(|b| b[0].raw = None),
        ];
        let held = [Some(json!("a body").to_string()), None];
        let want = ["work", "edit", "view"].map(|record| (record, held.clone()));
        assert_eq!(
            pages.each_ref().map(bodies),
            [want.clone(), want.clone(), want]
        );
    }

    /// The work record reads its promise from the text as the site holds
    /// it: a word in the read text alone says nothing, and one in the
    /// site's text says it.
    #[test]
    fn the_work_record_promises_from_the_text_as_the_site_holds_it() {
        use crate::snapshot::{Snapshot, Work};
        let promise = "screenshot goes here";
        let said = |body: &str, raw: &str| {
            let open = raw_page(|b| {
                b[0].body = body.into();
                b[0].raw = Some(raw.into());
            });
            let page = queue_shapes::issue(&open);
            let held = page["work"][RAW_BODY].as_str() == Some(raw);
            let s = Snapshot::parse(&json!({"issues": {"21": page}}));
            let Some(Work::Issue(w)) = &s.issues[&21].work else {
                panic!("#21 is read");
            };
            (held, crate::text::promise_of(&w.strings))
        };
        assert_eq!(
            [said("plain words", promise)],
            [(true, Some(promise.to_string()))]
        );
    }

    /// The work record holds its files on the site's word, stamped at the
    /// queue read, not on the text's shape: a listed file answers for every
    /// promise, an empty list lets the promise speak, and a list the poll
    /// could not read holds the judge. An unread list is never taken for an
    /// empty one.
    #[test]
    fn the_work_record_holds_files_on_the_sites_word_not_the_texts_shape() {
        use crate::snapshot::{Snapshot, Work};
        let promise = "screenshot goes here";
        let link =
            "https://github.com/user-attachments/assets/00000000-0000-4000-8000-000000000001";
        let said = |attachments: Value| {
            let mut open = raw_page(|b| {
                let said = format!("It looks like this: ![s]({link}), {promise}");
                b[0].body = said.clone();
                b[0].raw = Some(said);
            });
            open.node["attachments"] = attachments;
            let page = queue_shapes::issue(&open);
            let s = Snapshot::parse(&json!({"issues": {"21": page}}));
            let Some(Work::Issue(w)) = &s.issues[&21].work else {
                panic!("#21 is read");
            };
            (w.linked(), w.promised())
        };
        // The site answers an empty list: the promise says it all.
        assert_eq!(said(json!([])), (Some(false), Some(promise.to_string())));
        // The site lists the file the text links: the file answers for the
        // promise.
        assert_eq!(said(json!([link])), (Some(true), None));
        // A list the poll could not read is neither an answer nor an empty
        // one: the judge holds.
        assert_eq!(said(Value::Null), (None, None));
    }

    /// A record with no raw body and one with a null are read the same, as
    /// the snapshot and as the finish step read them.
    #[test]
    fn a_record_with_no_raw_body_reads_as_one_with_a_null() {
        use tehas_core::{approval::body_sha256, events::EditRecord};
        let page = queue_shapes::issue(&raw_page(|b| b[0].raw = None));
        let read = |page: &serde_json::Map<String, Value>| {
            let s = crate::snapshot::Snapshot::parse(&json!({"issues": {"21": page}}));
            let edit = &page["edit"];
            [
                format!("{:?}", s.issues),
                body_sha256(edit),
                format!("{:?}", EditRecord::parse(edit)),
            ]
        };
        let nulls = ["work", "edit", "view"].map(|record| {
            let mut page = page.clone();
            page[record][RAW_BODY] = Value::Null;
            (record, read(&page))
        });
        let want = ["work", "edit", "view"].map(|record| (record, read(&page)));
        assert_eq!(nulls, want);
    }

    #[test]
    fn a_history_the_port_may_have_cut_is_one_the_guard_reads_again() {
        let world = blocked().ticket(21, |t| t.act(Act::Approve, "alice"));
        let m = mapped(&world, Some(Window::Last(NonZeroU32::MIN)));
        let o = &m.queue.open[0];
        assert_eq!(o.labels, ["act:block", "act:approve"]);
        assert!(o.node.get(TIMELINE).is_none());
        assert!(queue_shapes::dropped_events(o, &[]));
    }

    #[test]
    fn a_ticket_the_seam_cannot_give_holds_and_is_never_an_issue() {
        // A split world's keys are no numbers.
        let split = World::split().ticket(3, |t| t.title("keyed"));
        let m = mapped(&split, None);
        assert!(m.queue.open.is_empty());
        let unread: Vec<_> = m.unread.iter().map(|(_, why)| why.clone()).collect();
        assert_eq!(unread, [UNSUPPORTED]);
        // A mark the site cannot name.
        let world = blocked().ticket(22, |t| t.mark(Mark::Unknown));
        let m = mapped(&world, None);
        assert_eq!(numbers(&m), [21, 23]);
        assert_eq!(m.unread.len(), 1);
        assert_eq!(m.unread[0].0, TicketKey::Number(22.try_into().unwrap()));
    }

    #[test]
    fn a_failed_item_is_unread_with_its_outcome() {
        let mut work = OpenWork::default();
        let key = TicketKey::Number(9.try_into().unwrap());
        let cut = Outcome::Unread(Unread::Cut);
        work.items = tehas_ports::Whole::new(vec![(key.clone(), Err(cut.clone()))]);
        let name = |_: &Mark| String::new();
        let m = queue(
            &work,
            None,
            None,
            &Words {
                repo: REPO,
                mark: &name,
                who: nobody(),
            },
        );
        assert!(m.queue.open.is_empty());
        assert_eq!(m.unread, [(key, cut)]);
    }

    #[test]
    fn parts_blockers_parent_and_type_are_the_page_s_summaries() {
        let world = World::new()
            .ticket(11, |t| t.title("open blocker"))
            .ticket(12, |t| t.closed(tehas_ports::CloseReason::Done))
            .ticket(13, |t| t)
            .ticket(14, |t| t.closed(tehas_ports::CloseReason::Done))
            .ticket(7, |t| {
                t.blocker(Item::Ticket(TicketKey::Number(11.try_into().unwrap())))
                    .blocker(Item::Ticket(TicketKey::Number(12.try_into().unwrap())))
                    .part(TicketKey::Number(13.try_into().unwrap()))
                    .part(TicketKey::Number(14.try_into().unwrap()))
                    .kind(Kind::named("Improvement"))
            });
        let m = mapped(&world, None);
        let o = m.queue.open.iter().find(|o| o.number == 7).unwrap();
        let work = &queue_shapes::issue(o)["work"];
        assert_eq!(work["issue_dependencies_summary"], json!({"blocked_by": 1}));
        assert_eq!(
            work["sub_issues_summary"],
            json!({"total": 2, "completed": 1})
        );
        assert_eq!(
            o.node.pointer("/issueType/name"),
            Some(&json!("Improvement"))
        );
        let part = m.queue.open.iter().find(|o| o.number == 13).unwrap();
        assert_eq!(queue_shapes::issue(part)["work"]["parent"], json!(7));
    }

    #[test]
    fn a_ticket_that_cannot_be_seen_counts_once_for_each_entry_and_has_no_number() {
        let world = World::new()
            .ticket(13, |t| t)
            .ticket(7, |t| {
                t.part(TicketKey::Number(13.try_into().unwrap()))
                    .unseen_parts(2)
                    .unseen_blockers(2)
            })
            .ticket(8, |t| t.unseen_parts(1));
        let m = mapped(&world, None);
        let work = |n: u64| {
            let o = m.queue.open.iter().find(|o| o.number == n).unwrap();
            queue_shapes::issue(o)["work"].clone()
        };
        assert_eq!(
            work(7)["sub_issues_summary"],
            json!({"total": 3, "completed": 0, "unseen": 2})
        );
        assert_eq!(
            work(7)["issue_dependencies_summary"],
            json!({"blocked_by": 2, "unseen": 2})
        );
        assert_eq!(work(7)["parts"], json!([13]));
        assert_eq!(work(8)["parts"], json!([]));
        assert_eq!(
            work(8)["issue_dependencies_summary"],
            json!({"blocked_by": 0})
        );
    }

    #[test]
    fn an_epic_lists_its_own_parts_by_number() {
        let world = World::new()
            .ticket(13, |t| t)
            .ticket(14, |t| t.closed(tehas_ports::CloseReason::Done))
            .ticket(7, |t| {
                t.part(TicketKey::Number(13.try_into().unwrap()))
                    .part(TicketKey::Number(14.try_into().unwrap()))
            });
        let m = mapped(&world, None);
        let of = |n: u64| {
            let o = m.queue.open.iter().find(|o| o.number == n).unwrap();
            queue_shapes::issue(o)["work"]["parts"].clone()
        };
        assert_eq!(of(7), json!([13, 14]));
        // Read, and none: not the same as a list nobody read.
        assert_eq!(of(13), json!([]));
    }

    #[test]
    fn an_edited_body_is_the_edit_record_of_the_same_item() {
        let world = blocked();
        world.advance(60);
        world.edit_elsewhere(&world.key(21), "a new body", "bob");
        let at = iso(world.now().secs());
        let m = mapped(&world, None);
        let edit = &queue_shapes::issue(&m.queue.open[0])["edit"];
        assert_eq!(edit["body"], "a new body");
        assert_eq!(edit["lastEditedAt"], json!(at));
        assert_eq!(edit["editor"]["login"], "bob");
    }

    #[test]
    fn the_changes_that_close_an_issue_are_its_pull_requests_and_own_pull_reads_them() {
        let world = blocked()
            .change(30, "work-21", |c| c.closes(21).author("tehas-bot"))
            .change(31, "other-21", |c| {
                c.closes(21)
                    .author("mallory")
                    .state(ChangeState::Closed { at: At::new(1) })
            });
        let m = mapped(&world, None);
        let prs = queue_shapes::issue(&m.queue.open[0])["prs"].clone();
        assert_eq!(
            prs[0],
            json!({"url": "https://fake.test/fake/project/c/30", "state": "OPEN",
                "isCrossRepository": false,
                "author": {"login": "tehas-bot", "databaseId": "id-tehas-bot"},
                "headRepository": {"nameWithOwner": REPO}})
        );
        assert_eq!(prs[1]["state"], "CLOSED");
        let own = |p: &serde_json::Value| {
            tehas_core::accounts::own_pull(p, REPO, "tehas-bot", |a| a == "alice")
        };
        assert!(own(&prs[0]));
        assert!(!own(&prs[1]), "another author's stays out, in dispatch");
    }

    /// The pull request a refresh pushes to is the app's own: a person with the
    /// app's bare name did not write one of its.
    #[test]
    fn a_pull_request_by_a_person_named_as_the_app_is_not_its_own_to_refresh() {
        let world = blocked().change(30, "work", |c| c.author("tehas-bot"));
        let site = FakeSite::new(&world);
        let mut host = site
            .code_host(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let changes = host.changes(&Default::default(), Bound::new(100).unwrap());
        let mut pull = changes.unwrap().into_items().remove(0);
        let d = tehas_core::testdir::TestDir::new("own-pull");
        let who = Who::new(d.path(), &[], "", "tehas-bot[bot]");
        let name = |_: &Mark| String::new();
        let words = Words {
            repo: REPO,
            mark: &name,
            who: &who,
        };
        for (kind, own) in [(AccountKind::Bot, true), (AccountKind::Person, false)] {
            pull.author.as_mut().unwrap().kind = kind;
            let page = super::pull(&pull, &OpenWork::default(), &words);
            let got = tehas_core::accounts::own_pull(&page, REPO, "tehas-bot", |_| false);
            assert_eq!(got, own, "{page}");
        }
    }

    #[test]
    fn the_open_pull_requests_are_rule_six_s_nodes_and_a_fork_s_head_is_not_ours() {
        let world = blocked().change(30, "work", |c| c.body("Fixes #21").author("tehas-bot"));
        let site = FakeSite::new(&world);
        let mut host = site
            .code_host(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let filter = tehas_ports::ChangeFilter {
            bodies: true,
            ..Default::default()
        };
        let mut pulls = host
            .changes(&filter, Bound::new(100).unwrap())
            .unwrap()
            .into_items();
        let mut fork = pulls[0].clone();
        fork.from_fork = true;
        pulls.push(fork);
        let name = |_: &Mark| String::new();
        let words = Words {
            repo: REPO,
            mark: &name,
            who: nobody(),
        };
        let m = queue(&OpenWork::default(), Some(&pulls), None, &words);
        let nodes = m.queue.open_pulls.unwrap();
        assert_eq!(
            nodes[0],
            json!({"number": 30, "body": "Fixes #21", "isCrossRepository": false,
                "author": {"login": "tehas-bot", "databaseId": "id-tehas-bot"},
                "headRepository": {"nameWithOwner": REPO}})
        );
        assert_eq!(nodes[1]["headRepository"]["nameWithOwner"], json!(null));
        assert!(queue(&OpenWork::default(), None, None, &words)
            .queue
            .open_pulls
            .is_none());
    }

    #[test]
    fn the_owner_s_types_are_named_as_the_site_writes_them() {
        let name = |_: &Mark| String::new();
        let words = Words {
            repo: REPO,
            mark: &name,
            who: nobody(),
        };
        let kinds = [Kind::Task, Kind::named("Improvement"), Kind::Unknown];
        let m = queue(&OpenWork::default(), None, Some(&kinds), &words);
        assert_eq!(m.queue.issue_types.unwrap(), ["Task", "Improvement"]);
    }

    /// A body's edits through the port read as the history `edit_holds`
    /// judges: an outside edit before an allowed one still holds, an
    /// issue's own cut or inconsistent history holds as nobody's and the
    /// poll goes on, and a failed read, a read failed whole among them, is
    /// one the rules wait on, with why.
    #[test]
    fn a_body_s_edits_read_as_the_history_the_holds_judge() {
        use tehas_core::events::{edit_history_unread, edit_holds};
        use tehas_ports::{Account, Login, Passing, Realm, Sent};
        let edit = |by: Option<&str>, at: &str| {
            let mut e = Edit::new(At::new(tehas_core::time::from_iso(at).unwrap()));
            e.by = by.map(|l| Account::new(Realm::CodeHost, Login::new(l), AccountKind::Person));
            e
        };
        let seven = BlueprintNo::new(7).unwrap();
        let own =
            |got: Got<Whole<Edit>>| history(&Ok(vec![(seven, got)]), 7, crate::read::who::nobody());
        let edits = Ok(Whole::new(vec![
            edit(Some("mallory"), "2026-01-02T10:01:00Z"),
            edit(Some("alice"), "2026-01-02T10:05:00Z"),
        ]));
        let h = own(edits);
        assert_eq!(
            h,
            json!({"totalCount": 2, "nodes": [
                {"editedAt": "2026-01-02T10:05:00Z", "editor": {"login": "alice", "databaseId": null}},
                {"editedAt": "2026-01-02T10:01:00Z", "editor": {"login": "mallory", "databaseId": null}}]})
        );
        let ours = |w: &str| w == "alice";
        let record = |h: Value| {
            json!({"lastEditedAt": "2026-01-02T10:05:00Z", "editor": {"login": "alice"},
                "userContentEdits": h})
        };
        let since = "2026-01-02T10:00:00Z";
        assert_eq!(
            edit_holds(&record(h), since, "alice", &ours).as_deref(),
            Some("mallory")
        );
        let by_alice = own(Ok(Whole::new(vec![edit(
            Some("alice"),
            "2026-01-02T10:05:00Z",
        )])));
        assert_eq!(edit_holds(&record(by_alice), since, "alice", &ours), None);
        let nobody = own(Ok(Whole::new(vec![edit(None, "2026-01-02T10:05:00Z")])));
        assert_eq!(
            edit_holds(&record(nobody), since, "alice", &ours).as_deref(),
            Some("unknown")
        );
        // The GitHub adapter answers an edit by a deleted account as its
        // ghost: no id, no kind (console/github/tests/edits.rs). It is
        // nobody, even to a list that names the login.
        let ghost = Account::new(Realm::CodeHost, Login::new("ghost"), AccountKind::Unknown);
        let mut by_ghost = edit(None, "2026-01-02T10:05:00Z");
        by_ghost.by = Some(ghost);
        let by_ghost = own(Ok(Whole::new(vec![by_ghost])));
        assert_eq!(by_ghost["nodes"][0]["editor"], json!(null));
        let ghost_too = |w: &str| w == "alice" || w == "ghost";
        assert_eq!(
            edit_holds(&record(by_ghost), since, "alice", &ghost_too).as_deref(),
            Some("unknown")
        );
        // The real account of that name has an id, and is itself.
        let mut real = Account::new(Realm::CodeHost, Login::new("ghost"), AccountKind::Person);
        real.id = Some(tehas_ports::AccountId::new("10137"));
        let mut by_real = edit(None, "2026-01-02T10:05:00Z");
        by_real.by = Some(real);
        let by_real = own(Ok(Whole::new(vec![by_real])));
        assert_eq!(by_real["nodes"][0]["editor"]["login"], "ghost");
        for why in [Unread::Cut, Unread::Inconsistent, Unread::TooLarge] {
            let cut = record(own(Err(Outcome::Unread(why))));
            assert_eq!(
                edit_holds(&cut, since, "alice", &ours).as_deref(),
                Some("unknown")
            );
            assert!(!edit_history_unread(&cut, &ours), "{why:?}");
        }
        let malformed = record(own(Err(Outcome::Unread(Unread::Malformed))));
        assert!(edit_history_unread(&malformed, &ours));
        let gone = Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        };
        let failed = record(own(Err(gone)));
        assert!(edit_holds(&failed, since, "alice", &ours).is_some());
        assert!(edit_history_unread(&failed, &ours));
        assert_eq!(
            failed["userContentEdits"]["line"],
            json!("the site could not be reached")
        );
        // A read the port fails whole is no issue's own disagreement: each
        // issue's history is a failed read, which the rules wait on.
        let whole = record(history(
            &Err(Outcome::Unread(Unread::Inconsistent)),
            7,
            crate::read::who::nobody(),
        ));
        assert!(edit_holds(&whole, since, "alice", &ours).is_some());
        assert!(edit_history_unread(&whole, &ours));
        assert_eq!(
            whole["userContentEdits"]["line"],
            json!("the answer does not agree with itself")
        );
        // An issue the read gives no answer for is a failed read too.
        let left_out = record(history(
            &Ok(vec![(seven, Ok(Whole::default()))]),
            8,
            crate::read::who::nobody(),
        ));
        assert!(edit_history_unread(&left_out, &ours));
    }
}
