//! The laws of the session's token on the branch that keeps the adapter
//! host (tehas-factory #4986): the development start and the plan start
//! mint it themselves, in the starting process, as the site's design says
//! (plugin spec 10.2: no secret crosses the socket, core mints the
//! tokens). The container's name holds the minted token, the token stands
//! kept beside the mount the container reads, and the App's own token
//! never stands in `GH_TOKEN`. A mint that answers with no token, an
//! answer past its expiry and a directory that cannot be kept in each stop
//! the start with a named line and hold nothing in the environment or
//! beside the mount. Where no adapter host stands the direct helper pair
//! runs as today. The fake GitHub beside every law answers the App's mint
//! and counts what was asked.

use super::super::{give_session_tokens, time};
use super::{app_of, fake, Fake, API, INSTALLED, MINTED_WITH_ID, SLUG};
use std::fs;
use tehas_core::home::{Home, TokenDir};
use tehas_core::testdir::TestDir;

/// The token the fake GitHub mints on the App path's ask.
const MINTED_TOKEN: &str = "ghs_new";

/// The mint route and its two refusals: the answer that holds no token,
/// and the answer whose expiry the clock has passed.
const NO_TOKEN: (&str, u16, &str) = (
    "POST /app/installations/77/access_tokens",
    201,
    r#"{"expires_at":"2099-01-01T00:00:00Z"}"#,
);
const PAST_EXPIRY: (&str, u16, &str) = (
    "POST /app/installations/77/access_tokens",
    201,
    r#"{"token":"ghs_new","expires_at":"2020-01-01T00:00:00Z","repositories":[{"id":123456,"full_name":"acme/widget"}]}"#,
);

/// The stale values the laws plant in the environment before the command
/// runs: a refusal must leave nothing of a token standing, and neither
/// value may reach a line.
const STALE_APP: &str = "ghs_law_stale_app";
const STALE_CYCLE: &str = "ghs_law_stale_cycle";

/// The names one law holds in the environment, cleared when it ends.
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
    /// keeps the adapter host. The App's settings stand beside it and its
    /// key is readable: core mints through the App path here, so the App
    /// must be able to answer. The renewer keeps still for the law's life.
    fn served(home: &TestDir, key: &std::path::Path) -> Env {
        Env::base(home);
        std::env::set_var("TEHAS_ADAPTER_APP_KEY", key);
        std::env::set_var(tehas_core::features::TEST_VAR, "adapter");
        std::env::set_var("TEHAS_ADAPTER_RENEW_EVERY", "3600");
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
        std::env::set_var("TEHAS_ADAPTER_APP_KEY", key);
        std::env::set_var("TEHAS_ADAPTER_RENEW_EVERY", "3600");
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
/// environment rides; `who` names the start the child runs, and the stale
/// tokens ride in the environment a refusal must leave nothing of.
fn give_in_child(who: &str) -> (i32, Vec<u8>, Vec<u8>) {
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args([
        "--exact",
        "github::tests::served_session_tests::the_child_gives_a_served_session",
        "--nocapture",
    ])
    .env("TEHAS_SERVED_CHILD", "1")
    .env("TEHAS_LAW_WHO", who)
    .env("GH_TOKEN", STALE_APP)
    .env(tehas_core::sandbox::CYCLE_TOKEN, STALE_CYCLE)
    .stdin(std::process::Stdio::null());
    let out = cmd.output().expect("the child runs");
    (out.status.code().unwrap_or(-1), out.stdout, out.stderr)
}

#[test]
fn the_child_gives_a_served_session() {
    // Only the laws below run it with the marker; alone it is nothing.
    if std::env::var("TEHAS_SERVED_CHILD").is_err() {
        return;
    }
    let who: &'static str = match std::env::var("TEHAS_LAW_WHO").as_deref() {
        Ok("plan") => "tehas plan",
        _ => "tehas dev",
    };
    let rc = match give_session_tokens(who) {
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
    std::env::set_var("TEHAS_ADAPTER_API", &f.url);
    run(&f)
}

/// The session directory of the law's home, named by its owner.
fn session_dir(home: &TestDir) -> std::path::PathBuf {
    Home::new(home.path().to_path_buf()).token_dir(TokenDir::Session)
}

/// No line the command says carries a token.
fn no_secret_in(err: &str) {
    for secret in [MINTED_TOKEN, STALE_APP, STALE_CYCLE] {
        assert!(!err.contains(secret), "a line carries a token: {err}");
    }
}

/// The development start on a host that keeps the adapter host mints the
/// session's token in its own process: the container's name holds it, the
/// host's own name holds none, the minted token stands kept beside the
/// mount with its expiry ahead, and the App mint was asked for it.
#[test]
fn a_served_development_start_holds_the_session_token_core_minted() {
    let d = TestDir::new("gh-served-give-dev");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::served(&d, &app.key);
        let (rc, out, err) = give_in_child("dev");
        let err = String::from_utf8_lossy(&err).to_string();
        assert_eq!(rc, 0, "{err}");
        assert_eq!(
            child_out(&out),
            vec![format!("rc=0 gh=(none) cycle={MINTED_TOKEN}")],
            "the minted token did not reach the container's name, or the App's own stood in GH_TOKEN: {err}"
        );
        let kept = session_dir(&d);
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap_or_default(),
            format!("{MINTED_TOKEN}\n"),
            "the minted token is not kept beside the mount the container reads"
        );
        let expires = fs::read_to_string(kept.join("token.expires")).unwrap_or_default();
        assert!(
            expires
                .trim()
                .parse::<i64>()
                .is_ok_and(|until| until > time::now()),
            "the kept expiry does not stand ahead: {expires:?}"
        );
        assert_eq!(
            f.count("POST /app/installations/77/access_tokens"),
            1,
            "the session's token was not minted by core: {err}"
        );
        no_secret_in(&err);
    });
}

/// The plan start on a host that keeps the adapter host mints the same
/// pair the same way: the container's name holds the minted token, no
/// name of the App's own stands in the environment, and the token is kept
/// beside the mount.
#[test]
fn a_served_plan_start_holds_the_session_token_core_minted() {
    let d = TestDir::new("gh-served-give-plan");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::served(&d, &app.key);
        let (rc, out, err) = give_in_child("plan");
        let err = String::from_utf8_lossy(&err).to_string();
        assert_eq!(rc, 0, "{err}");
        assert_eq!(
            child_out(&out),
            vec![format!("rc=0 gh=(none) cycle={MINTED_TOKEN}")],
            "the plan start lost the minted token or took the App's own: {err}"
        );
        let kept = session_dir(&d);
        assert_eq!(
            fs::read_to_string(kept.join("token")).unwrap_or_default(),
            format!("{MINTED_TOKEN}\n"),
            "the minted token is not kept beside the mount the container reads"
        );
        assert_eq!(
            f.count("POST /app/installations/77/access_tokens"),
            1,
            "the plan's session token was not minted by core: {err}"
        );
        no_secret_in(&err);
    });
}

/// A mint that answers with no token is the stop it must be: the start
/// exits non-zero with one named line, neither environment name holds a
/// token, and nothing stands kept beside the mount.
#[test]
fn a_served_mint_that_answers_with_no_token_stops_the_start_and_holds_nothing() {
    let d = TestDir::new("gh-served-no-token");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, NO_TOKEN], |_f| {
        let _env = Env::served(&d, &app.key);
        let (rc, out, err) = give_in_child("dev");
        assert_ne!(rc, 0, "an answer with no token let the session through");
        assert_eq!(
            child_out(&out),
            vec![format!("rc={rc} gh=(none) cycle=(none)")],
            "the refused mint left a token in the environment"
        );
        let err = String::from_utf8_lossy(&err).to_string();
        assert!(
            err.contains("tehas dev: the session's token was not minted"),
            "{err}"
        );
        assert!(
            err.contains("GitHub's answer for the app's token held no token and expiry"),
            "the answer with no token is not named by the mint: {err}"
        );
        assert!(
            !session_dir(&d).join("token").exists(),
            "the answer with no token was kept beside the mount"
        );
        no_secret_in(&err);
    });
}

/// An answer past its expiry is the refusal it is: no expired token is
/// handed to a container or kept beside its mount, and neither
/// environment name holds one.
#[test]
fn a_served_mint_whose_answer_is_past_its_expiry_stops_the_start_and_holds_nothing() {
    let d = TestDir::new("gh-served-past-expiry");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, PAST_EXPIRY], |_f| {
        let _env = Env::served(&d, &app.key);
        let (rc, out, err) = give_in_child("plan");
        assert_ne!(rc, 0, "an answer past its expiry let the session through");
        assert_eq!(
            child_out(&out),
            vec![format!("rc={rc} gh=(none) cycle=(none)")],
            "the expired mint left a token in the environment"
        );
        let err = String::from_utf8_lossy(&err).to_string();
        assert!(
            err.contains("tehas plan: the session's token was not minted"),
            "{err}"
        );
        assert!(
            err.contains("GitHub's answer for the app's token held no token and expiry"),
            "the expired answer is not named by the mint: {err}"
        );
        assert!(
            !session_dir(&d).join("token").exists(),
            "the expired answer was kept beside the mount"
        );
        no_secret_in(&err);
    });
}

/// A directory that cannot be kept in stops the start too: the mint
/// answers with a token and expiry, the kept pair cannot be moved into
/// place, and the session starts with nothing in the environment and
/// nothing beside the mount.
#[test]
fn a_served_start_stops_when_the_directory_cannot_be_kept_and_holds_nothing() {
    let d = TestDir::new("gh-served-keep-fails");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |_f| {
        let _env = Env::served(&d, &app.key);
        // A plain file stands where the kept pair goes: the directory
        // cannot be made, and no token is kept or handed out.
        let kept = session_dir(&d);
        fs::create_dir_all(kept.parent().expect("the state directory has a home")).unwrap();
        fs::write(&kept, "law").expect("the file stands at the name");
        let (rc, out, err) = give_in_child("dev");
        assert_ne!(
            rc, 0,
            "a directory that cannot be kept in let the session through"
        );
        assert_eq!(
            child_out(&out),
            vec![format!("rc={rc} gh=(none) cycle=(none)")],
            "the failed keep left a token in the environment"
        );
        let err = String::from_utf8_lossy(&err).to_string();
        assert!(
            err.contains("tehas dev: the session's token was not minted"),
            "{err}"
        );
        assert!(
            err.contains("cannot be kept in"),
            "the failed keep is not named: {err}"
        );
        assert_eq!(
            fs::read_to_string(session_dir(&d)).unwrap_or_default(),
            "law",
            "a token or its expiry was written at the name that cannot be a directory"
        );
        no_secret_in(&err);
    });
}

/// Where no adapter host stands, the direct helper pair runs as it did:
/// the App's own token stands in `GH_TOKEN`, the narrowed one in the
/// container's name, and the App is asked for both.
#[test]
fn a_start_with_no_adapter_host_running_asks_the_app_as_before() {
    let d = TestDir::new("gh-served-direct");
    let app = app_of(&d);
    law(&[SLUG, INSTALLED, MINTED_WITH_ID], |f| {
        let _env = Env::plain(&d, &app.key);
        let (rc, out, err) = give_in_child("dev");
        let err = String::from_utf8_lossy(&err).to_string();
        assert_eq!(rc, 0, "{err}");
        assert_eq!(
            child_out(&out),
            vec![format!("rc=0 gh={MINTED_TOKEN} cycle={MINTED_TOKEN}")],
            "the direct helpers did not run as they did: {err}"
        );
        assert!(
            !f.hits.lock().unwrap().is_empty(),
            "the direct path asked no token of the App"
        );
        no_secret_in(&err);
    });
}
