//! The store as the host's commands will call it, many processes at once:
//! eight writers and eight readers for ten seconds, and a writer killed with
//! SIGKILL while its transaction is open. The readers are `store check`. The
//! writers are `store test-write`, because no verb of this part of the store
//! writes rows; only a build with debug assertions has it (src/exercise.rs).

// The writer verb exists only in debug builds, so a release test run skips this file.
#![cfg(debug_assertions)]

use rusqlite::{params, Connection, ErrorCode, OpenFlags};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tehas_core::home::{Home, State};
use tehas_core::testdir::TestDir;

const STORE: &str = env!("CARGO_BIN_EXE_store");
const WRITERS: u32 = 8;
const READERS: u32 = 8;
const LOAD: Duration = Duration::from_secs(2);
/// Calls each process of the load must get through. The load runs past `LOAD`
/// until all have, so a machine that lends it little time cannot fail the case.
const FLOOR: usize = 5;
/// Past this a process still short of `FLOOR` is starved, whatever the machine.
const STARVED: Duration = Duration::from_secs(120);
/// The longest the held-lock releaser sleeps before it looks at the clock
/// again. A child that never prints its first-try line never notifies, so the
/// sleep must end on its own to let the `STARVED` bound be seen at all.
const RELEASE_POLL: Duration = Duration::from_secs(30);
/// The waits of one call that the load is allowed to cause. Eight writers
/// opening one database at once do arrive at its lock together, and the one
/// SQLite turns away is asked again a millisecond later: in load after load the
/// most any call met was one such wait, and no wait of it came near the five
/// seconds of a bound -- a hundred polls is one twentieth of that. A writer
/// past this, or a reader past `READER_WAITS`, met something the load does
/// not explain: it is named and the case fails on it, save for the calls the
/// retry policy of `Load::process` accounts for, which are counted against
/// `BUSY_ROOM` instead.
/// `a_call_kept_out_by_a_held_lock_reports_its_wait` is the case that shows a
/// wait held out of the store is reported at all.
const LOAD_WAITS: usize = 100;
/// The busy answers one run of the load may meet: one per writer, so a store
/// that is the trouble rather than a starved holder cannot retry its way
/// through the case. The healthy run answers none, and load after load has
/// shown zero or one.
const BUSY_ROOM: usize = WRITERS as usize;
/// The waits of one reader's call. Load after load has shown one at most.
const READER_WAITS: usize = 2;
const ROWS_PER_WRITE: u32 = 3;
/// The `issue` of the row a holder of the lock writes beside the writer's. The
/// key of `sweep_log` is `(issue, at, what)` and the holder's `what` is its own
/// name, so no batch of a writer can meet it. The issue is named here rather
/// than borrowed from a batch number.
const HELD_ISSUE: i64 = 0;

/// A home with a store `init` made, as install.sh will leave it.
fn home(name: &str) -> TestDir {
    init_in(TestDir::new(&format!("store-{name}")))
}

/// The `init` of a home, as install.sh will leave it.
fn init_in(dir: TestDir) -> TestDir {
    let out = run(
        &dir,
        &[
            "init",
            "--version",
            "v0.10.2",
            "--commit",
            "cb6912a",
            "--instance",
            "tehas-tehas",
            "--repo",
            "example-owner/example-product",
        ],
    );
    assert!(out.status.success(), "init: {}", said(&out));
    dir
}

/// A store home on the file system Linux keeps in memory, for the cases of
/// the waits on a lock. Each of them keeps a call of the store out of the
/// file and judges what it met: the store commits with `synchronous = FULL`
/// (src/db.rs), so on a disk a commit or a checkpoint of the holder waits
/// for the drive, and while the host's other programs fill it one wait can
/// run past the five-second bound the store gives a call on a lock. The
/// call then answers busy and the case fails on the host's disk, not on the
/// store. In memory a write moves the file when it is made and no lock is
/// held past its own work. Where there is no such file system, the home of
/// the rest of this file, whose holders then also commit without waiting on
/// the disk (see `held_lock`). Like tehas-app/tehas-factory#4191 did for the
/// analytics waits.
fn home_in_memory(name: &str) -> TestDir {
    let shm = Path::new("/dev/shm");
    let writable = std::fs::metadata(shm).is_ok_and(|m| m.is_dir() && !m.permissions().readonly());
    if !writable {
        return home(name);
    }
    init_in(TestDir::new_under(shm, &format!("tehas-store-{name}")))
}

fn store(home: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(STORE);
    cmd.args(args)
        .env_clear()
        .env("TEHAS_HOME", home)
        // One line per wait on a lock, counted by `met_lock`. The variable is
        // read by a build with debug assertions only, and this file is not built
        // for a release one, so the two are always a pair.
        .env(store::TEST_BUSY_REPORT, "1");
    cmd
}

/// How many times a call of the store was kept waiting for a lock another
/// process held: the store says so itself, and an elapsed time says nothing.
/// The notice is one line for the first look at the lock, on standard error,
/// given to a build with debug assertions that was asked for it by the
/// variable of `src/db.rs`. That line is what says a call sat on the store,
/// and nothing else says it: a call that took a second because the rest of
/// the gate had every CPU busy did not wait for anything, and no time
/// measured around a child process tells the two apart. A call that met no
/// lock prints nothing at all, so the healthy case costs no line and no wait.
/// The line of the first try is the prefix of `store::TEST_BUSY_PREFIX` and
/// a `0`.
fn met_lock(out: &Output) -> usize {
    met_lock_bytes(&out.stderr)
}

fn met_lock_bytes(stderr: &[u8]) -> usize {
    let retry = format!("{}0", store::TEST_BUSY_PREFIX);
    String::from_utf8_lossy(stderr)
        .lines()
        .filter(|line| *line == retry)
        .count()
}

/// The lock of another connection, held until the returned guard is dropped:
/// the one lock that keeps every other connection out, readers included. A
/// writer's transaction does not: WAL lets a reader go on, so a holder of that
/// alone would be waited for by a writer and not by a reader, and the two cases
/// of this file would need two holders. `busy_timeout` is 0 so the holder itself
/// never waits for anything.
struct Holder {
    conn: Connection,
}

impl Drop for Holder {
    fn drop(&mut self) {
        // The transaction ends before the connection goes, and the -wal with
        // it: a reader of the next case sees the store as it was before.
        let _ = self
            .conn
            .execute_batch("COMMIT; PRAGMA wal_checkpoint(TRUNCATE);");
    }
}

fn held_lock(home: &Path, name: &str) -> Holder {
    let conn = Connection::open(db(home)).unwrap();
    conn.busy_timeout(Duration::ZERO).unwrap();
    // No sync for the holder's own commit: where the home falls back to a
    // disk, the `COMMIT` and checkpoint of `Drop` wait for the drive, and a
    // release held up that way keeps the waited call out past its bound.
    // The write still goes: a commit moves the file when it writes, not when
    // the disk confirms it.
    conn.execute_batch(
        "PRAGMA synchronous = OFF; PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE;",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sweep_log (issue, at, action, what, reason) \
         VALUES (?1, 1, 'kept', ?2, 'concurrency')",
        params![HELD_ISSUE, name],
    )
    .unwrap();
    Holder { conn }
}

/// What the store was kept out of, and by whom: the process that waited, how
/// many waits it named, what it was asked for, and what it answered with. The
/// last two are what tell a wait the load causes and is allowed from one that is
/// the store's own trouble: see `load_allows`.
#[derive(Clone)]
struct Waited {
    who: String,
    waits: usize,
    args: Vec<String>,
    said: String,
    /// Whether this note is of a call that answered `busy` after waiting
    /// the full bound and was asked again by `Load::process` (#3476). Such
    /// a note waits the length of a bound by its nature, and is judged by
    /// the count of them (`BUSY_ROOM`), not by `LOAD_WAITS`.
    retried: bool,
}

/// Whether a wait that answered ok is the load's own doing rather than a
/// finding. See `LOAD_WAITS` for the figure and what it leaves room for. WAL
/// lets a reader go on past a writer, so a `check` waits only on SQLite's brief
/// exclusive steps, which this load does cause: each process closes the last
/// connection now and then, and that one checkpoints. See `READ_WAIT` in
/// `src/db.rs`. `READER_WAITS` is that and no more.
fn load_allows(w: &Waited) -> bool {
    // The note of a busy answer that waited the full bound: a holder the
    // runner starved kept the call out for that long, which the load is
    // allowed to do (#3476). It waits the bound by its nature, so the
    // bounds below do not speak of it; the count of such notes is judged
    // instead, against `BUSY_ROOM`, by the case.
    if w.retried {
        return true;
    }
    let bound = if w.args.first().is_some_and(|verb| verb == "test-write") {
        LOAD_WAITS
    } else {
        READER_WAITS
    };
    w.waits <= bound
}

/// Whether the store refused with its designed word: exit 1 with `busy` on
/// standard error. `Load::process` asks a writer's such call again once, and
/// only when it also printed the waits and waited the child's bound: a busy
/// that sat nothing is no designed answer, and a reader's busy is a finding
/// at once. A failure of any other kind is a finding the case reports at
/// once.
fn said_busy(out: &Output) -> bool {
    out.status.code() == Some(1)
        && String::from_utf8_lossy(&out.stderr).lines().any(|line| {
            // The verb's refusal names its word after the program's mark,
            // `store: busy ...` (src/main.rs); the debug build's wait lines
            // can stand beside it and are no busy of their own.
            line.strip_prefix("store: ")
                .unwrap_or(line)
                .split_whitespace()
                .next()
                == Some(store::BUSY_WORD)
        })
}

fn run(home: &Path, args: &[&str]) -> Output {
    store(home, args).output().unwrap()
}

fn said(out: &Output) -> String {
    format!(
        "exit {:?}, stdout {:?}, stderr {:?}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// What a watched call answered with: its exit, its bytes, and the waits it
/// named on its own.
struct Watched {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    waits: usize,
}

fn said_watch(watched: &Watched) -> String {
    format!(
        "exit {:?}, stdout {:?}, stderr {:?}",
        watched.code,
        String::from_utf8_lossy(&watched.stdout),
        String::from_utf8_lossy(&watched.stderr)
    )
}

/// Run a store call and watch what it says as it says it: the line of the
/// first try at a lock adds one to `seen` and wakes whoever waits on it, once
/// for this child. Both streams are kept whole, so the caller counts the waits
/// from the child's own bytes and quotes its answer.
fn run_watch(home: &Path, args: &[&str], seen: &(Mutex<usize>, Condvar)) -> Watched {
    let retry = format!("{}0", store::TEST_BUSY_PREFIX);
    let mut child = store(home, args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = child.stdout.take().unwrap();
    let stdout = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        out.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let err = child.stderr.take().unwrap();
    let mut reader = BufReader::new(err);
    let mut stderr = Vec::new();
    let mut told = false;
    loop {
        let mut line = Vec::new();
        if reader.read_until(b'\n', &mut line).unwrap() == 0 {
            break;
        }
        stderr.extend_from_slice(&line);
        let word: Vec<u8> = line.iter().copied().filter(|b| *b != b'\n').collect();
        if !told && word == retry.as_bytes() {
            told = true;
            let (lock, cvar) = seen;
            *lock.lock().unwrap() += 1;
            cvar.notify_all();
        }
    }
    let status = child.wait().unwrap();
    let waits = met_lock_bytes(&stderr);
    Watched {
        code: status.code(),
        stdout: stdout.join().unwrap(),
        stderr,
        waits,
    }
}

fn db(home: &Path) -> PathBuf {
    Home::new(home).state(State::StoreDb)
}

/// The bound a child store applies to the write lock, read off the child:
/// `--test-store-bound-check` against the idle database answers at once with
/// the bound it installed.
fn child_write_bound(home: &Path) -> Duration {
    let path = db(home);
    let path = path.to_string_lossy();
    let out = run(home, &[store::BOUND_CHECK, &path]);
    String::from_utf8_lossy(&out.stdout)
        .split_once("\"bound_ms\":")
        .and_then(|(_, rest)| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or_else(|| panic!("the bound check said no bound: {}", said(&out)))
}

/// The rows of `sweep_log` by issue and `what`, read by this process. The
/// reader asks for nothing: by now nothing holds the file, and a helper that
/// waited for a lock would hide the very failure a case is checking for.
fn rows(home: &Path) -> BTreeSet<(i64, String)> {
    let conn = Connection::open_with_flags(db(home), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    conn.busy_timeout(Duration::ZERO).unwrap();
    let mut q = conn.prepare("SELECT issue, what FROM sweep_log").unwrap();
    let all = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    all
}

fn expected(batch: u32, rows: u32) -> impl Iterator<Item = (i64, String)> {
    (0..rows).map(move |row| (batch as i64, format!("test-write-{batch}-{row}")))
}

/// The `rows` object of a `check` answer: the count of each counted table. The
/// names are the store's own words, so a case can say which table holds the
/// writer's rows and which hold none.
fn row_counts(answer: &str) -> BTreeMap<String, i64> {
    let body = answer
        .split_once(r#""rows":{"#)
        .map(|(_, rest)| rest.split('}').next().unwrap_or(""))
        .unwrap_or("");
    body.split(',')
        .filter_map(|pair| {
            let (name, n) = pair.split_once(':')?;
            Some((name.trim_matches('"').to_string(), n.parse().ok()?))
        })
        .collect()
}

/// The tables of a `check` answer that hold rows beside `sweep_log` and `meta`:
/// `init` writes the meta rows, and the only writer of this file is
/// `test-write`, so the list is empty unless a row landed in the wrong table.
fn tables_with_other_rows(counts: &BTreeMap<String, i64>) -> Vec<String> {
    counts
        .iter()
        .filter(|(table, n)| **n != 0 && table.as_str() != "sweep_log" && table.as_str() != "meta")
        .map(|(table, _)| table.clone())
        .collect()
}

fn load_goes_on(end: Instant, starved: Instant, short: &AtomicU32) -> bool {
    let now = Instant::now();
    now < starved && (now < end || short.load(Ordering::SeqCst) > 0)
}

/// The shared bookkeeping of one run of the load: when it ends, how many
/// processes still owe their floor, and what every call of it met.
struct Load {
    home: PathBuf,
    end: Instant,
    starved: Instant,
    short: AtomicU32,
    waited: Mutex<Vec<Waited>>,
    busy_fails: AtomicUsize,
    /// The two facts the starved-holder case and the retried askings wait
    /// on, in one lock and count variable, when the load runs against a
    /// held lock, and the queue and waker of the turn every call of that
    /// load takes while it asks, first asking and asking again alike: one
    /// call stands in the store at a time, served in arrival order, so no
    /// sibling of the wave can sit the write lock past the bound while a
    /// call waits and none can be starved out of its turn, and the only
    /// lock past the bound is the one the case itself holds and releases
    /// (#4752). The load case above passes None and runs on unheard.
    release: Option<(Mutex<Release>, Condvar, Mutex<Turn>, Condvar)>,
    /// The bound a child store waits for the write lock, asked of a child
    /// before the load starts rather than copied from a constant this file
    /// would have to keep in step: it is what a retried busy must have
    /// waited, and room in the starved case's poll.
    write_bound: Duration,
    /// The calls of the load begun: the starved poll's panic says who to blame.
    asks: AtomicUsize,
    /// Writes that answered ok. A retried asking that fails says with it how
    /// many of these the rest of the load got through while it sat the
    /// bound: a number says a starved writer of the load held the lock, zero
    /// says the store sat busy with no writer in it, which is a finding.
    wins: AtomicUsize,
    /// Calls of the load standing in the store right now, and the most that
    /// stood there together. The held load takes its token before the first
    /// ask, so the starved case pins the most to one: the determinism of
    /// that case rests on no two calls of the load meeting the store at
    /// once, and a call begun outside the token is the fault of #4752
    /// returning.
    in_store: AtomicUsize,
    met_together: AtomicUsize,
}

/// The two facts of a held lock, measured rather than assumed: a busy
/// answer that waited the full bound has been counted, and the lock is
/// gone. The case releases on the first and the retried askings wait on
/// the second, so an asking again is begun only against a lock that is
/// known to be free of the holder.
struct Release {
    /// A writer's busy answer that waited the full bound was counted.
    noticed: bool,
    /// The held write lock is gone; a retried asking may be begun.
    gone: bool,
}

/// The queue of calls waiting their turn to hold the store to itself: the
/// next ticket to hand out, and the one being served. Served strictly in
/// ticket order, so a call of the load is never passed over: a plain lock
/// let the thread that had just let go take the store again while a
/// starved sibling stayed blocked, and under load one call could go on
/// asking while others never got a turn.
struct Turn {
    next: usize,
    serving: usize,
}

/// The store held to one call of the load: the turn is let go, and the
/// next in line is woken, when the guard drops, at the end of the call.
struct StoreTurn {
    solo: &'static Mutex<Turn>,
    waker: &'static Condvar,
}

impl Drop for StoreTurn {
    fn drop(&mut self) {
        let mut turn = self.solo.lock().unwrap_or_else(|e| e.into_inner());
        turn.serving += 1;
        self.waker.notify_all();
    }
}

impl Load {
    /// A load, leaked to `'static`: the threads outlive the scope that
    /// names them, as the pieces did before they were one struct.
    fn new(home: &Path) -> &'static Load {
        Self::held(home, None)
    }

    /// A load whose every call takes its turn to hold the store to
    /// itself, and whose retried askings wait for a held lock to be let
    /// go: the starved-holder case passes the queue, and no one else does.
    fn held(
        home: &Path,
        release: Option<(Mutex<Release>, Condvar, Mutex<Turn>, Condvar)>,
    ) -> &'static Load {
        Box::leak(Box::new(Load {
            home: home.to_path_buf(),
            end: Instant::now() + LOAD,
            starved: Instant::now() + STARVED,
            short: AtomicU32::new(WRITERS + READERS),
            waited: Mutex::new(Vec::new()),
            busy_fails: AtomicUsize::new(0),
            release,
            write_bound: child_write_bound(home),
            asks: AtomicUsize::new(0),
            wins: AtomicUsize::new(0),
            in_store: AtomicUsize::new(0),
            met_together: AtomicUsize::new(0),
        }))
    }

    fn note(&self, who: &str, args: &[String], out: &Output, waits: usize, retried: bool) {
        self.waited.lock().unwrap().push(Waited {
            who: who.to_string(),
            waits,
            args: args.to_vec(),
            said: said(out),
            retried,
        });
    }

    /// One process of the load: round n asks `args(n)` and is named
    /// `who(n)` when anything is noted or lost. It goes on until the load
    /// ends and its floor is met, as `load_goes_on` says. A writer's waited
    /// busy is asked again once, as `said_busy` and `BUSY_ROOM` tell: the
    /// busy answer is noted as retried and judged by that count, and the
    /// second asking stands as any other call, judged on its own waits; a
    /// reader's busy is a finding at once, for `BUSY_ROOM` is one per
    /// writer. What the case will not forgive is a write lost, a process
    /// that never gets its turn, or a store that reads wrong: the floor,
    /// the rows and the check decide those.
    fn process(
        self: &'static Load,
        writer: bool,
        who: impl Fn(usize) -> String,
        args: impl Fn(usize) -> Vec<String>,
    ) -> (Vec<usize>, Vec<String>) {
        let mut done = Vec::new();
        let mut failed = Vec::new();
        let mut n = 0;
        while load_goes_on(self.end, self.starved, &self.short) {
            // The held load holds the store to itself for a whole call:
            // the turn is taken before the first ask, not only before the
            // asking again, so one call of the load stands in the store at
            // a time and no sibling can sit the write lock past the bound
            // while a call waits. Turns are served in arrival order, so a
            // call is never passed over, and `STARVED` bounds the wait for
            // one's turn so a sibling that died holding it reads as this
            // panic rather than as a hang (#4752). A load with no held
            // lock runs unheard, as it always did.
            let _alone = match &self.release {
                Some((_, _, solo, waker)) => {
                    let mut turn = solo.lock().unwrap_or_else(|e| e.into_inner());
                    let mine = turn.next;
                    turn.next += 1;
                    let queue_began = Instant::now();
                    while turn.serving != mine {
                        let (held, _timed_out) = waker.wait_timeout(turn, RELEASE_POLL).unwrap();
                        turn = held;
                        if queue_began.elapsed() >= STARVED {
                            panic!(
                                "call {mine} of the load never got its turn in {STARVED:?}: \
                                 a sibling died mid-call holding it"
                            );
                        }
                    }
                    Some(StoreTurn { solo, waker })
                }
                None => None,
            };
            let a = args(n);
            let refs: Vec<&str> = a.iter().map(String::as_str).collect();
            self.asks.fetch_add(1, Ordering::SeqCst);
            // Taken in the parent: its elapsed covers spawn and startup as
            // well as the call, so it is an upper bound on what the child
            // itself waited: on a starved runner a late spawn can carry a
            // short wait past this check. The wait lines of the answer
            // (met_lock) carry the truth of the child's own waiting; this
            // only rejects the busy that came in milliseconds, and
            // BUSY_ROOM bounds the notes that pass.
            let together = self.in_store.fetch_add(1, Ordering::SeqCst) + 1;
            self.met_together.fetch_max(together, Ordering::SeqCst);
            let began = Instant::now();
            let asked = run(&self.home, &refs);
            let asked_waits = met_lock(&asked);
            // Ask a waited busy of a writer once. The busy answer is the
            // note the bound explains, counted against BUSY_ROOM; the
            // second asking stands as any other call, noted and judged on
            // its own waits by the bounds below. The designed busy sat the
            // store's own bound to arrive, so an early busy is no such
            // answer; a reader's busy is a finding at once.
            let retried = writer
                && !asked.status.success()
                && said_busy(&asked)
                && asked_waits > 0
                && began.elapsed() >= self.write_bound;
            let (out, timed) = if retried {
                self.busy_fails.fetch_add(1, Ordering::SeqCst);
                self.note(&who(n), &a, &asked, asked_waits, true);
                let w_before = self.wins.load(Ordering::SeqCst);
                let gate_began = Instant::now();
                if let Some((lock, cvar, _turn, _waker)) = &self.release {
                    let mut release = lock.lock().unwrap();
                    if !release.noticed {
                        release.noticed = true;
                        cvar.notify_all();
                    }
                    // The asking again may meet only a lock free of the
                    // holder: stand here until the case says it is gone,
                    // `STARVED` bounding the wait so a case that never
                    // releases reads as its own failure, not a hang. The
                    // turn was taken before the first ask, so this call
                    // still holds the store to itself while it waits and
                    // then asks again: no sibling sits the write lock past
                    // its bound while it waits (#4752).
                    let began = Instant::now();
                    while !release.gone && began.elapsed() < STARVED {
                        let (held, _timed_out) = cvar.wait_timeout(release, RELEASE_POLL).unwrap();
                        release = held;
                    }
                }
                let gate_waited = gate_began.elapsed();
                let retry_began = Instant::now();
                let retry_out = run(&self.home, &refs);
                if !retry_out.status.success() {
                    eprintln!(
                        "retried ask {who}: gate waited {gate_waited:?}, the asking again sat {:?} and answered busy, {} writes of the load got through beside it",
                        retry_began.elapsed(),
                        self.wins.load(Ordering::SeqCst).saturating_sub(w_before),
                        who = who(n),
                    );
                }
                (retry_out, retry_began)
            } else {
                (asked, began)
            };
            let waits = met_lock(&out);
            if out.status.success() {
                if writer {
                    self.wins.fetch_add(1, Ordering::SeqCst);
                }
                done.push(n);
                if done.len() == FLOOR {
                    self.short.fetch_sub(1, Ordering::SeqCst);
                }
                if waits > 0 {
                    self.note(&who(n), &a, &out, waits, false);
                }
            } else {
                failed.push(format!(
                    "{}: asked {:?}, {}",
                    who(n),
                    timed.elapsed(),
                    said(&out)
                ));
            }
            self.in_store.fetch_sub(1, Ordering::SeqCst);
            n += 1;
        }
        (done, failed)
    }
}

/// What a writer process reports: rows it wrote, and the calls that failed.
type WriterAnswer = (Vec<u32>, Vec<String>);

/// What a reader process reports: checks it read, and the calls that failed.
type ReaderAnswer = (usize, Vec<String>);

/// What joining a load's processes gives: the rows its writers wrote, the
/// fewest calls any one process got through by kind, and the failure notes.
type Gathered = (BTreeSet<(i64, String)>, (usize, usize), Vec<String>);

/// The meeting point of the writers one case arranges: each says it stands
/// there, and the case lets them all go together once every one has come.
/// Both waits run under `STARVED`, as the other bounds in this file do, so
/// an arrival that never comes is a panic with a number, not a hang.
struct Arrive {
    state: Mutex<ArriveState>,
    arrived: Condvar,
    gone: Condvar,
}

#[derive(Default)]
struct ArriveState {
    /// The writers that have said they stand at the meeting point.
    count: usize,
    /// Whether the case has let the arranged wave go.
    go: bool,
}

impl Arrive {
    fn new() -> Self {
        Arrive {
            state: Mutex::new(ArriveState::default()),
            arrived: Condvar::new(),
            gone: Condvar::new(),
        }
    }

    /// One writer says it is ready and stands there until the case lets the
    /// wave go. False says it waited `STARVED` for a going that never came.
    fn ready_and_wait(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        state.count += 1;
        self.arrived.notify_all();
        let began = Instant::now();
        while !state.go && began.elapsed() < STARVED {
            let (held, _timed_out) = self.gone.wait_timeout(state, RELEASE_POLL).unwrap();
            state = held;
        }
        state.go
    }

    /// The case waits for every writer and then lets the wave go together.
    /// False says they never all came within `STARVED`.
    fn let_go(&self, writers: u32) -> bool {
        let began = Instant::now();
        let mut state = self.state.lock().unwrap();
        while state.count < writers as usize && began.elapsed() < STARVED {
            let (held, _timed_out) = self.arrived.wait_timeout(state, RELEASE_POLL).unwrap();
            state = held;
        }
        if state.count < writers as usize {
            return false;
        }
        state.go = true;
        self.gone.notify_all();
        true
    }
}

/// The sixteen processes of a load, on one `load`: writers of three rows
/// under a batch of their own, readers of `check`. Writers given an
/// `arrive` stand at that meeting point until the case lets them all go
/// together; the load case passes None and the writers go as the runner
/// lends them a turn, as they always did. The handles are joined by the
/// case.
fn press(
    load: &'static Load,
    arrive: Option<Arc<Arrive>>,
) -> (
    Vec<thread::JoinHandle<WriterAnswer>>,
    Vec<thread::JoinHandle<ReaderAnswer>>,
) {
    let rows = ROWS_PER_WRITE.to_string();
    let writers = (0..WRITERS)
        .map(|w| {
            let rows = rows.clone();
            let arrive = arrive.clone();
            thread::spawn(move || {
                // A case that arranges the writers holds them here until all
                // are ready, so they meet the store together by design.
                if let Some(meeting) = &arrive {
                    if !meeting.ready_and_wait() {
                        panic!("writer {w} waited {STARVED:?} for the case to let it go");
                    }
                }
                let (done, failed) = load.process(
                    true,
                    |n| format!("writer {w}, batch {}", w * 1_000_000 + n as u32),
                    |n| {
                        vec![
                            "test-write".to_string(),
                            "--batch".to_string(),
                            (w * 1_000_000 + n as u32).to_string(),
                            "--rows".to_string(),
                            rows.clone(),
                        ]
                    },
                );
                (
                    done.into_iter().map(|n| w * 1_000_000 + n as u32).collect(),
                    failed,
                )
            })
        })
        .collect();
    let readers = (0..READERS)
        .map(|r| {
            thread::spawn(move || {
                let (done, failed) = load.process(
                    false,
                    |_n| format!("reader {r}"),
                    |_| vec!["check".to_string()],
                );
                (done.len(), failed)
            })
        })
        .collect();
    (writers, readers)
}

/// Join the processes of a load: the rows its writers wrote, the fewest
/// calls any one process got through, and what every failed call said.
fn gather(
    writers: Vec<thread::JoinHandle<WriterAnswer>>,
    readers: Vec<thread::JoinHandle<ReaderAnswer>>,
) -> Gathered {
    let mut want = BTreeSet::new();
    let mut fewest = (usize::MAX, usize::MAX);
    let mut failed = Vec::new();
    for t in writers {
        let (batches, f) = t.join().unwrap();
        fewest.0 = fewest.0.min(batches.len());
        for batch in batches {
            want.extend(expected(batch, ROWS_PER_WRITE));
        }
        failed.extend(f);
    }
    for t in readers {
        let (reads, f) = t.join().unwrap();
        fewest.1 = fewest.1.min(reads);
        failed.extend(f);
    }
    (want, fewest, failed)
}

#[test]
fn eight_writers_and_eight_readers_lose_no_write_and_meet_no_unexplained_wait() {
    let home = home_in_memory("load");
    let load = Load::new(&home);
    let (writers, readers) = press(load, None);
    // A busy database is exit 1 with the word on stderr: a writer that met
    // SQLITE_BUSY to the end of its bound is asked again once, as
    // `Load::process` says, and both its answer and the waits in it are
    // still named. A busy that waited nothing is no such answer, a reader's
    // busy and a call still busy after its one asking stand as findings, and
    // a call that fails on anything else is a finding here at once. The
    // store named every wait itself, so a machine busy with the rest of the
    // gate costs this test nothing it has to be forgiven for.
    let (want, fewest, mut failed) = gather(writers, readers);
    assert!(failed.is_empty(), "{} calls failed:\n{}", failed.len(), {
        failed.truncate(10);
        failed.join("\n")
    });
    let busy = load.busy_fails.load(Ordering::SeqCst);
    assert!(
        busy <= BUSY_ROOM,
        "{busy} calls answered busy after the full bound and were asked again: \
         more than one per writer is a store that is the trouble, not a starved holder"
    );
    let all = load.waited.lock().unwrap().clone();
    let waited: Vec<&Waited> = all.iter().filter(|w| !load_allows(w)).collect();
    assert!(
        waited.is_empty(),
        "{} calls waited on the store:\n{}",
        waited.len(),
        {
            let shown: Vec<String> = waited
                .iter()
                .take(10)
                .map(|w| {
                    format!(
                        "{}: {} waits, asked {:?}, answered {}",
                        w.who, w.waits, w.args, w.said
                    )
                })
                .collect();
            shown.join("\n")
        }
    );
    eprintln!(
        "{} rows written; fewest writes, reads per process: {fewest:?}; {} answers that met the lock, at most {} waits in one call; {} calls answered busy and were asked again",
        want.len(),
        all.len(),
        all.iter().map(|w| w.waits).max().unwrap_or(0),
        busy,
    );
    // Every writer and every reader had its turn many times over.
    assert!(
        fewest.0 >= FLOOR && fewest.1 >= FLOOR,
        "fewest writes, reads: {fewest:?}"
    );
    assert_eq!(rows(&home), want, "every write that answered 0 is there");
    let out = run(&home, &["check"]);
    assert!(out.status.success(), "check: {}", said(&out));
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"integrity\":\"ok\""));
}

#[test]
fn a_write_lock_held_past_the_busy_bound_is_asked_again_and_no_write_is_lost() {
    // The mechanism of the flake, made on purpose: one holder that keeps the
    // write lock past a busy bound, as a process the runner starved does.
    // The eight writers come to that lock by arrangement rather than as the
    // runner assembles them: they wait at a meeting point and step off
    // together.
    // The holder lets go on the load's own note of a busy answer that waited
    // the full bound, woken as the note is counted, so no sleep and no poll
    // of the clock stands between the answer and the release. Every call of
    // the load, first asking and asking again alike, is begun one at a time
    // on the load's turn, served in arrival order, and holds it until its
    // answer is judged: no sibling of the wave stands in the store beside
    // it, so no sibling can sit the write lock past the bound while a call
    // waits, and no call is starved out of its turn. The asking
    // again of a busy answer stands at the load's gate until the case says
    // the held lock is gone, and meets only a store idle but for a call of
    // its own. Every call that meets the holder answers `busy` to its
    // bound, is asked again, and gets through once the holder lets go. What
    // the case shows is the load's recovery from a starved holder; a store
    // that is the trouble rather than a starved holder is named by the busy
    // bound of the case above, not proven away here.
    let home = home_in_memory("starved");
    // The facts the release and the retried askings wait on, with the
    // queue and waker of the turn that lets one call of the load hold the
    // store to itself at a time, given to the load before it starts: the
    // store is still idle, so the load can ask a child for the bound.
    let load = Load::held(
        &home,
        Some((
            Mutex::new(Release {
                noticed: false,
                gone: false,
            }),
            Condvar::new(),
            Mutex::new(Turn {
                next: 0,
                serving: 0,
            }),
            Condvar::new(),
        )),
    );
    let holder = Connection::open(db(&home)).unwrap();
    holder.busy_timeout(Duration::ZERO).unwrap();
    // No sync for this holder, as in `held_lock`: the rollback and the
    // checkpoint the close owes on a disk home wait for the drive, and a
    // release held up that way makes the askings again meet the store's
    // busy bound for the disk's reason, not the case's.
    holder
        .execute_batch(
            "PRAGMA synchronous = OFF; BEGIN IMMEDIATE; INSERT INTO sweep_log (issue, at, action, what, reason) \
             VALUES (0, 1, 'kept', 'starved', 'concurrency');",
        )
        .unwrap();
    // Eight writers stand at the meeting point and none of them asks the
    // store until all are ready and this case lets them go together.
    let arrive = Arc::new(Arrive::new());
    let (writers, readers) = press(load, Some(Arc::clone(&arrive)));
    if !arrive.let_go(WRITERS) {
        panic!("the writers never came to the meeting point: {WRITERS} were expected");
    }
    // Hold until the load itself says a call has sat the bound: the note is
    // counted by `Load::process`, which wakes this thread as it counts it.
    // `STARVED` bounds the wait, as elsewhere in this file, so a runner that
    // never gave the load a turn reads differently from a store that did not
    // sit its bound, and the panic names how many calls were asked.
    let began = Instant::now();
    let (lock, cvar, _turn, _waker) = load
        .release
        .as_ref()
        .expect("the starved load has a release pair");
    let mut release = lock.lock().unwrap();
    while !release.noticed && began.elapsed() < STARVED {
        // wait_timeout, not wait: the elapsed check needs a wake-up of its
        // own, as the releaser of the held-lock case does.
        let (held, _timed_out) = cvar.wait_timeout(release, RELEASE_POLL).unwrap();
        release = held;
    }
    if !release.noticed {
        panic!(
            "the held lock met no busy answer in {:?}: {} calls of the load \
             were asked, so the runner starved it or the store did not sit \
             its bound",
            began.elapsed(),
            load.asks.load(Ordering::SeqCst),
        );
    }
    drop(release);
    // The write lock goes with the rollback, before the close: a checkpoint
    // that the close still owes must not stand between the release and the
    // calls waiting for it. The transaction dies uncommitted either way.
    holder.execute_batch("ROLLBACK;").unwrap();
    drop(holder);
    // And only now the gate lifts: an asking again that starts after this
    // meets a lock free of the holder, and one that stood at the gate meets
    // it too.
    let mut release = lock.lock().unwrap();
    release.gone = true;
    cvar.notify_all();
    drop(release);
    let (want, fewest, mut failed) = gather(writers, readers);
    let busy = load.busy_fails.load(Ordering::SeqCst);
    eprintln!("{busy} calls answered busy and were asked again; fewest writes, reads: {fewest:?}");
    assert!(failed.is_empty(), "{} calls failed:\n{}", failed.len(), {
        failed.truncate(10);
        failed.join("\n")
    });
    // The determinism of the case rests on the token: one call of the load
    // stood in the store at a time, so the only write lock past a bound was
    // the holder's, which the case itself let go. A number above one says
    // a call was begun outside the token, which is how the starved sibling
    // of #4752 came to sit the lock against a retried asking.
    let together = load.met_together.load(Ordering::SeqCst);
    assert_eq!(
        (together, load.in_store.load(Ordering::SeqCst)),
        (1, 0),
        "{} calls of the load stood in the store together, {} stand there now",
        together,
        load.in_store.load(Ordering::SeqCst),
    );
    assert!(
        busy > 0,
        "the held lock met no busy answer: the case proved nothing"
    );
    assert!(
        fewest.0 >= FLOOR && fewest.1 >= FLOOR,
        "fewest writes, reads: {fewest:?}"
    );
    // The holder's transaction died with it, uncommitted: only the load's
    // own rows are there.
    assert_eq!(rows(&home), want, "every write that answered 0 is there");
    let out = run(&home, &["check"]);
    assert!(out.status.success(), "check: {}", said(&out));
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"integrity\":\"ok\""));
}

#[test]
fn three_batches_of_rows_keep_their_own_keys_and_check_counts_them() {
    // The writer's rows go to `sweep_log`, the table a real verb writes
    // (`sweep-locks`), keyed (issue, at, what): the batch is the issue and the
    // row number is the tail of `what`, so three batches written in the same
    // second still name nine distinct keys and no insert is refused. `check`
    // counts them under sweep_log, and no other counted table gained a row.
    let home = home("keys");
    let mut want = BTreeSet::new();
    for batch in 1..=3u32 {
        let (batch_s, rows_s) = (batch.to_string(), "3".to_string());
        let asked = [
            "test-write",
            "--batch",
            batch_s.as_str(),
            "--rows",
            rows_s.as_str(),
        ];
        let out = run(&home, &asked);
        assert!(out.status.success(), "batch {batch}: {}", said(&out));
        assert!(
            String::from_utf8_lossy(&out.stdout)
                .contains(&format!(r#""batch":{batch},"rows":3}}"#)),
            "batch {batch}: {}",
            said(&out)
        );
        want.extend(expected(batch, 3));
    }
    let seen = rows(&home);
    assert_eq!(seen.len(), 9, "no batch lost a row to another's key");
    assert_eq!(seen, want, "each batch wrote its own `what`");
    let out = run(&home, &["check"]);
    assert!(out.status.success(), "check: {}", said(&out));
    let answer = String::from_utf8_lossy(&out.stdout);
    let counts = row_counts(&answer);
    assert_eq!(counts.get("sweep_log"), Some(&9), "{answer}");
    let others = tables_with_other_rows(&counts);
    assert!(others.is_empty(), "rows outside sweep_log: {others:?}");
}

#[test]
fn a_call_kept_out_by_a_held_lock_reports_its_wait() {
    // The other side of `met_lock`, and the reason the load test above can trust
    // it: a call that really is kept out of the store says so. Without this case
    // a notice that never prints -- a renamed word, a variable nobody reads --
    // would make the load test pass on a store that was nothing but locks, which
    // is the failure it exists to catch. Both kinds of call are asked: the writer
    // for the load, the reader because `check` is what the load runs beside it.
    let held = home_in_memory("held-lock");
    let out = run(&held, &["test-write", "--batch", "1", "--rows", "1"]);
    assert!(out.status.success(), "{}", said(&out));
    let holder = held_lock(&held, "held");
    // The reader is asked of a lock of its own, in a home of its own: WAL lets a
    // reader go on while a writer's transaction is open, so only the one lock
    // that keeps the file itself away -- `locking_mode EXCLUSIVE`, which holds it
    // after a write -- is what a `check` can be kept out of, and the writer's own
    // wait would otherwise be over before the reader was asked. The unit case for
    // the same fact is `verbs_tests::a_reader_waits_out_a_short_lock`.
    let read_home = home_in_memory("held-lock-read");
    assert!(
        run(&read_home, &["test-write", "--batch", "1", "--rows", "1"])
            .status
            .success()
    );
    let read_holder = held_lock(&read_home, "held");
    // The holders let go when both calls below have said they met the lock, not
    // after a fixed moment: a timer raced child start-up, and a child slower
    // than the timer met its lock to the end instead of being waited out.
    // `STARVED` releases anyway, so a call that never says it waited fails its
    // own assertion instead of hanging: the releaser sleeps no longer than
    // `RELEASE_POLL` at a stretch, so the bound is seen even with no notice.
    let seen = Arc::new((Mutex::new(0usize), Condvar::new()));
    let releaser = {
        let seen = Arc::clone(&seen);
        std::thread::spawn(move || {
            let (lock, cvar) = &*seen;
            let start = Instant::now();
            let mut guard = lock.lock().unwrap();
            while *guard < 2 && start.elapsed() < STARVED {
                // wait_timeout, not wait: the elapsed check needs a wake-up of
                // its own, or a child that never notifies hangs this thread and
                // the holders never drop.
                let (held, _timed_out) = cvar.wait_timeout(guard, RELEASE_POLL).unwrap();
                guard = held;
            }
            drop(guard);
            drop(holder);
            drop(read_holder);
        })
    };
    let reader = {
        let seen = Arc::clone(&seen);
        std::thread::spawn(move || {
            let watched = run_watch(&read_home, &["check"], &seen);
            (read_home, watched)
        })
    };
    let writer = run_watch(&held, &["test-write", "--batch", "2", "--rows", "1"], &seen);
    let (reader_home, watched) = reader.join().unwrap();
    releaser.join().unwrap();
    assert!(
        writer.waits >= 1,
        "a writer kept out of the store by a held lock said nothing: {}",
        said_watch(&writer)
    );
    assert!(
        watched.waits >= 1,
        "a reader kept out of the store by a held lock said nothing: {}",
        said_watch(&watched)
    );
    // Both waits were waited out rather than met, so both calls did their work:
    // the rows are there and the store still reads well.
    let out = run(&held, &["test-write", "--batch", "3", "--rows", "1"]);
    assert!(out.status.success(), "{}", said(&out));
    let want: BTreeSet<(i64, String)> = expected(1, 1)
        .chain(expected(2, 1))
        .chain(expected(3, 1))
        .chain([(HELD_ISSUE, "held".to_string())])
        .collect();
    assert_eq!(rows(&held), want, "what the calls that waited wrote");
    let out = run(&held, &["check"]);
    assert!(out.status.success(), "check: {}", said(&out));
    let out = run(&reader_home, &["check"]);
    assert!(out.status.success(), "check: {}", said(&out));
}

/// The rows of the writer this case kills. A `sweep_log` row is small: about
/// 45 bytes of payload, ~90 bytes of page counting its key. SQLite writes dirty
/// pages into the -wal only once they pass its 2 MiB page cache, so this many
/// rows are what puts pages of the open transaction on disk before it dies.
const KILLED_ROWS: u32 = 60_000;
/// The bytes the -wal must have gained while that transaction is still open.
/// 60_000 small rows spill about 3.5 MiB past the page cache, so a third of it
/// is asked for: the bound says the writes reached disk, and nothing about how
/// big one row is. It moved from the same 1 MiB over 4000 rows of 1 KiB note
/// when `test-write` went from branch_checks to sweep_log.
const KILLED_WAL_BYTES: u64 = 1024 * 1024;

#[test]
fn a_writer_killed_mid_transaction_leaves_a_whole_store_and_none_of_its_rows() {
    let home = home("killed");
    let out = run(&home, &["test-write", "--batch", "1", "--rows", "10"]);
    assert!(out.status.success(), "{}", said(&out));
    let wal = |home: &Path| {
        std::fs::metadata(PathBuf::from(format!("{}-wal", db(home).display())))
            .map_or(0, |m| m.len())
    };
    let before = wal(&home);

    let rows_s = KILLED_ROWS.to_string();
    let mut child = store(
        &home,
        &[
            "test-write",
            "--batch",
            "2",
            "--rows",
            rows_s.as_str(),
            "--hold",
        ],
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.contains("\"held\":true"), "the writer said {line:?}");

    // Mid-transaction: it holds the write lock, none of its rows is visible,
    // and some of them are on disk.
    let probe = Connection::open(db(&home)).unwrap();
    probe.busy_timeout(Duration::ZERO).unwrap();
    let begin = probe.execute_batch("BEGIN IMMEDIATE").unwrap_err();
    assert_eq!(begin.sqlite_error_code(), Some(ErrorCode::DatabaseBusy));
    let seen: i64 = probe
        .query_row("SELECT count(*) FROM sweep_log WHERE issue = 2", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(seen, 0);
    drop(probe);
    assert!(
        wal(&home) > before + KILLED_WAL_BYTES,
        "the -wal grew from {before} to {} bytes",
        wal(&home)
    );

    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.signal(), Some(9), "{status:?}");

    let out = run(&home, &["check"]);
    assert!(out.status.success(), "check: {}", said(&out));
    let answer = String::from_utf8_lossy(&out.stdout);
    assert!(answer.contains("\"integrity\":\"ok\""), "{answer}");
    let counts = row_counts(&answer);
    assert_eq!(counts.get("sweep_log"), Some(&10), "{answer}");
    assert_eq!(rows(&home), expected(1, 10).collect());

    // The lock died with the process: the next writer is not kept waiting.
    let out = run(&home, &["test-write", "--batch", "3", "--rows", "1"]);
    assert!(out.status.success(), "{}", said(&out));
}

/// The text of this very file, read at the head under test, so the three
/// laws below can say what the harness of the starved case is made of. The
/// case it walks is the one named in the issue tehas-app/tehas-factory#4892:
/// its release starved the retriers under a busy machine and passed on a
/// quiet one, and a shape read from the file says one thing every time
/// where a timing read from the runner said one thing only when the
/// machine lent it turns.
fn this_file() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/concurrency.rs"))
        .expect("the harness reads its own file")
}

/// The part of the file from one marker to the next. A marker that has
/// moved is named, so a law that cannot find its road reads as the harness
/// having moved and not as a silent pass.
fn region(src: &str, from: &str, until: &str) -> String {
    let a = src
        .find(from)
        .unwrap_or_else(|| panic!("the harness moved: {from} is gone from this file"));
    let b = src[a..]
        .find(until)
        .unwrap_or_else(|| panic!("the harness moved: {until} is gone from this file"));
    src[a..a + b].to_string()
}

const STARVED_CASE: &str =
    "fn a_write_lock_held_past_the_busy_bound_is_asked_again_and_no_write_is_lost";
const AFTER_STARVED_CASE: &str =
    "#[test]\nfn three_batches_of_rows_keep_their_own_keys_and_check_counts_them";

#[test]
fn the_release_of_the_held_lock_holds_no_sleep_and_no_fixed_window() {
    // The sleep fault of #4892: the release of the held lock looked at the
    // clock after a fixed sleep, with a fixed window floored under the
    // wait, so on a machine that carried its helpers elsewhere the answer
    // came late and the release came later. The release must be woken by
    // what it waits for and nothing else: a sleep or a fixed window
    // standing in the road again is the flake of the issue returning.
    let src = this_file();
    let road = region(&src, STARVED_CASE, AFTER_STARVED_CASE);
    let sleeper = format!("{}::sleep", "thread");
    assert!(
        !road.contains(&sleeper),
        "a fixed sleep stands in the road of the held lock release"
    );
    let window = format!("const {}:", "HELD");
    assert!(
        !src.contains(&window),
        "a fixed window is floored under the held lock wait again"
    );
}

#[test]
fn the_asking_again_of_a_busy_answer_waits_until_the_held_lock_is_gone() {
    // The gone fault of #4892: an asking again begun while the holder still
    // kept the write lock met it to its own bound and answered busy a
    // second time, and the law stopped there (the red of run twenty nine of
    // forty: the asking came five seconds late and still read busy). The
    // road of a retried asking must pass only after the case has said the
    // held lock is gone, and the gone word must be answered as the last
    // holder goes rather than at the next look at a clock.
    let src = this_file();
    let road = region(
        &src,
        "let (out, timed) = if retried {",
        "let waits = met_lock(&out);",
    );
    let gate = format!("release.{}gone", "");
    assert!(
        road.contains(&gate),
        "an asking again is begun without first hearing that the held lock is gone"
    );
}

#[test]
fn the_load_of_the_held_lock_case_holds_the_store_to_itself_for_every_call() {
    // The contention fault of #4752: on a runner starved of turns, a call
    // begun outside the load's token met the write lock another call of
    // the same wave sat past the bound, answered busy, was asked again the
    // one time the load's policy allows, and failed there. The token must
    // be taken before the first ask, not only before the asking again, so
    // one call of the held load stands in the store at a time and the only
    // lock past the bound is the one the case itself holds and releases.
    let src = this_file();
    let road = region(&src, "fn process(", "let retried = writer");
    assert!(
        road.contains("solo.lock()"),
        "the first asking of a call is begun before the token is taken, so \
         a call of the held load can stand in the store beside its siblings"
    );
}

#[test]
fn the_writers_of_the_held_lock_case_step_off_from_one_meeting_point() {
    // The barrier fault of #4892: the eight writers met the held lock as
    // the runner happened to assemble them, so the wave that sits the
    // bound to its end was a matter of luck, and the law passed only on a
    // quiet machine. The case arranges the writers at one meeting point
    // and lets the whole wave go together once all have come: let go when
    // all are ready, so the law says one thing under load and unloaded
    // alike.
    let src = this_file();
    let road = region(&src, STARVED_CASE, AFTER_STARVED_CASE);
    let meeting = format!("struct {}", "Arrive");
    assert!(
        src.contains(&meeting) && road.contains("arrive.let_go("),
        "the writers meet the held lock as the runner assembles them, not by arrangement"
    );
}
