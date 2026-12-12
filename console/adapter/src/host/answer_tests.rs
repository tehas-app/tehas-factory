//! Every node of a persisted read's answer is the instance's, or the
//! answer is refused whole before the adapter sees it
//! (tehas-app/tehas-factory#4610). Each answer the host gets from
//! upstream for a persisted read passes the check on the host's answer
//! path, after the gate let the request out: an object carrying an `id`,
//! a `repository` or a `nameWithOwner` must belong to the instance's
//! repository, an account node must be its owner, and anything the check
//! cannot prove refuses the whole answer with a named reason, from which
//! no id, no name of another repository and nothing else of the answer
//! can reach the adapter or a line. A fully own answer passes byte equal.
//! A rest answer is no persisted read: it passes unwalked, as it did
//! before the check existed.

use std::sync::{Arc, Mutex};

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::blobs::Given;
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::At;

use super::table_tests::{given, loaded, port, rest, rest_table, COMMENTS, ENDPOINT, REPO};
use super::{limits, now_secs, refused_persisted_answer, Data, Table};

/// A request's URL and body, as the wire was handed them.
type Handed = (String, Vec<u8>);

/// What the laws' wire was handed: each request's URL and body.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<Handed>>>);

impl Seen {
    fn all(&self) -> Vec<Handed> {
        self.0.lock().expect("one lock").clone()
    }
}

/// A wire that answers every request 200 with one fixed body, and keeps
/// what it was handed.
struct Fixed(Seen, Vec<u8>);

impl Wire for Fixed {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let body = out.body.map(<[u8]>::to_vec).unwrap_or_default();
        self.0
             .0
            .lock()
            .expect("one lock")
            .push((out.url.to_string(), body));
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: self.1.clone(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The host's data of a pass over the laws' table, its wire answering
/// every request with `body`.
fn answered(body: &[u8]) -> (Seen, Data) {
    let seen = Seen::default();
    let d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(loaded())),
        Box::new(Fixed(seen.clone(), body.to_vec())),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    (seen, d)
}

/// Thirty seconds from now: a call's bound with time to spare.
fn soon() -> At {
    At::new(now_secs() + 30)
}

/// The adapter's persisted read of `BoardOnePull` on the table's route.
fn ask_graphql() -> wh::Outbound {
    wh::Outbound {
        origin: "api".to_string(),
        method: "POST".to_string(),
        path: ENDPOINT.to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: Some(b"{\"operation\":\"BoardOnePull\",\"variables\":{}}".to_vec()),
    }
}

/// The call the laws enter before their persisted read.
fn enter(d: &mut Data) {
    let args = given(&[("number", &["7"])]);
    d.enter(Some(("board.open_change", &args)), soon());
}

/// One issue under the instance's repository, with a comment of an author
/// that is nobody's own: the account belongs to the repository, so the
/// whole answer is the instance's.
fn own_answer() -> String {
    r#"{"data":{"repository":{"id":"R_kwDO1","nameWithOwner":"acme/widgets","issues":{"nodes":[{"id":"I_kwDO1","title":"a","author":{"login":"someone"},"comments":{"nodes":[{"id":"IC_1","body":"ok","author":{"login":"other"}}]}}]}}}}"#.to_string()
}

/// A fully own answer passes the check byte equal: the host hands the
/// adapter the very bytes the origin answered.
#[test]
fn a_fully_own_answer_passes_byte_equal() {
    let body = own_answer().into_bytes();
    let (_seen, mut d) = answered(&body);
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    match answer {
        Ok(a) => assert_eq!(a.body, body),
        Err(why) => panic!("the own answer was refused: {why:?}"),
    }
}

/// A `nameWithOwner` that differs only in case from the instance's
/// repository is its own: GitHub names compare apart from case.
#[test]
fn a_name_with_owner_of_another_case_passes() {
    let body =
        r#"{"data":{"repository":{"id":"R_1","nameWithOwner":"Acme/Widgets","name":"Widgets"}}}"#;
    let (_seen, mut d) = answered(body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    match answer {
        Ok(a) => assert_eq!(a.body, body.as_bytes()),
        Err(why) => panic!("the own answer was refused: {why:?}"),
    }
}

/// An answer with one node of another repository is refused whole: the
/// adapter gets the refusal and no data, and the request is one that left
/// the host.
#[test]
fn an_answer_with_one_foreign_node_is_refused_whole() {
    let body = r#"{"data":{"repository":{"id":"R_1","nameWithOwner":"acme/widgets"},"other":{"id":"R_2","nameWithOwner":"other/things"}}}"#;
    let (seen, mut d) = answered(body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    assert!(
        matches!(answer, Err(wh::Error::RefusedAfterSend(_))),
        "{answer:?}: the foreign answer must be refused after it was sent"
    );
    assert_eq!(seen.all().len(), 1, "the request left the host once");
    assert!(d.made_request(), "a refused answer still left the host");
}

/// A `nodes(ids:)` answer of one id of another repository is refused
/// whole: an id alone that sits under nothing proven is no node of the
/// instance, wherever it came from.
#[test]
fn a_nodes_answer_with_an_id_of_another_repository_is_refused() {
    let body = r#"{"data":{"nodes":[{"id":"I_1","nameWithOwner":"acme/widgets","title":"own"},{"id":"I_foreign"}]}}"#;
    let (seen, mut d) = answered(body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    assert!(
        matches!(answer, Err(wh::Error::RefusedAfterSend(_))),
        "{answer:?}: the foreign id must refuse the whole answer"
    );
    assert_eq!(seen.all().len(), 1);
}

/// An account node of another login is refused: a `login` argument can
/// reach any account, and only the instance's owner's is the instance's.
#[test]
fn an_account_node_of_another_login_is_refused() {
    let body = r#"{"data":{"user":{"id":"U_1","login":"mallory"}}}"#;
    let (seen, mut d) = answered(body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    assert!(
        matches!(answer, Err(wh::Error::RefusedAfterSend(_))),
        "{answer:?}: the foreign account must be refused"
    );
    assert_eq!(seen.all().len(), 1);
}

/// The instance's owner's account node is the instance's: the check
/// proves it by its login.
#[test]
fn the_owners_account_node_passes() {
    let body = r#"{"data":{"owner":{"id":"U_1","login":"acme"}}}"#;
    let (_seen, mut d) = answered(body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    match answer {
        Ok(a) => assert_eq!(a.body, body.as_bytes()),
        Err(why) => panic!("the owner's node was refused: {why:?}"),
    }
}

/// An answer that is no JSON is no answer to a persisted read: it is
/// refused, and its bytes reach no adapter.
#[test]
fn an_answer_that_is_no_json_is_refused() {
    let body = b"an upstream's error page, not JSON";
    let (seen, mut d) = answered(body);
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    assert!(
        matches!(answer, Err(wh::Error::RefusedAfterSend(_))),
        "{answer:?}: bytes that are no JSON are no persisted answer"
    );
    assert_eq!(seen.all().len(), 1);
}

/// The refusal is a named reason of the host's own: it names the count
/// of the nodes it could not prove, and holds nothing of the answer, no
/// id value and no name of another repository.
#[test]
fn the_refusal_names_the_count_and_nothing_of_the_answer() {
    let body = r#"{"data":{"repository":{"id":"R_1","nameWithOwner":"acme/widgets"},"other":{"id":"R_foreign_9","nameWithOwner":"other/things"}}}"#;
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO)).expect("refused");
    assert!(why.contains("held"), "{why}");
    assert!(why.contains("node"), "{why}");
    for word in ["other/things", "R_foreign_9", "R_1", "acme", "widgets"] {
        assert!(!why.contains(word), "the reason names {word}: {why}");
    }
}

/// An answer the check proves whole gives no reason.
#[test]
fn an_own_answer_gives_no_reason() {
    assert_eq!(
        refused_persisted_answer(own_answer().as_bytes(), Some(REPO)),
        None
    );
}

/// With no repository of the instance to prove against, a persisted
/// answer is held: the check fails closed.
#[test]
fn an_answer_with_no_instance_repository_is_held() {
    let why = refused_persisted_answer(own_answer().as_bytes(), None).expect("held");
    assert!(why.contains("no repository"), "{why}");
}

/// A rest answer is no persisted read: the same foreign node under a
/// rest route answers as it did before the check, untouched.
#[test]
fn a_rest_answer_is_not_walked() {
    let route = rest("comments.list", "GET", COMMENTS, &[]);
    let table = rest_table(&[route]);
    let t = Table::load(table.as_bytes(), None, None, Some(REPO)).expect("the table loads");
    let foreign = br#"{"user":{"login":"mallory"},"repository":{"nameWithOwner":"other/things"}}"#;
    let seen = Seen::default();
    let mut d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(t)),
        Box::new(Fixed(seen.clone(), foreign.to_vec())),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    let method = port("comments.list");
    let none = |_: &str| None;
    d.enter(Some((&method, &none)), soon());
    let answer = wh::Host::request(
        &mut d,
        wh::Outbound {
            origin: "api".to_string(),
            method: "GET".to_string(),
            path: COMMENTS.to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        },
    );
    match answer {
        Ok(a) => assert_eq!(a.body, foreign.to_vec(), "the rest bytes pass untouched"),
        Err(why) => panic!("a rest answer was walked: {why:?}"),
    }
    assert_eq!(seen.all().len(), 1);
}
