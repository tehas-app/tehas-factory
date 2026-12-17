//! The child host as the program itself starts (design DS4 3.2): the
//! guards that stop it before anything is made, and the held path where
//! no component of the release stands beside it. The unit's own laws of
//! the folders, the peer and the answer are in `src/child_tests.rs`,
//! the fence's in `src/confine.rs`, and the starter's in the api's
//! `tests/child_laws.rs`.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

/// What one run of the program told: its status, its stdout and its
/// stderr, with the base directory it was given for its own.
struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
    base: PathBuf,
}

/// Run the program as a child over the given words and environment:
/// the environment is the law's own, emptied first, so the child sees
/// only what the law gives it.
fn run_child(args: &[&str], env: &[(&str, &str)]) -> Ran {
    let base = std::env::temp_dir().join(format!(
        "cbl-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&base).expect("a base");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tehas-adapter"));
    cmd.env_clear()
        .arg("--child")
        .args(args)
        .env("PATH", std::env::var_os("PATH").expect("a path"))
        .env("TMPDIR", &base)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in env {
        cmd.env(name, value);
    }
    let out = cmd.output().expect("the program runs");
    Ran {
        code: out.status.code(),
        out: String::from_utf8_lossy(&out.stdout).to_string(),
        err: String::from_utf8_lossy(&out.stderr).to_string(),
        base,
    }
}

/// A child whose environment holds a setting of the service's names is
/// refused with 64 before it makes anything: the child takes its words
/// from its arguments alone (DS4 3.2).
#[test]
fn a_child_with_a_service_setting_in_its_environment_stops_64() {
    for name in [
        "TEHAS_ADAPTER_SOCK_DIR",
        "TEHAS_ADAPTER_LOGIN_UID",
        "TEHAS_ADAPTER_COMPONENT",
    ] {
        let ran = run_child(
            &["--socket", "console", "--for", "a/b"],
            &[(name, "/somewhere")],
        );
        assert_eq!(ran.code, Some(64), "{name}: {}", ran.err);
        assert!(ran.err.contains(name), "{name}: {}", ran.err);
        assert!(
            ran.out.is_empty(),
            "{name}: the child printed {:#?}",
            ran.out
        );
        let left: Vec<_> = fs::read_dir(&ran.base)
            .expect("the base reads")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("ta."))
            .collect();
        assert!(left.is_empty(), "{name}: the child left {left:?}");
        let _ = fs::remove_dir_all(&ran.base);
    }
}

/// A child with no component of the release beside it never says ready
/// and stops with 78 and the reason (DS4 3.2): the ready line is the
/// caller's door, and a held child opens none. Its directory goes with
/// it, so a child that cannot stand leaves nothing under the base.
#[test]
fn a_child_of_no_component_says_nothing_and_stops_78() {
    let ran = run_child(&["--socket", "console", "--for", "a/b"], &[]);
    assert_eq!(ran.code, Some(78), "{}", ran.err);
    assert!(ran.out.is_empty(), "no ready line: {:#?}", ran.out);
    assert!(!ran.err.is_empty(), "the child told its reason");
    let left: Vec<_> = fs::read_dir(&ran.base)
        .expect("the base reads")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("ta."))
        .collect();
    assert!(left.is_empty(), "the held child left {left:?}");
    let _ = fs::remove_dir_all(&ran.base);
}

/// An argument the child knows is refused with 64, as the service's
/// own argument rule, before any directory is made.
#[test]
fn a_child_with_unknowable_words_stops_64() {
    for args in [
        vec!["--for", "a/b"],
        vec!["--socket", "console"],
        vec!["--socket", "dispatch", "--for", "a/b"],
        vec!["--socket", "console", "--for", "not/a/repo//name"],
        vec!["--socket", "console", "--for", "a/b", "--else"],
    ] {
        let ran = run_child(&args, &[]);
        assert_eq!(ran.code, Some(64), "{args:?}: {}", ran.err);
        assert!(ran.out.is_empty(), "{args:?}");
        let _ = fs::remove_dir_all(&ran.base);
    }
}
