//! The laws of the edge on the upstream path: a call carries a scope word and
//! no token, the word is the session's own whatever the container writes, and
//! an upstream that refuses is asked once and never with a wider word.

use tehas_adapter_api::caller::end_of;
use tehas_adapter_api::site;
use tehas_adapter_api::words::Cause;

use super::*;
use crate::lend::Upstream;

/// The upstream's addresses, and a panic where a token is asked.
struct Names;

impl site::Lender for Names {
    fn lend(&self) -> Option<Token> {
        panic!("a token was asked on the upstream path")
    }
    fn resolved(&self, _within: Option<Duration>) -> Vec<(String, Vec<std::net::IpAddr>)> {
        let at = std::net::IpAddr::from([192, 0, 2, 7]);
        vec![("up.example".to_string(), vec![at])]
    }
}

fn upstream(host: &Host, who: Who, read_only: bool) -> Edge {
    Edge {
        lender: Arc::new(Upstream {
            names: Arc::new(Names),
            read_only,
        }),
        ..edge(host.dir.clone(), who)
    }
}

fn note() -> Item {
    encode(&(bp(3), "hello", Vec::<p::Marker>::new())).expect("encodes")
}

fn diff() -> Item {
    encode(&(ch(4), 100u64)).expect("encodes")
}

/// Every call the host was sent, an open's among them.
fn sent(host: &Host) -> Vec<Body> {
    let calls = host.seen().into_iter().filter(|f| f.kind == Kind::Call);
    calls
        .map(|f| f.body)
        .filter(|b| b.text("method") != Some("drop"))
        .collect()
}

/// Every call carries the session's word, the addresses and a request id,
/// and no token: a read, a stream whose host asks a renewal and hears that
/// there is none, and a cycle's issue write. None ends signed-out. On a
/// read-only instance the word is the reads'.
#[test]
fn a_call_carries_the_sessions_word_and_the_addresses_and_no_token() {
    for (who, read_only, word) in [
        (Who::Cycle, false, "cycle"),
        (Who::Turn, false, "session"),
        (Who::Cycle, true, "read"),
        (Who::Turn, true, "read"),
    ] {
        let host = Host::start();
        let mut c = Container::on(upstream(&host, who.clone(), read_only));
        c.ask(Port::CodeHost, "diff", diff());
        let end = c.until_end();
        assert_eq!(end.last().and_then(|b| b.get("ok")), Some(Item::Null));
        if who == Who::Cycle {
            c.ask(Port::BlueprintWrites, "comment", note());
            let end = c.until_end();
            assert_eq!(end.last().and_then(|b| b.get("ok")), Some(commented()));
        }
        let calls = sent(&host);
        assert!(calls.len() >= 2, "{who:?}");
        for call in &calls {
            assert_eq!(call.text("scope"), Some(word), "{who:?} {read_only}");
            assert!(!call.has("token"), "{who:?}: a token crossed");
            assert!(!call.has("person"), "{who:?}");
            assert!(call.has("resolved") && call.has("request"), "{who:?}");
        }
        let mut asked = host.seen();
        asked.retain(|f| f.kind == Kind::Callback);
        assert_eq!(asked.len(), 1, "{who:?}");
        assert!(asked[0].body.has("refused"), "{who:?}: a token was lent");
        assert!(!asked[0].body.has("secret"), "{who:?}: a token was lent");
        c.close();
    }
}

/// The cycle's writes over the count are refused here as on the direct
/// path, and a merge that is not a cycle's one is refused with nothing sent, whatever the
/// upstream's word would let the call do.
#[test]
fn the_rules_and_the_merges_refusal_hold_on_the_upstream_path() {
    let host = Host::start();
    let rules = Arc::new(Rules::new(3, false));
    let held = Edge {
        rules: Some(rules),
        ..upstream(&host, Who::Cycle, false)
    };
    let mut c = Container::on(held);
    for _ in 0..rules::MAX_WRITES {
        c.ask(Port::BlueprintWrites, "comment", note());
        let end = c.until_end();
        assert!(end[0].has("ok"), "{:?}", end[0]);
    }
    c.ask(Port::BlueprintWrites, "comment", note());
    assert_eq!(c.until_end()[0].text(wire::RULE), Some("spent"));
    c.close();

    let host = Host::start();
    let commit = p::CommitId::new("0123456789abcdef0123456789abcdef01234567").expect("a commit");
    let how = p::MergeHow::Squash;
    let merge = encode(&(ch(4), &commit, how)).expect("encodes");
    let merge_as =
        encode(&(ch(4), &commit, "main", how, Some("a subject"), true)).expect("encodes");
    for (who, method, args) in [
        (Who::Cycle, "merge", &merge),
        (Who::Turn, "merge", &merge),
        (Who::Turn, "merge-as", &merge_as),
    ] {
        let mut c = Container::on(upstream(&host, who, false));
        c.ask(Port::CodeHostWrites, method, args.clone());
        assert_eq!(c.until_end()[0].text("outcome"), Some("forbidden"));
        c.close();
    }
    assert_eq!(host.seen().len(), 0, "the host was sent a frame");
}

/// A container's frame that names a scope of its own is no frame: it is
/// refused as invalid and nothing is sent.
#[test]
fn a_frame_that_names_a_scope_is_refused_and_nothing_is_sent() {
    let host = Host::start();
    for who in [Who::Cycle, Who::Turn] {
        for word in ["full", "agent", "cycle-merge", "read"] {
            let mut c = Container::on(upstream(&host, who.clone(), false));
            let text = |s: &str| Item::Text(s.to_string());
            let body = Body::map(vec![
                ("port".to_string(), text("blueprint-writes")),
                ("method".to_string(), text("comment")),
                ("args".to_string(), note()),
                ("scope".to_string(), text(word)),
            ])
            .encoded();
            let len = u32::try_from(body.len()).expect("short").to_be_bytes();
            c.stream.write_all(&len).expect("writes");
            c.stream.write_all(&body).expect("writes");
            let end = c.until_end();
            assert_eq!(end[0].text("outcome"), Some("refused"), "{word}");
            assert_eq!(end[0].text("why"), Some("invalid"), "{word}");
            c.close();
        }
    }
    assert_eq!(host.seen().len(), 0, "the host was sent a frame");
}

/// An upstream that does not know the call's scope word: the container is
/// told that in the supervisor's own word, for a read and for an issue
/// write alike. The call is asked once, and no other word is tried.
#[test]
fn a_word_the_upstream_does_not_know_is_told_and_no_wider_one_is_tried() {
    let cause = Cause::ScopeNotServed.to_string();
    let end = end_of(&p::Outcome::Forbidden, Some(&cause));
    for (who, port, method, args, word) in [
        (Who::Cycle, Port::CodeHost, "diff", diff(), "cycle"),
        (
            Who::Cycle,
            Port::BlueprintWrites,
            "comment",
            note(),
            "cycle",
        ),
        (Who::Turn, Port::CodeHost, "diff", diff(), "session"),
    ] {
        let host = Host::ending(vec![("*", end.clone())]);
        let mut c = Container::on(upstream(&host, who.clone(), false));
        c.ask(port, method, args);
        let got = c.until_end();
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].text("outcome"),
            Some("forbidden"),
            "{who:?} {method}"
        );
        assert_eq!(
            got[0].text(wire::RULE),
            Some("not-served"),
            "{who:?} {method}"
        );
        assert!(!got[0].has("cause"), "the host's own text stays here");
        assert_eq!(host.calls(method).len(), 1, "asked once");
        for call in sent(&host) {
            assert_eq!(call.text("scope"), Some(word), "{who:?} {method}");
        }
        // The next call's end carries nothing of the last one's.
        c.ask(Port::CodeHostWrites, "merge", Item::Null);
        let next = c.until_end();
        assert_eq!(next[0].text("outcome"), Some("forbidden"));
        assert!(!next[0].has(wire::RULE), "{who:?} {method}");
        c.close();
    }
}

/// An upstream that refuses the permissions: the container is told not
/// allowed, in the host's typed answer or in its outcome, with no cause, and
/// nothing is asked again.
#[test]
fn permissions_refused_are_not_allowed_and_nothing_is_asked_again() {
    let typed: p::Got<p::Posted<p::CommentId>> = Err(p::Outcome::Forbidden);
    let typed = encode(&typed).expect("encodes");
    let cause = Cause::NotAllowed.to_string();
    for end in [
        ok(typed.clone()),
        end_of(&p::Outcome::Forbidden, Some(&cause)),
    ] {
        let host = Host::ending(vec![("*", end)]);
        let mut c = Container::on(upstream(&host, Who::Cycle, false));
        c.ask(Port::BlueprintWrites, "comment", note());
        let got = c.until_end();
        assert_eq!(got.last().and_then(|b| b.get("ok")), Some(typed.clone()));
        assert!(!got[0].has(wire::RULE));
        assert_eq!(host.calls("comment").len(), 1, "asked once");
        c.close();
    }
}

/// The host's end of a call whose scope word the upstream does not know.
fn unknown_word() -> Body {
    let cause = Cause::ScopeNotServed.to_string();
    end_of(&p::Outcome::Forbidden, Some(&cause))
}

/// An open that may have been made, and whose search the upstream then
/// refuses for its word: the container hears that the open may have been
/// sent, never that nothing was, the open is counted and stays held, and a
/// second of its title is refused as one that may exist.
#[test]
fn an_open_that_may_have_been_sent_is_never_told_as_not_served() {
    let lost: p::Got<p::Posted<p::BlueprintNo>> = Err(p::Outcome::Unavailable {
        why: p::Passing::Broken,
        sent: p::Sent::Maybe,
    });
    let lost = encode(&lost).expect("encodes");
    let host = Host::ending(vec![
        ("open-blueprint", ok(lost.clone())),
        ("search", unknown_word()),
    ]);
    let edge = Arc::new(upstream(&host, Who::Cycle, false));
    let mut c = Container::of(edge.clone());
    let new = p::NewBlueprint {
        title: "A new issue".to_string(),
        body: p::Body::Text("Its text.".to_string()),
        markers: vec![],
    };
    let new = encode(&(new,)).expect("encodes");
    c.ask(Port::BlueprintWrites, "open-blueprint", new.clone());
    let end = c.until_end();
    assert_eq!(end[0].get("ok"), Some(lost), "{:?}", end[0]);
    c.ask(Port::BlueprintWrites, "open-blueprint", new);
    let held: p::Got<p::Posted<p::BlueprintNo>> = Err(p::Outcome::Refused(p::Refusal::Exists));
    let end = c.until_end();
    assert_eq!(end[0].get("ok"), Some(encode(&held).expect("encodes")));
    c.close();
    assert_eq!(host.calls("open-blueprint").len(), 1, "opened once");
    let rules = edge.rules.clone().expect("rules");
    let state = rules.hold().expect("the state");
    assert!(state.unknown.contains_key("A new issue"));
    assert_eq!(state.run, 2, "each keeps its count");
}

/// A write the upstream refused for its word is none of the cycle's count, on
/// either write port; one refused for the permissions, and one that may have
/// been made, keep theirs.
#[test]
fn a_write_not_served_gives_its_count_back_and_no_other_does() {
    let commit = encode(&(ch(4), "hello", Vec::<p::Marker>::new())).expect("encodes");
    let maybe = p::Outcome::Unavailable {
        why: p::Passing::Broken,
        sent: p::Sent::Maybe,
    };
    let refused = Cause::NotAllowed.to_string();
    let cut = Cause::ScopeCut.to_string();
    for (end, kept) in [
        (unknown_word(), 0),
        (end_of(&p::Outcome::Forbidden, Some(&refused)), 2),
        (end_of(&p::Outcome::Forbidden, Some(&cut)), 2),
        (end_of(&maybe, None), 2),
    ] {
        let host = Host::ending(vec![("*", end.clone())]);
        let edge = Arc::new(upstream(&host, Who::Cycle, false));
        let mut c = Container::of(edge.clone());
        for (port, method, args) in [
            (Port::BlueprintWrites, "comment", note()),
            (Port::CodeHostWrites, "comment-change", commit.clone()),
        ] {
            c.ask(port, method, args);
            let got = c.until_end();
            let told = got[0].text(wire::RULE) == Some("not-served");
            assert_eq!(told, kept == 0, "{method} {end:?}: {got:?}");
        }
        c.close();
        let rules = edge.rules.clone().expect("rules");
        assert_eq!(rules.hold().expect("the state").run, kept, "{end:?}");
    }
}

/// The project's id on record holds a write on the upstream path as on the
/// direct one: the facts are asked first, under the session's word, and a
/// write to another project, or with a record that does not read, is not sent.
#[test]
fn a_write_on_the_upstream_path_is_held_to_the_project_on_record() {
    let ours = p::ProjectId::new("R_ours");
    let facts = |id: &str| {
        let main = p::Branch::new("main").expect("a branch");
        let mut facts = p::Facts::new(p::ProjectName::new("acme/widget"), main);
        facts.id = Some(p::ProjectId::new(id));
        let got: p::Got<p::Facts> = Ok(facts);
        ok(encode(&got).expect("encodes"))
    };
    for (id, pin, asked, written) in [
        ("R_ours", Ok(Some(ours.clone())), 1, 1),
        ("R_other", Ok(Some(ours.clone())), 1, 0),
        ("R_ours", Err("unread".to_string()), 0, 0),
    ] {
        let host = Host::ending(vec![("facts", facts(id))]);
        let mut c = Container::on(Edge {
            pin: pin.clone(),
            ..upstream(&host, Who::Cycle, false)
        });
        c.ask(Port::BlueprintWrites, "comment", note());
        let end = c.until_end();
        c.close();
        let made = end[0].get("ok") == Some(commented());
        assert_eq!(made, written == 1, "{id} {pin:?}: {end:?}");
        assert_eq!(host.calls("facts").len(), asked, "{id} {pin:?}");
        assert_eq!(host.calls("comment").len(), written, "{id} {pin:?}");
        for call in sent(&host) {
            assert_eq!(call.text("scope"), Some("cycle"));
        }
    }
}
