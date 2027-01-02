//! What stops a poll before it starts, and what runs around its decision:
//! the repository, the pause, invalid settings, the arguments, tidy, the
//! size hold's label change and the records of an older tehas. The site
//! answers from the ports' fake, served as the operator's site: a guard that
//! stops a poll stops it with no ask of the site and no run of gh, the
//! denied one included.

mod common;

use common::{
    credited_mark, has, lacks, no_gh_ran, pin_ready, ready_credit, ready_mark, root, served_world,
    World, MINIMAL, READY_MARK, READY_PIN,
};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tehas_adapter_api::serve::Served;
use tehas_core::home::{self, Home};
use tehas_core::testing::{copy_exe, write_exe};

/// A field the row of markers.tsv does not mark optional cannot go missing
/// from a `marker`: the old silent drop let a misspelt name pass a `lacks`
/// check vacuously.
#[test]
#[should_panic(expected = "not optional and not given")]
fn marker_panics_on_a_missing_field_that_is_not_optional() {
    common::words::marker(
        "Park",
        &[
            ("issue", "5"),
            ("step", "develop"),
            ("provider", "0"),
            ("sig", "a"),
        ],
    );
}

/// The site of a guard case: the empty project of the instance's own name.
fn site() -> tehas_ports::fake::World {
    tehas_ports::fake::World::new().named("acme/widget")
}

/// A host of a guard case: the harness world with no stub gh, its site
/// served from the ports' fake. Keep the returned host alive while the case
/// runs commands.
fn host(name: &str) -> (World, Served) {
    served_world(&site(), name, 1)
}

/// The served branch back after a reset(): reset() takes the adapter host
/// away with the home's libexec and forgets the run environment, so the
/// sockets and the branch word go back before the next command.
fn serve_back(w: &World, served: &Served) {
    w.home_file("libexec/tehas-adapter", "");
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    w.env(tehas_core::features::TEST_VAR, "adapter");
}

fn tehasbot(w: &World) -> String {
    w.front()
        .join("bin/tehasbot")
        .to_string_lossy()
        .into_owned()
}

/// `tehasbot dispatch <words>` as a bash snippet, for a case that sends a
/// stream elsewhere.
fn dispatch_sh(w: &World, words: &str) -> common::Run {
    w.sh(&format!("\"{}\" dispatch {words}", tehasbot(w)))
}

fn wake(w: &World, words: &str) -> common::Run {
    w.sh(&format!(
        "\"{}\" wake {words}",
        w.front().join("bin/tehas").display()
    ))
}

fn set_origin(w: &World, url: &str) {
    let out = tehas_core::testing::git()
        .arg("-C")
        .arg(w.checkout())
        .args(["remote", "set-url", "origin", url])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// Neither state/ nor logs/ is in the home.
#[track_caller]
fn no_state_or_logs(w: &World) {
    assert!(
        !Home::new(&w.home).state_dir().exists(),
        "the state dir was made"
    );
    assert!(!w.home.join("logs").exists(), "logs/ was made");
}

fn rm_state_and_logs(w: &World) {
    for d in ["state", "logs"] {
        let _ = fs::remove_dir_all(w.home.join(d));
    }
}

fn instance_with(w: &World, more: &[&str]) {
    let mut lines = MINIMAL.to_vec();
    lines.extend_from_slice(more);
    w.instance(&lines);
}

/// A poll program that says it ran.
fn rust_poll(w: &World) {
    w.stub("rust-poll", "#!/bin/sh\necho \"rust poll: $*\"\n");
    w.env_always(
        "TEHAS_DISPATCH_CMD",
        &w.t().join("bin/rust-poll").to_string_lossy(),
    );
}

/// bin/tehas and bin/tehasbot of this checkout in `tree`, with the console
/// in its libexec and lib/ beside them, as a host has them (t_front).
fn front_tree(w: &World, tree: &Path) {
    fs::create_dir_all(tree.join("bin")).unwrap();
    fs::create_dir_all(tree.join("libexec")).unwrap();
    std::os::unix::fs::symlink(root().join("lib"), tree.join("lib")).unwrap();
    for verb in ["tehas", "tehasbot"] {
        copy_exe(root().join("bin").join(verb), tree.join("bin").join(verb)).unwrap();
    }
    copy_exe(w.console(), tree.join("libexec/console")).unwrap();
}

#[test]
fn a_checkout_of_another_repository_stops_everything() {
    let (w, served) = host("guard");
    set_origin(&w, &w.t().join("git/acme/other").to_string_lossy());
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "is a checkout of");
    has(&r.out, "not of acme/widget");
    no_gh_ran(&w);
    drop(served);
}

/// Every file under `dir` with what it holds.
fn tree(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut all = std::collections::BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                todo.push(p);
            } else {
                all.insert(p.clone(), fs::read(&p).unwrap_or_default());
            }
        }
    }
    all
}

/// A test build's clock that is no Unix time stops the poll with 78 before
/// its lock and before any write, as the store stops on its own clock.
#[test]
fn a_test_clock_that_is_no_unix_time_stops_the_poll_with_78_and_writes_nothing() {
    let (w, served) = host("guard");
    let home = w.checkout().join("../..");
    for bad in ["soon", "0", "-1", "17e8"] {
        let before = tree(&home);
        w.env("TEHAS_DISPATCH_TEST_NOW", bad);
        let r = w.poll();
        assert_eq!(r.rc, 78, "{bad:?}: {}", r.out);
        has(
            &r.out,
            "tehas-dispatch: TEHAS_DISPATCH_TEST_NOW is not a Unix time",
        );
        assert!(tree(&home) == before, "{bad:?}: the home changed");
        no_gh_ran(&w);
    }
    assert!(!w.dispatch_json().exists());
    drop(served);
}

/// A refresh of a pull request stops on that clock the same way. Its help
/// and its misuse read no clock and keep their own exits.
#[test]
fn a_test_clock_that_is_no_unix_time_stops_a_refresh_with_78_and_writes_nothing() {
    let (w, served) = host("guard");
    let home = w.checkout().join("../..");
    let refresh = |words: &str| {
        w.sh(&format!(
            "\"$T/dispatch/libexec/tehas-dispatch\" refresh {words}"
        ))
    };
    for bad in ["soon", "0", "-1", "17e8"] {
        let before = tree(&home);
        w.env("TEHAS_DISPATCH_TEST_NOW", bad);
        let r = refresh("--pr 50");
        assert_eq!(r.rc, 78, "{bad:?}: {}", r.out);
        has(
            &r.out,
            "tehas-dispatch: TEHAS_DISPATCH_TEST_NOW is not a Unix time",
        );
        assert!(tree(&home) == before, "{bad:?}: the home changed");
        no_gh_ran(&w);
        let r = refresh("--help");
        assert_eq!(r.rc, 0, "{bad:?}: {}", r.out);
        let r = refresh("--pr");
        assert_eq!(r.rc, 64, "{bad:?}: {}", r.out);
        assert!(tree(&home) == before, "{bad:?}: the home changed");
    }
    drop(served);
}

#[test]
fn origin_ending_in_a_longer_name_is_not_acme_widget() {
    let (w, served) = host("guard");
    set_origin(&w, "https://github.com/notacme/widget.git");
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    drop(served);
}

#[test]
fn the_poll_is_tehas_dispatch_with_its_arguments() {
    let (w, served) = host("guard");
    rust_poll(&w);
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "rust poll: poll --dry-run");
    no_gh_ran(&w);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "rust poll: poll");
    drop(served);
}

#[test]
fn tehas_dispatcher_rust_is_the_same_poll() {
    let (w, served) = host("guard");
    rust_poll(&w);
    instance_with(&w, &["TEHAS_DISPATCHER=rust"]);
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "rust poll: poll --dry-run");
    drop(served);
}

#[test]
fn tehas_dispatcher_v_stops_the_poll_with_78_before_it_runs() {
    let (w, served) = host("guard");
    for v in ["bash", "perl"] {
        w.reset();
        serve_back(&w, &served);
        rust_poll(&w);
        instance_with(&w, &[&format!("TEHAS_DISPATCHER={v}")]);
        let r = w.dispatch(&["--dry-run"]);
        assert_eq!(r.rc, 78, "{v}: {}", r.out);
        has(
            &r.out,
            "TEHAS_DISPATCHER is set and this version of tehas has no bash poll",
        );
        lacks(&r.out, "rust poll");
        no_gh_ran(&w);
    }
    drop(served);
}

#[test]
fn a_poll_program_that_cannot_run_stops_the_poll_with_78_and_calls_nothing() {
    let (w, served) = host("guard");
    let bin = w.t().join("bin");
    let plain = bin.join("plain-file");
    fs::write(&plain, "").unwrap();
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o644)).unwrap();
    for program in [bin.join("no-such-poll"), plain.clone(), bin.clone()] {
        w.env_always("TEHAS_DISPATCH_CMD", &program.to_string_lossy());
        let r = w.poll();
        assert_eq!(r.rc, 78, "{}", r.out);
        has(
            &r.out,
            &format!(
                "tehas: {} is not installed (run install.sh)",
                program.display()
            ),
        );
        no_gh_ran(&w);
    }
    fs::remove_file(&plain).unwrap();
    let not = bin.join("not-a-program");
    let try_bytes = |bytes: &[u8], want: &str| {
        write_exe(&not, bytes).unwrap();
        w.env_always("TEHAS_DISPATCH_CMD", &not.to_string_lossy());
        let r = w.poll();
        assert_eq!(r.rc, 78, "{bytes:?}: {}", r.out);
        has(&r.out, want);
        no_gh_ran(&w);
    };
    for bytes in [&b""[..], b"\n", b"not a program\n", b"\x01\x02\x03\x04\x05"] {
        try_bytes(bytes, "is not installed (run install.sh)");
    }
    let cannot = format!("tehas: {} cannot run (run install.sh)", not.display());
    for bytes in [&b"\x7fELF\x02\x01\x01"[..], b"#!/no/such/interpreter\n"] {
        try_bytes(bytes, &cannot);
    }
    drop(served);
}

#[test]
fn with_no_tehas_dispatch_cmd_the_poll_is_the_program_beside_the_command() {
    let (w, served) = host("guard");
    let tree = w.t().join("wrapper");
    front_tree(&w, &tree);
    let run = |words: &str| {
        w.sh(&format!(
            "env -u TEHAS_DISPATCH_CMD -u TEHAS_HEALTH_CMD \"{}/bin/tehasbot\" dispatch {words}",
            tree.display()
        ))
    };
    let r = run("");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!(
            "tehas: {}/libexec/tehas-dispatch is not installed (run install.sh)",
            tree.display()
        ),
    );
    write_exe(
        tree.join("libexec/tehas-dispatch"),
        "#!/bin/sh\necho \"beside it: $*\"\n",
    )
    .unwrap();
    let r = run("--dry-run");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "beside it: poll --dry-run");
    drop(served);
}

#[test]
fn a_missing_checkout_stops_before_any_label_changes_even_with_tehas_branch_set() {
    let (w, served) = host("guard");
    let nowhere = w.t().join("nowhere");
    instance_with(
        &w,
        &[
            "TEHAS_BRANCH=main",
            &format!("TEHAS_WORK_REPO={}", nowhere.display()),
        ],
    );
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!("no product checkout at {}", nowhere.display()),
    );
    no_gh_ran(&w);
    assert!(!nowhere.exists());
    drop(served);
}

#[test]
fn an_invalid_instance_makes_no_call_at_all_and_exits_78() {
    let (w, served) = host("guard");
    w.instance(&[
        "TEHAS_ADAPTER_APP_ID=1",
        "TEHAS_CONTROL_ISSUE=1",
        "TEHAS_ALLOWED_LABELERS=alice",
    ]);
    rm_state_and_logs(&w);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "tehas: TEHAS_REPO is not set");
    no_gh_ran(&w);
    assert_eq!(w.started(), "");
    no_state_or_logs(&w);
    drop(served);
}

#[test]
fn an_empty_labeller_list_does_not_widen_who_may_label() {
    let (w, served) = host("guard");
    instance_with(&w, &["TEHAS_ALLOWED_LABELERS=''"]);
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    no_gh_ran(&w);
    drop(served);
}

// The poll's own guard. tehas-dispatch reads its settings from the
// environment, with no shell before it that loaded them, so it names what it
// needs: the settings an instance has to set itself, which `console settings
// required` answers, and those a load always leaves set.

/// The settings a run of tehas-dispatch with no load says are missing.
fn poll_needs(w: &World) -> Vec<String> {
    let r = w.sh(&format!(
        "TEHAS_HOME= \"{}\" poll --dry-run",
        w.dispatcher().display()
    ));
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "not set: load the instance's settings first (lib/config.sh, tehas_load)",
    );
    let needs = r.out.split(" not set:").next().unwrap();
    needs
        .trim_start_matches("tehas-dispatch: ")
        .split_whitespace()
        .map(|s| s.replace(',', ""))
        .collect()
}

#[test]
fn tehas_dispatch_names_every_setting_a_run_with_no_load_is_missing() {
    let (w, served) = host("guard");
    rm_state_and_logs(&w);
    let needs = poll_needs(&w);
    no_state_or_logs(&w);
    let r = w.sh(&format!("\"{}\" settings required", w.console().display()));
    let instance_needs: Vec<&str> = r.out.split_whitespace().collect();
    assert!(!instance_needs.is_empty(), "{}", r.out);
    for name in instance_needs {
        assert!(needs.iter().any(|n| n == name), "{name} not in {needs:?}");
    }
    drop(served);
}

#[test]
fn tehas_dispatch_stops_a_run_with_no_missing_and_names_it() {
    let (w, served) = host("guard");
    let needs = poll_needs(&w);
    assert!(!needs.is_empty());
    for missing in needs {
        w.reset();
        serve_back(&w, &served);
        let r = w.sh(&format!(
            ". \"{}/lib/config.sh\" && tehas_load && unset {missing} && \"{}\" poll --dry-run",
            root().display(),
            w.dispatcher().display()
        ));
        assert_eq!(r.rc, 78, "{missing}: {}", r.out);
        assert_eq!(
            r.out.split(" not set:").next().unwrap(),
            format!("tehas-dispatch: {missing}")
        );
        no_gh_ran(&w);
        assert_eq!(w.started(), "");
    }
    drop(served);
}

#[test]
fn tehas_dispatch_stops_a_run_whose_tehas_issue_types_no_load_would_take() {
    let (w, served) = host("guard");
    let r = w.sh(&format!(
        ". \"{}/lib/config.sh\" && tehas_load && TEHAS_ISSUE_TYPES=bug=Bug \"{}\" poll --dry-run",
        root().display(),
        w.dispatcher().display()
    ));
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "tehas-dispatch: TEHAS_ISSUE_TYPES is not valid: bug is no kind",
    );
    no_gh_ran(&w);
    assert_eq!(w.started(), "");
    drop(served);
}

// Arguments. A poll starts only from an argument this command knows, and the
// check runs before the instance settings are read.

#[test]
fn help_prints_the_usage_of_the_command_and_calls_nothing() {
    let (w, served) = host("guard");
    let r = dispatch_sh(&w, "--help 2>/dev/null");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "Usage:");
    has(&r.out, "tehas dispatch --dry-run");
    lacks(&r.out, "set -uo pipefail");
    no_gh_ran(&w);
    assert_eq!(w.started(), "");
    drop(served);
}

#[test]
fn h_is_the_same_as_help() {
    let (w, served) = host("guard");
    let r = dispatch_sh(&w, "-h 2>/dev/null");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "Usage:");
    no_gh_ran(&w);
    drop(served);
}

#[test]
fn help_writes_to_standard_output_and_nothing_to_standard_error() {
    let (w, served) = host("guard");
    let r = dispatch_sh(&w, "--help 1>/dev/null");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "");
    drop(served);
}

#[test]
fn help_answers_on_a_host_with_no_instance_settings_yet() {
    let (w, served) = host("guard");
    w.instance(&[]);
    rm_state_and_logs(&w);
    let r = w.dispatch(&["--help"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "Usage:");
    lacks(&r.out, "TEHAS_REPO is not set");
    no_gh_ran(&w);
    no_state_or_logs(&w);
    drop(served);
}

#[test]
fn a_mistyped_argument_starts_no_poll_and_creates_nothing() {
    let (w, served) = host("guard");
    rm_state_and_logs(&w);
    let r = w.dispatch(&["--dryrun"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --dryrun");
    has(&r.out, "Usage:");
    lacks(&r.out, "would run a cycle");
    no_gh_ran(&w);
    assert_eq!(w.started(), "");
    no_state_or_logs(&w);
    drop(served);
}

#[test]
fn an_unknown_argument_is_reported_on_standard_error_never_as_a_poll() {
    let (w, served) = host("guard");
    let r = dispatch_sh(&w, "--dryrun 2>/dev/null");
    assert_eq!(r.rc, 64, "{}", r.out);
    lacks(&r.out, "unknown argument");
    let r = dispatch_sh(&w, "--dryrun 1>/dev/null");
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --dryrun");
    has(&r.out, "Usage:");
    drop(served);
}

#[test]
fn an_unknown_argument_is_refused_before_the_instance_settings_are_read() {
    let (w, served) = host("guard");
    rm_state_and_logs(&w);
    w.instance(&[
        "TEHAS_ADAPTER_APP_ID=1",
        "TEHAS_CONTROL_ISSUE=1",
        "TEHAS_ALLOWED_LABELERS=alice",
    ]);
    let r = w.dispatch(&["--dryrun"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "unknown argument: --dryrun");
    lacks(&r.out, "TEHAS_REPO is not set");
    no_gh_ran(&w);
    drop(served);
}

#[test]
fn an_unknown_option_is_refused_too_whatever_it_looks_like() {
    let (w, served) = host("guard");
    for arg in ["-x", "--dry-run=1", "7", "--"] {
        let r = w.dispatch(&[arg]);
        assert_eq!(r.rc, 64, "{arg}: {}", r.out);
        has(&r.out, &format!("tehas dispatch: unknown argument: {arg}"));
    }
    no_gh_ran(&w);
    drop(served);
}

#[test]
fn an_empty_argument_is_an_argument_not_a_poll() {
    let (w, served) = host("guard");
    let r = w.dispatch(&[""]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument:");
    no_gh_ran(&w);
    assert_eq!(w.started(), "");
    drop(served);
}

fn again(w: &World) -> PathBuf {
    Home::new(&w.home).state(home::State::DispatchAgain)
}

#[test]
fn soon_writes_the_file_the_path_unit_starts_a_poll_on_and_polls_nothing_itself() {
    let (w, served) = host("guard");
    fs::create_dir_all(Home::new(&w.home).state_dir()).unwrap();
    let _ = fs::remove_file(again(&w));
    let r = w.dispatch(&["--soon"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "tehas dispatch: a poll is asked for ({})",
            again(&w).display()
        ),
    );
    assert!(again(&w).exists());
    no_gh_ran(&w);
    assert_eq!(w.started(), "");
    let r = w.dispatch(&["--soon"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(again(&w).exists());
    drop(served);
}

#[test]
fn soon_with_no_state_directory_says_it_could_not_write_the_file() {
    let (w, served) = host("guard");
    let _ = fs::remove_dir_all(Home::new(&w.home).state_dir());
    let r = w.dispatch(&["--soon"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!("tehas dispatch: could not write {}", again(&w).display()),
    );
    no_gh_ran(&w);
    drop(served);
}

#[test]
fn tehas_wake_asks_for_a_poll_as_soon_does_and_polls_nothing_itself() {
    let (w, served) = host("guard");
    fs::create_dir_all(Home::new(&w.home).state_dir()).unwrap();
    let _ = fs::remove_file(again(&w));
    let r = wake(&w, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!("tehas wake: a poll is asked for ({})", again(&w).display()),
    );
    assert!(again(&w).exists());
    no_gh_ran(&w);
    assert_eq!(w.started(), "");
    let r = wake(&w, "--json");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, r#"{"api":1,"asked":true}"#);
    let sample = fs::read_to_string(root().join("api/wake.sample.json")).unwrap();
    assert_eq!(common::jq(".", &sample), r.out);
    drop(served);
}

#[test]
fn tehas_wake_is_taken_while_the_factory_is_paused_the_poll_it_asks_for_starts_nothing() {
    let (w, served) = host("guard");
    w.pause_flag(r#"{"at": "2026-10-17T14:00:00Z", "reason": "test"}"#);
    let r = wake(&w, "--json");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, r#"{"api":1,"asked":true}"#);
    assert!(again(&w).exists());
    drop(served);
}

#[test]
fn tehas_wake_with_no_state_directory_says_so_and_json_says_asked_false() {
    let (w, served) = host("guard");
    let _ = fs::remove_dir_all(Home::new(&w.home).state_dir());
    let r = wake(&w, "--json");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, r#"{"api":1,"asked":false}"#);
    has(
        &r.out,
        &format!("tehas wake: could not write {}", again(&w).display()),
    );
    drop(served);
}

#[test]
fn tehas_wake_refuses_an_argument_it_does_not_know_and_writes_nothing() {
    let (w, served) = host("guard");
    fs::create_dir_all(Home::new(&w.home).state_dir()).unwrap();
    let _ = fs::remove_file(again(&w));
    let r = wake(&w, "--soon");
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "usage: tehas wake [--json]");
    assert!(!again(&w).exists());
    drop(served);
}

#[test]
fn tehas_wake_stops_with_78_on_settings_it_cannot_load_and_writes_nothing() {
    let (w, served) = host("guard");
    fs::create_dir_all(Home::new(&w.home).state_dir()).unwrap();
    let _ = fs::remove_file(again(&w));
    w.instance(&["TEHAS_REPO=acme/widget"]);
    let r = wake(&w, "");
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(!again(&w).exists());
    drop(served);
}

#[test]
fn two_arguments_are_refused_not_combined() {
    let (w, served) = host("guard");
    rm_state_and_logs(&w);
    let r = w.dispatch(&["--dry-run", "--help"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --help");
    lacks(&r.out, "would run a cycle");
    no_gh_ran(&w);
    no_state_or_logs(&w);
    drop(served);
}

#[test]
fn the_same_argument_twice_is_refused_too() {
    let (w, served) = host("guard");
    let r = w.dispatch(&["--dry-run", "--dry-run"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "unknown argument: --dry-run");
    no_gh_ran(&w);
    drop(served);
}

#[test]
fn help_with_another_argument_is_still_an_unknown_invocation() {
    let (w, served) = host("guard");
    let r = w.dispatch(&["--help", "--dry-run"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --dry-run");
    no_gh_ran(&w);
    drop(served);
}

#[test]
fn a_poll_that_stops_before_the_bots_login_runs_no_tidy() {
    // The site's project answers another name than the instance and the
    // checkout carry: the poll stops on the name read, before the bot's
    // login, and runs no tidy.
    let world = tehas_ports::fake::World::new().named("acme/gadget");
    let (w, served) = served_world(&world, "guard-repo", 1);
    w.slots(1, &[]);
    set_origin(&w, "https://example.test/acme/widget.git");
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(w.calls("fake-tidy"), "");
    drop(served);
}

// install.sh imports the records of an older tehas into the store. One still
// on disk is an import that failed or a cycle that ran old code across the
// update: the poll would read no record for it and act on that, so it stops
// before the site (D2).
// A name that ends in a slash is a directory.
const OLD_IN_CYCLES: &[&str] = &[
    "5.approved.json",
    "5.park",
    "5.by",
    "5.requeued",
    "5.taken",
    "5.rukas",
    "5.quiet",
    "5.image",
    "5.settings",
    "5.branch",
    "5.history.jsonl",
    "plan-5.history.jsonl",
];
const OLD_IN_STATE: &[&str] = &[
    "park-5.id",
    "park-5.json",
    "plan-5.json",
    "plan-5.json.brief",
    "plan-5.json.answer",
    "plan-5.json.turn",
    "plan-5.json.keep/",
    "plan-5.history.jsonl",
];

/// Each old record's path, and whether it is a directory.
fn old_records(w: &World) -> Vec<(PathBuf, bool)> {
    let home = Home::new(&w.home);
    let under = |dir: PathBuf, names: &[&str]| -> Vec<(PathBuf, bool)> {
        names
            .iter()
            .map(|n| (dir.join(n.trim_end_matches('/')), n.ends_with('/')))
            .collect()
    };
    let mut all = under(home.cycles_dir(), OLD_IN_CYCLES);
    all.extend(under(home.state_dir(), OLD_IN_STATE));
    all
}

fn rm_park_files(w: &World) {
    for f in w.files(&Home::new(&w.home).state_dir()) {
        if f.starts_with("park-") {
            let _ = fs::remove_file(Home::new(&w.home).state_dir().join(f));
        }
    }
}

#[test]
fn an_old_record_file_stops_the_poll_and_a_dry_run_at_78_before_any_call_to_github() {
    let (w, served) = host("guard");
    for (path, dir) in old_records(&w) {
        let old = path.display();
        w.reset();
        serve_back(&w, &served);
        rm_park_files(&w);
        fs::create_dir_all(w.cycles_dir()).unwrap();
        if dir {
            fs::create_dir_all(&path).unwrap();
        } else {
            w.home_file(&path, "{}\n");
        }
        let r = w.poll();
        assert_eq!(r.rc, 78, "{old}: {}", r.out);
        has(&r.out, &format!("ERROR: records of an older tehas at {}; this release does not import them: move them out of state/", path.display()));
        no_gh_ran(&w);
        assert_eq!(w.started(), "");
        let r = w.dispatch(&["--dry-run"]);
        assert_eq!(r.rc, 78, "{old}: {}", r.out);
        no_gh_ran(&w);
        if path.is_dir() {
            fs::remove_dir_all(&path).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
    }
    drop(served);
}

const OWED_SANDBOX_LINE: &str = "wait: an update still owes the sandbox image: no cycle starts until tehas update --pending has ended well";

#[test]
fn a_dry_poll_names_an_owed_sandbox_instead_of_its_starts() {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let (ready, asked) = ready_credit(&site);
    let ticket = |n: u64, t: tehas_ports::fake::TicketSpec| {
        t.title(&format!("Issue {n}"))
            .text(common::WORDS)
            .mark(ready.clone())
            .seeded(asked.clone())
    };
    let world = site.ticket(7, |t| ticket(7, t)).ticket(8, |t| ticket(8, t));
    let (w, served) = served_world(&world, "guard-dry-sandbox", 2);
    pin_ready(&w);
    let owed = Home::new(&w.home).state(home::State::UpdatePending);
    w.home_file(&owed, "sandbox\n");
    let starts = Home::new(&w.home).state(home::State::Starts);
    let kept = "keep these bytes\n";
    w.home_file(&starts, kept);

    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out.matches(OWED_SANDBOX_LINE).count(), 1, "{}", r.out);
    lacks(&r.out, "would run a cycle for #7");
    lacks(&r.out, "would run a cycle for #8");
    lacks(&r.out, "would put ");
    // The plan's own line on no start: the poll says the one on the status
    // before it decides anything.
    has(&r.out, "would update the checkout, ");
    has(
        &r.out,
        "would run the status, which gives the shipped label to ",
    );
    assert_eq!(fs::read(&starts).unwrap(), kept.as_bytes());
    assert_eq!(w.started(), "");

    fs::remove_file(&starts).unwrap();
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!starts.exists(), "the dry poll wrote state/starts.json");

    fs::remove_file(&owed).unwrap();
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "would run a cycle for #7");
    has(&r.out, "would run a cycle for #8");
    lacks(&r.out, "owes the sandbox image");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
    drop(served);
}

#[test]
fn a_dry_poll_without_starts_does_not_name_the_owed_sandbox() {
    // The decision has a line on an act that is no start: #7 loses a mark
    // that nobody allowed put on it.
    let site = site();
    let ready = ready_mark(&site);
    let at = tehas_core::time::now() - 60;
    let asked = credited_mark(&site, ready.clone(), "mallory", at, READY_PIN);
    let world = site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    });
    let (w, served) = served_world(&world, "guard-dry-no-start", 1);
    pin_ready(&w);
    let owed = Home::new(&w.home).state(home::State::UpdatePending);
    w.home_file(&owed, "sandbox\n");
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("would take {READY_MARK} off #7"));
    lacks(&r.out, "owes the sandbox image");
    has(
        &r.out,
        "would run the status, which gives the shipped label to ",
    );
    drop(served);
}

/// A sandbox build that failed leaves the step owed until `tehas update
/// --pending` ends well. The poll holds its starts, its line names that
/// command, and state/starts.json gives the held issue the reason; once the
/// command has ended well, which takes the record away, the next poll starts
/// the issue (#5125).
#[test]
fn starts_held_by_a_failed_sandbox_build_name_the_command_and_go_on_after_it() {
    // The poll reads the queue by the board, so the site stands with #7
    // ready by alice, as in the served cases that reach the decision.
    let world = tehas_ports::fake::World::new().named("acme/widget");
    let ready = ready_mark(&world);
    let ev = credited_mark(
        &world,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    let world = world.ticket(7, |t| {
        t.title("Go")
            .text(common::WORDS)
            .mark(ready.clone())
            .seeded(ev)
    });
    let (w, served) = served_world(&world, "guard", 1);
    pin_ready(&w);
    let owed = Home::new(&w.home).state(home::State::UpdatePending);
    w.home_file(&owed, "sandbox\n");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    has(&r.out, "until tehas update --pending has ended well");
    let starts = w.json_home(Home::new(&w.home).state(home::State::Starts));
    let seven = starts["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["issue"] == 7)
        .unwrap_or_else(|| panic!("{starts}"));
    assert_eq!(seven["start"], false, "{starts}");
    assert_eq!(seven["reason"]["code"], "update-pending", "{starts}");
    assert!(
        seven["reason"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("tehas update --pending")),
        "{starts}"
    );
    // What a pending run that ended well leaves: no record.
    fs::remove_file(&owed).unwrap();
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    lacks(&r.out, "owes the sandbox image");
    let starts = w.json_home(Home::new(&w.home).state(home::State::Starts));
    lacks(&starts.to_string(), "update-pending");
    drop(served);
}
