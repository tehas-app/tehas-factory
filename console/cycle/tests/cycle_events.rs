//! The events a cycle raises (docs/specs/2026-11-22-events.md, T11.8): one
//! log line each, in order, and each the fact the store then holds. The
//! cycles run on the ports' fake provider served, with no gh on the PATH.

mod common;

use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::events::{Envelope, Event, Name};
use tehas_ports::fake::{Clock, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{At, Body, CloseReason, Mark, State, TicketKey, Write};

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

/// The fake world a cycle runs on, with its served sockets, the recorder of
/// a denial standing where the gh on the PATH would be.
struct Stand {
    world: FakeWorld,
    _served: Served,
}

fn stand(w: &mut common::World, world: FakeWorld) -> Stand {
    let site = Arc::new(Faulty::new(FakeSite::new(&world)));
    let served = Served::temp(site.clone()).expect("the sockets bind");
    // The runs take the operator's ports rather than the gh on the PATH.
    let (name, dir) = served.env();
    w.env(name, &dir.to_string_lossy());
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    std::fs::create_dir_all(w.home.join("libexec")).unwrap();
    std::fs::write(w.home.join("libexec/tehas-adapter"), "").unwrap();
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    tehas_core::testing::write_exe(w.t().join("bin/gh"), recorder).unwrap();
    Stand {
        world,
        _served: served,
    }
}

impl Stand {
    /// The denied recorder holds no line.
    fn denied_nothing(&self, w: &common::World) {
        let text = std::fs::read_to_string(w.t().join("denied")).unwrap_or_default();
        assert!(text.is_empty(), "no stub stands in for:\n{text}");
    }

    /// The bodies of the notes the site took on issue 7.
    fn notes(&self) -> String {
        self.world
            .wrote()
            .into_iter()
            .filter_map(|x| match x.what {
                Write::TicketNote {
                    ticket: TicketKey::Number(n),
                    body: Body::Text(t),
                    ..
                } if n.get() == 7 => Some(t),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// #7 as the site holds it: closed, so a start of it is refused.
fn closed_world() -> FakeWorld {
    FakeWorld::new().ticket(7, |t| {
        t.title("Install.sh checks the instance env")
            .closed(CloseReason::Done)
    })
}

// A start refused after it is on record wrote its own line, with no report:
// it raises its end itself, once (T11.9).
#[test]
fn a_start_refused_before_its_runner_raises_its_start_and_its_end_once() {
    let mut w = common::World::new("events-refused");
    let stand = stand(&mut w, closed_world());
    let r = w.run7();
    stand.denied_nothing(&w);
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
    // Refused before the container: no note was written either.
    assert_eq!(stand.notes(), "");
}

// A start that ends an open record as lost wrote that record's line: it
// raises that end before its own start, and its own end after its report.
#[test]
fn a_start_that_ended_an_open_record_as_lost_raises_that_end_first() {
    let mut w = common::World::new("events-replaced");
    w.store_locked(&["cycle-start", "7", "--by-hand"]);
    let at = At::new(tehas_core::time::now() + 1200);
    let world = FakeWorld::new()
        .on_clock(Clock::new(at))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(State::Running))
        })
        .change(9, "feature/issue-7-installed", |c| c.body("Fixes #7"));
    let stand = stand(&mut w, world);
    let r = w.run7();
    stand.denied_nothing(&w);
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
