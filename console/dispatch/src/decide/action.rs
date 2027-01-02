//! What a poll decides to do, one action at a time. `apply` still reads
//! each as JSON: `From<&Action> for Value` gives the keys it routes on.

use crate::snapshot::{CommentId, Given};
use serde_json::{json, Map, Value};
use tehas_core::approval::LastEdit;
use tehas_core::driver::{Driver, BY_DEFAULT};

use super::clean::{PLANNING, RUNNING};
use super::plan::PLAN;
use super::retry::ASKS;
use super::{ATTENTION, READY};

/// The mark of a question that waits for a person.
const ASK: &str = ASKS[0];
/// The mark of a pull request whose refresh runs.
pub(crate) const REFRESHING: &str = "tehas:refreshing";

/// A comment's databaseId as GitHub gave it, None when it gave none.
pub type CommentRef = Option<CommentId>;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Label(LabelChange),
    /// Said once for each key: the refresh's hold a person can act on.
    SayOnce {
        issue: u64,
        key: String,
        say: String,
    },
    /// What an issue wants to start, said once: state/approval/<n>.said
    /// holds the key last told.
    ApprovalSaid {
        issue: u64,
        key: String,
        say: String,
    },
    /// What `tehas:refine` does, told once on an issue that carries it.
    RefineSaid {
        issue: u64,
        say: String,
    },
    /// The park's hold, said once.
    ParkTold {
        issue: u64,
        say: String,
    },
    /// A comment, and our markers beside its text, typed: the text holds
    /// none (T4.7).
    Say {
        issue: u64,
        say: String,
        markers: Vec<tehas_ports::Marker>,
    },
    /// The answer `tehas answer` gave to the question `id` is taken away.
    AnswerDrop {
        issue: u64,
        id: u64,
        fail: String,
        say: Option<String>,
    },
    /// A question asked before 2.0, open at the upgrade, asked again in
    /// 2.0's words once (#2782): `body` posted (None for a stop that offers
    /// nothing to decide), the question recorded with `offers`, the old
    /// comment `old` (whose text is `old_body`) told once that it is
    /// superseded, and taken off the record.
    Reask {
        issue: u64,
        /// The label taken off once the old question is off the record.
        unlabel: Option<String>,
        kind: String,
        old: String,
        old_body: String,
        /// The old comment's revision as it was read: its edit is made at it.
        since: tehas_ports::Revision,
        body: Option<String>,
        offers: String,
    },
    /// The question of a cycle that parked and could not ask it: `body`
    /// posted and recorded with `offers`, and the marks of a park put on in
    /// place of the running one, which comes off last. `first` is the line
    /// logged once a read says the running mark is still there. `since`, the
    /// end's time: a question made since then is this one, not asked again.
    ParkAsk {
        issue: u64,
        first: String,
        body: String,
        offers: String,
        since: i64,
    },
    /// The question `id` on record of `issue`, whose sum is of before T4.7,
    /// takes `sum`, the sum of its visible text, when `posted`, the sum of
    /// its comment as read now, is the sum on record; else no sum
    /// (`question-adopt`). Nothing is written to the code host.
    Adopt {
        issue: u64,
        id: String,
        posted: String,
        sum: Option<String>,
    },
    /// tehas:refreshing comes off a pull request.
    Unmark {
        pr: u64,
        log: String,
    },
    PlanNote {
        issue: u64,
        kind: NoteKind,
        id: String,
        say: String,
    },
    RefreshDrop(u64),
    RefreshHeld(String),
    BranchNote(String),
    /// The container of a cycle of `lock`'s issue removed: apply removes
    /// it only while no cycle holds that issue's lock.
    Reap {
        name: String,
        why: String,
        lock: u64,
    },
    Quiet {
        issue: u64,
        said_for: u64,
        now: u64,
        due: QuietDue,
    },
    /// A finished cycle stopped, for the reason this poll read.
    StopDone {
        issue: u64,
        why: super::known::Reason,
    },
    /// An open record no process holds the lock of, ended as lost.
    Lost {
        issue: u64,
        attempt: u64,
    },
    /// What a cycle left for an issue removed, for the reason this poll
    /// read.
    Sweep {
        issue: u64,
        log: String,
        why: super::known::Reason,
        /// The workspace and what is no tree too, and not only old trees set aside.
        whole: bool,
        /// How long a tree is kept.
        days: u64,
    },
    PlanCollect(u64),
    PlanPost(u64),
    /// A planning session closed, for the reason this poll read.
    PlanClose {
        issue: u64,
        why: super::known::Reason,
    },
    PlanStartDrop(u64),
    Units {
        first: u64,
    },
    IndexGate {
        running: Vec<u64>,
    },
    PlanTurn {
        issue: u64,
        turn: Turn,
    },
    /// The retry of a park after a provider outage, spent.
    ParkRetry(u64),
    PlanEnd {
        issue: u64,
        say: String,
    },
    Start(Box<CycleStart>),
}

impl Action {
    /// The issue and the line of an action that names both: a label change
    /// that logs.
    pub fn issue_log(&self) -> Option<(u64, &str)> {
        match self {
            Action::Label(l) => Some((l.issue, l.log.as_deref()?)),
            _ => None,
        }
    }

    pub fn is_start(&self) -> bool {
        matches!(self, Action::Start(_))
    }

    /// The issue the action acts on, where it names one.
    pub fn issue(&self) -> Option<u64> {
        match self {
            Action::Label(l) => Some(l.issue),
            Action::SayOnce { issue, .. }
            | Action::ApprovalSaid { issue, .. }
            | Action::RefineSaid { issue, .. }
            | Action::ParkTold { issue, .. }
            | Action::Say { issue, .. }
            | Action::AnswerDrop { issue, .. }
            | Action::Reask { issue, .. }
            | Action::ParkAsk { issue, .. }
            | Action::Adopt { issue, .. }
            | Action::PlanNote { issue, .. }
            | Action::Quiet { issue, .. }
            | Action::StopDone { issue, .. }
            | Action::Lost { issue, .. }
            | Action::Sweep { issue, .. }
            | Action::PlanTurn { issue, .. }
            | Action::PlanEnd { issue, .. }
            | Action::PlanClose { issue, .. }
            | Action::Reap { lock: issue, .. } => Some(*issue),
            Action::RefreshDrop(n)
            | Action::ParkRetry(n)
            | Action::PlanCollect(n)
            | Action::PlanPost(n)
            | Action::PlanStartDrop(n) => Some(*n),
            Action::Start(st) => Some(st.issue),
            Action::Unmark { .. }
            | Action::RefreshHeld(_)
            | Action::BranchNote(_)
            | Action::Units { .. }
            | Action::IndexGate { .. } => None,
        }
    }

    /// What a dry poll says in place of the action: its own line, and each write at
    /// the code host that this line does not name. Of an action whose outcome is read
    /// only when it is carried out, a line with `may` says what it can write. Empty for
    /// an action that only keeps a record on this host.
    pub fn would(&self) -> Vec<String> {
        let own = self.would_do().into_iter();
        own.chain(self.would_write()).collect()
    }

    /// The same with the words of a rule in front, which give the reason. They stand
    /// in place of the action's own line only where they begin with it.
    pub fn would_as(&self, words: String) -> Vec<String> {
        let own = (self.would_do()).filter(|own| !begins_with(&words, own));
        let words = std::iter::once(words);
        words.chain(own).chain(self.would_write()).collect()
    }

    /// The action's own line: the start, stop or removal on this host, or its first
    /// write. The match names every action, as that of [`Action::would_write`] does,
    /// so a new one has its words before it compiles.
    fn would_do(&self) -> Option<String> {
        match self {
            Action::Label(l) => l.would(),
            Action::AnswerDrop { issue, .. } => Some(format!(
                "would take away the answer given to the question of #{issue}"
            )),
            Action::Reask { issue, .. } => Some(format!("would ask #{issue}'s question again")),
            Action::ParkAsk { issue, .. } => Some(format!(
                "would take {RUNNING} off #{issue} and put {ATTENTION} and {ASK} on it"
            )),
            Action::Adopt { issue, .. } => Some(format!(
                "would adopt the sum of #{issue}'s question as its visible text's"
            )),
            Action::Unmark { pr, .. } => {
                Some(format!("would take {REFRESHING} off pull request #{pr}"))
            }
            Action::Reap { name, why, .. } => Some(format!(
                "would remove the container {name}, if one is left: {why}"
            )),
            Action::Quiet { issue, due, .. } => {
                let unit = tehas_core::units::cycle(*issue);
                match due {
                    QuietDue::Wait => None,
                    QuietDue::Stop { .. } => Some(format!("would stop {unit}")),
                    QuietDue::Again { .. } => Some(format!("would ask {unit} to stop again")),
                    QuietDue::Line { .. } => Some(format!(
                        "would say that {unit} needs a person and ask no more"
                    )),
                }
            }
            Action::StopDone { issue, .. } => {
                Some(format!("would stop {}", tehas_core::units::cycle(*issue)))
            }
            Action::Lost { issue, .. } => Some(format!("would end #{issue} as lost")),
            Action::Sweep { issue, .. } => {
                Some(format!("would remove what #{issue} left on this host"))
            }
            Action::PlanClose { issue, .. } => {
                Some(format!("would close the planning session of #{issue}"))
            }
            Action::PlanEnd { issue, .. }
            | Action::PlanTurn {
                issue,
                turn: Turn::Over { .. },
            } => Some(format!("would end the planning session of #{issue}")),
            Action::Start(st) => Some(format!("would run a cycle for #{}", st.issue)),
            // A cycle that runs leaves both as they are.
            Action::IndexGate { running } if !running.is_empty() => None,
            Action::IndexGate { .. } => Some(
                "would update the checkout, and refresh the code index first where that is due"
                    .into(),
            ),
            Action::SayOnce { .. }
            | Action::ApprovalSaid { .. }
            | Action::RefineSaid { .. }
            | Action::ParkTold { .. }
            | Action::Say { .. }
            | Action::PlanNote { .. }
            | Action::PlanCollect(_)
            | Action::PlanPost(_)
            | Action::PlanTurn { .. }
            | Action::RefreshDrop(_)
            | Action::RefreshHeld(_)
            | Action::BranchNote(_)
            | Action::ParkRetry(_)
            | Action::PlanStartDrop(_)
            | Action::Units { .. } => None,
        }
    }

    /// Each write of the action at the code host that its own line does not name: the
    /// comment with its words, and the marks.
    fn would_write(&self) -> Vec<String> {
        let one = |line: String| vec![line];
        match self {
            Action::Label(LabelChange { issue, say, .. })
            | Action::AnswerDrop { issue, say, .. } => {
                say.iter().map(|say| would_say(*issue, say)).collect()
            }
            Action::SayOnce { issue, say, .. }
            | Action::ApprovalSaid { issue, say, .. }
            | Action::RefineSaid { issue, say }
            | Action::ParkTold { issue, say }
            | Action::Say { issue, say, .. }
            | Action::PlanNote { issue, say, .. } => one(would_say(*issue, say)),
            Action::Reask {
                issue,
                body,
                unlabel,
                ..
            } => {
                let asks = body.iter().map(|body| would_ask(*issue, body));
                let off = unlabel.iter();
                asks.chain(off.map(|label| format!("would take {label} off #{issue}")))
                    .chain([format!(
                        "would write below the old question of #{issue} that it is superseded"
                    )])
                    .collect()
            }
            Action::ParkAsk { issue, body, .. } => one(would_ask(*issue, body)),
            // What a turn gave is read by the hands alone.
            Action::PlanCollect(n) | Action::PlanPost(n) => one(format!(
                "may write on #{n}, once its planning turn has ended: a comment, the issue's title and text, and its labels, with {READY} the one that starts a cycle"
            )),
            Action::PlanTurn { issue, turn } => {
                let marks = format!("would put {PLANNING} on #{issue} and take {PLAN}, {ASK} and {ATTENTION} off it");
                match turn {
                    Turn::First { .. } => vec![
                        marks,
                        format!("would say on #{issue} that the planning session started"),
                    ],
                    Turn::Next { .. } => one(marks),
                    Turn::Over { max, .. } => would_end(*issue, &super::limit_reached(*max)),
                }
            }
            Action::PlanEnd { issue, say } => would_end(*issue, say),
            Action::Start(st) => {
                let n = st.issue;
                let off = match st.remove.as_slice() {
                    [] => String::new(),
                    off => format!(", take {} off it", off.join(" and ")),
                };
                let on_change = (st.extra.refresh.as_ref())
                    .map(|of| format!("would put {REFRESHING} on pull request #{}", of.pr));
                let assign = match on_change {
                    Some(_) => "",
                    None => ", assign it where the settings name somebody",
                };
                let marks = format!(
                    "would put {RUNNING} on #{n}{off}{assign} and say there that the cycle started"
                );
                let spends = (st.how == "answer")
                    .then(|| format!("would take away the answer given to the question of #{n}"));
                on_change.into_iter().chain([marks]).chain(spends).collect()
            }
            Action::Adopt { .. }
            | Action::Unmark { .. }
            | Action::Reap { .. }
            | Action::Quiet { .. }
            | Action::StopDone { .. }
            | Action::Lost { .. }
            | Action::Sweep { .. }
            | Action::PlanClose { .. }
            | Action::IndexGate { .. }
            | Action::RefreshDrop(_)
            | Action::RefreshHeld(_)
            | Action::BranchNote(_)
            | Action::ParkRetry(_)
            | Action::PlanStartDrop(_)
            | Action::Units { .. } => Vec::new(),
        }
    }

    /// An ending action that carries the reason this poll read for it: a
    /// stop, a sweep, a planning session closed, a container whose lock
    /// apply finds free.
    pub fn ends_with_reason(&self) -> bool {
        matches!(
            self,
            Action::StopDone { .. }
                | Action::Sweep { .. }
                | Action::PlanClose { .. }
                | Action::Reap { .. }
        )
    }
}

/// Whether `words` begin with the whole of `line`, and not with the front of a longer
/// word: `#7` is no part of `#70`.
fn begins_with(words: &str, line: &str) -> bool {
    let rest = words.strip_prefix(line).map(|rest| rest.chars().next());
    rest.is_some_and(|next| next.is_none_or(|c| !c.is_alphanumeric()))
}

/// The comment `say` on issue `n`, as a dry poll says it.
fn would_say(n: u64, say: &str) -> String {
    let say = say.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("would say on #{n}: {say}")
}

/// What the end of the planning session of issue `n` writes, with its comment `say`.
fn would_end(n: u64, say: &str) -> Vec<String> {
    vec![
        format!("would take {ASK}, {PLANNING}, {PLAN} and {ATTENTION} off #{n}"),
        would_say(n, say),
    ]
}

/// The same of a question, without the marker that stands below its text.
fn would_ask(n: u64, body: &str) -> String {
    let text = tehas_core::question::q_text(body, n);
    would_say(n, text.as_deref().unwrap_or(body))
}

/// Labels come off and on an issue, and what is said of it.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelChange {
    pub issue: u64,
    pub remove: Vec<String>,
    pub add: Vec<String>,
    pub fail: String,
    pub say: Option<String>,
    pub log: Option<String>,
    /// The label read again just before the change.
    pub reread: Option<String>,
    /// A label, and how often it had gone on or off when the poll read it: read
    /// again just before the change, which is not made where it went since.
    pub as_read: Option<(String, usize)>,
    /// The line logged once that read says the change is still due.
    pub first: Option<String>,
    /// The question this change answers: its id and who answered.
    pub answered: Option<(String, String)>,
}

impl LabelChange {
    /// What a dry poll says in place of the change.
    fn would(&self) -> Option<String> {
        let n = self.issue;
        let (off, on) = (self.remove.join(" and "), self.add.join(" and "));
        match (off.is_empty(), on.is_empty()) {
            (true, true) => None,
            (false, true) => Some(format!("would take {off} off #{n}")),
            (true, false) => Some(format!("would put {on} on #{n}")),
            (false, false) => Some(format!("would take {off} off #{n} and put {on} on it")),
        }
    }

    pub fn new(issue: u64, remove: &[&str], fail: impl Into<String>) -> Self {
        LabelChange {
            issue,
            remove: remove.iter().map(|l| l.to_string()).collect(),
            add: Vec::new(),
            fail: fail.into(),
            say: None,
            log: None,
            reread: None,
            as_read: None,
            first: None,
            answered: None,
        }
    }

    pub fn put_on(mut self, add: &[&str]) -> Self {
        self.add = add.iter().map(|l| l.to_string()).collect();
        self
    }

    pub fn say(mut self, say: impl Into<String>) -> Self {
        self.say = Some(say.into());
        self
    }

    pub fn log(mut self, log: impl Into<String>) -> Self {
        self.log = Some(log.into());
        self
    }

    pub fn as_read(mut self, label: &str, turns: usize) -> Self {
        self.as_read = Some((label.to_string(), turns));
        self
    }

    pub fn reread(mut self, label: impl Into<String>, first: Option<String>) -> Self {
        self.reread = Some(label.into());
        self.first = first;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    MillwrightRefused,
}

impl NoteKind {
    pub fn word(self) -> &'static str {
        match self {
            NoteKind::MillwrightRefused => "millwright-refused",
        }
    }
}

/// What a quiet cycle is owed: the line is the one the store's answer is
/// expected to give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuietDue {
    Stop { log: String },
    Again { log: String },
    Line { log: String, said_only: bool },
    Wait,
}

/// A planning turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    /// A session starts, on the `tehas:plan` of `by`. `at` is the moment the label
    /// event says, carried so the start can record the act with its own
    /// time: none when no person's label stands behind the turn.
    First {
        by: String,
        title: Option<String>,
        body: Option<String>,
        log: String,
        epic: Option<u64>,
        /// The label event the session rests on, and the issue it is on.
        rests: Option<(String, u64)>,
        at: Option<String>,
    },
    /// The session goes on with an answer.
    Next {
        answer: String,
        by: String,
        /// When the site says the answer was given.
        at: Option<i64>,
        log: String,
        reply: Option<String>,
    },
    /// The same for a session that had its `max` turns. The hands look at that number
    /// themselves, under the lock of the turn, and end the session: what they are given
    /// is `next`.
    Over { next: Box<Turn>, max: u64 },
}

/// The start of a cycle: what start_cycles records and changes.
#[derive(Clone, Debug, PartialEq)]
pub struct CycleStart {
    pub issue: u64,
    pub by: String,
    pub how: String,
    pub at: String,
    pub given: String,
    pub remove: Vec<String>,
    pub verb: String,
    /// The line apply logs as the start begins.
    pub log: String,
    pub text: bool,
    pub body_sha256: String,
    pub title_sha256: Option<String>,
    pub links: Vec<String>,
    /// The last edit of that text, which the cycle holds its own read to.
    pub last_edit: Option<LastEdit>,
    pub extra: StartExtra,
}

/// What a start of its kind adds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartExtra {
    /// The driver the start runs, named in its record: since 2.4 every start
    /// names one.
    pub driver: Option<Driver>,
    /// A lean start the host's default chose, not a label.
    pub driver_by_default: bool,
    pub approved_label: Option<String>,
    pub retry: Option<RetryTick>,
    pub refresh: Option<RefreshOf>,
    /// The credit a person's label start rests on, for the claim to find
    /// again in the poll's credits.
    pub credit: Option<CreditRef>,
    /// The start's decision saw the attention label on a label list read
    /// whole, and a person's credited approval answers it: the cycle may
    /// take it off.
    pub attention: bool,
    /// The attempt of the parked cycle an outage-retry start rests on. The
    /// writer binds the row it records to that cycle's own approval before
    /// it claims it, so a stale decision starts nothing.
    pub rests_attempt: Option<u64>,
    /// What the lean driver cannot deliver of the issue's block
    /// ([`tehas_core::lean_says::warning`]), for the comment of a new start.
    pub warning: Option<String>,
}

/// Which credit a start rests on: the query and its issue, and the label
/// event the decision read there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreditRef {
    pub kind: CreditKind,
    pub issue: u64,
    pub event_id: String,
}

/// The query a start's credit is read by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreditKind {
    /// The issue's ready, or its blocked with no ready on it.
    Start,
    /// The person's plan label a plan with no open points rests on.
    Plan,
    /// The epic's ready, past the bot.
    Epic,
}

impl CreditKind {
    pub fn word(self) -> &'static str {
        match self {
            CreditKind::Start => "start",
            CreditKind::Plan => "plan",
            CreditKind::Epic => "parent",
        }
    }
}

/// The tick a retry starts on.
#[derive(Clone, Debug, PartialEq)]
pub struct RetryTick {
    pub comment: CommentRef,
    pub since: String,
    pub issue_alone: bool,
}

/// The pull request a refresh continues.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefreshOf {
    pub pr: u64,
    pub url: String,
    pub head_sha: String,
    pub base_sha: String,
    pub branch: String,
}

/// The keys the start's own fields write; `StartExtra` adds the rest.
const START_BASE: [&str; 12] = [
    "start",
    "by",
    "how",
    "at",
    "given",
    "remove",
    "verb",
    "log",
    "text",
    "body_sha256",
    "title_sha256",
    "links",
];

impl From<&Action> for Value {
    fn from(a: &Action) -> Self {
        let mut m = Map::new();
        let mut put = |k: &str, v: Value| {
            m.insert(k.into(), v);
        };
        match a {
            Action::Label(l) => {
                put("issue", json!(l.issue));
                put("remove", json!(l.remove));
                if !l.add.is_empty() {
                    put("add", json!(l.add));
                }
                put("fail", json!(l.fail));
                let opt = [
                    ("say", &l.say),
                    ("log", &l.log),
                    ("reread", &l.reread),
                    ("first", &l.first),
                ];
                for (k, v) in opt {
                    if let Some(v) = v {
                        put(k, json!(v));
                    }
                }
                if let Some((label, turns)) = &l.as_read {
                    put("as_read", json!({"label": label, "turns": turns}));
                }
                if let Some((id, by)) = &l.answered {
                    put("answered", json!({"id": id, "by": by}));
                }
            }
            Action::SayOnce { issue, key, say } => {
                put("issue", json!(issue));
                put("refresh_said", json!(key));
                put("say", json!(say));
            }
            Action::ApprovalSaid { issue, key, say } => {
                put("issue", json!(issue));
                put("approval_said", json!(key));
                put("say", json!(say));
            }
            Action::RefineSaid { issue, say } => {
                put("issue", json!(issue));
                put("refine_said", json!(true));
                put("say", json!(say));
            }
            Action::ParkTold { issue, say } => {
                put("issue", json!(issue));
                put("park_told", json!(true));
                put("say", json!(say));
            }
            Action::Say {
                issue,
                say,
                markers,
            } => {
                put("issue", json!(issue));
                put("say", json!(say));
                if !markers.is_empty() {
                    put("markers", json!(markers));
                }
            }
            Action::AnswerDrop {
                issue,
                id,
                fail,
                say,
            } => {
                put("answer_drop", json!(issue));
                put("id", json!(id));
                put("fail", json!(fail));
                if let Some(s) = say {
                    put("say", json!(s));
                }
            }
            Action::Reask {
                issue,
                unlabel,
                kind,
                old,
                old_body,
                since,
                body,
                offers,
            } => {
                put("reask", json!(issue));
                put("kind", json!(kind));
                put("old", json!(old));
                put("old_body", json!(old_body));
                put("since", json!(since.as_str()));
                put("body", json!(body));
                put("offers", json!(offers));
                put("unlabel", json!(unlabel));
            }
            Action::ParkAsk {
                issue,
                first,
                body,
                offers,
                since,
            } => {
                put("park_ask", json!(issue));
                put("first", json!(first));
                put("body", json!(body));
                put("offers", json!(offers));
                put("since", json!(since));
            }
            Action::Adopt {
                issue,
                id,
                posted,
                sum,
            } => {
                put("adopt", json!(issue));
                put("id", json!(id));
                put("posted", json!(posted));
                put("sum", json!(sum));
            }
            Action::Unmark { pr, log } => {
                put("pr", json!(pr));
                put("remove", json!([REFRESHING]));
                put("log", json!(log));
            }
            Action::PlanNote {
                issue,
                kind,
                id,
                say,
            } => {
                put("plan_note", json!(issue));
                put("kind", json!(kind.word()));
                put("id", json!(id));
                put("say", json!(say));
            }
            Action::RefreshDrop(n) => put("refresh_drop", json!(n)),
            Action::RefreshHeld(h) => put("refresh_held", json!(h)),
            Action::BranchNote(s) => put("branch_note", json!(s)),
            Action::Lost { issue, attempt } => {
                put("lost_cycle", json!(issue));
                put("attempt", json!(attempt));
            }
            Action::Reap { name, why, lock } => {
                put("reap", json!(name));
                put("why", json!(why));
                put("lock", json!(lock));
            }
            Action::Quiet {
                issue,
                said_for,
                now,
                due,
            } => {
                put("quiet", json!(issue));
                put("said_for", json!(said_for));
                put("now", json!(now));
                match due {
                    QuietDue::Stop { log } | QuietDue::Again { log } => {
                        put("log", json!(log));
                        put("stop", json!(true));
                    }
                    QuietDue::Line { log, said_only } => {
                        put("log", json!(log));
                        put("asked", json!(true));
                        put("said_only", json!(said_only));
                    }
                    QuietDue::Wait => {}
                }
            }
            Action::StopDone { issue, why } => {
                put("stop_done", json!(issue));
                put("why", json!(why.word()));
                put(
                    "reason",
                    json!({"kind": why.word(), "issue": why.issue(), "url": why.url()}),
                );
            }
            Action::Sweep {
                issue,
                log,
                why,
                whole,
                days,
            } => {
                put("whole", json!(whole));
                put("keep_days", json!(days));
                put("sweep", json!(issue));
                put("log", json!(log));
                put(
                    "reason",
                    json!({"kind": why.word(), "issue": why.issue(), "days": why.days()}),
                );
            }
            Action::PlanCollect(n) => put("plan_collect", json!(n)),
            Action::PlanPost(n) => put("plan_post", json!(n)),
            Action::PlanClose { issue, why } => {
                put("plan_close", json!(issue));
                put(
                    "reason",
                    json!({"kind": why.word(), "issue": why.issue(), "at": why.at()}),
                );
            }
            Action::PlanStartDrop(n) => put("plan_start_drop", json!(n)),
            Action::Units { first } => put("units", json!(first)),
            Action::IndexGate { running } => put("index_gate", json!(running)),
            Action::PlanTurn { issue, turn } => {
                put("plan_turn", json!(issue));
                match turn {
                    Turn::First {
                        by,
                        title,
                        body,
                        log,
                        epic,
                        rests,
                        at,
                    } => {
                        put("kind", json!("first"));
                        put("by", json!(by));
                        if let Some(t) = at {
                            put("at", json!(t));
                        }
                        put("title", json!(title));
                        put("body", json!(body));
                        put("log", json!(log));
                        if let Some(e) = epic {
                            put(crate::text::EPIC, json!(e));
                        }
                        if let Some((event, on)) = rests {
                            put("rests_event", json!(event));
                            put("rests_on", json!(on));
                        }
                    }
                    Turn::Over { next, .. } => {
                        let turn = (**next).clone();
                        return Value::from(&Action::PlanTurn {
                            issue: *issue,
                            turn,
                        });
                    }
                    Turn::Next {
                        answer,
                        by,
                        at,
                        log,
                        reply,
                    } => {
                        put("kind", json!("next"));
                        put("answer", json!(answer));
                        if let Some(at) = at {
                            put("answered_at", json!(at));
                        }
                        put("by", json!(by));
                        put("log", json!(log));
                        if let Some(r) = reply {
                            put("reply", json!(r));
                        }
                    }
                }
            }
            Action::ParkRetry(n) => put("park_retry", json!(n)),
            Action::PlanEnd { issue, say } => {
                put("plan_end", json!(issue));
                put("say", json!(say));
            }
            Action::Start(st) => return Value::from(&**st),
        }
        Value::Object(m)
    }
}

impl From<&CycleStart> for Value {
    fn from(st: &CycleStart) -> Self {
        let mut a = json!({
            "start": st.issue, "by": st.by, "how": st.how, "at": st.at,
            "given": st.given, "remove": st.remove, "verb": st.verb,
            "log": st.log, "text": st.text,
            "body_sha256": st.body_sha256, "title_sha256": st.title_sha256,
            "links": st.links,
        });
        let x = &st.extra;
        let mut put = |k: &str, v: Value| {
            debug_assert!(!START_BASE.contains(&k), "{k} is a start's own key");
            a[k] = v;
        };
        if let Some(e) = &st.last_edit {
            put(LastEdit::KEY, json!(e));
        }
        if let Some(d) = x.driver {
            put("driver", json!(d.word()));
        }
        if x.driver_by_default {
            put("driver_by", json!(BY_DEFAULT));
        }
        if let Some(l) = &x.approved_label {
            put("approved_label", json!(l));
        }
        if let Some(r) = &x.retry {
            put("comment", Given::json(r.comment.as_ref()));
            put("since", json!(r.since));
            if r.issue_alone {
                put("issue_alone", json!(true));
            }
        }
        if let Some(c) = &x.credit {
            put(
                "credit",
                json!({"kind": c.kind.word(), "issue": c.issue, "event_id": c.event_id}),
            );
        }
        if x.attention {
            put("attention", json!(true));
        }
        if let Some(t) = x.rests_attempt {
            put("rests_attempt", json!(t));
        }
        if let Some(w) = &x.warning {
            put("warning", json!(w));
        }
        if let Some(r) = &x.refresh {
            put("refresh_pr", json!(r.pr));
            put("refresh_url", json!(r.url));
            put(
                "refresh_of",
                json!({"pr": r.pr, "head_sha": r.head_sha, "base_sha": r.base_sha,
                    "branch": r.branch}),
            );
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> CycleStart {
        CycleStart {
            issue: 7,
            by: "alice".into(),
            how: "how".into(),
            at: "2026-10-01T00:00:00Z".into(),
            given: "approved".into(),
            remove: vec!["tehas:ready".into()],
            verb: "labelled".into(),
            log: "start #7".into(),
            text: true,
            body_sha256: "b".into(),
            title_sha256: Some("t".into()),
            links: vec![],
            last_edit: None,
            extra: StartExtra {
                driver: Some(Driver::Lean),
                driver_by_default: false,
                approved_label: Some("tehas:plan".into()),
                retry: Some(RetryTick {
                    comment: Some(Given::Number(5.into())),
                    since: "s".into(),
                    issue_alone: true,
                }),
                refresh: Some(RefreshOf {
                    pr: 3,
                    url: "u".into(),
                    head_sha: "h".into(),
                    base_sha: "b".into(),
                    branch: "main".into(),
                }),
                credit: None,
                attention: false,
                rests_attempt: None,
                warning: Some("w".into()),
            },
        }
    }

    #[test]
    fn a_start_s_extra_keys_override_none_of_its_own() {
        let v = Value::from(&Action::Start(Box::new(full())));
        let keys = v.as_object().unwrap().len();
        // Its own keys, and the nine of the extra.
        assert_eq!(keys, START_BASE.len() + 9, "{v}");
    }

    /// The harm: a dry poll says the label and not the comment that goes with it.
    #[test]
    fn a_dry_poll_says_the_comment_beside_the_label_and_the_answer() {
        let mut label = LabelChange::new(5, &["a-label"], "f");
        label.say = Some("Two\n\nlines".into());
        let answer = Action::AnswerDrop {
            issue: 6,
            id: 1,
            fail: "f".into(),
            say: Some("It is gone".into()),
        };
        assert_eq!(
            Action::Label(label).would(),
            ["would take a-label off #5", "would say on #5: Two lines"]
        );
        assert_eq!(
            answer.would(),
            [
                "would take away the answer given to the question of #6",
                "would say on #6: It is gone"
            ]
        );
    }

    #[test]
    fn only_a_label_change_that_logs_names_its_issue_and_line() {
        let l = LabelChange::new(4, &["tehas:ready"], "f");
        assert_eq!(Action::Label(l.clone()).issue_log(), None);
        assert_eq!(
            Action::Label(l.log("label #4")).issue_log(),
            Some((4, "label #4"))
        );
        let Some(crate::decide::known::Known::Open(read)) = crate::decide::known::read(4, "open")
        else {
            unreachable!("open is a read");
        };
        let sweep = Action::Sweep {
            issue: 4,
            log: "removed".into(),
            why: crate::decide::known::Reason::Aged { read, days: 7 },
            whole: true,
            days: 7,
        };
        assert_eq!(sweep.issue_log(), None);
    }
}
