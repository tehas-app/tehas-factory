use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};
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

#[test]
fn the_view_holds_the_tracked_files_at_the_commit_and_nothing_else() {
    let t = TestDir::new("narrow-view");
    let (clone, head) = fixture(&t);
    let root = t.join("views");
    let view = prepare(&clone, &head, &no_rules(), &root).unwrap();
    assert_eq!(view, dir(&root, &head, &no_rules()));
    assert_eq!(
        listing(&view),
        vec![
            ".gitignore",
            "README.md",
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
    let view = prepare(&clone, &head, &no_rules(), &t.join("views")).unwrap();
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
    assert_eq!(mode("src"), 0o2750);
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
fn the_view_has_no_other_bits_and_keeps_its_group() {
    if std::env::var_os("TEHAS_UMASK_ZERO").is_none() {
        // The body runs again with the umask cleared, so a mode the code
        // leaves to the umask shows the other bits it then holds.
        let exe = std::env::current_exe().expect("the test binary");
        let out = Command::new("/bin/sh")
            .arg("-c")
            .arg("umask 000; exec \"$@\"")
            .arg("sh")
            .arg(&exe)
            .arg("plugin::narrow::tests::the_view_has_no_other_bits_and_keeps_its_group")
            .arg("--exact")
            .arg("--nocapture")
            .env("TEHAS_UMASK_ZERO", "1")
            .output()
            .expect("the shell runs");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            text.contains("test result: ok. 1 passed"),
            "the body under umask 0 did not pass: {text}"
        );
        return;
    }
    let t = TestDir::new("narrow-modes");
    let (clone, head) = fixture(&t);
    let root = t.join("views");
    let view = prepare(&clone, &head, &no_rules(), &root).unwrap();
    assert_eq!(
        fs::metadata(&root).unwrap().permissions().mode() & 0o7777,
        0o2750,
        "the view root"
    );
    for (p, mode) in modes(&view) {
        assert_eq!(mode & 0o007, 0, "{p} leaves a bit to other");
        assert_eq!(mode & 0o020, 0, "{p} is writable by its group");
        let is_dir = p == "." || view.join(&p).is_dir();
        if is_dir {
            assert_eq!(mode, 0o2750, "{p} is no view directory mode: {mode:o}");
        } else {
            assert!(
                mode == 0o640 || mode == 0o750,
                "{p} is no view file mode: {mode:o}"
            );
        }
    }
}

#[test]
fn a_wider_view_root_is_narrowed() {
    let t = TestDir::new("narrow-root-wide");
    let (clone, head) = fixture(&t);
    let root = t.join("views");
    fs::create_dir_all(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o777)).unwrap();
    prepare(&clone, &head, &no_rules(), &root).unwrap();
    assert_eq!(
        fs::metadata(&root).unwrap().permissions().mode() & 0o7777,
        0o2750,
        "a root wider than the view was left wide"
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
    let root = t.join("views");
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
    let root = t.join("views");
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
    let root = t.join("views");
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
    let root = t.join("views");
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
    let root = t.join("views");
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
    let view = prepare(&clone, &head, &no_rules(), &t.join("views")).unwrap();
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
    let view = prepare(&clone, &head, &no_rules(), &t.join("views")).unwrap();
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
    let view = prepare(&clone, &head, &rules, &t.join("views")).unwrap();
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
