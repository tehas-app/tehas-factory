//! What a finish makes of the files of a branch, under a git config of the host
//! that holds filters and merge drivers. Each program of that config leaves a mark
//! and does no more.

use super::*;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

/// The host's git, with a home and a system config of the case's own.
fn host(w: &World, config: &str, system: &str) -> Live {
    let home = w.dir.join("own-home");
    fs::create_dir_all(&home).unwrap();
    let user = "[user]\nname = t\nemail = t@invalid\n";
    fs::write(home.join(".gitconfig"), format!("{user}{config}")).unwrap();
    fs::write(home.join("system"), system).unwrap();
    let script = w.dir.join("own-git");
    let text = format!(
        "#!/bin/sh\nunset XDG_CONFIG_HOME GIT_CONFIG_NOSYSTEM\nexport HOME='{0}' GIT_CONFIG_SYSTEM='{0}/system'\nexec '{1}' \"$@\"\n",
        home.display(),
        git_program()
    );
    write_exe(&script, text).unwrap();
    Live::aimed_at(&script)
}

/// A program that leaves the mark `name` and then does `then`, as a value of a
/// config.
fn mark(w: &World, name: &str, then: &str) -> String {
    let file = w.dir.join(format!("RAN-{name}"));
    format!("\"touch '{}'; {then}\"", file.display())
}

/// The programs that left a mark.
fn ran(w: &World) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(&*w.dir)
        .unwrap()
        .flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_prefix("RAN-")?.to_string()))
        .collect();
    names.sort();
    names
}

fn none() -> Vec<String> {
    Vec::new()
}

/// A file of the branch the run pushed.
fn pushed(w: &World, name: &str) -> String {
    let name = format!("finish/issue-7:{name}");
    let out = git_command()
        .arg("--git-dir")
        .arg(&w.origin)
        .args(["show", &name])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A filter whose two programs each leave a mark.
fn filter(w: &World, section: &str, name: &str) -> String {
    let (clean, smudge) = (format!("{name}-clean"), format!("{name}-smudge"));
    format!(
        "[filter \"{section}\"]\nclean = {}\nsmudge = {}\n",
        mark(w, &clean, "cat"),
        mark(w, &smudge, "cat")
    )
}

/// The host's config with a filter in every place and under every kind of name,
/// and the attributes of a branch that asks for each.
fn filters(w: &World) -> (String, String, String) {
    let file = |name: &str, text: String| {
        let p = w.dir.join(name);
        fs::write(&p, text).unwrap();
        p.display().to_string()
    };
    let mut config = [
        filter(w, "plain", "plain"),
        filter(w, "a=b", "equals"),
        filter(w, "q\\\"\\\\.x", "quote"),
    ]
    .concat();
    let included = file("included", filter(w, "included", "included"));
    config += &format!("[include]\npath = {included}\n");
    for (condition, name) in [
        ("gitdir:**/repo/.git", "gitdir"),
        ("hasconfig:remote.*.url:**/origin.git", "remote"),
    ] {
        let of = file(name, filter(w, name, name));
        config += &format!("[includeIf \"{condition}\"]\npath = {of}\n");
    }
    let system = filter(w, "system", "system");
    let attributes = [
        "plain", "a=b", "q\"\\.x", "included", "gitdir", "remote", "system", "nowhere",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| format!("f{i}.txt filter={name}\n"))
    .collect();
    (config, system, attributes)
}

#[test]
fn a_finish_takes_each_file_as_it_was_committed() {
    for dirty in [false, true] {
        let w = World::new("filters");
        let (config, system, attributes) = filters(&w);
        let names: Vec<String> = (0..8).map(|i| format!("f{i}.txt")).collect();
        let mut files = vec![(".gitattributes", attributes.as_str())];
        files.extend(names.iter().map(|n| (n.as_str(), "x\n")));
        w.kept("feature/issue-7-x", &files);
        w.remote_commit("later.md", "later\n", "later");
        if dirty {
            fs::write(w.workspace.join("f0.txt"), "y\n").unwrap();
        }
        let mut h = host(&w, &config, &system);
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        assert_eq!(ran(&w), none(), "{}", got.why);
        assert_eq!(got.why.contains("never committed"), dirty, "{}", got.why);
        assert_eq!(w.remote_has("finish/issue-7"), !dirty, "{}", got.why);
        assert_eq!(w.left(), none());
    }
}

/// Also under a filter that stays up for many files, and one that the config calls
/// required.
#[test]
fn a_finish_takes_each_file_as_it_was_committed_whatever_the_config_requires() {
    for key in ["process", "clean", "smudge"] {
        let w = World::new("required");
        let attributes = "*.txt filter=long\n";
        w.kept(
            "feature/issue-7-x",
            &[(".gitattributes", attributes), ("a.txt", "x\n")],
        );
        let program = mark(&w, key, "exit 1");
        let config = format!("[filter \"long\"]\n{key} = {program}\nrequired = true\n");
        let got = finish(&w.plan(), &mut host(&w, &config, ""), &mut w.ports());
        assert_eq!(ran(&w), none(), "{key}: {}", got.why);
        assert_eq!(got.why, "", "{key}");
    }
}

/// Eight lines, of which the first and the last are given.
fn lines(first: &str, last: &str) -> String {
    format!("{first}\n1\n2\n3\n4\n5\n6\n{last}\n")
}

/// The kept workspace changes the last line of `m.txt`, main then its first,
/// and with `clash` both change the first.
fn both_change(w: &World, attributes: &str, clash: bool) {
    w.remote_commit("m.txt", &lines("a", "z"), "base");
    let ours = lines(if clash { "ours" } else { "a" }, "ours");
    w.kept(
        "feature/issue-7-x",
        &[(".gitattributes", attributes), ("m.txt", &ours)],
    );
    w.remote_commit("m.txt", &lines("theirs", "z"), "later");
}

#[test]
fn a_finish_merges_by_lines_and_both_sides_stay() {
    for (attributes, more) in [
        ("m.txt merge=mark\n", ""),
        ("m.txt merge=a=b\n", ""),
        ("m.txt merge=nowhere\n", ""),
        // The driver of a file that no attribute names.
        ("other merge=mark\n", "[merge]\ndefault = mark\n"),
    ] {
        for clash in [false, true] {
            let w = World::new("drivers");
            both_change(&w, attributes, clash);
            let driver = mark(&w, "driver", "exit 0");
            let config = format!(
                "[merge \"mark\"]\ndriver = {driver}\n[merge \"a=b\"]\ndriver = {driver}\n{more}"
            );
            let mut h = host(&w, &config, "");
            let got = finish(&w.plan(), &mut h, &mut w.ports());
            assert_eq!(ran(&w), none(), "{attributes}");
            if clash {
                assert_eq!(got.why, "the rebase onto origin/main conflicts");
                assert!(!w.remote_has("finish/issue-7"));
            } else {
                assert_eq!(got.why, "", "{attributes}");
                assert_eq!(pushed(&w, "m.txt"), lines("theirs", "ours"), "{attributes}");
            }
        }
    }
}

#[test]
fn a_finish_is_the_same_under_a_config_that_shows_diffs_its_own_way() {
    for clash in [false, true] {
        for backend in ["merge", "apply"] {
            let w = World::new("diffs");
            both_change(&w, "*.txt diff=mark\n", clash);
            let config = format!(
                "[diff]\nexternal = {}\n[diff \"mark\"]\ntextconv = {}\ncommand = {}\n[rebase]\nstat = true\nbackend = {backend}\n",
                mark(&w, "external", "exit 0"),
                mark(&w, "textconv", "cat"),
                mark(&w, "command", "exit 0"),
            );
            let mut h = host(&w, &config, "");
            let got = finish(&w.plan(), &mut h, &mut w.ports());
            assert_eq!(ran(&w), none(), "{backend}");
            assert_eq!(got.why.is_empty(), !clash, "{}", got.why);
        }
    }
}

#[test]
fn line_ends_and_a_union_merge_are_what_the_project_says() {
    let w = World::new("line-ends");
    w.remote_commit(".gitattributes", "*.bat text eol=crlf\n", "attributes");
    w.remote_commit("run.bat", "a\nb\n", "bat");
    w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
    let there = fs::read(w.workspace.join("run.bat")).unwrap();
    assert_eq!(there, b"a\r\nb\r\n");
    w.remote_commit("later.md", "later\n", "later");
    let got = finish(&w.plan(), &mut host(&w, "", ""), &mut w.ports());
    assert_eq!(got.why, "");
    assert_eq!(pushed(&w, "run.bat"), "a\nb\n");

    // Also where the host's config gives that name a driver of its own.
    for named in [false, true] {
        let w = World::new("union");
        w.remote_commit(".gitattributes", "CHANGES merge=union\n", "attributes");
        w.remote_commit("CHANGES", "one\n", "changes");
        w.kept("feature/issue-7-x", &[("CHANGES", "one\nours\n")]);
        w.remote_commit("CHANGES", "one\ntheirs\n", "later");
        let driver = format!(
            "[merge \"union\"]\ndriver = {}\n",
            mark(&w, "driver", "exit 0")
        );
        let mut h = host(&w, if named { &driver } else { "" }, "");
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        assert_eq!(got.why, "");
        assert_eq!(ran(&w), none());
        assert_eq!(pushed(&w, "CHANGES"), "one\ntheirs\nours\n");
    }
}

const TRACKED: &str = "*.bin filter=lfs diff=lfs merge=lfs -text\n";
const OLD: &str = "the old file of main\n";
const NEW: &str = "the new file of the cycle\n";

fn oid(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let sum = Sha256::digest(text.as_bytes());
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

fn pointer(text: &str) -> String {
    format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize {}\n",
        oid(text),
        text.len()
    )
}

/// Where the workspace's git-lfs keeps a file.
fn stored(w: &World, text: &str) -> PathBuf {
    let oid = oid(text);
    let objects = w.workspace.join(".git/lfs/objects");
    objects.join(&oid[..2]).join(&oid[2..4]).join(oid)
}

/// The config of a host with a filter in the place of git-lfs, which keeps to
/// its pointers: a file becomes its pointer, and a pointer stays one.
fn with_lfs(w: &World) -> String {
    let clean = w.dir.join("clean");
    let text = format!(
        "#!/bin/sh\ntouch '{0}/RAN-lfs-clean'\nf='{0}/cleaned'\ncat >\"$f\"\ncase $(head -c 16 \"$f\") in\n'version https://') cat \"$f\";;\n*) printf 'version https://git-lfs.github.com/spec/v1\\noid sha256:%s\\nsize %s\\n' \"$(sha256sum <\"$f\" | cut -c1-64)\" \"$(wc -c <\"$f\")\";;\nesac\n",
        w.dir.display()
    );
    write_exe(&clean, text).unwrap();
    format!(
        "[filter \"lfs\"]\nclean = '{}'\nsmudge = {}\nrequired = true\n",
        clean.display(),
        mark(w, "lfs-smudge", "exit 1")
    )
}

/// main keeps `*.bin` with git-lfs and has one such file; the branch adds
/// `files`. The workspace holds the real files, as git-lfs lays them out there.
fn lfs_world(w: &World, files: &[(&str, &str)]) {
    w.remote_commit(".gitattributes", TRACKED, "track");
    w.remote_commit("old.bin", &pointer(OLD), "old");
    w.kept("feature/issue-7-x", files);
    for text in [OLD, NEW] {
        let at = stored(w, text);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    for (name, text) in [("old.bin", OLD), ("new.bin", NEW)] {
        if w.workspace.join(name).exists() {
            fs::write(w.workspace.join(name), text).unwrap();
        }
    }
    w.remote_commit("later.md", "later\n", "later");
}

#[test]
fn a_project_with_git_lfs_is_finished_as_any_other() {
    let w = World::new("lfs");
    lfs_world(&w, &[("a.txt", "x\n")]);
    let mut h = host(&w, &with_lfs(&w), "");
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "");
    assert_eq!(pushed(&w, "old.bin"), pointer(OLD));
    // The read of the workspace asked for the pointers, and no call for a file.
    assert_eq!(ran(&w), ["lfs-clean"]);
    // A file changed since the commit is still work nobody committed.
    let w = World::new("lfs-dirty");
    lfs_world(&w, &[("a.txt", "x\n")]);
    fs::write(w.workspace.join("old.bin"), "changed\n").unwrap();
    let mut h = host(&w, &with_lfs(&w), "");
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(got.why.contains("never committed"), "{}", got.why);
}

#[test]
fn a_branch_that_brings_a_file_of_git_lfs_is_not_finished() {
    let plain = pointer(NEW);
    let odd = |text: &str| text.as_bytes().to_vec();
    let (head, tail) = plain.split_once("oid").unwrap();
    let ext = format!("ext-0-x sha256:{}\n", oid(NEW));
    for new in [
        odd(&plain),
        odd(&format!("{ext}{plain}")),
        [
            head.as_bytes(),
            b"ext-0-x\xff sha256:00\noid",
            tail.as_bytes(),
        ]
        .concat(),
        odd(&(plain.clone() + &"\n".repeat(3000))),
        // git-lfs reads the first 1024 bytes and does not see the last line.
        odd(&(plain.clone() + &"\n".repeat(1000) + "and more\n")),
    ] {
        let w = World::new("lfs-new");
        lfs_world(&w, &[("a.txt", "x\n")]);
        also(&w, OsStr::new("new.dat"), &new);
        let mut h = host(&w, &with_lfs(&w), "");
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        let want = "the branch brings 1 new file(s) kept with git-lfs: `new.dat`. tehas sends no such file, so a person has to send them and open the pull request by hand. The workspace stays";
        assert_eq!(got.why, want);
        assert!(!w.remote_has("finish/issue-7"));
        assert!(w.workspace.join("new.dat").exists());
        assert_eq!(w.left(), none());
    }
}

/// The pointer counts in whichever commit of the branch it is, and a name is
/// text of the cycle's.
#[test]
fn a_file_of_git_lfs_counts_in_every_commit_and_its_name_is_only_shown() {
    let w = World::new("lfs-names");
    let marker = format!("{} `x`\n.bin", crate::relay::MARKER);
    assert!(tehas_core::text::has_marker(&marker));
    let (first, second) = (pointer("1"), pointer("2"));
    lfs_world(&w, &[(&marker, &first), ("gone.bin", &second)]);
    git_in(&w.workspace, &["rm", "-q", "gone.bin"]);
    git_in(&w.workspace, &["commit", "-qm", "without it"]);
    let mut h = host(&w, &with_lfs(&w), "");
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(got.why.contains("brings 2 new file(s)"), "{}", got.why);
    assert!(got.why.contains("`gone.bin`"), "{}", got.why);
    assert!(!tehas_core::text::has_marker(&got.why), "{}", got.why);
    assert!(!got.why.contains('\n'), "{}", got.why);
}

/// The file `name` with `text`, in a commit of the workspace.
fn also(w: &World, name: &OsStr, text: &[u8]) {
    fs::write(w.workspace.join(name), text).unwrap();
    let mut add = git_command();
    add.arg("-C").arg(&w.workspace).arg("add").arg(name);
    assert!(add.status().unwrap().success());
    git_in(&w.workspace, &["commit", "-qm", "one more"]);
}

#[test]
fn what_git_lfs_would_copy_has_room_on_the_disk() {
    let w = World::new("lfs-copies");
    lfs_world(&w, &[("new.bin", &pointer(NEW))]);
    // A file with nothing in it, as long as no disk has room for.
    let huge = fs::File::create(w.workspace.join("new.bin")).unwrap();
    huge.set_len(1 << 43).unwrap();
    let got = finish(&w.plan(), &mut host(&w, &with_lfs(&w), ""), &mut w.ports());
    assert!(got.why.contains("would copy 8388608 MiB"), "{}", got.why);
    assert_eq!(ran(&w), none());
    assert_eq!(w.left(), none());
}

/// A filter in the place of git-lfs that reads no file to its end.
fn short_lfs(w: &World) -> String {
    let clean = mark(w, "lfs-clean", "head -c 200");
    format!("[filter \"lfs\"]\nclean = {clean}\n")
}

#[test]
fn a_file_whose_name_is_no_text_counts_for_what_git_lfs_would_copy() {
    let w = World::new("lfs-name");
    lfs_world(&w, &[("a.txt", "x\n")]);
    let name = OsStr::from_bytes(b"x\xff.bin");
    also(&w, name, pointer(OLD).as_bytes());
    let huge = fs::File::create(w.workspace.join(name)).unwrap();
    huge.set_len(1 << 43).unwrap();
    let got = finish(&w.plan(), &mut host(&w, &short_lfs(&w), ""), &mut w.ports());
    assert!(got.why.contains("would copy 8388608 MiB"), "{}", got.why);
    assert_eq!(ran(&w), none());
}

#[test]
fn a_file_that_cannot_be_read_is_no_file_of_no_size() {
    let w = World::new("lfs-unread");
    lfs_world(&w, &[("a.txt", "x\n")]);
    fs::create_dir(w.workspace.join("d")).unwrap();
    also(&w, OsStr::new("d/x.bin"), pointer(OLD).as_bytes());
    fs::remove_dir_all(w.workspace.join("d")).unwrap();
    std::os::unix::fs::symlink("d", w.workspace.join("d")).unwrap();
    let got = finish(&w.plan(), &mut host(&w, &short_lfs(&w), ""), &mut w.ports());
    assert!(got.why.contains("could not be read: "), "{}", got.why);
    assert_eq!(ran(&w), none());
    // One that is gone is no more than that.
    fs::remove_file(w.workspace.join("d")).unwrap();
    let got = finish(&w.plan(), &mut host(&w, &with_lfs(&w), ""), &mut w.ports());
    assert!(got.why.contains("never committed"), "{}", got.why);
}

/// The host of a run, and what a case sees of each call: its verb, whether it had
/// a limit, whether it changed the run's folder, and the most the folder held.
/// The limits are those of the run, one for each call that has one.
struct Seen {
    live: Live,
    calls: Vec<(String, bool, bool)>,
    most: u64,
    limits: Vec<u64>,
    /// The room that the calls of a verb get in place of the run's.
    shrunk: Option<(&'static str, Room)>,
}

impl Seen {
    fn of(live: Live) -> Seen {
        Seen {
            live,
            calls: vec![],
            most: 0,
            limits: vec![],
            shrunk: None,
        }
    }
}

/// Each file and folder below `dir`, with its size and when it was written.
fn all_of(dir: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let (mut todo, mut all) = (vec![dir.to_path_buf()], vec![]);
    while let Some(at) = todo.pop() {
        for e in fs::read_dir(at).unwrap().flatten() {
            let of = e.metadata().unwrap();
            if of.is_dir() {
                todo.push(e.path());
            }
            all.push((e.path(), of.len(), of.modified().unwrap()));
        }
    }
    all.sort();
    all
}

impl Host for Seen {
    fn run(&mut self, program: &str, args: &[String], dir: &Path, call: Call) -> Done {
        const VERBS: [&str; 16] = [
            "config",
            "init",
            "fetch",
            "remote",
            "for-each-ref",
            "rev-parse",
            "rev-list",
            "ls-remote",
            "reset",
            "status",
            "checkout",
            "merge",
            "write-tree",
            "ls-files",
            "rebase",
            "push",
        ];
        let verb = args.iter().find(|a| VERBS.contains(&a.as_str()));
        let verb = verb.unwrap_or_else(|| panic!("{args:?}")).clone();
        let folder = dir.parent().unwrap();
        let before = all_of(folder);
        let mut small = Limit::new(folder, Room::OWN);
        if let Call::Writes(limit) = call {
            self.limits.push(limit.most().bytes);
        }
        let call = match (call, self.shrunk) {
            (Call::Writes(_), Some((of, room))) if of == verb => {
                small.grant(room);
                Call::Writes(&small)
            }
            _ => call,
        };
        let done = self.live.run(program, args, dir, call);
        let after = all_of(folder);
        self.most = self.most.max(after.iter().map(|f| f.1).sum());
        let writes = matches!(call, Call::Writes(_));
        self.calls.push((verb, writes, before != after));
        done
    }

    fn holders(&mut self, _workspace: &Path) -> Done {
        nobody()
    }

    fn unready(&mut self) -> Option<String> {
        self.live.unready()
    }

    fn sender(&self, workspace: &Path) -> String {
        self.live.sender(workspace)
    }

    fn end_sender(&mut self) {
        self.live.end_sender();
    }

    fn clean(&mut self, dir: &Path) {
        self.live.clean(dir)
    }

    fn stop(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.live.stop()
    }
}

/// What a finish asks of git, each with a limit unless it changes nothing.
#[test]
fn every_call_that_writes_has_the_limit_of_the_run() {
    let w = World::new("calls");
    lfs_world(&w, &[("a.txt", "x\n")]);
    let mut h = Seen::of(host(&w, &with_lfs(&w), ""));
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "");
    for (verb, limited, wrote) in &h.calls {
        assert!(*limited || !*wrote, "{verb} writes and has no limit");
    }
    let mut limited: Vec<&str> = h.calls.iter().filter(|c| c.1).map(|c| &c.0[..]).collect();
    limited.dedup();
    let want = [
        "init", "fetch", "remote", "fetch", "reset", "status", "checkout", "rebase", "push",
    ];
    assert_eq!(limited, want);
    // From the status on it is one limit, whatever has been written since.
    let (before, last) = h.limits.split_at(h.limits.len() - 4);
    assert!(last.iter().all(|l| *l == last[0]), "{last:?}");
    // The status has room for the copies that git-lfs makes for it.
    assert_eq!(last[0] - before.last().unwrap(), OLD.len() as u64);
    // And each of them ends the run when the folder is full.
    for verb in want {
        let w = World::new("full");
        w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
        w.remote_commit("later.md", "later\n", "later");
        let mut h = Seen::of(host(&w, "", ""));
        let room = Room {
            entries: 0,
            bytes: 0,
        };
        h.shrunk = Some((verb, room));
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        // A status writes the index again, as long as before.
        let (full, grows) = (got.why.starts_with(FULL), verb != "status");
        assert_eq!(full, grows, "{verb}: {}", got.why);
        // The remote may have taken a push that was ended.
        let may = got
            .why
            .contains("; finish/issue-7 may stand on the remote: ");
        assert_eq!(may, verb == "push", "{verb}: {}", got.why);
        assert_eq!(h.calls.last().unwrap().0 == verb, grows, "{verb}");
        assert_eq!(w.left(), none());
    }
}

const FULL: &str = "what git writes for the branch is more than a run has room for";

#[test]
fn the_pack_of_a_fetch_is_made_with_git_s_own_numbers() {
    let w = World::new("sender");
    w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
    let ws = &w.workspace;
    for i in 0..3u64 {
        let zeros = fs::File::create(ws.join(format!("z{i}"))).unwrap();
        zeros.set_len((200 << 20) + i).unwrap();
    }
    git_in(ws, &["add", "-A"]);
    git_in(ws, &["commit", "-qm", "z"]);
    git_in(ws, &["rm", "-q", "z0", "z1", "z2"]);
    git_in(ws, &["commit", "-qm", "no z"]);
    for (name, value) in [
        ("pack.window", "0"),
        ("pack.compression", "0"),
        ("core.compression", "0"),
        ("core.bigFileThreshold", "1"),
    ] {
        git_in(ws, &["config", name, value]);
    }
    let mut h = Seen::of(host(&w, "", ""));
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    let want = "a commit of the branch is too large";
    assert!(got.why.starts_with(want), "{}", got.why);
    assert!(h.most < 20 << 20, "{} MiB", h.most >> 20);
}

/// The settings of `ws` name another repository for the objects that `ws` misses.
/// The file that is there once somebody asked it for one.
pub(super) fn names_another(ws: &Path, dir: &Path) -> PathBuf {
    let (other, asked) = (dir.join("lender").display().to_string(), dir.join("LENT"));
    git(&["clone", "-q", "--bare", &ws.display().to_string(), &other]);
    let lends = format!("touch '{}'; git-upload-pack", asked.display());
    for (name, value) in [
        ("core.repositoryformatversion", "1"),
        ("extensions.partialClone", "other"),
        ("remote.other.url", &other),
        ("remote.other.uploadpack", &lends),
        ("remote.other.promisor", "true"),
        ("protocol.file.allow", "always"),
    ] {
        git_in(ws, &["config", name, value]);
    }
    asked
}

/// The workspace is all that is read of it, on a host that lets git fetch what is
/// missing too.
#[test]
fn a_workspace_that_misses_an_object_is_not_finished() {
    for whole in [true, false] {
        let w = World::new("lazy");
        w.kept("feature/issue-7-x", &[("private.txt", "private\n")]);
        let ws = &w.workspace;
        names_another(ws, &w.dir);
        let id = git_in(ws, &["rev-parse", "HEAD:private.txt"]);
        if !whole {
            fs::remove_file(ws.join(".git/objects").join(&id[..2]).join(&id[2..])).unwrap();
        }
        let script = w.dir.join("lazy-git");
        let text = format!(
            "#!/bin/sh\nexport GIT_NO_LAZY_FETCH=0\nexec '{}' \"$@\"\n",
            git_program()
        );
        write_exe(&script, text).unwrap();
        let mut h = w.host();
        h.git = script.display().to_string();
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        assert_eq!(got.why.is_empty(), whole, "{}", got.why);
        assert_eq!(w.remote_has("finish/issue-7"), whole);
    }
}

/// From one call on, each in its turn, a file is gone from the run's repository, and
/// git would ask another one for it. None is asked.
#[test]
fn no_call_of_a_run_asks_another_repository_for_an_object() {
    // The reads between two of these run on the host's own git and meet it as well.
    const VERBS: [&str; 7] = [
        "reset",
        "status",
        "rev-list",
        "ls-remote",
        "checkout",
        "rebase",
        "push",
    ];
    for verb in VERBS {
        let w = World::new("lent");
        w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
        w.remote_commit("other.md", "later\n", "later");
        let ws = &w.workspace;
        let asked = names_another(ws, &w.dir);
        let id = git_in(ws, &["rev-parse", "HEAD:a.txt"]);
        let file = format!(".git/objects/{}/{}", &id[..2], &id[2..]);
        let (script, met) = (w.dir.join("lent-git"), w.dir.join("met"));
        let text = format!(
            r#"#!/bin/sh
unset XDG_CONFIG_HOME
export GIT_NO_LAZY_FETCH=0 HOME=/nonexistent
case " $* " in
  *" {verb} "*)
    if [ ! -e '{met}' ] && [ -d '{works}'/widget-7.finish.*/repo/.git/objects/pack ]; then
      cd '{works}'/widget-7.finish.*/repo || exit 9
      mv .git/objects/pack ../packs && mkdir .git/objects/pack
      for pack in ../packs/*.pack; do '{git}' unpack-objects -q <"$pack" || exit 9; done
      rm -r ../packs {file} && touch '{met}'
    fi ;;
esac
exec '{git}' "$@"
"#,
            met = met.display(),
            works = w.home.join("work").display(),
            git = git_program(),
        );
        write_exe(&script, text).unwrap();
        let got = finish(&w.plan(), &mut Live::aimed_at(&script), &mut w.ports());
        // A call that never came to the file proves nothing.
        assert!(met.exists(), "{verb}: {}", got.why);
        assert!(!asked.exists(), "{verb}: {}", got.why);
        assert!(!got.why.is_empty(), "{verb}");
        assert!(!w.remote_has("finish/issue-7"), "{verb}");
        // The workspace itself, with the same file gone, does ask.
        fs::remove_file(ws.join(&file)).unwrap();
        git_in(ws, &["cat-file", "blob", &id]);
        assert!(asked.exists(), "{verb}");
    }
}

#[test]
fn a_checkout_has_the_limit_of_the_run_while_it_writes() {
    let w = World::new("longer");
    w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
    let ids = "$Id$".repeat(1 << 20) + "\n";
    for i in 0..4 {
        also(&w, OsStr::new(&format!("big{i}")), ids.as_bytes());
    }
    let attributes = b"big* ident working-tree-encoding=UTF-32\n";
    also(&w, OsStr::new(".gitattributes"), attributes);
    git_in(&w.workspace, &["checkout", "-q", "--detach", "origin/main"]);
    let mut h = Seen::of(host(&w, "", ""));
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(got.why.starts_with(FULL), "{}", got.why);
    assert_eq!(h.calls.last().unwrap().0, "checkout");
    assert_eq!(w.left(), none());
}

#[test]
fn what_comes_from_the_workspace_stays_in_its_pack() {
    let w = World::new("unpacked");
    w.kept("feature/issue-7-x", &[("a.txt", &lines("a", "z"))]);
    let mut h = Seen::of(host(&w, "", ""));
    for i in 0..20 {
        also(&w, OsStr::new("a.txt"), format!("{i}\n").as_bytes());
    }
    // A folder with room for a pack and not for 60 objects one by one.
    let room = Room {
        entries: 40,
        bytes: 1 << 20,
    };
    h.shrunk = Some(("fetch", room));
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "");
}

/// A file that both sides changed is written anew for each commit of the branch.
#[test]
fn a_rebase_has_a_bound_over_all_of_its_commits() {
    use sha2::{Digest, Sha256};
    let sums = |n: u32| format!("{:x}\n", Sha256::digest(n.to_le_bytes()));
    let text: String = (0..4000).map(sums).collect();
    for room in [None, Some((1000, 1 << 20)), Some((20, 1 << 30))] {
        let w = World::new("rebase-sum");
        w.remote_commit("m.txt", &text, "base");
        w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
        for i in 0..12 {
            let changed = format!("{text}{i}\n");
            also(&w, OsStr::new("m.txt"), changed.as_bytes());
        }
        w.remote_commit("m.txt", &format!("theirs\n{text}"), "later");
        let mut h = Seen::of(host(&w, "", ""));
        h.shrunk = room.map(|(entries, bytes)| ("rebase", Room { entries, bytes }));
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        assert_eq!(got.why.starts_with(FULL), room.is_some(), "{}", got.why);
        assert_eq!(w.remote_has("finish/issue-7"), room.is_none());
        assert_eq!(w.left(), none());
    }
}

/// And it is ended while it writes, not after.
#[test]
fn a_call_that_writes_past_its_room_is_ended() {
    let dir = root("grows");
    let stub = dir.join("stub");
    write_exe(
        &stub,
        "#!/bin/sh\ncase \" $* \" in *' --version '*) echo git version 2.53.0; exit;; esac\ni=0\nwhile [ $i -lt 600 ]; do i=$((i+1)); mkdir -p d; echo x >d/$i; sleep 0.1; done\n",
    )
    .unwrap();
    let room = Room {
        entries: 10,
        bytes: 1 << 20,
    };
    let limit = Limit::new(&dir, room);
    let began = std::time::Instant::now();
    let args = asked(vec![]);
    let got = Live::aimed_at(&stub).run(GIT_BIN, &args, &dir, Call::Writes(&limit));
    assert!(began.elapsed().as_secs() < 30, "{got:?}");
    assert_eq!(got.status, None);
    assert!(got.err.starts_with("the run wrote more"), "{got:?}");
}

/// An object git makes from `input`.
fn made(ws: &Path, args: &[&str], input: &str) -> String {
    use std::io::Write;
    let mut git = git_command()
        .arg("-C")
        .arg(ws)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = git.stdin.take().unwrap();
    to.write_all(input.as_bytes()).unwrap();
    drop(to);
    let out = git.wait_with_output().unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// `count` entries of `entry`, a mode, a kind and an object, in one tree.
fn many(ws: &Path, count: usize, entry: &str) -> String {
    let lines: String = (0..count).map(|i| format!("{entry}\tn{i}\n")).collect();
    made(ws, &["mktree", "--missing"], &lines)
}

fn blob(ws: &Path, text: &str) -> String {
    let id = made(ws, &["hash-object", "-w", "--stdin"], text);
    format!("100644 blob {id}")
}

/// The branch as `trees` over main, a commit each. The workspace stands at main.
fn branch_of(w: &World, trees: impl Fn(&Path) -> Vec<String>) {
    w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
    let ws = &w.workspace;
    git_in(ws, &["checkout", "-q", "--detach", "origin/main"]);
    let mut tip = git_in(ws, &["rev-parse", "origin/main"]);
    for tree in trees(ws) {
        tip = git_in(ws, &["commit-tree", &tree, "-p", &tip, "-m", "the change"]);
    }
    git_in(ws, &["update-ref", "refs/heads/feature/issue-7-x", &tip]);
}

#[test]
fn a_branch_too_large_for_the_host_is_refused_before_it_is_laid_out() {
    type Trees = fn(&Path) -> Vec<String>;
    let cases: [(&str, Trees, &[&str]); 6] = [
        (
            "folders of nothing",
            |ws| {
                let empty = made(ws, &["mktree"], "");
                let some = many(ws, 100, &format!("040000 tree {empty}"));
                let more = many(ws, 100, &format!("040000 tree {some}"));
                vec![many(ws, 100, &format!("040000 tree {more}"))]
            },
            &["more than 50001 files and folders: at least 5000"],
        ),
        (
            "submodules",
            |ws| {
                vec![many(
                    ws,
                    50_100,
                    &format!("160000 commit {}", "1".repeat(40)),
                )]
            },
            &["more than 50001 files and folders: 50100."],
        ),
        (
            "bytes",
            |ws| vec![many(ws, 300, &blob(ws, &"0\n".repeat(1 << 20)))],
            &["more than 512 MiB: 601 MiB."],
        ),
        (
            "depth",
            |ws| {
                let mut tree = many(ws, 1, &blob(ws, "x"));
                for _ in 0..40 {
                    tree = many(ws, 1, &format!("040000 tree {tree}"));
                }
                vec![tree]
            },
            &["more than 40 parts"],
        ),
        (
            "a commit in the middle",
            |ws| {
                let large = many(ws, 300, &blob(ws, &"0\n".repeat(1 << 20)));
                vec![large, many(ws, 1, &blob(ws, "x"))]
            },
            &["more than 512 MiB"],
        ),
        (
            "a link that is no path",
            |ws| {
                let long = blob(ws, &"x".repeat(5000)).replace("100644", "120000");
                vec![many(ws, 1, &long)]
            },
            &["a link of it is too long"],
        ),
    ];
    for (case, trees, words) in cases {
        let w = World::new("large");
        branch_of(&w, trees);
        let mut h = w.host();
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        for word in words {
            assert!(got.why.contains(word), "{case}: {}", got.why);
        }
        assert!(got.why.contains("The workspace stays"), "{case}");
        for call in ["checkout", "rebase", "push"] {
            assert!(!h.asked_git(call), "{case}: {call}");
        }
        assert!(w.workspace.is_dir() && w.left().is_empty(), "{case}");
    }
}

#[test]
fn the_commit_the_workspace_stood_at_is_counted_before_it_is_read() {
    let w = World::new("large-head");
    w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
    let ws = &w.workspace;
    let tree = many(ws, 50_100, &format!("160000 commit {}", "1".repeat(40)));
    let large = git_in(ws, &["commit-tree", &tree, "-m", "large"]);
    fs::write(ws.join(".git/HEAD"), format!("{large}\n")).unwrap();
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    let want = "the workspace's commit is too large";
    assert!(got.why.starts_with(want), "{}", got.why);
    assert!(!h.asked_git("reset"));
}

#[test]
fn a_project_that_is_large_itself_is_finished() {
    let w = World::new("large-project");
    let seed = &w.seed;
    let folder = many(seed, 100, &blob(seed, "x\n"));
    let tree = many(seed, 505, &format!("040000 tree {folder}"));
    let main = git_in(seed, &["commit-tree", &tree, "-p", "main", "-m", "large"]);
    git_in(seed, &["update-ref", "refs/heads/large", &main]);
    git(&[
        "--git-dir",
        &w.origin.display().to_string(),
        "fetch",
        "--quiet",
        &seed.display().to_string(),
        "+refs/heads/large:refs/heads/main",
    ]);
    w.kept("feature/issue-7-x", &[("a.txt", "x\n")]);
    let got = finish(&w.plan(), &mut w.host(), &mut w.ports());
    assert_eq!(got.why, "");
    assert_eq!(pushed(&w, "a.txt"), "x\n");
}

/// An older version of a file that main kept with git-lfs before, which its server
/// was sent then: it may come back at its path. Files of the same content count as
/// one, at the path that git names first.
#[test]
fn an_older_version_that_main_held_before_may_come_back() {
    let (main, more) = (&pointer(OLD), &pointer(NEW));
    for (names, taken) in [
        (&["old.bin"][..], true),
        (&["other.bin"], false),
        (&["old.bin", "other.bin"], true),
        (&["also.bin", "old.bin"], false),
    ] {
        let w = World::new("lfs-back");
        w.remote_commit("a b*.bin", more, "beside it");
        lfs_world(&w, &[("a.txt", "x\n")]);
        // main moves on from the version that the branch brings back.
        w.remote_commit("old.bin", &pointer("newer"), "newer");
        let from = w.origin.display().to_string();
        git_in(&w.workspace, &["fetch", "-q", &from, "main"]);
        git_in(&w.workspace, &["reset", "-q", "--hard", "FETCH_HEAD"]);
        for name in names {
            also(&w, OsStr::new(name), main.as_bytes());
        }
        let got = finish(&w.plan(), &mut host(&w, &with_lfs(&w), ""), &mut w.ports());
        if taken {
            assert_eq!(got.why, "", "{names:?}");
            for name in names {
                assert_eq!(&pushed(&w, name), main);
            }
        } else {
            let want = format!("brings 1 new file(s) kept with git-lfs: `{}`", names[0]);
            assert!(got.why.contains(&want), "{}", got.why);
        }
    }
}

#[test]
fn a_branch_with_a_name_of_many_parts_leaves_nothing_behind() {
    let w = World::new("deep-name");
    w.kept("feature/issue-7", &[("a.txt", "x\n")]);
    let ws = &w.workspace;
    let id = git_in(ws, &["rev-parse", "HEAD"]);
    let format = "--format=%(objectname) %(refname)";
    let refs = git_in(ws, &["for-each-ref", format, "refs/heads"]);
    let deep = format!("{id} refs/heads/{}z", "a/".repeat(1500));
    let lead = "# pack-refs with: peeled fully-peeled sorted ";
    let text = format!("{lead}\n{deep}\n{refs}\n");
    fs::write(ws.join(".git/packed-refs"), text).unwrap();
    tehas_core::testing::deeper_than_open_files(&w.dir.join("open-files"));
    let got = finish(&w.plan(), &mut host(&w, "", ""), &mut w.ports());
    assert_eq!(got.why, "");
    assert_eq!(w.left(), none());
    // The case's own folder is as deep, and goes with it.
    tehas_core::finish_folder::flatten(w.dir.path());
}

/// The host's git, whose push goes to its end and then does `then`, or whose
/// `ls-remote` after it does not answer.
fn push_then(w: &World, then: &str, unasked: bool) -> Live {
    let script = w.dir.join("push-then");
    let mute = if unasked {
        format!(
            "*' ls-remote '*) [ -e '{0}/took' ] && exit 128;; ",
            w.dir.display()
        )
    } else {
        String::new()
    };
    let text = format!(
        "#!/bin/sh\nexport HOME='{0}'\nprintf '[user]\\nname=t\\nemail=t@invalid\\n' >'{0}/.gitconfig'\ncase \" $* \" in {mute}*' push '*) '{1}' \"$@\" >'{0}/took' 2>&1; {then};; esac\nexec '{1}' \"$@\"\n",
        w.dir.display(),
        git_program()
    );
    write_exe(&script, text).unwrap();
    Live::aimed_at(&script)
}

/// A push that did not end well can have been taken: what stands is said.
#[test]
fn a_push_that_was_taken_is_said_to_stand_whatever_became_of_its_git() {
    let stands = "finish/issue-7 was pushed and stands on the remote: open its pull request by hand, or delete the branch before finish is asked again";
    let may = "finish/issue-7 may stand on the remote: look there, and open its pull request by hand or delete the branch before finish is asked again";
    for (then, unasked, lead, want) in [
        // git said what the remote took, and died.
        (
            r#"cat "$HOME/took"; kill -KILL $$"#,
            true,
            "no pull request was opened",
            stands,
        ),
        // It said nothing, and the remote is asked.
        (
            "kill -KILL $$",
            false,
            "the push of finish/issue-7 did not end well",
            stands,
        ),
        (
            "exit 128",
            false,
            "the push of finish/issue-7 did not end well",
            stands,
        ),
        (
            "exit 128",
            true,
            "the push of finish/issue-7 did not end well",
            may,
        ),
        // The number of a refusal without the remote's word for it.
        (
            "exit 1",
            false,
            "the push of finish/issue-7 did not end well",
            stands,
        ),
        (
            r#"printf '!\tHEAD:refs/heads/finish/issue-7\t[remote failure] (no report)\nhint: [rejected]\nDone\n'; exit 1"#,
            false,
            "the push of finish/issue-7 did not end well",
            stands,
        ),
        (
            "exit 1",
            true,
            "the push of finish/issue-7 did not end well",
            may,
        ),
    ] {
        let w = World::new("push-taken");
        w.kept("feature/issue-7", &[("a.txt", "x\n")]);
        let got = finish(&w.plan(), &mut push_then(&w, then, unasked), &mut w.ports());
        assert_eq!(got.why, format!("{lead}; {want}"), "{then}");
        assert!(w.remote_has("finish/issue-7"));
        assert!(w.drafts().is_empty());
        assert_eq!(w.left(), none());
    }
}

/// A finish whose branch has a merge of main, which then moved on. `how` are the
/// words of the merge, and `then` is done before it is committed. What the finish
/// said, and the merge.
fn merged(w: &World, main: (&str, &str), how: &[&str], then: fn(&Path)) -> (Finished, String) {
    w.remote_commit("m.txt", "one\n", "base");
    w.kept("feature/issue-7", &[("a.txt", "x\n")]);
    w.remote_commit(main.0, main.1, "later");
    let (ws, from) = (&w.workspace, w.origin.display().to_string());
    git_in(ws, &["fetch", "-q", &from, "main"]);
    let words = [
        &["merge", "-q", "--no-commit", "--no-ff"],
        how,
        &["FETCH_HEAD"],
    ]
    .concat();
    // One that conflicts ends with 1.
    let _ = git_command()
        .arg("-C")
        .arg(ws)
        .args(words)
        .output()
        .unwrap();
    then(ws);
    git_in(ws, &["add", "-A"]);
    git_in(ws, &["commit", "-qm", "merge main"]);
    also(w, OsStr::new("b.txt"), b"y\n");
    w.remote_commit("more.md", "more\n", "more");
    let merge = git_in(ws, &["rev-parse", "HEAD^"]);
    let mut h = Seen::of(host(w, "[merge]\nverifySignatures = true\nff = only\n", ""));
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    for (verb, limited, wrote) in &h.calls {
        assert!(*limited || !*wrote, "{verb} writes and has no limit");
    }
    assert_eq!(w.left(), none());
    (got, merge)
}

/// A rebase leaves merges out, so one that git makes again is no loss.
#[test]
fn a_plain_merge_of_main_is_left_out_and_the_draft_says_so() {
    let w = World::new("merged");
    let (got, _) = merged(&w, ("later.md", "later\n"), &[], |_| {});
    assert_eq!(got.why, "");
    let want = ["one", "base", "later", "more", "the change", "one more"];
    assert_eq!(w.remote_log("finish/issue-7"), want);
    assert_eq!(pushed(&w, "a.txt") + &pushed(&w, "b.txt"), "x\ny\n");
    let Body::Text(body) = &w.drafts()[0].body else {
        panic!("the body is no text")
    };
    assert!(
        body.contains("without the commits that a rebase leaves out"),
        "{body}"
    );
    assert!(!body.contains("as it stood"), "{body}");
    // git makes no merge without a name, and a host may have none.
    let w = World::new("merged-nameless");
    w.kept("feature/issue-7", &[("a.txt", "x\n")]);
    w.remote_commit("later.md", "later\n", "later");
    let from = w.origin.display().to_string();
    git_in(
        &w.workspace,
        &["pull", "-q", "--no-rebase", "--no-edit", &from, "main"],
    );
    let git = nameless_git(&w.dir);
    fs::create_dir(w.dir.join("no-home")).unwrap();
    let settings = "[user]\nuseConfigOnly = true\n";
    fs::write(w.dir.join("no-home/.gitconfig"), settings).unwrap();
    let got = finish(&w.plan(), &mut w.live(&git), &mut w.ports());
    assert_eq!(got.why, "");
}

#[test]
fn a_merge_that_holds_more_than_git_s_own_is_not_finished() {
    let (later, both) = (("later.md", "later\n"), ("a.txt", "theirs\n"));
    type Case<'a> = ((&'a str, &'a str), &'a [&'a str], fn(&Path));
    let cases: [Case; 4] = [
        // Work of its own, in a new file and in one that main changed.
        (later, &[], |ws| {
            fs::write(ws.join("own.txt"), "work\n").unwrap()
        }),
        (later, &[], |ws| {
            fs::write(ws.join("later.md"), "work\n").unwrap()
        }),
        // A conflict that somebody resolved.
        (both, &[], |ws| {
            fs::write(ws.join("a.txt"), "both\n").unwrap()
        }),
        // One side alone.
        (later, &["-s", "ours"], |_| {}),
    ];
    for (n, (main, how, then)) in cases.into_iter().enumerate() {
        let w = World::new("merged-more");
        let (got, merge) = merged(&w, main, how, then);
        let want = format!("the merge {merge} of the branch holds more than git's own merge of its parents, and the rebase of a finish leaves merges out. Take the branch out by hand, as \"Taking work out of a kept workspace\" of the troubleshooting page says, and open the pull request yourself. The workspace stays");
        assert_eq!(got.why, want, "{n}");
        assert!(!w.remote_has("finish/issue-7"), "{n}");
        assert!(w.drafts().is_empty(), "{n}");
        assert_eq!(w.head_of("feature/issue-7").as_deref(), Some("one more"));
    }
}

/// A merge of what shares no commit with the branch, which git does not make.
#[test]
fn a_merge_that_git_does_not_make_again_is_not_finished() {
    let w = World::new("merged-other");
    w.kept("feature/issue-7", &[("a.txt", "x\n")]);
    let ws = &w.workspace;
    let tree = git_in(ws, &["rev-parse", "HEAD^{tree}"]);
    let other = git_in(ws, &["commit-tree", &tree, "-m", "other"]);
    let words = [
        "merge",
        "-q",
        "--allow-unrelated-histories",
        "-m",
        "both",
        &other,
    ];
    git_in(ws, &words);
    let merge = git_in(ws, &["rev-parse", "HEAD"]);
    let got = finish(&w.plan(), &mut host(&w, "", ""), &mut w.ports());
    let want = format!("the merge {merge} of the branch could not be made again. Take the");
    assert!(got.why.starts_with(&want), "{}", got.why);
    assert!(!w.remote_has("finish/issue-7"));
}

/// A git that has no business with a remote is told to reach none.
#[test]
fn a_call_that_asks_no_remote_is_kept_to_its_repository() {
    let w = World::new("stays");
    w.kept("feature/issue-7", &[("a.txt", "x\n")]);
    w.remote_commit("later.md", "later\n", "later");
    let script = w.dir.join("noting-git");
    let text = format!(
        "#!/bin/sh\nunset XDG_CONFIG_HOME\nexport HOME=/nonexistent\nfor v do case $v in fetch|push|ls-remote|init|reset|status|checkout|rebase) break;; esac; done\necho \"$v ${{GIT_ALLOW_PROTOCOL-any}}\" >>'{}/noted'\nexec '{}' \"$@\"\n",
        w.dir.display(),
        git_program()
    );
    write_exe(&script, text).unwrap();
    let got = finish(&w.plan(), &mut Live::aimed_at(&script), &mut w.ports());
    assert_eq!(got.why, "");
    let noted = fs::read_to_string(w.dir.join("noted")).unwrap();
    let mut seen: Vec<&str> = noted.lines().collect();
    seen.retain(|l| l.ends_with(" any") && !l.starts_with("--version"));
    seen.dedup();
    assert_eq!(seen, ["fetch any", "ls-remote any", "push any"], "{noted}");
    for verb in ["init", "reset", "status", "checkout", "rebase"] {
        assert!(noted.lines().any(|l| l == format!("{verb} ")), "{noted}");
    }
}

/// The issue is told the name of the branch, which the cycle gave it.
#[test]
fn a_branch_is_named_through_the_mask() {
    let w = World::new("branch-named");
    let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
    w.kept(&format!("feature/issue-7-{token}"), &[("a.txt", "x\n")]);
    git_in(&w.workspace, &["reset", "-q", "--hard", "origin/main"]);
    let got = finish(&w.plan(), &mut w.host(), &mut w.ports());
    assert!(!got.why.contains(&token[4..20]), "{}", got.why);
    let named = "feature/issue-7-ghp_*** holds no commit over origin/main";
    assert_eq!(got.why, named);
}

/// A submodule is a repository of its own, which a finish has no look into.
#[test]
fn a_submodule_of_the_workspace_is_left_alone() {
    let w = World::new("submodule");
    w.kept("feature/issue-7", &[("a.txt", "x\n")]);
    let ws = &w.workspace;
    let sub = ws.join("sub");
    git(&["init", "-q", &sub.display().to_string()]);
    git_in(&sub, &["commit", "-q", "--allow-empty", "-m", "sub"]);
    git_in(ws, &["add", "sub"]);
    git_in(ws, &["commit", "-qm", "with a submodule"]);
    let other = w.dir.join("no-settings");
    fs::write(&other, "none of git's\n").unwrap();
    let path = other.display().to_string();
    git_in(&sub, &["config", "include.path", &path]);
    let got = finish(&w.plan(), &mut host(&w, "", ""), &mut w.ports());
    assert_eq!((got.why.as_str(), got.said.as_str()), ("", ""));
    assert!(w.remote_has("finish/issue-7"));
}

/// The settings of git-lfs are those of the project's own file.
#[test]
fn git_lfs_has_its_settings_from_the_workspace_alone() {
    let more = "[lfs]\n\tlocksverify = false\n[Include]\n\tpath = more\n";
    let own = "[lfs]\n\tlocksverify = false\n";
    type Then = fn(&Path);
    let cases: [(&str, Then, bool); 4] = [
        (own, |_| {}, true),
        (more, |_| {}, false),
        (more, |file| fs::remove_file(file).unwrap(), false),
        (
            own,
            |file| {
                fs::remove_file(file).unwrap();
                std::os::unix::fs::symlink("more", file).unwrap();
            },
            false,
        ),
    ];
    for (text, then, taken) in cases {
        let w = World::new("lfs-config");
        lfs_world(&w, &[(".lfsconfig", text), ("more", "[lfs]\n")]);
        then(&w.workspace.join(".lfsconfig"));
        let got = finish(&w.plan(), &mut host(&w, &with_lfs(&w), ""), &mut w.ports());
        if taken {
            assert_eq!(got.why, "");
        } else {
            let want = "the workspace's .lfsconfig takes settings from another file";
            assert!(got.why.starts_with(want), "{}", got.why);
            assert_eq!(ran(&w), none(), "git-lfs was started");
        }
        assert_eq!(w.left(), none());
    }
}
