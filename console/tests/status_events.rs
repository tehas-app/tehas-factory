//! The issue events tehasbot status records in the factory's analytics:
//! awaiting, stopped, merged and closed, each when the snapshot it writes
//! differs from the one before.

mod common;

use common::*;
use serde_json::Value;
use std::cell::RefCell;
use tehas_core::home::Live;
use tehas_core::time::from_iso;
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
use tehas_ports::{At, ChangeNo, CloseReason, Closer, Mark, MarkName};

/// The words of `host/labels.tsv` as the harness reads them, and any other
/// word a project's own mark.
fn mark_of(word: &str) -> Mark {
    typed_mark(word)
        .unwrap_or_else(|| Mark::Project(MarkName::new(word).expect("a label is a mark name")))
}

/// The marks a node's labels name.
fn marks_of(node: &Value) -> Vec<Mark> {
    node["labels"]["nodes"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| l["name"].as_str())
                .map(mark_of)
                .collect()
        })
        .unwrap_or_default()
}

/// The held node texts as JSON values, in order.
fn parse_nodes(list: &RefCell<Vec<String>>) -> Vec<Value> {
    list.borrow()
        .iter()
        .map(|s| serde_json::from_str::<Value>(s).expect("a node"))
        .collect()
}

/// The analytics of every run: the sessions and the outcomes answered, every
/// event taken.
const ANALYTICS: &str = r####"[ "$1" != sessions ] || { mkdir -p "$3" && chmod 700 "$3" && echo "{\"api\":1,\"days\":30}" >"$3/sessions.jsonl"; }
[ "$1" != outcomes ] || { mkdir -p "$3" && chmod 700 "$3" && echo "{\"api\":1,\"by\":\"version\"}" >"$3/outcomes.jsonl"; }"####;

/// The label of an issue in line.
const READY: &str = "tehas:ready";

/// Compare the event lines, and keep the run's output when they differ.
fn expect_events(run: &Run, actual: &str, expected: &str) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "expected events:\n{expected}\nrecorded events:\n{actual}\nstatus output:\n{}",
            run.out
        ))
    }
}

/// A law's fault arming: the wrapper from the plain fake to the faulty one.
type EvFault = dyn Fn(Faulty<FakeSite>) -> Faulty<FakeSite>;

struct Ev {
    w: World,
    now: i64,
    /// The open issues the queue read answers, as node JSON.
    open_nodes: RefCell<Vec<String>>,
    /// The closed tickets the port's read answers, as node JSON.
    closed_nodes: RefCell<Vec<String>>,
    /// The faults armed on the way to the served site, kept across the
    /// re-seeds so a law can hold a read failing over its runs.
    fault: RefCell<Option<Box<EvFault>>>,
}

impl Ev {
    fn new(name: &str) -> Ev {
        let w = World::new(&format!("events-{name}"));
        w.stub(SYSTEMCTL_BIN, "");
        let ev = Ev {
            w,
            now: tehas_core::time::now(),
            open_nodes: RefCell::new(Vec::new()),
            closed_nodes: RefCell::new(Vec::new()),
            fault: RefCell::new(None),
        };
        ev.reset();
        ev
    }

    fn reset(&self) {
        self.w.reset();
        self.open(&[self.issue(3, READY), self.issue(5, "tehas:awaiting-merge")]);
        self.done(&[]);
        self.w.stub_analytics(ANALYTICS);
    }

    fn ago(&self, s: i64) -> String {
        tehas_core::time::iso(self.now - s)
    }

    fn at(&self, s: i64) -> i64 {
        self.now - s
    }

    /// An open issue of the search, with one label.
    fn issue(&self, n: u64, label: &str) -> String {
        common::issue(n, label, "OPEN")
    }

    /// A closed issue of the port's read of the closed tickets, closed
    /// `ago` seconds back, with one label and no closer.
    fn closed(&self, n: u64, label: &str, ago: i64) -> String {
        common::closed(n, &self.ago(ago), "null", label)
    }

    /// The open issues the queue read answers.
    fn open(&self, list: &[String]) {
        *self.open_nodes.borrow_mut() = list.to_vec();
        self.serve();
    }

    /// The closed tickets the port's read answers: the events' candidates
    /// and the shipped ones, the run's one read of both.
    fn done(&self, list: &[String]) {
        *self.closed_nodes.borrow_mut() = list.to_vec();
        self.serve();
    }

    /// Arm `fault` on the way to the site, or lift the fault with None.
    fn set_fault(&self, fault: Option<impl Fn(Faulty<FakeSite>) -> Faulty<FakeSite> + 'static>) {
        *self.fault.borrow_mut() = fault.map(|f| -> Box<dyn Fn(_) -> _> { Box::new(f) });
        self.serve();
    }

    /// The served reads: a fresh fake answers the queue and the closed
    /// tickets, the closed ones with the times their nodes carry.
    fn serve(&self) {
        let world = served_world();
        for node in parse_nodes(&self.open_nodes) {
            let Some(n) = node["number"].as_u64() else {
                continue;
            };
            let marks = marks_of(&node);
            world.clone().ticket(n, move |t| {
                let mut t = t.title("t").text("Words.");
                for m in marks {
                    t = t.mark(m);
                }
                t
            });
        }
        for node in parse_nodes(&self.closed_nodes) {
            let Some(n) = node["number"].as_u64() else {
                continue;
            };
            let marks = marks_of(&node);
            let merged = node["closes"]["nodes"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|e| e["closer"]["merged"].as_bool());
            let at = node["closedAt"]
                .as_str()
                .and_then(from_iso)
                .unwrap_or(self.now);
            let w2 = world.clone();
            let ms = marks.clone();
            w2.ticket(n, move |t| {
                let mut t = t.title("t").text("Words.");
                for m in ms {
                    t = t.mark(m);
                }
                t
            });
            world.set_now(At::new(at));
            let w2 = world.clone();
            w2.ticket(n, move |t| match merged {
                Some(true) => t.closed_by(
                    CloseReason::Done,
                    Closer::Change {
                        no: ChangeNo::new(n + 1000).expect("a change number"),
                        merged: true,
                    },
                ),
                _ => t.closed(CloseReason::Done),
            });
        }
        world.set_now(At::new(self.now));
        match self.fault.borrow().as_ref() {
            Some(arm) => {
                self.w.serve_with(world, arm);
            }
            None => {
                self.w.serve_keeping_gh(world);
            }
        }
    }

    /// An issue a merged pull request closed `ago` seconds ago.
    fn merged(&self, n: u64, ago: i64) -> String {
        common::closed(n, &self.ago(ago), r#"{"merged":true}"#, "tehas:shipped")
    }

    /// The calls that record events: every run also asks for the sessions and
    /// the outcomes, which are left out.
    fn events(&self) -> String {
        self.w
            .calls("analytics")
            .lines()
            .filter(|l| !(l.starts_with("sessions --out ") || l.starts_with("outcomes --out ")))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn events_sorted(&self) -> String {
        let text = self.events();
        let mut lines: Vec<_> = text.lines().collect();
        lines.sort();
        lines.join("\n")
    }

    /// The next run, its calls only.
    fn again(&self) -> Run {
        let _ = std::fs::remove_file(self.w.t().join("calls/analytics"));
        self.w.status()
    }

    fn awaiting(&self) -> usize {
        self.w.live_json("status.json")["awaiting"]
            .as_array()
            .map_or(0, |a| a.len())
    }
}

#[test]
fn a_first_run_with_no_snapshot_before_it_records_no_awaiting_or_stopped() {
    let e = Ev::new("first");
    e.open(&[
        e.issue(5, "tehas:awaiting-merge"),
        e.issue(6, "needs-human-attention"),
    ]);
    let r = e.w.status();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(e.awaiting(), 1);
    assert_eq!(e.events(), "");
}

/// The run of the newly awaiting case: #3 newly awaiting, #6 newly stopped.
fn newly(e: &Ev) -> Run {
    e.w.status();
    e.open(&[
        e.issue(3, "tehas:awaiting-merge"),
        e.issue(5, "tehas:awaiting-merge"),
        e.issue(6, "needs-human-attention"),
    ]);
    e.again()
}

#[test]
fn an_issue_that_is_newly_awaiting_or_newly_stopped_is_recorded_once_at_the_time_of_the_run() {
    let e = Ev::new("newly");
    // The laws that ask what landed give one analytics call sixty seconds: five seconds on a busy machine can lose an event; the product keeps five (tehas-app/tehas-factory#5580).
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    let r = newly(&e);
    assert_eq!(r.rc, 0, "{}", r.out);
    expect_events(&r, &e.events_sorted(), "event 3 awaiting\nevent 6 stopped")
        .unwrap_or_else(|failure| panic!("{failure}"));
    assert_eq!(r.out, "");
}

#[test]
fn an_unchanged_snapshot_records_nothing() {
    let e = Ev::new("unchanged");
    newly(&e);
    e.again();
    assert_eq!(e.events(), "");
}

#[test]
fn a_merge_is_recorded_at_the_time_the_issue_was_closed_the_first_time_it_is_completed() {
    let e = Ev::new("merge");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    e.w.status();
    // Closed after the run before, within the hour each read goes back.
    e.done(&[e.merged(20, 600)]);
    let r = e.again();
    expect_events(
        &r,
        &e.events(),
        &format!("event 20 merged --at {}", e.at(600)),
    )
    .unwrap_or_else(|failure| panic!("{failure}"));
    e.done(&[e.merged(21, 60), e.merged(20, 600)]);
    let r = e.again();
    expect_events(
        &r,
        &e.events(),
        &format!("event 21 merged --at {}", e.at(60)),
    )
    .unwrap_or_else(|failure| panic!("{failure}"));
}

#[test]
fn a_first_run_records_the_merges_of_the_last_ten_days_with_their_times_and_none_older() {
    let e = Ev::new("ten-days");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    e.done(&[e.merged(20, 3600), e.merged(19, 11 * 86400)]);
    let r = e.w.status();
    expect_events(
        &r,
        &e.events(),
        &format!("event 20 merged --at {}", e.at(3600)),
    )
    .unwrap_or_else(|failure| panic!("{failure}"));
}

#[test]
fn an_issue_of_the_snapshot_before_that_is_closed_and_not_merged_is_recorded_as_closed_at_its_time()
{
    let e = Ev::new("closed");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    e.open(&[
        e.issue(3, "tehas:ready"),
        e.issue(6, "needs-human-attention"),
        e.issue(8, "tehas:running"),
    ]);
    e.w.status();
    e.open(&[e.issue(8, "tehas:running")]);
    // 6 closed by a merged change, still needing a person: the shipped
    // read answers for it once, as both reads ask the one page.
    e.done(&[
        e.closed(3, "tehas:ready", 120),
        e.closed(9, "tehas:ready", 30),
        common::closed(6, &e.ago(60), r#"{"merged":true}"#, "needs-human-attention"),
    ]);
    let r = e.again();
    expect_events(
        &r,
        &e.events_sorted(),
        &format!(
            "event 3 closed --at {}\nevent 6 merged --at {}",
            e.at(120),
            e.at(60)
        ),
    )
    .unwrap_or_else(|failure| panic!("{failure}"));
    e.again();
    assert_eq!(e.events(), "");
}

// The shell file had this case twice, word for word; it runs once here.
#[test]
fn an_issue_that_was_awaiting_a_merge_and_is_closed_not_yet_completed_is_not_recorded_as_closed() {
    let e = Ev::new("awaiting-closed");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    e.open(&[
        e.issue(5, "tehas:awaiting-merge"),
        e.issue(6, "needs-human-attention"),
    ]);
    e.w.status();
    // 6 is awaiting and stopped at once, as a handoff with a pull request
    // can be: one issue is one node, with both marks on it.
    e.open(&[
        e.issue(5, "tehas:awaiting-merge"),
        e.issue(6, "needs-human-attention,tehas:awaiting-merge"),
    ]);
    e.again();
    e.done(&[
        e.closed(5, "tehas:awaiting-merge", 60),
        e.closed(6, "needs-human-attention", 60),
    ]);
    e.again();
    assert_eq!(e.events(), "");
    e.done(&[e.merged(5, 60), e.merged(6, 60)]);
    let r = e.again();
    expect_events(
        &r,
        &e.events_sorted(),
        &format!(
            "event 5 merged --at {}\nevent 6 merged --at {}",
            e.at(60),
            e.at(60)
        ),
    )
    .unwrap_or_else(|failure| panic!("{failure}"));
}

#[test]
fn a_first_run_records_the_closed_issues_it_is_shown_with_their_times() {
    let e = Ev::new("first-closed");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    e.open(&[]);
    e.done(&[
        e.closed(3, "tehas:ready", 120),
        e.closed(1, "tehas:ready", 60),
        e.closed(4, "tehas:ready", 11 * 86400),
    ]);
    let r = e.w.status();
    expect_events(
        &r,
        &e.events(),
        &format!(
            "event 1 closed --at {}\nevent 3 closed --at {}",
            e.at(60),
            e.at(120)
        ),
    )
    .unwrap_or_else(|failure| panic!("{failure}"));
}

#[test]
fn a_snapshot_before_more_than_an_hour_old_counts_as_none() {
    let e = Ev::new("old");
    e.w.status();
    let mut v = e.w.live_json("status.json");
    v["generatedAt"] = e.ago(3601).into();
    std::fs::write(e.w.live_file("status.json"), v.to_string()).unwrap();
    e.open(&[
        e.issue(3, "tehas:awaiting-merge"),
        e.issue(5, "tehas:awaiting-merge"),
    ]);
    e.again();
    assert_eq!(e.events(), "");
}

#[test]
fn a_snapshot_before_that_is_not_one_counts_as_none() {
    let e = Ev::new("not-one");
    e.w.home_file(e.w.at().live(Live::Status), "not json\n");
    e.open(&[e.issue(3, "tehas:awaiting-merge")]);
    let r = e.w.status();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(e.awaiting(), 1);
    assert_eq!(e.events(), "");
}

#[test]
fn with_tehas_analytics_off_nothing_is_recorded() {
    let e = Ev::new("off");
    e.w.minimal(&["TEHAS_ANALYTICS=off"]);
    e.w.status();
    e.open(&[e.issue(3, "tehas:awaiting-merge")]);
    e.done(&[e.merged(20, 60)]);
    let r = e.again();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(e.awaiting(), 1);
    assert_eq!(e.events(), "");
}

#[test]
fn a_snapshot_with_a_part_kept_from_the_run_before_records_nothing() {
    let e = Ev::new("kept");
    e.open(&[e.issue(3, "tehas:ready")]);
    e.w.status();
    e.open(&[e.issue(3, "tehas:awaiting-merge")]);
    // The drained run asks its one closed read of the site: that read does
    // not read, so the run keeps nothing of it. The events' candidates and
    // the shipped slice ride the one read, so both parts are kept from the
    // run before and named stale, and no event is recorded.
    e.set_fault(Some(
        |f: tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>| {
            f.on(
                Op::Tickets(TicketsOp::ClosedSince),
                Fault::Server { applied: false },
            )
        },
    ));
    let r = e.again();
    assert_eq!(r.rc, 0, "{}", r.out);
    let v = e.w.live_json("status.json");
    assert_eq!(
        serde_json::json!([e.awaiting(), v["stale"]]),
        serde_json::json!([0, ["queue", "completed"]])
    );
    assert_eq!(e.events(), "");
}

#[test]
fn a_closed_read_that_failed_keeps_the_lists_and_its_closed_event_is_recorded_on_the_next_run() {
    let e = Ev::new("closed-failed");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    e.w.status();
    e.open(&[]);
    e.done(&[e.closed(3, READY, 120)]);
    // The drained run asks the site for its one closed read: the site
    // fails that read while the fault stands, and the run says so of the
    // snapshot's parts that rode it, the events' candidates and the
    // shipped slice, one read now.
    e.set_fault(Some(
        |f: tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>| {
            f.on(
                Op::Tickets(TicketsOp::ClosedSince),
                Fault::Server { applied: false },
            )
        },
    ));
    let r = e.again();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "its part of the snapshot is stale");
    let v = e.w.live_json("status.json");
    assert_eq!(v["stale"], serde_json::json!(["queue", "completed"]));
    assert_eq!(e.events(), "");
    // The next run's closed read must succeed, so the case lifts the fault.
    e.set_fault(None::<fn(Faulty<FakeSite>) -> Faulty<FakeSite>>);
    let r = e.again();
    expect_events(
        &r,
        &e.events(),
        &format!("event 3 closed --at {}", e.at(120)),
    )
    .unwrap_or_else(|failure| panic!("{failure}"));
}

#[test]
fn a_failed_closed_read_is_named_when_an_expected_event_is_missing() {
    let e = Ev::new("event-failure");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    e.w.status();
    e.open(&[]);
    e.done(&[e.closed(3, READY, 120)]);
    e.set_fault(Some(
        |f: tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>| {
            f.on(
                Op::Tickets(TicketsOp::ClosedSince),
                Fault::Server { applied: false },
            )
        },
    ));
    let r = e.again();
    assert_eq!(r.rc, 0, "{}", r.out);
    let expected = format!("event 3 closed --at {}", e.at(120));
    let failure = expect_events(&r, &e.events(), &expected).unwrap_err();
    has(&failure, "the issues closed since");
    has(&failure, "its part of the snapshot is stale");

    e.set_fault(None::<fn(Faulty<FakeSite>) -> Faulty<FakeSite>>);
    let r = e.again();
    expect_events(&r, &e.events(), &expected).unwrap_or_else(|failure| panic!("{failure}"));
}

#[test]
fn a_failing_analytics_is_a_warning_on_standard_error_and_the_snapshot_is_written() {
    let e = Ev::new("failing");
    e.w.status();
    e.w.stub_analytics("exit 70");
    e.open(&[e.issue(3, "tehas:awaiting-merge")]);
    let r = e.again();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "WARN analytics event: exit 70");
    assert_eq!(e.awaiting(), 1);
    assert_eq!(e.w.live_json("health.json")["status"], "pass");
}

/// The event that cannot be written and those after it are kept, not left out:
/// the next run does not ask for them again.
#[test]
fn when_the_database_takes_no_event_the_others_are_kept_for_a_later_run() {
    let e = Ev::new("kept");
    let nodes: Vec<_> = (20..30).map(|n| e.merged(n, 60)).collect();
    e.done(&nodes);
    e.w.stub_analytics("case \"$*\" in event*--keep) exit 0 ;; event*) exit 70 ;; esac");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=60"]);
    let r = e.w.status();
    assert_eq!(r.rc, 0, "{}", r.out);
    let calls = e.events();
    let kept = calls.lines().filter(|l| l.ends_with(" --keep")).count();
    assert_eq!(
        (calls.lines().count(), kept),
        (11, 10),
        "{calls}\nstatus output:\n{}",
        r.out
    );
    for n in 20..30 {
        let expected = format!("event {n} merged --at ");
        assert!(
            calls.contains(&expected),
            "expected line containing {expected:?}\nrecorded events:\n{calls}\nstatus output:\n{}",
            r.out
        );
    }
    assert!(!r.out.contains("may be lost"), "{}", r.out);
}

#[test]
fn an_analytics_that_hangs_costs_two_calls_time_and_what_is_lost_is_said_once() {
    let e = Ev::new("hangs");
    let nodes: Vec<_> = (20..30).map(|n| e.merged(n, 60)).collect();
    e.done(&nodes);
    e.w.stub_analytics("exec sleep 30");
    e.w.set_env(&["TEHAS_ANALYTICS_WAIT=1"]);
    let r = e.w.status();
    assert_eq!(r.rc, 0, "{}", r.out);
    // Each call is cut at the 1 s limit, so two calls is two calls' time: the
    // first is to write, the second only to keep.
    // A count, not a clock: the clock fails on a loaded runner (#655).
    let said = |s: &str| r.out.lines().filter(|l| l.contains(s)).count();
    assert_eq!(said("WARN analytics event: exit"), 2, "{}", r.out);
    has(&r.out, "WARN analytics event: exit 124");
    has(
        &r.out,
        "WARN analytics: 10 events of this run could not be kept and may be lost",
    );
    assert_eq!(said("may be lost"), 1, "{}", r.out);
    assert_eq!(
        e.w.live_json("status.json")["completed"]
            .as_array()
            .map_or(0, |a| a.len()),
        10
    );
}
