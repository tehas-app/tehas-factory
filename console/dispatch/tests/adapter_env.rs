//! The poll's start over an environment that holds bytes that are no
//! text: the settings reader takes what it can read and skips the rest,
//! and a socket directory set to such bytes stops the poll at the
//! preflight with exit 78 and the named reason. It never runs direct and
//! never panics (hard rule 2). With the upstream named the poll is on the
//! upstream path, and every form of a host that does not answer stops it
//! there the same way: at 78, with words naming the reason, no gh asked
//! and nothing written anywhere, never a fallback to the direct path
//! (#4441). The one pass `poll --once` shares the stop, and a second
//! word with it is a misuse the command refuses with 64.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

/// The name the stamp reads its upstream by, and a name that resolves at
/// once with no network: the pass stops on the local socket either way.
const UPSTREAM: &str = "TEHAS_ADAPTER_UPSTREAM";
const UPSTREAM_URL: &str = "https://127.0.0.1";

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

/// Run the program with `argv` over an environment of its own: the
/// instance's settings all set, so the start reaches the preflight, and
/// the pairs the case adds, read whole whatever their bytes. The PATH
/// holds the harness's counting stub of the direct path's runner tool,
/// named by its one owner: a poll that stops before any write, or is
/// refused as misuse, never asks it, and the third answer names what it
/// was asked.
fn poll_with(home: &Path, argv: &[&str], extra: &[(&str, OsString)]) -> (i32, String, String) {
    let other = temp("home-other");
    let instance = temp("instance");
    let bin = temp("bin");
    let counter = bin.join("asked");
    tehas_core::testing::stub_gh(
        &bin,
        format!(
            "#!/bin/sh\necho \"$0 $@\" >> {}\nexit 0\n",
            counter.display()
        ),
    )
    .expect("the counting stub is put");
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var_os("PATH")
            .unwrap_or_default()
            .to_string_lossy()
    );
    let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-dispatch"));
    c.args(argv)
        .env_clear()
        .env("PATH", path)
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
    let _ = std::fs::remove_dir_all(&bin);
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    let gh = std::fs::read_to_string(&counter).unwrap_or_default();
    (out.status.code().unwrap_or(-1), err, gh)
}

/// One poll of the plain form over such an environment.
fn poll(home: &Path, extra: &[(&str, OsString)]) -> (i32, String, String) {
    poll_with(home, &["poll"], extra)
}

/// What the poll's start leaves under a home that holds an installed
/// adapter host: nothing. The preflight's stop runs before the pass, so
/// no directory of the poll (state, logs, live) is made and no file is
/// written: a path here besides the installed program fails the law on
/// any write.
fn written_under(home: &Path) -> Vec<PathBuf> {
    let kept = [
        home.to_path_buf(),
        home.join("libexec"),
        home.join("libexec").join("tehas-adapter"),
    ];
    let mut found = Vec::new();
    let mut stack = vec![home.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)
            .expect("the home can be read")
            .flatten()
        {
            let path = entry.path();
            if kept.contains(&path) {
                continue;
            }
            found.push(path.clone());
            if path.is_dir() {
                stack.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The pairs of the upstream path: the upstream named, and the socket
/// directory the case gives.
fn upstream(sock_dir: OsString) -> Vec<(&'static str, OsString)> {
    vec![
        (UPSTREAM, OsString::from(UPSTREAM_URL)),
        ("TEHAS_ADAPTER_SOCK_DIR", sock_dir),
    ]
}

/// A directory holding a `dispatch.sock` that takes connections, reads
/// nothing and answers nothing: a host that is bound and silent.
fn silent_host() -> PathBuf {
    let dir = temp("silent");
    let listener = UnixListener::bind(dir.join("dispatch.sock")).expect("the socket binds");
    std::thread::spawn(move || {
        let mut kept: Vec<UnixStream> = Vec::new();
        for taken in listener.incoming().flatten() {
            // The connection is kept open and given nothing: the caller's
            // own quiet limit ends the ask, as on a host that is up and
            // silent.
            kept.push(taken);
        }
    });
    dir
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
    let (rc, err, gh) = poll(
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
    // The stop is before any write: the direct path's gh was never asked,
    // and the home holds nothing the start wrote.
    assert_eq!(gh, "", "the stop fell back to the direct path: {gh}");
    assert!(
        written_under(&home).is_empty(),
        "the stop wrote under the home: {:?}",
        written_under(&home)
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// A socket directory the poll may not enter, as when the login user's
/// programs started before it joined the instance's group, is a host that
/// does not answer: the poll stops at the preflight with 78 and names the
/// socket. It never reads GitHub directly instead.
#[test]
fn a_socket_directory_the_poll_cannot_open_stops_it_at_78() {
    let home = installed();
    let sock = temp("sock");
    std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o000))
        .expect("the mode is set");
    // Root enters any directory: there the stop is the same, for no socket.
    let denied = std::fs::read_dir(&sock).is_err();
    let (rc, err, gh) = poll(
        &home,
        &[("TEHAS_ADAPTER_SOCK_DIR", sock.clone().into_os_string())],
    );
    std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o700))
        .expect("the mode is set back");
    let _ = std::fs::remove_dir_all(&sock);
    assert_eq!(rc, 78, "exit and stderr:\n{err}");
    assert!(
        err.contains("the adapter host does not answer"),
        "the stop names the host it could not reach:\n{err}"
    );
    assert!(
        !denied || err.contains("ermission denied"),
        "the stop says the directory was refused:\n{err}"
    );
    assert_eq!(gh, "", "the stop fell back to the direct path: {gh}");
    assert!(
        written_under(&home).is_empty(),
        "the stop wrote under the home: {:?}",
        written_under(&home)
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// The upstream path's stop at the poll's start (#4441): with the
/// upstream named, a socket directory that is set but empty, one of
/// unreadable bytes, one with no socket bound, and a bound-but-silent
/// host each stop the poll at 78 with words naming the reason. The pass
/// never falls back to the direct path: the counting gh is never asked,
/// and nothing is written anywhere under the home.
#[test]
fn a_named_upstream_that_does_not_answer_stops_the_poll_at_78() {
    let odd = OsString::from(OsStr::from_bytes(b"/run/\xff"));
    let empty_dir = temp("empty");
    let silent = silent_host();
    for (what, dir, want) in [
        ("set but empty", OsString::from(""), "is set but empty"),
        ("unreadable bytes", odd, "is not readable as text"),
        (
            "no socket bound",
            empty_dir.clone().into_os_string(),
            "the adapter host does not answer",
        ),
        (
            "bound but silent",
            silent.clone().into_os_string(),
            "refused the realm question",
        ),
    ] {
        let home = installed();
        let (rc, err, gh) = poll(&home, &upstream(dir));
        assert_eq!(rc, 78, "{what}: exit and stderr:\n{err}");
        assert!(
            err.contains("the adapter is not reachable"),
            "{what}: the stop names the adapter:\n{err}"
        );
        assert!(
            err.contains(want),
            "{what}: the stop names its reason ({want}):\n{err}"
        );
        assert_eq!(
            gh, "",
            "{what}: the stop fell back to the direct path: {gh}"
        );
        assert!(
            written_under(&home).is_empty(),
            "{what}: the stop wrote under the home: {:?}",
            written_under(&home)
        );
        let _ = std::fs::remove_dir_all(&home);
    }
    let _ = std::fs::remove_dir_all(&empty_dir);
    let _ = std::fs::remove_dir_all(&silent);
}

/// The one pass under its name takes the same stop on the same path:
/// `poll --once` runs the single pass and the host's silence stops it at
/// 78 before anything is written, with the plain poll's own words.
#[test]
fn the_named_one_pass_stops_on_a_named_upstream_that_does_not_answer() {
    let home = installed();
    let empty_dir = temp("empty");
    let (rc, err, gh) = poll_with(
        &home,
        &["poll", "--once"],
        &upstream(empty_dir.clone().into_os_string()),
    );
    assert_eq!(rc, 78, "exit and stderr:\n{err}");
    assert!(
        err.contains("the adapter host does not answer"),
        "the stop names the host it could not reach:\n{err}"
    );
    assert!(
        err.contains("dispatch.sock"),
        "the stop names the socket:\n{err}"
    );
    assert_eq!(gh, "", "the stop fell back to the direct path: {gh}");
    assert!(
        written_under(&home).is_empty(),
        "the stop wrote under the home: {:?}",
        written_under(&home)
    );
    let _ = std::fs::remove_dir_all(&empty_dir);
    let _ = std::fs::remove_dir_all(&home);
}

/// The one pass is one word: `--once` never combines with the dry run, no
/// word outside the table polls, and each refusal ends 64 with the usage,
/// having asked nothing and written nothing.
#[test]
fn the_one_pass_refuses_a_second_word_and_polls_nothing() {
    let home = installed();
    for argv in [
        &["poll", "--once", "--dry-run"][..],
        &["poll", "--dry-run", "--once"],
        &["--once"],
        &["poll", "--nope"],
    ] {
        let (rc, err, gh) = poll_with(&home, argv, &[]);
        assert_eq!(rc, 64, "{argv:?}: exit and stderr:\n{err}");
        assert!(
            err.contains("unknown invocation"),
            "{argv:?}: the refusal names the invocation:\n{err}"
        );
        assert_eq!(gh, "", "{argv:?}: a refused word polled: {gh}");
        assert!(
            written_under(&home).is_empty(),
            "{argv:?}: a refused word wrote under the home: {:?}",
            written_under(&home)
        );
    }
    let _ = std::fs::remove_dir_all(&home);
}
