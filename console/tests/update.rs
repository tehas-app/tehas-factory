//! `tehas update` as a run of the console: the checkout steps, what
//! install.sh is asked to do, the follow-ups an update runs, the lock, the
//! pi-rukas image and `--pending`. git runs for real against scratch
//! repositories; the cases with this repository's real install.sh check both
//! sides of the follow-up protocol against its producer.

#[path = "update/mod.rs"]
mod common;

use common::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::time::{Duration, Instant};
use tehas_core::home::{Home, State};
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;

const UNITS: &str = "tehas-dispatch.timer tehas-mcp.service tehas-mcp-fetch.socket tehas-read.service tehas-preview.timer tehas-preview-sweep.timer tehas-clean.timer";

/// The pi-rukas head of the image cases: forty b.
const IMAGE_HEAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

/// Say that install.sh ran the carry and had its read: the once marker
/// goes on, so `--pending` passes the carry's gate. A re-call of
/// `platform` removes the home with the marker; the case does it again.
fn carry_marker(h: &Host) {
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(Home::new(&h.home).state(State::PauseCarried), "").unwrap();
}

/// A host with the minimal instance and a checkout `behind` its remote.
/// The stub of install.sh does not run the carry, so the host starts with
/// the carry's once marker. The guard's own case removes it.
fn host(name: &str, behind: u32, body: &str) -> Host {
    let mut h = Host::new(name);
    h.instance();
    h.platform(behind, body);
    carry_marker(&h);
    h
}

/// The calls of the timeout stub with the bound `-k 60 <secs> ` cut.
fn bounded(h: &Host) -> String {
    h.calls("timeout")
        .lines()
        .map(|l| match l.strip_prefix("-k 60 ") {
            Some(rest) => match rest.split_once(' ') {
                Some((n, cmd)) if n.bytes().all(|b| b.is_ascii_digit()) => cmd,
                _ => l,
            },
            None => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn lock(h: &Host) -> String {
    s(&Home::new(&h.home).state(State::UpdateLock))
}

/// libexec/update run with the lock held by the snippet's shell.
fn held_run(h: &Host, wait0: bool, args: &str) -> Run {
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    let no_wait = if wait0 {
        "export TEHAS_UPDATE_LOCK_WAIT=0; "
    } else {
        ""
    };
    h.sh(&format!(
        "{no_wait}exec 8>>'{}'; flock -n 8 || exit 9; '{}' {args}",
        lock(h),
        h.update_script()
    ))
}

/// libexec/update with `console` as TEHAS_CONSOLE.
fn update_with(h: &Host, console: &Path) -> Run {
    h.sh(&format!(
        "export TEHAS_CONSOLE='{}'; exec '{}'",
        console.display(),
        h.update_script()
    ))
}

/// A console in `path` that answers `update api` with `api`, prints `finish`
/// first for `update finish`, and is the real one otherwise.
fn stand_in(h: &Host, path: &Path, api: &str, finish: &str) {
    write_exe(
        path,
        format!(
            "#!/usr/bin/env bash\ncase \"$1 $2\" in\n  'update api') {api} ;;\n  'update finish') echo '{finish}' ;;\nesac\nexec '{}' \"$@\"\n",
            h.console().display()
        ),
    )
    .unwrap();
}

/// The install body that puts console.next in the place of console.now.
fn new_console(h: &Host) -> String {
    format!(
        "cp '{}' '{}'",
        h.join("console.next").display(),
        h.join("console.now").display()
    )
}

/// tehas-cycle of this build: the real sandbox build asks it what the base
/// image can do. Built once when no build above the harness holds one.
fn cycle_bin() -> PathBuf {
    fn above() -> Option<PathBuf> {
        let exe = std::env::current_exe().unwrap();
        exe.ancestors()
            .skip(1)
            .map(|d| d.join("tehas-cycle"))
            .find(|p| p.is_file())
    }
    if let Some(p) = above() {
        return p;
    }
    static BUILT: Once = Once::new();
    BUILT.call_once(|| {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target"));
        let out = Command::new("cargo")
            .args([
                "build",
                "--locked",
                "--offline",
                "--quiet",
                "--manifest-path",
            ])
            .arg(&manifest)
            .arg("--target-dir")
            .arg(&target)
            .args(["-p", "tehas-cycle"])
            .args((!cfg!(debug_assertions)).then_some("--release"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "tehas-cycle could not be built: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    });
    above().expect("tehas-cycle above the test binary")
}

/// A host with this repository's real install.sh and the instance it accepts.
/// These cases are not about the carry of the old control issue, and the
/// stubbed gh answers none of its reads: the host starts with the carry's
/// once marker, so install.sh reads nothing.
fn real(name: &str) -> Host {
    let mut h = Host::new(name);
    h.instance_models();
    h.env("CYCLE_BIN", &s(&cycle_bin()));
    h.real_platform();
    carry_marker(&h);
    h
}

/// The host of one install before this run.
fn installed_once(h: &Host) {
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(Home::new(&h.home).state(State::FirstInstall), "").unwrap();
}

/// build.sh that records its arguments and exits `rc`, and a versions.env
/// that follows the release.
fn rukas_build(h: &Host, rc: i32) {
    write_exe(
        h.home.join("sandbox/build.sh"),
        format!(
            "#!/usr/bin/env bash\necho \"build $*\" >>\"{}\"\necho \"pi-rukas: stub\"\nexit {rc}\n",
            h.join("calls/build").display()
        ),
    )
    .unwrap();
    fs::write(h.home.join("versions.env"), "PI_RUKAS_FOLLOW=release\n").unwrap();
}

/// Every program a host starts is given the tests' resolver, an address
/// that reads, and git a mail address, so none asks the machine's resolver
/// or reaches the network (tehas-app/tehas-factory#5771).
#[test]
fn every_run_of_a_host_names_the_tests_resolver_and_a_mail_address() {
    let w = Host::new("update-resolver");
    let r = w.sh(&tehas_core::testing::given(
        tehas_adapter_api::names::TEST_RESOLVER,
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    tehas_core::testing::asks_nothing(&r.out);
}

#[test]
fn missing_settings_stop_it_before_git_install_sh_docker_or_systemctl() {
    let mut h = Host::new("missing");
    h.instance();
    fs::remove_dir_all(h.instance_dir()).unwrap();
    h.platform(2, "");
    let r = h.update(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "no instance.env in");
    assert_eq!(h.state(), format!("main {} none", h.head_sha()));
    assert_eq!(h.calls("install"), "");
}

#[test]
fn a_required_setting_left_commented_out_stops_it_before_git_and_install_sh() {
    let mut h = Host::new("commented");
    h.instance_with(&MINIMAL[..3]);
    h.platform(2, "");
    let before = h.state();
    let r = h.update(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "tehas: PI_ENSEMBLE_SUBAGENT_MODEL is not set");
    assert_eq!(h.state(), before);
    assert_eq!(h.calls("install"), "");
}

#[test]
fn a_malformed_tehas_allowed_labelers_is_refused_before_the_checkout_moves() {
    let mut h = Host::new("labelers");
    let mut lines = MINIMAL.to_vec();
    lines.push("TEHAS_ALLOWED_LABELERS=\"alice  bob\"");
    h.instance_with(&lines);
    h.platform(2, "");
    let before = h.state();
    let r = h.update(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "TEHAS_ALLOWED_LABELERS is not valid: expected GitHub logins separated by single spaces",
    );
    assert_eq!(h.state(), before);
    assert_eq!(h.calls("install"), "");
}

#[test]
fn check_lists_every_setting_tehas_1_0_renamed_or_removed_not_only_the_first() {
    let mut h = Host::new("renamed");
    let mut lines = MINIMAL.to_vec();
    lines.extend([
        "TEHAS_TICKET_CONCURRENCY=3",
        "TEHAS_OWNER=alice",
        "TEHAS_INDEXING=on",
    ]);
    h.instance_with(&lines);
    h.platform(2, "");
    let before = h.state();
    let r = h.update(&["--check"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "tehas: TEHAS_INDEXING is no longer read: tehas 1.0 renamed it TEHAS_SITE_INDEXING",
    );
    has(
        &r.out,
        "tehas: TEHAS_TICKET_CONCURRENCY is no longer read: tehas 1.0 renamed it TEHAS_MAX_CYCLES",
    );
    has(
        &r.out,
        "tehas: TEHAS_OWNER is no longer read: tehas 1.0 renamed it TEHAS_ASSIGNEE",
    );
    assert_eq!(
        r.out
            .lines()
            .filter(|l| l.contains("TEHAS_OWNER is no longer read"))
            .count(),
        1
    );
    assert_eq!(h.state(), before);
    assert_eq!(h.calls("install"), "");
}

#[test]
fn an_unknown_argument_is_refused_before_anything_is_read() {
    let h = host("unknown", 0, "");
    let r = h.update(&["--dryrun"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas update: unknown argument: --dryrun");
    assert_eq!(h.calls("install"), "");
}

#[test]
fn help_with_another_argument_is_refused_naming_what_it_was_given() {
    let h = host("help-more", 0, "");
    let r = h.update(&["--check", "--help"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(
        &r.out,
        "tehas update: --help takes no other argument, got --check --help",
    );
    assert_eq!(h.calls("install"), "");
}

#[test]
fn help_prints_the_usage_with_no_instance_and_no_checkout() {
    let mut h = Host::new("help");
    h.instance();
    fs::remove_dir_all(h.instance_dir()).unwrap();
    let r = h.update(&["--help"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "tehas update --check");
}

#[test]
fn no_platform_checkout_exit_78_saying_where_it_looked() {
    let mut h = Host::new("no-checkout");
    h.instance();
    let r = h.update(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!("no platform checkout at {}", h.checkout.display()),
    );
}

#[test]
fn a_checkout_that_is_a_git_worktree_is_a_checkout_too() {
    let h = host("worktree", 0, "echo \"installed: nothing\"");
    let main = h.join("main");
    fs::rename(&h.checkout, &main).unwrap();
    git(Some(&main), &["checkout", "-q", "-b", "hold"]);
    git(
        Some(&main),
        &["worktree", "add", "-q", &s(&h.checkout), "main"],
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!("checkout: main is up to date at {}", h.head_sha()),
    );
    assert_eq!(h.calls("install"), "install ");
}

#[test]
fn an_up_to_date_checkout_fetches_installs_and_runs_no_follow_up() {
    let h = host("current", 0, "echo \"tehas is up to date\"");
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!("checkout: main is up to date at {}", h.head_sha()),
    );
    has(&r.out, "tehas is up to date");
    let head = h.head_sha();
    assert_eq!(h.state(), format!("main {head} {head}"));
    assert_eq!(h.calls("install"), "install ");
    assert_eq!(h.calls("build"), "");
    assert_eq!(h.calls(DOCKER_BIN), "");
    assert_eq!(h.calls(SYSTEMCTL_BIN), "");
}

#[test]
fn tehas_poll_secs_writes_the_timers_drop_in_once_and_the_default_removes_it() {
    let mut h = Host::new("poll");
    let dropin = h.join("home/.config/systemd/user/tehas-dispatch.timer.d/poll.conf");
    let mut lines = MINIMAL.to_vec();
    lines.push("TEHAS_POLL_SECS=300");
    h.instance_with(&lines);
    h.platform(0, "echo \"tehas is up to date\"");
    let restart = "--user daemon-reload\n--user is-active tehas-dispatch.timer\n--user restart tehas-dispatch.timer";
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "update: tehas-dispatch.timer polls every 300 s");
    let text = fs::read_to_string(&dropin).unwrap();
    assert_eq!(text.lines().filter(|l| l.ends_with("=300s")).count(), 3);
    assert_eq!(
        text.lines()
            .filter(|l| {
                l.strip_prefix("On")
                    .and_then(|r| r.strip_suffix("Sec="))
                    .is_some_and(|m| m.bytes().all(|b| b.is_ascii_alphabetic()))
            })
            .count(),
        3
    );
    assert_eq!(h.calls(SYSTEMCTL_BIN), restart);
    assert_eq!(h.owed_steps(), "");
    h.clear_calls();
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "polls every");
    assert_eq!(h.calls(SYSTEMCTL_BIN), "");
    h.instance();
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "update: tehas-dispatch.timer polls every 120 s again",
    );
    assert!(!dropin.exists());
    assert_eq!(h.calls(SYSTEMCTL_BIN), restart);
}

#[test]
fn a_tehas_poll_secs_out_of_bounds_stops_the_update_before_the_drop_in() {
    let mut h = Host::new("poll-bounds");
    let dropin = h.join("home/.config/systemd/user/tehas-dispatch.timer.d/poll.conf");
    let mut lines = MINIMAL.to_vec();
    lines.push("TEHAS_POLL_SECS=10");
    h.instance_with(&lines);
    h.platform(0, "echo \"tehas is up to date\"");
    let r = h.update(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "TEHAS_POLL_SECS is not valid: expected a whole number of seconds from 30 to 3600",
    );
    assert!(!dropin.exists());
    assert_eq!(h.calls(SYSTEMCTL_BIN), "");
}

#[test]
fn a_second_update_while_one_runs_exits_1_and_calls_nothing() {
    let mut h = Host::new("second");
    h.instance();
    h.platform(2, &h.ask_all());
    let before = h.state();
    // A wait of 0 that never reached the command would wait the 10 s default.
    let start = Instant::now();
    let r = held_run(&h, true, "");
    assert_eq!(r.rc, 1, "{}", r.out);
    assert!(start.elapsed() < Duration::from_millis(5000));
    has(
        &r.out,
        &format!(
            "tehas update: another update is running ({}), still held after 0s; nothing was changed",
            lock(&h)
        ),
    );
    assert_eq!(h.state(), before);
    assert_eq!(h.calls("install"), "");
    assert_eq!(h.calls("build"), "");
    assert_eq!(h.calls(DOCKER_BIN), "");
    assert_eq!(h.calls(SYSTEMCTL_BIN), "");
}

#[test]
fn check_takes_no_lock() {
    let mut h = Host::new("check-lock");
    h.instance();
    h.platform(2, &h.ask_all());
    let r = held_run(&h, false, "--check");
    lacks(&r.out, "another update is running");
    assert_eq!(h.calls("install"), "install --check");
}

#[test]
fn an_update_that_finds_the_lock_held_waits_for_it_and_runs_when_it_is_let_go() {
    let h = host("wait", 0, "");
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    let ready = h.join("holder-ready");
    let mut holder = Command::new("bash")
        .arg("-c")
        .arg(format!(
            "exec 8>>'{}'; flock -n 8; : >'{}'; sleep 1",
            lock(&h),
            ready.display()
        ))
        .spawn()
        .unwrap();
    while !ready.exists() {
        std::thread::sleep(Duration::from_millis(10));
    }
    let start = Instant::now();
    let r = h.sh(&format!(
        "export TEHAS_UPDATE_LOCK_WAIT=5; '{}'",
        h.update_script()
    ));
    holder.wait().unwrap();
    assert_eq!(r.rc, 0, "{}", r.out);
    // Under the 10 s default: the wait the case names is the one that ran.
    assert!(start.elapsed() < Duration::from_millis(9000));
    lacks(&r.out, "another update is running");
    assert_eq!(h.calls("install"), "install ");
}

#[test]
fn the_wait_rule_takes_0_through_300_is_10_unset_and_refuses_anything_else_with_78() {
    let h = Host::new("wait-rule");
    let ask = |v: Option<&str>| {
        let mut c = Command::new(h.console());
        c.args(["update", "wait", "update"])
            .env_remove("TEHAS_UPDATE_LOCK_WAIT");
        if let Some(v) = v {
            c.env("TEHAS_UPDATE_LOCK_WAIT", v);
        }
        run(c)
    };
    let mut said = vec![];
    for v in [Some("0"), Some("300"), None] {
        let r = ask(v);
        assert_eq!(r.rc, 0, "{}", r.out);
        said.push(r.out);
    }
    assert_eq!(said.join("\n"), "0\n300\n10");
    for v in ["301", "05", "soon"] {
        let r = ask(Some(v));
        assert_eq!(r.rc, 78, "{}", r.out);
        assert_eq!(
            r.out,
            "tehas: TEHAS_UPDATE_LOCK_WAIT is not valid: expected a whole number of seconds from 0 to 300"
        );
    }
}

#[test]
fn tehas_update_with_a_wait_it_cannot_read_stops_with_78_before_the_lock_and_the_install() {
    let h = host("wait-bad", 0, "");
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    let r = h.sh(&format!(
        "export TEHAS_UPDATE_LOCK_WAIT=soon; '{}'",
        h.update_script()
    ));
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "TEHAS_UPDATE_LOCK_WAIT is not valid");
    assert_eq!(h.calls("install"), "");
}

#[test]
fn install_sh_is_handed_the_lock_the_update_holds() {
    let h = host(
        "handed",
        0,
        &format!(
            r#"if [ "/dev/fd/${{TEHAS_UPDATE_LOCK_FD:-x}}" -ef "$TEHAS_HOME/{lock}" ] && flock -n "$TEHAS_UPDATE_LOCK_FD"; then echo "the lock is ours"; fi
( exec 6>>"$TEHAS_HOME/{lock}"; flock -n 6 ) || echo "held against others""#,
            lock = State::UpdateLock.relative()
        ),
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "the lock is ours");
    has(&r.out, "held against others");
}

#[test]
fn install_sh_is_the_only_child_given_the_locks_descriptor() {
    let mut h = Host::new("only-child");
    h.instance();
    h.platform(1, &h.ask_all());
    let held = h.join("calls/held");
    h.stub(
        "timeout",
        &format!(
            "case \"$*\" in\n  *install.sh*) ;;\n  *) [ ! -e /proc/self/fd/7 ] || echo \"$*\" >>'{}' ;;\nesac\nexec {} \"$@\"",
            held.display(),
            which("timeout")
        ),
    );
    let console = h.join("console.held");
    write_exe(
        &console,
        format!(
            "#!/usr/bin/env bash\n[ ! -e /proc/self/fd/7 ] || echo \"console $1 $2\" >>'{}'\nexec '{}' \"$@\"\n",
            held.display(),
            h.console().display()
        ),
    )
    .unwrap();
    let r = update_with(&h, &console);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.owed_steps(), "");
    assert_eq!(h.calls("held"), "");
}

#[test]
fn a_child_the_update_starts_and_that_outlives_it_does_not_keep_the_lock() {
    let h = host("outlives", 0, "echo \"next: units tehas-dispatch.timer\"");
    h.stub(
        SYSTEMCTL_BIN,
        r#"if [ "$2" = is-active ]; then echo active; fi
sleep 30 >/dev/null 2>&1 &
echo $! >>"$T/calls/sleepers""#,
    );
    let r = h.update(&[]);
    let free = h.sh(&format!("exec 6>>'{}' && flock -n 6", lock(&h)));
    for pid in h.calls("sleepers").lines() {
        let _ = Command::new("kill").arg(pid).output();
    }
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "systemd: restarted tehas-dispatch.timer");
    assert_eq!(free.rc, 0, "a child of the update still holds {}", lock(&h));
}

#[test]
fn the_console_install_sh_installed_finishes_the_update_that_installed_it() {
    let mut h = Host::new("finish-new");
    h.instance();
    let now = h.join("console.now");
    stand_in(&h, &now, "echo 1; exit 0", "finished by the console before");
    stand_in(
        &h,
        &h.join("console.next"),
        "echo 1; exit 0",
        "finished by the console installed",
    );
    h.platform(
        0,
        &format!(
            "{}\necho 'next: units tehas-dispatch.timer'",
            new_console(&h)
        ),
    );
    let r = update_with(&h, &now);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "finished by the console installed");
    lacks(&r.out, "finished by the console before");
    has(
        &h.calls(SYSTEMCTL_BIN),
        "--user restart tehas-dispatch.timer",
    );
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn a_console_that_cannot_finish_an_update_leaves_it_to_the_one_install_sh_kept() {
    let mut h = Host::new("finish-kept");
    h.instance();
    let now = h.join("console.now");
    stand_in(&h, &now, "echo 1; exit 0", "finished by the console before");
    // What --to a version below this one installs: a console with no update verbs.
    stand_in(
        &h,
        &h.join("console.next"),
        "exit 2",
        "finished by the console installed",
    );
    h.platform(
        0,
        &format!(
            "cp '{}' '{}.prev'\n{}\necho 'next: units tehas-dispatch.timer'",
            now.display(),
            now.display(),
            new_console(&h)
        ),
    );
    let r = update_with(&h, &now);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "finished by the console before");
    lacks(&r.out, "finished by the console installed");
    has(
        &h.calls(SYSTEMCTL_BIN),
        "--user restart tehas-dispatch.timer",
    );
}

#[test]
fn with_no_console_that_can_finish_what_install_sh_did_stays_owed_and_the_run_is_red() {
    let mut h = Host::new("finish-none");
    h.instance();
    let now = h.join("console.now");
    stand_in(&h, &now, "echo 1; exit 0", "finished by the console before");
    stand_in(
        &h,
        &h.join("console.next"),
        "exit 2",
        "finished by the console installed",
    );
    h.platform(
        0,
        &format!(
            "{}\n\"$TEHAS_CONSOLE\" update steps record sandbox/Dockerfile\necho 'installed: libexec/console'\necho 'next: sandbox'",
            new_console(&h)
        ),
    );
    let r = update_with(&h, &now);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "installed: libexec/console");
    has(
        &r.out,
        &format!(
            "neither {} nor {}.prev can finish this update",
            now.display(),
            now.display()
        ),
    );
    assert_eq!(h.owed_steps(), "sandbox");
    assert_eq!(h.calls("build"), "");
}

/// `update steps owed` with no record is an empty answer that makes nothing.
/// A record this account cannot open holds steps somebody owed: reading it
/// and recording into it both fail with the words that name it, also when
/// it is empty, and it stays as it was.
#[test]
fn no_record_owes_nothing_and_one_that_cannot_be_opened_is_refused_and_kept() {
    use std::os::unix::fs::PermissionsExt;
    let mut h = Host::new("steps-unreadable");
    h.instance();
    let owed = r#""$TEHAS_CONSOLE" update steps owed"#;
    let before = h.home.exists();
    let r = h.sh(owed);
    assert_eq!((r.rc, r.out.as_str()), (0, ""));
    assert_eq!(h.home.exists(), before);
    let file = Home::new(&h.home).state(State::UpdatePending);
    for line in ["units tehas-dispatch.timer\n", ""] {
        h.record(&[]);
        fs::write(&file, line).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        for verb in [
            owed,
            r#""$TEHAS_CONSOLE" update steps record sandbox/Dockerfile"#,
        ] {
            let r = h.sh(verb);
            assert_eq!(r.rc, 1, "{verb}: {}", r.out);
            has(&r.out, "cannot read the follow-up record");
            lacks(&r.out, "units");
        }
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), line);
    }
}

#[test]
fn a_later_line_of_install_sh_is_printed_and_is_no_step() {
    let h = host(
        "later",
        0,
        "echo \"installed: libexec/update\"\necho \"later: ./install.sh again when the running cycle has ended\"",
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "later: ./install.sh again when the running cycle has ended",
    );
    lacks(&r.out, "WARN");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn a_fast_forward_runs_the_follow_ups_install_sh_asked_for() {
    let mut h = Host::new("forward");
    h.instance();
    h.platform(1, &h.ask_all());
    let before = h.head_sha();
    let th = s(&h.home);
    let co = s(&h.checkout);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "checkout: fast-forwarded {before} -> {} (1 commits)",
            h.head_sha()
        ),
    );
    has(&r.out, "installed: libexec/update");
    // In the order install.sh printed them, and not echoed back as work.
    assert_eq!(
        step_order(&r.out),
        "systemd: restarted\nsandbox: building\ndocs: updating\nedge: updating"
    );
    lacks(&r.out, "next:");
    assert_eq!(h.calls("build"), "build");
    let docker = format!(
        "ps --quiet --filter label=com.docker.compose.project=tehas-docs
compose -f {th}/edge/docs.compose.yaml up -d --force-recreate
ps --quiet --filter label=com.docker.compose.project=tehas-edge
compose -f {th}/edge/router.compose.yaml up -d --force-recreate"
    );
    assert_eq!(h.calls(DOCKER_BIN), docker);
    let active: String = UNITS
        .split(' ')
        .map(|u| format!("--user is-active {u}\n"))
        .collect();
    let systemctl = format!("--user daemon-reload\n{active}--user restart {UNITS}");
    assert_eq!(h.calls(SYSTEMCTL_BIN), systemctl);
    // Every call outside the command went through a timeout, install.sh included.
    let sys: Vec<String> = systemctl
        .lines()
        .map(|l| format!("{SYSTEMCTL_BIN} {l}"))
        .collect();
    let dock: Vec<String> = docker.lines().map(|l| format!("docker {l}")).collect();
    let pins = tehas_core::git_pins::PINS.join(" ");
    assert_eq!(
        bounded(&h),
        format!(
            "git -C {co} {pins} fetch --prune origin\n{co}/install.sh\n{}\n{th}/sandbox/build.sh\n{}",
            sys.join("\n"),
            dock.join("\n")
        )
    );
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn a_container_that_is_not_running_is_left_alone_a_unit_that_is_not_active_too() {
    let mut h = Host::new("left-alone");
    h.instance();
    h.platform(1, &h.ask_all());
    h.docker_up_docs();
    h.stub(
        SYSTEMCTL_BIN,
        r#"if [ "$2" = is-active ]; then
  case "$3" in *.timer ) echo active ;; * ) echo inactive; exit 3 ;; esac
fi"#,
    );
    let th = s(&h.home);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "docs: updating the container");
    has(&r.out, "edge: not running on this host, left alone");
    assert_eq!(
        h.calls(DOCKER_BIN),
        format!(
            "ps --quiet --filter label=com.docker.compose.project=tehas-docs
compose -f {th}/edge/docs.compose.yaml up -d --force-recreate
ps --quiet --filter label=com.docker.compose.project=tehas-edge"
        )
    );
    let active: String = UNITS
        .split(' ')
        .map(|u| format!("--user is-active {u}\n"))
        .collect();
    assert_eq!(
        h.calls(SYSTEMCTL_BIN),
        format!("--user daemon-reload\n{active}--user restart tehas-dispatch.timer tehas-preview.timer tehas-preview-sweep.timer tehas-clean.timer")
    );
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn every_state_of_systemds_active_family_restarts_the_unit() {
    let mut h = Host::new("activating");
    h.instance();
    h.platform(1, &h.ask_all());
    h.stub(
        SYSTEMCTL_BIN,
        r#"if [ "$2" = is-active ]; then
  case "$3" in
    tehas-dispatch.timer) echo activating ;;
    tehas-mcp.service) echo reloading ;;
    *) echo active ;;
  esac
fi"#,
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("systemd: restarted {UNITS}"));
    lacks(&r.out, "no unit was restarted");
}

#[test]
fn a_unit_systemd_does_not_know_is_an_answer_and_leaves_that_unit_alone() {
    let mut h = Host::new("unknown-unit");
    h.instance();
    h.platform(1, &h.ask_all());
    h.stub(
        SYSTEMCTL_BIN,
        r#"if [ "$2" = is-active ]; then
  case "$3" in tehas-dispatch.timer ) echo unknown; exit 3 ;; * ) echo active ;; esac
fi"#,
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "systemd: restarted tehas-mcp.service tehas-mcp-fetch.socket tehas-read.service tehas-preview.timer tehas-preview-sweep.timer tehas-clean.timer",
    );
    lacks(&r.out, "no unit was restarted");
}

#[test]
fn a_docker_query_that_fails_stops_the_update_instead_of_reading_as_not_running() {
    let mut h = Host::new("docker-fails");
    h.instance();
    h.platform(1, &h.ask_all());
    h.docker_no_answer();
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "docs: docker ps failed; the step is not done");
    has(&r.out, "could not connect to the Docker daemon");
    lacks(&r.out, "not running on this host");
    // The units and the sandbox build ran; the edge renewal was never reached.
    assert_eq!(
        h.calls(DOCKER_BIN),
        "ps --quiet --filter label=com.docker.compose.project=tehas-docs"
    );
    assert_eq!(h.calls("build"), "build");
    has(&r.out, "systemd: restarted tehas-dispatch.timer");
    assert_eq!(
        h.owed_steps(),
        "docs --force-recreate\nedge --force-recreate"
    );
}

#[test]
fn a_systemd_query_that_fails_stops_the_update_before_any_other_step() {
    let mut h = Host::new("systemd-fails");
    h.instance();
    h.platform(1, &h.ask_all());
    h.stub(
        SYSTEMCTL_BIN,
        r#"if [ "$2" = is-active ]; then echo "Failed to connect to bus: No such file or directory" >&2; exit 1; fi"#,
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "systemd: systemctl is-active gave no answer for tehas-dispatch.timer; no unit was restarted",
    );
    has(&r.out, "Failed to connect to bus");
    lacks(&r.out, "none of them runs on this host");
    assert_eq!(h.calls(DOCKER_BIN), "");
    assert_eq!(h.calls("build"), "");
    assert_eq!(
        h.owed_steps(),
        format!("units {UNITS}\nsandbox\ndocs --force-recreate\nedge --force-recreate")
    );
}

#[test]
fn a_systemctl_that_prints_an_error_and_exits_0_is_not_read_as_active() {
    let mut h = Host::new("systemd-noise");
    h.instance();
    h.platform(1, &h.ask_all());
    h.systemctl_no_answer();
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "systemd: systemctl is-active gave no answer for tehas-dispatch.timer; no unit was restarted",
    );
    has(&r.out, "systemd is not running in this container");
    lacks(&r.out, "systemd: restarted");
    lacks(&r.out, "none of them runs on this host");
    assert_eq!(
        h.calls(SYSTEMCTL_BIN),
        "--user daemon-reload\n--user is-active tehas-dispatch.timer"
    );
}

#[test]
fn a_call_that_hits_its_timeout_fails_saying_so() {
    let mut h = Host::new("timeout");
    h.instance();
    h.platform(1, &h.ask_all());
    h.stub("timeout", "echo \"timed out\"; exit 124");
    let before = h.state();
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "could not fetch from origin; nothing was changed");
    has(&r.out, "the fetch gave no answer in 120s");
    assert_eq!(h.state(), before);
    assert_eq!(h.calls("install"), "");
}

#[test]
fn a_step_that_fails_is_recorded_and_the_next_run_finishes_it() {
    let mut h = Host::new("recorded");
    h.instance();
    h.platform(1, &h.ask_all());
    h.docker_no_answer();
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "docs: docker ps failed; the step is not done");
    has(
        &r.out,
        &format!(
            "2 of 4 follow-up(s) are not done, recorded in {}",
            h.owed.display()
        ),
    );
    assert_eq!(
        h.owed_steps(),
        "docs --force-recreate\nedge --force-recreate"
    );
    // install.sh's one-shot list was spent by the run that copied the files.
    h.docker_up();
    h.push_install("echo \"tehas is up to date\"");
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "follow-up(s) an earlier run did not finish (see {})",
            h.owed.display()
        ),
    );
    has(&r.out, "next: docs");
    has(&r.out, "docs: updating the container");
    has(&r.out, "edge: updating the container");
    // The steps that already ran are not run again.
    assert_eq!(h.calls("build"), "build");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn the_real_install_sh_through_tehas_update_runs_its_follow_ups_in_its_order() {
    let mut h = real("real");
    // A host of one install before, or install.sh makes the labels itself.
    installed_once(&h);
    let site = h.serve_site(&site_world());
    let th = s(&h.home);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("installed: {th}/libexec/update"));
    has(&r.out, &format!("systemd: restarted {UNITS}"));
    has(&r.out, "docs: updating the container");
    has(&r.out, "edge: updating the container");
    assert_eq!(
        step_order(&r.out),
        "systemd: restarted\nsandbox: building\ndocs: updating\nedge: updating\nlabels: making"
    );
    lacks(&r.out, "next:");
    assert_eq!(h.owed_steps(), "");
    // The labels are made in the instance's repository through the site:
    // each row of the table the site does not hold yet is the tickets
    // port's one `ensure_mark` the drained command asks, and no direct
    // make of a label. Which rows the command brings is its own law.
    assert_eq!(h.calls("gh"), "", "no gh was run");
    let wrote = site.wrote();
    assert!(
        wrote
            .iter()
            .any(|w| matches!(w, tehas_ports::Write::EnsureMark(_))),
        "no ensure_mark reached the site: {wrote:?}"
    );
    // Nothing of the host's real /etc or /usr/local/bin was read.
    lacks(&r.out, "Login:");
}

/// The files under `dir`, each as its relative name and its bytes, sorted.
fn file_tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir).unwrap().display().to_string();
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn a_failed_carry_leaves_the_installed_programs_byte_for_byte_untouched() {
    // An update the carry cannot get past: the control issue's read has
    // no answer, so install.sh stops with 69 at the carry, before the
    // first copy of a program. The programs already on the host keep
    // serving unchanged, the carry's fail flag holds the host, and no
    // unit is restarted or enabled. The real install.sh and the real
    // console make the run: where [ -x ] finds no built console,
    // install.sh carries with the test console itself.
    let mut h = real("carry-halt");
    // The case names the control issue itself: the carry must be set to
    // read, whatever the shared fixture holds.
    h.instance_with(&[
        "TEHAS_ADAPTER_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_CONTROL_ISSUE=1",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
    ]);
    // The site answers the labels; the digest read of the control issue
    // has no answer: the site cannot be reached. Nothing on the host
    // answers that read.
    let _site = h.serve_site_faulted(&site_world(), |f| {
        f.on(
            tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::Several),
            tehas_ports::fake::Fault::Unreachable,
        )
    });
    installed_once(&h);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let libexec = h.home.join("libexec");
    let before = file_tree(&libexec);
    assert!(!before.is_empty(), "the install made no programs");
    h.clear_calls();
    // The once is spent no more: the carry must read, and nothing on the
    // host answers the read.
    fs::remove_file(Home::new(&h.home).state(State::PauseCarried)).unwrap();
    h.push_one("change 2");
    let r = h.update(&[]);
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "is not carried");
    has(&r.out, "nothing was installed, no unit is started");
    assert_eq!(file_tree(&libexec), before, "a program changed");
    let flag = fs::read_to_string(Home::new(&h.home).state(State::Pause))
        .expect("the carry wrote its fail flag");
    has(&flag, "could not be read");
    lacks(&h.calls(SYSTEMCTL_BIN), "restart");
    lacks(&h.calls(SYSTEMCTL_BIN), "enable");
}

#[test]
fn changed_unit_files_are_not_reported_as_applied_when_systemd_did_not_reload() {
    let mut h = real("reload");
    h.stub(
        SYSTEMCTL_BIN,
        r#"if [ "$2" = daemon-reload ]; then echo "Failed to connect to bus: No such file or directory" >&2; exit 1; fi
if [ "$2" = is-active ]; then echo active; fi"#,
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "systemd: systemctl --user daemon-reload did not run; the changed unit files are not in effect, no unit was restarted, and the step is not done",
    );
    has(&r.out, "Failed to connect to bus");
    lacks(&r.out, "systemd: restarted");
    lacks(&r.out, "docs: updating the container");
    assert_eq!(
        h.owed_steps(),
        format!("{}\nlabels", h.next_lines().join("\n"))
    );
    // The next run, with systemd answering, finishes what was recorded.
    // With the labels owed, the record is only whole when the site
    // stands to answer their make.
    h.systemctl_active();
    let _site = h.serve_site(&site_world());
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "follow-up(s) an earlier run did not finish (see {})",
            h.owed.display()
        ),
    );
    has(&r.out, &format!("systemd: restarted {UNITS}"));
    has(&r.out, "docs: updating the container");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn tehas_update_prints_install_shs_later_line_for_a_stale_login_copy_and_runs_nothing_for_it() {
    let mut h = real("login");
    h.login_setup();
    h.login_age();
    let _site = h.serve_site(&site_world());
    let before = h.login_state();
    installed_once(&h);
    let dev_bin = s(&h.dev_bin);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let after = |head: &str, out: &str| match out.split_once(head) {
        Some((_, step)) => step.to_string(),
        None => panic!("{head:?} is not in: {out}"),
    };
    let dev = [" && sudo /opt/tehas/bootstrap.sh dev boss"];
    let later = "only root installs it. Root's step:\n";
    has_step(&after(later, &r.out), &dev);
    lacks(
        &r.out,
        &format!("sudo {}/bootstrap.sh", h.checkout.display()),
    );
    has(
        &r.out,
        &format!("{dev_bin}/tehas is not this checkout's host/login/tehas"),
    );
    assert_eq!(h.calls("sudo"), "");
    assert_eq!(h.login_state(), before);
    // --check says it too, as install.sh printed it.
    let r = h.update(&["--check"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "Login:        NOT CURRENT");
    let differs = format!("differs: {dev_bin}/tehas. Root's step:\n");
    has_step(&after(&differs, &r.out), &dev);
    assert_eq!(h.calls("sudo"), "");
    assert_eq!(h.login_state(), before);
}

#[test]
fn a_checkout_that_no_longer_has_the_login_source_says_so_not_that_the_host_differs() {
    let h = real("login-gone");
    h.login_setup();
    h.login_age();
    let before = h.login_state();
    h.push_delete("host/login/tehas");
    let dev_bin = s(&h.dev_bin);
    let missing = format!(
        "{}/host/login/tehas is missing from this checkout",
        h.checkout.display()
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, &missing);
    has(&r.out, "no follow-up was run");
    lacks(&r.out, &format!("differs: {dev_bin}/tehas"));
    lacks(&r.out, "bootstrap.sh dev boss");
    assert_eq!(h.owed_steps(), "");
    assert_eq!(h.login_state(), before);
    let r = h.update(&["--check"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, &missing);
    lacks(&r.out, "Login:");
    lacks(&r.out, &format!("differs: {dev_bin}/tehas"));
}

#[test]
fn a_step_line_no_version_here_knows_stays_owed_until_something_knows_it() {
    let h = host("unknown-step", 0, "echo \"next: renew-dashboard --now\"");
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "WARN: 1 step line(s) name no step this command knows",
    );
    assert_eq!(h.owed_steps(), "renew-dashboard --now");
    h.push_install("echo \"tehas is up to date\"");
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "WARN: 1 step line(s) name no step this command knows",
    );
    has(&r.out, "next: renew-dashboard --now");
    assert_eq!(h.owed_steps(), "renew-dashboard --now");
}

#[test]
fn steps_an_install_sh_that_died_partway_recorded_are_run_by_the_next_one() {
    let h = host(
        "died",
        1,
        r#"echo "installed: libexec/dispatch"
"$TEHAS_CONSOLE" update steps record sandbox/Dockerfile edge/docs.Caddyfile
echo "tehas: /x is missing from this checkout" >&2
exit 1"#,
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "install: install.sh exited 1; no follow-up was run");
    assert_eq!(h.calls("build"), "");
    assert_eq!(h.owed_steps(), "sandbox\ndocs --force-recreate");
    h.push_install("echo \"tehas is up to date\"");
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "sandbox: building the image");
    has(&r.out, "docs: updating the container");
    assert_eq!(h.owed_steps(), "");
}

/// A host whose install.sh never answers, and a timeout that answers 124 for it.
fn install_hangs(name: &str) -> Host {
    let h = host(name, 0, "sleep 3600");
    h.stub(
        "timeout",
        &format!(
            "case \"$*\" in\n  *install.sh*) echo 'no answer'; exit 124 ;;\n  *) exec {} \"$@\" ;;\nesac",
            which("timeout")
        ),
    );
    h
}

#[test]
fn an_install_sh_that_stops_answering_is_stopped_at_its_limit() {
    let h = install_hangs("install-hangs");
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "install: install.sh gave no answer in 1800s and was stopped",
    );
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn an_install_sh_check_that_stops_answering_claims_no_copies() {
    let h = install_hangs("check-hangs");
    let before = h.head_sha();
    let r = h.update(&["--check"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "install: install.sh --check gave no answer in 1800s and was stopped; it changes nothing, so nothing was installed",
    );
    lacks(&r.out, "what it had copied");
    assert_eq!(h.head_sha(), before);
}

#[test]
fn a_step_owed_from_an_earlier_run_runs_where_its_id_says_it_runs() {
    let h = host("owed-order", 1, "echo \"next: units tehas-dispatch.timer\"");
    h.record(&["docs --force-recreate"]);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    // systemd first, whatever order the two were recorded in.
    assert_eq!(step_order(&r.out), "systemd: restarted\ndocs: updating");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn an_owed_units_line_from_before_a_unit_was_retired_restarts_the_current_units_and_leaves_nothing_owed(
) {
    let h = host("retired", 1, "echo \"tehas is up to date\"");
    // What the version before wrote, the retired timers among them.
    h.record(&["units tehas-dispatch.timer tehas-refresh.timer tehas-energy.service tehas-outsource-proxy.service tehas-top.service tehas-mcp.service tehas-mcp-fetch.socket tehas-preview.timer tehas-preview-sweep.timer tehas-protolab.timer tehas-improve.timer tehas-review.timer tehas-wiki-status.timer tehas-wiki.path tehas-clean.timer"]);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "systemd: restarted tehas-dispatch.timer tehas-mcp.service tehas-mcp-fetch.socket tehas-preview.timer tehas-preview-sweep.timer tehas-clean.timer",
    );
    lacks(&r.out, "tehas-refresh.timer");
    lacks(&r.out, "tehas-improve.timer");
    lacks(&r.out, "tehas-review.timer");
    lacks(&r.out, "tehas-energy.service");
    lacks(&r.out, "tehas-top.service");
    lacks(&r.out, "tehas-outsource-proxy.service");
    lacks(&r.out, "tehas-wiki");
    lacks(&r.out, "tehas-protolab.timer");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn an_update_removes_the_directory_of_the_parked_protolab_and_a_check_leaves_it() {
    let h = host("parked", 1, "echo \"tehas is up to date\"");
    let pages = h.home.join("protolab/7");
    fs::create_dir_all(&pages).unwrap();
    fs::write(pages.join("index.html"), "<p>7</p>\n").unwrap();
    let r = h.update(&["--check"]);
    lacks(&r.out, "removed:");
    assert!(pages.join("index.html").exists());
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!("removed: {}", h.home.join("protolab").display()),
    );
    assert!(!h.home.join("protolab").exists());
}

#[test]
fn the_compose_files_pin_the_project_names_the_liveness_check_filters_on() {
    for (file, name) in [
        ("docs.compose.yaml", "tehas-docs"),
        ("router.compose.yaml", "tehas-edge"),
    ] {
        has(
            &fs::read_to_string(root().join("host/edge").join(file)).unwrap(),
            &format!("name: {name}"),
        );
    }
}

#[test]
fn an_up_to_date_checkout_still_moves_the_image_to_the_pi_rukas_commit_it_follows() {
    let h = host("rukas-moves", 0, "");
    rukas_build(&h, 0);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.calls("build"), "build --if-moved");
    has(
        &h.calls("timeout"),
        &format!("{}/sandbox/build.sh --if-moved", h.home.display()),
    );
}

#[test]
fn a_run_that_built_the_sandbox_image_does_not_look_at_the_head_again() {
    let h = host("rukas-built", 1, "echo \"next: sandbox\"");
    rukas_build(&h, 0);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.calls("build"), "build ");
}

#[test]
fn an_image_that_cannot_be_moved_fails_the_update() {
    let h = host("rukas-fails", 0, "");
    rukas_build(&h, 1);
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "pi-rukas: the image was not moved to the commit versions.env follows",
    );
}

#[test]
fn a_build_that_ignores_its_term_is_killed_and_the_update_still_answers() {
    let h = host("rukas-term", 0, "");
    rukas_build(&h, 0);
    write_exe(
        h.home.join("sandbox/build.sh"),
        "#!/usr/bin/env bash\ntrap '' TERM\nsleep 30\n",
    )
    .unwrap();
    // The build's limit cut to a second and its grace to one more.
    let rt = which("timeout");
    h.stub(
        "timeout",
        &format!(
            "case \"$*\" in\n  *build.sh*) if [ \"$1\" = -k ]; then shift 3; exec {rt} -k 1 1 \"$@\"; fi\n    shift; exec {rt} 1 \"$@\" ;;\n  *) exec {rt} \"$@\" ;;\nesac"
        ),
    );
    let start = Instant::now();
    let r = h.update(&[]);
    assert!(start.elapsed() < Duration::from_millis(15000));
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &h.calls("timeout"),
        &format!(
            "-k 60 7200 {}/sandbox/build.sh --if-moved",
            h.home.display()
        ),
    );
    has(
        &r.out,
        "pi-rukas: the image was not moved to the commit versions.env follows",
    );
}

#[test]
fn check_says_the_commit_moved_and_builds_nothing() {
    let h = host("rukas-check", 0, "");
    rukas_build(&h, 3);
    let r = h.update(&["--check"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(h.calls("build"), "build --check");
    has(&r.out, "pi-rukas: stub");
}

#[test]
fn check_whose_build_check_failed_exits_1_and_78_for_its_settings() {
    for (build, want) in [(1, 1), (124, 1), (78, 78)] {
        let h = host("rukas-check-fails", 0, "");
        rukas_build(&h, build);
        let r = h.update(&["--check"]);
        assert_eq!(r.rc, want, "build {build}: {}", r.out);
    }
}

#[test]
fn a_versions_env_with_no_pi_rukas_follow_leaves_the_image_alone() {
    let h = host("rukas-commit", 0, "");
    fs::write(
        h.home.join("versions.env"),
        "PI_RUKAS_COMMIT=0123456789abcdef0123456789abcdef01234567\n",
    )
    .unwrap();
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.calls("build"), "");
}

/// A line of its own that an earlier 2.4 took holds the host on that pi-rukas,
/// and the manual of this version speaks of another: the update says so.
#[test]
fn an_update_says_that_the_host_s_own_line_keeps_an_older_pi_rukas() {
    const SAID: &str = "pi-rukas: PI_RUKAS_FOLLOW=release:3.0 in instance.env keeps this host on pi-rukas 3.0, while the manual speaks of 3.4: before 3.3 lean takes back the test files that a run writes, and before 3.2 no merge-paused ticket stops a merge. Take the line out to follow 3.4, and run tehas update again";
    let now = format!("PI_RUKAS_FOLLOW={}", tehas_core::rukas::LINES.follow);
    for (line, said) in [("PI_RUKAS_FOLLOW=release:3.0", true), (now.as_str(), false)] {
        let mut h = host("stays", 0, "");
        h.instance_with(&[MINIMAL, &[line]].concat());
        let r = h.update(&[]);
        assert_eq!(r.rc, 0, "{line}: {}", r.out);
        assert_eq!(
            r.out.lines().filter(|l| *l == SAID).count(),
            usize::from(said),
            "{line}: {}",
            r.out
        );
    }
}

#[test]
fn an_image_past_the_hosts_clone_asks_for_bootstrap_sh_user_on_a_later_line() {
    let h = host("rukas-past", 0, "");
    rukas_build(&h, 0);
    h.rukas_clone(IMAGE_HEAD);
    h.rukas_image(IMAGE_HEAD);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "later: {}/bootstrap.sh user   (pi-rukas moved to {}",
            h.checkout.display(),
            &IMAGE_HEAD[..7]
        ),
    );
    has(&r.out, "until it runs, --check says Dependencies: NOT OK)");
    // The image step still ran, and this line is not a step.
    assert_eq!(h.calls("build"), "build --if-moved");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn a_clone_on_the_images_commit_asks_for_nothing() {
    let h = host("rukas-same", 0, "");
    rukas_build(&h, 0);
    let head = h.rukas_clone(IMAGE_HEAD);
    h.rukas_image(&head);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        head,
        git(Some(&h.home.join("repos/pi-rukas")), &["rev-parse", "HEAD"])
    );
    lacks(&r.out, "pi-rukas moved to");
    lacks(&r.out, "bootstrap.sh user");
}

#[test]
fn a_host_with_no_clone_and_one_with_no_label_on_its_image_say_nothing_and_end_0() {
    for (clone, image) in [("none", IMAGE_HEAD), (IMAGE_HEAD, "none")] {
        let h = host("rukas-none", 0, "");
        rukas_build(&h, 0);
        h.rukas_clone(clone);
        h.rukas_image(image);
        let r = h.update(&[]);
        assert_eq!(r.rc, 0, "{}", r.out);
        lacks(&r.out, "pi-rukas moved to");
        lacks(&r.out, "bootstrap.sh user");
    }
}

#[test]
fn the_line_of_a_run_that_copied_versions_env_is_not_printed_twice() {
    let mut h = Host::new("rukas-once");
    h.instance();
    let body = format!(
        "echo 'later: {}/current/bootstrap.sh user   (versions.env changed; until it runs, --check says Dependencies: NOT OK)'",
        h.home.display()
    );
    h.platform(0, &body);
    rukas_build(&h, 0);
    h.rukas_clone(IMAGE_HEAD);
    h.rukas_image(IMAGE_HEAD);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        r.out
            .lines()
            .filter(|l| l.contains("bootstrap.sh user"))
            .count(),
        1
    );
    has(&r.out, "versions.env changed");
    lacks(&r.out, "pi-rukas moved to");
}

#[test]
fn pending_runs_the_steps_the_record_lists_in_step_order_and_clears_it() {
    let h = host(
        "pending",
        0,
        "echo \"install.sh must not run in this case\"",
    );
    h.record(&["docs --force-recreate", "sandbox"]);
    let th = s(&h.home);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "2 follow-up(s) an earlier run did not finish (see {})",
            h.owed.display()
        ),
    );
    has(&r.out, "next: docs --force-recreate");
    assert_eq!(step_order(&r.out), "sandbox: building\ndocs: updating");
    assert_eq!(h.calls("build"), "build");
    assert_eq!(
        h.calls(DOCKER_BIN),
        format!(
            "ps --quiet --filter label=com.docker.compose.project=tehas-docs
compose -f {th}/edge/docs.compose.yaml up -d --force-recreate"
        )
    );
    assert_eq!(h.owed_steps(), "");
    // Every call went through a timeout, and none was git's.
    assert_eq!(
        bounded(&h),
        format!(
            "{th}/sandbox/build.sh
docker ps --quiet --filter label=com.docker.compose.project=tehas-docs
docker compose -f {th}/edge/docs.compose.yaml up -d --force-recreate"
        )
    );
}

#[test]
fn pending_runs_with_no_checkout_and_no_current_and_calls_no_git() {
    let h = host("pending-no-git", 0, "");
    fs::remove_dir_all(&h.checkout).unwrap();
    h.stub(
        GIT_BIN,
        "echo \"git: a --pending run must not call this\" >&2; exit 128",
    );
    h.record(&["docs --force-recreate", "sandbox"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.calls(GIT_BIN), "");
    has(&r.out, "sandbox: building the image");
    has(&r.out, "docs: updating the container");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn pending_runs_no_install_sh_and_reads_no_release() {
    let h = host("pending-no-install", 0, "echo \"install.sh ran\"");
    h.stub(GIT_BIN, "");
    h.record(&["sandbox"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.calls("install"), "");
    lacks(&r.out, "install.sh ran");
    assert_eq!(h.calls("build"), "build");
}

#[test]
fn a_checkout_at_a_detached_head_does_not_stop_pending() {
    let h = host("detached", 0, "");
    git(Some(&h.checkout), &["checkout", "-q", "--detach", "HEAD"]);
    assert!(
        git_try(
            Some(&h.checkout),
            &["symbolic-ref", "--quiet", "--short", "HEAD"]
        )
        .is_none(),
        "the fixture left the checkout on a branch"
    );
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!(
            "{} is not on a branch (detached HEAD); nothing was changed",
            h.checkout.display()
        ),
    );
    h.record(&["docs --force-recreate", "sandbox"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "not on a branch");
    has(&r.out, "docs: updating the container");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn pending_with_an_empty_record_says_nothing_is_owed() {
    let h = host("pending-empty", 0, "");
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "update: nothing is owed");
    assert_eq!(h.calls("build"), "");
    assert_eq!(h.calls(DOCKER_BIN), "");
    assert_eq!(h.calls(SYSTEMCTL_BIN), "");
    assert_eq!(h.calls("install"), "");
}

#[test]
fn pending_with_a_record_of_a_step_no_version_here_knows_is_red_not_empty() {
    let h = host("pending-unknown", 0, "");
    h.record(&["renew-dashboard --now"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "WARN: 1 step line(s) name no step this command knows",
    );
    lacks(&r.out, "nothing is owed");
    assert_eq!(h.owed_steps(), "renew-dashboard --now");
}

#[test]
fn pending_takes_the_update_lock_as_a_real_run_does() {
    let h = host("pending-lock", 0, "");
    h.record(&["sandbox"]);
    let start = Instant::now();
    let r = held_run(&h, true, "--pending");
    assert_eq!(r.rc, 1, "{}", r.out);
    assert!(start.elapsed() < Duration::from_millis(5000));
    has(
        &r.out,
        &format!(
            "another update is running ({}), still held after 0s; nothing was changed",
            lock(&h)
        ),
    );
    assert_eq!(h.calls("build"), "");
    assert_eq!(h.owed_steps(), "sandbox");
}

#[test]
fn pending_with_check_or_to_is_refused_before_the_settings_are_read() {
    let mut h = Host::new("pending-args");
    h.record(&["sandbox"]);
    // No instance at all: the refusal is about the arguments, so 64, not 78.
    let r = h.update(&["--pending", "--check"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(
        &r.out,
        "--pending runs the recorded follow-ups, and does not go with --check",
    );
    assert_eq!(h.owed_steps(), "sandbox");
    h.instance();
    h.platform(0, "");
    h.record(&["sandbox"]);
    for args in [
        &["--check", "--pending"][..],
        &["--pending", "--to", "v1.2.3"],
        &["--to", "v1.2.3", "--pending"],
    ] {
        let r = h.update(args);
        assert_eq!(r.rc, 64, "{args:?}: {}", r.out);
        has(
            &r.out,
            "--pending runs the recorded follow-ups, and does not go with",
        );
    }
    assert_eq!(h.owed_steps(), "sandbox");
}

#[test]
fn a_step_that_fails_under_pending_stays_recorded_for_the_next_run() {
    let h = host("pending-fails", 0, "");
    h.docker_no_answer();
    h.record(&["docs --force-recreate", "sandbox"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "docs: docker ps failed; the step is not done");
    assert_eq!(h.calls("build"), "build");
    assert_eq!(h.owed_steps(), "docs --force-recreate");
}

#[test]
fn pending_runs_the_steps_with_the_platform_held() {
    let h = host("pending-held", 0, "");
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(Home::new(&h.home).state(State::UpdateHold), "").unwrap();
    h.record(&["docs --force-recreate"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "the platform is held");
    has(&r.out, "docs: updating the container");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn pending_runs_the_labels_step_once_and_clears_the_record() {
    let h = host("pending-labels", 0, "");
    h.record(&["labels"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "labels: making the tehas labels");
    assert_eq!(h.calls("tehas"), "labels");
    // Through a timeout, as every other outside call of a run.
    assert_eq!(
        bounded(&h),
        format!("{}/bin/tehas labels", h.home.display())
    );
    assert_eq!(h.owed_steps(), "");
}

/// With an upstream named the owed labels step makes no labels, says why
/// in setup's words, and is done; the direct factory above still runs them.
#[test]
fn an_upstream_factory_s_owed_labels_step_makes_no_labels_and_is_done() {
    let mut h = host("labels-upstream", 0, "");
    let bot = tehas_core::accounts::bot_key("widget-bot");
    let bot_line = format!("TEHAS_BOT_LOGIN={bot}");
    let mut lines = MINIMAL.to_vec();
    lines.extend([
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        "TEHAS_ADAPTER_UPSTREAM_SPKI=\"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100\"",
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
        &bot_line,
    ]);
    h.instance_with(&lines);
    // The setup recorded the ids, so --pending owes none and asks no mint.
    let ids = Home::new(&h.home).state(State::AccountIds);
    fs::create_dir_all(ids.parent().unwrap()).unwrap();
    fs::write(&ids, format!("alice 1\n{bot} 2\n")).unwrap();
    h.record(&["labels"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "labels: no labels made: with an upstream named this release leaves the labels out; industry create and upgrade make the labels",
    );
    assert_eq!(h.calls("tehas"), "", "no tehas labels was run");
    assert_eq!(h.owed_steps(), "", "the step is done");
}

/// With an upstream named and no bot login set, neither TEHAS_BOT_LOGIN
/// nor state/github/login, the bot owes no id: `--pending` runs the
/// recorded follow-ups offline, asks no mint and ends 0
/// (tehas-app/tehas-factory#5764).
#[test]
fn an_upstream_factory_with_no_bot_login_runs_its_follow_ups_and_asks_no_mint() {
    let mut h = host("pending-upstream-no-bot", 0, "");
    let mut lines = MINIMAL.to_vec();
    lines.extend([
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        "TEHAS_ADAPTER_UPSTREAM_SPKI=\"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100\"",
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
    ]);
    h.instance_with(&lines);
    let login = Home::new(&h.home).state(State::BotLogin);
    assert!(!login.exists(), "no bot login is kept");
    let ids = Home::new(&h.home).state(State::AccountIds);
    fs::create_dir_all(ids.parent().unwrap()).unwrap();
    fs::write(&ids, "alice 1\n").unwrap();
    h.record(&["docs --force-recreate", "labels"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "the cycle token has no host to ask");
    lacks(&r.out, "no token was minted");
    lacks(&r.out, "still owed");
    has(&r.out, "docs: updating");
    has(&r.out, "labels: no labels made");
    assert_eq!(h.owed_steps(), "", "the follow-ups ran");
    assert_eq!(fs::read_to_string(&ids).unwrap(), "alice 1\n");
    assert!(!login.exists(), "no bot login was written");
}

#[test]
fn the_labels_step_runs_after_the_other_steps_and_a_failing_one_keeps_it_owed() {
    let h = host("labels-last", 0, "");
    h.record(&["docs --force-recreate", "labels"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(step_order(&r.out), "docs: updating\nlabels: making");
    assert_eq!(h.calls("tehas"), "labels");
    assert_eq!(h.owed_steps(), "");
    h.platform(0, "");
    carry_marker(&h);
    h.labels_fail();
    h.record(&["labels"]);
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "labels: tehas labels exited 1; the step is not done",
    );
    has(&r.out, "could not make tehas:ready");
    assert_eq!(h.owed_steps(), "labels");
    // The next run, with the host's command answering again.
    h.labels_ok();
    let _ = fs::remove_file(h.join("calls/tehas"));
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.calls("tehas"), "labels");
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn the_labels_step_names_the_hosts_command_and_is_owed_when_it_is_not_there() {
    let h = host("labels-gone", 0, "");
    h.record(&["labels"]);
    fs::remove_file(h.home.join("bin/tehas")).unwrap();
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!("labels: {}/bin/tehas is not installed", h.home.display()),
    );
    assert_eq!(h.calls("tehas"), "");
    assert_eq!(h.owed_steps(), "labels");
}

// The release line: a host installed from a release, updated over the
// served site. The releases and their files answer on the ports' fake
// world, as the deleted releases suite held them at home.

/// The machine's release architecture: releases are published for x86_64
/// only, so another machine says the word and passes, as the deleted suite
/// did for a host with no release to download.
fn release_arch() -> Option<&'static str> {
    let out = Command::new("uname").arg("-m").output().ok()?;
    match String::from_utf8_lossy(&out.stdout).trim() {
        "x86_64" | "amd64" => Some("x86_64"),
        _ => None,
    }
}

/// MINIMAL, the release line, the release repository read, and `extra`:
/// the instance of a host that updates from releases. The update loads the
/// settings over the process environment, so a release read sees what the
/// instance names and nothing the run's own environment added. The App is
/// not installed on the repository, so the read goes out as nobody, as
/// the home's token command says (#5622).
fn instance_from_release(h: &mut Host, extra: &[&str]) {
    let mut lines = MINIMAL.to_vec();
    lines.push("TEHAS_UPDATE_FROM=release");
    lines.push("TEHAS_RELEASE_REPO=acme/widget");
    lines.extend(extra);
    h.instance_with(&lines);
    h.stand_token_command(ReleaseToken::NotInstalled);
}

/// A home running the release `tag`: its tree beside the others, current
/// pointing at it, and the history the switch to it left.
fn host_at_release(h: &Host, tag: &str) {
    let versions = h.home.join("versions");
    fs::create_dir_all(versions.join(tag)).unwrap();
    fs::write(versions.join(tag).join("VERSION"), format!("{tag}\n")).unwrap();
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(
        Home::new(&h.home).state(State::ReleaseHistory),
        format!("{tag}\n"),
    )
    .unwrap();
    std::os::unix::fs::symlink(format!("versions/{tag}"), h.home.join("current")).unwrap();
}

/// What current names.
fn current_of(h: &Host) -> String {
    s(&fs::read_link(h.home.join("current")).unwrap())
}

/// The versions kept on the host, sorted.
fn versions_of(h: &Host) -> String {
    let mut kept: Vec<String> = fs::read_dir(h.home.join("versions"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    kept.sort();
    kept.join("\n")
}

/// The release tree of `tag` as the tarball carries it: its VERSION, the
/// units every version since 2.1 has, the settings rules its lib/config.sh
/// runs, and the install.sh that records
/// its call in the run's records. With `$T/install-refuses` there it says
/// what that file holds and ends with 1.
fn release_tree(dir: &Path, tag: &str) {
    fs::create_dir_all(dir.join("lib")).unwrap();
    let units = dir.join("host/systemd");
    fs::create_dir_all(&units).unwrap();
    for unit in UNITS.split(' ').filter(|u| *u != "tehas-read.service") {
        fs::write(units.join(unit), "").unwrap();
    }
    fs::write(dir.join("VERSION"), format!("{tag}\n")).unwrap();
    fs::write(
        dir.join("lib/config.sh"),
        "tehas_load() { :; }\ntehas_require_instance_settings() { true; }\n",
    )
    .unwrap();
    let install = format!(
        "#!/usr/bin/env bash\nprintf \"install %s\\n\" \"{tag} ${{*:-}}\" >>\"$T/calls/install\"\n\
         [ ! -e \"$T/install-refuses\" ] || {{ cat \"$T/install-refuses\" >&2; exit 1; }}\n"
    );
    write_exe(dir.join("install.sh"), install).unwrap();
}

/// A minisign that takes every signature and answers -Q as the real one does,
/// with the trusted comment, here the first line of the .minisig.
const MINISIGN: &str = r#"while [ $# -gt 0 ]; do case $1 in -x) x=$2 ;; -Q) q=1 ;; esac; shift; done
[ -z "${q:-}" ] || head -n 1 "$x""#;

/// The tarball that an update to the release `tag` asks for, packed for `arch`
/// with the host's own tar as a release is packed, with its name and its bytes.
fn pack_release(h: &Host, tag: &str, arch: &str) -> (String, Vec<u8>) {
    let package = tehas_core::release::package(tag, arch);
    let word = package.comment.split(' ').next().unwrap();
    pack_release_as(h, word, tag, arch)
}

/// The same, under the name that `word` begins.
fn pack_release_as(h: &Host, word: &str, tag: &str, arch: &str) -> (String, Vec<u8>) {
    let pack = h.join("pack");
    let _ = fs::remove_dir_all(&pack);
    let top = format!("{word}-{tag}");
    release_tree(&pack.join(&top), tag);
    let tarball = format!("{top}-linux-{arch}.tar.gz");
    let file = h.join("rel").join(&tarball);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let out = Command::new("tar")
        .arg("-czf")
        .arg(&file)
        .arg("-C")
        .arg(&pack)
        .arg(&top)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "tar: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (tarball, fs::read(&file).unwrap())
}

/// The world the release reads answer on: `newest` as the newest release
/// beside the `old` the host runs, the newest carrying its tarball, the
/// sha256 naming the tarball and its minisig, whose trusted comment names the
/// tag and the tarball.
fn release_world(old: &str, newest: &str, tarball: &str, bytes: &[u8]) -> tehas_ports::fake::World {
    let sums = format!("{}  {tarball}\n", tehas_core::sum::sha256_hex(bytes));
    let word = tarball.split("-v").next().unwrap();
    tehas_ports::fake::World::new()
        .named("acme/widget")
        .on_clock(tehas_ports::fake::Clock::new(tehas_ports::At::new(
            tehas_core::time::now(),
        )))
        .release(old, &[])
        .release_as(
            newest,
            false,
            tehas_core::version::prerelease(newest).is_some(),
            &[
                (tarball, bytes),
                (&format!("{tarball}.sha256"), sums.as_bytes()),
                (
                    &format!("{tarball}.minisig"),
                    format!("{word} {newest} {tarball}\n").as_bytes(),
                ),
            ],
        )
}

#[test]
fn a_follow_line_the_targets_image_cannot_run_stops_the_update_before_anything_changes() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = Host::new("follow-line");
    h.env("TEHAS_UPDATE_FROM", "release");
    instance_from_release(&mut h, &["PI_RUKAS_FOLLOW=release:0.16"]);
    host_at_release(&h, "v2.0.0");
    let (tarball, bytes) = pack_release(&h, "v2.1.0", arch);
    h.stub("minisign", MINISIGN);
    h.stub(SYSTEMCTL_BIN, "");
    // IMAGE_LAYER is the tehas.layer label of an image that is there; the
    // uid tag names sha256:before.
    h.stub(
        DOCKER_BIN,
        r#"case "$1 $2" in "image inspect")
  [ "${IMAGE_RC:-1}" != 0 ] || case "$*" in
    *tehas.layer*) printf "%s\n" "${IMAGE_LAYER:-}" ;;
    *.Id*) echo sha256:before ;;
  esac
  exit "${IMAGE_RC:-1}" ;; esac"#,
    );
    let _site = h.serve_site(&release_world("v2.0.0", "v2.1.0", &tarball, &bytes));
    // The instance follows a line of its own whose newest release has no
    // work-classic: the target's sandbox image could not run its programs.
    let r = h.update(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "rukas: ");
    has(&r.out, "sets PI_RUKAS_FOLLOW=release:0.16");
    has(&r.out, "set PI_RUKAS_FOLLOW=release:0.17 in");
    has(&r.out, "nothing was switched");
    assert_eq!(current_of(&h), "versions/v2.0.0");
    assert_eq!(h.calls("install"), "");
    assert_eq!(versions_of(&h), "v2.0.0");
    // The same instance on a line the image runs switches.
    instance_from_release(&mut h, &["PI_RUKAS_FOLLOW=release:0.17"]);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.1.0");
    has(&h.calls("install"), "install v2.1.0");
}

/// The lines of an instance that names an upstream.
const UPSTREAM: &[&str] = &[
    "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
    "TEHAS_ADAPTER_UPSTREAM_SPKI=\"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100\"",
    "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
    "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
];

#[test]
fn a_factory_behind_an_upstream_is_not_taken_below_2_2_and_is_told_who_does_it() {
    let mut h = Host::new("back-upstream");
    instance_from_release(&mut h, UPSTREAM);
    host_at_release(&h, "v2.2.0");
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    let site = h.serve_site(&release_world("v2.2.0", "v2.1.4", "t", b"t"));
    let before = file_tree(&h.home);
    let stands = |r: &Run| {
        assert!(file_tree(&h.home) == before, "{}", r.out);
        assert_eq!(current_of(&h), "versions/v2.2.0");
        assert_eq!(h.calls("install"), "");
        assert_eq!(downloads(&site), 0);
    };
    for to in ["v2.1.4", "v2.1.0-rc.1", "v1.4.1"] {
        for args in [&["--to", to][..], &["--check", "--to", to]] {
            let r = h.update(args);
            assert_eq!(r.rc, 78, "{args:?}: {}", r.out);
            has(&r.out, "nothing was changed");
            // Below v2.0.0 no industry takes it, so no command of one is named.
            let way = match to {
                "v1.4.1" => "no industry takes a factory below v2.0.0".to_string(),
                _ => format!("industry factory upgrade <project> --tag {to}"),
            };
            has(&r.out, &way);
            stands(&r);
        }
    }
    // No version at all is the usage error it always was.
    for to in ["v2.1", "2.1.4", "v2.1.4-gamma.1", "v2.2.0-rc"] {
        let r = h.update(&["--to", to]);
        assert_eq!(r.rc, 64, "{to}: {}", r.out);
        has(&r.out, "--to takes a version vX.Y.Z");
        stands(&r);
    }
    // A prerelease of 2.2 is 2.2: whatever stops it here, it is not this.
    let r = h.update(&["--to", "v2.2.0-rc.1"]);
    lacks(&r.out, "industry factory upgrade");
}

#[test]
fn the_way_back_that_the_refusal_names_is_open_when_its_steps_are_followed() {
    if release_arch().is_none() {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    }
    let mut h = Host::new("back-industry");
    instance_from_release(&mut h, UPSTREAM);
    host_at_release(&h, "v2.2.0");
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    release_tree(&h.home.join("versions/v2.1.4"), "v2.1.4");
    // What upstream_check of v2.1.4's own install.sh does: root's unit and
    // instance.env name one upstream, or nothing is installed.
    let (unit, env) = (h.join("root-unit"), h.instance_dir().join("instance.env"));
    let names_upstream = "Environment=TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org\n";
    fs::write(&unit, names_upstream).unwrap();
    let held = format!(
        "of() {{ sed -n 's/^\\(Environment=\\)*TEHAS_ADAPTER_UPSTREAM=//p' \"$1\"; }}\n\
         [ \"$(of '{}')\" = \"$(of '{}')\" ] || {{ echo 'tehas: TEHAS_ADAPTER_UPSTREAM is not the one of the unit: run sudo <root-owned copy>/bootstrap.sh plugins boss --upstream direct; nothing was installed' >&2; exit 78; }}\n",
        unit.display(),
        env.display()
    );
    let install = h.home.join("versions/v2.1.4/install.sh");
    let stub = fs::read_to_string(&install)
        .unwrap()
        .replacen('\n', &format!("\n{held}"), 1);
    write_exe(&install, stub).unwrap();
    let _site = h.serve_site(&release_world("v2.2.0", "v2.1.4", "t", b"t"));
    // The industry runs this very command, with the lines its settings give:
    // while they name the pair it is refused, so the pair comes first.
    let r = h.update(&["--to", "v2.1.4"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    let pair = r.out.find(
        "take adapter_client_cert and adapter_client_key out of factories/<project>/factory.toml and commit that",
    );
    let command = r
        .out
        .find("industry factory upgrade <project> --tag v2.1.4");
    // Root's lines, worded where root's words are: its copy first, then the
    // part of the version gone back to. They end where the third step begins.
    let step = r.out.find("tehas update: 2. ").expect(&r.out);
    let copy = step + r.out[step..].find('\n').expect(&r.out) + 1;
    let commit = r
        .out
        .find("3. commit the change of factories/<project>/factory.toml");
    let again = r.out.find("run the command of the industry again");
    assert!(pair.is_some() && pair < command, "{}", r.out);
    assert!(command < Some(copy) && Some(copy) < commit, "{}", r.out);
    if let Some(lines) = step_here(&r.out[copy..commit.unwrap()]) {
        let running = lines.find(
            " /opt/tehas checkout --detach v2.2.0 && { sudo /opt/tehas/bootstrap.sh plugins ",
        );
        let root = lines
            .find(" /opt/tehas checkout --detach v2.1.4 && sudo /opt/tehas/bootstrap.sh plugins ");
        let direct = lines.find(" --upstream direct && [ $first = 0 ]; }\n");
        assert!(running.is_some() && running < root, "{}", r.out);
        assert!(root < direct, "{}", r.out);
    }
    // A first part that is refused leaves a host in between, whose line ends
    // with a fault: it says what to do then.
    has(
        &r.out,
        "mend what the first part names, then run the same line again",
    );
    assert!(commit < again, "{}", r.out);
    // With the pair out, the industry pushes an instance without the lines;
    // root's unit names the upstream still, and the older version stops.
    instance_from_release(&mut h, &[]);
    let r = h.update(&["--to", "v2.1.4"]);
    assert_ne!(r.rc, 0, "{}", r.out);
    has(&r.out, "nothing was installed");
    assert_eq!(current_of(&h), "versions/v2.2.0");
    // Root's step takes it out of the unit, and the same command goes on.
    fs::write(&unit, "").unwrap();
    let r = h.update(&["--to", "v2.1.4"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.1.4");
    assert_eq!(h.calls("install").trim_end(), "install v2.1.4");
}

#[test]
fn a_release_not_whole_is_refused_before_the_switch_and_a_2_1_is_gone_back_to_as_before() {
    if release_arch().is_none() {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    }
    let mut h = Host::new("not-whole");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, "v2.2.0");
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    // Both are on the host, and the console of both says what it lacks.
    for tag in ["v2.2.1", "v2.1.4"] {
        let tree = h.home.join("versions").join(tag);
        release_tree(&tree, tag);
        fs::create_dir_all(tree.join("libexec")).unwrap();
        write_exe(
            tree.join("libexec/console"),
            "#!/bin/sh\n[ \"$1 $2\" = 'update featured' ] || exit 64\necho 'refused adapter it carries no table'\n",
        )
        .unwrap();
    }
    let _site = h.serve_site(&release_world("v2.2.1", "v2.1.4", "t", b"t"));
    let r = h.update(&["--to", "v2.2.1"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "release: v2.2.1 is not whole: it carries no table; nothing was switched",
    );
    has(&r.out, "run tehas update --to v2.2.1 again");
    assert_eq!(current_of(&h), "versions/v2.2.0");
    assert_eq!(h.calls("install"), "");
    let r = h.update(&["--to", "v2.1.4"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.1.4");
    assert_eq!(h.calls("install").trim_end(), "install v2.1.4");
}

/// What a refusal before the switch leaves: the host on v2.0.0, its history
/// and settings as they were, nothing unpacked and no install.sh run.
fn stands_on_v2_0_0(h: &Host, settings: &[u8]) {
    assert_eq!(current_of(h), "versions/v2.0.0");
    assert_eq!(versions_of(h), "v2.0.0");
    assert_eq!(
        fs::read_to_string(Home::new(&h.home).state(State::ReleaseHistory)).unwrap(),
        "v2.0.0\n"
    );
    assert_eq!(h.calls("install"), "");
    let env_file = h.instance_dir().join("instance.env");
    assert_eq!(fs::read(env_file).unwrap(), settings);
}

/// `text` with each run of white space as one space, so a law reads words
/// and not line ends.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_release_repository_that_is_not_public_changes_nothing_and_says_why() {
    let mut h = Host::new("release-private");
    h.env("TEHAS_UPDATE_FROM", "release");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, "v2.0.0");
    h.stub("minisign", MINISIGN);
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    let settings = fs::read(h.instance_dir().join("instance.env")).unwrap();
    let _site = h.serve_site(&release_world("v2.0.0", "v2.1.0", "t", b"t").private());
    for args in [&[][..], &["--to", "v2.1.0"], &["--check"]] {
        let r = h.update(args);
        assert_eq!(r.rc, 1, "{args:?}: {}", r.out);
        has(
            &r.out,
            "could not list the releases of acme/widget: not found, or not visible to this actor",
        );
        // Both readings of the one answer, and the cures named (#5622).
        has(
            &r.out,
            "there is no release to read from acme/widget: the name is wrong, or the repository is private",
        );
        has(&r.out, "github.com answers the same for both");
        has(&r.out, "install the app on acme/widget");
        has(&r.out, "make acme/widget public");
        has(&r.out, "take TEHAS_RELEASE_REPO out of instance.env");
        has(
            &r.out,
            "the version installed and the settings stand as they were; nothing was changed",
        );
        lacks(&r.out, "gh signed in");
        lacks(&r.out, "cannot read releases from a private repository yet");
        stands_on_v2_0_0(&h, &settings);
    }
}

#[test]
fn a_file_missing_from_a_public_release_is_not_called_private() {
    if release_arch().is_none() {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    }
    let mut h = Host::new("release-file-missing");
    h.env("TEHAS_UPDATE_FROM", "release");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, "v2.0.0");
    h.stub("minisign", MINISIGN);
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    let settings = fs::read(h.instance_dir().join("instance.env")).unwrap();
    // The list is read, so the repository is public: the release has no such file.
    let _site = h.serve_site(&release_world("v2.0.0", "v2.1.0", "t", b"t"));
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "could not download tehas-v2.1.0-linux-x86_64.tar.gz",
    );
    has(&r.out, "v2.1.0 was not installed; nothing was changed");
    lacks(&r.out, "private");
    stands_on_v2_0_0(&h, &settings);
}

/// What the site has published in the cases below: v1.0.0 and v1.1.0, each
/// with notes of its own, under the `newest` one, which alone has files.
fn three_releases(newest: &str, tarball: &str, bytes: &[u8]) -> tehas_ports::fake::World {
    release_world("v1.0.0", newest, tarball, bytes)
        .release("v1.1.0", &[])
        .release_notes("v1.0.0", "- the first release")
        .release_notes("v1.1.0", "### Adopter action\nSet TEHAS_EXAMPLE_KNOB.")
        .release_notes(newest, "- the newest one")
}

/// A host that runs from its platform checkout at the commit tagged `tag`,
/// with no current, and now updates from releases.
fn checkout_at(name: &str, tag: &str) -> Host {
    let mut h = Host::new(name);
    h.platform(0, "");
    git(Some(&h.checkout), &["tag", tag]);
    h.stub("minisign", MINISIGN);
    instance_from_release(&mut h, &[]);
    h
}

/// The files of releases the site has handed out.
fn downloads(site: &Serve) -> u32 {
    use tehas_ports::fake::{CodeHostOp, Op};
    site.calls(Op::CodeHost(CodeHostOp::Download))
}

/// The host still runs from its platform checkout: no current, no version
/// beside it and the checkout on `head`.
fn runs_from_its_checkout(h: &Host, head: &str) {
    assert!(fs::symlink_metadata(h.home.join("current")).is_err());
    assert!(!h.home.join("versions").exists());
    assert_eq!(h.state(), head);
}

#[test]
fn the_same_version_again_downloads_nothing_and_installs_from_current() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = Host::new("release-again");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, "v1.0.0");
    h.stub("minisign", MINISIGN);
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    let (tarball, bytes) = pack_release(&h, "v1.2.0", arch);
    let site = h.serve_site(&three_releases("v1.2.0", &tarball, &bytes));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(downloads(&site), 3, "{}", r.out);
    // Only the tree current names can answer the second run.
    h.clear_calls();
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(downloads(&site), 3, "{}", r.out);
    has(&r.out, "release: v1.2.0 is the version installed");
    lacks(&r.out, "\n== v");
    assert_eq!(h.calls("minisign"), "");
    assert_eq!(h.calls("install").trim_end(), "install v1.2.0");
    assert_eq!(current_of(&h), "versions/v1.2.0");
    assert_eq!(
        fs::read_to_string(Home::new(&h.home).state(State::ReleaseHistory)).unwrap(),
        "v1.0.0\nv1.2.0\n"
    );
}

#[test]
fn to_on_a_host_that_updates_from_its_checkout_is_refused() {
    let mut h = Host::new("to-on-a-checkout");
    h.platform(1, "");
    let head = h.state();
    // Published, so the version named is not what is refused.
    let site = h.serve_site(&release_world("v1.0.0", "v1.2.0", "t", b"t"));
    let refused = |h: &Host| {
        let r = h.update(&["--to", "v1.2.0"]);
        assert_eq!(r.rc, 64, "{}", r.out);
        has(&r.out, "--to installs a release, and this host updates from its platform checkout (TEHAS_UPDATE_FROM=git); nothing was changed");
        assert_eq!(h.state(), head);
        assert_eq!(h.calls("install"), "");
        assert_eq!(downloads(&site), 0);
    };
    // The host's own layout says it, with no setting.
    h.instance();
    refused(&h);
    // The setting says it, also on a host that has a current.
    let mut lines = MINIMAL.to_vec();
    lines.push("TEHAS_UPDATE_FROM=git");
    h.instance_with(&lines);
    host_at_release(&h, "v1.0.0");
    refused(&h);
    assert_eq!(current_of(&h), "versions/v1.0.0");
}

#[test]
fn a_checkout_tagged_v1_0_0_is_shown_only_the_notes_after_its_own_tag() {
    if release_arch().is_none() {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    }
    let mut h = checkout_at("checkout-notes", "v1.0.0");
    let head = h.state();
    let site = h.serve_site(&three_releases("v1.2.0", "t", b"t"));
    let r = h.update(&["--check"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        "release: installed none, this host ran from its platform checkout at v1.0.0, newest v1.2.0",
    );
    lacks(&r.out, "== v1.0.0");
    lacks(&r.out, "the first release");
    has(
        &r.out,
        "\n== v1.1.0\n  ### Adopter action\n  Set TEHAS_EXAMPLE_KNOB.\n\n== v1.2.0\n  - the newest one\n",
    );
    has(&r.out, "release: would switch to v1.2.0");
    assert_eq!(downloads(&site), 0);
    runs_from_its_checkout(&h, &head);
}

#[test]
fn a_checkout_at_the_newest_tag_is_shown_no_notes_and_still_would_switch() {
    if release_arch().is_none() {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    }
    let mut h = checkout_at("checkout-newest", "v1.2.0");
    let head = h.state();
    let site = h.serve_site(&three_releases("v1.2.0", "t", b"t"));
    let r = h.update(&["--check"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        "release: installed none, this host ran from its platform checkout at v1.2.0, newest v1.2.0",
    );
    lacks(&r.out, "\n== v");
    has(&r.out, "release: would switch to v1.2.0");
    assert_eq!(downloads(&site), 0);
    runs_from_its_checkout(&h, &head);
}

#[test]
fn a_checkout_tagged_a_prerelease_newer_than_the_newest_release_moves_to_that_prerelease_not_back()
{
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = checkout_at("checkout-prerelease", "v1.3.0-beta.1");
    let (tarball, bytes) = pack_release(&h, "v1.3.0-beta.1", arch);
    let _site = h.serve_site(&three_releases("v1.3.0-beta.1", &tarball, &bytes));
    let r = h.update(&["--check"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        "release: installed none, this host ran from its platform checkout at v1.3.0-beta.1, newest v1.1.0",
    );
    has(
        &r.out,
        "release: the checkout's v1.3.0-beta.1 is newer than the newest release; it moves to the release of its own tag",
    );
    has(&r.out, "release: would switch to v1.3.0-beta.1");
    lacks(&r.out, "going back");
    h.clear_calls();
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v1.3.0-beta.1");
    assert_eq!(h.calls("install").trim_end(), "install v1.3.0-beta.1");
}

#[test]
fn a_checkout_tagged_newer_than_any_release_and_not_published_changes_nothing() {
    if release_arch().is_none() {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    }
    let mut h = checkout_at("checkout-unpublished", "v1.5.0");
    let head = h.state();
    let site = h.serve_site(&three_releases("v1.2.0", "t", b"t"));
    for args in [&["--check"][..], &[]] {
        let r = h.update(args);
        assert_eq!(r.rc, 1, "{args:?}: {}", r.out);
        has(
            &r.out,
            "release: the checkout's v1.5.0 is newer than the newest release v1.2.0 and is not published; tehas update --to names the release to move to; nothing was changed",
        );
        lacks(&r.out, "would switch");
        assert_eq!(downloads(&site), 0);
        assert_eq!(h.calls("install"), "");
        runs_from_its_checkout(&h, &head);
    }
}

#[test]
fn an_update_from_a_tagged_checkout_at_the_newest_release_still_downloads_and_switches() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = checkout_at("checkout-switches", "v1.2.0");
    let head = h.state();
    let (tarball, bytes) = pack_release(&h, "v1.2.0", arch);
    let site = h.serve_site(&three_releases("v1.2.0", &tarball, &bytes));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "this host ran from its platform checkout at v1.2.0, newest v1.2.0",
    );
    lacks(&r.out, "\n== v");
    has(
        &r.out,
        "release: current is v1.2.0, was the platform checkout",
    );
    assert_eq!(downloads(&site), 3);
    assert_eq!(current_of(&h), "versions/v1.2.0");
    // The release's own install.sh ran, and the checkout stays as it was.
    assert_eq!(h.calls("install").trim_end(), "install v1.2.0");
    assert_eq!(h.state(), head);
}

#[test]
fn the_help_and_the_manual_say_a_private_repository_rides_the_apps_token() {
    // #5622: the known issue is gone; what the pages say instead is the
    // road and its shape, and no page promises the update a road it does
    // not have.
    let docs = root().join("host/docs");
    for (name, page) in [
        ("the help", root().join("console/src/usage/update.txt")),
        ("tools-update.md", docs.join("tools-update.md")),
        ("tools.md", docs.join("tools.md")),
    ] {
        let text = flat(&fs::read_to_string(page).unwrap().replace('`', ""));
        for gone in [
            "2.2 cannot read releases from a private repository",
            "reaches a private repository",
            "gh when it is signed in",
        ] {
            assert!(!text.contains(gone), "{name} still promises: {gone}");
        }
        assert!(
            text.contains("the app is installed on") || text.contains("the App is installed on"),
            "{name} does not say when the token rides"
        );
    }
    let text = flat(
        &fs::read_to_string(docs.join("tools-update.md"))
            .unwrap()
            .replace('`', ""),
    );
    for words in [
        "token goes to the code host's API host alone",
        "does not carry it",
        "ends the read with its cause",
        "Behind an industry",
    ] {
        assert!(
            text.contains(words),
            "tools-update.md does not say: {words}"
        );
    }
}

#[test]
fn a_follow_line_past_the_targets_image_stops_the_update_before_anything_is_fetched() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = Host::new("follow-past");
    h.env("TEHAS_UPDATE_FROM", "release");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, "v2.1.3");
    let (tarball, bytes) = pack_release(&h, "v2.2.0", arch);
    h.stub("minisign", MINISIGN);
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    let _site = h.serve_site(&release_world("v2.1.3", "v2.2.0", &tarball, &bytes));
    for follow in ["release", "release:1", "release:2"] {
        instance_from_release(&mut h, &[&format!("PI_RUKAS_FOLLOW={follow}")]);
        let r = h.update(&[]);
        assert_eq!(r.rc, 78, "{}", r.out);
        has(
            &r.out,
            &format!(
                "rukas: {}/instance.env sets PI_RUKAS_FOLLOW={follow}, which follows pi-rukas releases this version cannot build its sandbox image on; set PI_RUKAS_FOLLOW=release:1.0, or drop the line to follow the pin v2.2.0 carries; nothing was switched",
                h.instance_dir().display()
            ),
        );
        assert_eq!(h.calls("minisign"), "");
        assert_eq!(versions_of(&h), "v2.1.3");
        assert_eq!(current_of(&h), "versions/v2.1.3");
        assert_eq!(h.calls("install"), "");
    }
    // A branch is the sandbox build's to judge.
    instance_from_release(&mut h, &["PI_RUKAS_FOLLOW=branch:main"]);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.2.0");
}

#[test]
fn a_checkout_host_whose_first_install_from_a_release_fails_runs_from_its_checkout_again() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = Host::new("first-release-fails");
    h.platform(0, "");
    carry_marker(&h);
    instance_from_release(&mut h, &[]);
    let (tarball, bytes) = pack_release(&h, "v2.1.0", arch);
    h.stub("minisign", MINISIGN);
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    let _site = h.serve_site(&release_world("v2.0.0", "v2.1.0", &tarball, &bytes));
    let refuses = h.join("install-refuses");
    fs::write(
        &refuses,
        "tehas: a poll is running; nothing was installed\n",
    )
    .unwrap();
    let env_file = h.instance_dir().join("instance.env");
    let history = Home::new(&h.home).state(State::ReleaseHistory);
    let programs = |h: &Host| ["platform", "bin", "libexec"].map(|d| file_tree(&h.home.join(d)));
    let (settings, switched) = (fs::read(&env_file).unwrap(), fs::read(&history).ok());
    let before = programs(&h);
    let current = h.home.join("current");
    assert!(fs::symlink_metadata(&current).is_err());

    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    for words in [
        "release: installed none, this host ran from its platform checkout, newest v2.1.0",
        "release: current is v2.1.0, was the platform checkout",
        "tehas: a poll is running; nothing was installed",
        "install: install.sh exited 1; no follow-up was run",
        "release: install.sh did not finish v2.1.0, so current is the platform checkout again",
    ] {
        has(&r.out, words);
    }
    assert_eq!(h.calls("install"), "install v2.1.0 ");
    // No link, not even one that names nothing.
    assert!(fs::symlink_metadata(&current).is_err(), "{}", r.out);
    assert_eq!(programs(&h), before);
    assert_eq!(fs::read(&env_file).unwrap(), settings);
    let switched_after = fs::read(&history).ok();
    let kept_after = versions_of(&h);

    // The install.sh asked next is the checkout's: by a check that still
    // looks at releases, and by an update told its source from the home.
    h.clear_calls();
    let r = h.update(&["--check"]);
    has(&r.out, "release: would switch to v2.1.0");
    assert_eq!(h.calls("install"), "install --check");
    h.clear_calls();
    h.instance();
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.calls("install"), "install ");
    assert!(fs::symlink_metadata(&current).is_err(), "{}", r.out);

    // The history names no switch that did not stand, and its tree is gone.
    assert_eq!(kept_after, "");
    let text = |b: &Option<Vec<u8>>| b.as_ref().map(|b| String::from_utf8_lossy(b).into_owned());
    assert_eq!(text(&switched_after), text(&switched));
}

/// `text` from the line that names root's step on, or nothing.
fn roots_step(text: &str) -> Option<&str> {
    text.find("cannot use what root's step set up")
        .map(|at| &text[at..])
}

#[test]
fn the_way_back_to_a_2_1_ends_with_roots_step_and_no_other_update_says_it() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    for (to, owed) in [("v2.1.3", true), ("v2.0.4", false), ("v2.2.1", false)] {
        let mut h = Host::new(&format!("way-back-{to}"));
        h.env("TEHAS_UPDATE_FROM", "release");
        instance_from_release(&mut h, &[]);
        host_at_release(&h, "v2.2.0");
        let (tarball, bytes) = pack_release(&h, to, arch);
        h.stub("minisign", MINISIGN);
        h.stub(SYSTEMCTL_BIN, "");
        h.stub(DOCKER_BIN, "exit 1");
        let _site = h.serve_site(&release_world("v2.2.0", to, &tarball, &bytes));
        // An install.sh that installed nothing owes root nothing.
        let refuses = h.join("install-refuses");
        fs::write(
            &refuses,
            "tehas: a poll is running; nothing was installed\n",
        )
        .unwrap();
        let r = h.update(&["--to", to]);
        assert_eq!(r.rc, 1, "{}", r.out);
        assert_eq!(current_of(&h), "versions/v2.2.0");
        assert_eq!(roots_step(&r.out), None, "{}", r.out);
        fs::remove_file(&refuses).unwrap();

        let r = h.update(&["--to", to]);
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(current_of(&h), format!("versions/{to}"));
        let step = roots_step(&r.out);
        assert_eq!(step.is_some(), owed, "{to}: {}", r.out);
        if let Some(step) = step {
            let (_, step) = step.split_once('\n').expect(step);
            has_step(
                step,
                &[
                    " /opt/tehas checkout --detach v2.1.3 && sudo /opt/tehas/bootstrap.sh plugins ",
                    " --repo acme/widget\n  then reboot, or run sudo loginctl terminate-user ",
                ],
            );
        }
    }
}

/// The harm: 2.3 knows neither the read server's unit nor its command, so the
/// port stays open with nobody to look after it.
#[test]
fn the_way_back_to_a_version_without_the_read_server_ends_it_before_anything_is_installed() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = Host::new("way-back-read");
    h.env("TEHAS_UPDATE_FROM", "release");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, "v2.4.0");
    let units = h.join("home/.config/systemd/user");
    fs::create_dir_all(&units).unwrap();
    fs::write(units.join("tehas-read.service"), "").unwrap();
    let enabled = units.join("default.target.wants/tehas-read.service");
    fs::create_dir_all(enabled.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(units.join("tehas-read.service"), &enabled).unwrap();
    let (tarball, bytes) = pack_release(&h, "v2.3.1", arch);
    h.stub("minisign", MINISIGN);
    h.stub(DOCKER_BIN, "exit 1");
    let _site = h.serve_site(&release_world("v2.4.0", "v2.3.1", &tarball, &bytes));
    let end = "--user disable --now tehas-read.service";
    let is_off = "systemd: stopped and disabled tehas-read.service";

    h.stub(SYSTEMCTL_BIN, "exit 1");
    let r = h.update(&["--to", "v2.3.1", "--check"]);
    lacks(&r.out, is_off);
    assert_eq!(h.calls(SYSTEMCTL_BIN), "", "a check changed something");
    h.clear_calls();
    let r = h.update(&["--to", "v2.3.1"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "tehas-read.service could not be stopped");
    assert_eq!(h.calls("install"), "");
    assert_eq!(current_of(&h), "versions/v2.4.0");

    h.stub(SYSTEMCTL_BIN, "");
    h.clear_calls();
    let refuses = h.join("install-refuses");
    fs::write(
        &refuses,
        "tehas: a poll is running; nothing was installed\n",
    )
    .unwrap();
    let r = h.update(&["--to", "v2.3.1"]);
    assert_eq!(current_of(&h), "versions/v2.4.0");
    has(&r.out, " --user enable --now tehas-read.service");
    fs::remove_file(&refuses).unwrap();

    // It says so too when install.sh cannot be run: a folder has the name of
    // the file for its output.
    let blocks = r#"for d in "$TMPDIR"/tehas-update.*; do mkdir "$d/out"; done"#;
    h.stub(SYSTEMCTL_BIN, blocks);
    h.clear_calls();
    let r = h.update(&["--to", "v2.3.1"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "could not run install.sh");
    has(&r.out, " --user enable --now tehas-read.service");
    assert_eq!(h.calls("install"), "");
    assert_eq!(current_of(&h), "versions/v2.4.0");
    h.stub(SYSTEMCTL_BIN, "");

    h.clear_calls();
    let r = h.update(&["--to", "v2.3.1"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, is_off);
    lacks(&r.out, "enable --now");
    assert_eq!(h.calls(SYSTEMCTL_BIN), end);
    assert_eq!(current_of(&h), "versions/v2.3.1");
}

/// The harm: a server that a person runs in a shell keeps its port, though
/// systemd said yes to the end of the unit.
#[test]
fn a_server_outside_the_unit_that_still_listens_stops_the_way_back() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = Host::on(TestDir::short());
    h.env("TEHAS_UPDATE_FROM", "release");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, "v2.4.0");
    let units = h.join("home/.config/systemd/user");
    fs::create_dir_all(&units).unwrap();
    fs::write(units.join("tehas-read.service"), "").unwrap();
    let (tarball, bytes) = pack_release(&h, "v2.3.1", arch);
    h.stub("minisign", MINISIGN);
    h.stub(DOCKER_BIN, "exit 1");
    h.stub(SYSTEMCTL_BIN, "");
    let _site = h.serve_site(&release_world("v2.4.0", "v2.3.1", &tarball, &bytes));
    let door = tehas_core::home::Home::new(&h.home).socket_dir(tehas_core::home::Socket::ReadFront);
    fs::create_dir_all(&door).unwrap();
    let door = door.join(tehas_core::read_front::SOCKET);
    let listener = std::os::unix::net::UnixListener::bind(&door).unwrap();
    let r = h.update(&["--to", "v2.3.1"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    for said in [
        "may still listen outside tehas-read.service",
        "`tehasbot read serve`",
        "nothing was installed",
        " --user enable --now tehas-read.service",
    ] {
        has(&r.out, said);
    }
    assert_eq!(h.calls("install"), "");
    assert_eq!(current_of(&h), "versions/v2.4.0");

    drop(listener);
    let r = h.update(&["--to", "v2.3.1"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.3.1");
}

/// The harm: 2.3 takes a line that names the read server's unit for a
/// stranger's, never runs it, never removes it and ends 1 at each update. An
/// update to 2.4 that did not finish leaves such a line on every host, also
/// before the unit's file was copied. No user bus answers here, and a host that
/// never had the read server on is not refused its way back for that.
#[test]
fn the_way_back_leaves_no_owed_line_that_the_older_version_does_not_know() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    for copied in [false, true] {
        let mut h = Host::new(&format!("way-back-owed-{copied}"));
        h.env("TEHAS_UPDATE_FROM", "release");
        instance_from_release(&mut h, &[]);
        host_at_release(&h, "v2.4.0");
        if copied {
            let units = h.join("home/.config/systemd/user");
            fs::create_dir_all(&units).unwrap();
            fs::write(units.join("tehas-read.service"), "").unwrap();
        }
        h.record(&[&format!("units {UNITS}"), "sandbox"]);
        let (tarball, bytes) = pack_release(&h, "v2.3.1", arch);
        h.stub("minisign", MINISIGN);
        h.stub(DOCKER_BIN, "exit 1");
        h.stub(SYSTEMCTL_BIN, "exit 1");
        let _site = h.serve_site(&release_world("v2.4.0", "v2.3.1", &tarball, &bytes));
        let before = h.owed_steps();
        h.update(&["--to", "v2.3.1", "--check"]);
        assert_eq!(h.owed_steps(), before, "a check changed the record");
        // An install.sh that stops at once shows the record as it finds it.
        let refuses = h.join("install-refuses");
        fs::write(&refuses, "tehas: a poll is running\n").unwrap();
        let r = h.update(&["--to", "v2.3.1"]);
        assert_eq!(h.calls("install").lines().last(), Some("install v2.3.1 "));
        let known = UNITS.replace(" tehas-read.service", "");
        assert_eq!(
            h.owed_steps(),
            format!("units {known}\nsandbox"),
            "{}",
            r.out
        );
        assert_eq!(r.out.contains("it is left as it is"), copied, "{}", r.out);
        // It says what it saw, and not that no server runs.
        let seen = format!("no {}/run/read-front says", h.home.display());
        assert_eq!(r.out.contains(&seen), copied, "{}", r.out);
        lacks(&r.out, "does not run");
        lacks(&r.out, "never started");
    }
}

#[test]
fn an_update_says_that_two_ids_of_the_app_differ_and_goes_on() {
    let mut h = Host::new("two-app-ids");
    let mut lines = MINIMAL.to_vec();
    lines.push("TEHAS_GITHUB_APP_ID=2");
    h.instance_with(&lines);
    h.platform(0, "");
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "tehas: TEHAS_GITHUB_APP_ID and TEHAS_ADAPTER_APP_ID are both set and differ: TEHAS_ADAPTER_APP_ID is used",
    );
}

/// The releases as they were published, by the words their files begin with,
/// and those to come from v2.2.0-beta.1 on: v2.2.0-alpha.7 and all before it have the older file
/// alone, 2.2 from v2.2.0-alpha.8 on has both. The last stands here with the new one
/// alone, which an update takes too.
const PUBLISHED: &[(&str, &[&str])] = &[
    ("v2.0.1", &["tehas"]),
    ("v2.1.4", &["tehas"]),
    ("v2.2.0-alpha.6", &["tehas"]),
    ("v2.2.0-alpha.7", &["tehas"]),
    ("v2.2.0-alpha.8", &["tehas", "tehas-factory"]),
    ("v2.2.0-alpha.16", &["tehas", "tehas-factory"]),
    ("v2.2.0-beta.1", &["tehas", "tehas-factory"]),
    ("v2.2.0", &["tehas", "tehas-factory"]),
    ("v2.3.0", &["tehas-factory"]),
];

/// A host on `from` whose site has published `to` with the files of `words`.
fn host_of_a_release(from: &str, to: &str, words: &[&str], arch: &str) -> (Host, Serve) {
    let mut h = Host::new(&format!("to-{to}-of-{}", words.len()));
    h.env("TEHAS_UPDATE_FROM", "release");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, from);
    h.stub("minisign", MINISIGN);
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for word in words {
        let (tarball, bytes) = pack_release_as(&h, word, to, arch);
        let sum = tehas_core::sum::sha256_hex(&bytes);
        files.push((
            format!("{tarball}.sha256"),
            format!("{sum}  {tarball}\n").into(),
        ));
        files.push((
            format!("{tarball}.minisig"),
            format!("{word} {to} {tarball}\n").into(),
        ));
        files.push((tarball, bytes));
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let pre = tehas_core::version::prerelease(to).is_some();
    let world = three_releases("v1.2.0", "t", b"t")
        .release(from, &[])
        .release_as(to, false, pre, &files);
    let site = h.serve_site(&world);
    (h, site)
}

#[test]
fn an_update_reaches_every_published_release_by_the_files_that_it_has() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    for (to, words) in PUBLISHED {
        let (h, site) = host_of_a_release("v2.2.0-beta.2", to, words, arch);
        let r = h.update(&["--to", to]);
        assert_eq!(r.rc, 0, "{to}: {}", r.out);
        assert_eq!(downloads(&site), 3, "{to}: {}", r.out);
        assert_eq!(current_of(&h), format!("versions/{to}"));
        assert_eq!(h.calls("install").trim_end(), format!("install {to}"));
    }
}

#[test]
fn a_missing_file_never_tries_the_other_name() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    for (to, has_alone, asked) in [
        ("v2.2.0", "tehas", "tehas-factory"),
        ("v2.1.4", "tehas-factory", "tehas"),
    ] {
        let (h, site) = host_of_a_release("v2.2.0-beta.2", to, &[has_alone], arch);
        let r = h.update(&["--to", to]);
        assert_eq!(r.rc, 1, "{to}: {}", r.out);
        has(
            &r.out,
            &format!("could not download {asked}-{to}-linux-{arch}.tar.gz of acme/widget"),
        );
        has(
            &r.out,
            &format!("release: {to} was not installed; nothing was changed"),
        );
        assert_eq!(downloads(&site), 1, "{to}: {}", r.out);
        assert_eq!(h.calls("minisign"), "", "{to}");
        assert_eq!(current_of(&h), "versions/v2.2.0-beta.2");
        assert_eq!(h.calls("install"), "", "{to}");
    }
}

/// The harm: the port is open under a version that does not know it, where a
/// person had started the server by hand and systemd gives no answer. The server
/// that waits for the clock, or for its next start, has no socket yet.
#[test]
fn a_server_that_was_started_and_cannot_be_stopped_stops_the_way_back() {
    let Some(arch) = release_arch() else {
        return;
    };
    let mut h = Host::on(TestDir::short());
    h.env("TEHAS_UPDATE_FROM", "release");
    instance_from_release(&mut h, &[]);
    host_at_release(&h, "v2.4.0");
    let units = h.join("home/.config/systemd/user");
    fs::create_dir_all(&units).unwrap();
    fs::write(units.join("tehas-read.service"), "").unwrap();
    let (tarball, bytes) = pack_release(&h, "v2.3.1", arch);
    h.stub("minisign", MINISIGN);
    h.stub(DOCKER_BIN, "exit 1");
    h.stub(SYSTEMCTL_BIN, "exit 1");
    let _site = h.serve_site(&release_world("v2.4.0", "v2.3.1", &tarball, &bytes));
    let door = tehas_core::home::Home::new(&h.home).socket_dir(tehas_core::home::Socket::ReadFront);
    fs::create_dir_all(&door).unwrap();
    let r = h.update(&["--to", "v2.3.1"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "could not be stopped");
    assert_eq!(h.calls("install"), "");
    assert_eq!(current_of(&h), "versions/v2.4.0");
}
