//! The files an issue or a reply links: who may attach, how much an issue is
//! given and what each file is. Every link, name and byte here is the input of
//! anyone who can write on the issue.
//!
//! This process holds no token and fetches nothing on its own word. What an
//! issue is given is what the site's own attachments answer lists, brought
//! down through the adapter host's socket as this program's own caller with
//! read scope alone. No link rule stands here any more: a text holds no
//! known link except what that answer lists, so a link the site does not
//! list is never fetched and stands nowhere. The links an approval record
//! holds are read from the record, and what the site does not list of them
//! is named left out, with its place in the record. The served
//! read of `issue_entry` starts no child either: it is one ask of the
//! operator's tickets port. What was fetched is read by this program run again as a
//! child: no token and no other environment, and the same 60 seconds of a read
//! or a fetch, and a child that gives no answer stops the start.
//!
//! Every name a file is given here is made here, from a count and an extension
//! of a closed list. Nothing of a link names a place on the disk.

use crate::comments;
use crate::given::{self, AsLeaf, Linked, Ordered};
use crate::manifest::{self, Given};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::num::NonZeroU64;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use tehas_core::call;
use tehas_ports::{Actor, Caller, Depth, Outcome, Relation, Scope, Site, TicketKey, Tickets};
use tehas_ports::{Attachment, AttachmentId, Blueprints, Cite, Ref, Unread};

const LIMIT: i64 = 10 * 1024 * 1024;
const MOST_IMAGES: i64 = 8;

const OVER: &str = "Over the 10 MB limit of an issue.";
const NOT_READ: &str = "the issue could not be read for its images";
const NOT_WRITTEN: &str = "the issue's images could not be written";

/// Why a link of an issue in a private repository is left out where its fetch
/// failed: the code host does not give such a file to the factory's token
/// (tehas-app/tehas-plugin-github#331).
const PRIVATE: &str = "Not fetched: the repository is private, and the code host does not give its files to the factory.";

const NOT_OPENED: &str = "The issue was not opened by an owner, member or collaborator, and its label was not applied by an allowed account.";

/// A blueprints handle, read by the program's own caller.
pub type Handle = Box<dyn Blueprints + Send>;
const NOT_REPLY: &str = "The reply was not written by an allowed account.";
pub(crate) const NOT_LISTED: &str = "The site does not list this link among the issue's files.";
/// The other fault, said apart: where no adapter host answers, no list was
/// ever asked, so no claim that the site lists nothing may stand.
pub(crate) const NO_HOST: &str = "No adapter host answers for this instance, so the site's list of the issue's files was never read.";
/// The third fault, said apart: the site could not be asked at all, so the
/// claim that it listed nothing may no more stand than a claim of a list.
pub(crate) const NOT_ASKED: &str = "The files could not be asked for";

/// The checker's word of a files ask that faulted: that the files could not
/// be asked for, with the reason the port gave, and never the not-listed
/// sentence.
pub(crate) fn asked_said(why: &Outcome) -> String {
    format!("{NOT_ASKED}: {}.", why.line())
}

/// What the instance gives a cycle: the issue's images, or none.
#[derive(Clone, Copy)]
pub struct Wants {
    pub images: bool,
}

impl Wants {
    pub fn of(images: &str) -> Wants {
        Wants {
            images: images != "0",
        }
    }

    /// Why a link that gives no image is left out.
    fn other(self) -> &'static str {
        if self.images {
            "Not a png, jpg, webp or gif image."
        } else {
            "This instance gives a cycle no images."
        }
    }
}

fn is_image_ext(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif")
}

/// The extension a link's name says, or None for a pasted file, which has no
/// name and is only ever an image.
pub fn link_ext(link: &str) -> Option<String> {
    let pasted = link
        .strip_prefix("https://github.com/")
        .is_some_and(|rest| rest.contains("/assets/"));
    if pasted {
        return None;
    }
    let name = link.rsplit('/').next().unwrap_or(link);
    let name = name.split('?').next().unwrap_or(name);
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    Some(ext.to_ascii_lowercase())
}

/// The status a fetch answers with when the bytes are over the cap of one
/// fetch.
const TOO_BIG: i32 = 63;

/// Why there is no room for one more file.
#[derive(Debug, PartialEq)]
enum Full {
    /// As many files as the limit allows.
    Count,
    /// No bytes left.
    Bytes,
}

/// The bytes left for one more file: `count` files of at most `most` are held,
/// using `used` of `limit` bytes. The count is asked first.
fn room(count: i64, most: i64, used: i64, limit: i64) -> Result<i64, Full> {
    if count >= most {
        return Err(Full::Count);
    }
    let left = limit - used;
    if left <= 0 {
        return Err(Full::Bytes);
    }
    Ok(left)
}

/// One left-out entry: the reason a person reads, with the byte of `text`
/// the link stands at. A link read from a record keeps its place too: the
/// record is the text the links stand in.
fn left_said(link: &str, why: &str, source: &str, text: &str) -> Ordered {
    let at = text.find(link).unwrap_or(0);
    manifest::left(
        link,
        &format!("{why} Its place in the text: byte {at}."),
        source,
    )
}

fn rm_f(path: &str) {
    let _ = fs::remove_file(path);
}

fn rm_rf(path: &str) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn chmod(path: &str, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// Why a child run of this program gave no answer. The word is its refusal
/// (unreadable, unwritable), timeout, crashed or absent, or empty: also for
/// an answer without the fields of its verb.
#[derive(Debug, PartialEq)]
pub struct Failure {
    pub word: &'static str,
    pub why: String,
}

impl Failure {
    /// The words of it that the issue is told.
    fn told(&self) -> &'static str {
        match self.word {
            "absent" => "the checker is not installed",
            "unreadable" => "the file could not be read",
            "timeout" => "the checker gave no answer in time",
            _ => "the checker gave no answer that reads",
        }
    }
}

/// What this module asks of the world.
pub trait Net {
    /// Bring a listed attachment down into a file of at most `most` bytes:
    /// 0 the bytes are there, [`TOO_BIG`] over the cap of a fetch,
    /// 1 nothing came and [`Net::why`] says the host's word of it.
    fn fetch(&self, link: &str, file: &str, most: i64) -> i32;
    /// `attach sniff` run as a child on a file, for what its bytes say.
    fn sniff(&self, file: &str) -> Result<Sniffed, Failure>;
    /// The links of `text` the site's own attachments answer lists: these,
    /// and no others, may be fetched. Where the site could not be asked,
    /// the answer is empty and [`Net::ask_said`] says why; an empty list
    /// from a site that answered is its word that it lists nothing.
    fn listed(&self, text: &str) -> Vec<String>;
    /// The attachments the site answered, so a fetch can name the one it asks.
    fn told(&self, _held: &[Attachment]) {}
    /// Keep the blueprints handle the fetches go through.
    fn open(&self, _blues: Handle) {}
    /// The host's words of the fetch that last failed, empty where there is
    /// nothing to add.
    fn why(&self) -> String {
        String::new()
    }
    /// The words of a list ask of the issue's files that faulted, empty
    /// where every ask answered or none was ever made. Where these words
    /// stand, no list was offered and nothing may be fetched.
    fn ask_said(&self) -> String {
        String::new()
    }
}

#[derive(Default)]
struct Port {
    blues: Option<Handle>,
    ids: HashMap<String, AttachmentId>,
    why: String,
    ask_why: String,
}

/// The adapter host's socket and this program as a child.
pub struct Children<'a> {
    pub program: &'a str,
    pub(crate) wait: Duration,
    port: Mutex<Port>,
}

impl<'a> Children<'a> {
    pub fn new(program: &'a str) -> Children<'a> {
        Children {
            program,
            wait: ASK_WAIT,
            port: Mutex::new(Port::default()),
        }
    }

    fn port(&self) -> std::sync::MutexGuard<'_, Port> {
        self.port.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Net for Children<'_> {
    fn fetch(&self, link: &str, file: &str, most: i64) -> i32 {
        fetch_in(&mut self.port(), link, file, most)
    }

    fn listed(&self, text: &str) -> Vec<String> {
        let mut port = self.port();
        let held = port.blues.as_ref().map(|blues| blues.attachments_in(text));
        match held {
            Some(Ok(held)) => {
                port.ask_why.clear();
                port.ids = held
                    .iter()
                    .map(|a| (a.link.as_str().to_string(), a.id.clone()))
                    .collect();
                held.iter().map(|a| a.link.as_str().to_string()).collect()
            }
            Some(Err(why)) => {
                // A faulted ask is not an empty answer: no list is offered,
                // so nothing is fetched, and the reason stands said.
                port.ask_why = asked_said(&why);
                Vec::new()
            }
            None => Vec::new(),
        }
    }

    fn ask_said(&self) -> String {
        self.port().ask_why.clone()
    }

    fn told(&self, held: &[Attachment]) {
        self.port().ids = held
            .iter()
            .map(|a| (a.link.as_str().to_string(), a.id.clone()))
            .collect();
    }

    fn open(&self, blues: Handle) {
        self.port().blues = Some(blues);
    }

    fn why(&self) -> String {
        self.port().why.clone()
    }

    fn sniff(&self, file: &str) -> Result<Sniffed, Failure> {
        sniffed(&run_attach(
            self.program,
            "sniff",
            &[file.to_string()],
            self.wait,
        )?)
    }
}

/// One attachment down to the file, by the id the site gave for its link.
fn fetch_in(port: &mut Port, link: &str, file: &str, most: i64) -> i32 {
    let id = port.ids.get(link).cloned();
    if port.blues.is_none() || id.is_none() {
        port.why = "the site lists no attachment of this link".to_string();
        return 1;
    }
    let (Some(blues), Some(id)) = (port.blues.as_mut(), id) else {
        return 1;
    };
    let mut out = match fs::File::create(file) {
        Ok(out) => out,
        Err(e) => {
            port.why = e.to_string();
            return 1;
        }
    };
    match blues.fetch(&id, most as u64, &mut out) {
        Ok(()) => 0,
        Err(Outcome::Unread(Unread::TooLarge)) => TOO_BIG,
        Err(other) => {
            port.why = other.line().to_string();
            1
        }
    }
}

/// How long one verb that fetches nothing may take.
const ASK_WAIT: Duration = Duration::from_secs(60);

/// One verb that fetches nothing, for a child that holds nothing: only
/// PATH. Its answer is the one line it printed within `wait`, once that
/// says api 1, ok and the verb; [`sniffed`] reads the fields from it.
fn run_attach(
    program: &str,
    verb: &str,
    args: &[String],
    wait: Duration,
) -> Result<String, Failure> {
    if !tehas_core::file::runnable(Path::new(program)) {
        return Err(Failure {
            word: "absent",
            why: format!("attach: absent: {program} is not an executable file"),
        });
    }
    let mut child = Command::new(program);
    child.arg(verb).args(args).env_clear();
    if let Ok(path) = std::env::var("PATH") {
        child.env("PATH", path);
    }
    let ran = call::read_grace(child, wait, Duration::from_secs(2));
    let rc = match ran.status {
        None if ran.not_started() => 127,
        // One that was not read to its end ran out of its time as well.
        None => 124,
        Some(0) if ran.unread => 124,
        Some(rc) => rc,
    };
    let out = ran.out + &ran.err;
    let text = out.trim_end_matches('\n');
    if rc == 0 && !text.contains('\n') {
        let answer: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        if answer["api"] == 1 && answer["ok"] == true && answer["verb"] == verb {
            return Ok(text.to_string());
        }
    }
    Err(failed(verb, rc, out.as_bytes()))
}

/// The line a log is told, as the shell cut it: the first line, in bytes,
/// control characters made '?', and which failure it was.
fn failed(verb: &str, rc: i32, out: &[u8]) -> Failure {
    let line = out.split(|b| *b == b'\n').next().unwrap_or(out);
    let word = match rc {
        1 if line.starts_with(b"attach: unreadable:") => "unreadable",
        1 if line.starts_with(b"attach: unwritable:") => "unwritable",
        124 | 137 => "timeout",
        101 => "crashed",
        _ => "",
    };
    let clean: Vec<u8> = line
        .iter()
        .take(300)
        .map(|b| if *b < 32 || *b == 127 { b'?' } else { *b })
        .collect();
    Failure {
        word,
        why: format!(
            "attach: {verb} exited {rc}: {}",
            String::from_utf8_lossy(&clean)
        ),
    }
}

#[cfg(test)]
pub fn failed_for_test(rc: i32, out: &[u8]) -> Failure {
    failed("sniff", rc, out)
}

#[cfg(test)]
pub fn run_attach_for_test(program: &str, wait: Duration) -> Result<String, Failure> {
    run_attach(program, "sniff", &[], wait)
}

/// What `attach sniff` answered of a file: its size, its sum and the image
/// its first bytes say.
#[cfg_attr(test, derive(Debug))]
pub struct Sniffed {
    bytes: i64,
    sha256: String,
    image: Option<String>,
}

// --- The answer lines, read as the shell read them -------------------------------
//
// Each field is read whatever its shape: one that is not there, null or of
// another type reads as empty or none, as `.field` of jq read it.

/// Text, or empty.
fn text_or_empty<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Value::deserialize(d)?
        .as_str()
        .unwrap_or_default()
        .to_string())
}

/// Text, or none.
fn text_or_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Value::deserialize(d)?.as_str().map(String::from))
}

/// A whole number of i64, or none.
fn whole_or_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(Value::deserialize(d)?.as_i64())
}

/// The answer's line read into its type. The line is read as a document
/// first, so a key written twice keeps its last value as it did. A line that
/// is no object, or no JSON at all, reads every field as not there.
fn answer_line<T: DeserializeOwned + Default>(line: &str) -> T {
    match serde_json::from_str(line) {
        Ok(doc @ Value::Object(_)) => T::deserialize(doc).unwrap_or_default(),
        _ => T::default(),
    }
}

/// The fields of an answer of `attach sniff`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct SniffAnswer {
    #[serde(deserialize_with = "whole_or_none")]
    bytes: Option<i64>,
    #[serde(deserialize_with = "text_or_empty")]
    sha256: String,
    #[serde(deserialize_with = "text_or_none")]
    image: Option<String>,
}

/// The answer of `attach sniff`, or a failure when it holds no size or no
/// sum of 64 hex digits. A field of another shape is read as the shell read
/// it: an image that is not text is none.
pub fn sniffed(line: &str) -> Result<Sniffed, Failure> {
    let a: SniffAnswer = answer_line(line);
    let hex = a.sha256.len() == 64
        && a.sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    match a.bytes {
        Some(bytes) if bytes >= 0 && hex => Ok(Sniffed {
            bytes,
            sha256: a.sha256,
            image: a.image,
        }),
        _ => Err(Failure {
            word: "",
            why: "attach: sniff answered without its fields".to_string(),
        }),
    }
}

/// The images a directory holds so far, and their bytes.
#[derive(Default)]
pub struct Counts {
    pub count: i64,
    pub used: i64,
}

/// One run of the rules over the links of an issue or of a reply.
pub struct Take<'a> {
    pub net: &'a dyn Net,
    pub dir: &'a str,
    pub wants: Wants,
    pub approved: bool,
    pub who: &'a str,
    pub n: Counts,
    pub images: Vec<Ordered>,
    pub left: Vec<Ordered>,
    pub names: HashMap<String, Option<String>>,
    /// The code host says the repository is private: a link whose fetch
    /// fails is left out, and the start goes on without it.
    pub private: bool,
}

impl Take<'_> {
    fn part(&self) -> String {
        format!("{}/.part", self.dir)
    }

    fn leave(&mut self, l: &Linked, reason: &str) {
        self.left.push(manifest::left(&l.link, reason, &l.source));
    }

    /// Why a link is not taken on its author's word and the approval's. A reply
    /// was taken as the answer only from an allowed account, and the caller says
    /// so.
    fn refused(&self, l: &Linked) -> Option<&'static str> {
        if l.source == "body" {
            let member = matches!(self.who, "OWNER" | "MEMBER" | "COLLABORATOR");
            (!self.approved && !member).then_some(NOT_OPENED)
        } else {
            (!self.approved).then_some(NOT_REPLY)
        }
    }

    /// Fetch the links into the directory, in order. Err, with the reason, when
    /// a link could not be fetched or written and nothing may start.
    pub fn all(&mut self, links: &[Linked]) -> Result<(), String> {
        for l in links {
            self.one(l)?;
        }
        Ok(())
    }

    fn one(&mut self, l: &Linked) -> Result<(), String> {
        if let Some(why) = self.refused(l) {
            self.leave(l, why);
            return Ok(());
        }
        let ext = self
            .names
            .get(&l.link)
            .map_or_else(|| link_ext(&l.link), |n| n.as_deref().and_then(link_ext));
        // A name that says another kind is left out before anything is fetched;
        // one that says an image, or no name, is judged by its bytes.
        if self.wants.images && ext.is_none_or(|ext| is_image_ext(&ext)) {
            return self.image(l);
        }
        self.leave(l, self.wants.other());
        Ok(())
    }

    /// One link's bytes into .part. What was written of a file that did not
    /// come whole goes at once: nothing after this reads it as the file.
    fn fetch(&self, link: &str, most: i64) -> i32 {
        let part = self.part();
        rm_f(&part);
        let rc = self.net.fetch(link, &part, most);
        if rc != 0 {
            rm_f(&part);
        }
        rc
    }

    /// A fetch that gave no bytes stops the start with its words, except in
    /// a private repository: there the code host gives the factory no file
    /// at all, so the link is left out with that reason, the host's words
    /// beside it, and the start goes on.
    fn unfetched(&mut self, l: &Linked) -> Result<(), String> {
        if !self.private {
            return Err(self.not_fetched(l));
        }
        let why = self.net.why();
        let reason = if why.is_empty() {
            PRIVATE.to_string()
        } else {
            format!("{PRIVATE} The fetch said: {why}.")
        };
        self.leave(l, &reason);
        Ok(())
    }

    /// The words of a fetch that gave no bytes: the host's own, where the
    /// fetcher has any.
    fn not_fetched(&self, l: &Linked) -> String {
        let why = self.net.why();
        if why.is_empty() {
            format!("{} could not be fetched", l.link)
        } else {
            format!("{} could not be fetched: {why}", l.link)
        }
    }

    fn sniff(&self, link: &str) -> Result<Sniffed, String> {
        self.net.sniff(&self.part()).map_err(|f| {
            // The issue is told in fixed words: a path of the host stands in the others,
            // which go to the cycle's log.
            eprintln!("{link}: {}", f.why);
            format!("{link} could not be checked ({})", f.told())
        })
    }

    /// Move a checked file into the directory under the name made for it.
    fn place(&self, from: &str, name: &str) -> Result<(), String> {
        let to = format!("{}/{name}", self.dir);
        fs::rename(from, &to)
            .and_then(|()| chmod(&to, 0o644))
            .map_err(|_| NOT_WRITTEN.to_string())
    }

    fn image(&mut self, l: &Linked) -> Result<(), String> {
        let other = self.wants.other();
        let left = match room(self.n.count, MOST_IMAGES, self.n.used, LIMIT) {
            Ok(left) => left,
            Err(Full::Count) => {
                self.leave(l, &format!("More than {MOST_IMAGES} images."));
                return Ok(());
            }
            Err(Full::Bytes) => {
                self.leave(l, OVER);
                return Ok(());
            }
        };
        match self.fetch(&l.link, left) {
            0 => {}
            TOO_BIG => {
                self.leave(l, OVER);
                return Ok(());
            }
            _ => return self.unfetched(l),
        }
        let s = self.sniff(&l.link)?;
        if s.bytes > left {
            self.leave(l, OVER);
            return Ok(());
        }
        // A named file too: the bytes say what it is, never the name.
        let Some(ext) = s.image else {
            self.leave(l, other);
            return Ok(());
        };
        self.n.count += 1;
        self.n.used += s.bytes;
        let name = format!("image-{}.{ext}", self.n.count);
        self.place(&self.part(), &name)?;
        self.images.push(manifest::given(&Given {
            file: &name,
            link: &l.link,
            kind: &format!("image/{}", ext.replacen("jpg", "jpeg", 1)),
            bytes: s.bytes,
            sha256: &s.sha256,
            source: &l.source,
        }));
        Ok(())
    }
}

/// What `attach issue` is told.
pub struct IssueRun<'a> {
    pub issue: &'a str,
    pub dir: &'a str,
    pub repo: &'a str,
    pub approved: &'a str,
    pub record: &'a str,
    pub wants: Wants,
    /// The answer the caller already read for the issue; empty when it read none.
    pub data: &'a str,
}

/// The answer a caller that read the issue gives as `IssueRun::data`: the two
/// fields `issue` reads of GitHub's answer, the text as the site holds it
/// (None for none) and how its author stands to the project in GitHub's word.
/// The one owner of their names on the caller's side.
pub fn issue_input(body: Option<&str>, association: &str) -> String {
    serde_json::json!({"author_association": association, "body": body}).to_string()
}

/// The tries a site fault is given before the read says it had no answer,
/// as the reads beside it are. A read is safe to make again, and a start
/// whose files were approved is not refused on one passing fault. No wait
/// between: the ask goes to the operator's host, which holds its own limit
/// and budget for one request.
const SITE_TRIES: u32 = 3;

/// The words the checker reads for how an author stands to the project, in
/// the one answer shape `issue_input` gives. An author the site says
/// nothing about, or stands outside, is no member.
fn relation_word(relation: Option<Relation>) -> &'static str {
    match relation {
        Some(Relation::Owner) => "OWNER",
        Some(Relation::Member) => "MEMBER",
        Some(Relation::Collaborator) => "COLLABORATOR",
        _ => "",
    }
}

/// The issue read of the operator's site kept: the tickets port's `ticket`
/// of the number, answered in `issue_input`'s shape. None when the site
/// names no such issue, which is a refusal and final at one ask; when the
/// answer carries no text the site holds; or when every one of
/// `SITE_TRIES` tries ended in a site fault.
fn read_issue_from_site(tickets: &mut dyn Tickets, issue: &str) -> Option<String> {
    let number = issue.parse::<u64>().ok()?;
    let key = TicketKey::Number(NonZeroU64::new(number)?);
    let mut tries = 0;
    while tries < SITE_TRIES {
        tries += 1;
        match tickets.ticket(&key, Depth::Cut { notes: 0 }, None) {
            Ok(found) => {
                // The text as the site holds it, our markers in it: the same
                // body the approval's record of links was made of.
                let body = found.raw?;
                let who = relation_word(found.digest.author_relation);
                return Some(issue_input(Some(&body), who));
            }
            // The site's word that the issue is not there: asking again
            // answers the same, so this is the read's end at once.
            Err(Outcome::NotFound) => return None,
            // Any other stopped read is the site's fault, worth another try
            // until the bound of `SITE_TRIES`.
            Err(why) if why.sites_fault() => {}
            Err(_) => return None,
        }
    }
    None
}

fn ticket(n: u64) -> Cite {
    Cite::Ticket(Ref::Here(TicketKey::Number(NonZeroU64::new(n).unwrap())))
}

/// Remake the directory from the issue's text, with a manifest.json. Err, with
/// the reason, when the issue's images cannot be given and nothing may start.
pub fn issue(run: &IssueRun, net: &dyn Net) -> Result<(), String> {
    issue_read(run, net, None, &mut None, false)
}

/// `issue` with the operator's site kept: where the caller read no answer
/// for the issue, the read is the tickets port's `ticket` of `tickets`, not
/// a run of the command line tool. A refusal of the site and its word that
/// the issue is not there answer the read as nothing at once; a site fault
/// is tried `SITE_TRIES` times. Each leaves the empty directory and the
/// same reason the failed read always gave. Its files are the `attachments` answer.
/// `private` is the code host's word that the repository is private: a
/// link whose fetch fails is then left out, and the start goes on.
pub fn issue_served(
    run: &IssueRun,
    net: &dyn Net,
    tickets: &mut dyn Tickets,
    blues: &mut Option<Handle>,
    private: bool,
) -> Result<(), String> {
    issue_read(run, net, Some(tickets), blues, private)
}

/// The entry of the `attach issue` verb, one function a law can drive.
/// The environment `lookup` and the instance `home` settle the branch, by
/// the rule every opener follows: where no adapter host is installed for
/// this home, the caller's own answer carries the issue, and
/// where the host is installed the socket directory `adapter_sock_dir`
/// settles decides: none named, the same; one named, `connect`
/// opens the operator's site there and the read is the tickets port's,
/// through [`issue_served`]. A refusal of the branch is said in the words
/// the host or the drop in gave, and no reader of our own stands behind
/// it: the refusal names it and the command answers nothing fetched.
/// The opening of the operator's site at the settled socket directory,
/// given to the entry so a law drives the answers a host would give.
type SiteOpener<'a> = dyn Fn(
    &dyn Fn(&str) -> Option<String>,
    Option<&std::path::Path>,
    &str,
) -> Result<Box<dyn Site>, String>;

/// The operator's site, where the instance has one: the branch every opener
/// follows, settled by `lookup`, `home` and `connect`. A refusal is said in
/// the words the host or the drop in gave, and no reader of ours stands
/// behind either answer.
fn operator_at(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    connect: &SiteOpener,
) -> Result<Option<Box<dyn Site>>, String> {
    if !tehas_core::features::adapter_installed_in(lookup, home) {
        return Ok(None);
    }
    match tehas_core::features::adapter_sock_dir(lookup)? {
        None => Ok(None),
        Some(dir) => connect(lookup, home, &dir).map(Some),
    }
}

/// One blueprints handle for this program's own caller, with read scope
/// alone: what it may read, and nothing more. An opening the site refuses
/// is a failed ask, not an empty answer: it is said as the read says it.
fn as_attach(by: &dyn Site) -> Result<Handle, String> {
    by.blueprints(&Actor::Ours(Scope::Read), Caller::new("attach"))
        .map_err(|_| NOT_READ.to_string())
}

pub fn issue_entry(
    run: &IssueRun,
    net: &dyn Net,
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    connect: &SiteOpener,
) -> Result<(), String> {
    match operator_at(lookup, home, connect)? {
        None => issue_read(run, net, None, &mut None, false),
        Some(site) => {
            // A refused opening is a failed ask, not an empty answer: the
            // start is held with the reason the read gives.
            let mut blues = Some(as_attach(site.as_ref())?);
            net.open(as_attach(site.as_ref())?);
            let private = private(site.as_ref());
            match site.tickets(&Actor::Ours(Scope::Read), Caller::new("attach")) {
                Ok(mut tickets) => issue_served(run, net, tickets.as_mut(), &mut blues, private),
                Err(_) => Err("no site serves the tickets port".to_string()),
            }
        }
    }
}

/// Whether the code host says the repository is private, through this
/// program's own caller with read scope. A read that fails says nothing:
/// a fetch that fails then stops the start, as for a public one.
fn private(by: &dyn Site) -> bool {
    by.code_host(&Actor::Ours(Scope::Read), Caller::new("attach"))
        .and_then(|mut host| host.facts())
        .is_ok_and(|facts| !facts.public)
}

pub(crate) fn issue_read(
    run: &IssueRun,
    net: &dyn Net,
    site: Option<&mut dyn Tickets>,
    blues: &mut Option<Handle>,
    private: bool,
) -> Result<(), String> {
    // The reason of a read that gave no answer: the same words as ever.
    let not_read = || NOT_READ.to_string();
    // The refresh note's link: the site's own page, where a handle stands.
    let no = run.issue.parse::<u64>().ok().and_then(NonZeroU64::new);
    let link = no.and_then(|no| site.as_ref()?.link(&ticket(no.get())));
    let dir = run.dir;
    rm_rf(dir)
        .and_then(|()| fs::create_dir_all(dir))
        .map_err(|_| "the directory for the issue's images could not be made".to_string())?;

    // One start asks for the issue once, whatever it is asked for. When
    // the read gives nothing the directory is left as the empty one made above.
    let read;
    let data = if run.data.trim_end_matches('\n').is_empty() {
        read = match site {
            Some(tickets) => read_issue_from_site(tickets, run.issue).ok_or_else(not_read)?,
            None => return Err(not_read()),
        };
        read.as_str()
    } else {
        run.data
    };
    let answer: Value = serde_json::from_str(data).map_err(|_| not_read())?;
    if !answer.is_object() || !(answer["body"].is_null() || answer["body"].is_string()) {
        return Err(not_read());
    }

    // A failed ask is not an empty answer: where the read of the issue's
    // files faults, the start is held with the reason the read always
    // gave; only an answer that names no files says nothing, and the
    // site's list for the text alone may yet name files.
    let files = match blues.as_mut().zip(no) {
        Some((bp, no)) => match bp.attachments(no.into()) {
            Ok(w) => {
                let held = w.into_items();
                (!held.is_empty()).then_some(held)
            }
            Err(_) => return Err(not_read()),
        },
        None => None,
    };
    let names = files
        .iter()
        .flatten()
        .map(|a| (a.link.as_str().to_string(), a.name.clone()))
        .collect();

    // Where the ask faulted, its own words stand, with the reason: a fault
    // is never told as the site listing nothing. Where no handle stands, no
    // host answered at all: the name a person reads says the host is silent.
    let why_of = || -> String {
        let said = net.ask_said();
        if !said.is_empty() {
            said
        } else if blues.is_some() {
            NOT_LISTED.to_string()
        } else {
            NO_HOST.to_string()
        }
    };
    // The links the fetches may take: what the site's own attachments answer
    // lists, told to the net so a fetch names the right one.
    let listed_of = |text: &str| -> Vec<String> {
        match &files {
            Some(held) => {
                net.told(held);
                held.iter().map(|a| a.link.as_str().to_string()).collect()
            }
            None => net.listed(text),
        }
    };
    // The links as the approval saw them, with a record: no record of which
    // links were approved is no ground to fetch any. The body's links are
    // the site's list for the text and nothing else: a link the site does
    // not list is not known here, so a body names nothing left out.
    let (approval, links, left_out) = if run.record.is_empty() {
        let body = answer["body"].as_str().unwrap_or_default();
        let listed = listed_of(body);
        let links: Vec<Linked> = listed
            .iter()
            .map(|link| Linked {
                source: "body".to_string(),
                link: link.clone(),
            })
            .collect();
        (Ordered::Null, links, Vec::new())
    } else {
        let values = given::values_of(run.record).map_err(|_| not_read())?;
        let record = values
            .first()
            .filter(|r| r.is_object())
            .ok_or_else(not_read)?;
        let plain = |key: &str| record[key].as_leaf();
        let approval = Ordered::map([
            ("at", plain("at")),
            ("by", plain("by")),
            ("how", plain("how")),
        ]);
        let all = given::record_links(record);
        let record_text = fs::read_to_string(run.record).unwrap_or_default();
        let wanted = listed_of(&record_text);
        let held_of = |l: &Linked| wanted.contains(&l.link);
        let links = all.iter().filter(|l| held_of(l)).cloned().collect();
        let left_out = all
            .iter()
            .filter(|l| !held_of(l))
            .map(|l| left_said(&l.link, &why_of(), &l.source, &record_text))
            .collect();
        (approval, links, left_out)
    };
    // Nothing to fetch: the manifest says which word stands. Only a site
    // that answered and listed nothing may be told as holding no file; a
    // faulted ask and a silent host say themselves, never the empty list.
    let unavailable = if links.is_empty() && left_out.is_empty() {
        let said = net.ask_said();
        if !said.is_empty() {
            Ordered::text(&said)
        } else if blues.is_none() {
            Ordered::text(NO_HOST)
        } else {
            Ordered::text(manifest::NO_LINKS)
        }
    } else {
        Ordered::Null
    };

    let mut take = Take {
        net,
        dir,
        wants: run.wants,
        approved: run.approved == "approved",
        who: answer["author_association"].as_str().unwrap_or_default(),
        n: Counts::default(),
        images: Vec::new(),
        left: Vec::new(),
        names,
        private,
    };
    take.all(&links)?;
    take.left.extend(left_out);

    let written = || NOT_WRITTEN.to_string();
    let number: Value = serde_json::from_str(run.issue).map_err(|_| written())?;
    let comments = if run.record.is_empty() {
        None
    } else {
        write_comments(dir, run.record, &number, run.repo, link.as_ref())
            .map_err(|()| written())?
            .map(|(entry, _)| entry)
    };
    let manifest = manifest::of_issue(
        take.images,
        take.left,
        Some(unavailable),
        number,
        approval,
        comments,
    );
    let path = format!("{dir}/manifest.json");
    fs::write(&path, manifest.pretty()).map_err(|_| written())?;
    rm_f(&format!("{dir}/.part"));
    chmod(dir, 0o755)
        .and_then(|()| chmod(&path, 0o644))
        .map_err(|_| written())
}

/// The manifest entry of comments.json, and how many items it holds and dropped.
type Written = (Ordered, (usize, usize));

/// comments.json of an approval record into <dir>, its manifest entry and the
/// blob's counts; None when the record gives no comments.
fn write_comments(
    dir: &str,
    record: &str,
    issue: &Value,
    repo: &str,
    link: Option<&tehas_ports::WebLink>,
) -> Result<Option<Written>, ()> {
    let values = given::values_of(record).map_err(|_| ())?;
    let Some(r) = values.first().filter(|r| r.is_object()) else {
        return Err(());
    };
    let Some(b) = comments::blob(r, issue.as_u64().ok_or(())?, repo, link) else {
        return Ok(None);
    };
    let path = format!("{dir}/{}", comments::FILE);
    fs::write(&path, &b.text)
        .and_then(|()| chmod(&path, 0o644))
        .map_err(|_| ())?;
    let entry = Ordered::map([
        ("file", Ordered::text(comments::FILE)),
        ("bytes", Ordered::Num(b.bytes.into())),
        ("sha256", Ordered::text(&b.sha256)),
    ]);
    Ok(Some((entry, (b.count, b.dropped))))
}

/// What `attach comments` is told.
pub struct CommentsRun<'a> {
    pub issue: &'a str,
    pub dir: &'a str,
    pub record: &'a str,
    pub repo: &'a str,
}

/// Remake <dir> with the comments of the record and a manifest that lists no
/// file: what a retry is given when the instance gives a cycle no images.
/// Answers how many comments the blob holds and how many it
/// dropped; Err with the reason nothing may start.
pub fn comments_only(run: &CommentsRun) -> Result<(usize, usize), String> {
    let written = || NOT_WRITTEN.to_string();
    let dir = run.dir;
    let number: Value = serde_json::from_str(run.issue).map_err(|_| written())?;
    let values = given::values_of(run.record).map_err(|_| written())?;
    let record = values
        .first()
        .filter(|r| r.is_object())
        .ok_or_else(written)?;
    rm_rf(dir)
        .and_then(|()| fs::create_dir_all(dir))
        .map_err(|_| "the directory for the issue's comments could not be made".to_string())?;
    let given = write_comments(dir, run.record, &number, run.repo, None).map_err(|()| written())?;
    let counts = given.as_ref().map_or((0, 0), |(_, c)| *c);
    let entry = given.map(|(e, _)| e);
    let plain = |key: &str| record[key].as_leaf();
    let approval = Ordered::map([
        ("at", plain("at")),
        ("by", plain("by")),
        ("how", plain("how")),
    ]);
    let manifest = manifest::of_issue(Vec::new(), Vec::new(), None, number, approval, entry);
    let path = format!("{dir}/manifest.json");
    fs::write(&path, manifest.pretty()).map_err(|_| written())?;
    chmod(dir, 0o755)
        .and_then(|()| chmod(&path, 0o644))
        .map_err(|_| written())?;
    Ok(counts)
}

/// What `attach answer` is told.
pub struct AnswerRun<'a> {
    pub dir: &'a str,
    pub text: &'a str,
    pub id: &'a str,
    pub wants: Wants,
}

/// The images a manifest lists: numbering goes on from them, under the same
/// limits counted with them. An entry that is no object, of the images or of
/// the files an earlier manifest may list, refuses the manifest.
fn counted(images: &[Value], files: &[Value]) -> Result<Counts, &'static str> {
    let sum = |list: &[Value]| -> Result<i64, &'static str> {
        let mut total = 0.0;
        for e in list {
            total += given::get(e, "bytes")?.as_f64().unwrap_or(0.0);
        }
        Ok(total as i64)
    };
    sum(files)?;
    Ok(Counts {
        count: images.len() as i64,
        used: sum(images)?,
    })
}

/// The manifest as its lists, or None for one of another shape.
fn session_lists(m: &Value) -> Option<(&Vec<Value>, &Vec<Value>)> {
    if !m["leftOut"].is_array() {
        return None;
    }
    Some((
        m["images"].as_array()?,
        given::or_none(&m["files"]).as_array()?,
    ))
}

/// `answer` through the instance's operator's site, where it has one: the
/// same rule `issue_entry` follows for the branch, and the same caller with
/// read scope alone.
pub fn answer_entry(
    run: &AnswerRun,
    net: &dyn Net,
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    connect: &SiteOpener,
) -> Result<(String, String), String> {
    // A refused opening is a failed ask, not an empty answer: its reason is
    // said and the person is never told the site listed nothing. Where no
    // site stands, no list was ever asked: the left-out links carry the
    // no-host sentence, and a reply that links nothing still passes. A list
    // the site answered empty leaves nothing out, so nothing is said of it.
    let asked = match operator_at(lookup, home, connect)? {
        Some(site) => {
            net.open(as_attach(site.as_ref())?);
            true
        }
        None => false,
    };
    answer(run, net, if asked { "" } else { NO_HOST })
}

/// A planning session's directory grows by what the site lists for the
/// reply. The reply is the text the dispatcher accepted as the answer, from
/// an allowed account, so its files are approved as the label approves the
/// body's. A link already there is not fetched again. Only what the site's
/// own attachments answer lists is fetched; no link of the reply is known
/// apart from that answer. The work is done on a copy, which replaces the
/// directory only when it is whole. Answers the lines that say what was
/// added and what was left out, and the word of the list when neither has
/// anything to say: the faulted ask and the silent host are told themselves,
/// never as the site listing nothing. Err, with the reason and the directory
/// as it was, when a link could not be fetched.
pub fn answer(
    run: &AnswerRun,
    net: &dyn Net,
    why: &'static str,
) -> Result<(String, String), String> {
    const NOT_READ: &str = "the session's images could not be read";
    let (dir, source) = (run.dir, format!("answer:{}", run.id));
    let path = format!("{dir}/manifest.json");
    let text = given::read(&path).map_err(|_| NOT_READ)?;
    let m: Value = serde_json::from_str(&text).map_err(|_| NOT_READ)?;
    let kept: Ordered = serde_json::from_str(&text).map_err(|_| NOT_READ)?;
    let (images, files) = session_lists(&m).ok_or(NOT_READ)?;
    let n = counted(images, files).map_err(|_| NOT_READ)?;

    let copy = format!("{dir}.new");
    let copied = rm_rf(&copy).is_ok()
        && Command::new("cp")
            .args(["-r", dir, &copy])
            .stdin(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
    if !copied {
        return Err("the session's images could not be copied".to_string());
    }

    let have: Vec<&str> = images
        .iter()
        .chain(files)
        .filter_map(|e| e["link"].as_str())
        .collect();
    let reply = given::read(run.text).unwrap_or_default();
    let listed = net.listed(&reply);
    let links: Vec<Linked> = listed
        .iter()
        .filter(|l| !have.contains(&l.as_str()))
        .map(|link| Linked {
            source: source.clone(),
            link: link.clone(),
        })
        .collect();

    let mut take = Take {
        net,
        dir: &copy,
        wants: run.wants,
        approved: true,
        who: "",
        n,
        images: Ordered::items(kept.get("images"))
            .iter()
            .map(Ordered::clone)
            .collect(),
        left: Vec::new(),
        names: HashMap::new(),
        private: false,
    };
    if let Err(why) = take.all(&links) {
        let _ = rm_rf(&copy);
        return Err(why);
    }

    let mut whole = kept;
    let mut left: Vec<Ordered> = Ordered::items(whole.get("leftOut")).to_vec();
    left.append(&mut take.left);
    whole.set("images", Ordered::List(take.images));
    whole.set("leftOut", Ordered::List(left));
    let new_path = format!("{copy}/manifest.json");
    if fs::write(&new_path, whole.pretty()).is_err() {
        let _ = rm_rf(&copy);
        return Err(NOT_WRITTEN.replace("issue's", "session's"));
    }
    rm_f(&format!("{copy}/.part"));

    let ours = |e: &&Ordered| e.shown("source") == source;
    let list = |key| Ordered::items(whole.get(key)).iter();
    let new: Vec<String> = list("images")
        .chain(list("files"))
        .filter(ours)
        .map(|e| format!("- {}, from {}", e.shown("file"), e.shown("link")))
        .collect();
    let out: Vec<String> = list("leftOut")
        .filter(ours)
        .map(|e| format!("- {}: {}", e.shown("link"), e.shown("reason")))
        .collect();

    let (new, out) = (new.join("\n"), out.join("\n"));
    if let Err(why) = swap(dir, &copy, &new_path) {
        let _ = rm_rf(&copy);
        return Err(why);
    }
    // Nothing added and nothing left out: the word of the list stands, so a
    // reply is never told as holding no file on an ask that faulted or a
    // host that never answered. Only the site's own empty answer lets the
    // caller's not-listed word stand.
    let out = if new.is_empty() && out.is_empty() {
        let said = net.ask_said();
        if said.is_empty() {
            why.to_string()
        } else {
            said
        }
    } else {
        out
    };
    Ok((new, out))
}

/// Puts the session's `copy` in the place of `dir`. Once the copy is in, the
/// images are written: an earlier directory that cannot be removed is said on
/// stderr and left. Err names the step that failed and the OS error, with `dir`
/// as it was, or, when it could not be moved back, said so.
pub(crate) fn swap(dir: &str, copy: &str, manifest: &str) -> Result<(), String> {
    let failed = |step: &str, e: io::Error| {
        format!("the session's images could not be written ({step}: {e})")
    };
    let old = format!("{dir}.old");
    chmod(copy, 0o755).map_err(|e| failed("the copy's mode", e))?;
    chmod(manifest, 0o644).map_err(|e| failed("the manifest's mode", e))?;
    rm_rf(&old).map_err(|e| failed("removing an earlier directory", e))?;
    fs::rename(dir, &old).map_err(|e| failed("moving the directory aside", e))?;
    if let Err(e) = fs::rename(copy, dir) {
        let why = failed("moving the copy in", e);
        return match fs::rename(&old, dir) {
            Ok(()) => Err(why),
            Err(back) => {
                eprintln!("attach: answer: {old} could not be moved back to {dir}: {back}");
                Err(format!(
                    "{why}, and the earlier directory could not be moved back"
                ))
            }
        };
    }
    if let Err(e) = rm_rf(&old) {
        eprintln!("attach: answer: the session's images were written, {old} is left: {e}");
    }
    Ok(())
}
