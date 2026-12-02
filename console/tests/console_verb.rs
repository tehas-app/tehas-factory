//! `tehas console` as a host runs it: the plain answer, the file that is
//! not there, and the home that is not there. The `--json` answer and its
//! samples stand in console/tests/json_contract.rs; the tail rules beside
//! the source in src/snapshot.rs.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tehas_core::home::Home;
use tehas_core::testdir::TestDir;

const CONSOLE: &str = env!("CARGO_BIN_EXE_console");

/// The verb through the front, as bin/tehas reaches it: the front runs it
/// with no settings and no store. Its home is TEHAS_HOME; with none given,
/// neither HOME nor TEHAS_HOME is set, as on a host with neither.
fn front(dir: &TestDir, home: Option<&Path>, words: &[&str]) -> (i32, String, String) {
    let mut c = Command::new(CONSOLE);
    c.arg("front")
        .arg(dir.path().join("libexec"))
        .args(["1000", "/bin/bash", "tehas", "console"])
        .args(words)
        .env_clear()
        .env("PATH", "/usr/bin:/bin");
    if let Some(h) = home {
        c.env("TEHAS_HOME", h);
    }
    let Output {
        status,
        stdout,
        stderr,
        ..
    } = c.output().expect("the console binary runs");
    (
        status.code().expect("an exit code"),
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

/// The last lines of the issue's console file, one per line, masked as a
/// log is, with no JSON around them. The trailing blank lines take no room.
#[test]
fn the_plain_answer_prints_the_masked_lines() {
    let d = TestDir::new("console-verb-plain");
    let home = d.path().join("tehas");
    let live = Home::new(&home).live_dir();
    fs::create_dir_all(&live).unwrap();
    fs::write(
        live.join("console-7.txt"),
        "one\nexport DB_PASSWORD=zyxwvutsrq0123456789abcdef\nthree\n\n\n",
    )
    .unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["7"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert_eq!(out, "one\nexport DB_PASSWORD=***\nthree\n");
    assert_eq!(err, "");
}

/// No file of that issue's name: the answer is 1, and the line says so.
#[test]
fn no_console_file_of_the_issue_is_one() {
    let d = TestDir::new("console-verb-missing");
    let home = d.path().join("tehas");
    fs::create_dir_all(Home::new(&home).live_dir()).unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["4"]);
    assert_eq!(rc, 1, "out: {out}");
    assert!(err.contains("no console file of issue 4"), "stderr: {err}");
}

/// Neither TEHAS_HOME nor HOME: 64, as an argument that cannot be right.
#[test]
fn no_home_is_64() {
    let d = TestDir::new("console-verb-nohome");
    let (rc, out, err) = front(&d, None, &["7"]);
    assert_eq!(rc, 64, "out: {out}");
    assert!(
        err.contains("neither TEHAS_HOME nor HOME is set"),
        "stderr: {err}"
    );
}

/// A number with a sign is no number: 64 with the usage, not 1.
#[test]
fn a_signed_number_is_a_usage_error() {
    let d = TestDir::new("console-verb-signed");
    let home = d.path().join("tehas");
    let live = Home::new(&home).live_dir();
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join("console-7.txt"), "seven\n").unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["+7"]);
    assert_eq!(rc, 64, "out: {out}");
    assert!(err.contains("usage"), "stderr: {err}");
}
