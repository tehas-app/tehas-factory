//! A merge of a container through the journal: its row before its call, not
//! sent without one, and from the send on the site's own answer whatever
//! becomes of the row.

use super::*;

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn pat() -> Who {
    Who::Person(p::PersonKey::new("pat"))
}

/// The two merges of change 50, by their methods.
fn asks() -> [(&'static str, Item, p::Write); 2] {
    let head = p::CommitId::new(HEAD).expect("a commit");
    let (no, how) = (ch(50), p::MergeHow::Squash);
    let base = p::Branch::new("main").expect("a branch");
    [
        (
            "merge",
            encode(&(no, &head, how)).expect("encodes"),
            p::Write::Merge {
                no,
                head: head.clone(),
                how,
            },
        ),
        (
            "merge-as",
            encode(&(no, &head, &base, how, Some("a subject"), true)).expect("encodes"),
            p::Write::MergeAs {
                no,
                head,
                base,
                how,
                subject: Some("a subject".to_string()),
                drop_head: true,
            },
        ),
    ]
}

/// `who`'s edge on `host`, its merges through `book`.
fn on(host: &Host, who: Who, book: &Arc<Book>) -> Edge {
    Edge {
        merges: Some(book.clone()),
        ..edge(host.dir.clone(), who)
    }
}

/// The one end of one ask, with the bytes it came in.
fn ended(edge: Edge, method: &str, args: Item) -> (Body, Vec<u8>) {
    let mut c = Container::on(edge);
    c.ask(Port::CodeHostWrites, method, args);
    let mut end = c.until_end();
    assert_eq!(end.len(), 1, "{end:?}");
    let heard = c.heard.clone();
    c.close();
    (end.remove(0), heard)
}

/// Why nothing was sent, as the container is told: how far it went and the
/// rule beside it.
fn told(end: &Body) -> [Option<&str>; 4] {
    ["outcome", "why", "sent", wire::RULE].map(|k| end.text(k))
}

fn unsent_end(sent: p::Sent, rule: Cause) -> Body {
    let outcome = Outcome::Unavailable {
        why: Passing::Timeout,
        sent,
    };
    let bytes = wire::reply(&Reply::Outcome(outcome, Some(rule)));
    Body::read(&bytes[4..], 0, 0).expect("a body").0
}

/// A merge of a cycle with the grant and of a person's session is given to
/// the journal as it was asked, and its call goes only as the journal sends
/// it. A merge the journal does not record is not sent, and neither is one
/// it holds: the first is told not sent, the second maybe, for the earlier
/// one may be made, each with its rule. A session with no journal sends none.
#[test]
fn no_merge_goes_to_the_host_but_by_the_journals_send() {
    for who in [Who::CycleMerge, pat()] {
        for (method, args, write) in asks() {
            let host = Host::start();
            let book = Book::new(Kept::Asked);
            ended(on(&host, who.clone(), &book), method, args.clone());
            assert_eq!(host.calls(method).len(), 1, "{who:?} {method}");
            let seen = book.seen();
            assert_eq!(seen.len(), 1);
            assert_eq!(seen[0].0, write);
            assert!(seen[0].1.is_some(), "settled by the call's end");

            let host = Host::start();
            for (kept, sent, rule) in [
                (Kept::Unrecorded, p::Sent::No, Cause::NotRecorded),
                (Kept::Held, p::Sent::Maybe, Cause::EarlierMerge),
            ] {
                let book = Book::new(kept);
                let (end, _) = ended(on(&host, who.clone(), &book), method, args.clone());
                assert_eq!(
                    told(&end),
                    told(&unsent_end(sent, rule)),
                    "{who:?} {method}"
                );
                assert_eq!(book.seen().len(), 1);
            }
            let none = Edge {
                merges: None,
                ..edge(host.dir.clone(), who.clone())
            };
            let (end, _) = ended(none, method, args.clone());
            let want = unsent_end(p::Sent::No, Cause::NotRecorded);
            assert_eq!(told(&end), told(&want), "{who:?} {method}");
            assert_eq!(host.calls(method).len(), 0, "{who:?} {method}: sent");
        }
    }
}

/// Once a merge was sent its answer is the site's, byte for byte, whatever
/// the journal says of its row: also where it says that it recorded nothing.
#[test]
fn a_merge_that_was_sent_is_answered_as_the_site_answered() {
    let left: p::Got<Option<p::Branch>> = Ok(p::Branch::new("work").ok());
    let done: p::Got<()> = Ok(());
    let refused: p::Got<()> = Err(Outcome::Refused(Refusal::NotMergeable));
    let maybe = Outcome::Unavailable {
        why: Passing::Server,
        sent: p::Sent::Maybe,
    };
    let of = |outcome| tehas_adapter_api::caller::end_of(outcome, None);
    let typed = |item: Result<Item, String>| ok(item.expect("encodes"));
    let ends = [
        (
            "merge-as",
            typed(encode(&left)),
            Ok(p::Receipt::Merged(p::Branch::new("work").ok())),
        ),
        ("merge", typed(encode(&done)), Ok(p::Receipt::Done)),
        (
            "merge",
            typed(encode(&refused)),
            Err(Outcome::Refused(Refusal::NotMergeable)),
        ),
        ("merge-as", of(&maybe), Err(maybe.clone())),
        ("merge", of(&Outcome::Forbidden), Err(Outcome::Forbidden)),
        // An answer that is not the method's own is a merge that may be made.
        (
            "merge",
            ok(Item::Int(7)),
            Err(Outcome::Unread(Unread::Malformed)),
        ),
    ];
    for (method, end, settles) in ends {
        let args = asks().into_iter().find(|a| a.0 == method).expect("one").1;
        for who in [Who::CycleMerge, pat()] {
            let mut heard = Vec::new();
            for says in [Kept::Asked, Kept::Unrecorded, Kept::Held] {
                let host = Host::ending(vec![(method, end.clone())]);
                let book = Book::saying(Kept::Asked, says, Duration::ZERO);
                let (_, bytes) = ended(on(&host, who.clone(), &book), method, args.clone());
                assert_eq!(host.calls(method).len(), 1);
                assert_eq!(book.seen()[0].1, Some(settles.clone()), "{method}");
                heard.push(bytes);
            }
            let want = match end.get("ok") {
                Some(item) => wire::reply(&Reply::Answer(item)),
                None => wire::reply(&Reply::Outcome(settles.clone().unwrap_err(), None)),
            };
            assert!(heard.iter().all(|b| *b == want), "{method} {who:?}");
        }
    }
}

/// A host connection that breaks in the merge's call: it may be made, and
/// the container and the row both hear so.
#[test]
fn a_merge_whose_connection_breaks_may_be_made() {
    let dir = short_dir();
    let listener = UnixListener::bind(dir.join(Socket::Cycle.name())).expect("binds");
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("one");
        let mut line = Line { stream, seq: 0 };
        while let Some(f) = line.recv() {
            if f.body.text("method") != Some("open") {
                return;
            }
            line.send(Kind::End, f.call, ok(Item::Int(7)));
        }
    });
    let book = Book::new(Kept::Asked);
    let (method, args, _) = asks()[1].clone();
    let e = Edge {
        merges: Some(book.clone()),
        ..edge(dir.clone(), Who::CycleMerge)
    };
    let (end, _) = ended(e, method, args);
    assert_eq!(end.text("outcome"), Some("unavailable"));
    assert_eq!(end.text("sent"), Some("maybe"), "{end:?}");
    assert_eq!(end.get(wire::RULE), None, "no rule of the supervisor's");
    let settled = book.seen()[0].1.clone();
    assert!(
        matches!(
            settled,
            Some(Err(Outcome::Unavailable {
                sent: p::Sent::Maybe,
                ..
            }))
        ),
        "{settled:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A merge the project's pin stops was never written: its row settles as not
/// sent, not as unknown, and the container hears what it hears of any write.
#[test]
fn a_merge_the_pin_stops_settles_as_not_sent() {
    for (method, args, _) in asks() {
        let host = Host::start();
        let book = Book::new(Kept::Asked);
        let mut e = on(&host, Who::CycleMerge, &book);
        e.pin = Err("unread".to_string());
        let (end, _) = ended(e, method, args);
        assert_eq!(end.text("outcome"), Some("unread"));
        assert_eq!(host.calls(method).len(), 0);
        let settled = book.seen()[0].1.clone();
        assert!(
            matches!(
                settled,
                Some(Err(Outcome::Unavailable {
                    sent: p::Sent::No,
                    ..
                }))
            ),
            "{settled:?}"
        );
    }
}

/// A journal that comes back after the row's time sends nothing: the send
/// and the settle would not end in the write's own.
#[test]
fn a_journal_that_is_late_sends_nothing() {
    let host = Host::start();
    let (method, args, _) = asks()[1].clone();
    let book = Book::saying(Kept::Asked, Kept::Asked, Duration::from_secs(4));
    let e = on(&host, Who::CycleMerge, &book);
    let ask = Ask {
        port: Port::CodeHostWrites,
        method: method.to_string(),
        args,
    };
    // Its frame came so long ago that the row has two seconds.
    let arrived = now_secs() - (rules::ANSWER_BY - rules::LEAST - 2);
    let mut up = Upstream::new(&e);
    let reply = up.ask(&ask, arrived, &mut Vec::new());
    let not_sent = Outcome::Unavailable {
        why: Passing::Timeout,
        sent: p::Sent::No,
    };
    assert_eq!(reply, Reply::Outcome(not_sent, Some(Cause::NotRecorded)));
    assert_eq!(book.seen().len(), 1, "the journal was asked");
    assert_eq!(host.calls(method).len(), 0);
}

/// The merge's own calls end within the send's time, on either session,
/// though the write as a whole has longer.
#[test]
fn a_merges_call_ends_within_the_sends_time() {
    for who in [Who::CycleMerge, pat()] {
        let host = Host::start();
        let (method, args, _) = asks()[1].clone();
        let mut e = on(&host, who, &Book::new(Kept::Asked));
        e.bound = CALL_BOUND;
        let before = now_secs();
        ended(e, method, args);
        let call = &host.calls(method)[0];
        let Some(Item::Int(deadline)) = call.get("deadline") else {
            panic!("no deadline: {call:?}");
        };
        assert!(deadline >= merges::send_by(before));
        assert!(deadline <= merges::send_by(now_secs()));
    }
}

/// A read-only run, a session without the grant and a cycle past its count
/// are refused before the journal is asked.
#[test]
fn a_merge_that_is_refused_asks_the_journal_nothing() {
    for (method, args, _) in asks() {
        let host = Host::start();
        let book = Book::new(Kept::Asked);
        for who in [Who::Cycle, Who::Turn] {
            let (end, _) = ended(on(&host, who, &book), method, args.clone());
            assert_eq!(end.text("outcome"), Some("forbidden"));
        }
        let mut cycle = on(&host, Who::CycleMerge, &book);
        cycle.rules = Some(Arc::new(Rules::new(3, true)));
        let mut person = on(&host, pat(), &book);
        person.read_only = true;
        for e in [cycle, person] {
            let (end, _) = ended(e, method, args.clone());
            assert_eq!(end.text("why"), Some("read-only"), "{end:?}");
        }
        let spent = Rules::new(3, false);
        spent.hold().expect("held").run = rules::MAX_WRITES;
        let mut cycle = on(&host, Who::CycleMerge, &book);
        cycle.rules = Some(Arc::new(spent));
        let (end, _) = ended(cycle, method, args.clone());
        assert_eq!(end.text(wire::RULE), Some("spent"));
        assert_eq!(book.seen().len(), 0);
        assert_eq!(host.calls(method).len(), 0);
    }
}
