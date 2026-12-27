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
        "names what the reads leave out: nothing on the factory's own account, and on a person's \
         own who last edited a text, which `issue view` does not show",
    ),
    (
        Port::CodeHost,
        "untold",
        "names what the reads leave out: nothing on the factory's own account, and on a person's \
         own who last edited a text and what a change closes, which `pr view` does not show",
    ),
];

/// A port's name in the source, and a method.
type Named = (String, String);

fn named(port: Port, method: &str) -> Named {
    (format!("{port:?}"), method.to_string())
}

/// What stands behind each word `made` of `part`: the arguments of its call,
/// with or without the type of its answer written out. Any other use of the
/// word, such as `made` under another name, cannot be read, and fails here.
fn made_in<'a>(name: &str, part: &'a str) -> Vec<&'a str> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut all = Vec::new();
    for (at, made) in part.match_indices("made") {
        let after = &part[at + made.len()..];
        if part[..at].ends_with(word) || after.starts_with(word) {
            continue;
        }
        let after = after.trim_start();
        let call = match after.strip_prefix("::") {
            None => after,
            Some(typed) => {
                let mut depth = 0;
                let end = typed.find(|c| {
                    depth += i32::from(c == '<') - i32::from(c == '>');
                    depth == 0
                });
                end.map_or("", |end| typed[end + 1..].trim_start())
            }
        };
        let Some(args) = call.strip_prefix('(') else {
            panic!("{name}: `made` is not called here, so what it asks cannot be read");
        };
        all.push(args);
    }
    all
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
        for args in made_in(name, part) {
            let mut words = args.split(',').map(str::trim);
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

/// However a call is written it is read, or fails as unreadable.
#[test]
fn a_call_with_its_answers_type_written_out_is_read() {
    let of = |call: &str| calls_of(&format!("\npub fn one() -> Made<X> {{\n    {call}\n}}\n"));
    let want = vec![("one".to_string(), named(Port::Tickets, "marks"))];
    for call in ["made", "made::<()>", "made::<Whole<MarkHeld>>"] {
        let call = format!("{call}(Port::Tickets, \"marks\", None, &())");
        assert_eq!(of(&call), want, "{call}");
    }
    for call in ["let f = made; f(Port::Tickets)", "made::<()>(port, word)"] {
        let read = std::panic::catch_unwind(|| of(call));
        assert!(read.is_err(), "{call}");
    }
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
