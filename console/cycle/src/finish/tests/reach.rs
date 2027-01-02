//! What a run asks of a kept workspace that is not a sound one, or that a
//! container still has: nothing of another repository is pushed, and the
//! workspace stays as it was. The cases read it with git itself; what the
//! container of a run keeps out is asked in [`super::real`].

use super::*;
use std::os::unix::fs::symlink;

pub(super) const BRANCH: &str = "feature/issue-7";

/// A case with its kept workspace, and another repository of the host with one
/// file nobody may see. Its `.git` and the commit of its branch.
pub(super) fn beside(name: &str) -> (World, PathBuf, String) {
    let w = World::new(name);
    w.kept(BRANCH, &[("a.txt", "the change\n")]);
    let other = w.dir.join("other");
    // A clone, so that its branch stands over the remote's main.
    git(&[
        "clone",
        "--quiet",
        &w.origin.display().to_string(),
        &other.display().to_string(),
    ]);
    fs::write(other.join("private.txt"), "private\n").unwrap();
    git_in(&other, &["add", "-A"]);
    git_in(&other, &["commit", "--quiet", "-m", "private"]);
    let sum = git_in(&other, &["rev-parse", "HEAD"]);
    (w, other.join(".git"), sum)
}

/// The run refuses, says `why`, pushes nothing, reads nothing, leaves nothing of
/// its own and keeps the workspace. All that it says.
fn refused(w: &World, h: &mut Case, why: &str) -> String {
    let got = finish(&w.plan(), h, &mut w.ports());
    let pushed = w.remote_has("finish/issue-7");
    let what = pushed.then(|| w.remote_log("finish/issue-7"));
    assert_eq!(what, None, "the run pushed: {why}");
    assert!(got.why.contains(why), "{:?} is not {why:?}", got.why);
    assert!(h.calls.is_empty(), "{:?}", h.calls);
    assert_eq!(got.url, "");
    assert!(w.left().is_empty());
    assert!(w.workspace.join("a.txt").exists());
    got.why
}

/// Every name below `dir` with what it holds: a file's bytes, a link's target.
fn stands(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        let kind = fs::symlink_metadata(&at).unwrap().file_type();
        let holds = if kind.is_symlink() {
            let to = fs::read_link(&at).unwrap();
            format!("to {}", to.display()).into_bytes()
        } else if kind.is_dir() {
            todo.extend(fs::read_dir(&at).unwrap().map(|e| e.unwrap().path()));
            b"a folder".to_vec()
        } else {
            fs::read(&at).unwrap()
        };
        all.insert(at, holds);
    }
    all
}

/// Puts a link to `to` at `at`; what stood there goes to `aside`.
fn link_at(at: &Path, to: &Path, aside: &Path) {
    if fs::symlink_metadata(at).is_ok() {
        fs::rename(at, aside).unwrap();
    }
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    symlink(to, at).unwrap();
}

pub(super) fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Makes `at` a bare repository whose objects are those of `other` and whose
/// branches stand at `sum`.
fn repository_at(at: &Path, other: &Path, sum: &str) {
    let objects = format!("{}\n", other.join("objects").display());
    write(&at.join("objects/info/alternates"), &objects);
    for name in ["refs/heads/main", "refs/heads/feature/issue-7"] {
        write(&at.join(name), &format!("{sum}\n"));
    }
    write(&at.join("HEAD"), "ref: refs/heads/main\n");
    write(
        &at.join("config"),
        "[core]\n\trepositoryformatversion = 0\n",
    );
}

/// Where `.git` is no sound repository, git would look on: at the root of the
/// workspace, at a folder beside `.git`, and at one inside it.
#[test]
fn git_takes_the_git_folder_and_no_other_place() {
    for at in ["", ".git.git/.git", ".git/.git"] {
        let (w, other, sum) = beside(&format!("reach-place-{}", at.len()));
        if at != ".git/.git" {
            fs::remove_file(w.workspace.join(".git/HEAD")).unwrap();
        }
        repository_at(&w.workspace.join(at), &other, &sum);
        let got = finish(&w.plan(), &mut w.host(), &mut w.ports());
        let log = w
            .remote_has("finish/issue-7")
            .then(|| w.remote_log("finish/issue-7"));
        let private = log.iter().flatten().any(|s| s == "private");
        assert!(!private, "{at:?}: {log:?} {}", got.why);
        if at != ".git/.git" {
            assert!(got.why.contains("is no git repository"), "{}", got.why);
        }
    }
}

/// A `.git` that is no folder is asked for nothing: neither a file nor a link,
/// whatever stands there.
#[test]
fn a_git_that_is_no_folder_is_no_repository() {
    for (n, kind) in ["file", "link", "file that names one", "link to one"]
        .iter()
        .enumerate()
    {
        let (w, other, _) = beside(&format!("reach-kind-{n}"));
        git_in(&other, &["branch", BRANCH]);
        let bundle = w.dir.join("bundle");
        let (of, to) = (other.display().to_string(), bundle.display().to_string());
        let words = ["bundle", "create", "--quiet", &to, "HEAD", "--branches"];
        git(&[&["--git-dir", &of], &words[..]].concat());
        // The workspace's files are those of the commit it would be read as.
        fs::write(w.workspace.join("private.txt"), "private\n").unwrap();
        let at = w.workspace.join(".git");
        fs::rename(&at, w.dir.join("aside")).unwrap();
        match *kind {
            "file" => drop(fs::copy(&bundle, &at).unwrap()),
            "link" => symlink(&bundle, &at).unwrap(),
            "file that names one" => write(&at, &format!("gitdir: {}\n", other.display())),
            _ => symlink(&other, &at).unwrap(),
        }
        refused(&w, &mut w.host(), "is no git repository");
    }
}

/// A `.git` that names another folder is refused by that name, before git is asked.
#[test]
fn a_git_folder_that_names_another_is_refused_with_the_name() {
    let by_name = ["commondir", "objects/info/alternates"];
    let links = [
        "commondir",
        "config",
        "HEAD",
        "hooks-aside",
        "info",
        "info/exclude-aside",
        "logs/hooks",
        "objects",
        "objects/info/alternates",
        "refs/heads/feature/issue-7",
        "worktrees",
    ];
    let files = by_name.iter().map(|at| (at, false));
    for (at, link) in files.chain(links.iter().map(|at| (at, true))) {
        let (w, other, _) = beside("reach-leads");
        let place = w.workspace.join(".git").join(at);
        if link {
            link_at(&place, &other.join(at), &w.dir.join("aside"));
        } else {
            write(&place, &format!("{}\n", other.display()));
        }
        let before = stands(&w.workspace);
        let what = match by_name.contains(at) {
            true => "by which git reads another folder",
            false => "a link",
        };
        let want = format!(
            "the workspace holds `.git/{at}`, {what}, and a finish reads the workspace alone. "
        );
        let why = refused(&w, &mut w.host(), &want);
        for part in [
            "\"Taking work out of a kept workspace\" of the troubleshooting page",
            "The workspace stays",
        ] {
            assert!(why.contains(part), "{why}");
        }
        assert_eq!(stands(&w.workspace), before, "{at}");
    }
}

/// The cycle gave the name, and the issue is told it.
#[test]
fn a_name_in_a_git_folder_is_shown_on_one_line_and_through_the_mask() {
    let (w, other, _) = beside("reach-leads-named");
    let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
    let name = format!("x\n`{token}\u{1b}[2J");
    let place = w.workspace.join(".git/refs/heads").join(name);
    symlink(other.join("HEAD"), place).unwrap();
    let want = "the workspace holds `.git/refs/heads/x";
    let why = refused(&w, &mut w.host(), want);
    assert!(!why.contains(char::is_control), "{why:?}");
    assert!(!why.contains(&token[4..20]), "{why}");
    assert!(why.contains("ghp_***"), "{why}");
    assert_eq!(why.matches('`').count(), 2, "{why}");
}

/// It is looked at once more when the fetch is over.
#[test]
fn a_git_that_became_a_link_during_the_fetch_is_a_refusal() {
    let (w, other, _) = beside("reach-meanwhile");
    let mut h = w.host();
    let at = w.workspace.join(".git");
    h.after_fetch = Some(Box::new(move || {
        fs::rename(&at, at.with_file_name("aside")).unwrap();
        symlink(&other, &at).unwrap();
    }));
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(h.after_fetch.is_none(), "the fetch was made");
    assert!(got.why.contains("is no git repository"), "{}", got.why);
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.left().is_empty());
}

/// A list for git's reads over HTTP brings nothing to a read of the folder.
#[test]
fn a_list_of_places_for_http_brings_no_object() {
    let (w, other, sum) = beside("reach-http");
    let git = w.workspace.join(".git");
    let objects = format!("{}\n", other.join("objects").display());
    write(&git.join("objects/info/http-alternates"), &objects);
    write(&git.join("refs/heads").join(BRANCH), &format!("{sum}\n"));
    write(&git.join("HEAD"), &format!("{sum}\n"));
    fs::write(w.workspace.join("private.txt"), "private\n").unwrap();
    let got = finish(&w.plan(), &mut w.host(), &mut w.ports());
    assert!(!w.remote_has("finish/issue-7"), "{}", got.why);
    let end = "could not be read to its end";
    assert!(got.why.contains(end), "{}: {}", got.why, got.said);
}

#[test]
fn a_workspace_a_container_still_has_is_not_read() {
    let (w, ..) = beside("reach-held");
    let mut h = w.host();
    h.held.out = "0123456789ab\n".to_string();
    refused(&w, &mut h, "a container still has its workspace");
    // Docker that gives no answer is no answer of nobody.
    h.held = Done {
        status: Some(1),
        out: String::new(),
        err: "Cannot connect to the Docker daemon".to_string(),
        ours: None,
    };
    refused(&w, &mut h, "docker could not say");
}

#[test]
fn docker_is_asked_by_both_names_of_a_workspace() {
    let made = root("reach-names");
    let dir = made.canonicalize().unwrap();
    let (real, link) = (dir.join("work-7"), dir.join("linked-7"));
    fs::create_dir(&real).unwrap();
    symlink(&real, &link).unwrap();
    let words = super::super::cmd::who_has(&link).join(" ");
    let want = format!(
        "ps --quiet --no-trunc --filter volume={} --filter volume={}",
        link.display(),
        real.display()
    );
    assert_eq!(words, want);
}

/// What a cycle leaves is taken: worktrees, a submodule's repository, packed
/// branches, the objects of git-lfs.
#[test]
fn an_ordinary_git_folder_leads_nowhere() {
    let (w, other, _) = beside("reach-ordinary");
    let tree = w.workspace.join(".worktrees/x").display().to_string();
    git_in(
        &w.workspace,
        &["worktree", "add", "--quiet", "--detach", &tree],
    );
    // It names this `.git`.
    let names = w.workspace.join(".git/worktrees/x/commondir");
    assert_eq!(fs::read_to_string(names).unwrap(), "../..\n");
    let lfs = w.workspace.join(".git/lfs");
    let sum = "ab".repeat(32);
    write(&lfs.join("objects/ab/ab").join(sum), "a large file\n");
    fs::create_dir_all(lfs.join("tmp")).unwrap();
    git_in(&w.workspace, &["pack-refs", "--all"]);
    write(&w.workspace.join(".git/info/exclude"), "/.worktrees/\n");
    let module = w.workspace.join(".git/modules/m");
    git(&[
        "clone",
        "--quiet",
        "--bare",
        "--no-hardlinks",
        &other.display().to_string(),
        &module.display().to_string(),
    ]);
    let got = finish(&w.plan(), &mut w.host(), &mut w.ports());
    assert_eq!(got.why, "");
    assert_eq!(w.remote_log("finish/issue-7"), ["one", "the change"]);
}

/// Writes the list of packs of `git` so that it names the one pack of `other`,
/// which stays where it is: as one file, or as git's chain of such files. The
/// sum at its end is read by no fetch.
pub(super) fn list_a_pack_of(other: &Path, git: &Path, chain: bool) {
    let packs = fs::read_dir(other.join("objects/pack")).unwrap().flatten();
    let idx = packs
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "idx"))
        .unwrap();
    let shown = git_in(other, &["verify-pack", "-v", &idx.display().to_string()]);
    let mut objects: Vec<(Vec<u8>, u32)> = shown
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|w| w.len() >= 5 && w[0].len() == 40)
        .map(|w| {
            let byte = |i| u8::from_str_radix(&w[0][i..i + 2], 16).unwrap();
            (
                (0..40).step_by(2).map(byte).collect(),
                w[4].parse().unwrap(),
            )
        })
        .collect();
    objects.sort();
    let mut names = format!(
        "../../../../../../other/.git/objects/pack/{}\0",
        idx.file_name().unwrap().to_str().unwrap()
    )
    .into_bytes();
    names.resize(names.len().next_multiple_of(4), 0);
    let below = |first| objects.iter().filter(|o| o.0[0] <= first).count() as u32;
    let fan = (0..=255).flat_map(|b| below(b).to_be_bytes()).collect();
    let sums = objects.iter().flat_map(|o| o.0.clone()).collect();
    let places = objects.iter().flat_map(|o| [0, o.1]);
    let places = places.flat_map(u32::to_be_bytes).collect();
    let parts: [(&[u8; 4], Vec<u8>); 4] = [
        (b"PNAM", names),
        (b"OIDF", fan),
        (b"OIDL", sums),
        (b"OOFF", places),
    ];
    let mut list = b"MIDX\x01\x01\x04\x00\x00\x00\x00\x01".to_vec();
    let mut at = 12 + 12 * 5;
    for (name, part) in &parts {
        list.extend(*name);
        list.extend((at as u64).to_be_bytes());
        at += part.len();
    }
    list.extend([0; 4]);
    list.extend((at as u64).to_be_bytes());
    list.extend(parts.into_iter().flat_map(|p| p.1));
    list.extend([0; 20]);
    let packs = git.join("objects/pack");
    fs::create_dir_all(&packs).unwrap();
    if !chain {
        return fs::write(packs.join("multi-pack-index"), list).unwrap();
    }
    // A chain of one list, which git finds by the name in the chain's file.
    let (chain, name) = (packs.join("multi-pack-index.d"), "0".repeat(40));
    let named = format!("multi-pack-index-{name}.midx");
    fs::create_dir(&chain).unwrap();
    fs::write(chain.join(named), list).unwrap();
    fs::write(chain.join("multi-pack-index-chain"), name + "\n").unwrap();
}

/// A list of packs is a plain file, and one in it may stand elsewhere. The
/// workspace's own config does not bring the list back.
#[test]
fn a_pack_of_another_repository_is_not_taken_by_a_list_of_packs() {
    let mut pushed = Vec::new();
    for chain in [false, true] {
        let (w, other, sum) = beside(&format!("reach-packs-{chain}"));
        git_in(&other, &["repack", "-a", "-d", "--quiet"]);
        let git = w.workspace.join(".git");
        git_in(&w.workspace, &["config", "core.multiPackIndex", "true"]);
        list_a_pack_of(&other, &git, chain);
        // The list is a sound one: asked in the workspace, git follows it. An
        // older git knows no chain, so that form is not asked.
        if !chain {
            git_in(&w.workspace, &["cat-file", "-e", &sum]);
        }
        write(&git.join("refs/heads").join(BRANCH), &format!("{sum}\n"));
        write(&git.join("HEAD"), &format!("{sum}\n"));
        // The files are those of the other commit, so nothing is uncommitted.
        fs::remove_file(w.workspace.join("a.txt")).unwrap();
        fs::write(w.workspace.join("private.txt"), "private\n").unwrap();
        let got = finish(&w.plan(), &mut w.host(), &mut w.ports());
        let log = w
            .remote_has("finish/issue-7")
            .then(|| w.remote_log("finish/issue-7"));
        pushed.push((chain, log, got.why.contains("could not be read to its end")));
    }
    assert_eq!(pushed, [(false, None, true), (true, None, true)]);
}

/// Git's own list of packs, and links and programs among the hooks, are no
/// reason to refuse; no hook of the workspace is run.
#[test]
fn a_list_of_its_own_packs_and_linked_hooks_are_no_refusal() {
    use std::os::unix::fs::PermissionsExt;
    let (w, ..) = beside("reach-own-list");
    git_in(
        &w.workspace,
        &["repack", "-a", "-d", "--quiet", "--write-midx"],
    );
    let git = w.workspace.join(".git");
    assert!(git.join("objects/pack/multi-pack-index").exists());
    let (ran, tool) = (w.dir.join("ran"), w.dir.join("tool"));
    let text = format!("#!/bin/sh\necho x >>'{}'\n", ran.display());
    fs::write(&tool, text).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir_all(git.join("hooks")).unwrap();
    for hook in [
        "post-checkout",
        "post-commit",
        "post-rewrite",
        "pre-push",
        "pre-rebase",
        "reference-transaction",
    ] {
        let at = git.join("hooks").join(hook);
        let _ = fs::remove_file(&at);
        symlink(&tool, at).unwrap();
    }
    let got = finish(&w.plan(), &mut w.host(), &mut w.ports());
    assert_eq!(got.why, "");
    assert_eq!(w.remote_log("finish/issue-7"), ["one", "the change"]);
    assert!(!ran.exists(), "a hook of the workspace was run");
}

/// Nor is a link in the place of the folder of hooks.
#[test]
fn a_folder_of_hooks_that_is_a_link_is_no_refusal() {
    let (w, ..) = beside("reach-hooks");
    let hooks = w.workspace.join(".git/hooks");
    link_at(&hooks, Path::new("../.githooks"), &w.dir.join("aside"));
    let got = finish(&w.plan(), &mut w.host(), &mut w.ports());
    assert_eq!(got.why, "");
    assert_eq!(w.remote_log("finish/issue-7"), ["one", "the change"]);
}

/// A docker that writes down what it is asked, and answers with `says`.
fn docker(w: &World, says: &str) -> (PathBuf, PathBuf) {
    let (at, asked) = (w.dir.join("stand-in"), w.dir.join("asked"));
    let text = format!("#!/bin/sh\necho \"$*\" >>'{}'\n{says}\n", asked.display());
    write_exe(&at, text).unwrap();
    (at, asked)
}

fn on_docker(at: &Path) -> Live {
    let path = std::env::var("PATH").unwrap();
    Live::on_path(&path, reader()).unwrap().with_docker(at)
}

/// The image is asked for first: without it nothing is made, nobody is asked
/// and the workspace is not read in any other way.
#[test]
fn a_host_without_the_image_finishes_nothing_and_says_what_builds_it() {
    for (says, why) in [
        (
            "echo 'Error response from daemon: No such image: case-image' >&2; exit 1",
            "the sandbox image case-image, in which the workspace is read, is not on this host: build it with /h/sandbox/build.sh",
        ),
        (
            "echo 'Cannot connect to the daemon' >&2; exit 1",
            "docker could not say whether the sandbox image case-image is on this host",
        ),
    ] {
        let (w, ..) = beside("reach-image");
        let (at, asked) = docker(&w, says);
        // A folder that could not be made would be another refusal.
        let beside = |w: &World| fs::read_dir(w.home.join("work")).unwrap().count();
        let before = beside(&w);
        let got = finish(&w.plan(), &mut on_docker(&at), &mut w.ports());
        assert!(got.why.contains(why), "{}", got.why);
        assert_eq!(
            fs::read_to_string(asked).unwrap(),
            "image inspect --format {{.Id}} case-image\n"
        );
        assert_eq!(beside(&w), before);
        assert_eq!(w.site.sent(), 0, "the code host was asked");
        assert!(!w.remote_has("finish/issue-7"));
    }
}

/// A fetch that failed may have left its sending side, and one that ended well
/// has not.
#[test]
fn the_sending_side_of_a_fetch_that_failed_is_ended() {
    let (w, ..) = beside("reach-ended");
    let mut h = w.host();
    fs::rename(w.workspace.join(".git/HEAD"), w.dir.join("head")).unwrap();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(got.why.contains("is no git repository"), "{}", got.why);
    assert_eq!(h.ended, 1);
    fs::rename(w.dir.join("head"), w.workspace.join(".git/HEAD")).unwrap();
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!((got.why.as_str(), h.ended), ("", 0));
}

/// It is ended by its name, also when the run was stopped, and is asked for again
/// where docker knew none: the call that was stopped may just have asked for it.
#[test]
fn a_container_is_ended_by_its_name_after_a_stop() {
    use std::sync::atomic::Ordering;
    for (says, asks) in [
        ("echo tehas-finish-7-41", 1),
        ("exit 1", 3),
        ("exec sleep 60", 1),
    ] {
        let (w, ..) = beside("reach-name");
        let (at, asked) = docker(&w, says);
        let mut h = on_docker(&at);
        h.stop().store(true, Ordering::SeqCst);
        let began = std::time::Instant::now();
        h.end_sender();
        // A docker that hangs does not hold the run past the time it has.
        assert!(began.elapsed().as_secs() < 5, "{says}");
        let want = "rm -f tehas-finish-7-41\n".repeat(asks);
        assert_eq!(fs::read_to_string(asked).unwrap(), want, "{says}");
    }
}

/// The folder of the run names its container, so it stays for the next sweep where
/// docker does not say that the container is gone.
#[test]
fn the_folder_stays_until_docker_says_that_the_container_is_gone() {
    use std::sync::atomic::Ordering;
    for (says, stays) in [
        ("exit 1", true),
        ("echo tehas-finish-7-41", true),
        ("exec sleep 60", true),
        ("echo tehas-finish-7-411", false),
        ("exit 0", false),
    ] {
        let (w, ..) = beside("reach-folder");
        let (at, _) = docker(&w, says);
        let folder = w.dir.join("run-folder");
        fs::create_dir_all(folder.join("repo")).unwrap();
        let mut h = on_docker(&at);
        h.stop().store(says.contains("sleep"), Ordering::SeqCst);
        let began = std::time::Instant::now();
        h.clean(&folder);
        // A docker that hangs does not hold a run that was stopped.
        assert!(began.elapsed().as_secs() < 5, "{says}");
        assert_eq!(folder.join("repo").exists(), stays, "{says}");
        assert_eq!(folder.exists(), stays, "{says}");
    }
}

/// A docker that cannot start it is no word on the workspace.
#[test]
fn a_container_that_does_not_start_is_told_from_a_folder_that_is_no_repository() {
    let (w, ..) = beside("reach-start");
    let mut h = w.host();
    h.sender =
        "echo 'docker: Error response from daemon: No space left on device' >&2; false".into();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(
        got.why,
        "the container that reads its workspace could not be started"
    );
    // Not what git says behind it, that it could not read from the remote repository.
    assert_eq!(got.said, "No space left on device (rest hidden)");
    assert_eq!(h.ended, 1);
}

/// Each end of the reader has a sentence of its own. The folder is a sound
/// repository in all of them.
#[test]
fn a_reader_that_ended_is_told_from_a_folder_that_is_no_repository() {
    let unread = "could not be read to its end";
    for (sender, want, stays) in [
        (
            "echo 'error: pack-objects died of signal 9' >&2; false",
            "the branch needs more memory than a finish has: the container that reads the workspace may hold 1024 MiB, and git was ended there. ",
            true,
        ),
        ("echo 'error: pack-objects died of signal 11' >&2; false", unread, false),
        ("exit 137", unread, false),
    ] {
        let (w, ..) = beside("reach-ended");
        let mut h = w.host();
        h.sender = format!("sh -c \"{sender}\"");
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        assert!(got.why.contains(want), "{sender}: {}", got.why);
        assert!(!got.why.contains("no git repository"), "{}", got.why);
        assert_eq!(got.why.contains("The workspace stays"), stays);
        assert_eq!(h.ended, 1);
        assert!(w.head_of(BRANCH).is_some());
    }
}
