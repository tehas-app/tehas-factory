//! The laws of the child host as its program puts it up (DS4 3.2): the
//! guards of root and of the environment, the arguments, the folders
//! that match the `--for` list exactly with one socket each, the child
//! that answers its own peer as the contract says, the ask that is not
//! the peer's refused before a byte of it is read, and the end that
//! comes with the caller.
//!
//! The fence's own laws, of the file opened after ready and of the
//! thread born under it, are in `confine`; the ready line's words are
//! owned there too.

use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tehas_adapter_api::site::AdapterSite;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, RepoName};

use super::*;

/// The uid this process runs as: the child's own in every law here.
fn own() -> u32 {
    rustix::process::geteuid().as_raw()
}

fn repo(text: &str) -> RepoName {
    RepoName::new(text).expect("a repository name")
}

static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A short temporary directory of a law, 700, removed when it lets go.
fn temp() -> PathBuf {
    let root = if std::env::temp_dir().as_os_str().len() + 40 < 107 {
        std::env::temp_dir()
    } else {
        PathBuf::from("/tmp")
    };
    let dir = root.join(format!(
        "ch-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("a directory");
    dir
}

/// Every path under `dir`, itself excluded.
fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let entries = fs::read_dir(dir).expect("the child's directory reads");
    for entry in entries.flatten() {
        out.push(entry.path());
        if entry.path().is_dir() {
            out.extend(walk(&entry.path()));
        }
    }
    out.sort();
    out
}

/// The guards the child applies before anything else, as pure rules:
/// root may not start it, and no setting of the service's names may
/// stand in its environment: the child takes its words from its
/// arguments alone (DS4 3.2).
#[test]
fn a_child_reads_no_setting_of_the_environment() {
    assert!(refusal(0, false).is_some(), "root is refused as a starter");
    assert!(
        refusal(own(), true).is_some(),
        "a TEHAS_ADAPTER_* name stops the child"
    );
    assert!(refusal(own(), false).is_none(), "the plain child goes on");
}

/// The child's arguments: the one socket, console or mcp, and one or
/// more `--for`. Any other word, socket or repository is refused before
/// a directory is made.
#[test]
fn the_child_reads_its_arguments() {
    let (socket, projects) =
        parse_child(&["--socket", "console", "--for", "a/b", "--for", "c/d"]).expect("words");
    assert_eq!(socket, Socket::Console);
    assert_eq!(projects, vec![repo("a/b"), repo("c/d")]);
    assert!(parse_child(&["--socket", "mcp", "--for", "a/b"]).is_ok());
    assert!(
        parse_child(&["--socket", "dispatch", "--for", "a/b"]).is_err(),
        "a child binds no dispatcher's socket"
    );
    assert!(
        parse_child(&["--socket", "mcp"]).is_err(),
        "no --for is no child"
    );
    assert!(
        parse_child(&["--for", "a/b"]).is_err(),
        "no --socket is no child"
    );
    assert!(parse_child(&["--socket", "console", "--for", "no name"]).is_err());
    assert!(parse_child(&["--socket", "console", "--for", "a/b", "--other"]).is_err());
}

/// The folders match the `--for` list exactly, one folder each: every
/// repository its owner and name as two steps, and nothing else stands
/// in the child's directory; the one socket named, and no other, is
/// bound in each folder, 0600.
#[test]
fn the_folders_match_the_for_list_exactly() {
    let dir = temp();
    let projects = vec![
        repo("tehas-app/tehas-industry"),
        repo("tehas-app/tehas-factory"),
    ];
    let bound = bind_folders(&dir, &projects, Socket::Mcp).expect("the child binds");
    assert_eq!(bound.len(), 2);
    assert_eq!(
        bound[0].folder,
        dir.join("tehas-app").join("tehas-industry"),
        "the folder is the repository's own"
    );
    let mut entries = walk(&dir);
    entries.sort();
    assert_eq!(
        entries,
        vec![
            dir.join("tehas-app"),
            dir.join("tehas-app").join("tehas-factory"),
            dir.join("tehas-app").join("tehas-factory").join("mcp.sock"),
            dir.join("tehas-app").join("tehas-industry"),
            dir.join("tehas-app")
                .join("tehas-industry")
                .join("mcp.sock"),
        ]
    );
    let mode = fs::metadata(dir.join("tehas-app/tehas-industry/mcp.sock"))
        .expect("the socket")
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "the child's socket is its account's alone");
    drop(bound);
    let _ = fs::remove_dir_all(&dir);
}

/// The child starts and answers as the contract says: its own account
/// is the peer, the served side opens on the folder's socket, and the
/// site's preflight realm question comes back over it.
#[test]
fn the_child_answers_its_peer_as_the_contract_says() {
    let dir = temp();
    let cfg = config::child(
        &config::ChildArgs {
            socket: Socket::Console,
            projects: vec![repo("a/b")],
            dir: dir.clone(),
        },
        own(),
    )
    .expect("the child stands");
    let bound = bind_folders(&dir, &[repo("a/b")], Socket::Console).expect("the child binds");
    let world = World::new();
    let site = Arc::new(FakeSite::new(&world));
    let make: Arc<Make> = Arc::new(move |_desk: &Desk| site.clone() as Arc<dyn p::Site>);
    let mint = Arc::new(host::CycleMint::new(None, None));
    let _threads = child_threads(&cfg, bound, make, mint);
    let served = AdapterSite::connect(&dir.join("a").join("b"), Socket::Console, Ok(None))
        .expect("the child answers its own account as the contract says");
    assert!(
        !p::Site::realms(&served).is_empty(),
        "the realm question came back"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// An ask that is not the peer's is refused before a byte of it is
/// read: a child whose own is another account closes the connection on
/// sight, and the caller's read of its answers EOF, no frame.
#[test]
fn an_ask_that_is_not_the_peers_is_refused() {
    let dir = temp();
    let mut cfg = config::child(
        &config::ChildArgs {
            socket: Socket::Console,
            projects: vec![repo("a/b")],
            dir: dir.clone(),
        },
        own(),
    )
    .expect("the child stands");
    // The child's own is another account: whatever this caller's uid
    // is, it is not the child's own.
    cfg.peer = peer::Peer::Own { uid: own() + 1 };
    let bound = bind_folders(&dir, &[repo("a/b")], Socket::Console).expect("the child binds");
    let world = World::new();
    let site = Arc::new(FakeSite::new(&world));
    let make: Arc<Make> = Arc::new(move |_desk: &Desk| site.clone() as Arc<dyn p::Site>);
    let mint = Arc::new(host::CycleMint::new(None, None));
    let _threads = child_threads(&cfg, bound, make, mint);
    let mut stream = UnixStream::connect(dir.join("a").join("b").join("console.sock"))
        .expect("the socket is there");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a wait bound");
    let mut byte = [0u8; 1];
    let read = stream.read(&mut byte).expect("the read answers");
    assert_eq!(read, 0, "the child closed the connection unread");
    let _ = fs::remove_dir_all(&dir);
}

/// The child ends when its caller does: the caller's end of the pipe
/// closing is an end, and the child's own bound is the other.
#[test]
fn the_child_ends_when_its_caller_does() {
    let started = Instant::now();
    assert_eq!(
        wait_over(|| {}, CHILD_LIMIT),
        Over::Caller,
        "the caller's end closing ends the child at once"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(
        wait_over(
            || std::thread::sleep(Duration::from_secs(600)),
            Duration::from_millis(30)
        ),
        Over::Bound,
        "the child also ends after its own bound, whatever the caller does"
    );
}
