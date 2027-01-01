//! `issue view` and `issue list`. On the code hosts this face stands for, an
//! issue is a blueprint and a ticket of one number.

use std::num::NonZeroU64;

use serde::Serialize;
use serde_json::json;
use tehas_core::time::iso;
use tehas_ports::{
    Account, AccountKind, Blueprint, BlueprintNo, Comment, Item, Kind, Mark, Ref, TargetName,
    Ticket, TicketDigest, TicketKey, TicketState, ALL_MAX,
};

use super::issue_writes::mark_name;
use super::line::{Asks, Flag, Given, Job, Line, Object, Stop};
use crate::calls;
use crate::words::{json_line, lines, one_line, Call};

pub(super) const LINES: &[Line] = &[
    Line {
        id: "issue-view",
        words: &["issue", "view"],
        about: true,
        flags: &[Flag::with("--json")],
        read: Some(view),
    },
    Line {
        id: "issue-view-comments",
        words: &["issue", "view"],
        about: true,
        flags: &[Flag::must("--json")],
        read: Some(comments),
    },
    Line {
        id: "issue-list-search",
        words: &["issue", "list"],
        about: false,
        flags: &[
            Flag::must("--search"),
            Flag::with("--state"),
            Flag::must("--limit"),
            Flag::must("--json"),
        ],
        read: Some(search),
    },
    Line {
        id: "issue-list",
        words: &["issue", "list"],
        about: false,
        flags: &[
            Flag::with("--state"),
            Flag::must("--limit"),
            Flag::must("--json"),
        ],
        read: Some(list),
    },
    Line {
        id: "issue-list-label",
        words: &["issue", "list"],
        about: false,
        flags: &[
            Flag {
                many: true,
                ..Flag::must("--label")
            },
            Flag::with("--state"),
            Flag::must("--limit"),
            Flag::must("--json"),
        ],
        read: Some(labelled),
    },
];

/// The fields of a view that the ticket holds; the blueprint has the others.
const OF_TICKET: &[&str] = &["labels", "updatedAt"];
const VIEW: &[&str] = &[
    "author",
    "body",
    "createdAt",
    "labels",
    "number",
    "state",
    "title",
    "updatedAt",
    "url",
];
const ROW: &[&str] = &["number", "state", "title", "url"];

fn view(given: &Given<'_>) -> Option<Job> {
    let no = BlueprintNo::new(given.number()?)?;
    if given.value("--json").is_none() {
        return Some(Box::new(move |asks| plain(no, asks)));
    }
    let fields = given.fields(VIEW)?;
    Some(Box::new(move |asks| view_json(no, &fields, asks)))
}

fn view_json(no: BlueprintNo, fields: &[&str], asks: &mut Asks<'_, '_>) -> Result<String, Stop> {
    let mut all = Object::new();
    if fields.iter().any(|f| !OF_TICKET.contains(f)) {
        let (b, call) = asks.told(calls::blueprint(no))?;
        if fields.contains(&"body") {
            all.insert("body", json!(body(&b, call)?));
        }
        all.insert("author", json!(Author::of(b.author.as_ref())));
        all.insert("createdAt", json!(iso(b.created.secs())));
        all.insert("number", json!(b.no.get()));
        all.insert("state", json!(state(b.open)));
        all.insert("title", json!(b.title));
        all.insert("url", json!(b.link.as_str()));
    }
    if fields.iter().any(|f| OF_TICKET.contains(f)) {
        let (t, call) = asks.told(calls::ticket(&key(no)))?;
        if fields.contains(&"labels") {
            let named = |name: &String| json!({ "name": name });
            all.insert(
                "labels",
                labels(&t.digest, call)?.iter().map(named).collect(),
            );
        }
        all.insert("updatedAt", json!(iso(t.digest.updated.secs())));
    }
    all.retain(|name, _| fields.contains(name));
    Ok(json_line(&all))
}

/// The text of a view on no terminal: a line for each thing, empty where
/// there is none, then the body. gh has two lines more, `projects:` and
/// `blocking:`, which no port answers: an empty one would say that there are
/// none.
fn plain(no: BlueprintNo, asks: &mut Asks<'_, '_>) -> Result<String, Stop> {
    let (b, b_call) = asks.told(calls::blueprint(no))?;
    let (t, t_call) = asks.told(calls::ticket(&key(no)))?;
    let comments = asks.ask(calls::comments(no, ALL_MAX))?;
    let mut labels = labels(&t.digest, t_call)?.to_vec();
    labels.sort_by_key(|name| name.to_lowercase());
    let kind = match &t.digest.kind {
        None => "",
        Some(Kind::Feature) => "Feature",
        Some(Kind::Bug) => "Bug",
        Some(Kind::Task) => "Task",
        Some(Kind::Epic) => "Epic",
        Some(Kind::Other(name)) => name.as_str(),
        Some(_) => return Err(Stop::unread("the type of the issue is not known")),
    };
    let linked = Linked::of(&t, asks)?;
    let closed = t.parts.iter().filter(|p| !p.open).count();
    let done = match t.parts.len() {
        0 => String::new(),
        all => format!("{closed}/{all}"),
    };
    let assignees: Vec<&str> = t.assignees.iter().map(login).collect();
    let mut out = String::new();
    for (name, value) in [
        ("title", b.title.clone()),
        ("state", state(b.open).to_string()),
        (
            "author",
            b.author.as_ref().map(login).unwrap_or_default().to_string(),
        ),
        ("labels", labels.join(", ")),
        ("comments", comments.items().len().to_string()),
        ("assignees", assignees.join(", ")),
        ("milestone", milestone(t.digest.target.as_ref())),
        ("issue-type", kind.to_string()),
        ("parent", linked.parent),
        ("sub-issues", linked.parts),
        ("sub-issues-completed", done),
        ("blocked-by", linked.blockers),
        ("number", b.no.get().to_string()),
    ] {
        out += &format!("{name}:\t{}\n", one_line(&value));
    }
    Ok(format!("{out}--\n{}\n", lines(body(&b, b_call)?)))
}

fn milestone(target: Option<&TargetName>) -> String {
    target.map(|t| t.title.clone()).unwrap_or_default()
}

/// The issues beside one, each as `owner/name#number`; those the program may
/// not see as how many they are, for they have no name.
struct Linked {
    parent: String,
    parts: String,
    blockers: String,
}

impl Linked {
    /// The project's own name is asked for only where one of its issues is
    /// to be named.
    fn of(t: &Ticket, asks: &mut Asks<'_, '_>) -> Result<Linked, Stop> {
        let parent: Vec<Ref<String>> = t.digest.parent.iter().map(ticket).collect();
        let parts: Vec<Ref<String>> = t.parts.iter().map(|p| ticket(&p.key)).collect();
        let blockers: Vec<Ref<String>> = t.blockers.iter().map(|b| item(&b.on)).collect();
        let mut all = parent.iter().chain(&parts).chain(&blockers);
        let here = match all.any(|r| matches!(r, Ref::Here(_))) {
            true => asks.ask(calls::facts())?.name.as_str().to_string(),
            false => String::new(),
        };
        let named = |refs: &[Ref<String>]| -> String {
            let (unseen, seen): (Vec<_>, Vec<_>) = refs.iter().partition(|r| r.is_unseen());
            let seen = seen.into_iter().map(|r| match r {
                Ref::Here(n) => format!("{here}#{n}"),
                Ref::Elsewhere { project, item } => {
                    format!("{}#{}", project.as_str(), item.as_str())
                }
            });
            let unseen = match unseen.len() {
                0 => None,
                1 => Some("1 that cannot be seen here".to_string()),
                n => Some(format!("{n} that cannot be seen here")),
            };
            seen.chain(unseen).collect::<Vec<_>>().join(", ")
        };
        Ok(Linked {
            parent: named(&parent),
            parts: named(&parts),
            blockers: named(&blockers),
        })
    }
}

fn ticket(key: &Ref<TicketKey>) -> Ref<String> {
    named(key, said)
}

fn item(item: &Ref<Item>) -> Ref<String> {
    named(item, |item| match item {
        Item::Ticket(key) => said(key),
        Item::Change(no) => no.get().to_string(),
    })
}

fn named<T>(of: &Ref<T>, here: impl Fn(&T) -> String) -> Ref<String> {
    match of {
        Ref::Here(it) => Ref::Here(here(it)),
        Ref::Elsewhere { project, item } => Ref::Elsewhere {
            project: project.clone(),
            item: item.clone(),
        },
    }
}

fn said(key: &TicketKey) -> String {
    match key {
        TicketKey::Number(n) => n.to_string(),
        TicketKey::Key(key) => key.as_str().to_string(),
    }
}

fn comments(given: &Given<'_>) -> Option<Job> {
    let no = BlueprintNo::new(given.number()?)?;
    if given.value("--json") != Some("comments") {
        return None;
    }
    Some(Box::new(move |asks| {
        let (all, call) = asks.told(calls::comments(no, ALL_MAX))?;
        comments_json(all.items(), call)
    }))
}

/// What `--json comments` prints for the comments `all`, which `call` gave.
pub(super) fn comments_json(all: &[Comment], call: Call) -> Result<String, Stop> {
    let comments: Result<Vec<Said>, Stop> = all.iter().map(|c| Said::of(c, call)).collect();
    Ok(json_line(&Comments {
        comments: comments?,
    }))
}

#[derive(Serialize)]
struct Comments {
    comments: Vec<Said>,
}

/// A comment, its members in gh's order. The port has none of gh's
/// `authorAssociation`, `includesCreatedEdit`, `isMinimized`,
/// `minimizedReason`, `reactionGroups` and `viewerDidAuthor`, and its id is
/// of another kind than gh's: they are left out.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Said {
    author: Login,
    body: String,
    created_at: String,
    url: String,
}

#[derive(Serialize)]
pub(super) struct Login {
    login: String,
}

impl Login {
    /// The name alone, empty where the account is deleted.
    pub(super) fn of(account: Option<&Account>) -> Login {
        Login {
            login: account.map(login).unwrap_or_default().to_string(),
        }
    }
}

impl Said {
    fn of(c: &Comment, call: Call) -> Result<Said, Stop> {
        Ok(Said {
            author: Login::of(c.author.as_ref()),
            body: written(c, call)?.to_string(),
            created_at: iso(c.created.secs()),
            url: c.link.as_str().to_string(),
        })
    }
}

fn open(given: &Given<'_>) -> Option<Option<bool>> {
    match given.value("--state") {
        None | Some("open") => Some(Some(true)),
        Some("closed") => Some(Some(false)),
        Some("all") => Some(None),
        Some(_) => None,
    }
}

fn list(given: &Given<'_>) -> Option<Job> {
    let (open, limit, fields) = (open(given)?, given.limit()?, given.fields(ROW)?);
    Some(Box::new(move |asks| {
        let (took, call) = asks.told(calls::recent(open, limit))?;
        full(took.items.len(), took.more, limit.get(), call)?;
        let rows: Option<Vec<Object>> = took.items.iter().map(|t| row(t, &fields)).collect();
        rows.map(|rows| json_line(&rows))
            .ok_or_else(|| Stop::unread("an issue has no number"))
    }))
}

/// The first issues that carry every label asked, the one that changed last
/// first. Each label goes to the adapter as a filter, so the limit counts
/// only the issues that carry them all; a row that does not carry one, or is
/// not of the state asked, is no answer to the question, and nothing is
/// printed: a question that is not answered ends with an error.
fn labelled(given: &Given<'_>) -> Option<Job> {
    let (open, limit, fields) = (open(given)?, given.limit()?, given.fields(VIEW)?);
    let names: Vec<String> = given.values("--label").map(str::to_string).collect();
    Some(Box::new(move |asks| {
        let marks: Vec<Mark> = names
            .iter()
            .map(|name| mark_name(name).map(Mark::Project))
            .collect::<Result<_, _>>()?;
        let (took, call) = asks.told(calls::recent_carrying(open, marks.clone(), limit))?;
        full(took.items.len(), took.more, limit.get(), call)?;
        let mut rows = Vec::new();
        for t in &took.items {
            let state = open.is_none_or(|open| open == (t.state == TicketState::Open));
            if !(state && marks.iter().all(|m| t.marks.contains(m))) {
                return Err(Stop::inconsistent(call));
            }
            rows.push(labelled_row(t, &fields, call, asks)?);
        }
        Ok(json_line(&rows))
    }))
}

/// A row of [`labelled`]: the ticket's own fields, and its body from the
/// blueprint of its number where the line asks for it.
fn labelled_row(
    t: &TicketDigest,
    fields: &[&str],
    call: Call,
    asks: &mut Asks<'_, '_>,
) -> Result<Object, Stop> {
    let TicketKey::Number(no) = &t.key else {
        return Err(Stop::unread("an issue has no number"));
    };
    let mut all = cells(
        no.get(),
        t.state == TicketState::Open,
        &t.title,
        Some(t.link.as_str()),
        fields,
    );
    if fields.contains(&"body") {
        let no =
            BlueprintNo::new(no.get()).ok_or_else(|| Stop::unread("an issue has no number"))?;
        let (b, b_call) = asks.told(calls::blueprint(no))?;
        all.insert("body", json!(body(&b, b_call)?));
    }
    if fields.contains(&"labels") {
        let named = |name: &String| json!({ "name": name });
        all.insert("labels", labels(t, call)?.iter().map(named).collect());
    }
    all.insert("author", json!(Author::of(t.author.as_ref())));
    all.insert("createdAt", json!(iso(t.created.secs())));
    all.insert("updatedAt", json!(iso(t.updated.secs())));
    all.retain(|name, _| fields.contains(name));
    Ok(all)
}

fn row(t: &TicketDigest, fields: &[&str]) -> Option<Object> {
    let TicketKey::Number(no) = &t.key else {
        return None;
    };
    let open = t.state == TicketState::Open;
    let url = Some(t.link.as_str());
    Some(cells(no.get(), open, &t.title, url, fields))
}

fn cells(no: u64, open: bool, title: &str, url: Option<&str>, fields: &[&str]) -> Object {
    let mut all = Object::from([
        ("number", json!(no)),
        ("state", json!(state(open))),
        ("title", json!(title)),
    ]);
    if let Some(url) = url {
        all.insert("url", json!(url));
    }
    all.retain(|name, _| fields.contains(name));
    all
}

/// The first hits. A hit holds no address, so where the line asks for `url`
/// the adapter is asked for each one's, which sends nothing to the code host.
fn search(given: &Given<'_>) -> Option<Job> {
    let (open, limit, fields) = (open(given)?, given.limit()?, given.fields(ROW)?);
    let words = given.value("--search").filter(|w| only_words(w))?;
    let words = words.to_string();
    Some(Box::new(move |asks| {
        let (took, call) = asks.told(calls::search(&words, open, limit))?;
        full(took.items.len(), took.more, limit.get(), call)?;
        let mut rows = Vec::new();
        for hit in &took.items {
            let link = match fields.contains(&"url") {
                true => {
                    let link = asks.ask(calls::link(hit.no))?;
                    if link.is_none() {
                        asks.leave_out("url, where the adapter gives no address of an issue");
                    }
                    link
                }
                false => None,
            };
            let url = link.as_ref().map(|l| l.as_str());
            rows.push(cells(hit.no.get(), hit.open, &hit.title, url, &fields));
        }
        Ok(json_line(&rows))
    }))
}

/// Whether a search is of words alone. The port searches for words and has
/// no syntax: a qualifier (`in:title`), a word left out (`-word`), a phrase
/// in quotes or an operator would be looked for as words, and the answer
/// would be to another question.
fn only_words(query: &str) -> bool {
    let word = |word: &str| {
        let qualifier = word.split_once(':').is_some_and(|(name, value)| {
            !name.is_empty()
                && name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
                && !value.is_empty()
                && !value.starts_with([':', '/'])
        });
        !(qualifier
            || word.contains('"')
            || (word.len() > 1 && word.starts_with('-'))
            || ["AND", "OR", "NOT"].contains(&word))
    };
    let mut words = query.split_whitespace().peekable();
    words.peek().is_some() && words.all(word)
}

/// A list with fewer rows than were asked, that says there are more, is cut.
fn full(rows: usize, more: bool, limit: u32, call: Call) -> Result<(), Stop> {
    match more && u32::try_from(rows).is_ok_and(|rows| rows < limit) {
        true => Err(Stop::inconsistent(call)),
        false => Ok(()),
    }
}

pub(super) fn key(no: BlueprintNo) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(no.get()).expect("a blueprint's number is not 0"))
}

fn state(open: bool) -> &'static str {
    if open {
        "OPEN"
    } else {
        "CLOSED"
    }
}

/// The site's names of the labels a ticket carries, to be shown: nothing is
/// decided by them.
fn labels(digest: &TicketDigest, call: Call) -> Result<&[String], Stop> {
    // The port leaves the names out where a read gave none.
    if digest.labels.is_empty() && !(digest.marks.is_empty() && digest.marks_held.is_empty()) {
        return Err(Stop::inconsistent(call));
    }
    Ok(&digest.labels)
}

fn body(b: &Blueprint, call: Call) -> Result<&str, Stop> {
    whole(b.raw.as_deref(), &b.body, b.markers.is_empty(), call)
}

/// The text of a comment.
pub(super) fn written(c: &Comment, call: Call) -> Result<&str, Stop> {
    whole(c.raw.as_deref(), &c.body, c.markers.is_empty(), call)
}

/// A text as the site holds it. The port's own text has our markers taken
/// out, so it is that only where there are none.
fn whole<'a>(raw: Option<&'a str>, text: &'a str, bare: bool, call: Call) -> Result<&'a str, Stop> {
    match raw {
        Some(raw) => Ok(raw),
        None if bare => Ok(text),
        None => Err(Stop::inconsistent(call)),
    }
}

/// An account's name, a program's without the ending one of the site's
/// interfaces gives it.
fn login(account: &Account) -> &str {
    let login = account.login.as_str();
    login.strip_suffix("[bot]").unwrap_or(login)
}

/// Who wrote an issue, as gh tells a person from a program, its members in
/// gh's order. The port has no `name`, its id is of another kind than gh's,
/// and it may not say which of the two an account is: what is not known is
/// left out.
#[derive(Serialize)]
pub(super) struct Author {
    #[serde(skip_serializing_if = "Option::is_none")]
    is_bot: Option<bool>,
    login: String,
}

impl Author {
    pub(super) fn of(account: Option<&Account>) -> Author {
        // gh takes an author it has no id of, such as a deleted one, for a
        // program. The host makes an account `Ours` of a program alone.
        let login = account.map(login).unwrap_or_default();
        let (is_bot, login) = match account.map(|a| a.kind) {
            None | Some(AccountKind::Bot | AccountKind::Ours) => {
                (Some(true), format!("app/{login}"))
            }
            Some(AccountKind::Person) => (Some(false), login.to_string()),
            Some(AccountKind::Unknown) => (None, login.to_string()),
        };
        Author { is_bot, login }
    }
}

#[cfg(test)]
mod tests;
