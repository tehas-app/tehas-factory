//! `factory_log`: one log file of one session, masked, plain in pieces or
//! whole gzipped, and `factory_search`: the search over those logs.
//!
//! The logs directory also holds the host's own logs. A file is opened only
//! by a name the session's snapshot line holds, or for a running cycle a name
//! the stamp rule of `tehas_core::snapshot` builds, after that name matches
//! the one pattern its word allows for the session's kind and issue. A caller
//! never gives a path, and the search opens no file the snapshot does not
//! name.

use crate::args::{Arg, Args, Shape};
use crate::error::{self, Absent, BadSource, Fault, ReadError, SourceFile};
use crate::sessions;
use crate::snapshot::{LogRow, Row, SearchResume, Session, Snapshot};
use crate::tools::{self, Dirs, Output};
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::{json, Map, Value};
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, Take, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
pub use tehas_core::file::base64;
use tehas_core::mask::mask;
use tehas_core::snapshot::{log_names, running_log_files};

/// A larger file is not served.
pub const LOG_MAX: u64 = 16 * 1024 * 1024;
/// Nor is one of more lines than this.
pub const LINES_MAX: usize = 1_000_000;
/// The most of a log a plain call returns, and the default.
pub const PLAIN_MAX: u64 = tehas_core::file::READ_BOUND;
/// Logs sent at the same time. Each holds a whole masked file in memory.
pub const LOGS_AT_ONCE: usize = 2;
/// The shortest and longest text a search asks for: a shorter one matches too
/// much of a log to be worth reading it for, and a longer one is a quote, not
/// a search.
const TEXT_MIN: usize = 3;
const TEXT_MAX: usize = 200;
/// The most lines one search answer holds, and the default.
pub const MATCHES_MAX: u64 = 200;
/// The most bytes one search reads through, and the default.
pub const SEARCH_BYTES_MAX: u64 = 8 * 1024 * 1024;
/// The most a match's line is cut to, in characters. A transcript line is
/// long, and an answer of whole lines would be the log again.
const MATCH_LINE: usize = 400;
/// The most a `factory_search` answer holds, and the default. `limit` of the
/// tool may ask for fewer; the search of the rest answers with what is left.
const DEFAULT_LIMIT: u64 = 50;
/// The largest issue number: the most digits a session id holds.
/// The most session ids one `factory_search` is given.
const IDS_MAX: usize = 50;
/// The bytes one `factory_search` call reads through. The tool always asks
/// with it: `bytes` is not an argument of the tool, so a caller cannot trade
/// memory for reach.
const CALL_BYTES: u64 = SEARCH_BYTES_MAX;

pub const WORDS: [&str; 7] = [
    "transcript",
    "err",
    "preflight",
    "console",
    "result",
    "dispatch",
    "progress",
];
const WORK: [&str; 6] = [
    "transcript",
    "err",
    "preflight",
    "console",
    "result",
    "dispatch",
];
const PLAN: [&str; 3] = ["progress", "result", "dispatch"];

/// A log of a session, as the snapshot names it: the word of `WORDS` it was
/// written as, the one file name the snapshot's line holds for it, and where to
/// start reading it, in masked bytes - 0, or the `offset` of the record's
/// `searchResume` of this word.
struct LogFile<'a> {
    word: &'static str,
    name: &'a str,
    offset: u64,
}

/// Where the reading of one log got to, as a search gives it back in `next`:
/// the session it was reading, the word of the log and the offset, in masked
/// bytes, of the rest - the one number that says where both the search and
/// `factory_log` read on. Give it back as that record's `searchResume`.
#[derive(Debug, PartialEq, Eq)]
pub struct Resume<'a> {
    pub id: &'a str,
    pub word: &'a str,
    pub offset: u64,
}

/// Refuses a session that lists two logs of one word.
fn each_once(id: &str, listed: &[LogRow]) -> Result<(), ReadError> {
    let mut seen: Vec<&str> = listed.iter().filter_map(LogRow::word).collect();
    seen.sort_unstable();
    match seen.windows(2).find(|p| p[0] == p[1]) {
        Some(p) => Err(SourceFile::Runs.bad(Fault::LogTwice {
            id: id.to_string(),
            word: p[0].to_string(),
        })),
        None => Ok(()),
    }
}

/// Whether `logs_of` gives every log that the record of `s` lists. It passes over
/// an entry with no word, or with one its kind does not have.
fn lists_served_logs(s: &Session) -> bool {
    let words = words_of(s.text("kind").unwrap_or(""));
    let served = |l: &LogRow| l.word().is_some_and(|w| words.contains(&w));
    s.logs_read() && s.logs().iter().all(served)
}

/// Whether a record is of `issue`. None when it does not say so in a way that can
/// be read: then it may be.
fn is_of(s: Option<&Session>, issue: u64) -> Option<bool> {
    Some(s?.whole("issue")? == issue)
}

/// The logs of one session that the tool serves: the words its kind has, each
/// once, with a name its pattern allows. A word the snapshot lists twice, or
/// under a name it does not allow, answers as the reader of one log does: a
/// file error that names the snapshot or the word, never the bad name.
fn logs_of(s: &Session) -> Result<Vec<LogFile<'_>>, ReadError> {
    let id = s.text("id").unwrap_or("");
    let kind = s.text("kind").unwrap_or("");
    let issue = match (words_of(kind), s.whole("issue").filter(|n| *n > 0)) {
        (w, Some(n)) if !w.is_empty() && id.starts_with(&format!("{kind}-{n}-")) => n,
        _ => return Err(SourceFile::Runs.bad(Fault::Unplaced { id: id.to_string() })),
    };
    let listed = s.logs();
    each_once(id, listed)?;
    let mut out = Vec::new();
    for word in words_of(kind) {
        let Some(entry) = listed.iter().find(|l| l.word() == Some(*word)) else {
            continue;
        };
        let name = entry.name().unwrap_or("");
        if !name_ok(kind, issue, word, name) {
            return Err(SourceFile::RunLog(word).bad(Fault::LogName));
        }
        out.push(LogFile {
            word,
            name,
            offset: 0,
        });
    }
    Ok(out)
}

static LOGS: AtomicUsize = AtomicUsize::new(0);

/// Held while a log is read and masked, which is done for one log at a time.
static MASKING: Mutex<()> = Mutex::new(());

/// The turn at the mask, waited for. One that panicked with it has given it back.
fn turn() -> MutexGuard<'static, ()> {
    MASKING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// For the tests: a log is masked under the turn, and not read under it alone.
#[cfg(test)]
fn has_turn() {
    use std::sync::TryLockError::WouldBlock;
    assert!(matches!(MASKING.try_lock(), Err(WouldBlock)), "no turn");
}

/// One of the logs being sent. Dropping it frees the place, so it is held
/// until the answer is written.
#[derive(Debug)]
pub struct LogGuard(());

impl Drop for LogGuard {
    fn drop(&mut self) {
        LOGS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A place to send a log, or None when `LOGS_AT_ONCE` are being sent.
pub fn acquire() -> Option<LogGuard> {
    // compare_exchange in a loop, not fetch_update: the latter is renamed
    // try_update and deprecated in newer compilers, and this crate's MSRV
    // predates the rename. The loop retries while a place is free, so a lost
    // race with another caller does not give up a place.
    loop {
        let current = LOGS.load(Ordering::SeqCst);
        if current >= LOGS_AT_ONCE {
            return None;
        }
        if LOGS
            .compare_exchange(current, current + 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            return Some(LogGuard(()));
        }
    }
}

fn words_of(kind: &str) -> &'static [&'static str] {
    match kind {
        "work" => &WORK,
        "plan" => &PLAN,
        _ => &[],
    }
}

/// Whether `name` is the one file name `word` allows for a session of `kind`
/// and `issue`: `<kind>-<issue>-<6 digits>-<6 digits><suffix>`, or
/// `dispatch-<kind>-<issue>.log`. The names are a closed set of literal
/// shapes, so they are matched as text: a search calls this for every log of
/// every session it reads, and a pattern compiled on each call was most of the
/// cost of the check.
pub(crate) fn name_ok(kind: &str, issue: u64, word: &str, name: &str) -> bool {
    let suffix = match (kind, word) {
        ("work", "transcript") | ("plan", "progress") => ".jsonl",
        ("work", "err") => ".jsonl.err",
        ("work", "preflight") => ".jsonl.preflight",
        ("work", "console") => ".jsonl.console",
        ("work", "result") => ".jsonl.result.json",
        ("plan", "result") => ".json",
        ("work" | "plan", "dispatch") => {
            return name
                .strip_prefix("dispatch-")
                .and_then(|r| r.strip_prefix(kind))
                .and_then(|r| r.strip_prefix('-'))
                .and_then(|r| r.strip_suffix(".log"))
                .is_some_and(|n| is_issue(n, issue));
        }
        _ => return false,
    };
    let Some(rest) = name.strip_prefix(kind).and_then(|r| r.strip_prefix('-')) else {
        return false;
    };
    let Some((n, rest)) = rest.split_once('-') else {
        return false;
    };
    let Some(stamp) = rest.strip_suffix(suffix) else {
        return false;
    };
    let b = stamp.as_bytes();
    is_issue(n, issue)
        && b.len() == 13
        && b[6] == b'-'
        && b[..6].iter().chain(&b[7..]).all(u8::is_ascii_digit)
}

/// Whether `n` is `issue` written as the names write it: decimal digits only,
/// no sign and no leading zero.
fn is_issue(n: &str, issue: u64) -> bool {
    !n.is_empty()
        && n.bytes().all(|c| c.is_ascii_digit())
        && (n == "0" || !n.starts_with('0'))
        && n.parse() == Ok(issue)
}

/// What stands at `path` to read, and no link. A pipe that was put there since the
/// look would hold the opening until somebody writes.
fn open_at_once(path: &Path) -> std::io::Result<File> {
    let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
    File::options()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(path)
}

/// A plain file of at most `max` bytes, never one through a link, and its
/// size.
pub(crate) fn open_plain(path: &Path, max: u64) -> Result<(std::fs::File, u64), Fault> {
    let meta = std::fs::symlink_metadata(path).map_err(Fault::opening)?;
    if !meta.file_type().is_file() {
        return Err(Fault::NotPlain);
    }
    if meta.len() > max {
        return Err(Fault::TooLarge);
    }
    let f = open_at_once(path).map_err(|_| Fault::Unreadable)?;
    // The file opened is the one checked, not a link put in its place since.
    let opened = f.metadata().map_err(|_| Fault::Unreadable)?;
    if opened.dev() != meta.dev() || opened.ino() != meta.ino() || !opened.is_file() {
        return Err(Fault::Replaced);
    }
    Ok((f, meta.len()))
}

/// A log that is served, from its start, and its size: every reader of a whole log
/// opens it here, where its bytes and lines are counted before one is kept. It
/// ends where the count ended, also when the file grows meanwhile.
fn open_log(path: &Path) -> Result<(BufReader<Take<File>>, u64), Fault> {
    let (mut f, _) = open_plain(path, LOG_MAX)?;
    let size = counted(&mut f)?;
    f.rewind().map_err(|_| Fault::Unreadable)?;
    Ok((BufReader::new(f.take(size)), size))
}

/// The bytes of `log`, or the bound that it passes.
fn counted(log: &mut impl Read) -> Result<u64, Fault> {
    let mut held = [0; 64 * 1024];
    let (mut size, mut lines) = (0u64, 0usize);
    loop {
        let n = match log.read(&mut held) {
            Ok(0) => return Ok(size),
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(Fault::Unreadable),
        };
        size += n as u64;
        lines += held[..n].iter().filter(|c| **c == b'\n').count();
        if size > LOG_MAX {
            return Err(Fault::TooLarge);
        }
        // The one without an end counts too.
        if lines + usize::from(held[n - 1] != b'\n') > LINES_MAX {
            return Err(Fault::TooManyLines);
        }
    }
}

/// The file masked, its lines masked as one whole by the core's line rule.
/// Only a plain file of at most `LOG_MAX` bytes is read, never one through
/// a link.
pub fn masked(path: &Path) -> Result<String, Fault> {
    masked_upto(path, u64::MAX).map(|(text, _)| text)
}

/// The masked text of the file from its start. The bounded file is read
/// whole and its lines are masked together, so a private key that takes
/// several lines is muted even when the answer stops in the middle of it:
/// a head of the file is the same bytes as the head of the whole masked
/// text, and a footer below the cut retro-mutes its own segment into the
/// head. The head keeps whole masked lines until it passes `upto` bytes,
/// the line that passes it kept in full. The second value is the size of the
/// whole masked text, whatever the head holds of it.
pub fn masked_upto(path: &Path, upto: u64) -> Result<(String, u64), Fault> {
    let _turn = turn();
    let (mut whole, len) = open_log(path)?;
    let mut bytes = Vec::new();
    whole
        .read_to_end(&mut bytes)
        .map_err(|_| Fault::Unreadable)?;
    // The lines as the file holds them, the newline kept apart: the one
    // line rule of the core masks them together, and the head is put
    // back line by line.
    let (mut lines, mut ends) = (Vec::new(), Vec::new());
    let mut rest = bytes.as_slice();
    while !rest.is_empty() {
        match rest.iter().position(|&c| c == b'\n') {
            Some(i) => {
                lines.push(String::from_utf8_lossy(&rest[..i]).into_owned());
                ends.push(true);
                rest = &rest[i + 1..];
            }
            None => {
                lines.push(String::from_utf8_lossy(rest).into_owned());
                ends.push(false);
                break;
            }
        }
    }
    #[cfg(test)]
    has_turn();
    let masked = tehas_core::mask::mask_lines(&lines).0;
    let newlines = ends.iter().filter(|e| **e).count();
    let size = (masked.iter().map(String::len).sum::<usize>() + newlines) as u64;
    let mut out = String::with_capacity(len.min(upto.saturating_add(1)) as usize);
    for (i, line) in masked.iter().enumerate() {
        out.push_str(line);
        if ends[i] {
            out.push('\n');
        }
        if out.len() as u64 > upto {
            break;
        }
    }
    Ok((out, size))
}

/// The shape of a tool of `tools::list`: name, description, the two schemas.
fn described(name: &str, description: &str, input: Value, output: Value) -> Value {
    json!({"name": name, "description": description, "inputSchema": input, "outputSchema": output})
}

pub fn tool() -> Value {
    let int = |desc: &str| json!({"type": "integer", "description": desc});
    let text = |desc: &str| json!({"type": "string", "description": desc});
    json!({
        "name": "factory_log",
        "description": "One log file of a session of the last 30 days, or of a running cycle, masked. Give id, a session id, or issue for the logs of that issue's running cycle. A running cycle's id, work-<issue>-<startedAt>, names it only while it runs; once it ends, find its session in factory_sessions. Plain: text from offset, at most bytes, 1 MiB at most; follow next for the rest. gzip: the whole masked file compressed, as an embedded application/gzip resource. Work sessions have transcript, err, preflight, console, result and dispatch; planning sessions have progress, result and dispatch. dispatch is per issue and holds every run of it. Files over 16 MiB or of more than 1,000,000 lines are not served.",
        "inputSchema": {"type": "object", "properties": {
            "id": {"type": "string", "pattern": sessions::ID.as_str(), "description": "The session id from factory_sessions. Give this or issue."},
            "issue": {"type": "integer", "minimum": 1, "maximum": tools::ISSUE_MAX, "description": "An issue with a running cycle: that cycle's logs. Give this or id."},
            "file": {"type": "string", "enum": WORDS, "description": "Which log, a word factory_session lists."},
            "gzip": {"type": "boolean", "description": "The whole file gzipped. Not with offset or bytes."},
            "offset": {"type": "integer", "minimum": 0, "description": "Where to start, in bytes of the masked text. 0 without it."},
            "bytes": {"type": "integer", "minimum": 1, "maximum": PLAIN_MAX, "description": "How many bytes of masked text, 1 MiB without it."},
        }, "required": ["file"], "additionalProperties": false},
        "outputSchema": {"type": "object", "properties": {
            "api": int("The API version, 1."),
            "id": text("The session id, or of a running cycle work-<issue>-<startedAt>, which names it only while it runs."),
            "file": text("The word."),
            "size": int("The size in bytes of the whole masked file at this read, also when the answer is a piece of it."),
            "offset": int("Plain: where the text starts, at the start of a character."),
            "next": int("Plain: the offset of the rest. Left out at the end."),
            "text": text("Plain: the masked text."),
            "gzipBytes": int("gzip: the size of the compressed file."),
        }, "required": ["api"]},
    })
}

fn arr(item: Value, desc: &str) -> Value {
    json!({"type": "array", "description": desc, "items": item})
}

/// `factory_search`, for `tools::list`: the matches of the logs of the
/// sessions one call names, and, when the reading stopped early, the place it
/// stopped at. The answer's two words, `id` for the session and `file` for the
/// log, are the words of `Found` - `word` for the reader of one log, `file` for
/// the caller, who asks for a log by that word. Of a session the search read,
/// the offset of a match is one to give `factory_log` for that log, and the
/// `next` of an answer that stopped is where its reading got to.
pub fn search_tool() -> Value {
    let int = |desc: &str| json!({"type": "integer", "description": desc});
    let text = |desc: &str| json!({"type": "string", "description": desc});
    described(
        "factory_search",
        "The lines of the masked logs of the last 30 days that hold a fixed string, of one issue's sessions or of sessions named by id: not a pattern, and not a regular expression. Each match names its session, its log by word, the line cut to 400 characters, and its offset in masked bytes, which is one to give factory_log. When the answer stops early it gives next, the session, the word and the offset of the rest; read on with that session's logs. The logs behind that one were not searched. A search that comes to a file over 16 MiB or of more than 1,000,000 lines is refused, and two logs are sent at a time, as for factory_log.",
        json!({"type": "object", "properties": {
            "text": {"type": "string", "minLength": TEXT_MIN, "maxLength": TEXT_MAX, "description": "The fixed string a line must contain, 3 to 200 characters. One with a line break is refused."},
            "issue": {"type": "integer", "minimum": 1, "maximum": tools::ISSUE_MAX, "description": "The issue whose sessions to search. Give this or ids."},
            "ids": {"type": "array", "items": {"type": "string", "pattern": sessions::ID.as_str()}, "maxItems": IDS_MAX, "description": "The sessions to search, at most 50 ids from factory_sessions. Give this or issue."},
            "files": {"type": "array", "items": {"type": "string", "enum": WORDS}, "description": "Only these logs, by word. All the logs of each session without it."},
            "limit": {"type": "integer", "minimum": 1, "maximum": MATCHES_MAX, "description": "How many matches to return, from 1 to 200. 50 without it."},
        }, "required": ["text"], "additionalProperties": false}),
        json!({"type": "object", "properties": {
            "api": int("The API version, 1."),
            "days": int("The days the snapshot covers."),
            "stale": {"type": "boolean", "description": "True when the snapshot is more than ten minutes old."},
            "sessions": int("How many sessions the search read."),
            "matches": arr(
                json!({"type": "object", "properties": {
                    "id": text("The session the line was read from."),
                    "file": text("The word of its log."),
                    "offset": int("Where the line starts, in masked bytes: one to give factory_log."),
                    "line": text("The line, cut to 400 characters, with its newline."),
                }}),
                "The matches, in the order the sessions were read.",
            ),
            "whole": {"type": "boolean", "description": "True when the search read to the end of all the logs asked for, so no line was left unread. Then there is no next. False when it stopped at its limit of matches or of bytes, or when the snapshot has a record that cannot be read and may be a session of the issue, or that lists a log in a way that cannot be read. It speaks of the logs that are there: it is also true when there was none to read, as for an issue with no session, or for a run whose logs were deleted after 7 days. A cycle that still runs is not searched. False without next: search fewer sessions or files, or read the logs with factory_log."},
            "next": json!({"type": "object", "description": "Where the reading stopped: the rest of that session's log follows from there.", "properties": {
                "id": text("The session it stopped in."),
                "file": text("The word of its log."),
                "offset": int("Where the rest starts, in masked bytes."),
            }}),
        }, "required": ["api"]}),
    )
}

/// What a call of `factory_log` names: a session by its id, or the running
/// cycle of an issue.
#[derive(Debug)]
enum Asked {
    Id(String),
    Issue(u64),
}

fn asked(args: &Args) -> Result<Asked, ReadError> {
    match (args.get("id"), args.get("issue")) {
        (Arg::Absent, Arg::Absent) => Err(error::choice(&["id", "issue"], "give id or issue")),
        (Arg::Absent, v) => tools::issue_arg("issue", &v).map(|n| Asked::Issue(u64::from(n))),
        (v, Arg::Absent) => {
            let id = v.text().ok_or_else(error::session_id_text)?;
            if !sessions::ID.is_match(id) {
                return Err(error::session_id());
            }
            Ok(Asked::Id(id.to_string()))
        }
        _ => Err(error::choice(
            &["id", "issue"],
            "give id or issue, not both",
        )),
    }
}

/// The session a call names, and why its logs could not be looked for.
type Named = (Session, Option<BadSource>);

/// The running cycle of `issue` as `live/running.json` has it, started at
/// `started` when that is given, as a record of the snapshot's shape. Its logs
/// are found by the stamps of their names. Its id is built from the store's
/// start and names the running cycle only: the session the run becomes when
/// it ends has an id built from the supervisor's start, which is later. The
/// inner error is that no cycle of the issue is running, with why the file
/// could not say so itself; a cycle the store marked lost is not running.
/// Beside the session stands why its logs could not be looked for.
fn running(
    dirs: &Dirs,
    issue: u64,
    started: Option<i64>,
) -> Result<Result<Named, Option<BadSource>>, ReadError> {
    let file = sessions::live::<sessions::Running>(dirs, "running.json")?;
    let Some(t) = file
        .read
        .cycles
        .list()
        .iter()
        .filter(|c| c.issue.whole() == Some(issue) && c.running.get() == Some(&true))
        .filter_map(|c| c.started_at.count())
        .find(|t| started.is_none_or(|s| s == *t))
    else {
        return Ok(Err(file.unread));
    };
    let names = log_names(&dirs.logs);
    let found = running_log_files(&dirs.logs, &names, "work", issue as i64, t, tools::now());
    let logs = found
        .into_iter()
        .map(|(word, name, bytes)| LogRow::found(word, name, bytes))
        .collect();
    // A folder that does not open gives no names, as an empty one does.
    let unread = std::fs::read_dir(&dirs.logs).err().map(|e| BadSource {
        file: SourceFile::LogDir,
        fault: Fault::opening(e),
    });
    Ok(Ok((Session::running_cycle(issue, t, logs), unread)))
}

/// The session a call names: by id the snapshot's, else a running cycle that
/// has that id; by issue its running cycle. A snapshot that is not written or
/// cannot be read does not hide a running cycle: its error is the answer only
/// when no running cycle has the id.
fn session_of(dirs: &Dirs, asked: &Asked) -> Result<Named, ReadError> {
    match asked {
        &Asked::Issue(n) => {
            running(dirs, n, None)?.map_err(|unread| Absent::Cycle { issue: n }.unless(unread))
        }
        Asked::Id(id) => {
            let found = Snapshot::open(&dirs.sessions, tools::now())
                .and_then(|snap| sessions::find(&snap, id));
            let missing = match found {
                Ok(s) => return Ok((s, None)),
                Err(e) => e,
            };
            let mut parts = id.split('-');
            let (kind, issue, t) = (parts.next(), parts.next(), parts.next());
            match (
                kind,
                issue.and_then(|n| n.parse().ok()),
                t.and_then(|t| t.parse().ok()),
            ) {
                (Some("work"), Some(n), Some(t)) => {
                    running(dirs, n, Some(t))?.map_err(|unread| missing.unless(unread))
                }
                _ => Err(missing),
            }
        }
    }
}

/// What `factory_log` takes: the session or the running cycle, the log of
/// it by its word, and the part of the file to send.
#[derive(Debug)]
pub struct LogArgs {
    asked: Asked,
    word: &'static str,
    gzip: bool,
    offset: u64,
    bytes: u64,
}

/// The word of `WORDS` that `given` is.
fn log_word(given: &str) -> Option<&'static str> {
    WORDS.into_iter().find(|w| *w == given)
}

impl LogArgs {
    pub(crate) fn read(args: &Args) -> Result<Self, ReadError> {
        let asked = asked(args)?;
        let word = match args.get("file").text().and_then(log_word) {
            Some(w) => w,
            _ => return Err(error::one_of("file", &WORDS)),
        };
        let gzip = match args.get("gzip") {
            Arg::Absent => false,
            Arg::Flag(b) => b,
            _ => return Err(error::value("gzip", "is true or false")),
        };
        if gzip && (!args.get("offset").is_absent() || !args.get("bytes").is_absent()) {
            return Err(error::choice(
                &["gzip", "offset", "bytes"],
                "offset and bytes are for plain reads, not gzip",
            ));
        }
        Ok(LogArgs {
            asked,
            word,
            gzip,
            offset: offset_of(args)?,
            bytes: bytes_of(args, 1)?,
        })
    }

    /// The log `file` of the run `id`, as an address of the read interface
    /// names it.
    pub(crate) fn of_address(id: &str, file: &str) -> Result<Self, ReadError> {
        LogArgs::read(&Args::from(json!({"id": id, "file": file})))
    }

    /// The part of it that is asked for there. With 0 bytes that is its size
    /// alone.
    pub(crate) fn part(self, args: &Args) -> Result<Self, ReadError> {
        Ok(LogArgs {
            offset: offset_of(args)?,
            bytes: bytes_of(args, 0)?,
            ..self
        })
    }
}

fn offset_of(args: &Args) -> Result<u64, ReadError> {
    match args.get("offset") {
        Arg::Absent => Ok(0),
        v => v
            .whole()
            .ok_or_else(|| error::value("offset", "is an integer of at least 0")),
    }
}

fn bytes_of(args: &Args, least: u64) -> Result<u64, ReadError> {
    match args.get("bytes") {
        Arg::Absent => Ok(PLAIN_MAX),
        v => v
            .whole()
            .filter(|n| (least..=PLAIN_MAX).contains(n))
            .ok_or_else(|| error::range("bytes", PLAIN_MAX)),
    }
}

pub(crate) fn call(dirs: &Dirs, args: &LogArgs) -> Result<(Output, LogGuard), ReadError> {
    let place = acquire().ok_or(ReadError::Busy)?;
    Ok((find(dirs, args)?.read()?, place))
}

/// The log that a call names, found and not yet opened, and the part of it to
/// give.
pub(crate) struct Log {
    id: String,
    word: &'static str,
    path: PathBuf,
    gzip: bool,
    offset: u64,
    bytes: u64,
}

pub(crate) fn find(dirs: &Dirs, args: &LogArgs) -> Result<Log, ReadError> {
    let LogArgs {
        ref asked,
        word,
        gzip,
        offset,
        bytes,
    } = *args;

    let (s, logs_unread) = session_of(dirs, asked)?;
    let id = s.text("id").unwrap_or("");
    let kind = s.text("kind").unwrap_or("");
    let issue = s.whole("issue").filter(|n| *n > 0);
    let (words, issue) = match (words_of(kind), issue) {
        (w, Some(n)) if !w.is_empty() && id.starts_with(&format!("{kind}-{n}-")) => (w, n),
        _ => return Err(ReadError::Unplaced),
    };
    let listed = s.logs();
    // Two files under one word would be two runs' logs: neither is served.
    each_once(id, listed)?;
    let entry = listed
        .iter()
        .find(|l| l.word() == Some(word))
        .filter(|_| words.contains(&word));
    let Some(entry) = entry else {
        let logs = words
            .iter()
            .copied()
            .filter(|w| listed.iter().any(|l| l.word() == Some(*w)))
            .collect();
        return Err(Absent::Log { word, logs }.unless(logs_unread));
    };
    let name = entry.name().unwrap_or("");
    if !name_ok(kind, issue, word, name) {
        return Err(SourceFile::RunLog(word).bad(Fault::LogName));
    }
    Ok(Log {
        id: id.to_string(),
        word,
        path: dirs.logs.join(name),
        gzip,
        offset,
        bytes,
    })
}

impl Log {
    /// The id of the run it is of.
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn word(&self) -> &'static str {
        self.word
    }

    /// The file read and masked whole, and then the part taken out.
    pub(crate) fn read(&self) -> Result<Output, ReadError> {
        let Log {
            ref id,
            word,
            ref path,
            gzip,
            offset,
            bytes,
        } = *self;
        // A plain read answers only its piece, and a few bytes more: `piece`
        // moves the start and the end on by at most a character, and a text
        // that holds a byte past the piece is one with a `next`. The reading
        // itself is the whole bounded file: it reads and masks all of it, so
        // on a 16 MiB log the mask covers all 16 MiB and LOG_MAX is what
        // bounds the work; the answer stays the piece.
        let upto = if gzip {
            u64::MAX
        } else {
            offset.saturating_add(bytes).saturating_add(8)
        };
        let unread = |fault| SourceFile::RunLog(word).bad(fault);
        let (text, size) = masked_upto(path, upto).map_err(unread)?;

        let mut out = Map::new();
        out.insert("api".into(), json!(1));
        out.insert("id".into(), json!(id));
        out.insert("file".into(), json!(word));
        out.insert("size".into(), json!(size));
        if gzip {
            let mut z = GzEncoder::new(Vec::new(), Compression::default());
            z.write_all(text.as_bytes())
                .map_err(|_| unread(Fault::Uncompressed))?;
            drop(text);
            let z = z.finish().map_err(|_| unread(Fault::Uncompressed))?;
            out.insert("gzipBytes".into(), json!(z.len()));
            let blob = Output::Blob {
                meta: Value::Object(out),
                uri: format!("tehas://sessions/{id}/{word}.gz"),
                mime: "application/gzip",
                blob: base64(&z),
            };
            return Ok(blob);
        }
        if offset > size {
            return Err(ReadError::PastEnd { size });
        }
        let (start, end) = piece(&text, offset as usize, bytes as usize);
        // A piece is never empty before the end. With 0 bytes nothing of the text
        // is asked for, so there is nothing to read on either.
        let end = if bytes == 0 { start } else { end };
        out.insert("offset".into(), json!(start));
        if bytes > 0 && end < text.len() {
            out.insert("next".into(), json!(end));
        }
        out.insert("text".into(), json!(&text[start..end]));
        Ok(Output::Json(Value::Object(out)))
    }
}

/// What `factory_search` takes: the text, the sessions to read by their
/// issue or their ids, the logs of each by word, and the most matches.
#[derive(Debug)]
pub struct SearchArgs {
    text: String,
    issue: Option<u64>,
    ids: Option<Vec<String>>,
    files: Option<Vec<&'static str>>,
    limit: u64,
}

impl SearchArgs {
    pub(crate) fn read(args: &Args) -> Result<Self, ReadError> {
        // The arguments first: a call that asks for nothing to search reads no
        // file, so it takes no place of the two that are sent at a time. An argument
        // the tool does not have is refused rather than left out, so a caller that
        // means `bytes` of `factory_log` is told the search has no such argument and
        // not answered as one that asked for nothing of the kind. Bytes that are not
        // an object at all are refused the same way, as every other tool refuses
        // them by indexing, which reads `null` for anything that is not a member of
        // an object: a `tools/call` whose arguments are `"hit"` or `null` answers a
        // tool error here and does not unwind the request.
        if args.shape() != Shape::Object {
            return Err(error::not_object(
                "arguments are an object of text, issue or ids, files and limit",
            ));
        }
        for key in args.keys() {
            if !["text", "issue", "ids", "files", "limit"].contains(&key) {
                return Err(error::unknown(
                    key,
                    ": text, issue or ids, files and limit are",
                ));
            }
        }
        let text = match args.get("text").text() {
            Some(t) => t,
            None => return Err(error::value("text", "is a string of 3 to 200 characters")),
        };
        // The logs are read line by line, so no log would ever hold such a text, and
        // the answer would say that all was read and nothing found.
        if text.contains('\n') {
            return Err(error::value(
                "text",
                "has a line break, and a search goes line by line: ask for a part of one line",
            ));
        }
        let (issue, ids) = (args.get("issue"), args.get("ids"));
        if !issue.is_absent() && !ids.is_absent() {
            return Err(error::choice(
                &["issue", "ids"],
                "give issue or ids, not both",
            ));
        }
        let issue = if issue.is_absent() {
            None
        } else {
            Some(u64::from(tools::issue_arg("issue", &issue)?))
        };
        let ids: Option<Vec<String>> = match ids {
            Arg::Absent => None,
            Arg::List(a) if a.is_empty() => None,
            Arg::List(a) => {
                if a.len() > IDS_MAX {
                    return Err(error::value(
                        "ids",
                        &format!("is at most {IDS_MAX} session ids"),
                    ));
                }
                let mut some = Vec::with_capacity(a.len());
                for id in a {
                    let id = id
                        .text()
                        .filter(|s| sessions::ID.is_match(s))
                        .ok_or_else(|| error::value("ids", "are ids like work-12-1792485967"))?;
                    some.push(id.to_string());
                }
                Some(some)
            }
            _ => return Err(error::value("ids", "is a list of session ids")),
        };
        if issue.is_none() && ids.is_none() {
            // Of an argument given as `{}` or `[]` the tool has no sessions to read,
            // and an answer of nothing would be the answer of a search that looked
            // and found none. The caller is told which of the two it has to give.
            return Err(error::choice(&["issue", "ids"], "give issue or ids"));
        }
        let files: Option<Vec<&'static str>> = match args.get("files") {
            Arg::Absent => None,
            Arg::List(a) => {
                let mut some = Vec::with_capacity(a.len());
                for w in a {
                    let w = w.text().and_then(log_word).ok_or_else(|| {
                        error::value("files", &format!("are words of {}", WORDS.join(", ")))
                    })?;
                    some.push(w);
                }
                Some(some)
            }
            _ => return Err(error::value("files", "is a list of log words")),
        };
        let limit = match args.get("limit") {
            Arg::Absent => DEFAULT_LIMIT,
            v => v
                .whole()
                .filter(|n| (1..=MATCHES_MAX).contains(n))
                .ok_or_else(|| error::range("limit", MATCHES_MAX))?,
        };
        Ok(SearchArgs {
            text: text.to_string(),
            issue,
            ids,
            files,
            limit,
        })
    }
}

/// `factory_search`: the matches of the logs of the sessions one call names,
/// and the place its reading stopped. The two words of the tool's answer, the
/// one to say who it was and the one to say which of its logs, are the words of
/// `Found` - `word` for the reader of one log, `file` for the caller, who asks
/// for a log by that word. The place of `next` is always past the last line the
/// answer holds, as it is for `factory_log`, whose `next` is past the last byte
/// it answered: of a log the reading could not reach at all the call says
/// nothing, because it has answered nothing of it.
pub(crate) fn search_call(dirs: &Dirs, args: &SearchArgs) -> Result<(Output, LogGuard), ReadError> {
    let (text, issue, limit) = (args.text.as_str(), args.issue, args.limit);
    let ids: Option<Vec<&str>> = args
        .ids
        .as_ref()
        .map(|l| l.iter().map(String::as_str).collect());
    let files: Option<Vec<&str>> = args.files.clone();

    // The sessions of the snapshot the call names, in the snapshot's own order:
    // newest first, which is the order the matches of the answer come in.
    let snap = Snapshot::open(&dirs.sessions, tools::now())?;
    // No record is passed over that may be a session of the issue.
    let mut all_known = true;
    let mut wanted: Vec<Session> = match (&issue, &ids) {
        (Some(n), _) => {
            let mut runs = snap.sessions();
            let mut of_issue = Vec::new();
            while let Some(row) = runs.row() {
                match row {
                    Row::Run(s) => match is_of(Some(&s), *n) {
                        Some(true) => of_issue.push(s),
                        Some(false) => {}
                        None => all_known = false,
                    },
                    Row::Misfit(s) => {
                        if is_of(s.as_ref(), *n) != Some(false) {
                            all_known = false;
                        }
                    }
                }
            }
            runs.whole()?;
            of_issue
        }
        (_, Some(list)) => {
            let mut left: Vec<&str> = list.clone();
            let mut found: Vec<Session> = Vec::with_capacity(list.len());
            let mut runs = snap.sessions();
            for s in runs.by_ref() {
                // One session answers for its id however often the caller names
                // it, so every name of it is taken out of the list at once: what
                // is left at the end is a name of no session.
                match s.text("id").and_then(|id| {
                    left.iter()
                        .position(|w| *w == id)
                        .map(|at| (at, left.iter().filter(|w| **w == id).count()))
                }) {
                    Some((at, n)) => {
                        left.drain(at..at + n);
                        found.push(s);
                    }
                    None => continue,
                }
            }
            if let Some(id) = left.first() {
                // The first id of no session, in the order the caller gave them.
                return Err(runs.lacks(Absent::Run {
                    id: id.to_string(),
                    days: snap.days,
                }));
            }
            found
        }
        _ => unreachable!("issue or ids is given above"),
    };

    let place = acquire().ok_or(ReadError::Busy)?;
    // A snapshot line is one session, so it cannot hold two of a name; a
    // request can. Of a session named twice, one reading: a match would else be
    // answered once per name.
    if let Some(ids) = &ids {
        let mut left: Vec<&str> = ids.clone();
        wanted.retain(|s| {
            match s
                .text("id")
                .and_then(|id| left.iter().position(|w| *w == id))
            {
                Some(at) => {
                    left.remove(at);
                    true
                }
                None => false,
            }
        });
    }
    let read = wanted.len() as u64;
    let Searched { found, next, whole } =
        search(dirs, &wanted, text, files.as_deref(), limit, CALL_BYTES)?;

    let matches: Vec<Value> = found
        .iter()
        .map(|f| {
            json!({
                "id": f.id,
                "file": f.word,
                "offset": f.offset,
                "line": f.line,
            })
        })
        .collect();
    let mut out = Map::new();
    out.insert("api".into(), json!(1));
    out.insert("days".into(), json!(snap.days));
    out.insert("stale".into(), json!(snap.stale));
    out.insert("sessions".into(), json!(read));
    out.insert("matches".into(), Value::Array(matches));
    out.insert("whole".into(), json!(whole && all_known));
    if let Some(r) = next {
        out.insert(
            "next".into(),
            json!({"id": r.id, "file": r.word, "offset": r.offset}),
        );
    }
    Ok((Output::Json(Value::Object(out)), place))
}

/// One line of a masked log that holds the text searched for: the line cut
/// to `MATCH_LINE` characters, and where it stands in the masked text of the
/// file, whose newline each line keeps as the whole-file reader keeps it.
/// `start` is an offset a match gives and one to give `factory_log`; `end` is
/// past the line, where the next one starts.
struct MaskedLine {
    start: u64,
    end: u64,
    text: String,
}

/// What one reading of a log found: the lines that hold the text, the end of
/// the last line it kept in view (one that begins at `from` or later, match or
/// not), the raw bytes it read, and whether it stopped at the cap.
struct Scanned {
    found: Vec<MaskedLine>,
    last_end: Option<u64>,
    read: u64,
    stopped: bool,
}

// The mask work of one `scan`, for the test that bounds it: every mask of
// the line and of the window pays here, on the scanning thread alone, so
// tests of other threads do not touch it.
#[cfg(test)]
thread_local! {
    static MASK_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_a_mask() {
    MASK_CALLS.with(|c| c.set(c.get() + 1));
}

/// The file read line by line, buffered, and masked as one whole by the rule
/// the whole-file reader masks with - the one line rule of the core, each
/// newline kept as it was - so a line holds what of the secrets the patterns
/// know and nothing more, and a match's offset is one to give `factory_log`.
/// Only a line that holds `needle` is kept, cut, and the reading stops once
/// `want` are found: the answer holds at most a few hundred cut lines, and the
/// rest of what was read is not held while the rest is read. The reading may
/// go on past its stop, to the cap or the end, on two accounts: the window
/// ends inside a run no footer has met, and a footer below it retro-mutes
/// the segment above; or the stop was counted on the lines' own masks and
/// the whole mask mutes a line that was counted, and the real matches lie
/// below. At the cap only the tail the window ends inside is muted, never
/// answered, for the cap is no place for a key to answer in the clear. A log
/// whose tail closes before the stop is not touched by any of this.
/// `from` is one of those offsets: a line that begins before it is read and
/// masked, but not looked at, because the search reads on from where a `Resume`
/// left off and a line is one unit of it - the line that holds a `from` in the
/// middle of it is read and masked for nothing. A reading that got past the
/// offset to no line at all read the file for nothing: the cap was spent before
/// its reading got past the offset, and it has no line to answer from, which
/// `last_end` of `None` says. The reading stops at the last line that ends
/// within `stop` raw bytes, which it says with `stopped`, and gives the bytes it
/// read so the cap of a whole search can be shared out. Nothing past the cap is
/// read, so a cap never cuts a line in two, which would hide a secret that spans
/// the cut. The file must be a plain file of at most `LOG_MAX` bytes, never one
/// through a link.
fn scan(path: &Path, from: u64, stop: u64, needle: &str, want: usize) -> Result<Scanned, Fault> {
    let _turn = turn();
    if stop == 0 {
        // The search has spent its cap: nothing of this log is read or answered.
        open_plain(path, LOG_MAX)?;
        return Ok(Scanned {
            found: Vec::new(),
            last_end: None,
            read: 0,
            stopped: true,
        });
    }
    let (mut r, _) = open_log(path)?;
    // The lines as the file holds them, the newline kept apart: the one
    // line rule of the core masks the window as one whole, and the reading
    // itself stops where it always did.
    let (mut lines, mut ends) = (Vec::new(), Vec::new());
    let (mut raw_read, mut masked_read) = (0u64, 0u64);
    let mut seen = 0usize;
    while seen < want {
        // One line of more than what is left of the cap is cut where the
        // reading stops: the bytes past it are never looked at.
        if raw_read >= stop {
            break;
        }
        let mut raw = Vec::new();
        let n = r
            .read_until(b'\n', &mut raw)
            .map_err(|_| Fault::Unreadable)?;
        if n == 0 {
            break;
        }
        raw_read += n as u64;
        let end = raw.strip_suffix(b"\n");
        let (had_newline, body) = match end {
            Some(body) => (true, body),
            None => (false, &raw[..]),
        };
        lines.push(String::from_utf8_lossy(body).into_owned());
        ends.push(had_newline);
        #[cfg(test)]
        count_a_mask();
        let mut text = mask(&String::from_utf8_lossy(body));
        if had_newline {
            text.push('\n');
        }
        // The stop decision, as the reading always made it: the mask of the
        // line, and the match counted at its uncut line. What is answered is
        // what the whole mask answers, decided below over the whole window.
        if masked_read >= from && text.contains(needle) {
            seen += 1;
        }
        masked_read += text.len() as u64;
    }
    // The window masked as one whole and the mask's state at its end.
    #[cfg(test)]
    count_a_mask();
    #[cfg(test)]
    has_turn();
    let (mut masked, mut tail) = tehas_core::mask::mask_lines(&lines);
    // The reading may go on past its stop, to the cap or the end, on two
    // accounts: an open tail, whose footer may lie just below and
    // retro-mutes the segment above it; and a short answer, whose stop
    // counted a line the whole mask mutes, whose real matches lie below.
    // Both read on in one loop, in spans that grow, and each round masks
    // the whole window once: no line is paid for by the mask of all the
    // lines above it. The answer is held to `want` below, so a round that
    // read past the match that completes the answer is not a reading that
    // answered more than was asked.
    let stopped_want = seen >= want;
    let mut at_end = false;
    // A span starts at the window's own size: a round then doubles what
    // was already read, so a big window is reached in a few whole masks
    // rather than in dozens of ones that each re-mask it, which made the
    // reading on quadratic in the window (#4093).
    let mut span = lines.len().max(64);
    while !at_end
        && raw_read < stop
        && (tail.is_some()
            || (stopped_want && answers(&masked, &ends, from, needle).0.len() < want))
    {
        let mut left = span;
        while left > 0 && raw_read < stop {
            if !pull(&mut r, &mut lines, &mut ends, &mut raw_read)? {
                at_end = true;
                break;
            }
            left -= 1;
        }
        #[cfg(test)]
        count_a_mask();
        #[cfg(test)]
        has_turn();
        (masked, tail) = tehas_core::mask::mask_lines(&lines);
        span = span.saturating_mul(2);
    }
    // At the cap only the tail the window ends inside is muted, never
    // answered, as the footer it never met would have muted it: the cap is
    // no place for a key to answer in the clear. What the window closed
    // answers as the plain reading always answered it, at the offsets of
    // the whole masked file.
    if raw_read >= stop {
        if let Some(open) = tail {
            // Nothing of the muted tail answers, and the reading on must
            // start at its first line: the answers are taken over the
            // closed window alone, so `last_end` stays off the mute and
            // the next call reads the tail again. A muted run answered by
            // stars kept its cut length in the offsets and landed the
            // resume inside it, past a hit that was never answered (#4093).
            masked.truncate(open);
            ends.truncate(open);
        }
    }
    // The answers over the final whole-masked window. The test is on the
    // uncut line, as the answer has always made it. A round that read past
    // the match that completes the answer keeps its lines out of the
    // answer: the rest of the log is the next reading's, from the line
    // after the last one answered, so no line is ever answered twice.
    let (mut found, last_end) = answers(&masked, &ends, from, needle);
    found.truncate(want);
    let last_end = match found.last() {
        Some(last) if found.len() == want => Some(last.end),
        _ => last_end,
    };
    Ok(Scanned {
        found,
        last_end,
        read: raw_read,
        stopped: raw_read >= stop,
    })
}

/// One raw line onto the buffered window, its newline kept apart: false at
/// the end of the file.
fn pull(
    r: &mut impl BufRead,
    lines: &mut Vec<String>,
    ends: &mut Vec<bool>,
    raw_read: &mut u64,
) -> Result<bool, Fault> {
    let mut raw = Vec::new();
    let n = r
        .read_until(b'\n', &mut raw)
        .map_err(|_| Fault::Unreadable)?;
    if n == 0 {
        return Ok(false);
    }
    *raw_read += n as u64;
    let (had_newline, body) = match raw.strip_suffix(b"\n") {
        Some(body) => (true, body),
        None => (false, &raw[..]),
    };
    lines.push(String::from_utf8_lossy(body).into_owned());
    ends.push(had_newline);
    Ok(true)
}

/// The answers over a whole-masked window: its offsets are masked bytes of
/// that text, so they agree with `masked_upto` over the same lines. The
/// newline belongs to the masked text as the whole-file reader keeps it, so
/// the offset of the next line counts it too. The line is looked at when it
/// begins at `from` or later; the one that holds a `from` in the middle of
/// it is read and masked for nothing.
fn answers(
    masked: &[String],
    ends: &[bool],
    from: u64,
    needle: &str,
) -> (Vec<MaskedLine>, Option<u64>) {
    let mut found = Vec::new();
    let mut last_end = None;
    let mut masked_read = 0u64;
    for (line, had_newline) in masked.iter().zip(ends) {
        let mut text = line.clone();
        if *had_newline {
            text.push('\n');
        }
        let masked_end = masked_read + text.len() as u64;
        if masked_read >= from {
            last_end = Some(masked_end);
            if text.contains(needle) {
                found.push(MaskedLine {
                    start: masked_read,
                    end: masked_end,
                    text: cut(&text),
                });
            }
        }
        masked_read = masked_end;
    }
    (found, last_end)
}

/// `line` cut to `MATCH_LINE` characters, never inside one. The newline of the
/// line is kept, as it is in the masked text the offset counts, so the answer
/// of a match is the line the log holds.
fn cut(line: &str) -> String {
    match line.char_indices().nth(MATCH_LINE) {
        Some((at, _)) => line[..at].to_string(),
        None => line.to_string(),
    }
}

/// The `logs` of one session record, in the order its kind lists the words,
/// with the one place a stopped search reads that log on from: the record's own
/// `searchResume`, or the start of it.
fn logs_with_resume(s: &Session) -> Result<Vec<LogFile<'_>>, ReadError> {
    let mut out = logs_of(s)?;
    if let Some(r) = s.resume() {
        for l in &mut out {
            if r.word() == Some(l.word) {
                l.offset = r.offset().unwrap_or(0);
            }
        }
    }
    Ok(out)
}

/// One line a search found, and where it is: the session it was read from, the
/// word of the log it was read from, its offset in masked bytes - one to give
/// `factory_log` - and the line itself, cut to `MATCH_LINE` characters with its
/// newline kept as the masked text keeps it.
pub struct Found<'a> {
    pub id: &'a str,
    pub word: &'a str,
    pub offset: u64,
    pub line: String,
}

/// What a search answers.
pub struct Searched<'a> {
    pub found: Vec<Found<'a>>,
    pub next: Option<Resume<'a>>,
    /// Neither `limit` nor the cap stopped it, and the records list no log that it
    /// passed over. Without a `next` it may be false.
    pub whole: bool,
}

/// The lines of the logs of `sessions` that hold `text`, a fixed string, not a
/// pattern, and where the reading got to. Each session is one snapshot row;
/// nothing here opens a file a row's `logs` list does not name.
///
/// A log is masked as one whole as `factory_log` masks a file, so a search
/// cannot find what the mask takes out. It stops when `limit` matches are found
/// or `byte_cap` raw bytes have been read, whichever comes first, and says so
/// with the `Resume` of where it got to - the record, the word of its log and
/// the offset of the rest in masked bytes - and gives no `next` when every log was
/// read to its end. `files`, when given, narrows the search to the words named.
///
/// The way on of a search that stopped is the same call with the `Resume` put on
/// the record it names as that record's `searchResume`: of that record then only
/// that one log is read, from that offset on, and every other record keeps its
/// own way on, so the rest of one log never hides another session's lines. The
/// offset is the end of the last line the answer holds, so no line is in two
/// answers at once, and a `next` never names a byte the answer did not answer.
/// A log whose reading the cap spent before it kept a line of its own is left
/// out of the call - it has no line to answer from, so no `next` of its own -
/// and the reading goes on to the logs behind it with whatever the cap has left,
/// which is none. What lies past such a log is reached by the way on of the log
/// whose lines the answer holds, or by a later call.
pub fn search<'a>(
    dirs: &Dirs,
    sessions: &'a [Session],
    text: &str,
    files: Option<&'a [&'a str]>,
    limit: u64,
    byte_cap: u64,
) -> Result<Searched<'a>, ReadError> {
    let len = text.chars().count();
    if !(TEXT_MIN..=TEXT_MAX).contains(&len) {
        return Err(error::value(
            "text",
            &format!("is {TEXT_MIN} to {TEXT_MAX} characters, not {len}"),
        ));
    }
    if !(1..=MATCHES_MAX).contains(&limit) {
        return Err(error::value(
            "limit",
            &format!("is from 1 to {MATCHES_MAX}, not {limit}"),
        ));
    }
    if byte_cap == 0 || byte_cap > SEARCH_BYTES_MAX {
        return Err(error::value(
            "bytes",
            &format!("is from 1 to {SEARCH_BYTES_MAX}, not {byte_cap}"),
        ));
    }
    if let Some(words) = files {
        for w in words {
            if !WORDS.contains(w) {
                return Err(error::value(
                    "file",
                    &format!("{w} is not one of {}", WORDS.join(", ")),
                ));
            }
        }
    }

    // The logs of every record first, all of them checked, so a snapshot that
    // names one file twice or under a name it does not allow is refused before
    // a byte of any log is read.
    let mut logs = Vec::with_capacity(sessions.len());
    for s in sessions {
        let id = s.text("id").unwrap_or("");
        if !sessions::ID.is_match(id) {
            return Err(error::session_id());
        }
        // Of a record that carries a `searchResume` only the log it names is
        // read, from its offset on: of the rest, every log `files` names, or
        // every log of the session without them.
        let resumed = s.resume().and_then(SearchResume::word);
        let wanted = |word: &str| match resumed {
            Some(w) => w == word,
            None => files.is_none_or(|fs| fs.contains(&word)),
        };
        let kept = logs_with_resume(s)?
            .into_iter()
            .filter(|l| wanted(l.word))
            .collect::<Vec<_>>();
        logs.push((id, kept));
    }

    // The cap is the whole search's: what one log costs is off what the rest of
    // it has left, whatever session the rest belongs to.
    let mut left = byte_cap;
    let mut found = Vec::new();
    let mut whole = sessions.iter().all(lists_served_logs);
    for (id, logs) in &logs {
        for l in logs {
            let want = (limit as usize).saturating_sub(found.len());
            let Scanned {
                found: lines,
                last_end,
                read,
                stopped,
            } = scan(&dirs.logs.join(l.name), l.offset, left, text, want)
                .map_err(|fault| SourceFile::RunLog(l.word).bad(fault))?;
            left = left.saturating_sub(read);
            for line in lines {
                found.push(Found {
                    id,
                    word: l.word,
                    offset: line.start,
                    line: line.text,
                });
                if found.len() as u64 == limit {
                    // The match just taken is in the answer, so the rest starts
                    // at the line after it.
                    let next = Some(Resume {
                        id,
                        word: l.word,
                        offset: line.end,
                    });
                    return Ok(Searched {
                        found,
                        next,
                        whole: false,
                    });
                }
            }
            if stopped {
                // Where a stopped reading leaves this log: the end of the last
                // line the answer holds, and the rest of the log follows from
                // there, past that line and so never the offset it came from.
                // A reading that kept no line has nothing to move on: the cap
                // was spent on bytes the answer does not hold. `next` always
                // names the place past the last byte the answer answered, so of
                // such a log the call has no way on to give, and the reading
                // goes on to the log behind it with whatever the cap has left -
                // none - rather than ending the call at a log it read for
                // nothing. The rest is answered by the way on of the log whose
                // lines the answer holds, or by a later call.
                let Some(end) = last_end else {
                    left = 0;
                    whole = false;
                    continue;
                };
                let next = Some(Resume {
                    id,
                    word: l.word,
                    offset: end,
                });
                return Ok(Searched {
                    found,
                    next,
                    whole: false,
                });
            }
        }
    }
    Ok(Searched {
        found,
        next: None,
        whole,
    })
}

/// From `offset` moved on to a character, at most `n` bytes cut back to one,
/// but never empty before the end.
fn piece(text: &str, offset: usize, n: usize) -> (usize, usize) {
    let mut start = offset.min(text.len());
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let mut end = start.saturating_add(n).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if end == start && start < text.len() {
        end += 1;
        while !text.is_char_boundary(end) {
            end += 1;
        }
    }
    (start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_word_allows_one_name() {
        let ok = [
            ("work", "transcript", "work-7-261021-100000.jsonl"),
            ("work", "err", "work-7-261021-100000.jsonl.err"),
            ("work", "result", "work-7-261021-100000.jsonl.result.json"),
            ("work", "dispatch", "dispatch-work-7.log"),
            ("plan", "progress", "plan-7-261021-100000.jsonl"),
            ("plan", "result", "plan-7-261021-100000.json"),
            ("plan", "dispatch", "dispatch-plan-7.log"),
        ];
        for (k, w, n) in ok {
            assert!(name_ok(k, 7, w, n), "{k} {w} {n}");
        }
        let no = [
            ("work", "transcript", "work-77-261021-100000.jsonl"),
            ("work", "transcript", "work-7-261021-100000.jsonl.err"),
            ("work", "transcript", "work-7-261021-100000.jsonl\n"),
            ("work", "err", "work-7-261021-100000.jsonl"),
            ("work", "dispatch", "dispatch-plan-7.log"),
            ("work", "dispatch", "dispatch-work-7.log/x"),
            ("work", "progress", "work-7-261021-100000.jsonl"),
            ("plan", "transcript", "plan-7-261021-100000.jsonl"),
            ("plan", "result", "plan-7-261021-100000.jsonl.result.json"),
            ("work", "transcript", "../work-7-261021-100000.jsonl"),
            ("other", "dispatch", "dispatch-other-7.log"),
            ("work", "transcript", "work-07-261021-100000.jsonl"),
            ("work", "transcript", "work-+7-261021-100000.jsonl"),
            ("work", "transcript", "work-7-26102-100000.jsonl"),
            ("work", "transcript", "work-7-2610211-100000.jsonl"),
            ("work", "transcript", "work-7-261021-1000000.jsonl"),
            ("work", "transcript", "work-7-261021_100000.jsonl"),
            ("work", "transcript", "work-7-26102a-100000.jsonl"),
            ("work", "transcript", "work-7-\u{0662}61021-10000.jsonl"),
            ("work", "transcript", "work-7--261021-100000.jsonl"),
            ("work", "result", "work-7-261021-100000.json"),
            ("work", "dispatch", "dispatch-work-07.log"),
            ("work", "dispatch", "dispatch-work-7.log.1"),
            ("work", "dispatch", "xdispatch-work-7.log"),
            ("plan", "dispatch", "dispatch-plan-.log"),
        ];
        for (k, w, n) in no {
            assert!(!name_ok(k, 7, w, n), "{k} {w} {n:?}");
        }
        assert!(name_ok(
            "work",
            4096,
            "transcript",
            "work-4096-261021-100000.jsonl"
        ));
        assert!(name_ok("plan", 4096, "dispatch", "dispatch-plan-4096.log"));
    }

    fn a_log(lines: usize) -> (tehas_core::testdir::TestDir, std::path::PathBuf) {
        let dir = tehas_core::testdir::TestDir::new("mcp-logs-unit");
        let path = dir.join("work-7-261021-100000.jsonl");
        let text: String = (0..lines).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&path, text).unwrap();
        (dir, path)
    }

    #[test]
    fn a_head_is_masked_only_as_far_as_it_is_asked_for() {
        let (_dir, path) = a_log(10_000);
        let whole = masked(&path).unwrap();
        let (head, size) = masked_upto(&path, 3).unwrap();
        assert_eq!(size, whole.len() as u64);
        // One line, the one that takes the text past three bytes.
        assert_eq!(head, "line 0\n");
        assert!(whole.starts_with(&head));
        for upto in [whole.len() as u64, whole.len() as u64 - 1] {
            assert_eq!(masked_upto(&path, upto).unwrap(), (whole.clone(), size));
        }
    }

    // The three cases of the read-back at the interface: a key across
    // lines, the same key cut by the head, and the answers that were
    // never multi-line. #4031.

    const KEY_HEAD: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
    const KEY_BODY1: &str = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
    const KEY_BODY2: &str = "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=";
    const KEY_FOOT: &str = "-----END OPENSSH PRIVATE KEY-----";

    fn a_file_with(name: &str, text: &str) -> (tehas_core::testdir::TestDir, std::path::PathBuf) {
        let dir = tehas_core::testdir::TestDir::new("mcp-logs-unit");
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        (dir, path)
    }

    #[test]
    fn a_key_across_lines_never_reaches_the_answer() {
        // A whole key file is served as an answer: its header and footer
        // are plain text of their own and its body lines are plain base64
        // of their own, so the line-by-line rule saw none of them and the
        // body printed in the clear. The lines are masked as one whole,
        // as the whole-string rule masks the one string.
        let (_dir, path) = a_file_with(
            "work-7-261021-100000.jsonl",
            &format!("before\n{KEY_HEAD}\n{KEY_BODY1}\n{KEY_BODY2}\n{KEY_FOOT}\nafter\n"),
        );
        let out = masked(&path).unwrap();
        assert!(!out.contains("MHcCAQEE"), "{out}");
        assert!(!out.contains("dGVzdGluZ2xpbmVz"), "{out}");
        assert_eq!(
            out,
            "before\n-----BEGIN OPENSSH PRIVATE KEY-----***\n***\n***\n***\nafter\n"
        );
    }

    #[test]
    fn a_key_cut_by_the_head_is_still_masked() {
        // The head of the file is the same bytes as the head of the whole
        // masked text, cut at a line: a body line inside the head reads
        // as stars, and the block does not open only because the answer
        // stopped before the footer.
        let (_dir, path) = a_file_with(
            "work-7-261021-100000.jsonl",
            &format!(
                "before\n{KEY_HEAD}\n{KEY_BODY1}\n{KEY_BODY2}\n{KEY_FOOT}\nafter\n{}",
                (0..50).map(|i| format!("tail {i}\n")).collect::<String>()
            ),
        );
        let whole = masked(&path).unwrap();
        let cut = whole.find("after").unwrap_or_else(|| panic!("{whole}"));
        let (head, size) = masked_upto(&path, cut as u64 - 1).unwrap();
        assert_eq!(size, whole.len() as u64);
        assert!(!head.contains("MHcCAQEE"), "{head}");
        assert!(!head.contains("dGVzdGluZ2xpbmVz"), "{head}");
        assert!(head.contains("***"), "{head}");
        assert!(whole.starts_with(&head));
    }

    /// A log of more lines than the bound is refused, wherever the search would
    /// have stopped: at a match, at its cap, or reading on past a key.
    #[test]
    fn a_log_of_too_many_lines_is_refused_and_one_less_is_read() {
        let dir = tehas_core::testdir::TestDir::new("log-lines");
        let path = dir.join("a.err");
        let search = |needle: &str| scan(&path, 0, u64::MAX, needle, 1).map(|got| got.found.len());
        for last in ["", "x"] {
            let full = "\n".repeat(LINES_MAX - last.len()) + last;
            std::fs::write(&path, &full).unwrap();
            assert_eq!(masked_upto(&path, 0).unwrap().1, full.len() as u64);
            assert_eq!(search("none"), Ok(0));
            std::fs::write(&path, "\n".to_string() + &full).unwrap();
            assert_eq!(masked_upto(&path, 0), Err(Fault::TooManyLines));
            assert_eq!(search("none"), Err(Fault::TooManyLines));
        }
        let key = format!("{KEY_HEAD}\n{KEY_BODY1}\n{KEY_FOOT}\n");
        for (text, needle) in [
            ("a needle\n".to_string() + &"\n".repeat(LINES_MAX), "needle"),
            ("123456789\n".repeat(LINES_MAX + 1), "none"),
            (key + &"\n".repeat(LINES_MAX), "MHcCAQEE"),
        ] {
            std::fs::write(&path, text).unwrap();
            let got = scan(&path, 0, SEARCH_BYTES_MAX, needle, 1).map(|got| got.read);
            assert_eq!(got, Err(Fault::TooManyLines), "{needle}");
            assert_eq!(open_log(&path).err(), Some(Fault::TooManyLines));
        }
    }

    #[test]
    fn a_log_of_the_most_bytes_is_opened_and_one_more_is_not() {
        let dir = tehas_core::testdir::TestDir::new("log-bytes");
        let path = dir.join("a.err");
        let of = |size: u64| {
            File::create(&path).unwrap().set_len(size).unwrap();
            open_log(&path).map(|(_, size)| size)
        };
        assert_eq!(of(LOG_MAX), Ok(LOG_MAX));
        assert_eq!(of(LOG_MAX + 1), Err(Fault::TooLarge));
    }

    /// A log that grows past the most bytes while it is counted is refused, a signal
    /// does not end the count, and another fault does.
    #[test]
    fn the_count_goes_on_after_a_signal_alone() {
        struct Says(Vec<std::io::Result<usize>>);
        impl Read for Says {
            fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
                let n = self.0.pop().unwrap_or(Ok(0))?;
                to[..n].fill(b'x');
                Ok(n)
            }
        }
        let of = |mut says: Vec<std::io::Result<usize>>| {
            says.reverse();
            counted(&mut Says(says))
        };
        let signal = || Err(ErrorKind::Interrupted.into());
        assert_eq!(of(vec![Ok(3), signal(), Ok(4)]), Ok(7));
        let broken = || Err(std::io::Error::other("broken"));
        assert_eq!(of(vec![Ok(3), broken(), Ok(4)]), Err(Fault::Unreadable));
        let piece = 64 * 1024;
        let most = LOG_MAX as usize / piece;
        let whole = || (0..most).map(|_| Ok(piece));
        assert_eq!(of(whole().collect()), Ok(LOG_MAX));
        assert_eq!(of(whole().chain([Ok(1)]).collect()), Err(Fault::TooLarge));
    }

    /// A log is read to where its count ended.
    #[test]
    fn a_log_is_read_as_far_as_it_was_counted() {
        let dir = tehas_core::testdir::TestDir::new("log-grows");
        let path = dir.join("a.err");
        std::fs::write(&path, "one\ntw").unwrap();
        let (mut log, size) = open_log(&path).unwrap();
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        let mut got = String::new();
        log.read_to_string(&mut got).unwrap();
        assert_eq!((got.as_str(), size), ("one\ntw", 6));
    }

    /// A search with no cap left opens no further log.
    #[test]
    fn a_search_without_a_cap_left_reads_nothing() {
        let (_dir, path) = a_log(3);
        let got = scan(&path, 0, 0, "line", 1).unwrap();
        assert_eq!((got.read, got.found.len(), got.last_end), (0, 0, None));
        assert!(got.stopped);
        // Not even to count its lines.
        std::fs::write(&path, "\n".repeat(LINES_MAX + 1)).unwrap();
        assert!(scan(&path, 0, 0, "line", 1).is_ok());
        assert_eq!(
            scan(&path.with_extension("gone"), 0, 0, "line", 1).map(|got| got.read),
            Err(Fault::Missing)
        );
    }

    /// The harm: a pipe in the place of a log holds the turn of all logs for good.
    #[test]
    fn a_pipe_is_opened_without_waiting_and_a_link_is_not_followed() {
        let (dir, path) = a_log(1);
        let pipe = dir.path().join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || tell.send(open_at_once(&pipe).is_ok()));
        let opened = told.recv_timeout(std::time::Duration::from_secs(20));
        assert_eq!(opened, Ok(true), "it waits for a writer");
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(open_at_once(&link).is_err());
    }

    /// A second call waits for its turn, and a panic gives it back.
    #[test]
    fn one_log_is_masked_at_a_time() {
        let (_dir, path) = a_log(3);
        let reads: [fn(&Path) -> bool; 2] = [
            |path| masked(path).is_ok(),
            |path| scan(path, 0, u64::MAX, "line", 1).is_ok(),
        ];
        for read in reads {
            let held = turn();
            let (tell, told) = std::sync::mpsc::channel();
            let at = path.clone();
            let reader = std::thread::spawn(move || tell.send(read(&at)));
            let early = told.recv_timeout(std::time::Duration::from_millis(300));
            assert!(early.is_err(), "it did not wait");
            drop(held);
            assert_eq!(
                told.recv_timeout(std::time::Duration::from_secs(20)),
                Ok(true)
            );
            reader.join().unwrap().unwrap();
        }
        let broken = std::thread::spawn(|| {
            let _held = turn();
            panic!("on purpose");
        });
        assert!(broken.join().is_err());
        assert!(masked(&path).is_ok());
    }

    #[test]
    fn single_line_answers_do_not_change() {
        // A file without PEM markers answers exactly as the line-by-line
        // rule answered: each line masked on its own, kept until past
        // upto. And a whole key on one line is muted as the whole-string
        // rule always muted it: the line rule opens no block for a
        // header whose footer shares the line.
        let (_dir, path) = a_log(500);
        let each: Vec<String> = (0..500).map(|i| mask(&format!("line {i}"))).collect();
        let expected_whole: String = each
            .iter()
            .map(|l| format!("{l}\n"))
            .collect::<Vec<_>>()
            .join("");
        assert_eq!(masked(&path).unwrap(), expected_whole);
        let (head, size) = masked_upto(&path, 42).unwrap();
        let mut expected = String::new();
        for line in &each {
            expected.push_str(line);
            expected.push('\n');
            if expected.len() as u64 > 42 {
                break;
            }
        }
        assert_eq!(head, expected);
        assert_eq!(size, expected_whole.len() as u64);
        let (_dir, one) = a_file_with(
            "work-7-261021-100000.jsonl",
            &format!("key {KEY_HEAD}{KEY_BODY1}{KEY_FOOT} after\n"),
        );
        assert_eq!(
            masked(&one).unwrap(),
            format!(
                "{}\n",
                mask(&format!("key {KEY_HEAD}{KEY_BODY1}{KEY_FOOT} after"))
            )
        );
    }

    #[test]
    fn a_key_cut_inside_its_body_is_still_masked() {
        // A head cut between the body lines, not at the footer's line: the
        // mask answered the window whole before the cut kept its lines, so
        // a body line kept in full at the cut answers stars, and no body
        // line of the key stands in a head that stops inside the key.
        let (_dir, path) = a_file_with(
            "work-7-261021-100000.jsonl",
            &format!(
                "before\n{KEY_HEAD}\n{KEY_BODY1}\n{KEY_BODY2}\n{KEY_FOOT}\nafter\n{}",
                (0..50).map(|i| format!("tail {i}\n")).collect::<String>()
            ),
        );
        let whole = masked(&path).unwrap();
        // The head stops past the first body line: that line passes the
        // asked count and is kept in full, as the line rule keeps it.
        let (head, size) = masked_upto(&path, 48).unwrap();
        assert_eq!(size, whole.len() as u64);
        assert_eq!(
            head,
            "before\n-----BEGIN OPENSSH PRIVATE KEY-----***\n***\n"
        );
        assert!(!head.contains(KEY_BODY1), "{head}");
        assert!(!head.contains(KEY_BODY2), "{head}");
        assert!(whole.starts_with(&head));
    }

    /// The three cases of the search mask: a footer below the `want` stop,
    /// a footer past the cap, and a plain log that must not change.
    fn scan_found_text(lines: &[&str], needle: &str, want: usize, stop: u64) -> (String, Scanned) {
        let text = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let (_dir, path) = a_file_with("work-7-261021-100000.jsonl", &text);
        let s = scan(&path, 0, stop, needle, want).unwrap();
        let joined = s
            .found
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("|");
        (joined, s)
    }

    #[test]
    fn a_search_never_answers_a_key_body_when_the_footer_lies_past_the_want_stop() {
        // The line-by-line mask answered the body: it holds no shape of its
        // own, and the footer that says the segment was a key lies past the
        // line the reading stopped on. The reading goes on past its stop to
        // the footer, the retro-mute reaches the body, and no body line is
        // answered.
        // The body line is the third match, so the reading stops on it and
        // the footer below it was never read. The prose matches hold a
        // piece of the body too; the whole body string must not appear.
        let (joined, s) = scan_found_text(
            &[
                "saw MHcCAQEE in prose",
                "again MHcCAQEE here",
                KEY_BODY1,
                KEY_FOOT,
                "after",
            ],
            "MHcCAQEE",
            3,
            SEARCH_BYTES_MAX,
        );
        // The footer reaches its whole segment back: nothing of the window
        // above it is answered, and the reading still stops on its own
        // terms, not on the cap.
        assert!(joined.is_empty(), "{joined}");
        assert!(!s.stopped);
    }

    #[test]
    fn a_search_mutes_an_open_block_at_the_cap() {
        // The footer sits past the byte cap, so reading on cannot reach it.
        // What stands open at the cap is muted, never answered: the cap is
        // no place for a key to answer in the clear. A block open over the
        // window's end is open: its body lines stand mute.
        let (joined, s) = scan_found_text(
            &[
                "saw MHcCAQEE in prose",
                KEY_HEAD,
                KEY_BODY1,
                "padding aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "padding bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                KEY_FOOT,
            ],
            "MHcCAQEE",
            50,
            96,
        );
        assert!(!joined.contains(KEY_BODY1), "{joined}");
        assert_eq!(joined, "saw MHcCAQEE in prose\n");
        assert!(s.stopped, "the cap was reached");
    }

    #[test]
    fn a_search_answers_a_headerless_body_at_the_cap_as_the_base_did() {
        // The disclosed residual: a body line with no header above it and a
        // plain line beside it is answered by the whole mask as the plain
        // reading answered it, above the cap too. It is what the base
        // answers, and the rule's reading of the open tail: only a tail the
        // window ends inside is open. #4093.
        let (joined, s) = scan_found_text(
            &[
                "saw MHcCAQEE in prose",
                KEY_BODY1,
                "padding aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "padding bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                "padding cccccccccccccccccccccccccccccccccccccccc",
                KEY_FOOT,
            ],
            "MHcCAQEE",
            50,
            96,
        );
        assert_eq!(joined, format!("saw MHcCAQEE in prose\n|{KEY_BODY1}\n"));
        assert!(s.stopped, "the cap was reached");
    }

    #[test]
    fn a_search_keeps_its_sha_shaped_matches_at_the_cap() {
        // The commit-SHA lines hold the needle, and the cap lands with a
        // plain line closing the window: the closed runs answer as the
        // plain reading answered them, all three hits, at the offsets of
        // the whole masked file, which here are their uncut offsets. The
        // line rule's own case of a first line that is body-shaped stays
        // with the whole mask, which mutes it: the rule's window answers
        // what the whole mask answers, as a window that opens on a plain
        // line does. #4093.
        let sha = |t: char| format!("3f789{t}{}", "0".repeat(35));
        let lines = [
            "filler 000000000000000000000000000000000000".to_string(),
            sha('a'),
            "filler aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
            sha('b'),
            "filler bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string(),
            sha('c'),
            "filler cccccccccccccccccccccccccccccccccccccccc".to_string(),
        ];
        let (mut offs, mut pos) = (Vec::new(), 0u64);
        let mut total = 0u64;
        for (i, l) in lines.iter().enumerate() {
            if i % 2 == 1 {
                offs.push(pos);
            }
            let n = l.len() as u64 + 1;
            pos += n;
            total += n;
        }
        let refs: Vec<&str> = lines.iter().map(|l| l.as_str()).collect();
        let (joined, s) = scan_found_text(&refs, "3f789", 3, total - 1);
        assert_eq!(s.found.len(), 3, "{joined}");
        assert_eq!(s.found[0].start, offs[0]);
        assert_eq!(s.found[1].start, offs[1]);
        assert_eq!(s.found[2].start, offs[2]);
        assert_eq!(s.last_end, Some(offs[2] + lines[5].len() as u64 + 1));
        assert!(s.stopped, "the cap was reached");
    }

    #[test]
    fn a_search_of_a_plain_log_stops_at_enough_as_it_did() {
        // No key in the file, no mute: the reading stops when `want` are
        // found, the offsets and the byte count are what they were.
        let (joined, s) = scan_found_text(
            &[
                "needle one",
                "needle two",
                "filler aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "filler bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                "filler ccccccccccccccccccccccccccccccccccccccccc",
            ],
            "needle",
            2,
            SEARCH_BYTES_MAX,
        );
        assert_eq!(joined, "needle one\n|needle two\n");
        assert!(!s.stopped);
        assert!(s.read < 200, "read {} of a small file", s.read);
    }

    // The plain log carrying the shapes that close nothing: a blank line and
    // a line of forty hex digits, a commit SHA, which is key-body shaped to
    // the mask. They close a segment, not open one: the reading stops on the
    // third match as it always did, and a cap that lands there answers the
    // same three lines. #4093.

    #[test]
    fn a_plain_log_with_a_blank_and_a_sha_line_stops_at_enough_as_it_did() {
        let (joined, s) = scan_found_text(
            &[
                "needle one",
                "",
                "needle two",
                "3f789abcdef0123456789abcdef0123456789ab",
                "needle three",
                "filler aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "filler bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            ],
            "needle",
            3,
            SEARCH_BYTES_MAX,
        );
        assert_eq!(joined, "needle one\n|needle two\n|needle three\n");
        assert!(!s.stopped);
        assert!(s.read < 100, "read {} past the third match", s.read);
        assert_eq!(s.last_end, Some(s.found[2].end));
    }

    #[test]
    fn a_plain_log_with_a_blank_and_a_sha_line_keeps_its_answers_at_the_cap() {
        // The forty hex digits and the blank stand between the matches, and
        // the cap lands with the third one: the answer is the three needle
        // lines. A closed run mutes at the cap, a closed segment does not.
        let lines = [
            "needle one",
            "",
            "needle two",
            "3f789abcdef0123456789abcdef0123456789ab",
            "needle three",
            "filler aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "filler bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        ];
        let (mut offs, mut pos) = (Vec::new(), 0u64);
        for l in lines.iter() {
            offs.push(pos);
            pos += l.len() as u64 + 1;
        }
        let (joined, s) = scan_found_text(&lines, "needle", 3, 76);
        assert_eq!(joined, "needle one\n|needle two\n|needle three\n");
        assert!(s.stopped, "the cap was reached");
        // The blank and the SHA-shaped line keep their bytes at the cap:
        // the offsets are the whole masked file's, so a Resume reads on
        // from last_end without answering a line twice.
        assert_eq!(s.found[0].start, offs[0]);
        assert_eq!(s.found[1].start, offs[2]);
        assert_eq!(s.found[2].start, offs[4]);
        assert_eq!(s.last_end, Some(offs[4] + 13));
    }

    #[test]
    fn a_search_answers_the_rest_when_its_stop_counted_a_muted_line() {
        // The stop counted the lines on their own masks: the key's body line
        // holds the needle, the whole mask mutes it, and it was no match to
        // stop on. The reading was off by one match and never read the lines
        // below it: it goes on until the whole mask itself answers what was
        // wanted, and the rest of the log is not lost.
        let (joined, s) = scan_found_text(
            &[
                KEY_HEAD,
                KEY_BODY1,
                KEY_FOOT,
                "saw MHcCAQEE one",
                "saw MHcCAQEE two",
                "saw MHcCAQEE three",
            ],
            "MHcCAQEE",
            2,
            SEARCH_BYTES_MAX,
        );
        assert_eq!(joined, "saw MHcCAQEE one\n|saw MHcCAQEE two\n");
        assert!(!joined.contains(KEY_BODY1), "{joined}");
        assert!(!s.stopped);
    }

    #[test]
    fn a_search_keeps_only_the_lines_that_match_and_stops_at_enough() {
        let (_dir, path) = a_log(10_000);
        let len = std::fs::metadata(&path).unwrap().len();
        let s = scan(&path, 0, SEARCH_BYTES_MAX, "line 1", 3).unwrap();
        let texts: Vec<&str> = s.found.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["line 1\n", "line 10\n", "line 11\n"]);
        assert!(s.read < len, "read {} of {len}", s.read);
        assert!(!s.stopped);
        assert_eq!(s.last_end, Some(s.found[2].end));

        let s = scan(&path, 0, SEARCH_BYTES_MAX, "line 9999", 50).unwrap();
        assert_eq!(s.found.len(), 1);
        assert_eq!(s.read, len);
        assert_eq!(s.last_end, Some(masked(&path).unwrap().len() as u64));
    }

    #[test]
    fn a_search_resumes_from_the_first_muted_line_at_the_cap() {
        // The cap lands inside a run of SHA-shaped lines: the run is the
        // open tail, it is muted, and no hit of it answers in this call.
        // The reading on must start at the run's first line, not past it:
        // the end of the last line before the mute, so no hit is lost for
        // good. A git rev-list-shaped log would lose one that way (#4093).
        let sha = |t: char| format!("deadbeef{t}{}", "0".repeat(31));
        let lines = [
            "plain one".to_string(),
            "saw deadbeef here".to_string(),
            sha('a'),
            sha('b'),
            sha('c'),
            sha('d'),
        ];
        let (mut offs, mut pos) = (Vec::new(), 0u64);
        for l in lines.iter() {
            offs.push(pos);
            pos += l.len() as u64 + 1;
        }
        // The cap lands with the second SHA line of the run.
        let cap = offs[3] + lines[3].len() as u64 + 1;
        let text = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let (_dir, path) = a_file_with("work-7-261021-100000.jsonl", &text);
        let s1 = scan(&path, 0, cap, "deadbeef", 3).unwrap();
        assert!(s1.stopped, "the cap was reached");
        // Only the plain hit before the run answers; the muted run does not.
        let joined: Vec<&str> = s1.found.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(joined, ["saw deadbeef here\n"]);
        // The reading on starts at the run's first line, not from inside
        // the mute: nothing that was muted is skipped for good.
        assert_eq!(
            s1.last_end,
            Some(offs[2]),
            "the resume starts at the first muted line"
        );
        // And the hits come back: the next reading answers every SHA line.
        let s2 = scan(
            &path,
            s1.last_end.unwrap(),
            SEARCH_BYTES_MAX,
            "deadbeef",
            10,
        )
        .unwrap();
        let texts: Vec<&str> = s2.found.iter().map(|l| l.text.as_str()).collect();
        let expected: Vec<String> = ['a', 'b', 'c', 'd']
            .iter()
            .map(|t| format!("{}\n", sha(*t)))
            .collect();
        let expected: Vec<&str> = expected.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            texts, expected,
            "every muted hit comes back over the resume"
        );
    }

    #[test]
    fn a_search_bounds_the_work_of_reading_on() {
        // The reading on masks the whole window once per round and the
        // rounds double: the mask work is bounded by the rounds, not by
        // the file times the rounds. A reading on that masked line by line,
        // or grew its spans by one, pays for it here: the mask count is
        // held to a bound that only doubling spans meet (#4093).
        let mut lines: Vec<String> = vec![
            KEY_HEAD.to_string(),
            KEY_BODY1.to_string(),
            KEY_FOOT.to_string(),
        ];
        for i in 0..8192 {
            lines.push(format!("plain {i} filler filler filler filler"));
        }
        let text = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        let (_dir, path) = a_file_with("work-7-261021-100000.jsonl", &text);
        MASK_CALLS.with(|c| c.set(0));
        let s = scan(&path, 0, SEARCH_BYTES_MAX, "MHcCAQEE", 1).unwrap();
        let calls = MASK_CALLS.with(|c| c.get());
        // The stop counted the body line on its own mask (two lines read
        // per line), the window opened with one whole mask, and the rounds
        // to the end of the file double from the span. A reading on that
        // masked line by line, or grew its spans by one, pays here.
        assert!(
            calls <= 12,
            "{calls} masks for 8192 lines: the reading on must double, not grind"
        );
        assert_eq!(
            s.found.len(),
            0,
            "the body answers as stars, the rest holds no needle"
        );
        assert!(
            !s.stopped,
            "the reading met the end of the file, not the cap"
        );
    }
}
