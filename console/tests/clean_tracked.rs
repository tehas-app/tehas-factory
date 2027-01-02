//! Build output is what git ignores. A folder with the name of build output, or with
//! cargo's tag, that holds a file which git tracks or does not ignore is the project's
//! own: it stays at the end of a cycle, in the hourly run and low on disk, and a line
//! says so (tehas-app/tehas-factory#6250).

#[path = "clean/mod.rs"]
mod common;

use common::*;
use std::os::unix::fs::symlink;
use std::path::Path;

const IGNORED: &str = "/target/\nnode_modules/\ngen/target/\ndocs/target/*\n!docs/target/keep.md\n\
                       /cache-ours/\nmoved/target/\nmodules/target/\nweb/*\n!web/target/\ndeps/\n";
const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n";

/// Each folder of the tree: what it is, whether it stays, and a file in it.
const FOLDERS: &[(&str, bool, &str)] = &[
    // Ignored, at the root and deep.
    ("target", false, "debug/app"),
    ("app/node_modules", false, "pkg/index.js"),
    ("src/node_modules/a/node_modules", false, "index.js"),
    // Tagged by cargo and ignored.
    ("cache-ours", false, "app"),
    // Tracked, with a change that is in no commit.
    ("src/target", true, "arm.rs"),
    // New in this cycle, tracked by nothing and ignored by nothing.
    ("lib/target", true, "new.rs"),
    // Ignored by name, but a file in it was added all the same.
    ("gen/target", true, "forced.rs"),
    // Ignored but for one file.
    ("docs/target", true, "keep.md"),
    // Tagged by cargo, and git would add it.
    ("cache-new", true, "app"),
    // Ignored, with an ignored folder of its own parent let back in.
    ("web/target", true, "page.ts"),
    // Tracked when the cycle started, taken out of the index and ignored since.
    ("start/target", true, "page.rs"),
    // Moved there by the cycle, without a word to git, from `old/target`.
    ("moved/target", true, "deep/page.rs"),
    // In a repository of its own, whose files the outer one does not know.
    ("vendor/one/target", true, "own.rs"),
    // The same where the outer one ignores all of that repository, and names none of it.
    ("deps/one/target", true, "own.rs"),
    // Ignored, but a repository with work of its own lies in it.
    ("modules/target", true, "two/work.rs"),
];

/// The tree of a cycle at `dir`, a real repository with every row of FOLDERS in it.
fn tree(h: &Host, dir: &str) {
    write(format!("{dir}/.gitignore"), IGNORED);
    write(format!("{dir}/src/main.rs"), "fn main() {}\n");
    write(format!("{dir}/src/target/arm.rs"), "committed\n");
    write(format!("{dir}/start/target/page.rs"), "committed\n");
    write(format!("{dir}/old/target/deep/page.rs"), "committed\n");
    h.git(dir, &["init", "-q", "-b", "main"]);
    h.git(dir, &["add", "."]);
    h.git(dir, &["-c", "user.name=t", "commit", "-qm", "one"]);
    if Path::new(&h.checkout()).exists() {
        h.git(&h.checkout(), &["fetch", "-q", dir, "HEAD"]);
    } else {
        mkdir(h.th("/repos"));
        h.git(dir, &["clone", "-q", ".", &h.checkout()]);
    }
    h.started_from(7, dir, &h.worktree_head(dir).unwrap());
    grow(h, dir);
}

/// What a cycle leaves in it.
fn grow(h: &Host, dir: &str) {
    for (folder, _, file) in FOLDERS {
        write(format!("{dir}/{folder}/{file}"), "work of this cycle\n");
    }
    std::fs::remove_dir_all(format!("{dir}/old")).unwrap();
    for tagged in ["cache-ours", "cache-new"] {
        write(format!("{dir}/{tagged}/CACHEDIR.TAG"), TAG);
    }
    write(format!("{dir}/cache-new/target/deep"), "x\n");
    h.git(dir, &["add", "-f", "gen/target/forced.rs"]);
    h.git(dir, &["rm", "-rq", "--cached", "start/target"]);
    write(
        format!("{dir}/.gitignore"),
        &format!("{IGNORED}start/target/\n"),
    );
    for own in ["vendor/one", "deps/one", "modules/target/two"] {
        h.git(&format!("{dir}/{own}"), &["init", "-q", "-b", "main"]);
    }
    let outside = h.t("/outside");
    write(format!("{outside}/kept"), "keep\n");
    mkdir(format!("{dir}/links"));
    symlink(&outside, format!("{dir}/links/target")).unwrap();
}

/// Each folder that ought to stay and is gone, or ought to go and is there.
fn wrong(dir: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for (folder, stays, file) in FOLDERS {
        match (Path::new(&format!("{dir}/{folder}/{file}")).exists(), stays) {
            (false, true) => wrong.push(format!("LOST {folder}/{file}")),
            (true, false) => wrong.push(format!("left {folder}")),
            _ => {}
        }
    }
    if !Path::new(&format!("{dir}/links/target/kept")).exists() {
        wrong.push("LOST links/target".to_string());
    }
    wrong
}

/// What the log does not say of the folders that stayed.
fn unsaid(log: &str, dir: &str) -> Vec<String> {
    let said = |folder: &str| {
        let line = format!("kept {dir}/{folder}: ");
        log.lines().any(|l| l.contains(&line))
    };
    // It stays with the folder that it lies in, which has the line.
    let deep = ("cache-new/target", false, "deep");
    (FOLDERS.iter().chain([&deep]))
        .filter(|(folder, stays, _)| said(folder) != *stays)
        .map(|(folder, _, _)| format!("the line of {folder}"))
        .collect()
}

fn hourly(h: &Host, dir: &str) -> String {
    hourly_from(h, dir, &h.t(""))
}

/// The hourly run, started in the folder `cwd`.
fn hourly_from(h: &Host, dir: &str, cwd: &str) -> String {
    age_tree(dir);
    age(&[h.cycle_lock(7)]);
    let mut c = h.command(Path::new(&h.t("/tree/bin/tehasbot")));
    let out = c.arg("clean").current_dir(cwd).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn ended(h: &Host) -> String {
    ended_from(h, &h.t(""))
}

/// As a cycle ends, with the issue's lock handed down.
fn ended_from(h: &Host, cwd: &str) -> String {
    ended_of(h, cwd, "target node_modules")
}

/// With `dirs` for the names of build output.
fn ended_of(h: &Host, cwd: &str, dirs: &str) -> String {
    let log = h.logs("/clean.log");
    let mut c = h.command(&h.console());
    c.env("TEHAS_WORK_REPO", h.checkout());
    c.args(["clean", "ended", &h.ws("-7"), dirs, &log, ""]);
    c.stdin(hold(h.cycle_lock(7)));
    let out = c.current_dir(cwd).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    std::fs::read_to_string(log).unwrap_or_default()
}

/// The harm: a folder of the project's own that is named `target` is removed with the
/// work in it that is in no commit.
#[test]
fn what_git_tracks_or_does_not_ignore_stays_on_every_road() {
    let mut wrongs = Vec::new();
    for road in ["ended", "hourly", "low on disk"] {
        let h = Host::new("tracked");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.cycle_lock(7), "");
        let log = match road {
            "ended" => ended(&h),
            "hourly" => hourly(&h, &dir),
            _ => {
                h.df_free(1);
                hourly(&h, &dir)
            }
        };
        let found = wrong(&dir).into_iter().chain(unsaid(&log, &dir));
        wrongs.extend(found.map(|w| format!("{road}: {w}")));
    }
    assert!(wrongs.is_empty(), "{wrongs:#?}");
}

/// A worktree of the cycle has files and an index of its own, and so has the tree that a
/// retry moved aside.
#[test]
fn each_tree_of_an_issue_is_asked_by_its_own_index() {
    let h = Host::new("tracked-trees");
    let (dir, retry) = (h.ws("-7"), h.ws("-7.before-retry"));
    write(h.cycle_lock(7), "");
    tree(&h, &dir);
    tree(&h, &retry);
    let mut wrongs = Vec::new();
    let trees = [dir.clone(), retry.clone()].map(|of| {
        let made = format!("{of}/{WORKTREES}/one");
        h.git(&of, &["worktree", "add", "-q", "--detach", &made]);
        grow(&h, &made);
        made
    });
    age_tree(&retry);
    let log = hourly(&h, &dir);
    for at in [&dir, &retry, &trees[0], &trees[1]] {
        wrongs.extend(wrong(at).into_iter().chain(unsaid(&log, at)));
    }
    assert!(wrongs.is_empty(), "{wrongs:#?}");
}

fn pipe(at: &str) {
    let made = std::process::Command::new("mkfifo").arg(at).status();
    assert!(made.unwrap().success());
}

/// The harm: from a folder in the workspace git lists that folder alone, and ends with 0.
#[test]
fn the_folder_that_the_cleaner_is_started_in_changes_no_answer() {
    let mut wrongs = Vec::new();
    for road in ["ended", "hourly"] {
        let h = Host::new("tracked-from");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.cycle_lock(7), "");
        let cwd = format!("{dir}/src");
        let log = match road {
            "ended" => ended_from(&h, &cwd),
            _ => hourly_from(&h, &dir, &cwd),
        };
        let found = wrong(&dir).into_iter().chain(unsaid(&log, &dir));
        wrongs.extend(found.map(|w| format!("{road}: {w}")));
    }
    assert!(wrongs.is_empty(), "{wrongs:#?}");
}

/// The harm: a folder that cannot be read counts as empty, and is opened and removed with
/// the repository that lies in it.
#[test]
fn a_folder_that_is_shut_is_not_taken_for_an_empty_one() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |at: &str, mode| {
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap()
    };
    for road in ["ended", "hourly"] {
        let h = Host::new("tracked-shut");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.cycle_lock(7), "");
        let shut = format!("{dir}/target/shut");
        write(format!("{shut}/two/work.rs"), "work\n");
        h.git(&format!("{shut}/two"), &["init", "-q"]);
        age_tree(&dir);
        age(&[h.cycle_lock(7)]);
        mode(&shut, 0o000);
        let log = match road {
            "ended" => ended(&h),
            _ => h.clean(&[]).out,
        };
        mode(&shut, 0o755);
        there(format!("{shut}/two/work.rs"));
        has(
            &log,
            &format!("kept {dir}/target: {shut} cannot be looked at"),
        );
        gone(format!("{dir}/app/node_modules"));
    }
}

/// The harm: a tree is judged by the start of another one. Every tree of an issue is
/// tried against every record that there can be: only its own lets its build output go,
/// and what the project had at the start stays by every one.
#[test]
fn a_tree_is_judged_by_its_own_start_alone() {
    let mut wrongs = Vec::new();
    for on_record in ["both", "workspace", "aside", "none", "broken"] {
        for road in ["ended", "hourly"] {
            let h = Host::new("tracked-starts");
            let (dir, aside) = (h.ws("-7"), h.ws("-7.before-retry.5"));
            // Of an older version.
            let older = h.ws("-7.before-retry");
            write(h.cycle_lock(7), "");
            for of in [&older, &aside, &dir] {
                tree(&h, of);
            }
            let record = h.cycle_lock(7).with_extension("started-from");
            std::fs::remove_file(&record).unwrap();
            let is_there = |tree: &str| on_record == "both" || on_record == tree;
            for (tree, name) in [(&dir, "workspace"), (&aside, "aside")] {
                if is_there(name) {
                    h.started_from(7, tree, &h.worktree_head(tree).unwrap());
                }
            }
            if on_record == "broken" {
                write(&record, "[{\"tree\":");
            }
            let mut roots = Vec::new();
            for (tree, name) in [(&dir, "workspace"), (&aside, "aside"), (&older, "older")] {
                let made = format!("{tree}/{WORKTREES}/one");
                h.git(tree, &["worktree", "add", "-q", "--detach", &made]);
                grow(&h, &made);
                let goes = name != "older" && is_there(name);
                roots.extend([(tree.clone(), goes), (made, goes)]);
                age_tree(tree);
            }
            let log = match road {
                "ended" => ended(&h),
                _ => hourly(&h, &dir),
            };
            for (root, goes) in roots {
                let what = format!("{on_record} on record, {road}, {root}");
                if goes {
                    let found = wrong(&root).into_iter().chain(unsaid(&log, &root));
                    wrongs.extend(found.map(|w| format!("{what}: {w}")));
                    continue;
                }
                for (folder, _, file) in FOLDERS {
                    if !Path::new(&format!("{root}/{folder}/{file}")).exists() {
                        wrongs.push(format!("{what}: LOST {folder}"));
                    }
                }
                if !log.contains(&format!("kept {root}/target: nobody can say")) {
                    wrongs.push(format!("{what}: no line"));
                }
            }
        }
    }
    assert!(wrongs.is_empty(), "{wrongs:#?}");
}

/// What stays for a week is said once, and again when the reason is another one.
#[test]
fn what_stays_is_said_once_and_again_when_the_reason_changes() {
    let h = Host::new("tracked-once");
    let dir = h.ws("-7");
    tree(&h, &dir);
    write(h.cycle_lock(7), "");
    let line = format!("kept {dir}/src/target: ");
    has(&hourly(&h, &dir), &line);
    let again = hourly(&h, &dir);
    assert!(!again.contains(&format!("kept {dir}")), "{again}");
    // The dry run is asked by a person, and says all of it.
    has(&h.clean(&["--dry-run"]).out, &line);
    write(format!("{dir}/.git/index.lock"), "");
    has(&hourly(&h, &dir), &format!("{line}nobody can say"));
    // What was said goes with the tree, so the file does not grow.
    let said = tehas_core::home::Home::new(h.th("")).state(tehas_core::home::State::CleanKept);
    assert!(std::fs::read_to_string(&said).unwrap().contains(&dir));
    let other = h.ws("-8");
    write(h.cycle_lock(8), "");
    tree(&h, &other);
    std::fs::remove_dir_all(&dir).unwrap();
    age(&[h.cycle_lock(8)]);
    hourly(&h, &other);
    let said = std::fs::read_to_string(&said).unwrap();
    assert!(said.contains(&other) && !said.contains(&dir), "{said}");
}

/// Build output that cannot be removed is a run that failed, whatever went beside it.
#[test]
fn build_output_that_does_not_go_is_said_by_the_exit() {
    use std::os::unix::fs::PermissionsExt;
    for (fixed, stays) in [("-7/app", "node_modules"), ("-7.state", "cache")] {
        let h = Host::new("tracked-fixed");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.ws("-7.state/cache/index"), "x\n");
        write(h.cycle_lock(7), "");
        age_tree(&dir);
        age_tree(&h.ws("-7.state"));
        age(&[h.cycle_lock(7)]);
        let fixed = h.ws(fixed);
        let mode = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&fixed, mode).unwrap()
        };
        mode(0o500);
        let r = h.clean(&[]);
        mode(0o755);
        rc(&r, 1);
        there(format!("{fixed}/{stays}"));
        gone(format!("{dir}/target"));
    }
}

/// The look for the rules stays in the tree: what lies behind a link to a folder is none
/// of its rules, and git does not go there either.
#[test]
fn a_link_to_a_folder_with_no_plain_rules_keeps_nothing() {
    for road in ["ended", "hourly"] {
        let h = Host::new("tracked-linked");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.cycle_lock(7), "");
        mkdir(h.t("/elsewhere"));
        pipe(&h.t("/elsewhere/.gitignore"));
        symlink(h.t("/elsewhere"), format!("{dir}/linked")).unwrap();
        let log = match road {
            "ended" => ended(&h),
            _ => hourly(&h, &dir),
        };
        assert!(
            !Path::new(&format!("{dir}/target")).exists(),
            "{road}: {log}"
        );
    }
}

/// A worktree under a plain name lies in the walk of the workspace too: each folder of it
/// has one answer and one line.
#[test]
fn a_worktree_under_a_plain_name_is_asked_once() {
    for road in ["ended", "hourly"] {
        let h = Host::new("tracked-plain");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.cycle_lock(7), "");
        let made = format!("{dir}/wt/one");
        h.git(&dir, &["worktree", "add", "-q", "--detach", &made]);
        grow(&h, &made);
        let log = match road {
            "ended" => ended(&h),
            _ => hourly(&h, &dir),
        };
        let found: Vec<String> = wrong(&made)
            .into_iter()
            .chain(unsaid(&log, &made))
            .collect();
        assert!(found.is_empty(), "{road}: {found:#?}");
        let line = format!("kept {made}/src/target: ");
        assert_eq!(log.matches(&line).count(), 1, "{road}: {log}");
    }
}

/// What is broken, and how, given the host and the tree.
type Broken = (&'static str, fn(&Host, &str));

/// Where git cannot say what is ignored, nothing goes, and a line says so.
#[test]
fn where_it_cannot_be_told_the_folder_stays_and_a_line_says_so() {
    let broken: [Broken; 19] = [
        // Git ends with 0 on it, says nothing, and lacks files that it tracks.
        ("an index without its last byte", |_, d| {
            let index = std::fs::read(format!("{d}/.git/index")).unwrap();
            std::fs::write(format!("{d}/.git/index"), &index[..index.len() - 1]).unwrap();
        }),
        ("an index without a checksum", |h, d| {
            h.git(
                d,
                &[
                    "-c",
                    "index.skipHash=true",
                    "update-index",
                    "--force-write-index",
                ],
            );
        }),
        ("an index in two files", |h, d| {
            h.git(d, &["update-index", "--split-index"]);
        }),
        ("a git that was cut off", |_, d| {
            write(format!("{d}/.git/index.lock"), "")
        }),
        ("a pipe for an index", |_, d| {
            std::fs::remove_file(format!("{d}/.git/index")).unwrap();
            pipe(&format!("{d}/.git/index"));
        }),
        ("a pipe for the rules", |_, d| {
            pipe(&format!("{d}/src/.gitignore"))
        }),
        ("a pipe in it", |_, d| {
            pipe(&format!("{d}/target/debug/pipe"))
        }),
        ("a bare repository in it", |h, d| {
            mkdir(format!("{d}/target/two.git"));
            h.git(&format!("{d}/target/two.git"), &["init", "-q", "--bare"]);
        }),
        ("a record that is broken", |h, _| {
            write(h.cycle_lock(7).with_extension("started-from"), "[");
        }),
        ("no repository", |_, d| {
            std::fs::remove_dir_all(format!("{d}/.git")).unwrap()
        }),
        ("no index", |_, d| {
            std::fs::remove_file(format!("{d}/.git/index")).unwrap()
        }),
        ("a broken index", |_, d| {
            write(format!("{d}/.git/index"), "DIRC no index\n")
        }),
        ("a link for an index", |_, d| {
            let index = format!("{d}/.git/index");
            std::fs::rename(&index, format!("{d}/.git/moved")).unwrap();
            symlink("moved", index).unwrap();
        }),
        ("a link for a repository", |h, d| {
            let moved = h.t("/moved.git");
            std::fs::rename(format!("{d}/.git"), &moved).unwrap();
            symlink(moved, format!("{d}/.git")).unwrap();
        }),
        ("a link for the rules", |h, d| {
            std::fs::remove_file(format!("{d}/.gitignore")).unwrap();
            symlink(h.t("/elsewhere/.gitignore"), format!("{d}/.gitignore")).unwrap();
        }),
        // Git warns of it and ends with 0, and the rules of the root still hold: what it let
        // back in would go.
        ("a link for the rules below the root", |h, d| {
            symlink(h.t("/elsewhere/.gitignore"), format!("{d}/src/.gitignore")).unwrap();
        }),
        ("no record of the start", |h, _| {
            std::fs::remove_file(h.cycle_lock(7).with_extension("started-from")).unwrap();
        }),
        ("a start that the checkout has not", |h, d| {
            h.started_from(7, d, &"a".repeat(40));
        }),
        ("no checkout", |h, _| {
            std::fs::remove_dir_all(h.checkout()).unwrap();
        }),
    ];
    let mut wrongs = Vec::new();
    for (what, break_it) in broken {
        for road in ["ended", "hourly"] {
            let h = Host::new("untold");
            write(h.t("/elsewhere/.gitignore"), "*\n");
            let dir = h.ws("-7");
            tree(&h, &dir);
            write(h.cycle_lock(7), "");
            break_it(&h, &dir);
            let log = if road == "ended" {
                ended(&h)
            } else {
                hourly(&h, &dir)
            };
            if !Path::new(&format!("{dir}/target/debug/app")).exists() {
                wrongs.push(format!("{road}, {what}: target is gone"));
            }
            if !log.contains(&format!("kept {dir}/target: ")) {
                wrongs.push(format!("{road}, {what}: no line"));
            }
            // Seen before git is asked, which would wait for it with the lock held.
            let seen = format!("{dir}/src/.gitignore is no file");
            if what == "a pipe for the rules" && !log.contains(&seen) {
                wrongs.push(format!("{road}, {what}: git was asked"));
            }
            if log.contains("nothing to remove in #7") {
                wrongs.push(format!("{road}, {what}: said to have nothing"));
            }
        }
    }
    assert!(wrongs.is_empty(), "{wrongs:#?}");
}

/// An agent has worked in the tree: nothing that its settings name runs on the host.
#[test]
fn no_program_that_the_trees_settings_name_is_run() {
    let h = Host::new("tracked-helper");
    let (dir, ran) = (h.ws("-7"), h.t("/ran"));
    tree(&h, &dir);
    write(h.cycle_lock(7), "");
    let helper = h.t("/helper");
    tehas_core::testing::write_exe(&helper, format!("#!/bin/sh\necho ran >>{ran}\n")).unwrap();
    for name in ["core.fsmonitor", "filter.x.clean", "filter.x.process"] {
        h.git(&dir, &["config", name, &helper]);
    }
    write(format!("{dir}/.git/info/attributes"), "* filter=x\n");
    let _ = std::fs::remove_file(&ran);
    ended(&h);
    hourly(&h, &dir);
    gone(&ran);
    gone(format!("{dir}/target"));
}

/// The tag at the root of the tree makes no build output of all of it.
#[test]
fn a_tree_with_the_tag_at_its_root_stays() {
    let mut wrongs = Vec::new();
    for road in ["ended", "hourly"] {
        let h = Host::new("tracked-root");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.cycle_lock(7), "");
        write(format!("{dir}/CACHEDIR.TAG"), TAG);
        let log = if road == "ended" {
            ended(&h)
        } else {
            hourly(&h, &dir)
        };
        wrongs.extend(wrong(&dir).into_iter().chain(unsaid(&log, &dir)));
        if !log.contains(&format!("kept {dir}: it is the tree itself")) {
            wrongs.push("no line of the tree itself".to_string());
        }
    }
    assert!(wrongs.is_empty(), "{wrongs:#?}");
}

/// An agent can write the index and the rules: an empty index and a rule for all make no
/// build output of what the project had when the cycle started.
#[test]
fn an_index_and_rules_of_the_agents_own_take_nothing_of_the_project() {
    for road in ["ended", "hourly"] {
        let h = Host::new("tracked-forged");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.cycle_lock(7), "");
        h.git(&dir, &["rm", "-rq", "--cached", "."]);
        write(format!("{dir}/.gitignore"), "*\n");
        let log = if road == "ended" {
            ended(&h)
        } else {
            hourly(&h, &dir)
        };
        for (folder, file) in [("src/target", "arm.rs"), ("start/target", "page.rs")] {
            there(format!("{dir}/{folder}/{file}"));
            has(&log, &format!("kept {dir}/{folder}: "));
        }
        gone(format!("{dir}/target"));
    }
}

/// A folder's name can hold a line end: it is compared whole, and makes no line of its
/// own in the log.
#[test]
fn a_name_with_a_line_end_is_compared_whole_and_makes_no_line() {
    for road in ["ended", "hourly"] {
        let h = Host::new("tracked-names");
        let dir = h.ws("-7");
        tree(&h, &dir);
        write(h.cycle_lock(7), "");
        let folder = format!("{dir}/odd\nremoved everything/target");
        write(format!("{folder}/new.rs"), "work\n");
        let log = if road == "ended" {
            ended(&h)
        } else {
            hourly(&h, &dir)
        };
        there(format!("{folder}/new.rs"));
        let line = format!("kept {dir}/odd?removed everything/target: git tracks");
        has(&log, &line);
        assert!(!log.contains("\nremoved everything"), "{log}");
    }
}

/// A change of a cycle to `web/src`, a folder of the project's own.
type Change = fn(&Host, &str);

fn renamed(_: &Host, dir: &str) {
    std::fs::remove_dir_all(format!("{dir}/web/target")).unwrap();
    std::fs::rename(format!("{dir}/web/src"), format!("{dir}/web/target")).unwrap();
}

fn renamed_behind_a_link(h: &Host, dir: &str) {
    renamed(h, dir);
    symlink("target", format!("{dir}/web/src")).unwrap();
}

fn moved_into(_: &Host, dir: &str) {
    std::fs::rename(format!("{dir}/web/src"), format!("{dir}/web/target/src")).unwrap();
}

/// Behind it the folder stands again, with another file.
fn renamed_and_made_anew(h: &Host, dir: &str) {
    renamed(h, dir);
    write(format!("{dir}/web/src/deep/other.rs"), "new\n");
}

/// The folder stays, with a file less.
fn one_file_moved(_: &Host, dir: &str) {
    let file = |to: &str| format!("{dir}/web/{to}/page.rs");
    std::fs::rename(file("src"), file("target")).unwrap();
}

/// git's index has lost the folder too: only the start knows it.
fn moved_into_and_added(h: &Host, dir: &str) {
    moved_into(h, dir);
    h.git(dir, &["add", "-A"]);
}

fn removed(_: &Host, dir: &str) {
    std::fs::remove_dir_all(format!("{dir}/web/src")).unwrap();
}

/// The harm: a cycle moves files of the project's own to the name of build output, or
/// into it, without a word to git, and its work goes as build output. A folder that is
/// only taken away keeps nothing.
#[test]
fn what_a_cycle_moved_into_build_output_stays() {
    let cases: [(&str, Change, Option<&str>); 7] = [
        ("renamed", renamed, Some("web/target")),
        ("link", renamed_behind_a_link, Some("web/target")),
        ("into", moved_into, Some("web/target/src")),
        ("anew", renamed_and_made_anew, Some("web/target")),
        ("file", one_file_moved, Some("web/target")),
        ("added", moved_into_and_added, Some("web/target/src")),
        ("removed", removed, None),
    ];
    let mut wrongs = Vec::new();
    for (name, change, now) in cases {
        for road in ["ended", "hourly"] {
            let h = Host::new("tracked-moved");
            let dir = h.ws("-7");
            write(format!("{dir}/.gitignore"), "target/\nnode_modules/\n");
            for file in ["page.rs", "deep/more.rs"] {
                write(format!("{dir}/web/src/{file}"), "committed\n");
            }
            h.git(&dir, &["init", "-q", "-b", "main"]);
            h.git(&dir, &["add", "."]);
            h.git(&dir, &["-c", "user.name=t", "commit", "-qm", "one"]);
            mkdir(h.th("/repos"));
            h.git(&dir, &["clone", "-q", ".", &h.checkout()]);
            h.started_from(7, &dir, &h.worktree_head(&dir).unwrap());
            // As cargo and npm leave them.
            write(format!("{dir}/web/target/CACHEDIR.TAG"), TAG);
            write(format!("{dir}/web/target/debug/app"), "x\n");
            write(format!("{dir}/web/node_modules/pkg/index.js"), "x\n");
            write(format!("{dir}/web/src/page.rs"), "work of this cycle\n");
            change(&h, &dir);
            write(h.cycle_lock(7), "");
            let log = match road {
                "ended" => ended(&h),
                _ => hourly(&h, &dir),
            };
            let there = |at: &str| Path::new(&format!("{dir}/{at}")).exists();
            let said = log.contains(&format!("kept {dir}/web/target: web/src/"));
            let stays = now.is_none_or(|now| there(&format!("{now}/page.rs")));
            if !stays || now.is_some() != said || there("web/target") != now.is_some() {
                wrongs.push(format!("{name}, {road}: {log}"));
            }
            if there("web/node_modules") {
                wrongs.push(format!("{name}, {road}: left web/node_modules"));
            }
        }
    }
    assert!(wrongs.is_empty(), "{wrongs:#?}");
}

/// The price: a namesake of a file that the cycle deleted, right in a folder of build
/// output, keeps that folder. The others go, with one deeper in them too.
#[test]
fn a_namesake_of_a_deleted_file_keeps_its_folder_and_no_other() {
    let h = Host::new("tracked-namesake");
    let dir = h.ws("-7");
    write(
        format!("{dir}/.gitignore"),
        "target/\nnode_modules/\ndist/\n",
    );
    write(format!("{dir}/src/index.js"), "committed\n");
    write(format!("{dir}/src/main.js"), "committed\n");
    h.git(&dir, &["init", "-q", "-b", "main"]);
    h.git(&dir, &["add", "."]);
    h.git(&dir, &["-c", "user.name=t", "commit", "-qm", "one"]);
    mkdir(h.th("/repos"));
    h.git(&dir, &["clone", "-q", ".", &h.checkout()]);
    h.started_from(7, &dir, &h.worktree_head(&dir).unwrap());
    for built in [
        "dist/index.js",
        "node_modules/pkg/index.js",
        "target/debug/app",
    ] {
        write(format!("{dir}/{built}"), "x\n");
    }
    std::fs::remove_file(format!("{dir}/src/index.js")).unwrap();
    write(h.cycle_lock(7), "");
    let log = ended_of(&h, &h.t(""), "target node_modules dist");
    has(
        &log,
        &format!("kept {dir}/dist: src/index.js is not at its place"),
    );
    there(format!("{dir}/dist/index.js"));
    gone(format!("{dir}/node_modules"));
    gone(format!("{dir}/target"));
}

/// The names that begin with a dot are in the list too, and go on the same terms. The
/// harm: they stay until the workspace goes, and fill the disk.
#[test]
fn a_listed_name_with_a_dot_goes_as_every_other_does() {
    for road in ["ended", "hourly"] {
        let h = Host::new("tracked-dots");
        let dir = h.ws("-7");
        write(format!("{dir}/.gitignore"), ".venv/\n.cache/\n");
        write(format!("{dir}/site/.next/page.js"), "committed\n");
        h.git(&dir, &["init", "-q", "-b", "main"]);
        h.git(&dir, &["add", "."]);
        h.git(&dir, &["-c", "user.name=t", "commit", "-qm", "one"]);
        mkdir(h.th("/repos"));
        h.git(&dir, &["clone", "-q", ".", &h.checkout()]);
        h.started_from(7, &dir, &h.worktree_head(&dir).unwrap());
        write(format!("{dir}/.venv/bin/python"), "x\n");
        symlink("bin", format!("{dir}/.venv/link")).unwrap();
        // One that ignores itself, as its program leaves it.
        write(format!("{dir}/app/.pytest_cache/.gitignore"), "*\n");
        write(format!("{dir}/app/.pytest_cache/v/last"), "x\n");
        write(format!("{dir}/.cache/target/other"), "x\n");
        write(format!("{dir}/site/.next/page.js"), "work of this cycle\n");
        write(h.cycle_lock(7), "");
        let log = match road {
            "ended" => ended_of(&h, &h.t(""), tehas_core::settings::rules::CLEAN_DIRS),
            _ => hourly(&h, &dir),
        };
        gone(format!("{dir}/.venv"));
        gone(format!("{dir}/app/.pytest_cache"));
        there(format!("{dir}/.cache/target/other"));
        there(format!("{dir}/.git/HEAD"));
        there(format!("{dir}/site/.next/page.js"));
        has(&log, &format!("kept {dir}/site/.next: git tracks"));
    }
}
