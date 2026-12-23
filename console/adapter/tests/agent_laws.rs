//! The agent's socket on the host: it stands in the folder of the
//! agent's own alone, where the unit named the uid; the folder and the
//! file are the host's, made to a fixed shape; and the socket holds at
//! most its share of the host's places, so no single account spends the
//! whole host on it.

use std::fs;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tehas_adapter::config::Agent;
use tehas_adapter::host::{self, MAX_AGENT};
use tehas_adapter::peer::Peer;
use tehas_adapter_api::site::AdapterSite;
use tehas_adapter_api::sockets::{self, Serve, Socket};
use tehas_ports as p;
use tehas_ports::fake::{FakeSite, World};

pub mod common;
use common::{own_uid, temp, test_config};

/// The host closed this end without an answer: nothing was read, and a
/// caller reads the close as a host that is not there, never as an answer.
fn closed(mut stream: &UnixStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a read timeout");
    let mut byte = [0u8; 1];
    let got = stream.read(&mut byte);
    assert!(
        matches!(got, Ok(0)),
        "the host closed the connection unread: {got:?}"
    );
}

/// A connection the host admitted and is answering: it closes nothing,
/// so a read times out rather than reads the close.
fn open(stream: &mut UnixStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .expect("a read timeout");
    let mut byte = [0u8; 1];
    assert!(
        stream.read(&mut byte).is_err(),
        "an admitted connection stays open"
    );
}

/// A served host with this process standing for the agent: the sockets
/// of `sock`, and the agent's socket in `agent_dir` if it is `Some`.
fn serve(sock: &Path, agent_dir: Option<std::path::PathBuf>) -> Vec<std::thread::JoinHandle<()>> {
    serve_group(sock, agent_dir, None)
}

/// As [`serve`], with the instance's group of the id `group`, if given,
/// in place of the socket folder's own.
fn serve_group(
    sock: &Path,
    agent_dir: Option<std::path::PathBuf>,
    group: Option<u32>,
) -> Vec<std::thread::JoinHandle<()>> {
    let world = World::same_item();
    let fake = Arc::new(FakeSite::new(&world));
    let mut cfg = test_config("0a1b2c3d", sock, sock.join("absent.wasm"));
    cfg.agent = agent_dir.map(|dir| Agent {
        uid: own_uid(),
        dir,
    });
    if let (Some(gid), Peer::Login { group_gid, .. }) = (group, &mut cfg.peer) {
        *group_gid = gid;
    }
    let make = {
        let fake = fake.clone();
        move |_: &_| fake.clone() as Arc<dyn p::Site>
    };
    host::bind_and_serve_with(&cfg, make).expect("the sockets bind")
}

/// Where the unit named the uid, the socket stands in the folder of the
/// agent's own and nowhere else: the folder made 0711, others may pass
/// and list nothing, the file made 0606, its group and mode set before
/// it is reachable, and no stage left behind. Nothing named, nothing
/// stands: no folder, no file, in the socket folder or outside it.
#[test]
fn the_agents_socket_stands_in_the_folder_of_its_own_alone() {
    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let agent = run.join("agent");
    let _threads = serve(&sock, Some(agent.clone()));
    let folder = std::fs::symlink_metadata(&agent).expect("the folder of its own");
    assert!(folder.file_type().is_dir(), "a folder, not a link");
    assert_eq!(
        folder.mode() & 0o7777,
        0o711,
        "others may pass, list nothing"
    );
    let file = std::fs::symlink_metadata(agent.join(sockets::AGENT_NAME)).expect("the file");
    assert_eq!(
        file.mode() & 0o7777,
        0o606,
        "reachable, admitted by the host alone"
    );
    assert!(!agent.join(".b").exists(), "no stage is left");
    assert!(
        !sock.join(sockets::AGENT_NAME).exists(),
        "the agent's socket stands in no other folder"
    );
    // The named uid is the peer of this socket: the connection stands.
    let mut stream = UnixStream::connect(agent.join(sockets::AGENT_NAME)).expect("the connect");
    open(&mut stream);

    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let _threads = serve(&sock, None);
    assert!(
        !run.join("agent").exists() && !sock.join(sockets::AGENT_NAME).exists(),
        "no unit named an agent: no folder and no file stand"
    );
}

/// The folder is the host's: a link is not followed, a directory its
/// group or others may write to is refused, and a live host's file is
/// refused whole; only a stale one, whose process is gone, is unlinked.
#[test]
fn the_agent_folder_is_the_hosts_own_or_nothing_stands() {
    let run = temp();
    let other = run.join("plain");
    fs::create_dir(&other).expect("a plain folder");
    let link = run.join("link");
    std::os::unix::fs::symlink(&other, &link).expect("a link");
    let why = sockets::bind_agent(&link).expect_err("a link is not followed");
    assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied, "{why}");

    let written = run.join("written");
    fs::DirBuilder::new()
        .mode(0o755)
        .create(&written)
        .expect("a folder");
    fs::set_permissions(&written, std::fs::Permissions::from_mode(0o775)).expect("group-writable");
    let why = sockets::bind_agent(&written).expect_err("a written folder is refused");
    assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied, "{why}");

    let own = run.join("own");
    let first = sockets::bind_agent(&own).expect("the host binds");
    let again = sockets::bind_agent(&own).expect_err("a live host answers the file before us");
    assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists, "{again}");
    drop(first);
    // The gone host's file stands where it was: stale, its process is
    // no more, and the next host unlinks it rather than obeying it.
    let stale = sockets::bind_agent(&own).expect("a stale file is unlinked, not obeyed");
    assert!(
        std::fs::symlink_metadata(own.join(sockets::AGENT_NAME))
            .expect("the file stands")
            .file_type()
            .is_socket(),
        "the host bound its own file"
    );
    drop(stale);
}

/// The agent holds at most [`MAX_AGENT`] of the host's places at once:
/// its next connection is closed unread while its places are full, the
/// other sockets keep theirs, and a freed place lets the next agent
/// caller through.
#[test]
fn the_agent_holds_three_of_the_hosts_places_at_most() {
    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let agent = run.join("agent");
    let _threads = serve(&sock, Some(agent.clone()));
    let path = agent.join(sockets::AGENT_NAME);
    let mut held = Vec::new();
    for _ in 0..MAX_AGENT {
        let stream = UnixStream::connect(&path).expect("the agent connects");
        held.push(stream);
        // The accept loop registers a connection before the next connect
        // arrives: the delay is the loop's own work, generously timed.
        std::thread::sleep(Duration::from_millis(50));
    }
    let extra = UnixStream::connect(&path).expect("the file admits the connect");
    closed(&extra);
    // The other sockets keep their places: the host is not full, only
    // the agent is.
    let mut console =
        UnixStream::connect(sock.join(sockets::Socket::Console.name())).expect("a caller connects");
    open(&mut console);
    // Freeing a place lets the next agent caller through.
    drop(held);
    std::thread::sleep(Duration::from_millis(200));
    let mut next = UnixStream::connect(&path).expect("the agent connects again");
    open(&mut next);
}

/// A cycle that starts during a status poll: the dispatcher, the MCP
/// server, the plugins' gate and the cycle each hold a connection, the
/// cycle's agent holds its own three, and the poll holds its own read.
/// The read of the epics the poll starts beside it is still served, not
/// closed unread (tehas-app/tehas-factory#5719).
#[test]
fn a_status_poll_is_served_while_a_cycle_starts_beside_the_long_lived_callers() {
    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let agent = run.join("agent");
    let _threads = serve(&sock, Some(agent.clone()));
    let mut paths: Vec<std::path::PathBuf> = [
        Socket::Dispatch,
        Socket::Mcp,
        Socket::PluginGate,
        Socket::Cycle,
        Socket::Console,
    ]
    .iter()
    .map(|s| sock.join(s.name()))
    .collect();
    paths.extend((0..MAX_AGENT).map(|_| agent.join(sockets::AGENT_NAME)));
    let mut held = Vec::new();
    for path in &paths {
        let mut stream = UnixStream::connect(path).expect("a caller connects");
        open(&mut stream);
        held.push(stream);
    }
    let mut epics =
        UnixStream::connect(sock.join(Socket::Console.name())).expect("the poll's child connects");
    open(&mut epics);
}

/// The agent's uid may equal the login user's, as it does here: the host
/// starts, a caller of that uid that does not hold the instance's group
/// gets no answer on any of the five sockets, and the agent's answers it.
/// The same caller with the group is answered on the five as ever.
#[test]
fn an_agent_of_the_login_users_uid_is_kept_off_the_five_sockets_by_its_group() {
    let own_gid = rustix::process::getegid().as_raw();
    for (group, holds) in [(own_gid, true), (own_gid.wrapping_add(1), false)] {
        let run = temp();
        let sock = run.join("sock");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&sock)
            .expect("the socket folder");
        let agent = run.join("agent");
        let _threads = serve_group(&sock, Some(agent.clone()), Some(group));
        // Root is a peer of every socket, whatever its group.
        let holds = holds || own_uid() == 0;
        for name in sockets::NAMES {
            let socket = Socket::parse(name).expect("one of the five");
            let site = AdapterSite::connect(&sock, socket, Ok(None));
            assert_eq!(site.is_ok(), holds, "{name}");
        }
        AdapterSite::connect(&agent, Serve::Agent, Ok(None)).expect("the agent's socket answers");
    }
}
