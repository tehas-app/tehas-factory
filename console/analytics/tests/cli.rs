//! The program as the bash commands call it: its exit statuses.

use std::process::Command;
use tehas_core::home::{Home, State};
use tehas_core::testdir::TestDir;

const ANALYTICS: &str = env!("CARGO_BIN_EXE_analytics");

/// A home of this test process's own: two runs of the tests at once, as a
/// loaded gate makes, never share one.
fn scratch(name: &str) -> TestDir {
    TestDir::new(&format!("analytics-cli-{name}"))
}

fn status(home: Option<&str>, args: &[&str]) -> (i32, String) {
    let mut cmd = Command::new(ANALYTICS);
    cmd.args(args).env_remove("TEHAS_HOME");
    if let Some(h) = home {
        cmd.env("TEHAS_HOME", h);
    }
    let out = cmd.output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn without_tehas_home_it_stops_with_78_and_writes_nothing() {
    let (code, err) = status(None, &["prune"]);
    assert_eq!(code, 78);
    assert_eq!(err, "analytics: TEHAS_HOME is not set to a directory\n");
    let dir = scratch("relative");
    let missing = dir.join("missing");
    assert_eq!(status(Some(missing.to_str().unwrap()), &["prune"]).0, 78);
    assert!(!missing.exists());
    assert_eq!(status(Some("relative/home"), &["prune"]).0, 78);
}

#[test]
fn a_wrong_argument_is_a_usage_error() {
    let home = scratch("usage");
    let h = home.to_str().unwrap();
    for args in [
        &[][..],
        &["run"],
        &["run", "3"],
        &["plan", "3", "--rc", "0"],
        &["event", "3", "shipped"],
        &["report"],
    ] {
        let (code, err) = status(Some(h), args);
        assert_eq!(code, 64, "{args:?}");
        assert!(err.starts_with("usage: analytics"), "{args:?}");
    }
    assert!(!Home::new(home.path()).state_dir().exists());
}

#[test]
fn an_event_makes_the_database_and_a_run_without_history_is_65() {
    let home = scratch("event");
    let h = home.to_str().unwrap();
    assert_eq!(
        status(Some(h), &["event", "3", "ready"]),
        (0, String::new())
    );
    assert!(Home::new(home.path()).state(State::AnalyticsDb).is_file());
    let facts = home.join("facts.json");
    std::fs::write(&facts, r#"{"line":null,"attempt":0}"#).unwrap();
    let f = facts.to_str().unwrap();
    let (code, err) = status(Some(h), &["run", "3", "--facts", f]);
    assert_eq!(code, 65);
    assert_eq!(
        err,
        "analytics: no history of issue 3, so no run to record\n"
    );
    let missing = home.join("missing.json");
    let (code, err) = status(Some(h), &["run", "3", "--facts", missing.to_str().unwrap()]);
    assert_eq!(code, 65);
    assert!(
        err.starts_with("analytics: no facts of the run of issue 3"),
        "{err}"
    );
}

/// Openers each in a process of its own, the case the threads of
/// `tests.rs` cannot make: each exits, closing its connection while the
/// others work, and none loses its write. The database's turn, its lock
/// file, is what serialises the opens; the writes queue on the database's
/// own lock, and an opener that waits for it and then writes passes this
/// the same as one that never met it. What is asserted after the last
/// opener exits is that every event stands exactly once: none lost, none
/// written twice.
#[test]
fn programs_that_open_the_database_at_once_all_write_their_event() {
    let home = scratch("events-at-once");
    let h = home.to_str().unwrap();
    let children: Vec<_> = (1..=8i64)
        .map(|i| {
            Command::new(ANALYTICS)
                .args(["event", &i.to_string(), "ready"])
                .env_remove("TEHAS_HOME")
                .env("TEHAS_HOME", h)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "an opener failed: {said}");
        assert_eq!(said, "", "an opener spoke");
    }
    let conn =
        rusqlite::Connection::open(Home::new(home.path()).state(State::AnalyticsDb)).unwrap();
    let events: i64 = conn
        .query_row("SELECT count(*) FROM issue_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(events, 8, "an opener lost its write");
    // Not merely eight rows: each issue's one event stands exactly once.
    let mut stmt = conn
        .prepare("SELECT issue, count(*) FROM issue_events WHERE event = 'ready' GROUP BY issue")
        .unwrap();
    let each: Vec<(i64, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let once: Vec<(i64, i64)> = (1..=8i64).map(|i| (i, 1)).collect();
    assert_eq!(each, once, "an event is not there exactly once");
}

/// The lost events of a slow disk, made by the holder itself: it holds the
/// write lock and commits every two milliseconds, synchronous off, for
/// twice the busy timeout plus a second. No fixed wait outwaits that, so
/// only a write that restarts while the file moves lands its event. None
/// may exit with the locked error, none may say a word, every event must
/// be in the file.
#[test]
fn programs_writing_behind_a_holder_that_keeps_the_file_moving_all_write_their_event() {
    // db::BUSY_TIMEOUT, the wait of one statement inside the program. It is
    // not the bound of an event's write: that waits WRITE_WAIT, and its wait
    // starts again whenever the file moves. The holder runs past twice it.
    const BUSY_TIMEOUT_SECS: u64 = 5;
    let holder_on = std::time::Duration::from_secs(2 * BUSY_TIMEOUT_SECS + 1);
    let home = scratch("events-behind-holder");
    let h = home.to_str().unwrap();
    let db_file = Home::new(home.path()).state(State::AnalyticsDb);
    assert_eq!(
        status(Some(h), &["event", "1", "ready"]),
        (0, String::new())
    );
    let mut holder = rusqlite::Connection::open(&db_file).unwrap();
    // The holder must win the write lock back from eight writers on every
    // pass. With the default busy wait of 5 s, which near its end asks only
    // every 100 ms, a slow disk's fsyncs and the writers' quicker asking can
    // starve it until it gives up with the locked error. It asks every
    // millisecond, as the program does, and waits for one lock up to about
    // two minutes, far past the program's own write wait, so it neither
    // starves nor runs out during the test, and a lock never let go still
    // fails the test instead of hanging it.
    holder
        .busy_handler(Some(|tries: i32| {
            std::thread::sleep(std::time::Duration::from_millis(1));
            tries < 120_000
        }))
        .unwrap();
    // The progress laws' holder trick: no sync, so a commit moves the file
    // when it writes, not when the machine's disk confirms it.
    holder
        .execute_batch(
            "PRAGMA synchronous = OFF;
             CREATE TABLE holder_progress (seq INTEGER);
             BEGIN IMMEDIATE;",
        )
        .unwrap();
    let holder = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let mut seq = 0i64;
        while start.elapsed() < holder_on {
            seq += 1;
            holder.execute_batch("COMMIT; BEGIN IMMEDIATE;").unwrap();
            holder
                .execute(
                    "INSERT INTO holder_progress VALUES (?1)",
                    rusqlite::params![seq],
                )
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        holder.execute_batch("COMMIT").unwrap();
    });
    let children: Vec<_> = (10..=17i64)
        .map(|i| {
            Command::new(ANALYTICS)
                .args(["event", &i.to_string(), "ready"])
                .env_remove("TEHAS_HOME")
                .env("TEHAS_HOME", h)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "an opener failed: {said}");
        assert_eq!(said, "", "an opener spoke");
    }
    holder.join().unwrap();
    let conn = rusqlite::Connection::open(&db_file).unwrap();
    let events: i64 = conn
        .query_row("SELECT count(*) FROM issue_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(events, 9, "an opener lost its write");
}

/// Every event in the database: issue, event and time, in the order of the
/// rows.
fn events(home: &TestDir) -> Vec<(i64, String, i64)> {
    let file = Home::new(home.path()).state(State::AnalyticsDb);
    let conn = rusqlite::Connection::open(file).unwrap();
    let mut q = conn
        .prepare("SELECT issue, event, at FROM issue_events ORDER BY rowid")
        .unwrap();
    let rows = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    rows.collect::<rusqlite::Result<_>>().unwrap()
}

/// The files that hold an event no run has written yet.
fn kept(home: &TestDir) -> usize {
    let dir = Home::new(home.path()).state(State::AnalyticsSpool);
    std::fs::read_dir(dir).map_or(0, |d| {
        d.flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "event"))
            .count()
    })
}

/// What a caller's time limit does to an event on a slow disk. The test holds
/// the database's turn and never moves, so the program cannot write whatever
/// the machine's speed, and it is killed only once it has kept the event, or
/// has given up by itself. A later run writes each event, once, at its own
/// time and in the order they came.
#[test]
fn an_event_whose_program_is_killed_behind_a_slow_holder_is_written_by_a_later_run() {
    let home = scratch("killed");
    let h = home.to_str().unwrap();
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    let lock = Home::new(home.path()).state(State::AnalyticsLock);
    let turn = tehas_core::lock::try_lock(&lock).unwrap().unwrap();
    // The later event has the earlier time: the order is the order they came.
    let now = tehas_core::time::now();
    let given = [("started", now - 100), ("ended", now - 200)];
    for (n, (event, at)) in given.into_iter().enumerate() {
        let mut child = Command::new(ANALYTICS)
            .args(["event", "7", event, "--at", &at.to_string()])
            .env("TEHAS_HOME", h)
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        while kept(&home) <= n && child.try_wait().unwrap().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = child.kill();
        child.wait().unwrap();
    }
    assert_eq!(events(&home), [], "nothing is written behind the holder");
    drop(turn);
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    assert_eq!(
        events(&home),
        given.map(|(event, at)| (7, event.to_string(), at)),
        "an event was lost"
    );
    assert_eq!(kept(&home), 0, "a written event is still kept");
}

#[test]
fn an_event_only_kept_opens_no_database_and_the_next_event_writes_both() {
    let home = scratch("keep");
    let h = home.to_str().unwrap();
    let at = tehas_core::time::now() - 60;
    let t = at.to_string();
    for wrong in [
        &["event", "3", "merged", "--keep", "--at", &t][..],
        &["event", "3", "merged", "--keep", "--keep"],
        &["sample", "--keep"],
    ] {
        assert_eq!(status(Some(h), wrong).0, 64, "{wrong:?}");
    }
    assert_eq!(
        status(Some(h), &["event", "3", "merged", "--at", &t, "--keep"]),
        (0, String::new())
    );
    assert_eq!(kept(&home), 1);
    assert!(!Home::new(home.path()).state(State::AnalyticsDb).exists());
    assert_eq!(
        status(Some(h), &["event", "4", "merged", "--at", &t]),
        (0, String::new())
    );
    assert_eq!(
        events(&home),
        [3, 4].map(|issue| (issue, "merged".to_string(), at))
    );
    assert_eq!(kept(&home), 0);
}

/// A copy does not wait for a writer: the holder keeps the write lock until
/// the copy is there, and the file moves all the while, which any other write
/// of the program would wait on without an end. The event stays kept.
#[test]
fn a_copy_behind_a_held_write_lock_is_made_and_leaves_the_event_kept() {
    let home = scratch("copy-held");
    let h = home.to_str().unwrap();
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    assert_eq!(
        status(Some(h), &["event", "3", "ended", "--keep"]),
        (0, String::new())
    );
    let file = Home::new(home.path()).state(State::AnalyticsDb);
    let holder = rusqlite::Connection::open(&file).unwrap();
    holder.execute_batch("BEGIN IMMEDIATE").unwrap();
    let to = home.join("copy.db");
    let mut child = Command::new(ANALYTICS)
        .args(["copy", "--to", to.to_str().unwrap()])
        .env("TEHAS_HOME", h)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Only a copy that waits for the holder meets this bound.
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > std::time::Duration::from_secs(90) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the copy waits for the holder of the write lock");
        }
        // By another process: this one closing the file would give the
        // holder's lock back.
        let touched = Command::new("touch").arg("-c").arg(&file).status().unwrap();
        assert!(touched.success());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{said}");
    assert!(
        said.starts_with("analytics: WARN the copy lacks the events kept for a later run: "),
        "{said}"
    );
    assert!(to.is_file());
    assert_eq!(kept(&home), 1);
    holder.execute_batch("ROLLBACK").unwrap();
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    assert_eq!((events(&home).len(), kept(&home)), (1, 0));
}
