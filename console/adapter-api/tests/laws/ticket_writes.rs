//! The ports' laws of the tickets port's writes, run against a component:
//! the probe answers the world's `ticket-writes` resource from the ports'
//! fakes, and the shim reads it back as `tehas_ports::TicketWrites`. Each
//! law is the one `console/ports/tests/laws.rs` runs on the fake,
//! unchanged, with its fixtures. The write handle stands beside the read
//! handle the site opened for the same actor and caller, so a law that
//! writes and reads back proves the pairing too.

use crate::probe::{self, Lie};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::laws;
use tehas_ports::*;

const C: Caller = Caller::new("test.adapter.writes");

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn ok(law: laws::Law) {
    if let Err(e) = law {
        panic!("{}: {}", e.law, e.what);
    }
}

/// Each law that reads an item runs in both setups.
fn both() -> [World; 2] {
    [World::same_item(), World::split()]
}

type Adapter = tehas_adapter_api::Adapter<probe::Host>;

/// A tickets write handle through the probe, over the fake of `w`, as `by`.
fn through(w: &World, by: Actor) -> (Adapter, Box<dyn TicketWrites + Send>) {
    let adapter = probe::adapter(FakeSite::new(w), Lie::None);
    let h = adapter.ticket_writes(&by, C).unwrap();
    (adapter, h)
}

#[test]
fn writes_removing_an_absent_mark_is_done() {
    for w in both() {
        let w = w.ticket(1, |t| t.title("a ticket").mark(Mark::Epic));
        let (_a, mut h) = through(&w, full());
        ok(laws::tickets::removing_an_absent_mark_is_done(
            h.as_mut(),
            &w.key(1),
            &Mark::State(State::Running),
        ));
    }
}

#[test]
fn writes_closing_a_closed_ticket_is_done() {
    for w in both() {
        let w = w.ticket(1, |t| t.title("done").closed(CloseReason::Done));
        let (_a, mut h) = through(&w, full());
        ok(laws::tickets::closing_a_closed_ticket_is_done(
            h.as_mut(),
            &w.key(1),
            &CloseReason::NotPlanned,
        ));
    }
}

#[test]
fn writes_a_part_of_another_parent_is_refused() {
    for w in both() {
        let w = w
            .ticket(3, |t| t.title("a part"))
            .ticket(2, |t| t.title("another whole"));
        let k3 = w.key(3);
        let w = w.ticket(1, |t| t.title("the whole").part(k3.clone()));
        let (_a, mut h) = through(&w, full());
        ok(laws::tickets::a_part_of_another_parent_is_refused(
            h.as_mut(),
            &w.key(1),
            &w.key(2),
            &k3,
        ));
    }
}

#[test]
fn writes_an_account_that_cannot_be_assigned_is_refused() {
    for w in both() {
        let w = w
            .with_account("mallory", AccountKind::Person, Standing::None)
            .ticket(1, |t| t.title("a ticket"));
        let (_a, mut h) = through(&w, full());
        ok(
            laws::tickets::an_account_that_cannot_be_assigned_is_refused(
                h.as_mut(),
                &w.key(1),
                &AccountId::new("id-mallory"),
            ),
        );
    }
}

#[test]
fn marks_prepare_one_makes_the_mark_held() {
    for w in both() {
        let (_a, mut h) = through(&w, full());
        ok(laws::marks::prepare_one_makes_the_mark_held(
            h.as_mut(),
            &Mark::State(State::Escalated),
        ));
        let others = h.marks(ALL_MAX).unwrap().into_items();
        assert_eq!(others.len(), 1, "one mark made, not every one: {others:?}");
    }
}

#[test]
fn scopes_a_cycle_marks_and_closes_no_ticket() {
    for scope in [Scope::Cycle, Scope::CycleMerge] {
        for w in both() {
            let on = Mark::State(State::Running);
            let off = Mark::State(State::Question);
            let w = w.ticket(1, |t| t.title("work").mark(on.clone()));
            let marked = NewTicket {
                marks: vec![off.clone()],
                title: "t".into(),
                text: Body::Text(String::new()),
                markers: vec![],
                kind: None,
                priority: Priority::Normal,
                target: None,
                parent: None,
            };
            let site = FakeSite::new(&w);
            let (_a, mut h) = through(&w, Actor::Ours(scope));
            ok(laws::scopes::a_cycle_marks_and_closes_no_ticket(
                h.as_mut(),
                &w.key(1),
                &on,
                &off,
                &marked,
            ));
            // A handle that allows too much breaks it.
            let mut wide = site.ticket_writes(&full(), C).unwrap();
            let e = laws::scopes::a_cycle_marks_and_closes_no_ticket(
                wide.as_mut(),
                &w.key(1),
                &on,
                &off,
                &marked,
            )
            .unwrap_err();
            assert_eq!(e.law, "scopes::a_cycle_marks_and_closes_no_ticket");
        }
    }
}

#[test]
fn writes_a_write_is_idempotent_by_its_inputs() {
    let w = World::new();
    let site = FakeSite::new(&w);
    let adapter = probe::adapter(FakeSite::new(&w), Lie::None);
    let mut writer = Writer {
        tickets: adapter.ticket_writes(&full(), C).unwrap(),
        blueprints: site.blueprint_writes(&full(), C).unwrap(),
        code_host: site.code_host_writes(&full(), C).unwrap(),
    };
    let writes = [
        Write::Prepare,
        Write::EnsureMark(MarkSpec {
            name: MarkName::new("area: docs").unwrap(),
            colour: Colour::new("0e8a16").ok(),
            about: None,
        }),
    ];
    for write in &writes {
        ok(laws::writes::a_write_is_idempotent_by_its_inputs(
            &mut writer,
            write,
            &NoBlobs,
            || w.held(),
        ));
    }
    // A write sent once only is no write the law takes.
    let note = Write::TicketNote {
        ticket: w.key(1),
        body: Body::Text("hello".into()),
        markers: vec![],
    };
    let e = laws::writes::a_write_is_idempotent_by_its_inputs(&mut writer, &note, &NoBlobs, || {
        w.held()
    })
    .unwrap_err();
    assert_eq!(e.law, "writes::a_write_is_idempotent_by_its_inputs");
}
