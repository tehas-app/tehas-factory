//! The deadline of a served call reaches the gate's begin (#4493): each
//! entry of the adapter begins the gate with the bound the shim armed, so
//! a call begun within its margin sends nothing, every request of it is
//! handed to the wire with one second kept, and a component that enters
//! just before its deadline and pages answers the timeout with nothing
//! sent for the page past it.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::blobs::Given;
use tehas_adapter_api::http::grant::{Body, Call, Credential, Origin, Route};
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::{self as p, At, Site};

use super::sent_tests::common::{bound, full, secs, shim, Kind, ASKED, C, TIMEOUT_MAYBE};
use super::{limits, now_secs, Data};

/// What the wire of a law saw: when each request reached it, and the
/// deadline the gate gave it.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<(Instant, Instant)>>>);

impl Seen {
    fn all(&self) -> Vec<(Instant, Instant)> {
        self.0.lock().expect("one lock").clone()
    }
}

/// A wire that answers every request, each after `pause`.
struct Paged {
    seen: Seen,
    pause: Duration,
}

impl Wire for Paged {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.seen
            .0
            .lock()
            .expect("one lock")
            .push((Instant::now(), out.deadline));
        std::thread::sleep(self.pause);
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The host's data over a gate granted the fixture's origin, whose every
/// entry begins a read call on the fixture's route.
fn data(seen: &Seen, pause: Duration) -> Data {
    let (origin, method, path) = ASKED;
    let granted = Origin::new(origin, "https://up.example", false, &[method], Body::None)
        .expect("the origin is exact");
    let wire = Paged {
        seen: seen.clone(),
        pause,
    };
    let mut d = Data::with_wire(
        "p",
        "i",
        vec![granted],
        None,
        Box::new(wire),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    d.call = Call {
        method: "tickets.list".to_string(),
        credential: Credential::None,
        routes: vec![Route {
            origin: origin.to_string(),
            method: method.to_string(),
            path: path.to_string(),
            vars: Vec::new(),
            query: Vec::new(),
            body: None,
            write: false,
            idempotent: true,
            persisted: None,
        }],
        writes: 0,
    };
    d
}

fn asked() -> wh::Outbound {
    let (origin, method, path) = ASKED;
    wh::Outbound {
        origin: origin.to_string(),
        method: method.to_string(),
        path: path.to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    }
}

/// The instant the wall clock reads `at`.
fn instant(at: At) -> Instant {
    let then = UNIX_EPOCH + Duration::from_secs(u64::try_from(at.secs()).unwrap_or(0));
    let left = then
        .duration_since(SystemTime::now())
        .unwrap_or(Duration::ZERO);
    Instant::now() + left
}

#[test]
fn a_call_entered_within_its_margin_sends_nothing_and_answers_the_timeout() {
    let seen = Seen::default();
    let mut d = data(&seen, Duration::ZERO);
    d.bounded(At::new(now_secs() + 1), None);
    assert!(matches!(
        wh::Host::request(&mut d, asked()),
        Err(wh::Error::Timeout(w::Sent::No))
    ));
    assert!(seen.all().is_empty(), "nothing left the host");
    assert!(!d.made_request());
}

#[test]
fn each_entry_begins_the_gate_with_the_calls_own_deadline() {
    let seen = Seen::default();
    let mut d = data(&seen, Duration::ZERO);
    let end = At::new(now_secs() + 10);
    d.bounded(end, None);
    wh::Host::request(&mut d, asked()).expect("a request on the call's route leaves");
    let [(_, deadline)] = seen.all()[..] else {
        panic!("one request reached the wire: {}", seen.all().len());
    };
    let want = instant(end) - Duration::from_secs(1);
    let off = if deadline > want {
        deadline - want
    } else {
        want - deadline
    };
    assert!(
        off < Duration::from_millis(200),
        "the wire was given the call's deadline less one second, off by {off:?}"
    );
}

#[test]
fn a_component_that_enters_just_before_its_deadline_and_pages_sends_nothing_past_it() {
    let seen = Seen::default();
    let d = data(&seen, Duration::from_millis(100));
    let (_engine, adapter) = shim(d, Kind::Pages);
    let end = At::new(secs() + 3);
    let view = adapter.until(end);
    let mut h = view.tickets(&full(), C).expect("the handle opens");
    let got = h.list(&p::Filter::default(), bound(4));
    assert_eq!(
        got.err(),
        Some(TIMEOUT_MAYBE),
        "the call answers the timeout, its first pages having left"
    );
    let all = seen.all();
    assert!(!all.is_empty(), "the pages before the margin left");
    let last = instant(end) - Duration::from_secs(1);
    for (at, _) in &all {
        assert!(
            *at < last + Duration::from_millis(100),
            "a page left inside the margin: {:?} past it",
            at.saturating_duration_since(last)
        );
    }
}
