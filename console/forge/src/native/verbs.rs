//! The commands and what they share. A command makes its frames, its input
//! read whole, before it connects: the supervisor gives a frame seconds to
//! arrive.

use std::fs::File;
use std::io::{self, Read};
use std::num::NonZeroU32;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Serialize;
use tehas_adapter_api::VERSION as ADAPTER;
use tehas_forge_supervise::wire::FORGE_MAX;
use tehas_ports::{Account, BlueprintNo, Bound};

use super::{change, change_writes, code, run, ticket, ticket_writes};
use super::{Answer, Flag, Given, Stop, Verb};
use crate::calls::{self, Made};
use crate::client::{too_large, Ask, Client};
use crate::limit::within;
use crate::words::{json_line, unseen, Call};
use crate::{Io, FORGE};

pub(super) const BODY: Flag = Flag::must("body-file", "FILE");
pub(super) const JSON: Flag = Flag::bare("json");
pub(super) const LIMIT: Flag = Flag::with("limit", "COUNT");
const MINE: Flag = Flag::bare("mine");
pub(super) const STATE: Flag = Flag::with("state", "open|closed|all");
const TITLE: Flag = Flag::must("title", "TITLE");

/// The rows a list takes where the line gives no limit.
const ROWS: NonZeroU32 = NonZeroU32::new(100).unwrap();

pub(super) const fn verb(
    noun: &'static str,
    verb: &'static str,
    about: Option<&'static str>,
    flags: &'static [Flag],
    does: &'static str,
    run: super::Run,
) -> Verb {
    Verb {
        noun,
        verb,
        about,
        flags,
        does,
        run,
    }
}

/// Every command there is, in the order of api/forge/commands.txt. A noun's
/// commands stand in the file of its name, its writes in one of their own;
/// those of the blueprint and the site stand here.
pub fn verbs() -> Vec<&'static Verb> {
    let tables = [HERE, change::VERBS, change_writes::VERBS, code::VERBS];
    let more = [run::VERBS, ticket::VERBS, ticket_writes::VERBS];
    let mut all: Vec<&Verb> = tables.iter().chain(&more).copied().flatten().collect();
    all.sort_by_key(|v| (v.noun, v.verb));
    all
}

const HERE: &[Verb] = &[
    verb(
        "blueprint",
        "comment",
        Some("N"),
        &[BODY, JSON],
        "write a comment on a blueprint",
        blueprint_comment,
    ),
    verb(
        "blueprint",
        "comments",
        Some("N"),
        &[JSON, LIMIT, MINE],
        "every comment of a blueprint, or this container's own; more than the limit, 100 without one, is unread and never cut",
        blueprint_comments,
    ),
    verb(
        "blueprint",
        "create",
        None,
        &[BODY, JSON, TITLE],
        "open a blueprint",
        blueprint_create,
    ),
    verb(
        "blueprint",
        "edit",
        Some("N"),
        &[BODY, JSON],
        "give a blueprint a new body",
        blueprint_edit,
    ),
    verb(
        "blueprint",
        "search",
        Some("WORDS"),
        &[JSON, LIMIT, STATE],
        "the first blueprints with these words, open ones without a state, 100 without a limit; more says there are others",
        blueprint_search,
    ),
    verb(
        "blueprint",
        "view",
        Some("N"),
        &[JSON],
        "a blueprint, without its comments",
        blueprint_view,
    ),
    verb(
        "site",
        "version",
        None,
        &[JSON],
        "the release of this program, and the versions of its answers and of the adapter's world",
        site_version,
    ),
];

fn blueprint_view(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    one(&ready(calls::blueprint(blueprint(given)?))?, io)
}

/// With `mine`, who this container is and then the comments, two calls on
/// one connection.
fn blueprint_comments(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    let comments = ready(calls::comments(
        blueprint(given)?,
        Bound::from(limit(given)?),
    ))?;
    if !given.has(MINE) {
        return one(&comments, io);
    }
    let me = ready(calls::me())?;
    let mut client = connect(&me.call, io)?;
    let me = asked(&mut client, &me)?;
    let mut mine = asked(&mut client, &comments)?.into_items();
    mine.retain(|c| c.author.as_ref().is_some_and(|by| same(by, &me)));
    Ok(answer(&comments.call, &mine))
}

fn blueprint_search(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    let open = state(given)?;
    one(&ready(calls::search(given.about, open, limit(given)?))?, io)
}

fn blueprint_create(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    let title = given.value(TITLE).unwrap_or_default();
    one(&ready(calls::open_blueprint(title, body(given, io)?))?, io)
}

fn blueprint_edit(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    let no = blueprint(given)?;
    one(&ready(calls::edit(no, &body(given, io)?))?, io)
}

fn blueprint_comment(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    let no = blueprint(given)?;
    one(&ready(calls::comment(no, &body(given, io)?))?, io)
}

/// The most bytes of the file that names the release that are read.
const RELEASE_MAX: u64 = 200;

/// The release this program is of, as the file beside it in the image names
/// it: `v2.3.0`, or `v2.3.0 (cb6912a)` from a checkout. None where there is no
/// such file, as on a host, or no line of text in it.
pub(super) fn release(io: &Io<'_>) -> Option<String> {
    let mut text = String::new();
    let file = open(io.release).ok()?;
    file.take(RELEASE_MAX).read_to_string(&mut text).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty() && !line.contains(unseen)).then(|| line.to_string())
}

/// The release in a line for people, in the words of `tehas version`.
pub(super) fn said(release: &Option<String>) -> &str {
    release.as_deref().unwrap_or("release not known")
}

fn site_version(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    let own = release(io);
    if !given.has(JSON) {
        return Ok(Answer {
            text: format!(
                "tehas-forge {}\nforge {FORGE}\nadapter {ADAPTER}\n",
                said(&own)
            ),
            call: None,
        });
    }
    let answer = serde_json::json!({
        "forge": FORGE,
        "ok": true,
        "data": {"tehas-forge": own, "forge": FORGE, "adapter": ADAPTER},
    });
    Ok(Answer {
        text: format!("{answer}\n"),
        call: None,
    })
}

/// The call, or why its frame cannot be sent.
pub(super) fn ready<T>(made: Made<T>) -> Result<Ask<T>, Stop> {
    made.map_err(Stop::Usage)
}

fn connect(first: &Call, io: &Io<'_>) -> Result<Client, Stop> {
    Client::connect(io.socket, io.wait).map_err(|end| Stop::Ended(*first, end))
}

fn asked<T: DeserializeOwned>(client: &mut Client, ask: &Ask<T>) -> Result<T, Stop> {
    client.ask(ask).map_err(|end| Stop::Ended(ask.call, end))
}

/// A command of one call.
pub(super) fn one<T: DeserializeOwned + Serialize>(
    ask: &Ask<T>,
    io: &Io<'_>,
) -> Result<Answer, Stop> {
    let mut client = connect(&ask.call, io)?;
    Ok(answer(&ask.call, &asked(&mut client, ask)?))
}

#[derive(Serialize)]
struct Envelope<'a, T> {
    forge: &'static str,
    port: &'static str,
    method: &'static str,
    ok: bool,
    data: &'a T,
}

/// The line on standard output for the answer `data` of `call`.
fn answer(call: &Call, data: &impl Serialize) -> Answer {
    let envelope = Envelope {
        forge: FORGE,
        port: call.port.name(),
        method: call.method,
        ok: true,
        data,
    };
    Answer {
        text: json_line(&envelope),
        call: Some(*call),
    }
}

/// Whether two accounts are one: by their ids where both have one, for a
/// login can be renamed and taken.
fn same(a: &Account, b: &Account) -> bool {
    a.realm == b.realm
        && match (&a.id, &b.id) {
            (Some(a), Some(b)) => a == b,
            _ => a.login == b.login,
        }
}

pub(super) fn number(given: &Given<'_>) -> Option<u64> {
    given.about.parse().ok()
}

pub(super) fn no_number(given: &Given<'_>) -> Stop {
    Stop::Usage(format!("'{}' is no number", given.about))
}

fn blueprint(given: &Given<'_>) -> Result<BlueprintNo, Stop> {
    number(given)
        .and_then(BlueprintNo::new)
        .ok_or_else(|| no_number(given))
}

pub(super) fn limit(given: &Given<'_>) -> Result<NonZeroU32, Stop> {
    match given.value(LIMIT) {
        None => Ok(ROWS),
        Some(n) => n
            .parse()
            .map_err(|_| Stop::Usage(format!("'{n}' is no limit: a number from 1"))),
    }
}

/// Open ones alone without the flag, None for both.
pub(super) fn state(given: &Given<'_>) -> Result<Option<bool>, Stop> {
    match given.value(STATE) {
        None | Some("open") => Ok(Some(true)),
        Some("closed") => Ok(Some(false)),
        Some("all") => Ok(None),
        Some(other) => Err(Stop::Usage(format!(
            "'{other}' is no state: open, closed or all"
        ))),
    }
}

/// The one place a file is opened, to be read.
fn open(path: &Path) -> io::Result<File> {
    File::open(path)
}

/// The text of the body file, `-` for standard input, read to its end but
/// no further than one byte past what a frame can hold, and within the time
/// a run waits.
pub(super) fn body(given: &Given<'_>, io: &mut Io<'_>) -> Result<String, Stop> {
    let path = given.value(BODY).unwrap_or_default();
    let most = u64::try_from(FORGE_MAX).unwrap_or(u64::MAX);
    let stdin = (path == "-").then(|| std::mem::replace(&mut io.stdin, Box::new(io::empty())));
    let file = path.to_string();
    let read = within(io.wait, move || {
        let from: Box<dyn Read + Send> = match stdin {
            Some(stdin) => stdin,
            None => Box::new(open(Path::new(&file))?),
        };
        let mut bytes = Vec::new();
        from.take(most + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    });
    let bytes = match read {
        Some(Ok(bytes)) => bytes,
        Some(Err(why)) => {
            return Err(Stop::Usage(format!(
                "cannot read the body file '{path}': {why}"
            )))
        }
        None => {
            return Err(Stop::Usage(format!(
                "the body file '{path}' did not end within {:?}; nothing was sent",
                io.wait
            )))
        }
    };
    if bytes.len() > FORGE_MAX {
        return Err(Stop::Usage(too_large(bytes.len())));
    }
    String::from_utf8(bytes)
        .map_err(|_| Stop::Usage(format!("the body file '{path}' is not UTF-8 text")))
}
