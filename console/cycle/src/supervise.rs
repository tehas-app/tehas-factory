//! `tehas-cycle cycle`: a cycle's start and its supervision. `console run` loads
//! the settings and execs this, so the unit's stop reaches it as the main
//! process. It takes the issue's lock first (src/main.rs) and hands it down
//! (src/lock.rs): every child inherits it, and a cycle killed outright keeps its
//! place until tehas work and the docker client are gone too.
//!
//! The start goes on record under the lock. The new attempt is what the
//! dispatcher waits for to know its unit came up, and a cycle that goes on to
//! refuse its number still came up. From the unit the start uses the approval
//! the dispatcher recorded; a run by hand is on record as one. A unit is never
//! taken for a run by hand: a start the store refuses runs nothing.
//!
//! A TERM, INT or HUP before tehas work starts ends this process. Once it runs
//! they are passed on as TERM, and the report is then made with one bounded try
//! for each call to GitHub. The report is made even if a stop arrives during it:
//! leaving tehas:running on the issue would park it for good.
//!
//! The report is `apply`, in this process. It goes by the settings of this
//! environment and loads none: instance.env may have changed during the cycle.
//! The start once on record raises `cycle.started`, and the end once on record
//! raises the events of its line (src/events.rs): the plugins' hooks are asked
//! on `change.offered` (src/hook.rs), and none is waited for. A start that
//! ended an open record as lost raises that end first, and a start refused
//! after it is on record raises its `cycle.ended` here: this process wrote
//! both lines.
//!
//! The --work program is tehas work, which runs the cycle on this host.

use crate::after::log;
use crate::apply;
use crate::host::{self, Start};
use crate::start::attempt_shaped;
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::num::NonZeroU64;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tehas_core::call::{gh_why, run_full, GRACE};
use tehas_core::home::Home;
use tehas_core::raise::{EndAnswer, StartRow, Writer};
use tehas_core::verb::{End, Verb};
use tehas_core::{cycle_notes, time};
use tehas_ports::events::Dispatcher;
use tehas_ports::{
    Blueprint, BlueprintNo, Depth, Got, Item, Mark, NoBlobs, Outcome, Passing, State, TicketKey,
    Write, Writes,
};

/// What tehasbot cycle gives this.
pub struct Given {
    pub issue: u64,
    /// tehas work: the program and the words before the issue's number.
    pub work: String,
    pub work_args: Vec<String>,
    pub status_cmd: String,
    pub status_args: Vec<String>,
    pub console: String,
    /// The handles the report's writes go through.
    pub handles: crate::apply::HandlesOf,
    /// The site's time of a merged change, for the raise of `change.merged`.
    pub merge_at: crate::apply::MergeAtOf,
    /// The operator's adapter serves the ports (src/main.rs).
    pub served: bool,
}

/// What a number is, as GitHub answers for it. The factory works on open issues
/// only: a closed issue is never taken, and a pull request is never taken, open,
/// merged or closed. A number is never taken on a guess.
#[derive(Debug, PartialEq, Eq)]
pub enum Number {
    Open,
    Pr,
    Closed,
    Unreadable,
}

/// The read of a number that is a blueprint takes none of its comments.
const CUT0: Depth = Depth::Cut { notes: 0 };

/// What a number is, from its blueprint read: a number that is no blueprint
/// is asked of the tickets port with `item`, which tells a pull request.
pub fn number(read: &Got<Blueprint>, item: impl FnOnce() -> Got<Item>) -> Number {
    match read {
        Ok(b) if b.open => Number::Open,
        Ok(_) => Number::Closed,
        Err(Outcome::NotFound) => match item() {
            Ok(Item::Change(_)) => Number::Pr,
            _ => Number::Unreadable,
        },
        Err(_) => Number::Unreadable,
    }
}

/// The label a handoff leaves for a person.
const ATTENTION: &str = "needs-human-attention";

/// An issue a handoff left with needs-human-attention starts again only on a
/// person's answer: --restart tells the runner so, and the cycle takes the
/// label off before the runner starts.
fn wants_restart(marks: &[Mark]) -> bool {
    marks.contains(&Mark::State(State::NeedsPerson))
}

/// The attempt of a start the store took after it timed out: one on record since
/// this one began, under this lock, is its own.
fn took_late(shown: &Value, began: i64) -> Option<String> {
    let c = shown.get("cycle").filter(|c| c.is_object())?;
    let open = matches!(c.get("ended_at"), None | Some(Value::Null));
    let since = c.get("started_at").and_then(Value::as_f64)? >= began as f64;
    let attempt = c.get("attempt")?.to_string();
    (open && since && attempt_shaped(&attempt)).then_some(attempt)
}

fn by_hand() -> bool {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    var("TEHAS_CYCLE_FROM") != "unit" && var("INVOCATION_ID").is_empty()
}

/// A read on the way to a start: long past any answer. The dispatcher waits
/// 300 seconds for the start on record, and the reads, the store and the tries
/// of GitHub all fit in that.
const READ_BOUND: Duration = Duration::from_secs(30);
/// Between the TERM and the KILL of such a read.
const READ_GRACE: Duration = Duration::from_secs(5);

fn strings(cmd: &[&str], rest: &[&str]) -> Vec<String> {
    cmd[1..].iter().chain(rest).map(|s| s.to_string()).collect()
}

/// The pi-rukas commit of the image a cycle started now runs.
fn rukas_commit() -> Option<String> {
    let image = std::env::var("PI_ENSEMBLE_IMAGE").unwrap_or_default();
    commit_of(&["docker"], &image, READ_BOUND)
}

/// The commit `cmd image inspect` says the image's label holds. A daemon that
/// does not answer in `bound` holds the start no longer: the start goes on
/// record without the commit.
fn commit_of(cmd: &[&str], image: &str, bound: Duration) -> Option<String> {
    let format =
        "{{index .Config.Labels \"tehas.rukas\"}}|{{index .Config.Labels \"tehas.rukas.images\"}}";
    let args = strings(cmd, &["image", "inspect", "--format", format, image]);
    let out = run_full(cmd[0], &args, None, bound, READ_GRACE, &[]);
    if !out.ok() {
        return None;
    }
    let commit = out.out.lines().next()?.split('|').next()?;
    let shaped = (7..=40).contains(&commit.len())
        && commit
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    shaped.then(|| commit.to_string())
}

/// The start on record, or the status to exit with.
fn start_on_record(home: &Path, issue: u64, events: &Dispatcher) -> Result<Value, i32> {
    let n = issue.to_string();
    // A person's approval starts a cycle only while the person it rests on
    // stands on the list the unit's environment holds now: the row's own
    // account, or for a derived row the root's, as gives.rs reads a base.
    // The store checks the proof, which it keeps; the list lives here, in
    // the settings. The store re-reads the newest unused row in its own
    // transaction, so the start names the row this check read: the row the
    // list was checked against is the row that starts.
    let hand = by_hand();
    let mut approval_at = None;
    if !hand {
        match host::store_try(home, 3, &Verb::ApprovalCurrent { issue }) {
            Ok(v) => {
                let row = &v["approval"];
                approval_at = row["at"].as_i64().map(|t| t.to_string());
                // The start always names the row checked here. With no row
                // the store would take whatever unused row it finds in its
                // own transaction, one whose account nothing checked.
                if approval_at.is_none() {
                    log(&format!(
                        "refuse #{n}: there is no approval on record to start on"
                    ));
                    return Err(77);
                }
                let list = std::env::var("TEHAS_ALLOWED_LABELERS").unwrap_or_default();
                let Some(root) = crate::gives::root(row, &v["rests_on"]) else {
                    log(&format!(
                        "refuse #{n}: the approval on record rests on no approval of a person"
                    ));
                    return Err(77);
                };
                // A row, or the root it rests on, whose proof is an approval
                // comment starts a cycle only while the instance has comment
                // approval on now, read as gives.rs reads it: a row recorded
                // while it was on is no approval once it is off.
                let comment_approval = tehas_core::settings::rules::switch(
                    &std::env::var("TEHAS_COMMENT_APPROVAL").unwrap_or_default(),
                )
                .unwrap_or(false);
                let comment =
                    |r: &Value| r["proof"].as_str() == Some(tehas_core::approval::PROOF_COMMENT);
                if (comment(row) || comment(root)) && !comment_approval {
                    log(&format!(
                        "refuse #{n}: the approval on record is a comment, and comment approval is off"
                    ));
                    return Err(77);
                }
                let by = root["by"].as_str().unwrap_or_default();
                if !crate::gives::stands(root["how"].as_str().unwrap_or_default(), by, &list) {
                    let whose = match std::ptr::eq(root, row) {
                        true => "is by",
                        false => "rests on one by",
                    };
                    log(&format!(
                        "refuse #{n}: the approval on record {whose} {by}, not on the list of accounts that may label"
                    ));
                    return Err(77);
                }
            }
            Err(r) => {
                log(&format!(
                    "refuse #{n}: the approval on record could not be read ({})",
                    r.word
                ));
                return Err(75);
            }
        }
    }
    let call = Verb::CycleStart {
        issue,
        rukas: rukas_commit(),
        by_hand: hand,
        approval_at,
    };
    // A busy store committed nothing, so the start is asked again. A store that
    // timed out may have committed it. It is then ended as refused and nothing
    // runs.
    let began = time::now();
    let mut failed = None;
    for attempt in 1..=3 {
        let said = match host::store_said(home, &call) {
            Ok(v) => return Ok(v),
            Err(s) => s,
        };
        let (rc, word) = (said.rc, said.word.clone());
        match (rc, word.as_str()) {
            (1, "busy") => {}
            (1, "timeout") => match host::store_try(home, 3, &Verb::CycleShow { issue }) {
                Err(r) => {
                    log(&format!("refuse #{n}: the state store did not answer the start in time, and whether it took it is not known ({}): {}", r.word, said.line));
                    return Err(75);
                }
                Ok(shown) => {
                    if let Some(took) = took_late(&shown, began) {
                        // On record, so started; its answer was lost, so a
                        // record it ended as lost raises nothing.
                        let start = shown.get("cycle").cloned().unwrap_or_default();
                        if let Some(p) = serde_json::from_value::<StartRow>(start)
                            .ok()
                            .as_ref()
                            .and_then(tehas_core::raise::started)
                        {
                            crate::events::raise(events, p);
                        }
                        let end = Verb::CycleEnd {
                            issue,
                            attempt: took.clone(),
                            end: End::Refused(75),
                        };
                        match host::store_try(home, 5, &end) {
                            Ok(v) => raise_short(home, &n, &took, &v.to_string(), events),
                            Err(r) => log(&format!("ERROR: the start of #{n} the store took late is not ended ({}): cycle-end {n} --attempt {took} --refused --rc 75", r.word)),
                        }
                        log(&format!(
                            "refuse #{n}: the state store took the start only after it timed out: {}",
                            said.line
                        ));
                        return Err(75);
                    }
                }
            },
            _ => {
                failed = Some(said);
                break;
            }
        }
        failed = Some(said);
        if attempt < 3 {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    match failed {
        Some(s) if s.rc == 1 && matches!(s.word.as_str(), "busy" | "timeout") => {
            log(&format!(
                "refuse #{n}: the state store did not take the start ({}): {}",
                s.word, s.line
            ));
            Err(75)
        }
        Some(s) if s.rc == 1 => {
            log(&format!(
                "refuse #{n}: the state store refused the start: {}",
                s.line
            ));
            Err(77)
        }
        Some(s) => {
            log(&format!(
                "ERROR: #{n}: the state store cannot be used: {}",
                s.line
            ));
            Err(78)
        }
        None => Err(78),
    }
}

/// The end of a line this process wrote with no report: raised when the
/// store's answer says this call wrote it.
fn raise_short(home: &Path, n: &str, attempt: &str, answer: &str, events: &Dispatcher) {
    let wrote = serde_json::from_str::<EndAnswer>(answer).is_ok_and(|a| !a.already);
    if let (true, Ok(issue), Ok(attempt)) = (wrote, n.parse(), attempt.parse()) {
        crate::events::raise_ended(events, home, issue, attempt, Writer::Short, &mut |_| None);
    }
}

/// A start that refuses its number ends its record, so the next start of the
/// issue is not one that replaces an open row, and its line of history keeps
/// the exit status the unit leaves. Its `cycle.ended` is raised here.
fn end_refused(home: &Path, issue: u64, attempt: &str, rc: u8, events: &Dispatcher) {
    let n = issue.to_string();
    let rc = rc.to_string();
    let end = Verb::CycleEnd {
        issue,
        attempt: attempt.to_string(),
        end: End::Refused(rc.parse().unwrap_or_default()),
    };
    match host::store_try(home, 5, &end) {
        Ok(v) => raise_short(home, &n, attempt, &v.to_string(), events),
        Err(r) => log(&format!(
            "ERROR: the refused start of #{n} is not on record ({}): cycle-end {n} --attempt {attempt} --refused --rc {rc}",
            r.word
        )),
    }
}

/// One try at the issue's answer, then TERM and a kill after GRACE: a gh that
/// never answers ends the try. Three tries and two waits end within minutes,
/// not at the unit's RuntimeMaxSec with the issue's lock held.
const ASK_BOUND: Duration = Duration::from_secs(60);

/// The wait between two tries of a call to GitHub, TEHAS_CYCLE_RETRY_WAIT.
fn retry_wait() -> Duration {
    let wait: u64 = std::env::var("TEHAS_CYCLE_RETRY_WAIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    Duration::from_secs(wait)
}

/// `read`'s answer, tried three times while the fault is the site's, `wait`
/// between: a read that only failed is tried again rather than refusing a
/// cycle that was already authorized. Err is the words of the last fault.
fn tried<T>(wait: Duration, read: &mut dyn FnMut() -> Got<T>) -> Result<Got<T>, String> {
    let mut why = String::new();
    for attempt in 1..=3 {
        match read() {
            Err(e) if e.sites_fault() => why = said(&e),
            got => return Ok(got),
        }
        if attempt < 3 {
            std::thread::sleep(wait);
        }
    }
    Err(why)
}

/// A fault in the ports' words, a time-out as the bound of a try.
fn said(e: &Outcome) -> String {
    match e {
        Outcome::Unavailable {
            why: Passing::Timeout,
            ..
        } => format!("no answer within {}s", ASK_BOUND.as_secs()),
        _ => e.line().to_string(),
    }
}

/// The attention label taken off before a restart: through the tickets
/// port's write handle in `writes` where the operator's adapter serves it,
/// else by `gh` on `repo`'s issue `key`. Three tries while the fault is the
/// site's. Not found says the label is off already, which is what this wants.
/// Err says how many tries and why.
fn attention_off(
    served: bool,
    writes: &mut dyn Writes,
    key: NonZeroU64,
    repo: &str,
    gh: &str,
    wait: Duration,
) -> Result<(), String> {
    let tries = |why| format!("3 tries, the last: {why}");
    if !served {
        return clear_attention(gh, repo, key, wait)
            .map(|_| ())
            .map_err(tries);
    }
    let off = Write::Unmark {
        ticket: TicketKey::Number(key),
        mark: Mark::State(State::NeedsPerson),
    };
    match tried(wait, &mut || writes.send(&off, &NoBlobs)).map_err(tries)? {
        Ok(_) | Err(Outcome::NotFound) => Ok(()),
        Err(e) => Err(format!("one try, the site refused it: {}", said(&e))),
    }
}

/// A 404 says the label is off already, which is what this wants.
fn clear_attention(gh: &str, repo: &str, n: NonZeroU64, wait: Duration) -> Result<String, String> {
    let args = [
        "api".to_string(),
        "-X".to_string(),
        "DELETE".to_string(),
        format!("repos/{repo}/issues/{n}/labels/{ATTENTION}"),
    ];
    ask(
        gh,
        &args,
        ASK_BOUND,
        wait,
        Some(tehas_core::forge::says_not_found),
    )
}

/// Three tries of `program`, each under `bound`, `wait` between them. A
/// failure whose error stream `done_if` accepts is taken as done.
fn ask(
    program: &str,
    args: &[String],
    bound: Duration,
    wait: Duration,
    done_if: Option<fn(&str) -> bool>,
) -> Result<String, String> {
    let mut why = String::new();
    for attempt in 1..=3 {
        let r = run_full(program, args, None, bound, GRACE, &[]);
        // A call stopped by a signal or killed at its bound proves nothing,
        // whatever its error stream holds (Q6 place 8).
        let exited = r.status.is_some_and(|c| (0..128).contains(&c));
        if r.ok() || done_if.is_some_and(|f| exited && f(&r.err)) {
            return Ok(r.out);
        }
        why = match r.status {
            None | Some(137) => format!("no answer within {}s", bound.as_secs()),
            Some(c) => format!("exit {c}{}", gh_why(&r.err)),
        };
        if attempt < 3 {
            std::thread::sleep(wait);
        }
    }
    Err(why)
}

fn exit_code(s: ExitStatus) -> i32 {
    s.code()
        .or_else(|| s.signal().map(|n| 128 + n))
        .unwrap_or(127)
}

fn term(pid: u32) {
    let _ = Command::new("kill")
        .args(["-TERM", "--", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// tehas work to its end, whatever signal comes: its exit status, and whether
/// one came. The signals are taken before it starts, so none falls between.
fn supervise(
    home: &Path,
    g: &Given,
    attempt: &str,
    restart: bool,
    stop: &AtomicBool,
) -> (i32, bool) {
    let log = home.join(format!("logs/dispatch-work-{}.log", g.issue));
    let out = OpenOptions::new().create(true).append(true).open(&log);
    let Ok(out) = out else {
        return (1, stop.load(Ordering::SeqCst));
    };
    let Ok(err) = out.try_clone() else {
        return (1, stop.load(Ordering::SeqCst));
    };
    let mut work = Command::new(&g.work);
    work.args(&g.work_args).arg(g.issue.to_string());
    if restart {
        work.arg("--restart");
    }
    let child = work
        .env("TEHAS_CYCLE_ATTEMPT", attempt)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn();
    let Ok(mut child) = child else {
        return (127, stop.load(Ordering::SeqCst));
    };
    let mut signalled = false;
    loop {
        if stop.swap(false, Ordering::SeqCst) {
            signalled = true;
            term(child.id());
        }
        match child.try_wait() {
            Ok(Some(s)) => return (exit_code(s), signalled || stop.load(Ordering::SeqCst)),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return (127, signalled),
        }
    }
}

/// A cycle's start, its supervision and its report, and their events raised
/// on `events`. Its exit status.
pub fn run(home: &Path, g: &Given, events: &Dispatcher) -> i32 {
    let n = g.issue.to_string();
    let answer = match start_on_record(home, g.issue, events) {
        Ok(a) => a,
        Err(rc) => return rc,
    };
    let text = |k: &str| {
        answer
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let attempt = answer
        .get("attempt")
        .map_or(String::new(), Value::to_string);
    if !attempt_shaped(&attempt) {
        log(&format!(
            "ERROR: #{n}: the state store answered the start with no attempt"
        ));
        return 78;
    }
    let start: Option<StartRow> = serde_json::from_value(answer.clone()).ok();
    // The record this start ended as lost: its line is this start's.
    if let Some(lost) = start.as_ref().and_then(|s| s.replaced) {
        crate::events::raise_ended(events, home, g.issue, lost, Writer::Short, &mut |_| None);
    }
    match start.as_ref().and_then(tehas_core::raise::started) {
        Some(p) => crate::events::raise(events, p),
        None => log(&format!(
            "WARN: #{n}: the start on record could not be read, so it raises no event"
        )),
    }
    let approval_at = match answer.get("approval_at") {
        Some(Value::Number(x)) => x.to_string(),
        _ => String::new(),
    };
    let repo = std::env::var("TEHAS_REPO").unwrap_or_default();
    let refuse = |why: String| {
        log(&why);
        end_refused(home, g.issue, &attempt, 65, events);
        65
    };
    let (Some(no), Some(key)) = (BlueprintNo::new(g.issue), NonZeroU64::new(g.issue)) else {
        return refuse(format!(
            "refuse #{n}: GitHub's answer for it could not be read"
        ));
    };
    let unasked = |why: String| {
        refuse(format!(
            "refuse #{n}: GitHub could not be asked what the number is ({why})"
        ))
    };
    let mut h = match (g.handles)(home, &repo, ASK_BOUND, GRACE) {
        Ok(h) => h,
        Err(e) => return unasked(said(&e)),
    };
    let read = match tried(retry_wait(), &mut || h.blueprints.blueprint(no, CUT0)) {
        Ok(read) => read,
        Err(why) => return unasked(format!("3 tries, the last: {why}")),
    };
    match number(&read, || h.tickets.what_is(key)) {
        Number::Open => {}
        kind => {
            return refuse(match kind {
                Number::Pr => {
                    format!("refuse #{n}: it is a pull request, not an issue the factory works on")
                }
                Number::Closed => format!("refuse #{n}: the issue is closed"),
                _ => format!("refuse #{n}: GitHub's answer for it could not be read"),
            });
        }
    }
    let ticket = TicketKey::Number(key);
    let marks = match tried(retry_wait(), &mut || h.tickets.ticket(&ticket, CUT0, None)) {
        Ok(Ok(t)) => t.digest.marks,
        Ok(Err(e)) => {
            return refuse(format!(
                "refuse #{n}: GitHub's answer for its labels could not be read ({})",
                said(&e)
            ))
        }
        Err(why) => {
            return refuse(format!(
                "refuse #{n}: GitHub could not be asked for its labels (3 tries, the last: {why})"
            ))
        }
    };
    let started = time::now();
    let restart = wants_restart(&marks);
    // The attention label comes off only on a start that answered it: one
    // whose decision saw it on a list read whole, one made by hand, or a
    // park retry. The answer, the reply, the outage retry and the refresh
    // read the hold when they decided to start, and the outage retry and
    // the refresh continue a cycle already granted: the check covers new
    // starts only. One found only here is a hold this start did not answer
    // (N4).
    let how = text("how");
    let answered = answer.get("attention") == Some(&Value::Bool(true))
        || how == "hand"
        || matches!(
            how.as_str(),
            "answer" | "reply" | "outage-retry" | "refresh"
        );
    if restart && !answered {
        log(&format!(
            "refuse #{n}: {ATTENTION} is on it, and the decision that started it did not see it there: a person answers it, then approves again"
        ));
        end_refused(home, g.issue, &attempt, 65, events);
        return 65;
    }
    let at = Home::new(home);
    // The notes of an earlier cycle, killed outright before it could report. A
    // freeze left by one would pause this cycle the moment it starts.
    for note in cycle_notes::started() {
        let _ = fs::remove_file(at.cycle_note(g.issue, note));
    }
    // The driver's record of the cycle before this one, had it kept one. Its
    // one reader was that cycle's run of the analytics, and a start comes here
    // however that cycle ended - reported, stopped, or killed outright - so
    // this is where the note goes. Left behind it would be read as this
    // cycle's own steps, the analytics read the file by its issue alone, and
    // it would hold the place this cycle's copy needs.
    let _ = fs::remove_file(at.cycle_note(g.issue, cycle_notes::Note::LeanState));
    let stop = Arc::new(AtomicBool::new(false));
    for sig in [
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGHUP,
    ] {
        if signal_hook::flag::register(sig, Arc::clone(&stop)).is_err() {
            log(&format!("ERROR: #{n}: cannot listen for signal {sig}"));
            end_refused(home, g.issue, &attempt, 78, events);
            return 78;
        }
    }
    // The container cannot take the label off: the relay refuses a label
    // change. Left on, the report would park a pull request that waits only
    // for a merge.
    if restart {
        let off = attention_off(g.served, &mut *h.writes, key, &repo, "gh", retry_wait());
        if let Err(why) = off {
            log(&format!(
                "WARN: #{n}: needs-human-attention could not be taken off before its restart ({why})"
            ));
        }
    }
    let (rc, signalled) = supervise(home, g, &attempt, restart, &stop);
    let start = Start {
        issue: g.issue,
        attempt: attempt.parse().unwrap_or(0),
        rc: i64::from(rc),
        started,
        signalled,
        by: text("started_by"),
        how: text("how"),
        approval_at,
        requeued: answer.get("requeued") == Some(&Value::Bool(true)),
        now: None,
        console: g.console.clone(),
        status_cmd: g.status_cmd.clone(),
        status_args: g.status_args.clone(),
    };
    let reported = apply::reported(home, &start, g.handles);
    let attempt = u32::try_from(start.attempt).unwrap_or(0);
    // The merged change's site time is asked of the code-host port once, for
    // the merged line of this report, never per poll.
    let mut site_at = (g.merge_at)(home);
    crate::events::raise_ended(events, home, g.issue, attempt, Writer::Report, &mut site_at);
    reported.rc
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Instant;
    use tehas_core::testdir::TestDir;

    fn sh(script: &str) -> Vec<String> {
        vec!["-c".to_string(), script.to_string()]
    }

    /// The words real gh writes when a label is not there; the tests below
    /// answer with them, kept in one place.
    const GH_NOT_FOUND_WORDS: &str = "gh: Not Found (HTTP 404)";

    /// A restart takes needs-human-attention off through the tickets port
    /// where the operator's adapter serves it, and runs no gh: a ticket
    /// whose mark is gone, or that the site no longer finds, is done. A
    /// fault of the site is tried three times and said. On the built-in
    /// path the gh runs as before.
    #[test]
    fn a_served_restart_unmarks_needs_person_through_the_port() {
        use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
        use tehas_ports::{Actor, Caller, Scope, Site};
        let d = TestDir::new("supervise-unmark");
        let log = d.join("gh.log");
        let gh =
            tehas_core::testing::stub_gh(&d, format!("echo \"$*\" >>'{}'\nexit 1", log.display()))
                .unwrap();
        let gh = gh.to_string_lossy().into_owned();
        let key = NonZeroU64::new(7).unwrap();
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("cycle"));
        let writer = |site: &dyn Site| tehas_ports::Writer {
            tickets: site.ticket_writes(&by, c).unwrap(),
            blueprints: site.blueprint_writes(&by, c).unwrap(),
            code_host: site.code_host_writes(&by, c).unwrap(),
        };
        let needs = Mark::State(State::NeedsPerson);
        let w = tehas_ports::fake::World::new().ticket(7, |t| t.mark(needs.clone()));
        let site = FakeSite::new(&w);
        let off = attention_off(
            true,
            &mut writer(&site),
            key,
            "acme/widget",
            &gh,
            Duration::ZERO,
        );
        assert_eq!(off, Ok(()));
        let marks = site
            .tickets(&by, c)
            .unwrap()
            .ticket(&TicketKey::Number(key), CUT0, None)
            .unwrap()
            .digest
            .marks;
        assert!(!marks.contains(&needs), "{marks:?}");
        // Already off, and a ticket the site does not find: done.
        let off = attention_off(
            true,
            &mut writer(&site),
            key,
            "acme/widget",
            &gh,
            Duration::ZERO,
        );
        assert_eq!(off, Ok(()));
        let none = FakeSite::new(&tehas_ports::fake::World::new());
        let off = attention_off(
            true,
            &mut writer(&none),
            key,
            "acme/widget",
            &gh,
            Duration::ZERO,
        );
        assert_eq!(off, Ok(()));
        assert!(
            !log.exists(),
            "gh ran: {}",
            fs::read_to_string(&log).unwrap()
        );
        // A site that never answers: three tries, then the fault in words.
        let down =
            Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::Unmark), Fault::Timeout);
        let off = attention_off(
            true,
            &mut writer(&down),
            key,
            "acme/widget",
            &gh,
            Duration::ZERO,
        );
        assert!(off.is_err(), "{off:?}");
        assert_eq!(down.requests(), 3);
        // The built-in path asks gh, as before.
        let off = attention_off(
            false,
            &mut writer(&site),
            key,
            "acme/widget",
            &gh,
            Duration::ZERO,
        );
        assert!(off.is_err());
        let asked = fs::read_to_string(&log).unwrap();
        for word in ["api -X DELETE", "acme/widget", ATTENTION] {
            assert!(asked.contains(word), "{word}: {asked}");
        }
    }

    /// A served unmark the site refuses is one try, said as that, and never
    /// falls back to gh; a fault of the site is tried three times.
    #[test]
    fn a_served_unmark_the_port_refuses_is_one_try_and_runs_no_gh() {
        use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
        use tehas_ports::{Actor, Caller, Refusal, Scope, Site};
        let d = TestDir::new("supervise-unmark-refused");
        let log = d.join("gh.log");
        let gh =
            tehas_core::testing::stub_gh(&d, format!("echo \"$*\" >>'{}'\nexit 1", log.display()))
                .unwrap();
        let gh = gh.to_string_lossy().into_owned();
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("cycle"));
        let needs = Mark::State(State::NeedsPerson);
        let w = tehas_ports::fake::World::new().ticket(7, |t| t.mark(needs.clone()));
        let refused = Fault::Refused(Refusal::Unsupported);
        for (fault, tries) in [(refused, 1), (Fault::Server { applied: false }, 3)] {
            let site = Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::Unmark), fault);
            let mut writer = tehas_ports::Writer {
                tickets: site.ticket_writes(&by, c).unwrap(),
                blueprints: site.blueprint_writes(&by, c).unwrap(),
                code_host: site.code_host_writes(&by, c).unwrap(),
            };
            let key = NonZeroU64::new(7).unwrap();
            let off = attention_off(true, &mut writer, key, "acme/widget", &gh, Duration::ZERO);
            let why = off.expect_err("the mark stays");
            assert_eq!(site.requests(), tries, "{fault:?}");
            assert_eq!(why.starts_with("3 tries"), tries == 3, "{why}");
            assert!(!log.exists(), "{fault:?}: gh ran");
        }
    }

    #[test]
    fn a_call_that_never_answers_ends_at_its_bound() {
        let began = std::time::Instant::now();
        let got = ask(
            "sh",
            &sh("exec sleep 30"),
            Duration::from_secs(1),
            Duration::ZERO,
            None,
        );
        assert_eq!(got, Err("no answer within 1s".to_string()));
        assert!(
            began.elapsed() < Duration::from_secs(15),
            "{:?}",
            began.elapsed()
        );
    }

    #[test]
    fn a_failed_call_says_how_it_failed() {
        let got = ask(
            "sh",
            &sh("echo 'HTTP 502: Bad Gateway' >&2; exit 1"),
            Duration::from_secs(10),
            Duration::ZERO,
            None,
        );
        assert_eq!(got, Err("exit 1: HTTP 502".to_string()));
        let got = ask(
            "sh",
            &sh("printf '{}'"),
            Duration::from_secs(10),
            Duration::ZERO,
            None,
        );
        assert_eq!(got, Ok("{}".to_string()));
    }

    /// Q6 place 8: a removal killed by a signal is no removal done, though
    /// its error stream says what `says_not_found` accepts, in the words
    /// real gh writes: each try is made, and it fails.
    #[test]
    fn a_killed_call_that_says_not_found_is_not_done() {
        for signal in ["KILL", "TERM"] {
            let d = TestDir::new("supervise-ask-killed");
            let calls = d.join("calls");
            let script = stand_in(
                &d,
                &format!(
                    "echo x >>'{}'\necho '{words}' >&2\nkill -{signal} $$\n",
                    calls.display(),
                    words = GH_NOT_FOUND_WORDS
                ),
            );
            let args = strings(&["sh", &script], &["api"]);
            let got = ask(
                "sh",
                &args,
                ASK_BOUND,
                Duration::ZERO,
                Some(tehas_core::forge::says_not_found),
            );
            assert!(got.is_err(), "{signal}: {got:?}");
            assert_eq!(fs::read_to_string(&calls).unwrap(), "x\nx\nx\n", "{signal}");
        }
    }

    #[test]
    fn a_failure_that_says_it_is_done_is_done_at_the_first_try() {
        let d = TestDir::new("supervise-ask-gone");
        let calls = d.join("calls");
        let script = stand_in(
            &d,
            &format!(
                "echo x >>'{}'\necho '{words}' >&2\nexit 1\n",
                calls.display(),
                words = GH_NOT_FOUND_WORDS
            ),
        );
        let args = strings(&["sh", &script], &["api"]);
        let got = ask(
            "sh",
            &args,
            ASK_BOUND,
            Duration::ZERO,
            Some(tehas_core::forge::says_not_found),
        );
        assert!(got.is_ok(), "{got:?}");
        assert_eq!(fs::read_to_string(&calls).unwrap(), "x\n");
        let got = ask("sh", &args, ASK_BOUND, Duration::ZERO, None);
        assert_eq!(got, Err("exit 1: HTTP 404".to_string()));
    }

    /// The words inside another reason are no 404: the label may still be
    /// on, so the removal is not done and each try is made. The one reading
    /// of a 404, `says_not_found`, decides, not the presence of the words.
    #[test]
    fn a_failure_that_mentions_not_found_in_a_sentence_is_not_done() {
        let d = TestDir::new("supervise-ask-not-found-word");
        let calls = d.join("calls");
        let script = stand_in(
            &d,
            &format!(
                "echo x >>'{}'\necho 'gh: could not reach the api; it said Not Found' >&2\nexit 1\n",
                calls.display()
            ),
        );
        let args = strings(&["sh", &script], &["api"]);
        let got = ask(
            "sh",
            &args,
            ASK_BOUND,
            Duration::ZERO,
            Some(tehas_core::forge::says_not_found),
        );
        assert!(got.is_err(), "{got:?}");
        assert_eq!(fs::read_to_string(&calls).unwrap(), "x\nx\nx\n");
    }

    /// The site of #7, open or closed, or #7 a pull request.
    fn number_of(w: &tehas_ports::fake::World) -> Number {
        use tehas_ports::{Actor, Caller, Scope, Site};
        let site = tehas_ports::fake::FakeSite::new(w);
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("cycle"));
        let read = site
            .blueprints(&by, c)
            .unwrap()
            .blueprint(BlueprintNo::new(7).unwrap(), CUT0);
        number(&read, || {
            site.tickets(&by, c)
                .unwrap()
                .what_is(NonZeroU64::new(7).unwrap())
        })
    }

    #[test]
    fn a_number_is_what_github_answers_for_it() {
        use tehas_ports::fake::World;
        use tehas_ports::{CloseReason, Unread};
        let open = World::new().ticket(7, |t| t);
        assert_eq!(number_of(&open), Number::Open);
        let closed = World::new().ticket(7, |t| t.closed(CloseReason::Done));
        assert_eq!(number_of(&closed), Number::Closed);
        assert_eq!(
            number_of(&World::new().change(7, "feature/x", |c| c)),
            Number::Pr
        );
        assert_eq!(number_of(&World::new()), Number::Unreadable);
        let unread = Err(Outcome::Unread(Unread::Malformed));
        assert_eq!(number(&unread, || unreachable!()), Number::Unreadable);
    }

    #[test]
    fn a_restart_is_a_mark_of_the_issue() {
        use tehas_ports::{Mark, State};
        let attention = Mark::State(State::NeedsPerson);
        assert!(wants_restart(&[Mark::State(State::Running), attention]));
        assert!(!wants_restart(&[Mark::State(State::Running)]));
        assert!(!wants_restart(&[]));
    }

    #[test]
    fn the_number_is_asked_three_times_on_a_sites_fault_and_once_on_its_answer() {
        use tehas_ports::{Passing, Refusal, Sent};
        let fault = |why| Outcome::Unavailable {
            why,
            sent: Sent::No,
        };
        let mut asked = 0;
        let got: Result<Got<u8>, String> = tried(Duration::ZERO, &mut || {
            asked += 1;
            if asked < 3 {
                Err(fault(Passing::Timeout))
            } else {
                Ok(7)
            }
        });
        assert_eq!((got, asked), (Ok(Ok(7)), 3));
        let mut asked = 0;
        let got = tried(Duration::ZERO, &mut || {
            asked += 1;
            Err::<u8, _>(fault(Passing::Timeout))
        });
        assert_eq!((got, asked), (Err("no answer within 60s".to_string()), 3));
        let got = tried(Duration::ZERO, &mut || Err::<u8, _>(fault(Passing::Server)));
        assert_eq!(got, Err(fault(Passing::Server).line().to_string()));
        let mut asked = 0;
        let refused = Outcome::Refused(Refusal::Invalid);
        let got = tried(Duration::ZERO, &mut || {
            asked += 1;
            Err::<u8, _>(refused.clone())
        });
        assert_eq!((got, asked), (Ok(Err(refused)), 1));
    }

    /// A stand-in for docker or gh: `sh <script>`, so no test runs a file it
    /// has just written.
    fn stand_in(d: &TestDir, body: &str) -> String {
        let p = d.join("stand-in.sh");
        fs::write(&p, body).unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn a_daemon_that_does_not_answer_holds_the_start_no_longer_than_its_bound() {
        let d = TestDir::new("supervise-inspect-hangs");
        let script = stand_in(&d, "exec sleep 30\n");
        let began = Instant::now();
        let got = commit_of(&["sh", &script], "img", Duration::from_secs(1));
        assert_eq!(got, None);
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{:?}",
            began.elapsed()
        );
    }

    #[test]
    fn the_commit_is_the_label_docker_answers() {
        let d = TestDir::new("supervise-inspect");
        let script = stand_in(
            &d,
            "[ \"$1 $2 $5\" = 'image inspect img' ] || exit 1\necho 'abcdef1|x'\n",
        );
        assert_eq!(
            commit_of(&["sh", &script], "img", READ_BOUND).as_deref(),
            Some("abcdef1")
        );
        let script = stand_in(&d, "echo 'not-a-commit|x'\n");
        assert_eq!(commit_of(&["sh", &script], "img", READ_BOUND), None);
    }

    #[test]
    fn a_github_that_does_not_answer_is_three_bounded_tries() {
        let d = TestDir::new("supervise-ask-hangs");
        let calls = d.join("calls");
        let script = stand_in(
            &d,
            &format!("echo \"$*\" >>'{}'\nexec sleep 30\n", calls.display()),
        );
        let began = Instant::now();
        let got = ask(
            "sh",
            &strings(&["sh", &script], &["api", "repos/acme/widget/issues/7"]),
            Duration::from_secs(1),
            Duration::ZERO,
            None,
        );
        assert_eq!(got, Err("no answer within 1s".to_string()));
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(
            fs::read_to_string(&calls).unwrap(),
            "api repos/acme/widget/issues/7\n".repeat(3)
        );
    }

    #[test]
    fn a_github_that_answers_late_in_its_tries_is_heard() {
        let d = TestDir::new("supervise-ask");
        let count = d.join("count");
        let script = stand_in(
            &d,
            &format!(
                "echo x >>'{c}'\n[ \"$(wc -l <'{c}')\" -ge 3 ] || exit 1\necho '{{\"state\":\"open\"}}'\n",
                c = count.display()
            ),
        );
        let got = ask(
            "sh",
            &strings(&["sh", &script], &["api", "repos/acme/widget/issues/7"]),
            ASK_BOUND,
            Duration::ZERO,
            None,
        );
        assert_eq!(got.unwrap().trim(), r#"{"state":"open"}"#);
    }

    #[test]
    fn a_late_start_is_an_open_row_since_this_start_began() {
        let row = |at: i64, ended: Value, attempt: Value| json!({"cycle": {"attempt": attempt, "started_at": at, "ended_at": ended}});
        assert_eq!(
            took_late(&row(100, Value::Null, json!(4)), 100).as_deref(),
            Some("4")
        );
        assert_eq!(took_late(&row(99, Value::Null, json!(4)), 100), None);
        assert_eq!(took_late(&row(100, json!(101), json!(4)), 100), None);
        assert_eq!(took_late(&row(100, Value::Null, json!(0)), 100), None);
        assert_eq!(took_late(&row(100, Value::Null, json!("4")), 100), None);
        assert_eq!(took_late(&json!({"cycle": null}), 100), None);
        assert_eq!(took_late(&json!({}), 100), None);
    }
}
