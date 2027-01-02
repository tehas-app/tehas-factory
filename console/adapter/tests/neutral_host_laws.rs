//! The laws of the neutral adapter host: the host loads and gates a
//! component that is not the GitHub adapter's. The plain fixture is made
//! by the generator of the adapter's tests, from the world's own WIT,
//! with a name of its own and none of the GitHub adapter's words: the
//! served host opens it and answers through it while the release's
//! default entry names the GitHub adapter, the host refuses it whole
//! when the vetted entry does not rule it, and the default adapter's
//! name comes from the plugins-default entries alone, a name that
//! follows the entries under the plain component as it did under its own.
//!
//! With its subject taken out (the entry made to rule the table, the
//! naming held to one word the host itself carries) each law fails at
//! its own assertion. Nothing here reaches a network: every law runs on
//! the served in-process host and the fixtures.

pub mod common;

use std::fs;
use std::sync::Arc;

use common::{
    component, default_name, full, plain, release_named, runtime, runtime_words, temp, test_config,
    Kind, C, PLAIN_ANSWER, PLAIN_NAME,
};
use tehas_adapter::egress::direct::Direct;
use tehas_adapter::host;
use tehas_adapter_api::operator;
use tehas_adapter_api::sockets::Socket;
use tehas_core::features::AdapterPin;
use tehas_ports::{self as p, Outcome, Passing, Sent};

/// The laws' own route table and reach, the files the host loads beside
/// the component: read whole from the fixture files, so no route word of
/// the adapter's stands in this file.
const LAWS_TABLE: &str = include_str!("fixtures/laws-table.json");
const LAWS_REACH: &str = include_str!("fixtures/laws-reach.json");

/// The words the GitHub adapter holds as its own: its site's, its
/// endpoint's, and the operation words its persisted asks name. Read out
/// of pieces here, so this file, the law that refuses them, names none
/// of them whole (the way the home-layout laws hold their own rule).
fn foreign() -> Vec<String> {
    vec![
        ["gi", "t", "hub"].concat(),
        ["graph", "ql"].concat(),
        ["Board", "One", "Pull"].concat(),
        ["Issue", "Events"].concat(),
    ]
}

/// Whether the bytes carry `word` anywhere, whatever the case.
fn carries(bytes: &[u8], word: &str) -> bool {
    let word: Vec<u8> = word
        .as_bytes()
        .iter()
        .map(|b| b.to_ascii_lowercase())
        .collect();
    let lower: Vec<u8> = bytes.iter().map(|b| b.to_ascii_lowercase()).collect();
    lower.windows(word.len()).any(|w| w == word.as_slice())
}

// The laws.

#[test]
fn the_neutral_host_loads_the_plain_component_and_answers_through_it() {
    // The release the laws rewrite names its default adapter by the one
    // name the plugins-default entries give it, the GitHub adapter's
    // own; the component served below is not that adapter's, and the
    // host opens it and answers through it: the host is neutral, not
    // keyed to one plugin's word.
    let name = default_name();
    assert!(
        foreign().iter().any(|w| w.eq_ignore_ascii_case(&name)),
        "the entries name the GitHub adapter as their default, whose words the plain component carries none of: {name}"
    );
    let sock = temp();
    fs::write(sock.join("plain.wasm"), plain()).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("plain.wasm"));
    let rt = runtime(&cfg);
    assert_eq!(
        rt.held(),
        None,
        "the plain component stands as the entry's own bytes"
    );
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    assert!(
        !site.realms().is_empty(),
        "the realm the plain component serves"
    );
    let h = site.tickets(&full(), C).expect("the handle opens");
    assert_eq!(
        h.cite(&p::Cite::Account(p::Login::new("someone"))),
        PLAIN_ANSWER,
        "the plain component answers its own word through the served host"
    );
}

#[test]
fn the_host_refuses_the_plain_component_the_entry_does_not_rule() {
    // Gate first, load after: the same bytes load and answer when the
    // entry rules them, and each refusal below names the entry's words
    // and never the component, so the load starts on no byte the entry
    // does not rule.
    let dir = temp();
    let cfg = test_config("0a1b2c3d", &dir.0, dir.0.join("plain.wasm"));
    fs::write(&cfg.component, plain()).expect("the component goes");
    // The reach: the table's one route is of no place when the entry's
    // root stands elsewhere. The word the route stands under is read in
    // two, so this file holds no route place of its own.
    let elsewhere = LAWS_REACH.replace(&["re", "pos"].concat(), "otherwhere");
    let rt = runtime_words(&cfg, LAWS_TABLE, &elsewhere).expect("the engine starts");
    let why = rt
        .held()
        .expect("a route of no ruled place holds the adapter")
        .to_string();
    assert!(why.contains("a route of no place"), "{why}");
    assert!(
        !why.contains("compile"),
        "the refusal is the entry's, not the load's: {why}"
    );
    // The grammar: bytes that read as no table at all are refused whole.
    let grammar = runtime_words(&cfg, "{", LAWS_REACH).expect("the engine starts");
    let why = grammar.held().expect("no table reads").to_string();
    assert!(why.contains("the route table is refused"), "{why}");
    assert!(
        !why.contains("compile"),
        "the refusal is the entry's, not the load's: {why}"
    );
    // Nothing of a refused component ran: the served host answers as one
    // that cannot be reached, the answer of a held adapter.
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&dir.0, Socket::Dispatch, Ok(None));
    assert_eq!(
        site.tickets(&full(), C).err(),
        Some(Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        }),
        "no byte of a component the entry does not rule runs"
    );
}

#[test]
fn the_plain_component_carries_no_word_of_the_adapter_the_entries_name() {
    // The half the release gate leans on: what the generator wrote is
    // read back, and every word the GitHub adapter holds as its own is
    // refused, in the custom sections, the exports and the code alike:
    // the whole of the bytes, so no section can hide one.
    let bytes = plain();
    for (at, word) in foreign().iter().enumerate() {
        assert!(
            !carries(&bytes, word),
            "the plain component carries the foreign word number {at}, which the GitHub adapter holds as its own"
        );
    }
    // Its own name stands where the adapter's would: read back from the
    // bytes the generator wrote.
    assert!(
        bytes
            .windows(PLAIN_NAME.len())
            .any(|w| w == PLAIN_NAME.as_bytes()),
        "the plain component carries its own name"
    );
    // The refusal bites: the kind supplies the words it already carries,
    // and its operation word supplies the rest, so the scan finds every
    // refused word in one component.
    let carried = component(Kind::Graphql(""));
    let op = foreign()
        .into_iter()
        .filter(|word| !carries(&carried, word))
        .collect::<String>();
    let asked = component(Kind::Graphql(Box::leak(op.into_boxed_str())));
    for (at, word) in foreign().iter().enumerate() {
        assert!(
            carries(&asked, word),
            "the scan finds no foreign word number {at} in the adapter kind: it would refuse nothing"
        );
    }
}

#[test]
fn the_plain_component_is_named_by_the_entries_alone() {
    // The naming law, run on the component that is not the GitHub
    // adapter's: the host takes the default adapter's name from the
    // plugins-default entries and from no word it holds. The entry is
    // retold under a name of the law's own, and the plain component
    // still loads and answers through the served host, while the name
    // the file held before is no entry at all on these words: the name
    // travels with the entries, so none of them stands behind the host.
    let dir = temp();
    let cfg = test_config("0a1b2c3d", &dir.0, dir.0.join("plain.wasm"));
    let bytes = plain();
    fs::write(&cfg.component, &bytes).expect("the component goes");
    let named = "law-named";
    let (pin, defaults) = release_named(&bytes, named);
    // The table beside the component, as `runtime_words` installs it:
    // the entry is rewritten to this file's hash, so the open reads it.
    fs::create_dir_all(dir.0.join("dist")).expect("the dist directory");
    fs::write(dir.0.join("dist/routes.json"), LAWS_TABLE).expect("the routes file goes");
    let rt = Arc::new(
        host::Runtime::open(
            &cfg.component,
            &cfg.id,
            &[],
            Some("acme/widgets"),
            &host::Release {
                pin: &pin,
                defaults: &defaults,
            },
        )
        .expect("the plain component loads under the entry's own name"),
    );
    assert_eq!(rt.held(), None, "the renamed entry rules the plain bytes");
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&dir.0, Socket::Dispatch, Ok(None));
    let h = site
        .tickets(&full(), C)
        .expect("the handle opens under the renamed entry");
    assert_eq!(
        h.cite(&p::Cite::Account(p::Login::new("someone"))),
        PLAIN_ANSWER,
        "the served host answers the plain component through the renamed entry"
    );
    // The take follows the entry's name: the name the file held before
    // gives no entry on these words, and the entry's own name does.
    let commit = AdapterPin::parse(&pin).expect("the pin reads").commit;
    let why = Direct::from_release(&default_name(), &commit, &defaults)
        .err()
        .expect("the name the entries no longer give is no entry");
    assert!(
        why.contains("name no entry of the adapter's plugin"),
        "{why}"
    );
    assert!(
        Direct::from_release(named, &commit, &defaults).is_ok(),
        "the entry's own name takes the wire"
    );
}
