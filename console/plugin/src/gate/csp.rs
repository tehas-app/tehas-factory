//! The browser's policy of a plugin's page (docs/specs/2026-11-21-plugins-web.md,
//! "The browser's policy"): a pure function from a document's bytes to its
//! `Content-Security-Policy`. Each inline `<script>` and `<style>` block is
//! hashed with sha256 and named in that document's policy; nothing of the
//! plugin's can add a source. A document with an inline event handler
//! (`onclick=`) or `<meta http-equiv="refresh">` gets no policy: the gate
//! serves an error page in its place.
//!
//! The policy is worked out once, when a refresh swaps its view in
//! ([`keep`]), and kept in the view by the sha256 of the page's bytes; the
//! gate takes the sha256 of the bytes it serves and looks the policy up
//! ([`kept`]), and reads no page on a request. A page past the 16 MiB a
//! refresh reads is marked by its place ([`past`]) and gets an error page;
//! any other page with no kept policy gets the strictest ([`strictest`]).

use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;
use tehas_core::file::base64;
use tehas_core::plugin::page::{self, Part};
use tehas_core::sum::sha256_hex;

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
                "it builds or compares more than {} elements, {} attributes or {} bytes of attributes",
                page::MOST_ELEMENTS,
                page::MOST_ATTRIBUTES,
                page::MOST_ATTRIBUTE_BYTES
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
/// read does (more than 65,536 elements, 262,144 attributes or 4 MiB of
/// attributes built or compared, or an element of more than 256
/// attributes), so the reader stops there and what it holds is bounded;
/// it reads when a view is swapped in, never on a request. What the reader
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
                Part::Comment { .. } | Part::Error { .. } | Part::More { .. } => continue,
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
    HAND.with(|h| h.set(h.get() + 1));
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

thread_local! {
    static HAND: Cell<usize> = const { Cell::new(0) };
}

/// How many reads of a page this thread has begun, the tree builder's and
/// the hand reader's here. The gate answers a request with none, which a
/// test holds.
pub fn reads() -> usize {
    page::reads() + HAND.with(Cell::get)
}

/// `doc` with the import map `map` as its first script, where
/// `page::import_map_at` places it, the tokenizer of the page's reads
/// reading the page: just after the `<head>` start tag, or else just
/// after the doctype and an `<html>` start tag, before any other tag or
/// text. The browser's policy then names the map by its hash, as any
/// inline script.
pub fn with_import_map(doc: &[u8], map: &str) -> Vec<u8> {
    placed(doc, page::import_map_at(doc), map)
}

/// `doc` with the import map `map` at `at`, a place
/// `page::import_map_at` found and [`keep`] kept.
pub fn placed(doc: &[u8], at: usize, map: &str) -> Vec<u8> {
    let at = at.min(doc.len());
    let block = format!("<script type=\"importmap\">{map}</script>");
    [&doc[..at], block.as_bytes(), &doc[at..]].concat()
}

/// The policy of the gate's own pages, whose blocks are `b`, framed by the
/// view itself and the dashboard at `dashboard` (`https://<TEHAS_DOMAIN>`).
/// It keeps `connect-src 'self'`: the sign-in polls its session at the top
/// level. A view's page gets [`around`].
pub fn policy(b: &Blocks, dashboard: &str) -> String {
    directives(&sources(b), dashboard, "'self'")
}

/// The script and style sources of a document whose blocks are `b`: the
/// part of its policy that is its own, which [`keep`] keeps.
pub fn sources(b: &Blocks) -> String {
    let with = |list: &[String]| {
        let mut s = "'self'".to_string();
        for h in list {
            s.push(' ');
            s.push_str(h);
        }
        s
    };
    format!(
        "script-src {}; style-src {}",
        with(&b.scripts),
        with(&b.styles)
    )
}

/// The directives of a page of the script and style sources `sources`,
/// which may connect to `connect`.
fn directives(sources: &str, dashboard: &str, connect: &str) -> String {
    format!(
        "default-src 'none'; {sources}; style-src-attr 'unsafe-inline'; \
         img-src 'self' data:; font-src 'self' data:; connect-src {connect}; frame-src 'self'; \
         frame-ancestors 'self' {dashboard}; form-action 'self'; base-uri 'none'; \
         object-src 'none'; worker-src 'none'; manifest-src 'none'"
    )
}

/// The policy of a view's page of the script and style sources `sources`.
/// It connects nowhere, its own origin among them: a view talks only over
/// its port. Its `sandbox allow-scripts` makes its origin opaque wherever it
/// is shown, in the dock's frame or in a tab of its own (`open: "page"`), so
/// it holds no cookie and no storage of the plugin's origin.
pub fn around(sources: &str, dashboard: &str) -> String {
    format!(
        "{}; sandbox allow-scripts",
        directives(sources, dashboard, "'none'")
    )
}

/// The policy of a view's page with no kept policy: no inline script or
/// style, a style attribute among them, nothing from another origin, and
/// `sandbox` with no token, under which a browser runs no script, the
/// page's own files among them, and follows no meta refresh. The policy
/// still names the view's own style sheets, images, fonts and frames,
/// and `form-action 'self'`, which the sandbox leaves no form to use, and
/// connects nowhere, as [`around`].
pub fn strictest(dashboard: &str) -> String {
    let p = directives(&sources(&Blocks::default()), dashboard, "'none'")
        .replace("style-src-attr 'unsafe-inline'", "style-src-attr 'none'");
    format!("{p}; sandbox")
}

/// Where a view keeps the policies of its pages, each in a file named by
/// the sha256 of the page's bytes. The gate serves no path of `/_`.
pub const KEPT: &str = "_tehas/policy";

/// The largest kept policy the gate reads.
pub const KEPT_MAX: u64 = 1 << 20;

/// What a view kept of one page: where the import map goes, and the
/// sources of the page as it is (`plain`) and with the map (`mapped`), or
/// why that page is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub at: usize,
    pub plain: Result<String, String>,
    pub mapped: Result<String, String>,
}

/// The kept text of `doc`, read with the import map `map` and without:
/// `at <place>`, then a `plain` and a `mapped` line, each the sources or
/// `refused <why>`.
pub fn record(doc: &[u8], map: &str) -> String {
    let line = |name: &str, doc: &[u8]| match blocks(doc) {
        Ok(b) => format!("{name} {}\n", sources(&b)),
        Err(why) => format!("{name} refused {}\n", why.why()),
    };
    let at = page::import_map_at(doc);
    format!(
        "at {at}\n{}{}",
        line("plain", doc),
        line("mapped", &placed(doc, at, map))
    )
}

/// What `view` kept of the page `doc`: its record, found by the sha256 of
/// the bytes and split into its three lines, with no read of the page.
/// None: no record, or one that is not of the shape [`record`] writes.
pub fn kept(view: &Path, doc: &[u8]) -> Option<Kept> {
    let file = view.join(KEPT).join(sha256_hex(doc));
    let meta = std::fs::symlink_metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > KEPT_MAX {
        return None;
    }
    let text = std::fs::read_to_string(&file).ok()?;
    let mut lines = text.lines();
    let at = lines.next()?.strip_prefix("at ")?.parse().ok()?;
    let side = |line: Option<&str>, name: &str| -> Option<Result<String, String>> {
        let rest = line?.strip_prefix(name)?.strip_prefix(' ')?;
        Some(match rest.strip_prefix("refused ") {
            Some(why) => Err(why.to_string()),
            None => Ok(rest.to_string()),
        })
    };
    let plain = side(lines.next(), "plain")?;
    let mapped = side(lines.next(), "mapped")?;
    Some(Kept { at, plain, mapped })
}

/// Where a view marks the pages past [`VIEW_KEPT`], unread, each by an
/// empty file named by the sha256 of its place in the view. The gate serves
/// no path of `/_`.
pub const PAST: &str = "_tehas/past";

/// The largest page of a view a refresh keeps the policy of, and the gate
/// serves: a larger page is not read, and the gate answers 404 for it.
pub const PAGE_KEPT: u64 = 512 << 10;

/// The most bytes of pages a refresh reads to keep their policies: once
/// the next page would pass it, that page and the rest are not read and
/// are marked [`past`], and the gate serves an error page for each.
pub const VIEW_KEPT: u64 = 16 << 20;

/// The name of the mark of the page at `rel` in its view.
fn past_name(rel: &Path) -> String {
    sha256_hex(rel.as_os_str().as_encoded_bytes())
}

/// Whether the refresh of `view` marked the page at `rel`, its place in
/// the view, as past [`VIEW_KEPT`]. Reads no page.
pub fn past(view: &Path, rel: &Path) -> bool {
    std::fs::symlink_metadata(view.join(PAST).join(past_name(rel))).is_ok_and(|m| m.is_file())
}

/// Works out the policy of the pages of the view at `view` and keeps
/// each in `_tehas/policy/`, as [`record`] gives it, the pages read with
/// the import map `map` and without, to [`PAGE_KEPT`] a page and
/// [`VIEW_KEPT`] in all. Returns what it wrote under `_tehas`, which
/// put_view takes: each path, `/` between segments, `None` for a
/// directory and the sha256 hex of a file's bytes.
pub fn keep(view: &Path, map: &str) -> std::io::Result<BTreeMap<String, Option<String>>> {
    keep_within(view, map, PAGE_KEPT, VIEW_KEPT)
}

/// [`keep`], to `page_most` bytes a page and `view_most` in all. A page is
/// a file the gate serves as HTML; `_tehas/` itself is not read. The
/// directories are walked in the order of their names, each file is read
/// once and counted against `view_most`, and a page of bytes already
/// kept is not worked again. A page over `page_most` is passed over; once
/// the next page would pass `view_most`, it and every page after it of at
/// most `page_most` are marked [`past`] in `_tehas/past/`, unread.
///
/// `view` is a refresh's out, which the plugin wrote: a `_tehas` of any
/// kind already in it is refused before anything is written. keep makes
/// `_tehas` and every file in it new, and reads no page through a link.
/// A keep refused part way can leave a part of `_tehas` in `view`, which
/// a keep after refuses: a refresh builds a fresh out each time and never
/// runs keep again on an out a failed run left.
pub fn keep_within(
    view: &Path,
    map: &str,
    page_most: u64,
    view_most: u64,
) -> std::io::Result<BTreeMap<String, Option<String>>> {
    use tehas_core::file::{read_regular, ReadError};
    let own = view.join("_tehas");
    if std::fs::symlink_metadata(&own).is_ok() {
        return Err(std::io::Error::other("_tehas is already in the view"));
    }
    let (to, marks) = (view.join(KEPT), view.join(PAST));
    let mut wrote = BTreeMap::new();
    for dir in [&own, &to, &marks] {
        std::fs::create_dir(dir)?;
    }
    let under = |dir: &str| dir.trim_start_matches("_tehas/").to_string();
    for dir in [KEPT, PAST] {
        wrote.insert(under(dir), None);
    }
    let mut new = |dir: &str, name: String, text: &[u8]| {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(view.join(dir).join(&name))?
            .write_all(text)?;
        let at = format!("{}/{name}", under(dir));
        wrote.insert(at, Some(sha256_hex(text)));
        std::io::Result::Ok(())
    };
    let mut done = std::collections::HashSet::new();
    let mut read = 0u64;
    let mut over = false;
    let mut todo = vec![view.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let mut entries = std::fs::read_dir(&dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        let mut dirs = Vec::new();
        for entry in entries {
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if path != view.join("_tehas") {
                    dirs.push(path);
                }
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !kind.is_file() || !super::kind(&name).starts_with("text/html") {
                continue;
            }
            let len = entry.metadata()?.len();
            if len > page_most {
                continue;
            }
            let rel = path.strip_prefix(view).unwrap_or(&path);
            over = over || read + len > view_most;
            if over {
                new(PAST, past_name(rel), b"")?;
                continue;
            }
            let doc = match read_regular(&path, page_most) {
                Ok((doc, _)) => Some(doc),
                Err(ReadError::TooLarge) => None,
                Err(ReadError::Io(e)) => return Err(e),
                Err(_) => {
                    return Err(std::io::Error::other(format!(
                        "{} is not a file",
                        rel.display()
                    )))
                }
            };
            read += doc.as_ref().map_or(page_most + 1, |d| d.len() as u64);
            let Some(doc) = doc.filter(|_| read <= view_most) else {
                over = true;
                new(PAST, past_name(rel), b"")?;
                continue;
            };
            let sum = sha256_hex(&doc);
            if !done.insert(sum.clone()) {
                continue;
            }
            new(KEPT, sum, record(&doc, map).as_bytes())?;
        }
        todo.extend(dirs.into_iter().rev());
    }
    Ok(wrote)
}

/// The policy of what is not a page: nothing runs, nothing loads.
pub fn file_policy(dashboard: &str) -> String {
    format!("default-src 'none'; frame-ancestors 'self' {dashboard}; sandbox")
}

#[cfg(test)]
mod view_policy_tests {
    use super::*;

    const D: &str = "https://example.org";

    /// The policy test/browser/plugin-view-check.mjs serves a view with is
    /// this one, whole: both read it from one file, with the page's one
    /// script and the dashboard filled in.
    #[test]
    fn the_browser_check_serves_the_view_s_policy_as_the_gate_makes_it() {
        let file = include_str!("../../../../test/fixtures/plugin-view-policy.txt");
        let script = hash(b"{}");
        let want = file
            .trim_end()
            .replace("{script}", &script)
            .replace("{dashboard}", D);
        let b = Blocks {
            scripts: vec![script],
            styles: Vec::new(),
        };
        assert_eq!(around(&sources(&b), D), want);
    }

    /// A view's page reaches no origin of its own, its own among them, and
    /// runs with an opaque origin wherever it is shown: in the dock's frame
    /// or in a tab of its own.
    #[test]
    fn a_view_s_page_connects_nowhere_and_runs_opaque() {
        let p = around("script-src 'self'; style-src 'self'", D);
        assert!(p.contains("; connect-src 'none';"), "{p}");
        assert!(!p.contains("connect-src 'self'"), "{p}");
        assert!(p.ends_with("; sandbox allow-scripts"), "{p}");
        assert_eq!(p.matches("sandbox").count(), 1, "{p}");
    }

    /// The strictest runs nothing, so its one sandbox has no token.
    #[test]
    fn the_strictest_connects_nowhere_and_runs_nothing() {
        let p = strictest(D);
        assert!(p.contains("; connect-src 'none';"), "{p}");
        assert!(p.ends_with("; sandbox"), "{p}");
        assert_eq!(p.matches("sandbox").count(), 1, "{p}");
    }

    /// The gate's own pages keep their policy: the sign-in polls its
    /// session at the top level.
    #[test]
    fn the_gate_s_own_pages_keep_their_policy() {
        assert_eq!(
            policy(&Blocks::default(), D),
            "default-src 'none'; script-src 'self'; style-src 'self'; style-src-attr 'unsafe-inline'; \
             img-src 'self' data:; font-src 'self' data:; connect-src 'self'; frame-src 'self'; \
             frame-ancestors 'self' https://example.org; form-action 'self'; base-uri 'none'; \
             object-src 'none'; worker-src 'none'; manifest-src 'none'"
        );
        assert_eq!(
            file_policy(D),
            "default-src 'none'; frame-ancestors 'self' https://example.org; sandbox"
        );
    }
}
