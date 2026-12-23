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
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const REQUIRED: &str = "TEHAS_USER_UNITS_REQUIRED";

/// What `ProtectHome=` empties, and `PrivateTmp=` replaces: a law whose
/// place stood there would test the hiding, not the units.
const HIDDEN: [&str; 5] = ["/tmp", "/var/tmp", "/home", "/root", "/run/user"];

/// Whether `law` can stand the operator's units with its files at `place`.
/// When it cannot, the reason is said, or fails the law where it must run.
pub(crate) fn can_run(law: &str, place: &Path) -> bool {
    let why = why_not(place);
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

fn why_not(place: &Path) -> Vec<String> {
    if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
        return vec!["this session has no XDG_RUNTIME_DIR".to_string()];
    }
    if !crate::unit(&["show-environment"]) {
        return vec!["no service manager of this user answers".to_string()];
    }
    // Asked once for the test program.
    static SANDBOX: OnceLock<Option<String>> = OnceLock::new();
    let mut why: Vec<String> = SANDBOX
        .get_or_init(|| no_sandbox(&seen_under))
        .iter()
        .cloned()
        .collect();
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
        Err(done.status.to_string())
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
