//! The browser's policy of a plugin's page (docs/specs/2026-11-21-plugins-web.md,
//! "The browser's policy"): a pure function from a document's bytes to its
//! `Content-Security-Policy`. Each inline `<script>` and `<style>` block is
//! hashed with sha256 and named in that document's policy; nothing of the
//! plugin's can add a source. A document with an inline event handler
//! (`onclick=`) or `<meta http-equiv="refresh">` gets no policy: the gate
//! serves an error page in its place.

use sha2::{Digest, Sha256};
use tehas_core::file::base64;
use tehas_core::plugin::page::{self, Part};

/// `Permissions-Policy` of every answer of the gate, a page or not.
pub const PERMISSIONS: &str =
    "camera=(), microphone=(), geolocation=(), usb=(), payment=(), clipboard-read=()";
pub const OPENER: &str = "same-origin-allow-popups";

/// Why a document gets no policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// An attribute such as `onclick`, by its name.
    Handler(String),
    Refresh,
    /// Elements nested deeper than 512, where a browser stops nesting and
    /// the reader stops reading.
    Deep,
    /// More elements or attributes than a read builds.
    Large,
    /// An element with more attributes than a read gives one.
    Wide,
}

impl Refused {
    pub fn why(&self) -> String {
        match self {
            Refused::Handler(name) => format!("it has an inline event handler ({name})"),
            Refused::Refresh => "it has a meta refresh".to_string(),
            Refused::Deep => "it nests elements deeper than 512".to_string(),
            Refused::Large => format!(
                "it builds or compares more than {} elements or {} attributes",
                page::MOST_ELEMENTS,
                page::MOST_ATTRIBUTES
            ),
            Refused::Wide => format!(
                "it has an element with more than {} attributes",
                page::MOST_ON_ONE
            ),
        }
    }
}

/// The inline blocks a document holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Blocks {
    pub scripts: Vec<String>,
    pub styles: Vec<String>,
}

/// The source expression of a block's text.
pub fn hash(text: &[u8]) -> String {
    format!("'sha256-{}'", base64(&Sha256::digest(text)))
}

fn lower(b: &[u8]) -> Vec<u8> {
    b.to_ascii_lowercase()
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// An attribute's name, in lower case, and its value.
type Attr = (Vec<u8>, Vec<u8>);

/// A tag's name and its attributes, read from just after `<`. Returns where
/// the tag ends, after its `>`.
fn tag(doc: &[u8], at: usize) -> (Vec<u8>, Vec<Attr>, usize) {
    let mut i = at;
    let name_start = i;
    while i < doc.len() && !doc[i].is_ascii_whitespace() && doc[i] != b'>' && doc[i] != b'/' {
        i += 1;
    }
    let name = lower(&doc[name_start..i]);
    let mut attrs = Vec::new();
    loop {
        while i < doc.len() && (doc[i].is_ascii_whitespace() || doc[i] == b'/') {
            i += 1;
        }
        if i >= doc.len() {
            return (name, attrs, i);
        }
        if doc[i] == b'>' {
            return (name, attrs, i + 1);
        }
        let k = i;
        while i < doc.len() && !doc[i].is_ascii_whitespace() && !b"=>/".contains(&doc[i]) {
            i += 1;
        }
        if i == k {
            i += 1;
            continue;
        }
        let key = lower(&doc[k..i]);
        while i < doc.len() && doc[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = Vec::new();
        if i < doc.len() && doc[i] == b'=' {
            i += 1;
            while i < doc.len() && doc[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < doc.len() && (doc[i] == b'"' || doc[i] == b'\'') {
                let q = doc[i];
                let end = doc[i + 1..]
                    .iter()
                    .position(|&b| b == q)
                    .map_or(doc.len(), |p| i + 1 + p);
                value = doc[i + 1..end].to_vec();
                i = (end + 1).min(doc.len());
            } else {
                let v = i;
                while i < doc.len() && !doc[i].is_ascii_whitespace() && doc[i] != b'>' {
                    i += 1;
                }
                value = doc[v..i].to_vec();
            }
        }
        attrs.push((key, value));
    }
}

/// Where a comment whose text starts at `from` ends, as the HTML parser
/// ends it: `<!-->` and `<!--->` at once, else after the first `-->` or
/// `--!>`, else at the end of the document.
fn comment_end(doc: &[u8], from: usize) -> usize {
    let rest = &doc[from..];
    if rest.starts_with(b">") {
        return from + 1;
    }
    if rest.starts_with(b"->") {
        return from + 2;
    }
    let close = find(doc, b"-->", from).map(|e| e + 3);
    let bang = find(doc, b"--!>", from).map(|e| e + 4);
    match (close, bang) {
        (Some(a), Some(b)) => a.min(b),
        (a, b) => a.or(b).unwrap_or(doc.len()),
    }
}

/// The document's inline blocks, or why it is refused. The page is read as
/// a browser builds it (`tehas_core::plugin::page`, html5ever's tokenizer
/// and tree builder): comments, raw text, character references, `<svg>`
/// and `<math>` and every attribute's name are what a browser reads, with
/// scripting on and off, and a block's text, its line ends as line feeds
/// and its references decoded where a browser decodes them, is the text a
/// browser takes the hash of. A page nested deeper than 512 elements, past
/// what a browser builds, is refused, and so is a page past the work a
/// read does (more than 65,536 elements or 262,144 attributes built or
/// compared, or an element of more than 256 attributes), so the reader
/// stops there and its work on any thread is bounded. What the reader
/// before it refused stays refused ([`earlier`]): a handler or a refresh in
/// what a browser reads as text or a comment serves an error page all the
/// same.
pub fn blocks(doc: &[u8]) -> Result<Blocks, Refused> {
    let text = String::from_utf8_lossy(doc);
    earlier(doc)?;
    let mut out = Blocks::default();
    for scripting in [false, true] {
        for part in page::parts(&text, scripting) {
            let (name, attrs, body) = match part {
                Part::Tag {
                    name, attrs, body, ..
                } => (name, attrs, body),
                Part::Deep { .. } => return Err(Refused::Deep),
                Part::Large { .. } => return Err(Refused::Large),
                Part::Wide { .. } => return Err(Refused::Wide),
                Part::Comment { .. } | Part::Error { .. } => continue,
            };
            if let Some((k, _)) = attrs.iter().find(|(k, _)| k.starts_with("on")) {
                return Err(Refused::Handler(k.clone()));
            }
            let attr = |n: &str| attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v);
            if name == "meta"
                && attr("http-equiv").is_some_and(|v| v.trim().eq_ignore_ascii_case("refresh"))
            {
                return Err(Refused::Refresh);
            }
            let list = match name.as_str() {
                _ if !scripting => continue,
                "script" if attr("src").is_none() => &mut out.scripts,
                "style" => &mut out.styles,
                _ => continue,
            };
            let h = hash(body.unwrap_or_default().as_bytes());
            if !list.contains(&h) {
                list.push(h);
            }
        }
    }
    Ok(out)
}

/// The refusals of the reader `blocks` had before it read the tree, kept
/// so that no page it refused is served: a tag is read near enough to find
/// every attribute name, comments are skipped, and a `<script>` or
/// `<style>` element's text runs to its end tag, whatever it holds.
fn earlier(doc: &[u8]) -> Result<(), Refused> {
    let ldoc = lower(doc);
    let mut i = 0;
    while let Some(lt) = find(doc, b"<", i) {
        if doc[lt..].starts_with(b"<!--") {
            i = comment_end(doc, lt + 4);
            continue;
        }
        let next = doc.get(lt + 1).copied().unwrap_or(b' ');
        if !next.is_ascii_alphabetic() {
            i = lt + 1;
            continue;
        }
        let (name, attrs, end) = tag(doc, lt + 1);
        if let Some((k, _)) = attrs.iter().find(|(k, _)| k.starts_with(b"on")) {
            return Err(Refused::Handler(String::from_utf8_lossy(k).into_owned()));
        }
        let attr = |n: &[u8]| attrs.iter().find(|(k, _)| k == n).map(|(_, v)| lower(v));
        if name == b"meta" && attr(b"http-equiv").is_some_and(|v| v.trim_ascii() == b"refresh") {
            return Err(Refused::Refresh);
        }
        i = end;
        if name == b"script" || name == b"style" {
            let close = [b"</".as_slice(), &name].concat();
            i = find(&ldoc, &close, end).unwrap_or(doc.len());
        }
    }
    Ok(())
}

/// `doc` with the import map `map` as its first script: just after the
/// `<head>` start tag, or else just after the doctype and an `<html>` start
/// tag, before any other tag. The browser's policy then names the map by
/// its hash, as any inline script.
pub fn with_import_map(doc: &[u8], map: &str) -> Vec<u8> {
    let mut at = 0;
    let mut i = 0;
    while let Some(lt) = find(doc, b"<", i) {
        if doc[lt..].starts_with(b"<!--") {
            i = comment_end(doc, lt + 4);
            continue;
        }
        if doc.get(lt + 1) == Some(&b'!') {
            at = find(doc, b">", lt).map_or(doc.len(), |e| e + 1);
            i = at;
            continue;
        }
        let (name, _, end) = tag(doc, lt + 1);
        if name == b"html" || name == b"head" {
            at = end;
            i = end;
            if name == b"head" {
                break;
            }
            continue;
        }
        break;
    }
    let block = format!("<script type=\"importmap\">{map}</script>");
    [&doc[..at], block.as_bytes(), &doc[at..]].concat()
}

/// The policy of a document whose blocks are `b`, framed by the view itself
/// and the dashboard at `dashboard` (`https://<TEHAS_DOMAIN>`).
pub fn policy(b: &Blocks, dashboard: &str) -> String {
    let with = |list: &[String]| {
        let mut s = "'self'".to_string();
        for h in list {
            s.push(' ');
            s.push_str(h);
        }
        s
    };
    format!(
        "default-src 'none'; script-src {}; style-src {}; style-src-attr 'unsafe-inline'; \
         img-src 'self' data:; font-src 'self' data:; connect-src 'self'; frame-src 'self'; \
         frame-ancestors 'self' {dashboard}; form-action 'self'; base-uri 'none'; \
         object-src 'none'; worker-src 'none'; manifest-src 'none'",
        with(&b.scripts),
        with(&b.styles)
    )
}

/// The policy of what is not a page: nothing runs, nothing loads.
pub fn file_policy(dashboard: &str) -> String {
    format!("default-src 'none'; frame-ancestors 'self' {dashboard}; sandbox")
}

/// The policy of `doc`, or why it has none.
pub fn of(doc: &[u8], dashboard: &str) -> Result<String, Refused> {
    blocks(doc).map(|b| policy(&b, dashboard))
}
