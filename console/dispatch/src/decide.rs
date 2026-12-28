//! One poll's decisions, in the order the bash dispatcher took them. Every line
//! it logs and every text it writes on an issue is the bash's, word for word,
//! so the two can be compared line by line.

use crate::settings::{account, Settings};
use crate::slice::gib;
use crate::snapshot::{
    short_of, Account, Base, Check, Comment, CommentId, Doubt, HostStart, Issues, Labels,
    LimitState, Listed, OrderState, Parts, PauseFlag, PlanStart, Raw, Snapshot, Until, View,
    ViewRead, Work, WorkIssue,
};
use crate::text;
use serde_json::{json, Map, Value};
use startable::{Ask, ByComment, HostText};
use tehas_core::approval::LastEdit;
use tehas_core::credit::{Credit, Credited, Credits, Ended, EndedOn, GrantLabel, Why as Refused};
use tehas_core::driver::Driver;
use tehas_core::events::{
    claimed, edit_history_unjudged_of, edit_history_unread_of, edit_holds_of,
    first_unallowed_rename, label_state, EditRecord, Event, Events, History, LabelState, Stamp,
    NOBODY, UNKNOWN_ACTOR,
};
use tehas_core::hold::{Held, Report, Why, HELD_ACCOUNT, HELD_PARKED, HELD_TEXT_MAX, HELD_UNSEEN};
use tehas_core::hold_reads::HoldAsk;
use tehas_core::kinds::Kind;
use tehas_core::label_pins::{BLOCKED_BY, BLOCKED_MARKER};
use tehas_core::session_credit::HeldBy;

mod action;
mod clean;
mod covered;
mod ended;
mod epic;
mod flow;
pub mod known;
mod note;
mod plan;
pub(crate) mod refine_gone;
pub(crate) mod retry;
mod startable;
mod starts;

pub(crate) use crate::snapshot::{base_approver, base_stands, named_blockers, record_base, shape};
pub use action::{
    Action, CommentRef, CreditKind, CreditRef, CycleStart, LabelChange, NoteKind, QuietDue,
    RefreshOf, RetryTick, StartExtra, Turn,
};
pub(crate) use clean::{iso, quiet_due, quiet_why, Due, QUIET_ASKS};
pub(crate) use flow::in_flow;
pub(crate) use note::{in_window, window_order};
pub(crate) use plan::{held_by_hand, waits_behind};
use refine_gone::REFINE;
pub(crate) use retry::refresh_why;

/// The numbers every blocker comment names.
pub(crate) fn named_blockers_of(nodes: &[Comment]) -> Vec<u64> {
    let mut out: Vec<u64> = nodes
        .iter()
        .filter_map(|x| x.body_text())
        .filter_map(blockers)
        .flatten()
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The label that chooses the lean driver for one issue.
pub(crate) const LEAN: &str = Driver::Lean.label();

/// The label that names the driver that was, kept as an inert name through
/// 2.x: the poll reads it only to refuse it, so that `tehas labels` leaves it
/// alone and a live issue carrying it says why nothing starts.
pub(crate) const CLASSIC: &str = tehas_core::driver::CLASSIC_LABEL;

/// The driver labels `Poll::driver` asks the applier of: both names are read,
/// and only `tehas:lean` chooses. `tehas:classic` is refused with the line,
/// and a record that names the old driver is refused the same way.
pub(crate) fn driver_labels() -> &'static [&'static str] {
    &[CLASSIC, LEAN]
}

/// The label that holds an issue out of rule 6 until its blockers are closed.
/// Spelled once so the read that batchs its reads and the rule that waits on
/// it cannot drift apart.
pub(crate) const BLOCKED: &str = "tehas:blocked";

/// The label a person applies to approve a start.
pub(crate) const READY: &str = "tehas:ready";

/// The moment a credited application was made, as the rules compare times.
fn when(c: &Credited) -> String {
    tehas_core::time::iso(c.at())
}

/// Whether a refusal is about the account: the label of someone who may
/// not approve, of no one, or of a login the vouch renamed for an id it
/// lacks (`login#`). Its line names the account, and a ready label of it
/// comes off.
pub(crate) fn account_refusal(why: Refused, by: &str) -> bool {
    matches!(
        why,
        Refused::NotAllowed | Refused::Factory | Refused::Millwright | Refused::NoEvent
    ) || (why == Refused::NoId && (by.is_empty() || by.contains('#')))
}

/// The approval a start of the queue rests on, as a hold comment ends it.
enum Rests {
    /// A person's own label on the issue.
    Label,
    /// `tehas start`.
    Host,
    /// The person's plan label of a plan with no open points, at this time.
    Plan(String),
    /// An approval comment of this time.
    Comment(String),
    /// The ready label of this epic, at this time.
    Epic(u64, String),
}

/// What the comment approval says of an issue's start: start it on the
/// comment, wait for a later poll since a read failed, or leave the start to
/// the label.
enum CommentStart {
    Go(String, String, String),
    Wait,
    No,
}

/// What a line on `n` says of the epic whose history ended its approval.
fn of_epic(n: u64, on: u64) -> String {
    match on == n {
        true => String::new(),
        false => format!(" its epic #{on}"),
    }
}

/// The same of a history that could not say.
fn on_epic(n: u64, on: u64) -> String {
    match on == n {
        true => String::new(),
        false => format!(" on{}", of_epic(n, on)),
    }
}

/// Why the approval a cycle rests on starts nothing more, with the issue that
/// says so: its own, or the epic the approval came from.
enum Over {
    Ended(u64, Ended),
    /// The epic was approved anew, and the issue changed after that.
    Changed(u64, String),
}

/// What a line on `n` calls the issue that a comment holds.
fn held_one(n: u64, on: u64, own: &str) -> String {
    match on == n {
        true => own.to_string(),
        false => format!("its epic #{on}"),
    }
}

/// Why nothing more begins on the approval a cycle of `n` rests on: the
/// words of an end, or those of a read that could not say.
fn over_words(n: u64, over: &Over) -> Result<String, String> {
    match over {
        Over::Ended(on, Ended::Held(who)) => {
            let (who, it) = (or_unknown(who), held_one(n, *on, "it"));
            Ok(format!(
                "a comment by '{who}' holds {it} since the approval its cycle rests on"
            ))
        }
        Over::Ended(on, Ended::TakenOff(label, who)) => {
            let (label, who, on) = (label.name(), or_unknown(who), of_epic(n, *on));
            Ok(format!(
                "{label} was taken off{on} by '{who}' after the approval its cycle rests on"
            ))
        }
        Over::Changed(epic, what) => Ok(format!("its epic #{epic} was approved again, but {what}")),
        Over::Ended(on, Ended::Unread(why)) => {
            let (why, on) = (refusal_words(*why), on_epic(n, *on));
            Err(format!(
                "whether its approval still stands could not be read{on}: {why}"
            ))
        }
    }
}

/// Why a finish that no person asked for does not begin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Halt {
    /// The approval its cycle rests on ended.
    Ended(String),
    /// Whether it did could not be read.
    Unread(String),
}

/// Whether the approval `root` that the last cycle of `n` rests on lets work
/// begin that no person asked for, as a retry asks it: the holds
/// that are still to read for that, none once it is known.
pub(crate) fn root_goes(
    s: &Snapshot,
    c: &Settings,
    credits: &Credits,
    n: u64,
    root: &Base,
) -> Result<Vec<HoldAsk>, Halt> {
    let mut p = Poll::new(s, c, credits, true);
    let stands = p.root_outlasts(n, root);
    match stands.and_then(|()| p.root_unheld(n, root)) {
        Ok(()) => Ok(p.d.hold_asks),
        Err(over) => Err(over_words(n, &over).map_or_else(Halt::Unread, Halt::Ended)),
    }
}

/// Why an approval of `n` starts nothing, the issue that says so with it, and
/// what frees it.
fn ended_words(n: u64, (on, ended): &EndedOn) -> String {
    let it = held_one(n, *on, "it");
    match ended {
        Ended::TakenOff(label, who) => {
            let (label, who) = (label.name(), or_unknown(who));
            format!("{label} was taken off {it} by '{who}', which ended its approval; {READY} by an allowed account approves it anew")
        }
        Ended::Held(who) => {
            let who = or_unknown(who);
            format!("a comment by '{who}' holds {it}, which ended its approval; {READY} by an allowed account approves it anew")
        }
        Ended::Unread(why) => {
            let why = refusal_words(*why);
            format!("whether its approval was taken off {it} could not be read: {why}; {READY} by an allowed account approves it anew")
        }
    }
}

/// What else helps where a comment does not count for its account.
const ANEW: &str = "; or a listed person writes a new one";

/// The same for a change of a part of an epic: the person's own label approves
/// the part as it is.
fn on_part() -> String {
    format!("; or a listed person applies `{READY}` to this issue")
}

/// The log's line of a comment or a change that does not count.
pub(crate) fn uncounted_line(h: &Held) -> String {
    format!("WARN: #{}: {}; {}", h.issue, h.text, h.clear)
}

/// What a refusal that is not about the account says.
pub(crate) fn refusal_words(why: Refused) -> &'static str {
    match why {
        Refused::NoPin => "no label is pinned in state/labels",
        Refused::PinsUnreadable => "the label pins in state/labels cannot be read",
        Refused::MarksUnread => "the repository's labels could not be read",
        Refused::LabelGone => "the label is not among the repository's labels",
        Refused::LabelNotPinned => "the label is not the one pinned in state/labels",
        Refused::PinChangedBetweenReads => "the label changed while the poll read it",
        Refused::PinChangedAtBoard => "the label changed while the board read it",
        Refused::BoardMarksEmpty => "the board's answer named none of its labels",
        Refused::HistoryUnread => "its label history could not be read",
        Refused::HistoryCut => "its label history was cut",
        Refused::NoId => "its label event carries no id",
        Refused::OtherLabel => "its label event is of another label",
        Refused::TakenOff => "it was taken off since it was applied",
        Refused::Unordered => "an event of the label has no time",
        Refused::Ambiguous => "two events of the label share its newest second",
        Refused::Transferred => {
            "the issue was moved here, or changed in a way tehas does not know, since the label was applied"
        }
        Refused::NotCarried => "the issue does not carry it",
        Refused::NotJudged => "its label events were not judged this poll",
        Refused::CarriedUnknown => "its labels were not read whole",
        Refused::ReadyAlsoOn => "it carries tehas:ready too",
        Refused::Spent => "a start used the application up",
        Refused::TransferUnread => "whether the issue was moved could not be read",
        Refused::ConsumedUnread => "whether a start used it up could not be read",
        Refused::NoEvent => "no event of it is in its history",
        Refused::NotAllowed | Refused::Factory | Refused::Millwright => {
            "the account that applied it may not approve"
        }
        Refused::CommentUnread => "its comments could not be read",
        Refused::CommentCapped => "this poll read the comments of as many issues as it may",
        Refused::CommentMarkUnread => {
            "whether its approval comment started a cycle could not be read"
        }
        Refused::CommentEdited => "its approval comment was edited after it was written",
        Refused::CommentUsed => "its approval comment started a cycle already",
        Refused::CommentAuthor => "the account that wrote its approval comment may not approve",
        Refused::CommentTakenOff => {
            "its ready label was taken off after its approval comment, which ended that approval"
        }
        Refused::CommentHeld => {
            "a hold comment that counts came after its approval comment, which ended that approval; an allowed account's own ready label gets past it"
        }
        Refused::HoldUnread => {
            "whether a comment holds it could not be read; an allowed account's own ready label gets past it"
        }
        Refused::TakenUpUnseen => {
            "its history does not show when the label it was given with was taken up"
        }
        Refused::OffUnexplained => {
            "it does not carry the label, and its history does not say who took it off"
        }
        Refused::EventUnfound => {
            "the label event it was given with is on no issue this poll read, nor on an epic of it now"
        }
    }
}

/// The kind of a proposal the factory files. With TEHAS_ISSUE_TYPES
/// mapping improvement, an issue of that type carries it in the snapshot.
pub(crate) const IMPROVEMENT: &str = Kind::Improvement.label();

/// What asks for the start of an issue `tehas start` approved (#1967), where a
/// label would: no label, so nothing comes off the issue when a rule holds it.
pub(crate) const HOST: &str = "host";

/// Who chose the driver of a start: an allowed account's label, or the
/// host's default when no label did.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    Label,
    Default,
}

/// The driver a start runs, as `Poll::driver` reads it.
enum Choice {
    Run(Driver, By),
    /// An account outside the list made the choice, or the issue carries both
    /// driver labels: nothing starts, the default driver included.
    Stranger(Stranger),
    /// Its record could not be read this poll.
    Wait,
}

impl Choice {
    /// Every start names its driver in its record: since 2.4 a start with no
    /// driver on record is not to exist, and readers still read an old
    /// unnamed row as lean. A lean start takes `needs-human-attention` off
    /// with its other labels: work-lean has no restart that would clear it
    /// in the cycle. A lean start no label chose says so in its record.
    fn bind(&self, extra: &mut StartExtra, remove: &mut Vec<String>, labels: &[String]) {
        if let Choice::Run(d, by) = self {
            extra.driver = Some(*d);
            extra.driver_by_default = *d == Driver::Lean && *by == By::Default;
            if *d == Driver::Lean {
                unpark(remove, labels);
            }
        }
    }
}

/// The label of a park, which a start that has no restart of its own takes
/// off with its other labels.
pub(super) const ATTENTION: &str = "needs-human-attention";

/// `remove` takes the park's label off too, when the issue carries it.
pub(super) fn unpark(remove: &mut Vec<String>, labels: &[String]) {
    if has(labels, ATTENTION) && !remove.iter().any(|l| l == ATTENTION) {
        remove.push(ATTENTION.into());
    }
}

/// What the record of a plan's start makes of a queued issue, as `plan_start`
/// reads it.
enum Planned {
    /// Nothing: the label is judged as any other.
    No,
    /// The bot's label came off, and nothing starts.
    Refused,
    /// The account, when the ready label went on, and when the person's plan
    /// label did.
    Go(String, String, String),
}

/// Who made the choice of driver that does not count: applied `label` (one of
/// [`driver_labels`]), or with `off` took an allowed account's off. With
/// `both`, the issue carries both driver labels and nobody's choice is read.
/// With `building`, the start would run lean and the instance has taken
/// `TEHAS_LEAN` off: nobody's choice is wrong, but nothing starts, and there
/// is no other driver. The poll refuses that setting before GitHub
/// ([`crate::Settings::refused`]), so this choice is the guard of a run that
/// reads the settings without the load before it. With `classic`, an allowed
/// account applied `tehas:classic`: the label keeps its name through 2.x and
/// starts nothing, and the issue says why. With `record_classic` the record a
/// following start stands on names the old driver, and with `unknown_record`
/// it names a driver word this tehas does not know: neither runs, and the
/// record is refused with a line like every other ask for classic.
struct Stranger {
    who: String,
    off: bool,
    label: &'static str,
    both: bool,
    building: bool,
    classic: bool,
    record_classic: bool,
    unknown_record: bool,
}

impl Stranger {
    /// Both driver labels are on the issue.
    fn both() -> Stranger {
        Stranger {
            who: String::new(),
            off: false,
            label: LEAN,
            both: true,
            building: false,
            classic: false,
            record_classic: false,
            unknown_record: false,
        }
    }

    /// The start would run lean, and the lean feature is off.
    fn building() -> Stranger {
        Stranger {
            who: String::new(),
            off: false,
            label: LEAN,
            both: false,
            building: true,
            classic: false,
            record_classic: false,
            unknown_record: false,
        }
    }

    /// An allowed account applied `tehas:classic`, which asks for the driver
    /// that was: refused since 2.4, the label staying on so the issue says
    /// why nothing starts.
    fn classic_asked() -> Stranger {
        Stranger {
            record_classic: false,
            ..Stranger::record_asked()
        }
    }

    /// The record a following start stands on names the old driver.
    fn record_classic() -> Stranger {
        Stranger {
            record_classic: true,
            ..Stranger::record_asked()
        }
    }

    /// The record a following start stands on names a driver word this tehas
    /// does not know.
    fn record_unknown() -> Stranger {
        Stranger {
            unknown_record: true,
            ..Stranger::record_asked()
        }
    }

    /// The shape the three record and label refusals of the old driver share.
    fn record_asked() -> Stranger {
        Stranger {
            who: String::new(),
            off: false,
            label: CLASSIC,
            both: false,
            building: false,
            classic: true,
            record_classic: false,
            unknown_record: false,
        }
    }

    /// What a start refused over it says on the issue.
    fn said(&self) -> String {
        if self.building {
            return format!("`{LEAN}` asks for the lean driver, which `TEHAS_LEAN` is off for in this instance, and there is no other driver to run in its place. An account named in `TEHAS_ALLOWED_LABELERS` takes `{LEAN}` off");
        }
        if self.both {
            return format!("it carries both `{LEAN}` and `{CLASSIC}`; `{CLASSIC}` asks for the driver that was, which has been refused since 2.4, and there is no second driver to choose. An account named in `TEHAS_ALLOWED_LABELERS` takes `{CLASSIC}` off");
        }
        if self.record_classic || self.unknown_record {
            let names = if self.record_classic {
                format!(
                    "driver `{CLASSIC_WORD}`",
                    CLASSIC_WORD = tehas_core::driver::CLASSIC_WORD
                )
            } else {
                "a driver this tehas does not know".to_string()
            };
            return format!("the approval on record for this issue names {names}, and the lean driver is the only driver since 2.4. An account named in `TEHAS_ALLOWED_LABELERS` raises the approval again");
        }
        if self.classic {
            return format!("`{CLASSIC}` asks for the classic driver, and the lean driver is the only driver since 2.4. An account named in `TEHAS_ALLOWED_LABELERS` takes `{CLASSIC}` off");
        }
        let label = self.label;
        let what = if self.off { "taken off" } else { "applied" };
        if label == CLASSIC {
            return format!("`{label}` was {what} by `{}`, an account that may not choose the driver in this factory, and the lean driver is the only driver since 2.4. An account named in `TEHAS_ALLOWED_LABELERS` takes `{CLASSIC}` off", self.who);
        }
        format!("`{label}` was {what} by `{}`, an account that may not choose the driver in this factory, and nothing starts on it. An account named in `TEHAS_ALLOWED_LABELERS` applies `{label}` again", self.who)
    }

    /// What a dry run logs in place of the refusal.
    fn dry_line(&self) -> String {
        if self.building {
            format!("{LEAN} asks for lean, which TEHAS_LEAN is off for")
        } else if self.both {
            format!("it carries both {LEAN} and {CLASSIC}; {CLASSIC} has been refused since 2.4")
        } else if self.record_classic {
            format!(
                "the approval on record names driver {classic}, which has been refused since 2.4",
                classic = tehas_core::driver::CLASSIC_WORD
            )
        } else if self.unknown_record {
            "the approval on record names a driver this tehas does not know".to_string()
        } else if self.classic {
            format!("{CLASSIC} asks for the classic driver, which has been refused since 2.4")
        } else {
            format!("{} is not an allowed account's", self.label)
        }
    }
}

/// What a poll does: its exit status, the lines it logs, the writes it makes,
/// in order, and the files it publishes.
#[derive(Clone, Debug, Default)]
pub struct Decision {
    pub exit: i32,
    pub log: Vec<String>,
    pub actions: Vec<Action>,
    /// live/dispatch.json, without its time. A dry run writes none. The keys
    /// and the hold's words are tehas-core's, so the readers of the file name
    /// them by the same type the writer does.
    pub report: Option<Report>,
    /// live/demand.json, without its time: Some(Unread) removes it. A dry
    /// run writes none.
    pub demand: Option<Demand>,
    /// The issues the demand left out only for the planning session open on
    /// each, and when each began to wait: a poll that ends one of those
    /// sessions counts it again (`demand_after`).
    pub demand_planning: Vec<(u64, String)>,
    /// The issues whose cycle starts, in order.
    pub picked: Vec<u64>,
    /// Facts the snapshot lacked that this decision needed. When any is
    /// named, the caller reads them and decides again.
    pub needs: Vec<&'static str>,
    /// Past the bot's checks: the poll's end runs tidy from here on.
    pub tidy: bool,
    /// A pause holds the factory: the poll's finish step waits with it.
    pub paused: bool,
    /// The bot's login, which the poll's writes name.
    pub bot: String,
    /// The poll's steps in order: its lines, its actions, and where it sweeps
    /// the unused locks (after its clean-up) and publishes its report (at
    /// rule 3), as the bash does them there.
    pub plan: Vec<PlanStep>,
    /// What the poll decided of each issue it could start, and the holds
    /// between issues it read: state/starts.json, without its time. A dry run
    /// writes none.
    pub starts: tehas_core::starts::Record,
    /// The issues this poll could not read: nothing of them is started,
    /// stopped, removed, finished or written to, the finish steps' included.
    pub unread: Vec<u64>,
    /// Issues a read of which failed during the decision: `decide_held` holds
    /// them and decides again.
    pub unread_found: Vec<HeldIssue>,
    /// Work this decision would begin now on an approval given at a time,
    /// by issue, where a hold comment nobody read yet could have ended that
    /// approval. When any is named, the caller reads and decides again; a
    /// decision that names one is not the poll's.
    pub hold_asks: Vec<HoldAsk>,
    /// The issues that asked for a plan or a start, in the order this
    /// decision took them, the epic of each before it.
    pub hold_order: Vec<u64>,
}

/// An issue held for a read that failed during the decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldIssue {
    pub issue: u64,
    /// The line of why.
    pub why: String,
    pub fault: Fault,
}

/// Whose a failed read is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The site answered and the answer could not be read: the one item's.
    Item,
    /// Any other failure, which may be the site's.
    Site,
}

impl Decision {
    /// Whether the poll applies the action at `i`. A decision that ended in
    /// an error applies only the ending actions that carry a reason read
    /// this poll: nothing starts, and nothing is written to the code host.
    pub fn may_apply(&self, i: usize) -> bool {
        self.exit == 0 || self.actions.get(i).is_some_and(Action::ends_with_reason)
    }
}

/// The most issues one poll holds for a read the site may have failed
/// (`Fault::Site`). Past it the failure is no longer one issue's, and the
/// poll ends. An answer that could not be read holds its item uncounted.
pub const HELD_MAX: usize = 5;

/// `decide`, holding each issue a read of which failed during the decision
/// and deciding again, as a poll reads what a decision needs and decides
/// again. `held` keeps the issues held so far across the poll's decisions.
/// Past `HELD_MAX` issues the decision that found one more stands, and it
/// ends the poll.
pub fn decide_held(
    s: &Snapshot,
    c: &Settings,
    credits: &Credits,
    dry: bool,
    held: &mut Vec<HeldIssue>,
) -> Decision {
    let mut s = s.clone();
    loop {
        for h in held.iter() {
            s.known.insert(h.issue, known::Known::Unread(h.why.clone()));
        }
        let d = decide(&s, c, credits, dry);
        let found: Vec<HeldIssue> = d
            .unread_found
            .iter()
            .filter(|f| !held.iter().any(|h| h.issue == f.issue))
            .cloned()
            .collect();
        let of_site = (held.iter().chain(&found))
            .filter(|h| h.fault == Fault::Site)
            .count();
        if found.is_empty() || of_site > HELD_MAX {
            return d;
        }
        held.extend(found);
    }
}

/// One step of a poll's plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanStep {
    /// Log the line at this index of `log`.
    Say(usize),
    /// Apply the action at this index of `actions`.
    Act(usize),
    SweepLocks,
    Report,
}

/// live/demand.json, without its time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Demand {
    /// A read the count needs failed: the file is removed.
    Unread,
    Counted(DemandCount),
}

/// The open issues that would start with room.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DemandCount {
    pub waiting: u64,
    /// When the oldest was accepted.
    pub oldest: Option<String>,
    /// Why the image holds every refresh.
    pub refresh_hold: Option<String>,
    /// The issues held only by a blocked label (`label_alone`).
    pub label_alone: Vec<u64>,
}

/// The file's keys: Null for Unread, and a key left out when it is empty.
impl From<&Demand> for Value {
    fn from(d: &Demand) -> Self {
        let Demand::Counted(c) = d else {
            return Value::Null;
        };
        let mut m = Map::new();
        m.insert("waiting".into(), json!(c.waiting));
        if let Some(o) = &c.oldest {
            m.insert("oldest".into(), json!(o));
        }
        if let Some(h) = &c.refresh_hold {
            m.insert("refreshHold".into(), json!(h));
        }
        if !c.label_alone.is_empty() {
            m.insert("labelAlone".into(), json!(c.label_alone));
        }
        Value::Object(m)
    }
}

/// The demand a poll wrote, with the issues it left out for a planning
/// session counted once the poll ended that session, as the next poll would
/// count them. None when it ended none of them: the file stays as it is.
pub fn demand_after(demand: &Demand, planning: &[(u64, String)], ended: &[u64]) -> Option<Demand> {
    let freed: Vec<&str> = planning
        .iter()
        .filter(|(n, _)| ended.contains(n))
        .map(|(_, at)| at.as_str())
        .collect();
    if freed.is_empty() {
        return None;
    }
    let Demand::Counted(c) = demand else {
        return None;
    };
    let mut c = c.clone();
    let mut oldest = c.oldest.take().unwrap_or_default();
    for at in &freed {
        if !at.is_empty() && (oldest.is_empty() || *at < oldest.as_str()) {
            oldest = at.to_string();
        }
    }
    c.waiting += freed.len() as u64;
    c.oldest = (!oldest.is_empty()).then_some(oldest);
    Some(Demand::Counted(c))
}

/// The poll ends here with this exit status.
struct End(i32);
type Step<T = ()> = Result<T, End>;

struct Start {
    starter: String,
    verb: String,
    how: String,
    given_at: String,
    given_how: String,
    remove: Vec<String>,
    /// What a start of its kind adds to the action: the comment of a retry
    /// tick, the pull request of a refresh.
    extra: StartExtra,
}

/// The person's approval of an epic, as `epic_stands` reads it.
enum EpicStands {
    No,
    Unread,
    /// The label is on by the history and the epic does not carry it.
    Off,
    /// Who gave it, and when.
    By(String, String),
}

/// What an issue's epic says of the millwright's label on the issue, under
/// TEHAS_MILLWRIGHT_EPICS.
enum EpicPart {
    /// No epic a person made ready stands over it.
    None,
    /// This epic of it could not be read this poll, so nothing is decided.
    Unread(u64),
    /// This one does not carry the label that its history has on.
    Off(u64),
    /// One stands, and whether the issue's own label was taken off since could
    /// not be read: why, and the label stays.
    Waits(String),
    /// One stands, and who changed the issue's text is not known: said, and
    /// the label stays.
    Unjudged,
    /// One stands, and the issue may not run on it: why.
    Refused(String),
    /// It stands: the person's approval of the epic.
    Granted(EpicGrant),
}

/// What an issue is told of a text by an account that does not count as the
/// login it gives: the reason is for the host's log alone.
const NOT_SETTLED: &str = "who wrote or changed its text could not be settled; the log of the host says why and what to do";

/// Whether a title and a text are what an approval covered.
#[derive(Clone, Copy, PartialEq)]
enum Since {
    Same,
    Changed,
    /// The edit history was not given whole: it approves nothing, and no
    /// label, record or request goes on it.
    Unjudged,
}

#[derive(Clone)]
struct EpicGrant {
    by: String,
    at: String,
    epic: u64,
}

/// The labels that keep the millwright from starting an issue on no
/// approval of the issue itself.
const MILLWRIGHT_HELD: [&str; 3] = [
    IMPROVEMENT,
    "needs-human-attention",
    "tehas:millwright-escalated",
];

/// The words of a ready issue an order with `--only` leaves out.
const NOT_IN_ORDER: &str = "not in the start order (--only)";

struct Poll<'a> {
    s: &'a Snapshot,
    c: &'a Settings,
    /// Who credits each approval, judged from the ports' reads.
    credits: &'a Credits,
    dry: bool,
    d: Decision,
    work_refused: Vec<u64>,
    starts: Vec<(u64, Start)>,
    /// image_ok's answer, asked once a poll: the hold, empty for none.
    image_hold: Option<String>,
    /// The finished cycles this poll stops: their slots are free.
    stopped: Vec<u64>,
    /// The bot's login, once the poll has read it.
    bot: String,
    /// "hold refreshes" was said this poll.
    refresh_said: bool,
    /// The requests the demand tells as waiting, each with its words.
    refresh_waits: Vec<(u64, String)>,
    /// The hold of a host whose sandbox cannot push, empty when it can: the one
    /// line said as the hold of the poll while the fault stands on record.
    push_hold: String,
    /// The issue whose planning turn is still running, and the sessions
    /// this poll closed.
    plan_busy: Option<u64>,
    plan_closed: Vec<u64>,
    /// Where rules 6 and 7 began, as the line and the action, once they did.
    cand_from: Option<(usize, usize)>,
    /// The issues of rule 7's order, refreshes left out, and those of them the
    /// rules came to before the room ran out.
    cand_order: Vec<u64>,
    cand_seen: Vec<u64>,
    /// The poll has no room for a new cycle, and the hold that says so.
    no_room: bool,
    room_hold: String,
    /// The issues whose text could not be read, said once a poll.
    text_unread: Vec<u64>,
    /// The refused approval comments this poll answers.
    comment_answers: Vec<CommentAnswer>,
    /// The comments that do not count for their account, and whether the issue
    /// waits for what one would have given.
    uncounted: Vec<(Held, Waits)>,
    /// The issues that wait for a ticket this factory cannot see.
    unseen: Vec<Held>,
}

/// The reply to an approval comment that approves nothing: the refusal, the
/// key state/approval/<n>.said keeps of it, and the words.
struct CommentAnswer {
    issue: u64,
    why: Refused,
    key: String,
    say: String,
}

/// Whether an issue waits for what a comment that does not count would have
/// given, the one its line says last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Waits {
    No,
    Yes,
    /// This comment is what holds it.
    OnIt,
}

/// The decisions of one poll, a dry run when `dry`.
pub fn decide(s: &Snapshot, c: &Settings, credits: &Credits, dry: bool) -> Decision {
    let mut p = Poll::new(s, c, credits, dry);
    p.d.exit = match p.run() {
        Ok(()) => 0,
        Err(End(rc)) => rc,
    };
    p.report_unseen();
    p.report_uncounted();
    p.d.starts = p.starts_record();
    p.d.unread = p.unread_all();
    p.net();
    p.d
}

/// The label vocabulary of a cycle: a label is present when an issue's own
/// list holds it exactly.
pub(crate) fn has(labels: &[String], l: &str) -> bool {
    labels.iter().any(|x| x == l)
}

/// The line that ends a poll on a failed read of issue `n`, one form for
/// every step: `step` says what the read was for.
fn issue_unread(n: u64, step: &str) -> String {
    format!("ERROR: the issue #{n} could not be read {step}")
}

fn or_unknown(who: &str) -> &str {
    if who.is_empty() {
        UNKNOWN_ACTOR
    } else {
        who
    }
}

impl<'a> Poll<'a> {
    fn new(s: &'a Snapshot, c: &'a Settings, credits: &'a Credits, dry: bool) -> Poll<'a> {
        Poll {
            s,
            c,
            credits,
            dry,
            d: Decision::default(),
            work_refused: Vec::new(),
            starts: Vec::new(),
            image_hold: None,
            stopped: Vec::new(),
            bot: String::new(),
            refresh_said: false,
            refresh_waits: Vec::new(),
            push_hold: String::new(),
            plan_busy: None,
            plan_closed: Vec::new(),
            cand_from: None,
            cand_order: Vec::new(),
            cand_seen: Vec::new(),
            no_room: false,
            room_hold: String::new(),
            text_unread: Vec::new(),
            comment_answers: Vec::new(),
            uncounted: Vec::new(),
            unseen: Vec::new(),
        }
    }

    /// A poll of its own on the same reads, for a question about an issue this
    /// one does not come to: what it logs, does or needs is dropped with it.
    /// It asks nothing: with the image and the model not asked yet, no
    /// attachment holds an issue here.
    fn aside(&self) -> Poll<'a> {
        let mut p = Poll::new(self.s, self.c, self.credits, true);
        p.d.bot = self.d.bot.clone();
        p.bot = self.bot.clone();
        p.stopped = self.stopped.clone();
        p.plan_closed = self.plan_closed.clone();
        p.image_hold = self.image_hold.clone();
        if self.s.images.is_none() {
            p.image_hold.get_or_insert_default();
        }
        p
    }

    fn log(&mut self, line: impl Into<String>) {
        self.d.plan.push(PlanStep::Say(self.d.log.len()));
        self.d.log.push(line.into());
    }

    /// The issue waits: its text as the site holds it could not be read.
    /// `line` says so, and only the first such line of an issue is logged.
    fn text_waits(&mut self, n: u64, line: Option<String>) {
        if !self.text_unread.contains(&n) {
            self.text_unread.push(n);
            self.log(line.unwrap_or_else(|| format!("wait #{n}: its text could not be read")));
        }
    }

    fn fail(&mut self, line: impl Into<String>, rc: i32) -> End {
        self.log(line);
        End(rc)
    }

    /// The end of a poll on a read the rules cannot use. The line names the
    /// read, and the line of the gh call it failed on when one failed: a read
    /// that is missing or that no gh call failed for blames no call.
    fn unreadable(&mut self, what: &str, call: Option<&str>) -> End {
        let line = match call {
            Some(l) => format!(
                "ERROR: unreadable {what}: {}",
                l.strip_prefix("ERROR: ").unwrap_or(l)
            ),
            None => format!("ERROR: unreadable {what}"),
        };
        self.fail(tehas_core::text::trim(&line), 1)
    }

    /// The end of a poll on comments of `n` that were not read.
    fn comments_unread(&mut self, n: u64) -> End {
        let issue = self.s.issues.get(&n);
        let call = issue.and_then(|i| i.comments_failed.clone());
        let fault = match issue.is_some_and(|i| i.comments_unread) {
            true => Fault::Item,
            false => Fault::Site,
        };
        let end = self.unreadable(&format!("comments of #{n}"), call.as_deref());
        self.held(n, end, fault)
    }

    /// The end of a poll on the body edit history of `n` that was not read:
    /// `n` is held, unless the question of several issues failed whole.
    fn edit_history_unread(&mut self, n: u64, h: &History) -> End {
        let end = self.unreadable(&format!("edit history of #{n}"), h.line());
        if h.whole() {
            return end;
        }
        let fault = if h.unread() { Fault::Item } else { Fault::Site };
        self.held(n, end, fault)
    }

    /// `end`, the end of a poll on a read of issue `n` that failed, with
    /// `n` found unread, its line the why: `decide_held` holds it and
    /// decides again.
    fn held(&mut self, n: u64, end: End, fault: Fault) -> End {
        let why = self.d.log.last().cloned().unwrap_or_default();
        let why = why.strip_prefix("ERROR: ").unwrap_or(&why).to_string();
        self.d.unread_found.push(HeldIssue {
            issue: n,
            why,
            fault,
        });
        end
    }

    /// An action, in its place among the poll's lines.
    fn act(&mut self, a: Action) {
        self.d.plan.push(PlanStep::Act(self.d.actions.len()));
        self.d.actions.push(a);
    }

    /// The line the poll logs when a label change fails: the flags it
    /// gave gh, as `--remove-label X --add-label Y`.
    fn label_fail(n: u64, remove: &[&str], add: &[&str]) -> String {
        let mut flags: Vec<String> = remove
            .iter()
            .map(|l| format!("--remove-label {l}"))
            .collect();
        flags.extend(add.iter().map(|l| format!("--add-label {l}")));
        format!("WARN: label change on #{n} failed: {}", flags.join(" "))
    }

    fn need(&mut self, what: &'static str) {
        if !self.d.needs.contains(&what) {
            self.d.needs.push(what);
        }
    }

    /// What this poll knows of issue `n`, for a step that ends something.
    fn known(&self, n: u64) -> known::Known {
        self.s
            .known
            .get(&n)
            .cloned()
            .unwrap_or(known::Known::Missing)
    }

    /// The view of issue `n` for a rule that spends what is owed of it: the
    /// page's, or, for an issue the page left out, that of an issue read
    /// closed by itself this poll, closed with no labels. None for one
    /// missing: nothing owed of it is spent. A loop skips an unread issue
    /// before it asks.
    fn owed_view(&self, n: u64) -> Option<View> {
        if let Some(v) = self.s.issues.get(&n).and_then(|i| i.view.clone()) {
            return Some(v);
        }
        match self.known(n) {
            known::Known::Closed(_) => Some(View::Read(ViewRead {
                state: Some("CLOSED".into()),
                labels: Vec::new(),
                title: None,
                body: None,
                raw: Raw::Missing,
            })),
            _ => None,
        }
    }

    /// The issue could not be read this poll.
    fn unread(&self, n: u64) -> bool {
        matches!(self.s.known.get(&n), Some(known::Known::Unread(_)))
    }

    fn unread_all(&self) -> Vec<u64> {
        self.s
            .known
            .iter()
            .filter(|(_, k)| matches!(k, known::Known::Unread(_)))
            .map(|(n, _)| *n)
            .collect()
    }

    /// How many unread issues count as awaiting their merge beside those
    /// `marked` so, which are counted once: those the host
    /// knows a cycle or a pull request of. One held for a read that failed
    /// during the decision has them in what the poll read of it.
    fn unread_awaiting(&self, marked: &[Listed]) -> usize {
        let started = |n: &u64| {
            let approval = self.s.issues.get(n).and_then(|i| i.approval.as_ref());
            matches!(approval, Some(Ok(Some(a))) if a.used_by.is_some())
        };
        self.unread_all()
            .iter()
            .filter(|n| !marked.iter().any(|i| i.number == Some(**n)))
            .filter(|n| {
                self.s.unread_ours.contains(n) || self.s.pulls_name.contains_key(n) || started(n)
            })
            .count()
    }

    /// Each unread issue, said once at the top of the clean-up.
    fn say_unread(&mut self) {
        let lines: Vec<String> = self
            .s
            .known
            .iter()
            .filter_map(|(n, k)| match k {
                known::Known::Unread(why) => Some(format!("skip #{n}: it could not be read this poll ({why}): nothing of it is started, stopped, removed, finished or written to")),
                _ => None,
            })
            .collect();
        for l in lines {
            self.log(l);
        }
    }

    /// The net: a decision that names an unread issue in an action is
    /// replaced by the end of the poll, with no action.
    fn net(&mut self) {
        let Some(n) = self
            .d
            .actions
            .iter()
            .filter_map(Action::issue)
            .find(|n| self.unread(*n))
        else {
            return;
        };
        self.d.actions.clear();
        self.d.plan.retain(|p| !matches!(p, PlanStep::Act(_)));
        self.d.picked.clear();
        self.log(format!("ERROR: the decision named #{n}, which could not be read this poll, so the poll acts on nothing"));
        self.d.exit = 1;
    }

    /// The cycles that hold their lock, less those this poll stops.
    fn live(&self) -> impl Iterator<Item = &(u64, String)> {
        self.s
            .running
            .iter()
            .filter(|(n, _)| !self.stopped.contains(n))
    }

    fn running(&self, n: u64) -> bool {
        self.live().any(|(r, _)| *r == n)
    }

    /// TEHAS_READ_ONLY (#608): a start of this host is on record for the
    /// issue, and the labels that would say so on GitHub were never written.
    /// Said in a dry run only, as each poll would say it again.
    fn read_only_ran(&mut self, n: u64) -> bool {
        if !self.c.read_only || !self.s.read_only_ran.contains(&n) {
            return false;
        }
        if self.dry {
            self.log(format!(
                "skip #{n}: read-only, and this host started it before: remove state/read-only/{n}.json to start it again"
            ));
        }
        true
    }

    /// Whether the newest event of `label` on `n` credits an approval. A
    /// label that grants nothing credits nothing.
    fn standing(&self, n: u64, label: &str) -> Credit {
        match GrantLabel::named(label) {
            Some(l) => self.credits.standing(n, l),
            None => Credit::Not(Refused::NotJudged),
        }
    }

    /// Whether the millwright applied `label` on `n`: its newest event is
    /// the millwright's application, which credits no person.
    fn millwright_applied(&self, n: u64, label: &str) -> bool {
        self.standing(n, label) == Credit::Not(Refused::Millwright)
    }

    /// When `label` was last applied to `n`, as credit reads its newest
    /// event; empty when that is not an application it can name.
    fn applied_at(&self, n: u64, label: &str) -> String {
        GrantLabel::named(label)
            .and_then(|l| self.credits.applier(n, l))
            .map(|(_, at)| tehas_core::time::iso(at))
            .unwrap_or_default()
    }

    /// The account a refusal of `label` on `n` names: who applied it, as
    /// credit reads it, or the newest event's account in `ev`.
    fn refused_by(&self, n: u64, label: &str, ev: &[Event]) -> String {
        GrantLabel::named(label)
            .and_then(|l| self.credits.applier(n, l))
            .map(|(who, _)| who)
            .unwrap_or_else(|| claimed(label_state(ev, label).actor()).to_string())
    }

    fn plan_open(&self, n: u64) -> bool {
        matches!(&self.s.plan_open, Ok(v) if v.contains(&n)) && !self.plan_closed.contains(&n)
    }

    /// An issue's label events, or the end of the poll with the issue
    /// found unread.
    fn events(&mut self, n: u64) -> Step<Vec<Event>> {
        self.events_of(n)
            .map_err(|end| self.held(n, end, Fault::Site))
    }

    /// A pull request's label events, None when they were not read.
    pub(super) fn change_events(&self, pr: u64) -> Option<Vec<Event>> {
        match self.s.issues.get(&pr).map(|i| &i.events) {
            Some(Events::Read(v)) => Some(v.clone()),
            _ => None,
        }
    }

    /// The label events of `n`, or the end of the poll.
    fn events_of(&mut self, n: u64) -> Step<Vec<Event>> {
        let e = self
            .s
            .issues
            .get(&n)
            .map(|i| i.events.clone())
            .unwrap_or(Events::Failed);
        match e {
            Events::Read(v) => Ok(v),
            Events::Failed => Err(self.fail(
                format!("ERROR: the label events of #{n} could not be read"),
                1,
            )),
            Events::Unreadable => {
                Err(self.fail(format!("ERROR: unreadable label events of #{n}"), 1))
            }
        }
    }

    fn list(&mut self, l: &Issues, what: &str) -> Step<Vec<Listed>> {
        match &l.0 {
            Some(v) => Ok(v.clone()),
            None => Err(self.fail(format!("ERROR: the list of {what} could not be read"), 1)),
        }
    }

    fn run(&mut self) -> Step {
        let pause = self.pause_flag();
        let s = self.s;
        let c = self.c;
        let Some(actual) = s.repo.clone() else {
            return Err(self.fail("ERROR: the name of the repository could not be read", 1));
        };
        if actual.to_lowercase() != c.repo.to_lowercase() {
            // The name is the site's: cut as the log cuts outside text.
            let actual = tehas_core::text::trim(or_unknown(&actual));
            return Err(self.fail(
                format!(
                    "ERROR: {} is now {actual} on the code host: set TEHAS_REPO in {}/instance.env and the checkout's origin",
                    c.repo, c.instance_dir
                ),
                1,
            ));
        }
        let bot = c.bot_login.clone();
        if bot.is_empty() {
            return Err(self.fail("ERROR: the bot's own login could not be read", 1));
        }
        if c.allowed(&bot) || c.allowed(crate::settings::account(&bot)) {
            return Err(self.fail(
                format!("ERROR: the bot account {bot} is in TEHAS_ALLOWED_LABELERS; the bot never authorises work"),
                78,
            ));
        }
        if let Some(t) = &c.improvement_type {
            match &s.issue_types {
                None => {
                    return Err(self.fail(
                        format!("ERROR: the issue types of {}'s owner could not be read", c.repo),
                        1,
                    ))
                }
                Some(types) if !types.contains(t) => {
                    return Err(self.fail(
                        format!("ERROR: TEHAS_ISSUE_TYPES maps improvement to {t}, which is no issue type of {}'s owner: name one in {}/instance.env, or leave improvement out for the tehas:improvement label", c.repo, c.instance_dir),
                        78,
                    ))
                }
                Some(_) => {}
            }
        }
        self.d.tidy = true;
        self.d.bot = bot.clone();
        if let Err((word, rc)) = &s.plan_open {
            let rc = if *rc == 1 { 1 } else { 78 };
            return Err(self.fail(
                format!(
                    "ERROR: the state store could not list the open planning sessions ({word})"
                ),
                rc,
            ));
        }
        if s.running_unlisted {
            return Err(self.fail(
                "ERROR: state/cycles could not be listed, so no cycle can be told to run or not: the poll acts on none",
                1,
            ));
        }
        self.bot = bot.clone();
        if !self.dry {
            let demand = self.demand();
            self.d.demand = Some(demand);
        }
        self.clean_up(&bot)?;
        self.d.plan.push(PlanStep::SweepLocks);
        // 1b. The pause switch ends the poll here.
        if let Some(h) = pause {
            self.d.paused = true;
            if self.dry {
                self.log(format!("paused: {h}"));
            }
            return Ok(());
        }
        self.epic_titles();
        let room = self.room()?;
        if room.want == 0 {
            self.no_room = true;
            self.room_hold = room.hold.clone();
        }
        self.refine_told();
        self.questions(&room, &bot)?;
        self.plan_new(&room)?;
        self.start_work(room)?;
        self.said_without_room();
        self.hold_cleared();
        Ok(())
    }

    fn start_work(&mut self, room: Room) -> Step {
        // With no room for new work, only a refresh may still have room.
        if room.want == 0 {
            if self.dry {
                self.log(room.hold.clone());
            }
            if room.want_all <= 0 || self.s.refresh_requests.is_empty() {
                return Ok(());
            }
        }
        self.outage(&room)?;
        self.candidates(room)
    }

    /// 1. The flag tehas pause writes: what holds this host, if anything.
    fn pause_flag(&mut self) -> Option<String> {
        match self.s.pause_flag.as_ref()? {
            PauseFlag::Held { at } => Some(format!(
                "the flag tehas pause wrote at {at} holds this host"
            )),
            PauseFlag::Unreadable => {
                let flag = tehas_core::home::Home::of_text(&self.c.home)
                    .state(tehas_core::home::State::Pause);
                self.log(format!(
                    "WARN: {} is not a pause flag: taking it as paused",
                    flag.display()
                ));
                Some("the pause flag is there and cannot be read".into())
            }
        }
    }

    /// report_demand: the open issues that would start with room, and when
    /// the oldest was accepted. A read that fails removes the file. An issue
    /// counts when rule 6 would start it on its approval (`credited_at`).
    /// The demand's own exclusions: a running cycle, or the running label,
    /// is the start it asked for; an open planning session holds it until it
    /// ends, when `demand_after` counts it again; and a label's history this
    /// poll could not read leaves the count unknown, not low. A
    /// `tehas:blocked` whose blockers are not all closed is no start yet, and
    /// `tehas:refine` holds one.
    fn demand(&mut self) -> Demand {
        let Some(list) = self.asking() else {
            return Demand::Unread;
        };
        // Asked before an unread issue ends the count: what a poll with no
        // room says of a refresh rests on the answer too.
        let requests = self.s.refresh_requests.clone();
        let mut held = String::new();
        if !requests.is_empty() {
            held = self.refresh_held().unwrap_or_default();
        }
        let (mut waiting, mut oldest) = (0, String::new());
        let mut counted: Vec<u64> = Vec::new();
        for i in list.iter().filter(|i| !has(&i.labels, "tehas:running")) {
            let Some(n) = i.number else { continue };
            if self.running(n) {
                continue;
            }
            let planning = self.plan_open(n);
            let ask = self.ask(n, &i.labels);
            // The host's approval is its own record, read with no event.
            if !matches!(ask, Ask::Host(_)) {
                match self.s.issues.get(&n).map(|x| &x.events) {
                    Some(Events::Read(_)) => {}
                    _ if planning => continue,
                    _ => return Demand::Unread,
                }
            }
            let Some(at) = self.credited_at(n, &ask) else {
                continue;
            };
            if has(&i.labels, REFINE)
                || (has(&i.labels, BLOCKED) && self.blocked_holds(n) != Some(false))
            {
                continue;
            }
            if planning {
                self.d.demand_planning.push((n, at));
                continue;
            }
            counted.push(n);
            waiting += 1;
            if !at.is_empty() && (oldest.is_empty() || at < oldest) {
                oldest = at;
            }
        }
        // A Retry ticked on a park waits as a ready issue does: rule 4 starts
        // it once there is room, so with no room it is demand (#1776).
        for (n, at) in self.retries_ticked() {
            if counted.contains(&n) {
                continue;
            }
            waiting += 1;
            if !at.is_empty() && (oldest.is_empty() || at < oldest) {
                oldest = at;
            }
        }
        // A refresh request waits as a ready issue does, unless the image holds
        // every refresh or its own approval ended. The hold is in the file,
        // and the log has it once.
        if !requests.is_empty() {
            if held.is_empty() {
                let mut waits = Vec::new();
                for n in requests {
                    if self.running(n) {
                        continue;
                    }
                    if let Some(why) = self.refresh_ended(n) {
                        waits.push((n, why));
                        continue;
                    }
                    let at = self
                        .s
                        .issues
                        .get(&n)
                        .and_then(|i| i.request.as_ref())
                        .map(|r| r.at.clone())
                        .unwrap_or_default();
                    if self.plan_open(n) {
                        self.d.demand_planning.push((n, at));
                        continue;
                    }
                    waiting += 1;
                    if !at.is_empty() && (oldest.is_empty() || at < oldest) {
                        oldest = at;
                    }
                }
                held = Self::refresh_waiting(&waits);
                self.refresh_waits = waits;
            }
            if held != self.s.refresh_held {
                if !held.is_empty() {
                    self.log(format!("hold refreshes: {held}"));
                }
                self.act(Action::RefreshHeld(held.clone()));
            }
            self.refresh_said = true;
        } else if !self.s.refresh_held.is_empty() {
            self.act(Action::RefreshHeld(String::new()));
        }
        Demand::Counted(DemandCount {
            waiting,
            oldest: (!oldest.is_empty()).then_some(oldest),
            refresh_hold: (!held.is_empty()).then_some(held),
            label_alone: self.label_alone(),
        })
    }

    /// The parked issues with a question on record where one allowed account
    /// ticked a Retry, and when: what rule 4 would start with room. An issue
    /// whose question or comments this poll did not read is left out.
    fn retries_ticked(&self) -> Vec<(u64, String)> {
        let Some(Some(list)) = &self.s.asking else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for i in list {
            let Some(n) = i.number else {
                continue;
            };
            let labels = &i.labels;
            if self.plan_open(n)
                || self.running(n)
                || has(labels, "tehas:running")
                || has(labels, "tehas:awaiting-merge")
                || !has(labels, "needs-human-attention")
            {
                continue;
            }
            let Some(Ok(q)) = self.s.issues.get(&n).and_then(|x| x.question.as_ref()) else {
                continue;
            };
            if q.kind != "park" {
                continue;
            }
            if let Some(Ok((_, at))) = self.retry_tick(n, Some(&q.id)) {
                out.push((n, at));
            }
        }
        out
    }

    /// The issues `tehas:blocked` holds by the label alone: rule 6 would wait
    /// on them with `LABEL_ALONE`, as `order_label` and `newest_marker` read
    /// them. An issue whose events or comments this poll did not read is left
    /// out: the rule ends the poll on such a read, so it is not reported as
    /// held. At most `LABEL_ALONE_MAX`, by number.
    fn label_alone(&self) -> Vec<u64> {
        let mut seen: Vec<u64> = Vec::new();
        let lists = [&self.s.ready.0, &self.s.blocked.0];
        for i in lists.into_iter().flatten().flatten() {
            let Some(n) = i.number else { continue };
            if !has(&i.labels, BLOCKED)
                || in_flow(&i.labels)
                || has(&i.labels, REFINE)
                || self.plan_open(n)
                || self.running(n)
                || seen.contains(&n)
            {
                continue;
            }
            let Some(issue) = self.s.issues.get(&n) else {
                continue;
            };
            let Events::Read(ev) = &issue.events else {
                continue;
            };
            if !self.order_stands(n, BLOCKED, &label_state(ev, BLOCKED)) {
                continue;
            }
            let Some(nodes) = issue.comments.as_ref().and_then(|c| c.listed()) else {
                continue;
            };
            if newest_marker(nodes, self.c).is_none() {
                seen.push(n);
            }
        }
        seen.sort_unstable();
        seen.truncate(LABEL_ALONE_MAX);
        seen
    }
}

impl<'a> Poll<'a> {
    /// Says once that an issue's `tehas:blocked` hold has cleared when it did
    /// not start this poll. Until the start takes the label off, the issue
    /// reads as held, and taking the label off by hand withdraws the start an
    /// allowed account asked for with it. A newer marker comment is a new hold,
    /// so its clearing is said again.
    fn hold_cleared(&mut self) {
        let mut cleared: Vec<u64> = Vec::new();
        let lists = [&self.s.ready.0, &self.s.blocked.0];
        for i in lists.into_iter().flatten().flatten() {
            let Some(n) = i.number else { continue };
            if !has(&i.labels, BLOCKED)
                || in_flow(&i.labels)
                || has(&i.labels, REFINE)
                || self.plan_open(n)
                || self.running(n)
                || self.d.picked.contains(&n)
                || cleared.contains(&n)
            {
                continue;
            }
            let Some(issue) = self.s.issues.get(&n) else {
                continue;
            };
            let Events::Read(ev) = &issue.events else {
                continue;
            };
            let state = label_state(ev, BLOCKED);
            if state.event() != "labeled" || !self.c.allowed(state.actor()) {
                continue;
            }
            let links = self.work(n).map_or(0, |w| w.blocked_by);
            let Some(nodes) = issue.comments.as_ref().and_then(|c| c.listed()) else {
                continue;
            };
            let Some(marker) = newest_marker(nodes, self.c) else {
                continue;
            };
            if links > 0 || !self.marker_hold(n, nodes).is_empty() {
                continue;
            }
            let at = |x: &Comment| x.created_text().unwrap_or_default().to_string();
            let since = at(marker);
            let said = nodes.iter().any(|x| {
                x.body_text().is_some_and(|b| b.contains(HOLD_CLEARED))
                    && tehas_core::accounts::factorys(x.author.claimed(), &self.c.bot_login)
                    && x.author.app != Some(false)
                    && at(x) >= since
            });
            if !said {
                cleared.push(n);
            }
        }
        for n in cleared {
            if self.dry {
                self.log(format!(
                    "would say on #{n}: its tehas:blocked hold has cleared"
                ));
                continue;
            }
            self.act(Action::Say {
                issue: n,
                say: "Every issue the `tehas:blocked` marker names is closed, so the hold has cleared. Tehas takes `tehas:blocked` off when the cycle starts. Leave it on until then: it is what asks for the start when `tehas:ready` is not on.".into(),
                markers: vec![tehas_ports::Marker::HoldCleared],
            });
        }
    }
}

/// What rules 2 and 3 leave for the candidates.
struct Room {
    want: i64,
    want_all: i64,
    /// The refresh lane's share of want_all, when there is a lane.
    want_refresh: Option<i64>,
    hold: String,
    /// slice_ok, limit_ok and limit_plan_ok: what holds a planning turn.
    slice_ok: bool,
    limit_ok: bool,
    limit_plan_ok: bool,
}

impl<'a> Poll<'a> {
    /// The ready list, read once a poll: the open issues labelled tehas:ready,
    /// and those labelled tehas:blocked in no other flow, by number.
    fn ready(&mut self) -> Step<Vec<Listed>> {
        self.list(&self.s.ready.clone(), "issues marked as ready")?;
        self.list(&self.s.blocked.clone(), "issues marked as blocked")?;
        if self.s.host_starts.is_none() {
            self.log(
                "WARN: the host's approvals could not be read from the state store: no issue starts on one this poll",
            );
        }
        Ok(self.asking().unwrap_or_default())
    }

    /// refresh_waits: a refresh request is on this host that waits for room,
    /// not for a person.
    fn refresh_waits(&self) -> bool {
        let requests = &self.s.refresh_requests;
        requests.iter().any(|n| self.refresh_ended(*n).is_none())
    }

    /// The approval `tehas start` recorded for `n` that waits for a start.
    fn host_start(&self, n: u64) -> Option<HostStart> {
        self.s
            .host_starts
            .as_ref()?
            .iter()
            .find(|h| h.issue == Some(n))
            .cloned()
    }

    /// host_ok: the host's approval binds the title and the text it was given
    /// on; a change since starts nothing until the host approves it again. It
    /// waits too while an approval of the issue that was taken off it stands
    /// ended, or while that could not be read. The time of the approval, or
    /// None.
    fn host_ok(&mut self, n: u64, h: &HostStart) -> Option<String> {
        let at = h.at.map(iso)?;
        match self.host_text(n, h) {
            HostText::Same => match self.credits.approval_kept(n) {
                Ok(()) => Some(at),
                Err(ended) => {
                    let why = ended_words(n, &(n, ended));
                    self.log(format!(
                        "skip #{n}: the host approved it at {at}, but {why}, and `tehas start {n} --clear` takes the host's back"
                    ));
                    None
                }
            },
            HostText::Unread => {
                self.text_waits(n, None);
                None
            }
            HostText::Changed => {
                self.log(format!(
                    "skip #{n}: its title or text changed since the host approved it at {at}; run `tehas start {n}` again to approve it"
                ));
                None
            }
        }
    }

    /// 2 and 3: the slots, the limit, the slice and the cap on unreviewed
    /// work, with the hold that keeps cycles back when one does.
    fn room(&mut self) -> Step<Room> {
        let s = self.s;
        let c = self.c;
        let count = self.live().count() as i64;
        let mut cycles = count;
        let mut lane: Option<i64> = None;
        let refreshing = self.live().filter(|(_, how)| how == "refresh").count() as i64;
        // The lane is kept only while a request waits or a refresh runs, so
        // the cycles keep every slot otherwise.
        if c.refresh_slots > 0 && (refreshing > 0 || self.refresh_waits()) {
            cycles = count - refreshing;
            lane = Some(self.lane_free());
        }
        let concurrency = c.concurrency;
        let free = concurrency - cycles;
        let limit_state = s.limit.state;
        let limit_cycles = s.limit.cycles;
        let limit_reason = s.limit.reason.clone();
        let limit_room: Option<i64> = match limit_state {
            LimitState::Ok => Some((limit_cycles - count).max(0)),
            LimitState::Expired | LimitState::Unreadable => Some(0),
            LimitState::None => None,
        };
        let limit_words = if limit_cycles == 1 {
            "1 cycle".to_string()
        } else {
            format!("{limit_cycles} cycles")
        };
        // The plan of the file, read the way the dispatcher's other reader of
        // it does: a boolean or the text of one.
        let limit_plan_off = s.limit.plan_off;
        let with_reason = |r: &str| {
            if r.is_empty() {
                String::new()
            } else {
                format!(": {r}")
            }
        };

        // The slice.
        let (mut room_mem, mut committed, mut slice_max) = (0u64, 0u64, 0u64);
        let mut slice_hold = String::new();
        let mut mem_why = String::new();
        let mut mem_note = String::new();
        let mut pressure = None;
        let mut ceiling_mb = 0;
        // The word of the slice's own reason, remembered for the arm that
        // answers with it later: the slice's text decides it, and only the
        // arms of `slice::room` name it.
        let mut slice_word = None;
        match s.slice.usable(&c.reserve, &c.slice_containers) {
            Ok(u) => {
                ceiling_mb = u.ceiling_mb;
                let r = s.slice.room(&u, &c.reserve, count as u64);
                room_mem = r.room;
                committed = r.committed;
                slice_max = r.max;
                mem_why = r.why;
                mem_note = r.note;
                pressure = r.pressure;
                match mem_why.as_str() {
                    "pressure" | "unreadable" | "full" => room_mem = 0,
                    _ => {
                        mem_why = if room_mem == 0 {
                            "room".into()
                        } else {
                            String::new()
                        }
                    }
                }
                slice_word = Why::parse(&mem_why);
            }
            Err(why) => slice_hold = format!("holding: {why}"),
        }
        let slice_ok = slice_hold.is_empty() && mem_why != "unreadable";
        let ceiling = slice_hold.is_empty().then_some(ceiling_mb);
        let limit_ok = !matches!(limit_state, LimitState::Expired | LimitState::Unreadable);
        let limit_plan_ok = limit_ok && !limit_plan_off;
        for line in s.endpoint_log.clone() {
            self.log(line);
        }
        let room_mem_i = room_mem as i64;
        let (mut hold, mut why) = (String::new(), None);
        let (mut want, mut want_all) = (0i64, 0i64);
        let mut want_refresh = None;
        let mut cut = "";
        let mut await_room: Option<i64> = None;
        let mut awaiting = 0i64;
        let disk_low = |p: &mut Self| -> Option<Option<u64>> {
            match s.disk_kb {
                Some(kb) => Some(kb),
                None => {
                    p.need("disk");
                    None
                }
            }
        };
        if !slice_hold.is_empty() {
            why = Some(Why::Slice);
            hold = slice_hold;
        } else if mem_why == "unreadable" {
            why = Some(Why::Unreadable);
            hold = format!(
                "holding: the slice's use could not be read{}",
                if mem_note.is_empty() {
                    String::new()
                } else {
                    format!(": {mem_note}")
                }
            );
        } else if !s.endpoint_hold.is_empty() {
            why = Some(Why::Resources);
            hold = s.endpoint_hold.clone();
        } else if let Some(Some(kb)) = disk_low(self)
            .filter(|kb| matches!(kb, Some(k) if *k < c.min_free_mb.saturating_mul(1024)))
        {
            why = Some(Why::Disk);
            hold = format!(
                "holding: {} free on the disk, under TEHAS_CYCLE_MIN_FREE={}: no cycle starts",
                gib(kb * 1024),
                c.min_free
            );
        } else if matches!(s.disk_kb, Some(None)) {
            why = Some(Why::Disk);
            hold = "holding: the free disk space could not be read: no cycle starts".into();
        } else if limit_state == LimitState::Expired {
            why = Some(Why::Limit);
            hold = format!(
                "holding: the limit expired at {}: nothing starts until it is set again or cleared",
                match &s.limit.until {
                    Until::At(t) => t.as_str(),
                    Until::Unset | Until::Other => "null",
                }
            );
        } else if limit_state == LimitState::Unreadable {
            why = Some(Why::Limit);
            hold = format!(
                "holding: the limit cannot be read: nothing starts until it is set again or cleared ({}/state/limit.json)",
                c.home
            );
        } else if matches!(limit_room, Some(r) if r <= 0) {
            why = Some(Why::Limit);
            // A drain is a limit of no cycles at once which no clock ends: it
            // stays until a person clears it, so the line names the command
            // that frees the factory. Another limit under its own ceiling is
            // no drain and keeps its words.
            let drained = count == 0 && self.drained();
            hold = format!(
                "holding: the limit allows {limit_words} at once and {count} {} running{}{}",
                if count == 1 { "is" } else { "are" },
                with_reason(&limit_reason),
                if drained {
                    "; tehas limit clear starts the factory"
                } else {
                    ""
                }
            );
        } else if let Some((word, line)) = self.no_new_cycle() {
            why = Some(word);
            hold = line;
            // Cycles start none. A refresh pushes too, so a sandbox that cannot
            // push holds its request as well. Beside the other hold the
            // refreshes keep what they would have been given without it: the
            // lane when the setting keeps one, else the slots of the cycle
            // ceiling, which is `None` at rule 6. The hold of the branch's
            // check is theirs too, and none starts before that check is read.
            match self.branch_check() {
                Some((_, held)) => {
                    hold = format!("{hold}; {}", held.trim_start_matches("holding: "));
                }
                None if word == Why::Lane || self.d.needs.contains(&"checks") => {}
                None => {
                    want_all = free + lane.unwrap_or(0);
                    if let Some(l) = limit_room {
                        want_all = want_all.min(l);
                    }
                    want_all = want_all.min(room_mem_i);
                    want_refresh = lane.map(|l| l.min(want_all));
                }
            }
        } else if let Some(word) = self.branch_check() {
            why = Some(word.0);
            hold = word.1;
        } else if free <= 0 {
            why = Some(Why::Count);
            hold = format!("holding: {cycles} cycles are running (limit {concurrency})");
            if let Some(lane) = lane {
                hold = format!(
                    "{hold}; the refresh lane has {lane} of {} free",
                    c.refresh_slots
                );
                want_all = lane;
                if let Some(l) = limit_room {
                    want_all = want_all.min(l);
                }
                want_all = want_all.min(room_mem_i);
                want_refresh = Some(want_all);
            }
        } else {
            want_all = free + lane.unwrap_or(0);
            if let Some(l) = limit_room {
                want_all = want_all.min(l);
            }
            want_all = want_all.min(room_mem_i);
            want_refresh = lane.map(|l| l.min(want_all));
            let Some(list) = s.awaiting.clone() else {
                self.need("awaiting");
                return Ok(Room {
                    want: 0,
                    want_all: 0,
                    want_refresh: None,
                    hold: String::new(),
                    slice_ok,
                    limit_ok,
                    limit_plan_ok,
                });
            };
            let marked = self.list(&list, "issues awaiting merge")?;
            awaiting = (marked.len() + self.unread_awaiting(&marked)) as i64;
            let room = c.max_awaiting - awaiting - count;
            await_room = Some(room);
            if room <= 0 {
                why = Some(Why::Awaiting);
                hold = if count == 0 {
                    format!(
                        "holding: {awaiting} issues await merge (limit {})",
                        c.max_awaiting
                    )
                } else {
                    format!(
                        "holding: {awaiting} issues await merge and {count} cycles are running (limit {})",
                        c.max_awaiting
                    )
                };
            } else if !mem_why.is_empty() {
                why = slice_word;
                hold = match why.map(|w| w.as_str()).unwrap_or("") {
                    "pressure" => format!(
                        "holding: tehas.slice is under memory pressure (full avg60 {})",
                        pressure.clone().unwrap_or_else(|| "unknown".into())
                    ),
                    "room" => format!(
                        "holding: tehas.slice has no room for another cycle ({} of {} promised, each cycle is given {})",
                        gib(committed),
                        gib(slice_max),
                        c.reserve
                    ),
                    _ => format!(
                        "holding: tehas.slice holds as many containers as their ceilings fit ({} of {ceiling_mb}m)",
                        slice_max / (ceiling_mb * 1_048_576)
                    ),
                };
            } else {
                want = free.min(room);
                cut = "awaiting";
                if let Some(l) = limit_room.filter(|l| *l < want) {
                    want = l;
                    cut = "limit";
                }
                if room_mem_i < want {
                    want = room_mem_i;
                    cut = "room";
                }
                if let Some(lane) = lane.filter(|lane| room_mem_i - lane < want) {
                    want = (room_mem_i - lane).max(0);
                    cut = "lane";
                }
                if want == 0 && cut == "lane" {
                    why = Some(Why::Lane);
                    hold = format!(
                        "holding: tehas.slice has room for {room_mem} more and the refresh lane keeps {}",
                        lane.unwrap_or(0)
                    );
                }
            }
        }
        // Fewer start than there are free slots and issues waiting.
        let mut short = false;
        if free > 0 && want < free {
            let waiting = self.count_waiting()?;
            short = waiting > want;
        }
        if short && want > 0 {
            why = Why::parse(cut);
            hold = match cut {
                "awaiting" => format!(
                    "holding: {want} of {free} free slots start: {awaiting} issues await merge and {count} cycles are running (limit {})",
                    c.max_awaiting
                ),
                "limit" => format!(
                    "holding: {want} of {free} free slots start: the limit allows {limit_words} at once{}",
                    with_reason(&limit_reason)
                ),
                "lane" => format!(
                    "holding: {want} of {free} free slots start: tehas.slice has room for {room_mem} more and the refresh lane keeps {}",
                    lane.unwrap_or(0)
                ),
                _ => format!(
                    "holding: {want} of {free} free slots start: tehas.slice has room for {want} more ({} of {} promised, each cycle is given {})",
                    gib(committed),
                    gib(slice_max),
                    c.reserve
                ),
            };
            if self.dry {
                self.log(hold.clone());
            }
        }
        if !self.dry {
            if why.is_some() {
                if why.map_or("", |w| w.as_str()) != s.last_why || short {
                    self.log(hold.clone());
                }
            } else if !s.last_why.is_empty() {
                self.log("released: cycles may start again");
            }
            self.d.report = Some(Report {
                why,
                hold: hold.clone(),
                count,
                room: room_mem,
                committed,
                max: slice_max,
                reserve: c.reserve.clone(),
                free,
                await_room,
                limit_room,
                refresh_room: lane,
                endpoint: (!s.endpoint.is_empty()).then(|| s.endpoint.clone()),
                held: Vec::new(),
                max_cycles: Some(concurrency),
                slice_containers: tehas_core::slice::num(&c.slice_containers),
                ceiling_mb: ceiling,
            });
            self.d.plan.push(PlanStep::Report);
        }
        Ok(Room {
            want,
            want_all,
            want_refresh,
            hold,
            slice_ok,
            limit_ok,
            limit_plan_ok,
        })
    }

    /// count_waiting: the ready issues that could start now, as far as this
    /// host knows without asking GitHub more.
    fn count_waiting(&mut self) -> Step<i64> {
        let ready = self.ready()?;
        Ok(ready
            .iter()
            .filter(|i| has(&i.labels, "tehas:ready"))
            .filter_map(|i| i.number)
            .filter(|n| !self.plan_open(*n) && !self.running(*n))
            .count() as i64)
    }

    /// The hold of the host's own push fault, and whether it holds the poll:
    /// while a sandbox that cannot push is on record the poll starts no cycle and
    /// no refresh, so every issue does not fail the same check in turn. The one line
    /// of the hold is left on `push_hold`, empty for no fault.
    ///
    /// A fault of any age holds the starts: past `host::PUSH_FAULT_HOLD` the poll
    /// has a push probe ask (`crate::poll`), whose pass takes the record off.
    ///
    /// The report's word for the hold is `lane`, not a word of its own: the
    /// readers outside the dispatcher (`console/ops/src/health.rs`,
    /// `console/mcp/`) know the thirteen words of `tehas_core::hold::Why`, and
    /// `lane` is the one of them already used for the host that keeps running
    /// while nothing new starts.
    fn push_fault(&mut self) -> bool {
        let Some(fault) = self.s.push_fault.as_ref() else {
            self.push_hold.clear();
            return false;
        };
        let who = if fault.login.is_empty() {
            String::new()
        } else {
            format!(" ({})", fault.login)
        };
        self.push_hold = format!("holding: the sandbox cannot push: {}{who}", fault.line);
        true
    }

    /// What holds new cycles, with the one word for its reason. The cycles
    /// that run and the planning turns are untouched by it.
    ///
    /// A sandbox that cannot push is `lane`, and holds the refreshes too, for
    /// they push as well. Open pull requests that could not be read are
    /// `unreadable`: one of them may already close a ready issue, and a list
    /// that was not read is never one with nothing on it. They hold new cycles
    /// alone, and the branch's check holds a refresh beside them as it does by
    /// itself.
    fn no_new_cycle(&mut self) -> Option<(Why, String)> {
        if self.push_fault() {
            return Some((Why::Lane, self.push_hold.clone()));
        }
        let why = self.s.pulls_unread.as_ref()?;
        Some((
            Why::Unreadable,
            format!("holding: the open pull requests could not be read ({why}): no cycle starts, since one of them may already close a ready issue"),
        ))
    }

    /// The hold of the branch's check, with the one word for its reason:
    /// `red` when TEHAS_BRANCH_CHECK names a check that failed on the
    /// branch's head commit, and `unknown-gate` when its runs finished and
    /// none of them says it passed. A check that cannot be read holds, as
    /// `red`, only where a red word stands for the commit. Anything else
    /// holds nothing, and says why it could not tell once.
    fn branch_check(&mut self) -> Option<(Why, String)> {
        let c = self.c;
        if c.branch_check.is_empty() {
            return None;
        }
        let state = match &self.s.checks {
            Some(check) => check.clone(),
            None => {
                self.need("checks");
                return None;
            }
        };
        let (name, branch) = (&c.branch_check, &c.branch);
        // Exhaustive: a new state is a compile error here, never a fall
        // through to the arm that starts cycles.
        let (red, note) = match state {
            Check::Red(sha) => (
                Some((
                    Why::Red,
                    format!("holding: {branch} is red at {}", short_of(&sha)),
                )),
                String::new(),
            ),
            Check::Done(_) => (None, String::new()),
            Check::Pending(sha) => (
                None,
                format!("the check {name} on {branch} at {sha} has not finished: cycles start"),
            ),
            Check::None => (
                None,
                format!("{branch} has no check named {name} on its head commit: cycles start"),
            ),
            // The runs finished and none says it passed: the poll does not
            // know what ended the gate, so nothing starts on it unsaid. The
            // note of the same words goes to state/branch-check, where the
            // manual sends a person for the branch's condition. The name is
            // quoted: an instance may set one with spaces in it.
            Check::Unknown(sha) => {
                let said = format!(
                    "the check {name:?} on {branch} at {sha} finished without saying it passed: cycles start"
                );
                // The hold's own word, not `red`: a person fixes a red gate on
                // the branch, and an outcome the poll cannot read by naming
                // the check that answers it. The hold itself is the same hold.
                (Some((Why::UnknownGate, format!("holding: {said}"))), said)
            }
            Check::Unreadable => (
                None,
                format!("the check {name} on {branch} could not be read: cycles start"),
            ),
            Check::StillRed(r) => {
                let why = if r.cut {
                    "the commit has more checks than tehas reads"
                } else {
                    "the last read failed"
                };
                let until = if r.tip {
                    format!(". It holds until {branch} has a new commit or the check can be read")
                } else {
                    format!(", and the head of {branch} could not be read either. It holds until one of the two can be read")
                };
                let hold = format!(
                    "holding: {branch} is red at {}: red when last read, at {}; not readable since: {why}{until}",
                    short_of(&r.head), r.at
                );
                (Some((Why::Red, hold)), String::new())
            }
        };
        if self.dry {
            if !note.is_empty() {
                self.log(note);
            }
        } else if self.s.branch_note != note {
            if !note.is_empty() {
                self.log(note.clone());
            }
            self.act(Action::BranchNote(note));
        }
        red
    }
}

impl<'a> Poll<'a> {
    /// deny_label: the label came from an account outside the list.
    fn deny(&mut self, verb: &str, n: u64, label: &str, who: &str) {
        self.log(format!(
            "{verb} #{n}: {label} was applied by '{}', not an allowed account",
            or_unknown(who)
        ));
    }

    /// order_label: tehas:blocked stands when an allowed account
    /// or the millwright applied it last and nobody took it off since.
    fn order_label(&mut self, n: u64, label: &str) -> Step<bool> {
        let ev = self.events(n)?;
        let state = label_state(&ev, label);
        if state.event() == "unlabeled" {
            self.log(format!(
                "ignore #{n}: {label} was taken off by '{}' since it was applied",
                or_unknown(state.actor())
            ));
            return Ok(false);
        }
        if self.order_stands(n, label, &state) {
            return Ok(true);
        }
        self.deny("ignore", n, label, state.actor());
        Ok(false)
    }

    /// Whether an order label's last event, as `order_label` reads it, lets
    /// the label stand: an application by an allowed account or the millwright,
    /// one of nobody, or one whose label the pins refuse. A refused pin starts
    /// nothing, but a hold that may not be a person's still holds, so a
    /// refused pin never lets an issue start sooner. So does one of an account
    /// that gives a listed login and does not count as it.
    fn order_stands(&self, n: u64, label: &str, state: &LabelState) -> bool {
        let by = claimed(state.actor());
        state.event() == "labeled"
            && (by == NOBODY
                || self.c.allowed(by)
                || self.c.is_millwright(by)
                || self.pin_refused(n, label))
    }

    /// Whether the pins or the repository's labels refuse the newest
    /// application of `label` on `n`.
    fn pin_refused(&self, n: u64, label: &str) -> bool {
        let Some(l) = GrantLabel::named(label) else {
            return false;
        };
        matches!(
            self.credits.last_application(n, l),
            Credit::Not(
                Refused::NoPin
                    | Refused::PinsUnreadable
                    | Refused::MarksUnread
                    | Refused::LabelGone
                    | Refused::LabelNotPinned
                    | Refused::PinChangedBetweenReads
                    | Refused::PinChangedAtBoard
                    | Refused::OtherLabel
            )
        )
    }

    /// driver: the driver of a start, read of who applied a driver label
    /// ([`driver_labels`]) and never of the label alone. With no label a
    /// start runs the default, whatever the last one ran, unless an account
    /// outside the list took an allowed account's choice off. The default is
    /// what `TEHAS_DRIVER` says; under lean an issue without a `pi-spec v1`
    /// block is held by `spec_ok` before a start asked for by a label
    /// (`default_driver`). With a label on, a start that rests on an earlier
    /// approval (`retry`) keeps the driver on that record, so a label added
    /// since changes nothing until a person approves a new start. With both on
    /// nothing starts: tehas does not guess.
    ///
    /// A start that would run lean while the lean feature is off starts
    /// nothing, as a stranger's choice does, and says why. A lean default
    /// with the feature off stops the poll before it gets here
    /// (`Settings::refused`).
    fn driver(&mut self, n: u64, labels: &[String], retry: bool) -> Step<Choice> {
        Ok(match self.chosen_driver(n, labels, retry)? {
            Choice::Run(Driver::Lean, _) if !self.c.lean => Choice::Stranger(Stranger::building()),
            c => c,
        })
    }

    fn chosen_driver(&mut self, n: u64, labels: &[String], retry: bool) -> Step<Choice> {
        let chosen = match self.label_choice(n, labels)? {
            None => return Ok(self.default_driver(n)),
            Some(Choice::Run(d, _)) => Choice::Run(d, By::Label),
            // `tehas:classic` starts nothing on its own. A tick or a refresh
            // follows the record of the start it stands on, and that record
            // answers: the standing label does not hold such a follow. With
            // no start on record, this one is the first, and the label is
            // refused with the line.
            Some(Choice::Stranger(s)) if s.classic && retry => {
                return self.follow_record(n, Choice::Stranger(Stranger::classic_asked()), true);
            }
            Some(c) => return Ok(c),
        };
        if !retry {
            return Ok(chosen);
        }
        self.follow_record(n, chosen, false)
    }

    /// follow_record: what a start that follows says, as the record of the
    /// start it follows answers. `first` is the choice for the case with no
    /// start on record to follow, and `under_classic` says the issue carries
    /// a standing `tehas:classic`: such a label is no choice of lean, so a
    /// default-chosen lean record keeps saying it was the default.
    fn follow_record(&mut self, n: u64, first: Choice, under_classic: bool) -> Step<Choice> {
        match self.s.issues.get(&n).and_then(|i| i.approval.clone()) {
            None => {
                self.need("approval");
                Ok(Choice::Wait)
            }
            Some(Err(())) => {
                self.log(format!("wait #{n}: its approval could not be read"));
                Ok(Choice::Wait)
            }
            // No start on record to follow: this one is the first.
            Some(Ok(None)) => Ok(first),
            // A record that names lean runs lean, and so does an old one that
            // names none. A record that names the old driver, or a word this
            // tehas does not know, is refused with the line: the record door
            // is closed too. A standing `tehas:lean` chose it; under
            // `tehas:classic` it is chosen as the record says.
            Some(Ok(Some(r))) if r.driver == Some(Driver::Lean) => Ok(Choice::Run(
                Driver::Lean,
                if r.driver_by_default && under_classic {
                    By::Default
                } else {
                    By::Label
                },
            )),
            Some(Ok(Some(r))) if r.names_classic => {
                Ok(Choice::Stranger(Stranger::record_classic()))
            }
            Some(Ok(Some(_))) => Ok(Choice::Stranger(Stranger::record_unknown())),
        }
    }

    /// label_choice: the choice of a driver label ([`driver_labels`]) as who
    /// applied it says, or a stranger's, or None when no label chooses and
    /// the default does.
    fn label_choice(&mut self, n: u64, labels: &[String]) -> Step<Option<Choice>> {
        if has(labels, LEAN) && has(labels, CLASSIC) {
            return Ok(Some(Choice::Stranger(Stranger::both())));
        }
        let read = driver_labels();
        let stranger = |who: String, off: bool, label: &'static str| {
            Choice::Stranger(Stranger {
                who,
                off,
                label,
                both: false,
                building: false,
                classic: false,
                record_classic: false,
                unknown_record: false,
            })
        };
        // A label the events say was taken off is off, though the issue's
        // labels still list it.
        let ev = if read.iter().any(|l| has(labels, l)) {
            self.events(n)?
        } else {
            Vec::new()
        };
        let on = |l: &str| has(labels, l) && label_state(&ev, l).event() != "unlabeled";
        let Some(label) = read.iter().copied().find(|l| on(l)) else {
            for l in read {
                if let Some(who) = self.taken_off(n, l) {
                    let again =
                        format!("; or a listed person puts `{l}` on and takes it off again");
                    self.uncounted_change(n, &format!("a removal of {l}"), &who, &again);
                    return Ok(Some(stranger(claimed(&who).to_string(), true, l)));
                }
            }
            return Ok(None);
        };
        // Only a refusal of the account is a stranger's choice: any other
        // is a read that fell short, and the choice waits for a whole one.
        // A start does not use a driver label up: it grants nothing.
        let standing = GrantLabel::named(label).map_or(Credit::Not(Refused::NotJudged), |l| {
            self.credits.driver_standing(n, l)
        });
        if let Credit::Not(why) = standing {
            let who = self.refused_by(n, label, &ev);
            if account_refusal(why, &who) {
                return Ok(Some(stranger(or_unknown(&who).to_string(), false, label)));
            }
            self.log(format!(
                "wait #{n}: {}, so {label} chooses no driver this poll",
                refusal_words(why)
            ));
            return Ok(Some(Choice::Wait));
        }
        // `tehas:classic` is kept as an inert name: it stays on the issue,
        // says why nothing starts, and no start runs on it. A record that
        // names the old driver is refused the same way, in `follow_record`.
        if label == CLASSIC {
            return Ok(Some(Choice::Stranger(Stranger::classic_asked())));
        }
        Ok(Some(Choice::Run(Driver::Lean, By::Label)))
    }

    /// default_driver: the driver of a start no label chose. Lean: the only
    /// driver a default can choose, whatever the setting's history. An issue
    /// whose text holds no `pi-spec v1` block is held by [`Poll::spec_ok`]
    /// before a start asked for by a label. A body that was not read chooses
    /// nothing: the start waits rather than run a driver nobody chose.
    fn default_driver(&mut self, n: u64) -> Choice {
        let Raw::Text(body) = self.text(n).raw else {
            let line = format!(
                "wait #{n}: its text could not be read, and TEHAS_DRIVER=lean chooses the driver by its {} block",
                text::SPEC_INFO
            );
            self.text_waits(n, Some(line));
            return Choice::Wait;
        };
        if text::has_spec(&body) {
            self.log(format!(
                "start #{n} on lean: TEHAS_DRIVER=lean and its text holds a {} block",
                text::SPEC_INFO
            ));
        }
        Choice::Run(Driver::Lean, By::Default)
    }

    /// The labels that ask for a start come off, and the issue says why once:
    /// `ask` with `tehas:blocked` when that is on too, which is what keeps the
    /// reason said once rather than twice on the next tick. `tehas:lean` is
    /// never in the list a caller gives: with it off the next `tehas:ready`
    /// would run classic in lean's place. `why` is the reason a person reads
    /// and `dry_line` what the log says in their place, so far.
    fn refuse_start(&mut self, n: u64, ask: &str, labels: &[String], why: &str, dry_line: &str) {
        // A start the host asked for has no label to take off: the line its
        // caller logged is the answer, and the approval waits.
        if ask == HOST {
            return;
        }
        let mut off = vec![ask];
        if ask != "tehas:blocked" && has(labels, "tehas:blocked") {
            off.push("tehas:blocked");
        }
        if self.dry {
            self.log(format!(
                "would take {} off #{n}: {dry_line}",
                off.join(" and ")
            ));
            return;
        }
        let names = format!("`{}`", off.join("` and `"));
        self.act(Action::Label(
            LabelChange::new(n, &off, Self::label_fail(n, &off, &[])).say(format!(
                "Tehas took {names} off this issue and started nothing: {why}"
            )),
        ));
    }

    /// spec_ok: the last hold of a lean start. The driver reads only the
    /// issue's `pi-spec v1` block, so an issue without one is asked for it
    /// here rather than started and declined by lean: nothing starts, the
    /// labels that asked for the cycle come off, and the reason is said once.
    /// `tehas:lean` stays on. Only a start that asks for a cycle comes here, so
    /// `ask` is the label that asked it and always sits on the issue. A tick,
    /// an outage retry and a refresh ask [`Poll::block_there`].
    fn spec_ok(&mut self, n: u64, ask: &str, labels: &[String]) -> Step<bool> {
        let body = match self.text(n).raw {
            Raw::Text(b) => b,
            Raw::Missing => {
                self.text_waits(n, None);
                return Ok(false);
            }
            Raw::Unreadable => {
                return Err(self.fail(format!("ERROR: the text of #{n} could not be read"), 1))
            }
        };
        if text::has_spec(&body) {
            return Ok(true);
        }
        let why = text::no_spec_said(ask);
        self.log(format!("skip #{n}: {why}"));
        self.refuse_start(
            n,
            ask,
            labels,
            &why,
            &format!("its text holds no {} block", text::SPEC_INFO),
        );
        Ok(false)
    }

    /// Whether the text of `n` has the block a lean start needs, for a start
    /// that goes on from an earlier one, or None while a read of it waits. The
    /// rule is [`Poll::spec_ok`]'s, and an approval that names no driver, given
    /// before 2.4, is held to it. Only a start that `follows` a record that
    /// names lean goes on as that record says.
    fn block_there(&mut self, n: u64, follows: bool) -> Option<bool> {
        if !self.raw_ok(n) {
            return None;
        }
        if self.text(n).raw.text().is_some_and(text::has_spec) {
            return Some(true);
        }
        if !follows {
            return Some(false);
        }
        match self.s.issues.get(&n).and_then(|i| i.approval.clone()) {
            None => {
                self.need("approval");
                None
            }
            Some(Err(())) => {
                self.log(format!("wait #{n}: its approval could not be read"));
                None
            }
            Some(Ok(record)) => Some(record.is_some_and(|r| r.names_lean)),
        }
    }

    /// taken_off: who took the driver label `label` off, when an allowed
    /// account's choice went and that account may not take it. An issue whose
    /// events were not read names nobody: each start reads them itself.
    fn taken_off(&self, n: u64, label: &str) -> Option<String> {
        let i = self.s.issues.get(&n)?;
        let Events::Read(ev) = &i.events else {
            return None;
        };
        let state = label_state(ev, label);
        // The application before the removal, which a standing credit no
        // longer names.
        let applied = GrantLabel::named(label)
            .is_some_and(|l| matches!(self.credits.last_application(n, l), Credit::Credited(_)));
        (state.event() == "unlabeled" && !self.c.allowed(state.actor()) && applied)
            .then(|| or_unknown(state.actor()).to_string())
    }

    /// lean_deny: the log line of a choice of driver that does not count.
    fn lean_deny(&mut self, n: u64, s: &Stranger) {
        if s.building {
            self.log(format!("skip #{n}: {LEAN} asks for the lean driver, which TEHAS_LEAN is off for; nothing starts until it comes off"));
        } else if s.both {
            self.log(format!("skip #{n}: it carries both {LEAN} and {CLASSIC}; {CLASSIC} has been refused since 2.4, so nothing starts until it comes off"));
        } else if s.record_classic {
            self.log(format!("skip #{n}: the approval on record names driver {classic}, which has been refused since 2.4; nothing starts until the approval is raised again", classic = tehas_core::driver::CLASSIC_WORD));
        } else if s.unknown_record {
            self.log(format!("skip #{n}: the approval on record names a driver this tehas does not know; nothing starts until the approval is raised again"));
        } else if s.classic {
            self.log(format!("skip #{n}: {CLASSIC} asks for the classic driver, which has been refused since 2.4; nothing starts until it comes off"));
        } else if s.off {
            let (who, label) = (&s.who, s.label);
            self.log(format!(
                "skip #{n}: {label} was taken off by '{who}', not an allowed account"
            ));
        } else {
            self.deny("skip", n, s.label, &s.who);
        }
    }

    /// lean_refused: the labels that ask for the start come off, so this is
    /// said once. The driver label stays, or the next tehas:ready would run
    /// the other driver.
    fn lean_refused(&mut self, n: u64, ask: &str, labels: &[String], s: &Stranger) {
        self.lean_deny(n, s);
        self.refuse_start(
            n,
            ask,
            labels,
            &format!("{}, then applies `{ask}`.", s.said()),
            &s.dry_line(),
        );
    }

    /// unchanged_since: the title and body are what the approval at `since`
    /// covered, changed since by nobody outside the list. The two reads of a
    /// change rank a missing time in opposite directions on purpose: an
    /// unstamped rename counts as after the approval and holds the start
    /// (`first_unallowed_rename`), and an unstamped edit is no edit at all
    /// (`edit_holds`). A change in the second of `since` is after it unless
    /// `approver` made it (`changed_after`).
    fn unchanged_since(
        &mut self,
        n: u64,
        since: &str,
        approver: &str,
        what: &str,
        again: &str,
    ) -> Step<bool> {
        let since = self.text_since(n, since, approver, what, again)?;
        if since == Since::Unjudged {
            self.unjudged(
                n,
                &format!("after {what}"),
                &format!("{again} to approve it"),
            );
        }
        Ok(since == Since::Same)
    }

    /// The line of an issue that waits, for who changed its text is not
    /// known, and what a person does then.
    fn unjudged(&mut self, n: u64, when: &str, out: &str) {
        self.log(format!(
            "skip #{n}: its text was changed by '{UNKNOWN_ACTOR}' {when}; {out}"
        ));
    }

    /// [`Self::unchanged_since`], with a text it could not judge told apart
    /// and not logged.
    fn text_since(
        &mut self,
        n: u64,
        since: &str,
        approver: &str,
        what: &str,
        again: &str,
    ) -> Step<Since> {
        let ev = self.events(n)?;
        let c = self.c;
        // The rename is asked first and answers first: it is the one change of
        // the two GitHub stamps least often.
        let stale = match first_unallowed_rename(&ev, since, approver, &|w| c.allowed(w)) {
            Some(who) => Some(who),
            None => {
                let Some(edit) = self.s.issues.get(&n).and_then(|i| i.edit.clone()) else {
                    let end = self.unreadable(&format!("edit record of #{n}"), None);
                    return Err(self.held(n, end, Fault::Site));
                };
                let held = edit_holds_of(&edit, since, approver, &|w| c.allowed(w));
                // A history the poll asked for and GitHub did not give holds
                // the issue, as an unread comment does.
                if held.is_some() && edit_history_unread_of(&edit, &|w| c.allowed(w)) {
                    return Err(self.edit_history_unread(n, &edit.history));
                }
                if held.is_some() && edit_history_unjudged_of(&edit, &|w| c.allowed(w)) {
                    return Ok(Since::Unjudged);
                }
                held
            }
        };
        if let Some(stale) = stale {
            self.log(format!(
                "skip #{n}: its text was changed by '{stale}' after {what}; {again} to approve it"
            ));
            self.uncounted_change(n, "an edit", &stale, &format!("; or {again}"));
            return Ok(Since::Changed);
        }
        Ok(Since::Same)
    }

    /// The comment approval, when the setting is on: the account and time
    /// of the newest comment that names the sum of the issue's title and
    /// text as written, with the id the start marks used, from this poll's
    /// credits.
    /// Wait when the comments or the marks of the used ones could not be
    /// read: the issue waits with its label on, and the log says so. No when
    /// no comment approves and the label is judged as any other: the setting
    /// off, the label itself crediting, no comment naming the sum, or a
    /// comment state holding it back. A state a person can answer is said
    /// once on the issue.
    fn comment_start(&mut self, n: u64) -> CommentStart {
        match self.by_comment(n) {
            ByComment::Go(c) => {
                CommentStart::Go(c.by().to_string(), when(&c), c.event_id().to_string())
            }
            // A read that failed decides nothing: the issue waits with its
            // label on, as a label whose events could not be read waits.
            ByComment::Wait(why) => {
                // One the poll has yet to ask what its author may do is a
                // hold only if the rest would start the issue now.
                if let Some(at) = self.credits.comment_in_doubt(n) {
                    if self.credits.holds_open(n, at) {
                        return CommentStart::Go(
                            String::new(),
                            tehas_core::time::iso(at),
                            String::new(),
                        );
                    }
                }
                self.comment_said(n, why, Waits::Yes);
                CommentStart::Wait
            }
            ByComment::No(Some(why)) => {
                // An ended comment is not said where the epic's approval
                // still stands: the issue may start on that one.
                let epic = self.c.millwright_epics
                    && self.millwright_applied(n, READY)
                    && self.epic_counts(n, true);
                if why != Refused::CommentTakenOff || !epic {
                    // What starts on the epic waits for no comment.
                    self.comment_said(n, why, if epic { Waits::No } else { Waits::Yes });
                } else if matches!(
                    self.s.issues.get(&n).map(|i| &i.approval),
                    Some(Some(Ok(Some(_))))
                ) {
                    // The epic starts an issue's first cycle alone.
                    self.log(format!("skip #{n}: {}", refusal_words(why)));
                }
                CommentStart::No
            }
            ByComment::No(None) => CommentStart::No,
        }
    }

    /// One line of the log for a comment that does not approve, none for a
    /// label refusal the label's own line says, and, where
    /// a person's next step answers it, a comment written once for the
    /// issue and the refusal: the reply state/approval/<n>.said says was
    /// told is told no again while that refusal stands. One that a new
    /// comment answers ends on the one line it must hold, `Start #<n> on
    /// <sum>` with the issue's own sum filled in: the author's account is
    /// what gates the start, not the sum. A dry run says the reply in its
    /// log and posts nothing.
    ///
    /// A comment that does not count for the listed account it names is said in
    /// the log and the report as any other (`uncounted`). Its reply is public
    /// and one for every such reason, under one key: it says neither which it
    /// is nor what heals it.
    fn comment_said(&mut self, n: u64, why: Refused, waits: Waits) {
        let doubted = why == Refused::CommentAuthor && self.approval_by(n).is_some();
        if let Some(who) = self.approval_by(n).filter(|_| doubted) {
            self.uncounted(n, "an approval comment", who, waits, ANEW);
        }
        let (key, ask) = match why {
            Refused::CommentAuthor if doubted => (
                "account",
                "Tehas will not start this issue on that approval comment: tehas could not tell that the account that wrote it is the one on its list. The person who runs this tehas sees why in `tehas status` or in the dispatcher's log. After that is settled, tehas takes this comment by itself while `{ready}` is on; put the label on again if tehas took it off. Write a new comment only if the title or the text has changed since, or if somebody else took the label off. It holds only the line at the end and nothing else. That line is for the title and the text as they were when tehas wrote this: if they have changed after it, work out its sum anew, as the manual says under \"Approving with a comment\". {line}",
            ),
            Refused::CommentEdited => (
                "edited",
                "An edited approval comment approves nothing, and tehas will not start this issue on one. The sum in the line at the end is of the issue's title and text as they stand now. A comment starts nothing while `{ready}` is off: put the label on again if tehas took it off. To approve with a comment, write a new comment that holds only this line and nothing else: {line}",
            ),
            Refused::CommentUsed => (
                "used",
                "Tehas started a cycle on this issue's approval comment already, and a used comment approves nothing again. The sum in the line at the end is of the issue's title and text as they stand now. A comment starts nothing while `{ready}` is off: put the label on again if tehas took it off. To start the issue again with a comment, write a new comment that holds only this line and nothing else: {line}",
            ),
            Refused::CommentAuthor => (
                "author",
                "Tehas will not start this issue on that approval comment: the account that wrote it may not approve. Only an account on the list of accounts that may approve can, and never the factory's bot or millwright. The sum in the line at the end is of the issue's title and text as they stand now. A comment starts nothing while `{ready}` is off: put the label on again if tehas took it off. To approve with a comment, an account on the list writes a new comment that holds only this line and nothing else: {line}",
            ),
            Refused::CommentTakenOff => (
                "taken-off",
                "Tehas will not start this issue on its approval comment: `{ready}` was taken off the issue after that comment, which ended the approval. To approve it again, an account named in `TEHAS_ALLOWED_LABELERS` applies `{ready}`.",
            ),
            Refused::CommentHeld => (
                "held",
                "Tehas will not start this issue on its approval comment: a comment that holds the issue came after it, which ended the approval. To approve it again, an account named in `TEHAS_ALLOWED_LABELERS` applies `{ready}`.",
            ),
            // A read of the comments that failed is said here alone. Any
            // other refusal is the label's, and the label's own line says it.
            Refused::CommentUnread
            | Refused::CommentMarkUnread
            | Refused::CommentCapped
            | Refused::HoldUnread => {
                self.log(format!("wait #{n}: {}", refusal_words(why)));
                return;
            }
            _ => return,
        };
        if !doubted {
            self.log(format!("skip #{n}: {}", refusal_words(why)));
        }
        // The sum of the text as written: with none read, there is no line
        // to give, and no reply.
        let Some(sum) = text::approval_sum(&self.text(n)) else {
            return;
        };
        let key = format!("approval-comment-{key}");
        let say = ask
            .replace("{ready}", READY)
            .replace("{line}", &format!("Start #{n} on {sum}"));
        // The record says the reply of this refusal was told already: the
        // poll does not say it again.
        let Some(told) = self.s.issues.get(&n).and_then(|i| i.approval_said.clone()) else {
            self.need("approval_said");
            return;
        };
        if told == key {
            return;
        }
        self.comment_tell(n, key.clone(), say.clone());
        self.comment_answers.push(CommentAnswer {
            issue: n,
            why,
            key,
            say,
        });
    }

    /// The author of `n`'s approval comment who names a listed login and does
    /// not count as it.
    fn approval_by(&self, n: u64) -> Option<&'a Account> {
        self.s.issues.get(&n).and_then(|i| i.approval_by.as_ref())
    }

    fn comment_tell(&mut self, n: u64, key: String, say: String) {
        if self.dry {
            self.log(format!("would say on #{n}: {say}"));
        } else {
            self.act(Action::ApprovalSaid { issue: n, key, say });
        }
    }

    /// What needs no room for a cycle: the issues the poll had no room to come
    /// to are asked aside, by the same checks in the same order. The refused
    /// approval comments a start would answer are answered, and a comment or a
    /// change that does not count for its account is said in the log and the
    /// report. Nothing starts by it and nothing more is read. A drained factory
    /// says nothing here, as it takes off no label then.
    fn said_without_room(&mut self) {
        if self.drained() || !self.d.needs.is_empty() {
            return;
        }
        let Some(ready) = self.asking() else {
            return;
        };
        let mut aside = self.aside();
        let (ranked, only) = aside.ranked(&ready);
        for i in &ready {
            let Some(n) = i.number else { continue };
            if self.cand_seen.contains(&n)
                || self.d.picked.contains(&n)
                || (only && !ranked.contains(&n))
                || self.unread(n)
            {
                continue;
            }
            // Only what it says is kept. A read that failed gives none.
            let _ = aside.start_of(n, &i.labels);
        }
        self.unseen.extend(aside.unseen);
        for (held, waits) in aside.uncounted {
            self.uncounted_held(held, waits);
        }
        for a in aside.comment_answers {
            if a.why != Refused::CommentAuthor || self.approval_by(a.issue).is_none() {
                self.log(format!("skip #{}: {}", a.issue, refusal_words(a.why)));
            }
            self.comment_tell(a.issue, a.key, a.say);
        }
    }

    /// The limit `tehas drain` sets: no cycle, no planning, and no end but
    /// the one a person gives it.
    fn drained(&self) -> bool {
        let l = &self.s.limit;
        l.state == LimitState::Ok && l.cycles == 0 && l.plan_off && l.until == Until::Unset
    }

    /// approval: who applied the label, and whether it approves the issue.
    /// Returns the account and time, or the login refused for not being
    /// allowed (empty for no account; `None` for every other refusal). A
    /// label the events say was taken off since approves nothing, though the
    /// issue's labels still list it: they may be older than the events.
    fn approval(&mut self, n: u64, label: &str) -> Step<Result<(String, String), Option<String>>> {
        let ev = self.events(n)?;
        if let LabelState::Unlabeled { actor, .. } = label_state(&ev, label) {
            self.log(format!(
                "skip #{n}: {label} was taken off by '{}' since it was applied",
                or_unknown(&actor)
            ));
            return Ok(Err(None));
        }
        let (who, at) = match self.standing(n, label) {
            Credit::Credited(c) => (c.by().to_string(), when(&c)),
            Credit::Not(why) => {
                let who = self.refused_by(n, label, &ev);
                if !account_refusal(why, &who) {
                    self.log(format!(
                        "skip #{n}: {label} grants nothing: {}",
                        refusal_words(why)
                    ));
                    if why == Refused::Transferred {
                        self.moved_off(n, label);
                    }
                    return Ok(Err(None));
                }
                // The millwright's labels are answered on the epic path alone.
                // The bot's own label is never the millwright's, whatever
                // the settings name.
                let granted = matches!(label, "tehas:ready" | "tehas:plan");
                if !granted || why != Refused::Millwright {
                    self.deny("skip", n, label, &who);
                }
                return Ok(Err(Some(who)));
            }
        };
        if self.unchanged_since(
            n,
            &at,
            &who,
            &format!("{who} applied {label}"),
            "apply the label again",
        )? {
            Ok(Ok((who, at)))
        } else {
            Ok(Err(None))
        }
    }

    /// The label of a moved issue comes off, and the issue says why once.
    /// Left on, it would read as a request for a cycle, and be refused at
    /// every poll. The poll asks no history for a move yet, so no label
    /// comes off this way today.
    fn moved_off(&mut self, n: u64, label: &str) {
        if self.dry {
            self.log(format!("would take {label} off #{n}"));
            return;
        }
        let why = refusal_words(Refused::Transferred);
        self.act(Action::Label(
            LabelChange::new(n, &[label], Self::label_fail(n, &[label], &[]))
                .say(format!("Tehas took `{label}` off this issue and started nothing: {why}. Read it as it stands now, and an account named in `TEHAS_ALLOWED_LABELERS` applies `{label}` again to approve it.")),
        ));
    }

    /// The bot applied `tehas:ready` here, and the issue has the record of a
    /// plan's start. Nothing more: `plan_start` judges what that is worth.
    fn planned(&self, n: u64) -> bool {
        matches!(self.standing(n, READY), Credit::Not(Refused::Factory)) && self.plan_recorded(n)
    }

    /// The issue has the record of a plan's start.
    fn plan_recorded(&self, n: u64) -> bool {
        self.s
            .issues
            .get(&n)
            .is_some_and(|i| i.plan_start.is_some())
    }

    /// plan_start: a tehas:ready from the bot never approves anything, except
    /// on the record the dispatcher left for this one issue when it wrote a
    /// plan with no open points. The start is the record's account's, so the
    /// account is held to everything its own label would be: the events still
    /// name it, the list still does and the text is what was written. That
    /// label must be the bot's one application since. Any other answer takes
    /// the label off and the record with it, so a person decides.
    fn plan_start(&mut self, n: u64, ask: &str) -> Step<Planned> {
        if ask != "tehas:ready" {
            return Ok(Planned::No);
        }
        self.events(n)?;
        if !self.planned(n) {
            return Ok(Planned::No);
        }
        let (who, at) = self
            .credits
            .applier(n, GrantLabel::Ready)
            .map(|(who, at)| (who, tehas_core::time::iso(at)))
            .unwrap_or_default();
        let (by, sum, event) = match self.s.issues[&n].plan_start.clone() {
            Some(PlanStart::Record { by, sum, event }) => (by, sum, event),
            _ => (String::new(), None, None),
        };
        let by = by.as_str();
        // The person's plan label, credited, by the account the record names.
        let credit = match self.credits.last_application(n, GrantLabel::Plan) {
            Credit::Credited(c) if !by.is_empty() && c.by() == by => Some(c),
            _ => None,
        };
        let Some(since) = credit else {
            return Ok(self.plan_refused(n, "no allowed person's `tehas:plan` is on record for it"));
        };
        // The record names the one application its start was kept on. A
        // record that names none, or another, starts nothing: one who
        // labelled again after the plan was written applies the ready
        // label themselves. The snapshot read the file as the poll read
        // it; the writer's edge reads it again before it writes.
        if event.as_deref() != Some(since.event_id()) {
            return Ok(self.plan_refused(
                n,
                "its record of the start names no application that stands",
            ));
        }
        if !self
            .credits
            .factory_sole_since(n, GrantLabel::Ready, &since)
        {
            return Ok(self.plan_refused(
                n,
                "`tehas:ready` was taken off or applied again since the plan was written",
            ));
        }
        // The bot's own write of the plan may share the label's second.
        match self.text_since(n, &at, &who, "the plan was written", "apply `tehas:ready`")? {
            Since::Same => {}
            Since::Changed => {
                return Ok(self.plan_taken_off(n, "its text was changed since the plan was written"))
            }
            Since::Unjudged => {
                let out = "to start it, a person takes the label off and applies it again";
                self.unjudged(n, "after the plan was written", out);
                return Ok(Planned::Refused);
            }
        }
        // The time cannot see a change made before the label went on.
        let t = self.text(n);
        let Some(raw) = t.raw.text() else {
            self.text_waits(n, None);
            return Ok(Planned::Refused);
        };
        let plan = text::plan_sum_of(t.title.as_deref().unwrap_or(""), raw);
        if sum.as_deref() != Some(plan.as_str()) {
            return Ok(self.plan_refused(n, "its title or text is not the plan tehas wrote"));
        }
        Ok(Planned::Go(by.to_string(), at, when(&since)))
    }

    fn plan_refused(&mut self, n: u64, why: &str) -> Planned {
        self.log(format!(
            "skip #{n}: tehas:ready from the bot starts nothing: {why}"
        ));
        self.plan_taken_off(n, why)
    }

    /// The bot's label and the record it stood on go, and the issue says why.
    fn plan_taken_off(&mut self, n: u64, why: &str) -> Planned {
        if self.dry {
            self.log(format!("would take tehas:ready off #{n}"));
        } else {
            self.act(Action::Label(
                LabelChange::new(n, &["tehas:ready"], Self::label_fail(n, &["tehas:ready"], &[]))
                    .say(format!("Tehas took `tehas:ready` off this issue and started nothing: {why}. Read it, and an account named in `TEHAS_ALLOWED_LABELERS` applies `tehas:ready` to build it.")),
            ));
            self.act(Action::PlanStartDrop(n));
        }
        Planned::Refused
    }

    /// clear_unauthorised: a label from an account outside the list comes off,
    /// and the issue says why once the label is off.
    fn clear_unauthorised(&mut self, n: u64, label: &str, by: &str) {
        if self.dry {
            self.log(format!(
                "would take {label} off #{n}: it was applied by '{by}'"
            ));
            return;
        }
        self.act(Action::Label(
            LabelChange::new(n, &[label], Self::label_fail(n, &[label], &[]))
                .log(format!("clear #{n}: {label} off, applied by '{by}' who may not authorise work here"))
                .say(format!("Tehas took `{label}` off this issue. It was applied by `{by}`, an account that may not authorise work in this factory, so nothing was started and the issue is not queued. To ask again, an account named in `TEHAS_ALLOWED_LABELERS` applies `{label}`.")),
        ));
    }

    /// links_ok: whether the issue's native blocked-by links let it start.
    /// An open blocker holds it, whatever label asks. A link only holds: once
    /// every blocker is closed the issue starts on its approval alone, as it
    /// would with no link, and a link never stands in for one. A forge answer
    /// without the field holds nothing, so the marked comment of `blocked_ok`
    /// is all that names blockers there.
    fn links_ok(&mut self, n: u64) -> bool {
        let (open, unseen) = self
            .work(n)
            .map_or((0, 0), |w| (w.blocked_by, w.blocked_unseen));
        if open == 0 {
            return true;
        }
        let unseen = self.waits_unseen(n, unseen);
        let count = if open == 1 {
            "1 blocker is open".to_string()
        } else {
            format!("{open} blockers are open")
        };
        self.log(format!(
            "wait #{n}: a blocked-by link holds it: {count}{unseen}"
        ));
        false
    }

    /// Keeps for the poll's report that `n` waits for `tickets` this factory
    /// cannot see, and gives the end of the line that says it, empty for none.
    fn waits_unseen(&mut self, n: u64, tickets: u64) -> String {
        let Some((text, clear)) = tehas_core::hold::unseen(tickets) else {
            return String::new();
        };
        let end = format!("; {text}; {clear}");
        self.unseen.push(Held {
            issue: n,
            why: HELD_UNSEEN,
            text,
            clear: clear.into(),
        });
        end
    }

    /// The issues that wait for a ticket this factory cannot see go into the
    /// poll's report, so `tehas status` says what no list of blockers shows.
    fn report_unseen(&mut self) {
        let mut waits = std::mem::take(&mut self.unseen);
        waits.retain(|h| !self.running(h.issue) && !self.d.picked.contains(&h.issue));
        let Some(r) = self.d.report.as_mut() else {
            return;
        };
        for h in waits {
            if !r.held.iter().any(|x| x.issue == h.issue) {
                r.held.push(h);
            }
        }
    }

    /// blocked_ok: whether tehas:blocked lets the issue start.
    fn blocked_ok(&mut self, n: u64) -> Step<bool> {
        if !self.order_label(n, "tehas:blocked")? {
            return Ok(true);
        }
        let Some(answer) = self.s.issues.get(&n).and_then(|i| i.comments.clone()) else {
            return Err(self.comments_unread(n));
        };
        let Some(nodes) = answer.listed() else {
            return Err(self.fail(format!("ERROR: unreadable comments of #{n}"), 1));
        };
        let why = self.marker_hold(n, nodes);
        if let Some(x) = newest_marker(nodes, self.c) {
            let who = [Some(&x.author), x.editor.as_ref()];
            if let Some(who) = who.into_iter().flatten().find(|a| a.doubt.is_some()) {
                let what = format!("a `{}` comment", GrantLabel::Blocked.name());
                self.uncounted(n, &what, who, Waits::Yes, ANEW);
            }
        }
        if why.is_empty() {
            return Ok(true);
        }
        self.log(format!("wait #{n}: tehas:blocked holds it: {why}"));
        Ok(false)
    }

    /// What the newest marker comment of `n` still holds it on, empty when
    /// every blocker it names is closed.
    fn marker_hold(&self, n: u64, nodes: &[Comment]) -> String {
        match newest_marker(nodes, self.c) {
            None => LABEL_ALONE.to_string(),
            Some(x) => {
                let editor = x.editor_login();
                let by = &x.author;
                if by.doubt.is_some() {
                    // Skipped, it would leave an older marker to decide, whose
                    // blockers may be closed.
                    format!("the newest comment that names its blockers was written by '{}', which does not count", by.login)
                } else if x.edited && editor != by.login {
                    format!("the newest comment that names its blockers was edited by '{editor}'")
                } else {
                    match blockers(x.body_text().unwrap_or("")) {
                        None => "the newest comment that names its blockers cannot be read".into(),
                        Some(list) => {
                            let states = &self.s.issues[&n].blockers;
                            let mut why = String::new();
                            for b in list {
                                match states.get(&b).map(String::as_str) {
                                    Some("CLOSED" | "MERGED") => {}
                                    Some("OPEN") => {
                                        why = format!("#{b} is open");
                                        break;
                                    }
                                    _ => {
                                        why = format!("the state of #{b} could not be read");
                                        break;
                                    }
                                }
                            }
                            why
                        }
                    }
                }
            }
        }
    }

    /// work_ok: the number is still an open issue.
    fn work_ok(&mut self, n: u64) -> Step<bool> {
        if self.work_refused.contains(&n) {
            return Ok(false);
        }
        let Some(w) = self.s.issues.get(&n).and_then(|i| i.work.clone()) else {
            return Err(self.fail(issue_unread(n, "to see that it is still open"), 1));
        };
        let kind = match w {
            Work::Unreadable => "unreadable",
            Work::Issue(w) if w.is_pull => "pr",
            Work::Issue(w) => match w.state.as_deref().unwrap_or("").to_lowercase().as_str() {
                "open" => "open",
                "closed" => "closed",
                _ => "unreadable",
            },
        };
        match kind {
            "open" => Ok(true),
            "pr" => {
                self.work_refused.push(n);
                self.log(format!(
                    "skip #{n}: it is a pull request, not an issue the factory works on"
                ));
                Ok(false)
            }
            "closed" => {
                self.work_refused.push(n);
                self.log(format!(
                    "skip #{n}: it is closed, and a closed issue is never taken"
                ));
                Ok(false)
            }
            _ => Err(self.fail(
                format!("ERROR: the adapter's answer for #{n} could not be read"),
                1,
            )),
        }
    }

    /// open_pr: the url of an open pull request that closes the issue. The
    /// first open one decides; one with no url is none.
    pub(super) fn open_pr(&mut self, n: u64) -> Step<Option<String>> {
        let Some(prs) = self.s.issues.get(&n).map(|i| i.prs.clone()) else {
            return Ok(None);
        };
        let Some(prs) = prs else {
            return Err(self.unreadable(&format!("pull requests of #{n}"), None));
        };
        Ok(prs
            .iter()
            .find(|p| p.open)
            .map(|p| p.url.clone())
            .filter(|u| !u.is_empty()))
    }

    /// The address of an open pull request that names the issue with a closing
    /// keyword in its body, whatever branch it targets. GitHub links a closing
    /// keyword only for a pull request into the default branch, so a stacked
    /// one reaches `open_pr` with nothing; the page's own read of the bodies
    /// is what holds its issue. The lowest number decides, so the line is the
    /// same on every poll while two of them name the issue.
    pub(super) fn named_pr(&self, n: u64) -> Option<String> {
        let pr = *self.s.pulls_name.get(&n)?.iter().min()?;
        // The site's own link for the pull request, carried onto the snapshot
        // by the read that named it: the same answer `open_pr` reads of
        // GitHub. Where a handle stood at the read, it answers here.
        if let Some(link) = self.s.pulls_link.get(&pr) {
            return Some(link.clone());
        }
        // Where no handle stood (no site, unserved) the address comes from
        // the repository the page answered, the way `open_pr` reads GitHub's
        // own url: no repository, no address, no hold.
        let repo = self.s.repo.as_deref().filter(|r| !r.is_empty())?;
        Some(format!("https://github.com/{repo}/pull/{pr}"))
    }

    /// The hold of an open pull request: `tehas:ready` (or whatever asked)
    /// comes off and the issue is told which pull request holds it. One line,
    /// whether GitHub linked the two or the pull request's body says so. The
    /// retry tick of a park has its own hold in `holds_on_pr_tick`, which
    /// takes the box off instead of a label and keeps the wording the same.
    fn holds_on_pr(&mut self, n: u64, ask: &str, url: &str) {
        self.log(format!(
            "skip #{n}: pull request {url} is open and closes it"
        ));
        if !self.dry && ask != HOST {
            self.act(Action::Label(
                LabelChange::new(n, &[ask], Self::label_fail(n, &[ask], &[]))
                    .say(format!("Tehas took `{ask}` off this issue and started nothing: {url} is open and closes it. Merge or close that pull request, then apply `tehas:ready` if work is still needed.")),
            ));
        }
    }

    /// The answer work_ok read for the issue, when it is an object.
    fn work(&self, n: u64) -> Option<&WorkIssue> {
        match self.s.issues.get(&n)?.work.as_ref()? {
            Work::Issue(w) => Some(w),
            Work::Unreadable => None,
        }
    }

    /// The text of the answer work_ok read, as the site holds it.
    fn work_raw(&self, n: u64) -> Raw {
        self.work(n).map(|w| w.raw.clone()).unwrap_or_default()
    }

    /// The edit record unchanged_since read, the text an approval binds.
    fn text(&self, n: u64) -> EditRecord {
        self.s
            .issues
            .get(&n)
            .and_then(|i| i.edit.clone())
            .unwrap_or_default()
    }

    /// epic_ok: an issue with open sub-issues is a plan, never started. Only
    /// the label that asked for the cycle comes off.
    fn epic_ok(&mut self, n: u64, ask: &str, labels: &[String]) -> bool {
        let sum = self.work(n).and_then(|w| w.sub_issues.as_ref());
        let (Some(total), Some(done)) =
            (sum.and_then(|s| s.total.f), sum.and_then(|s| s.completed.f))
        else {
            return true;
        };
        let open = total - done;
        if open <= 0.0 || open.fract() != 0.0 {
            return true;
        }
        let word = if open == 1.0 {
            "sub-issue"
        } else {
            "sub-issues"
        };
        let hidden = sum.map_or(0, |s| s.unseen);
        let unseen = self.waits_unseen(n, hidden);
        self.log(format!(
            "skip #{n}: it is an epic with {open} {word} open, and an epic is never started{unseen}"
        ));
        // A host start has no label of its own: a label that is only named
        // `host` stays on and is not talked about.
        if ask == HOST || !has(labels, ask) {
            return false;
        }
        if self.dry {
            self.log(format!("would take {ask} off #{n}: it is an epic"));
        } else {
            // Beside a sub-issue it cannot see the comment counts none.
            let has = if hidden > 0 {
                "open sub-issues".to_string()
            } else {
                format!("{open} {word} open")
            };
            let say = format!("Tehas took `{ask}` off this issue and started nothing. It has {has}, so it is an epic: a plan, not a change. An epic is never started. {}", self.epic_said(n, ask, open > hidden as f64, hidden > 0));
            self.act(Action::Label(
                LabelChange::new(n, &[ask], Self::label_fail(n, &[ask], &[])).say(say),
            ));
        }
        false
    }

    /// [`Poll::epic_next`], and what to do about the sub-issues this factory
    /// cannot see, if any are `hidden`: that alone when it can see none open.
    /// The comment gives no number of them; the log and the report do.
    fn epic_said(&self, n: u64, ask: &str, seen: bool, hidden: bool) -> String {
        let next = self.epic_next(n, ask);
        if !hidden {
            return next.to_string();
        }
        let waits = format!("It waits for tickets that this factory cannot see: somebody who can see them closes them or takes the links away, and then `{ask}` can be applied again.");
        if seen {
            format!("{next} {waits}")
        } else {
            waits
        }
    }

    /// What the comment on an epic's taken label says to do next: with
    /// TEHAS_MILLWRIGHT_EPICS and a person's tehas:ready, the millwright
    /// takes the sub-issues, unless the epic was opened again since.
    fn epic_next(&self, n: u64, ask: &str) -> &'static str {
        let since = match (
            self.s.issues.get(&n).map(|i| &i.events),
            self.standing(n, ask),
        ) {
            (Some(Events::Read(_)), Credit::Credited(c)) => Some(when(&c)),
            _ => None,
        };
        let millwright = self.c.millwright_epics && !self.c.millwright.is_empty();
        let since = since.filter(|_| ask == "tehas:ready" && millwright);
        if since.as_deref().is_some_and(|at| self.epic_reopened(n, at)) {
            "This issue was opened again after the label went on, so the label no longer approves its sub-issues for the millwright. Apply the label to this issue again, or to one of its sub-issues."
        } else if since.is_some() {
            "Its open sub-issues are approved for the millwright as their titles and texts stand at this approval: it applies `tehas:ready` to each one that is ready to build. It may plan the others, but a sub-issue written, changed or opened again after this approval starts only when a person applies `tehas:ready` to it, or to this issue again. To take that back, close this issue: opening it again does not bring the approval back. `needs-human-attention` on it holds its sub-issues only while it is on."
        } else {
            "Apply `tehas:ready` to one of its sub-issues instead."
        }
    }

    /// epic_stands: the person's tehas:ready on epic `p`, open with open
    /// sub-issues and without needs-human-attention. The poll's page has
    /// every open issue and names each one it could not read, so an epic
    /// that is in neither is closed.
    fn epic_stands(&self, p: u64) -> EpicStands {
        if self.unread(p) {
            return EpicStands::Unread;
        }
        let Some(i) = self.s.issues.get(&p) else {
            return EpicStands::No;
        };
        let w = match &i.work {
            Some(Work::Issue(w)) => w,
            Some(Work::Unreadable) => return EpicStands::Unread,
            None => return EpicStands::No,
        };
        if w.state.as_deref() != Some("open") {
            return EpicStands::No;
        }
        let counts = (w.sub_issues.as_ref()).and_then(|s| Some((s.total.u?, s.completed.u?)));
        if !counts.is_some_and(|(total, completed)| total > completed) {
            return EpicStands::No;
        }
        let Labels::Names(names) = &w.labels else {
            return EpicStands::Unread;
        };
        if has(names, ATTENTION) {
            return EpicStands::No;
        }
        // A history past what a read holds is cut at every poll: it approves
        // nothing, and waiting for it would never end.
        let read = matches!(i.events, Events::Read(_));
        match self.credits.standing_past_bot(p, GrantLabel::Ready) {
            Credit::Credited(c) if read => EpicStands::By(c.by().to_string(), when(&c)),
            Credit::Credited(_) | Credit::Not(Refused::HistoryUnread) => EpicStands::Unread,
            Credit::Not(Refused::OffUnexplained) => EpicStands::Off,
            Credit::Not(_) => EpicStands::No,
        }
    }

    /// epic_reopened: epic `p` was opened again since its approval at
    /// `since`. A person closes an epic to take the approval back, so whoever
    /// opens it again brings no approval back.
    fn epic_reopened(&self, p: u64, since: &str) -> bool {
        match self.s.issues.get(&p).map(|i| &i.events) {
            Some(Events::Read(ev)) => tehas_core::events::reopened_since(ev, since),
            _ => true,
        }
    }

    /// Whether no comment holds `n` against an approval given at `since`, for
    /// work that would begin now: what was not read yet is asked for, and the
    /// poll decides again once it is. A host no program manages reads no
    /// comments for it.
    fn unheld(&mut self, n: u64, since: i64) -> Result<(), Ended> {
        if !self.hold_counts(n) {
            return Ok(());
        }
        if self.credits.holds_open(n, since) {
            self.d.hold_asks.push(HoldAsk::own(n, since));
            return Ok(());
        }
        self.credits.unheld(n, since)
    }

    /// [`Poll::unheld`] for an approval at a time as the records write it.
    fn unheld_at(&mut self, n: u64, since: &str) -> Result<(), Ended> {
        let since = tehas_core::time::from_iso(since).ok_or(Ended::Unread(Refused::Unordered))?;
        self.unheld(n, since)
    }

    /// [`Credits::hold_on`], for a host whose hold comments count.
    fn hold_on(&self, n: u64, epic: Option<u64>, since: i64) -> Result<Option<(u64, i64)>, HeldBy> {
        if !self.hold_counts(n) {
            return Ok(None);
        }
        self.credits.hold_on(n, epic, since, self.c.managed)
    }

    /// [`Poll::hold_on`] for work that would begin now: what is still to ask is
    /// asked for, as [`Poll::unheld`] does.
    fn unheld_from(
        &mut self,
        n: u64,
        epic: Option<u64>,
        since: i64,
    ) -> Result<Option<(u64, i64)>, EndedOn> {
        match self.hold_on(n, epic, since) {
            Ok(anew) => {
                // Nothing holds it: which labels an epic outside the open work
                // carries is asked last of all.
                let own = self.credits.approved_since(n, since);
                let epic = epic.filter(|p| !own && self.credits.labels_open(*p));
                self.d.hold_asks.extend(epic.map(|p| HoldAsk {
                    issue: p,
                    since,
                    part: Some(n),
                    labels: true,
                }));
                Ok(anew)
            }
            Err(HeldBy::Ended(ended)) => Err(ended),
            Err(HeldBy::Open(on)) => {
                self.d.hold_asks.push(HoldAsk {
                    issue: on,
                    since,
                    part: Some(n).filter(|n| *n != on),
                    labels: false,
                });
                Ok(None)
            }
        }
    }

    /// [`Poll::unheld_from`] for the approval of `epic` itself, at a time as
    /// the records write it.
    fn epic_unheld(&mut self, n: u64, epic: u64, at: &str) -> Result<(), EndedOn> {
        let since = tehas_core::time::from_iso(at);
        let since = since.ok_or((n, Ended::Unread(Refused::Unordered)))?;
        self.unheld_from(n, Some(epic), since).map(drop)
    }

    /// Whether no comment holds what a cycle of `n` rests on, for work that
    /// would begin now.
    fn root_unheld(&mut self, n: u64, root: &Base) -> Result<(), Over> {
        let (epic, since) = self.root_from(n, root)?;
        let anew = self.unheld_from(n, epic, since);
        self.still_covers(n, anew)
    }

    /// The same as far as this poll read it: None while it is still to ask.
    fn known_hold_of(&self, n: u64, root: &Base) -> Option<Over> {
        let held = self.root_from(n, root).and_then(|(epic, since)| {
            let anew = match self.hold_on(n, epic, since) {
                Err(HeldBy::Open(_)) => Ok(None),
                Err(HeldBy::Ended(ended)) => Err(ended),
                Ok(anew) => Ok(anew),
            };
            self.still_covers(n, anew)
        });
        held.err()
    }

    /// The issues that asked for work, in their order, for the bounds of the
    /// reads for a hold: an epic comes right before the first of its parts,
    /// so a poll that begins at another place still takes both.
    fn hold_order(&mut self, issues: impl Iterator<Item = u64>) {
        for n in issues {
            let epic = self.parent(n).filter(|p| !self.d.hold_order.contains(p));
            self.d.hold_order.extend(epic);
            self.d.hold_order.push(n);
        }
    }

    /// The epic the approval `root` came from, none for `n`'s own, and when.
    fn root_from(&self, n: u64, root: &Base) -> Result<(Option<u64>, i64), Over> {
        let unread = || Over::Ended(n, Ended::Unread(Refused::Unordered));
        let since = tehas_core::time::from_iso(&root.at).ok_or_else(unread)?;
        let own = root.blocked_start.is_some();
        let from = if own {
            Some(n)
        } else {
            self.given_on(n, root.event.as_deref())
        };
        Ok((from.filter(|p| *p != n), since))
    }

    /// Whether an allowed account's own `tehas:ready` credits `n` now, which
    /// is past every hold.
    fn own_ready(&self, n: u64) -> bool {
        let ready = self.credits.standing(n, GrantLabel::Ready);
        matches!(ready, Credit::Credited(_))
    }

    /// Whether a hold comment on `n` counts on this host.
    fn hold_counts(&self, n: u64) -> bool {
        self.c.managed || self.credits.holds_asked(n)
    }

    /// Whether a comment holds `n` against the approval of its `epic` at
    /// `since`, as far as this poll read them.
    fn epic_known_held(&self, n: u64, epic: u64, since: &str) -> bool {
        let since = tehas_core::time::from_iso(since);
        since.is_some_and(|at| matches!(self.hold_on(n, Some(epic), at), Err(HeldBy::Ended(_))))
    }

    /// Whether an approval of `n` at `since` that is not its own label now, such
    /// as its epic's, still stands for `n`.
    fn epic_outlasts(&self, n: u64, since: &str) -> Result<(), Ended> {
        let since = tehas_core::time::from_iso(since).ok_or(Ended::Unread(Refused::Unordered))?;
        self.credits.outlasts(n, since)
    }

    /// Whether the approval `root` a cycle rests on still stands for `n`:
    /// where a person gave it with their own `tehas:blocked`, with the start
    /// on it, and where it came from an epic, by the epic's label too. An epic
    /// that was approved anew covers the issue as it stood then.
    fn root_outlasts(&self, n: u64, root: &Base) -> Result<(), Over> {
        let ended = |(on, ended)| Over::Ended(on, ended);
        let unread = |why| Over::Ended(n, Ended::Unread(why));
        let since = tehas_core::time::from_iso(&root.at).ok_or(unread(Refused::Unordered))?;
        if root.blocked_start.is_some() {
            let kept = self.credits.outlasts_blocked(n, since);
            return kept.map_err(|e| ended((n, e)));
        }
        self.still_covers(n, self.given_outlasts(n, root.event.as_deref(), since))
    }

    /// Whether the epic that was approved `anew`, if one was, covers `n` as it
    /// is.
    fn still_covers(&self, n: u64, anew: Result<Option<(u64, i64)>, EndedOn>) -> Result<(), Over> {
        let Some((epic, at)) = anew.map_err(|(on, ended)| Over::Ended(on, ended))? else {
            return Ok(());
        };
        let Some(Events::Read(ev)) = self.s.issues.get(&n).map(|i| &i.events) else {
            return Err(Over::Ended(n, Ended::Unread(Refused::HistoryUnread)));
        };
        match covered::uncovered(&self.text(n), ev, &tehas_core::time::iso(at)) {
            None => Ok(()),
            Some(why) => Err(Over::Changed(epic, why)),
        }
    }

    /// Whether an approval given with the label event `event` still stands for
    /// `n` since `since`: the issue whose history holds the event says where
    /// it came from, `n` itself or an epic. With no event, a comment or the
    /// host gave it to `n`. The epic, and when, if only that one was approved
    /// anew.
    fn given_outlasts(
        &self,
        n: u64,
        event: Option<&str>,
        since: i64,
    ) -> Result<Option<(u64, i64)>, EndedOn> {
        let from = self.given_on(n, event);
        self.credits.outlasts_from(n, from, since)
    }

    /// The issue the label event `event` of an approval of `n` is on, `n`
    /// where it names none. None when it is found on neither `n` nor an epic.
    fn given_on(&self, n: u64, event: Option<&str>) -> Option<u64> {
        self.credits.given_on(n, self.parent(n), event)
    }

    /// The epic `n` is a part of now.
    fn parent(&self, n: u64) -> Option<u64> {
        self.work(n).and_then(|w| w.parent)
    }

    /// epic_part: whether the millwright's label on `n` stands on a person's
    /// tehas:ready on its epic. The issue's text must be written and last
    /// changed by an allowed account or by tehas itself, whose planner writes
    /// a sub-issue's plan, and `tehas:ready` not taken off it since. That is
    /// enough to plan it; a start asks `covered::uncovered` too.
    fn epic_part(&mut self, n: u64) -> Step<EpicPart> {
        if !self.c.millwright_epics || self.c.millwright.is_empty() {
            return Ok(EpicPart::None);
        }
        let Some(p) = self.work(n).and_then(|w| w.parent) else {
            return Ok(EpicPart::None);
        };
        let (by, at) = match self.epic_stands(p) {
            EpicStands::By(by, at) => (by, at),
            EpicStands::Unread => return Ok(EpicPart::Unread(p)),
            EpicStands::Off => return Ok(EpicPart::Off(p)),
            EpicStands::No => return Ok(EpicPart::None),
        };
        if self.epic_reopened(p, &at) {
            return Ok(EpicPart::Refused(format!(
                "its epic #{p} was opened again after its approval, which ended that approval; `{READY}` on the epic again approves its sub-issues as they stand then"
            )));
        }
        let refuse = |why: String| {
            Ok(EpicPart::Refused(format!(
                "its epic #{p} is approved, but {why}"
            )))
        };
        match self.epic_outlasts(n, &at) {
            Ok(()) => {}
            Err(Ended::TakenOff(_, who) | Ended::Held(who)) => {
                let who = or_unknown(&who);
                return refuse(format!("`{READY}` was taken off this issue by {who} after that approval, which ended it for this issue; `{READY}` on the epic again approves its sub-issues as they stand then"));
            }
            Err(unread) => return Ok(EpicPart::Waits(ended_words(n, &(n, unread)))),
        }
        // The parent names it, and it names the parent: both ends of the
        // link, each from its own read.
        match self.work(p).map(|w| &w.parts) {
            Some(Parts::Listed(parts)) if parts.contains(&n) => {}
            Some(Parts::Listed(_)) => return refuse(format!("#{p} does not list it as a part")),
            _ => return Ok(EpicPart::Unread(p)),
        }
        let labels: Vec<String> = match self.work(n).map(|w| &w.labels) {
            Some(Labels::Names(names)) => names.clone(),
            _ => return refuse("its labels could not be read".into()),
        };
        if let Some(l) = MILLWRIGHT_HELD.into_iter().find(|l| has(&labels, l)) {
            return refuse(format!("it carries `{l}`"));
        }
        let ev = self.events(n)?;
        let c = self.c;
        let bot = account(&self.d.bot).to_string();
        let ours = |w: &str| c.allowed(w) || (!bot.is_empty() && account(w) == bot);
        let t = self.text(n);
        // GitHub answers null for a text never edited. A record without the
        // field, or with something else in it, was not read and grants nothing.
        let edited = match t.last_edited {
            Stamp::Never => false,
            Stamp::At(_) => true,
            Stamp::Unread => {
                return refuse(
                    "whether its text was changed since it was written could not be read".into(),
                )
            }
        };
        let author = t.author.clone();
        if !ours(&author) {
            if self.uncounted_change(n, "the text", &author, &on_part()) {
                return refuse(NOT_SETTLED.into());
            }
            return refuse(format!(
                "its author {} is neither tehas nor named in `TEHAS_ALLOWED_LABELERS`",
                or_unknown(&author)
            ));
        }
        let editor = t.editor.clone();
        if edited && !ours(&editor) {
            if self.uncounted_change(n, "an edit", &editor, &on_part()) {
                return refuse(NOT_SETTLED.into());
            }
            return refuse(format!(
                "its text was last changed by {}",
                or_unknown(&editor)
            ));
        }
        // Every edit counts, not only the last.
        if let Some(who) = edited.then(|| edit_holds_of(&t, "", "", &ours)).flatten() {
            if edit_history_unread_of(&t, &ours) {
                return Err(self.edit_history_unread(n, &t.history));
            }
            if edit_history_unjudged_of(&t, &ours) {
                let out = "to start it, a person takes the label off and applies it again";
                self.unjudged(n, "since it was written", out);
                return Ok(EpicPart::Unjudged);
            }
            if self.uncounted_change(n, "an edit", &who, &on_part()) {
                return refuse(NOT_SETTLED.into());
            }
            return refuse(format!("its text was changed by {who}"));
        }
        if let Some(who) = first_unallowed_rename(&ev, "", "", &ours) {
            if self.uncounted_change(n, "an edit", &who, &on_part()) {
                return refuse(NOT_SETTLED.into());
            }
            return refuse(format!("its title was changed by {who}"));
        }
        Ok(EpicPart::Granted(EpicGrant { by, at, epic: p }))
    }

    /// A read of the epic that failed takes nothing off and starts nothing:
    /// the issue keeps the millwright's label, and the next poll asks again.
    fn epic_waits(&mut self, n: u64, label: &str, epic: u64) {
        self.log(format!(
            "skip #{n}: {label} from the millwright waits: its epic #{epic} could not be read this poll"
        ));
    }

    /// An epic that its history has ready, without the label: nothing says how
    /// it came off, so nothing begins, and nothing is taken off either.
    fn epic_off(&mut self, n: u64, label: &str, epic: u64) {
        self.log(format!(
            "skip #{n}: {label} from the millwright waits: its epic #{epic} does not carry `{READY}`, and its history does not say who took it off; `{READY}` put on #{epic} or #{n} again by an allowed account starts it"
        ));
    }

    /// The same for the issue's own label: nothing says that it was taken off.
    fn part_waits(&mut self, n: u64, label: &str, why: &str) {
        self.log(format!(
            "skip #{n}: {label} from the millwright waits: {why}"
        ));
    }

    /// epic_ready: the millwright's tehas:ready, applied at `at`, on the
    /// first cycle of an approved epic's sub-issue, which the approval covers
    /// only as it stood when it was given (`covered::uncovered`). None when no epic stands
    /// over it or a cycle of it was approved before; Some(None) with the label
    /// off and the reason said, or kept while its approvals or its epic are
    /// not read.
    fn epic_ready(&mut self, n: u64, who: &str, at: &str) -> Step<Option<Option<EpicGrant>>> {
        match self.s.issues.get(&n).map(|i| &i.approval) {
            Some(Some(Ok(None))) => {}
            Some(Some(Err(()))) => {
                self.log(format!(
                    "skip #{n}: tehas:ready from the millwright waits: its approvals on the state store could not be read"
                ));
                return Ok(Some(None));
            }
            None | Some(None) => {
                self.need("approval");
                return Ok(Some(None));
            }
            Some(Some(Ok(Some(_)))) => return Ok(None),
        }
        match self.epic_part(n)? {
            EpicPart::None => Ok(None),
            EpicPart::Unread(p) => {
                self.epic_waits(n, READY, p);
                Ok(Some(None))
            }
            EpicPart::Off(p) => {
                self.epic_off(n, READY, p);
                Ok(Some(None))
            }
            EpicPart::Waits(why) => {
                self.part_waits(n, READY, &why);
                Ok(Some(None))
            }
            EpicPart::Unjudged => Ok(Some(None)),
            EpicPart::Refused(why) => {
                self.millwright_refused(n, &why, None);
                Ok(Some(None))
            }
            EpicPart::Granted(g) => {
                let ev = self.events(n)?;
                if let Some(why) = covered::uncovered(&self.text(n), &ev, &g.at) {
                    let why = format!("its epic #{} is approved, but {why}", g.epic);
                    self.millwright_refused(n, &why, Some(g.epic));
                    return Ok(Some(None));
                }
                // Left to find: a change between the millwright's label and a
                // newer approval of the epic. The label goes, so it is said once.
                if !self.unchanged_since(
                    n,
                    at,
                    who,
                    "the millwright applied tehas:ready",
                    "the millwright or a person applies it again",
                )? {
                    let why = "its text was changed after the millwright applied the label";
                    self.millwright_refused(n, why, None);
                    return Ok(Some(None));
                }
                Ok(Some(Some(g)))
            }
        }
    }

    /// size_ok: with TEHAS_SIZE_MAX_FILES, a body that names more files is
    /// held, its label off and needs-human-attention on.
    fn size_ok(&mut self, n: u64, ask: &str, labels: &[String]) -> Step<bool> {
        let Some(max) = self.c.size_max_files else {
            return Ok(true);
        };
        let body = match self.work_raw(n) {
            Raw::Text(b) => b,
            Raw::Missing => {
                self.text_waits(n, None);
                return Ok(false);
            }
            Raw::Unreadable => {
                return Err(self.fail(format!("ERROR: the size of #{n} could not be read"), 1))
            }
        };
        let files = text::size_files(&body, self.c.size_max_bytes, self.c.size_max_lines) as u64;
        if files <= max {
            return Ok(true);
        }
        self.log(format!("skip #{n}: its body names {files} files, more than TEHAS_SIZE_MAX_FILES ({max}), and one cycle does not make that many changes"));
        if ask == HOST || !has(labels, ask) {
            return Ok(false);
        }
        if self.dry {
            self.log(format!("would take {ask} off #{n} and add needs-human-attention: its body names {files} files, more than TEHAS_SIZE_MAX_FILES ({max})"));
        } else {
            self.act(Action::Label(
                LabelChange::new(n, &[ask], Self::label_fail(n, &[ask], &["needs-human-attention"]))
                    .put_on(&["needs-human-attention"])
                    .say(format!("Tehas took `{ask}` off this issue, put `needs-human-attention` on it and started nothing. Its body names {files} files, more than the {max} of `TEHAS_SIZE_MAX_FILES`, so one cycle would be asked for too many changes at once. Narrow this issue to the part of it one cycle can make, or split it into issues of that size, and apply `tehas:ready` again to start one of them.")),
            ));
        }
        Ok(false)
    }

    /// image_ok: with TEHAS_WORK_IMAGES=1, an issue whose files the site
    /// lists waits while the sandbox's pi-rukas or the model cannot read
    /// one. The image and the model are asked once a poll. The site's list
    /// decides, read at the queue; a list it could not answer holds the
    /// start for the next poll and says so: an unread list is never taken
    /// for an empty one.
    fn image_ok(&mut self, n: u64) -> Step<bool> {
        if !self.c.work_images {
            return Ok(true);
        }
        match self.work_raw(n) {
            Raw::Missing => {
                self.text_waits(n, None);
                return Ok(false);
            }
            Raw::Unreadable => {
                return Err(self.fail(
                    format!("ERROR: the text of #{n} could not be read for its links"),
                    1,
                ))
            }
            Raw::Text(_) => {}
        }
        let linked = match self.work(n).and_then(|w| w.linked()) {
            None => {
                self.log(format!(
                    "hold #{n}: the site's list of its files could not be read; the start waits for the next poll"
                ));
                return Ok(false);
            }
            Some(linked) => linked,
        };
        if !linked {
            return Ok(true);
        }
        if self.image_hold.is_none() {
            let Some(i) = self.s.images.clone() else {
                self.need("images");
                return Ok(false);
            };
            let model = &self.c.model;
            self.image_hold = Some(if i.rukas == "0" {
                let commit = if i.commit.is_empty() {
                    String::new()
                } else {
                    format!(" {}", &i.commit[..i.commit.len().min(12)])
                };
                format!("the pi-rukas in the sandbox image{commit} does not read them")
            } else if self.s.endpoint.is_empty() {
                String::new()
            } else if !i.declares {
                format!("{model} does not declare image input in models.json")
            } else if !i.answers {
                format!("{model} does not answer an image")
            } else {
                String::new()
            });
        }
        let hold = self.image_hold.clone().unwrap_or_default();
        if hold.is_empty() {
            return Ok(true);
        }
        self.log(format!(
            "hold #{n}: its text links an attachment and TEHAS_WORK_IMAGES is 1, but {hold}"
        ));
        Ok(false)
    }

    /// image_missing_ok: a text that promises a file while the site lists
    /// none of its files waits for its owner, with nothing on the issue
    /// changed. A list the site could not answer holds the start too: it is
    /// never taken for an empty one.
    fn image_missing_ok(&mut self, n: u64) -> bool {
        if self.work_raw(n).text().is_none() {
            self.text_waits(n, None);
            return false;
        }
        let Some(w) = self.work(n) else {
            return true;
        };
        match w.linked() {
            None => {
                self.log(format!(
                    "hold #{n}: the site's list of its files could not be read; the start waits for the next poll"
                ));
                false
            }
            Some(true) => true,
            Some(false) => {
                let Some(word) = w.promised() else {
                    return true;
                };
                self.log(format!("hold #{n}: its text says {word} and links no attachment, so the cycle would be given none; attach the file or write out what it shows, before applying `tehas:ready`"));
                false
            }
        }
    }

    /// park_holds: a fresh label on the very body the last cycle parked on
    /// starts nothing. Said on the issue once a park.
    fn park_holds(&mut self, n: u64) -> Step<bool> {
        let Some(park) = self.s.issues.get(&n).and_then(|i| i.park.clone()) else {
            self.need("park");
            return Ok(true);
        };
        let park = match park {
            Ok(p) => p,
            Err(e) if e.rc == 1 => {
                self.log(format!(
                    "skip #{n}: its park on record could not be read ({})",
                    e.word
                ));
                return Ok(true);
            }
            Err(e) => {
                return Err(self.fail(
                    format!("ERROR: the state store cannot be used: {}", e.line),
                    78,
                ))
            }
        };
        let Some(p) = park else {
            return Ok(false);
        };
        let sum = p.body_sha256.as_str();
        let hex = sum.len() == 64 && sum.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if p.reason == "provider-outage" || !p.fresh || !hex {
            return Ok(false);
        }
        // A sum of a form not on record holds on either text; one of the raw
        // text only on that.
        let t = self.text(n);
        let Some(raw) = t.raw.text() else {
            self.text_waits(n, None);
            return Ok(true);
        };
        let read = !p.raw_form && text::body_sum(t.body_text()) == sum;
        if text::body_sum(raw) != sum && !read {
            return Ok(false);
        }
        // As `read -r` leaves it: only its first line counts, trimmed of
        // spaces and tabs.
        let cap = p
            .reason
            .split('\n')
            .next()
            .unwrap_or("")
            .trim_matches([' ', '\t']);
        let cap = if cap.is_empty() { "nothing" } else { cap }.to_string();
        // A Retry ticked in the park's own question is the new approval the
        // hold waits for, also once the question label is off (#1829). A read
        // that failed proves no tick: the hold stays, untold.
        match self
            .retry_tick(n, p.question.as_deref())
            .map(|r| r.map(|(by, _)| by))
        {
            Some(Ok(by)) => {
                self.log(format!(
                    "lift #{n}: its last cycle parked on {cap} and the body has not changed since, lifted on the retry {by} answered"
                ));
                return Ok(false);
            }
            Some(Err(())) => {
                self.log(format!(
                    "hold #{n}: its last cycle parked on {cap} and the body has not changed since, and its park question could not be read"
                ));
                self.held_parked(n, &cap);
                return Ok(true);
            }
            None => {}
        }
        if let Some(Ok(ans)) = self.park_asked(n, p.question.as_deref()) {
            self.uncounted_replies(n, &ans);
        }
        // A develop timeout on the same text twice offers no retry and asks
        // nothing: only a new text releases it.
        if p.question.is_none() && cap == "child-timeout:develop" {
            if !p.told && !self.dry {
                self.act(Action::ParkTold {
                    issue: n,
                    say: format!("Not started: the last cycle ran out of time in develop twice on this text, so it offers no retry: {}.", tehas_core::hold::HELD_PARKED_EDIT),
                });
            }
            self.log(format!(
                "hold #{n}: its last cycle parked on {cap} twice on the same text, and the body has not changed since"
            ));
            self.held_parked_as(n, &cap, tehas_core::hold::HELD_PARKED_EDIT);
            return Ok(true);
        }
        // With no question on record no reply can start the park, so the
        // label is not held.
        if p.question.is_none() {
            self.log(format!(
                "lift #{n}: its last cycle parked on {cap} and the body has not changed since, lifted as its park has no question on record to answer"
            ));
            return Ok(false);
        }
        if !p.told && !self.dry {
            self.act(Action::ParkTold {
                issue: n,
                say: format!("Not started: the last cycle parked on `{cap}` and the issue text has not changed since. Edit the body, or reply to the park comment with the word of one of its retries."),
            });
        }
        self.log(format!(
            "hold #{n}: its last cycle parked on {cap} and the body has not changed since"
        ));
        self.held_parked(n, &cap);
        Ok(true)
    }

    /// retry_tick: who ticked a Retry box in the question `qid` on record
    /// of a park and when, as questions::answer reads it, when one tick of an
    /// allowed account did; an answer `tehas answer` gave counts as the box
    /// it stands for. None when the park has no question or nothing in it
    /// counts; Some(Err) when its comments could not be read.
    fn retry_tick(&self, n: u64, qid: Option<&str>) -> Option<Result<(String, String), ()>> {
        let ans = match self.park_asked(n, qid)? {
            Ok(ans) => ans,
            Err(()) => return Some(Err(())),
        };
        if ans.tick.status != crate::questions::Status::One {
            return None;
        }
        // An answer that a press of Hold ended, or may have, is none.
        if ans.pressed().is_some() {
            return None;
        }
        ans.ticked_label()
            .and_then(tehas_core::question::retry_of)?;
        Some(Ok((ans.tick.by.clone(), ans.tick.at.clone())))
    }

    /// The park question `qid` of `n` with the answer it has, as `retry_tick`
    /// reads it: None when there is none, Some(Err) when the comments could not
    /// be read.
    fn park_asked(&self, n: u64, qid: Option<&str>) -> Option<Result<crate::questions::Asked, ()>> {
        let qid = qid.filter(|q| !q.is_empty())?;
        let Some(comments) = self.s.issues.get(&n).and_then(|i| i.comments.as_ref()) else {
            return Some(Err(()));
        };
        let Some(ans) = comments.or_none().and_then(|c| {
            crate::questions::answer_of(
                c,
                &self.bot,
                self.s.bot_id,
                &self.c.allowed,
                qid,
                &self.c.millwright,
            )
        }) else {
            return Some(Err(()));
        };
        let crate::questions::Answer::Asked(mut ans) = ans else {
            return None;
        };
        let given = self.s.issues.get(&n).and_then(|i| i.answer.as_ref());
        crate::answer::overlay(&mut ans, given, |by| self.c.allowed(by));
        (ans.issue_number() == Some(n) && ans.kind == "park").then_some(Ok(*ans))
    }

    /// The park's hold of `n` goes into the poll's report, so status names
    /// the issue the queue would otherwise show as next.
    fn held_parked(&mut self, n: u64, cap: &str) {
        self.held_parked_as(n, cap, tehas_core::hold::HELD_PARKED_CLEAR);
    }

    /// Says that a comment of `who` on `n` does not count, once a poll for
    /// each account and issue: `what` names the comment. With `waits` the issue
    /// still waits for what it would have given, so the poll's report has it
    /// too, where `tehas status` shows it.
    /// `also` stands after what heals it: another way to the same end.
    fn uncounted(&mut self, n: u64, what: &str, who: &Account, waits: Waits, also: &str) {
        let Some(doubt) = who.doubt else { return };
        let login = who.claimed();
        let (why, clear) = doubt.says(login, who.app == Some(true));
        let clear = clear + also;
        let text = format!("{what} of {login} is there and does not count: {why}");
        // A stranger with the name is no answer that went lost.
        let waits = match doubt {
            Doubt::Kind => Waits::No,
            _ => waits,
        };
        let held = Held {
            issue: n,
            why: HELD_ACCOUNT,
            text,
            clear,
        };
        self.uncounted_held(held, waits);
    }

    /// Logs `held` and keeps it for the report, once a poll.
    fn uncounted_held(&mut self, held: Held, waits: Waits) {
        let same = |h: &Held| h.issue == held.issue && h.text == held.text;
        if let Some((_, w)) = self.uncounted.iter_mut().find(|(h, _)| same(h)) {
            *w = waits.max(*w);
            return;
        }
        self.log(uncounted_line(&held));
        self.uncounted.push((held, waits));
    }

    /// Says that `what` of `n`, a change or the text itself, is by `name`, an
    /// account that does not count as the login it gives, as [`Self::uncounted`]
    /// says it. False for any other name.
    fn uncounted_change(&mut self, n: u64, what: &str, name: &str, also: &str) -> bool {
        let who = self.s.issues.get(&n).and_then(|i| i.doubted.get(name));
        let Some(who) = who.cloned() else {
            return false;
        };
        self.uncounted(n, what, &who, Waits::Yes, also);
        true
    }

    /// Says of each reply to the question `ans` of `n` that would have
    /// answered it that it does not count.
    pub(super) fn uncounted_replies(&mut self, n: u64, ans: &crate::questions::Asked) {
        let Some(comments) = self.s.issues.get(&n).and_then(|i| i.comments.as_ref()) else {
            return;
        };
        let answered = ans.tick.status != crate::questions::Status::None
            || ans.reply.is_some()
            || ans.millwright_reply.is_some();
        let (c, s) = (self.c, self.s);
        let nodes = comments.or_none().unwrap_or_default();
        let (bot, mill) = (self.bot.clone(), &c.millwright);
        for (who, holds) in crate::questions::doubted(nodes, ans, &bot, s.bot_id, &c.allowed, mill)
        {
            self.uncounted(
                n,
                "a reply",
                who,
                match (answered, holds) {
                    (true, _) => Waits::No,
                    (_, true) => Waits::OnIt,
                    _ => Waits::Yes,
                },
                match holds {
                    true => "; until then no older answer acts; `tehas answer` answers at once",
                    false => "; `tehas answer` answers at once",
                },
            );
        }
    }

    /// The comments that do not count go into the poll's report, one for each
    /// issue, in the place of what its park says: the one that holds it goes
    /// before any other. A refused finish of the issue comes beside it.
    fn report_uncounted(&mut self) {
        // A finish refused for its account is said until it is asked for again,
        // after what else does not count on the issue.
        let refused: Vec<Held> = (self.s.finish_doubts.iter())
            .filter(|h| !self.running(h.issue) && !self.d.picked.contains(&h.issue))
            .cloned()
            .collect();
        let Some(r) = self.d.report.as_mut() else {
            return;
        };
        let mut waits = std::mem::take(&mut self.uncounted);
        waits.retain(|(_, w)| *w != Waits::No);
        waits.sort_by_key(|(_, w)| *w);
        for (h, _) in waits {
            r.held.retain(|x| x.issue != h.issue);
            r.held.push(Held {
                text: h.text.chars().take(HELD_TEXT_MAX).collect(),
                ..h
            });
        }
        for h in refused {
            r.held
                .retain(|x| x.issue != h.issue || x.why == HELD_ACCOUNT);
            r.held.push(h);
        }
    }

    /// held_parked with what releases it said as `clear`.
    fn held_parked_as(&mut self, n: u64, cap: &str, clear: &str) {
        let Some(r) = self.d.report.as_mut() else {
            return;
        };
        if r.held.iter().any(|h| h.issue == n) {
            return;
        }
        let text = format!("its last cycle parked on `{cap}` and the body has not changed since");
        r.held.push(Held {
            issue: n,
            why: HELD_PARKED,
            text: text.chars().take(HELD_TEXT_MAX).collect(),
            clear: clear.into(),
        });
    }

    /// The millwright's tehas:ready comes off, and the issue says why. `epic`
    /// is the approved epic whose approval does not cover the issue's text.
    fn millwright_refused(&mut self, n: u64, why: &str, epic: Option<u64>) {
        self.log(format!(
            "skip #{n}: tehas:ready from the millwright starts nothing: {why}"
        ));
        if self.dry {
            self.log(format!("would take tehas:ready off #{n}"));
        } else {
            let (covers, again) = match epic {
                None => ("", String::new()),
                Some(p) => (
                    " The approval of an epic covers the sub-issues that were open at that moment, with the titles and texts they had.",
                    format!(" On epic #{p} the same label, applied again, covers the text as it stands then, and the millwright may start this issue."),
                ),
            };
            self.act(Action::Label(
                LabelChange::new(n, &["tehas:ready"], Self::label_fail(n, &["tehas:ready"], &[]))
                    .say(format!("Tehas took `tehas:ready` off this issue and started nothing. The millwright applied it, and the millwright may not start this issue: {why}.{covers} A person decides now: an account named in `TEHAS_ALLOWED_LABELERS` applies `tehas:ready` to start a cycle.{again}")),
            ));
        }
    }

    /// The start order `tehas order` set, when one is in force: its issues
    /// that are ready, in order, and whether it holds every other ready issue.
    fn ranked(&mut self, ready: &[Listed]) -> (Vec<u64>, bool) {
        let o = &self.s.order;
        match o.state {
            OrderState::Ok => {}
            OrderState::Expired => {
                let until = o.until.as_deref().unwrap_or("?");
                self.log(format!(
                    "order expired at {until}: ready issues start lowest number first"
                ));
                return (Vec::new(), false);
            }
            OrderState::Unreadable => {
                self.log(
                    "WARN: the start order could not be read from the state store: ready issues start lowest number first",
                );
                return (Vec::new(), false);
            }
            OrderState::Other => return (Vec::new(), false),
        }
        let only = o.only;
        let listed: Vec<u64> = ready.iter().filter_map(|i| i.number).collect();
        let ranked = o
            .issues
            .iter()
            .copied()
            .filter(|n| listed.contains(n))
            .collect();
        (ranked, only)
    }

    /// 6 and 7: the candidates in their order, cut to the room.
    fn candidates(&mut self, room: Room) -> Step {
        let Room {
            want,
            want_all,
            want_refresh,
            ..
        } = room;
        self.cand_from = Some((self.d.log.len(), self.d.actions.len()));
        let ready = self.ready()?;
        let (ranked, only) = self.ranked(&ready);
        let mut order: Vec<(char, u64)> = Vec::new();
        let numbers: Vec<u64> = ready.iter().filter_map(|i| i.number).collect();
        order.extend(ranked.iter().map(|n| ('o', *n)));
        order.extend(self.s.refresh_requests.iter().map(|n| ('r', *n)));
        order.extend(
            numbers
                .iter()
                .filter(|n| !ranked.contains(n))
                .map(|n| ('x', *n)),
        );
        self.hold_order(order.iter().map(|(_, n)| *n));
        let mut ready_picked = 0;
        let mut refresh_picked = 0;
        self.cand_order = order
            .iter()
            .filter(|(k, _)| *k != 'r')
            .map(|(_, n)| *n)
            .collect();
        for (kind, n) in order {
            if self.d.picked.len() as i64 >= want_all {
                break;
            }
            if self.d.picked.contains(&n) || self.unread(n) {
                continue;
            }
            if kind == 'r' {
                if want_refresh.is_some_and(|w| refresh_picked >= w) {
                    self.lane_full(n, refresh_picked);
                    continue;
                }
                let bot = self.bot.clone();
                if let Some(st) = self.refresh_ok(n, &bot)? {
                    self.d.picked.push(n);
                    refresh_picked += 1;
                    self.starts.push((n, st));
                }
                continue;
            }
            if kind == 'x' && only {
                self.cand_seen.push(n);
                if !self.running(n) {
                    self.log(format!("wait #{n}: {NOT_IN_ORDER}"));
                }
                continue;
            }
            if ready_picked >= want {
                continue;
            }
            self.cand_seen.push(n);
            let labels = ready
                .iter()
                .find(|i| i.number == Some(n))
                .map(|i| i.labels.clone())
                .unwrap_or_default();
            if let Some(st) = self.start_of(n, &labels)? {
                self.d.picked.push(n);
                ready_picked += 1;
                self.starts.push((n, st));
            }
        }
        let count = self.live().count();
        if self.dry {
            self.log(format!("{count} cycles running, room for {want} more"));
        }
        if self.d.picked.is_empty() {
            if self.dry {
                self.log("nothing to do");
            }
            return Ok(());
        }
        let starts = std::mem::take(&mut self.starts);
        if !self.dry {
            self.act_gates(self.d.picked[0]);
        }
        for (n, st) in starts {
            if self.dry {
                self.log(format!(
                    "would run a cycle for #{n} ({} by {})",
                    st.verb, st.starter
                ));
            } else {
                self.act_start(n, st);
            }
        }
        Ok(())
    }

    /// How many slots of the refresh lane no running refresh has.
    fn lane_free(&self) -> i64 {
        let refreshing = self.live().filter(|(_, how)| how == "refresh").count() as i64;
        (self.c.refresh_slots - refreshing).max(0)
    }

    /// Says that the refresh of `n` waits for the lane, of which this poll
    /// gave `picked` slots.
    fn lane_full(&mut self, n: u64, picked: i64) {
        let slots = self.c.refresh_slots;
        let taken = slots - self.lane_free() + picked;
        self.log(format!(
            "wait #{n}: the refresh lane is full ({taken} of {slots})"
        ));
    }

    /// The start of `n`, which carries `labels`, or None with the line of the
    /// first check that refuses it: every check of rules 6 and 7 but the
    /// room. `candidates` starts issues on it, and `judged` and
    /// `said_without_room` ask it of an issue a poll with no room did not come
    /// to.
    fn start_of(&mut self, n: u64, labels: &[String]) -> Step<Option<Start>> {
        if self.plan_open(n) || has(labels, "tehas:planning") {
            self.log(format!(
                "skip #{n}: a planning session is open on it; end it first"
            ));
            return Ok(None);
        }
        if self.running(n) {
            self.log(format!("wait #{n}: its cycle is still running"));
            return Ok(None);
        }
        if self.read_only_ran(n) || self.refine_holds(n, labels) {
            return Ok(None);
        }
        let (ask, host) = match self.ask(n, labels) {
            Ask::Unknown => {
                self.log(format!(
                    "skip #{n}: its labels were not read whole, so neither tehas:ready nor tehas:blocked starts it this poll"
                ));
                return Ok(None);
            }
            Ask::Host(h) => (HOST, Some(h)),
            Ask::Label(l) => (l, None),
        };
        let mut epic: Option<EpicGrant> = None;
        let mut planned = false;
        let mut comment_id: Option<String> = None;
        let mut rests = if host.is_some() {
            Rests::Host
        } else {
            Rests::Label
        };
        let (who, at) = if let Some(h) = &host {
            match self.host_ok(n, h) {
                Some(at) => (HOST.to_string(), at),
                None => return Ok(None),
            }
        } else {
            match self.plan_start(n, ask)? {
                Planned::Refused => return Ok(None),
                Planned::Go(who, at, label_at) => {
                    planned = true;
                    rests = Rests::Plan(label_at);
                    (who, at)
                }
                Planned::No => match self.comment_start(n) {
                    CommentStart::Go(who, at, id) => {
                        comment_id = Some(id);
                        rests = Rests::Comment(at.clone());
                        (who, at)
                    }
                    CommentStart::Wait => return Ok(None),
                    CommentStart::No => match self.approval(n, ask)? {
                        Ok(a) => a,
                        Err(Some(refused))
                            if ask == "tehas:ready"
                                && !refused.is_empty()
                                && self.millwright_applied(n, ask) =>
                        {
                            self.events(n)?;
                            let at = self.applied_at(n, READY);
                            match self.epic_ready(n, &refused, &at)? {
                                Some(Some(g)) => {
                                    let by = g.by.clone();
                                    rests = Rests::Epic(g.epic, g.at.clone());
                                    epic = Some(g);
                                    (by, at)
                                }
                                Some(None) => return Ok(None),
                                None => {
                                    self.deny("skip", n, "tehas:ready", &refused);
                                    self.clear_unauthorised(n, "tehas:ready", &refused);
                                    return Ok(None);
                                }
                            }
                        }
                        Err(Some(refused)) => {
                            if ask == "tehas:ready" {
                                self.clear_unauthorised(n, "tehas:ready", or_unknown(&refused));
                            }
                            return Ok(None);
                        }
                        Err(None) => return Ok(None),
                    },
                },
            }
        };
        if !self.links_ok(n) {
            return Ok(None);
        }
        if has(labels, "tehas:blocked") && !self.blocked_ok(n)? {
            return Ok(None);
        }
        if !self.work_ok(n)? {
            return Ok(None);
        }
        if !self.epic_ok(n, ask, labels) {
            return Ok(None);
        }
        if !self.size_ok(n, ask, labels)? {
            return Ok(None);
        }
        if let Some(url) = self.open_pr(n)? {
            self.holds_on_pr(n, ask, &url);
            return Ok(None);
        }
        // A pull request stacked on another branch names its issue in its
        // body alone, and GitHub records no closing reference for it: the
        // page's read of the bodies is what holds this issue.
        if let Some(url) = self.named_pr(n) {
            self.holds_on_pr(n, ask, &url);
            return Ok(None);
        }
        if !self.image_ok(n)? || !self.image_missing_ok(n) || self.park_holds(n)? {
            return Ok(None);
        }
        let driver = match self.driver(n, labels, false)? {
            Choice::Wait => return Ok(None),
            Choice::Stranger(s) => {
                self.lean_refused(n, ask, labels, &s);
                return Ok(None);
            }
            Choice::Run(Driver::Lean, _) if !self.spec_ok(n, ask, labels)? => {
                return Ok(None);
            }
            d => d,
        };
        if !self.raw_ok(n) || !self.start_unheld(n, &rests) {
            return Ok(None);
        }
        // A host start takes off a `tehas:ready` that is on the issue too,
        // so the label does not start the issue again after this cycle.
        let mut remove = match ask {
            HOST if has(labels, "tehas:ready") => vec!["tehas:ready".to_string()],
            HOST => Vec::new(),
            _ => vec![ask.to_string()],
        };
        if ask != "tehas:blocked" && has(labels, "tehas:blocked") {
            remove.push("tehas:blocked".into());
        }
        for l in [
            "tehas:awaiting-merge",
            "tehas:question",
            "tehas:millwright-escalated",
        ] {
            if has(labels, l) {
                remove.push(l.into());
            }
        }
        let mut st = Start {
            starter: who,
            verb: "labelled".into(),
            how: format!("`{ask}` label"),
            given_at: at,
            given_how: "approved".into(),
            remove,
            extra: StartExtra::default(),
        };
        if ask == HOST {
            st.verb = "started from the host".into();
            st.how = "`tehas start`".into();
            st.given_how = HOST.into();
        }
        // The start is recorded as the person's label: their tehas:ready
        // on the epic approved this issue, and a retry of the millwright's
        // rests on it as on any person's approval.
        if let Some(g) = &epic {
            st.verb = format!("approved on epic #{}, labelled by the millwright,", g.epic);
            st.how = format!(
                "`tehas:ready` label on epic #{} at {}, which the millwright carried to this sub-issue",
                g.epic, g.at
            );
        }
        if planned {
            st.verb = "planned".into();
            st.how = "`tehas:plan` label, on a plan with no open points".into();
            st.extra.approved_label = Some("tehas:plan".into());
        }
        if comment_id.is_some() {
            st.verb = "approved by comment".into();
            st.how = format!("approval comment at {}", st.given_at);
        }
        if ask != HOST {
            st.extra.credit = self.credit_ref(n, planned, epic.as_ref().map(|g| g.epic));
        }
        // A hold this decision saw on a list read whole is one the
        // person's approval answers: the cycle may take it off (N4).
        st.extra.attention = has(labels, ATTENTION) && self.credits.labels_whole(n);
        driver.bind(&mut st.extra, &mut st.remove, labels);
        st.extra.warning = (self.text(n).raw.text()).and_then(tehas_core::lean_says::warning);
        Ok(Some(st))
    }

    /// Whether no comment holds a start of `n` that all else lets begin now,
    /// against the approval it `rests` on. A person's own `tehas:ready` on
    /// the issue is past every hold.
    fn start_unheld(&mut self, n: u64, rests: &Rests) -> bool {
        let own = |ended| (n, ended);
        let unheld = match rests {
            Rests::Label => return true,
            Rests::Host if self.own_ready(n) => return true,
            Rests::Host => self.unheld(n, 0).map_err(own),
            Rests::Plan(at) | Rests::Comment(at) => self.unheld_at(n, at).map_err(own),
            Rests::Epic(p, at) => self.epic_unheld(n, *p, at),
        };
        let Err(ended) = unheld else {
            return true;
        };
        match (rests, &ended) {
            (Rests::Epic(p, _), (on, Ended::Held(who))) => {
                let (who, held) = (or_unknown(who), held_one(n, *on, "this issue"));
                let why = format!("its epic #{p} is approved, but a comment by {who} holds {held} since, which ended that approval for it; `{READY}` on the epic again approves its sub-issues as they stand then");
                self.millwright_refused(n, &why, None);
            }
            (Rests::Plan(_), (_, Ended::Held(who))) => {
                let who = or_unknown(who);
                self.plan_refused(
                    n,
                    &format!("a comment by {who} holds it since the plan was asked for"),
                );
            }
            _ => self.log(format!("skip #{n}: {}", ended_words(n, &ended))),
        }
        false
    }

    /// The credit a person's label start rests on, as the claim finds it
    /// again: the plan's on a planned start, the epic's on an epic's, else
    /// the issue's own start credit. None when it credits nothing, and the
    /// claim then starts nothing.
    fn credit_ref(&self, n: u64, planned: bool, epic: Option<u64>) -> Option<CreditRef> {
        let (kind, issue, credit) = match (planned, epic) {
            (true, _) => (
                CreditKind::Plan,
                n,
                self.credits.last_application(n, GrantLabel::Plan),
            ),
            (false, Some(p)) => (
                CreditKind::Epic,
                p,
                self.credits.standing_past_bot(p, GrantLabel::Ready),
            ),
            (false, None) => (CreditKind::Start, n, self.credits.start_credit(n)),
        };
        match credit {
            Credit::Credited(c) => Some(CreditRef {
                kind,
                issue,
                event_id: c.event_id().to_string(),
            }),
            Credit::Not(_) => None,
        }
    }

    /// What every start passes first, before any label changes: systemd's
    /// answer for the first issue's unit (units_ok) and the code index
    /// (index_gate), which names the cycles still running after this poll's
    /// stops.
    pub(super) fn act_gates(&mut self, first: u64) {
        let running: Vec<u64> = self.live().map(|(n, _)| *n).collect();
        self.act(Action::Units { first });
        self.act(Action::IndexGate { running });
    }

    /// The start's own read of the text it records: none, and the issue
    /// waits before anything of the start is sent.
    pub(super) fn raw_ok(&mut self, n: u64) -> bool {
        if self.text(n).raw.text().is_some() {
            return true;
        }
        self.text_waits(n, None);
        false
    }

    /// The start of a cycle as an action: what start_cycles records and
    /// changes.
    fn act_start(&mut self, n: u64, st: Start) {
        // What the approval binds: the sums and links of the text this poll
        // read, which the record is written from.
        let t = self.text(n);
        let Some(body) = t.raw.text() else {
            self.text_waits(n, None);
            return;
        };
        let log = if st.given_how == HOST {
            format!("start #{n} ({})", st.verb)
        } else {
            format!("start #{n} ({} by {})", st.verb, st.starter)
        };
        self.act(Action::Start(Box::new(CycleStart {
            issue: n,
            by: st.starter,
            how: st.how,
            at: st.given_at,
            given: st.given_how,
            remove: st.remove,
            verb: st.verb,
            log,
            text: !t.empty,
            body_sha256: text::body_sum(body),
            title_sha256: text::title_sum(t.title.as_deref()),
            links: text::link_list(body),
            last_edit: LastEdit::of(&t),
            extra: st.extra,
        })));
    }
}

/// The most numbers `labelAlone` lists, so the line status prints is bounded.
pub(crate) const LABEL_ALONE_MAX: usize = 50;

/// The marker of the comment `hold_cleared` writes, as a comment read back
/// holds it (the write sends `Marker::HoldCleared`). It does not start
/// `<!-- tehas:blocked`, so `newest_marker` never reads it as one. Only the
/// bot's own comment counts as said.
const HOLD_CLEARED: &str = "<!-- tehas:hold-cleared -->";

/// The wait line of a `tehas:blocked` that counts while no comment names its
/// blockers. The dispatcher reads blockers only from comments, so it says
/// what a person must do; a marker in the issue's body is not read.
pub(crate) const LABEL_ALONE: &str = "no comment of an allowed account or the millwright names its blockers: it is held by the label alone, names no blockers and never starts until an allowed account or the millwright comments a `<!-- tehas:blocked by=N -->` marker or a person takes tehas:blocked off. A marker in the issue's body is not read";

/// The newest comment that holds a `tehas:blocked` marker and was written by
/// an allowed account or the millwright: the one rule 6 reads its blockers from.
/// One of a doubted account is given too: it holds, and names no blockers.
fn newest_marker<'v>(nodes: &'v [Comment], c: &Settings) -> Option<&'v Comment> {
    let mut marked: Vec<&Comment> = nodes
        .iter()
        .filter(|x| {
            x.body_text().is_some_and(|b| b.contains(BLOCKED_MARKER)) && {
                let a = x.author.claimed();
                !a.is_empty() && (c.allowed(a) || c.is_millwright(a))
            }
        })
        .collect();
    marked.sort_by_key(|x| {
        (
            x.created_text().unwrap_or_default().to_string(),
            CommentId::sort_key(x.id.as_ref()),
        )
    });
    marked.last().copied()
}

/// The numbers a tehas:blocked marker names, sorted and unique, or None when
/// no marker reads as one: the first `<!-- tehas:blocked by=12,34 -->` in the
/// body, each number 1 to 9 digits with no leading zero, at most 20.
fn blockers(body: &str) -> Option<Vec<u64>> {
    const OPEN: &str = BLOCKED_BY;
    let mut from = 0;
    while let Some(i) = body[from..].find(OPEN) {
        let rest = &body[from + i + OPEN.len()..];
        from += i + OPEN.len();
        let len = rest
            .bytes()
            .take_while(|b| b.is_ascii_digit() || *b == b',')
            .count();
        if !rest[len..].starts_with(" -->") {
            continue;
        }
        let parts: Vec<&str> = rest[..len].split(',').collect();
        let ok = parts.len() <= 20
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.len() <= 9 && !p.starts_with('0'));
        if !ok {
            continue;
        }
        let mut out: Vec<u64> = parts.iter().filter_map(|p| p.parse().ok()).collect();
        out.sort_unstable();
        out.dedup();
        return Some(out);
    }
    None
}

#[cfg(test)]
mod apply_tests {
    use super::*;

    /// Whatever comment names an issue's blockers to the dispatcher asks a
    /// start of forge.sock's supervisor, which refuses it from a session on
    /// a person's own login (tehas_core::asks): the two read one marker.
    #[test]
    fn every_comment_that_names_blockers_asks_a_start() {
        use tehas_core::asks::{of_comment, Asks};
        let c = Settings::parse(&json!({"TEHAS_ALLOWED_LABELERS": "alice"}));
        for text in [
            format!("{BLOCKED_BY}3 -->"),
            format!("Waiting.\n{BLOCKED_BY}3,4 -->\nThanks."),
            format!("`{BLOCKED_BY}3 -->`"),
            format!("{BLOCKED_BY}3"),
            format!("{BLOCKED_MARKER} -->"),
            BLOCKED_MARKER.to_string(),
        ] {
            let page = json!([{"author": {"login": "alice"}, "body": text}]);
            let nodes = crate::snapshot::Comments::parse(&page);
            let read = newest_marker(nodes.nodes_or_bare().unwrap(), &c).is_some();
            assert!(read, "the dispatcher no longer reads it: {text:?}");
            assert_eq!(of_comment(&text), Some(Asks::Start), "{text:?}");
        }
    }

    /// A decision that ended in an error applies only its ending actions
    /// that carry a reason: no label change, no comment, no start.
    #[test]
    fn a_decision_that_ended_in_an_error_applies_only_its_reasoned_ending_actions() {
        let mut d = Decision {
            actions: vec![
                Action::StopDone {
                    issue: 9,
                    why: match known::read(9, "closed") {
                        Some(known::Known::Closed(r)) => known::Reason::IssueClosed(r),
                        _ => unreachable!("closed is a read"),
                    },
                },
                Action::Label(LabelChange::new(9, &[], "f")),
                Action::Say {
                    issue: 9,
                    say: "x".into(),
                    markers: Vec::new(),
                },
            ],
            ..Decision::default()
        };
        assert!(
            (0..3).all(|i| d.may_apply(i)),
            "a whole decision applies all"
        );
        d.exit = 1;
        let applied: Vec<usize> = (0..3).filter(|&i| d.may_apply(i)).collect();
        assert_eq!(applied, vec![0]);
    }

    /// Of a decision that ended in an error, a start and a planning post
    /// decided before it are not applied; a sweep and a reap, each with its
    /// reason, are.
    ///
    /// A pinning test: way (2) was built in 4b249d9fd, already on the base
    /// of the branch, so this cannot fail before its commit.
    #[test]
    fn a_start_and_a_planning_post_decided_before_an_error_are_not_applied() {
        let start = CycleStart {
            issue: 8,
            by: "alice".into(),
            how: String::new(),
            at: String::new(),
            given: "approved".into(),
            remove: Vec::new(),
            verb: String::new(),
            log: String::new(),
            text: false,
            body_sha256: String::new(),
            title_sha256: None,
            links: Vec::new(),
            last_edit: None,
            extra: StartExtra::default(),
        };
        let aged = match known::read(9, "open") {
            Some(known::Known::Open(read)) => known::Reason::Aged { read, days: 8 },
            _ => unreachable!("open is a read"),
        };
        let d = Decision {
            actions: vec![
                Action::Start(Box::new(start)),
                Action::PlanPost(8),
                Action::Sweep {
                    issue: 9,
                    log: "x".into(),
                    why: aged,
                },
                Action::Reap {
                    name: "tehas-work-9".into(),
                    why: "x".into(),
                    lock: 9,
                },
            ],
            exit: 1,
            ..Decision::default()
        };
        let applied: Vec<usize> = (0..4).filter(|&i| d.may_apply(i)).collect();
        assert_eq!(applied, vec![2, 3]);
    }
}

#[cfg(test)]
mod label_tests {
    use super::IMPROVEMENT;

    #[test]
    fn the_improvement_constant_keeps_its_spelling() {
        assert_eq!(IMPROVEMENT, "tehas:improvement");
    }
}

#[cfg(test)]
mod millwright_tests {
    use super::{base_approver, base_stands, record_base};
    use serde_json::{json, Value};

    const SUM: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn person(by: &str) -> Value {
        json!({"at": "2026-10-01T00:00:00Z", "by": by, "how": "approved", "body_sha256": SUM,
            "links": [], "proof": "event"})
    }

    fn by_millwright(rests_on: Value) -> Value {
        json!({"at": "2026-10-02T00:00:00Z", "by": "tehas-millwright", "how": "millwright", "body_sha256": SUM,
            "links": [], "rests_on": rests_on})
    }

    fn by_refresh() -> Value {
        json!({"at": "2026-10-01T00:00:00Z", "by": "alice", "how": "refresh", "body_sha256": SUM,
            "links": [], "refreshes": 1, "rests_on": person("alice")})
    }

    #[test]
    fn a_base_is_the_persons_approval_a_record_rests_on() {
        let want = json!({"at": "2026-10-01T00:00:00Z", "by": "alice", "how": "approved", "body_sha256": SUM});
        assert_eq!(record_base(&person("alice"), true), Some(want.clone()));
        assert_eq!(
            record_base(&by_millwright(person("alice")), true),
            Some(want.clone())
        );
        assert_eq!(record_base(&by_refresh(), true), Some(want));
    }

    #[test]
    fn a_millwrights_record_that_rests_on_no_person_is_no_base() {
        assert_eq!(record_base(&by_millwright(Value::Null), true), None);
        let twice = by_millwright(by_millwright(person("alice")));
        assert_eq!(record_base(&twice, true), None);
        let mut own = person("alice");
        own["how"] = json!("millwright");
        assert_eq!(record_base(&own, true), None);
    }

    /// #1967: the host's approval is a base the millwright and a finish may rest
    /// on, whatever the list of accounts names; a person's needs the list.
    #[test]
    fn the_hosts_approval_stands_as_a_base_with_no_account_on_the_list() {
        let c = crate::Settings::parse(&json!({"TEHAS_ALLOWED_LABELERS": "alice"}));
        let mut host = person("host");
        host["how"] = json!("host");
        let base = record_base(&by_millwright(host), true).unwrap();
        assert_eq!(base["how"], "host");
        assert!(base_stands(&c, &base));
        assert!(base_stands(
            &c,
            &record_base(&person("alice"), true).unwrap()
        ));
        assert!(!base_stands(
            &c,
            &record_base(&person("host"), true).unwrap()
        ));
    }

    /// #2571: the host's approval names no account, so a change in its second
    /// by an account called `host` is after it. A person's own is not.
    #[test]
    fn the_hosts_approval_has_no_approver_to_excuse_a_change_in_its_second() {
        let mut host = person("host");
        host["how"] = json!("host");
        let base = record_base(&host, true).unwrap();
        assert_eq!(base_approver(&base), "");
        let at = base["at"].as_str().unwrap();
        assert!(tehas_core::events::changed_after(
            at,
            "host",
            at,
            base_approver(&base)
        ));
        let own = record_base(&person("host"), true).unwrap();
        assert_eq!(base_approver(&own), "host");
        assert!(!tehas_core::events::changed_after(
            at,
            "host",
            at,
            base_approver(&own)
        ));
    }

    #[test]
    fn an_approval_whose_account_has_a_newline_on_the_end_is_no_base() {
        assert_eq!(record_base(&person("alice\n"), true), None);
    }
}

#[cfg(test)]
mod demand_tests {
    use super::{demand_after, Demand, DemandCount};

    fn planning() -> Vec<(u64, String)> {
        vec![
            (7, "2026-10-17T08:00:00Z".to_string()),
            (8, "2026-10-17T11:00:00Z".to_string()),
        ]
    }

    fn count(waiting: u64, oldest: Option<&str>, label_alone: Vec<u64>) -> Demand {
        Demand::Counted(DemandCount {
            waiting,
            oldest: oldest.map(str::to_string),
            refresh_hold: None,
            label_alone,
        })
    }

    #[test]
    fn a_session_this_poll_ended_counts_its_issue_and_its_wait() {
        let d = count(1, Some("2026-10-17T10:00:00Z"), vec![9]);
        assert_eq!(
            demand_after(&d, &planning(), &[7]),
            Some(count(2, Some("2026-10-17T08:00:00Z"), vec![9]))
        );
        assert_eq!(
            demand_after(&count(0, None, vec![]), &planning(), &[8, 7]),
            Some(count(2, Some("2026-10-17T08:00:00Z"), vec![]))
        );
    }

    #[test]
    fn no_session_of_a_waiting_issue_ended_leaves_the_demand_as_written() {
        let d = count(0, None, vec![]);
        assert_eq!(demand_after(&d, &planning(), &[]), None);
        assert_eq!(demand_after(&d, &planning(), &[12]), None);
        assert_eq!(demand_after(&d, &[], &[7]), None);
        // A demand the poll could not count stays uncounted.
        assert_eq!(demand_after(&Demand::Unread, &planning(), &[7]), None);
    }
}
