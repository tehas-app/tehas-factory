//! scripts/verify.sh with its steps through `xtask cached-step`: a run after
//! one whose shell tests failed replays the workspace's tests, the
//! documentation tests and the front page's tests, and runs the laws of this
//! host again. The gate runs in a scratch repository whose tools are stubs,
//! and its cargo hands it this build of xtask.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, write_exe};

fn git(tree: &Path, args: &[&str]) {
    let done = tehas_core::testing::git()
        .arg("-C")
        .arg(tree)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .status()
        .unwrap();
    assert!(done.success(), "git {args:?}");
}

/// cargo as the gate asks it: its build of xtask is the one under test, and
/// nextest passes, the laws of the host on a run of their own.
const CARGO: &str = r#"#!/bin/sh
case "$*" in
  build*) mkdir -p "$CARGO_TARGET_DIR/debug" && cp "$XTASK" "$CARGO_TARGET_DIR/debug/xtask" ;;
  "nextest --version") echo "cargo-nextest 1.2.3 (abc 2026-01-01)" ;;
  *--version) exit 1 ;;
  "nextest run"*"-E not ("*)
    echo "nextest kept" >>"$RAN"
    echo "    Starting 3 tests across 2 binaries (2 tests skipped)"
    echo "        PASS [   0.010s] crate-a tests::one"
    echo "     Summary [   0.020s] 3 tests run: 3 passed, 2 skipped" ;;
  "nextest run"*"-E (package(tehas-operator)"*)
    echo "nextest laws" >>"$RAN"
    echo "    Starting 1 test across 1 binary (4 tests skipped)"
    echo "        PASS [   0.010s] tehas-operator::gate_real_laws law"
    echo "     Summary [   0.010s] 1 test run: 1 passed, 4 skipped" ;;
  "nextest run"*)
    echo "nextest whole" >>"$RAN"
    echo "    Starting 4 tests across 2 binaries (1 test skipped)"
    echo "     Summary [   0.020s] 4 tests run: 4 passed, 1 skipped" ;;
  test*--doc*)
    echo "doc" >>"$RAN"
    echo "test result: ok. 1 passed; 0 failed; 0 ignored" ;;
esac
"#;

fn checkout() -> (TestDir, PathBuf) {
    let d = TestDir::new("verify-kept");
    let tree = d.join("tree");
    for dir in [
        "tree/scripts",
        "tree/host",
        "tree/test",
        "bin",
        "home",
        "tmp",
    ] {
        fs::create_dir_all(d.join(dir)).unwrap();
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for script in ["verify.sh", "target-ref.sh"] {
        let at = format!("scripts/{script}");
        copy_exe(repo.join(&at), tree.join(&at)).unwrap();
    }
    for (script, body) in [
        ("check-generic", ""),
        ("check-bash-lines", ""),
        ("check-test-lines", ""),
        ("select-tests", "echo cargo"),
        ("test", "[ ! -e \"$D/on.shell\" ]"),
    ] {
        let at = tree.join(format!("scripts/{script}.sh"));
        write_exe(at, format!("#!/usr/bin/env bash\n{body}\n")).unwrap();
    }
    write_exe(d.join("bin/cargo"), CARGO).unwrap();
    let node = "#!/bin/sh\n[ \"$1\" != --test ] || echo node >>\"$RAN\"\n";
    write_exe(d.join("bin/node"), node).unwrap();
    fs::write(tree.join("host/versions.env"), "NEXTEST_VERSION=1.2.3\n").unwrap();
    fs::write(tree.join("test/page_test.mjs"), "\n").unwrap();
    fs::write(
        tree.join("scripts/architecture.py"),
        "print('## Architecture test')\n",
    )
    .unwrap();
    git(&tree, &["init", "-q", "-b", "main"]);
    git(&tree, &["add", "-A"]);
    git(&tree, &["commit", "-q", "-m", "base"]);
    git(&tree, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    (d, tree)
}

fn gate(d: &TestDir, tree: &Path, fresh: Option<&str>) -> (Option<i32>, String) {
    let path = std::env::var("PATH").unwrap();
    let mut c = Command::new("bash");
    c.arg("scripts/verify.sh")
        .current_dir(tree)
        .env_clear()
        .envs([tehas_core::testing::NO_SYSTEM])
        .env("PATH", format!("{}:{path}", d.join("bin").display()))
        .env("HOME", d.join("home"))
        .env("TMPDIR", d.join("tmp"))
        .env("CARGO_TARGET_DIR", d.join("built"))
        .env("GIT_CEILING_DIRECTORIES", d.path())
        .env("TEHAS_VERIFY_LOGS", d.join("logs"))
        .env("TEHAS_VERIFY_MEMORY", "")
        .env("XTASK", env!("CARGO_BIN_EXE_xtask"))
        .env("RAN", d.join("ran"))
        .env("D", d.path());
    if let Some(f) = fresh {
        c.env("TEHAS_VERIFY_FRESH", f);
    }
    let out = c.output().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    (out.status.code(), format!("{said}{err}"))
}

fn ran(d: &TestDir) -> String {
    let text = fs::read_to_string(d.join("ran")).unwrap_or_default();
    fs::remove_file(d.join("ran")).unwrap_or_default();
    text
}

fn line<'a>(said: &'a str, start: &str) -> &'a str {
    said.lines()
        .find(|l| l.starts_with(start))
        .unwrap_or_else(|| panic!("no line {start}: {said}"))
}

#[test]
fn a_run_after_a_failed_shell_step_replays_the_steps_that_passed() {
    let (d, tree) = checkout();
    fs::write(d.join("on.shell"), "").unwrap();
    let (rc, said) = gate(&d, &tree, None);
    assert_eq!(rc, Some(1), "{said}");
    let tests = "ok    the workspace's tests (4 passed, 1 ignored, 2 test binaries)";
    assert_eq!(line(&said, "ok    the workspace's tests"), tests);
    assert_eq!(ran(&d), "nextest kept\nnextest laws\ndoc\nnode\n");

    fs::remove_file(d.join("on.shell")).unwrap();
    let (rc, said) = gate(&d, &tree, None);
    assert_eq!(rc, Some(0), "{said}");
    let marked = |start: &str| {
        let l = line(&said, start);
        assert!(
            l.contains(" (kept: passed at ") && l.ends_with(" on the same inputs)"),
            "{l}"
        );
        l.to_string()
    };
    assert!(marked("ok    the workspace's tests").starts_with(tests));
    marked("ok    the documentation tests");
    marked("ok    the front page's tests");
    assert_eq!(
        ran(&d),
        "nextest laws\n",
        "the laws of the host run every time"
    );
}

#[test]
fn fresh_runs_the_workspace_tests_whole_and_keeps_nothing() {
    let (d, tree) = checkout();
    for _ in 0..2 {
        let (rc, said) = gate(&d, &tree, Some("1"));
        assert_eq!(rc, Some(0), "{said}");
        assert!(!said.contains("kept: "), "{said}");
        let tests = "ok    the workspace's tests (4 passed, 1 ignored, 2 test binaries)";
        assert_eq!(line(&said, "ok    the workspace's tests"), tests);
        assert_eq!(ran(&d), "nextest whole\ndoc\nnode\n");
    }
    assert!(!tree.join(".git/tehas-verify/steps").exists());
}
