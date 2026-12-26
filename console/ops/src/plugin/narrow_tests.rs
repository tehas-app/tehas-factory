use super::*;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::process::Command;
use tehas_core::plugin::narrow::{HOPS, LEFT_OUT, LINK_MAX};
use tehas_core::sum::sha256_hex;
use tehas_core::testdir::TestDir;
use tehas_core::testing::GIT_BIN;

const TOKEN: &str = "ghp_narrowviewtesttoken0000000000000000";
const HOOK: &str = "echo the hook ran";

fn git_in(repo: &Path, args: &[&str]) -> String {
    let out = Command::new(GIT_BIN)
        .arg("-C")
        .arg(repo)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn put(repo: &Path, path: &str, text: &str) {
    let p = repo.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// A clone with a credential in its config, a hook, secrets, links in and
/// out, an untracked and an ignored file and a change not committed. Its
/// commit.
fn fixture(t: &TestDir) -> (PathBuf, String) {
    let repo = t.join("clone");
    fs::create_dir_all(&repo).unwrap();
    git_in(&repo, &["init", "--quiet", "-b", "main"]);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://x:{TOKEN}@example.invalid/p.git"),
        ],
    );
    put(&repo, ".git/hooks/post-checkout", HOOK);
    put(&repo, "README.md", "committed\n");
    put(&repo, "src/a.rs", "fn a() {}\n");
    put(&repo, "bin/run", "#!/bin/sh\n");
    fs::set_permissions(repo.join("bin/run"), fs::Permissions::from_mode(0o755)).unwrap();
    // A directory holding only a directory, and a file under it: the
    // directories of the view include ones no placed file names.
    put(&repo, "a/b/c.txt", "c\n");
    put(&repo, ".env", "SECRET=1\n");
    put(&repo, "keys/server.pem", "-----BEGIN-----\n");
    put(&repo, "config/prod/db.toml", "password = 1\n");
    put(&repo, ".gitignore", "ignored.txt\n");
    symlink("README.md", repo.join("readme-link")).unwrap();
    symlink("../src/a.rs", repo.join("bin/a-link")).unwrap();
    symlink("../../outside", repo.join("out-link")).unwrap();
    symlink("/etc/hostname", repo.join("abs-link")).unwrap();
    symlink(".env", repo.join("env-link")).unwrap();
    symlink("src", repo.join("dir-link")).unwrap();
    git_in(&repo, &["add", "-A"]);
    git_in(&repo, &["commit", "--quiet", "-m", "one"]);
    put(&repo, "README.md", "changed, not committed\n");
    put(&repo, "untracked.txt", "u\n");
    put(&repo, "ignored.txt", "i\n");
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    (repo, head)
}

/// Every path under `dir`, files and directories, sorted.
fn listing(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, at: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(at).unwrap() {
            let p = e.unwrap().path();
            out.push(p.strip_prefix(base).unwrap().display().to_string());
            if fs::symlink_metadata(&p).unwrap().is_dir() {
                walk(base, &p, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn no_rules() -> Rules {
    Rules::new(&[]).unwrap()
}

/// A view root as bootstrap makes one and core only accepts: the test
/// user's own directory, setgid, its group reading and entering and other
/// nothing. The user owns it and is in its group, so the setgid bit holds.
fn view_root(t: &TestDir, name: &str) -> PathBuf {
    let root = t.join(name);
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o2750)).unwrap();
    root
}

#[test]
fn the_view_holds_the_tracked_files_at_the_commit_and_nothing_else() {
    let t = TestDir::new("narrow-view");
    let (clone, head) = fixture(&t);
    let root = view_root(&t, "views");
    let view = prepare(&clone, &head, &no_rules(), &root).unwrap();
    assert_eq!(view, dir(&root, &head, &no_rules()));
    assert_eq!(
        listing(&view),
        vec![
            ".gitignore",
            "README.md",
            "a",
            "a/b",
            "a/b/c.txt",
            "bin",
            "bin/a-link",
            "bin/run",
            "config",
            "config/prod",
            "config/prod/db.toml",
            "readme-link",
            "src",
            "src/a.rs",
        ]
    );
    assert_eq!(
        fs::read_to_string(view.join("README.md")).unwrap(),
        "committed\n"
    );
    for p in listing(&view) {
        let path = view.join(&p);
        let meta = fs::symlink_metadata(&path).unwrap();
        assert!(!meta.file_type().is_symlink(), "{p} is a link");
        if meta.is_file() {
            let text = fs::read_to_string(&path).unwrap();
            assert!(
                !text.contains(TOKEN) && !text.contains(HOOK),
                "{p} holds the clone's config or hook"
            );
        }
    }
    let name = view.file_name().unwrap().to_string_lossy().into_owned();
    let mut whole = vec![name.clone()];
    whole.extend(listing(&view).iter().map(|p| format!("{name}/{p}")));
    assert_eq!(
        listing(&root),
        whole,
        "no work directory is left beside the view"
    );
}

#[test]
fn a_link_inside_is_a_copy_and_modes_are_kept() {
    let t = TestDir::new("narrow-links");
    let (clone, head) = fixture(&t);
    let view = prepare(&clone, &head, &no_rules(), &view_root(&t, "views")).unwrap();
    assert_eq!(
        fs::read_to_string(view.join("readme-link")).unwrap(),
        "committed\n"
    );
    assert_eq!(
        fs::read_to_string(view.join("bin/a-link")).unwrap(),
        "fn a() {}\n"
    );
    let mode = |p: &str| fs::metadata(view.join(p)).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode("bin/run"), 0o750);
    assert_eq!(mode("README.md"), 0o640);
    assert_eq!(mode("src"), 0o750);
}

/// The whole mode of `dir` itself (`.`) and of every entry under it.
fn modes(dir: &Path) -> Vec<(String, u32)> {
    fn walk(base: &Path, at: &Path, out: &mut Vec<(String, u32)>) {
        for e in fs::read_dir(at).unwrap() {
            let p = e.unwrap().path();
            let meta = fs::symlink_metadata(&p).unwrap();
            let name = p.strip_prefix(base).unwrap().display().to_string();
            out.push((name, meta.permissions().mode() & 0o7777));
            if meta.is_dir() {
                walk(base, &p, out);
            }
        }
    }
    let own = fs::symlink_metadata(dir).unwrap().permissions().mode() & 0o7777;
    let mut out = vec![(".".to_string(), own)];
    walk(dir, dir, &mut out);
    out
}

#[test]
fn the_view_has_no_other_bits() {
    if std::env::var_os("TEHAS_UMASK").is_none() {
        // The body runs again under a narrow and under a cleared umask, so
        // a mode the code leaves to the umask shows the bits it then holds.
        let exe = std::env::current_exe().expect("the test binary");
        for umask in ["077", "000"] {
            let out = Command::new("/bin/sh")
                .arg("-c")
                .arg(format!("umask {umask}; exec \"$@\""))
                .arg("sh")
                .arg(&exe)
                .arg("plugin::narrow::tests::the_view_has_no_other_bits")
                .arg("--exact")
                .arg("--nocapture")
                .env("TEHAS_UMASK", umask)
                .output()
                .expect("the shell runs");
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                text.contains("test result: ok. 1 passed"),
                "the body under umask {umask} did not pass: {text}"
            );
        }
        return;
    }
    let t = TestDir::new("narrow-modes");
    let (clone, head) = fixture(&t);
    let root = view_root(&t, "views");
    let view = prepare(&clone, &head, &no_rules(), &root).unwrap();
    assert_eq!(
        fs::symlink_metadata(&root).unwrap().permissions().mode() & 0o7777,
        0o2750,
        "core touched the root it must leave to bootstrap"
    );
    for (p, mode) in modes(&view) {
        if p == "." || view.join(&p).is_dir() {
            assert_eq!(mode, 0o750, "{p} is no view directory mode: {mode:o}");
        } else {
            assert!(
                mode == 0o640 || mode == 0o750,
                "{p} is no view file mode: {mode:o}"
            );
        }
    }
    let name = view.file_name().unwrap().to_string_lossy().into_owned();
    let mut whole = vec![name.clone()];
    whole.extend(listing(&view).iter().map(|p| format!("{name}/{p}")));
    assert_eq!(
        listing(&root),
        whole,
        "a work directory is left beside the view"
    );
}

/// The groups `id` reports for the test user by number, their own
/// primary group left out: groups a `chgrp` by them is allowed to give.
/// Numbers, never names: a user whose supplementary group has no name
/// still answers the number reads, and the check under test compares
/// numbers too, so no machine can fail this helper for want of a name.
fn other_groups() -> Vec<u32> {
    other_groups_from(std::ffi::OsStr::new("id"))
}

/// [`other_groups`] with the reader given, so a law can stand a machine
/// whose named group read fails and see whether the helper still gets
/// its numbers.
fn other_groups_from(id_bin: &std::ffi::OsStr) -> Vec<u32> {
    let numbers = |args: &[&str]| -> Vec<u32> {
        // A sibling test writes its stub program with an open handle for
        // the moment of the write; a child forked by this thread inside
        // that window carries the handle to execve, and the kernel
        // refuses to exec a file a process is still writing (the busy
        // kind). The handle goes when the writer closes, so the run is
        // given a bounded few tries before the same hard word.
        let mut tries = 0;
        let out = loop {
            match Command::new(id_bin).args(args).output() {
                Ok(out) => break out,
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 40 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(e) => panic!("id runs: {e}"),
            }
        };
        assert!(out.status.success(), "id {args:?} failed");
        String::from_utf8(out.stdout)
            .expect("text")
            .split_whitespace()
            .map(|n| n.parse().expect("id answers a group number"))
            .collect()
    };
    let primary = numbers(&["-g"]).pop().unwrap_or_default();
    numbers(&["-G"])
        .into_iter()
        .filter(|g| *g != primary)
        .collect()
}

#[test]
fn the_group_check_wants_the_roots_group_in_every_entry() {
    let t = TestDir::new("narrow-check-group");
    let at = t.join("tree");
    fs::create_dir_all(at.join("sub")).unwrap();
    fs::write(at.join("sub/f"), "f\n").unwrap();
    let own = fs::symlink_metadata(&at).unwrap().gid();
    check_group(&at, own).expect("the tree holds the user's own group in every entry");
    // An entry of another group is refused when the user can honestly make
    // one: a group `id` lists them in is one `chgrp` accepts for a file of
    // their own. Where the machine gives no such group, the law of the
    // whole view holds the refusal instead.
    if let Some(g) = other_groups().first() {
        let out = Command::new("chgrp")
            .arg(g.to_string())
            .arg(at.join("sub/f"))
            .output()
            .expect("chgrp runs");
        assert!(
            out.status.success(),
            "chgrp {g}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let why = check_group(&at, own).unwrap_err();
        assert!(
            why.starts_with("the root's group did not pass to the view"),
            "{why}"
        );
    }
    symlink(at.join("sub/f"), at.join("a-link")).unwrap();
    assert!(
        check_group(&at, own).is_err(),
        "a link met in the walk was no error"
    );
}

/// A nameless supplementary group is no fault of the machine's laws:
/// the group helper reads numbers, never names, so a user whose named
/// group read fails on a group with no name still gets the answer that
/// drives the refusal. The stub `id` fails every named read the way
/// such a machine does, and answers the two number reads as the machine
/// itself does.
#[test]
fn a_nameless_supplementary_group_still_drives_the_group_check() {
    let t = TestDir::new("narrow-check-group-nameless");
    // The machine's own numbers, read before the stub stands.
    let numbers = |args: &[&str]| -> String {
        let out = Command::new("id").args(args).output().expect("id runs");
        assert!(out.status.success(), "id {args:?} failed");
        String::from_utf8(out.stdout)
            .expect("text")
            .trim()
            .to_string()
    };
    let all = numbers(&["-G"]);
    let primary = numbers(&["-g"]);
    let bin = t.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("id");
    fs::write(
        &stub,
        format!(
            "#!/bin/sh\ncase \"$1\" in\n  -Gn|-gn) echo 'id: cannot find name for group ID 65534' >&2; exit 1;;\n  -G) printf '%s' '{all}';;\n  -g) printf '%s' '{primary}';;\n  *) echo 'stub id reads numbers only' >&2; exit 2;;\nesac\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let at = t.join("tree");
    fs::create_dir_all(at.join("sub")).unwrap();
    fs::write(at.join("sub/f"), "f\n").unwrap();
    let own = fs::symlink_metadata(&at).unwrap().gid();
    check_group(&at, own).expect("the tree holds the user's own group");
    if let Some(g) = other_groups_from(stub.as_os_str()).into_iter().next() {
        let out = Command::new("chgrp")
            .arg(g.to_string())
            .arg(at.join("sub/f"))
            .output()
            .expect("chgrp runs");
        assert!(
            out.status.success(),
            "chgrp {g}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let why = check_group(&at, own).unwrap_err();
        assert!(
            why.starts_with("the root's group did not pass to the view"),
            "{why}"
        );
    }
}

#[test]
fn every_entry_has_the_roots_group() {
    let t = TestDir::new("narrow-group");
    let (clone, head) = fixture(&t);
    let root = view_root(&t, "views");
    let want = fs::symlink_metadata(&root).unwrap().gid();
    let view = prepare(&clone, &head, &no_rules(), &root).unwrap();
    let mut paths = vec![view.clone()];
    paths.extend(listing(&view).into_iter().map(|p| view.join(p)));
    for p in paths {
        assert_eq!(
            fs::symlink_metadata(&p).unwrap().gid(),
            want,
            "{} is not of the root's group",
            p.display()
        );
    }
}

/// A root of `mode` is refused before anything is read or written, and
/// nothing is left under it.
fn refused_root(t: &TestDir, mode: u32) {
    let (clone, head) = fixture(t);
    let root = t.join("views");
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(mode)).unwrap();
    let why = prepare(&clone, &head, &no_rules(), &root).unwrap_err();
    assert!(
        !why.is_empty(),
        "a root of {mode:o} is refused without a reason"
    );
    assert!(
        listing(&root).is_empty(),
        "something was written under a refused root"
    );
}

#[test]
fn a_root_without_setgid_is_refused() {
    refused_root(&TestDir::new("narrow-root-nosgid"), 0o750);
}

#[test]
fn a_root_with_other_bits_is_refused() {
    refused_root(&TestDir::new("narrow-root-other"), 0o2755);
}

#[test]
fn a_root_with_group_write_is_refused() {
    refused_root(&TestDir::new("narrow-root-grpw"), 0o2770);
}

#[test]
fn a_missing_root_is_refused_and_not_made() {
    let t = TestDir::new("narrow-root-missing");
    let (clone, head) = fixture(&t);
    let root = t.join("views");
    assert!(prepare(&clone, &head, &no_rules(), &root).is_err());
    assert!(
        !root.exists(),
        "core made the root that belongs to bootstrap"
    );
}

#[test]
fn a_root_that_is_no_directory_is_refused() {
    let t = TestDir::new("narrow-root-file");
    let (clone, head) = fixture(&t);
    let root = t.join("views");
    fs::write(&root, "no directory\n").unwrap();
    assert!(prepare(&clone, &head, &no_rules(), &root).is_err());
    assert_eq!(
        fs::read_to_string(&root).unwrap(),
        "no directory\n",
        "the file standing where the root was named was touched"
    );
}

#[test]
fn a_kept_view_is_not_served_once_its_root_has_gone_wrong() {
    let t = TestDir::new("narrow-root-gone-wrong");
    let (clone, head) = fixture(&t);
    let root = view_root(&t, "views");
    prepare(&clone, &head, &no_rules(), &root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o750)).unwrap();
    assert!(
        prepare(&clone, &head, &no_rules(), &root).is_err(),
        "a kept view was served under a root that lost its setgid bit"
    );
}

#[test]
fn a_link_view_root_is_refused() {
    let t = TestDir::new("narrow-root-link");
    let (clone, head) = fixture(&t);
    let real = t.join("elsewhere");
    fs::create_dir_all(&real).unwrap();
    let root = t.join("views");
    symlink(&real, &root).unwrap();
    assert!(prepare(&clone, &head, &no_rules(), &root).is_err());
    assert!(
        listing(&real).is_empty(),
        "a view was written through the link root"
    );
}

#[test]
fn a_view_kept_at_the_earlier_version_is_not_served() {
    let t = TestDir::new("narrow-root-old");
    let (clone, head) = fixture(&t);
    let root = view_root(&t, "views");
    // The name a view of no added rules carried while the version of how a
    // view is made was 1: that key text, hashed as `dir` names a view by it.
    let key = format!(
        "version 1\nhops {}\nlink {}\ndefaults\n{}\nadded\n",
        HOPS,
        LINK_MAX,
        LEFT_OUT.join("\n")
    );
    let old = root.join(format!("{head}-{}", &sha256_hex(key.as_bytes())[..12]));
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("README.md"), "kept from before\n").unwrap();
    let view = prepare(&clone, &head, &no_rules(), &root).unwrap();
    assert_ne!(view, old, "a view kept at the earlier version was served");
    assert_eq!(
        fs::read_to_string(old.join("README.md")).unwrap(),
        "kept from before\n"
    );
    assert_eq!(
        fs::read_to_string(view.join("README.md")).unwrap(),
        "committed\n"
    );
}

#[test]
fn a_second_prepare_keeps_the_first_view() {
    let t = TestDir::new("narrow-again");
    let (clone, head) = fixture(&t);
    let root = view_root(&t, "views");
    let first = prepare(&clone, &head, &no_rules(), &root).unwrap();
    fs::write(first.join("README.md"), "kept as it was\n").unwrap();
    let before = listing(&root);
    let second = prepare(&clone, &head, &no_rules(), &root).unwrap();
    assert_eq!(first, second);
    assert_eq!(listing(&root), before);
    assert_eq!(
        fs::read_to_string(second.join("README.md")).unwrap(),
        "kept as it was\n"
    );
}

#[test]
fn a_kept_view_is_not_served_for_a_clone_without_its_commit() {
    let t = TestDir::new("narrow-other-clone");
    let (clone, head) = fixture(&t);
    let root = view_root(&t, "views");
    prepare(&clone, &head, &no_rules(), &root).unwrap();
    let before = listing(&root);
    let other = t.join("other");
    fs::create_dir_all(&other).unwrap();
    git_in(&other, &["init", "--quiet", "-b", "main"]);
    assert!(prepare(&other, &head, &no_rules(), &root).is_err());
    fs::remove_dir_all(&clone).unwrap();
    assert!(prepare(&clone, &head, &no_rules(), &root).is_err());
    assert_eq!(listing(&root), before, "the kept view stays as it was");
}

#[test]
fn rules_a_repository_adds_leave_out_more_in_a_view_of_their_own() {
    let t = TestDir::new("narrow-added");
    let (clone, head) = fixture(&t);
    let root = view_root(&t, "views");
    let plain = prepare(&clone, &head, &no_rules(), &root).unwrap();
    let rules = Rules::new(&["config/prod".to_string(), "*.rs".to_string()]).unwrap();
    let narrower = prepare(&clone, &head, &rules, &root).unwrap();
    assert_ne!(plain, narrower);
    assert!(plain.join("config/prod/db.toml").is_file());
    let got = listing(&narrower);
    assert!(
        !got.iter()
            .any(|p| p.starts_with("config/prod") || p.ends_with(".rs")),
        "{got:?}"
    );
    assert!(
        !got.iter().any(|p| p == "bin/a-link"),
        "a link to a left-out file goes too: {got:?}"
    );
}

#[test]
fn a_bad_or_missing_commit_leaves_nothing() {
    let t = TestDir::new("narrow-bad");
    let (clone, head) = fixture(&t);
    let root = t.join("views");
    assert!(prepare(&clone, "HEAD", &no_rules(), &root).is_err());
    assert!(prepare(&clone, &head.to_uppercase(), &no_rules(), &root).is_err());
    let missing = "0".repeat(40);
    assert!(prepare(&clone, &missing, &no_rules(), &root).is_err());
    let tree = git_in(&clone, &["rev-parse", "HEAD^{tree}"]);
    assert!(
        prepare(&clone, &tree, &no_rules(), &root).is_err(),
        "a tree is not a commit"
    );
    assert!(
        !root.exists() || listing(&root).is_empty(),
        "{:?}",
        listing(&root)
    );
}

#[test]
fn the_view_of_an_older_commit_is_that_commits_tree() {
    let t = TestDir::new("narrow-older");
    let (clone, first) = fixture(&t);
    git_in(&clone, &["rm", "--quiet", "src/a.rs"]);
    put(&clone, "new.md", "new\n");
    git_in(&clone, &["add", "new.md"]);
    git_in(&clone, &["commit", "--quiet", "-m", "two"]);
    let second = git_in(&clone, &["rev-parse", "HEAD"]);
    let root = view_root(&t, "views");
    let old = prepare(&clone, &first, &no_rules(), &root).unwrap();
    let new = prepare(&clone, &second, &no_rules(), &root).unwrap();
    assert!(old.join("src/a.rs").is_file() && !old.join("new.md").exists());
    assert!(!new.join("src/a.rs").exists() && new.join("new.md").is_file());
    assert!(
        !new.join("bin/a-link").exists(),
        "its target is gone at the second commit"
    );
}

#[test]
fn a_replaced_object_in_the_clone_is_not_read() {
    let t = TestDir::new("narrow-replace");
    let (clone, head) = fixture(&t);
    let committed = git_in(&clone, &["rev-parse", "HEAD:README.md"]);
    put(&t, "other", "replaced\n");
    let other = git_in(
        &clone,
        &["hash-object", "-w", &t.join("other").display().to_string()],
    );
    git_in(&clone, &["replace", &committed, &other]);
    let view = prepare(&clone, &head, &no_rules(), &view_root(&t, "views")).unwrap();
    assert_eq!(
        fs::read_to_string(view.join("README.md")).unwrap(),
        "committed\n"
    );
}

#[test]
fn a_link_target_longer_than_the_most_is_left_out() {
    let t = TestDir::new("narrow-long");
    let (clone, _) = fixture(&t);
    let mut added = Vec::new();
    for (name, n) in [("long-link", 2045), ("short-link", 2043)] {
        // `./` n times and the name: 4099 bytes, over the most, or 4095.
        put(&t, name, &format!("{}README.md", "./".repeat(n)));
        let blob = git_in(
            &clone,
            &["hash-object", "-w", &t.join(name).display().to_string()],
        );
        let info = format!("120000,{blob},{name}");
        git_in(&clone, &["update-index", "--add", "--cacheinfo", &info]);
        added.push(name);
    }
    git_in(&clone, &["commit", "--quiet", "-m", "links"]);
    let head = git_in(&clone, &["rev-parse", "HEAD"]);
    let view = prepare(&clone, &head, &no_rules(), &view_root(&t, "views")).unwrap();
    assert_eq!(added, ["long-link", "short-link"]);
    assert!(!view.join("long-link").exists());
    assert_eq!(
        fs::read_to_string(view.join("short-link")).unwrap(),
        "committed\n"
    );
}

/// The view a repository's `[plugin]` table makes and the core's answers
/// to a run's `git.*` calls leave out the same paths.
#[test]
fn the_view_and_every_git_answer_leave_out_the_tables_paths() {
    use tehas_core::plugin::{channel, gitcall};
    let t = TestDir::new("narrow-tables");
    let clone = t.join("clone");
    fs::create_dir_all(&clone).unwrap();
    git_in(&clone, &["init", "--quiet", "-b", "main"]);
    put(&clone, "README.md", "read\n");
    put(&clone, "src/a.rs", "fn a() {}\n");
    symlink("README.md", clone.join("readme-link")).unwrap();
    put(&clone, "config/prod/db.toml", "password = 1\n");
    put(&clone, "config/dev/db.toml", "password = 2\n");
    put(&clone, ".env", "SECRET=1\n");
    put(
        &clone,
        "tehas.toml",
        "[plugin]\nleft-out = [\"config/prod\"]\n",
    );
    git_in(&clone, &["add", "-A"]);
    git_in(&clone, &["commit", "--quiet", "-m", "one"]);
    let head = git_in(&clone, &["rev-parse", "HEAD"]);
    let rules = narrow::repository_rules(&clone, &head).expect("the table of the run's commit");
    assert_eq!(
        rules.key(),
        Rules::new(&["config/prod".to_string()]).unwrap().key()
    );
    let view = prepare(&clone, &head, &rules, &view_root(&t, "views")).unwrap();
    let mut view_files: Vec<String> = listing(&view)
        .into_iter()
        .filter(|p| view.join(p).is_file())
        .collect();
    view_files.sort();
    let request = channel::Request::Files {
        rev: "HEAD".to_string(),
    };
    let mut listed = match gitcall::respond(&clone, &head, &rules, &request) {
        channel::Reply::Answer(channel::Answer::Paths(p)) => p,
        other => panic!("git.files answered {other:?}"),
    };
    listed.sort();
    assert!(
        view_files.iter().any(|p| p == "README.md"),
        "{view_files:?}"
    );
    assert!(
        view_files.iter().any(|p| p == "readme-link"),
        "{view_files:?}"
    );
    assert_eq!(
        view_files, listed,
        "the view and the file answer leave out the same paths"
    );
    assert!(
        !view_files
            .iter()
            .any(|p| p.starts_with("config/prod/") || p == ".env"),
        "{view_files:?}"
    );
    let all = listing(&view);
    assert!(all.iter().any(|p| p == "config"), "config stays: {all:?}");
    assert!(
        all.iter().any(|p| p == "config/dev"),
        "its dev tree stays: {all:?}"
    );
    assert!(
        !all.iter().any(|p| p == "config/prod"),
        "its prod tree does not: {all:?}"
    );
}

/// A commit that is no commit id shows quoted, escaped and cut.
#[test]
fn a_bad_commit_is_shown_cut() {
    let t = TestDir::new("narrow-bad-commit");
    let why = prepare(
        &t.join("clone"),
        &format!("\u{1b}[2J\u{202e}{}\u{200b}", "x".repeat(200)),
        &no_rules(),
        &t.join("views"),
    )
    .unwrap_err();
    assert_eq!(super::super::unruly(&why), None);
}

/// A product's commit of a few kilobytes that names a folder over and over.
#[test]
fn a_commit_that_lists_without_end_makes_no_view() {
    use super::super::prepare::tests::{many_named, Planted};
    let p = Planted::new("narrow-bomb", many_named);
    let repo = p.home.join("plugins/floorplan/repo.git");
    let root = view_root(&p.home, "views");
    let why = prepare(&repo, &p.commit, &no_rules(), &root).unwrap_err();
    assert!(why.contains("too many files to list"), "{why}");
}
