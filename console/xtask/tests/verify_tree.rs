//! The last step of scripts/verify.sh: the checkout is as it was when the run
//! began. The gate itself runs in a scratch repository whose steps are stubs,
//! and its shell suite does to the tree what the case says. The same checkout
//! shows from which branch `--changed` measures the change.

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
    // The gate and the script that names the branch its change is measured from.
    for script in ["verify.sh", "target-ref.sh"] {
        let at = format!("scripts/{script}");
        copy_exe(repo.join(&at), tree.join(&at)).unwrap();
    }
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
    // The architecture test, which runs in every mode: a script that checks
    // nothing and prints the heading the gate wants of it.
    fs::write(
        tree.join("scripts/architecture.py"),
        "print('## Architecture test')\n",
    )
    .unwrap();
    git(&tree, &["init", "-q", "-b", "main"]);
    git(&tree, &["add", "-A"]);
    git(&tree, &["commit", "-q", "-m", "base"]);
    git(&tree, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    fs::write(tree.join("notes.md"), "a person's own\n").unwrap();
    (d, tree)
}

/// The gate's status, and what it says on its two outputs.
fn run(d: &TestDir, tree: &Path, mode: &[&str]) -> (Option<i32>, String, String) {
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
    let err = String::from_utf8(out.stderr).unwrap();
    (out.status.code(), said, err)
}

/// The gate's status and its lines from the step on, without the log's name.
fn gate(d: &TestDir, tree: &Path, mode: &[&str]) -> (Option<i32>, String) {
    let (rc, said, err) = run(d, tree, mode);
    let at = said
        .lines()
        .position(|l| l.contains(STEP))
        .unwrap_or_else(|| panic!("no such step: {said}{err}"));
    let step: Vec<&str> = said
        .lines()
        .skip(at)
        .filter(|l| !l.starts_with("log: "))
        .collect();
    (rc, step.join("\n"))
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
    // Outside git the step is a skip line; the gate fails all the same, as
    // the architecture test finds no base to compare with.
    assert_eq!(
        gate(&d, &tree, &[]),
        (
            Some(1),
            format!("skip  {STEP} (git reads no checkout here)")
        )
    );
}

/// The change is all that came after the project's branch, which origin/HEAD
/// names. Each case is a commit after another, `main` on the first, and what
/// the remote's branches and origin/HEAD name then: the third commit is the work.
#[test]
fn the_change_is_measured_from_the_branch_that_origin_head_names() {
    const WORK: &str = "c.md notes.md";
    for (name, refs, head, base, changed) in [
        ("alone", &[("v2.4", "HEAD~1")][..], "v2.4", "v2.4", WORK),
        (
            "newer than main",
            &[("main", "HEAD~2"), ("v2.4", "HEAD~1")],
            "v2.4",
            "v2.4",
            WORK,
        ),
        // One that holds part of the work, or all of it, leaves nothing out.
        (
            "a newer release branch",
            &[("v2.4", "HEAD~2"), ("release/x", "HEAD~1")],
            "v2.4",
            "v2.4",
            "b.md c.md notes.md",
        ),
        (
            "main with the work in it",
            &[("main", "HEAD"), ("v2.4", "HEAD~1")],
            "v2.4",
            "v2.4",
            WORK,
        ),
        // The branch that is checked out is the project's own.
        ("work", &[("work", "HEAD~1")], "work", "work", WORK),
        // Without a branch there, and for main, it is as it was.
        (
            "no origin/HEAD",
            &[("main", "HEAD~2"), ("v2.4", "HEAD~1")],
            "",
            "main",
            "b.md c.md notes.md",
        ),
        (
            "one that is gone",
            &[("main", "HEAD~2")],
            "v2.4",
            "main",
            "b.md c.md notes.md",
        ),
        (
            "main",
            &[("main", "HEAD~2"), ("release/x", "HEAD~1")],
            "main",
            "release/x",
            WORK,
        ),
    ] {
        let (d, tree) = checkout("base", "echo \"$*\" >.git/chosen");
        git(&tree, &["checkout", "-q", "-b", "work"]);
        for file in ["b.md", "c.md"] {
            fs::write(tree.join(file), "x\n").unwrap();
            git(&tree, &["add", file]);
            git(&tree, &["commit", "-q", "-m", file]);
        }
        git(&tree, &["update-ref", "-d", "refs/remotes/origin/main"]);
        for (branch, at) in refs {
            let to = format!("refs/remotes/origin/{branch}");
            git(&tree, &["update-ref", &to, at]);
        }
        if !head.is_empty() {
            let to = format!("refs/remotes/origin/{head}");
            git(&tree, &["symbolic-ref", "refs/remotes/origin/HEAD", &to]);
        }
        let (rc, said, err) = run(&d, &tree, &["--changed"]);
        assert_eq!(rc, Some(0), "{name}: {said}{err}");
        assert!(
            said.contains(&format!(" on origin/{base}: ")),
            "{name}: {said}"
        );
        let chosen = fs::read_to_string(tree.join(".git/chosen")).unwrap();
        // The test that the stub selects stands before the paths.
        let chosen = chosen.trim_end().strip_prefix("test/a_test.sh ");
        assert_eq!(chosen, Some(changed), "{name}");
    }
}

/// A project's branch that shares no commit with the work is no reason to
/// measure from another one: everything runs, and the architecture test,
/// which has no base to compare with, fails.
#[test]
fn a_named_branch_without_a_common_commit_asks_for_the_whole_gate() {
    let (d, tree) = checkout("apart", "");
    git(&tree, &["checkout", "-q", "--orphan", "other"]);
    git(&tree, &["commit", "-q", "-m", "apart"]);
    git(&tree, &["update-ref", "refs/remotes/origin/v2.4", "HEAD"]);
    git(&tree, &["checkout", "-q", "main"]);
    let to = "refs/remotes/origin/v2.4";
    git(&tree, &["symbolic-ref", "refs/remotes/origin/HEAD", to]);
    let (rc, said, err) = run(&d, &tree, &["--changed"]);
    assert_eq!(rc, Some(1), "{said}{err}");
    let arch = "FAIL  the architecture test (scripts/architecture.py)\n      no merge base of HEAD with origin/v2.4 here";
    assert!(said.contains(arch), "{said}");
    let whole = "note  the full gate: there is no merge base with origin/v2.4\n";
    assert!(said.contains(whole), "{said}");
}

/// A green gate names the shell tests that passed, from the last such line of
/// the run: one that a test printed before it is not taken. A red one names
/// none, for its block says what failed.
#[test]
fn a_green_gate_names_the_shell_tests_that_passed() {
    let lines = "echo 'test.sh: passed: test/forged_test.sh (9)'\necho 'test.sh: passed: test/a_test.sh (3), test/b_test.sh (12)'";
    let note = "note  the shell tests that passed, with their cases: ";
    for mode in [&[][..], &["--changed"]] {
        let (d, tree) = checkout("names", lines);
        let (rc, said, err) = run(&d, &tree, mode);
        assert_eq!(rc, Some(0), "{mode:?}: {said}{err}");
        let named: Vec<&str> = said.lines().filter_map(|l| l.strip_prefix(note)).collect();
        assert_eq!(
            named,
            ["test/a_test.sh (3), test/b_test.sh (12)"],
            "{mode:?}"
        );
    }
    let (d, tree) = checkout("names-red", &format!("{lines}\nexit 1"));
    let (rc, said, err) = run(&d, &tree, &[]);
    assert_eq!(rc, Some(1), "{said}{err}");
    assert!(!said.contains(note), "{said}");
}

/// A log that cannot be written leaves no empty file where a reader looks for
/// it, and the gate says so: here the gate's own record does not read.
#[test]
fn a_log_that_cannot_be_written_is_told_and_leaves_no_empty_one() {
    let (d, tree) = checkout("no-log", "");
    let cat = "#!/bin/sh\ncase $1 in */log) exit 1 ;; esac\nexec /usr/bin/cat \"$@\"\n";
    write_exe(d.join("bin/cat"), cat).unwrap();
    let (rc, said, err) = run(&d, &tree, &[]);
    assert_eq!(rc, Some(0), "{said}{err}");
    let told = "the log could not be written, none is kept: ";
    assert!(err.contains(told), "{said}{err}");
    let left = fs::read_dir(d.join("logs")).unwrap().count();
    assert_eq!(left, 0, "{said}{err}");
}
