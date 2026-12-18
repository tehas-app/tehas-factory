//! The poll's own reads of the issues it would end something of and the
//! queue's page did not give: each read by its number, in one ask of the
//! tickets port, at most `CAP` a poll. A read answers open or closed; a
//! failed one, a key the site does not find among them, is unread; a number
//! past the cap is not read, and stays missing. The bot's changes, which
//! end a cycle by a merge or a close, are read here too, whole or not at all.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use tehas_ports::{
    At, Author, ChangeDigest, ChangeFilter, ChangeStates, CodeHost, Mark, State, TicketKey,
    TicketState, Tickets,
};

/// The most issues one poll reads by number.
pub const CAP: usize = 20;

/// What the own read of one issue answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Open,
    /// Closed, with the marks the one read saw on it: the snapshot keeps
    /// them with the word, so the clear of a parked issue rests on this
    /// read alone and asks the site no second time.
    Closed(Vec<Mark>),
    /// The read failed: the outcome's line.
    Unread(String),
}

impl Answer {
    /// The snapshot's word for a read that answered.
    pub fn word(&self) -> Option<&'static str> {
        match self {
            Answer::Open => Some("open"),
            Answer::Closed(_) => Some("closed"),
            Answer::Unread(_) => None,
        }
    }
}

/// The numbers to read, at most `CAP`: `needs` in their order, then `rest`
/// from a place that turns with `turn`, so a number that never reads cannot
/// keep the rest unread for good. A number is asked once.
pub fn asked(needs: &[u64], rest: &[u64], turn: u64) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for &n in needs {
        if out.len() < CAP && !out.contains(&n) {
            out.push(n);
        }
    }
    let rest: Vec<u64> = rest.iter().copied().filter(|n| !out.contains(n)).collect();
    if rest.is_empty() {
        return out;
    }
    let from = (turn % rest.len() as u64) as usize;
    for n in rest[from..].iter().chain(&rest[..from]) {
        if out.len() >= CAP {
            break;
        }
        if !out.contains(n) {
            out.push(*n);
        }
    }
    out
}

/// The answers of `numbers`, read in one ask. A read the site failed on a
/// bad minute is asked once more, as the queue's reads are (`passing`, the
/// core's retry rule). With no tickets handle every number is unread.
pub fn read(
    tickets: Option<&mut (dyn Tickets + '_)>,
    numbers: &[u64],
    owed: fn(&tehas_ports::Outcome) -> bool,
) -> BTreeMap<u64, Answer> {
    read_asking(tickets, numbers, owed).0
}

/// `read`, with the numbers read open that carry the question mark.
pub fn read_asking(
    tickets: Option<&mut (dyn Tickets + '_)>,
    numbers: &[u64],
    owed: fn(&tehas_ports::Outcome) -> bool,
) -> (BTreeMap<u64, Answer>, BTreeSet<u64>) {
    let mut out = BTreeMap::new();
    let mut asking = BTreeSet::new();
    let keys: Vec<TicketKey> = numbers
        .iter()
        .filter_map(|n| NonZeroU64::new(*n).map(TicketKey::Number))
        .collect();
    if keys.is_empty() {
        return (out, asking);
    }
    let Some(tickets) = tickets else {
        for n in numbers {
            out.insert(
                *n,
                Answer::Unread("the poll has no tickets handle to read it by".to_string()),
            );
        }
        return (out, asking);
    };
    let mut got = tickets.several(&keys);
    let again: Vec<TicketKey> = got
        .iter()
        .filter(|(_, g)| matches!(g, Err(o) if owed(o)))
        .map(|(k, _)| k.clone())
        .collect();
    if !again.is_empty() {
        let second = tickets.several(&again);
        for (k, g) in second {
            if let Some(slot) = got.iter_mut().find(|(x, _)| *x == k) {
                slot.1 = g;
            }
        }
    }
    for (k, g) in got {
        let TicketKey::Number(n) = k else { continue };
        let a = match g {
            Ok(d) => match d.state {
                TicketState::Open => {
                    if d.marks.contains(&Mark::State(State::Question)) {
                        asking.insert(n.get());
                    }
                    Answer::Open
                }
                TicketState::Closed(_) => Answer::Closed(d.marks),
            },
            Err(o) => Answer::Unread(o.line().to_string()),
        };
        out.insert(n.get(), a);
    }
    // A number the site left out of its answer was not read.
    for n in numbers {
        out.entry(*n)
            .or_insert_with(|| Answer::Unread("the site's answer left it out".to_string()));
    }
    (out, asking)
}

/// When the question mark last came off issue `n`, where its history of
/// that mark says the newest change was its removal. None where the read
/// fails, or the newest change put it on, or there is none.
pub fn question_off(tickets: Option<&mut (dyn Tickets + '_)>, n: u64) -> Option<i64> {
    use std::num::NonZeroU32;
    use tehas_ports::{Happened, HappenedKind, Window};
    let key = TicketKey::Number(NonZeroU64::new(n)?);
    let only = [HappenedKind::Marked, HappenedKind::Unmarked];
    let took = tickets?
        .history(&key, Window::Last(NonZeroU32::new(100)?), Some(&only))
        .ok()?;
    let question = Mark::State(State::Question);
    let newest = took.items.iter().rev().find(
        |e| matches!(&e.what, Happened::Marked(m) | Happened::Unmarked(m) if *m == question),
    )?;
    match newest.what {
        Happened::Unmarked(_) => newest.at.map(|a| a.secs()),
        _ => None,
    }
}

/// The changes of the handle's own account, in every state, updated at
/// or after `since`, read whole through the code host; a bad minute is
/// asked once more. None when no list was read whole: a cut list, a failed
/// read or no handle. A cycle is stopped for its change only on such a
/// list, so a change the list could not give never decides.
pub fn bot_changes(
    host: Option<&mut (dyn CodeHost + '_)>,
    since: i64,
    owed: fn(&tehas_ports::Outcome) -> bool,
) -> Option<Vec<ChangeDigest>> {
    let host = host?;
    let filter = ChangeFilter {
        states: ChangeStates::All,
        author: Some(Author::Me),
        updated_since: Some(At::new(since)),
        ..Default::default()
    };
    let got = match host.changes(&filter, tehas_ports::ALL_MAX) {
        Err(o) if owed(&o) => host.changes(&filter, tehas_ports::ALL_MAX),
        first => first,
    };
    got.ok().map(|w| w.into_items())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op, TicketsOp, World};
    use tehas_ports::{Actor, Caller, CloseReason, Scope, Site};

    fn tickets(world: &World) -> Box<dyn Tickets> {
        FakeSite::new(world)
            .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap()
    }

    fn never(_: &tehas_ports::Outcome) -> bool {
        false
    }

    /// #2 is open and #3 closed on the site; #4 is no ticket there.
    fn world() -> World {
        World::new()
            .ticket(2, |t| t.title("open"))
            .ticket(3, |t| t.title("closed").closed(CloseReason::Done))
    }

    #[test]
    fn an_issue_is_closed_only_by_its_own_read() {
        let mut t = tickets(&world());
        let got = read(Some(t.as_mut()), &[2, 3], never);
        assert_eq!(got[&2], Answer::Open);
        assert_eq!(got[&3], Answer::Closed(vec![]));
    }

    #[test]
    fn an_issue_not_found_is_no_closed_issue() {
        let mut t = tickets(&world());
        let got = read(Some(t.as_mut()), &[4], never);
        assert!(
            matches!(&got[&4], Answer::Unread(_)),
            "not found is unread: {got:?}"
        );
    }

    #[test]
    fn an_own_read_that_fails_is_unread_not_closed() {
        let faulty = Faulty::new(FakeSite::new(&world()))
            .on(Op::Tickets(TicketsOp::Several), Fault::Unreachable);
        let mut t = faulty
            .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let got = read(Some(t.as_mut()), &[2, 3], never);
        assert!(matches!(&got[&2], Answer::Unread(_)), "{got:?}");
        assert!(matches!(&got[&3], Answer::Unread(_)), "{got:?}");
    }

    #[test]
    fn with_no_handle_every_number_is_unread() {
        let got = read(None, &[2], never);
        assert!(matches!(&got[&2], Answer::Unread(_)));
    }

    #[test]
    fn the_own_reads_stop_at_the_cap_and_the_rest_are_missing() {
        let needs: Vec<u64> = (1..=15).collect();
        let rest: Vec<u64> = (101..=110).collect();
        let got = asked(&needs, &rest, 0);
        assert_eq!(got.len(), CAP);
        assert_eq!(&got[..15], &needs[..], "the needs come first, in order");
        assert_eq!(&got[15..], &[101, 102, 103, 104, 105]);
        // The place in the rest turns: another poll reads others.
        let later = asked(&needs, &rest, 7);
        assert_eq!(&later[15..], &[108, 109, 110, 101, 102]);
        // Past the cap nothing is read, so nothing is answered.
        let w = (1..=30).fold(World::new(), |w, n| w.ticket(n, |t| t.title("x")));
        let mut t = tickets(&w);
        let all: Vec<u64> = (1..=30).collect();
        let answers = read(Some(t.as_mut()), &asked(&all, &[], 0), never);
        assert_eq!(answers.len(), CAP);
        assert!(!answers.contains_key(&21));
    }

    /// The bot's changes come whole, its own alone; a list the site cuts,
    /// or one it fails, is no list, never a shorter one.
    #[test]
    fn the_bots_changes_are_read_whole_or_not_at_all() {
        let w = World::new().change(30, "feature/issue-7-a", |c| c).change(
            31,
            "feature/issue-7-b",
            |c| c.author("alice"),
        );
        let by = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut h = FakeSite::new(&w).code_host(&by.0, by.1).unwrap();
        let got = bot_changes(Some(h.as_mut()), 0, never).expect("a whole list");
        let numbers: Vec<u64> = got.iter().map(|d| d.no.get()).collect();
        assert_eq!(numbers, vec![30], "the bot's own changes alone");
        // Nothing updated since a later time.
        let later = w.now().secs() + 60;
        assert_eq!(
            bot_changes(Some(h.as_mut()), later, never),
            Some(Vec::new())
        );
        for fault in [Fault::Cut, Fault::Unreachable] {
            let faulty =
                Faulty::new(FakeSite::new(&w)).on(Op::CodeHost(CodeHostOp::Changes), fault);
            let mut h = faulty.code_host(&by.0, by.1).unwrap();
            assert_eq!(bot_changes(Some(h.as_mut()), 0, never), None);
        }
        assert_eq!(bot_changes(None, 0, never), None);
    }
}
