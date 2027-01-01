//! The laws of the upstream mint path (#4421 G2b): with
//! `TEHAS_ADAPTER_UPSTREAM` naming an upstream, `adapter-token --cycle`
//! and `--session` mint through the credential port the host serves,
//! held to the project and its id (tehas-app/tehas-factory#5638), the no
//! flag ask answers with the cycle's mint through the same port and
//! never more than its table, the App is asked nothing and reads no
//! key, the asks the App answers alone (--read and --check)
//! refuse with a named reason, and a refusal keeps the token
//! of its own path in place, keeps no secret in any line, and is not
//! asked again inside its minute. Without the setting every ask
//! answers as it did before the port existed.
//!
//! The host stands in for the adapter: the five sockets bound in a
//! directory of their own, each answered by `serve::answer_credentials`
//! with a credential host of the law's, and asked by the real credential
//! client. The call the port saw is what the law reads: the scope it
//! asked, which the read-only setting alone chooses, and the addresses
//! resolved for it. A fake GitHub beside every law
//! counts what the App path would have asked: with an upstream named it
//! must be nothing.

use super::super::{
    clear_law_resolver, credential, env_lookup, host_whole_token, kept_direct, law_resolve, main,
    no_route, refused_line, set_law_resolver, time, token, token_env, Narrowing, UpstreamMint,
    BUSY_FILE, FAILED_FILE, LEFT, READ_ONLY_MARK, UPSTREAM_MARK,
};
use super::{app_of, fake, Fake, API, INSTALLED, MINTED_WITH_ID, SLUG};
use serde_json::Value;
use std::collections::VecDeque;
use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tehas_adapter_api::caller::end_of;
use tehas_adapter_api::credential::{self as cred, Args, CredentialHost, Method};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::frame::{self, Frame, Kind as FrameKind};
use tehas_adapter_api::http::wire::{Cause, Fault, Keys};
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::{serve, sockets};
use tehas_core::home::{Home, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{At, Minted, Outcome, Passing, ProjectId, ProjectName, Secret, Sent, Token};

/// A token no law's line, record or file may ever carry but the kept one.
const PLANTED: &str = "ghs_planted_upstream_4421g2b";

/// The upstream every law names: a name only, the law's resolver answers it.
const UPSTREAM: &str = "https://adapter.example.org";

fn words(given: &[&str]) -> Vec<String> {
    given.iter().map(|w| w.to_string()).collect()
}

fn law_dir(name: &str) -> TestDir {
    TestDir::new(&format!("gh-{name}"))
}

/// The kept directory of a path, named by its owner (`Home::token_dir`),
/// never by a path the law repeats.
fn kept_dir(home: &TestDir, t: TokenDir) -> std::path::PathBuf {
    Home::new(home.path().to_path_buf()).token_dir(t)
}

/// The settings of one law, cleared when it ends: the environment is
/// the process's, so one law holds it at a time (the `API` lock).
struct Env;

fn env_names() -> [&'static str; 13] {
    [
        "TEHAS_HOME",
        "TEHAS_REPO",
        "TEHAS_ADAPTER_APP_ID",
        "TEHAS_ADAPTER_APP_KEY",
        "TEHAS_ADAPTER_UPSTREAM",
        "TEHAS_ADAPTER_SOCK_DIR",
        "TEHAS_READ_ONLY",
        "TEHAS_RELEASE_REPO",
        "TEHAS_ADAPTER_RENEW_EVERY",
        "TEHAS_TEST_FEATURES",
        "GH_TOKEN",
        "TEHAS_GH_TOKEN",
        tehas_core::sandbox::CYCLE_TOKEN,
    ]
}

impl Env {
    /// An instance that names an upstream, with the App's settings beside
    /// it and the key readable: a path that fell back to the App would
    /// sign a JWT and ask GitHub, and the fake beside every law counts
    /// it. The no-fallback laws rest on this: only the code can keep the
    /// App from being asked, so the App must be able to answer (#4421).
    fn upstream(home: &TestDir, sock: &std::path::Path) -> Env {
        Env::base(home);
        let app = app_of(home);
        std::env::set_var("TEHAS_ADAPTER_APP_KEY", &app.key);
        std::env::set_var("TEHAS_ADAPTER_UPSTREAM", UPSTREAM);
        std::env::set_var("TEHAS_ADAPTER_SOCK_DIR", sock);
        set_law_resolver(|_| vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))]);
        Env
    }

    /// The same instance with no upstream named: the direct path.
    fn direct(home: &TestDir) -> Env {
        Env::base(home);
        Env
    }

    fn base(home: &TestDir) {
        clear_env();
        std::env::set_var("TEHAS_HOME", home.path());
        std::env::set_var("TEHAS_REPO", "acme/widget");
        std::env::set_var("TEHAS_ADAPTER_APP_ID", "77");
        std::env::set_var("TEHAS_ADAPTER_APP_KEY", home.join("no-such-key.pem"));
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        clear_env();
        clear_law_resolver();
    }
}

fn clear_env() {
    for name in env_names() {
        std::env::remove_var(name);
    }
}

/// One mint the host saw.
#[derive(Clone)]
struct Asked {
    read_only: bool,
    scope: Option<tehas_ports::Scope>,
    resolved: Vec<(String, Vec<IpAddr>)>,
}

/// What the mint answers: a token with its expiry, or the fault the
/// upstream path gave.
#[derive(Clone)]
enum Reply {
    Yes(String, i64),
    /// The planted token for an hour, answered for this project and id,
    /// of this scope where one is given, else of the scope asked: the
    /// answer of a host that mints for what it was not asked.
    For(&'static str, &'static str, Option<tehas_ports::Scope>),
    No(Fault),
}

/// A stand for the host's mint service: it records every frame and
/// answers what the law planted, the last answer standing when they run
/// out is the default refusal.
struct Rig {
    asked: Mutex<Vec<Asked>>,
    replies: Mutex<VecDeque<Reply>>,
}

impl Rig {
    fn ask(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

/// The project every mint of the rig is answered for unless the law
/// plants another, and its id: the instance's `TEHAS_REPO`, and the id a
/// law that records a pin records.
const RIG_PROJECT: &str = "acme/widget";
const RIG_ID: &str = "123456";

/// The rig answers the credential port's mint, the one call the upstream
/// road asks of the host (tehas-app/tehas-factory#5638): the scope asked,
/// the addresses the stamp resolved, and an end that names the project
/// and its id, as the host's desk names them. A fault of the upstream
/// rides the end with its cause, as the desk's own does.
impl CredentialHost for Rig {
    fn credential(
        &self,
        _socket: sockets::Socket,
        method: Method,
        args: &Args,
        _for_project: Option<&str>,
        _at: Option<At>,
        desk: &Desk,
    ) -> Result<Item, Outcome> {
        if method != Method::Mint {
            return Err(Outcome::Refused(tehas_ports::Refusal::Unsupported));
        }
        let scope = args.scope;
        self.asked.lock().unwrap().push(Asked {
            read_only: scope == Some(tehas_ports::Scope::Read),
            scope,
            resolved: desk.stamp().resolved,
        });
        let reply = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Reply::No(Fault::Upstream(Sent::No, Cause::MintFailed)));
        match reply {
            Reply::Yes(secret, until) => cred::end_mint(&Minted::new(
                Token::new(Secret::new(secret), At::new(until)),
                scope.unwrap_or(tehas_ports::Scope::Unknown),
                ProjectName::new(RIG_PROJECT),
                ProjectId::new(RIG_ID),
            ))
            .ok_or(Outcome::Unread(tehas_ports::Unread::Inconsistent)),
            Reply::For(project, id, answered) => cred::end_mint(&Minted::new(
                Token::new(
                    Secret::new(PLANTED.to_string()),
                    At::new(time::now() + 3600),
                ),
                answered.or(scope).unwrap_or(tehas_ports::Scope::Unknown),
                ProjectName::new(project),
                ProjectId::new(id),
            ))
            .ok_or(Outcome::Unread(tehas_ports::Unread::Inconsistent)),
            Reply::No(fault) => {
                if let Fault::Upstream(_, cause) = &fault {
                    desk.clone().failed(*cause);
                }
                Err(cred::outcome(fault))
            }
        }
    }
}

/// The socket directory of a law: a short name directly in the process's
/// temp directory, so every socket path stays under the 108-byte limit of
/// `bind` when `TMPDIR` is long. The name holds a counter, not the pid: a
/// seven-digit pid would push the longest path over the limit, and the
/// exclusive create with a retry keeps two processes off one directory.
/// Made 0700: the bind takes no directory it may not trust. The guard
/// removes it when the law ends.
struct SockDir {
    path: std::path::PathBuf,
}

static SOCK_NEXT: AtomicU64 = AtomicU64::new(0);

impl SockDir {
    fn new(name: &str) -> SockDir {
        let base = std::env::temp_dir();
        loop {
            let n = SOCK_NEXT.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("ad-{n}-{name}"));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return SockDir { path },
                // A name a live law or process holds: take the next one.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create {}: {e}", path.display()),
            }
        }
    }
}

impl Drop for SockDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The host of a law: the five sockets bound and served, the mint
/// answering from the rig. The sockets go with the directory.
fn host(rig: Arc<Rig>) -> SockDir {
    let d = SockDir::new("s");
    for (socket, listener) in sockets::bind(&d.path)
        .expect("the sockets bind")
        .into_bound()
    {
        let rig = Arc::clone(&rig);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let rig = Arc::clone(&rig);
                std::thread::spawn(move || {
                    let world = World::same_item();
                    let site = FakeSite::new(&world);
                    let desk = Desk::new(Duration::from_secs(540));
                    serve::answer_credentials(
                        stream,
                        socket,
                        &site,
                        &desk,
                        None,
                        Some(rig.as_ref()),
                    );
                });
            }
        });
    }
    d
}

fn sock_of(d: &SockDir) -> std::path::PathBuf {
    d.path.clone()
}

fn rig_with(replies: Vec<Reply>) -> (Arc<Rig>, SockDir) {
    let r = Arc::new(Rig {
        asked: Mutex::new(Vec::new()),
        replies: Mutex::new(replies.into()),
    });
    let sock = host(Arc::clone(&r));
    (r, sock)
}

/// One law's run: the process's environment under the `API` lock, a fake
/// GitHub answering every route the App path could ask, its URL given.
fn law<T>(routes: &[(&str, u16, &str)], run: impl FnOnce(&Fake) -> T) -> T {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let f = fake(routes);
    std::env::set_var("TEHAS_ADAPTER_API", &f.url);
    run(&f)
}

fn yes() -> Reply {
    Reply::Yes(PLANTED.to_string(), time::now() + 3600)
}

/// One `main` run in a child of this test binary, so its standard error
/// and standard output are the law's to read whole. The parent's
/// environment rides; the child answers with the parent's rig, whose
/// sockets live on disk. The flags ride in the marker; without it the
/// child test is nothing (the plan's shim law is the same shape).
fn ask_in_child(given: &[&str]) -> (i32, Vec<u8>, Vec<u8>) {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "github::tests::upstream_tests::the_child_says_the_ask",
            "--nocapture",
        ])
        .env("TEHAS_ASK_CHILD", given.join(" "))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the child runs");
    (out.status.code().unwrap_or(-1), out.stdout, out.stderr)
}

#[test]
fn the_child_says_the_ask() {
    let given: Vec<String> = match std::env::var("TEHAS_ASK_CHILD") {
        Ok(w) => w.split_whitespace().map(|w| w.to_string()).collect(),
        Err(_) => return,
    };
    set_law_resolver(|_| vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))]);
    let rc = main(&given);
    let _ = std::io::Write::flush(&mut std::io::stdout());
    std::process::exit(rc as i32);
}

/// The child's answer lines: everything it said beside the harness's
/// own opening line.
fn child_out(out: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(out)
        .lines()
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("running ")
                && !l.starts_with("test ")
                && !l.starts_with("test result:")
        })
        .map(|l| l.to_string())
        .collect()
}

/// The one secret these laws plant, held up to the host's own helper:
/// no line the command says, and no error text, may carry it.
struct Planted;

impl Keys for Planted {
    fn factory(&mut self, _: &str, _: Instant) -> Option<Token> {
        None
    }

    fn secret_in(&self, bytes: &[u8]) -> bool {
        !PLANTED.is_empty()
            && bytes
                .windows(PLANTED.len())
                .any(|w| w == PLANTED.as_bytes())
    }
    fn longest_secret(&self) -> usize {
        PLANTED.len()
    }
}

/// A host that answers the mint frame by hand, ending every call with
/// one outcome and the given cause: the words a host would not write on
/// its own. Only the cycle socket stands; the law asks nothing else.
fn hostile_host(cause: &str) -> SockDir {
    use std::io::{Read, Write};
    let d = SockDir::new("h");
    let listener = UnixListener::bind(d.path.join("cycle.sock")).expect("the cycle socket binds");
    let cause = cause.to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let cause = cause.clone();
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut head = [0u8; 4];
                if stream.read_exact(&mut head).is_err() {
                    return;
                }
                let len = u32::from_be_bytes(head) as usize;
                let mut buffer = vec![0u8; 4 + len];
                buffer[..4].copy_from_slice(&head);
                if stream.read_exact(&mut buffer[4..]).is_err() {
                    return;
                }
                let Ok(call) = frame::decode(&buffer) else {
                    return;
                };
                let end = Frame {
                    v: frame::PROTOCOL_V,
                    seq: 0,
                    call: call.call,
                    kind: FrameKind::End,
                    body: end_of(
                        &Outcome::Unavailable {
                            why: Passing::Server,
                            sent: Sent::No,
                        },
                        Some(&cause),
                    ),
                };
                let _ = stream.write_all(&frame::encode(&end));
            });
        }
    });
    d
}

/// (a) The cycle's token is minted through the port: one frame, the
/// cycle's ask, the token kept under the upstream mark, and the fake
/// GitHub asked nothing at all.
#[test]
fn the_cycle_token_is_minted_through_the_port_and_the_app_is_asked_nothing() {
    let d = law_dir("cycle-mint");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(main(&words(&["--cycle"])), 0);
        let asked = rig.ask();
        assert_eq!(asked.len(), 1, "one mint frame");
        assert!(!asked[0].read_only);
        assert_eq!(
            asked[0].scope,
            Some(tehas_ports::Scope::Session),
            "the call asked the session's scope, the cycle's writable table"
        );
        assert_eq!(
            asked[0].resolved,
            vec![(
                "adapter.example.org".to_string(),
                vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))]
            )],
            "the frame resolved the upstream's name"
        );
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App mint was asked");
        assert!(
            f.hits.lock().unwrap().is_empty(),
            "the App path asked GitHub"
        );
    });
    let kept = kept_dir(&d, TokenDir::Cycle);
    assert_eq!(
        fs::read_to_string(kept.join("token")).unwrap().trim(),
        PLANTED
    );
    assert!(kept.join(UPSTREAM_MARK).exists());
    assert!(!kept.join(READ_ONLY_MARK).exists());
}

/// (a) The session's token goes the same way, into its own directory.
#[test]
fn the_session_token_is_minted_through_the_port_too() {
    let d = law_dir("session-mint");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(main(&words(&["--session"])), 0);
        assert_eq!(rig.ask().len(), 1);
    });
    let kept = kept_dir(&d, TokenDir::Session);
    assert_eq!(
        fs::read_to_string(kept.join("token")).unwrap().trim(),
        PLANTED
    );
    assert!(kept.join(UPSTREAM_MARK).exists());
    assert!(!kept_dir(&d, TokenDir::Cycle).join("token").exists());
}

/// A busy upstream has a status of its own on the session's row and on no
/// other. What is asked stays as it was: one mint for one ask, of the same
/// scope, none inside the minute, and the next one after it. The session's
/// ask that the minute of a busy upstream holds off hears busy too, so its
/// caller waits as the first one does.
#[test]
fn a_busy_upstream_is_told_apart_for_the_session_alone_and_asked_no_more_than_before() {
    let busy = || Reply::No(Fault::Upstream(Sent::Maybe, Cause::Busy));
    let own = i32::from(tehas_core::token_ask::BUSY);
    for (ask, rc, dir) in [
        (&["--session"][..], own, TokenDir::Session),
        (&["--cycle"][..], 1, TokenDir::Cycle),
        (&[][..], 1, TokenDir::Cycle),
    ] {
        let d = law_dir("busy");
        let (rig, sock) = rig_with(vec![busy(), yes()]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            assert_eq!(i32::from(main(&words(ask))), rc, "{ask:?}");
            assert_eq!(rig.ask().len(), 1, "{ask:?}: one ask, one mint");
            let again = i32::from(main(&words(ask)));
            assert_eq!(again, rc, "{ask:?}: held off by the minute");
            assert_eq!(rig.ask().len(), 1, "{ask:?}: asked inside the minute");
            let failed = kept_dir(&d, dir).join(FAILED_FILE);
            fs::write(&failed, (time::now() - 61).to_string()).unwrap();
            assert_eq!(main(&words(ask)), 0, "{ask:?}: given after the minute");
            let asked = rig.ask();
            assert_eq!(asked.len(), 2, "{ask:?}");
            for a in asked {
                assert_eq!(a.scope, Some(tehas_ports::Scope::Session), "{ask:?}");
            }
        });
    }
    // A refusal of another kind is no busy upstream.
    for cause in [
        Cause::Down,
        Cause::MintFailed,
        Cause::NotAllowed,
        Cause::Other,
    ] {
        let d = law_dir("not-busy");
        let (_rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(Sent::Maybe, cause))]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            assert_eq!(main(&words(&["--session"])), 1, "{cause}");
            assert_eq!(main(&words(&["--session"])), 1, "{cause}: in its minute");
            // Nor does a busy answer of an earlier minute make it one.
            let kept = kept_dir(&d, TokenDir::Session);
            fs::write(kept.join(BUSY_FILE), (time::now() - 70).to_string()).unwrap();
            assert_eq!(main(&words(&["--session"])), 1, "{cause}: an old busy");
        });
    }
}

/// The permissions table a scope answers with, sorted: the one table
/// mint bodies build from.
fn table(scope: tehas_ports::Scope, read_only: bool) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = tehas_adapter_api::stamp::permissions(scope, read_only)
        .iter()
        .map(|(name, level)| (name.to_string(), level.to_string()))
        .collect();
    pairs.sort();
    pairs
}

/// (b) One permissions source: the frame carries the cycle's scope word,
/// and every narrowing the command can still take builds its mint body
/// from the one table its scope names; the `read_only` ask alone decides
/// which table that is.
#[test]
fn the_frame_scope_names_the_body_table_and_the_read_only_ask_alone_decides_it() {
    for read_only in [false, true] {
        let d = law_dir(&format!("bound-{read_only}"));
        let (rig, sock) = rig_with(vec![yes()]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            if read_only {
                std::env::set_var("TEHAS_READ_ONLY", "1");
            }
            assert_eq!(main(&words(&["--cycle"])), 0);
            let asked = rig.ask();
            assert_eq!(asked.len(), 1);
            assert_eq!(asked[0].read_only, read_only);
            let scope = asked[0].scope.expect("a scope word");
            let want = if read_only {
                tehas_ports::Scope::Read
            } else {
                tehas_ports::Scope::Session
            };
            assert_eq!(scope, want, "read_only: {read_only}");
            // The cycle's own mint is the port's; the narrowing the
            // session asks builds its body from the one table its scope
            // names, at the read-only setting too.
            let json: Value = serde_json::from_str(
                &Narrowing::of("acme/widget", tehas_ports::Scope::Session, read_only)
                    .unwrap()
                    .body(),
            )
            .unwrap();
            let mut body: Vec<(String, String)> = json["permissions"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                .collect();
            body.sort();
            assert_eq!(
                table(tehas_ports::Scope::Session, read_only),
                body,
                "read_only: {read_only}"
            );
        });
        if read_only {
            assert!(kept_dir(&d, TokenDir::Cycle).join(READ_ONLY_MARK).exists());
        }
    }
}

/// (c) The asks the App mints alone have no route through an upstream:
/// each refuses with 78, mints nothing and asks the fake GitHub nothing.
/// The no flag ask is not among them: it answers with the cycle's
/// mint, held by the test
/// `the_no_flag_ask_answers_the_cycle_mint_through_the_port` below.
#[test]
fn the_app_only_asks_have_no_route_and_ask_nothing() {
    for given in [
        &["--read"][..],
        &["--lend"][..],
        &["--check"][..],
        &["--release"][..],
        &["--cycle", "--check"][..],
        &["--session", "--check"][..],
    ] {
        let d = law_dir("no-route");
        let (rig, sock) = rig_with(vec![yes()]);
        law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            assert_eq!(main(&words(given)), 78, "{given:?}");
            assert!(rig.ask().is_empty(), "{given:?}: the mint was asked");
            assert!(
                f.hits.lock().unwrap().is_empty(),
                "{given:?}: the App asked GitHub"
            );
            assert!(
                !kept_dir(&d, TokenDir::Cycle).join("token").exists(),
                "{given:?}: a token stands"
            );
        });
    }
    assert_eq!(no_route("--read"), 78);
}

/// The no flag ask is answered, not refused, with an upstream named:
/// it mints the cycle's token through the port, in the cycle's own kept
/// directory, and the shim's ask and `--cycle` share that one token.
#[test]
fn the_no_flag_ask_answers_the_cycle_mint_through_the_port() {
    let d = law_dir("noflag-mint");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(main(&words(&[])), 0, "the no flag ask refused");
        let asked = rig.ask();
        assert_eq!(asked.len(), 1, "one mint frame");
        assert!(!asked[0].read_only);
        assert_eq!(asked[0].scope, Some(tehas_ports::Scope::Session));
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App mint was asked");
        assert!(
            f.hits.lock().unwrap().is_empty(),
            "the App path asked GitHub"
        );
        // The same token answers the cycle ask: one directory, one mint.
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 1, "--cycle asked a second mint");
    });
    let kept = kept_dir(&d, TokenDir::Cycle);
    assert_eq!(
        fs::read_to_string(kept.join("token")).unwrap().trim(),
        PLANTED
    );
    assert!(kept.join(UPSTREAM_MARK).exists());
    assert!(!kept.join(READ_ONLY_MARK).exists());
    assert!(!kept_dir(&d, TokenDir::App).join("token").exists());
}

/// The setup side of the kept App: a home set up with the App before the
/// upstream line arrived keeps its token unmarked beside the App's id,
/// key, login and installation. Setup's shim asks the no flag ask, and
/// setup's own pin reads GitHub through `token_env`: both go to the
/// upstream mint alone. The kept App token is replaced, never handed
/// out, and the fake GitHub is asked nothing.
#[test]
fn a_kept_app_beside_an_upstream_is_never_asked_by_the_setup_path() {
    let d = law_dir("setup-kept-app");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        // The App era's keeps: the cycle's token unmarked, the App's own
        // token beside its login and installation. Every one of them
        // could answer a path that fell back: none may.
        let cycle = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&cycle).unwrap();
        fs::write(cycle.join("user"), "acme-factory[bot]\n").unwrap();
        fs::write(cycle.join("token"), "ghs_kept_app_token\n").unwrap();
        fs::write(
            cycle.join("token.expires"),
            format!("{}\n", time::now() + LEFT),
        )
        .unwrap();
        let app = kept_dir(&d, TokenDir::App);
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("user"), "acme-factory[bot]\n").unwrap();
        fs::write(app.join("token"), "ghs_app_kept\n").unwrap();
        fs::write(
            app.join("token.expires"),
            format!("{}\n", time::now() + LEFT),
        )
        .unwrap();
        fs::write(app.join("installation"), "acme 77\n").unwrap();
        fs::write(app.join("login"), "acme-factory[bot]\n").unwrap();
        assert!(
            kept_direct(&cycle, time::now() + LEFT, Some(false)).is_some(),
            "the kept App-era token stands"
        );
        // The shim's ask, then setup's pin: one mint, through the port.
        assert_eq!(main(&words(&[])), 0, "the no flag ask refused");
        assert_eq!(token_env(), Ok(PLANTED.to_string()), "the pin's token");
        assert_eq!(rig.ask().len(), 1, "the upstream mint was not asked once");
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App mint was asked");
        assert!(
            f.hits.lock().unwrap().is_empty(),
            "the App path asked GitHub"
        );
        assert_eq!(
            fs::read_to_string(cycle.join("token")).unwrap().trim(),
            PLANTED,
            "the kept App token was replaced, not handed out"
        );
        assert!(cycle.join(UPSTREAM_MARK).exists());
    });
}

/// The no flag ask never yields more than the cycle's scope: the frame
/// carries the cycle's own word, and never the host's own; and the
/// library entry for the host's own token asks the very same one mint.
#[test]
fn the_no_flag_ask_never_yields_more_than_the_cycle_scope() {
    for read_only in [false, true] {
        let d = law_dir(&format!("noflag-table-{read_only}"));
        let (rig, sock) = rig_with(vec![yes()]);
        law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            if read_only {
                std::env::set_var("TEHAS_READ_ONLY", "1");
            }
            assert_eq!(main(&words(&[])), 0);
            let asked = rig.ask();
            assert_eq!(asked.len(), 1, "{read_only}");
            assert_eq!(asked[0].read_only, read_only);
            let want = if read_only {
                tehas_ports::Scope::Read
            } else {
                tehas_ports::Scope::Session
            };
            assert_eq!(
                asked[0].scope,
                Some(want),
                "the no flag ask carried another scope (read only: {read_only})"
            );
            assert_ne!(
                asked[0].scope,
                Some(tehas_ports::Scope::Full),
                "the no flag ask carried the host's own scope"
            );
            assert_eq!(token_env(), Ok(PLANTED.to_string()), "token_env");
            assert_eq!(rig.ask().len(), 1, "token_env asked a second mint");
            assert_eq!(f.count(MINTED_WITH_ID.0), 0);
            assert!(f.hits.lock().unwrap().is_empty());
        });
        let kept = kept_dir(&d, TokenDir::Cycle);
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            PLANTED
        );
        assert_eq!(kept.join(READ_ONLY_MARK).exists(), read_only);
    }
}

/// When the mint of the no flag ask is refused, its line says what it
/// is: the cycle's token, asked along the upstream, with the cause the
/// host gave, and never the token.
#[test]
fn the_no_flag_ask_names_the_cycle_token_when_the_mint_refuses() {
    let d = law_dir("noflag-refuse");
    let (rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(
        Sent::No,
        Cause::MintFailed,
    ))]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, _out, err) = ask_in_child(&[]);
        assert_eq!(rc, 1);
        let err = String::from_utf8_lossy(&err);
        assert!(
            err.contains("the cycle token was not minted through the upstream"),
            "{err}"
        );
        assert!(err.contains("mint failed"), "{err}");
        assert_eq!(rig.ask().len(), 1);
        assert!(f.hits.lock().unwrap().is_empty());
    });
}

/// The refusal line of an ask with no route names the thing asked under
/// the shared `tehas:` prefix, never the asking command: a command
/// other than `adapter-token` prints its own words beside it. Each ask
/// is worded for what it does: a mint says the App mints it alone, the
/// check asks the App alone, for it mints nothing, and the login, which
/// reads the App's own name and mints nothing, says the App answers it
/// alone.
#[test]
fn the_no_route_line_names_the_ask_not_the_command() {
    let d = law_dir("no-route-prefix");
    let (_rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, _out, err) = ask_in_child(&["--read"]);
        assert_eq!(rc, 78);
        let err = String::from_utf8_lossy(&err);
        assert!(
            err.starts_with("tehas: --read has no route through an upstream"),
            "{err}"
        );
        assert!(err.contains("the adapter's app mints it alone"), "{err}");
        assert!(!err.contains("adapter-token"), "{err}");
        assert!(f.hits.lock().unwrap().is_empty());
    });
    let d = law_dir("no-route-check");
    let (_rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, _out, err) = ask_in_child(&["--check"]);
        assert_eq!(rc, 78);
        let err = String::from_utf8_lossy(&err);
        assert!(
            err.contains(
                "tehas: --check has no route through an upstream: it asks the adapter's app alone"
            ),
            "{err}"
        );
        assert!(
            !err.contains("mints it alone"),
            "--check mints nothing: {err}"
        );
    });
    // A leaving flag answers before the path is read: a one-line
    // what-to-use and 64, on the upstream path and the direct one alike.
    let d = law_dir("leaving-login");
    let (_rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, _out, err) = ask_in_child(&["--login"]);
        assert_eq!(rc, 64);
        let err = String::from_utf8_lossy(&err);
        assert!(
            err.contains("--login goes out") && err.contains("--check prints the account"),
            "{err}"
        );
    });
    let d = law_dir("no-route-release");
    let (_rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        // --release is a token word again (#5622): with an industry named
        // it has no route, because the gateway mints its own repository
        // alone; it is not a leaving flag and answers no 64.
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, _out, err) = ask_in_child(&["--release"]);
        assert_eq!(rc, 78);
        let err = String::from_utf8_lossy(&err);
        assert!(
            err.starts_with("tehas: --release has no route through an upstream"),
            "{err}"
        );
    });
}

/// The library entries answer with the cycle's mint on the upstream
/// path: `token_env` keeps it in the cycle's directory, with the App
/// asked nothing and the frame carrying only the cycle's scope word.
#[test]
fn token_env_answers_the_cycle_mint_with_an_upstream_named() {
    let d = law_dir("lib-token-env");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(token_env(), Ok(PLANTED.to_string()));
        let asked = rig.ask();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].scope, Some(tehas_ports::Scope::Session));
        assert_ne!(
            asked[0].scope,
            Some(tehas_ports::Scope::Full),
            "token_env minted on the host's own scope"
        );
        assert_eq!(f.count(MINTED_WITH_ID.0), 0);
        assert!(f.hits.lock().unwrap().is_empty());
    });
    let kept = kept_dir(&d, TokenDir::Cycle);
    assert_eq!(
        fs::read_to_string(kept.join("token")).unwrap().trim(),
        PLANTED
    );
}

/// Neither name gh reads stands in the process's environment.
fn no_gh_name_in_the_process() -> bool {
    ["GH_TOKEN", "TEHAS_GH_TOKEN"]
        .iter()
        .all(|n| std::env::var_os(n).is_none())
}

/// The record of the ids lends its token to its child alone
/// (tehas-app/tehas-factory#5700): on either road, after the record's
/// token is had, the process's environment holds neither GH_TOKEN nor
/// TEHAS_GH_TOKEN where it held none before, so no later child of the
/// update or of install.sh inherits a token of the app. The upstream
/// road mints once through the port and asks the App nothing; the
/// direct road with no adapter host mints the App's in this process; a
/// token of the person's own is lent as it stands and nothing is asked.
#[test]
fn the_records_token_leaves_no_name_in_the_process_environment() {
    let d = law_dir("record-env-direct");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::direct(&d);
        std::env::set_var("TEHAS_ADAPTER_APP_KEY", &app.key);
        assert!(no_gh_name_in_the_process(), "the law starts bare");
        let got = crate::ids::the_records_token(false);
        assert_eq!(got.ok().as_deref(), Some("ghs_new"), "the App's mint");
        assert_eq!(f.count(MINTED_WITH_ID.0), 1);
        assert!(
            no_gh_name_in_the_process(),
            "the direct record left a token in the process's environment"
        );
    });
    let d = law_dir("record-env-upstream");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert!(no_gh_name_in_the_process(), "the law starts bare");
        let got = crate::ids::the_records_token(true);
        assert_eq!(got.ok().as_deref(), Some(PLANTED), "the port's mint");
        assert_eq!(rig.ask().len(), 1);
        assert_eq!(f.count(MINTED_WITH_ID.0), 0);
        assert!(f.hits.lock().unwrap().is_empty());
        assert!(
            no_gh_name_in_the_process(),
            "the upstream record left a token in the process's environment"
        );
        // A token of the person's own is lent as it stands: nothing is
        // asked and no second name is set beside it.
        std::env::set_var("GH_TOKEN", "ghs_of_the_person");
        let got = crate::ids::the_records_token(false);
        assert_eq!(got.ok().as_deref(), Some("ghs_of_the_person"));
        assert_eq!(rig.ask().len(), 1, "a mint was asked over a held token");
        assert_eq!(
            std::env::var("GH_TOKEN").ok().as_deref(),
            Some("ghs_of_the_person")
        );
        assert!(std::env::var_os("TEHAS_GH_TOKEN").is_none());
    });
}

/// A refused mint of the host's own token is the end of the ask: the App
/// beside it could answer, yet `token_env` says the refusal, mints
/// nothing and asks the App nothing: never the App path with an
/// upstream named.
#[test]
fn token_env_asks_the_app_nothing_when_its_mint_refuses() {
    let d = law_dir("lib-nofall-token-env");
    let (rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(
        Sent::No,
        Cause::MintFailed,
    ))]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(token_env().unwrap_err(), 1);
        assert_eq!(rig.ask().len(), 1, "the mint was asked twice");
        assert_eq!(
            f.count(MINTED_WITH_ID.0),
            0,
            "the App minted over a refused upstream ask"
        );
        assert!(f.hits.lock().unwrap().is_empty(), "the App asked GitHub");
        assert!(
            !kept_dir(&d, TokenDir::App).join("token").exists(),
            "a Writer token stands"
        );
    });
}

/// The host's git is answered with the cycle's mint through the port, the
/// App asked nothing, and a refused mint is no answer.
#[test]
fn git_s_credential_is_the_cycle_s_mint_and_a_refused_mint_is_no_answer() {
    const ORIGIN: &str = "https://git.example.org";
    const ASKED: &str = "protocol=https\nhost=git.example.org\n\n";
    let refused = Reply::No(Fault::Upstream(Sent::No, Cause::MintFailed));
    for (n, (reply, answered)) in [(yes(), true), (refused, false)].into_iter().enumerate() {
        let d = law_dir(&format!("git-credential-{n}"));
        let (rig, sock) = rig_with(vec![reply]);
        law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            match credential(ASKED, ORIGIN, token_env) {
                Ok(Some(said)) => assert!(answered && said.ends_with(PLANTED)),
                other => assert!(!answered && other == Err(1), "{other:?}"),
            }
            let asked = rig.ask();
            assert_eq!(asked.len(), 1);
            assert_eq!(asked[0].scope, Some(tehas_ports::Scope::Session));
            assert!(f.hits.lock().unwrap().is_empty(), "the App asked GitHub");
        });
    }
}

/// Without an upstream every ask answers as it did before the port
/// existed: the App path mints each token into its own directory, the
/// no flag ask with the empty body (#5118), and the check answers from
/// the installation alone, minting nothing.
#[test]
fn the_direct_path_answers_every_ask_as_it_did() {
    let d = law_dir("direct-asks");
    let app = app_of(&d);
    law(
        &[
            SLUG,
            (
                "GET /repos/acme/widget/installation",
                200,
                r#"{"id":77,"account":{"login":"acme"},"permissions":{"contents":"write","pull_requests":"write","issues":"read"}}"#,
            ),
            MINTED_WITH_ID,
        ],
        |f| {
            let _env = Env::direct(&d);
            std::env::set_var("TEHAS_ADAPTER_APP_KEY", &app.key);
            assert_eq!(main(&words(&[])), 0, "the no flag ask");
            assert_eq!(main(&words(&["--cycle"])), 0, "--cycle");
            assert_eq!(main(&words(&["--session"])), 0, "--session");
            assert_eq!(main(&words(&["--read"])), 0, "--read");
            assert_eq!(main(&words(&["--cycle", "--check"])), 0, "--check");
            // The no flag ask is the host's own: it asks no permission, and
            // takes what the installation holds (#5118).
            let first = f
                .sent(MINTED_WITH_ID.0)
                .first()
                .expect("the first mint body")
                .clone();
            assert_eq!(first, r#"{"repositories":["widget"]}"#, "the no flag ask");
            assert_eq!(
                f.count(MINTED_WITH_ID.0),
                4,
                "one mint per ask that makes one"
            );
            assert!(f.count("GET /app") >= 1, "the login was never read");
            // Each token stands in its own directory.
            for t in [
                TokenDir::App,
                TokenDir::Cycle,
                TokenDir::Session,
                TokenDir::Access,
            ] {
                assert!(kept_dir(&d, t).join("token").exists(), "{t:?}");
            }
            // The check asked the installation and minted nothing.
            assert!(
                f.count("GET /repos/acme/widget/installation") >= 1,
                "the check asked the installation"
            );
        },
    );
}

/// (d) The App's settings are needed on the App path alone: upstream, a
/// host that names no App still mints; direct, the old refusal stands.
#[test]
fn the_upstream_ask_needs_no_app_and_the_direct_ask_still_does() {
    let d = law_dir("up-noapp");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        std::env::remove_var("TEHAS_ADAPTER_APP_ID");
        std::env::remove_var("TEHAS_ADAPTER_APP_KEY");
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 1);
    });
    let d = law_dir("direct-noapp");
    law(&[], |_| {
        let _env = Env::direct(&d);
        std::env::remove_var("TEHAS_ADAPTER_APP_ID");
        assert_eq!(main(&words(&["--cycle"])), 78);
    });
}

/// (e) Each refusal the upstream path gives: the ask ends with the cause
/// the host named, in the host's own words, and the command says 1,
/// keeps no token, and does not ask again inside its minute.
#[test]
fn every_refusal_names_its_cause_keeps_nothing_and_cools_down() {
    let cases: Vec<(Fault, &str)> = vec![
        (
            Fault::Upstream(Sent::No, Cause::KeyMismatch),
            "upstream key mismatch",
        ),
        (
            Fault::Upstream(Sent::No, Cause::CertificateRefused),
            "client certificate refused",
        ),
        (Fault::Upstream(Sent::No, Cause::Down), "upstream down"),
        (
            Fault::Upstream(Sent::No, Cause::NoAddress),
            "upstream address missing",
        ),
        (
            Fault::Upstream(Sent::No, Cause::Unformed),
            "upstream request unformed",
        ),
        (
            Fault::Upstream(Sent::No, Cause::NotServed),
            "upstream does not serve it",
        ),
        (Fault::Upstream(Sent::Maybe, Cause::Busy), "upstream busy"),
        (
            Fault::Upstream(Sent::Maybe, Cause::MintFailed),
            "mint failed",
        ),
        (
            Fault::Upstream(Sent::No, Cause::CertificateMissing),
            "client certificate missing",
        ),
        (
            Fault::Upstream(Sent::No, Cause::CertificateExpired),
            "client certificate expired",
        ),
        (
            Fault::Upstream(Sent::No, Cause::Destination),
            "upstream refused the destination",
        ),
        (
            Fault::Upstream(Sent::No, Cause::Supplier),
            "upstream could not reach the supplier",
        ),
        (Fault::Upstream(Sent::No, Cause::Other), "upstream error"),
        (
            Fault::Upstream(Sent::Maybe, Cause::NotInstalled),
            "the app is not installed on this project",
        ),
        (
            Fault::Upstream(Sent::Maybe, Cause::NotAllowed),
            "the app is installed and may not do this",
        ),
        // Ends with no cause at all: the fixed line of the outcome is
        // what the ask says, and the command prints that line whole.
        (Fault::TooLarge, "the site failed; it may have been sent"),
        (
            Fault::Unavailable(Sent::No),
            "the site could not be reached",
        ),
    ];
    for (fault, cause) in cases {
        let d = law_dir("refusal");
        let (rig, sock) = rig_with(vec![Reply::No(fault)]);
        law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            // The cause rides the end in the host's own words.
            let mint = UpstreamMint::of(&env_lookup, law_resolve()).expect("an upstream");
            assert_eq!(
                mint.ask(&sock_of(&sock), &env_lookup, false).unwrap_err().1,
                cause
            );
            rig.asked.lock().unwrap().clear();
            rig.replies.lock().unwrap().clear();
            assert_eq!(main(&words(&["--cycle"])), 1, "{cause}");
            let kept = kept_dir(&d, TokenDir::Cycle);
            for name in ["token", "token.expires", UPSTREAM_MARK, READ_ONLY_MARK] {
                assert!(!kept.join(name).exists(), "{cause}: {name} stands");
            }
            let failed = fs::read_to_string(kept.join(FAILED_FILE)).expect("the minute is kept");
            assert!(
                failed.trim().parse::<i64>().is_ok() && !failed.contains("ghs_"),
                "{cause}: {failed}"
            );
            assert_eq!(
                f.count(MINTED_WITH_ID.0),
                0,
                "{cause}: the App mint was asked"
            );
            // Inside the minute the next command asks nothing of the host.
            assert_eq!(main(&words(&["--cycle"])), 1, "{cause}");
            assert_eq!(rig.ask().len(), 1, "{cause}: asked again inside the minute");
            // Past the minute the file is old and a mint is asked anew.
            fs::write(kept.join(FAILED_FILE), (time::now() - 61).to_string()).unwrap();
            assert_eq!(main(&words(&["--cycle"])), 1, "{cause}");
            assert_eq!(rig.ask().len(), 2, "{cause}: no mint after the minute");
        });
        // An end with no cause prints the fixed line of its outcome,
        // whole, as the command says it.
        if !matches!(fault, Fault::Upstream(..)) {
            let d = law_dir("refusal-line");
            let (_rig, sock) = rig_with(vec![Reply::No(fault)]);
            law(&[], |_| {
                let _env = Env::upstream(&d, &sock_of(&sock));
                let (rc, _out, err) = ask_in_child(&["--cycle"]);
                assert_eq!(rc, 1, "{cause}");
                let said = String::from_utf8_lossy(&err).to_string();
                let want = refused_line("cycle token", cause);
                assert!(
                    child_out(&err).iter().any(|l| l == &want),
                    "{cause}: {said}"
                );
            });
        }
    }
}

/// The command a person runs says which of the two refusals of the App it
/// met and what to do, and neither holds the next ask off for longer than
/// the minute every refusal does. A cause that may pass asks nothing of
/// the person.
#[test]
fn a_refusal_of_the_app_says_which_it_is_and_what_to_do() {
    for (cause, end) in [
        (
            Cause::NotInstalled,
            "upstream: the app is not installed on this project; install the upstream's app on the repository",
        ),
        (
            Cause::NotAllowed,
            "upstream: the app is installed and may not do this; accept the permissions the upstream's app asks for on the repository",
        ),
        (Cause::Busy, "upstream: upstream busy"),
    ] {
        let d = law_dir("refusal-mend");
        let (_rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(Sent::Maybe, cause))]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            let (rc, _out, err) = ask_in_child(&["--cycle"]);
            assert_eq!(rc, 1, "{cause}");
            let want = format!("tehas: the cycle token was not minted through the {end}");
            let said = String::from_utf8_lossy(&err).to_string();
            assert!(child_out(&err).contains(&want), "{cause}: {said}");
        });
    }
}

/// (e) An answer that carries nothing mints nothing: an empty token and
/// an expiry that is not ahead are refusals, not tokens.
#[test]
fn an_answer_carrying_no_token_or_no_expiry_keeps_nothing() {
    for (reply, what) in [
        (Reply::Yes(String::new(), time::now() + 3600), "no token"),
        (
            Reply::Yes(PLANTED.to_string(), time::now() - 5),
            "no expiry ahead",
        ),
    ] {
        let d = law_dir("empty-answer");
        let (_rig, sock) = rig_with(vec![reply]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            assert_eq!(main(&words(&["--cycle"])), 1, "{what}");
            let kept = kept_dir(&d, TokenDir::Cycle);
            assert!(!kept.join("token").exists(), "{what}: a token stands");
            assert!(
                !kept.join(UPSTREAM_MARK).exists(),
                "{what}: the mark stands"
            );
        });
    }
}

/// A store of the law's own in `home`'s libexec: `answer` is its whole
/// script, as the state store a setup recorded the project with would
/// stand there.
fn plant_store(home: &TestDir, answer: &str) {
    let lib = home.join("libexec");
    fs::create_dir_all(&lib).unwrap();
    let store = lib.join("store");
    fs::write(&store, answer).unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A store that answers `id` as the project's id on record.
fn pin_store(id: &str) -> String {
    format!(
        "#!/bin/sh\ncase \"$*\" in *--show*) printf '{{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":\"{id}\"}}\\n' ;; esac\n"
    )
}

/// One answer the upstream road must drop (tehas-app/tehas-factory#5638),
/// asked through the command: it ends 1, keeps no token, no expiry and no
/// mark, writes the refusal minute, says `why` on its refused line, and
/// asks again nothing inside the minute.
fn a_dropped_answer(name: &str, reply: Reply, pin: Option<&str>, why: &str) -> String {
    let d = law_dir(name);
    if let Some(pin) = pin {
        plant_store(&d, &pin_store(pin));
    }
    let (rig, sock) = rig_with(vec![reply.clone(), reply]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, out, err) = ask_in_child(&["--cycle"]);
        assert_eq!(rc, 1, "{why}");
        assert!(child_out(&out).is_empty(), "{why}: a token was said");
        let said = String::from_utf8_lossy(&err).to_string();
        assert!(
            child_out(&err).contains(&refused_line("cycle token", why)),
            "{why}: {said}"
        );
        assert!(!said.contains(PLANTED), "{why}: the token was said");
        let kept = kept_dir(&d, TokenDir::Cycle);
        for name in ["token", "token.expires", UPSTREAM_MARK, READ_ONLY_MARK] {
            assert!(!kept.join(name).exists(), "{why}: {name} stands");
        }
        let failed = fs::read_to_string(kept.join(FAILED_FILE)).expect("the minute is kept");
        assert!(failed.trim().parse::<i64>().is_ok(), "{why}: {failed}");
        assert_eq!(rig.ask().len(), 1, "{why}");
        // Inside the minute nothing is asked again: it cooled down.
        assert_eq!(main(&words(&["--cycle"])), 1, "{why}");
        assert_eq!(rig.ask().len(), 1, "{why}: asked again inside the minute");
        said
    })
}

/// A host that answers a token of another scope than the one asked has
/// its answer dropped: nothing is kept, and the minute is written.
#[test]
fn an_answer_of_another_scope_keeps_nothing() {
    a_dropped_answer(
        "other-scope",
        Reply::For(RIG_PROJECT, RIG_ID, Some(tehas_ports::Scope::Full)),
        None,
        "its answer was a token of another scope",
    );
}

/// A host that answers a token for another repository than `TEHAS_REPO`
/// has its answer dropped; the same repository in other letters is the
/// same repository, and is kept.
#[test]
fn an_answer_for_another_repository_keeps_nothing() {
    a_dropped_answer(
        "other-repo",
        Reply::For("acme/other", RIG_ID, None),
        None,
        "its answer was a token for another repository than acme/widget",
    );
    let d = law_dir("repo-case");
    let (_rig, sock) = rig_with(vec![Reply::For("Acme/Widget", RIG_ID, None)]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(main(&words(&["--cycle"])), 0, "the name in other letters");
        let kept = kept_dir(&d, TokenDir::Cycle);
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            PLANTED
        );
    });
}

/// With a pin on record, a host that answers a token for another id has
/// its answer dropped, and the line says the project was made again
/// under its name; an answer for the id on record is kept.
#[test]
fn an_answer_for_another_id_than_the_one_on_record_keeps_nothing() {
    let said = a_dropped_answer(
        "other-id",
        Reply::For(RIG_PROJECT, "999999", None),
        Some(RIG_ID),
        "its answer was not held to the project's id on record",
    );
    let made_again = crate::github::made_again_words("999999", RIG_ID);
    assert!(
        said.lines().any(|l| l == made_again),
        "the made-again words: {said}"
    );
    let d = law_dir("same-id");
    plant_store(&d, &pin_store(RIG_ID));
    let (_rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(main(&words(&["--cycle"])), 0, "the id on record");
        let kept = kept_dir(&d, TokenDir::Cycle);
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            PLANTED
        );
    });
}

/// A store that cannot answer the id on record is no answer for another
/// project: the token is dropped and kept nowhere, the line names the
/// record that could not be read and not another id, and no refusal
/// minute holds the next ask off.
#[test]
fn a_store_that_cannot_answer_the_record_is_no_other_id_and_writes_no_minute() {
    let d = law_dir("store-down");
    // Exit 0 with no answer: the store's answer is garbled.
    plant_store(&d, "#!/bin/sh\nexit 0\n");
    let (rig, sock) = rig_with(vec![yes(), yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, out, err) = ask_in_child(&["--cycle"]);
        assert_eq!(rc, 1);
        assert!(child_out(&out).is_empty(), "a token was said");
        let said = String::from_utf8_lossy(&err).to_string();
        let want = refused_line(
            "cycle token",
            "the project's id on record could not be read: its answer is kept nowhere",
        );
        assert!(child_out(&err).contains(&want), "{said}");
        assert!(
            !said.contains("not held to the project's id on record")
                && !said.contains("made again"),
            "a store failure read as another id: {said}"
        );
        assert!(!said.contains(PLANTED), "the token was said");
        let kept = kept_dir(&d, TokenDir::Cycle);
        for name in ["token", "token.expires", UPSTREAM_MARK, FAILED_FILE] {
            assert!(!kept.join(name).exists(), "{name} stands");
        }
        // No minute: the next ask is asked of the host at once.
        assert_eq!(main(&words(&["--cycle"])), 1);
        assert_eq!(rig.ask().len(), 2, "the next ask was held off");
    });
}

/// GitHub sets an answer's expiry at its own clock plus one hour, so a
/// factory clock some minutes behind sees a little more than an hour
/// left: anything within a day of this clock is kept whole and handed
/// out with its own expiry, and the port is asked once. Only an expiry
/// no reader could keep at all, a day and a step ahead and the greatest
/// of all times, is refused as unreadable: the ask says its words, the
/// command keeps nothing and the refusal cools down like any other.
#[test]
fn an_expiry_no_reader_could_keep_is_no_answer() {
    for (far, keepable) in [
        (time::now() + 3600 + 45, true),
        (time::now() + 3600 + 600, true),
        (time::now() + 86_400 + 600, false),
        (i64::MAX, false),
    ] {
        if keepable {
            let d = law_dir("near-until");
            let (rig, sock) = rig_with(vec![Reply::Yes(PLANTED.to_string(), far)]);
            law(&[], |_| {
                let _env = Env::upstream(&d, &sock_of(&sock));
                assert_eq!(main(&words(&["--cycle"])), 0, "{far} was refused");
                let kept = kept_dir(&d, TokenDir::Cycle);
                assert_eq!(
                    fs::read_to_string(kept.join("token")).unwrap().trim(),
                    PLANTED,
                    "{far}: the answer was not kept"
                );
                assert_eq!(
                    fs::read_to_string(kept.join("token.expires"))
                        .unwrap()
                        .trim(),
                    far.to_string(),
                    "{far}: the answer was not kept with its own expiry"
                );
                // The kept answer is handed out: no second mint.
                assert_eq!(main(&words(&["--cycle"])), 0, "{far}: no token handed out");
                assert_eq!(rig.ask().len(), 1, "{far}: the port was asked twice");
            });
            continue;
        }
        let d = law_dir("far-until-ask");
        let (_rig, sock) = rig_with(vec![Reply::Yes(PLANTED.to_string(), far)]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            let mint = UpstreamMint::of(&env_lookup, law_resolve()).expect("an upstream");
            assert_eq!(
                mint.ask(&sock_of(&sock), &env_lookup, false).unwrap_err().1,
                "its answer held an expiry no reader could keep",
                "{far}"
            );
        });
        let d = law_dir("far-until-main");
        let (rig, sock) = rig_with(vec![Reply::Yes(PLANTED.to_string(), far)]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            assert_eq!(main(&words(&["--cycle"])), 1, "{far} was kept");
            let kept = kept_dir(&d, TokenDir::Cycle);
            for name in ["token", "token.expires", UPSTREAM_MARK, READ_ONLY_MARK] {
                assert!(!kept.join(name).exists(), "{far}: {name} stands");
            }
            assert!(kept.join(FAILED_FILE).exists(), "{far}: no minute was kept");
            assert_eq!(rig.ask().len(), 1);
            // Inside the minute nothing is asked again: it cooled down.
            assert_eq!(main(&words(&["--cycle"])), 1, "{far}");
            assert_eq!(rig.ask().len(), 1, "{far}: asked again inside the minute");
        });
    }
}

/// The kept mint is handed out as the direct path hands out its kept
/// token: the mint is asked once and both commands read the same one.
#[test]
fn a_kept_mint_is_handed_out_and_the_port_asked_once() {
    let d = law_dir("reuse");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 1, "the mint was asked twice");
    });
}

/// (f) The read-only mark holds across the paths: a token kept writable
/// is not handed out once the instance turns read-only; it mints its own.
#[test]
fn a_kept_writable_token_is_not_handed_out_when_the_instance_turns_read_only() {
    let d = law_dir("ro-turn");
    let (rig, sock) = rig_with(vec![
        Reply::Yes("ghs_writable_a".to_string(), time::now() + 3600),
        Reply::Yes("ghs_readonly_b".to_string(), time::now() + 3600),
    ]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 1);
        std::env::set_var("TEHAS_READ_ONLY", "1");
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 2, "the writable token was handed out");
        let kept = kept_dir(&d, TokenDir::Cycle);
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            "ghs_readonly_b"
        );
        assert!(kept.join(READ_ONLY_MARK).exists());
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 2, "the read-only mint was asked twice");
    });
}

/// A cached token of the other path is handed out on neither path: the
/// upstream mints its own over a kept direct token, and the direct path
/// mints its own over a kept upstream token.
#[test]
fn a_cached_token_of_the_other_path_is_never_handed_out() {
    // Direct token kept, the instance turns upstream: the upstream mints.
    let d = law_dir("cross-up");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_direct_cached").unwrap();
        fs::write(kept.join("token.expires"), (time::now() + 3600).to_string()).unwrap();
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 1, "the direct token was handed out");
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            PLANTED
        );
    });
    // Upstream token kept, the instance turns direct: the App mints.
    let d = law_dir("cross-down");
    let (_rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        {
            let _env = Env::upstream(&d, &sock_of(&sock));
            assert_eq!(main(&words(&["--cycle"])), 0);
        }
        assert!(kept_dir(&d, TokenDir::Cycle).join(UPSTREAM_MARK).exists());
        let _env = Env::direct(&d);
        let app = app_of(&d);
        let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Session, false).unwrap();
        let kept = kept_dir(&d, TokenDir::Cycle);
        let got =
            token(&app, &kept, &kept, &narrowing, None, d.path()).expect("the App mints its own");
        assert_ne!(got, PLANTED, "the upstream token was handed out");
        assert_eq!(got, "ghs_new");
        assert_eq!(f.count(MINTED_WITH_ID.0), 1);
        assert!(
            !kept.join(UPSTREAM_MARK).exists(),
            "the mark stands on a direct token"
        );
    });
}

/// The direct mint takes the other path's mark down with the old token
/// before it writes its own: no reader on either path ever sees a token
/// beside the other path's mark, and a mark that will not go is a
/// failure that hands no token out: a token of the other path is
/// never handed out.
#[test]
fn the_direct_mint_takes_the_others_mark_down_before_its_token() {
    // A kept upstream token with its mark: the direct mint replaces the
    // token and the mark goes with it, so the direct reader hands the
    // new token and the upstream reader hands nothing.
    let d = law_dir("direct-mark");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |_f| {
        let _env = Env::direct(&d);
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_upstream_cached").unwrap();
        fs::write(kept.join("token.expires"), (time::now() + 3600).to_string()).unwrap();
        fs::write(kept.join(UPSTREAM_MARK), "1\n").unwrap();
        let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Session, false).unwrap();
        let got = token(&app, &kept, &kept, &narrowing, None, d.path()).expect("the App mints");
        assert_eq!(got, "ghs_new");
        assert!(
            !kept.join(UPSTREAM_MARK).exists(),
            "the other path's mark stands"
        );
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            "ghs_new",
            "the kept token is not the new one"
        );
        assert_eq!(
            kept_direct(&kept, time::now() + LEFT, Some(false)).as_deref(),
            Some("ghs_new"),
            "the direct reader does not hand the new token"
        );
    });
    // The mark will not go (a directory stands at its name): the mint
    // is a failure, and no token is handed out beside a foreign mark.
    let d = law_dir("direct-mark-stuck");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |_f| {
        let _env = Env::direct(&d);
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::DirBuilder::new()
            .recursive(true)
            .create(kept.join(UPSTREAM_MARK))
            .unwrap();
        let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Session, false).unwrap();
        assert_eq!(
            token(&app, &kept, &kept, &narrowing, None, d.path()),
            Err(1),
            "a token was handed out beside a mark that would not go"
        );
        assert!(
            !kept.join("token").exists(),
            "the App token was kept beside the foreign mark"
        );
    });
}

/// (g) The words of a refusal name the path and the cause and never the
/// token: every line is held to the host's helper, and an end that
/// refused names the cause alone.
#[test]
fn the_lines_name_the_path_and_the_cause_and_never_the_token() {
    let watcher = Planted;
    let line = refused_line("cycle token", "mint failed");
    assert!(
        line.contains("cycle token") && line.contains("upstream") && line.contains("mint failed")
    );
    assert!(!watcher.secret_in(line.as_bytes()), "{line}");
    let d = law_dir("words");
    let (_rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        // The mint succeeds; the token stands in the kept file alone.
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(
            fs::read_to_string(kept_dir(&d, TokenDir::Cycle).join("token"))
                .unwrap()
                .trim(),
            PLANTED
        );
        // The next end refused: its words name the cause and no secret.
        let mint = UpstreamMint::of(&env_lookup, law_resolve()).expect("an upstream");
        let err = mint.ask(&sock_of(&sock), &env_lookup, false).unwrap_err().1;
        assert!(!watcher.secret_in(err.as_bytes()), "{err}");
    });
}

/// (g) over the captured streams: the whole standard error of the
/// command, on a good ask and a refused one, is read by the host's
/// `secret_in` helper and holds no secret; the good ask prints the
/// token on its standard output alone.
#[test]
fn the_captured_error_and_every_error_text_hold_no_secret() {
    let watcher = Planted;
    // A good ask: the token on standard output, nothing secret on error.
    let d = law_dir("secret-good");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, out, err) = ask_in_child(&[]);
        assert_eq!(rc, 0);
        assert_eq!(
            child_out(&out),
            vec![PLANTED.to_string()],
            "the standard output"
        );
        assert!(!watcher.secret_in(&err), "the error of a good ask");
        assert_eq!(rig.ask().len(), 1);
        assert!(f.hits.lock().unwrap().is_empty());
    });
    // A refused session ask: the cause line, and the secret nowhere.
    let d = law_dir("secret-refused");
    let (_rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(
        Sent::Maybe,
        Cause::MintFailed,
    ))]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, _out, err) = ask_in_child(&["--session"]);
        assert_eq!(rc, 1);
        assert!(
            String::from_utf8_lossy(&err).contains("the session token was not minted"),
            "the refusal line was not said"
        );
        assert!(!watcher.secret_in(&err), "the error of a refused ask");
    });
    // Every error text the mint itself gives, held to the same helper.
    for cause in ["mint failed", "upstream down", "upstream busy"] {
        let line = refused_line("cycle token", cause);
        assert!(!watcher.secret_in(line.as_bytes()), "{line}");
    }
}

/// A refused renewal leaves the still-valid token of its own path where
/// the container reads it: what goes before the ask is only a token of
/// the other path or the other setting, and a refused mint hands out
/// nothing while it stands.
#[test]
fn a_refused_renewal_leaves_the_still_valid_upstream_token_in_place() {
    let d = law_dir("keep-valid");
    let (rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(
        Sent::No,
        Cause::MintFailed,
    ))]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_still_valid").unwrap();
        fs::write(kept.join("token.expires"), (time::now() + 500).to_string()).unwrap();
        fs::write(kept.join(UPSTREAM_MARK), "1\n").unwrap();
        assert_eq!(
            main(&words(&["--cycle"])),
            1,
            "the ask handed out a stale token"
        );
        assert_eq!(rig.ask().len(), 1, "the renewal was not asked");
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            "ghs_still_valid",
            "the still-valid token the container reads was deleted by a failed renewal"
        );
        assert!(kept.join("token.expires").exists());
        assert!(kept.join(UPSTREAM_MARK).exists());
        assert!(!kept.join(READ_ONLY_MARK).exists());
    });
}

/// A good renewal replaces that kept token atomically: the same paths,
/// the new token, and the refusal minute cleared.
#[test]
fn a_good_renewal_replaces_the_kept_upstream_token() {
    let d = law_dir("keep-good");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_still_valid").unwrap();
        fs::write(kept.join("token.expires"), (time::now() + 500).to_string()).unwrap();
        fs::write(kept.join(UPSTREAM_MARK), "1\n").unwrap();
        fs::write(kept.join(FAILED_FILE), (time::now() - 61).to_string()).unwrap();
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 1);
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            PLANTED,
            "the good mint did not replace the kept token"
        );
        assert!(kept.join("token.expires").exists());
        assert!(kept.join(UPSTREAM_MARK).exists());
        assert!(
            !kept.join(FAILED_FILE).exists(),
            "the refusal minute stands"
        );
    });
}

/// The one removal before the ask clears only what could be handed out
/// wrongly: a token of the other path (no upstream mark), or a token
/// kept under the other read-only setting.
#[test]
fn the_ask_clears_a_token_of_the_other_path_or_the_other_setting() {
    // A direct token stands: the upstream ask clears it before it asks.
    let d = law_dir("clear-other");
    let (_rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(Sent::No, Cause::Down))]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_direct").unwrap();
        fs::write(kept.join("token.expires"), (time::now() + 3600).to_string()).unwrap();
        assert_eq!(main(&words(&["--cycle"])), 1);
        assert!(
            !kept.join("token").exists(),
            "the other path's token stands"
        );
        assert!(!kept.join("token.expires").exists());
    });
    // A read-only token with the instance writable: the same clearing.
    let d = law_dir("clear-setting");
    let (_rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(Sent::No, Cause::Down))]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_readonly_old").unwrap();
        fs::write(kept.join("token.expires"), (time::now() + 3600).to_string()).unwrap();
        fs::write(kept.join(UPSTREAM_MARK), "1\n").unwrap();
        fs::write(kept.join(READ_ONLY_MARK), "1\n").unwrap();
        assert_eq!(main(&words(&["--cycle"])), 1);
        assert!(
            !kept.join("token").exists(),
            "the token of the other setting stands"
        );
        assert!(!kept.join(READ_ONLY_MARK).exists());
    });
}

/// The minute of a refused mint counts only from a time the clock has
/// reached: a stored time ahead of it (beyond a small slack), even the
/// greatest of all times, is no recent failure and blocks no mint, and
/// no addition around it can overflow.
#[test]
fn a_refusal_time_ahead_of_the_clock_is_no_recent_failure() {
    for at in [(time::now() + 3600).to_string(), i64::MAX.to_string()] {
        let d = law_dir("future-time");
        let (rig, sock) = rig_with(vec![yes()]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            let kept = kept_dir(&d, TokenDir::Cycle);
            fs::create_dir_all(&kept).unwrap();
            fs::write(kept.join(FAILED_FILE), format!("{at}\n")).unwrap();
            assert_eq!(main(&words(&["--cycle"])), 0, "a mint blocked by {at}");
            assert_eq!(rig.ask().len(), 1, "no mint was asked against {at}");
        });
    }
}

/// The same for a stored time that is no time at all: junk of any
/// shape, empty or negative, counts as no recent failure; the mint is
/// asked and the file rewritten with a real time.
#[test]
fn a_refusal_time_that_does_not_parse_is_no_recent_failure() {
    for junk in ["garbage", "", "   ", "12 34", "-1"] {
        let d = law_dir("junk-time");
        let (rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(
            Sent::No,
            Cause::MintFailed,
        ))]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            let kept = kept_dir(&d, TokenDir::Cycle);
            fs::create_dir_all(&kept).unwrap();
            fs::write(kept.join(FAILED_FILE), junk).unwrap();
            assert_eq!(main(&words(&["--cycle"])), 1, "{junk:?}");
            assert_eq!(rig.ask().len(), 1, "{junk:?}: no mint was asked");
            let said = fs::read_to_string(kept.join(FAILED_FILE)).expect("the minute is kept");
            assert!(said.trim().parse::<i64>().is_ok(), "{junk:?}: {said}");
        });
    }
}

/// The minute is written to a temporary name and moved into place: a
/// symlink planted at the name is replaced, never followed into its
/// target, and the cooldown still holds.
#[test]
fn a_refusal_time_behind_a_symlink_is_replaced_and_not_followed() {
    let d = law_dir("symlink-failed");
    let (rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(
        Sent::No,
        Cause::MintFailed,
    ))]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        let victim = d.join("victim.env");
        fs::write(&victim, "PRECIOUS=1\n").unwrap();
        std::os::unix::fs::symlink(&victim, kept.join(FAILED_FILE)).unwrap();
        assert_eq!(main(&words(&["--cycle"])), 1);
        assert_eq!(
            fs::read_to_string(&victim).unwrap(),
            "PRECIOUS=1\n",
            "the refusal time was written through the link"
        );
        let said = fs::read_to_string(kept.join(FAILED_FILE)).expect("the minute is kept");
        assert!(said.trim().parse::<i64>().is_ok(), "{said}");
        assert!(
            fs::symlink_metadata(kept.join(FAILED_FILE))
                .unwrap()
                .file_type()
                .is_file(),
            "the link stands where the minute was written"
        );
        // The minute holds with the link gone: the next ask is not made.
        assert_eq!(main(&words(&["--cycle"])), 1);
        assert_eq!(rig.ask().len(), 1, "asked again inside the minute");
    });
}

/// The minute is read as what it is and nothing else: only a regular
/// file is a recent refusal. A symlink standing at the name, though its
/// target holds the current time, is no recent failure: the ask follows
/// it never and is blocked on never, and the mint is asked.
#[test]
fn a_minute_behind_a_symlink_is_no_recent_failure() {
    let d = law_dir("symlink-read");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        let target = d.join("target.time");
        fs::write(&target, (time::now() - 5).to_string()).unwrap();
        std::os::unix::fs::symlink(&target, kept.join(FAILED_FILE)).unwrap();
        assert_eq!(
            main(&words(&["--cycle"])),
            0,
            "the ask was blocked by the link"
        );
        assert_eq!(rig.ask().len(), 1, "no mint was asked through the link");
    });
}

/// A pipe planted at the name blocks no ask: the minute is never opened
/// in a way that can wait. The ask runs in a thread of its own so a
/// blocking read fails this law by running out its time, and the law
/// frees the thread before it ends.
#[test]
fn a_fifo_at_the_minute_does_not_block_the_ask() {
    let d = law_dir("fifo-read");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(kept.join(FAILED_FILE))
            .status()
            .unwrap();
        assert!(made.success(), "the fifo could not be made");
        let (send, got) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            set_law_resolver(|_| vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))]);
            let _ = send.send(main(&words(&["--cycle"])));
        });
        let rc = match got.recv_timeout(Duration::from_secs(30)) {
            Ok(rc) => rc,
            Err(_) => {
                // Free the blocked ask so the harness can end, then fail.
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .open(kept.join(FAILED_FILE));
                panic!("the ask blocked on the fifo");
            }
        };
        assert_eq!(rc, 0, "the fifo was read as a recent failure");
        assert_eq!(rig.ask().len(), 1, "no mint was asked beside the fifo");
    });
}

/// A directory standing at the minute's name loses no cooldown: the
/// refused mint takes it down before writing its line, the minute
/// stands as a plain file, and the next ask inside the minute asks the
/// host nothing.
#[test]
fn a_directory_at_the_minute_keeps_the_cooldown() {
    let d = law_dir("dir-failed");
    let refuse = || Reply::No(Fault::Upstream(Sent::No, Cause::MintFailed));
    let (rig, sock) = rig_with(vec![refuse(), refuse()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::DirBuilder::new()
            .recursive(true)
            .create(kept.join(FAILED_FILE))
            .unwrap();
        assert_eq!(
            main(&words(&["--cycle"])),
            1,
            "the refused mint kept a token"
        );
        assert_eq!(rig.ask().len(), 1, "the mint was asked twice");
        let said = fs::read_to_string(kept.join(FAILED_FILE)).expect("the minute is kept");
        assert!(said.trim().parse::<i64>().is_ok(), "{said}");
        // The second ask inside the minute does not reach the host.
        assert_eq!(main(&words(&["--cycle"])), 1);
        assert_eq!(rig.ask().len(), 1, "asked again inside the minute");
    });
}

/// The cause the host sends back is held to the host's fixed
/// vocabulary: a word of it is said whole, and an unknown one prints
/// one fixed word, so no forged line, carriage return or escape of a
/// hostile host reaches the journal.
#[test]
fn a_cause_outside_the_host_vocabulary_prints_one_fixed_word() {
    let d = law_dir("hostile-cause");
    let sock = hostile_host("mint failed\ntehas: cycle started\u{1b}[31mX\r\n");
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, _out, err) = ask_in_child(&["--cycle"]);
        assert_eq!(rc, 1);
        let err = String::from_utf8_lossy(&err);
        assert!(
            !err.contains("cycle started"),
            "a forged line reached the journal: {err}"
        );
        assert!(
            !err.contains('\u{1b}') && !err.contains('\r'),
            "a control byte reached the journal: {err}"
        );
        assert!(err.contains("the upstream refused the mint"), "{err}");
        assert!(
            !err.contains("mint failed"),
            "the raw cause was printed: {err}"
        );
    });
    // A cause of the host's own vocabulary is said whole, unchanged.
    let d = law_dir("own-cause");
    let (_rig, sock) = rig_with(vec![Reply::No(Fault::Upstream(
        Sent::No,
        Cause::MintFailed,
    ))]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        let (rc, _out, err) = ask_in_child(&["--cycle"]);
        assert_eq!(rc, 1);
        assert!(
            String::from_utf8_lossy(&err).contains("mint failed"),
            "a host cause was not said whole"
        );
    });
}

/// Without an upstream, the direct path renews its kept token as it did
/// before the port existed: the old token stands where the container
/// reads it until the new one is moved over it. A renewal that cannot
/// keep its token hands out nothing and takes nothing away: only a
/// token of the other path, with its mark, goes before the mint.
#[test]
fn a_failed_renewal_leaves_the_still_valid_direct_token_in_place() {
    let d = law_dir("direct-keep-fails");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::direct(&d);
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_direct_old").unwrap();
        fs::write(kept.join("token.expires"), (time::now() + 300).to_string()).unwrap();
        // The renewal cannot move its first new file into place: a
        // directory stands at the name it writes.
        fs::create_dir(kept.join("token.new")).unwrap();
        let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Session, false).unwrap();
        assert_eq!(
            token(&app, &kept, &kept, &narrowing, None, d.path()),
            Err(1),
            "a token was handed out beside a failing keep"
        );
        assert!(
            kept.join("token").exists(),
            "the renewal took the still-valid token away"
        );
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            "ghs_direct_old",
            "the kept token is not the old one"
        );
        assert!(
            kept.join("token.expires").exists(),
            "the renewal took the expiry away"
        );
        assert_eq!(
            f.count(MINTED_WITH_ID.0),
            1,
            "the App did not mint the renewal"
        );
    });
}

/// A good renewal of the direct path's token never leaves the kept
/// directory without a token: the old one stands until the new one is
/// moved over it in one step. The renewal is held at its own instant
/// between the two kept files: the second one stands as a pipe the law
/// alone frees, so the law reads the kept token at the very point a
/// renewal that removed it first would have none.
#[test]
fn a_good_direct_renewal_never_leaves_the_token_file_absent() {
    let d = law_dir("direct-atomic");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |_f| {
        let _env = Env::direct(&d);
        let kept = kept_dir(&d, TokenDir::Cycle);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_direct_old").unwrap();
        fs::write(kept.join("token.expires"), (time::now() + 300).to_string()).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(kept.join("token.expires.new"))
            .status()
            .unwrap();
        assert!(made.success(), "the pipe could not be made");
        let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Session, false).unwrap();
        let dir = kept.clone();
        let pin_home = d.path().to_path_buf();
        let renewal =
            std::thread::spawn(move || token(&app, &dir, &dir, &narrowing, None, &pin_home));
        // The renewal reaches its first new file only past the point
        // where an old token could have been taken away: what the kept
        // token holds at that instant is what a reader would have seen.
        let started = Instant::now();
        while !kept.join("token.new").exists() && started.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            kept.join("token.new").exists(),
            "the renewal never reached its kept files"
        );
        let held = fs::read_to_string(kept.join("token")).ok();
        // Free the renewal to move both files into place.
        let reader = std::fs::OpenOptions::new()
            .read(true)
            .open(kept.join("token.expires.new"))
            .expect("the law frees the renewal");
        let got = renewal.join().unwrap();
        drop(reader);
        assert_eq!(
            held.as_deref(),
            Some("ghs_direct_old"),
            "the kept token was absent at the instant between the two kept files"
        );
        assert_eq!(got, Ok("ghs_new".to_string()), "the renewal failed");
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap().trim(),
            "ghs_new",
            "the good mint did not replace the kept token"
        );
    });
}

/// The two SPKI pins of a setup law's upstream, as the setting holds them.
const SETUP_PINS: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff \
                          ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

/// The whole of one setup law's run: a scratch instance whose
/// instance.env names the upstream and carries every setting the pin of
/// `tehas setup` needs, the mint host answering the cycle socket, and a
/// fake GitHub behind the API base the instance names. The laws drive
/// the real `setup::main` in a child of this test binary, so the
/// process environment of the run holds none of the upstream or App
/// settings: only the loaded instance.env does, as on a real host where
/// `libexec/setup` execs the console with the shell's environment alone.
struct SetupRun {
    d: TestDir,
    rig: Arc<Rig>,
    fake: Fake,
    /// Held for the law's length: the directory the sockets live in.
    _sock: SockDir,
    /// The model endpoint of the run, on the fake's own port: the
    /// endpoint check of `files_in` asks it once.
    endpoint: String,
    /// Where the App's child host of the direct path stands, for a run
    /// whose `check_app` reads the bot's id over the credential port.
    cred: Option<std::path::PathBuf>,
    /// The short-named root the cred host's sockets live under, taken
    /// from the file's own `SockDir`: a console socket under the law's
    /// directory can grow past the hundred eight bytes a Unix socket
    /// path holds when the test counter stands at four figures.
    credroot: Option<SockDir>,
    /// Whether the made App's setup code is spent: the child host then
    /// refuses the conversion, as the port refuses a spent code.
    spent: bool,
    /// Whether the conversion ends having sent nothing: the child host
    /// then answers the conversion as a host that could not be reached
    /// and let nothing out, as the port ends a call with no address.
    sent_no: bool,
    /// Whether the read of the App's own account fails: the child host
    /// then ends the `app` call as a site that failed, as the port ends
    /// an unreachable host.
    app_fail: bool,
    /// The credential call the child host fails: its method's word, which
    /// ask of it, counted from one, and with what: `limit`, a used-up limit
    /// until [`LIMIT_ENDS`], `failed`, a site that failed, `unread` or
    /// `refused`.
    failing: Option<(&'static str, u32, &'static str)>,
}

/// The end of a used-up limit in the setup laws, and its text.
const LIMIT_ENDS: (i64, &str) = (1_797_786_000, "2026-12-20T17:00:00Z");

impl SetupRun {
    fn new(name: &str) -> SetupRun {
        // The answering host, the socket directory known to the person's
        // commands through the file bootstrap.sh writes for them.
        SetupRun::built(name, vec![yes()], true, MINTED_WITH_ID)
    }

    /// A run whose instance names no socket directory anywhere, in the
    /// file or in the settings: no adapter host is known to this run.
    fn hostless(name: &str) -> SetupRun {
        SetupRun::built(name, Vec::new(), false, MINTED_WITH_ID)
    }

    /// The direct path, with the App kept: instance.env holds the four
    /// upstream lines for the law to take down, and the App's id among
    /// them, its key standing beside the credential file. The fake
    /// answers the App's whole check, the mint with the write
    /// permissions `check_app` holds it to.
    fn direct(name: &str, mint: (&'static str, u16, &'static str)) -> SetupRun {
        SetupRun::direct_with(name, mint, SLUG)
    }

    /// `direct`, the code host answering the App's own read with `app`.
    fn direct_with(
        name: &str,
        mint: (&'static str, u16, &'static str),
        app: (&'static str, u16, &'static str),
    ) -> SetupRun {
        let mut run = SetupRun::built_with(name, vec![yes()], true, mint, app);
        // The bot's id rides the credential port now: the App's child
        // host stands in libexec as install.sh leaves it, and the run's
        // process serves its console socket with the bot's account (the
        // law of `the_setup_run_child`). No gh answers this read.
        // The sockets of this host stand under a short root, as the
        // file's other socket hosts do: the child binds and the setup
        // run connects, and both paths must stay under the socket's
        // hundred eight bytes.
        let credroot = SockDir::new("cred");
        let cred = credroot.path.clone();
        // The real child makes a directory of its own and takes it away
        // when it ends: the stub does the same, one `c<n>` per start, so
        // the handle that lets go of its child never removes the socket
        // another child still serves.
        let c = cred.display().to_string();
        tehas_core::testing::write_exe(
            run.d.join("libexec/tehas-adapter"),
            format!(
                "#!/bin/sh\nn=0\nif [ -f '{c}/count' ]; then n=$(cat '{c}/count'); fi\nn=$((n+1))\necho \"$n\" > '{c}/count'\necho \"ready {c}/c$n\"\ncat >/dev/null\n"
            ),
        )
        .unwrap();
        // The answered key is a real one: a run that goes on answers with
        // it and then signs on the App's own road, as a host would.
        let key = fs::read(app_of(&run.d).key).unwrap();
        fs::write(run.d.join("scripted-key"), &key).unwrap();
        run.cred = Some(cred);
        run.credroot = Some(credroot);
        run
    }

    /// The whole-way run: `--new-app` on a pasted code, the instance
    /// keeping no App. The made App, the group question and the owner
    /// read all answer from the child host of `direct`; `spent` spends
    /// the setup code. The code stands in `code` for the run's standard
    /// input.
    fn new_app(name: &str, spent: bool) -> SetupRun {
        let mut run = SetupRun::direct(name, MINTED_WRITE);
        run.spent = spent;
        fs::write(run.d.join("code"), "abc123\n").unwrap();
        // The direct steps' commands, and a gh that would say its name
        // on the record if any road spoke it.
        tehas_core::testing::write_exe(
            run.d.join("stubs/gh"),
            "#!/bin/sh\necho \"gh $*\" >>\"$TEHAS_INSTANCE_DIR/stub-calls\"\nexit 0\n",
        )
        .unwrap();
        fs::create_dir_all(run.d.join("tehas/bin")).unwrap();
        tehas_core::testing::write_exe(run.d.join("tehas/bin/tehas"), "#!/bin/sh\nexit 0\n")
            .unwrap();
        // The labels' child is lent the run's pair, had from the home's
        // own token command asked bare, as install.sh leaves it
        // answering: the made run ends at the labels too, so the stub
        // gives the one line of a token the road holds it to
        // (tehas-app/tehas-factory#5237).
        tehas_core::testing::write_exe(
            run.d.join("tehas/bin/tehasbot"),
            "#!/bin/sh\necho ghs_rig_token\n",
        )
        .unwrap();
        fs::create_dir_all(run.d.join("tehas/work/.git")).unwrap();
        run
    }

    /// The made path's arguments, run on the scripted world.
    fn new_app_tail(&self) -> (i32, Vec<String>) {
        let (rc, all, _) = self.child_tail(
            " --upstream direct --force --new-app --app-owner acme --app-name widget-factory",
            &[],
        );
        (rc, all)
    }

    /// A run with an install.sh beside libexec: the file is the law's
    /// stub, which runs the real `console ids record` as the install
    /// does, writes the record's status to `install-rcs` and goes on.
    /// Whether the real install.sh goes on after that status is the law
    /// of console/tests/it/setup_first_install.rs, which runs it. The home's
    /// adapter program stands, as a release install puts it: the record
    /// asks the mint before it starts the program, so this one is never
    /// started.
    fn install_stub(name: &str, replies: Vec<Reply>) -> SetupRun {
        let run = SetupRun::built(name, replies, true, MINTED_WITH_ID);
        tehas_core::testing::write_exe(
            run.d.join("tehas/libexec/tehas-adapter"),
            "#!/bin/sh\nexit 64\n",
        )
        .unwrap();
        let exe = std::env::current_exe().unwrap().display().to_string();
        tehas_core::testing::write_exe(
            run.d.join("install.sh"),
            format!(
                "#!/bin/sh\n\
                 TEHAS_IDS_RECORD_CHILD=1 \"{exe}\" --exact github::tests::upstream_tests::the_ids_record_child --nocapture >/dev/null 2>&1\n\
                 echo $? >> \"$TEHAS_INSTANCE_DIR/install-rcs\"\n"
            ),
        )
        .unwrap();
        run
    }

    fn built(
        name: &str,
        replies: Vec<Reply>,
        has_sock: bool,
        mint: (&'static str, u16, &'static str),
    ) -> SetupRun {
        SetupRun::built_with(name, replies, has_sock, mint, SLUG)
    }

    fn built_with(
        name: &str,
        replies: Vec<Reply>,
        has_sock: bool,
        mint: (&'static str, u16, &'static str),
        app: (&'static str, u16, &'static str),
    ) -> SetupRun {
        let d = law_dir(name);
        let home = d.join("tehas");
        fs::create_dir_all(d.join("libexec")).unwrap();
        fs::create_dir_all(d.join("lib")).unwrap();
        // The run's act_as_the_app sources the platform's own script.
        fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/adapter-app.sh"),
            d.join("lib/adapter-app.sh"),
        )
        .unwrap();
        // The install the run makes, which does nothing here.
        tehas_core::testing::write_exe(d.join("install.sh"), "#!/bin/sh\nexit 0\n").unwrap();
        let stubs = d.join("stubs");
        fs::create_dir_all(&stubs).unwrap();
        // The run's git and systemctl: the pin is what the law drives, not
        // git's clone or systemd's units.
        tehas_core::testing::write_exe(stubs.join("git"), "#!/bin/sh\nexit 0\n").unwrap();
        tehas_core::testing::write_exe(
            stubs.join("systemctl"),
            "#!/bin/sh\necho \"STUB-SYSTEMCTL $*\" >> \"$TEHAS_INSTANCE_DIR/calls.log\"\nexit 0\n",
        )
        .unwrap();
        // The product checkout is there already, as install.sh leaves it:
        // the laws drive the pin and the ids, not the clone. The stub git
        // answers no rev-parse, so the fast forward leaves the checkout
        // before its fetch would ask the road.
        fs::create_dir_all(home.join("work/.git")).unwrap();
        // The store of the home, as install.sh leaves it, so the pin's
        // record is the run's own store call. It answers the pin read with
        // no record: these laws drive the ids and the App, not the pin, and
        // a store that stands but pins nothing asks nothing of the run.
        fs::create_dir_all(home.join("libexec")).unwrap();
        tehas_core::testing::write_exe(
            crate::store::program(&home),
            "#!/bin/sh\nif [ \"$1\" = project-pin ]; then echo '{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":null}'; exit 0; fi\nexit 1\n",
        )
        .unwrap();
        let made = ::store::call(
            &home,
            &[
                "init",
                "--version",
                "v0.0.0",
                "--commit",
                "0123456789abcdef0123456789abcdef01234567",
                "--instance",
                "instance",
                "--repo",
                "acme/widget",
            ],
            &mut std::io::empty(),
        );
        assert!(made.is_ok(), "{made:?}");
        let (rig, sock) = rig_with(replies);
        // The App routes answer too: were the run to enter the App,
        // GitHub would be asked and the law would see it.
        let fake = fake(&[
            app,
            INSTALLED,
            mint,
            (
                "GET /app/installations",
                200,
                r#"[{"id":77,"account":{"login":"acme"}}]"#,
            ),
            (
                "GET /installation/repositories?per_page=100&page=1",
                200,
                r#"{"repositories":[{"full_name":"acme/widget","id":123456}]}"#,
            ),
            ("GET /v1/models", 200, r#"{"data":[{"id":"m1"}]}"#),
        ]);
        // The upstream is named in the file alone: the process never sees
        // it, so the pin must read it where the load put it.
        let home_s = home.display().to_string();
        fs::write(
            d.join("instance.env"),
            format!(
                "TEHAS_REPO=acme/widget\n\
                 TEHAS_ALLOWED_LABELERS=alice\n\
                 PI_ENSEMBLE_SUBAGENT_MODEL=m1\n\
                 PI_ENSEMBLE_SUBAGENT_PROVIDER=main\n\
                 TEHAS_HOME={home_s}\n\
                 TEHAS_WORK_REPO={home_s}/work\n\
                 TEHAS_ADAPTER_API={}\n\
                 TEHAS_ADAPTER_UPSTREAM={UPSTREAM}\n\
                 TEHAS_ADAPTER_UPSTREAM_SPKI=\"{SETUP_PINS}\"\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key\n",
                fake.url,
            ),
        )
        .unwrap();
        // The socket directory is the host's word, written for the
        // login user beside the credential file, as bootstrap.sh
        // writes it and env.sh exports it: the settings name it nowhere.
        if has_sock {
            let conf = d.join(".config/tehas");
            fs::create_dir_all(&conf).unwrap();
            fs::write(
                conf.join("adapter-sock.env"),
                format!(
                    "# Written by bootstrap.sh for the instance 00000000 (/etc/tehas/instances/law).\n\
                     {}={}\n",
                    tehas_adapter_api::operator::SOCK_DIR,
                    sock_of(&sock).display(),
                ),
            )
            .unwrap();
        }
        let endpoint = format!("{}/v1", fake.url);
        SetupRun {
            d,
            rig,
            fake,
            _sock: sock,
            endpoint,
            cred: None,
            credroot: None,
            spent: false,
            sent_no: false,
            app_fail: false,
            failing: None,
        }
    }

    /// The run in a child of this test binary: its process environment
    /// holds no upstream and no App setting (what the person's shell of a
    /// factory set up through an upstream holds), `extra` names what the
    /// law adds to it. The whole of its standard output and error come
    /// back as lines.
    fn child(&self, extra: &[(&str, String)]) -> (i32, Vec<String>, Vec<String>) {
        self.child_tail("", extra)
    }

    /// The run with `tail` added to the words of its command line, for a
    /// law that names a path on it: `--upstream direct`, for one.
    fn child_tail(&self, tail: &str, extra: &[(&str, String)]) -> (i32, Vec<String>, Vec<String>) {
        let mut run = std::process::Command::new(std::env::current_exe().unwrap());
        run.args([
            "--exact",
            "github::tests::upstream_tests::the_setup_run_child",
            "--nocapture",
        ])
        .env(
            "TEHAS_SETUP_RUN",
            format!(
                "run {} 1000 /bin/bash --endpoint {} --no-build{tail}",
                self.d.join("libexec").display(),
                self.endpoint
            ),
        )
        .env("HOME", self.d.path())
        .env("TEHAS_INSTANCE_DIR", self.d.path())
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", self.d.join("stubs").display()),
        );
        if let Some(cred) = &self.cred {
            // The direct run's App asks ride this child host's socket;
            // each word it answers is recorded where the law reads it.
            run.env("TEHAS_DIRECT_CRED", cred);
            run.env("TEHAS_CRED_RECORD", self.d.join("cred-calls"));
            run.env("TEHAS_SCRIPTED_KEY_FILE", self.d.join("scripted-key"));
            if self.spent {
                run.env("TEHAS_NEW_APP_SPENT", "1");
            }
            if self.sent_no {
                run.env("TEHAS_NEW_APP_SENT_NO", "1");
            }
            if self.app_fail {
                run.env("TEHAS_DIRECT_APP_FAIL", "1");
            }
            if let Some((method, nth, end)) = self.failing {
                run.env("TEHAS_CRED_FAILING", format!("{method} {nth} {end}"));
            }
        }
        run.env_remove("TEHAS_HOME")
            .env_remove("TEHAS_REPO")
            .env_remove("TEHAS_ADAPTER_APP_ID")
            .env_remove("TEHAS_ADAPTER_APP_KEY")
            .env_remove("TEHAS_ADAPTER_UPSTREAM")
            .env_remove("TEHAS_ADAPTER_SOCK_DIR")
            .env_remove("TEHAS_READ_ONLY")
            .env_remove("TEHAS_RELEASE_REPO")
            // The fake keeps the URL of GitHub for the child: were the
            // run to enter the App, the ask would reach the fake and be
            // counted, not leave for the real API.
            .env("TEHAS_ADAPTER_API", &self.fake.url)
            .env_remove("TEHAS_BOT_LOGIN")
            .env_remove("GH_TOKEN")
            .env_remove("TEHAS_GH_TOKEN")
            .env_remove("GH_HOST")
            .env_remove("GH_CONFIG_DIR")
            // The made path reads the pasted code from standard input; the
            // other runs read nothing.
            .stdin(match self.cred {
                Some(_) if self.d.join("code").is_file() => {
                    std::process::Stdio::from(fs::File::open(self.d.join("code")).unwrap())
                }
                _ => std::process::Stdio::null(),
            });
        for (name, value) in extra {
            run.env(name, value);
        }
        let out = run.output().expect("the child runs");
        let lines = |out: &[u8]| -> Vec<String> {
            String::from_utf8_lossy(out)
                .lines()
                .filter(|l| {
                    !l.is_empty()
                        && !l.starts_with("running ")
                        && !l.starts_with("test ")
                        && !l.starts_with("test result:")
                })
                .map(str::to_string)
                .collect()
        };
        let said = lines(&out.stdout);
        let told = lines(&out.stderr);
        let mut all = said;
        all.extend(told.iter().cloned());
        (out.status.code().unwrap_or(-1), all, told)
    }
}

/// One `setup::main` in a child of this test binary, so its standard
/// output and error are the laws' to read whole and its exit status is
/// the run's own. The parent's environment rides less what the law
/// removes; the rig's sockets and the fake's port live outside either
/// process. The marker holds the run's words; without it the child test
/// is nothing.
#[test]
fn the_setup_run_child() {
    let given: Vec<String> = match std::env::var("TEHAS_SETUP_RUN") {
        Ok(w) => w.split_whitespace().map(str::to_string).collect(),
        Err(_) => return,
    };
    child_resolvers();
    // The direct run's App asks ride the credential port: the law plants
    // the adapter's program beside libexec and names the directory here,
    // and this process stands the child's console socket, answering the
    // App call with the bot's account the gh road used to echo.
    if let Ok(dir) = std::env::var("TEHAS_DIRECT_CRED") {
        // The stub names a directory of its own to each child, as the
        // real child makes one: the law's process stands a console
        // socket in each of the places a start can name, since the
        // child that ends takes its own directory with it.
        let host = std::sync::Arc::new(AppFacts {
            record: std::env::var("TEHAS_CRED_RECORD")
                .ok()
                .map(std::path::PathBuf::from),
            spent: std::env::var("TEHAS_NEW_APP_SPENT").is_ok(),
            sent_no: std::env::var("TEHAS_NEW_APP_SENT_NO").is_ok(),
            key: std::path::PathBuf::from(std::env::var("TEHAS_SCRIPTED_KEY_FILE").unwrap()),
            app_fail: std::env::var("TEHAS_DIRECT_APP_FAIL").is_ok(),
            failing: std::env::var("TEHAS_CRED_FAILING").ok(),
            asks: std::sync::Mutex::new(Vec::new()),
        });
        for n in 1..=8u32 {
            let folder = std::path::Path::new(&dir).join(format!("c{n}")).join(
                tehas_adapter_api::child::socket_folder(
                    &tehas_ports::RepoName::new("acme/widget").unwrap(),
                ),
            );
            fs::create_dir_all(&folder).unwrap();
            let socket = folder.join("console.sock");
            // A run before this one in the same law may have left the socket
            // file where its process ended: a fresh bind takes the name.
            let _ = fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let host = std::sync::Arc::clone(&host);
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { return };
                    let world = World::same_item();
                    let site = FakeSite::new(&world);
                    let desk = Desk::new(Duration::from_secs(540));
                    serve::answer_credentials(
                        stream,
                        sockets::Socket::Console,
                        &site,
                        &desk,
                        None,
                        Some(host.as_ref()),
                    );
                }
            });
        }
    }
    let rc = crate::setup::main(&given);
    let _ = std::io::Write::flush(&mut std::io::stdout());
    std::process::exit(rc as i32);
}

/// The client secret of the scripted made App: bytes of the law alone,
/// read back from the file they reach and from no line.
const SCRIPTED_SECRET: &str = "scr3t0nly0123abcd";

/// The child host's answers to the App asks: the group question says
/// yes, the conversion hands back the scripted App (its key read from
/// `key`, a real one the App's own road can then sign with), and the App
/// call carries the bot's account and the owner it is installed on. Each word is said to `record`; a
/// spent setup code answers `Forbidden`, as the port answers a spent code.
struct AppFacts {
    record: Option<std::path::PathBuf>,
    spent: bool,
    sent_no: bool,
    key: std::path::PathBuf,
    app_fail: bool,
    failing: Option<String>,
    /// The words of the calls asked so far.
    asks: std::sync::Mutex<Vec<&'static str>>,
}

impl tehas_adapter_api::credential::CredentialHost for AppFacts {
    fn credential(
        &self,
        _socket: sockets::Socket,
        method: tehas_adapter_api::credential::Method,
        _args: &tehas_adapter_api::credential::Args,
        _for_project: Option<&str>,
        _at: Option<At>,
        _desk: &Desk,
    ) -> Result<frame::Item, Outcome> {
        use std::io::Write;
        use tehas_adapter_api::credential as cred;
        let mut asks = self.asks.lock().unwrap();
        asks.push(method.word());
        let nth = asks.iter().filter(|w| **w == method.word()).count();
        drop(asks);
        let fails = self.failing.as_deref().unwrap_or_default();
        if let Some(end) = fails.strip_prefix(&format!("{} {nth} ", method.word())) {
            return Err(match end {
                "limit" => Outcome::Spent {
                    pool: tehas_ports::Pool::Calls,
                    until: At::new(LIMIT_ENDS.0),
                },
                "failed" => Outcome::Unavailable {
                    why: Passing::Server,
                    sent: Sent::Maybe,
                },
                "unread" => Outcome::Unread(tehas_ports::Unread::Inconsistent),
                _ => Outcome::Refused(tehas_ports::Refusal::ReadOnly),
            });
        }
        let (word, item) = match method {
            cred::Method::IsGroup => ("is-group", frame::Item::Bool(true)),
            cred::Method::AppMade => {
                if self.sent_no {
                    return Err(Outcome::Unavailable {
                        why: Passing::Unreachable,
                        sent: Sent::No,
                    });
                }
                if self.spent {
                    return Err(Outcome::Forbidden);
                }
                let key = fs::read_to_string(&self.key)
                    .map_err(|_| Outcome::Refused(tehas_ports::Refusal::Unsupported))?;
                let mut made = tehas_ports::AppMade::new(
                    "9".to_string(),
                    tehas_ports::Login::new("acme-factory"),
                    tehas_ports::Secret::new(key),
                );
                made.client = Some(tehas_ports::Client::new(
                    "Iv23li0123".to_string(),
                    tehas_ports::Secret::new(SCRIPTED_SECRET),
                ));
                ("app-made", cred::end_app_made(&made))
            }
            cred::Method::App => {
                if self.app_fail {
                    return Err(Outcome::Unavailable {
                        why: Passing::Server,
                        sent: Sent::No,
                    });
                }
                let mut facts = tehas_ports::AppFacts::new(
                    tehas_ports::Account::new(
                        tehas_ports::Realm::CodeHost,
                        tehas_ports::Login::new("acme-factory[bot]"),
                        tehas_ports::AccountKind::Bot,
                    ),
                    Vec::new(),
                    vec![tehas_ports::Login::new("acme")],
                );
                facts.account.id = Some(tehas_ports::AccountId::new("42"));
                facts.here = true;
                ("app", cred::end_app(&facts))
            }
            _ => return Err(Outcome::Refused(tehas_ports::Refusal::Unsupported)),
        };
        if let Some(record) = &self.record {
            let _ = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(record)
                .and_then(|mut f| writeln!(f, "{word}"));
        }
        Ok(item)
    }
}

/// The setup run's own pin, on the run's own wiring: with the upstream
/// named in instance.env and the process environment holding no upstream
/// and no App setting, `tehas setup` reaches the mint port the loaded
/// settings name, does not end 78, asks its one mint there, reads
/// GitHub behind that minted token alone, records the answered id, and
/// says nothing of a setting the App path would ask of the process.
#[test]
fn the_setup_run_with_an_upstream_named_mints_the_pin_through_the_port() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = SetupRun::new("setup-pin");
    let app = app_of(&run.d);
    let (rc, all, _) = run.child(&[
        ("TEHAS_HOME", run.d.join("tehas").display().to_string()),
        ("TEHAS_REPO", "acme/widget".to_string()),
        ("TEHAS_ADAPTER_APP_ID", "77".to_string()),
        ("TEHAS_ADAPTER_APP_KEY", app.key.display().to_string()),
    ]);
    assert_eq!(rc, 0, "the upstream setup run does not end 78: {all:?}");
    assert_eq!(
        run.rig.ask().len(),
        1,
        "the pin asked its one mint through the port"
    );
    assert_eq!(
        run.fake
            .count("GET /installation/repositories?per_page=100&page=1"),
        1,
        "GitHub was not read behind the minted token"
    );
    for route in [
        "POST /app/installations/77/access_tokens",
        "GET /app",
        "GET /repos/acme/widget/installation",
    ] {
        assert_eq!(run.fake.count(route), 0, "the App was asked: {route}");
    }
    assert!(
        all.iter()
            .any(|l| l.contains("the id of acme/widget is on record: 123456")),
        "the run recorded the answered id: {all:?}"
    );
    for line in &all {
        for asked in ["TEHAS_HOME is not set", "TEHAS_ADAPTER_APP_ID is not set"] {
            assert!(!line.contains(asked), "the run asked the App path: {line}");
        }
    }
}

/// A kept App beside the upstream, as the App-era shell leaves it: the
/// process environment exports TEHAS_HOME, TEHAS_REPO, the App ID and a
/// readable key, while the upstream stands in instance.env alone. The
/// run still asks its one mint through the port and never the App: the
/// pin cannot fall back into an App mint because it reads what the
/// process was handed.
#[test]
fn the_setup_run_never_mints_the_pin_through_a_kept_app() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = SetupRun::new("setup-pin-kept-app");
    let app = app_of(&run.d);
    let (rc, all, _) = run.child(&[
        ("TEHAS_HOME", run.d.join("tehas").display().to_string()),
        ("TEHAS_REPO", "acme/widget".to_string()),
        ("TEHAS_ADAPTER_APP_ID", "77".to_string()),
        ("TEHAS_ADAPTER_APP_KEY", app.key.display().to_string()),
    ]);
    assert_eq!(rc, 0, "the kept App does not stop the run: {all:?}");
    assert_eq!(
        run.rig.ask().len(),
        1,
        "the pin asked its one mint through the port"
    );
    assert_eq!(
        run.fake.count("POST /app/installations/77/access_tokens"),
        0,
        "the pin minted through the kept App"
    );
    assert_eq!(
        run.fake.count("GET /repos/acme/widget/installation"),
        0,
        "the pin read the installation through the kept App"
    );
    assert!(
        all.iter()
            .any(|l| l.contains("the id of acme/widget is on record: 123456")),
        "the run recorded the answered id: {all:?}"
    );
}

/// A setup with an upstream named, no socket directory in the settings
/// and no file beside the credential file: no adapter host answers. The
/// run ends 0, says in true words that the project pin and the ids come
/// with the first update, mints nothing through the port, enters no App
/// route, and leaves no refusal minute behind: a host never reached is
/// no refusal of the port.
#[test]
fn the_setup_run_defers_the_pin_to_the_first_update_when_no_adapter_host_answers() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = SetupRun::hostless("setup-pin-deferred");
    let app = app_of(&run.d);
    let (rc, all, _) = run.child(&[
        ("TEHAS_ADAPTER_APP_ID", "77".to_string()),
        ("TEHAS_ADAPTER_APP_KEY", app.key.display().to_string()),
    ]);
    assert_eq!(rc, 0, "no adapter host does not stop the setup: {all:?}");
    assert_eq!(
        run.rig.ask().len(),
        0,
        "no mint was asked with no host known"
    );
    assert!(
        all.iter()
            .any(|l| l.contains("first update") && l.contains("project pin") && l.contains("ids")),
        "the run says the pin and the ids come with the first update: {all:?}"
    );
    assert!(
        !all.iter().any(|l| l.contains("nothing was recorded")),
        "the deferral is no failed record: {all:?}"
    );
    for route in [
        "POST /app/installations/77/access_tokens",
        "GET /app",
        "GET /repos/acme/widget/installation",
    ] {
        assert_eq!(run.fake.count(route), 0, "the App was asked: {route}");
    }
    let kept = Home::new(run.d.join("tehas")).token_dir(TokenDir::Cycle);
    assert!(
        !kept.join(FAILED_FILE).exists(),
        "a host never reached wrote no refusal minute"
    );
}

/// A socket directory that is set but empty is a settings fault, not a
/// host that may yet answer: the run stops with 78, its line names the
/// setting, and it says no deferral word. Only no directory known at
/// all (unset, no socket file) or a failed connect is "no adapter host
/// yet", the deferral of the law above.
#[test]
fn the_setup_run_stops_at_78_when_the_socket_directory_is_set_but_empty() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = SetupRun::hostless("setup-sock-empty");
    let app = app_of(&run.d);
    let (rc, all, _) = run.child(&[
        ("TEHAS_ADAPTER_APP_ID", "77".to_string()),
        ("TEHAS_ADAPTER_APP_KEY", app.key.display().to_string()),
        ("TEHAS_ADAPTER_SOCK_DIR", String::new()),
    ]);
    assert_eq!(
        rc, 78,
        "an empty socket directory is a settings stop: {all:?}"
    );
    assert!(
        all.iter().any(|l| l.contains("TEHAS_ADAPTER_SOCK_DIR")),
        "the stop names the setting: {all:?}"
    );
    assert!(
        !all.iter()
            .any(|l| l.contains("recorded at the first update")),
        "a bad setting is no deferral of the pin: {all:?}"
    );
}

/// The mint answer `check_app` holds the direct path to: the token with
/// its three write permissions, as GitHub answers an installation that
/// may write.
const MINTED_WRITE: (&str, u16, &str) = (
    "POST /app/installations/77/access_tokens",
    201,
    r#"{"token":"ghs_new","expires_at":"2099-01-01T00:00:00Z","permissions":{"contents":"write","issues":"write","pull_requests":"write"},"repositories":[{"id":123456,"full_name":"acme/widget"}]}"#,
);

/// A setup run with `--upstream direct` takes the kept upstream lines
/// out of instance.env: the file holds `TEHAS_ADAPTER_UPSTREAM=direct`
/// and none of the three companions an earlier upstream run left, and
/// every other line stands as it was. The kept values answer nothing
/// after `direct`, as `kept_upstream` says; the lines going out is what
/// makes that true on the next run too.
#[test]
fn the_direct_setup_run_takes_the_three_upstream_lines_out_of_instance_env() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = SetupRun::direct("setup-direct-lines", MINTED_WRITE);
    let app = app_of(&run.d);
    // The App stands as instance.env keeps it, its key beside the
    // credential file: `--upstream direct` is the App path.
    let inst = run.d.join("instance.env");
    let before = format!(
        "{}\nTEHAS_ADAPTER_APP_ID=5\n",
        fs::read_to_string(&inst).unwrap()
    );
    fs::write(&inst, &before).unwrap();
    let conf = run.d.join(".config/tehas");
    fs::create_dir_all(&conf).unwrap();
    fs::copy(&app.key, conf.join("adapter-app.pem")).unwrap();
    // The direct steps' commands, as install.sh leaves them: the labels
    // and the token check stand, the product clone is there already. The
    // bot's id rides the credential port now (`SetupRun::direct` stands
    // the child host); no gh answers this read.
    tehas_core::testing::write_exe(run.d.join("stubs/gh"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::create_dir_all(run.d.join("tehas/bin")).unwrap();
    tehas_core::testing::write_exe(run.d.join("tehas/bin/tehas"), "#!/bin/sh\nexit 0\n").unwrap();
    // The labels' child is lent the run's pair, had from the home's own
    // token command asked bare, as install.sh leaves it answering: the
    // run goes on to the labels, so the stub gives the one line of a
    // token the road holds it to (tehas-app/tehas-factory#5237).
    tehas_core::testing::write_exe(
        run.d.join("tehas/bin/tehasbot"),
        "#!/bin/sh\necho ghs_rig_token\n",
    )
    .unwrap();
    fs::create_dir_all(run.d.join("tehas/work/.git")).unwrap();
    // The switch takes --force, as any change of a kept value does; the
    // law of the three lines going out is this run's, force or not.
    let (rc, all, _) = run.child_tail(" --upstream direct --force", &[]);
    assert_eq!(rc, 0, "the direct setup run goes on: {all:?}");
    assert!(
        run.fake.count(SLUG.0) > 0,
        "the direct run acted as the App: {all:?}"
    );
    let after = fs::read_to_string(&inst).unwrap();
    assert!(
        after.lines().any(|l| l == "TEHAS_ADAPTER_UPSTREAM=direct"),
        "the file says direct: {after}"
    );
    for name in [
        "TEHAS_ADAPTER_UPSTREAM_SPKI",
        "TEHAS_ADAPTER_UPSTREAM_CERT",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
    ] {
        assert!(
            !after.lines().any(|l| l.starts_with(&format!("{name}="))),
            "direct took {name} out of instance.env: {after}"
        );
    }
    for line in before
        .lines()
        .filter(|l| !l.starts_with("TEHAS_ADAPTER_UPSTREAM") && !l.is_empty())
    {
        assert!(
            after.lines().any(|a| a == line),
            "the line {line} stands unchanged: {after}"
        );
    }
    // The same switch on a file whose last line holds no newline: it
    // names none of the three companions, so no line goes, nothing is
    // said about them, and every byte of the file stands as it was.
    // CRLF endings go past the law's reach on this seam: the settings
    // load reads the file through a shell and stops the run with 78 on
    // such a file before any line is taken; the bytes the remover keeps
    // are the law of the remover's own in the unit test beside it.
    let quiet = fs::read_to_string(&inst)
        .unwrap()
        .trim_end_matches(['\r', '\n'])
        .to_string();
    fs::write(&inst, &quiet).unwrap();
    let (rc, all, _) = run.child_tail(" --upstream direct --force", &[]);
    assert_eq!(
        rc, 0,
        "the direct run goes on over other line ends: {all:?}"
    );
    assert_eq!(
        fs::read_to_string(&inst).unwrap(),
        quiet,
        "a file holding none of the three names keeps every byte"
    );
    for name in [
        "TEHAS_ADAPTER_UPSTREAM_SPKI",
        "TEHAS_ADAPTER_UPSTREAM_CERT",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
    ] {
        assert!(
            !all.iter()
                .any(|l| l.contains(name) && l.contains("taken out")),
            "no line of {name} went, so none is said: {all:?}"
        );
    }
    // A shell that sources the file reads `export` followed by a tab as
    // an assignment too: such a line of a companion goes out with the
    // run, as the plain one did above.
    let mut tabbed = fs::read_to_string(&inst).unwrap();
    if !tabbed.ends_with('\n') {
        tabbed.push('\n');
    }
    tabbed.push_str(&format!(
        "export\tTEHAS_ADAPTER_UPSTREAM_SPKI=\"{SETUP_PINS}\"\n"
    ));
    fs::write(&inst, &tabbed).unwrap();
    let (rc, all, _) = run.child_tail(" --upstream direct --force", &[]);
    assert_eq!(
        rc, 0,
        "the direct run goes on over a tabbed export: {all:?}"
    );
    let after = fs::read_to_string(&inst).unwrap();
    assert!(
        !after
            .lines()
            .any(|l| l.contains("TEHAS_ADAPTER_UPSTREAM_SPKI")),
        "the run took the tabbed export of the companion out: {after}"
    );
    assert!(
        all.iter()
            .any(|l| l.contains("TEHAS_ADAPTER_UPSTREAM_SPKI") && l.contains("taken out")),
        "the going of the tabbed line is said: {all:?}"
    );
}

/// The whole-way law: `tehas setup --new-app` from the program main, on
/// the scripted world. The group question, the conversion, the wait for
/// the installation and the owner read all ride the credential port: the answered key and the client
/// stand at mode 600 with the answered bytes, the instance holds the ID,
/// the port answered its three calls, and the roads behind them started
/// nothing: no `gh`, no conversion, no user read.
#[test]
fn the_new_app_made_through_the_port_never_touches_gh_or_the_curl_roads() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = SetupRun::new_app("new-app-port", false);
    let (rc, all) = run.new_app_tail();
    assert_eq!(rc, 0, "the new-app run goes on: {all:?}");
    // The key and the client secret stand in no output of the run that
    // succeeds: the answered bytes reach their files of 600 and no line
    // of the run, however the run ends its telling.
    let said = all.join("\n");
    let key = String::from_utf8_lossy(&fs::read(run.d.join("scripted-key")).unwrap()).into_owned();
    let body = key
        .lines()
        .find(|l| !l.is_empty() && !l.starts_with("-----"))
        .expect("the answered key carries a body line")
        .to_string();
    assert!(
        !said.contains(SCRIPTED_SECRET),
        "the client secret of the made app is said: {said}"
    );
    assert!(
        !said.contains("PRIVATE KEY") && !said.contains(&body),
        "a byte of the made app's key is said: {said}"
    );
    let conf = run.d.join(".config/tehas");
    let key = conf.join("adapter-app.pem");
    assert_eq!(
        fs::read(&key).unwrap(),
        fs::read(run.d.join("scripted-key")).unwrap(),
        "the answered key stands in its file"
    );
    assert_eq!(
        fs::metadata(&key).unwrap().permissions().mode() & 0o777,
        0o600
    );
    for name in [
        tehas_core::plugin::CLIENT_ID_FILE,
        tehas_core::plugin::CLIENT_SECRET_FILE,
    ] {
        assert_eq!(
            fs::metadata(conf.join(name)).unwrap().permissions().mode() & 0o777,
            0o600,
            "{name}"
        );
    }
    assert_eq!(
        fs::read_to_string(run.d.join("cred-calls"))
            .unwrap()
            .lines()
            .count(),
        4,
        "the group question, the conversion, the wait for the installation and the owner read rode the port"
    );
    let record = fs::read_to_string(run.d.join("stub-calls")).unwrap_or_default();
    assert!(
        !record.contains("gh "),
        "gh was spoken on the record: {record}"
    );
    assert_eq!(
        run.fake.count("POST /app-manifests/abc123/conversions"),
        0,
        "the curl road made the app"
    );
    assert_eq!(
        run.fake.count("GET /users/acme"),
        0,
        "the curl road asked the group"
    );
    assert!(fs::read_to_string(run.d.join("instance.env"))
        .unwrap()
        .contains("TEHAS_ADAPTER_APP_ID=9"));
}

/// The refused conversion names the fault and answers no byte of the
/// key: a spent setup code ends the run with the port's own word, no key
/// stands anywhere, and no byte of it is said or kept.
#[test]
fn a_refused_conversion_names_the_fault_and_no_byte_of_the_key() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = SetupRun::new_app("new-app-refused", true);
    let (rc, all) = run.new_app_tail();
    let said = all.join("\n");
    assert_eq!(rc, 1, "the refused conversion stops the run: {said}");
    assert!(
        said.contains("the adapter did not answer the making of the app from the code")
            && said.contains("this actor may not do this"),
        "the fault is named: {said}"
    );
    // The code is spent whatever came back, and the app may stand: the
    // words say so and turn the person to the kept way, never to a
    // second --new-app over a spent code.
    assert!(
        said.contains("the app may stand")
            && said.contains("make a private key for it")
            && said.contains("--app-id <id> --app-key-file <key>"),
        "the spent code is told with the way on: {said}"
    );
    assert!(
        !said.contains("run tehas setup --new-app again"),
        "a spent code is never an advice to make a second app: {said}"
    );
    // The refusal is the site's answer for a code spent and a code never
    // taken alike: the words tell the two apart and send the second one
    // to make the app again, which is what a code that was never taken
    // asks for (tehas-app/tehas-factory#5240).
    assert!(
        said.contains("spent or was never taken") && said.contains("make the app again"),
        "both readings of the refusal are given a way on: {said}"
    );
    assert!(
        !said.contains("PRIVATE KEY") && !said.contains(&SCRIPTED_SECRET[..6]),
        "no byte of the key or the secret is said: {said}"
    );
    assert!(!run.d.join(".config/tehas/adapter-app.pem").exists());
    assert!(
        !fs::read_to_string(run.d.join("instance.env"))
            .unwrap()
            .contains("TEHAS_ADAPTER_APP_ID"),
        "no app was kept"
    );
}

/// An end that sent nothing is told as silence, not as a spent code:
/// the words say nothing left, keep the code unspent, and send the run
/// to mend the reach and go again with a fresh link (tehas-app/tehas-factory#5240).
#[test]
fn a_conversion_that_sent_nothing_says_the_code_may_live() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let mut run = SetupRun::new_app("new-app-sent-no", false);
    run.sent_no = true;
    let (rc, all) = run.new_app_tail();
    let said = all.join("\n");
    assert_eq!(
        rc, 1,
        "a conversion that sent nothing stops the run: {said}"
    );
    assert!(
        said.contains("nothing left this host") && said.contains("the code is not spent"),
        "the silent end is told as silence: {said}"
    );
    assert!(
        said.contains("fresh link"),
        "the way on is a fresh link while the code lives its hour: {said}"
    );
    assert!(
        !said.contains("it is spent now"),
        "a request that never left is never called spent: {said}"
    );
}

/// A used-up limit is told as one, with the time it ends, at each question
/// `--new-app` asks: no word of the clock, none of a spent code, and the
/// way on after that time.
#[test]
fn a_used_up_limit_is_told_with_its_time_at_every_question_of_a_new_app() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    for (method, nth, name, words) in [
        (
            "is-group",
            1,
            "limit-group",
            "nothing was written; run tehas setup again after that time",
        ),
        (
            "app-made",
            1,
            "limit-made",
            "run tehas setup --new-app after that time",
        ),
        (
            "app",
            1,
            "limit-wait",
            "run tehas setup again after that time",
        ),
        (
            "app",
            2,
            "limit-check",
            "the app's ID and key are written; run tehas setup again after that time",
        ),
    ] {
        let mut run = SetupRun::new_app(name, false);
        run.failing = Some((method, nth, "limit"));
        let (rc, all) = run.new_app_tail();
        let said = all.join("\n");
        assert_eq!(rc, 1, "{method}: {said}");
        let limit = format!("used up until {}", LIMIT_ENDS.1);
        assert_eq!(said.matches(&limit).count(), 1, "{method}: {said}");
        assert!(said.contains(words), "{method}: {said}");
        for wrong in ["clock", "it is spent now", "until later", "fix that"] {
            assert!(!said.contains(wrong), "{method} says {wrong}: {said}");
        }
    }
}

/// A site that failed, an answer that could not be read and a refusal, which
/// may have sent nothing: none says that the code is spent, so setup says that
/// it is not known, and gives the way on for both.
#[test]
fn a_conversion_with_no_clear_answer_does_not_call_the_code_spent() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    for (end, name) in [
        ("failed", "made-failed"),
        ("unread", "made-unread"),
        ("refused", "made-refused"),
    ] {
        let mut run = SetupRun::new_app(name, false);
        run.failing = Some(("app-made", 1, end));
        let (rc, all) = run.new_app_tail();
        let said = all.join("\n");
        assert_eq!(rc, 1, "{end}: {said}");
        for words in [
            "whether the code is spent is not known",
            "run tehas setup --new-app again and paste the code itself",
            "the app may stand",
        ] {
            assert!(said.contains(words), "{end}, {words}: {said}");
        }
        assert!(!said.contains("it is spent now"), "{end}: {said}");
    }
}

/// check_app tells its cause: where the credential port ends the read
/// of the App's own account as a failed site, the direct run stops with
/// the port's own word in its line, naming the read that failed. The
/// end of the call is never dropped and the run never goes on as if the
/// App had answered (tehas-app/tehas-factory#5240).
#[test]
fn the_direct_run_names_the_cause_when_the_app_account_read_fails() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let mut run = SetupRun::direct("app-read-fail", MINTED_WRITE);
    run.app_fail = true;
    let app = app_of(&run.d);
    // The App stands as a kept run leaves it: the read that fails is
    // the one the direct path owes the port, after the install check.
    let inst = run.d.join("instance.env");
    let before = format!(
        "{}\nTEHAS_ADAPTER_APP_ID=5\n",
        fs::read_to_string(&inst).unwrap()
    );
    fs::write(&inst, &before).unwrap();
    let conf = run.d.join(".config/tehas");
    fs::create_dir_all(&conf).unwrap();
    fs::copy(&app.key, conf.join("adapter-app.pem")).unwrap();
    tehas_core::testing::write_exe(run.d.join("stubs/gh"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::create_dir_all(run.d.join("tehas/bin")).unwrap();
    tehas_core::testing::write_exe(run.d.join("tehas/bin/tehas"), "#!/bin/sh\nexit 0\n").unwrap();
    tehas_core::testing::write_exe(run.d.join("tehas/bin/tehasbot"), "#!/bin/sh\nexit 0\n")
        .unwrap();
    fs::create_dir_all(run.d.join("tehas/work/.git")).unwrap();
    let (rc, all, _) = run.child_tail(" --upstream direct --force", &[]);
    assert_ne!(rc, 0, "a failed App read is not ok: {all:?}");
    let said = all.join("\n");
    assert!(
        said.contains("the adapter did not give the ID of") && said.contains("the site failed"),
        "the run tells the port's cause for the failed read: {said}"
    );
}

/// The secret the client laws give: it is in no line of any run.
const GIVEN_SECRET: &str = "5ec2e7a1b0c94d3f8e6a7b5c1d2f3e4a5b6c7d8e";

/// A run that is given a client on the direct path: the App 5 is kept with
/// its key, and `old` is the pair that stood before.
struct ClientRun {
    run: SetupRun,
    before: String,
}

impl ClientRun {
    fn new(
        name: &str,
        app: (&'static str, u16, &'static str),
        old: Option<(&str, &str)>,
    ) -> ClientRun {
        let run = SetupRun::direct_with(name, MINTED_WRITE, app);
        let inst = run.d.join("instance.env");
        let before = format!(
            "{}TEHAS_ADAPTER_APP_ID=5\n",
            fs::read_to_string(&inst).unwrap()
        );
        fs::write(&inst, &before).unwrap();
        let conf = run.d.join(".config/tehas");
        fs::create_dir_all(&conf).unwrap();
        fs::copy(app_of(&run.d).key, conf.join("adapter-app.pem")).unwrap();
        if let Some((id, secret)) = old {
            fs::write(conf.join(tehas_core::plugin::CLIENT_ID_FILE), id).unwrap();
            fs::write(conf.join(tehas_core::plugin::CLIENT_SECRET_FILE), secret).unwrap();
        }
        let bin = run.d.join("tehas/bin");
        fs::create_dir_all(&bin).unwrap();
        tehas_core::testing::write_exe(bin.join("tehas"), "#!/bin/sh\nexit 0\n").unwrap();
        tehas_core::testing::write_exe(bin.join("tehasbot"), "#!/bin/sh\necho rig_token\n")
            .unwrap();
        ClientRun { run, before }
    }

    /// The run with `id` and the secret given, and all it said: the secret
    /// is in no line of it.
    fn given(&self, id: &str, tail: &str) -> (i32, String) {
        self.given_plain(id, &format!("{tail} --force"))
    }

    /// `given` without --force.
    fn given_plain(&self, id: &str, tail: &str) -> (i32, String) {
        self.given_pair(id, GIVEN_SECRET, tail)
    }

    /// The run with `id` and `secret` given as they are.
    fn given_pair(&self, id: &str, secret: &str, tail: &str) -> (i32, String) {
        let file = self.run.d.join("given-secret");
        fs::write(&file, format!("{secret}\n")).unwrap();
        let (rc, all, _) = self.run.child_tail(
            &format!(
                "{tail} --app-client-id {id} --app-secret-file {}",
                file.display()
            ),
            &[],
        );
        let said = all.join("\n");
        assert!(!said.contains(secret), "the secret is said: {said}");
        (rc, said)
    }

    /// The pair that stands: the id and the secret.
    fn pair(&self) -> (Option<String>, Option<String>) {
        let conf = self.run.d.join(".config/tehas");
        let one = |name: &str| fs::read_to_string(conf.join(name)).ok();
        (
            one(tehas_core::plugin::CLIENT_ID_FILE),
            one(tehas_core::plugin::CLIENT_SECRET_FILE),
        )
    }

    fn settings(&self) -> String {
        fs::read_to_string(self.run.d.join("instance.env")).unwrap()
    }

    /// The names of the files under the run's home that hold `value`, but
    /// the law's own secret file and its record of the arguments.
    fn files_with(&self, value: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut dirs = vec![self.run.d.path().to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    dirs.push(entry.path());
                } else if kind.is_file()
                    && !["given-secret", "args-seen"].contains(&name.as_str())
                    && String::from_utf8_lossy(&fs::read(entry.path()).unwrap()).contains(value)
                {
                    found.push(name);
                }
            }
        }
        found
    }
}

/// The pair as `tehas setup` writes it.
fn kept(id: &str) -> (Option<String>, Option<String>) {
    (Some(format!("{id}\n")), Some(format!("{GIVEN_SECRET}\n")))
}

const DIRECT: &str = " --upstream direct";
const APP_IV23: (&str, u16, &str) = (
    SLUG.0,
    200,
    r#"{"id":5,"slug":"acme-factory","client_id":"Iv23liAbCdEfGhIjKlMn"}"#,
);
const APP_IV1: (&str, u16, &str) = (
    SLUG.0,
    200,
    r#"{"id":5,"slug":"acme-factory","client_id":"Iv1.0123456789abcdef"}"#,
);

/// A client id of another App is refused with 78, though --force is given:
/// the words name it, the App and the App's own client id, and nothing is
/// written: the settings and the pair of before stand byte for byte
/// (tehas-app/tehas-factory#5748).
#[test]
fn a_client_of_another_app_is_refused_by_name_and_nothing_is_kept() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let old = ("Iv23liAbCdEfGhIjKlMn", "the-old-secret");
    for (name, app, own, old) in [
        ("client-other", APP_IV23, "Iv23liAbCdEfGhIjKlMn", None),
        (
            "client-other-old",
            APP_IV23,
            "Iv23liAbCdEfGhIjKlMn",
            Some(old),
        ),
        ("client-other-iv1", APP_IV1, "Iv1.0123456789abcdef", None),
    ] {
        let law = ClientRun::new(name, app, old);
        let (rc, said) = law.given("Iv23liZyXwVuTsRqPoNm", DIRECT);
        assert_eq!(rc, 78, "{name}: {said}");
        for word in [
            "Iv23liZyXwVuTsRqPoNm",
            "acme-factory",
            "ID 5",
            own,
            "another app",
            "nothing was written",
        ] {
            assert!(said.contains(word), "{name}: {word} is missing: {said}");
        }
        assert_eq!(
            law.pair(),
            (
                old.map(|(id, _)| id.to_string()),
                old.map(|(_, secret)| secret.to_string())
            ),
            "{name}: the pair of before is touched"
        );
        assert_eq!(law.settings(), law.before, "{name}: a setting was written");
    }
}

/// The App's own client is kept, in both forms of the ids, on the one read
/// of the App the run makes anyway. An id that differs in letter case alone
/// is the App's, kept as the App spells it, which is what the sign-in sends.
#[test]
fn the_client_of_the_app_is_kept_as_the_app_spells_it() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let (iv23, iv1) = ("Iv23liAbCdEfGhIjKlMn", "Iv1.0123456789abcdef");
    for (name, app, given, own) in [
        ("client-iv23", APP_IV23, iv23, iv23),
        ("client-iv1", APP_IV1, iv1, iv1),
        ("client-case", APP_IV1, "IV1.0123456789ABCDEF", iv1),
    ] {
        let law = ClientRun::new(name, app, None);
        let (rc, said) = law.given(given, DIRECT);
        assert_eq!(rc, 0, "{name}: {said}");
        assert_eq!(law.pair(), kept(own), "{name}");
        assert!(!said.contains("not checked"), "{name}: {said}");
        assert_eq!(
            said.contains("as the app acme-factory spells it"),
            given != own,
            "{name}: {said}"
        );
        assert_eq!(law.run.fake.count(SLUG.0), 1, "{name}");
    }
}

/// Where the App's answer names no client id that can be read, the pair is
/// kept, and a line says that it was not checked and why.
#[test]
fn a_client_the_apps_answer_does_not_settle_is_kept_and_said_unchecked() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let (none, unread) = ("names no client id", "cannot be read as one");
    for (name, answer, why) in [
        ("client-no-field", r#"{"slug":"acme-factory"}"#, none),
        (
            "client-null",
            r#"{"slug":"acme-factory","client_id":null}"#,
            none,
        ),
        (
            "client-no-word",
            r#"{"slug":"acme-factory","client_id":"a b"}"#,
            unread,
        ),
        (
            "client-empty",
            r#"{"slug":"acme-factory","client_id":""}"#,
            unread,
        ),
        (
            "client-number",
            r#"{"slug":"acme-factory","client_id":7}"#,
            unread,
        ),
    ] {
        let law = ClientRun::new(name, (SLUG.0, 200, answer), None);
        let (rc, said) = law.given("Iv23liZyXwVuTsRqPoNm", DIRECT);
        assert_eq!(rc, 0, "{name}: {said}");
        assert_eq!(law.pair(), kept("Iv23liZyXwVuTsRqPoNm"), "{name}");
        assert!(
            said.contains("was not checked") && said.contains(why),
            "{name}: {said}"
        );
    }
}

/// With an upstream named the industry holds the App: the App a direct run
/// left in instance.env is not asked, for the sign-in is not its. The pair
/// is kept, and the line says why it was not checked.
#[test]
fn a_client_given_beside_an_upstream_is_kept_and_said_unchecked() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let law = ClientRun::new("client-upstream", APP_IV23, None);
    let (rc, said) = law.given("Iv23liZyXwVuTsRqPoNm", "");
    assert_eq!(rc, 0, "{said}");
    assert_eq!(law.pair(), kept("Iv23liZyXwVuTsRqPoNm"));
    assert!(
        said.contains("was not checked") && said.contains("upstream"),
        "{said}"
    );
    assert_eq!(law.run.fake.count(SLUG.0), 0, "the App was asked");
}

/// A code host that does not answer the App's read ends the run as it did
/// before, with 1 and nothing written: that is no word on the client.
#[test]
fn a_failed_read_of_the_app_does_not_blame_the_client() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let law = ClientRun::new("client-down", (SLUG.0, 502, ""), None);
    let (rc, said) = law.given("Iv23liZyXwVuTsRqPoNm", DIRECT);
    assert_eq!(rc, 1, "{said}");
    assert!(!said.contains("another app"), "{said}");
    assert_eq!(law.pair(), (None, None));
    assert_eq!(law.settings(), law.before);
}

/// The values that are no client id, whatever holds the App: the given
/// secret, in any letter case, a value that holds it or is a part of it, and
/// one in the form of a client secret. Each is refused with 78 before
/// anything is asked or written, and stands in no line and in no file.
#[test]
fn an_entry_that_is_no_client_id_is_refused_before_anything_is_asked() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let other = "fedcba9876543210fedcba9876543210fedcba98";
    let (upper, holds) = (
        GIVEN_SECRET.to_uppercase(),
        format!("Iv1.0123456789abcdef:{GIVEN_SECRET}"),
    );
    let none = (SLUG.0, 200, r#"{"slug":"acme-factory"}"#);
    for (name, tail, app) in [
        ("no-id-upstream", "", APP_IV23),
        ("no-id-unnamed", DIRECT, none),
        ("no-id-direct", DIRECT, APP_IV23),
    ] {
        for entry in [
            GIVEN_SECRET,
            &upper,
            &holds,
            &GIVEN_SECRET[..30],
            other,
            &other.to_uppercase(),
        ] {
            let law = ClientRun::new(name, app, None);
            let (rc, said) = law.given(entry, tail);
            assert_eq!(rc, 78, "{name}: {said}");
            assert!(said.contains("--app-client-id"), "{name}: {said}");
            assert!(said.contains("not shown"), "{name}: {said}");
            assert!(!said.contains(entry), "{name}: the entry is said: {said}");
            assert_eq!(law.pair(), (None, None), "{name}");
            assert_eq!(law.settings(), law.before, "{name}");
            assert_eq!(law.run.fake.count("GET /v1/models"), 0, "{name}");
            assert_eq!(law.run.fake.count(SLUG.0), 0, "{name}");
            assert_eq!(law.files_with(entry), Vec::<String>::new(), "{name}");
        }
    }
}

/// A client secret that has the form of a client id is refused with 78 on
/// every road before anything is asked or written, whatever the id is, and
/// neither value stands in a line or a file.
#[test]
fn a_client_secret_in_the_form_of_a_client_id_is_refused() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let none = (SLUG.0, 200, r#"{"slug":"acme-factory"}"#);
    for (name, tail, app) in [
        ("id-form-upstream", "", APP_IV23),
        ("id-form-unnamed", DIRECT, none),
        ("id-form-direct", DIRECT, APP_IV23),
    ] {
        for secret in [
            "Iv23liAbCdEfGhIjKlMn",
            "Iv1.0123456789abcdef",
            "Ov23liAbCdEfGhIjKlMn",
            "9f3b1c7d2e8a4056b1d3",
        ] {
            let id = "a-word_of.no~known-form";
            let law = ClientRun::new(name, app, None);
            let (rc, said) = law.given_pair(id, secret, &format!("{tail} --force"));
            assert_eq!(rc, 78, "{name}: {said}");
            assert!(said.contains("--app-secret-file"), "{name}: {said}");
            assert!(said.contains("not shown"), "{name}: {said}");
            assert!(!said.contains(id), "{name}: {said}");
            assert_eq!(law.pair(), (None, None), "{name}");
            assert_eq!(law.settings(), law.before, "{name}");
            assert_eq!(law.run.fake.count("GET /v1/models"), 0, "{name}");
            assert_eq!(law.run.fake.count(SLUG.0), 0, "{name}");
            for value in [id, secret] {
                assert_eq!(law.files_with(value), Vec::<String>::new(), "{name}");
            }
        }
    }
}

/// An id in no known form that is not the App's is refused, and its value
/// is not shown, also where the App's own id is the longer one.
#[test]
fn an_entry_in_no_known_form_is_refused_and_not_shown() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let long = (
        SLUG.0,
        200,
        r#"{"slug":"acme-factory","client_id":"Iv23liAbCdEfGhIjKlMn-and-as-long-as-a-code-host-may-make-it"}"#,
    );
    let law = ClientRun::new("client-no-form", long, None);
    let (rc, said) = law.given("a-word_of.no~known-form-at-all", DIRECT);
    assert_eq!(rc, 78, "{said}");
    assert!(said.contains("not shown"), "{said}");
    assert!(!said.contains("a-word_of"), "{said}");
    assert_eq!(law.pair(), (None, None));
}

/// The value given is in no argument of a program the run starts.
#[test]
fn the_client_given_is_in_no_argument_of_a_program() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let law = ClientRun::new("client-args", APP_IV23, None);
    let seen = law.run.d.join("args-seen");
    // The programs of the run's PATH and home, each told to leave its
    // arguments and environment first.
    let stubs = law.run.d.join("stubs");
    for real in ["curl", "openssl"] {
        tehas_core::testing::write_exe(
            stubs.join(real),
            format!("#!/bin/sh\nexec /usr/bin/{real} \"$@\"\n"),
        )
        .unwrap();
    }
    let mut names = Vec::new();
    for dir in [stubs, law.run.d.join("tehas/bin")] {
        for file in fs::read_dir(dir).unwrap().flatten() {
            let name = file.file_name().into_string().unwrap();
            let text = fs::read_to_string(file.path()).unwrap();
            let told = format!(
                "#!/bin/sh\n{{ printf '%s %s\\n' '{name}' \"$*\"; env; }} >>'{}'\n",
                seen.display()
            );
            tehas_core::testing::write_exe(file.path(), text.replacen("#!/bin/sh\n", &told, 1))
                .unwrap();
            names.push(name);
        }
    }
    let (rc, said) = law.given("Iv23liAbCdEfGhIjKlMn", DIRECT);
    assert_eq!(rc, 0, "{said}");
    let seen = fs::read_to_string(&seen).unwrap();
    // `tehas` is started by an install alone, which this run has not.
    names.retain(|name| name != "tehas");
    assert_eq!(names.len(), 5, "{names:?}");
    for name in names {
        assert!(
            seen.lines().any(|l| l.starts_with(&format!("{name} "))),
            "{name} was not started: {seen}"
        );
    }
    assert!(!seen.contains(GIVEN_SECRET), "{seen}");
    // The law itself hands the run its words in the environment.
    let own: Vec<_> = seen
        .lines()
        .filter(|l| !l.starts_with("TEHAS_SETUP_RUN="))
        .filter(|l| l.contains("Iv23liAbCdEfGhIjKlMn"))
        .collect();
    assert_eq!(own, Vec::<&str>::new());
    // The pair stands in its two files and nowhere else.
    assert_eq!(
        law.files_with("Iv23liAbCdEfGhIjKlMn"),
        [tehas_core::plugin::CLIENT_ID_FILE]
    );
    assert_eq!(
        law.files_with(GIVEN_SECRET),
        [tehas_core::plugin::CLIENT_SECRET_FILE]
    );
}

/// The same command twice, with the id in another letter case than the App
/// spells it, is no difference: the second run needs no --force, checked by
/// the App's answer or not, and the kept spelling stays.
#[test]
fn the_same_client_in_another_letter_case_is_no_difference() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let typed = "IV1.0123456789ABCDEF";
    let own = "Iv1.0123456789abcdef";
    let law = ClientRun::new("client-twice", APP_IV1, None);
    let (rc, said) = law.given(typed, DIRECT);
    assert_eq!(rc, 0, "{said}");
    let (rc, said) = law.given_plain(typed, DIRECT);
    assert_eq!(rc, 0, "{said}");
    assert_eq!(law.pair(), kept(own));
    // The rig's upstream mints for one run, so a later one stops at its
    // steps, after the files this law reads.
    let law = ClientRun::new("client-twice-upstream", APP_IV1, None);
    for (id, stands) in [(own, own), (typed, own)] {
        let (_, said) = law.given_plain(id, "");
        assert!(!said.contains("differs from what is there"), "{said}");
        assert_eq!(law.pair(), kept(stands));
    }
    // --force takes the id as it is given.
    law.given(typed, "");
    assert_eq!(law.pair(), kept(typed));
}

/// The first install, on the upstream path, with an adapter host that
/// refuses at first: install.sh runs twice, and each run's record ends
/// 75, the first refused, the second held off by the refusal minute the
/// first left. The setup then forgets that minute, asks the mint for the
/// pin afresh, and records it, ending 0. The law checks that refusal
/// minute alone: the install here is a stub. That the real install.sh
/// goes on after both records is the law of
/// console/tests/it/setup_first_install.rs.
#[test]
fn the_setup_run_forgets_the_refusal_of_its_installs_before_the_pin() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = SetupRun::install_stub(
        "setup-two-installs",
        vec![
            Reply::No(Fault::Upstream(Sent::No, Cause::MintFailed)),
            yes(),
        ],
    );
    let (rc, all, _) = run.child(&[]);
    assert_eq!(rc, 0, "the setup recorded the pin: {all:?}");
    assert_eq!(
        fs::read_to_string(run.d.join("install-rcs")).unwrap(),
        "75\n75\n",
        "install.sh ran twice and each record found no token"
    );
    assert_eq!(
        run.rig.ask().len(),
        2,
        "the first install and the pin each asked once, the second install was held off"
    );
    assert!(
        all.iter()
            .any(|l| l.contains("the id of acme/widget is on record: 123456")),
        "the pin was recorded after the units came up: {all:?}"
    );
    assert!(
        !fs::read_to_string(run.d.join("tehas").join(tehas_core::accounts::FILE))
            .unwrap_or_default()
            .contains("alice"),
        "the refused records wrote no ids"
    );
}

/// The update's ending on the upstream path: with an adapter host
/// answering, the update records the ids and the project pin the setup
/// deferred, one mint serves both (the second reads the kept token),
/// and no App route is asked.
#[test]
fn the_update_gate_records_the_deferred_ids_and_pin_through_the_mint() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::answering("gate-ids-pin", vec![yes()]);
    let (rc, said) = run.gate();
    assert_eq!(rc, 0, "the update recorded the ids and the pin: {said}");
    assert_eq!(
        run.rig.ask().len(),
        1,
        "one mint served the ids and the pin"
    );
    assert_eq!(
        run.fake.count(SLUG.0) + run.fake.count(INSTALLED.0) + run.fake.count(MINTED_WITH_ID.0),
        0,
        "the App was entered neither for the mint nor for the pin"
    );
    let shown = crate::store::call(&run.home, &tehas_core::verb::Verb::ProjectPinShow)
        .expect("the pin reads");
    assert_eq!(
        shown["id"].as_str(),
        Some("123456"),
        "the answered id is the id on record"
    );
    let accounts =
        fs::read_to_string(run.home.join(tehas_core::accounts::FILE)).expect("the accounts file");
    assert!(
        accounts.contains("alice 1001"),
        "the ids were recorded: {accounts}"
    );
}

/// The update's ending when no token comes: the deferral was the
/// setup's word for a host that was not up yet; an update that cannot
/// reach the host says it in its own line naming the mint and ends 78,
/// and records nothing: neither ids nor pin.
#[test]
fn the_update_gate_stops_at_78_naming_the_mint_when_no_token_comes() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::refusing("gate-no-mint");
    let (rc, said) = run.gate();
    assert_eq!(
        rc, 78,
        "the update that cannot reach the mint ends 78: {said}"
    );
    let line = said
        .lines()
        .find(|l| l.starts_with("tehas update:"))
        .unwrap_or_default();
    assert!(
        line.starts_with(
            "tehas update: no token was minted through the upstream: the mint was refused"
        ) && line.contains("so the ids of the accounts were not recorded and nothing moved"),
        "the update's line says the mint was refused: {said}"
    );
    let accounts =
        fs::read_to_string(run.home.join(tehas_core::accounts::FILE)).expect("the accounts file");
    assert_eq!(accounts, "someone 7\n", "no ids were recorded: {accounts}");
    let shown = crate::store::call(&run.home, &tehas_core::verb::Verb::ProjectPinShow)
        .ok()
        .and_then(|v| v["id"].as_str().map(str::to_string));
    assert_eq!(shown, None, "no pin was recorded");
}

/// The update's ending when no adapter host is known: the socket file
/// is not there, so no host was reached. Its line says so, not that the
/// mint was refused, ends 78 and records neither ids nor pin.
#[test]
fn the_update_gate_says_no_adapter_host_answers_when_none_was_reached() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("gate-no-host");
    fs::remove_file(run.d.join(".config/tehas/adapter-sock.env")).unwrap();
    let (rc, said) = run.gate();
    assert_eq!(rc, 78, "the update with no adapter host ends 78: {said}");
    let line = said
        .lines()
        .find(|l| l.starts_with("tehas update:"))
        .unwrap_or_default();
    assert!(
        line.starts_with(
            "tehas update: no token was minted through the upstream: no adapter host answers"
        ) && line.contains("so the ids of the accounts were not recorded and nothing moved"),
        "the update's line says no host answers: {said}"
    );
    assert!(run.rig.ask().is_empty(), "no mint was asked");
    let accounts =
        fs::read_to_string(run.home.join(tehas_core::accounts::FILE)).expect("the accounts file");
    assert_eq!(accounts, "someone 7\n", "no ids were recorded: {accounts}");
}

/// The pin goes on record first and the ids only after it: when the
/// pin's GitHub read fails the update ends 78, and neither the ids nor
/// the pin are recorded, so its words that nothing moved are true.
#[test]
fn the_update_gate_records_no_ids_when_the_pin_cannot_be_read() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::reading_repositories("gate-pin-fails", 502);
    let (rc, said) = run.gate();
    assert_eq!(
        rc, 78,
        "the update whose pin cannot be read ends 78: {said}"
    );
    assert!(said.contains("nothing moved"), "{said}");
    let accounts =
        fs::read_to_string(run.home.join(tehas_core::accounts::FILE)).expect("the accounts file");
    assert_eq!(accounts, "someone 7\n", "no ids were recorded: {accounts}");
    let shown = crate::store::call(&run.home, &tehas_core::verb::Verb::ProjectPinShow)
        .ok()
        .and_then(|v| v["id"].as_str().map(str::to_string));
    assert_eq!(shown, None, "no pin was recorded");
}

/// With a pin on record the update asks GitHub for none: a repository
/// read that would fail is never made, and the ids go on record.
#[test]
fn the_update_gate_reads_no_repository_with_a_pin_on_record() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::reading_repositories("gate-pin-kept", 502);
    crate::store::call(
        &run.home,
        &tehas_core::verb::Verb::ProjectPin {
            id: "123456".to_string(),
        },
    )
    .expect("the pin is recorded");
    let (rc, said) = run.gate();
    assert_eq!(rc, 0, "the update went on past a kept pin: {said}");
    assert_eq!(run.fake.count(REPOSITORIES), 0, "the repository was read");
    let accounts =
        fs::read_to_string(run.home.join(tehas_core::accounts::FILE)).expect("the accounts file");
    assert!(
        accounts.contains("alice 1001"),
        "the ids were recorded: {accounts}"
    );
}

/// An answer token outside the charset the host itself answers with
/// (printable ASCII, no space) mints nothing: it is kept nowhere and
/// printed nowhere, only refused.
#[test]
fn an_answer_token_outside_the_host_charset_mints_nothing() {
    for bad in ["ghs_new\nforged", "ghs\0new", "ghs \x1b[31mred"] {
        let d = law_dir("bad-token");
        let (_rig, sock) = rig_with(vec![Reply::Yes(bad.to_string(), time::now() + 3600)]);
        law(&[], |_| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            assert_eq!(main(&words(&["--cycle"])), 1, "{bad:?}");
            let kept = kept_dir(&d, TokenDir::Cycle);
            assert!(!kept.join("token").exists(), "{bad:?}: a token stands");
            assert!(
                !kept.join(UPSTREAM_MARK).exists(),
                "{bad:?}: the mark stands"
            );
        });
    }
}

/// The read of the repository's id behind a minted token.
const REPOSITORIES: &str = "GET /installation/repositories?per_page=100&page=1";

/// The settings of an `ids record` on the upstream path: a home whose
/// accounts file holds none of the logins, the mint host answering the
/// cycle socket, a fake GitHub counting what the App path would ask, and
/// a stub gh that writes its environment to a file and answers the ids.
/// The laws drive the real `record_here` in a child of this test
/// binary, so the person's names are the law's to plant in the
/// environment, as the person's update runs it.
struct IdsRun {
    d: TestDir,
    rig: Arc<Rig>,
    fake: Fake,
    /// Held for the law's length: the directory the sockets live in.
    _sock: SockDir,
    /// Held for the law's length: the child host the home's adapter
    /// program says ready with, its sockets answered by the fake.
    _child: (SockDir, serve::Served),
    home: std::path::PathBuf,
    app_key: std::path::PathBuf,
}

impl IdsRun {
    fn new(name: &str) -> IdsRun {
        IdsRun::answering(name, vec![yes()])
    }

    /// The same run with a mint host that refuses every ask: no token
    /// can be minted through the upstream.
    fn refusing(name: &str) -> IdsRun {
        IdsRun::answering(name, Vec::new())
    }

    fn answering(name: &str, replies: Vec<Reply>) -> IdsRun {
        IdsRun::built(name, replies, 200)
    }

    /// The same run with GitHub answering `status` to the read of the
    /// repository behind the minted token.
    fn reading_repositories(name: &str, status: u16) -> IdsRun {
        IdsRun::built(name, vec![yes()], status)
    }

    fn built(name: &str, replies: Vec<Reply>, repositories: u16) -> IdsRun {
        let d = law_dir(name);
        let home = d.join("tehas");
        fs::create_dir_all(Home::new(&home).state_dir()).unwrap();
        fs::write(home.join(tehas_core::accounts::FILE), "someone 7\n").unwrap();
        let stubs = d.join("stubs");
        fs::create_dir_all(&stubs).unwrap();
        let app = app_of(&d);
        let (rig, sock) = rig_with(replies);
        // The App routes answer, and so does the read behind a minted
        // token: an ask of either is seen and counted.
        let fake = fake(&[
            SLUG,
            INSTALLED,
            MINTED_WITH_ID,
            (
                REPOSITORIES,
                repositories,
                r#"{"repositories":[{"full_name":"acme/widget","id":123456}]}"#,
            ),
        ]);
        // The store of the home, as install.sh leaves it: the record of
        // the pin an update run makes goes through it. The pin read of the
        // run answers no record here; the laws record and read in their
        // own store call.
        fs::create_dir_all(home.join("libexec")).unwrap();
        // The home's adapter program, as a release install puts it: a
        // child start that says ready with a directory whose project
        // sockets the fake answers (console/adapter-api/src/child.rs).
        let child = SockDir::new("ids-child");
        let project = child.path.join("acme/widget");
        fs::create_dir_all(&project).unwrap();
        for dir in [child.path.join("acme"), project.clone()] {
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
        // The law's child site of the record's own laws: alice and bob
        // answer with their ids, and no other port is served.
        use crate::ids::tests::{Answered, ChildOf, Says};
        let bot = bot();
        let who = Answered::of(&[
            ("alice", Says::Has(1001)),
            ("bob", Says::Has(1002)),
            (bot.as_str(), Says::Has(2001)),
        ]);
        let served =
            serve::Served::start(&project, ChildOf::of(&who)).expect("the child's sockets bind");
        tehas_core::testing::write_exe(
            home.join("libexec/tehas-adapter"),
            format!(
                "#!/bin/sh\n[ \"$1\" = --child ] || exit 64\necho \"ready {}\"\nexec cat >/dev/null\n",
                child.path.display()
            ),
        )
        .unwrap();
        tehas_core::testing::write_exe(
            crate::store::program(&home),
            "#!/bin/sh\nif [ \"$1\" = project-pin ]; then echo '{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":null}'; exit 0; fi\nexit 1\n",
        )
        .unwrap();
        let made = ::store::call(
            &home,
            &[
                "init",
                "--version",
                "v0.0.0",
                "--commit",
                "0123456789abcdef0123456789abcdef01234567",
                "--instance",
                "instance",
                "--repo",
                "acme/widget",
            ],
            &mut std::io::empty(),
        );
        assert!(made.is_ok(), "{made:?}");
        // The socket directory is the host's word for the login user,
        // written beside the credential file: the environment names it
        // nowhere, as a command run outside a login shell finds it.
        let conf = d.join(".config/tehas");
        fs::create_dir_all(&conf).unwrap();
        fs::write(
            conf.join("adapter-sock.env"),
            format!(
                "# Written by bootstrap.sh for the instance 00000000 (/etc/tehas/instances/law).\n\
                 {}={}\n",
                tehas_adapter_api::operator::SOCK_DIR,
                sock_of(&sock).display(),
            ),
        )
        .unwrap();
        IdsRun {
            d,
            rig,
            fake,
            _sock: sock,
            _child: (child, served),
            home,
            app_key: app.key,
        }
    }

    /// `record_here` in a child of this test binary with the person's
    /// own gh names standing in its environment.
    fn record(&self) -> (i32, String) {
        self.child(
            "TEHAS_IDS_RECORD_CHILD",
            "github::tests::upstream_tests::the_ids_record_child",
            Vec::new(),
        )
    }

    /// `record_here` in a child whose environment holds `extra` over
    /// what the rig stands: for a setting of bytes that are no text.
    fn record_raw(&self, extra: Vec<(std::ffi::OsString, std::ffi::OsString)>) -> (i32, String) {
        self.child(
            "TEHAS_IDS_RECORD_CHILD",
            "github::tests::upstream_tests::the_ids_record_child",
            extra,
        )
    }

    /// The update's ending, in a child of this test binary: the ids and
    /// the pin, over the same environment the record runs with.
    fn gate(&self) -> (i32, String) {
        self.child(
            "TEHAS_UPDATE_GATE_CHILD",
            "github::tests::upstream_tests::the_update_gate_child",
            Vec::new(),
        )
    }

    /// The update's ending in a child whose environment holds `extra`
    /// over what the rig stands.
    fn gate_raw(&self, extra: Vec<(std::ffi::OsString, std::ffi::OsString)>) -> (i32, String) {
        self.child(
            "TEHAS_UPDATE_GATE_CHILD",
            "github::tests::upstream_tests::the_update_gate_child",
            extra,
        )
    }

    /// The gate of `tehas update --pending` in a child, with the bot's
    /// login set and git's global files under the law's own HOME.
    fn pending(&self) -> (i32, String) {
        self.pending_raw(Vec::new())
    }

    /// The gate of `--pending` in a child whose environment holds
    /// `extra` over what [`IdsRun::pending`] stands.
    fn pending_raw(&self, extra: Vec<(&str, String)>) -> (i32, String) {
        let mut all = vec![
            ("TEHAS_UPDATE_GATE_PENDING", "1".to_string()),
            ("TEHAS_BOT_LOGIN", bot()),
            (
                "XDG_CONFIG_HOME",
                self.d.join(".config").display().to_string(),
            ),
        ];
        all.extend(extra);
        self.gate_raw(all.into_iter().map(|(k, v)| (k.into(), v.into())).collect())
    }

    /// git's global file of the law's HOME, or None when none was written.
    fn gitconfig(&self) -> Option<String> {
        fs::read_to_string(self.d.join(".gitconfig")).ok()
    }

    fn accounts(&self) -> String {
        fs::read_to_string(self.home.join(tehas_core::accounts::FILE)).unwrap_or_default()
    }

    fn pin(&self) -> Option<String> {
        crate::store::call(&self.home, &tehas_core::verb::Verb::ProjectPinShow)
            .ok()
            .and_then(|v| v["id"].as_str().map(str::to_string))
    }

    /// The update's ending in a child, followed by the child's own
    /// environment after it: the law of the names the record must leave
    /// the process as it found them.
    fn gate_keeps(&self) -> (i32, String) {
        self.child(
            "TEHAS_UPDATE_HOME_CHILD",
            "github::tests::upstream_tests::the_update_gate_home_child",
            Vec::new(),
        )
    }

    fn child(
        &self,
        marker: &str,
        test: &str,
        extra: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    ) -> (i32, String) {
        let mut run = std::process::Command::new(std::env::current_exe().unwrap());
        run.args(["--exact", test, "--nocapture"])
            .env(marker, "1")
            .env("TEHAS_HOME", &self.home)
            .env("TEHAS_REPO", "acme/widget")
            .env("TEHAS_ALLOWED_LABELERS", "alice bob")
            .env("TEHAS_ADAPTER_API", &self.fake.url)
            .env("TEHAS_ADAPTER_APP_ID", "77")
            .env("TEHAS_ADAPTER_APP_KEY", &self.app_key)
            .env("TEHAS_ADAPTER_UPSTREAM", UPSTREAM)
            .env("TEHAS_ADAPTER_UPSTREAM_SPKI", SETUP_PINS)
            .env(
                "TEHAS_ADAPTER_UPSTREAM_CERT",
                "/etc/tehas/upstream/adapter.crt",
            )
            .env(
                "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
                "/etc/tehas/upstream/adapter.key",
            )
            .env_remove("TEHAS_ADAPTER_SOCK_DIR")
            // The law holds the child's NETRC unset before the gate: a
            // test host that exports one must not answer in its place.
            .env_remove("NETRC")
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.d.join("stubs").display()),
            )
            .env("HOME", self.d.path())
            .env("GH_TOKEN", "personal-gh-token")
            .env("GITHUB_TOKEN", "personal-adapter-token")
            .env("GH_ENTERPRISE_TOKEN", "personal-enterprise-token")
            .env("GITHUB_ENTERPRISE_TOKEN", "personal-enterprise-token")
            .env("TEHAS_GH_TOKEN", "personal-shim-token")
            .env("GH_HOST", "ghe.example")
            .env("GH_CONFIG_DIR", "/opt/personal/gh-config")
            .env("TEHAS_READ_ONLY", "")
            .env("TEHAS_BOT_LOGIN", "")
            .env("TEHAS_MILLWRIGHT_LOGIN", "")
            .stdin(std::process::Stdio::null());
        for (name, value) in extra {
            run.env(name, value);
        }
        let out = run.output().expect("the child runs");
        let mut said = String::from_utf8_lossy(&out.stdout).into_owned();
        said.push('\n');
        said.push_str(&String::from_utf8_lossy(&out.stderr));
        (out.status.code().unwrap_or(-1), said)
    }
}

/// One `record_here` in a child of this test binary, so the environment
/// the record hands its gh is the law's to plant and to read. The
/// marker holds it on; without it the child test is nothing.
#[test]
fn the_ids_record_child() {
    if std::env::var("TEHAS_IDS_RECORD_CHILD").is_err() {
        return;
    }
    child_resolvers();
    let rc = crate::ids::record_here(&[]);
    std::process::exit(rc as i32);
}

/// One update ending in a child of this test binary: the ids and the
/// pin, or with `TEHAS_UPDATE_GATE_PENDING` set the whole gate of
/// `--pending`, over the environment the law plants. The marker holds it on;
/// without it the child test is nothing.
#[test]
fn the_update_gate_child() {
    if std::env::var("TEHAS_UPDATE_GATE_CHILD").is_err() {
        return;
    }
    child_resolvers();
    let rc = if std::env::var("TEHAS_UPDATE_GATE_PENDING").is_ok() {
        crate::update::testing::pending_gate()
    } else {
        crate::update::the_ids_and_the_pin(&[])
    };
    std::process::exit(rc as i32);
}

/// The resolvers of a child of this binary: the law's for the upstream's
/// name, and the tests' for the names of the direct path, so the child
/// never asks the machine's.
fn child_resolvers() {
    set_law_resolver(|_| vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))]);
    std::env::set_var(
        tehas_adapter_api::names::TEST_RESOLVER,
        tehas_core::testing::RESOLVER,
    );
}

/// The factory's bot of the ids laws, as an upstream setup names it.
fn bot() -> String {
    tehas_core::accounts::bot_key("widget-bot")
}

/// `tehas update --pending` on the upstream road where the setup's ids
/// record ended 75: the ids are owed, so the gate mints once, records the
/// pin the setup left owed and the ids, and gives git the bot's identity.
#[test]
fn the_pending_gate_records_the_owed_ids_the_pin_and_the_identity() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("pending-owed");
    let mark = Home::new(run.home.clone()).state(tehas_core::home::State::PinOwed);
    fs::write(&mark, "").unwrap();
    let (rc, said) = run.pending();
    assert_eq!(rc, 0, "the owed ids were recorded: {said}");
    assert_eq!(
        run.rig.ask().len(),
        1,
        "one mint served the ids and the pin"
    );
    let accounts = run.accounts();
    assert!(
        accounts.contains("alice 1001") && accounts.contains(&format!("{} 2001", bot())),
        "the ids were recorded: {accounts}"
    );
    assert_eq!(run.pin().as_deref(), Some("123456"), "the pin was recorded");
    assert!(!mark.exists(), "the owed pin's mark is spent");
    let git = run.gitconfig().unwrap_or_default();
    assert!(
        git.contains(&bot()) && git.contains(&tehas_core::accounts::noreply("2001", &bot())),
        "git commits as the bot: {git}"
    );
}

/// With the ids on record `--pending` asks no mint and leaves git's
/// identity alone: the run is as offline as it was.
#[test]
fn the_pending_gate_asks_no_mint_with_the_ids_on_record() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("pending-recorded");
    let had = format!("alice 1001\nbob 1002\n{} 2001\n", bot());
    fs::write(run.home.join(tehas_core::accounts::FILE), &had).unwrap();
    let (rc, said) = run.pending();
    assert_eq!(rc, 0, "{said}");
    assert!(run.rig.ask().is_empty(), "no mint was asked: {said}");
    assert_eq!(run.accounts(), had, "the file stays as it was");
    assert_eq!(run.gitconfig(), None, "git's identity was not touched");
    assert_eq!(run.pin(), None, "no pin was asked for");
}

/// With no bot login set the bot owes no id: with the set logins' ids on
/// record `--pending` asks no mint, writes nothing and gives git no
/// identity (tehas-app/tehas-factory#5764).
#[test]
fn the_pending_gate_with_no_bot_login_owes_the_bot_no_id() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("pending-no-bot");
    let had = "alice 1001\nbob 1002\n";
    fs::write(run.home.join(tehas_core::accounts::FILE), had).unwrap();
    let (rc, said) = run.pending_raw(vec![("TEHAS_BOT_LOGIN", String::new())]);
    assert_eq!(rc, 0, "{said}");
    assert!(run.rig.ask().is_empty(), "no mint was asked: {said}");
    assert_eq!(run.accounts(), had, "the file stays as it was");
    assert_eq!(run.gitconfig(), None, "git's identity was not touched");
}

/// With no bot login set `--pending` asks only about the logins that are
/// set: it records theirs and, with no bot to name, writes git no identity
/// and does not refuse for the login it lacks.
#[test]
fn the_pending_gate_with_no_bot_login_records_only_the_set_logins() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("pending-no-bot-owed");
    let (rc, said) = run.pending_raw(vec![("TEHAS_BOT_LOGIN", String::new())]);
    assert_eq!(rc, 0, "{said}");
    assert_eq!(run.rig.ask().len(), 1, "one mint served the ids: {said}");
    let accounts = run.accounts();
    assert!(
        accounts.contains("alice 1001") && accounts.contains("bob 1002"),
        "the set logins' ids were recorded: {accounts}"
    );
    assert!(
        !accounts.contains(&bot()),
        "no bot was recorded: {accounts}"
    );
    assert_eq!(run.gitconfig(), None, "no identity was written");
}

/// A bot login set whose id alone is not on record is still owed: the
/// other logins' pairs do not let `--pending` skip it, and it records the
/// bot's id and gives git the bot's identity.
#[test]
fn the_pending_gate_with_a_bot_login_and_no_id_for_it_still_records_it() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("pending-bot-owed");
    fs::write(
        run.home.join(tehas_core::accounts::FILE),
        "alice 1001\nbob 1002\n",
    )
    .unwrap();
    let (rc, said) = run.pending();
    assert_eq!(rc, 0, "{said}");
    assert_eq!(
        run.rig.ask().len(),
        1,
        "one mint served the bot's id: {said}"
    );
    let accounts = run.accounts();
    assert!(
        accounts.contains(&format!("{} 2001", bot())),
        "the bot's id was recorded: {accounts}"
    );
    let git = run.gitconfig().unwrap_or_default();
    assert!(
        git.contains(&bot()) && git.contains(&tehas_core::accounts::noreply("2001", &bot())),
        "git commits as the bot: {git}"
    );
}

/// No adapter host answers yet: `--pending` ends 75 with one line saying
/// the ids are still owed and how to finish them, and writes nothing:
/// neither ids, nor pin, nor identity.
#[test]
fn the_pending_gate_ends_75_writing_nothing_when_no_host_answers() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::refusing("pending-no-host");
    fs::remove_file(run.d.join(".config/tehas/adapter-sock.env")).unwrap();
    let (rc, said) = run.pending();
    assert_eq!(rc, 75, "the owed ids wait for the host: {said}");
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| l.starts_with("tehas update:"))
        .collect();
    assert_eq!(lines.len(), 1, "one line: {said}");
    assert!(
        lines[0].contains("the ids of the accounts are still owed")
            && lines[0].contains("run tehas update --pending again"),
        "the line says what is owed and how to finish it: {said}"
    );
    assert_eq!(run.accounts(), "someone 7\n", "no ids were recorded");
    assert_eq!(run.pin(), None, "no pin was recorded");
    assert_eq!(run.gitconfig(), None, "no identity was written");
}

/// A mint the adapter host refused is no host that is not up yet:
/// `--pending` ends 78 and names the refusal, as `tehas update` does
/// (tehas-app/tehas-factory#5725), and writes nothing.
#[test]
fn the_pending_gate_stops_at_78_naming_the_refusal_when_the_mint_is_refused() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::refusing("pending-refused");
    let (rc, said) = run.pending();
    assert_eq!(rc, 78, "a refused mint ends as the update's does: {said}");
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| l.starts_with("tehas update:"))
        .collect();
    assert_eq!(lines.len(), 1, "one line: {said}");
    assert!(
        lines[0].starts_with(
            "tehas update: no token was minted through the upstream: the mint was refused"
        ) && lines[0].contains("fix what the refusal above names")
            && lines[0].contains("run tehas update --pending again"),
        "the line names the refusal and the command to run again: {said}"
    );
    assert_eq!(run.accounts(), "someone 7\n", "no ids were recorded");
    assert_eq!(run.pin(), None, "no pin was recorded");
    assert_eq!(run.gitconfig(), None, "no identity was written");
}

/// An identity git already has is kept when `--pending` records the owed
/// ids: one owner, keep-first.
#[test]
fn the_pending_gate_keeps_a_standing_identity() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("pending-identity-kept");
    let standing = "[user]\n\tname = Person\n\temail = person@example.com\n";
    fs::write(run.d.join(".gitconfig"), standing).unwrap();
    let (rc, said) = run.pending();
    assert_eq!(rc, 0, "{said}");
    assert!(
        run.accounts().contains(&format!("{} 2001", bot())),
        "{said}"
    );
    assert_eq!(
        run.gitconfig().as_deref(),
        Some(standing),
        "the identity is kept"
    );
}

/// On the direct road `--pending` is what it was: no mint, no record,
/// no identity at the gate.
#[test]
fn the_pending_gate_on_the_direct_road_is_unchanged() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("pending-direct");
    let (rc, said) = run.pending_raw(vec![("TEHAS_ADAPTER_UPSTREAM", String::new())]);
    assert_eq!(rc, 0, "{said}");
    assert!(run.rig.ask().is_empty(), "no mint was asked: {said}");
    assert_eq!(run.accounts(), "someone 7\n", "no ids were recorded");
    assert_eq!(run.gitconfig(), None, "git's identity was not touched");
}

/// One update ending in a child, then the child's own environment
/// after the record and the pin: the names the gate gave its children
/// must stand again as they stood before it. `<unset>` marks a name
/// the child's environment held nothing for. The marker holds it on;
/// without it the child test is nothing.
#[test]
fn the_update_gate_home_child() {
    if std::env::var("TEHAS_UPDATE_HOME_CHILD").is_err() {
        return;
    }
    child_resolvers();
    let rc = crate::update::the_ids_and_the_pin(&[]);
    for name in [
        "HOME",
        "NETRC",
        "GH_CONFIG_DIR",
        "GH_TOKEN",
        "TEHAS_GH_TOKEN",
        "TEHAS_ADAPTER_SOCK_DIR",
    ] {
        match std::env::var_os(name) {
            Some(v) => tehas_core::outln!("{name}={}", v.to_string_lossy()),
            None => tehas_core::outln!("{name}=<unset>"),
        }
    }
    std::process::exit(rc as i32);
}

/// The first update from 2.1 with an upstream named: the adapter host that
/// runs is 2.1's and answers no frame of this release, so the record takes
/// the token 2.1's updater kept in the folder of its name, asks no mint and
/// keeps nothing. A kept token that is spent, or that the App made, is none.
#[test]
fn the_ids_record_of_the_first_update_from_2_1_takes_the_token_its_updater_kept() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    for (name, left, marked, want) in [
        ("ids-from-2-1", LEFT + 60, true, 0),
        (
            "ids-from-2-1-spent",
            1,
            true,
            i32::from(tehas_core::exit::ids::NO_MINT),
        ),
        (
            "ids-from-2-1-app",
            LEFT + 60,
            false,
            i32::from(tehas_core::exit::ids::NO_MINT),
        ),
    ] {
        let run = IdsRun::refusing(name);
        let new = Home::new(run.home.clone()).token_dir(TokenDir::Cycle);
        let kept = new.with_file_name("github-cycle");
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), format!("{PLANTED}\n")).unwrap();
        fs::write(
            kept.join("token.expires"),
            format!("{}\n", time::now() + left),
        )
        .unwrap();
        if marked {
            fs::write(kept.join(UPSTREAM_MARK), "1\n").unwrap();
        }
        let (rc, said) = run.record();
        assert_eq!(rc, want, "{name}: {said}");
        assert!(!said.contains(PLANTED), "{name}: {said}");
        if want != 0 {
            continue;
        }
        assert_eq!(run.rig.ask().len(), 0, "no mint was asked");
        assert!(
            !new.join("token").exists(),
            "the token of 2.1 is kept nowhere"
        );
    }
}

/// With an upstream named `console ids record` lends the child host the
/// minted token: the mint port is asked once, the App is entered neither
/// for the mint nor for the record, and the ids the child answers stand
/// on record.
#[test]
fn the_upstream_ids_record_asks_the_child_with_the_minted_token() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("ids-record-clean");
    let (rc, said) = run.record();
    assert_eq!(rc, 0, "the record went through: {said}");
    assert_eq!(
        run.rig.ask().len(),
        1,
        "the record minted once through the port"
    );
    assert_eq!(
        run.fake.count(SLUG.0) + run.fake.count(INSTALLED.0) + run.fake.count(MINTED_WITH_ID.0),
        0,
        "the App was entered neither for the mint nor for the record"
    );
    let kept = fs::read_to_string(run.home.join(tehas_core::accounts::FILE)).unwrap();
    assert!(
        kept.contains("alice 1001") && kept.contains("bob 1002"),
        "the answered ids stand on record: {kept}"
    );
}

/// The update's gate on the upstream path leaves the process alone:
/// after `the_ids_and_the_pin` ends 0 the same process still holds the
/// person's HOME, no NETRC and the person's gh config directory, so the
/// install.sh and the finisher it goes on to spawn keep the person's
/// environment. The socket directory the
/// host wrote in the person's file is no credential: it stands in the
/// process when it came only from the file, so the finisher's
/// `tehasbot adapter-token --cycle` finds the mint port as it did before
/// the guard.
#[test]
fn the_update_gate_leaves_the_process_the_person_environment() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::answering("gate-keeps-person", vec![yes()]);
    let (rc, said) = run.gate_keeps();
    assert_eq!(rc, 0, "the gate went through: {said}");
    // The process kept the person's names as they stood before the gate,
    // and gained the host's socket directory the file named.
    let person = run.d.path().display().to_string();
    for line in [
        format!("HOME={person}"),
        "NETRC=<unset>".to_string(),
        "GH_CONFIG_DIR=/opt/personal/gh-config".to_string(),
        "GH_TOKEN=personal-gh-token".to_string(),
        "TEHAS_GH_TOKEN=personal-shim-token".to_string(),
        format!("TEHAS_ADAPTER_SOCK_DIR={}", sock_of(&run._sock).display()),
    ] {
        assert!(
            said.lines().any(|l| l == line),
            "after the gate the process holds {line}: {said}"
        );
    }
    let own_home = crate::github::git_home(&run.home).display().to_string();
    assert!(
        !said.contains(&own_home),
        "no run's own home leaked into the child's report of the process: {said}"
    );
}

/// With an upstream named a record whose token cannot be minted ends
/// with its own status 75, not 78: the same command may pass once the
/// mint host answers. The accounts file stays as it was, nothing is
/// asked of the App, and the line says what could not be had.
#[test]
fn the_upstream_ids_record_ends_75_when_no_token_can_be_minted() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::refusing("ids-record-nomint");
    let (rc, said) = run.record();
    assert_eq!(rc, 75, "the refused mint ends with its own status: {said}");
    assert!(
        said.contains("no token minted through the upstream"),
        "the line says what could not be had: {said}"
    );
    assert_eq!(
        fs::read_to_string(run.home.join(tehas_core::accounts::FILE)).unwrap(),
        "someone 7\n",
        "the file stays as it was"
    );
    assert_eq!(
        run.fake.count(SLUG.0) + run.fake.count(INSTALLED.0) + run.fake.count(MINTED_WITH_ID.0),
        0,
        "the App was entered for a refused mint"
    );
}

/// A `TEHAS_ADAPTER_SOCK_DIR` of bytes that are no text is a settings
/// stop in the record too: 78 with a line naming the setting, not the
/// 75 of a host that may yet answer. The mint is asked nothing. A kept
/// token is no pass either: a first record keeps one, and the second
/// record with the bad setting still stops at 78, the settings read
/// before the kept token is handed out.
#[test]
fn the_upstream_ids_record_stops_at_78_when_the_socket_directory_is_no_text() {
    use std::os::unix::ffi::OsStringExt;
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("ids-record-sock-nontext");
    let (rc, said) = run.record_raw(vec![(
        std::ffi::OsString::from_vec(b"TEHAS_ADAPTER_SOCK_DIR".to_vec()),
        std::ffi::OsString::from_vec(b"/run/\xff\xfe-ad".to_vec()),
    )]);
    assert_eq!(
        rc, 78,
        "a socket directory of no text is a settings stop, not the 75 of a missing host: {said}"
    );
    assert!(
        said.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the stop names the setting: {said}"
    );
    assert!(
        !said.contains("no adapter host answers"),
        "a bad setting is no host that may yet answer: {said}"
    );
    let (rc, said) = run.record();
    assert_eq!(rc, 0, "a clean record mints and keeps a token: {said}");
    let (rc, said) = run.record_raw(vec![(
        std::ffi::OsString::from_vec(b"TEHAS_ADAPTER_SOCK_DIR".to_vec()),
        std::ffi::OsString::from_vec(b"/run/\xff\xfe-ad".to_vec()),
    )]);
    assert_eq!(
        rc, 78,
        "a kept token hides a socket directory of no text from no record: {said}"
    );
    assert!(
        said.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the stop names the setting over a kept token: {said}"
    );
}

/// The same bytes stop the update with 78 naming the setting: not the
/// "no adapter host answers, bring the adapter host up" line, which
/// points at the wrong repair for a bad setting. A kept token is no
/// pass either: a first record keeps one, and the gate with the bad
/// setting still stops at 78.
#[test]
fn the_update_gate_stops_at_78_naming_a_socket_directory_of_no_text() {
    use std::os::unix::ffi::OsStringExt;
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::answering("gate-sock-nontext", vec![yes()]);
    let (rc, said) = run.gate_raw(vec![(
        std::ffi::OsString::from_vec(b"TEHAS_ADAPTER_SOCK_DIR".to_vec()),
        std::ffi::OsString::from_vec(b"/run/\xff\xfe-ad".to_vec()),
    )]);
    assert_eq!(
        rc, 78,
        "a socket directory of no text stops the update at 78: {said}"
    );
    assert!(
        said.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the stop names the setting: {said}"
    );
    assert!(
        !said.contains("bring the adapter host up"),
        "the wrong repair is not offered for a bad setting: {said}"
    );
    let (rc, said) = run.record();
    assert_eq!(rc, 0, "a clean record mints and keeps a token: {said}");
    let (rc, said) = run.gate_raw(vec![(
        std::ffi::OsString::from_vec(b"TEHAS_ADAPTER_SOCK_DIR".to_vec()),
        std::ffi::OsString::from_vec(b"/run/\xff\xfe-ad".to_vec()),
    )]);
    assert_eq!(
        rc, 78,
        "a kept token hides a socket directory of no text from no gate: {said}"
    );
    assert!(
        said.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the stop names the setting over a kept token: {said}"
    );
}

/// A `TEHAS_ADAPTER_SOCK_DIR` set but empty is a settings stop in the
/// record, cold and over a kept token: a first record mints and keeps a
/// token, and the second record with the empty setting ends 78 with a
/// line naming the setting, not 0 with the kept token in hand.
#[test]
fn the_upstream_ids_record_stops_at_78_with_an_empty_socket_directory() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::new("ids-record-sock-empty");
    let (rc, said) = run.record_raw(vec![(
        std::ffi::OsString::from("TEHAS_ADAPTER_SOCK_DIR"),
        std::ffi::OsString::new(),
    )]);
    assert_eq!(
        rc, 78,
        "an empty socket directory is a settings stop, not the 75 of a missing host: {said}"
    );
    assert!(
        said.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the stop names the setting: {said}"
    );
    let (rc, said) = run.record();
    assert_eq!(rc, 0, "a clean record mints and keeps a token: {said}");
    let (rc, said) = run.record_raw(vec![(
        std::ffi::OsString::from("TEHAS_ADAPTER_SOCK_DIR"),
        std::ffi::OsString::new(),
    )]);
    assert_eq!(
        rc, 78,
        "a kept token hides an empty socket directory from no record: {said}"
    );
    assert!(
        said.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the stop names the setting over a kept token: {said}"
    );
}

/// The same empty value stops the update gate, cold and over a kept
/// token: the setting is wrong, no host is missing, and a token kept
/// from an earlier clean run must not answer for it.
#[test]
fn the_update_gate_stops_at_78_with_an_empty_socket_directory() {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let run = IdsRun::answering("gate-sock-empty", vec![yes()]);
    let (rc, said) = run.gate_raw(vec![(
        std::ffi::OsString::from("TEHAS_ADAPTER_SOCK_DIR"),
        std::ffi::OsString::new(),
    )]);
    assert_eq!(
        rc, 78,
        "an empty socket directory stops the update at 78: {said}"
    );
    assert!(
        said.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the stop names the setting: {said}"
    );
    let (rc, said) = run.record();
    assert_eq!(rc, 0, "a clean record mints and keeps a token: {said}");
    let (rc, said) = run.gate_raw(vec![(
        std::ffi::OsString::from("TEHAS_ADAPTER_SOCK_DIR"),
        std::ffi::OsString::new(),
    )]);
    assert_eq!(
        rc, 78,
        "a kept token hides an empty socket directory from no gate: {said}"
    );
    assert!(
        said.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the stop names the setting over a kept token: {said}"
    );
}

/// The marker of the arm laws: the command file of the in-process arm is
/// this very test binary. Had a broken arm started a child of it, the
/// asker's own word would run the guard below and it would leave its
/// record, which the ride law reads as the child it must never see.
const ARM_CHILD: &str = "TEHAS_ARM_LAW_CHILD";
const ARM_RECORD: &str = "TEHAS_ARM_LAW_RECORD";

/// The row folder of this very process, made to stand: where it is not,
/// the arm asks nothing of anyone and lends no token. It stands beside
/// the test binary, under the target and not under the temp root, and is
/// left there on purpose: the sweep of leftover folders counts what stays
/// in the temp root only, and taking it away between the two arm laws of
/// one build would let one pull the ground from under the other.
fn process_gate() -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the law runs a file");
    let gate = tehas_core::token_ask::kept_folder(
        &tehas_core::token_ask::Program::Console(exe),
        tehas_core::token_ask::Row::Host,
        None,
        &|_| None,
    )
    .expect("the row's folder of the process");
    std::fs::create_dir_all(&gate).expect("the gate folder stands");
    gate
}

/// The arm's lookup: the console command names this very process, in no
/// other way.
fn this_process_lookup() -> impl Fn(&str) -> Option<String> {
    let cmd = std::env::current_exe()
        .expect("the law runs a file")
        .to_str()
        .expect("the name is plain text")
        .to_string();
    move |name| (name == "TEHAS_CONSOLE_CMD").then(|| cmd.clone())
}

#[test]
fn the_lender_of_the_very_process_lends_the_kept_pair_and_starts_no_command() {
    let home = law_dir("arm-ride");
    let kept = kept_dir(&home, TokenDir::App);
    std::fs::create_dir_all(&kept).expect("the kept folder stands");
    std::fs::write(kept.join("user"), "acme-factory[bot]\n").expect("the name stands");
    std::fs::write(kept.join("token"), format!("{PLANTED}\n")).expect("the token is kept");
    let until = time::now() + 3600;
    std::fs::write(kept.join("token.expires"), format!("{until}\n")).expect("the end is kept");
    process_gate();
    let record = law_dir("arm-record").join("asked");
    law(&[], |_| {
        let _env = Env::direct(&home);
        std::env::set_var(ARM_CHILD, "1");
        std::env::set_var(ARM_RECORD, &record);
        let lender = crate::operator::operator_token(&this_process_lookup())
            .expect("the row's folder of the process stands, so the desk asks");
        let token = lender
            .lend()
            .expect("the arm lends the kept pair of this process");
        assert_eq!(
            token.secret.expose(),
            PLANTED,
            "the kept token rides, never a child's answer"
        );
        assert_eq!(
            token.until.secs(),
            until,
            "the token comes with the kept end"
        );
        assert!(
            !record.exists(),
            "the command file was never started as a child"
        );
        std::env::remove_var(ARM_CHILD);
        std::env::remove_var(ARM_RECORD);
    });
}

#[test]
fn the_lender_of_the_very_process_lends_none_when_the_command_gives_no_answer() {
    let home = law_dir("arm-noans");
    std::fs::create_dir_all(kept_dir(&home, TokenDir::App)).expect("the row folder stands");
    process_gate();
    law(&[], |_| {
        let _env = Env::direct(&home);
        let Err(why) = host_whole_token() else {
            panic!("no kept pair and no readable key answer no token, yet one rode");
        };
        assert_eq!(why, "the token command gave no token", "its own line");
        let lender = crate::operator::operator_token(&this_process_lookup())
            .expect("the row's folder of the process stands, so the desk asks");
        assert!(lender.lend().is_none(), "no answer lends no token");
    });
}

#[test]
fn the_tehasbot_command_file_records_a_child_of_the_process() {
    // The guard's name carries the asker's own word: a child started by a
    // broken arm runs it, and the line below is the record of that child.
    // The law's proof that no child stood is that this never writes.
    if std::env::var(ARM_CHILD).is_err() {
        return;
    }
    if !std::env::args().any(|a| a == "tehasbot") {
        return;
    }
    let record = std::env::var(ARM_RECORD).expect("the marker names its record");
    let said = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(record)
    {
        use std::io::Write as _;
        let _ = writeln!(file, "asked: {said}");
    }
}
