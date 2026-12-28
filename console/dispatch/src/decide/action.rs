//! What a poll decides to do, one action at a time. `apply` still reads
//! each as JSON: `From<&Action> for Value` gives the keys it routes on.

use crate::snapshot::{CommentId, Given};
use serde_json::{json, Map, Value};
use tehas_core::approval::LastEdit;
use tehas_core::driver::{Driver, BY_DEFAULT};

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
    /// The comment-approval reply, said once for the issue and the
    /// refusal: state/approval/<n>.said holds the key last told.
    ApprovalSaid {
        issue: u64,
        key: String,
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
    ParkRetry {
        issue: u64,
        how: Spend,
    },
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
            | Action::ParkRetry { issue, .. }
            | Action::PlanEnd { issue, .. }
            | Action::PlanClose { issue, .. }
            | Action::Reap { lock: issue, .. } => Some(*issue),
            Action::RefreshDrop(n)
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
    /// The line logged once that read says the change is still due.
    pub first: Option<String>,
    /// The question this change answers: its id and who answered.
    pub answered: Option<(String, String)>,
}

impl LabelChange {
    pub fn new(issue: u64, remove: &[&str], fail: impl Into<String>) -> Self {
        LabelChange {
            issue,
            remove: remove.iter().map(|l| l.to_string()).collect(),
            add: Vec::new(),
            fail: fail.into(),
            say: None,
            log: None,
            reread: None,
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
    /// A session starts, on `label` of `by`. `at` is the moment the label
    /// event says, carried so the start can record the act with its own
    /// time: none when no person's label stands behind the turn.
    First {
        label: String,
        by: String,
        refine: bool,
        title: Option<String>,
        body: Option<String>,
        log: String,
        brief_extra: Option<String>,
        epic: Option<u64>,
        /// The label event the session rests on, and the issue it is on.
        rests: Option<(String, u64)>,
        /// The park reason of a refine the poll started on its own.
        auto: Option<String>,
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
}

/// Why a park's retry or refine is spent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spend {
    Outage,
    Skipped,
    Refine,
}

impl Spend {
    pub fn word(self) -> &'static str {
        match self {
            Spend::Outage => "outage",
            Spend::Skipped => "skipped",
            Spend::Refine => "refine",
        }
    }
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
                put("remove", json!(["tehas:refreshing"]));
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
            Action::Sweep { issue, log, why } => {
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
                        label,
                        by,
                        refine,
                        title,
                        body,
                        log,
                        brief_extra,
                        epic,
                        rests,
                        auto,
                        at,
                    } => {
                        put("kind", json!("first"));
                        put("label", json!(label));
                        put("by", json!(by));
                        if let Some(t) = at {
                            put("at", json!(t));
                        }
                        put("refine", json!(refine));
                        put("title", json!(title));
                        put("body", json!(body));
                        put("log", json!(log));
                        if let Some(b) = brief_extra {
                            put("brief_extra", json!(b));
                        }
                        if let Some(e) = epic {
                            put(crate::text::EPIC, json!(e));
                        }
                        if let Some((event, on)) = rests {
                            put("rests_event", json!(event));
                            put("rests_on", json!(on));
                        }
                        if let Some(r) = auto {
                            put("auto", json!(r));
                        }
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
            Action::ParkRetry { issue, how } => {
                put("park_retry", json!(issue));
                put("how", json!(how.word()));
            }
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
        };
        assert_eq!(sweep.issue_log(), None);
    }
}
