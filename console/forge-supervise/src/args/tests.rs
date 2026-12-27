use tehas_adapter_api::frame::Item;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::{decode, encode};
use tehas_ports as p;

use super::*;
use crate::allow::ROWS;

fn bp(n: u64) -> p::BlueprintNo {
    p::BlueprintNo::new(n).expect("a number")
}

fn ch(n: u64) -> p::ChangeNo {
    p::ChangeNo::new(n).expect("a number")
}

fn args(call: Result<Call, Unsent>) -> Item {
    match call {
        Ok(Call::Args(item)) => item,
        other => panic!("{other:?}"),
    }
}

/// `item` with a member added to the map at its top, or to the first
/// map of a list.
fn with_member(item: Item, key: &str, value: Item) -> Item {
    match item {
        Item::Map(mut entries) => {
            entries.push((key.to_string(), value));
            Item::Map(entries)
        }
        Item::List(mut items) => {
            if let Some(first) = items.first_mut() {
                *first = with_member(first.clone(), key, value);
            }
            Item::List(items)
        }
        other => other,
    }
}

/// Every text an item holds, keys among them.
fn texts(item: &Item, into: &mut Vec<String>) {
    match item {
        Item::Text(t) => into.push(t.clone()),
        Item::List(items) => items.iter().for_each(|i| texts(i, into)),
        Item::Map(entries) => entries.iter().for_each(|(k, v)| {
            into.push(k.clone());
            texts(v, into);
        }),
        _ => {}
    }
}

fn new_blueprint(body: p::Body, markers: Vec<p::Marker>) -> Item {
    encode(&(p::NewBlueprint {
        title: "t".to_string(),
        body,
        markers,
    },))
    .expect("encodes")
}

#[test]
fn a_summed_body_is_refused_and_markers_are_dropped() {
    let summed = p::Body::Summed(p::Sum {
        sha256: p::Sha256::new("a".repeat(64)).expect("a sum"),
        len: 3,
    });
    let open = retyped(
        Port::BlueprintWrites,
        "open-blueprint",
        &new_blueprint(summed, vec![]),
    );
    assert_eq!(open, Err(Unsent::Summed));
    let marked = new_blueprint(p::Body::Text("b".to_string()), vec![p::Marker::HoldCleared]);
    let sent = args(retyped(Port::BlueprintWrites, "open-blueprint", &marked));
    let (new,): (p::NewBlueprint,) = decode(&sent).expect("reads");
    assert!(new.markers.is_empty());
    assert_eq!(new.body, p::Body::Text("b".to_string()));

    let comment = encode(&(bp(4), "hi", vec![p::Marker::HoldCleared])).expect("encodes");
    let sent = args(retyped(Port::BlueprintWrites, "comment", &comment));
    let (_, _, markers): (p::BlueprintNo, String, Vec<p::Marker>) = decode(&sent).expect("reads");
    assert!(markers.is_empty());

    let edit = p::MarkerEdit {
        set: vec![p::Marker::HoldCleared],
        drop: vec![],
    };
    let change = encode(&(ch(5), Some("t"), None::<String>, edit)).expect("encodes");
    let sent = args(retyped(Port::CodeHostWrites, "edit-change", &change));
    let (_, _, _, markers): (p::ChangeNo, Option<String>, Option<String>, p::MarkerEdit) =
        decode(&sent).expect("reads");
    assert_eq!(markers, p::MarkerEdit::default());

    let note = encode(&(ch(5), "hi", vec![p::Marker::HoldCleared])).expect("encodes");
    let sent = args(retyped(Port::CodeHostWrites, "comment-change", &note));
    let (_, _, markers): (p::ChangeNo, String, Vec<p::Marker>) = decode(&sent).expect("reads");
    assert!(markers.is_empty());
}

#[test]
fn an_edit_ignores_the_containers_revision_and_markers() {
    let edit = p::MarkerEdit {
        set: vec![p::Marker::HoldCleared],
        drop: vec![],
    };
    let asked = encode(&(
        bp(9),
        Some("t"),
        Some("b"),
        edit,
        p::Revision::new("theirs"),
    ))
    .expect("encodes");
    assert_eq!(
        retyped(Port::BlueprintWrites, "edit", &asked),
        Ok(Call::EditAt {
            no: bp(9),
            title: Some("t".to_string()),
            body: Some("b".to_string()),
        })
    );
    let sent = edit_at(bp(9), Some("t"), Some("b"), &p::Revision::new("read")).expect("encodes");
    type Edit = (
        p::BlueprintNo,
        Option<String>,
        Option<String>,
        p::MarkerEdit,
        p::Revision,
    );
    let (no, _, _, markers, since): Edit = decode(&sent).expect("reads");
    assert_eq!(
        (no, markers, since.as_str()),
        (bp(9), p::MarkerEdit::default(), "read")
    );
    let mut words = Vec::new();
    texts(&sent, &mut words);
    assert!(!words.iter().any(|w| w == "theirs"));
}

#[test]
fn a_member_the_type_does_not_name_is_not_sent() {
    let new = p::NewChange {
        head: p::Branch::new("work").expect("a branch"),
        base: p::Branch::new("main").expect("a branch"),
        title: "t".to_string(),
        body: p::Body::Text("b".to_string()),
        draft: false,
        closes: vec![],
    };
    let asked = encode(&(new,)).expect("encodes");
    let smuggled = with_member(asked, "token", Item::Text("ghp_smuggled".to_string()));
    let smuggled = with_member(smuggled, "scope", Item::Text("full".to_string()));
    let sent = args(retyped(Port::CodeHostWrites, "open-change", &smuggled));
    let mut words = Vec::new();
    texts(&sent, &mut words);
    for word in ["token", "ghp_smuggled", "scope", "full"] {
        assert!(!words.iter().any(|w| w == word), "{word} was sent");
    }
}

#[test]
fn arguments_that_do_not_read_are_unsent() {
    let junk = Item::Map(vec![("x".to_string(), Item::Int(1))]);
    for row in ROWS {
        let got = retyped(row.port, row.method, &junk);
        // A method of no arguments reads none.
        if !matches!(row.method, "facts" | "merge-ways" | "me") {
            assert_eq!(got, Err(Unsent::Unread), "{}", row.method);
        }
    }
    assert_eq!(
        retyped(Port::CodeHost, "tag", &Item::Null),
        Err(Unsent::Unlisted)
    );
    assert_eq!(
        retyped(Port::Board, "work-item", &Item::Null),
        Err(Unsent::Unlisted)
    );
}

#[test]
fn every_row_of_the_list_reads_its_arguments() {
    for row in ROWS {
        let got = retyped(row.port, row.method, &Item::Null);
        assert_ne!(
            got,
            Err(Unsent::Unlisted),
            "{}.{}",
            row.port.name(),
            row.method
        );
    }
    let asked = encode(&(ch(3), p::Bound::new(5).expect("a bound"))).expect("encodes");
    let read = args(retyped(Port::CodeHostWrites, "change", &asked));
    let (no, _): (p::ChangeNo, p::Bound) = decode(&read).expect("reads");
    assert_eq!(no, ch(3));
    let ways = args(retyped(Port::CodeHost, "merge-ways", &Item::Null));
    assert_eq!(ways, Item::Null);
}

#[test]
fn a_revision_is_read_from_the_blueprints_answer() {
    let failed = |why: p::Outcome| {
        let read: p::Got<p::Blueprint> = Err(why);
        revision_of(&encode(&read).expect("encodes"))
    };
    for why in [
        p::Outcome::NotFound,
        p::Outcome::Forbidden,
        p::Outcome::SignedOut,
        p::Outcome::Unread(p::Unread::Cut),
        p::Outcome::Refused(p::Refusal::Invalid),
    ] {
        assert_eq!(failed(why.clone()), Err(why));
    }
    assert_eq!(
        revision_of(&Item::Null),
        Err(p::Outcome::Unread(p::Unread::Malformed))
    );
    let read = revision_read(bp(2)).expect("encodes");
    let (no, depth): (p::BlueprintNo, p::Depth) = decode(&read).expect("reads");
    assert_eq!((no, depth), (bp(2), p::Depth::Cut { notes: 0 }));
}

/// An address is asked for an item of this project by its number, and for
/// the project's own page: nothing else a cite or a page can name.
#[test]
fn an_address_is_of_this_project_alone() {
    let link = |what: p::Cite| retyped(Port::Tickets, "link", &encode(&(what,)).expect("encodes"));
    let key = |k: &str| p::TicketKey::Key(p::KeyText::new(k).expect("a key"));
    let number = p::TicketKey::Number(7.try_into().expect("a number"));
    for own in [
        p::Cite::Ticket(p::Ref::Here(number)),
        p::Cite::Blueprint(p::Ref::Here(bp(7))),
        p::Cite::Change(p::Ref::Here(ch(7))),
    ] {
        let asked = encode(&(own.clone(),)).expect("encodes");
        assert_eq!(link(own), Ok(Call::Args(asked)));
    }
    fn away<T>() -> p::Ref<T> {
        p::Ref::Elsewhere {
            project: p::ProjectName::new("acme/other"),
            item: p::ItemName::new("7"),
        }
    }
    for other in [
        p::Cite::Ticket(away()),
        p::Cite::Blueprint(away()),
        p::Cite::Change(away()),
        p::Cite::Ticket(p::Ref::Here(key("acme/other:7"))),
        p::Cite::Ticket(p::Ref::Here(key("../../other/issues/7"))),
        p::Cite::Ticket(p::Ref::Here(key("7"))),
        p::Cite::Account(p::Login::new("mallory")),
        p::Cite::Marker(p::Marker::HoldCleared),
        p::Cite::Mark(p::Mark::Epic),
    ] {
        assert_eq!(link(other.clone()), Err(Unsent::Outside), "{other:?}");
    }
    let page = |page: p::SitePage| {
        let asked = encode(&(page,)).expect("encodes");
        (retyped(Port::Site, "read-page", &asked), asked)
    };
    let (own, asked) = page(p::SitePage::Project);
    assert_eq!(own, Ok(Call::Args(asked)));
    let tickets = p::SitePage::Tickets(p::Filter::default());
    assert_eq!(page(tickets).0, Err(Unsent::Outside));
}
