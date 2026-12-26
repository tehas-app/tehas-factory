//! The supervisor's list and the program's calls hold each other: what the
//! list lets through is asked by a command here, or stands below by name.

use std::collections::BTreeSet;

use tehas_adapter_api::sockets::Port;
use tehas_forge_supervise::allow::ROWS;

use crate::containment::source;

/// The rows no command asks yet, each with its reason. The list only
/// shrinks: a row that a command asks leaves it, and none joins it.
const UNASKED: [(Port, &str, &str); 3] = [
    (
        Port::CodeHostWrites,
        "set-draft",
        "`gh pr ready` is of the subset, and is refused in the program until an adapter serves it",
    ),
    (
        Port::Blueprints,
        "untold",
        "served for the subset's `issue view`; empty on the factory's own account, so not asked",
    ),
    (
        Port::CodeHost,
        "untold",
        "served for the subset's `pr view`; empty on the factory's own account, so not asked",
    ),
];

/// A port's name in the source, and a method.
type Named = (String, String);

fn named(port: Port, method: &str) -> Named {
    (format!("{port:?}"), method.to_string())
}

/// The calls of `text`, the source of `calls.rs`: each with the function
/// that makes it. A call whose port or method is not written out where it is
/// made cannot be read, and fails here.
fn calls_of(text: &str) -> Vec<(String, Named)> {
    let code: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect();
    let code = code.join("\n");
    let mut all = Vec::new();
    for part in code.split("\npub fn ").skip(1) {
        let name = part.split(['(', '<']).next().expect("a name");
        for (at, word) in part.match_indices("made(") {
            let mut words = part[at + word.len()..].split(',').map(str::trim);
            let port = words.next().and_then(|w| w.strip_prefix("Port::"));
            let method = words
                .next()
                .and_then(|w| w.strip_prefix('"')?.strip_suffix('"'));
            let (Some(port), Some(method)) = (port, method) else {
                panic!("{name}: a call without its port and method written out");
            };
            all.push((name.to_string(), (port.to_string(), method.to_string())));
        }
    }
    all
}

/// Every call a command of the program makes.
fn asked() -> BTreeSet<Named> {
    let source = source();
    let makes: Vec<&String> = source
        .iter()
        .filter(|(_, text)| text.contains("Ask::new("))
        .map(|(path, _)| path)
        .collect();
    assert!(
        matches!(&makes[..], [one] if one.ends_with("src/calls.rs")),
        "a call is made outside calls.rs: {makes:?}"
    );
    let (_, text) = source
        .iter()
        .find(|(path, _)| path.ends_with("src/calls.rs"))
        .expect("the calls");
    let calls = calls_of(text);
    for (name, _) in &calls {
        let used = format!("calls::{name}(");
        assert!(
            source.iter().any(|(_, text)| text.contains(&used)),
            "no command makes the call {name}"
        );
    }
    calls.into_iter().map(|(_, call)| call).collect()
}

/// A row that nothing asks is a door nobody watches, and a call without its
/// row is refused to the command that makes it.
#[test]
fn every_row_is_asked_or_an_exception_and_every_call_has_its_row() {
    let asked = asked();
    let rows: BTreeSet<Named> = ROWS.iter().map(|r| named(r.port, r.method)).collect();
    let spared: BTreeSet<Named> = UNASKED.iter().map(|(p, m, _)| named(*p, m)).collect();
    let less = |a: &BTreeSet<Named>, b: &BTreeSet<Named>| -> Vec<Named> {
        a.difference(b).cloned().collect()
    };
    let none: [Named; 0] = [];
    assert_eq!(less(&asked, &rows), none, "asked, and on no row");
    let unasked = less(&rows, &asked);
    let unasked: BTreeSet<Named> = unasked.into_iter().collect();
    assert_eq!(less(&unasked, &spared), none, "a row nothing asks");
    assert_eq!(less(&spared, &unasked), none, "no exception any more");
    assert!(UNASKED.iter().all(|(_, _, why)| !why.is_empty()));
}
