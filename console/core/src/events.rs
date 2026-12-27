//! An issue's label events.
//!
//! One rule for an event with no time, and it has two directions: an event
//! with no `created_at` is older than any when it must not authorise something
//! (`label_actor`, `label_state`, `pause_holds_marks`: an
//! unstamped application is not the latest one), and later than any when it
//! must veto one
//! (`first_unallowed_rename`: an unstamped rename is never the title an
//! approval covered). Each direction holds the start, never lets it.

use crate::accounts::account;
use crate::grant::{self, Actor, Change, LabelEvent};
use serde_json::Value;
use tehas_ports::{Account, Act, Happened, Mark, TicketEvent};

/// The account of an event that names nobody, as a person reads it: the
/// same word decide's `or_unknown` answers for an empty login. A list may
/// name a GitHub account of that login, so no rule compares this word with
/// one: they compare [`NOBODY`].
pub const UNKNOWN_ACTOR: &str = "unknown";

/// The login of an event that names nobody, such as an application the pins
/// refuse. `allowed_in` allows no list to hold it.
pub const NOBODY: &str = "";

/// The login an account gives, of the name it counts by: `<login>#<id>` names
/// one that does not count as the login, and no login holds a `#`. For a rule
/// that holds on a doubt, and for words the site shows, which name no id.
pub fn claimed(name: &str) -> &str {
    name.split('#').next().unwrap_or(name)
}

/// One label event of an issue, as the REST events list gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub event: String,
    pub label: String,
    pub actor: String,
    pub at: Option<String>,
}

/// The events of an issue, or why there are none to read.
#[derive(Clone, Debug, PartialEq)]
pub enum Events {
    Read(Vec<Event>),
    /// The call to GitHub failed.
    Failed,
    /// GitHub answered with something that is not a list of events.
    Unreadable,
}

impl Events {
    /// Pages of events as `gh api --paginate` prints them, joined: a list of
    /// events, or a list of such lists. `{"failed": true}` is a call that
    /// failed; anything else is an answer that cannot be read.
    pub fn parse(v: &Value) -> Events {
        if v.get("failed").and_then(Value::as_bool) == Some(true) {
            return Events::Failed;
        }
        let Some(items) = v.as_array() else {
            return Events::Unreadable;
        };
        let pages: Vec<&Value> = if items.iter().all(Value::is_array) && !items.is_empty() {
            items
                .iter()
                .flat_map(|p| p.as_array().unwrap().iter())
                .collect()
        } else {
            items.iter().collect()
        };
        let mut out = Vec::new();
        for e in pages {
            if e.is_null() {
                continue;
            }
            let Some(o) = e.as_object() else {
                return Events::Unreadable;
            };
            let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            // A stamp that is present and is no text cannot be ordered, so
            // the whole answer is unreadable rather than read as no stamp:
            // the same rule `forge::gh::page_events` refuses by.
            let at = match o.get("created_at") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(_) => return Events::Unreadable,
            };
            out.push(Event {
                event: s("event"),
                label: o
                    .get("label")
                    .and_then(|l| l.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                actor: o
                    .get("actor")
                    .and_then(|a| a.get("login"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                at,
            });
        }
        Events::Read(out)
    }
}

/// Whether `login` is on the allowed list: a whole login of it, logins with
/// one space between them as lib/config.sh checks it, in any ASCII case, as
/// `accounts::folded` compares logins. The vouch already checked every case
/// variant of a listed login against its recorded id. An empty name is
/// nobody and is never allowed.
pub fn allowed_in(list: &str, login: &str) -> bool {
    let login = crate::accounts::folded(login);
    !login.is_empty() && list.split(' ').any(|l| crate::accounts::folded(l) == login)
}

/// Who applied `label` most recently, and when: tehas_label_actor. Events
/// sharing a stamp keep their order; one with no stamp is older than any.
/// Empty strings when no event applied it. A label taken off since still names
/// its applier here; whether an application approves is
/// `crate::credit::Credits::standing`'s.
pub fn label_actor(events: &[Event], label: &str) -> (String, String) {
    named(&ordered(events, label), grant::last_application)
}

/// The applications and removals among `items`, oldest first, as the grant
/// decision reads them: `change` says which an item is, None for one of
/// another label or mark. Of two sharing a stamp the removal comes last, and
/// one with no stamp is older than any. The labels' events and the marks'
/// history are both read here, so the two give one answer.
fn changes<T, K: Ord>(
    items: &[T],
    change: impl Fn(&T) -> Option<Change>,
    at: impl Fn(&T) -> K,
) -> Vec<(&T, Change)> {
    let mut v: Vec<(&T, Change)> = items
        .iter()
        .filter_map(|e| change(e).map(|c| (e, c)))
        .collect();
    v.sort_by_key(|(e, c)| (at(e), *c == Change::Removed));
    v
}

/// A rule of the grant decision over one label's timeline: `grant::standing`,
/// `last_application` or `latest`.
type Rule = fn(&[LabelEvent<(), ()>], &()) -> Option<usize>;

/// Which of `v` a rule of the grant decision answers. Its accounts are
/// vouched for and its applications judged by the pins already, when the
/// read was made, so the rule reads the order and the changes alone.
fn decided<T>(v: &[(&T, Change)], rule: Rule) -> Option<usize> {
    let timeline: Vec<LabelEvent<(), ()>> = v
        .iter()
        .map(|&(_, change)| LabelEvent {
            actor: Actor::vouched(()),
            label: (),
            pinned: true,
            change,
        })
        .collect();
    rule(&timeline, &())
}

/// The account and time of the event of `v` a rule answers, or empty
/// strings.
fn named(v: &[(&Event, Change)], rule: Rule) -> (String, String) {
    match decided(v, rule).map(|i| v[i].0) {
        Some(e) => (e.actor.clone(), e.at.clone().unwrap_or_default()),
        None => (String::new(), String::new()),
    }
}

/// The time of the `tehas:plan` a plan's start is credited to: `by` applied it
/// last, as the events say and not only the session's record, is allowed and
/// is not the millwright, who may be on the list and is no person. None when
/// any of that fails, an unknown account included.
pub fn plan_credit(
    events: &[Event],
    by: &str,
    allowed: &dyn Fn(&str) -> bool,
    millwright: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let (who, at) = label_actor(events, "tehas:plan");
    (!by.is_empty() && who == by && allowed(by) && !millwright(by)).then_some(at)
}

/// The newest labeled or unlabeled event of one label.
#[derive(Clone, Debug, PartialEq)]
pub enum LabelState {
    /// The page had no event of the label, so it says nothing about it.
    Absent,
    /// An application by `actor` at `at` (empty when the page gave no stamp).
    Labeled { actor: String, at: String },
    /// A removal by `actor` at `at`.
    Unlabeled { actor: String, at: String },
}

impl LabelState {
    /// The kind as the bash's rule compares it: `"labeled"`, `"unlabeled"` or
    /// `""` for a label the timeline has no event of.
    pub fn event(&self) -> &str {
        match self {
            LabelState::Absent => "",
            LabelState::Labeled { .. } => "labeled",
            LabelState::Unlabeled { .. } => "unlabeled",
        }
    }

    /// Who applied or took off the label, "" when the timeline has no event
    /// of it.
    pub fn actor(&self) -> &str {
        match self {
            LabelState::Absent => "",
            LabelState::Labeled { actor, .. } | LabelState::Unlabeled { actor, .. } => actor,
        }
    }
}

/// The latest labeled or unlabeled event of `label`. Of two events sharing a
/// stamp the removal comes last; one with no stamp is older than any. A
/// caller that reads the answer as a trust decision relies on that ordering:
/// it is what settles the newest event at a one-second boundary and among
/// unstamped events.
pub fn label_state(events: &[Event], label: &str) -> LabelState {
    let v = ordered(events, label);
    let Some(e) = decided(&v, grant::latest).map(|i| v[i].0) else {
        return LabelState::Absent;
    };
    let at = e.at.clone().unwrap_or_default();
    if e.event == "labeled" {
        LabelState::Labeled {
            actor: e.actor.clone(),
            at,
        }
    } else {
        LabelState::Unlabeled {
            actor: e.actor.clone(),
            at,
        }
    }
}

/// The labeled and unlabeled events of `label`, in [`changes`]'s order.
fn ordered<'a>(events: &'a [Event], label: &str) -> Vec<(&'a Event, Change)> {
    changes(
        events,
        |e| match e.event.as_str() {
            _ if e.label != label => None,
            "labeled" => Some(Change::Applied),
            "unlabeled" => Some(Change::Removed),
            _ => None,
        },
        |e| e.at.clone().unwrap_or_default(),
    )
}

/// Whether the event that holds the host paused took the pause off, and by
/// whom, or None: over the tickets port's history, the rule of the update's
/// carry. Of two events in one second, the application is read last.
pub fn pause_holds_marks(
    events: &[TicketEvent],
    allowed: &dyn Fn(&Account) -> bool,
) -> Option<(bool, String)> {
    let pause = Mark::Act(Act::Pause);
    let mut v: Vec<(bool, &TicketEvent)> = events
        .iter()
        .filter_map(|e| match &e.what {
            Happened::Unmarked(m) if *m == pause => Some((true, e)),
            Happened::Marked(m) if *m == pause => Some((false, e)),
            _ => None,
        })
        .collect();
    v.sort_by_key(|(off, e)| (e.at, !off));
    let (off, e) = v.last()?;
    if *off && e.by.as_ref().is_some_and(allowed) {
        return None;
    }
    let by = e.by.as_ref().map(|a| a.login.as_str()).unwrap_or_default();
    Some((*off, by.to_string()))
}

/// Whether a change `who` made at `at` is after an approval `approver` gave
/// at `since`. GitHub stamps to the second, so a change in the approval's own
/// second may have come after it: it counts as after, unless the approver's
/// own account made it. An empty `since` has every change after it.
pub fn changed_after(at: &str, who: &str, since: &str, approver: &str) -> bool {
    since.is_empty()
        || at > since
        || (at == since && (approver.is_empty() || account(who) != account(approver)))
}

/// Whether an issue of `events` was opened again after `since`, by any
/// account. One in the second of `since` counts as after it, and so does one
/// whose time was not read.
pub fn reopened_since(events: &[Event], since: &str) -> bool {
    events.iter().any(|e| {
        e.event == "reopened"
            && !(e.at.as_deref()).is_some_and(|at| {
                crate::time::from_iso(at).is_some() && !changed_after(at, "", since, "")
            })
    })
}

/// Whether the edits of an issue's body hold back the approval `approver`
/// gave at `since`: the login of an editor `allowed` refuses whose edit is
/// after `since` (as `changed_after` reads it), or "unknown" for one that
/// names no editor or a history that may be cut. An edit by no account holds
/// even when a list names an account "unknown": the rule compares the login,
/// and only the answer is text. `edit` carries GraphQL's
/// `lastEditedAt` and `editor.login`, and `userContentEdits` with
/// `totalCount` and `nodes { editedAt editor { login } }`.
///
/// An empty or missing `lastEditedAt` is no edit: GitHub stamps every edit it
/// saves, so an unstamped record is one nobody saved. When the last edit is
/// after the approval, every edit is judged, not only the last: an allowed
/// account that saves the body after an outside one does not clear it. A
/// history that is missing, that holds fewer nodes than `totalCount`, or a
/// node with no stamp, cannot be placed before the approval, so it holds. A
/// rename is read the same way (`first_unallowed_rename`).
pub fn edit_holds(
    edit: &Value,
    since: &str,
    approver: &str,
    allowed: &dyn Fn(&str) -> bool,
) -> Option<String> {
    edit_holds_of(&EditRecord::parse(edit), since, approver, allowed)
}

/// [`edit_holds`] over the record as read. A `lastEditedAt` that is no text
/// is no stamp, as an empty one is.
pub fn edit_holds_of(
    edit: &EditRecord,
    since: &str,
    approver: &str,
    allowed: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let at = match &edit.last_edited {
        Stamp::At(at) => at.as_str(),
        Stamp::Never | Stamp::Unread => "",
    };
    let by = edit.editor.as_str();
    if at.is_empty() || !changed_after(at, by, since, approver) {
        return None;
    }
    if by == NOBODY || !allowed(by) {
        return Some(shown(by));
    }
    let History::Read {
        total: Some(total),
        nodes,
    } = &edit.history
    else {
        return Some(UNKNOWN_ACTOR.to_string());
    };
    if *total > nodes.len() as u64 {
        return Some(UNKNOWN_ACTOR.to_string());
    }
    nodes.iter().find_map(|n| {
        let (at, by) = (n.edited_at.as_str(), n.editor.as_str());
        if !at.is_empty() && !changed_after(at, by, since, approver) {
            return None;
        }
        (by == NOBODY || !allowed(by)).then(|| shown(by))
    })
}

/// A login as a person reads it: [`UNKNOWN_ACTOR`] for no account. Only for
/// text; a rule compares the login itself.
fn shown(login: &str) -> String {
    if login == NOBODY {
        UNKNOWN_ACTOR
    } else {
        login
    }
    .to_string()
}

/// Whether `edit_holds` held only because the history it needed was a read
/// that failed: the last editor is one `allowed` takes, and the history is
/// `{"failed": true}`. The caller waits for a read rather than refuse.
pub fn edit_history_unread(edit: &Value, allowed: &dyn Fn(&str) -> bool) -> bool {
    edit_history_unread_of(&EditRecord::parse(edit), allowed)
}

/// [`edit_history_unread`] over the record as read.
pub fn edit_history_unread_of(edit: &EditRecord, allowed: &dyn Fn(&str) -> bool) -> bool {
    let by = edit.editor.as_str();
    !by.is_empty() && allowed(by) && matches!(edit.history, History::Failed { .. })
}

/// Whether `edit_holds` held only because the history it needed was not given
/// whole: the last editor is one `allowed` takes. Who edited before is not
/// known, so nothing is approved and nothing is taken back on it.
pub fn edit_history_unjudged_of(edit: &EditRecord, allowed: &dyn Fn(&str) -> bool) -> bool {
    let by = edit.editor.as_str();
    !by.is_empty() && allowed(by) && edit.history == History::Unjudged
}

/// A text field: missing or null is None, anything but text Unreadable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    None,
    Some(String),
    Unreadable,
}

/// The key of an issue's text as the site holds it, in a record of the
/// poll's page. Left out where the read gave none.
pub const RAW_BODY: &str = "rawBody";

/// An issue's text as the site holds it: Missing when the record has none or
/// a null, Unreadable when it holds anything but text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Raw {
    #[default]
    Missing,
    Unreadable,
    Text(String),
}

impl Raw {
    /// The text, None when there is none to read.
    pub fn text(&self) -> Option<&str> {
        match self {
            Raw::Text(t) => Some(t),
            Raw::Missing | Raw::Unreadable => None,
        }
    }
}

/// An issue's `lastEditedAt`: null for a text never edited, a time (empty
/// included) for one edited, Unread when the field is missing or no text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stamp {
    Never,
    At(String),
    Unread,
}

/// An issue's `userContentEdits`: Failed for a read that failed, with the
/// line of its gh call; Read when it holds a list of nodes; Missing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum History {
    Missing,
    /// `{"unjudged": true}`: the site did not give it whole.
    Unjudged,
    Failed {
        line: Option<String>,
        /// The question of several issues failed whole: it names none.
        whole: bool,
        /// The site answered, and the answer could not be read.
        unread: bool,
    },
    Read {
        /// totalCount, None when it is no u64.
        total: Option<u64>,
        nodes: Vec<HistoryEdit>,
    },
}

impl History {
    /// The line of the gh call a failed read failed on.
    pub fn line(&self) -> Option<&str> {
        match self {
            History::Failed { line, .. } => line.as_deref(),
            _ => None,
        }
    }

    /// Whether the read failed for a question of several issues as a whole.
    pub fn whole(&self) -> bool {
        matches!(self, History::Failed { whole: true, .. })
    }

    /// Whether the site answered and the answer could not be read.
    pub fn unread(&self) -> bool {
        matches!(self, History::Failed { unread: true, .. })
    }
}

/// One node of the history: a missing stamp or editor reads as "".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEdit {
    pub edited_at: String,
    pub editor: String,
}

/// The account that edited an issue last, as the site names it: the record's
/// `editor` may name one that does not count as its login in another way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    pub login: String,
    pub id: Option<String>,
}

/// The edit record of an issue as the poll reads it from GraphQL: the stamp
/// and author of the last edit, the author, the time it was written, the
/// body, the title and the history of edits. A login or time that is missing
/// or no text reads as "".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditRecord {
    /// The record held no field at all, or was no object.
    pub empty: bool,
    pub last_edited: Stamp,
    pub editor: String,
    /// The account behind `editor`, None where the read names none.
    pub last_editor: Option<Editor>,
    pub author: String,
    pub created_at: String,
    pub body: Text,
    pub raw: Raw,
    /// None when it is missing or no text.
    pub title: Option<String>,
    pub history: History,
}

impl Default for EditRecord {
    /// The record of no answer, as `{}` reads.
    fn default() -> Self {
        EditRecord {
            empty: true,
            last_edited: Stamp::Unread,
            editor: String::new(),
            last_editor: None,
            author: String::new(),
            created_at: String::new(),
            body: Text::None,
            raw: Raw::Missing,
            title: None,
            history: History::Missing,
        }
    }
}

impl EditRecord {
    /// The record from GraphQL's answer. Anything but an object reads as `{}`.
    pub fn parse(v: &Value) -> EditRecord {
        let text = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or("").to_string();
        let login = |v: Option<&Value>| text(v.and_then(|v| v.get("login")));
        let history = v.get("userContentEdits");
        EditRecord {
            empty: v.as_object().is_none_or(|o| o.is_empty()),
            last_edited: match v.get("lastEditedAt") {
                Some(Value::Null) => Stamp::Never,
                Some(Value::String(at)) => Stamp::At(at.clone()),
                _ => Stamp::Unread,
            },
            editor: login(v.get("editor")),
            last_editor: v.get("editor").and_then(|e| {
                // The login it claims, where the rules name it otherwise.
                let login = e
                    .get("claims")
                    .filter(|c| !c.is_null())
                    .or(e.get("login"))?;
                Some(Editor {
                    login: login.as_str()?.to_string(),
                    id: match e.get("databaseId") {
                        Some(Value::Number(n)) => Some(n.to_string()),
                        Some(Value::String(s)) => Some(s.clone()),
                        _ => None,
                    },
                })
            }),
            author: login(v.get("author")),
            created_at: text(v.get("createdAt")),
            body: match v.get("body") {
                None | Some(Value::Null) => Text::None,
                Some(Value::String(b)) => Text::Some(b.clone()),
                Some(_) => Text::Unreadable,
            },
            raw: match v.get(RAW_BODY) {
                None | Some(Value::Null) => Raw::Missing,
                Some(Value::String(t)) => Raw::Text(t.clone()),
                Some(_) => Raw::Unreadable,
            },
            title: v.get("title").and_then(Value::as_str).map(str::to_string),
            history: match (history, history.and_then(|h| h.get("nodes"))) {
                (Some(h), _) if h.get("failed") == Some(&Value::Bool(true)) => History::Failed {
                    line: h.get("line").and_then(Value::as_str).map(str::to_string),
                    whole: h.get("whole") == Some(&Value::Bool(true)),
                    unread: h.get("unread") == Some(&Value::Bool(true)),
                },
                (Some(h), _) if h.get("unjudged") == Some(&Value::Bool(true)) => History::Unjudged,
                (Some(h), Some(Value::Array(nodes))) => History::Read {
                    total: h.get("totalCount").and_then(Value::as_u64),
                    nodes: nodes
                        .iter()
                        .map(|n| HistoryEdit {
                            edited_at: text(n.get("editedAt")),
                            editor: login(n.get("editor")),
                        })
                        .collect(),
                },
                _ => History::Missing,
            },
        }
    }

    /// The body as a sum and a start read it: "" when it is no text.
    pub fn body_text(&self) -> &str {
        match &self.body {
            Text::Some(b) => b,
            Text::None | Text::Unreadable => "",
        }
    }
}

/// The first `renamed` event after `since` (any of them when `since` is
/// empty) whose account is not allowed, or the veto of nobody: "unknown" for
/// a rename that names no account. None when no rename holds the title back.
/// After is as `changed_after` reads it. One with no time is not old: it
/// counts as after `since`, so an unstamped rename never reads as a title the
/// approval covered - the opposite of the rule for the events that must
/// authorise something, in the header. A stamp GitHub sent in a shape the
/// poll cannot read is read the same way, as no stamp: it is GitHub's to send
/// well, and the safe reading of one it did not is the one that holds the
/// start. The events come in GitHub's order, so the newest of them answers
/// first: the walk is from the back and stops at the first veto.
pub fn first_unallowed_rename(
    events: &[Event],
    since: &str,
    approver: &str,
    allowed: &dyn Fn(&str) -> bool,
) -> Option<String> {
    events.iter().rev().find_map(|e| {
        if e.event != "renamed"
            || e.at
                .as_deref()
                .is_some_and(|at| !changed_after(at, &e.actor, since, approver))
        {
            return None;
        }
        if e.actor == NOBODY {
            return Some(UNKNOWN_ACTOR.to_string());
        }
        (!allowed(&e.actor)).then(|| e.actor.clone())
    })
}

#[cfg(test)]
mod raw_tests {
    use super::{EditRecord, Raw};
    use serde_json::json;

    /// An absent key and a null read as Missing, text as itself, the empty
    /// text included, and anything else as Unreadable.
    #[test]
    fn a_raw_body_reads_as_missing_unreadable_or_text() {
        let records = [
            json!({"body": "Read."}),
            json!({"body": "Read.", "rawBody": null}),
            json!({"body": "Read.", "rawBody": ""}),
            json!({"body": "Read.", "rawBody": "Read.\r\n<!-- a note -->"}),
            json!({"body": "Read.", "rawBody": 42}),
        ];
        let want = [
            Raw::Missing,
            Raw::Missing,
            Raw::Text(String::new()),
            Raw::Text("Read.\r\n<!-- a note -->".into()),
            Raw::Unreadable,
        ];
        assert_eq!(records.each_ref().map(|r| EditRecord::parse(r).raw), want);
        assert_eq!(EditRecord::default().raw, Raw::Missing);
        let texts = want.each_ref().map(Raw::text);
        assert_eq!(
            texts,
            [None, None, Some(""), Some("Read.\r\n<!-- a note -->"), None]
        );
    }
}

#[cfg(test)]
mod allowed_tests {
    use super::allowed_in;

    #[test]
    fn only_a_whole_login_of_the_list_is_allowed() {
        assert!(allowed_in("alice bob", "bob"));
        assert!(!allowed_in("alice bob", "bo"));
        assert!(!allowed_in("alice bob", "alice bob"));
        assert!(!allowed_in("alice bob", ""));
        assert!(!allowed_in("", ""));
    }

    /// Whole logins of the list, in any ASCII case.
    #[test]
    fn the_rule_ignores_ascii_case_and_nothing_else() {
        assert!(allowed_in("alice", "Alice"));
        assert!(allowed_in("Alice", "alice"));
        assert!(allowed_in("alice", "ALICE"));
        assert!(allowed_in("alice bob", "BOB"));
        for login in [
            "",
            "alice bob",
            " alice",
            "alice ",
            "alic",
            "alıce",
            "alice#5",
            "Alice#",
        ] {
            assert!(!allowed_in("alice bob", login), "{login:?}");
        }
        // A list entry that is not a login is no wildcard.
        for list in ["", " ", "alice  bob", "*", "alice *"] {
            for login in ["mallory", "Mallory", "*x"] {
                assert!(!allowed_in(list, login), "{list:?} {login:?}");
            }
        }
        assert!(!allowed_in("alice  bob", ""));
    }

    /// The list is what lib/config.sh checks: whole logins with one space
    /// between them. The rule reads no other spelling as a login of it but
    /// another ASCII case.
    #[test]
    fn the_rule_reads_the_list_as_lib_config_sh_writes_it() {
        // A login of the list, in its own case or another.
        assert!(allowed_in("alice", "alice"));
        assert!(allowed_in("alice", "Alice"));
        // Two spaces stand for no login: the empty word between them names
        // nobody. The logins on either side of it are still whole logins.
        assert!(!allowed_in("alice  bob", ""));
        assert!(allowed_in("alice  bob", "alice"));
        // A list of no logins allows nobody.
        assert!(!allowed_in("", "alice"));
        // A login that holds a space is no login of a space-separated list.
        assert!(!allowed_in("alice bob", "alice bob"));
        assert!(!allowed_in("alice bob", " alice"));
        assert!(!allowed_in("alice bob", "alice "));
    }
}

#[cfg(test)]
mod parse_tests {
    use super::{Event, Events};
    use serde_json::json;

    fn labeled(actor: &str, at: serde_json::Value) -> serde_json::Value {
        json!({
            "event": "labeled",
            "label": {"name": "tehas:ready"},
            "actor": {"login": actor},
            "created_at": at,
        })
    }

    /// One rule for a stamp, the one `forge::gh::page_events` refuses by: a
    /// stamp that is there and is no text cannot be ordered, and an entry
    /// whose tie would be won by it is not the site's own unstamped event.
    #[test]
    fn a_stamp_that_is_no_text_makes_the_answer_unreadable() {
        for stamp in [json!(1), json!({"$date": 1}), json!([1]), json!(true)] {
            let v = json!([labeled("mallory", stamp.clone())]);
            assert_eq!(
                Events::parse(&v),
                Events::Unreadable,
                "{stamp} was read as a stamp"
            );
            // Among pages, one bad stamp unreadables the whole answer.
            let v = json!([
                labeled("alice", json!("2026-01-01T00:00:00Z")),
                [labeled("mallory", stamp.clone())]
            ]);
            assert_eq!(Events::parse(&v), Events::Unreadable, "{stamp}");
        }
    }

    /// The site's own answers of no time: no `created_at`, or one that is
    /// JSON null. Both are read as no stamp, the oldest of the page.
    #[test]
    fn an_absent_or_null_stamp_is_still_read_as_no_stamp() {
        let mut no_stamp = labeled("mallory", json!(null));
        let v = json!([
            no_stamp.clone(),
            labeled("alice", json!("2026-01-01T00:00:00Z"))
        ]);
        let mallory = Event {
            event: "labeled".into(),
            label: "tehas:ready".into(),
            actor: "mallory".into(),
            at: None,
        };
        let want = Events::Read(vec![
            mallory.clone(),
            Event {
                event: "labeled".into(),
                label: "tehas:ready".into(),
                actor: "alice".into(),
                at: Some("2026-01-01T00:00:00Z".into()),
            },
        ]);
        assert_eq!(Events::parse(&v), want);
        no_stamp.as_object_mut().unwrap().remove("created_at");
        let v = json!([no_stamp]);
        assert_eq!(Events::parse(&v), Events::Read(vec![mallory]));
    }
}

#[cfg(test)]
mod plan_tests {
    use super::{plan_credit, Event};

    fn event(event: &str, label: &str, actor: &str, at: Option<&str>) -> Event {
        Event {
            event: event.into(),
            label: label.into(),
            actor: actor.into(),
            at: at.map(str::to_string),
        }
    }

    const T: &str = "2026-10-01T00:00:00Z";
    const L: &str = "2026-10-01T00:20:00Z";

    fn credit(events: &[Event], by: &str) -> Option<String> {
        plan_credit(events, by, &|w| w == "alice" || w == "mill", &|w| {
            w == "mill"
        })
    }

    #[test]
    fn a_plan_is_credited_to_the_allowed_person_the_events_name() {
        let ev = [event("labeled", "tehas:plan", "alice", Some(T))];
        assert_eq!(credit(&ev, "alice").as_deref(), Some(T));
    }

    #[test]
    fn nobody_else_is_credited() {
        let alice = [event("labeled", "tehas:plan", "alice", Some(T))];
        assert_eq!(credit(&alice, "bob"), None);
        assert_eq!(credit(&alice, ""), None);
        assert_eq!(credit(&[], "alice"), None);
        // Allowed, and the millwright all the same.
        let mill = [event("labeled", "tehas:plan", "mill", Some(T))];
        assert_eq!(credit(&mill, "mill"), None);
        // On record, and the events name another account.
        let bob = [event("labeled", "tehas:plan", "bob", Some(T))];
        assert_eq!(credit(&bob, "alice"), None);
        // The last application decides, and a refine is no plan.
        let later = [
            event("labeled", "tehas:plan", "alice", Some(T)),
            event("labeled", "tehas:plan", "bob", Some(L)),
        ];
        assert_eq!(credit(&later, "alice"), None);
        let refine = [event("labeled", "tehas:refine", "alice", Some(T))];
        assert_eq!(credit(&refine, "alice"), None);
    }
}

#[cfg(test)]
mod label_state_tests {
    use super::{label_state, Event, LabelState};
    use crate::label_pins::GRANTING;

    const READY: &str = GRANTING[0];

    fn event(event: &str, label: &str, actor: &str, at: Option<&str>) -> Event {
        Event {
            event: event.into(),
            label: label.into(),
            actor: actor.into(),
            at: at.map(str::to_string),
        }
    }

    // The rule label_state's trust callers settle on at a one-second
    // boundary: of two events sharing a stamp the removal comes last, in
    // either input order.
    #[test]
    fn a_removal_in_an_application_s_own_second_reads_as_removed() {
        let one = "2026-10-01T00:00:00Z";
        let on = || event("labeled", READY, "alice", Some(one));
        let off = || event("unlabeled", READY, "bob", Some(one));
        let gone = || LabelState::Unlabeled {
            actor: "bob".into(),
            at: one.into(),
        };
        assert_eq!(label_state(&[on(), off()], READY), gone());
        assert_eq!(label_state(&[off(), on()], READY), gone());
    }
}

#[cfg(test)]
mod edit_tests {
    use super::{edit_history_unread, edit_holds, UNKNOWN_ACTOR};
    use serde_json::json;

    const SINCE: &str = "2026-01-02T10:00:00Z";
    const AFTER: &str = "2026-01-02T10:05:00Z";

    fn held(edit: &serde_json::Value) -> Option<String> {
        edit_holds(edit, SINCE, "alice", &|w| w == "alice")
    }

    /// GitHub stamps every saved edit: one with no stamp is no edit.
    #[test]
    fn an_unstamped_edit_is_no_edit() {
        assert_eq!(
            held(&json!({"lastEditedAt": null, "editor": {"login": "mallory"}})),
            None
        );
        assert_eq!(held(&json!({"editor": {"login": "mallory"}})), None);
        assert_eq!(
            held(&json!({"lastEditedAt": "", "editor": {"login": "mallory"}})),
            None
        );
    }

    /// The record of an issue last edited by `last` after the approval, with
    /// a history of `edits` (editedAt, editor) and `total` edits in all.
    fn record(last: &str, edits: &[(&str, &str)], total: usize) -> serde_json::Value {
        let nodes: Vec<_> = edits
            .iter()
            .map(|(at, who)| json!({"editedAt": at, "editor": {"login": who}}))
            .collect();
        json!({"lastEditedAt": AFTER, "editor": {"login": last},
            "userContentEdits": {"totalCount": total, "nodes": nodes}})
    }

    #[test]
    fn an_edit_after_the_approval_holds_unless_allowed() {
        assert_eq!(
            held(&record("mallory", &[(AFTER, "mallory")], 1)).as_deref(),
            Some("mallory")
        );
        assert_eq!(held(&record("alice", &[(AFTER, "alice")], 1)), None);
        let nobody = json!({"lastEditedAt": AFTER, "editor": null});
        assert_eq!(held(&nobody).as_deref(), Some(UNKNOWN_ACTOR));
    }

    /// An allowed account that saves the body after an outside one does not
    /// clear the outside edit.
    #[test]
    fn an_outside_edit_followed_by_an_allowed_one_holds() {
        let edits = [("2026-01-02T10:01:00Z", "mallory"), (AFTER, "alice")];
        assert_eq!(
            held(&record("alice", &edits, 2)).as_deref(),
            Some("mallory")
        );
        // Newest first, as GitHub may list them.
        let edits = [(AFTER, "alice"), ("2026-01-02T10:01:00Z", "mallory")];
        assert_eq!(
            held(&record("alice", &edits, 2)).as_deref(),
            Some("mallory")
        );
    }

    #[test]
    fn only_allowed_edits_after_the_approval_start() {
        let edits = [
            ("2026-01-01T00:00:00Z", "mallory"),
            ("2026-01-02T09:59:00Z", "mallory"),
            ("2026-01-02T10:01:00Z", "alice"),
            (AFTER, "alice"),
        ];
        assert_eq!(held(&record("alice", &edits, 4)), None);
    }

    #[test]
    fn a_history_that_may_be_cut_or_cannot_be_read_holds() {
        let unknown = Some(UNKNOWN_ACTOR);
        // Fewer nodes than GitHub counts: the edits left out may be after.
        assert_eq!(
            held(&record("alice", &[(AFTER, "alice")], 101)).as_deref(),
            unknown
        );
        // No history read at all.
        let bare = json!({"lastEditedAt": AFTER, "editor": {"login": "alice"}});
        assert_eq!(held(&bare).as_deref(), unknown);
        let failed = json!({"lastEditedAt": AFTER, "editor": {"login": "alice"},
            "userContentEdits": {"failed": true}});
        assert_eq!(held(&failed).as_deref(), unknown);
        // An edit that names no editor, or carries no stamp.
        let mut r = record("alice", &[(AFTER, "alice")], 1);
        r["userContentEdits"]["nodes"][0]["editor"] = json!(null);
        assert_eq!(held(&r).as_deref(), unknown);
        let mut r = record("alice", &[(AFTER, "mallory")], 1);
        r["userContentEdits"]["nodes"][0]["editedAt"] = json!(null);
        assert_eq!(held(&r).as_deref(), Some("mallory"));
    }

    /// A list may name a GitHub account "unknown": an edit by no account still
    /// holds, as the last edit and as a node of the history.
    #[test]
    fn an_edit_by_no_account_holds_with_unknown_on_the_list() {
        let list = |w: &str| w == "alice" || w == UNKNOWN_ACTOR;
        let held = |e: &serde_json::Value| edit_holds(e, SINCE, "alice", &list);
        let nobody = json!({"lastEditedAt": AFTER, "editor": null});
        assert_eq!(held(&nobody).as_deref(), Some(UNKNOWN_ACTOR));
        let mut r = record("alice", &[(AFTER, "alice")], 1);
        r["userContentEdits"]["nodes"][0]["editor"] = json!(null);
        assert_eq!(held(&r).as_deref(), Some(UNKNOWN_ACTOR));
        let mut r = record("alice", &[(AFTER, "alice")], 1);
        r["userContentEdits"]["nodes"][0]["editor"] = json!({"login": ""});
        assert_eq!(held(&r).as_deref(), Some(UNKNOWN_ACTOR));
        // The account named "unknown" is allowed like any other.
        let named = record(UNKNOWN_ACTOR, &[(AFTER, UNKNOWN_ACTOR)], 1);
        assert_eq!(held(&named), None);
        assert!(!edit_history_unread(&nobody, &list));
    }

    /// A last edit before the approval needs no history: every edit is older.
    #[test]
    fn a_last_edit_before_the_approval_reads_no_history() {
        let before = json!({"lastEditedAt": "2026-01-02T09:59:00Z", "editor": {"login": "alice"}});
        assert_eq!(held(&before), None);
    }

    #[test]
    fn an_edit_before_the_approval_is_the_text_it_covered() {
        let before =
            json!({"lastEditedAt": "2026-01-02T09:59:00Z", "editor": {"login": "mallory"}});
        assert_eq!(held(&before), None);
    }

    /// An empty `since` has every edit after it, but still no unstamped one.
    #[test]
    fn with_no_approval_time_only_a_stamped_edit_holds() {
        let allowed = |w: &str| w == "alice";
        let unstamped = json!({"lastEditedAt": null, "editor": {"login": "mallory"}});
        assert_eq!(edit_holds(&unstamped, "", "alice", &allowed), None);
        let stamped = json!({"lastEditedAt": SINCE, "editor": {"login": "mallory"}});
        assert_eq!(
            edit_holds(&stamped, "", "alice", &allowed).as_deref(),
            Some("mallory")
        );
    }

    /// GitHub stamps to the second: an edit in the approval's second holds
    /// unless the approver made it.
    #[test]
    fn an_edit_in_the_approval_second_holds_unless_the_approver_made_it() {
        let by = |who: &str| json!({"lastEditedAt": SINCE, "editor": {"login": who}});
        assert_eq!(held(&by("mallory")).as_deref(), Some("mallory"));
        let only_bob = |w: &str| w == "bob";
        assert_eq!(edit_holds(&by("alice"), SINCE, "alice", &only_bob), None);
    }
}

#[cfg(test)]
mod renamed_tests {
    use super::{allowed_in, changed_after, first_unallowed_rename, Event, UNKNOWN_ACTOR};

    const SINCE: &str = "2026-01-02T10:00:00Z";

    fn event(event: &str, actor: &str, at: Option<&str>) -> Event {
        Event {
            event: event.into(),
            label: "tehas:ready".into(),
            actor: actor.into(),
            at: at.map(str::to_string),
        }
    }

    fn vetoed(events: &[Event], since: &str) -> Option<String> {
        first_unallowed_rename(events, since, "alice", &|w| w == "alice")
    }

    /// An event with no time is later than any when it must veto one, so an
    /// unstamped rename holds the start whoever made it.
    #[test]
    fn a_rename_with_no_time_counts_as_after_the_approval() {
        let by_other = [event("renamed", "mallory", None)];
        assert_eq!(vetoed(&by_other, SINCE).as_deref(), Some("mallory"));
        let by_nobody = [event("renamed", "", None)];
        assert_eq!(vetoed(&by_nobody, SINCE).as_deref(), Some(UNKNOWN_ACTOR));
    }

    #[test]
    fn a_rename_before_the_approval_is_the_title_it_covered() {
        let before = [event("renamed", "mallory", Some("2026-01-02T09:59:00Z"))];
        assert_eq!(vetoed(&before, SINCE), None);
    }

    /// GitHub stamps to the second: a rename in the approval's second may
    /// have come after the label, so one by an account outside the list holds
    /// the start.
    #[test]
    fn a_rename_in_the_second_of_the_approval_counts_as_after_it() {
        let same = [event("renamed", "mallory", Some(SINCE))];
        assert_eq!(vetoed(&same, SINCE).as_deref(), Some("mallory"));
        let nobody = [event("renamed", "", Some(SINCE))];
        assert_eq!(vetoed(&nobody, SINCE).as_deref(), Some(UNKNOWN_ACTOR));
        let mine = [event("renamed", "alice", Some(SINCE))];
        assert_eq!(vetoed(&mine, SINCE), None);
    }

    /// A list may name a GitHub account called unknown: a rename by no
    /// account is still nobody's, and the account's own is allowed.
    #[test]
    fn a_rename_by_no_account_is_not_the_account_unknown() {
        let listed = |w: &str| allowed_in("alice unknown", w);
        for at in [None, Some(SINCE), Some("2026-01-02T10:01:00Z")] {
            let nobody = [event("renamed", "", at)];
            let got = first_unallowed_rename(&nobody, SINCE, "alice", &listed);
            assert_eq!(got.as_deref(), Some(UNKNOWN_ACTOR), "{at:?}");
            let theirs = [event("renamed", "unknown", at)];
            assert_eq!(
                first_unallowed_rename(&theirs, SINCE, "alice", &listed),
                None
            );
        }
    }

    /// The approver's own rename in that second is the title it approved,
    /// even when the approver is not on the list (the bot of a plan's start).
    #[test]
    fn the_approvers_own_rename_in_its_second_is_before_it() {
        let bot = [event("renamed", "tehas-bot[bot]", Some(SINCE))];
        let by_bot = first_unallowed_rename(&bot, SINCE, "tehas-bot", &|w| w == "alice");
        assert_eq!(by_bot, None);
        let by_alice = first_unallowed_rename(&bot, SINCE, "alice", &|w| w == "alice");
        assert_eq!(by_alice.as_deref(), Some("tehas-bot[bot]"));
    }

    #[test]
    fn a_change_in_the_second_of_an_approval_is_after_it_unless_the_approvers() {
        const AFTER: &str = "2026-01-02T10:00:01Z";
        const BEFORE: &str = "2026-01-02T09:59:59Z";
        assert!(changed_after(SINCE, "mallory", SINCE, "alice"));
        assert!(changed_after(SINCE, "", SINCE, "alice"));
        assert!(changed_after(SINCE, "", SINCE, ""));
        assert!(changed_after(SINCE, "alice", SINCE, ""));
        assert!(!changed_after(SINCE, "alice", SINCE, "alice"));
        assert!(!changed_after(SINCE, "bot[bot]", SINCE, "bot"));
        assert!(changed_after(AFTER, "alice", SINCE, "alice"));
        assert!(!changed_after(BEFORE, "mallory", SINCE, "alice"));
        assert!(changed_after(BEFORE, "mallory", "", "alice"));
    }

    /// The names of every rename after `since` are read, in GitHub's order,
    /// and the first one outside the list holds the start: an allowed account
    /// renaming later does not cover an earlier rename by anyone else. The
    /// walk from the back answers the same way - it finds the last one that
    /// does not belong here.
    #[test]
    fn a_rename_after_the_approval_by_an_allowed_account_vets_nothing() {
        let mine = [
            event("renamed", "mallory", Some("2026-01-02T10:01:00Z")),
            event("renamed", "alice", Some("2026-01-02T10:02:00Z")),
        ];
        assert_eq!(vetoed(&mine, SINCE).as_deref(), Some("mallory"));
        let theirs = [
            event("renamed", "alice", Some("2026-01-02T10:01:00Z")),
            event("renamed", "mallory", Some("2026-01-02T10:02:00Z")),
        ];
        assert_eq!(vetoed(&theirs, SINCE).as_deref(), Some("mallory"));
        let all_mine = [
            event("renamed", "alice", Some("2026-01-02T10:01:00Z")),
            event("renamed", "alice", Some("2026-01-02T10:02:00Z")),
        ];
        assert_eq!(vetoed(&all_mine, SINCE), None);
    }

    #[test]
    fn no_since_reads_every_rename_and_only_renames() {
        let mixed = [
            event("labeled", "mallory", Some(SINCE)),
            event("renamed", "mallory", Some("2026-01-01T00:00:00Z")),
        ];
        assert_eq!(vetoed(&mixed, "").as_deref(), Some("mallory"));
        let none = [event("labeled", "mallory", Some(SINCE))];
        assert_eq!(vetoed(&none, ""), None);
        assert_eq!(vetoed(&[], SINCE), None);
    }
}
