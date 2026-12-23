//! The blueprint relay of a cycle. A cycle's token reads blueprints and
//! cannot write them (#1814), so a label or a `<!-- tehas: -->` marker the
//! bot writes is the host's own. The three blueprint writes a cycle's
//! agents make, open, edit and comment, go to the host instead: the
//! container's client (host/sandbox/tehas-ask) leaves a request in the
//! cycle's relay directory, and this makes it with the app's token when it
//! is one of them and carries a title, a body and a number only.
//!
//! The directory is `<workspace>.state/relay` on the host and
//! `/run/tehas/relay` in the container, which can write anything there, so
//! every request is read as hostile. A request holds one named file per
//! field, in the blueprints port's words:
//!   req.<pid>/op      `open`, `edit` or `comment`, no newline
//!   req.<pid>/no      the blueprint's number, 1 to 20 ASCII digits; none for open
//!   req.<pid>/title   UTF-8, at most 1 MiB
//!   req.<pid>/body    UTF-8, at most 1 MiB
//!   req.<pid>/project the project the asker means, when it names one
//!   req.<pid>/ready   made last, empty: the request is complete
//!   res.<pid>/out, err, rc, then done   the answer, written here
//! A name off that closed list refuses the request and names it. `<pid>` is
//! one to ten digits; any other name is left alone. Every file is
//! opened relative to a directory opened without following a link, with
//! O_NOFOLLOW, and read only when it is a regular file of at most 1 MiB, so a
//! link to a file of the host is never read. The answer directory is made
//! here, after whatever stood at its name is removed, and its files are made
//! with O_EXCL inside it, so nothing is written outside the directory.
//! The client waits 120 seconds for its answer, and an agent that got none may
//! file again, so every call of a request ends inside that wait, counted from
//! its `ready`. A request with too little of it left is refused unmade, and a
//! write whose end is not known is answered as that. A
//! request is read into an [`Ask`], tehas's own terms, and made through the
//! blueprints port's write handle the program's wiring gives, so no word of
//! the request reaches the site as an argument. The request is removed before
//! the write, so it is made once.
//!
//! Refused, with the reason in the answer and status 1, every message
//! beginning `tehas: the relay`: an op but the three, a name off the closed
//! list above, a number that is not one of 1 to 20 ASCII digits for edit
//! and comment or any number for open, a project that is not the cycle's
//! own, and every request when the cycle's project is not `<owner>/<name>`.
//! On a read-only instance the write is not made: the ask is answered as
//! the container's gh answers a refused write, with empty out, one line in
//! err and status 0. A title or body with a tehas marker in it is refused.
//! A marker is found after this
//! normalisation: at every `<!--`, the characters that follow for which
//! Unicode says white space are skipped, and the next six are compared with
//! `tehas:` without regard to ASCII case. So `<!--  TEHAS:` is one, wherever
//! it stands: in a code block or a quoted email too.
//!
//! A title and a body that pass go on masked as the console masks a log, with
//! the host's names given by `tehas work`, and with every `@` mention broken
//! by a zero-width space.
//!
//! Which issues: a comment goes only on the cycle's own issue or on one the
//! cycle created, through the relay or forge.sock, and an edit only on one it
//! created. An edit made with the app's token counts as the bot's, which the
//! dispatcher trusts, so a cycle may not rewrite an approved text. An issue counts as
//! created when the port answers the open with its number.
//! A second open of a title is refused while the first one's end is not
//! known, and goes through once that open is found or known not made.
//! A cycle has at most 50 writes made.
//!
//! The scope, the count, the opens whose end is not known and the issues
//! created are the cycle's one state, shared with its forge.sock
//! (`tehas_forge_supervise::rules::Rules`): the relay holds it from a
//! write's permit through its make, so the two roads keep one count and
//! one dedupe, and an issue one road opened may be edited through the
//! other. The 50 count every write of the cycle on both roads, a change's
//! writes through forge.sock among them. Its own [`Scope`] stands as the
//! parity reference of the shared rules (tests/forge_rules.rs).
//!
//! An edit is conditional, as the port's edit at a revision is: the issue is
//! read, then edited at that revision, and the edit is not made when another
//! account changed it in between. Its answer is then status 1 and one line
//! asking the agent to read the issue again.
//!
//! The relay runs no gh on any branch and asks no token of the host: the
//! operator's adapter serves the cycle's ports, and its site answers the
//! write handle.

use rustix::fs::{AtFlags, FileType, Mode, OFlags};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tehas_core::approval::used_mark_of;
use tehas_core::text::has_marker;
use tehas_forge_supervise::rules::{self, Rules, State, Why};
use tehas_ports::{
    AccountKind, At, BlueprintNo, BlueprintWrites, Body, Depth, Got, Lost, MarkerEdit,
    NewBlueprint, Outcome, Sent, WebLink, Within,
};

/// The most one field of a request may hold.
pub const MAX_BODY: u64 = 1 << 20;

/// The most writes one cycle has run.
const MAX_WRITES: usize = 50;

pub const MARKER: &str = "tehas: the relay refuses text with a tehas marker (<!-- tehas:)";

/// How long the client waits for its answer: host/sandbox/tehas-ask's default.
#[cfg(test)]
const CLIENT_WAIT: Duration = Duration::from_secs(120);

/// How long after its `ready` the calls of a request may run: the client's
/// wait less what a last call's word, the answer's files and the client's own
/// look take.
const ANSWER_BY: Duration = Duration::from_secs(110);

/// The least of that a write is begun with: the write and the look whether it
/// was made, each at the adapter host's bound of a call.
const LEAST: Duration = Duration::from_secs(60);

/// How old an open whose end is not known is before a search that does not
/// find it reads as not made: the index lags a fresh write.
const SETTLED_AFTER: Duration = Duration::from_secs(60);

// The relay's bounds are the shared rules' own: one count and one time on
// both roads.
const _: () = assert!(
    MAX_WRITES == rules::MAX_WRITES
        && LEAST.as_secs() == rules::LEAST as u64
        && ANSWER_BY.as_secs() == rules::ANSWER_BY as u64
        && SETTLED_AFTER.as_secs() == rules::SETTLED_AFTER as u64
);

/// How often the directory is read.
const POLL: Duration = Duration::from_millis(500);

/// How old an answer is when no one will read it: longer than its client,
/// tehas-ask, waits, 120 s. It is removed then.
const STALE: Duration = Duration::from_secs(300);

fn no(why: &str) -> String {
    format!("tehas: the relay {why}")
}

pub fn repo_shaped(repo: &str) -> bool {
    let ok = |w: &str| {
        !w.is_empty()
            && w.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    matches!(repo.split_once('/'), Some((o, n)) if ok(o) && ok(n))
}

/// A cycle's issue write, as the relay planned it: its title and body masked
/// and held to the relay's rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// `open`: a new blueprint.
    Open { title: String, body: String },
    /// `edit`: a title, a body, or both.
    Edit {
        no: BlueprintNo,
        title: Option<String>,
        body: Option<String>,
    },
    /// `comment`: one comment on a blueprint.
    Comment { no: BlueprintNo, body: String },
}

impl Ask {
    /// gh's word for it, for the log.
    fn verb(&self) -> &'static str {
        match self {
            Ask::Open { .. } => "create",
            Ask::Edit { .. } => "edit",
            Ask::Comment { .. } => "comment",
        }
    }

    /// The issue it writes to; None for a new one.
    fn no(&self) -> Option<BlueprintNo> {
        match self {
            Ask::Open { .. } => None,
            Ask::Edit { no, .. } | Ask::Comment { no, .. } => Some(*no),
        }
    }
}

/// A request as read from its directory: its fields, nothing decided yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields {
    /// `open`, `edit` or `comment`.
    pub op: String,
    /// The blueprint's number, 1 to 20 ASCII digits; none for an open.
    pub no: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    /// The project the asker means, when it names one.
    pub project: Option<String>,
}

/// The number every request that needs one takes, and none that does not.
const ONE_NUMBER: &str = "takes one number in digits, and none for open";

/// The write a request asks, or why it is refused. `project` is the cycle's
/// own.
pub fn plan(f: &Fields, project: &str) -> Result<Ask, String> {
    if !repo_shaped(project) {
        return Err(no(&format!(
            "has no project of the form <owner>/<name> ({project:?}): it runs nothing"
        )));
    }
    if !matches!(f.op.as_str(), "open" | "edit" | "comment") {
        return Err(no("asks an op of open, edit and comment only"));
    }
    let issue = match f.no.as_deref() {
        None if f.op == "open" => None,
        None => return Err(no(ONE_NUMBER)),
        Some(n)
            if f.op != "open"
                && (1..=20).contains(&n.len())
                && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            Some(
                n.parse()
                    .ok()
                    .and_then(BlueprintNo::new)
                    .ok_or_else(|| no(ONE_NUMBER))?,
            )
        }
        Some(_) => return Err(no(ONE_NUMBER)),
    };
    if let Some(given) = &f.project {
        if !given.eq_ignore_ascii_case(project) {
            return Err(no(&format!("writes to {project} only, not {given}")));
        }
    }
    let title = f.title.as_deref().map(posted);
    let body = f.body.as_deref().map(posted);
    // The checks read the text as it will be posted: the mask drops
    // characters, so the text as given is not what goes out.
    let texts = [title.as_deref(), body.as_deref()];
    if texts.into_iter().flatten().any(has_marker) {
        return Err(MARKER.to_string());
    }
    // Only the factory posts a used mark: one from a cycle, posted as the
    // bot, would read as the factory's and spend a person's approval.
    if texts
        .into_iter()
        .flatten()
        .any(|t| used_mark_of(t.trim_start()).is_some())
    {
        return Err(no("refuses text that reads as a used approval mark"));
    }
    match (f.op.as_str(), issue, title, body) {
        ("open", None, Some(title), Some(body)) => Ok(Ask::Open { title, body }),
        ("open", ..) => Err(no("needs a title and a body for open")),
        (_, None, ..) => Err(no(ONE_NUMBER)),
        ("comment", Some(no), None, Some(body)) => Ok(Ask::Comment { no, body }),
        ("comment", ..) => Err(no("takes a body and no title for comment")),
        (_, Some(_), None, None) => Err(no("needs a title or a body for edit")),
        (_, Some(no), title, body) => Ok(Ask::Edit { no, title, body }),
    }
}

/// A title or body as the host posts it: masked as the console masks a log,
/// and with every mention broken, so a cycle's text notifies nobody.
fn posted(text: &str) -> String {
    let masked = tehas_core::mask::mask(text);
    let mut out = String::with_capacity(masked.len());
    let mut chars = masked.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '@' && chars.peek().is_some_and(char::is_ascii_alphanumeric) {
            out.push('\u{200b}');
        }
    }
    out
}

/// Which issues a cycle's writes may touch, and how many it has run.
#[derive(Debug, Default)]
pub struct Scope {
    /// The cycle's own issue.
    pub own: u64,
    /// The issues it created through the relay.
    pub created: HashSet<u64>,
    /// The writes run so far.
    pub run: usize,
    /// The opens whose end is not known, by their posted title.
    pub unknown: HashMap<String, Unknown>,
}

/// An open whose end is not known: its posted body and when it was asked.
#[derive(Debug, Clone)]
pub struct Unknown {
    pub body: String,
    pub since: At,
}

impl Scope {
    pub fn new(own: u64) -> Scope {
        Scope {
            own,
            ..Scope::default()
        }
    }

    /// [`Scope::permits`], for the differential test of forge.sock's rules
    /// (tests/forge_rules.rs) alone.
    #[doc(hidden)]
    pub fn permits_seam(&self, ask: &Ask) -> Result<(), String> {
        self.permits(ask)
    }

    /// Whether `ask` may be made now, or why not.
    fn permits(&self, ask: &Ask) -> Result<(), String> {
        if self.run >= MAX_WRITES {
            return Err(spent());
        }
        let ours = |n: &BlueprintNo| self.created.contains(&n.get());
        match ask {
            Ask::Open { .. } => Ok(()),
            Ask::Comment { no: n, .. } if n.get() == self.own || ours(n) => Ok(()),
            Ask::Comment { .. } => Err(comment_scope(self.own)),
            Ask::Edit { no: n, .. } if ours(n) => Ok(()),
            Ask::Edit { .. } => Err(edit_scope()),
        }
    }
}

fn spent() -> String {
    no(&format!(
        "has run {MAX_WRITES} issue writes for this cycle, its limit"
    ))
}

fn comment_scope(own: u64) -> String {
    no(&format!(
        "comments only on this cycle's issue #{own} and on issues it created"
    ))
}

fn edit_scope() -> String {
    no("edits only issues this cycle created, never its own or another")
}

/// Its late line: the time of a request went while it waited.
fn late() -> String {
    no("did not run this: its time went while it waited. Nothing was written; ask again")
}

/// The op of `ask` as the shared rules read it.
fn op_of(ask: &Ask) -> rules::Op {
    match ask {
        Ask::Open { .. } => rules::Op::Open,
        Ask::Edit { no, .. } => rules::Op::Edit(no.get()),
        Ask::Comment { no, .. } => rules::Op::Comment(no.get()),
    }
}

/// The relay's own line for a refusal of the shared rules between the plan
/// and the make. The read-only answer is not a refusal, and never comes
/// here.
fn rule_line(why: Why, own: u64) -> String {
    match why {
        Why::Spent => spent(),
        Why::CommentScope => comment_scope(own),
        Why::EditScope => edit_scope(),
        Why::Late => late(),
        _ => no("could not run this: its scope refused it"),
    }
}

/// Makes a blueprints write handle whose requests end by the time given. The
/// program's wiring gives it, so the relay never names the adapter.
pub type Writes = Box<dyn Fn(At) -> Got<Box<dyn BlueprintWrites>> + Send + Sync>;

/// The program's wiring of [`Writes`]: the handle of repository `repo`, its
/// calls ending by `until`.
pub type WritesOf = fn(home: &Path, repo: &str, until: At) -> Got<Box<dyn BlueprintWrites>>;

/// The handles of `repo` that `of` makes, for the factory of `home`. A
/// handle that cannot be made is a write with no handle: its request is
/// answered with the reason.
pub fn writes_of(home: &Path, repo: &str, of: WritesOf) -> Writes {
    let (home, repo) = (home.to_path_buf(), repo.to_string());
    Box::new(move |until| of(&home, &repo, until))
}

/// What the relay runs: the handle its writes go through, and the cycle's
/// one state of its rules. The relay has no other side: it asks no token of
/// the host and runs no gh.
pub struct Via {
    pub writes: Writes,
    /// The cycle's rules, shared with its forge.sock. Whether the run writes
    /// nothing to the forge is theirs: the answer to the setting, taken once
    /// when the wiring stands up, so no case has to move the one name of the
    /// process the whole test process shares.
    pub rules: std::sync::Arc<Rules>,
}

impl Via {
    /// The Via of a run, over the program's wiring of the write handles and
    /// the cycle's rules.
    pub fn new(writes: Writes, rules: std::sync::Arc<Rules>) -> Via {
        Via { writes, rules }
    }
}

/// Serves the relay directory `dir` of the cycle for `repo` until `stop` is
/// set, then answers what is left with 1. The cycle's issue is its rules'.
pub fn serve_via(dir: &Path, repo: &str, stop: &AtomicBool, via: &Via) {
    while !stop.load(Ordering::SeqCst) {
        pass(dir, repo, via, stop);
        let until = Instant::now() + POLL;
        while Instant::now() < until && !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    answer_left(dir);
}

fn open_dir(dir: &Path) -> Option<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    rustix::fs::open(dir, flags, Mode::empty()).ok()
}

/// The process ids of the requests in `dir`, in order.
fn requests(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut pids: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_prefix("req.").map(String::from))
        .filter(|p| (1..=10).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    pids.sort();
    pids
}

/// One reading of the directory: every complete request answered, and
/// answers no one read removed. Once `stop` is set no further request is
/// run: the end answers what is left.
fn pass(dir: &Path, repo: &str, via: &Via, stop: &AtomicBool) {
    let Some(top) = open_dir(dir) else {
        return;
    };
    for pid in requests(dir) {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        if let Some(taken) = take(dir, &top, &pid) {
            write_request(dir, &top, &pid, taken, repo, via);
        }
    }
    remove_stale(dir, &top, STALE);
}

/// The answers in `dir` older than `age`: whoever asked has given up.
fn remove_stale(dir: &Path, top: &OwnedFd, age: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        if !name.starts_with("res.") {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|a| a > age));
        if old {
            remove_at(dir, top, &name);
        }
    }
}

/// `name` in `dir` removed: a directory with what is in it, anything else
/// unlinked, a link never followed.
fn remove_at(dir: &Path, top: &OwnedFd, name: &str) -> bool {
    match rustix::fs::statat(top, name, AtFlags::SYMLINK_NOFOLLOW) {
        Err(_) => true,
        // std's remove_dir_all removes a link it meets, never what it names.
        Ok(st) if FileType::from_raw_mode(st.st_mode) == FileType::Directory => {
            std::fs::remove_dir_all(dir.join(name)).is_ok()
        }
        Ok(_) => rustix::fs::unlinkat(top, name, AtFlags::empty()).is_ok(),
    }
}

/// Every complete request answered with 1, unread: the cycle has ended.
/// Safe beside a relay thread still running: a request is answered by
/// whichever of the two takes it first.
pub fn answer_left(dir: &Path) {
    let Some(top) = open_dir(dir) else {
        return;
    };
    for pid in requests(dir) {
        if take(dir, &top, &pid).is_some() {
            answer(
                dir,
                &top,
                &pid,
                "",
                &no("did not run this: the cycle ended"),
                1,
            );
        }
    }
}

/// A request read and removed: its fields, or why it is refused, and the time
/// its calls end by. None when it is not complete or could not be removed.
fn take(dir: &Path, top: &OwnedFd, pid: &str) -> Option<(Result<Fields, String>, At)> {
    let name = format!("req.{pid}");
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let Ok(req) = rustix::fs::openat(top, &name, flags, Mode::empty()) else {
        // A link or a file in place of the directory: never followed, removed.
        let _ = rustix::fs::unlinkat(top, &name, AtFlags::empty());
        return None;
    };
    match regular(&req, "ready", 0) {
        Ok(Some(_)) => {}
        _ => return None,
    }
    let until = ends_by(&req);
    let fields = read_fields(&req);
    drop(req);
    if std::fs::remove_dir_all(dir.join(&name)).is_err() {
        // Not run: it could be taken again.
        answer(dir, top, pid, "", &no("could not take the request"), 1);
        return None;
    }
    Some((fields, until))
}

/// The time the calls of the request in `req` end by, from its `ready`. The
/// container sets that file's time as it likes: one to come counts as now, so
/// no request is given more than `ANSWER_BY`.
fn ends_by(req: &OwnedFd) -> At {
    let now = tehas_core::time::now();
    let ready = rustix::fs::statat(req, "ready", AtFlags::SYMLINK_NOFOLLOW)
        .map_or(now, |st| st.st_mtime.min(now));
    At::new(ready.saturating_add(ANSWER_BY.as_secs() as i64))
}

/// The named files of a request, read under the size caps. A name off the
/// closed list is the refusal, and it names that name.
fn read_fields(req: &OwnedFd) -> Result<Fields, String> {
    if let Some(off) = stray_name(req)? {
        return Err(no(&format!(
            "takes the files op, no, title, body, project and ready only, not {off}"
        )));
    }
    let field = |name: &str| -> Result<Option<String>, String> {
        regular(req, name, MAX_BODY).and_then(|d| {
            d.map(|d| {
                String::from_utf8(d).map_err(|_| no(&format!("takes a {name} of UTF-8 text")))
            })
            .transpose()
        })
    };
    Ok(Fields {
        op: field("op")?.unwrap_or_default(),
        no: field("no")?,
        title: field("title")?,
        body: field("body")?,
        project: field("project")?,
    })
}

/// A name in the request directory that is off the closed list, if it holds
/// one. The listing reads the opened directory itself, never its name: a
/// name of the container's could otherwise stand for a directory of the host.
fn stray_name(req: &OwnedFd) -> Result<Option<String>, String> {
    let known = |name: &str| matches!(name, "op" | "no" | "title" | "body" | "project" | "ready");
    let mut buf = Vec::with_capacity(8192);
    loop {
        // RawDir does not grow its buffer: INVAL says the entry that did not
        // fit, and the new listing goes on where this one ended.
        let grow = {
            let mut iter = rustix::fs::RawDir::new(req, buf.spare_capacity_mut());
            let mut grow = false;
            while let Some(entry) = iter.next() {
                match entry {
                    Ok(e) => {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if name != "." && name != ".." && !known(&name) {
                            return Ok(Some(name));
                        }
                    }
                    Err(rustix::io::Errno::INVAL) => {
                        grow = true;
                        break;
                    }
                    Err(_) => return Err(no("could not read the request")),
                }
            }
            grow
        };
        if !grow {
            return Ok(None);
        }
        buf = Vec::with_capacity(buf.capacity() * 2);
    }
}

/// A blueprint write: planned, held to the cycle's scope, run and answered.
fn write_request(
    dir: &Path,
    top: &OwnedFd,
    pid: &str,
    (taken, until): (Result<Fields, String>, At),
    repo: &str,
    via: &Via,
) {
    let ran = taken.and_then(|f| answer_request(&f, until, repo, via));
    match ran {
        Ok((out, err, rc)) => answer(dir, top, pid, &out, &err, rc),
        Err(why) => {
            eprintln!("tehas relay: refused request {pid}: {}", why.escape_debug());
            answer(dir, top, pid, "", &why, 1);
        }
    }
}

/// One request of a cycle, planned, held to its scope and made: the output,
/// error stream and status gh's would have, or why it is refused. The
/// cycle's state is held from the permit through the make.
fn answer_request(
    fields: &Fields,
    until: At,
    project: &str,
    via: &Via,
) -> Result<(String, String, i32), String> {
    let ask = plan(fields, project)?;
    let mut state = via
        .rules
        .hold()
        .map_err(|_| no("did not run this: the cycle's count of writes is not known"))?;
    // The scope, the read-only run, the time, then the write counted, in
    // the relay's order. On a read-only run nothing is written to the
    // forge: the run's own answer says it, and the ask is answered as the
    // container's gh answers a write it refused.
    let now = tehas_core::time::now();
    match state.admit(op_of(&ask), via.rules.read_only(), until.secs(), now) {
        Ok(()) => {}
        Err(Why::ReadOnly) => {
            tehas_core::read_only::tell(&format!("{} a blueprint of {project}", ask.verb()));
            return Ok((String::new(), no("read-only: nothing was written"), 0));
        }
        Err(why) => return Err(rule_line(why, state.own)),
    }
    let (out, err, rc) = match (via.writes)(until) {
        Ok(mut writes) => make(&mut *writes, &ask, &mut state),
        Err(e) => failed(&format!("could not {}: {}", ask.verb(), e.line())),
    };
    eprintln!(
        "tehas relay: issue {} {}: {rc}",
        ask.verb(),
        ask.no().map_or(String::new(), |n| n.get().to_string())
    );
    Ok((out, err, rc))
}

/// `ask` made through `writes`: a link on standard output and status 0, as gh
/// prints one, or one line in our words and status 1. A new issue joins the
/// cycle's state, which both roads read.
fn make(writes: &mut dyn BlueprintWrites, ask: &Ask, scope: &mut State) -> (String, String, i32) {
    let made = match ask {
        Ask::Open { title, body } => {
            if let Some(first) = scope.unknown.get(title).cloned() {
                let since = At::new(first.since);
                let old = tehas_core::time::now().saturating_sub(first.since)
                    >= SETTLED_AFTER.as_secs() as i64;
                match opened(writes, title, &first.body, since, old, scope) {
                    Some(Some((n, link))) => {
                        scope.created.insert(n);
                        scope.unknown.remove(title);
                        return (format!("{}\n", link.as_str()), String::new(), 0);
                    }
                    Some(None) if old => {
                        scope.unknown.remove(title);
                    }
                    _ => {
                        return failed(
                            "did not open it: an earlier open of this title may have opened the issue, and its end is not known. Look through the open issues for its title before you ask again",
                        );
                    }
                }
            }
            let since = At::new(tehas_core::time::now());
            let new = NewBlueprint {
                title: title.clone(),
                body: Body::Text(body.clone()),
                markers: Vec::new(),
            };
            match writes.open(&new) {
                Ok(p) => {
                    scope.created.insert(p.id.get());
                    Ok(p.link)
                }
                Err(e) if maybe_sent(&e) => {
                    match opened(writes, title, body, since, false, scope) {
                        Some(Some((n, link))) => {
                            scope.created.insert(n);
                            Ok(link)
                        }
                        // A list that answers without ours settles nothing
                        // either: the index lags a write the site may have
                        // taken, as a read that cannot tell does.
                        Some(None) | None => {
                            scope.unknown.insert(
                                title.clone(),
                                rules::Unknown {
                                    body: body.clone(),
                                    since: since.secs(),
                                },
                            );
                            return failed(&format!(
                            "may have opened the issue, and its end is not known: {}. Look through the open issues for its title before you ask again",
                            e.line()
                        ));
                        }
                    }
                }
                Err(e) => Err(e),
            }
        }
        Ask::Comment { no, body } => writes.comment(*no, body, &[]).map(|p| p.link),
        Ask::Edit { no, title, body } => {
            let read = match writes.blueprint(*no, Depth::Cut { notes: 0 }) {
                Ok(b) => b,
                Err(e) => {
                    return failed(&format!(
                        "could not read #{} before the edit, and did not edit it: {}",
                        no.get(),
                        e.line()
                    ))
                }
            };
            let edited = writes.edit(
                *no,
                title.as_deref(),
                body.as_deref(),
                &MarkerEdit::default(),
                &read.revision,
            );
            if matches!(edited, Err(Outcome::Refused(_))) && !read.markers.is_empty() {
                return failed(&format!(
                    "did not edit #{}: its body holds a tehas marker, which a cycle may not rewrite",
                    no.get()
                ));
            }
            if edited == Err(Outcome::Conflict(Lost::Changed)) {
                return failed(&format!(
                    "did not edit #{}: another account changed its title or body after the relay read it. Read it again",
                    no.get()
                ));
            }
            edited
        }
    };
    match made {
        Ok(link) => (format!("{}\n", link.as_str()), String::new(), 0),
        // An open was looked for above. Of these the site may have taken one,
        // and an agent that reads a failure sends it again.
        Err(e) if maybe_sent(&e) && ask.no().is_some() => failed(&format!(
            "may have made the {} of #{n}, and its end is not known: {}. Read #{n} before you ask again",
            ask.verb(),
            e.line(),
            n = ask.no().map_or(0, BlueprintNo::get),
        )),
        Err(e) => failed(&format!(
            "could not {} {}: {}",
            ask.verb(),
            ask.no()
                .map_or("the issue".to_string(), |n| format!("#{}", n.get())),
            e.line()
        )),
    }
}

/// The site may have taken a write that did not answer as made.
fn maybe_sent(e: &Outcome) -> bool {
    matches!(
        e,
        Outcome::Unavailable {
            sent: Sent::Maybe,
            ..
        } | Outcome::Unread(_)
    )
}

/// Whether an open the site may have taken is there: an open issue with
/// `title` and `body`, made since `since` and not one this cycle has already
/// (the ports spec, "How a row left unknown is settled", `OpenBlueprint`).
/// Some(Some) is the factory's own, with its link; Some(None) is none found,
/// or only a person's copy, with no more hits, which that rule reads as not
/// sent; None is a read that cannot tell: a match by an account that could be
/// ours but is not vouched for among them, a hit list with nothing in it, the
/// index lagging a write the site may have taken, or one with more hits. The
/// relay answers both alike, as the spec's "A relay open that may have
/// landed" asks: read so soon after the write, the index may lag it.
/// With `empty_settles`, read once the open is old enough for the index, an
/// empty list with no more hits is Some(None) too.
fn opened(
    writes: &mut dyn BlueprintWrites,
    title: &str,
    body: &str,
    since: At,
    empty_settles: bool,
    scope: &State,
) -> Option<Option<(u64, WebLink)>> {
    let first = std::num::NonZeroU32::new(20).expect("20 is no zero");
    let hits = writes
        .search(title, Within::Titles, Some(true), first)
        .ok()?;
    // An empty list settles nothing: the index lags a write the site may
    // have taken, so only a list that answers can say the open is not in it.
    if hits.items.is_empty() && !empty_settles {
        return None;
    }
    for hit in hits.items.iter().filter(|h| h.title == title) {
        if scope.created.contains(&hit.no.get()) {
            continue;
        }
        // Its whole body: a cut one would match nothing.
        let one = std::num::NonZeroU32::new(1).expect("1 is no zero");
        let b = writes.blueprint(hit.no, Depth::Last { notes: one }).ok()?;
        let fresh = b.created.secs() >= since.secs().saturating_sub(60);
        if !(fresh && b.body.trim_end() == body.trim_end()) {
            continue;
        }
        match b.author.as_ref().map(|a| a.kind) {
            Some(AccountKind::Ours) => return Some(Some((hit.no.get(), b.link))),
            // A person's copy is not the relay's.
            Some(AccountKind::Person) => continue,
            // One that could be ours, which the site does not vouch for: no
            // read can tell, and it is not made again.
            _ => return None,
        }
    }
    (!hits.more).then_some(None)
}

/// The answer of a write not made: one line in our words.
fn failed(why: &str) -> (String, String, i32) {
    (String::new(), no(&format!("{why}\n")), 1)
}

/// The regular file `name` in `dir`, at most `max` bytes. None when there is
/// none; Err when it is a link, not a regular file, or too large.
fn regular(dir: &OwnedFd, name: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match rustix::fs::openat(dir, name, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(_) => return Err(no("takes regular files only")),
    };
    let st = rustix::fs::fstat(&fd).map_err(|_| no("takes regular files only"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err(no("takes regular files only"));
    }
    let mut data = Vec::new();
    let read = File::from(fd).take(max + 1).read_to_end(&mut data);
    if read.is_err() {
        return Err(no("could not read the request"));
    }
    if data.len() as u64 > max {
        return Err(no("takes fields of at most 1 MiB"));
    }
    Ok(Some(data))
}

/// The answer to request `pid`: made in a directory made here, so the
/// container cannot have it written anywhere else.
fn answer(dir: &Path, top: &OwnedFd, pid: &str, out: &str, err: &str, rc: i32) {
    let rc = format!("{rc}\n");
    let files = [
        ("out", out),
        ("err", err),
        ("rc", rc.as_str()),
        ("done", ""),
    ];
    let name = format!("res.{pid}");
    if !remove_at(dir, top, &name)
        || rustix::fs::mkdirat(top, &name, Mode::from_raw_mode(0o700)).is_err()
    {
        eprintln!("tehas relay: could not answer request {pid}");
        return;
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let Ok(res) = rustix::fs::openat(top, &name, flags, Mode::empty()) else {
        eprintln!("tehas relay: could not answer request {pid}");
        return;
    };
    for (file, text) in files {
        if !write_new(&res, file, text) {
            eprintln!("tehas relay: could not answer request {pid}");
            return;
        }
    }
}

fn write_new(dir: &OwnedFd, name: &str, text: &str) -> bool {
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    match rustix::fs::openat(dir, name, flags, Mode::from_raw_mode(0o600)) {
        Ok(fd) => File::from(fd).write_all(text.as_bytes()).is_ok(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use tehas_core::testdir::TestDir;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{
        Actor, Attachment, AttachmentId, Blueprint, BlueprintDelta, BlueprintHit, Blueprints,
        Bound, Caller, Cite, Cites, Comment, CommentId, Cursor, Did, Edit, Got, Marker, Posted,
        Report, Reports, Revision, Site, Took, WebLink, Whole, Within, Write,
    };

    const REPO: &str = "acme/widget";

    fn fields(op: &str, no: Option<&str>, title: Option<&str>, body: Option<&str>) -> Fields {
        Fields {
            op: op.to_string(),
            no: no.map(String::from),
            title: title.map(String::from),
            body: body.map(String::from),
            project: None,
        }
    }

    fn refused(f: &Fields) -> String {
        plan(f, REPO).expect_err("refused")
    }

    fn no(n: u64) -> BlueprintNo {
        BlueprintNo::new(n).unwrap()
    }

    fn text(s: &str) -> Option<String> {
        Some(s.to_string())
    }

    #[test]
    fn open_with_title_and_body_is_an_open() {
        assert_eq!(
            plan(
                &fields("open", None, Some("A bug"), Some("It breaks.")),
                REPO
            ),
            Ok(Ask::Open {
                title: "A bug".to_string(),
                body: "It breaks.".to_string()
            })
        );
    }

    #[test]
    fn the_three_ops_and_their_fields_are_planned() {
        assert_eq!(
            plan(&fields("comment", Some("3"), None, Some("hi")), REPO),
            Ok(Ask::Comment {
                no: no(3),
                body: "hi".to_string()
            })
        );
        assert_eq!(
            plan(
                &fields("edit", Some("12"), Some("New"), Some("the text")),
                REPO
            ),
            Ok(Ask::Edit {
                no: no(12),
                title: text("New"),
                body: text("the text")
            })
        );
        assert_eq!(
            plan(&fields("open", None, Some("T"), Some("")), REPO),
            Ok(Ask::Open {
                title: "T".to_string(),
                body: String::new()
            })
        );
        assert_eq!(
            plan(&fields("edit", Some("3"), Some("T"), None), REPO),
            Ok(Ask::Edit {
                no: no(3),
                title: text("T"),
                body: None
            })
        );
        // The asker's own project, given in the cycle's own shape, is no bar.
        assert_eq!(
            plan(
                &Fields {
                    project: Some("ACME/Widget".to_string()),
                    ..fields("comment", Some("3"), None, Some("hi"))
                },
                REPO
            ),
            Ok(Ask::Comment {
                no: no(3),
                body: "hi".to_string()
            })
        );
    }

    #[test]
    fn a_write_missing_its_text_is_refused() {
        for (f, why) in [
            (fields("open", None, Some("T"), None), "a title and a body"),
            (fields("open", None, None, Some("B")), "a title and a body"),
            (
                fields("comment", Some("3"), None, None),
                "a body and no title",
            ),
            (
                fields("comment", Some("3"), Some("T"), Some("B")),
                "a body and no title",
            ),
            (fields("edit", Some("3"), None, None), "a title or a body"),
            (fields("edit", Some("0"), Some("T"), None), "one number"),
            (
                fields("edit", Some("99999999999999999999"), Some("T"), None),
                "one number",
            ),
        ] {
            let got = refused(&f);
            assert!(got.contains(why), "{f:?}: {got}");
        }
    }

    #[test]
    fn a_field_value_that_looks_like_an_option_stays_a_value() {
        assert_eq!(
            plan(
                &fields("comment", Some("3"), None, Some("--add-label=tehas:ready")),
                REPO
            ),
            Ok(Ask::Comment {
                no: no(3),
                body: "--add-label=tehas:ready".to_string()
            })
        );
        assert_eq!(
            plan(&fields("open", None, Some("--label"), Some("x")), REPO),
            Ok(Ask::Open {
                title: "--label".to_string(),
                body: "x".to_string()
            })
        );
    }

    #[test]
    fn a_title_and_a_body_are_kept_whole() {
        let big = "x".repeat(200 * 1024);
        let ask = plan(&fields("comment", Some("3"), None, Some(&big)), REPO);
        assert_eq!(
            ask,
            Ok(Ask::Comment {
                no: no(3),
                body: big
            })
        );
        assert_eq!(
            plan(&fields("edit", Some("3"), None, Some("from file")), REPO),
            Ok(Ask::Edit {
                no: no(3),
                title: None,
                body: text("from file")
            })
        );
    }

    #[test]
    fn a_title_and_a_body_are_posted_masked_and_notify_nobody() {
        let token = format!("ghp_{}", "A".repeat(36));
        let ask = plan(
            &fields(
                "open",
                None,
                Some(&format!("token {token} for @alice")),
                Some(&format!(
                    "key AKIA{} and GH_TOKEN=abc ask @bob",
                    "B".repeat(16)
                )),
            ),
            REPO,
        );
        assert_eq!(
            ask,
            Ok(Ask::Open {
                title: "token ghp_*** for @\u{200b}alice".to_string(),
                body: "key AKIA*** and GH_TOKEN=*** ask @\u{200b}bob".to_string()
            })
        );
        assert_eq!(
            plan(
                &fields(
                    "comment",
                    Some("3"),
                    None,
                    Some("mail a@b.example, @ alone, xoxb-1234567890ab"),
                ),
                REPO
            ),
            Ok(Ask::Comment {
                no: no(3),
                body: "mail a@\u{200b}b.example, @ alone, xoxb-***".to_string()
            })
        );
    }

    #[test]
    fn without_a_project_every_request_is_refused() {
        for project in ["", "widget", "acme/", "/widget", "acme/widget/x", "a b/c"] {
            let why =
                plan(&fields("comment", Some("3"), None, Some("x")), project).expect_err("refused");
            assert!(why.contains("project"), "{project:?}: {why}");
        }
    }

    fn planned(f: &Fields) -> Ask {
        plan(f, REPO).unwrap()
    }

    #[test]
    fn a_comment_goes_on_the_cycles_issue_or_one_it_created() {
        let mut scope = Scope::new(3);
        assert_eq!(
            scope.permits(&planned(&fields("comment", Some("3"), None, Some("x")))),
            Ok(())
        );
        let why = scope
            .permits(&planned(&fields("comment", Some("4"), None, Some("x"))))
            .unwrap_err();
        assert!(why.contains("#3") && why.contains("created"), "{why}");
        scope.created.insert(4);
        assert_eq!(
            scope.permits(&planned(&fields("comment", Some("4"), None, Some("x")))),
            Ok(())
        );
    }

    #[test]
    fn an_edit_goes_only_on_an_issue_the_cycle_created() {
        let mut scope = Scope::new(3);
        for n in ["3", "4"] {
            let why = scope
                .permits(&planned(&fields("edit", Some(n), Some("x"), None)))
                .unwrap_err();
            assert!(
                why.contains("edits only issues this cycle created"),
                "{n}: {why}"
            );
        }
        assert_eq!(
            scope.permits(&planned(&fields("open", None, Some("x"), Some("y")))),
            Ok(())
        );
        scope.created.insert(4);
        assert_eq!(
            scope.permits(&planned(&fields("edit", Some("4"), Some("x"), None))),
            Ok(())
        );
        assert!(scope
            .permits(&planned(&fields("edit", Some("3"), Some("x"), None)))
            .is_err());
    }

    #[test]
    fn a_cycle_runs_at_most_fifty_writes() {
        let mut scope = Scope::new(3);
        scope.run = MAX_WRITES - 1;
        assert_eq!(
            scope.permits(&planned(&fields("comment", Some("3"), None, Some("x")))),
            Ok(())
        );
        scope.run = MAX_WRITES;
        let why = scope
            .permits(&planned(&fields("comment", Some("3"), None, Some("x"))))
            .unwrap_err();
        assert!(why.contains("50"), "{why}");
    }

    /// Each refusal of the cycle's rules as each road says it: forge.sock's
    /// outcome and its rule word, and the relay's own line, which a client
    /// of forge.sock renders from the two. The scope's lines are the relay's
    /// own [`Scope`]'s, word for word.
    #[test]
    fn each_refusal_of_the_rules_has_its_outcome_its_word_and_the_relays_line() {
        use tehas_ports::{Passing, Refusal};
        let mut scope = Scope::new(3);
        scope.run = MAX_WRITES;
        let comment = planned(&fields("comment", Some("3"), None, Some("x")));
        assert_eq!(scope.permits(&comment), Err(rule_line(Why::Spent, 3)));
        scope.run = 0;
        let elsewhere = planned(&fields("comment", Some("4"), None, Some("x")));
        assert_eq!(
            scope.permits(&elsewhere),
            Err(rule_line(Why::CommentScope, 3))
        );
        let edit = planned(&fields("edit", Some("4"), Some("x"), None));
        assert_eq!(scope.permits(&edit), Err(rule_line(Why::EditScope, 3)));
        let forbidden = Outcome::Forbidden;
        let table: [(Why, Outcome, Option<&str>, &str); 5] = [
            (
                Why::Spent,
                forbidden.clone(),
                Some("spent"),
                "tehas: the relay has run 50 issue writes for this cycle, its limit",
            ),
            (
                Why::CommentScope,
                forbidden.clone(),
                Some("comment-scope"),
                "tehas: the relay comments only on this cycle's issue #3 and on issues it created",
            ),
            (
                Why::EditScope,
                forbidden,
                Some("edit-scope"),
                "tehas: the relay edits only issues this cycle created, never its own or another",
            ),
            (
                Why::Late,
                Outcome::Unavailable {
                    why: Passing::Timeout,
                    sent: Sent::No,
                },
                None,
                "tehas: the relay did not run this: its time went while it waited. Nothing was written; ask again",
            ),
            (
                Why::Held,
                Outcome::Refused(Refusal::Exists),
                None,
                HELD.trim_end(),
            ),
        ];
        for (why, outcome, word, line) in table {
            assert_eq!(why.outcome(), outcome, "{why:?}");
            assert_eq!(why.cause().map(|c| c.word()), word, "{why:?}");
            if why != Why::Held {
                assert_eq!(rule_line(why, 3), line, "{why:?}");
            }
        }
        // The plan's refusals are the relay's own lines, and forge.sock's
        // `refused/invalid` with no rule word.
        for why in [Why::Marker, Why::UsedMark, Why::NoText, Why::Unread] {
            assert_eq!(why.outcome(), Outcome::Refused(Refusal::Invalid), "{why:?}");
            assert_eq!(why.cause(), None, "{why:?}");
        }
        assert_eq!(Why::ReadOnly.outcome(), Outcome::Refused(Refusal::ReadOnly));
        assert_eq!(
            MARKER,
            "tehas: the relay refuses text with a tehas marker (<!-- tehas:)"
        );
    }

    #[test]
    fn only_three_ops_are_relayed() {
        for op in [
            "close",
            "reopen",
            "delete",
            "transfer",
            "lock",
            "pin",
            "develop",
            "pr-comment",
            "issue",
            "vipune",
            "",
        ] {
            let why = refused(&fields(op, Some("3"), None, Some("x")));
            assert!(why.starts_with("tehas: the relay"), "{op:?}: {why}");
        }
    }

    #[test]
    fn another_project_is_refused() {
        for other in ["other/widget", "acme/widget2", "github.com/acme/widget", ""] {
            let why = refused(&Fields {
                project: Some(other.to_string()),
                ..fields("comment", Some("3"), None, Some("x"))
            });
            assert!(why.contains(REPO), "{other}: {why}");
            assert!(why.contains(other), "{other}: {why}");
        }
    }

    #[test]
    fn the_number_is_one_number_in_digits() {
        for f in [
            fields("comment", None, None, Some("x")),
            fields("comment", Some(""), None, Some("x")),
            fields("comment", Some("#3"), None, Some("x")),
            fields("comment", Some("3a"), None, Some("x")),
            fields("comment", Some(" 3"), None, Some("x")),
            fields("comment", Some("000000000000000000000"), None, Some("x")),
            fields("edit", Some("#3"), Some("x"), None),
            fields("open", Some("3"), Some("x"), Some("y")),
        ] {
            let why = plan(&f, REPO).expect_err("refused");
            assert!(why.starts_with("tehas: the relay"), "{f:?}: {why}");
            assert!(why.contains("number"), "{f:?}: {why}");
        }
    }

    #[test]
    fn a_text_that_reads_as_a_used_approval_mark_is_refused() {
        let mark = tehas_core::approval::used_mark_text("2501240001");
        let refused = Err(super::no("refuses text that reads as a used approval mark"));
        for f in [
            fields("comment", Some("3"), None, Some(&mark)),
            fields("open", None, Some(&mark), Some("b")),
        ] {
            assert_eq!(plan(&f, REPO), refused, "{f:?}");
        }
        let led = format!("\n  {mark}");
        assert_eq!(
            plan(&fields("comment", Some("3"), None, Some(&led)), REPO),
            refused
        );
        // A character the posted text drops gets no mark past the check.
        for hidden in [
            format!("\u{200b}{mark}"),
            mark.replacen("used", "us\u{200b}ed", 1),
            mark.replacen("approval", "appr\u{2060}oval", 1),
        ] {
            assert_eq!(
                plan(&fields("comment", Some("3"), None, Some(&hidden)), REPO),
                refused,
                "{hidden:?}"
            );
            assert_eq!(
                plan(&fields("open", None, Some(&hidden), Some("b")), REPO),
                refused,
                "{hidden:?}"
            );
        }
        // The words inside other text are no mark, and go through.
        let quoted = format!("Note: {mark}");
        assert!(plan(&fields("comment", Some("3"), None, Some(&quoted)), REPO).is_ok());
    }

    /// A marker of another item, as a cycle could write one.
    const MARKED: &str = "<!-- tehas:millwright issue=3 action=change -->";

    #[test]
    fn a_marker_with_a_character_the_posted_text_drops_is_refused() {
        let marker = MARKER.to_string();
        for body in [
            MARKED.replacen("<!--", "<!--\u{200b}", 1),
            MARKED.replacen("te", "te\u{2060}", 1),
            format!("\u{feff}{MARKED}"),
        ] {
            let body = body.as_str();
            assert_eq!(
                plan(&fields("comment", Some("3"), None, Some(body)), REPO),
                Err(marker.clone()),
                "{body:?}"
            );
            assert_eq!(
                plan(&fields("open", None, Some(body), Some("b")), REPO),
                Err(marker.clone()),
                "{body:?}"
            );
        }
    }

    #[test]
    fn a_marker_anywhere_is_refused() {
        let body = &format!("text\n```\n{MARKED}\n```");
        let marker = MARKER.to_string();
        assert_eq!(
            plan(&fields("comment", Some("3"), None, Some(body)), REPO),
            Err(marker.clone())
        );
        assert_eq!(
            plan(
                &fields("open", None, Some("<!-- tehas:x -->"), Some("b")),
                REPO
            ),
            Err(marker.clone())
        );
        // A quoted email, upper case, and spacing after the opener.
        for text in [
            "> On Monday someone wrote:\n> <!-- tehas:millwright issue=3 action=change -->",
            "<!--  TEHAS:millwright -->",
            "<!--\n\tTehas:x -->",
            "<!--tehas:x-->",
            "<!--\u{a0}tehas:x -->",
        ] {
            assert_eq!(
                plan(&fields("comment", Some("3"), None, Some(text)), REPO),
                Err(marker.clone()),
                "{text:?}"
            );
        }
        // Text that only looks near a marker passes.
        for text in ["<!-- not tehas: -->", "tehas: <!-- x -->", "<!-- tehas -->"] {
            assert!(
                plan(&fields("comment", Some("3"), None, Some(text)), REPO).is_ok(),
                "{text:?}"
            );
        }
    }

    /// The world of a cycle of issue #3 of the fake site: its own issue, and
    /// issue #99 opened by someone else.
    fn world() -> World {
        World::new()
            .ticket(3, |t| t.title("the cycle's issue"))
            .blueprint(99, |b| b.title("t").body("b").author("alice"))
    }

    /// The relay's handles on `world`, as the factory's account narrowed to
    /// a cycle; each made asks `ran` once.
    fn writes_on(world: &World) -> Writes {
        let site = FakeSite::new(world);
        Box::new(move |_| {
            site.blueprint_writes(
                &Actor::Ours(tehas_ports::Scope::Cycle),
                Caller::new("relay"),
            )
            .map(|w| w as Box<dyn BlueprintWrites>)
        })
    }

    fn via(d: &TestDir, writes: Writes) -> Via {
        let _ = d;
        Via::new(writes, Arc::new(Rules::new(3, false)))
    }

    /// A request directory of the named files, with `ready` made last.
    fn request(relay: &Path, pid: &str, files: &[(&str, &str)]) {
        let req = relay.join(format!("req.{pid}"));
        fs::create_dir(&req).unwrap();
        for (name, text) in files {
            fs::write(req.join(name), text).unwrap();
        }
        fs::write(req.join("ready"), "").unwrap();
    }

    /// The files of a comment on `no` with `body`.
    fn comment_files<'a>(no: &'a str, body: &'a str) -> [(&'static str, &'a str); 3] {
        [("op", "comment"), ("no", no), ("body", body)]
    }

    fn wait_done(relay: &Path, pid: &str) -> bool {
        let until = Instant::now() + Duration::from_secs(60);
        while Instant::now() < until {
            if relay.join(format!("res.{pid}/done")).exists() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn served(
        d: &TestDir,
        world: &World,
    ) -> (PathBuf, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let relay = d.join("relay");
        fs::create_dir(&relay).unwrap();
        let via = via(d, writes_on(world));
        let stop = Arc::new(AtomicBool::new(false));
        let (r, s) = (relay.clone(), stop.clone());
        let t = std::thread::spawn(move || serve_via(&r, REPO, &s, &via));
        (relay, stop, t)
    }

    /// The time of a request asked now.
    fn in_time() -> At {
        At::new(tehas_core::time::now() + ANSWER_BY.as_secs() as i64)
    }

    fn read(p: PathBuf) -> String {
        fs::read_to_string(p).unwrap_or_default()
    }

    /// What the world was asked to write, in order.
    fn wrote(world: &World) -> Vec<Write> {
        world.wrote().into_iter().map(|w| w.what).collect()
    }

    #[test]
    fn serve_answers_a_request_with_the_link_of_what_it_wrote() {
        let d = TestDir::new("relay-serve");
        let w = world();
        let (relay, stop, t) = served(&d, &w);
        request(&relay, "42", &comment_files("3", "hi"));
        assert!(wait_done(&relay, "42"));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert_eq!(read(relay.join("res.42/rc")), "0\n");
        let out = read(relay.join("res.42/out"));
        assert!(
            out.starts_with("https://fake.test/") && out.ends_with('\n'),
            "{out}"
        );
        assert!(!relay.join("req.42").exists());
        assert_eq!(
            wrote(&w),
            vec![Write::Comment {
                on: no(3),
                body: Body::Text("hi".to_string()),
                markers: vec![]
            }]
        );
    }

    #[test]
    fn a_request_holding_a_name_off_the_closed_list_is_refused_and_names_it() {
        let d = TestDir::new("relay-closed-list");
        let w = world();
        let (relay, stop, t) = served(&d, &w);
        for (pid, off) in [("6", "kind"), ("7", "vipune"), ("8", "labels")] {
            let req = relay.join(format!("req.{pid}"));
            fs::create_dir(&req).unwrap();
            for (name, text) in comment_files("3", "hi") {
                fs::write(req.join(name), text).unwrap();
            }
            fs::write(req.join(off), "anything").unwrap();
            fs::write(req.join("ready"), "").unwrap();
            assert!(wait_done(&relay, pid), "{pid}");
            assert_eq!(read(relay.join(format!("res.{pid}/rc"))), "1\n");
            let err = read(relay.join(format!("res.{pid}/err")));
            assert!(
                err.contains(off) && err.contains("takes the files"),
                "{pid}: {err}"
            );
            assert!(!relay.join(format!("req.{pid}")).exists());
        }
        // A request with no op names nothing to run, and runs nothing.
        request(&relay, "9", &[("no", "3"), ("body", "hi")]);
        assert!(wait_done(&relay, "9"));
        assert_eq!(read(relay.join("res.9/rc")), "1\n");
        assert!(read(relay.join("res.9/err")).contains("asks an op"));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert_eq!(wrote(&w), vec![]);
    }

    #[test]
    fn serve_takes_the_body_from_its_own_file() {
        let d = TestDir::new("relay-body");
        let w = world();
        let (relay, stop, t) = served(&d, &w);
        request(
            &relay,
            "7",
            &[
                ("op", "comment"),
                ("no", "3"),
                ("body", "line one\nline two\n"),
            ],
        );
        assert!(wait_done(&relay, "7"));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert_eq!(read(relay.join("res.7/rc")), "0\n");
        assert_eq!(
            wrote(&w),
            vec![Write::Comment {
                on: no(3),
                body: Body::Text("line one\nline two\n".to_string()),
                markers: vec![]
            }]
        );
    }

    #[test]
    fn serve_refuses_without_writing() {
        let d = TestDir::new("relay-refuse");
        let w = world();
        let (relay, stop, t) = served(&d, &w);
        request(
            &relay,
            "8",
            &[("op", "close"), ("no", "3"), ("body", "tehas:ready")],
        );
        assert!(wait_done(&relay, "8"));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert_eq!(read(relay.join("res.8/rc")), "1\n");
        assert!(read(relay.join("res.8/err")).contains("asks an op"));
        assert_eq!(wrote(&w), vec![]);
    }

    #[test]
    fn a_symlink_or_an_oversized_body_is_refused() {
        let d = TestDir::new("relay-hostile");
        let secret = d.join("secret");
        fs::write(&secret, "the key").unwrap();
        let w = world();
        let (relay, stop, t) = served(&d, &w);
        // A body that names a file of the host.
        let req = relay.join("req.9");
        fs::create_dir(&req).unwrap();
        fs::write(req.join("op"), "comment").unwrap();
        fs::write(req.join("no"), "3").unwrap();
        std::os::unix::fs::symlink(&secret, req.join("body")).unwrap();
        fs::write(req.join("ready"), "").unwrap();
        // A body over the bound, and a title over it.
        let big = "x".repeat(MAX_BODY as usize + 1);
        request(
            &relay,
            "10",
            &[("op", "comment"), ("no", "3"), ("body", big.as_str())],
        );
        // A request directory that is a link to another directory.
        let elsewhere = d.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("op"), "comment").unwrap();
        fs::write(elsewhere.join("no"), "3").unwrap();
        fs::write(elsewhere.join("body"), "x").unwrap();
        fs::write(elsewhere.join("ready"), "").unwrap();
        std::os::unix::fs::symlink(&elsewhere, relay.join("req.11")).unwrap();
        // An answer directory the container made in advance, as a link.
        let trap = d.join("trap");
        fs::create_dir(&trap).unwrap();
        std::os::unix::fs::symlink(&trap, relay.join("res.12")).unwrap();
        request(&relay, "12", &comment_files("3", "x"));
        // A title over the bound.
        request(
            &relay,
            "13",
            &[("op", "edit"), ("no", "3"), ("title", big.as_str())],
        );
        // A name that is no process id.
        request(&relay, "x1", &comment_files("3", "x"));
        for pid in ["9", "10", "12", "13"] {
            assert!(wait_done(&relay, pid), "{pid}");
        }
        std::thread::sleep(Duration::from_millis(800));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert_eq!(read(relay.join("res.9/rc")), "1\n");
        assert_eq!(read(relay.join("res.10/rc")), "1\n");
        assert!(read(relay.join("res.10/err")).contains("1 MiB"));
        assert_eq!(read(relay.join("res.13/rc")), "1\n");
        assert!(read(relay.join("res.13/err")).contains("1 MiB"));
        assert_eq!(read(relay.join("res.12/rc")), "0\n");
        assert!(fs::symlink_metadata(relay.join("res.12")).unwrap().is_dir());
        assert_eq!(fs::read_dir(&trap).unwrap().count(), 0);
        assert!(!relay.join("res.11").exists());
        assert_eq!(fs::read(elsewhere.join("op")).unwrap(), b"comment");
        assert!(elsewhere.join("ready").exists());
        assert!(!relay.join("res.x1").exists());
        assert!(relay.join("req.x1").exists());
        // Request 12 alone was written, and nothing of the host's file.
        assert_eq!(
            wrote(&w),
            vec![Write::Comment {
                on: no(3),
                body: Body::Text("x".to_string()),
                markers: vec![]
            }]
        );
    }

    #[test]
    fn serve_lets_a_cycle_edit_the_issue_it_created_and_no_other() {
        let d = TestDir::new("relay-scope");
        let w = world();
        let (relay, stop, t) = served(&d, &w);
        let ask = |pid: &str, files: &[(&str, &str)]| {
            request(&relay, pid, files);
            assert!(wait_done(&relay, pid), "{pid}");
        };
        ask("1", &[("op", "edit"), ("no", "3"), ("title", "x")]);
        ask("2", &[("op", "edit"), ("no", "99"), ("title", "x")]);
        ask("3", &comment_files("99", "x"));
        ask("4", &[("op", "open"), ("title", "t"), ("body", "b")]);
        let made = read(relay.join("res.4/out"));
        let n = made.trim().rsplit('/').next().unwrap().to_string();
        ask("5", &[("op", "edit"), ("no", n.as_str()), ("title", "x")]);
        ask("6", &comment_files(&n, "x"));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        let rc = |p: &str| read(relay.join(format!("res.{p}/rc")));
        assert_eq!(rc("1"), "1\n");
        assert!(read(relay.join("res.1/err")).contains("edits only issues this cycle created"));
        assert_eq!(rc("2"), "1\n");
        assert_eq!(rc("3"), "1\n");
        assert!(read(relay.join("res.3/err")).contains("#3"));
        assert_eq!(rc("4"), "0\n");
        assert!(made.starts_with("https://fake.test/"), "{made}");
        assert_eq!(rc("5"), "0\n");
        assert_eq!(rc("6"), "0\n");
        let n = no(n.parse().unwrap());
        let kinds: Vec<String> = wrote(&w)
            .iter()
            .map(|w| match w {
                Write::OpenBlueprint(_) => "open".to_string(),
                Write::EditBlueprint { no, .. } => format!("edit {}", no.get()),
                Write::Comment { on, .. } => format!("comment {}", on.get()),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "open".to_string(),
                format!("edit {}", n.get()),
                format!("comment {}", n.get())
            ]
        );
    }

    /// A handle that reads through `inner`, then has another account edit
    /// the blueprint read, once: the edit that follows is at a revision
    /// already gone.
    struct EditedAfterRead {
        inner: Box<dyn BlueprintWrites>,
        world: World,
        edits: u32,
    }

    impl Reports for EditedAfterRead {
        fn take_reports(&mut self) -> Got<Vec<Report>> {
            self.inner.take_reports()
        }
    }

    impl Cites for EditedAfterRead {
        fn cite(&self, what: &Cite) -> String {
            self.inner.cite(what)
        }
        fn link(&self, what: &Cite) -> Option<WebLink> {
            self.inner.link(what)
        }
    }

    impl Blueprints for EditedAfterRead {
        fn blueprint(&mut self, no: BlueprintNo, depth: Depth) -> Got<Blueprint> {
            let read = self.inner.blueprint(no, depth);
            if self.edits > 0 {
                self.edits -= 1;
                let key = tehas_ports::TicketKey::Number(no.get().try_into().unwrap());
                self.world.edit_elsewhere(&key, "edited", "alice");
            }
            read
        }
        fn several(
            &mut self,
            nos: &[BlueprintNo],
            depth: Depth,
        ) -> Vec<(BlueprintNo, Got<Blueprint>)> {
            self.inner.several(nos, depth)
        }
        fn comments(&mut self, no: BlueprintNo, bound: Bound) -> Got<Whole<Comment>> {
            self.inner.comments(no, bound)
        }
        fn comments_by_id(&mut self, ids: &[CommentId]) -> Vec<(CommentId, Got<Comment>)> {
            self.inner.comments_by_id(ids)
        }
        fn body_edits(&mut self, no: BlueprintNo, bound: Bound) -> Got<Whole<Edit>> {
            self.inner.body_edits(no, bound)
        }
        fn search(
            &mut self,
            words: &str,
            within: Within,
            open: Option<bool>,
            first: std::num::NonZeroU32,
        ) -> Got<Took<BlueprintHit>> {
            self.inner.search(words, within, open, first)
        }
        fn attachments(&mut self, no: BlueprintNo) -> Got<Whole<Attachment>> {
            self.inner.attachments(no)
        }
        fn attachments_in(&self, text: &str) -> Got<Vec<Attachment>> {
            self.inner.attachments_in(text)
        }
        fn fetch(&mut self, a: &AttachmentId, limit: u64, into: &mut dyn std::io::Write) -> Did {
            self.inner.fetch(a, limit, into)
        }
        fn delta(&mut self, from: Option<&Cursor>, bound: Bound) -> Got<BlueprintDelta> {
            self.inner.delta(from, bound)
        }
    }

    impl BlueprintWrites for EditedAfterRead {
        fn open(&mut self, new: &NewBlueprint) -> Got<Posted<BlueprintNo>> {
            self.inner.open(new)
        }
        fn edit(
            &mut self,
            no: BlueprintNo,
            title: Option<&str>,
            body: Option<&str>,
            markers: &MarkerEdit,
            since: &Revision,
        ) -> Got<WebLink> {
            self.inner.edit(no, title, body, markers, since)
        }
        fn comment(
            &mut self,
            no: BlueprintNo,
            body: &str,
            markers: &[Marker],
        ) -> Got<Posted<CommentId>> {
            self.inner.comment(no, body, markers)
        }
        fn edit_comment(
            &mut self,
            id: &CommentId,
            body: &str,
            markers: &MarkerEdit,
            since: &Revision,
        ) -> Got<WebLink> {
            self.inner.edit_comment(id, body, markers, since)
        }
    }

    fn cycle_handle(world: &World) -> Box<dyn BlueprintWrites> {
        FakeSite::new(world)
            .blueprint_writes(
                &Actor::Ours(tehas_ports::Scope::Cycle),
                Caller::new("relay"),
            )
            .unwrap()
    }

    #[test]
    fn an_edit_of_an_issue_another_account_changed_after_the_read_is_not_made() {
        let w = world();
        let mut scope = State::new(3);
        let mut writes = cycle_handle(&w);
        let open = Ask::Open {
            title: "t".to_string(),
            body: "b".to_string(),
        };
        assert_eq!(make(&mut *writes, &open, &mut scope).2, 0);
        let n = *scope.created.iter().next().unwrap();
        let edit = Ask::Edit {
            no: no(n),
            title: text("x"),
            body: None,
        };
        let mut raced = EditedAfterRead {
            inner: cycle_handle(&w),
            world: w.clone(),
            edits: 1,
        };
        assert_eq!(
            make(&mut raced, &edit, &mut scope),
            (
                String::new(),
                format!("tehas: the relay did not edit #{n}: another account changed its title or body after the relay read it. Read it again\n"),
                1
            )
        );
        // Read again, unchanged since: the retry is made.
        assert_eq!(make(&mut raced, &edit, &mut scope).2, 0);
        let edits = wrote(&w)
            .into_iter()
            .filter(|w| matches!(w, Write::EditBlueprint { .. }))
            .count();
        assert_eq!(edits, 1);
    }

    #[test]
    fn an_edit_whose_read_fails_is_not_made() {
        use tehas_ports::fake::{BlueprintsOp, Fault, Faulty, Op};
        let w = world();
        let mut scope = State::new(3);
        scope.created.insert(99);
        let site = Faulty::new(FakeSite::new(&w))
            .on(Op::Blueprints(BlueprintsOp::Blueprint), Fault::Unreachable);
        let mut writes = site
            .blueprint_writes(
                &Actor::Ours(tehas_ports::Scope::Cycle),
                Caller::new("relay"),
            )
            .unwrap();
        let edit = Ask::Edit {
            no: no(99),
            title: text("x"),
            body: None,
        };
        let (out, err, rc) = make(&mut *writes, &edit, &mut scope);
        assert_eq!((out.as_str(), rc), ("", 1));
        assert_eq!(
            err,
            format!(
                "tehas: the relay could not read #99 before the edit, and did not edit it: {}\n",
                Fault::Unreachable.outcome().line()
            )
        );
        assert_eq!(wrote(&w), vec![]);
    }

    fn open_ask() -> Ask {
        Ask::Open {
            title: "A new issue".to_string(),
            body: "Its text.".to_string(),
        }
    }

    fn faulty_handle(
        w: &World,
        op: tehas_ports::fake::Op,
        fault: tehas_ports::fake::Fault,
    ) -> Box<dyn BlueprintWrites> {
        use tehas_ports::fake::Faulty;
        Faulty::new(FakeSite::new(w))
            .on(op, fault)
            .blueprint_writes(
                &Actor::Ours(tehas_ports::Scope::Cycle),
                Caller::new("relay"),
            )
            .unwrap()
    }

    #[test]
    fn an_open_that_may_have_been_made_and_was_joins_the_scope() {
        use tehas_ports::fake::{BlueprintsOp, Clock, Fault, Op};
        // The site's clock reads the host's: the issue is made after the ask.
        let w = world().on_clock(Clock::following(|| At::new(tehas_core::time::now())));
        let mut scope = State::new(3);
        let mut writes = faulty_handle(
            &w,
            Op::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: true },
        );
        let (out, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((rc, err.as_str()), (0, ""));
        let n = *scope
            .created
            .iter()
            .next()
            .expect("the issue joined the scope");
        assert!(out.trim_end().ends_with(&format!("/{n}")), "{out}");
        let opens = wrote(&w)
            .into_iter()
            .filter(|w| matches!(w, Write::OpenBlueprint(_)))
            .count();
        assert_eq!(opens, 1);
    }

    #[test]
    fn an_older_issue_of_ours_with_the_same_text_does_not_join_the_scope() {
        use tehas_ports::fake::{BlueprintsOp, Fault, Op};
        // The fake's clock is long before the host's: what it makes is older
        // than the ask, as an issue another cycle made would be.
        let w = world().blueprint(50, |b| b.title("A new issue").body("Its text."));
        let mut scope = State::new(3);
        let mut writes = faulty_handle(
            &w,
            Op::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: false },
        );
        let (_, _, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!(rc, 1);
        assert!(scope.created.is_empty());
    }

    #[test]
    fn an_open_whose_search_gives_other_hits_says_it_may_have_been_opened() {
        use tehas_ports::fake::{BlueprintsOp, Fault, Op};
        // A list that answers without ours: its one hit shares words with
        // the title and is none of ours with this text. The index lags a
        // write the site may have taken, so this settles nothing either:
        // the agent is sent to look, not to a failure that says it could
        // not open. An empty list settles nothing, the test below.
        let w = world().blueprint(70, |b| {
            b.title("A new issue too")
                .body("Another text.")
                .author("alice")
        });
        let mut scope = State::new(3);
        let mut writes = faulty_handle(
            &w,
            Op::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: false },
        );
        let (out, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((out.as_str(), rc), ("", 1));
        assert!(
            err.contains("may have opened the issue")
                && err.contains("its end is not known")
                && err.contains("Look through the open issues for its title before you ask again"),
            "{err}"
        );
        assert!(scope.created.is_empty());
    }

    /// An open the site surely did not take keeps the plain failure.
    #[test]
    fn an_open_the_site_refuses_says_it_could_not_open() {
        use tehas_ports::fake::{BlueprintsOp, Fault, Op};
        use tehas_ports::Refusal;
        let w = world();
        let mut scope = State::new(3);
        let mut writes = faulty_handle(
            &w,
            Op::Blueprints(BlueprintsOp::Open),
            Fault::Refused(Refusal::Unsupported),
        );
        let (out, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((out.as_str(), rc), ("", 1));
        assert!(
            err.starts_with("tehas: the relay could not create the issue: "),
            "{err}"
        );
        assert!(scope.created.is_empty());
    }

    #[test]
    fn an_open_whose_title_search_answers_empty_is_not_settled() {
        use tehas_ports::fake::{BlueprintsOp, Fault, Op};
        // The index lags a write the site may have taken: a title search
        // with nothing in it cannot tell an open that landed from one that
        // did not, as a failed read cannot.
        let w = world();
        let mut scope = State::new(3);
        let mut writes = faulty_handle(
            &w,
            Op::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: false },
        );
        let (_, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!(rc, 1);
        assert!(
            err.contains("may have opened the issue")
                && err.contains("its end is not known")
                && err.contains("Look through the open issues for its title before you ask again"),
            "{err}"
        );
        assert!(scope.created.is_empty());
    }

    #[test]
    fn an_open_whose_match_the_site_does_not_vouch_for_as_ours_is_not_made_again() {
        use tehas_ports::fake::{BlueprintsOp, Clock, Fault, Op};
        // A bot of another name opened the same text since the ask: as a
        // site answers the factory's own while it is not told its id.
        let w = world()
            .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
            .with_account(
                "other-bot",
                tehas_ports::AccountKind::Bot,
                tehas_ports::Standing::Read,
            )
            .blueprint(60, |b| {
                b.title("A new issue").body("Its text.").author("other-bot")
            });
        let mut scope = State::new(3);
        let mut writes = faulty_handle(
            &w,
            Op::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: false },
        );
        let (_, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!(rc, 1);
        assert!(
            err.contains("may have opened the issue")
                && err.contains("Look through the open issues for its title before you ask again"),
            "{err}"
        );
        assert!(scope.created.is_empty());
    }

    #[test]
    fn an_open_no_read_can_settle_says_to_look_before_trying_again() {
        use tehas_ports::fake::{BlueprintsOp, Fault, Faulty, Op};
        let w = world();
        let mut scope = State::new(3);
        let mut writes = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: true },
            )
            .on(Op::Blueprints(BlueprintsOp::Search), Fault::Unreachable)
            .blueprint_writes(
                &Actor::Ours(tehas_ports::Scope::Cycle),
                Caller::new("relay"),
            )
            .unwrap();
        let (_, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!(rc, 1);
        assert!(
            err.contains("may have opened the issue")
                && err.contains("its end is not known")
                && err.contains("Look through the open issues for its title before you ask again"),
            "{err}"
        );
        assert!(scope.created.is_empty());
    }

    const HELD: &str = "tehas: the relay did not open it: an earlier open of this title may have opened the issue, and its end is not known. Look through the open issues for its title before you ask again\n";

    fn opens(w: &World) -> usize {
        wrote(w)
            .into_iter()
            .filter(|w| matches!(w, Write::OpenBlueprint(_)))
            .count()
    }

    /// The scope's unknown open of `open_ask`, made `secs` older.
    fn age(scope: &mut State, secs: i64) {
        let u = scope.unknown.get_mut("A new issue").expect("held");
        u.since -= secs;
    }

    /// A first open that timed out unapplied, once, and whose search finds
    /// none of ours: its title held in `scope`.
    fn held_open(w: &World, scope: &mut State) -> Box<dyn BlueprintWrites> {
        use tehas_ports::fake::{BlueprintsOp, Fault, Faulty, Op};
        let mut writes = Faulty::new(FakeSite::new(w))
            .on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: false },
            )
            .times(1)
            .blueprint_writes(
                &Actor::Ours(tehas_ports::Scope::Cycle),
                Caller::new("relay"),
            )
            .unwrap();
        let (_, err, rc) = make(&mut *writes, &open_ask(), scope);
        assert_eq!(rc, 1);
        assert!(err.contains("its end is not known"), "{err}");
        assert!(scope.unknown.contains_key("A new issue"));
        writes
    }

    #[test]
    fn a_second_open_of_a_title_whose_end_is_not_known_is_refused() {
        let w = world();
        let mut scope = State::new(3);
        let mut writes = held_open(&w, &mut scope);
        let (out, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((out.as_str(), err.as_str(), rc), ("", HELD, 1));
        assert_eq!(opens(&w), 0);
        assert!(scope.created.is_empty());
        assert!(scope.unknown.contains_key("A new issue"));
    }

    #[test]
    fn a_second_open_finds_the_first_made_and_answers_its_link() {
        use tehas_ports::fake::{BlueprintsOp, Clock, Fault, Faulty, Op};
        let w = world().on_clock(Clock::following(|| At::new(tehas_core::time::now())));
        let mut scope = State::new(3);
        let mut writes = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: true },
            )
            .times(1)
            .on(Op::Blueprints(BlueprintsOp::Search), Fault::Unreachable)
            .times(1)
            .blueprint_writes(
                &Actor::Ours(tehas_ports::Scope::Cycle),
                Caller::new("relay"),
            )
            .unwrap();
        let (_, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!(rc, 1);
        assert!(err.contains("its end is not known"), "{err}");
        let (out, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert_eq!(scope.created.len(), 1);
        let n = *scope.created.iter().next().unwrap();
        assert!(out.trim_end().ends_with(&format!("/{n}")), "{out}");
        assert!(scope.unknown.is_empty());
        assert_eq!(opens(&w), 1);
        // Settled, the title opens again as any title does.
        let (_, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert_eq!(opens(&w), 2);
        assert_eq!(scope.created.len(), 2);
    }

    #[test]
    fn a_second_open_goes_through_once_the_first_is_known_not_made() {
        let w = world();
        let mut scope = State::new(3);
        let mut writes = held_open(&w, &mut scope);
        // Under a minute an empty list is the index lagging.
        age(&mut scope, 30);
        let (_, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((err.as_str(), rc), (HELD, 1));
        assert_eq!(opens(&w), 0);
        age(&mut scope, 90);
        let (out, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert!(out.starts_with("https://fake.test/"), "{out}");
        assert_eq!(opens(&w), 1);
        assert!(scope.unknown.is_empty());
        assert_eq!(scope.created.len(), 1);
    }

    #[test]
    fn a_list_without_the_first_open_settles_it_only_after_a_minute() {
        // A list that answers with only another issue in it, as above.
        let w = world().blueprint(70, |b| {
            b.title("A new issue too")
                .body("Another text.")
                .author("alice")
        });
        let mut scope = State::new(3);
        let mut writes = held_open(&w, &mut scope);
        let (_, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((err.as_str(), rc), (HELD, 1));
        assert_eq!(opens(&w), 0);
        assert!(scope.unknown.contains_key("A new issue"));
        age(&mut scope, 120);
        let (_, err, rc) = make(&mut *writes, &open_ask(), &mut scope);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert_eq!(opens(&w), 1);
        assert!(scope.unknown.is_empty());
    }

    #[test]
    fn an_open_of_another_title_goes_through_while_one_is_unknown() {
        let w = world();
        let mut scope = State::new(3);
        let mut writes = held_open(&w, &mut scope);
        let other = Ask::Open {
            title: "Another issue".to_string(),
            body: "Its text.".to_string(),
        };
        let (out, err, rc) = make(&mut *writes, &other, &mut scope);
        assert_eq!((rc, err.as_str()), (0, ""));
        assert!(out.starts_with("https://fake.test/"), "{out}");
        assert_eq!(opens(&w), 1);
        assert_eq!(scope.created.len(), 1);
        assert!(scope.unknown.contains_key("A new issue"));
    }

    #[test]
    fn an_edit_refused_of_a_body_with_a_marker_says_why() {
        use tehas_ports::fake::{BlueprintsOp, Fault, Op};
        use tehas_ports::Refusal;
        let w = World::new().blueprint(99, |b| {
            b.title("t")
                .body("b")
                .marker(tehas_ports::Marker::HoldCleared)
        });
        let mut scope = State::new(3);
        scope.created.insert(99);
        let mut writes = faulty_handle(
            &w,
            Op::Blueprints(BlueprintsOp::Edit),
            Fault::Refused(Refusal::Unsupported),
        );
        let edit = Ask::Edit {
            no: no(99),
            title: None,
            body: text("new"),
        };
        assert_eq!(
            make(&mut *writes, &edit, &mut scope),
            (
                String::new(),
                "tehas: the relay did not edit #99: its body holds a tehas marker, which a cycle may not rewrite\n".to_string(),
                1
            )
        );
    }

    #[test]
    fn a_write_the_site_refuses_is_answered_in_our_words() {
        let w = world();
        let mut scope = State::new(3);
        let ask = Ask::Comment {
            no: no(404),
            body: "x".to_string(),
        };
        let (out, err, rc) = make(&mut *cycle_handle(&w), &ask, &mut scope);
        assert_eq!((out.as_str(), rc), ("", 1));
        assert_eq!(
            err,
            format!(
                "tehas: the relay could not comment #404: {}\n",
                Outcome::NotFound.line()
            )
        );
    }

    #[test]
    fn an_issue_opened_joins_the_cycles_scope_by_the_number_the_site_answers() {
        let w = world();
        let mut scope = State::new(3);
        let open = Ask::Open {
            title: "t".to_string(),
            body: "b".to_string(),
        };
        let (out, _, rc) = make(&mut *cycle_handle(&w), &open, &mut scope);
        assert_eq!(rc, 0);
        let n = *scope.created.iter().next().unwrap();
        assert!(out.trim_end().ends_with(&format!("/{n}")), "{out}");
        assert_eq!(scope.created.len(), 1);
    }

    #[test]
    fn a_request_left_at_the_end_is_answered_1() {
        let d = TestDir::new("relay-end");
        let relay = d.join("relay");
        fs::create_dir(&relay).unwrap();
        request(&relay, "5", &comment_files("3", "hi"));
        let w = world();
        serve_via(
            &relay,
            REPO,
            &AtomicBool::new(true),
            &via(&d, writes_on(&w)),
        );
        assert_eq!(read(relay.join("res.5/rc")), "1\n");
        assert!(relay.join("res.5/done").exists());
        assert_eq!(wrote(&w), vec![]);
    }

    #[test]
    fn answer_request_refuses_what_the_scope_does_not_permit_and_runs_nothing() {
        let d = TestDir::new("relay-refused-runs-nothing");
        let w = world();
        let via = via(&d, writes_on(&w));
        let why = answer_request(
            &fields("comment", Some("4"), None, Some("x")),
            in_time(),
            REPO,
            &via,
        )
        .unwrap_err();
        assert!(
            why.contains("comments only on this cycle's issue #3"),
            "{why}"
        );
        assert_eq!(via.rules.hold().unwrap().run, 0);
        assert_eq!(wrote(&w), vec![]);
    }

    /// The relay asks no token and runs no gh: the write goes through the
    /// port alone.
    #[test]
    fn the_relay_asks_no_token_and_writes_through_the_port() {
        let d = TestDir::new("relay-served");
        let w = world();
        let site = FakeSite::new(&w);
        let via = Via::new(
            Box::new(move |_| {
                site.blueprint_writes(&Actor::Ours(tehas_ports::Scope::Full), Caller::new("relay"))
                    .map(|w| w as Box<dyn BlueprintWrites>)
            }),
            Arc::new(Rules::new(3, false)),
        );
        let (out, err, rc) = answer_request(
            &fields("comment", Some("3"), None, Some("x")),
            in_time(),
            REPO,
            &via,
        )
        .unwrap();
        assert_eq!(rc, 0, "{err}");
        assert!(!err.contains("token"), "{err}");
        assert!(out.ends_with('\n') && out.len() > 1, "{out:?}");
        assert_eq!(wrote(&w).len(), 1, "the note went through the port");
        assert!(!d.join("gh.log").exists(), "{}", read(d.join("gh.log")));
    }

    /// The calls of a request end before its client gives it up, and one that
    /// waited too long behind others is refused unmade.
    #[test]
    fn a_request_ends_inside_the_wait_of_its_client() {
        let client = concat!(env!("CARGO_MANIFEST_DIR"), "/../../host/sandbox/tehas-ask");
        let wait = format!("wait=${{TEHAS_RELAY_WAIT:-{}}}", CLIENT_WAIT.as_secs());
        assert!(read(client.into()).contains(&wait), "{wait}");
        assert!(ANSWER_BY + Duration::from_secs(10) <= CLIENT_WAIT);

        let d = TestDir::new("relay-until");
        let w = world();
        let relay = d.join("relay");
        fs::create_dir(&relay).unwrap();
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (made, heard) = (writes_on(&w), Arc::clone(&asked));
        let via = via(
            &d,
            Box::new(move |until| {
                heard.lock().unwrap().push(until.secs());
                made(until)
            }),
        );
        let now = tehas_core::time::now();
        // The age of each request's `ready`, one of them set to come.
        for (pid, age) in [("1", 0), ("2", 30), ("3", 80), ("4", -900)] {
            request(&relay, pid, &comment_files("3", "hi"));
            let ready = fs::File::open(relay.join(format!("req.{pid}/ready"))).unwrap();
            let at = std::time::UNIX_EPOCH + Duration::from_secs((now - age) as u64);
            ready.set_modified(at).unwrap();
        }
        let stop = AtomicBool::new(false);
        pass(&relay, REPO, &via, &stop);
        let left: Vec<i64> = asked.lock().unwrap().iter().map(|t| t - now).collect();
        let near = |got: i64, want: i64| (want..want + 10).contains(&got);
        assert_eq!(left.len(), 3, "the late one asks for no handle: {left:?}");
        assert!(
            near(left[0], 110) && near(left[1], 80) && near(left[2], 110),
            "{left:?}"
        );
        assert_eq!(read(relay.join("res.3/rc")), "1\n");
        let why = read(relay.join("res.3/err"));
        assert!(why.contains("Nothing was written; ask again"), "{why}");
        assert_eq!(wrote(&w).len(), 3);
    }

    #[test]
    fn a_comment_whose_end_is_not_known_says_so() {
        use tehas_ports::fake::{BlueprintsOp, Fault, Op};
        let w = world();
        let ask = Ask::Comment {
            no: no(3),
            body: "hi".to_string(),
        };
        let maybe = Fault::TimeoutMaybe { applied: false };
        for (fault, unknown) in [(maybe, true), (Fault::Timeout, false)] {
            let mut h = faulty_handle(&w, Op::Blueprints(BlueprintsOp::Comment), fault);
            let (out, err, rc) = make(&mut *h, &ask, &mut State::new(3));
            assert_eq!((out.as_str(), rc), ("", 1));
            assert_eq!(
                err.contains("its end is not known") && err.contains("Read #3 before"),
                unknown,
                "{err}"
            );
        }
    }

    /// On a read-only run the ask reaches no write: the run carries its own
    /// answer, so the case names nothing in the process the other cases
    /// share, and the ask is answered as the container's gh answers a
    /// refused write: empty out, one line in err, status 0, and the cycle's
    /// write count does not rise.
    #[test]
    fn a_read_only_instance_relays_nothing() {
        let d = TestDir::new("relay-read-only");
        let w = world();
        let mut via = via(&d, writes_on(&w));
        via.rules = Arc::new(Rules::new(3, true));
        let (out, err, rc) = answer_request(
            &fields("comment", Some("3"), None, Some("x")),
            in_time(),
            REPO,
            &via,
        )
        .unwrap();
        assert_eq!((out.as_str(), rc), ("", 0));
        assert!(err.contains("read-only: nothing was written"), "{err}");
        assert_eq!(
            via.rules.hold().unwrap().run,
            0,
            "the write was not counted"
        );
        assert_eq!(wrote(&w), vec![], "nothing was written");
    }

    /// The read-only answer of the relay is the run's own, never a name in
    /// the shared process: no case of this file sets or removes the
    /// setting, so a neighbour case can neither see it nor be seen by it.
    #[test]
    fn no_relay_case_moves_the_read_only_name_of_the_process() {
        let text = std::fs::read_to_string(format!("{}/src/relay.rs", env!("CARGO_MANIFEST_DIR")))
            .expect("the relay's own file is readable");
        for verb in ["set_var", "remove_var"] {
            let needle = format!("{verb}(\"TEHAS_READ_ONLY\"");
            assert!(
                !text.contains(needle.as_str()),
                "a relay case moved the read-only name of the process the whole test process shares"
            );
        }
    }

    #[test]
    fn an_answer_no_one_read_is_removed_once_stale() {
        let d = TestDir::new("relay-stale");
        let relay = d.join("relay");
        fs::create_dir(&relay).unwrap();
        let outside = d.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("keep"), "x").unwrap();
        for name in ["res.1", "res.2"] {
            fs::create_dir(relay.join(name)).unwrap();
            fs::write(relay.join(name).join("done"), "").unwrap();
        }
        std::os::unix::fs::symlink(&outside, relay.join("res.3")).unwrap();
        fs::create_dir(relay.join("req.4")).unwrap();
        let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
        for name in ["res.1", "req.4"] {
            fs::File::open(relay.join(name))
                .unwrap()
                .set_modified(hour_ago)
                .unwrap();
        }
        let top = open_dir(&relay).unwrap();
        remove_stale(&relay, &top, Duration::from_secs(60));
        assert!(!relay.join("res.1").exists());
        assert!(relay.join("res.2/done").exists());
        assert!(relay.join("req.4").exists());
        // The link is fresh by its own time; at age zero it goes, never followed.
        remove_stale(&relay, &top, Duration::ZERO);
        assert!(fs::symlink_metadata(relay.join("res.3")).is_err());
        assert!(outside.join("keep").exists());
    }

    /// The ask client of the container (`host/sandbox/tehas-ask`) run to the end for a relay directory, answering 0: its standard output.
    fn asks(relay: &Path, args: &[&str], body: &str) -> String {
        let ask = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../host/sandbox/tehas-ask");
        let mut child = std::process::Command::new(ask)
            .env("TEHAS_RELAY_DIR", relay)
            .env("TEHAS_RELAY_WAIT", "20")
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("the program of the container starts");
        // An ask that reads no body leaves the pipe alone.
        let _ = std::io::Write::write_all(&mut child.stdin.take().unwrap(), body.as_bytes());
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    /// One cycle's relay, served and stopped: what the world was asked to write, and what `run` left.
    fn ask_served<T>(tag: &str, run: impl FnOnce(&Path) -> T) -> (Vec<Write>, T) {
        let d = TestDir::new(tag);
        let w = world();
        let (relay, stop, t) = served(&d, &w);
        let got = run(&relay);
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        (wrote(&w), got)
    }

    #[test]
    fn tehas_ask_opens_through_the_readers_of_the_relay() {
        // The words become the named files, the readers take them into the port, and the link comes back.
        let (writes, out) = ask_served("relay-ask-create", |r| {
            asks(r, &["open", "--title", "T", "--body-file", "-"], "B")
        });
        assert!(
            out.starts_with("https://fake.test/") && out.ends_with('\n'),
            "{out}"
        );
        assert!(matches!(writes.as_slice(), [Write::OpenBlueprint(n)]
                if n.title == "T" && n.body == Body::Text("B".to_string())));
    }

    #[test]
    fn tehas_ask_comments_on_its_cycle_issue() {
        // A comment of the ask client lands as one comment on its own issue.
        let (writes, _) = ask_served("relay-ask-comment", |r| {
            asks(r, &["comment", "3", "--body-file", "-"], "hi")
        });
        assert!(
            matches!(writes.as_slice(), [Write::Comment { on, body, .. }]
                if *on == no(3) && *body == Body::Text("hi".to_string()))
        );
    }

    #[test]
    fn tehas_ask_edits_the_issue_it_created() {
        // The number on the link open printed names the issue the cycle edits.
        let (writes, n) = ask_served("relay-ask-edit", |r| {
            let made = asks(r, &["open", "--title", "t", "--body-file", "-"], "b");
            let n = made.trim_end().rsplit('/').next().unwrap().to_string();
            asks(r, &["edit", &n, "--title", "New"], "");
            n
        });
        let [Write::OpenBlueprint(o), Write::EditBlueprint {
            no: e, title, body, ..
        }] = writes.as_slice()
        else {
            panic!("an open then its edit: {writes:?}")
        };
        assert_eq!(o.title, "t");
        assert_eq!(o.body, Body::Text("b".to_string()));
        assert_eq!(e, &no(n.parse().unwrap()));
        assert_eq!(title.as_deref(), Some("New"));
        assert_eq!(body, &None);
    }
}
