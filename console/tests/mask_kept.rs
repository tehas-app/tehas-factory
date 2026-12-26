//! `console --mask` over the files the factory keeps under a home. The
//! program reads them itself, so each case is a run of its own with a home of
//! its own. Every value here is made up.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tehas_core::testdir::TestDir;

const SECRET: &str = "9f3a6c1e5b7d2048a1c4e6f8093b5d7f2a4c6e80";
const COMMIT: &str = "4be19d70c3a8f2561e0d97b48c35fa2067d1e98b";

fn masked(home: Option<&Path>, input: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_console"));
    command.arg("--mask").env_clear();
    if let Some(home) = home {
        command.env("HOME", home);
    }
    let mut console = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = console.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    console.wait_with_output().unwrap()
}

/// What the run wrote, which ended 0 and complained of nothing.
fn text(run: Output) -> String {
    assert_eq!(run.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&run.stderr), "");
    String::from_utf8(run.stdout).unwrap()
}

fn home_with(name: &str, value: &str) -> TestDir {
    let home = TestDir::new("mask-kept");
    let dir = home.join(".config/tehas");
    fs::create_dir_all(&dir).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join(name))
        .unwrap()
        .write_all(value.as_bytes())
        .unwrap();
    home
}

#[test]
fn the_mask_alone_hides_the_client_secret_under_either_name() {
    for name in ["adapter-app.client-secret", "github-app.client-secret"] {
        let home = home_with(name, &format!("{SECRET}\n"));
        let input = format!("the answer: {SECRET}\n{{\"v\":\"{SECRET}\"}}\nat {COMMIT}\n");
        assert_eq!(
            text(masked(Some(&home), &input)),
            format!("the answer: ***\n{{\"v\":\"***\"}}\nat {COMMIT}\n"),
            "{name}"
        );
    }
}

#[test]
fn the_mask_alone_hides_a_token_of_the_credential_file_it_was_not_started_with() {
    let home = home_with("env", "export TEHAS_MODEL_KEY_MAIN='Hq7vNc3Xs9Jd2Wr5'\n");
    assert_eq!(
        text(masked(Some(&home), "got Hq7vNc3Xs9Jd2Wr5\n")),
        "got ***\n"
    );
}

#[test]
fn without_a_home_the_mask_alone_still_works_and_reads_no_file() {
    let input = format!("GH_TOKEN=abc {SECRET}\n");
    let want = format!("GH_TOKEN=*** {SECRET}\n");
    assert_eq!(text(masked(None, &input)), want);
    assert_eq!(text(masked(Some(Path::new("")), &input)), want);
}

#[test]
fn a_file_the_mask_does_not_read_is_never_spoken_of() {
    let home = home_with("elsewhere", SECRET);
    let dir = home.join(".config/tehas");
    symlink(dir.join("elsewhere"), dir.join("adapter-app.client-secret")).unwrap();
    fs::write(dir.join("env"), b"A_TOKEN=Hq7vNc3Xs9Jd2Wr5\xff").unwrap();
    assert_eq!(
        text(masked(Some(&home), "GH_TOKEN=abc plain\n")),
        "GH_TOKEN=*** plain\n"
    );
}

#[test]
fn how_many_secrets_are_left_out_is_said_once_and_never_which() {
    let words: Vec<String> = (0..66).map(|n| format!("Hq7vNc3Xs9Jd2W{n:02}")).collect();
    let home = home_with("env", &format!("TEHAS_MCP_KEYS='{}'\n", words.join(" ")));
    let run = masked(Some(&home), &format!("{}\nand on\n", words[0]));
    assert_eq!(run.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "***\nand on\n");
    let said = String::from_utf8_lossy(&run.stderr);
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(said.contains(" leaves out 2 secrets "), "{said}");
    assert!(!said.contains("Hq7v"), "{said}");
}
