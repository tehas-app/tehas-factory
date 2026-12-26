//! The poll's read of who credits each approval: the board's history of
//! each open issue, the issue's own history read whole where the board's
//! was cut, and the repository's marks read again after those reads, all
//! judged once by `tehas_core::credit`.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use std::path::Path;

use tehas_core::accounts;
use tehas_core::credit::{
    self, Account, Approvers, Approves, Consumed, CreditRead, Credits, IssueRead, PinState,
};
use tehas_core::hold_reads::place;
use tehas_ports::{
    Blueprints, Got, HappenedKind, Mark, MarkHeld, OpenWork, Outcome, TicketEvent, TicketKey,
    Tickets, Took, Unread, Whole, Window, ALL_MAX,
};

use crate::read::who::{Node, Who};
use crate::settings::Settings;
use crate::snapshot::Doubt;

/// The issues a poll reads the whole history of, past which the rest wait
/// for a later poll.
pub const OWN_READS_MAX: usize = 20;

/// The reads the credit takes beyond the board's answer.
pub trait Reads {
    /// An issue's history of marks, retitles and reopenings, whole.
    fn history(&mut self, n: NonZeroU64) -> Got<Took<TicketEvent>>;
    /// The repository's marks.
    fn marks(&mut self) -> Got<Whole<MarkHeld>>;
}

/// The kinds an issue's own history is read with. Retitled beside the
/// marks: the read takes the timeline, whose events carry their ids.
pub(super) const HISTORY_KINDS: [HappenedKind; 4] = [
    HappenedKind::Marked,
    HappenedKind::Unmarked,
    HappenedKind::Retitled,
    HappenedKind::Reopened,
];

/// An issue's history of marks, retitles and reopenings, read whole: the kinds and the
/// bound the credit reads histories with, spelled once here. The page's read
/// of an issue it does not trust whole asks this, so the judge's read and
/// the page's answer are the one read of the port.
pub(super) fn whole_history(t: &mut dyn Tickets, n: NonZeroU64) -> Got<Took<TicketEvent>> {
    Tickets::history(
        t,
        &TicketKey::Number(n),
        Window::Whole(ALL_MAX),
        Some(&HISTORY_KINDS),
    )
}

impl Reads for dyn Tickets + '_ {
    fn history(&mut self, n: NonZeroU64) -> Got<Took<TicketEvent>> {
        whole_history(self, n)
    }

    fn marks(&mut self) -> Got<Whole<MarkHeld>> {
        Tickets::marks(self, ALL_MAX)
    }
}

/// An issue's history as the board or its own read gave it.
type History = Got<Took<TicketEvent>>;

/// An issue to judge: its number, the marks it carries where the board gave it, the board's answer on
/// them where the board gave the issue, and its history.
type Item<'a> = (u64, Option<&'a [Mark]>, Option<&'a [MarkHeld]>, History);

/// The issues a poll reads the comments of for the comment approval, past
/// which no further issue can be approved by comment this poll.
pub const OWN_COMMENTS_MAX: usize = OWN_READS_MAX;

/// What the comment approval asks of each issue the board carries ready or
/// blocked, up to [`OWN_COMMENTS_MAX`] of them: its comments whole, the
/// sum its approval comment must name, and the comment ids the store says
/// are already used, with the issue's newest start. `sums` gives the sum
/// of an issue's title and text as written, as the poll reads them now, None when either could not be read: an issue
/// with no sum is not read at all. `used` is None when the store's mark of
/// the used comments could not be read, which no comment then crosses; an
/// issue the mark simply does not name is read as having used none. An
/// issue whose comments could not be read is carried as a failed read: it
/// approves nothing and waits. Past the cap, each issue left unread gets a
/// line for the log and is carried as capped: it waits too.
pub fn approves(
    bp: &mut dyn Blueprints,
    work: &OpenWork,
    mark_name: &dyn Fn(&Mark) -> String,
    sums: &dyn Fn(u64) -> Option<String>,
    used: Option<&super::store::Used>,
) -> (BTreeMap<u64, Approves>, Vec<String>) {
    use tehas_ports::BlueprintNo;
    let mut map = BTreeMap::new();
    let mut lines = Vec::new();
    let mut read = 0;
    for (key, item) in work.items.items() {
        let (TicketKey::Number(n), Ok(item)) = (key, item) else {
            continue;
        };
        let wants = item
            .ticket
            .digest
            .marks
            .iter()
            .any(|m| is_start_mark(&mark_name(m)));
        if !wants {
            continue;
        }
        let Some(sum) = sums(n.get()) else {
            continue;
        };
        if read == OWN_COMMENTS_MAX {
            lines.push(format!(
                "tehas: #{n} is not approved by comment this poll: this poll read the comments of {OWN_COMMENTS_MAX} issues already"
            ));
            // Carried as capped, so it waits with its label on rather than
            // being judged on its label alone.
            map.insert(
                n.get(),
                Approves {
                    comments: Ok(tehas_ports::Whole::new(Vec::new())),
                    sum,
                    used: None,
                    last_start: None,
                    capped: true,
                },
            );
            continue;
        }
        read += 1;
        let Some(no) = BlueprintNo::new(n.get()) else {
            continue;
        };
        let comments = bp.comments(no, ALL_MAX);
        map.insert(
            n.get(),
            Approves {
                comments,
                sum,
                used: used.map(|u| u.ids.get(&n.get()).cloned().unwrap_or_default()),
                last_start: used.and_then(|u| u.starts.get(&n.get()).copied()),
                capped: false,
            },
        );
    }
    (map, lines)
}

/// Whether a mark names an issue the poll would start on: the ready label,
/// or the blocked that stands beside it. The comment approval reads the
/// comments of these issues and of no others.
fn is_start_mark(name: &str) -> bool {
    matches!(
        credit::GrantLabel::named(name),
        Some(credit::GrantLabel::Ready | credit::GrantLabel::Blocked)
    )
}

/// What the snapshot read that the credit takes: the board's open work,
/// the issues whose board history the poll does not trust whole, the whole
/// histories it already read of those issues, and the repository's marks as
/// read before the histories.
pub struct Inputs {
    pub work: OpenWork,
    pub cut: BTreeSet<u64>,
    /// The whole histories the snapshot already read of the issues it cut
    /// short, as [`whole_history`] gives them: the judge takes these rather
    /// than read again.
    pub answers: BTreeMap<u64, Got<Took<TicketEvent>>>,
    pub marks_before: Got<Whole<MarkHeld>>,
}

/// What the read gives the poll: the credits, and a line for each issue
/// that waits.
pub struct Judged {
    pub credits: Credits,
    pub lines: Vec<String>,
}

/// Who may approve, as the settings and `state/account-ids` say: the ids
/// recorded for the allowed logins, the bot and the millwright. The
/// millwright is always an app, the factory's own or the one
/// TEHAS_MILLWRIGHT_APP names, so its id is looked up as the bot's is. A
/// file that cannot be read allows no one.
pub fn approvers(home: &Path, c: &Settings) -> Approvers {
    let listed = accounts::listed(&c.allowed.join(" "), "");
    let (ids, accts) = match accounts::settled(home) {
        Ok(p) => (p.ids.clone(), accounts::Accounts::new(listed, p.ids)),
        Err(u) => (
            Default::default(),
            accounts::Accounts::unreadable(listed, &u),
        ),
    };
    let account = |login: &str, key: String| Account {
        login: login.to_string(),
        id: accounts::id_of(&ids, &key).map(|i| i.to_string()),
        person: false,
    };
    Approvers {
        allowed: accts.listed_ids(),
        unrecorded: accts.unrecorded(),
        bot: account(&c.bot_login, accounts::bot_key(&c.bot_login)),
        millwright: (!c.millwright.is_empty())
            .then(|| account(&c.millwright, accounts::bot_key(&c.millwright))),
    }
}

/// The author to name of each issue whose approval comments are all of
/// accounts that may not approve: the newest that gives a listed login and does
/// not count as it for its id. One of another kind than the listed account is
/// somebody else, and the bot and the millwright approve nothing whatever their
/// ids.
pub fn doubted_authors(home: &Path, c: &Settings, credits: &Credits) -> Vec<(u64, Node)> {
    let who = Who::of(home, c);
    let doubted = |a: &&tehas_ports::Account| {
        let login = a.login.as_str();
        c.allowed(login)
            && !c.is_millwright(login)
            && !accounts::factorys(login, &c.bot_login)
            && who.doubt(a).is_some_and(|d| d != Doubt::Kind)
    };
    let named = |(n, authors): (u64, &[tehas_ports::Account])| {
        let a = authors.iter().find(doubted)?;
        Some((n, who.node(&Some(a.clone()))?))
    };
    credits.comments_refused().filter_map(named).collect()
}

/// A history past what its read holds, as a cut history: a port says so by
/// its answer or by the outcome `Cut`. The next poll meets the same cut, so
/// it is not a read that failed.
fn cut_said(got: History) -> History {
    match got {
        Err(Outcome::Unread(Unread::Cut)) => {
            let mut cut = Took::default();
            cut.more = true;
            Ok(cut)
        }
        other => other,
    }
}

/// The credits of a poll that read nothing to judge: none.
pub fn nothing(pins: &PinState, approvers: &Approvers) -> Credits {
    let unread: Got<Whole<MarkHeld>> = Err(Outcome::Unread(Unread::Cut));
    credit::judge(CreditRead {
        pins,
        marks_before: &unread,
        marks_after: &unread,
        approvers,
        mark_name: &|_| String::new(),
        issues: &[],
    })
}

/// The epics in the order the poll at `now` reads them. Where they are more
/// than one poll may read, the time says which come first, so none waits
/// behind the same others poll after poll.
fn in_turn(epics: &BTreeSet<u64>, now: i64) -> Vec<NonZeroU64> {
    let mut epics: Vec<_> = epics.iter().filter_map(|n| NonZeroU64::new(*n)).collect();
    if epics.len() > OWN_READS_MAX {
        let first = place(now, epics.len());
        epics.rotate_left(first);
    }
    epics
}

/// Judge the open work. `cut` names the issues whose board history the
/// poll does not trust whole beside those the board says it cut: each is
/// read again on its own, up to [`OWN_READS_MAX`], unless `answers` holds
/// the whole history the snapshot already read of it, which judges instead
/// and spends no own read. The marks are read again
/// when the judge judged one of those histories, by its own read or by
/// the answer the page already read: with neither, the second answer
/// could only repeat the queue's, so a poll that judges no such history
/// asks once (#3821).
/// `epics` are the issues outside the open work that an approval on record
/// may come from: each history is read on its own, within the same cap.
/// `consumed` is the store's mark of how far a start
/// used up each issue's applications, None when it could not be read.
/// `approves` is what the poll read of each issue's comments for the
/// comment approval, for the issues it read them for; None when the
/// setting is off.
#[allow(clippy::too_many_arguments)]
pub fn judge<R: Reads + ?Sized>(
    reads: &mut R,
    work: &OpenWork,
    cut: &BTreeSet<u64>,
    epics: &BTreeSet<u64>,
    answers: &BTreeMap<u64, Got<Took<TicketEvent>>>,
    marks_before: &Got<Whole<MarkHeld>>,
    pins: &PinState,
    approvers: &Approvers,
    mark_name: &dyn Fn(&Mark) -> String,
    consumed: Option<&BTreeMap<u64, i64>>,
    approves: Option<&BTreeMap<u64, Approves>>,
) -> Judged {
    let mut lines = Vec::new();
    let mut own = 0;
    let mut answered = 0;
    let mut items: Vec<Item<'_>> = Vec::new();
    let open = work.items.items().iter().filter_map(|(key, item)| {
        let (TicketKey::Number(n), Ok(item)) = (key, item) else {
            return None;
        };
        Some((*n, Some(&item.ticket)))
    });
    let epics = in_turn(epics, tehas_core::time::now());
    for (n, ticket) in open.chain(epics.into_iter().map(|n| (n, None))) {
        let whole = ticket.filter(|t| !t.history.more && !cut.contains(&n.get()));
        let history = if let Some(t) = whole {
            Ok(t.history.clone())
        } else if let Some(got) = answers.get(&n.get()) {
            // The page read this history of the port already: the same
            // answer judges, and it spends no own read of the cap. The
            // read was the page's, not this judge's, and it lies further
            // in the past than an own read: the marks still ask for their
            // second answer, so a pin moved since the page can be seen.
            let got = got.clone();
            answered += 1;
            if let Err(o) = &got {
                lines.push(format!(
                    "tehas: #{n} waits: its label history could not be read: {}",
                    tehas_adapter_api::caller::said_briefly(o)
                ));
            }
            cut_said(got)
        } else if own == OWN_READS_MAX {
            let read = format!("this poll read {OWN_READS_MAX} issues' histories already");
            lines.push(match ticket {
                Some(_) => format!("tehas: #{n} waits: its label history was cut, and {read}"),
                None => format!(
                    "tehas: what rests on epic #{n} waits: it is outside the open work, and {read}"
                ),
            });
            Err(Outcome::Unread(Unread::Cut))
        } else {
            own += 1;
            let got = reads.history(n);
            if let Err(o) = &got {
                lines.push(format!(
                    "tehas: #{n} waits: its label history could not be read: {}",
                    tehas_adapter_api::caller::said_briefly(o)
                ));
            }
            cut_said(got)
        };
        items.push((
            n.get(),
            ticket.map(|t| t.digest.marks.as_slice()),
            ticket.map(|t| t.digest.marks_held.as_slice()),
            history,
        ));
    }
    let marks_after = if own > 0 || answered > 0 {
        reads.marks()
    } else {
        marks_before.clone()
    };
    let issues: Vec<IssueRead> = items
        .iter()
        .map(|(n, carried, held, history)| IssueRead {
            number: *n,
            carried: *carried,
            history,
            consumed: match consumed {
                None => Consumed::Unread,
                Some(m) => m.get(n).map_or(Consumed::Never, |t| Consumed::Through(*t)),
            },
            approve: approves.and_then(|m| m.get(n)),
            // The board's answer passes as it came. An empty list is not
            // folded into a withheld one: the judge weighs it, and an
            // answer that carries the list with no entries credits
            // nothing (#4112).
            board: *held,
        })
        .collect();
    let credits = credit::judge(CreditRead {
        pins,
        marks_before,
        marks_after: &marks_after,
        approvers,
        mark_name,
        issues: &issues,
    });
    Judged { credits, lines }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::board::fake::{label, work};
    use std::collections::BTreeMap;
    use tehas_core::credit::{Credit, GrantLabel, Why};
    use tehas_core::hold_reads::{HoldAsk, HoldPorts, Holds, HOLD_READS_MAX, STANDINGS_MAX};
    use tehas_core::label_pins::Record;
    use tehas_ports::fake::World;
    use tehas_ports::{
        Account as PortAccount, AccountId, AccountKind, Act, At, EventId, Happened, Login, MarkId,
        Realm,
    };

    const READY_ID: &str = "LA_ready";

    /// Answers the histories from the world and the marks from `marks`
    /// in turn, and writes down each call.
    struct Stub {
        world: World,
        marks: Vec<Got<Whole<MarkHeld>>>,
        calls: Vec<String>,
    }

    impl Reads for Stub {
        fn history(&mut self, n: NonZeroU64) -> Got<Took<TicketEvent>> {
            use tehas_ports::{Actor, Caller, Scope, Site};
            self.calls.push(format!("history {n}"));
            let site = tehas_ports::fake::FakeSite::new(&self.world);
            let mut t = site
                .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
                .unwrap();
            let t: &mut dyn Tickets = &mut *t;
            Reads::history(t, n)
        }

        fn marks(&mut self) -> Got<Whole<MarkHeld>> {
            self.calls.push("marks".to_string());
            self.marks.remove(0)
        }
    }

    fn held(id: &str) -> Got<Whole<MarkHeld>> {
        Ok(Whole::new(vec![MarkHeld::new(
            Mark::Act(Act::Approve),
            MarkId::new(id),
        )]))
    }

    /// Ann's ready, with every id a proof needs.
    fn ready_by_ann() -> TicketEvent {
        let mut a = PortAccount::new(Realm::CodeHost, Login::new("ann"), AccountKind::Person);
        a.id = Some(AccountId::new("101"));
        let mut e = TicketEvent::new(Happened::Marked(Mark::Act(Act::Approve)));
        e.by = Some(a);
        e.at = Some(At::new(1_000));
        e.event_id = Some(EventId::new("LE_one"));
        e.mark_id = Some(MarkId::new(READY_ID));
        e
    }

    /// Open issues 1 to `n`, each carrying ready with ann's event. The
    /// board answers ready with the pinned id, as a site answers every
    /// label it carries with one: the judge's board check runs, and a
    /// test that wants another id seeds it, or clears it to have the
    /// answer refused (#4050).
    fn world(n: u64) -> World {
        let w = (1..=n).fold(World::new(), |w, i| {
            w.ticket(i, |t| {
                t.title("t")
                    .mark(Mark::Act(Act::Approve))
                    .seeded(ready_by_ann())
            })
        });
        w.board_id(&Mark::Act(Act::Approve), READY_ID);
        w
    }

    fn approvers() -> Approvers {
        Approvers {
            allowed: ["101".to_string()].into(),
            unrecorded: Default::default(),
            bot: Account {
                login: "tehas-bot".to_string(),
                id: Some("9".to_string()),
                person: false,
            },
            millwright: None,
        }
    }

    fn pins() -> PinState {
        let pins: BTreeMap<String, String> =
            [(label(&Mark::Act(Act::Approve)), READY_ID.to_string())]
                .into_iter()
                .collect();
        PinState::of(&Ok(Record::Kept(pins)))
    }

    fn judged(n: u64, cut: &[u64], after: Got<Whole<MarkHeld>>) -> (Judged, Vec<String>) {
        judged_used(n, cut, after, Some(&BTreeMap::new()))
    }

    fn judged_used(
        n: u64,
        cut: &[u64],
        after: Got<Whole<MarkHeld>>,
        consumed: Option<&BTreeMap<u64, i64>>,
    ) -> (Judged, Vec<String>) {
        let w = world(n);
        let open = work(&w);
        let mut stub = Stub {
            world: w,
            marks: vec![after],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            &open,
            &cut.iter().copied().collect(),
            &Default::default(),
            &Default::default(),
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            consumed,
            None,
        );
        (j, stub.calls)
    }

    /// An issue outside the open work is asked for its own history, once, and
    /// judged on it beside the others.
    #[test]
    fn an_epic_outside_the_open_work_is_judged_on_its_own_read() {
        let mut stub = Stub {
            world: world(9),
            marks: vec![held(READY_ID)],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            &work(&world(2)),
            &Default::default(),
            &[9].into(),
            &Default::default(),
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&BTreeMap::new()),
            None,
        );
        assert_eq!(stub.calls, ["history 9", "marks"]);
        for n in [1, 9] {
            let credit = j.credits.standing_past_bot(n, GrantLabel::Ready);
            assert!(matches!(credit, Credit::Credited(_)), "#{n}: {credit:?}");
        }
    }

    /// A whole history the page read of the port already judges without a
    /// second read of the history: the answers are consulted before the
    /// own reads, and an answer spends no slot of the cap. The credit
    /// stands on it, as on an own read. An issue the map does not hold is
    /// read as before, and its failure said as before. The marks still ask
    /// their second answer.
    #[test]
    fn a_history_the_page_already_read_judges_without_a_second_read() {
        struct Counting {
            calls: Vec<String>,
        }
        impl Reads for Counting {
            fn history(&mut self, n: NonZeroU64) -> Got<Took<TicketEvent>> {
                self.calls.push(format!("history {n}"));
                Err(Outcome::Unread(Unread::Cut))
            }
            fn marks(&mut self) -> Got<Whole<MarkHeld>> {
                self.calls.push("marks".to_string());
                held(READY_ID)
            }
        }
        // #7 and #8 are the issues the page cut short; the rest are whole.
        let w = world(8);
        let open = work(&w);
        let cut: BTreeSet<u64> = [7u64, 8].into_iter().collect();
        let mut took = Took::default();
        took.items = vec![ready_by_ann()];
        let answers: BTreeMap<u64, Got<Took<TicketEvent>>> =
            [(7u64, Ok(took))].into_iter().collect();
        let mut reads = Counting { calls: Vec::new() };
        let j = judge(
            &mut reads,
            &open,
            &cut,
            &Default::default(),
            &answers,
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&BTreeMap::new()),
            None,
        );
        assert!(
            !j.lines.iter().any(|l| l.contains("#7 waits")),
            "the answer judges without a line: {:?}",
            j.lines
        );
        assert!(
            j.lines.iter().any(|l| l.contains("#8 waits")),
            "the unread issue says it waits: {:?}",
            j.lines
        );
        // One own read, for #8 alone, and the marks read after it: the
        // answer spent no slot of the cap.
        assert_eq!(reads.calls, ["history 8".to_string(), "marks".to_string()]);
        // And the answer carries the credit itself, not just the silence:
        // ann's application through the answer's history credits #7, as it
        // would from an own read, while #8 waits unread.
        assert_eq!(
            why(j.credits.standing(7, GrantLabel::Ready)),
            None,
            "#7 stands"
        );
        assert_eq!(
            why(j.credits.start_credit(7)),
            None,
            "the answer's application credits a start"
        );
        assert_eq!(
            why(j.credits.standing(8, GrantLabel::Ready)),
            Some(Why::HistoryCut),
            "#8 waits unread"
        );
    }

    /// An issue the board cut and the poll read again from its labels is
    /// credited on its own history where that reads whole: ann's ready
    /// starts it, and the line the poll says of the board's cut leaves room
    /// for that (tehas-app/tehas-factory#5657).
    #[test]
    fn an_issue_the_board_cut_is_credited_on_its_own_whole_history() {
        use tehas_ports::{Actor, Caller, Scope, Site};
        let w = world(1);
        let key = TicketKey::Number(NonZeroU64::new(1).unwrap());
        let mut cut = OpenWork::default();
        cut.items = Whole::new(vec![(key, Err(Outcome::Unread(Unread::Cut)))]);
        let mut board = tehas_ports::fake::FakeSite::new(&w)
            .board(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let mut said = Vec::new();
        let open = crate::read::build::from_labels(board.as_mut(), cut, None, &mut said);
        let mut stub = Stub {
            world: w,
            marks: vec![held(READY_ID)],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            &open,
            &BTreeSet::new(),
            &Default::default(),
            &Default::default(),
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&BTreeMap::new()),
            None,
        );
        assert_eq!(stub.calls, ["history 1", "marks"]);
        assert_eq!(why(j.credits.start_credit(1)), None, "it can start");
        assert!(j.lines.is_empty(), "nothing waits: {:?}", j.lines);
        assert!(
            said.len() == 1 && said[0].ends_with("unless its own history reads whole"),
            "{said:?}"
        );
    }

    /// An issue the board cut, whose second read does not give its open
    /// pull requests whole, is credited nothing: its own history, whole
    /// here, is not even asked. More of them than the window holds, or a
    /// read that fails: either way one of them may close the issue.
    #[test]
    fn an_issue_whose_open_pull_requests_are_not_read_whole_is_never_credited() {
        use tehas_ports::fake::{BoardOp, FakeSite, Fault, Faulty, Op};
        use tehas_ports::{Actor, Caller, ChangeStates, Scope, Site, Window};
        let one = Window::Last(std::num::NonZeroU32::MIN);
        let past = |n: u64| {
            (0..n).fold(world(1), |w, i| {
                w.change(90 + i, &format!("other-{i}"), |c| c.closes(1))
            })
        };
        for (w, fault) in [
            (past(2), None),
            (past(1), Some(Fault::Cut)),
            (past(1), Some(Fault::Unreachable)),
        ] {
            let key = TicketKey::Number(NonZeroU64::new(1).unwrap());
            let mut cut = OpenWork::default();
            cut.items = Whole::new(vec![(key, Err(Outcome::Unread(Unread::Cut)))]);
            let mut site = Faulty::new(FakeSite::new(&w));
            if let Some(fault) = fault {
                site = site.on(Op::Board(BoardOp::WorkItem), fault);
            }
            let mut board = site
                .board(&Actor::Ours(Scope::Full), Caller::new("test"))
                .unwrap();
            let open = crate::read::build::from_labels(
                board.as_mut(),
                cut,
                Some((ChangeStates::Open, one)),
                &mut Vec::new(),
            );
            assert!(open.items.items()[0].1.is_err(), "{fault:?}: it is unread");
            let mut stub = Stub {
                world: w,
                marks: vec![held(READY_ID)],
                calls: Vec::new(),
            };
            let j = judge(
                &mut stub,
                &open,
                &BTreeSet::new(),
                &Default::default(),
                &Default::default(),
                &held(READY_ID),
                &pins(),
                &approvers(),
                &label,
                Some(&BTreeMap::new()),
                None,
            );
            assert!(stub.calls.is_empty(), "{fault:?}: {:?}", stub.calls);
            assert!(
                why(j.credits.start_credit(1)).is_some(),
                "{fault:?}: it is credited"
            );
        }
    }

    /// The answers are judged by the same rules as an own read: who
    /// applied and what the newest event is decide the same way through
    /// the answers, so a sequence of two accounts is not judged more
    /// softly for having come from the page.
    #[test]
    fn an_answered_history_is_judged_by_the_same_rules_as_an_own_read() {
        let mallory = |what: Happened, at: i64, event: &str| {
            let mut m =
                PortAccount::new(Realm::CodeHost, Login::new("mallory"), AccountKind::Person);
            m.id = Some(AccountId::new("666"));
            let mut e = TicketEvent::new(what);
            e.by = Some(m);
            e.at = Some(At::new(at));
            e.event_id = Some(EventId::new(event));
            e.mark_id = Some(MarkId::new(READY_ID));
            e
        };
        // ann applied, mallory took it off: the newest event is a removal.
        let mut took = Took::default();
        took.items = vec![
            ready_by_ann(),
            mallory(Happened::Unmarked(Mark::Act(Act::Approve)), 2_000, "LE_two"),
        ];
        let (j, calls) = judged_answered(1, &[1], took, held(READY_ID));
        assert_eq!(
            why(j.credits.standing(1, GrantLabel::Ready)),
            Some(Why::TakenOff)
        );
        assert_eq!(
            calls,
            ["marks"],
            "the answered history pays a marks read only"
        );
        // And one account the rules do not allow applied the label: the
        // answers path refuses it as an own read would.
        let mut took = Took::default();
        took.items = vec![mallory(
            Happened::Marked(Mark::Act(Act::Approve)),
            2_000,
            "LE_two",
        )];
        let (j, _) = judged_answered(1, &[1], took, held(READY_ID));
        assert_eq!(
            why(j.credits.standing(1, GrantLabel::Ready)),
            Some(Why::NotAllowed)
        );
    }

    /// Judge issue 1 with the whole history `took` answered by the page,
    /// the marks queue answering `after` once.
    fn judged_answered(
        n: u64,
        cut: &[u64],
        took: Took<TicketEvent>,
        after: Got<Whole<MarkHeld>>,
    ) -> (Judged, Vec<String>) {
        let w = world(n);
        let open = work(&w);
        let answers: BTreeMap<u64, Got<Took<TicketEvent>>> =
            [(1u64, Ok(took))].into_iter().collect();
        let mut stub = Stub {
            world: w,
            marks: vec![after],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            &open,
            &cut.iter().copied().collect(),
            &Default::default(),
            &answers,
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&BTreeMap::new()),
            None,
        );
        (j, stub.calls)
    }

    fn why(c: Credit) -> Option<Why> {
        match c {
            Credit::Credited(_) => None,
            Credit::Not(w) => Some(w),
        }
    }

    /// The store's mark of a start spends what it used up, issue by issue,
    /// and a mark that could not be read credits nothing.
    #[test]
    fn the_stores_consumed_mark_spends_the_application_it_used() {
        let used: BTreeMap<u64, i64> = [(1, 1_000), (2, 999)].into_iter().collect();
        let (j, _) = judged_used(3, &[], held(READY_ID), Some(&used));
        assert_eq!(why(j.credits.start_credit(1)), Some(Why::Spent));
        assert_eq!(why(j.credits.start_credit(2)), None);
        assert_eq!(why(j.credits.start_credit(3)), None);
        assert_eq!(j.credits.used_through(3), Some(1_000));
        let (j, _) = judged_used(1, &[], held(READY_ID), None);
        assert_eq!(why(j.credits.start_credit(1)), Some(Why::ConsumedUnread));
    }

    #[test]
    fn the_board_history_credits_a_whole_read() {
        let (j, calls) = judged(1, &[], held(READY_ID));
        assert_eq!(why(j.credits.standing(1, GrantLabel::Ready)), None);
        assert!(calls.is_empty());
        assert!(j.lines.is_empty());
    }

    /// Judge `w`'s issue 1 idle, the marks and the pins standing on
    /// `READY_ID`: what the board's own ids make of the ready label.
    fn idle_standing(w: World) -> (Option<Why>, Vec<String>) {
        let open = work(&w);
        let mut stub = Stub {
            world: w,
            marks: vec![held(READY_ID)],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            &open,
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&Default::default()),
            None,
        );
        (why(j.credits.standing(1, GrantLabel::Ready)), stub.calls)
    }

    /// The board's own ids refuse too: a ready label the board saw under
    /// another id than the pin was recreated between the board read and
    /// the pins, and the idle judge credits nothing (#4020). The poll
    /// stays idle: the ids come with the queue's board answer, no further
    /// call.
    #[test]
    fn the_idle_judge_refuses_where_the_board_saw_another_id() {
        let w = world(1);
        w.board_id(&Mark::Act(Act::Approve), "LA_board");
        let (why, calls) = idle_standing(w);
        assert_eq!(why, Some(Why::PinChangedAtBoard));
        assert!(calls.is_empty(), "the board's ids ask for no read");
    }

    #[test]
    fn the_idle_judge_credits_where_the_board_saw_the_pinned_id() {
        let w = world(1);
        w.board_id(&Mark::Act(Act::Approve), READY_ID);
        let (why, calls) = idle_standing(w);
        assert_eq!(why, None);
        assert!(calls.is_empty());
    }

    fn judge_open(w: World, open: &OpenWork) -> (Judged, Vec<String>) {
        let mut stub = Stub {
            world: w,
            marks: vec![held(READY_ID)],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            open,
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&Default::default()),
            None,
        );
        (j, stub.calls)
    }

    /// The board's answer carries the marks list with no entries: an
    /// answer that dropped the entries looks the same to the judge, so
    /// the credit does not stand on the pins and the marks reads alone
    /// (#4112).
    #[test]
    fn the_judge_refuses_a_board_answer_that_carries_no_entries() {
        let w = world(1);
        let mut open = work(&w);
        let mut items = open.items.into_items();
        for (_, item) in items.iter_mut() {
            if let Ok(wi) = item {
                wi.ticket.digest.marks_held.clear();
            }
        }
        open.items = Whole::new(items);
        let (j, calls) = judge_open(w, &open);
        assert_eq!(
            why(j.credits.standing(1, GrantLabel::Ready)),
            Some(Why::BoardMarksEmpty)
        );
        assert!(calls.is_empty());
    }

    /// The empty list beside it: the board saw no marks on an issue the
    /// reads also show without marks. The two answers agree, the empty
    /// list enforces nothing, and the issue judges as uncarried rather
    /// than malformed (#4112).
    #[test]
    fn the_judge_takes_a_board_answer_with_no_entries_on_an_issue_without_marks() {
        let w = World::new().ticket(1, |t| t.title("t").seeded(ready_by_ann()));
        let open = work(&w);
        let (j, calls) = judge_open(w, &open);
        assert_eq!(
            why(j.credits.standing(1, GrantLabel::Ready)),
            Some(Why::NotCarried)
        );
        assert!(calls.is_empty());
    }

    /// A mark the board answers with no id: the fake's board read refuses
    /// the ticket for its own key, as the site's board read does. The read
    /// fails per item, not whole: the page stands (#4050).
    #[test]
    fn try_open_work_refuses_a_cleared_board_id_for_its_item_alone() {
        use tehas_ports::{Outcome, Unread};
        let w = world(1);
        w.unseed_board_id(&Mark::Act(Act::Approve));
        let got = crate::read::board::fake::try_open_work(&w)
            .expect("the page stands, the refusal is the item's own");
        let (_, item) = got
            .items
            .items()
            .iter()
            .find(|(k, _)| *k == w.key(1))
            .expect("the page names the ticket");
        assert_eq!(
            item.as_ref().err(),
            Some(&Outcome::Unread(Unread::Malformed)),
            "the board read refuses the item for its own key, not the page"
        );
    }

    /// The same shape on the credit path: the board's answer carries a
    /// refused item beside creditable ones, refused for its own key. The
    /// judge skips that item, so no credit stands for it, and the
    /// creditable ones are judged as if it were not there (#4050).
    #[test]
    fn the_judge_credits_nothing_for_an_item_the_queue_refused() {
        let w = world(2);
        let mut open = work(&w);
        let refused = TicketKey::Number(3.try_into().unwrap());
        let mut items = open.items.into_items();
        items.push((refused, Err(Outcome::Unread(Unread::Malformed))));
        open.items = Whole::new(items);
        let mut stub = Stub {
            world: w,
            marks: vec![held(READY_ID)],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            &open,
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&Default::default()),
            None,
        );
        for n in 1..=2 {
            assert_eq!(
                why(j.credits.standing(n, GrantLabel::Ready)),
                None,
                "the refused item does not stop the creditable ones: #{n}"
            );
        }
        assert_eq!(
            why(j.credits.standing(3, GrantLabel::Ready)),
            Some(Why::NotJudged),
            "an item the queue refused is not judged, so it credits nothing"
        );
        assert!(stub.calls.is_empty(), "a refused item asks for no read");
    }

    /// An idle judge makes no read of its own: with no history read between
    /// them, a second marks answer could only repeat the queue's, so the
    /// poll does not ask twice (#3821). The verdict stands on the queue's
    /// read: the marks the stub would have given second are never taken.
    #[test]
    fn an_idle_judge_reads_the_marks_no_second_time() {
        let (j, calls) = judged(2, &[], held("LA_made_again"));
        assert_eq!(calls, Vec::<String>::new());
        for n in 1..=2 {
            assert_eq!(why(j.credits.standing(n, GrantLabel::Ready)), None, "#{n}");
        }
    }

    /// The two reads differ only where the judge reads history of its own:
    /// beside a cut issue, a second answer that moved the pin grants
    /// nothing, and one that could not be read says so.
    #[test]
    fn marks_that_differ_between_the_two_reads_grant_nothing() {
        let (j, _) = judged(1, &[1], held("LA_made_again"));
        assert_eq!(
            why(j.credits.standing(1, GrantLabel::Ready)),
            Some(Why::PinChangedBetweenReads)
        );
        let (j, _) = judged(1, &[1], Err(Outcome::Unread(Unread::Cut)));
        assert_eq!(
            why(j.credits.standing(1, GrantLabel::Ready)),
            Some(Why::MarksUnread)
        );
    }

    /// A pin that moved between the reads is refused through the answers
    /// path too: a poll whose cut issues were all answered by the page
    /// still reads the marks a second time, so the two reads can differ.
    /// The answered history is the page's read further in the past than
    /// an own one, which makes the second answer all the more needed.
    #[test]
    fn the_answered_history_refuses_a_pin_moved_between_the_reads() {
        let w = world(1);
        let open = work(&w);
        let mut took = Took::default();
        took.items = vec![ready_by_ann()];
        let answers: BTreeMap<u64, Got<Took<TicketEvent>>> =
            [(1u64, Ok(took))].into_iter().collect();
        let mut stub = Stub {
            world: w,
            marks: vec![held("LA_made_again")],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            &open,
            &[1].into_iter().collect(),
            &Default::default(),
            &answers,
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&BTreeMap::new()),
            None,
        );
        assert_eq!(
            why(j.credits.standing(1, GrantLabel::Ready)),
            Some(Why::PinChangedBetweenReads)
        );
        assert_eq!(
            stub.calls,
            ["marks"],
            "the answered history pays a marks read, not a history read"
        );
    }

    #[test]
    fn the_second_marks_read_comes_after_the_history_reads() {
        let (j, calls) = judged(3, &[1, 3], held(READY_ID));
        assert_eq!(calls, ["history 1", "history 3", "marks"]);
        for n in 1..=3 {
            assert_eq!(why(j.credits.standing(n, GrantLabel::Ready)), None, "#{n}");
        }
    }

    /// An issue whose board history was cut is read again on its own with
    /// its retitles beside the marks, so the read takes the timeline and the
    /// ids of its label events stand.
    #[test]
    fn two_retitles_do_not_lose_the_ids() {
        let retitled = |from: &str, to: &str, at: i64| {
            let mut e = TicketEvent::new(Happened::Retitled {
                from: from.to_string(),
                to: to.to_string(),
            });
            e.by = ready_by_ann().by;
            e.at = Some(At::new(at));
            e
        };
        let w = World::new().ticket(1, |t| {
            t.title("t")
                .mark(Mark::Act(Act::Approve))
                .seeded(retitled("a", "b", 900))
                .seeded(retitled("b", "c", 950))
                .seeded(ready_by_ann())
        });
        w.board_id(&Mark::Act(Act::Approve), READY_ID);
        let open = work(&w);
        let mut stub = Stub {
            world: w,
            marks: vec![held(READY_ID)],
            calls: Vec::new(),
        };
        let j = judge(
            &mut stub,
            &open,
            &[1].into_iter().collect(),
            &Default::default(),
            &Default::default(),
            &held(READY_ID),
            &pins(),
            &approvers(),
            &label,
            Some(&BTreeMap::new()),
            None,
        );
        assert_eq!(stub.calls, ["history 1", "marks"]);
        match j.credits.standing(1, GrantLabel::Ready) {
            Credit::Credited(c) => assert_eq!(c.event_id(), "LE_one"),
            Credit::Not(w) => panic!("{w:?}"),
        }
    }

    /// Epics outside the open work take what the cap leaves, each in its turn,
    /// and the line of one past it says so.
    #[test]
    fn past_the_cap_an_epic_outside_the_open_work_waits_with_its_own_line() {
        let epics: BTreeSet<u64> = (1..=OWN_READS_MAX as u64 + 1).collect();
        let w = world(epics.len() as u64);
        let mut stub = Stub {
            world: w,
            marks: vec![held(READY_ID)],
            calls: Vec::new(),
        };
        let open = work(&World::new());
        let pins = [(label(&Mark::Act(Act::Approve)), READY_ID.to_string())];
        let pins = PinState::of(&Ok(Record::Kept(pins.into_iter().collect())));
        let j = judge(
            &mut stub,
            &open,
            &BTreeSet::new(),
            &epics,
            &BTreeMap::new(),
            &held(READY_ID),
            &pins,
            &approvers(),
            &label,
            Some(&BTreeMap::new()),
            None,
        );
        assert_eq!(stub.calls.len(), OWN_READS_MAX + 1);
        let read = |n: &u64| stub.calls.contains(&format!("history {n}"));
        let left: Vec<&u64> = epics.iter().filter(|n| !read(n)).collect();
        assert_eq!(
            j.lines,
            [format!(
                "tehas: what rests on epic #{} waits: it is outside the open work, and this poll read {OWN_READS_MAX} issues' histories already",
                left[0]
            )]
        );
        let why = why(j.credits.standing_past_bot(*left[0], GrantLabel::Ready));
        assert_eq!(why, Some(Why::HistoryUnread));
    }

    /// Past the cap the time of the poll says which epics are read, so each
    /// gets its turn; within it they keep their order.
    #[test]
    fn past_the_cap_each_epic_gets_its_turn() {
        let of = |n: usize| -> BTreeSet<u64> { (1..=n as u64).collect() };
        let read = |all: &BTreeSet<u64>, now| -> Vec<u64> {
            let order = in_turn(all, now).into_iter().map(NonZeroU64::get);
            order.take(OWN_READS_MAX).collect()
        };
        let all = of(OWN_READS_MAX + 5);
        let seen: BTreeSet<u64> = (0..60).flat_map(|now| read(&all, now)).collect();
        assert_eq!(seen, all);
        let few = of(OWN_READS_MAX);
        assert!((0..60).all(|now| read(&few, now).iter().eq(&few)));
    }

    #[test]
    fn past_the_cap_an_issue_waits_with_one_line() {
        let n = OWN_READS_MAX as u64 + 1;
        let cut: Vec<u64> = (1..=n).collect();
        let (j, calls) = judged(n, &cut, held(READY_ID));
        assert_eq!(calls.len(), OWN_READS_MAX + 1);
        assert_eq!(calls.last().map(String::as_str), Some("marks"));
        assert_eq!(
            j.lines,
            [format!(
                "tehas: #{n} waits: its label history was cut, and this poll read {OWN_READS_MAX} issues' histories already"
            )]
        );
        assert_eq!(
            why(j.credits.standing(n, GrantLabel::Ready)),
            Some(Why::HistoryUnread)
        );
        assert_eq!(why(j.credits.standing(n - 1, GrantLabel::Ready)), None);
    }

    /// Past the cap of comment reads, each issue left unread is said in
    /// one line and carried as capped: it is not approved by comment this
    /// poll, and it waits with its label on.
    #[test]
    fn past_the_comment_cap_an_issue_is_said_in_one_line_and_waits() {
        use tehas_ports::{Actor, Caller, Scope, Site};
        let n = OWN_COMMENTS_MAX as u64 + 1;
        let w = world(n);
        let open = work(&w);
        let site = tehas_ports::fake::FakeSite::new(&w);
        let mut bp = site
            .blueprints(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let (map, lines) = approves(&mut *bp, &open, &label, &|_| Some("s".to_string()), None);
        assert_eq!(map.len(), OWN_COMMENTS_MAX + 1);
        assert!(map[&n].capped);
        assert!(map.values().filter(|a| a.capped).count() == 1);
        assert_eq!(
            lines,
            [format!(
                "tehas: #{n} is not approved by comment this poll: this poll read the comments of {OWN_COMMENTS_MAX} issues already"
            )]
        );
    }

    /// What one poll at `now` reads for a hold on issues 1 to `n` of `w`,
    /// all asked for in their order: which are known to be free, its lines,
    /// and how often it asked what an account may do.
    fn hold_poll(w: &World, n: u64, now: i64, down: bool) -> (Vec<u64>, Vec<String>, u32) {
        use tehas_ports::fake::{Fault, Faulty, IdentityOp, Op, TicketsOp};
        use tehas_ports::{Actor, Caller, Scope, Site};
        let mut site = Faulty::new(tehas_ports::fake::FakeSite::new(w));
        if down {
            site = site.on(Op::Identity(IdentityOp::Standing), Fault::Unreachable);
        }
        let by = Actor::Ours(Scope::Full);
        let mut bp = site.blueprints(&by, Caller::new("test")).unwrap();
        let mut tickets = site.tickets(&by, Caller::new("test")).unwrap();
        let mut credits = judged(n, &[], held(READY_ID)).0.credits;
        let asks: Vec<HoldAsk> = (1..=n).map(|i| HoldAsk::own(i, 0)).collect();
        let order: Vec<u64> = (1..=n).collect();
        let ports = HoldPorts {
            blueprints: Some(&mut *bp),
            tickets: &mut *tickets,
            mark_name: &label,
            identity: || site.identity(&by, Caller::new("test")),
        };
        let lines = Holds::new(now).read(&asks, &order, ports, &mut credits);
        assert!(!asks.iter().any(|a| credits.holds_open(a.issue, a.since)));
        let free = asks
            .iter()
            .filter(|a| credits.unheld(a.issue, a.since).is_ok());
        let free: Vec<u64> = free.map(|a| a.issue).collect();
        assert_eq!(free.len() + lines.len(), asks.len(), "{lines:?}");
        assert_eq!(site.calls(Op::Tickets(TicketsOp::Notes)), 0);
        (free, lines, site.calls(Op::Identity(IdentityOp::Standing)))
    }

    /// Issues 1 to `n`, each with a hold comment by an account of its own
    /// that may read and no more.
    fn by_strangers(n: u64) -> World {
        (1..=n).fold(world(n), |w, i| {
            let login = format!("reader-{i}");
            let w = w.with_account(&login, AccountKind::Person, tehas_ports::Standing::Read);
            let by = w.account(&login, Realm::CodeHost);
            let text = format!("<!-- {} by=x -->", tehas_core::issue_hold::HOLD);
            w.blueprint(i, |b| b.comment_as(by, &text))
        })
    }

    /// Past the bound an issue waits, said in one line that names the way
    /// past it, and the first half is always looked at in its order. The
    /// time of the poll says which come first of the rest, so each gets its
    /// turn.
    #[test]
    fn past_the_bound_an_issue_waits_and_each_gets_its_turn() {
        let n = HOLD_READS_MAX as u64 + 5;
        let w = world(n);
        let mut seen = BTreeSet::new();
        for now in 0..60 {
            let (free, lines, _) = hold_poll(&w, n, now, false);
            assert!(free.len() <= HOLD_READS_MAX, "{free:?}");
            let half: Vec<u64> = (1..=HOLD_READS_MAX as u64 / 2).collect();
            assert_eq!(free[..half.len()], half);
            for line in &lines {
                assert!(line.starts_with("tehas: #"), "{line}");
                assert!(line.contains(" waits: this poll read"), "{line}");
                assert!(line.ends_with("TEHAS_ALLOWED_LABELERS gets past it"));
            }
            seen.extend(free);
        }
        assert_eq!(seen.len(), n as usize);
    }

    /// Eleven issues held by eleven accounts that may not hold: a poll asks
    /// about ten at most, and none of the eleven waits for good.
    #[test]
    fn eleven_accounts_on_eleven_issues_are_asked_over_the_polls() {
        let w = by_strangers(11);
        let mut seen = BTreeSet::new();
        for now in 0..60 {
            let (free, lines, asked) = hold_poll(&w, 11, now, false);
            assert!(asked as usize <= STANDINGS_MAX, "{asked}");
            assert!(!lines.is_empty());
            seen.extend(free);
        }
        assert_eq!(seen.len(), 11);
        assert_eq!(hold_poll(&w, 2, 0, false).2, 2);
    }

    /// One account on every issue is asked about once, and a site that
    /// answers nobody is asked once and leaves every issue waiting.
    #[test]
    fn an_account_is_asked_about_once_a_poll() {
        let w = world(5).with_account("eve", AccountKind::Person, tehas_ports::Standing::Read);
        let eve = w.account("eve", Realm::CodeHost);
        let text = format!("<!-- {} by=x -->", tehas_core::issue_hold::HOLD);
        let w = (1..=5).fold(w, |w, i| {
            w.blueprint(i, |b| b.comment_as(eve.clone(), &text))
        });
        let (free, _, asked) = hold_poll(&w, 5, 0, false);
        assert_eq!((free.len(), asked), (5, 1));
        let (free, lines, asked) = hold_poll(&by_strangers(5), 5, 0, true);
        assert_eq!((free.len(), lines.len(), asked), (0, 5, 1));
    }

    /// The labels of a closed epic are read once for all its parts, and what
    /// was read stays known when the bound is spent after it.
    #[test]
    fn the_labels_of_a_closed_epic_are_read_once_for_all_its_parts() {
        use tehas_ports::fake::{Faulty, Op, TicketsOp};
        use tehas_ports::{Actor, Caller, Scope, Site};
        const EPIC: u64 = 100;
        let holds = 12;
        for parts in [8, 9, 12] {
            let open = work(&world(holds));
            let w = world(holds).ticket(EPIC, |t| {
                t.title("t")
                    .mark(Mark::Act(Act::Approve))
                    .seeded(ready_by_ann())
            });
            let mut stub = Stub {
                world: w.clone(),
                marks: vec![held(READY_ID)],
                calls: Vec::new(),
            };
            let judged = judge(
                &mut stub,
                &open,
                &Default::default(),
                &[EPIC].into(),
                &Default::default(),
                &held(READY_ID),
                &pins(),
                &approvers(),
                &label,
                Some(&Default::default()),
                None,
            );
            let mut credits = judged.credits;
            assert!(credits.labels_open(EPIC));
            let own = (1..=holds).map(|i| HoldAsk::own(i, 0));
            let of_epic = (1..=parts).map(|i| HoldAsk {
                issue: EPIC,
                since: 0,
                part: Some(i),
                labels: true,
            });
            let asks: Vec<HoldAsk> = own.chain(of_epic).collect();
            let site = Faulty::new(tehas_ports::fake::FakeSite::new(&w));
            let by = Actor::Ours(Scope::Full);
            let mut bp = site.blueprints(&by, Caller::new("test")).unwrap();
            let mut tickets = site.tickets(&by, Caller::new("test")).unwrap();
            let ports = HoldPorts {
                blueprints: Some(&mut *bp),
                tickets: &mut *tickets,
                mark_name: &label,
                identity: || site.identity(&by, Caller::new("test")),
            };
            let lines = Holds::new(0).read(&asks, &[], ports, &mut credits);
            assert_eq!(credits.outlasts(EPIC, 0), Ok(()), "{parts}: {lines:?}");
            assert_eq!(lines, Vec::<String>::new(), "{parts}");
            assert_eq!(site.calls(Op::Tickets(TicketsOp::Ticket)), 1, "{parts}");
        }
    }

    /// The approvers `approvers` reads from `settings` and the text of
    /// `state/account-ids`.
    fn approvers_of(name: &str, settings: &Settings, ids: &str) -> Approvers {
        let d = tehas_core::testdir::TestDir::new(name);
        let file = d.path().join(tehas_core::accounts::FILE);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, ids).unwrap();
        super::approvers(d.path(), settings)
    }

    fn millwright(a: &Approvers) -> Option<(&str, Option<&str>)> {
        a.millwright
            .as_ref()
            .map(|m| (m.login.as_str(), m.id.as_deref()))
    }

    #[test]
    fn approvers_are_the_recorded_ids_of_the_allowed_logins() {
        let settings = Settings::parse(&serde_json::json!({
            "TEHAS_REPO": "acme/widget",
            "TEHAS_BOT_LOGIN": "tehas-bot[bot]",
            "TEHAS_ALLOWED_LABELERS": "alice bob",
            "TEHAS_MILLWRIGHT_LOGIN": "mill[bot]",
        }));
        let a = approvers_of(
            "credit-approvers",
            &settings,
            "code-host alice 101\ncode-host mill[bot] 303\ncode-host tehas-bot[bot] 9\n",
        );
        // bob has no recorded id: not allowed.
        assert_eq!(a.allowed, ["101".to_string()].into());
        assert_eq!(a.bot.id.as_deref(), Some("9"));
        assert_eq!(millwright(&a), Some(("mill", Some("303"))));
        let a = approvers_of("credit-approvers-bad", &settings, "not a line\n");
        assert!(a.allowed.is_empty());
    }

    /// On a default host the load gives the app's login to the bot and the
    /// millwright alike, and `tehas ids record` keys it `<slug>[bot]`.
    #[test]
    fn the_millwright_that_is_the_bot_has_the_bots_id() {
        let a = approvers_of(
            "credit-approvers-default",
            &Settings::parse(&serde_json::json!({
                "TEHAS_BOT_LOGIN": "factory-bot[bot]",
                "TEHAS_MILLWRIGHT_LOGIN": "factory-bot[bot]",
                "TEHAS_ALLOWED_LABELERS": "alice",
            })),
            "code-host alice 101\ncode-host factory-bot[bot] 9\n",
        );
        assert_eq!(a.bot.id.as_deref(), Some("9"));
        assert_eq!(millwright(&a), Some(("factory-bot", Some("9"))));
    }

    /// TEHAS_MILLWRIGHT_APP names a second app: the load gives it to
    /// TEHAS_MILLWRIGHT_LOGIN, and its id is recorded under that login.
    #[test]
    fn a_second_app_millwright_has_its_recorded_id() {
        let a = approvers_of(
            "credit-approvers-app",
            &Settings::parse(&serde_json::json!({
                "TEHAS_BOT_LOGIN": "factory-bot[bot]",
                "TEHAS_MILLWRIGHT_APP": "mill[bot]",
                "TEHAS_MILLWRIGHT_LOGIN": "mill[bot]",
                "TEHAS_ALLOWED_LABELERS": "alice",
            })),
            "code-host alice 101\ncode-host factory-bot[bot] 9\ncode-host mill[bot] 303\n",
        );
        assert_eq!(millwright(&a), Some(("mill", Some("303"))));
    }

    /// A person whose login is the app's slug is recorded bare beside the
    /// app: the millwright keeps the app's id, not the person's.
    #[test]
    fn a_person_named_as_the_millwright_app_lends_it_no_id() {
        let a = approvers_of(
            "credit-approvers-person",
            &Settings::parse(&serde_json::json!({
                "TEHAS_BOT_LOGIN": "factory-bot[bot]",
                "TEHAS_MILLWRIGHT_APP": "mill[bot]",
                "TEHAS_MILLWRIGHT_LOGIN": "mill[bot]",
                "TEHAS_ALLOWED_LABELERS": "alice mill",
            })),
            "code-host alice 101\ncode-host mill 4040\ncode-host mill[bot] 303\ncode-host factory-bot[bot] 9\n",
        );
        assert_eq!(millwright(&a), Some(("mill", Some("303"))));
        assert_eq!(a.allowed, ["101".to_string(), "4040".to_string()].into());
    }
}
