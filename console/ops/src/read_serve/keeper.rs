//! The part of `tehasbot read serve` that writes down what the server in its
//! container says of the requests: the kept access log, and a few lines a minute
//! for the unit's journal.
//!
//! The server says it on its standard output and hears on its standard input
//! whether a log may be given. It gets no other word of the host and no file.
//! What it says is read as [`Told`], bounded, and held against the list of the
//! keys, for whoever took it over could say anything.
//!
//! No log is given while the kept log cannot be written. The other routes go on.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::process::{ChildStdin, ChildStdout};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};
use serde::{Deserialize, Serialize};
use tehas_core::file::{write_atomic, Temp};
use tehas_core::home::{Home, State};
use tehas_core::read_access::{
    day_of, line_of, Kept, KeyId, Kind, LogWord, RunId, Seen, Span, Told, LINE_MOST,
};
use tehas_core::read_folder::{Access, AccessFile, LockError, ReadFolder, Standing};
use tehas_core::read_keys;
use tehas_core::{clock, time};

use super::book::Book;
use super::say;
use super::tidy::{self, Tidy};
use crate::read_key;

const EVERY: Duration = Duration::from_secs(60);
/// How long apart the log is shortened.
const TIDY_EVERY: Duration = Duration::from_secs(3600);
/// How long a start waits for the writer before it to be gone.
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// The lines of one key in the journal in a minute, and one more for the rest.
const LINES_OF_A_KEY: usize = 60;
/// How long the end waits for the last lines to be written.
const ENDS_WITHIN: Duration = Duration::from_secs(5);
/// When a [`Note`] is too old to be believed.
const OLD_AFTER: Duration = Duration::from_secs(3 * EVERY.as_secs());
/// The lines of the server that wait to be written down.
const WAITING: usize = 64;

/// The lines of a minute for the journal.
#[derive(Default)]
struct Minute {
    keys: BTreeMap<KeyId, BTreeMap<Seen, (u64, u64)>>,
    /// The requests of a key past its lines.
    rest: BTreeMap<KeyId, u64>,
    strangers: BTreeMap<Option<Kind>, (u16, u64)>,
    /// Lines of the server that were none, or named a key that is not there.
    not_taken: u64,
}

impl Minute {
    fn add(&mut self, seen: Seen, count: u64, longest: u64) {
        let Some(key) = seen.key.clone() else {
            let of = self
                .strangers
                .entry(seen.refused)
                .or_insert((seen.status, 0));
            of.1 = of.1.saturating_add(count);
            return;
        };
        let of = self.keys.entry(key.clone()).or_default();
        if of.len() >= LINES_OF_A_KEY && !of.contains_key(&seen) {
            let rest = self.rest.entry(key).or_default();
            *rest = rest.saturating_add(count);
            return;
        }
        let of = of.entry(seen).or_default();
        *of = (of.0.saturating_add(count), of.1.max(longest));
    }

    fn lines(self) -> Vec<String> {
        let mut lines = Vec::new();
        for (key, of) in self.keys {
            let key = key.text();
            for (seen, (count, longest)) in of {
                let mut line = format!("key {key}: {}", seen.status);
                if let Some(kind) = seen.refused {
                    line += &format!(" {}", kind.word());
                }
                if let Some(route) = seen.route {
                    line += &format!(" {}", route.word());
                }
                if let Some((run, file)) = seen.log {
                    line += &format!(" {} of {}", file.word(), run.text());
                }
                lines.push(format!("{line}, {count} times, {longest} ms at most"));
            }
            if let Some(count) = self.rest.get(&KeyId::of(key).expect("it was one")) {
                lines.push(format!("key {key}: {count} more requests"));
            }
        }
        for (kind, (status, count)) in self.strangers {
            lines.push(match kind {
                Some(kind) => format!("no good key: {status} {}, {count} times", kind.word()),
                None => format!("no good key: closed with no answer, {count} times"),
            });
        }
        if self.not_taken > 0 {
            lines.push(format!(
                "{} lines of the server were not taken",
                self.not_taken
            ));
        }
        lines
    }
}

/// The log on the disk, once it can be opened.
struct Open {
    access: Arc<Access>,
    book: Book,
    /// Dropped with this, it ends the thread that shortens the log.
    _tidies: Tidies,
}

struct Keeper {
    home: Home,
    folder: ReadFolder,
    now: Box<dyn Fn() -> i64 + Send>,
    open: Option<Open>,
    /// Why it could not be written the last time. No log is given while there is one.
    problem: Option<String>,
    /// The keys of the list at the last look of each minute and at the one before.
    /// The server hands its counts over in a minute of its own, so those of a key
    /// that was taken out can come behind the next look.
    were_listed: [BTreeSet<KeyId>; 2],
    minute: Minute,
}

impl Keeper {
    fn new(home: Home, now: Box<dyn Fn() -> i64 + Send>) -> Keeper {
        Keeper {
            folder: ReadFolder::of(&home),
            were_listed: [listed(&ReadFolder::of(&home)), BTreeSet::new()],
            home,
            now,
            open: None,
            problem: None,
            minute: Minute::default(),
        }
    }

    /// The day's book, with its log open. The day before is written down first,
    /// or stays until it is.
    fn open(&mut self) -> Result<&mut Open, String> {
        let now = (self.now)();
        let day = day_of(now);
        if let Some(open) = &mut self.open {
            if open.book.day != day {
                write_down(open)?;
                open.book = book_of(&open.access, day, now)?;
            }
        } else {
            let access = self.folder.access(LOCK_WAIT);
            let access = Arc::new(access.map_err(|e| match e {
                LockError::Busy => "another read server has it open".to_string(),
                LockError::Io(e) => e.to_string(),
            })?);
            let book = book_of(&access, day, now)?;
            self.open = Some(Open {
                book,
                _tidies: keep_tidy(
                    self.home.clone(),
                    Arc::clone(&access),
                    tidy::IN_ALL,
                    clock::synchronised,
                ),
                access,
            });
        }
        self.open.as_mut().ok_or(String::new())
    }

    /// Say once that it cannot be written, and once that it can again.
    fn found(&mut self, done: Result<(), String>) -> bool {
        let problem = done.err().map(|why| {
            format!(
                "who reads which log cannot be written down, so the read server gives no log: {why}"
            )
        });
        match (&problem, self.problem.is_some()) {
            // The journal is for a person on the host: it has the folder, which the
            // served health file leaves out.
            (Some(why), false) => say(&format!(
                "WARN: {why} ({})",
                self.folder.log_dir().display()
            )),
            (None, true) => say("who reads which log is written again"),
            _ => {}
        }
        let is_news = problem.is_some() != self.problem.is_some();
        self.problem = problem;
        if is_news {
            self.note();
        }
        self.problem.is_none()
    }

    fn note(&self) {
        note(&self.home, (self.now)(), self.problem.clone());
    }

    /// Whether this read is on the disk, so that its answer may be sent.
    fn read(&mut self, key: &KeyId, run: &RunId, file: LogWord) -> bool {
        // The next minute tries again.
        if self.problem.is_some() {
            return false;
        }
        if !listed(&self.folder).contains(key) {
            self.minute.not_taken += 1;
            return false;
        }
        let now = (self.now)();
        let done = self.open().and_then(|open| {
            let (place, line) = open.book.place(key, run, file, now);
            if let Some(line) = line {
                let file = AccessFile::Day(open.book.day);
                let wrote = open.access.append(&file, &line);
                wrote.map_err(|e| e.to_string())?;
            }
            open.book.join(key, place, Span::once(now));
            Ok(())
        });
        self.found(done)
    }

    fn count(&mut self, seen: Seen, count: u64, longest: u64) {
        if let Some(key) = &seen.key {
            let was_listed = self.were_listed.iter().any(|keys| keys.contains(key));
            if !was_listed && !listed(&self.folder).contains(key) {
                self.minute.not_taken += 1;
                return;
            }
        }
        // A log that was given has its line, and the rest is a count.
        let is_log = seen.route.is_some_and(|r| r.word() == "read-log");
        let kept = self.open().map(|open| match (&seen.key, seen.refused) {
            (key, Some(kind)) => open.book.refused(key.as_ref(), kind, count),
            (Some(key), None) if !is_log => {
                if let Some(route) = seen.route {
                    open.book.answered(key, route, count);
                }
            }
            _ => {}
        });
        if kept.is_err() {
            self.found(kept);
        }
        self.minute.add(seen, count, longest);
    }

    fn closed(&mut self, count: u64) {
        let kept = self.open().map(|open| open.book.closed(count));
        if kept.is_err() {
            self.found(kept);
        }
        let of = self.minute.strangers.entry(None).or_default();
        of.1 = of.1.saturating_add(count);
    }

    /// The counts and last times of the day go to the disk, and the lines of the
    /// minute are given.
    fn each_minute(&mut self) -> Vec<String> {
        let is_broken = self.problem.is_some();
        let done = self.open().and_then(|open| {
            open.book.is_changed |= is_broken;
            write_down(open)
        });
        self.found(done);
        self.note();
        let last = std::mem::replace(&mut self.were_listed[0], listed(&self.folder));
        self.were_listed[1] = last;
        std::mem::take(&mut self.minute).lines()
    }

    /// Take in what the server said; the answer to it, if it wants one.
    fn hear(&mut self, told: Option<Told>) -> Option<Kept> {
        match told {
            Some(Told::Read { n, key, run, file }) => {
                let kept = self.read(&key, &run, file);
                return Some(Kept { n, kept });
            }
            Some(Told::Count {
                seen,
                count,
                longest,
            }) => self.count(seen, count, longest),
            Some(Told::Closed { count }) => self.closed(count),
            None => self.minute.not_taken = self.minute.not_taken.saturating_add(1),
        }
        None
    }
}

/// The keys of the list. None can be read: then there are none.
fn listed(folder: &ReadFolder) -> BTreeSet<KeyId> {
    let store = read_keys::load(folder).ok().flatten().unwrap_or_default();
    let ids = store.items.iter().filter_map(|i| i.label().id.as_deref());
    ids.filter_map(KeyId::of).collect()
}

/// The book of the day as its file has it. A file with a line that does not
/// read is kept under another name, and what does read goes on.
fn book_of(access: &Access, day: i64, now: i64) -> Result<Book, String> {
    let file = AccessFile::Day(day);
    let found = access.read(&file).map_err(|e| e.to_string())?;
    let found = found.unwrap_or_default();
    let mut book = Book::of(day, found.lines);
    if found.is_damaged {
        let aside = access.put_aside(&file, now).map_err(|e| e.to_string())?;
        say(&format!(
            "WARN: {} had lines that do not read and is kept as {}",
            file.name(),
            aside.display()
        ));
        access
            .replace(&file, &book.lines())
            .map_err(|e| e.to_string())?;
        book.is_changed = false;
    }
    Ok(book)
}

fn write_down(open: &mut Open) -> Result<(), String> {
    if open.book.is_changed {
        let file = AccessFile::Day(open.book.day);
        let wrote = open.access.replace(&file, &open.book.lines());
        wrote.map_err(|e| e.to_string())?;
        open.book.is_changed = false;
    }
    Ok(())
}

/// Shorten the log now and each hour, on a thread of its own, until the value
/// drops.
fn keep_tidy(home: Home, access: Arc<Access>, bound: u64, is_synchronised: fn() -> bool) -> Tidies {
    let (stop, stopped) = mpsc::channel::<()>();
    let (end, ended) = mpsc::channel();
    let started = thread::Builder::new()
        .name("tidy".to_string())
        .spawn(move || {
            // It closes with the thread, however that ends.
            let _end: Sender<()> = end;
            loop {
                let is_over = || stopped.try_recv() == Err(mpsc::TryRecvError::Disconnected);
                let now = time::now();
                let standing = ReadFolder::of(&home).standing(now, is_synchronised());
                let done = Tidy {
                    access: &access,
                    today: day_of(now),
                    keys: read_key::stay(&home),
                    is_clock_good: standing == Standing::Good,
                    bound,
                    is_over: &is_over,
                }
                .run();
                if let Err(e) = done {
                    say(&format!(
                        "WARN: the log of the reads was not shortened: {e}"
                    ));
                }
                if stopped.recv_timeout(TIDY_EVERY) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        });
    if let Err(e) = started {
        say(&format!("WARN: the log of the reads is not shortened: {e}"));
    }
    Tidies {
        stop: Some(stop),
        ended,
    }
}

/// The thread that shortens the log. It ends with this, and the program that it asks
/// for the clock with it, but one that is stuck is not waited for.
struct Tidies {
    stop: Option<Sender<()>>,
    /// Nothing is sent: it closes with the thread.
    ended: Receiver<()>,
}

impl Drop for Tidies {
    fn drop(&mut self) {
        self.stop = None;
        let _ = self.ended.recv_timeout(ENDS_WITHIN);
    }
}

/// What the keeper says of itself each minute, for the health run: nobody but the
/// keeper knows whether a log is given.
#[derive(Serialize, Deserialize)]
struct Note {
    time: String,
    /// Why no log is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
}

/// One that cannot be written grows old, and the health file says that.
pub(crate) fn note(home: &Home, now: i64, problem: Option<String>) {
    let time = time::iso(now);
    let text = serde_json::to_vec(&Note { time, problem }).expect("a note serialises");
    let path = home.state(State::ReadKeeper);
    let _ = path.parent().map(fs::create_dir_all);
    let _ = write_atomic(&path, &text, 0o600, &Temp::Pid);
}

/// What the health file says of the kept log: why the server that runs gives no log.
/// None when it does, and when none runs.
pub(crate) fn health(home: &Home, now: i64) -> Option<String> {
    super::may_listen(home.root())
        .then(|| said(home, now))
        .flatten()
}

fn said(home: &Home, now: i64) -> Option<String> {
    let text = fs::read(home.state(State::ReadKeeper)).ok();
    let note: Option<Note> = text.and_then(|text| serde_json::from_slice(&text).ok());
    let is_new = |note: &Note| {
        time::from_iso(&note.time).is_some_and(|at| at.abs_diff(now) <= OLD_AFTER.as_secs())
    };
    match note.filter(is_new) {
        Some(note) => note.problem,
        None => Some(
            "the read server has not said for minutes whether it can write down who reads which log, so it may give none: see the journal of tehas-read.service"
                .to_string(),
        ),
    }
}

/// The keeper at work. It ends with the server's words.
pub(super) struct Keeping {
    ended: Receiver<()>,
    /// To wait on: it is ready when the keeper has ended.
    ready: UnixStream,
}

impl AsFd for Keeping {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.ready.as_fd()
    }
}

impl Keeping {
    /// `says` and `hears` are the container's standard output and input.
    pub fn start(home: Home, says: ChildStdout, hears: ChildStdin) -> std::io::Result<Keeping> {
        // A server that does not listen must not stop the writing.
        let flags = fcntl_getfl(&hears)?;
        fcntl_setfl(&hears, flags | OFlags::NONBLOCK)?;
        let (tell, told) = mpsc::sync_channel(WAITING);
        let (end, ended) = mpsc::channel();
        let (ready, open) = UnixStream::pair()?;
        thread::Builder::new()
            .name("server's words".to_string())
            .spawn(move || listen(says, &tell))?;
        thread::Builder::new()
            .name("keeper".to_string())
            .spawn(move || {
                // They close with the thread, however that ends.
                let _end = (end, open);
                let keeper = Keeper::new(home, Box::new(time::now));
                keep(keeper, &told, hears, EVERY);
            })?;
        Ok(Keeping { ended, ready })
    }

    /// Wait until the last words are written down, but not for ever. The
    /// container must be gone.
    pub fn end(self) {
        let _ = self.ended.recv_timeout(ENDS_WITHIN);
    }
}

/// Until the server's words have ended.
fn keep(mut keeper: Keeper, told: &Receiver<Option<Told>>, mut hears: impl Write, every: Duration) {
    // Whether it can be written is found out before the first log is asked for.
    keeper.each_minute();
    let mut next = Instant::now() + every;
    let print = |lines: Vec<String>| lines.iter().for_each(|line| say(&format!("read: {line}")));
    loop {
        match told.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(told) => {
                if let Some(answer) = keeper.hear(told) {
                    let _ = hears.write_all(&line_of(&answer));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if Instant::now() >= next {
            print(keeper.each_minute());
            next = Instant::now() + every;
        }
    }
    print(keeper.each_minute());
}

/// Hand on each line of `says`, None for one that is no [`Told`]. It ends with
/// the output or with the keeper.
fn listen(says: impl Read, tell: &SyncSender<Option<Told>>) {
    let mut says = BufReader::new(says);
    let mut line = Vec::new();
    loop {
        line.clear();
        let most = LINE_MOST as u64 + 1;
        match says.by_ref().take(most).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let is_whole = line.ends_with(b"\n");
        let told = is_whole
            .then(|| serde_json::from_slice(&line).ok())
            .flatten();
        // What is left of a long one is no line of its own.
        if !is_whole && !skip_line(&mut says) {
            return;
        }
        if tell.send(told).is_err() {
            return;
        }
    }
}

/// Read to the end of a line. False when there is none.
fn skip_line(says: &mut impl BufRead) -> bool {
    loop {
        let (len, is_end) = match says.fill_buf() {
            Ok([]) | Err(_) => return false,
            Ok(some) => match some.iter().position(|b| *b == b'\n') {
                Some(at) => (at + 1, true),
                None => (some.len(), false),
            },
        };
        says.consume(len);
        if is_end {
            return true;
        }
    }
}

#[cfg(test)]
#[path = "keeper_tests.rs"]
mod tests;
