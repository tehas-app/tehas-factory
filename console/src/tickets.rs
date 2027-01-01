//! The issues, pull requests and conversations of the repository, for the
//! MCP server's ticket tools (docs/specs/2026-11-21-mcp-tickets.md).
//!
//!   console tickets <owner/name> <dir>
//!
//! Asks the ports for one delta from each of the three reads a run, tickets,
//! blueprints and changes, each at `Bound` 200, and folds what they answer
//! into <dir> as one file per item, `<number>.json`: its title, state, body,
//! marks, comments, the epic it is part of and its parts, and for a change
//! the commit it merged as and the blueprints it closes. `tehasbot status`
//! runs it on each poll while the MCP server is on, with <dir> the private
//! `~/tehas/mcp/tickets`.
//!
//! Each item's file is rewritten from its change; a comment is put into its
//! item's file by its author and time, and `commentsTotal` is counted there.
//! `.cursor.json` holds each read's own cursor, moved as soon as its items
//! are written, so a read that fails holds up itself alone; `since`, up to
//! where all three have surely read, which the ticket tools answer as their
//! `readUpTo`; and `read`, the time of the last run that read all three
//! through. While they are not all there it holds more: `failing`, for each
//! read that has not come through since when, its last try, how many runs in
//! a row and the outcome, with `trying` while a try runs; `reached`, where a
//! read has come further than `since`; and `newest`, the newest change time delivered. The program of
//! 2.2 reads the first five, drops the others at its next whole run and
//! starts a read with no cursor over; its own file is read here as it is.
//!
//! Exit: 0 read, or nothing new; 1 no site was settled, a read failed, or a
//! file could not be written; 64 usage.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tehas_core::file::{write_atomic, Temp};
use tehas_core::time;
use tehas_ports::{
    Account, Actor, At, BlueprintChange, BlueprintDelta, Bound, Caller, ChangeDelta, ChangeDigest,
    ChangeState, CloseReason, Comment, Cursor, Mark, Outcome, Ref, Scope, Site, TicketChange,
    TicketDelta, TicketKey, TicketState, WebLink,
};

/// Items a delta read carries. The deltas never answer cut: past the bound
/// they answer what they have with `more`, which waits for the next poll.
const DELTA: u32 = 200;
/// The most of a body and of a comment a file keeps, in characters.
const BODY_MAX: usize = 64 * 1024;
const COMMENT_MAX: usize = 16 * 1024;
/// The most of a sub-issue's title and of its page.
const SUBJECT_MAX: usize = 300;
pub const CURSOR: &str = ".cursor.json";
/// The three reads, by the key of each one's cursor in the file.
const READS: [&str; 3] = ["tickets", "blueprints", "changes"];
/// The runs of a read that fails are in a row while its tries are no further
/// apart, in seconds. After a longer gap another program may have read well.
const IN_A_ROW: i64 = 3600;

pub fn main(given: &[String]) -> u8 {
    let [repo, dir] = given else {
        eprintln!("usage: console tickets <owner/name> <dir>");
        return 64;
    };
    if repo.split_once('/').is_none() {
        eprintln!("console tickets: the repository given is not owner/name");
        return 64;
    }
    let dir = Path::new(dir);
    if let Err(e) = fs::create_dir_all(dir) {
        eprintln!("console tickets: {} cannot be made: {e}", dir.display());
        return 1;
    }
    let (home, pin) = crate::wiring::home_pin();
    let lookup = tehas_core::features::env_lookup;
    let mut site = match crate::wiring::settle(
        &lookup,
        home.as_deref(),
        pin,
        tehas_ops::github::operator_site_in,
    ) {
        crate::wiring::Settled::Site(site) => site,
        crate::wiring::Settled::Direct => {
            eprintln!("console tickets: {repo}: no site is settled for this host");
            return 1;
        }
        crate::wiring::Settled::Refused(why) => {
            eprintln!("console tickets: {repo}: {why}");
            return 1;
        }
    };
    match run(dir, site.as_mut(), &time::iso(time::now())) {
        Ok(_) => 0,
        Err(why) => {
            eprintln!("console tickets: {why}");
            1
        }
    }
}

/// A read's answer once its items are written.
struct Came {
    next: String,
    /// The newest change time it delivered, in seconds.
    newest: Option<i64>,
    /// The bound cut it: the rest waits for the next run.
    more: bool,
}

/// Why a read did not come through, as the cursor file keeps it: the site's
/// outcome, or a file here that could not be written. A closed set, so no text
/// gets in.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Why {
    Site(Outcome),
    Here(Here),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Here {
    NotWritten,
    /// The site was not asked: the industry does not know the question.
    UnknownQuery,
}

/// A read that did not come through: what the run says, and why.
struct Failed {
    said: String,
    why: Why,
}

impl From<Outcome> for Failed {
    fn from(outcome: Outcome) -> Failed {
        use tehas_adapter_api::caller::{said, unknown_query};
        Failed {
            said: said(&outcome).to_string(),
            why: match unknown_query(&outcome) {
                true => Why::Here(Here::UnknownQuery),
                false => Why::Site(outcome),
            },
        }
    }
}

/// An item's file that could not be written.
impl From<String> for Failed {
    fn from(said: String) -> Failed {
        Failed {
            said,
            why: Why::Here(Here::NotWritten),
        }
    }
}

/// One run: the three deltas, each from its own cursor, each item written as
/// it comes. Returns how many files were written, or which reads failed. The
/// repository the files describe is the one the settled site serves, as in
/// the wiring's `tickets_over`.
pub fn run(dir: &Path, site: &mut dyn Site, now: &str) -> Result<usize, String> {
    let mut written = 0;
    each_read(dir, now, |read, from| {
        read_one(dir, site, now, read, from, &mut written)
    })?;
    Ok(written)
}

/// Asks `one` for each of the three reads and keeps each one's cursor before
/// the next is asked. A read that fails holds up itself alone. Those that
/// failed the last time go last, so that a slow one takes no time from the
/// others, and among themselves the one whose last try is the oldest goes
/// first, so that one that is well again is asked though others hang.
fn each_read(
    dir: &Path,
    now: &str,
    mut one: impl FnMut(&str, Option<&Cursor>) -> Result<Came, Failed>,
) -> Result<(), String> {
    let mut kept = Kept::load(dir, now);
    let mut order = READS;
    order.sort_by_key(|read| kept.failing.get(*read).map(|mark| mark.last.clone()));
    let mut said = Vec::new();
    for read in order {
        // The try is on record before it is made: a run that is ended in the
        // middle of it is a failure too.
        kept.tried(read, now);
        kept.save(dir)?;
        let from = kept.cursors.get(read).map(|c| Cursor::new(c.clone()));
        match one(read, from.as_ref()) {
            Ok(came) => kept.came(read, came),
            Err(failed) => {
                said.push(format!("{read}: {}", failed.said));
                if let Some(mark) = kept.failing.get_mut(read) {
                    mark.failed(Some(failed.why));
                }
            }
        }
    }
    if said.is_empty() {
        kept.read = Some(now.to_string());
    }
    kept.save(dir)?;
    if said.is_empty() {
        Ok(())
    } else {
        Err(said.join("; "))
    }
}

/// One read's delta from its cursor, its items in their files.
fn read_one(
    dir: &Path,
    site: &mut dyn Site,
    now: &str,
    read: &str,
    from: Option<&Cursor>,
    written: &mut usize,
) -> Result<Came, Failed> {
    let bound = Bound::new(DELTA).expect("200 is not zero");
    let actor = Actor::Ours(Scope::Full);
    let caller = Caller::new("tickets");
    match read {
        "tickets" => {
            let delta = site.tickets(&actor, caller)?.delta(from, bound)?;
            for change in &delta.tickets {
                *written += write_issue(dir, change, now, site)?;
            }
            for (key, comment) in &delta.notes {
                // A keyed ticket names no file: its note waits for the delta
                // of an item the file system can hold.
                if let Some(number) = key_number(key) {
                    *written += put_note(dir, number, comment, now, "issue")?;
                }
            }
            Ok(Came {
                newest: newest_tickets(&delta),
                more: delta.more,
                next: delta.next.as_str().to_string(),
            })
        }
        "blueprints" => {
            let delta = site.blueprints(&actor, caller)?.delta(from, bound)?;
            for change in &delta.blueprints {
                *written += write_blueprint(dir, change, now)?;
            }
            for (no, comment) in &delta.comments {
                *written += put_note(dir, no.get(), comment, now, "issue")?;
            }
            Ok(Came {
                newest: newest_blueprints(&delta),
                more: delta.more,
                next: delta.next.as_str().to_string(),
            })
        }
        _ => {
            let delta = site.code_host(&actor, caller)?.delta(from, bound)?;
            for digest in &delta.changes {
                *written += write_change(dir, digest, now, site)?;
            }
            for (no, comment) in &delta.comments {
                *written += put_note(dir, no.get(), comment, now, "pull")?;
            }
            Ok(Came {
                newest: newest_changes(&delta),
                more: delta.more,
                next: delta.next.as_str().to_string(),
            })
        }
    }
}

/// The number of a ticket whose key is one; a keyed ticket names no file.
fn key_number(key: &TicketKey) -> Option<u64> {
    match key {
        TicketKey::Number(n) => Some(n.get()),
        TicketKey::Key(_) => None,
    }
}

/// A read that has not come through: since when, its last try, how many
/// runs in a row, and why, null when the run was ended before it answered.
/// While a try runs, `trying` is set and the rest is of the tries before it.
struct Failing {
    since: String,
    last: String,
    runs: u64,
    why: Option<Why>,
    trying: bool,
}

impl Failing {
    fn failed(&mut self, why: Option<Why>) {
        self.runs += 1;
        self.why = why;
        self.trying = false;
    }
}

/// The cursor file, as the module's documentation names its keys.
struct Kept {
    cursors: BTreeMap<String, String>,
    since: Option<String>,
    read: Option<String>,
    /// Up to where each read has surely read, in seconds: all its changes up
    /// to there are in the files. None for one that never came through.
    reached: BTreeMap<&'static str, i64>,
    newest: Option<i64>,
    failing: BTreeMap<String, Failing>,
    /// The reads that came through whole in this run, and its time.
    whole: Vec<String>,
    now: i64,
}

impl Kept {
    /// The file as it stands. One of 2.2, or older, names no place for a
    /// read: each stands at its `since`. A file of the old form holds none of
    /// the cursors either, so the three start over.
    fn load(dir: &Path, now: &str) -> Kept {
        let file = fs::read(dir.join(CURSOR))
            .ok()
            .and_then(|body| serde_json::from_slice::<Map<String, Value>>(&body).ok())
            .unwrap_or_default();
        let text = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_string);
        let secs = |v: Option<&Value>| v.and_then(Value::as_str).and_then(time::from_iso);
        let mut kept = Kept {
            cursors: BTreeMap::new(),
            since: text(file.get("since")),
            read: text(file.get("read")),
            reached: BTreeMap::new(),
            newest: secs(file.get("newest")),
            failing: BTreeMap::new(),
            whole: Vec::new(),
            now: time::from_iso(now).unwrap_or(i64::MAX),
        };
        let since = secs(file.get("since"));
        kept.newest = kept.newest.max(since);
        for read in READS {
            if let Some(cursor) = text(file.get(read)) {
                kept.cursors.insert(read.to_string(), cursor);
            }
            let place = secs(file.get("reached").and_then(|r| r.get(read)));
            if let Some(place) = place.max(since) {
                kept.reached.insert(read, place);
            }
            let Some(mark) = file.get("failing").and_then(|f| f.get(read)) else {
                continue;
            };
            let (Some(from), Some(last)) = (text(mark.get("since")), text(mark.get("last"))) else {
                continue;
            };
            // A mark of another time starts no streak: a whole run came after
            // it, or no run has tried since long.
            let read_after = secs(file.get("read")) > time::from_iso(&from);
            let tried = time::from_iso(&last).unwrap_or(0);
            if read_after || kept.now.saturating_sub(tried) > IN_A_ROW {
                continue;
            }
            let mut failing = Failing {
                since: from,
                last,
                runs: mark.get("runs").and_then(Value::as_u64).unwrap_or(1),
                why: mark.get("why").and_then(|why| Why::deserialize(why).ok()),
                trying: false,
            };
            // The run that tried it was ended in the middle of the try.
            if mark.get("trying").and_then(Value::as_bool) == Some(true) {
                failing.failed(None);
            }
            kept.failing.insert(read.to_string(), failing);
        }
        kept
    }

    fn tried(&mut self, read: &str, now: &str) {
        let mark = self.failing.entry(read.to_string()).or_insert(Failing {
            since: now.to_string(),
            last: String::new(),
            runs: 0,
            why: None,
            trying: true,
        });
        mark.last = now.to_string();
        mark.trying = true;
    }

    /// A read whose items are written: its cursor moves. A read the bound cut
    /// is surely read up to the newest time it delivered, and one that
    /// delivered none stays where it was, for a blueprint carries a time only
    /// when it closed.
    fn came(&mut self, read: &'static str, came: Came) {
        self.failing.remove(read);
        self.cursors.insert(read.to_string(), came.next);
        self.newest = self.newest.max(came.newest);
        if !came.more {
            self.whole.push(read.to_string());
        } else if let Some(at) = came.newest {
            let place = self.reached.entry(read).or_insert(at);
            *place = at.max(*place);
        }
    }

    /// The file, written whole. `since` is the place of the read that is
    /// furthest behind, and none while a read has never come through. A read
    /// that came through whole has no change up to the newest one delivered
    /// that is not in the files; it was asked after `now`, so what a later
    /// read delivered beyond that is not said of it. `since` never goes back.
    fn save(&mut self, dir: &Path) -> Result<(), String> {
        if let Some(newest) = self.newest {
            for read in READS {
                if self.whole.iter().any(|whole| whole == read) {
                    let place = self.reached.entry(read).or_insert(i64::MIN);
                    *place = newest.min(self.now).max(*place);
                }
            }
        }
        let behind = READS
            .iter()
            .map(|read| self.reached.get(read).copied())
            .min()
            .flatten();
        let old = self.since.as_deref().and_then(time::from_iso);
        if behind > old {
            self.since = behind.map(time::iso);
        }
        let since = behind.max(old);

        let mut file = Map::new();
        for (read, cursor) in &self.cursors {
            file.insert(read.clone(), json!(cursor));
        }
        if let Some(since) = &self.since {
            file.insert("since".into(), json!(since));
        }
        if let Some(read) = &self.read {
            file.insert("read".into(), json!(read));
        }
        let ahead: Map<String, Value> = self
            .reached
            .iter()
            .filter(|(_, at)| Some(**at) > since)
            .map(|(read, at)| (read.to_string(), json!(time::iso(*at))))
            .collect();
        if !ahead.is_empty() {
            file.insert("reached".into(), Value::Object(ahead));
        }
        if let Some(newest) = self.newest.filter(|at| Some(*at) > since) {
            file.insert("newest".into(), json!(time::iso(newest)));
        }
        let failing: Map<String, Value> = self
            .failing
            .iter()
            .map(|(read, m)| {
                let mut mark =
                    json!({"since": m.since, "last": m.last, "runs": m.runs, "why": m.why});
                if m.trying {
                    mark["trying"] = json!(true);
                }
                (read.clone(), mark)
            })
            .collect();
        if !failing.is_empty() {
            file.insert("failing".into(), Value::Object(failing));
        }
        write_atomic(
            &dir.join(CURSOR),
            format!("{}\n", Value::Object(file)).as_bytes(),
            0o600,
            &Temp::Pid,
        )
        .map_err(|e| format!("{CURSOR} not written: {e}"))
    }
}

/// The newest change time the tickets delta delivered, its items and its
/// notes alike, in seconds; None when it brought nothing with a time.
fn newest_tickets(delta: &TicketDelta) -> Option<i64> {
    let items = delta.tickets.iter().map(|c| c.digest.updated);
    let notes = delta
        .notes
        .iter()
        .map(|(_, c)| c.edited.unwrap_or(c.created));
    items.chain(notes).max().map(|a| a.secs())
}

/// The same for the blueprints delta: a blueprint carries only its close
/// as a time, its comments carry theirs.
fn newest_blueprints(delta: &BlueprintDelta) -> Option<i64> {
    let items = delta.blueprints.iter().filter_map(|b| b.closed);
    let notes = delta
        .comments
        .iter()
        .map(|(_, c)| c.edited.unwrap_or(c.created));
    items.chain(notes).max().map(|a| a.secs())
}

/// The same for the changes delta: the change's own time, and the time of
/// each comment that came with it.
fn newest_changes(delta: &ChangeDelta) -> Option<i64> {
    let items = delta.changes.iter().map(|c| c.updated);
    let notes = delta
        .comments
        .iter()
        .map(|(_, c)| c.edited.unwrap_or(c.created));
    items.chain(notes).max().map(|a| a.secs())
}

fn read_file(dir: &Path, number: u64) -> Map<String, Value> {
    fs::read(dir.join(format!("{number}.json")))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn save_file(dir: &Path, number: u64, file: Map<String, Value>) -> Result<bool, String> {
    write_atomic(
        &dir.join(format!("{number}.json")),
        format!("{}\n", Value::Object(file)).as_bytes(),
        0o600,
        &Temp::Pid,
    )
    .map_err(|e| format!("#{number} not written: {e}"))?;
    Ok(true)
}

/// The words of the marks, as the site names them. Labels are for display;
/// what carries is the mark list, read through `mark_name` (Decided 130).
fn label_words(marks: &[Mark], site: &dyn Site) -> Vec<String> {
    marks.iter().map(|m| site.mark_name(m)).collect()
}

fn cut(text: &str, max: usize) -> Value {
    json!(text.chars().take(max).collect::<String>())
}

fn iso(at: &At) -> Value {
    json!(time::iso(at.secs()))
}

fn login(author: Option<&Account>) -> Value {
    author.map_or(Value::Null, |a| json!(a.login.as_str()))
}

/// The item's page: the site's own if the read gave one, its link else.
fn page(url: Option<&WebLink>, link: &WebLink) -> String {
    url.map_or_else(|| link.as_str(), |u| u.as_str())
        .to_string()
}

/// Fold new comments into the file's list, by author and time: a comment
/// written twice arrives once, an edit of one replaces it. `commentsTotal`
/// is the list's own length: counted here, in the file.
fn fold_comments(file: &mut Map<String, Value>, news: impl IntoIterator<Item = Value>) {
    let mut list: Vec<Value> = file
        .get("comments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for c in news {
        let same = |e: &Value| {
            e.get("author") == c.get("author") && e.get("createdAt") == c.get("createdAt")
        };
        match list.iter().position(same) {
            Some(i) => list[i] = c,
            None => list.push(c),
        }
    }
    file.insert("commentsTotal".into(), json!(list.len()));
    file.insert("comments".into(), Value::Array(list));
}

fn comment_value(c: &Comment) -> Value {
    json!({"author": login(c.author.as_ref()), "createdAt": iso(&c.created),
        "body": cut(&c.body, COMMENT_MAX)})
}

/// The file of one ticket, rewritten from its change. The comments the file
/// holds stay, and the notes of this delta are folded in.
fn write_issue(
    dir: &Path,
    change: &TicketChange,
    now: &str,
    site: &dyn Site,
) -> Result<usize, String> {
    let TicketKey::Number(number) = change.digest.key else {
        return Ok(0);
    };
    let number = number.get();
    let d = &change.digest;
    let mut file = read_file(dir, number);
    file.insert("api".into(), json!(1));
    file.insert("kind".into(), json!("issue"));
    file.insert("number".into(), json!(number));
    file.insert("title".into(), json!(d.title));
    file.insert("url".into(), json!(page(d.url.as_ref(), &d.link)));
    file.insert("createdAt".into(), iso(&d.created));
    file.insert("updatedAt".into(), iso(&d.updated));
    match &d.state {
        TicketState::Open => {
            file.insert("state".into(), json!("open"));
            file.remove("stateReason");
            file.remove("closedAt");
        }
        TicketState::Closed(reason) => {
            file.insert("state".into(), json!("closed"));
            file.insert(
                "stateReason".into(),
                json!(match reason {
                    CloseReason::Done => "completed",
                    CloseReason::NotPlanned => "not_planned",
                    CloseReason::Duplicate(_) => "duplicate",
                }),
            );
            if let Some(at) = change.closed {
                file.insert("closedAt".into(), iso(&at));
            } else {
                file.remove("closedAt");
            }
        }
    }
    file.insert("author".into(), login(d.author.as_ref()));
    file.insert("body".into(), cut(&change.text, BODY_MAX));
    file.insert(
        "labels".into(),
        Value::Array(
            label_words(&d.marks, site)
                .into_iter()
                .map(|w| json!(w))
                .collect(),
        ),
    );
    if let Some(Ref::Here(TicketKey::Number(p))) = &d.parent {
        file.insert("parent".into(), json!(p.get()));
    } else {
        file.remove("parent");
    }
    let subs: Vec<Value> = change
        .parts
        .iter()
        .filter_map(|p| {
            let Ref::Here(TicketKey::Number(n)) = p.key else {
                return None;
            };
            Some(json!({"number": n.get(),
                "title": p.title.as_deref().map_or(Value::Null, |t| cut(t, SUBJECT_MAX)),
                "state": if p.open { json!("open") } else { json!("closed") }}))
        })
        .collect();
    file.insert("subIssues".into(), Value::Array(subs));
    fold_comments(&mut file, std::iter::empty());
    file.insert("readAt".into(), json!(now));
    save_file(dir, number, file).map(|_| 1)
}

/// The file of one change, rewritten from its digest.
fn write_change(
    dir: &Path,
    digest: &ChangeDigest,
    now: &str,
    site: &dyn Site,
) -> Result<usize, String> {
    let number = digest.no.get();
    let mut file = read_file(dir, number);
    file.insert("api".into(), json!(1));
    file.insert("kind".into(), json!("pull"));
    file.insert("number".into(), json!(number));
    file.insert("title".into(), json!(digest.title));
    file.insert("url".into(), json!(page(None, &digest.link)));
    file.insert("createdAt".into(), iso(&digest.created));
    file.insert("updatedAt".into(), iso(&digest.updated));
    match &digest.state {
        ChangeState::Open => {
            file.insert("state".into(), json!("open"));
            file.remove("closedAt");
            file.remove("mergedAt");
            file.insert("mergeCommit".into(), Value::Null);
        }
        ChangeState::Merged { at, commit, .. } => {
            file.insert("state".into(), json!("merged"));
            file.insert("mergedAt".into(), iso(at));
            file.remove("closedAt");
            file.insert(
                "mergeCommit".into(),
                commit.as_ref().map_or(Value::Null, |c| json!(c.as_str())),
            );
        }
        ChangeState::Closed { at } => {
            file.insert("state".into(), json!("closed"));
            file.insert("closedAt".into(), iso(at));
            file.remove("mergedAt");
            file.insert("mergeCommit".into(), Value::Null);
        }
    }
    file.insert("author".into(), login(digest.author.as_ref()));
    file.insert(
        "body".into(),
        digest
            .body
            .as_deref()
            .map_or(Value::Null, |b| cut(b, BODY_MAX)),
    );
    file.insert(
        "labels".into(),
        Value::Array(
            label_words(&digest.marks, site)
                .into_iter()
                .map(|w| json!(w))
                .collect(),
        ),
    );
    file.insert(
        "closes".into(),
        Value::Array(
            digest
                .closes
                .iter()
                .filter_map(|c| match c {
                    Ref::Here(no) => Some(json!(no.get())),
                    Ref::Elsewhere { .. } => None,
                })
                .collect(),
        ),
    );
    fold_comments(&mut file, std::iter::empty());
    file.insert("readAt".into(), json!(now));
    save_file(dir, number, file).map(|_| 1)
}

/// The file of one blueprint: its title, text and state, kept apart from
/// what the ticket's own read wrote into the same file.
fn write_blueprint(dir: &Path, change: &BlueprintChange, now: &str) -> Result<usize, String> {
    let number = change.no.get();
    let mut file = read_file(dir, number);
    file.insert("api".into(), json!(1));
    file.entry("kind".to_string())
        .or_insert_with(|| json!("issue"));
    file.entry("number".to_string())
        .or_insert_with(|| json!(number));
    file.insert("title".into(), json!(change.title));
    file.insert("body".into(), cut(&change.body, BODY_MAX));
    file.insert(
        "state".into(),
        json!(if change.open { "open" } else { "closed" }),
    );
    if let Some(at) = change.closed {
        file.insert("closedAt".into(), iso(&at));
    } else {
        file.remove("closedAt");
    }
    fold_comments(&mut file, std::iter::empty());
    file.insert("readAt".into(), json!(now));
    save_file(dir, number, file).map(|_| 1)
}

/// One comment into its item's file, which is made if it is not there yet:
/// a note can arrive before the item's own change has been read.
fn put_note(
    dir: &Path,
    number: u64,
    comment: &Comment,
    now: &str,
    kind: &str,
) -> Result<usize, String> {
    let mut file = read_file(dir, number);
    if file.is_empty() {
        file.insert("api".into(), json!(1));
        file.insert("kind".into(), json!(kind));
        file.insert("number".into(), json!(number));
    }
    fold_comments(&mut file, std::iter::once(comment_value(comment)));
    file.insert("readAt".into(), json!(now));
    save_file(dir, number, file).map(|_| 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{At, CommitId};

    const REPO: &str = "acme/widget";
    const NOW: &str = "2026-11-21T12:00:00Z";

    /// A world with one closed issue with a part and a note, one open
    /// blueprint, and one merged change that closes it.
    fn seeded() -> World {
        World::new()
            .named(REPO)
            .ticket(5, |t| {
                t.title("Issue 5")
                    .text("Why: because.")
                    .author("alice")
                    .mark(Mark::Epic)
                    .closed(CloseReason::Done)
                    .part(TicketKey::Number(std::num::NonZeroU64::new(9).unwrap()))
                    .note(1, "bob", At::new(1_000_000), "Agreed.")
            })
            .ticket(9, |t| t.title("Part"))
            .blueprint(3, |b| {
                b.title("The plan")
                    .body("Do it.")
                    .comment("carol", "Noted.")
            })
            .change(8, "fix/a", |c| {
                c.title("A change")
                    .body("Closes #7")
                    .author("bot")
                    .closes(3)
                    .state(ChangeState::Merged {
                        at: At::new(1_000_000),
                        by: None,
                        commit: Some(CommitId::new("abc1234").unwrap()),
                    })
            })
    }

    fn run_fake(dir: &Path, world: &World) -> Result<usize, String> {
        run(dir, &mut FakeSite::new(world), NOW)
    }

    fn read(dir: &Path, n: impl std::fmt::Display) -> Value {
        serde_json::from_slice(&fs::read(dir.join(format!("{n}.json"))).unwrap()).unwrap()
    }

    #[test]
    fn the_three_deltas_write_their_files_and_one_cursor() {
        let d = TestDir::new("tickets-write");
        let w = seeded();
        run_fake(&d, &w).unwrap();
        let i = read(&d, 5);
        assert_eq!(i["kind"], "issue");
        assert_eq!(i["state"], "closed");
        assert_eq!(i["stateReason"], "completed");
        assert_eq!(i["labels"], json!(["mark:epic"]));
        assert_eq!(i["author"], "alice");
        assert_eq!(i["body"], "Why: because.");
        assert_eq!(
            i["subIssues"],
            json!([{"number": 9, "title": "Part", "state": "open"}])
        );
        assert_eq!(i["comments"][0]["author"], "bob");
        assert_eq!(i["comments"][0]["body"], "Agreed.");
        assert_eq!(i["commentsTotal"], 1);
        let b = read(&d, 3);
        assert_eq!(b["kind"], "issue");
        assert_eq!(b["title"], "The plan");
        assert_eq!(b["state"], "open");
        assert_eq!(b["comments"][0]["author"], "carol");
        assert_eq!(b["commentsTotal"], 1);
        let p = read(&d, 8);
        assert_eq!(p["kind"], "pull");
        assert_eq!(p["state"], "merged");
        assert_eq!(p["mergeCommit"], "abc1234");
        assert_eq!(p["mergedAt"], "1970-01-12T13:46:40Z");
        assert_eq!(p["closes"], json!([3]));
        assert_eq!(p["author"], "bot");
        let c: Value = serde_json::from_slice(&fs::read(d.join(CURSOR)).unwrap()).unwrap();
        assert!(c.get("tickets").is_some() && c.get("blueprints").is_some());
        assert!(c.get("changes").is_some());
        assert_eq!(c["read"], NOW);
    }

    // The readers ask the ports and not the provider: the fake answers with
    // no site settled and no gh run, and what it answers arrives intact.
    #[test]
    fn what_the_fake_answers_arrives_at_the_file_intact() {
        let d = TestDir::new("tickets-intact");
        let w = seeded();
        run_fake(&d, &w).unwrap();
        let i = read(&d, 5);
        assert_eq!(i["title"], "Issue 5");
        assert!(i["url"].as_str().unwrap().starts_with("http"));
        assert_eq!(i["createdAt"], i["updatedAt"]);
        let p = read(&d, 8);
        assert_eq!(p["title"], "A change");
        assert_eq!(p["body"], "Closes #7");
    }

    #[test]
    fn the_next_run_reads_only_what_changed_since_each_cursor() {
        let d = TestDir::new("tickets-since");
        let w = seeded();
        run_fake(&d, &w).unwrap();
        // Nothing changed past the cursors: the second run writes nothing.
        assert_eq!(run_fake(&d, &w).unwrap(), 0);
    }

    // A whole run sets since to the newest change time its three reads
    // delivered, items and notes alike: the note at 2_000_000 is the
    // newest word of the run, so it is the run's answer.
    #[test]
    fn a_whole_run_sets_since_to_the_newest_time_it_delivered() {
        let d = TestDir::new("tickets-since-set");
        let w = seeded().ticket(9, |t| {
            t.title("Part").note(7, "eve", At::new(2_000_000), "Later.")
        });
        run_fake(&d, &w).unwrap();
        let c: Value = serde_json::from_slice(&fs::read(d.join(CURSOR)).unwrap()).unwrap();
        assert_eq!(c["since"], time::iso(2_000_000));
    }

    // A read the bound cut is surely read only up to its newest delivered
    // change, and since goes to the oldest of the cut reads' newest. The
    // two hundred and one tickets cut their read at 1_000_000 and the
    // mirrored blueprint read with the note at 3_000_000; the one change,
    // newer than both at 5_000_000, comes through whole. Only up to the
    // oldest cut newest is everything surely read, so since goes there
    // and the newer times wait for the run after.
    #[test]
    fn one_read_cut_lowers_since_to_the_oldest_cut_newest() {
        let d = TestDir::new("tickets-since-cut");
        let mut w = World::new().named(REPO);
        for n in 1..=201 {
            w = if n == 1 {
                w.ticket(n, |t| {
                    t.title("One").note(7, "eve", At::new(3_000_000), "Late.")
                })
            } else {
                w.ticket(n, |t| t.title("Item"))
            };
        }
        w.set_now(At::new(5_000_000));
        let w = w.change(500, "fix/a", |c| c.title("Newer"));
        run_fake(&d, &w).unwrap();
        let c: Value = serde_json::from_slice(&fs::read(d.join(CURSOR)).unwrap()).unwrap();
        assert_eq!(
            c["since"],
            time::iso(1_000_000),
            "not the 3_000_000 of the other cut read, nor the 5_000_000 of the whole change read"
        );
    }

    // A plans read cut past the bound with open blueprints alone carries
    // no time, for a blueprint has one only when it closed; a newer ticket
    // in the same run must not lift since over the read it cannot bound.
    #[test]
    fn the_blueprints_read_cut_with_open_items_alone_leaves_since_as_it_was() {
        let d = TestDir::new("tickets-since-open-plans");
        let mut w = World::split().named(REPO).ticket(5, |t| t.title("Issue"));
        run_fake(&d, &w).unwrap();
        w.set_now(At::new(2_000_000));
        w = w.ticket(6, |t| t.title("Newer"));
        for n in 101..=301 {
            w = w.blueprint(n, |b| b.title("Plan"));
        }
        run_fake(&d, &w).unwrap();
        let c: Value = serde_json::from_slice(&fs::read(d.join(CURSOR)).unwrap()).unwrap();
        assert_eq!(c["since"], time::iso(1_000_000));
    }

    // A run with nothing new keeps since: no read delivered a time, so
    // the whole run before it still says how far the reads have come.
    #[test]
    fn a_run_with_nothing_new_keeps_since() {
        let d = TestDir::new("tickets-since-keep");
        run_fake(&d, &seeded()).unwrap();
        run_fake(&d, &seeded()).unwrap();
        let c: Value = serde_json::from_slice(&fs::read(d.join(CURSOR)).unwrap()).unwrap();
        assert_eq!(c["since"], time::iso(1_000_000));
    }

    // A read that fails leaves since where the whole run before left it.
    #[test]
    fn a_failed_read_leaves_since_where_it_was() {
        let d = TestDir::new("tickets-since-fail");
        run_fake(&d, &seeded()).unwrap();
        let before = read(&d, ".cursor");
        let w = seeded();
        let mut faults = tehas_ports::fake::Faulty::new(FakeSite::new(&w)).on(
            tehas_ports::fake::Op::CodeHost(tehas_ports::fake::CodeHostOp::Delta),
            tehas_ports::fake::Fault::Server { applied: false },
        );
        assert!(
            run(&d, &mut faults, NOW).is_err(),
            "the failed read fails the run"
        );
        for key in ["since", "read", "changes"] {
            assert_eq!(read(&d, ".cursor")[key], before[key], "{key}");
        }
    }

    /// Whether the read of the tickets wrote the item's file: the blueprints
    /// of this world are the same items, and their read writes no labels.
    fn by_tickets(dir: &Path, n: u64) -> bool {
        dir.join(format!("{n}.json")).exists() && read(dir, n).get("labels").is_some()
    }

    /// The read each key of the cursor file stands for.
    fn reads() -> [(&'static str, tehas_ports::fake::Op); 3] {
        use tehas_ports::fake::{BlueprintsOp, CodeHostOp, Op, TicketsOp};
        [
            ("tickets", Op::Tickets(TicketsOp::Delta)),
            ("blueprints", Op::Blueprints(BlueprintsOp::Delta)),
            ("changes", Op::CodeHost(CodeHostOp::Delta)),
        ]
    }

    /// A run at `now` in which `op` alone does not come through.
    fn run_without_at(
        dir: &Path,
        world: &World,
        op: tehas_ports::fake::Op,
        now: &str,
    ) -> Result<usize, String> {
        let mut site = tehas_ports::fake::Faulty::new(FakeSite::new(world))
            .on(op, tehas_ports::fake::Fault::TooLarge);
        run(dir, &mut site, now)
    }

    fn run_without(dir: &Path, world: &World, op: tehas_ports::fake::Op) -> Result<usize, String> {
        run_without_at(dir, world, op, NOW)
    }

    /// An issue, a plan and a change.
    fn one_of_each() -> World {
        World::new()
            .named(REPO)
            .ticket(5, |t| t.title("Issue"))
            .blueprint(3, |b| b.title("Plan"))
            .change(8, "fix/a", |c| c.title("Change"))
    }

    #[test]
    fn what_comes_after_two_hundred_is_read_while_the_changes_fail() {
        let d = TestDir::new("tickets-201");
        let mut w = World::new().named(REPO);
        for n in 1..=201 {
            w = w.ticket(n, |t| t.title("Item"));
        }
        let changes = reads()[2].1;
        assert!(run_without(&d, &w, changes).is_err());
        assert!(by_tickets(&d, 200) && !by_tickets(&d, 201));
        assert!(run_without(&d, &w, changes).is_err());
        assert!(by_tickets(&d, 201), "the 201st never comes");
    }

    #[test]
    fn a_list_that_fails_holds_up_itself_alone() {
        for (list, op) in reads() {
            let d = TestDir::new(&format!("tickets-alone-{list}"));
            let w = one_of_each();
            let why = run_without(&d, &w, op).unwrap_err();
            assert!(why.starts_with(&format!("{list}: ")), "{why}");
            assert_eq!(why.matches(": ").count(), 1, "{list} alone: {why}");
            assert_eq!(by_tickets(&d, 5), list != "tickets", "{list} fails");
            assert!(d.join("5.json").exists(), "{list} fails");
            assert_eq!(d.join("8.json").exists(), list != "changes", "{list} fails");
            for (other, _) in reads() {
                let came = other != list;
                let c = read(&d, ".cursor");
                assert_eq!(c.get(other).is_some(), came, "{list} fails: {other} in {c}");
                assert!(c.get("read").is_none(), "no run was whole: {c}");
            }
            assert!(run_fake(&d, &w).is_ok());
            let healed = read(&d, ".cursor");
            assert!(healed.get("failing").is_none(), "{healed}");
            assert_eq!(healed["read"], NOW);
            assert!(by_tickets(&d, 5) && read(&d, 8)["title"] == "Change");
        }
    }

    // `since` is what the ticket tools answer as readUpTo.
    #[test]
    fn since_never_passes_the_list_that_fails() {
        for (list, op) in reads() {
            let d = TestDir::new(&format!("tickets-honest-{list}"));
            let w = one_of_each();
            run_fake(&d, &w).unwrap();
            let old = time::iso(1_000_000);
            assert_eq!(read(&d, ".cursor")["since"], old);
            w.set_now(At::new(2_000_000));
            let w = w
                .ticket(6, |t| t.title("Later"))
                .change(9, "fix/b", |c| c.title("Later"));
            for _ in 0..2 {
                assert!(run_without(&d, &w, op).is_err());
                let c = read(&d, ".cursor");
                assert_eq!(c["since"], old, "{list} fails: {c}");
                assert_eq!(c["read"], NOW, "the last whole run: {c}");
            }
            // The others went on: nothing of theirs is read twice.
            let came = run_fake(&d, &w).unwrap();
            assert_eq!(came, 1, "{list}");
            let c = read(&d, ".cursor");
            assert_eq!(c["since"], time::iso(2_000_000), "{list} came: {c}");
            assert_eq!(c.as_object().unwrap().len(), 5, "as 2.2 writes it: {c}");
        }
    }

    #[test]
    fn a_list_that_never_came_through_leaves_no_since() {
        for (list, op) in reads() {
            let d = TestDir::new(&format!("tickets-never-{list}"));
            for _ in 0..2 {
                assert!(run_without(&d, &one_of_each(), op).is_err());
                let c = read(&d, ".cursor");
                assert!(c.get("since").is_none(), "{list} never came: {c}");
            }
        }
    }

    /// A run at NOW that may ask each list once: a second ask fails.
    fn run_once(dir: &Path, world: &World) -> Result<usize, String> {
        let site = tehas_ports::fake::Faulty::new(FakeSite::new(world));
        let mut site = reads().into_iter().fold(site, |site, (_, op)| {
            site.on(op, tehas_ports::fake::Fault::TooLarge).after(1)
        });
        let ran = run(dir, &mut site, NOW);
        for (list, op) in reads() {
            assert_eq!(site.calls(op), 1, "{list}");
        }
        ran
    }

    // The site holds a change back for a later read: it says `more`, gives
    // none and the cursor it was asked with. The list is asked once a run,
    // that is no failure, and `since` does not pass the change that waits.
    #[test]
    fn a_change_held_back_waits_for_the_next_run() {
        let d = TestDir::new("tickets-held");
        let w = one_of_each();
        run_fake(&d, &w).unwrap();
        let before = read(&d, ".cursor");
        w.hold_changes();
        w.set_now(At::new(2_000_000));
        let mut w = w.change(9, "fix/b", |c| c.title("Held"));
        for newer in [false, true] {
            if newer {
                w.set_now(At::new(3_000_000));
                w = w.ticket(6, |t| t.title("Newer"));
            }
            for again in [false, true] {
                let written = run_once(&d, &w).unwrap();
                assert_eq!(written > 0, newer && !again, "{newer} {again}");
                let c = read(&d, ".cursor");
                assert_eq!(c["changes"], before["changes"], "{c}");
                assert_eq!(c["since"], time::iso(1_000_000), "{c}");
                assert!(c.get("failing").is_none(), "no failure: {c}");
                assert!(!d.join("9.json").exists());
            }
        }
        w.give_changes();
        run_once(&d, &w).unwrap();
        assert_eq!(read(&d, 9)["title"], "Held");
        assert_eq!(read(&d, ".cursor")["since"], time::iso(3_000_000));
    }

    // Some changes are given and a later one is held back: `since` goes to
    // the newest one given, though the issues bring a newer time.
    #[test]
    fn since_stops_before_a_change_held_back_behind_others() {
        let d = TestDir::new("tickets-held-mixed");
        let w = one_of_each();
        run_fake(&d, &w).unwrap();
        w.set_now(At::new(2_000_000));
        let w = w.change(9, "fix/b", |c| c.title("Given"));
        w.hold_changes();
        w.set_now(At::new(3_000_000));
        let w = w.change(10, "fix/c", |c| c.title("Held"));
        w.set_now(At::new(4_000_000));
        let w = w.ticket(6, |t| t.title("Newer"));
        for _ in 0..2 {
            run_once(&d, &w).unwrap();
            assert_eq!(read(&d, 9)["title"], "Given");
            assert!(!d.join("10.json").exists());
            let c = read(&d, ".cursor");
            assert_eq!(c["since"], time::iso(2_000_000), "{c}");
            assert!(c.get("failing").is_none(), "no failure: {c}");
        }
        w.give_changes();
        run_once(&d, &w).unwrap();
        assert_eq!(read(&d, 10)["title"], "Held");
        assert_eq!(read(&d, ".cursor")["since"], time::iso(4_000_000));
    }

    // The list goes on past a change: the later one is copied and `since`
    // goes to it, while the one passed waits. Its file comes with a later
    // run, one ask of each list a run.
    #[test]
    fn a_change_the_list_goes_past_comes_with_a_later_run() {
        let d = TestDir::new("tickets-late");
        let w = one_of_each();
        run_fake(&d, &w).unwrap();
        w.give_change_late(9, 2);
        w.set_now(At::new(2_000_000));
        let w = w.change(9, "fix/b", |c| c.title("Late"));
        w.set_now(At::new(3_000_000));
        let w = w.change(10, "fix/c", |c| c.title("Given"));
        for _ in 0..2 {
            run_once(&d, &w).unwrap();
            assert_eq!(read(&d, 10)["title"], "Given");
            assert!(!d.join("9.json").exists());
            let c = read(&d, ".cursor");
            assert_eq!(c["since"], time::iso(3_000_000), "{c}");
            assert!(c.get("failing").is_none(), "no failure: {c}");
        }
        run_once(&d, &w).unwrap();
        assert_eq!(read(&d, 9)["title"], "Late");
        assert_eq!(read(&d, ".cursor")["since"], time::iso(3_000_000));
    }

    // A cursor of 1024 bytes is kept and handed back whole: this world
    // refuses one that lost a byte.
    #[test]
    fn a_long_cursor_goes_to_the_file_and_back_whole() {
        let d = TestDir::new("tickets-long-cursor");
        let w = one_of_each();
        w.long_cursors(1024);
        run_fake(&d, &w).unwrap();
        let c = read(&d, ".cursor");
        for (list, _) in reads() {
            assert_eq!(c[list].as_str().unwrap().len(), 1024, "{list}");
        }
        assert_eq!(run_fake(&d, &w), Ok(0), "each goes on from its place");
        let w = w.change(9, "fix/b", |c| c.title("Later"));
        run_fake(&d, &w).unwrap();
        assert_eq!(read(&d, 9)["title"], "Later");
    }

    // A list the bound cut and another that fails: `since` waits for both.
    #[test]
    fn since_waits_for_a_cut_list_beside_a_failing_one() {
        let d = TestDir::new("tickets-cut-and-fail");
        let mut w = one_of_each();
        run_fake(&d, &w).unwrap();
        w.set_now(At::new(2_000_000));
        for n in 101..=501 {
            w = w.ticket(n, |t| t.title("Item"));
        }
        w.set_now(At::new(3_000_000));
        let w = w.ticket(6, |t| t.title("Later"));
        assert!(run_without(&d, &w, reads()[2].1).is_err());
        assert_eq!(read(&d, ".cursor")["since"], time::iso(1_000_000));
        // The changes heal, the plans are cut once more: still not whole.
        run_fake(&d, &w).unwrap();
        assert_eq!(read(&d, ".cursor")["since"], time::iso(1_000_000));
        run_fake(&d, &w).unwrap();
        assert_eq!(read(&d, ".cursor")["since"], time::iso(3_000_000));
    }

    // The items go first, their cursor after them: a run that ends between
    // the two reads them again, and an item written twice is as it was.
    #[test]
    fn a_run_that_ends_before_the_cursor_is_written_loses_nothing() {
        let d = TestDir::new("tickets-crash");
        let w = seeded();
        run_fake(&d, &w).unwrap();
        let files = || [3, 5, 8, 9].map(|n| fs::read_to_string(d.join(format!("{n}.json"))).ok());
        let once = files();
        fs::remove_file(d.join(CURSOR)).unwrap();
        run_fake(&d, &w).unwrap();
        assert_eq!(files(), once, "written twice");

        // The disk refuses one item: its list's cursor waits for it.
        let d = TestDir::new("tickets-crash-item");
        fs::create_dir_all(d.join("8.json/in-the-way")).unwrap();
        let why = run_fake(&d, &w).unwrap_err();
        assert!(why.contains("#8 not written"), "{why}");
        let c = read(&d, ".cursor");
        assert!(c.get("changes").is_none(), "{c}");
        assert!(c.get("tickets").is_some(), "{c}");
        fs::remove_dir_all(d.join("8.json")).unwrap();
        run_fake(&d, &w).unwrap();
        assert_eq!(read(&d, 8)["title"], "A change");
    }

    // What this release writes while a list fails, read by the program of
    // 2.2: that program passes this law too. It goes on from the cursors it
    // finds, starts the list that has none over, and drops the keys it does
    // not know.
    #[test]
    fn a_file_with_a_failing_list_is_read_on() {
        let d = TestDir::new("tickets-way-back");
        let w = one_of_each();
        run_fake(&d, &w).unwrap();
        let whole = read(&d, ".cursor");
        for n in [5, 3, 8] {
            fs::remove_file(d.join(format!("{n}.json"))).unwrap();
        }
        let failing = json!({"tickets": whole["tickets"], "blueprints": whole["blueprints"],
            "since": whole["since"], "newest": time::iso(1_000_001),
            "reached": {"tickets": time::iso(1_000_001)},
            "failing": {"changes": {"since": NOW, "last": NOW, "runs": 3, "why": {"unread": "too-large"}}}});
        fs::write(d.join(CURSOR), failing.to_string()).unwrap();
        assert_eq!(run_fake(&d, &w).unwrap(), 1);
        assert_eq!(read(&d, 8)["title"], "Change");
        let c = read(&d, ".cursor");
        assert_eq!(c.as_object().unwrap().len(), 5, "{c}");
        assert_eq!(c["changes"], whole["changes"]);
    }

    // A mark that a whole run came after, or that no run has touched for an
    // hour, is of another time: 2.2 may have read well since. The streak
    // starts again, and does not say it failed all along.
    #[test]
    fn an_old_mark_starts_a_new_streak() {
        let d = TestDir::new("tickets-old-mark");
        let w = one_of_each();
        let changes = reads()[2].1;
        let tries = |c: &Value| {
            (
                c["failing"]["changes"]["since"].clone(),
                c["failing"]["changes"]["runs"].clone(),
            )
        };
        let (first, next) = ("2026-11-21T12:00:00Z", "2026-11-21T12:05:00Z");
        assert!(run_without_at(&d, &w, changes, first).is_err());
        assert!(run_without_at(&d, &w, changes, next).is_err());
        assert_eq!(tries(&read(&d, ".cursor")), (json!(first), json!(2)));
        let kept = read(&d, ".cursor");

        // Two days later: 2.2 ran between, failed itself and wrote nothing.
        let later = "2026-11-23T12:00:00Z";
        assert!(run_without_at(&d, &w, changes, later).is_err());
        assert_eq!(tries(&read(&d, ".cursor")), (json!(later), json!(1)));

        // A whole run stands in the file after the mark.
        let mut whole = kept.clone();
        whole["read"] = json!("2026-11-21T12:06:00Z");
        fs::write(d.join(CURSOR), whole.to_string()).unwrap();
        let soon = "2026-11-21T12:10:00Z";
        assert!(run_without_at(&d, &w, changes, soon).is_err());
        assert_eq!(tries(&read(&d, ".cursor")), (json!(soon), json!(1)));
    }

    // The poll ends a run that takes too long, in the middle of a read.
    #[test]
    fn a_run_that_is_ended_in_a_read_counts_as_its_failure() {
        let d = TestDir::new("tickets-ended");
        run_fake(&d, &one_of_each()).unwrap();
        for runs in 1..=2 {
            let mut asked = Vec::new();
            let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                each_read(&d, NOW, |read, from| {
                    asked.push(read.to_string());
                    assert!(read != "tickets", "the run is ended here");
                    Ok(Came {
                        next: from.unwrap().as_str().to_string(),
                        newest: None,
                        more: false,
                    })
                })
            }));
            assert!(ended.is_err());
            let c = read(&d, ".cursor");
            let mark = &c["failing"]["tickets"];
            let ended = u64::from(mark["trying"] == true);
            assert_eq!(mark["runs"].as_u64().unwrap() + ended, runs, "{c}");
            // The next run asks the others before the one that failed.
            assert_eq!(asked.len(), if runs == 1 { 1 } else { 3 }, "{asked:?}");
        }
    }

    // An outage marked all three; then the first two hang for good. The third
    // is well again, and is asked once each of them has had its try.
    #[test]
    fn a_healed_list_is_asked_soon_though_two_others_hang() {
        let d = TestDir::new("tickets-two-hang");
        let marks: Map<String, Value> = READS
            .iter()
            .map(|read| {
                let at = "2026-11-21T11:59:00Z";
                (
                    read.to_string(),
                    json!({"since": at, "last": at, "runs": 1}),
                )
            })
            .collect();
        fs::write(d.join(CURSOR), json!({"failing": marks}).to_string()).unwrap();
        let mut first = Vec::new();
        for now in [
            "2026-11-21T12:00:00Z",
            "2026-11-21T12:05:00Z",
            "2026-11-21T12:10:00Z",
        ] {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                each_read(&d, now, |read, _| {
                    first.push(read.to_string());
                    panic!("the run is ended here")
                })
            }));
        }
        assert_eq!(first, READS);
    }

    // What the health file reads while a try runs: the failures before it, and
    // the reason of the last one.
    #[test]
    fn a_try_that_runs_is_no_failure_yet_and_keeps_the_reason() {
        let d = TestDir::new("tickets-trying");
        let w = one_of_each();
        assert!(run_without(&d, &w, reads()[2].1).is_err());
        let failed = read(&d, ".cursor")["failing"]["changes"].clone();
        let mut during = Value::Null;
        let _ = each_read(&d, NOW, |list, _| {
            if list == "changes" {
                during = read(&d, ".cursor")["failing"]["changes"].clone();
            }
            Err(Outcome::SignedOut.into())
        });
        assert_eq!(during["runs"], 1, "{during}");
        assert_eq!(during["why"], failed["why"], "{during}");
        let after = read(&d, ".cursor")["failing"]["changes"].clone();
        assert_eq!(after["runs"], 2, "{after}");
        assert!(after.get("trying").is_none(), "{after}");
    }

    #[test]
    fn no_text_of_the_site_reaches_the_cursor_file() {
        let d = TestDir::new("tickets-secret");
        let secret = "ghp_plantedplantedplantedplanted0001";
        let w = one_of_each().change(9, "fix/b", |c| c.title(secret).body(secret));
        fs::create_dir_all(d.join("9.json/in-the-way")).unwrap();
        let mut faults = tehas_ports::fake::Faulty::new(FakeSite::new(&w))
            .on(reads()[0].1, tehas_ports::fake::Fault::Malformed);
        let why = run(&d, &mut faults, NOW).unwrap_err();
        let c = read(&d, ".cursor");
        assert_eq!(c["failing"].as_object().unwrap().len(), 2, "{c}");
        assert!(
            !c.to_string().contains("planted") && !why.contains("planted"),
            "{c} {why}"
        );
        let known =
            serde_json::to_value(tehas_ports::Outcome::Unread(tehas_ports::Unread::Malformed));
        assert_eq!(c["failing"]["tickets"]["why"], known.unwrap());
        assert_eq!(c["failing"]["changes"]["why"], "not-written");
    }

    // A ticket that is part of another keeps the parent the read names in
    // its file; the parent's own file holds none.
    #[test]
    fn a_ticket_file_carries_its_parent() {
        let d = TestDir::new("tickets-parent");
        run_fake(&d, &seeded()).unwrap();
        assert_eq!(read(&d, 9)["parent"], 5);
        assert!(
            read(&d, 5).get("parent").is_none(),
            "the parent holds none of its own"
        );
    }

    // A file of the old form starts over: its keys name no cursor, so the
    // next run reads every item again.
    #[test]
    fn a_cursor_of_the_old_form_starts_over() {
        let d = TestDir::new("tickets-old-cursor");
        fs::write(
            d.join(CURSOR),
            r#"{"since":"2026-11-01T00:00:00Z","read":"2026-11-02T00:00:00Z"}"#,
        )
        .unwrap();
        let w = seeded();
        run_fake(&d, &w).unwrap();
        assert!(d.join("5.json").exists(), "the reads started over");
        let c: Value = serde_json::from_slice(&fs::read(d.join(CURSOR)).unwrap()).unwrap();
        assert_eq!(
            c["since"], "2026-11-01T00:00:00Z",
            "the old file keeps its since: it is newer than anything this run read"
        );
    }

    // A comment is put in its item's file by its author and time: the same
    // one twice arrives once, an edit of it replaces it, and another author
    // at the same time is a second comment. commentsTotal is counted here.
    #[test]
    fn a_comment_goes_into_its_file_by_author_and_time() {
        let note = |author: &str, at: &str, body: &str| json!({"author": author, "createdAt": at, "body": body});
        let mut file = Map::new();
        fold_comments(&mut file, [note("bob", "t1", "First.")]);
        fold_comments(
            &mut file,
            [
                note("bob", "t1", "Edited."),
                note("eve", "t1", "Same time."),
            ],
        );
        assert_eq!(file["comments"].as_array().unwrap().len(), 2);
        assert_eq!(file["comments"][0]["body"], "Edited.");
        assert_eq!(file["comments"][1]["author"], "eve");
        assert_eq!(file["commentsTotal"], 2);
    }

    #[test]
    fn a_note_for_a_new_item_makes_its_file() {
        let d = TestDir::new("tickets-note-new");
        let mut comment = Comment::new(
            tehas_ports::CommentId::new("c1"),
            At::new(1_000_000),
            tehas_ports::Revision::new("r1"),
            WebLink::new("https://fake.test/acme/widget/t/42#discussion-r1").unwrap(),
        );
        comment.author = Some(Account::new(
            tehas_ports::Realm::Tickets,
            tehas_ports::Login::new("bob"),
            tehas_ports::AccountKind::Person,
        ));
        comment.body = "Agreed.".to_string();
        put_note(&d, 42, &comment, NOW, "issue").unwrap();
        assert_eq!(read(&d, 42)["comments"][0]["body"], "Agreed.");
        assert_eq!(read(&d, 42)["comments"][0]["author"], "bob");
        assert_eq!(read(&d, 42)["commentsTotal"], 1);
        assert_eq!(read(&d, 42)["kind"], "issue");
    }

    #[test]
    fn a_failed_read_keeps_what_was_written() {
        let d = TestDir::new("tickets-fail");
        let w = seeded();
        let mut faults = tehas_ports::fake::Faulty::new(FakeSite::new(&w)).on(
            tehas_ports::fake::Op::CodeHost(tehas_ports::fake::CodeHostOp::Delta),
            tehas_ports::fake::Fault::Server { applied: false },
        );
        let r = run(&d, &mut faults, NOW);
        assert!(r.is_err(), "the change read fails the run");
        assert!(d.join("5.json").exists(), "the ticket read stays written");
    }

    // tehas's own output: its bytes are pinned, so the move of the reads
    // behind them changed them only where the ports say differently, and
    // hold to them from here.
    #[test]
    fn the_files_keep_their_bytes() {
        let d = TestDir::new("tickets-bytes");
        let w = seeded();
        run_fake(&d, &w).unwrap();
        let file = |name: &str| fs::read_to_string(d.join(name)).unwrap();
        assert_eq!(
            file("5.json"),
            include_str!("../tests/fixtures/tickets/5.json")
        );
        assert_eq!(
            file("3.json"),
            include_str!("../tests/fixtures/tickets/3.json")
        );
        assert_eq!(
            file("8.json"),
            include_str!("../tests/fixtures/tickets/8.json")
        );
        assert_eq!(
            file("9.json"),
            include_str!("../tests/fixtures/tickets/9.json")
        );
        assert_eq!(
            file(CURSOR),
            include_str!("../tests/fixtures/tickets/cursor.json")
        );
    }

    #[test]
    fn a_long_body_is_cut() {
        let d = TestDir::new("tickets-cut");
        let w = World::new()
            .named(REPO)
            .ticket(5, |t| t.text(&"x".repeat(BODY_MAX + 10)));
        run_fake(&d, &w).unwrap();
        assert_eq!(read(&d, 5)["body"].as_str().unwrap().len(), BODY_MAX);
    }

    #[test]
    fn usage_refuses_a_repository_that_is_not_owner_name() {
        assert_eq!(main(&w(&["nope", "dir"])), 64);
        assert_eq!(main(&w(&["only"])), 64);
    }

    fn w(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }
}
