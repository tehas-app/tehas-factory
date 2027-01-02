//! A merge of a container through the journal: its row before its call, not
//! sent without one, and from the send on the site's own answer whatever
//! becomes of the row.

use super::*;
use crate::lend::MERGE;

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn pat() -> Who {
    Who::Person(p::PersonKey::new("pat"))
}

/// The one merge a container may ask, of change 50.
pub(super) fn merge_as() -> (&'static str, Item, p::Write) {
    let head = p::CommitId::new(HEAD).expect("a commit");
    let (no, how) = (ch(50), p::MergeHow::Squash);
    let base = p::Branch::new("main").expect("a branch");
    let args = encode(&(no, &head, &base, how, Some("a subject"), true)).expect("encodes");
    let write = p::Write::MergeAs {
        no,
        head,
        base,
        how,
        subject: Some("a subject".to_string()),
        drop_head: true,
    };
    (MERGE, args, write)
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

/// A merge of a cycle and of a person's session is given to
/// the journal as it was asked, and its call goes only as the journal sends
/// it. A merge the journal does not record is not sent, and neither is one
/// it holds: the first is told not sent, the second maybe, for the earlier
/// one may be made, each with its rule. A session with no journal sends none.
#[test]
fn no_merge_goes_to_the_host_but_by_the_journals_send() {
    for who in [Who::Cycle, pat()] {
        let (method, args, write) = merge_as();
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

/// Once a merge was sent its answer is the site's, byte for byte, whatever
/// the journal says of its row: also where it says that it recorded nothing.
#[test]
fn a_merge_that_was_sent_is_answered_as_the_site_answered() {
    let left: p::Got<Option<p::Branch>> = Ok(p::Branch::new("work").ok());
    let refused: p::Got<Option<p::Branch>> = Err(Outcome::Refused(Refusal::NotMergeable));
    let maybe = Outcome::Unavailable {
        why: Passing::Server,
        sent: p::Sent::Maybe,
    };
    let of = |outcome| tehas_adapter_api::caller::end_of(outcome, None);
    let typed = |item: Result<Item, String>| ok(item.expect("encodes"));
    let ends = [
        (
            typed(encode(&left)),
            Ok(p::Receipt::Merged(p::Branch::new("work").ok())),
        ),
        (
            typed(encode(&refused)),
            Err(Outcome::Refused(Refusal::NotMergeable)),
        ),
        (of(&maybe), Err(maybe.clone())),
        (of(&Outcome::Forbidden), Err(Outcome::Forbidden)),
        // An answer that is not the method's own is a merge that may be made.
        (ok(Item::Int(7)), Err(Outcome::Unread(Unread::Malformed))),
    ];
    let (method, args, _) = merge_as();
    for (end, settles) in ends {
        for who in [Who::Cycle, pat()] {
            let mut heard = Vec::new();
            for says in [Kept::Asked, Kept::Unrecorded, Kept::Held] {
                let host = Host::ending(vec![(method, end.clone())]);
                let book = Book::saying(Kept::Asked, says, Duration::ZERO);
                let (_, bytes) = ended(on(&host, who.clone(), &book), method, args.clone());
                assert_eq!(host.calls(method).len(), 1);
                assert_eq!(book.seen()[0].1, Some(settles.clone()), "{who:?}");
                heard.push(bytes);
            }
            let want = match end.get("ok") {
                Some(item) => wire::reply(&Reply::Answer(item)),
                None => wire::reply(&Reply::Outcome(settles.clone().unwrap_err(), None)),
            };
            assert!(heard.iter().all(|b| *b == want), "{end:?} {who:?}");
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
            let says = match f.body.text("method") {
                Some("open") => Item::Int(7),
                Some("changes") => listed(50, OWN, false),
                _ => return,
            };
            line.send(Kind::End, f.call, ok(says));
        }
    });
    let book = Book::new(Kept::Asked);
    let (method, args, _) = merge_as();
    let e = Edge {
        merges: Some(book.clone()),
        ..edge(dir.clone(), Who::Cycle)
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
    let (method, args, _) = merge_as();
    let host = Host::start();
    let book = Book::new(Kept::Asked);
    let mut e = on(&host, Who::Cycle, &book);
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

/// A journal that comes back after the row's time sends nothing: the send
/// and the settle would not end in the write's own.
#[test]
fn a_journal_that_is_late_sends_nothing() {
    let host = Host::start();
    let (method, args, _) = merge_as();
    let book = Book::saying(Kept::Asked, Kept::Asked, Duration::from_secs(4));
    let e = on(&host, Who::Cycle, &book);
    let ask = Ask {
        port: Port::CodeHostWrites,
        method: method.to_string(),
        args,
    };
    // Its frame came so long ago that the row has three seconds.
    let arrived = now_secs() - (rules::ANSWER_BY - rules::LEAST - 3);
    let mut up = Upstream::new(&e);
    let reply = up.ask(&ask, arrived, &mut Vec::new());
    let not_sent = Outcome::Unavailable {
        why: Passing::Timeout,
        sent: p::Sent::No,
    };
    assert_eq!(reply, Reply::Outcome(not_sent, Some(Cause::NotRecorded)));
    assert_eq!(book.seen().len(), 1, "the journal was asked");
    assert_eq!(host.calls(method).len(), 0);
    // The read of the branch before it left the row a second.
    let read = host.calls("changes")[0].int("deadline");
    assert_eq!(read, Some(arrived + rules::ANSWER_BY - rules::LEAST - 1));
}

/// The merge's own calls end within the send's time, on either session,
/// though the write as a whole has longer.
#[test]
fn a_merges_call_ends_within_the_sends_time() {
    for who in [Who::Cycle, pat()] {
        let host = Host::start();
        let (method, args, _) = merge_as();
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

/// Any merge of a turn is refused before the journal is asked, and so is
/// `merge`, whoever asks it, and a cycle past its count.
#[test]
fn a_merge_that_is_refused_asks_the_journal_nothing() {
    let host = Host::start();
    let book = Book::new(Kept::Asked);
    let head = p::CommitId::new(HEAD).expect("a commit");
    let plain = "merge";
    let plain_args = encode(&(ch(50), &head, p::MergeHow::Squash)).expect("encodes");
    let (method, args, _) = merge_as();
    for (who, method, args) in [
        (Who::Cycle, plain, &plain_args),
        (Who::Turn, plain, &plain_args),
        (pat(), plain, &plain_args),
        (Who::Turn, method, &args),
    ] {
        let (end, _) = ended(on(&host, who, &book), method, args.clone());
        assert_eq!(end.text("outcome"), Some("forbidden"));
    }
    let spent = may_merge();
    spent.hold().expect("held").run = rules::MAX_WRITES;
    let mut cycle = on(&host, Who::Cycle, &book);
    cycle.rules = Some(Arc::new(spent));
    let (end, _) = ended(cycle, method, args);
    assert_eq!(end.text(wire::RULE), Some("spent"));
    assert_eq!(book.seen().len(), 0);
    assert_eq!(host.calls(plain).len() + host.calls(method).len(), 0);
}

/// On a read-only instance a merge has no row and sends nothing: a cycle's
/// not even an open, so nothing leaves such an instance under the grant.
#[test]
fn a_read_only_instance_merges_nothing() {
    let book = Book::new(Kept::Asked);
    for who in [Who::Cycle, pat()] {
        let (method, args, _) = merge_as();
        let host = Host::start();
        let mut e = on(&host, who.clone(), &book);
        e.rules = Some(Arc::new(Rules::new(3, true)));
        e.read_only = true;
        let (end, _) = ended(e, method, args);
        assert_eq!(end.text("why"), Some("read-only"), "{end:?}");
        assert_eq!(host.seen().len(), 0, "{who:?} {method}");
    }
    assert_eq!(book.seen().len(), 0);
}

/// On one connection of a cycle the merge alone goes under the merge grant,
/// by its scope word and by the actor its handle is opened as. The writes
/// beside it, before and after, go on a handle of the cycle's own.
#[test]
fn the_merge_shares_no_handle_and_no_word_with_a_cycles_other_calls() {
    let host = Host::start();
    let (method, args, _) = merge_as();
    let mut c = Container::on(on(&host, Who::Cycle, &Book::new(Kept::Asked)));
    let draft = || encode(&(ch(50), true)).expect("encodes");
    c.ask(Port::CodeHostWrites, "set-draft", draft());
    c.until_end();
    c.ask(Port::CodeHostWrites, method, args);
    c.until_end();
    c.ask(Port::CodeHostWrites, "set-draft", draft());
    c.until_end();
    c.ask(Port::CodeHost, "facts", Item::Null);
    c.until_end();
    c.close();

    let handle = |call: &Body| call.get("handle").map(|h| format!("{h:?}"));
    let drafts = host.calls("set-draft");
    let merge = &host.calls(method)[0];
    assert_eq!(merge.text("scope"), Some("cycle-merge"));
    assert_eq!(drafts.len(), 2);
    for draft in &drafts {
        assert_eq!(draft.text("scope"), Some("cycle"));
        assert_ne!(handle(draft), handle(merge));
    }
    let grant = encode(&p::Actor::Ours(p::Scope::CycleMerge)).expect("encodes");
    let opens = host.calls("open");
    let under: Vec<&Body> = opens
        .iter()
        .filter(|open| open.get("by").as_ref() == Some(&grant))
        .collect();
    assert_eq!(under.len(), 1, "one open under the grant: {opens:?}");
    assert_eq!(under[0].text("scope"), Some("cycle-merge"));
    let others = opens.iter().filter(|o| o.text("scope") == Some("cycle"));
    assert_eq!(others.count(), opens.len() - 1);
}

/// The arguments of a squash of change `no` at `head` into `base`.
pub(super) fn squash(no: u64, head: &p::CommitId, base: &str) -> Item {
    let how = p::MergeHow::Squash;
    encode(&(ch(no), head, base, how, None::<String>, false)).expect("encodes")
}

/// The typed answer of a `merge-as`, or its outcome word and its reason.
pub(super) fn answer(end: &[Body]) -> Result<Option<p::Branch>, String> {
    let last = end.last().ok_or("no end")?;
    if let Some(item) = last.get("ok") {
        let got: p::Got<Option<p::Branch>> = decode(&item).map_err(|e| format!("{e:?}"))?;
        return got.map_err(|o| format!("{o:?}"));
    }
    let word = |name: &str| last.text(name).unwrap_or("none").to_string();
    Err(format!("{} {}", word("outcome"), word("why")))
}

/// The changes `world` merged, in order.
pub(super) fn of(world: &World) -> Vec<u64> {
    let wrote = world.wrote().into_iter();
    wrote
        .filter_map(|w| match w.what {
            p::Write::MergeAs { no, .. } | p::Write::Merge { no, .. } => Some(no.get()),
            _ => None,
        })
        .collect()
}

/// A cycle's one merge through a real host, over a site that keeps each call
/// it was asked.
struct Real {
    world: World,
    site: Arc<Faulty<FakeSite>>,
    served: Served,
}

impl Real {
    fn over(world: World) -> Real {
        let site = Arc::new(Faulty::new(FakeSite::new(&world)));
        let served = Served::temp(site.clone()).expect("served");
        Real {
            world,
            site,
            served,
        }
    }

    /// The end of a cycle's merge of change 50 at `head`, its project held to
    /// `pin`.
    fn merge(
        &self,
        pin: Option<p::ProjectId>,
        head: &p::CommitId,
    ) -> Result<Option<p::Branch>, String> {
        let mut c = Container::on(Edge {
            pin: Ok(pin),
            ..edge(self.served.dir().to_path_buf(), Who::Cycle)
        });
        c.ask(Port::CodeHostWrites, MERGE, squash(50, head, "main"));
        let end = c.until_end();
        c.close();
        answer(&end)
    }

    fn asked(&self) -> Vec<Op> {
        self.site.asked().into_iter().map(|c| c.op).collect()
    }
}

/// A cycle's `merge-as` goes to the instance's own project alone: where the
/// name reaches a project of another id than the one on record it is refused
/// as `unread inconsistent`, with the project's id read and nothing merged.
/// Under the id on record the same merge goes through.
#[test]
fn a_cycles_merge_as_against_another_projects_id_is_refused() {
    let real = Real::over(site_world());
    let head = real.world.head(OWN).expect("a head");
    let recorded = p::ProjectId::new("recorded");
    let end = real.merge(Some(recorded), &head);
    assert_eq!(end, Err("unread inconsistent".to_string()));
    assert_eq!(of(&real.world), [0; 0]);
    // The branch's read is held to no id, as every read.
    let asked = [CodeHostOp::Changes, CodeHostOp::Facts].map(Op::CodeHost);
    assert_eq!(real.asked(), asked);

    let ours = real.world.project_id();
    assert_eq!(real.merge(Some(ours), &head), Ok(None));
    assert_eq!(of(&real.world), [50]);
}

/// A cycle's `merge-as` is of the exact commit it names: once the branch has
/// another head it is refused as moved and nothing is merged, and the new
/// head is merged only where a merge names it.
#[test]
fn a_cycles_merge_as_at_a_moved_head_merges_nothing() {
    let real = Real::over(site_world());
    let seen = real.world.head(OWN).expect("a head");
    let moved = real.world.push(OWN, "more work", "alice");
    assert_ne!(seen, moved);
    let end = real.merge(None, &seen);
    assert_eq!(end, Err("Conflict(HeadMoved)".to_string()));
    assert_eq!(of(&real.world), [0; 0]);

    assert_eq!(real.merge(None, &moved), Ok(None));
    let wrote = real.world.wrote();
    let heads: Vec<_> = wrote
        .iter()
        .filter_map(|w| match &w.what {
            p::Write::MergeAs { head, .. } => Some(head),
            _ => None,
        })
        .collect();
    assert_eq!(heads, [&moved]);
}

/// What the repository says of a cycle's merge is read once, before the
/// container runs, and not by the supervisor: a merge a cycle may ask is
/// served the same whatever the file says by then, on the branch it merges
/// into and on its own, and the site is asked who opened the change and for
/// the merge, no file of the repository. Which sources name the word is
/// `containment.rs`'s law (console/forge/tests/laws).
#[test]
fn a_cycles_merge_asks_nothing_of_the_repository_and_decides_nothing_by_it() {
    for says in [None, Some("false"), Some("true")] {
        let real = Real::over(site_world());
        if let Some(says) = says {
            let text = format!("{{\"autoMerge\": {says}}}");
            for branch in ["main", OWN] {
                let world = &real.world;
                world.put_file(branch, ".pi/work.json", text.as_bytes());
            }
        }
        let head = real.world.head(OWN).expect("a head");
        assert_eq!(real.merge(None, &head), Ok(None), "{says:?}");
        assert_eq!(of(&real.world), [50], "{says:?}");
        let asked =
            [CodeHostOp::Changes, CodeHostOp::Change, CodeHostOp::MergeAs].map(Op::CodeHost);
        assert_eq!(real.asked(), asked, "{says:?}");
    }
}

/// The end of `ask` on a cycle's session under `rules`, with nothing given to
/// the journal and no frame sent to the host where it is refused.
fn refused(rules: Rules, args: Item) -> Option<String> {
    let host = Host::start();
    let book = Book::new(Kept::Asked);
    let e = Edge {
        rules: Some(Arc::new(rules)),
        ..on(&host, Who::Cycle, &book)
    };
    let (end, _) = ended(e, MERGE, args);
    let why = end.text(wire::RULE).map(str::to_string);
    if end.text("outcome") == Some("forbidden") {
        assert_eq!(book.seen().len(), 0, "{why:?}: in the journal");
        for method in ["open", MERGE] {
            assert_eq!(host.calls(method).len(), 0, "{why:?}: {method}");
        }
    }
    why
}

/// A container that asks all the same is refused where the instance's setting,
/// the repository's file or both say no, and hears which. Rules that say
/// nothing of a merge allow none.
#[test]
fn a_merge_nobody_allowed_is_refused_and_says_which_said_no() {
    let main = || p::Branch::new("main").expect("a branch");
    let (_, args, _) = merge_as();
    for (setting, file, says) in [
        (false, true, Some("merge-setting")),
        (true, false, Some("merge-file")),
        (false, false, Some("merge-both")),
        (true, true, None),
    ] {
        let rules = Rules::new(3, false).merging(Merging::of(setting, file, main()), [50]);
        assert_eq!(refused(rules, args.clone()).as_deref(), says);
    }
    let silent = refused(Rules::new(3, false), args);
    assert_eq!(silent.as_deref(), Some("merge-both"));
}

/// The right is for one branch: a merge that names another is refused, also of
/// the cycle's own change.
#[test]
fn a_merge_into_another_branch_than_the_allowed_one_is_refused() {
    let head = p::CommitId::new(HEAD).expect("a commit");
    for base in ["release", "Main", "main2", "refs/heads/main"] {
        let why = refused(may_merge(), squash(50, &head, base));
        assert_eq!(why.as_deref(), Some("merge-base"), "{base}");
    }
}

/// The base that counts is the one the change has: the allowed one named for a
/// change that merges elsewhere is a conflict, and nothing is merged.
#[test]
fn the_allowed_base_named_for_a_change_of_another_merges_nothing() {
    let world = site_world();
    world.move_base(50, "release");
    let real = Real::over(world);
    let head = real.world.head(OWN).expect("a head");
    let end = real.merge(None, &head);
    assert_eq!(end, Err("Conflict(Changed)".to_string()));
    assert_eq!(of(&real.world), [0; 0]);
}

/// A change the host does not know as the cycle's own is not merged, though
/// the factory's own account opened it: another cycle's. The one the cycle
/// opens through forge.sock is known from then on, by a later attempt too.
#[test]
fn a_cycle_merges_its_own_change_alone() {
    let real = Real::over(site_world());
    let head = real.world.head(OWN).expect("a head");
    let main = p::Branch::new("main").expect("a branch");
    let rules = Rules::new(3, false).merging(Merging::Into(main.clone()), []);
    let rules = Arc::new(rules);
    let home = tehas_core::testdir::TestDir::new("own-change");
    let cycles = tehas_core::home::Home::new(home.path()).cycles_dir();
    std::fs::create_dir_all(cycles).expect("a home");
    let kept = || tehas_core::opened_changes::read(home.path(), 3).expect("reads");
    let on = |rules: &Arc<Rules>| Edge {
        rules: Some(rules.clone()),
        own: Arc::new(crate::person::Own::new(home.path().to_path_buf())),
        ..edge(real.served.dir().to_path_buf(), Who::Cycle)
    };
    let mut c = Container::on(on(&rules));
    c.ask(Port::CodeHostWrites, MERGE, squash(50, &head, "main"));
    let end = c.until_end();
    assert_eq!(
        end.last().and_then(|b| b.text(wire::RULE)),
        Some("merge-own")
    );
    assert_eq!(real.asked(), [], "the site is asked nothing");
    assert!(kept().is_empty());
    c.close();

    real.world.push("feature/issue-3", "work", "alice");
    let mut c = Container::on(on(&rules));
    c.ask(Port::CodeHostWrites, "open-change", opens());
    let end = c.until_end();
    let opened = end.last().and_then(|b| b.get("ok")).expect("an answer");
    let opened: p::Got<p::Posted<p::ChangeNo>> = decode(&opened).expect("typed");
    let no = opened.expect("opened").id.get();
    c.close();
    let state = rules.hold().expect("held");
    assert_eq!(state.changes.iter().copied().collect::<Vec<_>>(), [no]);
    assert_eq!(kept().into_iter().collect::<Vec<_>>(), [no]);
    drop(state);

    // A later attempt merges it by what was kept, and only by that.
    let head = real.world.head("feature/issue-3").expect("a head");
    for (own, merged) in [(Default::default(), false), (kept(), true)] {
        let later = Rules::new(3, false).merging(Merging::Into(main.clone()), own);
        let mut c = Container::on(on(&Arc::new(later)));
        c.ask(Port::CodeHostWrites, MERGE, squash(no, &head, "main"));
        assert_eq!(answer(&c.until_end()).is_ok(), merged);
        c.close();
    }
}

/// The arguments of an open.
fn opens() -> Item {
    let change = p::NewChange {
        head: p::Branch::new("feature/issue-3").expect("a branch"),
        base: p::Branch::new("main").expect("a branch"),
        title: "Fix it".to_string(),
        body: p::Body::Text("The body.".to_string()),
        draft: false,
        closes: vec![],
    };
    encode(&(change,)).expect("encodes")
}

/// An open whose answer was lost leaves no number, so its change is a
/// person's to merge.
#[test]
fn a_change_of_no_known_open_is_not_the_cycles_own() {
    let lost = Outcome::Unavailable {
        why: Passing::Server,
        sent: p::Sent::Maybe,
    };
    let lost = tehas_adapter_api::caller::end_of(&lost, None);
    let host = Host::ending(vec![("open-change", lost)]);
    let rules = Arc::new(Rules::new(3, false));
    let e = Edge {
        rules: Some(rules.clone()),
        ..edge(host.dir.clone(), Who::Cycle)
    };
    let mut c = Container::on(e);
    c.ask(Port::CodeHostWrites, "open-change", opens());
    c.until_end();
    c.close();
    assert_eq!(host.calls("open-change").len(), 1);
    assert!(rules.hold().expect("held").changes.is_empty());
}

/// The change a cycle opened or continues is merged only from its issue's own
/// branch of this project: its number says who opened it, not whose work it
/// merges. Where the site does not say the branch nothing is merged.
#[test]
fn a_change_of_another_branch_is_not_merged_though_the_cycle_opened_it() {
    let (_, args, _) = merge_as();
    let none: p::Got<p::Whole<p::ChangeDigest>> = Ok(p::Whole::default());
    let own = |head: &str| ok(listed(50, head, false));
    for (branch, says, merged) in [
        ("lean", own(OWN), true),
        ("older", own("feature/issue-3"), true),
        ("a slug", own("feature/issue-3-fix"), true),
        ("another issue", own("lean/issue-4"), false),
        ("longer number", own("lean/issue-33"), false),
        ("lean with more", own("lean/issue-3-fix"), false),
        ("a person's", own("work"), false),
        ("a fork's", ok(listed(50, OWN, true)), false),
        ("another change", ok(listed(51, OWN, false)), false),
        ("no change", ok(encode(&none).expect("encodes")), false),
        ("unread", ok(Item::Int(7)), false),
    ] {
        let host = Host::ending(vec![("changes", says)]);
        let book = Book::new(Kept::Asked);
        let (end, _) = ended(on(&host, Who::Cycle, &book), MERGE, args.clone());
        let why = end.text(wire::RULE);
        assert_eq!(why == Some("merge-own"), !merged, "{branch}: {end:?}");
        assert_eq!(host.calls(MERGE).len(), usize::from(merged), "{branch}");
        assert_eq!(book.seen().len(), usize::from(merged), "{branch}");
    }
}

/// A read of the branch that failed says nothing of whose it is: the merge
/// ends as the read did. Only one that got no answer leaves a merge to be
/// asked again, and that one says it was not sent, whatever became of the
/// read. Each is counted, so a cycle that goes on asking comes to its end.
#[test]
fn a_merge_whose_branch_could_not_be_read_ends_as_the_read_did() {
    let (_, args, _) = merge_as();
    let why = Passing::Server;
    let lost = |sent| Outcome::Unavailable { why, sent };
    // One that had no answer costs no write: the limit is of writes, and
    // none was sent.
    for (read, says, counted) in [
        (lost(p::Sent::No), lost(p::Sent::No), 0),
        (lost(p::Sent::Maybe), lost(p::Sent::No), 0),
        (Outcome::SignedOut, Outcome::SignedOut, 1),
        (Outcome::Forbidden, Outcome::Forbidden, 1),
        (Outcome::NotFound, Outcome::NotFound, 1),
    ] {
        let host = Host::ending(vec![(
            "changes",
            tehas_adapter_api::caller::end_of(&read, None),
        )]);
        let (book, rules) = (Book::new(Kept::Asked), Arc::new(may_merge()));
        let e = Edge {
            rules: Some(rules.clone()),
            ..on(&host, Who::Cycle, &book)
        };
        let (_, heard) = ended(e, MERGE, args.clone());
        assert_eq!(heard, wire::reply(&Reply::Outcome(says, None)), "{read:?}");
        assert_eq!(host.calls(MERGE).len() + book.seen().len(), 0);
        assert_eq!(rules.hold().expect("held").run, counted, "{read:?}");
    }
}

/// An answer that does not read names no branch, and it is no merge whose end
/// is unknown: the container would look for one.
#[test]
fn a_branch_read_that_does_not_read_refuses_the_merge() {
    let (_, args, _) = merge_as();
    for why in [p::Unread::Cut, p::Unread::Malformed, p::Unread::TooLarge] {
        let read = Outcome::Unread(why);
        let end = tehas_adapter_api::caller::end_of(&read, None);
        let host = Host::ending(vec![("changes", end)]);
        let (book, rules) = (Book::new(Kept::Asked), Arc::new(may_merge()));
        let e = Edge {
            rules: Some(rules.clone()),
            ..on(&host, Who::Cycle, &book)
        };
        let (_, heard) = ended(e, MERGE, args.clone());
        let heard = String::from_utf8_lossy(&heard).into_owned();
        assert!(heard.contains("merge-own"), "{read:?}: {heard}");
        assert_eq!(host.calls(MERGE).len() + book.seen().len(), 0);
        assert_eq!(rules.hold().expect("held").run, 1, "{read:?}");
    }
}
