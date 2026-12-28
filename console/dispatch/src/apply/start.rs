//! The starts of a decision, as start_cycles in the bash dispatcher did them:
//! for each, the refresh's mark, the approval on record with its inputs, the
//! attempt before, the park's question off the record, the mark (A1: the
//! issue is marked running before its unit starts), the park's retry spent,
//! the comment, the unit and the wait for its start. A start that gives up
//! puts back what it changed. The poll ends with the starts: 1 when one gave
//! up, 78 when the store could not be used before any issue was marked.
//!
//! What the poll does before its starts (systemd's answer, the code index,
//! the checkout) is the poll's, part 4 of #254.

use super::{text, word, Writer, Wrote};
use crate::decide::{in_window, iso, window_order};
use crate::questions::on_list;
use crate::read::comments::UNNAMED;
use crate::read::host::held;
use crate::read::run::{run_grace_env, run_quiet};
use crate::read::who::{unnamed_edit, Who};
use crate::settings::account;
use crate::snapshot::Doubt;
use serde_json::{json, Map, Value};
use std::io::Write as _;
use std::num::NonZeroU64;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tehas_core::accounts::{kind_of, Kind};
use tehas_core::approval::LastEdit;
use tehas_core::credit::{Credit, GrantLabel};
use tehas_core::cycle_notes::Note;
use tehas_core::home::Home;
use tehas_core::issue_pull::is_change_of;
use tehas_core::time::from_iso;
use tehas_core::units;
use tehas_core::verb::Verb;
use tehas_ports::{
    At, Author, ChangeFilter, ChangeNo, ChangeStates, Login, Outcome, TicketKey, Write, ALL_MAX,
};

/// The name the status reads to know the poll ran it, and the value that means
/// so. It is one of the names the load of the settings keeps.
const FROM_POLL: (&str, &str) = ("TEHAS_FROM_POLL", "1");

/// What a start reads off the host and the settings.
pub struct Host {
    /// hostname, for the comments.
    pub name: String,
    /// TEHAS_ALLOWED_LABELERS.
    pub allowed: Vec<String>,
    /// TEHAS_MILLWRIGHT_LOGIN, as `settings::account` has it.
    pub millwright: String,
    /// The granting labels this poll found not to be the ones pinned
    /// (`crate::pins`): no application of them counts.
    pub refused_labels: Vec<String>,
    /// The bot's login, whose pull requests a retry's comments are read on.
    pub bot: String,
    /// TEHAS_ASSIGNEE: the person a claimed issue is assigned to, or empty.
    pub owner: String,
    pub systemctl: String,
    /// TEHAS_CYCLE_START_CMD and TEHAS_CYCLE_STOP_CMD, which a test sets.
    pub start_cmd: Option<String>,
    pub stop_cmd: Option<String>,
    /// TEHAS_CYCLE_START_WAIT.
    pub start_wait: Duration,
    /// TEHAS_STATUS_CMD, run once the starts are done, or `tehasbot status`.
    pub status_cmd: String,
    pub status_args: Vec<String>,
    /// TEHAS_HEALTH_CMD, run after the poll wrote the demand.
    pub health_cmd: String,
    pub health_args: Vec<String>,
    /// Run by the end of every poll past the bot's login: the console's
    /// `tidy run`, or TEHAS_TIDY_CMD with no arguments.
    pub tidy_cmd: String,
    pub tidy_args: Vec<String>,
    /// $TEHAS_HOME/libexec/analytics when TEHAS_ANALYTICS is on.
    pub analytics: Option<String>,
    pub analytics_wait: Duration,
    /// TEHAS_WORK_DIR, whose siblings are the issues' workspaces.
    pub work_dir: String,
    /// The tehas user's home, where ensemble-runs is.
    pub user_home: String,
    /// TEHAS_CYCLE_DONE_WAIT: how long the stop of a finished cycle waits.
    pub done_wait: Duration,
    /// PI_ENSEMBLE_IMAGE, whose pi-rukas a planning turn's end names.
    pub image: String,
    /// The memory ceiling of one container in MiB, tehas.slice's MemoryMax
    /// over TEHAS_SLICE_CONTAINERS: the probe's own container is held to it,
    /// as a cycle's is. 0 when the slice cannot be used.
    pub container_mb: u64,
    /// TEHAS_WORK_REPO, the product's checkout, and its default branch.
    pub checkout: String,
    pub branch: String,
    pub git: String,
    /// tehas index: bin/tehas and its word, or TEHAS_INDEX_CMD alone, and
    /// TEHAS_INDEX_START_CMD, a test's.
    pub index_cmd: String,
    pub index_args: Vec<String>,
    pub index_start_cmd: Option<String>,
    /// TEHAS_FETCH_WAIT: the bound of the checkout's fetch.
    pub fetch_wait: Duration,
    /// TEHAS_PLAN_CMD, or `bin/tehas plan`: what a turn's unit runs.
    pub plan_cmd: Vec<String>,
    /// TEHAS_PLAN_START_CMD, which a test sets in place of systemd-run.
    pub plan_start_cmd: Option<String>,
    /// libexec/tehas-cycle, when the turn runs the install's `tehas plan`:
    /// the turn then runs from its own copy of the code (`tehas-cycle pin`).
    pub pin_cmd: Option<String>,
    /// TEHAS_PLAN_TIMEOUT, in seconds: the turn's own limit.
    pub plan_timeout: u64,
    /// TEHAS_PLAN_MAX_TURNS.
    pub plan_max_turns: u64,
    pub systemd_run: String,
    /// How often the wait for a stopped cycle looks at its lock. Production:
    /// 500 ms, as the bash stop polls.
    pub lock_poll: Duration,
    /// How often the wait for a launched turn's unit looks for its lock or
    /// its rc. Production: 500 ms, as the bash plan polls.
    pub launch_poll: Duration,
    /// TEHAS_READ_ONLY is 1: a start that worked leaves its record in
    /// state/read-only, the queue state the labels it did not write would
    /// have held (#608).
    pub read_only: bool,
}

/// The two time limits of a run of a host command, as `timeout -k` gives
/// them: how long it has to end, and how long it then has after TERM before
/// it is killed. The poll holds `state/dispatch.lock` while it runs a host
/// command, and the commands bound themselves only one call at a time -
/// `tehasbot health` each call of the store by `tehas_store_bound` - so the
/// poll bounds the whole run. The bound is the status's, and not a short one: a
/// health file the poll cut off at two seconds is a worse report than one
/// written late, which is what the bash did with a bound of nothing at all.
struct Term {
    bound: Duration,
    grace: Duration,
}

/// Why a start on an approval comment did not run when its used mark could
/// not be posted.
const USED_MARK_FAILED: &str = "the mark that its approval comment is used could not be posted";

impl Term {
    /// A host command of the poll: the same bound the status is run under.
    const HOST: Term = Term {
        bound: Duration::from_secs(120),
        grace: Duration::from_secs(5),
    };
}

/// How a host command that did not end 0 ended, for a WARN line: None for 0.
/// No exit status is a run that outlived its bound, or one that never began.
pub fn ended_badly(rc: Option<i32>) -> Option<String> {
    match rc {
        Some(0) => None,
        Some(n) => Some(format!("exited {n}")),
        None => Some("was killed at its bound or did not start".into()),
    }
}

/// A host command and its arguments as one name for a log line.
pub fn named(cmd: &str, args: &[String]) -> String {
    std::iter::once(cmd)
        .chain(args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// How one start ended.
enum Then {
    Started,
    /// Not started and nothing to put back: the next issue.
    Skipped,
    /// Gave up: the poll ends with 1.
    Failed,
    /// The store cannot be used: no issue after this one starts.
    Unusable,
}

/// What `approval` takes: the row's time, what the person last acted on the
/// ticket, and the comment id when the start rests on an approval comment.
type ApprovalTaken = (
    i64,
    Option<tehas_ports::events::TicketActed>,
    Option<String>,
);

/// The proof a person's label start is recorded with: the label event, its
/// label and the label's id, and how far the start uses up the issue's
/// applications.
#[derive(Debug, PartialEq, Eq)]
struct Claim {
    label: GrantLabel,
    event_id: String,
    label_id: String,
    through: Option<i64>,
    /// The word of the proof when the credit rests on something but a
    /// label event: the comment approval's word. None lets the store
    /// derive the proof, as a label start always does.
    proof: Option<&'static str>,
}

/// What a start's action names of its credit: the query, its issue and the
/// event the decision read.
type Named<'a> = (Option<&'a str>, Option<u64>, Option<&'a str>);

/// An id as a store argument: a number or a string, as jq -r prints it.
fn id(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// `issue_alone`: the tick on `Retry with the issue text only`, whose start
/// names no comment of the issue or of the pull request. Its absence is the
/// comments retry, which is what a record written before the box existed
/// holds. A value that is not a bool is no answer: the reader says so rather
/// than taking it for the comments retry that reads the issue's comments.
fn issue_alone(a: &Value, log: &mut Vec<String>, n: u64) -> bool {
    match a.get("issue_alone") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Bool(true)) => true,
        Some(v) => {
            log.push(format!(
                "WARN: #{}: its start names issue_alone {v}, which is neither true nor false: the record is written as a comments retry's, and its comments are read",
                n
            ));
            false
        }
    }
}

/// The comment window of the bash dispatcher: of the comments as the REST API
/// lists them, those an allowed account wrote at or after `since` and at or
/// before `at`, and that nobody edited after `at`, in the order written.
/// None when the answer is not a list of comments.
pub(crate) fn window(
    list: &Value,
    since: &str,
    at: &str,
    who: &dyn Fn(&str) -> bool,
) -> Option<Vec<Value>> {
    let all = list.as_array()?;
    let s = |c: &Value, k: &str| c.get(k).and_then(Value::as_str).map(str::to_string);
    let mut out: Vec<Value> = all
        .iter()
        .filter(|c| {
            let (Some(created), Some(updated)) = (s(c, "created_at"), s(c, "updated_at")) else {
                return false;
            };
            let login = c
                .pointer("/user/login")
                .and_then(Value::as_str)
                .unwrap_or("");
            c.get("id").is_some_and(Value::is_number)
                && c.get("body").is_some_and(Value::is_string)
                && in_window(login, &created, &updated, since, at, who)
        })
        .cloned()
        .collect();
    out.sort_by(|a, b| {
        let k = |c: &Value| {
            (
                s(c, "created_at").unwrap_or_default(),
                c.get("id").and_then(Value::as_f64).unwrap_or(0.0),
            )
        };
        let (x, y) = (k(a), k(b));
        window_order((&x.0, x.1), (&y.0, y.1))
    });
    Some(out)
}

/// A comment in the shape `window` reads.
#[derive(serde::Serialize)]
struct Said {
    id: Option<u64>,
    user: Option<User>,
    body: String,
    created_at: String,
    updated_at: String,
    html_url: String,
}

/// Its writer, by the name that counts.
#[derive(serde::Serialize)]
struct User {
    login: String,
}

/// Who the comments of a retry count for, and the line of each that does not
/// count for the login it names.
struct Accounts {
    who: Who,
    allowed: Vec<String>,
    /// The factory's own login, whose comments never count.
    bot: String,
    lines: Vec<String>,
}

impl Accounts {
    fn new(home: &Path, host: &Host) -> Accounts {
        Accounts {
            who: Who::new(home, &host.allowed, "", &host.bot),
            allowed: host.allowed.clone(),
            bot: host.bot.clone(),
            lines: Vec::new(),
        }
    }

    /// `a` as `window` reads a user, by the name it counts by.
    fn user(&mut self, a: Option<&tehas_ports::Account>) -> Option<User> {
        let a = a?;
        let login = a.login.as_str();
        let own = tehas_core::accounts::factorys(login, &self.bot);
        if let Some(doubt) = self.who.doubt(a).filter(|_| !own) {
            let app = kind_of(a) == Kind::Bot;
            self.left_out(login, doubt, app);
        }
        Some(User {
            login: self.who.name(a),
        })
    }

    /// The log's line of the words of `login` that `doubt` leaves out, once.
    fn left_out(&mut self, login: &str, doubt: Doubt, app: bool) {
        let (why, clear) = doubt.says(login, app);
        let line = format!(
            "a comment of {login} is left out of the retry, since it does not count: {why}; {clear}"
        );
        if !self.lines.contains(&line) {
            self.lines.push(line);
        }
    }

    /// A comment in the shape `window` reads. One that an account of no list
    /// edited is not its writer's word any more: it comes as that account's.
    fn comment(&mut self, c: &tehas_ports::Comment) -> Said {
        let mut writer = self.user(c.author.as_ref());
        if unnamed_edit(c.editor.as_ref(), c.edited, c.created) {
            let by = writer
                .map(|w| w.login)
                .filter(|l| on_list(&self.allowed, l));
            if let Some(login) = by {
                self.left_out(&login, Doubt::NoEditor, false);
            }
            writer = Some(User {
                login: UNNAMED.into(),
            });
        }
        let editor = self.user(c.editor.as_ref());
        let foreign = editor.filter(|e| !on_list(&self.allowed, &e.login));
        Said {
            id: c.id.as_str().parse().ok(),
            user: foreign.or(writer),
            body: c.raw.clone().unwrap_or_else(|| c.body.clone()),
            created_at: stamp(c.created),
            updated_at: stamp(c.edited.unwrap_or(c.created)),
            html_url: c.link.as_str().to_string(),
        }
    }
}

/// The most text of comments a record holds, in bytes of their text: the
/// store takes an input of 1 MiB, and the blob a cycle is given holds 64 KB.
const RECORD_TEXT: usize = 512 * 1024;

/// One comment of a comments retry as the record keeps it, in the item shape
/// of the comments blob (trail-openers/pi-rukas#2020): `source`, `id`, `by`,
/// `at`, `url` and `text`, plus `pr`, `path` and `line` where they apply.
/// The text is cut at 4000 characters, without carriage returns.
pub(crate) fn item(c: &Value, source: &str, pr: Option<u64>) -> Value {
    let text: String = c
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .replace('\r', "")
        .chars()
        .take(4000)
        .collect();
    let mut m = Map::new();
    m.insert("source".into(), json!(source));
    m.insert("id".into(), c.get("id").cloned().unwrap_or(Value::Null));
    if let Some(pr) = pr {
        m.insert("pr".into(), json!(pr));
    }
    if source == "review-comment" {
        if let Some(path) = c.get("path").filter(|p| p.is_string()) {
            m.insert("path".into(), path.clone());
        }
        if let Some(line) = c
            .get("line")
            .filter(|l| l.is_u64())
            .or_else(|| c.get("original_line").filter(|l| l.is_u64()))
        {
            m.insert("line".into(), line.clone());
        }
    }
    m.insert(
        "by".into(),
        c.pointer("/user/login").cloned().unwrap_or(Value::Null),
    );
    m.insert(
        "at".into(),
        c.get("created_at").cloned().unwrap_or(Value::Null),
    );
    m.insert(
        "url".into(),
        c.get("html_url").cloned().unwrap_or(json!("")),
    );
    m.insert("text".into(), json!(text));
    Value::Object(m)
}

/// A review in the shape `window` reads: GitHub stamps it once, when it was
/// submitted, and keeps no time of an edit. A review with no body says
/// nothing to give, and one still pending was never submitted.
fn review_as_comment(r: &Value) -> Option<Value> {
    let at = r.get("submitted_at").and_then(Value::as_str)?;
    let body = r.get("body").and_then(Value::as_str)?;
    if body.trim().is_empty() {
        return None;
    }
    let mut c = r.clone();
    c["created_at"] = json!(at);
    c["updated_at"] = json!(at);
    Some(c)
}

/// A port time as the site's own stamp, the shape `date -u` gives; empty
/// for seconds out of its range, which the window then leaves out.
fn stamp(at: At) -> String {
    iso(at.secs().max(0) as u64)
}

/// A comment of the ports in the shape `window` reads: its number where
/// the site's is one, its author's login, its text as it was read, its
/// times as the site's words, and its link.
/// The number of a change, when it is one.
fn change_no(n: u64) -> Option<ChangeNo> {
    NonZeroU64::new(n).map(ChangeNo::from)
}

/// The newest items whose text fits `RECORD_TEXT`, oldest first, and how many
/// older ones were left out.
fn bounded(items: Vec<Value>) -> (Vec<Value>, usize) {
    let mut used = 0;
    let mut keep = 0;
    for i in items.iter().rev() {
        let len = i.get("text").and_then(Value::as_str).map_or(0, str::len);
        if used + len > RECORD_TEXT {
            break;
        }
        used += len;
        keep += 1;
    }
    let dropped = items.len() - keep;
    (items.into_iter().skip(dropped).collect(), dropped)
}

/// What the comment of a start adds where nobody asked for it: the one retry
/// after a provider outage.
const OUTAGE_AGAIN: &str = " Tehas starts this issue again on its own: its last cycle was parked by a provider outage, and the model endpoint answers again. It does this once. If the new cycle is parked the same way, it waits for a person.";

impl Writer {
    /// start_cycles: a run of start actions. The poll's exit status when it
    /// ends there, None when every start was done or skipped.
    pub(super) fn starts(
        &mut self,
        starts: &[Value],
        log: &mut Vec<String>,
        printed: &mut Vec<String>,
    ) -> Option<i32> {
        // Cycles start from the checkout's tip: refreshed here when the
        // index's gate did not, as when a cycle runs.
        if !self.fetched {
            let mut lines = Vec::new();
            self.refresh_checkout(&mut lines);
            log.extend(lines);
        }
        let mut failed = false;
        let mut marked = false;
        for a in starts {
            match self.start(a, &mut marked, log) {
                Then::Started => self.read_only_record(a, log),
                Then::Skipped => {}
                Then::Failed => failed = true,
                Then::Unusable => {
                    if !marked {
                        return Some(78);
                    }
                    failed = true;
                    break;
                }
            }
        }
        self.status(printed, log);
        failed.then_some(1)
    }

    /// A read-only host keeps the start that worked on record, so the next
    /// poll does not start the issue again: its `tehas:ready` is still on it.
    fn read_only_record(&self, a: &Value, log: &mut Vec<String>) {
        if !self.host.read_only {
            return;
        }
        let n = a.get("start").and_then(Value::as_u64).unwrap_or(0);
        let how = if a.get("refresh_pr").is_some() {
            tehas_core::read_only::HOW_REFRESH
        } else {
            tehas_core::read_only::HOW_CYCLE
        };
        if tehas_core::read_only::record(&self.home, n, how, &crate::clock::iso_now()).is_err() {
            log.push(format!(
                "WARN: read-only: the record of the start of #{n} could not be written"
            ));
        }
    }

    /// The status command, once the poll's work is done; what it printed.
    /// The token, when the poll holds one, goes to it in its environment
    /// alone: never an argument, never written, and the poll's log holds only
    /// what the command itself prints. It also gets `TEHAS_FROM_POLL=1`, the
    /// one name of its own: the status reads it and leaves
    /// `health.json` to the poll, which runs health a moment after this ends.
    /// The token cannot carry that word: a host with a machine-user token, or
    /// a poll whose token read failed, holds none, and the status would then
    /// run health and so would the poll.
    ///
    /// A run that did not end 0 leaves the status files as the last good one
    /// wrote them, so `log` gets a WARN naming the command and how it ended.
    pub fn status(&mut self, printed: &mut Vec<String>, log: &mut Vec<String>) {
        let cmd = self.host.status_cmd.clone();
        let args = self.host.status_args.clone();
        let rc = self.status_of_grace(&cmd, &args, printed, log, &Term::HOST, &[FROM_POLL]);
        if let Some(how) = ended_badly(rc) {
            log.push(format!(
                "WARN: the status command {} {how}: the status files may be stale",
                named(&cmd, &args)
            ));
        }
    }

    /// The health command, run by the poll after it wrote the demand, under
    /// the same bound as the status's: the poll holds its lock while health
    /// reads the store. What it printed goes in `printed` and the poll's log,
    /// so a run that could not be given a file to write says so there too. It
    /// is not the status, so it gets no `TEHAS_FROM_POLL`: the name is the
    /// status's alone. Its exit status, None when it did not end in its bound.
    pub fn health(&mut self, printed: &mut Vec<String>, log: &mut Vec<String>) -> Option<i32> {
        let cmd = self.host.health_cmd.clone();
        let args = self.host.health_args.clone();
        self.status_of_grace(&cmd, &args, printed, log, &Term::HOST, &[])
    }

    /// The host's command `cmd` run under a bound, with the grace between
    /// TERM and KILL its caller gives, and its output in a file the poll's log
    /// then prints - as status's, tidy's and health's. What the command prints
    /// is its stdout, which the poll's log prints as the bash's did, so a host
    /// command the poll runs must print no secret of its own.
    ///
    /// Its exit status, None when it did not end in its bound.
    pub fn status_of(
        &mut self,
        cmd: &str,
        args: &[String],
        printed: &mut Vec<String>,
    ) -> Option<i32> {
        self.status_of_grace(cmd, args, printed, &mut Vec::new(), &Term::HOST, &[])
    }

    /// status_of under the bound and the TERM-to-KILL grace of `term`: the
    /// pair a `timeout -k` of those two durations would give, plus the `extra`
    /// names the caller gives with the command.
    ///
    /// Every run of these is the dispatcher's own work: it carries the
    /// dispatcher's mark (`tehas_adapter_api::sockets::DISPATCH_MARK`), so
    /// the operator's site it opens rides the dispatcher's socket and takes
    /// the dispatcher's kept place, never the console's. The poll lets go
    /// of its own site's link first ([`Writer::let_go`]), so that place is
    /// the run's while it goes; the poll's next call takes a new link.
    fn status_of_grace(
        &mut self,
        cmd: &str,
        args: &[String],
        printed: &mut Vec<String>,
        log: &mut Vec<String>,
        term: &Term,
        extra: &[(&str, &str)],
    ) -> Option<i32> {
        use tehas_adapter_api::sockets::{Socket, DISPATCH_MARK};
        let marked: Vec<(&str, &str)> = extra
            .iter()
            .copied()
            .chain([(DISPATCH_MARK, Socket::Dispatch.name())])
            .collect();
        let extra = marked.as_slice();
        (self.let_go)();
        // Its output through a file: a pipe would wait for whatever it left
        // running. With no file to write it still runs, and the line says so:
        // the caller cannot tell a command that printed nothing from one whose
        // output the poll could not keep.
        let out = self
            .scratch("status")
            .and_then(|p| std::fs::File::create(&p).ok().map(|f| (p, f)));
        let Some((path, f)) = out else {
            log.push(format!("WARN: no file to write in for {cmd}"));
            return run_grace_env(cmd, args, None, term.bound, term.grace, extra);
        };
        let rc = run_grace_env(cmd, args, Some(f), term.bound, term.grace, extra);
        let said = std::fs::read_to_string(&path).unwrap_or_default();
        printed.extend(said.lines().map(str::to_string));
        let _ = std::fs::remove_file(&path);
        rc
    }

    fn start(&mut self, a: &Value, marked: &mut bool, log: &mut Vec<String>) -> Then {
        let n = a.get("start").and_then(Value::as_u64).unwrap_or(0);
        let by = text(a, "by").to_string();
        let given = text(a, "given").to_string();
        log.push(match a.get("log").and_then(Value::as_str) {
            Some(line) => line.to_string(),
            None => format!("start #{n} ({} by {by})", text(a, "verb")),
        });
        let refresh_pr = a.get("refresh_pr").and_then(Value::as_u64);
        if let Some(pr) = refresh_pr {
            if self.still_held(n, log) {
                return Then::Skipped;
            }
            let word = "tehas:refreshing";
            let mark = tehas_ports::ChangeNo::new(pr).zip((self.mark_of)(word));
            let wrote = match mark {
                Some((no, mark)) => self.send(pr, &Write::MarkChange { no, mark }),
                None => Wrote::Failed(format!(": {word} is no mark this poll knows")),
            };
            let why = match wrote {
                Wrote::Done(_) => None,
                Wrote::Failed(why) | Wrote::Unknown(why, _) => Some(why),
                Wrote::Held(hold) => {
                    self.held(pr, "the start of its refresh", &hold, log);
                    return Then::Skipped;
                }
                Wrote::Unrecorded => {
                    log.push(Writer::unrecorded(pr));
                    Some(String::new())
                }
            };
            if let Some(why) = why {
                log.push(format!(
                    "ERROR: could not mark pull request #{pr} as refreshing, not starting a cycle{why}"
                ));
                return Then::Failed;
            }
        }
        let mut left_out = Vec::new();
        let (recorded, pending_act, used_comment) = match self.approval(n, a, &mut left_out, log) {
            Ok((at, pending, used)) => (at, pending, used),
            Err((w, line)) => {
                return match w.as_str() {
                    "refused" => {
                        log.push(format!("skip #{n}: {line}, so nothing starts"));
                        Then::Skipped
                    }
                    "used" => {
                        let at = text(a, "at");
                        let at = if at.is_empty() { "now" } else { at };
                        log.push(format!(
                            "skip #{n}: its approval of {at} started a cycle already"
                        ));
                        Then::Skipped
                    }
                    "" | "busy" | "timeout" | "conflict" | "input" => {
                        let said = if w.is_empty() {
                            String::new()
                        } else {
                            format!(" ({w})")
                        };
                        log.push(format!(
                            "ERROR: could not write the approval record of #{n}{said}, not starting a cycle"
                        ));
                        Then::Failed
                    }
                    _ => {
                        log.push(format!(
                            "ERROR: the state store cannot be used, not starting a cycle for #{n}: {line}"
                        ));
                        Then::Unusable
                    }
                };
            }
        };
        let before = match self.calls.store(&Verb::CycleShow { issue: n }) {
            Ok(v) => match v.pointer("/cycle/attempt").cloned().unwrap_or(json!(0)) {
                Value::Number(x) if x.as_u64().is_some_and(|a| a < 1_000_000_000) => x.as_u64(),
                Value::Null => Some(0),
                _ => None,
            }
            .ok_or_else(String::new),
            Err(f) => Err(word(&f)),
        };
        let before = match before {
            Ok(b) => b,
            Err(w) => {
                log.push(format!(
                    "ERROR: #{n}: the store could not say which attempt is on record ({w}), not starting a cycle"
                ));
                self.withdraw(n, a, recorded, log);
                return Then::Failed;
            }
        };
        let (park_now, unasked) = match self.park_unask(n, log) {
            Ok(p) => p,
            Err(w) => {
                log.push(format!(
                    "ERROR: #{n}: the question of its park could not be taken off the record ({w}), not starting a cycle"
                ));
                self.withdraw(n, a, recorded, log);
                return Then::Failed;
            }
        };
        let accepted = match given.as_str() {
            "refresh" | "outage-retry" => Some(recorded),
            _ if !text(a, "at").is_empty() => Some(recorded),
            _ => None,
        };
        let mut event = vec!["event".to_string(), n.to_string(), "ready".into()];
        if let Some(at) = accepted {
            event.extend(["--at".into(), at.to_string()]);
        }
        self.analytics(&event, log);
        // A1: the issue is marked as taken before anything starts; a mark
        // that fails leaves it in its queue for the next poll. The claim is
        // parts, one write each (B5): the running mark first, then each word
        // it takes the place of off, then the owner assigned. A stop between
        // two parts leaves the issue held, never startable twice, and the
        // next poll's settle reads what landed.
        let removed = super::strings(a, "remove");
        let owner = self.host.owner.clone();
        let assign = !owner.is_empty() && refresh_pr.is_none();
        let Some(wrote) = self.claim_mark(n, log) else {
            self.withdraw(n, a, recorded, log);
            self.park_reask(n, unasked.as_deref(), false, log);
            return Then::Skipped;
        };
        match wrote {
            Wrote::Done(_) => {
                // The claim took the issue: this is the process that
                // started the cycle the person approved, and their act is
                // raised here, once, whatever the rest of this start does.
                if let Some(p) = pending_act {
                    self.raise_one(p, log);
                }
            }
            other => {
                if matches!(other, Wrote::Unrecorded) {
                    log.push(Writer::unrecorded(n));
                }
                self.withdraw(n, a, recorded, log);
                // A held start neither went nor was given up: its question is
                // asked of nobody again.
                let held = matches!(other, Wrote::Held(_));
                self.park_reask(n, unasked.as_deref(), !held, log);
                // It waits by design, and nothing is wrong: no failed poll.
                if let Wrote::Held(hold) = other {
                    self.held(n, "its start", &hold, log);
                    return Then::Skipped;
                }
                let why = match other {
                    Wrote::Failed(why) | Wrote::Unknown(why, _) => why,
                    _ => String::new(),
                };
                log.push(format!(
                    "ERROR: could not mark #{n} as running, not starting a cycle{why}"
                ));
                return Then::Failed;
            }
        }
        *marked = true;
        self.starts += 1;
        if let Some(key) = super::ticket(n) {
            self.claim_rest(n, &key, &removed, assign, log);
        }
        // A record starts one cycle, and any start of the issue spends it.
        self.plan_start_drop(n);
        if park_now {
            if let Err(f) = self.store_try(3, &Verb::ParkRetry { issue: n }) {
                if word(&f) != "unparked" {
                    log.push(format!(
                        "WARN: #{n}: the retry of its park could not be spent ({})",
                        word(&f)
                    ));
                }
            }
        }
        let host = self.host.name.clone();
        let when = iso(tehas_core::time::now() as u64).replacen('T', " ", 1);
        let when = &when[..16];
        let how = text(a, "how");
        // The host's approval is no GitHub account's, and an `@` before its
        // word would mention one.
        let whose = if given == crate::decide::HOST || by == crate::decide::HOST {
            "the host's".to_string()
        } else {
            format!("@{by}'s")
        };
        let branch = a
            .pointer("/refresh_of/branch")
            .and_then(Value::as_str)
            .unwrap_or("");
        if refresh_pr.is_some() {
            let _ = std::fs::remove_file(Home::new(&self.home).refresh_request(n));
            let url = text(a, "refresh_url");
            let said = format!("Tehas refresh started on `{host}` at {when} UTC: {url} conflicts with `{branch}`. This cycle merges that branch into it, resolves the conflicts and pushes to the same pull request. It rests on {whose} {how}. This issue is owned by the cycle until `tehas:running` is removed.");
            self.say(n, &said, log);
        } else {
            let left = if left_out.is_empty() {
                String::new()
            } else {
                let names: Vec<String> = left_out.iter().map(|l| format!("`{l}`")).collect();
                format!(" The comments of {} are left out: their permission on the repository could not be read.", names.join(", "))
            };
            // Said with the start, so a start that waits says nothing.
            let again = match given.as_str() {
                "outage-retry" => OUTAGE_AGAIN,
                _ => "",
            };
            // Said with the start too, so once and not at each poll.
            let warned = match text(a, "warning") {
                "" => String::new(),
                w => format!(
                    "\n\n{}\n\nThe cycle starts all the same.",
                    tehas_core::text::posted(w)
                ),
            };
            let said = format!("Tehas cycle started on `{host}` at {when} UTC (authorized by {whose} {how}). This issue is owned by the cycle until `tehas:running` is removed.{again}{left}{warned}");
            self.say(n, &said, log);
        }
        if let Some(say) = self.say_now {
            for line in log.drain(..) {
                say(&line);
            }
        }
        // The comment that approved this start is marked used where a person
        // can see it before the cycle starts: a copy of the store put back
        // finds the mark beside the row. A mark that cannot be posted, asked
        // twice, starts nothing.
        let marked = used_comment.as_ref().is_none_or(|id| {
            let mark = tehas_core::approval::used_mark_text(id);
            self.say(n, &mark, log) || self.say(n, &mark, log)
        });
        let started = if marked {
            self.unit_start(n, before, log)
        } else {
            Err(USED_MARK_FAILED.to_string())
        };
        let why = match started {
            Ok(()) => {
                self.analytics(&["event".into(), n.to_string(), "started".into()], log);
                return Then::Started;
            }
            Err(why) => why,
        };
        // A unit that comes up after this finds its approval gone and runs
        // nothing; when the approval stays on record, the unit is stopped.
        if !self.restore(n, recorded, true, log) && !self.unit_stop(n) {
            log.push(format!(
                "WARN: could not stop tehas-cycle@{n}.service: a late start may still use its approval"
            ));
        }
        log.push(format!("ERROR: the cycle for #{n} did not start: {why}"));
        // The person's mark goes on before the running one comes off, so a
        // stop between leaves the issue held.
        let fail = format!("WARN: label change on #{n} failed");
        let relabelled = super::ticket(n).is_some_and(|key| {
            self.mark_part(n, &key, "needs-human-attention", true, &fail, log)
                && self.mark_part(n, &key, "tehas:running", false, &fail, log)
        });
        if !relabelled && super::ticket(n).is_none() {
            log.push(fail);
        }
        // The restore above took the host's approval too, and no label asked.
        let retry = if given == crate::decide::HOST {
            format!("run `tehas start {n}` on `{host}`")
        } else {
            "apply `tehas:ready`".to_string()
        };
        if marked {
            self.say(n, &format!("Tehas could not start the cycle for this issue on `{host}`: `tehas-cycle@{n}.service` did not come up: {why}. See `journalctl --user -u tehas-cycle@{n}` and `~/tehas/logs/dispatch.log` there. To retry, {retry}."), log);
        } else {
            self.say(n, &format!("Tehas could not start the cycle for this issue on `{host}`: {why}. See `~/tehas/logs/dispatch.log` there. To retry, {retry}."), log);
        }
        Then::Failed
    }

    /// The proof of a person's label start, from this poll's credits and
    /// never from the action: the action names only which credit it rests
    /// on, and the event it was decided on. Err with why when the credits
    /// give none, or another event.
    fn claimed(&self, n: u64, named: &Named<'_>) -> Result<Claim, String> {
        let Some(credits) = self.credits.as_ref() else {
            return Err("this poll read no credit of an approval".to_string());
        };
        let (kind, on, decided) = *named;
        let credit = match (kind, on) {
            (Some("start"), Some(i)) if i == n => credits.start_credit(n),
            (Some("plan"), Some(i)) if i == n => credits.last_application(n, GrantLabel::Plan),
            (Some("parent"), Some(p)) if p != n => credits.standing_past_bot(p, GrantLabel::Ready),
            _ => return Err("its start names no credit of an approval".to_string()),
        };
        let c = match credit {
            Credit::Credited(c) => c,
            Credit::Not(why) => {
                return Err(format!(
                    "its approval is not credited now: {}",
                    crate::decide::refusal_words(why)
                ))
            }
        };
        if decided != Some(c.event_id()) {
            return Err(
                "the label event credited now is not the one its start was decided on".to_string(),
            );
        }
        let proof = matches!(c.proof(), tehas_core::credit::Proof::Comment)
            .then_some(tehas_core::approval::PROOF_COMMENT);
        let through = credits.used_through(n);
        // A comment start uses up no label application: its own id is what
        // it uses up once, and the store keeps that mark. Only a label
        // row carries the mark of the applications the start used up; the
        // store refuses `--consumed-through` on a comment row, as it names
        // no label event a consumption could belong to.
        if through.is_none() && on == Some(n) && proof.is_none() {
            return Err("its label history gives no mark of what the start uses up".to_string());
        }
        Ok(Claim {
            label: c.label(),
            event_id: c.event_id().to_string(),
            label_id: c.label_id().to_string(),
            through: proof.map(|_| None).unwrap_or(through),
            proof,
        })
    }

    /// approved_record: the approval on record with its inputs. Its time,
    /// the act its record would raise once the start takes the issue, and
    /// the id of the approval comment the claim used when the start rests
    /// on one, which the reply that marks it used names; or the store's
    /// word and line, an empty word being a read that failed.
    /// `left_out` gets the authors of a comments retry whose permission on
    /// the repository could not be read, so the start comment can name them.
    fn approval(
        &mut self,
        n: u64,
        a: &Value,
        left_out: &mut Vec<String>,
        log: &mut Vec<String>,
    ) -> Result<ApprovalTaken, (String, String)> {
        let none = || (String::new(), String::new());
        if a.get("text") != Some(&json!(true)) {
            return Err(none());
        }
        let given = text(a, "given").to_string();
        let given_at = text(a, "at").to_string();
        let refused = |why: String| ("refused".to_string(), why);
        let claim = match given.as_str() {
            "approved" => {
                let named = (
                    a.pointer("/credit/kind").and_then(Value::as_str),
                    a.pointer("/credit/issue").and_then(Value::as_u64),
                    a.pointer("/credit/event_id").and_then(Value::as_str),
                );
                Some(self.claimed(n, &named).map_err(refused)?)
            }
            _ => None,
        };
        // The retry of a parked cycle rests on the root its cycle started
        // from: that row is read again from the store, never taken from the
        // action. The store copies its proof, event id and label id and
        // refuses a root of no proof; the row must be the parked cycle's own.
        let rests = if given == "outage-retry" {
            let attempt = a.get("rests_attempt").and_then(Value::as_u64);
            let v = self
                .calls
                .store(&Verb::ApprovalCurrent { issue: n })
                .map_err(|f| {
                    refused(format!(
                        "the approval it would rest on could not be read ({})",
                        word(&f)
                    ))
                })?;
            let cur = v.get("current").filter(|c| c.is_object()).ok_or_else(|| {
                refused("there is no approval of the parked cycle to rest on".to_string())
            })?;
            if cur.get("used_by").and_then(Value::as_u64) != attempt {
                return Err(refused(
                    "the approval on record is not the one the parked cycle ran on".to_string(),
                ));
            }
            let root = match v.get("rests_on") {
                Some(r) if r.is_object() => r.clone(),
                _ => cur.clone(),
            };
            let root_at = root
                .get("at")
                .and_then(Value::as_i64)
                .ok_or_else(|| refused("the row it would rest on names no time".to_string()))?;
            Some(root_at.to_string())
        } else {
            None
        };
        let mut input = Map::new();
        input.insert("links".into(), a.get("links").cloned().unwrap_or(json!([])));
        for k in ["driver", "driver_by"] {
            if let Some(v) = a.get(k) {
                input.insert(k.into(), v.clone());
            }
        }
        if let Some(v) = a.get(LastEdit::KEY) {
            input.insert(LastEdit::KEY.into(), v.clone());
        }
        // The decision saw the attention label on a list read whole, and
        // this approval answers it: the cycle may take it off (N4).
        if a.get("attention") == Some(&json!(true)) {
            input.insert("attention".into(), json!(true));
        }
        let mut retry = Value::Null;
        let alone = issue_alone(a, log, n);
        // The tick of the comments retry is its own opt-in: what allowed
        // accounts wrote up to it goes on the record.
        if matches!(given.as_str(), "answer" | "reply") && !alone {
            let mut said = Accounts::new(&self.home, &self.host);
            let Some(list) = self.comments(n, &mut said) else {
                log.push(format!("ERROR: the comments of #{n} could not be read"));
                return Err(none());
            };
            let mine = self.own_changes(n).map_err(|why| {
                log.push(format!(
                    "ERROR: the list of the bot's pull requests for #{n} could not be read: {why}"
                ));
                none()
            })?;
            let Some(r) = self.retry_comments(n, &list, mine, &given_at, &mut said, log) else {
                log.push(format!(
                    "ERROR: the comments on the pull request of #{n} could not be read"
                ));
                return Err(none());
            };
            *left_out = r["left_out"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            retry = r;
        }
        // A start of the issue text only names no comment of an issue or a
        // pull request, so nothing of the earlier cycle goes with it: the note
        // of a refresh stays out of its record whatever asks.
        if !alone && given == "refresh" {
            let b = a
                .pointer("/refresh_of/branch")
                .and_then(Value::as_str)
                .unwrap_or("");
            retry = json!({"context": [{"source": "refresh", "by": "tehas", "at": iso(tehas_core::time::now() as u64),
                "text": format!("This pull request conflicts with `{b}`. Merge `{b}` into its branch, resolve the conflicts so the change still does what the issue asks, run the gate in `.pi/verify-cmd`, and push to the same branch. Do no other work.")}]});
        }
        if retry
            .get("context")
            .and_then(Value::as_array)
            .is_some_and(|c| !c.is_empty())
        {
            input.insert("retry_context".into(), retry["context"].clone());
        }
        if given == "refresh" {
            input.insert(
                "refresh_of".into(),
                a.get("refresh_of").cloned().unwrap_or(Value::Null),
            );
        }
        // A time the record borrows from the label event, when it has one:
        // an act is keyed on it, so a fall-back to now() names no act.
        let label_at = match given.as_str() {
            "refresh" | "outage-retry" => None,
            _ => from_iso(&given_at),
        }
        .filter(|t| (1..100_000_000_000).contains(t));
        // A label start keeps the label event's own time: one that cannot be
        // read is no time to record, and now() would be no approval's.
        if claim.is_some() && label_at.is_none() {
            return Err(refused(format!(
                "the time of its approval cannot be read ({})",
                if given_at.is_empty() {
                    "none"
                } else {
                    given_at.as_str()
                }
            )));
        }
        let at = label_at.unwrap_or_else(tehas_core::time::now);
        let Some(file) = self.input_file(&Value::Object(input).to_string()) else {
            return Err(none());
        };
        let f = file.to_string_lossy().into_owned();
        let label = claim.as_ref().map(|c| c.label.name().to_string());
        let title_sha = a
            .get("title_sha256")
            .and_then(Value::as_str)
            .map(str::to_string);
        let comment = id(a.get("comment"));
        let comment_id = (!comment.is_empty()
            && !comment.starts_with('0')
            && comment.len() <= 16
            && comment.bytes().all(|b| b.is_ascii_digit()))
        .then_some(comment);
        let refresh = a.get("refresh_pr").and_then(Value::as_u64).map(|pr| {
            let head = a
                .pointer("/refresh_of/head_sha")
                .and_then(Value::as_str)
                .unwrap_or("");
            (pr.to_string(), head.to_string())
        });
        let (refresh_pr, refresh_head) = match refresh {
            Some((pr, head)) => (Some(pr), Some(head)),
            None => (None, None),
        };
        let r = self.calls.store(&Verb::ApprovalClaim {
            issue: n,
            at: at.to_string(),
            // The store keeps one form of an App's login.
            by: account(text(a, "by")).to_string(),
            how: given.clone(),
            body_sha: text(a, "body_sha256").to_string(),
            input_file: f,
            label,
            title_sha,
            comment_id,
            refresh_pr,
            refresh_head,
            event: claim
                .as_ref()
                .map(|c| (c.event_id.clone(), c.label_id.clone())),
            proof: claim.as_ref().and_then(|c| c.proof),
            consumed_through: claim
                .as_ref()
                .and_then(|c| c.through)
                .map(|t| t.to_string()),
            // Every start's sum is of the text as the site holds it.
            raw_form: true,
            rests_issue_at: rests,
        });
        let _ = std::fs::remove_file(&file);
        match r {
            Ok(v) => {
                // The person's approval is an act of theirs, but this call
                // records it, it does not yet start anything: the act is
                // raised by `start`, once the claim takes the issue, so a
                // start that gives up before the claim raises nothing and
                // the next poll's start raises it once (T11.9). Only an
                // approval of a person with a label event behind it is an
                // act: the other givens are the factory's own.
                let pending = (given == "approved" && label_at.is_some())
                    .then(|| tehas_core::raise::approved(&v.to_string()))
                    .flatten();
                let comment_used = claim
                    .as_ref()
                    .filter(|c| c.proof.is_some())
                    .map(|c| c.event_id.clone());
                Ok((at, pending, comment_used))
            }
            Err(f) => {
                let w = word(&f);
                let w = if w.is_empty() { "unusable".into() } else { w };
                Err((
                    w,
                    f.get("line")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                ))
            }
        }
    }

    /// A new name in $TEHAS_HOME/tmp, made 0700 when it is not there; None
    /// when the directory is a link or no directory.
    pub fn scratch(&self, what: &str) -> Option<PathBuf> {
        let dir = self.home.join("tmp");
        if !dir.exists() {
            let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
        }
        let m = std::fs::symlink_metadata(&dir).ok()?;
        if !m.is_dir() {
            return None;
        }
        // As the bash keeps it: the tehas user's alone.
        if m.permissions().mode() & 0o777 != 0o700 {
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let tag = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        Some(dir.join(format!("{what}.{}{tag:x}", std::process::id())))
    }

    /// The approval's inputs in a file of $TEHAS_HOME/tmp, readable by the
    /// tehas user alone.
    fn input_file(&self, body: &str) -> Option<PathBuf> {
        for i in 0..20 {
            let path = PathBuf::from(format!("{}{i}", self.scratch("approval-input")?.display()));
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                if f.write_all(body.as_bytes()).is_ok() {
                    return Some(path);
                }
                let _ = std::fs::remove_file(&path);
                return None;
            }
        }
        None
    }

    /// The comments of the issue, in the shape `window` reads, as the
    /// blueprints give them, which name each account by its user id. An issue
    /// has a number, so it is the code host's own: a split setup's tracker has
    /// keys, and its tickets never come here. None when the read failed.
    fn comments(&mut self, n: u64, said: &mut Accounts) -> Option<Value> {
        let no = super::ticket(n)?.same_item()?;
        let h = self.ports.as_mut()?;
        let items = h.blueprints.comments(no, ALL_MAX).ok()?.into_items();
        Some(Value::Array(
            items.iter().map(|c| json!(said.comment(c))).collect(),
        ))
    }

    /// The bot's pull requests for issue `n`, by number: its own changes whose
    /// head names the issue, or whose head names none and whose body closes it.
    /// What was said on another issue's change was said of that one. They are
    /// asked from the creation of the issue on: one that nobody touched since
    /// names an issue that was not there, and holds no comment on it. So the
    /// read does not walk every pull request a large repository ever had. Err
    /// with the port's word when a read failed or was cut.
    fn own_changes(&mut self, n: u64) -> Result<Vec<u64>, String> {
        let said = |o: Outcome| tehas_adapter_api::caller::said_briefly(&o).to_string();
        let no_issue = || "the issue was not read".to_string();
        let key = super::ticket(n).ok_or_else(no_issue)?;
        let h = self.ports.as_mut().ok_or_else(no_issue)?;
        let (_, issue) = h
            .tickets
            .several(std::slice::from_ref(&key))
            .pop()
            .ok_or_else(no_issue)?;
        let filter = ChangeFilter {
            states: ChangeStates::All,
            author: Some(Author::Me),
            updated_since: Some(issue.map_err(said)?.created),
            bodies: true,
            ..Default::default()
        };
        let all = h.code_host.changes(&filter, ALL_MAX).map_err(said)?;
        let mut mine: Vec<u64> = all
            .into_items()
            .iter()
            .filter(|d| is_change_of(d.head.as_str(), d.body.as_deref(), n))
            .map(|d| d.no.get())
            .collect();
        mine.sort_unstable();
        mine.dedup();
        Ok(mine)
    }

    /// What a comments retry is given, as {links, context, left_out}: the
    /// text of every comment on the issue (`list`) and on the bot's pull
    /// requests for it (`mine`) - conversation comments, review bodies and inline
    /// review comments - written at or before the tick `at` and not edited
    /// after it, by an account of TEHAS_ALLOWED_LABELERS that may write to the
    /// repository at the tick. The bot's own comments are left out. `links`
    /// are those of the pull requests' conversation comments, which no record
    /// names in 2.0; `left_out` the
    /// authors whose permission could not be read, said in the log here. None
    /// when a list could not be read.
    fn retry_comments(
        &mut self,
        n: u64,
        list: &Value,
        mine: Vec<u64>,
        at: &str,
        said: &mut Accounts,
        log: &mut Vec<String>,
    ) -> Option<Value> {
        let repo = self.repo.clone();
        let bot = self.host.bot.clone();
        let allowed = self.host.allowed.clone();
        let who = |l: &str| !tehas_core::accounts::factorys(l, &bot) && on_list(&allowed, l);
        let mut items: Vec<Value> = Vec::new();
        // The notes whose time of edit is not that of their writing.
        let mut edited = Vec::new();
        let mut take = |c: &Value, source: &str, pr: Option<u64>| {
            let i = item(c, source, pr);
            if c["updated_at"] != c["created_at"] {
                edited.push((i["source"].clone(), i["id"].clone()));
            }
            items.push(i);
        };
        for c in window(list, "", at, &who)? {
            take(&c, "issue-comment", None);
        }
        for pr in mine {
            let no = change_no(pr)?;
            // The conversation: GitHub's comments of the pull request page.
            let talk = {
                let h = self.ports.as_mut()?;
                let got = h.code_host.conversation(no, ALL_MAX).ok()?;
                Value::Array(
                    got.into_items()
                        .iter()
                        .map(|c| json!(said.comment(c)))
                        .collect(),
                )
            };
            for c in window(&talk, "", at, &who)? {
                take(&c, "pr-comment", Some(pr));
            }
            // The review bodies, oldest first, in the shape `window` reads.
            let reviews = {
                let h = self.ports.as_mut()?;
                let got = h.code_host.reviews(no, ALL_MAX).ok()?;
                Value::Array(
                    got.into_items()
                        .iter()
                        .map(|r| {
                            json!({
                                "id": r.id,
                                "user": said.user(r.by.as_ref()),
                                "body": r.body,
                                "submitted_at": stamp(r.at),
                                "html_url": r.link.as_str(),
                            })
                        })
                        .collect(),
                )
            };
            let reviews: Vec<Value> = reviews
                .as_array()?
                .iter()
                .filter_map(review_as_comment)
                .collect();
            for c in window(&Value::Array(reviews), "", at, &who)? {
                take(&c, "review", Some(pr));
            }
            // The notes reviewers left on files. The port names no editor of
            // one, and its time of edit alone leaves none out here: a site may
            // move that time when the review is submitted. No recording shows
            // whether it does.
            let inline = {
                let h = self.ports.as_mut()?;
                let got = h.code_host.review_comments(no, ALL_MAX).ok()?;
                Value::Array(
                    got.into_items()
                        .iter()
                        .map(|c| {
                            json!({
                                "id": c.id,
                                "user": said.user(c.by.as_ref()),
                                "body": c.body,
                                "created_at": stamp(c.at),
                                "updated_at": stamp(c.edited.unwrap_or(c.at)),
                                "html_url": c.link.as_str(),
                                "path": c.path.as_ref().map(|p| p.as_str()),
                                "line": c.line.map(|l| l as u64),
                            })
                        })
                        .collect(),
                )
            };
            for c in window(&inline, "", at, &who)? {
                take(&c, "review-comment", Some(pr));
            }
        }
        for line in said.lines.drain(..) {
            log.push(format!("WARN: #{n}: {line}"));
        }
        // Who may write, asked once per author of this tick.
        let mut authors: Vec<String> = items
            .iter()
            .filter_map(|i| i["by"].as_str().map(str::to_string))
            .collect();
        authors.sort();
        authors.dedup();
        let mut keep = Vec::new();
        let mut left_out = Vec::new();
        for login in authors {
            let answer = {
                let h = self.ports.as_mut()?;
                h.code_host.may_write(&Login::new(&login))
            };
            match answer.ok() {
                Some(true) => keep.push(login),
                Some(false) => {}
                None => {
                    log.push(format!("WARN: #{n}: the permission of {login} on {repo} could not be read, so its comments are left out of the retry"));
                    left_out.push(login);
                }
            }
        }
        let key = |i: &Value| {
            (
                i["at"].as_str().unwrap_or("").to_string(),
                i["id"].as_f64().unwrap_or(0.0),
            )
        };
        let mut given: Vec<Value> = items
            .into_iter()
            .filter(|i| {
                i["by"]
                    .as_str()
                    .is_some_and(|b| keep.iter().any(|k| k == b))
            })
            .collect();
        given.sort_by(|x, y| {
            let (a, b) = (key(x), key(y));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        let (given, dropped) = bounded(given);
        if dropped > 0 {
            log.push(format!("WARN: #{n}: {dropped} older comments are left out of the retry's record, which holds {RECORD_TEXT} bytes of their text"));
        }
        for i in &given {
            if edited.contains(&(i["source"].clone(), i["id"].clone())) {
                let word = |k: &str| i[k].as_str().unwrap_or("");
                let (kind, by, url) = (word("source"), word("by"), word("url"));
                log.push(format!("WARN: #{n}: the retry takes a {kind} of {by} whose time of edit is not that of its writing: {url}"));
            }
        }
        Some(json!({"context": given, "left_out": left_out}))
    }

    /// park_unask: the question of the issue's park off the record. Whether
    /// it has a park, and the question taken; Err with the store's word.
    fn park_unask(
        &mut self,
        n: u64,
        log: &mut Vec<String>,
    ) -> Result<(bool, Option<String>), String> {
        let park = self
            .calls
            .store(&Verb::ParkShow { issue: n })
            .map_err(|f| word(&f))?;
        let Some(p) = park.get("park").filter(|p| !p.is_null()) else {
            return Ok((false, None));
        };
        let q = id(p.get("question"));
        if q.is_empty() {
            return Ok((true, None));
        }
        match self.calls.store(&Verb::QuestionWithdrawn {
            issue: n,
            id: q.clone(),
        }) {
            Ok(_) => Ok((true, Some(q))),
            Err(f) if word(&f) == "unknown" => Ok((true, None)),
            Err(f) => {
                // A withdraw that timed out may have been done all the same:
                // the question goes back.
                if word(&f) == "timeout" {
                    self.park_reask(n, Some(&q), true, log);
                }
                Err(word(&f))
            }
        }
    }

    /// park_reask: the question a start took off the record, put back, and
    /// told as asked again where `tell` says so.
    fn park_reask(&mut self, n: u64, q: Option<&str>, tell: bool, log: &mut Vec<String>) -> bool {
        let Some(q) = q else {
            return true;
        };
        match self.store_try(
            3,
            &Verb::QuestionReasked {
                issue: n,
                id: q.to_string(),
                kind: "park".into(),
                offers: None,
            },
        ) {
            Ok(v) => {
                if tell {
                    self.raise_asked(n, &v.to_string(), log);
                }
                true
            }
            Err(f) => {
                log.push(format!(
                    "WARN: could not put the park question of #{n} back on the record ({}): its boxes start nothing now",
                    word(&f)
                ));
                false
            }
        }
    }

    /// withdraw: the approval of a start that gave up before its cycle ran,
    /// off the record. A label's is recorded again by the next poll, since
    /// the label stays. The host's approval is the only record of a start of
    /// `tehas start`, and this poll recorded onto that row: it stays, so the
    /// next poll tries the start again.
    fn withdraw(&mut self, n: u64, a: &Value, recorded: i64, log: &mut Vec<String>) {
        if text(a, "given") == crate::decide::HOST && from_iso(text(a, "at")) == Some(recorded) {
            log.push(format!(
                "the host's approval of #{n} stays on record: the next poll tries it again"
            ));
            return;
        }
        self.restore(n, recorded, false, log);
    }

    /// Whether a cycle of the issue holds its lock, said: it outlived its
    /// stop, or began since the poll read the locks, and may still write marks
    /// of its own. A lock that cannot be looked at counts as held.
    fn still_held(&self, n: u64, log: &mut Vec<String>) -> bool {
        let holds = held(&Home::new(&self.home).cycle_note(n, Note::Lock));
        if holds {
            log.push(format!(
                "skip #{n}: a cycle still holds its lock, so it is not marked and nothing starts; the next poll looks again"
            ));
        }
        holds
    }

    /// The claim's running mark, as a write of the tickets port. None, and
    /// nothing written, while a cycle holds the issue's lock: looked at here,
    /// right before the mark is recorded. A cycle that takes the lock between
    /// this look and the site's own making of the mark is not seen. A mark the
    /// site did not answer is read back by its settle rule: one that is there
    /// is not undone. Its row stays open for the settle time, as somebody else
    /// may have put the mark on: until a poll closes it, the take-off of the
    /// mark waits.
    fn claim_mark(&mut self, n: u64, log: &mut Vec<String>) -> Option<Wrote> {
        let (Some(key), Some(mark)) = (super::ticket(n), (self.mark_of)("tehas:running")) else {
            return Some(Wrote::Failed(String::new()));
        };
        if self.still_held(n, log) {
            return None;
        }
        let write = Write::Mark { ticket: key, mark };
        Some(match self.send(n, &write) {
            Wrote::Unknown(..) if self.landed(&write) => {
                log.push(format!(
                    "#{n} is marked tehas:running: the adapter did not answer, and the mark is there"
                ));
                Wrote::Done(String::new())
            }
            wrote => wrote,
        })
    }

    /// The claim after its running mark: each word it takes the place of
    /// off, then the owner assigned. Neither undoes the claim: a part that
    /// fails is said, and the next poll's settle and rules see to it.
    fn claim_rest(
        &mut self,
        n: u64,
        key: &TicketKey,
        removed: &[String],
        assign: bool,
        log: &mut Vec<String>,
    ) {
        for word in removed {
            let fail = format!("WARN: label change on #{n} failed: --remove-label {word}");
            if !self.mark_part(n, key, word, false, &fail, log) {
                break;
            }
        }
        let who = match (assign, self.assignee.clone()) {
            (true, Some(who)) => who,
            _ => return,
        };
        let owner = self.host.owner.clone();
        match self.send(
            n,
            &Write::Assign {
                ticket: key.clone(),
                who,
            },
        ) {
            Wrote::Done(_) => {}
            Wrote::Failed(_) => log.push(format!(
                "WARN: could not assign #{n} to {owner}, marking it running without an assignee"
            )),
            Wrote::Unknown(why, _) => log.extend(Writer::unknown(n, "assignee", &why)),
            Wrote::Held(hold) => self.held(n, "its assignee", &hold, log),
            Wrote::Unrecorded => log.push(Writer::unrecorded(n)),
        }
    }

    /// Whether a write the site did not answer is there, by the settle rule
    /// of its kind read through the ports now. False when no read can tell.
    fn landed(&mut self, write: &Write) -> bool {
        use tehas_core::journal::{settle, Found};
        let Some(h) = self.ports.as_mut() else {
            return false;
        };
        let since = tehas_ports::At::new(tehas_core::time::now() - 60);
        let bound = tehas_ports::Bound::new(100).expect("100 is a bound");
        settle::read(write, h, since, bound) == Some(Found::Landed)
    }

    /// restore_record: the approval this poll recorded, off the record
    /// again. After a unit that did not come up `keep_mark` is true: the row
    /// of the issue's newest consumed mark stays out of reach, so a failed
    /// unmark of the label cannot start again on one approval. A start that
    /// gave up before its unit keeps nothing: its label is recorded again by
    /// the next poll.
    pub(super) fn restore(
        &mut self,
        n: u64,
        at: i64,
        keep_mark: bool,
        log: &mut Vec<String>,
    ) -> bool {
        match self.store_try(
            3,
            &Verb::ApprovalUndo {
                issue: n,
                at: at.to_string(),
                keep_mark,
            },
        ) {
            Ok(_) => true,
            Err(f) => {
                log.push(format!(
                    "WARN: could not take the approval of #{n} off the record ({})",
                    word(&f)
                ));
                false
            }
        }
    }

    /// start_cycle: the unit started, and its start on record as an attempt
    /// later than `before`, within the wait. Otherwise why it is not taken as
    /// started: the start's exit, or what the store said while it waited.
    fn unit_start(&mut self, n: u64, before: u64, log: &mut Vec<String>) -> Result<(), String> {
        // systemctl start waits for the unit. The bound is the poll's: a start
        // past it gave up, and its late unit finds no approval on record.
        let bound = Duration::from_secs(300);
        let rc = match &self.host.start_cmd {
            Some(cmd) => run_quiet(cmd, &[n.to_string()], None, bound),
            None => run_quiet(
                &self.host.systemctl,
                &["--user".into(), "start".into(), units::cycle(n)],
                None,
                bound,
            ),
        };
        match rc {
            Some(0) => {}
            Some(c) => return Err(format!("its start exited {c}")),
            None => {
                return Err(format!(
                    "its start did not end within {}s or could not be run",
                    bound.as_secs()
                ))
            }
        }
        let wait = self.host.start_wait.as_secs();
        // The store's word when its last answer was no answer.
        let mut unanswered: Option<String> = None;
        let mut unusable: Option<String> = None;
        let began = Instant::now();
        while began.elapsed() < self.host.start_wait {
            match self.calls.store(&Verb::CycleShow { issue: n }) {
                Ok(v) => {
                    unanswered = None;
                    if v.pointer("/cycle/attempt")
                        .and_then(Value::as_u64)
                        .is_some_and(|a| a > before)
                    {
                        return Ok(());
                    }
                }
                Err(f) if matches!(word(&f).as_str(), "busy" | "timeout") => {
                    unanswered = Some(word(&f));
                }
                Err(f) => {
                    unusable = Some(word(&f));
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if held(&Home::new(&self.home).cycle_note(n, Note::Lock)) {
            log.push(format!(
                "WARN: the cycle for #{n} holds its lock but did not say so in {wait}s; taking it as started"
            ));
            return Ok(());
        }
        Err(match (unusable, unanswered) {
            (Some(w), _) => format!("the store could not say whether it started ({w})"),
            (None, Some(w)) => format!("the store was still {w} at the end of the {wait}s wait"),
            (None, None) => format!("it put no new attempt on record within {wait}s"),
        })
    }

    /// stop_unit: the issue's unit stopped and waited for.
    fn unit_stop(&mut self, n: u64) -> bool {
        let rc = match &self.host.stop_cmd {
            Some(cmd) => run_quiet(cmd, &[n.to_string()], None, Duration::from_secs(30)),
            None => run_quiet(
                &self.host.systemctl,
                &["--user".into(), "stop".into(), units::cycle(n)],
                None,
                Duration::from_secs(30),
            ),
        };
        rc == Some(0)
    }

    /// tehas_analytics: an event for the factory's analytics; a failure is
    /// a warning.
    pub fn analytics(&mut self, args: &[String], log: &mut Vec<String>) {
        let Some(bin) = self.host.analytics.clone() else {
            return;
        };
        let rc = run_quiet(&bin, args, None, self.host.analytics_wait);
        if rc != Some(0) {
            log.push(format!(
                "WARN analytics {}: exit {}",
                args.first().map_or("", String::as_str),
                rc.unwrap_or(124)
            ));
        }
    }
}
