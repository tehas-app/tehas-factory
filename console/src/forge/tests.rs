use super::*;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;

use tehas_adapter_api::frame::{Body, Item};
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::testdir::TestDir;
use tehas_forge_supervise::wire::{self, Ask};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, Actor, At, Scope, Secret};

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

/// The session's own row for every call, and nothing of the App's, a
/// cycle's or a person's.
#[test]
fn a_sessions_lender_lends_the_sessions_row_alone() {
    let l = kept();
    assert_eq!(secret(l.token(Source::Turn)).as_deref(), Some("session"));
    for from in [Source::App, Source::Lender, Source::Person] {
        assert_eq!(secret(l.token(from)), None, "{from:?}");
    }
    assert!(l.resolved().is_empty());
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

/// The stand-in of the container's client: frames of `wire::encode`.
struct Client(UnixStream);

impl Client {
    fn connect(path: &Path) -> Client {
        let stream = UnixStream::connect(path).expect("forge.sock answers");
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .expect("a timeout");
        Client(stream)
    }

    fn ask(&mut self, port: Port, method: &str, args: Item) -> Body {
        let ask = Ask {
            port,
            method: method.to_string(),
            args,
        };
        self.0.write_all(&wire::encode(&ask)).expect("written");
        loop {
            let mut head = [0u8; 4];
            self.0.read_exact(&mut head).expect("a reply");
            let mut bytes = vec![0u8; u32::from_be_bytes(head) as usize];
            self.0.read_exact(&mut bytes).expect("a whole reply");
            let (body, _) = Body::read(&bytes, 0, 0).expect("a body");
            if !body.has("chunk") {
                return body;
            }
        }
    }

    fn comment(&mut self, n: u64) -> Result<(), String> {
        let no = p::ChangeNo::new(n).expect("no zero");
        let args = encode(&(no, "Done.", Vec::<p::Marker>::new())).expect("encodes");
        let end = self.ask(Port::CodeHostWrites, "comment-change", args);
        match end.get("ok") {
            Some(item) => {
                let got: p::Got<p::Posted<p::CommentId>> =
                    decode(&item).map_err(|e| format!("{e:?}"))?;
                got.map(|_| ()).map_err(|o| format!("{o:?}"))
            }
            None => Err(end.text("outcome").unwrap_or("none").to_string()),
        }
    }
}

/// The world of the tests: a change #8 a session may comment on.
fn world() -> World {
    World::new().named("acme/widget").change(8, "feat", |c| c)
}

/// A home whose state store answers `id` as the project's on record.
fn on_record(home: &Path, id: &str) {
    let store = home.join("libexec/store");
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(
        &store,
        format!(
            "#!/bin/sh\necho '{{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":\"{id}\"}}'\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A session's write rides the cycles' socket as `Ours(Session)` and is
/// held to the project's id on record under the home: the id the site
/// holds is written on, another is refused unread with nothing written.
#[test]
fn a_sessions_write_rides_as_the_session_and_is_held_to_the_project_pin() {
    let w = world();
    let site = Arc::new(tehas_ports::fake::Faulty::new(FakeSite::new(&w)));
    let served = Served::temp(site.clone() as Arc<dyn p::Site>).expect("served");
    let (d, state) = state();
    let sock = state.join(forge::DIR).join("forge.sock");
    let home = d.join("home");
    on_record(&home, w.project_id().as_str());
    let serving = start("tehas dev", &state, &home, &host_at(served.dir()), kept);
    assert!(serving.is_some());
    Client::connect(&sock).comment(8).expect("written");
    drop(serving);
    let asked = site.asked();
    let by_forge: Vec<_> = asked
        .iter()
        .filter(|c| c.caller.as_str() == "forge")
        .collect();
    assert!(by_forge.iter().any(|c| c.write.is_some()), "{asked:?}");
    for call in &by_forge {
        assert_eq!(call.by, Actor::Ours(Scope::Session), "{call:?}");
    }
    let written = w.wrote().len();
    assert!(written >= 1);

    on_record(&home, "elsewhere");
    let _serving = start("tehas dev", &state, &home, &host_at(served.dir()), kept);
    assert_eq!(Client::connect(&sock).comment(8), Err("unread".to_string()));
    assert_eq!(w.wrote().len(), written, "nothing more was written");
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
