//! `tehas-cycle finish` through the real binary: two fail-closed laws of it.
//! The decisions are tested on the ports' fake in src/finish/tests.rs; these
//! two ask that a refused finish reaches nobody: a denied recorder stands
//! where the gh on the PATH would be, and stays empty.
//!
//! The workspace of the second law is a real git tree: the home's git config
//! points the code host's remote at a local bare repository, where a push
//! could go.

mod common;

use common::{has, World};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use tehas_core::home::{Home, State};
use tehas_core::testing::{write_exe, GIT_BIN};

fn git(args: &[&str]) -> String {
    let out = Command::new(GIT_BIN)
        .args(["-c", "user.email=tehas@invalid", "-c", "user.name=tehas"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn s(p: &Path) -> String {
    p.display().to_string()
}

/// A home whose kept workspace holds issue #7's branch one commit over the
/// remote's main, the code host's remote a local bare repository.
/// Its remote is given back.
fn staged(w: &World) -> std::path::PathBuf {
    let t = w.t();
    let origin = t.join("origin.git");
    let seed = t.join("seed");
    git(&["init", "--quiet", "--bare", "-b", "main", &s(&origin)]);
    git(&["init", "--quiet", "-b", "main", &s(&seed)]);
    fs::write(seed.join("readme.md"), "one\n").unwrap();
    git(&["-C", &s(&seed), "add", "-A"]);
    git(&["-C", &s(&seed), "commit", "--quiet", "-m", "one"]);
    git(&["-C", &s(&seed), "push", "--quiet", &s(&origin), "main"]);

    let ws = w.workdir();
    git(&["clone", "--quiet", &s(&origin), &s(&ws)]);
    git(&[
        "-C",
        &s(&ws),
        "checkout",
        "--quiet",
        "-b",
        "feature/issue-7",
    ]);
    fs::write(ws.join("parts.md"), "parts\n").unwrap();
    git(&["-C", &s(&ws), "add", "-A"]);
    git(&["-C", &s(&ws), "commit", "--quiet", "-m", "the change"]);

    fs::write(
        t.join("home/.gitconfig"),
        format!(
            "[user]\n\tname = tehas\n\temail = tehas@invalid\n\
             [url \"{}\"]\n\tinsteadOf = https://github.com/acme/widget.git\n",
            s(&origin)
        ),
    )
    .unwrap();
    origin
}

/// The recorder that stands where the gh on the PATH would be: a run that
/// asks the code host leaves a line in `$T/denied` and fails on the spot.
fn gh_denied(w: &World) {
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    write_exe(w.t().join("bin/gh"), recorder).unwrap();
}

/// The recorder holds no line: no call reached the code host.
fn nothing_reached_the_code_host(w: &World) {
    let denied = fs::read_to_string(w.t().join("denied")).unwrap_or_default();
    assert!(denied.is_empty(), "a call reached the code host:\n{denied}");
}

/// `tehas-cycle finish 7` of `w`'s home, as the poll asks it.
fn finish(w: &World) -> common::Run {
    w.exec(&[
        "finish",
        "7",
        "--home",
        &s(&w.home),
        "--repo",
        "acme/widget",
        "--default",
        "main",
        "--reason",
        "the review lane ran out of disk",
    ])
}

/// AGENTS.md hard rule 2: a finish whose list names no allowed account is a
/// missing setting. It exits 78 with the setting's name before it asks the
/// code host anything. The millwright alone is no allowed account.
#[test]
fn a_finish_with_no_allowed_account_exits_78_before_any_call() {
    let mut w = World::new("finish-unallowed");
    w.env("TEHAS_ALLOWED_LABELERS", "");
    w.env("TEHAS_MILLWRIGHT_LOGIN", "mill");
    gh_denied(&w);
    let r = finish(&w);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "tehas-cycle: finish: #7: TEHAS_ALLOWED_LABELERS names no account",
    );
    nothing_reached_the_code_host(&w);
}

/// The ids file of `home` made a directory: there, but no file to read.
fn unreadable_ids(home: &Path) {
    let ids = Home::new(home).state(State::AccountIds);
    let _ = fs::remove_file(&ids);
    fs::create_dir_all(&ids).unwrap();
}

/// An ids file under `--home` that cannot be read stops a finish with 78
/// before any call, though TEHAS_HOME's can be read: no other home's ids
/// stand in for the run's own.
#[test]
fn a_finish_whose_home_ids_cannot_be_read_exits_78_before_any_call() {
    let mut w = World::new("finish-home-unread");
    let other = w.t().join("other");
    let ids = |h: &Path| Home::new(h).state(State::AccountIds);
    fs::create_dir_all(Home::new(&other).state_dir()).unwrap();
    fs::copy(ids(&w.home), ids(&other)).unwrap();
    unreadable_ids(&w.home);
    w.env("TEHAS_HOME", other.to_str().unwrap());
    gh_denied(&w);
    staged(&w);
    let r = finish(&w);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "tehas-cycle: finish: #7: ");
    has(&r.out, "it is not a regular file");
    nothing_reached_the_code_host(&w);
}
