//! One read of what approves an issue and of what holds it, for a command
//! that asks of few issues and not of a poll's many: the events, the marks and
//! the hold comments the site has now, judged by the dispatcher's own rule
//! ([`crate::credit`]). Nothing is decided here.

use std::num::NonZeroU64;
use std::path::Path;

use tehas_ports::{
    Act, Actor, Caller, Choice, Got, HappenedKind, Mark, Outcome, Scope, TicketDigest, TicketEvent,
    TicketKey, Tickets, Took, Window, ALL_MAX,
};

use crate::credit::{
    self, Account, Approvers, Consumed, CreditRead, Ended, GrantLabel, IssueRead, PinState,
};
use crate::hold_reads::{HoldAsk, HoldPorts, Holds};
use crate::{accounts, label_pins};

/// The name of a mark on the site, which is how the judge matches an event to
/// the label it asks of.
pub fn mark_name(mark: &Mark) -> String {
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
pub fn approvers(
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
        person: false,
    };
    (
        Approvers {
            allowed: accts.listed_ids(),
            unrecorded: accts.unrecorded(),
            bot: account(bot, accounts::bot_key(bot)),
            millwright: (!millwright.is_empty())
                .then(|| account(millwright, accounts::bot_key(millwright))),
        },
        accts,
    )
}

/// The kinds a history is read with. It is the timeline read whose events
/// carry their ids, the same one the poll judges a start on. The last two
/// are asked where an epic may be behind a turn: a person takes its approval
/// back by closing it, and opening it again brings none back.
pub const KINDS: [HappenedKind; 5] = [
    HappenedKind::Marked,
    HappenedKind::Unmarked,
    HappenedKind::Retitled,
    HappenedKind::Reopened,
    HappenedKind::Closed,
];

/// The histories a read gave, each with its issue.
pub type Histories = Vec<(u64, Got<Took<TicketEvent>>)>;

/// The credits of several issues, each with the marks it carries,
/// None where they were not read, and their histories.
pub fn judged_all(
    tickets: &mut dyn Tickets,
    home: &Path,
    issues: &[(u64, Option<&[Mark]>)],
    kinds: &[HappenedKind],
    approvers: Approvers,
) -> (credit::Credits, Histories) {
    let marks = tickets.marks(ALL_MAX);
    let mut histories = Histories::new();
    for (n, _) in issues {
        let got = match NonZeroU64::new(*n) {
            Some(n) => tickets.history(&TicketKey::Number(n), Window::Whole(ALL_MAX), Some(kinds)),
            None => Err(Outcome::NotFound),
        };
        histories.push((*n, got));
    }
    let read: Vec<IssueRead<'_>> = (issues.iter().zip(&histories))
        .map(|((number, carried), (_, history))| IssueRead {
            number: *number,
            carried: *carried,
            history,
            consumed: Consumed::Never,
            approve: None,
            board: None,
        })
        .collect();
    let credits = credit::judge(CreditRead {
        pins: &PinState::of(&label_pins::load(home)),
        marks_before: &marks,
        marks_after: &marks,
        approvers: &approvers,
        mark_name: &mark_name,
        issues: &read,
    });
    (credits, histories)
}

/// Issue `n` as the site has it now.
pub fn digest(tickets: &mut dyn Tickets, n: u64) -> Got<TicketDigest> {
    let key = TicketKey::Number(NonZeroU64::new(n).ok_or(Outcome::NotFound)?);
    let got = tickets.several(std::slice::from_ref(&key)).pop();
    got.map_or(Err(Outcome::NotFound), |(_, got)| got)
}

/// Whether no comment holds issue `number` against an approval given at
/// `since`, its comments read of `site` for `caller`.
pub fn unheld(
    tickets: &mut dyn Tickets,
    site: &tehas_ports::Got<Box<dyn tehas_ports::Site>>,
    caller: &'static str,
    number: u64,
    since: i64,
    credits: &mut credit::Credits,
) -> Result<(), Ended> {
    let by = (Actor::Ours(Scope::Full), Caller::new(caller));
    // Whatever stays unread is a doubt, as in the poll.
    let mut comments = match site {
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
        identity: || match site {
            Ok(site) => site.identity(&by.0, by.1),
            Err(o) => Err(o.clone()),
        },
    };
    let _ = Holds::new(0).read(&[HoldAsk::own(number, since)], &[], ports, credits);
    credits.unheld(number, since)
}
