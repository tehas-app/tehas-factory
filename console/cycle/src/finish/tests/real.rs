//! The container of a run, asked for real: a sound workspace is taken through it,
//! and what comes out is the workspace's own. A case that ends at the container is
//! run with git itself as well, so that the end is the container's doing. Where a run
//! refuses the workspace by the names in its `.git`, the case asks the step that reads
//! it, [`taken`], by itself.
//!
//! They want docker and an image with git, by the name in `FINISH_CASE_IMAGE`:
//! `FINISH_CASE_IMAGE=<image> cargo nextest run -p tehas-cycle --run-ignored only real::`

use super::super::run::taken;
use super::reach::{beside, list_a_pack_of, write, BRANCH};
use super::*;
use crate::host_git::{MOST_BYTES, MOST_ENTRIES};
use std::io::Read as _;
use std::os::unix::fs::symlink;
use tehas_core::testing::{tool_of_the_machine, DOCKER_BIN};

/// The docker of this machine: these cases are about the real one, and a test program
/// finds a stand-in that refuses under its name.
fn docker() -> PathBuf {
    tool_of_the_machine(DOCKER_BIN).expect("this machine has docker")
}

/// The container of a case, by a name of its own, on the image `image`.
fn container(name: &str, image: &str) -> Live {
    let reader = Sandbox {
        image: image.to_string(),
        user: tehas_core::sandbox::user(),
        name: format!("tehas-finish-case-{name}-{}", std::process::id()),
        build: "/h/sandbox/build.sh".to_string(),
    };
    let host = Live::on_path(&std::env::var("PATH").unwrap(), reader).unwrap();
    host.with_docker(&docker())
}

fn image() -> String {
    std::env::var("FINISH_CASE_IMAGE").expect("FINISH_CASE_IMAGE names an image with git")
}

/// A workspace that `lead` has changed, beside another repository.
fn led(name: &str, lead: &dyn Fn(&World, &Path, &str)) -> World {
    let (w, other, sum) = beside(&format!("real-{name}"));
    git_in(&other, &["branch", BRANCH]);
    git_in(&w.workspace, &["config", "gc.auto", "0"]);
    // The files are those of the other commit, so nothing is uncommitted.
    fs::remove_file(w.workspace.join("a.txt")).unwrap();
    fs::write(w.workspace.join("private.txt"), "private\n").unwrap();
    lead(&w, &other, &sum);
    w
}

/// The run of a workspace that `lead` has changed: what it pushed.
fn pushed(
    name: &str,
    mut host: Live,
    lead: &dyn Fn(&World, &Path, &str),
) -> (Option<Vec<String>>, String) {
    let w = led(name, lead);
    let got = finish(&w.plan(), &mut host, &mut w.ports());
    assert!(w.left().is_empty());
    let log = w
        .remote_has("finish/issue-7")
        .then(|| w.remote_log("finish/issue-7"));
    (log, format!("{}: {}", got.why, got.said))
}

/// What the step that reads the workspace brings of its branch into a repository of
/// its own, or what it says.
fn brought(w: &World, mut host: Live) -> Result<Vec<String>, String> {
    let dir = w.dir.join("own");
    fs::create_dir(&dir).unwrap();
    let room = Room {
        entries: MOST_ENTRIES,
        bytes: MOST_BYTES,
    };
    let own = taken(&mut host, &w.workspace, &dir, &Limit::new(&dir, room))
        .map_err(|w| format!("{}: {}", w.why, w.said))?;
    let branch = format!("refs/kept/heads/{BRANCH}");
    let log = git_in(own.path(), &["log", "--format=%s", "--reverse", &branch]);
    Ok(log.lines().map(str::to_string).collect())
}

/// The branch and `HEAD` of the workspace stand at `sum`, which it does not hold.
fn stand_at(w: &World, sum: &str) {
    let git = w.workspace.join(".git");
    write(&git.join("refs/heads").join(BRANCH), &format!("{sum}\n"));
    write(&git.join("HEAD"), &format!("{sum}\n"));
}

fn alternates(w: &World, other: &Path) {
    let objects = format!("{}\n", other.join("objects").display());
    write(&w.workspace.join(".git/objects/info/alternates"), &objects);
}

/// The words for a folder that is no repository, or one that is not whole.
fn refuses(why: &str) -> bool {
    why.contains("is no git repository") || why.contains("could not be read to its end")
}

#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn a_sound_workspace_is_taken_through_the_container() {
    let w = World::new("real-sound");
    // So many files that git has work for more threads than the container may
    // start, as the workspace's own config asks and as a large host would.
    let line = "a line that many files share, long enough to be told apart\n";
    let named: Vec<(String, String)> = (0..4000)
        .map(|n| (format!("f{n}.txt"), format!("{}{n}\n", line.repeat(3))))
        .collect();
    let files = named.iter().map(|(n, t)| (n.as_str(), t.as_str()));
    w.kept(BRANCH, &files.collect::<Vec<_>>());
    git_in(&w.workspace, &["config", "pack.threads", "512"]);
    w.remote_commit("other.md", "later\n", "later");
    let mut host = container("sound", &image());
    let got = finish(&w.plan(), &mut host, &mut w.ports());
    assert_eq!((got.why.as_str(), got.said.as_str()), ("", ""));
    assert_eq!(
        w.remote_log("finish/issue-7"),
        ["one", "later", "the change"]
    );
}

#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn a_shallow_workspace_is_taken_through_the_container() {
    let w = World::new("real-shallow");
    for n in 0..4 {
        w.remote_commit(&format!("old-{n}.md"), "old\n", &format!("old {n}"));
    }
    w.kept(BRANCH, &[("a.txt", "x\n")]);
    let from = format!("file://{}", w.origin.display());
    fs::remove_dir_all(&w.workspace).unwrap();
    let to = w.workspace.display().to_string();
    git(&["clone", "--quiet", "--depth=2", &from, &to]);
    git_in(&w.workspace, &["checkout", "--quiet", "-b", BRANCH]);
    fs::write(w.workspace.join("a.txt"), "the change\n").unwrap();
    git_in(&w.workspace, &["add", "-A"]);
    git_in(&w.workspace, &["commit", "--quiet", "-m", "the change"]);
    let mut host = container("shallow", &image());
    let got = finish(&w.plan(), &mut host, &mut w.ports());
    assert_eq!((got.why.as_str(), got.said.as_str()), ("", ""));
    let log = w.remote_log("finish/issue-7");
    assert_eq!(log.len(), 6, "{log:?}");
    assert_eq!(log[5], "the change");
}

type Lead = fn(&World, &Path, &str);
type Setting = fn(&World, &Path);

/// The largest a branch may be, near enough, in files that do not get smaller.
#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn a_branch_of_large_files_is_taken_through_the_container() {
    let w = World::new("real-large");
    w.kept(BRANCH, &[("a.txt", "x\n")]);
    let mut noise = fs::File::open("/dev/urandom").unwrap();
    for n in 0..8 {
        let mut file = fs::File::create(w.workspace.join(format!("large{n}"))).unwrap();
        std::io::copy(&mut (&mut noise).take(60 << 20), &mut file).unwrap();
    }
    git_in(&w.workspace, &["add", "-A"]);
    git_in(&w.workspace, &["commit", "--quiet", "-m", "large"]);
    let got = finish(&w.plan(), &mut container("large", &image()), &mut w.ports());
    assert_eq!((got.why.as_str(), got.said.as_str()), ("", ""));
    assert_eq!(
        w.remote_log("finish/issue-7"),
        ["one", "the change", "large"]
    );
}

/// The container has the workspace alone and no network, so an object that is
/// missing comes from nowhere.
#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn an_object_that_is_missing_comes_from_no_other_place() {
    for (name, word) in [("told", "=1"), ("not-told", "=0")] {
        let w = World::new(&format!("real-lent-{name}"));
        w.kept(BRANCH, &[("private.txt", "private\n")]);
        let ws = &w.workspace;
        let asked = super::branch::names_another(ws, &w.dir);
        let id = git_in(ws, &["rev-parse", "HEAD:private.txt"]);
        fs::remove_file(ws.join(".git/objects").join(&id[..2]).join(&id[2..])).unwrap();
        // What the git of the image is told, in its own variable.
        let mut host = w.host();
        let sends = container(&format!("lent-{name}"), &image()).sender(ws);
        assert!(sends.contains("GIT_NO_LAZY_FETCH=1"), "{sends}");
        host.sender = sends.replace("GIT_NO_LAZY_FETCH=1", &format!("GIT_NO_LAZY_FETCH{word}"));
        let got = finish(&w.plan(), &mut host, &mut w.ports());
        assert!(
            got.why.contains("could not be read to its end"),
            "{}",
            got.why
        );
        assert!(!w.remote_has("finish/issue-7") && !asked.exists());
        // The same words without the container do ask.
        host.sender = plain().replace("GIT_NO_LAZY_FETCH=1", "GIT_NO_LAZY_FETCH=0");
        let got = finish(&w.plan(), &mut host, &mut w.ports());
        assert!(asked.exists(), "{}", got.why);
    }
}

/// Nobody has to end it: a reader that waits for a file without an end goes when
/// its time is over.
#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn a_reader_that_nobody_ends_ends_itself() {
    let w = World::new("real-alone");
    w.kept(BRANCH, &[("a.txt", "x\n")]);
    let pipe = w.workspace.join("pipe");
    assert!(Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap()
        .success());
    git_in(&w.workspace, &["config", "include.path", "../pipe"]);
    let host = container("alone", &image());
    let sends = host.sender(&w.workspace);
    let short = sends.replace(" 600 ", " 3 ").replace("'600'", "3");
    assert_ne!(short, sends, "it has no time of its own");
    let line = format!("{short} '{}/.git'", w.workspace.display());
    let began = std::time::Instant::now();
    let mut reads = Command::new("sh")
        .args(["-c", &line])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    assert!(!reads.wait().unwrap().success());
    let took = began.elapsed().as_secs();
    assert!((3..60).contains(&took), "{took} s");
}

#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn nothing_of_another_repository_comes_out_of_the_container() {
    let leads: [(&str, Lead); 4] = [
        ("alternates", |w, other, sum| {
            alternates(w, other);
            stand_at(w, sum);
        }),
        ("commondir", |w, other, _| {
            let text = format!("{}\n", other.display());
            write(&w.workspace.join(".git/commondir"), &text);
        }),
        ("objects-link", |w, other, sum| {
            let objects = w.workspace.join(".git/objects");
            fs::rename(&objects, w.dir.join("aside")).unwrap();
            symlink(other.join("objects"), objects).unwrap();
            stand_at(w, sum);
        }),
        // Another repository's branch by its name, its objects by links.
        ("branch-link", |w, other, _| {
            git_in(&w.workspace, &["checkout", "--quiet", "--detach"]);
            let branch = w.workspace.join(".git/refs/heads").join(BRANCH);
            fs::remove_file(&branch).unwrap();
            symlink(other.join("refs/heads/main"), &branch).unwrap();
            alternates(w, other);
            write(
                &w.workspace.join(".git/HEAD"),
                &format!("ref: refs/heads/{BRANCH}\n"),
            );
        }),
    ];
    let image = image();
    let private = Ok(vec!["one".to_string(), "private".to_string()]);
    for (name, lead) in leads {
        let plain = container(name, &image).with_no_container();
        let got = brought(&led(&format!("{name}-plain"), &lead), plain);
        assert_eq!(got, private, "{name} leads nowhere");
        let got = brought(&led(name, &lead), container(name, &image));
        assert!(
            got.as_ref().is_err_and(|why| refuses(why)),
            "{name}: {got:?}"
        );
    }
}

/// A workspace's settings that name another file, by a line and by a link: its branch
/// is brought as without them, and nothing is said of the file. A line is no refusal
/// of the whole run either.
#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn the_settings_of_a_workspace_end_at_the_workspace() {
    const LINE: &str = "a-line-of-another-file";
    let leads: [(&str, Setting); 2] = [
        ("line", |w, other| {
            let path = other.display().to_string();
            git_in(&w.workspace, &["config", "include.path", &path]);
        }),
        ("link", |w, other| {
            let config = w.workspace.join(".git/config");
            fs::remove_file(&config).unwrap();
            symlink(other, &config).unwrap();
        }),
    ];
    let image = image();
    for (name, lead) in leads {
        let changed = || {
            let w = World::new(&format!("real-settings-{name}"));
            w.kept(BRANCH, &[("a.txt", "x\n")]);
            let other = w.dir.join("other");
            write(&other, &format!("[uploadpack]\n\tkeepAlive = {LINE}\n"));
            lead(&w, &other);
            w
        };
        // Without the container it leads out, as git's own words say; the run shows none of them.
        let w = changed();
        let plain = || container(name, &image).with_no_container();
        let sends = format!(
            "{} '{}/.git'",
            plain().sender(&w.workspace),
            w.workspace.display()
        );
        let mut git = Command::new("sh");
        let git = git
            .args(["-c", &sends])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&git.stderr);
        assert!(said.contains(LINE), "{name} leads nowhere: {said}");
        let got = brought(&w, plain());
        assert!(
            got.as_ref().is_err_and(|said| !said.contains(LINE)),
            "{got:?}"
        );
        let got = brought(&changed(), container(name, &image));
        let own = Ok(vec!["one".to_string(), "the change".to_string()]);
        assert_eq!(got, own, "{name}");
        if name == "line" {
            let (w, mut host) = (changed(), container("whole", &image));
            let got = finish(&w.plan(), &mut host, &mut w.ports());
            let said = format!("{} {} {:?}", got.why, got.said, w.drafts());
            let pushed = w.remote_has("finish/issue-7");
            assert!(pushed && !said.contains(LINE), "{said}");
        }
    }
}

/// A run reads by no list of packs, so there is no run without the container to
/// compare with.
#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn a_list_of_packs_brings_nothing_out_of_the_container() {
    for chain in [false, true] {
        let name = format!("packs-{chain}");
        let (log, why) = pushed(&name, container(&name, &image()), &|w, other, sum| {
            git_in(other, &["repack", "-a", "-d", "--quiet"]);
            list_a_pack_of(other, &w.workspace.join(".git"), chain);
            if !chain {
                git_in(&w.workspace, &["cat-file", "-e", sum]);
            }
            stand_at(w, sum);
        });
        assert_eq!(log, None, "{why}");
        assert!(refuses(&why), "{why}");
    }
}

/// The sending side waits for words that never come, as after a stop: it is there
/// until it is ended by its name.
#[test]
#[ignore = "wants docker and an image with git, in FINISH_CASE_IMAGE"]
fn a_container_that_still_reads_is_ended_by_its_name() {
    let w = World::new("real-ended");
    w.kept(BRANCH, &[("a.txt", "x\n")]);
    let mut host = container("ended", &image());
    let name = format!("tehas-finish-case-ended-{}", std::process::id());
    let there = || {
        let mut ask = Command::new(docker());
        ask.args([
            "ps",
            "--all",
            "--quiet",
            "--filter",
            &format!("name={name}"),
        ]);
        !ask.output().unwrap().stdout.is_empty()
    };
    let line = format!(
        "{} '{}/.git'",
        host.sender(&w.workspace),
        w.workspace.display()
    );
    let mut sends = Command::new("sh")
        .args(["-c", &line])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let last = std::time::Instant::now() + std::time::Duration::from_secs(30);
    // Nobody else reads a workspace that a run still has.
    while host.holders(&w.workspace).out.trim().is_empty() {
        assert!(std::time::Instant::now() < last, "it never began");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(there());
    host.stop().store(true, std::sync::atomic::Ordering::SeqCst);
    host.end_sender();
    assert!(!there());
    sends.wait().unwrap();
}

#[test]
#[ignore = "wants docker"]
fn an_image_that_is_not_on_the_host_is_not_fetched_and_nothing_is_read() {
    let name = "tehas-finish-case-none:none";
    let (log, why) = pushed("no-image", container("no-image", name), &|_, _, _| {});
    assert_eq!(log, None);
    assert!(why.contains("is not on this host: build it with"), "{why}");
}
