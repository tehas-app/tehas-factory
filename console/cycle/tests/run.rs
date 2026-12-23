//! `tehas-cycle run`: the cycle runs from its own copy of the install, or
//! from the install when the copy cannot be made.

mod common;

use common::{has, lacks, World};
use std::fs;
use std::path::Path;
use std::process::Command;
use tehas_core::home::{Home, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, link_exe, write_exe};

/// A home whose tehasbot prints where it runs from and what it was given.
fn home(name: &str) -> TestDir {
    let h = TestDir::new(&format!("run-{name}"));
    for t in ["bin", "libexec", "lib"] {
        fs::create_dir_all(h.join(t)).unwrap();
    }
    let bot = h.join("bin/tehasbot");
    write_exe(&bot, "#!/bin/sh\necho \"$0 $* pid=$$\"\n").unwrap();
    h
}

fn run(h: &Path) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"))
        .args(["run", "7"])
        .env("TEHAS_HOME", h)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn the_cycle_runs_from_its_copy_named_for_its_pid() {
    let h = home("copy");
    // A copy of a process that is gone: pid 0 is never a process's.
    fs::create_dir_all(Home::new(h.path()).code_copies().join("cycle-3-0")).unwrap();
    let (out, err) = run(&h);
    let pid = out.trim().rsplit("pid=").next().unwrap();
    let dir = Home::new(h.path())
        .code_copies()
        .join(format!("cycle-7-{pid}"));
    assert_eq!(
        out.trim(),
        format!("{}/bin/tehasbot cycle 7 pid={pid}", dir.display())
    );
    assert!(
        err.contains(&format!("tehas-cycle: #7 runs from {}", dir.display())),
        "{err}"
    );
    assert!(!Home::new(h.path()).code_copies().join("cycle-3-0").exists());
}

/// The console of an install, as far as a cycle's start goes through it: the
/// front runs the `tehas-cycle` beside it with no console named in the
/// environment, and the token command answers the token its home keeps for
/// the row it is asked.
fn console() -> String {
    let home = Home::new("$TEHAS_HOME");
    format!(
        r#"#!/bin/sh
echo "$0 $*" >>"$T/calls/console"
case $1 in
front) here=$2; shift 5; exec "$here/tehas-cycle" "$@" --work fake-work --status-cmd fake-status --console "$0" ;;
tehasbot) case $* in *--cycle) exec cat "{}/token" ;; *) exec cat "{}/token" ;; esac ;;
esac
"#,
        home.token_dir(TokenDir::Cycle).display(),
        home.token_dir(TokenDir::App).display()
    )
}

/// A host for the start of the unit, copy and all: `tehas-cycle run`, the
/// copy's own `tehasbot`, and the cycle asking for its token from the copy
/// while the home keeps it.
fn installed(name: &str) -> World {
    let mut w = World::new(name);
    for t in ["bin", "lib"] {
        fs::create_dir_all(w.home.join(t)).unwrap();
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    copy_exe(root.join("bin/tehasbot"), w.home.join("bin/tehasbot")).unwrap();
    let cycle = env!("CARGO_BIN_EXE_tehas-cycle");
    link_exe(cycle, w.home.join("libexec/tehas-cycle")).unwrap();
    write_exe(w.home.join("libexec/console"), console()).unwrap();
    w.env("TEHAS_CONSOLE_CMD", "");
    w
}

#[test]
fn a_cycle_run_from_its_copy_carries_the_token_its_home_keeps() {
    let w = installed("run-token");
    w.work("env >\"$T/calls/env\"");
    let r = w.exec(&["run", "7"]);
    let copies = Home::new(&w.home).code_copies();
    has(
        &r.out,
        &format!("#7 runs from {}/cycle-7-", copies.display()),
    );
    let asked = w.calls("console");
    has(&asked, &format!("{}/cycle-7-", copies.display()));
    has(&asked, "/libexec/console tehasbot adapter-token\n");
    lacks(&r.out, "carries no token");
    has(&w.calls("fake-work"), "7");
    // The host's token stays in the supervisor: no child and no line has it.
    has(&w.calls("env"), "TEHAS_HOME=");
    lacks(&w.calls("env"), "ghs_app");
    lacks(&r.out, "ghs_app");
}

/// Every write the supervisor makes in a cycle is one the row it asks may
/// make, by the table the mint narrows with.
#[test]
fn the_row_the_supervisor_asks_holds_each_write_of_its_cycle() {
    use tehas_ports::{PortName, Scope, Write};
    let mut w = installed("run-row");
    let world = common::site_of(&w);
    let stand = w.stand_on(&world, |f| f);
    let r = w.exec(&["run", "7"]);
    let asked = w.calls("console");
    let asks: Vec<&str> = asked
        .lines()
        .filter(|l| l.contains(" adapter-token"))
        .collect();
    assert!(!asks.is_empty(), "{}", r.out);
    let calls = stand.site.asked();
    let writes: Vec<_> = calls.iter().filter(|c| c.write.is_some()).collect();
    for want in [
        |w: &Write| matches!(w, Write::Unmark { .. }),
        |w: &Write| matches!(w, Write::Mark { .. }),
        |w: &Write| matches!(w, Write::TicketNote { .. }),
    ] {
        let made = |c: &&tehas_ports::fake::Call| c.write.as_ref().is_some_and(want);
        assert!(writes.iter().any(made), "{writes:?}\n{}", r.out);
    }
    for ask in asks {
        let scope = match ask.rsplit(' ').next() {
            Some("adapter-token") => Scope::Full,
            Some("--cycle") => Scope::Session,
            Some("--lend") => Scope::CycleMerge,
            _ => panic!("a row of no supervisor: {ask}"),
        };
        let may = tehas_adapter_api::stamp::permissions(scope, false);
        for call in &writes {
            let what = match call.op.port() {
                PortName::CodeHost => "pull_requests",
                _ => "issues",
            };
            assert!(may.contains(&(what, "write")), "{ask}: {call:?}");
        }
    }
}

#[test]
fn a_copy_that_cannot_be_made_runs_the_install() {
    let h = home("fallback");
    fs::remove_dir_all(h.join("lib")).unwrap();
    let (out, err) = run(&h);
    assert!(
        out.starts_with(&format!("{}/bin/tehasbot cycle 7 ", h.display())),
        "{out}"
    );
    assert!(
        err.contains("#7 runs from the install: its own copy could not be made"),
        "{err}"
    );
}

#[test]
fn a_home_that_is_not_absolute_is_refused() {
    let out = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"))
        .args(["run", "7"])
        .env("TEHAS_HOME", "tehas")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(78));
}

#[test]
fn a_planning_turn_runs_its_program_from_its_copy() {
    let h = home("plan");
    let tehas = h.join("bin/tehas");
    write_exe(&tehas, "#!/bin/sh\necho \"$0 $* pid=$$\"\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"))
        .args(["pin", "plan", "7", "plan", "7", "--out", "o"])
        .env("TEHAS_HOME", h.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let out = String::from_utf8(out.stdout).unwrap();
    let pid = out.trim().rsplit("pid=").next().unwrap();
    let dir = Home::new(h.path())
        .code_copies()
        .join(format!("plan-7-{pid}"));
    assert_eq!(
        out.trim(),
        format!("{}/bin/tehas plan 7 --out o pid={pid}", dir.display())
    );
}

#[test]
fn a_planning_turn_names_a_command_of_tehas_only() {
    for program in ["../bin/tehasbot", "", ".hidden"] {
        let out = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"))
            .args(["pin", "plan", "7", program])
            .env("TEHAS_HOME", "/nonexistent")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(64), "{program}");
    }
}
