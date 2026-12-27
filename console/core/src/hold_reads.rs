//! What is read to know whether a comment holds an issue: its comments, and
//! what the author of a hold may do on the project. Whether one counts is
//! the credit's (`credit::Credits::unheld`).

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

use tehas_ports::{
    Blueprints, Comment, Depth, Got, Identity, Mark, Outcome, Refusal, TicketKey, Tickets, Unread,
    Whole, Window, ALL_MAX,
};

use crate::credit::{self, Credits};

/// The comments of an issue, whole, for a hold. One edit the blueprints
/// cannot answer for refuses them all there; the ticket's notes then give the
/// same comments, that one with the time of its last change and no editor, so
/// it counts by its author as every other.
fn hold_comments(
    bp: Option<&mut (dyn Blueprints + '_)>,
    tickets: &mut (dyn Tickets + '_),
    n: NonZeroU64,
) -> Got<Whole<Comment>> {
    let got = match bp {
        Some(bp) => bp.comments(n.into(), ALL_MAX),
        None => Err(Outcome::Refused(Refusal::Unsupported)),
    };
    if !matches!(
        got,
        Err(Outcome::Refused(Refusal::Unsupported) | Outcome::Unread(Unread::Inconsistent))
    ) {
        return got;
    }
    match tickets.notes(&TicketKey::Number(n), Window::Whole(ALL_MAX)) {
        // None at all is also what a ticket that keeps no notes answers.
        Ok(took) if !took.more && !took.items.is_empty() => Ok(Whole::new(took.items)),
        _ => got,
    }
}

/// The issues a poll reads the comments of for a hold.
pub const HOLD_READS_MAX: usize = 20;
/// The accounts a poll asks the standing of for their hold comments.
pub const STANDINGS_MAX: usize = 10;

/// One question a poll has before it begins work: whether a comment holds
/// `issue` against an approval given at `since`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldAsk {
    pub issue: u64,
    pub since: i64,
    /// The part whose work it is, where `issue` is the epic that one's
    /// approval came from.
    pub part: Option<u64>,
    /// Asks not for a hold but which labels `issue` carries now: an epic
    /// outside the open work.
    pub labels: bool,
}

impl HoldAsk {
    /// The question about the approval of `issue` itself.
    pub fn own(issue: u64, since: i64) -> HoldAsk {
        HoldAsk {
            issue,
            since,
            part: None,
            labels: false,
        }
    }
}

/// What a poll reads to know whether a comment holds work it would begin
/// now, and what of its bounds is left. Each issue costs one read of its
/// comments, and one more of an epic outside the open work for the labels it
/// carries. Each author outside the list whose standing decides costs one
/// more, asked once a poll for all issues. The first half of either bound
/// goes to the issues in the order the work begins. From then on a place that
/// moves with the poll's time ([`place`]) says which of the issues left come
/// first, so none waits behind the same others poll after poll. An issue that
/// was not read, or an author of which, waits, and a line says why.
pub struct Holds {
    now: i64,
    comments: usize,
    accounts: usize,
    /// The issues looked at.
    done: BTreeSet<u64>,
    /// Those the others come before in this poll, once a half was spent.
    passed: Option<BTreeSet<u64>>,
    /// Why an account's answer was not read.
    unread: BTreeMap<String, String>,
    identity: Option<Got<Box<dyn Identity + Send>>>,
}

/// The handles the holds are read by.
pub struct HoldPorts<'a, I> {
    /// None where the caller could not open them.
    pub blueprints: Option<&'a mut dyn Blueprints>,
    pub tickets: &'a mut dyn Tickets,
    /// A mark's label name as the site spells it.
    pub mark_name: &'a dyn Fn(&Mark) -> String,
    pub identity: I,
}

impl Holds {
    pub fn new(now: i64) -> Holds {
        Holds {
            now,
            comments: HOLD_READS_MAX,
            accounts: STANDINGS_MAX,
            done: BTreeSet::new(),
            passed: None,
            unread: BTreeMap::new(),
            identity: None,
        }
    }

    /// Read what `asks` need into `credits`: after it none of them is open.
    /// `order` is every issue that asked for work, in its order.
    pub fn read<I>(
        &mut self,
        asks: &[HoldAsk],
        order: &[u64],
        mut ports: HoldPorts<I>,
        credits: &mut Credits,
    ) -> Vec<String>
    where
        I: Fn() -> Got<Box<dyn Identity + Send>>,
    {
        let mut lines = Vec::new();
        for ask in asks {
            let HoldAsk { issue, part, .. } = ask;
            let why = match ask.labels {
                true => self.labels(*issue, &mut ports, credits),
                false => self.issue(*issue, ask.since, &mut ports, credits),
            };
            self.done.insert(*issue);
            if let Some(why) = why {
                match ask.labels {
                    true => credits.read_labels(*issue, None),
                    false => credits.read_holds(*issue, None),
                }
                let (who, on) = match part {
                    None => (format!("#{issue} waits"), String::new()),
                    Some(n) => (
                        format!("#{n} waits for its epic #{issue}"),
                        format!(" on #{n}"),
                    ),
                };
                lines.push(format!(
                    "tehas: {who}: {why}. `{}`{on} by an account of TEHAS_ALLOWED_LABELERS gets past it",
                    credit::GrantLabel::Ready.name()
                ));
            }
            self.pass_over(order, credits);
        }
        lines
    }

    /// Why the labels `n` carries now stay unknown this poll, None once they
    /// were asked for: the parts of one epic ask for the same.
    fn labels<I>(
        &mut self,
        n: u64,
        ports: &mut HoldPorts<I>,
        credits: &mut Credits,
    ) -> Option<String> {
        if !credits.labels_open(n) {
            return None;
        }
        if self.comments == 0 {
            return Some(format!(
                "this poll made its {HOLD_READS_MAX} reads for a hold already, and which labels it carries is not known"
            ));
        }
        self.comments -= 1;
        let key = TicketKey::Number(NonZeroU64::new(n)?);
        match (ports.tickets).ticket(&key, Depth::Cut { notes: 0 }, None) {
            Ok(t) => {
                let names = t.digest.marks.iter().map(ports.mark_name).collect();
                credits.read_labels(n, Some(names));
                None
            }
            Err(o) => Some(format!("its labels could not be read: {}", o.line())),
        }
    }

    /// Why whether a comment holds `n` stays unknown this poll, None once it
    /// is known.
    fn issue<I>(
        &mut self,
        n: u64,
        since: i64,
        ports: &mut HoldPorts<I>,
        credits: &mut Credits,
    ) -> Option<String>
    where
        I: Fn() -> Got<Box<dyn Identity + Send>>,
    {
        if self.passed.as_ref().is_some_and(|p| p.contains(&n)) {
            return Some("this poll reads the comments of others for a hold first".into());
        }
        if !credits.holds_asked(n) {
            if self.comments == 0 {
                return Some(format!(
                    "this poll read the comments of {HOLD_READS_MAX} issues for a hold already"
                ));
            }
            self.comments -= 1;
            let Some(key) = NonZeroU64::new(n) else {
                return Some("it has no number".into());
            };
            let got = hold_comments(ports.blueprints.as_deref_mut(), ports.tickets, key);
            if let Err(o) = &got {
                return Some(format!(
                    "its comments could not be read for a hold: {}",
                    o.line()
                ));
            }
            credits.read_holds(n, Some(&got));
        }
        loop {
            let open: Vec<String> = credits
                .hold_asks(n, since)
                .iter()
                .map(|id| id.to_string())
                .collect();
            let who = "a hold comment on it is by an account outside TEHAS_ALLOWED_LABELERS";
            let id = open.first()?;
            if let Some(line) = open.iter().find_map(|id| self.unread.get(id)) {
                return Some(format!(
                    "{who}, and whether that account may hold it could not be read: {line}"
                ));
            }
            if open.len() > self.accounts {
                return Some(format!(
                    "{who}, and this poll has no room to ask about {} of them: it asks about {STANDINGS_MAX}",
                    open.len()
                ));
            }
            self.accounts -= 1;
            let identity = self.identity.get_or_insert_with(|| (ports.identity)());
            let got = match identity {
                Ok(i) => i.standing(&tehas_ports::AccountId::new(id)),
                Err(o) => Err(o.clone()),
            };
            credits.told_standing(id, &got);
            if let Err(o) = got {
                // A site that answers nobody now is asked no more.
                if matches!(o, Outcome::Unavailable { .. } | Outcome::Spent { .. }) {
                    self.identity = Some(Err(o.clone()));
                }
                if o != Outcome::NotFound {
                    self.unread.insert(id.clone(), o.line().to_string());
                }
            }
        }
    }

    /// Once half of a bound is spent, the issues of `order` not looked at yet
    /// that this poll passes over.
    fn pass_over(&mut self, order: &[u64], credits: &mut Credits) {
        let spent = self.comments <= HOLD_READS_MAX / 2 || self.accounts <= STANDINGS_MAX / 2;
        if self.passed.is_some() || !spent {
            return;
        }
        let left: Vec<u64> = (order.iter().copied())
            .filter(|n| !self.done.contains(n))
            .collect();
        let passed: BTreeSet<u64> = left[..place(self.now, left.len())]
            .iter()
            .copied()
            .collect();
        for n in &passed {
            if !credits.holds_asked(*n) {
                credits.read_holds(*n, None);
            }
        }
        self.passed = Some(passed);
    }
}

/// Which of `len` issues the poll at `now` begins with. A digest of the time
/// and not the time itself: polls come at a steady interval, and a remainder
/// of the time could fall on the same few places every time.
pub fn place(now: i64, len: usize) -> usize {
    let digest = crate::sum::sha256_hex(now.to_string().as_bytes());
    let part = usize::from_str_radix(&digest[..8], 16).unwrap_or(0);
    part % len.max(1)
}
