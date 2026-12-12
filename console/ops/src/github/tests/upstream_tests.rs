//! The laws of the upstream mint path (#4421 G2b): with
//! `TEHAS_ADAPTER_UPSTREAM` naming an upstream, `github-token --cycle`
//! and `--session` mint through the mint port the host serves, the App
//! is asked nothing and reads no key, the App-only asks refuse with a
//! named reason, and a refusal keeps no token and is not asked again
//! inside its minute. Without the setting every law above these stands
//! as it was.
//!
//! The host stands in for the adapter: the five sockets bound in a
//! directory of their own, each answered by `serve::answer_with` with a
//! `Minter` of the law's. The frame the mint port saw is what the law
//! reads: the choice of the cycle's two tables, the bound it carried,
//! and the addresses resolved for it. A fake GitHub beside every law
//! counts what the App path would have asked: with an upstream named it
//! must be nothing.

use super::super::{
    clear_law_resolver, env_lookup, law_resolve, main, no_route, refused_line, set_law_resolver,
    time, token, Caller, Narrowing, UpstreamMint, FAILED_FILE, READ_ONLY_MARK, UPSTREAM_MARK,
};
use super::{app_of, fake, Fake, API, INSTALLED, MINTED, SLUG};
use serde_json::Value;
use std::collections::VecDeque;
use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::os::unix::fs::DirBuilderExt;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tehas_adapter_api::http::wire::{Cause, Fault, Stamp};
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::mint::Minter;
use tehas_adapter_api::{serve, sockets};
use tehas_core::home::{Home, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{At, Secret, Sent, Token};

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

fn env_names() -> [&'static str; 8] {
    [
        "TEHAS_HOME",
        "TEHAS_REPO",
        "TEHAS_GITHUB_APP_ID",
        "TEHAS_GITHUB_APP_KEY",
        "TEHAS_ADAPTER_UPSTREAM",
        "TEHAS_ADAPTER_SOCK_DIR",
        "TEHAS_READ_ONLY",
        "TEHAS_RELEASE_REPO",
    ]
}

impl Env {
    /// An instance that names an upstream, with the App's settings beside
    /// it: the key stands at no readable file, so any path that read it
    /// would say so.
    fn upstream(home: &TestDir, sock: &std::path::Path) -> Env {
        Env::base(home);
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
        std::env::set_var("TEHAS_GITHUB_APP_ID", "77");
        std::env::set_var("TEHAS_GITHUB_APP_KEY", home.join("no-such-key.pem"));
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
    bound: Option<Vec<(String, String)>>,
    resolved: Vec<(String, Vec<IpAddr>)>,
}

/// What the mint answers: a token with its expiry, or the fault the
/// upstream path gave.
#[derive(Clone)]
enum Reply {
    Yes(String, i64),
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

impl Minter for Rig {
    fn cycle(&self, read_only: bool, stamp: &Stamp, _until: Option<i64>) -> Result<Token, Fault> {
        self.asked.lock().unwrap().push(Asked {
            read_only,
            bound: stamp.bound.clone(),
            resolved: stamp.resolved.clone(),
        });
        let reply = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Reply::No(Fault::Upstream(Sent::No, Cause::MintFailed)));
        match reply {
            Reply::Yes(secret, until) => Ok(Token::new(Secret::new(secret), At::new(until))),
            Reply::No(fault) => Err(fault),
        }
    }
}

/// The host of a law: the five sockets bound and served, the mint
/// answering from the rig. The sockets go with the directory.
fn host(rig: Arc<Rig>) -> TestDir {
    let d = law_dir("sock");
    // The bind takes no directory it may not trust: the sockets go in a
    // directory of the law's own, made 0700.
    let sock = d.join("s");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket dir");
    for (socket, listener) in sockets::bind(&sock).expect("the sockets bind").into_bound() {
        let rig = Arc::clone(&rig);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let rig = Arc::clone(&rig);
                std::thread::spawn(move || {
                    let world = World::same_item();
                    let site = FakeSite::new(&world);
                    let desk = Desk::new(Duration::from_secs(540));
                    serve::answer_with(stream, socket, &site, &desk, Some(rig.as_ref()));
                });
            }
        });
    }
    d
}

fn sock_of(d: &TestDir) -> std::path::PathBuf {
    d.path().join("s")
}

fn rig_with(replies: Vec<Reply>) -> (Arc<Rig>, TestDir) {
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
    std::env::set_var("TEHAS_GITHUB_API", &f.url);
    run(&f)
}

fn yes() -> Reply {
    Reply::Yes(PLANTED.to_string(), time::now() + 3600)
}

fn table(read_only: bool) -> Vec<(String, String)> {
    Caller::Cycle
        .permissions(read_only)
        .iter()
        .map(|(name, level)| (name.to_string(), level.to_string()))
        .collect()
}

/// (a) The cycle's token is minted through the port: one frame, the
/// cycle's ask, the token kept under the upstream mark, and the fake
/// GitHub asked nothing at all.
#[test]
fn the_cycle_token_is_minted_through_the_port_and_the_app_is_asked_nothing() {
    let d = law_dir("cycle-mint");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[SLUG, INSTALLED, MINTED], |f| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        assert_eq!(main(&words(&["--cycle"])), 0);
        let asked = rig.ask();
        assert_eq!(asked.len(), 1, "one mint frame");
        assert!(!asked[0].read_only);
        assert_eq!(
            asked[0].bound.clone().unwrap(),
            table(false),
            "the frame carried the cycle's writable bound"
        );
        assert_eq!(
            asked[0].resolved,
            vec![(
                "adapter.example.org".to_string(),
                vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))]
            )],
            "the frame resolved the upstream's name"
        );
        assert_eq!(f.count(MINTED.0), 0, "the App mint was asked");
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

/// (b) One permissions source: the bound the frame carries is the one
/// `Narrowing::body` builds its mint body from, on the cycle's tables,
/// and the `read_only` ask alone decides which table it is.
#[test]
fn the_frame_carries_the_body_bound_and_the_read_only_ask_alone_decides_it() {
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
            let body = Narrowing::of("acme/widget", Caller::Cycle, read_only)
                .unwrap()
                .body();
            let json: Value = serde_json::from_str(&body).unwrap();
            let mut from_body: Vec<(String, String)> = json["permissions"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                .collect();
            let mut from_frame = asked[0].bound.clone().expect("a bound");
            from_body.sort();
            from_frame.sort();
            assert_eq!(from_frame, from_body, "read_only: {read_only}");
            assert_eq!(asked[0].bound.clone().unwrap(), table(read_only));
        });
        if read_only {
            assert!(kept_dir(&d, TokenDir::Cycle).join(READ_ONLY_MARK).exists());
        }
    }
}

/// (c) The asks the App mints alone have no route through an upstream:
/// each refuses with 78, mints nothing and asks the fake GitHub nothing.
#[test]
fn the_app_only_asks_have_no_route_and_ask_nothing() {
    for given in [
        &[][..],
        &["--access"][..],
        &["--release"][..],
        &["--login"][..],
        &["--check"][..],
        &["--cycle", "--check"][..],
    ] {
        let d = law_dir("no-route");
        let (rig, sock) = rig_with(vec![yes()]);
        law(&[SLUG, INSTALLED, MINTED], |f| {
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
    assert_eq!(no_route("the host's own token"), 78);
}

/// (d) The App's settings are needed on the App path alone: upstream, a
/// host that names no App still mints; direct, the old refusal stands.
#[test]
fn the_upstream_ask_needs_no_app_and_the_direct_ask_still_does() {
    let d = law_dir("up-noapp");
    let (rig, sock) = rig_with(vec![yes()]);
    law(&[], |_| {
        let _env = Env::upstream(&d, &sock_of(&sock));
        std::env::remove_var("TEHAS_GITHUB_APP_ID");
        std::env::remove_var("TEHAS_GITHUB_APP_KEY");
        assert_eq!(main(&words(&["--cycle"])), 0);
        assert_eq!(rig.ask().len(), 1);
    });
    let d = law_dir("direct-noapp");
    law(&[], |_| {
        let _env = Env::direct(&d);
        std::env::remove_var("TEHAS_GITHUB_APP_ID");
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
    ];
    for (fault, cause) in cases {
        let d = law_dir("refusal");
        let (rig, sock) = rig_with(vec![Reply::No(fault)]);
        law(&[SLUG, INSTALLED, MINTED], |f| {
            let _env = Env::upstream(&d, &sock_of(&sock));
            // The cause rides the end in the host's own words.
            let mint = UpstreamMint::of(&env_lookup, law_resolve()).expect("an upstream");
            assert_eq!(mint.ask(&sock_of(&sock), false).unwrap_err(), cause);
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
            assert_eq!(f.count(MINTED.0), 0, "{cause}: the App mint was asked");
            // Inside the minute the next command asks nothing of the host.
            assert_eq!(main(&words(&["--cycle"])), 1, "{cause}");
            assert_eq!(rig.ask().len(), 1, "{cause}: asked again inside the minute");
            // Past the minute the file is old and a mint is asked anew.
            fs::write(kept.join(FAILED_FILE), (time::now() - 61).to_string()).unwrap();
            assert_eq!(main(&words(&["--cycle"])), 1, "{cause}");
            assert_eq!(rig.ask().len(), 2, "{cause}: no mint after the minute");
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
    law(&[SLUG, INSTALLED, MINTED], |f| {
        {
            let _env = Env::upstream(&d, &sock_of(&sock));
            assert_eq!(main(&words(&["--cycle"])), 0);
        }
        assert!(kept_dir(&d, TokenDir::Cycle).join(UPSTREAM_MARK).exists());
        let _env = Env::direct(&d);
        let app = app_of(&d);
        let narrowing = Narrowing::of("acme/widget", Caller::Cycle, false).unwrap();
        let kept = kept_dir(&d, TokenDir::Cycle);
        let got = token(&app, &kept, &kept, &narrowing).expect("the App mints its own");
        assert_ne!(got, PLANTED, "the upstream token was handed out");
        assert_eq!(got, "ghs_new");
        assert_eq!(f.count(MINTED.0), 1);
        assert!(
            !kept.join(UPSTREAM_MARK).exists(),
            "the mark stands on a direct token"
        );
    });
}

/// (g) The words of a refusal name the path and the cause and never the
/// token: the lines the command says carry no secret, and an end that
/// refused names the cause alone.
#[test]
fn the_lines_name_the_path_and_the_cause_and_never_the_token() {
    let line = refused_line("cycle token", "mint failed");
    assert!(
        line.contains("cycle token") && line.contains("upstream") && line.contains("mint failed")
    );
    assert!(!line.contains(PLANTED) && !line.contains("ghs_"), "{line}");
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
        let err = mint.ask(&sock_of(&sock), false).unwrap_err();
        assert!(!err.contains(PLANTED) && !err.contains("ghs_"), "{err}");
    });
}
