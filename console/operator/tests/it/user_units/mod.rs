//! Whether this host can stand the operator's units under the user's own
//! service manager, asked before a law judges the operator by them.
//!
//! A user's manager builds a unit's sandbox out of unprivileged user
//! namespaces, which a host may refuse. `ProtectHome=` then hides nothing
//! and says nothing, and `PrivateDevices=` ends the unit before its program
//! starts: a law would blame the operator for the host. So a unit of our
//! own is asked first. It carries those two settings only, not the shipped
//! unit's: a fault of a shipped line must fail a law, never excuse it.
//!
//! A law that cannot run says `SKIPPED <law>: <reason>`, which
//! `scripts/verify.sh` prints as a `skip` line. Where
//! `TEHAS_USER_UNITS_REQUIRED` is set, to anything but 0, it fails instead.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use tehas_core::testing::{tool_of_the_machine, SYSTEMCTL_BIN};

const REQUIRED: &str = "TEHAS_USER_UNITS_REQUIRED";

/// What `ProtectHome=` empties, and `PrivateTmp=` replaces: a law whose
/// place stood there would test the hiding, not the units.
const HIDDEN: [&str; 5] = ["/tmp", "/var/tmp", "/home", "/root", "/run/user"];

/// What a law needs of this user's service manager. One that starts no
/// service needs no sandbox: it must run where only the sandbox is missing.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Needs {
    Manager,
    Sandbox,
}

/// Whether `law` can stand the operator's units with its files at `place`.
/// When it cannot, the reason is said, or fails the law where it must run.
pub(crate) fn can_run(law: &str, needs: Needs, place: &Path) -> bool {
    let why = why_not(needs, place);
    if why.is_empty() {
        return true;
    }
    let required = std::env::var_os(REQUIRED).is_some_and(|v| v != "0");
    let line = not_run(law, &why.join("; "), required);
    // Past the test harness, which keeps what a passing test prints to
    // itself, and on a line of its own: cargo test's dots end no line.
    std::io::stderr()
        .write_all(format!("\n{line}\n").as_bytes())
        .expect("the reason is said");
    false
}

fn not_run(law: &str, why: &str, required: bool) -> String {
    assert!(
        !required,
        "{law} cannot run here, and {REQUIRED} asks it to: {why}"
    );
    format!("SKIPPED {law}: {why}")
}

/// The program of this machine: these laws are about a real service manager.
pub fn manager() -> PathBuf {
    tool_of_the_machine(SYSTEMCTL_BIN).unwrap_or_else(|| SYSTEMCTL_BIN.into())
}

pub fn unit(words: &[&str]) -> bool {
    Command::new(manager())
        .arg("--user")
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn why_not(needs: Needs, place: &Path) -> Vec<String> {
    if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
        return vec!["this session has no XDG_RUNTIME_DIR".to_string()];
    }
    if !unit(&["show-environment"]) {
        return vec!["no service manager of this user answers".to_string()];
    }
    // Asked once for the test program.
    static SANDBOX: OnceLock<Option<String>> = OnceLock::new();
    lacking(needs, place, &|| {
        SANDBOX.get_or_init(|| no_sandbox(&seen_under)).clone()
    })
}

/// What a manager that answers does not give the law.
fn lacking(needs: Needs, place: &Path, no_sandbox: &dyn Fn() -> Option<String>) -> Vec<String> {
    let mut why = Vec::new();
    if needs == Needs::Sandbox {
        why.extend(no_sandbox());
    }
    if HIDDEN.iter().any(|m| place.starts_with(m)) {
        why.push("the units' sandbox hides TMPDIR, set it elsewhere".to_string());
    }
    why
}

/// Why the manager cannot build the sandbox, or none when it can. `seen`
/// gives what a unit under one setting sees of the homes, or how it ended.
fn no_sandbox(seen: &dyn Fn(&str) -> Result<String, String>) -> Option<String> {
    let cannot = |what: String| Some(format!("this user's service manager {what}"));
    match seen("ProtectHome=tmpfs") {
        Ok(homes) if homes.trim().is_empty() => {}
        Ok(_) => return cannot("hides no home under ProtectHome=tmpfs".to_string()),
        Err(end) => return cannot(format!("starts no unit with ProtectHome=tmpfs: {end}")),
    }
    match seen("PrivateDevices=yes") {
        Ok(_) => None,
        Err(end) => cannot(format!("starts no unit with PrivateDevices=yes: {end}")),
    }
}

/// The manager's own directory under /run/user is there wherever a manager
/// is, so a sandbox that hides nothing is seen on a host with no other home.
fn seen_under(setting: &str) -> Result<String, String> {
    let done = Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", "--wait", "--pipe", "-p"])
        .args([setting, "sh", "-c"])
        .arg("ls -d /home/* /root/* /run/user/* 2>/dev/null; exit 0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("systemd-run: {e}"))?;
    if done.status.success() {
        Ok(String::from_utf8_lossy(&done.stdout).into_owned())
    } else {
        Err(ended(&done.status.to_string(), &done.stderr))
    }
}

/// How a unit ended, with the last words of systemd-run: a manager that is
/// busy reads differently from one that cannot build the sandbox.
fn ended(status: &str, err: &[u8]) -> String {
    let err = String::from_utf8_lossy(err);
    match err.lines().map(str::trim).rfind(|l| !l.is_empty()) {
        Some(last) => format!("{status}: {last}"),
        None => status.to_string(),
    }
}

#[test]
fn a_manager_that_hides_no_home_or_starts_no_private_devices_builds_no_sandbox() {
    let host = |homes: &'static str, devices: Result<&'static str, &'static str>| {
        no_sandbox(&move |setting| match setting {
            "ProtectHome=tmpfs" => Ok(homes.to_string()),
            _ => devices.map(str::to_string).map_err(str::to_string),
        })
    };
    assert_eq!(host("", Ok("/run/user/1\n")), None);
    let why = host("/run/user/1\n", Ok("")).expect("a home in sight");
    assert!(why.contains("ProtectHome"), "{why}");
    let why = host("", Err("exit status: 218")).expect("a unit that never started");
    assert!(
        why.contains("PrivateDevices") && why.contains("218"),
        "{why}"
    );
}

#[test]
fn only_a_law_that_starts_the_service_needs_the_sandbox() {
    let none = || Some("no sandbox".to_string());
    let place = Path::new("/srv/place");
    assert!(lacking(Needs::Manager, place, &none).is_empty());
    assert_eq!(lacking(Needs::Sandbox, place, &none), ["no sandbox"]);
    assert_eq!(lacking(Needs::Manager, Path::new("/tmp/x"), &none).len(), 1);
}

#[test]
fn the_last_words_of_systemd_run_are_in_the_reason() {
    assert_eq!(ended("exit status: 218", b"\n"), "exit status: 218");
    assert_eq!(
        ended("exit status: 1", b"first\nthe manager is busy\n\n"),
        "exit status: 1: the manager is busy"
    );
}

/// The setting as the environment gives it, read by a law that cannot run on
/// any host: its place is under /tmp.
#[test]
fn the_setting_decides_whether_a_law_that_cannot_run_fails() {
    let passes = |value: Option<&str>| {
        let mut law = Command::new(std::env::current_exe().expect("this test program"));
        law.args([
            "--exact",
            "gate_real_laws::with_no_program_installed_nothing_listens",
        ])
        .env("TMPDIR", "/tmp")
        .env_remove(REQUIRED);
        if let Some(value) = value {
            law.env(REQUIRED, value);
        }
        let done = law.output().expect("the law ends");
        let said = String::from_utf8_lossy(&done.stderr).into_owned()
            + &String::from_utf8_lossy(&done.stdout);
        assert!(
            said.contains("SKIPPED with_no")
                || said.contains("with_no_program_installed_nothing_listens cannot run here"),
            "{said}"
        );
        done.status.success()
    };
    assert!(passes(None) && passes(Some("0")));
    assert!(!passes(Some("1")) && !passes(Some("")));
}

#[test]
fn a_law_that_cannot_run_is_named_with_its_reason() {
    assert_eq!(
        not_run("a_law", "the reason", false),
        "SKIPPED a_law: the reason"
    );
}

#[test]
#[should_panic(expected = "a_law cannot run here, and TEHAS_USER_UNITS_REQUIRED asks it to: why")]
fn a_law_that_must_run_fails_where_it_cannot() {
    not_run("a_law", "why", true);
}
