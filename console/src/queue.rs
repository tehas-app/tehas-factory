//! `tehasbot status`: write the dashboard's data file, live/status.json.
//!
//! One snapshot of the queue as GitHub sees it (which issues are in line, being
//! worked on, waiting for a human, stopped, completed), whether the last poll
//! found no resources (live/dispatch.json).
//! Deterministic, no model. The dispatcher runs it at every
//! poll, and a cycle when it ends.
//!
//! Every read of the run goes on the tickets port: the adapter answers
//! GitHub, the port speaks tehas, and the list of issues and the count are
//! the site's search. Where the adapter host refuses the run's first
//! connection by closing it unread with nothing sent, past a bound or as
//! a caller it does not admit, which the run cannot tell apart, the run
//! asks once more after the host's own quiet limit (`once_more` below);
//! refused again, it says so and ends, and the next run asks again. Each call runs bounded. The snapshot's own reads go
//! through `attempt` below, which asks a read that failed on a passing
//! outcome once more when the run has the time for it (tehas_core::retry):
//! a second ask waits `READ_WAIT` again and is made only with room for it
//! under the status's bound, and one counter shared by the snapshot reads
//! of the run holds its retries. A read that failed otherwise, and every
//! read once the budget is spent, is told as it came.
//!
//! The run also writes live/platform.json (src/platform.rs), live/rukas.json
//! (ops/src/rukas.rs), live/epics.json
//! (src/epics.rs) and what the analytics program publishes (src/publish.rs),
//! and it refreshes the health file unless the poll ran it: the poll sets
//! TEHAS_FROM_POLL and runs health a moment later. Those last two happen at
//! every run, early ends included. TERM or INT is an early end: the read in hand
//! finishes, or dies with the group the signal went to, and nothing new starts.
//!
//! The snapshot says whether the factory is paused, from the host's own
//! flag: `paused: true` when it is set, and `pause: {flag}`, where `flag` is
//! {at, reason} written by tehas pause or null. The flag is read from this
//! host, so pausing needs no answer from GitHub. `by`, the account that set
//! the flag, stays out of the file: the page that reads it can be public.
//!
//! `planned` lists the open issues with tehas:plan or tehas:planning; `planning`
//! counts them.
//!
//! `completedCount` is how many closed issues carry tehas:shipped, counted by a
//! search of its own, so it keeps rising past the hundred items the `completed`
//! list holds. It is the whole number the search answered, or no key at all when
//! the search gave no such number, in which case the page counts the list. The
//! one statement of the bound is `count` below; host/docs/tools.md names the
//! same contract for a reader outside this repository.
//!
//! Unless TEHAS_ANALYTICS=off, it records the issue events awaiting, stopped,
//! merged and closed in the factory's analytics by comparing the snapshot with
//! the one it replaces (`events` below).
//!
//! A read of the snapshot that failed on a bad minute is asked once more
//! from the same call, when the run has the time for it
//! (tehas_core::retry, in `attempt` below): the time since the start of the
//! run plus READ_WAIT must stay under the status's bound with a ten second
//! margin to write the file. A read that timed out took that time and is
//! not asked again; one that failed at once is. One that
//! still failed says so with the outcome's own words in
//! a WARN line and goes on the host's record of failed GitHub calls
//! (tehas_core::adapter_fails). The snapshot is written with what was read: when
//! the read of the watched issues or of the issues closed in the events'
//! window failed or was cut, the lists of work (`queueAt`, `running`,
//! `queued`, `awaiting`, `stopped`, `planned`, `planning`) are the file's
//! before, and when the read of what closed them failed, `completedAt`,
//! `completed` and `completedCount` are. `stale` names each part kept so:
//! `queue` or `completed`. When the site refused such a read, `staleWhy`
//! says so in the port's own words for the refusal.
//! A watched list cut at its bound is named and its part is stale: the
//! lists never quietly hold a newest-first part of the queue. A closed
//! window cut at its bound asks once more narrowed to the watched marks,
//! and that read names the closed events the marks hold; a cut or failure
//! there is a WARN line naming both, and the run names no closed events.
//!
//! One read of the issues closed in the events' window serves both the
//! events and the shipped issues, which take their slice of it. The
//! shipped issues are read on their own only when that read failed or was
//! cut, or when the last completed read is older than the window. An issue
//! that leaves the lists of work during a run whose closed read was cut or
//! did not read has no closed event: the next run compares with a snapshot
//! that no longer lists it. A closed read that failed otherwise keeps the
//! lists, so that issue's event comes on the next run.
//!
//! Prints nothing but analytics warnings and WARN lines, on standard error. Exit 0 even when GitHub is down. Exit 78, before
//! GitHub is asked or anything is written, when a setting it needs is not set,
//! however it was started.

use crate::commands;
use crate::holds::REASON;
use crate::jq::{obj, J};
use crate::platform;
use crate::publish::{log, Analytics, Asked};
use crate::rukas;
use crate::shipped;
use crate::status::oneline;
use std::cell::Cell;
use std::env;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tehas_adapter_api::caller::{said_briefly, unknown_query};
use tehas_core::adapter_fails;
use tehas_core::file::{write_atomic, Temp};
use tehas_core::home::{Home, State as HomeState};
use tehas_core::queue_lists::{
    listed, slim, AWAITING, CLOSED_AT, COMPLETED, PLANNED, QUEUED, RUNNING, STOPPED,
};
use tehas_core::retry::{passing, Budget};
use tehas_core::served::Folders;
use tehas_core::time;
use tehas_ops::operator::operator_site_once;
use tehas_ports::{
    Act, At, Bound, ClosedTicket, Filter, Got, Mark, Outcome, State, TicketDigest, TicketKey,
    TicketState, TicketWrites, Tickets,
};

/// A read that has a bound: it hangs this long, then it failed.
const SEARCH_WAIT: Duration = Duration::from_secs(60);
/// A poll's dispatch.json is believed this long, in seconds.
const POLL_KEEP: i64 = 600;
/// A snapshot older than this is no snapshot to compare with: a change it
/// missed would be dated now.
const BEFORE_KEEP: i64 = 3600;
/// The window of issue events, in seconds: an older close or merge is not one.
const EVENT_WINDOW: i64 = 864_000;
/// The bound of the read of the watched open issues: the ceiling the lists
/// of work hold. More watched issues than this is a cut read: named with a
/// WARN, its part stale, never a silent newest-first list of this many.
/// `CLOSED_MOST` is the bound of the closed read: past it the window read
/// is cut and the marks read names what the marks hold. It holds more than
/// a page of shipped issues, so the shipped slice of that read sees its
/// own cut.
const QUEUE_MOST: u32 = 200;
const CLOSED_MOST: u32 = 1_000;
const MOST: NonZeroU32 = match NonZeroU32::new(QUEUE_MOST) {
    Some(n) => n,
    None => panic!("QUEUE_MOST is above 0"),
};
const CLOSED_BOUND: NonZeroU32 = match NonZeroU32::new(CLOSED_MOST) {
    Some(n) => n,
    None => panic!("CLOSED_MOST is above 0"),
};
const _: () = assert!(CLOSED_MOST as usize > shipped::PAGE);

/// The marks whose tickets the snapshot lists and counts: the states and
/// acts a person acts on. Their labels are the adapter's to name (its
/// table owns the words); the snapshot decides on marks alone.
const WATCHED: [Mark; 6] = [
    Mark::Act(Act::Approve),
    Mark::State(State::Running),
    Mark::State(State::AwaitingMerge),
    Mark::State(State::NeedsPerson),
    Mark::Act(Act::Plan),
    Mark::State(State::Planning),
];

/// How long one read may take before it is stopped: the bound of a search,
/// the slowest of them. The poll bounds the whole run as well.
const READ_WAIT: Duration = SEARCH_WAIT;

/// The bound the poll runs the status under (`Term::HOST` in the dispatch's
/// `apply/start.rs`) and the time kept off it for the write of the file: a
/// second ask is made only with room for [`READ_WAIT`] inside the margin.
const STATUS_BOUND: Duration = Duration::from_secs(120);
const WRITE_MARGIN: Duration = Duration::from_secs(10);

/// One read of the run on the tickets port, asked once more on a passing
/// failure (core's `passing`: a server error or a timeout, never a refusal
/// and never a spent pool) when the run has the time for it and `budget`
/// holds the retry. `start` is the start of the run: a second ask waits
/// `READ_WAIT` again and is made only with room for it under the status's
/// bound, so a read that timed out is asked once. Its answer, or None when it
/// failed. A failure says itself with the outcome's own words and goes on
/// the host's record of failed GitHub calls, as the read of what closed
/// the issues does; `part` names the part of the snapshot the file before
/// keeps for it, which the line then says.
fn attempt<T>(
    home: &Path,
    start: Instant,
    what: &str,
    part: Option<&str>,
    tickets: &mut dyn Tickets,
    budget: &mut Budget,
    read: impl Fn(&mut dyn Tickets) -> Got<T>,
) -> Option<T> {
    let mut got = read(&mut *tickets);
    // The time is asked of before the budget: a timed-out read spends nothing.
    if let Err(outcome) = &got {
        if passing(outcome)
            && start.elapsed() + READ_WAIT + WRITE_MARGIN <= STATUS_BOUND
            && budget.spend()
        {
            got = read(&mut *tickets);
        }
    }
    match got {
        Ok(got) => Some(got),
        Err(outcome) => {
            let mut line = format!(
                "WARN status: {what} was not read: {}",
                said_briefly(&outcome)
            );
            if part.is_some() {
                line.push_str(", its part of the snapshot is stale");
            }
            let line = tehas_core::text::trim(&line);
            log(&line);
            adapter_fails::note_read(home, time::now(), &outcome, unknown_query(&outcome));
            None
        }
    }
}

/// The open tickets that carry a mark of `marks`, each once, by number: one
/// list a mark, so one request a mark where each list fits a page. The site
/// narrows a list by one mark itself; a list of several it can only give by
/// walking every open ticket, which a large project cuts. A ticket on two
/// lists stands as the read that saw it last moved gave it. The bound is one
/// list's and the joined one's: past it the read is cut, never a part.
fn open_with_any(t: &mut dyn Tickets, marks: &[Mark], bound: Bound) -> Got<Vec<TicketDigest>> {
    let mut all: Vec<TicketDigest> = Vec::new();
    for mark in marks {
        let one = Filter {
            open: Some(true),
            carrying: vec![mark.clone()],
            ..Default::default()
        };
        for item in t.list(&one, bound)?.into_items() {
            match all.iter_mut().find(|held| held.key == item.key) {
                Some(held) if held.updated < item.updated => *held = item,
                Some(_) => {}
                None => all.push(item),
            }
        }
    }
    if all.len() > bound.get() as usize {
        return Err(Outcome::Unread(tehas_ports::Unread::Cut));
    }
    all.sort_by_key(|item| match &item.key {
        TicketKey::Number(n) => n.get(),
        _ => u64::MAX,
    });
    Ok(all)
}

/// Puts the shipped mark on each ticket of `lacking`, in order, each asked
/// once: a mark that could not be put on is left for the next run, which
/// decides it again while the ticket is in its read.
fn mark_shipped(tickets: &mut dyn TicketWrites, lacking: &[TicketKey]) {
    let mark = Mark::State(tehas_ports::State::Shipped);
    for key in lacking {
        let _ = tickets.mark(key, &mark);
    }
}

/// How far before the last completed read a read starts again, so a ticket
/// closed while that read ran, or a mark that failed then, is read again.
const SHIPPED_MARGIN: i64 = 3600;

/// Where a read of the shipped tickets starts with no usable read before:
/// a day back, so a busy factory's first read is not cut. Older shipped
/// tickets get their mark from tidy's own read.
const SHIPPED_FIRST: i64 = 24 * 3600;

/// The most tickets `completed` holds.
const COMPLETED_MOST: usize = shipped::PAGE;

/// Where this run's read of the shipped tickets starts: `SHIPPED_MARGIN`
/// before the `completedAt` of the file before, which a stale read keeps,
/// so a read that failed or was cut is asked again from the same time. With
/// no such time, or one after `now`, `SHIPPED_FIRST` before `now`.
fn shipped_since(previous: &J, now: i64) -> tehas_ports::At {
    let before = previous
        .get("completedAt")
        .as_str()
        .and_then(time::from_iso)
        .filter(|t| *t <= now);
    tehas_ports::At::new(match before {
        Some(t) => t - SHIPPED_MARGIN,
        None => now - SHIPPED_FIRST,
    })
}

/// `{number, title, url, createdAt, updatedAt, closedAt}` of a shipped
/// ticket, as `completed` lists it. None for a ticket with no number.
fn completed_item(t: &tehas_ports::ClosedTicket) -> Option<J> {
    let TicketKey::Number(n) = &t.digest.key else {
        return None;
    };
    let at = |a: tehas_ports::At| J::str(time::iso(a.secs()));
    Some(listed([
        J::num(n.get() as f64),
        J::str(t.digest.title.as_str()),
        J::str(t.digest.link.as_str()),
        at(t.digest.created),
        at(t.digest.updated),
        at(t.closed),
    ]))
}

/// `completed`: this read's shipped tickets, and the file before's that
/// this read does not name, newest closed first, at most `COMPLETED_MOST`.
/// A ticket stays listed after it is reopened until newer ones push it out.
fn completed_of(shipped: &[tehas_ports::ClosedTicket], previous: &J) -> Vec<J> {
    let mut list: Vec<J> = shipped.iter().filter_map(completed_item).collect();
    let named = |n: &J| list.iter().any(|m| m.get("number") == n.get("number"));
    let kept: Vec<J> = match previous.get(COMPLETED) {
        J::Arr(before) => before.iter().filter(|n| !named(n)).map(slim).collect(),
        _ => Vec::new(),
    };
    list.extend(kept);
    let closed = CLOSED_AT;
    list.sort_by(|a, b| b.get(closed).cmp(a.get(closed)));
    list.truncate(COMPLETED_MOST);
    list
}

/// The keys of the snapshot that rest on the list of issues, and on the read
/// of what closed them: when the read fails, the run keeps these keys of the
/// file before and says the part is stale.
const QUEUE_PART: [&str; 7] = [
    "queueAt", RUNNING, QUEUED, AWAITING, STOPPED, PLANNED, "planning",
];
const COMPLETED_PART: [&str; 3] = ["completedAt", COMPLETED, "completedCount"];

/// The snapshot with the parts named in `stale` taken from `previous`, the
/// file it replaces: a key that file did not have is left out, and a `queueAt`
/// or `completedAt` it did not have is its `generatedAt`. `stale` is written
/// beside them when it names a part.
fn carried(snap: J, previous: &J, stale: &[&str]) -> J {
    if stale.is_empty() {
        return snap;
    }
    let keys: Vec<&str> = stale
        .iter()
        .flat_map(|part| match *part {
            "queue" => QUEUE_PART.as_slice(),
            "completed" => COMPLETED_PART.as_slice(),
            _ => &[],
        })
        .copied()
        .collect();
    let J::Obj(fields) = snap else {
        return snap;
    };
    let mut out: Vec<(String, J)> = fields
        .into_iter()
        .filter(|(k, _)| !keys.contains(&k.as_str()))
        .collect();
    for k in keys {
        let was = match (previous.get(k), k) {
            (J::Null, "queueAt" | "completedAt") => previous.get("generatedAt"),
            (v, _) => v,
        };
        if !was.is_null() {
            out.push((k.to_string(), was.clone()));
        }
    }
    out.push((
        "stale".to_string(),
        J::Arr(stale.iter().map(|p| J::str(*p)).collect()),
    ));
    J::Obj(out)
}

/// The snapshot with `staleWhy`, the port's words for a read the site
/// refused, when a part of it is stale: the status then says why, not that
/// the site did not answer.
fn stale_why(snap: J, stale: &[&str], why: Option<&str>) -> J {
    match (snap, why) {
        (J::Obj(mut fields), Some(why)) if !stale.is_empty() => {
            fields.push(("staleWhy".to_string(), J::str(why)));
            J::Obj(fields)
        }
        (snap, _) => snap,
    }
}

/// Keeps in `why` the words of `outcome` for [`stale_why`] when it is the
/// run's first refusal: only a refusal, so a read that did not answer or
/// spent its budget is still said as a site that did not answer. A question
/// the industry does not know is kept over any of them.
fn note(why: &Cell<Option<&'static str>>, outcome: &Outcome) {
    if unknown_query(outcome) {
        return why.set(Some(tehas_ports::UNKNOWN_QUERY));
    }
    if matches!(outcome, Outcome::Refused(_)) && why.get().is_none() {
        why.set(Some(outcome.line()));
    }
}

/// The host's own switch, read without asking GitHub anything. Whether the
/// file is a flag at all is the answer of `tehas_core::pause`, so a file which is no flag
/// for the health file is no flag for the dashboard either; the fields then
/// keep this reader's own folding of the reason, which collapses a run of
/// control characters to one space where the reading gives each a space of its
/// own, and the page has always read it that way. A flag that cannot be read
/// counts as paused and has nothing to say for itself beyond that. `by` stays
/// out: the page can be public.
fn host_pause_flag(file: &Path) -> (J, bool) {
    let unread = || (obj(vec![("at", J::Null), ("reason", J::Null)]), true);
    let bytes = match tehas_core::pause::bytes(file) {
        Ok(None) => return (J::Null, false),
        Ok(Some(b)) => b,
        Err(_) => return unread(),
    };
    // A file no flag to the one reading holds the factory and says nothing more.
    if tehas_core::pause::parse(&bytes).state != "ok" {
        return unread();
    }
    let flag = std::str::from_utf8(&bytes).ok().and_then(J::parse);
    match flag.as_ref().map(|f| (f.get("at"), f.get("reason"))) {
        Some((J::Str(at), J::Str(reason))) if matches!(flag, Some(J::Obj(_))) => (
            obj(vec![
                ("at", J::str(at.clone())),
                (
                    "reason",
                    J::str(oneline(reason).chars().take(REASON).collect::<String>()),
                ),
            ]),
            true,
        ),
        _ => unread(),
    }
}

/// The model endpoint as the last poll found it, for the pages. A file older
/// than ten minutes is from a dispatcher that no longer gets that far.
fn no_resources(file: &Path, now: i64) -> bool {
    let doc = fs::read_to_string(file).ok().and_then(|t| J::parse(&t));
    doc.is_some_and(|d| {
        d.get("why").as_str() == Some("resources")
            && d.get("time")
                .as_str()
                .and_then(time::from_iso_jq)
                .is_some_and(|t| now - t < POLL_KEEP)
    })
}

/// The snapshot this one replaces, for the events: null when it is not one,
/// or too old.
fn before(file: &Path, now: i64) -> J {
    let doc = fs::read_to_string(file).ok().and_then(|t| J::parse(&t));
    match doc {
        Some(d @ J::Obj(_)) => {
            let at = d
                .get("generatedAt")
                .as_str()
                .and_then(time::from_iso_jq)
                .unwrap_or(0);
            if now - at < BEFORE_KEEP {
                d
            } else {
                J::Null
            }
        }
        _ => J::Null,
    }
}

/// The figure of the Shipped stage, published only as a whole number of
/// issues: nothing beyond what a JavaScript number holds exactly, 2^53 - 1
/// the largest. A reader, the business plugin's page, shows what this
/// publishes and rejects the rest, so the bound is stated once.
fn whole_count(n: u64) -> Option<J> {
    (n < 9_007_199_254_740_992).then(|| J::num(n as f64))
}

/// `{number, title, url, createdAt, updatedAt, closedAt}` of an open
/// ticket: no close time, which `completed` items alone carry. None for
/// a ticket no number names.
fn listed_ticket(d: &TicketDigest) -> Option<J> {
    let TicketKey::Number(n) = &d.key else {
        return None;
    };
    let at = |a: At| J::str(time::iso(a.secs()));
    Some(listed([
        J::num(n.get() as f64),
        J::str(d.title.as_str()),
        J::str(d.link.as_str()),
        at(d.created),
        at(d.updated),
        J::Null,
    ]))
}

/// `sort_by(.key)`, which keeps the order of equal keys.
fn sorted(mut list: Vec<J>, key: &str) -> Vec<J> {
    list.sort_by(|a, b| a.get(key).cmp(b.get(key)));
    list
}

/// The site's own answer for one list page: its whole link, or null where
/// no site stands to answer it. A page the site has none of never ends
/// the run; the reader shows no link for a null.
fn page_link(pages: Option<&dyn tehas_ports::Site>, filter: Filter) -> J {
    pages
        .and_then(|s| s.page(&tehas_ports::SitePage::Tickets(filter)))
        .map_or(J::Null, |l| J::str(l.as_str()))
}

/// What the snapshot is made of.
struct Facts<'a> {
    repo: &'a str,
    now: String,
    issues: &'a [TicketDigest],
    shipped: Vec<J>,
    count: Option<J>,
    /// The five links, as the site answered its pages: made by the caller,
    /// which has the site. A page the site answers None stands as null.
    links: J,
    flag: J,
    flag_paused: bool,
    no_resources: bool,
}

/// The file.
fn snapshot(f: &Facts) -> J {
    let open: Vec<&TicketDigest> = f
        .issues
        .iter()
        .filter(|d| d.state == TicketState::Open)
        .collect();
    let with = |keep: &dyn Fn(&[Mark]) -> bool| -> Vec<J> {
        open.iter()
            .filter(|d| keep(&d.marks))
            .filter_map(|d| listed_ticket(d))
            .collect()
    };
    let running = Mark::State(State::Running);
    let planned = sorted(
        with(&|h| h.contains(&Mark::Act(Act::Plan)) || h.contains(&Mark::State(State::Planning))),
        "number",
    );
    let mut completed = sorted(f.shipped.iter().map(slim).collect(), CLOSED_AT);
    completed.reverse();
    let planning = J::num(planned.len() as f64);
    let mut fields = vec![
        ("generatedAt", J::str(f.now.as_str())),
        ("queueAt", J::str(f.now.as_str())),
        ("completedAt", J::str(f.now.as_str())),
        ("repo", J::str(f.repo)),
        ("paused", J::Bool(f.flag_paused)),
        ("pause", obj(vec![("flag", f.flag.clone())])),
        ("noResources", J::Bool(f.no_resources)),
        (RUNNING, J::Arr(with(&|h| h.contains(&running)))),
        (
            QUEUED,
            J::Arr(sorted(
                with(&|h| h.contains(&Mark::Act(Act::Approve)) && !h.contains(&running)),
                "number",
            )),
        ),
        (
            AWAITING,
            J::Arr(with(&|h| h.contains(&Mark::State(State::AwaitingMerge)))),
        ),
        (
            STOPPED,
            J::Arr(with(&|h| {
                h.contains(&Mark::State(State::NeedsPerson)) && !h.contains(&running)
            })),
        ),
        (PLANNED, J::Arr(planned)),
        ("planning", planning),
        (COMPLETED, J::Arr(completed)),
    ];
    if let Some(n) = &f.count {
        fields.push(("completedCount", n.clone()));
    }
    fields.push(("links", f.links.clone()));
    obj(fields)
}

/// One event of the factory's analytics.
#[derive(Debug, PartialEq)]
struct Change {
    issue: String,
    event: &'static str,
    at: Option<i64>,
}

/// `.[$k]`'s numbers, of a snapshot.
fn numbers<'a>(snapshot: &'a J, key: &str) -> Vec<&'a J> {
    match snapshot.get(key) {
        J::Arr(list) => list
            .iter()
            .filter(|i| matches!(i, J::Obj(_)))
            .map(|i| i.get("number"))
            .filter(|n| matches!(n, J::Num(_)))
            .collect(),
        _ => Vec::new(),
    }
}

fn holds(list: &[&J], n: &J) -> bool {
    list.iter().any(|m| m.cmp(n).is_eq())
}

/// The issue events, from what changed since the snapshot before: newly
/// awaiting a merge or stopped, now; newly completed, merged at the time it was
/// closed; closed and not completed, having been in line, running or stopped
/// before, closed at that time. One that was awaiting a merge is not closed: the
/// search for completed work lags, and its merged comes when it catches up. A run
/// with no snapshot before it records only the merged and closed, which carry
/// their own time. Nothing older than EVENT_WINDOW.
fn events(now_snapshot: &J, was: &J, closed: &[ClosedTicket], now: i64) -> Vec<Change> {
    let mut out = Vec::new();
    if !was.is_null() {
        for (key, event) in [(AWAITING, "awaiting"), (STOPPED, "stopped")] {
            let old = numbers(was, key);
            for n in numbers(now_snapshot, key) {
                if !holds(&old, n) {
                    out.push(Change {
                        issue: n.text(),
                        event,
                        at: None,
                    });
                }
            }
        }
    }
    let recent = |t: i64| (t >= now - EVENT_WINDOW).then_some(t);
    let old_done = numbers(was, COMPLETED);
    for issue in now_snapshot.get(COMPLETED).items() {
        let new = was.is_null() || !holds(&old_done, issue.get("number"));
        let at = issue
            .get(CLOSED_AT)
            .as_str()
            .and_then(time::from_iso_jq)
            .and_then(recent);
        if let (true, Some(at)) = (new, at) {
            out.push(Change {
                issue: issue.get("number").text(),
                event: "merged",
                at: Some(at),
            });
        }
    }
    let done = numbers(now_snapshot, COMPLETED);
    let awaiting = numbers(was, AWAITING);
    let mut in_work = numbers(was, QUEUED);
    in_work.extend(numbers(was, RUNNING));
    in_work.extend(numbers(was, STOPPED));
    in_work.retain(|n| !holds(&awaiting, n));
    for t in closed {
        let TicketKey::Number(no) = &t.digest.key else {
            continue;
        };
        let n = J::num(no.get() as f64);
        if holds(&done, &n) || !(was.is_null() || holds(&in_work, &n)) {
            continue;
        }
        if let Some(at) = recent(t.closed.secs()) {
            out.push(Change {
                issue: n.text(),
                event: "closed",
                at: Some(at),
            });
        }
    }
    out
}

/// The events of one run, each asked of the program, and what is lost said:
/// the next run compares with this snapshot and does not ask again.
fn record(analytics: &Analytics, changes: &[Change]) {
    let start = Instant::now();
    let left = record_all(
        changes,
        analytics.wait(),
        || start.elapsed(),
        |c, keep| analytics.event(&c.issue, c.event, c.at, keep),
    );
    if left > 0 {
        log(&format!(
            "WARN analytics: {left} events of this run could not be kept and may be lost"
        ));
    }
}

/// Asks `call` for each event and returns how many are left with no answer
/// that they are written or kept. One the program refuses is one of them, and
/// says nothing of the others, which go on as before it. The program
/// keeps an event before it opens the database, so one whose call ran out of
/// time is written by a later call of it. After the first call that fails, or
/// one `limit` in all, the others are only kept (`true` to `call`), which
/// opens no database. The one that failed is kept once more: its failure does
/// not say whether it was. No call starts after three limits, so a database or
/// a disk that hangs delays the run by four at most.
fn record_all(
    changes: &[Change],
    limit: Duration,
    elapsed: impl Fn() -> Duration,
    mut call: impl FnMut(&Change, bool) -> Asked,
) -> usize {
    let mut keep = false;
    let mut refused = 0;
    for (n, c) in changes.iter().enumerate() {
        keep = keep || elapsed() >= limit;
        if !keep {
            match call(c, false) {
                Asked::Done => continue,
                Asked::Refused => {
                    refused += 1;
                    continue;
                }
                Asked::Failed => keep = true,
            }
        }
        if elapsed() >= limit * 3 {
            return refused + changes.len() - n;
        }
        match call(c, true) {
            Asked::Done => {}
            Asked::Refused => refused += 1,
            Asked::Failed => return refused + changes.len() - n,
        }
    }
    refused
}

/// What one read-only start left: the record as `read_only::results`
/// answered it, the fields of the start's file with the workspace and
/// change that `results` adds. Its fields are the cycle's, so the snapshot
/// passes them on unchanged and nothing here reads them.
struct StartRecord {
    text: String,
}

impl<'de> serde::de::Deserialize<'de> for StartRecord {
    /// A record is made only by reading a read answer back: raw text is no
    /// way in, so no hand can extend the list of starts. The text is the
    /// answer's object as it prints, as the plain string the record was
    /// before carried it.
    fn deserialize<D: serde::de::Deserializer<'de>>(d: D) -> Result<StartRecord, D::Error> {
        match <serde_json::Value as serde::de::Deserialize>::deserialize(d)? {
            serde_json::Value::Object(map) => Ok(StartRecord {
                text: serde_json::Value::Object(map).to_string(),
            }),
            _ => Err(serde::de::Error::custom("a read-only start is an object")),
        }
    }
}

/// The starts of a read-only instance, whole or none: every answer is read
/// back as a record, and an answer that is no record leaves no list at all,
/// as the read that predates this type left it when a record said nothing
/// it could read. The list reads back through the record type, so raw text
/// is no way in.
fn start_records<'de, D: serde::de::Deserializer<'de>>(d: D) -> Result<Vec<StartRecord>, D::Error> {
    <Vec<StartRecord> as serde::de::Deserialize>::deserialize(d)
}

/// The starts a read-only instance lists. Err is the line to log when the
/// start records cannot be read: the status then lists none, and says why.
fn read_only_starts(home: &Path, work: &str) -> Result<Vec<StartRecord>, String> {
    let results = tehas_core::read_only::results(home, work).map_err(|e| {
        format!(
            "WARN {} cannot be read: {e}. The read-only starts are not listed",
            HomeState::ReadOnly.relative()
        )
    })?;
    Ok(start_records(serde_json::Value::Array(results)).unwrap_or_default())
}

/// A read-only instance (TEHAS_READ_ONLY=1, #608) says so in the snapshot,
/// with what each of its starts left: `readOnly: {on, starts}`. An instance
/// that is not read-only has no such key, as before.
fn with_read_only(s: J, starts: Option<Vec<StartRecord>>) -> J {
    let (Some(starts), J::Obj(mut fields)) = (starts, s.clone()) else {
        return s;
    };
    let joined = starts
        .iter()
        .map(|r| r.text.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let starts = J::parse(&format!("[{joined}]")).unwrap_or(J::Arr(vec![]));
    fields.push((
        "readOnly".to_string(),
        obj(vec![("on", J::Bool(true)), ("starts", starts)]),
    ));
    J::Obj(fields)
}

fn put(live: &Path, file: &J) -> Result<(), String> {
    let text = format!("{}\n", file.pretty());
    // Anyone is served this file.
    let text = Folders::of_this_run(live.parent().unwrap_or(live)).hidden(&text);
    write_atomic(
        &live.join("status.json"),
        text.as_bytes(),
        0o644,
        &Temp::Pid,
    )
    .map_err(|e| e.to_string())
}

/// This program under a time limit, for a call whose reads have none of their
/// own: live/epics.json is left as it was.
fn epics(repo: &str, live: &Path) {
    let Ok(me) = env::current_exe() else {
        return;
    };
    let _ = Command::new("timeout")
        .args(["-k", "1", &SEARCH_WAIT.as_secs().to_string()])
        .arg(me)
        .args(["epics", repo])
        .arg(live.join("epics.json"))
        .stdin(Stdio::null())
        .status();
}

/// The tickets of the MCP server (src/tickets.rs), under the same limit, while
/// the server is on: nothing else reads them.
fn tickets(repo: &str, home: &Path) {
    if env::var("TEHAS_MCP").as_deref() != Ok("1") {
        return;
    }
    let Ok(me) = env::current_exe() else {
        return;
    };
    let dir = home.join("mcp/tickets");
    if fs::create_dir_all(&dir)
        .and_then(|()| {
            fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))
        })
        .is_err()
    {
        log(&format!("WARN {} cannot be made", dir.display()));
        return;
    }
    let _ = Command::new("timeout")
        .args(["-k", "1", &SEARCH_WAIT.as_secs().to_string()])
        .arg(me)
        .args(["tickets", repo])
        .arg(&dir)
        .stdin(Stdio::null())
        .status();
}

fn health() {
    let Ok(me) = env::current_exe() else {
        return;
    };
    let _ = Command::new(me)
        .args(["tehasbot", "health"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The run's one read of the closed tickets, since `events_since`: the
/// candidates of the closed events, and the shipped tickets closed since
/// `shipped_since`, by shipped.rs's rule, the one tehas tidy reads too.
///
/// The events are the tickets carrying one of the `watched` marks, the
/// newest moved first, as the search did. None when the read failed: the
/// lists are kept and the run records no events, so the next run still
/// sees the issue leave them. An unreadable answer comes back the same on
/// every run, so it keeps nothing: the events are none, and the lists are
/// this run's. A cut window asks one more read, narrowed to the watched
/// marks: the marks are few, so it names the closed events when the whole
/// window does not fit its bound. A cut or failure there is named with a
/// WARN and the events are none, as the lists are this run's: never a
/// part of what the marks hold.
///
/// The shipped are the slice of the window read, as `shipped::of` takes
/// it. None when this read cannot serve them: it did not answer, was cut,
/// or `shipped_since` is older than the events' window. The caller then
/// reads them on their own, so a failure of this read costs the shipped
/// part nothing it did not cost before.
fn closed_read(
    home: &Path,
    reads: &mut dyn Tickets,
    events_since: At,
    shipped_since: At,
    watched: &[Mark],
    why: &Cell<Option<&'static str>>,
) -> (Option<Vec<ClosedTicket>>, Option<Got<Vec<ClosedTicket>>>) {
    let window = reads.closed_since(&Filter::default(), events_since, Bound::from(CLOSED_BOUND));
    match window {
        Ok(whole) => {
            let whole = whole.into_items();
            // shipped.rs's rule, with no number excluded: the control
            // issue is gone, so nothing is excluded.
            let shipped =
                (shipped_since >= events_since).then(|| shipped::of(&whole, shipped_since, &[]));
            (Some(watched_kept(whole, watched)), shipped)
        }
        Err(Outcome::Unread(tehas_ports::Unread::Cut)) => {
            // The window holds more closed issues than the bound names: it
            // is no answer, and the shipped stay the caller's own read.
            // The read narrowed to the watched marks still can name the
            // closed events: the marks are few, so that read fits its
            // bound when the whole window does not. A cut or failure there
            // is named too; a list is never kept short.
            let filter = Filter {
                open: Some(false),
                carrying_any: watched.to_vec(),
                ..Default::default()
            };
            let marks = reads.closed_since(&filter, events_since, Bound::from(CLOSED_BOUND));
            match marks {
                Ok(marked) => {
                    log(&format!(
                        "WARN status: the issues closed since {} were cut at {}, the closed events come from the marks' read",
                        time::iso(events_since.secs()),
                        CLOSED_MOST
                    ));
                    (Some(watched_kept(marked.into_items(), watched)), None)
                }
                Err(outcome) => {
                    log(&format!(
                        "WARN status: the issues closed since {} were cut at {} and the closed events were not read: {}, no closed events this run",
                        time::iso(events_since.secs()),
                        CLOSED_MOST,
                        said_briefly(&outcome)
                    ));
                    if !matches!(outcome, Outcome::Unread(_)) {
                        adapter_fails::note_read(
                            home,
                            time::now(),
                            &outcome,
                            unknown_query(&outcome),
                        );
                    }
                    (Some(Vec::new()), None)
                }
            }
        }
        Err(outcome @ Outcome::Unread(_)) => {
            log(&format!(
                "WARN status: the issues closed since {} were not read: {}, no closed events this run",
                time::iso(events_since.secs()),
                said_briefly(&outcome)
            ));
            (Some(Vec::new()), None)
        }
        Err(outcome) => {
            note(why, &outcome);
            let line = format!(
                "WARN status: the issues closed since {} were not read: {}, its part of the snapshot is stale",
                time::iso(events_since.secs()),
                said_briefly(&outcome)
            );
            let line = tehas_core::text::trim(&line);
            log(&line);
            adapter_fails::note_read(home, time::now(), &outcome, unknown_query(&outcome));
            (None, None)
        }
    }
}

/// The closed tickets that carry one of the watched marks, newest moved
/// first: the candidates of the closed events.
fn watched_kept(mut kept: Vec<ClosedTicket>, watched: &[Mark]) -> Vec<ClosedTicket> {
    kept.retain(|t| t.digest.marks.iter().any(|m| watched.contains(m)));
    kept.sort_by_key(|t| std::cmp::Reverse(t.digest.updated));
    kept
}

/// How long a run waits before it asks a host that refused it once more:
/// the host's own quiet limit, the time a caller gives the host to answer
/// what it answers by itself.
const REFUSED_WAIT: Duration = tehas_adapter_api::caller::QUIET;

/// The run's first ask of the host, `open`, made once more after `wait`
/// where the host refused it by closing the connection unread, past a
/// bound or as a caller it does not admit, which the run cannot tell
/// apart and the host's own log names: nothing of the run was sent and
/// nothing is sent twice (tehas_adapter_api::caller::closed_unread). Refused again, or refused
/// in any other way, its refusal is the answer, as it was before the
/// retry stood. A stop during the wait ends it, and nothing is asked.
fn once_more<T>(
    wait: Duration,
    stopped: &dyn Fn() -> bool,
    mut open: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    match open() {
        Err(why) if tehas_adapter_api::caller::closed_unread(&why) => {
            let until = Instant::now() + wait;
            while !stopped() {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return open();
                }
                std::thread::sleep(left.min(Duration::from_millis(100)));
            }
            Err(why)
        }
        got => got,
    }
}

/// The read handle of the snapshot's reads as one function a law can
/// drive: `lookup`, `home` and `pin` come from the caller. The operator's
/// site answers these reads where one stands, asked as the factory by
/// `status`; a site that serves no tickets port is refused, and where none
/// stands the port's own refusal answers. The run itself takes its reads
/// from its one site ([`crate::wiring::OneSite`]), settled the same way.
#[cfg(test)]
fn status_reads(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&Path>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
) -> Result<Box<dyn Tickets>, String> {
    crate::wiring::tickets_read(lookup, home, pin, "status", operator_site_once)
}

fn queue(home: &Path, live: &Path, analytics: &Analytics, stop: &AtomicBool) {
    // The run's start, which `attempt` measures a second ask from. Taken
    // first, before the handles open: the poll's bound counts from the start
    // of the program, and opening a handle can wait on the adapter host.
    let start = Instant::now();
    let stopped = || stop.load(Ordering::Relaxed);
    let repo = env::var("TEHAS_REPO").unwrap_or_default();
    let repo = repo.as_str();
    platform::write(home, live);
    rukas::write(home, live);

    // The writes of the run stay on one handle: a write is never tried
    // twice. The reads of the snapshot, the one read of the closed issues
    // included, go on the operator's site where one stands; the retried
    // direct builds left with the built-in code host crate, so where none
    // stands these handles are refused and the pass says so. A second read
    // of the shipped issues, made only when that one did not serve them,
    // takes the write handle, as their only read did before. The write
    // handle, the reads and the pages are of one site, so the run holds
    // one host link; it lets go of it before its children start, and each
    // of them holds one of its own.
    // A host that refused the run's first connection, closed unread with
    // nothing sent (past a bound, or a caller it does not admit), is
    // asked once more after its own quiet limit (`once_more`), the run's
    // one retry: the settle asks once.
    let opened = once_more(REFUSED_WAIT, &stopped, || {
        let site = crate::wiring::OneSite::asking(operator_site_once);
        site.ticket_writes("status").map(|handle| (site, handle))
    });
    let (site, mut handle) = match opened {
        Ok(opened) => opened,
        // The operator's site refuses: this pass of the snapshot says so and
        // asks GitHub no other way; the next pass asks the site again.
        Err(why) => {
            eprintln!("tehas status: {why}");
            return;
        }
    };
    let mut reads = match site.tickets("status") {
        Ok(handle) => handle,
        // The operator's site refuses: say so, ask no other way, stop here.
        Err(why) => {
            eprintln!("tehas status: {why}");
            return;
        }
    };
    let mut stale: Vec<&str> = Vec::new();
    // The words of a read the site refused, for `staleWhy`.
    let why: Cell<Option<&'static str>> = Cell::new(None);
    let mut budget = Budget::new();
    let watched = WATCHED.to_vec();
    let open = attempt(
        home,
        start,
        "the list of issues",
        Some("queue"),
        &mut *reads,
        &mut budget,
        |t| {
            let got = open_with_any(t, &watched, Bound::from(MOST));
            if let Err(outcome) = &got {
                note(&why, outcome);
            }
            got
        },
    );
    if stopped() {
        return;
    }
    let previous = fs::read_to_string(live.join("status.json"))
        .ok()
        .and_then(|t| J::parse(&t))
        .unwrap_or(J::Null);
    // One read of the closed issues of the events' window serves the events
    // and the shipped issues closed since the last read, `closed_read` above.
    // The shipped issues are read on their own only when that read did not
    // serve them. A read that named none is a whole answer; one that failed
    // or was cut is none, and `completed` is kept from the file before, its
    // `completedAt` with it, so the next run asks from the same time.
    let now = time::now();
    let since = shipped_since(&previous, now);
    let (closed, slice) = closed_read(
        home,
        &mut *reads,
        At::new(now - EVENT_WINDOW),
        since,
        &watched,
        &why,
    );
    if open.is_none() || closed.is_none() {
        stale.push("queue");
    }
    if stopped() {
        return;
    }
    let read = match slice {
        Some(read) => read,
        None => shipped::since(&mut *handle, since, &[]),
    };
    let nodes: Option<Vec<J>> = match &read {
        Ok(shipped) => Some(completed_of(shipped, &previous)),
        Err(outcome) => {
            note(&why, outcome);
            let line = format!(
                "WARN status: the shipped issues closed since {} were not read: {}, its part of the snapshot is stale",
                time::iso(since.secs()),
                said_briefly(outcome)
            );
            log(&line);
            if matches!(outcome, tehas_ports::Outcome::Unavailable { .. }) {
                adapter_fails::note_read(home, time::now(), outcome, unknown_query(outcome));
            }
            None
        }
    };
    if nodes.is_none() {
        stale.push("completed");
    }
    if stopped() {
        return;
    }
    let completed = attempt(
        home,
        start,
        "the count of the shipped issues",
        None,
        &mut *reads,
        &mut budget,
        |t| {
            t.count(&Filter {
                open: Some(false),
                carrying: vec![shipped::MARK],
                ..Default::default()
            })
        },
    )
    .and_then(whole_count);

    if stopped() {
        return;
    }
    // The five links are the site's own answers for its pages, asked as the
    // same reads were: a page the site has none of stands as null, and the
    // reader shows no link for it. The filters say the same narrowing as
    // the four lists beside them.
    let pages = site.pages().ok();
    if pages.is_none() {
        log("WARN no site stands: the queue's pages stand as null");
    }
    let page = |filter: Filter| page_link(pages, filter);
    let links = obj(vec![
        (
            QUEUED,
            page(Filter {
                open: Some(true),
                carrying: vec![Mark::Act(Act::Approve)],
                ..Default::default()
            }),
        ),
        (
            AWAITING,
            page(Filter {
                open: Some(true),
                carrying: vec![Mark::State(State::AwaitingMerge)],
                ..Default::default()
            }),
        ),
        (
            STOPPED,
            page(Filter {
                open: Some(true),
                carrying: vec![Mark::State(State::NeedsPerson)],
                ..Default::default()
            }),
        ),
        (
            COMPLETED,
            page(Filter {
                open: Some(false),
                carrying: vec![shipped::MARK],
                ..Default::default()
            }),
        ),
        ("all", page(Filter::default())),
    ]);
    let (flag, flag_paused) = host_pause_flag(&Home::new(home).state(HomeState::Pause));
    let now = time::now();
    let on = env::var("TEHAS_ANALYTICS").as_deref() == Ok("on");
    let was = if on && stale.is_empty() {
        before(&live.join("status.json"), now)
    } else {
        J::Null
    };
    let at = time::iso(now);
    let snapshot = snapshot(&Facts {
        repo,
        now: at.clone(),
        issues: open.as_deref().unwrap_or_default(),
        shipped: nodes.clone().unwrap_or_default(),
        count: completed,
        links,
        flag,
        flag_paused,
        no_resources: no_resources(&live.join("dispatch.json"), now),
    });
    let snapshot = stale_why(carried(snapshot, &previous, &stale), &stale, why.get());
    let starts = tehas_core::read_only::on().then(|| {
        let work = env::var("TEHAS_WORK_DIR").unwrap_or_default();
        read_only_starts(home, &work).unwrap_or_else(|line| {
            log(&line);
            Vec::new()
        })
    });
    let snapshot = with_read_only(snapshot, starts);
    let written = put(live, &snapshot).map(|()| snapshot);
    if let Err(why) = &written {
        log(&format!("WARN status.json not written: {why}"));
    }
    if stopped() {
        return;
    }
    // The run's link goes before its children start: each child holds one
    // of its own, so the run never holds two at once.
    drop((reads, handle, site));
    epics(repo, live);
    if stopped() {
        return;
    }
    tickets(repo, home);
    if stopped() {
        return;
    }

    // A ticket this read finds shipped carries the mark whatever the reason,
    // and the read names its marks, so one that already holds it is not
    // asked for it: each mark is a request. The marks go on a site of
    // their own, its one link taken only where a mark is lacking; a site
    // that refuses now leaves them for the next run, as a mark that
    // could not be put on is.
    if let Ok(shipped) = &read {
        let lacking = shipped::lacking_mark(shipped);
        if !lacking.is_empty() {
            let site = crate::wiring::OneSite::asking(operator_site_once);
            if let Ok(mut handle) = site.ticket_writes("status") {
                mark_shipped(&mut *handle, &lacking);
            }
        }
    }

    if stopped() {
        return;
    }
    if let (Ok(s), true, true) = (&written, on, stale.is_empty()) {
        record(
            analytics,
            &events(s, &was, closed.as_deref().unwrap_or_default(), time::now()),
        );
    }
}

/// The first setting the run cannot go without that is not given. Only spaces
/// counts as not given, as tehas_require has it.
fn unset(given: impl Fn(&str) -> Option<String>) -> Option<&'static str> {
    let asked = ["tehasbot".to_string(), "status".to_string()];
    let needed = commands::required(&asked).iter().copied();
    std::iter::once("TEHAS_HOME")
        .chain(needed)
        .find(|name| given(name).is_none_or(|v| v.trim_matches(' ').is_empty()))
}

/// `tehasbot status`. It takes no argument and reads none.
pub fn main() -> u8 {
    if let Some(name) = unset(|n| env::var_os(n).map(|v| v.to_string_lossy().into_owned())) {
        eprintln!("tehasbot status: {name} is not set");
        return 78;
    }
    let from_poll = env::var_os("TEHAS_FROM_POLL").is_some_and(|v| !v.is_empty());
    let home = PathBuf::from(env::var_os("TEHAS_HOME").unwrap_or_default());
    let live = Home::new(&home).live_dir();
    let _ = fs::create_dir_all(&live);
    let analytics = Analytics::new(&home);
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        let _ = signal_hook::flag::register(signal, Arc::clone(&stop));
    }
    tehas_adapter_api::caller::stop_on(Some(Arc::clone(&stop)));
    queue(&home, &live, &analytics, &stop);
    analytics.publish();
    if !stop.load(Ordering::Relaxed) {
        let repo = tehas_core::settings::repo().unwrap_or_default();
        let is_on = tehas_ops::read_serve::is_switched_on();
        crate::links::publish(&home, &repo, is_on, &stop, |ask, is_over| {
            tehas_adapter_api::caller::stop_on(Some(is_over));
            let site = crate::wiring::OneSite::asking(operator_site_once);
            let cites = site.cites("status")?;
            ask(&*cites);
            Ok(())
        });
    }
    if !from_poll {
        health();
    }
    if stop.load(Ordering::Relaxed) {
        143
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU64;
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
    use tehas_ports::{Actor, At, Caller, ChangeState, CloseReason, Scope, Site, Write};

    /// What `record_all` asks of ten events on a clock of its own, in
    /// seconds, with a limit of five: each call takes `takes` and is done
    /// where `done` says so. The calls, as issue and keep, and what is left.
    fn asked(takes: u64, done: impl Fn(u64, bool) -> bool) -> (Vec<(u64, bool)>, usize) {
        answered(takes, |n, keep| {
            if done(n, keep) {
                Asked::Done
            } else {
                Asked::Failed
            }
        })
    }

    /// `asked` with the program's answer to each call.
    fn answered(takes: u64, answer: impl Fn(u64, bool) -> Asked) -> (Vec<(u64, bool)>, usize) {
        let changes: Vec<Change> = (1..=10)
            .map(|n| Change {
                issue: n.to_string(),
                event: "merged",
                at: None,
            })
            .collect();
        let clock = std::cell::Cell::new(0);
        let mut calls = Vec::new();
        let left = record_all(
            &changes,
            Duration::from_secs(5),
            || Duration::from_secs(clock.get()),
            |c, keep| {
                clock.set(clock.get() + takes);
                let n = c.issue.parse().unwrap();
                calls.push((n, keep));
                answer(n, keep)
            },
        );
        (calls, left)
    }

    #[test]
    fn events_are_written_for_one_limit_and_then_kept_and_no_call_starts_after_three() {
        let all = |range: std::ops::RangeInclusive<u64>, keep| range.map(move |n| (n, keep));
        assert_eq!(asked(0, |_, _| true), (all(1..=10, false).collect(), 0));
        // Written at 0, 2 and 4 s, kept from 6 s on, the last at 14 s.
        assert_eq!(
            asked(2, |_, _| true),
            (all(1..=3, false).chain(all(4..=8, true)).collect(), 2)
        );
        // One that takes its whole limit: written at 0 s, kept at 5 and 10 s.
        assert_eq!(
            asked(5, |_, _| true),
            (vec![(1, false), (2, true), (3, true)], 7)
        );
    }

    #[test]
    fn a_refused_event_is_left_alone_and_the_others_go_on() {
        // Refused at a write: the others are still written.
        let (calls, left) = answered(0, |n, _| match n {
            2 => Asked::Refused,
            _ => Asked::Done,
        });
        assert_eq!(calls, (1..=10).map(|n| (n, false)).collect::<Vec<_>>());
        assert_eq!(left, 1);
        // The first write fails, the third is refused: the others are kept.
        let (calls, left) = answered(0, |n, keep| match (n, keep) {
            (3, _) => Asked::Refused,
            (_, keep) if keep => Asked::Done,
            _ => Asked::Failed,
        });
        assert_eq!((calls.len(), left), (11, 1));
        assert_eq!(calls.last(), Some(&(10, true)));
        // The bound is the same, and a refused one is counted once.
        let (calls, left) = answered(5, |_, _| Asked::Refused);
        assert_eq!(calls, [(1, false), (2, true), (3, true)]);
        assert_eq!(left, 10);
    }

    #[test]
    fn an_event_whose_call_failed_is_kept_once_more_or_counted_as_left() {
        let (calls, left) = asked(0, |_, keep| keep);
        assert_eq!(calls[..3], [(1, false), (1, true), (2, true)]);
        assert_eq!((calls.len(), left), (11, 0));
        assert_eq!(
            asked(0, |_, _| false),
            (vec![(1, false), (1, true)], 10),
            "the first is lost too"
        );
        // Kept at first, then no more: the folder is full.
        assert_eq!(asked(0, |n, keep| keep && n < 4).1, 7);
    }

    /// A lookup over fixed pairs, as the host's units leave them.
    fn fixed<'a>(pairs: &[(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        let owned = pairs.to_vec();
        move |name| {
            owned
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.to_string())
        }
    }

    /// The instance has a site standing: the served site answers the
    /// retried reads, its own world answering the count.
    #[test]
    fn a_standing_site_answers_the_retried_reads() {
        let world = World::new().ticket(12, |t| t.title("A title"));
        let served = tehas_adapter_api::serve::Served::temp(Arc::new(FakeSite::new(&world)))
            .expect("the sockets bind");
        // A home with the adapter host's program, as every release install
        // puts it: the road to the operator is taken only where it stands.
        // The read asks the direct path's names in this process: the tests'
        // resolver answers them, never the machine's.
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
        let home = temp("site-retried");
        fs::create_dir_all(home.path().join("libexec")).expect("the directory is made");
        fs::write(home.path().join("libexec/tehas-adapter"), "").expect("the program is put");
        let dir = served.dir().to_str().expect("plain text");
        let pairs = [
            (tehas_core::features::TEST_VAR, "adapter"),
            (tehas_adapter_api::operator::SOCK_DIR, dir),
        ];
        let answer = status_reads(&fixed(&pairs), Some(home.path()), Ok(None));
        let mut reads = answer.expect("the standing site answers the retried reads");
        assert_eq!(
            reads.count(&Filter::default()).expect("the served count"),
            1,
            "the count is the served world's: the served site answered"
        );
        drop(served);
    }

    /// A host on the console's socket of a folder of its own, which
    /// closes the first `refuse` connections unread, as the adapter host
    /// closes one past its bound, and answers every later one from
    /// `world`'s fake site. It counts the connections it took. The folder
    /// goes with the guard.
    struct Refusing {
        dir: PathBuf,
        taken: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Drop for Refusing {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn refusing_host(world: &World, refuse: usize) -> Refusing {
        use std::os::unix::fs::DirBuilderExt as _;
        use std::sync::atomic::AtomicUsize;
        use tehas_adapter_api::sockets::Socket;
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qr-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("the host's folder");
        let listener = std::os::unix::net::UnixListener::bind(dir.join(Socket::Console.name()))
            .expect("the socket binds");
        let taken = Arc::new(AtomicUsize::new(0));
        let count = taken.clone();
        let world = world.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if count.fetch_add(1, Ordering::SeqCst) < refuse {
                    drop(stream);
                    continue;
                }
                let world = world.clone();
                std::thread::spawn(move || {
                    let site = FakeSite::new(&world);
                    let desk = tehas_adapter_api::lend::Desk::new(tehas_adapter_api::lend::RENEW);
                    tehas_adapter_api::serve::answer(stream, Socket::Console, &site, &desk);
                });
            }
        });
        Refusing { dir, taken }
    }

    /// One status run's first ask over the host of `dir`, as the run
    /// opens its site: the handle, and its one read, the count.
    fn status_count(dir: &Path, home: &Path) -> Result<u64, String> {
        let dir = dir.to_str().expect("plain text");
        let pairs = [
            (tehas_core::features::TEST_VAR, "adapter"),
            (tehas_adapter_api::operator::SOCK_DIR, dir),
        ];
        let mut reads = status_reads(&fixed(&pairs), Some(home), Ok(None))?;
        reads
            .count(&Filter::default())
            .map_err(|outcome| outcome.line().to_string())
    }

    /// A home where install.sh put the adapter host's program. This
    /// process asks the direct path's names itself, so it takes the tests'
    /// resolver and never asks the machine's.
    fn installed(name: &str) -> tehas_core::testdir::TestDir {
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
        let home = temp(name);
        fs::create_dir_all(home.path().join("libexec")).expect("the directory is made");
        fs::write(home.path().join("libexec/tehas-adapter"), "").expect("the program is put");
        home
    }

    /// The fifth cycle's status pass: the host refuses its first
    /// connection past its bound, closed unread, and the run asks once
    /// more after the wait and is served. Its reads reach the host once:
    /// the site sent as much as a run the host served at once, so nothing
    /// was sent twice. Refused twice, the run gives up with the host's
    /// refusal, as before the retry stood, having asked twice and sent
    /// nothing.
    #[test]
    fn a_status_run_refused_once_is_served_on_its_retry_and_sends_nothing_twice() {
        use tehas_adapter_api::caller::closed_unread;
        let wait = Duration::from_millis(50);
        let home = installed("status-retry");
        let world = || World::new().ticket(12, |t| t.title("A title"));

        let at_once = world();
        let host = refusing_host(&at_once, 0);
        let got = once_more(wait, &|| false, || status_count(&host.dir, home.path()));
        assert_eq!(got, Ok(1), "a host that takes the run serves it");
        assert_eq!(host.taken.load(Ordering::SeqCst), 1, "asked once");
        let sent = at_once.sent();
        assert!(sent > 0, "the run's read reached the site");

        let once = world();
        let host = refusing_host(&once, 1);
        let refused = status_count(&host.dir, home.path());
        assert!(
            refused.as_ref().is_err_and(|why| closed_unread(why)),
            "the host's refusal reads as one that sent nothing: {refused:?}"
        );
        let host = refusing_host(&once, 1);
        let got = once_more(wait, &|| false, || status_count(&host.dir, home.path()));
        assert_eq!(got, Ok(1), "refused once, the run is served on its retry");
        assert_eq!(host.taken.load(Ordering::SeqCst), 2, "asked twice");
        assert_eq!(once.sent(), sent, "nothing was sent twice");

        let twice = world();
        let host = refusing_host(&twice, 2);
        let got = once_more(wait, &|| false, || status_count(&host.dir, home.path()));
        assert!(
            got.as_ref().is_err_and(|why| closed_unread(why)),
            "refused twice, the run gives up with the host's refusal: {got:?}"
        );
        assert_eq!(host.taken.load(Ordering::SeqCst), 2, "asked twice, no more");
        assert_eq!(twice.sent(), 0, "nothing was sent");
    }

    /// A status run whose caller the host does not admit, such as a user
    /// missing the instance's group: the host's peer check closes every
    /// connection of it unread, as the stand-in here does (the adapter
    /// host's own law drives the real check). The run reads that in the
    /// words that say both refusals it may be, asks once more after the
    /// wait, and is refused again: asked twice, no more, and nothing of
    /// it was sent.
    #[test]
    fn a_status_run_the_host_does_not_admit_asks_once_more_and_sends_nothing() {
        use tehas_adapter_api::caller::closed_unread;
        let wait = Duration::from_millis(50);
        let home = installed("status-not-admitted");
        let world = World::new().ticket(12, |t| t.title("A title"));
        let host = refusing_host(&world, usize::MAX);
        let got = once_more(wait, &|| false, || status_count(&host.dir, home.path()));
        let Err(why) = got else {
            panic!("a host that admits no caller serves no run: {got:?}");
        };
        assert!(closed_unread(&why), "{why}");
        assert!(
            why.starts_with("the adapter host refused the realm question: ")
                && why.contains("past a bound, or a caller it does not admit"),
            "the words say what the run saw: {why}"
        );
        assert_eq!(
            host.taken.load(Ordering::SeqCst),
            2,
            "asked once more, no more"
        );
        assert_eq!(world.sent(), 0, "nothing was sent");
    }

    /// Only the host's refusal that sent nothing is asked once more: a
    /// refusal in other words is the answer at once, and a stop during
    /// the wait ends the run with the refusal, asking nothing more.
    #[test]
    fn only_a_refusal_that_sent_nothing_is_asked_once_more() {
        use tehas_adapter_api::caller::CLOSED_UNREAD;
        let wait = Duration::from_millis(50);
        for why in [
            "the operator gave no adapter socket directory (TEHAS_ADAPTER_SOCK_DIR)".to_string(),
            "the adapter host refused the realm question: this actor may not do this".to_string(),
            "the adapter host does not answer /run/x/console.sock: it takes no more connections"
                .to_string(),
        ] {
            let asked = Cell::new(0);
            let got: Result<(), String> = once_more(wait, &|| false, || {
                asked.set(asked.get() + 1);
                Err(why.clone())
            });
            assert_eq!(got, Err(why.clone()));
            assert_eq!(asked.get(), 1, "{why}");
        }
        let refused = format!("the adapter host refused the realm question: {CLOSED_UNREAD}");
        let asked = Cell::new(0);
        let got: Result<(), String> = once_more(wait, &|| true, || {
            asked.set(asked.get() + 1);
            Err(refused.clone())
        });
        assert_eq!(got, Err(refused.clone()), "a stop ends the wait");
        assert_eq!(asked.get(), 1, "and asks nothing more");
        let asked = Cell::new(0);
        let got: Result<(), String> = once_more(wait, &|| false, || {
            asked.set(asked.get() + 1);
            Err(refused.clone())
        });
        assert_eq!(got, Err(refused), "refused twice");
        assert_eq!(asked.get(), 2, "asked once more and no more");
    }

    /// The wait before the retry is the host's own quiet limit.
    #[test]
    fn the_retry_waits_the_hosts_quiet_limit() {
        assert_eq!(REFUSED_WAIT, tehas_adapter_api::caller::QUIET);
    }

    /// The status pass a cycle runs at its end carries the cycle's mark,
    /// and its reads ride the cycles' socket: they count with the cycles'
    /// and take no place the host keeps for a person's console command.
    /// Here the console's socket is gone and the cycles' stands, so the
    /// marked pass is answered and the pass no cycle ran is not.
    #[test]
    fn the_status_pass_a_cycle_runs_rides_the_cycles_socket() {
        use tehas_adapter_api::sockets::{Socket, CYCLE_MARK};
        let world = World::new().ticket(12, |t| t.title("A title"));
        let served = tehas_adapter_api::serve::Served::temp(Arc::new(FakeSite::new(&world)))
            .expect("the sockets bind");
        fs::remove_file(served.dir().join(Socket::Console.name()))
            .expect("the console's socket taken away");
        let home = installed("status-cycle");
        let dir = served.dir().to_str().expect("plain text");
        let cycle = Socket::Cycle.name();
        let marked = [
            (tehas_core::features::TEST_VAR, "adapter"),
            (tehas_adapter_api::operator::SOCK_DIR, dir),
            (CYCLE_MARK, cycle),
        ];
        let mut reads = status_reads(&fixed(&marked), Some(home.path()), Ok(None))
            .expect("the cycles' socket answers the status pass");
        assert_eq!(
            reads.count(&Filter::default()).expect("the served count"),
            1,
            "the status pass a cycle ran was answered on the cycles' socket"
        );
        let unmarked = &marked[..2];
        assert!(
            status_reads(&fixed(unmarked), Some(home.path()), Ok(None)).is_err(),
            "a status pass no cycle ran rides the console's socket"
        );
        drop(served);
    }

    #[test]
    fn a_failed_snapshot_read_records_the_kind_the_answer_names() {
        use tehas_ports::Pool;
        let d = temp("fails-kind");
        let h = d.path();
        fs::create_dir_all(adapter_fails::path(h).parent().unwrap()).unwrap();
        let faults = [
            (
                Fault::Spent {
                    pool: Pool::Calls,
                    until: At::new(NOW),
                },
                "the adapter's rate limit was reached",
            ),
            (
                Fault::Server { applied: false },
                "the adapter failed with a server error",
            ),
            (Fault::Timeout, "the adapter did not answer in time"),
            (Fault::Forbidden, "the adapter refused the call"),
            (Fault::Malformed, "the adapter's answer could not be read"),
        ];
        for (fault, _) in &faults {
            // The passing faults hold for every ask. The timed-out read is
            // handed the time its wait took: the second ask does not fit it.
            let (asks, ago) = match fault {
                Fault::Server { .. } => (2, Duration::ZERO),
                Fault::Timeout => (1, READ_WAIT),
                _ => (1, Duration::ZERO),
            };
            let site = Faulty::new(FakeSite::new(&World::new()))
                .on(Op::Tickets(TicketsOp::Count), *fault)
                .times(asks);
            let mut tickets = site
                .tickets(&Actor::Operator, Caller::new("status"))
                .unwrap();
            let got = ask_count(h, &mut *tickets, &mut Budget::new(), ago);
            assert_eq!(got, None, "{fault:?} was read");
            assert_eq!(site.requests(), asks, "{fault:?} asks");
        }
        let text = fs::read_to_string(adapter_fails::path(h)).unwrap();
        let kept: Vec<&str> = text
            .lines()
            .map(|l| l.split_once('\t').unwrap().1)
            .collect();
        assert_eq!(
            kept,
            faults.iter().map(|(_, want)| *want).collect::<Vec<_>>()
        );
    }

    /// Ask the count through `attempt`, of a run that started `ago`: the
    /// laws hand the time in, so none of them waits.
    fn ask_count(h: &Path, t: &mut dyn Tickets, budget: &mut Budget, ago: Duration) -> Option<u64> {
        attempt(h, Instant::now() - ago, "the count", None, t, budget, |t| {
            t.count(&Filter::default())
        })
    }

    /// Ask the count on a served fake faulty with `fault`: the read must
    /// fail, and the site must have been asked `want` times.
    fn count_asks(fault: Fault, ago: Duration, want: u32) {
        let d = temp("retry-law");
        let h = d.path();
        fs::create_dir_all(adapter_fails::path(h).parent().unwrap()).unwrap();
        let site =
            Faulty::new(FakeSite::new(&World::new())).on(Op::Tickets(TicketsOp::Count), fault);
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        let got = ask_count(h, &mut *t, &mut Budget::new(), ago);
        assert_eq!(got, None, "{fault:?} was read");
        assert_eq!(site.requests(), want, "{fault:?} asks");
    }

    #[test]
    fn a_passing_failure_with_time_left_is_asked_twice() {
        for fault in [Fault::Server { applied: false }, Fault::Timeout] {
            count_asks(fault, Duration::ZERO, 2);
        }
    }

    #[test]
    fn a_passing_failure_without_time_left_is_asked_once() {
        for fault in [Fault::Server { applied: false }, Fault::Timeout] {
            count_asks(fault, STATUS_BOUND - WRITE_MARGIN, 1);
        }
    }

    #[test]
    fn a_refused_or_unread_read_is_asked_once() {
        use tehas_ports::Pool;
        let faults = [
            Fault::Forbidden,
            Fault::Malformed,
            Fault::Unreachable,
            Fault::Spent {
                pool: Pool::Calls,
                until: At::new(NOW),
            },
        ];
        for fault in faults {
            count_asks(fault, Duration::ZERO, 1);
        }
    }

    /// A first read that timed out is not asked again: it leaves the later
    /// reads their time, and the file is written with what was read.
    #[test]
    fn a_first_read_that_timed_out_leaves_the_later_reads_their_time() {
        let site = Faulty::new(FakeSite::new(&issues(&[12])))
            .on(Op::Tickets(TicketsOp::Count), Fault::Timeout)
            .times(1);
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        let d = temp("timed-out");
        let mut budget = Budget::new();
        let first = ask_count(d.path(), &mut *t, &mut budget, READ_WAIT);
        assert_eq!(first, None, "a read that timed out was asked again");
        let later = ask_count(d.path(), &mut *t, &mut budget, READ_WAIT);
        assert_eq!(later, Some(1), "the file was not written with what it read");
        assert_eq!(site.requests(), 2, "the asks after a timed-out first read");
    }

    /// The budget of the run is one counter shared by all its snapshot
    /// reads: the second ask spends it, and once it is spent each later
    /// read asks once, as it did before the retry stood.
    #[test]
    fn once_the_budget_is_spent_each_later_read_asks_once() {
        use tehas_core::retry::RETRIES_PER_CALLS;
        let d = temp("retry-budget");
        let h = d.path();
        fs::create_dir_all(adapter_fails::path(h).parent().unwrap()).unwrap();
        let site = Faulty::new(FakeSite::new(&World::new())).on(
            Op::Tickets(TicketsOp::Count),
            Fault::Server { applied: false },
        );
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        let mut budget = Budget::new();
        for paid in 1..=RETRIES_PER_CALLS {
            assert_eq!(ask_count(h, &mut *t, &mut budget, Duration::ZERO), None);
            assert_eq!(
                site.requests(),
                2 * paid,
                "read {paid} owed a second ask while the budget held"
            );
        }
        assert_eq!(budget.left(), 0);
        for extra in 1..=2 {
            assert_eq!(ask_count(h, &mut *t, &mut budget, Duration::ZERO), None);
            assert_eq!(
                site.requests(),
                2 * RETRIES_PER_CALLS + extra,
                "a read asked again after the budget was spent"
            );
        }
    }

    #[test]
    fn a_read_only_snapshot_says_so_with_its_starts_and_another_has_no_key() {
        let s = obj(vec![("paused", J::Bool(false))]);
        assert_eq!(with_read_only(s.clone(), None), s);
        let start = serde_json::from_value::<StartRecord>(serde_json::json!(
            {"issue": 7, "how": "cycle", "at": "2026-11-06T10:00:00Z",
             "change": {"title": "Fix", "branch": "feature/issue-7", "body": "b"}}
        ))
        .unwrap();
        let r = with_read_only(s, Some(vec![start]));
        assert_eq!(r.at(&["readOnly", "on"]), &J::Bool(true));
        assert_eq!(
            r.get("readOnly").get("starts").items()[0]
                .at(&["change", "branch"])
                .as_str(),
            Some("feature/issue-7")
        );
        assert_eq!(r.get("paused"), &J::Bool(false));
    }

    #[test]
    fn a_read_only_start_keeps_the_fields_the_queue_does_not_name() {
        let s = obj(vec![]);
        let r = with_read_only(
            s,
            Some(vec![serde_json::from_value::<StartRecord>(
                serde_json::json!(
                    {"issue": 7, "weird": {"a": [1, 2]}, "é": "down"}
                ),
            )
            .unwrap()]),
        );
        let w = &r.get("readOnly").get("starts").items()[0];
        assert_eq!(w.at(&["weird", "a"]).items().len(), 2);
        assert_eq!(w.at(&["é"]).as_str(), Some("down"));
    }

    #[test]
    fn a_start_record_is_only_an_answer_read_back() {
        // Raw text is no way in: what is no object is no record.
        assert!(serde_json::from_value::<StartRecord>(serde_json::json!("[]")).is_err());
        assert!(serde_json::from_value::<StartRecord>(serde_json::json!([1, 2])).is_err());
    }

    #[test]
    fn a_malformed_answer_leaves_no_list_of_starts() {
        // As the read that predates this type left it: an answer no record
        // can be made from leaves no list of starts, not one record less.
        let good = serde_json::json!({"issue": 7});
        assert_eq!(
            start_records(serde_json::json!([good.clone()]))
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            start_records(serde_json::json!([good.clone(), good.clone()]))
                .unwrap()
                .len(),
            2
        );
        assert!(start_records(serde_json::json!([good.clone(), serde_json::json!("[]")])).is_err());
        assert!(start_records(serde_json::json!([[1, 2]])).is_err());
        assert!(start_records(serde_json::json!([])).unwrap().is_empty());
    }

    #[test]
    fn start_records_that_cannot_be_read_are_said_not_listed_as_none() {
        let d = temp("ro-unread");
        assert!(read_only_starts(d.path(), "").unwrap().is_empty());
        let records = tehas_core::read_only::records(d.path());
        fs::create_dir_all(records.parent().unwrap()).unwrap();
        fs::write(&records, "").unwrap();
        let line = read_only_starts(d.path(), "").err().unwrap();
        assert!(line.starts_with("WARN "), "{line}");
        assert!(
            line.contains(&format!(
                "{} cannot be read",
                HomeState::ReadOnly.relative()
            )),
            "{line}"
        );
        assert!(
            !line.contains(&d.path().to_string_lossy().into_owned()),
            "{line}"
        );
    }

    const NOW: i64 = 1_790_000_000;

    fn j(text: &str) -> J {
        J::parse(text).unwrap()
    }

    fn temp(name: &str) -> tehas_core::testdir::TestDir {
        tehas_core::testdir::TestDir::new(&format!("queue-{name}"))
    }

    /// A ticket as the port's read holds it: this state, these marks, and
    /// otherwise a standing title, times and link.
    fn digest(n: u64, state: TicketState, marks: &[Mark]) -> TicketDigest {
        let mut d = TicketDigest::new(
            key(n),
            state,
            At::new(NOW - 86_400),
            At::new(NOW - 3_600),
            tehas_ports::Revision::new("r".to_string()),
            tehas_ports::WebLink::new(format!("https://fake.test/acme/widget/t/{n}")).unwrap(),
        );
        d.title = "t".to_string();
        d.marks = marks.to_vec();
        d
    }

    /// A closed ticket, closed at `at`.
    fn closed_at(n: u64, at: i64) -> ClosedTicket {
        ClosedTicket::new(
            digest(n, TicketState::Closed(CloseReason::Done), &[]),
            At::new(at),
        )
    }

    fn facts(issues: &[TicketDigest], shipped: Vec<J>) -> Facts<'_> {
        Facts {
            repo: "acme/widget",
            now: "2026-11-01T00:00:00Z".to_string(),
            issues,
            shipped,
            count: None,
            links: J::Null,
            flag: J::Null,
            flag_paused: false,
            no_resources: false,
        }
    }

    #[test]
    fn a_pause_flag_is_read_once_under_the_bound() {
        let dir = temp("pause-bound");
        let f = dir.join("pause.json");
        assert_eq!(host_pause_flag(&f), (J::Null, false));
        fs::write(&f, r#"{"at":"T","reason":"r","by":"boss"}"#).unwrap();
        let (flag, paused) = host_pause_flag(&f);
        assert!(paused);
        assert_eq!(flag.dump(), r#"{"at":"T","reason":"r"}"#);
        let unread = obj(vec![("at", J::Null), ("reason", J::Null)]).dump();
        let pad = " ".repeat(tehas_core::file::READ_BOUND_LEN);
        fs::write(&f, format!(r#"{{"at":"T","reason":"r"}}{pad}"#)).unwrap();
        let (flag, paused) = host_pause_flag(&f);
        assert!(paused);
        assert_eq!(flag.dump(), unread);
        fs::write(&f, "{").unwrap();
        assert_eq!(host_pause_flag(&f).0.dump(), unread);
    }

    #[test]
    fn a_pause_reason_reads_as_the_bash_gave_it() {
        let dir = temp("reason");
        let f = dir.join("pause.flag");
        let reason = |written: &str| {
            let flag = obj(vec![
                ("at", J::str("T".to_string())),
                ("reason", J::str(written.to_string())),
            ]);
            fs::write(&f, flag.dump()).unwrap();
            host_pause_flag(&f)
                .0
                .get("reason")
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(reason("a\n\n\tb"), "a b");
        assert_eq!(reason("a  b"), "a  b");
        assert_eq!(reason("\n  a  \n"), "a");
        // The ends go before the cut, and the cut leaves what it leaves.
        let long = format!("{}{}", " ".repeat(10), "x".repeat(300));
        assert_eq!(reason(&long), "x".repeat(200));
        let spaced = format!("{} {}", "y".repeat(199), "z".repeat(9));
        assert_eq!(reason(&spaced), format!("{} ", "y".repeat(199)));
    }

    #[test]
    fn a_setting_it_needs_stops_the_run() {
        let given = [
            ("TEHAS_HOME", "/h"),
            ("TEHAS_REPO", "a/b"),
            ("TEHAS_ALLOWED_LABELERS", "boss"),
        ];
        let read = |left_out: &'static str, value: Option<&'static str>| {
            move |name: &str| {
                let found = given.iter().find(|(n, _)| *n == name);
                let value = if name == left_out {
                    value
                } else {
                    found.map(|(_, v)| *v)
                };
                value.map(String::from)
            }
        };
        assert_eq!(unset(read("", None)), None);
        for (name, _) in given {
            assert_eq!(unset(read(name, None)), Some(name));
            assert_eq!(unset(read(name, Some(""))), Some(name));
            assert_eq!(unset(read(name, Some("  "))), Some(name));
        }
    }

    #[test]
    fn the_count_is_a_whole_number_a_page_can_hold() {
        // The port answers a whole figure; what the snapshot publishes is
        // bounded by what a JavaScript reader holds exactly.
        for good in [0u64, 1, 138, 9_007_199_254_740_991] {
            assert_eq!(whole_count(good).unwrap().dump(), good.to_string());
        }
        assert_eq!(whole_count(9_007_199_254_740_992), None);
        assert_eq!(whole_count(u64::MAX), None);
    }

    /// The links are the site's page answers, kept whole; a page the site
    /// answers None stands as null. (The answers of the served site are the
    /// case of console/tests/it/status.rs.)
    #[test]
    fn the_links_stand_in_the_object_as_the_pages_answered_them() {
        let mut f = facts(&[], Vec::new());
        f.links = obj(vec![
            ("all", J::str("https://fake.test/acme/widget/t")),
            ("completed", J::Null),
        ]);
        let s = snapshot(&f);
        assert_eq!(
            s.at(&["links", "all"]).as_str(),
            Some("https://fake.test/acme/widget/t")
        );
        assert!(s.at(&["links", "completed"]).is_null());
    }

    /// (F-C5b b) Where no site stands to answer the pages, every link
    /// stands as null: the answer is the site's, and its absence is no end
    /// of the run. Where a site stands, its own whole link is kept.
    #[test]
    fn a_site_that_answers_no_page_leaves_its_link_null_and_the_run_goes_on() {
        assert!(page_link(None, Filter::default()).is_null());
        let world = tehas_ports::fake::World::new().named("acme/widget");
        let site = tehas_ports::fake::FakeSite::new(&world);
        let got = page_link(Some(&site), Filter::default());
        assert!(
            got.as_str()
                .is_some_and(|l| l.starts_with("https://fake.test/acme/widget/t")),
            "{got:?}"
        );
    }

    #[test]
    fn a_part_whose_read_failed_is_the_file_before_and_said_stale() {
        let fresh = snapshot(&facts(&[], Vec::new()));
        let before = j(
            r#"{"generatedAt":"2026-10-31T23:50:00Z","running":[{"number":7}],
            "queued":[{"number":8}],"awaiting":[],"stopped":[],"planned":[],"planning":0,
            "completed":[{"number":3}],"completedCount":40,"paused":true}"#,
        );
        let s = carried(fresh.clone(), &before, &["queue"]);
        assert_eq!(s.get("running").dump(), r#"[{"number":7}]"#);
        assert_eq!(s.get("queued").dump(), r#"[{"number":8}]"#);
        assert_eq!(s.get("queueAt").as_str(), Some("2026-10-31T23:50:00Z"));
        assert_eq!(s.get("stale").dump(), r#"["queue"]"#);
        // What was read stays this run's.
        assert_eq!(s.get("generatedAt").as_str(), Some("2026-11-01T00:00:00Z"));
        assert_eq!(s.get("completedAt").as_str(), Some("2026-11-01T00:00:00Z"));
        assert!(s.get("paused").dump() == "false");
        assert_eq!(s.get("completed").dump(), "[]");

        let s = carried(fresh.clone(), &before, &["queue", "completed"]);
        assert_eq!(s.get("completed").dump(), r#"[{"number":3}]"#);
        assert_eq!(s.get("completedCount").dump(), "40");
        assert_eq!(s.get("stale").dump(), r#"["queue","completed"]"#);

        // No file before: the part is left out, and still said stale.
        let s = carried(fresh.clone(), &J::Null, &["queue"]);
        assert!(s.get("running").is_null());
        assert!(s.get("queueAt").is_null());
        assert_eq!(s.get("stale").dump(), r#"["queue"]"#);

        // Nothing failed: the snapshot as it was made, with no `stale`.
        assert_eq!(carried(fresh.clone(), &before, &[]).dump(), fresh.dump());
    }

    /// A stale part the site refused carries the port's words for why;
    /// with nothing stale, or no refusal, the snapshot is as it was.
    #[test]
    fn a_refused_read_says_why_its_part_is_stale() {
        let fresh = snapshot(&facts(&[], Vec::new()));
        let why = Outcome::Refused(tehas_ports::Refusal::Invalid).line();
        let s = stale_why(
            carried(fresh.clone(), &J::Null, &["queue"]),
            &["queue"],
            Some(why),
        );
        assert_eq!(s.get("staleWhy").as_str(), Some(why));
        let s = stale_why(
            carried(fresh.clone(), &J::Null, &["queue"]),
            &["queue"],
            None,
        );
        assert!(s.get("staleWhy").is_null());
        assert_eq!(
            stale_why(fresh.clone(), &[], Some(why)).dump(),
            fresh.dump()
        );
    }

    /// Any refusal of the site reaches the status line in the port's words,
    /// from the list read to `tehas status`; a read that did not answer or
    /// spent its budget is still said as a site that did not answer.
    #[test]
    fn a_read_the_site_refused_names_it_on_the_status_line() {
        use tehas_ports::{Pool, Refusal};
        let d = temp("refused-any-kind");
        let h = d.path();
        fs::create_dir_all(adapter_fails::path(h).parent().unwrap()).unwrap();
        let line = |fault: Fault| -> Option<String> {
            let site =
                Faulty::new(FakeSite::new(&closed_world())).on(Op::Tickets(TicketsOp::List), fault);
            let mut t = site
                .tickets(&Actor::Operator, Caller::new("status"))
                .unwrap();
            let why = Cell::new(None);
            let open = attempt(
                h,
                Instant::now() - READ_WAIT,
                "the list of issues",
                Some("queue"),
                &mut *t,
                &mut Budget::new(),
                |t| {
                    let got = open_with_any(t, &WATCHED, Bound::from(MOST));
                    if let Err(outcome) = &got {
                        note(&why, outcome);
                    }
                    got
                },
            );
            assert!(open.is_none(), "{fault:?}");
            let snap = stale_why(snapshot(&facts(&[], Vec::new())), &["queue"], why.get());
            let health = J::parse(&format!(
                r#"{{"status":"warn","output":"x","time":"2026-10-17T14:00:00Z","checks":{{"queue":{{"time":"2026-10-17T13:40:20Z","inLine":0,"building":0,"review":0,"stopped":0,"stale":["queue"],"staleWhy":{}}}}}}}"#,
                snap.get("staleWhy").dump()
            ))
            .unwrap();
            crate::status::state_lines(&health, NOW, false, "")
                .into_iter()
                .find(|l| l.starts_with("queue     stale:"))
        };
        for (refusal, words) in [
            (Refusal::Invalid, "refused: an input is not valid"),
            (Refusal::Unsupported, "refused: not supported here"),
            (Refusal::Unknown, "refused"),
        ] {
            assert_eq!(
                line(Fault::Refused(refusal)).as_deref(),
                Some(format!("queue     stale: queue kept from an earlier read, {words}").as_str()),
                "{refusal:?}"
            );
        }
        for fault in [
            Fault::Timeout,
            Fault::Spent {
                pool: Pool::Calls,
                until: At::new(NOW),
            },
        ] {
            let line = line(fault).expect("a stale line");
            assert!(
                line.starts_with("queue     stale: queue kept from an earlier read, "),
                "{fault:?}: {line}"
            );
            assert!(!line.contains("refused"), "{fault:?}: {line}");
        }
    }

    /// The closed read whose failure keeps a part stale notes a refusal
    /// too, and only a refusal.
    #[test]
    fn a_refused_closed_read_is_noted_for_the_stale_line() {
        use tehas_ports::Refusal;
        let d = temp("refused-closed");
        fs::create_dir_all(adapter_fails::path(d.path()).parent().unwrap()).unwrap();
        for (fault, want) in [
            (
                Fault::Refused(Refusal::Invalid),
                Some("refused: an input is not valid"),
            ),
            (Fault::Server { applied: false }, None),
        ] {
            let site = Faulty::new(FakeSite::new(&closed_world()))
                .on(Op::Tickets(TicketsOp::ClosedSince), fault);
            let mut t = site
                .tickets(&Actor::Operator, Caller::new("status"))
                .unwrap();
            let why = Cell::new(None);
            let (events, _) =
                closed_read(d.path(), &mut *t, At::new(0), At::new(0), &WATCHED, &why);
            assert!(events.is_none(), "{fault:?}");
            assert_eq!(why.get(), want, "{fault:?}");
        }
    }

    #[test]
    fn the_keys_of_the_snapshot_stay_in_their_order() {
        let s = snapshot(&facts(&[], Vec::new()));
        let keys: Vec<&str> = match &s {
            J::Obj(o) => o.iter().map(|(k, _)| k.as_str()).collect(),
            _ => panic!(),
        };
        assert_eq!(
            keys,
            [
                "generatedAt",
                "queueAt",
                "completedAt",
                "repo",
                "paused",
                "pause",
                "noResources",
                "running",
                "queued",
                "awaiting",
                "stopped",
                "planned",
                "planning",
                "completed",
                "links"
            ]
        );
        let mut f = facts(&[], Vec::new());
        f.count = Some(J::num(3.0));
        f.links = obj(vec![(
            "completed",
            J::str("https://fake.test/acme/widget/t"),
        )]);
        let s = snapshot(&f);
        let J::Obj(o) = &s else { panic!() };
        assert_eq!(o[14].0, "completedCount");
        assert_eq!(o[15].0, "links");
        assert_eq!(
            s.at(&["links", "completed"]).as_str().unwrap(),
            "https://fake.test/acme/widget/t"
        );
    }

    #[test]
    fn every_list_its_readers_name_is_in_the_snapshot() {
        let s = snapshot(&facts(&[], Vec::new()));
        for name in tehas_core::queue_lists::LISTS {
            assert!(matches!(s.get(name), J::Arr(_)), "{name}");
        }
    }

    #[test]
    fn the_lists_of_a_snapshot() {
        let ready = Mark::Act(Act::Approve);
        let running = Mark::State(State::Running);
        let plan = Mark::Act(Act::Plan);
        let needs = Mark::State(State::NeedsPerson);
        let issues = [
            digest(4, TicketState::Open, std::slice::from_ref(&ready)),
            digest(3, TicketState::Open, std::slice::from_ref(&ready)),
            digest(1, TicketState::Open, std::slice::from_ref(&ready)),
            digest(
                5,
                TicketState::Closed(CloseReason::Done),
                std::slice::from_ref(&ready),
            ),
            digest(6, TicketState::Open, &[plan]),
            digest(7, TicketState::Open, &[running, needs.clone()]),
            digest(8, TicketState::Open, &[needs]),
        ];
        let shipped = vec![
            j(r#"{"number":20,"closedAt":"2026-01-01T00:00:00Z","labels":[]}"#),
            j(r#"{"number":21,"closedAt":"2026-01-02T00:00:00Z"}"#),
            j(r#"{"number":22,"closedAt":"2026-01-02T00:00:00Z"}"#),
        ];
        let s = snapshot(&facts(&issues, shipped));
        let nums = |k: &str| numbers(&s, k).iter().map(|n| n.dump()).collect::<Vec<_>>();
        // No number is left out of the lists: issue 1 is ordinary work.
        assert_eq!(nums("queued"), ["1", "3", "4"]);
        assert_eq!(nums("running"), ["7"]);
        assert!(s.at(&["pause", "label"]).is_null());
        assert!(s.at(&["pause", "lifted"]).is_null());
        assert_eq!(nums("stopped"), ["8"]);
        assert_eq!(nums("planned"), ["6"]);
        assert_eq!(s.get("planning").dump(), "1");
        // Sorted by the close and reversed: equal times come last named, first.
        assert_eq!(nums("completed"), ["22", "21", "20"]);
        assert_eq!(s.get("completed").items()[2].len(), 6);
    }

    #[test]
    fn the_flag_never_publishes_who_wrote_it_and_a_damaged_one_holds() {
        let dir = temp("flag");
        let f = dir.join("pause.json");
        assert_eq!(host_pause_flag(&f), (J::Null, false));
        fs::write(&f, r#"{"by":"boss","at":"T","reason":"a\nb"}"#).unwrap();
        let (flag, held) = host_pause_flag(&f);
        assert!(held);
        assert_eq!(flag.dump(), r#"{"at":"T","reason":"a b"}"#);
        let damaged = r#"{"at":null,"reason":null}"#;
        for bad in [
            "not a flag",
            "[]",
            r#"{"at":"T"}"#,
            r#"{"at":1,"reason":"r"}"#,
        ] {
            fs::write(&f, bad).unwrap();
            let (flag, held) = host_pause_flag(&f);
            assert!(held, "{bad}");
            assert_eq!(flag.dump(), damaged, "{bad}");
        }
        // A link whose target is gone holds too, as the dispatcher reads it.
        fs::remove_file(&f).unwrap();
        std::os::unix::fs::symlink(dir.join("gone.json"), &f).unwrap();
        let (flag, held) = host_pause_flag(&f);
        assert!(held);
        assert_eq!(flag.dump(), damaged);
    }

    #[test]
    fn no_resources_is_said_from_a_fresh_poll_alone() {
        let dir = temp("resources");
        let f = dir.join("dispatch.json");
        assert!(!no_resources(&f, NOW));
        let file = |why: &str, age: i64| {
            let at = time::iso(NOW - age);
            format!(r#"{{"why":"{why}","time":"{at}"}}"#)
        };
        let says = |text: &str| {
            fs::write(&f, text).unwrap();
            no_resources(&f, NOW)
        };
        assert!(says(&file("resources", 599)));
        assert!(!says(&file("resources", 600)));
        assert!(!says(&file("room", 5)));
        for bad in [
            "",
            "[]",
            "not json",
            "{} {}",
            r#"{"why":"resources","time":7}"#,
        ] {
            assert!(!says(bad), "{bad}");
        }
    }

    #[test]
    fn the_snapshot_before_is_an_object_of_the_last_hour() {
        let dir = temp("before");
        let f = dir.join("status.json");
        assert_eq!(before(&f, NOW), J::Null);
        let of = |age: i64| format!(r#"{{"generatedAt":"{}"}}"#, time::iso(NOW - age));
        fs::write(&f, of(3599)).unwrap();
        assert!(!before(&f, NOW).is_null());
        fs::write(&f, of(3600)).unwrap();
        assert!(before(&f, NOW).is_null());
        for bad in ["[]", "not json", r#"{"generatedAt":7}"#, "{}"] {
            fs::write(&f, bad).unwrap();
            assert!(before(&f, NOW).is_null(), "{bad}");
        }
    }

    fn at(age: i64) -> String {
        time::iso(NOW - age)
    }

    fn change(issue: &str, event: &'static str, at: Option<i64>) -> Change {
        Change {
            issue: issue.to_string(),
            event,
            at,
        }
    }

    #[test]
    fn a_change_since_the_snapshot_before_is_an_event() {
        let was = j(
            r#"{"queued":[{"number":3}],"running":[{"number":6}],"awaiting":[{"number":5},{"number":7}],"stopped":[],"completed":[{"number":20}]}"#,
        );
        let now_snapshot = j(&format!(
            r#"{{"awaiting":[{{"number":5}},{{"number":8}}],"stopped":[{{"number":9}}],
              "completed":[{{"number":20,"closedAt":"{a}"}},{{"number":21,"closedAt":"{a}"}},{{"number":22,"closedAt":"{old}"}}]}}"#,
            a = at(60),
            old = at(EVENT_WINDOW + 1)
        ));
        // 6 is open: the read of the closed ones names the others.
        let closed: Vec<ClosedTicket> = [3u64, 7, 1, 21, 30]
            .iter()
            .map(|n| closed_at(*n, NOW - 60))
            .collect();
        assert_eq!(
            events(&now_snapshot, &was, &closed, NOW),
            [
                change("8", "awaiting", None),
                change("9", "stopped", None),
                change("21", "merged", Some(NOW - 60)),
                change("3", "closed", Some(NOW - 60)),
            ]
        );
    }

    #[test]
    fn with_no_snapshot_before_only_what_carries_its_own_time_is_an_event() {
        let now_snapshot = j(&format!(
            r#"{{"awaiting":[{{"number":5}}],"stopped":[{{"number":9}}],"completed":[{{"number":21,"closedAt":"{a}"}}]}}"#,
            a = at(60)
        ));
        let closed = vec![
            closed_at(30, NOW - 60),
            closed_at(31, NOW - (EVENT_WINDOW + 1)),
        ];
        assert_eq!(
            events(&now_snapshot, &J::Null, &closed, NOW),
            [
                change("21", "merged", Some(NOW - 60)),
                change("30", "closed", Some(NOW - 60)),
            ]
        );
    }

    fn writes(site: &impl Site) -> Box<dyn TicketWrites + Send> {
        site.ticket_writes(&Actor::Ours(Scope::Full), Caller::new("status"))
            .unwrap()
    }

    fn key(n: u64) -> TicketKey {
        TicketKey::Number(NonZeroU64::new(n).unwrap())
    }

    fn shipped_on(n: u64) -> Write {
        Write::Mark {
            ticket: key(n),
            mark: Mark::State(tehas_ports::State::Shipped),
        }
    }

    fn issues(numbers: &[u64]) -> World {
        numbers
            .iter()
            .fold(World::new(), |w, n| w.ticket(*n, |t| t))
    }

    #[test]
    fn each_issue_that_lacks_the_shipped_mark_is_given_it_once_in_order() {
        let world = issues(&[20, 21, 22]);
        mark_shipped(&mut *writes(&FakeSite::new(&world)), &[key(22), key(20)]);
        let wrote: Vec<Write> = world.wrote().into_iter().map(|w| w.what).collect();
        assert_eq!(wrote, [shipped_on(22), shipped_on(20)]);
    }

    #[test]
    fn no_issue_lacking_it_is_no_request() {
        let world = issues(&[20]);
        mark_shipped(&mut *writes(&FakeSite::new(&world)), &[]);
        assert!(world.wrote().is_empty());
        assert_eq!(world.sent(), 0);
    }

    #[test]
    fn a_mark_that_fails_leaves_the_others_asked() {
        let world = issues(&[20, 21]);
        let site = Faulty::new(FakeSite::new(&world))
            .on(
                Op::Tickets(TicketsOp::Mark),
                Fault::Server { applied: false },
            )
            .times(1);
        mark_shipped(&mut *writes(&site), &[key(20), key(21)]);
        let wrote: Vec<Write> = world.wrote().into_iter().map(|w| w.what).collect();
        assert_eq!(wrote, [shipped_on(21)]);
    }

    #[test]
    fn a_read_starts_an_hour_before_the_last_completed_read_or_a_day_back() {
        let now = time::from_iso("2026-03-02T12:00:00Z").unwrap();
        let at = |prev: &str| shipped_since(&j(prev), now).secs();
        assert_eq!(
            at(r#"{"completedAt":"2026-03-02T11:00:00Z"}"#),
            now - 2 * 3600
        );
        for none in [
            "null",
            "{}",
            r#"{"completedAt":"yesterday"}"#,
            r#"{"completedAt":7}"#,
            r#"{"completedAt":"2026-03-02T12:00:01Z"}"#,
        ] {
            assert_eq!(at(none), now - 24 * 3600, "{none}");
        }
    }

    /// Tickets `numbers`, each closed with a change of this project merged
    /// that closes it, read as tehasbot status reads them.
    fn shipped_now(numbers: &[u64]) -> Vec<tehas_ports::ClosedTicket> {
        let w = World::new();
        w.clock().set(At::new(1_800_000_000));
        let w = numbers.iter().copied().fold(w, ship);
        let site = FakeSite::new(&w);
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        shipped::since(&mut *t, At::new(0), &[]).unwrap()
    }

    #[test]
    fn completed_is_this_reads_shipped_and_the_ones_before_newest_first() {
        let read = shipped_now(&[20, 21]);
        let closed = time::iso(read[0].closed.secs());
        let before = j(r#"{"completed":[
            {"number":21,"title":"old","url":"u","createdAt":"2000-01-01T00:00:00Z","updatedAt":"2000-01-01T00:00:00Z","closedAt":"2000-01-01T00:00:00Z","extra":1},
            {"number":5,"title":"five","url":"u5","createdAt":"2000-01-01T00:00:00Z","updatedAt":"2000-01-02T00:00:00Z","closedAt":"2000-01-02T00:00:00Z"}]}"#);
        let got = completed_of(&read, &before);
        let numbers: Vec<String> = got.iter().map(|n| n.get("number").text()).collect();
        assert_eq!(numbers.len(), 3, "{got:?}");
        assert!(
            numbers[..2].contains(&"20".to_string()) && numbers[..2].contains(&"21".to_string())
        );
        assert_eq!(numbers[2], "5", "the one before, older, after");
        // This read's own fields, not the file's: and only the six fields.
        let n21 = got.iter().find(|n| n.get("number").text() == "21").unwrap();
        assert_eq!(n21.get("closedAt").as_str(), Some(closed.as_str()));
        assert_ne!(n21.get("title").as_str(), Some("old"));
        assert!(got[2].get("extra").is_null());
        assert_eq!(got[2].get("url").as_str(), Some("u5"));
    }

    #[test]
    fn completed_holds_at_most_a_hundred_and_drops_the_oldest() {
        let items: Vec<String> = (1..=150)
            .map(|n| {
                format!(
                    r#"{{"number":{n},"closedAt":"{}"}}"#,
                    time::iso(1_700_000_000 + n)
                )
            })
            .collect();
        let before = j(&format!(r#"{{"completed":[{}]}}"#, items.join(",")));
        let got = completed_of(&shipped_now(&[]), &before);
        assert_eq!(got.len(), 100);
        assert_eq!(got[0].get("number").text(), "150");
        assert_eq!(got[99].get("number").text(), "51");
        assert!(completed_of(&[], &j("null")).is_empty());
    }

    /// Ticket `n` closed now, with a change of this project merged that
    /// closes it.
    fn ship(w: World, n: u64) -> World {
        let merged = ChangeState::Merged {
            at: w.now(),
            by: None,
            commit: None,
        };
        w.ticket(n, |t| t.closed(CloseReason::Done))
            .change(n + 1000, &format!("work/{n}"), |c| {
                c.closes(n).state(merged)
            })
    }

    /// Ticket 3, in work, closed by hand; a minute on tickets 1 and 20
    /// shipped; an hour on ticket 21 shipped and ticket 4, waiting for its
    /// approval, closed by hand. The clock reads the end.
    fn closed_world() -> World {
        let w = World::new().ticket(3, |t| {
            t.mark(Mark::State(State::Running))
                .closed(CloseReason::Done)
        });
        w.advance(60);
        let w = ship(ship(w, 1), 20);
        w.advance(3600);
        ship(w, 21).ticket(4, |t| {
            t.mark(Mark::Act(Act::Approve)).closed(CloseReason::Done)
        })
    }

    /// The run's one closed read over `site`.
    fn read_closed(
        site: &impl Site,
        home: &Path,
        events: At,
        shipped: At,
    ) -> (Option<Vec<ClosedTicket>>, Option<Got<Vec<ClosedTicket>>>) {
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        closed_read(home, &mut *t, events, shipped, &WATCHED, &Cell::new(None))
    }

    /// The shipped tickets read on their own, as shipped.rs reads them.
    fn shipped_alone(w: &World, since: At) -> Got<Vec<ClosedTicket>> {
        let site = FakeSite::new(w);
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        shipped::since(&mut *t, since, &[])
    }

    fn keys_of(tickets: &[ClosedTicket]) -> Vec<TicketKey> {
        tickets.iter().map(|t| t.digest.key.clone()).collect()
    }

    #[test]
    fn one_closed_read_gives_the_events_theirs_and_the_shipped_their_slice() {
        let w = closed_world();
        let d = temp("closed-once");
        let half = At::new(w.now().secs() - 1800);
        for from in [At::new(0), half] {
            let site = Faulty::new(FakeSite::new(&w));
            let (events, shipped) = read_closed(&site, d.path(), At::new(0), from);
            assert_eq!(site.requests(), 1);
            assert_eq!(keys_of(&events.unwrap()), [key(4), key(3)]);
            assert_eq!(shipped, Some(shipped_alone(&w, from)));
        }
        // Ticket 1 is ordinary work: the shipped slice names it.
        assert!(keys_of(&shipped_alone(&w, At::new(0)).unwrap()).contains(&key(1)));
        assert_eq!(keys_of(&shipped_alone(&w, half).unwrap()), [key(21)]);
    }

    #[test]
    fn a_cut_closed_read_names_no_events_and_leaves_the_shipped_to_their_own_read() {
        let d = temp("closed-cut");
        let site = Faulty::new(FakeSite::new(&closed_world()))
            .on(Op::Tickets(TicketsOp::ClosedSince), Fault::Cut);
        let got = read_closed(&site, d.path(), At::new(0), At::new(0));
        // The window read is cut, so the marks' read is asked too; that one
        // is cut as well, so the no-events answer stands.
        assert_eq!(got, (Some(Vec::new()), None));
        assert_eq!(site.requests(), 2);
        assert!(!adapter_fails::path(d.path()).exists());
    }

    #[test]
    fn a_failed_closed_read_keeps_the_lists_and_leaves_the_shipped_to_their_own_read() {
        let d = temp("closed-failed");
        let h = d.path();
        fs::create_dir_all(adapter_fails::path(h).parent().unwrap()).unwrap();
        let site = Faulty::new(FakeSite::new(&closed_world()))
            .on(Op::Tickets(TicketsOp::ClosedSince), Fault::Unreachable);
        assert_eq!(read_closed(&site, h, At::new(0), At::new(0)), (None, None));
        assert_eq!(site.requests(), 1);
        let text = fs::read_to_string(adapter_fails::path(h)).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
    }

    #[test]
    fn a_shipped_time_before_the_window_is_left_to_its_own_read() {
        let w = closed_world();
        let d = temp("closed-window");
        let window = At::new(w.now().secs() - 1800);
        let site = Faulty::new(FakeSite::new(&w));
        let (events, shipped) = read_closed(&site, d.path(), window, At::new(window.secs() - 1));
        assert_eq!((keys_of(&events.unwrap()), shipped), (vec![key(4)], None));
        assert_eq!(site.requests(), 1);
    }

    #[test]
    fn more_shipped_than_a_page_in_the_slice_is_cut_with_no_second_read() {
        let w = (2..=shipped::PAGE as u64 + 2).fold(World::new(), ship);
        let d = temp("closed-page");
        let site = Faulty::new(FakeSite::new(&w));
        let got = read_closed(&site, d.path(), At::new(0), At::new(0));
        let cut = Some(Err(Outcome::Unread(tehas_ports::Unread::Cut)));
        assert_eq!(got, (Some(Vec::new()), cut));
        assert_eq!(site.requests(), 1);
    }

    /// Past `QUEUE_MOST` watched issues the marked list read is cut: it is
    /// named, its part of the snapshot is stale, and the failure goes on
    /// the host's record of failed GitHub calls. The lists keep the file's
    /// before; a partial list is never a whole answer.
    #[test]
    fn past_its_ceiling_the_queue_read_is_cut_and_named() {
        let running = Mark::State(State::Running);
        let w = (2..=u64::from(QUEUE_MOST) + 2).fold(World::new(), |w, n| {
            w.ticket(n, |t| t.mark(running.clone()))
        });
        let site = Faulty::new(FakeSite::new(&w));
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        let d = temp("queue-most");
        let h = d.path();
        fs::create_dir_all(adapter_fails::path(h).parent().unwrap()).unwrap();
        let got = attempt(
            h,
            Instant::now(),
            "the list of issues",
            Some("queue"),
            &mut *t,
            &mut Budget::new(),
            |t| open_with_any(t, &WATCHED, Bound::from(MOST)),
        );
        assert_eq!(got, None);
        let text = fs::read_to_string(adapter_fails::path(h)).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
    }

    /// A watched issue keeps its place in the lists though it is older
    /// than the newest `QUEUE_MOST` issues: the read is bounded by the
    /// watched issues it names, not by the issues that moved last. Each
    /// mark's list fits one page, so the poll asks once a mark.
    #[test]
    fn an_older_watched_ticket_is_listed_though_newer_issues_fill_the_window() {
        let running = Mark::State(State::Running);
        let w = (2..=252u64).fold(World::new(), |w, n| {
            w.ticket(n, |t| if n <= 4 { t.mark(running.clone()) } else { t })
        });
        let site = Faulty::new(FakeSite::new(&w));
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        let d = temp("older-watched");
        let took = attempt(
            d.path(),
            Instant::now(),
            "the list of issues",
            Some("queue"),
            &mut *t,
            &mut Budget::new(),
            |t| open_with_any(t, &WATCHED, Bound::from(MOST)),
        )
        .expect("the watched issues fit one page");
        let s = snapshot(&facts(&took, Vec::new()));
        let nums = numbers(&s, "running")
            .iter()
            .map(|n| n.dump())
            .collect::<Vec<_>>();
        assert_eq!(nums, ["2", "3", "4"]);
        assert_eq!(site.requests(), WATCHED.len() as u32);
    }

    /// The open tickets are asked one mark at a time, never as a list of
    /// several marks, which a site may have to walk every open ticket for. A
    /// ticket on two of the lists is there once, all of them by number, and
    /// more than the bound on the lists together is a cut read.
    #[test]
    fn the_open_tickets_are_asked_by_one_mark_and_joined_by_number() {
        let w = World::new()
            .ticket(2, |t| t.mark(Mark::State(State::Planning)))
            .ticket(3, |t| {
                t.mark(Mark::State(State::Running))
                    .mark(Mark::Act(Act::Approve))
            })
            .ticket(4, |t| t)
            .ticket(5, |t| t.mark(Mark::Act(Act::Approve)));
        let site = Faulty::new(FakeSite::new(&w));
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        let bound = |n| Bound::new(n).unwrap();
        let got = open_with_any(&mut *t, &WATCHED, bound(3)).unwrap();
        let keys: Vec<TicketKey> = got.into_iter().map(|d| d.key).collect();
        assert_eq!(keys, [key(2), key(3), key(5)]);
        assert_eq!(site.calls(Op::Tickets(TicketsOp::List)), 6);
        // Two fit each list and three are on the lists together.
        assert_eq!(
            open_with_any(&mut *t, &WATCHED, bound(2)),
            Err(Outcome::Unread(tehas_ports::Unread::Cut))
        );
    }

    /// When each mark's list fits one page, the open read is one request a
    /// mark and the closed window is one more.
    #[test]
    fn the_open_lists_and_the_closed_window_are_seven_requests_when_they_fit() {
        let running = Mark::State(State::Running);
        let w = (5..=7u64).fold(closed_world(), |w, n| {
            w.ticket(n, |t| t.mark(running.clone()))
        });
        let d = temp("parity");
        let site = Faulty::new(FakeSite::new(&w));
        let mut t = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        let open = attempt(
            d.path(),
            Instant::now(),
            "the list of issues",
            Some("queue"),
            &mut *t,
            &mut Budget::new(),
            |t| open_with_any(t, &WATCHED, Bound::from(MOST)),
        )
        .expect("the watched issues fit one page");
        assert_eq!(open.len(), 3);
        let (events, shipped) = read_closed(&site, d.path(), At::new(0), At::new(0));
        assert_eq!(keys_of(&events.unwrap()), [key(4), key(3)]);
        assert!(shipped.is_some());
        assert_eq!(site.requests(), 7);
    }

    /// A window read cut at `CLOSED_MOST` does not silence the closed
    /// events: the read narrowed to the watched marks names them, and the
    /// shipped are left to their own read, as after any cut window.
    #[test]
    fn a_cut_window_read_still_names_the_closed_events_the_marks_hold() {
        let w = (100..=1100u64).fold(closed_world(), |w, n| {
            w.ticket(n, |t| t.closed(CloseReason::Done))
        });
        let d = temp("marks-on-cut");
        let site = Faulty::new(FakeSite::new(&w));
        let (events, shipped) = read_closed(&site, d.path(), At::new(0), At::new(0));
        assert_eq!(keys_of(&events.unwrap()), [key(4), key(3)]);
        assert_eq!(shipped, None);
        assert_eq!(site.requests(), 2);
    }

    /// A marks read that GitHub refuses is named and leaves no list short:
    /// the run names no closed events, as a failed read does, never a part
    /// of what the marks hold.
    #[test]
    fn a_refused_marks_read_is_named_and_leaves_no_short_list() {
        let w = (100..=1100u64).fold(closed_world(), |w, n| {
            w.ticket(n, |t| t.closed(CloseReason::Done))
        });
        let d = temp("marks-refused");
        let site = Faulty::new(FakeSite::new(&w))
            .on(Op::Tickets(TicketsOp::ClosedSince), Fault::Timeout)
            .after(1);
        let got = read_closed(&site, d.path(), At::new(0), At::new(0));
        assert_eq!(got, (Some(Vec::new()), None));
        assert_eq!(site.requests(), 2);
    }

    /// The harm: anyone is served the file, and it names the folder that the factory
    /// stands in.
    #[test]
    fn the_written_status_names_no_folder_of_the_factory() {
        let home = temp("home-in-status");
        let live = Home::new(&*home).live_dir();
        fs::create_dir(&live).unwrap();
        let said = J::Str(format!("could not read {}/x", home.display()));
        put(&live, &obj(vec![("why", said)])).unwrap();
        let file = fs::read_to_string(live.join("status.json")).unwrap();
        assert!(file.contains("\"could not read ~/tehas/x\""), "{file}");
    }
}
