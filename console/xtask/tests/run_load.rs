//! What holds the next file of scripts/test.sh back: the load average against
//! the CPUs of the whole machine, and never against the share of them a
//! container may use, which only sizes the pool. Whole runs of `xtask test`
//! over a scratch checkout, with the run's share, the machine's CPUs and the
//! load all planted, so no case reads this host.

use std::fs;
use std::process::Command;
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;

/// A run whose own share is eight CPUs, over three files that note when they
/// start and end: its output and those notes. `online` is the kernel's list of
/// the machine's CPUs, or none to read. With `together` a file ends once two
/// have started, and fails after 20 seconds.
fn run(
    name: &str,
    online: Option<&str>,
    load: &str,
    jobs: Option<&str>,
    together: bool,
) -> (String, Vec<String>) {
    let d = TestDir::new(name);
    for dir in ["bin", "tmp", "repo/test"] {
        fs::create_dir_all(d.join(dir)).unwrap();
    }
    write_exe(d.join("bin/nproc"), "#!/bin/sh\necho 8\n").unwrap();
    write_exe(d.join("bin/shellcheck"), "#!/bin/sh\n").unwrap();
    fs::write(d.join("loadavg"), format!("{load} 0.00 0.00 1/100 1\n")).unwrap();
    if let Some(online) = online {
        fs::write(d.join("online"), format!("{online}\n")).unwrap();
    }
    let hold = if together {
        "until [ \"$(grep -c ^start \"$ORDER\")\" -ge 2 ]; do [ $SECONDS -lt 20 ] || exit 1; sleep 0.1; done"
    } else {
        "sleep 0.3"
    };
    let repo = d.join("repo");
    for n in ["a", "b", "c"] {
        let file = format!(
            "#!/usr/bin/env bash\necho start >>\"$ORDER\"\n{hold}\necho end >>\"$ORDER\"\necho \"{n}: 1 cases, 0 failed\"\n"
        );
        fs::write(repo.join(format!("test/{n}_test.sh")), file).unwrap();
    }
    let path = std::env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .args(["test", "--root"])
        .arg(&repo)
        .args(["test/a_test.sh", "test/b_test.sh", "test/c_test.sh"])
        .env("PATH", format!("{}:{path}", d.join("bin").display()))
        .env("ORDER", d.join("order"))
        .env("TMPDIR", d.join("tmp"))
        .env("TEHAS_TEST_LOADAVG", d.join("loadavg"))
        .env("TEHAS_TEST_CPUS_ONLINE", d.join("online"))
        .env("TEHAS_TEST_MEMORY_MAX", d.join("no-ceiling"))
        .env("TEHAS_TEST_SPEED", "1")
        .env_remove("TEHAS_TEST_JOBS")
        .env_remove("TEHAS_TEST_FILE_TIMEOUT")
        .env_remove("TEHAS_TEST_CORES");
    if let Some(jobs) = jobs {
        command.env("TEHAS_TEST_JOBS", jobs);
    }
    let out = command.output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let order = fs::read_to_string(d.join("order")).unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        order.lines().map(str::to_string).collect(),
    )
}

#[test]
fn a_run_names_each_file_that_passed_on_one_line_with_its_cases() {
    let (said, _) = run("load-passed", Some("0-15"), "0.00", Some("3"), false);
    let line = "test.sh: passed: test/a_test.sh (1), test/b_test.sh (1), test/c_test.sh (1)";
    assert_eq!(said.lines().filter(|l| *l == line).count(), 1, "{said}");
}

const ONE_BY_ONE: [&str; 6] = ["start", "end", "start", "end", "start", "end"];

#[test]
fn a_load_at_the_runs_own_share_of_a_larger_machine_starts_the_files_together() {
    let (_, order) = run("load-share", Some("0-15"), "8.00", Some("3"), true);
    assert_eq!(order[..2], ["start", "start"]);
}

#[test]
fn a_load_at_the_cpus_of_the_larger_machine_holds_the_next_file_back() {
    let (_, order) = run("load-machine", Some("0-15"), "16.00", Some("3"), false);
    assert_eq!(order, ONE_BY_ONE);
}

#[test]
fn without_the_machines_list_the_runs_own_share_is_the_threshold() {
    let (_, order) = run("load-no-list", None, "8.00", Some("3"), false);
    assert_eq!(order, ONE_BY_ONE);
}

#[test]
fn a_larger_machine_leaves_the_pool_at_the_runs_own_share() {
    let (out, _) = run("load-pool", Some("0-127"), "0.00", None, false);
    assert!(out.contains(" 8 at a time"), "{out}");
}
