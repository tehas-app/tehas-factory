//! The child host as the program itself starts (design DS4 3.2): the
//! guards that stop it before anything is made, and the held path where
//! no component of the release stands beside it. The unit's own laws of
//! the folders, the peer and the answer are in `src/child_tests.rs`,
//! the fence's in `src/confine.rs`, and the starter's in the api's
//! `tests/child_laws.rs`.

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use tehas_ports::Credentials as _;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod own_memory;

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

/// The status of a child does not hang on its reason being written: its
/// caller reads the status, and here nothing can be written to stderr.
#[test]
fn a_child_whose_reason_nobody_can_take_keeps_its_status() {
    let base = std::env::temp_dir().join(format!(
        "cbl-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&base).expect("a base");
    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("the device that takes nothing");
    let ended = Command::new(env!("CARGO_BIN_EXE_tehas-adapter"))
        .env_clear()
        .args(["--child", "--socket", "console", "--for", "a/b"])
        .env("PATH", std::env::var_os("PATH").expect("a path"))
        .env("TMPDIR", &base)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(full)
        .status()
        .expect("the program runs");
    let _ = fs::remove_dir_all(&base);
    assert_eq!(ended.code(), Some(78), "the status of a child that is held");
}

/// The lender of the law's credential client: the child's desk lends
/// nothing, the caller signs.
struct NoKeys;

impl tehas_adapter_api::site::Lender for NoKeys {
    fn lend(&self) -> Option<tehas_ports::Token> {
        None
    }
}

/// The whole tree of the staged release goes beside the copied program:
/// the component at its root and the table and the operations in the
/// dist, as the release carries them and as the unit installs them.
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("the target stands");
    for entry in fs::read_dir(from).expect("the staged release reads") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("the file copies");
        }
    }
}

/// The staged release beside a copied program, with the base the law takes
/// away: every staged law rides it.
fn staged_program() -> (PathBuf, PathBuf) {
    let stage = std::env::var("TEHAS_PINWORLD_DIR")
        .expect("the staged release folder: this law runs beside the rig laws");
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("ccl-{}-{}", std::process::id(), n));
    let bin = base.join("bin");
    fs::create_dir_all(&bin).expect("a base");
    let program = bin.join("tehas-adapter");
    tehas_core::testing::copy_exe(env!("CARGO_BIN_EXE_tehas-adapter"), &program)
        .expect("the program copies");
    copy_tree(Path::new(&stage), &bin.join("adapter"));
    (program, base)
}

/// The child of the staged program, started for `repo`, with its base.
fn staged_child(repo: &tehas_ports::RepoName) -> (tehas_adapter_api::child::Child, PathBuf) {
    let (program, base) = staged_program();
    let socket = tehas_adapter_api::sockets::Socket::Console;
    let child = tehas_adapter_api::child::Child::start(
        &program,
        socket,
        repo,
        None,
        tehas_core::read_folder::sum_of,
    )
    .expect("the staged child says ready");
    (child, base)
}

/// The child's desk asked by the law's own frame over the child's socket:
/// a client that lends no token and names no address must be answered the
/// Unavailable with sent no, which is the child's own desk letting nothing out.
fn desk_let_nothing_out(child: &tehas_adapter_api::child::Child) -> bool {
    let mut creds = tehas_adapter_api::credential::AdapterCredentials::new(
        &child.dir().join(child.folder()),
        tehas_adapter_api::sockets::Socket::Console,
        Arc::new(NoKeys),
        None,
    );
    matches!(
        creds.is_group(&tehas_ports::Login::new("acme")),
        Err(tehas_ports::Outcome::Unavailable {
            sent: tehas_ports::Sent::No,
            ..
        })
    )
}

/// The real program answers the credential port: with a staged release
/// standing (the rig laws' step, tehas-app/tehas-factory#5533), the
/// program is exec'd as a child beside its own component, and the frame
/// that asks the port closes with an answer of the child's own desk:
/// the component read the site and gave its verdict, where a host that
/// holds no answer there ends with its unread instead. The
/// frame rides the api's own client over the child's socket. Without
/// the staged release no component stands beside the program and the
/// child cannot rise, so the law stands ignored and says its word: it
/// runs with `TEHAS_PINWORLD_DIR` naming the staged release, as the rig
/// laws of scripts/pinworld-laws.sh do. The answer it takes is the
/// Unavailable with sent no: the law's client lends no token and names
/// no address, so the child's host lets nothing out and says so, which
/// is an answer of the child's own desk. A child with no desk at all
/// would answer Forbidden instead, and the laws of the host hold that
/// end where it belongs.
#[test]
#[ignore] // needs TEHAS_PINWORLD_DIR naming the staged release, as the rig laws do
fn a_staged_child_answers_the_credential_port_from_its_own_desk() {
    let repo = tehas_ports::RepoName::new("acme/widget").expect("a repository name");
    let (child, base) = staged_child(&repo);
    assert!(desk_let_nothing_out(&child), "the desk must answer its own");
    let dir = child.dir().to_path_buf();
    drop(child);
    assert!(!dir.exists(), "a child that ended well left {dir:?}");
    let _ = fs::remove_dir_all(&base);
}

/// The staged program started as a child, once it said ready: the process,
/// the folder it named, and the base the law takes away.
fn ready_child() -> (std::process::Child, PathBuf, PathBuf) {
    let (program, base) = staged_program();
    let home = base.join("home");
    fs::create_dir(&home).expect("a home");
    let mut child = Command::new(program)
        .env_clear()
        .env("TMPDIR", &home)
        .args(["--child", "--socket", "console", "--for", "acme/widget"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program runs");
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().expect("its stdout"))
        .read_line(&mut line)
        .expect("the ready line reads");
    let dir = line.split_whitespace().nth(1).expect("the ready line");
    (child, PathBuf::from(dir), base)
}

/// The status and the stderr of a staged child whose caller lets go of it
/// after `meanwhile` was done to its folder.
fn ended_after(meanwhile: impl FnOnce(&Path)) -> (Option<i32>, String) {
    let (child, dir, base) = ready_child();
    meanwhile(&dir);
    // Waiting closes the pipe the child serves until.
    let out = child.wait_with_output().expect("the child ends");
    let _ = fs::set_permissions(base.join("home"), fs::Permissions::from_mode(0o700));
    let _ = fs::remove_dir_all(&base);
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

/// The program on the pinned component keeps none of the compiler's memory
/// once it is ready: about 14 MB of its own are left, and 75 MB when nothing
/// is given back (tehas-app/tehas-factory#5897). The bound leaves room for a
/// newer plugin. The service opens its component by the same call. Rides
/// `TEHAS_PINWORLD_DIR` as its sisters.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
#[ignore] // needs TEHAS_PINWORLD_DIR naming the staged release, as the rig laws do
fn a_staged_child_keeps_no_memory_of_the_compiler() {
    let (child, _, base) = ready_child();
    let own = own_memory::mb(child.id());
    child.wait_with_output().expect("the child ends");
    let _ = fs::remove_dir_all(&base);
    assert!(own < 40, "the ready child holds {own} MB of its own");
}

/// A child that cannot take its own folder away ends without success and
/// says one line that names it, so its starter tries once more. A folder
/// that is gone already is no failure. Rides `TEHAS_PINWORLD_DIR` as its
/// sisters.
#[test]
#[ignore] // needs TEHAS_PINWORLD_DIR naming the staged release, as the rig laws do
fn a_staged_child_whose_folder_stays_ends_without_success() {
    let mut name = String::new();
    let (code, err) = ended_after(|dir| {
        name = dir.display().to_string();
        let home = dir.parent().expect("the folder's home");
        fs::set_permissions(home, fs::Permissions::from_mode(0o500)).expect("the home closes");
    });
    assert_eq!(code, Some(78), "{err}");
    assert!(err.lines().count() == 1 && err.contains(&name), "{err}");
    let gone = ended_after(|dir| fs::remove_dir_all(dir).expect("the folder goes"));
    assert_eq!(gone, (Some(0), String::new()));
}

/// A staged child of the longest names GitHub allows says ready at all, at
/// one hashed step, and its desk answers over it: the longest names served
/// whole where the readable two steps could never bind
/// (tehas-app/tehas-factory#5615). Rides `TEHAS_PINWORLD_DIR` as its sister.
#[test]
#[ignore] // needs TEHAS_PINWORLD_DIR naming the staged release, as the rig laws do
fn a_staged_child_serves_the_longest_names_whole() {
    let repo = tehas_ports::RepoName::new(format!("{}/{}a", "o".repeat(39), "n".repeat(99)))
        .expect("a name as GitHub allows");
    let (child, base) = staged_child(&repo);
    assert_eq!(
        child.folder().components().count(),
        1,
        "one hashed step serves it"
    );
    assert!(
        desk_let_nothing_out(&child),
        "the desk answers over the hashed step"
    );
    drop(child);
    let _ = fs::remove_dir_all(&base);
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
