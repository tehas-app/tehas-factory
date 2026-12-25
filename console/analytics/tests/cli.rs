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
    kept_as(home, "event").len()
}

/// The finished files of the folder with this extension.
fn kept_as(home: &TestDir, extension: &str) -> Vec<std::path::PathBuf> {
    let dir = Home::new(home.path()).state(State::AnalyticsSpool);
    std::fs::read_dir(dir).map_or(Vec::new(), |d| {
        d.flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == extension))
            .collect()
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
        said.starts_with("analytics: WARN the copy lacks what is kept for a later run: "),
        "{said}"
    );
    assert!(to.is_file());
    assert_eq!(kept(&home), 1);
    holder.execute_batch("ROLLBACK").unwrap();
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    assert_eq!((events(&home).len(), kept(&home)), (1, 0));
}

/// Writes the facts of a run and of a planning turn that both started at
/// `started`, and what the cycle left of the run, and gives the arguments of
/// the call that records each.
fn run_and_turn(home: &TestDir, started: i64) -> [Vec<String>; 2] {
    let [from, step_end, to] = [0, 120, 600].map(|s| tehas_core::time::iso(started + s));
    let put = |name: &str, text: &str| {
        let p = home.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p.to_str().unwrap().to_string()
    };
    let run = put(
        "tmp/run.json",
        &format!(
            r#"{{"line":{{"at":"{to}","started":{started},"rc":1,"status":"failed",
                "failure_kind":"tool","failure_cause":"push refused: token=ghp_abcdefghijklmnopqrstuvwxyz123456"}},
                "attempt":2,"approval":null,"rukas":"abcdef1",
                "settings":{{"container":{{"PI_ENSEMBLE_API_KEY":"sk-abc123def456ghi789jkl0"}},"host":{{}}}}}}"#
        ),
    );
    let note = Home::new(home.path()).cycle_note(7, tehas_core::cycle_notes::Note::Result);
    put(
        note.strip_prefix(home.path()).unwrap().to_str().unwrap(),
        &format!(
            r#"{{"schemaVersion":5,"issues":[{{"issue":7,"usage":{{"input":1200,"output":34,
                "byRole":{{"ops":{{"input":1200,"output":34}}}}}},
                "steps":[{{"step":"build","startedAt":"{from}","endedAt":"{step_end}"}}]}}]}}"#
        ),
    );
    let turn = put(
        "tmp/turn.json",
        &format!(r#"{{"running":true,"turns":2,"startedAt":"{from}","answers":[]}}"#),
    );
    let words = |w: &[&str]| w.iter().map(|w| w.to_string()).collect();
    [
        words(&["run", "7", "--facts", &run]),
        words(&["plan", "8", "--rc", "0", "--facts", &turn]),
    ]
}

/// Every run in the database: id, end, turn number and input tokens, and how
/// many steps and roles stand under it.
type Row = (String, i64, Option<i64>, Option<i64>, i64, i64);

fn runs(home: &TestDir) -> Vec<Row> {
    let file = Home::new(home.path()).state(State::AnalyticsDb);
    let conn = rusqlite::Connection::open(file).unwrap();
    let mut q = conn
        .prepare(
            "SELECT id, ended, turns, input,
               (SELECT count(*) FROM run_steps WHERE run_id = id),
               (SELECT count(*) FROM run_roles WHERE run_id = id)
             FROM runs ORDER BY id DESC",
        )
        .unwrap();
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .unwrap();
    rows.collect::<rusqlite::Result<_>>().unwrap()
}

/// Runs a call that cannot write, the test holding the database's turn, and
/// kills it once it has kept its fact, or has given up by itself. No speed of
/// the machine decides which. The file it kept, if any.
fn killed_behind_the_holder(home: &TestDir, args: &[String]) -> Option<std::path::PathBuf> {
    let before = kept_as(home, "run");
    let new = || {
        kept_as(home, "run")
            .into_iter()
            .find(|f| !before.contains(f))
    };
    let mut child = Command::new(ANALYTICS)
        .args(args)
        .env("TEHAS_HOME", home.path())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    while new().is_none() && child.try_wait().unwrap().is_none() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let _ = child.kill();
    child.wait().unwrap();
    new()
}

/// A run and a planning turn whose calls are killed while another program
/// holds the database. What they were read from is gone when the later call
/// comes, and still each has its row, with its own time and figures. The end
/// of the turn is the moment of its call, as its file holds it.
#[test]
fn a_run_and_a_turn_killed_behind_a_slow_holder_are_written_by_a_later_call() {
    let home = scratch("runs-killed");
    let h = home.to_str().unwrap();
    let started = tehas_core::time::now() - 3600;
    let calls = run_and_turn(&home, started);
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    let lock = Home::new(home.path()).state(State::AnalyticsLock);
    let turn = tehas_core::lock::try_lock(&lock).unwrap().unwrap();
    let mut ends = Vec::new();
    for args in &calls {
        let file = killed_behind_the_holder(&home, args).expect("the call kept nothing");
        // Its text names no key, though the facts it was read from hold two.
        let text = std::fs::read_to_string(&file).unwrap();
        for secret in ["ghp_", "abcdefghijkl", "sk-abc123", "API_KEY"] {
            assert!(!text.contains(secret), "{text}");
        }
        let kept: serde_json::Value = serde_json::from_str(&text).unwrap();
        ends.push(
            kept[&args[0].replace("run", "work")]["ended"]
                .as_i64()
                .unwrap(),
        );
    }
    assert_eq!(runs(&home), [], "nothing is written behind the holder");
    std::fs::remove_dir_all(home.join("tmp")).unwrap();
    std::fs::remove_dir_all(Home::new(home.path()).state_dir().join("cycles")).unwrap();
    drop(turn);
    for _ in 0..2 {
        assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
        let rows = runs(&home);
        let [run, plan] = &rows[..] else {
            panic!("a run or a turn is missing or there twice: {rows:?}")
        };
        assert_eq!(ends[0], started + 600);
        let id = format!("work-7-{started}");
        assert_eq!(*run, (id, ends[0], None, Some(1200), 1, 1));
        let id = format!("plan-8-{started}");
        assert_eq!(*plan, (id, ends[1], Some(3), None, 0, 0));
        assert_eq!(
            kept_as(&home, "run").len(),
            0,
            "a written run is still kept"
        );
    }
}

/// The same call again, and the file of a call killed between its commit and
/// the removal of the file: one row each.
#[test]
fn a_run_or_turn_given_twice_or_killed_after_its_commit_has_one_row() {
    let home = scratch("runs-twice");
    let h = home.to_str().unwrap();
    let calls = run_and_turn(&home, tehas_core::time::now() - 3600);
    let record = |args: &[String]| {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(status(Some(h), &args), (0, String::new()));
    };
    calls.iter().for_each(|args| record(args));
    let first = runs(&home);
    assert_eq!(first.len(), 2);
    calls.iter().for_each(|args| record(args));
    assert_eq!(runs(&home), first);

    let lock = Home::new(home.path()).state(State::AnalyticsLock);
    let turn = tehas_core::lock::try_lock(&lock).unwrap().unwrap();
    for args in &calls {
        killed_behind_the_holder(&home, args).expect("the call kept nothing");
    }
    drop(turn);
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    assert_eq!(runs(&home), first);
    assert_eq!(kept_as(&home, "run").len(), 0);
}

/// The next sample follows soon, so one that cannot be written leaves nothing.
#[test]
fn a_sample_that_cannot_be_written_is_not_kept() {
    let home = scratch("sample-killed");
    let h = home.to_str().unwrap();
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    let file = Home::new(home.path()).state(State::AnalyticsDb);
    rusqlite::Connection::open(&file)
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON samples
             BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .unwrap();
    assert_eq!(status(Some(h), &["sample"]).0, 70);
    let spool = Home::new(home.path()).state(State::AnalyticsSpool);
    assert_eq!(std::fs::read_dir(spool).map_or(0, |d| d.count()), 0);
}

/// A turn with a word of another release goes with a line that says so, as a
/// run does: the insert that passes over a turn that is there hides nothing.
#[test]
fn a_kept_turn_the_schema_refuses_is_named_in_a_warning() {
    let home = scratch("turn-refused");
    let h = home.to_str().unwrap();
    assert_eq!(status(Some(h), &["sample"]), (0, String::new()));
    let spool = Home::new(home.path()).state(State::AnalyticsSpool);
    std::fs::create_dir_all(&spool).unwrap();
    // Kept now, so that its age is no reason to remove it.
    let file = spool.join(format!("{:020}-1.run", tehas_core::time::now_ms()));
    let started = tehas_core::time::now() - 60;
    let line = format!(
        r#"{{"plan":{{"id":"plan-8-{started}","issue":8,"started":{started},"outcome":"teleported"}}}}"#
    );
    std::fs::write(&file, line + "\n").unwrap();
    let (code, said) = status(Some(h), &["sample"]);
    assert_eq!(code, 0, "{said}");
    let lost = format!("analytics: WARN a kept run is lost: {}: ", file.display());
    assert!(said.starts_with(&lost), "{said:?}");
    assert!(said.contains("CHECK constraint failed"), "{said:?}");
    assert_eq!((runs(&home).len(), file.exists()), (0, false));
}
