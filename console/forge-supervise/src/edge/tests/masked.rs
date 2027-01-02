//! What a session of the factory's own writes through forge.sock has its
//! texts masked, on every write of the list; a person's own text goes out as
//! it came. Every secret here is made up.

use std::collections::BTreeSet;

use super::*;
use crate::allow::ROWS;
use crate::rules::writes_on;

fn secret() -> String {
    format!("ghp_{}", "Q".repeat(36))
}

/// A text with a mention and the secret.
fn said() -> String {
    format!("for @alice: {}", secret())
}

fn change() -> p::NewChange {
    p::NewChange {
        head: p::Branch::new("work").expect("a branch"),
        base: p::Branch::new("main").expect("a branch"),
        title: said(),
        body: p::Body::Text(said()),
        draft: false,
        closes: vec![],
    }
}

/// The arguments of a write with the secret in every text it takes. A write
/// that joins the list has none until its texts are written down here.
fn sample(method: &str) -> Item {
    let none = Vec::<p::Marker>::new;
    let mark = || p::Mark::Project(p::MarkName::new(secret()).expect("a name"));
    let key = || p::TicketKey::Number(3.try_into().expect("no zero"));
    match method {
        "open-blueprint" => encode(&(p::NewBlueprint {
            title: said(),
            body: p::Body::Text(said()),
            markers: vec![],
        },)),
        "edit" => encode(&(
            bp(3),
            Some(said()),
            Some(said()),
            p::MarkerEdit::default(),
            p::Revision::new("any"),
        )),
        "comment" => encode(&(bp(3), said(), none())),
        "mark" | "unmark" => encode(&(key(), mark())),
        "ensure-mark" => encode(&(p::MarkSpec {
            name: p::MarkName::new(secret()).expect("a name"),
            colour: None,
            about: Some(said()),
        },)),
        "open-change" => encode(&(change(),)),
        "edit-change" => encode(&(ch(4), Some(said()), Some(said()), p::MarkerEdit::default())),
        "comment-change" => encode(&(ch(4), said(), none())),
        "set-draft" => encode(&(ch(4), true)),
        "merge-as" => encode(&(
            ch(50),
            p::CommitId::new("0123456789abcdef0123456789abcdef01234567").expect("a commit"),
            p::Branch::new("main").expect("a branch"),
            p::MergeHow::Squash,
            Some(said()),
            false,
        )),
        other => panic!("{other} joins the writes: say here which texts it takes"),
    }
    .expect("encodes")
}

/// The arguments of every call `who` had sent of the writes on the list.
fn sent(who: &Who) -> Vec<(&'static str, String)> {
    let host = Host::start();
    let e = edge(host.dir.clone(), who.clone());
    let rules = e.rules.clone().expect("rules");
    rules.hold().expect("held").created.insert(3);
    let mut c = Container::on(e);
    let mut all = Vec::new();
    for row in ROWS.iter().filter(|r| writes_on(r.port)) {
        c.ask(row.port, row.method, sample(row.method));
        c.until_end();
        for call in host.calls(row.method) {
            all.push((row.method, format!("{:?}", call.get("args"))));
        }
    }
    c.close();
    all
}

/// Every write of the list that a cycle or a planning turn may make has its
/// texts masked, whichever text it is; the other writes are not sent at all.
#[test]
fn no_write_of_our_own_sessions_carries_a_secret() {
    let of_changes = ["open-change", "edit-change", "comment-change", "set-draft"];
    let cycle = [&of_changes[..], &["merge-as", "comment", "open-blueprint"]].concat();
    for (who, may) in [(Who::Cycle, &cycle[..]), (Who::Turn, &of_changes[..])] {
        let sent = sent(&who);
        for (method, args) in &sent {
            assert!(!args.contains(&secret()), "{who:?} {method}: {args}");
        }
        let methods: BTreeSet<&str> = sent.iter().map(|(m, _)| *m).collect();
        for method in may {
            assert!(methods.contains(method), "{who:?} sent no {method}");
        }
    }
}

/// A person's own text is the person's: it goes out as it came. It says too
/// that the law above would see the secret.
#[test]
fn a_persons_own_text_goes_out_as_it_came() {
    let host = Host::start();
    let who = Who::Person(p::PersonKey::new("pat"));
    let mut c = Container::on(edge(host.dir.clone(), who));
    c.ask(Port::CodeHostWrites, "edit-change", sample("edit-change"));
    c.until_end();
    c.close();
    let calls = host.calls("edit-change");
    assert_eq!(calls.len(), 1);
    assert!(format!("{:?}", calls[0].get("args")).contains(&secret()));
}

/// A planning turn's texts are masked and nothing else is changed: its
/// mentions stand.
#[test]
fn a_turns_text_is_masked_and_its_mentions_stand() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Turn));
    c.ask(Port::CodeHostWrites, "open-change", sample("open-change"));
    c.until_end();
    c.close();
    let args = host.calls("open-change")[0].get("args").expect("args");
    let (new,): (p::NewChange,) = decode(&args).expect("reads");
    assert_eq!(new.title, "for @alice: ghp_***");
    assert_eq!(new.body, p::Body::Text("for @alice: ghp_***".to_string()));
}

/// The subject of a merge is masked before its row is made, so the journal
/// keeps what was sent, its mentions as they came.
#[test]
fn a_merges_subject_is_masked_in_the_call_and_in_its_row() {
    let host = Host::start();
    let book = Book::new(Kept::Asked);
    let mut c = Container::on(Edge {
        merges: Some(book.clone()),
        ..edge(host.dir.clone(), Who::Cycle)
    });
    c.ask(Port::CodeHostWrites, "merge-as", sample("merge-as"));
    c.until_end();
    c.close();
    let want = Some("for @alice: ghp_***".to_string());
    let args = host.calls("merge-as")[0].get("args").expect("args");
    type Args = (
        p::ChangeNo,
        p::CommitId,
        p::Branch,
        p::MergeHow,
        Option<String>,
        bool,
    );
    let (_, _, _, _, subject, _): Args = decode(&args).expect("reads");
    assert_eq!(subject, want);
    let p::Write::MergeAs { subject, .. } = &book.seen()[0].0 else {
        panic!("a merge")
    };
    assert_eq!(*subject, want);
}
