//! A call of the state store in tehas's terms: the verb and what it is given,
//! typed, so no caller writes a verb's name or its flags. [`Verb::args`] is
//! the one place a call becomes the words the store parses; the store's own
//! tests (console/store/src/verb_tests.rs) hold every variant to its grammar.

use crate::order::Order;
use crate::plugin::run::{Kind, Trigger};
use crate::question::Choice;

/// How `cycle-end` ends a cycle's record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// `--stopped`: `tehas stop` took the cycle down.
    Stopped,
    /// `--status <word>`: the cycle's own report.
    Status(String),
    /// `--refused --rc <rc>`: a start that was refused.
    Refused(i32),
    /// `--lost`: a record its poll ended as lost, with no report.
    Lost,
}

/// What `plan-show` reads: the open sessions, or one issue's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plans {
    Open,
    Issue(u64),
}

/// The account of a cycle's report, as [`Verb::CycleEndByReport`] holds it:
/// the words of the run's end. The paths of the result and the progress are
/// given when their files stand, as the cycle's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndByReport {
    pub issue: u64,
    pub attempt: String,
    pub status: String,
    pub step: String,
    pub rc: String,
    pub oom: String,
    pub forks: String,
    pub runner_exit: Option<String>,
    pub host_saw: bool,
    pub stalled: Option<String>,
    pub timed: bool,
    pub branch: Option<String>,
    pub pr: Option<String>,
    pub result: Option<String>,
    pub progress: Option<String>,
    pub cap: Option<String>,
    pub park_reason: Option<String>,
    pub failure_kind: Option<String>,
    pub failure_cause: Option<String>,
    pub provider: bool,
    pub parked: bool,
    pub never_ran: bool,
    pub signalled: bool,
}

/// One call of the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verb {
    /// `init` with the four settings of the installation.
    Init {
        version: String,
        commit: String,
        instance: String,
        repo: String,
    },
    Check,
    Copy {
        to: String,
    },
    Load {
        from: String,
    },
    BackupShow,
    Upkeep {
        dry_run: bool,
    },
    /// `publish`, of the views or, with a file, of the health report.
    Publish {
        health: Option<String>,
    },
    CycleStartByHand {
        issue: u64,
    },
    /// `cycle-start`, with the pi-rukas commit of the image when it has one.
    /// `approval_at` is the `at` of the approval row the supervisor checked
    /// against the list of accounts allowed now: a start that would take
    /// another unused row is refused, so the row that starts is the row that
    /// was checked.
    CycleStart {
        issue: u64,
        rukas: Option<String>,
        by_hand: bool,
        approval_at: Option<String>,
    },
    CycleEnd {
        issue: u64,
        attempt: String,
        end: End,
    },
    /// `cycle-end` as the cycle's report ends it: the run's whole account.
    /// The account is wide, so it stands boxed, keeping the enum the size of
    /// its other calls.
    CycleEndByReport(Box<EndByReport>),
    /// `cycle-image`: the image and its settings on the record of the start.
    CycleImage {
        issue: u64,
        attempt: String,
        image: String,
        rukas: Option<String>,
        settings: Option<String>,
    },
    /// `cycle-heartbeat`: the step and status of a running cycle, or its end
    /// without a report. `progress` is its steps' numbers as `--flag <digits>`
    /// pairs, in the order they were read.
    CycleHeartbeat {
        issue: u64,
        attempt: Option<String>,
        running: bool,
        status: String,
        step: Option<String>,
        text: String,
        progress: Vec<(String, String)>,
    },
    CycleShow {
        issue: u64,
    },
    CyclesRunning,
    LocksHeld,
    ParkShow {
        issue: u64,
    },
    ParkRetry {
        issue: u64,
    },
    /// `park`: the cycle's park on record, its reason by tehas's word.
    Park {
        issue: u64,
        attempt: String,
        reason: String,
        step: Option<String>,
        pr: Option<String>,
    },
    /// `question-asked`: a question put on the record before it is asked.
    QuestionAsked {
        issue: u64,
        id: String,
        kind: String,
        body_sha: String,
        offers: String,
    },
    /// `question-answered --withdraw`: the question taken off the record.
    QuestionWithdrawn {
        issue: u64,
        id: String,
    },
    QuestionShow {
        issue: u64,
    },
    QuestionList {
        after: Option<u64>,
    },
    AnswerRecord {
        issue: u64,
        by: String,
        choice: Choice,
        option: Option<String>,
        text_file: Option<String>,
    },
    ApprovalRecord {
        issue: u64,
        at: String,
        by: String,
        how: String,
        body_sha: String,
        title_sha: Option<String>,
        /// `body_sha` sums the text as the site holds it.
        raw_form: bool,
    },
    ApprovalUndo {
        issue: u64,
        at: String,
        /// Keep the row that holds the issue's newest consumed mark out of
        /// every start's reach instead of deleting it: the undo of a unit
        /// that did not come up must not let one approval start twice.
        keep_mark: bool,
    },
    ApprovalCurrent {
        issue: u64,
    },
    /// `approval-view`: the approval of an issue, or of one attempt.
    ApprovalView {
        issue: u64,
        attempt: Option<String>,
    },
    /// `settings-view`: the settings a cycle ran with.
    SettingsView {
        issue: u64,
        attempt: String,
    },
    ApprovalHosts,
    /// `approval-consumed`: how far a start used up each issue's
    /// applications.
    ApprovalConsumed,
    /// `approval-used`: the comment ids of the approval comments that
    /// started something, and each issue's newest start. A used comment
    /// approves nothing again, even after a copy of the store is put back,
    /// and a start spends every comment written before it.
    ApprovalUsed,
    /// `records --issue`: the plugin records of an issue.
    Records {
        issue: u64,
    },
    PlanShow(Plans),
    HistoryShow {
        issue: Option<u64>,
    },
    /// `poll-show`, with `--api --now <now>` for the answer of `tehas api`.
    PollShow {
        api_now: Option<i64>,
    },
    PollIdle {
        since: u64,
        budget: String,
    },
    OrderShow,
    OrderSet(Order),
    OrderClear,
    PluginRunBegin {
        plugin: String,
        commit: String,
        kind: Kind,
        how: Trigger,
        by: String,
        head: String,
    },
    PluginRunEnd {
        run: u64,
        result: String,
        size: Option<usize>,
        tokens: Option<u64>,
    },
    /// `plugin-runs --plugin <name>`, with `--no-calls` to leave the calls out.
    PluginRuns {
        plugin: String,
        no_calls: bool,
    },
    /// `park-show` with no issue: the parks owed a start (`--automatic`)
    /// or a refine (`--refine`).
    ParksOwed {
        refine: bool,
    },
    /// `question-known <n> --id <id>`: whether the comment's question the
    /// poll reads is the one on record.
    QuestionKnown {
        issue: u64,
        id: String,
    },
    /// `question-asked` as the poll records a comment whose body it did not
    /// read: no `--body-sha`, so the store keeps no sum of it.
    QuestionReasked {
        issue: u64,
        id: String,
        kind: String,
        offers: Option<String>,
    },
    /// `question-answered <n> --id <id> --by <who>`: the answer on record.
    QuestionAnswered {
        issue: u64,
        id: String,
        by: String,
    },
    /// `answer-drop <n> --id <id>`: an answer the poll could not act on,
    /// taken off the record.
    AnswerDrop {
        issue: u64,
        id: String,
    },
    /// `question-adopt`: a question of before 2.0 takes 2.0's form in place
    /// of its sum of before. With `body_sha`, the sum of its visible text.
    QuestionAdopt {
        issue: u64,
        id: String,
        posted_sha: String,
        body_sha: Option<String>,
    },
    /// `park-told <n>`: the park's tell is made, so the poll says it once.
    ParkTold {
        issue: u64,
    },
    /// `plan-note <n> --kind <kind> --id <id>`: a note of a planning
    /// session, said once.
    PlanNote {
        issue: u64,
        kind: String,
        id: String,
    },
    /// `journal-open`: the actions the journal holds open.
    JournalOpen,
    /// `journal-settle --action <n>`: an action's end. `result` and
    /// `evidence` settle an action the poll read done; `abandoned` is the
    /// settling poll's word for one its read did not find.
    JournalSettle {
        action: String,
        result: Option<String>,
        evidence: Option<String>,
        abandoned: bool,
    },
    /// `journal-settle --action <id> --never-sent`: the row was never
    /// attempted. The store closes no other.
    JournalNeverSent {
        action: String,
    },
    /// `journal-settle --action <id> --for-person`: no read can settle the
    /// action, so the store lets a person do it.
    JournalForPerson {
        action: String,
    },
    /// `cycle-note <n> --kind quiet --said-for <key>`: the quiet episode on
    /// record, and whether the poll owes the cycle a word.
    CycleNote {
        issue: u64,
        said_for: String,
    },
    /// `cycle-stop-asked <n>`: the poll asked the unit to stop. With
    /// `said_only`, the line was said and no stop asked.
    CycleStopAsked {
        issue: u64,
        said_only: bool,
    },
    /// `plan-begin <n>`: a planning session on record, its brief read from
    /// the file.
    PlanBegin {
        issue: u64,
        by: String,
        label: String,
        brief_file: String,
        auto: bool,
        /// The label event the session was opened on, None where none is
        /// known.
        event_id: Option<String>,
        /// The epic that event is on, None for the issue itself.
        epic: Option<u64>,
    },
    /// `plan-begin <n> --undo`: a session the poll put back.
    PlanBeginUndo {
        issue: u64,
    },
    /// `plan-answer <n> --turn <n>`: a planning turn's answer, its text read
    /// from the file; `millwright` marks a turn of the millwright.
    PlanAnswer {
        issue: u64,
        turn: String,
        by: String,
        text_file: String,
        millwright: bool,
        /// When the reply was given, by the site's clock.
        at: Option<u64>,
    },
    /// `plan-answer <n> --turn <n> --undo`: a turn the poll put back.
    PlanAnswerUndo {
        issue: u64,
        turn: String,
    },
    /// `plan-end <n> --turn <n>`: a planning turn's end on record. Each
    /// `filed` entry is one `--filed` marker `<number>=<address>`, the item
    /// as the site named it: the caller has a site, and the store reads no
    /// address back on its own.
    PlanEnd {
        issue: u64,
        turn: String,
        outcome: String,
        rc: Option<String>,
        session: Option<String>,
        options: Vec<String>,
        filed: Vec<String>,
        out: Option<String>,
    },
    /// `plan-end <n> --posted`: the session's question is posted.
    PlanEndPosted {
        issue: u64,
    },
    /// `plan-end <n> --close`: the session is ended.
    PlanEndClosed {
        issue: u64,
    },
    /// `plan-wait <n>`: the polls a waiting turn has waited on a reading
    /// of the site, kept with the waiting turn. The bump answers the count
    /// after it; the answer to the session's question takes it back.
    PlanWait {
        issue: u64,
    },
    /// `approval-record`, as a start claims an approval: the whole input
    /// file, and what the given names: the label, the title's sum, the
    /// question's comment, and the pull request a refresh conflicts with.
    ApprovalClaim {
        issue: u64,
        at: String,
        by: String,
        how: String,
        body_sha: String,
        input_file: String,
        label: Option<String>,
        title_sha: Option<String>,
        comment_id: Option<String>,
        refresh_pr: Option<String>,
        refresh_head: Option<String>,
        /// The label event and the label's id a label start rests on. For a
        /// comment start they hold the comment's id and the label's id.
        event: Option<(String, String)>,
        /// The word the row's proof is written as: `event`, `host` or
        /// `comment`. The claim gives it from this poll's credits; left out,
        /// the store derives it from the how and the event pair.
        proof: Option<&'static str>,
        /// The newest time of a granting label's event the start used up.
        consumed_through: Option<String>,
        /// `body_sha` sums the text as the site holds it.
        raw_form: bool,
        /// The `at` of the root row a retry row rests on. The store copies
        /// the root's proof, event id and label id; the retry row is no
        /// base of its own.
        rests_issue_at: Option<String>,
    },
    /// `poll-record`: what the poll cost.
    PollRecord {
        started: String,
        cpu_ms: String,
        calls: String,
        adapter: String,
        /// The writes by kind, as `poll_cost::Writes` spells them.
        writes: String,
        starts: String,
    },
    /// `sweep-locks`: the unused cycle locks go, or, dry, the list.
    SweepLocks {
        dry_run: bool,
    },
    /// `publish --dispatch <file>`: the poll's report among the live views.
    PublishDispatch {
        dispatch: String,
    },
    /// `history-show`'s cycle rows: of one issue, or of all with `how`.
    HistoryCycles {
        issue: Option<u64>,
        how: Option<String>,
    },
    /// `project-pin <id>`: setup records the repository's own id (#3437).
    ProjectPin {
        id: String,
    },
    /// `project-pin --show`: the id on record, null for none.
    ProjectPinShow,
}

impl Verb {
    /// The verb's name, which its answer names too.
    pub fn name(&self) -> &'static str {
        match self {
            Verb::Init { .. } => "init",
            Verb::Check => "check",
            Verb::Copy { .. } => "copy",
            Verb::Load { .. } => "load",
            Verb::BackupShow => "backup",
            Verb::Upkeep { .. } => "upkeep",
            Verb::Publish { .. } => "publish",
            Verb::CycleStartByHand { .. } | Verb::CycleStart { .. } => "cycle-start",
            Verb::CycleEnd { .. } | Verb::CycleEndByReport(_) => "cycle-end",
            Verb::CycleImage { .. } => "cycle-image",
            Verb::CycleHeartbeat { .. } => "cycle-heartbeat",
            Verb::CycleShow { .. } | Verb::CyclesRunning => "cycle-show",
            Verb::LocksHeld => "locks-held",
            Verb::ParkShow { .. } => "park-show",
            Verb::ParkRetry { .. } => "park-retry",
            Verb::Park { .. } => "park",
            Verb::QuestionAsked { .. } => "question-asked",
            Verb::QuestionWithdrawn { .. } => "question-answered",
            Verb::QuestionShow { .. } => "question-show",
            Verb::QuestionList { .. } => "question-list",
            Verb::AnswerRecord { .. } => "answer-record",
            Verb::ApprovalRecord { .. } | Verb::ApprovalUndo { .. } => "approval-record",
            Verb::ApprovalCurrent { .. } => "approval-current",
            Verb::ApprovalView { .. } => "approval-view",
            Verb::SettingsView { .. } => "settings-view",
            Verb::ApprovalHosts => "approval-hosts",
            Verb::ApprovalConsumed => "approval-consumed",
            Verb::ApprovalUsed => "approval-used",
            Verb::Records { .. } => "records",
            Verb::PlanShow(_) => "plan-show",
            Verb::HistoryShow { .. } => "history-show",
            Verb::ProjectPin { .. } | Verb::ProjectPinShow => "project-pin",
            Verb::PollShow { .. } => "poll-show",
            Verb::PollIdle { .. } => "poll-idle",
            Verb::OrderShow => "order-show",
            Verb::OrderSet(_) => "order-set",
            Verb::OrderClear => "order-clear",
            Verb::PluginRunBegin { .. } => "plugin-run-begin",
            Verb::PluginRunEnd { .. } => "plugin-run-end",
            Verb::PluginRuns { .. } => "plugin-runs",
            Verb::ParksOwed { .. } => "park-show",
            Verb::QuestionKnown { .. } => "question-known",
            Verb::QuestionReasked { .. } => "question-asked",
            Verb::QuestionAnswered { .. } => "question-answered",
            Verb::AnswerDrop { .. } => "answer-drop",
            Verb::QuestionAdopt { .. } => "question-adopt",
            Verb::ParkTold { .. } => "park-told",
            Verb::PlanNote { .. } => "plan-note",
            Verb::JournalOpen => "journal-open",
            Verb::JournalSettle { .. }
            | Verb::JournalNeverSent { .. }
            | Verb::JournalForPerson { .. } => "journal-settle",
            Verb::CycleNote { .. } => "cycle-note",
            Verb::CycleStopAsked { .. } => "cycle-stop-asked",
            Verb::PlanBegin { .. } | Verb::PlanBeginUndo { .. } => "plan-begin",
            Verb::PlanAnswer { .. } | Verb::PlanAnswerUndo { .. } => "plan-answer",
            Verb::PlanEnd { .. } | Verb::PlanEndPosted { .. } | Verb::PlanEndClosed { .. } => {
                "plan-end"
            }
            Verb::PlanWait { .. } => "plan-wait",
            Verb::ApprovalClaim { .. } => "approval-record",
            Verb::PollRecord { .. } => "poll-record",
            Verb::SweepLocks { .. } => "sweep-locks",
            Verb::PublishDispatch { .. } => "publish",
            Verb::HistoryCycles { .. } => "history-show",
        }
    }

    /// The words of the call, the verb's name first, as the store parses them.
    pub fn args(&self) -> Vec<String> {
        let mut a = Words(vec![self.name().to_string()]);
        match self {
            Verb::Init {
                version,
                commit,
                instance,
                repo,
            } => {
                a.flag("--version", version);
                a.flag("--commit", commit);
                a.flag("--instance", instance);
                a.flag("--repo", repo);
            }
            Verb::Check
            | Verb::LocksHeld
            | Verb::ApprovalHosts
            | Verb::ApprovalConsumed
            | Verb::ApprovalUsed
            | Verb::OrderShow
            | Verb::OrderClear => {}
            Verb::Copy { to } => a.flag("--to", to),
            Verb::Load { from } => a.flag("--from", from),
            Verb::BackupShow => a.switch("--show", true),
            Verb::Upkeep { dry_run } => a.switch("--dry-run", *dry_run),
            Verb::Publish { health } => a.maybe("--health", health.as_ref()),
            Verb::CycleStartByHand { issue } => {
                a.issue(*issue);
                a.switch("--by-hand", true);
            }
            Verb::CycleEnd {
                issue,
                attempt,
                end,
            } => {
                a.issue(*issue);
                a.flag("--attempt", attempt);
                match end {
                    End::Stopped => a.switch("--stopped", true),
                    End::Status(s) => a.flag("--status", s),
                    End::Refused(rc) => {
                        a.switch("--refused", true);
                        a.flag("--rc", rc);
                    }
                    End::Lost => a.switch("--lost", true),
                }
            }
            Verb::CycleStart {
                issue,
                rukas,
                by_hand,
                approval_at,
            } => {
                a.issue(*issue);
                a.maybe("--rukas", rukas.as_ref());
                a.switch("--by-hand", *by_hand);
                a.maybe("--approval-at", approval_at.as_ref());
            }
            Verb::CycleEndByReport(b) => {
                let EndByReport {
                    issue,
                    attempt,
                    status,
                    step,
                    rc,
                    oom,
                    forks,
                    runner_exit,
                    host_saw,
                    stalled,
                    timed,
                    branch,
                    pr,
                    result,
                    progress,
                    cap,
                    park_reason,
                    failure_kind,
                    failure_cause,
                    provider,
                    parked,
                    never_ran,
                    signalled,
                } = &**b;
                a.issue(*issue);
                a.flag("--attempt", attempt);
                a.flag("--status", status);
                a.flag("--step", step);
                a.flag("--rc", rc);
                a.flag("--oom", oom);
                a.flag("--forks", forks);
                a.maybe("--runner-exit", runner_exit.as_ref());
                if *host_saw {
                    a.flag("--host-saw", "killed");
                }
                a.maybe("--stalled", stalled.as_ref());
                a.switch("--timed", *timed);
                a.maybe("--branch", branch.as_ref());
                a.maybe("--pr", pr.as_ref());
                a.maybe("--result", result.as_ref());
                a.maybe("--progress", progress.as_ref());
                a.maybe("--cap", cap.as_ref());
                a.maybe("--park-reason", park_reason.as_ref());
                a.maybe("--failure-kind", failure_kind.as_ref());
                a.maybe("--failure-cause", failure_cause.as_ref());
                a.switch("--provider", *provider);
                a.switch("--parked", *parked);
                a.switch("--never-ran", *never_ran);
                a.switch("--signalled", *signalled);
            }
            Verb::CycleImage {
                issue,
                attempt,
                image,
                rukas,
                settings,
            } => {
                a.issue(*issue);
                a.flag("--attempt", attempt);
                a.flag("--image", image);
                a.maybe("--rukas", rukas.as_ref());
                a.maybe("--settings", settings.as_ref());
            }
            Verb::CycleHeartbeat {
                issue,
                attempt,
                running,
                status,
                step,
                text,
                progress,
            } => {
                a.issue(*issue);
                a.maybe("--attempt", attempt.as_ref());
                a.switch(if *running { "--running" } else { "--ended" }, true);
                a.flag("--status", status);
                a.maybe("--step", step.as_ref());
                a.flag("--text", text);
                for (flag, value) in progress {
                    a.flag(flag, value);
                }
            }
            Verb::CycleShow { issue }
            | Verb::ParkShow { issue }
            | Verb::ParkRetry { issue }
            | Verb::QuestionShow { issue }
            | Verb::ApprovalCurrent { issue } => a.issue(*issue),
            Verb::Park {
                issue,
                attempt,
                reason,
                step,
                pr,
            } => {
                a.issue(*issue);
                a.flag("--attempt", attempt);
                a.flag("--reason", reason);
                a.maybe("--step", step.as_ref());
                a.maybe("--pr", pr.as_ref());
            }
            Verb::QuestionAsked {
                issue,
                id,
                kind,
                body_sha,
                offers,
            } => {
                a.issue(*issue);
                a.flag("--id", id);
                a.flag("--kind", kind);
                a.flag("--body-sha", body_sha);
                a.flag("--offers", offers);
            }
            Verb::ApprovalView { issue, attempt } => {
                a.issue(*issue);
                a.maybe("--attempt", attempt.as_ref());
            }
            Verb::SettingsView { issue, attempt } => {
                a.issue(*issue);
                a.flag("--attempt", attempt);
            }
            Verb::Records { issue } => a.flag("--issue", issue),
            Verb::CyclesRunning => a.switch("--running", true),
            Verb::QuestionWithdrawn { issue, id } => {
                a.issue(*issue);
                a.flag("--id", id);
                a.switch("--withdraw", true);
            }
            Verb::QuestionList { after } => a.maybe("--after", after.as_ref()),
            Verb::AnswerRecord {
                issue,
                by,
                choice,
                option,
                text_file,
            } => {
                a.issue(*issue);
                a.flag("--by", by);
                a.flag("--choice", choice.word());
                a.maybe("--option", option.as_ref());
                a.maybe("--text-file", text_file.as_ref());
            }
            Verb::ApprovalRecord {
                issue,
                at,
                by,
                how,
                body_sha,
                title_sha,
                raw_form,
            } => {
                a.issue(*issue);
                a.flag("--at", at);
                a.flag("--by", by);
                a.flag("--how", how);
                a.flag("--body-sha", body_sha);
                a.maybe("--title-sha", title_sha.as_ref());
                a.form(*raw_form);
            }
            Verb::ApprovalUndo {
                issue,
                at,
                keep_mark,
            } => {
                a.issue(*issue);
                a.switch("--undo", true);
                a.flag("--at", at);
                a.switch("--keep-mark", *keep_mark);
            }
            Verb::PlanShow(Plans::Open) => a.switch("--open", true),
            Verb::PlanShow(Plans::Issue(n)) => a.issue(*n),
            Verb::HistoryShow { issue } => {
                if let Some(n) = issue {
                    a.issue(*n);
                }
            }
            Verb::PollShow { api_now } => {
                if let Some(now) = api_now {
                    a.switch("--api", true);
                    a.flag("--now", now);
                }
            }
            Verb::PollIdle { since, budget } => {
                a.flag("--since", since);
                a.flag("--budget", budget);
            }
            Verb::OrderSet(o) => {
                let issues: Vec<String> = o.issues.iter().map(u64::to_string).collect();
                a.flag("--issues", issues.join(","));
                a.switch("--only", o.only);
                a.maybe("--until", o.until.as_ref());
                a.maybe("--reason", o.reason.as_ref());
            }
            Verb::PluginRunBegin {
                plugin,
                commit,
                kind,
                how,
                by,
                head,
            } => {
                a.flag("--plugin", plugin);
                a.flag("--commit", commit);
                a.flag("--kind", kind.word());
                a.flag("--how", how.word());
                a.flag("--by", by);
                a.flag("--head", head);
            }
            Verb::PluginRunEnd {
                run,
                result,
                size,
                tokens,
            } => {
                a.flag("--run", run);
                a.flag("--result", result);
                a.maybe("--size", size.as_ref());
                a.maybe("--tokens", tokens.as_ref());
            }
            Verb::PluginRuns { plugin, no_calls } => {
                a.flag("--plugin", plugin);
                a.switch("--no-calls", *no_calls);
            }
            Verb::ParksOwed { refine } => {
                a.switch(if *refine { "--refine" } else { "--automatic" }, true)
            }
            Verb::QuestionKnown { issue, id } => {
                a.issue(*issue);
                a.flag("--id", id);
            }
            Verb::QuestionReasked {
                issue,
                id,
                kind,
                offers,
            } => {
                a.issue(*issue);
                a.flag("--id", id);
                a.flag("--kind", kind);
                a.maybe("--offers", offers.as_ref());
            }
            Verb::QuestionAnswered { issue, id, by } => {
                a.issue(*issue);
                a.flag("--id", id);
                a.flag("--by", by);
            }
            Verb::AnswerDrop { issue, id } => {
                a.issue(*issue);
                a.flag("--id", id);
            }
            Verb::QuestionAdopt {
                issue,
                id,
                posted_sha,
                body_sha,
            } => {
                a.issue(*issue);
                a.flag("--id", id);
                a.flag("--posted-sha", posted_sha);
                a.maybe("--body-sha", body_sha.as_ref());
            }
            Verb::ParkTold { issue } => a.issue(*issue),
            Verb::PlanNote { issue, kind, id } => {
                a.issue(*issue);
                a.flag("--kind", kind);
                a.flag("--id", id);
            }
            Verb::JournalOpen => {}
            Verb::JournalSettle {
                action,
                result,
                evidence,
                abandoned,
            } => {
                a.flag("--action", action);
                if *abandoned {
                    a.switch("--abandoned", true);
                } else {
                    a.flag("--result", result.as_deref().unwrap_or("ok"));
                    a.maybe("--evidence", evidence.as_ref());
                }
            }
            Verb::JournalNeverSent { action } => {
                a.flag("--action", action);
                a.switch("--never-sent", true);
            }
            Verb::JournalForPerson { action } => {
                a.flag("--action", action);
                a.switch("--for-person", true);
            }
            Verb::CycleNote { issue, said_for } => {
                a.issue(*issue);
                a.flag("--kind", "quiet");
                a.flag("--said-for", said_for);
            }
            Verb::CycleStopAsked { issue, said_only } => {
                a.issue(*issue);
                a.switch("--said-only", *said_only);
            }
            Verb::PlanBegin {
                issue,
                by,
                label,
                brief_file,
                auto,
                event_id,
                epic,
            } => {
                a.issue(*issue);
                a.flag("--by", by);
                a.flag("--label", label);
                a.flag("--brief-file", brief_file);
                a.switch("--auto", *auto);
                a.maybe("--event-id", event_id.as_ref());
                a.maybe("--epic", epic.as_ref());
            }
            Verb::PlanBeginUndo { issue } => {
                a.issue(*issue);
                a.switch("--undo", true);
            }
            Verb::PlanAnswer {
                issue,
                turn,
                by,
                text_file,
                millwright,
                at,
            } => {
                a.issue(*issue);
                a.flag("--turn", turn);
                a.flag("--by", by);
                a.flag("--text-file", text_file);
                a.switch("--millwright", *millwright);
                a.maybe("--at", at.as_ref());
            }
            Verb::PlanAnswerUndo { issue, turn } => {
                a.issue(*issue);
                a.flag("--turn", turn);
                a.switch("--undo", true);
            }
            Verb::PlanEnd {
                issue,
                turn,
                outcome,
                rc,
                session,
                options,
                filed,
                out,
            } => {
                a.issue(*issue);
                a.flag("--turn", turn);
                a.flag("--outcome", outcome);
                a.maybe("--rc", rc.as_ref());
                a.maybe("--session", session.as_ref());
                for o in options {
                    a.flag("--option", o);
                }
                for f in filed {
                    a.flag("--filed", f);
                }
                a.maybe("--out", out.as_ref());
            }
            Verb::PlanEndPosted { issue } => {
                a.issue(*issue);
                a.switch("--posted", true);
            }
            Verb::PlanEndClosed { issue } => {
                a.issue(*issue);
                a.switch("--close", true);
            }
            Verb::PlanWait { issue } => {
                a.issue(*issue);
            }
            Verb::ApprovalClaim {
                issue,
                at,
                by,
                how,
                body_sha,
                input_file,
                label,
                title_sha,
                comment_id,
                refresh_pr,
                refresh_head,
                event,
                proof,
                consumed_through,
                raw_form,
                rests_issue_at,
            } => {
                a.issue(*issue);
                a.flag("--at", at);
                a.flag("--by", by);
                a.flag("--how", how);
                a.flag("--body-sha", body_sha);
                a.flag("--input-file", input_file);
                a.maybe("--label", label.as_ref());
                a.maybe("--title-sha", title_sha.as_ref());
                a.maybe("--comment-id", comment_id.as_ref());
                a.maybe("--refresh-pr", refresh_pr.as_ref());
                a.maybe("--refresh-head", refresh_head.as_ref());
                if let Some((e, l)) = event {
                    a.flag("--event-id", e);
                    a.flag("--label-id", l);
                }
                if let Some(p) = proof {
                    a.flag("--proof", p);
                }
                a.maybe("--consumed-through", consumed_through.as_ref());
                a.form(*raw_form);
                a.maybe("--rests-issue-at", rests_issue_at.as_ref());
            }
            Verb::PollRecord {
                started,
                cpu_ms,
                calls,
                adapter,
                writes,
                starts,
            } => {
                a.flag("--started", started);
                a.flag("--cpu-ms", cpu_ms);
                a.flag("--calls", calls);
                a.flag("--adapter", adapter);
                a.flag("--writes", writes);
                a.flag("--starts", starts);
            }
            Verb::SweepLocks { dry_run } => a.switch("--dry-run", *dry_run),
            Verb::PublishDispatch { dispatch } => a.flag("--dispatch", dispatch),
            Verb::HistoryCycles { issue, how } => {
                if let Some(n) = issue {
                    a.issue(*n);
                }
                a.flag("--kind", "cycle");
                a.maybe("--how", how.as_ref());
            }
            Verb::ProjectPin { id } => a.word(id),
            Verb::ProjectPinShow => a.switch("--show", true),
        }
        a.0
    }
}

struct Words(Vec<String>);

impl Words {
    fn issue(&mut self, n: u64) {
        self.0.push(n.to_string());
    }

    /// A positional word, where the store's grammar reads it as it stands.
    fn word(&mut self, s: &str) {
        self.0.push(s.to_string());
    }

    fn switch(&mut self, flag: &str, on: bool) {
        if on {
            self.0.push(flag.to_string());
        }
    }

    fn flag(&mut self, flag: &str, value: impl ToString) {
        self.0.push(flag.to_string());
        self.0.push(value.to_string());
    }

    fn maybe(&mut self, flag: &str, value: Option<&impl ToString>) {
        if let Some(v) = value {
            self.flag(flag, v.to_string());
        }
    }

    /// An approval's sum of the text as the site holds it says so.
    fn form(&mut self, raw: bool) {
        if raw {
            self.flag("--body-form", "raw");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_the_name_then_the_issue_then_the_flags_in_order() {
        let end = Verb::CycleEnd {
            issue: 5,
            attempt: "3".into(),
            end: End::Refused(65),
        };
        assert_eq!(
            end.args(),
            [
                "cycle-end",
                "5",
                "--attempt",
                "3",
                "--refused",
                "--rc",
                "65"
            ]
        );
        let set = Verb::OrderSet(Order {
            issues: vec![3, 1],
            only: true,
            until: Some(9),
            reason: None,
        });
        assert_eq!(
            set.args(),
            ["order-set", "--issues", "3,1", "--only", "--until", "9"]
        );
        assert_eq!(Verb::HistoryShow { issue: None }.args(), ["history-show"]);
    }

    #[test]
    fn a_heartbeat_names_running_or_ended_and_its_numbers_in_order() {
        let beat = Verb::CycleHeartbeat {
            issue: 7,
            attempt: Some("2".into()),
            running: true,
            status: "running".into(),
            step: Some("explore".into()),
            text: String::new(),
            progress: vec![("--step-number".to_string(), "2".to_string())],
        };
        assert_eq!(
            beat.args(),
            [
                "cycle-heartbeat",
                "7",
                "--attempt",
                "2",
                "--running",
                "--status",
                "running",
                "--step",
                "explore",
                "--text",
                "",
                "--step-number",
                "2"
            ]
        );
        assert_eq!(
            Verb::Records { issue: 7 }.args(),
            ["records", "--issue", "7"]
        );
    }

    #[test]
    fn the_polls_calls_name_their_words_in_the_stores_order() {
        assert_eq!(
            Verb::CycleEnd {
                issue: 9,
                attempt: "1".into(),
                end: End::Lost,
            }
            .args(),
            ["cycle-end", "9", "--attempt", "1", "--lost"]
        );
        assert_eq!(
            Verb::JournalSettle {
                action: "1".into(),
                result: Some("ok".into()),
                evidence: Some("{}".into()),
                abandoned: false,
            }
            .args(),
            [
                "journal-settle",
                "--action",
                "1",
                "--result",
                "ok",
                "--evidence",
                "{}"
            ]
        );
        assert_eq!(
            Verb::JournalSettle {
                action: "1".into(),
                result: None,
                evidence: None,
                abandoned: true,
            }
            .args(),
            ["journal-settle", "--action", "1", "--abandoned"]
        );
        assert_eq!(
            Verb::PlanEnd {
                issue: 7,
                turn: "2".into(),
                outcome: "failed".into(),
                rc: Some("1".into()),
                session: None,
                options: vec!["a b".into()],
                filed: vec!["1=https://x/1".into()],
                out: Some("/tmp/7.out".into()),
            }
            .args(),
            [
                "plan-end",
                "7",
                "--turn",
                "2",
                "--outcome",
                "failed",
                "--rc",
                "1",
                "--option",
                "a b",
                "--filed",
                "1=https://x/1",
                "--out",
                "/tmp/7.out"
            ]
        );
        assert_eq!(
            Verb::PlanEndPosted { issue: 7 }.args(),
            ["plan-end", "7", "--posted"]
        );
        assert_eq!(
            Verb::ParksOwed { refine: true }.args(),
            ["park-show", "--refine"]
        );
        assert_eq!(
            Verb::HistoryCycles {
                issue: None,
                how: Some("refresh".into()),
            }
            .args(),
            ["history-show", "--kind", "cycle", "--how", "refresh"]
        );
    }

    #[test]
    fn the_pin_calls_name_the_verb_then_the_id_or_the_switch() {
        assert_eq!(
            Verb::ProjectPin {
                id: "123456".into()
            }
            .args(),
            ["project-pin", "123456"]
        );
        assert_eq!(Verb::ProjectPinShow.args(), ["project-pin", "--show"]);
        assert_eq!(Verb::ProjectPin { id: "1".into() }.name(), "project-pin");
        assert_eq!(Verb::ProjectPinShow.name(), "project-pin");
    }
}
