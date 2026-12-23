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
//! `.cursor.json` holds each read's own cursor, `since`, how far the reads
//! have come as a whole, and `read`, the time of the last run that read all
//! three through; the ticket tools answer `since` as their `readUpTo`. A
//! file of the old form holds none of the read cursors, so the next run
//! starts over, keeping its `since` until a whole run is through. A read
//! that fails ends the run: what it wrote stays, and the cursors stay
//! behind, so the next run reads those items again.
//!
//! Exit: 0 read, or nothing new; 1 no site was settled, a read failed, or a
//! file could not be written; 64 usage.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tehas_core::file::{write_atomic, Temp};
use tehas_core::time;
use tehas_ports::{
    Account, Actor, At, BlueprintChange, BlueprintDelta, Bound, Caller, ChangeDelta, ChangeDigest,
    ChangeState, CloseReason, Comment, Cursor, Mark, Ref, Scope, Site, TicketChange, TicketDelta,
    TicketKey, TicketState, WebLink,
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
/// The keys of the cursor file: one cursor a read, and the run's time.
const KEYS: [&str; 3] = ["tickets", "blueprints", "changes"];

pub fn main(given: &[String]) -> u8 {
    let [repo, dir] = given else {
        eprintln!("usage: console tickets <owner/name> <dir>");
        return 64;
    };
    if repo.split_once('/').is_none() {
        eprintln!("console tickets: {repo} is not owner/name");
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

/// One run: the three deltas from their cursors, each item written as it
/// comes, the cursors moved once all three reads have come through. Returns
/// how many files were written. The repository the files describe is the one
/// the settled site serves, as in the wiring's `tickets_over`.
pub fn run(dir: &Path, site: &mut dyn Site, now: &str) -> Result<usize, String> {
    let (cursors, old_since) = load_cursors(dir);
    let bound = Bound::new(DELTA).expect("200 is not zero");
    let actor = Actor::Ours(Scope::Full);
    let caller = Caller::new("tickets");
    let mut written = 0;
    // The run's answer for `since`: the newest change time each read
    // delivered, and the newest of those of a read the bound cut.
    let mut cut: Vec<i64> = Vec::new();
    let mut newest: Option<i64> = None;

    let mut handle = site
        .tickets(&actor, caller)
        .map_err(|o| format!("tickets: {}", o.line()))?;
    let delta = handle
        .delta(
            cursors
                .get("tickets")
                .map(|c| Cursor::new(c.clone()))
                .as_ref(),
            bound,
        )
        .map_err(|o| format!("tickets: {}", o.line()))?;
    let mut next = BTreeMap::new();
    for change in &delta.tickets {
        written += write_issue(dir, change, now, site)?;
    }
    for (key, comment) in &delta.notes {
        // A keyed ticket names no file: its note waits for the delta of an
        // item the file system can hold.
        if let Some(number) = key_number(key) {
            written += put_note(dir, number, comment, now, "issue")?;
        }
    }
    mark(&mut cut, &mut newest, newest_tickets(&delta), delta.more);
    next.insert("tickets", delta.next.as_str().to_string());

    let mut handle = site
        .blueprints(&actor, caller)
        .map_err(|o| format!("blueprints: {}", o.line()))?;
    let delta = handle
        .delta(
            cursors
                .get("blueprints")
                .map(|c| Cursor::new(c.clone()))
                .as_ref(),
            bound,
        )
        .map_err(|o| format!("blueprints: {}", o.line()))?;
    for change in &delta.blueprints {
        written += write_blueprint(dir, change, now)?;
    }
    for (no, comment) in &delta.comments {
        written += put_note(dir, no.get(), comment, now, "issue")?;
    }
    mark(&mut cut, &mut newest, newest_blueprints(&delta), delta.more);
    next.insert("blueprints", delta.next.as_str().to_string());

    let mut handle = site
        .code_host(&actor, caller)
        .map_err(|o| format!("changes: {}", o.line()))?;
    let delta = handle
        .delta(
            cursors
                .get("changes")
                .map(|c| Cursor::new(c.clone()))
                .as_ref(),
            bound,
        )
        .map_err(|o| format!("changes: {}", o.line()))?;
    for digest in &delta.changes {
        written += write_change(dir, digest, now, site)?;
    }
    for (no, comment) in &delta.comments {
        written += put_note(dir, no.get(), comment, now, "pull")?;
    }
    mark(&mut cut, &mut newest, newest_changes(&delta), delta.more);
    next.insert("changes", delta.next.as_str().to_string());

    // `since`, which the ticket tools answer as `readUpTo`: how far the
    // reads have come as a whole. A run that read all three through says
    // the newest change time it delivered. A run with a read the bound cut
    // says the oldest of the cut reads' newest times, for only up to there
    // is everything surely read; the reads that came through whole wait
    // with their newer times for the run after; a read cut that delivered
    // no time holds the value outright. It never goes back behind
    // the old value, so an old file or a quiet run keeps what it had.
    let target = cut.iter().min().copied().or(newest);
    let since = match target {
        Some(i64::MIN) => old_since,
        Some(t) => match old_since.as_deref().and_then(time::from_iso) {
            Some(o) if o > t => old_since,
            _ => Some(time::iso(t)),
        },
        None => old_since,
    };

    let mut file = Map::new();
    for key in KEYS {
        if let Some(c) = next.get(key) {
            file.insert(key.into(), json!(c));
        }
    }
    if let Some(s) = &since {
        file.insert("since".into(), json!(s));
    }
    file.insert("read".into(), json!(now));
    write_atomic(
        &dir.join(CURSOR),
        format!("{}\n", Value::Object(file)).as_bytes(),
        0o600,
        &Temp::Pid,
    )
    .map_err(|e| format!("{CURSOR} not written: {e}"))?;
    Ok(written)
}

/// The number of a ticket whose key is one; a keyed ticket names no file.
fn key_number(key: &TicketKey) -> Option<u64> {
    match key {
        TicketKey::Number(n) => Some(n.get()),
        TicketKey::Key(_) => None,
    }
}

/// The cursors of the last whole run, and the `since` the file holds. A
/// file of the old form, or none, holds none of the read cursors: the
/// three reads start over, and the `since` it carries stays until a whole
/// run is through.
fn load_cursors(dir: &Path) -> (BTreeMap<String, String>, Option<String>) {
    let mut out = BTreeMap::new();
    let Ok(body) = fs::read(dir.join(CURSOR)) else {
        return (out, None);
    };
    let Some(Value::Object(file)) = serde_json::from_slice(&body).ok() else {
        return (out, None);
    };
    for key in KEYS {
        if let Some(c) = file.get(key).and_then(Value::as_str) {
            out.insert(key.to_string(), c.to_string());
        }
    }
    let since = file
        .get("since")
        .and_then(Value::as_str)
        .map(str::to_string);
    (out, since)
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

/// One read's answer into the run's: its newest delivered time joins the
/// newest of all, and of a read the bound cut it joins the cut list too,
/// whose oldest is as far as everything is surely read. A read cut that
/// delivered no time joins the cut list at the floor, for a blueprint
/// carries a time only when it closed and such a cut holds `since`.
fn mark(cut: &mut Vec<i64>, newest: &mut Option<i64>, at: Option<i64>, more: bool) {
    if more {
        cut.push(at.unwrap_or(i64::MIN));
    }
    if let Some(t) = at {
        *newest = Some(newest.map_or(t, |n| n.max(t)));
    }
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

    fn read(dir: &Path, n: u64) -> Value {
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

    // A read that fails ends the run before any cursor is written: since
    // stands where the whole run before it left it.
    #[test]
    fn a_failed_read_leaves_since_where_it_was() {
        let d = TestDir::new("tickets-since-fail");
        run_fake(&d, &seeded()).unwrap();
        let before = fs::read_to_string(d.join(CURSOR)).unwrap();
        let w = seeded();
        let mut faults = tehas_ports::fake::Faulty::new(FakeSite::new(&w)).on(
            tehas_ports::fake::Op::CodeHost(tehas_ports::fake::CodeHostOp::Delta),
            tehas_ports::fake::Fault::Server { applied: false },
        );
        assert!(
            run(&d, &mut faults, NOW).is_err(),
            "the failed read fails the run"
        );
        assert_eq!(
            fs::read_to_string(d.join(CURSOR)).unwrap(),
            before,
            "the failed run moves nothing"
        );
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
    fn a_failed_read_keeps_what_was_written_and_the_cursors_before_it() {
        let d = TestDir::new("tickets-fail");
        let w = seeded();
        let mut faults = tehas_ports::fake::Faulty::new(FakeSite::new(&w)).on(
            tehas_ports::fake::Op::CodeHost(tehas_ports::fake::CodeHostOp::Delta),
            tehas_ports::fake::Fault::Server { applied: false },
        );
        let r = run(&d, &mut faults, NOW);
        assert!(r.is_err(), "the change read fails the run");
        assert!(d.join("5.json").exists(), "the ticket read stays written");
        assert!(!d.join(CURSOR).exists(), "the cursors stay behind");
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
