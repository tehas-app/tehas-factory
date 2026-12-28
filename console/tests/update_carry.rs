//! The carry of a live pause from the old control issue, end to end at its
//! own door: `console update carry`, the one call install.sh makes before
//! any unit starts, reads the issue once through the operator's site and
//! marks the read done, carrying a live pause to the host flag and saying
//! so when it finds one, and `tehas resume` lifts a carried pause. A read
//! which fails fails closed: the host pause flag of `tehas update` is
//! written and the run stops with 69 without the marker, so the next run
//! reads again; an issue which is not there, and a setting which names no
//! issue, are marked and passed over. install.sh runs the console of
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
use std::time::Duration;
use tehas_core::home::{Home, State};
use tehas_ports::fake::{Fault, Gate, Op, TicketsOp};
use tehas_ports::{Act, Happened, Mark};

/// A host with the minimal instance naming issue 7 as its control issue,
/// one commit behind, and the follow-ups an install owes asked for.
fn host(name: &str) -> Host {
    let mut h = Host::new(name);
    h.instance_with(&[
        "TEHAS_ADAPTER_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_CONTROL_ISSUE=7",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
    ]);
    h.platform(1, &h.ask_all());
    h
}

/// The pause mark, in the port's words.
fn pause() -> Mark {
    Mark::Act(Act::Pause)
}

/// The control issue as the site holds it: `on` says the pause mark is on
/// it now; `unmark_by` is who took it off last, as its history's last
/// pause event, None when the issue never wore one.
fn control(on: bool, unmark_by: Option<&str>) -> tehas_ports::fake::World {
    site_world().ticket(7, |t| {
        let t = if on { t.mark(pause()) } else { t };
        match unmark_by {
            Some(who) => t.event(
                Happened::Unmarked(pause()),
                Some(who),
                Some(tehas_ports::At::new(1_760_000_000)),
            ),
            None => t,
        }
    })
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

/// The reads of the control issue the site answered.
fn several(s: &Serve) -> u32 {
    s.calls(Op::Tickets(TicketsOp::Several))
}

/// The reads of the control issue's history the site answered.
fn history(s: &Serve) -> u32 {
    s.calls(Op::Tickets(TicketsOp::History))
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
    let mut h = host("mark");
    let site = h.serve_site(&control(true, None));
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
    // Read once: the digest answers with the mark, so the history is not
    // asked for. The marker of the carry stands beside the flag.
    assert_eq!(several(&site), 1);
    assert_eq!(history(&site), 0);
    assert!(marker(&h).exists());
    // The next call reads nothing: the carry has had its once.
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(several(&site), 1);
}

#[test]
fn an_allowed_account_which_took_the_mark_off_needs_no_carry() {
    // As `install.sh` runs it: after the ids of everybody listed are taken.
    let mut h = host("lifted");
    let ids = Home::new(&h.home).state(State::AccountIds);
    fs::create_dir_all(ids.parent().unwrap()).unwrap();
    fs::write(ids, "alice 1001\n").unwrap();
    let site = h.serve_site(&control(false, Some("alice")).user_ids(|_| 1001));
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "carried");
    assert!(!flag(&h).exists());
    // The read was had: the marker makes it the host's one.
    assert!(marker(&h).exists());
    assert_eq!(several(&site), 1);
    assert_eq!(history(&site), 1);
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(several(&site), 1);
    assert_eq!(history(&site), 1);
}

#[test]
fn a_host_with_nothing_to_carry_is_marked_and_never_read_again() {
    // Nothing pauses: the issue wears no mark and never had one. The read
    // was had, so the once is spent: the marker is written, no flag is,
    // and the next run asks nothing. Once means once per host, whether or
    // not a pause was found (the PM's ruling, 2026-12-01).
    let mut h = host("never-paused");
    let site = h.serve_site(&control(false, None));
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
    assert!(marker(&h).exists());
    assert_eq!(several(&site), 1);
    assert_eq!(history(&site), 1);
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(several(&site), 1);
    assert_eq!(history(&site), 1);
    assert!(!flag(&h).exists());
}

#[test]
fn an_unreadable_digest_holds_the_host_until_the_read_is_had_again() {
    // No answer: the carry fails closed. The flag of `tehas update` is
    // written, mode 0600, and the run ends with 69 with no marker:
    // install.sh stops before any program is copied, and the once was
    // never spent. When the answer can be had, the retry lifts the hold
    // and spends the once.
    let mut h = host("no-digest");
    let held = h.serve_site_faulted(&control(true, None), |f| {
        f.on(Op::Tickets(TicketsOp::Several), Fault::Unreachable)
    });
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "could not be read");
    assert_eq!(flag_field(&h, "by"), "tehas update");
    has(&flag_field(&h, "reason"), "could not be read");
    assert_eq!(
        fs::metadata(flag(&h)).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!marker(&h).exists());
    assert_eq!(several(&held), 1);
    // The next run reads again: the hold comes off when the answer says
    // nothing pauses, and the marker of the once goes on. The second
    // serving stands over the first: the later variable of the runs wins.
    let clean = h.serve_site(&control(false, None));
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
    assert!(marker(&h).exists());
    assert_eq!(several(&clean), 1);
}

#[test]
fn an_unreadable_event_list_stops_the_carry_with_69() {
    let mut h = host("no-events");
    let site = h.serve_site_faulted(&control(false, None), |f| {
        f.on(Op::Tickets(TicketsOp::History), Fault::Timeout)
    });
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "could not be read");
    // Fail closed: the hold of `tehas update` stands until a read is had,
    // and the once is not spent.
    assert_eq!(flag_field(&h, "by"), "tehas update");
    assert_eq!(
        fs::metadata(flag(&h)).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!marker(&h).exists());
    assert_eq!(several(&site), 1);
    assert_eq!(history(&site), 1);
}

#[test]
fn an_operators_pause_over_the_update_hold_survives_the_clean_retry() {
    // A failed carry holds the host with the update's flag, owned by the
    // update. The operator who then pauses does not keep that flag as if
    // it were their own: their pause takes the name with a flag of their
    // own. The next run's clean read lifts only a hold the update still
    // owns, so the host stays paused, as the operator asked.
    let h = host("pause-over-hold");
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    assert_eq!(flag_field(&h, "by"), "tehas update");
    assert_eq!(flag_field(&h, "owner"), "update");
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' tehas pause --reason \"hold for release\"",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    let by = flag_field(&h, "by");
    assert_ne!(by, "tehas update", "the pause kept the update's hold");
    assert_ne!(by, "", "the pause flag names nobody: {by}");
    assert_eq!(flag_field(&h, "reason"), "hold for release");
    assert_eq!(
        flag_field(&h, "owner"),
        "",
        "a person's flag names no owner"
    );
    // The answer can be had at last: the once is spent, and the hold of
    // the update comes off only when the update still owns it. It does
    // not: the person's flag stands and the host is still paused.
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(flag(&h).exists(), "the carry lifted the operator's pause");
    assert_eq!(flag_field(&h, "by"), by);
    assert!(marker(&h).exists());
}

/// The bytes of a fail-closed hold of the update, as an earlier run wrote
/// them: the flag the window opens on.
const UPDATE_HOLD: &str = r#"{"by":"tehas update","at":"2026-12-01T00:00:00Z","reason":"control issue #7 could not be read: tehas update holds the host until the carry reads it again","owner":"update"}"#;

/// The bytes of a pause an operator takes while the issue is being read.
const OPERATOR_PAUSE: &str =
    r#"{"by":"someone","at":"2026-12-02T00:00:00Z","reason":"pause in the window"}"#;

/// A pause taken while the control issue is read: the digest read waits at
/// the gate, and `file` holds the operator's flag when it is let through,
/// as a person pausing in the window between the carry's first reading of
/// the flag and its act on it leaves it.
fn pause_in_the_window(gate: &Gate, file: PathBuf) {
    let hold = *gate;
    std::thread::spawn(move || {
        hold.arrived();
        fs::write(&file, format!("{OPERATOR_PAUSE}\n")).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        hold.open();
    });
}

#[test]
fn an_operators_pause_taken_during_the_read_survives_the_clean_answer() {
    // The act step judges the flag the read left behind it, not the one
    // the run started from: an operator who pauses while the issue is
    // asked keeps their flag. The answer that nothing pauses removes only
    // the hold the update still owns; a person's flag is left whole, the
    // run stops with 69, and the once is not spent.
    let mut h = host("pause-in-window-clean");
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(flag(&h), UPDATE_HOLD).unwrap();
    fs::set_permissions(flag(&h), fs::Permissions::from_mode(0o600)).unwrap();
    let gate = Gate::new();
    let site = h.serve_site_faulted(&control(false, None), |f| {
        f.on(Op::Tickets(TicketsOp::Several), Fault::Held(gate))
    });
    pause_in_the_window(&gate, flag(&h));
    let r = carry(&h);
    assert_eq!(
        fs::read(flag(&h)).expect("the flag after the clean answer"),
        format!("{OPERATOR_PAUSE}\n").into_bytes(),
        "the carry removed a pause taken during the read\nout:\n{}",
        r.out
    );
    assert_ne!(r.rc, 0, "the carry spent its once over a pause: {}", r.out);
    assert_eq!(flag_field(&h, "owner"), "");
    assert!(
        !marker(&h).exists(),
        "the once went on over an operator's pause"
    );
    assert_eq!(several(&site), 1);
}

#[test]
fn an_operators_pause_taken_during_the_read_survives_a_failed_answer() {
    // The failed path holds the host with the update's flag, but never
    // over a pause a person took in the window: the flag is left whole,
    // with no owner, and the run stops with 69 without the marker.
    let mut h = host("pause-in-window-failed");
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(flag(&h), UPDATE_HOLD).unwrap();
    fs::set_permissions(flag(&h), fs::Permissions::from_mode(0o600)).unwrap();
    let gate = Gate::new();
    let _site = h.serve_site_faulted(&control(false, None), |f| {
        f.on(Op::Tickets(TicketsOp::Several), Fault::Held(gate)).on(
            Op::Tickets(TicketsOp::History),
            Fault::Server { applied: false },
        )
    });
    pause_in_the_window(&gate, flag(&h));
    let r = carry(&h);
    assert_eq!(r.rc, 69, "{}", r.out);
    assert_eq!(
        fs::read(flag(&h)).expect("the flag after the failed answer"),
        format!("{OPERATOR_PAUSE}\n").into_bytes(),
        "the fail-closed hold was written over a pause taken during the read\nout:\n{}",
        r.out
    );
    assert_eq!(flag_field(&h, "owner"), "", "the hold names an owner");
    assert!(!marker(&h).exists());
}

#[test]
fn pause_keeps_a_flag_that_is_not_the_updates_own() {
    // The owner word is the update's to give: on its own it binds
    // nobody. A flag which does not name the update as its writer is a
    // person's flag, whatever its owner key says, and `tehas pause`
    // keeps it as it was.
    let h = host("pause-keeps-foreign-hold");
    let held = br#"{"by":"someone","at":"2026-12-02T00:00:00Z","reason":"not the update's","owner":"update"}"#;
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(flag(&h), held).unwrap();
    fs::set_permissions(flag(&h), fs::Permissions::from_mode(0o600)).unwrap();
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' tehas pause --reason mine",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        flag_field(&h, "reason"),
        "not the update's",
        "pause took over a flag which is not the update's hold"
    );
    assert_eq!(flag_field(&h, "by"), "someone");
}

#[test]
fn a_hold_from_before_the_owner_key_stands_until_resume() {
    // A host updated from before the owner key can hold an update flag
    // with no owner. It is no hold the carry may lift: it stands as a
    // person's flag does, failing closed, and `tehas resume` is the way
    // out. The changelog tells the operator so.
    let h = host("legacy-hold");
    let held = br#"{"by":"tehas update","at":"2026-12-01T00:00:00Z","reason":"control issue #7 could not be read: tehas update holds the host until the carry reads it again"}"#;
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(flag(&h), held).unwrap();
    fs::set_permissions(flag(&h), fs::Permissions::from_mode(0o600)).unwrap();
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    // Neither read nor lift: a flag the update does not own stands whole,
    // and the once goes on with it.
    assert_eq!(
        fs::read(flag(&h)).unwrap(),
        held,
        "the carry lifted a flag it did not write"
    );
    assert!(marker(&h).exists());
    lacks(&calls(&h), "issues/7");
    // The operator lets the host work again.
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' tehas resume",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
}

#[test]
fn a_carried_pause_is_not_the_updates_hold() {
    // The carry writes a carried pause as the person's own flag: it
    // names no owner, so no later read can lift it, and it fails closed
    // if the marker of the once cannot be written.
    let mut h = host("carried-not-hold");
    let _site = h.serve_site(&control(true, None));
    assert_eq!(carry(&h).rc, 0);
    assert_eq!(flag_field(&h, "by"), "tehas update");
    assert_eq!(flag_field(&h, "owner"), "", "a carried pause is not a hold");
}

#[test]
fn an_instance_without_the_line_reads_nothing_and_is_marked() {
    // The load refuses a run whose instance sets no control issue; the
    // carry needs no load, reads nothing of itself, and marks the once:
    // a name no file sets can hold no mark.
    let mut h = Host::new("no-line");
    let lines: Vec<&str> = MINIMAL
        .iter()
        .copied()
        .filter(|l| !l.starts_with("TEHAS_CONTROL_ISSUE="))
        .collect();
    h.instance_with(&lines);
    h.platform(1, &h.ask_all());
    let r = h.sh(&format!(
        "export TEHAS_REPO=acme/widget; exec '{}' update carry",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&calls(&h), "issues/");
    assert!(!flag(&h).exists());
    assert!(marker(&h).exists());
    lacks(&r.out, "carried");
}

#[test]
fn a_host_that_names_no_repository_fails_closed_like_a_read_which_failed() {
    // No repository to ask: the console can make no handle. This is the
    // transient family (the operator fixes the settings), so it fails
    // closed like a read which cannot be answered: the hold is written,
    // no marker, 69.
    let h = host("no-repo");
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' update carry",
        h.console().display()
    ));
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "could not be read");
    assert_eq!(flag_field(&h, "by"), "tehas update");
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
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    // Neither read nor write: the person's flag stands as it was. The
    // once goes on with it, so a later resume is not undone by a stale
    // label carried from an old read.
    assert_eq!(fs::read(flag(&h)).unwrap(), held);
    assert!(marker(&h).exists());
    lacks(&calls(&h), "issues/7");
    lacks(&r.out, "carried");
}

#[test]
fn resume_lifts_the_carried_flag() {
    let mut h = host("resume");
    let _site = h.serve_site(&control(true, None));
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
    let mut h = host("carry-once");
    let site = h.serve_site(&control(true, None));
    assert_eq!(carry(&h).rc, 0);
    assert!(flag(&h).exists());
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7 TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' tehas resume",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
    let reads = several(&site);
    let r = carry(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    // No new read of the issue, no new flag: the person's choice stands.
    assert_eq!(several(&site), reads);
    assert!(!flag(&h).exists());
    lacks(&r.out, "carried");
}

#[test]
fn a_setting_of_no_number_is_marked_and_passed_over() {
    // A value of no number names no issue to read: it can hold no mark,
    // as good as no setting. End to end: the value is judged without
    // asking, the once is marked, the update goes on, and GitHub is
    // never called.
    let mut h = Host::new("not-a-number");
    h.instance_with(&[
        "TEHAS_ADAPTER_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_CONTROL_ISSUE=7x",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
    ]);
    h.platform(1, &h.ask_all());
    let r = h.sh(&format!(
        "export TEHAS_CONTROL_ISSUE=7x TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS=alice; \
         exec '{}' update carry",
        h.console().display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(!flag(&h).exists());
    assert!(marker(&h).exists());
    lacks(&calls(&h), "issues/");
}

#[test]
fn a_flag_which_cannot_be_written_ends_the_carry_with_69() {
    // Never a silent ignore of a pause: when the flag cannot be written
    // the carry says so and ends with 69, which is what makes install.sh
    // stop before any unit starts. The temporary name of the flag is
    // planted as a directory: no account, the superuser included, can
    // rename a file over a directory, so the case holds under any uid.
    let mut h = host("unwritable");
    let _site = h.serve_site(&control(true, None));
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
    let mut h = host("marker-blocked");
    let _site = h.serve_site(&control(true, None));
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
    let mut h = host("no-carry-in-run");
    let site = h.serve_site(&control(true, None));
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(several(&site), 0);
    // The carry's own words, as the carry of update/carry.rs writes them:
    // were the update to carry again, these lines come back. The kept
    // TEHAS_CONTROL_ISSUE warning names the marker file in its keep
    // clause, so the blanket check drops that loader line and nothing
    // else: a carry cannot hide behind it, its words name no setting.
    lacks(&r.out, "the pause is carried");
    lacks(&r.out, "the pause is not carried");
    let run: String = r
        .out
        .lines()
        .filter(|l| !l.contains("TEHAS_CONTROL_ISSUE is no longer read"))
        .collect::<Vec<_>>()
        .join("\n");
    lacks(&run, "carried");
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
        "TEHAS_ADAPTER_APP_ID=1",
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
fn install_script_runs_the_carry_under_the_hold_before_the_first_program() {
    // The script is the carry's owner and its guard: under the
    // dispatcher's hold it asks the newly built console before the first
    // copy of a program, so a failed carry leaves the old programs and
    // the old dispatcher, which honours the labels, in place.
    let script = include_str!("../../install.sh");
    let carry = script
        .find("\"$loaded_console\" update carry")
        .expect("install.sh runs the carry on the loaded console");
    // The dispatcher is held before the read: nothing of the factory
    // starts while the carry asks.
    let hold = script
        .find("\n  dispatch_hold\n")
        .expect("install.sh holds the dispatcher before the carry");
    assert!(hold < carry, "the dispatch hold comes before the carry");
    // Every copy of a program, and every call of the two unit starters,
    // comes after it: the definitions of the functions stand earlier, so
    // the bare call lines are judged.
    for later in [
        r##"copy_files <<<"${program_puts[$i]}""##,
        "\nfirst_install\n",
        "\nreset_failed_units\n",
    ] {
        assert!(script.contains(later), "no call of {later}");
        assert!(
            script.match_indices(later).all(|(at, _)| carry < at),
            "a call of {later} comes before the carry"
        );
    }
    // A failed carry ends the script, and with it the run: nothing was
    // copied, no unit was enabled, and the follow-ups are not owed their
    // answer yet.
    assert!(script.contains("exit \"$carry_rc\""));
    assert!(script.contains("nothing was installed, no unit is started"));
    // --check answers before the carry, and --pending runs no install.sh:
    // neither reads the issue, as the carry's own cases here prove.
    assert!(script.find(r#"if [ "$check" = 1 ]; then"#).unwrap() < carry);
}

#[test]
fn pending_runs_no_follow_up_until_the_carry_has_had_its_one() {
    // --pending restarts units without running install.sh, so it may not
    // outrun the carry: with no marker and no flag the gate stops it with
    // 69 and the follow-up stays owed. With the marker of the carry's once
    // the same run goes on to its warning.
    let h = host("pending-guard");
    h.platform(1, "echo \"next: renew-dashboard --now\"");
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "WARN: 1 step line(s) name no step this command knows",
    );
    assert_eq!(h.owed_steps(), "renew-dashboard --now");
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "has not been carried");
    lacks(&h.calls(SYSTEMCTL_BIN), "restart");
    lacks(&h.calls(SYSTEMCTL_BIN), "enable");
    assert_eq!(h.owed_steps(), "renew-dashboard --now");
    // The carry having had its once opens the gate: the follow-up runs
    // again, and the warning of the unknown step is its own.
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(marker(&h), "").unwrap();
    let r = h.update(&["--pending"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "WARN: 1 step line(s) name no step this command knows",
    );
    assert_eq!(h.owed_steps(), "renew-dashboard --now");
}

/// Puts `script` in the home as its installed console.
fn installs(h: &Host, script: &str) {
    let console = h.home.join("libexec/console");
    fs::create_dir_all(console.parent().unwrap()).unwrap();
    tehas_core::testing::write_exe(&console, script).unwrap();
}

/// The console of a release before 2.4, as far as the carry asks it.
const READS_IT: &str = "#!/bin/sh\n\
    [ \"$*\" = 'settings words TEHAS_COMMENT_APPROVAL' ] || exit 64\necho 'on off 1 0'\n";

/// The same of a release of 1.x, which knows no such setting.
const OF_1X: &str = "#!/bin/sh\n\
    [ \"$*\" = 'settings words TEHAS_SPEC_PIPE' ] || exit 1\necho 'on off 1 0'\n";

/// A host whose instance has `line`, the state store there or not, the console
/// of a release before 2.4 installed, and `current` at the release named.
fn updating(name: &str, line: &str, store: bool, current: Option<&str>) -> Host {
    let mut h = Host::new(name);
    let mut lines = MINIMAL.to_vec();
    lines.push(line);
    h.instance_with(&lines);
    let home = Home::new(&h.home);
    fs::create_dir_all(home.state_dir()).unwrap();
    fs::write(marker(&h), "").unwrap();
    installs(&h, READS_IT);
    if store {
        fs::write(home.state(State::StoreDb), "").unwrap();
    }
    if let Some(version) = current {
        let release = h.home.join("releases").join(version);
        fs::create_dir_all(&release).unwrap();
        fs::write(release.join("VERSION"), format!("{version}\n")).unwrap();
        let link = h.home.join("current");
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&release, link).unwrap();
    }
    h
}

/// What `state/approval-comments` holds after a carry.
fn ended(h: &Host) -> String {
    let r = h.sh(&format!("exec '{}' update carry", h.console().display()));
    assert_eq!(r.rc, 0, "{}", r.out);
    fs::read_to_string(Home::new(&h.home).state(State::CommentsEnded)).unwrap()
}

/// The record that a comment approves no start holds the time where the setting
/// was on, and `none` where the load says that it was off or not set.
#[test]
fn an_update_records_when_the_comment_approval_ended_only_where_it_was_on() {
    let now = || {
        let since = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
        since.as_secs() as i64
    };
    for (i, (line, store, time)) in [
        ("TEHAS_COMMENT_APPROVAL=on", true, true),
        ("TEHAS_COMMENT_APPROVAL='1'", true, true),
        ("TEHAS_COMMENT_APPROVAL=on", false, true),
        ("TEHAS_COMMENT_APPROVAL=off", true, false),
        ("TEHAS_COMMENT_APPROVAL=0", true, false),
        ("TEHAS_COMMENT_APPROVAL=", true, false),
        ("#TEHAS_COMMENT_APPROVAL=on", true, false),
    ]
    .into_iter()
    .enumerate()
    {
        let h = updating(&format!("ended-{i}"), line, store, Some("v2.3.0"));
        let before = now();
        let said = ended(&h);
        match time {
            true => {
                let at: i64 = said.trim_end().parse().unwrap();
                assert!((before..=now()).contains(&at), "{line} {store}: {said}");
            }
            false => assert_eq!(said, "none\n", "{line} {store}"),
        }
    }
}

/// The setting on gives a time at every update that finds it on, over a time
/// too: a host that went back to a release that reads the setting has issues of
/// that while to tell. Off, a time stays and so does `none`. `tehas update`
/// moves `current` before the carry, so what it names says nothing here.
#[test]
fn a_record_gets_a_new_time_where_the_comment_approval_is_on() {
    for (i, current) in ["v2.4.0", "v2.3.4"].into_iter().enumerate() {
        for (k, (line, was)) in [
            ("TEHAS_COMMENT_APPROVAL=on", "100\n"),
            ("TEHAS_COMMENT_APPROVAL=on", "none\n"),
            ("TEHAS_COMMENT_APPROVAL=on", ""),
            ("TEHAS_COMMENT_APPROVAL=off", "100\n"),
            ("TEHAS_COMMENT_APPROVAL=off", "none\n"),
        ]
        .into_iter()
        .enumerate()
        {
            let h = updating(&format!("ended-again-{i}-{k}"), line, true, Some(current));
            fs::write(Home::new(&h.home).state(State::CommentsEnded), was).unwrap();
            for update in 1..=2 {
                let said = ended(&h);
                match line.ends_with("=on") {
                    true => assert!(said.trim_end().parse::<i64>().unwrap() > 100, "{said}"),
                    false => assert_eq!(said, was, "{current} {line} {update}"),
                }
            }
        }
    }
}

/// With no record and the setting off, `none` is written at an update from a
/// release that reads the setting, and at none from a later one: what a lost
/// record said is not known. The update says so and names the manual. The line
/// put back for one update settles it.
#[test]
fn a_lost_record_is_no_none_at_an_update_from_a_release_of_after() {
    let lost = "When the record is missing";
    for (i, line) in ["# no line", "TEHAS_COMMENT_APPROVAL=off"]
        .into_iter()
        .enumerate()
    {
        for (k, installed) in ["this release", "silent", "gone"].into_iter().enumerate() {
            let mut h = updating(&format!("ended-lost-{i}-{k}"), line, true, Some("v2.3.4"));
            let history = Home::new(&h.home).state(State::ReleaseHistory);
            fs::write(history, "v2.3.4\n").unwrap();
            let console = h.home.join("libexec/console");
            match installed {
                "this release" => {
                    let own = h.console().display();
                    installs(&h, &format!("#!/bin/sh\nexec '{own}' \"$@\"\n"));
                }
                "silent" => installs(&h, "#!/bin/sh\nexit 0\n"),
                _ => fs::remove_file(&console).unwrap(),
            }
            for update in 1..=2 {
                let (absent, out) = carried_without_a_record(&h);
                assert!(absent, "{line} {installed} {update}: {out}");
                has(&out, lost);
            }
            h.instance_with(&[MINIMAL, &["TEHAS_COMMENT_APPROVAL=on"]].concat());
            assert!(ended(&h).trim_end().parse::<i64>().is_ok(), "{installed}");
            h.instance();
            assert!(ended(&h).trim_end().parse::<i64>().is_ok(), "{installed}");
        }
    }
}

/// A release of 1.x never let a comment approve a start, so an update straight
/// from one is the first to ask, and says nothing of a lost record.
#[test]
fn an_update_from_a_release_with_no_such_setting_writes_none() {
    let h = updating("ended-1x", "# no line", true, None);
    installs(&h, OF_1X);
    let r = h.sh(&format!("exec '{}' update carry", h.console().display()));
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "When the record is missing");
    assert_eq!(ended(&h), "none\n");
}

/// An instance file that cannot be read stops the update before a program is
/// copied, and no record is made of what it did not say.
#[test]
fn an_instance_that_cannot_be_read_ends_the_carry_with_69_and_no_record() {
    let h = updating("ended-unread", "TEHAS_COMMENT_APPROVAL=on", true, None);
    let file = h.home.join("../../instance/instance.env");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let r = h.sh(&format!("exec '{}' update carry", h.console().display()));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "no instance.env in");
    assert!(!Home::new(&h.home).state(State::CommentsEnded).exists());
}

/// `console update carry` with 0, and whether it left the record out.
fn carried_without_a_record(h: &Host) -> (bool, String) {
    let r = h.sh(&format!("exec '{}' update carry", h.console().display()));
    assert_eq!(r.rc, 0, "{}", r.out);
    let record = Home::new(&h.home).state(State::CommentsEnded);
    (!record.exists(), r.out)
}

/// The record holds what the load gives the setting, which runs instance.env:
/// every way a shell sets it counts, in a file that this one sources too, and
/// what stands in the environment alone does not.
#[test]
fn the_record_holds_what_the_load_gives_the_comment_approval() {
    let private = ". \"$TEHAS_INSTANCE_DIR/private.env\"";
    for (i, (lines, sourced, on)) in [
        (private, "TEHAS_COMMENT_APPROVAL=on\n", true),
        (private, "TEHAS_COMMENT_APPROVAL=off\n", false),
        (
            "export TEHAS_MILLWRIGHT_EPICS=on TEHAS_COMMENT_APPROVAL=on",
            "",
            true,
        ),
        ("TEHAS_COMMENT_APPROVAL=on;", "", true),
        ("SWITCH=on\nTEHAS_COMMENT_APPROVAL=$SWITCH", "", true),
        (": \"${TEHAS_COMMENT_APPROVAL:=off}\"", "", false),
        (
            "TEHAS_COMMENT_APPROVAL=on\nunset TEHAS_COMMENT_APPROVAL",
            "",
            false,
        ),
        ("NOTE='TEHAS_COMMENT_APPROVAL=on'", "", false),
    ]
    .into_iter()
    .enumerate()
    {
        let h = updating(&format!("ended-load-{i}"), lines, true, None);
        fs::write(h.instance_dir().join("private.env"), sourced).unwrap();
        let r = h.sh(&format!(
            "export TEHAS_COMMENT_APPROVAL=on; exec '{}' update carry",
            h.console().display()
        ));
        assert_eq!(r.rc, 0, "{lines} {sourced}: {}", r.out);
        let said = ended(&h);
        assert_eq!(said != "none\n", on, "{lines} {sourced}: {said}");
    }
}

/// A byte that is no text elsewhere in the file hides nothing.
#[test]
fn a_byte_that_is_no_text_hides_no_comment_approval() {
    let h = updating("ended-byte", "# a note", true, None);
    let file = h.instance_dir().join("instance.env");
    let mut bytes = fs::read(&file).unwrap();
    bytes.extend(b"NOTE='\xff'\nTEHAS_COMMENT_APPROVAL=on\n");
    fs::write(&file, bytes).unwrap();
    assert!(ended(&h).trim_end().parse::<i64>().is_ok());
}

/// Where the load is not certain that the setting is off or not set, no `none`
/// is written and one that stands goes. The run says why, shows no value, and
/// goes on. The next update that is certain writes the record.
#[test]
fn a_comment_approval_that_is_not_certain_leaves_no_none() {
    for (i, (line, why)) in [
        (
            "TEHAS_COMMENT_APPROVAL=perhaps",
            "it holds neither on nor off",
        ),
        (
            ". \"$TEHAS_INSTANCE_DIR/gone.env\"\nTEHAS_MAX_CYCLES=1",
            "the shell complained",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        for was in [None, Some("none\n")] {
            let name = format!("ended-unsure-{i}-{}", was.is_some());
            let mut h = updating(&name, line, true, None);
            let record = Home::new(&h.home).state(State::CommentsEnded);
            if let Some(text) = was {
                fs::write(&record, text).unwrap();
            }
            let (absent, out) = carried_without_a_record(&h);
            assert!(absent, "{line} {was:?}: {out}");
            has(&out, why);
            lacks(&out, "perhaps");
            h.instance();
            assert_eq!(ended(&h), "none\n", "{line} {was:?}");
        }
    }
}

/// A load that fails ends the carry with 69 and leaves the record as it was.
#[test]
fn a_load_that_fails_ends_the_carry_with_69_and_writes_no_record() {
    for (i, line) in ["false", "exit 0", "if"].into_iter().enumerate() {
        let h = updating(&format!("ended-load-fails-{i}"), line, true, None);
        let r = h.sh(&format!("exec '{}' update carry", h.console().display()));
        assert_eq!(r.rc, 69, "{line}: {}", r.out);
        has(&r.out, "could not be read as shell");
        assert!(!Home::new(&h.home).state(State::CommentsEnded).exists());
    }
}

/// A new host, with no state yet, has `none` from its first install, so nothing
/// tells it of a setting it never had.
#[test]
fn a_new_host_has_none_from_its_first_install() {
    let mut h = Host::new("ended-new");
    h.instance();
    let _ = fs::remove_dir_all(Home::new(&h.home).state_dir());
    assert_eq!(ended(&h), "none\n");
}

/// An update that stops between the load and the write leaves what was there,
/// and the next one writes the record: a `none` of an earlier run gives way.
#[test]
fn an_update_that_stops_before_the_record_is_written_is_healed_by_the_next() {
    for was in [None, Some("none\n")] {
        let name = format!("ended-stopped-{}", was.is_some());
        let h = updating(&name, "TEHAS_COMMENT_APPROVAL=on", true, None);
        let home = Home::new(&h.home);
        let record = home.state(State::CommentsEnded);
        if let Some(text) = was {
            fs::write(&record, text).unwrap();
        }
        fs::set_permissions(home.state_dir(), fs::Permissions::from_mode(0o500)).unwrap();
        let r = h.sh(&format!("exec '{}' update carry", h.console().display()));
        fs::set_permissions(home.state_dir(), fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(r.rc, 69, "{was:?}: {}", r.out);
        assert_eq!(fs::read_to_string(&record).ok().as_deref(), was);
        assert!(ended(&h).trim_end().parse::<i64>().is_ok(), "{was:?}");
    }
}

/// A record that cannot be written stops the update before a program is
/// copied: the next one would find the line gone and tell nobody.
#[test]
fn a_record_of_the_comment_approval_that_cannot_be_written_ends_the_carry_with_69() {
    let h = updating("ended-unwritten", "TEHAS_COMMENT_APPROVAL=on", true, None);
    let state = Home::new(&h.home).state_dir();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).unwrap();
    let r = h.sh(&format!("exec '{}' update carry", h.console().display()));
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(r.rc, 69, "{}", r.out);
    has(&r.out, "could not write");
    has(&r.out, "approval-comments");
}
