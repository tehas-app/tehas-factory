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
use tehas_adapter_api::shim::Sinks;
use tehas_ports::{At, Filter, Site};

use super::sent_tests::common::{component, full, shim, temp, Kind, C};
use super::table_tests::{
    corpus_reach, given, held, laws_doc, load, loaded, operations_file, persisted, sample,
    sink_row, table_file, Op, ENDPOINT, REPO,
};
use super::{
    instance, laws_release, limits, now_secs, release_routes_sha256, Data, Held, Runtime, Table,
    COMPONENT_PIN, DEFAULT_ENTRIES,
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
    let t = load(&table, Some(&ops), &corpus_reach(), Some(REPO)).expect("loads");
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
/// and with the routes file not installed at all the adapter is held too,
/// the release's files standing together or the adapter not running (H14).
#[test]
fn a_refused_table_holds_the_adapter_with_its_reason() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    let open = || {
        Runtime::open_for(&wasm, "i", &[], Some(REPO), &corpus_reach()).expect("the engine starts")
    };
    let rt = open();
    let why = rt
        .held()
        .expect("no routes file holds the adapter")
        .to_string();
    assert!(
        why.contains("dist/routes.json is not installed beside the component"),
        "{why}"
    );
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
    let open = || {
        Runtime::open_for(&wasm, "i", &[], Some(REPO), &corpus_reach()).expect("the engine starts")
    };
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
    load(&table, Some(&ops), &corpus_reach(), Some(REPO)).expect("the table loads")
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
    let open = |repo| {
        Runtime::open_for(&wasm, "i", &[], repo, &corpus_reach()).expect("the engine starts")
    };
    for (repo, reason) in [
        (None, "the route table is refused: TEHAS_REPO is not set"),
        (
            Some("widgets"),
            "the route table is refused: TEHAS_REPO widgets is not owner/name",
        ),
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
/// under another release's table. The component beside it is the one the
/// pin names, so it is the file the hold catches.
#[test]
fn a_routes_file_of_another_sha256_holds_the_adapter_and_sends_nothing() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    let asked = component(Kind::Ask);
    fs::write(&wasm, &asked).expect("the component is written");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    fs::write(dir.0.join("dist/routes.json"), &table).expect("written");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    let (pin, defaults) = laws_release(&asked, &"0".repeat(64), &corpus_reach());
    let rt = Runtime::open_held(&wasm, "i", &[], Some(REPO), Held::Pinned { pin, defaults })
        .expect("the engine starts");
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
    let rt = Runtime::open_held(
        &wasm,
        "i",
        &[],
        Some(REPO),
        Held::Hash {
            sha,
            reach: Box::new(corpus_reach()),
        },
    )
    .expect("the engine starts");
    assert_eq!(rt.held(), None);
    assert!(rt.table.is_some(), "the table of the vetted hash is loaded");
}

/// Under the release's own holds, the component installed beside a
/// routes file is held to the sha256 the pin names, with the words the
/// operator's `plugin` command uses, and no pass opens over another
/// component: the host never runs a wasm the release did not pin.
#[test]
fn another_component_beside_a_routes_file_holds_the_adapter() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    let asked = component(Kind::Ask);
    fs::write(&wasm, &asked).expect("the component is written");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    fs::write(dir.0.join("dist/routes.json"), &table).expect("written");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    let routes = tehas_core::sum::sha256_hex(table.as_bytes());
    let (pin, defaults) = laws_release(&asked, &routes, &corpus_reach());
    let held = || {
        Runtime::open_held(
            &wasm,
            "i",
            &[],
            Some(REPO),
            Held::Pinned {
                pin: pin.clone(),
                defaults: defaults.clone(),
            },
        )
        .expect("the engine starts")
    };
    let rt = held();
    assert_eq!(rt.held(), None, "the pinned component loads");
    assert!(rt.table.is_some(), "its table is loaded");
    // Another component, valid in every other way, beside the same
    // release words.
    fs::write(&wasm, component(Kind::Grow)).expect("another component is written");
    let rt = held();
    let why = rt.held().expect("another component is held").to_string();
    assert!(
        why.starts_with(
            "the route table is refused: the component's sha256 is not the one this release pins"
        ),
        "{why}"
    );
    let Err(answered) = instance(&rt, &Desk::new(limits().renew), None) else {
        panic!("a held component makes no pass, so no table is ever served under it");
    };
    assert_eq!(answered, why);
}

/// The holds run in order: the component is held to the pin before the
/// routes file is held to the entry, so a table that is wrong too is
/// named by the component's cause first; and where pin and entry are
/// apart on the commit, that is named before either installed byte is
/// read against them.
#[test]
fn the_component_is_held_before_the_routes_file() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    let asked = component(Kind::Ask);
    fs::write(&wasm, &asked).expect("the component is written");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    fs::write(dir.0.join("dist/routes.json"), &table).expect("written");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    // A component of another sha, and a routes file of another hash:
    // the component names the hold. The laws' release is made beside
    // other bytes than the installed ones, so the pin and the installed
    // component are apart.
    let (pin, defaults) = laws_release(
        b"another component entirely",
        &"b".repeat(64),
        &corpus_reach(),
    );
    let rt = Runtime::open_held(
        &wasm,
        "i",
        &[],
        Some(REPO),
        Held::Pinned {
            pin: pin.clone(),
            defaults: defaults.clone(),
        },
    )
    .expect("the engine starts");
    let why = rt.held().expect("held").to_string();
    assert!(
        why.contains("the component's sha256 is not the one this release pins"),
        "{why}"
    );
    // Pin and entry apart on the commit: that names the hold, though
    // both installed bytes are wrong too.
    let (pin, defaults) = laws_release(&asked, &"b".repeat(64), &corpus_reach());
    let defaults = {
        let mut all: serde_json::Value =
            serde_json::from_slice(&defaults).expect("the defaults read");
        all["entries"][0]["entry"]["commit"] = serde_json::json!("f".repeat(40));
        all.to_string().into_bytes()
    };
    let rt = Runtime::open_held(&wasm, "i", &[], Some(REPO), Held::Pinned { pin, defaults })
        .expect("the engine starts");
    let why = rt.held().expect("held").to_string();
    assert!(
        why.contains("no adapter entry at the pin's commit"),
        "{why}: the pin and entry apart on the commit name the hold before the installed bytes"
    );
}

/// Where a routes file stands beside the component, the installed
/// component is held to the pin before its bytes are ever given to the
/// engine: bytes the engine would refuse to compile, of another sha256
/// than the release pins, name the pin's cause and not the engine's.
#[test]
fn a_component_off_the_pin_is_held_before_the_engine_compiles_it() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    let asked = component(Kind::Ask);
    fs::write(&wasm, b"not a component of any release").expect("the bytes are written");
    fs::create_dir_all(dir.0.join("dist")).expect("dist is made");
    let (table, ops) = sample();
    fs::write(dir.0.join("dist/routes.json"), &table).expect("written");
    fs::write(dir.0.join("dist/operations.json"), &ops).expect("written");
    let routes = tehas_core::sum::sha256_hex(table.as_bytes());
    let (pin, defaults) = laws_release(&asked, &routes, &corpus_reach());
    let rt = Runtime::open_held(&wasm, "i", &[], Some(REPO), Held::Pinned { pin, defaults })
        .expect("the engine starts");
    let why = rt
        .held()
        .expect("a component off the pin is held")
        .to_string();
    assert!(
        why.starts_with(
            "the route table is refused: the component's sha256 is not the one this release pins"
        ),
        "{why}: the pin names the hold, not the engine"
    );
}

/// The scope of that hold, named plain: the release's files stand
/// together or the adapter is held. A release host with no routes file
/// installed holds the adapter with a named reason, even beside a
/// component of another sha256 than its pin names: with no table there
/// is no reach and no words to hold a component run to, so the missing
/// file names the hold before the pin's own cause is read.
#[test]
fn a_missing_routes_file_holds_the_adapter() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    let (pin, defaults) = laws_release(
        b"another component entirely",
        &"b".repeat(64),
        &corpus_reach(),
    );
    let rt = Runtime::open_held(&wasm, "i", &[], Some(REPO), Held::Pinned { pin, defaults })
        .expect("the engine starts");
    let why = rt
        .held()
        .expect("no routes file holds the adapter")
        .to_string();
    assert!(
        why.contains("dist/routes.json is not installed beside the component"),
        "{why}: the missing file names the hold, not the pin"
    );
    assert!(rt.table.is_none(), "no table installed is no wire");
    let Err(answered) = instance(&rt, &Desk::new(limits().renew), None) else {
        panic!("a held adapter makes no pass");
    };
    assert_eq!(answered, why);
}

/// The release's own entry is the host's source of the hash: the pin it
/// ships and the default entries it ships stand together on commit,
/// version and component, the entry names the very component the pin
/// names, and the entry gives a routes hash.
#[test]
fn the_release_gives_the_host_a_routes_hash() {
    let pinned = tehas_core::features::AdapterPin::parse(COMPONENT_PIN).expect("the pin reads");
    let (sha, _) = release_routes_sha256(COMPONENT_PIN, DEFAULT_ENTRIES, &pinned.component)
        .expect("the release's pin and entry stand together");
    assert_eq!(sha.len(), 64, "{sha}");
    assert!(
        sha.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "{sha}"
    );
}

/// The release's pin and its entry disagreeing on the component the
/// installed adapter must be holds the host: the build that ships them
/// apart is refused before any installed byte is read.
#[test]
fn an_entry_naming_another_component_than_the_pin_holds_the_host() {
    let other = release_routes_sha256(
        COMPONENT_PIN,
        &entry_edited_wasm(&"e".repeat(64)),
        &tehas_core::features::AdapterPin::parse(COMPONENT_PIN)
            .expect("the pin reads")
            .component,
    )
    .expect_err("another component in the entry");
    assert!(
        other.contains("names another component than its adapter pin"),
        "{other}"
    );
}

/// The installed component is held to the sha256 the release pins: bytes
/// beside the table that are not the pinned component hold the adapter
/// with the words the operator's `plugin` command uses.
#[test]
fn a_component_that_is_not_the_pinned_one_holds_the_host() {
    let pinned = tehas_core::features::AdapterPin::parse(COMPONENT_PIN).expect("the pin reads");
    let other = release_routes_sha256(COMPONENT_PIN, DEFAULT_ENTRIES, &"e".repeat(64))
        .expect_err("another installed component");
    assert!(
        other.contains("the component's sha256 is not the one this release pins"),
        "{other}"
    );
    // The very component the pin names answers the routes hash.
    assert!(release_routes_sha256(COMPONENT_PIN, DEFAULT_ENTRIES, &pinned.component).is_ok());
}

/// The default entries with the adapter's wasm module hashed to `sha`.
fn entry_edited_wasm(sha: &str) -> Vec<u8> {
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    all["entries"][0]["entry"]["wasm"]["dist/wasm/adapter.wasm"]["sha256"] = serde_json::json!(sha);
    all.to_string().into_bytes()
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
    // adapter. The entry the release ships names container hosts, its
    // label, its operations, its reach and its git root, which belong to
    // an adapter only, beside its docs word, its token shapes, its kit and
    // its settle time, so the plugin's world reads those null beside the routes hash and
    // origins: the refusal is the missing hash, not a field an ordinary
    // plugin's entry never carries. The policy word is
    // written from concat as the vetting module writes its worlds, so
    // the state words keep their one owner.
    let defaults = entry_edited(
        &[("policy", concat!("tehas", ":plugin@2.0.0"))],
        &[
            "routes_sha256",
            "origins",
            "container_hosts",
            "label",
            "operations",
            "reach",
            "git_root",
            "docs",
            "token_shapes",
            "kit_sha256",
            "kit_names",
            "settle_seconds",
        ],
    );
    let pinned = tehas_core::features::AdapterPin::parse(COMPONENT_PIN).expect("the pin reads");
    let why = release_routes_sha256(COMPONENT_PIN, &defaults, &pinned.component)
        .expect_err("an entry of no hash");
    assert!(why.contains("names no routes hash"), "{why}");
}

/// The release's adapter pin and its default entry naming another commit
/// or version hold the adapter with a named reason: a release that ships
/// them apart has no installed adapter to run, and none loads.
#[test]
fn a_plugin_of_another_commit_or_version_holds_the_adapter() {
    let commit = "f".repeat(40);
    let other = release_routes_sha256(
        COMPONENT_PIN,
        &entry_edited(&[("commit", commit.as_str())], &[]),
        &tehas_core::features::AdapterPin::parse(COMPONENT_PIN)
            .expect("the pin reads")
            .component,
    )
    .expect_err("another commit");
    assert!(other.contains("name another commit"), "{other}");
    let other = release_routes_sha256(
        COMPONENT_PIN,
        &entry_edited(&[("version", "9.9.9")], &[]),
        &tehas_core::features::AdapterPin::parse(COMPONENT_PIN)
            .expect("the pin reads")
            .component,
    )
    .expect_err("another version");
    assert!(other.contains("name another version"), "{other}");
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    all["entries"].as_array_mut().expect("a list").clear();
    let other = release_routes_sha256(
        COMPONENT_PIN,
        &all.to_string().into_bytes(),
        &tehas_core::features::AdapterPin::parse(COMPONENT_PIN)
            .expect("the pin reads")
            .component,
    )
    .expect_err("no entry of the adapter's plugin");
    assert!(
        other.contains("no entry of the adapter's plugin"),
        "{other}"
    );
}

/// The four words a published release gives this release: its tag, the
/// commit of its component, the sha256 of its package asset and the
/// sha256 of the component inside it. One document stands for the one
/// release the pin and the default entry must both name (the clause of
/// tehas-app/tehas-factory#4441: the entry comes from a release alone).
struct ReleaseDoc {
    tag: String,
    commit: String,
    asset: String,
    component: String,
}

/// The document of the release this checkout pins, read back from the
/// pin it ships: the fixture names no digest of its own, so it stands
/// when the real swap replaces the pin.
fn release_doc() -> ReleaseDoc {
    let pin = tehas_core::features::AdapterPin::parse(COMPONENT_PIN).expect("the pin reads");
    ReleaseDoc {
        tag: pin.tag,
        commit: pin.commit,
        asset: pin.asset,
        component: pin.component,
    }
}

/// The pin text the release would ship for document `d`.
fn pin_of(d: &ReleaseDoc) -> String {
    format!(
        "tag={}\ncommit={}\nasset-sha256={}\ncomponent-sha256={}\n",
        d.tag, d.commit, d.asset, d.component
    )
}

/// The default entry the release would ship for document `d`: the
/// version, commit and component hash carry the document's words.
fn entry_of(d: &ReleaseDoc) -> Vec<u8> {
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    let entry = all["entries"][0]["entry"]
        .as_object_mut()
        .expect("the entry is an object");
    entry["version"] = serde_json::json!(d.tag.strip_prefix('v').expect("a tag carries its v"));
    entry["commit"] = serde_json::json!(d.commit);
    entry["wasm"]["dist/wasm/adapter.wasm"]["sha256"] = serde_json::json!(d.component);
    all.to_string().into_bytes()
}

/// One published release document makes both halves of the release: the
/// pin and the default entry, and they stand together. Each arm of the
/// hold then runs when the PIN is moved off the document while the entry
/// keeps its words: another tag names the version's hold, another commit
/// the commit's, another component the entry's hold against the pin, and
/// an installed component that is not the document's its own. The
/// entry's side of this pairing was proved first, editing the entry
/// beside the release's pin; this is the pin's side, from one document.
#[test]
fn a_recorded_release_document_makes_pin_and_entry_one_release() {
    let doc = release_doc();
    assert!(
        release_routes_sha256(&pin_of(&doc), &entry_of(&doc), &doc.component).is_ok(),
        "one document makes a pin and an entry the host takes"
    );
    let mut moved = release_doc();
    moved.tag = "v9.9.9".to_string();
    let why = release_routes_sha256(&pin_of(&moved), &entry_of(&doc), &doc.component)
        .expect_err("a pin of another tag than the entry's release");
    assert!(why.contains("name another version"), "{why}");
    let mut moved = release_doc();
    moved.commit = "f".repeat(40);
    let why = release_routes_sha256(&pin_of(&moved), &entry_of(&doc), &doc.component)
        .expect_err("a pin of another commit than the entry's");
    assert!(why.contains("name another commit"), "{why}");
    let mut moved = release_doc();
    moved.component = "e".repeat(64);
    let why = release_routes_sha256(&pin_of(&moved), &entry_of(&doc), &doc.component)
        .expect_err("a pin of another component than the entry names");
    assert!(
        why.contains("names another component than its adapter pin"),
        "{why}"
    );
    let why = release_routes_sha256(&pin_of(&doc), &entry_of(&doc), &"a".repeat(64))
        .expect_err("an installed component that is not the document's");
    assert!(why.contains("not the one this release pins"), "{why}");
}

/// The release's entry of the adapter's plugin, its list word set to
/// `state` and its commit to `commit` (the hex `commit` only when it is
/// not empty), made at `at`: an older or newer sibling beside the
/// release's own entry, for the revocation arms of the take.
fn entries_with_sibling(commit: &str, at: &str, state: &str) -> Vec<u8> {
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    let entries = all["entries"].as_array_mut().expect("a list of entries");
    let mut extra = entries[0].clone();
    if !commit.is_empty() {
        extra["entry"]["commit"] = serde_json::json!(commit);
    }
    extra["entry"]["at"] = serde_json::json!(at);
    extra["entry"]["state"] = serde_json::json!(state);
    entries.insert(0, extra);
    all.to_string().into_bytes()
}

/// On a revoked commit the host falls back to the newest entry of the
/// adapter's plugin that is not revoked (4.1): the release's own entry
/// stands behind the revoked newer sibling, and the host runs it. With
/// none left the adapter is held and the hold names the cause: nothing
/// revoked runs, and a silent pass over a revoked entry is the defect
/// this law keeps out.
#[test]
fn a_revoked_default_entry_falls_back_and_none_left_holds_the_adapter() {
    let pinned = tehas_core::features::AdapterPin::parse(COMPONENT_PIN).expect("the pin reads");
    // A revoked newer sibling: the release's own entry is the newest
    // that is not revoked, and it gives the host its routes hash.
    let siblings = entries_with_sibling(&"f".repeat(40), "2026-12-20T00:00:00Z", "revoked");
    let (sha, _) = release_routes_sha256(COMPONENT_PIN, &siblings, &pinned.component)
        .expect("the newest entry that is not revoked runs");
    assert_eq!(sha.len(), 64, "{sha}");
    // With none left, the hold names the cause.
    let mut dead: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    dead["entries"][0]["entry"]["state"] = serde_json::json!("revoked");
    let why = release_routes_sha256(
        COMPONENT_PIN,
        &dead.to_string().into_bytes(),
        &pinned.component,
    )
    .expect_err("a revoked entry is no entry to run");
    assert!(why.contains("revoked"), "{why}");
}

/// An expired list keeps the last approved adapter running: the entry
/// whose list expiry has passed still gives the host the routes hash of
/// its own entry, and the installed component is still held to the pin.
/// The expiry turns off the auto-approval of new commits alone, as the
/// vetted module itself rules.
#[test]
fn an_expired_default_list_keeps_the_routes_hash_of_its_entry() {
    let pinned = tehas_core::features::AdapterPin::parse(COMPONENT_PIN).expect("the pin reads");
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    let routes = all["entries"][0]["entry"]["routes_sha256"]
        .as_str()
        .expect("the entry gives a routes hash")
        .to_string();
    all["entries"][0]["expires"] = serde_json::json!("2020-01-01T00:00:00Z");
    let (sha, _) = release_routes_sha256(
        COMPONENT_PIN,
        &all.to_string().into_bytes(),
        &pinned.component,
    )
    .expect("an expired release list still stands for its own entry");
    assert_eq!(sha, routes, "the same entry's routes hash, expired or not");
}

// The carried send's laws: the host holds a write that carries the
// figure to the readings of its own call, begin to end. The read is the
// carrier's row, the answer the relayed one, and the pair the words the
// entry's reach named. Every refusal is before the send, as invalid,
// with nothing on the wire; the transport laws stand unchanged under it.

use super::table_tests::{carrier, carrier_reach, carrier_table, CARRIER_READ, CARRIER_WRITE};
use std::collections::VecDeque;

/// The wire the carrier laws stand on: each request is answered in turn
/// from `answers`, the last answering on, and every request's URL and
/// body are kept.
struct Carrying {
    seen: Seen,
    answers: VecDeque<(u16, Vec<u8>)>,
}

impl Wire for Carrying {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let body = out.body.map(<[u8]>::to_vec).unwrap_or_default();
        self.seen
            .0
            .lock()
            .expect("one lock")
            .push((out.url.to_string(), body));
        let (status, body) = if self.answers.len() > 1 {
            self.answers.pop_front().expect("more than one answer")
        } else {
            self.answers.front().cloned().expect("an answer")
        };
        Ok(Incoming {
            status,
            headers: Vec::new(),
            body,
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The table of the carrier laws, loaded: the read and the remove under
/// one port method, the carrier named by the entry's reach.
fn carrier_table_loaded() -> Table {
    load(
        &carrier_table(),
        None,
        &carrier_reach(Some(carrier())),
        Some(REPO),
    )
    .expect("the carrier table loads")
}

/// The host's data of a pass under the carrier table, its wire answering
/// each request in turn from `answers`.
fn carrier_data(seen: &Seen, answers: Vec<(u16, Vec<u8>)>) -> Data {
    Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(carrier_table_loaded())),
        Box::new(Carrying {
            seen: seen.clone(),
            answers: answers.into(),
        }),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts")
}

/// The read of the carrier's row, item `number`.
fn carrier_read(number: &str) -> wh::Outbound {
    wh::Outbound {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: CARRIER_READ.to_string(),
        args: vec![("number".to_string(), number.to_string())],
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    }
}

/// The carrier's remove: waiting entry `no` of the instance's items,
/// the blocking item carried as `issue_id`, no body.
fn carrier_write(no: &str, figure: &str, args: Vec<(String, String)>) -> wh::Outbound {
    let args = if args.is_empty() {
        vec![
            ("no".to_string(), no.to_string()),
            ("issue_id".to_string(), figure.to_string()),
        ]
    } else {
        args
    };
    wh::Outbound {
        origin: "api".to_string(),
        method: "DELETE".to_string(),
        path: CARRIER_WRITE.to_string(),
        args,
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    }
}

/// The call of the remove, begun on the table's one method.
fn enter_unwait(d: &mut Data) {
    let args = given(&[("no", &["7"])]);
    d.enter(Some(("ticket-writes.unwait", &args)), soon());
}

/// A carried send goes on what this very call read: with the read made
/// and its answer holding the figure, the remove goes, its path
/// carrying the figure the answer gave.
#[test]
fn a_carried_send_goes_on_the_calls_own_reading() {
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    let read = wh::Host::request(&mut d, carrier_read("7"));
    assert!(read.is_ok(), "{read:?}");
    let write = wh::Host::request(&mut d, carrier_write("7", "42", Vec::new()));
    assert!(write.is_ok(), "{write:?}");
    let sent = seen.all();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[1].0,
        "https://api.example.com/repos/acme/widgets/items/7/dependencies/blocked_by/42"
    );
}

/// Without the read, the carried send is refused before its first byte:
/// the figure has no reading of this call to answer to, and nothing
/// leaves the host.
#[test]
fn a_carried_send_without_the_read_is_refused() {
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    let write = wh::Host::request(&mut d, carrier_write("7", "42", Vec::new()));
    assert!(
        matches!(write, Err(wh::Error::Refused(wh::Rule::Route))),
        "{write:?}"
    );
    assert!(seen.all().is_empty(), "nothing was sent");
}

/// The figure must be the very one the call's reading answered: another
/// figure is refused, and the refusal sends nothing beside the read.
#[test]
fn a_carried_send_of_another_figure_is_refused() {
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    let read = wh::Host::request(&mut d, carrier_read("7"));
    assert!(read.is_ok(), "{read:?}");
    for figure in ["99", "424", "4", "43", ""] {
        let write = wh::Host::request(&mut d, carrier_write("7", figure, Vec::new()));
        assert!(
            matches!(write, Err(wh::Error::Refused(wh::Rule::Route))),
            "{figure:?}: {write:?}"
        );
    }
    assert_eq!(seen.all().len(), 1, "only the read was sent");
}

/// The pair binds the item, not the names alone: a reading of one item
/// does not carry the remove of another, though it relayed the very
/// figure. The refusal is the host's, before the first byte, and sends
/// nothing beside the read.
#[test]
fn a_carried_figure_of_another_item_is_refused() {
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    let read = wh::Host::request(&mut d, carrier_read("1"));
    assert!(read.is_ok(), "{read:?}");
    let write = wh::Host::request(&mut d, carrier_write("7", "42", Vec::new()));
    assert!(
        matches!(write, Err(wh::Error::Refused(wh::Rule::Route))),
        "{write:?}"
    );
    assert_eq!(seen.all().len(), 1, "only the read was sent");
}

/// The figure is plain decimal above zero, a number the code rendered:
/// a leading zero, a zero, a sign, a point, spaces and a huge digit
/// string each name no figure and are refused, as the record of a
/// reading of zero or a text answers nothing.
#[test]
fn a_carried_figure_that_is_no_canonical_number_is_refused() {
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    let read = wh::Host::request(&mut d, carrier_read("7"));
    assert!(read.is_ok(), "{read:?}");
    for figure in [
        "042", "0", "+42", "42.0", "4.2", " 42", "42 ", "-42", "4e1", "٤٢",
    ] {
        let write = wh::Host::request(&mut d, carrier_write("7", figure, Vec::new()));
        assert!(
            matches!(write, Err(wh::Error::Refused(wh::Rule::Route))),
            "{figure:?}: {write:?}"
        );
    }
    assert_eq!(seen.all().len(), 1, "only the read was sent");
    // A reading that answers a text, or zero, or no field at all, holds
    // no figure: the record stays empty and every send is refused.
    for body in [r#"{"id": "42"}"#, r#"{"id": 0}"#, "{}", "42"] {
        let seen = Seen::default();
        let mut d = carrier_data(&seen, vec![(200, body.as_bytes().to_vec())]);
        enter_unwait(&mut d);
        let read = wh::Host::request(&mut d, carrier_read("7"));
        assert!(read.is_ok(), "{body}: {read:?}");
        let write = wh::Host::request(&mut d, carrier_write("7", "42", Vec::new()));
        assert!(
            matches!(write, Err(wh::Error::Refused(wh::Rule::Route))),
            "{body}: {write:?}"
        );
        assert_eq!(seen.all().len(), 1, "{body}: only the read was sent");
    }
}

/// The write's arguments are the pair, whole: an argument beside them,
/// a missing one, a doubled name and the figure under no name each
/// refuse the send before the first byte.
#[test]
fn a_carried_send_beyond_the_pair_is_refused() {
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    let read = wh::Host::request(&mut d, carrier_read("7"));
    assert!(read.is_ok(), "{read:?}");
    let pair = |no: &str, figure: &str| {
        vec![
            ("no".to_string(), no.to_string()),
            ("issue_id".to_string(), figure.to_string()),
        ]
    };
    let beyond = [
        (
            "an argument beside the pair",
            pair("7", "42")
                .into_iter()
                .chain([("extra".to_string(), "x".to_string())])
                .collect(),
        ),
        (
            "no write argument",
            pair("7", "42").into_iter().skip(1).collect(),
        ),
        ("no figure", pair("7", "42").into_iter().take(1).collect()),
        (
            "a doubled name",
            pair("7", "42")
                .into_iter()
                .chain([("no".to_string(), "8".to_string())])
                .collect(),
        ),
        (
            "the figure alone",
            pair("7", "42").into_iter().skip(1).rev().collect(),
        ),
    ];
    for (why, args) in beyond {
        let write = wh::Host::request(&mut d, carrier_write("7", "42", args));
        assert!(
            matches!(write, Err(wh::Error::Refused(wh::Rule::Route))),
            "{why}: {write:?}"
        );
    }
    assert_eq!(seen.all().len(), 1, "only the read was sent");
}

/// No body-position carrier names the remove route: a body could carry
/// another figure beside the path's, and the send is refused whole.
#[test]
fn a_carried_send_with_a_body_is_refused() {
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    let read = wh::Host::request(&mut d, carrier_read("7"));
    assert!(read.is_ok(), "{read:?}");
    let mut write = carrier_write("7", "42", Vec::new());
    write.body = Some(b"{\"issue_id\": 42}".to_vec());
    let answer = wh::Host::request(&mut d, write);
    assert!(
        matches!(answer, Err(wh::Error::Refused(wh::Rule::Body))),
        "{answer:?}"
    );
    assert_eq!(seen.all().len(), 1, "only the read was sent");
}

/// Two readings under identical arguments answering apart refuse every
/// carried send alike: the record no longer names one figure, and no
/// figure of it can be held to the call.
#[test]
fn two_readings_that_answer_apart_refuse_the_send() {
    let seen = Seen::default();
    let mut d = carrier_data(
        &seen,
        vec![
            (200, br#"{"id": 42}"#.to_vec()),
            (200, br#"{"id": 99}"#.to_vec()),
        ],
    );
    enter_unwait(&mut d);
    for _ in 0..2 {
        let read = wh::Host::request(&mut d, carrier_read("7"));
        assert!(read.is_ok(), "{read:?}");
    }
    for figure in ["42", "99"] {
        let write = wh::Host::request(&mut d, carrier_write("7", figure, Vec::new()));
        assert!(
            matches!(write, Err(wh::Error::Refused(wh::Rule::Route))),
            "{figure}: {write:?}"
        );
    }
    assert_eq!(seen.all().len(), 2, "only the two reads were sent");
    // Two readings under one set of arguments answering as one do not
    // taint the record: the same figure twice is still the one figure.
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    for _ in 0..2 {
        let read = wh::Host::request(&mut d, carrier_read("7"));
        assert!(read.is_ok(), "{read:?}");
    }
    let write = wh::Host::request(&mut d, carrier_write("7", "42", Vec::new()));
    assert!(write.is_ok(), "{write:?}");
    assert_eq!(seen.all().len(), 3, "the remove went after the two reads");
}

/// The record stands begin to end of one call: what one call read
/// never serves a write of the next, and the next call reads again for
/// its own.
#[test]
fn no_reading_of_one_call_serves_the_write_of_the_next() {
    let seen = Seen::default();
    let mut d = carrier_data(&seen, vec![(200, br#"{"id": 42}"#.to_vec())]);
    enter_unwait(&mut d);
    let read = wh::Host::request(&mut d, carrier_read("7"));
    assert!(read.is_ok(), "{read:?}");
    // The next call begins with an empty record of its own.
    enter_unwait(&mut d);
    let write = wh::Host::request(&mut d, carrier_write("7", "42", Vec::new()));
    assert!(
        matches!(write, Err(wh::Error::Refused(wh::Rule::Route))),
        "the last call's reading is none of this one: {write:?}"
    );
    assert_eq!(seen.all().len(), 1, "only the first call's read was sent");
    // This call reads, and its own reading holds its own send.
    let read = wh::Host::request(&mut d, carrier_read("7"));
    assert!(read.is_ok(), "{read:?}");
    let write = wh::Host::request(&mut d, carrier_write("7", "42", Vec::new()));
    assert!(write.is_ok(), "{write:?}");
    assert_eq!(seen.all().len(), 3);
}

/// No transport exception attaches to a carried send: a lawful one
/// meets the wire's fault as any send does, with the fault's own words
/// and nothing of the carrier in them.
#[test]
fn the_carried_send_inherits_the_transport_laws() {
    let seen = Seen::default();
    let mut d = carrier_data(
        &seen,
        vec![(200, br#"{"id": 42}"#.to_vec()), (500, b"gone".to_vec())],
    );
    enter_unwait(&mut d);
    let read = wh::Host::request(&mut d, carrier_read("7"));
    assert!(read.is_ok(), "{read:?}");
    // The wire answers 500 to the remove: the answer is the origin's
    // own status, relayed as the funnel relays it, refused by no law of
    // the carrier.
    let write = wh::Host::request(&mut d, carrier_write("7", "42", Vec::new()));
    assert_eq!(write.expect("a relayed answer").status, 500);
    assert_eq!(seen.all().len(), 2);
}

/// The published component, beside the release this checkout ships: the
/// component the pin names, with the routes table and the operations the
/// release carries, opened through the real `open` on the shipped pin
/// and default entries — the table loaded for the instance's repository
/// through `Table::load`, and the host standing on it. The pin-world
/// check fetches the release, holds it to the pin's digests, stages the
/// three files beside the component and names the staging directory in
/// `TEHAS_PINWORLD_DIR`; the law is an ignored one, for it needs those
/// files.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_starts_the_adapter_host() {
    let dir = super::pinworld_laws::staged();
    let wasm = std::path::Path::new(&dir).join("adapter.wasm");
    let rt = Runtime::open_held(
        &wasm,
        "i",
        &[],
        Some("tehas-app/tehas-factory"),
        Held::Pinned {
            pin: COMPONENT_PIN.to_string(),
            defaults: DEFAULT_ENTRIES.to_vec(),
        },
    )
    .expect("the engine starts");
    if let Some(why) = rt.held() {
        panic!("the published component does not start the adapter host: {why}");
    }
    assert!(
        rt.table.is_some(),
        "the published table loads and the host starts on it"
    );
}

/// A wire answering 200 with each scripted body in turn, keeping the
/// address of every request it was handed. It streams nothing itself:
/// the host's path reaches it through the trait's default `send_into`,
/// which reads the answer and checks it before any byte is passed on.
struct Streaming {
    answers: Mutex<VecDeque<Vec<u8>>>,
    seen: Seen,
}

impl Wire for Streaming {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.seen
            .0
            .lock()
            .expect("one lock")
            .push((out.url.to_string(), Vec::new()));
        let body = self
            .answers
            .lock()
            .expect("one lock")
            .pop_front()
            .expect("the law scripted every answer");
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body,
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The row's expect size walls the stream, the port's limit above it
/// doing nothing to widen that wall (10.2, tehas-app/tehas-factory#5557):
/// an answer longer than the row expects ends the call; the answer the
/// row expects of reaches the caller's writer whole, and the request
/// left on the row's host and path. Where a wire reads the answer whole
/// before passing any byte on, as this law's scripted one does, the
/// writer stays empty: nothing is ever passed on of an answer too long.
/// Where a wire streams, as the gateway and the direct road do, the
/// bytes already written stay written, past the row's wall and all: the
/// answer never said it was whole, and the caller throws those bytes
/// away with the refused call, for a file stands only where the answer
/// says the whole of it arrived. This law's wire is the whole-read one,
/// so its writer may be read empty.
#[test]
fn a_download_answer_longer_than_the_row_expects_leaves_no_file() {
    let seen = Seen::default();
    let route = sink_row(
        "BoardBlob",
        Some("GET"),
        Some("/files/blob.bin/{asset}"),
        Some("application/octet-stream"),
        Some("16"),
    );
    let table = load(
        &table_file(&[route], &[("code-host.download", &["BoardBlob"])]),
        None,
        &corpus_reach(),
        Some(REPO),
    )
    .expect("the row of all four words loads");
    let wire = Streaming {
        answers: Mutex::new(vec![vec![b'x'; 64], b"12345678".to_vec()].into()),
        seen: seen.clone(),
    };
    let mut d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(table)),
        Box::new(wire),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    let args = given(&[("asset", &["4711"])]);
    d.enter(Some(("code-host.download", &args)), soon());
    let ask = || wh::Outbound {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: "/files/blob.bin/{asset}".to_string(),
        args: vec![("asset".to_string(), "4711".to_string())],
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    };
    // The port's limit stands far above the row's sixteen: the row's own
    // size is the wall, and the sixty-four-byte answer crosses it.
    let mut have: Vec<u8> = Vec::new();
    let out = Sinks::request_sink(&mut d, ask(), 1 << 20, &mut have);
    assert!(
        out.is_err(),
        "the answer longer than the row expects ends the call: {out:?}"
    );
    assert!(
        have.is_empty(),
        "nothing stands where no file was earned: {} bytes written",
        have.len()
    );
    // The answer the row expects of reaches the writer whole.
    let out = Sinks::request_sink(&mut d, ask(), 1 << 20, &mut have);
    assert!(out.is_ok(), "the row-sized answer arrives: {out:?}");
    assert_eq!(have, b"12345678", "the bytes reach the caller's writer");
    let sent = seen.all();
    assert_eq!(
        sent.len(),
        2,
        "two requests went out, the cut one and the whole one"
    );
    assert_eq!(
        sent[0].0, "https://api.example.com/files/blob.bin/4711",
        "the request went on the row's path with the word the component gave"
    );
}

/// The five credential calls on the published entry, not a fixture: the
/// host's desk asks each of the five over the entry the release ships,
/// and none is refused at the entry for want of a row — the published
/// entry carries the rows that name them, and the calls run on them.
/// Without the plan from the rows every one of them dies refused, for
/// the published table names no method of the five (tehas-app/tehas-factory#5533).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_entry_plans_the_five_credential_calls() {
    use super::CredentialDesk;
    use tehas_adapter_api::credential::{Args, CredentialHost, Method};
    use tehas_adapter_api::sockets::Socket;
    let dir = super::pinworld_laws::staged();
    let wasm = std::path::Path::new(&dir).join("adapter.wasm");
    let rt = Runtime::open_held(
        &wasm,
        "i",
        &[],
        Some("tehas-app/tehas-factory"),
        Held::Pinned {
            pin: COMPONENT_PIN.to_string(),
            defaults: DEFAULT_ENTRIES.to_vec(),
        },
    )
    .expect("the engine starts");
    assert!(
        rt.held().is_none(),
        "the published component starts the host"
    );
    let d = CredentialDesk::new(Arc::new(rt), None, false);
    let args = Args {
        scope: None,
        name: None,
        code: None,
        back: None,
    };
    for method in [
        Method::App,
        Method::IsGroup,
        Method::Mint,
        Method::SignedIn,
        Method::AppMade,
    ] {
        let ended = d.credential(
            Socket::Cycle,
            method,
            &args,
            None,
            None,
            &Desk::new(limits().renew),
        );
        assert!(
            !matches!(
                ended,
                Err(tehas_ports::Outcome::Refused(tehas_ports::Refusal::Unsupported))
            ),
            "the published entry carries the rows of {}: it is planned, not refused at the entry. {ended:?}",
            method.word()
        );
    }
}

/// The methods of the published table stay closed over the five: the
/// installed routes file names no method of a credentials word, so the
/// rows of the vetted entry answer the five to the host's desk alone,
/// and nothing of the published component can plan one of them
/// (tehas-app/tehas-factory#5533).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_table_names_no_credential_call() {
    let dir = super::pinworld_laws::staged();
    let bytes = std::fs::read(std::path::Path::new(&dir).join("dist/routes.json"))
        .expect("the published routes file is staged");
    let all: serde_json::Value =
        serde_json::from_slice(&bytes).expect("the published routes file reads");
    let methods = all["methods"]
        .as_object()
        .expect("the table's methods stand as a map");
    for name in methods.keys() {
        assert!(
            !name.starts_with("credentials."),
            "the published table names a credential call: {name}"
        );
    }
}

/// Each request's URL and the accept it went out with.
type Accepted = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// A wire that answers every request 200 with `body`, and keeps what it
/// was sent in `seen`.
struct Accepting {
    body: Vec<u8>,
    seen: Accepted,
}

impl Wire for Accepting {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let accept = out
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("accept"))
            .map(|(_, v)| v.clone());
        self.seen
            .lock()
            .expect("one lock")
            .push((out.url.to_string(), accept));
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: self.body.clone(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// A download row is the calling method's own: where a JSON read of
/// another method stands on the sink's origin, method and path, as a
/// change's read and its diff do, the diff streams on its own row with
/// that row's accept, and a parsed request of the diff on that path is
/// still refused as a download, while the change's read of the same
/// path is answered as JSON (tehas-app/tehas-factory#5666).
#[test]
fn a_sink_beside_a_json_read_of_one_path_streams_for_its_own_method() {
    let path = format!("{}/items/{{item}}", laws_doc("root"));
    let vars = "{\"name\": \"owner\", \"ty\": \"text(100)\", \"source\": \"instance\"}, {\"name\": \"repo\", \"ty\": \"text(100)\", \"source\": \"instance\"}, {\"name\": \"item\", \"ty\": \"number\", \"source\": \"adapter\"}";
    let read = format!(
        "{{\"operation\": \"items.get\", \"kind\": \"rest\", \"method\": \"GET\", \"path\": \"{path}\", \"origin\": \"api\", \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": [{vars}]}}"
    );
    let accept = "application/vnd.laws.diff";
    let diff = format!(
        "{{\"operation\": \"items.diff\", \"kind\": \"sink\", \"method\": \"GET\", \"path\": \"{path}\", \"origin\": \"api\", \"accept\": \"{accept}\", \"expect_size\": \"4096\", \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": [{vars}]}}"
    );
    let table = load(
        &table_file(
            &[read, diff],
            &[
                ("code-host.change", &["items.get"]),
                ("code-host.diff", &["items.diff"]),
            ],
        ),
        None,
        &corpus_reach(),
        Some(REPO),
    )
    .expect("the read and the sink of one path load");
    let seen = Accepted::default();
    let mut d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(table)),
        Box::new(Accepting {
            body: b"+++ notes.txt\n".to_vec(),
            seen: seen.clone(),
        }),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    let ask = || wh::Outbound {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: path.clone(),
        args: vec![("item".to_string(), "7".to_string())],
        query: Vec::new(),
        headers: vec![("accept".to_string(), "text/plain".to_string())],
        body: None,
    };
    let args = given(&[("item", &["7"])]);
    d.enter(Some(("code-host.diff", &args)), soon());
    let mut have: Vec<u8> = Vec::new();
    let out = Sinks::request_sink(&mut d, ask(), 1 << 20, &mut have);
    assert!(out.is_ok(), "the diff streams on its own row: {out:?}");
    assert_eq!(have, b"+++ notes.txt\n", "the bytes reach the writer");
    let parsed = wh::Host::request(&mut d, ask());
    assert!(
        matches!(parsed, Err(wh::Error::Refused(wh::Rule::Route))),
        "the diff's row is a download, never a parsed answer: {parsed:?}"
    );
    d.enter(Some(("code-host.change", &args)), soon());
    let read = wh::Host::request(&mut d, ask());
    assert!(read.is_ok(), "the change's read is answered: {read:?}");
    let sent = seen.lock().expect("one lock").clone();
    assert_eq!(sent.len(), 2, "the diff and the read went out: {sent:?}");
    assert_eq!(
        sent[0],
        (
            format!(
                "https://api.example.com{}/items/7",
                laws_doc("root")
                    .replace("{owner}", "acme")
                    .replace("{repo}", "widgets")
            ),
            Some(accept.to_string())
        ),
        "the diff went out on its row's path with its row's accept"
    );
}
