//! A cycle's report applied: the writes of `report`, in its order, with the
//! tries and bounds the bash report had. Every write to GitHub goes through the
//! action journal, and each try is a row of its own. A comment the journal
//! cannot record is made with no row, as nothing says it later; a label or an
//! edit is not made then, for it could land over what comes after it. The
//! next poll puts the labels right by the end on record, as long as
//! tehas:running is on, so a park takes that one off last. Then the end on the
//! cycle's record, 5 tries, and what follows it. Run by `supervise` after tehas
//! work, with the cycle's lock held; a signal then is a flag nobody reads.

use crate::after::{self, log};
use crate::end_failed::Failure;
use crate::facts::Facts;
use crate::host::{self, Start};
use crate::last_attempt;
use crate::loose::Field;
use crate::report::{report, Action, Ask, Park, Report};
use serde_json::Value;
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tehas_core::call::{store_try, SITE_BOUND};
use tehas_core::cycle_notes::Note;
use tehas_core::end_fault;
use tehas_core::home::Home;
use tehas_core::issue_folders::{self, Folders, Ground, Kept, Right, Wait, Went};
use tehas_core::journal::settle::{self as rules, Settles, Told};
use tehas_core::journal::{undoable, Found, Journal, Journaled, RowId, HELD};
use tehas_core::owed::{self, Owed};
use tehas_core::question::is_handoff_marker;
use tehas_core::sandbox::DOCKER;
use tehas_core::verb::Verb;
use tehas_ports::{
    At, Blobs, Bound, ChangeNo, Depth, Mark, NoBlobs, Outcome, Receipt, Refusal, Sent as Passed,
    State, TicketKey, Write, Writes,
};

/// The comment a park posts when its question's label could not be added.
pub const BOXES: &str = "A reply to the choices above does nothing: the label `tehas:question` could not be added (run `tehas labels` on the host). To retry, apply `tehas:ready`.";

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// Seconds of a call to GitHub in the report of a stopped cycle.
const STOP_GH_WAIT: u64 = 20;

/// The bounds of the report's calls to GitHub. After a stop every call is one
/// bounded try: the report ignores TERM, so the bound alone ends it.
#[derive(Clone, Copy)]
struct Gh<'a> {
    tries: u32,
    retry_wait: Duration,
    bound: Duration,
    again: Again<'a>,
}

/// Makes the handles again for each call, where the bound is a call's own: a
/// view of the site has one deadline for every call made through it.
pub type Again<'a> = Option<&'a dyn Fn() -> tehas_ports::Got<Handles>>;

impl Gh<'_> {
    /// The handles of the next call, with the whole of its bound. None keeps
    /// the ones there are.
    fn fresh(&self) -> Option<Handles> {
        self.again.and_then(|make| make().ok())
    }

    fn of(signalled: bool) -> Gh<'static> {
        let wait = env("TEHAS_CYCLE_RETRY_WAIT").parse().unwrap_or(5);
        if !signalled {
            return Gh {
                tries: 3,
                retry_wait: Duration::from_secs(wait),
                bound: SITE_BOUND,
                again: None,
            };
        }
        Gh {
            tries: 1,
            retry_wait: Duration::ZERO,
            bound: Duration::from_secs(stop_wait()),
            again: None,
        }
    }
}

/// The most a whole report waits until a read can tell of its lost writes. The
/// cycle's lock is held and its end not on record in that time.
const SETTLE_WAIT: Duration = Duration::from_secs(120);

/// The clock a report waits by.
pub trait Clock {
    fn now(&self) -> i64;
    fn sleep(&self, d: Duration);
}

/// The host's.
pub struct HostClock;

impl Clock for HostClock {
    fn now(&self) -> i64 {
        tehas_core::time::now()
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// How a report waits for the settle time of a write whose answer was lost.
#[derive(Clone, Copy)]
pub struct Settling<'a> {
    /// The site's settle time in seconds.
    pub seconds: u64,
    /// The most the report still waits. A wait it does not cover is not
    /// begun: the row is left to the poll.
    pub most: Duration,
    /// Set by a stop, which ends a wait.
    pub stop: Option<&'a AtomicBool>,
    pub clock: &'a dyn Clock,
}

impl<'a> Settling<'a> {
    /// A report's on this host: one of a stopped cycle waits for nothing.
    fn of(signalled: bool, stop: Option<&'a AtomicBool>) -> Settling<'a> {
        Settling {
            seconds: tehas_core::sandbox::settle_seconds(),
            most: if signalled {
                Duration::ZERO
            } else {
                SETTLE_WAIT
            },
            stop,
            clock: &HostClock,
        }
    }

    fn stopped(&self) -> bool {
        self.stop.is_some_and(|s| s.load(Ordering::Relaxed))
    }

    /// Waits until the second `until`: false when that is more than is left,
    /// or a stop came.
    fn wait_until(&mut self, n: u64, until: i64) -> bool {
        let need = until.saturating_sub(self.clock.now());
        let mut left = Duration::from_secs(u64::try_from(need).unwrap_or(0));
        if left > self.most || self.stopped() {
            return false;
        }
        log(&format!(
            "a write to #{n} got no answer: waiting {} s until a read can tell whether it was made",
            left.as_secs()
        ));
        while !left.is_zero() {
            let step = left.min(Duration::from_secs(1));
            self.clock.sleep(step);
            left -= step;
            self.most -= step;
            if self.stopped() {
                return false;
            }
        }
        true
    }
}

/// What the next call of a stopped cycle's report is given, `spent` after the
/// first began: its own bound, until they took four of it together. One after
/// that is still made, with two seconds at most.
fn stopped_left(bound: Duration, spent: Duration) -> Duration {
    let least = Duration::from_secs(2);
    bound.min((bound * 4).saturating_sub(spent).max(least))
}

/// The most the calls of a stopped cycle's report take at the default bound,
/// each of the seven a refresh has hanging: the second begun and the two a
/// caller waits for the host's word beside what it is given.
#[cfg(test)]
pub(crate) fn stopped_worst() -> Duration {
    let mut spent = Duration::ZERO;
    for _ in 0..7 {
        spent += stopped_left(Duration::from_secs(STOP_GH_WAIT), spent) + Duration::from_secs(3);
    }
    spent
}

/// TEHAS_CYCLE_STOP_GH_WAIT, 20 when it is no number of one to four digits.
fn stop_wait() -> u64 {
    let v = env("TEHAS_CYCLE_STOP_GH_WAIT");
    let digits =
        (1..=4).contains(&v.len()) && !v.starts_with('0') && v.bytes().all(|b| b.is_ascii_digit());
    if digits {
        v.parse().unwrap_or(STOP_GH_WAIT)
    } else {
        STOP_GH_WAIT
    }
}

/// The report's questions of the issue and its branch, asked through the
/// ports with the report's tries.
struct Tried<'a> {
    issue: u64,
    gh: Gh<'a>,
    /// The handle the branch's changes are read through: None when the
    /// wiring made none, and the list is then unread.
    code_host: Option<&'a mut dyn tehas_ports::CodeHost>,
    /// The handles the issue's marks and its text are read through: None
    /// when the wiring made none, and the issue is then unread.
    tickets: Option<&'a mut dyn tehas_ports::Tickets>,
    blueprints: Option<&'a mut dyn tehas_ports::Blueprints>,
}

/// What the post of a park question came to.
enum Posted {
    Id(String),
    /// Posted, with an id the store cannot keep: a number under 2^53 is
    /// what it takes.
    Unnumbered,
    /// GitHub may have taken it (#1754).
    Maybe,
    No,
}

/// Whether the store keeps `id` as a comment's: digits, no leading zero,
/// under 2^53, as its comment_id reads them.
fn numbered(id: &str) -> bool {
    (1..=16).contains(&id.len())
        && !id.starts_with('0')
        && id.bytes().all(|b| b.is_ascii_digit())
        && id.parse::<u64>().is_ok_and(|n| n < 1 << 53)
}

/// A write GitHub may have taken and no read could settle: not sent again.
/// `alone`: it went with no row, the store being down.
fn maybe_made(n: u64, why: &str, alone: bool) {
    let then = match alone {
        true => "the state store was down, so it was sent without a record: it is not sent again, and no poll looks for it",
        false => "no read could tell, so it is not sent again, and the next poll reads it",
    };
    log(&format!(
        "WARN: a write on #{n} may have been made{why}; {then}"
    ));
}

/// Whether `body` carries the handoff of pi-rukas for `issue`: its first line
/// is the marker, and the marker of this issue alone. Every body tehas posts
/// with the marker puts it on the first line (`marker_line`, `q_render`), so a
/// real handoff counts; a body that only quotes a marker, or names another
/// issue, does not.
fn carries_handoff(body: &str, issue: u64) -> bool {
    body.lines()
        .next()
        .is_some_and(|l| is_handoff_marker(l, issue))
}

impl Ask for Tried<'_> {
    /// The handle's own changes from `branch` of the repository, in every
    /// state, read whole. A list the site cuts, or one no try answered, is
    /// no list. A failed read is tried again as the report's calls are; a cut
    /// one is not.
    fn prs(&mut self, branch: &str) -> Option<Vec<Value>> {
        use tehas_ports::{Author, ChangeFilter, ChangeState, ChangeStates, Unread};
        let filter = ChangeFilter {
            states: ChangeStates::All,
            author: Some(Author::Me),
            head: Some(tehas_ports::Branch::new(branch).ok()?),
            ..Default::default()
        };
        let mut fresh = self.gh.fresh();
        let h: &mut dyn tehas_ports::CodeHost = match &mut fresh {
            Some(h) => h.code_host.as_mut(),
            None => self.code_host.as_deref_mut()?,
        };
        let (tries, wait) = (self.gh.tries, self.gh.retry_wait);
        let own = tehas_core::own_changes::in_parts(
            &filter,
            tehas_ports::ALL_MAX,
            |d| !d.from_fork,
            |filter, bound| {
                let mut t = 1;
                loop {
                    match h.changes(filter, bound) {
                        Err(Outcome::Unread(Unread::Cut)) => {
                            return Err(Outcome::Unread(Unread::Cut))
                        }
                        Err(_) if t < tries => std::thread::sleep(wait),
                        got => return got,
                    }
                    t += 1;
                }
            },
        )
        .ok()?;
        let list = own.into_iter().map(|d| {
            let state = match d.state {
                ChangeState::Open => "OPEN",
                ChangeState::Merged { .. } => "MERGED",
                ChangeState::Closed { .. } => "CLOSED",
            };
            let created = tehas_core::time::iso(d.created.secs());
            let (body, head) = (d.body.unwrap_or_default(), d.head.as_str());
            // The digest carries the change's own number: the report's end
            // keeps it and asks the site for none.
            serde_json::json!({"url": d.link.as_str(), "number": d.no.get(),
                "state": state, "body": body,
                "headRefName": head, "isDraft": d.draft, "createdAt": created,
                "headCommit": d.head_commit.as_str()})
        });
        Some(list.collect())
    }

    /// The issue's marks, with the report's tries: a read that fails each
    /// time is no answer.
    fn attention(&mut self) -> Option<bool> {
        let key = TicketKey::Number(std::num::NonZeroU64::new(self.issue)?);
        let mut fresh = self.gh.fresh();
        let h: &mut dyn tehas_ports::Tickets = match &mut fresh {
            Some(h) => h.tickets.as_mut(),
            None => self.tickets.as_deref_mut()?,
        };
        for t in 1..=self.gh.tries {
            match h.ticket(&key, Depth::Cut { notes: 0 }, None) {
                Ok(ticket) => {
                    let marks = &ticket.digest.marks;
                    return Some(marks.contains(&Mark::State(State::NeedsPerson)));
                }
                Err(_) if t < self.gh.tries => std::thread::sleep(self.gh.retry_wait),
                Err(_) => {}
            }
        }
        None
    }

    /// The checks at the head the list gave, one read: the note says as much
    /// where it fails.
    fn checks(&mut self, head: &str) -> Option<tehas_ports::Overall> {
        let head = tehas_ports::CommitId::new(head).ok()?;
        let mut fresh = self.gh.fresh();
        let h: &mut dyn tehas_ports::CodeHost = match &mut fresh {
            Some(h) => h.code_host.as_mut(),
            None => self.code_host.as_deref_mut()?,
        };
        Some(h.checks(&head, None).ok()?.overall)
    }

    /// The issue's body as the site holds it, one read.
    fn issue(&mut self) -> Option<last_attempt::IssueBody> {
        let no = tehas_ports::BlueprintNo::new(self.issue)?;
        let mut fresh = self.gh.fresh();
        let b: &mut dyn tehas_ports::Blueprints = match &mut fresh {
            Some(h) => h.blueprints.as_mut(),
            None => self.blueprints.as_deref_mut()?,
        };
        let read = b.blueprint(no, Depth::Cut { notes: 0 }).ok()?;
        Some(last_attempt::IssueBody {
            body: read.raw.map_or(Field::Null, Field::Str),
        })
    }
}

pub use tehas_core::journal::Handles;

/// The wiring's handles of repository `repo` for the factory of `home`, whose
/// calls end `bound` after this, where the site itself gives them longer.
pub type HandlesOf = fn(home: &Path, repo: &str, bound: Duration) -> tehas_ports::Got<Handles>;

/// What one call through handles given `bound` may take: the adapter host
/// ends each call at its own bound. The time a message names.
pub fn call_bound(bound: Duration) -> Duration {
    bound.min(tehas_adapter_api::caller::SERVED_CALL_CAP)
}

/// The site's time of a merged change, asked of the code-host port. The
/// wiring builds it from the site; the raise of `change.merged` asks it once
/// for the merged line and falls back to the line's end when it answers
/// nothing.
pub type MergeAtOf =
    fn(home: &Path) -> Box<dyn FnMut(tehas_ports::ChangeNo) -> Option<tehas_ports::At>>;

/// The one question for the one number, and its answer's merge time:
/// `None` when the port names no merged change, and when the read fails.
/// The raise of `change.merged` falls back to the line's end on `None`.
pub fn merge_time(ch: &mut dyn tehas_ports::CodeHost, no: ChangeNo) -> Option<tehas_ports::At> {
    let filter = tehas_ports::ChangeFilter {
        states: tehas_ports::ChangeStates::All,
        numbers: vec![no],
        ..Default::default()
    };
    let digests = ch.changes(&filter, Bound::new(1)?).ok()?;
    digests
        .into_items()
        .into_iter()
        .find(|d| d.no == no)
        .and_then(|d| match d.state {
            tehas_ports::ChangeState::Merged { at, .. } => Some(at),
            _ => None,
        })
}

/// How a write of the ports ended.
enum Sent {
    Done(Receipt),
    Failed(Outcome),
    /// Not sent: it waits for an open write that sets the same otherwise.
    /// Why, as the log's line ends.
    Held(&'static str),
    /// Not sent: a merge, a label or an edit the journal cannot record. Its
    /// answer lost, no row would hold it, and nothing would settle it.
    Unrecorded,
    /// The site may have taken it; its row, unless it went with none, and
    /// when its call ends.
    Unknown(Outcome, Option<RowId>, i64),
}

/// A read shows the write as made.
fn there(f: &Found) -> bool {
    matches!(f, Found::Landed | Found::Closed { .. })
}

/// The site may have taken a write that did not answer as made.
fn maybe(e: &Outcome) -> bool {
    matches!(
        e,
        Outcome::Unavailable {
            sent: Passed::Maybe,
            ..
        } | Outcome::Unread(_)
    )
}

fn merges(w: &Write) -> bool {
    matches!(w, Write::Merge { .. } | Write::MergeAs { .. })
}

/// The site's word that a merge cannot be as the change stands now. After a
/// merge whose answer was lost it may speak of a change that one merged.
fn as_it_stands(e: &Outcome) -> bool {
    use tehas_ports::Lost;
    matches!(
        e,
        Outcome::Refused(Refusal::NotMergeable)
            | Outcome::Conflict(Lost::HeadMoved | Lost::Changed)
    )
}

/// Marks as the log says them.
fn said(remove: &[Mark], add: &[Mark]) -> String {
    let words = |ms: &[Mark]| {
        ms.iter()
            .map(|m| format!("{m:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match (remove.is_empty(), add.is_empty()) {
        (false, false) => format!("off {}, on {}", words(remove), words(add)),
        (false, true) => format!("off {}", words(remove)),
        _ => format!("on {}", words(add)),
    }
}

/// The writes of one report.
struct Writer<'a> {
    /// The ports the writes go through.
    ports: Handles,
    home: &'a Path,
    repo: String,
    issue: u64,
    attempt: u64,
    /// When the cycle started, as the store has it.
    started: Option<i64>,
    gh: Gh<'a>,
    settling: Settling<'a>,
    before: i64,
    poll_at: i64,
    no_row: bool,
    /// The journal failed a write. It is asked no more, as a hung store must
    /// not spend the time a stop leaves: the comments go with no row, and what
    /// another write could undo does not go.
    unjournaled: bool,
    /// How many writes an open row held, or the journal did not record: a
    /// poll makes them.
    owed_marks: u32,
    /// The label stayed: the next comment says so.
    stuck: bool,
    /// A comment that carries the handoff of pi-rukas was posted.
    handed_off: bool,
    /// The ports' answer of the last write that failed all its tries,
    /// when a write failed.
    last_failed: Option<Failure>,
    /// The ports' answer of the comment with the handoff that was not
    /// posted.
    handoff_failed: Option<Failure>,
    /// The comment with the handoff may have been posted: no read could tell.
    handoff_maybe: bool,
    /// The notes of this report that may not have been made.
    owed: Vec<Owed>,
}

/// The report's writes, each with the whole of its bound: the journal's own
/// calls before one are not counted into it.
struct Afresh<'a>(Gh<'a>, &'a mut Handles);

impl Writes for Afresh<'_> {
    fn send(&mut self, w: &Write, files: &dyn Blobs) -> tehas_ports::Got<Receipt> {
        if let Some(h) = self.0.fresh() {
            *self.1 = h;
        }
        self.1.writes.send(w, files)
    }
    fn read_only(&self) -> bool {
        self.1.writes.read_only()
    }
}

impl Writer<'_> {
    /// The handles of the next read, with the whole of its bound.
    fn ports(&mut self) -> &mut Handles {
        if let Some(h) = self.gh.fresh() {
            self.ports = h;
        }
        &mut self.ports
    }

    /// One write of the ports through the journal. Once the journal failed, a
    /// comment goes with no row, and nothing else goes: a label or an edit
    /// whose answer is lost could land over what comes after it, and no row
    /// would hold that back. The next poll puts the labels right.
    fn send(&mut self, write: &Write) -> Sent {
        let home = self.home;
        let mut store = |a: &[&str]| {
            store_try(3, Duration::from_secs(1), || {
                host::store_value(home, a, host::STORE_BOUND)
            })
        };
        if !self.unjournaled {
            let mut journal = Journal {
                repo: &self.repo,
                before: self.before,
                poll_at: &mut self.poll_at,
                row_not_begun: &mut self.no_row,
                cycle: Some((self.issue, self.attempt)),
                person: None,
            };
            let mut writes = Afresh(self.gh, &mut self.ports);
            match journal.send(&mut store, write, &mut writes, &NoBlobs) {
                Journaled::Answered(Ok(r)) => return Sent::Done(r),
                // The site answered; the store did not take the settle. The
                // cycle raises nothing from a row, so the answer stands as
                // done and the poll's settle takes the row from the site.
                Journaled::AnsweredUnrecorded(r) => return Sent::Done(r),
                // A read-only host goes on as after a write that answered
                // nothing, as its gh shim answers one.
                Journaled::Answered(Err(Outcome::Refused(Refusal::ReadOnly))) => {
                    return Sent::Done(Receipt::Done)
                }
                Journaled::Answered(Err(e)) => return Sent::Failed(e),
                Journaled::Unknown { answer, row, ended } => {
                    return Sent::Unknown(answer, Some(row), ended)
                }
                Journaled::Held(_) => return Sent::Held(HELD),
                Journaled::Unrecorded => {}
            }
            self.unjournaled = true;
            log(&format!(
                "WARN: the journal will not record the report of #{}: its labels and its edit of the issue are not made, and the next poll puts the labels right; its comments go to the code host with no row, each once, and no poll looks for one whose answer is lost",
                self.issue
            ));
        }
        if merges(write) || undoable(write) {
            return Sent::Unrecorded;
        }
        match Afresh(self.gh, &mut self.ports).send(write, &NoBlobs) {
            Ok(r) => Sent::Done(r),
            Err(Outcome::Refused(Refusal::ReadOnly)) => Sent::Done(Receipt::Done),
            Err(e) if maybe(&e) => {
                let ended = rules::ended(&e, tehas_core::time::now());
                Sent::Unknown(e, None, ended)
            }
            Err(e) => Sent::Failed(e),
        }
    }

    /// What `look` tells of a write to `n` whose call ended at `ended`: a
    /// read after the wait between tries, and when that came too early to say
    /// that the write was not made and `wait` allows it, one more after the
    /// settle time. `twice`: the write may be under way twice. None: a read
    /// could not tell.
    fn told<T>(
        &mut self,
        n: u64,
        ended: i64,
        twice: bool,
        wait: bool,
        write: &Write,
        mut look: impl FnMut(&mut Self) -> Option<(Found, T)>,
    ) -> Option<(Told, T)> {
        std::thread::sleep(self.gh.retry_wait);
        let settles = Settles::of(ended, self.settling.seconds);
        loop {
            // Before the read: what lands while it runs may be missing in it.
            let began = self.settling.clock.now();
            let (found, more) = look(self)?;
            match settles.told(write, found, began, twice) {
                Told::Early(ref f)
                    if wait && !there(f) && self.settling.wait_until(n, settles.from()) => {}
                told => return Some((told, more)),
            }
        }
    }

    /// What a read finds of `write`, by the rule of its kind in core. None
    /// too where a whole read cannot tell: the poll leaves that to a person.
    fn read(&mut self, write: &Write, since: i64) -> Option<Found> {
        let bound = Bound::new(100).expect("100 is a bound");
        rules::read(write, self.ports(), At::new(since), bound)
            .filter(|found| found.for_person().is_none())
    }

    /// Settles a lost write's row, if it has one, by what a read found.
    fn settle(&self, row: Option<RowId>, found: Found) {
        let Some(row) = row else {
            return;
        };
        let home = self.home;
        let mut store = |a: &[&str]| {
            store_try(3, Duration::from_secs(1), || {
                host::store_value(home, a, host::STORE_BOUND)
            })
        };
        let _ = Journal::settle(&mut store, row, found);
    }

    /// A write of the ports tried as the bash tried it, `warn` logged with
    /// why the last try failed when all of them do. One the site may have
    /// taken is read before it is sent again, and its row settled by what the
    /// read found: Some(true) when it is there, None when no read could tell
    /// (#1754). It counts as not made only after the site's settle time
    /// (tehas-app/tehas-factory#5844): the report waits for that as far as it
    /// may, and else leaves the row to the poll and sends nothing more. A
    /// write that only sets a state goes again at once, its first row left
    /// open. `n` is the item it writes to, for the log.
    fn tried_send(&mut self, warn: &str, n: u64, write: &Write) -> (Option<bool>, Option<Receipt>) {
        let mut last = "";
        // A write that went with no row.
        let mut alone = false;
        // An earlier try's end is unknown: what it left may still land.
        let mut lost: Option<String> = None;
        for t in 1..=self.gh.tries {
            let since = tehas_core::time::now();
            match self.send(write) {
                Sent::Done(r) => return (Some(true), Some(r)),
                // No wait here ends it: the poll settles that row, and until
                // then the state stays as the site has it.
                Sent::Held(why) => {
                    self.owed_marks += 1;
                    log(&format!("{warn}{why}"));
                    return (Some(false), None);
                }
                Sent::Unrecorded => {
                    self.owed_marks += 1;
                    log(&format!(
                        "{warn}: the journal could not record it, so it was not made"
                    ));
                    return (Some(false), None);
                }
                // One more read before that word counts against a merge whose
                // first answer was lost.
                Sent::Failed(why) if t > 1 && merges(write) && as_it_stands(&why) => {
                    let said = format!(": {}", tehas_adapter_api::caller::said(&why));
                    self.last_failed = Some(Failure::Answered(why));
                    match self.read(write, since) {
                        Some(Found::Landed) => return (Some(true), None),
                        Some(_) => {
                            log(&format!("{warn}{said}"));
                            return (Some(false), None);
                        }
                        None => {
                            maybe_made(n, &said, alone);
                            return (None, None);
                        }
                    }
                }
                Sent::Failed(why) => {
                    last = tehas_adapter_api::caller::said(&why);
                    self.last_failed = Some(Failure::Answered(why));
                }
                Sent::Unknown(why, row, ended) => {
                    let known = !tehas_adapter_api::caller::unknown_query(&why);
                    let said = format!(": {}", tehas_adapter_api::caller::said(&why));
                    self.last_failed = Some(Failure::Answered(why));
                    let state = write.sets_state();
                    alone = row.is_none();
                    let told = self.told(n, ended, lost.is_some(), !state && !alone, write, |w| {
                        Some((w.read(write, since)?, ()))
                    });
                    // No poll looks for one with no row, so its text goes once.
                    let told = told.filter(|(told, ())| match told {
                        Told::Settled(found) | Told::Early(found) => !alone || there(found),
                    });
                    match told {
                        Some((Told::Settled(found), ())) => {
                            let landed = there(&found);
                            self.settle(row, found);
                            if landed {
                                return (Some(true), None);
                            }
                            if !known {
                                // The industry refuses it every time.
                                last = tehas_ports::UNKNOWN_QUERY;
                                break;
                            }
                            last = "a read shows that it was not made";
                            continue;
                        }
                        // It is there, by this write, by an earlier one of
                        // ours or by a person: the rows stay open until none
                        // of ours can land.
                        Some((Told::Early(found), ())) if there(&found) => {
                            return (Some(true), None)
                        }
                        Some((Told::Early(_), ())) if state && known && t < self.gh.tries => {
                            lost = Some(said);
                            continue;
                        }
                        _ => {
                            maybe_made(n, &said, alone);
                            if !alone {
                                self.owe(write, since, ended, None);
                            }
                            return (None, None);
                        }
                    }
                }
            }
            if t < self.gh.tries {
                std::thread::sleep(self.gh.retry_wait);
            }
        }
        if let Some(said) = lost {
            maybe_made(n, &said, alone);
            return (None, None);
        }
        log(&format!("{warn}: {last}"));
        (Some(false), None)
    }

    /// Keeps a note that may not have been made for the poll, which looks for
    /// it and sends it again where it is not there: the text is nowhere else.
    /// `offers`: the choices of a park's question.
    fn owe(&mut self, note: &Write, since: i64, ended: i64, offers: Option<&str>) {
        if !matches!(note, Write::TicketNote { .. } | Write::CommentChange { .. }) {
            return;
        }
        self.owed.push(Owed {
            attempt: self.attempt,
            started: self.started,
            note: note.clone(),
            since,
            ended,
            offers: offers.map(str::to_string),
            known: None,
            tried_since: None,
        });
        if let Err(why) = owed::keep(self.home, self.issue, &self.owed) {
            log(&format!(
                "WARN: a note on #{} is not kept for the poll, so one that was not made is not sent again: {why}",
                self.issue
            ));
        }
    }

    fn ticket(&self) -> TicketKey {
        TicketKey::Number(std::num::NonZeroU64::new(self.issue).expect("an issue is no zero"))
    }

    /// The issue's marks, each put on then each taken off, a row each. One
    /// that does not go on stops the rest. The new mark goes on before the
    /// running one comes off: a stop between, a write whose end no read can
    /// tell, or a take-off an earlier write holds or the journal does not
    /// record, leaves the issue with both, and the poll takes the running one
    /// off by the end on record. `tehas
    /// stop` puts the person's mark on a parked one before it takes the
    /// running mark off. True too where the take-off is only held or not
    /// recorded: the poll owes it.
    fn relabel(&mut self, remove: &[Mark], add: &[Mark]) -> bool {
        let warn = format!(
            "WARN: label change on #{} failed: {}",
            self.issue,
            said(remove, add)
        );
        let ticket = self.ticket();
        let off = remove.iter().map(|m| Write::Unmark {
            ticket: ticket.clone(),
            mark: m.clone(),
        });
        let on = add.iter().map(|m| Write::Mark {
            ticket: ticket.clone(),
            mark: m.clone(),
        });
        let writes: Vec<Write> = on.chain(off).collect();
        for w in writes {
            let before = self.owed_marks;
            if self.tried_send(&warn, self.issue, &w).0 == Some(true) {
                continue;
            }
            let owed = self.owed_marks > before && matches!(w, Write::Unmark { .. });
            if !(owed && !add.is_empty()) {
                return false;
            }
        }
        true
    }

    fn comment(&mut self, body: &str) {
        self.note(body, Vec::new());
    }

    /// A note on the issue, its markers beside its body.
    fn note(&mut self, body: &str, markers: Vec<tehas_ports::Marker>) {
        let warn = format!("WARN: comment on #{} failed", self.issue);
        let note = Write::TicketNote {
            ticket: self.ticket(),
            body: tehas_ports::Body::Text(body.to_string()),
            markers,
        };
        let (posted, _) = self.tried_send(&warn, self.issue, &note);
        self.handed(posted, body);
    }

    /// A body posted with pi-rukas's handoff marker carries its handoff. One
    /// that may have been posted is no failure of the host's.
    fn handed(&mut self, posted: Option<bool>, body: &str) {
        if !carries_handoff(body, self.issue) {
            return;
        }
        match posted {
            Some(true) => self.handed_off = true,
            Some(false) => self.handoff_failed = self.last_failed.clone(),
            None => self.handoff_maybe = true,
        }
    }

    fn park(&mut self, p: &mut Park, f: &Facts) {
        let n = self.issue;
        let running = [Mark::State(State::Running)];
        let attention = [Mark::State(State::NeedsPerson)];
        // The running mark goes off last, once what a person is asked stands:
        // until then the poll goes on from any stop between.
        let marked = self.relabel(&[], &attention);
        if marked {
            self.stuck = false;
        }
        // On record before the issue is told: a question whose park is not on
        // record would offer boxes that start nothing.
        let on_record = park_on_record(self.home, n, p.call.as_ref());
        self.last_attempt(p, f);
        if self.tell_park(p, on_record) && marked {
            self.relabel(&running, &[]);
        }
    }

    /// The park told on the issue, as a question where it asks one. False
    /// where the question stands and its mark is owed: the poll puts it on, by
    /// the running mark that stays.
    fn tell_park(&mut self, p: &Park, on_record: bool) -> bool {
        let n = self.issue;
        // A park with nothing for a person to decide (no retry to offer)
        // says so in a comment, and asks nothing.
        if on_record && p.asks() {
            if let Some((_, text, markers)) = p.question_parts(n, self.stuck) {
                let offers = tehas_core::question::park_offers(!p.no_retry, p.comments)
                    .iter()
                    .map(|c| c.word())
                    .collect::<Vec<_>>()
                    .join(",");
                match self.post_question(&text, markers, &offers) {
                    Posted::Id(id) => return self.asked(&id, &text, &offers),
                    // Posted, but the store keeps no question of an id that is
                    // not its number: nothing more is said, and no mark makes
                    // the poll wait on a record that is not there.
                    Posted::Unnumbered => {
                        log(&format!(
                            "WARN: the park question of #{n} got a comment id the store cannot keep, so it is not on record and no reply to it counts"
                        ));
                        return true;
                    }
                    // The question may be there: a plain comment would say the
                    // park twice.
                    Posted::Maybe => return true,
                    Posted::No => {}
                }
            }
        }
        let (said, markers) = p.comment_parts(self.stuck, on_record);
        self.note(&said, markers);
        true
    }

    /// A develop timeout leaves its note on the issue, as a marker beside the
    /// text, at the revision read; a second one on the same text offers no
    /// retry. The park is on record before the issue is read. An issue that
    /// cannot be read changes nothing.
    fn last_attempt(&mut self, p: &mut Park, f: &Facts) {
        if !p.develop {
            return;
        }
        let n = self.issue;
        let key = self.ticket();
        let mut why = "";
        // The ticket's revision moves with a comment or a mark too: an edit
        // that lost to one reads again and tries once more.
        for _ in 0..2 {
            // Its whole text: a cut one would give the note a wrong base.
            let one = std::num::NonZeroU32::new(1).expect("1 is no zero");
            let Ok(t) = self
                .ports()
                .tickets
                .ticket(&key, Depth::Last { notes: one }, None)
            else {
                return;
            };
            let result = f.file("result.json").text();
            let note = match last_attempt::of_ticket(
                n,
                &t.text,
                &t.markers,
                result,
                f.work_state.as_ref(),
            ) {
                Some(last_attempt::Parts::Repeat) => {
                    p.no_retry = true;
                    p.say = last_attempt::REPEAT.to_string();
                    return;
                }
                Some(last_attempt::Parts::Note(note)) => note,
                _ => return,
            };
            let edit = Write::EditTicket {
                ticket: key.clone(),
                title: None,
                text: None,
                markers: tehas_ports::MarkerEdit {
                    set: vec![tehas_ports::Marker::LastAttempt(note)],
                    drop: vec![],
                },
                since: t.digest.revision,
            };
            match self.send(&edit) {
                Sent::Done(_) => return,
                Sent::Failed(Outcome::Conflict(tehas_ports::Lost::Changed)) => continue,
                Sent::Held(said) => {
                    why = said;
                    break;
                }
                Sent::Unrecorded => {
                    why = ": the journal could not record it, so it was not made";
                    break;
                }
                _ => break,
            }
        }
        log(&format!(
            "WARN: could not leave the last attempt's note in the body of #{n}{why}"
        ));
    }

    /// The question posted as a note, its markers beside its text: its id,
    /// or whether it may have been posted. One the site may have taken is
    /// looked for in the issue's notes by its rule, and its row settled.
    fn post_question(
        &mut self,
        text: &str,
        markers: Vec<tehas_ports::Marker>,
        offers: &str,
    ) -> Posted {
        let n = self.issue;
        let note = Write::TicketNote {
            ticket: self.ticket(),
            body: tehas_ports::Body::Text(text.to_string()),
            markers,
        };
        let since = tehas_core::time::now();
        let id = match self.send(&note) {
            Sent::Done(Receipt::Comment(p)) => p.id.as_str().to_string(),
            Sent::Done(_) => String::new(),
            // A note sets no state and merges nothing.
            Sent::Held(_) | Sent::Unrecorded => return Posted::No,
            Sent::Failed(why) => {
                self.last_failed = Some(Failure::Answered(why));
                return Posted::No;
            }
            Sent::Unknown(why, row, ended) => {
                let said = tehas_adapter_api::caller::said(&why);
                let alone = row.is_none();
                let told = self.told(n, ended, false, !alone, &note, |w| {
                    let id = w.landed_note(&note, since)?;
                    let found = match id {
                        Some(_) => Found::Landed,
                        None => Found::NotSent,
                    };
                    Some((found, id))
                });
                let told = told.filter(|(_, id)| !alone || id.is_some());
                match told {
                    Some((Told::Settled(found), id)) => {
                        self.settle(row, found);
                        match id {
                            Some(id) => id,
                            // Not there: the plain comment, as a refused
                            // post gets.
                            None => return Posted::No,
                        }
                    }
                    // It may still land, and a plain comment would then say
                    // the park twice.
                    _ => {
                        maybe_made(n, &format!(": {said}"), alone);
                        if !alone {
                            self.owe(&note, since, ended, Some(offers));
                        }
                        self.last_failed = Some(Failure::Answered(why));
                        self.handed(None, text);
                        return Posted::Maybe;
                    }
                }
            }
        };
        self.handed(Some(true), text);
        if numbered(&id) {
            Posted::Id(id)
        } else {
            Posted::Unnumbered
        }
    }

    /// The id of the note `note` asks for, as its rule finds it in the
    /// issue's notes since `since`: Some(None) when it is not there, None
    /// when no read could tell.
    fn landed_note(&mut self, note: &Write, since: i64) -> Option<Option<String>> {
        let Write::TicketNote { ticket, .. } = note else {
            return None;
        };
        let bound = Bound::new(100).expect("100 is a bound");
        let notes = rules::notes(ticket, self.ports(), bound)?;
        rules::landed_id(note, &notes, At::new(since))
    }

    /// On record before the label shows it: a tick counts only in the
    /// question on record. The poll reads questions only on issues with the
    /// label, so without it the boxes do nothing: say so. Its sum is of
    /// `text`, the question's visible text, without the markers the ports
    /// write beside it (T4.7). False where the mark waits or has no row:
    /// the question stays on record, and the poll puts the mark on.
    fn asked(&mut self, id: &str, text: &str, offers: &str) -> bool {
        let (home, n) = (self.home, self.issue.to_string());
        let sum = tehas_core::question::question_sum(text);
        let asked = Verb::QuestionAsked {
            issue: self.issue,
            id: id.to_string(),
            kind: "park".to_string(),
            body_sha: sum,
            offers: offers.to_string(),
        };
        if let Err(e) = host::store_try(home, 3, &asked) {
            log(&format!(
                "WARN: could not record the park question of #{n}, a reply to it will not count ({})",
                e.word
            ));
        }
        let owed = self.owed_marks;
        if !self.relabel(&[], &[Mark::State(State::Question)]) {
            if self.owed_marks > owed {
                return false;
            }
            let withdraw = Verb::QuestionWithdrawn {
                issue: self.issue,
                id: id.to_string(),
            };
            if let Err(e) = host::store_try(home, 3, &withdraw) {
                if e.word != "unknown" {
                    log(&format!(
                        "WARN: could not take the park question of #{n} off the record ({})",
                        e.word
                    ));
                }
            }
            self.comment(BOXES);
        }
        true
    }

    fn pr_comment(&mut self, pr: &str, body: &str) {
        let Some(no) = change_no(pr) else {
            log(&format!(
                "WARN: comment on {pr} failed: it names no pull request"
            ));
            return;
        };
        let comment = Write::CommentChange {
            no,
            body: tehas_ports::Body::Text(body.to_string()),
            markers: vec![],
        };
        let warn = format!("WARN: comment on {pr} failed");
        let (posted, _) = self.tried_send(&warn, no.get(), &comment);
        self.handed(posted, body);
    }

    /// The refreshing mark off the pull request a refresh marked.
    fn refresh_off(&mut self, pr: &str) {
        let Some(no) = change_no(pr) else {
            log(&format!(
                "WARN: label change on pull request #{pr} failed: it names no pull request"
            ));
            return;
        };
        let off = Write::UnmarkChange {
            no,
            mark: Mark::State(State::Refreshing),
        };
        let warn =
            format!("WARN: label change on pull request #{pr} failed: off State(Refreshing)");
        self.tried_send(&warn, no.get(), &off);
    }
}

/// `store park`: false, and said, when the park is not on record.
fn park_on_record(home: &Path, n: u64, call: Option<&Verb>) -> bool {
    let why = match call.map(|c| host::store_try(home, 3, c)) {
        Some(Ok(_)) => return true,
        Some(Err(e)) => format!("{}: {}", e.word, e.line),
        // A park built with no record at all: nothing to put on record, and
        // it asks no question. The report's parks all carry one.
        None => "usage: the park names no record".to_string(),
    };
    log(&format!(
        "WARN: could not record the park of #{n} ({why}), so it asks no question"
    ));
    false
}

/// The pull request a report names: its number, or the last part of its
/// address.
fn change_no(pr: &str) -> Option<ChangeNo> {
    let n = pr.trim_end_matches('/').rsplit('/').next()?;
    ChangeNo::new(n.parse().ok()?)
}

/// The driver's record of a lean run, copied out of its workspace beside the
/// cycle's other notes, before anything of the workspace is removed. The copy is
/// made by the one rule the protocol's files have: the file is a plain file of
/// the workspace and no link on the way, and of a sane size. The driver writes a
/// new file each attempt, so what is there now is this run's. None, with a
/// warning, when there is nothing to keep or it cannot be kept: a run is
/// recorded with no lean figures rather than not at all.
fn keep_lean_state(home: &Path, workdir: &str, issue: u64, lean: bool) {
    // The note exists only to feed the analytics, so on a host that has it off
    // nothing is written.
    if !lean || !crate::after::analytics_on(home) {
        return;
    }
    let to = Home::new(home).cycle_note(issue, Note::LeanState);
    let _ = fs::remove_file(&to);
    // The read of the workspace's own file, which refuses a link anywhere on the
    // way and a file of no sane size; the copy is of what that read answered.
    let Some(kept) = crate::last_attempt::lean::<serde_json::Value>(Path::new(workdir), issue)
    else {
        return;
    };
    if !write_private(&to, &kept.to_string()) {
        log(&format!(
            "WARN: the lean record of #{issue} is not with its run"
        ));
    }
}

/// A file of `text`, made for its owner and no one else, and removed again when
/// the write did not finish. The directory is the cycle's notes, which its start
/// makes, so a write into one that is not there is a host out of order and no
/// directory is made here.
fn write_private(to: &Path, text: &str) -> bool {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let Ok(mut f) = opts.open(to) else {
        return false;
    };
    if f.write_all(text.as_bytes()).is_err() {
        let _ = fs::remove_file(to);
        return false;
    }
    f.flush().is_ok()
}

/// The cycle's images and its own state: only the container read them. The
/// workspace stays for a person; what its agents wrote beside it does not.
fn clear_workspace(right: &Right) {
    let folders = right.folders();
    let works = folders.workspace().parent();
    if !works.is_some_and(|p| p.join(".tehas-workspaces").is_file()) {
        return;
    }
    let both = [
        (folders.images(), "the images"),
        (folders.state(), "the cycle's state"),
    ];
    for (p, what) in both {
        if let Err(e) = right.remove(&p) {
            log(&format!(
                "WARN: could not remove {what} {} ({e})",
                p.display()
            ));
        }
    }
}

/// The notes of the protocol, read once: the next cycle of the issue must not
/// take them for its own. The driver's kept record of a lean run is not one of
/// them: the run of the analytics reads it, and the next cycle takes what is
/// left as it starts (src/supervise.rs), which is the one point reached
/// however the cycle before it ended.
fn clear_notes(home: &Path, issue: u64) {
    for name in tehas_core::cycle_notes::ENDED {
        let _ = fs::remove_file(Home::new(home).cycle_note(issue, name));
    }
}

/// Why tehas work refused the start, as the cycle's last notice: `cycle-end`
/// keeps it, and the factory's line says it.
fn refused_notice(home: &Path, f: &Facts, why: &str) {
    let issue = f.issue.to_string();
    let args = Verb::CycleHeartbeat {
        issue: f.issue,
        attempt: Some(f.attempt.to_string()),
        running: false,
        status: "refused".to_string(),
        step: None,
        text: why.to_string(),
        progress: Vec::new(),
    };
    if let Err(e) = host::store_try(home, 3, &args) {
        log(&format!(
            "WARN: why #{issue} was refused is not on record ({}: {})",
            e.word, e.line
        ));
    }
}

/// `store cycle-end`, with the paths of the result and the progress in their
/// place. False when the end is not on record.
fn end(home: &Path, r: &Report, f: &Facts) -> bool {
    let issue = f.issue;
    let cycles = Home::new(home).cycles_dir();
    let Some(mut call) = r.end.clone() else {
        return false;
    };
    if let Verb::CycleEndByReport(e) = &mut call {
        for k in &r.files {
            let path = cycles
                .join(format!("{issue}.{k}.json"))
                .to_string_lossy()
                .into_owned();
            match k.as_str() {
                "result" => e.result = Some(path),
                "progress" => e.progress = Some(path),
                _ => {}
            }
        }
    }
    match host::store_try(home, 5, &call) {
        Ok(v) => {
            for k in ["result", "progress"] {
                let kept = v.get(k).and_then(Value::as_str).unwrap_or("");
                if ["refused", "too-large", "unreadable", "stale"].contains(&kept) {
                    log(&format!(
                        "WARN: the {k} of #{issue} is not on record: {kept}"
                    ));
                }
            }
            true
        }
        Err(e) => {
            log(&format!(
                "ERROR: the end of #{issue} is not on record ({}: {}): {}",
                e.word,
                e.line,
                call.args().join(" ")
            ));
            false
        }
    }
}

/// The record of a failed GitHub step of this end (#1726), or none: an end
/// with no failed step removes the one an earlier cycle of the issue left.
/// False when the store of records is not as this end left it: a record that
/// is not written is never tried again nor shown, and one that is not removed
/// is.
fn keep_end_fault(
    home: &Path,
    f: &Facts,
    a: &after::After,
    handoff: Option<&Failure>,
    now: i64,
) -> bool {
    let issue = f.issue;
    let handoff = handoff.filter(|_| a.ended.handoff_delivered == Some(false));
    let left = crate::end_failed::Left {
        issue,
        attempt: a.attempt,
        result: f.file("result.json").text(),
        progress: f.file("progress.json").text(),
        pr: !a.ended.pr.is_empty(),
        handoff_failed: handoff,
    };
    let kept = match crate::end_failed::of(&left, now) {
        Some(r) => {
            log(&format!("#{issue}: {}: on record", r.failure()));
            end_fault::write(home, &r)
                .map_err(|why| format!("the failed end of #{issue} is not on record: {why}"))
        }
        None => end_fault::remove(home, issue).map_err(|why| {
            format!("the failed end of an earlier cycle of #{issue} is still on record: {why}")
        }),
    };
    match kept {
        Ok(()) => true,
        Err(e) => {
            log(&format!("ERROR: {e}"));
            false
        }
    }
}

/// Report the cycle `s`. The exit status of the cycle: 0, or 70 when its end
/// or the record of its failed end is not on record.
/// How a report's writes go: to which issue and attempt, with what tries
/// and bounds.
pub struct How<'a> {
    pub repo: String,
    pub issue: u64,
    pub attempt: u64,
    /// When the report began: the read its writes rest on.
    pub now: i64,
    pub tries: u32,
    pub retry_wait: Duration,
    pub bound: Duration,
    pub again: Again<'a>,
    pub settling: Settling<'a>,
    /// The workspace a tidy removes.
    pub workdir: String,
    /// The right to the folders of the issue. None: all of them stay, see [`right`].
    pub right: Option<&'a Right>,
}

/// The right to what the issue left, at the end of its cycle: its workspace, state,
/// images, scratch and build output. The client of a container may be gone and the
/// container not: it may still be at work in them, and the result it wrote before says
/// how the cycle ended all the same. Asked once, before the first of them goes, and held
/// for the whole end. Else the sweep of the poll takes them later.
fn right(docker: &str, folders: &Folders, lock: &Path, signalled: bool) -> Result<Right, Kept> {
    let wait = if signalled {
        Wait::AT_A_STOP
    } else {
        Wait::USUAL
    };
    issue_folders::ask(docker, folders, lock, wait)
}

/// What a report's writes left for its end.
pub struct Written {
    /// A comment that carries the handoff of pi-rukas was posted.
    pub handed_off: bool,
    /// What the site said of the comment with the handoff that was not
    /// posted.
    pub handoff_failed: Option<Failure>,
    /// The comment with the handoff may have been posted: no read could tell.
    pub handoff_maybe: bool,
}

/// The writes of report `r`, in its order, through `ports`, each a row of
/// the journal of the store under `home`.
pub fn write(home: &Path, how: &How, r: &mut Report, facts: &Facts, ports: Handles) -> Written {
    let mut w = Writer {
        ports,
        home,
        repo: how.repo.clone(),
        issue: how.issue,
        attempt: how.attempt,
        started: started_on_record(facts, how.attempt),
        gh: Gh {
            tries: how.tries,
            retry_wait: how.retry_wait,
            bound: how.bound,
            again: how.again,
        },
        settling: how.settling,
        before: how.now,
        poll_at: 0,
        no_row: false,
        unjournaled: false,
        owed_marks: 0,
        stuck: true,
        handed_off: false,
        last_failed: None,
        handoff_failed: None,
        handoff_maybe: false,
        owed: Vec::new(),
    };
    drop_owed(home, how.issue);
    for a in &mut r.actions {
        match a {
            Action::Relabel { remove, add } => {
                if w.relabel(remove, add) {
                    w.stuck = false;
                }
            }
            Action::Comment { ok, stuck } => {
                let said = if w.stuck { stuck.clone() } else { ok.clone() };
                w.comment(&said);
            }
            Action::Park(p) => w.park(p, facts),
            Action::PrComment { pr, body } => w.pr_comment(pr, body),
            Action::Tidy { remove, warn } => {
                if !warn.is_empty() {
                    log(warn);
                } else if let Some(right) = how.right {
                    // Every path is tried, whichever of them fails.
                    let mut ok = true;
                    for p in remove {
                        match right.remove_tree(Path::new(p), Ground::Result) {
                            Ok(Went::Aside(at)) => log(&format!(
                                "kept {p} at {}: it is not on record as this cycle's",
                                at.display()
                            )),
                            went => ok &= went.is_ok(),
                        }
                    }
                    if !ok {
                        log(&format!(
                            "WARN: could not remove the workspace {}",
                            how.workdir
                        ));
                    }
                }
            }
            Action::RefreshOff { pr } => w.refresh_off(pr),
        }
    }
    if let Some(said) = opens_unknown(facts) {
        w.comment(&said);
    }
    log(&r.done);
    let delivered = r.after.ended.handoff_delivered.map(|d| d || w.handed_off);
    let issue = how.issue;
    if delivered == Some(false) && w.handoff_maybe && w.handoff_failed.is_none() {
        log(&format!(
            "WARN: the handoff of #{issue} may not have reached a comment: the next poll reads it"
        ));
    } else if delivered == Some(false) {
        log(&format!(
            "WARN: the handoff of #{issue} reached no comment: it is only in the run log"
        ));
    }
    Written {
        handed_off: w.handed_off,
        handoff_failed: w.handoff_failed,
        handoff_maybe: w.handoff_maybe,
    }
}

/// When cycle `attempt` started, by the store's answer the report has.
fn started_on_record(f: &Facts, attempt: u64) -> Option<i64> {
    let cycle = f.record.as_ref().ok()?.get("cycle")?;
    let own = cycle.get("attempt")?.as_u64() == Some(attempt);
    cycle.get("started_at")?.as_i64().filter(|_| own)
}

/// Drops what an earlier cycle of the issue still owed: its note speaks of an
/// end this one follows.
fn drop_owed(home: &Path, issue: u64) {
    if !owed::path(home, issue).exists() {
        return;
    }
    log(&format!(
        "#{issue}: a note of an earlier cycle that got no answer is dropped: this cycle ended after it"
    ));
    if let Err(why) = owed::keep(home, issue, &[]) {
        log(&format!("WARN: {why}"));
    }
}

/// What the issue is told of the issues the cycle asked for whose end it
/// never knew: it did not ask again, so a person looks. None when there are
/// none.
fn opens_unknown(f: &Facts) -> Option<String> {
    let kept = f.file(Note::OpensUnknown.as_ref()).text()?;
    let Some(titles) = serde_json::from_str::<Option<Vec<String>>>(kept).ok()? else {
        return Some("A write of the cycle had not ended when the cycle did, so it is not known whether it opened an issue then. Look at the newest issues for one it asked for.".into());
    };
    let list: Vec<String> = titles
        .iter()
        .take(50)
        .map(|t| format!("- `{}`", t.replace('`', "'")))
        .collect();
    if list.is_empty() {
        return None;
    }
    Some(tehas_core::question::q_clean(
        &format!(
            "The cycle asked for these issues and never learned whether they were opened. It did not ask again, so that none is there twice. Look for each title, and open the ones that are missing:\n\n{}",
            list.join("\n")
        ),
        60000,
    ))
}

/// Report `r` with no handle to write through, for `why`: its parks go on
/// record and nothing is sent. The issue keeps its running mark, by which the
/// next poll tells it the end from the record.
fn unsent(home: &Path, issue: u64, r: &Report, why: Outcome) -> Written {
    for a in &r.actions {
        if let Action::Park(p) = a {
            park_on_record(home, issue, p.call.as_ref());
        }
    }
    log(&format!(
        "WARN: #{issue} was not told how its cycle ended ({}): the next poll tells it from the record",
        tehas_adapter_api::caller::said(&why)
    ));
    log(&r.done);
    Written {
        handed_off: false,
        handoff_failed: Some(Failure::Answered(why)),
        handoff_maybe: false,
    }
}

pub fn run(home: &Path, s: &Start, handles: HandlesOf) -> i32 {
    reported(home, s, handles).rc
}

/// What a report leaves for the hooks that follow it.
pub struct Reported {
    /// The exit status of the cycle, as [`run`] gives it.
    pub rc: i32,
    /// The pull request the report names, open or merged.
    pub pr: Option<u64>,
    /// tehas work refused the start before its runner ran.
    pub refused: bool,
}

/// [`run`], and what the hooks need of the report.
pub fn reported(home: &Path, s: &Start, handles: HandlesOf) -> Reported {
    let issue = s.issue;
    let workdir = host::workdir(s);
    let now = s.now.unwrap_or_else(tehas_core::time::now);
    let facts = host::facts_with(home, s, &|k: &str| std::env::var(k).unwrap_or_default());
    // The driver's record goes with the run before the workspace is cleared of
    // what only its container wrote: the record is the only account of the
    // driver's own steps, and nothing else reads it later.
    keep_lean_state(home, &workdir, issue, facts.approved_lean());
    // A cycle that ran elsewhere left nothing here.
    let right = (!workdir.is_empty()).then(|| {
        let work = std::env::var("TEHAS_WORK_DIR").unwrap_or_default();
        let lock = Home::new(home).cycle_note(issue, Note::Lock);
        right(DOCKER, &Folders::of(&work, "", issue), &lock, s.signalled)
    });
    let stays = matches!(right, Some(Err(_)));
    match &right {
        Some(Err(why)) => log(&format!(
            "WARN: {why}, so all that #{issue} left on this host stays for the poll's sweep: {workdir} and what is beside it"
        )),
        Some(Ok(right)) => clear_workspace(right),
        None => {}
    }
    let facts = match facts.checked() {
        Ok(f) => f,
        Err(e) => {
            log(&format!("ERROR: the end of #{issue} cannot be read: {e}"));
            return Reported {
                rc: 70,
                pr: None,
                refused: false,
            };
        }
    };
    let mut gh = Gh::of(s.signalled);
    let bound = gh.bound;
    let began = Instant::now();
    let make = || {
        // After a stop the calls share one time too, however many a report has.
        let left = match s.signalled {
            true => stopped_left(bound, began.elapsed()),
            false => bound,
        };
        handles(home, &facts.repo, left)
    };
    if s.signalled {
        gh.again = Some(&make);
    }
    // The handles are made before the report reads: it reads the branch's
    // changes through the code host's. With none, the list is unread, and
    // only the store is told below.
    let mut ports = make();
    let (code_host, tickets, blueprints) = match ports.as_mut() {
        Ok(p) => (
            Some(p.code_host.as_mut() as &mut dyn tehas_ports::CodeHost),
            Some(p.tickets.as_mut() as &mut dyn tehas_ports::Tickets),
            Some(p.blueprints.as_mut() as &mut dyn tehas_ports::Blueprints),
        ),
        Err(_) => (None, None, None),
    };
    let mut ask = Tried {
        issue,
        gh,
        code_host,
        tickets,
        blueprints,
    };
    let mut r = report(&facts, &mut ask);
    for line in &r.log {
        log(line);
    }
    let how = How {
        repo: facts.repo.clone(),
        issue,
        attempt: s.attempt,
        now,
        tries: gh.tries,
        retry_wait: gh.retry_wait,
        bound: gh.bound,
        again: gh.again,
        settling: Settling::of(s.signalled, s.stop.as_deref()),
        workdir: workdir.clone(),
        right: right.as_ref().and_then(|r| r.as_ref().ok()),
    };
    let w = match ports {
        Ok(p) => write(home, &how, &mut r, &facts, p),
        Err(why) => unsent(home, issue, &r, why),
    };
    let approved = after::approved(home, issue, s.attempt);
    if !r.refused_why.is_empty() {
        refused_notice(home, &facts, &r.refused_why);
    }
    let on_record = end(home, &r, &facts);
    // The notes are the only account of an end the store did not take.
    if on_record {
        clear_notes(home, issue);
    }
    let mut a = r.after.clone();
    let delivered = &mut a.ended.handoff_delivered;
    *delivered = delivered.map(|d| d || w.handed_off);
    let fault_kept = keep_end_fault(home, &facts, &a, w.handoff_failed.as_ref(), now);
    a.approved = approved;
    a.console = s.console.clone();
    a.status_cmd = s.status_cmd.clone();
    a.status_args = s.status_args.clone();
    a.workdir = workdir;
    a.stays = stays;
    after::after(home, &a);
    Reported {
        rc: if on_record && fault_kept { 0 } else { 70 },
        // The digest of the change carries its own number: the report
        // carries it and asks the site nothing, so one failed call cannot
        // lose the number in silence.
        pr: r.pr_number,
        refused: !r.refused_why.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        carries_handoff, fs, reported, right, world, Duration, Folders, Handles, Home, Instant,
        Kept, Mark, Path, Start, State,
    };
    use serde_json::json;

    /// The whole stop of a cycle has 300 seconds, so a docker that hangs is waited
    /// for less there than at the end of a cycle that ran out by itself.
    #[test]
    fn the_end_of_a_stopped_cycle_waits_seconds_for_a_docker_that_hangs() {
        let d = tehas_core::testdir::TestDir::new("apply-docker-hangs");
        let docker = d.join(tehas_core::testing::DOCKER_BIN);
        tehas_core::testing::write_exe(&docker, "#!/bin/sh\nexec sleep 60\n").unwrap();
        let began = Instant::now();
        let folders = Folders::of(&d.join("work/widget").to_string_lossy(), "", 7);
        let lock = d.join("7.lock");
        let _held = tehas_core::lock::try_lock(&lock).unwrap().unwrap();
        let docker_at = docker.to_str().unwrap();
        let why = right(docker_at, &folders, &lock, true).err();
        let most: Duration = tehas_core::sandbox::LISTED_AT_A_STOP.iter().sum();
        assert!(began.elapsed() < most + Duration::from_secs(2));
        assert_eq!(why, Some(Kept::Silent));
        // One that answers is believed after a stop as at any other end.
        for (name, there) in [("tehas-work-7", true), ("tehas-work-71", false)] {
            let says = format!("#!/bin/sh\necho {name}\n");
            tehas_core::testing::write_exe(&docker, says).unwrap();
            for signalled in [true, false] {
                let why = right(docker_at, &folders, &lock, signalled).err();
                assert_eq!(why.is_some(), there, "{name}");
            }
        }
    }

    #[test]
    fn a_handoff_counts_only_by_its_marker_on_the_first_line() {
        let marker = "<!-- pi-rukas:handoff issue=7 cap=verify-failed:develop -->";
        assert!(carries_handoff(
            &format!("{marker}\nTehas cycle handed off."),
            7
        ));
        // Quoted below the first line, the marker is text the agent wrote.
        assert!(!carries_handoff(
            "Tehas cycle handed off.\n\nIt wrote:\n{marker}",
            7
        ));
        // Another issue's marker is no handoff of this one.
        assert!(!carries_handoff(
            &format!("{marker}\nTehas cycle handed off."),
            8
        ));
        assert!(!carries_handoff("", 7));
    }

    /// The branch's changes come whole through the code host, the bot's
    /// own alone; a list the site cuts is no list, and the report parks the
    /// cycle as one whose pull requests could not be read.
    #[test]
    fn a_branch_list_that_is_cut_parks_as_unread() {
        use super::{report, Gh, Tried};
        use crate::facts::Facts;
        use crate::report::Ask;
        use std::time::Duration;
        use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op, World};
        use tehas_ports::{Actor, Caller, Scope, Site};
        let w = World::new()
            .change(9, "feature/x", |c| c.body("Fixes #7"))
            .change(10, "feature/y", |c| c.body("Fixes #7"))
            .change(11, "feature/z", |c| c.author("alice"));
        let gh = Gh {
            tries: 3,
            retry_wait: Duration::ZERO,
            bound: Duration::from_secs(5),
            again: None,
        };
        let by = Actor::Ours(Scope::Full);
        let tried = |h| Tried {
            issue: 7,
            gh,
            code_host: Some(h),
            tickets: None,
            blueprints: None,
        };
        let mut h = FakeSite::new(&w)
            .code_host(&by, Caller::new("test"))
            .unwrap();
        let prs = tried(h.as_mut()).prs("feature/x").expect("a whole list");
        assert_eq!(prs.len(), 1, "{prs:?}");
        assert_eq!(prs[0]["state"], "OPEN");
        assert_eq!(prs[0]["body"], "Fixes #7");
        let mut h = FakeSite::new(&w)
            .code_host(&by, Caller::new("test"))
            .unwrap();
        assert_eq!(
            tried(h.as_mut()).prs("feature/z"),
            Some(vec![]),
            "another's"
        );
        let cut = Faulty::new(FakeSite::new(&w)).on(Op::CodeHost(CodeHostOp::Changes), Fault::Cut);
        let mut h = cut.code_host(&by, Caller::new("test")).unwrap();
        let mut ask = tried(h.as_mut());
        assert_eq!(ask.prs("feature/x"), None);
        assert_eq!(cut.requests(), 1, "a cut list is not asked again");
        let result = json!({"schemaVersion": crate::runner::RESULT_SCHEMA, "issues": [
            {"issue": 7, "status": "handoff", "branch": "feature/x", "cap": "awaiting-human-merge"}]});
        let facts = json!({
            "issue": 7, "repo": "acme/widget", "signalled": false, "home": "/home/tehas",
            "rc": 10, "started": 1000, "now": 2620, "start": { "attempt": 1 },
            "files": {"result.json": result.to_string(), "runner_exit": "10\n"},
            "record": { "cycle": { "attempt": 1 } },
        });
        let f = Facts::from_json(&facts).expect("the facts read");
        let r = report(&f, &mut ask);
        assert_eq!(r.arm, "prs-unread", "{:?}", r.log);
    }

    /// The checks are those at the head of the pull request, asked for once:
    /// a queued one is there, and a read that fails says nothing.
    #[test]
    fn the_checks_of_the_pull_request_are_read_once_at_its_head() {
        use super::{Gh, Tried};
        use crate::report::Ask;
        use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op, World};
        use tehas_ports::{Actor, Caller, Check, CheckStatus, Overall, Scope, Site};
        let by = Actor::Ours(Scope::Full);
        let read = Op::CodeHost(CodeHostOp::Checks);
        for (queued, fault, want) in [
            (false, None, Some(Overall::None)),
            (true, None, Some(Overall::Pending)),
            (true, Some(Fault::Forbidden), None),
            (true, Some(Fault::Unreachable), None),
        ] {
            let mut w = World::new().change(9, "feature/x", |c| c.body("Fixes #7"));
            let mut h = FakeSite::new(&w)
                .code_host(&by, Caller::new("test"))
                .unwrap();
            let head = h.branch(&tehas_ports::Branch::new("feature/x").unwrap());
            if queued {
                let check = Check::new("build".to_string(), CheckStatus::Queued);
                w = w.check(&head.unwrap().unwrap(), check);
            }
            let site = Faulty::new(FakeSite::new(&w));
            let site = fault.into_iter().fold(site, |s, f| s.on(read, f));
            let mut h = site.code_host(&by, Caller::new("test")).unwrap();
            let gh = Gh {
                tries: 3,
                retry_wait: std::time::Duration::ZERO,
                bound: std::time::Duration::from_secs(5),
                again: None,
            };
            let mut ask = Tried {
                issue: 7,
                gh,
                code_host: Some(h.as_mut()),
                tickets: None,
                blueprints: None,
            };
            let prs = ask.prs("feature/x").expect("a whole list");
            assert_eq!(ask.checks(prs[0]["headCommit"].as_str().unwrap()), want);
            assert_eq!(site.calls(read), 1);
        }
    }

    /// The report names the cycle's own pull request, whose head is in the
    /// repository, or none.
    #[test]
    fn a_report_names_the_cycle_s_own_pull_request() {
        use super::{Gh, Tried};
        use crate::report::Ask;
        use std::time::Duration;
        use tehas_ports::fake::{FakeSite, World, FACTORY};
        use tehas_ports::{Actor, Caller, Scope, Site};
        for (login, ours) in [("mallory", false), (FACTORY, false), (FACTORY, true)] {
            let mut w = World::new().change(9, "feature/x", |c| {
                c.fork(true).author(login).body("Fixes #7")
            });
            if ours {
                w = w.change(10, "feature/x", |c| c.body("Fixes #7"));
            }
            let by = Actor::Ours(Scope::Full);
            let mut h = FakeSite::new(&w)
                .code_host(&by, Caller::new("test"))
                .unwrap();
            let mut ask = Tried {
                issue: 7,
                gh: Gh {
                    tries: 1,
                    retry_wait: Duration::ZERO,
                    bound: Duration::from_secs(5),
                    again: None,
                },
                code_host: Some(h.as_mut()),
                tickets: None,
                blueprints: None,
            };
            let prs = ask.prs("feature/x").expect("a whole list");
            let got: Vec<_> = prs.iter().map(|p| (&p["number"], &p["body"])).collect();
            let want = [(&json!(10), &json!("Fixes #7"))];
            assert_eq!(got, want[..usize::from(ours)], "{login}");
        }
    }

    /// The report reads the issue through the ports: its marks for the
    /// attention label, with the report's tries, and its text as the site
    /// holds it for a develop timeout's note, once.
    #[test]
    fn the_issue_is_read_through_the_ports_for_its_marks_and_its_text() {
        use super::{Gh, Tried};
        use crate::last_attempt::IssueBody;
        use crate::loose::Field;
        use crate::report::Ask;
        use std::time::Duration;
        use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
        use tehas_ports::{Actor, Caller, Mark, Scope, Site, State};
        let gh = Gh {
            tries: 3,
            retry_wait: Duration::ZERO,
            bound: Duration::from_secs(5),
            again: None,
        };
        fn of(site: &impl Site, gh: Gh<'_>) -> (Option<bool>, Option<IssueBody>) {
            let (by, c) = (Actor::Ours(Scope::Full), Caller::new("test"));
            let mut t = site.tickets(&by, c).unwrap();
            let mut b = site.blueprints(&by, c).unwrap();
            let mut tried = Tried {
                issue: 7,
                gh,
                code_host: None,
                tickets: Some(t.as_mut()),
                blueprints: Some(b.as_mut()),
            };
            (tried.attention(), tried.issue())
        }
        let held = World::new().ticket(7, |t| {
            t.text("Fix it.").mark(Mark::State(State::NeedsPerson))
        });
        let site = FakeSite::new(&held);
        let (marks, body) = of(&site, gh);
        assert_eq!(marks, Some(true));
        assert_eq!(
            body.map(|i| i.body),
            Some(Field::Str("Fix it.".to_string()))
        );
        let plain = World::new().ticket(7, |t| t.text("Fix it."));
        assert_eq!(of(&FakeSite::new(&plain), gh).0, Some(false));
        let down =
            Faulty::new(FakeSite::new(&plain)).on(Op::Tickets(TicketsOp::Ticket), Fault::Timeout);
        assert_eq!(of(&down, gh).0, None);
        assert_eq!(
            down.requests(),
            4,
            "three tries of the marks and one of the text"
        );
    }

    /// What the calls of a stopped report are given, `spent` after the
    /// first began: their own bound until four of it together are spent,
    /// two seconds apiece after that. The calls share four bounds, whatever
    /// their number, so the report of a stopped cycle cannot hang for
    /// seven of them.
    #[test]
    fn the_calls_of_a_stopped_report_share_four_of_their_bound() {
        use super::stopped_left;
        let s = Duration::from_secs;
        let bound = s(3);
        let mut spent = Duration::ZERO;
        let mut given = Vec::new();
        for _ in 0..6 {
            let left = stopped_left(bound, spent);
            given.push(left);
            spent += left;
        }
        assert_eq!(&given[..4], &[bound, bound, bound, bound]);
        assert!(given[4] <= s(2) && given[5] <= s(2), "{given:?}");
        let total: Duration = given.into_iter().sum();
        assert!(total <= s(16), "{total:?}");
    }

    thread_local! {
        /// The bound each handles call of the case below was given.
        static GIVEN: std::cell::RefCell<Vec<Duration>> = const { std::cell::RefCell::new(Vec::new()) };
        /// Whether the one call that hangs has hung yet.
        static HUNG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The bounds the report gave its calls, then `world::handles`; the
    /// first call hangs past three bounds of a stopped report, as a call
    /// the host answers never would.
    fn timed(home: &Path, repo: &str, left: Duration) -> tehas_ports::Got<Handles> {
        GIVEN.with(|g| g.borrow_mut().push(left));
        if !HUNG.with(|h| h.get()) {
            HUNG.with(|h| h.set(true));
            std::thread::sleep(Duration::from_millis(9200));
        }
        world::handles(home, repo, left)
    }

    /// The report of a stopped cycle shares the time through the sharing:
    /// after a first call that hangs past three bounds, the calls that
    /// follow are given less than a bound of their own, not the whole of
    /// it. Dropping `stopped_left` from `reported` makes this red.
    #[test]
    fn a_stopped_report_shares_the_time_after_a_call_that_hangs() {
        let _env = crate::testenv::handle()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let d = tehas_core::testdir::TestDir::new("apply-shared-bounds");
        let home = Home::new(d.path());
        for dir in ["libexec", "logs"] {
            fs::create_dir_all(d.join(dir)).unwrap();
        }
        fs::create_dir_all(home.cycles_dir()).unwrap();
        fs::create_dir_all(home.state_dir()).unwrap();
        tehas_core::testing::write_exe(
            d.join("libexec/store"),
            "#!/bin/sh\ncase $1 in\n  poll-begin) echo '{\"api\":1,\"ok\":true,\"at\":100}' ;;\n  journal-open) echo '{\"api\":1,\"ok\":true,\"actions\":[]}' ;;\n  cycle-show) echo '{\"api\":1,\"ok\":true,\"cycle\":null}' ;;\n  approval-current) echo '{\"api\":1,\"ok\":true,\"current\":null}' ;;\n  history-show) echo '{\"api\":1,\"ok\":true,\"rows\":[]}' ;;\n  *) echo \"{\\\"api\\\":1,\\\"verb\\\":\\\"$1\\\",\\\"ok\\\":true}\" ;;\nesac\n",
        )
        .unwrap();
        for (name, text) in [
            (
                "result.json",
                r#"{"schemaVersion":5,"issues":[{"issue":7,"status":"aborted","failedStep":"develop","branch":"","cap":""}]}"#,
            ),
            (
                "progress.json",
                r#"{"roles":[],"reason":"","reviewHeld":false}"#,
            ),
        ] {
            let p = home.cycle_note(7, name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
        }
        let w = tehas_ports::fake::World::new()
            .ticket(7, |t| t.title("T").mark(Mark::State(State::Running)));
        world::set(&w);
        GIVEN.with(|g| g.borrow_mut().clear());
        HUNG.with(|h| h.set(false));
        for (k, v) in [
            ("TEHAS_REPO", "acme/widget"),
            ("TEHAS_ANALYTICS", "off"),
            ("TEHAS_CYCLE_RETRY_WAIT", "0"),
            ("TEHAS_CYCLE_STOP_GH_WAIT", "3"),
        ] {
            std::env::set_var(k, v);
        }
        std::env::set_var("TEHAS_WORK_DIR", d.join("work/widget"));
        let s = Start {
            issue: 7,
            attempt: 1,
            rc: 10,
            started: 1000,
            signalled: true,
            by: "alice".into(),
            how: "approved".into(),
            approval_at: "900".into(),
            requeued: false,
            attention: false,
            now: Some(1060),
            console: "true".into(),
            status_cmd: "true".into(),
            status_args: vec![],
            stop: None,
        };
        let r = reported(d.path(), &s, timed);
        for k in [
            "TEHAS_REPO",
            "TEHAS_WORK_DIR",
            "TEHAS_ANALYTICS",
            "TEHAS_CYCLE_RETRY_WAIT",
            "TEHAS_CYCLE_STOP_GH_WAIT",
        ] {
            std::env::remove_var(k);
        }
        let given = GIVEN.with(|g| g.borrow().clone());
        assert!(r.rc == 0 || r.rc == 70, "the report ended: {}", r.rc);
        assert!(
            given.len() > 1,
            "the report made more than one call: {given:?}"
        );
        assert_eq!(
            given[0],
            Duration::from_secs(3),
            "the first call has its bound"
        );
        assert!(
            given[1..].iter().any(|l| *l < Duration::from_secs(3)),
            "after a call that hung past three bounds the rest share the time, \
             each still given a bound of its own: {given:?}"
        );
    }
}

/// Handles over a case's fake world, as the wiring makes them.
#[cfg(test)]
pub(crate) mod world {
    use super::Handles;
    use std::path::Path;
    use std::time::Duration;
    use tehas_ports::fake::{Fault, Faulty, Op, World};

    type Set = Option<(World, Option<(Op, Fault)>)>;

    thread_local! {
        static WORLD: std::cell::RefCell<Set> = const { std::cell::RefCell::new(None) };
    }

    /// The world the next handles of this thread are made on.
    pub fn set(w: &World) {
        WORLD.with(|c| *c.borrow_mut() = Some((w.clone(), None)));
    }

    /// [`set`], with `op` answering `fault`.
    pub fn set_faulty(w: &World, op: Op, fault: Fault) {
        WORLD.with(|c| *c.borrow_mut() = Some((w.clone(), Some((op, fault)))));
    }

    pub fn handles(_: &Path, _: &str, _: Duration) -> tehas_ports::Got<Handles> {
        use tehas_ports::{Actor, Caller, Scope, Site};
        let (w, fault) = WORLD
            .with(|w| w.borrow().clone())
            .expect("the case set its world");
        let mut site = Faulty::new(tehas_ports::fake::FakeSite::new(&w));
        if let Some((op, fault)) = fault {
            site = site.on(op, fault);
        }
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("work"));
        Ok(Handles {
            writes: Box::new(tehas_ports::Writer {
                tickets: site.ticket_writes(&by, c)?,
                blueprints: site.blueprint_writes(&by, c)?,
                code_host: site.code_host_writes(&by, c)?,
            }),
            tickets: site.tickets(&by, c)?,
            blueprints: site.blueprints(&by, c)?,
            code_host: site.code_host(&by, c)?,
            board: site.board(&by, c)?,
        })
    }
}

/// The one question of the merged line, on the ports' fake: the merged
/// change gives its time, and every other answer leaves `None`, which the
/// raise of `change.merged` answers with the line's end.
#[cfg(test)]
mod merge_time_tests {
    use super::*;
    use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op, World};
    use tehas_ports::{Actor, Caller, ChangeState, Scope, Site};

    fn host(world: &World) -> Box<dyn tehas_ports::CodeHost> {
        FakeSite::new(world)
            .code_host(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap()
    }

    #[test]
    fn the_merged_change_gives_its_time_and_nothing_else_answers() {
        let at = At::new(1_767_225_600);
        let merged = World::new().change(9, "feature/x", |c| {
            c.state(ChangeState::Merged {
                at,
                by: None,
                commit: None,
            })
        });
        let no = ChangeNo::new(9).unwrap();
        assert_eq!(merge_time(&mut *host(&merged), no), Some(at));
        // An open change answers nothing.
        let open = World::new().change(9, "feature/x", |c| c);
        assert_eq!(merge_time(&mut *host(&open), no), None);
        // A number the site does not know answers nothing.
        assert_eq!(
            merge_time(&mut *host(&merged), ChangeNo::new(11).unwrap()),
            None
        );
        // A read that fails answers nothing, as the port's silence does.
        let site = Faulty::new(FakeSite::new(&merged))
            .on(Op::CodeHost(CodeHostOp::Changes), Fault::Unreachable);
        let mut ch = site
            .code_host(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        assert_eq!(merge_time(&mut *ch, no), None);
    }
}

/// The report's writes of the ports, on the ports' fake: each a row of its
/// own in the journal of a stub store, tried as the bash tried them, and a
/// write the site may have taken read back by its kind's rule before it is
/// sent again.
#[cfg(test)]
mod ports_tests {
    use super::*;
    use crate::report::report;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;
    use tehas_core::testdir::TestDir;
    use tehas_ports::fake::{
        BlueprintsOp, Clock, CodeHostOp, FakeSite, Fault, Faulty, Op, TicketsOp, World, FACTORY,
    };
    use tehas_ports::{Actor, Blobs, Caller, Got, Refusal, Scope, Site, Writes};

    /// A store that logs its calls and answers each as the real one does.
    const STORE: &str = r#"#!/usr/bin/env bash
d=$(dirname "$0")
printf 'store %s\n' "$*" >>"$d/../calls.log"
if [ -f "$d/../store-fail" ] && [[ "$*" == $(cat "$d/../store-fail")* ]]; then
  echo "store: refused #7: not now" >&2
  exit 1
fi
case $1 in
  poll-begin) echo '{"api":1,"verb":"poll-begin","ok":true,"at":100}' ;;
  journal-record)
    while IFS='|' read -r w held; do case "$*" in *"$w"*) echo "$held"; exit ;; esac; done 2>/dev/null <"$d/../holds"
    n=$(($(cat "$d/../n" 2>/dev/null || echo 0) + 1)); echo "$n" >"$d/../n"
    echo "{\"api\":1,\"verb\":\"journal-record\",\"ok\":true,\"action\":$n}" ;;
  *) echo "{\"api\":1,\"verb\":\"$1\",\"ok\":true}" ;;
esac
"#;

    /// A port write, said beside the store's calls so their order shows. A
    /// comment it posts gets a number from 4001 on, as GitHub's ids are,
    /// unless `numbered` is false.
    struct Logged {
        inner: Box<dyn Writes>,
        log: PathBuf,
        numbered: bool,
        next: u64,
        /// The first edit of a ticket loses, as one another change beat.
        conflict_once: bool,
    }

    fn said_write(w: &Write) -> String {
        match w {
            Write::Mark { mark, .. } => format!("mark {mark:?}"),
            Write::Unmark { mark, .. } => format!("unmark {mark:?}"),
            Write::TicketNote { body, markers, .. } if markers.is_empty() => {
                format!("note {body:?}")
            }
            Write::TicketNote { body, markers, .. } => {
                let kinds: Vec<_> = markers.iter().map(|m| m.kind()).collect();
                format!("note {body:?} markers {kinds:?}")
            }
            Write::CommentChange { no, body, .. } => {
                format!("change-comment {} {body:?}", no.get())
            }
            Write::UnmarkChange { no, mark } => format!("change-unmark {} {mark:?}", no.get()),
            other => format!("{:?}", other.kind()),
        }
    }

    impl Writes for Logged {
        fn send(&mut self, w: &Write, files: &dyn Blobs) -> Got<Receipt> {
            let mut f = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.log)
                .unwrap();
            writeln!(f, "write {}", said_write(w)).unwrap();
            if matches!(w, Write::EditTicket { .. }) && std::mem::take(&mut self.conflict_once) {
                return Err(Outcome::Conflict(tehas_ports::Lost::Changed));
            }
            let mut got = self.inner.send(w, files);
            if let (true, Ok(Receipt::Comment(p))) = (self.numbered, &mut got) {
                self.next += 1;
                p.id = tehas_ports::CommentId::new((4000 + self.next).to_string());
            }
            got
        }
        fn read_only(&self) -> bool {
            false
        }
    }

    /// The host's clock and the seconds slept on it, which pass at once. A
    /// stop comes after `stop_at` of them.
    #[derive(Default)]
    struct Skips {
        slept: std::cell::Cell<u64>,
        stop_at: std::cell::Cell<Option<u64>>,
        stop: AtomicBool,
    }

    impl super::Clock for Skips {
        fn now(&self) -> i64 {
            tehas_core::time::now() + self.slept.get() as i64
        }
        fn sleep(&self, d: Duration) {
            self.slept.set(self.slept.get() + d.as_secs());
            if self.stop_at.get().is_some_and(|at| self.slept.get() >= at) {
                self.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    struct Host {
        dir: TestDir,
        clock: Skips,
    }

    impl Host {
        fn new(name: &str) -> Host {
            let dir = TestDir::new(&format!("apply-ports-{name}"));
            fs::create_dir_all(dir.join("libexec")).unwrap();
            tehas_core::testing::write_exe(dir.join("libexec/store"), STORE).unwrap();
            let clock = Skips::default();
            Host { dir, clock }
        }

        /// A site whose settle time is 60 seconds, and a report not stopped.
        fn settling(&self) -> Settling<'_> {
            Settling {
                seconds: 60,
                most: super::SETTLE_WAIT,
                stop: Some(&self.clock.stop),
                clock: &self.clock,
            }
        }

        fn calls(&self) -> Vec<String> {
            fs::read_to_string(self.dir.join("calls.log"))
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect()
        }

        /// The store names an open row in place of recording `write`.
        fn holds(&self, write: &Write) {
            self.answers(write, r#""held":{"action":3,"ended":100}"#);
        }

        /// The store gives no row for `write`.
        fn refuses(&self, write: &Write) {
            self.answers(write, r#""none":0"#);
        }

        fn answers(&self, write: &Write, with: &str) {
            let kept = serde_json::to_string(&tehas_core::journal::kept(write).unwrap()).unwrap();
            let line =
                format!("{kept}|{{\"api\":1,\"verb\":\"journal-record\",\"ok\":true,{with}}}\n");
            fs::write(self.dir.join("holds"), line).unwrap();
        }

        fn settles(&self) -> Vec<String> {
            let mut calls = self.calls();
            calls.retain(|c| c.starts_with("store journal-settle"));
            calls
        }

        fn count(&self, what: &str) -> usize {
            self.calls().iter().filter(|c| c.starts_with(what)).count()
        }

        /// The handles of `site`, the factory's own, every write logged and
        /// every comment numbered.
        fn handles(&self, site: &impl Site) -> Handles {
            self.handles_numbered(site, true)
        }

        fn handles_numbered(&self, site: &impl Site, numbered: bool) -> Handles {
            let (by, c) = (Actor::Ours(Scope::Full), Caller::new("report"));
            let writes = tehas_ports::Writer {
                tickets: site.ticket_writes(&by, c).unwrap(),
                blueprints: site.blueprint_writes(&by, c).unwrap(),
                code_host: site.code_host_writes(&by, c).unwrap(),
            };
            Handles {
                writes: Box::new(Logged {
                    inner: Box::new(writes),
                    log: self.dir.join("calls.log"),
                    numbered,
                    next: 0,
                    conflict_once: self.dir.join("conflict-once").exists(),
                }),
                tickets: site.tickets(&by, c).unwrap(),
                blueprints: site.blueprints(&by, c).unwrap(),
                code_host: site.code_host(&by, c).unwrap(),
                board: site.board(&by, c).unwrap(),
            }
        }

        /// The report's writer of issue 7 on `site`, three tries with no
        /// wait between them.
        fn writer(&self, site: &impl Site) -> Writer<'_> {
            Writer {
                ports: self.handles(site),
                home: self.dir.path(),
                repo: "a/b".to_string(),
                issue: 7,
                attempt: 1,
                started: Some(900),
                gh: Gh {
                    tries: 3,
                    retry_wait: Duration::ZERO,
                    bound: Duration::from_secs(10),
                    again: None,
                },
                settling: self.settling(),
                before: 5,
                poll_at: 0,
                no_row: false,
                unjournaled: false,
                owed_marks: 0,
                stuck: true,
                handed_off: false,
                last_failed: None,
                handoff_failed: None,
                handoff_maybe: false,
                owed: Vec::new(),
            }
        }
    }

    fn running() -> Mark {
        Mark::State(State::Running)
    }

    fn attention() -> Mark {
        Mark::State(State::NeedsPerson)
    }

    /// Issue 7, running, and pull request 9 of its branch, refreshing. The
    /// site's clock reads the host's, as a row's time is the host's.
    fn world() -> World {
        let now = Clock::following(|| At::new(tehas_core::time::now()));
        World::new()
            .on_clock(now)
            .ticket(7, |t| t.title("the issue").mark(running()))
            .change(9, "feature/issue-7-a", |c| {
                c.mark(Mark::State(State::Refreshing))
            })
    }

    fn marks_of_7(w: &World) -> Vec<Mark> {
        let site = FakeSite::new(w);
        let mut t = site.tickets(&Actor::Operator, Caller::new("test")).unwrap();
        let key = TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
        t.several(&[key]).pop().unwrap().1.unwrap().marks
    }

    fn notes_of_7(w: &World) -> usize {
        let site = FakeSite::new(w);
        let mut b = site
            .blueprints(&Actor::Operator, Caller::new("test"))
            .unwrap();
        b.comments(
            tehas_ports::BlueprintNo::new(7).unwrap(),
            Bound::new(50).unwrap(),
        )
        .unwrap()
        .items()
        .len()
    }

    #[test]
    fn a_change_of_marks_goes_mark_by_mark_each_a_row_named_by_its_cycle() {
        let h = Host::new("marks");
        let w = world();
        let mut writer = h.writer(&FakeSite::new(&w));
        assert!(writer.relabel(&[running()], &[attention()]));
        assert_eq!(marks_of_7(&w), vec![attention()]);
        let order: Vec<String> = h
            .calls()
            .into_iter()
            .filter(|c| c.starts_with("write") || c.starts_with("store journal-record"))
            .map(|c| c.split(" --").next().unwrap().to_string())
            .collect();
        assert_eq!(
            order,
            [
                "store journal-record",
                "write mark State(NeedsPerson)",
                "store journal-record",
                "write unmark State(Running)",
            ]
        );
        let record = h
            .calls()
            .into_iter()
            .find(|c| c.starts_with("store journal-record"))
            .unwrap();
        assert!(
            record.contains(r#""cycle":{"attempt":1,"issue":7}"#),
            "{record}"
        );
        assert!(record.contains("--write"), "{record}");
    }

    #[test]
    fn a_mark_the_site_refuses_is_tried_three_times_each_a_row_and_stops_the_rest() {
        let h = Host::new("marks-refused");
        let w = world();
        let site = Faulty::new(FakeSite::new(&w)).on(
            Op::Tickets(TicketsOp::Unmark),
            Fault::Refused(Refusal::Invalid),
        );
        let mut writer = h.writer(&site);
        let merge = Mark::State(State::AwaitingMerge);
        assert!(!writer.relabel(&[running()], std::slice::from_ref(&merge)));
        assert_eq!(h.count("write unmark"), 3);
        assert_eq!(h.count("store journal-record"), 4);
        assert_eq!(h.count("write mark"), 1);
        assert_eq!(
            writer.last_failed,
            Some(Failure::Answered(Outcome::Refused(Refusal::Invalid)))
        );
        assert_eq!(marks_of_7(&w), vec![running(), merge]);
    }

    /// A write whose question the industry does not know is refused every time:
    /// it is sent once.
    #[test]
    fn a_write_the_industry_does_not_know_is_sent_once() {
        use tehas_adapter_api::serve::{not_knowing, Served};
        let h = Host::new("marks-unknown");
        let w = world();
        let site = not_knowing(
            Faulty::new(FakeSite::new(&w)),
            Op::Tickets(TicketsOp::Unmark),
        );
        let site = Served::temp(std::sync::Arc::new(site))
            .expect("the sockets bind")
            .into_site(tehas_adapter_api::sockets::Socket::Cycle);
        let mut writer = h.writer(&site);
        assert!(!writer.relabel(&[running()], &[Mark::State(State::AwaitingMerge)]));
        assert_eq!(h.count("write unmark"), 1);
    }

    #[test]
    fn a_note_the_site_took_without_answering_is_read_back_and_not_sent_again() {
        let h = Host::new("note-took");
        let w = world();
        let site = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Tickets(TicketsOp::Note),
                Fault::TimeoutMaybe { applied: true },
            )
            .times(1);
        let mut writer = h.writer(&site);
        writer.comment("Tehas cycle stopped.");
        assert_eq!(h.count("write note"), 1);
        assert_eq!(notes_of_7(&w), 1);
        let settles = h.settles();
        assert_eq!(settles.len(), 2, "{settles:?}");
        assert!(settles[0].starts_with("store journal-settle --action 1 --result unknown"));
        assert_eq!(settles[1], "store journal-settle --action 1 --result ok");
    }

    /// The first note's answer is lost and the site makes it only after the
    /// read that looks for it at once: the read after the settle time finds
    /// it, so no second is sent.
    #[test]
    fn a_note_the_site_makes_after_the_settle_read_is_there_once() {
        let h = Host::new("note-late");
        let w = world();
        let site = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Tickets(TicketsOp::Note),
                Fault::TimeoutMaybe { applied: false },
            )
            .times(1)
            .when(Op::Blueprints(BlueprintsOp::Comments), 2, |w| {
                w.add_comment(7, FACTORY, "Tehas cycle stopped.")
                    .expect("issue 7 takes a comment");
            });
        let mut writer = h.writer(&site);
        writer.comment("Tehas cycle stopped.");
        assert_eq!(notes_of_7(&w), 1);
        assert_eq!(h.count("write note"), 1);
        let settles = h.settles();
        assert_eq!(settles.len(), 2, "{settles:?}");
        assert!(settles[1].ends_with("--action 1 --result ok"));
    }

    /// A note names its cycle by the start the store has, not by the time the
    /// lock was taken; a record of another attempt names none.
    #[test]
    fn a_kept_note_names_the_start_on_record_of_its_cycle() {
        let path = format!("{}/tests/fixtures/stop.json", env!("CARGO_MANIFEST_DIR"));
        let cases: Vec<Value> = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        let mut facts = cases[0]["facts"].clone();
        let cycle = serde_json::json!({"attempt": 2, "started_at": 1234});
        facts["record"] = serde_json::json!({"api": 1, "ok": true, "cycle": cycle});
        let f = Facts::from_json(&facts).unwrap();
        assert_ne!(f.started, 1234);
        assert_eq!(super::started_on_record(&f, 2), Some(1234));
        assert_eq!(super::started_on_record(&f, 3), None);
    }

    /// A lost note a stopped report cannot wait for is kept whole for the
    /// poll, a park's question with its choices; one of an earlier cycle is
    /// dropped as the next report begins.
    #[test]
    fn a_lost_note_is_kept_for_the_poll_with_its_text() {
        let h = Host::new("note-owed");
        fs::create_dir_all(Home::new(h.dir.path()).cycles_dir()).unwrap();
        let w = world();
        let site = Faulty::new(FakeSite::new(&w)).on(
            Op::Tickets(TicketsOp::Note),
            Fault::TimeoutMaybe { applied: false },
        );
        let mut writer = h.writer(&site);
        writer.settling.most = Duration::ZERO;
        writer.comment("Tehas cycle stopped.");
        writer.post_question("What now?", vec![], "retry,leave");
        let kept = tehas_core::owed::read(h.dir.path(), 7).unwrap();
        assert_eq!(kept.len(), 2);
        let Write::TicketNote { body, .. } = &kept[0].note else {
            panic!("{kept:?}");
        };
        assert_eq!(
            body,
            &tehas_ports::Body::Text("Tehas cycle stopped.".into())
        );
        assert_eq!((kept[0].attempt, &kept[0].offers), (1, &None));
        assert_eq!(kept[0].started, Some(900));
        assert_eq!(kept[1].offers.as_deref(), Some("retry,leave"));
        super::drop_owed(h.dir.path(), 7);
        assert_eq!(tehas_core::owed::read(h.dir.path(), 7), Ok(vec![]));
    }

    /// A report that cannot wait leaves the row open for the poll and sends
    /// nothing more: one of a stopped cycle, one on a site that names no
    /// settle time, and one stopped while it waits. It does not say that the
    /// note was not made, and a late landing stands alone.
    #[test]
    fn a_lost_note_a_report_cannot_wait_for_is_left_to_the_poll() {
        let whole = super::SETTLE_WAIT;
        for (name, seconds, most, stop_at, slept) in [
            ("stopped", 60, Duration::ZERO, None, 0),
            ("no-number", 600, whole, None, 0),
            ("stopped-in-wait", 60, whole, Some(5), 5),
        ] {
            let h = Host::new(&format!("note-left-{name}"));
            fs::create_dir_all(Home::new(h.dir.path()).cycles_dir()).unwrap();
            h.clock.stop_at.set(stop_at);
            let w = world();
            let site = Faulty::new(FakeSite::new(&w))
                .on(
                    Op::Tickets(TicketsOp::Note),
                    Fault::TimeoutMaybe { applied: false },
                )
                .times(1);
            let mut writer = h.writer(&site);
            writer.settling.seconds = seconds;
            writer.settling.most = most;
            let ((), said) = crate::after::holding(|| writer.comment("Tehas cycle stopped."));
            assert_eq!(h.clock.slept.get(), slept, "{name}");
            assert_eq!(h.count("write note"), 1, "{name}");
            let settles = h.settles();
            assert_eq!(settles.len(), 1, "{name}: {settles:?}");
            assert!(settles[0].contains("--result unknown"), "{settles:?}");
            let said = format!("{said:?}");
            assert!(!said.contains("not made"), "{name}: {said}");
            w.add_comment(7, FACTORY, "Tehas cycle stopped.").unwrap();
            assert_eq!(notes_of_7(&w), 1, "{name}");
        }
    }

    /// The waits of one report share its bound. The first lost note waits out
    /// the settle time; the second needs the whole of one again, and waits
    /// only where that much is left.
    #[test]
    fn the_waits_of_a_report_share_one_bound() {
        for (most, second_waits) in [(100, false), (130, true)] {
            let h = Host::new(&format!("note-shared-wait-{most}"));
            let w = world();
            let site = Faulty::new(FakeSite::new(&w))
                .on(
                    Op::Tickets(TicketsOp::Note),
                    Fault::TimeoutMaybe { applied: false },
                )
                .times(3);
            let mut writer = h.writer(&site);
            writer.gh.tries = 1;
            writer.settling.most = Duration::from_secs(most);
            writer.comment("One.");
            let first = h.clock.slept.get();
            assert!((50..=61).contains(&first), "{most}: {first}");
            // A write's end is stamped by the host's own clock, so the time
            // slept is taken off again: the second is lost now, not in the
            // first one's settle time.
            h.clock.slept.set(0);
            writer.comment("Two.");
            let second = h.clock.slept.get();
            assert_eq!(second > 0, second_waits, "{most}: {second}");
            assert!(first + second <= most, "{most}: {first} and {second}");
            assert_eq!(h.count("write note"), 2, "{most}");
            let settles = h.settles();
            let told = settles.iter().any(|s| s.contains("--action 2 --abandoned"));
            assert_eq!(told, second_waits, "{most}: {settles:?}");
        }
    }

    /// A park question lost after a stop may still land: no plain comment
    /// says the park beside it.
    #[test]
    fn a_question_lost_after_a_stop_gets_no_second_comment() {
        let h = Host::new("question-stopped");
        let w = world();
        let site = Faulty::new(FakeSite::new(&w)).on(
            Op::Tickets(TicketsOp::Note),
            Fault::TimeoutMaybe { applied: false },
        );
        let mut writer = h.writer(&site);
        writer.settling.most = Duration::ZERO;
        assert!(matches!(
            writer.post_question("What now?", vec![], "retry"),
            super::Posted::Maybe
        ));
        writer.settling.most = super::SETTLE_WAIT;
        assert!(matches!(
            writer.post_question("What now?", vec![], "retry"),
            super::Posted::No
        ));
    }

    /// A mark whose answer was lost goes again at once: made twice, it is
    /// there once. The first row stays open, as that one may still land.
    #[test]
    fn a_lost_mark_goes_again_at_once_and_its_first_row_stays_open() {
        let mark = Op::Tickets(TicketsOp::Mark);
        for (name, open) in [("once", 1), ("twice", 2)] {
            let h = Host::new(&format!("mark-lost-{name}"));
            let w = world();
            let mut site = Faulty::new(FakeSite::new(&w))
                .on(mark, Fault::TimeoutMaybe { applied: false })
                .times(1);
            if name == "twice" {
                // The second is made, and its answer lost too.
                site = site
                    .on(mark, Fault::TimeoutMaybe { applied: true })
                    .times(2);
            }
            let mut writer = h.writer(&site);
            assert!(writer.relabel(&[], &[attention()]), "{name}");
            assert_eq!(h.clock.slept.get(), 0, "{name}");
            assert_eq!(h.count("write mark"), 2, "{name}");
            let settles = h.settles();
            let left = settles.iter().filter(|s| s.contains("unknown")).count();
            assert_eq!((left, settles.len()), (open, 2), "{settles:?}");
        }
    }

    /// The take-off of a mark whose put-on may still land is not sent.
    #[test]
    fn a_mark_is_not_taken_off_while_its_putting_on_may_land() {
        let h = Host::new("mark-held");
        h.holds(&Write::Unmark {
            ticket: TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
            mark: running(),
        });
        let w = world();
        let mut writer = h.writer(&FakeSite::new(&w));
        assert!(!writer.relabel(&[running()], &[]));
        assert_eq!(h.count("write"), 0);
        assert!(!writer.unjournaled);

        // A finished cycle still says that its pull request waits: the
        // take-off alone is owed.
        let merge = Mark::State(State::AwaitingMerge);
        assert!(writer.relabel(&[running()], std::slice::from_ref(&merge)));
        assert_eq!(h.count("write unmark"), 0);
        let marks = marks_of_7(&w);
        assert!(marks.contains(&merge) && marks.contains(&running()));
    }

    /// The store down altogether at a cycle's end: each text goes once, its
    /// answer lost or not, no merge goes, and the log says that nobody looks
    /// for them.
    #[test]
    fn with_the_store_down_each_text_goes_once_and_no_merge() {
        store_down("store-down", 60, Duration::ZERO);
    }

    /// The same where the settle time is over before the second try: the read
    /// that finds no text gives no leave to send it again.
    #[test]
    fn with_the_store_down_a_short_settle_time_sends_no_text_twice() {
        store_down("store-down-short", 0, Duration::from_secs(3));
    }

    fn store_down(name: &str, seconds: u64, wait: Duration) {
        let h = Host::new(name);
        fs::write(h.dir.join("store-fail"), "poll-begin").unwrap();
        fs::create_dir_all(Home::new(h.dir.path()).cycles_dir()).unwrap();
        let w = world();
        let site = Faulty::new(FakeSite::new(&w)).on(
            Op::Tickets(TicketsOp::Note),
            Fault::TimeoutMaybe { applied: false },
        );
        let mut writer = h.writer(&site);
        writer.settling.seconds = seconds;
        writer.gh.retry_wait = wait;
        let ((), said) = crate::after::holding(|| {
            writer.comment("Tehas cycle stopped.");
            let asked = writer.post_question("Retry?", vec![], "retry");
            assert!(matches!(asked, super::Posted::Maybe));
            let merge = Write::MergeAs {
                no: ChangeNo::new(9).unwrap(),
                head: tehas_ports::CommitId::new("a".repeat(40)).unwrap(),
                base: tehas_ports::Branch::new("main").unwrap(),
                how: tehas_ports::MergeHow::Squash,
                subject: None,
                drop_head: false,
            };
            assert_eq!(writer.tried_send("merge", 9, &merge).0, Some(false));
        });
        let said = format!("{said:?}");
        assert_eq!(h.count("write note"), 2);
        assert_eq!(h.count("write"), 2);
        assert_eq!(h.count("store journal-record"), 0);
        assert_eq!(said.matches("no poll looks for it").count(), 2, "{said}");
        assert!(!said.contains("the next poll reads it"), "{said}");
        // Nothing is left for a poll to send again.
        assert_eq!(tehas_core::owed::issues(&h.dir), [0; 0]);
    }

    /// A read that began before the settle time and ended after it tells
    /// nothing of a write that is not there: what landed while it ran may be
    /// missing in it. A second read says it.
    #[test]
    fn a_read_counts_from_its_begin() {
        let h = Host::new("read-begin");
        let w = world();
        let read_again = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let again = read_again.clone();
        let site = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Tickets(TicketsOp::Note),
                Fault::TimeoutMaybe { applied: false },
            )
            .times(1)
            .when(Op::Blueprints(BlueprintsOp::Comments), 1, |_| {
                std::thread::sleep(Duration::from_secs(3));
            })
            .when(Op::Blueprints(BlueprintsOp::Comments), 2, move |_| {
                again.store(true, std::sync::atomic::Ordering::Relaxed);
            });
        let mut writer = h.writer(&site);
        writer.settling.seconds = 1;
        writer.settling.most = Duration::ZERO;
        writer.comment("Tehas cycle stopped.");
        assert!(read_again.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(h.count("write note"), 2);
    }

    /// The site did not take the note: said so by the read after the settle
    /// time, and sent again only then.
    #[test]
    fn a_note_the_site_did_not_take_is_closed_as_not_sent_and_sent_again() {
        let h = Host::new("note-lost");
        let w = world();
        let site = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Tickets(TicketsOp::Note),
                Fault::TimeoutMaybe { applied: false },
            )
            .times(1);
        let mut writer = h.writer(&site);
        writer.comment("Tehas cycle stopped.");
        assert_eq!(h.count("write note"), 2);
        assert_eq!(notes_of_7(&w), 1);
        let slept = h.clock.slept.get();
        assert!((50..=61).contains(&slept), "{slept}");
        assert!(h
            .calls()
            .contains(&"store journal-settle --action 1 --abandoned".to_string()));
        assert!(h
            .calls()
            .contains(&"store journal-settle --action 2 --result ok".to_string()));
    }

    fn merge_9(w: &World) -> Write {
        Write::MergeAs {
            no: ChangeNo::new(9).unwrap(),
            head: w.head("feature/issue-7-a").unwrap(),
            base: tehas_ports::Branch::new("main").unwrap(),
            how: tehas_ports::MergeHow::Squash,
            subject: None,
            drop_head: true,
        }
    }

    /// A merge whose answer was lost and that the site makes after the read
    /// at once is found by the next one. Where the report cannot wait, on
    /// its last try or after a stop, it is unknown and never failed.
    #[test]
    fn a_merge_the_site_makes_after_the_first_read_never_reads_as_failed() {
        for (name, tries, most, want) in [
            ("waits", 3, super::SETTLE_WAIT, Some(true)),
            ("last-try", 1, Duration::from_secs(10), None),
            ("stopped", 1, Duration::ZERO, None),
        ] {
            let h = Host::new(&format!("merge-late-{name}"));
            let w = world();
            let merge = merge_9(&w);
            let site = Faulty::new(FakeSite::new(&w))
                .on(
                    Op::CodeHost(CodeHostOp::MergeAs),
                    Fault::TimeoutMaybe { applied: false },
                )
                .when(Op::CodeHost(CodeHostOp::Changes), 2, |w| {
                    w.merge_change(9, FACTORY);
                });
            let mut writer = h.writer(&site);
            writer.gh.tries = tries;
            writer.settling.most = most;
            let (got, said) = crate::after::holding(|| writer.tried_send("WARN: merge", 9, &merge));
            assert_eq!(got.0, want, "{name}: {said}");
            assert!(!said.contains("not made"), "{name}: {said}");
            assert_eq!(h.count("write MergeAs"), 1, "{name}");
            let open = h.settles().iter().all(|s| s.contains("unknown"));
            assert_eq!(open, want.is_none(), "{name}");
        }
    }

    /// A second merge that meets the first, landed after the settle time or
    /// into another base: the site's refusal counts only after one more read
    /// of the change.
    #[test]
    fn a_refused_second_merge_is_read_before_it_counts() {
        for (name, landed, want) in [("landed", true, Some(true)), ("open", false, Some(false))] {
            let h = Host::new(&format!("merge-second-{name}"));
            let w = world();
            let merge = merge_9(&w);
            let asks = Op::CodeHost(CodeHostOp::MergeAs);
            let site = Faulty::new(FakeSite::new(&w))
                .on(asks, Fault::TimeoutMaybe { applied: false })
                .times(1)
                .on(asks, Fault::Refused(Refusal::NotMergeable))
                .when(asks, 2, move |w| {
                    if landed {
                        w.merge_change(9, FACTORY);
                    }
                });
            let mut writer = h.writer(&site);
            assert_eq!(
                writer.tried_send("WARN: merge", 9, &merge).0,
                want,
                "{name}"
            );
            assert_eq!(h.count("write MergeAs"), 2, "{name}");
        }
    }

    /// A merge the journal cannot record is not sent: no row would hold it.
    #[test]
    fn a_merge_goes_with_a_row_or_not_at_all() {
        let h = Host::new("merge-unrecorded");
        fs::write(h.dir.join("store-fail"), "journal-record").unwrap();
        let w = world();
        let mut writer = h.writer(&FakeSite::new(&w));
        let merge = merge_9(&w);
        for _ in 0..2 {
            let got = writer.tried_send("WARN: merge", 9, &merge);
            assert_eq!(got, (Some(false), None));
        }
        assert_eq!(h.count("write"), 0);
    }

    /// Writes whose first merge is made, or not, and answered unread. A
    /// later one answers as the site does. `asked` counts them all.
    struct Misread {
        inner: Box<dyn Writes>,
        made: bool,
        asked: Arc<AtomicUsize>,
    }

    impl Writes for Misread {
        fn send(&mut self, w: &Write, files: &dyn Blobs) -> Got<Receipt> {
            if self.asked.fetch_add(1, Ordering::SeqCst) == 0 {
                if self.made {
                    self.inner.send(w, files)?;
                }
                return Err(Outcome::Unread(tehas_ports::Unread::Inconsistent));
            }
            self.inner.send(w, files)
        }
        fn read_only(&self) -> bool {
            false
        }
    }

    /// A merge answered unread is never sent again on that answer: the
    /// change is read first. Merged at the row's head, the write is done
    /// and sent once. Not told by a read, it is sent once and left
    /// unknown. Only a change the read shows unmerged is merged again, its
    /// first row closed before, after the settle time and the rest of its
    /// call.
    #[test]
    fn an_unread_merge_is_settled_by_a_read_of_its_change_before_any_second() {
        let site_answers = Receipt::Merged(None);
        for (name, made, reads, want, sent) in [
            ("merged", true, true, (Some(true), None), 1),
            ("untold", true, false, (None, None), 1),
            ("unmerged", false, true, (Some(true), Some(site_answers)), 2),
        ] {
            let w = world();
            let h = Host::new(&format!("merge-{name}"));
            let mut site = Faulty::new(FakeSite::new(&w));
            if !reads {
                site = site.on(Op::CodeHost(CodeHostOp::Changes), Fault::Unreachable);
            }
            let mut writer = h.writer(&site);
            let asked = Arc::new(AtomicUsize::new(0));
            writer.ports.writes = Box::new(Misread {
                inner: writer.ports.writes,
                made,
                asked: asked.clone(),
            });
            let merge = Write::MergeAs {
                no: ChangeNo::new(9).unwrap(),
                head: w.head("feature/issue-7-a").unwrap(),
                base: tehas_ports::Branch::new("main").unwrap(),
                how: tehas_ports::MergeHow::Squash,
                subject: None,
                drop_head: true,
            };
            assert_eq!(writer.tried_send("WARN: merge", 9, &merge), want, "{name}");
            assert_eq!(asked.load(Ordering::SeqCst), sent, "{name}");
            let slept = h.clock.slept.get();
            assert_eq!(slept >= 80, name == "unmerged", "{name}: {slept}");
            let settles: Vec<String> = h
                .calls()
                .into_iter()
                .filter(|c| c.starts_with("store journal-settle"))
                .collect();
            let last = settles.last().expect("a settle");
            match name {
                "merged" => assert!(last.contains("--action 1 --result ok"), "{settles:?}"),
                "untold" => assert!(last.contains("--result unknown"), "{settles:?}"),
                _ => {
                    assert!(settles[1].contains("--action 1 --abandoned"), "{settles:?}");
                    assert!(last.contains("--action 2 --result ok"), "{settles:?}");
                }
            }
        }
    }

    #[test]
    fn a_note_no_read_can_settle_is_left_unknown_and_not_sent_again() {
        let h = Host::new("note-unread");
        let w = world();
        let site = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Tickets(TicketsOp::Note),
                Fault::TimeoutMaybe { applied: true },
            )
            .on(Op::Blueprints(BlueprintsOp::Comments), Fault::Unreachable);
        let mut writer = h.writer(&site);
        writer.comment("<!-- pi-rukas:handoff issue=7 cap=x -->\nHanded off.");
        assert_eq!(h.count("write note"), 1);
        assert_eq!(h.count("store journal-settle"), 1);
        assert!(writer.handoff_maybe);
    }

    #[test]
    fn a_write_the_journal_cannot_record_is_made_with_no_row() {
        let h = Host::new("unrecorded");
        fs::write(h.dir.join("store-fail"), "journal-record").unwrap();
        let w = world();
        let mut writer = h.writer(&FakeSite::new(&w));
        writer.comment("Tehas cycle stopped.");
        assert!(writer.unjournaled);
        assert_eq!(h.count("write note"), 1);
        assert_eq!(notes_of_7(&w), 1);
        assert_eq!(h.count("store journal-settle"), 0);
    }

    /// A journal that says no lets a comment go, and no write that another
    /// could undo: a mark of the issue, a mark of its pull request, the note
    /// in the issue's text. The issue keeps its running mark, by which the
    /// next poll goes on.
    #[test]
    fn a_state_or_an_edit_the_journal_cannot_record_is_not_made() {
        for verb in ["poll-begin", "journal-record", "journal-attempt"] {
            let h = Host::new(&format!("told-no-{verb}"));
            fs::write(h.dir.join("store-fail"), verb).unwrap();
            let w = world();
            let mut writer = h.writer(&FakeSite::new(&w));
            assert!(!writer.relabel(&[running()], &[attention()]), "{verb}");
            writer.refresh_off("9");
            let edit = Write::EditTicket {
                ticket: writer.ticket(),
                title: Some("Another".into()),
                text: None,
                markers: tehas_ports::MarkerEdit::default(),
                since: tehas_ports::Revision::new("1"),
            };
            writer.tried_send("edit", 7, &edit);
            writer.comment("Tehas cycle stopped.");
            let wrote: Vec<String> = h
                .calls()
                .into_iter()
                .filter(|c| c.starts_with("write"))
                .collect();
            assert_eq!(wrote.len(), 1, "{verb}: {wrote:?}");
            assert!(wrote[0].starts_with("write note"), "{verb}: {wrote:?}");
            assert_eq!(marks_of_7(&w), vec![running()], "{verb}");
        }
    }

    #[test]
    fn a_comment_on_the_pull_request_and_its_refreshing_mark_go_to_the_change() {
        let h = Host::new("change");
        let w = world();
        let mut writer = h.writer(&FakeSite::new(&w));
        writer.pr_comment("https://github.com/a/b/pull/9", "Refreshed.");
        writer.refresh_off("9");
        assert_eq!(h.count("write change-comment 9"), 1);
        assert_eq!(h.count("write change-unmark 9 State(Refreshing)"), 1);
        let site = FakeSite::new(&w);
        let mut c = site
            .code_host(&Actor::Operator, Caller::new("test"))
            .unwrap();
        let change = c
            .change(ChangeNo::new(9).unwrap(), Bound::new(50).unwrap())
            .unwrap();
        assert!(change.digest.marks.is_empty());
        assert_eq!(change.comments.len(), 1);
    }

    #[test]
    fn a_refreshing_mark_the_site_may_have_taken_off_is_read_on_the_change() {
        let h = Host::new("change-unread");
        let w = world();
        let site = Faulty::new(FakeSite::new(&w))
            .on(
                Op::CodeHost(CodeHostOp::UnmarkChange),
                Fault::Server { applied: true },
            )
            .times(1);
        let mut writer = h.writer(&site);
        writer.refresh_off("9");
        assert_eq!(h.count("write change-unmark"), 1);
        // It is off, by this write or by a person: the row stays open, for the
        // lost one may still land.
        let settles = h.settles();
        assert_eq!(settles.len(), 1, "{settles:?}");
        assert!(settles[0].contains("--result unknown"), "{settles:?}");
    }

    #[test]
    fn a_pull_request_no_number_names_is_said_and_nothing_is_sent() {
        let h = Host::new("change-none");
        let w = world();
        let mut writer = h.writer(&FakeSite::new(&w));
        writer.refresh_off("x");
        writer.pr_comment("not a link", "Refreshed.");
        assert_eq!(h.count("write"), 0);
        assert_eq!(h.count("store"), 0);
    }

    /// Park case 5 of the fixtures, a step failed for an ordinary reason,
    /// written on `site` with `tries` tries.
    fn park(h: &Host, site: &impl Site, tries: u32) -> Written {
        case(h, site, "park", 5, tries)
    }

    /// Case `n` of fixture suite `suite`, its report written on `site`.
    fn case(h: &Host, site: &impl Site, suite: &str, n: usize, tries: u32) -> Written {
        case_with(h, site, suite, n, tries, true, false)
    }

    /// [`case`], its comments numbered or not, and its end put on record
    /// after the writes when `record_end`, as the binary's report does.
    fn case_with(
        h: &Host,
        site: &impl Site,
        suite: &str,
        n: usize,
        tries: u32,
        numbered: bool,
        record_end: bool,
    ) -> Written {
        let path = format!("{}/tests/fixtures/{suite}.json", env!("CARGO_MANIFEST_DIR"));
        let cases: Vec<Value> = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        let c = &cases[n];
        let mut facts = Facts::from_json(&c["facts"]).unwrap();
        // The report reads its addresses back on a site of the fixture's
        // project.
        facts.site = crate::facts::ReportSite(Some(std::sync::Arc::new(
            tehas_ports::fake::FakeSite::new(&tehas_ports::fake::World::new().named("acme/widget")),
        )));
        let mut ask = crate::report::Given(c["facts"]["github"].clone());
        let mut r = report(&facts, &mut ask);
        let how = How {
            repo: facts.repo.clone(),
            issue: 7,
            attempt: 1,
            now: 5,
            tries,
            retry_wait: Duration::ZERO,
            bound: Duration::from_secs(10),
            again: None,
            settling: h.settling(),
            workdir: h.dir.join("work").to_string_lossy().into_owned(),
            right: None,
        };
        let w = write(
            h.dir.path(),
            &how,
            &mut r,
            &facts,
            h.handles_numbered(site, numbered),
        );
        if record_end {
            end(h.dir.path(), &r, &facts);
        }
        w
    }

    /// The report names the opens of unknown end, a title in code marks so
    /// that it calls no one, and says nothing where there are none.
    #[test]
    fn the_opens_of_unknown_end_are_named_on_the_issue() {
        let text = fs::read_to_string(format!(
            "{}/tests/fixtures/park.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        let mut facts = Facts::from_json(&cases[5]["facts"]).unwrap();
        assert_eq!(super::opens_unknown(&facts), None);
        let none = crate::facts::File::Text("null".into());
        facts.files.insert("opens-unknown.json".into(), none);
        let said = super::opens_unknown(&facts).unwrap();
        assert!(
            said.contains("not known whether it opened an issue"),
            "{said}"
        );
        let kept = serde_json::json!(["A new issue", "Ask `@alice`"]).to_string();
        facts
            .files
            .insert("opens-unknown.json".into(), crate::facts::File::Text(kept));
        let said = super::opens_unknown(&facts).unwrap();
        assert!(said.contains("- `A new issue`"), "{said}");
        assert!(!said.contains("@alice"), "{said}");
    }

    #[test]
    fn a_secret_is_not_in_the_title_of_an_open_of_unknown_end() {
        let name = "apply::ports_tests::a_secret_is_not_in_the_title_of_an_open_of_unknown_end";
        let secret = "first-half-4417\nsecond-half-9026";
        if !crate::testenv::has_secret(name, secret) {
            return;
        }
        let titles = serde_json::json!([format!("A {}", secret.replace('\n', "\r\n")), "B"]);
        let facts = serde_json::json!({"issue": 7, "repo": "acme/widget", "home": "/home/tehas",
            "rc": 10, "started": 1000, "now": 2000, "signalled": false, "start": {"attempt": 1},
            "files": {"opens-unknown.json": titles.to_string()}});
        let said = super::opens_unknown(&Facts::from_json(&facts).unwrap()).unwrap();
        assert!(said.ends_with("\n\n- `A ***`\n- `B`"), "{said}");
    }

    /// The calls that start with one of `of`, cut at the first ` --` or ` <<<`.
    fn order(h: &Host, of: &[&str]) -> Vec<String> {
        h.calls()
            .into_iter()
            .filter(|c| of.iter().any(|o| c.starts_with(o)))
            .map(|c| {
                let marked = c.ends_with("markers [Park, Question]");
                let c = c.split(" <<<").next().unwrap();
                let c = c.split(" Text(").next().unwrap();
                let c = c.split(" --").next().unwrap();
                if marked {
                    format!("{c} question")
                } else {
                    c.to_string()
                }
            })
            .collect()
    }

    #[test]
    fn a_park_goes_marks_record_question_asked_mark_and_the_end() {
        let h = Host::new("park");
        let w = world();
        // Case 5 with its end put on record after the writes, as the
        // binary's report does: the park's order ends with its record.
        case_with(&h, &FakeSite::new(&w), "park", 5, 3, true, true);
        assert_eq!(
            order(
                &h,
                &["write", "store park", "store question", "store cycle-end"]
            ),
            [
                "write mark State(NeedsPerson)",
                "store park 7",
                "write note question",
                "store question-asked 7",
                "write mark State(Question)",
                "write unmark State(Running)",
                "store cycle-end 7",
            ]
        );
        assert_eq!(
            marks_of_7(&w),
            vec![attention(), Mark::State(State::Question)]
        );
    }

    #[test]
    fn a_handoff_that_waits_for_a_merge_marks_the_issue_and_says_so_on_both() {
        let h = Host::new("handoff");
        let w = world();
        case(&h, &FakeSite::new(&w), "handoff", 6, 3);
        assert_eq!(
            order(&h, &["write"]),
            [
                "write mark State(AwaitingMerge)",
                "write unmark State(Running)",
                "write note",
                "write change-comment 9",
            ]
        );
        assert!(h
            .calls()
            .iter()
            .any(|c| c.starts_with("write note Text(\"Tehas cycle finished:")));
        assert_eq!(marks_of_7(&w), vec![Mark::State(State::AwaitingMerge)]);
    }

    #[test]
    fn a_journal_that_fails_at_any_step_is_asked_no_more_and_said_once() {
        for verb in ["poll-begin", "journal-record", "journal-attempt"] {
            let h = Host::new(&format!("journal-{verb}"));
            fs::write(h.dir.join("store-fail"), verb).unwrap();
            let w = world();
            let mut writer = h.writer(&FakeSite::new(&w));
            let (_, said) = after::holding(|| {
                assert!(!writer.relabel(&[running()], &[attention()]));
                writer.comment("Tehas cycle stopped.");
            });
            assert!(writer.unjournaled, "{verb}");
            // Said once for the whole report, the word the store and the
            // manual name: every later comment goes with no row in silence.
            assert_eq!(
                said.matches(
                    "WARN: the journal will not record the report of #7: its labels and its edit of the issue are not made"
                )
                .count(),
                1,
                "{verb}: {said}"
            );
            assert_eq!(
                h.count(&format!("store {verb}")),
                1,
                "{verb}: {:#?}",
                h.calls()
            );
            assert_eq!(h.count("write"), 1, "{verb}");
            assert_eq!(marks_of_7(&w), vec![running()], "{verb}");
        }
    }

    #[test]
    fn the_question_goes_with_its_markers_beside_it_and_its_record_keeps_its_ids_and_sum() {
        let h = Host::new("park-question");
        let w = world();
        park(&h, &FakeSite::new(&w), 3);
        let calls = h.calls();
        let q = calls
            .iter()
            .find(|c| c.ends_with("markers [Park, Question]"))
            .unwrap();
        assert!(
            !q.contains("tehas:park") && !q.contains("tehas:question"),
            "{q}"
        );
        let asked = calls
            .iter()
            .find(|c| c.starts_with("store question-asked"))
            .unwrap();
        assert!(asked.contains("--id 4001"), "{asked}");
        // The sum on record is of the text posted, without its markers.
        let text: String = q
            .strip_prefix("write note Text(")
            .and_then(|t| t.strip_suffix(") markers [Park, Question]"))
            .and_then(|t| serde_json::from_str(t).ok())
            .unwrap_or_else(|| panic!("{q}"));
        let sum = tehas_core::question::question_sum(&text);
        assert!(asked.contains(&format!("--body-sha {sum}")), "{asked}");
    }

    #[test]
    fn a_question_whose_id_the_store_cannot_keep_is_not_recorded_and_nothing_more_is_said() {
        let h = Host::new("park-unnumbered");
        let w = world();
        // The fake's own ids, "comment-3", are no number.
        case_with(&h, &FakeSite::new(&w), "park", 5, 3, false, false);
        assert_eq!(h.count("store question-asked"), 0);
        assert_eq!(h.count("write mark State(Question)"), 0);
        assert_eq!(h.count("write note"), 1, "{:#?}", h.calls());
        assert_eq!(marks_of_7(&w), vec![attention()]);
    }

    #[test]
    fn a_develop_timeout_leaves_its_note_beside_the_text_at_the_revision_read() {
        let h = Host::new("park-last-attempt");
        let w = world();
        case(&h, &FakeSite::new(&w), "park", 70, 3);
        let edit = h
            .calls()
            .into_iter()
            .find(|c| c.starts_with("write EditTicket"))
            .expect("the note is written");
        assert!(!edit.is_empty());
        let site = FakeSite::new(&w);
        let mut t = site.tickets(&Actor::Operator, Caller::new("test")).unwrap();
        let key = TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
        let one = std::num::NonZeroU32::new(1).unwrap();
        let read = t.ticket(&key, Depth::Last { notes: one }, None).unwrap();
        let note = read
            .markers
            .iter()
            .find_map(|m| match m {
                tehas_ports::Marker::LastAttempt(l) => Some(l.clone()),
                _ => None,
            })
            .expect("the ticket carries the note");
        assert!(
            note.note
                .starts_with("### The last attempt ran out of time"),
            "{}",
            note.note
        );
        assert_eq!(
            note.base.as_str(),
            crate::last_attempt::sha(read.text.trim())
        );
        // The text itself is not touched.
        assert!(!read.text.contains("last attempt"), "{}", read.text);
    }

    #[test]
    fn the_note_of_a_long_body_takes_the_sum_of_all_of_it() {
        let h = Host::new("park-last-attempt-long");
        // A ticket of a long body: the note's base is the sum of all of it.
        let long = "word ".repeat(200);
        let w = World::new()
            .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
            .ticket(7, |t| t.title("the issue").text(&long).mark(running()));
        case(&h, &FakeSite::new(&w), "park", 70, 3);
        let site = FakeSite::new(&w);
        let mut t = site.tickets(&Actor::Operator, Caller::new("test")).unwrap();
        let key = TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
        let one = std::num::NonZeroU32::new(1).unwrap();
        let read = t.ticket(&key, Depth::Last { notes: one }, None).unwrap();
        let base = read
            .markers
            .iter()
            .find_map(|m| match m {
                tehas_ports::Marker::LastAttempt(l) => Some(l.base.as_str().to_string()),
                _ => None,
            })
            .expect("the note is on");
        assert_eq!(base, crate::last_attempt::sha(long.trim()));
    }

    #[test]
    fn a_note_that_lost_to_another_change_of_the_issue_is_read_again_and_tried_once_more() {
        let h = Host::new("park-last-attempt-conflict");
        fs::write(h.dir.join("conflict-once"), "").unwrap();
        let w = world();
        case(&h, &FakeSite::new(&w), "park", 70, 3);
        assert_eq!(h.count("write EditTicket"), 2, "{:#?}", h.calls());
        let site = FakeSite::new(&w);
        let mut t = site.tickets(&Actor::Operator, Caller::new("test")).unwrap();
        let key = TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
        let one = std::num::NonZeroU32::new(1).unwrap();
        let read = t.ticket(&key, Depth::Last { notes: one }, None).unwrap();
        assert!(read
            .markers
            .iter()
            .any(|m| matches!(m, tehas_ports::Marker::LastAttempt(_))));
    }

    #[test]
    fn a_second_develop_timeout_on_the_same_text_offers_no_retry() {
        let h = Host::new("park-last-attempt-repeat");
        let w = world();
        case(&h, &FakeSite::new(&w), "park", 70, 3);
        let h2 = Host::new("park-last-attempt-repeat-2");
        case(&h2, &FakeSite::new(&w), "park", 70, 3);
        assert_eq!(h2.count("write EditTicket"), 0, "{:#?}", h2.calls());
        let said = h2
            .calls()
            .into_iter()
            .find(|c| c.starts_with("write note"))
            .unwrap();
        assert!(said.contains("twice on the same text"), "{said}");
        assert!(!said.ends_with("markers [Park, Question]"), "{said}");
    }

    /// Both writes of a stopped cycle's park may end unknown with no read to
    /// tell. The issue then still shows a person the park, or the running
    /// mark by which the next poll parks it.
    #[test]
    fn a_stopped_park_whose_mark_ends_unknown_is_never_left_without_a_mark() {
        let unread = |w: &World, op, applied| {
            Faulty::new(FakeSite::new(w))
                .on(Op::Tickets(op), Fault::TimeoutMaybe { applied })
                .on(Op::Tickets(TicketsOp::Several), Fault::Unreachable)
        };
        let h = Host::new("park-unmark-unknown");
        let w = world();
        park(&h, &unread(&w, TicketsOp::Unmark, true), 1);
        let marks = marks_of_7(&w);
        assert!(!marks.contains(&running()), "{marks:?}");
        assert!(marks.contains(&attention()), "{marks:?}");

        let h = Host::new("park-mark-unknown");
        let w = world();
        park(&h, &unread(&w, TicketsOp::Mark, false), 1);
        assert_eq!(marks_of_7(&w), vec![running()]);
        assert_eq!(h.count("write unmark"), 0);
    }

    #[test]
    fn a_label_change_that_failed_says_why() {
        let said = |op, fault| {
            let h = Host::new("marks-why");
            let site = Faulty::new(FakeSite::new(&world())).on(Op::Tickets(op), fault);
            let mut writer = h.writer(&site);
            after::holding(|| assert!(!writer.relabel(&[running()], &[attention()]))).1
        };
        let head = "WARN: label change on #7 failed: off State(Running), on State(NeedsPerson)";
        let late = said(TicketsOp::Unmark, Fault::Timeout);
        assert!(
            late.contains(&format!("{head}: timed out before sending")),
            "{late}"
        );
        // One that went out, and that the read after it did not find, may
        // still land.
        let lost = said(TicketsOp::Unmark, Fault::TimeoutMaybe { applied: false });
        assert!(
            lost.contains("a write on #7 may have been made") && !lost.contains("not made"),
            "{lost}"
        );
    }

    #[test]
    fn a_mark_that_stayed_is_said_in_the_question() {
        let h = Host::new("park-stuck");
        let w = world();
        let site = Faulty::new(FakeSite::new(&w)).on(
            Op::Tickets(TicketsOp::Mark),
            Fault::Refused(Refusal::Invalid),
        );
        park(&h, &site, 3);
        assert_eq!(h.count("write unmark"), 0);
        let q = h
            .calls()
            .into_iter()
            .find(|c| c.ends_with("markers [Park, Question]"))
            .unwrap();
        assert!(q.contains("could not be changed"), "{q}");
    }

    #[test]
    fn a_question_whose_mark_fails_is_taken_off_the_record_and_says_so() {
        let h = Host::new("park-withdraw");
        let w = world();
        // The park's own mark goes on; the question's does not.
        let site = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Tickets(TicketsOp::Mark),
                Fault::Refused(Refusal::Invalid),
            )
            .after(1);
        park(&h, &site, 3);
        let calls = order(&h, &["store question", "write note"]);
        assert_eq!(
            calls,
            [
                "write note question",
                "store question-asked 7",
                "store question-answered 7",
                "write note",
            ]
        );
        let boxes = format!("write note Text({BOXES:?})");
        assert!(h.calls().contains(&boxes), "{:#?}", h.calls());
        // The taking off names the comment it withdraws, though the order
        // cuts the line at its first flag.
        let lines = h.calls();
        let answered = lines
            .iter()
            .find(|c| c.starts_with("store question-answered"))
            .unwrap();
        assert!(
            answered.contains("--withdraw") && answered.contains("--id 4001"),
            "{answered}"
        );
    }

    /// The journal lets the question's mark not go: the question stays on
    /// record, the issue keeps its running mark by which the poll puts the
    /// other on, and nothing says that the choices do nothing. So it is where
    /// an open row holds the mark.
    #[test]
    fn a_question_whose_mark_the_journal_holds_back_stays_for_the_poll() {
        let mark = Mark::State(State::Question);
        for held in [true, false] {
            let h = Host::new(&format!("park-question-owed-{held}"));
            let on = Write::Mark {
                ticket: TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
                mark: mark.clone(),
            };
            match held {
                true => h.holds(&on),
                false => h.refuses(&on),
            }
            let w = world();
            park(&h, &FakeSite::new(&w), 3);
            assert_eq!(
                order(&h, &["write", "store question"]),
                [
                    "write mark State(NeedsPerson)",
                    "write note question",
                    "store question-asked 7",
                ]
            );
            assert_eq!(marks_of_7(&w), vec![running(), attention()], "{held}");
        }
    }

    #[test]
    fn a_park_the_store_will_not_take_asks_no_question() {
        let h = Host::new("park-unrecorded");
        fs::write(h.dir.join("store-fail"), "park 7").unwrap();
        let w = world();
        park(&h, &FakeSite::new(&w), 3);
        assert!(!h
            .calls()
            .iter()
            .any(|c| c.ends_with("markers [Park, Question]")));
        let said = h
            .calls()
            .into_iter()
            .find(|c| c.starts_with("write note"))
            .unwrap();
        assert!(said.contains("To retry, apply `tehas:ready`."), "{said}");
        // The park's marker goes beside the text, not in it.
        assert!(said.ends_with("markers [Park]"), "{said}");
        assert!(!said.contains("tehas:park"), "{said}");
    }

    /// The running mark goes off last here too: a report cut off before its
    /// comment leaves the issue to the poll, which says the end.
    #[test]
    fn a_park_that_asks_nothing_takes_the_running_mark_off_after_its_comment() {
        let h = Host::new("park-plain-order");
        fs::write(h.dir.join("store-fail"), "park 7").unwrap();
        park(&h, &FakeSite::new(&world()), 3);
        assert_eq!(
            order(&h, &["write"]),
            [
                "write mark State(NeedsPerson)",
                "write note",
                "write unmark State(Running)",
            ]
        );
    }

    #[test]
    fn after_a_stop_each_write_is_one_try() {
        let h = Host::new("park-stop");
        let w = world();
        let site =
            Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::Unmark), Fault::Timeout);
        park(&h, &site, 1);
        assert_eq!(h.count("write unmark"), 1);
    }

    #[test]
    fn after_a_stop_a_write_with_no_row_is_still_one_try_and_asks_no_settle() {
        // Stop and no row together: the journal's silence must not widen
        // the one try a stop leaves, and a row never made asks no settle.
        let h = Host::new("stop-no-row");
        fs::write(h.dir.join("store-fail"), "journal-record").unwrap();
        let w = world();
        let site = Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::Note), Fault::Timeout);
        let mut writer = h.writer(&site);
        writer.gh.tries = 1;
        writer.comment("Tehas cycle stopped.");
        assert_eq!(h.count("write note"), 1, "{:#?}", h.calls());
        assert_eq!(h.count("store journal-record"), 1);
        assert_eq!(h.count("store journal-settle"), 0);
    }

    #[test]
    fn a_handoff_the_site_would_not_take_keeps_its_answer_for_the_end() {
        let h = Host::new("handoff-failed");
        let w = world();
        let failed = Outcome::Unavailable {
            why: tehas_ports::Passing::Server,
            sent: Passed::No,
        };
        let site = Faulty::new(FakeSite::new(&w)).on(
            Op::Tickets(TicketsOp::Note),
            Fault::Server { applied: false },
        );
        let mut writer = h.writer(&site);
        writer.comment("<!-- pi-rukas:handoff issue=7 cap=x -->\nHanded off.");
        assert!(!writer.handed_off);
        assert!(
            matches!(
                writer.handoff_failed,
                Some(Failure::Answered(Outcome::Unavailable { .. }))
            ),
            "{:?} (not {failed:?})",
            writer.handoff_failed
        );
    }

    #[test]
    fn a_write_with_no_row_keeps_its_tries() {
        let h = Host::new("no-row-tries");
        fs::write(h.dir.join("store-fail"), "journal-record").unwrap();
        let w = world();
        let site = Faulty::new(FakeSite::new(&w)).on(
            Op::Tickets(TicketsOp::Note),
            Fault::Refused(Refusal::Invalid),
        );
        let mut writer = h.writer(&site);
        writer.comment("Tehas cycle stopped.");
        assert_eq!(h.count("write note"), 3);
        assert_eq!(h.count("store journal-settle"), 0);
    }

    /// The resilience test's cases of a cycle's report (the ports spec,
    /// "The resilience test", 1, 3 to 7, 10 and 11), over
    /// `Faulty<FakeSite>`: each write ends with its line or lands, none is
    /// sent twice, and the report goes on.
    mod resilience {
        use super::*;
        use tehas_ports::Pool;

        fn note_faulted(fault: Fault) -> Faulty<FakeSite> {
            Faulty::new(FakeSite::new(&world())).on(Op::Tickets(TicketsOp::Note), fault)
        }

        /// Every failure a note can answer that sent nothing: each try is a
        /// row of its own, no note lands, and what the site said is kept
        /// for the end.
        #[test]
        fn a_note_the_site_will_not_take_is_tried_and_left_with_its_answer() {
            let spent = Fault::Spent {
                pool: Pool::Writes,
                until: At::new(tehas_core::time::now() + 3600),
            };
            for fault in [
                Fault::Timeout,
                Fault::Unreachable,
                Fault::Forbidden,
                Fault::SignedOut,
                spent,
                Fault::Refused(Refusal::Invalid),
            ] {
                let h = Host::new("res-no");
                let site = note_faulted(fault);
                let mut writer = h.writer(&site);
                writer.comment("Tehas cycle stopped.");
                assert_eq!(notes_of_7(site.inner().world()), 0, "{fault:?}");
                assert_eq!(h.count("write note"), 3, "{fault:?}");
                assert_eq!(h.count("store journal-record"), 3, "{fault:?}");
                assert_eq!(
                    writer.last_failed,
                    Some(Failure::Answered(fault.outcome())),
                    "{fault:?}"
                );
                assert_eq!(
                    site.requests_by(&Actor::Ours(Scope::Full)),
                    site.requests(),
                    "{fault:?}"
                );
            }
        }

        /// A note that timed out, or found the site away, once lands on the
        /// next try, once.
        #[test]
        fn a_note_that_timed_out_once_lands_on_the_next_try() {
            for fault in [Fault::Timeout, Fault::Unreachable] {
                let h = Host::new("res-once");
                let site = note_faulted(fault).times(1);
                let mut writer = h.writer(&site);
                writer.comment("Tehas cycle stopped.");
                assert_eq!(notes_of_7(site.inner().world()), 1, "{fault:?}");
                assert_eq!(h.count("write note"), 2, "{fault:?}");
            }
        }

        /// A note that may have landed, whose read answers oddly, signed
        /// out or not in time, is left unknown and never sent again.
        #[test]
        fn a_note_whose_read_answers_oddly_is_never_sent_again() {
            for read in [
                Fault::Cut,
                Fault::Inconsistent,
                Fault::Repeated,
                Fault::Malformed,
                Fault::TooLarge,
                Fault::SignedOut,
                Fault::Timeout,
            ] {
                let h = Host::new("res-odd");
                let site = note_faulted(Fault::TimeoutMaybe { applied: true })
                    .on(Op::Blueprints(BlueprintsOp::Comments), read);
                let mut writer = h.writer(&site);
                writer.comment("Tehas cycle stopped.");
                assert_eq!(h.count("write note"), 1, "{read:?}");
                assert_eq!(notes_of_7(site.inner().world()), 1, "{read:?}");
                let settles = h.settles();
                assert_eq!(settles.len(), 1, "{read:?}: {settles:?}");
                assert!(
                    settles[0].starts_with("store journal-settle --action 1 --result unknown"),
                    "{read:?}"
                );
            }
        }

        /// A mark and an unmark forbidden or signed out: tried, left, and
        /// nothing of the issue changed.
        #[test]
        fn a_change_of_marks_forbidden_or_signed_out_changes_nothing() {
            for fault in [Fault::Forbidden, Fault::SignedOut] {
                let h = Host::new("res-marks");
                let w = world();
                let site = Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::Unmark), fault);
                let mut writer = h.writer(&site);
                assert!(!writer.relabel(&[running()], &[attention()]), "{fault:?}");
                assert_eq!(marks_of_7(&w), vec![running(), attention()], "{fault:?}");
                assert_eq!(writer.last_failed, Some(Failure::Answered(fault.outcome())));
            }
        }

        /// A read-only host: no request, no row, and the report goes on as
        /// after writes that answered nothing.
        #[test]
        fn a_read_only_host_sends_nothing_and_records_no_row() {
            let h = Host::new("res-ro");
            let w = world();
            let site = Faulty::new(FakeSite::new(&w));
            let mut writer = h.writer(&site);
            writer.ports.writes = Box::new(tehas_ports::ReadOnly);
            writer.comment("Tehas cycle stopped.");
            assert!(writer.relabel(&[running()], &[attention()]));
            assert_eq!(site.requests(), 0);
            assert_eq!(h.count("store journal-"), 0);
            assert_eq!(marks_of_7(&w), vec![running()]);
            assert_eq!(notes_of_7(&w), 0);
        }
    }
}
