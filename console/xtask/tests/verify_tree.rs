//! The last step of scripts/verify.sh: the checkout is as it was when the run
//! began. The gate itself runs in a scratch repository whose steps are stubs,
//! and its shell suite does to the tree what the case says.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, write_exe};

const STEP: &str = "the checkout is as it was when the run began";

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

/// A checkout of one tracked file `a.txt` and an untracked `notes.md`, whose
/// shell suite runs `suite` in it.
fn checkout(name: &str, suite: &str) -> (TestDir, PathBuf) {
    let d = TestDir::new(&format!("verify-tree-{name}"));
    let tree = d.join("tree");
    for dir in ["tree/scripts", "bin", "home", "tmp"] {
        fs::create_dir_all(d.join(dir)).unwrap();
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    copy_exe(
        repo.join("scripts/verify.sh"),
        tree.join("scripts/verify.sh"),
    )
    .unwrap();
    for (script, body) in [
        ("check-generic", ""),
        ("check-bash-lines", ""),
        ("check-test-lines", ""),
        ("select-tests", "echo 'test test/a_test.sh'"),
        ("test", suite),
    ] {
        let at = tree.join(format!("scripts/{script}.sh"));
        write_exe(at, format!("#!/usr/bin/env bash\n{body}\n:\n")).unwrap();
    }
    write_exe(
        d.join("bin/cargo"),
        "#!/bin/sh\n[ \"$1\" != test ] || echo 'test result: ok. 1 passed; 0 failed; 0 ignored'\n",
    )
    .unwrap();
    write_exe(d.join("bin/node"), "#!/bin/sh\n").unwrap();
    fs::write(tree.join("a.txt"), "one\n").unwrap();
    git(&tree, &["init", "-q", "-b", "main"]);
    git(&tree, &["add", "-A"]);
    git(&tree, &["commit", "-q", "-m", "base"]);
    git(&tree, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    fs::write(tree.join("notes.md"), "a person's own\n").unwrap();
    (d, tree)
}

/// The gate's status and its lines from the step on, without the log's name.
fn gate(d: &TestDir, tree: &Path, mode: &[&str]) -> (Option<i32>, String) {
    let path = std::env::var("PATH").unwrap();
    let out = Command::new("bash")
        .arg("scripts/verify.sh")
        .args(mode)
        .current_dir(tree)
        .env_clear()
        .envs([tehas_core::testing::NO_SYSTEM])
        .env("PATH", format!("{}:{path}", d.join("bin").display()))
        .env("HOME", d.join("home"))
        .env("TMPDIR", d.join("tmp"))
        .env("CARGO_TARGET_DIR", d.join("built"))
        .env("GIT_CEILING_DIRECTORIES", d.path())
        .env("TEHAS_VERIFY_FRESH", "1")
        .env("TEHAS_VERIFY_LOGS", d.join("logs"))
        .env("TEHAS_VERIFY_MEMORY", "")
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let at = said
        .lines()
        .position(|l| l.contains(STEP))
        .unwrap_or_else(|| panic!("no such step: {said}{err}"));
    let step: Vec<&str> = said
        .lines()
        .skip(at)
        .filter(|l| !l.starts_with("log: "))
        .collect();
    (out.status.code(), step.join("\n"))
}

/// Both the whole gate and that of a change: a file that a step left is named,
/// and one that stood there before the run is not.
#[test]
fn a_file_that_a_step_leaves_in_the_checkout_fails_the_gate_and_is_named() {
    let left = "console/ops/target/tmp/rehearsal/minisign";
    let suite = format!("mkdir -p \"$(dirname {left})\" && touch {left}");
    for mode in [&[][..], &["--changed"]] {
        let (d, tree) = checkout("left", &suite);
        assert_eq!(
            gate(&d, &tree, mode),
            (
                Some(1),
                format!("FAIL  {STEP}\n      new   ?? {left}\n      git sees other changed or untracked files than when this run began. A step or somebody else may have done it: this does not say who.")
            ),
            "{mode:?}"
        );
        // It stands there when the next run begins, which it is no news to.
        let again = gate(&d, &tree, mode);
        assert_eq!(again, (Some(0), format!("ok    {STEP}")), "{mode:?}");
    }
}

#[test]
fn a_changed_file_is_named_and_so_is_one_that_is_gone() {
    let (d, tree) = checkout("gone", "echo two >>a.txt; rm -f notes.md");
    let (rc, said) = gate(&d, &tree, &[]);
    assert_eq!(rc, Some(1), "{said}");
    let named: Vec<&str> = said.lines().skip(1).take(2).collect();
    assert_eq!(named, ["      new    M a.txt", "      gone  ?? notes.md"]);
}

/// A gate whose git cannot read the checkout at `tree` when it begins is red
/// with git's own words, `why` among them.
#[track_caller]
fn unread(d: &TestDir, tree: &Path, why: &str) {
    let (rc, said) = gate(d, tree, &[]);
    assert_eq!(rc, Some(1), "{said}");
    assert!(said.starts_with(&format!("FAIL  {STEP}\n")), "{said}");
    assert!(said.contains(&format!("\n      fatal: {why}")), "{said}");
}

#[test]
fn a_checkout_with_a_broken_index_at_the_start_fails_the_gate() {
    let (d, tree) = checkout("broken", "");
    fs::write(tree.join(".git/index"), "no index of git's\n").unwrap();
    unread(&d, &tree, ".git/index: index file smaller than expected");
}

#[test]
fn a_worktree_whose_repository_is_gone_at_the_start_fails_the_gate() {
    let (d, tree) = checkout("worktree", "");
    fs::remove_dir_all(tree.join(".git")).unwrap();
    fs::write(tree.join(".git"), "gitdir: ../gone\n").unwrap();
    unread(&d, &tree, "not a git repository");
}

#[test]
fn a_broken_checkout_that_begins_above_the_gate_s_folder_fails_the_gate() {
    let (d, tree) = checkout("above", "");
    let below = tree.join("part");
    fs::create_dir(&below).unwrap();
    fs::rename(tree.join("scripts"), below.join("scripts")).unwrap();
    fs::write(tree.join(".git/index"), "no index of git's\n").unwrap();
    unread(&d, &below, ".git/index: index file smaller than expected");
}

#[test]
fn a_run_that_leaves_the_checkout_alone_passes_and_none_is_compared_outside_git() {
    let (d, tree) = checkout("alone", "");
    assert_eq!(gate(&d, &tree, &[]), (Some(0), format!("ok    {STEP}")));
    fs::remove_dir_all(tree.join(".git")).unwrap();
    assert_eq!(
        gate(&d, &tree, &[]),
        (
            Some(0),
            format!("skip  {STEP} (git reads no checkout here)")
        )
    );
}
