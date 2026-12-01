//! `console tidy run`: the settings and the words it refuses before its first
//! call, and its help, on a host where a call to GitHub fails the case; and
//! the cases ported from test/tidy_test.sh (T15), where it reaches GitHub
//! through the shared stub: which labels come off a closed issue, which never
//! do, what an open issue keeps, tehas:shipped on the issue a merged pull
//! request closed, the one search and the one closer read and their timeouts
//! and the dry run, through the console's wiring of the tickets port. The
//! stub answers the search from `closed.json` and the closer read from one
//! `closer-<number>.json` per issue, and marker files make a call fail or
//! hang. The rule of the closers' read is tested on the ports' fake
//! (console/ops/src/tidy.rs).

mod common;

use common::*;
use serde_json::json;
use std::fs;
use std::time::{Duration, Instant};
use tehas_core::testing::install_gh_shim;

/// The label of one of the poll's marks, as host/labels.tsv, the table's
/// one owner, names it, read by the harness: this file spells no label the
/// table has.
fn word(mark: &str) -> &'static str {
    label_of(mark).leak()
}

fn running() -> &'static str {
    word("State::Running")
}
fn awaiting() -> &'static str {
    word("State::AwaitingMerge")
}
fn question() -> &'static str {
    word("State::Question")
}
fn planning() -> &'static str {
    word("State::Planning")
}
fn refreshing() -> &'static str {
    word("State::Refreshing")
}
fn blocked() -> &'static str {
    word("Act::Block")
}
fn ready() -> &'static str {
    word("Act::Approve")
}
fn plan() -> &'static str {
    word("Act::Plan")
}
fn refine() -> &'static str {
    word("Act::Refine")
}
fn shipped() -> &'static str {
    word("State::Shipped")
}
fn pause() -> &'static str {
    word("Act::Pause")
}
fn replaced() -> &'static str {
    word("State::Replaced")
}
fn refined() -> &'static str {
    word("State::Refined")
}
fn keep() -> &'static str {
    word("State::NeedsPerson")
}
fn epic() -> &'static str {
    word("Mark::Epic")
}

/// The labels a closed issue can still carry that no table names: tehas:urgent
/// and tehas:next went with the priority field and tehas:prototype with T16,
/// so a repository can hold them from 1.x and the cases pin that the poll
/// never moves one. They are spelled here, the only place that names them as
/// the poll's own words are named by host/labels.tsv.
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
    assert_eq!(r.rc, want, "exit {} and not {want}:\n{}", r.rc, r.out);
}

#[test]
fn without_the_repository_nothing_is_called_exit_78() {
    let w = host("no-repo");
    w.instance(&["TEHAS_GITHUB_APP_ID=1", "TEHAS_CONTROL_ISSUE=1"]);
    let r = tidy(&w, "");
    rc(&r, 78);
    has(&r.out, "TEHAS_REPO is not set");
}

#[test]
fn without_the_control_issue_nothing_is_called_exit_78() {
    let w = host("no-control");
    w.instance(&["TEHAS_GITHUB_APP_ID=1", "TEHAS_REPO=acme/widget"]);
    let r = tidy(&w, "");
    rc(&r, 78);
    has(&r.out, "TEHAS_CONTROL_ISSUE is not set");
}

#[test]
fn a_tehas_tidy_wait_that_is_no_number_of_seconds_stops_it_before_the_first_call_exit_78() {
    for bad in ["0", "007", "soon", "100000"] {
        let w = host(&format!("wait-{bad}"));
        w.set_env(&[&format!("TEHAS_TIDY_WAIT={bad}")]);
        let r = tidy(&w, "");
        rc(&r, 78);
        has(
            &r.out,
            &format!("TEHAS_TIDY_WAIT is not a number of seconds: {bad}"),
        );
    }
}

#[test]
fn an_unknown_argument_is_refused_before_the_settings_are_read_exit_64() {
    let w = host("unknown");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    let r = tidy(&w, "--dryrun");
    rc(&r, 64);
    has(&r.out, "tehas tidy: unknown argument: --dryrun");
    rc(&tidy(&w, "--dry-run --help"), 64);
}

#[test]
fn help_prints_the_usage_and_calls_nothing() {
    let w = host("help");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    let r = tidy(&w, "--help");
    rc(&r, 0);
    has(&r.out, "Usage:");
}

#[test]
fn a_home_whose_shim_cannot_be_run_is_a_stop_that_names_it_exit_78() {
    // The settings pass and the run's gh is the home's shim: with no shim
    // to run the tidy stops naming its path, which tells it from a missing
    // setting (#3694, hard rule 2). The host here never installs one.
    let w = host("no-shim");
    w.instance(&[
        "TEHAS_GITHUB_APP_ID=1",
        "TEHAS_CONTROL_ISSUE=1",
        "TEHAS_REPO=acme/widget",
    ]);
    let r = tidy(&w, "");
    rc(&r, 78);
    has(&r.out, "cannot be run");
    has(&r.out, &w.home.join("shim/gh").display().to_string());
}

/// The answers of the stub for a tidy poll: the search from `closed.json`,
/// the edits that answer only for the issue `edit-fails-on` names, and the
/// closer read built from the issues the query names, one `closer-<n>.json`
/// each. A named issue with no file closes the call: the stub answers
/// nothing about an issue the caller named, and a caller that reads no
/// answer adds no label, so a case would pass for the wrong reason. A marker
/// file makes a call fail or hang; a hang that runs to its end leaves its
/// own marker, so a case reads that the wait cut it.
fn tidy_gh() -> String {
    format!(
        r#"case "$*" in
  "{list} "*)
    [ ! -e "$T/fx/search-fails" ] || exit 1
    [ ! -e "$T/fx/search-hangs" ] || {{ sleep 20; : >"$T/{SEARCH_ENDED}"; exit 1; }}
    cat "$T/fx/closed.json" ;;
  "{edit} "*)
    [ "$3" != "$(cat "$T/fx/edit-fails-on" 2>/dev/null)" ] || exit 1 ;;
  "{GH_API_GRAPHQL} "*)
    [ ! -e "$T/{FX_CLOSER_FAILS}" ] || exit 1
    [ ! -e "$T/{FX_CLOSER_HANGS}" ] || {{ sleep 20; : >"$T/{READ_ENDED}"; exit 1; }}
    query=""
    for a in "$@"; do case $a in query=*) query=${{a#query=}} ;; esac; done
    nodes=""
    for n in $(printf "%s" "$query" | grep -o "issue(number: [0-9]*)" | tr -dc "0-9\n"); do
      if [ ! -e "$T/fx/closer-$n.json" ]; then
        echo "no closer file for issue $n" >&2
        exit 1
      fi
      nodes=$nodes,\"i$n\":$(cat "$T/fx/closer-$n.json")
    done
    echo "{{\"data\":{{\"repository\":{{\"databaseId\":7001$nodes}}}}}}" ;;
esac"#,
        list = GH_ISSUE_LIST,
        edit = GH_ISSUE_EDIT,
    )
}

/// The markers a hanging search and a hanging closer read leave when their
/// 20 s sleep ends: a call the wait cut never leaves one.
const SEARCH_ENDED: &str = "fx/search-hang-ended";
const READ_ENDED: &str = "fx/closer-hang-ended";

/// The tidy wait of the hang cases, and their ceiling: each cut costs the
/// wait and the 1 s grace, well under the stubs' 20 s hang, and a normal
/// call on a loaded runner fits in the wait.
const HANG_WAIT: &str = "TEHAS_TIDY_WAIT=3";
const HANG_CEILING: Duration = Duration::from_secs(12);

/// A host with the minimal instance and the home's shim, the poll's own
/// store, and gh answering as `tidy_gh` does.
fn poll_host(name: &str) -> World {
    let w = World::new(&format!("tidy-{name}"));
    fs::remove_dir_all(w.at().state_dir()).ok();
    install_gh_shim(&w.home).unwrap();
    w.gh_stub(&tidy_gh());
    w.minimal(&[]);
    w
}

/// One closed issue of the search's answer. `state` is absent for the row
/// that names none.
fn closed_row(n: u64, state: Option<&str>, labels: &[&str]) -> String {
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

fn pull(n: u64, merged: bool) -> String {
    closer_pull(10000 + n, merged)
}

fn merged(w: &World, n: u64) {
    w.fx(
        &format!("fx/closer-{n}.json"),
        &closer_node(n, &pull(n, true)),
    );
}

fn unmerged(w: &World, n: u64) {
    w.fx(
        &format!("fx/closer-{n}.json"),
        &closer_node(n, &pull(n, false)),
    );
}

fn by_hand(w: &World, n: u64) {
    w.fx(&format!("fx/closer-{n}.json"), &closer_node(n, "null"));
}

/// The line of a read that answered and named no merged closer.
fn no_closer() -> String {
    "no merged pull request was read as the closer".to_string()
}

/// The reason after `failed` is the port's; the cases pin the rest.
fn read_failed_line(n: u64) -> String {
    format!(
        "WARN: tidy: the read of what closed these issues failed: the site failed; it may have been sent, {SHIPPED} was not added for {n} issues"
    , SHIPPED = shipped())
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

fn reads(w: &World) -> String {
    calls_begin(w, GH_API_GRAPHQL)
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
/// cannot ask for a number the query the same console prints would not
/// answer for.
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
    let w = poll_host("keep");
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
    lacks(&r.out, keep());
    assert_eq!(count_with(&w.gh(), &[GH_ISSUE_EDIT, "--add-label"]), 0);
    lacks(&r.out, &format!("added {SHIPPED}", SHIPPED = shipped()));
    lacks(&r.out, "was not added");
}

#[test]
fn every_state_label_comes_off_one_closed_issue_in_one_edit() {
    let w = poll_host("all-labels");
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
                URGENT,
                NEXT,
                PROTOTYPE,
                epic(),
                BUG,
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
    for l in [URGENT, NEXT, PROTOTYPE, epic(), BUG] {
        lacks(&format!(" {e} "), &format!(" --remove-label {l} "));
    }
    has(
        &r.out,
        &format!("tidy #5: removed {RUNNING} {AWAITING} {QUESTION} {PLANNING} {REFRESHING} {BLOCKED} {READY} {PLAN} {REFINE}", RUNNING = running(), AWAITING = awaiting(), QUESTION = question(), PLANNING = planning(), REFRESHING = refreshing(), BLOCKED = blocked(), READY = ready(), PLAN = plan(), REFINE = refine()),
    );
}

#[test]
fn the_search_names_only_the_state_labels_never_shipped_or_a_persons_labels() {
    let w = poll_host("search-words");
    w.fx("fx/closed.json", "[]");
    let r = tidy(&w, "");
    rc(&r, 0);
    let s = search(&w);
    has(
        &s,
        &format!(
            r#"--search label:"{RUNNING}","{AWAITING}","{QUESTION}","{PLANNING}","{REFRESHING}","{BLOCKED}","{READY}","{PLAN}","{REFINE}""#,
            RUNNING = running(),
            AWAITING = awaiting(),
            QUESTION = question(),
            PLANNING = planning(),
            REFRESHING = refreshing(),
            BLOCKED = blocked(),
            READY = ready(),
            PLAN = plan(),
            REFINE = refine()
        ),
    );
    for l in [
        shipped(),
        keep(),
        URGENT,
        NEXT,
        PROTOTYPE,
        epic(),
        pause(),
        replaced(),
        refined(),
    ] {
        lacks(&s, &format!("\"{l}\""));
    }
}

#[test]
fn an_answer_that_is_no_list_of_issues_is_the_failed_search_exit_1() {
    // An answer of GitHub that is no list - no JSON, an object, a bare
    // number - is the failed search, and not the empty list of a poll with
    // nothing to tidy.
    let w = poll_host("no-list");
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
    // any other and is not named to the read.
    let w = poll_host("plan");
    by_hand(&w, 7);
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
    let reads = reads(&w);
    assert_eq!(reads.lines().count(), 1, "{reads}");
    has(&reads, "i7: issue(number: 7)");
    lacks(&reads, "issue(number: 8)");
}

#[test]
fn one_search_a_poll_for_the_closed_issues_of_the_repository() {
    // The search is the one call of a poll that found nothing to tidy, and
    // no poll that found nothing makes a call about a closer.
    let w = poll_host("one-search");
    w.fx("fx/closed.json", "[]");
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(count_lines(&w.gh(), GH_ISSUE_LIST), 1);
    has(&search(&w), "--repo acme/widget --state closed");
    assert_eq!(reads(&w), "");
    assert_eq!(r.out, "");
}

#[test]
fn an_issue_that_already_carries_shipped_gets_no_second_add_and_no_read() {
    let w = poll_host("had-shipped");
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
    assert_eq!(reads(&w), "");
    lacks(&r.out, &format!("added {SHIPPED}", SHIPPED = shipped()));
    lacks(&r.out, "was not added");
}

#[test]
fn of_two_closed_issues_only_the_one_without_the_label_is_read_and_labelled() {
    let w = poll_host("two-issues");
    merged(&w, 45);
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
    let reads = reads(&w);
    assert_eq!(reads.lines().count(), 1, "{reads}");
    has(&reads, "i45: issue(number: 45)");
    lacks(&reads, "issue(number: 46)");
    assert_eq!(count_lines(&r.out, "was not added"), 0);
}

#[test]
fn an_open_issue_is_never_touched_whatever_the_answer_says() {
    let w = poll_host("open");
    merged(&w, 8);
    merged(&w, 9);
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
    assert_eq!(reads(&w), "");
    assert_eq!(r.out, "");
}

#[test]
fn a_closed_issue_with_no_state_label_is_not_edited() {
    let w = poll_host("no-state-label");
    merged(&w, 10);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(10, Some("CLOSED"), &[shipped(), keep()])]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(edits(&w), "");
    assert_eq!(reads(&w), "");
}

#[test]
fn a_closed_issue_whose_cycle_still_holds_its_lock_waits_for_the_cycle() {
    let w = poll_host("cycle-lock");
    merged(&w, 11);
    merged(&w, 12);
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
    // The issue that waits for its cycle is not asked about at all.
    let reads = reads(&w);
    assert_eq!(reads.lines().count(), 1, "{reads}");
    has(&reads, "-F owner=acme -F name=widget -f query=");
    has(&reads, "i12: issue(number: 12)");
    lacks(&reads, "issue(number: 11)");
    has(&reads, "first: 100");
}

#[test]
fn the_labels_come_off_an_issue_when_the_closer_was_merged() {
    let w = poll_host("closer-merged");
    merged(&w, 13);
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
    has(
        &reads(&w),
        r#"repository(owner: $owner, name: $name) { databaseId i13: issue(number: 13)"#,
    );
}

#[test]
fn a_dry_run_removes_nothing_and_says_what_it_would_remove() {
    let w = poll_host("dry-run");
    merged(&w, 194);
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
    let w = poll_host("dry-no-closer");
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
    let w = poll_host("search-fails");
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
    // itself: the search of GitHub answered, so the line is the console's
    // and not the stub's.
    let w = poll_host("not-json");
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
    let w = poll_host("search-hangs");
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
    let w = poll_host("three-issues");
    merged(&w, 30);
    unmerged(&w, 31);
    by_hand(&w, 32);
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
    assert_eq!(
        count_with(&w.gh(), &[GH_ISSUE_EDIT, "--add-label", shipped()]),
        1
    );
    assert_eq!(count_lines(&r.out, "was not added"), 2);
}

#[test]
fn the_label_is_still_given_when_the_search_forgot_to_list_it_so_a_race_adds_it_once() {
    let w = poll_host("race");
    merged(&w, 33);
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
    let w = poll_host("read-fails");
    w.fx(FX_CLOSER_FAILS, "");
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
}

#[test]
fn a_closer_read_that_hangs_is_cut_off_the_labels_still_come_off_and_the_poll_goes_on() {
    let w = poll_host("read-hangs");
    w.fx(FX_CLOSER_HANGS, "");
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(42, Some("CLOSED"), &[question()])]),
    );
    w.set_env(&[HANG_WAIT]);
    let start = Instant::now();
    let r = tidy(&w, "");
    rc(&r, 0);
    // One issue, one read cut at the wait: the ceiling is under the hang,
    // and the marker the hang leaves at its end is not there.
    assert!(
        start.elapsed() < HANG_CEILING,
        "the wait did not cut the read off"
    );
    assert!(!w.t().join(READ_ENDED).exists(), "the read ran to its end");
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 42 --repo acme/widget --remove-label {QUESTION}",
            QUESTION = question()
        )
    );
    has(
        &r.out,
        &format!("tidy #42: removed {QUESTION}", QUESTION = question()),
    );
    has(
        &r.out,
        "the read of what closed these issues failed: timed out",
    );
    assert_eq!(reads(&w).lines().count(), 2);
    lacks(&r.out, &no_closer());
}

#[test]
fn a_read_that_answers_and_names_the_issue_with_no_merged_closer_is_logged_per_issue() {
    let w = poll_host("no-closer");
    by_hand(&w, 48);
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
    // The names come from GitHub. One that is not a state label is not
    // passed to the edit, and a name carrying a newline of its own cannot
    // put a second line in the log.
    let w = poll_host("forged-name");
    merged(&w, 55);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[closed_row(
            55,
            Some("CLOSED"),
            &[running(), "fake\nWARN: tidy #999: forged line"],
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
fn the_control_issue_is_tidied_like_any_other_and_the_label_never_goes_on_it() {
    // The host's status leaves the number the control issue names out of
    // every list and every count: it holds the pause switch and is not
    // work. tidy writes the label too, so it follows the same rule,
    // whatever the closer read answers.
    let w = poll_host("control-issue");
    merged(&w, 1);
    merged(&w, 23);
    w.fx(
        "fx/closed.json",
        &closed_answer(&[
            closed_row(1, Some("CLOSED"), &[running()]),
            closed_row(23, Some("CLOSED"), &[running()]),
        ]),
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        edits(&w),
        format!(
            "{GH_ISSUE_EDIT} 23 --repo acme/widget --remove-label {RUNNING} --add-label {SHIPPED}",
            RUNNING = running(),
            SHIPPED = shipped()
        )
    );
    lacks(&r.out, "#1:");
    let reads = reads(&w);
    assert_eq!(reads.lines().count(), 1, "{reads}");
    lacks(&reads, "issue(number: 1)");
    has(&reads, "i23: issue(number: 23)");
}

#[test]
fn the_candidates_past_the_page_of_the_read_are_left_to_a_later_poll() {
    // More candidates than the page of the shared read, twice over: the
    // read is asked about the page of the console's query of them and no
    // more, and the rest keep their state labels for the polls that follow.
    let w = poll_host("past-page");
    let page = page_count(&w);
    let last = page + page + 100;
    let mut rows = Vec::new();
    for n in 100..=last {
        merged(&w, n);
        rows.push(closed_row(n, Some("CLOSED"), &[running()]));
    }
    w.fx("fx/closed.json", &closed_answer(&rows));
    let r = tidy(&w, "");
    rc(&r, 0);
    // The read is asked in questions of fifty, the ceiling the adapter
    // keeps so one question is an argument the stub can be told.
    let reads = reads(&w);
    assert_eq!(reads.lines().count(), 2, "{reads}");
    assert_eq!(
        count_with(&w.gh(), &[GH_ISSUE_EDIT, "--add-label", shipped()]),
        page as usize
    );
    has(&reads, "i100: issue(number: 100)");
    // The candidates past the page were not named: a list past the ceiling
    // of a read is bounded, so a longer one is left to later polls rather
    // than asked.
    lacks(&reads, &format!("issue(number: {last})"));
    assert_eq!(edits(&w).lines().count(), (last - 100 + 1) as usize);
}

#[test]
fn an_edit_that_fails_is_logged_and_the_next_issue_is_still_tidied() {
    let w = poll_host("edit-fails");
    merged(&w, 20);
    merged(&w, 21);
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
