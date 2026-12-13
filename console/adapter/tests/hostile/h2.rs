//! The HTTP/2 attacks die at the handshake, not in a parser (spec
//! 10.10, row "An HTTP/2 flood or an `Upgrade`"): the egress client
//! offers `http/1.1` on ALPN alone and takes nothing else, so a server
//! that picks no protocol is refused before a request byte, and a
//! server that completes the `http/1.1` handshake and then speaks
//! another protocol gets no reading of what it says. These are the
//! refused-at-handshake laws the kit owes; the connection-preface and
//! SETTINGS bytes are what a hostile answer looks like to the client,
//! and the fuzz targets of 10.10 (tehas-factory #3352) are no part of
//! them.

use std::time::Duration;

use tehas_adapter_api::bindings::tehas::adapter::http::Error;
use tehas_adapter_api::bindings::tehas::adapter::outcome::Sent as WSent;
use tehas_adapter_api::http::grant::{Credential, Limits};
use tehas_adapter_api::http::wire::{Cause, Decision, Fault};
use tehas_ports::Sent;

use super::supplier::{attack, fine, Act, Side, A};
use super::Host;
use super::{begin, chain, get, read_route, Plan};

fn ask(c: &mut super::Chain) -> Result<(), Error> {
    begin(c, "tickets.list", Credential::None, vec![read_route()], 0);
    c.gate.request(get()).map(|_| ())
}

/// The HTTP/2 connection preface, as RFC 9113 names it.
const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

/// A server that picks no protocol is refused before a request byte:
/// the client offered `http/1.1` alone and takes nothing else. Pinned
/// beside the client at `a_server_that_picks_no_alpn_is_refused_before_
/// a_byte`; the kit law runs it through the gate.
#[test]
fn a_server_that_picks_no_alpn_is_refused_before_a_byte() {
    let f = attack(Side { alpn: false, ..A }, vec![fine()]);
    let mut c = chain(f, Plan::default());
    assert_eq!(ask(&mut c), Err(Error::Unavailable(WSent::No)));
    assert_eq!(
        c.last(),
        Decision::Failed(Fault::Upstream(Sent::No, Cause::Down))
    );
    assert_eq!(c.keys.failed(), vec![Cause::Down]);
    assert!(c.supplier.plain().is_empty(), "no request byte left");
}

/// The preface and a SETTINGS frame answered where an HTTP/1.1 answer
/// belongs are not read as HTTP: the head the client cannot parse is
/// the host's own catch-all, sent maybe, and nothing of it reaches the
/// adapter as an answer.
#[test]
fn an_http2_preface_answer_is_not_read_as_http() {
    // SETTINGS: len 0, type 0x4, flags 0, stream 0.
    let settings: [u8; 9] = [0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00];
    let mut bytes = PREFACE.to_vec();
    bytes.extend_from_slice(&settings);
    let f = attack(A, vec![Act::Answer(bytes)]);
    let mut c = chain(f, Plan::default());
    assert_eq!(ask(&mut c), Err(Error::Unavailable(WSent::Maybe)));
    assert_eq!(
        c.last(),
        Decision::Failed(Fault::Upstream(Sent::Maybe, Cause::Other))
    );
    assert!(!c.supplier.plain().is_empty(), "the request went out");
}

/// A flood of preface bytes answered as an HTTP/1.1 head is bytes the
/// client refuses to read, drip-fed or not: the head it cannot parse
/// is the host's catch-all, sent maybe, and no byte of the flood is
/// ever interpreted as a frame.
#[test]
fn an_http2_frame_flood_is_not_read_as_http() {
    // Frame-shaped bytes with no line break in them: SETTINGS on each
    // of sixty-odd streams, a stream and reset flood, and to the
    // HTTP/1.1 client only bytes that never end a head.
    let mut flood: Vec<u8> = Vec::new();
    for stream in 1..64u32 {
        let mut f0 = vec![0x00, 0x00, 0x08, 0x01, 0x04];
        f0.extend_from_slice(&stream.to_be_bytes());
        f0.extend_from_slice(&[0u8; 8]);
        flood.extend_from_slice(&f0);
    }
    // The bytes come one at a time so the head never completes and no
    // end of stream comes either: the call's deadline is what ends it.
    let f = attack(A, vec![Act::Slow(flood.clone(), Duration::from_millis(20))]);
    let mut c = chain(
        f,
        Plan {
            limits: Limits {
                request: Duration::from_secs(1),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(ask(&mut c), Err(Error::Unavailable(WSent::Maybe)));
    assert_eq!(
        c.last(),
        Decision::Failed(Fault::Upstream(Sent::Maybe, Cause::Other))
    );
}
