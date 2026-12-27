//! What is read right before a cycle's own pull request is merged: whether a
//! hold stands on its issue, on the issue's epic or on the pull request. The
//! judgement is the one a start is held to (`tehas_core::credit`, by
//! `tehas_core::issue_read`); here it is only asked, of the approval the cycle
//! rests on. Whatever could not be read counts as a hold.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tehas_core::accounts;
use tehas_core::approval::{base_proven, by_blocked, PROOF_EVENT};
use tehas_core::credit::{Credits, Ended, EndedOn, GrantLabel};
use tehas_core::issue_read::{approvers, digest, judged_all, unheld, KINDS};
use tehas_core::session_credit::HeldBy;
use tehas_core::verb::Verb;
use tehas_ports::{
    Act, Actor, At, Caller, ChangeFilter, ChangeNo, ChangeStates, Got, Mark, Outcome, Ref, Scope,
    Site, TicketKey, ALL_MAX,
};

use crate::merges::Look;
use crate::supervise::{wants_restart, ATTENTION};

/// The operator's site, as the program that runs the cycle has it.
pub type SiteOf = fn() -> Got<Arc<dyn Site>>;

/// The longest the reads take together: the journal has the rest of the
/// merge's time.
const READS: Duration = Duration::from_secs(20);

/// The name the reads are asked by.
const CALLER: &str = "merge";

/// The accounts whose word counts, and which hold comments do. On a host that
/// a program manages they all count. On any other the issue's own count, while
/// a comment may approve one.
#[derive(Clone, Debug)]
pub struct Who {
    pub allowed: String,
    pub bot: String,
    pub millwright: String,
    pub managed: bool,
    /// `TEHAS_COMMENT_APPROVAL` is on. A value that is no switch's is off, as
    /// where a start reads it.
    pub comment_approval: bool,
}

impl Who {
    /// By the settings of this process, for the factory of `home`.
    pub fn of_env(home: &Path) -> Who {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        Who {
            allowed: var("TEHAS_ALLOWED_LABELERS"),
            bot: accounts::bot(home).0,
            millwright: var("TEHAS_MILLWRIGHT_LOGIN"),
            managed: tehas_core::settings::managed(var),
            comment_approval: tehas_core::settings::rules::switch(&var("TEHAS_COMMENT_APPROVAL"))
                .unwrap_or(false),
        }
    }
}

/// The cycle whose merges are looked at.
pub struct Work {
    pub issue: u64,
    pub attempt: u64,
    pub home: PathBuf,
    pub site: Arc<dyn Fn() -> Got<Arc<dyn Site>> + Send + Sync>,
    pub who: Who,
}

/// The look before each merge of `work`.
pub fn look(work: Work) -> Look {
    Arc::new(move |change, by| work.unheld(change, by))
}

/// What the cycle was started on.
struct Rests {
    since: i64,
    event: Option<String>,
    /// Given with the person's own label for blocked work.
    blocked: bool,
}

impl Work {
    /// Ok where nothing holds a merge of `change` now, read by `by`.
    fn unheld(&self, change: ChangeNo, by: Instant) -> Result<(), String> {
        let n = self.issue;
        let pr = change.get();
        let rests = self.rests_on()?;
        let left = by.saturating_duration_since(Instant::now()).min(READS);
        let until = tehas_core::time::now() + i64::try_from(left.as_secs()).unwrap_or(0);
        let site = (self.site)().map_err(|o| unread(n, &o))?;
        let site = site.until(At::new(until));
        let (full, c) = (Actor::Ours(Scope::Full), Caller::new(CALLER));
        let mut tickets = site.tickets(&full, c).map_err(|o| unread(n, &o))?;
        let mut code = site.code_host(&full, c).map_err(|o| unread(pr, &o))?;

        let own = digest(&mut *tickets, n).map_err(|o| unread(n, &o))?;
        let parent = own.parent.as_ref().and_then(|p| match p {
            Ref::Here(TicketKey::Number(p)) => Some(p.get()),
            _ => None,
        });
        let mut carried = vec![(n, own.marks)];
        if let Some(p) = parent.filter(|p| *p != n) {
            let epic = digest(&mut *tickets, p).map_err(|o| unread(p, &o))?;
            carried.push((p, epic.marks));
        }
        let filter = ChangeFilter {
            states: ChangeStates::All,
            numbers: vec![change],
            ..ChangeFilter::default()
        };
        let listed = code.changes(&filter, ALL_MAX).map_err(|o| unread(pr, &o))?;
        // An answer about another pull request says nothing of this one.
        let found = match listed.items() {
            [one] if one.no == change => one,
            _ => return Err(format!("what #{pr} carries could not be read")),
        };
        carried.push((pr, found.marks.clone()));
        for (on, marks) in &carried {
            if let Some(label) = holding(marks) {
                return Err(format!("{label} is on #{on}"));
            }
        }

        let who = &self.who;
        let (approvers, _) = approvers(&self.home, &who.allowed, &who.bot, &who.millwright);
        let issues: Vec<(u64, Option<&[Mark]>)> = carried
            .iter()
            .map(|(on, marks)| (*on, Some(marks.as_slice())))
            .collect();
        let (mut credits, _) = judged_all(&mut *tickets, &self.home, &issues, &KINDS, approvers);
        let from = stands(&credits, n, parent, &rests).map_err(ended)?;
        let since = rests.since;
        let site: Got<Box<dyn Site>> = Ok(Box::new(site));
        if !who.managed {
            if who.comment_approval {
                unheld(&mut *tickets, &site, CALLER, n, since, &mut credits)
                    .map_err(|e| ended((n, e)))?;
            }
            return Ok(());
        }
        // The comments of the issue and of the epic its approval came from:
        // each look asks for those the next one needs.
        let mut known = false;
        for _ in 0..3 {
            match credits.hold_on(n, from, since, true) {
                Ok(None) => {
                    known = true;
                    break;
                }
                Ok(Some((epic, _))) => return Err(anew(epic)),
                Err(HeldBy::Ended(over)) => return Err(ended(over)),
                Err(HeldBy::Open(on)) => {
                    // What it says is read off the credits above.
                    let _ = unheld(&mut *tickets, &site, CALLER, on, since, &mut credits);
                }
            }
        }
        if !known {
            return Err(format!("whether a comment holds #{n} could not be read"));
        }
        credits.read_holds(pr, Some(&code.conversation(change, ALL_MAX)));
        let more: BTreeSet<u64> = parent.into_iter().chain([pr]).collect();
        for on in more {
            unheld(&mut *tickets, &site, CALLER, on, since, &mut credits)
                .map_err(|e| ended((on, e)))?;
        }
        Ok(())
    }

    /// The approval this attempt was started on, or the time of a start by
    /// hand, which rests on none.
    fn rests_on(&self) -> Result<Rests, String> {
        let issue = self.issue;
        let said = |call: &Verb| {
            crate::host::store(&self.home, call)
                .map_err(|_| "what this cycle was started on could not be read".to_string())
        };
        let none = || "what this cycle was started on is not on record".to_string();
        let shown = said(&Verb::CycleShow { issue })?;
        let cycle = &shown["cycle"];
        if cycle["attempt"].as_u64() != Some(self.attempt) {
            return Err(none());
        }
        if cycle["how"].as_str() == Some("hand") {
            return Ok(Rests {
                since: cycle["started_at"].as_i64().ok_or_else(none)?,
                event: None,
                blocked: false,
            });
        }
        let record = said(&Verb::ApprovalCurrent { issue })?;
        let row = &record["current"];
        if row["used_by"].as_u64() != Some(self.attempt) {
            return Err(none());
        }
        let root = crate::gives::root(row, &record["rests_on"]).ok_or_else(none)?;
        let word = |k: &str| root[k].as_str();
        let proof = word("proof");
        if !base_proven(proof, true) {
            return Err(none());
        }
        let event = word("event_id").filter(|_| proof == Some(PROOF_EVENT));
        Ok(Rests {
            since: root["at"].as_i64().ok_or_else(none)?,
            event: event.map(str::to_string),
            blocked: by_blocked(proof, word("how"), word("label")),
        })
    }
}

/// Whether no label was taken off that the approval rests on: the epic it came
/// from, if one.
fn stands(
    credits: &Credits,
    n: u64,
    parent: Option<u64>,
    rests: &Rests,
) -> Result<Option<u64>, EndedOn> {
    if rests.blocked {
        let kept = credits.outlasts_blocked(n, rests.since);
        return kept.map(|()| None).map_err(|e| (n, e));
    }
    let from = credits.given_on(n, parent, rests.event.as_deref());
    credits.outlasts_from(n, from, rests.since)?;
    Ok(from.filter(|p| *p != n))
}

/// The label among `marks` that holds the work, if one does. The factory took
/// both off the issue as the cycle began.
fn holding(marks: &[Mark]) -> Option<&'static str> {
    if wants_restart(marks) {
        return Some(ATTENTION);
    }
    (marks.contains(&Mark::Act(Act::Block))).then(|| GrantLabel::Blocked.name())
}

fn unread(on: u64, why: &Outcome) -> String {
    format!("whether #{on} is held could not be read ({})", why.line())
}

/// An approval given anew covers the work as it stood then, which the next
/// start judges.
fn anew(epic: u64) -> String {
    format!("the epic #{epic} was held and approved again since this cycle's approval")
}

fn ended((on, why): EndedOn) -> String {
    let by = |who: String| match who.is_empty() {
        true => "an account the site does not name".to_string(),
        false => who,
    };
    match why {
        Ended::Held(who) => format!("a comment by {} holds #{on}", by(who)),
        Ended::TakenOff(label, who) => {
            format!("{} was taken off #{on} by {}", label.name(), by(who))
        }
        Ended::Unread(_) => format!("whether #{on} is held could not be read"),
    }
}
