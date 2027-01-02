//! What the kept log `read-log/keys.log` says of the keys: a line for each key
//! made, written before the key is in the list, and one for each taken out,
//! written before it leaves the list. So the log tells an old list from this
//! home's own:
//!
//! - a key that a line calls taken out is never good again;
//! - a key of the list with no line of its making says that the log has lost
//!   lines. So does a line that does not read, and so does an id that the list
//!   knows as taken out and the log does not. What else is lost is not known,
//!   so no key of the list can be trusted.
//!
//! A home whose first key is being made has a log and no list yet, or neither.
//! The log is judged only against a list that holds keys, so a new home is
//! never shut. A list that was shut stays so when its last key goes, until the
//! log is whole or a person has run `remove --all`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use tehas_core::file::ReadError;
use tehas_core::read_folder::{LogFile, LogLine, ReadFolder};
use tehas_core::read_keys::{is_id, is_name, Item, Label, Right, Store};
use tehas_core::time::{from_iso, iso};

/// A line of the kept log: a key as it was made, and again with `removed` when
/// it was taken out. A key that is not known whole has what can be said of it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Line {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rights: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed: Option<String>,
    /// Of no key: when the list was seen to hold none. Damage before this line
    /// says nothing of the keys made after it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
}

impl LogLine for Line {
    const FILE: LogFile = LogFile::Keys;
}

impl Line {
    pub fn of(item: &Item) -> Line {
        let Label { id, name } = item.label().clone();
        let key = item.key();
        Line {
            id,
            name,
            rights: key.map_or(vec![], |k| words_of(&k.rights)),
            made: key.map(|k| iso(k.made)),
            ends: key.map(|k| iso(k.ends)),
            ..Line::default()
        }
    }

    pub fn removed(self, now: i64) -> Line {
        Line {
            removed: Some(iso(now)),
            ..self
        }
    }

    pub fn empty(now: i64) -> Line {
        Line {
            empty: Some(iso(now)),
            ..Line::default()
        }
    }

    pub fn label(&self) -> Label {
        Label {
            id: self.id.clone().filter(|id| is_id(id)),
            name: self.name.clone().filter(|n| is_name(n)),
        }
    }
}

pub(super) fn words_of(rights: &[Right]) -> Vec<String> {
    rights.iter().map(|r| r.word().to_string()).collect()
}

/// The log, read whole.
#[derive(Debug, Default)]
pub(super) struct Log {
    /// The last line of each id.
    last: BTreeMap<String, Line>,
    /// Each id that a line calls taken out.
    removed: BTreeSet<String>,
    /// Each id made since the list was last written down as empty.
    made: BTreeSet<String>,
    /// Whether a line since then does not read.
    torn: bool,
}

impl Log {
    /// An empty one when there is no file.
    pub fn read(folder: &ReadFolder) -> Result<Log, ReadError> {
        folder.read_log(LogFile::Keys).map(|text| Log::of(&text))
    }

    fn of(text: &str) -> Log {
        let mut log = Log::default();
        for line in text.lines() {
            match serde_json::from_str(line) {
                Ok(line) => log.add(line),
                Err(_) => log.torn = true,
            }
        }
        log
    }

    /// Take in a line that is on the disk.
    pub fn add(&mut self, line: Line) {
        if line.empty.is_some() {
            self.torn = false;
            self.made.clear();
        }
        let Some(id) = line.id.clone() else { return };
        if !is_id(&id) {
            self.torn = true;
            return;
        }
        if line.removed.is_some() {
            self.removed.insert(id.clone());
        } else {
            self.made.insert(id.clone());
        }
        self.last.insert(id, line);
    }

    /// The line that the key `id` was taken out, with what is known of it.
    pub fn removal(&self, id: &str, now: i64) -> Line {
        let bare = || Line {
            id: Some(id.to_string()),
            ..Line::default()
        };
        let known = self.last.get(id).cloned();
        known.unwrap_or_else(bare).removed(now)
    }

    /// The ids that `store` has as taken out and no line of this does.
    pub fn lacks<'a>(&'a self, store: &'a Store) -> impl Iterator<Item = &'a String> {
        let ids = store.removed.union(&store.owed);
        ids.filter(|id| !self.removed.contains(*id))
    }

    /// Put down in `store` each key that this calls taken out.
    pub fn teach(&self, store: &mut Store) {
        store.removed.extend(self.removed.iter().cloned());
        store.owed.retain(|id| !self.removed.contains(id));
    }

    pub fn knows(&self, id: &str) -> bool {
        self.last.contains_key(id)
    }

    /// Whether a line of it does not read.
    pub fn is_torn(&self) -> bool {
        self.torn
    }

    /// Whether it has lost a line that `store` or the log itself still shows.
    pub fn is_short(&self, store: &Store) -> bool {
        self.torn || !store.removed.is_subset(&self.removed)
    }

    /// Each id taken out, with the time in Unix seconds.
    pub fn left(&self) -> impl Iterator<Item = (&String, i64)> {
        let time = |line: &Line| line.removed.as_deref().and_then(from_iso);
        let of = self.last.iter();
        of.filter_map(move |(id, line)| Some((id, time(line)?)))
    }

    pub fn is_removed(&self, item: &Item) -> bool {
        let id = item.label().id.as_deref();
        id.is_some_and(|id| self.removed.contains(id))
    }

    /// The line of each key that no line calls taken out.
    pub fn standing(&self) -> impl Iterator<Item = &Line> {
        let mut lines = self.last.iter();
        std::iter::from_fn(move || lines.find(|(id, _)| !self.removed.contains(*id)))
            .map(|(_, line)| line)
    }

    /// The id of each key that no line calls taken out and `store` does not
    /// hold: a list that has it would open it. One whose line `store` owes is
    /// left out, as the next look writes that, and so is one made before the
    /// list was written down as empty, for which this vouches no more.
    pub fn unlisted(&self, store: &Store) -> Vec<&str> {
        let listed: BTreeSet<&str> = store
            .items
            .iter()
            .filter_map(|i| i.label().id.as_deref())
            .collect();
        let ids = self.made.difference(&self.removed);
        ids.filter(|id| !store.owed.contains(*id))
            .map(String::as_str)
            .filter(|id| !listed.contains(id))
            .collect()
    }

    fn vouches_for(&self, item: &Item) -> bool {
        // An entry that shows no id is not known whole, so it opens nothing.
        let id = item.label().id.as_deref();
        id.is_none_or(|id| self.made.contains(id))
    }
}

/// Whether no key of `store` is good: `log` cannot be read, which is None, or
/// there are keys that it does not call taken out and cannot vouch for. With no
/// such key a list that is shut stays so until the log is whole.
pub(super) fn shuts(store: &Store, log: Option<&Log>) -> bool {
    let Some(log) = log else { return true };
    let mut kept = store.items.iter().filter(|i| !log.is_removed(i)).peekable();
    let is_asked = store.closed || kept.peek().is_some();
    (is_asked && log.is_short(store)) || !kept.all(|i| log.vouches_for(i))
}

/// What [`compare`] changed in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Compared {
    /// How many keys were in the list again that the log calls taken out.
    pub put_back: usize,
    /// Whether the list is closed now and was open, or the other way round, or
    /// has learned of a key taken out.
    turned: bool,
}

impl Compared {
    pub fn is_changed(self) -> bool {
        self.put_back > 0 || self.turned
    }
}

/// Hold the list against the log: a key that was taken out goes again, and the
/// list is closed or open as [`shuts`] has it. What the list knows of keys taken
/// out grows with the log and never shrinks with it.
pub(super) fn compare(store: &mut Store, log: Option<&Log>) -> Compared {
    let was = (store.closed, store.removed.len(), store.owed.len());
    store.closed = shuts(store, log);
    let count = store.items.len();
    if let Some(log) = log {
        store.items.retain(|i| !log.is_removed(i));
        log.teach(store);
    }
    Compared {
        put_back: count - store.items.len(),
        turned: was != (store.closed, store.removed.len(), store.owed.len()),
    }
}
