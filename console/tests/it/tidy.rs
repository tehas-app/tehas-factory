//! `console tidy run`: the settings and the words it refuses before its first
//! call, and its help; and the cases ported from test/tidy_test.sh (T15).
//! Since the built-in code host left the workspace the poll asks the
//! operator's site for the words of the marks and reads and writes through
//! the tickets port: the laws arm the site with the ports' fake (the shape
//! of the landed console batches, `serve` and `serve_with`), and the words
//! the poll searches, removes and adds are the site's own words for the
//! typed marks, read off the fake. The closed search is a read the world
//! answers from its tickets, the label changes are the writes the world
//! took, one label per call, and a read or an edit that fails is a fault
//! the wrapper answers in place of the site. Nothing of the poll runs gh
//! any more: the served host stands where the stub gh of the PATH used to
//! be, no gh file stands on this host, and a run that reached for one
//! would be recorded denied. The closer of an issue is seeded as a typed
//! ticket on the fake's world, and what the read was asked is the fake's
//! record. Two laws left with the stub arms that watched them, in the
//! words of tehas-app/tehas-factory#5220: the search cut off at the tidy
//! wait (named below, at the retired comment), and the answer of the
//! search that is no list or no JSON, which the site and its adapter
//! refuse as an outcome no seed can make - what the served site answers
//! instead is the Malformed read the folded case arms. The rule of the
//! closers' read is tested on the ports' fake (console/ops/src/tidy.rs).

use crate::common;

use common::*;
use std::fs;
use std::num::NonZeroU64;
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World as FakeWorld};
use tehas_ports::{
    Act, ChangeNo, CloseReason, Closer, Item, Mark, MarkName, Site as _, State, TicketKey, Write,
};

/// The label of one of the poll's marks, as the site spells it: the ports'
/// fake's word for a typed mark, read off the fake. The poll asks the served
/// site for these words and keeps no table of its own; this file spells no
/// word either, save the person's labels the table has never named.
fn word(mark: Mark) -> String {
    tehas_ports::fake::FakeSite::new(&FakeWorld::new()).mark_name(&mark)
}

/// The marks a closed issue loses, in the order the poll's table keeps
/// them (console/ops/src/tidy.rs, `STATES`).
fn states() -> [Mark; 8] {
    [
        Mark::State(State::Running),
        Mark::State(State::AwaitingMerge),
        Mark::State(State::Question),
        Mark::State(State::Planning),
        Mark::State(State::Refreshing),
        Mark::Act(Act::Block),
        Mark::Act(Act::Approve),
        Mark::Act(Act::Plan),
    ]
}

fn awaiting() -> String {
    word(Mark::State(State::AwaitingMerge))
}
fn question() -> String {
    word(Mark::State(State::Question))
}
fn ready() -> String {
    word(Mark::Act(Act::Approve))
}
fn shipped() -> String {
    word(Mark::State(State::Shipped))
}
fn keep() -> String {
    word(Mark::State(State::NeedsPerson))
}

fn shipped_mark() -> Mark {
    Mark::State(State::Shipped)
}
fn keep_mark() -> Mark {
    Mark::State(State::NeedsPerson)
}

/// A person's own label as the site holds it: a project mark named by word.
/// These are the only words this file spells; the poll's marks are the site's.
fn person(name: &str) -> Mark {
    Mark::Project(MarkName::new(name).expect("a mark name"))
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

/// The home of an early-stop case: the instance is given by the case, and
/// no gh stands on the host at all.
fn host(name: &str) -> World {
    let w = World::new(&format!("tidy-{name}"));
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
    w.instance(&["TEHAS_ADAPTER_APP_ID=1"]);
    // The words of the marks come from the served site before any setting
    // is read: the site stands, the repository is missing, and nothing is
    // asked of it.
    let _st = w.serve(FakeWorld::new());
    let r = tidy(&w, "");
    rc(&r, 78);
    has(&r.out, "TEHAS_REPO is not set");
    assert_eq!(_st.asked().len(), 0, "the site was asked");
}

#[test]
fn an_unknown_argument_is_refused_before_the_settings_are_read_exit_64() {
    let w = host("unknown");
    w.instance(&["TEHAS_ADAPTER_APP_ID=1"]);
    let _st = w.serve(FakeWorld::new());
    let r = tidy(&w, "--dryrun");
    rc(&r, 64);
    has(&r.out, "tehas tidy: unknown argument: --dryrun");
    rc(&tidy(&w, "--dry-run --help"), 64);
}

#[test]
fn help_prints_the_usage_and_calls_nothing() {
    let w = host("help");
    w.instance(&["TEHAS_ADAPTER_APP_ID=1"]);
    // The usage names the label of a merge as the site spells it: the words
    // are asked, and no read of any port follows.
    let _st = w.serve(FakeWorld::new());
    let r = tidy(&w, "--help");
    rc(&r, 0);
    has(&r.out, "Usage:");
    has(&r.out, &shipped());
    assert_eq!(_st.asked().len(), 0, "the site was asked");
}

#[test]
fn a_home_with_no_site_to_answer_is_a_stop_that_names_the_road_it_lacks_exit_78() {
    // The settings pass and no site stands to answer the words, the reads
    // or the writes: the run stops naming what it lacks, which tells it
    // from a missing setting (hard rule 2). This is the stop the poll used
    // to make naming a shim it could not run (#3694): the poll runs no gh
    // of its own now, so the road it lacks is the site, and the words say
    // so before any read is asked.
    let w = host("no-site");
    w.instance(&["TEHAS_ADAPTER_APP_ID=1", "TEHAS_REPO=acme/widget"]);
    let r = tidy(&w, "");
    rc(&r, 78);
    has(&r.out, "no site");
}

/// A host with the minimal instance and the poll's store (a running host
/// holds the fresh database the console reads the id on record from), and
/// the operator's site served by the ports' fake, wrapped by `arm`: the
/// words of the marks, the closed search, the closers' read and every
/// label change are the site's. No gh stands on this host: a run that
/// reached for one would be recorded denied.
fn poll_host_arm(
    name: &str,
    arm: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>,
) -> (World, Stand) {
    let w = World::new(&format!("tidy-{name}"));
    w.minimal(&[]);
    let st = w.serve_with(served_world(), arm);
    w.store_db();
    (w, st)
}

fn poll_host(name: &str) -> (World, Stand) {
    poll_host_arm(name, |f| f)
}

/// Issue `n` on the site, closed and carrying `marks`: `closer` says what
/// closed it - `Some(true)` a merged change of this project, `Some(false)`
/// an unmerged one, `None` a person by hand. The read of the poll and the
/// closers' question are one site: an issue the search names is an issue
/// the closers' read answers for.
fn closed_issue(st: &Stand, n: u64, closer: Option<bool>, marks: &[Mark]) {
    let no = ChangeNo::new(10_000 + n).expect("a change number");
    st.world.clone().ticket(n, |t| {
        let mut t = match closer {
            Some(m) => t.closed_by(CloseReason::Done, Closer::Change { no, merged: m }),
            None => t.closed(CloseReason::Done),
        };
        for m in marks {
            t = t.mark(m.clone());
        }
        t
    });
}

fn merged(st: &Stand, n: u64, marks: &[Mark]) {
    closed_issue(st, n, Some(true), marks);
}

fn unmerged(st: &Stand, n: u64, marks: &[Mark]) {
    closed_issue(st, n, Some(false), marks);
}

fn by_hand(st: &Stand, n: u64, marks: &[Mark]) {
    closed_issue(st, n, None, marks);
}

/// Issue `n` on the site, open and carrying `marks`.
fn open_issue(st: &Stand, n: u64, marks: &[Mark]) {
    st.world.clone().ticket(n, |t| {
        let mut t = t;
        for m in marks {
            t = t.mark(m.clone());
        }
        t
    });
}

/// The marks the poll took off issue `n`, in the order of the calls: the
/// writes the world applied. The port has no batch form, so one mark is
/// one call.
fn taken_off(st: &Stand, n: u64) -> Vec<Mark> {
    st.writes_on(n)
        .into_iter()
        .filter_map(|w| match w {
            Write::Unmark { mark, .. } => Some(mark),
            _ => None,
        })
        .collect()
}

/// Whether the world took a label of a merge for issue `n`.
fn got_shipped(st: &Stand, n: u64) -> bool {
    st.writes_on(n)
        .into_iter()
        .any(|w| matches!(w, Write::Mark { .. }))
}

fn key(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).expect("a ticket number"))
}

/// The line of a search the site refused, the port's own reason after it.
fn search_failed(fault: Fault) -> String {
    format!(
        "WARN: tidy: the search for closed issues with state labels failed: {}",
        fault.outcome().line()
    )
}

/// The one line of a closers' read that failed whole: the port's reason,
/// and how many issues earned no label on a guess.
fn read_failed(asked: usize, fault: Fault) -> String {
    format!(
        "WARN: tidy: the read of what closed these issues failed: {}, {SHIPPED} was not added for {asked} issues",
        fault.outcome().line(),
        SHIPPED = shipped()
    )
}

/// The reason after `failed` is the port's: this is the line for a read
/// that answered and named no merged closer.
fn no_closer() -> String {
    "no merged pull request was read as the closer".to_string()
}

/// The host's record of failed calls, as the run left it.
fn failures(w: &World) -> String {
    fs::read_to_string(w.at().state(tehas_core::home::State::AdapterFailures))
        .unwrap_or_else(|_| panic!("the run left no record of failed calls"))
}

fn count_lines(hay: &str, needle: &str) -> usize {
    hay.lines().filter(|l| l.contains(needle)).count()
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

/// The tidy of the dispatcher's poll, the install's `console tidy run` as
/// the dispatcher starts it, with the dispatcher's mark in its
/// environment: its words, its reads and its writes share one host link,
/// on the dispatcher's socket, so the run takes no place the host keeps
/// for a person's console command, nor a shared one.
#[test]
fn the_polls_tidy_holds_one_link_on_the_dispatchers_socket() {
    use tehas_adapter_api::sockets::{Socket, CYCLE_MARK, DISPATCH_MARK};
    let (w, st) = poll_host("one-link");
    merged(&st, 41, &[Mark::State(State::AwaitingMerge)]);
    by_hand(&st, 42, &[Mark::State(State::Running)]);
    st.count_links();
    let copy = w.copied_install("cycle", w.console());
    let r = w.sh(&format!(
        r#". "$T_ROOT/lib/config.sh"; tehas_load || exit 78; unset {CYCLE_MARK}; export {DISPATCH_MARK}={}; exec {}/libexec/console tidy run"#,
        Socket::Dispatch.name(),
        copy.display()
    ));
    rc(&r, 0);
    assert_eq!(taken_off(&st, 41), [Mark::State(State::AwaitingMerge)]);
    assert!(got_shipped(&st, 41), "{}", r.out);
    assert_eq!(taken_off(&st, 42), [Mark::State(State::Running)]);
    assert_eq!(
        st.links_opened(Socket::Console.name()),
        0,
        "the poll's tidy rode the console's socket"
    );
    assert!(
        st.links_opened(Socket::Dispatch.name()) > 0,
        "the poll's tidy never reached the dispatcher's socket"
    );
    assert_eq!(
        st.links_most(),
        1,
        "the poll's tidy held {} host links at once",
        st.links_most()
    );
}

#[test]
fn a_closed_issue_loses_awaiting_merge_and_keeps_needs_human_attention_and_shipped() {
    let (w, st) = poll_host("keep");
    by_hand(
        &st,
        194,
        &[
            Mark::State(State::AwaitingMerge),
            keep_mark(),
            shipped_mark(),
        ],
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 194), [Mark::State(State::AwaitingMerge)]);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Mark)), 0);
    has(
        &r.out,
        &format!("tidy #194: removed {AWAITING}", AWAITING = awaiting()),
    );
    lacks(&r.out, &keep());
    lacks(&r.out, &format!("added {SHIPPED}", SHIPPED = shipped()));
    lacks(&r.out, "was not added");
    // The issue carries the label of a merge already: the read is not asked.
    assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 0);
}

/// `tehas:refine`, `tehas:refined` and `tehas:replaced` stay on a closed issue
/// that loses its state.
#[test]
fn a_closed_issue_keeps_the_labels_of_a_refine() {
    let (w, st) = poll_host("refine-labels");
    let kept = [
        Mark::Act(Act::Refine),
        Mark::State(State::Refined),
        Mark::State(State::Replaced),
    ];
    let running = Mark::State(State::Running);
    let on: Vec<Mark> = kept.iter().chain([&running]).cloned().collect();
    by_hand(&st, 7, &on);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 7), [running]);
    for mark in kept {
        lacks(&r.out, &format!("removed {}", word(mark)));
    }
}

#[test]
fn every_state_label_comes_off_one_closed_issue_one_write_per_label() {
    // The port has no batch form: eight marks are eight calls, in the order
    // of the poll's table, and a label of the person's own reaches neither
    // the calls nor the log.
    let (w, st) = poll_host("all-labels");
    let mut marks: Vec<Mark> = states().to_vec();
    marks.extend([
        person(URGENT),
        person(NEXT),
        person(PROTOTYPE),
        Mark::Epic,
        person(BUG),
    ]);
    by_hand(&st, 5, &marks);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 5), states());
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::Unmark)),
        8,
        "one call per label"
    );
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Mark)), 0);
    let words: Vec<String> = states().iter().map(|m| word(m.clone())).collect();
    has(&r.out, &format!("tidy #5: removed {}", words.join(" ")));
    // What the site holds after the poll: the person's labels stand, no
    // state mark is left.
    let left = st.marks_of(5);
    for m in states() {
        assert!(!left.contains(&m), "state mark {m:?} stayed on #5");
    }
    for p in [
        person(URGENT),
        person(NEXT),
        person(PROTOTYPE),
        Mark::Epic,
        person(BUG),
    ] {
        assert!(left.contains(&p), "person mark {p:?} came off #5");
    }
}

#[test]
fn the_search_names_only_the_state_labels_never_shipped_or_a_persons_labels() {
    // The filter of the read is the site's question now, and the poll's
    // unit law pins it to the nine state marks (console/ops/src/tidy.rs,
    // the_search_is_the_states_and_never_the_label_of_a_merge). What the
    // served site lets this law pin is what a poll does with the answer:
    // an issue a search that named the label of a merge or a person's own
    // label would bring back stands closed on the site, and the poll
    // neither edits it, nor reads its closer, nor says one word of it.
    let (w, st) = poll_host("search-words");
    merged(&st, 20, &states());
    by_hand(&st, 21, &[keep_mark(), shipped_mark(), person(URGENT)]);
    open_issue(&st, 22, &[Mark::State(State::Running)]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 20), states());
    assert!(st.writes_on(21).is_empty(), "the poll wrote about #21");
    assert!(st.writes_on(22).is_empty(), "the poll wrote about #22");
    lacks(&r.out, "#21");
    lacks(&r.out, "#22");
    assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 1);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Mark)), 1);
}

#[test]
fn an_answer_of_the_search_that_does_not_read_is_the_failed_search_exit_1() {
    // What the served site answers for an answer of the search that holds
    // no list, or no JSON at all: bytes that hold no list are refused as
    // an outcome by the site and its adapter, so no seed makes them; the
    // fault that names an answer that does not read is the road they took,
    // and a poll reads it as the failed search, not as the empty list of
    // a poll with nothing to tidy.
    let (w, _st) = poll_host_arm("no-list", |f| {
        f.on(Op::Tickets(TicketsOp::Recent), Fault::Malformed)
    });
    let r = tidy(&w, "");
    rc(&r, 1);
    has(&r.out, &search_failed(Fault::Malformed));
    assert!(
        failures(&w).contains("could not be read"),
        "the unread answer is not on the record of failed calls"
    );
}

#[test]
fn the_plan_is_what_the_poll_edits_and_its_ask_names_who_is_read() {
    // An issue that already carries the label of a merge comes off the
    // edit plan's asks like any other and is not named to the read: the
    // read answered once, and 7 alone earned a question - 8, which carries
    // the label, says nothing per issue and earns nothing.
    let (w, st) = poll_host("plan");
    by_hand(&st, 7, &[Mark::State(State::Running)]);
    by_hand(&st, 8, &[Mark::State(State::Question), shipped_mark()]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 7), [Mark::State(State::Running)]);
    assert_eq!(taken_off(&st, 8), [Mark::State(State::Question)]);
    assert!(!got_shipped(&st, 7) && !got_shipped(&st, 8));
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)),
        1,
        "one read of the closers"
    );
    has(&r.out, &no_closer());
    assert_eq!(
        count_lines(&r.out, "no merged pull request"),
        1,
        "7 alone was named to the read"
    );
    lacks(&r.out, "the read of what closed these issues failed");
}

#[test]
fn one_search_a_poll_for_the_closed_issues_of_the_repository() {
    // The search is the one call of a poll that found nothing to tidy, and
    // no poll that found nothing makes a call about a closer. The world is
    // the project the poll's settings name, so the read answers: its empty
    // page is the whole of the run, and the silence the law pins is the
    // silence of a site that holds no closed issue with a state label.
    let (w, st) = poll_host("one-search");
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Recent)), 1, "one search");
    assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 0);
    assert_eq!(st.writes().len(), 0, "the poll wrote to the site");
    assert_eq!(r.out, "");
}

#[test]
fn an_issue_that_already_carries_shipped_gets_no_second_add_and_no_read() {
    let (w, st) = poll_host("had-shipped");
    by_hand(
        &st,
        44,
        &[Mark::State(State::AwaitingMerge), shipped_mark()],
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 44), [Mark::State(State::AwaitingMerge)]);
    assert!(!got_shipped(&st, 44));
    assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 0);
    lacks(&r.out, &format!("added {SHIPPED}", SHIPPED = shipped()));
    lacks(&r.out, "was not added");
}

#[test]
fn of_two_closed_issues_only_the_one_without_the_label_is_read_and_labelled() {
    // 46 carries the label already: the one read of the poll names 45
    // alone, and no label goes on an issue that stands with one.
    let (w, st) = poll_host("two-issues");
    merged(&st, 45, &[Mark::State(State::AwaitingMerge)]);
    by_hand(&st, 46, &[Mark::State(State::Running), shipped_mark()]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 45), [Mark::State(State::AwaitingMerge)]);
    assert_eq!(taken_off(&st, 46), [Mark::State(State::Running)]);
    assert!(got_shipped(&st, 45));
    assert!(!got_shipped(&st, 46));
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Mark)), 1, "one label given");
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)),
        1,
        "one read of the closers"
    );
    assert_eq!(count_lines(&r.out, "was not added"), 0);
}

#[test]
fn an_open_issue_is_never_touched_whatever_the_answer_says() {
    // Both issues stand on the site, open and carrying state marks: the
    // closed search leaves them out of its own accord, and the poll that
    // reads the site says nothing of them and writes nothing to them.
    let (w, st) = poll_host("open");
    open_issue(&st, 8, &[Mark::State(State::AwaitingMerge)]);
    open_issue(&st, 9, &[Mark::State(State::Question)]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(st.writes().len(), 0, "the poll wrote to the site");
    assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 0);
    assert_eq!(r.out, "");
}

#[test]
fn a_closed_issue_with_no_state_label_is_not_edited() {
    let (w, st) = poll_host("no-state-label");
    by_hand(&st, 10, &[shipped_mark(), keep_mark()]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(st.writes().len(), 0, "the poll wrote to the site");
    assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 0);
    assert_eq!(r.out, "");
}

#[test]
fn a_closed_issue_whose_cycle_still_holds_its_lock_waits_for_the_cycle() {
    // The issue that waits for its cycle earns nothing: no write names it
    // and no line says it, and its labels stay as they stand.
    let (w, st) = poll_host("cycle-lock");
    by_hand(&st, 11, &[Mark::State(State::Running)]);
    merged(&st, 12, &[Mark::State(State::Running)]);
    fs::create_dir_all(w.at().cycles_dir()).unwrap();
    let lock = fs::File::create(w.at().cycles_dir().join("11.lock")).unwrap();
    lock.lock().unwrap();
    let r = tidy(&w, "");
    rc(&r, 0);
    assert!(st.writes_on(11).is_empty(), "the poll wrote about #11");
    assert_eq!(taken_off(&st, 12), [Mark::State(State::Running)]);
    assert!(got_shipped(&st, 12));
    lacks(&r.out, "#11");
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)),
        1,
        "one read of the closers"
    );
    let left = st.marks_of(11);
    assert!(
        left.contains(&Mark::State(State::Running)),
        "#11 lost its label"
    );
}

#[test]
fn the_labels_come_off_an_issue_when_the_closer_was_merged() {
    let (w, st) = poll_host("closer-merged");
    merged(&st, 13, &[Mark::State(State::Running)]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 13), [Mark::State(State::Running)]);
    assert!(got_shipped(&st, 13));
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)),
        1,
        "one read of the closers"
    );
    has(
        &r.out,
        &format!("tidy #13: added {SHIPPED}", SHIPPED = shipped()),
    );
}

#[test]
fn a_dry_run_removes_nothing_and_says_what_it_would_remove() {
    let (w, st) = poll_host("dry-run");
    merged(
        &st,
        194,
        &[
            Mark::State(State::AwaitingMerge),
            Mark::State(State::Question),
        ],
    );
    let r = tidy(&w, "--dry-run");
    rc(&r, 0);
    assert_eq!(st.writes().len(), 0, "a dry run wrote to the site");
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Unmark)), 0);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Mark)), 0);
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::Recent)),
        1,
        "a dry run searches as a poll does"
    );
    assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 1);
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
    let (w, st) = poll_host_arm("dry-no-closer", |f| {
        f.on(
            Op::Tickets(TicketsOp::SeveralWithClosers),
            Fault::Unreachable,
        )
    });
    by_hand(&st, 194, &[Mark::State(State::AwaitingMerge)]);
    let r = tidy(&w, "--dry-run");
    rc(&r, 0);
    assert_eq!(st.writes().len(), 0, "a dry run wrote to the site");
    has(
        &r.out,
        &format!("tidy #194: would remove {AWAITING}", AWAITING = awaiting()),
    );
    lacks(&r.out, &format!("would add {SHIPPED}", SHIPPED = shipped()));
    has(&r.out, &read_failed(1, Fault::Unreachable));
    lacks(&r.out, &no_closer());
}

#[test]
fn a_failed_search_is_logged_nothing_is_edited_exit_1() {
    let (w, _st) = poll_host_arm("search-fails", |f| {
        f.on(Op::Tickets(TicketsOp::Recent), Fault::Unreachable)
    });
    let r = tidy(&w, "");
    rc(&r, 1);
    has(&r.out, &search_failed(Fault::Unreachable));
    assert_eq!(_st.calls(Op::Tickets(TicketsOp::Unmark)), 0);
    assert_eq!(_st.calls(Op::Tickets(TicketsOp::Mark)), 0);
    assert!(
        failures(&w).contains("could not be reached"),
        "the failed search is not on the record of failed calls"
    );
}

#[test]
fn an_issue_a_merged_pull_request_closed_gets_shipped_with_its_removals() {
    let (w, st) = poll_host("three-issues");
    merged(&st, 30, &[Mark::State(State::AwaitingMerge)]);
    unmerged(&st, 31, &[Mark::State(State::Running)]);
    by_hand(&st, 32, &[Mark::Act(Act::Approve)]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 30), [Mark::State(State::AwaitingMerge)]);
    assert_eq!(taken_off(&st, 31), [Mark::State(State::Running)]);
    assert_eq!(taken_off(&st, 32), [Mark::Act(Act::Approve)]);
    assert!(got_shipped(&st, 30));
    assert!(!got_shipped(&st, 31) && !got_shipped(&st, 32));
    has(
        &r.out,
        &format!("tidy #30: added {SHIPPED}", SHIPPED = shipped()),
    );
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Mark)), 1, "one label given");
    assert_eq!(count_lines(&r.out, "was not added"), 2);
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)),
        1,
        "one read of the closers"
    );
}

#[test]
fn the_label_is_still_given_when_the_search_forgot_to_list_it_so_a_race_adds_it_once() {
    // The site holds no label of a merge for 33, so the read is asked and
    // the label is earned and given once.
    let (w, st) = poll_host("race");
    merged(&st, 33, &[Mark::State(State::AwaitingMerge)]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 33), [Mark::State(State::AwaitingMerge)]);
    assert!(got_shipped(&st, 33));
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::Mark)),
        1,
        "the label went on once"
    );
    has(
        &r.out,
        &format!("tidy #33: added {SHIPPED}", SHIPPED = shipped()),
    );
}

#[test]
fn a_closer_read_that_fails_still_takes_the_state_labels_off_and_says_the_read_failed() {
    // The read fails whole: one line for the poll says so, none per
    // issue, and a read that never answered still takes the state labels
    // off - with no label given on a guess, and the kind the port named
    // kept on the record of failed calls.
    let (w, st) = poll_host_arm("read-fails", |f| {
        f.on(
            Op::Tickets(TicketsOp::SeveralWithClosers),
            Fault::Unreachable,
        )
    });
    by_hand(&st, 40, &[Mark::State(State::Question)]);
    by_hand(&st, 41, &[Mark::Act(Act::Plan)]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 40), [Mark::State(State::Question)]);
    assert_eq!(taken_off(&st, 41), [Mark::Act(Act::Plan)]);
    has(
        &r.out,
        &format!("tidy #40: removed {QUESTION}", QUESTION = question()),
    );
    // One line for the poll, not one per issue: a read that never answered
    // is not an answer that no closer was merged.
    has(&r.out, &read_failed(2, Fault::Unreachable));
    lacks(&r.out, &no_closer());
    lacks(&r.out, &format!("added {SHIPPED}", SHIPPED = shipped()));
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::Mark)),
        0,
        "no label on a guess"
    );
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)),
        1,
        "one read of the closers"
    );
    assert!(
        failures(&w).contains("could not be reached"),
        "the failed read is not on the record of failed calls"
    );
}

#[test]
fn a_read_that_answers_and_names_the_issue_with_no_merged_closer_is_logged_per_issue() {
    let (w, st) = poll_host("no-closer");
    by_hand(&st, 48, &[Mark::State(State::Question)]);
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 48), [Mark::State(State::Question)]);
    assert!(!got_shipped(&st, 48));
    has(&r.out, &no_closer());
    lacks(&r.out, "the read of what closed these issues failed");
}

#[test]
fn a_label_that_is_not_a_state_label_is_neither_taken_off_nor_written_to_the_log() {
    // The marks come from the site. One that is not of the poll's nine
    // reaches neither its writes nor its log, where a name of its own once
    // put a forged line: the site holds marks as typed values, so a name
    // carrying a newline of its own cannot cross the seam at all
    // (tehas-ports' own law, the mark names of ports/src/ids.rs), and the
    // name that can cross it still reaches no call and no line.
    let (w, st) = poll_host("forged-name");
    merged(
        &st,
        55,
        &[Mark::State(State::Running), person("fake WARN tidy 999")],
    );
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(taken_off(&st, 55), [Mark::State(State::Running)]);
    assert!(got_shipped(&st, 55));
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::Unmark)),
        1,
        "only the state mark"
    );
    assert_eq!(count_lines(&r.out, "tidy #55"), 2);
    lacks(&r.out, "fake");
}

#[test]
fn the_candidates_past_the_page_of_the_read_are_left_to_a_later_poll() {
    // More candidates than the page of the read, twice over, and the page
    // of them the newest first: the read is asked once and answered with
    // the page, the newest first, so the page it answers is the one this
    // case made newest - and those earn their label. The older ones keep
    // their state labels for the polls that follow: no write names them.
    let (w, st) = poll_host("past-page");
    let page = page_count(&w) as usize;
    let older: Vec<u64> = (1000..1000 + page as u64 + 100).collect();
    for n in &older {
        by_hand(&st, *n, &[Mark::State(State::Running)]);
    }
    st.world.clone().advance(60);
    let newer: Vec<u64> = (2000..2000 + page as u64).collect();
    for n in &newer {
        merged(&st, *n, &[Mark::State(State::Running)]);
    }
    let r = tidy(&w, "");
    rc(&r, 0);
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::Recent)),
        1,
        "one search, the page of it"
    );
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)),
        1,
        "one read of the closers"
    );
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::Unmark)),
        page as u32,
        "the read answered for the page and no more"
    );
    for x in st.writes() {
        let no = match x {
            Write::Unmark {
                ticket: TicketKey::Number(n),
                ..
            } => n.get(),
            Write::Mark {
                ticket: TicketKey::Number(n),
                ..
            } => n.get(),
            _ => panic!("the poll wrote {x:?}"),
        };
        assert!(
            newer.contains(&no),
            "a write named issue {no}, past the page"
        );
    }
    assert_eq!(
        st.writes()
            .into_iter()
            .filter(|x| matches!(x, Write::Mark { .. }))
            .count(),
        page,
        "every issue the read answered earned its label"
    );
    for n in older.iter().take(3).chain(older.iter().rev().take(3)) {
        assert!(
            st.marks_of(*n).contains(&Mark::State(State::Running)),
            "#{n} past the page lost its label"
        );
    }
    assert_eq!(count_lines(&r.out, "was not added"), 0);
}

#[test]
fn an_edit_that_fails_is_logged_and_the_next_issue_is_still_tidied() {
    let (w, st) = poll_host_arm("edit-fails", |f| {
        f.on(Op::Tickets(TicketsOp::Unmark), Fault::Forbidden)
            .only(Item::Ticket(key(20)))
    });
    merged(&st, 20, &[Mark::State(State::Question)]);
    merged(&st, 21, &[Mark::Act(Act::Approve)]);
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
    // The refused call is recorded, the refused write never reached the
    // world, and the issue after it is tidied whole.
    assert_eq!(
        st.calls(Op::Tickets(TicketsOp::Unmark)),
        2,
        "both edits were asked, 20's refused"
    );
    assert!(
        st.writes_on(20).is_empty(),
        "the refused write reached the site"
    );
    assert_eq!(taken_off(&st, 21), [Mark::Act(Act::Approve)]);
    assert!(got_shipped(&st, 21));
}
