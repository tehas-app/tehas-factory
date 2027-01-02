//! The logs folder is an input to the sessions snapshot. A missing folder is
//! empty; a folder that cannot be read fails without replacing an earlier
//! snapshot.

use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tehas_core::home::{Home, State};
use tehas_core::testdir::TestDir;

const ANALYTICS: &str = env!("CARGO_BIN_EXE_analytics");

fn scratch(name: &str) -> TestDir {
    TestDir::new(&format!("analytics-sessions-logs-{name}"))
}

fn run(home: &Path, args: &[&str]) -> Output {
    Command::new(ANALYTICS)
        .args(args)
        .env("TEHAS_HOME", home)
        .output()
        .unwrap()
}

fn init(home: &Path) {
    let out = run(home, &["event", "7", "started"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
}

fn add_run(home: &Path, id: &str, started: i64, ended: i64) {
    let conn = rusqlite::Connection::open(Home::new(home).state(State::AnalyticsDb)).unwrap();
    conn.execute(
        "INSERT INTO runs (id, kind, issue, how, started, ended, outcome) \
         VALUES (?1, 'work', 7, 'approved', ?2, ?3, 'offered')",
        rusqlite::params![id, started, ended],
    )
    .unwrap();
}

fn sessions(home: &Path, out: &Path) -> Output {
    run(home, &["sessions", "--out", out.to_str().unwrap()])
}

#[test]
fn an_unreadable_logs_folder_keeps_the_previous_snapshot() {
    let home = scratch("unreadable");
    init(home.path());
    let now = tehas_core::time::now();
    add_run(home.path(), "work-7-first", now - 3600, now - 3000);
    let logs = home.path().join("logs");
    fs::create_dir(&logs).unwrap();
    let out = home.path().join("snapshot");

    let first = sessions(home.path(), &out);
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    let snapshot = out.join("sessions.jsonl");
    let before = fs::read(&snapshot).unwrap();
    let stamp = fs::read(out.join("sessions.jsonl.stamp")).unwrap();

    // Change the fingerprint so the second call must read the logs folder.
    add_run(home.path(), "work-7-second", now - 1800, now - 600);
    fs::remove_dir(&logs).unwrap();
    fs::write(&logs, "not a folder").unwrap();
    let second = sessions(home.path(), &out);
    assert_eq!(second.status.code(), Some(70), "{second:?}");
    let error = String::from_utf8_lossy(&second.stderr);
    assert!(error.contains(logs.to_str().unwrap()), "{error}");
    assert!(error.contains("could not be read"), "{error}");
    assert!(error.contains("directory"), "{error}");
    assert_eq!(fs::read(&snapshot).unwrap(), before);
    assert_eq!(fs::read(out.join("sessions.jsonl.stamp")).unwrap(), stamp);
}

#[test]
fn a_missing_logs_folder_writes_empty_log_lists() {
    let home = scratch("missing");
    init(home.path());
    let now = tehas_core::time::now();
    add_run(home.path(), "work-7-first", now - 3600, now - 3000);
    add_run(home.path(), "work-7-second", now - 1800, now - 600);
    let out = home.path().join("snapshot");

    let result = sessions(home.path(), &out);
    assert_eq!(result.status.code(), Some(0), "{result:?}");
    let text = fs::read_to_string(out.join("sessions.jsonl")).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .skip(1)
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    for line in lines {
        assert_eq!(line["logs"], json!([]), "{line}");
    }
}
