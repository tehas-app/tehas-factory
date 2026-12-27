use std::io::Write;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tehas_adapter_api::sockets::{Port, Serve, Socket};
use tehas_adapter_api::typed::encode;
use tehas_core::testdir::TestDir;
use tehas_ports::{self as p, At, Secret, Token};

use super::*;
use crate::edge::{Edge, Held};
use crate::lend::{Lender, Source, Who};
use crate::wire::{self, Ask};

/// A folder of a test that holds it: removed when it drops.
struct Short {
    path: PathBuf,
    _keep: TestDir,
}

impl std::ops::Deref for Short {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for Short {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// A short folder of the test's own, 0700, not under `$TMPDIR`: a socket
/// in it fits the 107 bytes a socket binds at whatever `$TMPDIR` is.
fn short_dir() -> Short {
    let keep = TestDir::short();
    std::fs::set_permissions(&keep, std::fs::Permissions::from_mode(0o700)).expect("0700");
    Short {
        path: keep.to_path_buf(),
        _keep: keep,
    }
}

/// A folder `forge` in a short one, 0700, as the sandbox makes it.
fn forge_dir() -> Short {
    let Short { path, _keep } = short_dir();
    let path = path.join("forge");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .expect("made");
    Short { path, _keep }
}

fn mode(p: &Path) -> u32 {
    std::fs::symlink_metadata(p).expect("there").mode() & 0o777
}

#[test]
fn the_socket_is_0600_in_a_0700_folder_and_answers() {
    let dir = forge_dir();
    let listener = bind(&dir).expect("binds");
    let path = dir.join(SOCKET);
    assert!(std::fs::symlink_metadata(&path)
        .unwrap()
        .file_type()
        .is_socket());
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(&dir), 0o700);
    // The stage is gone, and was never in the folder.
    assert!(std::fs::symlink_metadata(dir.parent().unwrap().join(".fs")).is_err());
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names, [SOCKET]);
    // The owner is this process's user: the container runs as the same.
    assert_eq!(
        std::fs::metadata(&path).unwrap().uid(),
        std::fs::metadata(&dir).unwrap().uid()
    );
    UnixStream::connect(&path).expect("connects");
    drop(listener);
}

#[test]
fn a_stale_socket_is_replaced() {
    let dir = forge_dir();
    drop(UnixListener::bind(dir.join(SOCKET)).expect("a socket left behind"));
    let _listener = bind(&dir).expect("binds over a stale socket");
    UnixStream::connect(dir.join(SOCKET)).expect("connects to the new one");
}

#[test]
fn a_live_socket_is_refused() {
    let dir = forge_dir();
    let live = UnixListener::bind(dir.join(SOCKET)).expect("a live one");
    let why = bind(&dir).expect_err("refused");
    assert_eq!(why.kind(), ErrorKind::AddrInUse);
    assert!(
        why.to_string().contains("a live supervisor answers"),
        "{why}"
    );
    drop(live);
}

#[test]
fn a_link_or_a_file_at_the_socket_is_refused_and_left_alone() {
    let dir = forge_dir();
    let target = dir.parent().unwrap().join("target");
    std::fs::write(&target, "kept\n").unwrap();
    std::os::unix::fs::symlink(&target, dir.join(SOCKET)).unwrap();
    let why = bind(&dir).expect_err("a link is refused");
    assert!(why.to_string().contains("is not a socket"), "{why}");
    assert!(std::fs::symlink_metadata(dir.join(SOCKET))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "kept\n");

    let dir = forge_dir();
    std::fs::write(dir.join(SOCKET), "a file\n").unwrap();
    let why = bind(&dir).expect_err("a file is refused");
    assert!(why.to_string().contains("is not a socket"), "{why}");
    assert_eq!(
        std::fs::read_to_string(dir.join(SOCKET)).unwrap(),
        "a file\n"
    );
}

#[test]
fn a_folder_that_is_a_link_or_reached_by_others_is_refused() {
    let real = forge_dir();
    let link = real.parent().unwrap().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let why = bind(&link).expect_err("a link is not followed");
    assert!(why.to_string().contains("is not a folder"), "{why}");
    assert!(std::fs::symlink_metadata(real.join(SOCKET)).is_err());

    for wide in [0o770, 0o707, 0o750, 0o705] {
        let dir = forge_dir();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(wide)).unwrap();
        let why = bind(&dir).expect_err("refused");
        assert!(
            why.to_string().contains("by its group or by others"),
            "{wide:o}: {why}"
        );
        assert!(std::fs::symlink_metadata(dir.join(SOCKET)).is_err());
    }
}

#[test]
fn a_folder_another_user_owns_is_refused() {
    assert_eq!(judge(0o700, 1000, 1000), Ok(()));
    assert_eq!(judge(0o700, 0, 1000), Err("is not owned by this user"));
    assert_eq!(judge(0o700, 1001, 1000), Err("is not owned by this user"));
    assert_eq!(
        judge(0o720, 1000, 1000),
        Err("may be reached by its group or by others")
    );
    assert_eq!(
        judge(0o701, 1000, 1000),
        Err("may be reached by its group or by others")
    );
}

/// A folder in a short one whose forge.sock is `len` bytes long.
fn dir_of_len(len: usize) -> Short {
    let Short { path: base, _keep } = short_dir();
    let fixed = base.as_os_str().len() + 1 + 1 + SOCKET.len();
    assert!(
        fixed < len,
        "the test's folder {} is too long for the bound",
        base.display()
    );
    let dir = base.join("x".repeat(len - fixed));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("made");
    assert_eq!(dir.join(SOCKET).as_os_str().len(), len);
    Short { path: dir, _keep }
}

#[test]
fn a_socket_path_of_107_bytes_binds_and_one_of_108_is_refused_by_its_line() {
    assert_eq!(PATH_MAX, 107);
    let fits = dir_of_len(107);
    bind(&fits).expect("107 bytes bind");
    let over = dir_of_len(108);
    let why = bind(&over).expect_err("108 bytes are refused");
    assert_eq!(why.kind(), ErrorKind::InvalidInput);
    assert_eq!(
        why.to_string(),
        format!(
            "the path of forge.sock, {}, is 108 bytes, past the 107 a socket binds at",
            over.join(SOCKET).display()
        )
    );
    assert_eq!(path_in(&over).unwrap_err(), why.to_string());
    assert!(std::fs::read_dir(&over).unwrap().next().is_none());
}

/// A lender whose secrets count up.
struct Keys(AtomicU64);

impl Lender for Keys {
    fn token(&self, _from: Source) -> Option<Token> {
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        Some(Token::new(
            Secret::new(format!("lent-{n}")),
            At::new(at + 900),
        ))
    }
}

/// A host on cycle.sock that takes each connection and never answers.
struct Silent {
    dir: Short,
    held: Arc<Mutex<Vec<UnixStream>>>,
}

impl Silent {
    fn start() -> Silent {
        let dir = short_dir();
        let listener = UnixListener::bind(dir.join(Socket::Cycle.name())).expect("binds");
        let held: Arc<Mutex<Vec<UnixStream>>> = Arc::default();
        let kept = held.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                kept.lock().unwrap().push(stream);
            }
        });
        Silent { dir, held }
    }

    fn asked(&self) -> usize {
        self.held.lock().unwrap().len()
    }

    /// Every connection closed: a call in flight ends.
    fn close(&self) {
        for s in self.held.lock().unwrap().drain(..) {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
}

#[test]
fn the_end_unlinks_the_socket_and_returns_within_its_wait_while_a_call_is_in_flight() {
    let host = Silent::start();
    let held = Arc::new(Held::default());
    let edge = Edge {
        sock_dir: host.dir.to_path_buf(),
        socket: Serve::Caller(Socket::Cycle),
        who: Who::Cycle,
        lender: Arc::new(Keys(AtomicU64::new(0))),
        caller: p::Caller::new("forge"),
        bot: None,
        bound: Duration::from_secs(30),
        held: held.clone(),
        rules: None,
        merges: None,
        pin: Ok(None),
        own: Arc::default(),
        read_only: false,
    };
    let dir = forge_dir();
    let listener = bind(&dir).expect("binds");
    let path = dir.join(SOCKET);
    let running = serve(listener, edge, path.clone());
    let mut client = UnixStream::connect(&path).expect("connects");
    let ask = Ask {
        port: Port::Blueprints,
        method: "blueprint".to_string(),
        args: encode(&(
            p::BlueprintNo::new(7).expect("no zero"),
            p::Depth::Cut { notes: 0 },
        ))
        .expect("encodes"),
    };
    client.write_all(&wire::encode(&ask)).expect("written");
    let until = Instant::now() + Duration::from_secs(10);
    while host.asked() == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(host.asked(), 1, "the call went upstream");
    assert_eq!(held.now(), 1);
    let started = Instant::now();
    assert!(running.end(Instant::now() + Duration::from_secs(1)));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    assert!(std::fs::symlink_metadata(&path).is_err(), "unlinked");
    assert!(UnixStream::connect(&path).is_err());
    // The call in flight holds its place until it ends, then gives it back.
    host.close();
    let until = Instant::now() + Duration::from_secs(10);
    while held.now() != 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(held.now(), 0);
}
