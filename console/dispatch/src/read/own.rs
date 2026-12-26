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
    Closed,
    /// The read failed: the outcome's line.
    Unread(String),
}

impl Answer {
    /// The snapshot's word for a read that answered.
    pub fn word(&self) -> Option<&'static str> {
        match self {
            Answer::Open => Some("open"),
            Answer::Closed => Some("closed"),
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
                TicketState::Closed(_) => Answer::Closed,
            },
            Err(o) => Answer::Unread(tehas_adapter_api::caller::said_briefly(&o).to_string()),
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
/// marks, read whole, says the newest change of that mark was its removal.
/// None where the newest change put it on, or there is none, or the read
/// fails, which leaves its line in `said`. The pinned plugin answers up to
/// 100 events of marks: past that the read is cut, and the caller, which
/// asks only of an issue whose labels carry no question mark, has those
/// labels to go by: the mark is off by `now`, and that is said (#5657). The
/// newest events alone are not asked: the host's gate refuses its read of
/// them.
pub fn question_off(
    tickets: Option<&mut (dyn Tickets + '_)>,
    n: u64,
    now: i64,
    said: &mut Vec<String>,
) -> Option<i64> {
    use tehas_ports::{Happened, HappenedKind, Outcome, Unread, Window, ALL_MAX};
    let key = TicketKey::Number(NonZeroU64::new(n)?);
    let only = [HappenedKind::Marked, HappenedKind::Unmarked];
    let took = match tickets?.history(&key, Window::Whole(ALL_MAX), Some(&only)) {
        Ok(took) => took,
        Err(Outcome::Unread(Unread::Cut)) => {
            said.push(format!(
                "the history of marks of #{n} is past what the read holds, so its planning session ends on its labels, which carry no question mark"
            ));
            return Some(now);
        }
        Err(o) => {
            said.push(marks_unread(n, &o));
            return None;
        }
    };
    let question = Mark::State(State::Question);
    let newest = took.items.iter().rev().find(
        |e| matches!(&e.what, Happened::Marked(m) | Happened::Unmarked(m) if *m == question),
    )?;
    match newest.what {
        Happened::Unmarked(_) => newest.at.map(|a| a.secs()),
        _ => None,
    }
}

/// What the poll says of a planning session's issue whose history of marks
/// it could not read: the session stays open on it.
pub fn marks_unread(n: u64, o: &tehas_ports::Outcome) -> String {
    format!(
        "the history of marks of #{n} could not be read, so its planning session stays open: {}",
        tehas_adapter_api::caller::said_briefly(o)
    )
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
        assert_eq!(got[&3], Answer::Closed);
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

    /// No handle is no failed read: nothing is said of it.
    #[test]
    fn with_no_handle_no_history_of_marks_is_said_unread() {
        let mut said = Vec::new();
        assert_eq!(question_off(None, 2, 0, &mut said), None);
        assert!(said.is_empty(), "{said:?}");
    }

    /// Tickets behind the host's gate, with the pinned plugin: it refuses a
    /// read of the newest events and passes one of the whole history.
    mod gated {
        use std::num::{NonZeroU32, NonZeroU64};
        use tehas_ports::*;

        pub struct Gated(pub Box<dyn Tickets>);

        macro_rules! unasked {
            ($($m:ident($($t:ty),*) -> $r:ty;)*) => {$(
                fn $m(&mut self, $(_: $t),*) -> $r {
                    unreachable!("only the history is asked")
                }
            )*};
        }

        impl Reports for Gated {
            unasked!(take_reports() -> Got<Vec<Report>>;);
        }

        impl Cites for Gated {
            fn cite(&self, what: &Cite) -> String {
                self.0.cite(what)
            }
            fn link(&self, what: &Cite) -> Option<WebLink> {
                self.0.link(what)
            }
        }

        impl Tickets for Gated {
            fn history(
                &mut self,
                key: &TicketKey,
                window: Window,
                only: Option<&[HappenedKind]>,
            ) -> Got<Took<TicketEvent>> {
                match window {
                    Window::Last(_) => Err(Outcome::Refused(Refusal::Invalid)),
                    whole => self.0.history(key, whole, only),
                }
            }
            unasked!(
                ticket(&TicketKey, Depth, Option<Window>) -> Got<Ticket>;
                what_is(NonZeroU64) -> Got<Item>;
                what_are(&[NonZeroU64]) -> Vec<(NonZeroU64, Got<Item>)>;
                list(&Filter, Bound) -> Got<Whole<TicketDigest>>;
                recent(&Filter, NonZeroU32) -> Got<Took<TicketDigest>>;
                count(&Filter) -> Got<u64>;
                several(&[TicketKey]) -> Vec<(TicketKey, Got<TicketDigest>)>;
                several_with_closers(&[TicketKey]) -> Vec<(TicketKey, Got<WithCloser>)>;
                notes(&TicketKey, Window) -> Got<Took<Comment>>;
                note_edits(&CommentId, Bound) -> Got<Whole<Edit>>;
                blockers(&TicketKey) -> Got<Whole<Blocker>>;
                parts(&TicketKey) -> Got<Whole<Part>>;
                closed_since(&Filter, At, Bound) -> Got<Whole<ClosedTicket>>;
                search(&str, Within, Option<bool>, NonZeroU32) -> Got<Took<TicketDigest>>;
                filed_by(&AccountId, At, Bound) -> Got<Whole<Filed>>;
                find_marked(&Mark, &MarkerKind, &MarkerKey, Option<bool>) -> Got<Whole<TicketKey>>;
                kinds() -> Got<Whole<Kind>>;
                marks(Bound) -> Got<Whole<MarkHeld>>;
                targets(Bound) -> Got<Whole<Target>>;
                delta(Option<&Cursor>, Bound) -> Got<TicketDelta>;
            );
            fn new_ticket_link(&self, title: &str, text: &str) -> WebLink {
                self.0.new_ticket_link(title, text)
            }
        }
    }

    /// A history of marks past what the read holds is no failed read: the
    /// caller asks only of an issue whose labels carry no question mark, so
    /// the mark is off by now, and that is said. Any other failure is still
    /// none, and the session stays open (#5657).
    #[test]
    fn a_history_past_the_read_ends_on_the_labels_at_now() {
        let now = 1_800_000_000;
        let ask = |fault: Fault| {
            let faulty =
                Faulty::new(FakeSite::new(&world())).on(Op::Tickets(TicketsOp::History), fault);
            let mut t = faulty
                .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
                .unwrap();
            let mut said = Vec::new();
            let got = question_off(Some(t.as_mut()), 2, now, &mut said);
            (got, said)
        };
        let (got, said) = ask(Fault::Cut);
        assert_eq!(got, Some(now), "{said:?}");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("past what the read holds"), "{said:?}");
        let (got, said) = ask(Fault::Unreachable);
        assert_eq!(got, None, "{said:?}");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("stays open"), "{said:?}");
    }

    /// The host's gate refuses a read of the newest events alone, so the
    /// whole history is asked for when the mark came off.
    #[test]
    fn a_question_taken_off_is_heard_where_the_newest_events_are_refused() {
        use tehas_ports::Happened;
        let off = 1_793_400_060;
        let w = World::new().ticket(2, |t| {
            let mark = Mark::State(State::Question);
            t.event(
                Happened::Marked(mark.clone()),
                Some("tehas-bot"),
                Some(At::new(off - 60)),
            )
            .event(Happened::Unmarked(mark), Some("alice"), Some(At::new(off)))
        });
        let mut t = gated::Gated(tickets(&w));
        let mut said = Vec::new();
        let got = question_off(Some(&mut t), 2, 0, &mut said);
        assert_eq!((got, said), (Some(off), Vec::new()));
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
