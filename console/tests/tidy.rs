//! `console tidy run`: the settings and the words it refuses before its first
//! call, and its help, on a host where a call to GitHub fails the case; and
//! the cases ported from test/tidy_test.sh (T15). Since the built-in code
//! host left the workspace the poll asks the operator's site for the words of
//! the marks and reads the closers through the tickets port: the laws arm the
//! site with the ports' fake (`serve_keeping_gh`, the stub gh kept for what
//! the ports do not answer), and the words the poll searches, removes and
//! adds are the site's own words for the typed marks, read off the fake. The
//! stub answers the search from `closed.json` and records the edits; a marker
//! file makes the search fail or hang. The closer of an issue is seeded as a
//! typed ticket on the fake's world, and what the read was asked is the
//! fake's record: a ticket the world does not hold fails the read whole, so
//! an issue that must not be asked is held off the world. The rule of the
//! closers' read is tested on the ports' fake (console/ops/src/tidy.rs).

mod common;

use common::*;
use serde_json::json;
use std::fs;
use std::time::{Duration, Instant};
use tehas_core::testing::install_gh_shim;
use tehas_ports::fake::{Op, TicketsOp, World as FakeWorld};
use tehas_ports::{Act, ChangeNo, CloseReason, Closer, Mark, Site as _, State};

/// The label of one of the poll's marks, as the site spells it: the ports'
/// fake's word for a typed mark, read off the fake. The poll asks the served
/// site for these words and keeps no table of its own; this file spells no
/// word either, save the person's labels the table has never named.
fn word(mark: Mark) -> String {
    tehas_ports::fake::FakeSite::new(&FakeWorld::new()).mark_name(&mark)
}

fn running() -> String {
    word(Mark::State(State::Running))
}
fn awaiting() -> String {
    word(Mark::State(State::AwaitingMerge))
}
fn question() -> String {
    word(Mark::State(State::Question))
}
fn planning() -> String {
    word(Mark::State(State::Planning))
}
fn refreshing() -> String {
    word(Mark::State(State::Refreshing))
}
fn blocked() -> String {
    word(Mark::Act(Act::Block))
}
fn ready() -> String {
    word(Mark::Act(Act::Approve))
}
fn plan() -> String {
    word(Mark::Act(Act::Plan))
}
fn refine() -> String {
    word(Mark::Act(Act::Refine))
}
fn shipped() -> String {
    word(Mark::State(State::Shipped))
}
fn replaced() -> String {
    word(Mark::State(State::Replaced))
}
fn refined() -> String {
    word(Mark::State(State::Refined))
}
fn keep() -> String {
    word(Mark::State(State::NeedsPerson))
}
fn epic() -> String {
    word(Mark::Epic)
}

/// The labels a closed issue can still carry that no mark names: tehas:urgent
/// and tehas:next went with the priority field and tehas:prototype with T16,
/// so a repository can hold them from 1.x and the cases pin that the poll
/// never moves one. They are spelled here, the only place that names them;
/// the poll's own words are the site's.
const URGENT: &str = "tehas:urgent";
const NEXT: &str = "tehas:next";
const PROTOTYPE: &str = "tehas:prototype";
const BUG: &str = "bug";

/// A host with the minimal instance and gh unstubbed.
fn host(name: &str) -> World {
    let w = World::new(&format!("tidy-{name}"));
    fs::remove_file(w.t().join("bin/gh")).unwrap();
    w
}

/// The console's tidy as a poll runs it, with these words.
fn tidy(w: &World, words: &str) -> Run {
    w.sh(&format!(
        r#". "$T_ROOT/lib/config.sh"; tehas_load || exit 78; exec "$TEHAS_CONSOLE" tidy run {words}"#
    ))
}

#[track_caller]
fn rc(r: &Run, want: i32) {
    assert_eq!(r.rc, want, "exit {want} and not {}:\n{}", r.rc, r.out);
}

#[test]
fn without_the_repository_nothing_is_called_exit_78() {
    let w = host("no-repo");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    // The words of the marks come from the kept site before any setting is
    // read: the site stands, the repository is missing, and nothing is called.
    let _st = w.serve_keeping_gh(FakeWorld::new());
    let r = tidy(&w, "");
    rc(&r, 78);
    has(&r.out, "TEHAS_REPO is not set");
    assert_eq!(_st.asked().len(), 0, "the site was asked");
}

#[test]
fn a_tehas_tidy_wait_that_is_no_number_of_seconds_stops_it_before_the_first_call_exit_78() {
    for bad in ["0", "007", "soon", "100000"] {
        let w = host(&format!("wait-{bad}"));
        let _st = w.serve_keeping_gh(FakeWorld::new());
        w.set_env(&[&format!("TEHAS_TIDY_WAIT={bad}")]);
        let r = tidy(&w, "");
        rc(&r, 78);
        has(
            &r.out,
            &format!("TEHAS_TIDY_WAIT is not a number of seconds: {bad}"),
        );
        assert_eq!(_st.asked().len(), 0, "the site was asked");
    }
}

#[test]
fn an_unknown_argument_is_refused_before_the_settings_are_read_exit_64() {
    let w = host("unknown");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    let _st = w.serve_keeping_gh(FakeWorld::new());
    let r = tidy(&w, "--dryrun");
    rc(&r, 64);
    has(&r.out, "tehas tidy: unknown argument: --dryrun");
    rc(&tidy(&w, "--dry-run --help"), 64);
}

#[test]
fn help_prints_the_usage_and_calls_nothing() {
    let w = host("help");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    // The usage names the label of a merge as the site spells it: the words
    // are asked, and no read of any port follows.
    let _st = w.serve_keeping_gh(FakeWorld::new());
    let r = tidy(&w, "--help");
    rc(&r, 0);
    has(&r.out, "Usage:");
    has(&r.out, &shipped());
    assert_eq!(_st.asked().len(), 0, "the site was asked");
}

#[test]
fn a_home_whose_shim_cannot_be_run_is_a_stop_that_names_it_exit_78() {
    // The settings pass and the run's gh is the home's shim: with no shim
    // to run the tidy stops naming its path, which tells it from a missing
    // setting (#3694, hard rule 2). The host here never installs one.
    let w = host("no-shim");
    w.instance(&["TEHAS_GITHUB_APP_ID=1", "TEHAS_REPO=acme/widget"]);
    let _st = w.serve_keeping_gh(FakeWorld::new());
    let r = tidy(&w, "");
    rc(&r, 78);
    has(&r.out, "cannot be run");
    has(&r.out, &w.home.join("shim/gh").display().to_string());
}

/// The answers of the stub for a tidy poll: the search from `closed.json`
/// and the edits that answer only for the issue `edit-fails-on` names. The
/// read of the closers left the stub with the built-in code host: it is the
/// tickets port's, on the fake. A marker file makes the search fail or hang;
/// a hang that runs to its end leaves its own marker, so a case reads that
/// the wait cut it.
fn tidy_gh() -> String {
    format!(
        r#"case "$*" in
  "{list} "*)
    [ ! -e "$T/fx/search-fails" ] || exit 1
    [ ! -e "$T/fx/search-hangs" ] || {{ sleep 20; : >"$T/{SEARCH_ENDED}"; exit 1; }}
    cat "$T/fx/closed.json" ;;
  "{edit} "*)
    [ "$3" != "$(cat "$T/fx/edit-fails-on" 2>/dev/null)" ] || exit 1 ;;
esac"#,
        list = GH_ISSUE_LIST,
        edit = GH_ISSUE_EDIT,
    )
}

/// The marker a hanging search leaves when its 20 s sleep ends: a call the
/// wait cut never leaves one.
const SEARCH_ENDED: &str = "fx/search-hang-ended";

/// The tidy wait of the hang cases, and their ceiling: each cut costs the
/// wait and the 1 s grace, well under the stub's 20 s hang, and a normal
/// call on a loaded runner fits in the wait.
const HANG_WAIT: &str = "TEHAS_TIDY_WAIT=3";
const HANG_CEILING: Duration = Duration::from_secs(12);

/// A host with the minimal instance and the home's shim, the poll's store
/// holding the fresh database a running host has (the console reads the id
/// on record there before it asks the site), gh answering search and edit
/// as `tidy_gh` does, and the operator's site served by the ports' fake:
/// the words of the marks and the read of the closers are the site's.
fn poll_host(name: &str) -> (World, Stand) {
    let w = World::new(&format!("tidy-{name}"));
    install_gh_shim(&w.home).unwrap();
    w.gh_stub(&tidy_gh());
    w.minimal(&[]);
    let st = w.serve_keeping_gh(FakeWorld::new());
    (w, st)
}

/// One closed issue of the search's answer. `state` is absent for the row
/// that names none. The label names are the site's words, as the fake
/// spells them for the marks, plus the person's own labels by name.
fn closed_row(n: u64, state: Option<&str>, labels: &[String]) -> String {
    let mut row = serde_json::Map::new();
    row.insert("number".to_string(), json!(n));
    if let Some(s) = state {
        row.insert("state".to_string(), json!(s));
    }
    row.insert(
        "labels".to_string(),
        json!(labels
            .iter()
            .map(|l| json!({"name": l}))
            .collect::<Vec<_>>()),
    );
    serde_json::to_string(&row).unwrap()
}

fn closed_answer(rows: &[String]) -> String {
    format!("[{}]", rows.join(","))
}

/// The site holds issue `n` closed: by a change of this project, merged or
/// not, or by a person. `several_with_closers` answers that for it; a
/// ticket the world does not hold fails the read whole, so the issues a
/// poll must not be asked about are the ones that stay off the world.
fn closed_by(st: &Stand, n: u64, merged: Option<bool>) {
    let no = ChangeNo::new(10_000 + n).expect("a change number");
    st.world.clone().ticket(n, |t| match merged {
        Some(m) => t.closed_by(CloseReason::Done, Closer::Change { no, merged: m }),
        None => t.closed(CloseReason::Done),
    });
}

fn merged(st: &Stand, n: u64) {
    closed_by(st, n, Some(true));
}

fn unmerged(st: &Stand, n: u64) {
    closed_by(st, n, Some(false));
}

fn by_hand(st: &Stand, n: u64) {
    closed_by(st, n, None);
}

/// Whether the poll asked the site for the closers at all.
fn closers_asked(st: &Stand) -> u32 {
    st.calls(Op::Tickets(TicketsOp::SeveralWithClosers))
}

/// The line of a read that answered and named no merged closer.
fn no_closer() -> String {
    "no merged pull request was read as the closer".to_string()
}

/// The reason after `failed` is the port's: these issues are off the site,
/// which answers not found and fails the read whole. The cases pin the rest.
fn read_failed_line(n: u64) -> String {
    format!(
        "WARN: tidy: the read of what closed these issues failed: not found, or not visible to this actor, {SHIPPED} was not added for {n} issues",
        SHIPPED = shipped()
    )
}

/// The recorded calls that begin with the words, one per line, as the
/// shared stub writes them.
fn calls_begin(w: &World, words: &str) -> String {
    w.gh()
        .lines()
        .filter(|l| l.starts_with(words))
        .collect::<Vec<_>>()
        .join("\n")
}

fn edits(w: &World) -> String {
    calls_begin(w, GH_ISSUE_EDIT)
}

fn search(w: &World) -> String {
    calls_begin(w, GH_ISSUE_LIST)
}

fn count_lines(hay: &str, needle: &str) -> usize {
    hay.lines().filter(|l| l.contains(needle)).count()
}

fn count_with(hay: &str, needles: &[&str]) -> usize {
    hay.lines()
        .filter(|l| needles.iter().all(|n| l.contains(n)))
        .count()
}

/// The ceiling of one closer read, from the console itself, so a case
/// cannot ask for a number the same console reads with.
fn page_count(w: &World) -> u64 {
    let r = w.sh(
        r#". "$T_ROOT/lib/config.sh"; tehas_load || exit 78; exec "$TEHAS_CONSOLE" shipped page"#,
    );
    r.out
        .trim()
        .parse()
        .expect("the page of the console's own query")
}

#[test]
fn a_closed_issue_loses_awaiting_merge_and_keeps_needs_human_attention_and_shipped() {
    let (w, _st) = poll_host("keep");
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(
            194,
            Some("CLOSED"),
            &[awaiting(), keep(), shipped()],
        )]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 194 --repo acme/widget --remove-label {AWAITING}",
            AWAITING = awaiting()
        )
    );
    has(
        &r.out,
        &format!("tidy #194: removed {AWAITING}", AWAITING = awaiting()),
    );
    lacks(&r.out, &keep());
    assert_eq!(count_with(&w.gh(), &[GH_ISSUE_EDIT, "--add-label"]), 0);
    lacks(&r.out, &format!("added {SHIPPED}", SHIPPED = shipped()));
    lacks(&r.out, "was not added");
    // The issue carries the label of a merge already: the read is not asked.
    assert_eq!(closers_asked(&_st), 0);
}

#[test]
fn every_state_label_comes_off_one_closed_issue_in_one_edit() {
    let (w, _st) = poll_host("all-labels");
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(
            5,
            Some("CLOSED"),
            &[
                running(),
                awaiting(),
                question(),
                planning(),
                refreshing(),
                blocked(),
                ready(),
                plan(),
                refine(),
                URGENT.to_string(),
                NEXT.to_string(),
                PROTOTYPE.to_string(),
                epic(),
                BUG.to_string(),
            ],
        )]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    let e = edits(&w);
    assert_eq!(e.lines().count(), 1, "{e}");
    for l in [
        running(),
        question(),
        planning(),
        refreshing(),
        blocked(),
        ready(),
        plan(),
        refine(),
    ] {
        has(&e, &format!("--remove-label {l}"));
    }
    for l in [
        URGENT.to_string(),
        NEXT.to_string(),
        PROTOTYPE.to_string(),
        epic(),
        BUG.to_string(),
    ] {
        lacks(&format!(" {e} "), &format!(" --remove-label {l} "));
    }
    has(
        &r.out,
        &format!("tidy #5: removed {RUNNING} {AWAITING} {QUESTION} {PLANNING} {REFRESHING} {BLOCKED} {READY} {PLAN} {REFINE}", RUNNING = running(), AWAITING = awaiting(), QUESTION = question(), PLANNING = planning(), REFRESHING = refreshing(), BLOCKED = blocked(), READY = ready(), PLAN = plan(), REFINE = refine()),
    );
}

#[test]
fn the_search_names_only_the_state_labels_never_shipped_or_a_persons_labels() {
    let (w, _st) = poll_host("search-words");
    w.fx("fx/closed.json", "[]");
    let r = tidy(&w, "");
    rc(&r, 0);
    let s = search(&w);
    let states = [
        running(),
        awaiting(),
        question(),
        planning(),
        refreshing(),
        blocked(),
        ready(),
        plan(),
        refine(),
    ];
    let quoted: Vec<String> = states.iter().map(|state| format!("\"{state}\"")).collect();
    has(&s, &format!("--search label:{}", quoted.join(",")));
    for l in [
        shipped(),
        keep(),
        URGENT.to_string(),
        NEXT.to_string(),
        PROTOTYPE.to_string(),
        epic(),
        replaced(),
        refined(),
    ] {
        lacks(&s, &format!("\"{l}\""));
    }
}

#[test]
fn an_answer_that_is_no_list_of_issues_is_the_failed_search_exit_1() {
    // An answer of the search that is no list - no JSON, an object, a bare
    // number - is the failed search, and not the empty list of a poll with
    // nothing to tidy.
    let (w, _st) = poll_host("no-list");
    w.fx("fx/closed.json", r#"{"data":{}}"#);
    let r = tidy(&w, "");
    rc(&r, 1);
    has(
        &r.out,
        "WARN: tidy: the console could not read the answer of the search",
    );
    assert_eq!(edits(&w), "");
}

#[test]
fn the_plan_is_what_the_poll_edits_and_its_ask_names_who_is_read() {
    // An issue that already carries the label comes off the edit list like
    // any other and is not named to the read: the read answered for 7, the
    // only issue on the site, so it named no other - an issue the world
    // does not hold would have failed the whole read.
    let (w, st) = poll_host("plan");
    by_hand(&st, 7);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[
            closed_row(7, Some("CLOSED"), &[running()]),
            closed_row(8, Some("CLOSED"), &[question(), shipped()]),
        ]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 7 --repo acme/widget --remove-label {RUNNING}\n{GH_ISSUE_EDIT} 8 --repo acme/widget --remove-label {QUESTION}"
        , RUNNING = running(), QUESTION = question())
    );
    assert_eq!(closers_asked(&st), 1, "one read of the closers");
    has(&r.out, &no_closer());
    lacks(&r.out, "the read of what closed these issues failed");
}

#[test]
fn one_search_a_poll_for_the_closed_issues_of_the_repository() {
    // The search is the one call of a poll that found nothing to tidy, and
    // no poll that found nothing makes a call about a closer. The poll's
    // wiring asks the store for the id on record before it reads: the
    // case's host holds a fresh database, as a running host does, so the
    // read answers and the silence the law pins is the whole of the run.
    let (w, st) = poll_host("one-search");
    w.store_db();
    w.fx("fx/closed.json", "[]");
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(count_lines(&w.gh(), GH_ISSUE_LIST), 1);
    has(&search(&w), "--repo acme/widget --state closed");
    assert_eq!(closers_asked(&st), 0);
    assert_eq!(r.out, "");
}

#[test]
fn an_issue_that_already_carries_shipped_gets_no_second_add_and_no_read() {
    let (w, st) = poll_host("had-shipped");
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(44, Some("CLOSED"), &[awaiting(), shipped()])]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 44 --repo acme/widget --remove-label {AWAITING}",
            AWAITING = awaiting()
        )
    );
    assert_eq!(closers_asked(&st), 0);
    lacks(&r.out, &format!("added {SHIPPED}", SHIPPED = shipped()));
    lacks(&r.out, "was not added");
}

#[test]
fn of_two_closed_issues_only_the_one_without_the_label_is_read_and_labelled() {
    // The read named 45 alone: 46 is off the site, and a read that asked
    // it would have failed whole and left 45 without its label.
    let (w, st) = poll_host("two-issues");
    merged(&st, 45);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[
            closed_row(45, Some("CLOSED"), &[awaiting()]),
            closed_row(46, Some("CLOSED"), &[running(), shipped()]),
        ]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 45 --repo acme/widget --remove-label {AWAITING} --add-label {SHIPPED}\n{GH_ISSUE_EDIT} 46 --repo acme/widget --remove-label {RUNNING}"
        , RUNNING = running(), AWAITING = awaiting(), SHIPPED = shipped())
    );
    assert_eq!(closers_asked(&st), 1, "one read of the closers");
    assert_eq!(count_lines(&r.out, "was not added"), 0);
}

#[test]
fn an_open_issue_is_never_touched_whatever_the_answer_says() {
    // The poll's wiring asks the store for the id on record before it
    // reads: the case's host holds a fresh database, as a running host
    // does, so the read answers and the silence the law pins is the whole
    // of the run. Neither issue is on the site: a poll that read one would
    // say so on the record of failed reads.
    let (w, st) = poll_host("open");
    w.store_db();
    w.fx(
        "fx/closed.json",
        &closed_answer(&[
            closed_row(8, Some("OPEN"), &[awaiting()]),
            closed_row(9, None, &[question()]),
        ]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(edits(&w), "");
    assert_eq!(closers_asked(&st), 0);
    assert_eq!(r.out, "");
}

#[test]
fn a_closed_issue_with_no_state_label_is_not_edited() {
    let (w, st) = poll_host("no-state-label");
    merged(&st, 10);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(10, Some("CLOSED"), &[shipped(), keep()])]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(edits(&w), "");
    assert_eq!(closers_asked(&st), 0);
}

#[test]
fn a_closed_issue_whose_cycle_still_holds_its_lock_waits_for_the_cycle() {
    // The issue that waits for its cycle is not asked about at all: 11 is
    // off the site, and a read that named it would have failed whole and
    // left 12 without its label.
    let (w, st) = poll_host("cycle-lock");
    merged(&st, 12);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[
            closed_row(11, Some("CLOSED"), &[running()]),
            closed_row(12, Some("CLOSED"), &[running()]),
        ]),
    );
    fs::create_dir_all(w.at().cycles_dir()).unwrap();
    let lock = fs::File::create(w.at().cycles_dir().join("11.lock")).unwrap();
    lock.lock().unwrap();
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 12 --repo acme/widget --remove-label {RUNNING} --add-label {SHIPPED}",
            RUNNING = running(),
            SHIPPED = shipped()
        )
    );
    lacks(&r.out, "#11");
    assert_eq!(closers_asked(&st), 1, "one read of the closers");
}

#[test]
fn the_labels_come_off_an_issue_when_the_closer_was_merged() {
    let (w, st) = poll_host("closer-merged");
    merged(&st, 13);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(13, Some("CLOSED"), &[running()])]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 13 --repo acme/widget --remove-label {RUNNING} --add-label {SHIPPED}",
            RUNNING = running(),
            SHIPPED = shipped()
        )
    );
    assert_eq!(closers_asked(&st), 1, "one read of the closers");
    has(
        &r.out,
        &format!("tidy #13: added {SHIPPED}", SHIPPED = shipped()),
    );
}

#[test]
fn a_dry_run_removes_nothing_and_says_what_it_would_remove() {
    let (w, st) = poll_host("dry-run");
    merged(&st, 194);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(194, Some("CLOSED"), &[awaiting(), question()])]),
    );
    let r = tidy(&w, "--dry-run");
    rc(&r, 0);
    assert_eq!(edits(&w), "");
    assert_eq!(count_lines(&w.gh(), GH_ISSUE_LIST), 1);
    has(
        &r.out,
        &format!(
            "tidy #194: would remove {AWAITING} {QUESTION}",
            AWAITING = awaiting(),
            QUESTION = question()
        ),
    );
    has(
        &r.out,
        &format!("tidy #194: would add {SHIPPED}", SHIPPED = shipped()),
    );
    lacks(
        &r.out,
        &format!("removed {AWAITING}", AWAITING = awaiting()),
    );
}

#[test]
fn a_dry_run_of_an_issue_whose_closer_cannot_be_read_says_nothing_about_the_label() {
    // The read failed at all: one line for the poll says so, and no line
    // calls the closer unmerged for an issue the read never answered.
    let (w, _st) = poll_host("dry-no-closer");
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(194, Some("CLOSED"), &[awaiting()])]),
    );
    let r = tidy(&w, "--dry-run");
    rc(&r, 0);
    assert_eq!(edits(&w), "");
    has(
        &r.out,
        &format!("tidy #194: would remove {AWAITING}", AWAITING = awaiting()),
    );
    lacks(&r.out, &format!("would add {SHIPPED}", SHIPPED = shipped()));
    has(&r.out, &read_failed_line(1));
    lacks(&r.out, &no_closer());
}

#[test]
fn a_failed_search_is_logged_nothing_is_edited_exit_1() {
    let (w, _st) = poll_host("search-fails");
    w.fx("fx/search-fails", "");
    let r = tidy(&w, "");
    rc(&r, 1);
    has(
        &r.out,
        "WARN: tidy: the search for closed issues with state labels failed",
    );
    assert_eq!(edits(&w), "");
}

#[test]
fn an_answer_that_cannot_be_read_is_logged_exit_1() {
    // The word a poll gets for bytes that hold no JSON at all, named as
    // itself: the search answered, so the line is the console's and not
    // the stub's.
    let (w, _st) = poll_host("not-json");
    w.fx("fx/closed.json", "not json");
    let r = tidy(&w, "");
    rc(&r, 1);
    has(
        &r.out,
        "WARN: tidy: the console could not read the answer of the search",
    );
}

#[test]
fn a_search_that_hangs_is_cut_off_at_the_tidy_wait() {
    let (w, _st) = poll_host("search-hangs");
    w.fx("fx/search-hangs", "");
    w.set_env(&[HANG_WAIT]);
    let start = Instant::now();
    let r = tidy(&w, "");
    rc(&r, 1);
    assert!(
        start.elapsed() < HANG_CEILING,
        "the wait did not cut the search off"
    );
    assert!(
        !w.t().join(SEARCH_ENDED).exists(),
        "the search ran to its end"
    );
    has(
        &r.out,
        "WARN: tidy: the search for closed issues with state labels failed",
    );
}

#[test]
fn an_issue_a_merged_pull_request_closed_gets_shipped_with_its_removals() {
    let (w, st) = poll_host("three-issues");
    merged(&st, 30);
    unmerged(&st, 31);
    by_hand(&st, 32);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[
            closed_row(30, Some("CLOSED"), &[awaiting()]),
            closed_row(31, Some("CLOSED"), &[running()]),
            closed_row(32, Some("CLOSED"), &[ready()]),
        ]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    let e = edits(&w);
    assert_eq!(e.lines().count(), 3, "{e}");
    assert_eq!(
        e,
        format!(
            "{GH_ISSUE_EDIT} 30 --repo acme/widget --remove-label {AWAITING} --add-label {SHIPPED}\n{GH_ISSUE_EDIT} 31 --repo acme/widget --remove-label {RUNNING}\n{GH_ISSUE_EDIT} 32 --repo acme/widget --remove-label {READY}"
        , RUNNING = running(), AWAITING = awaiting(), READY = ready(), SHIPPED = shipped())
    );
    has(
        &r.out,
        &format!("tidy #30: added {SHIPPED}", SHIPPED = shipped()),
    );
    let ship = shipped();
    assert_eq!(
        count_with(&w.gh(), &[GH_ISSUE_EDIT, "--add-label", ship.as_str()]),
        1
    );
    assert_eq!(count_lines(&r.out, "was not added"), 2);
    assert_eq!(closers_asked(&st), 1, "one read of the closers");
}

#[test]
fn the_label_is_still_given_when_the_search_forgot_to_list_it_so_a_race_adds_it_once() {
    let (w, st) = poll_host("race");
    merged(&st, 33);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(33, Some("CLOSED"), &[awaiting()])]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 33 --repo acme/widget --remove-label {AWAITING} --add-label {SHIPPED}",
            AWAITING = awaiting(),
            SHIPPED = shipped()
        )
    );
    has(
        &r.out,
        &format!("tidy #33: added {SHIPPED}", SHIPPED = shipped()),
    );
}

#[test]
fn a_closer_read_that_fails_still_takes_the_state_labels_off_and_says_the_read_failed() {
    // Neither issue is on the site: the read fails whole, and a read that
    // never answered still takes the state labels off, with one line for
    // the poll and none per issue.
    let (w, st) = poll_host("read-fails");
    w.fx(
        "fx/closed.json",
        &closed_answer(&[
            closed_row(40, Some("CLOSED"), &[question()]),
            closed_row(41, Some("CLOSED"), &[plan()]),
        ]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 40 --repo acme/widget --remove-label {QUESTION}\n{GH_ISSUE_EDIT} 41 --repo acme/widget --remove-label {PLAN}"
        , QUESTION = question(), PLAN = plan())
    );
    has(
        &r.out,
        &format!("tidy #40: removed {QUESTION}", QUESTION = question()),
    );
    // One line for the poll, not one per issue: a read that never answered
    // is not an answer that no closer was merged.
    has(&r.out, &read_failed_line(2));
    lacks(&r.out, &no_closer());
    lacks(&r.out, &format!("added {SHIPPED}", SHIPPED = shipped()));
    assert_eq!(count_lines(&w.gh(), "add-label"), 0);
    assert_eq!(closers_asked(&st), 1, "one read of the closers");
}

#[test]
fn a_read_that_answers_and_names_the_issue_with_no_merged_closer_is_logged_per_issue() {
    let (w, st) = poll_host("no-closer");
    by_hand(&st, 48);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(48, Some("CLOSED"), &[question()])]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 48 --repo acme/widget --remove-label {QUESTION}",
            QUESTION = question()
        )
    );
    has(&r.out, &no_closer());
    lacks(&r.out, "the read of what closed these issues failed");
}

#[test]
fn a_label_that_is_not_a_state_label_is_neither_taken_off_nor_written_to_the_log() {
    // The names come from the search's answer. One that is not a state
    // label is not passed to the edit, and a name carrying a newline of its
    // own cannot put a second line in the log.
    let (w, st) = poll_host("forged-name");
    merged(&st, 55);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(
            55,
            Some("CLOSED"),
            &[running(), "fake\nWARN: tidy #999: forged line".to_string()],
        )]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    let e = edits(&w);
    assert_eq!(
        e,
        format!(
            "{GH_ISSUE_EDIT} 55 --repo acme/widget --remove-label {RUNNING} --add-label {SHIPPED}",
            RUNNING = running(),
            SHIPPED = shipped()
        )
    );
    lacks(&e, "fake");
    assert_eq!(count_lines(&r.out, "tidy #55"), 2);
    lacks(&r.out, "forged line");
}

#[test]
fn the_candidates_past_the_page_of_the_read_are_left_to_a_later_poll() {
    // More candidates than the page of the shared read, twice over: the
    // read is asked about the page of the console's query of them and no
    // more - the issues past it are off the site, and a read that named
    // one would have failed whole and left every issue without its label -
    // and the rest keep their state labels for the polls that follow.
    let (w, st) = poll_host("past-page");
    let page = page_count(&w);
    let last = page + page + 100;
    let mut rows = Vec::new();
    for n in 100..=last {
        if n < 100 + page {
            merged(&st, n);
        }
        rows.push(closed_row(n, Some("CLOSED"), &[running()]));
    }
    w.fx("fx/closed.json", &closed_answer(&rows));
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(closers_asked(&st), 1, "one read of the closers");
    let ship = shipped();
    assert_eq!(
        count_with(&w.gh(), &[GH_ISSUE_EDIT, "--add-label", ship.as_str()]),
        page as usize
    );
    // The candidates past the page were not named and earn nothing, but
    // their state labels still come off.
    assert_eq!(edits(&w).lines().count(), (last - 100 + 1) as usize);
}

#[test]
fn an_edit_that_fails_is_logged_and_the_next_issue_is_still_tidied() {
    let (w, st) = poll_host("edit-fails");
    merged(&st, 20);
    merged(&st, 21);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[
            closed_row(20, Some("CLOSED"), &[question()]),
            closed_row(21, Some("CLOSED"), &[ready()]),
        ]),
    );
    w.fx("fx/edit-fails-on", "20");
    let r = tidy(&w, "");
    rc(&r, 1);
    has(
        &r.out,
        &format!(
            "WARN: tidy #20: could not remove {QUESTION}",
            QUESTION = question()
        ),
    );
    has(
        &r.out,
        &format!("tidy #21: removed {READY}", READY = ready()),
    );
    assert_eq!(edits(&w).lines().count(), 2);
}
