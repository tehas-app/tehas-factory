//! Which label event credits an approval. For one issue and one granting
//! label, [`judge`] says whether a person's application stands as proof of
//! the approval, and why not when it does not. It is pure: it reads only what
//! the caller read, the pins, the marks, the allowed accounts, the issue's
//! labels and its whole history, and anything it is not shown grants nothing.
//!
//! Its one entry point takes the ports' reads as [`CreditRead`]: the pins as
//! [`crate::label_pins::load`] found them, the repository's marks read twice, the
//! allowed accounts, and each issue's marks and history.
//!
//! The poll judges once, after it settles the pins, and the dispatcher's
//! rules read the verdicts (R1). The old rules this replaced there are gone:
//! `events::standing_actor`, `events::standing_past_bot` and
//! `events::sole_application`. `events::label_actor` and `events::label_state`
//! stay for the dispatcher's rules that credit nobody: whose mark of a refresh
//! it is, whether a label is older than a start, and the label events that
//! hold rather than grant.
//!
//! The policies differ from the old rules, and these are the ones taken:
//!
//! - Two events of the label in one second: `events` orders the removal
//!   last, so an application and a removal read as taken off. Here they are
//!   [`Why::Ambiguous`], unless they are all one account's applications.
//! - An event with no time: `events` reads it as older than any. Here the
//!   label refuses with [`Why::Unordered`]. `events::sole_application`, now
//!   gone, counted it as after.
//! - Accounts: `events` compares logins with the allowed list after the
//!   vouch. Here they are compared by id, and every event needs one.
//! - The bot and the millwright: `events` knows them by login. Here by id
//!   when the event and the account both carry one, else by login.
//! - The label: `events` matches the name exactly and trusts the pins
//!   checked when the read was made. Here the name in any case or the
//!   pinned id, and each event's label id against the pin and both reads of
//!   the marks.
//! - `standing` here needs the issue to carry the label, and refuses an
//!   application a start used up or one made before the issue was moved
//!   here; `events` reads none of the three. `last_application` refuses a transfer.
//!   A move is an event no word of tehas names, and
//!   no caller asks for those yet, so the transfer rule is dormant: every
//!   issue reads as moved never. The caller gives
//!   each issue the mark of the start that used it up, as the store keeps
//!   it, and an application at or before it is [`Why::Spent`].
//! - The millwright: [`Why::Millwright`] in every query, listed or not.
//! - `last_application` returns the credit, and the caller compares it with
//!   the login the plan's record names.
//! - `sole_application` reads the events after the plan's time.
//! - `standing_past_bot`, as `events::standing_past_bot`, reads no consumed
//!   mark: a start on the epic, such as a plan session, does not take its
//!   ready grant from its parts.
//! - `grant.rs` holds the Kani proofs of the old rule; none cover this one.

use std::collections::{BTreeMap, BTreeSet};

use tehas_ports::{AccountKind, Comment, Got, Happened, Mark, MarkHeld, TicketEvent, Took, Whole};

use crate::accounts::{factorys, folded};
use crate::label_pins::{Record, Unreadable, GRANTING};

/// A label whose application grants: one of [`GRANTING`], in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GrantLabel {
    Ready,
    Plan,
    Refine,
    Finish,
    Blocked,
    Lean,
    Classic,
}

impl GrantLabel {
    /// Every granting label, in [`GRANTING`]'s order.
    const ALL: [GrantLabel; GRANTING.len()] = [
        GrantLabel::Ready,
        GrantLabel::Plan,
        GrantLabel::Refine,
        GrantLabel::Finish,
        GrantLabel::Blocked,
        GrantLabel::Lean,
        GrantLabel::Classic,
    ];

    /// The label's name on the site.
    pub fn name(self) -> &'static str {
        GRANTING[self as usize]
    }

    /// The granting label of this name, or None.
    pub fn named(name: &str) -> Option<GrantLabel> {
        GrantLabel::ALL.into_iter().find(|l| l.name() == name)
    }
}

/// Whether a label went on or came off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Applied,
    Removed,
}

/// An account: one an event names, the bot or the millwright.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub login: String,
    /// The site's id of the account, None where the site gave none.
    pub id: Option<String>,
    /// The site says it is a person: no app, whatever its login.
    pub person: bool,
}

/// One label event of an issue's history.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Event {
    change: Change,
    /// The label's name as the history gives it.
    label: String,
    /// The site's id of the label, None where the site gave none.
    label_id: Option<String>,
    /// The site's id of the event, None where the site gave none.
    event_id: Option<String>,
    /// None where the site names nobody.
    by: Option<Account>,
    /// Seconds since the epoch, None where the site gave no time.
    at: Option<i64>,
}

/// The pin file as [`crate::label_pins::load`] found it. Made only from that
/// answer, by [`PinState::of`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinState(Pins);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Pins {
    NoFile,
    Unreadable,
    Read(BTreeMap<String, String>),
}

impl PinState {
    /// The pins `label_pins::load` gave.
    pub fn of(loaded: &Result<Record, Unreadable>) -> PinState {
        PinState(match loaded {
            Ok(Record::Absent) => Pins::NoFile,
            Ok(Record::Kept(p)) => Pins::Read(p.clone()),
            Err(_) => Pins::Unreadable,
        })
    }
}

/// One read of the repository's marks: label name to label id.
#[derive(Clone, Debug, PartialEq, Eq)]
enum MarkRead {
    Whole(BTreeMap<String, String>),
    Unread,
}

/// The marks read twice: before the history reads and after them.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MarksRead {
    before: MarkRead,
    after: MarkRead,
}

/// An issue's history of label events, oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
enum History {
    /// Every page read, within the bound.
    Whole(Vec<Event>),
    /// Cut at the bound.
    Cut,
    /// A read failed.
    Unread,
}

/// The labels an issue carries.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Carried {
    Whole(Vec<String>),
    Unknown,
}

/// Whether the issue was moved here from another repository, or changed in
/// another way tehas has no word for: an event of the kind `Unknown` in the
/// issue's history. The rule is dormant until a poll asks its histories for
/// that kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transfer {
    NoneSeen,
    /// Moved at this time, or at an unknown time.
    Seen(Option<i64>),
    /// The read failed.
    Unread,
}

/// Whether a start used up the issue's applications, as the store's mark
/// of the start says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumed {
    Never,
    /// Used up every application at or before this time.
    Through(i64),
    /// The read of the mark failed.
    Unread,
}

/// Who may approve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approvers {
    /// The site's ids of the allowed accounts, as `state/account-ids`
    /// records them. An id, not a login: a login can be renamed or taken.
    pub allowed: BTreeSet<String>,
    /// The allowed logins with no id on record, folded: none of them approves,
    /// and a hold of one counts.
    pub unrecorded: BTreeSet<String>,
    /// The factory's own account. It applies and removes labels itself and
    /// never approves, on the allowed list or not.
    pub bot: Account,
    /// The millwright's account, when there is one. It is no person and
    /// never approves, on the allowed list or not.
    pub millwright: Option<Account>,
}

impl Approvers {
    /// Whether `a` is the bot, by [`same_account`].
    fn is_bot(&self, a: &Account) -> bool {
        same_account(a, &self.bot)
    }

    /// Whether `a` is the millwright, by [`same_account`].
    fn is_millwright(&self, a: &Account) -> bool {
        self.millwright.as_ref().is_some_and(|m| same_account(a, m))
    }
}

/// Whether `a` is `b`: their ids when both carry one, else their logins in
/// any of an app's spellings (`accounts::factorys`), which no person has. A
/// login that folds as `b`'s under another id is another account.
fn same_account(a: &Account, b: &Account) -> bool {
    fn id(a: &Account) -> Option<&str> {
        a.id.as_deref().filter(|id| !id.is_empty())
    }
    match (id(a), id(b)) {
        (Some(x), Some(y)) => x == y,
        _ => !a.person && factorys(&a.login, &b.login),
    }
}

/// What [`judge`] reads of one issue.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Issue {
    number: u64,
    carried: Carried,
    history: History,
    transfer: Transfer,
    consumed: Consumed,
    /// What the comment read says, when the poll gave one.
    approve: Option<Approval>,
    hold: HoldRead,
    /// The marks the board read saw the issue carry, each with the id the
    /// board named, as [`IssueRead::board`]. None when the read withheld
    /// the list, which enforces nothing; Some with no entries carries the
    /// list and names none of the marks, refused as malformed unless the
    /// issue's own labels are read whole and empty (#4112).
    board: Option<BTreeMap<String, String>>,
}

/// What the comment read says of an issue, as [`judge`] weighed it against
/// the sum of the issue's title and text as written.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Approval {
    /// The comments could not be read whole.
    Unread,
    /// The poll read no comments of the issue, past its cap.
    Capped,
    /// The mark of the comments that already started something could not be
    /// read, and the factory's own marks do not name the comment.
    MarkUnread,
    /// No comment names the issue and the sum of its text.
    None,
    /// The newest comment that names them, and why it may not stand.
    Failed(CommentNote, Why),
    /// The newest comment that names them stands as proof.
    Stands(CommentNote),
}

/// The comment a verdict is about. `by` is None where the site names
/// nobody.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CommentNote {
    id: String,
    by: Option<Account>,
    at: i64,
    /// Where no author of a comment that names the sum may approve: all of
    /// them as the site gives them, the newest comment's first.
    authors: Vec<tehas_ports::Account>,
}

/// Who wrote a comment or made an event, in credit's terms.
fn account_of(a: &tehas_ports::Account) -> Account {
    Account {
        login: a.login.as_str().to_string(),
        id: a.id.as_ref().map(|i| i.as_str().to_string()),
        person: a.kind == AccountKind::Person,
    }
}

/// Whether a comment's author may approve: a named account on the allowed
/// list, neither the bot nor the millwright.
fn may_approve(by: Option<&Account>, approvers: &Approvers) -> bool {
    let Some(by) = by else {
        return false;
    };
    let Some(id) = by.id.as_deref().filter(|i| !i.is_empty()) else {
        return false;
    };
    !approvers.is_bot(by) && !approvers.is_millwright(by) && approvers.allowed.contains(id)
}

/// The newest comment that names the issue and the sum, and what it says.
/// The newest among authors who may approve is weighed; only when none of
/// them wrote one is the newest from anyone weighed, to say its author may
/// not approve.
/// A comment written at or before the issue's last start is not weighed,
/// unless it is a used one.
/// An author that may not approve, an edit after it was written and a
/// comment that already started something all refuse, the author first,
/// so a stranger is told that only an account on the list may approve;
/// the factory's own used marks count beside the store's.
fn approval_of(a: &Approves, number: u64, approvers: &Approvers) -> Approval {
    if a.capped {
        return Approval::Capped;
    }
    let Ok(whole) = &a.comments else {
        return Approval::Unread;
    };
    let mut used: BTreeSet<String> = a.used.clone().unwrap_or_default();
    for c in whole.items() {
        if c.author
            .as_ref()
            .is_some_and(|x| approvers.is_bot(&account_of(x)))
        {
            if let Some(id) = crate::approval::used_mark_of(&c.body) {
                used.insert(id);
            }
        }
    }
    let naming: Vec<&Comment> = whole
        .items()
        .iter()
        // A used comment is still weighed, to say it is used.
        .filter(|c| {
            a.last_start.is_none_or(|t| c.created.secs() > t) || used.contains(c.id.as_str())
        })
        .filter(|c| written(c).is_some_and(|t| crate::approval::names_approval(t, number, &a.sum)))
        .collect();
    let newest = |may: bool| {
        naming
            .iter()
            .copied()
            .filter(|c| !may || may_approve(c.author.as_ref().map(account_of).as_ref(), approvers))
            .max_by_key(|c| (c.created.secs(), c.id.as_str().to_string()))
    };
    let Some(c) = newest(true).or_else(|| newest(false)) else {
        return Approval::None;
    };
    let note = CommentNote {
        id: c.id.as_str().to_string(),
        by: c.author.as_ref().map(account_of),
        at: c.created.secs(),
        authors: Vec::new(),
    };
    if !may_approve(note.by.as_ref(), approvers) {
        let mut named = naming.clone();
        named.sort_by_key(|c| std::cmp::Reverse((c.created.secs(), c.id.as_str().to_string())));
        let authors = named.into_iter().filter_map(|c| c.author.clone());
        let note = CommentNote {
            authors: authors.collect(),
            ..note
        };
        return Approval::Failed(note, Why::CommentAuthor);
    }
    if c.edited.is_some() {
        return Approval::Failed(note, Why::CommentEdited);
    }
    if used.contains(&note.id) {
        return Approval::Failed(note, Why::CommentUsed);
    }
    if a.used.is_none() {
        return Approval::MarkUnread;
    }
    Approval::Stands(note)
}

/// The text a person wrote, as the site shows it: the text as it was
/// read, markers and all, since lines a marker wrapper holds still show.
/// A comment read without it is weighed on its text only when it held no
/// marker; otherwise there is nothing to weigh.
fn written(c: &Comment) -> Option<&str> {
    match &c.raw {
        Some(raw) => Some(raw),
        None => c.markers.is_empty().then_some(c.body.as_str()),
    }
}

/// The ports' reads [`judge`] takes.
pub struct CreditRead<'a> {
    pub pins: &'a PinState,
    /// The repository's marks, read before the issues' histories.
    pub marks_before: &'a Got<Whole<MarkHeld>>,
    /// The repository's marks, read again after the histories.
    pub marks_after: &'a Got<Whole<MarkHeld>>,
    pub approvers: &'a Approvers,
    /// A mark's label name as the site spells it, empty for none.
    pub mark_name: &'a dyn Fn(&Mark) -> String,
    pub issues: &'a [IssueRead<'a>],
}

/// One issue as the ports read it.
pub struct IssueRead<'a> {
    pub number: u64,
    /// The marks it carries, None when they were not read whole.
    pub carried: Option<&'a [Mark]>,
    /// Its history of marks. A read that failed, or that holds more than it
    /// took, grants nothing.
    pub history: &'a Got<Took<TicketEvent>>,
    /// How far a start used up its applications.
    pub consumed: Consumed,
    /// What the poll read for the comment approval of this issue, given
    /// only when the setting is on. A comment credits a start when no
    /// label event does.
    pub approve: Option<&'a Approves>,
    /// The marks it carries with the ids the board read saw, as the board's
    /// own answer gives them: the pin must be the id the board named, when
    /// the board names the label at all (#4020). None where the read
    /// withheld the list, which enforces nothing. Some with no entries is
    /// an answer that carries the list and names no id: it cannot be told
    /// from one that dropped the entries, so it credits nothing unless the
    /// issue's own labels are read whole and empty (#4112). A second look
    /// at the same labels from the board's read, not a new read: the poll
    /// makes no further call for it.
    pub board: Option<&'a [MarkHeld]>,
}

/// What the poll read of the issue's comments for the approval they may
/// carry: the comments as one read, the sum of the issue's title and text
/// as written as this poll read them, and the comment ids that started something
/// already. `used` is None when that read failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approves {
    pub comments: Got<Whole<Comment>>,
    pub sum: String,
    pub used: Option<BTreeSet<String>>,
    /// When the issue last started, as the store records it; None for an
    /// issue that never started. A comment written then or before approves
    /// nothing: every start spends the comments written before it.
    pub last_start: Option<i64>,
    /// The poll read no comments of the issue, past its cap of comment
    /// reads: the issue waits for a later poll.
    pub capped: bool,
}

/// What kind of event a [`Credited`] rests on. The words of the proof a
/// row carries have one owner, [`crate::approval::proven`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Proof {
    LabelEvent,
    /// A person's comment that names the sum of the issue's title and text
    /// as written.
    /// Its `event_id` holds the comment's id.
    Comment,
}

/// A credited approval: an allowed account, not the factory's, applied the
/// label and the application stands as the query asks. Made only by
/// [`judge`]: the fields are private and there is no other constructor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credited {
    proof: Proof,
    by: String,
    by_id: String,
    at: i64,
    event_id: String,
    label: GrantLabel,
    label_id: String,
}

impl Credited {
    pub fn proof(&self) -> Proof {
        self.proof
    }

    /// The login of the account that applied the label.
    pub fn by(&self) -> &str {
        &self.by
    }

    pub fn by_id(&self) -> &str {
        &self.by_id
    }

    /// Seconds since the epoch.
    pub fn at(&self) -> i64 {
        self.at
    }

    pub fn event_id(&self) -> &str {
        &self.event_id
    }

    pub fn label(&self) -> GrantLabel {
        self.label
    }

    pub fn label_id(&self) -> &str {
        &self.label_id
    }
}

/// The verdict for one issue and one label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Credit {
    Credited(Credited),
    Not(Why),
}

impl Credit {
    fn credited(&self) -> Option<&Credited> {
        match self {
            Credit::Credited(c) => Some(c),
            Credit::Not(_) => None,
        }
    }
}

/// Why an application credits nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No pin file.
    NoPin,
    PinsUnreadable,
    /// A read of the marks failed.
    MarksUnread,
    /// Neither read of the marks has the label.
    LabelGone,
    /// The pins have no id for the label, or the label's id is not the pin.
    LabelNotPinned,
    /// The two reads of the marks differ for the label.
    PinChangedBetweenReads,
    /// The board read saw the label under another id than the pin: the
    /// label was recreated out from under the pins while the board still
    /// saw the old one (#4020).
    PinChangedAtBoard,
    /// The board's answer carries the marks list with no entries: no id is
    /// named, and the judge cannot tell that from an answer that dropped
    /// the entries, so no credit stands on the pins and the marks reads
    /// alone. Refused unless the issue's own labels are read whole and
    /// empty (#4112).
    BoardMarksEmpty,
    HistoryUnread,
    HistoryCut,
    /// The history has no event of the label.
    NoEvent,
    /// The newest event lacks an id the proof needs: the label's, the
    /// event's or the account's.
    NoId,
    /// The newest event carries another label's id.
    OtherLabel,
    /// The newest event is a removal.
    TakenOff,
    /// An event of the label has no time.
    Unordered,
    /// More than one event of the label in its newest second, not all one
    /// account's applications of the pinned label. Or the issue was given
    /// twice.
    Ambiguous,
    /// The issue was moved here at or after the application.
    Transferred,
    /// The issue does not carry the label.
    NotCarried,
    /// The issue was not given to [`judge`].
    NotJudged,
    /// The issue's labels were not read whole.
    CarriedUnknown,
    /// A blocked label on an issue that carries the ready label too.
    ReadyAlsoOn,
    /// A start used the application up.
    Spent,
    /// The read of whether the issue was moved failed.
    TransferUnread,
    /// The read of the consumed mark failed.
    ConsumedUnread,
    /// The account that applied the label is not allowed.
    NotAllowed,
    /// The factory's own account applied the label.
    Factory,
    /// The millwright applied the label.
    Millwright,
    /// The issue's comments could not be read whole: none can be trusted.
    CommentUnread,
    /// The poll read no comments of the issue, past its cap of comment
    /// reads: the issue waits for a later poll.
    CommentCapped,
    /// The mark of the approval comments that started something could not
    /// be read: none can be proved unused.
    CommentMarkUnread,
    /// The approval comment was edited after it was written.
    CommentEdited,
    /// The approval comment has already started something.
    CommentUsed,
    /// The comment is not by an account that may approve here: nobody, an
    /// id the store does not record, the factory's own account, the
    /// millwright's, or one outside the list.
    CommentAuthor,
    /// `tehas:ready` was taken off the issue at or after the approval
    /// comment, and no person put it on again since.
    CommentTakenOff,
    /// A hold comment is as new as the approval comment or newer, and no
    /// person applied `tehas:ready` since.
    CommentHeld,
    /// Whether a comment holds the issue could not be read.
    HoldUnread,
    /// The label event an approval was given with is in no history read, or
    /// the epic it was given on is not known.
    EventUnfound,
    /// The history does not show the factory taking off the label that
    /// something was begun on, so it says no moment that began.
    TakenUpUnseen,
    /// The history has the label on, and the issue does not carry it: how it
    /// came off is on no record, and neither is who took it off.
    OffUnexplained,
}

/// Why an approval that is not the issue's own label event no longer stands
/// for the issue, as [`Credits::outlasts`] and [`Credits::unheld`] answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// This label was taken off the issue by this login, empty where the
    /// history names nobody.
    TakenOff(GrantLabel, String),
    /// A comment of this login holds the issue, empty where the site names
    /// nobody.
    Held(String),
    /// Whether it was taken off, or held, could not be read.
    Unread(Why),
}

/// Why an approval ended, with the issue whose history says so: the one that
/// was approved, or the epic the approval came from.
pub type EndedOn = (u64, Ended);

/// Who asked for something by a label, as far as the history says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskedBy {
    /// A person who may approve.
    Person,
    Millwright,
    /// Nobody of these, or the history was not read whole.
    Unsaid,
}

/// What a person outside the list may at least do on the project for a hold
/// comment of theirs to count.
const HOLDS_FROM: tehas_ports::Standing = tehas_ports::Standing::Triage;

/// The hold comments of an issue, as the poll read its comments.
#[derive(Clone, Debug, PartialEq, Eq)]
enum HoldRead {
    /// Nobody read the comments for one.
    NotAsked,
    /// They were not read whole.
    Unread,
    Read(Holds),
}

/// One hold comment: its author's login, empty where the site names nobody,
/// and its time.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Hold {
    by: String,
    at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Holds {
    /// The newest one that counts by its author alone.
    counts: Option<Hold>,
    /// The newest one of each author whose standing decides, by account id.
    asks: BTreeMap<String, Hold>,
}

/// Whether the hold comment of an author counts.
enum MayHold {
    Yes,
    /// The standing of this account id decides.
    Ask(String),
}

impl HoldRead {
    fn of(comments: &Got<Whole<Comment>>, approvers: &Approvers) -> HoldRead {
        let Ok(whole) = comments else {
            return HoldRead::Unread;
        };
        let mut holds = Holds::default();
        for c in whole
            .items()
            .iter()
            .filter(|c| crate::issue_hold::is_hold(c))
        {
            // An edit may have put the marker in: it counts from then.
            let at = c.edited.map_or(c.created, |e| e.max(c.created)).secs();
            let by = c.author.as_ref().map(|a| a.login.as_str().to_string());
            let by = by.unwrap_or_default();
            let newer = |old: &Hold| old.at < at;
            match may_hold(c.author.as_ref(), approvers) {
                MayHold::Yes if holds.counts.as_ref().is_none_or(newer) => {
                    holds.counts = Some(Hold { by, at });
                }
                MayHold::Ask(id) if holds.asks.get(&id).is_none_or(newer) => {
                    holds.asks.insert(id, Hold { by, at });
                }
                _ => {}
            }
        }
        HoldRead::Read(holds)
    }
}

/// Whose hold comment counts: any app's first, whose standing the site gives
/// as none; one the site does not name whole; an account that may approve, or
/// may be one, as no id is on record for the allowed login it gives;
/// and any other by its standing, [`HOLDS_FROM`] or more.
fn may_hold(by: Option<&tehas_ports::Account>, approvers: &Approvers) -> MayHold {
    use tehas_ports::AccountKind::{Bot, Ours, Unknown};
    let Some(a) = by else {
        return MayHold::Yes;
    };
    let by = account_of(a);
    if matches!(a.kind, Bot | Ours | Unknown)
        || approvers.is_bot(&by)
        || approvers.is_millwright(&by)
    {
        return MayHold::Yes;
    }
    match by.id.filter(|i| !i.is_empty()) {
        Some(id)
            if !approvers.allowed.contains(&id)
                && !approvers.unrecorded.contains(&folded(&by.login)) =>
        {
            MayHold::Ask(id)
        }
        _ => MayHold::Yes,
    }
}

/// The verdicts of one [`judge`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credits {
    approvers: Approvers,
    issues: BTreeMap<u64, Judged>,
    /// Whether the hold comments of an account asked about count, by its id.
    standings: BTreeMap<String, bool>,
}

/// One issue as judged: each label's read, and what the queries check of
/// the chosen event.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Judged {
    labels: BTreeMap<GrantLabel, LabelRead>,
    /// The ids of every label event in the whole history, None when the
    /// history is not whole.
    event_ids: Option<BTreeSet<String>>,
    /// None when the issue's labels were not read whole.
    carried: Option<Vec<String>>,
    /// The same as a question of its own for an issue outside the open work,
    /// None until it was asked.
    seen: Option<Option<Vec<String>>>,
    ready_carried: bool,
    transfer: Transfer,
    consumed: Consumed,
    /// The newest time of a granting label's event in the whole history,
    /// None when the history is not whole or holds none.
    newest_grant: Option<i64>,
    /// What the comment read says, when the poll gave one.
    approve: Option<Approval>,
    hold: HoldRead,
}

/// One label of one issue: its pin, checked against the pins and the marks,
/// and its events. The issue's labels are checked between the two, and only
/// by the queries that need the label on.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LabelRead {
    pin: Result<String, Why>,
    /// Those named for the label or carrying its pin, every one with a time,
    /// oldest first.
    events: Result<Vec<Event>, Why>,
}

/// The label's pin and its events, as one query reads them, and who may
/// approve.
#[derive(Clone, Copy, Debug)]
struct Span<'a> {
    pin: &'a str,
    events: &'a [Event],
    approvers: &'a Approvers,
}

/// Judge every granting label of every issue the ports read against one
/// read of the pins and two of the marks. An issue given twice grants
/// nothing.
pub fn judge(read: CreditRead<'_>) -> Credits {
    let name = read.mark_name;
    let marks = |m: &Got<Whole<MarkHeld>>| match m {
        Ok(w) => MarkRead::Whole(
            w.items()
                .iter()
                .map(|h| (name(&h.mark), h.id.as_str().to_string()))
                .filter(|(n, _)| !n.is_empty())
                .collect(),
        ),
        Err(_) => MarkRead::Unread,
    };
    let marks = MarksRead {
        before: marks(read.marks_before),
        after: marks(read.marks_after),
    };
    let board = |b: &[MarkHeld]| {
        b.iter()
            .map(|h| (name(&h.mark), h.id.as_str().to_string()))
            .filter(|(n, _)| !n.is_empty())
            .collect()
    };
    let issues: Vec<Issue> = read
        .issues
        .iter()
        .map(|i| Issue {
            number: i.number,
            carried: match i.carried {
                Some(c) => Carried::Whole(c.iter().map(name).collect()),
                None => Carried::Unknown,
            },
            history: match i.history {
                Ok(t) if !t.more => History::Whole(
                    t.items
                        .iter()
                        .filter_map(|e| label_event(e, name))
                        .collect(),
                ),
                Ok(_) => History::Cut,
                Err(_) => History::Unread,
            },
            transfer: transfer_of(i.history),
            consumed: i.consumed,
            approve: i.approve.map(|a| approval_of(a, i.number, read.approvers)),
            hold: match i.approve {
                None => HoldRead::NotAsked,
                // What the comment approval did not read is no answer to a
                // question for a hold: that is asked when it decides.
                Some(a) if a.capped || a.comments.is_err() => HoldRead::NotAsked,
                Some(a) => HoldRead::of(&a.comments, read.approvers),
            },
            board: i.board.map(board),
        })
        .collect();
    judge_issues(read.pins, &marks, read.approvers, &issues)
}

/// The newest move a history holds. One with no time counts as the newest,
/// and a history not read whole does not say.
fn transfer_of(history: &Got<Took<TicketEvent>>) -> Transfer {
    let items = match history {
        Ok(t) if !t.more => &t.items,
        _ => return Transfer::Unread,
    };
    let moves = items.iter().filter(|e| e.what == Happened::Unknown);
    let times: Option<Vec<i64>> = moves.map(|e| e.at.map(|at| at.secs())).collect();
    match times {
        None => Transfer::Seen(None),
        Some(t) => (t.into_iter().max()).map_or(Transfer::NoneSeen, |at| Transfer::Seen(Some(at))),
    }
}

/// A mark's event in credit's terms, None for any other event.
fn label_event(e: &TicketEvent, name: &dyn Fn(&Mark) -> String) -> Option<Event> {
    let (change, mark) = match &e.what {
        Happened::Marked(m) => (Change::Applied, m),
        Happened::Unmarked(m) => (Change::Removed, m),
        _ => return None,
    };
    Some(Event {
        change,
        label: name(mark),
        label_id: e.mark_id.as_ref().map(|i| i.as_str().to_string()),
        event_id: e.event_id.as_ref().map(|i| i.as_str().to_string()),
        by: e.by.as_ref().map(account_of),
        at: e.at.map(|t| t.secs()),
    })
}

fn judge_issues(
    pins: &PinState,
    marks: &MarksRead,
    approvers: &Approvers,
    issues: &[Issue],
) -> Credits {
    let mut seen = BTreeSet::new();
    let twice: BTreeSet<u64> = issues
        .iter()
        .filter(|i| !seen.insert(i.number))
        .map(|i| i.number)
        .collect();
    let issues = issues
        .iter()
        .map(|i| {
            let mut j = judged(pins, marks, i);
            if twice.contains(&i.number) {
                j.labels
                    .values_mut()
                    .for_each(|r| r.pin = Err(Why::Ambiguous));
            }
            (i.number, j)
        })
        .collect();
    Credits {
        approvers: approvers.clone(),
        issues,
        standings: BTreeMap::new(),
    }
}

fn judged(pins: &PinState, marks: &MarksRead, issue: &Issue) -> Judged {
    let carried = match &issue.carried {
        Carried::Whole(c) => Some(c.clone()),
        Carried::Unknown => None,
    };
    // The board's answer on this issue's marks. A list with no entries
    // cannot be told from one that withheld the ids, so it enforces
    // nothing and stands for malformed, except on an issue the reads show
    // without any label: there the two answers agree and nothing stands to
    // be enforced (#4112).
    let board = match (&issue.board, &issue.carried) {
        (Some(names), _) if !names.is_empty() => Board::Seen(names),
        (Some(_), Carried::Whole(carry)) if carry.is_empty() => Board::Withheld,
        (Some(_), _) => Board::Malformed,
        (None, _) => Board::Withheld,
    };
    Judged {
        labels: GrantLabel::ALL
            .into_iter()
            .map(|l| {
                let pin = pinned(pins, marks, board, l);
                let events = match &pin {
                    Ok(p) => events(issue, l, p),
                    Err(w) => Err(*w),
                };
                (l, LabelRead { pin, events })
            })
            .collect(),
        ready_carried: carried
            .as_ref()
            .is_none_or(|c| c.iter().any(|n| same_name(n, GrantLabel::Ready.name()))),
        seen: carried.clone().map(Some),
        carried,
        event_ids: match &issue.history {
            History::Whole(h) => Some(h.iter().filter_map(|e| e.event_id.clone()).collect()),
            History::Cut | History::Unread => None,
        },
        transfer: issue.transfer,
        consumed: issue.consumed,
        newest_grant: newest_grant(pins, issue),
        approve: issue.approve.clone(),
        hold: issue.hold.clone(),
    }
}

/// The newest time of an event of a granting label, by its name in any
/// case or by a pin, in the issue's whole history.
fn newest_grant(pins: &PinState, issue: &Issue) -> Option<i64> {
    let History::Whole(history) = &issue.history else {
        return None;
    };
    let pinned: Vec<&String> = match &pins.0 {
        Pins::Read(p) => p.values().collect(),
        Pins::NoFile | Pins::Unreadable => Vec::new(),
    };
    history
        .iter()
        .filter(|e| {
            GrantLabel::ALL
                .iter()
                .any(|l| same_name(&e.label, l.name()))
                || e.label_id.as_ref().is_some_and(|id| pinned.contains(&id))
        })
        .filter_map(|e| e.at)
        .max()
}

/// Label names compared as the site does, case aside. Used where a wider
/// match refuses more: the events counted and the ready that vetoes blocked.
fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The board's answer on one issue's marks, as [`judged`] weighed it.
#[derive(Clone, Copy)]
enum Board<'a> {
    /// The read withheld the list: enforces nothing. An empty list on an
    /// issue the reads show without any label is here too: the two reads
    /// agree, and no id stands to be enforced.
    Withheld,
    /// The list with the ids the board named.
    Seen(&'a BTreeMap<String, String>),
    /// The list, present and empty, on an issue that carries marks or
    /// whose labels were not read whole: refused as malformed (#4112).
    Malformed,
}

/// The label's pin, when the pins, both reads of the marks and the board's
/// own ids agree on it. `board` is the board's answer on the issue's marks.
fn pinned(
    pins: &PinState,
    marks: &MarksRead,
    board: Board<'_>,
    label: GrantLabel,
) -> Result<String, Why> {
    let name = label.name();
    let pin = match &pins.0 {
        Pins::NoFile => return Err(Why::NoPin),
        Pins::Unreadable => return Err(Why::PinsUnreadable),
        Pins::Read(p) => p
            .get(name)
            .filter(|p| !p.is_empty())
            .ok_or(Why::LabelNotPinned)?,
    };
    let (MarkRead::Whole(before), MarkRead::Whole(after)) = (&marks.before, &marks.after) else {
        return Err(Why::MarksUnread);
    };
    match (before.get(name), after.get(name)) {
        (None, None) => return Err(Why::LabelGone),
        (b, a) if b != a => return Err(Why::PinChangedBetweenReads),
        (id, _) if id != Some(pin) => return Err(Why::LabelNotPinned),
        _ => {}
    }
    // The board's own look at the same labels: when it names the label,
    // the id it saw must be the pin too, or the label was recreated
    // between the board's read and the pins (#4020). An answer that
    // carries the list and names none of the marks is malformed: on the
    // approval path it cannot be trusted over one that dropped the
    // entries (#4112).
    match board {
        Board::Malformed => return Err(Why::BoardMarksEmpty),
        Board::Seen(names) => {
            if let Some(id) = names.get(name) {
                if id != pin {
                    return Err(Why::PinChangedAtBoard);
                }
            }
        }
        Board::Withheld => {}
    }
    Ok(pin.clone())
}

/// The label's events in the issue's history, oldest first.
fn events(issue: &Issue, label: GrantLabel, pin: &str) -> Result<Vec<Event>, Why> {
    let name = label.name();
    let history = match &issue.history {
        History::Whole(h) => h,
        History::Cut => return Err(Why::HistoryCut),
        History::Unread => return Err(Why::HistoryUnread),
    };
    let mut events: Vec<Event> = history
        .iter()
        .filter(|e| same_name(&e.label, name) || e.label_id.as_deref() == Some(pin))
        .cloned()
        .collect();
    if events.is_empty() {
        return Err(Why::NoEvent);
    }
    if events.iter().any(|e| e.at.is_none()) {
        return Err(Why::Unordered);
    }
    events.sort_by_key(|e| e.at);
    Ok(events)
}

fn account_id(e: &Event) -> Option<&str> {
    e.by.as_ref()
        .and_then(|a| a.id.as_deref())
        .filter(|id| !id.is_empty())
}

/// Refuses an application made at `at` if the issue was moved here then or
/// later, or if that was not read.
fn moved_since(t: Transfer, at: i64) -> Result<(), Why> {
    match t {
        Transfer::NoneSeen => Ok(()),
        Transfer::Seen(Some(moved)) if moved < at => Ok(()),
        Transfer::Seen(_) => Err(Why::Transferred),
        Transfer::Unread => Err(Why::TransferUnread),
    }
}

/// Refuses an application made at `at` if a start used it up, or if that
/// was not read.
fn spent(c: Consumed, at: i64) -> Result<(), Why> {
    match c {
        Consumed::Never => Ok(()),
        Consumed::Through(through) if at > through => Ok(()),
        Consumed::Through(_) => Err(Why::Spent),
        Consumed::Unread => Err(Why::ConsumedUnread),
    }
}

impl Judged {
    /// Whether the issue carries `label`, and for blocked, not ready too.
    fn carries(&self, label: GrantLabel) -> Result<(), Why> {
        let carried = self.carried.as_ref().ok_or(Why::CarriedUnknown)?;
        if !carried.iter().any(|c| c == label.name()) {
            return Err(Why::NotCarried);
        }
        if label == GrantLabel::Blocked && self.ready_carried {
            return Err(Why::ReadyAlsoOn);
        }
        Ok(())
    }
}

/// What a query asks of the label and the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reads {
    /// Carried now, and not used up by a start.
    Now,
    /// Carried now, used up or not: a driver label, which chooses the
    /// driver and grants nothing a start spends.
    Choice,
    /// Taken off since or not, used up or not: who applied it, a question
    /// about the past, and an epic's ready past the bot.
    Past,
}

impl Reads {
    fn carried(self) -> bool {
        self != Reads::Past
    }

    fn unspent(self) -> bool {
        self == Reads::Now
    }
}

impl Span<'_> {
    /// Whether a person who may approve applied `label`, whose events these
    /// are, at a time `when` takes.
    fn applied(&self, label: GrantLabel, j: &Judged, when: impl Fn(Option<i64>) -> bool) -> bool {
        self.events
            .iter()
            .any(|e| when(e.at) && self.credit(label, j, e, Reads::Past).is_ok())
    }

    /// When a person who may approve last applied `label`, after `off`.
    fn anew(&self, label: GrantLabel, j: &Judged, off: Option<i64>) -> Option<i64> {
        let later = self.events.iter().filter(|e| e.at > off);
        let given = later.filter(|e| self.credit(label, j, e, Reads::Past).is_ok());
        given.filter_map(|e| e.at).max()
    }

    /// `chosen`, unless another of `events` shares its second and they are
    /// not all one account's applications of the pin.
    fn alone<'a>(&self, events: &[&Event], chosen: &'a Event) -> Result<&'a Event, Why> {
        let same: Vec<&&Event> = events.iter().filter(|e| e.at == chosen.at).collect();
        let one = account_id(chosen).is_some()
            && same.iter().all(|e| {
                e.change == Change::Applied
                    && e.label_id.as_deref() == Some(self.pin)
                    && account_id(e) == account_id(chosen)
            });
        if same.len() > 1 && !one {
            return Err(Why::Ambiguous);
        }
        Ok(chosen)
    }

    /// Whether the chosen event credits.
    fn credit(
        &self,
        label: GrantLabel,
        j: &Judged,
        e: &Event,
        reads: Reads,
    ) -> Result<Credited, Why> {
        if e.change == Change::Removed {
            return Err(Why::TakenOff);
        }
        match e.label_id.as_deref() {
            None => return Err(Why::NoId),
            Some(id) if id != self.pin => return Err(Why::OtherLabel),
            Some(_) => {}
        }
        let event_id = e.event_id.as_deref().filter(|id| !id.is_empty());
        let by = e.by.as_ref().filter(|a| !a.login.is_empty());
        let (Some(event_id), Some(by), Some(by_id)) = (event_id, by, account_id(e)) else {
            return Err(Why::NoId);
        };
        if self.approvers.is_bot(by) {
            return Err(Why::Factory);
        }
        if self.approvers.is_millwright(by) {
            return Err(Why::Millwright);
        }
        if !self.approvers.allowed.contains(by_id) {
            return Err(Why::NotAllowed);
        }
        let at = e.at.ok_or(Why::Unordered)?;
        moved_since(j.transfer, at)?;
        if reads.unspent() {
            spent(j.consumed, at)?;
        }
        Ok(Credited {
            proof: Proof::LabelEvent,
            by: by.login.clone(),
            by_id: by_id.to_string(),
            at,
            event_id: event_id.to_string(),
            label,
            label_id: self.pin.to_string(),
        })
    }
}

fn verdict(r: Result<Credited, Why>) -> Credit {
    match r {
        Ok(c) => Credit::Credited(c),
        Err(w) => Credit::Not(w),
    }
}

impl Credits {
    fn lookup(
        &self,
        issue: u64,
        label: GrantLabel,
        reads: Reads,
    ) -> Result<(&Judged, Span<'_>), Why> {
        let j = self.issues.get(&issue).ok_or(Why::NotJudged)?;
        let r = j.labels.get(&label).ok_or(Why::NotJudged)?;
        let pin = r.pin.as_deref().map_err(|w| *w)?;
        if reads.carried() {
            j.carries(label)?;
        }
        let events = r.events.as_deref().map_err(|w| *w)?;
        Ok((
            j,
            Span {
                pin,
                events,
                approvers: &self.approvers,
            },
        ))
    }

    /// The rule on the newest of the events `keep` keeps.
    fn newest(
        &self,
        issue: u64,
        label: GrantLabel,
        reads: Reads,
        keep: impl Fn(&Event) -> bool,
    ) -> Result<Credited, Why> {
        let (j, span) = self.lookup(issue, label, reads)?;
        let events: Vec<&Event> = span.events.iter().filter(|e| keep(e)).collect();
        let chosen = *events.last().ok_or(Why::NoEvent)?;
        span.credit(label, j, span.alone(&events, chosen)?, reads)
    }

    /// Whether the newest event of `label` is an application that credits.
    pub fn standing(&self, issue: u64, label: GrantLabel) -> Credit {
        verdict(self.newest(issue, label, Reads::Now, |_| true))
    }

    /// `standing` of a driver label, which a start does not use up: it
    /// chooses the driver and grants nothing. Any other label reads as
    /// `standing` reads it.
    pub fn driver_standing(&self, issue: u64, label: GrantLabel) -> Credit {
        let reads = match label {
            GrantLabel::Lean | GrantLabel::Classic => Reads::Choice,
            _ => Reads::Now,
        };
        verdict(self.newest(issue, label, reads, |_| true))
    }

    /// `standing`, but a removal by the factory's own account does not take
    /// the label off: an epic's ready label stands after tehas takes it off,
    /// so the issue need not carry it. No start uses it up: a plan session
    /// on the epic marks the issue, and its parts keep the grant.
    pub fn standing_past_bot(&self, issue: u64, label: GrantLabel) -> Credit {
        let stands = self.newest(issue, label, Reads::Past, |e| {
            !(e.change == Change::Removed
                && e.by.as_ref().is_some_and(|a| self.approvers.is_bot(a)))
        });
        verdict(stands.and_then(|c| self.still_on(issue, label).map(|()| c)))
    }

    /// Whether what `issue` carries agrees with its history of `label`: one
    /// that the history has on is on. Where it is not, a removal is on no
    /// record, which is a doubt about every approval by it and no end. An issue
    /// outside the open work whose labels nobody asked for yet passes, and is
    /// asked last ([`Credits::labels_open`]).
    fn still_on(&self, issue: u64, label: GrantLabel) -> Result<(), Why> {
        let Some(j) = self
            .issues
            .get(&issue)
            .filter(|_| self.on_record(issue, label))
        else {
            return Ok(());
        };
        match &j.seen {
            None => Ok(()),
            Some(None) => Err(Why::CarriedUnknown),
            Some(Some(on)) if on.iter().any(|n| same_name(n, label.name())) => Ok(()),
            Some(Some(_)) => Err(Why::OffUnexplained),
        }
    }

    /// Whether the history of `issue` has `label` on: no removal is in its
    /// newest second.
    fn on_record(&self, issue: u64, label: GrantLabel) -> bool {
        let Ok((_, span)) = self.lookup(issue, label, Reads::Past) else {
            return false;
        };
        let newest = span.events.last().map(|e| e.at);
        newest.is_some_and(|at| {
            let mut last = span.events.iter().filter(|e| e.at == at);
            last.all(|e| e.change == Change::Applied)
        })
    }

    /// Whether what `issue`, outside the open work, carries now is still to ask
    /// before work begins on its ready label.
    pub fn labels_open(&self, issue: u64) -> bool {
        let asked = self.issues.get(&issue).is_none_or(|j| j.seen.is_some());
        !asked && self.on_record(issue, GrantLabel::Ready)
    }

    /// Take the labels `issue` carries now, None when they were not read.
    pub fn read_labels(&mut self, issue: u64, names: Option<Vec<String>>) {
        if let Some(j) = self.issues.get_mut(&issue) {
            j.seen = Some(names);
        }
    }

    /// Whether the newest application of `label` credits, a removal since
    /// or not, carried or not, used up by a start or not: who asked for a
    /// plan.
    pub fn last_application(&self, issue: u64, label: GrantLabel) -> Credit {
        verdict(
            self.lookup(issue, label, Reads::Past)
                .and_then(|(j, span)| {
                    let all: Vec<&Event> = span.events.iter().collect();
                    let chosen = span
                        .events
                        .iter()
                        .rev()
                        .find(|e| e.change == Change::Applied)
                        .ok_or(Why::NoEvent)?;
                    span.credit(label, j, span.alone(&all, chosen)?, Reads::Past)
                }),
        )
    }

    /// Whether the only event of `label` after `credited`'s time is one
    /// application by the factory's own account, of the label's pin: the
    /// bot's ready that a plan's start follows. Grants nothing: it says only
    /// that no one touched the label since the person's credited request.
    pub fn factory_sole_since(&self, issue: u64, label: GrantLabel, credited: &Credited) -> bool {
        let Ok((_, span)) = self.lookup(issue, label, Reads::Past) else {
            return false;
        };
        let mut after = span
            .events
            .iter()
            .filter(|e| e.at.is_some_and(|t| t > credited.at));
        match (after.next(), after.next()) {
            (Some(e), None) => {
                e.change == Change::Applied
                    && e.label_id.as_deref() == Some(span.pin)
                    && e.by.as_ref().is_some_and(|a| self.approvers.is_bot(a))
            }
            _ => false,
        }
    }

    /// Who applied `label` and when, when its newest event is that
    /// application, alone in its second and of the label's pin, with the
    /// ids a proof needs. It grants nothing: it names the account a refusal
    /// is about, for the caller's line.
    pub fn applier(&self, issue: u64, label: GrantLabel) -> Option<(String, i64)> {
        self.applied(issue, label)
            .map(|(by, at)| (by.login.clone(), at))
    }

    /// [`Credits::applier`], when that account is the millwright: the
    /// millwright's application, for the caller's own rule. The factory's
    /// own account is the millwright when the millwright is named by its
    /// login.
    pub fn millwright_applier(&self, issue: u64, label: GrantLabel) -> Option<(String, i64)> {
        self.applied(issue, label)
            .filter(|(by, _)| self.approvers.is_millwright(by))
            .map(|(by, at)| (by.login.clone(), at))
    }

    fn applied(&self, issue: u64, label: GrantLabel) -> Option<(&Account, i64)> {
        let (_, span) = self.lookup(issue, label, Reads::Past).ok()?;
        let all: Vec<&Event> = span.events.iter().collect();
        let e = span.alone(&all, all.last()?).ok()?;
        let by = e.by.as_ref().filter(|a| !a.login.is_empty())?;
        let at = e.at?;
        (e.change == Change::Applied
            && e.label_id.as_deref() == Some(span.pin)
            && e.event_id.as_deref().is_some_and(|i| !i.is_empty())
            && account_id(e).is_some())
        .then_some((by, at))
    }

    /// Whether an approval of `issue` given at `since` by something other
    /// than its own label, a comment or the ready label of its epic, still
    /// stands for it. A removal of `tehas:ready` from the issue then or later
    /// ends it, unless a person who may approve put the label on again after
    /// the removal. A history that was not read whole, or that holds an event
    /// of the label with no time, ends it too; one with no event of the label
    /// does not.
    pub fn outlasts(&self, issue: u64, since: i64) -> Result<(), Ended> {
        self.kept_on(issue, GrantLabel::Ready, since)
    }

    /// [`Credits::outlasts`] for an approval that a person gave at `since`
    /// with their own `tehas:blocked`, and that a cycle started on. That label
    /// is asked for from the approval on. The ready label is from the moment on
    /// that the start took blocked off ([`Credits::taken_up`]): the two are
    /// swapped by hand in one second or in either order.
    pub fn outlasts_blocked(&self, issue: u64, since: i64) -> Result<(), Ended> {
        self.kept_on(issue, GrantLabel::Blocked, since)?;
        let started = self.taken_up(issue, GrantLabel::Blocked, since);
        let started = started.ok_or(Ended::Unread(Why::TakenUpUnseen))?;
        self.kept_on(issue, GrantLabel::Ready, started)
    }

    /// When the factory first took `label` off `issue` at `since` or later,
    /// which is when it began what the label asked for, by the site's clock.
    fn taken_up(&self, issue: u64, label: GrantLabel, since: i64) -> Option<i64> {
        let (_, span) = self.lookup(issue, label, Reads::Past).ok()?;
        let ours = |e: &&Event| e.change == Change::Removed && !self.removal_ends(e);
        let offs = span.events.iter().filter(ours).filter_map(|e| e.at);
        offs.filter(|at| *at >= since).min()
    }

    /// Since when a removal of the ready label ends what was begun on the
    /// label event `id` on `issue`, by the site's clock: from that event on
    /// where it is of ready, and from the moment on that the factory took it
    /// up where it is of another label, which a person may swap ready for in
    /// one second or in either order.
    pub fn begun_since(&self, issue: u64, id: &str) -> Result<i64, Ended> {
        match self
            .given(issue, id)
            .ok_or(Ended::Unread(Why::EventUnfound))?
        {
            (GrantLabel::Ready, at) => Ok(at),
            (label, at) => {
                (self.taken_up(issue, label, at)).ok_or(Ended::Unread(Why::TakenUpUnseen))
            }
        }
    }

    /// [`Credits::begun_since`] on a host that only reads, which takes no label
    /// off: from the label event itself on, while that label is on and nobody
    /// took it off since.
    pub fn begun_since_read_only(&self, issue: u64, id: &str) -> Result<i64, Ended> {
        let begun = self.begun_since(issue, id);
        if begun != Err(Ended::Unread(Why::TakenUpUnseen)) {
            return begun;
        }
        let given = self.given(issue, id);
        let on = given.filter(|(label, at)| self.never_off(issue, *label, *at));
        on.map_or(begun, |(_, at)| Ok(at))
    }

    /// Whether `issue` carries `label` and no removal of it at `since` or
    /// later, or at no known time, is in its history.
    fn never_off(&self, issue: u64, label: GrantLabel, since: i64) -> bool {
        let Ok((j, span)) = self.lookup(issue, label, Reads::Past) else {
            return false;
        };
        let off = |e: &Event| e.change == Change::Removed && e.at.is_none_or(|at| at >= since);
        j.carries(label).is_ok() && !span.events.iter().any(off)
    }

    /// The label that the event `id` on `issue` is of, and when it was.
    fn given(&self, issue: u64, id: &str) -> Option<(GrantLabel, i64)> {
        let judged = self.issues.get(&issue)?;
        let of = |(l, r): (&GrantLabel, &LabelRead)| {
            let mut events = r.events.as_ref().ok()?.iter();
            let given = events.find(|e| e.event_id.as_deref() == Some(id))?;
            Some((*l, given.at?))
        };
        judged.labels.iter().find_map(of)
    }

    /// [`Credits::outlasts`] for an approval that `issue` has from the ready
    /// label of `epic`: a removal from either ends it, and a later label on
    /// either gives it anew. A label a person put on the issue itself since
    /// `since` is an approval of its own, which the epic does not end. When
    /// only the epic was approved anew, the answer is the time of that.
    pub fn outlasts_epic(&self, issue: u64, epic: u64, since: i64) -> Result<Option<i64>, EndedOn> {
        if self.approved_since(issue, since) {
            return Ok(None);
        }
        let anew = self.kept_among(&[issue, epic], GrantLabel::Ready, since)?;
        Ok(anew.and_then(|(on, at)| (on != issue).then_some(at)))
    }

    /// Whether a person who may approve put the ready label on `issue` itself
    /// at `since` or later, and no removal ended that.
    pub fn approved_since(&self, issue: u64, since: i64) -> bool {
        let ready = GrantLabel::Ready;
        let read = self.lookup(issue, ready, Reads::Past);
        read.is_ok_and(|(j, span)| span.applied(ready, j, |at| at >= Some(since)))
            && self.outlasts(issue, since).is_ok()
    }

    /// Whether the history of `issue` holds the label event `id`, None when
    /// it was not read whole.
    pub fn holds_event(&self, issue: u64, id: &str) -> Option<bool> {
        let ids = self.issues.get(&issue)?.event_ids.as_ref()?;
        Some(ids.contains(id))
    }

    /// The issue whose history holds the label event `id`.
    pub fn event_on(&self, id: &str) -> Option<u64> {
        let mut issues = self.issues.keys().copied();
        issues.find(|n| self.holds_event(*n, id) == Some(true))
    }

    /// Who had put `label` on `issue` as it stood at `at`. What the factory
    /// takes off is taken off for what was asked, also where the site's clock
    /// puts that before `at`.
    pub fn asked_by(&self, issue: u64, label: GrantLabel, at: i64) -> AskedBy {
        let Ok((j, span)) = self.lookup(issue, label, Reads::Past) else {
            return AskedBy::Unsaid;
        };
        let on = span.events.iter().rev().find(|e| match e.change {
            Change::Applied => e.at <= Some(at),
            Change::Removed => e.at < Some(at) && self.removal_ends(e),
        });
        let mill = |a: &Account| self.approvers.is_millwright(a);
        match on.filter(|e| e.change == Change::Applied) {
            Some(e) if span.credit(label, j, e, Reads::Past).is_ok() => AskedBy::Person,
            Some(e) if e.by.as_ref().is_some_and(mill) => AskedBy::Millwright,
            _ => AskedBy::Unsaid,
        }
    }

    /// Whether no removal of `label` since `since` ends an approval, or one by
    /// an account that may approve came after it: of the label, or of ready
    /// for either. A removal in the second of such an application is before or
    /// after it, which no read says.
    fn kept_on(&self, issue: u64, label: GrantLabel, since: i64) -> Result<(), Ended> {
        let kept = self.kept_among(&[issue], label, since);
        kept.map(drop).map_err(|(_, ended)| ended)
    }

    /// [`Credits::kept_by_record`], and each of `issues` still carries the label
    /// where its history has it on.
    fn kept_among(
        &self,
        issues: &[u64],
        label: GrantLabel,
        since: i64,
    ) -> Result<Option<(u64, i64)>, EndedOn> {
        let anew = self.kept_by_record(issues, label, since)?;
        for &n in issues {
            (self.still_on(n, label)).map_err(|why| (n, Ended::Unread(why)))?;
        }
        Ok(anew)
    }

    /// [`Credits::kept_on`] over the histories of all of `issues`: the first
    /// of them approved anew after the newest removal, and when, or None
    /// where nothing was taken off.
    fn kept_by_record(
        &self,
        issues: &[u64],
        label: GrantLabel,
        since: i64,
    ) -> Result<Option<(u64, i64)>, EndedOn> {
        let span = |n, l| match self.lookup(n, l, Reads::Past) {
            Ok(read) => Ok(Some(read)),
            Err(Why::NoEvent) => Ok(None),
            Err(why) => Err((n, Ended::Unread(why))),
        };
        let mut newest: Option<(u64, &Event)> = None;
        for &n in issues {
            let Some((_, read)) = span(n, label)? else {
                continue;
            };
            let mut since_then = read.events.iter().rev().filter(|e| e.at >= Some(since));
            let off = since_then.find(|e| self.removal_ends(e));
            if let Some(off) = off.filter(|e| newest.is_none_or(|(_, o)| e.at > o.at)) {
                newest = Some((n, off));
            }
        }
        let Some((on, off)) = newest else {
            return Ok(None);
        };
        let mut same_second = false;
        for &n in issues {
            for l in BTreeSet::from([label, GrantLabel::Ready]) {
                let Some((j, read)) = span(n, l)? else {
                    continue;
                };
                if let Some(at) = read.anew(l, j, off.at) {
                    return Ok(Some((n, at)));
                }
                same_second |= read.applied(l, j, |at| at == off.at);
            }
        }
        if same_second {
            return Err((on, Ended::Unread(Why::Ambiguous)));
        }
        let by = off.by.as_ref().map(|a| a.login.clone());
        Err((on, Ended::TakenOff(label, by.unwrap_or_default())))
    }

    /// Whether no approval of `issue` was taken off it with none given on it
    /// since: what an approval that comes from no account of the site, the
    /// host's, asks. The two labels that approve a start are read, and one
    /// stands in for the other: a person who swaps them approves by the one
    /// that is on. A label that an account put on which may not approve was
    /// no approval; one the millwright or the factory put on stands for one.
    /// Where no label is pinned, none ever approved. A history that was not
    /// read whole says nothing, and neither does one with an event of the
    /// label that has no time.
    pub fn approval_kept(&self, issue: u64) -> Result<(), Ended> {
        self.not_withdrawn(issue, GrantLabel::Ready, GrantLabel::Blocked)?;
        self.not_withdrawn(issue, GrantLabel::Blocked, GrantLabel::Ready)
    }

    fn not_withdrawn(&self, issue: u64, label: GrantLabel, other: GrantLabel) -> Result<(), Ended> {
        let (j, span) = match self.lookup(issue, label, Reads::Past) {
            Ok(read) => read,
            Err(Why::NoEvent | Why::NoPin) => return Ok(()),
            // A host from before that label was pinned.
            Err(Why::LabelNotPinned | Why::LabelGone) if label == GrantLabel::Blocked => {
                return Ok(());
            }
            Err(why) => return Err(Ended::Unread(why)),
        };
        // With no account on record none can be told from a stranger.
        let approval = |e: &Event| {
            self.approvers.allowed.is_empty()
                || !matches!(span.credit(label, j, e, Reads::Past), Err(Why::NotAllowed))
        };
        let ended = span.events.iter().enumerate().rev().find(|(i, off)| {
            let mut before = span.events[..*i].iter().rev();
            let on = before.find(|e| e.change == Change::Applied);
            self.removal_ends(off) && on.is_none_or(approval)
        });
        let Some((_, off)) = ended else {
            return Ok(());
        };
        if span.applied(label, j, |at| at > off.at) || self.stood(issue, other, off.at) {
            return Ok(());
        }
        if span.applied(label, j, |at| at == off.at) {
            return Err(Ended::Unread(Why::Ambiguous));
        }
        let by = off.by.as_ref().map(|a| a.login.clone());
        Err(Ended::TakenOff(label, by.unwrap_or_default()))
    }

    /// Whether an application of `label` by an account that may approve was on
    /// the issue at `at`, or came then or later, and no removal since ended it.
    fn stood(&self, issue: u64, label: GrantLabel, at: Option<i64>) -> bool {
        let Ok((j, span)) = self.lookup(issue, label, Reads::Past) else {
            return false;
        };
        span.events.iter().enumerate().any(|(i, on)| {
            let since = &span.events[i + 1..];
            span.credit(label, j, on, Reads::Past).is_ok()
                && !since.iter().any(|e| self.removal_ends(e))
                && (on.at >= at
                    || !since
                        .iter()
                        .any(|e| e.change == Change::Removed && e.at < at))
        })
    }

    /// Whether no comment holds `issue` against an approval given at `since`,
    /// as [`Credits::outlasts`] asks it of the label. A hold in that second or
    /// later ends the approval, unless a person who may approve applied
    /// `tehas:ready` after it. Comments nobody read are a doubt, and so is an
    /// author whose standing decides and was not read; a doubt holds.
    pub fn unheld(&self, issue: u64, since: i64) -> Result<(), Ended> {
        let Some(HoldRead::Read(_)) = self.issues.get(&issue).map(|j| &j.hold) else {
            return Err(Ended::Unread(Why::HoldUnread));
        };
        let newest = self.newest_hold(issue, false);
        if let Some(h) = newest.filter(|h| self.holds_on(issue, since, h)) {
            return Err(Ended::Held(h.by.clone()));
        }
        if !self.open_asks(issue, since).is_empty() {
            return Err(Ended::Unread(Why::HoldUnread));
        }
        Ok(())
    }

    /// [`Credits::unheld`] for an approval that `issue` has from the ready
    /// label of `epic`, as [`Credits::outlasts_epic`] asks it of the label: a
    /// hold on either ends it, and a later label on either gives it anew. When
    /// only the epic was approved anew, the answer is the time of that.
    pub fn unheld_epic(&self, issue: u64, epic: u64, since: i64) -> Result<Option<i64>, EndedOn> {
        if self.approved_since(issue, since) {
            return (self.unheld(issue, since)).map_or_else(|e| Err((issue, e)), |()| Ok(None));
        }
        let holds = [issue, epic].map(|n| self.newest_hold(n, true));
        let newest = holds.into_iter().flatten().map(|h| h.at).max();
        let ready = GrantLabel::Ready;
        let given = self.lookup(epic, ready, Reads::Past).ok();
        let anew = newest
            .filter(|at| *at >= since)
            .and_then(|at| given.and_then(|(j, span)| span.anew(ready, j, Some(at))));
        for n in [epic, issue] {
            let since = anew.unwrap_or(since);
            self.unheld(n, since).map_err(|e| (n, e))?;
        }
        Ok(anew)
    }

    /// The newest hold comment on `issue` that is known to count, or that
    /// `may` count as far as nobody asked about its author.
    fn newest_hold(&self, issue: u64, may: bool) -> Option<&Hold> {
        let Some(HoldRead::Read(holds)) = self.issues.get(&issue).map(|j| &j.hold) else {
            return None;
        };
        let known =
            (holds.asks.iter()).filter(|(id, _)| self.standings.get(*id).copied().unwrap_or(may));
        (holds.counts.iter())
            .chain(known.map(|(_, h)| h))
            .max_by_key(|h| h.at)
    }

    /// Whether a hold comment that counts ends an approval of `issue` given
    /// at `since`.
    fn holds_on(&self, issue: u64, since: i64, hold: &Hold) -> bool {
        hold.at >= since
            && !(self.lookup(issue, GrantLabel::Ready, Reads::Past))
                .is_ok_and(|(j, span)| span.applied(GrantLabel::Ready, j, |on| on > Some(hold.at)))
    }

    /// The account ids of the authors, newest comment first, whose standing
    /// is not known and whose hold comments on `issue` would end an approval
    /// given at `since`.
    fn open_asks(&self, issue: u64, since: i64) -> Vec<&str> {
        let Some(HoldRead::Read(holds)) = self.issues.get(&issue).map(|j| &j.hold) else {
            return Vec::new();
        };
        let mut open: Vec<_> = (holds.asks.iter())
            .filter(|(id, h)| !self.standings.contains_key(*id) && self.holds_on(issue, since, h))
            .collect();
        open.sort_by_key(|(_, h)| std::cmp::Reverse(h.at));
        open.into_iter().map(|(id, _)| id.as_str()).collect()
    }

    /// The accounts whose standing decides whether the approval of `issue`
    /// given at `since` is held: none while a hold comment that counts ends
    /// it already.
    pub fn hold_asks(&self, issue: u64, since: i64) -> Vec<&str> {
        match self.unheld(issue, since) {
            Err(Ended::Unread(_)) => self.open_asks(issue, since),
            _ => Vec::new(),
        }
    }

    /// Take what the site says an account may do. One it does not know holds
    /// nothing; any other failed read leaves its hold comments a doubt.
    pub fn told_standing(&mut self, id: &str, got: &Got<tehas_ports::Standing>) {
        let counts = match got {
            Ok(s) => *s >= HOLDS_FROM,
            Err(tehas_ports::Outcome::NotFound) => false,
            Err(_) => return,
        };
        self.standings.insert(id.to_string(), counts);
    }

    /// Each issue whose approval comments are all of accounts that may not
    /// approve, with those accounts, the newest comment's first.
    pub fn comments_refused(&self) -> impl Iterator<Item = (u64, &[tehas_ports::Account])> {
        self.issues.iter().filter_map(|(n, j)| match &j.approve {
            Some(Approval::Failed(note, Why::CommentAuthor)) => Some((*n, note.authors.as_slice())),
            _ => None,
        })
    }

    /// When the comment was given that would start `issue`, were it known
    /// that nothing holds it.
    pub fn comment_in_doubt(&self, issue: u64) -> Option<i64> {
        match &self.issues.get(&issue)?.approve {
            Some(Approval::Stands(n))
                if matches!(self.start_credit(issue), Credit::Not(Why::HoldUnread)) =>
            {
                Some(n.at)
            }
            _ => None,
        }
    }

    /// Whether a read is still to be asked for that decides
    /// [`Credits::unheld`]: the comments, or what an author of one may do.
    pub fn holds_open(&self, issue: u64, since: i64) -> bool {
        match self.issues.get(&issue).map(|j| &j.hold) {
            Some(HoldRead::NotAsked) => true,
            _ => !self.hold_asks(issue, since).is_empty(),
        }
    }

    /// Whether the comments of `issue` were asked for its holds.
    pub fn holds_asked(&self, issue: u64) -> bool {
        (self.issues.get(&issue)).is_some_and(|j| j.hold != HoldRead::NotAsked)
    }

    /// Take the comments of `issue` for its holds, None when the poll could
    /// not ask for them.
    pub fn read_holds(&mut self, issue: u64, comments: Option<&Got<Whole<Comment>>>) {
        let hold = comments.map_or(HoldRead::Unread, |c| HoldRead::of(c, &self.approvers));
        if let Some(j) = self.issues.get_mut(&issue) {
            j.hold = hold;
        }
    }

    /// Whether `e` is a removal that ends an approval: by any account but the
    /// factory's own, which takes labels off as it works, and by one the
    /// history does not name.
    fn removal_ends(&self, e: &Event) -> bool {
        e.change == Change::Removed && !e.by.as_ref().is_some_and(|a| self.approvers.is_bot(a))
    }

    /// Whether the issue's labels were read whole.
    pub fn labels_whole(&self, issue: u64) -> bool {
        self.issues.get(&issue).is_some_and(|j| j.carried.is_some())
    }

    /// How far a start that begins now uses up the issue's applications:
    /// the newest time of an event of any granting label in its whole
    /// history. None when its history was not read whole or holds none.
    pub fn used_through(&self, issue: u64) -> Option<i64> {
        self.issues.get(&issue).and_then(|j| j.newest_grant)
    }

    /// What credits a start: the ready label, or the blocked label when the
    /// issue does not carry ready. Ready carried and not credited credits
    /// nothing, with ready's reason. With no label event crediting, a
    /// person's comment that names the sum of the issue's title and text as
    /// written credits the start, when the poll read the comments for it. A
    /// move of the issue takes such a comment with it as it does a label, and
    /// a removal of the ready label ([`Credits::outlasts`]) or a hold comment
    /// ([`Credits::unheld`]) ends it.
    pub fn start_credit(&self, issue: u64) -> Credit {
        let Some(j) = self.issues.get(&issue) else {
            return Credit::Not(Why::NotJudged);
        };
        let ready = self.standing(issue, GrantLabel::Ready);
        let (label, credit) = if ready.credited().is_some() || j.ready_carried {
            (GrantLabel::Ready, ready)
        } else {
            (
                GrantLabel::Blocked,
                self.standing(issue, GrantLabel::Blocked),
            )
        };
        if credit.credited().is_some() {
            return credit;
        }
        // The comment path, when the poll read the comments of this issue.
        // It needs the label's pin and that the issue carries it: the
        // events are what a comment stands in for.
        match &j.approve {
            Some(Approval::Stands(n)) => match (self.pin_only(issue, label), &n.by) {
                (Some(pin), Some(by)) if by.id.is_some() => {
                    let stands = moved_since(j.transfer, n.at).and_then(|()| {
                        let stands = self.outlasts(issue, n.at);
                        let stands = stands.and_then(|()| self.unheld(issue, n.at));
                        stands.map_err(|ended| match ended {
                            Ended::TakenOff(..) => Why::CommentTakenOff,
                            Ended::Held(_) => Why::CommentHeld,
                            Ended::Unread(why) => why,
                        })
                    });
                    verdict(stands.map(|()| Credited {
                        proof: Proof::Comment,
                        by: by.login.clone(),
                        by_id: by.id.clone().unwrap_or_default(),
                        at: n.at,
                        event_id: n.id.clone(),
                        label,
                        label_id: pin.to_string(),
                    }))
                }
                _ => credit,
            },
            Some(Approval::Failed(_, w)) => Credit::Not(*w),
            Some(Approval::Unread) => Credit::Not(Why::CommentUnread),
            Some(Approval::Capped) => Credit::Not(Why::CommentCapped),
            Some(Approval::MarkUnread) => Credit::Not(Why::CommentMarkUnread),
            _ => credit,
        }
    }

    /// The pin of a label of an issue, when the issue carries it and the
    /// pin stands: the comment path needs the pin alone, where a label
    /// start needs the events beside it.
    fn pin_only(&self, issue: u64, label: GrantLabel) -> Option<&str> {
        let j = self.issues.get(&issue)?;
        let pin = j.labels.get(&label)?.pin.as_deref().ok()?;
        j.carries(label).ok()?;
        Some(pin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use GrantLabel::{Blocked, Plan, Ready};

    fn pin(l: GrantLabel) -> String {
        format!("LA_{}", l as usize)
    }

    fn pinned() -> BTreeMap<String, String> {
        GrantLabel::ALL
            .into_iter()
            .map(|l| (l.name().to_string(), pin(l)))
            .collect()
    }

    fn pins() -> PinState {
        PinState(Pins::Read(pinned()))
    }

    fn marks() -> MarksRead {
        MarksRead {
            before: MarkRead::Whole(pinned()),
            after: MarkRead::Whole(pinned()),
        }
    }

    fn who(login: &str) -> Option<Account> {
        Some(Account {
            login: login.to_string(),
            id: Some(format!("U_{login}")),
            person: false,
        })
    }

    fn event(change: Change, l: GrantLabel, ev: &str, login: &str, at: i64) -> Event {
        Event {
            change,
            label: l.name().to_string(),
            label_id: Some(pin(l)),
            event_id: Some(ev.to_string()),
            by: who(login),
            at: Some(at),
        }
    }

    fn on(l: GrantLabel, ev: &str, login: &str, at: i64) -> Event {
        event(Change::Applied, l, ev, login, at)
    }

    fn off(l: GrantLabel, ev: &str, login: &str, at: i64) -> Event {
        event(Change::Removed, l, ev, login, at)
    }

    fn issue(carried: &[GrantLabel], history: Vec<Event>) -> Issue {
        Issue {
            number: 7,
            carried: Carried::Whole(carried.iter().map(|l| l.name().to_string()).collect()),
            history: History::Whole(history),
            transfer: Transfer::NoneSeen,
            consumed: Consumed::Never,
            approve: None,
            hold: HoldRead::Read(Holds::default()),
            board: None,
        }
    }

    fn approvers() -> Approvers {
        Approvers {
            allowed: ["U_ann", "U_bob"].map(String::from).into(),
            unrecorded: Default::default(),
            bot: who("factory-bot").expect("account"),
            millwright: who("mill"),
        }
    }

    fn judged(i: Issue) -> Credits {
        judge_issues(&pins(), &marks(), &approvers(), &[i])
    }

    fn why(c: Credit) -> Option<Why> {
        match c {
            Credit::Credited(_) => None,
            Credit::Not(w) => Some(w),
        }
    }

    fn standing(i: Issue, l: GrantLabel) -> Option<Why> {
        why(judged(i).standing(7, l))
    }

    fn ready_on() -> Issue {
        issue(&[Ready], vec![on(Ready, "E1", "ann", 100)])
    }

    #[test]
    fn the_labels_are_the_granting_names_in_order() {
        for (i, l) in GrantLabel::ALL.into_iter().enumerate() {
            assert_eq!(l as usize, i);
            assert_eq!(l.name(), GRANTING[i]);
            assert_eq!(GrantLabel::named(GRANTING[i]), Some(l));
        }
        assert_eq!(GrantLabel::named("bug"), None);
    }

    #[test]
    fn a_standing_application_credits_with_its_proof() {
        let c = judged(ready_on()).standing(7, Ready);
        let c = c.credited().expect("credited");
        assert_eq!(c.proof(), Proof::LabelEvent);
        assert_eq!(c.by(), "ann");
        assert_eq!(c.by_id(), "U_ann");
        assert_eq!(c.at(), 100);
        assert_eq!(c.event_id(), "E1");
        assert_eq!(c.label(), Ready);
        assert_eq!(c.label_id(), pin(Ready));
    }

    /// The #4020 fixture judged with the board's own ids `board`: the
    /// label was deleted, recreated and re-pinned between the board read
    /// and the marks read, so the pins, both marks reads and the newest
    /// application sit on the new id while the board may still have seen
    /// the old label object on the issue.
    fn recreated_with_board(board: Option<BTreeMap<String, String>>) -> Credit {
        let mut p = pinned();
        p.insert(Ready.name().to_string(), "LA_new".to_string());
        let mut e = on(Ready, "E1", "ann", 100);
        e.label_id = Some("LA_new".to_string());
        let mut i = issue(&[Ready], vec![e]);
        i.board = board;
        judge_issues(
            &PinState(Pins::Read(p.clone())),
            &MarksRead {
                before: MarkRead::Whole(p.clone()),
                after: MarkRead::Whole(p),
            },
            &approvers(),
            &[i],
        )
        .standing(7, Ready)
    }

    fn board_at(name: &str, id: &str) -> BTreeMap<String, String> {
        [(name.to_string(), id.to_string())].into_iter().collect()
    }

    #[test]
    fn the_judge_refuses_a_recreated_label_the_board_saw_under_another_id() {
        // The board read named the label with the old id: the credit of
        // the recreated one waits for the next poll, whose board read saw
        // the new one. A delete and recreate after the board's read is
        // caught only there, by the carried-name check.
        assert_eq!(
            why(recreated_with_board(Some(board_at(Ready.name(), "LA_old")))),
            Some(Why::PinChangedAtBoard)
        );
    }

    #[test]
    fn the_judge_credits_a_recreated_label_whose_board_id_is_the_pin() {
        let c = recreated_with_board(Some(board_at(Ready.name(), "LA_new")));
        let c = c.credited().expect("the board saw the pinned label");
        assert_eq!(c.label_id(), "LA_new");
    }

    #[test]
    fn the_judge_credits_when_the_board_withheld_the_list() {
        // The read gave no list at all: no id is enforced, and the credit
        // stands on the pins and the marks reads.
        let c = recreated_with_board(None);
        assert!(c.credited().is_some(), "no ids enforce nothing");
    }

    #[test]
    fn the_judge_refuses_a_board_answer_that_carries_no_entries() {
        // The answer carries the marks list with no entries: it cannot be
        // told from one that dropped the entries, and the issue carries
        // ready, so no credit stands on the pins and the marks reads
        // alone (#4112).
        assert_eq!(
            why(recreated_with_board(Some(BTreeMap::new()))),
            Some(Why::BoardMarksEmpty)
        );
    }

    #[test]
    fn a_board_answer_with_no_entries_enforces_nothing_on_an_issue_read_without_labels() {
        // The board saw no marks on an issue the label read also shows
        // without labels: the two reads agree, nothing stands to be
        // enforced, and the answer is accepted rather than refused.
        let mut i = issue(&[], vec![on(Ready, "E1", "ann", 100)]);
        i.board = Some(BTreeMap::new());
        assert_eq!(standing(i, Ready), Some(Why::NotCarried));
    }

    #[test]
    fn the_judge_refuses_no_entries_when_the_labels_are_unknown() {
        // The issue's labels were not read whole: the empty list may have
        // dropped an entry, so the answer is refused rather than trusted.
        let mut i = issue(&[Ready], vec![on(Ready, "E1", "ann", 100)]);
        i.carried = Carried::Unknown;
        i.board = Some(BTreeMap::new());
        assert_eq!(standing(i, Ready), Some(Why::BoardMarksEmpty));
    }

    #[test]
    fn the_board_check_leaves_a_label_it_does_not_name_to_the_other_reads() {
        // The board names another label only: absent from the board, the
        // credit stands on the pins and the marks reads as before.
        let c = recreated_with_board(Some(board_at("bug", "LA_b")));
        assert!(c.credited().is_some());
    }

    #[test]
    fn no_pin_file_grants_nothing() {
        let c = judge_issues(
            &PinState(Pins::NoFile),
            &marks(),
            &approvers(),
            &[ready_on()],
        );
        assert_eq!(why(c.standing(7, Ready)), Some(Why::NoPin));
    }

    #[test]
    fn unreadable_pins_grant_nothing() {
        let c = judge_issues(
            &PinState(Pins::Unreadable),
            &marks(),
            &approvers(),
            &[ready_on()],
        );
        assert_eq!(why(c.standing(7, Ready)), Some(Why::PinsUnreadable));
    }

    #[test]
    fn a_label_with_no_pin_grants_nothing() {
        let mut p = pinned();
        p.remove(Ready.name());
        let c = judge_issues(
            &PinState(Pins::Read(p)),
            &marks(),
            &approvers(),
            &[ready_on()],
        );
        assert_eq!(why(c.standing(7, Ready)), Some(Why::LabelNotPinned));
    }

    #[test]
    fn marks_unread_in_either_read_grant_nothing() {
        for m in [
            MarksRead {
                before: MarkRead::Unread,
                after: MarkRead::Whole(pinned()),
            },
            MarksRead {
                before: MarkRead::Whole(pinned()),
                after: MarkRead::Unread,
            },
        ] {
            let c = judge_issues(&pins(), &m, &approvers(), &[ready_on()]);
            assert_eq!(why(c.standing(7, Ready)), Some(Why::MarksUnread));
        }
    }

    #[test]
    fn a_label_gone_from_the_marks_grants_nothing() {
        let mut m = pinned();
        m.remove(Ready.name());
        let m = MarksRead {
            before: MarkRead::Whole(m.clone()),
            after: MarkRead::Whole(m),
        };
        let c = judge_issues(&pins(), &m, &approvers(), &[ready_on()]);
        assert_eq!(why(c.standing(7, Ready)), Some(Why::LabelGone));
    }

    #[test]
    fn marks_that_differ_before_and_after_grant_nothing() {
        let mut other = pinned();
        other.insert(Ready.name().to_string(), "LA_new".to_string());
        let mut gone = pinned();
        gone.remove(Ready.name());
        for changed in [other, gone] {
            for m in [
                MarksRead {
                    before: MarkRead::Whole(pinned()),
                    after: MarkRead::Whole(changed.clone()),
                },
                MarksRead {
                    before: MarkRead::Whole(changed.clone()),
                    after: MarkRead::Whole(pinned()),
                },
            ] {
                let c = judge_issues(&pins(), &m, &approvers(), &[ready_on()]);
                assert_eq!(why(c.standing(7, Ready)), Some(Why::PinChangedBetweenReads));
            }
        }
    }

    #[test]
    fn a_label_made_again_grants_nothing_until_it_is_pinned_again() {
        let mut made = pinned();
        made.insert(Ready.name().to_string(), "LA_new".to_string());
        let m = MarksRead {
            before: MarkRead::Whole(made.clone()),
            after: MarkRead::Whole(made.clone()),
        };
        let c = judge_issues(&pins(), &m, &approvers(), &[ready_on()]);
        assert_eq!(why(c.standing(7, Ready)), Some(Why::LabelNotPinned));

        // Pinned again: the old label's events carry the old id.
        let c = judge_issues(
            &PinState(Pins::Read(made.clone())),
            &m,
            &approvers(),
            &[ready_on()],
        );
        assert_eq!(why(c.standing(7, Ready)), Some(Why::OtherLabel));

        let mut fresh = on(Ready, "E2", "bob", 200);
        fresh.label_id = Some("LA_new".to_string());
        let i = issue(&[Ready], vec![on(Ready, "E1", "ann", 100), fresh]);
        let c = judge_issues(&PinState(Pins::Read(made)), &m, &approvers(), &[i]);
        let c = c.standing(7, Ready);
        assert_eq!(c.credited().map(Credited::by), Some("bob"));
    }

    #[test]
    fn an_unread_or_cut_history_grants_nothing() {
        let mut i = ready_on();
        i.history = History::Unread;
        assert_eq!(standing(i.clone(), Ready), Some(Why::HistoryUnread));
        i.history = History::Cut;
        assert_eq!(standing(i, Ready), Some(Why::HistoryCut));
    }

    #[test]
    fn a_label_with_no_event_grants_nothing() {
        let i = issue(&[Ready], vec![on(Plan, "E1", "ann", 100)]);
        assert_eq!(standing(i, Ready), Some(Why::NoEvent));
    }

    #[test]
    fn an_application_with_no_id_grants_nothing() {
        let mut no_label_id = on(Ready, "E1", "ann", 100);
        no_label_id.label_id = None;
        let mut no_event_id = on(Ready, "E1", "ann", 100);
        no_event_id.event_id = None;
        let mut no_account_id = on(Ready, "E1", "ann", 100);
        no_account_id.by = Some(Account {
            login: "ann".to_string(),
            id: None,
            person: false,
        });
        let mut nobody = on(Ready, "E1", "ann", 100);
        nobody.by = None;
        for e in [no_label_id, no_event_id, no_account_id, nobody] {
            let i = issue(&[Ready], vec![e]);
            assert_eq!(standing(i, Ready), Some(Why::NoId));
        }
    }

    #[test]
    fn an_application_of_another_id_under_the_pinned_name_grants_nothing() {
        let mut e = on(Ready, "E1", "ann", 100);
        e.label_id = Some(pin(Plan));
        let i = issue(&[Ready], vec![e]);
        assert_eq!(standing(i, Ready), Some(Why::OtherLabel));
    }

    #[test]
    fn an_event_of_the_pinned_id_under_another_name_counts() {
        // A rename: the history names the label as it was, the id is the pin.
        let mut e = off(Ready, "E2", "bob", 200);
        e.label = "old-name".to_string();
        let i = issue(&[Ready], vec![on(Ready, "E1", "ann", 100), e]);
        assert_eq!(standing(i, Ready), Some(Why::TakenOff));
    }

    #[test]
    fn a_removal_newest_grants_nothing() {
        let i = issue(
            &[Ready],
            vec![on(Ready, "E1", "ann", 100), off(Ready, "E2", "bob", 200)],
        );
        assert_eq!(standing(i, Ready), Some(Why::TakenOff));
    }

    #[test]
    fn apply_remove_apply_the_newest_decides() {
        let i = issue(
            &[Ready],
            vec![
                on(Ready, "E1", "ann", 100),
                off(Ready, "E2", "ann", 200),
                on(Ready, "E3", "bob", 300),
            ],
        );
        let c = judged(i).standing(7, Ready);
        let c = c.credited().expect("credited");
        assert_eq!((c.by(), c.event_id(), c.at()), ("bob", "E3", 300));
    }

    #[test]
    fn the_history_order_by_time_not_by_place() {
        let i = issue(
            &[Ready],
            vec![on(Ready, "E3", "bob", 300), off(Ready, "E2", "ann", 200)],
        );
        let c = judged(i).standing(7, Ready);
        assert_eq!(c.credited().map(Credited::event_id), Some("E3"));
    }

    #[test]
    fn an_unstamped_event_grants_nothing() {
        let mut old = off(Ready, "E0", "ann", 0);
        old.at = None;
        let i = issue(&[Ready], vec![old, on(Ready, "E1", "ann", 100)]);
        assert_eq!(standing(i, Ready), Some(Why::Unordered));
    }

    #[test]
    fn two_accounts_in_one_second_grant_nothing() {
        let i = issue(
            &[Ready],
            vec![on(Ready, "E1", "ann", 100), on(Ready, "E2", "bob", 100)],
        );
        assert_eq!(standing(i, Ready), Some(Why::Ambiguous));

        let i = issue(
            &[Ready],
            vec![on(Ready, "E1", "ann", 100), off(Ready, "E2", "ann", 100)],
        );
        assert_eq!(standing(i, Ready), Some(Why::Ambiguous));

        let mut nobody = on(Ready, "E2", "ann", 100);
        nobody.by = None;
        let i = issue(&[Ready], vec![on(Ready, "E1", "ann", 100), nobody]);
        assert_eq!(standing(i, Ready), Some(Why::Ambiguous));
    }

    #[test]
    fn one_account_twice_in_one_second_credits() {
        let i = issue(
            &[Ready],
            vec![on(Ready, "E1", "ann", 100), on(Ready, "E2", "ann", 100)],
        );
        let c = judged(i).standing(7, Ready);
        assert_eq!(c.credited().map(Credited::by), Some("ann"));
    }

    #[test]
    fn a_transfer_at_or_after_the_application_grants_nothing() {
        for (t, want) in [
            (Transfer::Seen(Some(100)), Some(Why::Transferred)),
            (Transfer::Seen(Some(150)), Some(Why::Transferred)),
            (Transfer::Seen(None), Some(Why::Transferred)),
            (Transfer::Seen(Some(99)), None),
            (Transfer::NoneSeen, None),
        ] {
            let mut i = ready_on();
            i.transfer = t;
            assert_eq!(standing(i, Ready), want, "{t:?}");
        }
    }

    #[test]
    fn an_unread_transfer_grants_nothing() {
        let mut i = ready_on();
        i.transfer = Transfer::Unread;
        let c = judged(i.clone());
        assert_eq!(why(c.standing(7, Ready)), Some(Why::TransferUnread));
        assert_eq!(
            why(c.standing_past_bot(7, Ready)),
            Some(Why::TransferUnread)
        );
        assert_eq!(why(c.last_application(7, Ready)), Some(Why::TransferUnread));
    }

    #[test]
    fn an_unread_consumed_mark_grants_nothing_where_it_is_read() {
        let mut i = ready_on();
        i.consumed = Consumed::Unread;
        let c = judged(i);
        assert_eq!(why(c.standing(7, Ready)), Some(Why::ConsumedUnread));
        assert_eq!(why(c.start_credit(7)), Some(Why::ConsumedUnread));
        // An epic's standing past the bot reads no consumed mark.
        assert!(c.standing_past_bot(7, Ready).credited().is_some());
        // Who applied it does not depend on whether a start used it.
        assert_eq!(
            c.last_application(7, Ready).credited().map(Credited::by),
            Some("ann")
        );
    }

    #[test]
    fn a_label_the_issue_does_not_carry_grants_nothing() {
        let mut i = issue(&[Plan], vec![on(Ready, "E1", "ann", 100)]);
        assert_eq!(standing(i.clone(), Ready), Some(Why::NotCarried));
        i.carried = Carried::Unknown;
        assert_eq!(standing(i, Ready), Some(Why::CarriedUnknown));
    }

    #[test]
    fn blocked_grants_only_when_the_whole_label_list_has_no_ready() {
        let history = vec![on(Blocked, "E1", "ann", 100)];
        let alone = issue(&[Blocked], history.clone());
        assert_eq!(standing(alone, Blocked), None);

        let both = issue(&[Blocked, Ready], history.clone());
        assert_eq!(standing(both, Blocked), Some(Why::ReadyAlsoOn));

        let mut unknown = issue(&[Blocked], history);
        unknown.carried = Carried::Unknown;
        assert_eq!(standing(unknown, Blocked), Some(Why::CarriedUnknown));
    }

    #[test]
    fn a_start_uses_up_every_granting_label() {
        let history: Vec<Event> = GrantLabel::ALL
            .into_iter()
            .enumerate()
            .map(|(n, l)| on(l, &format!("E{n}"), "ann", 100 + n as i64))
            .collect();
        let mut i = issue(&[Ready, Plan], history);
        i.consumed = Consumed::Through(200);
        let c = judged(i.clone());
        assert_eq!(why(c.standing(7, Ready)), Some(Why::Spent));
        assert_eq!(why(c.standing(7, Plan)), Some(Why::Spent));

        if let History::Whole(h) = &mut i.history {
            h.push(on(Ready, "E9", "bob", 201));
        }
        let c = judged(i);
        assert_eq!(
            c.standing(7, Ready).credited().map(Credited::by),
            Some("bob")
        );
        assert_eq!(why(c.standing(7, Plan)), Some(Why::Spent));
    }

    #[test]
    fn a_driver_label_applied_before_a_start_still_chooses_after_it() {
        use GrantLabel::{Classic, Lean};
        for driver in [Lean, Classic] {
            let history = vec![on(driver, "E1", "ann", 100), on(Ready, "E2", "ann", 101)];
            let mut i = issue(&[Ready, driver], history);
            i.consumed = Consumed::Through(101);
            let c = judged(i);
            let chose = c.driver_standing(7, driver);
            assert_eq!(chose.credited().map(Credited::by), Some("ann"));
            // The start still used up the labels that grant it.
            assert_eq!(why(c.standing(7, Ready)), Some(Why::Spent));
            assert_eq!(why(c.standing(7, driver)), Some(Why::Spent));
            assert_eq!(why(c.driver_standing(7, Ready)), Some(Why::Spent));
        }
    }

    #[test]
    fn a_driver_label_still_refuses_its_account_after_a_start() {
        use GrantLabel::Lean;
        let refused = |history: Vec<Event>, carried: &[GrantLabel]| {
            let mut i = issue(carried, history);
            i.consumed = Consumed::Through(101);
            why(judged(i).driver_standing(7, Lean))
        };
        let off_list = vec![on(Lean, "E1", "eve", 100), on(Ready, "E2", "ann", 101)];
        assert_eq!(refused(off_list, &[Ready, Lean]), Some(Why::NotAllowed));
        let by_bot = vec![on(Lean, "E1", "factory-bot", 100)];
        assert_eq!(refused(by_bot, &[Ready, Lean]), Some(Why::Factory));
        let by_mill = vec![on(Lean, "E1", "mill", 100)];
        assert_eq!(refused(by_mill, &[Ready, Lean]), Some(Why::Millwright));
        let taken_off = vec![on(Lean, "E1", "ann", 100), off(Lean, "E2", "ann", 101)];
        assert_eq!(refused(taken_off, &[Ready, Lean]), Some(Why::TakenOff));
        let not_on = vec![on(Lean, "E1", "ann", 100)];
        assert_eq!(refused(not_on, &[Ready]), Some(Why::NotCarried));
    }

    #[test]
    fn an_application_at_the_consumed_time_is_spent() {
        let mut i = ready_on();
        i.consumed = Consumed::Through(100);
        assert_eq!(standing(i, Ready), Some(Why::Spent));
    }

    #[test]
    fn start_credit_judges_ready_and_blocked_together() {
        let ready = issue(&[Ready], vec![on(Ready, "E1", "ann", 100)]);
        let c = judged(ready).start_credit(7);
        assert_eq!(c.credited().map(Credited::label), Some(Ready));

        let blocked = issue(&[Blocked], vec![on(Blocked, "E1", "ann", 100)]);
        let c = judged(blocked).start_credit(7);
        assert_eq!(c.credited().map(Credited::label), Some(Blocked));

        // Ready carried but not credited: blocked does not stand in for it.
        let mut no_id = on(Ready, "E2", "bob", 200);
        no_id.label_id = None;
        let both = issue(
            &[Ready, Blocked],
            vec![on(Blocked, "E1", "ann", 100), no_id],
        );
        assert_eq!(why(judged(both).start_credit(7)), Some(Why::NoId));

        let neither = issue(&[Plan], vec![on(Plan, "E1", "ann", 100)]);
        assert_eq!(why(judged(neither).start_credit(7)), Some(Why::NotCarried));
    }

    #[test]
    fn a_removal_by_the_bot_does_not_take_an_epic_off() {
        // As GitHub reports it: the bot took ready off, so the issue no
        // longer carries it.
        let i = issue(
            &[],
            vec![
                on(Ready, "E1", "ann", 100),
                off(Ready, "E2", "factory-bot", 200),
            ],
        );
        let c = judged(i.clone());
        assert_eq!(why(c.standing(7, Ready)), Some(Why::NotCarried));
        let past = c.standing_past_bot(7, Ready);
        assert_eq!(past.credited().map(Credited::event_id), Some("E1"));

        let mut other = approvers();
        other.bot = who("other").expect("account");
        let c = judge_issues(&pins(), &marks(), &other, &[i]);
        assert_eq!(why(c.standing_past_bot(7, Ready)), Some(Why::TakenOff));
    }

    #[test]
    fn a_removal_by_the_bot_under_another_login_is_the_bots() {
        // The app renamed: the id is the bot's.
        let mut gone = off(Ready, "E2", "factory-bot", 200);
        gone.by = Some(Account {
            login: "renamed-bot".to_string(),
            id: Some("U_factory-bot".to_string()),
            person: false,
        });
        let i = issue(&[], vec![on(Ready, "E1", "ann", 100), gone]);
        let past = judged(i).standing_past_bot(7, Ready);
        assert_eq!(past.credited().map(Credited::event_id), Some("E1"));
    }

    #[test]
    fn a_stranger_credits_nothing() {
        let i = issue(&[Ready], vec![on(Ready, "E1", "eve", 100)]);
        let c = judged(i);
        assert_eq!(why(c.standing(7, Ready)), Some(Why::NotAllowed));
        assert_eq!(why(c.standing_past_bot(7, Ready)), Some(Why::NotAllowed));
        assert_eq!(why(c.last_application(7, Ready)), Some(Why::NotAllowed));
        assert_eq!(why(c.start_credit(7)), Some(Why::NotAllowed));

        // The newest application decides: a stranger's after a person's.
        let i = issue(
            &[Ready],
            vec![on(Ready, "E1", "ann", 100), on(Ready, "E2", "eve", 200)],
        );
        assert_eq!(standing(i, Ready), Some(Why::NotAllowed));
    }

    #[test]
    fn the_bot_credits_nothing_even_when_allowed() {
        let mut a = approvers();
        a.allowed.insert("U_factory-bot".to_string());
        let mut renamed = on(Ready, "E3", "factory-bot", 300);
        renamed.by = Some(Account {
            login: "renamed-bot".to_string(),
            id: Some("U_factory-bot".to_string()),
            person: false,
        });
        let mut app = on(Ready, "E4", "factory-bot", 400);
        app.by = Some(Account {
            login: "app/factory-bot".to_string(),
            id: Some("U_factory-bot".to_string()),
            person: false,
        });
        for e in [on(Ready, "E1", "factory-bot", 100), renamed, app] {
            let i = issue(&[Ready], vec![e]);
            let c = judge_issues(&pins(), &marks(), &a, &[i]);
            assert_eq!(why(c.standing(7, Ready)), Some(Why::Factory));
            assert_eq!(why(c.last_application(7, Ready)), Some(Why::Factory));
            assert_eq!(why(c.standing_past_bot(7, Ready)), Some(Why::Factory));
        }
    }

    /// With the bot's id not on record its login names it still, but never a
    /// person who has the bare name: that one's removal ends the approval.
    #[test]
    fn a_person_with_the_bot_s_name_is_not_the_bot_where_an_id_is_missing() {
        let mut who = apps();
        who.bot.id = None;
        for (person, id, want) in [
            (false, Some("U_factory-bot"), None),
            (false, None, None),
            (true, Some("U_someone"), Some(Why::TakenOff)),
            (true, None, Some(Why::TakenOff)),
        ] {
            let mut gone = by(off(Ready, "E2", "x", 200), "factory-bot", id);
            gone.by.as_mut().unwrap().person = person;
            let i = issue(&[], vec![on(Ready, "E1", "ann", 100), gone]);
            let c = judge_issues(&pins(), &marks(), &who, &[i]);
            assert_eq!(why(c.standing_past_bot(7, Ready)), want, "{person} {id:?}");
        }
    }

    #[test]
    fn an_account_counts_by_its_id_not_its_login() {
        // ann renamed: the allowed id, a new login.
        let mut renamed = on(Ready, "E1", "ann", 100);
        renamed.by = Some(Account {
            login: "ann-new".to_string(),
            id: Some("U_ann".to_string()),
            person: false,
        });
        let c = judged(issue(&[Ready], vec![renamed])).standing(7, Ready);
        assert_eq!(c.credited().map(Credited::by), Some("ann-new"));

        // ann's old login taken by someone else: another id.
        let mut taken = on(Ready, "E1", "ann", 100);
        taken.by = Some(Account {
            login: "ann".to_string(),
            id: Some("U_someone".to_string()),
            person: false,
        });
        assert_eq!(
            standing(issue(&[Ready], vec![taken]), Ready),
            Some(Why::NotAllowed)
        );
    }

    #[test]
    fn a_deleted_account_credits_nothing() {
        // GitHub names a deleted account's events ghost, with ghost's id.
        let i = issue(&[Ready], vec![on(Ready, "E1", "ghost", 100)]);
        assert_eq!(standing(i, Ready), Some(Why::NotAllowed));
    }

    #[test]
    fn the_last_application_credits_past_a_removal() {
        // As GitHub reports it: plan was taken off, so the issue no longer
        // carries it.
        let i = issue(
            &[],
            vec![on(Plan, "E1", "ann", 100), off(Plan, "E2", "bob", 200)],
        );
        let c = judged(i);
        assert_eq!(why(c.standing(7, Plan)), Some(Why::NotCarried));
        let last = c.last_application(7, Plan);
        assert_eq!(last.credited().map(Credited::by), Some("ann"));
    }

    #[test]
    fn a_plan_session_on_an_epic_leaves_its_ready_standing() {
        // ann approves epic #7, tehas takes ready off, then a plan session
        // starts on the epic and marks the issue used: the epic's ready still
        // stands past the bot, so its parts keep the grant.
        let mut i = issue(
            &[Plan],
            vec![
                on(Ready, "E1", "ann", 100),
                off(Ready, "E2", "factory-bot", 110),
                on(Plan, "E3", "ann", 200),
            ],
        );
        i.consumed = Consumed::Through(210);
        let c = judged(i);
        assert_eq!(
            c.standing_past_bot(7, Ready).credited().map(Credited::by),
            Some("ann")
        );
        assert_eq!(why(c.standing(7, Ready)), Some(Why::NotCarried));
    }

    #[test]
    fn a_start_does_not_spend_the_last_application() {
        // The plan session started on the request and marked it used; who
        // asked for the plan is still the person, before and after the
        // planner takes plan off.
        let carried = issue(&[Plan], vec![on(Plan, "E1", "ann", 100)]);
        let removed = issue(
            &[],
            vec![on(Plan, "E1", "ann", 100), off(Plan, "E2", "bot", 200)],
        );
        for mut i in [carried, removed] {
            i.consumed = Consumed::Through(150);
            let c = judged(i);
            assert!(why(c.standing(7, Plan)).is_some());
            let last = c.last_application(7, Plan);
            assert_eq!(last.credited().map(Credited::by), Some("ann"));
        }
    }

    #[test]
    fn the_last_application_keeps_the_other_points() {
        let mut e = on(Plan, "E1", "ann", 100);
        e.label_id = Some(pin(Ready));
        let i = issue(&[Plan], vec![e]);
        assert_eq!(
            why(judged(i).last_application(7, Plan)),
            Some(Why::OtherLabel)
        );

        let i = issue(
            &[Plan],
            vec![on(Plan, "E1", "ann", 100), off(Plan, "E2", "bob", 100)],
        );
        assert_eq!(
            why(judged(i).last_application(7, Plan)),
            Some(Why::Ambiguous)
        );

        let i = issue(&[Plan], vec![off(Plan, "E1", "bob", 100)]);
        assert_eq!(why(judged(i).last_application(7, Plan)), Some(Why::NoEvent));
    }

    #[test]
    fn a_plan_is_credited_to_who_applied_its_label_last() {
        let last = |login| {
            let history = vec![on(Plan, "E1", "ann", 100), on(Plan, "E2", login, 200)];
            judged(issue(&[Plan], history)).last_application(7, Plan)
        };
        let c = last("bob");
        let c = c.credited().expect("credited");
        assert_eq!((c.by(), c.at()), ("bob", 200));
        assert_eq!(why(last("eve")), Some(Why::NotAllowed));

        // Another label's application is no plan.
        let refine = GrantLabel::Refine;
        let i = issue(&[refine], vec![on(refine, "E1", "ann", 100)]);
        assert_eq!(why(judged(i).last_application(7, Plan)), Some(Why::NoEvent));
    }

    #[test]
    fn an_issue_not_judged_grants_nothing() {
        let c = judged(ready_on());
        assert_eq!(why(c.standing(8, Ready)), Some(Why::NotJudged));
        assert_eq!(why(c.last_application(8, Ready)), Some(Why::NotJudged));
        assert_eq!(why(c.start_credit(8)), Some(Why::NotJudged));
    }

    #[test]
    fn label_names_match_in_any_case() {
        // An event under the name in another case counts: here it is the
        // newest, and carries another label's id.
        let mut e = on(Ready, "E2", "bob", 200);
        e.label = Ready.name().to_uppercase();
        e.label_id = Some(pin(Plan));
        let i = issue(&[Ready], vec![on(Ready, "E1", "ann", 100), e]);
        assert_eq!(standing(i, Ready), Some(Why::OtherLabel));

        // Ready in another case still vetoes blocked.
        let mut i = issue(&[Blocked], vec![on(Blocked, "E1", "ann", 100)]);
        i.carried = Carried::Whole(vec![
            Blocked.name().to_string(),
            Ready.name().to_uppercase(),
        ]);
        assert_eq!(standing(i, Blocked), Some(Why::ReadyAlsoOn));
    }

    #[test]
    fn an_issue_given_twice_grants_nothing() {
        let c = judge_issues(&pins(), &marks(), &approvers(), &[ready_on(), ready_on()]);
        assert_eq!(why(c.standing(7, Ready)), Some(Why::Ambiguous));
    }

    /// The ports' words for the tests of the entry point.
    mod port {
        use super::*;
        use tehas_ports::{
            Account as PortAccount, AccountId, AccountKind, Act, At, EventId, Login, MarkId,
            Outcome, Realm, Unread,
        };

        pub(super) fn name(m: &Mark) -> String {
            match m {
                Mark::Act(Act::Approve) => Ready.name().to_string(),
                Mark::Act(Act::Plan) => Plan.name().to_string(),
                _ => String::new(),
            }
        }

        pub(super) fn held() -> Got<Whole<MarkHeld>> {
            Ok(Whole::new(vec![
                MarkHeld::new(Mark::Act(Act::Approve), MarkId::new(pin(Ready))),
                MarkHeld::new(Mark::Act(Act::Plan), MarkId::new(pin(Plan))),
            ]))
        }

        pub(super) fn unread() -> Outcome {
            Outcome::Unread(Unread::Cut)
        }

        pub(super) fn marked(ev: &str, login: &str, id: &str, at: i64) -> TicketEvent {
            let mut e = TicketEvent::new(Happened::Marked(Mark::Act(Act::Approve)));
            let mut a = PortAccount::new(Realm::CodeHost, Login::new(login), AccountKind::Person);
            a.id = Some(AccountId::new(id));
            e.by = Some(a);
            e.at = Some(At::new(at));
            e.mark_id = Some(MarkId::new(pin(Ready)));
            e.event_id = Some(EventId::new(ev));
            e
        }

        pub(super) fn took(items: Vec<TicketEvent>, more: bool) -> Got<Took<TicketEvent>> {
            let mut t = Took::default();
            t.items = items;
            t.more = more;
            Ok(t)
        }

        pub(super) fn credit(
            marks_after: &Got<Whole<MarkHeld>>,
            carried: Option<&[Mark]>,
            history: &Got<Took<TicketEvent>>,
        ) -> Credits {
            credit_on(marks_after, carried, history, None)
        }

        /// As [`credit`], with what the poll read of the issue's comments
        /// for the comment approval.
        pub(super) fn credit_on(
            marks_after: &Got<Whole<MarkHeld>>,
            carried: Option<&[Mark]>,
            history: &Got<Took<TicketEvent>>,
            approve: Option<&Approves>,
        ) -> Credits {
            let pins = PinState::of(&Ok(Record::Kept(pinned())));
            judge(CreditRead {
                pins: &pins,
                marks_before: &held(),
                marks_after,
                approvers: &approvers(),
                mark_name: &name,
                issues: &[IssueRead {
                    number: 7,
                    carried,
                    history,
                    consumed: Consumed::Never,
                    approve,
                    board: None,
                }],
            })
        }
    }

    #[test]
    fn judge_reads_the_ports_history_marks_and_labels() {
        use tehas_ports::Act;
        let ready = [Mark::Act(Act::Approve)];
        let one = port::took(vec![port::marked("E1", "ann", "U_ann", 100)], false);
        let c = port::credit(&port::held(), Some(&ready), &one).standing(7, Ready);
        let c = c.credited().expect("credited");
        assert_eq!((c.by(), c.event_id(), c.at()), ("ann", "E1", 100));

        fn not(
            marks_after: &Got<Whole<MarkHeld>>,
            carried: Option<&[Mark]>,
            history: &Got<Took<TicketEvent>>,
        ) -> Option<Why> {
            why(port::credit(marks_after, carried, history).standing(7, Ready))
        }
        let cut = port::took(vec![port::marked("E1", "ann", "U_ann", 100)], true);
        assert_eq!(
            not(&port::held(), Some(&ready), &cut),
            Some(Why::HistoryCut)
        );
        let failed = Err(port::unread());
        assert_eq!(
            not(&port::held(), Some(&ready), &failed),
            Some(Why::HistoryUnread)
        );
        assert_eq!(not(&port::held(), None, &one), Some(Why::CarriedUnknown));
        assert_eq!(not(&port::held(), Some(&[]), &one), Some(Why::NotCarried));
        assert_eq!(
            not(&Err(port::unread()), Some(&ready), &one),
            Some(Why::MarksUnread)
        );

        let pins = PinState::of(&Ok(Record::Absent));
        let c = judge(CreditRead {
            pins: &pins,
            marks_before: &port::held(),
            marks_after: &port::held(),
            approvers: &approvers(),
            mark_name: &port::name,
            issues: &[IssueRead {
                number: 7,
                carried: Some(&ready),
                history: &one,
                consumed: Consumed::Never,
                approve: None,
                board: None,
            }],
        });
        assert_eq!(why(c.standing(7, Ready)), Some(Why::NoPin));
        let pins = PinState::of(&Err(Unreadable("a link".to_string())));
        let c = judge(CreditRead {
            pins: &pins,
            marks_before: &port::held(),
            marks_after: &port::held(),
            approvers: &approvers(),
            mark_name: &port::name,
            issues: &[],
        });
        assert_eq!(why(c.standing(7, Ready)), Some(Why::NotJudged));
        assert_eq!(
            c,
            judge_issues(&PinState(Pins::Unreadable), &marks(), &approvers(), &[])
        );
    }

    #[test]
    fn an_event_id_or_account_id_the_port_gave_empty_credits_nothing() {
        use tehas_ports::Act;
        let ready = [Mark::Act(Act::Approve)];
        for e in [
            port::marked("", "ann", "U_ann", 100),
            port::marked("E1", "ann", "", 100),
        ] {
            let h = port::took(vec![e], false);
            let c = port::credit(&port::held(), Some(&ready), &h);
            assert_eq!(why(c.standing(7, Ready)), Some(Why::NoId));
            assert_eq!(c.applier(7, Ready), None);
        }
    }

    #[test]
    fn the_millwright_credits_nothing_as_a_person_even_when_listed() {
        let mut listed = approvers();
        listed.allowed.insert("U_mill".to_string());
        // Known by its id under another login, or by its login.
        let mut renamed = on(Ready, "E1", "mill", 100);
        renamed.by = Some(Account {
            login: "mill-new".to_string(),
            id: Some("U_mill".to_string()),
            person: false,
        });
        for e in [on(Ready, "E1", "mill", 100), renamed] {
            let i = issue(&[Ready], vec![e]);
            let c = judge_issues(&pins(), &marks(), &listed, std::slice::from_ref(&i));
            assert_eq!(why(c.standing(7, Ready)), Some(Why::Millwright));
            assert_eq!(why(c.last_application(7, Ready)), Some(Why::Millwright));
            assert_eq!(why(c.standing_past_bot(7, Ready)), Some(Why::Millwright));
            assert_eq!(why(c.start_credit(7)), Some(Why::Millwright));
        }
    }

    fn by(e: Event, login: &str, id: Option<&str>) -> Event {
        Event {
            by: Some(Account {
                login: login.to_string(),
                id: id.map(String::from),
                person: false,
            }),
            ..e
        }
    }

    /// The millwright is the app `mill[bot]`, the bot `factory-bot[bot]`,
    /// each with its id.
    fn apps() -> Approvers {
        Approvers {
            allowed: ["U_ann", "U_mill-user", "U_bot-user"]
                .map(String::from)
                .into(),
            unrecorded: Default::default(),
            bot: Account {
                login: "factory-bot[bot]".to_string(),
                id: Some("U_factory-bot".to_string()),
                person: false,
            },
            millwright: Some(Account {
                login: "mill[bot]".to_string(),
                id: Some("U_mill".to_string()),
                person: false,
            }),
        }
    }

    #[test]
    fn two_ids_decide_over_logins_that_fold_alike() {
        // A user named as the app, with another id: a person, not the app.
        for (login, id) in [("mill", "U_mill-user"), ("factory-bot", "U_bot-user")] {
            let i = issue(
                &[Ready],
                vec![by(on(Ready, "E1", "x", 100), login, Some(id))],
            );
            let c = judge_issues(&pins(), &marks(), &apps(), std::slice::from_ref(&i));
            let credited = c.standing(7, Ready).credited().cloned();
            assert_eq!(credited.as_ref().map(Credited::by), Some(login), "{login}");
            assert_eq!(why(c.last_application(7, Ready)), None, "{login}");
            assert_eq!(why(c.standing_past_bot(7, Ready)), None, "{login}");

            let mut a = apps();
            a.allowed.clear();
            let c = judge_issues(&pins(), &marks(), &a, &[i]);
            assert_eq!(why(c.standing(7, Ready)), Some(Why::NotAllowed), "{login}");
        }

        // The lookalike's removal is no removal by the bot.
        let i = issue(
            &[],
            vec![
                on(Ready, "E1", "ann", 100),
                by(
                    off(Ready, "E2", "x", 200),
                    "factory-bot",
                    Some("U_bot-user"),
                ),
            ],
        );
        let c = judge_issues(&pins(), &marks(), &apps(), std::slice::from_ref(&i));
        assert_eq!(why(c.standing_past_bot(7, Ready)), Some(Why::TakenOff));

        // Nor is its application the bot's sole one since a plan's credit.
        let plan = on(Plan, "E0", "ann", 50);
        let credited = judge_issues(
            &pins(),
            &marks(),
            &apps(),
            &[issue(&[Plan], vec![plan.clone()])],
        )
        .last_application(7, Plan)
        .credited()
        .cloned()
        .expect("credited");
        let i = issue(
            &[Ready],
            vec![
                plan,
                by(on(Ready, "E1", "x", 100), "factory-bot", Some("U_bot-user")),
            ],
        );
        let c = judge_issues(&pins(), &marks(), &apps(), &[i]);
        assert!(!c.factory_sole_since(7, Ready, &credited));
    }

    #[test]
    fn one_id_is_one_account_in_any_login() {
        for (login, id, refused) in [
            ("mill", "U_mill", Why::Millwright),
            ("app/mill", "U_mill", Why::Millwright),
            ("mill-renamed", "U_mill", Why::Millwright),
            ("factory-bot", "U_factory-bot", Why::Factory),
            ("app/factory-bot", "U_factory-bot", Why::Factory),
        ] {
            let i = issue(
                &[Ready],
                vec![by(on(Ready, "E1", "x", 100), login, Some(id))],
            );
            let c = judge_issues(&pins(), &marks(), &apps(), &[i]);
            assert_eq!(why(c.standing(7, Ready)), Some(refused), "{login}");
            assert_eq!(why(c.last_application(7, Ready)), Some(refused), "{login}");
        }
    }

    #[test]
    fn the_millwrights_application_is_its_account_by_the_same_rule() {
        let applied = |a: &Approvers, login: &str, id: &str| {
            let i = issue(
                &[Ready],
                vec![by(on(Ready, "E1", "x", 100), login, Some(id))],
            );
            judge_issues(&pins(), &marks(), a, &[i]).millwright_applier(7, Ready)
        };
        let mill = Some(("app/mill".to_string(), 100));
        assert_eq!(applied(&apps(), "app/mill", "U_mill"), mill);
        assert_eq!(applied(&apps(), "mill", "U_mill-user"), None);
        assert_eq!(applied(&apps(), "ann", "U_ann"), None);
        let mut unrecorded = apps();
        if let Some(m) = unrecorded.millwright.as_mut() {
            m.id = None;
        }
        assert_eq!(applied(&unrecorded, "app/mill", "U_other"), mill);
        // Named by the factory's login, the millwright is the bot.
        let mut bot = apps();
        bot.millwright = Some(Account {
            login: "factory-bot".to_string(),
            id: None,
            person: false,
        });
        assert_eq!(
            applied(&bot, "factory-bot[bot]", "U_factory-bot"),
            Some(("factory-bot[bot]".to_string(), 100))
        );
        bot.millwright = None;
        assert_eq!(applied(&bot, "app/mill", "U_mill"), None);
    }

    #[test]
    fn with_an_id_missing_the_login_decides() {
        // The bot's or the millwright's id not recorded: its login in any
        // spelling is it, whatever id the event names.
        let mut a = apps();
        a.bot.id = None;
        if let Some(m) = a.millwright.as_mut() {
            m.id = None;
        }
        for (login, id, refused) in [
            ("mill", "U_mill-user", Why::Millwright),
            ("app/mill", "U_other", Why::Millwright),
            ("factory-bot", "U_bot-user", Why::Factory),
            ("app/factory-bot", "U_other", Why::Factory),
        ] {
            let i = issue(
                &[Ready],
                vec![by(on(Ready, "E1", "x", 100), login, Some(id))],
            );
            let c = judge_issues(&pins(), &marks(), &a, &[i]);
            assert_eq!(why(c.standing(7, Ready)), Some(refused), "{login}");
        }
        // An empty id is a missing one.
        let mut empty = apps();
        empty.bot.id = Some(String::new());
        let i = issue(
            &[Ready],
            vec![by(
                on(Ready, "E1", "x", 100),
                "factory-bot",
                Some("U_bot-user"),
            )],
        );
        let c = judge_issues(&pins(), &marks(), &empty, &[i]);
        assert_eq!(why(c.standing(7, Ready)), Some(Why::Factory));
    }

    #[test]
    fn a_refusal_names_the_account_for_the_log() {
        let i = issue(&[Ready], vec![on(Ready, "E1", "stranger", 100)]);
        let c = judged(i);
        assert_eq!(why(c.standing(7, Ready)), Some(Why::NotAllowed));
        assert_eq!(c.applier(7, Ready), Some(("stranger".to_string(), 100)));

        let i = issue(&[Ready], vec![on(Ready, "E1", "mill", 100)]);
        assert_eq!(judged(i).applier(7, Ready), Some(("mill".to_string(), 100)));

        // A removal newest, another label's id, no event id, two accounts in
        // one second or no pin: no account to name.
        let mut other = on(Ready, "E1", "stranger", 100);
        other.label_id = Some(pin(Plan));
        let mut no_id = on(Ready, "E1", "stranger", 100);
        no_id.event_id = None;
        for h in [
            vec![
                on(Ready, "E1", "stranger", 100),
                off(Ready, "E2", "bob", 200),
            ],
            vec![other],
            vec![no_id],
            vec![
                on(Ready, "E1", "stranger", 100),
                on(Ready, "E2", "bob", 100),
            ],
        ] {
            assert_eq!(judged(issue(&[Ready], h)).applier(7, Ready), None);
        }
        let c = judge_issues(
            &PinState(Pins::NoFile),
            &marks(),
            &approvers(),
            &[ready_on()],
        );
        assert_eq!(c.applier(7, Ready), None);
        assert_eq!(c.applier(8, Ready), None);
    }

    #[test]
    fn the_bots_ready_is_sole_since_the_plan_credit() {
        let plan = on(Plan, "E1", "ann", 100);
        let credited = judged(issue(&[Plan], vec![plan.clone()]))
            .last_application(7, Plan)
            .credited()
            .cloned()
            .expect("credited");
        let sole = |h: Vec<Event>| {
            let mut all = vec![plan.clone()];
            all.extend(h);
            judged(issue(&[Ready], all)).factory_sole_since(7, Ready, &credited)
        };
        assert!(sole(vec![on(Ready, "E2", "factory-bot", 150)]));
        // A ready before the plan's credit is not after it.
        assert!(sole(vec![
            on(Ready, "E0", "bob", 50),
            on(Ready, "E2", "factory-bot", 150)
        ]));
        assert!(!sole(vec![]));
        assert!(!sole(vec![on(Ready, "E2", "bob", 150)]));
        assert!(!sole(vec![off(Ready, "E2", "factory-bot", 150)]));
        assert!(!sole(vec![
            on(Ready, "E2", "factory-bot", 150),
            off(Ready, "E3", "bob", 160)
        ]));
        assert!(!sole(vec![
            on(Ready, "E2", "factory-bot", 150),
            on(Ready, "E3", "factory-bot", 160)
        ]));
        let mut other = on(Ready, "E2", "factory-bot", 150);
        other.label_id = Some(pin(Plan));
        assert!(!sole(vec![other]));
        let mut unstamped = on(Ready, "E2", "factory-bot", 150);
        unstamped.at = None;
        assert!(!sole(vec![unstamped]));
    }

    /// Every granting label in one history, each applied by an allowed
    /// account: the start at 100 used up all of them.
    fn every_grant() -> Vec<Event> {
        vec![
            on(Plan, "E1", "ann", 50),
            on(GrantLabel::Lean, "E2", "ann", 60),
            on(Blocked, "E3", "bob", 80),
            on(Ready, "E4", "ann", 100),
        ]
    }

    #[test]
    fn a_start_marks_how_far_it_used_up_every_granting_label() {
        let c = judge_issues(
            &pins(),
            &marks(),
            &approvers(),
            &[issue(&[Ready, GrantLabel::Lean], every_grant())],
        );
        assert!(c.start_credit(7).credited().is_some());
        assert_eq!(c.used_through(7), Some(100));
        let used = |carried: &[GrantLabel], history: Vec<Event>| {
            let mut i = issue(carried, history);
            i.consumed = Consumed::Through(100);
            judge_issues(&pins(), &marks(), &approvers(), &[i])
        };
        let c = used(&[Ready, GrantLabel::Lean], every_grant());
        assert_eq!(why(c.start_credit(7)), Some(Why::Spent));
        assert_eq!(why(c.standing(7, Ready)), Some(Why::Spent));
        assert_eq!(why(c.standing(7, GrantLabel::Lean)), Some(Why::Spent));
        let c = used(&[Blocked, Plan], every_grant());
        assert_eq!(why(c.start_credit(7)), Some(Why::Spent));
        assert_eq!(why(c.standing(7, Plan)), Some(Why::Spent));
        // A person who applies a label again after the start approves again.
        let mut again = every_grant();
        again.push(on(Ready, "E5", "bob", 101));
        let c = used(&[Ready], again);
        assert_eq!(
            c.start_credit(7).credited().map(Credited::event_id),
            Some("E5")
        );
        assert!(c.labels_whole(7));
        let mut unknown = issue(&[Ready], every_grant());
        unknown.carried = Carried::Unknown;
        let u = judge_issues(&pins(), &marks(), &approvers(), &[unknown]);
        assert!(!u.labels_whole(7) && !u.labels_whole(8));
        // A history not read whole gives no mark.
        let mut cut = issue(&[Ready], every_grant());
        cut.history = History::Cut;
        let c = judge_issues(&pins(), &marks(), &approvers(), &[cut]);
        assert_eq!(c.used_through(7), None);
        assert_eq!(c.used_through(8), None);
    }

    #[test]
    fn judge_reads_the_consumed_mark_the_caller_gives() {
        use tehas_ports::Act;
        let ready = [Mark::Act(Act::Approve)];
        let h = port::took(vec![port::marked("E1", "ann", "U_ann", 100)], false);
        let pins = PinState::of(&Ok(Record::Kept(pinned())));
        let verdict = |consumed: Consumed| {
            judge(CreditRead {
                pins: &pins,
                marks_before: &port::held(),
                marks_after: &port::held(),
                approvers: &approvers(),
                mark_name: &port::name,
                issues: &[IssueRead {
                    number: 7,
                    carried: Some(&ready),
                    history: &h,
                    consumed,
                    approve: None,
                    board: None,
                }],
            })
            .start_credit(7)
        };
        assert!(verdict(Consumed::Never).credited().is_some());
        assert!(verdict(Consumed::Through(99)).credited().is_some());
        assert_eq!(why(verdict(Consumed::Through(100))), Some(Why::Spent));
        assert_eq!(why(verdict(Consumed::Through(150))), Some(Why::Spent));
        assert_eq!(why(verdict(Consumed::Unread)), Some(Why::ConsumedUnread));
    }

    /// An event no word of tehas names, as a site says a move.
    fn moved(at: Option<i64>) -> TicketEvent {
        let mut e = TicketEvent::new(Happened::Unknown);
        e.at = at.map(tehas_ports::At::new);
        e
    }

    /// A history that holds a move takes the approvals before it with it,
    /// and those in its second. The newest move counts, and one with no time
    /// counts as the newest.
    #[test]
    fn judge_reads_a_move_from_the_history() {
        use tehas_ports::Act;
        let ready = [Mark::Act(Act::Approve)];
        for (moves, want) in [
            (vec![], None),
            (vec![Some(99)], None),
            (vec![Some(100)], Some(Why::Transferred)),
            (vec![Some(150)], Some(Why::Transferred)),
            (vec![None], Some(Why::Transferred)),
            (vec![Some(150), Some(50)], Some(Why::Transferred)),
            (vec![Some(50), None], Some(Why::Transferred)),
        ] {
            let mut items = vec![port::marked("E1", "ann", "U_ann", 100)];
            items.extend(moves.iter().map(|at| moved(*at)));
            let c = port::credit(&port::held(), Some(&ready), &port::took(items, false));
            assert_eq!(why(c.standing(7, Ready)), want, "{moves:?}");
            assert_eq!(why(c.standing_past_bot(7, Ready)), want, "{moves:?}");
            assert_eq!(why(c.last_application(7, Ready)), want, "{moves:?}");
            assert_eq!(why(c.start_credit(7)), want, "{moves:?}");
        }
    }

    #[test]
    fn the_transfer_and_spent_rules_are_dormant_until_a_port_reads_them() {
        use tehas_ports::Act;
        let ready = [Mark::Act(Act::Approve)];
        let h = port::took(vec![port::marked("E1", "ann", "U_ann", 100)], false);
        let c = port::credit(&port::held(), Some(&ready), &h);
        let j = c.issues.get(&7).expect("judged");
        assert_eq!(j.transfer, Transfer::NoneSeen);
        assert_eq!(j.consumed, Consumed::Never);
    }

    // --- the comment approval -------------------------------------------------

    /// The sum the comment names, as one sha256 hex of title and text as written.
    const SUM: &str = "9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d3e2f1a0b9c8d7e6f5a4b3c2d1e0f9a8b";

    fn said(id: &str, login: Option<&str>, acct: Option<&str>, at: i64, edited: bool) -> Comment {
        use tehas_ports::{AccountKind, At, CommentId, Login, Realm, Revision, WebLink};
        let mut c = Comment::new(
            CommentId::new(id),
            At::new(at),
            Revision::new("r"),
            WebLink::new("https://site.example/i/7").unwrap(),
        );
        if let (Some(l), Some(i)) = (login, acct) {
            let mut a =
                tehas_ports::Account::new(Realm::CodeHost, Login::new(l), AccountKind::Person);
            a.id = Some(tehas_ports::AccountId::new(i));
            c.author = Some(a);
        }
        c.edited = edited.then(|| At::new(at + 10));
        c.body = format!("Start #7 on {SUM}.");
        c
    }

    fn approves_of(items: Vec<Comment>, used: Option<&[&str]>) -> Approves {
        Approves {
            comments: Ok(Whole::new(items)),
            sum: SUM.to_string(),
            used: used.map(|u| u.iter().map(|s| s.to_string()).collect()),
            last_start: None,
            capped: false,
        }
    }

    /// A comment written before the issue was moved here, or in that second,
    /// approves nothing: it named the issue as it stood in the other place.
    /// One written after the move credits the start.
    #[test]
    fn a_comment_from_before_a_move_starts_nothing() {
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let ap = approves_of(
            vec![said("C1", Some("ann"), Some("U_ann"), 200, false)],
            Some(&[]),
        );
        for (at, want) in [
            (Some(199), None),
            (Some(200), Some(Why::Transferred)),
            (Some(300), Some(Why::Transferred)),
            (None, Some(Why::Transferred)),
        ] {
            let h = port::took(vec![moved(at)], false);
            let c = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
            assert_eq!(why(c), want, "{at:?}");
        }
    }

    /// With its history not read whole, whether the issue was moved since
    /// the comment is not known, and the comment starts nothing.
    #[test]
    fn a_comment_beside_a_history_not_read_whole_starts_nothing() {
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let ap = approves_of(
            vec![said("C1", Some("ann"), Some("U_ann"), 200, false)],
            Some(&[]),
        );
        for h in [port::took(vec![], true), Err(port::unread())] {
            let c = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
            assert_eq!(why(c), Some(Why::TransferUnread), "{h:?}");
        }
    }

    /// A comment of an allowed account that names the issue and the sum
    /// credits the start, when no label event does: the proof is the
    /// comment's, and its id is the row's event id.
    #[test]
    fn a_comment_of_an_allowed_account_credits_the_start_it_names() {
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let h = port::took(vec![], false);
        let ap = approves_of(
            vec![said("C1", Some("ann"), Some("U_ann"), 200, false)],
            Some(&[]),
        );
        let c = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
        let c = c.credited().expect("the comment credits the start");
        assert_eq!(c.proof(), Proof::Comment);
        assert_eq!((c.by(), c.event_id(), c.at()), ("ann", "C1", 200));
    }

    /// Which removals of the ready label end an approval given at 200, and
    /// what brings it back.
    #[test]
    fn a_removal_of_ready_at_or_after_an_approval_ends_it() {
        let ended = |h: Vec<Event>| judged(issue(&[Ready], h)).outlasts(7, 200);
        let by = |login: &str| Err(Ended::TakenOff(Ready, login.to_string()));
        let unsure = Err(Ended::Unread(Why::Ambiguous));
        let gone = |login, at| off(Ready, "E1", login, at);
        assert_eq!(ended(vec![]), Ok(()));
        assert_eq!(ended(vec![gone("ann", 199)]), Ok(()));
        assert_eq!(ended(vec![gone("factory-bot", 300)]), Ok(()));
        for login in ["ann", "mill", "mallory"] {
            for at in [200, 300] {
                assert_eq!(ended(vec![gone(login, at)]), by(login), "{login} {at}");
            }
        }
        let mut nobody = gone("ann", 300);
        nobody.by = None;
        assert_eq!(ended(vec![nobody]), by(""));
        let mut renamed = gone("ann", 300);
        renamed.label = "old name".to_string();
        assert_eq!(ended(vec![renamed]), by("ann"));
        // A later removal by the factory hides none before it.
        let later = gone("factory-bot", 400);
        assert_eq!(ended(vec![gone("ann", 300), later]), by("ann"));
        for (login, at, want) in [
            ("bob", 301, Ok(())),
            ("bob", 300, unsure),
            ("mill", 301, by("ann")),
            ("factory-bot", 301, by("ann")),
            ("mallory", 301, by("ann")),
        ] {
            let h = vec![gone("ann", 300), on(Ready, "E2", login, at)];
            assert_eq!(ended(h), want, "{login} {at}");
        }
        let h = vec![
            gone("ann", 300),
            on(Ready, "E2", "ann", 301),
            off(Ready, "E3", "ann", 302),
        ];
        assert_eq!(ended(h), by("ann"));
    }

    /// An approval by blocked at 200, started on at 211: a removal of ready
    /// ends it from the start on, one of blocked from the approval on.
    #[test]
    fn an_approval_by_blocked_outlasts_the_swap_that_gave_it() {
        let ended = |h: Vec<Event>| judged(issue(&[], h)).outlasts_blocked(7, 200);
        let took = |l, login: &str| Err(Ended::TakenOff(l, login.to_string()));
        let given = || on(Blocked, "E1", "ann", 200);
        let begun = || off(Blocked, "E9", "factory-bot", 211);
        for at in [199, 200, 201, 210] {
            let h = vec![given(), off(Ready, "E2", "ann", at), begun()];
            assert_eq!(ended(h), Ok(()), "{at}");
        }
        for at in [211, 300] {
            let h = vec![given(), begun(), off(Ready, "E2", "ann", at)];
            assert_eq!(ended(h), took(Ready, "ann"), "{at}");
        }
        let gone = || off(Blocked, "E2", "ann", 300);
        assert_eq!(ended(vec![given(), gone()]), took(Blocked, "ann"));
        // Nothing shows when the start took it off: it is on still, or off with
        // no removal on record.
        for (carried, why) in [
            (&[Blocked][..], Why::TakenUpUnseen),
            (&[], Why::OffUnexplained),
        ] {
            let read = judged(issue(carried, vec![given()]));
            assert_eq!(read.outlasts_blocked(7, 200), Err(Ended::Unread(why)));
        }
        for l in [Ready, Blocked] {
            for (at, want) in [
                (301, Ok(())),
                (300, Err(Ended::Unread(Why::Ambiguous))),
                (299, took(Blocked, "ann")),
            ] {
                let h = vec![given(), begun(), gone(), on(l, "E3", "bob", at)];
                let read = judged(issue(&[l], h));
                assert_eq!(read.outlasts_blocked(7, 200), want, "{l:?} {at}");
            }
        }
        assert_eq!(ended(vec![given(), begun()]), Ok(()));
    }

    /// What a label asked for began when the factory first took that label off
    /// after it: a later removal, of another application, does not move it, and
    /// one by a person does not show it.
    #[test]
    fn what_a_label_asked_for_began_when_the_factory_first_took_it_off() {
        let bot = "factory-bot";
        let twice = |l| {
            vec![
                on(l, "E1", "ann", 200),
                off(l, "E2", bot, 211),
                off(Ready, "E3", "ann", 300),
                on(l, "E4", "ann", 400),
                off(l, "E5", bot, 411),
            ]
        };
        let read = judged(issue(&[], twice(Plan)));
        assert_eq!(read.begun_since(7, "E1"), Ok(211));
        assert_eq!(read.begun_since(7, "E4"), Ok(411));
        let read = judged(issue(&[], twice(Blocked)));
        let ended = Ended::TakenOff(Ready, "ann".to_string());
        assert_eq!(read.outlasts_blocked(7, 200), Err(ended));
        let hers = || vec![on(Plan, "E1", "ann", 200), off(Plan, "E2", "ann", 205)];
        let read = judged(issue(&[], hers()));
        let unseen = Ended::Unread(Why::TakenUpUnseen);
        assert_eq!(read.begun_since(7, "E1"), Err(unseen));
        let mut then = hers();
        then.push(off(Plan, "E3", bot, 211));
        let read = judged(issue(&[], then));
        assert_eq!(read.begun_since(7, "E1"), Ok(211));
    }

    /// What was not read ends an approval as a removal does.
    #[test]
    fn a_history_of_ready_that_was_not_read_ends_an_approval() {
        let mut untimed = off(Ready, "E1", "ann", 100);
        untimed.at = None;
        for (h, want) in [
            (History::Whole(vec![untimed]), Why::Unordered),
            (History::Cut, Why::HistoryCut),
            (History::Unread, Why::HistoryUnread),
        ] {
            let mut i = issue(&[Ready], vec![]);
            i.history = h;
            assert_eq!(judged(i).outlasts(7, 200), Err(Ended::Unread(want)));
        }
        let c = judged(issue(&[Ready], vec![]));
        assert_eq!(c.outlasts(8, 200), Err(Ended::Unread(Why::NotJudged)));
    }

    /// A comment credits no start once the ready label came off after it,
    /// whichever label the issue carries now.
    #[test]
    fn a_comment_credits_no_start_once_ready_came_off_after_it() {
        for carried in [Ready, Blocked] {
            for (at, want) in [(199, None), (200, Some(Why::CommentTakenOff))] {
                let h = vec![off(Ready, "E1", "ann", at), on(carried, "E2", "mill", 300)];
                let mut i = issue(&[carried], h);
                i.approve = Some(Approval::Stands(CommentNote {
                    id: "C1".to_string(),
                    by: who("ann"),
                    at: 200,
                    authors: Vec::new(),
                }));
                let c = judged(i).start_credit(7);
                assert_eq!(why(c), want, "{carried:?} {at}");
            }
        }
    }

    /// A hold comment by `author` at 300, of this kind and id.
    fn hold_by(kind: tehas_ports::AccountKind, login: &str, id: Option<&str>) -> Comment {
        let mut c = said("H1", Some(login), Some("x"), 300, false);
        c.body = "<!-- industry:hold by=ann -->".to_string();
        if let Some(a) = c.author.as_mut() {
            a.kind = kind;
            a.id = id.map(tehas_ports::AccountId::new);
        }
        c
    }

    /// What the hold comment `c` makes of an approval given at `since`, after
    /// `history`.
    fn held(c: Got<Whole<Comment>>, since: i64, history: Vec<Event>) -> Result<(), Ended> {
        let mut j = judged(issue(&[Ready], history));
        j.read_holds(7, Some(&c));
        j.unheld(7, since)
    }

    /// Whose hold counts goes by the comment's author, never by the name in
    /// its marker, and an author the site does not name whole counts.
    #[test]
    fn a_hold_counts_from_who_may_approve_from_any_app_and_from_an_author_not_read() {
        use tehas_ports::AccountKind::{Bot, Ours, Person, Unknown};
        let mut nobody = hold_by(Person, "ann", None);
        nobody.author = None;
        let mut edited = hold_by(Person, "ann", Some("U_ann"));
        edited.edited = Some(tehas_ports::At::new(320));
        for (c, by) in [
            (hold_by(Person, "ann", Some("U_ann")), "ann"),
            (
                hold_by(Ours, "factory-bot", Some("U_factory-bot")),
                "factory-bot",
            ),
            (hold_by(Bot, "mill", Some("U_mill")), "mill"),
            (hold_by(Bot, "another", Some("U_another")), "another"),
            (hold_by(Person, "ann", None), "ann"),
            (hold_by(Unknown, "ghost", Some("U_ghost")), "ghost"),
            (nobody, ""),
            // Edited by somebody the read does not name.
            (edited, "ann"),
        ] {
            let got = held(Ok(Whole::new(vec![c])), 200, vec![]);
            assert_eq!(got, Err(Ended::Held(by.to_string())), "{by}");
        }
    }

    /// Issue 7 with these comments, after `history`.
    fn with_holds(items: Vec<Comment>, history: Vec<Event>) -> Credits {
        let mut j = judged(issue(&[Ready], history));
        j.read_holds(7, Some(&Ok(Whole::new(items))));
        j
    }

    /// Any other person's counts by what they may do on the project, and an
    /// answer that was not read is a doubt.
    #[test]
    fn a_hold_of_a_person_outside_the_list_counts_from_triage() {
        use tehas_ports::{AccountKind::Person, Outcome, Standing};
        let doubt = || Err(Ended::Unread(Why::HoldUnread));
        let by = || hold_by(Person, "mallory", Some("U_mallory"));
        for (got, want) in [
            (Ok(Standing::None), Ok(())),
            (Ok(Standing::Read), Ok(())),
            (Ok(Standing::Triage), Err(Ended::Held("mallory".into()))),
            (Ok(Standing::Admin), Err(Ended::Held("mallory".into()))),
            (Err(Outcome::NotFound), Ok(())),
            (Err(port::unread()), doubt()),
        ] {
            let mut j = with_holds(vec![by()], vec![]);
            assert_eq!(j.unheld(7, 200), doubt());
            assert_eq!(j.hold_asks(7, 200), ["U_mallory"]);
            j.told_standing("U_mallory", &got);
            assert_eq!(j.unheld(7, 200), want, "{got:?}");
        }
    }

    /// Only an account whose answer decides is asked about, the newest
    /// comment's first.
    #[test]
    fn a_standing_is_asked_for_only_where_it_decides() {
        use tehas_ports::{AccountKind::Person, At, Standing};
        let by = |login: &str, at| {
            let id = format!("U_{login}");
            let mut c = hold_by(Person, login, Some(&id));
            c.created = At::new(at);
            c
        };
        let j = with_holds(vec![by("mallory", 300), by("eve", 310)], vec![]);
        assert_eq!(j.hold_asks(7, 300), ["U_eve", "U_mallory"]);
        assert_eq!(j.hold_asks(7, 301), ["U_eve"]);
        assert!(j.hold_asks(7, 311).is_empty());
        let j = with_holds(vec![by("mallory", 300), by("ann", 250)], vec![]);
        assert!(j.hold_asks(7, 200).is_empty());
        assert_eq!(j.hold_asks(7, 260), ["U_mallory"]);
        let lifted = vec![on(Ready, "E1", "bob", 305)];
        let j = with_holds(vec![by("mallory", 300), by("eve", 310)], lifted);
        assert_eq!(j.hold_asks(7, 200), ["U_eve"]);
        // One that does not count hides no older one that does.
        let mut j = with_holds(vec![by("carl", 300), by("mallory", 310)], vec![]);
        j.told_standing("U_mallory", &Ok(Standing::Read));
        assert_eq!(j.hold_asks(7, 200), ["U_carl"]);
        j.told_standing("U_carl", &Ok(Standing::Triage));
        assert_eq!(j.unheld(7, 200), Err(Ended::Held("carl".into())));
    }

    /// A hold in the second of the approval or later ends it; one edited
    /// counts from its edit. A person's ready after it lifts it.
    #[test]
    fn a_hold_ends_the_approvals_before_it_until_a_person_applies_ready() {
        let ann = || hold_by(tehas_ports::AccountKind::Person, "ann", Some("U_ann"));
        let by_ann = || Err(Ended::Held("ann".to_string()));
        let one = |c: Comment| Ok(Whole::new(vec![c]));
        assert_eq!(held(one(ann()), 299, vec![]), by_ann());
        assert_eq!(held(one(ann()), 300, vec![]), by_ann());
        assert_eq!(held(one(ann()), 301, vec![]), Ok(()));
        let mut edited = ann();
        edited.edited = Some(tehas_ports::At::new(400));
        assert_eq!(held(one(edited), 400, vec![]), by_ann());
        for (login, at, want) in [
            ("bob", 301, Ok(())),
            ("bob", 300, by_ann()),
            ("mill", 301, by_ann()),
            ("factory-bot", 301, by_ann()),
            ("mallory", 301, by_ann()),
        ] {
            let h = vec![on(Ready, "E1", login, at)];
            assert_eq!(held(one(ann()), 200, h), want, "{login} {at}");
        }
    }

    /// Comments not read whole, and comments nobody asked for, are a doubt.
    #[test]
    fn a_hold_that_could_not_be_read_is_a_doubt() {
        let doubt = Err(Ended::Unread(Why::HoldUnread));
        assert_eq!(held(Err(port::unread()), 200, vec![]), doubt);
        let mut j = judged(issue(&[Ready], vec![]));
        j.read_holds(7, None);
        assert!(j.holds_asked(7));
        assert_eq!(j.unheld(7, 200), doubt);
        let c = port::credit(&port::held(), None, &port::took(vec![], false));
        assert!(!c.holds_asked(7));
        assert_eq!(c.unheld(7, 200), doubt);
    }

    /// The comments read for the approval are read for a hold as well.
    #[test]
    fn a_comment_credits_no_start_past_a_newer_hold() {
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let h = port::took(vec![], false);
        let mut hold = hold_by(tehas_ports::AccountKind::Person, "bob", Some("U_bob"));
        for (at, want) in [(199, None), (200, Some(Why::CommentHeld))] {
            hold.created = tehas_ports::At::new(at);
            let approval = said("C1", Some("ann"), Some("U_ann"), 200, false);
            let ap = approves_of(vec![approval, hold.clone()], Some(&[]));
            let c = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
            assert_eq!(why(c), want, "{at}");
        }
    }

    /// The newest comment that names them stands: two comments, the later
    /// one's id and author are the credit's.
    #[test]
    fn the_newest_comment_that_names_them_is_the_one_that_stands() {
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let h = port::took(vec![], false);
        let ap = approves_of(
            vec![
                said("C1", Some("ann"), Some("U_ann"), 200, false),
                said("C2", Some("bob"), Some("U_bob"), 300, false),
            ],
            Some(&[]),
        );
        let got = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
        let c = got.credited().expect("the newest stands");
        assert_eq!((c.by(), c.event_id()), ("bob", "C2"));
    }

    /// A newer comment of the same form from an account that may not
    /// approve does not block an allowed account's approval: the newest
    /// comment of an allowed author stands.
    #[test]
    fn a_strangers_newer_comment_does_not_block_an_allowed_one() {
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let h = port::took(vec![], false);
        for edited in [false, true] {
            let ap = approves_of(
                vec![
                    said("C1", Some("ann"), Some("U_ann"), 200, false),
                    said("C2", Some("mallory"), Some("U_mallory"), 300, edited),
                ],
                Some(&[]),
            );
            let got = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
            let c = got.credited().expect("ann's approval stands");
            assert_eq!((c.by(), c.event_id()), ("ann", "C1"));
        }
    }

    /// A comment that names them says no once it was edited, once it
    /// started something, and when its author may not approve. A used mark
    /// the factory itself posted counts beside the store's list.
    #[test]
    fn an_edited_used_or_stranger_comment_credits_nothing() {
        let h = port::took(vec![], false);
        let not = |items: Vec<Comment>, used: Option<&[&str]>| {
            let ap = approves_of(items, used);
            why(port::credit_on(&port::held(), None, &h, Some(&ap)).start_credit(7))
        };
        assert_eq!(
            not(
                vec![said("C1", Some("ann"), Some("U_ann"), 200, true)],
                Some(&[])
            ),
            Some(Why::CommentEdited)
        );
        assert_eq!(
            not(
                vec![said("C1", Some("ann"), Some("U_ann"), 200, false)],
                Some(&["C1"])
            ),
            Some(Why::CommentUsed)
        );
        // The factory's own used-mark comment says the same without the store.
        let mut mark = said("C9", Some("factory-bot"), Some("U_factory-bot"), 250, false);
        mark.body = crate::approval::used_mark_text("C1");
        assert_eq!(
            not(
                vec![said("C1", Some("ann"), Some("U_ann"), 200, false), mark],
                Some(&[])
            ),
            Some(Why::CommentUsed)
        );
        assert_eq!(
            not(
                vec![said("C1", Some("mallory"), Some("U_mallory"), 200, false)],
                Some(&[])
            ),
            Some(Why::CommentAuthor)
        );
        assert_eq!(
            not(vec![said("C1", None, None, 200, false)], Some(&[])),
            Some(Why::CommentAuthor)
        );
        assert_eq!(
            not(vec![said("C1", Some("ann"), None, 200, false)], Some(&[])),
            Some(Why::CommentAuthor)
        );
        // The bot's own comment names no approval, whatever it says.
        assert_eq!(
            not(
                vec![said(
                    "C1",
                    Some("factory-bot"),
                    Some("U_factory-bot"),
                    200,
                    false
                )],
                Some(&[])
            ),
            Some(Why::CommentAuthor)
        );
        // The millwright's does not either.
        assert_eq!(
            not(
                vec![said("C1", Some("mill"), Some("U_mill"), 200, false)],
                Some(&[])
            ),
            Some(Why::CommentAuthor)
        );
    }

    /// A stranger's comment is refused for its author first, even when it
    /// was also edited or used, so the reply tells the stranger that only
    /// an account on the list may approve, not to write a new comment.
    #[test]
    fn a_stranger_s_edited_or_used_comment_is_refused_for_its_author() {
        let h = port::took(vec![], false);
        let not = |items: Vec<Comment>, used: Option<&[&str]>| {
            let ap = approves_of(items, used);
            why(port::credit_on(&port::held(), None, &h, Some(&ap)).start_credit(7))
        };
        let mallory = |edited| said("C1", Some("mallory"), Some("U_mallory"), 200, edited);
        assert_eq!(
            not(vec![mallory(true)], Some(&[])),
            Some(Why::CommentAuthor)
        );
        assert_eq!(
            not(vec![mallory(false)], Some(&["C1"])),
            Some(Why::CommentAuthor)
        );
        assert_eq!(
            not(vec![mallory(true)], Some(&["C1"])),
            Some(Why::CommentAuthor)
        );
        assert_eq!(not(vec![mallory(false)], None), Some(Why::CommentAuthor));
    }

    /// The line is read in the text as it was written, markers and all,
    /// not in the text the markers were taken out of: a person on the site
    /// sees the lines a marker wrapper or an unclosed opener holds.
    #[test]
    fn a_comment_is_read_as_it_was_written() {
        use crate::text::tables::{close, marker, word};
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let h = port::took(vec![], false);
        let credits = |c: Comment| {
            let ap = approves_of(vec![c], Some(&[]));
            port::credit_on(&port::held(), Some(&ready), &h, Some(&ap))
                .start_credit(7)
                .credited()
                .is_some()
        };
        let line = format!("Start #7 on {SUM}.");
        let written = |raw: String| {
            let mut c = said("C1", Some("ann"), Some("U_ann"), 200, false);
            c.raw = Some(raw);
            c
        };
        assert!(credits(written(line.clone())));
        // The markers as host/markers.tsv writes them, and an opener of a
        // word no row has.
        let attempt = marker("LastAttempt", &[("base", "abc")]);
        let end = close("LastAttempt");
        let finish = marker("Finish", &[("issue", "7"), ("result", "opened")]);
        let unknown = format!("<!-- {}zzz", word());
        for raw in [
            format!("{attempt}\nDo not start this.\n{end}\n{line}"),
            format!("{line}\n{attempt}\nDo not start this.\n{end}"),
            format!("Start #7 on {unknown} do NOT start this\n\n--> {SUM}."),
            format!("{line}{unknown} do NOT start\n{finish}"),
            format!("{finish}{line}"),
        ] {
            assert!(!credits(written(raw.clone())), "{raw:?}");
        }
        // Without the written text, a comment that held a marker approves
        // nothing.
        let mut marked = said("C1", Some("ann"), Some("U_ann"), 200, false);
        marked.markers = vec![tehas_ports::Marker::HoldCleared];
        assert!(!credits(marked));
    }

    /// What could not be read approves nothing and waits: the comments
    /// whole, or the mark of the comments already used.
    #[test]
    fn a_comment_read_that_failed_approves_nothing() {
        let h = port::took(vec![], false);
        let unread = Approves {
            comments: Err(port::unread()),
            sum: SUM.to_string(),
            used: Some(Default::default()),
            last_start: None,
            capped: false,
        };
        assert_eq!(
            why(port::credit_on(&port::held(), None, &h, Some(&unread)).start_credit(7)),
            Some(Why::CommentUnread)
        );
        let mark_unread = Approves {
            comments: Ok(Whole::new(vec![said(
                "C1",
                Some("ann"),
                Some("U_ann"),
                200,
                false,
            )])),
            sum: SUM.to_string(),
            used: None,
            last_start: None,
            capped: false,
        };
        assert_eq!(
            why(port::credit_on(&port::held(), None, &h, Some(&mark_unread)).start_credit(7)),
            Some(Why::CommentMarkUnread)
        );
        // An issue past the poll's cap of comment reads waits as well: its
        // comments were not read this poll.
        let mut capped = approves_of(
            vec![said("C1", Some("ann"), Some("U_ann"), 200, false)],
            Some(&[]),
        );
        capped.capped = true;
        assert_eq!(
            why(port::credit_on(&port::held(), None, &h, Some(&capped)).start_credit(7)),
            Some(Why::CommentCapped)
        );
    }

    /// A label that credits the start stands on its own: the comment is
    /// never weighed against a credited application, and a comment that
    /// names no sum leaves the label's verdict as it was.
    #[test]
    fn a_label_that_credits_the_start_is_weighed_alone() {
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let h = port::took(vec![port::marked("E1", "ann", "U_ann", 100)], false);
        let ap = approves_of(
            vec![said("C1", Some("mallory"), Some("U_mallory"), 200, false)],
            Some(&[]),
        );
        let got = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
        let c = got.credited().expect("the label still credits the start");
        assert_eq!(c.proof(), Proof::LabelEvent);
        assert_eq!((c.by(), c.event_id()), ("ann", "E1"));
    }

    /// A start spends every comment written before it: an allowed
    /// account's comment and its label start a cycle, and a later label of
    /// a stranger, the text unchanged, finds the old comment spent and
    /// starts nothing.
    #[test]
    fn a_comment_written_before_the_last_start_starts_nothing() {
        let ready = [tehas_ports::Mark::Act(tehas_ports::Act::Approve)];
        let h = port::took(
            vec![
                port::marked("E1", "ann", "U_ann", 100),
                port::marked("E2", "eve", "U_eve", 300),
            ],
            false,
        );
        let mut ap = approves_of(
            vec![said("C1", Some("ann"), Some("U_ann"), 90, false)],
            Some(&[]),
        );
        ap.last_start = Some(110);
        let got = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
        assert_eq!(why(got), Some(Why::NotAllowed));
        // One written after that start still stands.
        ap.comments = Ok(Whole::new(vec![said(
            "C2",
            Some("ann"),
            Some("U_ann"),
            120,
            false,
        )]));
        let got = port::credit_on(&port::held(), Some(&ready), &h, Some(&ap)).start_credit(7);
        assert_eq!(got.credited().map(Credited::event_id), Some("C2"));
    }

    /// With no comment read given, a start is credited by label alone, as
    /// it was before the comment approval: nothing a comment could have
    /// said changes it.
    #[test]
    fn with_no_comment_read_no_comment_credits_a_start() {
        let h = port::took(vec![], false);
        let c = port::credit_on(&port::held(), None, &h, None).start_credit(7);
        assert_eq!(why(c), Some(Why::CarriedUnknown));
    }
}
