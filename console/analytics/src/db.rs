//! The database file: opening it, the schema, events, pruning and the copy.

use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use std::fs::{self, OpenOptions};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tehas_core::file::side_file;
use tehas_core::home::{Home, State};
use tehas_core::lock;

/// PRAGMA user_version of the schema in schema.sql. v0.30.0 wrote 4 already,
/// and a file of 4, 5, 6 or 7 is migrated in place; a database of any other
/// schema is moved aside whole under its version.
pub const SCHEMA_VERSION: i64 = 8;
/// The schemas `settle` migrates from: 4, which 0.30.x and 1.x wrote, 5, 6
/// and 7.
const MIGRATES_FROM: std::ops::RangeInclusive<i64> = 4..=7;
pub const SCHEMA: &str = include_str!("schema.sql");
pub const RETENTION_DAYS: i64 = 365;
/// The columns schema.sql gained within SCHEMA_VERSION, as it words them. A
/// file made before one gets it at its next open, NULL on every row there.
const ADDED: [(&str, &str, &str); 2] = [
    (
        "runs",
        "fault_class",
        "TEXT CHECK (fault_class IN ('model', 'provider', 'limit', 'platform', 'unknown'))",
    ),
    ("runs", "retry", "INTEGER CHECK (retry IN (0, 1))"),
];

const DAY: i64 = 86_400;

/// How long the open waits for the database's turn, and how long it waits
/// when a write lock is held past the busy timeout; both try again every
/// OPEN_RETRY. The wait bounds one holder's step, not its open and not the
/// queue behind it: a turn waiter restarts it whenever it sees the holder
/// at work, by a writer changing the file between retries ([`progress`]) or
/// by the holder stamping a fresh word into its lock file ([`stamp_turn`])
/// at each step of its open. A holder that neither moves the file nor
/// stamps for OPEN_WAIT has hung, and the wait makes that an error that
/// leaves the file as it is. The journal switch needs no wait of its own:
/// openers hold the turn across the whole of an open, so they queue for it
/// and never contend with one another's switch.
const OPEN_WAIT: Duration = Duration::from_secs(10);
// Past the busy timeout, or a second try never starts.
const OPEN_RETRY: Duration = Duration::from_millis(50);
/// How long SQLite itself waits on its locks in one statement that meets
/// them. A try of the open can overshoot the wait by a busy timeout or so,
/// since each such statement waits it, which is why the errors of a timeout
/// say "about". The open's wait bounds one holder's turn; tests inject
/// their own waits and busy timeouts through [`open_inner`].
pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a write on an opened database waits on the holder of its write
/// lock: the event, run and plan inserts and the prune, and every statement
/// SQLite answers busy. As with the open's wait (`OPEN_WAIT` on one
/// holder's silent step) it bounds one holder's silent step, not the queue
/// behind it: the wait restarts whenever a writer moves the file
/// ([`progress`]), so nothing is lost unless a holder moves nothing for a
/// whole wait, and that the program reports with exit 70. The write path of
/// the state store waits its `BUSY_TIMEOUT` inside every statement and
/// answers `busy` when that is gone; a write here is given the same
/// contract. Thirty seconds: a loaded disk has stalled one holder's commit
/// past the five of BUSY_TIMEOUT, and that lost events
/// (tehas-app/tehas-factory#5283).
const WRITE_WAIT: Duration = Duration::from_secs(30);

/// How often a waiting connection asks again. SQLite's own timeout backs
/// off to 100 ms between tries, so among writers that keep the lock busy
/// the one that has waited longest can lose every turn until its timeout is
/// gone; the state store's write path asks every millisecond for that
/// reason (`store/src/db.rs`), and the opener's connection asks on the same
/// schedule.
const BUSY_POLL: Duration = Duration::from_millis(1);

pub const EVENTS: [&str; 7] = [
    "ready", "started", "ended", "awaiting", "merged", "closed", "stopped",
];

pub fn path(home: &Path) -> PathBuf {
    Home::new(home).state(State::AnalyticsDb)
}

/// Opens the database, making it when there is none. A file that is not a
/// database is moved to analytics.db.broken and a new one is made: the data
/// is at most RETENTION_DAYS deep.
/// One of schema 4, 5, 6 or 7 is migrated to 8 in place.
/// One of any other schema version is moved, with its -wal and -shm, to
/// analytics.db.schema-<version>, where a reader can still fetch it, and
/// prune_aside deletes it RETENTION_DAYS after its last write. Any other
/// failure, a full disk, a file it may not write, a holder that made no
/// progress for OPEN_WAIT, is an error and leaves the file as it is. The
/// second value is where a file was moved, if one was.
///
/// One opener works on a file at a time: the open takes the turn of the
/// database, an flock of a lock file beside it ([`State::AnalyticsLock`]),
/// and holds it from its taking to the end of the work, a move aside
/// included, so openers of the same file queue for it instead of racing it.
/// The turn is never taken on the database itself: a connection holds
/// SQLite's fcntl locks on that file, and closing any handle to a file
/// gives back this process's locks on it. A holder says it is at work by
/// stamping the lock file ([`stamp_turn`]) at its taking and at each step
/// of the open: a queue behind it survives a holder that works slowly in
/// steps, and only a holder silent for a whole wait times a waiter out.
pub fn open(home: &Path, now: i64) -> Result<(Connection, Option<PathBuf>), String> {
    open_inner(home, now, OPEN_WAIT, BUSY_TIMEOUT)
}

/// `open` with its waits as arguments, so a test can run a queue of openers
/// against a holder, or a busy retry against a writer, without waiting out
/// the real ten seconds and five seconds.
pub(crate) fn open_inner(
    home: &Path,
    now: i64,
    wait: Duration,
    busy: Duration,
) -> Result<(Connection, Option<PathBuf>), String> {
    open_inner_waits(home, now, wait, busy, WRITE_WAIT)
}

/// `open_inner` with the write's wait as an argument too, so a law can
/// stand a writer against a holder without waiting out the real one.
pub(crate) fn open_inner_waits(
    home: &Path,
    now: i64,
    wait: Duration,
    busy: Duration,
    write: Duration,
) -> Result<(Connection, Option<PathBuf>), String> {
    let home = Home::new(home);
    let file = home.state(State::AnalyticsDb);
    let lock_file = home.state(State::AnalyticsLock);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    }
    let _turn = take_turn(&lock_file, &file, wait)?;
    let mut stamp = || stamp_turn(&lock_file);
    let opened = wait_with_progress(
        || progress(&file),
        wait,
        || match try_open(&file, now, busy, write, &mut stamp) {
            Err(Unusable::Busy(e)) => Wait::Busy(Some(e)),
            opened => Wait::Done(opened),
        },
        |last| {
            let last = last.unwrap_or_else(|| "the database could not be opened".to_string());
            Unusable::Busy(format!(
                "{last}, with no progress for about {}",
                wait_text(wait)
            ))
        },
    );
    let (to, why, keep_sides) = match opened {
        Ok(conn) => return Ok((conn, None)),
        Err(Unusable::Failed(e) | Unusable::Busy(e)) => return Err(e),
        Err(Unusable::Broken(why)) => (file.with_extension("db.broken"), why, false),
        Err(Unusable::Foreign(version, why)) => (
            file.with_extension(format!("db.schema-{version}")),
            why,
            true,
        ),
    };
    fs::rename(&file, &to).map_err(|e| format!("{why}, and it cannot be moved aside: {e}"))?;
    for side in ["-wal", "-shm"] {
        let from = side_file(&file, side);
        if keep_sides && from.exists() {
            let _ = fs::rename(&from, side_file(&to, side));
        } else {
            let _ = fs::remove_file(&from);
        }
    }
    let conn = try_open(&file, now, busy, write, &mut stamp).map_err(|e| match e {
        Unusable::Failed(e) | Unusable::Busy(e) | Unusable::Broken(e) | Unusable::Foreign(_, e) => {
            e
        }
    })?;
    Ok((conn, Some(to)))
}

/// Deletes the databases of other schema versions, and their side files,
/// whose last write is more than 365 days old: by then every row in them is.
/// Returns the expired files it could not delete.
pub fn prune_aside(file: &Path, now: i64) -> Vec<PathBuf> {
    let mut stuck = Vec::new();
    let (Some(dir), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str())) else {
        return stuck;
    };
    let prefix = format!("{name}.schema-");
    let Ok(entries) = fs::read_dir(dir) else {
        return stuck;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let ours = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(&prefix));
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let written = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        if ours && meta.is_file() && written.is_some_and(|w| w < now - RETENTION_DAYS * DAY) {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => stuck.push(path),
                _ => {}
            }
        }
    }
    stuck
}

pub(crate) enum Unusable {
    // The file may be a good database: it is left alone.
    Failed(String),
    // Another program holds the file for now: try again, then as Failed.
    Busy(String),
    // The file is not a database of this schema.
    Broken(String),
    // A database of another schema version: kept aside, not discarded.
    Foreign(i64, String),
}

fn classify(e: rusqlite::Error) -> Unusable {
    match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::NotADatabase) | Some(rusqlite::ErrorCode::DatabaseCorrupt) => {
            Unusable::Broken(format!("the database is not usable: {e}"))
        }
        _ if is_busy(&e) => Unusable::Busy(format!("the database could not be opened: {e}")),
        _ => Unusable::Failed(format!("the database could not be opened: {e}")),
    }
}

/// One try of a wait, for [`wait_with_progress`]: either the answer, or a
/// hold, with the last message naming who holds it.
enum Wait<T, E> {
    Done(Result<T, E>),
    Busy(Option<String>),
}

/// The read-compare-reset the open's waits and the write's busy handler
/// share: the deadline restarts whenever what is watched reads differently,
/// and a thing silent for the whole wait has run it out.
struct Restart<P: PartialEq> {
    seen: P,
    until: Instant,
    wait: Duration,
}

impl<P: PartialEq> Restart<P> {
    fn new(seen: P, wait: Duration) -> Self {
        Restart {
            seen,
            until: Instant::now() + wait,
            wait,
        }
    }

    /// Tell it what the watched thing reads now: it restarts the deadline
    /// if it moved, and answers whether the wait has run out.
    fn expired(&mut self, made: P) -> bool {
        if made != self.seen {
            self.seen = made;
            self.until = Instant::now() + self.wait;
        }
        Instant::now() >= self.until
    }
}

/// Waits for `attempt` to answer, its deadline restarting whenever
/// `progress` reads differently: the read-compare-reset-sleep the open's
/// two waits share, for the turn (the file and the holder's word,
/// [`progress`] and [`read_turn`]) and for the busy retry (the file, whose
/// writer is no turn holder and stamps nothing). A holder seen to do
/// neither for the whole `wait` is an error, made by `on_timeout` from the
/// last busy message.
fn wait_with_progress<T, E, P: PartialEq>(
    progress: impl Fn() -> P,
    wait: Duration,
    mut attempt: impl FnMut() -> Wait<T, E>,
    on_timeout: impl FnOnce(Option<String>) -> E,
) -> Result<T, E> {
    let mut restart = Restart::new(progress(), wait);
    loop {
        match attempt() {
            Wait::Done(answered) => return answered,
            Wait::Busy(last) => {
                if restart.expired(progress()) {
                    return Err(on_timeout(last));
                }
                std::thread::sleep(OPEN_RETRY);
            }
        }
    }
}

/// Runs one write of the opener, waiting out the database's lock: SQLite's
/// own wait first (the handler [`try_open`] installs), and while it ends
/// busy the write is tried again every [`OPEN_RETRY`] as long as the file
/// moves, so a holder that commits releases the write into its place. A
/// holder silent for a whole `wait` ends it with the words of the write:
/// `what` names what waited, and the words say for how long. Every write
/// this program makes is one transaction or one idempotent statement, so
/// trying one again cannot leave a row twice or half a row at all.
pub(crate) fn write_retry<T>(
    file: &Path,
    what: &str,
    wait: Duration,
    mut work: impl FnMut() -> rusqlite::Result<T>,
) -> Result<T, String> {
    wait_with_progress(
        || progress(file),
        wait,
        || match work() {
            Ok(v) => Wait::Done(Ok(v)),
            Err(e) if is_busy(&e) => Wait::Busy(Some(format!("{e}"))),
            Err(e) => Wait::Done(Err(format!("{e}"))),
        },
        |last| {
            let last = last.unwrap_or_else(|| "the database is locked".to_string());
            format!(
                "{last}: the write of {what} waited for the lock about {} with no movement in the file",
                wait_text(wait)
            )
        },
    )
}

/// [`write_retry`] with the bound a program of the host gives its writes:
/// [`WRITE_WAIT`].
pub(crate) fn write<T>(
    file: &Path,
    what: &str,
    work: impl FnMut() -> rusqlite::Result<T>,
) -> Result<T, String> {
    write_retry(file, what, WRITE_WAIT, work)
}

/// A wait as its errors name it: whole seconds as they are; a part of a
/// second as that part, digits kept to the last one that moves, so no
/// positive wait reads as no time.
fn wait_text(wait: Duration) -> String {
    if wait.subsec_nanos() == 0 {
        return format!("{} s", wait.as_secs());
    }
    let fraction = format!("{:09}", wait.subsec_nanos())
        .trim_end_matches('0')
        .to_string();
    format!("{}.{} s", wait.as_secs(), fraction)
}

/// The turn of the database: the flock of its lock file, waited for up to
/// `wait`, which restarts whenever the holder is seen to progress, by the
/// file moving or by its word in the lock file changing ([`stamp_turn`]).
/// A holder seen doing neither for a whole `wait` is the error the open's
/// contract says a held lock answers with. The new holder stamps its word
/// before it starts work.
pub(crate) fn take_turn(
    lock_file: &Path,
    file: &Path,
    wait: Duration,
) -> Result<lock::Held, String> {
    let held = wait_with_progress(
        || (progress(file), read_turn(lock_file)),
        wait,
        || match lock::try_lock(lock_file) {
            Ok(Some(held)) => Wait::Done(Ok(held)),
            Ok(None) => Wait::Busy(None),
            Err(e) => Wait::Done(Err(e)),
        },
        |_| {
            format!(
                "another program holds the turn of the database past {} with no progress: {}",
                wait_text(wait),
                lock_file.display()
            )
        },
    )?;
    stamp_turn(lock_file);
    Ok(held)
}

/// Count of this process's takings of the turn, the moving part of the
/// word it stamps each time.
static TURN_WORD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The holder's word that it is at work: its pid and a count no earlier
/// turn of this process wrote, stamped into the lock file at the taking of
/// the turn ([`take_turn`]) and again at each step of an open that may run
/// long ([`try_open`]). A turn waiter counts a new word as progress beside
/// the file moving, so the wait bounds one holder's silent step, not its
/// whole open and not the queue behind it. Best effort: a holder that
/// cannot write its word keeps working, and its waiters then fall back on
/// the file, as they always could.
pub(crate) fn stamp_turn(lock_file: &Path) {
    let seq = TURN_WORD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let word = format!("{} {}", std::process::id(), seq);
    let _ = fs::write(lock_file, word);
}

/// The word last stamped in the lock file, or None while it holds none.
/// Read without the turn: a short or torn read is a different answer from
/// the one before it, which a waiter reads as a holder at work.
fn read_turn(lock_file: &Path) -> Option<Vec<u8>> {
    fs::read(lock_file).ok()
}

/// What one reading of [`progress`] holds: the size and mtime of the
/// database and of its -wal and -shm, three of them.
type Progress = [(Option<u64>, Option<u128>); 3];

/// What a holder of the database is doing, as far as a waiter sees it
/// without a connection: the size and mtime of the file and of its -wal and
/// -shm. A commit moves at least one of them; a holder that hangs moves
/// none. Two readings that differ say the holder works, and the waiter's
/// deadline restarts on that. The other half of what a turn waiter reads is
/// the holder's word in the lock file ([`stamp_turn`], [`read_turn`]).
pub(crate) fn progress(file: &Path) -> Progress {
    let one = |path: &Path| match fs::metadata(path) {
        Ok(meta) => (
            Some(meta.len()),
            meta.modified()
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos()),
        ),
        Err(_) => (None, None),
    };
    [
        one(file),
        one(&side_file(file, "-wal")),
        one(&side_file(file, "-shm")),
    ]
}

/// The busy handler of the opener's connection: wait `limit` for a lock,
/// asking again every [`BUSY_POLL`]. `tries` is 0 when a wait begins, which
/// is when its clock starts. The state store's write path waits this way
/// (`store/src/db.rs`), and a statement of the open, and a write after the
/// open, then meet a lock on the same schedule the store meets its own.
fn wait_for_lock(tries: i32, limit: Duration) -> bool {
    thread_local! {
        static SINCE: std::cell::Cell<Option<Instant>> = const {
            std::cell::Cell::new(None)
        };
    }
    let now = Instant::now();
    if tries == 0 {
        SINCE.set(Some(now));
    }
    if now.duration_since(SINCE.get().unwrap_or(now)) >= limit {
        return false;
    }
    std::thread::sleep(BUSY_POLL);
    true
}

/// One open of the file under the turn. `stamp` says the holder is at
/// work: it is called at each step of the open that may run long, so a
/// queue behind this holder survives its whole open while each of its
/// silent steps stays within the turn's wait. From the handover on the
/// statements wait with [`arm_writes`], up to `write`.
fn try_open(
    file: &Path,
    now: i64,
    busy: Duration,
    write: Duration,
    stamp: &mut dyn FnMut(),
) -> Result<Connection, Unusable> {
    // Made 0600 before SQLite sees it; its -wal and -shm take the same mode.
    // The handle goes here, before the connection opens: the close of any
    // handle to a file gives back this process's fcntl locks on it, and the
    // connection holds SQLite's own locks on this one while it lives.
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(file)
        .map_err(|e| Unusable::Failed(format!("cannot open {}: {e}", file.display())))?;
    let _ = fs::set_permissions(file, fs::Permissions::from_mode(0o600));
    let mut conn = Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(classify)?;
    conn.busy_handler(Some(move |tries: i32| wait_for_lock(tries, busy)))
        .map_err(classify)?;
    stamp();
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(classify)?;
    if check != "ok" {
        return Err(Unusable::Broken(format!(
            "the database failed its check: {check}"
        )));
    }
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(classify)?;
    settle(&mut conn, version, now)?;
    stamp();
    add_missing(&mut conn)?;
    stamp();
    rewrite_hows(&mut conn)?;
    stamp();
    // Only now: a file that is moved aside is moved as it was found.
    set_wal(&mut conn)?;
    stamp();
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(classify)?;
    arm_writes(&mut conn, file, write).map_err(classify)?;
    Ok(conn)
}

/// Puts the write's wait on a connection the open hands over: SQLite asks
/// this handler before it answers a statement busy, and the handler waits
/// the file moving ([`progress`]) up to `write`, replacing the open's busy
/// timeout for the statements that follow. The wait belongs to one
/// statement: SQLite counts the handler's calls for the statement at hand
/// and the handler begins anew at the count of zero, so an open that has
/// stood idle longer than the wait costs its first write nothing. A
/// statement still refused when its own wait is spent answers busy as
/// ever, which main's db_err reports.
fn arm_writes(conn: &mut Connection, file: &Path, write: Duration) -> Result<(), rusqlite::Error> {
    let file = file.to_path_buf();
    let mut restart: Option<Restart<Progress>> = None;
    conn.busy_handler(Some(move |count: i32| {
        if count == 0 || restart.is_none() {
            restart = Some(Restart::new(progress(&file), write));
        }
        if restart.as_mut().unwrap().expired(progress(&file)) {
            return false;
        }
        std::thread::sleep(OPEN_RETRY);
        true
    }))
}

/// How long a copy waits for the write lock to write what is kept into the
/// database first, all of it together and whatever the holder does: a copy
/// is a read, and what is kept can wait for the next call.
const COPY_WAIT: Duration = Duration::from_secs(1);

/// Runs `work`, which sets the connection's wait itself and is given
/// [`COPY_WAIT`] in all, then gives the connection the wait of the writes back.
pub(crate) fn briefly<T>(
    conn: &mut Connection,
    file: &Path,
    work: impl FnOnce(&Connection, Duration) -> Result<T, String>,
) -> Result<T, String> {
    let done = work(conn, COPY_WAIT);
    arm_writes(conn, file, WRITE_WAIT).map_err(|e| e.to_string())?;
    done
}

/// Puts the database in WAL mode. Reading it first leaves a database that
/// is there already alone: it reads `wal` and nothing is switched. Only a
/// new file is switched, by the opener that holds the database's turn, so
/// openers of this program do not refuse one another the switch; a refusal
/// from a program that takes no turn waits out the open's retry as Busy.
fn set_wal(conn: &mut Connection) -> Result<(), Unusable> {
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(classify)?;
    if mode.eq_ignore_ascii_case("wal") {
        return Ok(());
    }
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(classify)?;
    Ok(())
}

pub(crate) fn is_busy(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseBusy) | Some(rusqlite::ErrorCode::DatabaseLocked)
    )
}

/// Makes the schema of a database whose user_version read `seen`, or
/// migrates one of schema 4, 5, 6 or 7. The version is read again under a write lock:
/// another program may have done it since, and its database is not a broken
/// one.
pub(crate) fn settle(conn: &mut Connection, seen: i64, now: i64) -> Result<(), Unusable> {
    if seen == SCHEMA_VERSION {
        return Ok(());
    }
    if seen != 0 && !MIGRATES_FROM.contains(&seen) {
        return Err(foreign(seen));
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(classify)?;
    let version: i64 = tx
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(classify)?;
    match version {
        SCHEMA_VERSION => return Ok(()),
        0 => {
            let tables: i64 = tx
                .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
                .map_err(classify)?;
            if tables != 0 {
                return Err(Unusable::Broken(
                    "the database has tables but no schema version".to_string(),
                ));
            }
            create(&tx, now).map_err(classify)?;
        }
        from if MIGRATES_FROM.contains(&from) => migrate(&tx, from).map_err(classify)?,
        other => return Err(foreign(other)),
    }
    tx.commit().map_err(classify)
}

/// Adds the columns of [`ADDED`] the file lacks. Read first without a lock,
/// so an open of a file that has them all writes nothing, and again under the
/// write lock, where another opener may have added them since.
fn add_missing(conn: &mut Connection) -> Result<(), Unusable> {
    if lacking(conn).map_err(classify)?.is_empty() {
        return Ok(());
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(classify)?;
    for (table, column, kind) in lacking(&tx).map_err(classify)? {
        tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))
            .map_err(classify)?;
    }
    tx.commit().map_err(classify)
}

fn lacking(conn: &Connection) -> rusqlite::Result<Vec<(&'static str, &'static str, &'static str)>> {
    let mut out = Vec::new();
    for (table, column, kind) in ADDED {
        if !has_column(conn, table, column)? {
            out.push((table, column, kind));
        }
    }
    Ok(out)
}

fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT count(*) > 0 FROM pragma_table_info(?1) WHERE name = ?2",
        params![table, column],
        |r| r.get(0),
    )
}

/// The hows of before 2.0 in their words of 2.0, on every open: a retry
/// ticked before 2.0 (`retry-tick`) is a retry a person's reply asked for
/// (`reply`), as the state store's step to 27 has it (#2782), and a run
/// recorded under the millwright's old name (`fixer`) is the millwright's, as
/// the step to 28 has it. Data only, on any schema: read first without a
/// lock, so an open with none to rewrite writes nothing, and done again under
/// the write lock. A rewrite counts itself in meta under [`HOWS_REWRITTEN`],
/// which `publish::fingerprint` reads: the runs' count and ends do not move,
/// so without it the published sessions would keep the old words.
pub const OLD_HOWS: [(&str, &str); 2] = [("retry-tick", "reply"), ("fixer", "millwright")];

/// The meta key that counts the rewrites of [`OLD_HOWS`].
pub const HOWS_REWRITTEN: &str = "hows_rewritten";

fn rewrite_hows(conn: &mut Connection) -> Result<(), Unusable> {
    let some = |c: &Connection| -> rusqlite::Result<bool> {
        let mut n = 0i64;
        for (old, _) in OLD_HOWS {
            n += c.query_row("SELECT count(*) FROM runs WHERE how = ?1", [old], |r| {
                r.get::<_, i64>(0)
            })?;
        }
        Ok(n > 0)
    };
    if !some(conn).map_err(classify)? {
        return Ok(());
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(classify)?;
    let mut changed = 0;
    for (old, new) in OLD_HOWS {
        changed += tx
            .execute("UPDATE runs SET how = ?2 WHERE how = ?1", params![old, new])
            .map_err(classify)?;
    }
    if changed > 0 {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, '1')
             ON CONFLICT (key) DO UPDATE SET value = CAST(value AS INTEGER) + 1",
            [HOWS_REWRITTEN],
        )
        .map_err(classify)?;
    }
    tx.commit().map_err(classify)
}

/// The views of schema 7 and before, which schema 8 drops.
const OLD_VIEWS: [&str; 3] = ["v_versions", "v_daily", "v_lead"];

/// Schema 4, 5, 6 or 7 to 8, every row kept. The views of [`OLD_VIEWS`] go
/// first, from any of them: they read `runs`, which the step to 7 lays again.
/// To 6: samples.watts goes, which 5 dropped (energy use left core in 2.0),
/// and runs.contractor_id goes, which 6 drops (outsource was dropped in 2.0);
/// a file of 0.30.x never had the second, and a 5 has lost the first, so each
/// is dropped where it is. To 7: [`step_7`]. To 8: cost goes from runs and
/// run_roles, where it is (the step to 7 lays runs without it).
fn migrate(tx: &Transaction, from: i64) -> rusqlite::Result<()> {
    for view in OLD_VIEWS {
        tx.execute_batch(&format!("DROP VIEW IF EXISTS {view}"))?;
    }
    if from < 6 {
        drop_columns(tx, &[("samples", "watts"), ("runs", "contractor_id")])?;
    }
    if from < 7 {
        step_7(tx)?;
    }
    drop_columns(tx, &[("runs", "cost"), ("run_roles", "cost")])?;
    tx.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'schema'",
        [SCHEMA_VERSION.to_string()],
    )?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)
}

/// Drops each column of a table where the table has it.
fn drop_columns(tx: &Transaction, columns: &[(&str, &str)]) -> rusqlite::Result<()> {
    for (table, column) in columns {
        if has_column(tx, table, column)? {
            tx.execute_batch(&format!("ALTER TABLE {table} DROP COLUMN {column}"))?;
        }
    }
    Ok(())
}

/// The words schema 7 rewrites, column by column: the end word `pr` is
/// `offered` and the how `label` is `approved` (docs/specs/2026-11-22-events.md,
/// T11.2), as the state store's step to 30 has the how.
pub const STEP_7_WORDS: [(&str, &str, &str); 2] =
    [("outcome", "pr", "offered"), ("how", "label", "approved")];

/// The step to 7: `runs.outcome` takes `offered` in place of `pr` in its
/// CHECK, so `runs` is laid again as schema.sql has it, with its indexes, and
/// every row copied back with the words of [`STEP_7_WORDS`] rewritten, in
/// the columns the table of schema.sql has (cost is not among them). The
/// views that read `runs` are gone already ([`migrate`]). The steps, gates
/// and roles of the runs are copied aside and back with them, so a drop that
/// cascades loses none of them. A
/// rewrite counts in meta under [`HOWS_REWRITTEN`], so the published sessions
/// are written again in the new words.
fn step_7(tx: &Transaction) -> rusqlite::Result<()> {
    let table = SCHEMA
        .find("CREATE TABLE runs (")
        .expect("schema.sql lays runs");
    let last = "CREATE INDEX runs_issue ON runs (issue, started);";
    let indexed = SCHEMA.find(last).expect("schema.sql indexes runs") + last.len();
    let runs_columns = |tx: &Transaction| -> rusqlite::Result<Vec<String>> {
        let mut q = tx.prepare("SELECT name FROM pragma_table_info('runs') ORDER BY cid")?;
        let names = q.query_map([], |r| r.get::<_, String>(0))?;
        names.collect()
    };
    // Each old column with what it is read back as.
    let read: Vec<(String, String)> = runs_columns(tx)?
        .into_iter()
        .map(|c| {
            let r = match STEP_7_WORDS.iter().find(|(col, _, _)| *col == c) {
                Some((col, old, new)) => {
                    format!("CASE {col} WHEN '{old}' THEN '{new}' ELSE {col} END")
                }
                None => c.clone(),
            };
            (c, r)
        })
        .collect();
    let mut rewritten = 0i64;
    for (col, old, _) in STEP_7_WORDS {
        rewritten += tx.query_row(
            &format!("SELECT count(*) FROM runs WHERE {col} = ?1"),
            [old],
            |r| r.get::<_, i64>(0),
        )?;
    }
    let children = ["run_gate_runs", "run_steps", "run_roles"];
    let aside: String = children
        .iter()
        .map(|c| format!("CREATE TEMP TABLE {c}_6 AS SELECT * FROM {c};\n"))
        .collect();
    let back: String = children
        .iter()
        .map(|c| format!("DELETE FROM {c}; INSERT INTO {c} SELECT * FROM temp.{c}_6; DROP TABLE temp.{c}_6;\n"))
        .collect();
    tx.execute_batch(&format!(
        "CREATE TEMP TABLE runs_6 AS SELECT * FROM runs;
         {aside}
         DROP TABLE runs;
         {}",
        &SCHEMA[table..indexed],
    ))?;
    let new_columns = runs_columns(tx)?;
    let (columns, read): (Vec<&str>, Vec<&str>) = read
        .iter()
        .filter(|(c, _)| new_columns.contains(c))
        .map(|(c, r)| (c.as_str(), r.as_str()))
        .unzip();
    tx.execute_batch(&format!(
        "INSERT INTO runs ({}) SELECT {} FROM temp.runs_6;
         DROP TABLE temp.runs_6;
         {back}",
        columns.join(", "),
        read.join(", "),
    ))?;
    if rewritten > 0 {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, '1')
             ON CONFLICT (key) DO UPDATE SET value = CAST(value AS INTEGER) + 1",
            [HOWS_REWRITTEN],
        )?;
    }
    Ok(())
}

// A schema this program does not write is kept aside.
fn foreign(version: i64) -> Unusable {
    Unusable::Foreign(
        version,
        format!("the database has schema {version}, this program writes {SCHEMA_VERSION}"),
    )
}

fn create(tx: &Transaction, now: i64) -> rusqlite::Result<()> {
    tx.execute_batch(SCHEMA)?;
    for (key, value) in [
        ("schema", SCHEMA_VERSION.to_string()),
        ("retention_days", RETENTION_DAYS.to_string()),
        ("created", now.to_string()),
    ] {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)
}

/// Records an issue's event, the first time only. Returns whether it was new.
pub fn event(conn: &Connection, issue: i64, event: &str, at: i64) -> rusqlite::Result<bool> {
    let n = conn.execute(
        "INSERT OR IGNORE INTO issue_events (at, issue, event) VALUES (?1, ?2, ?3)",
        params![at, issue, event],
    )?;
    Ok(n == 1)
}

/// Keeps when an image was built, as `image:<id>` in meta rather than a
/// column of runs. An id names one build: the first
/// time recorded stands, and every run of the image reads it, also one
/// recorded before it was known.
pub fn image_built(
    conn: &Connection,
    image: Option<&str>,
    built: Option<i64>,
) -> rusqlite::Result<()> {
    if let (Some(image), Some(built)) = (image, built) {
        conn.execute(
            "INSERT OR IGNORE INTO meta (key, value) VALUES ('image:' || ?1, ?2)",
            params![image, built.to_string()],
        )?;
    }
    Ok(())
}

/// Deletes what is older than 365 days. A run is as old as its end. The
/// events of an issue that started and has not ended stay past the cutoff
/// while the start is less than a day older than it: no cycle runs a day, so
/// an issue whose end was never recorded does not keep its events for ever.
pub fn prune(conn: &Connection, now: i64) -> rusqlite::Result<()> {
    let cutoff = now - RETENTION_DAYS * DAY;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM runs WHERE coalesce(ended, started) < ?1",
        [cutoff],
    )?;
    tx.execute(
        "DELETE FROM issue_events WHERE at < ?1 AND issue NOT IN (
           SELECT issue FROM issue_events WHERE event = 'started' AND at >= ?2
           EXCEPT SELECT issue FROM issue_events WHERE event = 'ended')",
        [cutoff, cutoff - DAY],
    )?;
    tx.execute("DELETE FROM samples WHERE at < ?1", [cutoff])?;
    tx.execute(
        "DELETE FROM meta WHERE key LIKE 'image:%'
           AND substr(key, 7) NOT IN (SELECT image FROM runs WHERE image IS NOT NULL)",
        [],
    )?;
    // A database made when retention was shorter says what it is now.
    tx.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'retention_days' AND value <> ?1",
        [RETENTION_DAYS.to_string()],
    )?;
    tx.commit()
}

/// Writes a consistent copy to `to`, mode 0600. `to` must not exist.
pub fn export(conn: &Connection, to: &Path) -> Result<(), String> {
    // Before the file is made: a path SQLite cannot be given leaves none.
    let name = to.to_str().ok_or("the export path is not UTF-8")?;
    // SQLite's VACUUM INTO takes an empty file, so it is made here first, with
    // its mode, and never replaces anything.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(to)
        .map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    conn.execute("VACUUM INTO ?1", [name]).map_err(|e| {
        let _ = fs::remove_file(to);
        format!("the export failed: {e}")
    })?;
    fs::set_permissions(to, fs::Permissions::from_mode(0o600))
        .map_err(|e| format!("cannot set the mode of {}: {e}", to.display()))
}

/// What an export holds, read from the copy itself, as the one line
/// `analytics copy --json` prints: {"api":1,"schema":N,"from":T,"to":T,
/// "runs":N}. from is the oldest start of a run and to the newest end (a
/// start where a run has none); both are left out when there is no run.
pub fn copy_summary(copy: &Path) -> Result<String, String> {
    let conn = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cannot open the copy {}: {e}", copy.display()))?;
    let read = |e: rusqlite::Error| format!("cannot read the copy {}: {e}", copy.display());
    let schema: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(read)?;
    let (runs, from, to): (i64, Option<i64>, Option<i64>) = conn
        .query_row(
            "SELECT count(*), min(started), max(coalesce(ended, started)) FROM runs",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(read)?;
    let mut line = format!("{{\"api\":1,\"schema\":{schema}");
    if let (Some(from), Some(to)) = (from, to) {
        line.push_str(&format!(",\"from\":{from},\"to\":{to}"));
    }
    line.push_str(&format!(",\"runs\":{runs}}}"));
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::wait_text;
    use std::time::Duration;

    /// The whole, the part of a second, and never the nothing that a
    /// rounded fraction would give.
    #[test]
    fn a_wait_reads_its_seconds_whole_and_in_fractions() {
        for (wait, text) in [
            (Duration::ZERO, "0 s"),
            (Duration::from_nanos(1), "0.000000001 s"),
            (Duration::from_secs(1), "1 s"),
            (Duration::from_millis(1500), "1.5 s"),
            (Duration::from_secs(10), "10 s"),
        ] {
            assert_eq!(wait_text(wait), text, "{wait:?} read wrong");
        }
    }
}
