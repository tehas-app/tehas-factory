//! `tehas version` as bin/tehas runs it, on a home with no settings and no
//! state store.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tehas_core::testdir::TestDir;
use tehas_core::testing::GIT_BIN;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn tehas(home: Option<&Path>, words: &[&str]) -> Output {
    command(home, words).output().unwrap()
}

fn command(home: Option<&Path>, words: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_console"));
    c.args(["front", "/nowhere/libexec", "1000", "/bin/bash", "tehas"])
        .args(words)
        .env_clear()
        .env("PATH", "/usr/bin:/bin");
    if let Some(home) = home {
        c.env("TEHAS_HOME", home);
    }
    c
}

/// The one line of both names of the command, which end 0 and say nothing on
/// standard error.
fn says(home: &Path) -> String {
    let [a, b] = ["version", "--version"].map(|word| {
        let o = tehas(Some(home), &[word]);
        assert_eq!((o.status.code(), &o.stderr[..]), (Some(0), &b""[..]));
        String::from_utf8(o.stdout).unwrap()
    });
    assert_eq!(a, b);
    assert_eq!(a.matches('\n').count(), 1, "{a}");
    a.trim_end().to_string()
}

/// A home with a clean checkout on `main` that was installed from.
fn checkout_home(name: &str) -> (TestDir, PathBuf) {
    let home = TestDir::new(name);
    let co = home.join("platform");
    repository(&co, "main");
    let commit = git(&co, &["rev-parse", "--short=7", "HEAD"]);
    put(&home, "docs/version.txt", &format!("v2.3.0+{commit}\n"));
    (home, co)
}

fn repository(dir: &Path, branch: &str) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", branch]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", branch]);
}

fn put(home: &Path, file: &str, text: &str) {
    let file = home.join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(GIT_BIN)
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

#[test]
fn a_release_says_its_tag_and_its_commit_or_that_one_is_not_known() {
    let home = TestDir::new("version-release");
    assert_eq!(
        says(&home),
        "tehas release not known (commit not known)",
        "nothing installed"
    );
    put(&home, "docs/version.txt", "v2.3.0-alpha.3\n");
    put(&home, "versions/a/VERSION", "v2.3.0-alpha.3\n");
    put(&home, "versions/a/COMMIT", &format!("{SHA}\n"));
    let unknown = "tehas v2.3.0-alpha.3 (commit not known)";
    assert_eq!(says(&home), unknown, "no current");
    std::os::unix::fs::symlink("versions/a", home.join("current")).unwrap();
    assert_eq!(says(&home), "tehas v2.3.0-alpha.3 (0123456)");
    put(&home, "versions/a/VERSION", "v2.3.0-alpha.4\n");
    assert_eq!(says(&home), unknown, "current is another version");
    put(&home, "versions/a/VERSION", "v2.3.0-alpha.3\n");
    fs::remove_file(home.join("versions/a/COMMIT")).unwrap();
    assert_eq!(says(&home), unknown, "no COMMIT");
}

/// The tree as host/release/install leaves it: `current` at the version, which
/// holds VERSION and COMMIT, and no docs/version.txt.
#[test]
fn a_release_installed_and_not_set_up_says_so_from_its_own_files() {
    let home = TestDir::new("version-installed");
    put(&home, "versions/v2.3.0-alpha.3/bin/tehas", "");
    std::os::unix::fs::symlink("versions/v2.3.0-alpha.3", home.join("current")).unwrap();
    assert_eq!(
        says(&home),
        "tehas release not known (commit not known)",
        "neither file"
    );
    put(&home, "current/VERSION", "v2.3.0-alpha.3\n");
    assert_eq!(
        says(&home),
        "tehas v2.3.0-alpha.3 (commit not known), tehas setup has not run yet"
    );
    put(&home, "current/COMMIT", &format!("{SHA}\n"));
    assert_eq!(
        says(&home),
        "tehas v2.3.0-alpha.3 (0123456), tehas setup has not run yet"
    );
    put(&home, "docs/version.txt", "v2.3.0-alpha.3\n");
    assert_eq!(says(&home), "tehas v2.3.0-alpha.3 (0123456)", "set up");
}

#[test]
fn a_checkout_says_its_branch_or_tag_its_commit_and_its_changes() {
    let home = TestDir::new("version-checkout");
    let co = home.join("platform");
    fs::create_dir_all(&co).unwrap();
    git(&co, &["init", "-q", "-b", "main"]);
    git(&co, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&co, &["tag", "v2.3.0"]);
    let first = git(&co, &["rev-parse", "--short=7", "HEAD"]);
    put(&home, "docs/version.txt", &format!("{first}\n"));
    assert_eq!(
        says(&home),
        format!("tehas release not known ({first}), from a checkout on branch main with no changes of its own")
    );
    put(&home, "docs/version.txt", &format!("v2.3.0+{first}\n"));
    git(&co, &["checkout", "-q", "--detach"]);
    put(&co, "new", "");
    let tehas = format!("tehas v2.3.0 ({first}), from a checkout");
    assert_eq!(
        says(&home),
        format!("{tehas} on tag v2.3.0 with changes of its own")
    );
    git(&co, &["add", "new"]);
    git(&co, &["commit", "-q", "-m", "two"]);
    let second = git(&co, &["rev-parse", "--short=7", "HEAD"]);
    assert_eq!(
        says(&home),
        format!("{tehas} now at {second} on no branch or tag with no changes of its own")
    );
    fs::remove_dir_all(&co).unwrap();
    assert_eq!(says(&home), format!("{tehas} whose state is not known"));
}

#[test]
fn an_argument_is_64_and_no_home_is_1() {
    let home = TestDir::new("version-words");
    for words in [["version", "now"], ["--version", "x"]] {
        let o = tehas(Some(&home), &words);
        assert_eq!((o.status.code(), &o.stdout[..]), (Some(64), &b""[..]));
    }
    assert_eq!(tehas(None, &["version"]).status.code(), Some(1));
}

#[test]
fn a_new_file_is_a_change_where_the_git_config_hides_new_files() {
    let (home, co) = checkout_home("version-hidden");
    git(&co, &["config", "status.showUntrackedFiles", "no"]);
    put(&co, "new", "");
    let said = says(&home);
    assert!(said.ends_with(" with changes of its own"), "{said}");
}

#[test]
fn the_monitor_the_checkouts_config_names_is_not_run() {
    let (home, co) = checkout_home("version-monitor");
    let (monitor, ran) = (home.join("monitor"), home.join("ran"));
    let text = format!("#!/bin/sh\n: >'{}'\n", ran.display());
    put(&home, "monitor", &text);
    fs::set_permissions(&monitor, fs::Permissions::from_mode(0o755)).unwrap();
    git(
        &co,
        &["config", "core.fsmonitor", monitor.to_str().unwrap()],
    );
    let said = says(&home);
    assert!(said.ends_with(" with no changes of its own"), "{said}");
    assert!(!ran.exists(), "the monitor ran");
}

#[test]
fn a_broken_checkout_is_not_the_repository_around_it() {
    let (home, co) = checkout_home("version-around");
    repository(&home, "around");
    fs::remove_dir_all(co.join(".git")).unwrap();
    fs::create_dir(co.join(".git")).unwrap();
    let said = says(&home);
    assert!(said.ends_with(" whose state is not known"), "{said}");
}

#[test]
fn a_repository_the_environment_names_is_not_the_checkout() {
    let (home, _) = checkout_home("version-environment");
    let other = home.join("other");
    repository(&other, "other");
    let mut c = command(Some(&home), &["version"]);
    let out = c.env("GIT_DIR", other.join(".git")).output().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains(" from a checkout on branch main "), "{said}");
}

/// Set up, and the docs folder cannot be read: the release of the installed
/// tree is named, and no setup is said to be missing.
#[test]
fn a_host_whose_docs_cannot_be_read_is_not_said_to_lack_the_setup() {
    use std::os::unix::fs::PermissionsExt;
    let home = TestDir::new("version-unread");
    put(&home, "versions/v2.3.0-alpha.3/VERSION", "v2.3.0-alpha.3\n");
    put(&home, "versions/v2.3.0-alpha.3/COMMIT", &format!("{SHA}\n"));
    std::os::unix::fs::symlink("versions/v2.3.0-alpha.3", home.join("current")).unwrap();
    put(&home, "docs/version.txt", "v2.3.0-alpha.3\n");
    let mode = |m| {
        std::fs::set_permissions(home.join("docs"), std::fs::Permissions::from_mode(m)).unwrap()
    };
    mode(0o000);
    let said = says(&home);
    mode(0o755);
    let line = format!(
        "tehas v2.3.0-alpha.3 ({}), docs/version.txt of this host cannot be read",
        &SHA[..7]
    );
    assert_eq!(said.trim(), line);
}
