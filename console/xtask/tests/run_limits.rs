//! The time limit each file of scripts/test.sh runs under, through a whole
//! run of `xtask test` over a scratch checkout whose test files hang. The
//! `timeout` on its PATH notes the limit it was given and gives the real one
//! a 300th of it, so the base is 1 second here and no case waits minutes.

use std::fs;
use std::process::Command;
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;

const TIMEOUT: &str = r#"#!/usr/bin/env bash
# timeout -k 10 <limit> [prlimit --core=0 --] <command> <file>
echo "$3 ${*: -1}" >>"$LIMITS"
PATH=${PATH#*:}
exec timeout "$1" "$2" "$(($3 / 300))" "${@:4}"
"#;

/// The run's output and the limits its `timeout` was given, by file.
fn hung(name: &str, speed: &str, files: &[&str]) -> (String, Vec<String>) {
    let d = TestDir::new(name);
    for dir in ["bin", "tmp", "repo/test"] {
        fs::create_dir_all(d.join(dir)).unwrap();
    }
    write_exe(d.join("bin/timeout"), TIMEOUT).unwrap();
    write_exe(d.join("bin/shellcheck"), "#!/bin/sh\n").unwrap();
    fs::write(d.join("loadavg"), "0.00 0.00 0.00 1/1 1\n").unwrap();
    let repo = d.join("repo");
    for f in files {
        fs::write(repo.join(f), "echo part way\nexec sleep 60\n").unwrap();
    }
    let path = std::env::var("PATH").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["test", "--root"])
        .arg(&repo)
        .args(files)
        .env("PATH", format!("{}:{path}", d.join("bin").display()))
        .env("LIMITS", d.join("limits"))
        .env("TMPDIR", d.join("tmp"))
        .env("TEHAS_TEST_LOADAVG", d.join("loadavg"))
        .env("TEHAS_TEST_JOBS", "4")
        .env("TEHAS_TEST_SPEED", speed)
        .env_remove("TEHAS_TEST_FILE_TIMEOUT")
        .env_remove("TEHAS_TEST_CORES")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let root = format!("{}/", repo.display());
    let mut limits: Vec<String> = fs::read_to_string(d.join("limits"))
        .unwrap()
        .lines()
        .map(|l| l.replace(&root, ""))
        .collect();
    limits.sort();
    limits.dedup();
    (String::from_utf8(out.stdout).unwrap(), limits)
}

#[test]
fn a_file_that_hangs_is_stopped_at_the_limit_that_applies_to_it_and_the_line_names_it() {
    let (out, limits) = hung(
        "run-limits",
        "1",
        &[
            "test/a_test.sh",
            "test/bootstrap_plugins_test.sh",
            "test/install_first_test.sh",
            "test/install_release_test.sh",
            "test/setup_test.sh",
        ],
    );
    // 300 is the lint's too, which has no limit of its own.
    assert_eq!(
        limits,
        [
            "300 test/a_test.sh",
            "300 test/bootstrap_plugins_test.sh",
            "300 test/install_first_test.sh",
            "300 test/install_release_test.sh",
            "300 test/setup_test.sh",
            "600 test/bootstrap_plugins_test.sh",
            "600 test/install_first_test.sh",
            "600 test/install_release_test.sh",
            "600 test/setup_test.sh",
        ]
    );
    let own = "timed out after 600s (twice 300 s, a limit of its own)";
    for line in [
        "    test/a_test.sh: timed out after 300s".to_string(),
        format!("    test/bootstrap_plugins_test.sh: {own}"),
        format!("    test/install_first_test.sh: {own}"),
        format!("    test/install_release_test.sh: {own}"),
        format!("    test/setup_test.sh: {own}"),
    ] {
        assert!(out.lines().any(|l| l == line), "no {line:?} in:\n{out}");
    }
}

#[test]
fn the_speed_stretches_a_limit_of_its_own_too() {
    let (out, limits) = hung("run-limits-speed", "1.5", &["test/setup_test.sh"]);
    assert_eq!(limits, ["450 test/setup_test.sh", "900 test/setup_test.sh"]);
    let line = "    test/setup_test.sh: timed out after 900s (twice 300 s at speed 1.5, a limit of its own)";
    assert!(out.lines().any(|l| l == line), "no {line:?} in:\n{out}");
}
