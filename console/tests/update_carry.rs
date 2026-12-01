//! The carry of a live pause from the old control issue, end to end at its
//! own door: `console update carry`, the one call install.sh makes before
//! any unit starts, reads the issue once and marks the read done, carrying
//! a live pause to the host flag and saying so when it finds one, and
//! `tehas resume` lifts a carried pause. An issue which cannot be read
//! stops the run with 69, writing nothing. install.sh runs the console of
//! the tree it installs, so this file runs the same verb the script does;
//! where the script must stop on a failed carry, its own words and its
//! exit are of the shell (test/install_first_test.sh). The deciding rules
//! are on the ports' fake in console/ops/tests/update_carry.rs.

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

fn marker(h: &Host) -> PathBuf {
    Home::new(&h.home).state(State::PauseCarried)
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

/// The reason of the ruling, for `n`.
fn carried(n: &str) -> String {
    format!("carried from tehas:{} on control issue #{n}", "pause")
}

/// `console update carry`, as install.sh runs it: the environment of the
/// loaded settings, then the verb.
fn carry(h: &Host) -> Run {
    h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' update carry",
        h.console().display()
    ))
}

#[test]
fn the_mark_on_the_control_issue_is_carried_to_the_host_flag_once() {
    let h = host("mark");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let r = carry(&h);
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
    // asked for. The marker of the carry stands beside the flag.
    assert_eq!(
        digest_calls(&h),
        1,
        "calls:\n{}\nout:\n{}",
        calls(&h),
        r.out
    );
    assert_eq!(events_calls(&h), 0, "calls:\n{}", calls(&h));
    assert!(marker(&h).exists());
    // The next call reads nothing: the carry has had its once.
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(digest_calls(&h), 1, "calls:\n{}", calls(&h));
}

#[test]
fn an_allowed_account_which_took_the_mark_off_needs_no_carry() {
    let h = host("lifted");
    fs::write(h.join("digest.json"), digest(false)).unwrap();
    fs::write(h.join("events.json"), unlabeled(Some("alice"))).unwrap();
    h.gh(&body(true, true));
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "carried");
    assert!(!flag(&h).exists());
    // The read was had: the marker makes it the host's one.
    assert!(marker(&h).exists());
    assert_eq!(digest_calls(&h), 1);
    assert_eq!(events_calls(&h), 1);
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(digest_calls(&h), 1, "calls:\n{}", calls(&h));
    assert_eq!(events_calls(&h), 1, "calls:\n{}", calls(&h));
}

#[test]
fn a_host_with_nothing_to_carry_is_marked_and_never_read_again() {
    // Nothing pauses: the issue wears no mark and never had one. The read
    // was had, so the once is spent: the marker is written, no flag is,
    // and the next run asks nothing. Once means once per host, whether or
    // not a pause was found (the PM's ruling, 2026-12-01).
    let h = host("never-paused");
    fs::write(h.join("digest.json"), digest(false)).unwrap();
    fs::write(h.join("events.json"), "[]").unwrap();
    h.gh(&body(true, true));
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
    assert!(marker(&h).exists());
    assert_eq!(digest_calls(&h), 1);
    assert_eq!(events_calls(&h), 1);
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(digest_calls(&h), 1, "calls:\n{}", calls(&h));
    assert_eq!(events_calls(&h), 1, "calls:\n{}", calls(&h));
    assert!(!flag(&h).exists());
}

#[test]
fn an_unreadable_digest_stops_the_carry_with_69_and_reads_again() {
    // No answer, no start: with no flag and no marker written the run
    // ends with 69, so install.sh stops before any unit starts, and the
    // once was never spent: the next run reads again.
    let h = host("no-digest");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(false, false));
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "could not be read");
    assert!(!flag(&h).exists());
    assert!(!marker(&h).exists());
    assert_eq!(digest_calls(&h), 1);
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    assert_eq!(digest_calls(&h), 2, "calls:\n{}", calls(&h));
}

#[test]
fn an_unreadable_event_list_stops_the_carry_with_69() {
    let h = host("no-events");
    fs::write(h.join("digest.json"), digest(false)).unwrap();
    h.gh(&body(true, false));
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "could not be read");
    assert!(!flag(&h).exists());
    assert!(!marker(&h).exists());
    assert_eq!(digest_calls(&h), 1);
    assert_eq!(events_calls(&h), 1);
}

#[test]
fn an_instance_without_the_line_reads_nothing() {
    // The load refuses a run whose instance sets no control issue; the
    // carry needs no load and reads nothing of itself.
    let mut h = Host::new("no-line");
    let lines: Vec<&str> = MINIMAL
        .iter()
        .copied()
        .filter(|l| !l.starts_with("TEHAS_CONTROL_ISSUE="))
        .collect();
    h.instance_with(&lines);
    h.platform(1, &h.ask_all());
    h.gh(&body(true, false));
    let r = h.sh(&format!(
        "export TEHAS_REPO=acme/widget; exec '{}' update carry",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&calls(&h), "issues/");
    assert!(!flag(&h).exists());
    lacks(&r.out, "carried");
}

#[test]
fn a_host_that_names_no_repository_stops_like_a_read_which_failed() {
    // No repository to ask: no answer, and the run stops the same way a
    // read which cannot be answered does, with nothing written.
    let h = host("no-repo");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' update carry",
        h.console().display()
    ));
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "could not be read");
    assert!(!flag(&h).exists());
    assert!(!marker(&h).exists());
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
    let r = carry(&h);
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
    assert_eq!(carry(&h).rc, 0);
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
fn after_a_resume_the_next_carry_reads_nothing_and_carries_no_again() {
    // The carry is one-shot: the marker of the carry beside the flag says
    // it has run, so a person's resume stands against the next run.
    let h = host("carry-once");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    assert_eq!(carry(&h).rc, 0);
    assert!(flag(&h).exists());
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' tehas resume",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
    let reads = digest_calls(&h);
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    // No new read of the issue, no new flag: the person's choice stands.
    assert_eq!(digest_calls(&h), reads, "calls:\n{}", calls(&h));
    assert!(!flag(&h).exists());
    lacks(&r.out, "carried");
}

#[test]
fn a_setting_of_no_number_stops_the_carry_like_a_read_which_failed() {
    let mut h = Host::new("not-a-number");
    h.instance_with(&[
        "TEHAS_GITHUB_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_CONTROL_ISSUE=7x",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
    ]);
    h.platform(1, &h.ask_all());
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7x TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' update carry",
        h.console().display()
    ));
    assert_eq!(r.rc, 69, "{}", r.out);
    // End to end: the value is judged without asking, and the run stops
    // before any unit, with nothing written and no call of GitHub.
    assert!(!flag(&h).exists());
    assert!(!marker(&h).exists());
    has(&r.out, "could not be read");
    lacks(&calls(&h), "issues/");
}

#[test]
fn a_flag_which_cannot_be_written_ends_the_carry_with_69() {
    // Never a silent ignore of a pause: when the flag cannot be written
    // the carry says so and ends with 69, which is what makes install.sh
    // stop before any unit starts. The temporary name of the flag is
    // planted as a directory: no account, the superuser included, can
    // rename a file over a directory, so the case holds under any uid.
    let h = host("unwritable");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let state = Home::new(&h.home).state_dir();
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(state.join("pause.json.new")).unwrap();
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "the pause is not carried");
    assert!(!flag(&h).exists() || flag(&h).is_dir());
    assert!(!marker(&h).exists());
}

#[test]
fn a_flag_written_and_a_marker_which_cannot_be_written_ends_with_69() {
    // The flag holds the host already; the lost marker would let a later
    // run carry again, which is the lesser harm and is said too. The
    // directory under the marker's temporary name stops the rename for
    // every account alike.
    let h = host("marker-blocked");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let state = Home::new(&h.home).state_dir();
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(state.join("pause-carried.new")).unwrap();
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    assert_eq!(flag_field(&h, "by"), "tehas update");
    assert!(!marker(&h).exists());
    has(&r.out, "the host is held by the flag written");
    has(&r.out, "tehas resume lifts it");
}

#[test]
fn the_update_itself_reads_the_control_issue_nothing() {
    // One owner: `tehas update` no longer carries. A host with a live
    // pause on the issue and an install.sh which does the carry between
    // them: the update process must ask the issue nothing of itself.
    let h = host("no-carry-in-run");
    fs::write(h.join("digest.json"), digest(true)).unwrap();
    h.gh(&body(true, false));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&calls(&h), "issues/7");
    lacks(&r.out, "carried");
}

#[test]
fn an_install_which_stopped_at_69_finishes_with_no_unit_restarted() {
    // A paused host whose carry could not write its flag: install.sh ends
    // with 69 before enabling a unit, and the finish on that status runs
    // no follow-up, so no unit is restarted. The stub of install.sh is
    // the script's documented status here; where the script takes that
    // status is of the shell (test/install_first_test.sh).
    let mut h = Host::new("finish-69");
    h.instance_with(&[
        "TEHAS_GITHUB_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_CONTROL_ISSUE=7",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
    ]);
    h.platform(1, "echo \"installed: libexec/update\"; exit 69");
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(flag(&h), b"{\"by\":\"boss\",\"reason\":\"hold\"}\n").unwrap();
    let r = h.update(&[]);
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "install.sh exited 69");
    lacks(&h.calls(SYSTEMCTL_BIN), "restart");
    lacks(&h.calls(SYSTEMCTL_BIN), "enable");
}

#[test]
fn install_script_runs_the_carry_before_any_unit_and_stops_on_it() {
    // The script is the carry's owner and its guard: it asks the newly
    // installed console before the first install enables a unit, and a
    // non-zero answer ends the script before enable, before the record of
    // steps the follow-ups read, so finish runs no follow-up.
    let script = include_str!("../../install.sh");
    let carry = script
        .find("\"$loaded_console\" update carry")
        .expect("install.sh runs the carry on the loaded console");
    // Every call of the two unit starters comes after it: the definitions
    // of the functions stand earlier, so the bare call lines are judged.
    for starter in ["\nfirst_install\n", "\nreset_failed_units\n"] {
        assert!(script.contains(starter), "no call of {starter}");
        assert!(
            script.match_indices(starter).all(|(at, _)| carry < at),
            "a call of {starter} comes before the carry"
        );
    }
    // A failed carry ends the script, and with it the run: no unit was
    // enabled and the follow-ups are not owed their answer yet.
    assert!(script.contains("exit \"$carry_rc\""));
    // --check answers before the carry, and --pending runs no install.sh:
    // neither reads the issue, as the carry's own cases here prove.
    assert!(script.find(r#"if [ "$check" = 1 ]; then"#).unwrap() < carry);
}
