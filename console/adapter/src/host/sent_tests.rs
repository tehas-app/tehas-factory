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

/// The adapter's rest request of `method` to `path` on the laws' origin,
/// with `query` and `body`.
fn rest_ask(
    method: &str,
    path: &str,
    query: &[(&str, &str)],
    body: Option<Vec<u8>>,
) -> wh::Outbound {
    wh::Outbound {
        origin: "api".to_string(),
        method: method.to_string(),
        path: path.to_string(),
        args: Vec::new(),
        query: query
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        headers: Vec::new(),
        body,
    }
}

/// The JSON around a comment's text.
const AROUND: usize = "{\"body\":\"\"}".len();

/// A comment's JSON body of `len` bytes, its text of four-byte characters
/// as far as they go.
fn comment_of(len: usize) -> Vec<u8> {
    let text = len - AROUND;
    let wide = "\u{1F600}".repeat(text / 4) + &"a".repeat(text % 4);
    format!("{{\"body\":\"{wide}\"}}").into_bytes()
}

/// A rest write sends its body, through the real gate, up to the write
/// cap, byte equal: a comment posted to an issue, short, of the largest
/// GitHub comment, and of the cap itself. One byte
/// over the cap is the body's refusal, and nothing more reaches the wire.
#[test]
fn a_rest_write_sends_its_body_up_to_the_write_cap() {
    use super::loaded_tests::{data, Seen};
    use super::table_tests::{port, writes_table, COMMENTS};
    use super::REST_WRITE_BODY;
    let seen = Seen::default();
    let mut d = data(Some(writes_table()), &seen);
    let none = |_: &str| None;
    let cap = REST_WRITE_BODY as usize;
    // The largest GitHub comment, 65536 characters of four bytes each.
    let largest = comment_of(65536 * 4 + AROUND);
    for body in [
        b"{\"body\":\"Looks good.\"}".to_vec(),
        largest,
        comment_of(cap),
    ] {
        d.enter(
            Some((&port("comments.create"), &none)),
            At::new(now_secs() + 30),
        );
        let ask = rest_ask("POST", COMMENTS, &[], Some(body.clone()));
        let answer = wh::Host::request(&mut d, ask);
        assert!(answer.is_ok(), "{} bytes: {answer:?}", body.len());
        let sent = seen.all();
        let last = sent.last().expect("a request was sent");
        assert_eq!(
            last.0,
            "https://api.example.com/repos/acme/widgets/issues/7/comments"
        );
        assert!(
            last.1 == body,
            "{} bytes: the body is sent byte equal",
            body.len()
        );
    }
    let before = seen.all().len();
    d.enter(
        Some((&port("comments.create"), &none)),
        At::new(now_secs() + 30),
    );
    let over = rest_ask("POST", COMMENTS, &[], Some(comment_of(cap + 1)));
    let answer = wh::Host::request(&mut d, over);
    assert!(
        matches!(answer, Err(wh::Error::Refused(wh::Rule::Body))),
        "{answer:?}"
    );
    assert_eq!(seen.all().len(), before, "nothing more was sent");
}

/// A rest read takes no body: a GET that carries one is the body's
/// refusal, and the same GET with none is sent.
#[test]
fn a_rest_read_that_carries_a_body_is_refused() {
    use super::loaded_tests::{data, Seen};
    use super::table_tests::{port, writes_table, COMMENTS};
    let seen = Seen::default();
    let mut d = data(Some(writes_table()), &seen);
    let none = |_: &str| None;
    d.enter(
        Some((&port("comments.list"), &none)),
        At::new(now_secs() + 30),
    );
    let ask = rest_ask("GET", COMMENTS, &[], Some(b"{}".to_vec()));
    let answer = wh::Host::request(&mut d, ask);
    assert!(
        matches!(answer, Err(wh::Error::Refused(wh::Rule::Body))),
        "{answer:?}"
    );
    assert!(seen.all().is_empty(), "nothing was sent");
    d.enter(
        Some((&port("comments.list"), &none)),
        At::new(now_secs() + 30),
    );
    let answer = wh::Host::request(&mut d, rest_ask("GET", COMMENTS, &[], None));
    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(seen.all().len(), 1);
}

/// A rest DELETE with no body is sent, as it was before the write cap.
#[test]
fn a_rest_delete_with_no_body_is_still_sent() {
    use super::loaded_tests::{data, Seen};
    use super::table_tests::{port, writes_table, COMMENT};
    let seen = Seen::default();
    let mut d = data(Some(writes_table()), &seen);
    let none = |_: &str| None;
    d.enter(
        Some((&port("comments.delete"), &none)),
        At::new(now_secs() + 30),
    );
    let answer = wh::Host::request(&mut d, rest_ask("DELETE", COMMENT, &[], None));
    assert!(answer.is_ok(), "{answer:?}");
    let sent = seen.all();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0],
        (
            "https://api.example.com/repos/acme/widgets/issues/comments/9".to_string(),
            Vec::new()
        )
    );
}

/// A rest DELETE that carries a small JSON body sends it, through the
/// real gate, byte equal.
#[test]
fn a_rest_delete_with_a_body_sends_it() {
    use super::loaded_tests::{data, Seen};
    use super::table_tests::{port, writes_table, COMMENT};
    let seen = Seen::default();
    let mut d = data(Some(writes_table()), &seen);
    let none = |_: &str| None;
    d.enter(
        Some((&port("comments.delete"), &none)),
        At::new(now_secs() + 30),
    );
    let body = b"{\"reason\":\"spam\"}".to_vec();
    let ask = rest_ask("DELETE", COMMENT, &[], Some(body.clone()));
    let answer = wh::Host::request(&mut d, ask);
    assert!(answer.is_ok(), "{answer:?}");
    let sent = seen.all();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0],
        (
            "https://api.example.com/repos/acme/widgets/issues/comments/9".to_string(),
            body
        )
    );
}

/// A rest read finds a pull request by its head branch before a write:
/// the adapter gives the `head` value, the gate holds it to the type the
/// route's `head` query key took at load (`Gate::check`'s query loop,
/// then `unheld`), and it is sent. The value is not tied to an argument
/// of the port call.
#[test]
fn a_pulls_read_by_its_head_query_is_sent() {
    use super::loaded_tests::{data, Seen};
    use super::table_tests::{port, rest, rest_table, REPO};
    use super::Table;
    let path = "/repos/acme/{repo}/pulls";
    let route = rest(
        "pulls.list",
        "GET",
        path,
        &[("head", "text(255)"), ("state", "label")],
    );
    let table = rest_table(&[route]);
    let t = Table::load(table.as_bytes(), None, None, Some(REPO)).expect("the table loads");
    let seen = Seen::default();
    let mut d = data(Some(t), &seen);
    let none = |_: &str| None;
    d.enter(Some((&port("pulls.list"), &none)), At::new(now_secs() + 30));
    let query = [("head", "acme:fix/rest-write-body"), ("state", "open")];
    let answer = wh::Host::request(&mut d, rest_ask("GET", path, &query, None));
    assert!(answer.is_ok(), "{answer:?}");
    let sent = seen.all();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].0,
        "https://api.example.com/repos/acme/widgets/pulls?head=acme%3Afix%2Frest-write-body&state=open"
    );
}
