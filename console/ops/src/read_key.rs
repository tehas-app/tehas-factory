//! `tehas read-key`: make, list and take out the keys of the read interface.
//! The store and the check of a key are `tehas_core::read_keys`'s, the folder,
//! its modes and its lock `tehas_core::read_folder`'s.
//!
//! The command loads no settings, so a key can be taken out whatever they
//! hold, and it does not ask whether the interface is on. No key is an
//! argument, and an argument that is refused is never shown again: someone
//! may have pasted a key there.
//!
//! Each key made or taken out leaves a line in `read-log/keys.log`, which no
//! container is given: its id, name, rights and dates, and never its hash. The
//! line is written before the list changes, for a new key and for one that
//! goes. Every command here and the health run hold the list against that log
//! ([`log`]), so an old list that was put back brings no key back.
//!
//! Exit: 0 done; 1 a file could not be read or written; 64 a bad argument; 75
//! another command held the lock too long; 78 no home is named.

mod log;

use std::fmt;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::PathBuf;

use log::{compare, shuts, Compared, Line, Log};
use serde::Serialize;
use tehas_core::clock;
use tehas_core::exit;
use tehas_core::file::ReadError;
use tehas_core::home::Home;
use tehas_core::read_access::KeyId;
use tehas_core::read_folder::{
    Before, LockError, Locked, LogFile, ReadFolder, Standing, LOCK_WAIT,
};
use tehas_core::read_keys::{
    self, is_id, is_name, Item, Key, Label, Right, Store, Unreadable, MOST,
};
use tehas_core::time::{self, iso};

use crate::read_serve::tidy::Stay;

const USAGE: &str = "usage: tehas read-key make --name <name> --rights <right,...> [--days N] [--json] | list [--json] | remove <id> [--json] | remove --all [--json]";

/// How long a key works when nobody says, and at most.
const DAYS: i64 = 90;
const DAYS_MOST: i64 = 365;
const DAY: i64 = 86_400;
/// How long an ended key stays in the list, in days.
const KEPT_ENDED: i64 = 30;

/// What the command is asked.
#[derive(Debug, PartialEq, Eq)]
enum Ask {
    Make {
        name: String,
        rights: Vec<Right>,
        days: i64,
    },
    List,
    Remove(String),
    RemoveAll,
}

/// Why a command stops: its status and a line for a person, which holds no
/// argument and nothing of a file.
#[derive(Debug, PartialEq, Eq)]
struct Stop(u8, String);

/// The clock of a run: the time, and whether the system says that the clock is
/// synchronised, asked only where it matters.
struct Clock<'a> {
    now: i64,
    synchronised: &'a dyn Fn() -> bool,
}

impl Clock<'_> {
    /// Whether a key may be put down as ended for good by this clock: the
    /// system trusts it, and it fits the time that was written last.
    fn is_sound(&self, folder: &ReadFolder) -> bool {
        folder.standing(self.now, true) == Standing::Good && (self.synchronised)()
    }
}

/// The value of a flag that was not given yet.
fn value<'a>(
    rest: &mut std::slice::Iter<'_, &'a str>,
    of: &mut Option<&'a str>,
) -> Result<(), &'static str> {
    match (rest.next(), &of) {
        (Some(v), None) => {
            *of = Some(v);
            Ok(())
        }
        _ => Err("a flag is given twice or without its value"),
    }
}

/// Words for a person. That they cannot be written, on a full disk or with
/// nobody there, changes nothing of what was done and no status.
fn tell(line: fmt::Arguments) {
    let _ = writeln!(io::stderr(), "{line}");
}

/// The arguments, or what is wrong with them. No argument is in the answer.
fn words(given: &[String]) -> Result<(Ask, bool), &'static str> {
    let words: Vec<&str> = given.iter().map(String::as_str).collect();
    let (sub, rest) = words.split_first().ok_or("no subcommand")?;
    let mut json = false;
    let mut all = false;
    let mut id = None;
    let mut name = None;
    let mut rights = None;
    let mut days = None;
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        match (*sub, *word) {
            (_, "--json") if !json => json = true,
            ("make", "--name") => value(&mut rest, &mut name)?,
            ("make", "--rights") => value(&mut rest, &mut rights)?,
            ("make", "--days") => value(&mut rest, &mut days)?,
            ("remove", "--all") if !all => all = true,
            ("remove", w) if !w.starts_with('-') && id.is_none() => id = Some(w),
            _ => return Err("an argument that it does not take"),
        }
    }
    let ask = match *sub {
        "list" => Ask::List,
        "make" => Ask::Make {
            name: name
                .filter(|n| is_name(n))
                .ok_or("--name must be 1 to 64 lower-case letters, digits, dots, dashes and underscores")?
                .to_string(),
            rights: rights
                .and_then(rights_of)
                .ok_or("--rights must be one or more of status, events, runs and logs, each once, with commas between")?,
            days: match days {
                None => DAYS,
                Some(d) => days_of(d).ok_or("--days must be a whole number from 1 to 365")?,
            },
        },
        "remove" => match (all, id) {
            (true, None) => Ask::RemoveAll,
            (false, Some(id)) if is_id(id) => Ask::Remove(id.to_string()),
            (false, Some(_)) => return Err("remove takes the id of a key, eight hexadecimal digits, and never the key"),
            _ => return Err("remove takes the id of a key or --all"),
        },
        _ => return Err("no such subcommand"),
    };
    Ok((ask, json))
}

fn rights_of(list: &str) -> Option<Vec<Right>> {
    let mut rights: Vec<Right> = list.split(',').map(Right::of).collect::<Option<_>>()?;
    rights.sort_unstable();
    let count = rights.len();
    rights.dedup();
    (rights.len() == count).then_some(rights)
}

fn days_of(text: &str) -> Option<i64> {
    let digits = (1..=3).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    let days = digits.then(|| text.parse().ok()).flatten()?;
    (1..=DAYS_MOST).contains(&days).then_some(days)
}

fn at_log(folder: &ReadFolder) -> String {
    folder
        .log_dir()
        .join(LogFile::Keys.name())
        .display()
        .to_string()
}

fn at_keys(folder: &ReadFolder) -> String {
    folder
        .path(tehas_core::read_folder::ReadFile::Keys)
        .display()
        .to_string()
}

fn unreadable(folder: &ReadFolder) -> Stop {
    Stop(
        exit::FAILED,
        format!(
            "{} cannot be read, so no key opens anything; tehas read-key remove --all puts an empty list in its place",
            at_keys(folder)
        ),
    )
}

/// Why the log cannot be used. None is one that reads and has lost lines. No
/// copy of it is named as a cure: the lines written since go with it, and with
/// them that a key was taken out.
fn log_fault(folder: &ReadFolder, fault: Option<&ReadError>) -> String {
    let why = match fault {
        None => "is missing or has lost lines, so it may have lost that a key was taken out. Put no copy of it back: a key that was taken out since could open again".into(),
        Some(ReadError::Io(e)) if e.kind() == io::ErrorKind::PermissionDenied => {
            format!("cannot be read: {e}. If it is the whole file and nobody else has changed it, give it back to this account with mode 0600 (chmod 600), and its folder with mode 0700 (chmod 700). If not, no key is to be trusted")
        }
        Some(ReadError::Io(e)) => format!("cannot be read: {e}"),
        Some(ReadError::NotRegular) => "cannot be read: a folder, a link or something else that is no plain file stands in its place. Move that away".into(),
        Some(ReadError::Replaced) => "cannot be read: it is replaced again and again. Stop what does that".into(),
        Some(ReadError::TooLarge) => "cannot be read: it is larger than 64 MiB".into(),
    };
    format!("{} {why}", at_log(folder))
}

/// What was found of the keys, as a word of a fixed list, and what a person does
/// about it: for `list --json` and `checks.read` of the health file.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Sign {
    pub word: &'static str,
    pub step: &'static str,
}

/// No key is good though the list has some.
const CLOSED: Sign = Sign {
    word: "log-lost",
    step: "tehas read-key remove --all",
};
/// There is no list, and the log has keys that were not taken out.
const LIST_LOST: Sign = Sign {
    word: "list-lost",
    step: CLOSED.step,
};
/// The list lacks keys that the log has and that were not taken out.
const LIST_SHORT: Sign = Sign {
    word: "list-short",
    step: "tehas read-key remove <id>",
};
/// How many ids a sentence names.
const NAMED: usize = 8;

/// [`CLOSED`] in a sentence.
fn closed_for(folder: &ReadFolder, fault: Option<&ReadError>) -> String {
    format!("no key opens anything: {}", ways_on(folder, fault))
}

fn ways_on(folder: &ReadFolder, fault: Option<&ReadError>) -> String {
    format!(
        "{}. Take every key out ({}), which keeps a log that cannot be read under another name, and make new ones",
        log_fault(folder, fault),
        CLOSED.step
    )
}

/// Keys that the log has, that nobody took out and that the list does not hold:
/// a `remove --all` was cut off on a full disk, a `make` was, or the list was
/// lost or came back from an older day. They open nothing until an old list is
/// put back.
#[derive(Debug, PartialEq, Serialize)]
struct Unlisted {
    #[serde(flatten)]
    sign: Sign,
    /// Those that `why` names, for the `<id>` of the step.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ids: Vec<String>,
    #[serde(skip)]
    why: String,
}

/// [`Unlisted`] as one look has it. `store` is None when there is no list. A
/// closed list has a step of its own, which takes these keys out too.
fn unlisted_in(folder: &ReadFolder, store: Option<&Store>, log: Option<&Log>) -> Option<Unlisted> {
    let log = log?;
    let none = Store::default();
    let ids = log.unlisted(store.unwrap_or(&none));
    if ids.is_empty() || store.is_some_and(|store| shuts(store, Some(log))) {
        return None;
    }
    let (at_keys, at_log, count) = (at_keys(folder), at_log(folder), keys(ids.len()));
    let danger = "that no line calls taken out, which an old list that is put back can open";
    Some(if store.is_none() {
        let step = LIST_LOST.step;
        Unlisted {
            sign: LIST_LOST,
            ids: Vec::new(),
            why: format!(
                "there is no {at_keys}, and {at_log} has {count} {danger}. Take them out: {step}"
            ),
        }
    } else {
        let step = LIST_SHORT.step;
        let first = &ids[..ids.len().min(NAMED)];
        let mut named = first.join(", ");
        if ids.len() > NAMED {
            named.push_str(&format!(" and {} more", ids.len() - NAMED));
        }
        Unlisted {
            sign: LIST_SHORT,
            ids: first.iter().map(ToString::to_string).collect(),
            why: format!(
                "{at_log} has {count} that {at_keys} does not hold and {danger}. Take each out by its id, the keys of the list go on: {step}, for {named}. If a removal had ended with 1, take every key out instead: {}",
                LIST_LOST.step
            ),
        }
    })
}

/// [`Unlisted`], looked for twice. `make` writes the line of a key before the
/// list has it, so one look can find a key that is just being made, and its
/// step would take that out. The second look is under the lock, when no
/// command is at work. While one holds the lock to the end of the wait nothing
/// is known and nothing is said. When there is no lock to be had at all, no
/// command makes a key either, and the first look stands.
fn unlisted(folder: &ReadFolder, store: Option<&Store>, log: Option<&Log>) -> Option<Unlisted> {
    let seen = unlisted_in(folder, store, log)?;
    match folder.lock(LOCK_WAIT) {
        Ok(_held) => {
            let store = read_keys::load(folder).ok()?;
            unlisted_in(folder, store.as_ref(), Log::read(folder).ok().as_ref())
        }
        Err(LockError::Busy) => None,
        Err(LockError::Io(_)) => Some(seen),
    }
}

/// That a key opens which should not: the disk is full, or the list cannot be
/// replaced for another cause.
fn still_opens(folder: &ReadFolder) -> String {
    format!(
        "a key still opens what it did, though {} calls it taken out or cannot vouch for it: make room or mend what is wrong, and run the command again",
        at_log(folder)
    )
}

fn put_back(folder: &ReadFolder, count: usize) -> String {
    format!(
        "{} had {} again that {} calls taken out, and it is out for good. If the list came from a restore or a copy, every key goes: tehas help read-cert has the steps",
        at_keys(folder),
        keys(count),
        at_log(folder)
    )
}

fn tell_put_back(folder: &ReadFolder, count: usize) {
    if count > 0 {
        tell(format_args!("tehas read-key: {}", put_back(folder, count)));
    }
}

/// Write the lines that keys taken out before still owe to the log. Whether
/// there was one; [`compare`] then takes them off the list.
fn pay_owed(locked: &Locked, store: &Store, log: &mut Log, now: i64) -> io::Result<bool> {
    let lines: Vec<Line> = store.owed.iter().map(|id| log.removal(id, now)).collect();
    locked.append_log(&lines)?;
    let is_paid = !lines.is_empty();
    lines.into_iter().for_each(|l| log.add(l));
    Ok(is_paid)
}

fn untaken(what: &str, e: &io::Error) -> Stop {
    Stop(exit::FAILED, format!("{what} could not be taken away: {e}"))
}

fn unwritten(what: &str, e: &io::Error) -> Stop {
    Stop(exit::FAILED, format!("{what} could not be written: {e}"))
}

fn locked(folder: &ReadFolder) -> Result<Locked<'_>, Stop> {
    folder.lock(LOCK_WAIT).map_err(|e| match e {
        LockError::Busy => Stop(
            exit::read::BUSY,
            "another command holds the lock of the folder. Try again, and end that command if it does not end by itself".into(),
        ),
        LockError::Io(e) => Stop(
            exit::FAILED,
            format!(
                "{} or {} cannot be used: {e}",
                folder.dir().display(),
                folder.log_dir().display()
            ),
        ),
    })
}

/// What `make` gives: the one place where a key is shown.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Made {
    api: u8,
    id: String,
    name: String,
    rights: Vec<String>,
    made: String,
    ends: String,
    key: String,
    /// How many keys the name had already.
    same_name: usize,
}

fn make(
    folder: &ReadFolder,
    clock: &Clock,
    random: &mut dyn FnMut(&mut [u8]) -> io::Result<()>,
    (name, rights, days): (&str, &[Right], i64),
) -> Result<Made, Stop> {
    let locked = locked(folder)?;
    let mut store = read_keys::load(folder)
        .map_err(|Unreadable| unreadable(folder))?
        .unwrap_or_default();
    let mut log = Log::read(folder);
    let is_paid = match &mut log {
        Ok(log) => {
            pay_owed(&locked, &store, log, clock.now).map_err(|e| unwritten(&at_log(folder), &e))?
        }
        Err(_) => false,
    };
    let compared = compare(&mut store, log.as_ref().ok());
    if is_paid || compared.is_changed() {
        read_keys::save(&locked, &mut store).map_err(|e| unwritten(&at_keys(folder), &e))?;
    }
    tell_put_back(folder, compared.put_back);
    let mut log = match log {
        Ok(log) if !store.closed => log,
        log => {
            let why = closed_for(folder, log.err().as_ref());
            return Err(Stop(exit::FAILED, why));
        }
    };
    let now = clock.now;
    // The list holds no key then, so what the log has lost is of no account to
    // those that come. The ids that were lost with it are used up all the same.
    let mut anew = Vec::new();
    if log.is_short(&store) {
        anew.push(Line::empty(now));
        anew.extend(log.lacks(&store).map(|id| log.removal(id, now)));
    }
    let items = &mut store.items;
    // An ended key is put down as ended, and taken out a month later, by a
    // clock that can be trusted alone.
    let mut lines = Vec::new();
    if items.iter().filter_map(Item::key).any(|k| k.has_ended(now)) && clock.is_sound(folder) {
        read_keys::note_ended(items, now).map_err(|e| unwritten("the list of keys", &e))?;
        let old = |k: &Key| now - k.ends > KEPT_ENDED * DAY;
        lines = items
            .iter()
            .filter(|i| i.key().is_some_and(old))
            .map(|i| Line::of(i).removed(now))
            .collect();
        items.retain(|i| !i.key().is_some_and(old));
    }
    if items.len() >= MOST {
        return Err(Stop(
            exit::FAILED,
            format!("there are {MOST} keys, the most there can be: take one out first"),
        ));
    }
    let same_name = items
        .iter()
        .filter(|i| i.label().name.as_deref() == Some(name))
        .count();
    let (item, key) = loop {
        let (mut id, mut secret) = ([0u8; 4], [0u8; 32]);
        random(&mut id)
            .and_then(|()| random(&mut secret))
            .map_err(|e| Stop(exit::FAILED, format!("no random bytes: {e}")))?;
        let ends = now + days * DAY;
        let made = read_keys::make(id, secret, name, rights, (now, ends))
            .map_err(|_| Stop(exit::FAILED, "the key could not be made".into()))?;
        // An id is never used again: the logs name a key by it.
        let id = made.0.label().id.clone().unwrap_or_default();
        let taken = items.iter().any(|i| i.label().id.as_deref() == Some(&id));
        if !taken && !log.knows(&id) && !store.removed.contains(&id) {
            break made;
        }
    };
    locked
        .first_alive(now)
        .map_err(|e| unwritten("the time", &e))?;
    lines.extend(anew);
    let line = Line::of(&item);
    lines.push(line.clone());
    locked
        .append_log(&lines)
        .map_err(|e| unwritten(&at_log(folder), &e))?;
    lines.into_iter().for_each(|l| log.add(l));
    items.push(item);
    log.teach(&mut store);
    if let Err(e) = read_keys::save(&locked, &mut store) {
        let _ = locked.append_log(&[line.removed(now)]);
        return Err(unwritten(&at_keys(folder), &e));
    }
    Ok(Made {
        api: 1,
        id: line.id.unwrap_or_default(),
        name: name.to_string(),
        rights: line.rights,
        made: iso(now),
        ends: line.ends.unwrap_or_default(),
        key,
        same_name,
    })
}

/// A key as `list` shows it.
#[derive(Serialize)]
struct Shown {
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rights: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    made: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ends: Option<String>,
}

#[derive(Serialize)]
struct Listed {
    api: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    closed: Option<Sign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unlisted: Option<Unlisted>,
    keys: Vec<Shown>,
    /// Why a key opens that should not: it could not be written down.
    #[serde(skip)]
    still_open: Option<String>,
}

fn list(folder: &ReadFolder, clock: &Clock) -> Result<Listed, Stop> {
    let found = read_keys::load(folder).map_err(|Unreadable| unreadable(folder))?;
    let log = Log::read(folder);
    let unlisted = unlisted(folder, found.as_ref(), log.as_ref().ok());
    let store = found.unwrap_or_default();
    let is_out = |item: &Item| log.as_ref().is_ok_and(|log| log.is_removed(item));
    let should_shut = shuts(&store, log.as_ref().ok());
    // It was read before it is written down, so this answer still shows a key
    // that goes. What cannot be written down is shown as a request finds it.
    let settled = settle(folder, clock).map_err(|unsettled| unsettled.stop);
    let is_down = settled.is_ok();
    let is_shut = if is_down { should_shut } else { store.closed };
    let opens = !is_down && !store.closed && (should_shut || store.items.iter().any(is_out));
    let shown = |item: &Item| {
        let line = Line::of(item);
        Shown {
            state: match item.key() {
                _ if is_down && is_out(item) => "removed",
                None => "unknown",
                Some(k) if k.has_ended(clock.now) => "ended",
                Some(_) if is_shut => "closed",
                Some(_) => "good",
            },
            id: line.id,
            name: line.name,
            rights: line.rights,
            made: line.made,
            ends: line.ends,
        }
    };
    let mut listed = Listed {
        api: 1,
        closed: is_shut.then_some(CLOSED),
        unlisted: None,
        keys: store.items.iter().map(shown).collect(),
        still_open: None,
    };
    if is_shut {
        let why = closed_for(folder, log.as_ref().err());
        tell(format_args!("tehas read-key: {why}"));
    } else if let Some(found) = unlisted {
        tell(format_args!("tehas read-key: {}", found.why));
        listed.unlisted = Some(found);
    }
    match settled {
        Ok(Settled { put_back, unpaid }) => {
            if let Some(why) = unpaid {
                tell(format_args!("tehas read-key: {why}"));
            }
            tell_put_back(folder, put_back);
        }
        Err(Stop(_, why)) if opens => {
            listed.still_open = Some(format!("{}: {why}", still_opens(folder)));
        }
        Err(Stop(_, why)) => {
            tell(format_args!(
                "tehas read-key: what was found of the keys is not written down: {why}"
            ));
        }
    }
    Ok(listed)
}

/// What [`settle`] did.
#[derive(Debug, Default, PartialEq, Eq)]
struct Settled {
    /// How many keys were in the list again that had been taken out.
    put_back: usize,
    /// Why the line of a key taken out is not in the log yet. The key is out of
    /// the list, so it opens nothing.
    unpaid: Option<String>,
}

/// Why [`settle`] could not write down what it found.
#[derive(Debug)]
struct Unsettled {
    stop: Stop,
    /// It was the end of a key and nothing else. Such a key opens nothing all
    /// the same: a request asks for its end.
    is_end_alone: bool,
}

/// Write down what has become of the keys: one that the log calls taken out
/// goes, the list is closed when the log cannot vouch for it, and a key that
/// has ended is put down as ended when the clock can be trusted. A line that is
/// owed to the log is written. It writes nothing and takes no lock when there is
/// nothing of it.
fn settle(folder: &ReadFolder, clock: &Clock) -> Result<Settled, Unsettled> {
    // The list is read before the log. A command writes the log first, so no
    // key is seen without its line while another command works.
    let look = |store: &mut Store, log: Option<&Log>| -> Result<(bool, Compared), Unsettled> {
        let compared = compare(store, log);
        let mut keys = store.items.iter().filter_map(Item::key);
        let due = keys.any(|k| !k.ended && k.has_ended(clock.now)) && clock.is_sound(folder);
        if due {
            read_keys::note_ended(&mut store.items, clock.now).map_err(|e| Unsettled {
                stop: unwritten(&at_keys(folder), &e),
                is_end_alone: !compared.is_changed(),
            })?;
        }
        Ok((due || compared.is_changed(), compared))
    };
    let Ok(Some(mut store)) = read_keys::load(folder) else {
        return Ok(Settled::default());
    };
    let log = Log::read(folder).ok();
    let (is_due, compared) = look(&mut store, log.as_ref())?;
    if !is_due && (store.owed.is_empty() || log.is_none()) {
        return Ok(Settled::default());
    }
    let locked = locked(folder).map_err(|stop| Unsettled {
        stop,
        is_end_alone: is_due && !compared.is_changed() && store.owed.is_empty(),
    })?;
    let Ok(Some(mut store)) = read_keys::load(folder) else {
        return Ok(Settled::default());
    };
    let mut log = Log::read(folder).ok();
    let mut unpaid = None;
    let paid = log
        .as_mut()
        .map_or(Ok(false), |log| pay_owed(&locked, &store, log, clock.now));
    let is_paid = paid.unwrap_or_else(|e| {
        let Stop(_, why) = unwritten(&at_log(folder), &e);
        unpaid = Some(format!(
            "the line of a key taken out is not in the log yet: {why}"
        ));
        false
    });
    let (is_changed, compared) = look(&mut store, log.as_ref())?;
    if is_changed || is_paid {
        read_keys::save(&locked, &mut store).map_err(|e| Unsettled {
            stop: unwritten(&at_keys(folder), &e),
            is_end_alone: !compared.is_changed() && !is_paid,
        })?;
    }
    Ok(Settled {
        put_back: compared.put_back,
        unpaid,
    })
}

/// Whether a server may open its port on the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    Good,
    /// What was found, and more than the end of a key, could not be written
    /// down, for another command held the lock the whole time. That passes by
    /// itself.
    Held,
    /// A person has something to do first.
    Lost,
}

/// The health run's part: what [`settle`] does. It says a line of what it finds
/// and stops nothing.
pub fn settle_here(home: &Home) -> Trust {
    let (trust, stands) = settled_here(home);
    for line in stands {
        tell(format_args!("{line}"));
    }
    trust
}

/// The same for the server, which looks each minute: what stands until someone
/// mends it is given back and not said. A key that the list lacks shuts out none
/// that it has, and neither does the end of one that could not be written down.
pub fn settled_here(home: &Home) -> (Trust, Vec<String>) {
    let clock = Clock {
        now: time::now(),
        synchronised: &clock::synchronised,
    };
    settle_at(home, &clock)
}

fn settle_at(home: &Home, clock: &Clock) -> (Trust, Vec<String>) {
    let folder = ReadFolder::of(home);
    let settled = settle(&folder, clock);
    let mut stands = Vec::new();
    match &settled {
        Ok(Settled {
            put_back: count,
            unpaid,
        }) => {
            if *count > 0 {
                let why = put_back(&folder, *count);
                tell(format_args!("WARN: the read interface: {why}"));
            }
            stands.extend(
                unpaid
                    .iter()
                    .map(|why| format!("WARN: the read interface: {why}")),
            );
        }
        Err(Unsettled {
            stop: Stop(_, why), ..
        }) => stands.push(format!(
            "WARN: what is wrong with the keys of the read interface is not written down: {why}"
        )),
    }
    let found = health(home);
    if let Some(why) = &found.reason {
        stands.push(format!("WARN: the read interface: {why}"));
    }
    let trust = match settled {
        Err(Unsettled {
            stop: Stop(exit::read::BUSY, _),
            is_end_alone: false,
        }) => Trust::Held,
        Err(unsettled) if !unsettled.is_end_alone => Trust::Lost,
        _ if found.reason.is_some() && !found.is_short => Trust::Lost,
        _ => Trust::Good,
    };
    (trust, stands)
}

/// The keys that are here and those that left, for the log of who read what.
/// None while either is not known.
pub(crate) fn stay(home: &Home) -> Option<Stay> {
    let folder = ReadFolder::of(home);
    let store = read_keys::load(&folder).ok()?.unwrap_or_default();
    let log = Log::read(&folder)
        .ok()
        .filter(|log| !log.is_short(&store))?;
    let ids = store.items.iter().filter_map(|i| i.label().id.as_deref());
    let left = log.left();
    Some(Stay {
        here: ids.filter_map(KeyId::of).collect(),
        left: left
            .filter_map(|(id, at)| Some((KeyId::of(id)?, at)))
            .collect(),
    })
}

/// What the health file says of the keys.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub closed: Option<Sign>,
    /// Why a person should look.
    pub reason: Option<String>,
    /// Whether that is only that the list lacks a key: those it has are good.
    is_short: bool,
}

/// The keys of `home` as they stand. It changes nothing, and takes the lock when
/// it has to look twice.
pub fn health(home: &Home) -> Health {
    let folder = ReadFolder::of(home);
    let (is_gone, mut store) = match read_keys::load(&folder) {
        Ok(store) => (store.is_none(), store.unwrap_or_default()),
        Err(Unreadable) => {
            return Health {
                closed: None,
                reason: Some(unreadable(&folder).1),
                is_short: false,
            }
        }
    };
    let was_closed = store.closed;
    let log = Log::read(&folder);
    let again = compare(&mut store, log.as_ref().ok()).put_back;
    let fault = log.as_ref().err();
    // The run has written down what it found, so what is not down could not be,
    // and a request finds the list as it was.
    let mut is_short = false;
    let reason = match (store.closed, was_closed) {
        (true, true) => Some(closed_for(&folder, fault)),
        (true, false) if store.items.is_empty() => Some(ways_on(&folder, fault)),
        (true, false) => Some(format!(
            "{}. {}",
            still_opens(&folder),
            ways_on(&folder, fault)
        )),
        (false, _) if again > 0 => Some(still_opens(&folder)),
        (false, _) => {
            let store = (!is_gone).then_some(&store);
            let found = unlisted(&folder, store, log.as_ref().ok());
            is_short = found.as_ref().is_some_and(|u| u.sign == LIST_SHORT);
            found.map(|u| u.why)
        }
    };
    Health {
        closed: (store.closed && (was_closed || store.items.is_empty())).then_some(CLOSED),
        reason,
        is_short,
    }
}

/// A list with no key that was closed and that no person has looked at.
#[cfg(test)]
pub fn plant_closed(home: &std::path::Path) {
    let folder = ReadFolder::of(&Home::new(home));
    let mut store = Store {
        closed: true,
        removed: ["0a1b2c3d".to_string()].into(),
        before: Before::Any,
        ..Store::default()
    };
    read_keys::save(&locked(&folder).unwrap(), &mut store).unwrap();
}

/// A new key, and its id.
#[cfg(test)]
pub fn plant_key(home: &std::path::Path) -> String {
    let clock = Clock {
        now: time::now(),
        synchronised: &|| true,
    };
    let folder = ReadFolder::of(&Home::new(home));
    let of = ("north", &Right::ALL[..], 90);
    make(&folder, &clock, &mut system_random, of).unwrap().id
}

/// The list as it is now, put back after `meanwhile`.
#[cfg(test)]
fn plant_back(home: &std::path::Path, meanwhile: impl Fn()) {
    let folder = ReadFolder::of(&Home::new(home));
    let keys = folder.path(tehas_core::read_folder::ReadFile::Keys);
    let old = std::fs::read(&keys).unwrap();
    meanwhile();
    std::fs::write(&keys, old).unwrap();
}

/// A list of an older day: it has a key again that was taken out.
#[cfg(test)]
pub fn plant_old_list(home: &std::path::Path) {
    let id = plant_key(home);
    let folder = ReadFolder::of(&Home::new(home));
    plant_back(home, || {
        remove(&folder, time::now(), Some(&id)).unwrap();
    });
}

/// A list of an older day: it lacks a key that the log has.
#[cfg(test)]
pub fn plant_short_list(home: &std::path::Path) {
    plant_key(home);
    plant_back(home, || {
        plant_key(home);
    });
}

#[derive(Debug, Serialize)]
struct Removed {
    api: u8,
    removed: Vec<Label>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unreadable: bool,
    /// Whether the log has the id that was asked for.
    #[serde(skip)]
    known: bool,
}

/// Take out the key `id`, or every key. The line is on the disk before the list
/// changes, so an old list that comes back later finds the key called taken
/// out. A line that cannot be written keeps no key alive: the list changes all
/// the same and owes the line, the command fails, and the next look writes it.
///
/// Every key goes, with `id` None, also when the log cannot be read. It is then
/// put aside and a new one begins: that the list was emptied, and each id that
/// the list knows, so none is used again and no list of before opens anything.
/// It goes on a full disk too: the list itself is taken away then.
///
/// Whatever stops it, [`became`] looks at the list that is there and says what
/// is true of the keys, and for every key it takes that list away.
fn remove(folder: &ReadFolder, now: i64, id: Option<&str>) -> Result<Removed, Stop> {
    let mut aside = None;
    let done = take_out(folder, now, id, &mut aside).map_err(|failed| {
        let words = became(folder, now, id, &failed);
        let Stop(rc, why) = failed.stop;
        Stop(rc, format!("{words}: {why}"))
    });
    // After the keys: words that cannot be written must leave none standing.
    if let Some(path) = aside {
        let (at, path) = (at_log(folder), path.display());
        tell(format_args!(
            "tehas read-key: {at} could not be read and is kept as {path}"
        ));
    }
    done
}

/// Why [`take_out`] stopped, and what it knows that the list does not show.
struct Failed {
    stop: Stop,
    /// The list is as it should be, and it owes the log its lines.
    is_owed: bool,
    /// What is left to do where no list is found: the words of [`shut`].
    if_gone: Option<String>,
}

impl From<Stop> for Failed {
    fn from(stop: Stop) -> Failed {
        Failed {
            stop,
            is_owed: false,
            if_gone: None,
        }
    }
}

/// The list as a request finds it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// There is none.
    Gone,
    /// The key opens something, or any does where every key was to go.
    Opens,
    /// There is one, and it does not.
    Shut,
    /// There is one with no key in it, as another command leaves it.
    Empty,
}

fn seen(folder: &ReadFolder, now: i64, id: Option<&str>) -> Seen {
    let store = match read_keys::load(folder) {
        Ok(Some(store)) => store,
        Ok(None) => return Seen::Gone,
        Err(Unreadable) => return Seen::Shut,
    };
    if store.items.is_empty() {
        return Seen::Empty;
    }
    let mut keys = store.items.iter().filter_map(Item::key);
    if !store.closed && keys.any(|k| !k.has_ended(now) && id.is_none_or(|id| k.id == id)) {
        Seen::Opens
    } else {
        Seen::Shut
    }
}

/// What is true of the keys after a removal that was stopped: the one place that
/// says it, by one last look at the list, and not by what was found or meant
/// before. When every key was to go the list is taken away here, also where no
/// lock can be had and where no key opens at the moment: a list that stays opens
/// its keys again when a mode or a clock is mended. Only one that was written and
/// opens nothing stays, for the lines that it owes.
fn became(folder: &ReadFolder, now: i64, id: Option<&str>, failed: &Failed) -> String {
    let goes = id.is_none() && (!failed.is_owed || seen(folder, now, id) == Seen::Opens);
    let is_away = goes && folder.remove_keys().is_ok();
    let mut found = seen(folder, now, id);
    // A list that is away is gone also where its folder is refused to a reader.
    if is_away && read_keys::load(folder).is_err() {
        found = Seen::Gone;
    }
    let again = "Make room or mend what is wrong, and run the command again";
    match (id, found, &failed.if_gone) {
        (None, Seen::Opens, _) => format!("a key still opens what it did: the list of keys could not be taken away, or came back. {again}"),
        (Some(_), Seen::Opens, _) => format!("the key still opens what it did. {again}. To shut every key at once: {}", CLOSED.step),
        (_, Seen::Shut | Seen::Empty, _) if failed.is_owed && !goes => "the keys are taken out, but their lines are not in the log, so an old list that is put back can open them. Mend that and run the command again".into(),
        (None, Seen::Gone, _) if goes && !is_away => format!("every key is shut now: there is no list. But whether another command is about to write one could not be seen. {again} at once"),
        (_, Seen::Gone, Some(words)) => words.clone(),
        (None, Seen::Gone | Seen::Empty, _) => format!("every key is shut now. But the log may have no line that they are taken out, so an old list that is put back can open them. {again}"),
        (None, Seen::Shut, _) => format!("no key opens anything as things are, but the list of keys could not be taken away, or came back, and what it has opens again when that is mended. {again} at once"),
        (Some(id), _, _) => format!("the key {id} opens nothing as things are, but the command could not do its work. {again}"),
    }
}

#[cfg(test)]
thread_local! {
    /// What another program does while a removal is at work: once, right before the
    /// removal writes its own list.
    static MEANWHILE: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
}

/// [`remove`]; `aside` is where a log that cannot be read is kept.
fn take_out(
    folder: &ReadFolder,
    now: i64,
    id: Option<&str>,
    aside: &mut Option<PathBuf>,
) -> Result<Removed, Failed> {
    let locked = locked(folder)?;
    let (found, unreadable_list) = match read_keys::load(folder) {
        Ok(store) => (store, false),
        Err(Unreadable) if id.is_none() => (None, true),
        Err(Unreadable) => {
            let why = format!(
                "{} cannot be read; {} puts an empty list in its place",
                at_keys(folder),
                CLOSED.step
            );
            return Err(Stop(exit::FAILED, why).into());
        }
    };
    let had_none = found.is_none() && !unreadable_list;
    let mut store = found.unwrap_or_default();
    let all = id.is_none();
    let mut log = Log::read(folder);
    let mut anew = false;
    if let (true, Err(fault)) = (all, &log) {
        let fault = log_fault(folder, Some(fault));
        let path = locked.put_aside(LogFile::Keys, now).map_err(|e| {
            Stop(
                exit::FAILED,
                format!("{fault}. It could not be put aside safely: {e}"),
            )
        })?;
        *aside = Some(path);
        (log, anew) = (Ok(Log::default()), true);
    }
    let goes = |i: &Item| all || i.label().id.as_deref() == id;
    let items = std::mem::take(&mut store.items);
    let (out, stay): (Vec<Item>, Vec<Item>) = items.into_iter().partition(goes);
    let mut removed: Vec<Label> = out.iter().map(|i| i.label().clone()).collect();
    let mut lines: Vec<Line> = Vec::new();
    let mut written = match &mut log {
        Err(e) => Err(Stop(exit::FAILED, log_fault(folder, Some(e)))),
        Ok(log) => {
            anew |= all && log.is_short(&store);
            // What the log still has as made and the list has no more: the keys
            // of a list that could not be read, and those whose line failed.
            let is_listed = |l: &Line| out.iter().chain(&stay).any(|i| i.label().id == l.id);
            let owed: Vec<Line> = log
                .standing()
                .filter(|l| !is_listed(l) && (id.is_none() || l.id.as_deref() == id))
                .map(|l| l.clone().removed(now))
                .collect();
            // A key that the list does not know at all is taken out here and now.
            let is_known = |id: &str| store.removed.contains(id) || store.owed.contains(id);
            if unreadable_list || (all && had_none) || id.is_some_and(|id| !is_known(id)) {
                removed.extend(owed.iter().map(Line::label));
            }
            let new = out.iter().filter(|i| !log.is_removed(i));
            lines.extend(anew.then(|| Line::empty(now)));
            lines.extend(new.map(|i| Line::of(i).removed(now)));
            lines.extend(owed);
            // What the list alone still knows. Lines that the log has lost are
            // given back only when every key goes: else it would look whole.
            let is_due = |id: &&String| {
                let has = |l: &Line| l.id.as_ref() == Some(*id);
                (all || store.owed.contains(*id)) && !lines.iter().any(has)
            };
            let due = log.lacks(&store).filter(is_due);
            let due: Vec<Line> = due.map(|id| log.removal(id, now)).collect();
            lines.extend(due);
            write_lines(&locked, log, &lines)
        }
    };
    store.items = stay;
    if written.is_err() {
        let ids = out.iter().filter_map(|i| i.label().id.clone());
        store.owed.extend(ids);
    }
    // A person who takes every key out has looked.
    let opens = all && written.is_ok() && std::mem::take(&mut store.closed);
    let compared = compare(&mut store, log.as_ref().ok());
    let is_due = !out.is_empty() || unreadable_list || opens || compared.is_changed();
    if all {
        // Every key goes by the removal that no other writer undoes, whatever was
        // found: a command may have a list ready that is not in its place yet. The
        // list without a key comes after it. Where that removal did not come to
        // its end, nothing is done, whatever else could be written.
        locked
            .remove_keys()
            .map_err(|e| untaken(&at_keys(folder), &e))?;
        store.before = Before::None;
    }
    // Where there was no list and none is due, none is made: a folder with a
    // list and no time is one that came back from an older day.
    if is_due || (all && !had_none) {
        #[cfg(test)]
        MEANWHILE.take().into_iter().for_each(|act| act());
        let mut saved = read_keys::save(&locked, &mut store);
        // To take a file away needs no room, and no list is no key. An old list
        // opens nothing either, beside a log that has not its keys.
        let is_gone = saved.is_err()
            && (!all || locked.remove_keys().is_ok())
            && matches!(read_keys::load(folder), Ok(None));
        if let (true, Ok(log)) = (is_gone, &mut log) {
            if written.is_err() {
                written = write_lines(&locked, log, &lines);
                store.closed &= written.is_err();
                log.teach(&mut store);
            }
            saved = read_keys::save(&locked, &mut store);
        }
        if let Err(e) = saved {
            let left = shut(id, log.as_ref().ok(), written.is_ok());
            // With no list and no lines the lines are what a person must know of.
            let stop = match written {
                Err(stop) if is_gone => stop,
                _ => unwritten(&at_keys(folder), &e),
            };
            return Err(Failed {
                stop,
                is_owed: false,
                if_gone: Some(left),
            });
        }
    } else if !all {
        // Nothing is to be written, and that the key is out is said all the same.
        locked
            .confirm_keys(&store.before)
            .map_err(|e| unwritten(&at_keys(folder), &e))?;
    }
    tell_put_back(folder, compared.put_back);
    written.map_err(|stop| Failed {
        stop,
        is_owed: true,
        if_gone: Some(shut(id, log.as_ref().ok(), false)),
    })?;
    Ok(Removed {
        api: 1,
        removed,
        unreadable: unreadable_list,
        known: id.is_some_and(|id| {
            store.owed.contains(id)
                || store.removed.contains(id)
                || log.is_ok_and(|log| log.knows(id))
        }),
    })
}

/// That every key is shut, as there is no list and none can be written, and what
/// is left to do. `log` has the lines of this removal when they are `written`.
/// A removal by `id` speaks for that key alone: the others that an old list
/// would open are counted, and None of `log` is one that cannot be read. No old
/// list is named as a way back: a removal that was cut off has no line, so its
/// key would open again.
fn shut(id: Option<&str>, log: Option<&Log>, written: bool) -> String {
    let ids = log.map_or(Vec::new(), |log| log.unlisted(&Store::default()));
    let left = ids.iter().filter(|other| Some(**other) != id).count();
    if written && id.is_some() && log.is_none_or(Log::is_torn) {
        return format!(
            "every key is shut now: there is no list. But the log has lost lines, so nobody knows which keys an old list can still open. Take every key out: {}",
            CLOSED.step
        );
    }
    let others = format!(
        "{} more can still be opened by an old list. Take every key out: {}",
        keys(left),
        CLOSED.step
    );
    let rest = match (id, written) {
        (Some(id), true) if left > 0 => {
            let own = if log.is_some_and(|log| log.knows(id)) {
                format!("The log has the line that {id} is taken out")
            } else {
                format!("The log has no key {id}")
            };
            format!(". {own}, and {others}")
        }
        (_, true) => ", and the log has the line of each key taken out, so none is left to take out. A new key can be made when the list can be written".into(),
        (Some(id), false) => {
            let own = format!(". But the line that {id} is taken out could not be written, so an old list that is put back can open it. Make room or mend what is wrong, and run the command again");
            if left > 0 {
                format!("{own}. That takes out {id} alone. After it, {others}")
            } else {
                own
            }
        }
        (None, false) => ". But the log has no line yet that they are taken out, so an old list that is put back can open them. Make room or mend what is wrong, and run the command again".into(),
    };
    format!("every key is shut now: there is no list{rest}")
}

fn write_lines(locked: &Locked, log: &mut Log, lines: &[Line]) -> Result<(), Stop> {
    let done = locked.append_log(lines);
    done.map_err(|e| unwritten(&at_log(locked.folder()), &e))?;
    lines.iter().cloned().for_each(|l| log.add(l));
    Ok(())
}

/// 32 bytes at a time from the system.
fn system_random(bytes: &mut [u8]) -> io::Result<()> {
    File::open("/dev/urandom")?.read_exact(bytes)
}

/// The answer on standard output, whole, or the status of what went wrong. A
/// reader that has gone is no fault to tell a person of.
fn say(text: &str) -> Result<(), Stop> {
    match tehas_core::out::print(&format!("{text}\n")) {
        exit::OK => Ok(()),
        exit::CLOSED => Err(Stop(exit::CLOSED, String::new())),
        rc => Err(Stop(rc, "the answer could not be written".into())),
    }
}

fn print<T: Serialize>(answer: &T) -> Result<(), Stop> {
    let text = serde_json::to_string(answer)
        .map_err(|_| Stop(exit::FAILED, "the answer could not be written".into()))?;
    say(&text)
}

/// A new key whose answer was not written whole is taken out again: nobody was
/// shown it.
fn unshown(folder: &ReadFolder, now: i64, id: &str, Stop(rc, why): Stop) -> Stop {
    let then = match remove(folder, now, Some(id)) {
        Ok(_) => format!("the new key {id} is taken out again, as nobody was shown it"),
        Err(Stop(_, why)) => {
            format!("nobody was shown the new key {id}: take it out with tehas read-key remove {id} ({why})")
        }
    };
    let why = if why.is_empty() {
        "nobody read the answer".into()
    } else {
        why
    };
    Stop(rc, format!("{why}; {then}"))
}

fn keys(n: usize) -> String {
    format!("{n} {}", if n == 1 { "key" } else { "keys" })
}

/// What a person should know of the rights that a new key has: what each shows, and
/// once what the mask does not know. `status` shows no line of a log.
fn shows(rights: &[Right]) -> Vec<&'static str> {
    let shown = |right: &Right| {
        match right {
        Right::Status => None,
        Right::Events => Some("events shows lines of the dispatcher's log"),
        Right::Runs => Some("runs shows the provider and the model as they were set, and lines from the log of a run that stopped"),
        Right::Logs => Some("logs shows all that the models, their tools, git, docker and Pi wrote in a run"),
    }
    };
    let mut lines: Vec<_> = rights.iter().filter_map(shown).collect();
    if !lines.is_empty() {
        lines.push("the mask does not know a password that stands in a setting not made for one: look over your settings first");
    }
    lines
}

/// Do what is asked and print it: the answer on standard output, and with
/// `--json` a person's words on standard error. What the rights of a new key show
/// is on standard error either way.
fn run(folder: &ReadFolder, clock: &Clock, ask: &Ask, json: bool) -> Result<(), Stop> {
    match ask {
        Ask::Make { name, rights, days } => {
            let made = make(folder, clock, &mut system_random, (name, rights, *days))?;
            let had = format!("the name {name} had {} already", keys(made.same_name));
            let shown = if json {
                print(&made)
            } else {
                say(&format!(
                    "key     {}\nid      {}\nname    {}\nrights  {}\nends    {}\n{had}; this key is not shown again",
                    made.key, made.id, made.name, made.rights.join(","), made.ends
                ))
            };
            shown.map_err(|e| unshown(folder, clock.now, &made.id, e))?;
            if json {
                tell(format_args!(
                    "tehas read-key: {had}; this key is not shown again"
                ));
            }
            for line in shows(rights) {
                tell(format_args!("tehas read-key: {line}"));
            }
        }
        Ask::List => {
            let mut listed = list(folder, clock)?;
            let done = match listed.still_open.take() {
                Some(why) => Err(Stop(exit::FAILED, why)),
                None => Ok(()),
            };
            if json {
                return print(&listed).and(done);
            }
            if listed.keys.is_empty() {
                return say("no keys").and(done);
            }
            let or = |v: Option<String>| v.unwrap_or_else(|| "?".into());
            let lines = listed.keys.into_iter().map(|k| {
                let rights = Some(k.rights.join(",")).filter(|r| !r.is_empty());
                format!(
                    "{}  {:<7}  {}  {}  {}",
                    or(k.id),
                    k.state,
                    or(k.ends),
                    or(k.name),
                    or(rights)
                )
            });
            say(&lines.collect::<Vec<_>>().join("\n"))?;
            done?;
        }
        Ask::Remove(_) | Ask::RemoveAll => {
            let id = match ask {
                Ask::Remove(id) => Some(id.as_str()),
                _ => None,
            };
            let gone = remove(folder, clock.now, id)?;
            let n = keys(gone.removed.len());
            let said = match id {
                // With no TEHAS_HOME that is the home of this account, which
                // may be another than the one that was meant.
                Some(id) if gone.removed.is_empty() => format!(
                    "{} has no key {id}: {}",
                    at_keys(folder),
                    if gone.known {
                        "it was taken out before"
                    } else {
                        "the log has no key of that id either"
                    }
                ),
                Some(id) => format!("the key {id} is taken out"),
                None if gone.unreadable => {
                    format!(
                        "the list could not be read and is put away whole; the log knew {n} of it"
                    )
                }
                None => format!("{n} taken out"),
            };
            if json {
                print(&gone)?;
                tell(format_args!("tehas read-key: {said}"));
            } else {
                say(&said)?;
            }
        }
    }
    Ok(())
}

pub fn main(given: &[String]) -> u8 {
    let (ask, json) = match words(given) {
        Ok(asked) => asked,
        Err(why) => {
            tell(format_args!("tehas read-key: {why}\n{USAGE}"));
            return exit::USAGE;
        }
    };
    let Some(home) = Home::of_host() else {
        tell(format_args!(
            "tehas read-key: neither TEHAS_HOME nor HOME is set"
        ));
        return exit::SETTINGS;
    };
    let clock = Clock {
        now: time::now(),
        synchronised: &clock::synchronised,
    };
    match run(&ReadFolder::of(&home), &clock, &ask, json) {
        Ok(()) => exit::OK,
        Err(Stop(rc, why)) => {
            if !why.is_empty() {
                tell(format_args!("tehas read-key: {why}"));
            }
            rc
        }
    }
}

#[cfg(test)]
mod tests {
    mod kept_log;

    use super::log::words_of;
    use super::*;
    use std::fs;
    use std::time::Duration;
    use tehas_core::read_folder::{alive_text, ReadFile, Written};
    use tehas_core::read_keys::{check, Refusal, PREFIX};
    use tehas_core::testdir::TestDir;

    const T: i64 = 1_798_410_600; // 2026-12-27T22:30:00Z
    const ALL: &[Right] = &Right::ALL;

    fn folder(d: &TestDir) -> ReadFolder {
        ReadFolder::of(&Home::new(d.path()))
    }

    fn at(now: i64) -> Clock<'static> {
        Clock {
            now,
            synchronised: &|| true,
        }
    }

    /// The time that the running interface writes each minute.
    fn alive(f: &ReadFolder, now: i64) {
        let locked = f.lock(Duration::ZERO).unwrap();
        locked
            .write(ReadFile::Alive, alive_text(now).as_bytes())
            .unwrap();
    }

    fn made(f: &ReadFolder, now: i64, name: &str, days: i64) -> Made {
        make(f, &at(now), &mut system_random, (name, ALL, days)).unwrap()
    }

    fn ask(f: &ReadFolder, key: &Made, now: i64) -> Result<(), Refusal> {
        check(f, Some(&format!("Bearer {}", key.key)), now).map(|_| ())
    }

    fn stored(f: &ReadFolder) -> String {
        fs::read_to_string(f.path(ReadFile::Keys)).unwrap()
    }

    fn lines(f: &ReadFolder) -> Vec<Line> {
        let text = f.read_log(LogFile::Keys).unwrap();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn words_of_line(line: &str) -> Result<(Ask, bool), &'static str> {
        let given: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        words(&given)
    }

    #[test]
    fn the_arguments_of_each_subcommand_are_read() {
        let make = |days| Ask::Make {
            name: "north-1.a_b".into(),
            rights: vec![Right::Status, Right::Events],
            days,
        };
        for (line, want) in [
            (
                "make --name north-1.a_b --rights events,status",
                (make(90), false),
            ),
            (
                "make --json --days 365 --rights status,events --name north-1.a_b",
                (make(365), true),
            ),
            ("list", (Ask::List, false)),
            ("list --json", (Ask::List, true)),
            ("remove 0a1b2c3d", (Ask::Remove("0a1b2c3d".into()), false)),
            ("remove --json --all", (Ask::RemoveAll, true)),
        ] {
            assert_eq!(words_of_line(line), Ok(want), "{line}");
        }
    }

    /// A refused argument is not said again: it may be a key.
    #[test]
    fn a_bad_argument_is_refused_and_not_shown() {
        let key = format!("{PREFIX}0a1b2c3d_{}", "x".repeat(43));
        let long = "a".repeat(65);
        for line in [
            "".to_string(),
            "renew".into(),
            key.clone(),
            format!("remove {key}"),
            format!("remove 0a1b2c3d {key}"),
            format!("list {key}"),
            format!("make --name {key}X --rights status"),
            format!("make --name a --rights {key}"),
            format!("make --name a --rights status --days {key}"),
            format!("make --name a --rights status {key}"),
            "make --name a".into(),
            "make --rights status".into(),
            "make --name --rights status".into(),
            "make --name a --name b --rights status".into(),
            "make --name A --rights status".into(),
            format!("make --name {long} --rights status"),
            "make --name a --rights all".into(),
            "make --name a --rights status,status".into(),
            "make --name a --rights status,".into(),
            "make --name a --rights status --days 0".into(),
            "make --name a --rights status --days 366".into(),
            "make --name a --rights status --days +9".into(),
            "make --name a --rights status --all".into(),
            "remove".into(),
            "remove --all 0a1b2c3d".into(),
            "remove --all --all".into(),
            "remove 0A1B2C3D".into(),
            "list --json --json".into(),
        ] {
            let why = words_of_line(&line).unwrap_err();
            assert!(!why.contains("0a1b2c3d") && !why.contains("xxx"), "{why}");
        }
    }

    #[test]
    fn a_made_key_is_good_until_it_is_removed_and_each_leaves_a_line() {
        let d = TestDir::new("key-made");
        let f = folder(&d);
        let one = made(&f, T, "north", 90);
        assert_eq!(one.same_name, 0);
        assert_eq!(one.ends, iso(T + 90 * DAY));
        let two = made(&f, T, "north", 1);
        assert_eq!(two.same_name, 1);
        assert_eq!((ask(&f, &one, T), ask(&f, &two, T)), (Ok(()), Ok(())));
        let gone = remove(&f, T + 60, Some(&one.id)).unwrap();
        assert_eq!(gone.removed.len(), 1);
        assert_eq!(ask(&f, &one, T), Err(Refusal::NoKey));
        assert_eq!(ask(&f, &two, T), Ok(()));
        // It is safe to repeat, and says nothing twice.
        assert!(remove(&f, T + 60, Some(&one.id))
            .unwrap()
            .removed
            .is_empty());
        let log = lines(&f);
        assert_eq!(log.len(), 3, "{log:?}");
        for line in &log {
            assert_eq!(line.name.as_deref(), Some("north"));
            assert_eq!(line.rights, words_of(ALL));
            assert_eq!(line.made, Some(iso(T)));
        }
        assert_eq!(log[0].id.as_ref(), Some(&one.id));
        assert_eq!(log[2].id.as_ref(), Some(&one.id));
        assert_eq!(log[2].ends.as_ref(), Some(&one.ends));
        assert_eq!(log[2].removed, Some(iso(T + 60)));
        assert_eq!(log[0].removed, None);
    }

    #[test]
    fn no_id_is_given_twice_also_not_that_of_a_removed_key() {
        let d = TestDir::new("key-ids");
        let f = folder(&d);
        // Two bytes strings in turn: the first is asked for again and again.
        let mut asked = 0u8;
        let mut random = |bytes: &mut [u8]| {
            if bytes.len() == 4 {
                asked += 1;
            }
            bytes.fill(if asked < 3 { 1 } else { asked });
            Ok(())
        };
        let mut next = || {
            let of = ("a", ALL, 90);
            make(&f, &at(T), &mut random, of).unwrap().id
        };
        assert_eq!(next(), "01010101");
        remove(&f, T, Some("01010101")).unwrap();
        assert_eq!(next(), "03030303");
    }

    /// The step after a restore: every key goes, also one with a limit that
    /// this release does not know, and one in a list that it cannot read.
    #[test]
    fn remove_all_takes_out_what_it_does_not_know_and_cannot_read() {
        let d = TestDir::new("key-all");
        let f = folder(&d);
        let one = made(&f, T, "north", 90);
        let two = made(&f, T, "south", 90);
        let limited = stored(&f).replacen("\"id\"", "\"from\":\"192.0.2.7\",\"id\"", 1);
        fs::write(f.path(ReadFile::Keys), &limited).unwrap();
        assert_eq!(
            ask(&f, &one, T),
            Err(Refusal::NoKey),
            "the limit is not ignored"
        );
        assert_eq!(ask(&f, &two, T), Ok(()));
        let gone = remove(&f, T, None).unwrap();
        assert_eq!((gone.removed.len(), gone.unreadable), (2, false));
        assert!(load_all(&f).is_empty());
        assert_eq!(lines(&f).len(), 4);

        let three = made(&f, T, "east", 90);
        fs::write(f.path(ReadFile::Keys), &stored(&f)[..40]).unwrap();
        assert_eq!(ask(&f, &three, T), Err(Refusal::NoSource));
        let stop = remove(&f, T, Some(&three.id)).unwrap_err();
        assert_eq!(stop.0, exit::FAILED);
        let gone = remove(&f, T, None).unwrap();
        assert!(gone.unreadable);
        assert_eq!(gone.removed.len(), 1);
        assert_eq!(gone.removed[0].id.as_deref(), Some(&*three.id));
        assert_eq!(ask(&f, &three, T), Err(Refusal::NoKey));
        assert_eq!(lines(&f).last().unwrap().removed, Some(iso(T)));
    }

    fn load_all(f: &ReadFolder) -> Vec<Item> {
        read_keys::load(f).unwrap().unwrap().items
    }

    /// A line that a cut kept out of the log is written by the next run.
    #[test]
    fn the_line_of_a_removed_key_is_made_good() {
        let d = TestDir::new("key-line");
        let f = folder(&d);
        let one = made(&f, T, "north", 90);
        let log = f.log_dir().join(LogFile::Keys.name());
        let before = fs::read_to_string(&log).unwrap();
        remove(&f, T, Some(&one.id)).unwrap();
        fs::write(&log, format!("{before}{{\"id\":\"")).unwrap();
        assert!(remove(&f, T + 5, Some(&one.id)).unwrap().removed.is_empty());
        let text = f.read_log(LogFile::Keys).unwrap();
        assert!(text.ends_with(&format!("\"removed\":\"{}\"}}\n", iso(T + 5))));
        assert_eq!(text.lines().count(), 3);
    }

    /// A key must stop working though its line cannot be written, and no key
    /// is made that would have none.
    #[test]
    fn a_log_that_cannot_be_written_stops_make_and_not_remove() {
        let d = TestDir::new("key-nolog");
        let f = folder(&d);
        let one = made(&f, T, "north", 90);
        fs::remove_file(f.log_dir().join(LogFile::Keys.name())).unwrap();
        fs::create_dir(f.log_dir().join(LogFile::Keys.name())).unwrap();
        let stop = make(&f, &at(T), &mut system_random, ("a", ALL, 1));
        assert_eq!(stop.map(|m| m.id).unwrap_err().0, exit::FAILED);
        assert_eq!(load_all(&f).len(), 1);
        let Stop(rc, why) = remove(&f, T, Some(&one.id)).unwrap_err();
        assert_eq!(rc, exit::FAILED);
        assert!(why.starts_with("the keys are taken out"), "{why}");
        assert!(load_all(&f).is_empty());
        assert!(ask(&f, &one, T).is_err());
    }

    #[test]
    fn an_ended_key_that_a_command_saw_stays_ended_when_the_clock_is_set_back() {
        for seen_by in ["list", "make", "health"] {
            let d = TestDir::new("key-back");
            let f = folder(&d);
            let one = made(&f, T, "north", 1);
            let later = T + DAY + 5;
            alive(&f, later);
            match seen_by {
                "list" => drop(list(&f, &at(later)).unwrap()),
                "make" => drop(made(&f, later, "south", 1)),
                _ => assert_eq!(settle(&f, &at(later)).unwrap(), Settled::default()),
            }
            assert_eq!(
                ask(&f, &one, T),
                Err(Refusal::Ended {
                    id: one.id.clone(),
                    ends: T + DAY
                }),
                "{seen_by}"
            );
            let shown = list(&f, &at(T)).unwrap();
            assert_eq!(shown.keys[0].state, "ended");
        }
    }

    /// A key that has ended, one that has not, and the time of now.
    fn one_ended(f: &ReadFolder) -> (Made, Made, i64) {
        let (ended, other) = (made(f, T, "north", 1), made(f, T, "south", 90));
        let now = T + DAY + 5;
        alive(f, now);
        (ended, other, now)
    }

    /// The harm: one key ends while the disk is full, and the port is shut for
    /// every reader until a person comes. A key that was taken out and is in the
    /// list again opens, so there the port must be shut.
    #[test]
    fn an_end_that_cannot_be_written_down_shuts_out_no_other_key() {
        use std::os::unix::fs::PermissionsExt;
        if rustix::process::geteuid().is_root() {
            eprintln!("SKIPPED: root can write in every folder");
            return;
        }
        let d = TestDir::new("key-end-full");
        let (f, home) = (folder(&d), Home::new(d.path()));
        let (ended, other, now) = one_ended(&f);
        let mode = |m| fs::set_permissions(f.dir(), fs::Permissions::from_mode(m)).unwrap();
        mode(0o500);
        let trust = settle_at(&home, &at(now)).0;
        assert!(!stored(&f).contains("\"ended\""), "it was written down");
        assert_eq!(trust, Trust::Good);
        assert_eq!(ask(&f, &ended, now).unwrap_err().kind(), "key-ended");
        assert_eq!(ask(&f, &other, now), Ok(()));

        mode(0o700);
        plant_old_list(d.path());
        mode(0o500);
        let trust = settle_at(&home, &at(now)).0;
        mode(0o700);
        assert_eq!(trust, Trust::Lost);
        assert_eq!(settle_at(&home, &at(now)).0, Trust::Good);

        // The list has not learned of a key taken out, and would not miss its
        // line in the log.
        let old = stored(&f);
        let gone = made(&f, now, "east", 90);
        remove(&f, now, Some(&gone.id)).unwrap();
        fs::write(f.path(ReadFile::Keys), old).unwrap();
        mode(0o500);
        let trust = settle_at(&home, &at(now)).0;
        mode(0o700);
        assert_eq!(trust, Trust::Lost);
    }

    /// The harm: one key ends while a command hangs, and the port is shut for
    /// every reader. The end is written down once the lock is free.
    #[test]
    fn an_end_under_a_lock_that_is_held_shuts_out_no_other_key() {
        let d = TestDir::new("key-end-held");
        let (f, home) = (folder(&d), Home::new(d.path()));
        let (ended, other, now) = one_ended(&f);
        let held = f.lock(Duration::ZERO).unwrap();
        assert_eq!(settle_at(&home, &at(now)).0, Trust::Good);
        assert!(!stored(&f).contains("\"ended\""), "it was written down");
        assert_eq!(ask(&f, &ended, now).unwrap_err().kind(), "key-ended");
        assert_eq!(ask(&f, &other, now), Ok(()));
        drop(held);
        assert_eq!(settle_at(&home, &at(now)).0, Trust::Good);
        assert!(stored(&f).contains("\"ended\""));
    }

    /// The harm: a command that hangs for a while shuts the port until a person
    /// comes, or it stays open beside an end that hides what else is not settled.
    #[test]
    fn all_but_an_end_keeps_the_port_shut_while_the_lock_is_held() {
        let owe = |f: &ReadFolder| {
            let mut store = read_keys::load(f).unwrap().unwrap();
            store.owed.insert("0a1b2c3d".to_string());
            read_keys::save(&locked(f).unwrap(), &mut store).unwrap();
        };
        let old_list = |f: &ReadFolder| plant_old_list(f.dir().parent().unwrap());
        let others: [&dyn Fn(&ReadFolder); 2] = [&owe, &old_list];
        for other in others {
            let d = TestDir::new("key-held");
            let (f, home) = (folder(&d), Home::new(d.path()));
            let (_, _, now) = one_ended(&f);
            other(&f);
            let held = f.lock(Duration::ZERO).unwrap();
            assert_eq!(settle_at(&home, &at(now)).0, Trust::Held);
            drop(held);
            assert_eq!(settle_at(&home, &at(now)).0, Trust::Good);
        }
    }

    /// Two years ahead no key ends for good and none is taken out: neither
    /// while the system calls its clock wrong, nor while it calls it right and
    /// the time that was written last does not fit.
    #[test]
    fn with_a_clock_two_years_ahead_no_key_is_put_down_as_ended_or_taken_out() {
        let ahead = T + 730 * DAY;
        for (synchronised, written) in [(false, ahead), (true, T), (false, T)] {
            let d = TestDir::new("key-ahead");
            let f = folder(&d);
            let keys = [made(&f, T, "north", 90), made(&f, T, "south", 365)];
            alive(&f, written);
            let clock = Clock {
                now: ahead,
                synchronised: &|| synchronised,
            };
            let shown = list(&f, &clock).unwrap();
            assert!(shown.keys.iter().all(|k| k.state == "ended"));
            settle(&f, &clock).unwrap();
            make(&f, &clock, &mut system_random, ("east", ALL, 1)).unwrap();
            assert_eq!(load_all(&f).len(), 3);
            assert!(!stored(&f).contains("\"ended\""));
            for key in &keys {
                assert_eq!(ask(&f, key, ahead).unwrap_err().kind(), "key-ended");
                assert_eq!(ask(&f, key, T + DAY), Ok(()), "the clock is right again");
            }
        }
    }

    /// Renewals never fill the list: a key goes a month after its end.
    #[test]
    fn make_takes_out_keys_a_month_after_their_end_and_stops_at_64() {
        let d = TestDir::new("key-full");
        let f = folder(&d);
        for _ in 0..MOST {
            made(&f, T, "north", 1);
        }
        let full = |now| {
            alive(&f, now);
            make(&f, &at(now), &mut system_random, ("south", ALL, 1)).map(|m| m.same_name)
        };
        assert_eq!(full(T).unwrap_err().0, exit::FAILED);
        assert_eq!(full(T + 31 * DAY).unwrap_err().0, exit::FAILED);
        assert_eq!(load_all(&f).len(), MOST);
        assert_eq!(full(T + 31 * DAY + 1), Ok(0));
        assert_eq!(load_all(&f).len(), 1);
        let removed = lines(&f).iter().filter(|l| l.removed.is_some()).count();
        assert_eq!(removed, MOST);
    }

    #[test]
    fn the_first_key_writes_the_time_and_no_later_one_does() {
        let d = TestDir::new("key-alive");
        let f = folder(&d);
        made(&f, T, "north", 1);
        assert_eq!(f.written(), Written::At(T));
        fs::remove_file(f.path(ReadFile::Alive)).unwrap();
        made(&f, T, "north", 1);
        assert!(!f.path(ReadFile::Alive).exists());
    }

    #[test]
    fn a_lock_that_is_held_is_75_and_nothing_is_written() {
        let d = TestDir::new("key-busy");
        let f = folder(&d);
        let _held = f.lock(Duration::ZERO).unwrap();
        // The command waits its ten seconds.
        let Stop(rc, _) = remove(&f, T, None).unwrap_err();
        assert_eq!(rc, 75);
        assert!(!f.path(ReadFile::Keys).exists());
    }

    /// The samples of api/ are what the commands print, with the dummy key of
    /// the sample in the place of a real one.
    #[test]
    fn the_samples_are_what_is_printed() {
        let sample =
            |text: &'static str| -> serde_json::Value { serde_json::from_str(text).unwrap() };
        let d = TestDir::new("key-samples");
        let f = folder(&d);
        let empty = serde_json::to_value(list(&f, &at(T)).unwrap()).unwrap();
        assert_eq!(
            empty,
            sample(include_str!("../../../api/read-key-list.empty.json"))
        );

        let want = sample(include_str!("../../../api/read-key-make.sample.json"));
        let mut bytes = |b: &mut [u8]| {
            b.copy_from_slice(&[0x0a, 0x1b, 0x2c, 0x3d].repeat(8)[..b.len()]);
            Ok(())
        };
        let rights = [Right::Status, Right::Events];
        let of = ("industry-1", &rights[..], 90);
        let mut have = serde_json::to_value(make(&f, &at(T), &mut bytes, of).unwrap()).unwrap();
        let (key, dummy) = (have["key"].take(), want["key"].as_str().unwrap());
        let key = key.as_str().unwrap();
        assert_eq!(key.len(), dummy.len());
        assert_eq!(key[..16], dummy[..16]);
        assert!(dummy.contains("NOT-A-KEY"), "{dummy}");
        have["key"] = want["key"].clone();
        assert_eq!(have, want);

        // An ended key, and one of a later release.
        let mut bytes = |b: &mut [u8]| {
            b.fill(0x4e);
            Ok(())
        };
        make(
            &f,
            &at(T - 100 * DAY),
            &mut bytes,
            ("dashboard", &[Right::Status], 90),
        )
        .unwrap();
        let mut bytes = |b: &mut [u8]| {
            b.fill(0x5f);
            Ok(())
        };
        make(&f, &at(T), &mut bytes, ("industry-1", ALL, 90)).unwrap();
        let text = stored(&f);
        let (front, last) = text.rsplit_once("\"logs\"").unwrap();
        fs::write(f.path(ReadFile::Keys), format!("{front}\"tickets\"{last}")).unwrap();
        let full = serde_json::to_value(list(&f, &at(T)).unwrap()).unwrap();
        assert_eq!(
            full,
            sample(include_str!("../../../api/read-key-list.sample.json"))
        );

        let print = |r: Removed| serde_json::to_value(r).unwrap();
        assert_eq!(
            print(remove(&f, T, Some("0a1b2c3d")).unwrap()),
            sample(include_str!("../../../api/read-key-remove.sample.json"))
        );
        assert_eq!(
            print(remove(&f, T, Some("0a1b2c3d")).unwrap()),
            sample(include_str!("../../../api/read-key-remove.empty.json"))
        );
        fs::write(f.path(ReadFile::Keys), "{").unwrap();
        assert_eq!(
            print(remove(&f, T, None).unwrap()),
            sample(include_str!("../../../api/read-key-remove.unreadable.json"))
        );
    }
}
