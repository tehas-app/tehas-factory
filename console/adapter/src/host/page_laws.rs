//! The laws of the walked pages: the releases, the notes of a ticket and
//! the milestones of a project each ask their second page, and the host
//! builds the very request the component's builder writes for it. The
//! table is the bytes the release carries, loaded on the host's own
//! entry; its rows list the page word among their keys, and the pass is
//! seated with a factory token that needs no renewal (10.2). Beside them
//! the law of the filled path: a request that hands the route's path with
//! the instance's words already in it is refused as one off the call's
//! routes, for the component hands the path as the template writes it
//! and the host fills the instance's words at the last trusted hop.

use std::sync::Arc;

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::{At, Secret, Token};

use super::replay_tests::{replay_documents, replay_origins, replay_reach, OPERATIONS, ROUTES};
use super::table_tests::load_at;
use super::{limits, now_secs, Data};

/// What the law's wire keeps of the pass: the url of every request.
type Sink = Arc<std::sync::Mutex<Vec<String>>>;

/// A wire that answers every request 200, keeping its url.
struct Answering(Sink);

impl Wire for Answering {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.0.lock().expect("one lock").push(out.url.to_string());
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: b"{}".to_vec(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The table of the bytes the release carries, loaded as the host loads
/// it at its start.
fn pinned() -> super::Table {
    load_at(
        ROUTES,
        Some(OPERATIONS.as_bytes()),
        &replay_documents(),
        &replay_origins(),
        &replay_reach(),
        Some("acme/widgets"),
    )
    .expect("the table the release carries loads on the host's entry")
}

/// The request the component's builder writes for one page of a walked
/// list: the route's path as its template writes it, the template's
/// words of the caller as arguments, and the listed keys of the route as
/// the query. The host fills every instance word at the last hop.
fn page(path: &str, args: &[(&str, &str)], query: &[(&str, &str)]) -> wh::Outbound {
    let pair = |&(k, v): &(&str, &str)| (k.to_string(), v.to_string());
    wh::Outbound {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: path.to_string(),
        args: args.iter().map(pair).collect(),
        query: query.iter().map(pair).collect(),
        headers: Vec::new(),
        body: None,
    }
}

/// The seated data of the laws: the pass carries a whole factory token
/// that needs no renewal, the seat a served connection carries, which a
/// law that runs a call opens for itself (10.2).
fn seated(table: super::Table) -> (Data, Sink) {
    let sink: Sink = Arc::new(std::sync::Mutex::new(Vec::new()));
    let desk = Desk::new(limits().renew);
    desk.open(
        1,
        Some((
            9,
            Token::new(
                Secret::new("acme-dev-factory-seated"),
                At::new(now_secs() + 3600),
            ),
        )),
        None,
        None,
        tehas_adapter_api::words::Stamp::default(),
        None,
    );
    let d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(table)),
        Box::new(Answering(sink.clone())),
        &[],
        desk,
    )
    .expect("the data starts");
    (d, sink)
}

/// The pass of one second page: the method the call arms, the request as
/// the component's builder writes it, and the host's answer beside every
/// url the wire was handed.
fn second_page(method: &str, ask: wh::Outbound) -> (Result<wh::Answer, wh::Error>, Vec<String>) {
    let (mut d, sink) = seated(pinned());
    let none = |_: &str| None;
    d.enter(Some((method, &none)), At::new(now_secs() + 30));
    let got = wh::Host::request(&mut d, ask);
    let sent = sink.lock().expect("one lock").clone();
    (got, sent)
}

/// The second page of the releases rides the real gate as the
/// component's builder writes it, the size and its own number under the
/// listed keys, the pass seated with the factory's token: one request
/// leaves the host, the whole url named, the instance's repository
/// filled in the template's place.
#[test]
fn the_second_page_of_the_releases_leaves_the_host() {
    let (got, sent) = second_page(
        "code-host.releases",
        page(
            "/repos/{owner}/{repo}/releases",
            &[],
            &[("per_page", "100"), ("page", "2")],
        ),
    );
    assert!(got.is_ok(), "the releases page two answers: {got:?}");
    assert_eq!(
        sent,
        vec!["https://api.github.com/repos/acme/widgets/releases?per_page=100&page=2".to_string()],
        "one releases request leaves the host, page two whole"
    );
}

/// The second page of the notes of one ticket rides the real gate as the
/// component's builder writes it: the number of the ticket as the one
/// template word of the caller, the size and its own number under the
/// listed keys, and one request leaves the host, the whole url named
/// within the ticket's comments.
#[test]
fn the_second_page_of_the_notes_of_a_ticket_leaves_the_host() {
    let (got, sent) = second_page(
        "tickets.notes",
        page(
            "/repos/{owner}/{repo}/issues/{number}/comments",
            &[("number", "7")],
            &[("per_page", "100"), ("page", "2")],
        ),
    );
    assert!(got.is_ok(), "the notes page two answers: {got:?}");
    assert_eq!(
        sent,
        vec![
            "https://api.github.com/repos/acme/widgets/issues/7/comments?per_page=100&page=2"
                .to_string()
        ],
        "one notes request leaves the host, page two whole"
    );
}

/// The second page of the milestones of the project rides the real gate
/// as the component's builder writes it: the size, every state alike and
/// its own number under the listed keys, and one request leaves the
/// host, the whole url named with the state word beside the number.
#[test]
fn the_second_page_of_the_milestones_leaves_the_host() {
    let (got, sent) = second_page(
        "tickets.targets",
        page(
            "/repos/{owner}/{repo}/milestones",
            &[],
            &[("per_page", "100"), ("state", "all"), ("page", "2")],
        ),
    );
    assert!(got.is_ok(), "the milestones page two answers: {got:?}");
    assert_eq!(
        sent,
        vec![
            "https://api.github.com/repos/acme/widgets/milestones?per_page=100&state=all&page=2"
                .to_string()
        ],
        "one milestones request leaves the host, page two whole"
    );
}

/// The filled path is no path of the route: the component hands the
/// route's path as its template writes it and never the instance's
/// words, so a request that arrives with the repository already in the
/// path is refused as one off the call's routes, with nothing asked of
/// the wire.
#[test]
fn the_releases_page_asked_with_the_filled_path_is_refused() {
    let (mut d, sink) = seated(pinned());
    let none = |_: &str| None;
    d.enter(
        Some(("code-host.releases", &none)),
        At::new(now_secs() + 30),
    );
    let got = wh::Host::request(
        &mut d,
        page(
            "/repos/acme/widgets/releases",
            &[],
            &[("per_page", "100"), ("page", "2")],
        ),
    );
    assert!(
        matches!(got, Err(wh::Error::Refused(wh::Rule::Route))),
        "the filled path names no route: {got:?}"
    );
    assert!(
        sink.lock().expect("one lock").is_empty(),
        "a refused page asks nothing of the wire"
    );
}
