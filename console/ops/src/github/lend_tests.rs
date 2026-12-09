//! The laws of the lender over the app's mint (10.4), beside it.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use tehas_adapter_api::site::Lender;

use super::{Caller, Minted, Narrowing};
use tehas_core::time;

/// A mint that answers in turn from `answers`, and keeps the body of
/// each narrowing it was asked with.
fn minting(answers: Vec<Option<String>>) -> (Minted, Arc<Mutex<Vec<String>>>, Arc<AtomicU32>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let count = Arc::new(AtomicU32::new(0));
    let answers = Mutex::new(answers);
    let (seen, n) = (asked.clone(), count.clone());
    let narrowing = Narrowing::of("acme/widget", Caller::AdapterRead, false).unwrap();
    let minted = Minted::new(
        narrowing,
        Box::new(move |n: &Narrowing| {
            seen.lock().unwrap().push(n.body());
            count_up(&count);
            let mut a = answers.lock().unwrap();
            if a.is_empty() {
                None
            } else {
                a.remove(0).map(String::into_bytes)
            }
        }),
    );
    (minted, asked, n)
}

fn count_up(c: &AtomicU32) {
    c.fetch_add(1, Ordering::Relaxed);
}

/// GitHub's answer for a token `token` that expires `left` seconds on.
fn answer(token: &str, left: i64) -> Option<String> {
    let at = time::iso(time::now() + left);
    Some(format!(r#"{{"token":"{token}","expires_at":"{at}"}}"#))
}

/// The lender mints with its caller's narrowing alone, and lends the
/// token GitHub gave with the expiry GitHub gave.
#[test]
fn a_lender_mints_with_its_callers_narrowing_and_nothing_else() {
    let (minted, asked, _) = minting(vec![answer("ghs_read", 3600)]);
    let lent = minted.lend().expect("a token is lent");
    assert_eq!(lent.secret.expose(), "ghs_read");
    let left = lent.until.secs() - time::now();
    assert!((3590..=3600).contains(&left), "{left}");
    assert_eq!(
        *asked.lock().unwrap(),
        [
            r#"{"repositories":["widget"],"permissions":{"contents":"read","issues":"read","pull_requests":"read"}}"#
        ]
    );
}

/// A token with ten minutes or more left is lent again without a mint, so
/// a renewal that asks the lender inside its window gets a new one: one
/// with less is minted anew.
#[test]
fn a_lent_token_is_kept_while_it_has_ten_minutes_left_and_minted_anew_after() {
    let (minted, _, count) = minting(vec![answer("ghs_a", 3600), answer("ghs_b", 3600)]);
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_a");
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_a");
    assert_eq!(count.load(Ordering::Relaxed), 1);
    let (minted, _, count) = minting(vec![answer("ghs_short", 599), answer("ghs_next", 3600)]);
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_short");
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_next");
    assert_eq!(count.load(Ordering::Relaxed), 2);
}

/// A mint that fails, or answers no token or one already expired, lends
/// nothing, and the next lend mints again.
#[test]
fn a_mint_that_gives_no_token_lends_nothing() {
    let (minted, _, count) = minting(vec![
        None,
        Some(r#"{"message":"Bad credentials"}"#.to_string()),
        answer("ghs_old", -5),
        Some("not json".to_string()),
        answer("ghs_ok", 3600),
    ]);
    for _ in 0..4 {
        assert!(minted.lend().is_none());
    }
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_ok");
    assert_eq!(count.load(Ordering::Relaxed), 5);
}

/// A lender with no settings to mint from is none: the program then
/// connects lending nothing, and no request needs a token it lacks.
#[test]
fn no_lender_is_made_without_the_settings_to_mint() {
    assert!(super::lender_with(&|_| None, Caller::AdapterRead).is_none());
    let partial = |name: &str| (name == "TEHAS_REPO").then(|| "acme/widget".to_string());
    assert!(super::lender_with(&partial, Caller::AdapterRead).is_none());
    let no_app = |name: &str| match name {
        "TEHAS_REPO" => Some("acme/widget".to_string()),
        "TEHAS_HOME" => Some("/srv/tehas".to_string()),
        "TEHAS_GITHUB_APP_ID" => Some(String::new()),
        _ => None,
    };
    assert!(super::lender_with(&no_app, Caller::AdapterRead).is_none());
    let bad = |name: &str| match name {
        "TEHAS_REPO" => Some("widget".to_string()),
        _ => Some("x".to_string()),
    };
    assert!(super::lender_with(&bad, Caller::AdapterRead).is_none());
}
