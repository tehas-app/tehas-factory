//! apply: what a decision's actions do, in their order, as the bash dispatcher
//! does them. Every write to GitHub goes through the action journal of the
//! state store (section 5 of its spec): intended, attempted, then settled
//! with its typed result. A write the journal could not record is not made:
//! the next poll finds the same state and decides it again.
//!
//! This part applies the writes that stand alone: the label changes with
//! the comment, log line and answer that follow one that worked, the
//! unticks, the refreshing mark taken off a pull request, the told and said
//! records, the files of the hold, the gate and the branch check, and the
//! containers left behind. And the starts (start.rs), which end the poll.
//! And the stops (stop.rs): a quiet cycle, one whose work is done, and the
//! sweep. And the planning turns: their end (plan.rs) and their start
//! (turn.rs), with the spends of a park's retry.

mod gate;
mod owed;
mod park_ask;
mod plan;
mod probe;
mod refine_end;
mod refine_waits;
mod settle;
pub mod start;
mod stop;
mod turn;

use crate::read::run::{run, Calls};
use park_ask::ParkAsk;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;
use std::time::Duration;
use tehas_core::call;
use tehas_core::cycle_notes::Note;
use tehas_core::home::{Home, State};
use tehas_core::journal::{settle as rules, Found, Journal, Journaled, Wrote};
use tehas_core::log_line;
use tehas_core::poll_cost::Writes;
use tehas_core::verb::{End, Verb};
use tehas_ports::{
    At, Body, Bound, ChangeNo, Happened, HappenedKind, NoBlobs, Outcome, Receipt, Refusal,
    TicketKey, Window, Write, ALL_MAX,
};

/// The calls of one poll's writes.
pub struct Writer {
    pub repo: String,
    pub home: PathBuf,
    pub docker: String,
    /// The store's calls, journal and records. The Writer has no gh side:
    /// its calls run no program of GitHub, whose reads and writes the ports
    /// alone answer.
    pub calls: Calls,
    /// The poll's row, from poll-begin: what each action names. 0 until the
    /// first write begins it.
    pub poll_at: i64,
    /// The store was asked for the poll's row and gave no time for it: the
    /// poll says so once, in the line its whole owes, where apply() ends.
    pub row_not_begun: bool,
    /// The read the actions rest on.
    pub before: i64,
    /// How long `tehas_store_try` waits before it asks a busy store again.
    /// Production: 1 s, as the bash command sleeps.
    pub store_retry: Duration,
    pub host: start::Host,
    /// Set by an action that ends the poll.
    pub ended: Option<i32>,
    /// Set by a turn: the status command runs after it, as after a start.
    pub status_due: bool,
    /// The poll changed the queue, so its end refreshes the status and takes
    /// a sample: the poll wrote to GitHub, started or stopped something, or
    /// ended on an action that could not be read. Marked where the change is
    /// made - send(), the two stops here - or where the poll ends inside a
    /// step. An idle poll marks nothing, so it runs neither.
    pub changed: bool,
    /// The comments this poll did not post for want of handles, said once
    /// at the end of `apply`.
    pub unposted: u32,
    /// The calls the ports' handles made, for the poll's cost: the handles
    /// count their own (`counted`).
    pub port_calls: Arc<AtomicU64>,
    /// The writes of this poll the site took, for the poll's cost.
    pub wrote: Writes,
    /// The issues marked running this poll, for the poll's cost.
    pub starts: u32,
    /// The checkout was refreshed this poll by the index's gate, so the
    /// starts do not refresh it again.
    pub fetched: bool,
    /// What this poll's settle read of the writes left open, by the write
    /// (`looked_key`): one found done is not sent again, and one no read
    /// could settle is not sent at all (#1754).
    pub looked: HashMap<String, Looked>,
    /// The writes whose end this poll knows and whose row it could not close,
    /// by the same key: a cycle's owed note waits until the row is closed.
    pub unclosed: std::collections::HashSet<String>,
    /// The last write that failed was turned down by the site for what it is,
    /// not for a site that is down or an account that is signed out.
    pub turned_down: bool,
    /// The site's settle time in seconds: a write whose answer was lost was
    /// not made only by a read that began later than that after its call.
    pub settle_seconds: u64,
    /// The journal's open rows could not be read, so this poll makes no
    /// write: any of them may be one whose answer was lost.
    pub open_unread: bool,
    /// What `state/journal-waits` held as this poll began, and what it holds
    /// of this poll: each row that waits, and what was said of it, a line each.
    pub waited: String,
    pub waits: String,
    /// A write was held since a caller last cleared this.
    pub was_held: bool,
    /// Writes a line of the poll's log at once. A start's lines go through it
    /// before its unit runs, so they come before the lines of the cycle itself,
    /// which writes to the same log. None keeps them with the rest.
    pub say_now: Option<fn(&str)>,
    /// The planning sessions this poll ended that leave their issue as it
    /// was: the demand counts what they held out (`decide::demand_after`). A
    /// session of `tehas:refine` leaves nothing that starts and is not one.
    pub plans_ended: Vec<u64>,
    /// A session ended this poll and asked for the poll after it.
    pub asked_again: bool,
    /// The events the writes raise (src/events.rs).
    pub events: tehas_ports::events::Dispatcher,
    /// The ports the poll writes through and settles a row of the ports
    /// with, from the program's wiring. None when the wiring could not make
    /// them: a row of the ports then stays open for the next poll.
    pub ports: Option<Handles>,
    /// A label word of an action as a mark, resolved through the map the
    /// host built at the poll's site open (`Wiring::mark_of`): a word the
    /// site names answers its mark, a word that is a project's own name
    /// carries that name, and a word no mark names answers None and is
    /// refused at the send, as it was before (#3325). Temporary
    /// (T4.7, Decided by the branch owner): the T4.6 pull request that
    /// types decide's actions onto `Mark` removes it.
    pub mark_of: MarkOf,
    /// What the site's own reading of a list of whole addresses answers
    /// for each (`Wiring::named_link`), judged as [`read_links`] judges
    /// it; `Unread` where the reading may have failed, and `NoItem` where
    /// no site is kept or the reading named no item.
    pub named_link: NamedLink,
    /// The account a claim assigns: `Wiring::assignee` resolved. None
    /// assigns nobody.
    pub assignee: Option<tehas_ports::AccountId>,
    /// Who credits each approval, as this poll judged it: a person's label
    /// start takes its proof from here. None claims no label start.
    pub credits: Option<tehas_core::credit::Credits>,
    /// The issues a label change of this poll was shown to take the ready
    /// label off: a refused plan's start record goes only after that
    /// (ruling-38).
    pub ready_off: Vec<u64>,
    /// The issues whose start goes by a person's lift of a gate hold: the start
    /// spends it.
    pub lifted: Vec<u64>,
    /// Lets go of the host link of the poll's own site (`Wiring::let_go`),
    /// before each run of the poll it starts: the run rides the
    /// dispatcher's socket on its own one link, and the poll holds none
    /// while it goes. The site's next call takes a new one.
    pub let_go: LetGo,
}

/// What lets go of the host link of the poll's kept site: the program's
/// wiring gives it, as it gives the handles, and a poll with no site lets
/// go of nothing.
pub type LetGo = Arc<dyn Fn() + Send + Sync>;

/// What the program's wiring gives a poll: its handles, and the word of a
/// label as a mark. The library names no adapter (R8).
#[derive(Clone)]
pub struct Wiring {
    pub handles: HandlesOf,
    /// The board the snapshot reads the blockers' states through, made as
    /// the handles are.
    pub board: BoardOf,
    /// The site's word on an account's standing, opened by a poll that has
    /// an account to ask about.
    pub identity: IdentityOf,
    /// The poll's word to mark map, made as [`HandlesOf`] opens the site:
    /// the host inverts the site's `mark-name` over the closed mark list
    /// once per open, and the poll resolves every ask's label word
    /// through it (#3325).
    pub mark_of: MarksOf,
    /// A mark as the label word it is spelled by, from the program's wiring:
    /// the queue's mapping names the marks of the open work with it.
    pub mark_name: MarkName,
    /// A marker as the site writes it, from the program's wiring: the
    /// comment's mapping names its markers with it.
    pub marker_text: MarkerText,
    /// The site's reading of a list of whole addresses, from the
    /// program's wiring: the reading's own answer for each address, and
    /// the plan's end names what its turn filed with it.
    pub named_link: NamedLink,
    /// `TEHAS_ASSIGNEE`'s account, resolved once by the program's wiring
    /// through the site's identity: None with no such setting, Err with
    /// why when it could not be resolved, and the claim then goes without
    /// an assignee.
    pub assignee: Option<Result<tehas_ports::AccountId, String>>,
    /// Lets go of the host link of the program's kept site, before the
    /// poll starts a run of its own ([`Writer::let_go`]).
    pub let_go: LetGo,
}

/// The wiring's word for a label as a mark, read through the map the host
/// built at the site open: the site's `mark-name` inverted over the closed
/// mark list (#3325). A word the site names answers its mark, a word
/// that is a project's own name carries that name through, and a word no
/// mark names answers None and is refused at the send, never sent as a raw
/// label.
pub type MarkOf = std::sync::Arc<dyn Fn(&str) -> Option<tehas_ports::Mark> + Send + Sync>;

/// The wiring's map of the poll, made as [`HandlesOf`] makes the handles:
/// the host builds the word to mark map at
/// the site open and hands it to the poll (#3325). The library names
/// no adapter (R8): the program's main.rs opens the site and inverts.
pub type MarksOf = fn(home: &Path, repo: &str, calls: Arc<AtomicU64>) -> MarkOf;

/// The wiring's word for a mark as the site spells its label. The queue's
/// mapping renders marks back to the words the snapshot names them by.
pub type MarkName = fn(&tehas_ports::Mark) -> String;

/// The wiring's word for a marker as the site writes it. The comment
/// mapping renders our markers back onto a comment's body with it.
pub type MarkerText = fn(&tehas_ports::Marker) -> String;

/// The whole-address reading lives in the ports beside the site it asks:
/// the dispatcher keeps the names, so every caller reads them here as before.
pub use tehas_ports::{read_links, LinkRead};

/// The wiring's reading of a list of whole addresses: one reading of the
/// site for the whole list, answering for each address in its place what
/// one item of it the site names whole. With no site kept nothing is
/// named, as an address no site names already names nothing. The site is
/// asked once for a list of links, not once per link, and a reading that
/// may have failed is asked again, never kept as no item.
pub type NamedLink = std::sync::Arc<dyn Fn(&[String]) -> Vec<LinkRead> + Send + Sync>;

pub use tehas_core::journal::Handles;

/// The wiring's handles of repository `repo` for the factory of `home`,
/// asked of the operator's site the program kept, whose host bounds each call.
/// The library names no adapter (R8): the program's main.rs makes them.
/// Each call the handles make is counted into `calls`, for the poll's cost.
pub type HandlesOf =
    fn(home: &Path, repo: &str, calls: Arc<AtomicU64>) -> tehas_ports::Got<Handles>;

/// The wiring's board of repository `repo`, made and counted as
/// [`HandlesOf`] makes the handles.
pub type BoardOf = fn(
    home: &Path,
    repo: &str,
    calls: Arc<AtomicU64>,
) -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>>;

/// The wiring's identity, made and counted as [`HandlesOf`] makes the
/// handles.
pub type IdentityOf =
    fn(calls: Arc<AtomicU64>) -> tehas_ports::Got<Box<dyn tehas_ports::Identity + Send>>;

/// What the settle's read found of an open write that this poll may decide
/// to make again.
#[derive(Debug, Clone, PartialEq)]
pub enum Looked {
    /// It is on the site: the comment's id its landing left, else nothing.
    Done(String),
    /// The read failed: the write stays open and is not sent.
    Unread(String),
    /// It is not there, may still land, and may go again at once: the row
    /// that is open stays so.
    Again,
}

/// One write of the ports as the journal keeps it: its issue and its write.
/// Two writes with the same key are the same write.
pub fn looked_key(issue: u64, write: &Value) -> String {
    format!("{issue} {write}")
}

/// The key of a write decided on issue `n`, as its row has it: the store
/// files a write under the number it names, which for a comment on a pull
/// request is not the issue's. None when its body cannot be summed.
fn write_key(n: u64, write: &Write) -> Option<String> {
    let kept = tehas_core::journal::kept(write).ok()?;
    let row = tehas_core::journal::issue_of(write).and_then(|n| u64::try_from(n).ok());
    Some(looked_key(row.unwrap_or(n), &json!(kept)))
}

/// What applying a decision did: the lines the poll logs, in order, and the
/// actions this part does not apply.
#[derive(Debug, Default)]
pub struct Applied {
    pub log: Vec<String>,
    pub left: Vec<Value>,
    /// What the status command printed after the starts.
    pub printed: Vec<String>,
    /// The poll's exit status when its starts ended it: no action after
    /// them is applied (A2: a retry's untick follows only a start that
    /// worked).
    pub exit: Option<i32>,
}

fn word(v: &Value) -> String {
    v.get("word")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// Issue `n` as the tickets port names it; None for 0.
fn ticket(n: u64) -> Option<TicketKey> {
    std::num::NonZeroU64::new(n).map(TicketKey::Number)
}

/// The longest key kept in <n>.said: the writer here and the reader in
/// read/build.rs both cut the file at this length.
pub const SAID_MAX: usize = 200;

/// The record of a notice that has no key of its own and is on its issue. A write that
/// was cut leaves nothing that reads so.
pub(crate) const TOLD: &str = "told";

/// The record of a notice whose comment is tried: since when, and its words.
#[derive(serde::Deserialize, serde::Serialize)]
struct Tried {
    tried: i64,
    say: String,
}

/// What a re-ask carries (#2782), read off its action.
struct Reask<'a> {
    kind: &'a str,
    old: &'a str,
    old_body: &'a str,
    /// The old comment's revision as decide read it.
    since: &'a str,
    body: Option<&'a str>,
    offers: &'a str,
    unlabel: Option<&'a str>,
}

/// state/refresh/<n>.said: what says that an issue's hold was told.
pub fn said_file(home: &Path, n: u64) -> PathBuf {
    Home::new(home).refresh_said(n)
}

fn text<'a>(a: &'a Value, k: &str) -> &'a str {
    a.get(k).and_then(Value::as_str).unwrap_or("")
}

fn strings(a: &Value, k: &str) -> Vec<String> {
    a.get(k)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

/// The comment `body` on `ticket`, with our markers beside it.
fn note(ticket: TicketKey, body: &str, markers: Vec<tehas_ports::Marker>) -> Write {
    Write::TicketNote {
        ticket,
        body: Body::Text(body.to_string()),
        markers,
    }
}

impl Writer {
    pub fn apply(&mut self, actions: &[Value]) -> Applied {
        let mut out = Applied::default();
        let mut i = 0;
        while i < actions.len() {
            let run = actions[i..]
                .iter()
                .take_while(|a| a.get("start").is_some())
                .count();
            if run > 0 {
                // A planned start is asked again at the edge, as the claim is:
                // the record beside the issue must still name the application
                // its start was kept on. One that names none, or another,
                // drops its record and starts nothing.
                let mut starts: Vec<Value> = Vec::with_capacity(run);
                for a in &actions[i..i + run] {
                    if a.get("verb").and_then(Value::as_str) == Some("planned") {
                        let n = a.get("start").and_then(Value::as_u64);
                        let event = a.pointer("/credit/event_id").and_then(Value::as_str);
                        if !n
                            .zip(event)
                            .is_some_and(|(n, e)| self.planned_start_stands(n, e))
                        {
                            if let Some(n) = n {
                                self.plan_start_drop(n);
                                out.log.push(log_line::skip(n, "the plan's start names no application that stands: nothing starts and its record comes off"));
                            }
                            continue;
                        }
                    }
                    starts.push(a.clone());
                }
                i += run;
                if starts.is_empty() {
                    continue;
                }
                if let Some(rc) = self.starts(&starts, &mut out.log, &mut out.printed) {
                    out.exit = Some(rc);
                    self.said_unposted(&mut out);
                    return out;
                }
                continue;
            }
            if !self.one(&actions[i], &mut out.log) {
                out.left.push(actions[i].clone());
            }
            i += 1;
            if self.status_due {
                self.status_due = false;
                self.status(&mut out.printed, &mut out.log);
            }
            // A step that ended the poll changed the queue: the units it
            // would have started, or the poll that could not read GitHub
            // again. A step that changed something and lives on says so
            // itself where it does it: write(), quiet()'s stop, stop_done().
            if self.ended.is_some() {
                self.changed = true;
            }
            if let Some(rc) = self.ended.take() {
                out.exit = Some(rc);
                self.said_unposted(&mut out);
                return out;
            }
        }
        // The store was asked for the poll's row and gave no time for it, so
        // no write of it was made: the poll says that once, and the lines the
        // refused writes left name the journal's verb, which is not what
        // happened. They go, and this one stands.
        if self.row_not_begun {
            let refused = "the journal could not record a write on #";
            out.log.retain(|l| !l.contains(refused));
            out.log
                .push("WARN: the state store began no poll row, so no write was made".to_string());
        }
        self.said_unposted(&mut out);
        out
    }

    /// With no handles no comment goes: said once for the poll.
    fn said_unposted(&mut self, out: &mut Applied) {
        if self.unposted > 0 {
            out.log.push(format!(
                "WARN: the poll has no handles of the code host: {} comments not posted",
                self.unposted
            ));
            self.unposted = 0;
        }
    }

    /// One action; false for one this part leaves.
    fn one(&mut self, a: &Value, log: &mut Vec<String>) -> bool {
        let n = a.get("issue").and_then(Value::as_u64);
        if let (Some(n), Some(_)) = (n, a.get("remove")) {
            self.label(n, a, log);
        } else if let (Some(n), Some(key)) = (n, a.get("refresh_said").and_then(Value::as_str)) {
            if !key.is_empty() && self.say(n, text(a, "say"), log) {
                self.record_said(n, key, log);
            }
        } else if let (Some(n), Some(key)) = (n, a.get("approval_said").and_then(Value::as_str)) {
            if !key.is_empty() {
                self.say_approval(n, key, text(a, "say"), log);
            }
        } else if let (Some(n), Some(_)) = (n, a.get("refine_said")) {
            self.say_refine(n, text(a, "say"), log);
        } else if let (Some(n), Some(_)) = (n, a.get("park_told")) {
            if self.say(n, text(a, "say"), log) {
                self.record_told(n, log);
            }
        } else if let (Some(n), Some(say)) = (n, a.get("say").and_then(Value::as_str)) {
            // Our markers the action carries beside its text (`Action::Say`).
            // Only no key at all is none: markers that cannot be read are not
            // dropped, since one may be a restraint (a declined reply's), so
            // the comment is not posted and the next poll decides it again.
            let markers = match a.get("markers") {
                None => Vec::new(),
                Some(m) => match serde_json::from_value(m.clone()) {
                    Ok(markers) => markers,
                    Err(_) => {
                        log.push(format!(
                            "WARN: the markers of a comment on #{n} could not be read, so it was not posted"
                        ));
                        return true;
                    }
                },
            };
            self.say_marked(n, say, markers, log);
        } else if let Some(n) = a.get("answer_drop").and_then(Value::as_u64) {
            let id = match a.get("id") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(c)) => c.to_string(),
                _ => String::new(),
            };
            let say = a.get("say").and_then(Value::as_str);
            self.answer_drop(n, &id, say, text(a, "fail"), log);
        } else if let Some(n) = a.get("adopt").and_then(Value::as_u64) {
            let sum = a.get("sum").and_then(Value::as_str);
            self.adopt(n, text(a, "id"), text(a, "posted"), sum, log);
        } else if let Some(n) = a.get("reask").and_then(Value::as_u64) {
            let r = Reask {
                kind: text(a, "kind"),
                old: text(a, "old"),
                old_body: text(a, "old_body"),
                since: text(a, "since"),
                body: a.get("body").and_then(Value::as_str),
                offers: text(a, "offers"),
                unlabel: a.get("unlabel").and_then(Value::as_str),
            };
            self.reask(n, &r, log);
        } else if let Some(n) = a.get("park_ask").and_then(Value::as_u64) {
            let ask = ParkAsk {
                first: text(a, "first"),
                body: text(a, "body"),
                offers: text(a, "offers"),
                since: a.get("since").and_then(Value::as_i64).unwrap_or_default(),
            };
            self.park_ask(n, &ask, log);
        } else if let Some(pr) = a.get("pr").and_then(Value::as_u64) {
            self.unmark(pr, a, log);
        } else if let Some(n) = a.get("plan_note").and_then(Value::as_u64) {
            self.plan_note(n, a, log);
        } else if let Some(n) = a.get("refresh_drop").and_then(Value::as_u64) {
            self.refresh_drop(n, log);
        } else if let Some(held) = a.get("refresh_held").and_then(Value::as_str) {
            let path = Home::new(&self.home).state(State::RefreshHeld);
            if held.is_empty() {
                let _ = std::fs::remove_file(&path);
            } else if std::fs::write(&path, held).is_err() {
                log.push(format!("WARN: could not write {}", path.display()));
            }
        } else if let Some(note) = a.get("branch_note").and_then(Value::as_str) {
            let path = Home::new(&self.home).state(State::BranchCheck);
            if std::fs::write(&path, format!("{note}\n")).is_err() {
                log.push(format!("WARN: could not write {}", path.display()));
            }
        } else if let Some(n) = a.get("lost_cycle").and_then(Value::as_u64) {
            self.lost(
                n,
                a.get("attempt").and_then(Value::as_u64).unwrap_or(0),
                log,
            );
        } else if let Some(name) = a.get("reap").and_then(Value::as_str) {
            // A container is removed only while no cycle holds the lock of
            // its issue; one that names no lock is refused, and the poll
            // ends.
            match a.get("lock").and_then(Value::as_u64) {
                Some(n) => self.reap_free(n, name, text(a, "why"), log),
                None => {
                    log.push(format!(
                        "ERROR: the removal of the container {name} names no lock to find free, so it was kept"
                    ));
                    self.ended = Some(1);
                }
            }
        } else if let Some(n) = a.get("quiet").and_then(Value::as_u64) {
            if let stop::Then::End = self.quiet(n, a, log) {
                self.ended = Some(78);
            }
        } else if let Some(n) = a.get("stop_done").and_then(Value::as_u64) {
            // A stop rests on the reason this poll read for it, carried
            // beside it: the issue's own read, closed, or the bot's pull
            // request that ended. One with none is refused, and the poll ends.
            let proven = match a.pointer("/reason/kind").and_then(Value::as_str) {
                Some("closed") => a.pointer("/reason/issue").and_then(Value::as_u64) == Some(n),
                Some("merged" | "pr-closed") => {
                    a.pointer("/reason/url").is_some_and(Value::is_string)
                }
                _ => false,
            };
            if proven {
                self.stop_done(n, a, log);
            } else {
                log.push(format!(
                    "ERROR: the stop of #{n} carries no reason this poll read, so nothing is stopped"
                ));
                self.ended = Some(1);
            }
        } else if let Some(n) = a.get("sweep").and_then(Value::as_u64) {
            // A sweep rests on the issue read this poll: closed, or open and
            // unused for days. One with no such reason is refused, and the
            // poll ends.
            let kind = a.pointer("/reason/kind").and_then(Value::as_str);
            let of_it = a.pointer("/reason/issue").and_then(Value::as_u64) == Some(n);
            match kind {
                Some("closed") if of_it => self.sweep(n, a, true, log),
                Some("aged") if of_it => self.sweep(n, a, false, log),
                _ => {
                    log.push(format!(
                        "ERROR: the sweep of #{n} carries no reason this poll read, so nothing of it is removed"
                    ));
                    self.ended = Some(1);
                }
            }
        } else if let Some(n) = a.get("plan_collect").and_then(Value::as_u64) {
            self.plan_collect_action(n, log);
        } else if let Some(n) = a.get("plan_post").and_then(Value::as_u64) {
            // A turn that ends on a keep that would not land is not a left
            // action: nothing of it was journaled, on either refusal route
            // (the clear route keeps before it says), so the next poll repeats
            // it whole, which is what the keep waiting for it is for.
            self.plan_post(n, log);
        } else if let Some(n) = a.get("plan_close").and_then(Value::as_u64) {
            // A session is closed on the reason this poll read: its issue
            // closed, read again here, its question mark taken off, or the
            // approval its waiting turn ran on ended. One
            // with no such reason is refused, and the poll ends.
            let of_it = a.pointer("/reason/issue").and_then(Value::as_u64) == Some(n);
            let due = match a.pointer("/reason/kind").and_then(Value::as_str) {
                Some("closed") if of_it => {
                    Some(self.closed_still(n, "its planning session stays open", log))
                }
                Some("question-off" | "withdrawn") if of_it => Some(true),
                _ => None,
            };
            match due {
                Some(true) => {
                    if self.plan_close(n, log) {
                        if a.pointer("/reason/kind").and_then(Value::as_str) == Some("question-off")
                        {
                            log.push(format!(
                                "planning #{n} ended: its question label was taken off by hand"
                            ));
                        }
                        self.plans_ended.push(n);
                    }
                }
                Some(false) => {}
                None => {
                    log.push(format!(
                        "ERROR: the close of the planning session of #{n} carries no reason this poll read, so it stays open"
                    ));
                    self.ended = Some(1);
                }
            }
        } else if let Some(n) = a.get("plan_start_drop").and_then(Value::as_u64) {
            // A refused plan's record follows its label off: kept until
            // GitHub has shown the ready label off, no other rule takes it.
            if self.ready_off.contains(&n) {
                self.plan_start_drop(n);
            } else {
                log.push(format!(
                    "WARN: #{n}: the record of its plan's start is kept until {} is shown off",
                    crate::decide::READY
                ));
            }
        } else if let Some(n) = a.get("units").and_then(Value::as_u64) {
            if !self.units(n, log) {
                self.ended = Some(1);
            }
        } else if a.get("index_gate").is_some() {
            if !self.index_gate(log) {
                self.ended = Some(0);
            }
        } else if let Some(n) = a.get("plan_turn").and_then(Value::as_u64) {
            if let turn::Then::End(rc) = self.plan_turn(n, a, log) {
                self.ended = Some(rc);
            }
        } else if let Some(n) = a.get("park_retry").and_then(Value::as_u64) {
            self.park_retry(n, log);
        } else if let Some(n) = a.get("plan_end").and_then(Value::as_u64) {
            self.plan_end(n, text(a, "say"), false, false, log);
        } else {
            return false;
        }
        true
    }

    /// True when this poll's settle already read this write done: its
    /// landing belongs to the call that landed it, not to this one. The
    /// key is the one `send` looks the row up by.
    fn write_looked(&self, n: u64, write: &Write) -> bool {
        let looked = write_key(n, write).and_then(|k| self.looked.get(&k));
        matches!(looked, Some(Looked::Done(_)))
    }

    /// A write of the ports, journaled: one this poll's settle found done is not sent again, one it could not
    /// read is not sent at all (`looked`, by the write as its row keeps it).
    /// `Done` holds the id a comment was given, else nothing.
    fn send(&mut self, n: u64, write: &Write) -> Wrote {
        let Some(key) = write_key(n, write) else {
            return Wrote::Failed(": its body could not be summed".into());
        };
        if self.open_unread {
            return Wrote::Unrecorded;
        }
        match self.looked.get(&key) {
            Some(Looked::Done(out)) => {
                let out = out.clone();
                self.looked.remove(&key);
                return Wrote::Done(out);
            }
            Some(Looked::Unread(why)) => return Wrote::Unknown(format!(": {why}"), None),
            Some(Looked::Again) | None => {}
        }
        let Some(ports) = self.ports.as_mut() else {
            return Wrote::Failed(": the poll has no handles of the code host".into());
        };
        self.turned_down = false;
        let mut journal = Journal {
            repo: &self.repo,
            before: self.before,
            poll_at: &mut self.poll_at,
            row_not_begun: &mut self.row_not_begun,
            cycle: None,
            person: None,
        };
        let calls = &mut self.calls;
        let sent = journal.send_on(
            &mut |a: &[&str]| calls.store_words(a),
            Some(n),
            write,
            &mut *ports.writes,
            &NoBlobs,
        );
        if matches!(
            sent,
            Journaled::Answered(Ok(_)) | Journaled::AnsweredUnrecorded(_)
        ) {
            self.wrote.add(write.kind());
        }
        let held = matches!(sent, Journaled::Held(_));
        let wrote = match sent {
            Journaled::Answered(Ok(Receipt::Comment(posted))) => {
                Wrote::Done(posted.id.as_str().to_string())
            }
            Journaled::Answered(Ok(_)) => Wrote::Done(String::new()),
            // A read-only host goes on as after a write that answered
            // nothing, as its gh shim answers one; the journal said what it
            // did not send.
            Journaled::Answered(Err(Outcome::Refused(Refusal::ReadOnly))) => {
                Wrote::Done(String::new())
            }
            Journaled::Answered(Err(o)) => {
                self.turned_down = matches!(
                    o,
                    Outcome::Refused(_)
                        | Outcome::Forbidden
                        | Outcome::NotFound
                        | Outcome::Conflict(_)
                );
                Wrote::Failed(format!(": {}", tehas_adapter_api::caller::said_briefly(&o)))
            }
            // The site answered, but the store did not take the settle. The
            // write goes on as answered: a claim answered but unrecorded does
            // not withdraw the approval it took and stop before the running
            // label, and the row's settle takes the row from the site, as the
            // cycle keeps the same case done (src/apply.rs).
            Journaled::AnsweredUnrecorded(Receipt::Comment(posted)) => {
                Wrote::Done(posted.id.as_str().to_string())
            }
            Journaled::AnsweredUnrecorded(_) => Wrote::Done(String::new()),
            Journaled::Unknown { answer, row, .. } => Wrote::Unknown(
                format!(": {}", tehas_adapter_api::caller::said_briefly(&answer)),
                Some(row),
            ),
            // Not made, and decided again by a later poll.
            Journaled::Held(hold) => Wrote::Held(hold),
            Journaled::Unrecorded => Wrote::Unrecorded,
        };
        // The queue changes here: the poll's end owes a status and a sample.
        // Its calls of gh are counted by the handles' runner.
        if !held && !matches!(wrote, Wrote::Unrecorded) {
            self.changed = true;
        }
        wrote
    }

    /// reap: a container no cycle holds, removed; said only when docker
    /// named one it removed.
    /// `reap`, under the lock of issue `n`: a cycle that holds it now keeps
    /// its container.
    fn reap_free(&mut self, n: u64, name: &str, why: &str, log: &mut Vec<String>) {
        let lock = Home::new(&self.home).cycle_note(n, Note::Lock);
        // No lock file: no cycle ever took it.
        let file = match std::fs::OpenOptions::new().append(true).open(&lock) {
            Ok(f) => Some(f),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                log.push(format!(
                    "WARN: could not look at the lock of #{n} ({e}), so the container {name} was kept"
                ));
                return;
            }
        };
        // The lock goes back by unlocking, not by the close alone: a thread
        // that forked a child while it was taken would keep it held until
        // that child execs (#3798).
        let _held = match file {
            Some(f) => match tehas_core::lock::Held::try_take(f) {
                Ok(held) => Some(held),
                Err(_) => {
                    log.push(log_line::skip(
                        n,
                        format!("a cycle holds its lock now, so the container {name} was kept"),
                    ));
                    return;
                }
            },
            None => None,
        };
        self.reap_ours(n, name, why, log);
    }

    /// `reap` for who holds the lock: a container of its name may be another factory's.
    fn reap_ours(&mut self, n: u64, name: &str, why: &str, log: &mut Vec<String>) {
        let works = Path::new(&self.host.work_dir).parent();
        let works = works.unwrap_or(Path::new(""));
        if let Ok(id) = tehas_core::left_containers::ours(&self.docker, name, n, works) {
            self.reap(name, &id, why, log);
        }
    }

    /// The container `name` ended by its `id`.
    fn reap(&mut self, name: &str, id: &str, why: &str, log: &mut Vec<String>) {
        let r = run(
            &self.docker,
            &["rm".into(), "-f".into(), id.into()],
            Duration::from_secs(60),
        );
        if r.ok() && !r.out.trim().is_empty() {
            log.push(format!("removed the container {name}: {why}"));
        }
    }

    /// tehas_store_try: asked again, a second apart, only when the store
    /// answered 1 busy or timeout.
    pub fn store_try(&mut self, tries: u32, call: &Verb) -> Result<Value, Value> {
        let wait = self.store_retry;
        call::store_try(tries, wait, || self.calls.store(call))
    }

    /// A write GitHub may have taken: it is read before it is sent again.
    /// The line of a write that may have been made. None while its row waits
    /// for the settle time: the settle said that row once.
    fn unknown(n: u64, what: &str, why: &str) -> Option<String> {
        (!why.ends_with(settle::MAY_LAND)).then(|| format!("WARN: the {what} on #{n} may have been made{why}; the next poll reads it before it is sent again"))
    }

    /// The line of a write that an earlier one holds, once for each row that
    /// holds `what`: why, and until when.
    fn held(
        &mut self,
        n: u64,
        what: &str,
        hold: &tehas_core::journal::Hold,
        log: &mut Vec<String>,
    ) {
        self.was_held = true;
        let key = format!("{} holds {what} of #{n}", settle::named(hold));
        if self.waits.lines().any(|l| l == key) {
            return;
        }
        self.waits.push_str(&format!("{key}\n"));
        self.waits_kept(log);
        let most = tehas_core::time::now() + tehas_core::journal::settle::CALL_WHOLE;
        let ended = hold.ended.min(most);
        let from = tehas_core::journal::settle::Settles::of(ended, self.settle_seconds).from();
        log.push(format!(
            "#{n}: {what} waits: an earlier write that sets it otherwise (action {}) got no answer and may still land until {}; a later poll decides it again",
            hold.row,
            tehas_core::time::iso(from)
        ));
    }

    fn unrecorded(n: u64) -> String {
        format!("WARN: the journal could not record a write on #{n}, so it was not made")
    }

    /// The refresh request of issue `n`, off this host.
    fn refresh_drop(&self, n: u64, log: &mut Vec<String>) {
        let path = Home::new(&self.home).refresh_request(n);
        if let Err(e) = std::fs::remove_file(&path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                log.push(format!("WARN: could not remove {}", path.display()));
            }
        }
    }

    /// say: one comment, a warning when it fails, never the poll's end.
    /// True when GitHub took it. Only the records of having said something
    /// (record_said, record_told) read the answer; the rest of the comments
    /// of a poll are said again by their own rule, so they drop it.
    fn say(&mut self, n: u64, body: &str, log: &mut Vec<String>) -> bool {
        self.say_marked(n, body, Vec::new(), log).is_some()
    }

    /// `say`, with our markers beside the text: a note of the tickets port.
    /// The id of the comment, "" where the site or the journal named none;
    /// None when it failed.
    fn say_marked(
        &mut self,
        n: u64,
        body: &str,
        markers: Vec<tehas_ports::Marker>,
        log: &mut Vec<String>,
    ) -> Option<String> {
        let Some(ticket) = ticket(n) else {
            log.push(format!("WARN: comment on #{n} failed"));
            return None;
        };
        let markers_empty = markers.is_empty();
        // A text that holds our marker inside it, with none typed beside
        // it, is not posted: a marker that cannot be read is never written.
        // Every site gives its markers typed.
        if markers_empty && tehas_core::text::has_marker(body) {
            log.push(format!(
                "WARN: the comment on #{n} holds a marker of ours with none typed beside it, so it was not posted"
            ));
            return None;
        }
        if self.ports.is_none() {
            self.unposted += 1;
            return None;
        }
        match self.send(n, &note(ticket, body, markers)) {
            Wrote::Done(id) => return Some(id),
            Wrote::Failed(_) => log.push(format!("WARN: comment on #{n} failed")),
            Wrote::Unknown(why, _) => log.extend(Self::unknown(n, "comment", &why)),
            Wrote::Held(hold) => self.held(n, "a comment", &hold, log),
            Wrote::Unrecorded => log.push(Self::unrecorded(n)),
        }
        None
    }

    /// A label change, and what follows one that worked (A6): its line, its
    /// comment, the answer of its question.
    fn label(&mut self, n: u64, a: &Value, log: &mut Vec<String>) {
        // A change that rests on a label read again now: gone, the change is
        // not made; a read that fails ends the poll.
        if let Some(want) = a.get("reread").and_then(Value::as_str) {
            // A mark the wiring does not know is not on the ticket.
            let there = match (self.mark_of)(want) {
                Some(mark) => self.still_marked(n, &mark),
                None => Some(false),
            };
            if !self.still_due(n, want, there, log) {
                return;
            }
        }
        if let Some(read) = a.get("as_read") {
            let turns = read.get("turns").and_then(Value::as_u64);
            if !self.still_as_read(n, text(read, "label"), turns, log) {
                return;
            }
        }
        if let Some(line) = a.get("first").and_then(Value::as_str) {
            log.push(line.to_string());
        }
        // What goes on, then what comes off, one write each; a part that does
        // not go stops the change there, so a stop between leaves the issue
        // more held, never with neither mark.
        let Some(key) = ticket(n) else {
            log.push(format!("{}: #{n} is no ticket", text(a, "fail")));
            return;
        };
        let (off, on) = (strings(a, "remove"), strings(a, "add"));
        let parts = on
            .iter()
            .map(|l| (l, true))
            .chain(off.iter().map(|l| (l, false)));
        for (label, on) in parts {
            if !self.mark_part(n, &key, label, on, text(a, "fail"), log) {
                return;
            }
        }
        if off.iter().any(|l| l == crate::decide::READY) {
            self.ready_off.push(n);
        }
        if let Some(line) = a.get("log").and_then(Value::as_str) {
            log.push(line.to_string());
        }
        if let Some(say) = a.get("say").and_then(Value::as_str) {
            self.say(n, say, log);
        }
        if let Some(q) = a.get("answered") {
            let id = q.get("id").map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            });
            let by = text(q, "by").to_string();
            let last = self.store_try(
                3,
                &Verb::QuestionAnswered {
                    issue: n,
                    id: id.unwrap_or_default(),
                    by,
                },
            );
            if let Err(f) = last {
                log.push(format!(
                    "WARN: could not record the answer to the question of #{n} ({})",
                    word(&f)
                ));
            }
        }
    }

    /// Whether `label` went on or off issue `n` just as often as when the poll
    /// read it, `turns` times. The history is read again now, and where it went
    /// since, or that cannot be read, the label is left for the next poll.
    fn still_as_read(
        &mut self,
        n: u64,
        label: &str,
        turns: Option<u64>,
        log: &mut Vec<String>,
    ) -> bool {
        let only = [HappenedKind::Marked, HappenedKind::Unmarked];
        let mark = (self.mark_of)(label);
        let took = ticket(n)
            .zip(self.ports.as_mut())
            .map(|(key, h)| h.tickets.history(&key, Window::Whole(ALL_MAX), Some(&only)));
        let now = match (&mark, took) {
            (Some(mark), Some(Ok(took))) if !took.more => (took.items.iter())
                .filter(
                    |e| matches!(&e.what, Happened::Marked(m) | Happened::Unmarked(m) if m == mark),
                )
                .count(),
            _ => {
                log.push(format!(
                    "WARN: who put {label} on #{n} could not be read again, so it stays until the next poll"
                ));
                return false;
            }
        };
        let same = turns == Some(now as u64);
        if !same {
            log.push(log_line::skip(n, format!("the history of {label} is not the one this poll decided on, so it stays until the next poll"
            )));
        }
        same
    }

    /// Whether issue `n` carries `mark` now, read on the tickets port; None
    /// when no read could tell.
    fn still_marked(&mut self, n: u64, mark: &tehas_ports::Mark) -> Option<bool> {
        let key = ticket(n)?;
        let h = self.ports.as_mut()?;
        match h.tickets.several(std::slice::from_ref(&key)).pop() {
            Some((_, Ok(d))) => Some(d.marks.contains(mark)),
            _ => None,
        }
    }

    /// Whether a change that rests on the label `want` is still due, by what
    /// [`Self::still_marked`] read: a label that is gone makes none, and a
    /// read that failed ends the poll.
    fn still_due(
        &mut self,
        n: u64,
        want: &str,
        there: Option<bool>,
        log: &mut Vec<String>,
    ) -> bool {
        match there {
            Some(true) => return true,
            Some(false) => log.push(log_line::skip(
                n,
                format!("{want} is gone from it since the list was read"),
            )),
            None => {
                log.push(format!(
                    "ERROR: the adapter's answer for #{n} could not be read"
                ));
                self.ended = Some(1);
            }
        }
        false
    }

    /// The write that puts `label` on, or takes it off. None for one that is no
    /// mark this poll knows.
    fn label_write(&self, key: &TicketKey, label: &str, on: bool) -> Option<Write> {
        let (ticket, mark) = (key.clone(), (self.mark_of)(label)?);
        Some(match on {
            true => Write::Mark { ticket, mark },
            false => Write::Unmark { ticket, mark },
        })
    }

    /// One part of a label change: `label` put on (`on`) or taken off. False,
    /// with its line said, when it did not go: the change stops there.
    fn mark_part(
        &mut self,
        n: u64,
        key: &TicketKey,
        label: &str,
        on: bool,
        fail: &str,
        log: &mut Vec<String>,
    ) -> bool {
        let Some(write) = self.label_write(key, label, on) else {
            log.push(format!("{}: {label} is no mark this poll knows", fail));
            return false;
        };
        let wrote = self.send(n, &write);
        self.label_landed(n, wrote, fail, log)
    }

    /// Whether a part of a label change went: true when done, else false with
    /// its line said, after `fail` when it failed.
    fn label_landed(&mut self, n: u64, wrote: Wrote, fail: &str, log: &mut Vec<String>) -> bool {
        match wrote {
            Wrote::Done(_) => true,
            Wrote::Failed(why) => {
                log.push(format!("{fail}{why}"));
                false
            }
            Wrote::Unknown(why, _) => {
                log.extend(Self::unknown(n, "label change", &why));
                false
            }
            Wrote::Held(hold) => {
                self.held(n, "a label change", &hold, log);
                false
            }
            Wrote::Unrecorded => {
                log.push(Self::unrecorded(n));
                false
            }
        }
    }

    /// lost_cycle: the open record of a cycle that died without a word, ended
    /// as lost with its line of history. The store takes it only with the
    /// lock free and the cycle quiet: a cycle that took the lock since is
    /// running, and one heard from just now is not lost yet; nothing is said
    /// of either.
    fn lost(&mut self, n: u64, attempt: u64, log: &mut Vec<String>) {
        match self.store_try(
            3,
            &Verb::CycleEnd {
                issue: n,
                attempt: attempt.to_string(),
                end: End::Lost,
            },
        ) {
            Ok(v) => {
                log.push(format!(
                    "lost #{n}: attempt {attempt} died without a word and no cycle holds its lock; ended as lost"
                ));
                self.raise_lost(n, attempt, &v.to_string(), log);
            }
            Err(f) if matches!(word(&f).as_str(), "running" | "attempt" | "heard") => {}
            Err(f) => log.push(format!(
                "WARN: the lost cycle of #{n} could not be ended ({})",
                word(&f)
            )),
        }
    }

    /// answer_drop: the answer `tehas answer` gave, taken away as a box is
    /// unticked, then its note.
    fn answer_drop(
        &mut self,
        n: u64,
        id: &str,
        say: Option<&str>,
        fail: &str,
        log: &mut Vec<String>,
    ) {
        match self.store_try(
            3,
            &Verb::AnswerDrop {
                issue: n,
                id: id.to_string(),
            },
        ) {
            Ok(_) => {
                if let Some(say) = say {
                    self.say(n, say, log);
                }
            }
            Err(f) => log.push(format!("{fail} ({})", word(&f))),
        }
    }

    /// A question's comment posted on issue `n`: its id, or None when the
    /// site did not take it or gave no id. `body` is the question as
    /// q_render made it: its text goes as a note of the tickets port, our
    /// markers typed beside it (`question::q_typed`). A body they cannot be
    /// taken out of is not posted.
    pub(crate) fn question_post(&mut self, n: u64, body: &str) -> Option<u64> {
        let (text, markers) = tehas_core::question::q_typed(body, n)?;
        let note = Write::TicketNote {
            ticket: ticket(n)?,
            body: Body::Text(text),
            markers,
        };
        if self.ports.is_none() {
            self.unposted += 1;
            return None;
        }
        let Wrote::Done(said) = self.send(n, &note) else {
            return None;
        };
        said.trim().parse::<u64>().ok()
    }

    /// The question `id` on record of `n` takes 2.0's form in place of its
    /// sum of before T4.7 (`question-adopt`, the lead's ruling): `sum`, the
    /// sum of its visible text, when `posted`, the sum of its comment as read
    /// now, is the sum on record, so the comment is unchanged since it was
    /// posted; no sum when it was ticked or edited since. One line either
    /// way, nothing written to the code host, no edit, no label change, and
    /// nothing asked again. A store that cannot say leaves the row as it
    /// was, and the next poll tries again.
    fn adopt(&mut self, n: u64, id: &str, posted: &str, sum: Option<&str>, log: &mut Vec<String>) {
        match self.store_try(
            3,
            &Verb::QuestionAdopt {
                issue: n,
                id: id.to_string(),
                posted_sha: posted.to_string(),
                body_sha: sum.map(str::to_string),
            },
        ) {
            Ok(v) if v.get("adopted") != Some(&Value::Bool(true)) => {}
            Ok(v) if v.get("summed") == Some(&Value::Bool(true)) => log.push(format!(
                "INFO: the question of #{n} (comment {id}) had its sum of before 2.0, of the comment with its markers; it is kept, summed now by its visible text, and not asked again"
            )),
            Ok(_) => log.push(format!(
                "INFO: the question of #{n} (comment {id}) had its sum of before 2.0, and its comment changed since it was posted; it is kept with no sum, not asked again, and its answer read as it is"
            )),
            Err(f) => log.push(format!(
                "WARN: the sum of the question of #{n} could not be adopted ({}); the next poll tries again",
                word(&f)
            )),
        }
    }

    /// A question of before 2.0 asked again in 2.0's words (#2782): the new
    /// comment posted and recorded, the old one taken off the record, then
    /// told once where it went (a stop closed with nothing to ask also loses
    /// `tehas:question`). A step before the withdrawal that fails stops there,
    /// and the next poll asks again; one after it is said in the log and not
    /// repeated. An old comment that already ends in the line is not edited.
    fn reask(&mut self, n: u64, r: &Reask, log: &mut Vec<String>) {
        let mut new = None;
        if let Some(body) = r.body {
            let Some(id) = self.question_post(n, body) else {
                log.push(format!("WARN: the question of #{n} could not be asked again; the next poll tries again"));
                return;
            };
            let id = id.to_string();
            match self.store_try(
                3,
                &Verb::QuestionReasked {
                    issue: n,
                    id: id.clone(),
                    kind: r.kind.to_string(),
                    offers: (!r.offers.is_empty()).then(|| r.offers.to_string()),
                },
            ) {
                Ok(v) => self.raise_asked(n, &v.to_string(), log),
                Err(f) => {
                    log.push(format!(
                        "WARN: the question of #{n} was asked again as comment {id}, but it could not be recorded ({})",
                        word(&f)
                    ));
                    return;
                }
            }
            new = id.parse().ok();
        }
        // Off the record first: a step after it that fails is not repeated
        // by the next poll, which no longer finds the old question marked.
        if let Err(f) = self.store_try(
            3,
            &Verb::QuestionWithdrawn {
                issue: n,
                id: r.old.to_string(),
            },
        ) {
            log.push(format!(
                "WARN: the old question of #{n} could not be taken off the record ({})",
                word(&f)
            ));
            return;
        }
        // A stop closed with nothing to ask no longer waits on a question.
        if let Some(label) = r.unlabel {
            self.unlabel(n, label, log);
        }
        let line = tehas_core::question::superseded(new);
        if !r.old_body.trim_end().ends_with(&line) {
            if let Err(why) = self.supersede(n, r, &line) {
                log.push(format!(
                    "WARN: the old question of #{n} could not be told it is superseded{why}"
                ));
            }
        }
        log.push(format!(
            "asked #{n}'s question again in the words of 2.0 (comment {} superseded)",
            r.old
        ));
    }

    /// A re-ask's label taken off issue `n`.
    fn unlabel(&mut self, n: u64, label: &str, log: &mut Vec<String>) {
        let fail = format!("WARN: the question's label could not be taken off #{n}");
        let Some(key) = ticket(n) else {
            log.push(fail);
            return;
        };
        self.mark_part(n, &key, label, false, &fail, log);
    }

    /// The old question of a re-ask told it is superseded: `line` added
    /// below its text, an edit of the comment at the revision decide read
    /// (`Write::EditComment`), its markers kept. A comment changed since is
    /// a conflict and is not edited. Why it was not made, as ": " and
    /// a line in tehas's words.
    fn supersede(&mut self, n: u64, r: &Reask, line: &str) -> Result<(), String> {
        // A text that is not a question of before 2.0 ending in its
        // marker is not edited: it may hold a marker of ours.
        let Some(text) = tehas_core::question::q_text(r.old_body, n) else {
            return Err(": its text does not end with its question's marker".into());
        };
        let edit = Write::EditComment {
            id: tehas_ports::CommentId::new(r.old),
            body: Body::Text(format!("{text}\n\n{line}")),
            markers: tehas_ports::MarkerEdit::default(),
            since: tehas_ports::Revision::new(r.since),
        };
        let wrote = self.send(n, &edit);
        match wrote {
            Wrote::Done(_) => Ok(()),
            Wrote::Failed(why) | Wrote::Unknown(why, _) => Err(why),
            Wrote::Held(_) => Err(tehas_core::journal::HELD.to_string()),
            Wrote::Unrecorded => {
                Err(": the journal could not record it, so it was not made".into())
            }
        }
    }

    /// refresh_unmark: tehas:refreshing off a pull request; one already
    /// without it is done.
    fn unmark(&mut self, pr: u64, a: &Value, log: &mut Vec<String>) {
        let word = "tehas:refreshing";
        let failed =
            format!("WARN: label change on pull request #{pr} failed: --remove-label {word}");
        let (Some(no), Some(mark)) = (ChangeNo::new(pr), (self.mark_of)(word)) else {
            log.push(failed);
            return;
        };
        // The pull request read again first: the mark comes off one
        // that still carries it, and nothing is written to one that
        // does not, or that could not be read.
        let wrote = match self.change_marked(no, &mark) {
            Some(true) => self.send(pr, &Write::UnmarkChange { no, mark }),
            Some(false) => {
                log.push(format!(
                    "skip pull request #{pr}: {word} is gone from it since the list was read"
                ));
                return;
            }
            None => {
                log.push(format!(
                    "WARN: pull request #{pr} could not be read before {word} came off it, so nothing was written; the next poll tries again"
                ));
                return;
            }
        };
        let worked = match wrote {
            Wrote::Done(_) => true,
            Wrote::Failed(_) => false,
            Wrote::Unknown(why, _) => {
                log.extend(Self::unknown(pr, "label change", &why));
                return;
            }
            Wrote::Held(hold) => {
                self.held(pr, &format!("taking {word} off"), &hold, log);
                return;
            }
            Wrote::Unrecorded => {
                log.push(Self::unrecorded(pr));
                return;
            }
        };
        if worked {
            if let Some(line) = a.get("log").and_then(Value::as_str) {
                log.push(line.to_string());
            }
        } else {
            log.push(failed);
        }
    }

    /// Whether pull request `no` carries `mark` now, as the code host
    /// answers; None when it gave no answer.
    fn change_marked(&mut self, no: ChangeNo, mark: &tehas_ports::Mark) -> Option<bool> {
        let h = self.ports.as_mut()?;
        let filter = tehas_ports::ChangeFilter {
            states: tehas_ports::ChangeStates::All,
            numbers: vec![no],
            ..Default::default()
        };
        let got = h.code_host.changes(&filter, tehas_ports::ALL_MAX).ok()?;
        let d = got.into_items().into_iter().find(|d| d.no == no)?;
        Some(d.marks.contains(mark))
    }

    /// The record that this hold of a refresh was said, made only after a
    /// comment that worked: a hold nobody was told about has not told.
    fn record_said(&mut self, n: u64, key: &str, log: &mut Vec<String>) {
        self.write_said(&said_file(&self.home, n), key, log);
    }

    /// Tells `n` once what its approval wants.
    fn say_approval(&mut self, n: u64, key: &str, say: &str, log: &mut Vec<String>) {
        let path = Home::new(&self.home).approval_said(n);
        self.tell_once(n, &path, key, say, log);
    }

    /// Tells `n` once what `tehas:refine` does.
    fn say_refine(&mut self, n: u64, say: &str, log: &mut Vec<String>) {
        let path = Home::new(&self.home).refine_said(n);
        self.tell_once(n, &path, TOLD, say, log);
    }

    /// Tells `n` once, and keeps `told` at `path` when it was. The record of the try,
    /// with its time and its words, is made first: with none no comment goes. That it
    /// was told is on record only after the comment went. A poll that finds a try looks
    /// for its comment before it says it again, to the letter, for that poll can have
    /// ended anywhere and what it had to say can read otherwise by now.
    fn tell_once(&mut self, n: u64, path: &Path, told: &str, say: &str, log: &mut Vec<String>) {
        let before = std::fs::read_to_string(path).unwrap_or_default();
        if before == told {
            return;
        }
        let tried: Option<Tried> = serde_json::from_str(&before).ok();
        if let Some(t) = &tried {
            match self.said_since(n, &t.say, t.tried) {
                Some(Some(_)) => {
                    self.write_said(path, told, log);
                    return;
                }
                Some(None) => {}
                None => {
                    log.push(format!(
                        "WARN: whether a notice is on #{n} already could not be read; the next poll tries again"
                    ));
                    return;
                }
            }
        }
        let trying = tried.unwrap_or_else(|| Tried {
            tried: tehas_core::time::now(),
            say: say.to_string(),
        });
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if !self.write_record(path, &json!(trying).to_string(), log) {
            return;
        }
        if self.say(n, &trying.say, log) {
            self.write_said(path, told, log);
        }
    }

    /// The comment `say` of ours on `n`, where a try since `tried` made it: its
    /// id and when that was, which by this host's clock is between the try and
    /// now. Some(None) where the issue does not have it, or no read can tell;
    /// None where it could not be read now.
    fn said_since(&mut self, n: u64, say: &str, tried: i64) -> Option<Option<(String, i64)>> {
        let (Some(ticket), Some(bound)) = (ticket(n), Bound::new(100)) else {
            return Some(None);
        };
        let made = note(ticket.clone(), say, Vec::new());
        let (h, since) = (self.ports.as_mut()?, At::new(tried));
        if rules::read(&made, h, since, bound)? != Found::Landed {
            return Some(None);
        }
        let notes = rules::notes(&ticket, h, bound)?;
        let Some(id) = rules::landed_id(&made, &notes, since).flatten() else {
            return Some(None);
        };
        let at = notes.iter().find(|c| c.id.as_str() == id)?.created.secs();
        let now = tehas_core::time::now();
        Some(Some((id, at.clamp(tried.min(now), now))))
    }

    /// False where it could not be written, which is logged.
    fn write_said(&self, path: &Path, key: &str, log: &mut Vec<String>) -> bool {
        // The reader compares the head of the file, so a key longer than that
        // would never be recognised and the hold would be said again forever.
        self.write_record(path, &key[..key.len().min(SAID_MAX)], log)
    }

    /// Writes `path` whole or leaves it as it was. False where it could not be
    /// written, which is logged.
    fn write_record(&self, path: &Path, text: &str, log: &mut Vec<String>) -> bool {
        let temp = tehas_core::file::Temp::Predictable;
        let wrote = tehas_core::file::write_atomic(path, text.as_bytes(), 0o644, &temp).is_ok();
        if !wrote {
            log.push(format!("WARN: could not write {}", path.display()));
        }
        wrote
    }

    /// The park's tell, made only after a comment that worked.
    fn record_told(&mut self, n: u64, log: &mut Vec<String>) {
        if let Err(f) = self.calls.store(&Verb::ParkTold { issue: n }) {
            log.push(format!(
                "WARN: could not record the hold on the park of #{n} ({})",
                word(&f)
            ));
        }
    }

    /// A note of a planning session, said once: the store answers whether
    /// this is the first time.
    fn plan_note(&mut self, n: u64, a: &Value, log: &mut Vec<String>) {
        let id = match a.get("id") {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
            None => String::new(),
        };
        match self.calls.store(&Verb::PlanNote {
            issue: n,
            kind: text(a, "kind").to_string(),
            id,
        }) {
            Ok(v) => {
                if v.get("said") == Some(&json!(true)) {
                    // Deliberate: the store's record comes first here, so a
                    // comment this poll failed to post is never said again.
                    self.say(n, text(a, "say"), log);
                }
            }
            Err(f) => log.push(format!(
                "WARN: the record of #{n} could not be updated ({})",
                word(&f)
            )),
        }
    }
}

#[cfg(test)]
#[path = "apply_tests.rs"]
mod tests;

#[cfg(test)]
mod lock_tests;
