//! `tehas limit` end to end: setting, showing and clearing the factory's
//! limit, the file it keeps, the words it refuses, and the console's reading
//! of it for everything that honours it. The limit's rules are beside its
//! code in console/ops/src/holds.rs. The host is served: its programs reach
//! the ports' fake over the real sockets, and a limit asks it for nothing.

mod common;

use common::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tehas_core::home::State;
use tehas_core::time::{iso, now};

fn host(name: &str) -> (World, Stand) {
    let w = World::new(&format!("limit-{name}"));
    let s = w.serve(served_world());
    (w, s)
}

/// A law of the served host: the limit took nothing to the site, and no
/// denied program ran. The harness's Drop checks the record of denied
/// runs, so a case cannot forget that part.
#[track_caller]
fn wrote_nothing(s: &Stand) {
    assert!(s.writes().is_empty(), "the limit wrote: {:?}", s.writes());
    assert!(
        s.asked().iter().all(|c| !c.op.is_write()),
        "the limit asked a write: {:?}",
        s.asked()
    );
}

/// The world of a case: no home's state, the minimal instance.
fn reset(w: &World) {
    let _ = fs::remove_dir_all(w.at().state_dir());
    w.reset();
    let _ = fs::remove_file(file(w));
}

fn file(w: &World) -> PathBuf {
    w.at().state(State::Limit)
}

fn limit(w: &World, words: &[&str]) -> Run {
    w.tehas("limit", words)
}

/// What `tehas limit --json` prints.
fn show(w: &World) -> String {
    let r = limit(w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    r.out
}

/// The limit as the console reads it, at `at` epoch seconds or now.
fn read_limit(w: &World, at: Option<i64>) -> String {
    let mut words = vec!["flags".to_string(), "limit".into(), "read".into()];
    if let Some(at) = at {
        words.extend(["--now".to_string(), at.to_string()]);
    }
    w.sh(&format!("\"$TEHAS_CONSOLE\" {}", words.join(" "))).out
}

fn in_secs(s: i64) -> String {
    iso(now() + s)
}

/// The JSON text of `key` in the file of the limit.
fn kept(w: &World, key: &str) -> String {
    json_at(&fs::read_to_string(file(w)).unwrap(), &format!("/{key}"))
}

fn written_set(w: &World) -> String {
    serde_json::from_str(&json_at(&show(w), "/set")).unwrap()
}

#[test]
fn help_names_the_condition_its_status_and_release() {
    let (w, s) = host("help");
    let r = w.tehas("limit", &["--help"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "--if-set TIME");
    has(&r.out, "exits 3");
    has(&r.out, "v2.5.0");
    wrote_nothing(&s);
}

#[test]
fn the_contract_names_the_condition_its_status_and_release() {
    let page = read(&root().join("host/docs/contract.md"));
    let part = page.split("\n### tehas limit\n").nth(1).unwrap();
    let part = part.split("\n### ").next().unwrap();
    has(part, "\n| 3 | An `--if-set` condition did not match;");
    has(part, "From v2.5.0, `tehas limit set --if-set TIME`");
}

#[test]
fn no_limit_is_none_in_words_and_as_json() {
    let (w, s) = host("none");
    let r = limit(&w, &[]);
    assert_eq!((r.rc, r.out.as_str()), (0, "limit     none"));
    let r = limit(&w, &["--json"]);
    assert_eq!((r.rc, r.out.as_str()), (0, r#"{"api":1,"state":"none"}"#));
    wrote_nothing(&s);
}

#[test]
fn set_cycles_is_a_limit_with_planning_on_and_no_expiry() {
    let (w, s) = host("cycles");
    let r = limit(&w, &["set", "--cycles", "2"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        r.out,
        "limit     2 cycles at once, planning on, until cleared"
    );
    let shown = show(&w);
    assert_eq!(json_at(&shown, "/set"), kept(&w, "set"));
    assert_eq!(
        json_without(&shown, "/set"),
        r#"{"api":1,"cycles":2,"plan":true,"state":"ok"}"#
    );
    assert_eq!(
        fs::metadata(file(&w)).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let temps = fs::read_dir(w.at().state_dir())
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".new")
        })
        .count();
    assert_eq!(temps, 0);
    wrote_nothing(&s);
}

#[test]
fn set_with_every_flag_has_planning_off_an_expiry_and_a_reason() {
    let (w, s) = host("every");
    let r = limit(
        &w,
        &[
            "set",
            "--cycles",
            "1",
            "--plan",
            "off",
            "--for",
            "300",
            "--reason",
            "held for alpha",
        ],
    );
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "limit     1 cycle at once, planning off, until 20");
    has(&r.out, ": held for alpha");
    let shown = show(&w);
    let until = json_at(&shown, "/until");
    assert_eq!(
        json_without(&json_without(&shown, "/until"), "/set"),
        r#"{"api":1,"cycles":1,"plan":false,"reason":"held for alpha","state":"ok"}"#
    );
    let left = epoch(until.trim_matches('"')) - now();
    assert!(left > 290 && left <= 300, "{left}");
    wrote_nothing(&s);
}

#[test]
fn set_until_a_time_and_setting_it_twice_leaves_the_same_file() {
    let (w, s) = host("until");
    let until = in_secs(3600);
    let r = limit(&w, &["set", "--cycles", "0", "--until", &until, "--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(json_at(&r.out, "/set"), kept(&w, "set"));
    assert_eq!(
        json_without(&r.out, "/set"),
        format!(r#"{{"api":1,"cycles":0,"plan":true,"state":"ok","until":"{until}"}}"#)
    );

    reset(&w);
    let words = [
        "set", "--cycles", "3", "--plan", "off", "--until", &until, "--reason", "r",
    ];
    assert_eq!(limit(&w, &words).rc, 0);
    let first = fs::read_to_string(file(&w)).unwrap();
    assert_eq!(limit(&w, &words).rc, 0);
    assert_eq!(fs::read_to_string(file(&w)).unwrap(), first);
    wrote_nothing(&s);
}

#[test]
fn a_new_set_replaces_the_whole_limit_and_clear_takes_it_off() {
    let (w, s) = host("replace");
    let old = [
        "set", "--cycles", "1", "--plan", "off", "--for", "60", "--reason", "old",
    ];
    assert_eq!(limit(&w, &old).rc, 0);
    assert_eq!(limit(&w, &["set", "--cycles", "4"]).rc, 0);
    assert_eq!(
        json_without(&show(&w), "/set"),
        r#"{"api":1,"cycles":4,"plan":true,"state":"ok"}"#
    );
    let r = limit(&w, &["clear"]);
    assert_eq!((r.rc, r.out.as_str()), (0, "limit     none"));
    assert!(!file(&w).exists());
    assert_eq!(limit(&w, &["clear"]).rc, 0);
    wrote_nothing(&s);
}

#[test]
fn the_reason_is_one_line_of_at_most_200_characters() {
    let (w, s) = host("reason");
    let r = limit(&w, &["set", "--cycles", "1", "--reason", "a\tb\nc\u{1}d"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(json_at(&show(&w), "/reason"), r#""a b c d""#);
    let long = "x".repeat(300);
    assert_eq!(
        limit(&w, &["set", "--cycles", "1", "--reason", &long]).rc,
        0
    );
    assert_eq!(
        json_at(&show(&w), "/reason"),
        format!("{:?}", "x".repeat(200))
    );
    let r = limit(&w, &["set", "--cycles", "1", "--reason", "--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(kept(&w, "reason"), r#""--json""#);
    wrote_nothing(&s);
}

#[test]
fn bad_arguments_are_64_and_write_nothing() {
    let (w, s) = host("bad");
    let soon = in_secs(600);
    let gone = in_secs(-60);
    let cases: Vec<Vec<&str>> = vec![
        vec!["set"],
        vec!["set", "--cycles"],
        vec!["set", "--cycles", "-1"],
        vec!["set", "--cycles", "1.5"],
        vec!["set", "--cycles", "x"],
        vec!["set", "--cycles", "10000"],
        vec!["set", "--cycles", "1", "--cycles", "2"],
        vec!["set", "--cycles", "1", "--plan", "maybe"],
        vec!["set", "--cycles", "1", "--for", "0"],
        vec!["set", "--cycles", "1", "--for", "5s"],
        vec!["set", "--cycles", "1", "--for", "60", "--until", &soon],
        vec!["set", "--cycles", "1", "--until", "tomorrow"],
        vec!["set", "--cycles", "1", "--until", &gone],
        vec!["set", "--cycles", "1", "--bogus"],
        vec!["set", "--cycles", "1", "extra"],
        vec!["clear", "now"],
        vec!["clear", "--json"],
        vec!["set", "--json", "--json", "--cycles", "2"],
        vec!["set", "--cycles", "2", "--json", "x"],
        vec!["set", "--cycles", "1", "--if-set"],
        vec![
            "set", "--cycles", "1", "--if-set", "none", "--if-set", "none",
        ],
        vec!["set", "--cycles", "1", "--if-set", "yesterday"],
        vec!["set", "--cycles", "1", "--if-set", "2026-10-17 14:05:00Z"],
        vec!["set", "--if-set", "none"],
        vec!["--json", "extra"],
        vec!["bogus"],
        vec!["--jsn"],
    ];
    let mut last = String::new();
    for words in cases {
        let r = limit(&w, &words);
        assert_eq!(r.rc, 64, "{words:?}: {}", r.out);
        assert!(!file(&w).exists(), "{words:?} wrote the limit");
        last = r.out;
    }
    has(&last, "usage: tehas limit");
    has(&last, "[--if-set TIME|none]");
    wrote_nothing(&s);
}

#[test]
fn a_limit_file_that_cannot_be_written_or_removed_is_exit_1() {
    let (w, s) = host("unwritable");
    let state = w.at().state_dir();
    fs::remove_dir_all(&state).unwrap();
    fs::write(&state, "").unwrap();
    let r = limit(&w, &["set", "--cycles", "1"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "tehas limit: could not create");
    fs::remove_file(&state).unwrap();
    reset(&w);
    fs::create_dir_all(file(&w).join("in-the-way")).unwrap();
    let r = limit(&w, &["clear"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "tehas limit: could not remove");
    wrote_nothing(&s);
}

#[test]
fn an_expired_limit_is_read_as_expired_and_says_nothing_starts() {
    let (w, s) = host("expired");
    fs::create_dir_all(w.at().state_dir()).unwrap();
    fs::write(
        file(&w),
        format!(
            r#"{{"v":1,"cycles":2,"plan":true,"until":"{}","reason":"r"}}"#,
            in_secs(-60)
        ),
    )
    .unwrap();
    let shown = show(&w);
    let got = ["/state", "/cycles", "/plan", "/set"].map(|k| json_at(&shown, k));
    assert_eq!(got, [r#""expired""#, "2", "true", "null"]);
    let r = limit(&w, &[]);
    has(&r.out, "limit     expired at ");
    has(&r.out, "nothing starts until it is set again or cleared");
    wrote_nothing(&s);
}

#[test]
fn a_limit_that_cannot_be_read_is_unreadable_never_none() {
    let (w, s) = host("unreadable");
    let unreadable = r#"{"api":1,"state":"unreadable"}"#;
    for bad in [
        "not json",
        "[]",
        r#"{"v":2,"cycles":1,"plan":true,"until":null}"#,
        r#"{"v":1,"cycles":-1,"plan":true,"until":null}"#,
        r#"{"v":1,"cycles":1,"plan":"yes","until":null}"#,
        r#"{"v":1,"cycles":1,"plan":true,"until":"soon"}"#,
        r#"{"v":1,"plan":true,"until":null}"#,
        "",
    ] {
        fs::create_dir_all(w.at().state_dir()).unwrap();
        fs::write(file(&w), bad).unwrap();
        assert_eq!(limit(&w, &["--json"]).out, unreadable, "{bad:?}");
    }
    fs::remove_file(file(&w)).unwrap();
    fs::create_dir_all(file(&w)).unwrap();
    assert_eq!(limit(&w, &["--json"]).out, unreadable);
    wrote_nothing(&s);
}

#[test]
fn flags_limit_read_is_what_a_reader_is_given() {
    let (w, s) = host("read");
    assert_eq!(read_limit(&w, None), r#"{"state":"none"}"#);
    let words = [
        "set",
        "--cycles",
        "2",
        "--plan",
        "off",
        "--until",
        "2036-01-01T14:05:00Z",
        "--reason",
        "r",
    ];
    assert_eq!(limit(&w, &words).rc, 0);
    assert_eq!(
        read_limit(&w, Some(epoch("2036-01-01T14:00:00Z"))),
        r#"{"state":"ok","cycles":2,"plan":false,"until":"2036-01-01T14:05:00Z","reason":"r"}"#
    );
    has(
        &read_limit(&w, Some(epoch("2036-01-01T14:05:00Z"))),
        r#""state":"expired""#,
    );
    wrote_nothing(&s);
}

#[test]
fn conditional_set_writes_the_same_set_and_a_renewal() {
    let (w, s) = host("if-set-match");
    let first = limit(
        &w,
        &[
            "set",
            "--cycles",
            "2",
            "--plan",
            "off",
            "--until",
            &in_secs(3600),
            "--reason",
            "r",
            "--json",
        ],
    );
    assert_eq!(first.rc, 0, "{}", first.out);
    let set = written_set(&w);
    let later = in_secs(7200);
    let renewed = limit(
        &w,
        &[
            "set", "--cycles", "2", "--plan", "off", "--until", &later, "--reason", "r",
            "--if-set", &set, "--json",
        ],
    );
    assert_eq!(renewed.rc, 0, "{}", renewed.out);
    assert_eq!(json_at(&renewed.out, "/set"), format!("\"{set}\""));
    assert_eq!(json_at(&renewed.out, "/until"), format!("\"{later}\""));

    let expired = "2020-01-01T00:00:00Z";
    fs::write(
        file(&w),
        format!(
            r#"{{"v":1,"cycles":2,"plan":true,"until":"{expired}","reason":"old","set":"{expired}"}}"#
        ),
    )
    .unwrap();
    let r = limit(&w, &["set", "--cycles", "4", "--if-set", expired, "--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(json_at(&r.out, "/cycles"), "4");
    wrote_nothing(&s);
}

#[test]
fn conditional_set_leaves_another_limit_or_a_clear() {
    let (w, s) = host("if-set-mismatch");
    fs::create_dir_all(w.at().state_dir()).unwrap();
    let current = r#"{"v":1,"cycles":0,"plan":false,"until":null,"reason":"draining","set":"2026-10-17T14:05:00Z"}"#;
    fs::write(file(&w), current).unwrap();
    let before = fs::read(file(&w)).unwrap();
    let log = w.home.join("logs/dispatch.log");
    let before_log = fs::read_to_string(&log).unwrap_or_default();
    let again = w.at().state(State::DispatchAgain);
    let r = limit(
        &w,
        &[
            "set",
            "--cycles",
            "2",
            "--if-set",
            "2026-10-17T14:05:01Z",
            "--json",
        ],
    );
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(r.out, show(&w));
    assert_eq!(fs::read(file(&w)).unwrap(), before);
    assert!(!again.exists());
    assert_eq!(fs::read_to_string(&log).unwrap_or_default(), before_log);

    let current_words = limit(&w, &[]).out;
    let r = limit(
        &w,
        &["set", "--cycles", "2", "--if-set", "2026-10-17T14:05:01Z"],
    );
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(r.out, current_words);
    assert_eq!(fs::read(file(&w)).unwrap(), before);
    assert!(!again.exists());
    assert_eq!(fs::read_to_string(&log).unwrap_or_default(), before_log);

    reset(&w);
    let r = limit(
        &w,
        &[
            "set",
            "--cycles",
            "2",
            "--if-set",
            "2026-10-17T14:05:00Z",
            "--json",
        ],
    );
    assert_eq!((r.rc, r.out.as_str()), (3, r#"{"api":1,"state":"none"}"#));
    assert!(!file(&w).exists());
    assert!(!again.exists());
    assert_eq!(fs::read_to_string(&log).unwrap_or_default(), before_log);
    wrote_nothing(&s);
}

#[test]
fn conditional_none_and_old_or_unreadable_limits_match_no_condition() {
    let (w, s) = host("if-set-none");
    let r = limit(&w, &["set", "--cycles", "1", "--if-set", "none"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let before = fs::read(file(&w)).unwrap();
    let r = limit(&w, &["set", "--cycles", "2", "--if-set", "none"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(fs::read(file(&w)).unwrap(), before);

    for (name, doc) in [
        (
            "expired",
            r#"{"v":1,"cycles":1,"plan":true,"until":"2020-01-01T00:00:00Z","set":"2020-01-01T00:00:00Z"}"#,
        ),
        ("unreadable", "not json"),
    ] {
        reset(&w);
        fs::create_dir_all(w.at().state_dir()).unwrap();
        fs::write(file(&w), doc).unwrap();
        let before = fs::read(file(&w)).unwrap();
        let r = limit(&w, &["set", "--cycles", "2", "--if-set", "none"]);
        assert_eq!(r.rc, 3, "{name}: {}", r.out);
        assert_eq!(fs::read(file(&w)).unwrap(), before, "{name}");
        let r = limit(
            &w,
            &["set", "--cycles", "2", "--if-set", "2026-10-17T14:05:01Z"],
        );
        assert_eq!(r.rc, 3, "{name} with a time: {}", r.out);
        assert_eq!(fs::read(file(&w)).unwrap(), before, "{name} with a time");
    }

    reset(&w);
    fs::create_dir_all(w.at().state_dir()).unwrap();
    let old = r#"{"v":1,"cycles":1,"plan":true,"until":null}"#;
    fs::write(file(&w), old).unwrap();
    let r = limit(
        &w,
        &["set", "--cycles", "2", "--if-set", "2026-10-17T14:05:00Z"],
    );
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(fs::read_to_string(file(&w)).unwrap(), old);
    wrote_nothing(&s);
}

#[test]
fn without_an_instance_nothing_is_written_exit_78() {
    let (w, s) = host("noinstance");
    w.no_instance();
    let r = limit(&w, &["set", "--cycles", "1"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "no instance.env");
    assert!(!file(&w).exists());
    wrote_nothing(&s);
}
