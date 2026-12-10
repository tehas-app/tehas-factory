//! The host's own count of what left it (10.10), proved through the real
//! gate: a request the gate let out to a wire that answered, failed
//! `sent maybe` or answered too large marks the call as one that sent,
//! and the call cut late after it answers the ports' timeout `sent
//! maybe`; a request that never left (the wire failed it unsent, or the
//! gate refused it) leaves the call at `sent no`. The component is the
//! runtime laws' asking fixture, whose one request names the origin and
//! the route granted here.

#[path = "../../tests/common/mod.rs"]
pub mod common;

use std::time::{Duration, Instant};

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::blobs::Given;
use tehas_adapter_api::http::grant::{Body, Call, Credential, Origin, Route};
use tehas_adapter_api::http::wire::{Cause, Fault, Incoming, Outgoing, Wire};
use tehas_ports::{self as p, At, Outcome, Sent, Site};

use tehas_adapter_api::lend::Desk;

use super::{limits, now_secs, Data};
use common::{bound, full, secs, shim, Kind, ASKED, C, TIMEOUT, TIMEOUT_MAYBE};

/// What the wire of a law does with the one request the gate lets out.
#[derive(Clone, Copy, Debug)]
enum Case {
    Answers,
    FailsMaybe,
    TimesOutMaybe,
    TooLarge,
    FailsUnsent,
    /// The upstream path failed after the request's first byte.
    UpstreamMaybe,
    /// The upstream path failed before the request's first byte.
    UpstreamUnsent,
    /// The call names no route of the request, so the gate refuses it and the
    /// wire is never asked.
    Refused,
}

struct Answering(Case);

impl Wire for Answering {
    fn send(&mut self, _: &Outgoing<'_>) -> Result<Incoming, Fault> {
        match self.0 {
            Case::Answers => Ok(Incoming {
                status: 200,
                headers: Vec::new(),
                body: Vec::new(),
                peer: None,
            }),
            Case::FailsMaybe => Err(Fault::Unavailable(Sent::Maybe)),
            Case::TimesOutMaybe => Err(Fault::Timeout(Sent::Maybe)),
            Case::TooLarge => Err(Fault::TooLarge),
            Case::FailsUnsent => Err(Fault::Unavailable(Sent::No)),
            Case::UpstreamMaybe => Err(Fault::Upstream(Sent::Maybe, Cause::Down)),
            Case::UpstreamUnsent => Err(Fault::Upstream(Sent::No, Cause::KeyMismatch)),
            Case::Refused => panic!("the gate asked the wire of a request it refuses"),
        }
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The host's data over a gate granted the fixture's origin, sending
/// through the wire of `case`, with a read call on the fixture's route in
/// flight (none where the gate is to refuse).
fn data(case: Case) -> Data {
    let (origin, method, path) = ASKED;
    let granted = Origin::new(origin, "https://up.example", false, &[method], Body::None)
        .expect("the origin is exact");
    let mut d = Data::with_wire(
        "p",
        "i",
        vec![granted],
        None,
        Box::new(Answering(case)),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    if !matches!(case, Case::Refused) {
        let call = Call {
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
        // Each entry begins this call, as the host's own begins its.
        d.call = call;
    }
    d
}

/// Whether the host's data counts the call as one that sent, after the
/// one request of `case`, asked of the data directly.
fn counts(case: Case) -> bool {
    let (origin, method, path) = ASKED;
    let mut d = data(case);
    d.bounded(At::new(now_secs() + 30), None);
    let _ = wh::Host::request(
        &mut d,
        wh::Outbound {
            origin: origin.to_string(),
            method: method.to_string(),
            path: path.to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        },
    );
    d.made_request()
}

/// What the asking call answers when it is cut late, after the one
/// request of `case`, run over the shim on the host's data.
fn late(case: Case) -> Option<Outcome> {
    let (_engine, adapter) = shim(data(case), Kind::Ask);
    let view = adapter.until(At::new(secs() + 3));
    let mut h = view.tickets(&full(), C).expect("the handle opens");
    let at = Instant::now();
    let got = h.list(&p::Filter::default(), bound(4));
    let took = at.elapsed();
    assert!(took < Duration::from_secs(8), "the loop ran on: {took:?}");
    got.err()
}

fn sent(case: Case) {
    assert!(counts(case), "{case:?}: the request left the host");
    assert_eq!(late(case), Some(TIMEOUT_MAYBE), "{case:?}: the late call");
}

fn unsent(case: Case) {
    assert!(!counts(case), "{case:?}: nothing left the host");
    assert_eq!(late(case), Some(TIMEOUT), "{case:?}: the late call");
}

#[test]
fn a_request_the_wire_answered_counts_as_sent() {
    sent(Case::Answers);
}

#[test]
fn a_request_the_wire_failed_maybe_counts_as_sent() {
    sent(Case::FailsMaybe);
    sent(Case::TimesOutMaybe);
}

#[test]
fn a_request_the_wire_answered_too_large_counts_as_sent() {
    sent(Case::TooLarge);
}

#[test]
fn a_request_that_never_left_counts_as_unsent() {
    unsent(Case::FailsUnsent);
    unsent(Case::Refused);
}

#[test]
fn an_upstream_fault_after_the_first_byte_counts_as_sent_and_before_it_does_not() {
    sent(Case::UpstreamMaybe);
    unsent(Case::UpstreamUnsent);
}
