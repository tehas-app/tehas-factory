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

use tehas_adapter_api::credential::AdapterCredentials;
use tehas_adapter_api::site::AdapterSite;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, Credentials, RepoName};

use super::*;

/// The child's desk for the laws that ask nothing of the credential
/// port: the answer the child gave before it held a desk of its own,
/// so these laws keep their ends.
struct NoDesk;

impl CredentialHost for NoDesk {
    fn credential(
        &self,
        _socket: Socket,
        _method: tehas_adapter_api::credential::Method,
        _args: &tehas_adapter_api::credential::Args,
        _for_project: Option<&str>,
        _at: Option<p::At>,
        _desk: &Desk,
    ) -> Result<tehas_adapter_api::frame::Item, p::Outcome> {
        Err(p::Outcome::Forbidden)
    }
}

/// The child's desk for the law that asks the port: it answers the
/// owner question as the child's own desk answers it, so the law holds
/// the routing of the frame to the desk and not the desk's own road to
/// the code host, which the staged law and the host's own laws hold.
struct AskingDesk;

impl CredentialHost for AskingDesk {
    fn credential(
        &self,
        _socket: Socket,
        method: tehas_adapter_api::credential::Method,
        _args: &tehas_adapter_api::credential::Args,
        _for_project: Option<&str>,
        _at: Option<p::At>,
        _desk: &Desk,
    ) -> Result<tehas_adapter_api::frame::Item, p::Outcome> {
        match method {
            tehas_adapter_api::credential::Method::IsGroup => {
                Ok(tehas_adapter_api::frame::Item::Bool(true))
            }
            _ => Err(p::Outcome::Forbidden),
        }
    }
}

/// The lender of the credential laws: the child's desk lends nothing,
/// the caller signs.
struct NoKeys;

impl tehas_adapter_api::site::Lender for NoKeys {
    fn lend(&self) -> Option<p::Token> {
        None
    }
}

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
    let servers = Arc::new(ChildServers {
        mint: Arc::new(host::CycleMint::new(None, None)),
        cred: Arc::new(NoDesk),
    });
    let _threads = child_threads(&cfg, bound, make, servers, &mpsc::channel().0);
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
    let servers = Arc::new(ChildServers {
        mint: Arc::new(host::CycleMint::new(None, None)),
        cred: Arc::new(NoDesk),
    });
    let _threads = child_threads(&cfg, bound, make, servers, &mpsc::channel().0);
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

/// The child answers the credential port from a desk of its own: the
/// frame that asks the port is closed with an answer of the desk, never
/// with the refusal a host with no desk gives (DS4 3.2, tehas-app/
/// tehas-factory#5240). The frame rides the real child's accept path
/// and the api's own client; the desk answers the owner question as the
/// child's own desk answers it. A child whose host answers none of the
/// port ends the same frame with Forbidden, so the law proves the desk
/// and not the socket. The child's desk type over the real component is
/// the staged law's, where the real program answers the same question.
#[test]
fn the_child_answers_the_credential_port_from_its_own_desk() {
    let dir = temp();
    let projects = vec![repo("a/b")];
    let cfg = config::child(
        &config::ChildArgs {
            socket: Socket::Console,
            projects: projects.clone(),
            dir: dir.clone(),
        },
        own(),
    )
    .expect("the child stands");
    let cred: Arc<dyn CredentialHost> = Arc::new(AskingDesk);
    let bound = bind_folders(&dir, &projects, Socket::Console).expect("the child binds");
    let world = World::new();
    let site = Arc::new(FakeSite::new(&world));
    let plain_site = Arc::clone(&site);
    let make: Arc<Make> = Arc::new(move |_desk: &Desk| site.clone() as Arc<dyn p::Site>);
    let servers = Arc::new(ChildServers {
        mint: Arc::new(host::CycleMint::new(None, None)),
        cred,
    });
    let _threads = child_threads(&cfg, bound, make, servers, &mpsc::channel().0);
    let mut creds = AdapterCredentials::new(
        &dir.join("a").join("b"),
        Socket::Console,
        Arc::new(NoKeys),
        None,
    );
    let got = creds.is_group(&p::Login::new("acme"));
    assert_eq!(
        got,
        Ok(true),
        "the child closed the credential frame with its desk's answer"
    );
    // The folder of the first child is done with: the law clears it as
    // its siblings do, so no ch-N stands in the temporary directory
    // after the run (tehas-app/tehas-factory#5240).
    let _ = fs::remove_dir_all(&dir);
    // The same frame, at a child whose host answers none of the port:
    // the refusal is the socket's own end with no desk behind it, so
    // the law above is about the desk.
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
    let make: Arc<Make> = Arc::new(move |_desk: &Desk| plain_site.clone() as Arc<dyn p::Site>);
    let servers = Arc::new(ChildServers {
        mint: Arc::new(host::CycleMint::new(None, None)),
        cred: Arc::new(NoDesk),
    });
    let _threads = child_threads(&cfg, bound, make, servers, &mpsc::channel().0);
    let mut creds = AdapterCredentials::new(
        &dir.join("a").join("b"),
        Socket::Console,
        Arc::new(NoKeys),
        None,
    );
    let got = creds.is_group(&p::Login::new("acme"));
    assert!(
        matches!(got, Err(p::Outcome::Forbidden)),
        "a child with no answer to the port refuses the call: {got:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The child ends when its caller does: the caller's end of the pipe
/// closing is an end, and the child's own bound is the other.
#[test]
fn the_child_ends_when_its_caller_does() {
    let started = Instant::now();
    assert_eq!(
        wait_over(mpsc::channel(), || {}, CHILD_LIMIT),
        Over::Caller,
        "the caller's end closing ends the child at once"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(
        wait_over(
            mpsc::channel(),
            || std::thread::sleep(Duration::from_secs(600)),
            Duration::from_millis(30)
        ),
        Over::Bound,
        "the child also ends after its own bound, whatever the caller does"
    );
}

/// A listener of the child that cannot accept any more ends the child,
/// and its folder goes with it as at every other end. The caller is still
/// there, so the accept alone ends it.
#[test]
fn a_child_whose_accept_fails_for_good_takes_its_folder_away() {
    let dir = temp();
    let projects = vec![repo("a/b")];
    let cfg = config::child(
        &config::ChildArgs {
            socket: Socket::Console,
            projects: projects.clone(),
            dir: dir.clone(),
        },
        own(),
    )
    .expect("the child stands");
    let bound = bind_folders(&dir, &projects, Socket::Console).expect("the child binds");
    // With no connection waiting such a listener answers EAGAIN, which is
    // no error that passes.
    bound[0]
        .listener
        .set_nonblocking(true)
        .expect("the listener takes the setting");
    let ran = serve_out(&cfg, &dir, bound, long_list(), || {
        std::thread::sleep(Duration::from_secs(600))
    });
    assert!(
        matches!(&ran, Ok(Over::Accept(why)) if why.starts_with("console.sock accept: ")),
        "{ran:?}"
    );
    assert!(!dir.exists(), "the child left its folder");
    let (status, why) = ended(ran);
    assert_eq!(status, 1);
    assert!(why.is_some_and(|why| why.contains("accept")));
}

/// The other ends keep their statuses: 0 with the caller or the bound, 78
/// with a reason.
#[test]
fn a_child_ends_with_the_status_of_its_end() {
    assert_eq!(ended(Ok(Over::Caller)), (0, None));
    assert_eq!(ended(Ok(Over::Bound)), (0, None));
    let why = "the folder stays".to_string();
    assert_eq!(ended(Err(why.clone())), (78, Some(why)));
}

/// The child takes its folder away whole, and one that is gone already is
/// no failure: the name may be another child's by then. What will not go
/// is told by its name.
#[test]
fn a_folder_that_is_gone_is_taken_away_and_one_that_stays_is_told() {
    let dir = temp();
    bind_folders(&dir, &[repo("a/b")], Socket::Console).expect("the child binds");
    assert_eq!(take_away(&dir), Ok(()));
    assert!(!dir.exists(), "the folder went with all in it");
    assert_eq!(take_away(&dir), Ok(()), "not there is gone");
    let home = temp();
    let file = home.join("no-folder");
    fs::write(&file, b"").expect("a file stands");
    let why = take_away(&file).expect_err("a file is no folder to take away");
    assert!(why.contains(&file.display().to_string()), "{why}");
    let _ = fs::remove_dir_all(&home);
}

/// The marker that tells this binary, started again by the law below,
/// to be the fenced child of that law.
const RECORD_LAW: &str = "TEHAS_CHILD_RECORD_LAW";

/// The fenced child of the record law: the child's own path, from its
/// words to its end, with a serving of fakes in place of the runtime.
/// Under the fence it says each layer its kernel did not give, whether
/// a file outside its folders opened, and then its ready line; it
/// serves until the law closes its stdin.
fn fenced_record_child() -> i32 {
    // The law's own watchdog: it only ends a child that hangs, so the
    // law is never left waiting.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        tehas_core::outln!("watchdog");
        std::process::exit(11);
    });
    let outside = PathBuf::from(std::env::var("LAW_OUTSIDE").expect("the outside file"));
    let ran = child_path(
        &["--socket", "console", "--for", "a/b"],
        |_cfg, dir, fenced| {
            for layer in &fenced.missing {
                tehas_core::outln!("missing {layer}");
            }
            if fs::File::open(&outside).is_ok() {
                tehas_core::outln!("outside-opened");
            } else {
                tehas_core::outln!("outside-refused");
            }
            tehas_core::out::print(&confine::ready_line(dir, fenced));
            let site = Arc::new(FakeSite::new(&World::new()));
            let make: Arc<Make> = Arc::new(move |_desk: &Desk| site.clone() as Arc<dyn p::Site>);
            let servers = Arc::new(ChildServers {
                mint: Arc::new(host::CycleMint::new(None, None)),
                cred: Arc::new(NoDesk),
            });
            Ok((make, servers))
        },
    );
    match ran {
        Ok(Over::Caller) => 0,
        Ok(over) => {
            tehas_core::outln!("over {over:?}");
            4
        }
        Err(why) => {
            tehas_core::outln!("fault {why}");
            3
        }
    }
}

/// A fenced child writes its served calls to the record the live run
/// names: the record is held open before the fence, which lets nothing
/// open by path after it. The child runs its own path, its serving
/// alone a fake's. One code-host.recent-releases, as the status read
/// asks it, leaves one line of the six words the reader of the live run
/// reads, its requests the one call the fake's meter counted. A kernel
/// that sets no Landlock fence proves nothing of this: the law says it
/// is skipped there.
#[test]
fn a_fenced_child_writes_its_served_call_to_the_record() {
    use std::io::BufRead as _;
    const LAW: &str = "child_tests::a_fenced_child_writes_its_served_call_to_the_record";
    if std::env::var_os(RECORD_LAW).is_some() {
        std::process::exit(fenced_record_child());
    }
    let (base, outside) = (temp(), temp());
    let record = outside.join("calls.tsv");
    let asked = outside.join("asked");
    fs::write(&asked, "outside").expect("the outside file");
    let mut child = std::process::Command::new(std::env::current_exe().expect("the test binary"))
        .arg("--exact")
        .arg(LAW)
        .arg("--nocapture")
        .env(RECORD_LAW, "1")
        .env("TMPDIR", &base)
        .env_remove("XDG_RUNTIME_DIR")
        .env("LAW_OUTSIDE", &asked)
        .env(tehas_adapter_api::record::LIVE_CALLS, &record)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("the fenced child starts");
    let mut out = std::io::BufReader::new(child.stdout.take().expect("stdout"));
    let mut said = String::new();
    let dir = loop {
        let mut line = String::new();
        if out.read_line(&mut line).expect("the child's words") == 0 {
            panic!("the child ended before it was ready: {said}");
        }
        said.push_str(&line);
        if let Some(rest) = line.trim_end().strip_prefix("ready ") {
            break PathBuf::from(rest.trim_end_matches(" unconfined"));
        }
    };
    if said.contains("missing landlock") {
        drop(child.stdin.take());
        let _ = child.wait();
        for gone in [&base, &outside] {
            let _ = fs::remove_dir_all(gone);
        }
        eprintln!("SKIPPED {LAW}: the kernel sets no Landlock fence");
        return;
    }
    assert!(said.contains("outside-refused"), "the fence stands: {said}");
    assert!(dir.starts_with(&base), "{said}");
    let site = AdapterSite::connect(&dir.join("a").join("b"), Socket::Console, Ok(None))
        .expect("the fenced child answers");
    let mut code_host = p::Site::code_host(&site, &p::Actor::Anonymous, p::Caller::new("platform"))
        .expect("a code host handle");
    let first = std::num::NonZeroU32::new(100).expect("a hundred");
    assert!(
        code_host.recent_releases(first).is_ok(),
        "the read was served"
    );
    // A call's line is written after its end went out and before the
    // next call is read: this question waits for the read's line.
    let _ = p::Site::meter(&site);
    drop(code_host);
    drop(site);
    drop(child.stdin.take());
    let ended = child.wait().expect("the fenced child ends");
    let whole = fs::read_to_string(&record).unwrap_or_default();
    let left = dir.exists();
    for gone in [&base, &outside] {
        let _ = fs::remove_dir_all(gone);
    }
    assert!(ended.success(), "the fenced child said: {said}");
    assert!(!left, "the child took its folder away");
    let lines: Vec<Vec<&str>> = whole
        .lines()
        .map(|l| l.split('\t').collect())
        .filter(|w: &Vec<&str>| w.get(2) == Some(&"recent-releases"))
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "one line of the read: {whole:?}, the child said: {said}"
    );
    let words = &lines[0];
    assert_eq!(words.len(), 6, "{whole:?}");
    assert!(words[0].parse::<i64>().is_ok_and(|t| t > 0), "{whole:?}");
    assert_eq!(
        &words[1..5],
        ["code-host", "recent-releases", "console", "ok"]
    );
    assert!(
        words[5].parse::<u32>().is_ok_and(|n| n >= 1),
        "the meter counted the read: {whole:?}"
    );
}

/// The marker that tells this binary, started again by the law below, to
/// be the child of that law.
const LONG_LIST_LAW: &str = "TEHAS_CHILD_LONG_LIST_LAW";

/// The releases of the long list, and the bytes of the text of each: over
/// 3 MiB in all, and over one frame in the newest hundred.
const RELEASES: usize = 300;
const TEXT: usize = 11_000;

/// A site with the long list, and what a child or the service answers with
/// beside it.
fn long_list() -> Serving {
    let world = (0..RELEASES).fold(World::new(), |world, n| {
        let tag = format!("v1.{n}.0");
        world
            .release(&tag, &[])
            .release_notes(&tag, &"x".repeat(TEXT))
    });
    let site = Arc::new(FakeSite::new(&world));
    let make: Arc<Make> = Arc::new(move |_desk: &Desk| site.clone() as Arc<dyn p::Site>);
    let servers = Arc::new(ChildServers {
        mint: Arc::new(host::CycleMint::new(None, None)),
        cred: Arc::new(NoDesk),
    });
    (make, servers)
}

/// The bytes of the releases' texts, as `tehas update` asks for all of them
/// and as the status asks for the newest hundred.
fn texts_read(site: &AdapterSite) -> [p::Got<usize>; 2] {
    let by = p::Actor::Anonymous;
    let mut h = p::Site::code_host(site, &by, p::Caller::new("update")).expect("a handle");
    let bytes = |all: Vec<p::Release>| all.iter().map(|r| r.notes.len()).sum();
    let hundred = std::num::NonZeroU32::new(100).expect("a hundred");
    [
        h.releases(p::ALL_MAX).map(|all| bytes(all.into_items())),
        h.recent_releases(hundred).map(|took| bytes(took.items)),
    ]
}

/// A list of releases longer than one frame comes whole from a child host:
/// the program started by its caller's own starter, its path from its words
/// to its end, its fence and its socket, a fake's answers alone behind it.
/// The service's MCP socket cuts the same list, also for a caller that takes
/// it for a child's and names a child's longest answer.
#[test]
fn a_child_gives_a_long_list_whole_and_the_mcp_socket_of_the_service_cuts_it() {
    use tehas_adapter_api::sockets::Serve;
    const LAW: &str =
        "child_tests::a_child_gives_a_long_list_whole_and_the_mcp_socket_of_the_service_cuts_it";
    if std::env::var_os(LONG_LIST_LAW).is_some() {
        let words = ["--socket", "mcp", "--for", "a/b"];
        let ran = child_path(&words, |_cfg, dir, fenced| {
            let serving = long_list();
            tehas_core::out::print(&confine::ready_line(dir, fenced));
            Ok(serving)
        });
        std::process::exit(i32::from(ran != Ok(Over::Caller)));
    }
    let dir = temp();
    let program = dir.join("tehas-adapter");
    let own_binary = std::env::current_exe().expect("the test binary");
    // The harness of the binary says lines of its own before the child's.
    let script = format!(
        "#!/bin/sh\n{LONG_LIST_LAW}=1 '{}' --exact {LAW} --nocapture | grep --line-buffered -o 'ready /.*'\n",
        own_binary.display()
    );
    fs::write(&program, script).expect("the program stands");
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(&program, runs).expect("the program runs");
    let child = tehas_adapter_api::child::Child::start(
        &program,
        Socket::Mcp,
        &repo("a/b"),
        None,
        tehas_core::read_folder::sum_of,
    )
    .expect("the child says ready");
    let site = child.site(Ok(None), None, None).expect("it answers");
    let read = texts_read(&site);
    drop(site);
    drop(child);
    assert_eq!(read, [Ok(RELEASES * TEXT), Ok(100 * TEXT)]);

    let service = temp();
    let args = config::ChildArgs {
        socket: Socket::Mcp,
        projects: vec![repo("a/b")],
        dir: service.clone(),
    };
    let cfg = config::child(&args, own()).expect("the settings of a host");
    let (make, _) = long_list();
    let _threads = host::bind_and_serve_with(&cfg, move |desk| make(desk)).expect("it binds");
    for door in [Serve::Caller(Socket::Mcp), Serve::Child(Socket::Mcp)] {
        let site = AdapterSite::connect(&service, door, Ok(None)).expect("the service answers");
        let cut = || Err(p::Outcome::Unread(p::Unread::Cut));
        assert_eq!(texts_read(&site), [cut(), cut()], "{door:?}");
    }
    for gone in [&dir, &service] {
        let _ = fs::remove_dir_all(gone);
    }
}
