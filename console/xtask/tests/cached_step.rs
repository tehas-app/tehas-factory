//! `xtask cached-step` as the gate calls it: the built program, in scratch
//! repositories. What makes a run a hit, what makes it a miss, and what is
//! never kept.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};
use tehas_core::testdir::TestDir;
use tehas_core::testing::git;

const KEPT: &str = "kept: passed at ";

struct Repo {
    dir: TestDir,
}

impl Repo {
    fn new() -> Repo {
        let dir = TestDir::new("xtask-cached-step");
        fs::create_dir_all(dir.join("repo/src")).unwrap();
        let r = Repo { dir };
        r.write("src/a.txt", "one\n");
        r.write("notes.md", "notes\n");
        r.git(&["init", "-q", "-b", "main"]);
        r.git(&["add", "-A"]);
        r.git(&["commit", "-q", "-m", "base"]);
        r
    }

    fn root(&self) -> PathBuf {
        self.dir.join("repo")
    }

    fn git(&self, args: &[&str]) -> String {
        let out = git()
            .arg("-C")
            .arg(self.root())
            .args(args)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn write(&self, path: &str, text: &str) {
        let p = self.root().join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// The file the test's commands count their runs in, outside the checkout.
    fn count(&self) -> PathBuf {
        self.dir.join("count")
    }

    fn runs(&self) -> usize {
        fs::read_to_string(self.count()).map_or(0, |t| t.lines().count())
    }

    fn pool(&self) -> PathBuf {
        self.root().join(".git/tehas-verify/steps")
    }

    /// cached-step in the checkout at `at`, with `words` before `--` and `sh
    /// -c <script>` after it, the settings in `env` set for it.
    fn step_in(&self, at: &Path, words: &[&str], script: &str, env: &[(&str, &str)]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_xtask"));
        c.arg("cached-step")
            .args(words)
            .args(["--", "sh", "-c", script])
            .current_dir(at)
            .env_remove("TEHAS_VERIFY_FRESH")
            .env("COUNT", self.count());
        for (k, v) in env {
            c.env(k, v);
        }
        c.output().unwrap()
    }

    fn step(&self, words: &[&str], script: &str, env: &[(&str, &str)]) -> Output {
        self.step_in(&self.root(), words, script, env)
    }

    /// The plain step of most cases: name s, the inputs under src/.
    fn plain(&self) -> Output {
        self.step(
            &["--name", "s", "--inputs", "src/"],
            "echo ran; echo x >>\"$COUNT\"",
            &[],
        )
    }
}

fn said(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn kept(o: &Output) -> bool {
    said(o).starts_with(KEPT)
}

#[test]
fn a_pass_is_kept_and_replayed_on_the_same_inputs() {
    let r = Repo::new();
    let first = r.plain();
    assert_eq!(
        (first.status.code(), said(&first).as_str()),
        (Some(0), "ran\n")
    );
    let second = r.plain();
    assert_eq!(second.status.code(), Some(0));
    let text = said(&second);
    let (head, rest) = text.split_once('\n').unwrap();
    assert!(
        head.starts_with(KEPT) && head.ends_with(" on the same inputs"),
        "{text}"
    );
    assert_eq!(rest, "ran\n");
    assert_eq!(r.runs(), 1);
}

#[test]
fn a_change_to_an_input_is_a_miss_and_elsewhere_is_not() {
    let r = Repo::new();
    r.plain();
    r.write("notes.md", "other notes\n");
    r.write("elsewhere.txt", "new\n");
    assert!(kept(&r.plain()));
    r.write("src/a.txt", "two\n");
    assert!(!kept(&r.plain()), "a changed file");
    assert!(kept(&r.plain()));
    r.write("src/b.txt", "untracked\n");
    assert!(!kept(&r.plain()), "an untracked file");
    fs::set_permissions(
        r.root().join("src/b.txt"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert!(!kept(&r.plain()), "a file's mode");
    r.git(&["add", "-A"]);
    r.git(&["commit", "-q", "-m", "two"]);
    assert!(kept(&r.plain()), "the same files, committed");
    assert_eq!(r.runs(), 4);
}

#[test]
fn a_change_to_the_command_a_tool_or_a_setting_is_a_miss() {
    let r = Repo::new();
    let tool = r.dir.join("tool");
    let version = |v: &str| {
        fs::write(&tool, format!("#!/bin/sh\necho 'tool {v}'\n")).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    };
    version("1.0");
    let t = tool.to_string_lossy().into_owned();
    let words = [
        "--name", "s", "--inputs", "src/", "--tool", &t, "--env", "X",
    ];
    let body = "echo x >>\"$COUNT\"";
    let run = |script: &str, env: &[(&str, &str)]| kept(&r.step(&words, script, env));
    assert!(!run(body, &[("X", "1")]));
    assert!(run(body, &[("X", "1")]));
    assert!(!run(body, &[("X", "2")]), "another value");
    assert!(!run(body, &[]), "unset");
    assert!(
        !run(&format!("{body}; true"), &[("X", "1")]),
        "another command"
    );
    version("1.1");
    assert!(!run(body, &[("X", "1")]), "another version");
    assert!(run(body, &[("X", "1")]));
    let other = [
        "--name", "t", "--inputs", "src/", "--tool", &t, "--env", "X",
    ];
    assert!(!kept(&r.step(&other, body, &[("X", "1")])), "another name");
    assert_eq!(r.runs(), 6);
}

#[test]
fn a_failure_is_never_kept() {
    let r = Repo::new();
    let words = ["--name", "s", "--inputs", "src/"];
    for _ in 0..2 {
        let o = r.step(&words, "echo x >>\"$COUNT\"; echo bad; exit 3", &[]);
        assert_eq!((o.status.code(), said(&o).as_str()), (Some(3), "bad\n"));
    }
    assert_eq!(r.runs(), 2);
    assert!(!r.pool().exists() || fs::read_dir(r.pool()).unwrap().next().is_none());
}

#[test]
fn a_pass_that_says_skipped_is_never_kept() {
    let r = Repo::new();
    let words = ["--name", "s", "--inputs", "src/"];
    let script = "echo x >>\"$COUNT\"; echo '    SKIPPED a_law: no manager here'";
    assert!(!kept(&r.step(&words, script, &[])));
    assert!(!kept(&r.step(&words, script, &[])));
    assert_eq!(r.runs(), 2);
}

#[test]
fn a_pass_whose_inputs_changed_during_the_run_is_not_kept() {
    let r = Repo::new();
    let words = ["--name", "s", "--inputs", "src/"];
    let script = "echo x >>\"$COUNT\"; echo made >src/made.txt";
    assert!(!kept(&r.step(&words, script, &[])));
    fs::remove_file(r.root().join("src/made.txt")).unwrap();
    assert!(!kept(&r.step(&words, script, &[])));
    assert_eq!(r.runs(), 2);
}

#[test]
fn fresh_neither_reads_nor_keeps_and_tree_does_both() {
    let r = Repo::new();
    let words = ["--name", "s", "--inputs", "src/"];
    let script = "echo \"$TEHAS_VERIFY_FRESH\" >>\"$COUNT\"";
    assert!(!kept(&r.step(
        &words,
        script,
        &[("TEHAS_VERIFY_FRESH", "1")]
    )));
    assert!(!kept(&r.step(
        &words,
        script,
        &[("TEHAS_VERIFY_FRESH", "tree")]
    )));
    assert!(kept(&r.step(&words, script, &[])));
    assert!(!kept(&r.step(
        &words,
        script,
        &[("TEHAS_VERIFY_FRESH", "1")]
    )));
    assert_eq!(r.runs(), 3);
    // What the command ran with: a gate inside it keeps nothing.
    let seen = fs::read_to_string(r.count()).unwrap();
    assert_eq!(seen, "1\n1\n1\n");
}

#[test]
fn an_entry_older_than_seven_days_goes() {
    let r = Repo::new();
    r.plain();
    let old: Vec<PathBuf> = fs::read_dir(r.pool())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(old.len(), 1);
    let eight_days = SystemTime::now() - Duration::from_secs(8 * 86400);
    let f = fs::File::options().write(true).open(&old[0]).unwrap();
    f.set_modified(eight_days).unwrap();
    drop(f);
    r.step(&["--name", "other", "--inputs", "src/"], "true", &[]);
    assert!(!old[0].exists());
    assert_eq!(fs::read_dir(r.pool()).unwrap().count(), 1);
}

#[test]
fn the_worktrees_of_one_clone_share_the_pool() {
    let r = Repo::new();
    let wt = r.dir.join("wt");
    r.git(&["worktree", "add", "-q", "--detach", wt.to_str().unwrap()]);
    let words = ["--name", "s", "--inputs", "src/"];
    let script = |at: &Path| format!("echo x >>\"$COUNT\"; echo {}/src", at.display());
    assert!(!kept(&r.step(&words, &script(&r.root()), &[])));
    assert!(kept(&r.step_in(&wt, &words, &script(&wt), &[])));
    assert_eq!(r.runs(), 1);
}

#[test]
fn a_heavy_shell_test_is_never_kept() {
    let r = Repo::new();
    r.write("test/install_x_test.sh", "echo\n");
    r.write("test/plain_test.sh", "echo\n");
    for (name, kept_twice) in [
        ("test/install_x_test.sh", false),
        ("test/plain_test.sh", true),
    ] {
        let words = ["--name", name];
        r.step(&words, "true", &[]);
        assert_eq!(kept(&r.step(&words, "true", &[])), kept_twice, "{name}");
    }
}

#[test]
fn a_shell_test_keeps_its_pass_when_only_another_test_file_changed() {
    let r = Repo::new();
    r.write("test/one_test.sh", "echo one\n");
    r.write("test/two_test.sh", "echo two\n");
    let one = ["--name", "test/one_test.sh"];
    r.step(&one, "true", &[]);
    r.write("test/two_test.sh", "echo two again\n");
    assert!(kept(&r.step(&one, "true", &[])));
    r.write("test/lib.sh", "helpers\n");
    assert!(!kept(&r.step(&one, "true", &[])), "a helper");
    r.step(&one, "true", &[]);
    r.write("src/a.txt", "anything else\n");
    assert!(!kept(&r.step(&one, "true", &[])), "any other file");
}

#[test]
fn a_step_with_no_inputs_is_refused() {
    let r = Repo::new();
    let o = r.step(&["--name", "unknown"], "echo x >>\"$COUNT\"", &[]);
    assert_eq!(o.status.code(), Some(64));
    assert_eq!(r.runs(), 0);
}
