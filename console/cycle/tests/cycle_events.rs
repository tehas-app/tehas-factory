//! The events a cycle raises (docs/specs/2026-11-22-events.md, T11.8): one
//! log line each, in order, and each the fact the store then holds.

mod common;

use common::{issue_answer, World};
use tehas_ports::events::{Envelope, Event, Name};

/// The envelopes the cycle's log listener wrote, in order.
fn raised(out: &str) -> Vec<Envelope> {
    out.lines()
        .filter_map(|l| {
            l.split_once(" event {")
                .map(|(_, rest)| format!("{{{rest}"))
        })
        .map(|json| serde_json::from_str(&json).unwrap_or_else(|e| panic!("{json}: {e}")))
        .collect()
}

fn names(all: &[Envelope]) -> Vec<Name> {
    all.iter().map(Envelope::name).collect()
}

// A start refused after it is on record wrote its own line, with no report:
// it raises its end itself, once (T11.9).
#[test]
fn a_start_refused_before_its_runner_raises_its_start_and_its_end_once() {
    let w = World::new("events-refused");
    w.fx("issue-7.json", &issue_answer(7, r#"{"state":"closed"}"#));
    let r = w.run7();
    assert_eq!(r.rc, 65, "{}", r.out);
    let all = raised(&r.out);
    assert_eq!(
        names(&all),
        [Name::CycleStarted, Name::CycleEnded],
        "{}",
        r.out
    );
    let Event::CycleEnded(p) = &all[1].event else {
        unreachable!()
    };
    assert_eq!(all[1].key.as_str(), "7-1");
    assert_eq!(p.end, tehas_ports::events::End::Refused);
    assert_eq!((p.outcome.as_str(), p.status), ("refused", Some(65)));
    let line = w.history0();
    assert_eq!(line["reported"], false);
    assert_eq!(p.ended.secs(), line["at"].as_i64().unwrap());
}

// A start that ends an open record as lost wrote that record's line: it
// raises that end before its own start, and its own end after its report.
#[test]
fn a_start_that_ended_an_open_record_as_lost_raises_that_end_first() {
    let w = World::new("events-replaced");
    w.store_locked(&["cycle-start", "7", "--by-hand"]);
    let r = w.run7();
    let all = raised(&r.out);
    let ends: Vec<(&str, Name)> = all
        .iter()
        .map(|e| (e.key.as_str(), e.name()))
        .filter(|(_, n)| matches!(n, Name::CycleEnded | Name::CycleStarted))
        .collect();
    assert_eq!(
        ends,
        [
            ("7-1", Name::CycleEnded),
            ("7-2", Name::CycleStarted),
            ("7-2", Name::CycleEnded)
        ],
        "{}",
        r.out
    );
    let Event::CycleEnded(lost) = &all[0].event else {
        unreachable!()
    };
    assert_eq!(
        (lost.outcome.as_str(), lost.end),
        ("lost", tehas_ports::events::End::Failed)
    );
}
