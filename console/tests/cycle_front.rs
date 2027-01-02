//! The console in front of `tehasbot cycle`: what it refuses before
//! tehas-cycle runs, and which tehas-cycle and which commands it runs. What
//! tehas-cycle does is console/cycle/tests/cycle_*.rs. Moved from
//! test/cycle_front_test.sh.

mod common;

use common::{built, has, root, Run, Stand, World, DOCKER_BIN, SYSTEMCTL_BIN};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Once;
use tehas_core::home::Home;
use tehas_core::testing::{copy_exe, write_exe};

/// The tehas-cycle of this build (T_CYCLE).
fn cycle_binary() -> PathBuf {
    static BUILT: Once = Once::new();
    built("tehas-cycle", &BUILT)
}

/// A host with the store, tehas-cycle beside the console, the launcher of
/// tehasbot's cycle verb beside them, and the test seams: a work command of its own,
/// no status and no console to run, and no wait between retries. The
/// sandbox image has no label: no commit of it is on record. The host is
/// served: its programs reach #7, open and opened by alice, over the real
/// sockets on the ports' fake, and the denied gh records any run that still
/// asks the gh of its PATH.
fn host(name: &str) -> (World, Stand) {
    let w = World::new(&format!("cycle-front-{name}"));
    // #7 stands open on the fake, as the cycle's preflight reads it.
    let site = tehas_ports::fake::World::new()
        .relation("alice", tehas_ports::Relation::Outside)
        .ticket(7, |t| t.title("The issue").text("").raw("").author("alice"));
    let s = w.serve(site);
    w.stub("fake-work", "");
    w.stub("fake-status", "");
    // lib beside the home, the way a host's tree has it (t_lib_link).
    symlink(root().join("lib"), w.home.join("lib")).unwrap();
    copy_exe(cycle_binary(), w.home.join("libexec/tehas-cycle")).unwrap();
    // The verb as bin/tehasbot of a host hands it to the front: the
    // directory of the program, the uid, the bash, and the words (t_verb).
    write_exe(
        w.home.join("libexec/cycle"),
        format!(
            "#!/usr/bin/env bash\nexec \"{}\" run \"$(cd \"${{0%/*}}\" && pwd)\" \"$EUID\" \"$BASH\" tehasbot cycle \"$@\"\n",
            w.console().display()
        ),
    )
    .unwrap();
    w.set_env(&[
        "TEHAS_WORK_CMD=fake-work",
        "TEHAS_STATUS_CMD=true",
        "TEHAS_CONSOLE_CMD=true",
        "TEHAS_CYCLE_RETRY_WAIT=0",
    ]);
    (w, s)
}

/// The cycle verb of the home, with the number of the open issue.
fn front(w: &World) -> Run {
    w.sh(&format!("{} 7", w.home.join("libexec/cycle").display()))
}

#[track_caller]
fn rc(r: &Run, want: i32) {
    assert_eq!(r.rc, want, "the exit of a run that printed:\n{}", r.out);
}

/// Nothing of the site was asked and no work command ran. The harness's
/// Drop checks the record of denied runs, so a case cannot forget that the
/// gh of the PATH was asked for either.
#[track_caller]
fn nothing_ran(w: &World, s: &Stand) {
    assert_eq!(w.calls("fake-work"), "");
    assert!(
        s.asked().is_empty(),
        "the run asked the site: {:?}",
        s.asked()
    );
    assert!(s.writes().is_empty(), "the run wrote: {:?}", s.writes());
}

/// The workspace of #7 as a clone of the project that ignores `target`, on record with
/// the commit it started from: only then is `target` build output.
fn ignored_target(w: &World, workspace: &Path) {
    let git = |words: &[&str]| {
        let mut git = tehas_core::testing::git();
        git.env("EMAIL", tehas_core::testing::EMAIL);
        let out = git.arg("-C").arg(workspace).args(words).output().unwrap();
        assert!(out.status.success(), "{words:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    fs::write(workspace.join(".gitignore"), "target/\n").unwrap();
    git(&["init", "-q"]);
    git(&["add", ".gitignore"]);
    git(&["-c", "user.name=t", "commit", "-qm", "one"]);
    let checkout = w.home.join("repos/widget");
    if !checkout.exists() {
        git(&["clone", "-q", ".", &checkout.display().to_string()]);
    }
    let start = git(&["rev-parse", "HEAD"]);
    fs::create_dir_all(Home::new(&w.home).cycles_dir()).unwrap();
    let work = workspace.display().to_string();
    let work = work.strip_suffix("-7").unwrap();
    let folders = tehas_core::issue_folders::Folders::of(work, "", 7);
    tehas_core::started_from::keep(&w.home, &folders, workspace, &[start.trim()]).unwrap();
}

/// The whole end of a cycle through the real programs: the report, and the real
/// console that cleans after it. A container of the issue may be at work in all of
/// this, so none of it goes until docker says that the container is gone. The start
/// was refused, or the cycle ended with a pull request: it is the same.
#[test]
fn all_that_an_issue_left_stays_at_the_end_until_docker_says_that_its_container_is_gone() {
    for (docker, stays) in [
        ("exit 1", true),
        ("[ \"$1\" != ps ] || echo tehas-work-7", true),
        ("[ \"$1\" != ps ] || echo tehas-work-71", false),
    ] {
        for work in ["exit 78", "exit 10"] {
            let (w, _s) = host("end-container");
            let scratch = w.home.join("scratch");
            w.minimal(&[&format!("TEHAS_SCRATCH_DIR={}", scratch.display())]);
            w.env("TEHAS_CONSOLE_CMD", &w.console().display().to_string());
            w.stub(DOCKER_BIN, docker);
            w.stub("fake-work", work);
            let works = w.home.join("work");
            fs::create_dir_all(&works).unwrap();
            fs::write(works.join(".tehas-workspaces"), "").unwrap();
            let left = [
                "widget-7/target/built",
                "widget-7.state/session",
                "widget-7.images/1.png",
                "../scratch/widget-7/in-use",
            ];
            for file in left {
                let file = works.join(file);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, "x").unwrap();
            }
            ignored_target(&w, &works.join("widget-7"));
            // A tree that a start set aside goes by its age and by no end.
            let aside = works.join("widget-7.before-retry.5/only-copy");
            fs::create_dir_all(aside.parent().unwrap()).unwrap();
            fs::write(&aside, "x").unwrap();
            let r = front(&w);
            assert_eq!(w.calls("fake-work"), "7\n", "{}", r.out);
            assert!(aside.exists(), "{}", r.out);
            for file in left {
                assert_eq!(
                    works.join(file).exists(),
                    stays,
                    "{docker}, {work}, {file}:\n{}",
                    r.out
                );
            }
            let said = "so all that #7 left on this host stays for the poll's sweep";
            assert_eq!(r.out.contains(said), stays, "{}", r.out);
        }
    }
}

#[test]
fn an_invalid_instance_runs_nothing_and_is_78() {
    let (w, s) = host("invalid-instance");
    w.instance(&[]);
    let r = front(&w);
    rc(&r, 78);
    nothing_ran(&w, &s);
}

#[test]
fn the_old_report_setting_stops_with_78_before_anything_runs() {
    for v in ["rust", "bash"] {
        let (w, s) = host(&format!("report-{v}"));
        let line = format!("TEHAS_CYCLE_REPORT={v}");
        w.minimal(&[line.as_str()]);
        let r = front(&w);
        rc(&r, 78);
        has(
            &r.out,
            "TEHAS_CYCLE_REPORT is no longer read: the cycle's report has one form, so take the line out",
        );
        nothing_ran(&w, &s);
    }
}

#[test]
fn without_the_program_nothing_starts_78_and_nothing_is_asked_of_github() {
    let (w, s) = host("no-program");
    let cycle = w.home.join("libexec/tehas-cycle");
    fs::remove_file(&cycle).unwrap();
    let r = front(&w);
    rc(&r, 78);
    has(&r.out, &format!("no tehas-cycle at {}", cycle.display()));
    nothing_ran(&w, &s);
}

#[test]
fn a_cycle_that_runs_from_its_own_copy_runs_that_copies_tehas_cycle() {
    let (w, _s) = host("own-copy");
    // The cycle asks the site what the number is before it runs anything:
    // #7 stands open there, on the served fake the host stands on.
    let copy = w.at().code_copies().join("cycle-7-1");
    fs::create_dir_all(copy.join("libexec")).unwrap();
    symlink(root().join("lib"), copy.join("lib")).unwrap();
    symlink(w.home.join("libexec/cycle"), copy.join("libexec/cycle")).unwrap();
    write_exe(
        copy.join("libexec/tehas-cycle"),
        format!(
            "#!/usr/bin/env bash\necho \"$1\" >>\"$T/calls/copy\"\nexec \"{}\" \"$@\"\n",
            cycle_binary().display()
        ),
    )
    .unwrap();
    fs::remove_file(w.home.join("libexec/tehas-cycle")).unwrap();
    let r = w.sh(&format!("{} 7", copy.join("libexec/cycle").display()));
    rc(&r, 0);
    fs::remove_dir_all(w.at().code_copies()).unwrap();
    // One word before the number: the front named the verb.
    assert_eq!(
        fs::read_to_string(w.t().join("calls/copy")).unwrap(),
        "cycle\n"
    );
    assert_eq!(
        w.calls(SYSTEMCTL_BIN),
        "--user start --no-block tehas-dispatch.service\n"
    );
}

#[test]
fn without_the_test_seams_it_runs_the_scripts_beside_it_not_names_on_path() {
    let (w, _s) = host("beside");
    w.set_env(&[]);
    // The cycle asks the site what the number is before it runs anything:
    // #7 stands open there, on the served fake the host stands on.
    // The shell run this case ports carried no TEHAS_CONSOLE; the harness
    // passes it to every run and nothing on this path reads it. If the case
    // grows, the difference matters.
    let tree = w.t().join("beside");
    for d in ["libexec", "lib", "bin"] {
        fs::create_dir_all(tree.join(d)).unwrap();
    }
    copy_exe(w.home.join("libexec/cycle"), tree.join("libexec/cycle")).unwrap();
    for e in fs::read_dir(root().join("lib")).unwrap() {
        let e = e.unwrap();
        if e.file_name().to_string_lossy().ends_with(".sh") {
            fs::copy(e.path(), tree.join("lib").join(e.file_name())).unwrap();
        }
    }
    copy_exe(w.t().join("bin/fake-work"), tree.join("bin/tehas")).unwrap();
    copy_exe(w.t().join("bin/fake-status"), tree.join("bin/tehasbot")).unwrap();
    copy_exe(cycle_binary(), tree.join("libexec/tehas-cycle")).unwrap();
    for name in ["tehas", "tehasbot", "tehas-work", "tehas-status"] {
        w.stub(name, "");
    }
    let r = w.sh(&format!("{} 7", tree.join("libexec/cycle").display()));
    rc(&r, 0);
    assert_eq!(w.calls("fake-work"), "work 7\n");
    assert_eq!(w.calls("fake-status"), "status\n");
    for name in ["tehas", "tehasbot", "tehas-work", "tehas-status"] {
        assert_eq!(w.calls(name), "");
    }
}
