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
//! line of a new key is written before the key is, so none is without one.
//!
//! Exit: 0 done; 1 a file could not be read or written; 64 a bad argument; 75
//! another command held the lock too long; 78 no home is named.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read};

use serde::{Deserialize, Serialize};
use tehas_core::clock;
use tehas_core::exit;
use tehas_core::home::Home;
use tehas_core::read_folder::{
    LockError, Locked, LogFile, LogLine, ReadFolder, Standing, LOCK_WAIT,
};
use tehas_core::read_keys::{self, is_id, is_name, Item, Key, Label, Right, Unreadable, MOST};
use tehas_core::time::{self, iso};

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

/// A line of the kept log: a key as it was made, and again with `removed` when
/// it was taken out. A key that is not known whole has what can be said of it.
#[derive(Debug, Serialize, Deserialize)]
struct Line {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rights: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    made: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ends: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed: Option<String>,
}

impl LogLine for Line {
    const FILE: LogFile = LogFile::Keys;
}

impl Line {
    fn of(item: &Item) -> Line {
        let Label { id, name } = item.label().clone();
        let key = item.key();
        Line {
            id,
            name,
            rights: key.map_or(vec![], |k| words_of(&k.rights)),
            made: key.map(|k| iso(k.made)),
            ends: key.map(|k| iso(k.ends)),
            removed: None,
        }
    }

    fn removed(self, now: i64) -> Line {
        Line {
            removed: Some(iso(now)),
            ..self
        }
    }

    fn label(&self) -> Label {
        Label {
            id: self.id.clone().filter(|id| is_id(id)),
            name: self.name.clone().filter(|n| is_name(n)),
        }
    }
}

fn words_of(rights: &[Right]) -> Vec<String> {
    rights.iter().map(|r| r.word().to_string()).collect()
}

/// What the kept log knows of each id: the last line of it. A line that a cut
/// left half is passed over.
fn logged(folder: &ReadFolder) -> Result<BTreeMap<String, Line>, Stop> {
    let text = folder
        .read_log(LogFile::Keys)
        .map_err(|_| Stop(exit::FAILED, format!("{} cannot be read", at_log(folder))))?;
    Ok(text
        .lines()
        .filter_map(|l| serde_json::from_str::<Line>(l).ok())
        .filter_map(|l| Some((l.id.clone()?, l)))
        .collect())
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

fn unwritten(what: &str, e: &io::Error) -> Stop {
    Stop(exit::FAILED, format!("{what} could not be written: {e}"))
}

fn locked(folder: &ReadFolder) -> Result<Locked<'_>, Stop> {
    folder.lock(LOCK_WAIT).map_err(|e| match e {
        LockError::Busy => Stop(
            exit::read::BUSY,
            "another command holds the lock of the folder; nothing was written, try again".into(),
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
    let mut items = read_keys::load(folder)
        .map_err(|Unreadable| unreadable(folder))?
        .unwrap_or_default();
    let log = logged(folder)?;
    let now = clock.now;
    // An ended key is put down as ended, and taken out a month later, by a
    // clock that can be trusted alone.
    let mut gone = Vec::new();
    if items.iter().filter_map(Item::key).any(|k| k.has_ended(now)) && clock.is_sound(folder) {
        read_keys::note_ended(&mut items, now).map_err(|e| unwritten("the list of keys", &e))?;
        let old = |k: &Key| now - k.ends > KEPT_ENDED * DAY;
        gone = items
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
        if !taken && !log.contains_key(&id) {
            break made;
        }
    };
    locked
        .first_alive(now)
        .map_err(|e| unwritten("the time", &e))?;
    let line = Line::of(&item);
    locked
        .append_log(&[Line::of(&item)])
        .map_err(|e| unwritten(&at_log(folder), &e))?;
    items.push(item);
    if let Err(e) = read_keys::save(&locked, &items) {
        let _ = locked.append_log(&[line.removed(now)]);
        return Err(unwritten(&at_keys(folder), &e));
    }
    // The new key stands. Without these lines the old ones are still in the
    // log as made, with their end.
    if let Err(e) = locked.append_log(&gone) {
        eprintln!(
            "tehas read-key: {}: the keys taken out for their age have no line: {e}",
            at_log(folder)
        );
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
    keys: Vec<Shown>,
}

fn list(folder: &ReadFolder, clock: &Clock) -> Result<Listed, Stop> {
    // A list is worth having when a key cannot be put down as ended.
    if let Err(Stop(_, why)) = settle(folder, clock) {
        eprintln!("tehas read-key: a key that has ended is not written down as ended: {why}");
    }
    let items = read_keys::load(folder)
        .map_err(|Unreadable| unreadable(folder))?
        .unwrap_or_default();
    let shown = |item: &Item| {
        let line = Line::of(item);
        Shown {
            state: match item.key() {
                None => "unknown",
                Some(k) if k.has_ended(clock.now) => "ended",
                Some(_) => "good",
            },
            id: line.id,
            name: line.name,
            rights: line.rights,
            made: line.made,
            ends: line.ends,
        }
    };
    Ok(Listed {
        api: 1,
        keys: items.iter().map(shown).collect(),
    })
}

/// Write down as ended each key that has ended, when the clock can be trusted.
/// It writes nothing and takes no lock when there is none.
fn settle(folder: &ReadFolder, clock: &Clock) -> Result<(), Stop> {
    let due = |items: &[Item]| {
        let mut keys = items.iter().filter_map(Item::key);
        keys.any(|k| !k.ended && k.has_ended(clock.now))
    };
    match read_keys::load(folder) {
        Ok(Some(items)) if due(&items) => {}
        _ => return Ok(()),
    }
    if !clock.is_sound(folder) {
        return Ok(());
    }
    let locked = locked(folder)?;
    let Ok(Some(mut items)) = read_keys::load(folder) else {
        return Ok(());
    };
    let failed = |e| unwritten(&at_keys(folder), &e);
    if read_keys::note_ended(&mut items, clock.now).map_err(failed)? {
        read_keys::save(&locked, &items).map_err(failed)?;
    }
    Ok(())
}

/// The health run's part: a key that it finds ended is written down as ended.
/// It says a line when that fails, and stops nothing.
pub fn settle_here(home: &Home) {
    let clock = Clock {
        now: time::now(),
        synchronised: &clock::synchronised,
    };
    if let Err(Stop(_, why)) = settle(&ReadFolder::of(home), &clock) {
        eprintln!(
            "WARN: a key of the read interface that has ended is not written down as ended: {why}"
        );
    }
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

/// Take out the key `id`, or every key. The list is written first and the log
/// after it: a key that is lost must stop working, whatever becomes of its
/// line. A line that is missing after a cut is written by the next run.
fn remove(folder: &ReadFolder, now: i64, id: Option<&str>) -> Result<Removed, Stop> {
    let locked = locked(folder)?;
    let (items, unreadable_list) = match read_keys::load(folder) {
        Ok(items) => (items, false),
        Err(Unreadable) if id.is_none() => (None, true),
        Err(Unreadable) => return Err(unreadable(folder)),
    };
    let goes = |i: &Item| id.is_none() || i.label().id.as_deref() == id;
    let (out, stay): (Vec<Item>, Vec<Item>) = items.unwrap_or_default().into_iter().partition(goes);
    if !out.is_empty() || unreadable_list {
        read_keys::save(&locked, &stay).map_err(|e| unwritten(&at_keys(folder), &e))?;
    }
    let done = "the keys are taken out, but their lines are not in the log; run the command again";
    let after = |Stop(rc, why)| Stop(rc, format!("{done}: {why}"));
    let mut lines: Vec<Line> = out.iter().map(|i| Line::of(i).removed(now)).collect();
    // What the log still has as made and the list has no more: the keys of a
    // list that could not be read, and those whose line was cut off.
    let known: Vec<Option<String>> = lines.iter().map(|l| l.id.clone()).collect();
    let log = logged(folder).map_err(after)?;
    let was_known = id.is_some_and(|id| log.contains_key(id));
    let owed = log.into_values().filter(|l| {
        l.removed.is_none()
            && !known.contains(&l.id)
            && !stay.iter().any(|i| i.label().id == l.id)
            && (id.is_none() || l.id.as_deref() == id)
    });
    let owed: Vec<Line> = owed.map(|l| l.removed(now)).collect();
    let mut removed: Vec<Label> = out.iter().map(|i| i.label().clone()).collect();
    if unreadable_list {
        removed = owed.iter().map(Line::label).collect();
    }
    lines.extend(owed);
    locked
        .append_log(&lines)
        .map_err(|e| after(unwritten(&at_log(folder), &e)))?;
    Ok(Removed {
        api: 1,
        removed,
        unreadable: unreadable_list,
        known: was_known,
    })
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

/// Do what is asked and print it: the answer on standard output, and with
/// `--json` a person's words on standard error.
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
                eprintln!("tehas read-key: {had}; this key is not shown again");
            }
        }
        Ask::List => {
            let listed = list(folder, clock)?;
            if json {
                return print(&listed);
            }
            if listed.keys.is_empty() {
                return say("no keys");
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
                        "none was ever made here by that id"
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
                eprintln!("tehas read-key: {said}");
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
            eprintln!("tehas read-key: {why}\n{USAGE}");
            return exit::USAGE;
        }
    };
    let Some(home) = Home::of_host() else {
        eprintln!("tehas read-key: neither TEHAS_HOME nor HOME is set");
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
                eprintln!("tehas read-key: {why}");
            }
            rc
        }
    }
}

#[cfg(test)]
mod tests {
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
        read_keys::load(f).unwrap().unwrap()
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
        let before = stored(&f);
        let stop = make(&f, &at(T), &mut system_random, ("a", ALL, 1));
        assert_eq!(stop.map(|m| m.id).unwrap_err().0, exit::FAILED);
        assert_eq!(stored(&f), before);
        let Stop(rc, why) = remove(&f, T, Some(&one.id)).unwrap_err();
        assert_eq!(rc, exit::FAILED);
        assert!(why.starts_with("the keys are taken out"), "{why}");
        assert_eq!(ask(&f, &one, T), Err(Refusal::NoKey));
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
                _ => settle(&f, &at(later)).unwrap(),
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
