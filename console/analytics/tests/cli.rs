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
