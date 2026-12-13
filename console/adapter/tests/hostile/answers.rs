//! Answers that attack: the gzip bomb, the oversized head, the slow
//! drip, and the flood of interim answers (spec 10.10; rows "A
//! decompression bomb or a huge answer" and "An HTTP/2 flood or an
//! `Upgrade`"). The shapes are the egress laws' own
//! (`egress/config/tests.rs::a_gzip_bomb_is_cut_at_the_cap`,
//! `an_oversized_head_is_refused`, `a_slow_loris_ends_at_the_deadline`,
//! `a_1xx_flood_ends_at_the_deadline`); here they come from the kit's
//! fake supplier behind the real gate, so the caps are proven with the
//! real client reading the real socket.

use std::time::{Duration, Instant};

use tehas_adapter_api::bindings::tehas::adapter::http::Error;
use tehas_adapter_api::bindings::tehas::adapter::outcome::Sent as WSent;
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{Cause, Decision, Fault};
use tehas_ports::Sent;

use super::supplier::{answer_bytes, attack, Act, A, FINE, GOING};
use super::Host;
use super::{begin, chain, get, read_route, Plan};

/// The caps of a law that waits on its own clock: one request, one
/// second, as the egress laws write theirs.
fn quick_limits(answer: u32) -> tehas_adapter_api::http::grant::Limits {
    tehas_adapter_api::http::grant::Limits {
        request: Duration::from_secs(1),
        answer,
        ..Default::default()
    }
}

fn quick(answer: u32) -> Plan {
    Plan {
        limits: quick_limits(answer),
        ..Default::default()
    }
}

fn ask(c: &mut super::Chain) -> Result<(), Error> {
    begin(c, "tickets.list", Credential::None, vec![read_route()], 0);
    c.gate.request(get()).map(|_| ())
}

/// A gzip bomb is cut at the answer's cap and soon: the inflated bytes
/// are counted as they come, and the GiB the bomb holds is never held.
#[test]
fn a_gzip_bomb_is_cut_at_the_cap() {
    // The egress law's own bomb: members of a MiB of zeros each.
    let mut member = Vec::new();
    {
        use std::io::Write as _;
        let mut z = flate2::write::GzEncoder::new(&mut member, flate2::Compression::best());
        z.write_all(&vec![0u8; 1 << 20]).expect("compressed");
        z.finish().expect("finished");
    }
    let bomb = member.repeat(1024);
    assert!(bomb.len() < 2 << 20, "{}", bomb.len());
    let f = attack(
        A,
        vec![Act::Answer(answer_bytes(
            FINE,
            &[("content-encoding", "gzip")],
            &bomb,
        ))],
    );
    let mut c = chain(f, quick(2 << 20));
    assert_eq!(ask(&mut c), Err(Error::TooLarge));
    assert_eq!(c.last(), Decision::Failed(Fault::TooLarge));
    assert!(!c.supplier.plain().is_empty(), "the request went out");
}

/// A head past 64 KiB, or past 100 headers, is an answer the host
/// cannot read: sent maybe, the cause the host's own.
#[test]
fn an_oversized_head_is_refused() {
    let long = "x".repeat(70 << 10);
    let names: Vec<String> = (0..101).map(|i| format!("x-h{i}")).collect();
    let many: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "v")).collect();
    let f = attack(
        A,
        vec![
            Act::Answer(answer_bytes(FINE, &[("x-long", &long)], b"")),
            Act::Answer(answer_bytes(FINE, &many, b"")),
        ],
    );
    let mut c = chain(f, quick(1 << 20));
    assert_eq!(ask(&mut c), Err(Error::Unavailable(WSent::Maybe)));
    assert_eq!(
        c.last(),
        Decision::Failed(Fault::Upstream(Sent::Maybe, Cause::Other))
    );
    assert_eq!(ask(&mut c), Err(Error::Unavailable(WSent::Maybe)));
    assert_eq!(
        c.last(),
        Decision::Failed(Fault::Upstream(Sent::Maybe, Cause::Other))
    );
}

/// An upstream that answers a byte at a time is ended by the call's
/// deadline, sent maybe: the head came, the body never ends.
#[test]
fn a_slow_loris_ends_at_the_deadline() {
    let f = attack(
        A,
        vec![Act::Slow(
            answer_bytes(FINE, &[], b"slow"),
            Duration::from_millis(100),
        )],
    );
    let mut c = chain(f, quick(1 << 20));
    let began = Instant::now();
    assert_eq!(ask(&mut c), Err(Error::Timeout(WSent::Maybe)));
    assert_eq!(c.last(), Decision::Failed(Fault::Timeout(Sent::Maybe)));
    // The timer never ends before the deadline it set.
    assert!(began.elapsed() >= Duration::from_secs(1));
}

/// An upstream that answers interim answers without end is ended by the
/// call's deadline, sent maybe.
#[test]
fn a_1xx_flood_ends_at_the_deadline() {
    let f = attack(
        A,
        vec![Act::Flood(
            format!("HTTP/1.1 {GOING} x\r\n\r\n").into_bytes(),
        )],
    );
    let mut c = chain(f, quick(1 << 20));
    let began = Instant::now();
    assert_eq!(ask(&mut c), Err(Error::Timeout(WSent::Maybe)));
    assert_eq!(c.last(), Decision::Failed(Fault::Timeout(Sent::Maybe)));
    assert!(began.elapsed() >= Duration::from_secs(1));
}

/// A switch of protocols or an answer of HTTP/1.0 is an answer the
/// host cannot read: the kit's client takes `http/1.1` and reads
/// nothing else.
#[test]
fn an_upgrade_or_http10_answer_is_refused() {
    let cases: Vec<Vec<u8>> = vec![
        b"HTTP/1.1 101 x\r\nupgrade: websocket\r\nconnection: upgrade\r\n\r\n".to_vec(),
        b"HTTP/1.1 200 x\r\nupgrade: h2c\r\ncontent-length: 0\r\n\r\n".to_vec(),
        b"HTTP/1.0 200 x\r\ncontent-length: 2\r\n\r\nok".to_vec(),
    ];
    for (i, bytes) in cases.iter().enumerate() {
        let f = attack(A, vec![Act::Answer(bytes.clone())]);
        let mut c = chain(f, quick(1 << 20));
        assert_eq!(
            ask(&mut c),
            Err(Error::Unavailable(WSent::Maybe)),
            "case {i}: {:?}",
            String::from_utf8_lossy(bytes)
        );
        assert_eq!(
            c.last(),
            Decision::Failed(Fault::Upstream(Sent::Maybe, Cause::Other))
        );
    }
}
