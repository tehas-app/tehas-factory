//! What stops a poll before it starts, and what runs around its decision:
//! the repository, the pause, invalid settings, the arguments, tidy, the
//! size hold's label change and the records of an older tehas. The rules
//! are in tests/fixtures/guard.json.

mod common;

use common::{has, lacks, root, World, MINIMAL};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tehas_core::home::{self, Home};
use tehas_core::testing::GIT_BIN;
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
    let out = Command::new(GIT_BIN)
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
    let w = World::new("guard");
    set_origin(&w, &w.t().join("git/acme/other").to_string_lossy());
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "is a checkout of");
    has(&r.out, "not of acme/widget");
    assert_eq!(w.gh(), "");
}

#[test]
fn origin_ending_in_a_longer_name_is_not_acme_widget() {
    let w = World::new("guard");
    set_origin(&w, "https://github.com/notacme/widget.git");
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 78, "{}", r.out);
}

#[test]
fn the_poll_is_tehas_dispatch_with_its_arguments() {
    let w = World::new("guard");
    rust_poll(&w);
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "rust poll: poll --dry-run");
    assert_eq!(w.gh(), "");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "rust poll: poll");
}

#[test]
fn tehas_dispatcher_rust_is_the_same_poll() {
    let w = World::new("guard");
    rust_poll(&w);
    instance_with(&w, &["TEHAS_DISPATCHER=rust"]);
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "rust poll: poll --dry-run");
}

#[test]
fn tehas_dispatcher_v_stops_the_poll_with_78_before_it_runs() {
    let w = World::new("guard");
    for v in ["bash", "perl"] {
        w.reset();
        rust_poll(&w);
        instance_with(&w, &[&format!("TEHAS_DISPATCHER={v}")]);
        let r = w.dispatch(&["--dry-run"]);
        assert_eq!(r.rc, 78, "{v}: {}", r.out);
        has(
            &r.out,
            "TEHAS_DISPATCHER is set and this version of tehas has no bash poll",
        );
        lacks(&r.out, "rust poll");
        assert_eq!(w.gh(), "");
    }
}

#[test]
fn a_poll_program_that_cannot_run_stops_the_poll_with_78_and_calls_nothing() {
    let w = World::new("guard");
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
        assert_eq!(w.gh(), "");
    }
    fs::remove_file(&plain).unwrap();
    let not = bin.join("not-a-program");
    let try_bytes = |bytes: &[u8], want: &str| {
        write_exe(&not, bytes).unwrap();
        w.env_always("TEHAS_DISPATCH_CMD", &not.to_string_lossy());
        let r = w.poll();
        assert_eq!(r.rc, 78, "{bytes:?}: {}", r.out);
        has(&r.out, want);
        assert_eq!(w.gh(), "");
    };
    for bytes in [&b""[..], b"\n", b"not a program\n", b"\x01\x02\x03\x04\x05"] {
        try_bytes(bytes, "is not installed (run install.sh)");
    }
    let cannot = format!("tehas: {} cannot run (run install.sh)", not.display());
    for bytes in [&b"\x7fELF\x02\x01\x01"[..], b"#!/no/such/interpreter\n"] {
        try_bytes(bytes, &cannot);
    }
}

#[test]
fn with_no_tehas_dispatch_cmd_the_poll_is_the_program_beside_the_command() {
    let w = World::new("guard");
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
}

#[test]
fn a_missing_checkout_stops_before_any_label_changes_even_with_tehas_branch_set() {
    let w = World::new("guard");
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
    assert_eq!(w.gh(), "");
    assert!(!nowhere.exists());
}

#[test]
fn an_invalid_instance_makes_no_call_at_all_and_exits_78() {
    let w = World::new("guard");
    w.instance(&[
        "TEHAS_GITHUB_APP_ID=1",
        "TEHAS_CONTROL_ISSUE=1",
        "TEHAS_ALLOWED_LABELERS=alice",
    ]);
    rm_state_and_logs(&w);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "tehas: TEHAS_REPO is not set");
    assert_eq!(w.gh(), "");
    assert_eq!(w.started(), "");
    no_state_or_logs(&w);
}

#[test]
fn an_empty_labeller_list_does_not_widen_who_may_label() {
    let w = World::new("guard");
    instance_with(&w, &["TEHAS_ALLOWED_LABELERS=''"]);
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(w.gh(), "");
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
    let w = World::new("guard");
    rm_state_and_logs(&w);
    let needs = poll_needs(&w);
    no_state_or_logs(&w);
    let r = w.sh(&format!("\"{}\" settings required", w.console().display()));
    let instance_needs: Vec<&str> = r.out.split_whitespace().collect();
    assert!(!instance_needs.is_empty(), "{}", r.out);
    for name in instance_needs {
        assert!(needs.iter().any(|n| n == name), "{name} not in {needs:?}");
    }
}

#[test]
fn tehas_dispatch_stops_a_run_with_no_missing_and_names_it() {
    let w = World::new("guard");
    let needs = poll_needs(&w);
    assert!(!needs.is_empty());
    for missing in needs {
        w.reset();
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
        assert_eq!(w.gh(), "");
        assert_eq!(w.started(), "");
    }
}

#[test]
fn tehas_dispatch_stops_a_run_whose_tehas_issue_types_no_load_would_take() {
    let w = World::new("guard");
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
    assert_eq!(w.gh(), "");
    assert_eq!(w.started(), "");
}

// Arguments. A poll starts only from an argument this command knows, and the
// check runs before the instance settings are read.

#[test]
fn help_prints_the_usage_of_the_command_and_calls_nothing() {
    let w = World::new("guard");
    let r = dispatch_sh(&w, "--help 2>/dev/null");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "Usage:");
    has(&r.out, "tehas dispatch --dry-run");
    lacks(&r.out, "set -uo pipefail");
    assert_eq!(w.gh(), "");
    assert_eq!(w.started(), "");
}

#[test]
fn h_is_the_same_as_help() {
    let w = World::new("guard");
    let r = dispatch_sh(&w, "-h 2>/dev/null");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "Usage:");
    assert_eq!(w.gh(), "");
}

#[test]
fn help_writes_to_standard_output_and_nothing_to_standard_error() {
    let w = World::new("guard");
    let r = dispatch_sh(&w, "--help 1>/dev/null");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "");
}

#[test]
fn help_answers_on_a_host_with_no_instance_settings_yet() {
    let w = World::new("guard");
    w.instance(&[]);
    rm_state_and_logs(&w);
    let r = w.dispatch(&["--help"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "Usage:");
    lacks(&r.out, "TEHAS_REPO is not set");
    assert_eq!(w.gh(), "");
    no_state_or_logs(&w);
}

#[test]
fn a_mistyped_argument_starts_no_poll_and_creates_nothing() {
    let w = World::new("guard");
    rm_state_and_logs(&w);
    let r = w.dispatch(&["--dryrun"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --dryrun");
    has(&r.out, "Usage:");
    lacks(&r.out, "would run a cycle");
    assert_eq!(w.gh(), "");
    assert_eq!(w.started(), "");
    no_state_or_logs(&w);
}

#[test]
fn an_unknown_argument_is_reported_on_standard_error_never_as_a_poll() {
    let w = World::new("guard");
    let r = dispatch_sh(&w, "--dryrun 2>/dev/null");
    assert_eq!(r.rc, 64, "{}", r.out);
    lacks(&r.out, "unknown argument");
    let r = dispatch_sh(&w, "--dryrun 1>/dev/null");
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --dryrun");
    has(&r.out, "Usage:");
}

#[test]
fn an_unknown_argument_is_refused_before_the_instance_settings_are_read() {
    let w = World::new("guard");
    rm_state_and_logs(&w);
    w.instance(&[
        "TEHAS_GITHUB_APP_ID=1",
        "TEHAS_CONTROL_ISSUE=1",
        "TEHAS_ALLOWED_LABELERS=alice",
    ]);
    let r = w.dispatch(&["--dryrun"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "unknown argument: --dryrun");
    lacks(&r.out, "TEHAS_REPO is not set");
    assert_eq!(w.gh(), "");
}

#[test]
fn an_unknown_option_is_refused_too_whatever_it_looks_like() {
    let w = World::new("guard");
    for arg in ["-x", "--dry-run=1", "7", "--"] {
        let r = w.dispatch(&[arg]);
        assert_eq!(r.rc, 64, "{arg}: {}", r.out);
        has(&r.out, &format!("tehas dispatch: unknown argument: {arg}"));
    }
    assert_eq!(w.gh(), "");
}

#[test]
fn an_empty_argument_is_an_argument_not_a_poll() {
    let w = World::new("guard");
    let r = w.dispatch(&[""]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument:");
    assert_eq!(w.gh(), "");
    assert_eq!(w.started(), "");
}

fn again(w: &World) -> PathBuf {
    Home::new(&w.home).state(home::State::DispatchAgain)
}

#[test]
fn soon_writes_the_file_the_path_unit_starts_a_poll_on_and_polls_nothing_itself() {
    let w = World::new("guard");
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
    assert_eq!(w.gh(), "");
    assert_eq!(w.started(), "");
    let r = w.dispatch(&["--soon"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(again(&w).exists());
}

#[test]
fn soon_with_no_state_directory_says_it_could_not_write_the_file() {
    let w = World::new("guard");
    let _ = fs::remove_dir_all(Home::new(&w.home).state_dir());
    let r = w.dispatch(&["--soon"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!("tehas dispatch: could not write {}", again(&w).display()),
    );
    assert_eq!(w.gh(), "");
}

#[test]
fn tehas_wake_asks_for_a_poll_as_soon_does_and_polls_nothing_itself() {
    let w = World::new("guard");
    fs::create_dir_all(Home::new(&w.home).state_dir()).unwrap();
    let _ = fs::remove_file(again(&w));
    let r = wake(&w, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!("tehas wake: a poll is asked for ({})", again(&w).display()),
    );
    assert!(again(&w).exists());
    assert_eq!(w.gh(), "");
    assert_eq!(w.started(), "");
    let r = wake(&w, "--json");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, r#"{"api":1,"asked":true}"#);
    let sample = fs::read_to_string(root().join("api/wake.sample.json")).unwrap();
    assert_eq!(common::jq(".", &sample), r.out);
}

#[test]
fn tehas_wake_is_taken_while_the_factory_is_paused_the_poll_it_asks_for_starts_nothing() {
    let w = World::new("guard");
    w.pause_flag(r#"{"at": "2026-10-17T14:00:00Z", "reason": "test"}"#);
    let r = wake(&w, "--json");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, r#"{"api":1,"asked":true}"#);
    assert!(again(&w).exists());
}

#[test]
fn tehas_wake_with_no_state_directory_says_so_and_json_says_asked_false() {
    let w = World::new("guard");
    let _ = fs::remove_dir_all(Home::new(&w.home).state_dir());
    let r = wake(&w, "--json");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, r#"{"api":1,"asked":false}"#);
    has(
        &r.out,
        &format!("tehas wake: could not write {}", again(&w).display()),
    );
}

#[test]
fn tehas_wake_refuses_an_argument_it_does_not_know_and_writes_nothing() {
    let w = World::new("guard");
    fs::create_dir_all(Home::new(&w.home).state_dir()).unwrap();
    let _ = fs::remove_file(again(&w));
    let r = wake(&w, "--soon");
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "usage: tehas wake [--json]");
    assert!(!again(&w).exists());
}

#[test]
fn tehas_wake_stops_with_78_on_settings_it_cannot_load_and_writes_nothing() {
    let w = World::new("guard");
    fs::create_dir_all(Home::new(&w.home).state_dir()).unwrap();
    let _ = fs::remove_file(again(&w));
    w.instance(&["TEHAS_REPO=acme/widget"]);
    let r = wake(&w, "");
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(!again(&w).exists());
}

#[test]
fn two_arguments_are_refused_not_combined() {
    let w = World::new("guard");
    rm_state_and_logs(&w);
    let r = w.dispatch(&["--dry-run", "--help"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --help");
    lacks(&r.out, "would run a cycle");
    assert_eq!(w.gh(), "");
    no_state_or_logs(&w);
}

#[test]
fn the_same_argument_twice_is_refused_too() {
    let w = World::new("guard");
    let r = w.dispatch(&["--dry-run", "--dry-run"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "unknown argument: --dry-run");
    assert_eq!(w.gh(), "");
}

#[test]
fn help_with_another_argument_is_still_an_unknown_invocation() {
    let w = World::new("guard");
    let r = w.dispatch(&["--help", "--dry-run"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --dry-run");
    assert_eq!(w.gh(), "");
}

#[test]
fn a_poll_that_stops_before_the_bots_login_runs_no_tidy() {
    let w = World::new("guard");
    w.fx("repo.json", r#"{"full_name":"acme/gadget"}"#);
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(w.calls("fake-tidy"), "");
}

// install.sh imports the records of an older tehas into the store. One still
// on disk is an import that failed or a cycle that ran old code across the
// update: the poll would read no record for it and act on that, so it stops
// before GitHub (D2).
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
    let w = World::new("guard");
    for (path, dir) in old_records(&w) {
        let old = path.display();
        w.reset();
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
        assert_eq!(w.gh(), "");
        assert_eq!(w.started(), "");
        let r = w.dispatch(&["--dry-run"]);
        assert_eq!(r.rc, 78, "{old}: {}", r.out);
        assert_eq!(w.gh(), "");
        if path.is_dir() {
            fs::remove_dir_all(&path).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
    }
}
