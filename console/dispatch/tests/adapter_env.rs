//! The poll's start over an environment that holds bytes that are no
//! text: the settings reader takes what it can read and skips the rest,
//! and a socket directory set to such bytes stops the poll at the
//! preflight with exit 78 and the named reason. It never runs direct and
//! never panics (hard rule 2).

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

/// A temporary directory with a short name.
fn temp(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "denv-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        name
    ));
    std::fs::create_dir_all(&dir).expect("the directory is made");
    dir
}

/// Run the poll over an environment of its own: the instance's settings
/// all set, so the start reaches the preflight, and the pairs the case
/// adds, read whole whatever their bytes.
fn poll(home: &Path, extra: &[(&str, OsString)]) -> (i32, String) {
    let other = temp("home-other");
    let instance = temp("instance");
    let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-dispatch"));
    c.arg("poll")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &other)
        .env("TEHAS_HOME", home)
        .env("TEHAS_INSTANCE_DIR", &instance)
        .env("TEHAS_MAX_CYCLES", "1")
        .env("TEHAS_REPO", "acme/widget")
        .env("TEHAS_ALLOWED_LABELERS", "alice")
        .env("PI_ENSEMBLE_SUBAGENT_MODEL", "some-model")
        .env("PI_ENSEMBLE_SUBAGENT_PROVIDER", "some-provider")
        .env("TEHAS_BRANCH", "main")
        .envs(extra.iter().map(|(k, v)| (*k, v)));
    let out = c.output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&other);
    let _ = std::fs::remove_dir_all(&instance);
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    (out.status.code().unwrap_or(-1), err)
}

/// The home of an install from a release: the adapter host's program in
/// its libexec, so the adapter branch is the one the start settles.
fn installed() -> PathBuf {
    let home = temp("home");
    std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
    std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
    home
}

/// A socket directory set to bytes that are no text is a set value: the
/// start takes the adapter branch, the operator's check names the
/// variable and its unreadable bytes, and the poll stops with 78. A
/// second variable of the environment holds such bytes too, where the
/// settings reader alone meets them: it skips what it cannot carry, the
/// settings it needs are set, and no read of the environment panics.
#[test]
fn a_socket_directory_of_unreadable_bytes_stops_the_poll_at_78_and_no_panic() {
    let home = installed();
    let (rc, err) = poll(
        &home,
        &[
            (
                "TEHAS_ADAPTER_SOCK_DIR",
                OsString::from(OsStr::from_bytes(b"/run/\xff")),
            ),
            (
                "TEHAS_ODD_NO_TEXT",
                OsString::from(OsStr::from_bytes(b"\xff")),
            ),
        ],
    );
    // 78 with the reason. A panic of the start would exit 101, and no
    // panic word may show in the stop's own words.
    assert_eq!(rc, 78, "exit and stderr:\n{err}");
    assert!(
        err.contains("TEHAS_ADAPTER_SOCK_DIR is not readable as text"),
        "the stop names the variable and its bytes:\n{err}"
    );
    assert!(!err.contains("panicked"), "no panic in the start:\n{err}");
    let _ = std::fs::remove_dir_all(&home);
}

/// A socket directory the poll may not enter, as when the login user's
/// programs started before it joined the instance's group, is a host that
/// does not answer: the poll stops at the preflight with 78 and names the
/// socket. It never reads GitHub directly instead.
#[test]
fn a_socket_directory_the_poll_cannot_open_stops_it_at_78() {
    use std::os::unix::fs::PermissionsExt;
    let home = installed();
    let sock = temp("sock");
    std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o000))
        .expect("the mode is set");
    // Root enters any directory: there the stop is the same, for no socket.
    let denied = std::fs::read_dir(&sock).is_err();
    let (rc, err) = poll(
        &home,
        &[("TEHAS_ADAPTER_SOCK_DIR", sock.clone().into_os_string())],
    );
    std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o700))
        .expect("the mode is set back");
    let _ = std::fs::remove_dir_all(&sock);
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(rc, 78, "exit and stderr:\n{err}");
    assert!(
        err.contains("the adapter host does not answer"),
        "the stop names the host it could not reach:\n{err}"
    );
    assert!(
        !denied || err.contains("ermission denied"),
        "the stop says the directory was refused:\n{err}"
    );
}
