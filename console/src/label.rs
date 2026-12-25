//! Who applied a label. Authorisation is the account behind the label event,
//! not that the label is present (AGENTS.md rule 5), so every command that lets
//! a label decide something reads the same events the same way: the issue's
//! label events on the timeline, whose events carry their ids, judged against
//! the pinned labels by the dispatcher's own rule (`tehas_core::credit`). A
//! read of the label events that names no ids grants nothing.
//!
//!   console label allowed <issue> <label>
//!     asks the site for the issue's events and the repository's marks in
//!     TEHAS_REPO, both over the tickets port: 0 when <label> is pinned and
//!     the account whose pinned application of it stands is one of
//!     TEHAS_ALLOWED_LABELERS, 1 when another account applied it, the label
//!     was taken off since, or no event applies it, 2 when the events, the
//!     repository's marks, the pins or the recorded accounts could not be
//!     read. A label outside the pinned granting labels is one no pinned
//!     event can apply, so it is 1.
//!
//! Which issue to ask about, and what to do when its events cannot be read, is
//! the caller's. 64 is bad words.

use std::env;
use std::num::NonZeroU64;
use std::path::Path;
use tehas_core::accounts;
use tehas_core::credit::{
    self, Account, Approvers, Consumed, Credit, CreditRead, Ended, GrantLabel, IssueRead, PinState,
    Why,
};
use tehas_core::hold_reads::{HoldAsk, HoldPorts, Holds};
use tehas_core::label_pins;
use tehas_core::settings::{repo, repo_shaped};
use tehas_ports::{
    Act, Actor, Caller, Choice, HappenedKind, Mark, Outcome, Scope, TicketEvent, TicketKey,
    Tickets, Window, ALL_MAX,
};

const USAGE: &str = "usage: console label allowed <issue> <label>";

/// The name of a mark on the site, which is how the judge matches an event to
/// the label it asks of.
fn mark_name(mark: &Mark) -> String {
    let granting = match mark {
        Mark::Act(Act::Approve) => Some(GrantLabel::Ready),
        Mark::Act(Act::Plan) => Some(GrantLabel::Plan),
        Mark::Act(Act::Refine) => Some(GrantLabel::Refine),
        Mark::Act(Act::Finish) => Some(GrantLabel::Finish),
        Mark::Act(Act::Block) => Some(GrantLabel::Blocked),
        Mark::Choice(Choice::Lean) => Some(GrantLabel::Lean),
        Mark::Choice(Choice::Classic) => Some(GrantLabel::Classic),
        _ => None,
    };
    match granting {
        Some(l) => l.name().to_string(),
        None => match mark {
            Mark::Project(n) => n.as_str().to_string(),
            _ => String::new(),
        },
    }
}

/// Who may approve, as the dispatcher's own read builds it: the ids recorded
/// in `state/account-ids` for the logins of `list`, the bot's and the
/// millwright's. A file that cannot be read allows no one.
fn approvers(
    home: &Path,
    list: &str,
    bot: &str,
    millwright: &str,
) -> (Approvers, accounts::Accounts) {
    let listed = accounts::listed(list, "");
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
    };
    (
        Approvers {
            allowed: accts.listed_ids(),
            bot: account(bot, accounts::bot_key(bot)),
            millwright: (!millwright.is_empty())
                .then(|| account(millwright, accounts::bot_key(millwright))),
        },
        accts,
    )
}

/// The credits of issue `number`, which carries the marks of `carried`: its
/// label events and the repository's marks read once each and judged by the
/// dispatcher's own rule. Each event read goes to `each` first.
fn judged(
    tickets: &mut dyn Tickets,
    home: &Path,
    number: u64,
    carried: &[Mark],
    approvers: Approvers,
    each: impl Fn(&TicketEvent),
) -> credit::Credits {
    let marks = tickets.marks(ALL_MAX);
    // The three kinds: it is the timeline read whose events carry their ids,
    // the same one the poll judges a start on.
    let kinds = [
        HappenedKind::Marked,
        HappenedKind::Unmarked,
        HappenedKind::Retitled,
    ];
    let history = match NonZeroU64::new(number) {
        Some(n) => tickets.history(&TicketKey::Number(n), Window::Whole(ALL_MAX), Some(&kinds)),
        None => Err(Outcome::NotFound),
    };
    if let Ok(took) = &history {
        took.items.iter().for_each(each);
    }
    let read = IssueRead {
        number,
        carried: Some(carried),
        history: &history,
        consumed: Consumed::Never,
        approve: None,
        board: None,
    };
    credit::judge(CreditRead {
        pins: &PinState::of(&label_pins::load(home)),
        marks_before: &marks,
        marks_after: &marks,
        approvers: &approvers,
        mark_name: &mark_name,
        issues: &[read],
    })
}

/// Whether an approval of issue `number` was taken off it with none given
/// since (`Credits::approval_kept`), for the accounts the settings name. On a
/// host a program manages, a comment that holds the issue ends it too.
pub fn approval_kept(tickets: &mut dyn Tickets, home: &Path, number: u64) -> Result<(), Ended> {
    let var = |k: &str| env::var(k).unwrap_or_default();
    let (list, bot) = (var("TEHAS_ALLOWED_LABELERS"), var("TEHAS_BOT_LOGIN"));
    kept(
        tickets,
        home,
        number,
        &list,
        &bot,
        &var("TEHAS_MILLWRIGHT_LOGIN"),
        tehas_core::settings::managed(var),
    )
}

/// Whether the login of the factory's own app is known here. Without it its
/// removals cannot be told from a person's.
pub fn own_login_known() -> bool {
    env::var("TEHAS_BOT_LOGIN").is_ok_and(|v| !v.is_empty())
}

/// The same for the accounts given. Nothing is asked of the site where no
/// approval is pinned.
pub(crate) fn kept(
    tickets: &mut dyn Tickets,
    home: &Path,
    number: u64,
    list: &str,
    bot: &str,
    millwright: &str,
    managed: bool,
) -> Result<(), Ended> {
    let pins = label_pins::load(home);
    if pins.is_ok_and(|r| !r.pins().contains_key(GrantLabel::Ready.name())) {
        return Ok(());
    }
    let (approvers, _) = approvers(home, list, bot, millwright);
    let mut credits = judged(tickets, home, number, &[], approvers, |_| ());
    credits.approval_kept(number)?;
    if !managed {
        return Ok(());
    }
    let by = (Actor::Ours(Scope::Full), Caller::new("start"));
    let site = crate::wiring::hold_site();
    // Whatever stays unread is a doubt, as in the poll.
    let mut comments = match &site {
        Ok(site) => site.blueprints(&by.0, by.1).ok(),
        Err(_) => None,
    };
    let ports = HoldPorts {
        blueprints: match comments.as_mut() {
            Some(b) => Some(&mut **b),
            None => None,
        },
        tickets,
        mark_name: &mark_name,
        identity: || match &site {
            Ok(site) => site.identity(&by.0, by.1),
            Err(o) => Err(o.clone()),
        },
    };
    let _ = Holds::new(0).read(&[HoldAsk::own(number, 0)], &[], ports, &mut credits);
    credits.unheld(number, 0)
}

/// Whether an account of `list` put on `label` as it stands on `issue`, the
/// events read from the timeline so that ids stand: 0 when one did, 1 when
/// another account did, the label was taken off since, its pin is not on
/// record or no event applies it, 2 when the events, the repository's labels,
/// the pins or the recorded accounts could not be read. A label of None is
/// one no event can carry.
pub fn allowed(
    tickets: &mut dyn Tickets,
    home: &Path,
    issue: &str,
    label: Option<GrantLabel>,
    list: &str,
    bot: &str,
    millwright: &str,
) -> u8 {
    let Some(key) = issue
        .parse::<u64>()
        .ok()
        .and_then(NonZeroU64::new)
        .map(TicketKey::Number)
    else {
        return 2;
    };
    let Some(label) = label else {
        return 1;
    };
    let Some(carried) = (match crate::wiring::mark_of(label.name()) {
        Ok(carried) => carried,
        Err(why) => {
            eprintln!("console label: {why}");
            return 78;
        }
    }) else {
        return 1;
    };
    let number = match key {
        TicketKey::Number(n) => n.get(),
        _ => return 2,
    };
    let (approvers, accts) = approvers(home, list, bot, millwright);
    let credits = judged(tickets, home, number, &[carried], approvers, |e| {
        // The typed twin of the vouch the direct read of the timeline gave
        // each event: a listed login acting under another id is doubted, said
        // once, and counts for nobody.
        if let Some(a) = &e.by {
            accts.say_doubt(
                a.login.as_str(),
                a.id.as_ref().and_then(|i| i.as_str().parse().ok()),
            );
        }
    });
    match credits.standing(number, label) {
        Credit::Credited(_) => 0,
        Credit::Not(why) => match why {
            Why::NoPin
            | Why::PinsUnreadable
            | Why::MarksUnread
            | Why::PinChangedBetweenReads
            | Why::PinChangedAtBoard
            | Why::HistoryUnread
            | Why::HistoryCut
            | Why::Unordered
            | Why::NotJudged => 2,
            _ => 1,
        },
    }
}

/// The tickets handle of this host: the repository's, from the operator's
/// site. None with no repository; the error is a site that stands nowhere or
/// refuses, which is a setting's failure, not a missing repository.
fn handle() -> Result<Option<Box<dyn tehas_ports::TicketWrites>>, String> {
    if !repo().is_some_and(|r| repo_shaped(&r)) {
        return Ok(None);
    }
    crate::wiring::tickets("label").map(Some)
}

/// `console label allowed`, for a command of this program.
pub fn allowed_issue(issue: &str, label: Option<GrantLabel>) -> u8 {
    if issue.parse::<u64>().is_err() {
        return 2;
    }
    let mut tickets = match handle() {
        Ok(Some(tickets)) => tickets,
        Ok(None) => return 2,
        Err(why) => {
            eprintln!("console label: {why}");
            return 78;
        }
    };
    let var = |k: &str| env::var(k).unwrap_or_default();
    let home = var("TEHAS_HOME");
    allowed(
        &mut *tickets,
        Path::new(&home),
        issue,
        label,
        &var("TEHAS_ALLOWED_LABELERS"),
        &var("TEHAS_BOT_LOGIN"),
        &var("TEHAS_MILLWRIGHT_LOGIN"),
    )
}

pub fn main(given: &[String]) -> u8 {
    let words: Vec<&str> = given.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["allowed", issue, label] => allowed_issue(issue, GrantLabel::named(label)),
        _ => {
            eprintln!("{USAGE}");
            64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tehas_core::testdir::TestDir;
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
    use tehas_ports::{
        Account as PortAccount, AccountId, AccountKind, Actor, At, Caller, EventId, Happened,
        Login, MarkId, Realm, Scope, Site, TicketEvent,
    };

    /// The site's id of the ready mark, as the fake names it by default.
    const READY_ID: &str = "LA_act:approve";

    fn ready() -> Mark {
        Mark::Act(Act::Approve)
    }

    fn pins_line(id: &str) -> String {
        format!("{}\t{id}\n", GrantLabel::Ready.name())
    }

    /// A home with the ready label pinned to `id` and the ids of alice and
    /// bob on record. `pins` of None writes no pins file at all.
    fn home(pins: Option<&str>) -> TestDir {
        let d = TestDir::new("label-allowed");
        let write = |rel: &str, text: &str| {
            let p = d.path().join(rel);
            fs::create_dir_all(p.parent().expect("a file path")).expect("write");
            fs::write(&p, text).expect("write");
        };
        if let Some(pins) = pins {
            write(label_pins::FILE, pins);
        }
        write(accounts::FILE, "alice 510\nbob 307\n");
        d
    }

    fn uid(login: &str) -> &'static str {
        match login {
            "alice" => "510",
            "bob" => "307",
            _ => "777",
        }
    }

    /// One application of the ready mark, with every id a proof needs.
    fn applied(login: &str, at: i64) -> TicketEvent {
        let mut e = applied_no_id(login, at);
        e.event_id = Some(EventId::new(format!("LE_{login}_{at}")));
        e
    }

    /// The same with no event id, as a read that cannot name the event.
    fn applied_no_id(login: &str, at: i64) -> TicketEvent {
        let mut a = PortAccount::new(Realm::CodeHost, Login::new(login), AccountKind::Person);
        a.id = Some(AccountId::new(uid(login)));
        let mut e = TicketEvent::new(Happened::Marked(ready()));
        e.by = Some(a);
        e.at = Some(At::new(at));
        e.mark_id = Some(MarkId::new(READY_ID));
        e
    }

    /// Issue 7 carrying the ready mark, put on by each login in turn.
    fn labelled(logins: &[&str]) -> World {
        World::new().ticket(7, |mut t| {
            t = t.mark(ready());
            for (i, login) in logins.iter().enumerate() {
                t = t.seeded(applied(login, 1_760_000_000 + i as i64));
            }
            t
        })
    }

    fn ask_at(d: &TestDir, world: &World, issue: &str, label: Option<GrantLabel>) -> u8 {
        let site = FakeSite::new(world);
        let mut t = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("label"))
            .unwrap();
        allowed(
            &mut *t,
            d.path(),
            issue,
            label,
            "alice bob",
            "tehas-bot[bot]",
            "",
        )
    }

    fn ask(world: &World, issue: &str, label: Option<GrantLabel>) -> u8 {
        ask_at(&home(Some(&pins_line(READY_ID))), world, issue, label)
    }

    #[test]
    fn the_label_counts_when_an_allowed_account_applied_it_most_recently() {
        assert_eq!(
            ask(&labelled(&["mallory", "bob"]), "7", Some(GrantLabel::Ready)),
            0
        );
    }

    #[test]
    fn it_does_not_when_the_last_account_is_not_allowed_or_no_event_applies_it() {
        assert_eq!(
            ask(
                &labelled(&["alice", "mallory"]),
                "7",
                Some(GrantLabel::Ready)
            ),
            1
        );
        assert_eq!(ask(&labelled(&[]), "7", Some(GrantLabel::Ready)), 1);
        assert_eq!(ask(&labelled(&["alice"]), "7", Some(GrantLabel::Plan)), 1);
        assert_eq!(ask(&labelled(&["alice"]), "7", None), 1);
    }

    #[test]
    fn a_login_of_the_list_counts_in_any_case() {
        let d = home(Some(&pins_line(READY_ID)));
        let site = FakeSite::new(&labelled(&["mallory", "alice"]));
        let mut t = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("label"))
            .unwrap();
        assert_eq!(
            allowed(
                &mut *t,
                d.path(),
                "7",
                Some(GrantLabel::Ready),
                "Alice bob",
                "tehas-bot[bot]",
                ""
            ),
            0
        );
        assert_eq!(
            allowed(
                &mut *t,
                d.path(),
                "7",
                Some(GrantLabel::Ready),
                "ALICE",
                "tehas-bot[bot]",
                ""
            ),
            0
        );
        assert_eq!(
            allowed(
                &mut *t,
                d.path(),
                "7",
                Some(GrantLabel::Ready),
                "alic",
                "tehas-bot[bot]",
                ""
            ),
            1
        );
    }

    #[test]
    fn a_removal_never_answers_who_applied_it() {
        let w = World::new().ticket(7, |t| {
            let a = applied("mallory", 1);
            let mut off = applied("alice", 2);
            off.what = Happened::Unmarked(ready());
            off.event_id = Some(EventId::new("LE_off"));
            t.mark(ready()).seeded(a.clone()).seeded(off)
        });
        assert_eq!(ask(&w, "7", Some(GrantLabel::Ready)), 1);
    }

    /// The label an allowed account applied and someone took off since is
    /// on no more: it counts for nobody (T4.7). 1.4.x answered its applier.
    #[test]
    fn a_label_taken_off_since_counts_for_nobody() {
        let w = World::new().ticket(7, |t| {
            let mut off = applied("mallory", 2);
            off.what = Happened::Unmarked(ready());
            off.event_id = Some(EventId::new("LE_off"));
            t.mark(ready()).seeded(applied("alice", 1)).seeded(off)
        });
        assert_eq!(ask(&w, "7", Some(GrantLabel::Ready)), 1);
    }

    #[test]
    fn an_event_that_names_no_account_is_no_allowed_one() {
        let w = World::new().ticket(7, |t| {
            let mut e = applied("mallory", 1);
            e.by = None;
            t.mark(ready()).seeded(e)
        });
        assert_eq!(ask(&w, "7", Some(GrantLabel::Ready)), 1);
    }

    #[test]
    fn events_that_cannot_be_read_are_2_not_a_refusal() {
        let w = labelled(&["alice"]);
        let d = home(Some(&pins_line(READY_ID)));
        let site =
            Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::History), Fault::Timeout);
        let mut t = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("label"))
            .unwrap();
        assert_eq!(
            allowed(
                &mut *t,
                d.path(),
                "7",
                Some(GrantLabel::Ready),
                "alice",
                "tehas-bot[bot]",
                ""
            ),
            2
        );
        assert_eq!(ask(&w, "8", Some(GrantLabel::Ready)), 2);
        for bad in ["", "0", "seven", "-1"] {
            assert_eq!(ask(&w, bad, Some(GrantLabel::Ready)), 2, "{bad}");
        }
    }

    /// A read of the label events that names no ids grants nothing, so the
    /// pinned application must be one the timeline still shows (P8).
    #[test]
    fn an_event_without_an_id_grants_nothing() {
        let w = World::new().ticket(7, |t| t.mark(ready()).seeded(applied_no_id("bob", 1)));
        assert_eq!(ask(&w, "7", Some(GrantLabel::Ready)), 1);
    }

    /// The application must be of the label the pins pin: an event's own
    /// mark id, or the marks' id for its name, decides.
    #[test]
    fn an_event_of_another_mark_id_grants_nothing() {
        let w = World::new().ticket(7, |t| {
            let mut e = applied("bob", 1);
            e.mark_id = Some(MarkId::new("LA_forged"));
            t.mark(ready()).seeded(e)
        });
        assert_eq!(ask(&w, "7", Some(GrantLabel::Ready)), 1);
    }

    #[test]
    fn a_label_without_a_pin_is_no_answer_either_way() {
        // No pins file: nothing on record can authorise the label.
        assert_eq!(
            ask_at(
                &home(None),
                &labelled(&["bob"]),
                "7",
                Some(GrantLabel::Ready)
            ),
            2
        );
        // Pinned to another id than the marks give it.
        assert_eq!(
            ask_at(
                &home(Some(&pins_line("LA_other"))),
                &labelled(&["bob"]),
                "7",
                Some(GrantLabel::Ready)
            ),
            1
        );
        // Pins that cannot be read are no pins.
        assert_eq!(
            ask_at(
                &home(Some("not a pins file\n")),
                &labelled(&["bob"]),
                "7",
                Some(GrantLabel::Ready)
            ),
            2
        );
    }

    #[test]
    fn the_repository_labels_that_cannot_be_read_are_2() {
        let w = labelled(&["bob"]);
        let d = home(Some(&pins_line(READY_ID)));
        let site = Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::Marks), Fault::Timeout);
        let mut t = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("label"))
            .unwrap();
        assert_eq!(
            allowed(
                &mut *t,
                d.path(),
                "7",
                Some(GrantLabel::Ready),
                "alice bob",
                "tehas-bot[bot]",
                ""
            ),
            2
        );
    }
}
