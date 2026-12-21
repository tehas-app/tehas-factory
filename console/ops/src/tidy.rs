//! The poll's tidy of closed issues: tehas's state labels come off them, and
//! `tehas:shipped` goes on the ones a merged pull request closed. A label that
//! says a closed issue awaits a merge, or waits for a cycle, is wrong on the
//! issue page, in label searches and on the dashboard's links.
//!
//!   console tidy run [--dry-run]
//!     tehas-dispatch runs this once a poll, after the rest of the poll, and
//!     passes on --dry-run, which says what would change and changes nothing.
//!     It reads TEHAS_REPO and TEHAS_HOME from the environment tehas_load
//!     left. `--tally <file>`, first, is the poll's alone: what tidy asked of
//!     the site, for the poll's cost (tehas_core::poll_cost). The operator's
//!     site bounds its own answers.
//!     Every read and every write of the poll goes through the operator's
//!     site, as the poll's other answers do (tehas_core::retry's second try
//!     on a bad minute is no longer the poll's own: the site's adapter
//!     retries, not this file):
//!       - one read of the closed issues that carry a state label, the newest
//!         `updated` first, up to `shipped::PAGE`, the rest on later polls:
//!         `Tickets::recent` with the closed filter and the state marks, in
//!         parts where the site cannot ask for all of them at once;
//!       - one read of what closed them, for the issues that may earn the label,
//!         `Tickets::several_with_closers` on the handle the console's main
//!         gives, judged by `shipped::by_merge`;
//!       - one write per label change: `TicketWrites::unmark` of every state
//!         mark the issue carries and, for an issue a merge closed,
//!         `TicketWrites::mark` of the label of a merge. The port has no
//!         batch form: one label change per call is its shape.
//!
//! An issue whose cycle holds its lock waits for the cycle. A failed read still
//! takes the state labels off, and earns no label on a guess. Its line says
//! the port's outcome for the search and for the closers' read, and it goes
//! on the host's record of failed GitHub calls (tehas_core::adapter_fails).
//! The closers' read fails whole when any one issue of it did not read. tehas:shipped,
//! needs-human-attention and the labels a person chooses never come off.
//! tehasbot status gives the same label from the same rule (src/shipped.rs).
//!
//! Exit: 0 nothing was left to remove, or all of it came off; 1 the search
//! failed or could not be read, or a label change failed (each is
//! logged, and the issues after it are still tidied); 2 no such verb; 64 an
//! argument `run` does not know; 78 the settings are missing or malformed,
//! or no site stands to answer the reads or the writes.

use crate::shipped::{self, PAGE};
use std::env;
use std::io::Write as _;
use std::num::NonZeroU32;
use std::path::Path;
use tehas_core::adapter_fails;
use tehas_core::cycle_notes::Note;
use tehas_core::home::Home;
use tehas_core::lock::{probe, Probe};
use tehas_core::poll_cost::Tally;
use tehas_core::read_only;
use tehas_core::time;
use tehas_ports::{
    Act, Did, Filter, Got, Mark, Outcome, Refusal, State, TicketDigest, TicketKey, TicketState,
    TicketWrites, Tickets, Took, WithCloser, WriteKind,
};

/// The marks that say work is in progress or waiting: all that is ever
/// taken off, whatever the read sent back. A new one is added here on purpose:
/// a test below reads `host/labels.tsv` and refuses a label of the table that is
/// neither here nor in its list of the labels a closed issue keeps.
const STATES: [Mark; 9] = [
    Mark::State(State::Running),
    Mark::State(State::AwaitingMerge),
    Mark::State(State::Question),
    Mark::State(State::Planning),
    Mark::State(State::Refreshing),
    Mark::Act(Act::Block),
    Mark::Act(Act::Approve),
    Mark::Act(Act::Plan),
    Mark::Act(Act::Refine),
];

/// The labels of one poll, as the site spells the marks.
struct Labels {
    /// The marks of `STATES` with the label of each as the site spells it,
    /// in the order of `STATES`. A mark the site does not spell is left
    /// out, so no empty name reaches the log.
    states: Vec<(Mark, String)>,
    /// The label of a merge, which tidy gives and never takes off. It is not
    /// in the search: one that named it would take the label of a merge off
    /// the closed issues of a merge.
    shipped: String,
}

impl Labels {
    fn of(name: &dyn Fn(&Mark) -> Result<String, String>) -> Result<Labels, String> {
        let mut states = Vec::new();
        for state in STATES.iter() {
            let label = name(state)?;
            if !label.is_empty() {
                states.push((state.clone(), label));
            }
        }
        Ok(Labels {
            states,
            shipped: name(&shipped::MARK)?,
        })
    }

    /// The labels of `states`, in its order. The test law of the table reads
    /// them; the poll writes each row's labels from `states` itself.
    #[cfg(test)]
    fn words(&self) -> Vec<String> {
        self.states.iter().map(|(_, word)| word.clone()).collect()
    }
}

/// The read answers for a page at most, so a list of a thousand is no search
/// of this poll: past the page the rest keep their labels for later polls.
const FIRST: NonZeroU32 = match NonZeroU32::new(PAGE as u32) {
    Some(n) => n,
    None => panic!("PAGE is above 0"),
};

/// The help, with the label of a merge as the site spells it.
fn usage(shipped: &str) -> String {
    format!(
        "\
Usage:
  console tidy run             take the state labels off closed issues, and put
                               {shipped} on the ones a merged pull request closed
  console tidy run --dry-run   say what it would change, change nothing
  console tidy run -h|--help   print this text and exit 0
"
    )
}

/// Makes the poll's tickets read handle: the console's main gives it, the
/// one place that names the adapter.
pub type MakeTickets = dyn Fn() -> Result<Box<dyn Tickets>, String>;

/// A mark's label as the site spells it: the console's main gives the
/// adapter's. A refusal of the operator's site is a refusal of the run: the
/// reason is said and no read and no write follow.
pub fn main(
    given: &[String],
    tickets: &MakeTickets,
    name: &dyn Fn(&Mark) -> Result<String, String>,
) -> u8 {
    match given.split_first() {
        Some((verb, rest)) if verb == "run" => run(rest, tickets, name),
        _ => {
            eprintln!("console tidy: usage: run [--dry-run]");
            2
        }
    }
}

fn run(
    given: &[String],
    tickets: &MakeTickets,
    name: &dyn Fn(&Mark) -> Result<String, String>,
) -> u8 {
    let labels = match Labels::of(name) {
        Ok(labels) => labels,
        Err(why) => {
            eprintln!("console tidy: {why}");
            return 78;
        }
    };
    let (tally, given) = match given {
        [flag, file, rest @ ..] if flag == "--tally" => (Some(Path::new(file)), rest),
        _ => (None, given),
    };
    let dry = match arguments(given) {
        Ok(Some(dry)) => dry,
        Ok(None) => {
            tehas_core::out!("{}", usage(&labels.shipped));
            return 0;
        }
        Err(word) => {
            eprint!(
                "tehas tidy: unknown argument: {word}\n{}",
                usage(&labels.shipped)
            );
            return 64;
        }
    };
    let settings = match settings(|name| env::var(name).ok()) {
        Ok(settings) => settings,
        Err(why) => {
            eprintln!("tehas: {why}");
            return 78;
        }
    };
    let mut closers = match tickets() {
        Ok(closers) => closers,
        Err(why) => {
            eprintln!("console tidy: {why}");
            return 78;
        }
    };
    let mut writes = match writes_handle(&settings.home) {
        Ok(writes) => writes,
        Err(why) => {
            eprintln!("console tidy: {why}");
            return 78;
        }
    };
    // The count is for the poll's cost alone: without its file tidy works on.
    let tally = tally.map_or_else(Tally::default, |file| {
        Tally::at(file).unwrap_or_else(|why| {
            eprintln!("console tidy: the calls are not counted: {why}");
            Tally::default()
        })
    });
    let at = Home::new(&settings.home);
    // A lock that cannot be read is no free lock: the issue waits for a later poll.
    let running = |n: u64| {
        !matches!(
            probe(&at.cycle_note(n, Note::Lock)),
            Probe::Absent | Probe::Free
        )
    };
    tidy(
        &settings,
        &labels,
        dry,
        &mut Asks {
            tickets: &mut *closers,
            writes: &mut *writes,
            tally,
        },
        &running,
        &mut |line| {
            let _ = writeln!(std::io::stdout(), "{} {line}", time::iso(time::now()));
        },
    )
}

/// The poll's write handle: the marks go on and off through the operator's
/// site, asked as the factory by `tidy` and pinned by the id on record, as
/// the console's own makers ask it. No site standing is a refusal of the
/// write: GitHub is asked no other way, as the maker's refusal of the reads
/// is none.
fn writes_handle(home: &str) -> Result<Box<dyn TicketWrites>, String> {
    use tehas_ports::{Actor, Caller, Scope};
    let at = Path::new(home);
    let pin = crate::operator::project_pin(at);
    match crate::operator::operator_site_in(&|name: &str| env::var(name).ok(), Some(at), pin)? {
        Some(site) => site
            .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("tidy"))
            .map(|h| h as Box<dyn TicketWrites>)
            .map_err(|_| "no site serves the ticket writes port".to_string()),
        // No adapter host stands for this instance: no site serves the port,
        // and the host's own command is no other way to GitHub.
        None => Err("no site serves the ticket writes port".to_string()),
    }
}

/// `--dry-run` or not, None for help, and the first word `run` does not know.
fn arguments(given: &[String]) -> Result<Option<bool>, &str> {
    let help = |word: &str| word == "-h" || word == "--help";
    match given {
        [] => Ok(Some(false)),
        [one] if help(one) => Ok(None),
        [one] if one == "--dry-run" => Ok(Some(true)),
        [first, second, ..] if help(first) || first == "--dry-run" => Err(second),
        [first, ..] => Err(first),
    }
}

struct Settings {
    home: String,
}

/// The settings tidy reads. `lib/config.sh`
/// loaded them; a run without `TEHAS_REPO` stops here before it calls
/// anything.
fn settings(get: impl Fn(&str) -> Option<String>) -> Result<Settings, String> {
    let file = format!(
        "{}/instance.env",
        get("TEHAS_INSTANCE_DIR")
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "?".to_string())
    );
    let set = |name: &str| {
        get(name)
            .filter(|v| !v.trim_matches(' ').is_empty())
            .ok_or_else(|| format!("{name} is not set (see {file})"))
    };
    let repo = set("TEHAS_REPO")?;
    if !tehas_core::settings::repo_shaped(&repo) {
        return Err(format!(
            "TEHAS_REPO is not valid: expected owner/name (see {file})"
        ));
    }
    let home = get("TEHAS_HOME")
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| format!("{}/tehas", get("HOME").unwrap_or_default()));
    Ok(Settings { home })
}

/// What tidy asks of the site, each call on the poll's tally.
struct Asks<'a> {
    tickets: &'a mut dyn Tickets,
    writes: &'a mut dyn TicketWrites,
    tally: Tally,
}

impl Asks<'_> {
    fn recent(&mut self, filter: &Filter) -> Got<Took<TicketDigest>> {
        let got = self.tickets.recent(filter, FIRST);
        self.tally.call();
        got
    }

    fn several_with_closers(&mut self, keys: &[TicketKey]) -> Vec<(TicketKey, Got<WithCloser>)> {
        let got = self.tickets.several_with_closers(keys);
        self.tally.call();
        got
    }

    fn mark(&mut self, key: &TicketKey, mark: &Mark) -> Did {
        let did = self.writes.mark(key, mark);
        self.tally.write(WriteKind::Mark, did.is_ok());
        did
    }

    fn unmark(&mut self, key: &TicketKey, mark: &Mark) -> Did {
        let did = self.writes.unmark(key, mark);
        self.tally.write(WriteKind::Unmark, did.is_ok());
        did
    }
}

/// The two passes of one poll: `running` says whose cycle holds its lock, and
/// `say` is the log. The status is the command's exit.
fn tidy(
    settings: &Settings,
    labels: &Labels,
    dry: bool,
    site: &mut Asks,
    running: &dyn Fn(u64) -> bool,
    say: &mut dyn FnMut(&str),
) -> u8 {
    let shipped = labels.shipped.as_str();
    let home = Path::new(&settings.home);
    let mut failed = |line: String, outcome: &Outcome| {
        say(&line);
        // A read through the ports knows its own class: record it, as
        // the status snapshot does.
        adapter_fails::note_outcome(home, time::now(), outcome);
    };
    let marks: Vec<Mark> = labels.states.iter().map(|(mark, _)| mark.clone()).collect();
    let found = match closed_carrying(site, &marks) {
        Ok(found) => found,
        Err(outcome) => {
            failed(
                format!(
                    "WARN: tidy: the search for closed issues with state labels failed: {}",
                    outcome.line()
                ),
                &outcome,
            );
            return 1;
        }
    };
    // The locked issues go after the plan's page is counted: an issue that waits
    // keeps its place among the page, and the read is not asked about it.
    let rows: Vec<Row> = plan(&found, PAGE, labels)
        .into_iter()
        .filter(|row| !running(row.number))
        .collect();

    let asked = rows.iter().filter(|row| row.ask).count();
    let merged = if asked == 0 {
        Ok(Vec::new())
    } else {
        closers(site, &rows)
    };
    let merged = match merged {
        Ok(m) => Some(m),
        Err(outcome) => {
            failed(
                format!(
                    "WARN: tidy: the read of what closed these issues failed: {}, {shipped} was not added for {asked} issues",
                    outcome.line()
                ),
                &outcome,
            );
            None
        }
    };

    let mut rc = 0;
    for row in &rows {
        let n = row.number;
        let off = row.off.join(" ");
        // Only a read that answered says anything per issue: a failed read said
        // so once, and repeats of it read as issues a person closed by hand.
        let ship = row.ask && merged.as_ref().is_some_and(|m| m.contains(&n));
        if row.ask && merged.is_some() && !ship {
            say(&format!(
                "WARN: tidy #{n}: no merged pull request was read as the closer, {shipped} was not added"
            ));
        }
        if dry {
            say(&format!("tidy #{n}: would remove {off}"));
            if ship {
                say(&format!("tidy #{n}: would add {shipped}"));
            }
            continue;
        }
        let mut broke = false;
        let mut held = false;
        for mark in &row.marks {
            let took = site.unmark(&row.key, mark);
            if read_only::was_held(&took) {
                held = true;
            } else if took.is_err() {
                broke = true;
                break;
            }
        }
        if held {
            say(&format!("tidy #{n}: would remove {off}"));
            if ship {
                let _ = site.mark(&row.key, &shipped::MARK);
                say(&format!("tidy #{n}: would add {shipped}"));
            }
            continue;
        }
        if broke {
            say(&format!("WARN: tidy #{n}: could not remove {off}"));
            rc = 1;
            continue;
        }
        say(&format!("tidy #{n}: removed {off}"));
        if ship {
            if site.mark(&row.key, &shipped::MARK).is_ok() {
                say(&format!("tidy #{n}: added {shipped}"));
            } else {
                say(&format!("WARN: tidy #{n}: could not add {shipped}"));
                rc = 1;
            }
        }
    }
    rc
}

/// The closed tickets carrying any of `marks`, the newest moved first. A site
/// may not be able to say all the marks in one question, as where the name of
/// the repository leaves no room for them: it then answers unsupported and
/// asks nothing, and each half of the marks is asked on its own. An issue of
/// two halves comes twice, which `plan` takes once. Each question asked is
/// one call on the poll's tally.
fn closed_carrying(site: &mut Asks, marks: &[Mark]) -> Got<Vec<TicketDigest>> {
    match site.recent(&search(marks)) {
        Ok(found) => Ok(found.items),
        Err(Outcome::Refused(Refusal::Unsupported)) if marks.len() > 1 => {
            let (one, other) = marks.split_at(marks.len() / 2);
            let mut found = closed_carrying(site, one)?;
            found.extend(closed_carrying(site, other)?);
            found.sort_by_key(|t| std::cmp::Reverse(t.updated));
            Ok(found)
        }
        Err(outcome) => Err(outcome),
    }
}

/// `marks`, of the state marks, as one filter of the read. Never the label of
/// a merge: a filter that named it would take it off the closed issues of a
/// merge.
fn search(marks: &[Mark]) -> Filter {
    Filter {
        open: Some(false),
        carrying_any: marks.to_vec(),
        ..Default::default()
    }
}

/// The issues of the one read of the poll that a merged pull request closed,
/// by the rule `tehasbot status` reads with. Err with the port's own outcome
/// when any one issue did not read: the read fails whole, and the record of
/// failed calls keeps the kind that outcome names.
fn closers(site: &mut Asks, rows: &[Row]) -> Result<Vec<u64>, Outcome> {
    let asked: Vec<TicketKey> = rows
        .iter()
        .filter(|row| row.ask)
        .map(|r| r.key.clone())
        .collect();
    let mut merged = Vec::new();
    for (key, got) in site.several_with_closers(&asked) {
        let with = got?;
        if let TicketKey::Number(n) = key {
            if shipped::by_merge(with.closer.as_ref(), &with.merged) {
                merged.push(n.get());
            }
        }
    }
    Ok(merged)
}

/// One closed issue with a label to take off.
#[derive(Debug, PartialEq)]
struct Row {
    /// The ticket, as the read named it.
    key: TicketKey,
    number: u64,
    /// The marks to take off, in the order of `STATES`. Every one is a mark
    /// of `STATES`, so it is safe to pass to the port and to spell in the
    /// log with its label.
    marks: Vec<Mark>,
    /// The labels of `marks`, in the same order: what the log says.
    off: Vec<String>,
    /// Whether the read of the poll is asked about it.
    ask: bool,
}

/// What the poll does, one row per issue. Never on the list: an open issue
/// or one the read gives no state for, an issue with no state mark, and the
/// second naming of an issue. The read is asked about an issue
/// that lacks the label and is among the first `page` such issues: past the
/// ceiling of a read the site answers nothing at all, so the rest keep their
/// labels for a later poll.
fn plan(items: &[TicketDigest], page: usize, labels: &Labels) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut asked = 0;
    let mut seen: Vec<u64> = Vec::new();
    for item in items {
        if !matches!(item.state, TicketState::Closed(_)) {
            continue;
        }
        let TicketKey::Number(number) = item.key.clone() else {
            continue;
        };
        let number = number.get();
        if seen.contains(&number) {
            continue;
        }
        seen.push(number);
        // Only the marks of `STATES` are ever taken off: the site's own
        // names and any other mark reach neither the port nor the log,
        // where a name of its own could carry a line.
        let mut marks = Vec::new();
        let mut off = Vec::new();
        for (mark, word) in &labels.states {
            if item.marks.contains(mark) {
                marks.push(mark.clone());
                off.push(word.clone());
            }
        }
        if off.is_empty() {
            continue;
        }
        let ask = !item.marks.contains(&shipped::MARK) && asked < page;
        if ask {
            asked += 1;
        }
        rows.push(Row {
            key: item.key.clone(),
            number,
            marks,
            off,
            ask,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::num::NonZeroU64;
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
    use tehas_ports::{
        Actor, At, Caller, ChangeNo, ChangeState, Choice, CloseReason, Closer, CommitId, Item,
        MarkName, Site, Write,
    };

    const RUNNING: Mark = Mark::State(State::Running);
    const AWAITING: Mark = Mark::State(State::AwaitingMerge);
    const QUESTION: Mark = Mark::State(State::Question);
    const READY: Mark = Mark::Act(Act::Approve);
    const PLAN: Mark = Mark::Act(Act::Plan);
    const REFINE: Mark = Mark::Act(Act::Refine);
    const NEEDS_PERSON: Mark = Mark::State(State::NeedsPerson);

    /// A mark's label as `host/labels.tsv` names it. `""` for a mark the
    /// table has no row of.
    fn label(m: &Mark) -> Result<String, String> {
        let word = match m {
            Mark::Act(a) => format!("Act::{a:?}"),
            Mark::State(s) => format!("State::{s:?}"),
            Mark::Choice(c) => format!("Choice::{c:?}"),
            Mark::Epic => "Mark::Epic".to_string(),
            _ => return Ok(String::new()),
        };
        Ok(THE_TABLE
            .lines()
            .find_map(|l| {
                let cols: Vec<&str> = l.split('\t').collect();
                (cols.last() == Some(&word.as_str())).then(|| cols[0].to_string())
            })
            .unwrap_or_default())
    }

    fn labels() -> Labels {
        Labels::of(&label).unwrap()
    }

    fn shipped() -> String {
        label(&shipped::MARK).unwrap()
    }

    /// The change number of the merge that closed ticket `n` in a case's
    /// world, apart from every ticket's number.
    fn change_of(n: u64) -> u64 {
        10_000 + n
    }

    fn key(n: u64) -> TicketKey {
        TicketKey::Number(NonZeroU64::new(n).expect("a ticket number"))
    }

    /// A closed issue of a case's world, carrying `marks`: `merged` gives it
    /// a merged change of this project as its closer, `by_hand` a person who
    /// closed it. The read of the poll and the closers' question are one
    /// site, so an issue that is on one is on the other.
    fn closed_with(
        merged: &[(u64, &[Mark])],
        by_hand: &[(u64, &[Mark])],
    ) -> (World, Faulty<FakeSite>) {
        let mut w = World::new();
        for (n, marks) in merged {
            let no = ChangeNo::new(change_of(*n)).unwrap();
            let closer = Closer::Change { no, merged: true };
            w = w.ticket(*n, |t| {
                let mut t = t.closed_by(CloseReason::Done, closer.clone());
                for m in *marks {
                    t = t.mark(m.clone());
                }
                t
            });
        }
        for (n, marks) in by_hand {
            w = w.ticket(*n, |t| {
                let mut t = t.closed(CloseReason::Done);
                for m in *marks {
                    t = t.mark(m.clone());
                }
                t
            });
        }
        let site = Faulty::new(FakeSite::new(&w));
        (w, site)
    }

    /// The site of a poll: the world of `closed_with` behind the faulty.
    fn closed(merged: &[(u64, &[Mark])], by_hand: &[(u64, &[Mark])]) -> Faulty<FakeSite> {
        closed_with(merged, by_hand).1
    }

    /// The digests of a case's rows, in the order given: what the plan sees
    /// when the read answers, each `(number, open, marks)` of the caller's
    /// own making.
    fn digests_of(items: &[(u64, bool, &[Mark])]) -> Vec<TicketDigest> {
        let mut w = World::new();
        for (n, open, marks) in items {
            w = w.ticket(*n, |t| {
                let mut t = if *open {
                    t
                } else {
                    t.closed(CloseReason::Done)
                };
                for m in *marks {
                    t = t.mark(m.clone());
                }
                t
            });
        }
        let site = FakeSite::new(&w);
        let mut read = site.tickets(&Actor::Operator, Caller::new("tidy")).unwrap();
        let got = read
            .recent(&Filter::default(), NonZeroU32::new(1000).unwrap())
            .unwrap();
        let by: HashMap<u64, TicketDigest> = got
            .items
            .into_iter()
            .filter_map(|d| match &d.key {
                TicketKey::Number(n) => Some((n.get(), d)),
                _ => None,
            })
            .collect();
        items
            .iter()
            .filter_map(|(n, _, _)| by.get(n).cloned())
            .collect()
    }

    /// The plan of rows written out by a case.
    fn rows(items: &[(u64, bool, &[Mark])], page: usize) -> Vec<Row> {
        plan(&digests_of(items), page, &labels())
    }

    fn numbers(rows: &[Row]) -> Vec<u64> {
        rows.iter().map(|row| row.number).collect()
    }

    /// The table every label of tehas is created from.
    const THE_TABLE: &str = include_str!("../../../host/labels.tsv");

    /// The labels of one poll that a closed issue keeps, each with why. Together
    /// with `STATES` they are the whole table, and no label is in both.
    const KEPT: [(Mark, &str); 10] = [
        (shipped::MARK, "the mark of a merge, given by tidy itself"),
        (
            NEEDS_PERSON,
            "a person's to take off once they have read the handoff",
        ),
        (
            Mark::State(State::Replaced),
            "a record: the issue a refine filed in its place",
        ),
        (
            Mark::State(State::Refined),
            "a record: later parts are planned by hand",
        ),
        (
            Mark::State(State::Escalated),
            "a record: the millwright left it to a person",
        ),
        (
            Mark::Choice(Choice::Lean),
            "a choice of driver, not a state of work",
        ),
        (
            Mark::Choice(Choice::Classic),
            "a choice of driver, not a state of work",
        ),
        (Mark::Epic, "a kind of issue, not a state of work"),
        (
            Mark::Act(Act::Finish),
            "a request a person applies; the finish reads it, not tidy",
        ),
        (
            Mark::State(State::Proposal),
            "a mark the factory puts on a proposal it files",
        ),
    ];

    /// The names of a table of labels: the first column of every line that is
    /// not blank.
    fn names_of(table: &str) -> Vec<&str> {
        table
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.split('\t').next().unwrap_or(""))
            .collect()
    }

    /// What is wrong with the split of `table` into `states` and `kept`: a name
    /// of the table in neither, a name in both, or a name in either that the
    /// table does not have. Empty when the split holds.
    fn split_faults(table: &str, states: &[&str], kept: &[&str]) -> Vec<String> {
        let names = names_of(table);
        let mut faults = Vec::new();
        for name in &names {
            match (states.contains(name), kept.contains(name)) {
                (false, false) => faults.push(format!("{name}: neither a state nor kept")),
                (true, true) => faults.push(format!("{name}: both a state and kept")),
                _ => {}
            }
        }
        for name in states.iter().chain(kept) {
            if !names.contains(name) {
                faults.push(format!("{name}: not in the table"));
            }
        }
        faults
    }

    /// The labels of marks, a mark with no row of the table as `""`, so the
    /// split names it as not in the table.
    fn names(marks: &[Mark]) -> Vec<String> {
        marks.iter().map(|mark| label(mark).unwrap()).collect()
    }

    fn states() -> Vec<String> {
        names(&STATES)
    }

    fn kept() -> Vec<String> {
        KEPT.iter().map(|(mark, _)| label(mark).unwrap()).collect()
    }

    fn split(table: &str, states: &[String], kept: &[String]) -> Vec<String> {
        let states: Vec<&str> = states.iter().map(String::as_str).collect();
        let kept: Vec<&str> = kept.iter().map(String::as_str).collect();
        split_faults(table, &states, &kept)
    }

    #[test]
    fn every_label_of_the_table_is_a_state_or_kept_and_never_both() {
        assert_eq!(split(THE_TABLE, &states(), &kept()), Vec::<String>::new());
        assert!(!STATES.contains(&NEEDS_PERSON));
        assert!(KEPT.iter().all(|(_, why)| !why.is_empty()));
        // Every state has its label, so none is left out of the read.
        assert_eq!(labels().words(), states());
    }

    #[test]
    fn a_new_label_in_the_table_with_no_side_is_refused() {
        // A label the table does not have yet, so no mark names it: the
        // point is a new row of tehas's own, spelt as a person would add it.
        let table = format!("{THE_TABLE}tehas:waiting\tffffff\tTehas: a new state\n");
        assert_eq!(
            split(&table, &states(), &kept()),
            ["tehas:waiting: neither a state nor kept"]
        );
    }

    #[test]
    fn a_state_the_table_lost_or_a_name_on_both_sides_is_refused() {
        let refine = label(&REFINE).unwrap();
        let table: String = THE_TABLE
            .lines()
            .filter(|line| !line.starts_with(&format!("{refine}\t")))
            .map(|line| format!("{line}\n"))
            .collect();
        assert_eq!(
            split(&table, &states(), &kept()),
            [format!("{refine}: not in the table")]
        );
        let ready = label(&READY).unwrap();
        let mut both = kept();
        both.push(ready.clone());
        assert_eq!(
            split(THE_TABLE, &states(), &both),
            [format!("{ready}: both a state and kept")]
        );
    }

    #[test]
    fn the_search_is_the_states_and_never_the_label_of_a_merge() {
        // The filter of the read, held to the nine state marks a person
        // sees: what tidy searched for before its states were marks, and
        // never the label of a merge, which would take it off the closed
        // issues of a merge.
        assert_eq!(shipped::SHIPPED, shipped());
        assert!(!STATES.contains(&shipped::MARK));
        let filter = search(&STATES);
        assert_eq!(filter.open, Some(false));
        assert_eq!(filter.carrying_any, STATES.to_vec());
        assert!(filter.carrying.is_empty());
    }

    #[test]
    fn a_closed_issue_loses_its_state_label_and_keeps_everything_else() {
        let rows = rows(
            &[(194, false, &[AWAITING, NEEDS_PERSON, shipped::MARK])],
            100,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].number, 194);
        assert_eq!(rows[0].marks, [AWAITING]);
        assert_eq!(rows[0].off, [label(&AWAITING).unwrap()]);
        // It carries the label already, so it is not read for it again.
        assert!(!rows[0].ask);
    }

    #[test]
    fn every_state_label_comes_off_in_one_line_and_a_persons_labels_stay() {
        let on: Vec<Mark> = STATES
            .iter()
            .filter(|m| **m != AWAITING)
            .chain([&Mark::Epic, &Mark::Project(MarkName::new("bug").unwrap())])
            .cloned()
            .collect();
        let rows = rows(&[(5, false, &on)], 100);
        assert_eq!(rows.len(), 1);
        // The eight state marks but the one left out, in the order of
        // `STATES`, and none of the person's own marks.
        let expected: Vec<String> = STATES
            .iter()
            .filter(|m| **m != AWAITING)
            .map(|m| label(m).unwrap())
            .collect();
        assert_eq!(rows[0].off, expected);
    }

    #[test]
    fn an_issue_that_is_not_closed_is_never_on_the_plan() {
        let items = [(8, true, &[AWAITING][..]), (10, true, &[QUESTION][..])];
        assert_eq!(rows(&items, 100), Vec::new());
    }

    #[test]
    fn a_closed_issue_with_no_state_label_is_not_on_the_plan() {
        let items = [
            (10, false, &[shipped::MARK, NEEDS_PERSON][..]),
            (20, false, &[][..]),
        ];
        assert_eq!(rows(&items, 100), Vec::new());
    }

    #[test]
    fn every_closed_issue_with_a_state_label_is_on_the_plan() {
        let items = [(1, false, &[RUNNING][..]), (23, false, &[RUNNING][..])];
        assert_eq!(numbers(&rows(&items, 100)), [1, 23]);
    }

    #[test]
    fn a_name_that_is_no_state_mark_is_neither_taken_off_nor_written() {
        // The marks come from the site: one that is no state mark reaches
        // neither the port nor the log, where a name of its own could put a
        // second line. A typed mark cannot forge a line, and the poll still
        // moves only the marks of `STATES`.
        let running = label(&RUNNING).unwrap();
        let forged = Mark::Project(MarkName::new("fake WARN tidy 999").unwrap());
        let rows = rows(&[(55, false, &[RUNNING, forged.clone()][..])], 100);
        assert_eq!(rows[0].off, [running]);
        assert_eq!(rows[0].marks, [RUNNING]);
        let st = closed(&[(55, &[RUNNING, forged])], &[]);
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 0);
        // The state mark comes off and the label of a merge goes on: the
        // mark that is none of `STATES` is asked of no call.
        assert_eq!(
            writes_of(&st, 55),
            [
                Write::Unmark {
                    ticket: key(55),
                    mark: RUNNING
                },
                Write::Mark {
                    ticket: key(55),
                    mark: shipped::MARK
                },
            ]
        );
        assert!(log.iter().all(|l| !l.contains("fake")), "{log:?}");
    }

    /// A plugin phase's label: the tidy never takes one off, never searches
    /// for one, and an issue that carries only one is no work.
    #[test]
    fn a_plugin_phase_label_is_never_taken_off_or_searched_for() {
        use tehas_core::label_pins::PLUGIN_PHASE;
        let phase = Mark::Project(MarkName::new(format!("{PLUGIN_PHASE}x")).unwrap());
        let state = STATES[0].clone();
        let state_word = label(&STATES[0]).unwrap();
        let shipped = shipped();
        assert!(states().iter().all(|s| !s.starts_with(PLUGIN_PHASE)));
        assert!(search(&STATES).carrying_any.iter().all(|m| *m != phase));
        let rows = rows(
            &[
                (60, false, &[state.clone(), phase.clone()][..]),
                (61, false, &[phase.clone()][..]),
            ],
            100,
        );
        assert_eq!(numbers(&rows), [60]);
        assert_eq!(rows[0].off, [state_word.as_str()]);
        let st = closed(
            &[(60, &[state.clone(), phase.clone()][..])],
            &[(61, std::slice::from_ref(&phase))],
        );
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 0);
        assert_eq!(
            writes_of(&st, 60),
            [
                Write::Unmark {
                    ticket: key(60),
                    mark: state.clone()
                },
                Write::Mark {
                    ticket: key(60),
                    mark: shipped::MARK
                },
            ]
        );
        assert_eq!(writes_of(&st, 61), Vec::new());
        assert!(
            log.contains(&format!("tidy #60: added {shipped}")),
            "{log:?}"
        );
        assert!(log.iter().all(|l| !l.contains(PLUGIN_PHASE)), "{log:?}");
    }

    #[test]
    fn an_issue_named_twice_is_planned_once() {
        let items = [(7, false, &[RUNNING][..]), (7, false, &[RUNNING][..])];
        let rows = rows(&items, 100);
        assert_eq!(numbers(&rows), [7]);
        assert!(rows[0].ask);
    }

    #[test]
    fn the_candidates_past_the_page_are_left_to_a_later_poll() {
        let items = [
            (1, false, &[RUNNING][..]),
            (2, false, &[RUNNING][..]),
            (3, false, &[RUNNING][..]),
        ];
        let rows = rows(&items, 2);
        assert_eq!(numbers(&rows), [1, 2, 3]);
        assert_eq!(
            rows.iter().map(|r| r.ask).collect::<Vec<_>>(),
            [true, true, false]
        );
    }

    #[test]
    fn an_issue_that_carries_the_label_takes_no_room_of_the_read() {
        let items = [
            (1, false, &[RUNNING, shipped::MARK][..]),
            (2, false, &[RUNNING][..]),
            (3, false, &[RUNNING][..]),
        ];
        let rows = rows(&items, 2);
        assert_eq!(
            rows.iter().map(|r| r.ask).collect::<Vec<_>>(),
            [false, true, true]
        );
        assert_eq!(rows[0].off, [label(&RUNNING).unwrap()]);
    }

    fn given(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn arguments_are_a_dry_run_or_help_and_nothing_else() {
        assert_eq!(arguments(&given(&[])), Ok(Some(false)));
        assert_eq!(arguments(&given(&["--dry-run"])), Ok(Some(true)));
        assert_eq!(arguments(&given(&["--help"])), Ok(None));
        assert_eq!(arguments(&given(&["-h"])), Ok(None));
        assert_eq!(arguments(&given(&["--dryrun"])), Err("--dryrun"));
        assert_eq!(arguments(&given(&["--dry-run", "--help"])), Err("--help"));
        assert_eq!(arguments(&given(&["--help", "x"])), Err("x"));
        assert_eq!(run(&given(&["--dryrun"]), &no_tickets, &label), 64);
    }

    #[test]
    fn a_verb_that_is_not_run_is_usage() {
        assert_eq!(main(&given(&[]), &no_tickets, &label), 2);
        // The verbs of the bash that made these calls itself are gone.
        for verb in ["states", "plan", "issues"] {
            assert_eq!(main(&given(&[verb]), &no_tickets, &label), 2);
        }
    }

    /// Settings from a list of names, and what they make.
    fn read(names: &[(&str, &str)]) -> Result<Settings, String> {
        let names: HashMap<String, String> = names
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        settings(|name| names.get(name).cloned())
    }

    fn fails(names: &[(&str, &str)]) -> String {
        read(names).err().expect("settings that must be refused")
    }

    const GOOD: [(&str, &str); 1] = [("TEHAS_REPO", "acme/widget")];

    #[test]
    fn the_settings_default_as_the_shell_defaulted_them() {
        let s = read(&[GOOD[0], ("HOME", "/h")]).unwrap();
        assert_eq!(s.home, "/h/tehas");
        let s = read(&[GOOD[0], ("TEHAS_HOME", "/t")]).unwrap();
        assert_eq!(s.home, "/t");
    }

    #[test]
    fn the_settings_ask_for_nothing_but_the_repository() {
        assert!(read(&GOOD).is_ok());
        assert!(read(&[GOOD[0], ("TEHAS_CONTROL_ISSUE", "soon")]).is_ok());
    }

    #[test]
    fn a_missing_or_malformed_setting_says_which_and_where() {
        let dir = ("TEHAS_INSTANCE_DIR", "/i");
        assert_eq!(fails(&[dir]), "TEHAS_REPO is not set (see /i/instance.env)");
        assert_eq!(
            fails(&[("TEHAS_REPO", "   ")]),
            "TEHAS_REPO is not set (see ?/instance.env)"
        );
        assert_eq!(
            fails(&[dir, ("TEHAS_REPO", "widget")]),
            "TEHAS_REPO is not valid: expected owner/name (see /i/instance.env)"
        );
    }

    /// A maker of tickets handles for a case that never reaches one.
    fn no_tickets() -> Result<Box<dyn Tickets>, String> {
        unreachable!("the case stops before any read")
    }

    /// The writes a poll made about one ticket, in the order of the calls:
    /// the fake records what every write call asked for, refused ones
    /// included.
    fn writes_of(st: &Faulty<FakeSite>, n: u64) -> Vec<Write> {
        let of_ticket = |w: &Write| match w {
            Write::Mark { ticket, .. } | Write::Unmark { ticket, .. } => ticket == &key(n),
            _ => false,
        };
        st.asked()
            .iter()
            .filter_map(|c| c.write.clone())
            .filter(|w| of_ticket(w))
            .collect()
    }

    /// One poll against the site, a dry one when asked, with the issues of
    /// `locked` held by their cycles: its status and its log lines.
    fn poll(site: &impl Site, dry: bool, locked: &[u64]) -> (u8, Vec<String>) {
        let settings = read(&GOOD).unwrap();
        let mut tickets = site.tickets(&Actor::Operator, Caller::new("tidy")).unwrap();
        let mut writes = site
            .ticket_writes(&Actor::Operator, Caller::new("tidy"))
            .unwrap();
        let lines = RefCell::new(Vec::new());
        let rc = tidy(
            &settings,
            &labels(),
            dry,
            &mut Asks {
                tickets: &mut *tickets,
                writes: &mut *writes,
                tally: Tally::default(),
            },
            &|n| locked.contains(&n),
            &mut |line| lines.borrow_mut().push(line.to_string()),
        );
        (rc, lines.into_inner())
    }

    /// The calls of a tidy over `site`, as the poll that ran it reads them.
    fn tallied(site: &impl Site) -> (u32, String) {
        let dir = tehas_core::testdir::TestDir::new("tidy-tally");
        let file = dir.join("tally");
        let by = Actor::Operator;
        let mut tickets = site.tickets(&by, Caller::new("tidy")).unwrap();
        let mut writes = site.ticket_writes(&by, Caller::new("tidy")).unwrap();
        tidy(
            &read(&GOOD).unwrap(),
            &labels(),
            false,
            &mut Asks {
                tickets: &mut *tickets,
                writes: &mut *writes,
                tally: Tally::at(&file).unwrap(),
            },
            &|_| false,
            &mut |_| (),
        );
        let (calls, wrote) =
            tehas_core::poll_cost::read_tally(&std::fs::read_to_string(&file).unwrap());
        (calls, wrote.to_string())
    }

    /// The tally holds every call, and as writes the ones the site took.
    #[test]
    fn the_tally_holds_the_calls_and_the_writes_the_site_took() {
        let st = closed(&[(12, &[RUNNING])], &[(13, &[QUESTION])]);
        assert_eq!(tallied(&st), (5, "3,0,0,0".to_string()));
        let st =
            closed(&[], &[(13, &[QUESTION])]).on(Op::Tickets(TicketsOp::Unmark), Fault::Forbidden);
        assert_eq!(tallied(&st), (3, "0,0,0,0".to_string()));
    }

    /// The log of a poll whose rows may come back in any order from the
    /// read: sorted, so a case pins the lines and not the site's instant.
    fn logged(log: Vec<String>) -> Vec<String> {
        let mut log = log;
        log.sort();
        log
    }

    /// The lines a poll must say, sorted as `logged` sorts.
    fn want(lines: impl IntoIterator<Item = String>) -> Vec<String> {
        let mut lines: Vec<String> = lines.into_iter().collect();
        lines.sort();
        lines
    }

    /// The ops a poll asked of the site, in the order of the calls.
    fn ops(st: &Faulty<FakeSite>) -> Vec<Op> {
        st.asked().iter().map(|c| c.op).collect()
    }

    #[test]
    fn the_read_the_closers_question_and_the_writes_are_the_calls_a_poll_makes() {
        let st = closed(&[(12, &[RUNNING])], &[]);
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 0);
        assert_eq!(
            ops(&st),
            [
                Op::Tickets(TicketsOp::Recent),
                Op::Tickets(TicketsOp::SeveralWithClosers),
                Op::Tickets(TicketsOp::Unmark),
                Op::Tickets(TicketsOp::Mark),
            ]
        );
        assert_eq!(
            writes_of(&st, 12),
            [
                Write::Unmark {
                    ticket: key(12),
                    mark: RUNNING
                },
                Write::Mark {
                    ticket: key(12),
                    mark: shipped::MARK
                },
            ]
        );
        assert_eq!(
            log,
            [
                format!("tidy #12: removed {}", label(&RUNNING).unwrap()),
                format!("tidy #12: added {}", shipped()),
            ]
        );
    }

    #[test]
    fn a_merged_closer_earns_the_label_with_one_write_per_label() {
        let (ready, running, plan) = (
            label(&READY).unwrap(),
            label(&RUNNING).unwrap(),
            label(&PLAN).unwrap(),
        );
        let shipped = shipped();
        let st = closed(&[(30, &[READY, RUNNING])], &[(31, &[PLAN])]);
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 0);
        // One call per label change: the port has no batch form, and the
        // marks of a row come off in the order of `STATES`.
        assert_eq!(
            writes_of(&st, 30),
            [
                Write::Unmark {
                    ticket: key(30),
                    mark: RUNNING
                },
                Write::Unmark {
                    ticket: key(30),
                    mark: READY
                },
                Write::Mark {
                    ticket: key(30),
                    mark: shipped::MARK
                },
            ]
        );
        assert_eq!(
            writes_of(&st, 31),
            [Write::Unmark {
                ticket: key(31),
                mark: PLAN
            }]
        );
        assert_eq!(
            logged(log),
            want([
                format!("WARN: tidy #31: no merged pull request was read as the closer, {shipped} was not added"),
                format!("tidy #30: added {shipped}"),
                format!("tidy #30: removed {running} {ready}"),
                format!("tidy #31: removed {plan}"),
            ])
        );
    }

    /// The shape of #947: GitHub records the close with a commit as the
    /// closer while it lists the merged pull request as closing the issue.
    /// The label is earned, as `tehasbot status` earns it from its own read.
    #[test]
    fn a_commit_closer_with_a_merged_change_listed_earns_the_label_as_status_does() {
        let w = World::new();
        let merged = ChangeState::Merged {
            at: w.now(),
            by: None,
            commit: None,
        };
        let commit = Closer::Commit(CommitId::new("abc1234").unwrap());
        let state = STATES[1].clone();
        let w = w
            .ticket(50, |t| {
                t.mark(state.clone()).closed_by(CloseReason::Done, commit)
            })
            .change(change_of(50), "work/50", |c| c.closes(50).state(merged));
        let site = Faulty::new(FakeSite::new(&w));
        let state_word = label(&STATES[1]).unwrap();
        let shipped = shipped();
        let (rc, log) = poll(&site, false, &[]);
        assert_eq!(rc, 0);
        assert_eq!(
            writes_of(&site, 50),
            [
                Write::Unmark {
                    ticket: key(50),
                    mark: state
                },
                Write::Mark {
                    ticket: key(50),
                    mark: shipped::MARK
                },
            ]
        );
        assert_eq!(
            log,
            [
                format!("tidy #50: removed {state_word}"),
                format!("tidy #50: added {shipped}"),
            ]
        );
        let mut status = site
            .tickets(&Actor::Operator, Caller::new("status"))
            .unwrap();
        let listed = shipped::since(&mut *status, At::new(0), &[]).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].digest.key, w.key(50));
    }

    #[test]
    fn an_unmerged_change_closer_earns_nothing_whatever_is_listed() {
        let w = World::new();
        let merged = ChangeState::Merged {
            at: w.now(),
            by: None,
            commit: None,
        };
        let no = ChangeNo::new(change_of(51)).unwrap();
        let state = STATES[1].clone();
        let w = w
            .ticket(51, |t| {
                t.mark(state.clone())
                    .closed_by(CloseReason::Done, Closer::Change { no, merged: false })
            })
            .change(change_of(51) + 1, "work/51", |c| c.closes(51).state(merged));
        let site = Faulty::new(FakeSite::new(&w));
        let state_word = label(&STATES[1]).unwrap();
        let shipped = shipped();
        let (rc, log) = poll(&site, false, &[]);
        assert_eq!(rc, 0);
        assert_eq!(
            writes_of(&site, 51),
            [Write::Unmark {
                ticket: key(51),
                mark: state
            }]
        );
        assert_eq!(
            log,
            [
                format!("WARN: tidy #51: no merged pull request was read as the closer, {shipped} was not added"),
                format!("tidy #51: removed {state_word}"),
            ]
        );
    }

    #[test]
    fn a_read_that_found_nothing_is_an_answer_and_says_so_per_issue() {
        let (question, shipped) = (label(&QUESTION).unwrap(), shipped());
        let st = closed(&[], &[(47, &[QUESTION])]);
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 0);
        assert_eq!(
            log,
            [
                format!("WARN: tidy #47: no merged pull request was read as the closer, {shipped} was not added"),
                format!("tidy #47: removed {question}"),
            ]
        );
    }

    #[test]
    fn a_read_that_failed_is_one_line_and_the_labels_still_come_off() {
        let failing = |fault| {
            closed(&[(40, &[QUESTION])], &[(41, &[PLAN])])
                .on(Op::Tickets(TicketsOp::SeveralWithClosers), fault)
        };
        for (site, why) in [
            (
                failing(Fault::Unreachable),
                ": the site could not be reached",
            ),
            (
                failing(Fault::Server { applied: false }),
                ": the site failed; it may have been sent",
            ),
            (
                failing(Fault::Inconsistent),
                ": the answer does not agree with itself",
            ),
            (failing(Fault::Malformed), ": the answer does not read"),
            // One issue the actor may not see fails the read whole: the
            // other's merge is not taken on a read that did not answer. The
            // answer of a ticket the site does not hold is the port's own
            // law now: the read and the question are one site.
            (failing(Fault::Forbidden), ": this actor may not do this"),
        ] {
            let (question, plan, shipped) =
                (label(&QUESTION).unwrap(), label(&PLAN).unwrap(), shipped());
            let (rc, log) = poll(&site, false, &[]);
            assert_eq!(rc, 0);
            assert_eq!(
                writes_of(&site, 40),
                [Write::Unmark {
                    ticket: key(40),
                    mark: QUESTION
                }]
            );
            assert_eq!(
                writes_of(&site, 41),
                [Write::Unmark {
                    ticket: key(41),
                    mark: PLAN
                }]
            );
            assert_eq!(
                logged(log),
                want([
                    format!("WARN: tidy: the read of what closed these issues failed{why}, {shipped} was not added for 2 issues"),
                    format!("tidy #40: removed {question}"),
                    format!("tidy #41: removed {plan}"),
                ])
            );
        }
    }

    #[test]
    fn a_read_that_failed_goes_on_the_record_of_failed_calls() {
        let home = std::env::temp_dir().join(format!("tidy-fails-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(Home::new(&home).state_dir()).unwrap();
        let mut settings = read(&GOOD).unwrap();
        settings.home = home.to_string_lossy().into_owned();
        let lines = RefCell::new(Vec::new());
        for fault_site in [
            closed(&[(40, std::slice::from_ref(&STATES[2]))], &[]).on(
                Op::Tickets(TicketsOp::SeveralWithClosers),
                Fault::Unreachable,
            ),
            // The search is a served read too: its failure is of the same
            // kind on the record.
            closed(&[(40, std::slice::from_ref(&STATES[2]))], &[])
                .on(Op::Tickets(TicketsOp::Recent), Fault::Unreachable),
        ] {
            let mut tickets = fault_site
                .tickets(&Actor::Operator, Caller::new("tidy"))
                .unwrap();
            let mut writes = fault_site
                .ticket_writes(&Actor::Operator, Caller::new("tidy"))
                .unwrap();
            tidy(
                &settings,
                &labels(),
                false,
                &mut Asks {
                    tickets: &mut *tickets,
                    writes: &mut *writes,
                    tally: Tally::default(),
                },
                &|_| false,
                &mut |line| lines.borrow_mut().push(line.to_string()),
            );
        }
        let noted = adapter_fails::recent(&home, time::now());
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(noted.count, 2, "{lines:?}");
    }

    #[test]
    fn a_search_that_failed_is_one_line_and_stops_the_poll() {
        // The poll asks the site once and settles by its answer: the retry
        // of a bad minute is the site's adapter's, not this file's.
        let st = closed(&[(40, &[QUESTION])], &[])
            .on(Op::Tickets(TicketsOp::Recent), Fault::Unreachable);
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 1);
        assert_eq!(
            log,
            ["WARN: tidy: the search for closed issues with state labels failed: the site could not be reached"]
        );
        assert_eq!(st.calls(Op::Tickets(TicketsOp::Recent)), 1, "asked once");
        assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 0);
        assert!(writes_of(&st, 40).is_empty());
    }

    #[test]
    fn a_search_too_long_for_the_site_is_asked_in_halves() {
        // Both halves hold an issue, and one issue is in both.
        let st = closed(
            &[],
            &[(40, &[RUNNING]), (41, &[REFINE]), (42, &[RUNNING, REFINE])],
        )
        .on(
            Op::Tickets(TicketsOp::Recent),
            Fault::Refused(Refusal::Unsupported),
        );
        let (rc, log) = poll(&st.times(1), true, &[]);
        assert_eq!(rc, 0);
        for n in [40, 41, 42] {
            let of = format!("tidy #{n}: would remove ");
            assert_eq!(
                log.iter().filter(|l| l.starts_with(&of)).count(),
                1,
                "{log:?}"
            );
        }
        // A site that takes no mark at all is a failed search, said once.
        let st = closed(&[], &[(40, &[RUNNING])]).on(
            Op::Tickets(TicketsOp::Recent),
            Fault::Refused(Refusal::Unsupported),
        );
        let (rc, log) = poll(&st, true, &[]);
        assert_eq!((rc, log.len()), (1, 1), "{log:?}");
    }

    #[test]
    fn nothing_to_ask_about_makes_no_read() {
        let st = closed(&[], &[(44, &[PLAN, shipped::MARK])]);
        let (rc, _) = poll(&st, false, &[]);
        assert_eq!(rc, 0);
        assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 0);
        assert_eq!(
            writes_of(&st, 44),
            [Write::Unmark {
                ticket: key(44),
                mark: PLAN
            }]
        );
    }

    #[test]
    fn a_locked_issue_waits_and_is_not_asked_about() {
        // The issue that waits is named by no write and says nothing in the
        // log: its labels stay as they stand, read back after the poll.
        let st = closed(&[(12, &[RUNNING])], &[(11, &[RUNNING])]);
        let (rc, log) = poll(&st, false, &[11]);
        assert_eq!(rc, 0);
        assert!(writes_of(&st, 11).is_empty());
        assert_eq!(
            writes_of(&st, 12),
            [
                Write::Unmark {
                    ticket: key(12),
                    mark: RUNNING
                },
                Write::Mark {
                    ticket: key(12),
                    mark: shipped::MARK
                },
            ]
        );
        assert!(!log.iter().any(|l| l.contains("#11")), "{log:?}");
        let mut read = st.tickets(&Actor::Operator, Caller::new("tidy")).unwrap();
        let kept = read.several(&[key(11)]).pop().unwrap().1.unwrap();
        assert!(kept.marks.contains(&RUNNING), "{kept:?}");
    }

    #[test]
    fn the_former_control_issue_is_written_about_like_any_other() {
        // The instance's TEHAS_CONTROL_ISSUE names 1, which tidy no longer
        // needs: the poll writes about it as it does about 23.
        let st = closed(&[(1, &[RUNNING]), (23, &[RUNNING])], &[]);
        let (rc, _) = poll(&st, false, &[]);
        assert_eq!(rc, 0);
        for n in [1, 23] {
            assert_eq!(
                writes_of(&st, n),
                [
                    Write::Unmark {
                        ticket: key(n),
                        mark: RUNNING
                    },
                    Write::Mark {
                        ticket: key(n),
                        mark: shipped::MARK
                    },
                ],
                "#{n}"
            );
        }
    }

    #[test]
    fn a_dry_run_reads_as_a_poll_does_and_writes_nothing() {
        let (plan, ready, shipped) = (label(&PLAN).unwrap(), label(&READY).unwrap(), shipped());
        let st = closed(&[(194, &[PLAN])], &[(195, &[READY])]);
        let (rc, log) = poll(&st, true, &[]);
        assert_eq!(rc, 0);
        assert_eq!(st.calls(Op::Tickets(TicketsOp::Unmark)), 0);
        assert_eq!(st.calls(Op::Tickets(TicketsOp::Mark)), 0);
        assert_eq!(st.calls(Op::Tickets(TicketsOp::SeveralWithClosers)), 1);
        assert_eq!(
            logged(log),
            want([
                format!("WARN: tidy #195: no merged pull request was read as the closer, {shipped} was not added"),
                format!("tidy #194: would add {shipped}"),
                format!("tidy #194: would remove {plan}"),
                format!("tidy #195: would remove {ready}"),
            ])
        );
    }

    #[test]
    fn a_write_that_fails_is_logged_and_the_next_issue_is_still_tidied() {
        let (question, ready) = (label(&QUESTION).unwrap(), label(&READY).unwrap());
        let st = closed(&[], &[(20, &[QUESTION]), (21, &[READY])])
            .on(Op::Tickets(TicketsOp::Unmark), Fault::Forbidden)
            .only(Item::Ticket(key(20)));
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 1);
        assert!(log.contains(&format!("WARN: tidy #20: could not remove {question}")));
        assert!(log.contains(&format!("tidy #21: removed {ready}")));
        // The refused call is the only one made about 20: a row that broke
        // is left as it stands, and the label of a merge is not given after it.
        assert_eq!(
            writes_of(&st, 20),
            [Write::Unmark {
                ticket: key(20),
                mark: QUESTION
            }]
        );
        assert_eq!(
            writes_of(&st, 21),
            [Write::Unmark {
                ticket: key(21),
                mark: READY
            }]
        );
    }

    #[test]
    fn a_mark_that_fails_is_logged_and_the_removals_stay_off() {
        let running = label(&RUNNING).unwrap();
        let shipped_word = shipped();
        let (w, st) = closed_with(&[(30, &[RUNNING])], &[]);
        let st = st.on(Op::Tickets(TicketsOp::Mark), Fault::Forbidden);
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 1);
        assert_eq!(
            logged(log),
            want([
                format!("WARN: tidy #30: could not add {shipped_word}"),
                format!("tidy #30: removed {running}"),
            ])
        );
        // The removals went through and the refused mark did not.
        let applied: Vec<Write> = w
            .wrote()
            .into_iter()
            .map(|rec| rec.what)
            .filter(|what| matches!(what, Write::Unmark { .. } | Write::Mark { .. }))
            .collect();
        assert_eq!(
            applied,
            [Write::Unmark {
                ticket: key(30),
                mark: RUNNING
            }]
        );
    }

    #[test]
    fn an_empty_read_is_one_call_and_no_line() {
        let st = closed(&[], &[]);
        let (rc, log) = poll(&st, false, &[]);
        assert_eq!(rc, 0);
        assert!(log.is_empty());
        assert_eq!(ops(&st), [Op::Tickets(TicketsOp::Recent)]);
    }

    // The laws of the built-in command's answer are the port's now: an
    // answer that is no list of issues, one past its ceiling, and a name
    // that is no string are refused as outcomes by the site and its adapter
    // (tehas-ports' own laws), and cannot be made on the fake. They left with
    // the answer they watched, in the words of tehas-app/tehas-factory#5220.
}
