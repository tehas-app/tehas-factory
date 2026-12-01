//! `tehas-cycle finish` through the real binary: the wiring reaches the code
//! host through the adapter, lists the open changes, opens the draft and
//! pushes. The decisions are tested on the ports' fake in src/finish/tests.rs;
//! this asserts the stub's methods and counts only.
//!
//! The common stub answers each call with the next file of tests/finish/, in
//! order, and fails a call it has no answer for. The push goes to a local
//! bare repository: the home's git config points the code host's remote at it.

mod common;

use common::{has, write_methods, World};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use tehas_core::home::{Home, State};
use tehas_core::testing::GIT_BIN;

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
/// remote's main, the code host's remote a local bare repository, and the
/// code host's answers the files of tests/finish/ with `edit` made to each.
/// Its remote is given back.
fn staged(w: &World, edit: impl Fn(String) -> String) -> std::path::PathBuf {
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
    let answers = t.join("answers");
    fs::create_dir_all(&answers).unwrap();
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/finish"));
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let text = fs::read_to_string(&p).unwrap();
        fs::write(answers.join(p.file_name().unwrap()), edit(text)).unwrap();
    }
    origin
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

#[test]
fn a_finish_lists_the_open_changes_opens_the_draft_and_pushes() {
    let w = World::new("finish-wiring");
    let t = w.t();
    let origin = staged(&w, |a| a);
    let r = finish(&w);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "https://github.com/acme/widget/pull/12");
    // Every call the replay answered, the extra one it failed included.
    let calls = fs::read_to_string(t.join("calls/gh.n")).unwrap_or_default();
    assert_eq!(calls.lines().count(), 3, "{}", w.gh());
    assert_eq!(write_methods(&w), ["POST"]);
    let pushed = "refs/heads/finish/issue-7";
    let o = s(&origin);
    assert_eq!(
        git(&["--git-dir", &o, "log", "-1", "--format=%s", pushed]),
        "the change"
    );
    assert_eq!(
        git(&["--git-dir", &o, "rev-parse", &format!("{pushed}^")]),
        git(&["--git-dir", &o, "rev-parse", "main"])
    );
}

/// AGENTS.md hard rule 2: a finish whose list names no allowed account is a
/// missing setting. It exits 78 with the setting's name before it asks the
/// code host anything. The millwright alone is no allowed account.
#[test]
fn a_finish_with_no_allowed_account_exits_78_before_any_call() {
    let mut w = World::new("finish-unallowed");
    w.env("TEHAS_ALLOWED_LABELERS", "");
    w.env("TEHAS_MILLWRIGHT_LOGIN", "mill");
    let r = finish(&w);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "tehas-cycle: finish: #7: TEHAS_ALLOWED_LABELERS names no account",
    );
    assert_eq!(w.gh(), "", "no call reaches the code host");
}

/// The ids file of `home` made a directory: there, but no file to read.
fn unreadable_ids(home: &Path) {
    let ids = Home::new(home).state(State::AccountIds);
    let _ = fs::remove_file(&ids);
    fs::create_dir_all(&ids).unwrap();
}

/// A finish counts an allowed person by the ids recorded under its own
/// `--home`, in the list the code host reads too. With TEHAS_HOME unset, or
/// with an ids file there that cannot be read, alice's open pull request of
/// the issue is still hers: the run refuses and opens no second draft.
#[test]
fn a_finish_finds_an_allowed_person_s_pull_by_the_ids_of_its_own_home() {
    for unset in [true, false] {
        let mut w = World::new("finish-own-ids");
        let other = w.t().join("other");
        unreadable_ids(&other);
        w.env(
            "TEHAS_HOME",
            if unset { "" } else { other.to_str().unwrap() },
        );
        staged(&w, |a| a.replace("Fixes #8.", "Fixes #7."));
        let r = finish(&w);
        assert_eq!(r.rc, 1, "{}", r.out);
        has(
            &r.out,
            "the issue already has an open pull request, https://github.com/acme/widget/pull/4",
        );
        assert_eq!(write_methods(&w), Vec::<String>::new(), "no draft opens");
    }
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
    staged(&w, |a| a);
    let r = finish(&w);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "tehas-cycle: finish: #7: ");
    has(&r.out, "it is not a regular file");
    assert_eq!(w.gh(), "", "no call reaches the code host");
}
