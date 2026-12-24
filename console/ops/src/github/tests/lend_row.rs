//! The laws of `--lend`, the token the host's supervisor lends its own
//! calls for a container: what it asks, where it is kept, and which of its
//! failures says the installation lacks a permission of it. No token here
//! is a real one, and the code host is the fake of the laws beside this
//! file.

use super::super::{check_of, chosen, no_route, port_scope, token, App, Ask, Narrowing};
use super::*;
use std::collections::BTreeMap;
use tehas_adapter_api::stamp::lent;
use tehas_core::token_ask::{NOT_GRANTED, NOT_INSTALLED};
use tehas_ports::Scope;

const INSTALLATION: &str = "GET /repos/acme/widget/installation";
const MINT: &str = "POST /app/installations/77/access_tokens";

/// The permissions of an App that was never given the reads of checks and
/// statuses.
const LACKS: &str = r#"{"id":77,"permissions":{"contents":"write","issues":"write","pull_requests":"write","actions":"read"}}"#;
/// The permissions of an App that holds all the lend asks, one above it.
const HOLDS: &str = r#"{"id":77,"permissions":{"contents":"write","issues":"write","pull_requests":"write","actions":"read","checks":"write","statuses":"read"}}"#;
const LACKS_LINE: &str = "tehas: the installation of the adapter's app on acme/widget lacks checks read, statuses read, so no token with it is lent";

fn lend(read_only: bool) -> Narrowing {
    let ask = Ask {
        lend: true,
        ..Ask::default()
    };
    chosen(&ask, "acme/widget", "", read_only).unwrap().0
}

fn mode(p: &Path) -> u32 {
    fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777
}

/// One ask of the lend's row against `f`, its token kept in `tokens`.
fn ask(f: &Fake, app: &App, d: &TestDir, tokens: &Path, read_only: bool) -> Result<String, u8> {
    against(f, || {
        token(app, tokens, d.path(), &lend(read_only), None, d.path())
    })
}

/// The mint asks exactly the lend's table on the one repository, kept in
/// the lend's own folder; no other flag is answered from that folder, and
/// no scope word makes the body.
#[test]
fn the_lend_asks_its_table_and_is_kept_in_a_folder_of_its_own() {
    for read_only in [false, true] {
        let (n, dir, lookup) = chosen(&asked(&["--lend"]), "acme/widget", "", read_only).unwrap();
        let body: Value = serde_json::from_str(&n.body()).unwrap();
        let table: BTreeMap<_, _> = lent(read_only).iter().copied().collect();
        assert_eq!(
            body,
            serde_json::json!({"repositories": ["widget"], "permissions": table}),
            "read only: {read_only}"
        );
        assert_eq!((dir, lookup), (TokenDir::Lend, TokenDir::App));
        assert_eq!(
            Narrowing::of("acme/widget", Scope::CycleMerge, read_only),
            None
        );
        for other in [&[][..], &["--cycle"], &["--session"], &["--read"]] {
            let (_, dir, _) = chosen(&asked(other), "acme/widget", "", read_only).unwrap();
            assert_ne!(dir, TokenDir::Lend, "{other:?}");
        }
    }
    for two in [
        ["--lend", "--cycle"],
        ["--read", "--lend"],
        ["--lend", "--lend"],
    ] {
        assert_eq!(words(&two.map(str::to_string)), Err(64), "{two:?}");
    }
    assert_eq!(no_route("--lend"), 78, "no road through an upstream");
}

/// The host's mint is asked the lend's scope once, and what it answers is
/// kept 0600 in a folder that is 0700 even where it stood open.
#[test]
fn the_lend_is_minted_on_the_port_and_kept_to_its_owner_alone() {
    let (d, f, app, _store) = pin_world("lend-port", &store_answer("\"222\""));
    let port = port_answers(port_token(
        "ghs_lend",
        Scope::CycleMerge,
        "acme/widget",
        "222",
    ));
    for stood in [false, true] {
        let tokens = d.join(format!("state-{stood}/adapter-lend"));
        if stood {
            fs::create_dir_all(&tokens).unwrap();
            fs::set_permissions(&tokens, fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(
            ask(&f, &app, &d, &tokens, false),
            Ok("ghs_lend".to_string())
        );
        assert_eq!(mode(&tokens), 0o700);
        for name in ["token", "token.expires", "user"] {
            assert_eq!(mode(&tokens.join(name)), 0o600, "{name}");
        }
        // The kept one answers next, and no mint is asked for it: a folder
        // opened since is its owner's alone again all the same.
        fs::set_permissions(&tokens, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            ask(&f, &app, &d, &tokens, false),
            Ok("ghs_lend".to_string())
        );
        assert_eq!(mode(&tokens), 0o700, "a kept token's folder");
    }
    assert_eq!(port.asked(), [Scope::CycleMerge, Scope::CycleMerge]);
    assert_eq!(f.count(MINT), 0, "the App minted nothing");
}

/// A read-only instance asks the read scope and never the lend's, marks
/// what it keeps as the cycle's is marked, and hands on no token that was
/// kept while it could write.
#[test]
fn a_read_only_instance_lends_the_read_only_table() {
    assert_eq!(port_scope(&lend(true)), Some(Scope::Read));
    assert_eq!(port_scope(&lend(false)), Some(Scope::CycleMerge));
    let (d, f, app, _store) = pin_world("lend-read-only", &store_answer("\"222\""));
    let tokens = d.join("adapter-lend");
    {
        let _port = port_answers(port_token(
            "ghs_wide",
            Scope::CycleMerge,
            "acme/widget",
            "222",
        ));
        assert_eq!(
            ask(&f, &app, &d, &tokens, false),
            Ok("ghs_wide".to_string())
        );
        assert!(!tokens.join(READ_ONLY_MARK).exists());
    }
    let port = port_answers(port_token("ghs_reads", Scope::Read, "acme/widget", "222"));
    assert_eq!(
        ask(&f, &app, &d, &tokens, true),
        Ok("ghs_reads".to_string())
    );
    assert_eq!(port.asked(), [Scope::Read]);
    assert!(tokens.join(READ_ONLY_MARK).exists());
    // The App's own mint in this process asks the read-only table too.
    let (own, none) = (d.join("own"), Untaken::NoConnection);
    let _port = port_of_law(Err(Outcome::Forbidden), Some(none), None);
    assert_eq!(ask(&f, &app, &d, &own, true), Ok("ghs_new".to_string()));
    assert_eq!(f.sent(MINT), [lend(true).body()]);
}

/// The status of its own is said for one thing alone: the mint refused,
/// and the installation, read under the App's own credential, lacks a
/// permission of the lend. One line names what it lacks, and nothing is
/// kept or minted beside it.
#[test]
fn a_refusal_the_installation_explains_has_a_status_of_its_own() {
    let (d, _, app, _store) = pin_world("lend-lacks", &store_answer("\"222\""));
    let f = fake(&[SLUG, (INSTALLATION, 200, LACKS), (MINT, 403, "{}")]);
    let refusals = [
        Outcome::Forbidden,
        Outcome::Refused(tehas_ports::Refusal::Unknown),
        Outcome::Unread(Unread::Inconsistent),
    ];
    for (n, why) in refusals.into_iter().enumerate() {
        let port = port_answers(Err(why));
        let tokens = d.join(format!("lend-{n}"));
        assert_eq!(ask(&f, &app, &d, &tokens, false), Err(NOT_GRANTED), "{n}");
        assert_eq!(
            port.asked(),
            [Scope::CycleMerge],
            "{n}: nothing more is asked"
        );
        assert_eq!(take_told(), [LACKS_LINE], "{n}");
        assert!(!tokens.join("token").exists(), "{n}");
    }
    assert_eq!(f.count(MINT), 0, "the App minted nothing");
    // The App's own mint in this process, where no host takes the call.
    let _port = port_of_law(Err(Outcome::Forbidden), Some(Untaken::NoConnection), None);
    let tokens = d.join("lend-own");
    assert_eq!(ask(&f, &app, &d, &tokens, false), Err(NOT_GRANTED));
    assert_eq!(take_told().last().map(String::as_str), Some(LACKS_LINE));
    assert_ne!(NOT_GRANTED, NOT_INSTALLED);
}

/// A refusal the installation does not explain is no refusal of a
/// permission: the adapter host answers a rate limit with the same word,
/// so an installation that holds all, or cannot be read, ends 1.
#[test]
fn a_refusal_that_may_be_a_rate_limit_is_none() {
    let (d, _, app, _store) = pin_world("lend-limit", &store_answer("\"222\""));
    let installations = [
        (200, HOLDS),
        (403, "{}"),
        (200, "{}"),
        (200, "not json"),
        (500, LACKS),
    ];
    for (n, (status, answer)) in installations.into_iter().enumerate() {
        let f = fake(&[SLUG, (INSTALLATION, status, answer)]);
        for why in [Outcome::Forbidden, Outcome::Unread(Unread::Inconsistent)] {
            let _port = port_answers(Err(why));
            let tokens = d.join(format!("lend-{n}"));
            assert_eq!(ask(&f, &app, &d, &tokens, false), Err(1), "{n}");
            assert!(!tokens.join("token").exists(), "{n}");
        }
    }
}

/// A spent budget, a time out, a site not reached or a key not taken is
/// no refusal, though the installation lacks a permission: it is not even
/// asked what it holds.
#[test]
fn a_failure_that_is_no_refusal_asks_the_installation_nothing() {
    let (d, _, app, _store) = pin_world("lend-spent", &store_answer("\"222\""));
    let f = fake(&[SLUG, (INSTALLATION, 200, LACKS)]);
    let failures = [
        Outcome::Spent {
            pool: tehas_ports::Pool::Calls,
            until: tehas_ports::At::new(time::now() + 60),
        },
        Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::Maybe,
        },
        Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        },
        Outcome::SignedOut,
    ];
    for (n, why) in failures.into_iter().enumerate() {
        let _port = port_answers(Err(why));
        let tokens = d.join(format!("lend-{n}"));
        assert_eq!(ask(&f, &app, &d, &tokens, false), Err(1), "{n}");
    }
    assert_eq!(f.count(INSTALLATION), 0);
    // The App's own mint reads a rate limit from the answer's headers.
    let limits: [&[(&str, &str)]; 2] =
        [&[("x-ratelimit-remaining", "0")], &[("retry-after", "30")]];
    for headers in limits {
        let f = fake_headed(&[
            (SLUG.0, SLUG.1, &[], SLUG.2),
            (INSTALLATION, 200, &[], LACKS),
            (MINT, 403, headers, "{}"),
        ]);
        let _port = port_of_law(Err(Outcome::Forbidden), Some(Untaken::NoConnection), None);
        let got = ask(&f, &app, &d, &d.join("lend-own"), false);
        assert_eq!(got, Err(1), "{headers:?}");
    }
}

/// `--lend --check` compares the lend's own table, which an App that
/// passes the check of the containers' tokens may still lack.
#[test]
fn the_check_of_the_lend_compares_its_own_table() {
    let d = dir("lend-check");
    let app = app_of(&d);
    let checked = |answer: &str| {
        let f = fake(&[SLUG, (INSTALLATION, 200, answer)]);
        against(&f, || {
            with_vars(&[("TEHAS_INSTANCE_DIR", None)], || {
                let own = check(&app, d.path(), "acme/widget");
                (own, check_of(&app, d.path(), "acme/widget", lent(false)))
            })
        })
    };
    assert_eq!(checked(LACKS), (0, 1));
    assert_eq!(checked(HOLDS), (0, 0));
}
