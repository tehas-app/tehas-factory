//! The words for how a call ended: one table, keyed by the call, by the
//! outcome with its cause, and by the form it was answered in. A form that
//! does not carry a detail gets words that claim none. The words that
//! cycle's relay has for the same end are the relay's own, and
//! console/cycle/tests/forge_roads.rs holds them to it. Ours are the spent
//! count's, which holds more than issue writes here, and those of an edit
//! that another account's came before; a comment's scope is the relay's but
//! for the cycle's number, which no reply carries. A `{line}` differs for a
//! broken connection alone.

use std::io::Error;

use serde::Serialize;
use tehas_adapter_api::caller::HOST_NOT_MERGEABLE;
use tehas_adapter_api::sockets::Port;
use tehas_core::text::hidden;
use tehas_core::time::iso;
use tehas_ports::{Lost, Outcome, Passing, Pool, Refusal, Sent, Unread};

use crate::exit::{End, Form, Kind, NoForge};
use crate::gh::OLD;

/// A port call a command makes, and the number of what it is about, where
/// it names one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    pub port: Port,
    pub method: &'static str,
    pub no: Option<u64>,
}

impl Call {
    pub fn kind(&self) -> Kind {
        Kind::of(self.port, self.method)
    }
}

/// The calls a row is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Any,
    Reads,
    Writes,
    Methods(Port, &'static [&'static str]),
}

impl On {
    fn holds(self, call: &Call) -> bool {
        match self {
            On::Any => true,
            On::Reads => call.kind() == Kind::Read,
            On::Writes => call.kind() != Kind::Read,
            On::Methods(port, methods) => port == call.port && methods.contains(&call.method),
        }
    }
}

/// One row of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub on: On,
    /// The one form the row is for, or either.
    pub form: Option<Form>,
    /// The ends it is for: the first words of their [`name`]. None for
    /// every end.
    pub what: &'static [&'static str],
    /// The words. `{it}` is the number the call names, `{method}` its
    /// method, `{line}` the outcome's own [`line`], `{until}` when
    /// a spent budget is whole again, and `{path}` the socket.
    pub words: &'static str,
}

const EDIT_COMMENT: On = On::Methods(Port::BlueprintWrites, &["edit", "comment"]);
const EDIT: On = On::Methods(Port::BlueprintWrites, &["edit"]);
const MERGE: On = On::Methods(Port::CodeHostWrites, &["merge-as"]);
const OPEN: On = On::Methods(Port::BlueprintWrites, &["open-blueprint"]);
const DIFF: On = On::Methods(Port::CodeHost, &["diff"]);

const fn row(
    on: On,
    form: Option<Form>,
    what: &'static [&'static str],
    words: &'static str,
) -> Row {
    Row {
        on,
        form,
        what,
        words,
    }
}

/// The table. The first row that holds is the one.
pub const ROWS: &[Row] = &[
    // The supervisor's own refusals, before anything is written.
    row(
        On::Writes,
        Some(Form::Frame),
        &["forbidden spent"],
        "this cycle has made its 50 writes, its limit; nothing was written",
    ),
    row(
        On::Writes,
        Some(Form::Frame),
        &["forbidden comment-scope"],
        "comments only on this cycle's own issue and on issues it created",
    ),
    row(
        On::Writes,
        Some(Form::Frame),
        &["forbidden edit-scope"],
        "edits only issues this cycle created, never its own or another",
    ),
    row(
        MERGE,
        Some(Form::Frame),
        &["forbidden merge-setting"],
        "did not merge {it}: this factory does not let its cycles merge. A person merges it, or whoever runs the factory sets TEHAS_CYCLE_MERGE=1",
    ),
    row(
        MERGE,
        Some(Form::Frame),
        &["forbidden merge-file"],
        "did not merge {it}: the project does not ask for it. A person merges it, or the project sets autoMerge to true in .pi/work.json on the branch its cycles start from",
    ),
    row(
        MERGE,
        Some(Form::Frame),
        &["forbidden merge-both"],
        "did not merge {it}: a person merges it. For a cycle to, whoever runs the factory sets TEHAS_CYCLE_MERGE=1, and the project sets autoMerge to true in .pi/work.json on the branch its cycles start from",
    ),
    row(
        MERGE,
        Some(Form::Frame),
        &["forbidden merge-base"],
        "did not merge {it}: a cycle merges into the branch it started from alone. A person merges it",
    ),
    row(
        MERGE,
        Some(Form::Frame),
        &["forbidden merge-own"],
        "did not merge {it}: the factory does not know it as this cycle's own pull request on its issue's branch. A person merges it",
    ),
    row(
        MERGE,
        Some(Form::Frame),
        &["forbidden merge-held"],
        "did not merge {it}: a hold stands on the issue, on its epic or on the pull request, or whether one does could not be read. The pull request stays open for a person",
    ),
    row(
        On::Writes,
        Some(Form::Frame),
        &["forbidden person-mark"],
        "nothing was changed: this label steers what tehas builds, so a person sets it or takes it off, in the browser",
    ),
    row(
        On::Writes,
        Some(Form::Frame),
        &["forbidden person-start"],
        "not posted: this comment could approve or start work, so a person writes it, in the browser",
    ),
    row(
        On::Writes,
        Some(Form::Frame),
        &["forbidden person-retry"],
        "not posted: a comment that says this and nothing more would start a new cycle, which a person does. Reply so in the browser",
    ),
    row(
        On::Any,
        Some(Form::Frame),
        &["forbidden not-served"],
        "the upstream does not serve this call yet; nothing was sent to the code host",
    ),
    // The rights are named whole: no answer says which of them is missing.
    row(
        MERGE,
        None,
        &["forbidden"],
        "did not merge {it}: a cycle alone may ask it on the App's token, of a pull request that the App opened, and the App needs Contents and Pull requests write, and behind an upstream also Actions, Checks and Commit statuses read. A rule of the branch may refuse it too",
    ),
    row(
        On::Any,
        Some(Form::Frame),
        &["forbidden"],
        "this container may not ask this, or this actor may not do it",
    ),
    row(
        On::Writes,
        None,
        &["refused read-only"],
        "read-only: nothing was written",
    ),
    row(
        On::Writes,
        Some(Form::Frame),
        &["refused invalid"],
        "refused: an input is not valid, for example a tehas marker, a used approval mark, or an edit with no title or body",
    ),
    row(
        MERGE,
        Some(Form::Frame),
        &["unavailable not-sent timeout not-recorded"],
        "not merged: the factory could not first keep a record of this merge, so nothing was sent. Ask again",
    ),
    row(
        MERGE,
        Some(Form::Frame),
        &["unavailable maybe-sent timeout earlier-merge"],
        "an earlier merge of this pull request may have been made, and its end is not known, so this one was not sent. Read {it} before you ask again",
    ),
    row(
        On::Writes,
        Some(Form::Frame),
        &["unavailable not-sent timeout"],
        "did not run this: its time went while it waited. Nothing was written; ask again",
    ),
    row(
        On::Reads,
        Some(Form::Frame),
        &["unavailable not-sent timeout"],
        "no answer came in time. A read changes nothing: ask again",
    ),
    row(
        On::Any,
        Some(Form::Frame),
        &["unavailable not-sent unreachable"],
        "not sent: the adapter host or the site could not be reached, or the host's places are all taken. Ask again",
    ),
    row(
        On::Writes,
        None,
        &["unavailable not-sent broken"],
        "not sent: the connection to the adapter host changed before the write. Ask again",
    ),
    // The ends of a blueprint's writes.
    row(
        EDIT,
        None,
        &["not-found"],
        "did not edit {it}: it is not there, or not visible to this actor",
    ),
    row(
        OPEN,
        Some(Form::Typed),
        &["refused exists"],
        "did not open it: an earlier open of this title may have opened the issue, and its end is not known. Look through the open issues for its title before you ask again",
    ),
    row(
        OPEN,
        Some(Form::Typed),
        &["unavailable maybe-sent", "unread"],
        "may have opened the issue, and its end is not known: {line}. Look through the open issues for its title before you ask again",
    ),
    row(
        EDIT_COMMENT,
        Some(Form::Typed),
        &["unavailable maybe-sent", "unread"],
        "may have made the {method} of {it}, and its end is not known: {line}. Read {it} before you ask again",
    ),
    row(
        EDIT,
        Some(Form::Typed),
        &["conflict changed"],
        "did not edit {it}: another account changed its title or body after it was read. Read it again",
    ),
    // A change's merge. Its pin is told by the name of gh's flag, which a
    // caller of that face looks for.
    row(
        MERGE,
        None,
        &["conflict head-moved"],
        "did not merge {it}: its head does not match --match-head-commit, so nothing was merged",
    ),
    row(
        MERGE,
        Some(Form::Typed),
        &["conflict changed"],
        "did not merge {it}: it merges into another branch than when it was read. Read it again",
    ),
    row(
        MERGE,
        None,
        &["unavailable maybe-sent", "unread"],
        "the merge of {it} may have been made, and its end is not known: {line}. Look at {it} before you ask again",
    ),
    row(
        MERGE,
        None,
        &["no-reply"],
        "the merge of {it} may have been made, and its end is not known: the answer did not come whole. Look at {it} before you ask again",
    ),
    // Every other write whose end is not known.
    row(
        On::Reads,
        Some(Form::Frame),
        &["unavailable maybe-sent broken"],
        "the connection to the adapter host broke before the answer came. Read before you ask again",
    ),
    row(
        On::Writes,
        None,
        &["unavailable maybe-sent"],
        "may have been written, and its end is not known: {line}. Read before you ask again",
    ),
    row(
        On::Writes,
        Some(Form::Frame),
        &["unread too-large"],
        "too large: the text, which grows as its mentions are broken, or the answer. It may have been written, and its end is not known. Read before you ask again with a shorter text",
    ),
    // A bare one is the project pin's refusal, with nothing written, and
    // also a maybe-sent word its reader does not know: the two read alike.
    row(
        On::Writes,
        None,
        &["unread"],
        "may have been written, and its end is not known: {line}. Read before you ask again",
    ),
    // What a form does not carry, it does not say.
    row(
        On::Any,
        Some(Form::Frame),
        &["conflict"],
        "a conflict, and the answer does not say of what. Read it again",
    ),
    row(
        On::Any,
        None,
        &["refused unsupported"],
        "not served by this host's adapter; nothing was changed, and asking again does not help",
    ),
    row(On::Any, None, &["spent"], "the budget is spent until {until}"),
    // The client's own ends.
    row(
        On::Writes,
        None,
        &["no-reply"],
        "may have been written, and its end is not known: the answer did not come whole. Read before you ask again",
    ),
    row(
        On::Reads,
        None,
        &["no-reply"],
        "the answer did not come whole. It is not known, and it is not empty",
    ),
    row(On::Any, None, &["no-forge missing"], "no socket at {path}"),
    row(
        On::Any,
        None,
        &["no-forge silent"],
        "nothing listens at {path}",
    ),
    row(
        On::Any,
        None,
        &["no-forge no-right"],
        "no right to open {path}",
    ),
    row(
        On::Any,
        None,
        &["not-connected"],
        "nothing was sent: {path} took no connection in time. Ask again later",
    ),
    row(
        DIFF,
        None,
        &["unread too-large"],
        "{it} is too large to show as a diff: the code host gives no diff of a change this size, or the diff is longer than 64 MiB. Read it with git",
    ),
    row(On::Any, None, &[], "{line}"),
];

/// The name of `end`: its kind, then each detail its form carries.
pub fn name(end: &End) -> String {
    match end {
        End::Ok => "ok".to_string(),
        End::Outcome {
            outcome,
            cause,
            form,
        } => {
            let name = outcome_name(outcome, *form);
            match (outcome, cause) {
                (outcome, Some(cause)) if cause.rides(outcome) => {
                    format!("{name} {}", cause.word())
                }
                _ => name,
            }
        }
        End::NoReply => "no-reply".to_string(),
        End::NotConnected { .. } => "not-connected".to_string(),
        End::NoForge { why, .. } => format!(
            "no-forge {}",
            match why {
                NoForge::Missing => "missing",
                NoForge::Silent => "silent",
                NoForge::NoRight => "no-right",
            }
        ),
    }
}

fn outcome_name(outcome: &Outcome, form: Form) -> String {
    match outcome {
        Outcome::NotFound => "not-found".to_string(),
        Outcome::Conflict(_) if form == Form::Frame => "conflict".to_string(),
        Outcome::Conflict(lost) => format!(
            "conflict {}",
            match lost {
                Lost::Changed => "changed",
                Lost::Gone => "gone",
                Lost::HeadMoved => "head-moved",
                Lost::Elsewhere => "elsewhere",
            }
        ),
        Outcome::Refused(why) => format!(
            "refused {}",
            match why {
                Refusal::Invalid => "invalid",
                Refusal::Cycle => "cycle",
                Refusal::NotMergeable => HOST_NOT_MERGEABLE,
                Refusal::Exists => "exists",
                Refusal::Unsupported => "unsupported",
                Refusal::ReadOnly => "read-only",
                _ => "unknown",
            }
        ),
        Outcome::Forbidden => "forbidden".to_string(),
        Outcome::SignedOut => "signed-out".to_string(),
        Outcome::Spent { pool, .. } => {
            let pool = match pool {
                Pool::Calls => " calls",
                Pool::Priced => " priced",
                Pool::Search => " search",
                Pool::Writes => " writes",
                _ => "",
            };
            format!("spent{}", if form == Form::Frame { "" } else { pool })
        }
        Outcome::Unavailable { why, sent } => format!(
            "unavailable {} {}",
            match sent {
                Sent::No => "not-sent",
                Sent::Maybe => "maybe-sent",
            },
            match why {
                Passing::Timeout => "timeout",
                Passing::Unreachable => "unreachable",
                Passing::Server => "server",
                Passing::Broken => "broken",
            }
        ),
        Outcome::Unread(why) => format!(
            "unread {}",
            match why {
                Unread::Cut => "cut",
                Unread::Inconsistent => "inconsistent",
                Unread::TooLarge => "too-large",
                Unread::Malformed => "malformed",
                _ => "unknown",
            }
        ),
    }
}

/// Whether `name` begins with the whole words `what`.
fn begins(name: &str, what: &str) -> bool {
    name.strip_prefix(what)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// The place in [`ROWS`] of the row for `end` of `call`.
pub fn place(call: &Call, end: &End) -> Option<usize> {
    let name = name(end);
    let form = match end {
        End::Outcome { form, .. } => Some(*form),
        _ => None,
    };
    ROWS.iter().position(|row| {
        row.on.holds(call)
            && (row.form.is_none() || row.form == form)
            && (row.what.is_empty() || row.what.iter().any(|what| begins(&name, what)))
    })
}

/// The ports' own line for `outcome`. Of a write, `broken` is the connection
/// to the adapter host; the ports' line is for work that a read asked about.
fn line(call: &Call, outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Unavailable {
            why: Passing::Broken,
            ..
        } if call.kind() != Kind::Read => "the connection to the adapter host broke",
        _ => outcome.line(),
    }
}

/// The words for `end` of `call`.
pub fn words(call: &Call, end: &End) -> String {
    let words = place(call, end).map_or("{line}", |n| ROWS[n].words);
    let it = call.no.map_or("it".to_string(), |n| format!("#{n}"));
    let (line, until) = match end {
        End::Outcome { outcome, .. } => (
            line(call, outcome),
            match outcome {
                Outcome::Spent { until, .. } => iso(until.secs()),
                _ => String::new(),
            },
        ),
        _ => ("", String::new()),
    };
    let path = match end {
        End::NoForge { socket, .. } | End::NotConnected { socket } => {
            echoed(&socket.to_string_lossy())
        }
        _ => String::new(),
    };
    words
        .replace("{line}", line)
        .replace("{until}", &until)
        .replace("{method}", call.method)
        .replace("{it}", &it)
        .replace("{path}", &path)
}

/// The words for a write that is made, `call`, and whose answer was not
/// printed.
pub(crate) fn unprinted(call: &Call, why: &Error) -> String {
    let it = call.no.map(|n| format!(" #{n}")).unwrap_or_default();
    format!("answered, and the write is made, but its answer could not be printed: {why}. Read{it} before you ask again")
}

/// Whether `c` may stand in no line of ours as it is: a control character, a
/// separator of lines or paragraphs, or a format character, which is not seen
/// and may turn the order of a line. [`hidden`] keeps the zero width space and
/// the joiners, which a text may need and a line of ours does not.
pub fn unseen(c: char) -> bool {
    c.is_control() || hidden(c) || matches!(c, '\u{200b}'..='\u{200d}')
}

/// `value` as one line of JSON. JSON may hold a DEL, a C1 control or a
/// character that is [`unseen`] as it is; here each is escaped as JSON has
/// it, so a site's text moves no terminal, turns no line and hides nothing,
/// and its value is the same.
pub(crate) fn json_line(value: &impl Serialize) -> String {
    // Only a map with a key that is no text fails, and nothing here has one.
    let json = serde_json::to_string(value).expect("an answer is JSON");
    let mut out = String::with_capacity(json.len() + 1);
    for c in json.chars() {
        if unseen(c) {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out += &format!("\\u{unit:04x}");
            }
        } else {
            out.push(c);
        }
    }
    out.push('\n');
    out
}

/// A site's text for one line of plain text: what is [`unseen`] escaped, a
/// line's end among it.
pub(crate) fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if unseen(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// A site's text of several lines: as [`one_line`], but tabs and the ends of
/// its lines stay.
pub(crate) fn lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let stays = matches!(c, '\n' | '\t') || (c == '\r' && rest.peek() == Some(&'\n'));
        if unseen(c) && !stays {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// What a caller typed, fit for one line of ours: what is [`unseen`]
/// escaped, and [`OLD`] never whole.
pub fn echoed(typed: &str) -> String {
    let (head, tail) = OLD;
    one_line(typed).replace(&format!("{head} {tail}"), &format!("{head}\\u{{20}}{tail}"))
}
