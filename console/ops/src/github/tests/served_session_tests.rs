//! The laws of the session's token on the branch that keeps the operator's
//! site (tehas-factory #4884): the development start and the plan start ask
//! the GitHub adapter, the container's name holds the answer unchanged, a
//! refused grant, an answer that holds no token and an answer whose expiry
//! is not ahead each stop the session with named words and put nothing in
//! the environment, a host that cannot be reached stops it too, and where
//! no adapter host stands the direct helper pair runs and the environment
//! reads the same. The served path answers on the ports' fake; the fake
//! GitHub beside every law counts what the App path would have asked: on
//! the served branch it is nothing, on the direct branch it is the pair.

use super::super::{
    clear_law_now, clear_the_session_site, give_session_tokens, hold_the_session_site, set_law_now,
};
use super::{app_of, fake, Fake, API, INSTALLED, MINTED, SLUG};
use std::fs;
use std::sync::Arc;
use tehas_core::home::{Home, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_ports::fake::{FakeSite, Fault, Faulty, IdentityOp, MemoryTokens, Op, World};
use tehas_ports::Refusal;

/// The secret the direct path's fake mints, and the word the ports' fake
/// names its first mint: the served laws hold the container's name to the
/// latter and the direct half of the first law to the former.
const MINTED_ONCE: &str = "minted-1";
const APP_MINT: &str = "ghs_new";

/// The stale values the laws plant in the environment before the command
/// runs: a refusal must leave both standing, and neither may reach a line.
const STALE_APP: &str = "ghs_law_stale_app";
const STALE_CYCLE: &str = "ghs_law_stale_cycle";

/// The time the ports' fake opens its world at: the laws' fixed clock rides
/// beside it, so an expiry is ahead or past by the law's choice alone.
const WORLD_NOW: i64 = 1_000_000;

/// The names one law holds in the environment, cleared when it ends.
fn env_names() -> [&'static str; 13] {
    [
        "TEHAS_HOME",
        "TEHAS_REPO",
        "TEHAS_GITHUB_APP_ID",
        "TEHAS_GITHUB_APP_KEY",
        "TEHAS_ADAPTER_UPSTREAM",
        "TEHAS_ADAPTER_SOCK_DIR",
        "TEHAS_READ_ONLY",
        "TEHAS_RELEASE_REPO",
        "TEHAS_GITHUB_RENEW_EVERY",
        "TEHAS_TEST_FEATURES",
        "TEHAS_TEST_GH_STUB",
        "GH_TOKEN",
        tehas_core::sandbox::CYCLE_TOKEN,
    ]
}

/// The settings of one law. The environment is the process's, so one law
/// holds it at a time (the `API` lock); the child inherits it whole.
struct Env;

impl Env {
    /// An instance with the adapter host installed and on for its home and
    /// the host's socket directory in the environment: the branch that
    /// keeps the operator's site. The App's settings stand beside it and
    /// its key is readable: only the code can keep the App from being
    /// asked, so the App must be able to answer.
    fn served(home: &TestDir, key: &std::path::Path) -> Env {
        Env::base(home);
        std::env::set_var("TEHAS_GITHUB_APP_KEY", key);
        std::env::set_var(tehas_core::features::TEST_VAR, "adapter");
        fs::create_dir_all(home.join("libexec")).expect("the libexec directory is made");
        fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
        fs::create_dir_all(home.join("sock")).expect("the socket directory is made");
        std::env::set_var("TEHAS_ADAPTER_SOCK_DIR", home.join("sock"));
        Env
    }

    /// The same instance with no adapter host: no program, no socket
    /// directory, no feature named. The direct helper pair runs as today,
    /// and its renewer keeps still for the law's life.
    fn plain(home: &TestDir, key: &std::path::Path) -> Env {
        Env::base(home);
        std::env::set_var("TEHAS_GITHUB_APP_KEY", key);
        std::env::set_var("TEHAS_GITHUB_RENEW_EVERY", "3600");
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
        // A held site and a law's clock belong to the child process, but
        // the parent's own run of the crate test harness must never leak
        // one into the next law either.
        clear_the_session_site();
        clear_law_now();
    }
}

fn clear_env() {
    for name in env_names() {
        std::env::remove_var(name);
    }
}

/// One `give_session_tokens` in a child of this test binary, so its
/// standard error and standard output are the law's to read whole and the
/// environment the command sees is the law's to plant. The parent's
/// environment rides; the marker names the site the child holds and the
/// fixed clock it reads, if any.
fn give_in_child(site: &str, now: Option<i64>) -> (i32, Vec<u8>, Vec<u8>) {
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args([
        "--exact",
        "github::tests::served_session_tests::the_child_gives_a_served_session",
        "--nocapture",
    ])
    .env("TEHAS_SERVED_CHILD", "1")
    .env("TEHAS_LAW_SITE", site)
    .env("GH_TOKEN", STALE_APP)
    .env(tehas_core::sandbox::CYCLE_TOKEN, STALE_CYCLE)
    .stdin(std::process::Stdio::null());
    if let Some(at) = now {
        cmd.env("TEHAS_LAW_NOW", at.to_string());
    }
    let out = cmd.output().expect("the child runs");
    (out.status.code().unwrap_or(-1), out.stdout, out.stderr)
}

#[test]
fn the_child_gives_a_served_session() {
    // Only the laws below run it with the marker; alone it is nothing.
    if std::env::var("TEHAS_SERVED_CHILD").is_err() {
        return;
    }
    let world = World::new();
    match std::env::var("TEHAS_LAW_SITE").as_deref() {
        Ok("grant") => hold_the_session_site(Arc::new(FakeSite::new(&world))),
        Ok("refused") => hold_the_session_site(Arc::new(Faulty::new(FakeSite::new(&world)).on(
            Op::Identity(IdentityOp::Token),
            Fault::Refused(Refusal::Unsupported),
        ))),
        Ok("empty") => {
            // The store answers before any mint, so the site hands out the
            // credential it was seeded with: the empty text, ahead of time.
            let store = Arc::new(MemoryTokens::new(world.clock()));
            store.seed(
                tehas_ports::Covers::Site(tehas_ports::SiteId::new(
                    world.project().as_str(),
                )),
                tehas_ports::Scope::Session,
                tehas_ports::Token::new(
                    tehas_ports::Secret::new(""),
                    tehas_ports::At::new(WORLD_NOW + 3600),
                ),
            );
            hold_the_session_site(Arc::new(FakeSite::new(&world).with_tokens(store)));
        }
        _ => {}
    }
    if let Ok(now) = std::env::var("TEHAS_LAW_NOW") {
        set_law_now(now.parse().expect("a law's clock is a number"));
    }
    let rc = match give_session_tokens("tehas dev") {
        Ok(()) => 0u8,
        Err(rc) => rc,
    };
    let gh = std::env::var("GH_TOKEN").unwrap_or_else(|_| "(none)".to_string());
    let cycle =
        std::env::var(tehas_core::sandbox::CYCLE_TOKEN).unwrap_or_else(|_| "(none)".to_string());
    tehas_core::outln!("rc={rc} gh={gh} cycle={cycle}");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    std::process::exit(rc as i32);
}

/// The child's answer lines: everything it said beside the harness's own.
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

fn law<T>(routes: &[(&str, u16, &str)], run: impl FnOnce(&Fake) -> T) -> T {
    let _held = API.lock().unwrap_or_else(|e| e.into_inner());
    let f = fake(routes);
    std::env::set_var("TEHAS_GITHUB_API", &f.url);
    run(&f)
}

/// The session directory of the law's home, named by its owner.
fn session_dir(home: &TestDir) -> std::path::PathBuf {
    Home::new(home.path().to_path_buf()).token_dir(TokenDir::Session)
}

/// A served start gets the token from the adapter's answer: the container's
/// name holds it unchanged, the host's own name holds none, the answered
/// token stands kept beside the mount, and the App is asked nothing. The
/// same law then turns the adapter host off: the direct helper pair runs
/// and the environment reads the same as the direct laws pin it, so the
/// kept site is what the direct run never asks.
#[test]
fn a_served_start_takes_the_session_token_from_the_adapter_answer() {
    let d = TestDir::new("gh-served-give");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED], |f| {
        let served = Env::served(&d, &app.key);
        // The law's clock rides with the world's: the answer is ahead alone.
        let (rc, out, err) = give_in_child("grant", Some(WORLD_NOW));
        let err = String::from_utf8_lossy(&err).to_string();
        assert_eq!(rc, 0, "{err}");
        assert_eq!(
            child_out(&out),
            vec![format!("rc=0 gh=(none) cycle={MINTED_ONCE}")],
            "the adapter's answer did not reach the container's name unchanged: {err}"
        );
        let kept = session_dir(&d);
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap_or_default(),
            format!("{MINTED_ONCE}\n"),
            "the answered token is not kept beside the mount the container reads"
        );
        let expires = fs::read_to_string(kept.join("token.expires")).unwrap_or_default();
        assert!(
            expires
                .trim()
                .parse::<i64>()
                .is_ok_and(|until| until > WORLD_NOW),
            "the kept expiry does not stand ahead of the answer: {expires:?}"
        );
        for secret in [APP_MINT, STALE_APP, STALE_CYCLE] {
            assert!(!err.contains(secret), "a line carries a token: {err}");
        }
        assert!(
            f.hits.lock().unwrap().is_empty(),
            "the App was asked on the served branch: {:?}",
            f.hits.lock().unwrap()
        );
        drop(served);

        // Unserved, in a home with no adapter host standing: the direct
        // helper pair runs and the environment reads the same as it did.
        let plain_home = TestDir::new("gh-served-direct");
        let _plain = Env::plain(&plain_home, &app.key);
        f.hits.lock().unwrap().clear();
        let (rc, out, err) = give_in_child("grant", None);
        let err = String::from_utf8_lossy(&err).to_string();
        assert_eq!(rc, 0, "{err}");
        assert_eq!(
            child_out(&out),
            vec![format!("rc=0 gh={APP_MINT} cycle={APP_MINT}")],
            "the direct helpers did not run as they did: {err}"
        );
        assert!(
            !f.hits.lock().unwrap().is_empty(),
            "the direct path asked no token of the App"
        );
    });
}

/// A refused grant stops the session with named words: the command exits
/// non-zero, one line names the session's token and the site's reason and
/// no token, and neither environment name is touched, so nothing of the
/// container's environment comes from the refused ask.
#[test]
fn a_served_refused_grant_stops_the_session_with_named_words_and_puts_nothing_in_the_environment() {
    let d = TestDir::new("gh-served-refused");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED], |f| {
        let _env = Env::served(&d, &app.key);
        let (rc, out, err) = give_in_child("refused", None);
        assert_ne!(rc, 0, "a refused grant let the session through");
        assert_eq!(
            child_out(&out),
            vec![format!("rc={rc} gh={STALE_APP} cycle={STALE_CYCLE}")],
            "the refused ask put something in the environment"
        );
        let err = String::from_utf8_lossy(&err).to_string();
        assert!(
            err.contains("the session's token was not granted by the adapter"),
            "{err}"
        );
        assert!(
            err.contains("not supported here"),
            "the site's reason is not named: {err}"
        );
        for secret in [MINTED_ONCE, APP_MINT, STALE_APP, STALE_CYCLE] {
            assert!(!err.contains(secret), "a line carries a token: {err}");
        }
        assert!(
            f.hits.lock().unwrap().is_empty(),
            "the App was asked after a refusal: {:?}",
            f.hits.lock().unwrap()
        );
    });
}

/// An expired answer is the refusal it is: an answer whose expiry the
/// command's clock has passed stops the session with the same named words
/// and puts nothing in the environment or beside the mount.
#[test]
fn a_served_expired_answer_is_the_refusal_it_is() {
    let d = TestDir::new("gh-served-expired");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED], |f| {
        let _env = Env::served(&d, &app.key);
        // The world's first mint lives one hour past the world's clock; the
        // law's clock stands past that, so the answer is expired alone.
        let (rc, out, err) = give_in_child("grant", Some(WORLD_NOW + 3600 + 60));
        assert_ne!(rc, 0, "an expired answer let the session through");
        assert_eq!(
            child_out(&out),
            vec![format!("rc={rc} gh={STALE_APP} cycle={STALE_CYCLE}")],
            "the expired answer put something in the environment"
        );
        let err = String::from_utf8_lossy(&err).to_string();
        assert!(
            err.contains("the session's token was not granted by the adapter"),
            "{err}"
        );
        assert!(
            err.contains("its answer held no expiry ahead"),
            "the expired answer is not refused for its expiry: {err}"
        );
        assert!(
            !session_dir(&d).join("token").exists(),
            "an expired answer was kept beside the mount"
        );
        for secret in [MINTED_ONCE, APP_MINT, STALE_APP, STALE_CYCLE] {
            assert!(!err.contains(secret), "a line carries a token: {err}");
        }
        assert!(
            f.hits.lock().unwrap().is_empty(),
            "the App was asked after an expired answer"
        );
    });
}

/// An answer that holds no token is the stop it must be, not a token of
/// the empty text: the command exits non-zero, one line names the session's
/// token and the answer's lack, nothing stands kept beside the mount, and
/// neither environment name is touched.
#[test]
fn a_served_answer_that_holds_no_token_stops_the_session_and_keeps_nothing() {
    let d = TestDir::new("gh-served-no-token");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED], |f| {
        let _env = Env::served(&d, &app.key);
        // The seeded answer's expiry rides ahead of the law's clock: what
        // the answer lacks is the token itself, not its time.
        let (rc, out, err) = give_in_child("empty", Some(WORLD_NOW));
        assert_ne!(rc, 0, "an answer holding no token let the session through");
        assert_eq!(
            child_out(&out),
            vec![format!("rc={rc} gh={STALE_APP} cycle={STALE_CYCLE}")],
            "the answer with no token put something in the environment"
        );
        let err = String::from_utf8_lossy(&err).to_string();
        assert!(
            err.contains("the session's token was not granted by the adapter"),
            "{err}"
        );
        assert!(
            err.contains("its answer held no token"),
            "the empty answer is not refused for holding no token: {err}"
        );
        assert!(
            !session_dir(&d).join("token").exists(),
            "the answer with no token was kept beside the mount"
        );
        for secret in [MINTED_ONCE, APP_MINT, STALE_APP, STALE_CYCLE] {
            assert!(!err.contains(secret), "a line carries a token: {err}");
        }
        assert!(
            f.hits.lock().unwrap().is_empty(),
            "the App was asked after an answer that held no token"
        );
    });
}

/// The branch stops fail closed where the site cannot be reached: with the
/// adapter host installed and its directory named but no host answering,
/// the session stops with a named line and 78, nothing is put in the
/// environment, and the App is asked nothing: the served run never falls
/// back to minting by hand.
#[test]
fn a_served_session_without_a_reachable_host_stops_named_and_asks_no_app() {
    let d = TestDir::new("gh-served-down");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED], |f| {
        let _env = Env::served(&d, &app.key);
        let (rc, out, err) = give_in_child("none", None);
        assert_eq!(rc, 78, "the unreachable host did not stop the session");
        assert_eq!(
            child_out(&out),
            vec![format!("rc=78 gh={STALE_APP} cycle={STALE_CYCLE}")],
            "the unreachable host put something in the environment"
        );
        let err = String::from_utf8_lossy(&err).to_string();
        assert!(err.contains("the adapter is not reachable"), "{err}");
        for secret in [APP_MINT, STALE_APP, STALE_CYCLE] {
            assert!(!err.contains(secret), "a line carries a token: {err}");
        }
        assert!(
            f.hits.lock().unwrap().is_empty(),
            "the App answered for a host that never answered: {:?}",
            f.hits.lock().unwrap()
        );
    });
}
