//! The events no run has written yet: one small file each, in a folder
//! beside the database ([`State::AnalyticsSpool`]).
//!
//! The programs that call this one stop it after a few seconds, at any
//! instruction, so an event is kept here before the database is opened and
//! taken away once the database has it. What a stopped run leaves, the next
//! run that writes takes up ([`write_kept`]).
//!
//! An event is never written twice: an issue has each event once, by the key
//! of `issue_events`, and the first one written stands. So a run stopped
//! between the commit and the removal of the file, or two runs that take up
//! the same file at once, change nothing.
//!
//! The name of a file is when it was kept, in milliseconds, and the process:
//! names in order are events in the order they came. Its text is one line,
//! `<issue> <event> <epoch seconds>`; the line's end says it is whole.

use crate::db;
use rusqlite::Connection;
use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tehas_core::file::{read_regular, ReadError};
use tehas_core::grammar::digits;
use tehas_core::home::{Home, State};
use tehas_core::time::now_ms;

/// The most files the folder holds. An event past it is not kept, which is
/// said, and is then written now or not at all; the older ones stay.
pub const MAX_KEPT: usize = 1000;
/// The most bytes of one file. The longest line is well under it.
const MAX_BYTES: u64 = 64;
/// How many files one transaction takes up, so a run that is stopped on the
/// way leaves fewer for the next one.
const BATCH: usize = 100;
/// A file still being written after this long was left by a stopped run.
const UNFINISHED: Duration = Duration::from_secs(3600);

const DONE: &str = "event";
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

fn dir(home: &Path) -> PathBuf {
    Home::new(home).state(State::AnalyticsSpool)
}

/// Keeps an event for a later run. The file is written under another name and
/// renamed, so no run reads half of one. It is not synced: a stopped program
/// loses nothing by that, and on the slow disk this is for a sync can take
/// longer than the caller waits. A power cut can lose the last few.
pub fn keep(home: &Path, event: &Event) -> Result<(), String> {
    let dir = dir(home);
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
    if fs::read_dir(&dir).map_err(unread)?.count() >= MAX_KEPT {
        return Err(format!(
            "{} holds {MAX_KEPT} files, the most it may",
            dir.display()
        ));
    }
    begin(&dir, event)
        .and_then(|unfinished| finish(&unfinished))
        .map_err(|e| format!("cannot write in {}: {e}", dir.display()))
}

/// Writes an event whole under a name no run takes up, and gives the file.
fn begin(dir: &Path, event: &Event) -> std::io::Result<PathBuf> {
    let unfinished = dir.join(format!("{:020}-{}.{UNDONE}", now_ms(), std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&unfinished)?;
    if let Err(e) = file.write_all(event.line().as_bytes()) {
        let _ = fs::remove_file(&unfinished);
        return Err(e);
    }
    Ok(unfinished)
}

/// Gives a file the name under which a run takes it up.
fn finish(unfinished: &Path) -> std::io::Result<()> {
    fs::rename(unfinished, unfinished.with_extension(DONE))
}

/// Whether a name is one [`keep`] gives a finished file.
fn is_kept(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.strip_suffix(DONE)
        .and_then(|n| n.strip_suffix('.'))
        .and_then(|n| n.split_once('-'))
        .is_some_and(|(ms, pid)| ms.len() == 20 && number(ms) && number(pid))
}

/// The kept files, in the order the events came. A file of any other name, and
/// a directory of any name, is not ours and is left alone, except what a
/// stopped run did not finish.
fn kept(dir: &Path) -> Vec<PathBuf> {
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
        if name.to_str().is_some_and(is_kept) && !entry.file_type().is_ok_and(|t| t.is_dir()) {
            files.push(path);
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
    files.sort();
    files
}

fn remove(file: &Path) {
    match fs::remove_file(file) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            eprintln!("analytics: WARN cannot remove {}: {e}", file.display());
        }
        _ => {}
    }
}

/// The event of a kept file, None when there is none to write: another run
/// took it up, it cannot be read now, or it holds no event. The last is said
/// and removed, or every later run would meet it again.
fn read(file: &Path) -> Option<Event> {
    let why = match read_regular(file, MAX_BYTES) {
        Ok((bytes, _)) => match Event::parse(&bytes) {
            Some(event) => return Some(event),
            None => "it is cut or not an event",
        },
        Err(ReadError::Io(e)) if e.kind() == ErrorKind::NotFound => return None,
        Err(ReadError::Replaced) => return None,
        Err(ReadError::Io(e)) => {
            eprintln!("analytics: WARN cannot read {}: {e}", file.display());
            return None;
        }
        Err(ReadError::NotRegular) => "it is not a file",
        Err(ReadError::TooLarge) => "it is too long for an event",
    };
    eprintln!(
        "analytics: WARN a kept event is lost: {}: {why}",
        file.display()
    );
    remove(file);
    None
}

/// Writes every kept event, in the order they came and each at its own time,
/// and removes a file only after the commit that holds its event. On an error
/// the files not written yet stay for the next run.
pub fn write_kept(home: &Path, conn: &Connection) -> Result<(), String> {
    let file = db::path(home);
    write_batches(home, conn, |work| db::write(&file, "the kept events", work))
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
        let read: Vec<(&PathBuf, Event)> =
            batch.iter().filter_map(|f| Some((f, read(f)?))).collect();
        if read.is_empty() {
            continue;
        }
        write(&|| {
            let tx = conn.unchecked_transaction()?;
            for (_, e) in &read {
                db::event(&tx, e.issue, &e.event, e.at)?;
            }
            tx.commit()
        })?;
        for (f, _) in &read {
            remove(f);
        }
    }
    Ok(())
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

    fn event(issue: i64, at: i64) -> Event {
        Event {
            issue,
            event: "ended".to_string(),
            at,
        }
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
        assert_eq!((mode(&dir(&home)), mode(file)), (0o700, 0o600));
        let conn = open(&home);
        write_kept(&home, &conn).unwrap();
        assert_eq!(rows(&conn), [(7, NOW)]);
        assert_eq!(fs::read_dir(dir(&home)).unwrap().count(), 0);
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
        let unfinished = begin(&dir(&home), &event(7, NOW)).unwrap();
        let named = |x: &str| {
            let files = fs::read_dir(dir(&home)).unwrap().flatten();
            files
                .filter(|e| e.path().extension().is_some_and(|y| y == x))
                .count()
        };
        assert_eq!((named(UNDONE), named(DONE)), (1, 0));
        write_kept(&home, &conn).unwrap();
        assert_eq!(rows(&conn), []);
        assert!(unfinished.exists());
        finish(&unfinished).unwrap();
        assert_eq!((named(UNDONE), named(DONE)), (0, 1));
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
}
