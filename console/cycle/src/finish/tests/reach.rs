//! A kept workspace whose `.git` leads to another repository of this host, or
//! that a container still has: nothing of the other is pushed, and the
//! workspace stays as it was.

use super::*;
use std::os::unix::fs::symlink;

const BRANCH: &str = "feature/issue-7";

/// A case with its kept workspace, and another repository of the host with one
/// file nobody may see. Its `.git` and the commit of its branch.
fn beside(name: &str) -> (World, PathBuf, String) {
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

/// The run refuses, says `why`, pushes nothing, leaves nothing of its own and
/// keeps the workspace. It read nothing of it either, but in the case that
/// changes the workspace once it was read.
fn refused(w: &World, h: &mut Case, why: &str) {
    let read = h.after_fetch.is_some();
    let got = finish(&w.plan(), h, &mut w.ports());
    let pushed = w.remote_has("finish/issue-7");
    let what = pushed.then(|| w.remote_log("finish/issue-7"));
    assert_eq!(what, None, "the run pushed: {why}");
    assert!(got.why.contains(why), "{:?} is not {why:?}", got.why);
    assert_eq!(!h.calls.is_empty(), read, "{:?}", h.calls);
    assert_eq!(got.url, "");
    assert!(w.left().is_empty());
    assert!(w.workspace.join("a.txt").exists());
}

fn write(path: &Path, text: &str) {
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

#[test]
fn another_repository_s_objects_are_not_taken_by_an_alternates_file() {
    let (w, other, sum) = beside("reach-alternates");
    let git = w.workspace.join(".git");
    let objects = format!("{}\n", other.join("objects").display());
    write(&git.join("objects/info/alternates"), &objects);
    write(&git.join("refs/heads").join(BRANCH), &format!("{sum}\n"));
    write(&git.join("HEAD"), &format!("{sum}\n"));
    fs::write(w.workspace.join("private.txt"), "private\n").unwrap();
    refused(&w, &mut w.host(), "objects/info/alternates");
}

/// The other branch is taken by its name, its commit not known.
#[test]
fn a_branch_that_is_a_link_is_not_followed() {
    let (w, other, _) = beside("reach-link");
    git_in(&w.workspace, &["checkout", "--quiet", "--detach"]);
    let git = w.workspace.join(".git");
    let branch = git.join("refs/heads").join(BRANCH);
    fs::remove_file(&branch).unwrap();
    symlink(other.join("refs/heads/main"), &branch).unwrap();
    let pack = fs::read_dir(other.join("objects")).unwrap().flatten();
    for from in pack.filter(|e| e.file_name().len() == 2) {
        let to = git.join("objects").join(from.file_name());
        if !to.exists() {
            symlink(from.path(), to).unwrap();
        }
    }
    refused(&w, &mut w.host(), "is a link or no plain file");
}

#[test]
fn a_git_folder_that_stands_elsewhere_is_not_read() {
    for link in [true, false] {
        let (w, other, _) = beside(&format!("reach-elsewhere-{link}"));
        git_in(&other, &["branch", BRANCH]);
        let git = w.workspace.join(".git");
        fs::rename(&git, w.dir.join("aside")).unwrap();
        match link {
            true => symlink(&other, &git).unwrap(),
            false => write(&git, &format!("gitdir: {}\n", other.display())),
        }
        fs::write(w.workspace.join("private.txt"), "private\n").unwrap();
        refused(&w, &mut w.host(), "its .git is no plain folder");
    }
}

#[test]
fn what_brings_a_repository_from_elsewhere_is_named() {
    for lead in ["commondir", "objects/info/http-alternates"] {
        let (w, other, _) = beside(&format!("reach-{}", lead.replace('/', "-")));
        let text = format!("{}\n", other.display());
        write(&w.workspace.join(".git").join(lead), &text);
        refused(&w, &mut w.host(), lead);
    }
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

/// The look is taken again, so what is put there meanwhile is not used.
#[test]
fn a_link_put_there_during_the_fetch_is_a_refusal() {
    let (w, other, _) = beside("reach-meanwhile");
    let mut h = w.host();
    let at = w.workspace.join(".git/objects/info/alternates");
    h.after_fetch = Some(Box::new(move || {
        write(&at, &format!("{}\n", other.join("objects").display()));
    }));
    refused(&w, &mut h, "objects/info/alternates");
    assert!(h.after_fetch.is_none(), "the fetch was made");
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
/// branches. A name the container chose is shown in plain characters.
#[test]
fn an_ordinary_git_folder_leads_nowhere() {
    let (w, other, _) = beside("reach-ordinary");
    let tree = w.workspace.join(".worktrees/x").display().to_string();
    git_in(
        &w.workspace,
        &["worktree", "add", "--quiet", "--detach", &tree],
    );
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

    symlink("/", w.workspace.join(".git/a\u{1b}[31m`b`")).unwrap();
    let said = super::super::reach::leads_out(&w.workspace).unwrap();
    assert!(said.contains(".git/a??31m?b? is a link"), "{said}");
}

/// Writes the list of packs of `git` so that it names the one pack of `other`,
/// which stays where it is: as one file, or as git's chain of such files. The
/// sum at its end is read by no fetch.
fn list_a_pack_of(other: &Path, git: &Path, chain: bool) {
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
        pushed.push((chain, log, got.why.contains("is no git repository")));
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
