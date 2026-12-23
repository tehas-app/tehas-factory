//! The snapshot behind `tehas top`: one JSON object from what the factory
//! already writes under live/, the user's tehas-* units, and two readings of
//! the host, see src/top.rs.
//!
//! The readings are those of `console top reading`, either of them empty. The
//! host section is computed when both are there. No GitHub
//! call, no Docker call, no settings, and nothing is written. A section whose
//! source is missing, unreadable or older than <max age> seconds is null; the
//! others are there all the same. Every string is cleaned of control
//! characters, here and when the frame reads it.
//!
//! The three live files are written by tehas itself: health.json by the health
//! check of the ops crate, status.json by the dispatcher's poll, and
//! running.json by the store's live writer. The snapshot reads them into its
//! own rows, and a key the file does not write reads as JSON null. A value the
//! answer echoes keeps the text the file wrote, cleaned of control characters
//! as the whole-document cleaner did, so the operator of a sick factory still
//! sees what the file holds. The answer structs print their fields in the
//! order the JSON map of the old code sorted its keys, so the bytes a person
//! diffs keep.

use crate::top;
use serde::de::{DeserializeOwned, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;
use tehas_core::queue_lists::{AWAITING, QUEUED, RUNNING, STOPPED};
use tehas_core::time;

// Where the two raw parts go, for the text to fill in.
const HOST: &str = "\"\\u0001host\"";
const READING: &str = "\"\\u0001reading\"";

/// A JSON value read from a file, kept as the JSON text it came in with, with
/// the control characters out of every string in it and tab kept. The answer
/// echoes these whole: they are what the file wrote, and the snapshot is how
/// an operator reads a file the factory itself is failing to write well.
#[derive(Debug, Clone, PartialEq)]
struct Clean(String);

impl Clean {
    fn text(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Clean {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Walk;

        impl<'a> Visitor<'a> for Walk {
            type Value = Clean;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON value")
            }

            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Clean, E> {
                Ok(Clean(v.to_string()))
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Clean, E> {
                Ok(Clean(v.to_string()))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Clean, E> {
                Ok(Clean(v.to_string()))
            }

            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Clean, E> {
                Ok(Clean(
                    serde_json::Number::from_f64(v)
                        .map_or_else(|| "null".to_string(), |n| n.to_string()),
                ))
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Clean, E> {
                Ok(Clean(
                    serde_json::to_string(&kept(v)).map_err(serde::de::Error::custom)?,
                ))
            }

            fn visit_unit<E: serde::de::Error>(self) -> Result<Clean, E> {
                Ok(Clean("null".to_string()))
            }

            fn visit_seq<A: SeqAccess<'a>>(self, mut seq: A) -> Result<Clean, A::Error> {
                let mut parts = Vec::new();
                while let Some(item) = seq.next_element::<Clean>()? {
                    parts.push(item.0);
                }
                Ok(Clean(format!("[{}]", parts.join(","))))
            }

            fn visit_map<A: MapAccess<'a>>(self, mut map: A) -> Result<Clean, A::Error> {
                // A map keeps its keys sorted, as the parsed document printed
                // them: a duplicate key keeps the last value, as a map does.
                let mut fields: BTreeMap<String, String> = BTreeMap::new();
                while let Some((key, value)) = map.next_entry::<String, Clean>()? {
                    fields.insert(key, value.0);
                }
                let parts: Result<Vec<String>, serde_json::Error> = fields
                    .into_iter()
                    .map(|(key, value)| Ok(format!("{}:{}", serde_json::to_string(&key)?, value)))
                    .collect();
                Ok(Clean(format!(
                    "{{{}}}",
                    parts.map_err(serde::de::Error::custom)?.join(",")
                )))
            }
        }

        d.deserialize_any(Walk)
    }
}

/// The members of a JSON object, each kept as its cleaned text. What is no
/// object reads as none: the caller answers with null for a missing member,
/// as the old reader did for a key of a value that held none.
#[derive(Debug, Clone, PartialEq)]
struct Members(BTreeMap<String, String>);

impl<'de> Deserialize<'de> for Members {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Walk;

        impl<'a> Visitor<'a> for Walk {
            type Value = Members;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'a>>(self, mut map: A) -> Result<Members, A::Error> {
                let mut fields = BTreeMap::new();
                while let Some((key, Clean(text))) = map.next_entry::<String, Clean>()? {
                    fields.insert(key, text);
                }
                Ok(Members(fields))
            }
        }

        d.deserialize_any(Walk)
    }
}

impl Members {
    /// The member as an echo: the echo of null for a key the map does not hold.
    fn echo(&self, key: &str) -> Echo {
        Echo::of(
            self.0
                .get(key)
                .cloned()
                .unwrap_or_else(|| "null".to_string()),
        )
    }

    /// The member as a key the file wrote: none for a key it does not hold,
    /// the echo even of a null for one it does.
    fn maybe(&self, key: &str) -> Maybe {
        self.0
            .get(key)
            .cloned()
            .map(|t| Maybe(Some(Echo::of(t))))
            .unwrap_or_default()
    }
}

/// The echo of a value from a file, whole. A file with no such key gives the
/// echo of null, as the old reader gave null for a key it did not find.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Echo(Clean);

impl Default for Echo {
    fn default() -> Echo {
        Echo(Clean("null".to_string()))
    }
}

impl Serialize for Echo {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // The text came from this file's own printer, so it is JSON.
        match serde_json::from_str::<Value>(&self.0 .0) {
            Ok(v) => v.serialize(s),
            Err(e) => Err(serde::ser::Error::custom(e)),
        }
    }
}

impl Echo {
    fn of(text: String) -> Echo {
        Echo(Clean(text))
    }

    /// The text, when the value is a JSON string.
    fn text(&self) -> Option<String> {
        match serde_json::from_str::<Value>(self.0.text()) {
            Ok(Value::String(s)) => Some(s),
            _ => None,
        }
    }

    /// The number, when the value is a JSON number, as `as_f64` reads one.
    fn number(&self) -> Option<f64> {
        serde_json::from_str::<Value>(self.0.text())
            .ok()
            .and_then(|v| v.as_f64())
    }

    /// The value as words: the content of a string, and the value printed for
    /// anything else, as the old reader stringified it.
    fn as_text(&self) -> String {
        match serde_json::from_str::<Value>(self.0.text()) {
            Ok(Value::String(s)) => s,
            Ok(v) => v.to_string(),
            Err(_) => "null".to_string(),
        }
    }

    /// Whether the value is the object a file or a row is.
    fn is_object(&self) -> bool {
        serde_json::from_str::<Members>(self.0.text()).is_ok()
    }

    fn is_null(&self) -> bool {
        self.0.text() == "null"
    }

    fn is_false(&self) -> bool {
        self.0.text() == "false"
    }

    fn is_true(&self) -> bool {
        self.0.text() == "true"
    }

    /// The member of an object by key: the echo of null for anything else,
    /// as the old reader of a key of a non-object was null.
    fn member(&self, key: &str) -> Echo {
        serde_json::from_str::<Members>(self.0.text())
            .ok()
            .and_then(|m| m.0.get(key).cloned())
            .map(Echo::of)
            .unwrap_or_default()
    }

    /// The members of an array: none for a value that is no array.
    fn members(&self) -> Vec<Echo> {
        serde_json::from_str::<Vec<Clean>>(self.0.text())
            .unwrap_or_default()
            .into_iter()
            .map(Echo)
            .collect()
    }

    /// The row the value is: an object read into one, and any other value
    /// the empty row, whose fields are all null and whose running is false,
    /// as the old reader of them was.
    fn row(&self) -> Row {
        serde_json::from_str::<Row>(self.0.text()).unwrap_or_default()
    }
}

/// Every string with the characters below 0x20 and from 0x7f to 0x9f taken
/// out, tab kept.
fn kept(s: &str) -> String {
    s.chars()
        .filter(|c| matches!(*c as u32, 32..=126 | 9) || *c as u32 >= 160)
        .collect()
}

/// A JSON file read through the cleaning above, into the type that reads it.
fn read_clean<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&sanitized(&fs::read(path).ok()?)).ok()
}

/// The bytes of a file with the control characters a terminal could act on
/// taken out: tab and newline stay, and a C1 control goes only where it is
/// its own UTF-8 character (0xc2 0x80..0x9f).
fn sanitized(bytes: &[u8]) -> String {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0xc2 && bytes.get(i + 1).is_some_and(|n| (0x80..=0x9f).contains(n)) {
            i += 2;
            continue;
        }
        if !(b <= 0x08 || (0x0b..=0x1f).contains(&b) || b == 0x7f) {
            out.push(b);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// health.json: the four keys the snapshot answers from, and nothing else.
/// A status that is absent or no text is no health section, as it ever was.
/// The rows read through the members of a map, as the old whole-document
/// read did: the file must be one, and the last of a repeated key wins.
#[derive(Debug, Clone, Default)]
struct Health {
    status: Option<Echo>,
    time: Echo,
    output: Echo,
    checks: Echo,
}

impl<'de> Deserialize<'de> for Health {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Members::deserialize(d)?;
        Ok(Health {
            status: m.0.get("status").cloned().map(Echo::of),
            time: m.echo("time"),
            output: m.echo("output"),
            checks: m.echo("checks"),
        })
    }
}

/// The health file: what the factory line and the queue counts are read from.
fn health(path: &Path) -> Option<Health> {
    let h = read_clean::<Health>(path)?;
    h.status.as_ref().filter(|s| s.text().is_some())?;
    Some(h)
}

/// The factory section: the four keys of health.json, with the two the
/// snapshot computes. The fields stand in the order the printed map had them.
#[derive(Serialize)]
struct Factory {
    #[serde(rename = "ageSeconds")]
    age_seconds: i64,
    checks: Checks,
    output: Echo,
    stale: bool,
    status: Echo,
    time: Echo,
}

#[derive(Serialize)]
struct Checks {
    queue: Echo,
}

/// status.json read by the queue section: the time it was written, and the
/// four lists, read by the core's names.
#[derive(Serialize)]
struct Queue {
    counts: Echo,
    issues: Vec<Issue>,
    time: Echo,
}

/// One issue of a list: the number and the title as the file wrote them, and
/// the state the list stands for.
#[derive(Serialize)]
struct Issue {
    number: Echo,
    state: String,
    title: Echo,
}

/// The issues behind the counts: running first, then in line, in review and
/// stopped.
fn queue(path: &Path, counts: &Echo) -> Option<Queue> {
    let s = read_clean::<Echo>(path)?;
    if !s.is_object() {
        return None;
    }
    let mut issues = Vec::new();
    for (key, state) in [
        (RUNNING, "running"),
        (QUEUED, "in line"),
        (AWAITING, "in review"),
        (STOPPED, "stopped"),
    ] {
        for row in s.member(key).members() {
            issues.push(Issue {
                number: row.member("number"),
                state: state.to_string(),
                title: row.member("title"),
            });
        }
    }
    Some(Queue {
        counts: counts.clone(),
        issues,
        time: s.member("generatedAt"),
    })
}

/// A key of a file: nothing when the file did not write it, and the value
/// when it did, even when the value is null. The reading of the old code
/// told the two apart, and the shape of the cycle file turns on it.
#[derive(Debug, Clone, Default, PartialEq)]
struct Maybe(Option<Echo>);

impl<'de> Deserialize<'de> for Maybe {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Maybe, D::Error> {
        Ok(Maybe(Some(Echo(Clean::deserialize(d)?))))
    }
}

/// A row of running.json: a cycle or the last one, as the live writer and the
/// older shape of the file write it. Every key stands for what the file did
/// not write, which the answers print as null, running as false.
/// The one written place of the key the live writer names the cycle's last
/// write under. The name came from GitHub and tehas has owned it ever since,
/// so the github-rest check counts this line and no other in the file.
const UPDATED_AT: &str = "updatedAt";

#[derive(Debug, Clone, Default)]
struct Row {
    attempt: Echo,
    console: Echo,
    issue: Echo,
    running: Maybe,
    status: Echo,
    step: Echo,
    started_at: Echo,
    updated_at: Echo,
    cycles: Maybe,
    last: Maybe,
}

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Members::deserialize(d)?;
        Ok(Row {
            attempt: m.echo("attempt"),
            console: m.echo("console"),
            issue: m.echo("issue"),
            running: m.maybe("running"),
            status: m.echo("status"),
            step: m.echo("step"),
            started_at: m.echo("startedAt"),
            updated_at: m.echo(UPDATED_AT),
            cycles: m.maybe("cycles"),
            last: m.maybe("last"),
        })
    }
}

/// A cycle as the snapshot answers it. The fields stand in the order the
/// printed map had them.
#[derive(Serialize)]
struct Brief {
    /// The cycle's attempt, which `tehas console` ties its cursor to. Not
    /// a field of the snapshot's answer.
    #[serde(skip)]
    attempt: Echo,
    console: Echo,
    issue: Echo,
    running: Echo,
    #[serde(rename = "startedAt")]
    started_at: Option<String>,
    status: Echo,
    step: Echo,
    time: Option<String>,
}

fn iso_of(t: Option<f64>) -> Option<String> {
    t.map(|s| time::iso(s.floor() as i64))
}

fn brief(row: &Row) -> Brief {
    let running = match &row.running.0 {
        Some(e) if !e.is_null() && !e.is_false() => e.clone(),
        _ => Echo::of("false".to_string()),
    };
    Brief {
        attempt: row.attempt.clone(),
        console: row.console.clone(),
        issue: row.issue.clone(),
        running,
        status: row.status.clone(),
        step: row.step.clone(),
        started_at: iso_of(row.started_at.number()),
        time: iso_of(row.updated_at.number()),
    }
}

/// The cycles, as health.json gives them: one file with every cycle, or the
/// older shape of one cycle running or the last one.
#[derive(Serialize)]
struct Cycle {
    cycles: Vec<Brief>,
    last: Option<Brief>,
}

fn cycle(path: &Path) -> Option<Cycle> {
    let file = read_clean::<Row>(path)?;
    let (cycles, last) = match &file.cycles.0 {
        // The new shape. A last that is null is no last, and a cycles value
        // that is no array lists no cycle, as the old reader saw it.
        Some(present) => {
            let cycles = present.members().iter().map(|e| brief(&e.row())).collect();
            let last = file
                .last
                .0
                .as_ref()
                .filter(|e| !e.is_null())
                .map(|e| brief(&e.row()));
            (cycles, last)
        }
        None if file.running.0.as_ref().is_some_and(Echo::is_true) => (vec![brief(&file)], None),
        None => (Vec::new(), Some(brief(&file))),
    };
    Some(Cycle { cycles, last })
}

/// The tail of the console of the cycle running last, or of the one that
/// ended last. The name comes out of a file, so only a plain name is opened.
#[derive(Serialize)]
struct ConsoleSection {
    ended: bool,
    issue: String,
    lines: Vec<String>,
    name: String,
}

fn console(live: &Path, section: Option<&Cycle>, lines: usize) -> Option<ConsoleSection> {
    let section = section?;
    let ended = section.cycles.is_empty();
    let which = section.cycles.last().or(section.last.as_ref())?;
    let issue = which.issue.as_text();
    let name = if which.console.is_null() || which.console.is_false() {
        format!("console-{issue}.txt")
    } else {
        which.console.as_text()
    };
    tail(live, &issue, name, ended, lines, true)
}

/// Whether a name from a file is a plain name of the live tree: no path, no
/// climb, no hidden file. Only such a name is opened.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// The tail of one file of the live tree, by the one rule: only a plain
/// name is opened, the bytes are read from the end as the core reads them
/// (a console only grows), sanitized, and the last `lines` non-empty whole
/// lines are kept. A first line the read cut is left out, so every kept
/// line is whole. With `mask` the read is masked whole before the cut, so
/// a key opened above the cut keeps its state into the kept lines (#4019).
fn tail(
    live: &Path,
    issue: &str,
    name: String,
    ended: bool,
    lines: usize,
    mask: bool,
) -> Option<ConsoleSection> {
    let (kept, _) = tail_read(live, &name, lines, mask)?;
    Some(ConsoleSection {
        ended,
        issue: issue.to_string(),
        lines: kept,
        name,
    })
}

/// The kept lines of `tail`, and the byte just past the file's last newline
/// as it was read: where a reader reads on from. A last line still without
/// its newline is kept here, and starts at that byte, so a reader that reads
/// on gets it again whole.
fn tail_read(live: &Path, name: &str, lines: usize, mask: bool) -> Option<(Vec<String>, u64)> {
    if !plain(name) {
        return None;
    }
    let (bytes, whole, len) = tail_bytes(&live.join(name), lines)?;
    let next = match bytes.iter().rposition(|b| *b == b'\n') {
        Some(i) => len - bytes.len() as u64 + i as u64 + 1,
        None => len - bytes.len() as u64,
    };
    let text = sanitized(&bytes);
    // A first line the read cut is left out when another line follows it,
    // so every kept line is whole: as the MCP's masked_tail leaves it out.
    let text = match text.split_once('\n') {
        Some((_, rest)) if !whole => rest,
        _ => text.as_str(),
    };
    let mut all: Vec<String> = text
        .split_inclusive('\n')
        .map(|l| l.trim_end_matches('\n').to_string())
        .collect();
    if mask {
        all = tehas_core::mask::mask_lines(&all).0;
    }
    let kept: Vec<String> = all
        .into_iter()
        .filter(|l| !l.is_empty())
        .rev()
        .take(lines)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Some((kept, next))
}

/// A place in a console file, as `tehas console` hands it out in `next` and
/// takes it back with `--after`: the file's name, the attempt of the cycle
/// that wrote the file, and the byte a whole line starts at, written
/// `<name>:<attempt>:<byte>`. Each new cycle of an issue writes its file
/// again under the same name, so the attempt tells a place in this cycle's
/// file from a place in an earlier one's.
#[derive(Debug, PartialEq, Eq)]
pub struct Cursor {
    name: String,
    attempt: u64,
    at: u64,
}

// The most digits of an attempt, as the cycle id bounds it
// (api/status.schema.json), and of a byte.
const ATTEMPT_DIGITS: usize = 9;
const BYTE_DIGITS: usize = 19;

/// Whether `text` is a whole number written as an answer writes one: digits,
/// at most `most` of them, and no leading zero but in 0 itself.
fn written_number(text: &str, most: usize) -> bool {
    !text.is_empty()
        && text.len() <= most
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'))
}

impl Cursor {
    /// The cursor a `next` wrote, or None for text no answer writes.
    pub fn parse(text: &str) -> Option<Cursor> {
        let (rest, at) = text.rsplit_once(':')?;
        let (name, attempt) = rest.rsplit_once(':')?;
        if !plain(name)
            || !written_number(attempt, ATTEMPT_DIGITS)
            || !written_number(at, BYTE_DIGITS)
        {
            return None;
        }
        Some(Cursor {
            name: name.to_string(),
            attempt: attempt.parse().ok()?,
            at: at.parse().ok()?,
        })
    }

    fn text(name: &str, attempt: u64, at: u64) -> String {
        format!("{name}:{attempt}:{at}")
    }
}

/// The attempt of a cycle row as a cursor carries it: a whole number from 1
/// that the cycle id allows, and 0 when the row gives none.
fn attempt_of(row: Option<&Brief>) -> u64 {
    row.and_then(|r| r.attempt.number())
        .filter(|n| n.fract() == 0.0 && *n >= 1.0 && *n <= 999_999_999.0)
        .map_or(0, |n| n as u64)
}

// How far before a cursor a read on looks, for the mask's state: as far as
// the first window of a tail read reaches.
const READ_ON_BEHIND: u64 = TAIL_FIRST_BYTES;

/// The lines of a console file after `from`, by the tail's rule read
/// forward: only whole lines, each sanitized, at most `lines` non-empty
/// ones, masked with what the file holds just before them, so a key opened
/// above the cursor keeps its state. Then where the next read goes on from,
/// and whether the cursor was a place of this file as `attempt` wrote it:
/// its name, its attempt, no further than the file's end, and right after a
/// newline. A cursor that is not all of these, as one kept from an earlier
/// cycle of the issue, reads from the start. None when the file cannot be
/// read or holds no bytes at all.
fn read_on(
    live: &Path,
    name: &str,
    attempt: u64,
    from: &Cursor,
    lines: usize,
) -> Option<(Vec<String>, u64, bool)> {
    if !plain(name) {
        return None;
    }
    let path = live.join(name);
    let len = fs::metadata(&path).ok()?.len();
    if len == 0 {
        return None;
    }
    let fits = from.name == name
        && from.attempt == attempt
        && from.at <= len
        && (from.at == 0 || tehas_core::tail::read_range(&path, from.at - 1, from.at)? == b"\n");
    let start = if fits { from.at } else { 0 };
    // Grow the window forward until it holds the lines or reaches the end
    // the file had when it was first looked at.
    let mut want = TAIL_FIRST_BYTES.max(lines as u64 * 128);
    let (taken, used) = loop {
        let to = start.saturating_add(want).min(len);
        let bytes = tehas_core::tail::read_range(&path, start, to)?;
        let mut taken = Vec::new();
        let mut used = 0usize;
        let mut full = 0usize;
        for seg in bytes.split_inclusive(|b| *b == b'\n') {
            if full >= lines || seg.last() != Some(&b'\n') {
                break;
            }
            used += seg.len();
            let line = sanitized(&seg[..seg.len() - 1]);
            if !line.is_empty() {
                full += 1;
            }
            taken.push(line);
        }
        if full >= lines || to >= len {
            break (taken, used);
        }
        want = want.saturating_mul(TAIL_GROW);
    };
    // The lines just before the cursor, whole, for the mask's state only.
    let behind: Vec<String> = if start == 0 {
        Vec::new()
    } else {
        let back = start.saturating_sub(READ_ON_BEHIND);
        let bytes = tehas_core::tail::read_range(&path, back, start)?;
        let skip = bytes
            .iter()
            .position(|b| b & 0b1100_0000 != 0b1000_0000)
            .unwrap_or(bytes.len());
        let text = sanitized(&bytes[skip..]);
        let text = match text.split_once('\n') {
            Some((_, rest)) if back > 0 => rest,
            _ => text.as_str(),
        };
        text.split_inclusive('\n')
            .map(|l| l.trim_end_matches('\n').to_string())
            .collect()
    };
    let n = behind.len();
    let all: Vec<String> = behind.into_iter().chain(taken).collect();
    let kept = tehas_core::mask::mask_lines(&all)
        .0
        .into_iter()
        .skip(n)
        .filter(|l| !l.is_empty())
        .collect();
    Some((kept, start + used as u64, fits))
}

// The first window of a bounded tail read, and the step it grows by when
// it does not yet hold enough whole lines. A kept line is whole only when
// the window reaches past its start, so the read grows backward until the
// lines after its cut first line fill the bound, or the window is the file.
const TAIL_FIRST_BYTES: u64 = 16 * 1024;
const TAIL_GROW: u64 = 4;

/// The bytes of a tail answer: only the end of the file, grown backward
/// until it holds `lines` whole non-empty lines past its possibly cut first
/// line, or until it is the whole file. None when the file cannot be read
/// or holds no bytes at all: the answer is then nothing, as the whole read
/// found nothing to keep.
fn tail_bytes(path: &Path, lines: usize) -> Option<(Vec<u8>, bool, u64)> {
    let mut want = TAIL_FIRST_BYTES.max(lines as u64 * 128);
    loop {
        let (bytes, whole, len) = tehas_core::tail::read_tail_len(path, want)?;
        if bytes.is_empty() {
            return None;
        }
        if whole || whole_lines_after_the_cut_first(&sanitized(&bytes), lines) {
            return Some((bytes, whole, len));
        }
        want = want.saturating_mul(TAIL_GROW);
    }
}

/// Whether a window holds `lines` whole non-empty lines past its first line.
/// Those lines fix the last `lines` non-empty lines of the file: nothing
/// read before them can displace them, so the grow may stop.
fn whole_lines_after_the_cut_first(text: &str, lines: usize) -> bool {
    text.split_inclusive('\n')
        .skip(1)
        .map(|l| l.trim_end_matches('\n'))
        .filter(|l| !l.is_empty())
        .count()
        >= lines
}

/// The console of one issue, as `tehas console` answers it: the file the
/// cycle's row names, or `console-<issue>.txt` when no running row carries
/// it, read by the same tail rule `tehas top` takes its section from. Each
/// kept line is masked as a log is, with the one mask of the core that the
/// MCP's factory_console uses too. With `after`, the lines that follow that
/// place instead, read forward (`read_on`), and whether they continue it.
/// `next` is where a reader reads on from. The object as the command prints
/// it, without the leading `api` field, which the command puts first. None
/// when no file of that name can be read.
pub fn console_of(
    live: &Path,
    issue: &str,
    lines: usize,
    after: Option<&Cursor>,
) -> Option<String> {
    let section = cycle(&live.join("running.json"));
    let running = section
        .as_ref()
        .and_then(|s| s.cycles.iter().rev().find(|b| b.issue.as_text() == issue));
    let last = running.is_none().then(|| {
        section
            .as_ref()
            .and_then(|s| s.last.as_ref())
            .filter(|b| b.issue.as_text() == issue)
    });
    let (row, ended) = match (running, last) {
        (Some(row), _) => (Some(row), false),
        (None, Some(Some(row))) => (Some(row), true),
        // No row of the issue: the fallback file answers, ended, whether
        // the last row named another issue or there was no last at all.
        (None, _) => (None, true),
    };
    let name = match row {
        Some(row) if !row.console.is_null() && !row.console.is_false() => row.console.as_text(),
        _ => format!("console-{issue}.txt"),
    };
    let attempt = attempt_of(row);
    let (kept, next, continued) = match after {
        None => {
            let (kept, next) = tail_read(live, &name, lines, true)?;
            (kept, next, None)
        }
        Some(from) => {
            let (kept, next, fits) = read_on(live, &name, attempt, from, lines)?;
            (kept, next, Some(fits))
        }
    };
    let answer = ConsoleAnswer {
        continued,
        ended,
        issue: issue.to_string(),
        lines: kept,
        next: Cursor::text(&name, attempt, next),
        name,
    };
    Some(serde_json::to_string(&answer).expect("the answer prints"))
}

/// What `tehas console` answers: the console section's fields, with where a
/// reader reads on from, and with `--after` whether the lines continue it.
#[derive(Serialize)]
struct ConsoleAnswer {
    #[serde(skip_serializing_if = "Option::is_none")]
    continued: Option<bool>,
    ended: bool,
    issue: String,
    lines: Vec<String>,
    name: String,
    next: String,
}

/// The seconds one `systemctl --user` of the units section is given. A bus
/// that does not answer gives the same answer as no user bus at all: nothing.
const SYSTEMCTL_SECS: u64 = 5;

fn systemctl(args: &[&str]) -> Option<String> {
    systemctl_at("systemctl", args, SYSTEMCTL_SECS)
}

/// systemctl named by `program`, under `secs` of a bound. A program split from
/// the verb lets a case name a stub.
fn systemctl_at(program: &str, args: &[&str], secs: u64) -> Option<String> {
    let words: Vec<String> = ["--user".to_string()]
        .into_iter()
        .chain(args.iter().map(|a| a.to_string()))
        .collect();
    let ran = tehas_core::call::run(program, &words, Duration::from_secs(secs));
    ran.ok().then_some(ran.out)
}

/// One unit of the answer. The fields stand in the order the printed map had
/// them.
#[derive(Serialize)]
struct Unit {
    #[serde(rename = "activeState")]
    active_state: String,
    id: String,
    #[serde(rename = "loadState")]
    load_state: String,
    next: String,
    #[serde(rename = "subState")]
    sub_state: String,
    #[serde(rename = "unitFileState")]
    unit_file_state: String,
}

/// One block of `systemctl show` output: the properties of one unit, as the
/// answer names them and as they stay empty when the block does not hold one.
#[derive(Default)]
struct Block {
    id: Option<String>,
    load_state: Option<String>,
    active_state: Option<String>,
    sub_state: Option<String>,
    unit_file_state: Option<String>,
    next: Option<String>,
}

impl Block {
    fn into_unit(self) -> Unit {
        Unit {
            active_state: self.active_state.unwrap_or_default(),
            id: self.id.unwrap_or_default(),
            load_state: self.load_state.unwrap_or_default(),
            next: self.next.unwrap_or_default(),
            sub_state: self.sub_state.unwrap_or_default(),
            unit_file_state: self.unit_file_state.unwrap_or_default(),
        }
    }
}

/// Every tehas-* timer and service of the user's systemd. Nothing when
/// systemd cannot be asked at all (no user bus, another account).
fn units() -> Option<Vec<Unit>> {
    let listed = systemctl(&[
        "list-units",
        "--all",
        "--full",
        "--plain",
        "--no-legend",
        "tehas-*",
    ]);
    let files = systemctl(&["list-unit-files", "--no-legend", "tehas-*"]);
    if listed.is_none() && files.is_none() {
        return None;
    }
    let mut names: Vec<String> = [listed.unwrap_or_default(), files.unwrap_or_default()]
        .iter()
        .flat_map(|t| {
            t.lines()
                .filter_map(|l| l.split_whitespace().next())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Some(Vec::new());
    }
    let mut args = vec![
        "show",
        "-p",
        "Id,LoadState,ActiveState,SubState,UnitFileState,NextElapseUSecRealtime",
    ];
    args.extend(names.iter().map(String::as_str));
    let props = systemctl(&args)?;
    Some(parse_props(&props))
}

/// The `systemctl show` text of the units: one block of Key=Value lines per
/// unit, a new Id= beginning the next. A line of another shape and a property
/// the answer does not name are passed over.
fn parse_props(text: &str) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut block: Option<Block> = None;
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k == "Id" {
            if let Some(b) = block.take() {
                units.push(b.into_unit());
            }
            block = Some(Block::default());
        }
        let Some(b) = block.as_mut() else {
            continue;
        };
        let v = kept(v);
        match k {
            "Id" => b.id = Some(v),
            "LoadState" => b.load_state = Some(v),
            "ActiveState" => b.active_state = Some(v),
            "SubState" => b.sub_state = Some(v),
            "UnitFileState" => b.unit_file_state = Some(v),
            "NextElapseUSecRealtime" => b.next = clock_in(&v),
            _ => {}
        }
    }
    if let Some(b) = block {
        units.push(b.into_unit());
    }
    units
}

/// The first HH:MM:SS in a text.
fn clock_in(v: &str) -> Option<String> {
    let b = v.as_bytes();
    (0..b.len().saturating_sub(7)).find_map(|i| {
        let w = &b[i..i + 8];
        let d = |j: usize| w[j].is_ascii_digit();
        (d(0) && d(1) && w[2] == b':' && d(3) && d(4) && w[5] == b':' && d(6) && d(7))
            .then(|| v[i..i + 8].to_string())
    })
}

/// The snapshot, as `tehas top --json` gives it. The host section and the
/// reading travel as their text, put in where the JSON keeps the place.
pub fn snapshot(
    live: &Path,
    now: i64,
    lines: usize,
    max_age: i64,
    reading: &str,
    earlier: &str,
) -> String {
    let health = health(&live.join("health.json"));
    let counts = health
        .as_ref()
        .map(|h| h.checks.member("queue"))
        .unwrap_or_default();
    let factory = health.as_ref().map(|h| {
        let at = h.time.text().and_then(|t| time::from_iso(&t));
        Factory {
            age_seconds: now - at.unwrap_or(now),
            checks: Checks {
                queue: h.checks.member("queue"),
            },
            output: h.output.clone(),
            stale: now - at.unwrap_or(0) > max_age,
            status: h.status.clone().unwrap_or_default(),
            time: h.time.clone(),
        }
    });
    let cycle = cycle(&live.join("running.json"));
    let console = console(live, cycle.as_ref(), lines);
    let host = top::host_text(reading, earlier).unwrap_or_else(|| "null".to_string());
    let top = Top {
        console,
        cycle,
        factory,
        generated_at: time::iso(now),
        host: "\u{1}host".to_string(),
        queue: queue(&live.join("status.json"), &counts),
        reading: "\u{1}reading".to_string(),
        units: units(),
    };
    let text = serde_json::to_string(&top).expect("the answer prints");
    // The host section and the reading keep the text the host gave (1000.00
    // stays 1000.00); their names were cleaned when the host was read.
    text.replacen(HOST, &host, 1).replacen(
        READING,
        if serde_json::from_str::<Value>(reading).is_ok_and(|r| r.is_object()) {
            reading.trim()
        } else {
            "null"
        },
        1,
    )
}

/// The snapshot itself. The fields stand in the order the printed map had
/// them, and the host and the reading carry the tokens the text fills in.
#[derive(Serialize)]
struct Top {
    console: Option<ConsoleSection>,
    cycle: Option<Cycle>,
    factory: Option<Factory>,
    #[serde(rename = "generatedAt")]
    generated_at: String,
    host: String,
    queue: Option<Queue>,
    reading: String,
    units: Option<Vec<Unit>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::time::from_iso as epoch;

    // The queue reads the lists under the core's names, the names the writer
    // puts them under.
    #[test]
    fn the_queue_reads_each_list_under_the_core_name() {
        let d = tehas_core::testdir::TestDir::new("snapshot-queue");
        let p = d.join("status.json");
        let one = |n: u64| format!("[{{\"number\": {n}, \"title\": \"t{n}\"}}]");
        let status = format!(
            "{{\"generatedAt\": \"2026-11-14T00:00:00Z\", \"{}\": {}, \"{}\": {}, \"{}\": {}, \"{}\": {}}}",
            RUNNING, one(1), QUEUED, one(2), AWAITING, one(3), STOPPED, one(4)
        );
        fs::write(&p, status).expect("write status.json");
        let q = queue(&p, &Echo::default()).expect("the queue section");
        let states: Vec<&str> = q.issues.iter().map(|i| i.state.as_str()).collect();
        assert_eq!(states, ["running", "in line", "in review", "stopped"]);
        assert_eq!(q.issues[0].number.0.text(), "1");
        assert_eq!(q.issues[0].title.0.text(), "\"t1\"");
        assert_eq!(q.time.0.text(), "\"2026-11-14T00:00:00Z\"");
    }

    #[test]
    fn control_bytes_go_and_text_in_any_language_stays() {
        assert_eq!(sanitized(b"a\x1b[31mb\tc\nd\x7f"), "a[31mb\tc\nd");
        assert_eq!(sanitized("x\u{85}y é ü".as_bytes()), "xy é ü");
        // The control characters as the file escapes them: a file's raw
        // control bytes are gone at the byte filter before any parsing.
        let e: Echo = serde_json::from_str(r#"{"a": ["x\u009by\nz"]}"#).expect("echo");
        assert_eq!(e.0.text(), r#"{"a":["xyz"]}"#);
    }

    #[test]
    fn an_echo_keeps_the_file_text_and_sorts_its_keys() {
        let e: Echo = serde_json::from_str(r#"{ "b" : 1, "a": "x", "b": 2 }"#).expect("echo");
        // The duplicate key keeps the last value, and the keys print sorted
        // as the parsed document printed them.
        assert_eq!(e.0.text(), r#"{"a":"x","b":2}"#);
        assert_eq!(e.member("b").0.text(), "2");
        assert_eq!(e.member("none").0.text(), "null");
        assert!(e.is_object());
        let not: Echo = serde_json::from_str("5").expect("echo");
        assert!(!not.is_object());
        assert_eq!(not.member("any").0.text(), "null");
        assert!(not.members().is_empty());
        assert_eq!(not.number(), Some(5.0));
        assert_eq!(not.as_text(), "5");
    }

    #[test]
    fn the_health_section_needs_a_status_that_is_text() {
        let d = tehas_core::testdir::TestDir::new("snapshot-health");
        let p = d.join("health.json");
        for no_health in ["{}", r#"{"status": 5}"#, r#"{"status": null}"#, "5", "[]"] {
            fs::write(&p, no_health).expect("write health.json");
            assert!(health(&p).is_none(), "no section from {no_health}");
        }
        fs::write(&p, r#"{"status":"ok","time":"2026-10-31T00:00:00Z","output":"done","checks":{"queue":{"running":1},"disk":2},"other":"kept out"}"#).expect("write");
        let h = health(&p).expect("the health file");
        assert_eq!(
            h.status.as_ref().and_then(Echo::text).as_deref(),
            Some("ok")
        );
        assert_eq!(h.time.0.text(), "\"2026-10-31T00:00:00Z\"");
        assert_eq!(h.output.0.text(), "\"done\"");
        assert_eq!(h.checks.member("queue").0.text(), r#"{"running":1}"#);
        // The section keeps four keys and narrows checks to its queue
        // member, as it always did.
        let f = Factory {
            age_seconds: 0,
            checks: Checks {
                queue: h.checks.member("queue"),
            },
            output: h.output.clone(),
            stale: false,
            status: h.status.clone().unwrap_or_default(),
            time: h.time.clone(),
        };
        assert_eq!(
            serde_json::to_string(&f).expect("the factory section prints"),
            r#"{"ageSeconds":0,"checks":{"queue":{"running":1}},"output":"done","stale":false,"status":"ok","time":"2026-10-31T00:00:00Z"}"#
        );
    }

    #[test]
    fn the_old_shape_of_one_running_cycle_is_one_row() {
        let d = tehas_core::testdir::TestDir::new("snapshot-cycle-old");
        let p = d.join("running.json");
        // The file is written from a map of its own keys; the one the row
        // reads under a name of its own comes from the const, the file's
        // only place of it.
        let mut doc = serde_json::Map::new();
        doc.insert("issue".to_string(), Value::from(7));
        doc.insert("running".to_string(), Value::from(true));
        doc.insert("status".to_string(), Value::from("working"));
        doc.insert("step".to_string(), Value::from("build"));
        doc.insert("startedAt".to_string(), Value::from(1793404800u64));
        doc.insert(UPDATED_AT.to_string(), Value::from(1793408400u64));
        fs::write(&p, serde_json::to_string(&doc).expect("the fixture prints")).expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert!(c.last.is_none());
        assert_eq!(c.cycles.len(), 1);
        let b = &c.cycles[0];
        assert_eq!(b.issue.0.text(), "7");
        assert_eq!(b.running.0.text(), "true");
        assert_eq!(b.started_at.as_deref(), Some("2026-10-31T00:00:00Z"));
        assert_eq!(b.time.as_deref(), Some("2026-10-31T01:00:00Z"));
        // The keys the file does not write print as null, and running that
        // is absent, null or false is false.
        assert_eq!(b.console.0.text(), "null");
        assert_eq!(b.step.0.text(), "\"build\"");
        fs::write(&p, r#"{"running":false,"issue":7}"#).expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert_eq!(c.cycles.len(), 0);
        let last = c.last.expect("the last one");
        assert_eq!(last.running.0.text(), "false");
        assert_eq!(last.issue.0.text(), "7");
    }

    #[test]
    fn the_new_shape_lists_cycles_and_names_the_last() {
        let d = tehas_core::testdir::TestDir::new("snapshot-cycle-new");
        let p = d.join("running.json");
        fs::write(
            &p,
            r#"{"cycles":[{"issue":3,"running":true,"status":"working"},"x"],"last":null,"other":1}"#,
        )
        .expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert!(c.last.is_none());
        // A member that is no object is a row of nothing, as the old reader
        // of its fields was.
        assert_eq!(c.cycles.len(), 2);
        assert_eq!(c.cycles[0].running.0.text(), "true");
        assert_eq!(c.cycles[1].issue.0.text(), "null");
        assert_eq!(c.cycles[1].running.0.text(), "false");
        fs::write(&p, r#"{"cycles": null}"#).expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert_eq!(c.cycles.len(), 0);
        assert!(c.last.is_none());
    }

    fn row_doc(fields: Vec<(&str, &str)>) -> String {
        let mut doc = serde_json::Map::new();
        for (k, v) in fields {
            doc.insert(k.to_string(), serde_json::from_str(v).expect("a value"));
        }
        serde_json::to_string(&doc).expect("the row prints")
    }

    /// The answer's bytes are what a person diffs, so the rows are pinned
    /// whole, for both file shapes: the keys in the order the old sorted map
    /// printed them (console, issue, running, startedAt, status, step, time).
    #[test]
    fn the_cycle_rows_print_their_keys_as_the_sorted_map_did() {
        let d = tehas_core::testdir::TestDir::new("snapshot-row-bytes");
        let p = d.join("running.json");
        fs::write(
            &p,
            row_doc(vec![
                ("issue", "7"),
                ("running", "true"),
                ("status", "\"working\""),
                ("step", "\"build\""),
                ("startedAt", "1793404800"),
                (UPDATED_AT, "1793408400"),
            ]),
        )
        .expect("write");
        let c = cycle(&p).expect("the old shape");
        assert_eq!(
            serde_json::to_string(&c).expect("the answer prints"),
            r#"{"cycles":[{"console":null,"issue":7,"running":true,"startedAt":"2026-10-31T00:00:00Z","status":"working","step":"build","time":"2026-10-31T01:00:00Z"}],"last":null}"#
        );
        fs::write(
            &p,
            format!(
                r#"{{"cycles":[{},{}],"last":null}}"#,
                row_doc(vec![
                    ("issue", "3"),
                    ("running", "true"),
                    ("status", "\"working\""),
                ]),
                row_doc(vec![("step", "\"build\"")]),
            ),
        )
        .expect("write");
        let c = cycle(&p).expect("the new shape");
        assert_eq!(
            serde_json::to_string(&c).expect("the answer prints"),
            r#"{"cycles":[{"console":null,"issue":3,"running":true,"startedAt":null,"status":"working","step":null,"time":null},{"console":null,"issue":null,"running":false,"startedAt":null,"status":null,"step":"build","time":null}],"last":null}"#
        );
    }

    /// The queue section, as bytes: counts first, issues in the order of the
    /// core names, and the time of the file last.
    #[test]
    fn the_queue_section_prints_counts_then_issues_then_time() {
        let d = tehas_core::testdir::TestDir::new("snapshot-queue-bytes");
        let p = d.join("status.json");
        fs::write(
            &p,
            r#"{"generatedAt":"2026-10-31T00:00:00Z","running":[{"number":12,"title":"A fix"}],"queued":[{"number":9,"title":"Two"}],"awaiting":[{"number":42,"title":"tehas top"}],"stopped":[{"number":5,"title":"Halt"}]}"#,
        )
        .expect("write");
        let counts = Echo::of(r#"{"inLine":4,"building":1,"review":1,"stopped":1}"#.to_string());
        let q = queue(&p, &counts).expect("the status file");
        assert_eq!(
            serde_json::to_string(&q).expect("the answer prints"),
            r#"{"counts":{"building":1,"inLine":4,"review":1,"stopped":1},"issues":[{"number":12,"state":"running","title":"A fix"},{"number":9,"state":"in line","title":"Two"},{"number":42,"state":"in review","title":"tehas top"},{"number":5,"state":"stopped","title":"Halt"}],"time":"2026-10-31T00:00:00Z"}"#
        );
    }

    /// A live file that is no object is no section, as the base refused it:
    /// its readers indexed a map and found nothing outside one.
    #[test]
    fn a_live_file_that_is_no_object_is_no_section() {
        let d = tehas_core::testdir::TestDir::new("snapshot-no-object");
        let p = d.join("running.json");
        for bad in ["[]", "5", "\"x\"", "true"] {
            fs::write(&p, bad).expect("write");
            assert!(cycle(&p).is_none(), "no cycle from {bad}");
        }
        let h = d.join("health.json");
        for bad in [r#"["ok"]"#, "5", "true"] {
            fs::write(&h, bad).expect("write");
            assert!(health(&h).is_none(), "no health from {bad}");
        }
    }

    /// The last of a repeated key wins, as it did when the whole file was
    /// read into a map: the snapshot answers the value the parser kept.
    #[test]
    fn the_last_of_a_repeated_key_wins_as_the_map_kept_it() {
        let d = tehas_core::testdir::TestDir::new("snapshot-repeat");
        let h = d.join("health.json");
        fs::write(
            &h,
            r#"{"status":"ok","status":"done","time":"2026-10-31T00:00:00Z","output":"o","checks":{}}"#,
        )
        .expect("write");
        let got = health(&h).expect("the health file");
        assert_eq!(
            got.status.as_ref().expect("a status").text().as_deref(),
            Some("done")
        );
        let p = d.join("running.json");
        fs::write(
            &p,
            r#"{"issue":1,"issue":2,"running":false,"running":true}"#,
        )
        .expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert_eq!(c.cycles.len(), 1);
        assert_eq!(c.cycles[0].issue.0.text(), "2");
        assert_eq!(c.cycles[0].running.0.text(), "true");
    }

    #[test]
    fn the_console_falls_back_to_the_named_file_and_refuses_a_tricky_one() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console");
        let live = d.path();
        fs::write(live.join("console-7.txt"), "one\ntwo\n").expect("write console");
        let section = Cycle {
            cycles: vec![Brief {
                attempt: Echo::default(),
                console: Echo::default(),
                issue: Echo::of("7".to_string()),
                running: Echo::of("false".to_string()),
                status: Echo::default(),
                step: Echo::default(),
                started_at: None,
                time: None,
            }],
            last: None,
        };
        let c = console(live, Some(&section), 10).expect("the console section");
        assert_eq!(c.name, "console-7.txt");
        assert_eq!(c.issue, "7");
        assert_eq!(c.lines, ["one", "two"]);
        assert!(!c.ended);
        for tricky in ["../x", ".hidden", ""] {
            let section = Cycle {
                cycles: vec![Brief {
                    console: Echo::of(format!("\"{tricky}\"")),
                    ..empty_brief()
                }],
                last: None,
            };
            assert!(
                console(live, Some(&section), 10).is_none(),
                "no name {tricky}"
            );
        }
        assert!(
            console(live, None, 10).is_none(),
            "no cycle gives no section"
        );
    }

    fn empty_brief() -> Brief {
        Brief {
            attempt: Echo::default(),
            console: Echo::default(),
            issue: Echo::default(),
            running: Echo::default(),
            status: Echo::default(),
            step: Echo::default(),
            started_at: None,
            time: None,
        }
    }

    #[test]
    fn the_show_blocks_become_units_with_empty_words() {
        let units = parse_props(
            "LoadState=loaded\nId=tehas-cycle@7.service\nActiveState=active\nSubState=running\n\
             UnitFileState=static\nNextElapseUSecRealtime=Mon 2026-01-01 10:00:00 UTC\n\
             Id=tehas-poll.timer\nNextElapseUSecRealtime=n/a\n",
        );
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].id, "tehas-cycle@7.service");
        assert_eq!(units[0].active_state, "active");
        assert_eq!(units[0].next, "10:00:00");
        assert_eq!(units[1].id, "tehas-poll.timer");
        // A property the block does not hold prints as the empty word.
        assert_eq!(units[1].active_state, "");
        assert_eq!(units[1].next, "");
        // A line of another shape is passed over.
        assert_eq!(parse_props("junk\n").len(), 0);
    }

    #[test]
    fn the_snapshot_keeps_the_host_text_and_a_reading_that_is_an_object() {
        let d = tehas_core::testdir::TestDir::new("snapshot-frame");
        let out = snapshot(d.path(), time::now(), 10, 600, r#"{"a":1}"#, "");
        assert!(out.starts_with("{\"console\":"), "{out}");
        assert!(out.contains(r#""reading":{"a":1}"#), "{out}");
        assert!(out.contains(r#""host":null"#), "{out}");
        let out = snapshot(d.path(), time::now(), 10, 600, "not json", "");
        assert!(out.contains(r#""reading":null"#), "{out}");
    }

    #[test]
    fn the_factory_section_is_stale_when_its_time_passes_the_max_age() {
        let d = tehas_core::testdir::TestDir::new("snapshot-stale");
        fs::write(
            d.join("health.json"),
            r#"{"status":"ok","time":"2020-01-01T00:00:00Z","checks":{"queue":{"running":1}}}"#,
        )
        .expect("write health.json");
        let out = snapshot(d.path(), time::now(), 10, 600, "", "");
        assert!(out.contains(r#""stale":true"#), "{out}");
        let out = snapshot(d.path(), time::now(), 10, i64::MAX, "", "");
        assert!(out.contains(r#""stale":false"#), "{out}");
        // The two computed keys stand where the sorted map put them: after
        // the output and before the status.
        assert!(out.contains(r#""stale":false,"status":"ok""#), "{out}");
    }

    #[test]
    fn the_snapshot_prints_its_sections_sorted_as_the_map_did() {
        let d = tehas_core::testdir::TestDir::new("snapshot-order");
        let out = snapshot(d.path(), time::now(), 10, 600, "", "");
        let pos = |key: &str| out.find(&format!("\"{key}\":")).unwrap_or(usize::MAX);
        let order = [
            "console",
            "cycle",
            "factory",
            "generatedAt",
            "host",
            "queue",
            "reading",
            "units",
        ];
        let places: Vec<usize> = order.iter().map(|k| pos(k)).collect();
        assert!(
            places.windows(2).all(|w| w[0] < w[1]),
            "sections out of order: {out}"
        );
        assert_eq!(
            pos("console"),
            1,
            "the object opens with the first key: {out}"
        );
    }

    // The parser is core's; the row that matters here is one this reader used
    // to take: a second 60 read as a time rather than as none.
    #[test]
    fn times_read_as_fromdateiso8601_reads_them() {
        assert_eq!(epoch("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(epoch("2026-10-31T00:00:00Z"), Some(1_793_404_800));
        assert_eq!(epoch("2026-10-31 00:00:00"), None);
        assert_eq!(epoch("2026-10-31T00:00:60Z"), None);
    }

    #[test]
    fn the_clock_of_a_timer() {
        assert_eq!(
            clock_in("Mon 2026-01-01 10:00:00 UTC"),
            Some("10:00:00".to_string())
        );
        assert_eq!(clock_in("n/a"), None);
    }

    /// A systemctl that never answers gives no status and no answer, as no
    /// user bus at all would. The units section is then null.
    #[test]
    fn a_hung_systemctl_is_no_units_section() {
        let d = tehas_core::testdir::TestDir::new("snapshot-hung-systemctl");
        let systemctl = d.join("systemctl");
        tehas_core::testing::write_exe(&systemctl, "#!/bin/sh\nexec sleep 30\n").unwrap();
        let began = std::time::Instant::now();
        let got = systemctl_at(&systemctl.to_string_lossy(), &["list-units"], 1);
        assert_eq!(got, None, "a bus that never answers gives no answer");
        assert!(
            began.elapsed() < std::time::Duration::from_secs(4),
            "the call ended at its bound, not when the sleep did"
        );
    }

    /// The answer of `tehas console`: the row of the issue named, the last
    /// one, or the fallback file, by the one tail rule of the screen. The
    /// object prints without `api`, which the command puts first.
    #[test]
    fn console_of_answers_the_row_the_last_or_the_fallback() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-of");
        let live = d.path();
        fs::write(live.join("running.json"), r#"{"cycles":[{"issue":7,"running":true,"console":"the-log.txt","attempt":4}],"last":{"issue":9,"running":false,"attempt":1}}"#)
            .expect("write running.json");
        fs::write(live.join("the-log.txt"), "one\ntwo\n").expect("write");
        fs::write(live.join("console-9.txt"), "nine\n").expect("write");
        fs::write(live.join("console-5.txt"), "five one\nfive two\n").expect("write");
        // A running row: the name it carries and its attempt, ended false.
        assert_eq!(
            console_of(live, "7", 10, None),
            Some(
                r#"{"ended":false,"issue":"7","lines":["one","two"],"name":"the-log.txt","next":"the-log.txt:4:8"}"#
                    .to_string()
            )
        );
        // No row of its own, the last one: ended true, the fallback name,
        // the last row's attempt.
        assert_eq!(
            console_of(live, "9", 10, None),
            Some(
                r#"{"ended":true,"issue":"9","lines":["nine"],"name":"console-9.txt","next":"console-9.txt:1:5"}"#.to_string()
            )
        );
        // No row at all: the fallback file, ended true. The last row of 9
        // has no file of its name, so only the fallback of 5 answers.
        assert_eq!(
            console_of(live, "5", 10, None),
            Some(
                r#"{"ended":true,"issue":"5","lines":["five one","five two"],"name":"console-5.txt","next":"console-5.txt:0:18"}"#
                    .to_string()
            )
        );
        // No file of any name: no answer.
        assert_eq!(console_of(live, "3", 10, None), None);
    }

    /// The console section of the top view masks its kept lines as the
    /// console verb does, with the one mask of the core (#4014).
    #[test]
    fn the_top_console_section_masks_the_kept_lines() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-top-mask");
        let live = d.path();
        fs::write(
            live.join("console-7.txt"),
            "first\nexport DB_PASSWORD=zyxwvutsrq0123456789abcdef\nlast line\n",
        )
        .expect("write");
        let section = Cycle {
            cycles: vec![Brief {
                attempt: Echo::default(),
                console: Echo::default(),
                issue: Echo::of("7".to_string()),
                running: Echo::of("false".to_string()),
                status: Echo::default(),
                step: Echo::default(),
                started_at: None,
                time: None,
            }],
            last: None,
        };
        let c = console(live, Some(&section), 10).expect("the console section");
        assert_eq!(c.lines, ["first", "export DB_PASSWORD=***", "last line"]);
    }

    /// The tail bound keeps the last lines, and a name that is not a plain
    /// file name is no answer, whatever the row says.
    #[test]
    fn console_of_keeps_the_last_lines_and_refuses_a_tricky_name() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-of-bounds");
        let live = d.path();
        fs::write(live.join("console-7.txt"), "a\nb\nc\nd\n").expect("write");
        let body = console_of(live, "7", 2, None).expect("the tail");
        assert_eq!(
            body,
            r#"{"ended":true,"issue":"7","lines":["c","d"],"name":"console-7.txt","next":"console-7.txt:0:8"}"#
        );
        fs::write(
            live.join("running.json"),
            r#"{"cycles":[{"issue":7,"running":true,"console":"../escape"}]}"#,
        )
        .expect("write");
        assert_eq!(console_of(live, "7", 10, None), None, "a name that climbs");
        fs::write(
            live.join("running.json"),
            r#"{"cycles":[{"issue":7,"running":true,"console":"sub/dir.txt"}]}"#,
        )
        .expect("write");
        assert_eq!(console_of(live, "7", 10, None), None, "a name with a path");
    }

    /// A cursor is a plain name, an attempt and a byte, each after a colon,
    /// written as an answer writes them; anything else is none.
    #[test]
    fn a_cursor_is_a_plain_name_an_attempt_and_a_byte() {
        assert_eq!(
            Cursor::parse("console-7.txt:2:12"),
            Some(Cursor {
                name: "console-7.txt".to_string(),
                attempt: 2,
                at: 12
            })
        );
        assert!(Cursor::parse("console-7.txt:0:0").is_some());
        assert!(Cursor::parse("console-7.txt:999999999:0").is_some());
        for bad in [
            "",
            "console-7.txt",
            "console-7.txt:",
            "console-7.txt:12",
            "console-7.txt::12",
            "console-7.txt:2:",
            "console-7.txt:02:12",
            "console-7.txt:2:012",
            "console-7.txt:-1:12",
            "console-7.txt:2:-1",
            "console-7.txt:2:1x",
            "console-7.txt:1000000000:12",
            "console-7.txt:2:12:3",
            ":2:5",
            "../x:2:5",
            "a/b:2:5",
            ".hidden:2:5",
            "console-7.txt:2:99999999999999999999",
        ] {
            assert_eq!(Cursor::parse(bad), None, "{bad}");
        }
    }

    // The answer as text: a test parses it where it reads it.
    fn after(live: &Path, issue: &str, lines: usize, cursor: &str) -> String {
        let c = Cursor::parse(cursor).expect("a cursor");
        console_of(live, issue, lines, Some(&c)).expect("an answer")
    }

    /// Reading on from `next` gives each whole line once: what the tail left
    /// unfinished comes whole, and at the end nothing more comes.
    #[test]
    fn reading_on_from_next_gives_each_whole_line_once() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-read-on");
        let live = d.path();
        let file = live.join("console-7.txt");
        fs::write(&file, "one\ntwo\nthr").expect("write");
        let first: Value =
            serde_json::from_str(&console_of(live, "7", 10, None).expect("the tail"))
                .expect("json");
        assert_eq!(first["lines"], serde_json::json!(["one", "two", "thr"]));
        assert_eq!(first["next"], "console-7.txt:0:8");
        assert!(first.get("continued").is_none(), "{first}");
        fs::write(&file, "one\ntwo\nthree\nfour\nfi").expect("write");
        let on = serde_json::from_str::<Value>(&after(live, "7", 10, "console-7.txt:0:8"))
            .expect("json");
        assert_eq!(on["lines"], serde_json::json!(["three", "four"]));
        assert_eq!(on["next"], "console-7.txt:0:19");
        assert_eq!(on["continued"], true);
        let end = serde_json::from_str::<Value>(&after(live, "7", 10, "console-7.txt:0:19"))
            .expect("json");
        assert_eq!(end["lines"], serde_json::json!([]));
        assert_eq!(end["next"], "console-7.txt:0:19");
        assert_eq!(end["continued"], true);
    }

    /// The bound counts non-empty lines read forward; `next` stands right
    /// after the last line given, so the next read takes up from there.
    #[test]
    fn reading_on_stops_at_the_bound_and_goes_on_from_there() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-read-on-bound");
        let live = d.path();
        fs::write(live.join("console-7.txt"), "a\n\nb\nc\nd\n").expect("write");
        let one =
            serde_json::from_str::<Value>(&after(live, "7", 2, "console-7.txt:0:0")).expect("json");
        assert_eq!(one["lines"], serde_json::json!(["a", "b"]));
        assert_eq!(one["next"], "console-7.txt:0:5");
        let two =
            serde_json::from_str::<Value>(&after(live, "7", 2, "console-7.txt:0:5")).expect("json");
        assert_eq!(two["lines"], serde_json::json!(["c", "d"]));
        assert_eq!(two["next"], "console-7.txt:0:9");
    }

    /// A cursor that is no place of the file read now starts it over and
    /// says so: another file's name, a byte past the end, a byte inside a
    /// line, and another attempt than the one the file is of.
    #[test]
    fn a_cursor_that_is_no_place_of_the_file_starts_it_over() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-read-on-over");
        let live = d.path();
        fs::write(live.join("console-7.txt"), "new one\nnew two\n").expect("write");
        for cursor in [
            "console-6.txt:0:8",
            "console-7.txt:0:900",
            "console-7.txt:0:3",
            "console-7.txt:1:8",
        ] {
            let a = serde_json::from_str::<Value>(&after(live, "7", 10, cursor)).expect("json");
            assert_eq!(
                a["lines"],
                serde_json::json!(["new one", "new two"]),
                "{cursor}"
            );
            assert_eq!(a["continued"], false, "{cursor}");
            assert_eq!(a["next"], "console-7.txt:0:16", "{cursor}");
        }
        // No file of the issue is no answer, cursor or not.
        let c = Cursor::parse("console-3.txt:0:0").expect("a cursor");
        assert_eq!(console_of(live, "3", 10, Some(&c)), None);
    }

    /// The cursor carries the attempt of the issue's row, running or last,
    /// and 0 when no row gives one the cycle id allows.
    #[test]
    fn next_carries_the_attempt_of_the_issue_row() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-attempt");
        let live = d.path();
        fs::write(live.join("console-7.txt"), "one\n").expect("write");
        for (rows, next) in [
            (
                r#"{"cycles":[{"issue":7,"running":true,"attempt":3}]}"#,
                "console-7.txt:3:4",
            ),
            (
                r#"{"cycles":[],"last":{"issue":7,"running":false,"attempt":2}}"#,
                "console-7.txt:2:4",
            ),
            (
                r#"{"cycles":[{"issue":7,"running":true}]}"#,
                "console-7.txt:0:4",
            ),
            (
                r#"{"cycles":[{"issue":7,"running":true,"attempt":0}]}"#,
                "console-7.txt:0:4",
            ),
            (
                r#"{"cycles":[{"issue":7,"running":true,"attempt":1.5}]}"#,
                "console-7.txt:0:4",
            ),
            (
                r#"{"cycles":[{"issue":7,"running":true,"attempt":"2"}]}"#,
                "console-7.txt:0:4",
            ),
            (
                r#"{"cycles":[{"issue":7,"running":true,"attempt":1000000000}]}"#,
                "console-7.txt:0:4",
            ),
            (
                r#"{"cycles":[{"issue":8,"running":true,"attempt":4}]}"#,
                "console-7.txt:0:4",
            ),
        ] {
            fs::write(live.join("running.json"), rows).expect("write");
            let a: Value =
                serde_json::from_str(&console_of(live, "7", 10, None).expect("the tail"))
                    .expect("json");
            assert_eq!(a["next"], next, "{rows}");
        }
    }

    /// A cursor kept from an earlier cycle of the issue starts the file over,
    /// even when the new cycle has written past its byte and a newline stands
    /// right before it: the file is the same name written again.
    #[test]
    fn a_cursor_from_an_earlier_cycle_starts_the_new_cycle_over() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-read-on-cycle");
        let live = d.path();
        let file = live.join("console-7.txt");
        fs::write(
            live.join("running.json"),
            r#"{"cycles":[{"issue":7,"running":true,"attempt":1}]}"#,
        )
        .expect("write");
        fs::write(&file, "cycle begins\nbuild one\n").expect("write");
        let first: Value =
            serde_json::from_str(&console_of(live, "7", 10, None).expect("the tail"))
                .expect("json");
        assert_eq!(first["next"], "console-7.txt:1:23");
        // Attempt 2 writes the file again, the same opening line, and past
        // byte 23 with a newline at byte 22.
        fs::write(
            live.join("running.json"),
            r#"{"cycles":[{"issue":7,"running":true,"attempt":2}]}"#,
        )
        .expect("write");
        fs::write(&file, "cycle begins\nbuild two\nreview\n").expect("write");
        assert_eq!(fs::read(&file).expect("read")[22], b'\n');
        let on = serde_json::from_str::<Value>(&after(live, "7", 10, "console-7.txt:1:23"))
            .expect("json");
        assert_eq!(on["continued"], false, "{on}");
        assert_eq!(
            on["lines"],
            serde_json::json!(["cycle begins", "build two", "review"])
        );
        assert_eq!(on["next"], "console-7.txt:2:30");
        // The new cycle's own cursor reads on in it.
        let more = serde_json::from_str::<Value>(&after(live, "7", 10, "console-7.txt:2:23"))
            .expect("json");
        assert_eq!(more["continued"], true, "{more}");
        assert_eq!(more["lines"], serde_json::json!(["review"]));
        // The same cycle, now the last row, still reads on.
        fs::write(
            live.join("running.json"),
            r#"{"cycles":[],"last":{"issue":7,"running":false,"attempt":2}}"#,
        )
        .expect("write");
        let ended = serde_json::from_str::<Value>(&after(live, "7", 10, "console-7.txt:2:30"))
            .expect("json");
        assert_eq!(ended["continued"], true, "{ended}");
        assert_eq!(ended["lines"], serde_json::json!([]));
        assert_eq!(ended["ended"], true);
    }

    /// A key opened above the cursor keeps its state into the lines read on,
    /// as it does above the cut of a tail read (#4019).
    #[test]
    fn reading_on_masks_a_key_opened_above_the_cursor() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-read-on-mask");
        let live = d.path();
        let head = "-----BEGIN EC PRIVATE KEY-----\n";
        fs::write(
            live.join("console-7.txt"),
            format!(
                "{head}MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=\n-----END EC PRIVATE KEY-----\nafter\n"
            ),
        )
        .expect("write");
        let a = serde_json::from_str::<Value>(&after(
            live,
            "7",
            10,
            &format!("console-7.txt:0:{}", head.len()),
        ))
        .expect("json");
        assert_eq!(a["continued"], true);
        let text = a["lines"].to_string();
        assert!(!text.contains("MHcCAQEE"), "{text}");
        assert_eq!(a["lines"][2], "after");
    }

    /// The kept lines are masked as a log is, with the one mask of the core:
    /// a name that marks a secret masks the value beside it.
    #[test]
    fn console_of_masks_the_kept_lines() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-of-mask");
        let live = d.path();
        fs::write(
            live.join("console-7.txt"),
            "first\nexport DB_PASSWORD=zyxwvutsrq0123456789abcdef\nlast line\n",
        )
        .expect("write");
        let body = console_of(live, "7", 10, None).expect("the tail");
        assert_eq!(
            body,
            r#"{"ended":true,"issue":"7","lines":["first","export DB_PASSWORD=***","last line"],"name":"console-7.txt","next":"console-7.txt:0:62"}"#
        );
    }

    /// The bound counts non-empty lines: blanks between and after them
    /// take no room of the last 200.
    #[test]
    fn console_of_keeps_the_last_non_empty_lines() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-of-blanks");
        let live = d.path();
        fs::write(live.join("console-7.txt"), "a\n\nb\n\n\n").expect("write");
        let body = console_of(live, "7", 2, None).expect("the tail");
        assert_eq!(
            body,
            r#"{"ended":true,"issue":"7","lines":["a","b"],"name":"console-7.txt","next":"console-7.txt:0:7"}"#
        );
    }

    /// A last line without a final newline is whole and kept; a file with no
    /// bytes at all is no answer, bounded read as it is.
    #[test]
    fn console_of_keeps_the_last_line_without_a_newline_and_refuses_the_empty_file() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-of-newline");
        let live = d.path();
        fs::write(live.join("console-7.txt"), "a\n\nb\n\n\nc").expect("write");
        let body = console_of(live, "7", 2, None).expect("the tail");
        assert_eq!(
            body,
            r#"{"ended":true,"issue":"7","lines":["b","c"],"name":"console-7.txt","next":"console-7.txt:0:7"}"#
        );
        fs::write(live.join("console-7.txt"), "").expect("write empty");
        assert_eq!(
            console_of(live, "7", 10, None),
            None,
            "an empty file keeps nothing"
        );
    }

    /// The bounded read answers exactly as the whole read did, on a file big
    /// enough that the kept lines need more than one backward grow: the same
    /// last 200 non-empty lines, the blanks and the stripped control bytes
    /// filtered alike, the cut first line left out, and every kept line
    /// masked whole. The reference here is the old whole-file rule itself:
    /// it says what must not change.
    #[test]
    fn console_of_of_a_big_file_answers_the_same_as_the_whole_read() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-of-bounded");
        let live = d.path();
        let mut text = String::new();
        // Filler ahead: the whole file stays bigger than the grown windows
        // reach before the keep count is met.
        for i in 0..4000 {
            text.push_str(&format!(
                "filler {i} takes a line of its own and words on\n"
            ));
            if i % 40 == 39 {
                text.push_str("export DB_PASSWORD=zyxwvutsrq0123456789abcdef\n");
            }
        }
        // The kept block: 200 whole non-empty lines of 400 bytes each, plus
        // blanks, control bytes and a multi-byte character, and no final
        // newline. It alone is bigger than one grown window.
        for i in 0..300 {
            if i % 3 == 0 {
                text.push('\n');
            }
            let mut line = format!("row {i} ");
            line.push_str(&"y".repeat(390 - (i % 7)));
            if i % 11 == 5 {
                line.push_str("\u{1}\u{8}");
            }
            if i % 13 == 7 {
                line.push('é');
            }
            if i == 150 {
                line.push_str(" export DB_PASSWORD=zyxwvutsrq0123456789abcdef");
            }
            text.push_str(&line);
            text.push('\n');
        }
        text.push_str(&"z".repeat(400));
        fs::write(live.join("console-7.txt"), &text).expect("write");
        let expected: Vec<String> = sanitized(text.as_bytes())
            .split_inclusive('\n')
            .map(|l| l.trim_end_matches('\n').to_string())
            .filter(|l| !l.is_empty())
            .rev()
            .take(200)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|l| tehas_core::mask::mask(&l))
            .collect();
        assert_eq!(expected.len(), 200, "the block has enough non-empty lines");
        let body = console_of(live, "7", 200, None).expect("the tail");
        let value: Value = serde_json::from_str(&body).expect("the answer prints");
        let kept: Vec<String> = value["lines"]
            .as_array()
            .expect("the lines are an array")
            .iter()
            .map(|l| l.as_str().expect("a line of text").to_string())
            .collect();
        assert_eq!(
            kept, expected,
            "the bounded read keeps what the whole read kept"
        );
        assert!(
            kept.iter().all(|l| !l.contains("zyxwvutsrq")),
            "a kept line is masked whole, never cut and missed"
        );
    }

    /// One line bigger than any window is kept only once the read has it
    /// whole, and is then masked whole.
    #[test]
    fn console_of_keeps_one_giant_line_whole_and_masked() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-of-giant");
        let live = d.path();
        let line = format!(
            "{} export DB_PASSWORD=zyxwvutsrq0123456789abcdef {}",
            "a".repeat(150_000),
            "b".repeat(150_000)
        );
        fs::write(live.join("console-7.txt"), &line).expect("write");
        let body = console_of(live, "7", 1, None).expect("the tail");
        let value: Value = serde_json::from_str(&body).expect("the answer prints");
        let kept = value["lines"][0].as_str().expect("one line");
        assert_eq!(kept, tehas_core::mask::mask(&line));
        assert!(!kept.contains("zyxwvutsrq"));
    }
}
