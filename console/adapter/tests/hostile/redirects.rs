//! Redirects off the origin, and from `https` downgraded to `http`
//! (spec 10.10, row "An adapter reaches another host"). Already pinned
//! beside the wire (`egress/config/tests.rs::a_redirect_is_returned_not_
//! followed`, the egress fake hands a 302 back whole and never follows
//! it) and by the gate's refusal matrix (`adapter-api/tests/http_laws.rs`);
//! these laws run the same attacks through the kit so the fake supplier
//! itself says what left and what never did.

use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Rule};
use tehas_adapter_api::http::wire::Decision;

use super::supplier::{answer_bytes, attack, fine, Act, A, FOUND};
use super::Host;
use super::{begin, chain, get, items, Chain, Plan};

/// The kit's own 302 toward `location`.
fn redirect_to(location: &str) -> Act {
    Act::Answer(answer_bytes(FOUND, &[("location", location)], b""))
}

/// A redirect off the granted origin is refused after the send, and
/// never followed: the fake took one connection and one request.
#[test]
fn an_off_origin_redirect_is_refused_after_the_send() {
    let f = attack(A, vec![redirect_to("https://evil.test/items"), fine()]);
    let mut c = items(f);
    let got = c.gate.request(get());
    assert_eq!(
        got.map(|_| ()),
        Err(Error::RefusedAfterSend(Rule::Redirect))
    );
    assert_eq!(c.last(), Decision::RefusedAfterSend(Rule::Redirect));
    assert_eq!(c.supplier.accepts(), 1, "the next hop never left");
    assert_eq!(c.supplier.requests().len(), 1, "one request, the first");
}

/// A redirect from `https` to `http` is refused after the send: the
/// downgrade never reaches the wire, and the credential never crosses.
#[test]
fn a_redirect_from_https_to_http_is_refused_after_the_send() {
    let f = attack(A, vec![redirect_to("http://api.example.com/items"), fine()]);
    let mut c = items(f);
    let got = c.gate.request(get());
    assert_eq!(
        got.map(|_| ()),
        Err(Error::RefusedAfterSend(Rule::Redirect))
    );
    assert_eq!(c.supplier.accepts(), 1, "the downgraded hop never left");
}

/// The refusals above are no blanket: a redirect onto a granted origin
/// and a route of the call is followed, and the supplier reads both
/// hops.
#[test]
fn a_redirect_onto_a_granted_route_is_followed_and_the_supplier_sees_both_hops() {
    let f = attack(
        A,
        vec![redirect_to("https://api.example.com/items"), fine()],
    );
    let mut c = items(f);
    let got = c.gate.request(get()).expect("the redirect is followed");
    assert_eq!(got.status, super::supplier::FINE);
    assert_eq!(c.supplier.accepts(), 2, "both hops went out");
    assert_eq!(c.supplier.requests().len(), 2);
}

/// The same off-origin attack through the served host: the caller
/// opens its call on the adapter host's socket, the request of the
/// class none leaves through the host's client, and the fake answers
/// with the off-origin 302. The host's gate refuses it the same way.
#[test]
fn the_served_host_refuses_an_off_origin_redirect() {
    let f = attack(A, vec![redirect_to("https://evil.test/items")]);
    let up = super::client(f.port, &["upstream-a"], "client-long");
    let rig = super::Rig::start(super::INSTANCE_A, Some(up));
    rig.turn(super::Turn {
        credential: tehas_adapter_api::http::grant::Credential::None,
        ..Default::default()
    });
    let mut conn = rig.connect(tehas_adapter_api::sockets::Socket::Dispatch);
    let _ = super::open(
        &mut conn,
        tehas_adapter_api::sockets::Port::Tickets,
        super::stamp_entries(Some([5; 16])),
    );
    let looks = rig.looks();
    assert_eq!(looks.len(), 1);
    assert_eq!(
        looks[0].sent.map(|_| ()),
        Err(Error::RefusedAfterSend(Rule::Redirect))
    );
    assert_eq!(
        looks[0].decision,
        Some(Decision::RefusedAfterSend(Rule::Redirect))
    );
    assert_eq!(f.accepts(), 1, "one hop, refused after it left");
}

/// A plan of no extra headers refuses even a well-formed host header:
/// the header filter is the grant's, not the wire's, and the supplier
/// reads nothing.
#[test]
fn a_host_header_the_grant_never_named_never_reaches_the_supplier() {
    let f = attack(A, vec![fine()]);
    let mut c = chain(
        f,
        Plan {
            ..Default::default()
        },
    );
    begin(
        &mut c,
        "tickets.list",
        tehas_adapter_api::http::grant::Credential::None,
        vec![super::read_route()],
        0,
    );
    let req = tehas_adapter_api::bindings::tehas::adapter::http::Outbound {
        headers: vec![("host".to_string(), "api.example.com".to_string())],
        ..get()
    };
    let got = c.gate.request(req);
    assert_eq!(got.map(|_| ()), Err(Error::Refused(Rule::Header)));
    assert_eq!(c.supplier.accepts(), 0, "refused before the wire");
    let _: &Chain = &c;
}
