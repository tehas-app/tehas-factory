//! The host under the installed adapter's route table (#4569), proved
//! through the real gate over a wire of the laws' own: an entry of a port
//! method begins the gate with that method's call from the table, the
//! gate granted the table's origins and the instance's repository; a
//! method the table routes nothing of is refused as before; a refused
//! table holds the adapter with its reason; and nothing is sent before a
//! table is loaded.

use std::fs;
use std::sync::{Arc, Mutex};

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::At;

use super::sent_tests::common::{component, temp, Kind};
use super::table_tests::{
    given, held, loaded, operations_file, persisted, sample, table_file, Op, ENDPOINT, REPO,
};
use super::{instance, limits, now_secs, Data, Runtime, Table};

/// What the wire of a law was handed: each request's URL and body.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<Handed>>>);

/// A request's URL and body, as the wire was handed them.
type Handed = (String, Vec<u8>);

impl Seen {
    fn all(&self) -> Vec<Handed> {
        self.0.lock().expect("one lock").clone()
    }
}

/// A wire that answers every request 200, and keeps what it was handed.
struct Answering(Seen);

impl Wire for Answering {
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
            body: b"{}".to_vec(),
            peer: None,
        })
    }
}

/// The host's data of a pass under `table`, its wire keeping what it is
/// handed in `seen`.
fn data(table: Option<Table>, seen: &Seen) -> Data {
    Data::with_wire(
        "p",
        "i",
        Vec::new(),
        table.map(Arc::new),
        Box::new(Answering(seen.clone())),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts")
}

/// The adapter's request of persisted operation `name`: its name and an
/// empty object, on the table's route.
fn asks(name: &str) -> wh::Outbound {
    wh::Outbound {
        origin: "api".to_string(),
        method: "POST".to_string(),
        path: ENDPOINT.to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: Some(format!("{{\"operation\":\"{name}\",\"variables\":{{}}}}").into_bytes()),
    }
}

/// Thirty seconds from now: a call's bound with time to spare.
fn soon() -> At {
    At::new(now_secs() + 30)
}

/// A persisted read sends the corpus's text, its name and its variables:
/// the repository's owner and name from the instance, the rest from the
/// call's typed arguments, held to their types.
#[test]
fn a_persisted_read_sends_the_text_with_the_instance_and_the_calls_arguments() {
    let seen = Seen::default();
    let mut d = data(Some(loaded()), &seen);
    let args = given(&[("number", &["7"])]);
    d.enter(Some(("board.open_change", &args)), soon());
    let answer = wh::Host::request(&mut d, asks("BoardOnePull"));
    assert!(answer.is_ok(), "{answer:?}");
    let (text, _) = held("BoardOnePull");
    let want = format!(
        "{{\"operationName\":\"BoardOnePull\",\"query\":\"{text}\",\"variables\":{{\"name\":\"widgets\",\"number\":7,\"owner\":\"acme\"}}}}"
    );
    let sent = seen.all();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, format!("https://api.example.com{ENDPOINT}"));
    assert_eq!(String::from_utf8_lossy(&sent[0].1), want);
}

/// A method the table routes nothing of begins the call of no route, as
/// every entry did before the table: its request is refused, and so is
/// one of another method's operation, and nothing reaches the wire.
#[test]
fn a_method_with_no_route_is_refused_as_before() {
    let seen = Seen::default();
    let mut d = data(Some(loaded()), &seen);
    let args = given(&[("number", &["7"])]);
    for method in [Some("tickets.unknown"), Some("code-host.repository"), None] {
        d.enter(method.map(|m| (m, &args as &dyn Fn(&str) -> _)), soon());
        let answer = wh::Host::request(&mut d, asks("BoardOnePull"));
        assert!(
            matches!(answer, Err(wh::Error::Refused(_))),
            "{method:?}: {answer:?}"
        );
    }
    assert!(seen.all().is_empty(), "nothing was sent");
}

/// The gate's repository is the instance's: a search the operation sends
/// is held to it.
#[test]
fn the_gates_repository_is_the_instances() {
    let route = persisted("SearchCount", &[("q", "text(255)", "argument")]);
    let table = table_file(&[route], &[("tickets.count", &["SearchCount"])]);
    let ops = operations_file(&[Op::of("SearchCount")]);
    let t = Table::load(table.as_bytes(), Some(ops.as_bytes()), None, Some(REPO)).expect("loads");
    let seen = Seen::default();
    let mut d = data(Some(t), &seen);
    for (q, sends) in [
        ("repo:acme/widgets is:issue", true),
        ("repo:other/thing is:issue", false),
    ] {
        let args = given(&[("q", &[q])]);
        d.enter(Some(("tickets.count", &args)), soon());
        let answer = wh::Host::request(&mut d, asks("SearchCount"));
        assert_eq!(answer.is_ok(), sends, "{q}: {answer:?}");
    }
    assert_eq!(seen.all().len(), 1);
}

/// Nothing is sent before a table is loaded: with none, a method's entry
/// begins the call of no route, and its request is refused before the
/// wire.
#[test]
fn nothing_is_sent_before_the_table_is_loaded() {
    let seen = Seen::default();
    let mut d = data(None, &seen);
    let answer = wh::Host::request(&mut d, asks("BoardOnePull"));
    assert!(matches!(answer, Err(wh::Error::Refused(_))), "{answer:?}");
    let args = given(&[("number", &["7"])]);
    d.enter(Some(("board.open_change", &args)), soon());
    let answer = wh::Host::request(&mut d, asks("BoardOnePull"));
    assert!(matches!(answer, Err(wh::Error::Refused(_))), "{answer:?}");
    assert!(seen.all().is_empty(), "nothing was sent");
}

/// The host loads the table installed beside the component when it
/// starts: a table it refuses holds the adapter with the reason, and every
/// pass answers as a held adapter does; a table it takes is the passes';
/// no table leaves the host as it was.
#[test]
fn a_refused_table_holds_the_adapter_with_its_reason() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    let open = || Runtime::open_for(&wasm, "p", "i", &[], Some(REPO)).expect("the engine starts");
    let rt = open();
    assert_eq!(rt.held(), None);
    assert!(rt.table.is_none(), "no table is installed");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    fs::write(dir.0.join("dist/routes.json"), &table).expect("written");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    let rt = open();
    assert_eq!(rt.held(), None);
    assert!(rt.table.is_some(), "the table is loaded");
    fs::write(
        dir.0.join("dist/routes.json"),
        table.replace("\"mapping\": 1", "\"mapping\": 2"),
    )
    .expect("written");
    let rt = open();
    let why = rt.held().expect("the adapter is held").to_string();
    assert!(
        why.starts_with("the route table is refused: dist/routes.json: mapping is 1"),
        "{why}"
    );
    let Err(answered) = instance(&rt, &Desk::new(limits().renew)) else {
        panic!("a held adapter makes no instance");
    };
    assert_eq!(answered, why);
}
