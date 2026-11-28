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
use tehas_core::call::{run_full, GRACE};
use tehas_core::home::Home;
use tehas_core::raise::{EndAnswer, StartRow, Writer};
use tehas_core::verb::{End, Verb};
use tehas_core::{cycle_notes, time};
use tehas_ports::events::Dispatcher;
use tehas_ports::{
    Item, Mark, NoBlobs, Outcome, State, TicketKey, TicketState, Tickets, Write, Writes,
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
}

/// What the number is, as the tickets port answers for it. The factory works
/// on open issues only: a closed issue is never taken, and a pull request is
/// never taken, open, merged or closed. A number is never taken on a guess.
#[derive(Debug)]
enum Asked {
    /// Open, and whether a handoff left it for a person to answer.
    Open {
        restart: bool,
    },
    Closed,
    Pr,
    Unreadable,
    /// GitHub did not answer in its three tries; the last outcome's words.
    Failed(String),
}

/// Three tries of one question of GitHub: a call that only failed is tried
/// again rather than refusing a cycle that was already authorized. An answer
/// that cannot be read, and a number the port names a change, are decided at
/// once; a number GitHub has none of is asked again, as a failed call was.
const ASK_TRIES: u32 = 3;

/// The wait between the tries, TEHAS_CYCLE_RETRY_WAIT, 5 without it.
fn retry_wait() -> Duration {
    let wait: u64 = std::env::var("TEHAS_CYCLE_RETRY_WAIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    Duration::from_secs(wait)
}

/// What the number is: its digest through the tickets port. A number the
/// port knows as no ticket is asked of `what_is`, which tells a change from
/// a number GitHub has none of; the state of the issue and the mark a
/// handoff left come from the digest, never from a guess.
fn ask_number(tickets: &mut dyn Tickets, no: NonZeroU64, wait: Duration) -> Asked {
    let key = TicketKey::Number(no);
    let mut why = String::new();
    for try_ in 1..=ASK_TRIES {
        match tickets.several(std::slice::from_ref(&key)).remove(0).1 {
            Ok(digest) => {
                return match digest.state {
                    TicketState::Open => Asked::Open {
                        restart: digest.marks.contains(&Mark::State(State::NeedsPerson)),
                    },
                    TicketState::Closed(_) => Asked::Closed,
                };
            }
            Err(Outcome::NotFound) => match tickets.what_is(no) {
                Ok(Item::Change(_)) => return Asked::Pr,
                Ok(Item::Ticket(_)) => return Asked::Unreadable,
                Err(e) => why = e.line().to_string(),
            },
            Err(Outcome::Unread(_)) => return Asked::Unreadable,
            Err(e) => why = e.line().to_string(),
        }
        if try_ < ASK_TRIES {
            std::thread::sleep(wait);
        }
    }
    Asked::Failed(why)
}

/// The label a handoff left, taken off through the tickets port before the
/// runner starts: an issue a handoff left with needs-human-attention starts
/// again only on a person's answer, --restart tells the runner so, and the
/// cycle takes the label off before the runner starts. GitHub's 404 is the
/// label being off already, which the port answers as done; three tries, as
/// the ask.
fn clear_attention(writes: &mut dyn Writes, no: NonZeroU64, wait: Duration) -> Result<(), String> {
    let write = Write::Unmark {
        ticket: TicketKey::Number(no),
        mark: Mark::State(State::NeedsPerson),
    };
    let mut why = String::new();
    for try_ in 1..=ASK_TRIES {
        match writes.send(&write, &NoBlobs) {
            Ok(_) => return Ok(()),
            Err(e) => why = e.line().to_string(),
        }
        if try_ < ASK_TRIES {
            std::thread::sleep(wait);
        }
    }
    Err(why)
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
    let call = Verb::CycleStart {
        issue,
        rukas: rukas_commit(),
        by_hand: by_hand(),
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

/// One try at the question of the number, then TERM and a kill after GRACE:
/// a gh that never answers ends the try. Three tries and two waits end
/// within minutes, not at the unit's RuntimeMaxSec with the issue's lock
/// held.
const ASK_BOUND: Duration = Duration::from_secs(60);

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
    let mut handles = match (g.handles)(home, &repo, ASK_BOUND, GRACE) {
        Ok(h) => h,
        Err(e) => {
            log(&format!(
                "refuse #{n}: GitHub could not be asked what the number is: {}",
                e.line()
            ));
            end_refused(home, g.issue, &attempt, 65, events);
            return 65;
        }
    };
    let Some(no) = NonZeroU64::new(g.issue) else {
        log(&format!(
            "refuse #{n}: GitHub's answer for it could not be read"
        ));
        end_refused(home, g.issue, &attempt, 65, events);
        return 65;
    };
    let restart = match ask_number(&mut *handles.tickets, no, retry_wait()) {
        Asked::Open { restart } => restart,
        kind => {
            log(&match kind {
                Asked::Pr => {
                    format!("refuse #{n}: it is a pull request, not an issue the factory works on")
                }
                Asked::Closed => format!("refuse #{n}: the issue is closed"),
                Asked::Unreadable => format!("refuse #{n}: GitHub's answer for it could not be read"),
                Asked::Failed(why) => format!(
                    "refuse #{n}: GitHub could not be asked what the number is (3 tries, the last: {why})"
                ),
                Asked::Open { .. } => unreachable!("open returns above"),
            });
            end_refused(home, g.issue, &attempt, 65, events);
            return 65;
        }
    };
    let started = time::now();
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
        if let Err(why) = clear_attention(&mut *handles.writes, no, retry_wait()) {
            log(&format!(
                "WARN: #{n}: needs-human-attention could not be taken off before its restart (3 tries, the last: {why})"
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
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
    use tehas_ports::{Actor, Caller, CloseReason, Scope, Site, Writer};

    /// The tickets handle of a fake world, as the wiring hands it to the ask.
    fn tickets(world: &World) -> Box<dyn Tickets> {
        FakeSite::new(world)
            .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap()
    }

    fn writer(site: &impl Site) -> Box<dyn Writes> {
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("test"));
        Box::new(Writer {
            tickets: site.ticket_writes(&by, c).unwrap(),
            blueprints: site.blueprint_writes(&by, c).unwrap(),
            code_host: site.code_host_writes(&by, c).unwrap(),
        })
    }

    fn seven_open() -> World {
        World::new().ticket(7, |t| t.title("an issue"))
    }

    #[test]
    fn an_open_issue_is_open_and_a_closed_one_is_closed() {
        let no = NonZeroU64::new(7).unwrap();
        assert!(matches!(
            ask_number(&mut *tickets(&seven_open()), no, Duration::ZERO),
            Asked::Open { restart: false }
        ));
        let closed = World::new().ticket(7, |t| t.title("an issue").closed(CloseReason::Done));
        assert!(matches!(
            ask_number(&mut *tickets(&closed), no, Duration::ZERO),
            Asked::Closed
        ));
    }

    #[test]
    fn the_mark_a_handoff_leaves_is_the_restart() {
        let no = NonZeroU64::new(7).unwrap();
        let world = World::new().ticket(7, |t| {
            t.title("an issue").mark(Mark::State(State::NeedsPerson))
        });
        assert!(matches!(
            ask_number(&mut *tickets(&world), no, Duration::ZERO),
            Asked::Open { restart: true }
        ));
    }

    #[test]
    fn a_change_is_refused_as_a_change_at_the_first_try() {
        let no = NonZeroU64::new(9).unwrap();
        let world = World::new().change(9, "feature/x", |c| c);
        assert!(matches!(
            ask_number(&mut *tickets(&world), no, Duration::ZERO),
            Asked::Pr
        ));
    }

    #[test]
    fn an_answer_that_cannot_be_read_is_a_refusal_not_a_guess() {
        let no = NonZeroU64::new(7).unwrap();
        let site = Faulty::new(FakeSite::new(&seven_open()))
            .on(Op::Tickets(TicketsOp::Several), Fault::Malformed);
        let mut tickets = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        assert!(matches!(
            ask_number(&mut *tickets, no, Duration::ZERO),
            Asked::Unreadable
        ));
    }

    #[test]
    fn a_site_that_does_not_answer_is_three_tries_saying_the_last() {
        let no = NonZeroU64::new(7).unwrap();
        let site = Faulty::new(FakeSite::new(&seven_open()))
            .on(Op::Tickets(TicketsOp::Several), Fault::Unreachable);
        let mut tickets = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        match ask_number(&mut *tickets, no, Duration::ZERO) {
            Asked::Failed(why) => assert_eq!(why, "the site could not be reached"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_number_the_site_has_none_of_is_asked_again_as_a_failed_call_was() {
        let no = NonZeroU64::new(7).unwrap();
        match ask_number(&mut *tickets(&World::new()), no, Duration::ZERO) {
            Asked::Failed(why) => {
                assert_eq!(why, "not found, or not visible to this actor")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_label_off_of_a_restart_goes_through_the_port() {
        let no = NonZeroU64::new(7).unwrap();
        assert!(clear_attention(
            &mut *writer(&FakeSite::new(&seven_open())),
            no,
            Duration::ZERO
        )
        .is_ok());
        let site = Faulty::new(FakeSite::new(&seven_open()))
            .on(Op::Tickets(TicketsOp::Unmark), Fault::Unreachable);
        assert_eq!(
            clear_attention(&mut *writer(&site), no, Duration::ZERO).unwrap_err(),
            "the site could not be reached"
        );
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
