//! tehas work and the dispatcher's approval record: the text a cycle works on
//! is the text somebody approved, and the links and comments the record names
//! are what the cycle is given.

mod work;

use serde_json::json;
use std::fs;
use tehas_core::cycle_notes::Note;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::testing::install_gh_shim;
use work::{has, lacks, World, A, PNG};

fn world(name: &str) -> World {
    let w = World::new(name);
    install_gh_shim(&w.home).unwrap();
    w.stub_github();
    w
}

/// What a stub was called with, as `$(t_calls name)` gives it.
fn calls(w: &World, name: &str) -> String {
    w.calls(name).trim_end_matches('\n').to_string()
}

fn gh(w: &World) -> String {
    calls(w, "gh")
}

fn curl(w: &World) -> String {
    calls(w, "curl")
}

/// How many docker calls ran something: a container started for each.
fn containers(w: &World) -> usize {
    fs::read_dir(w.path("calls"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("docker.args."))
                .count()
        })
        .unwrap_or(0)
}

// --- The text a cycle works on -----------------------------------------------

#[test]
fn without_the_state_store_a_start_stops_at_78_before_github_is_asked() {
    let w = world("no-store");
    w.images_off();
    w.issue_is("Words only.", "NONE", "");
    w.record_is("alice", "Words only.", &[]);
    fs::remove_file(w.home.join("libexec/store")).unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "tehas work: ERROR: the state store is not installed (run install.sh)",
    );
    assert_eq!(gh(&w), "");
    assert_eq!(containers(&w), 0);
}

/// An account ids file that is there and cannot be read stops a start with an
/// approval at 78 before GitHub is asked: no read, no comment, no label. One
/// line says what cannot be read and how to repair it, and the refusal note
/// carries it to the factory's line. With no token kept, a start that asked
/// for one would mint it from GitHub: none is asked for.
#[test]
fn an_account_ids_file_that_cannot_be_read_stops_a_start_at_78_before_github_is_asked() {
    let w = world("ids-unread");
    w.images_off();
    w.issue_is("Words only.", "NONE", "");
    w.record_is("alice", "Words only.", &[]);
    for dir in [TokenDir::App, TokenDir::Cycle] {
        let _ = fs::remove_dir_all(Home::new(&w.home).token_dir(dir));
    }
    let ids = Home::new(&w.home).state(State::AccountIds);
    let _ = fs::remove_file(&ids);
    fs::create_dir_all(&ids).unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 78, "{}", r.out);
    let file = State::AccountIds.relative();
    let said: Vec<&str> = r
        .out
        .lines()
        .filter(|l| l.starts_with("tehas work:") && l.contains(file))
        .collect();
    assert_eq!(said.len(), 1, "{}", r.out);
    has(said[0], &format!("tehas work: {file} cannot be read: "));
    has(said[0], "tehas update");
    has(said[0], "not starting a cycle");
    assert_eq!(gh(&w), "", "no call reaches the code host");
    assert_eq!(curl(&w), "", "no token is minted");
    for dir in [TokenDir::App, TokenDir::Cycle] {
        assert!(!Home::new(&w.home).token_dir(dir).join("token").exists());
    }
    assert_eq!(containers(&w), 0);
    assert_eq!(
        fs::read_to_string(Home::new(&w.home).cycle_note(7, Note::Refused)).unwrap(),
        "account-ids-unreadable\n"
    );
}

// --- The title of the issue --------------------------------------------------

const STORE_FAULTS: &[(i32, &str)] = &[
    (78, "store: corrupt: the file is not a database"),
    (1, "store: busy #7: the database is locked"),
];

#[test]
fn with_nothing_given_approvals_the_store_cannot_read_start_no_cycle_exit_4_and_nothing_falls_back_to_running_anyway(
) {
    let w = world("approval-unread");
    for (rc, line) in STORE_FAULTS {
        w.images_off();
        w.issue_is("Words only.", "NONE", "");
        w.record_is("alice", "Words only.", &[]);
        w.store_answers("approval-view", *rc, line, 0);
        let r = w.work7();
        assert_eq!(r.rc, 4, "{line}: {}", r.out);
        assert_eq!(containers(&w), 0);
        has(
            &r.out,
            "tehas work: the approval of this issue could not be read, not starting a cycle",
        );
        lacks(&r.out, "a run by hand");
        let calls = gh(&w);
        lacks(&calls, "events");
        lacks(&calls, &w.t().join("home").to_string_lossy());
        has(&calls, "Tehas started no cycle: the approval of this issue could not be read. To retry, apply `tehas:ready`.");
    }
}

#[test]
fn with_nothing_given_an_issue_that_cannot_be_read_starts_no_cycle_exit_4_and_it_is_not_said_as_a_change(
) {
    let w = world("issue-unread");
    w.images_off();
    w.record_is("alice", "Words only.", &[]);
    let _ = fs::remove_file(w.fx.join("issue.json"));
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    assert_eq!(containers(&w), 0);
    has(&r.out, "tehas work: the issue could not be read for its text: GitHub refused the read, not starting a cycle");
    lacks(&r.out, "changed after the approval");
    has(&gh(&w), "Tehas started no cycle: the issue could not be read for its text: GitHub refused the read. To retry, apply `tehas:ready`.");
}

#[test]
fn with_nothing_given_and_no_record_the_cycle_starts_and_the_line_says_a_run_by_hand_is_its_own_approval(
) {
    let w = world("no-record");
    w.images_off();
    w.issue_is("Words only.", "NONE", "");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &r.out,
        "tehas work: no approval is recorded on this host for #7; a run by hand is its own approval",
    );
    lacks(&r.out, "changed");
    assert_eq!(gh(&w), "");
}

#[test]
fn with_nothing_given_an_approval_that_started_nothing_is_no_approval_the_run_is_by_hand() {
    let w = world("approval-unused");
    w.images_off();
    w.issue_is("Words only.", "NONE", "");
    w.approve(7, "alice", "approved", 1_760_000_000, &[]);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &r.out,
        "tehas work: no approval is recorded on this host for #7; a run by hand is its own approval",
    );
    assert_eq!(gh(&w), "");
}

// --- The links of the record -------------------------------------------------

#[test]
fn an_approval_that_cannot_be_read_starts_no_cycle_exit_4() {
    let w = world("links-unread");
    w.images_on(&[]);
    w.issue_is("Words only.", "OWNER", "");
    w.record_is("alice", "Words only.", &[]);
    w.store_answers(
        "approval-view",
        78,
        "store: unreadable: the store holds no schema",
        0,
    );
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    has(&r.out, "the approval of this issue could not be read");
    assert_eq!(containers(&w), 0);
    assert_eq!(curl(&w), "");
}

#[test]
fn with_no_start_on_record_the_issue_is_read_as_by_hand() {
    let w = world("links-by-hand");
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), PNG);
    w.issue_is(&format!("![a]({A}/1111)"), "NONE", "");
    w.labelled_by("alice");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(
        w.manifest("[(.images | map(.link)), .approval]"),
        format!("[[\"{A}/1111\"],null]")
    );
    has(&gh(&w), "events");
    has(
        &r.out,
        "no approval is recorded on this host for #7; a run by hand is its own approval",
    );
}

// --- Comments ----------------------------------------------------------------

// --- Under tehasbot cycle ----------------------------------------------------

/// The start the cycle made from the unit on `by`'s approval of the issue's
/// text, and tehas work given its attempt.
fn unit_start(w: &World, by: &str) {
    w.record_is(by, "Words only.", &[]);
    w.env("TEHAS_CYCLE_ATTEMPT", "1");
}

#[test]
fn under_a_cycle_a_store_that_cannot_be_read_is_never_a_run_by_hand_exit_4_no_labeller_asked_f3() {
    let w = world("unit-unread");
    for (rc, line) in STORE_FAULTS {
        w.images_on(&[]);
        w.net(&format!("{A}/1111"), PNG);
        w.issue_is(&format!("![a]({A}/1111)"), "NONE", "");
        w.labelled_by("alice");
        unit_start(&w, "alice");
        w.store_answers("approval-view", *rc, line, 0);
        let r = w.work7();
        assert_eq!(r.rc, 4, "{line}: {}", r.out);
        has(
            &r.out,
            "tehas work: the approval of this start could not be read, not starting a cycle",
        );
        lacks(&r.out, "a run by hand");
        lacks(&gh(&w), "events");
        assert_eq!(curl(&w), "");
        assert_eq!(containers(&w), 0);
    }
}

#[test]
fn under_a_cycle_a_start_that_used_no_approval_and_is_no_start_by_hand_starts_nothing() {
    let w = world("unit-unused");
    w.images_off();
    w.issue_is("Words only.", "NONE", "");
    unit_start(&w, "alice");
    // The attempt named is not the one that used it.
    w.env("TEHAS_CYCLE_ATTEMPT", "2");
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    has(
        &r.out,
        "tehas work: no approval of this start is on record, not starting a cycle",
    );
    assert_eq!(containers(&w), 0);
}

#[test]
fn under_a_cycle_by_hand_the_run_is_by_hand_the_label_s_account_approves_as_it_always_has() {
    let w = world("unit-by-hand");
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), PNG);
    w.issue_is(&format!("![a]({A}/1111)"), "NONE", "");
    w.labelled_by("alice");
    w.started(7, &["--by-hand"]);
    w.env("TEHAS_CYCLE_ATTEMPT", "1");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(&r.out, "a run by hand is its own approval");
    has(&gh(&w), "events");
    assert_eq!(w.manifest(".images | length"), "1");
    // It touched no approval.
    let v = w.row(&["approval-current", "7"]);
    assert_eq!(
        json!([v["approval"], v["current"]]).to_string(),
        "[null,null]"
    );
}
