//! Every node of a persisted read's answer is proved by the request, or
//! the answer is refused whole before the adapter sees it.
//! Each answer the host gets from
//! upstream for a persisted read passes the check on the host's answer
//! path, after the gate let the request out: the root of the answer is
//! the instance's repository because the request names it, and nothing
//! the answer carries beyond that anchor is believed by name alone.
//! References to other repositories pass as identity stubs; the viewer
//! passes as the credential's own account; an item of `nodes(ids:)` is
//! refused whoever it is. An object carrying a `repository`, a
//! `baseRepository` or a `nameWithOwner` under an anchored node must
//! name the instance's repository, and an account carries its typename,
//! login, number and date alone, each of them a scalar. Anything the
//! check cannot prove refuses the whole
//! answer with a named reason, from which no id, no name of another
//! repository and nothing else of the answer can reach the adapter or a
//! line. A fully own answer passes byte equal. A foreign closing pull
//! request of an instance issue that arrives with content is cut to its
//! coordinates: its stub keys of scalars and its identity of a number
//! and a name, or a null, and no byte of its content; the rest of the
//! answer is the bytes the origin answered. Anything the cut cannot
//! prove, at the closer or anywhere else, still refuses the whole
//! answer. The same holds under `closers`, the second name of that
//! position. A foreign node at another reference position, an issue's part
//! for one, is cut the same way where it is a reference and no more.
//! A rest answer is no persisted read: it passes unwalked, as
//! it did before the check existed.

use std::sync::{Arc, Mutex};

use serde_json::Value;

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::blobs::Given;
use tehas_adapter_api::cross::Misnamed;
use tehas_adapter_api::http::wire::{Decision, Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_core::testing::processor_time;
use tehas_ports::{At, Branch, ChangeNo};

use super::table_tests::{
    comments, corpus_reach, given, load, loaded, port, rest, rest_table, ENDPOINT, REPO,
};
use super::{
    checked_persisted_answer, cut_line, limits, misnamed_line, moved_line, now_secs, read_spans,
    refused_persisted_answer, Checked, Data, Spanned,
};
use crate::egress::config::mint::{read, Word};

/// The reach's words each law reads an answer with: the very set the
/// host hands the walk, taken from it so the two can never drift. The
/// walk holds no words of its own, so a law that wants a word the reach
/// does not name takes the set and leaves it out.
pub(super) fn answers() -> tehas_ports::Answers {
    super::shipped_answers()
}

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

/// A wire that answers every request 200 with one fixed body and these
/// headers, and keeps what it was handed.
struct Fixed(Seen, Vec<u8>, Vec<(String, String)>);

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
            headers: self.2.clone(),
            body: self.1.clone(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The host's data of a pass over the laws' table, its wire answering
/// every request with `body` and no headers.
fn answered(body: &[u8]) -> (Seen, Data) {
    answered_with(Vec::new(), body)
}

/// The host's data of a pass over the laws' table, its wire answering
/// every request with `body` and these headers.
fn answered_with(headers: Vec<(String, String)>, body: &[u8]) -> (Seen, Data) {
    let seen = Seen::default();
    let d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(loaded())),
        Box::new(Fixed(seen.clone(), body.to_vec(), headers)),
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

/// The root of the answer the request anchors: the instance's
/// repository by its number, as every rooted operation of the corpus
/// selects it.
const ROOT: &str = r#""repository":{"databaseId":7001}"#;

/// An answer of the shape `BoardOnePull` asks, the instance's own
/// throughout: one pull request of its author, its labels of their own
/// ids, and its closers of the same repository by their number.
fn own_answer() -> String {
    r#"{"data":{"repository":{"databaseId":7001,"pullRequest":{"number":7,"title":"a","url":"https://github.com/acme/widgets/pull/7","state":"OPEN","author":{"__typename":"User","login":"someone","databaseId":901},"labels":{"totalCount":1,"nodes":[{"id":"L_1","name":"bug"}]},"closingIssuesReferences":{"totalCount":1,"nodes":[{"number":3,"repository":{"databaseId":7001,"nameWithOwner":"acme/widgets"}}]}}}}}"#.to_string()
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

/// An account at the root of an answer is no node the request anchored:
/// a `user` root is refused whole, whoever its login is. A login
/// argument can reach any account, which is why none proves anything.
#[test]
fn a_user_root_is_refused_whatever_its_login() {
    let body = r#"{"data":{"user":{"login":"mallory"}}}"#;
    let (seen, mut d) = answered(body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    assert!(
        matches!(answer, Err(wh::Error::RefusedAfterSend(_))),
        "{answer:?}: the foreign account must be refused"
    );
    assert_eq!(seen.all().len(), 1);
}

/// The instance's owner's account at the root is no node the request
/// anchored: no login proves anything, and a root of `owner` is refused
/// whole, whoever its login is.
#[test]
fn the_owners_account_node_is_refused() {
    let body = r#"{"data":{"owner":{"id":"U_1","login":"acme"}}}"#;
    let why =
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).expect("refused");
    assert!(why.contains("held"), "{why}");
    let (seen, mut d) = answered(body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    assert!(
        matches!(answer, Err(wh::Error::RefusedAfterSend(_))),
        "{answer:?}: the root of no anchor must be refused"
    );
    assert_eq!(seen.all().len(), 1);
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
    let why =
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).expect("refused");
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
        refused_persisted_answer(own_answer().as_bytes(), Some(REPO), Some(&answers())),
        None
    );
}

/// With no repository of the instance to prove against, a persisted
/// answer is held: the check fails closed.
#[test]
fn an_answer_with_no_instance_repository_is_held() {
    let why =
        refused_persisted_answer(own_answer().as_bytes(), None, Some(&answers())).expect("held");
    assert!(why.contains("no repository"), "{why}");
}

/// A persisted read whose reach gives no answers is held whole: without
/// the reach's words no node can be proved, and the cut is closed too.
#[test]
fn a_persisted_answer_of_a_reach_without_answers_is_held() {
    let why = refused_persisted_answer(own_answer().as_bytes(), Some(REPO), None).expect("held");
    assert!(why.contains("held"), "{why}");
    let closer = closer_body(&foreign_closer()).into_bytes();
    assert!(
        matches!(
            checked_persisted_answer(&closer, Some(REPO), None),
            Checked::Refused { .. }
        ),
        "an answer of a reach without answers was cut or passed"
    );
}

/// A root the reach does not name anchors nothing: the instance's own
/// rooted answer is held when its root carries no class in the reach.
#[test]
fn a_root_the_reach_does_not_name_is_held() {
    let mut a = answers();
    a.roots.remove("repository");
    let why = refused_persisted_answer(own_answer().as_bytes(), Some(REPO), Some(&a))
        .expect("a root of no class passed");
    assert!(why.contains("node"), "{why}");
}

/// A reference position the reach does not name gets no stub treatment:
/// the foreign node under it is content, and the answer is refused.
#[test]
fn a_reference_the_reach_does_not_name_walks_as_content() {
    let stub = anchored("parent", &reference_value(&foreign_stub(), false));
    assert_eq!(
        refused_persisted_answer(stub.as_bytes(), Some(REPO), Some(&answers())),
        None,
        "the named stub was held"
    );
    let mut a = answers();
    a.references.retain(|k| k != "parent");
    let why = refused_persisted_answer(stub.as_bytes(), Some(REPO), Some(&a))
        .expect("an unnamed reference passed as a stub");
    assert!(why.contains("cannot be proved"), "{why}");
}

/// A connection carrying its count, its page window and its nodes walks
/// as a connection: the walk reads the window as a key of the
/// connection and nothing else, as the eight list reads of the corpus's
/// subissues answer them. A reach that does not name the window holds
/// the whole read instead. The answer is built from the words of the
/// set the host hands, the window named by the middle word of its
/// connection list, so no provider word is written twice.
#[test]
fn a_connection_of_subissues_with_its_page_window_walks() {
    let a = answers();
    let (count, window, items) = (
        a.connection[0].clone(),
        a.connection[1].clone(),
        a.connection[2].clone(),
    );
    let node = r#"{"number":3,"repository":{"databaseId":7001,"nameWithOwner":"acme/widgets"}}"#;
    let under =
        format!(r#"{{"{count}":1,"{window}":{{"seen":true,"cursor":"abc"}},"{items}":[{node}]}}"#);
    let answer = anchored("subIssues", &under);
    match checked_persisted_answer(answer.as_bytes(), Some(REPO), Some(&a)) {
        Checked::Pass => {}
        other => panic!(
            "the page window held a list read of the corpus: {}",
            checked_kind(&other)
        ),
    }
    let mut b = answers();
    b.connection.retain(|k| *k != window);
    let why = refused_persisted_answer(answer.as_bytes(), Some(REPO), Some(&b))
        .expect("a window the reach does not name passed as a key");
    assert!(why.contains("cannot be proved"), "{why}");
}

/// A rest answer is no persisted read: the same foreign node under a
/// rest route answers as it did before the check, untouched.
#[test]
fn a_rest_answer_is_not_walked() {
    let route = rest("comments.list", "GET", comments(), &[]);
    let table = rest_table(&[route]);
    let t = load(&table, None, &corpus_reach(), Some(REPO)).expect("the table loads");
    let foreign = br#"{"user":{"login":"mallory"},"repository":{"nameWithOwner":"other/things"}}"#;
    let seen = Seen::default();
    let mut d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(t)),
        Box::new(Fixed(seen.clone(), foreign.to_vec(), Vec::new())),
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
            path: comments().to_string(),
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

/// The headers of an answer that reach the adapter: the port's own list
/// and those the vetted entry names to be read, in any case. One that
/// the entry does not name stays with the host, the one it names for the
/// request's id alone among them, and so does one the port never lets
/// through, also where an entry names it. An entry that names none adds
/// none.
#[test]
fn an_answer_gives_the_adapter_the_headers_its_entry_names_and_no_other() {
    let sent = [
        ("ETag", "e"),
        ("X-Budget-Left", "0"),
        ("x-budget-back", "1796083200"),
        ("x-budget-pool", "core"),
        ("x-trace", "t"),
        ("set-cookie", "c"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()));
    let read = |named: Option<&[&str]>| {
        let mut reach = corpus_reach();
        reach.headers.read = named.map(|l| l.iter().map(|w| w.to_string()).collect());
        reach.headers.request_id = Some("x-trace".to_string());
        let table = rest_table(&[rest("comments.list", "GET", comments(), &[])]);
        let t = load(&table, None, &reach, Some(REPO)).expect("the table loads");
        let mut d = Data::with_wire(
            "p",
            "i",
            Vec::new(),
            Some(Arc::new(t)),
            Box::new(Fixed(Seen::default(), b"[]".to_vec(), sent.to_vec())),
            &[],
            Desk::new(limits().renew),
        )
        .expect("the data starts");
        d.enter(Some((&port("comments.list"), &|_: &str| None)), soon());
        let ask = wh::Outbound {
            method: "GET".to_string(),
            path: comments().to_string(),
            body: None,
            ..ask_graphql()
        };
        let answer = wh::Host::request(&mut d, ask).expect("an answer");
        let names = answer.headers.into_iter().map(|(k, _)| k);
        names.collect::<Vec<String>>()
    };
    assert_eq!(read(None), ["ETag"]);
    assert_eq!(
        read(Some(&["x-budget-left", "x-budget-back", "set-cookie"])),
        ["ETag", "X-Budget-Left", "x-budget-back"]
    );
}

/// An entry that names a header the host keeps loads, and the adapter does
/// not get that header: only the port's own and the allowed extra.
#[test]
fn an_entry_naming_a_kept_header_does_not_get_it() {
    let sent = [
        ("ETag", "e"),
        ("X-Budget-Left", "0"),
        ("Proxy-Authenticate", "Basic"),
        ("Content-Location", "/elsewhere"),
        ("Tehas-Upstream-Error", "x"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()));
    let mut reach = corpus_reach();
    reach.headers.read = Some(
        [
            "x-budget-left",
            "proxy-authenticate",
            "content-location",
            "tehas-upstream-error",
        ]
        .map(String::from)
        .to_vec(),
    );
    let table = rest_table(&[rest("comments.list", "GET", comments(), &[])]);
    let t = load(&table, None, &reach, Some(REPO)).expect("the table loads");
    let mut d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(t)),
        Box::new(Fixed(Seen::default(), b"[]".to_vec(), sent.to_vec())),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    d.enter(Some((&port("comments.list"), &|_: &str| None)), soon());
    let ask = wh::Outbound {
        method: "GET".to_string(),
        path: comments().to_string(),
        body: None,
        ..ask_graphql()
    };
    let answer = wh::Host::request(&mut d, ask).expect("an answer");
    let names: Vec<String> = answer.headers.into_iter().map(|(k, _)| k).collect();
    assert_eq!(names, ["ETag", "X-Budget-Left"]);
}

// ---------------------------------------------------- the foreign
// variants: each shape of another repository, refused whole with the
// count reason, or admitted as the class the request proves it by.

/// The repository a foreign identity names, by number and by name alike.
const FOREIGN_ID: &str = r#""repository":{"databaseId":999,"nameWithOwner":"other/things"}"#;

/// The answer of an anchored read: the instance's repository by its
/// number, and one issue of it carrying `under` at the position `key`.
fn anchored(key: &str, under: &str) -> String {
    format!(
        r#"{{"data":{{"repository":{{"databaseId":7001,"issue":{{"number":7,"{key}":{under}}}}}}}}}"#
    )
}

/// Every reference position of the corpus, each with whether it answers
/// as a connection of nodes.
const REFERENCE_POSITIONS: [(&str, bool); 9] = [
    ("closingIssuesReferences", true),
    ("closers", true),
    ("closedByPullRequestsReferences", true),
    ("blockedBy", true),
    ("subIssues", true),
    ("parent", false),
    ("source", false),
    ("closer", false),
    ("blockingIssue", false),
];

/// The positions whose answer carries the content of another
/// repository's pull request: a foreign node there refuses the whole
/// answer.
const CONTENT_POSITIONS: [&str; 2] = ["closedByPullRequestsReferences", "closers"];

/// The identity of another repository, the coordinates alone.
fn foreign_identity() -> String {
    FOREIGN_ID.to_string()
}

/// The node of another repository as a stub alone: coordinates of the
/// reference keys' stub shape.
fn foreign_stub() -> String {
    format!(
        r#"{{"__typename":"Issue","number":5,"state":"OPEN","url":"https://github.com/other/things/issues/5",{}}}"#,
        foreign_identity()
    )
}

/// The node of another repository with content beside its coordinates:
/// a title of its own, and an author.
fn foreign_content() -> String {
    format!(
        r#"{{"__typename":"PullRequest","number":5,"title":"a foreign one","state":"OPEN","author":{{"__typename":"User","login":"mallory","databaseId":12}},"merged":true,"url":"https://github.com/other/things/pull/5",{}}}"#,
        foreign_identity()
    )
}

/// The value a reference position answers: a connection of one node
/// `node`, or the node itself where the position is no connection.
fn reference_value(node: &str, connection: bool) -> String {
    if connection {
        format!(r#"{{"totalCount":1,"nodes":[{node}]}}"#)
    } else {
        node.to_string()
    }
}

/// A foreign stub passes at every reference position: the frozen port
/// carries the coordinates of a reference another repository made, and
/// the adapter cannot choose them.
#[test]
fn a_foreign_stub_passes_at_every_reference_position() {
    for (key, connection) in REFERENCE_POSITIONS {
        let body = anchored(key, &reference_value(&foreign_stub(), connection));
        assert_eq!(
            refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())),
            None,
            "{key}: the foreign stub was held"
        );
    }
}

/// A foreign node with content is refused by the check at every
/// content position: a node of another repository that arrives with
/// content counts as unproven wherever the request reaches it. At the
/// closing positions the host then cuts what it can, which the laws
/// below pin; a foreign node that carries objects or lists of its own at
/// another position still holds the whole answer.
#[test]
fn a_foreign_node_at_a_content_position_is_refused() {
    for key in CONTENT_POSITIONS {
        let body = anchored(key, &reference_value(&foreign_content(), true));
        let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
            .unwrap_or_else(|| panic!("{key}: the foreign content passed"));
        assert!(why.contains("1 node"), "{why}");
    }
    let body = anchored("blockedBy", &reference_value(&foreign_content(), true));
    assert!(
        matches!(
            checked_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())),
            Checked::Refused { .. }
        ),
        "content under a plain reference was passed"
    );
}

/// A foreign stub carrying a title is no stub: content under the stub
/// keys is unproven, wherever the reference sits. A coordinate carries
/// a scalar alone, so a stub key of an object or an array of its own is
/// content too, under its own name or under a second identity key.
#[test]
fn a_foreign_stub_carrying_a_title_is_refused() {
    for (key, connection) in REFERENCE_POSITIONS {
        let node = format!(
            r#"{{"number":5,"title":"not a stub",{}}}"#,
            foreign_identity()
        );
        let body = anchored(key, &reference_value(&node, connection));
        let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
            .unwrap_or_else(|| panic!("{key}: the titled stub passed"));
        assert!(why.contains("cannot be proved"), "{key}: {why}");
    }
    let node = format!(
        r#"{{"number":{{"title":"SECRET"}},{}}}"#,
        foreign_identity()
    );
    let body = anchored("parent", &node);
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
        .unwrap_or_else(|| panic!("a coordinate of an object passed"));
    assert!(why.contains("cannot be proved"), "{why}");
    let node = format!(
        r#"{{"number":3,{},"baseRepository":{{"databaseId":999,"description":"SECRET"}}}}"#,
        foreign_identity()
    );
    let body = anchored("parent", &node);
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
        .unwrap_or_else(|| panic!("content under a second identity key passed"));
    assert!(why.contains("cannot be proved"), "{why}");
    let node = format!(r#"{{"number":5,"url":["x"],{}}}"#, foreign_identity());
    let body = anchored("parent", &node);
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
        .unwrap_or_else(|| panic!("a coordinate of an array passed"));
    assert!(why.contains("cannot be proved"), "{why}");
    let node = r#"{"__typename":"Issue","number":5,"state":{"nameWithOwner":"other/things"}}"#;
    let body = anchored("parent", node);
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
        .unwrap_or_else(|| panic!("a stub coordinate of no identity carrying an object passed"));
    assert!(why.contains("cannot be proved"), "{why}");
}

/// The field of a ticket that may hold a count.
const SUMMARY: &str = "issueDependenciesSummary";

/// What the host does with `body`: `None` where it hands it on as it came,
/// the cut body, or the reason it is held for.
fn done(body: &str) -> Result<Option<String>, String> {
    match checked_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())) {
        Checked::Pass => Ok(None),
        Checked::Cut { body, .. } => Ok(Some(String::from_utf8(body).expect("text"))),
        Checked::Refused { why } => Err(why),
    }
}

/// A whole number of 0 or more passes under the one field that may hold a
/// count, beside the list it counts, and the answer keeps every byte.
#[test]
fn a_count_of_zero_or_more_passes_in_the_field_that_holds_one() {
    for n in ["0", "1", "7", "18446744073709551615"] {
        let count = format!(r#"{{"blockedBy":{n}}},"blockedBy":{{"totalCount":0,"nodes":[]}}"#);
        assert_eq!(done(&anchored(SUMMARY, &count)), Ok(None), "{n}");
    }
}

/// The host has one field for a count. A second word here lets a number
/// through at one more place.
#[test]
fn the_host_knows_one_field_that_may_hold_a_count() {
    assert_eq!(answers().linked, [SUMMARY]);
    assert_eq!(super::COUNTED, "blockedBy");
}

/// What is not plainly one whole number of 0 or more holds the answer, and
/// so does a number anywhere but in that one field of a proven object.
#[test]
fn what_is_no_plain_count_in_its_own_field_is_held() {
    // Under the field itself.
    for under in [
        // Not a number, or not a whole one of 0 or more as it is written.
        r#"{"blockedBy":"3"}"#,
        r#"{"blockedBy":true}"#,
        r#"{"blockedBy":-1}"#,
        r#"{"blockedBy":-0}"#,
        r#"{"blockedBy":1.5}"#,
        r#"{"blockedBy":1.0}"#,
        r#"{"blockedBy":1e3}"#,
        // One past the widest number the reader keeps.
        r#"{"blockedBy":18446744073709551616}"#,
        r#"{"blockedBy":{"title":"SECRET"}}"#,
        r#"{"blockedBy":[]}"#,
        r#"{"blockedBy":[3]}"#,
        // One key more on either side, and the key twice.
        r#"{"blockedBy":3,"title":"SECRET"}"#,
        r#"{"totalBlockedBy":3,"blockedBy":3}"#,
        r#"{"blockedBy":3,"blockedBy":3}"#,
        // The count in a list, and one level too deep.
        r#"[{"blockedBy":3}]"#,
        r#"{"issueDependenciesSummary":{"blockedBy":"3"}}"#,
        r#"{"blocking":{"blockedBy":3}}"#,
    ] {
        assert!(done(&anchored(SUMMARY, under)).is_err(), "{under}");
    }
    // The field twice: each is read by itself, so one that is none holds.
    let twice = r#"{"blockedBy":3},"issueDependenciesSummary":{"blockedBy":"3"}"#;
    assert!(done(&anchored(SUMMARY, twice)).is_err());
    // A bare number at a reference position, and the same shape under any
    // other field.
    for (key, _) in REFERENCE_POSITIONS {
        assert!(done(&anchored(key, "3")).is_err(), "{key}");
        let other = anchored(SUMMARY, &format!(r#"{{"{key}":3}}"#));
        assert_eq!(done(&other).is_ok(), key == "blockedBy", "{key}");
    }
    for key in ["subIssuesSummary", "blocking", "issue", "milestone"] {
        let body = anchored(key, r#"{"blockedBy":3}"#);
        assert!(done(&body).is_err(), "{key}");
    }
    // Where the object around it is not proven the instance's: a foreign
    // node, a node of no repository, and a root the request has no word for.
    let count = r#""issueDependenciesSummary":{"blockedBy":3}"#;
    for node in [
        format!(r#"{{"number":5,{count},{FOREIGN_ID}}}"#),
        format!(r#"{{"number":5,{count}}}"#),
    ] {
        for key in ["parent", "blockingIssue"] {
            assert!(done(&anchored(key, &node)).is_err(), "{key}: {node}");
        }
    }
    for root in ["other", "viewer", "nodes"] {
        let body = format!(r#"{{"data":{{"{root}":{{{count}}}}}}}"#);
        assert!(done(&body).is_err(), "{root}");
    }
}

/// The count stays where a foreign node beside it is cut, the cut body
/// passes the check once more, and a foreign node loses a count of its own.
#[test]
fn a_count_stays_beside_a_foreign_node_that_is_cut() {
    let body = |node: &str| {
        let count = format!(r#"{{"blockedBy":2}},"blockedBy":{{"totalCount":1,"nodes":[{node}]}}"#);
        anchored(SUMMARY, &count)
    };
    let titled = format!(r#"{{"number":5,"title":"SECRET",{FOREIGN_ID}}}"#);
    let stub = format!(r#"{{"number":5,{FOREIGN_ID}}}"#);
    assert_eq!(done(&body(&titled)), Ok(Some(body(&stub))));
    assert_eq!(done(&body(&stub)), Ok(None));
    let closer = |more: &str| {
        let list = format!(r#"{{"nodes":[{{"number":5{more},{FOREIGN_ID}}}]}}"#);
        anchored("closers", &list)
    };
    let own = r#","issueDependenciesSummary":{"blockedBy":2}"#;
    assert_eq!(done(&closer(own)), Ok(Some(closer(""))));
}

/// An identity of the instance's own number with another name is still
/// the instance's: the number of this answer's root proves it, and the
/// content of its own node passes with it.
#[test]
fn an_own_database_id_with_another_name_passes() {
    let identity = r#""repository":{"databaseId":7001,"nameWithOwner":"old-name/things"}"#;
    for (key, connection) in REFERENCE_POSITIONS {
        let node = format!(r#"{{"number":5,"title":"a title",{identity}}}"#);
        let body = anchored(key, &reference_value(&node, connection));
        assert_eq!(
            refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())),
            None,
            "{key}: the own number was held: {body}"
        );
    }
}

/// An identity of another number with the instance's own name is not
/// the instance's: the root's number decides, and content under another
/// repository's number is refused whole.
#[test]
fn a_foreign_database_id_with_the_own_name_is_refused() {
    let identity = r#""repository":{"databaseId":999,"nameWithOwner":"acme/widgets"}"#;
    for (key, connection) in REFERENCE_POSITIONS {
        let node = format!(r#"{{"number":5,"title":"a title",{identity}}}"#);
        let body = anchored(key, &reference_value(&node, connection));
        assert!(
            refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
            "{key}: the other number passed"
        );
    }
}

/// A `repository` of another repository, or a `nameWithOwner` of
/// another repository, met under an anchored node, is refused: it is a
/// node no edge of the instance reaches.
#[test]
fn a_foreign_identity_injected_at_an_own_position_is_refused() {
    let body = format!(
        r#"{{"data":{{"repository":{{"databaseId":7001,"issue":{{"number":7,{FOREIGN_ID}}}}}}}}}"#
    );
    assert!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
        "repository"
    );
    let body = r#"{"data":{"repository":{"databaseId":7001,"issue":{"number":7,"nameWithOwner":"other/things"}}}}"#;
    assert!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
        "nameWithOwner"
    );
}

/// A root the corpus has no operation of is refused whole, whoever the
/// node under it is: only the request's anchors prove a root, and a
/// `user`, an `organization`, an `owner`, a `node` or a
/// `repositoryOwner` is none of them, even of the instance's own owner.
#[test]
fn a_root_of_no_anchor_is_refused() {
    for key in ["user", "organization", "owner", "node", "repositoryOwner"] {
        let body = format!(r#"{{"data":{{{ROOT},"{key}":{{"id":"U_1","login":"acme"}}}}}}"#);
        let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
            .unwrap_or_else(|| panic!("root {key} passed"));
        assert!(why.contains("1 node"), "{key}: {why}");
    }
}

/// An item of `nodes(ids:)` is refused whoever it is: the ids come from
/// the adapter, and no request anchored them. An issue comment of the
/// instance's own making, a node of nothing but its typename that leaks
/// an id's existence, and an item of its own account alike are held, and
/// a list of none resolved passes.
#[test]
fn an_item_of_nodes_is_refused_and_null_passes() {
    let body = r#"{"data":{"repository":{"databaseId":7001},"nodes":[{"__typename":"IssueComment","id":"IC_1","body":"mine"}]}}"#;
    let why =
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).expect("refused");
    assert!(why.contains("1 node"), "{why}");
    let body = r#"{"data":{"nodes":[{"__typename":"Repository"}]}}"#;
    assert!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
        "a typename of nothing else passes"
    );
    let body =
        r#"{"data":{"nodes":[null,null]},"errors":[{"message":"Could not resolve to a node"}]}"#;
    assert_eq!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())),
        None,
        "none resolved passes"
    );
}

/// The viewer passes as the credential's own account, which no argument
/// reaches: its login and number alone. Anything it carries beyond
/// them, a list of its repositories or an id of its own, is refused.
#[test]
fn the_viewer_passes_alone_and_is_refused_with_more() {
    let body = r#"{"data":{"repository":{"databaseId":7001},"viewer":{"__typename":"Bot","login":"tehas-bot[bot]","databaseId":900}}}"#;
    assert_eq!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())),
        None,
        "the viewer was held"
    );
    let body = r#"{"data":{"viewer":{"login":"tehas-bot","repositories":{"nodes":[{"nameWithOwner":"other/things"}]}}}}"#;
    assert!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
        "the viewer of repositories passed"
    );
    let body = r#"{"data":{"viewer":{"id":"U_1","login":"tehas-bot","databaseId":900}}}"#;
    assert!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
        "the viewer of an id passed"
    );
}

/// An account of the instance's own content carries its typename,
/// login, number and date alone, each of them a scalar: an id of its
/// own, an object beside it, or an object or an array in the place of
/// one of those keys, is refused.
#[test]
fn an_account_of_more_than_its_login_is_refused() {
    let body = r#"{"data":{"repository":{"databaseId":7001,"issue":{"number":7,"author":{"__typename":"User","login":"someone","databaseId":901,"id":"U_9"}}}}}"#;
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
        .unwrap_or_else(|| panic!("an account of an id passed"));
    assert!(why.contains("cannot be proved"), "{why}");
    let body = r#"{"data":{"repository":{"databaseId":7001,"issue":{"number":7,"editor":{"login":"someone","editors":{"nodes":[{"login":"other"}]}}}}}}"#;
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
        .unwrap_or_else(|| panic!("an account of a nested object passed"));
    assert!(why.contains("cannot be proved"), "{why}");
    let body = r#"{"data":{"repository":{"databaseId":7001,"pullRequest":{"author":{"login":{"nameWithOwner":"other/private","body":"x"}}}}}}"#;
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
        .unwrap_or_else(|| panic!("an account whose login is an object passed"));
    assert!(why.contains("cannot be proved"), "{why}");
    let body = r#"{"data":{"repository":{"databaseId":7001,"issue":{"number":7,"mergedBy":{"login":"someone","date":[{"id":"R_9","nameWithOwner":"other/secret"}]}}}}}"#;
    let why = refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
        .unwrap_or_else(|| panic!("an account whose date is an array passed"));
    assert!(why.contains("cannot be proved"), "{why}");
}

/// Two shapes an earlier proof let through, refused whole: a `user`
/// root of the owner's own login reaching a list of repositories by
/// id, and a `node` root named for the instance with the owner's login
/// beside it. The instance's own words prove no root the request did
/// not anchor: neither name proves anything.
#[test]
fn the_owners_own_names_prove_no_root() {
    let body = r#"{"data":{"user":{"login":"acme","repositories":{"nodes":[{"id":"R_9","nameWithOwner":"other/things"}]}}}}"#;
    assert!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
        "the owner's login proved a root it cannot reach"
    );
    let body = r#"{"data":{"node":{"id":"R_9","name":"widgets","owner":{"login":"acme"}}}}"#;
    assert!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
        "a login beside a name proved a root it cannot reach"
    );
}

/// A mutation shape is no read's answer: the payload of no anchor is
/// refused whole, however own its nodes read.
#[test]
fn a_mutation_shape_is_refused() {
    let body = r#"{"data":{"addComment":{"clientMutationId":"1","issue":{"number":7}}}}"#;
    let why =
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).expect("refused");
    assert!(why.contains("1 node"), "{why}");
}

/// The reason names the count alone: an answer of two nodes the check
/// cannot prove names two, and no id value and no name of another
/// repository appears in it.
#[test]
fn the_reason_names_the_count_only() {
    let body = r#"{"data":{"user":{"id":"U_secretive","login":"mallory"},"organization":{"databaseId":42,"nameWithOwner":"other/things"}}}"#;
    let why =
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).expect("refused");
    assert!(why.contains("2 nodes"), "{why}");
    for word in ["U_secretive", "mallory", "other/things", "42"] {
        assert!(!why.contains(word), "the reason names {word}: {why}");
    }
}

/// A search answer's references compare by name, apart from ASCII case:
/// a parent of the instance's repository in another case is its own,
/// and one of another repository is refused.
#[test]
fn search_references_compare_by_name_apart_from_case() {
    let body = r#"{"data":{"search":{"nodes":[{"number":7,"parent":{"number":3,"repository":{"nameWithOwner":"ACME/WIDGETS"}}}]}}}"#;
    assert_eq!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())),
        None,
        "the own name in another case was held"
    );
    let body = r#"{"data":{"search":{"nodes":[{"number":7,"parent":{"number":3,"title":"a foreign one","repository":{"nameWithOwner":"other/things"}}}]}}}"#;
    assert!(
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())).is_some(),
        "the foreign search reference passed"
    );
}

/// After the host refuses an answer, the gate's record of the request
/// says refused after it was sent: the adapter was given the refusal,
/// and the record tells the operator so. The refusal reuses `secret`,
/// which the port words as an answer that holds a secret the host
/// keeps; the host reuses it for any answer it holds back.
#[test]
fn after_a_refusal_the_gate_record_says_refused() {
    let body = r#"{"data":{"user":{"login":"mallory"}}}"#;
    let (_seen, mut d) = answered(body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql());
    assert!(
        matches!(answer, Err(wh::Error::RefusedAfterSend(_))),
        "{answer:?}"
    );
    let records = d.gate.records();
    let last = records.last().expect("the request is recorded");
    assert_eq!(
        last.decision,
        Decision::RefusedAfterSend(wh::Rule::Secret),
        "the record still says the answer came"
    );
}

// ------------------------------------------------------------ the cut
//
// The closer laws: what the host cuts, what it keeps, and what it
// refuses whole when the cut cannot prove the answer.

/// The node of another repository as a closing pull request of an
/// instance issue arrives: its coordinates beside its content, a
/// title, a body, an author and a label, none of which passes the cut.
fn foreign_closer() -> String {
    r#"{"__typename":"PullRequest","number":5,"state":"OPEN","merged":false,"url":"https://github.com/other/things/pull/5","repository":{"databaseId":999,"nameWithOwner":"other/things"},"title":"a foreign title","bodyText":"the body of a foreign one","author":{"__typename":"User","login":"mallory","databaseId":12},"labels":{"totalCount":1,"nodes":[{"name":"secret-label"}]},"additions":3}"#.to_string()
}

/// The answer of an anchored read whose issue is closed by the nodes
/// `node` under `closedByPullRequestsReferences`.
fn closer_body(node: &str) -> String {
    anchored(
        "closedByPullRequestsReferences",
        &reference_value(node, true),
    )
}

/// Whether `hay` holds `needle` anywhere.
fn holds(hay: &[u8], needle: &str) -> bool {
    let needle = needle.as_bytes();
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// What a check returned, in words and without its bytes: the shape
/// carries an answer's body, and no failure text may print it.
fn checked_kind(checked: &Checked) -> &'static str {
    match checked {
        Checked::Pass => "a pass",
        Checked::Cut { .. } => "a cut",
        Checked::Refused { .. } => "a refusal",
    }
}

/// The count a held reason names, where it names one.
fn held_count(why: &str) -> Option<usize> {
    why.strip_prefix("the answer of a persisted read is held: ")?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// The content a closer arrives with and the cut must leave none of.
const CLOSER_CONTENT: [&str; 9] = [
    "\"title\"",
    "a foreign title",
    "\"bodyText\"",
    "the body of a foreign one",
    "\"author\"",
    "mallory",
    "\"labels\"",
    "secret-label",
    "\"additions\"",
];

/// An own closer passes the whole read unchanged: the request proved
/// the instance's, and its content is the answer's own.
#[test]
fn an_own_closer_with_content_passes_whole() {
    let node = r#"{"__typename":"PullRequest","number":5,"state":"OPEN","title":"an own title","author":{"__typename":"User","login":"someone","databaseId":901},"labels":{"totalCount":1,"nodes":[{"name":"bug"}]},"repository":{"databaseId":7001,"nameWithOwner":"acme/widgets"}}"#;
    let body = closer_body(node).into_bytes();
    assert_eq!(
        refused_persisted_answer(&body, Some(REPO), Some(&answers())),
        None,
        "the own closer was held"
    );
    let (_seen, mut d) = answered(&body);
    enter(&mut d);
    match wh::Host::request(&mut d, ask_graphql()) {
        Ok(a) => assert_eq!(a.body, body, "the own closer was cut"),
        Err(why) => panic!("the own closer was refused: {why:?}"),
    }
}

/// A foreign closer with content is cut to its coordinates: the answer
/// passes with the kept entries as they lay in the answer, and no byte
/// of a dropped key or of a dropped value is in it.
#[test]
fn a_foreign_closer_with_content_is_cut_to_its_coordinates() {
    let original = closer_body(&foreign_closer()).into_bytes();
    assert!(
        refused_persisted_answer(&original, Some(REPO), Some(&answers())).is_some(),
        "the closer no longer refuses the check"
    );
    match checked_persisted_answer(&original, Some(REPO), Some(&answers())) {
        Checked::Cut { body, cut, .. } => {
            assert_eq!(cut, 1, "one closer was looked for");
            assert_ne!(body, original, "the answer passed uncut");
            for dropped in CLOSER_CONTENT {
                assert!(!holds(&body, dropped), "the cut body holds {dropped}");
            }
            assert!(
                holds(
                    &body,
                    r#"{"__typename":"PullRequest","number":5,"state":"OPEN","merged":false,"url":"https://github.com/other/things/pull/5","repository":{"databaseId":999,"nameWithOwner":"other/things"}}"#
                ),
                "the kept coordinates are not the input's: {}",
                String::from_utf8_lossy(&body)
            );
            serde_json::from_slice::<Value>(&body).expect("the cut body is no JSON");
            let (_seen, mut d) = answered(&original);
            enter(&mut d);
            match wh::Host::request(&mut d, ask_graphql()) {
                Ok(a) => assert_eq!(a.body, body, "the host cut another way than the check"),
                Err(why) => panic!("the cut answer was refused: {why:?}"),
            }
        }
        other => panic!("the foreign closer was not cut: {}", checked_kind(&other)),
    }
}

/// A closer whose repository is not known arrives with its identity
/// null: it is foreign for the cut, it is cut like one, and its null
/// stands where its coordinates give the repository.
#[test]
fn a_closer_of_no_known_repository_is_cut_and_keeps_its_null() {
    let node = r#"{"__typename":"PullRequest","number":6,"state":"MERGED","merged":true,"url":"https://github.com/gone/things/pull/6","baseRepository":null,"title":"a foreign title","author":{"__typename":"User","login":"mallory","databaseId":12},"labels":{"totalCount":1,"nodes":[{"name":"secret-label"}]}}"#;
    let original = closer_body(node).into_bytes();
    assert!(
        refused_persisted_answer(&original, Some(REPO), Some(&answers())).is_some(),
        "the null-base closer no longer refuses the check"
    );
    match checked_persisted_answer(&original, Some(REPO), Some(&answers())) {
        Checked::Cut { body, cut, .. } => {
            assert_eq!(cut, 1);
            for dropped in CLOSER_CONTENT {
                assert!(!holds(&body, dropped), "the cut body holds {dropped}");
            }
            assert!(
                holds(
                    &body,
                    r#"{"__typename":"PullRequest","number":6,"state":"MERGED","merged":true,"url":"https://github.com/gone/things/pull/6","baseRepository":null}"#
                ),
                "the cut lost the null identity: {}",
                String::from_utf8_lossy(&body)
            );
            assert_eq!(
                refused_persisted_answer(&body, Some(REPO), Some(&answers())),
                None
            );
            serde_json::from_slice::<Value>(&body).expect("the cut body is no JSON");
        }
        other => panic!("the null-base closer was not cut: {}", checked_kind(&other)),
    }
}

/// The identity of a cut closer keeps its number and name, each a
/// scalar, and nothing else of the object it arrived in.
#[test]
fn a_cut_closer_identity_keeps_only_its_number_and_name() {
    let node = r#"{"number":5,"state":"OPEN","url":"https://github.com/other/things/pull/5","repository":{"databaseId":999,"nameWithOwner":"other/things","description":"a foreign description","watchers":{"totalCount":2}},"title":"a foreign title"}"#;
    let original = closer_body(node).into_bytes();
    match checked_persisted_answer(&original, Some(REPO), Some(&answers())) {
        Checked::Cut { body, cut, .. } => {
            assert_eq!(cut, 1);
            assert!(
                holds(
                    &body,
                    r#"{"number":5,"state":"OPEN","url":"https://github.com/other/things/pull/5","repository":{"databaseId":999,"nameWithOwner":"other/things"}}"#
                ),
                "the identity was not reduced to its scalars: {}",
                String::from_utf8_lossy(&body)
            );
            for dropped in ["description", "watchers", "a foreign description"] {
                assert!(!holds(&body, dropped), "the cut body holds {dropped}");
            }
            serde_json::from_slice::<Value>(&body).expect("the cut body is no JSON");
        }
        other => panic!("the closer was not cut: {}", checked_kind(&other)),
    }
}

/// A stub key carrying an object or an array is no closer's
/// coordinate: the node is refused whole, as it was before the cut.
#[test]
fn a_closer_stub_key_carrying_an_object_is_refused_whole() {
    for value in [r#"{"x":1}"#, r#"["OPEN"]"#] {
        let node = format!(
            r#"{{"number":5,"state":"OPEN","url":{value},"title":"a foreign title",{FOREIGN_ID}}}"#
        );
        let body = closer_body(&node).into_bytes();
        assert!(
            refused_persisted_answer(&body, Some(REPO), Some(&answers())).is_some(),
            "a stub key of no scalar no longer refuses the check"
        );
        assert!(
            matches!(
                checked_persisted_answer(&body, Some(REPO), Some(&answers())),
                Checked::Refused { .. }
            ),
            "the cut passed a closer of a stub key carrying {value}"
        );
    }
}

/// A node with two identities is refused whole: the cut of one closer
/// keeps one identity, and a node that names two is no closer cut.
#[test]
fn a_closer_with_two_identities_is_refused_whole() {
    let node = r#"{"number":5,"state":"OPEN","title":"a foreign title","repository":{"databaseId":999,"nameWithOwner":"other/things"},"baseRepository":{"databaseId":998,"nameWithOwner":"other/thing"}}"#;
    let body = closer_body(node).into_bytes();
    assert!(refused_persisted_answer(&body, Some(REPO), Some(&answers())).is_some());
    assert!(
        matches!(
            checked_persisted_answer(&body, Some(REPO), Some(&answers())),
            Checked::Refused { .. }
        ),
        "the cut passed a closer of two identities"
    );
}

/// An own pull request's `closers` may list another repository's issue
/// with the pull requests that close it: the issue is cut to its
/// coordinates, and what it listed goes with it.
#[test]
fn an_issue_of_another_repository_under_closers_is_cut_to_its_coordinates() {
    let issue = r#"{"number":3,"repository":{"databaseId":999,"nameWithOwner":"other/things"},"closedByPullRequestsReferences":{"totalCount":1,"nodes":[{"number":9,"title":"a foreign title","baseRepository":{"databaseId":999,"nameWithOwner":"other/things"}}]}}"#;
    let body = anchored("closers", &reference_value(issue, true)).into_bytes();
    let stub = format!(r#"{{"number":3,{FOREIGN_ID}}}"#);
    assert_eq!(
        cut_once(&body),
        anchored("closers", &reference_value(&stub, true))
    );
}

/// The body the host hands on where it cuts one node of `body`.
fn cut_once(body: &[u8]) -> String {
    match checked_persisted_answer(body, Some(REPO), Some(&answers())) {
        Checked::Cut { body, cut: 1, .. } => String::from_utf8(body).expect("the cut body is text"),
        other => panic!("not one cut: {}", checked_kind(&other)),
    }
}

/// A pull request of another repository that closed an issue of ours is
/// cut under `closers` as it is at the closing position, also where its
/// repository is null: every byte but its content stays, our own closer
/// beside it whole.
#[test]
fn a_foreign_closer_under_closers_is_cut_and_our_own_stays_whole() {
    let ours = r#"{"number":6,"title":"ours","author":{"login":"someone"},"baseRepository":{"databaseId":7001,"nameWithOwner":"acme/widgets"}}"#;
    let content = r#","title":"a foreign title","author":{"login":"mallory"},"labels":{"nodes":[{"name":"secret-label"}]}"#;
    for id in [
        "null",
        r#"{"databaseId":999,"nameWithOwner":"other/things"}"#,
    ] {
        let under = |content: &str| {
            let theirs = format!(r#"{{"baseRepository":{id},"number":5{content}}}"#);
            anchored(
                "closers",
                &format!(r#"{{"totalCount":2,"nodes":[{theirs},{ours}]}}"#),
            )
        };
        let original = under(content).into_bytes();
        assert_eq!(cut_once(&original), under(""), "{id}");
        let (_seen, mut d) = answered(&original);
        enter(&mut d);
        match wh::Host::request(&mut d, ask_graphql()) {
            Ok(a) => assert_eq!(String::from_utf8_lossy(&a.body), under(""), "{id}"),
            Err(why) => panic!("{id}: the answer was held: {why:?}"),
        }
    }
}

/// A node that claims two owners holds the whole answer at every
/// reference position, with content and without: our identity beside
/// another in either order, two other repositories, a number or a name
/// given twice, and our name under another number.
#[test]
fn a_node_that_claims_two_owners_is_held_at_every_position() {
    let own = r#"{"databaseId":7001,"nameWithOwner":"acme/widgets"}"#;
    const THIRD: &str = r#"{"databaseId":998,"nameWithOwner":"else/where"}"#;
    for claim in [
        format!(r#"{FOREIGN_ID},"baseRepository":{own}"#),
        format!(r#""baseRepository":{own},{FOREIGN_ID}"#),
        format!(r#"{FOREIGN_ID},"repository":{own}"#),
        format!(r#"{FOREIGN_ID},"baseRepository":{THIRD}"#),
        format!(r#""baseRepository":null,"repository":{own}"#),
        r#""repository":{"databaseId":999,"databaseId":7001,"nameWithOwner":"other/things"}"#
            .to_string(),
        r#""repository":{"databaseId":7001,"databaseId":999,"nameWithOwner":"acme/widgets"}"#
            .to_string(),
        r#""repository":{"databaseId":999,"nameWithOwner":"other/things","nameWithOwner":"acme/widgets"}"#
            .to_string(),
        r#""repository":{"databaseId":999,"nameWithOwner":"Acme/Widgets"}"#.to_string(),
    ] {
        for (key, connection) in REFERENCE_POSITIONS {
            for content in ["", r#","title":"a title""#] {
                let node = format!(r#"{{"number":5,{claim}{content}}}"#);
                let body = anchored(key, &reference_value(&node, connection));
                assert!(held_whole(body.as_bytes()), "{key}: {node}");
            }
        }
    }
}

/// The self check: where the cut leaves a node the check cannot prove,
/// the whole answer is refused as today. Here the cuttable closer is
/// one node and a foreign identity the request anchored nowhere is the
/// other: cutting the closer cannot prove the other, and the page
/// goes, with the count the check named on its own.
#[test]
fn a_cut_answer_that_still_holds_an_unproven_node_is_refused() {
    let under = format!(
        r#"{{"number":7,"closedByPullRequestsReferences":{},"repository":{{"databaseId":999,"nameWithOwner":"other/things"}}}}"#,
        reference_value(&foreign_closer(), true)
    );
    let body = format!(r#"{{"data":{{"repository":{{"databaseId":7001,"issue":{under}}}}}}}"#)
        .into_bytes();
    let why = refused_persisted_answer(&body, Some(REPO), Some(&answers())).expect("refused");
    assert!(why.contains("2 nodes"), "{why}");
    match checked_persisted_answer(&body, Some(REPO), Some(&answers())) {
        Checked::Refused { why } => assert!(why.contains("2 nodes"), "{why}"),
        other => panic!(
            "an answer that still held an unproven node was passed: {}",
            checked_kind(&other)
        ),
    }
}

/// The cut takes only the closers the check refuses: a clean foreign
/// stub beside a closer with content is no node the check holds, keeps
/// every byte it came with, and the count the cut reports is the count
/// the check named on its own.
#[test]
fn a_clean_foreign_stub_beside_a_cut_closer_passes_byte_equal() {
    let stub = r#"{"__typename":"PullRequest","number":8,"state":"CLOSED","merged":true,"url":"https://github.com/other/things/pull/8","repository":{"databaseId":998,"nameWithOwner":"other/things"}}"#;
    let under = format!(
        r#"{{"totalCount":2,"nodes":[{},{}]}}"#,
        foreign_closer(),
        stub
    );
    let original = anchored("closedByPullRequestsReferences", &under).into_bytes();
    let why = refused_persisted_answer(&original, Some(REPO), Some(&answers()))
        .expect("the closer with content refuses the check");
    match checked_persisted_answer(&original, Some(REPO), Some(&answers())) {
        Checked::Cut { body, cut, .. } => {
            assert_eq!(cut, 1, "only the closer with content was cut");
            assert_eq!(
                held_count(&why),
                Some(cut),
                "the cut count is not the check's: {why}"
            );
            assert!(
                holds(&body, stub),
                "the clean stub did not keep its bytes: {}",
                String::from_utf8_lossy(&body)
            );
            for dropped in CLOSER_CONTENT {
                assert!(!holds(&body, dropped), "the cut body holds {dropped}");
            }
            serde_json::from_slice::<Value>(&body).expect("the cut body is no JSON");
        }
        other => panic!("the closer was not cut: {}", checked_kind(&other)),
    }
}

/// A clean stub of a repository that is not known is no node the check
/// holds either: pretty printed, its whitespace stands as it came, and
/// only the closer with content is cut.
#[test]
fn a_pretty_printed_clean_stub_of_a_null_repository_keeps_its_bytes() {
    let stub = "{\n    \"__typename\" : \"PullRequest\",\n    \"number\" : 9,\n    \"state\" : \"OPEN\",\n    \"url\" : \"https://github.com/other/things/pull/9\",\n    \"baseRepository\" : null\n}";
    let under = format!(
        r#"{{"totalCount":2,"nodes":[{},{}]}}"#,
        foreign_closer(),
        stub
    );
    let original = anchored("closedByPullRequestsReferences", &under).into_bytes();
    let why = refused_persisted_answer(&original, Some(REPO), Some(&answers()))
        .expect("the closer with content refuses the check");
    match checked_persisted_answer(&original, Some(REPO), Some(&answers())) {
        Checked::Cut { body, cut, .. } => {
            assert_eq!(cut, 1, "only the closer with content was cut");
            assert_eq!(
                held_count(&why),
                Some(cut),
                "the cut count is not the check's: {why}"
            );
            assert!(
                holds(&body, stub),
                "the pretty printed stub did not keep its bytes: {}",
                String::from_utf8_lossy(&body)
            );
            serde_json::from_slice::<Value>(&body).expect("the cut body is no JSON");
        }
        other => panic!("the closer was not cut: {}", checked_kind(&other)),
    }
}

/// The search for a key that came twice runs once over the node's
/// keys: a foreign closer with fifty thousand distinct keys is
/// settled, cut or refused, well inside two seconds of processor time
/// even of a debug build.
#[test]
fn a_closer_of_fifty_thousand_keys_is_settled_within_two_seconds() {
    let mut keys = String::new();
    for i in 0..50_000 {
        keys.push_str(&format!("\"k{i}\":{i},"));
    }
    let node = format!(r#"{{"number":5,{keys}"title":"a foreign title",{FOREIGN_ID}}}"#);
    let body = closer_body(&node).into_bytes();
    let at = processor_time();
    let checked = checked_persisted_answer(&body, Some(REPO), Some(&answers()));
    let took = processor_time() - at;
    assert!(
        matches!(checked, Checked::Cut { .. } | Checked::Refused { .. }),
        "the foreign closer passed: {}",
        checked_kind(&checked)
    );
    assert!(
        took.as_secs() < 2,
        "the cut took {} ms over fifty thousand keys",
        took.as_millis()
    );
}

/// A cut answer rides the headers the origin sent: a `content-length`
/// names the body the cut hands on, kept in the case the origin sent
/// it, and the other headers stand. Where none came, none is added.
#[test]
fn the_cut_answer_names_the_length_of_the_body_it_hands_on() {
    let original = closer_body(&foreign_closer()).into_bytes();
    let cut_body = match checked_persisted_answer(&original, Some(REPO), Some(&answers())) {
        Checked::Cut { body, .. } => body,
        other => panic!("the closer was not cut: {}", checked_kind(&other)),
    };
    let (_seen, mut d) = answered_with(
        vec![
            ("Content-Length".to_string(), original.len().to_string()),
            ("ETag".to_string(), "W/\"x\"".to_string()),
        ],
        &original,
    );
    enter(&mut d);
    match wh::Host::request(&mut d, ask_graphql()) {
        Ok(a) => {
            assert_eq!(a.body, cut_body, "the host cut another way");
            assert_ne!(a.body, original, "the answer passed uncut");
            let length = a
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .map(|(k, v)| (k.as_str(), v.as_str()));
            assert_eq!(
                length,
                Some(("Content-Length", a.body.len().to_string().as_str())),
                "the length header does not name the body it rides: {:?}",
                a.headers
            );
            assert!(
                a.headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("etag")),
                "another header was lost: {:?}",
                a.headers
            );
        }
        Err(why) => panic!("the cut answer was refused: {why:?}"),
    }
    let (_seen, mut d) = answered_with(Vec::new(), &original);
    enter(&mut d);
    match wh::Host::request(&mut d, ask_graphql()) {
        Ok(a) => assert!(
            !a.headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("content-length")),
            "a length was added to an answer that came without one: {:?}",
            a.headers
        ),
        Err(why) => panic!("the cut answer was refused: {why:?}"),
    }
}

/// The queue as GitHub answers it: three issues of the instance, the
/// second with a part of its own and a part of another repository, each
/// with its title.
pub(super) const QUEUE: &str = include_str!("../../tests/fixtures/queue/foreign-part.json");

/// The foreign part's identity as the queue holds it.
const PART_IDENTITY: &str = r#"{"databaseId":999,"nameWithOwner":"other/things"}"#;

/// The queue with `from` of its foreign part standing as `to`.
fn queue_with(from: &str, to: &str) -> Vec<u8> {
    assert_eq!(QUEUE.matches(from).count(), 1, "{from} is of one place");
    QUEUE.replacen(from, to, 1).into_bytes()
}

/// Whether the host holds the whole answer back.
fn held_whole(body: &[u8]) -> bool {
    matches!(
        checked_persisted_answer(body, Some(REPO), Some(&answers())),
        Checked::Refused { .. }
    )
}

/// An open issue with a part in another repository holds no queue: the
/// component gets every byte of the answer but the foreign part's title.
#[test]
fn a_queue_with_a_part_of_another_repository_passes_without_its_title() {
    let want = queue_with(r#""title":"a foreign title","#, "");
    let (_seen, mut d) = answered(QUEUE.as_bytes());
    enter(&mut d);
    match wh::Host::request(&mut d, ask_graphql()) {
        Ok(a) => assert_eq!(
            String::from_utf8_lossy(&a.body),
            String::from_utf8_lossy(&want)
        ),
        Err(why) => panic!("the queue was held: {why:?}"),
    }
}

/// A titled reference to another repository is cut at every reference
/// position, and what is kept is what the answer gave.
#[test]
fn a_titled_foreign_reference_is_cut_at_every_position() {
    for (key, connection) in REFERENCE_POSITIONS {
        let node =
            format!(r#"{{"number":5,"title":"a foreign title","state":"OPEN",{FOREIGN_ID}}}"#);
        let kept = format!(r#"{{"number":5,"state":"OPEN",{FOREIGN_ID}}}"#);
        let body = anchored(key, &reference_value(&node, connection));
        match checked_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())) {
            Checked::Cut { body, cut, .. } => {
                assert_eq!(cut, 1, "{key}");
                let want = anchored(key, &reference_value(&kept, connection));
                assert_eq!(String::from_utf8_lossy(&body), want, "{key}");
            }
            other => panic!("{key}: not cut: {}", checked_kind(&other)),
        }
    }
}

/// A part with no identity, or with one that is no plain number and
/// name, is not known to be another repository's, and holds the queue.
#[test]
fn a_part_with_no_plain_identity_holds_the_queue() {
    let whole = format!(r#","repository":{PART_IDENTITY}"#);
    assert!(held_whole(&queue_with(&whole, "")), "no identity");
    for identity in [
        "null",
        "999",
        "{}",
        r#"{"databaseId":999}"#,
        r#"{"nameWithOwner":"other/things"}"#,
        r#"{"databaseId":null,"nameWithOwner":"other/things"}"#,
        r#"{"databaseId":"999","nameWithOwner":"other/things"}"#,
        r#"{"databaseId":-999,"nameWithOwner":"other/things"}"#,
        r#"{"databaseId":{"x":999},"nameWithOwner":"other/things"}"#,
        r#"{"databaseId":999,"nameWithOwner":null}"#,
        r#"{"databaseId":999,"nameWithOwner":["other/things"]}"#,
        r#"{"databaseId":999,"nameWithOwner":"other/things","description":"SECRET"}"#,
        r#"{"databaseId":999,"databaseId":998,"nameWithOwner":"other/things"}"#,
    ] {
        assert!(
            held_whole(&queue_with(PART_IDENTITY, identity)),
            "{identity}"
        );
    }
}

/// A part that names the instance's repository under another number is
/// neither ours nor plainly another's, and holds the queue.
#[test]
fn a_part_of_our_name_and_another_number_holds_the_queue() {
    for name in [REPO.to_string(), REPO.to_ascii_uppercase()] {
        let claim = format!(r#"{{"databaseId":999,"nameWithOwner":"{name}"}}"#);
        assert!(held_whole(&queue_with(PART_IDENTITY, &claim)), "{name}");
    }
}

/// A part that carries an object or a list, under a coordinate's key or
/// under its own, or a key twice, or two identities, holds the queue.
#[test]
fn a_part_that_hides_content_holds_the_queue() {
    let title = r#""title":"a foreign title""#;
    for hidden in [
        r#""__typename":{"x":"SECRET"}"#,
        r#""merged":["SECRET"]"#,
        r#""title":{"x":"SECRET"}"#,
        r#""labels":{"nodes":[{"name":"SECRET"}]}"#,
        r#""title":"SECRET","title":"SECRET""#,
        r#""title":"SECRET","baseRepository":{"databaseId":998,"nameWithOwner":"other/thing"}"#,
    ] {
        assert!(held_whole(&queue_with(title, hidden)), "{hidden}");
    }
}

/// A foreign node where no reference stands, and one the ids root
/// resolved, hold the whole answer, whatever was cut beside them.
#[test]
fn a_foreign_node_where_no_reference_stands_holds_the_queue() {
    let node = format!(r#"{{"number":5,"title":"a foreign title",{FOREIGN_ID}}}"#);
    assert!(held_whole(anchored("milestone", &node).as_bytes()));
    let beside = format!(r#"{{"data":{{"nodes":[{node}],"repository":"#);
    assert!(held_whole(&queue_with(
        r#"{"data":{"repository":"#,
        &beside
    )));
}

/// The answer of a question of several tickets, `tickets` directly under
/// the instance's repository.
fn several(tickets: &str) -> String {
    format!(r#"{{"data":{{"repository":{{"databaseId":7001,{tickets}}}}}}}"#)
}

/// A ticket asked by its number that was moved to another repository, its
/// identity standing as `identity`, with all a question asks of a ticket.
fn moved_as(identity: &str) -> String {
    format!(
        r#"{{"number":5,"repository":{identity},"title":"SECRET","parent":{{"number":4,"repository":{identity}}},"labels":{{"nodes":[{{"name":"SECRET"}}]}},"happened":{{"nodes":[{{"__typename":"TransferredEvent","at":"2026-12-24T10:00:00Z","actor":{{"__typename":"User","login":"SECRET","databaseId":12}}}}]}}}}"#
    )
}

/// What the component gets of it.
const MOVED_STUB: &str =
    r#"{"number":5,"repository":{"databaseId":999,"nameWithOwner":"other/things"}}"#;

/// Our own ticket beside it, in bytes no writer of ours would give.
const STAYED: &str = r#"{ "number" : 7 , "title":"our \u00e9 title", "repository":{"nameWithOwner":"acme/widgets","databaseId":7001},
  "weight":1.50, "blockedBy":{"totalCount":0,"nodes":[]} }"#;

/// The body the host hands on, with the counts of the references and of
/// the moved tickets it cut.
fn cut_as(body: &str) -> (String, usize, usize) {
    match checked_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())) {
        Checked::Cut { body, cut, moved } => {
            let body = String::from_utf8(body).expect("the cut body is text");
            assert_eq!(
                refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers())),
                None,
                "the check does not pass what the plan cut"
            );
            (body, cut, moved)
        }
        other => panic!("not cut: {}", checked_kind(&other)),
    }
}

/// One moved ticket costs only itself: under each of the ten aliases it is
/// cut to its number and its repository, and every other byte of the
/// answer is what the origin gave.
#[test]
fn a_moved_ticket_is_cut_to_its_coordinates_and_the_others_keep_every_byte() {
    let moved = moved_as(PART_IDENTITY);
    for at in 0..10 {
        let with = |node: &str| {
            let tickets: Vec<String> = (0..10)
                .map(|i| format!(r#""s{i}": {}"#, if i == at { node } else { STAYED }))
                .collect();
            several(&tickets.join(" ,\n "))
        };
        assert_eq!(cut_as(&with(&moved)), (with(MOVED_STUB), 0, 1), "s{at}");
    }
    let all: Vec<String> = (0..10).map(|i| format!(r#""s{i}":{moved}"#)).collect();
    let (body, cut, moved) = cut_as(&several(&all.join(",")));
    assert_eq!((cut, moved), (0, 10));
    assert!(!body.contains("SECRET"));
}

/// The check counts a moved ticket with its content as one node it cannot
/// prove, and passes the clean stub of one byte for byte.
#[test]
fn a_moved_ticket_with_content_counts_as_one_and_its_stub_as_none() {
    let why = |node: &str| {
        let body = several(&format!(r#""s0":{node},"s1":{STAYED}"#));
        refused_persisted_answer(body.as_bytes(), Some(REPO), Some(&answers()))
    };
    let held = why(&moved_as(PART_IDENTITY)).expect("the content was passed");
    assert_eq!(held_count(&held), Some(1), "{held}");
    assert_eq!(why(MOVED_STUB), None);
    assert_eq!(why("null"), None, "a number that names nothing");
}

/// The cut is taken at the one place a document asks a ticket by its
/// number: a ticket of another repository under any other key, deeper
/// down, in a list or under another foreign ticket holds the answer.
#[test]
fn a_moved_ticket_is_cut_only_where_it_was_asked() {
    let moved = moved_as(PART_IDENTITY);
    for tickets in [
        format!(r#""s10":{moved}"#),
        format!(r#""S0":{moved}"#),
        format!(r#""issue":{moved}"#),
        format!(r#""s0":[{moved}]"#),
        format!(r#""s0":{{"nodes":[{moved}]}}"#),
        format!(r#""s0":{{"number":7,"s1":{moved}}}"#),
        format!(r#""issues":{{"nodes":[{{"number":7,"s0":{moved}}}]}}"#),
        format!(r#""s0":{{"number":5,"s1":{MOVED_STUB}}}"#),
    ] {
        assert!(held_whole(several(&tickets).as_bytes()), "{tickets}");
    }
    let found = format!(r#"{{"data":{{"search":{{"s0":{moved}}}}}}}"#);
    assert!(held_whole(found.as_bytes()), "under a search");
    let beside = format!(r#"{{"data":{{"s0":{moved}}}}}"#);
    assert!(held_whole(beside.as_bytes()), "beside the repository");
}

/// A ticket whose identity is no plain number and name of another
/// repository, or that carries a second one that says otherwise, is not
/// known to have moved, and holds the answer. So does one asked under a
/// repository that gave no number: a renamed instance would read as moved.
#[test]
fn a_ticket_of_no_plain_other_identity_holds_the_answer() {
    let held = |identity: &str| {
        let body = several(&format!(r#""s0":{},"s1":{STAYED}"#, moved_as(identity)));
        assert!(held_whole(body.as_bytes()), "{identity}");
    };
    for identity in [
        "null",
        "999",
        "[]",
        "{}",
        r#"{"databaseId":999}"#,
        r#"{"nameWithOwner":"other/things"}"#,
        r#"{"databaseId":null,"nameWithOwner":"other/things"}"#,
        r#"{"databaseId":"999","nameWithOwner":"other/things"}"#,
        r#"{"databaseId":-999,"nameWithOwner":"other/things"}"#,
        r#"{"databaseId":999,"nameWithOwner":null}"#,
        r#"{"databaseId":999,"nameWithOwner":["other/things"]}"#,
        r#"{"databaseId":999,"nameWithOwner":"other/things","description":"SECRET"}"#,
        r#"{"databaseId":999,"databaseId":998,"nameWithOwner":"other/things"}"#,
    ] {
        held(identity);
    }
    for name in [REPO.to_string(), REPO.to_ascii_uppercase()] {
        held(&format!(r#"{{"databaseId":999,"nameWithOwner":"{name}"}}"#));
    }
    let ours = r#"{"databaseId":7001,"nameWithOwner":"acme/widgets"}"#;
    for second in [
        format!(r#""baseRepository":{ours}"#),
        r#""baseRepository":{"databaseId":998,"nameWithOwner":"other/thing"}"#.to_string(),
        r#""baseRepository":null"#.to_string(),
        format!(r#""repository":{PART_IDENTITY}"#),
        format!(r#""repository":{ours}"#),
    ] {
        let node = moved_as(PART_IDENTITY).replacen("{", &format!("{{{second},"), 1);
        let body = several(&format!(r#""s0":{node}"#));
        assert!(held_whole(body.as_bytes()), "{second}");
    }
    let body = several(&format!(r#""s0":{}"#, moved_as(PART_IDENTITY)));
    for root in ["", r#""databaseId":null,"#, r#""databaseId":"7001","#] {
        let unnumbered = body.replacen(r#""databaseId":7001,"#, root, 1);
        assert!(held_whole(unnumbered.as_bytes()), "a root of {root}");
    }
}

/// Nothing below a coordinate passes: a coordinate that carries an object
/// or a list, and a key that came twice, hold the answer.
#[test]
fn a_moved_ticket_that_hides_content_holds_the_answer() {
    for hidden in [
        r#""state":{"x":"SECRET"}"#,
        r#""url":["SECRET"]"#,
        r#""number":{"x":"SECRET"}"#,
        r#""body":"SECRET","body":"SECRET""#,
    ] {
        let node = moved_as(PART_IDENTITY).replacen("{", &format!("{{{hidden},"), 1);
        let body = several(&format!(r#""s0":{node}"#));
        assert!(held_whole(body.as_bytes()), "{hidden}");
    }
}

/// Our own ticket is walked with all below it, beside a moved one too: a
/// foreign parent in it is cut as a reference is, and a foreign node where
/// no reference stands holds the answer.
#[test]
fn our_own_ticket_beside_a_moved_one_is_walked_as_before() {
    let moved = moved_as(PART_IDENTITY);
    let own = |under: &str| {
        let of_ours =
            r#""number":7,"repository":{"databaseId":7001,"nameWithOwner":"acme/widgets"}"#;
        format!(r#"{{{of_ours},{under}}}"#)
    };
    let titled = format!(r#""parent":{{"number":4,"title":"SECRET",{FOREIGN_ID}}}"#);
    let stub = format!(r#""parent":{{"number":4,{FOREIGN_ID}}}"#);
    let body = several(&format!(r#""s0":{moved},"s1":{}"#, own(&titled)));
    let want = several(&format!(r#""s0":{MOVED_STUB},"s1":{}"#, own(&stub)));
    assert_eq!(cut_as(&body), (want, 1, 1));
    let back = several(&format!(r#""s0":{},"s1":{moved}"#, own(&titled)));
    let want = several(&format!(r#""s0":{},"s1":{MOVED_STUB}"#, own(&stub)));
    assert_eq!(cut_as(&back), (want, 1, 1), "the reference first");
    let event = format!(r#""happened":{{"nodes":[{{"number":4,"title":"SECRET",{FOREIGN_ID}}}]}}"#);
    let body = several(&format!(r#""s0":{moved},"s1":{}"#, own(&event)));
    assert!(held_whole(body.as_bytes()), "a foreign node in our ticket");
}

/// A document that asks its tickets without their repository names no
/// owner of them, so nothing is cut and its answer passes as it came.
#[test]
fn an_answer_that_names_no_repository_of_its_tickets_is_handed_on_as_before() {
    let plain = several(r#""s0":{"number":7,"title":"ours"},"s1":null"#);
    assert!(matches!(
        checked_persisted_answer(plain.as_bytes(), Some(REPO), Some(&answers())),
        Checked::Pass
    ));
}

/// Our number under another name is ours, a repository that was renamed:
/// its tickets pass whole beside a moved one.
#[test]
fn our_own_ticket_under_a_new_name_is_ours() {
    let ours = moved_as(r#"{"databaseId":7001,"nameWithOwner":"acme/renamed"}"#);
    let with = |other: &str| several(&format!(r#""s0":{ours},"s1":{other}"#));
    let want = with(MOVED_STUB);
    assert_eq!(cut_as(&with(&moved_as(PART_IDENTITY))), (want, 0, 1));
}

/// A repository of ours that was renamed is still ours where one node of
/// the ticket must be cut: a titled parent in another repository goes to
/// its stub, and our ticket around it keeps every byte.
#[test]
fn our_own_ticket_under_a_new_name_keeps_all_but_its_parents_title() {
    let own = |parent: &str| {
        several(&format!(
            r#""s0":{{"number":7,"title":"ours","repository":{{"databaseId":7001,"nameWithOwner":"acme/renamed"}},"parent":{{"number":4,{parent}{FOREIGN_ID}}}}},"s1":{STAYED}"#
        ))
    };
    assert_eq!(cut_as(&own(r#""title":"SECRET","#)), (own(""), 1, 0));
}

/// A moved ticket that points back at us goes with all it points at: no
/// part of it is judged as our own.
#[test]
fn a_moved_ticket_that_points_back_at_us_passes_none_of_it() {
    let back = r#"{"number":4,"title":"OURS","repository":{"databaseId":7001,"nameWithOwner":"acme/widgets"}}"#;
    let change = back.replace("repository", "baseRepository");
    let node = format!(
        r#"{{"number":5,"parent":{back},"blockedBy":{{"nodes":[{back}]}},"closers":{{"nodes":[{change}]}},"repository":{PART_IDENTITY}}}"#
    );
    let body = several(&format!(r#""s0":{node},"s1":{STAYED}"#));
    let want = several(&format!(r#""s0":{MOVED_STUB},"s1":{STAYED}"#));
    assert_eq!(cut_as(&body), (want, 0, 1));
}

/// What stands beside the tickets stays: the errors of the answer, the
/// null of a number that names nothing, and a ticket nobody asked.
#[test]
fn the_errors_beside_a_moved_ticket_stay_as_they_came() {
    let errors = r#""errors":[ {"type":"NOT_FOUND","path":["repository","s1"]} ]"#;
    let with = |node: &str| {
        let tickets = several(&format!(r#""s0":{node},"s1":null,"s3":{STAYED}"#));
        tickets.replacen('{', &format!("{{{errors} ,"), 1)
    };
    let moved = with(&moved_as(PART_IDENTITY));
    assert_eq!(cut_as(&moved), (with(MOVED_STUB), 0, 1));
    assert!(matches!(
        checked_persisted_answer(with(STAYED).as_bytes(), Some(REPO), Some(&answers())),
        Checked::Pass
    ));
}

/// The component gets the length of the cut answer, not of the one the
/// origin sent.
#[test]
fn an_answer_with_a_moved_ticket_cut_names_its_own_length() {
    let body = several(&format!(r#""s0":{}"#, moved_as(PART_IDENTITY)));
    let headers = vec![("content-length".to_string(), body.len().to_string())];
    let (_seen, mut d) = answered_with(headers, body.as_bytes());
    enter(&mut d);
    let answer = wh::Host::request(&mut d, ask_graphql()).expect("the cut answer");
    let want = several(&format!(r#""s0":{MOVED_STUB}"#));
    assert_eq!(String::from_utf8_lossy(&answer.body), want);
    for (name, value) in &answer.headers {
        if name.eq_ignore_ascii_case("content-length") {
            assert_eq!(value, &want.len().to_string());
        }
    }
}

/// The line of a moved ticket names the count alone, in words of its own.
#[test]
fn the_line_of_a_moved_ticket_names_only_the_count() {
    assert_eq!(
        moved_line(1),
        "1 ticket asked by its number lives in another repository and was cut to its coordinates"
    );
    assert_eq!(
        moved_line(2),
        "2 tickets asked by their numbers live in another repository and were cut to their coordinates"
    );
}

/// The three lines of a merge-as that named what is not the branch it was
/// to delete: each says which it was, and that the merge may be done.
fn misnamed(why: Misnamed) -> String {
    let line = misnamed_line(ChangeNo::new(50).unwrap(), &why);
    let start = "merge-as of change 50: the merge was sent and may be done, and its answer names ";
    let rest = line.strip_prefix(start).expect("the line's start");
    rest.to_string()
}

fn branch(name: &str) -> Branch {
    Branch::new(name).expect("a branch git takes")
}

#[test]
fn the_line_of_a_name_git_refuses_shows_no_name() {
    assert_eq!(
        misnamed(Misnamed::NoBranch),
        "a name git refuses: read the change before another merge"
    );
}

#[test]
fn the_line_of_another_branch_names_it() {
    assert_eq!(
        misnamed(Misnamed::Another(branch("main"))),
        "another branch than the change's own: read the change before another merge; it names main"
    );
}

#[test]
fn the_line_of_a_branch_nobody_asked_about_names_it() {
    assert_eq!(
        misnamed(Misnamed::NotAsked(branch("work"))),
        "a branch where none was to be deleted: read the change before another merge; it names work"
    );
}

/// A name git takes may be long, or hold characters a reader does not see:
/// the line is one line, bounded, and shows none of them.
#[test]
fn a_misnamed_branch_is_cleaned_and_cut_in_the_line() {
    let shown = |name: &str| {
        let line = misnamed(Misnamed::Another(branch(name)));
        line.split_once("; it names ")
            .expect("a name")
            .1
            .to_string()
    };
    assert_eq!(shown(&"b".repeat(100)), "b".repeat(100));
    assert_eq!(shown(&"b".repeat(101)), format!("{}...", "b".repeat(100)));
    assert_eq!(shown("wo\u{202e}rk\u{85}\u{2028}x\u{9b}31m"), "workx31m");
}

/// The host's line for a cut names the count and nothing else: the
/// noun and the pronoun both agree with the count, and no other
/// figure, no name and no content of the answer stands in it.
#[test]
fn the_cut_line_names_only_the_count() {
    assert_eq!(
        cut_line(1),
        "1 reference to another repository cut to its coordinates"
    );
    assert_eq!(
        cut_line(2),
        "2 references to another repository cut to their coordinates"
    );
    for count in [1usize, 2, 12] {
        let digits: String = cut_line(count)
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        assert_eq!(
            digits,
            count.to_string(),
            "the line names more than its count"
        );
    }
}

/// The span reading the cut walks is the mint reader's mirror: on every
/// body the two can be asked for they take or refuse together, and what
/// one reads as an entry the other reads as the same entry. The mint's
/// reader is the check's one accepted reader and the cut changed none
/// of it.
#[test]
fn the_span_reader_agrees_with_the_mint_reader() {
    let deep = format!("{}1{}", "[".repeat(40), "]".repeat(40));
    let control = format!("{{\"a\":\"a{}b\"}}", char::from(1u8));
    let smiley = r#"{"a":"😀"}"#.to_string();
    let bodies: Vec<String> = vec![
        own_answer(),
        closer_body(&foreign_closer()),
        r#"{"a":[1,2,3],"b":{"c":null},"d":true,"e":false}"#.to_string(),
        r#"{"a":-0.5e10}"#.to_string(),
        r#"{"a":0}"#.to_string(),
        r#"{"a":01}"#.to_string(),
        r#"{"a":}"#.to_string(),
        r#"{"a":1,}"#.to_string(),
        r#"{"a":1}x"#.to_string(),
        r#" {"a":1} "#.to_string(),
        r#"{"a":"esc\n\taped A"}"#.to_string(),
        smiley,
        r#"{"a":"ሴ"}"#.to_string(),
        r#"{"a":"\udc00"}"#.to_string(),
        control,
        r#"{"a":tru}"#.to_string(),
        r#"{"a":nulll}"#.to_string(),
        r#"{"a":1e}"#.to_string(),
        r#"{"a":1.}"#.to_string(),
        r#"{"a":+1}"#.to_string(),
        "{}".to_string(),
        "[]".to_string(),
        "null".to_string(),
        "1".to_string(),
        "\"text\"".to_string(),
        deep,
    ];
    for text in &bodies {
        let words = read(text.as_bytes());
        let spans = read_spans(text.as_bytes());
        assert_eq!(words.is_some(), spans.is_some(), "{text}");
        if let (Some(w), Some(s)) = (words, spans) {
            same_shape(&w, &s, text);
        }
    }
}

/// Whether the span tree reads the same answer as the word tree, entry
/// by entry, with every span lying inside the span of its own object.
pub(super) fn same_shape(w: &Word, s: &Spanned, text: &str) {
    assert!(s.from < s.to && s.to <= s.body.len(), "{text}: no span");
    match w {
        Word::Object(pairs) => {
            assert_eq!(pairs.len(), s.entries.len(), "{text}: an object differs");
            for ((k, w), e) in pairs.iter().zip(&s.entries) {
                assert_eq!(k, &e.key, "{text}: a key differs");
                assert!(
                    e.from >= s.from && e.value.to <= s.to,
                    "{text}: an entry lies outside its object"
                );
                same_shape(w, &e.value, text);
            }
        }
        Word::Array(items) => {
            assert_eq!(items.len(), s.items.len(), "{text}: an array differs");
            for (w, i) in items.iter().zip(&s.items) {
                same_shape(w, i, text);
            }
        }
        _ => {
            assert!(
                s.entries.is_empty() && s.items.is_empty(),
                "{text}: a scalar carries items"
            );
        }
    }
}
