//! The console file of an issue, as `tehas console` answers it: the file the
//! cycle rows of live/running.json name, its last lines, and the place a
//! reader reads on from. No network, no settings, and nothing is written.
//!
//! running.json is written by the store's live writer. A key the file does not
//! write reads as JSON null, and every string is cleaned of control characters.

use serde::de::{Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// A JSON value read from a file, kept as the JSON text it came in with, with
/// the control characters out of every string in it and tab kept.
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

impl Echo {
    fn of(text: String) -> Echo {
        Echo(Clean(text))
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

    fn is_null(&self) -> bool {
        self.0.text() == "null"
    }

    fn is_false(&self) -> bool {
        self.0.text() == "false"
    }

    fn is_true(&self) -> bool {
        self.0.text() == "true"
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
/// not write.
#[derive(Debug, Clone, Default)]
struct Row {
    attempt: Echo,
    console: Echo,
    issue: Echo,
    running: Maybe,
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
            cycles: m.maybe("cycles"),
            last: m.maybe("last"),
        })
    }
}

/// What a cycle's row says of its console file.
struct Brief {
    /// The cycle's attempt, which a cursor is tied to.
    attempt: Echo,
    console: Echo,
    issue: Echo,
}

fn brief(row: &Row) -> Brief {
    Brief {
        attempt: row.attempt.clone(),
        console: row.console.clone(),
        issue: row.issue.clone(),
    }
}

/// The cycles of running.json: one file with every cycle, or the older shape
/// of one cycle running or the last one.
struct Cycle {
    cycles: Vec<Brief>,
    last: Option<Brief>,
}

fn cycle(path: &Path) -> Option<Cycle> {
    let file: Row = serde_json::from_str(&sanitized(&fs::read(path).ok()?)).ok()?;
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
/// line is whole. The read is masked whole before the cut, so a key opened
/// above the cut keeps its state into the kept lines (#4019).
///
/// With the lines, the byte just past the file's last newline as it was read:
/// where a reader reads on from. A last line still without its newline is kept
/// here, and starts at that byte, so a reader that reads on gets it again
/// whole.
fn tail_read(live: &Path, name: &str, lines: usize) -> Option<(Vec<String>, u64)> {
    if !plain(name) {
        return None;
    }
    // The mask below goes by it.
    tehas_core::served::account()?;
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
    let all: Vec<String> = text
        .split_inclusive('\n')
        .map(|l| l.trim_end_matches('\n').to_string())
        .collect();
    let kept: Vec<String> = tehas_core::mask::mask_lines(&all)
        .0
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
    // The mask below goes by it.
    tehas_core::served::account()?;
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
/// it, read by the tail rule above. Each kept line is masked as a log is,
/// with the one mask of the core that the MCP's factory_console uses too. With
/// `after`, the lines that follow that place instead, read forward (`read_on`),
/// and whether they continue it. `next` is where a reader reads on from. The
/// object as the command prints it, without the leading `api` field, which the
/// command puts first. None when no file of that name can be read.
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
            let (kept, next) = tail_read(live, &name, lines)?;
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

/// What `tehas console` answers: the file and its lines, with where a reader
/// reads on from, and with `--after` whether the lines continue it.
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

#[cfg(test)]
mod tests {
    use super::*;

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
        let not: Echo = serde_json::from_str("5").expect("echo");
        assert!(not.members().is_empty());
        assert_eq!(not.number(), Some(5.0));
        assert_eq!(not.as_text(), "5");
    }

    #[test]
    fn the_old_shape_of_one_running_cycle_is_one_row() {
        let d = tehas_core::testdir::TestDir::new("snapshot-cycle-old");
        let p = d.join("running.json");
        fs::write(
            &p,
            r#"{"issue":7,"running":true,"status":"working","step":"build"}"#,
        )
        .expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert!(c.last.is_none());
        assert_eq!(c.cycles.len(), 1);
        assert_eq!(c.cycles[0].issue.0.text(), "7");
        // A key the file does not write reads as null.
        assert_eq!(c.cycles[0].console.0.text(), "null");
        fs::write(&p, r#"{"running":false,"issue":7}"#).expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert_eq!(c.cycles.len(), 0);
        let last = c.last.expect("the last one");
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
        assert_eq!(c.cycles[0].issue.0.text(), "3");
        assert_eq!(c.cycles[1].issue.0.text(), "null");
        fs::write(&p, r#"{"cycles": null}"#).expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert_eq!(c.cycles.len(), 0);
        assert!(c.last.is_none());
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
    }

    /// The last of a repeated key wins, as it did when the whole file was
    /// read into a map: the answer is the value the parser kept.
    #[test]
    fn the_last_of_a_repeated_key_wins_as_the_map_kept_it() {
        let d = tehas_core::testdir::TestDir::new("snapshot-repeat");
        let p = d.join("running.json");
        fs::write(
            &p,
            r#"{"issue":1,"issue":2,"running":false,"running":true}"#,
        )
        .expect("write");
        let c = cycle(&p).expect("the cycle file");
        assert_eq!(c.cycles.len(), 1);
        assert_eq!(c.cycles[0].issue.0.text(), "2");
    }

    /// The answer of `tehas console`: the row of the issue named, the last
    /// one, or the fallback file, by the one tail rule. The object prints
    /// without `api`, which the command puts first.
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

    /// The tail bound keeps the last lines, and a name that is not a plain
    /// file name is no answer, whatever the row says.
    #[test]
    fn console_of_keeps_the_last_lines_and_refuses_a_tricky_name() {
        let d = tehas_core::testdir::TestDir::new("snapshot-console-of-bounds");
        let live = &d.path().join("shown");
        fs::create_dir(live).expect("mkdir");
        fs::write(live.join("console-7.txt"), "a\nb\nc\nd\n").expect("write");
        let body = console_of(live, "7", 2, None).expect("the tail");
        assert_eq!(
            body,
            r#"{"ended":true,"issue":"7","lines":["c","d"],"name":"console-7.txt","next":"console-7.txt:0:8"}"#
        );
        // Files that stand where such names point, so a name that is opened
        // answers.
        for file in ["../escape", ".hidden", "sub/dir.txt"] {
            let file = live.join(file);
            fs::create_dir_all(file.parent().unwrap()).expect("mkdir");
            fs::write(file, "must not appear\n").expect("write");
        }
        for name in ["console 7.txt", "con$sole"] {
            fs::write(live.join(name), "must not appear\n").expect("write");
        }
        for name in [
            "../escape",
            "..",
            "",
            ".hidden",
            "sub/dir.txt",
            "console 7.txt",
            "con$sole",
        ] {
            fs::write(
                live.join("running.json"),
                format!(r#"{{"cycles":[{{"issue":7,"running":true,"console":"{name}"}}]}}"#),
            )
            .expect("write");
            assert_eq!(console_of(live, "7", 10, None), None, "the name {name:?}");
        }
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
