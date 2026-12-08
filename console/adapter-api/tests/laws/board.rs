//! The ports' laws of the board, the joined reads, run against a component
//! in its two shapes: the probe that serves the world's `board` resource
//! from the ports' fakes, and the probe whose `board.open` answers
//! `refused(unsupported)`, which leaves the board to the host: the shim
//! then answers with the ports' `Join` over the adapter's tickets,
//! blueprints and code host handles for the same actor and caller, and the
//! host's links (10.2). Each law is the one `console/ports/tests/laws.rs`
//! runs on the fake, unchanged, with its fixtures, on both shapes; where
//! the ports' laws say the answers must agree, the two shapes answer alike,
//! and as the fake's own board answers.

use std::num::{NonZeroU32, NonZeroU64};
use std::sync::Arc;

use crate::probe::{self, Lie};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::laws;
use tehas_ports::*;

const C: Caller = Caller::new("test.adapter.board");

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn b(n: u32) -> Bound {
    Bound::new(n).unwrap()
}

fn n32(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap()
}

fn n(x: u64) -> NonZeroU64 {
    NonZeroU64::new(x).unwrap()
}

fn cn(x: u64) -> ChangeNo {
    ChangeNo::new(x).unwrap()
}

/// What the board's `open` answers where the probe leaves the board to
/// the host.
const LEFT: Outcome = Outcome::Refused(Refusal::Unsupported);

/// Each law that reads an item runs in both setups.
fn both() -> [World; 2] {
    [World::same_item(), World::split()]
}

/// The blueprint and change numbers of the world's first item.
fn firsts(w: &World) -> (u64, u64) {
    match w.key(1) {
        TicketKey::Number(_) => (1, 50),
        TicketKey::Key(_) => (101, 501),
    }
}

type Adapter = tehas_adapter_api::Adapter<probe::Host>;

/// The two shapes of the component: the one that serves the board, and the
/// one whose `board.open` leaves it to the host's `Join`.
fn shapes() -> [(&'static str, Lie); 2] {
    [
        ("served", Lie::None),
        ("left to the host", Lie::Board(LEFT)),
    ]
}

/// An adapter through the probe over the fake of `w`, the host's links the
/// world's, as the store records them.
fn adapter(w: &World, lie: Lie) -> Adapter {
    probe::linked(FakeSite::new(w), lie, Arc::new(w.clone()))
}

/// A board through the probe over the fake of `w`, as `by`.
fn board(w: &World, by: &Actor, lie: Lie) -> (Adapter, Box<dyn Board + Send>) {
    let a = adapter(w, lie);
    let h = a.board(by, C).unwrap();
    (a, h)
}

#[test]
fn board_as_blockers_name_each_number() {
    let at = At::new(5);
    let w = World::same_item()
        .ticket(1, |t| t.title("open"))
        .ticket(2, |t| t.title("closed").closed(CloseReason::Done))
        .change(50, "a", |c| c.title("open change"))
        .change(51, "b", |c| {
            c.title("merged").state(ChangeState::Merged {
                at,
                by: None,
                commit: None,
            })
        })
        .change(52, "c", |c| {
            c.title("closed change").state(ChangeState::Closed { at })
        });
    let ticket = |x: u64, s| {
        Ok(Blocker::new(
            Ref::Here(Item::Ticket(TicketKey::Number(n(x)))),
            s,
        ))
    };
    let change = |x: u64, s| Ok(Blocker::new(Ref::Here(Item::Change(cn(x))), s));
    let want = [
        (n(2), ticket(2, BlockerState::Closed)),
        (n(50), change(50, BlockerState::Open)),
        (n(1), ticket(1, BlockerState::Open)),
        (n(51), change(51, BlockerState::Merged)),
        (n(999), Err(Outcome::NotFound)),
        (n(52), change(52, BlockerState::Closed)),
        (n(1), ticket(1, BlockerState::Open)),
    ];
    for (shape, lie) in shapes() {
        let (_a, mut h) = board(&w, &full(), lie);
        if let Err(e) = laws::board::as_blockers_name_each_number(h.as_mut(), &want) {
            panic!("{shape}: {}: {}", e.law, e.what);
        }
        let wrong = laws::board::as_blockers_name_each_number(
            h.as_mut(),
            &[(n(1), ticket(1, BlockerState::Closed))],
        );
        assert!(wrong.is_err(), "{shape}: a wrong state passed");
    }
}

/// Where numbers name no ticket (a split setup), each is
/// `Refused(Unsupported)`, served or left to the host alike.
#[test]
fn board_as_blockers_is_unsupported_where_numbers_name_no_ticket() {
    let w = World::split().ticket(1, |t| t.title("open"));
    for (shape, lie) in shapes() {
        let (_a, mut h) = board(&w, &full(), lie);
        assert_eq!(h.as_blockers(&[n(1)]), vec![(n(1), Err(LEFT))], "{shape}");
    }
}

#[test]
fn board_one_item_fails_alone() {
    for w in both() {
        let at = w.now();
        let w = w
            .ticket(1, |t| t.title("small"))
            .ticket(2, |t| t.title("big").events(5, at))
            .ticket(3, |t| t.title("small too").events(2, at));
        let ask = {
            let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
            ask.history = Some(Window::Whole(b(3)));
            ask
        };
        for (shape, lie) in shapes() {
            let (_a, mut h) = board(&w, &full(), lie);
            if let Err(e) = laws::board::one_item_fails_alone(h.as_mut(), &ask, b(50), &w.key(2)) {
                panic!("{shape}: {}: {}", e.law, e.what);
            }
        }
    }
}

#[test]
fn board_a_window_per_kind_cuts_no_other() {
    for w in both() {
        let at = w.now();
        let w = w.ticket(1, |t| {
            t.title("busy")
                .events(8, at)
                .event(
                    Happened::Retitled {
                        from: "a".into(),
                        to: "b".into(),
                    },
                    Some("alice"),
                    Some(At::new(at.secs() + 3)),
                )
                .act(Act::Approve, "alice")
        });
        let ask = {
            let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
            ask.history = Some(Window::Last(n32(2)));
            ask.history_by_kind = vec![
                (HappenedKind::Marked, Window::Whole(b(50))),
                (HappenedKind::Unmarked, Window::Last(n32(1))),
                (HappenedKind::Retitled, Window::Whole(b(50))),
                (HappenedKind::Marked, Window::Last(n32(1))),
            ];
            ask
        };
        for (shape, lie) in shapes() {
            let a = adapter(&w, lie);
            let mut h = a.board(&full(), C).unwrap();
            let mut t = a.tickets(&full(), C).unwrap();
            if let Err(e) = laws::board::a_window_per_kind_cuts_no_other(
                h.as_mut(),
                t.as_mut(),
                &w.key(1),
                &ask,
            ) {
                panic!("{shape}: {}: {}", e.law, e.what);
            }
            let item = h.work_item(&w.key(1), &ask).unwrap();
            let marked = item
                .ticket
                .history
                .items
                .iter()
                .filter(|e| e.what.kind() == HappenedKind::Marked)
                .count();
            // Four of the turns and the approval: none cut by the busy kind.
            assert_eq!(marked, 5, "{shape}");
            assert!(item.ticket.history.more, "{shape}");
        }
    }
}

/// A world of every part a joined read gives: an open ticket linked to a
/// blueprint with notes and comments, an open and a merged change closing
/// it, a closed ticket, and a target holding both tickets.
fn joined(w: World) -> World {
    let (bp, ch) = firsts(&w);
    let at = w.now();
    let w = w
        .target("t1", "the first target", None)
        .ticket(1, |t| t.title("open").target("t1").events(3, at))
        .ticket(2, |t| {
            t.title("closed").target("t1").closed(CloseReason::Done)
        })
        .ticket(3, |t| t.title("another"))
        .blueprint(bp, |b| b.title("plan").body("Do it."))
        .change(ch, "work", |c| c.title("open change").closes(bp))
        .change(ch + 1, "done", |c| {
            c.title("merged change")
                .closes(bp)
                .state(ChangeState::Merged {
                    at,
                    by: None,
                    commit: None,
                })
        });
    let w = match w.key(1) {
        TicketKey::Number(_) => w,
        TicketKey::Key(_) => w.link(1, bp),
    };
    w.advance(10);
    w
}

fn every_ask() -> BoardAsk {
    let mut ask = BoardAsk::new(Depth::All);
    ask.changes = Some((ChangeStates::All, Window::Whole(b(50))));
    ask
}

fn change_ask() -> ChangeAsk {
    ChangeAsk {
        filter: ChangeFilter::default(),
        files: Some(b(50)),
        closing: true,
        siblings: Some(b(50)),
        activity: Some(Window::Whole(b(50))),
    }
}

/// What a board answers to each joined read of the `joined` world.
type Answers = (
    Got<OpenWork>,
    Got<WorkItem>,
    Got<Whole<(TicketKey, Got<WorkItem>)>>,
    Got<Whole<(TicketKey, Got<WorkItem>)>>,
    Got<Whole<ChangeItem>>,
    Vec<(NonZeroU64, Got<Blocker>)>,
);

fn answers(h: &mut dyn Board, w: &World) -> Answers {
    let ask = every_ask();
    (
        h.open_work(&ask, b(50)),
        h.work_item(&w.key(1), &ask),
        h.closed_work(&ask, At::new(0), b(50)),
        h.target_work(&ask, &TargetId::new("t1"), b(50)),
        h.open_changes(&change_ask(), b(50)),
        h.as_blockers(&[n(1), n(2), n(999)]),
    )
}

/// The served board and the one left to the host answer each joined read
/// as the fake's own board does: nothing is lost through the component,
/// and the host's `Join` reads the same items over the other handles.
#[test]
fn the_board_left_to_the_host_answers_as_the_served_one() {
    for w in both() {
        let w = joined(w);
        let site = FakeSite::new(&w);
        let mut direct = site.board(&full(), C).unwrap();
        let want = answers(direct.as_mut(), &w);
        let work = want.0.as_ref().unwrap();
        assert_eq!(work.items.items().len(), 2, "the open tickets");
        let item = want.1.as_ref().unwrap();
        assert_eq!(item.blueprints.len(), 1, "the linked blueprint");
        assert_eq!(item.changes.items.len(), 2, "the changes that close it");
        assert_eq!(
            want.2.as_ref().unwrap().items().len(),
            1,
            "the closed ticket"
        );
        assert_eq!(want.3.as_ref().unwrap().items().len(), 2, "the target's");
        assert_eq!(want.4.as_ref().unwrap().items().len(), 1, "the open change");
        for (shape, lie) in shapes() {
            let (_a, mut h) = board(&w, &full(), lie);
            assert!(answers(h.as_mut(), &w) == want, "{shape}");
        }
    }
}

/// Left to the host, the board is the `Join` over the tickets, blueprints
/// and code host handles the adapter opens for the same actor and caller:
/// each read is sent as that actor and metered under that caller.
#[test]
fn the_board_left_to_the_host_joins_handles_of_the_same_actor_and_caller() {
    const JOINED: Caller = Caller::new("test.adapter.joined");
    let by = Actor::Ours(Scope::Cycle);
    for w in both() {
        let w = joined(w);
        let site = FakeSite::new(&w);
        let a = probe::linked(site.clone(), Lie::Board(LEFT), Arc::new(w.clone()));
        let mut h = a.board(&by, JOINED).unwrap();
        let sent = w.sent();
        let item = h.work_item(&w.key(1), &every_ask()).unwrap();
        assert_eq!(item.changes.items.len(), 2);
        assert!(w.sent() > sent, "the join read the site");
        assert_eq!(w.sent_by(&by), w.sent() - sent, "every read as the cycle");
        let rows = site.meter();
        assert!(!rows.is_empty(), "the reads are metered");
        for r in &rows {
            assert_eq!(r.caller, JOINED, "{r:?}");
        }
        let ports: Vec<PortName> = rows.iter().map(|r| r.port).collect();
        for port in [PortName::Tickets, PortName::Blueprints, PortName::CodeHost] {
            assert!(ports.contains(&port), "{port:?} in {ports:?}");
        }
        assert!(
            !ports.contains(&PortName::Board),
            "the site's own board was asked: {ports:?}"
        );
    }
}

/// Any other answer of the board's `open` is passed on, never joined: the
/// host's `Join` answers only where the adapter leaves the board to it.
#[test]
fn a_board_open_that_answers_otherwise_is_passed_on() {
    let w = joined(World::same_item());
    for o in [
        Outcome::Forbidden,
        Outcome::SignedOut,
        Outcome::NotFound,
        Outcome::Refused(Refusal::Invalid),
        Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        },
    ] {
        let a = adapter(&w, Lie::Board(o.clone()));
        assert_eq!(a.board(&full(), C).map(drop).unwrap_err(), o);
    }
    let a = adapter(&w, Lie::TrapOpen);
    assert_eq!(
        a.board(&full(), C).map(drop).unwrap_err(),
        tehas_adapter_api::shim::TRAPPED
    );
}

/// Each board read that traps is the port's failure, each number of
/// `as_blockers` alone, and the traps are counted under the board port.
#[test]
fn a_trap_through_the_board_is_the_ports_failure() {
    let trapped = tehas_adapter_api::shim::TRAPPED;
    let w = joined(World::same_item());
    let (_a, mut h) = board(&w, &full(), Lie::Trap);
    let t = Err(trapped.clone());
    let ask = every_ask();
    assert_eq!(h.open_work(&ask, b(50)).map(drop), t);
    assert_eq!(h.work_item(&w.key(1), &ask).map(drop), t);
    assert_eq!(h.closed_work(&ask, At::new(0), b(50)).map(drop), t);
    assert_eq!(
        h.target_work(&ask, &TargetId::new("t1"), b(50)).map(drop),
        t
    );
    assert_eq!(h.open_changes(&change_ask(), b(50)).map(drop), t);
    assert_eq!(
        h.as_blockers(&[n(1), n(2)]),
        vec![(n(1), Err(trapped.clone())), (n(2), Err(trapped.clone()))]
    );
    let mut own = Report::new(PortName::Board, trapped);
    own.calls = 6;
    assert_eq!(h.take_reports(), vec![own]);
    assert_eq!(h.take_reports(), vec![], "a report is taken once");
}

/// The served board's reports are the site's board's, each kind once with
/// its count, and taken once.
#[test]
fn the_boards_reports_are_the_sites() {
    let w = joined(World::same_item());
    let site = FakeSite::new(&w);
    let mut direct = site.board(&full(), C).unwrap();
    direct
        .work_item(&TicketKey::Number(n(999)), &every_ask())
        .ok();
    let want = direct.take_reports();
    assert!(!want.is_empty(), "the fake reports the read it refused");
    for (shape, lie) in shapes() {
        let (_a, mut h) = board(&w, &full(), lie);
        h.work_item(&TicketKey::Number(n(999)), &every_ask()).ok();
        assert_eq!(h.take_reports(), want, "{shape}");
        assert_eq!(h.take_reports(), vec![], "{shape}: a report is taken once");
    }
}

/// A list answer past the bound asked is `Unread(Cut)`: the component that
/// answers each item twice is held to the bound, for each joined list.
#[test]
fn a_board_list_past_its_bound_is_cut() {
    let cut = Err(Outcome::Unread(Unread::Cut));
    let w = joined(World::same_item());
    let ask = every_ask();
    let (_a, mut h) = board(&w, &full(), Lie::Twice);
    assert_eq!(h.open_work(&ask, b(2)).map(drop), cut);
    assert_eq!(h.closed_work(&ask, At::new(0), b(1)).map(drop), cut);
    assert_eq!(
        h.target_work(&ask, &TargetId::new("t1"), b(2)).map(drop),
        cut
    );
    assert_eq!(h.open_changes(&change_ask(), b(1)).map(drop), cut);
    // Asked for twice as many, each answer holds each item twice.
    let (_a, mut h) = board(&w, &full(), Lie::Twice);
    assert_eq!(
        h.open_work(&ask, b(4)).map(|o| o.items.items().len()),
        Ok(4)
    );
    assert_eq!(
        h.closed_work(&ask, At::new(0), b(2))
            .map(|l| l.items().len()),
        Ok(2)
    );
    assert_eq!(
        h.open_changes(&change_ask(), b(2)).map(|l| l.items().len()),
        Ok(2)
    );
}

/// The factory's account at read scope reads and writes nothing, through
/// the component: its board read handle is made, served or left to the
/// host, and every write handle is `Forbidden`. A board whose `open` the
/// component refuses otherwise breaks the law.
#[test]
fn scopes_read_scope_fetches_and_writes_nothing() {
    for w in both() {
        let at = w.head("main").unwrap();
        let w = w.tag("v2.0.0", &at).release("v2.0.0", &[]);
        for (shape, lie) in shapes() {
            let a = adapter(&w, lie);
            let wrote = w.wrote().len();
            if let Err(e) = laws::scopes::read_scope_fetches_and_writes_nothing(&a, C) {
                panic!("{shape}: {}: {}", e.law, e.what);
            }
            assert_eq!(w.wrote().len(), wrote, "{shape}");
        }
        let a = adapter(&w, Lie::Board(Outcome::Forbidden));
        let e = laws::scopes::read_scope_fetches_and_writes_nothing(&a, C).unwrap_err();
        assert_eq!(e.law, "scopes::read_scope_fetches_and_writes_nothing");
    }
}
