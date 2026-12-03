//! What a cycle was given, said as text: the comment on an issue, whether a
//! link gave other bytes under the same approval, and the manifest of a cycle
//! given nothing. Text and JSON from a
//! file to a string or a file. The settings come in as arguments, and a value
//! read with the wrong shape is an error as it was to the jq this replaces, so
//! the shell's return codes stay what they were.
//!
//! jq counts and cuts strings by code point, so `chars()` and never a byte
//! slice. serde_json's map sorts its keys and its `preserve_order` feature would
//! change the bytes of every program of the workspace, so the entries a manifest
//! keeps from an earlier one go through [`Ordered`].

use crate::link::is_link;
use regex::Regex;
use serde::de::{DeserializeOwned, Error as _, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Number, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

/// A refusal: the word for the shell and the reason for its log.
pub type Refused = (&'static str, String);
type Why = &'static str;

/// The refusal of `.key` of a value that is no object.
const NOT_OBJECT: Why = "not an object";

pub const CUT_LINK: usize = 512;
pub const MOST_LEFT: usize = 100;

static AT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9T:.Z-]+\z").unwrap());
static BY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9-]+\z").unwrap());
static HOW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(approved|outage-retry|millwright|refresh|host|answer|reply)\z").unwrap()
});

static NULL: Value = Value::Null;
static NONE: Value = Value::Array(Vec::new());

// --- Reading as jq reads ------------------------------------------------------

pub fn read(path: &str) -> Result<String, Refused> {
    let bytes = fs::read(path).map_err(|e| ("unreadable", format!("{path}: {e}")))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Every value of a text; an empty file holds none.
fn values<T: DeserializeOwned>(text: &str) -> Result<Vec<T>, serde_json::Error> {
    serde_json::Deserializer::from_str(text)
        .into_iter()
        .collect()
}

pub fn values_of(path: &str) -> Result<Vec<Value>, Refused> {
    values(&read(path)?).map_err(|e| ("unreadable", format!("{path}: {e}")))
}

/// `.key`: null of null, an error of anything but an object.
pub fn get<'a>(v: &'a Value, key: &str) -> Result<&'a Value, Why> {
    match v {
        Value::Object(m) => Ok(m.get(key).unwrap_or(&NULL)),
        Value::Null => Ok(&NULL),
        _ => Err(NOT_OBJECT),
    }
}

/// `// []`
pub fn or_none(v: &Value) -> &Value {
    match v {
        Value::Null | Value::Bool(false) => &NONE,
        _ => v,
    }
}

/// What a `.[]` read gives: the values it walks.
type Items = Vec<Value>;

/// The jq readers a value answers with. The words of the errors are the ones
/// this file has always answered with, and they reach the log through
/// [`Refused`].
trait Jq {
    /// `length`: of nothing it says nothing, and a boolean has none at all.
    fn jq_length(&self) -> Result<f64, Why>;

    /// As `\(...)` prints it.
    fn jq_shown(&self) -> String;

    /// `test`, of a string only.
    fn jq_matches(&self, re: &Regex) -> bool;

    /// As jq prints it, DEL escaped as serde_json does not escape it.
    fn jq_quoted(&self) -> String;

    /// The values of `.[]`: of a list and of an object. Of anything else,
    /// `None`: the lenient read takes the emptiness, the refusing one says
    /// so.
    fn jq_items(&self) -> Option<Items>;
}

impl Jq for Value {
    fn jq_length(&self) -> Result<f64, Why> {
        match self {
            Value::Null => Ok(0.0),
            Value::Bool(_) => Err("a boolean has no length"),
            Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0).abs()),
            Value::String(s) => Ok(s.chars().count() as f64),
            Value::Array(a) => Ok(a.len() as f64),
            Value::Object(m) => Ok(m.len() as f64),
        }
    }

    fn jq_shown(&self) -> String {
        match self {
            Value::String(s) => s.clone(),
            _ => self.to_string(),
        }
    }

    fn jq_matches(&self, re: &Regex) -> bool {
        self.as_str().is_some_and(|s| re.is_match(s))
    }

    fn jq_quoted(&self) -> String {
        self.to_string().replace('\u{7f}', "\\u007f")
    }

    fn jq_items(&self) -> Option<Items> {
        match self {
            Value::Array(a) => Some(a.clone()),
            Value::Object(m) => Some(m.values().cloned().collect()),
            _ => None,
        }
    }
}

pub fn cut(s: &str, most: usize) -> String {
    s.chars().take(most).collect()
}

// --- JSON that keeps its order ------------------------------------------------

/// JSON with the keys in the order written.
#[derive(Debug, Clone)]
pub enum Ordered {
    Null,
    Bool(bool),
    Num(Number),
    Str(String),
    /// A record's value that is no scalar, kept as the compact text
    /// serde_json writes it as, its keys sorted, and printed as one leaf, as
    /// the jq this replaces quoted it. It is JSON text; nothing parses it
    /// again.
    Many(String),
    List(Vec<Ordered>),
    Map(Vec<(String, Ordered)>),
}

impl Ordered {
    pub fn get(&self, key: &str) -> Option<&Ordered> {
        match self {
            Ordered::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn text(s: &str) -> Ordered {
        Ordered::Str(s.to_string())
    }

    /// A map of keys in this order.
    pub fn map<const N: usize>(pairs: [(&str, Ordered); N]) -> Ordered {
        Ordered::Map(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    /// `.key = value`: where the key stands, or at the end.
    pub fn set(&mut self, key: &str, value: Ordered) {
        if let Ordered::Map(m) = self {
            match m.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = value,
                None => m.push((key.to_string(), value)),
            }
        }
    }

    /// `.[]` of a list; nothing of anything else.
    pub fn items(found: Option<&Ordered>) -> &[Ordered] {
        match found {
            Some(Ordered::List(l)) => l,
            _ => &[],
        }
    }

    /// As `\(.key)` prints it: a string without its quotes.
    pub fn shown(&self, key: &str) -> String {
        match self.get(key) {
            None => "null".to_string(),
            Some(Ordered::Str(s)) => s.clone(),
            Some(Ordered::Many(t)) => t.clone(),
            Some(v) => v.to_string(),
        }
    }

    /// As jq prints it to a file: two spaces a level.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.indented(0, &mut out);
        out.push('\n');
        out
    }

    fn indented(&self, depth: usize, out: &mut String) {
        fn open(depth: usize, out: &mut String) {
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
        }
        match self {
            Ordered::List(l) if !l.is_empty() => {
                out.push('[');
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    open(depth + 1, out);
                    v.indented(depth + 1, out);
                }
                open(depth, out);
                out.push(']');
            }
            Ordered::Map(m) if !m.is_empty() => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    open(depth + 1, out);
                    out.push_str(&Value::from(k.as_str()).jq_quoted());
                    out.push_str(": ");
                    v.indented(depth + 1, out);
                }
                open(depth, out);
                out.push('}');
            }
            // The leaves, and the empty containers, print as Display writes
            // them: one place for the words.
            leaf => out.push_str(&leaf.to_string()),
        }
    }

    /// `// []`
    fn or_none(found: Option<&Ordered>) -> String {
        match found {
            None | Some(Ordered::Null) | Some(Ordered::Bool(false)) => "[]".to_string(),
            Some(v) => v.to_string(),
        }
    }
}

/// The one place that says what a JSON value is as a leaf of an [`Ordered`],
/// so the five arms live once. A method on the value, not a constructor of
/// `Ordered`, keeps `Value` out of every function's signature (R4).
pub(crate) trait AsLeaf {
    fn as_leaf(&self) -> Ordered;
}

impl AsLeaf for Value {
    fn as_leaf(&self) -> Ordered {
        match self {
            Value::Null => Ordered::Null,
            Value::Bool(b) => Ordered::Bool(*b),
            Value::Number(n) => Ordered::Num(n.clone()),
            Value::String(s) => Ordered::Str(s.clone()),
            v => Ordered::Many(v.to_string()),
        }
    }
}

impl fmt::Display for Ordered {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fn commas<T>(
            f: &mut fmt::Formatter,
            items: &[T],
            mut one: impl FnMut(&mut fmt::Formatter, &T) -> fmt::Result,
        ) -> fmt::Result {
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    f.write_str(",")?;
                }
                one(f, item)?;
            }
            Ok(())
        }
        match self {
            Ordered::Null => f.write_str("null"),
            Ordered::Bool(b) => f.write_str(&b.to_string()),
            Ordered::Num(n) => f.write_str(&n.to_string()),
            Ordered::Str(s) => f.write_str(&Value::from(s.as_str()).jq_quoted()),
            Ordered::Many(t) => f.write_str(&t.replace('\u{7f}', "\\u007f")),
            Ordered::List(l) => {
                f.write_str("[")?;
                commas(f, l, |f, v| write!(f, "{v}"))?;
                f.write_str("]")
            }
            Ordered::Map(m) => {
                f.write_str("{")?;
                commas(f, m, |f, (k, v)| {
                    write!(f, "{}:{v}", Value::from(k.as_str()).jq_quoted())
                })?;
                f.write_str("}")
            }
        }
    }
}

struct OrderedVisitor;

impl<'de> Visitor<'de> for OrderedVisitor {
    type Value = Ordered;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_unit<E>(self) -> Result<Ordered, E> {
        Ok(Ordered::Null)
    }
    fn visit_bool<E>(self, v: bool) -> Result<Ordered, E> {
        Ok(Ordered::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Ordered, E> {
        Ok(Ordered::Num(v.into()))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Ordered, E> {
        Ok(Ordered::Num(v.into()))
    }
    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Ordered, E> {
        Number::from_f64(v)
            .map(Ordered::Num)
            .ok_or_else(|| E::custom("not a number"))
    }
    fn visit_str<E>(self, v: &str) -> Result<Ordered, E> {
        Ok(Ordered::Str(v.to_string()))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Ordered, A::Error> {
        let mut out = Vec::new();
        while let Some(v) = seq.next_element()? {
            out.push(v);
        }
        Ok(Ordered::List(out))
    }
    // A key written twice keeps its first place and its last value.
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
        let mut out: Vec<(String, Ordered)> = Vec::new();
        while let Some((k, v)) = map.next_entry::<String, Ordered>()? {
            match out.iter_mut().find(|(have, _)| *have == k) {
                Some(slot) => slot.1 = v,
                None => out.push((k, v)),
            }
        }
        Ok(Ordered::Map(out))
    }
}

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Ordered, D::Error> {
        d.deserialize_any(OrderedVisitor).map_err(D::Error::custom)
    }
}

// --- attach said --------------------------------------------------------------

/// An entry's `source`, as `from_body` read it.
#[derive(Debug)]
enum Source {
    /// Absent, null, false, or "body".
    Body,
    /// Text of its own, from a comment.
    Named(String),
    /// A value of another type, which `place` refuses.
    Other,
}

impl Source {
    /// `({source})` with its first colon a space; "" for a body entry; the
    /// refusal of a source that is not text.
    fn place(&self) -> Result<String, Why> {
        match self {
            Source::Body => Ok(String::new()),
            Source::Named(source) => Ok(format!(" ({})", source.replacen(':', " ", 1))),
            Source::Other => Err("a source is not text"),
        }
    }
}

/// A source is read as `from_body` read it, whatever its shape: the shape
/// is refused only when its line prints.
impl<'de> Deserialize<'de> for Source {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Source, D::Error> {
        Ok(match Value::deserialize(d)? {
            Value::Null | Value::Bool(false) => Source::Body,
            Value::String(source) if source == "body" => Source::Body,
            Value::String(source) => Source::Named(source),
            _ => Source::Other,
        })
    }
}

/// A field of an entry as `\(...)` printed it, whatever its shape.
fn shown<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Value::deserialize(d).map(|v| v.jq_shown())
}

/// An entry of images, files or leftOut, read as the lines of `said` print
/// it. The words are what the interpolation printed: a field that is not
/// there prints as null, a field of another shape prints as `\(...)` printed
/// it, and keys it does not print are passed over. An entry of another shape
/// is the refusal of `.key`, through [`Listed`].
#[derive(Debug, Deserialize)]
#[serde(default)]
struct Entry {
    source: Source,
    #[serde(deserialize_with = "shown")]
    link: String,
    #[serde(deserialize_with = "shown")]
    file: String,
    #[serde(rename = "sha256", deserialize_with = "shown")]
    sha: String,
    #[serde(deserialize_with = "shown")]
    reason: String,
}

/// The entry of null: every field null.
impl Default for Entry {
    fn default() -> Entry {
        let null = || "null".to_string();
        Entry {
            source: Source::Body,
            link: null(),
            file: null(),
            sha: null(),
            reason: null(),
        }
    }
}

/// An entry as `.[]` gives it: an object reads into [`Entry`], null is the
/// entry of nulls, and anything else, a list too, is the refusal of `.key`.
struct Listed;

impl<'de> Visitor<'de> for Listed {
    type Value = Entry;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object or null")
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<Entry, E> {
        Ok(Entry::default())
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Entry, A::Error> {
        Entry::deserialize(serde::de::value::MapAccessDeserializer::new(map))
    }
}

impl Entry {
    /// One entry as `.[]` gives it, through [`Listed`]: the refusal is that
    /// of `.key` of what is no object.
    fn read<'de, D: Deserializer<'de>>(d: D) -> Result<Entry, Why> {
        d.deserialize_any(Listed).map_err(|_| NOT_OBJECT)
    }

    /// The source's place in the line.
    fn place(&self) -> Result<String, Why> {
        self.source.place()
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// One manifest of the said directory, read as the jq said it. The lines are
/// not made until [`Said::text`]: a source of another shape refuses the
/// manifest only when its line is printed, as `place` refused it then.
#[derive(Debug)]
pub(crate) struct Said {
    images: Vec<Entry>,
    files: Vec<Entry>,
    /// The left-out entries, read when their block prints: the jq read a
    /// link and a reason of each only then.
    left: Vec<Value>,
    /// `leftOutMore` when it says more: a number above zero, as jq printed it.
    more: Option<String>,
}

impl Said {
    /// The comment that says what was given, or nothing when the manifest
    /// lists nothing.
    ///
    /// The links are of the shape tehas takes and the reasons are tehas's, so
    /// nothing of the issue's own words is posted back. What was shown is said
    /// as the sandbox image says it: a cycle is told it was given the images
    /// only when the pi-rukas inside reads them (`reads` 1), and when the
    /// image does not say, the comment does not claim a picture was seen
    /// either. No pi-rukas reads the text files yet.
    pub(crate) fn text(&self, what: &str, reads: &str, build: &str) -> Result<Option<String>, Why> {
        let (i, f) = (self.images.len(), self.files.len());
        if i + f + self.left.len() == 0 {
            return Ok(None);
        }
        let from = if self
            .images
            .iter()
            .chain(&self.files)
            .any(|e| !matches!(e.source, Source::Body))
        {
            "the issue and its comments"
        } else {
            "the issue text"
        };

        let n = format!("{} from {from}", plural(i, "image", "images"));
        let mut head = Vec::new();
        if i > 0 && reads == "1" {
            head.push(format!("Tehas gave this {what} {n}."));
        } else if i > 0 {
            let them = if i == 1 { "it" } else { "them" };
            let rest = if reads == "0" {
                "The pi-rukas in the sandbox image does not read them, so no agent was shown one."
                    .to_string()
            } else {
                format!("The sandbox image does not say whether its pi-rukas reads them: rebuild it with {build}, which records the answer.")
            };
            head.push(format!(
                "Tehas fetched {n} and mounted {them} read-only in the container of this {what}. {rest}"
            ));
        }
        if f > 0 {
            head.push(format!(
                "Tehas fetched {} from {from} for this {what} and lists them in its manifest. The pi-rukas in the sandbox image does not read them yet: its agents are not shown them.",
                plural(f, "file", "files")
            ));
        }

        let mut parts = Vec::new();
        if !head.is_empty() {
            parts.push(head.join(" "));
        }
        if i + f > 0 {
            let lines = self
                .images
                .iter()
                .chain(&self.files)
                .map(|e| {
                    Ok(format!(
                        "- {}{}: {}, sha256 {}",
                        e.link,
                        e.place()?,
                        e.file,
                        e.sha
                    ))
                })
                .collect::<Result<Vec<_>, Why>>()?;
            parts.push(lines.join("\n"));
        }
        if !self.left.is_empty() {
            let lines = self
                .left
                .iter()
                .map(|e| {
                    // `.key` of what is no object is the one refusal of an
                    // entry's read.
                    let e = Entry::read(e)?;
                    Ok(format!("- {}{}: {}", e.link, e.place()?, e.reason))
                })
                .collect::<Result<Vec<_>, Why>>()?;
            let mut part = format!("Left out:\n{}", lines.join("\n"));
            if let Some(more) = &self.more {
                part.push_str(&format!("\nand {more} more, in the manifest"));
            }
            parts.push(part);
        }
        Ok(Some(parts.join("\n\n")))
    }
}

impl<'de> Deserialize<'de> for Said {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Said, D::Error> {
        let m = Value::deserialize(d)?;
        // The files of a manifest that fetches no files are not there at all,
        // as with `// []` in the jq: an absent or false list is an empty one.
        let files = or_none(get(&m, "files").map_err(D::Error::custom)?);
        let images = get(&m, "images").map_err(D::Error::custom)?;
        let left = get(&m, "leftOut").map_err(D::Error::custom)?;
        let sum = (|| -> Result<f64, Why> {
            Ok(images.jq_length()? + files.jq_length()? + left.jq_length()?)
        })()
        .map_err(D::Error::custom)?;
        if sum <= 0.0 {
            return Ok(Said {
                images: Vec::new(),
                files: Vec::new(),
                left: Vec::new(),
                more: None,
            });
        }
        let (Value::Array(images), Value::Array(files)) = (images, files) else {
            return Err(D::Error::custom("images and files are not lists"));
        };
        // `.[]` of the left-out: of a list and of an object, nothing else.
        let left = or_none(left)
            .jq_items()
            .ok_or_else(|| D::Error::custom("not a list"))?;
        // The images and the files are read first and in order: the first
        // entry that is no object refuses the manifest, as `from_body` did
        // before a line was printed. The left-out entries wait for their
        // lines, as they did in the jq.
        let images = images
            .iter()
            .map(|e| Entry::read(e).map_err(D::Error::custom))
            .collect::<Result<Vec<_>, _>>()?;
        let files = files
            .iter()
            .map(|e| Entry::read(e).map_err(D::Error::custom))
            .collect::<Result<Vec<_>, _>>()?;
        let more = match get(&m, "leftOutMore") {
            Ok(more @ Value::Number(_)) if more.as_f64().is_some_and(|n| n > 0.0) => {
                Some(more.to_string())
            }
            _ => None,
        };
        Ok(Said {
            images,
            files,
            left,
            more,
        })
    }
}

/// Said of a directory's manifest; nothing when it lists nothing.
pub fn said_of(dir: &str, what: &str, reads: &str, build: &str) -> Result<Option<String>, Refused> {
    let path = format!("{dir}/manifest.json");
    let mut out = Vec::new();
    for m in values_of(&path)? {
        let said: Said =
            serde_json::from_value(m).map_err(|e| ("unreadable", format!("{path}: {e}")))?;
        out.extend(
            said.text(what, reads, build)
                .map_err(|why| ("unreadable", format!("{path}: {why}")))?,
        );
    }
    Ok((!out.is_empty()).then(|| out.join("\n")))
}

// --- attach changed -----------------------------------------------------------

/// A manifest for `changed`: the approval and the entries of its images and
/// files, read as the comparison read them. What the comparison refused is
/// the absence of a manifest: [`Changed`] holds none of it.
#[derive(Debug)]
struct Changed {
    approval: Value,
    rows: Vec<Row>,
}

/// One entry, known by its link and its path in the archive: the files of an
/// archive share the link.
#[derive(Debug)]
struct Row {
    /// None when the entry refused to be read: its link is not text. The
    /// comparison reads the entries in order and can answer before it
    /// reaches such a row; reaching one says none, as the base did.
    link: Option<String>,
    /// The key of the comparison: the link and the path, one above the other.
    at: String,
    path: String,
    sha: Value,
    zip: Option<String>,
}

/// The paths of each archive: one given in both must give the same set.
type Paths = BTreeMap<String, BTreeSet<String>>;

impl Row {
    /// The row's path in its archive's set, when it stands in an archive.
    fn add_to(&self, paths: &mut Paths) {
        if let Some(zip) = &self.zip {
            paths
                .entry(zip.clone())
                .or_default()
                .insert(self.path.clone());
        }
    }
}

impl Changed {
    fn changed_from(&self, new: &Changed) -> Option<String> {
        if self.approval.is_null() || self.approval != new.approval {
            return None;
        }
        let (mut old, mut old_paths) = (Map::new(), Paths::new());
        for row in &self.rows {
            old.insert(row.at.clone(), row.sha.clone());
            row.add_to(&mut old_paths);
        }
        let mut new_paths = Paths::new();
        for row in &new.rows {
            // Where the base read the entry and refused it, the comparison
            // says none: nothing stands before it to answer with.
            let link = row.link.as_ref()?;
            match old.get(&row.at) {
                Some(sum) if !sum.is_null() && *sum != row.sha => return Some(link.clone()),
                _ => {}
            }
            row.add_to(&mut new_paths);
        }
        new_paths
            .into_iter()
            .find(|(zip, paths)| old_paths.get(zip).is_some_and(|was| was != paths))
            .map(|(zip, _)| zip)
    }
}

impl<'de> Deserialize<'de> for Changed {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Changed, D::Error> {
        let m = Value::deserialize(d)?;
        let approval = get(&m, "approval").map_err(D::Error::custom)?;
        if approval.is_null() {
            return Err(D::Error::custom("no approval"));
        }
        let entries = |key: &str| -> Items {
            get(&m, key)
                .ok()
                .and_then(|v| v.jq_items())
                .unwrap_or_default()
        };
        let mut rows = Vec::new();
        for e in entries("images").into_iter().chain(entries("files")) {
            // The base read an entry's link first and refused the whole
            // comparison on a link that is not text, before reading what
            // stands behind it. So a refused entry stays a row without a
            // link and its other fields stay unread: the loop answers
            // before it reaches one, and says none when it reaches one.
            let row = match get(&e, "link").ok().and_then(Value::as_str) {
                None => Row {
                    link: None,
                    at: String::new(),
                    path: String::new(),
                    sha: Value::Null,
                    zip: None,
                },
                Some(link) => {
                    let path = get(&e, "path")
                        .ok()
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    Row {
                        link: Some(link.to_string()),
                        at: format!("{link}\n{path}"),
                        path,
                        sha: get(&e, "sha256").cloned().unwrap_or(Value::Null),
                        zip: get(&e, "zip")
                            .ok()
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    }
                }
            };
            rows.push(row);
        }
        Ok(Changed {
            approval: approval.clone(),
            rows,
        })
    }
}

/// The same link of the same approval must give the same bytes: what was
/// approved is what a retry of it fetches. The first link that did not; a
/// manifest that cannot be read holds nothing to compare, so it says none.
pub fn changed(kept: &str, new: &str) -> Option<String> {
    let new: Vec<Value> = values(new).ok()?;
    let new: Changed =
        serde_json::from_value(new.into_iter().next().unwrap_or(Value::Null)).ok()?;
    let kept: Vec<Value> = values(kept).ok()?;
    kept.into_iter()
        .filter_map(|k| serde_json::from_value::<Changed>(k).ok())
        // The base read the earlier manifest whole before the new one and
        // dropped it on any refused entry: a manifest with one holds
        // nothing to compare, even where the refused entry stands last.
        .filter(|k| k.rows.iter().all(|r| r.link.is_some()))
        .find_map(|k| k.changed_from(&new))
}

pub fn changed_of(kept: &str, new: &str) -> Option<String> {
    changed(&read(kept).ok()?, &read(new).ok()?)
}

// --- attach left-out ----------------------------------------------------------

/// The reason of a link and the settings' own words, or nothing for a cycle
/// that is given attachments by tehas_issue_images. No `files` is a caller
/// that gives no files, as a cycle of 2.0.
fn not_given(images: &str, files: &str) -> Option<(&'static str, &'static str)> {
    match (images, files) {
        ("0", "") => Some((
            "This instance gives a cycle no images (TEHAS_WORK_IMAGES=0).",
            "TEHAS_WORK_IMAGES=0",
        )),
        ("0", "0") => Some((
            "This instance gives a cycle no images and no files (TEHAS_WORK_IMAGES=0, TEHAS_WORK_FILES=0).",
            "TEHAS_WORK_IMAGES=0, TEHAS_WORK_FILES=0",
        )),
        ("0", "1") => Some((
            "This instance gives a cycle no images (TEHAS_WORK_IMAGES=0).",
            "TEHAS_WORK_IMAGES=0",
        )),
        ("1", "0") => Some((
            "This instance gives a cycle no files (TEHAS_WORK_FILES=0).",
            "TEHAS_WORK_FILES=0",
        )),
        _ => None,
    }
}

/// A link and where it came from.
#[derive(Debug)]
pub struct Linked {
    pub source: String,
    pub link: String,
}

/// The record's links of the shape tehas takes, whatever the record holds, once
/// each.
pub fn record_links(record: &Value) -> Vec<Linked> {
    let mut out: Vec<Linked> = Vec::new();
    for link in record["links"].as_array().into_iter().flatten() {
        if let Some(link) = link.as_str().filter(|l| is_link(l)) {
            if !out.iter().any(|have| have.link == link) {
                out.push(Linked {
                    source: "body".to_string(),
                    link: link.to_string(),
                });
            }
        }
    }
    out
}

/// An approval record of the shape tehas reads: links of its own, and an at,
/// a by and a how of the words tehas says. A record of another shape holds
/// no approval.
#[derive(Debug)]
pub(crate) struct Record {
    at: String,
    by: String,
    how: String,
    links: Vec<Linked>,
}

impl<'de> Deserialize<'de> for Record {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Record, D::Error> {
        let r = Value::deserialize(d)?;
        let given = |key: &str| r.get(key).unwrap_or(&NULL);
        if !r.is_object()
            || !r["links"].is_array()
            || !given("at").jq_matches(&AT)
            || !given("by").jq_matches(&BY)
            || !given("how").jq_matches(&HOW)
        {
            return Err(D::Error::custom(
                "the approval record is not of the shape tehas reads",
            ));
        }
        Ok(Record {
            at: given("at").as_str().unwrap_or_default().to_string(),
            by: given("by").as_str().unwrap_or_default().to_string(),
            how: given("how").as_str().unwrap_or_default().to_string(),
            links: record_links(&r),
        })
    }
}

/// A manifest of the same file as it was, read for the one question
/// `left_out_manifest` asks of it.
#[derive(Debug)]
pub(crate) struct Prev {
    /// The approval's words when the approval is the object tehas writes:
    /// `at`, `by` and `how`, and nothing else. `None` answers no comparison.
    approval: Option<(String, String, String)>,
    /// What `length` answers for `or_none` of the list, held as jq would have
    /// answered it. A boolean's refusal waits, as it did, for a comparison
    /// that names the same approval.
    images: Result<f64, Why>,
    files: Result<f64, Why>,
}

impl Prev {
    /// The kept manifest of this approval, with images or files to keep.
    fn keeps(&self, record: &Record) -> Result<bool, Why> {
        let same = self.approval.as_ref().is_some_and(|(at, by, how)| {
            *at == record.at && *by == record.by && *how == record.how
        });
        if !same {
            return Ok(false);
        }
        Ok(self.images? + self.files? > 0.0)
    }
}

impl<'de> Deserialize<'de> for Prev {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Prev, D::Error> {
        let m = Value::deserialize(d)?;
        if !m.is_object() {
            return Err(D::Error::custom("not an object"));
        }
        let approval = m
            .get("approval")
            .and_then(Value::as_object)
            .filter(|a| a.len() == 3)
            .and_then(|a| {
                let at = a.get("at")?.as_str()?;
                let by = a.get("by")?.as_str()?;
                let how = a.get("how")?.as_str()?;
                Some((at.to_string(), by.to_string(), how.to_string()))
            });
        let length = |key: &str| or_none(m.get(key).unwrap_or(&NULL)).jq_length();
        Ok(Prev {
            approval,
            images: length("images"),
            files: length("files"),
        })
    }
}

/// The manifest of a cycle given nothing, and the line that says the gap;
/// nothing for an issue that links nothing. An earlier manifest of the same
/// approval that lists images or files keeps them: `changed` holds a later
/// cycle of that approval to them, and throwing them away would let a link that
/// now serves other bytes start a cycle undetected.
pub(crate) fn left_out_manifest(
    issue: &Value,
    record: &Record,
    reason: &str,
    given: &str,
    prev: Option<(&Prev, &Ordered)>,
) -> Result<Option<(String, String)>, Why> {
    if record.links.is_empty() {
        return Ok(None);
    }
    let mut images = "[]".to_string();
    let mut files = None;
    if let Some((old, kept)) = prev {
        if old.keeps(record)? {
            images = Ordered::or_none(kept.get("images"));
            files = kept.get("files").map(Ordered::to_string);
        }
    }

    let total = record.links.len();
    let listed = total.min(MOST_LEFT);
    let more = total - listed;
    let left = record
        .links
        .iter()
        .take(MOST_LEFT)
        .map(|l| {
            format!(
                r#"{{"link":{},"reason":{},"source":{}}}"#,
                Value::from(cut(&l.link, CUT_LINK)),
                Value::from(reason),
                Value::from(l.source.as_str())
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let at = &record.at;
    let by = &record.by;
    let none = format!("gives a cycle none ({given}): no directory is mounted and PI_ENSEMBLE_EXTRA_IMAGE_DIRS is not set");
    let manifest = format!(
        r#"{{"version":{},"issue":{issue},"images":{images},"approval":{{"at":{},"by":{},"how":{}}},"leftOut":[{left}],"leftOutMore":{more}{},"linksUnavailable":{}}}"#,
        crate::manifest::VERSION,
        Value::from(at.as_str()),
        Value::from(by.as_str()),
        Value::from(record.how.as_str()),
        files.map_or(String::new(), |f| format!(r#","files":{f}"#)),
        Value::from(format!("This instance {none}.")),
    );
    let mut gap = format!(
        "the approval record of issue {} (approved {at} by {by}) lists {total} attachment{} and this instance {none}",
        issue.jq_shown(),
        if total == 1 { "" } else { "s" },
    );
    if more > 0 {
        gap.push_str(&format!("; its manifest lists the first {listed} of them"));
    }
    Ok(Some((manifest, gap)))
}

/// A cycle given nothing still says what it was not given. The links come from
/// the dispatcher's approval record alone, and that record is the issue's text
/// as it was when the label was applied, so what this writes is about that
/// approval, not about the text today. The manifest goes to `file` whole or not
/// at all. Answers the line that says the gap, or nothing when there is nothing
/// to say; a record or a kept manifest that cannot be read, or a manifest that
/// cannot be written, is a refusal.
pub fn left_out(
    issue: &str,
    file: &str,
    record: &str,
    images: &str,
    files: &str,
) -> Result<Option<String>, Refused> {
    let on_disk = fs::symlink_metadata(file).ok();
    if on_disk
        .as_ref()
        .is_some_and(|m| m.is_symlink() || m.is_dir())
    {
        return Ok(None);
    }
    let Some((reason, given)) = not_given(images, files) else {
        return Ok(None);
    };
    let unreadable = |what: &str, e: String| -> Refused { ("unreadable", format!("{what}: {e}")) };
    let issue: Value =
        serde_json::from_str(issue).map_err(|e| unreadable("the issue", e.to_string()))?;
    let (mut old, mut kept) = (Vec::new(), Vec::<Ordered>::new());
    if on_disk.is_some_and(|m| m.is_file()) {
        let text = read(file)?;
        old = values(&text).map_err(|e| unreadable(file, e.to_string()))?;
        kept = values(&text).map_err(|e| unreadable(file, e.to_string()))?;
    }
    let Some(record_value) = values_of(record)?.into_iter().next() else {
        return Ok(None);
    };
    let approval: Record =
        serde_json::from_value(record_value).map_err(|e| unreadable(record, e.to_string()))?;
    let prev: Option<Prev> = old
        .first()
        .and_then(|old: &Value| serde_json::from_value::<Prev>(old.clone()).ok());
    let composed = left_out_manifest(
        &issue,
        &approval,
        reason,
        given,
        prev.as_ref().zip(kept.first()),
    )
    .map_err(|why| unreadable(record, why.to_string()))?;
    let Some((manifest, gap)) = composed else {
        return Ok(None);
    };
    write_whole(Path::new(file), &manifest)?;
    Ok(Some(gap))
}

fn write_whole(file: &Path, manifest: &str) -> Result<(), Refused> {
    let new = format!("{}.new", file.display());
    let written = fs::write(&new, format!("{manifest}\n")).and_then(|()| fs::rename(&new, file));
    written.map_err(|e| {
        let _ = fs::remove_file(&new);
        ("unwritable", format!("{}: {e}", file.display()))
    })
}
