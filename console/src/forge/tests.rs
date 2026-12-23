use super::*;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;

use tehas_core::testdir::TestDir;
use tehas_ports::{At, Secret};

/// A row's lender of the tests: its secret names it.
struct Kept(&'static str);

impl site::Lender for Kept {
    fn lend(&self) -> Option<Token> {
        let until = At::new(tehas_core::time::now() + 900);
        Some(Token::new(Secret::new(self.0.to_string()), until))
    }
}

fn kept() -> SessionLender {
    SessionLender {
        session: Arc::new(Kept("session")),
        names: None,
    }
}

fn secret(t: Option<Token>) -> Option<String> {
    t.map(|t| t.secret.expose().to_string())
}

/// The lend's row for every call, and nothing of the App's, a
/// cycle's or a person's.
#[test]
fn a_sessions_lender_lends_the_lends_row_alone() {
    let l = kept();
    assert_eq!(secret(l.token(Source::Turn)).as_deref(), Some("session"));
    for from in [Source::App, Source::Lender, Source::Person] {
        assert_eq!(secret(l.token(from)), None, "{from:?}");
    }
    assert!(l.resolved().is_empty());
}

/// From this host's settings: a turn's and a session's calls carry the
/// lend's token, and where the installation does not grant its permissions
/// the session's own row.
#[test]
fn a_sessions_supervisor_asks_the_lends_row() {
    for (lend, want) in [("echo lend", Some("lend")), ("exit 4", Some("session"))]
        .into_iter()
        .chain([("exit 1", None)])
    {
        let d = TestDir::short();
        for (row, token) in [(Row::Session, "session"), (Row::Lend, "lend")] {
            let dir = tehas_core::home::Home::new(d.path()).token_dir(row.kept_dir());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("token"), format!("{token}\n")).unwrap();
            let until = tehas_core::time::now() + 3600;
            std::fs::write(dir.join("token.expires"), format!("{until}\n")).unwrap();
        }
        let console = d.join("console");
        let body = format!(
            "#!/bin/sh\ncase \"$*\" in *--lend) {lend} ;; *--session) echo session ;; *) exit 9 ;; esac\n"
        );
        tehas_core::testing::write_exe(&console, body).unwrap();
        let lookup = |name: &str| match name {
            "TEHAS_CONSOLE_CMD" => Some(console.to_string_lossy().into_owned()),
            "TEHAS_HOME" => Some(d.path().to_string_lossy().into_owned()),
            _ => None,
        };
        let l = lender("tehas dev", &lookup);
        assert_eq!(secret(l.token(Source::Turn)).as_deref(), want, "{lend}");
        assert_eq!(secret(l.token(Source::App)), None, "{lend}");
    }
}

/// A short folder of the test's own, with the container's state in it
/// and its forge folder made 0700, as the sandbox makes it.
fn state() -> (TestDir, PathBuf) {
    let d = TestDir::short();
    let state = d.join("s");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(state.join(forge::DIR))
        .unwrap();
    (d, state)
}

fn entries(dir: &Path) -> usize {
    std::fs::read_dir(dir).unwrap().count()
}

/// The lookup of a host whose adapter host's sockets are in `dir`.
fn host_at(dir: &Path) -> impl Fn(&str) -> Option<String> {
    let dir = dir.to_string_lossy().into_owned();
    move |name: &str| (name == tehas_core::features::ADAPTER_SOCK_VAR).then(|| dir.clone())
}

/// With an upstream named nothing is bound: forge.sock is served on the
/// direct path alone, the adapter host named or not.
#[test]
fn with_an_upstream_named_no_socket_is_bound() {
    let (d, state) = state();
    let host = host_at(d.path());
    let lookup = |name: &str| match name {
        "TEHAS_ADAPTER_UPSTREAM" => Some("https://up.example".to_string()),
        _ => host(name),
    };
    let got = start("tehas dev", &state, d.path(), &lookup, kept);
    assert!(got.is_none());
    assert_eq!(entries(&state.join(forge::DIR)), 0);
}

/// No adapter host the console finds, or a drop-in that names it and
/// cannot be read: nothing is bound, and the container runs without it.
#[test]
fn with_no_adapter_host_no_socket_is_bound() {
    let (d, state) = state();
    assert!(start("tehas plan", &state, d.path(), &|_| None, kept).is_none());
    let home = d.join("h");
    let drop_in = home.join(".config/systemd/user/tehas-dispatch.service.d/tehas-adapter.conf");
    std::fs::create_dir_all(&drop_in).unwrap();
    let home = home.to_string_lossy().into_owned();
    let lookup = move |name: &str| (name == "HOME").then(|| home.clone());
    assert!(start("tehas plan", &state, d.path(), &lookup, kept).is_none());
    assert_eq!(entries(&state.join(forge::DIR)), 0);
}

/// A socket path past a socket's bound is refused, and nothing is bound.
#[test]
fn a_path_past_the_bound_binds_no_socket() {
    let (d, _) = state();
    let long = d.join("x".repeat(120));
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(long.join(forge::DIR))
        .unwrap();
    let got = start("tehas plan", &long, d.path(), &host_at(d.path()), kept);
    assert!(got.is_none());
    assert_eq!(entries(&long.join(forge::DIR)), 0);
}

fn mode(p: &Path) -> u32 {
    std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777
}

/// Served, the socket stands 0600 in its 0700 folder; dropped, as on any
/// return of its command, and as a panic unwinds it, it is ended and the
/// socket is gone.
#[test]
fn a_supervisor_dropped_on_any_way_out_is_ended_and_its_socket_gone() {
    let (d, state) = state();
    let sock = state.join(forge::DIR).join("forge.sock");
    let serving = start("tehas dev", &state, d.path(), &host_at(d.path()), kept);
    assert!(serving.is_some());
    assert_eq!(mode(&sock), 0o600);
    assert_eq!(mode(sock.parent().unwrap()), 0o700);
    assert!(UnixStream::connect(&sock).is_ok());
    drop(serving);
    assert!(
        std::fs::symlink_metadata(&sock).is_err(),
        "the socket is gone"
    );

    let unwound = std::panic::catch_unwind(|| {
        let _serving = start("tehas dev", &state, d.path(), &host_at(d.path()), kept);
        assert!(UnixStream::connect(&sock).is_ok());
        panic!("a way out mid command");
    });
    assert!(unwound.is_err());
    assert!(
        std::fs::symlink_metadata(&sock).is_err(),
        "the socket is gone"
    );
}

/// No source of the two commands, nor this module, sets or names the
/// cycles' mark or the dispatcher's: the edge names the cycles' socket
/// itself, and the console's own calls keep their place.
#[test]
fn the_console_sets_no_mark_for_its_supervisors() {
    for (name, text) in [
        ("forge.rs", include_str!("../forge.rs")),
        ("dev.rs", include_str!("../dev.rs")),
        ("plan/start.rs", include_str!("../plan/start.rs")),
        ("plan/turn.rs", include_str!("../plan/turn.rs")),
    ] {
        for word in [
            "CYCLE_MARK",
            "DISPATCH_MARK",
            "TEHAS_CYCLE_MARK",
            "TEHAS_DISPATCH_MARK",
        ] {
            assert!(!text.contains(word), "{name} names {word}");
        }
    }
}
