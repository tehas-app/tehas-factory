//! What no call has written yet: the events of issues, the runs and the
//! planning turns, one small file each, in a folder beside the database
//! ([`State::AnalyticsSpool`]).
//!
//! The programs that call this one stop it after a few seconds, at any
//! instruction, so a fact is kept here before the database is opened and
//! taken away once the database has it. What a stopped run leaves, the next
//! run that writes takes up ([`write_kept`]).
//!
//! Nothing is written twice. An issue has each event once, by the key of
//! `issue_events`, and the first one written stands; a run and a turn have
//! one row by their id, which a run written again replaces and a turn written
//! again leaves. So a run stopped between the commit and the removal of the
//! file, or two runs that take up the same file at once, change nothing.
//!
//! The name of a file is when it was kept, in milliseconds, and the process:
//! names in order are facts in the order they came. An event's text is one
//! line, `<issue> <event> <epoch seconds>`. A run's is one line of JSON,
//! `{"work": {...}}` or `{"plan": {...}}`: the row as it stood when the run
//! ended ([`Run`]), its texts cut and masked as the database holds them,
//! since the files it was read from may be gone by then. The line's end says
//! the text is whole.

use crate::run::{self, Run};
use crate::{db, plan};
use rusqlite::{Connection, ErrorCode};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tehas_core::file::{read_regular, ReadError};
use tehas_core::grammar::digits;
use tehas_core::home::{Home, State};
use tehas_core::time::now_ms;

/// The two kinds of kept files, by the extension of their names, and the
/// bounds of each.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Event,
    Run,
}

impl Kind {
    const ALL: [Kind; 2] = [Kind::Event, Kind::Run];

    fn extension(self) -> &'static str {
        match self {
            Kind::Event => "event",
            Kind::Run => "run",
        }
    }

    /// The most files of the kind the folder holds. One past it is not kept,
    /// which is said, and is then written now or not at all; the older ones
    /// stay. A run's file is thousands of times an event's, and a factory
    /// makes far fewer runs than events.
    fn most(self) -> usize {
        match self {
            Kind::Event => 1000,
            Kind::Run => 100,
        }
    }

    /// The most bytes of one file. An event's longest line is well under it.
    /// A run with the most gate runs its reader takes is under it too.
    fn max_bytes(self) -> u64 {
        match self {
            Kind::Event => 64,
            Kind::Run => 512 << 10,
        }
    }

    /// How long a file may wait. An event says no more than an issue's number
    /// and a time, so it has no limit; a run says more about the work.
    fn max_age(self) -> Option<Duration> {
        match self {
            Kind::Event => None,
            Kind::Run => Some(Duration::from_secs(30 * 86_400)),
        }
    }
}

/// How many files one transaction takes up, so a run that is stopped on the
/// way leaves fewer for the next one.
const BATCH: usize = 100;
/// A file still being written after this long was left by a stopped run.
const UNFINISHED: Duration = Duration::from_secs(3600);

const UNDONE: &str = "new";

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub issue: i64,
    pub event: String,
    pub at: i64,
}

impl Event {
    fn line(&self) -> String {
        format!("{} {} {}\n", self.issue, self.event, self.at)
    }

    fn parse(bytes: &[u8]) -> Option<Event> {
        let line = std::str::from_utf8(bytes).ok()?.strip_suffix('\n')?;
        let words: Vec<&str> = line.split(' ').collect();
        let [issue, event, at] = words[..] else {
            return None;
        };
        db::EVENTS.contains(&event).then_some(())?;
        Some(Event {
            issue: digits(issue, 9, false)?,
            event: event.to_string(),
            at: digits(at, 12, true)?,
        })
    }
}

/// A run or a planning turn that ended, by the kind of its row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ended {
    Work(Run),
    Plan(Run),
}

/// What a call records and a file keeps.
#[derive(Debug, Clone, PartialEq)]
pub enum Fact {
    Event(Event),
    Run(Box<Ended>),
}

impl Fact {
    pub fn run(ended: Ended) -> Fact {
        Fact::Run(Box::new(ended))
    }

    /// The fact as the program's messages name it.
    pub fn noun(&self) -> &'static str {
        match self {
            Fact::Event(_) => "event",
            Fact::Run(r) => match **r {
                Ended::Work(_) => "run",
                Ended::Plan(_) => "planning turn",
            },
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Fact::Event(_) => Kind::Event,
            Fact::Run(_) => Kind::Run,
        }
    }

    fn text(&self) -> Result<String, String> {
        match self {
            Fact::Event(e) => Ok(e.line()),
            Fact::Run(r) => serde_json::to_string(r)
                .map(|t| t + "\n")
                .map_err(|e| e.to_string()),
        }
    }

    fn parse(kind: Kind, bytes: &[u8]) -> Option<Fact> {
        if kind == Kind::Event {
            return Event::parse(bytes).map(Fact::Event);
        }
        let ended: Ended = serde_json::from_slice(bytes.strip_suffix(b"\n")?).ok()?;
        let (word, run) = match &ended {
            Ended::Work(r) => ("work", r),
            Ended::Plan(r) => ("plan", r),
        };
        // The id is the row's key: one that is not made of its run is not ours.
        let ours = run.issue > 0 && run.started > 0;
        (ours && run.id == format!("{word}-{}-{}", run.issue, run.started))
            .then(|| Fact::run(ended))
    }

    /// Writes the fact in its caller's transaction. Written again it leaves
    /// one row.
    pub fn insert(&self, tx: &Connection) -> rusqlite::Result<()> {
        match self {
            Fact::Event(e) => db::event(tx, e.issue, &e.event, e.at).map(|_| ()),
            Fact::Run(r) => match &**r {
                Ended::Work(run) => run::insert(tx, run),
                Ended::Plan(run) => plan::insert(tx, run),
            },
        }
    }
}

fn dir(home: &Path) -> PathBuf {
    Home::new(home).state(State::AnalyticsSpool)
}

/// Keeps a fact for a later run. The file is written under another name and
/// renamed, so no run reads half of one. It is not synced: a stopped program
/// loses nothing by that, and on the slow disk this is for a sync can take
/// longer than the caller waits. A power cut can lose the last few.
pub fn keep(home: &Path, fact: &Fact) -> Result<(), String> {
    let (dir, kind, text) = (dir(home), fact.kind(), fact.text()?);
    if text.len() as u64 > kind.max_bytes() {
        return Err(format!(
            "it is {} bytes, and a file may hold {}",
            text.len(),
            kind.max_bytes()
        ));
    }
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    // One that was there already may be wider. The files are private anyway,
    // and what a link names is not ours to change.
    if fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        let _ = fs::set_permissions(&dir, Permissions::from_mode(0o700));
    }
    let unread = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    // A file that is of neither kind counts for both.
    let other = |e: &fs::DirEntry| {
        let name = e.file_name();
        let of = name.to_str().and_then(kept_name).map(|(k, _)| k);
        of.is_some_and(|k| k != kind)
    };
    let files = fs::read_dir(&dir).map_err(unread)?;
    if files.flatten().filter(|e| !other(e)).count() >= kind.most() {
        return Err(format!(
            "{} holds {} files, the most it may",
            dir.display(),
            kind.most()
        ));
    }
    begin(&dir, &text)
        .and_then(|unfinished| finish(&unfinished, kind))
        .map_err(|e| format!("cannot write in {}: {e}", dir.display()))
}

/// Writes a text whole under a name no run takes up, and gives the file.
fn begin(dir: &Path, text: &str) -> std::io::Result<PathBuf> {
    let unfinished = dir.join(format!("{:020}-{}.{UNDONE}", now_ms(), std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&unfinished)?;
    if let Err(e) = file.write_all(text.as_bytes()) {
        let _ = fs::remove_file(&unfinished);
        return Err(e);
    }
    Ok(unfinished)
}

/// Gives a file the name under which a run takes it up.
fn finish(unfinished: &Path, kind: Kind) -> std::io::Result<()> {
    fs::rename(unfinished, unfinished.with_extension(kind.extension()))
}

/// The kind of a finished file and when it was kept, in milliseconds, from the
/// name [`keep`] gives it; None for any other name.
fn kept_name(name: &str) -> Option<(Kind, u64)> {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (stem, extension) = name.split_once('.')?;
    let kind = Kind::ALL.into_iter().find(|k| k.extension() == extension)?;
    let (ms, pid) = stem.split_once('-')?;
    (ms.len() == 20 && number(ms) && number(pid)).then_some(())?;
    Some((kind, ms.parse().ok()?))
}

/// A finished file of the folder.
#[derive(Debug)]
struct Kept {
    path: PathBuf,
    kind: Kind,
    /// When it was kept, in milliseconds.
    at: u64,
}

/// The kept files, in the order the facts came. A file of any other name, and
/// a directory of any name, is not ours and is left alone, except what a
/// stopped run did not finish.
fn kept(dir: &Path) -> Vec<Kept> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            if e.kind() != ErrorKind::NotFound {
                eprintln!("analytics: WARN cannot read {}: {e}", dir.display());
            }
            return Vec::new();
        }
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if let Some((kind, at)) = name.to_str().and_then(kept_name) {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                files.push(Kept { path, kind, at });
            }
        } else if path.extension().is_some_and(|x| x == UNDONE)
            && entry.metadata().is_ok_and(|m| {
                m.is_file()
                    && m.modified()
                        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > UNFINISHED))
            })
        {
            let _ = fs::remove_file(&path);
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

/// Removes the files that have waited longer than their kind may, and says
/// so. Called before the database is opened, so it holds also while no call
/// gets to write.
pub fn expire(home: &Path) {
    let now = u64::try_from(now_ms()).unwrap_or(0);
    for file in kept(&dir(home)) {
        let age = Duration::from_millis(now.saturating_sub(file.at));
        if let Some(limit) = file.kind.max_age().filter(|limit| age > *limit) {
            let days = limit.as_secs() / 86_400;
            lose(&file, &format!("it waited more than {days} days"));
        }
    }
}

fn remove(file: &Path) {
    match fs::remove_file(file) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            eprintln!("analytics: WARN cannot remove {}: {e}", file.display());
        }
        _ => {}
    }
}

/// The fact of a kept file, None when there is none to write: another run
/// took it up, it cannot be read now, or it holds no fact of its kind. The
/// last is said and removed, or every later run would meet it again.
fn read(kept: &Kept) -> Option<Fact> {
    let file = &kept.path;
    let why = match read_regular(file, kept.kind.max_bytes()) {
        Ok((bytes, _)) => match Fact::parse(kept.kind, &bytes) {
            Some(fact) => return Some(fact),
            None => "it is cut or not of its kind",
        },
        Err(ReadError::Io(e)) if e.kind() == ErrorKind::NotFound => return None,
        Err(ReadError::Replaced) => return None,
        Err(ReadError::Io(e)) => {
            eprintln!("analytics: WARN cannot read {}: {e}", file.display());
            return None;
        }
        Err(ReadError::NotRegular) => "it is not a file",
        Err(ReadError::TooLarge) => "it is too long for its kind",
    };
    lose(kept, why);
    None
}

/// Says that a kept file cannot be written, now or later, and removes it.
fn lose(kept: &Kept, why: &str) {
    eprintln!(
        "analytics: WARN a kept {} is lost: {}: {why}",
        kept.kind.extension(),
        kept.path.display()
    );
    remove(&kept.path);
}

/// Writes every kept fact, in the order they came and each at its own time,
/// and removes a file only after the commit that holds its fact. On an error
/// the files not written yet stay for the next run.
pub fn write_kept(home: &Path, conn: &Connection) -> Result<(), String> {
    let file = db::path(home);
    write_batches(home, conn, |work| db::write(&file, "what was kept", work))
}

/// [`write_kept`] with one bound for all of it: a write waits for the lock
/// only for what is left of `wait`, and none starts after it.
pub fn write_kept_within(home: &Path, conn: &Connection, wait: Duration) -> Result<(), String> {
    let start = Instant::now();
    write_batches(home, conn, |work| {
        let left = wait
            .checked_sub(start.elapsed())
            .ok_or("the time to write them ran out")?;
        conn.busy_timeout(left)
            .and_then(|()| work())
            .map_err(|e| e.to_string())
    })
}

fn write_batches(
    home: &Path,
    conn: &Connection,
    write: impl Fn(&dyn Fn() -> rusqlite::Result<()>) -> Result<(), String>,
) -> Result<(), String> {
    for batch in kept(&dir(home)).chunks(BATCH) {
        let read: Vec<(&Kept, Fact)> = batch.iter().filter_map(|f| Some((f, read(f)?))).collect();
        if read.is_empty() {
            continue;
        }
        // The files the database refused, with its words: made anew by each
        // try of the write.
        let refused = RefCell::new(Vec::new());
        write(&|| {
            let mut refused = refused.borrow_mut();
            refused.clear();
            let tx = conn.unchecked_transaction()?;
            for (f, fact) in &read {
                refused.push(insert_or_refuse(&tx, f.kind, fact)?);
            }
            tx.commit()
        })?;
        for ((f, _), refused) in read.iter().zip(refused.into_inner()) {
            match refused {
                Some(why) => lose(f, &why),
                None => remove(&f.path),
            }
        }
    }
    Ok(())
}

/// Writes one kept fact in the transaction. A run the schema has no room for,
/// such as one with a word of another release, is left out with the database's
/// words: as an error it would keep back every fact behind it, at every call.
fn insert_or_refuse(tx: &Connection, kind: Kind, fact: &Fact) -> rusqlite::Result<Option<String>> {
    if kind == Kind::Event {
        return fact.insert(tx).map(|()| None);
    }
    tx.execute_batch("SAVEPOINT kept")?;
    let refused = match fact.insert(tx) {
        Ok(()) => None,
        Err(e) if e.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {
            // The insert takes the run's older row away first: that one comes
            // back. Only the row of `runs` can be refused. The rows under it
            // have no CHECK, their NOT NULL columns are never null in `Run`,
            // their keys are counted or replaced, and their run is there.
            tx.execute_batch("ROLLBACK TO kept")?;
            Some(e.to_string())
        }
        Err(e) => return Err(e),
    };
    tx.execute_batch("RELEASE kept")?;
    Ok(refused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{execute, Cmd};
    use std::os::unix::fs::symlink;
    use std::time::SystemTime;
    use tehas_core::testdir::TestDir;

    const NOW: i64 = 1_800_000_000;

    fn home(name: &str) -> TestDir {
        TestDir::new(&format!("spool-{name}"))
    }

    const MAX_KEPT: usize = 1000;

    fn event(issue: i64, at: i64) -> Fact {
        Fact::Event(Event {
            issue,
            event: "ended".to_string(),
            at,
        })
    }

    /// A run of `issue` with a row in each table under it.
    fn ended_run(issue: i64) -> Run {
        Run {
            id: format!("work-{issue}-{}", NOW - 600),
            issue,
            started: NOW - 600,
            ended: Some(NOW),
            seconds: Some(600),
            outcome: Some("offered".to_string()),
            input: Some(1200),
            output: Some(34),
            steps: vec![run::Step {
                step: "build".to_string(),
                round: 1,
                ..run::Step::default()
            }],
            roles: vec![run::Role {
                role: "driver".to_string(),
                input: Some(1200),
                ..run::Role::default()
            }],
            gates: vec![run::GateRun {
                command: Some("verify".to_string()),
                ms: Some(9),
                ..run::GateRun::default()
            }],
            ..Run::default()
        }
    }

    fn work(run: Run) -> Fact {
        Fact::run(Ended::Work(run))
    }

    fn turn(issue: i64, ended: i64) -> Fact {
        Fact::run(Ended::Plan(Run {
            id: format!("plan-{issue}-{}", NOW - 600),
            issue,
            started: NOW - 600,
            ended: Some(ended),
            ..Run::default()
        }))
    }

    /// The call that records a run of `issue`, its facts written for it.
    fn run_call(home: &Path, issue: i64) -> Cmd {
        let (at, started) = (tehas_core::time::iso(NOW), NOW - 600);
        let facts = home.join(format!("facts-{issue}.json"));
        fs::write(
            &facts,
            format!(r#"{{"line":{{"at":"{at}","started":{started}}}}}"#),
        )
        .unwrap();
        let given = run::Given {
            facts: Some(facts),
            ..run::Given::default()
        };
        Cmd::Run(issue, given)
    }

    fn text(fact: &Fact) -> String {
        fact.text().unwrap()
    }

    /// The name of a run's file kept `age` before now.
    fn run_name(age: Duration) -> String {
        format!("{:020}-1.run", now_ms() - age.as_millis() as i64)
    }

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    /// The runs: id, end and input tokens.
    fn runs(conn: &Connection) -> Vec<(String, i64, Option<i64>)> {
        let mut q = conn
            .prepare("SELECT id, ended, input FROM runs ORDER BY id")
            .unwrap();
        let rows = q
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn put(home: &Path, name: &str, text: &[u8]) -> PathBuf {
        fs::create_dir_all(dir(home)).unwrap();
        let file = dir(home).join(name);
        fs::write(&file, text).unwrap();
        file
    }

    /// The name of the `n`th file kept.
    fn name(n: usize) -> String {
        format!("{n:020}-1.event")
    }

    fn rows(conn: &Connection) -> Vec<(i64, i64)> {
        let mut q = conn
            .prepare("SELECT issue, at FROM issue_events ORDER BY rowid")
            .unwrap();
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn open(home: &Path) -> Connection {
        db::open(home, NOW).unwrap().0
    }

    #[test]
    fn a_kept_event_is_private_and_goes_once_it_is_written() {
        let home = home("private");
        keep(&home, &event(7, NOW)).unwrap();
        let files = kept(&dir(&home));
        let [file] = &files[..] else {
            panic!("{files:?}")
        };
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir(&home)), mode(&file.path)), (0o700, 0o600));
        let conn = open(&home);
        write_kept(&home, &conn).unwrap();
        assert_eq!(rows(&conn), [(7, NOW)]);
        assert_eq!(fs::read_dir(dir(&home)).unwrap().count(), 0);
    }

    /// A run kept before a run had a fault class is written as it was: a
    /// word is not worked out for it afterwards. A newer one keeps its word.
    #[test]
    fn a_kept_run_has_the_fault_class_its_file_holds() {
        let home = home("fault");
        let conn = open(&home);
        let failed = |issue| Run {
            outcome: Some("failed".to_string()),
            failure_kind: Some("verify-failed".to_string()),
            ..ended_run(issue)
        };
        let new = Run {
            fault_class: Some("model".to_string()),
            retry: Some(false),
            ..failed(8)
        };
        let before = text(&work(failed(7))).replace(r#""fault_class":null,"retry":null,"#, "");
        assert!(!before.contains("fault_class"), "{before}");
        put(&home, &run_name(Duration::ZERO), before.as_bytes());
        write_kept(&home, &conn).unwrap();
        for fact in [work(new), turn(9, NOW)] {
            keep(&home, &fact).unwrap();
            write_kept(&home, &conn).unwrap();
        }
        let mut q = conn
            .prepare("SELECT issue, fault_class, retry FROM runs ORDER BY issue")
            .unwrap();
        let rows: Vec<(i64, Option<String>, Option<bool>)> = q
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            rows,
            [
                (7, None, None),
                (8, Some("model".to_string()), Some(false)),
                (9, None, None)
            ]
        );
    }

    #[test]
    fn a_folder_that_was_wider_is_made_private() {
        let home = home("wider");
        fs::create_dir_all(dir(&home)).unwrap();
        fs::set_permissions(dir(&home), Permissions::from_mode(0o755)).unwrap();
        keep(&home, &event(7, NOW)).unwrap();
        let mode = fs::metadata(dir(&home)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn a_link_in_the_folder_s_place_leaves_the_mode_of_what_it_names() {
        let home = home("link");
        let other = home.join("other");
        fs::create_dir(&other).unwrap();
        fs::set_permissions(&other, Permissions::from_mode(0o755)).unwrap();
        fs::create_dir_all(dir(&home).parent().unwrap()).unwrap();
        symlink(&other, dir(&home)).unwrap();
        keep(&home, &event(7, NOW)).unwrap();
        let mode = fs::metadata(&other).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }

    /// The bound is one for all the batches. A millisecond is gone long before
    /// ten batches are read, committed and removed; what is not written stays.
    #[test]
    fn the_wait_of_a_copy_is_one_bound_over_all_batches() {
        let home = home("bound");
        for i in 0..MAX_KEPT {
            put(
                &home,
                &name(i),
                format!("{} ended {NOW}\n", i + 1).as_bytes(),
            );
        }
        let conn = open(&home);
        let why = write_kept_within(&home, &conn, Duration::from_millis(1)).unwrap_err();
        assert_eq!(why, "the time to write them ran out");
        assert_eq!(rows(&conn).len() + kept(&dir(&home)).len(), MAX_KEPT);
        write_kept_within(&home, &conn, Duration::from_secs(600)).unwrap();
        assert_eq!(rows(&conn).len(), MAX_KEPT);
        // The last write was given what was left, not the whole again.
        let last: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert!(last < 600_000, "{last}");
    }

    /// The two halves of [`keep`]: between them the file is whole, and still
    /// no run takes it up or removes it.
    #[test]
    fn an_event_in_progress_is_taken_up_only_once_it_has_its_name() {
        let home = home("progress");
        let conn = open(&home);
        fs::create_dir_all(dir(&home)).unwrap();
        let unfinished = begin(&dir(&home), &text(&event(7, NOW))).unwrap();
        let named = |x: &str| {
            let files = fs::read_dir(dir(&home)).unwrap().flatten();
            files
                .filter(|e| e.path().extension().is_some_and(|y| y == x))
                .count()
        };
        assert_eq!((named(UNDONE), named("event")), (1, 0));
        write_kept(&home, &conn).unwrap();
        assert_eq!(rows(&conn), []);
        assert!(unfinished.exists());
        finish(&unfinished, Kind::Event).unwrap();
        assert_eq!((named(UNDONE), named("event")), (0, 1));
        write_kept(&home, &conn).unwrap();
        assert_eq!(rows(&conn), [(7, NOW)]);
    }

    /// The file a run stopped after its commit did not remove.
    #[test]
    fn a_file_met_again_after_its_commit_changes_nothing() {
        let home = home("again");
        let conn = open(&home);
        for at in [NOW, NOW - 50] {
            let file = put(&home, &name(1), format!("7 ended {at}\n").as_bytes());
            write_kept(&home, &conn).unwrap();
            assert_eq!(rows(&conn), [(7, NOW)]);
            assert!(!file.exists());
        }
    }

    #[test]
    fn many_are_written_in_the_order_they_came_and_at_their_own_time() {
        let home = home("order");
        let n = 2 * BATCH + 1;
        let given: Vec<(i64, i64)> = (1..=n as i64).map(|i| (i, NOW - i)).collect();
        for (i, (issue, at)) in given.iter().enumerate().rev() {
            put(&home, &name(i), format!("{issue} ended {at}\n").as_bytes());
        }
        let conn = open(&home);
        write_kept(&home, &conn).unwrap();
        assert_eq!(rows(&conn), given);
    }

    #[test]
    fn runs_that_take_up_the_same_files_at_once_write_each_event_once() {
        let home = home("at-once");
        for i in 0..150 {
            put(
                &home,
                &name(i),
                format!("{} ended {NOW}\n", i + 1).as_bytes(),
            );
        }
        drop(open(&home));
        let start = std::sync::Barrier::new(4);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    let conn = open(&home);
                    start.wait();
                    write_kept(&home, &conn).unwrap();
                });
            }
        });
        let mut all = rows(&open(&home));
        all.sort();
        assert_eq!(all, (1..=150).map(|i| (i, NOW)).collect::<Vec<_>>());
        assert_eq!(kept(&dir(&home)).len(), 0);
    }

    #[test]
    fn a_file_that_is_cut_or_no_event_is_removed_and_one_that_is_not_ours_stays() {
        let home = home("cut");
        let bad = [
            "",
            "7 ended 18000",
            "7 shipped 1800000000\n",
            "0 ended 1800000000\n",
            "7 ended -1\n",
            "7 ended 1 2\n",
            "\0\0\0\0",
        ];
        for (i, text) in bad.iter().enumerate() {
            put(&home, &name(i), text.as_bytes());
        }
        put(&home, &name(20), &[b'7'; 4096]);
        put(&home, &name(30), format!("8 ended {NOW}\n").as_bytes());
        let ours = put(&home, "outside", b"9 ended 1800000000\n");
        symlink(&ours, dir(&home).join(name(40))).unwrap();
        let folder = dir(&home).join(name(50));
        fs::create_dir(&folder).unwrap();
        let fresh = put(&home, "00000000000000000001-1.new", b"7 en");
        let stale = put(&home, "00000000000000000002-1.new", b"7 en");
        fs::File::options()
            .write(true)
            .open(&stale)
            .unwrap()
            .set_modified(SystemTime::now() - 2 * UNFINISHED)
            .unwrap();
        let conn = open(&home);
        write_kept(&home, &conn).unwrap();
        assert_eq!(rows(&conn), [(8, NOW)]);
        assert_eq!(kept(&dir(&home)).len(), 0);
        assert!(ours.exists() && folder.exists() && fresh.exists() && !stale.exists());
    }

    /// At the bound the older events stay, and the new one is still written
    /// by a run that can write.
    #[test]
    fn a_full_folder_takes_no_more_and_the_event_is_still_written_now() {
        let home = home("full");
        for i in 0..MAX_KEPT {
            put(
                &home,
                &name(i),
                format!("{} ended {NOW}\n", i + 1).as_bytes(),
            );
        }
        let new = MAX_KEPT as i64 + 1;
        let why = keep(&home, &event(new, NOW)).unwrap_err();
        assert!(why.ends_with("holds 1000 files, the most it may"), "{why}");
        let only = Cmd::Keep(new, "ended".to_string(), None);
        assert_eq!(execute(&home, &only, NOW).unwrap_err().0, 73);
        assert_eq!(kept(&dir(&home)).len(), MAX_KEPT);
        execute(&home, &Cmd::Event(new, "ended".to_string(), None), NOW).unwrap();
        assert_eq!(rows(&open(&home)).len(), MAX_KEPT + 1);
        assert_eq!(kept(&dir(&home)).len(), 0);
    }

    /// A folder that cannot be made stands for a full disk and for one that
    /// may not be written: a file is in its place.
    #[test]
    fn an_event_that_cannot_be_kept_is_still_written_now() {
        let home = home("no-folder");
        fs::create_dir_all(dir(&home).parent().unwrap()).unwrap();
        fs::write(dir(&home), "").unwrap();
        let (code, why) =
            execute(&home, &Cmd::Keep(7, "ended".to_string(), None), NOW).unwrap_err();
        assert_eq!(code, 73);
        assert!(why.starts_with("the event is not kept for a later run: "));
        execute(&home, &Cmd::Event(7, "ended".to_string(), None), NOW).unwrap();
        assert_eq!(rows(&open(&home)), [(7, NOW)]);
    }

    /// A database that refuses the write leaves the files for the next run.
    #[test]
    fn a_write_that_fails_leaves_the_event_kept() {
        let home = home("refused");
        let conn = open(&home);
        conn.execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON issue_events
             BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .unwrap();
        let cmd = Cmd::Event(7, "ended".to_string(), None);
        let (code, why) = execute(&home, &cmd, NOW).unwrap_err();
        assert_eq!(code, 70);
        assert!(
            why.ends_with("; the event is kept for a later run"),
            "{why}"
        );
        assert_eq!(kept(&dir(&home)).len(), 1);
        conn.execute_batch("DROP TRIGGER full").unwrap();
        execute(&home, &Cmd::Prune, NOW + 60).unwrap();
        assert_eq!(rows(&conn), [(7, NOW)]);
    }

    #[test]
    fn a_kept_run_is_private_and_goes_once_its_rows_are_written() {
        let home = home("run");
        keep(&home, &work(ended_run(7))).unwrap();
        // A name is a millisecond's and a process's, and both are kept here.
        std::thread::sleep(Duration::from_millis(2));
        keep(&home, &turn(8, NOW - 5)).unwrap();
        let files = kept(&dir(&home));
        assert_eq!(files.len(), 2);
        for f in &files {
            let mode = fs::metadata(&f.path).unwrap().permissions().mode();
            assert_eq!((f.kind, mode & 0o777), (Kind::Run, 0o600));
        }
        let conn = open(&home);
        write_kept(&home, &conn).unwrap();
        let start = NOW - 600;
        assert_eq!(
            runs(&conn),
            [
                (format!("plan-8-{start}"), NOW - 5, None),
                (format!("work-7-{start}"), NOW, Some(1200))
            ]
        );
        for table in ["run_steps", "run_roles", "run_gate_runs"] {
            assert_eq!(count(&conn, table), 1, "{table}");
        }
        assert_eq!(fs::read_dir(dir(&home)).unwrap().count(), 0);
    }

    /// The file a run stopped after its commit did not remove. A turn met
    /// again with another end keeps the first, as the poll's second call does.
    #[test]
    fn a_run_or_turn_met_again_after_its_commit_leaves_one_row() {
        let home = home("run-again");
        let conn = open(&home);
        for ended in [NOW, NOW + 60] {
            put(
                &home,
                "00000000000000000001-1.run",
                text(&work(ended_run(7))).as_bytes(),
            );
            put(
                &home,
                "00000000000000000002-1.run",
                text(&turn(8, ended)).as_bytes(),
            );
            write_kept(&home, &conn).unwrap();
            let ends: Vec<i64> = runs(&conn).iter().map(|r| r.1).collect();
            assert_eq!(ends, [NOW, NOW]);
            for table in ["run_steps", "run_roles", "run_gate_runs"] {
                assert_eq!(count(&conn, table), 1, "{table}");
            }
            assert_eq!(kept(&dir(&home)).len(), 0);
        }
    }

    /// The text of a file as v2.3 writes it, with a key of a later release and
    /// without most of its own. A release that no longer reads it loses the
    /// runs a host kept over its update.
    #[test]
    fn the_text_of_a_kept_run_stays_readable() {
        let line = r#"{"work":{"id":"work-7-1799999400","issue":7,"started":1799999400,"ended":1800000000,"input":1200,"new_key":[1],"steps":[{"step":"build","round":1}],"roles":[{"role":"driver","cache_read":5}],"gates":[{"command":"verify","ok":true,"ms":9}]}}"#;
        let home = home("text");
        put(
            &home,
            "00000000000000000001-1.run",
            format!("{line}\n").as_bytes(),
        );
        let conn = open(&home);
        write_kept(&home, &conn).unwrap();
        assert_eq!(
            runs(&conn),
            [("work-7-1799999400".to_string(), NOW, Some(1200))]
        );
        for (table, column, want) in [
            ("run_steps", "round", 1),
            ("run_roles", "cache_read", 5),
            ("run_gate_runs", "ms", 9),
        ] {
            let got: i64 = conn
                .query_row(&format!("SELECT {column} FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(got, want, "{table}");
        }
    }

    #[test]
    fn a_run_s_file_that_is_cut_or_not_its_own_is_removed() {
        let home = home("run-cut");
        let whole = text(&work(ended_run(7)));
        let bad = [
            whole.trim_end().to_string(),
            whole[..whole.len() / 2].to_string(),
            whole.replace("work-7-", "work-8-"),
            whole.replace("\"work\":", "\"plan\":"),
            whole.replace("\"work\":", "\"other\":"),
            format!("7 ended {NOW}\n"),
        ];
        for (i, text) in bad.iter().enumerate() {
            put(&home, &format!("{i:020}-1.run"), text.as_bytes());
        }
        let long = vec![b' '; Kind::Run.max_bytes() as usize + 1];
        put(&home, "00000000000000000030-1.run", &long);
        let conn = open(&home);
        write_kept(&home, &conn).unwrap();
        assert_eq!(count(&conn, "runs"), 0);
        assert_eq!(kept(&dir(&home)).len(), 0);
    }

    /// The two kinds have bounds of their own, so neither takes the other's
    /// room, and a run past a bound is still written by a call that can.
    #[test]
    fn runs_are_bounded_in_number_and_size_apart_from_events() {
        let home = home("run-full");
        for i in 0..MAX_KEPT {
            put(
                &home,
                &name(i),
                format!("{} ended {NOW}\n", i + 1).as_bytes(),
            );
        }
        for i in 1..=100 {
            keep(&home, &turn(i, NOW)).unwrap();
            // A name is a millisecond's, and one process makes them all here.
            std::thread::sleep(Duration::from_millis(2));
        }
        let why = keep(&home, &turn(101, NOW)).unwrap_err();
        assert!(why.ends_with("holds 100 files, the most it may"), "{why}");
        execute(&home, &run_call(&home, 101), NOW).unwrap();
        let conn = open(&home);
        assert_eq!((count(&conn, "runs"), rows(&conn).len()), (101, MAX_KEPT));

        let steps = vec![format!(r#"{{"step":"{}"}}"#, "s".repeat(80)); 4000].join(",");
        let result =
            format!(r#"{{"schemaVersion":5,"issues":[{{"issue":102,"steps":[{steps}]}}]}}"#);
        let note = Home::new(home.path()).cycle_note(102, tehas_core::cycle_notes::Note::Result);
        fs::create_dir_all(note.parent().unwrap()).unwrap();
        fs::write(note, result).unwrap();
        let large = run_call(&home, 102);
        let Cmd::Run(_, given) = &large else {
            unreachable!()
        };
        let why = keep(&home, &work(run::read(&home, 102, given).unwrap())).unwrap_err();
        assert!(why.ends_with("and a file may hold 524288"), "{why}");
        execute(&home, &large, NOW).unwrap();
        assert_eq!(
            (count(&conn, "runs"), count(&conn, "run_steps")),
            (102, 4000)
        );
        assert_eq!(fs::read_dir(dir(&home)).unwrap().count(), 0);
    }

    /// The most gate runs a reader takes, each text as long as it may be.
    #[test]
    fn a_run_with_the_most_gate_runs_fits_its_file() {
        let home = home("run-gates");
        let mut most = ended_run(7);
        let gate = run::GateRun {
            command: Some("c".repeat(200)),
            tier: Some("t".repeat(40)),
            step: Some("s".repeat(80)),
            ok: Some(false),
            ms: Some(run::MAX_GATE_MS),
            at: Some(NOW),
        };
        most.gates = vec![gate; run::MAX_GATE_RUNS];
        keep(&home, &work(most)).unwrap();
    }

    /// Also while nothing can be written: a folder stands in the database's
    /// place, so every open fails.
    #[test]
    fn a_run_that_waited_too_long_is_removed_and_an_event_is_not() {
        let home = home("age");
        let day = Duration::from_secs(86_400);
        let line = text(&turn(7, NOW));
        let old = put(&home, &run_name(31 * day), line.as_bytes());
        let young = put(&home, &run_name(29 * day), line.as_bytes());
        let event = put(&home, &name(1), format!("7 ended {NOW}\n").as_bytes());
        fs::create_dir(db::path(&home)).unwrap();
        assert_eq!(execute(&home, &Cmd::Sample, NOW).unwrap_err().0, 70);
        assert!(!old.exists() && young.exists() && event.exists());
    }

    /// A run written again takes its older row away first, and with it the rows
    /// under it. When the new one is refused, the older one stays whole, and
    /// what is kept behind it is written.
    #[test]
    fn a_refused_run_leaves_the_older_row_of_its_id_whole() {
        let home = home("older-row");
        let conn = open(&home);
        put(
            &home,
            "00000000000000000001-1.run",
            text(&work(ended_run(7))).as_bytes(),
        );
        write_kept(&home, &conn).unwrap();
        let mut again = ended_run(7);
        again.outcome = Some("teleported".to_string());
        put(
            &home,
            "00000000000000000002-1.run",
            text(&work(again)).as_bytes(),
        );
        put(&home, &name(3), format!("8 ended {NOW}\n").as_bytes());
        write_kept(&home, &conn).unwrap();
        for table in ["runs", "run_steps", "run_roles", "run_gate_runs"] {
            assert_eq!(count(&conn, table), 1, "{table}");
        }
        assert_eq!(rows(&conn), [(8, NOW)]);
        assert_eq!(kept(&dir(&home)).len(), 0);
    }

    /// An error that passes is no refusal: behind another program's write lock,
    /// on a full disk and on a database that may not be written now, the run
    /// stays kept, and the call after it writes the run. The waits are none, so
    /// no speed of the machine decides.
    #[test]
    fn a_kept_run_stays_through_an_error_that_passes() {
        let home = home("passes");
        let conn = open(&home);
        let holder = open(&home);
        let pages: i64 = conn
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap();
        let full = format!("PRAGMA max_page_count = {pages}");
        // More than the free room of the pages there are.
        let mut most = ended_run(7);
        most.gates = vec![most.gates[0].clone(); 500];
        let code = std::cell::Cell::new(None);
        let once = || {
            write_batches(&home, &conn, |work| {
                conn.busy_timeout(Duration::ZERO).unwrap();
                work().map_err(|e| {
                    code.set(e.sqlite_error_code());
                    e.to_string()
                })
            })
        };
        for (on, begin, end, want) in [
            (
                &holder,
                "BEGIN IMMEDIATE",
                "ROLLBACK",
                ErrorCode::DatabaseBusy,
            ),
            (
                &conn,
                "PRAGMA query_only = ON",
                "PRAGMA query_only = OFF",
                ErrorCode::ReadOnly,
            ),
            (
                &conn,
                &full,
                "PRAGMA max_page_count = 1000000",
                ErrorCode::DiskFull,
            ),
        ] {
            conn.execute_batch("DELETE FROM runs; VACUUM").unwrap();
            let file = put(
                &home,
                "00000000000000000001-1.run",
                text(&work(most.clone())).as_bytes(),
            );
            on.query_row(begin, [], |_| Ok(())).ok();
            let failed = once();
            assert!(file.exists(), "{want:?}: the run is lost");
            assert!(failed.is_err(), "{want:?}");
            assert_eq!(code.take(), Some(want));
            assert_eq!(runs(&conn), [], "{want:?}");
            on.query_row(end, [], |_| Ok(())).ok();
            once().unwrap();
            assert_eq!((runs(&conn).len(), file.exists()), (1, false), "{want:?}");
        }
    }

    /// A word the schema does not know would fail at every call, and with it
    /// all that is kept behind it.
    #[test]
    fn a_run_the_database_refuses_is_left_out_and_the_others_are_written() {
        let home = home("refuses");
        let mut other = ended_run(7);
        other.outcome = Some("teleported".to_string());
        put(
            &home,
            "00000000000000000001-1.run",
            text(&work(other)).as_bytes(),
        );
        put(&home, &name(2), format!("8 ended {NOW}\n").as_bytes());
        put(
            &home,
            "00000000000000000003-1.run",
            text(&work(ended_run(9))).as_bytes(),
        );
        let conn = open(&home);
        write_kept(&home, &conn).unwrap();
        assert_eq!(runs(&conn).len(), 1);
        assert_eq!(rows(&conn), [(8, NOW)]);
        assert_eq!(kept(&dir(&home)).len(), 0);
    }
}
