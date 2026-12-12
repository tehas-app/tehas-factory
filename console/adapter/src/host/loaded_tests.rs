//! The host under the installed adapter's route table
//! (tehas-app/tehas-factory#4569), proved through the real gate over a
//! wire of the laws' own: an entry of a port method begins the gate with
//! that method's call from the table, the gate granted the table's
//! origins and the instance's repository; a method the table routes
//! nothing of is refused as before; a refused table, or a file of it that
//! is a link or past its cap, holds the adapter with its reason; and
//! nothing is sent before a table is loaded. A call through the real shim names its port method
//! and its typed values as it enters, so the gate begins that method's
//! call; and a host not told the instance's repository, `TEHAS_REPO`,
//! holds the adapter with that reason.

use std::fs;
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::{At, Filter, Site};

use super::sent_tests::common::{component, full, shim, temp, Kind, C};
use super::table_tests::{
    given, held, loaded, operations_file, persisted, sample, table_file, Op, ENDPOINT, REPO,
};
use super::{
    instance, limits, now_secs, release_routes_sha256, Data, Held, Runtime, Table, COMPONENT_PIN,
    DEFAULT_ENTRIES,
};

/// What the wire of a law was handed: each request's URL and body.
#[derive(Clone, Default)]
pub(super) struct Seen(Arc<Mutex<Vec<Handed>>>);

/// A request's URL and body, as the wire was handed them.
pub(super) type Handed = (String, Vec<u8>);

impl Seen {
    pub(super) fn all(&self) -> Vec<Handed> {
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
    fn upstream(&self) -> bool {
        false
    }
}

/// The host's data of a pass under `table`, its wire keeping what it is
/// handed in `seen`.
pub(super) fn data(table: Option<Table>, seen: &Seen) -> Data {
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
    let Err(answered) = instance(&rt, &Desk::new(limits().renew), None) else {
        panic!("a held adapter makes no instance");
    };
    assert_eq!(answered, why);
}

/// The host reads the installed files as vetting does: a file that is a
/// link, or one past its area's cap, holds the adapter with the reason,
/// and nothing is read through it.
#[test]
fn a_table_file_that_is_a_link_or_past_its_cap_holds_the_adapter() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    let open = || Runtime::open_for(&wasm, "p", "i", &[], Some(REPO)).expect("the engine starts");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    let routes = dir.0.join("dist/routes.json");
    let elsewhere = dir.0.join("elsewhere.json");
    fs::write(&elsewhere, &table).expect("written");
    std::os::unix::fs::symlink(&elsewhere, &routes).expect("the link is made");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    let why = open().held().expect("the adapter is held").to_string();
    assert_eq!(
        why,
        "the route table is refused: dist/routes.json is not a regular file"
    );
    fs::remove_file(&routes).expect("the link is gone");
    fs::write(&routes, &table).expect("written");
    assert_eq!(open().held(), None);
    let cap = tehas_core::plugin::dist::read_max("dist/operations.json");
    let past = usize::try_from(cap + 1).expect("a size");
    fs::write(dir.0.join("dist/operations.json"), vec![b' '; past]).expect("written");
    let why = open().held().expect("the adapter is held").to_string();
    assert_eq!(
        why,
        format!("the route table is refused: dist/operations.json is past its cap of {cap} bytes")
    );
}

/// The laws' table of one port method, `tickets.what_is`, routed to the
/// persisted read of one pull request: the repository's owner and name
/// from the instance, its number from the call.
fn what_is_table() -> Table {
    let route = persisted(
        "BoardOnePull",
        &[
            ("owner", "text(100)", "instance"),
            ("name", "text(100)", "instance"),
            ("number", "number", "argument"),
        ],
    );
    let table = table_file(&[route], &[("tickets.what_is", &["BoardOnePull"])]);
    let ops = operations_file(&[Op::of("BoardOnePull")]);
    Table::load(table.as_bytes(), Some(ops.as_bytes()), None, Some(REPO)).expect("the table loads")
}

/// A call through the real shim begins the gate with its port method's
/// call: each `what_is` the table routes to a persisted read sends that
/// read, the corpus's text with the repository's owner and name from the
/// instance and the number that very call was given.
#[test]
fn a_call_through_the_shim_sends_its_methods_persisted_read() {
    let seen = Seen::default();
    let (_engine, site) = shim(
        data(Some(what_is_table()), &seen),
        Kind::Graphql("BoardOnePull"),
    );
    let mut h = site.tickets(&full(), C).expect("the handle opens");
    for n in [7, 8] {
        // The fixture answers zeroed memory, which reads as no item: the
        // law's subject is what the gate sent.
        let _ = h.what_is(NonZeroU64::new(n).expect("a number"));
    }
    let (text, _) = held("BoardOnePull");
    let want: Vec<(String, String)> = [7, 8]
        .map(|n| {
            (
                format!("https://api.example.com{ENDPOINT}"),
                format!(
                    "{{\"operationName\":\"BoardOnePull\",\"query\":\"{text}\",\"variables\":{{\"name\":\"widgets\",\"number\":{n},\"owner\":\"acme\"}}}}"
                ),
            )
        })
        .to_vec();
    let sent: Vec<(String, String)> = seen
        .all()
        .into_iter()
        .map(|(url, body)| (url, String::from_utf8_lossy(&body).into_owned()))
        .collect();
    assert_eq!(sent, want);
}

/// A method the table routes nothing of, entered through the real shim,
/// begins the call of no route: its request of another method's operation
/// is refused, and nothing reaches the wire.
#[test]
fn a_method_with_no_route_is_refused_through_the_shim() {
    let seen = Seen::default();
    let (_engine, site) = shim(
        data(Some(what_is_table()), &seen),
        Kind::Graphql("BoardOnePull"),
    );
    let mut h = site.tickets(&full(), C).expect("the handle opens");
    let _ = h.count(&Filter::default());
    assert!(seen.all().is_empty(), "nothing was sent");
}

/// A host with a table installed and not told the instance's repository,
/// `TEHAS_REPO`, holds the adapter with that reason and makes no pass, so
/// it sends nothing; one told a value that is not `owner/name` holds it
/// too; one told the repository loads the table for it, and its gate is of
/// that repository.
#[test]
fn a_host_without_tehas_repo_holds_the_adapter_with_its_reason() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    fs::write(dir.0.join("dist/routes.json"), &table).expect("written");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    let open = |repo| Runtime::open_for(&wasm, "p", "i", &[], repo).expect("the engine starts");
    for (repo, reason) in [
        (None, "TEHAS_REPO is not set"),
        (Some("widgets"), "TEHAS_REPO widgets is not owner/name"),
    ] {
        let rt = open(repo);
        let why = rt.held().expect("the adapter is held").to_string();
        assert!(why.starts_with(reason), "{why}");
        let Err(answered) = instance(&rt, &Desk::new(limits().renew), None) else {
            panic!("a held adapter makes no pass");
        };
        assert_eq!(answered, why);
    }
    let rt = open(Some(REPO));
    assert_eq!(rt.held(), None);
    let table = rt.table.as_ref().expect("the table is loaded");
    assert_eq!(table.repository.as_deref(), Some(REPO));
}

/// The host holds the installed routes file to the routes hash of the
/// vetted entry the release ships for the adapter's plugin: a
/// `dist/routes.json` that is not that entry's sha256 holds the adapter
/// with the reason, and no pass opens over it, so nothing is ever sent
/// under another release's table.
#[test]
fn a_routes_file_of_another_sha256_holds_the_adapter_and_sends_nothing() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    fs::write(dir.0.join("dist/routes.json"), &table).expect("written");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    let rt = Runtime::open(&wasm, "p", "i", &[], Some(REPO)).expect("the engine starts");
    let why = rt.held().expect("the adapter is held").to_string();
    assert!(
        why.starts_with(
            "the route table is refused: dist/routes.json: not the route table of the vetted entry's sha256"
        ),
        "{why}"
    );
    let Err(answered) = instance(&rt, &Desk::new(limits().renew), None) else {
        panic!("a held adapter makes no pass, so no table of another release is ever served");
    };
    assert_eq!(answered, why);
}

/// A routes file whose sha256 is the vetted one loads: under the held
/// table the host's passes run as they did.
#[test]
fn the_routes_file_of_the_vetted_hash_loads() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    fs::write(dir.0.join("dist/routes.json"), &table).expect("written");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    let sha = tehas_core::sum::sha256_hex(table.as_bytes());
    let rt = Runtime::open_held(&wasm, "p", "i", &[], Some(REPO), Held::Hash(sha))
        .expect("the engine starts");
    assert_eq!(rt.held(), None);
    assert!(rt.table.is_some(), "the table of the vetted hash is loaded");
}

/// The release's own entry is the host's source of the hash: the pin it
/// ships and the default entries it ships stand together, and the entry
/// gives a routes hash.
#[test]
fn the_release_gives_the_host_a_routes_hash() {
    let sha = release_routes_sha256(COMPONENT_PIN, DEFAULT_ENTRIES)
        .expect("the release's pin and entry stand together");
    assert_eq!(sha.len(), 64, "{sha}");
    assert!(
        sha.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "{sha}"
    );
}

/// The release's entry with the entry of the adapter's plugin edited:
/// each `field` of `text` reads the given text, and each name of `nulls`
/// reads null.
fn entry_edited(text: &[(&str, &str)], nulls: &[&str]) -> Vec<u8> {
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    let entries = all["entries"].as_array_mut().expect("a list of entries");
    assert_eq!(
        entries.len(),
        1,
        "the release ships the adapter's entry alone"
    );
    let entry = entries[0]["entry"]
        .as_object_mut()
        .expect("the entry is an object");
    for (field, value) in text {
        entry[*field] = serde_json::json!(value);
    }
    for field in nulls {
        entry[*field] = serde_json::Value::Null;
    }
    all.to_string().into_bytes()
}

/// A vetted entry of no routes hash holds the adapter with a named
/// reason: with nothing to hold the file to, the table is never loaded.
#[test]
fn an_entry_of_no_routes_hash_holds_the_adapter() {
    // An entry of the plugin world names no routes hash and no origins:
    // what the reader of the defaults takes for a plugin that is no
    // adapter. The policy word is written from concat as the vetting
    // module writes its worlds, so the state words keep their one owner.
    let defaults = entry_edited(
        &[("policy", concat!("tehas", ":plugin@2.0.0"))],
        &["routes_sha256", "origins"],
    );
    let why = release_routes_sha256(COMPONENT_PIN, &defaults).expect_err("an entry of no hash");
    assert!(why.contains("names no routes hash"), "{why}");
}

/// An installed plugin that is not the entry's commit, or not the
/// entry's version, holds the adapter with a named reason: the host runs
/// the component of the entry, or none.
#[test]
fn a_plugin_of_another_commit_or_version_holds_the_adapter() {
    let commit = "f".repeat(40);
    let other = release_routes_sha256(
        COMPONENT_PIN,
        &entry_edited(&[("commit", commit.as_str())], &[]),
    )
    .expect_err("another commit");
    assert!(
        other.contains("commit is not the release's vetted entry's"),
        "{other}"
    );
    let other = release_routes_sha256(COMPONENT_PIN, &entry_edited(&[("version", "9.9.9")], &[]))
        .expect_err("another version");
    assert!(
        other.contains("version is not the release's vetted entry's"),
        "{other}"
    );
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    all["entries"].as_array_mut().expect("a list").clear();
    let other = release_routes_sha256(COMPONENT_PIN, &all.to_string().into_bytes())
        .expect_err("no entry of the adapter's plugin");
    assert!(
        other.contains("no entry of the adapter's plugin"),
        "{other}"
    );
}
