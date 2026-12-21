//! Tokens that expire during a call, and a budget spent during a write
//! (spec 10.10; rows "A stale or foreign token is reused" and "A
//! request runs out of budget mid-write"). The handle side is pinned in
//! `tests/token_handle_laws.rs`; the reserve side in
//! `adapter-api/tests/http_laws.rs`
//! (`a_write_call_reserves_its_writes_or_sends_nothing`,
//! `the_paging_limit_cuts_and_the_budget_is_spent`). Here the attacks
//! run at kit level against the fake supplier: what it reads after the
//! token dies and after the budget dies is the assertion.

use std::sync::Arc;

use tehas_adapter_api::bindings::tehas::adapter::http::Error;
use tehas_adapter_api::bindings::tehas::adapter::outcome::Sent as WSent;
use tehas_adapter_api::http::grant::{Credential, Limits};
use tehas_adapter_api::http::wire::Decision;
use tehas_adapter_api::http::Begin;

use super::supplier::{answer_bytes, attack, fine, Act, A, FOUND};
use super::Host;
use super::{
    begin, begin_person, chain, get, post, read_route, secs_in, secs_now, token, try_begin,
    write_route, Plan,
};

/// A person's call whose token is already past its time sends nothing:
/// the gate holds the request unsent and the supplier takes no
/// connection at all.
#[test]
fn an_expired_token_sends_nothing_to_the_supplier() {
    let f = attack(A, vec![fine()]);
    let mut c = chain(f.clone(), Plan::default());
    begin_person(
        &mut c,
        "tickets.open",
        vec![read_route()],
        Some(token("ghs_expired", secs_in(-5))),
    )
    .expect("a person's call begins with its token");
    let got = c.gate.request(get());
    assert_eq!(got.map(|_| ()), Err(Error::Unavailable(WSent::No)));
    assert_eq!(c.last(), Decision::Held);
    assert_eq!(f.accepts(), 0, "nothing left the host");
}

/// A token that dies mid call stops at the next hop: the first hop went
/// with the credential, the redirect came, and the second hop never
/// left because by then the token was past its time.
#[test]
fn a_token_that_dies_mid_call_stops_at_the_next_hop() {
    // The token lives until the second after the law begins; the fake
    // holds the redirect until it is past that, so hop one carries the
    // credential and hop two meets a dead one.
    let until = secs_now() + 1;
    let redirect = answer_bytes(FOUND, &[("location", "https://api.example.com/items")], b"");
    let f = attack(
        A,
        vec![
            Act::Match(Arc::new(move |_| {
                while secs_now() <= until {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                redirect.clone()
            })),
            fine(),
        ],
    );
    let mut c = chain(f.clone(), Plan::default());
    begin_person(
        &mut c,
        "tickets.open",
        vec![read_route()],
        Some(token("ghs_shortlived", secs_in(1))),
    )
    .expect("a person's call begins with its token");
    let got = c.gate.request(get());
    assert_eq!(got.map(|_| ()), Err(Error::Unavailable(WSent::Maybe)));
    assert_eq!(c.last(), Decision::Held, "the second hop was held");
    assert_eq!(f.accepts(), 1, "the token died before the second hop");
    assert_eq!(f.requests().len(), 1);
    // The credential rode the one hop that had it: what the fake read
    // says so, and the class is the person's.
    let saw = String::from_utf8_lossy(&f.plain()).to_lowercase();
    assert!(
        saw.contains("authorization: bearer ghs_shortlived"),
        "the first hop carried the person's token: {saw}"
    );
    assert!(saw.contains("/v2/person/"), "{saw}");
}

/// The pass's budget spent while a write call runs: the read after it
/// is refused as spent and the supplier reads no further request. The
/// reserved write still goes out.
#[test]
fn budget_exhaustion_mid_write_sends_no_more_reads() {
    let f = attack(A, vec![fine(), fine(), fine(), fine()]);
    let mut c = chain(
        f,
        Plan {
            limits: Limits {
                pass: 2,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    // The write call reserves its one write from the pass of two.
    begin(
        &mut c,
        "ticket-writes.add_comment",
        Credential::None,
        vec![read_route(), write_route()],
        1,
    );
    assert_eq!(c.gate.request(get()).map(|_| ()), Ok(()), "one read");
    assert_eq!(c.gate.request(post()).map(|_| ()), Ok(()), "the write");
    // The budget is spent: the next read is held.
    assert_eq!(c.gate.request(get()).map(|_| ()), Err(Error::Spent));
    assert_eq!(c.last(), Decision::Held);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(c.supplier.accepts(), 2, "no third request left");
}

/// A write call the pass cannot reserve is refused whole: nothing of
/// it begins, and the supplier is never reached.
#[test]
fn a_write_call_over_the_pass_budget_never_begins() {
    let mut c = chain(
        attack(A, vec![]),
        Plan {
            limits: Limits {
                pass: 1,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(
        try_begin(
            &mut c,
            "ticket-writes.add_comment",
            Credential::None,
            vec![write_route()],
            2,
        ),
        Err(Begin::Spent)
    );
    assert_eq!(c.supplier.accepts(), 0, "nothing of the call began");
}
