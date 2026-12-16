//! The files an issue or a reply links: who may attach, how much an issue is
//! given, what each file is, and what a cycle is given of an archive. Every
//! link, name and byte here is the input of anyone who can write on the issue.
//!
//! This process holds GH_TOKEN, so it reads no hostile bytes. curl and gh are
//! child processes, and the served read of `issue_entry` starts neither: it
//! is one ask of the operator's tickets port. What was fetched is read by this program run again as a
//! child: no token and no other environment, and the same 60 seconds of a read
//! or a fetch, so a panic or a hang is the archive's fault and leaves it out.
//!
//! Every name a file is given here is made here, from a count and an extension
//! of a closed list. Nothing of a link names a place on the disk.

use crate::comments;
use crate::fetch::{self, Full};
use crate::given::{self, AsLeaf, Linked, Ordered};
use crate::link;
use crate::manifest::{self, Given};
use crate::unpack;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::num::NonZeroU64;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Stdio};
use tehas_ports::{
    Actor, Attachment, BlueprintNo, Blueprints, Caller, Depth, Outcome, Relation, Scope, Site,
    TicketKey, Tickets, Whole,
};
use tehas_ports::{Cite, Ref};

const LIMIT: i64 = 10 * 1024 * 1024;
const MOST_IMAGES: i64 = 8;
const FLIMIT: i64 = 4 * 1024 * 1024;
const MOST_FILES: i64 = 16;
const ONE_FILE: i64 = 1024 * 1024;
const MOST_ZIPS: i64 = 2;
/// The most an archive costs to read at all, which is also the most one
/// download of one is given.
const ZLIMIT: i64 = FLIMIT;

const OVER: &str = "Over the 10 MB limit of an issue.";
const FOVER: &str = "Over the 4 MB limit of an issue's files.";
const FBIG: &str = "Over the 1 MB limit of a file.";
const NOTEXT: &str = "Not valid UTF-8 text, or it holds a NUL byte.";
const TOOBIG: &str = "Over the 10 MB limit of a ticket.";
const NOT_FILE: &str = "Not a text file a cycle is given, and not an image.";
const NOT_READ: &str = "the issue could not be read for its images";
const OUTSIDE: &str = "A path outside the archive.";
const NOT_WRITTEN: &str = "the issue's images could not be written";

const NOT_OPENED: &str = "The issue was not opened by an owner, member or collaborator, and its label was not applied by an allowed account.";
const NOT_REPLY: &str = "The reply was not written by an allowed account.";

/// What the instance gives a cycle. An archive holds anything, so it is taken
/// only where images or files are.
#[derive(Clone, Copy)]
pub struct Wants {
    pub images: bool,
    pub files: bool,
    pub zips: bool,
}

impl Wants {
    pub fn of(images: &str, files: &str, zips: &str) -> Wants {
        let (images, files) = (images != "0", files == "1");
        Wants {
            images,
            files,
            zips: zips == "1" && (files || images),
        }
    }

    fn other(self) -> &'static str {
        if !self.images {
            "Not a md, txt, csv, json, yaml, log, html, css or js file. This instance gives a cycle no images."
        } else if self.files {
            "Not a png, jpg, webp or gif image, nor a md, txt, csv, json, yaml, log, html, css or js file."
        } else {
            "Not a png, jpg, webp or gif image."
        }
    }

    fn notzip(self) -> &'static str {
        if !self.images && self.files {
            "Not a zip archive, nor a png, jpg, webp or gif image, nor a md, txt, csv, json, yaml, log, html, css or js file."
        } else {
            "Not a zip archive."
        }
    }
}

/// The type of a text file a cycle may be given. Not svg: as an image it is
/// code, and no step wants it as text yet.
pub fn text_type(ext: &str) -> Option<&'static str> {
    match ext {
        "md" => Some("text/markdown"),
        "txt" | "log" => Some("text/plain"),
        "csv" => Some("text/csv"),
        "json" => Some("application/json"),
        "yaml" | "yml" => Some("application/yaml"),
        "html" => Some("text/html"),
        "css" => Some("text/css"),
        "js" => Some("text/javascript"),
        _ => None,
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
    Some(ext_of_name(name))
}

/// The extension a name says: what stands after its last dot, lower-cased,
/// empty for a name that holds no dot. A query after it is no part of it.
fn ext_of_name(name: &str) -> String {
    let name = name.split('?').next().unwrap_or(name);
    name.rsplit_once('.')
        .map_or("", |(_, ext)| ext)
        .to_ascii_lowercase()
}

fn last_part(link: &str) -> &str {
    link.rsplit('/').next().unwrap_or(link)
}

/// Why a file attach wrote is still not given: an svg, a nested archive, a
/// binary, or bytes that do not answer the extension of an image or an app name.
/// The last two say the kinds a cycle is given, because a name of either is a
/// name the instance can hand out as neither.
fn left_reason(path: &str, other: &'static str) -> &'static str {
    let ext = path.rsplit_once('.').map_or("", |(_, ext)| ext);
    match unpack::kind(&ext.to_ascii_lowercase()) {
        Some("image" | "app") => other,
        _ => NOT_FILE,
    }
}

/// A name as it stood in the tab-parted lines this was read from: an entry of
/// the archive is named in a manifest so, dots and all. A NUL never got through.
fn as_listed(name: &str) -> String {
    let listed = name
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\0', "");
    if listed.is_empty() {
        "-".to_string()
    } else {
        listed
    }
}

/// A path attach says it wrote: the characters of a cleaned name, under the
/// directory. It wrote them, so this only holds a program that went wrong.
fn inside(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    })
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

/// What this module asks of the world.
pub trait Net {
    /// Download a link into a file of at most `most` bytes: curl's exit status.
    fn fetch(&self, link: &str, file: &str, most: i64) -> i32;
    /// `attach sniff` run as a child on a file, for what its bytes say.
    fn sniff(&self, file: &str) -> Result<Sniffed, Failure>;
    /// `attach unpack` run as a child with these arguments, for each entry
    /// of the archive.
    fn unpack(&self, args: &[String]) -> Result<Vec<Unzipped>, Failure>;
}

/// curl and this program as children.
pub struct Children<'a> {
    pub token: &'a str,
    pub program: &'a str,
}

impl Net for Children<'_> {
    fn fetch(&self, link: &str, file: &str, most: i64) -> i32 {
        fetch::fetch(link, Path::new(file), most, self.token).code
    }

    fn sniff(&self, file: &str) -> Result<Sniffed, Failure> {
        sniffed(&run_attach(self.program, "sniff", &[file.to_string()])?)
    }

    fn unpack(&self, args: &[String]) -> Result<Vec<Unzipped>, Failure> {
        unpacked(&run_attach(self.program, "unpack", args)?)
    }
}

/// One verb that fetches nothing, for a child that holds nothing: only
/// PATH, to find timeout and the program. Its answer is the one line it
/// printed, once that says api 1, ok and the verb; [`sniffed`] and
/// [`unpacked`] read the fields of their verb from it.
fn run_attach(program: &str, verb: &str, args: &[String]) -> Result<String, Failure> {
    if !tehas_core::file::runnable(Path::new(program)) {
        return Err(Failure {
            word: "absent",
            why: format!("attach: absent: {program} is not an executable file"),
        });
    }
    let mut child = Command::new("timeout");
    child
        .args(["-k", "2", "60", program, verb])
        .args(args)
        .env_clear()
        .stdin(Stdio::null());
    if let Ok(path) = std::env::var("PATH") {
        child.env("PATH", path);
    }
    let (rc, out) = match child.output() {
        Ok(o) => {
            let rc = o
                .status
                .code()
                .unwrap_or(128 + o.status.signal().unwrap_or(0));
            let mut text = o.stdout;
            text.extend(o.stderr);
            (rc, text)
        }
        Err(e) => (127, format!("timeout: {e}").into_bytes()),
    };
    let text = String::from_utf8_lossy(&out);
    let text = text.trim_end_matches('\n');
    if rc == 0 && !text.contains('\n') {
        let answer: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        if answer["api"] == 1 && answer["ok"] == true && answer["verb"] == verb {
            return Ok(text.to_string());
        }
    }
    Err(failed(verb, rc, &out))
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
pub fn run_attach_for_test(program: &str) -> Result<String, Failure> {
    run_attach(program, "sniff", &[])
}

/// What `attach sniff` answered of a file: its size, its sum, the image its
/// first bytes say, and whether it starts an archive or is text.
#[cfg_attr(test, derive(Debug))]
pub struct Sniffed {
    bytes: i64,
    sha256: String,
    image: Option<String>,
    zip: bool,
    text: bool,
}

// --- The answer lines, read as the shell read them -------------------------------
//
// Each field is read whatever its shape: one that is not there, null or of
// another type reads as empty, none or false, as `.field` of jq read it.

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

/// True only of true.
fn is_true<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)? == true)
}

/// Whether it is text.
fn is_text<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)?.is_string())
}

/// There, whatever its shape: text, or empty. A key that is not there is none.
fn there<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    text_or_empty(d).map(Some)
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
    #[serde(deserialize_with = "is_true")]
    zip: bool,
    #[serde(deserialize_with = "is_true")]
    text: bool,
}

/// The answer of `attach sniff`, or a failure when it holds no size or no
/// sum of 64 hex digits. A field of another shape is read as the shell read
/// it: an image that is not text is none, a zip or a text that is not true
/// is false.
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
            zip: a.zip,
            text: a.text,
        }),
        _ => Err(Failure {
            word: "",
            why: "attach: sniff answered without its fields".to_string(),
        }),
    }
}

/// One entry of what `attach unpack` answered: a file it wrote under the
/// directory, or one it left out, by the archive's name for it and why.
#[derive(Debug, PartialEq)]
pub enum Unzipped {
    Written {
        name: String,
        bytes: i64,
        sha256: String,
        /// The answer named an image format for its bytes.
        image: bool,
        text: bool,
    },
    Left {
        name: String,
        reason: String,
    },
}

/// The fields of an answer of `attach unpack`: its entries when they are a
/// list.
#[derive(Default, Deserialize)]
#[serde(default)]
struct UnpackAnswer {
    #[serde(deserialize_with = "entries_or_none")]
    entries: Option<Vec<UnpackEntry>>,
}

/// The fields of one entry of the answer. An entry that is no object reads
/// every field as not there, so it is one written, of nothing.
#[derive(Default, Deserialize)]
#[serde(default)]
struct UnpackEntry {
    #[serde(deserialize_with = "there")]
    skip: Option<String>,
    #[serde(deserialize_with = "text_or_empty")]
    reason: String,
    #[serde(deserialize_with = "text_or_empty")]
    name: String,
    #[serde(deserialize_with = "whole_or_none")]
    bytes: Option<i64>,
    #[serde(deserialize_with = "text_or_empty")]
    sha256: String,
    #[serde(deserialize_with = "is_text")]
    image: bool,
    #[serde(deserialize_with = "is_true")]
    text: bool,
}

/// A list of entries, or none.
fn entries_or_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<UnpackEntry>>, D::Error> {
    let Value::Array(list) = Value::deserialize(d)? else {
        return Ok(None);
    };
    Ok(Some(
        list.into_iter()
            .map(|e| match e {
                Value::Object(_) => UnpackEntry::deserialize(e).unwrap_or_default(),
                _ => UnpackEntry::default(),
            })
            .collect(),
    ))
}

/// The entries of an answer of `attach unpack`, or a failure when it holds
/// no list of them. An entry with a `skip` is one left out; any other is
/// one written, and a field of another shape is read as empty, zero or
/// false, as the shell read it.
pub fn unpacked(line: &str) -> Result<Vec<Unzipped>, Failure> {
    let a: UnpackAnswer = answer_line(line);
    let Some(entries) = a.entries else {
        return Err(Failure {
            word: "",
            why: "attach answered what cannot be read".to_string(),
        });
    };
    Ok(entries
        .into_iter()
        .map(|e| match e.skip {
            Some(name) => Unzipped::Left {
                name,
                reason: e.reason,
            },
            None => Unzipped::Written {
                name: e.name,
                bytes: e.bytes.unwrap_or(0),
                sha256: e.sha256,
                image: e.image,
                text: e.text,
            },
        })
        .collect())
}

/// How much of each kind a directory holds so far.
#[derive(Default)]
pub struct Counts {
    pub count: i64,
    pub used: i64,
    pub fcount: i64,
    pub fused: i64,
    pub zcount: i64,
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
    pub files: Vec<Ordered>,
    pub left: Vec<Ordered>,
    /// What the site named each link it holds: its name, None for a file
    /// pasted into the text that the site stores only as an image. Empty
    /// where no site named the links: the address then says what each
    /// file is, as ever.
    pub names: HashMap<String, Option<String>>,
}

impl Take<'_> {
    fn part(&self) -> String {
        format!("{}/.part", self.dir)
    }

    fn leave(&mut self, l: &Linked, reason: &str, path: Option<&str>) {
        self.left
            .push(manifest::left(&l.link, reason, &l.source, path));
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
            self.leave(l, why, None);
            return Ok(());
        }
        let other = self.wants.other();
        // What a file is: the name the site gave the link says, where the
        // site named it (a file with no name is a pasted image), and the
        // address says where none named it.
        let ext = match self.names.get(&l.link) {
            Some(name) => name.as_deref().map(ext_of_name),
            None => link_ext(&l.link),
        }
        .filter(|ext| !is_image_ext(ext));
        match ext {
            None if !self.wants.images => self.leave(l, other, None),
            None => return self.image(l),
            Some(ext) if ext == "zip" && self.wants.zips => return self.archive(l),
            Some(ext) => match text_type(&ext).filter(|_| self.wants.files) {
                Some(kind) => return self.text(l, &ext, kind),
                None => self.leave(l, other, None),
            },
        }
        Ok(())
    }

    fn fetch(&self, link: &str, most: i64) -> i32 {
        let part = self.part();
        rm_f(&part);
        self.net.fetch(link, &part, most)
    }

    fn sniff(&self, link: &str) -> Result<Sniffed, String> {
        let why = |what: &str| format!("{link} could not be checked ({what})");
        self.net.sniff(&self.part()).map_err(|f| why(&f.why))
    }

    /// Move a checked file into the directory under the name made for it.
    fn place(&self, from: &str, name: &str) -> Result<(), String> {
        let to = format!("{}/{name}", self.dir);
        fs::rename(from, &to)
            .and_then(|()| chmod(&to, 0o644))
            .map_err(|_| NOT_WRITTEN.to_string())
    }

    /// As [`Take::place`], never over a file or link already there: a hard
    /// link fails when the name is taken, where a rename would replace it.
    fn place_new(&self, from: &str, name: &str) -> Result<(), String> {
        let to = format!("{}/{name}", self.dir);
        fs::hard_link(from, &to)
            .and_then(|()| fs::remove_file(from))
            .and_then(|()| chmod(&to, 0o644))
            .map_err(|_| NOT_WRITTEN.to_string())
    }

    fn image(&mut self, l: &Linked) -> Result<(), String> {
        let other = self.wants.other();
        let left = match fetch::room(self.n.count, MOST_IMAGES, self.n.used, LIMIT) {
            Ok(left) => left,
            Err(Full::Count) => {
                self.leave(l, &format!("More than {MOST_IMAGES} images."), None);
                return Ok(());
            }
            Err(Full::Bytes) => {
                self.leave(l, OVER, None);
                return Ok(());
            }
        };
        match self.fetch(&l.link, left) {
            0 => {}
            fetch::TOO_BIG => {
                self.leave(l, OVER, None);
                return Ok(());
            }
            _ => return Err(format!("{} could not be fetched", l.link)),
        }
        let s = self.sniff(&l.link)?;
        if s.bytes > left {
            self.leave(l, OVER, None);
            return Ok(());
        }
        // A named file too: the bytes say what it is, never the name.
        let Some(ext) = s.image else {
            self.leave(l, other, None);
            return Ok(());
        };
        self.n.count += 1;
        self.n.used += s.bytes;
        let name = format!("image-{}.{ext}", self.n.count);
        self.place(&self.part(), &name)?;
        self.images.push(manifest::given(&Given {
            file: &name,
            link: &l.link,
            name: None,
            kind: &format!("image/{}", ext.replacen("jpg", "jpeg", 1)),
            bytes: s.bytes,
            sha256: &s.sha256,
            source: &l.source,
            path: None,
        }));
        Ok(())
    }

    fn text(&mut self, l: &Linked, ext: &str, kind: &str) -> Result<(), String> {
        let room = match fetch::room(self.n.fcount, MOST_FILES, self.n.fused, FLIMIT) {
            Ok(room) => room,
            Err(Full::Count) => {
                self.leave(l, &format!("More than {MOST_FILES} files."), None);
                return Ok(());
            }
            Err(Full::Bytes) => {
                self.leave(l, FOVER, None);
                return Ok(());
            }
        };
        let left = room.min(ONE_FILE);
        let over = if left == ONE_FILE { FBIG } else { FOVER };
        match self.fetch(&l.link, left) {
            0 => {}
            fetch::TOO_BIG => {
                self.leave(l, over, None);
                return Ok(());
            }
            _ => return Err(format!("{} could not be fetched", l.link)),
        }
        let s = self.sniff(&l.link)?;
        if s.bytes > left {
            self.leave(l, over, None);
            return Ok(());
        }
        if !s.text {
            self.leave(l, NOTEXT, None);
            return Ok(());
        }
        self.n.fcount += 1;
        self.n.fused += s.bytes;
        let name = format!("file-{}.{ext}", self.n.fcount);
        self.place(&self.part(), &name)?;
        self.files.push(manifest::given(&Given {
            file: &name,
            link: &l.link,
            // The name the site gave the file; the link's own where the
            // site named none.
            name: Some(match self.names.get(&l.link) {
                Some(Some(n)) => n.as_str(),
                _ => last_part(&l.link),
            }),
            kind,
            bytes: s.bytes,
            sha256: &s.sha256,
            source: &l.source,
            path: None,
        }));
        Ok(())
    }

    /// A link named .zip is an archive only if its first bytes say so. What is
    /// downloaded is paid for as the files it holds are: no more than the room
    /// left of the 4 MB of an issue's files, and no more than the 4 MB of one
    /// download. What is unpacked from it is paid for file by file.
    fn archive(&mut self, l: &Linked) -> Result<(), String> {
        let room = match fetch::room(self.n.zcount, MOST_ZIPS, self.n.fused, FLIMIT) {
            Ok(room) => room,
            Err(Full::Count) => {
                self.leave(l, &format!("More than {MOST_ZIPS} archives."), None);
                return Ok(());
            }
            Err(Full::Bytes) => {
                self.leave(l, FOVER, None);
                return Ok(());
            }
        };
        match self.fetch(&l.link, room.min(ZLIMIT)) {
            0 => {}
            fetch::TOO_BIG => {
                let mb = ZLIMIT / 1024 / 1024;
                let why = format!(
                    "A zip of more than {mb} MB, or of more than is left of the 4 MB of an issue's files."
                );
                self.leave(l, &why, None);
                return Ok(());
            }
            _ => return Err(format!("{} could not be fetched", l.link)),
        }
        let s = self.sniff(&l.link)?;
        if !s.zip {
            rm_f(&self.part());
            self.leave(l, self.wants.notzip(), None);
            return Ok(());
        }
        self.n.zcount += 1;
        self.unpack(l)
    }

    /// The archive in .part, into a scratch directory beside it, then one file
    /// at a time through the checks of a fetched one. The archive is never kept
    /// and the scratch directory is removed whatever it held.
    fn unpack(&mut self, l: &Linked) -> Result<(), String> {
        let (part, zdir) = (
            self.part(),
            format!("{}/.unzip-{}", self.dir, self.n.zcount),
        );
        // The archive is read to the room its own download took: of five files
        // of 1 MB the cycle gets four and the fifth is left out by the room. The
        // 1 MB of one file is the least it is read to; each entry is held to it
        // after.
        let room = ONE_FILE.max(ZLIMIT - self.n.fused);
        let most_files = MOST_FILES - self.n.fcount;
        // Made anew, the user's alone: what a run that died left under this name
        // is gone before anything is written into it.
        let made = rm_rf(&zdir).and_then(|()| {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&zdir)
        });
        if made.is_err() {
            let _ = rm_rf(&part);
            let _ = rm_rf(&zdir);
            self.leave(l, self.wants.notzip(), None);
            return Ok(());
        }
        let args = [
            part.clone(),
            zdir.clone(),
            "--max-bytes".to_string(),
            room.to_string(),
            "--max-files".to_string(),
            most_files.to_string(),
        ];
        let unpacked = self.net.unpack(&args);
        if unpacked.is_err() {
            let _ = rm_rf(&part);
            let _ = rm_rf(&zdir);
        }
        // What the archive did is left out with a reason, so its author cannot
        // stop a cycle with it. A program that is missing or did not answer is
        // the host's fault, and nothing starts on it.
        // An answer without its list of entries is a failure of no word, and
        // stops the start as a program that did not answer does.
        let entries = match unpacked {
            Ok(entries) => entries,
            Err(Failure {
                word: "unreadable" | "crashed",
                ..
            }) => {
                self.leave(l, self.wants.notzip(), None);
                return Ok(());
            }
            Err(Failure {
                word: "timeout", ..
            }) => {
                let why = "An archive that took more than 60 seconds to unpack.";
                self.leave(l, why, None);
                return Ok(());
            }
            Err(f) => return Err(format!("{} could not be unpacked ({})", l.link, f.why)),
        };
        rm_f(&part);
        let got = self.entries(l, &entries, &zdir);
        let _ = rm_rf(&zdir);
        got
    }

    fn entries(&mut self, l: &Linked, entries: &[Unzipped], zdir: &str) -> Result<(), String> {
        let other = self.wants.other();
        // A name the directory already holds keeps its file: this one goes in
        // front of it with a number, counted over this archive.
        let mut n = 2;
        for e in entries {
            let (f, size, sha256, image, text) = match e {
                Unzipped::Left { name, reason } => {
                    // An entry attach refused, named as the archive named it:
                    // nothing was ever written for it. One of more than the
                    // room it was read at is said of that room, not of the
                    // 10 MB of a ticket.
                    let f = as_listed(name);
                    let reason = if reason == TOOBIG {
                        FBIG
                    } else {
                        reason.as_str()
                    };
                    self.leave(l, reason, Some(&f));
                    continue;
                }
                Unzipped::Written {
                    name,
                    bytes,
                    sha256,
                    image,
                    text,
                } => (name.as_str(), *bytes, sha256.as_str(), *image, *text),
            };
            let from = format!("{zdir}/{f}");
            let plain = fs::symlink_metadata(&from).is_ok_and(|m| m.is_file());
            if !inside(f) || !plain {
                self.leave(l, OUTSIDE, Some(&as_listed(f)));
                continue;
            }
            let ext = f.rsplit_once('.').map_or("", |(_, ext)| ext);
            let ext = ext.to_ascii_lowercase();
            // Both say an image: the bytes are those of one and the extension is
            // one of the five a cycle is given as an image. An entry whose bytes
            // look like a png under another extension is the file its extension
            // says, as a link of the issue is.
            let image = is_image_ext(&ext) && image;
            let (kind, name) = if image {
                (
                    format!("image/{}", ext.replacen("jpg", "jpeg", 1)),
                    format!(
                        "image-{}.{}",
                        self.n.count + 1,
                        ext.replacen("jpeg", "jpg", 1)
                    ),
                )
            } else if let Some(kind) = text_type(&ext).filter(|_| text) {
                (
                    kind.to_string(),
                    format!("file-{}.{ext}", self.n.fcount + 1),
                )
            } else {
                self.leave(l, left_reason(f, other), Some(f));
                continue;
            };
            if image {
                if self.n.count >= MOST_IMAGES {
                    self.leave(l, &format!("More than {MOST_IMAGES} images."), None);
                    continue;
                }
                if size > LIMIT - self.n.used {
                    self.leave(l, OVER, None);
                    continue;
                }
            } else if self.n.fcount >= MOST_FILES {
                self.leave(l, &format!("More than {MOST_FILES} files."), None);
                continue;
            } else if size > ONE_FILE {
                self.leave(l, FBIG, None);
                continue;
            } else if FLIMIT - self.n.fused <= 0 || size > FLIMIT - self.n.fused {
                // Unpacked within what was left when it was fetched; a file that
                // no longer fits is left out, as a link over it is. The files
                // before it stand.
                self.leave(l, FOVER, None);
                continue;
            }
            let mut name = name;
            while fs::symlink_metadata(format!("{}/{name}", self.dir)).is_ok() {
                name = format!("{n}-{}", without_number(&name));
                n += 1;
            }
            self.place_new(&from, &name)?;
            let g = Given {
                file: &name,
                link: &l.link,
                name: (!image).then(|| last_part(f)),
                kind: &kind,
                bytes: size,
                sha256,
                source: &l.source,
                path: Some(f),
            };
            let entry = manifest::given(&g);
            if image {
                self.n.count += 1;
                self.n.used += size;
                self.images.push(entry);
            } else {
                self.n.fcount += 1;
                self.n.fused += size;
                self.files.push(entry);
            }
        }
        Ok(())
    }
}

/// `${name#[0-9]-}`
fn without_number(name: &str) -> &str {
    match name.as_bytes() {
        [d, b'-', ..] if d.is_ascii_digit() => &name[2..],
        _ => name,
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
    issue_read(run, net, None, None)
}

/// `issue` with the operator's site kept: where the caller read no answer
/// for the issue, the read is the tickets port's `ticket` of `tickets`, not
/// a run of the command line tool, and the files the text links are the
/// blueprints port's `attachments`: the site's rule says which links are
/// its store and its names say what each file is. A refusal of the site and
/// its word that the issue is not there answer the read as nothing at once;
/// a site fault is tried `SITE_TRIES` times. Each leaves the empty directory
/// and the same reason the failed read always gave. A site that names no
/// files leaves the run none, with the manifest saying the issue links
/// nothing.
pub fn issue_served(
    run: &IssueRun,
    net: &dyn Net,
    tickets: &mut dyn Tickets,
    blues: Option<&mut (dyn Blueprints + Send)>,
) -> Result<(), String> {
    issue_read(run, net, Some(tickets), blues)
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

pub fn issue_entry(
    run: &IssueRun,
    net: &dyn Net,
    _program: Option<&str>,
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    connect: &SiteOpener,
) -> Result<(), String> {
    if !tehas_core::features::adapter_installed_in(lookup, home) {
        return issue_read(run, net, None, None);
    }
    match tehas_core::features::adapter_sock_dir(lookup)? {
        None => issue_read(run, net, None, None),
        // The instance has an operator: its site answers, or its refusal
        // does. No reader of ours stands behind either answer.
        Some(dir) => {
            let site = connect(lookup, home, &dir)?;
            // The handle for the issue's files, opened beside the read's.
            // A site that opens no blueprints port names its files no way.
            let mut blues = site
                .blueprints(&Actor::Ours(Scope::Full), Caller::new("attach"))
                .ok();
            match site.tickets(&Actor::Ours(Scope::Full), Caller::new("attach")) {
                Ok(mut tickets) => match blues.take() {
                    Some(mut handle) => {
                        issue_served(run, net, tickets.as_mut(), Some(handle.as_mut()))
                    }
                    None => issue_served(run, net, tickets.as_mut(), None),
                },
                Err(_) => Err("no site serves the tickets port".to_string()),
            }
        }
    }
}

pub(crate) fn issue_read(
    run: &IssueRun,
    net: &dyn Net,
    site: Option<&mut dyn Tickets>,
    blues: Option<&mut (dyn Blueprints + Send)>,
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

    // The files the site holds of the issue, by its own rule: which links
    // are its store, and the name it gives each. Where no site stands, no
    // file is named here and the rule and the address say what each is,
    // as ever. A site that will not answer names no files.
    let named = blues.is_some();
    let held: Vec<Attachment> = match (no, blues) {
        (Some(no), Some(blueprints)) => blueprints
            .attachments(BlueprintNo::from(no))
            .map_or_else(|_| Vec::new(), Whole::into_items),
        _ => Vec::new(),
    };
    let names: HashMap<String, Option<String>> = held
        .iter()
        .map(|a| (a.link.as_str().to_string(), a.name.clone()))
        .collect();

    // The links as the approval saw them, with a record: no record of which
    // links were approved is no ground to fetch any.
    let (approval, links) = if run.record.is_empty() {
        let source = |link| Linked {
            source: "body".to_string(),
            link,
        };
        let body = answer["body"].as_str().unwrap_or_default();
        // The links of the answered text, as the site names them; the one
        // rule of the links reads the text where no site stands.
        let links = if named {
            held.into_iter()
                .map(|a| source(a.link.as_str().to_string()))
                .collect()
        } else {
            link::links(body).into_iter().map(source).collect()
        };
        (Ordered::Null, links)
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
        (approval, given::record_links(record))
    };
    let unavailable = if links.is_empty() {
        Ordered::text(manifest::NO_LINKS)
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
        files: Vec::new(),
        left: Vec::new(),
        names,
    };
    take.all(&links)?;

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
        run.wants.files.then_some(take.files),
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
/// file: what a retry is given when the instance gives a cycle no images and
/// no files. Answers how many comments the blob holds and how many it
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
    let manifest = manifest::of_issue(Vec::new(), None, Vec::new(), None, number, approval, entry);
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

/// The counts of the files a manifest lists: numbering goes on from them, under
/// the same limits counted with them.
fn counted(images: &[Value], files: &[Value]) -> Result<Counts, &'static str> {
    let sum = |list: &[Value]| -> Result<i64, &'static str> {
        let mut total = 0.0;
        for e in list {
            total += given::get(e, "bytes")?.as_f64().unwrap_or(0.0);
        }
        Ok(total as i64)
    };
    let mut archives: Vec<&Value> = Vec::new();
    for e in images.iter().chain(files) {
        let zip = &e["zip"];
        if !zip.is_null() && !archives.contains(&zip) {
            archives.push(zip);
        }
    }
    Ok(Counts {
        count: images.len() as i64,
        used: sum(images)?,
        fcount: files.len() as i64,
        fused: sum(files)?,
        zcount: archives.len() as i64,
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

/// A planning session's directory grows by what each reply links. The reply is
/// the text the dispatcher accepted as the answer, from an allowed account, so
/// its links are approved as the label approves the body's. A link already there
/// is not fetched again. The work is done on a copy, which replaces the directory
/// only when it is whole. Answers the lines that say what was added and what was
/// left out; Err, with the reason and the directory as it was, when a link could
/// not be fetched.
pub fn answer(run: &AnswerRun, net: &dyn Net) -> Result<(String, String), String> {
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
    let links: Vec<Linked> = link::links(&reply)
        .into_iter()
        .filter(|l| !have.contains(&l.as_str()))
        .map(|link| Linked {
            source: source.clone(),
            link,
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
        files: Ordered::items(kept.get("files"))
            .iter()
            .map(Ordered::clone)
            .collect(),
        left: Vec::new(),
        names: HashMap::new(),
    };
    if let Err(why) = take.all(&links) {
        let _ = rm_rf(&copy);
        return Err(why);
    }

    let mut whole = kept;
    let mut left: Vec<Ordered> = Ordered::items(whole.get("leftOut")).to_vec();
    left.append(&mut take.left);
    whole.set("images", Ordered::List(take.images));
    if run.wants.files {
        whole.set("files", Ordered::List(take.files));
    }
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

    if let Err(why) = swap(dir, &copy, &new_path) {
        let _ = rm_rf(&copy);
        return Err(why);
    }
    Ok((new.join("\n"), out.join("\n")))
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
