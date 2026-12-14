//! Someone impersonates the upstream (spec 11.4, row "Someone
//! impersonates the upstream"): an upstream whose key is none of the
//! pinned set, a copied certificate signed by a key that is not its
//! own, and a certificate cut for another name, all against the pinned
//! verifier. The existing laws sit beside the client
//! (`egress/config/tests.rs::a_wrong_pin_is_key_mismatch_sent_no`,
//! `a_copied_certificate_without_its_key_is_key_mismatch_sent_no`,
//! `a_pinned_key_for_another_name_is_refused`); the kit runs them
//! through the chain and reads what the fake took: nothing, in every
//! case, because the handshake fails before a request byte.

use tehas_adapter_api::bindings::tehas::adapter::http::Error;
use tehas_adapter_api::bindings::tehas::adapter::outcome::Sent as WSent;
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{Cause, Decision, Fault};
use tehas_ports::Sent;

use super::supplier::{attack, fine, A};
use super::Host;
use super::{begin, get, read_route, Chain};

/// Ask one GET of a chain built for the current case.
fn ask(c: &mut Chain) -> Result<(), Error> {
    begin(c, "tickets.list", Credential::None, vec![read_route()], 0);
    c.gate.request(get()).map(|_| ())
}

/// An upstream on a key of none of the pins is a key mismatch, sent
/// no: the fake took the TCP connection and read no request.
#[test]
fn an_upstream_on_an_unpinned_key_is_key_mismatch_sent_no() {
    let f = attack(
        super::supplier::Side {
            cert: "upstream-b",
            ..A
        },
        vec![fine()],
    );
    let mut c = super::chain_as(f, Default::default(), &["upstream-a"], "client-long");
    assert_eq!(ask(&mut c), Err(Error::Unavailable(WSent::No)));
    assert_eq!(
        c.last(),
        Decision::Failed(Fault::Upstream(Sent::No, Cause::KeyMismatch))
    );
    assert_eq!(c.keys.failed(), vec![Cause::KeyMismatch]);
    assert!(c.supplier.plain().is_empty(), "no request byte left");
}

/// A copied certificate: the server presents one certificate and signs
/// with another fixture's key. The handshake names it and no request
/// leaves.
#[test]
fn a_copied_certificate_signed_by_another_key_is_refused() {
    let f = attack(
        super::supplier::Side {
            signer: Some("upstream-b"),
            ..A
        },
        vec![fine()],
    );
    let mut c = super::chain_as(f, Default::default(), &["upstream-a"], "client-long");
    assert_eq!(ask(&mut c), Err(Error::Unavailable(WSent::No)));
    assert_eq!(
        c.last(),
        Decision::Failed(Fault::Upstream(Sent::No, Cause::KeyMismatch))
    );
    assert!(c.supplier.plain().is_empty(), "no request byte left");
}

/// A certificate cut for another name, the `upstream-elsewhere`
/// fixture, is refused before a request: the pinned verifier knows only
/// the pinned keys, and the handshake shows the rest.
#[test]
fn a_certificate_for_another_name_is_refused_before_a_request() {
    let f = attack(
        super::supplier::Side {
            cert: "upstream-elsewhere",
            ..A
        },
        vec![fine()],
    );
    let mut c = super::chain_as(f, Default::default(), &["upstream-a"], "client-long");
    assert_eq!(ask(&mut c), Err(Error::Unavailable(WSent::No)));
    assert_eq!(
        c.last(),
        Decision::Failed(Fault::Upstream(Sent::No, Cause::KeyMismatch))
    );
    assert!(c.supplier.plain().is_empty(), "no request byte left");
    assert!(!c.supplier.saw("get "), "the method never went out");
}
