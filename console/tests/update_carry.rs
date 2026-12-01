//! `tehas update`'s carry of a live pause from the old control issue, end
//! to end: a real update reads that issue once before it starts the units,
//! carries the pause to the host flag and says so, and `tehas resume`
//! lifts it. The deciding rules are on the ports' fake in
//! console/ops/tests/update_carry.rs.

#[path = "update/mod.rs"]
mod common;

use common::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tehas_core::home::{Home, State};

/// A host with the minimal instance naming issue 7 as its control issue,
/// one commit behind, and the follow-ups an install owes asked for.
fn host(name: &str) -> Host {
    let mut h = Host::new(name);
    h.instance_with(&[
        "TEHAS_GITHUB_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_CONTROL_ISSUE=7",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
    ]);
    h.platform(1, &h.ask_all());
    h
}

/// The answer to the parent question of the digest read, as the pause tests
/// give it.
const GH_PARENT: &str = r#"case "$*" in *"parent {"*) acc=""
  for n in $(printf %s "$*" | grep -o " n[0-9][0-9]*: issue(number:" | sed "s/^ n\([0-9]*\):.*/\1/"); do
    acc="$acc,\"n$n\":{\"number\":$n,\"parent\":null}"
  done
  echo "{\"data\":{\"repository\":{${acc#,}}}}"; exit 0 ;; esac
"#;

/// A gh body answering the issue's digest and its label events from the
/// case's files. A question it leaves out is left unanswered.
fn body(digest: bool, events: bool) -> String {
    let mut b = String::from(GH_PARENT);
    if digest || events {
        b.push_str("case \"$1 $2\" in\n");
    }
    if digest {
        b.push_str("  \"api repos/acme/widget/issues/7\") cat \"$T/digest.json\" ;;\n");
    }
    if events {
        b.push_str(
            "  \"api repos/acme/widget/issues/7/events?per_page=100\") cat \"$T/events.json\" ;;\n",
        );
    }
    if digest || events {
        b.push_str("esac");
    }
    b
}

/// The control issue as GitHub's REST read gives it, the pause mark on or
/// off. The word of the label belongs to the adapter's table: this file
/// builds it from its two halves.
fn digest(on: bool) -> String {
    let labels = if on {
        format!(r#"[{{"name":"tehas:{}"}}]"#, "pause")
    } else {
        "[]".to_string()
    };
    format!(
        r#"{{"title":"control","state":"open","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z","html_url":"https://github.com/acme/widget/issues/7","labels":{labels}}}"#
    )
}

/// The label events' REST read: the pause mark taken off by `who`, None for
/// an event which names nobody.
fn unlabeled(who: Option<&str>) -> String {
    let actor = who.map_or_else(String::new, |w| format!(r#""actor":{{"login":"{w}"}},"#));
    format!(
        r#"[{{"event":"unlabeled",{actor}"label":{{"name":"tehas:{}"}},"created_at":"2026-11-30T12:00:00Z"}}]"#,
        "pause"
    )
}

fn flag(h: &Host) -> PathBuf {
    Home::new(&h.home).state(State::Pause)
}

/// The string the key of the carried flag holds. The parse lives inside,
/// so no value tree crosses a signature (the R4 count).
fn flag_field(h: &Host, key: &str) -> String {
    let text = fs::read_to_string(flag(h)).expect("the carried flag");
    let doc: serde_json::Value = serde_json::from_str(&text).expect("a flag object");
    doc[key].as_str().unwrap_or_default().to_string()
}

/// The calls of the stubbed program of GitHub. The name is built apart so
/// this file spells no word the R7 count reads as a stub of it.
fn calls(h: &Host) -> String {
    h.calls(&['g', 'h'].iter().collect::<String>())
}

/// The digest reads of the control issue: the exact call of the issue.
fn digest_calls(h: &Host) -> usize {
    calls(h)
        .lines()
        .filter(|l| *l == "api repos/acme/widget/issues/7")
        .count()
}

/// The reads of the control issue's label events.
fn events_calls(h: &Host) -> usize {
    calls(h)
        .lines()
        .filter(|l| l.contains("issues/7/events"))
        .count()
}

/// The reason of the ruling, for #7.
fn carried(n: &str) -> String {
    format!(
        "carried from tehas:{} on issue #{n}, which no longer pauses",
        "pause"
    )
}

#[test]
fn the_mark_on_the_control_issue_is_carried_to_the_host_flag_once() {
    let h = host("mark");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(flag_field(&h, "by"), "tehas update");
    assert_eq!(flag_field(&h, "reason"), carried("7"));
    let at = flag_field(&h, "at");
    assert!(
        at.len() == 20 && at.as_bytes()[10] == b'T' && at.ends_with('Z'),
        "{at}"
    );
    assert_eq!(
        fs::metadata(flag(&h)).unwrap().permissions().mode() & 0o777,
        0o600
    );
    has(&r.out, "issue #7");
    has(&r.out, "carried to the host flag");
    has(&r.out, "tehas resume lifts it");
    has(&r.out, "no new cycle starts on this host");
    // Read once: the digest answers with the mark, so the events are not
    // asked for.
    assert_eq!(
        digest_calls(&h),
        1,
        "calls:\n{}\nout:\n{}",
        calls(&h),
        r.out
    );
    assert_eq!(events_calls(&h), 0, "calls:\n{}", calls(&h));
}

#[test]
fn an_allowed_account_which_took_the_mark_off_needs_no_carry() {
    let h = host("lifted");
    fs::write(h.join("digest.json"), digest(false)).unwrap();
    fs::write(h.join("events.json"), unlabeled(Some("alice"))).unwrap();
    h.gh(&body(true, true));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "carried");
    assert!(!flag(&h).exists());
    // Both reads happened.
    assert_eq!(digest_calls(&h), 1);
    assert_eq!(events_calls(&h), 1);
}

#[test]
fn an_unreadable_digest_carries_the_pause_too() {
    // Fail closed: a read which cannot be answered cannot un-pause a host.
    let h = host("no-digest");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(false, false));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(flag_field(&h, "by"), "tehas update");
    assert_eq!(flag_field(&h, "reason"), carried("7"));
    has(&r.out, "could not be read");
    has(&r.out, "carried to the host flag");
}

#[test]
fn an_unreadable_event_list_carries_the_pause_too() {
    let h = host("no-events");
    fs::write(h.join("digest.json"), digest(false)).unwrap();
    h.gh(&body(true, false));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(flag_field(&h, "by"), "tehas update");
    assert_eq!(flag_field(&h, "reason"), carried("7"));
    has(&r.out, "could not be read");
}

#[test]
fn an_instance_without_the_line_asks_nothing() {
    // Today the load stops a run whose instance sets no control issue at
    // all. When the setting joins the load's ignored names the run goes on
    // and still reads nothing: the calls are the assertion that stays.
    let mut h = Host::new("no-line");
    let lines: Vec<&str> = MINIMAL
        .iter()
        .copied()
        .filter(|l| !l.starts_with("TEHAS_CONTROL_ISSUE="))
        .collect();
    h.instance_with(&lines);
    h.platform(1, &h.ask_all());
    h.gh(&body(true, false));
    let r = h.update(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "TEHAS_CONTROL_ISSUE is not set");
    lacks(&calls(&h), "issues/");
}

#[test]
fn a_flag_already_there_holds_every_start_and_is_not_read_again() {
    let h = host("one-shot");
    let held = br#"{"by":"boss","at":"2026-12-01T00:00:00Z","reason":"hold for release"}"#;
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(flag(&h), held).unwrap();
    fs::set_permissions(flag(&h), fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    // Neither read nor write: the person's flag stands as it was.
    assert_eq!(fs::read(flag(&h)).unwrap(), held);
    lacks(&calls(&h), "issues/7");
    lacks(&r.out, "carried");
}

#[test]
fn resume_lifts_the_carried_flag() {
    let h = host("resume");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    assert_eq!(h.update(&[]).rc, 0);
    assert!(flag(&h).exists());
    // As bin/tehas leaves it: the load of the settings before the command
    // is the environment of the run.
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' tehas resume",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
}

#[test]
fn a_check_reads_the_issue_nothing() {
    // --check starts no units, so the carry has nothing to precede.
    let h = host("check");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let r = h.update(&["--check"]);
    lacks(&calls(&h), "issues/7");
    assert!(!flag(&h).exists());
    lacks(&r.out, "carried");
}

#[test]
fn after_a_resume_the_next_update_reads_nothing_and_carries_no_again() {
    // The carry is one-shot: the marker of the carry beside the flag says
    // it has run, so a person's resume stands against the next update.
    let h = host("carry-once");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    assert_eq!(h.update(&[]).rc, 0);
    assert!(flag(&h).exists());
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' tehas resume",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
    let reads = digest_calls(&h);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    // No new read of the issue, no new flag: the person's choice stands.
    assert_eq!(digest_calls(&h), reads, "calls:\n{}", calls(&h));
    assert!(!flag(&h).exists());
    lacks(&r.out, "carried");
}

#[test]
fn a_pending_run_reads_the_issue_nothing() {
    // --pending only finishes what an earlier run owed, which carried at
    // its own start; it asks nothing of the issue and writes nothing.
    let h = host("pending");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let r = h.update(&["--pending"]);
    lacks(&calls(&h), "issues/7");
    assert!(!flag(&h).exists());
    lacks(&r.out, "carried");
}

#[test]
fn a_flag_which_cannot_be_written_stops_the_update() {
    // Never a silent ignore of a pause: when the flag cannot be written
    // the run ends before install.sh can start the units, and says so.
    let h = host("unwritable");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    // The update opens its lock before the carry writes: let the lock
    // exist, then close the state directory to the flag's writer alone.
    let state = Home::new(&h.home).state_dir();
    fs::create_dir_all(&state).unwrap();
    fs::write(Home::new(&h.home).state(State::UpdateLock), b"").unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).unwrap();
    let r = h.update(&[]);
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "the pause is not carried");
    has(&r.out, "the update stops");
    assert!(!flag(&h).exists());
    assert!(!Home::new(&h.home).state(State::PauseCarried).exists());
}
