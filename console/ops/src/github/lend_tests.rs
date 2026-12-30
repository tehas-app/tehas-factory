//! The laws of the lender over the app's mint (10.4), beside it.

use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use tehas_adapter_api::site::Lender;

use super::{Minted, Narrowing};
use tehas_core::time;

/// A mint that answers in turn from `answers`, and keeps the body of
/// each narrowing it was asked with.
fn minting(answers: Vec<Option<String>>) -> (Minted, Arc<Mutex<Vec<String>>>, Arc<AtomicU32>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let count = Arc::new(AtomicU32::new(0));
    let answers = Mutex::new(answers);
    let (seen, n) = (asked.clone(), count.clone());
    let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Read, false).unwrap();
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

/// A clock `offset` seconds past the real one, for a lender to read.
fn clocked(offset: &Arc<AtomicI64>) -> super::Clock {
    let offset = offset.clone();
    Box::new(move || time::now() + offset.load(Ordering::SeqCst))
}

/// `minting` on a clock `offset` seconds past the real one.
fn minting_at(answers: Vec<Option<String>>, offset: &Arc<AtomicI64>) -> (Minted, Arc<AtomicU32>) {
    let (mut minted, _, count) = minting(answers);
    minted.now = clocked(offset);
    (minted, count)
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
/// nothing, and a lend after the failure's minute mints again.
#[test]
fn a_mint_that_gives_no_token_lends_nothing() {
    let offset = Arc::new(AtomicI64::new(0));
    let (minted, count) = minting_at(
        vec![
            None,
            Some(r#"{"message":"Bad credentials"}"#.to_string()),
            answer("ghs_old", -5),
            Some("not json".to_string()),
            answer("ghs_ok", 3600),
        ],
        &offset,
    );
    for _ in 0..4 {
        assert!(minted.lend().is_none());
        offset.fetch_add(60, Ordering::SeqCst);
    }
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_ok");
    assert_eq!(count.load(Ordering::Relaxed), 5);
}

/// A failed mint is remembered for a minute: a lend inside it lends
/// nothing and asks no mint, so a host that cannot reach GitHub, or an
/// app not installed, costs a port call no round trip and says its
/// reason once.
#[test]
fn a_failed_mint_is_not_asked_again_inside_its_minute() {
    for failed in [None, Some(r#"{"message":"Bad credentials"}"#.to_string())] {
        let offset = Arc::new(AtomicI64::new(0));
        let (minted, count) = minting_at(vec![failed.clone(), answer("ghs_ok", 3600)], &offset);
        assert!(minted.lend().is_none(), "{failed:?}");
        assert!(minted.lend().is_none(), "{failed:?}");
        offset.store(59, Ordering::SeqCst);
        assert!(minted.lend().is_none(), "{failed:?}");
        assert_eq!(count.load(Ordering::Relaxed), 1, "{failed:?}");
    }
}

/// Once the failure's minute has passed, a lend mints again, and a token
/// it gives is lent.
#[test]
fn a_failed_mint_is_asked_again_once_its_minute_has_passed() {
    let offset = Arc::new(AtomicI64::new(0));
    let (minted, count) = minting_at(vec![None, None, answer("ghs_ok", 3600)], &offset);
    assert!(minted.lend().is_none());
    offset.store(60, Ordering::SeqCst);
    assert!(minted.lend().is_none());
    assert_eq!(count.load(Ordering::Relaxed), 2);
    offset.store(119, Ordering::SeqCst);
    assert!(minted.lend().is_none());
    assert_eq!(count.load(Ordering::Relaxed), 2);
    offset.store(120, Ordering::SeqCst);
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_ok");
    assert_eq!(count.load(Ordering::Relaxed), 3);
}

/// No lend waits on another's mint: while one lend mints, a lend
/// that finds the kept token fresh is lent it at once. The mint puts the
/// clock back, so the token it was asked to replace is fresh again for
/// the second lend.
#[test]
fn a_slow_mint_does_not_hold_up_a_lend_of_the_kept_token() {
    let offset = Arc::new(AtomicI64::new(0));
    let (started, began) = mpsc::channel();
    let started = Mutex::new(started);
    let calls = AtomicU32::new(0);
    let back = offset.clone();
    let (lent, released) = mpsc::channel::<()>();
    let released = Mutex::new(released);
    let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Read, false).unwrap();
    let mut minted = Minted::new(
        narrowing,
        Box::new(move |_: &Narrowing| {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                return answer("ghs_a", 3600).map(String::into_bytes);
            }
            back.store(0, Ordering::SeqCst);
            started.lock().unwrap().send(()).unwrap();
            // A lend that waited for this mint would never let it go on.
            let on = released
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(60));
            on.expect("the second lend was lent the kept token");
            // It lasts longer than the kept one, so it takes its place.
            answer("ghs_b", 3660).map(String::into_bytes)
        }),
    );
    minted.now = clocked(&offset);
    let minted = Arc::new(minted);
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_a");
    offset.store(3600, Ordering::SeqCst);
    let slow = {
        let minted = minted.clone();
        thread::spawn(move || minted.lend())
    };
    began
        .recv_timeout(Duration::from_secs(10))
        .expect("the slow mint began");
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_a");
    lent.send(()).unwrap();
    assert_eq!(slow.join().unwrap().unwrap().secret.expose(), "ghs_b");
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_b");
}

/// Of two mints that race, the token that lasts longer is kept, whichever
/// answers last: a slow older mint's answer does not replace it. Each lend
/// gets the token its own mint gave.
#[test]
fn of_two_racing_mints_the_longer_lived_token_is_kept() {
    let (asked, first_asked) = mpsc::channel();
    let asked = Mutex::new(asked);
    let (release, released) = mpsc::channel::<()>();
    let released = Mutex::new(released);
    let calls = Arc::new(AtomicU32::new(0));
    let n = calls.clone();
    let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Read, false).unwrap();
    let minted = Arc::new(Minted::new(
        narrowing,
        Box::new(move |_: &Narrowing| {
            if n.fetch_add(1, Ordering::SeqCst) == 0 {
                asked.lock().unwrap().send(()).unwrap();
                released
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10))
                    .expect("the newer mint answered");
                return answer("ghs_old", 660).map(String::into_bytes);
            }
            answer("ghs_new", 3600).map(String::into_bytes)
        }),
    ));
    let slow = {
        let minted = minted.clone();
        thread::spawn(move || minted.lend())
    };
    first_asked
        .recv_timeout(Duration::from_secs(10))
        .expect("the older mint was asked");
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_new");
    release.send(()).unwrap();
    assert_eq!(slow.join().unwrap().unwrap().secret.expose(), "ghs_old");
    assert_eq!(minted.lend().unwrap().secret.expose(), "ghs_new");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// A lender with no settings to ask the command from is none: the
/// program then connects lending nothing, and no request needs a token
/// it lacks. The ask road is the gate's only direct composition, so it
/// answers for what the settings must hold.
#[test]
fn no_lender_is_made_without_the_settings_to_mint() {
    assert!(super::read_ask_lender(&|_| None).is_none());
    let partial = |name: &str| (name == "TEHAS_REPO").then(|| "acme/widget".to_string());
    assert!(super::read_ask_lender(&partial).is_none());
    let no_app = |name: &str| match name {
        "TEHAS_REPO" => Some("acme/widget".to_string()),
        "TEHAS_HOME" => Some("/srv/tehas".to_string()),
        "TEHAS_ADAPTER_APP_ID" => Some(String::new()),
        _ => None,
    };
    assert!(super::read_ask_lender(&no_app).is_none());
    let no_home = |name: &str| match name {
        "TEHAS_REPO" => Some("acme/widget".to_string()),
        "TEHAS_ADAPTER_APP_ID" => Some("77".to_string()),
        "TEHAS_HOME" => Some(String::new()),
        _ => None,
    };
    assert!(super::read_ask_lender(&no_home).is_none());
}
