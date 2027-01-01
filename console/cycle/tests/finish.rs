//! `tehas-cycle finish` through the real binary: two fail-closed laws of it,
//! and what a signal leaves. The decisions are tested on the ports' fake in
//! src/finish/tests.rs; the first two ask that a refused finish reaches nobody: a denied recorder stands
//! where the gh on the PATH would be, and stays empty.
//!
//! The workspace of the second law is a real git tree: the home's git config
//! points the code host's remote at a local bare repository, where a push
//! could go.

mod common;

use common::{has, World};
use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tehas_core::cycle_notes::Note;
use tehas_core::home::{Home, State};
use tehas_core::testing::{write_exe, DOCKER_BIN, GIT_BIN};

fn git(args: &[&str]) -> String {
    let out = tehas_core::testing::git()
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

/// A git that lays the tree out and then takes long over it, as it does with a
/// large one. It says when it is there, and that it lived to its end. The file
/// `slow` names the call; without it this is the host's git.
fn slow_git(w: &World) {
    let path = std::env::var("PATH").unwrap();
    let mut all = path.split(':').map(|d| Path::new(d).join(GIT_BIN));
    let real = s(&all.find(|p| p.is_file()).unwrap());
    let slow = format!(
        "#!/bin/sh\nif [ -e \"$T/slow\" ]; then case \" $* \" in *\" $(cat \"$T/slow\") \"*) {real} \"$@\"; touch \"$T/laid\"; while [ -e \"$T/slow\" ]; do sleep 0.1; done; touch \"$T/lived\"; exit 0;; esac; fi\nexec {real} \"$@\"\n"
    );
    write_exe(w.t().join("bin/git"), slow).unwrap();
}

/// The folders of runs of #7 beside the workspace.
fn folders(w: &World) -> Vec<String> {
    let names = fs::read_dir(w.home.join("work")).unwrap().flatten();
    names
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.contains(".finish."))
        .collect()
}

/// The folders of them that the cleaner would take away.
fn killed(w: &World) -> usize {
    tehas_core::finish_folder::left(&w.home.join("work"), "widget").len()
}

fn until(what: &str, is: impl Fn() -> bool) {
    let last = Instant::now() + Duration::from_secs(60);
    while !is() {
        assert!(Instant::now() < last, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A finish of #7 whose git `call` has done its work and has not ended.
fn under_way(w: &World, call: &str) -> Child {
    fs::write(w.t().join("slow"), call).unwrap();
    let mut run = w.command(Path::new(env!("CARGO_BIN_EXE_tehas-cycle")));
    run.args(["finish", "7", "--home", &s(&w.home), "--repo"])
        .args(["acme/widget", "--default", "main", "--reason", "why"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let run = run.spawn().unwrap();
    until(call, || w.t().join("laid").exists());
    assert_eq!(folders(w).len(), 1);
    assert_eq!(killed(w), 0, "a run that works is left alone");
    run
}

fn signal(run: &Child, name: &str) {
    let pid = run.id().to_string();
    let sent = Command::new("kill").args([name, &pid]).status().unwrap();
    assert!(sent.success());
}

fn world_of(name: &str) -> World {
    let w = World::new(name);
    let origin = staged(&w);
    // The address the fake code host gives is the local repository as well.
    let conf = w.t().join("home/.gitconfig");
    let fake = "https://fake.test/fake/project.git";
    let text = fs::read_to_string(&conf).unwrap();
    let more = format!("[url \"{}\"]\n\tinsteadOf = {fake}\n", s(&origin));
    fs::write(&conf, text + &more).unwrap();
    slow_git(&w);
    docker(&w);
    w
}

/// A docker with the sandbox image, whose containers are this host's git. No
/// container has the workspace. With the file `hangs` a container works on when
/// its client has ended, until it is ended by its name.
fn docker(w: &World) {
    let stub = r#"case "$1" in
  image) echo sha256:1 ;;
  run)
    while [ "$1" != "$PI_ENSEMBLE_IMAGE" ]; do [ "$1" != --entrypoint ] || entry=$2; shift; done
    shift
    if [ -e "$T/hangs" ]; then touch "$T/reads"; trap "" TERM; while [ -e "$T/hangs" ]; do sleep 0.1; done; fi
    exec "$entry" "$@" ;;
  rm) rm -f "$T/hangs"; echo "$3" ;;
esac"#;
    w.stub(DOCKER_BIN, stub);
}

/// What docker was asked, a line each.
fn asked(w: &World) -> Vec<String> {
    let calls = fs::read_to_string(w.t().join("calls").join(DOCKER_BIN)).unwrap_or_default();
    calls.lines().map(str::to_string).collect()
}

/// The workspace is read in a container that is named for the run, and the draft
/// comes of what it sent. One that ended by itself is not asked to end.
#[test]
fn a_finish_reads_the_workspace_through_its_container_alone() {
    let mut w = world_of("finish-container");
    let world = tehas_ports::fake::World::new();
    world.push("finish/issue-7", "the change", tehas_ports::fake::FACTORY);
    let (_served, _site) = w.serves(&world);
    let r = finish(&w);
    assert_eq!(r.rc, 0, "{}", r.out);
    let asked = asked(&w);
    let verbs: Vec<&str> = asked.iter().filter_map(|l| l.split(' ').next()).collect();
    // The last asks whether it is gone, before the folder that names it goes.
    assert_eq!(verbs, ["image", "ps", "run", "ps"], "{asked:?}");
    assert_eq!(asked[3], tehas_core::sandbox::LIST.join(" "));
    let at = s(&w.workdir());
    has(&asked[2], "--name tehas-finish-7-");
    has(
        &asked[2],
        &format!(" -v {at}:{at}:ro --entrypoint timeout "),
    );
    assert_eq!(asked[2].matches(" -v ").count(), 1, "{asked:?}");
    assert!(asked[2].ends_with(&format!("upload-pack --strict {at}/.git")));
}

/// A stop during the fetch ends the container by its name, with time left.
#[test]
fn a_finish_that_is_stopped_ends_the_container_that_reads() {
    let mut w = world_of("finish-container-stopped");
    let world = tehas_ports::fake::World::new();
    let (_served, _site) = w.serves(&world);
    fs::write(w.t().join("hangs"), "").unwrap();
    let mut run = w.command(Path::new(env!("CARGO_BIN_EXE_tehas-cycle")));
    run.args(["finish", "7", "--home", &s(&w.home), "--repo"])
        .args(["acme/widget", "--default", "main", "--reason", "why"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let run = run.spawn().unwrap();
    until("the container reads", || w.t().join("reads").exists());
    let name = tehas_core::finish_folder::container(7, run.id());
    let began = Instant::now();
    signal(&run, "-TERM");
    let out = run.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(began.elapsed() < Duration::from_secs(8), "{said}");
    has(&said, "tehas-cycle: finish: #7: the finish was stopped: ");
    let end = [format!("rm -f {name}"), tehas_core::sandbox::LIST.join(" ")];
    assert!(asked(&w).ends_with(&end), "{:?}", asked(&w));
    assert_eq!(folders(&w), Vec::<String>::new());
}

/// AGENTS.md hard rule 2 again: with no image named there is nothing to read the
/// workspace in.
#[test]
fn a_finish_with_no_image_named_exits_78_before_any_call() {
    let mut w = world_of("finish-no-image");
    w.env("PI_ENSEMBLE_IMAGE", "");
    gh_denied(&w);
    let r = finish(&w);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "PI_ENSEMBLE_IMAGE names no sandbox image");
    assert_eq!(asked(&w), Vec::<String>::new());
    assert_eq!(folders(&w), Vec::<String>::new());
    nothing_reached_the_code_host(&w);
}

/// A cycle of the issue holds its lock for as long as it writes the workspace.
#[test]
fn a_finish_waits_for_no_cycle_that_runs_and_refuses() {
    let w = world_of("finish-beside-a-cycle");
    let home = Home::new(&w.home);
    fs::create_dir_all(home.cycles_dir()).unwrap();
    let lock = fs::File::create(home.cycle_note(7, Note::Lock)).unwrap();
    lock.lock().unwrap();
    let r = finish(&w);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "a cycle of the issue or another finish of it is running",
    );
    assert_eq!(asked(&w), Vec::<String>::new());
}

#[test]
fn a_finish_that_is_stopped_ends_its_git_and_takes_its_folder_with_it() {
    // The last two are calls that read the branch, which others start.
    for (name, call) in [
        ("-TERM", "checkout"),
        ("-HUP", "checkout"),
        ("-INT", "checkout"),
        ("-TERM", "ls-tree"),
        ("-TERM", "cat-file"),
    ] {
        let mut w = world_of("finish-stopped");
        let world = tehas_ports::fake::World::new();
        let (_served, _site) = w.serves(&world);
        let run = under_way(&w, call);
        let began = Instant::now();
        signal(&run, name);
        let out = run.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        // Well inside the time the poll gives it before a KILL.
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{name} {call}: {said}"
        );
        assert_eq!(folders(&w), Vec::<String>::new(), "{name}");
        has(&said, "tehas-cycle: finish: #7: the finish was stopped: ");
        fs::remove_file(w.t().join("slow")).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            !w.t().join("lived").exists(),
            "{name} {call}: its git went on"
        );
    }
}

/// The remote has the branch, and the run says so.
#[test]
fn a_finish_that_is_stopped_once_its_push_was_taken_says_what_stands() {
    let mut w = world_of("finish-stopped-late");
    let world = tehas_ports::fake::World::new();
    let (_served, _site) = w.serves(&world);
    let run = under_way(&w, "push");
    signal(&run, "-TERM");
    let out = run.wait_with_output().unwrap();
    has(
        &String::from_utf8_lossy(&out.stderr),
        "tehas-cycle: finish: #7: the finish was stopped: no pull request was opened; finish/issue-7 was pushed and stands on the remote: ",
    );
    assert_eq!(folders(&w), Vec::<String>::new());
}

#[test]
fn a_finish_that_is_killed_leaves_a_folder_that_goes_once_its_git_has_ended() {
    let mut w = world_of("finish-killed");
    let world = tehas_ports::fake::World::new();
    let (_served, _site) = w.serves(&world);
    let mut run = under_way(&w, "checkout");
    signal(&run, "-KILL");
    run.wait().unwrap();
    assert_eq!(folders(&w).len(), 1);
    assert_eq!(killed(&w), 0, "its git still works in the folder");
    fs::remove_file(w.t().join("slow")).unwrap();
    until("its git has ended", || w.t().join("lived").exists());
    until("the folder is nobody's", || killed(&w) == 1);
}

/// A git that has ended and left a helper: the finish, the line of the poll and the events
/// answer tell of it by the faults that it named, and show none of its words.
#[test]
fn a_finish_shows_no_words_of_a_git_that_was_broken_off() {
    let half = "madeUp01";
    for (says, first) in [
        (
            format!("fatal: no https://robot:{half}"),
            "its own words are not shown",
        ),
        (
            format!("Connection refused\\nfatal: ghp_{half}"),
            "Connection refused (rest hidden)",
        ),
    ] {
        let mut w = world_of("finish-half");
        let world = tehas_ports::fake::World::new();
        let (_served, _site) = w.serves(&world);
        let real = s(&w.t().join("bin/git"));
        fs::rename(&real, w.t().join("bin/git.whole")).unwrap();
        let leaves = format!(
            "#!/bin/sh\ncase \" $* \" in *' fetch '*) (printf '{says}' >&2; exec setsid sleep 40) & exit 1;; esac\nexec {real}.whole \"$@\"\n"
        );
        write_exe(w.t().join("bin/git"), leaves).unwrap();
        let r = finish(&w);
        assert_eq!(r.rc, 1, "{}", r.out);
        has(&r.out, &format!("the command said: {first}"));
        let ran = tehas_core::call::Ran {
            status: Some(r.rc),
            out: String::new(),
            err: r.out.clone(),
            truncated: false,
            unread: false,
        };
        let line = tehas_dispatch::finish::said(7, &ran).expect("the poll has a line of it");
        has(&line, first);
        let home = Home::new(&w.home);
        fs::create_dir_all(w.home.join("logs")).unwrap();
        // The poll's own line, and the finish's as it came, which has no time.
        let log = format!("2026-12-31T00:00:00Z {line}\n{}\n", r.out);
        fs::write(w.home.join("logs/dispatch.log"), log).unwrap();
        let dirs = mcp::tools::Dirs {
            live: home.live_dir(),
            sessions: w.home.join("mcp"),
            logs: w.home.join("logs"),
            links: mcp::tools::no_links,
        };
        let asks = mcp::args::Args::from(serde_json::json!({}));
        let events = mcp::tools::call(&dirs, "factory_events", &asks).unwrap();
        let events = format!("{events:?}");
        has(&events, first);
        for text in [&r.out, &line, &events] {
            assert!(!text.contains(half), "{text}");
        }
    }
}
