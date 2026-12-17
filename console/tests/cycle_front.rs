//! The console in front of `tehasbot cycle`: what it refuses before
//! tehas-cycle runs, and which tehas-cycle and which commands it runs. What
//! tehas-cycle does is console/cycle/tests/cycle_*.rs. Moved from
//! test/cycle_front_test.sh.

mod common;

use common::{built, has, root, Run, World, SYSTEMCTL_BIN};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::Once;
use tehas_core::testing::{copy_exe, write_exe};

/// The tehas-cycle of this build (T_CYCLE).
fn cycle_binary() -> PathBuf {
    static BUILT: Once = Once::new();
    built("tehas-cycle", &BUILT)
}

/// Issue `@N@` as GitHub's REST read answers it, and what a ticket read asks
/// beside it: the cycle's own fixtures.
const ISSUE: &str = include_str!("../cycle/tests/fixtures/templates/issue-rest.json");
const BESIDE: &str = include_str!("../cycle/tests/fixtures/templates/ticket-beside.json");

/// A host with the store, tehas-cycle beside the console, the launcher of
/// tehasbot's cycle verb beside them, and the test seams: a work command of its own,
/// no status and no console to run, and no wait between retries. The
/// sandbox image has no label: no commit of it is on record.
fn host(name: &str) -> World {
    let w = World::new(&format!("cycle-front-{name}"));
    // An open issue, as GitHub's REST read answers it, with nothing beside
    // it for the read of its labels, and nothing else of GitHub.
    let issue = ISSUE.trim_end().replace("@N@", "7");
    let beside = BESIDE.trim_end().replace("@N@", "7");
    w.gh_stub(&format!(
        r#"case "$*" in
  "api repos/acme/widget/issues/7") echo '{issue}' ;;
  *"subIssues(first: 100"*) echo '{beside}' ;;
esac"#
    ));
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
    w
}

/// The cycle verb of the home, with the number of the open issue.
fn front(w: &World) -> Run {
    w.sh(&format!("{} 7", w.home.join("libexec/cycle").display()))
}

#[track_caller]
fn rc(r: &Run, want: i32) {
    assert_eq!(r.rc, want, "the exit of a run that printed:\n{}", r.out);
}

/// Nothing of GitHub was asked and no work command ran.
#[track_caller]
fn nothing_ran(w: &World) {
    assert_eq!(w.gh() + &w.calls("fake-work"), "");
}

#[test]
fn an_invalid_instance_runs_nothing_and_is_78() {
    let w = host("invalid-instance");
    w.instance(&[]);
    let r = front(&w);
    rc(&r, 78);
    nothing_ran(&w);
}

#[test]
fn the_old_report_setting_stops_with_78_before_anything_runs() {
    for v in ["rust", "bash"] {
        let w = host(&format!("report-{v}"));
        let line = format!("TEHAS_CYCLE_REPORT={v}");
        w.minimal(&[line.as_str()]);
        let r = front(&w);
        rc(&r, 78);
        has(
            &r.out,
            "TEHAS_CYCLE_REPORT is no longer read: the cycle's report has one form, so take the line out",
        );
        nothing_ran(&w);
    }
}

#[test]
fn without_the_program_nothing_starts_78_and_nothing_is_asked_of_github() {
    let w = host("no-program");
    let cycle = w.home.join("libexec/tehas-cycle");
    fs::remove_file(&cycle).unwrap();
    let r = front(&w);
    rc(&r, 78);
    has(&r.out, &format!("no tehas-cycle at {}", cycle.display()));
    nothing_ran(&w);
}

#[test]
fn a_cycle_that_runs_from_its_own_copy_runs_that_copies_tehas_cycle() {
    let w = host("own-copy");
    // The cycle asks the site what the number is before it runs anything:
    // #7 stands open there, as the front's fixture answers it. The stub
    // stands down for this run: the preflight keeps the operator's site
    // only where no test stub holds the callers on the gh of their PATH.
    w.site_issue("", "alice", tehas_ports::Relation::Outside);
    w.env("TEHAS_TEST_GH_STUB", "");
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
    let w = host("beside");
    w.set_env(&[]);
    // The cycle asks the site what the number is before it runs anything:
    // #7 stands open there, as the front's fixture answers it. The stub
    // stands down for this run: the preflight keeps the operator's site
    // only where no test stub holds the callers on the gh of their PATH.
    w.site_issue("", "alice", tehas_ports::Relation::Outside);
    w.env("TEHAS_TEST_GH_STUB", "");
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
