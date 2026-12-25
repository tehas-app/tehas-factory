//! A start and a refresh whose push check is refused, through the supervisor:
//! tehas-cycle starts the real tehas work, which ends with 3 before its runner
//! runs, and reports it. Nothing is parked and nothing is asked: the host is
//! what is broken, so the issue is told so once.

mod work;

use serde_json::{json, Value};
use std::fs;
use tehas_core::home::{Home, State};
use tehas_ports::State as Is;
use tehas_ports::{Mark, Write};
use work::{body_sha256, epoch, git_out, has, lacks, World};

const BASE: &str = "89abcdef0123456789abcdef0123456789abcdef";
const FAULT: &str = "cannot push to the repository, which is a fault of this host";
const BUSY: &str = "store: busy #7: the database is locked";
const ENDS: &str = "cycle-end 7 --attempt";

/// #7 on the site, running, and a sandbox whose push git refuses.
fn world(name: &str) -> World {
    let w = World::new(name);
    w.caps_continue();
    w.issue_is("Words.", "", "");
    w.writes_to_site();
    w.marked(&[Is::Running]);
    fs::create_dir_all(Home::new(&w.home).cycles_dir()).unwrap();
    w.env("PUSH_RC", "1");
    w
}

/// A world with alice's approval of a start of #7.
fn start(name: &str) -> World {
    let w = world(name);
    w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
    w
}

/// A world with a refresh of pull request 50 the dispatcher decided: it rests
/// on alice's approval of the cycle that opened it. Its head too.
fn refresh(name: &str) -> (World, String) {
    let w = world(name);
    w.ended(7, "alice", "approved", &["--status", "handoff"]);
    git_out(&w.upstream, &["checkout", "-q", "-b", "feature/x"]);
    w.commit_upstream("the pull request", Some(("x.txt", "a line of its own")));
    let head = git_out(&w.upstream, &["rev-parse", "HEAD"]);
    git_out(&w.upstream, &["checkout", "-q", "main"]);
    w.fetched();
    w.refreshing_50("feature/x");
    let input = w.path("refresh-input.json");
    let of = json!({"pr": 50, "head_sha": head, "base_sha": BASE, "branch": "main"});
    fs::write(&input, json!({"links": [], "refresh_of": of}).to_string()).unwrap();
    w.approve(
        7,
        "alice",
        "refresh",
        epoch("2026-10-02T00:00:00Z"),
        &[
            "--body-sha",
            &body_sha256("Words."),
            "--input-file",
            &input.to_string_lossy(),
            "--refresh-pr",
            "50",
            "--refresh-head",
            &head,
        ],
    );
    (w, head)
}

/// The marks the run put on #7 and took off it, in order.
fn marks(w: &World) -> Vec<String> {
    let seven =
        |t: &tehas_ports::TicketKey| matches!(t, tehas_ports::TicketKey::Number(n) if n.get() == 7);
    let word = |m: &Mark| format!("{m:?}");
    w.site_wrote()
        .iter()
        .filter_map(|x| match x {
            Write::Mark { ticket, mark } if seven(ticket) => Some(format!("+{}", word(mark))),
            Write::Unmark { ticket, mark } if seven(ticket) => Some(format!("-{}", word(mark))),
            _ => None,
        })
        .collect()
}

/// The one note of the run, and that the site took no other.
#[track_caller]
fn one_note(w: &World) -> String {
    let n = w
        .site_wrote()
        .iter()
        .filter(|x| matches!(x, Write::TicketNote { .. }))
        .count();
    let notes = w.notes();
    assert_eq!(n, 1, "one comment: {notes}");
    has(&notes, FAULT);
    has(&notes, "Nothing is wrong with this issue");
    lacks(&notes, "Retry with the issue");
    lacks(&notes, "tehas:question");
    notes
}

/// Nothing ran, nothing is parked and the host holds the fault.
#[track_caller]
fn not_parked(w: &World, out: &str) {
    assert!(w.cycle_args().is_empty(), "no cycle container: {out}");
    assert!(w.row(&["park-show", "7"])["park"].is_null(), "{out}");
    assert_ne!(w.push_fault_file(), "", "{out}");
    has(out, "status=push-fault");
    let h = w.row(&["history-show", "7"]);
    let last = h["rows"].as_array().unwrap().last().unwrap();
    assert_eq!(last["status"], "push-fault", "{h}");
    assert_ne!(last["parked"], true, "{h}");
}

/// The request on the host for a refresh of #7: its pull request, head and base.
fn request(w: &World) -> Option<(u64, String, String)> {
    let text = fs::read_to_string(Home::new(&w.home).refresh_request(7)).ok()?;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["at"].is_string(), "{v}");
    let sha = |k: &str| v[k].as_str().unwrap().to_string();
    Some((v["pr"].as_u64().unwrap(), sha("head_sha"), sha("base_sha")))
}

#[track_caller]
fn start_told(w: &World) {
    let r = w.cycle7();
    assert_eq!(r.rc, 0, "{}", r.out);
    not_parked(w, &r.out);
    let note = one_note(w);
    has(
        &note,
        "Once the push works again, a person applies `tehas:ready`",
    );
    assert_eq!(marks(w), ["+State(NeedsPerson)", "-State(Running)"]);
    assert_eq!(request(w), None);
}

#[test]
fn a_start_whose_push_check_is_refused_parks_nothing_and_says_so_once() {
    start_told(&start("push3-start"));
}

/// The store is busy while tehas work ends the start: the report ends it with
/// the same word.
#[test]
fn a_refused_start_on_a_busy_store_is_told_and_ended_the_same() {
    let w = start("push3-start-busy");
    w.store_answers(ENDS, 1, BUSY, 1);
    start_told(&w);
    assert!(w.store_answered() >= 2, "both ends were asked");
}

#[track_caller]
fn refresh_told(w: &World, head: &str, on: &str) {
    let r = w.cycle7();
    assert_eq!(r.rc, 0, "{}", r.out);
    not_parked(w, &r.out);
    let note = one_note(w);
    has(&note, "Pull request #50 is still open");
    has(&note, "by itself once the push works again");
    lacks(&note, "a person applies");
    assert_eq!(marks(w), [on, "-State(Running)"]);
    let off = Write::UnmarkChange {
        no: tehas_ports::ChangeNo::new(50).unwrap(),
        mark: Mark::State(Is::Refreshing),
    };
    assert!(w.site_wrote().contains(&off), "{:?}", w.site_wrote());
    // Its request stands again, as the dispatcher reads one.
    assert_eq!(request(w), Some((50, head.into(), BASE.into())));
    // It ran nothing, so none of the refreshes its approval allows is spent.
    let a = w.row(&["approval-current", "7"]);
    assert_eq!(a["refreshes"], 0, "{a}");
    assert_eq!(a["rests_on"]["how"], "approved", "{a}");
}

#[test]
fn a_refused_refresh_keeps_its_request_and_its_count_and_its_pull_request_waits_for_a_merge() {
    let (w, head) = refresh("push3-refresh");
    refresh_told(&w, &head, "+State(AwaitingMerge)");
}

#[test]
fn a_refused_refresh_on_a_busy_store_is_told_and_ended_the_same() {
    let (w, head) = refresh("push3-refresh-busy");
    w.store_answers(ENDS, 1, BUSY, 1);
    refresh_told(&w, &head, "+State(AwaitingMerge)");
}

/// A pull request that waited for a person before its refresh waits for one
/// after it.
#[test]
fn a_refused_refresh_gives_the_issue_the_attention_label_it_came_with() {
    let (w, head) = refresh("push3-refresh-attention");
    w.marked(&[Is::NeedsPerson]);
    let r = w.cycle7();
    assert_eq!(r.rc, 0, "{}", r.out);
    not_parked(&w, &r.out);
    assert_eq!(
        marks(&w),
        [
            "-State(NeedsPerson)",
            "+State(NeedsPerson)",
            "-State(Running)"
        ]
    );
    assert_eq!(request(&w).unwrap().1, head);
}

/// A request somebody made while the refresh ran is newer than its own.
#[test]
fn a_refused_refresh_leaves_a_newer_request_as_it_is() {
    let (w, _) = refresh("push3-refresh-newer");
    let newer = json!({"at": "2026-10-03T00:00:00Z", "pr": 50, "head_sha": "a".repeat(40), "base_sha": BASE});
    let at = Home::new(&w.home).refresh_request(7);
    fs::create_dir_all(Home::new(&w.home).state(State::Refreshes)).unwrap();
    fs::write(&at, newer.to_string()).unwrap();
    let r = w.cycle7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(request(&w), Some((50, "a".repeat(40), BASE.into())));
}

/// 3 is `tehas work`'s own word for a refused push: a runner that ran and ended
/// with 3 leaves as 2, a cycle that stopped, and parks.
#[test]
fn a_runner_that_ends_with_3_parks_as_any_cycle_that_stopped() {
    let w = start("push3-runner");
    w.env("PUSH_RC", "0");
    w.container(r#"progress cycle; says failed | sed 's/"exitCode":10/"exitCode":3/g'; exit 3"#);
    let r = w.cycle7();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "done #7 rc=2 status=failed");
    assert!(!w.cycle_args().is_empty(), "the cycle ran: {}", r.out);
    assert!(!w.row(&["park-show", "7"])["park"].is_null(), "{}", r.out);
    lacks(&w.notes(), FAULT);
}

/// The way on from a refused start: the push works again, a person applies
/// `tehas:ready` once more, and the start the poll records on it (its
/// `attention` says the poll saw the label) takes `needs-human-attention` off
/// and runs.
#[test]
fn a_fresh_approval_takes_the_attention_label_of_a_refused_start_off_and_runs() {
    let w = start("push3-again");
    start_told(&w);
    let before = marks(&w).len();
    w.env("PUSH_RC", "0");
    let input = w.path("again-input.json");
    fs::write(&input, json!({"links": [], "attention": true}).to_string()).unwrap();
    w.approve(
        7,
        "alice",
        "approved",
        epoch("2026-10-02T00:00:00Z"),
        &["--input-file", &input.to_string_lossy()],
    );
    let r = w.cycle7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(marks(&w)[before], "-State(NeedsPerson)", "{:?}", marks(&w));
    assert!(!w.cycle_args().is_empty(), "the cycle ran: {}", r.out);
    assert_eq!(w.push_fault_file(), "");
}
