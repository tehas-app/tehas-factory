//! Masks tokens (the shapes of crate::secret), keys, passwords, the program's
//! own secret settings, the provider keys the host's models.json holds as
//! literals, the secrets of the files the factory keeps under ~/.config/tehas
//! (crate::kept), and private network addresses.
//!
//! An agent can print its environment and the console file is served by the
//! dashboard, which may be on the internet. The mask is a net for accidents,
//! not a wall: an agent that means to can print a secret in a form no pattern
//! knows.
//!
//! The files of the host are read once for the run, bounded, and by the same
//! rule the store reads a host file by (file::read_regular): a missing,
//! unreadable, oversized, linked or malformed file adds nothing, and nothing
//! says so on any output. A value that is replaced in its file while a
//! program runs is known to the programs started after that, and the one it
//! replaced to none of them.
//!
//! models::keys_ok refuses a literal apiKey that holds `$` or `!` at the load of
//! the commands that check it; the mask serves the programs that do not, so it
//! keeps the `$` half of that rule. A word such as "unused" is a supported
//! literal, and so is short: what keeps it out of the pattern is its length.

use crate::file::read_regular;
use crate::kept::{self, Holds};
use crate::secret::{secret_name, SHORTEST_SECRET};
use crate::served::Folders;
use regex::{Captures, Regex};
use std::cmp::Reverse;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};
use trace::Trace;

mod agreed;
mod escapes;
mod read;
mod sums;
mod trace;
mod whole;

pub use agreed::{agreed, first, holds_a_value, whole_word};
pub use read::mask_stream;
pub(crate) use whole::text_to_cut;
pub use whole::{one_line, one_line_by, text, word, MaskedLine, WITHHELD};

#[cfg(test)]
mod block_tests;
#[cfg(test)]
mod cut_tests;
#[cfg(test)]
mod escaped_tests;
#[cfg(test)]
mod kept_tests;
#[cfg(test)]
mod line_end_tests;
#[cfg(test)]
mod place_tests;
#[cfg(test)]
mod released_tests;
#[cfg(test)]
mod shape_tests;
#[cfg(test)]
mod short_tests;
#[cfg(test)]
mod shown_tests;
#[cfg(test)]
mod ways_tests;
#[cfg(test)]
mod window_tests;

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of the mask is not a regular expression")
}

/// A pattern of the shapes, and the bytes of which every match of it holds
/// one. A log can be millions of short lines, and there a search that finds
/// nothing costs far more than the look for a byte.
struct Shape {
    pattern: Regex,
    needs: &'static [u8],
}

impl Shape {
    fn of(needs: &'static [u8], pattern: &str) -> Shape {
        let pattern = regex(pattern);
        Shape { pattern, needs }
    }

    /// The pattern, for a text it can match in.
    fn on(&self, s: &str) -> Option<&Regex> {
        let searched = s.bytes().any(|c| self.needs.contains(&c));
        #[cfg(test)]
        SEARCHES.with(|n| n.set(n.get() + usize::from(searched)));
        searched.then_some(&self.pattern)
    }
}

#[cfg(test)]
thread_local! {
    /// The texts of this thread that a pattern of the shapes searched.
    static SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

static URL_PASSWORD: LazyLock<Shape> =
    LazyLock::new(|| Shape::of(b"@", r"(?i)([a-z][a-z0-9+.-]*://[^:/\s@]*:)[^@\s/]+@"));
// `NAME=value` where the name is secret by crate::secret::secret_name.
static SECRET_ASSIGNMENT: LazyLock<Shape> = LazyLock::new(|| {
    let words = crate::secret::NAME_WORDS.join("|");
    let pattern = format!(r"(?-u:\b)([A-Z0-9_]*(?:{words})[A-Z0-9_]*=)\S+");
    Shape::of(b"=", &pattern)
});
// A name that ends in one of these words, in any case, then `=` or `:`, as in
// a shell, a YAML file or JSON (`"apiKey": "..."`). The value ends where a
// quote, a separator or white space does, so the rest of the line is kept.
static KEYED_SECRET: LazyLock<Shape> = LazyLock::new(|| {
    Shape::of(
        b":=",
        r#"(?i)((?:api[_-]?key|access[_-]?key|token|secret(?:[_-]?key)?|password|passwd)\\?["']?[ \t]*[:=][ \t]*\\?["']?)[^\s"'\\,;&}]+"#,
    )
});
static BEARER: LazyLock<Shape> =
    LazyLock::new(|| Shape::of(b" \t", r"(?i)(bearer[ \t]+)[A-Za-z0-9._~+/-]{16,}=*"));
// The private IPv4 ranges, the tailnet range and link-local, and the IPv6
// unique local range. The groups at either end take what would make the
// address part of something longer, see private_address.
static PRIVATE_IPV4: LazyLock<Shape> = LazyLock::new(|| {
    Shape::of(
        b".",
        r"([0-9.])?(?:10\.[0-9]{1,3}|192\.168|172\.(?:1[6-9]|2[0-9]|3[01])|169\.254|100\.(?:6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7]))\.[0-9]{1,3}\.[0-9]{1,3}([0-9])?",
    )
});
static PRIVATE_IPV6: LazyLock<Shape> = LazyLock::new(|| {
    Shape::of(
        b":",
        r"(?i)([0-9a-f:])?f[cd][0-9a-f]{2}(?::[0-9a-f]{0,4}){2,}",
    )
});
static TAILNET_NAME: LazyLock<Shape> = LazyLock::new(|| {
    Shape::of(
        b".",
        r"(?-u:\b)[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.ts\.net(?-u:\b)",
    )
});

/// A private network address: an agent can read the container's hosts file,
/// and a connection error names the address it failed to reach. An address
/// counts only when it does not continue a longer number, so a version such
/// as 1.10.2.3 is left alone: a match that took a neighbour into one of its
/// groups is none.
fn private_address(found: &Captures) -> bool {
    found.iter().skip(1).all(|group| group.is_none())
}

/// The format characters of Unicode (category Cf): invisible, and inside a
/// token they would hide it from the patterns. None is ASCII, as nearly every
/// character of a log is, and each is asked for several times.
pub fn is_format(c: char) -> bool {
    !c.is_ascii() && crate::textcheck::invisible(c)
}

// The text as the mask reads it, and a secret value as the mask holds it.
fn without_format(s: &str) -> String {
    s.chars().filter(|c| !is_format(*c)).collect()
}

pub fn mask(s: &str) -> String {
    mask_with(&ENV_SECRETS.whole, s)
}

/// The part of `said`, in which lines are left out, that ends where `cut` does, the same
/// text with these lines: a line that is left out makes no room for the text behind.
pub fn within(said: &str, cut: &str) -> String {
    let many = cut.matches('\n').count();
    let last = cut.rsplit('\n').next().unwrap_or_default().chars().count();
    let lines = said.split('\n').take(many + 1).enumerate();
    let lines = lines.map(|(n, line)| match line.char_indices().nth(last) {
        Some((at, _)) if n == many => &line[..at],
        _ => line,
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The first `most` characters of [`mask`]. A caller takes the cut from here and does not
/// cut for itself.
pub fn mask_cut(s: &str, most: usize) -> String {
    let written = as_it_stands(&ENV_SECRETS.whole, SUMS.get(), s, false);
    let cut: String = written.chars().take(most).collect();
    within(&mask(s), &cut)
}

/// The lines of a window as [`mask_lines`] gives them, each with whether it was left out for
/// a value with escapes. A caller that joins them joins nothing to such a line: the next one
/// would stand without the name before it that tells its secret.
pub fn mask_lines_to_join(lines: &[String]) -> Vec<(String, bool)> {
    let stands = |line: &str| as_it_stands(&ENV_SECRETS.lines, SUMS.get(), line, true);
    let stands = mask_lines_by(lines, &stands).0.into_iter();
    let masked = mask_lines(lines).0.into_iter().zip(stands);
    let told = masked.map(|(line, stands)| {
        let left_out = line != stands;
        (line, left_out)
    });
    told.collect()
}

/// The last `most` bytes of the lines of a window as [`mask_lines`] gives them, joined by
/// their line ends. The cut falls where it does with no line left out, so such a line
/// makes no room for the text before it.
pub fn mask_tail(lines: &[String], most: usize) -> String {
    let stands = |line: &str| as_it_stands(&ENV_SECRETS.lines, SUMS.get(), line, true);
    tail_of(&mask_lines(lines).0, &mask_lines_by(lines, &stands).0, most)
}

/// [`text`] for a caller that goes by what stands in it: that joins its lines, refuses it
/// or takes a part out of it. Where a line of it would be left out and `goes_by` is true
/// of the text, nothing of it is given: the caller would not see what stood in that line.
pub fn text_whole(s: &str, most: usize, goes_by: &dyn Fn(&str) -> bool) -> String {
    let (masked, to_cut) = text_to_cut(s, most);
    if masked == to_cut || !goes_by(&to_cut) {
        masked
    } else {
        "***".to_string()
    }
}

/// Whether [`text`] leaves out a line of `s`, for a caller that does something of its own
/// with a text that has such a hole.
pub fn leaves_out(s: &str) -> bool {
    let (masked, to_cut) = text_to_cut(s, usize::MAX);
    masked != to_cut
}

/// What `made` gives of a [`text`] masked whole, its first `most` characters, and whether
/// more was there. The cut falls where it does with no line left out.
pub fn text_made(s: &str, most: usize, made: &dyn Fn(&str) -> String) -> (String, bool) {
    let (masked, to_cut) = text_to_cut(s, usize::MAX);
    let to_cut = made(&to_cut);
    match to_cut.char_indices().nth(most) {
        Some((at, _)) => (within(&made(&masked), &to_cut[..at]), true),
        None => (made(&masked), false),
    }
}

fn tail_of(masked: &[String], to_cut: &[String], most: usize) -> String {
    let long = to_cut.iter().map(|line| line.len() + 1).sum::<usize>();
    let mut before = long.saturating_sub(1).saturating_sub(most);
    let mut out = Vec::new();
    for (line, old) in masked.iter().zip(to_cut) {
        if before > old.len() {
            before -= old.len() + 1;
            continue;
        }
        // The line that the cut parts, and those behind it.
        let from = if line == old {
            old.ceil_char_boundary(before)
        } else {
            0
        };
        out.push(&line[from..]);
        before = 0;
    }
    out.join("\n")
}

/// [`mask`] for a caller that joins the lines of what it gives. Where a line would be
/// left out nothing of `s` is given: the next line would stand without the name before it
/// that tells its secret.
pub fn mask_to_join(s: &str) -> String {
    let written = as_it_stands(&ENV_SECRETS.whole, SUMS.get(), s, false);
    let masked = mask(s);
    if masked == written {
        masked
    } else {
        "***".to_string()
    }
}

/// [`mask`] with no line left out for a value with escapes.
#[cfg(test)]
pub(crate) fn mask_between(s: &str) -> String {
    as_it_stands(&ENV_SECRETS.whole, SUMS.get(), s, false)
}

// What mask() answers when the secret values could not be made into a mask:
// the whole text goes, not the text with fewer values hidden.
const UNBUILT: &str = "*** (the mask could not be built)";

fn mask_with(values: &Values, s: &str) -> String {
    mask_by(values, SUMS.get(), s, false)
}

// The mask of one line read from a log: the values of several lines are
// held by their lines too.
fn mask_line(s: &str) -> String {
    mask_by(&ENV_SECRETS.lines, SUMS.get(), s, true)
}

fn mask_by(values: &Values, sums: Option<&sums::Sums>, s: &str, lines: bool) -> String {
    let s = without_format(s);
    let written = written(values, sums, &s, lines);
    without_escaped(values, sums, &s, lines, &written)
}

// What the masks wrote for a text, and the places of the text that they hid, in order
// and apart: two that touch are one, as nothing between them is shown.
struct Written {
    text: String,
    hidden: Vec<std::ops::Range<usize>>,
}

// `written`, what the masks wrote for `s`, without the lines of `s` that hold a value
// with the escapes of a JSON text which is not hidden whole at its place. The last step
// of a door, behind all its masks.
fn without_escaped(
    values: &Values,
    sums: Option<&sums::Sums>,
    s: &str,
    lines: bool,
    written: &Written,
) -> String {
    let upto = (s.len(), &written.hidden[..]);
    let found = escapes::lines(values, sums, s, lines, upto);
    let written = &written.text;
    let as_many = found.is_empty() || escapes::ends(s) == escapes::ends(written);
    escapes::without(&found, as_many, written.clone())
}

// The masks of values, sums, shapes and names in turn, each by what stands in `s`
// character for character.
fn as_it_stands(values: &Values, sums: Option<&sums::Sums>, s: &str, lines: bool) -> String {
    written(values, sums, &without_format(s), lines).text
}

fn written(values: &Values, sums: Option<&sums::Sums>, s: &str, lines: bool) -> Written {
    let Some((out, forms)) = traced(values, sums, s, lines) else {
        return Written::unbuilt();
    };
    Written {
        hidden: in_order(out.places().chain(forms.iter().cloned()).collect()),
        text: out.hiding(s, forms),
    }
}

impl Written {
    // When the values could not be built.
    fn unbuilt() -> Written {
        Written {
            text: UNBUILT.to_string(),
            hidden: Vec::new(),
        }
    }
}

// The text as the passes leave it, and apart from it where the forms of the
// values stand in the text as it came. None when the values could not be built.
fn traced(
    values: &Values,
    sums: Option<&sums::Sums>,
    s: &str,
    lines: bool,
) -> Option<(Trace, Vec<std::ops::Range<usize>>)> {
    // The key block rule first, on the text as it came; the rest on the
    // text between the blocks. Values and sums run on the guarded text,
    // and shapes and names run on each piece between the restored markers,
    // so no pass of one can reach across a marker of the other. The forms of
    // the values are found in the text as it came and hidden beside all that
    // these passes hide, so none of them reads a text a form has changed.
    let mut out = Trace::of("", 0);
    let mut forms = Vec::new();
    let mut piece = |r: std::ops::Range<usize>, out: &mut Trace| -> Option<()> {
        let mut piece = Trace::of(&s[r.clone()], r.start);
        let markers = guard(&mut piece);
        let found = form_spans(values, sums, piece.text(), lines);
        forms.extend(found.iter().map(|r| piece.raw(r)));
        hide_in_turn(values, sums, &mut piece, lines)?;
        restore(&mut piece, &markers);
        out.push(&piece);
        Some(())
    };
    let mut from = 0;
    for (start, keep, end) in key_blocks(s) {
        piece(from..start, &mut out)?;
        out.push(&Trace::of(&s[start..keep], start));
        out.push_cut("***", keep..end, false);
        from = end;
    }
    piece(from..s.len(), &mut out)?;
    Some((shapes_between_markers(&out), forms))
}

// Hides the values as they were given and the sums of them. Both are looked for in the
// text as it came to this pass, and what they find is hidden together, places that overlap
// as one. None when the values could not be built.
fn hide_in_turn(
    values: &Values,
    sums: Option<&sums::Sums>,
    text: &mut Trace,
    lines: bool,
) -> Option<()> {
    let Values::Steps(steps) = values else {
        return None;
    };
    let given = steps.iter().filter(|step| !step.is_form());
    let mut found: Vec<_> = given.flat_map(|step| step.spans(text.text())).collect();
    if let Some(sums) = sums {
        found.extend(in_order(sums.spans(text.text(), lines)));
    }
    text.replace(&stars(text.text(), apart(found)));
    Some(())
}

// The spans in order, those that overlap as one. Two that touch stay two.
fn apart(mut spans: Vec<std::ops::Range<usize>>) -> Vec<std::ops::Range<usize>> {
    spans.sort_by_key(|span| span.start);
    let mut out: Vec<std::ops::Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        match out.last_mut() {
            Some(last) if span.start < last.end => last.end = last.end.max(span.end),
            _ => out.push(span),
        }
    }
    out
}

// The windows of the sums in the order a hide takes them: sorted by start, and
// windows that overlap or touch merged into one window of their union, while
// the next start stands at or before the end of the run open. No window is
// dropped, and nothing of any value whose window was given stands.
fn in_order(mut spans: Vec<std::ops::Range<usize>>) -> Vec<std::ops::Range<usize>> {
    spans.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut union: Vec<std::ops::Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        match union.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => union.push(span),
        }
    }
    union
}

fn shapes(text: &mut Trace) {
    // The shapes of a token are the store's check's own: one list.
    let hidden = crate::secret::hide(text.text());
    if hidden != text.text() {
        let tokens = crate::secret::tokens(text.text().as_bytes());
        let edits: Vec<_> = tokens
            .iter()
            .map(|(_, keep, end)| (*keep..*end, "***"))
            .collect();
        let whole = 0..text.text().len();
        let mut by_token = text.part(whole.clone());
        by_token.replace(&edits);
        if by_token.text() == hidden {
            *text = by_token;
        } else {
            // Not read token by token: the text is what the store's check wrote.
            text.replace(&[(whole, hidden)]);
        }
    }
    hide_behind(text, &URL_PASSWORD, "@");
    hide_behind(text, &SECRET_ASSIGNMENT, "");
    hide_behind(text, &KEYED_SECRET, "");
    hide_behind(text, &BEARER, "");
    for shape in [&PRIVATE_IPV4, &PRIVATE_IPV6] {
        let Some(pattern) = shape.on(text.text()) else {
            continue;
        };
        let found = pattern.captures_iter(text.text()).filter(private_address);
        let edits = found.map(|c| (c.get_match().range(), "[private address]"));
        let edits: Vec<_> = edits.collect();
        text.replace(&edits);
    }
    if let Some(names) = TAILNET_NAME.on(text.text()) {
        hide_names(text, names);
    }
    if let Some(names) = PRIVATE.get().and_then(Option::as_ref) {
        hide_names(text, names);
    }
}

fn hide_names(text: &mut Trace, names: &Regex) {
    let found = names.find_iter(text.text());
    let edits: Vec<_> = found.map(|m| (m.range(), "[private name]")).collect();
    text.replace(&edits);
}

// Each match of `shape` hidden behind its first group, which it starts with,
// up to `end`, which it ends with.
fn hide_behind(text: &mut Trace, shape: &Shape, end: &str) {
    let Some(pattern) = shape.on(text.text()) else {
        return;
    };
    let edits: Vec<_> = pattern
        .captures_iter(text.text())
        .map(|c| {
            (
                c.get(1).expect("the group stands").end()..c.get_match().end() - end.len(),
                "***",
            )
        })
        .collect();
    text.replace(&edits);
}

// The character the mask writes where it holds a key's marker back from the
// passes that hide values: no value, name or sum holds a format character,
// so nothing of theirs matches the gap and no pass crosses a marker.
const MARKER_GAP: char = '\u{2063}';

// The markers the text keeps held back as gaps, and each as it was written.
fn guard(text: &mut Trace) -> Vec<String> {
    let mut edits = Vec::new();
    let mut i = 0;
    let gap = MARKER_GAP.to_string();
    while i < text.text().len() {
        match kept_marker(text.text(), i) {
            Some(end) => {
                edits.push((i..end, &gap));
                i = end;
            }
            None => i += 1,
        }
    }
    let kept = edits
        .iter()
        .map(|(r, _)| text.text()[r.clone()].to_string())
        .collect();
    text.replace(&edits);
    kept
}

// Each gap put back as the marker that was written there. A pass that took a
// gap with it is a pass that touched a marker: no pass of this mask may, so
// such a text is hidden whole, fail closed.
fn restore(text: &mut Trace, markers: &[String]) {
    let gaps = text.text().match_indices(MARKER_GAP);
    let gaps: Vec<_> = gaps.map(|(at, gap)| at..at + gap.len()).collect();
    if gaps.len() != markers.len() {
        debug_assert!(false, "a mask pass took a marker's gap with it");
        text.replace(&[(0..text.text().len(), "***")]);
        return;
    }
    let edits: Vec<_> = gaps
        .into_iter()
        .zip(markers.iter().map(String::as_str))
        .collect();
    text.put_markers(&edits);
}

// The shapes and names of the text, run on each piece between the markers it
// keeps: the markers stand as they are written and no pattern of the
// shapes is given one.
fn shapes_between_markers(text: &Trace) -> Trace {
    let s = text.text();
    let mut out = Trace::of("", 0);
    let piece = |r: std::ops::Range<usize>, out: &mut Trace| {
        let mut piece = text.part(r);
        shapes(&mut piece);
        out.push(&piece);
    };
    let mut from = 0;
    let mut i = 0;
    while i < s.len() {
        match kept_marker(s, i) {
            Some(end) => {
                piece(from..i, &mut out);
                out.push(&text.part(i..end));
                from = end;
                i = end;
            }
            None => i += 1,
        }
    }
    piece(from..s.len(), &mut out);
    out
}

// `s` with each marker it keeps written as one gap, and the markers in the
// order they stood.
fn guard_markers(s: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(s.len());
    let mut kept = Vec::new();
    let mut from = 0;
    let mut i = 0;
    while i < s.len() {
        match kept_marker(s, i) {
            Some(end) => {
                out.push_str(&s[from..i]);
                out.push(MARKER_GAP);
                kept.push(s[i..end].to_string());
                from = end;
                i = end;
            }
            None => i += 1,
        }
    }
    out.push_str(&s[from..]);
    (out, kept)
}

// What hides the stretches of a text, in order and apart: each run of it that
// is no gap becomes `***`, and the gaps where the markers stand stay for the
// text they were held back from.
fn stars(
    s: &str,
    spans: Vec<std::ops::Range<usize>>,
) -> Vec<(std::ops::Range<usize>, &'static str)> {
    let mut out = Vec::with_capacity(spans.len());
    for span in spans {
        let mut from = span.start;
        for (at, gap) in s[span.clone()].match_indices(MARKER_GAP) {
            let at = span.start + at;
            if from < at {
                out.push((from..at, "***"));
            }
            from = at + gap.len();
        }
        if from < span.end {
            out.push((from..span.end, "***"));
        }
    }
    out
}

// The end of a marker the mask keeps as written that starts at `i`: a
// header the mask hid, with its stars, or a footer, as the key block rule
// reads them.
fn kept_marker(s: &str, i: usize) -> Option<usize> {
    let t = &s.as_bytes()[i..];
    let (open, stars) = if t.starts_with(b"-----BEGIN ") {
        ("-----BEGIN ", "-----***")
    } else if t.starts_with(b"-----END ") {
        ("-----END ", "-----")
    } else {
        return None;
    };
    let words = t[open.len()..]
        .iter()
        .take_while(|c| c.is_ascii_uppercase() || **c == b' ')
        .count();
    let end = open.len() + words + stars.len();
    let marker = s.get(i..i + end)?;
    let read = if stars.len() > 5 {
        crate::secret::open_block_label(marker)
    } else {
        crate::secret::line_footer(marker)
    };
    (marker.ends_with(stars) && read.is_some()).then_some(i + end)
}

// The key blocks of crate::secret: those whose kept part, its header alone,
// opens a block.
fn key_blocks(s: &str) -> Vec<(usize, usize, usize)> {
    crate::secret::key_blocks(s.as_bytes())
        .into_iter()
        .filter(|(start, keep, _)| crate::secret::open_block_label(&s[*start..*keep]).is_some())
        .collect()
}

/// The key state of one console file's writer: the type words of every key
/// standing open, in the order they opened, and the raw lines read since the
/// latest header. It is decided on each entry's raw text, before any mask,
/// so a key printed over several entries is known in each of them.
#[derive(Default)]
pub struct KeyState {
    open: Vec<Standing>,
    seen: usize,
}

// A key standing open: its type words, and whether it opened in the entry
// being written.
struct Standing {
    words: String,
    opened_here: bool,
}

// The raw lines after which a standing open block closes, footer or not.
const OPEN_LINES: usize = 2048;

// A key's marker as `markers` reads it, with the bytes that hold it. A
// header's range carries the stars the mask writes after one.
struct MarkerAt {
    range: std::ops::Range<usize>,
    marker: Marker,
}

enum Marker {
    Header { words: String },
    Footer { words: String },
}

// A piece of a line as the writer writes it: bytes hidden with the value
// that holds them, a counting marker, a run the shapes and names answer, a
// run an open key's mask covers.
struct Seg {
    of: std::ops::Range<usize>,
    kind: SegKind,
}

enum SegKind {
    Held,
    Marker(Marker),
    Plain,
    Muted,
}

impl KeyState {
    /// No block open.
    pub fn new() -> Self {
        Self::default()
    }

    /// The state the lines of a written console file leave. Each file line
    /// is read after its console entry prefix, cut by the writer's own copy
    /// of the prefix rule, and then as an entry's raw line is.
    pub fn seeded(written: &str) -> Self {
        let mut state = Self::new();
        for line in written.split('\n') {
            state.step(entry_text(line));
        }
        state
    }

    /// The state moved past one line of a console file or a log. The caller
    /// passes the line's text without its time or console prefix; step reads
    /// it without its format characters and carriage returns, its markers
    /// left to right: a header (also in the mask's written form) opens a key
    /// of its words, a footer at the line's start (after white space or
    /// another footer) closes the last open key of its words, and a key
    /// stays open at most 2048 lines after the latest header. True when a
    /// key stood open at the line's start and one still stands open at its
    /// end.
    pub fn step(&mut self, line: &str) -> bool {
        let was = !self.open.is_empty();
        let text = without_format(line);
        let text = text.replace('\r', "");
        self.step_by(&text, &[]);
        was && !self.open.is_empty()
    }

    /// An entry's text as the console file holds it, the state moved past
    /// its raw lines by the one line-based path: each raw line is stepped
    /// once, and its held bytes and counting markers cut the line into runs
    /// judged by the state at their start. Bytes held by a value or a sum
    /// are written as `***` for each line they cover, the markers they
    /// carry with them. The other forms of a value are `***` beside all this
    /// and move no state. A counting marker is written as it stands, a header
    /// in the mask's written form; text under a key opened in this entry is
    /// `***`, text under a key opened in an earlier one is the shapes and
    /// names, and `***` when the raw line is shaped as a key's body; text
    /// under no key is the shapes and names. A run of `***` lines is one.
    /// When the values could not be built the entry is written as one line
    /// of `***` saying so, its lines stepped first. A file written this way
    /// holds no marker but the counting ones it wrote, so
    /// [`KeyState::seeded`] on it holds open every key this state holds
    /// open, except a key that a header opened inside an entry written as
    /// the one unbuilt line: that header reaches no file. A line that holds a
    /// value with the escapes of a JSON text is left out but for its markers.
    pub fn mask_entry(&mut self, raw: &str) -> String {
        self.mask_entry_by(&ENV_SECRETS.whole, SUMS.get(), raw)
    }

    /// The same for a writer that goes on with the entry: `made` gives what the writer
    /// makes of it, its first lines with something else in them, and [`CLIP_MARK`] behind
    /// where it cut. It is given the entry with no line left out, so its cut falls where it
    /// does without a value with escapes; the lines are left out of what it kept.
    pub fn mask_entry_made(&mut self, raw: &str, made: &dyn Fn(&str) -> String) -> String {
        self.mask_entry_made_by(&ENV_SECRETS.whole, SUMS.get(), raw, made)
    }

    // The writer's path with the values and the sums the caller holds, so a
    // law can inject the same ones the mask holds.
    fn mask_entry_by(&mut self, values: &Values, sums: Option<&sums::Sums>, raw: &str) -> String {
        self.mask_entry_made_by(values, sums, raw, &str::to_string)
    }

    fn mask_entry_made_by(
        &mut self,
        values: &Values,
        sums: Option<&sums::Sums>,
        raw: &str,
        made: &dyn Fn(&str) -> String,
    ) -> String {
        let raw = without_format(raw);
        let written = self.entry_as_it_stands(values, sums, &raw);
        let made = made(&written.text);
        let upto = (raw.len(), &written.hidden[..]);
        let found = escapes::lines(values, sums, &raw, false, upto);
        if found.is_empty() {
            return made;
        }
        let as_many = escapes::ends(&raw) == escapes::ends(&written.text);
        let left = entry_without(&found, as_many, &written.text, &made);
        if as_many {
            return left;
        }
        // It is a line of the file too, which a later seed counts.
        self.step(escapes::LEFT_OUT);
        format!("{}\n{left}", escapes::LEFT_OUT)
    }

    // `raw` has no format character.
    fn entry_as_it_stands(
        &mut self,
        values: &Values,
        sums: Option<&sums::Sums>,
        raw: &str,
    ) -> Written {
        for standing in &mut self.open {
            standing.opened_here = false;
        }
        if matches!(values, Values::Unbuilt) {
            // Fail closed: the state moves past the entry's raw lines, and
            // the entry is written as the unbuilt line.
            for line in raw.split('\n') {
                self.step(line);
            }
            return Written::unbuilt();
        }
        let (spans, forms) = entry_spans(values, sums, raw);
        let hidden = in_order(spans.iter().chain(&forms).cloned().collect());
        let (_, forms) = without_cr(raw, apart(forms));
        let (text, mut spans) = without_cr(raw, spans);
        // The walk carries a cursor over the spans as the lines advance,
        // and the spans live on the line: a span joins the live set when
        // the walk reaches its start and leaves it once the lines have
        // passed its end, so an entry is written in its length even under
        // a held value that covers many lines.
        spans.sort_by_key(|a| a.start);
        let mut out: Vec<String> = Vec::new();
        let mut start = 0;
        let mut si = 0;
        let mut live: Vec<std::ops::Range<usize>> = Vec::new();
        // The forms are in order and apart, so a cursor alone follows them.
        let mut fi = 0;
        for line in text.split('\n') {
            let end = start + line.len();
            while spans.get(si).is_some_and(|s| s.start < end) {
                live.push(spans[si].clone());
                si += 1;
            }
            live.retain(|s| s.end > start);
            let mut held: Vec<std::ops::Range<usize>> = Vec::new();
            for s in &live {
                let a = s.start.max(start);
                let b = s.end.min(end);
                if b > a {
                    held.push(a - start..b - start);
                }
            }
            let (segs, muted) = self.step_by(line, &held);
            while forms.get(fi).is_some_and(|f| f.end <= start) {
                fi += 1;
            }
            let on_line = forms[fi..].iter().take_while(|f| f.start < end);
            let on_line = on_line.map(|f| f.start.max(start) - start..f.end.min(end) - start);
            let written = write_line(line, &segs, on_line.collect());
            if !(written == "***" && muted && out.last().is_some_and(|l| l == "***")) {
                out.push(written);
            }
            start = end + 1;
        }
        Written {
            text: out.join("\n"),
            hidden,
        }
    }

    // The line read by the one path: its markers judged against the held
    // spans, the state moved past them, and the line cut into the runs the
    // writer writes. The second answer says whether a key's mask covered
    // the line, which is what lets a run of `***` lines be one.
    fn step_by(&mut self, line: &str, held: &[std::ops::Range<usize>]) -> (Vec<Seg>, bool) {
        let was = !self.open.is_empty();
        if was {
            self.seen += 1;
            if self.seen >= OPEN_LINES {
                self.open.clear();
            }
        }
        let marks = markers(line);
        let wholly = |m: &MarkerAt| {
            held.iter()
                .any(|h| h.start <= m.range.start && m.range.end <= h.end)
        };
        // A marker wholly inside one held value is hidden with it and never
        // counts. A footer counts only at its line's own start: white space
        // and a footer already counted stand before it.
        let mut counting: Vec<bool> = Vec::with_capacity(marks.len());
        let mut prefix_end = 0;
        for m in &marks {
            let counts = !wholly(m)
                && match &m.marker {
                    Marker::Header { .. } => true,
                    Marker::Footer { .. } => {
                        let from = prefix_end.min(m.range.start);
                        line[from..m.range.start].chars().all(char::is_whitespace)
                    }
                };
            if counts && matches!(m.marker, Marker::Footer { .. }) {
                prefix_end = m.range.end;
            }
            counting.push(counts);
        }
        let stray = marks
            .iter()
            .zip(&counting)
            .any(|(m, c)| !c && !wholly(m) && matches!(m.marker, Marker::Footer { .. }));
        let shaped = key_shaped(line);
        // The held bytes, overlapped ones clipped, then cut back at every
        // counting marker: the marker stands as written and the value's
        // rest is `***`.
        let mut clipped: Vec<std::ops::Range<usize>> = Vec::new();
        {
            let mut sorted: Vec<std::ops::Range<usize>> = held.to_vec();
            sorted.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
            let mut kept = 0;
            for h in sorted {
                let a = h.start.max(kept);
                if h.end > a {
                    clipped.push(a..h.end);
                    kept = h.end;
                }
            }
            let cut: Vec<std::ops::Range<usize>> = marks
                .iter()
                .zip(&counting)
                .filter(|(_, c)| **c)
                .map(|(m, _)| m.range.clone())
                .collect();
            let mut pieces: Vec<std::ops::Range<usize>> = Vec::new();
            for h in clipped {
                let mut from = h.start;
                for c in &cut {
                    if c.end <= from || c.start >= h.end {
                        continue;
                    }
                    if c.start > from {
                        pieces.push(from..c.start);
                    }
                    from = from.max(c.end);
                }
                if h.end > from {
                    pieces.push(from..h.end);
                }
            }
            clipped = pieces;
        }
        let mut segs: Vec<Seg> = Vec::new();
        let mut pos = 0;
        let mut ci = 0;
        let mut hi = 0;
        loop {
            // A marker that does not count cuts no run: the walk skips it,
            // its bytes standing in the run beside it, and reads every
            // later marker of the line as it reads any other.
            while counting.get(ci).is_some_and(|c| !*c) {
                ci += 1;
            }
            let mc = marks.get(ci).map(|m| m.range.start);
            let hc = clipped.get(hi).map(|h| h.start);
            let next = match (mc, hc) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => break,
            };
            push_run(&mut segs, &self.open, pos, next, shaped, stray);
            if Some(next) == mc {
                let marker = match &marks[ci].marker {
                    Marker::Header { words } => {
                        self.open.push(Standing {
                            words: words.clone(),
                            opened_here: true,
                        });
                        self.seen = 0;
                        Marker::Header {
                            words: words.clone(),
                        }
                    }
                    Marker::Footer { words } => {
                        if let Some(at) = self.open.iter().rposition(|s| &s.words == words) {
                            self.open.remove(at);
                        }
                        Marker::Footer {
                            words: words.clone(),
                        }
                    }
                };
                segs.push(Seg {
                    of: marks[ci].range.start.max(pos)..marks[ci].range.end.max(pos),
                    kind: SegKind::Marker(marker),
                });
                pos = marks[ci].range.end.max(pos);
                ci += 1;
            } else {
                let h = &clipped[hi];
                if h.end > pos {
                    segs.push(Seg {
                        of: h.start.max(pos)..h.end,
                        kind: SegKind::Held,
                    });
                    pos = h.end;
                }
                hi += 1;
            }
        }
        push_run(&mut segs, &self.open, pos, line.len(), shaped, stray);
        let muted = was || segs.iter().any(|s| matches!(s.kind, SegKind::Muted));
        (segs, muted)
    }
}

// The run of a line's text between two of its pieces, judged by the keys
// standing: `***` under a key opened in this entry, or under an older key
// when the raw line is shaped as a key's body or holds a footer that does
// not count; the shapes and names elsewhere.
fn push_run(
    segs: &mut Vec<Seg>,
    open: &[Standing],
    from: usize,
    to: usize,
    shaped: bool,
    stray: bool,
) {
    if to <= from {
        return;
    }
    let fresh = open.iter().any(|s| s.opened_here);
    let covered = !open.is_empty() && (shaped || stray);
    segs.push(Seg {
        of: from..to,
        kind: if fresh || covered {
            SegKind::Muted
        } else {
            SegKind::Plain
        },
    });
}

// The line as the writer writes it: held bytes and a covered run become
// `***`, a counting marker stands as written with a header in the mask's
// written form, and a run the shapes answer. Between two covered runs stands a
// marker or held bytes. What `forms` hides of the line is hidden beside all that.
fn write_line(line: &str, segs: &[Seg], forms: Vec<std::ops::Range<usize>>) -> String {
    let mut out = Trace::of("", 0);
    for seg in segs {
        match &seg.kind {
            SegKind::Held | SegKind::Muted => out.push_cut("***", seg.of.clone(), false),
            SegKind::Marker(marker) => {
                let marker = match marker {
                    Marker::Header { words } => format!("-----BEGIN {words}-----***"),
                    Marker::Footer { words } => format!("-----END {words}-----"),
                };
                out.push_cut(&marker, seg.of.clone(), true);
            }
            SegKind::Plain => {
                let mut run = Trace::of(&line[seg.of.clone()], seg.of.start);
                shapes(&mut run);
                out.push(&run);
            }
        }
    }
    out.hiding(line, forms)
}

// The marker's scanner: every byte tried, as crate::secret's token scan
// tries them, so a footer and a header joined to its tail dashes (five
// shared) are read as both. A header carries the stars the mask writes
// after it. crate::secret's own label rules read the marker's text.
fn markers(line: &str) -> Vec<MarkerAt> {
    let mut out = Vec::new();
    let b = line.as_bytes();
    for i in 0..b.len() {
        let (open, footer) = if b[i..].starts_with(b"-----BEGIN ") {
            ("-----BEGIN ", false)
        } else if b[i..].starts_with(b"-----END ") {
            ("-----END ", true)
        } else {
            continue;
        };
        let at = i + open.len();
        let words_end = at
            + b[at..]
                .iter()
                .take_while(|c| c.is_ascii_uppercase() || **c == b' ')
                .count();
        if words_end == at || !b[words_end..].starts_with(b"-----") {
            continue;
        }
        let end = words_end + 5;
        let text = &line[i..end];
        let marker = if footer {
            crate::secret::line_footer(text).map(|words| Marker::Footer { words })
        } else {
            crate::secret::open_block_label(text).map(|words| Marker::Header { words })
        };
        let Some(marker) = marker else {
            continue;
        };
        let end = if footer {
            end
        } else {
            end + b[end..].iter().take_while(|c| **c == b'*').count()
        };
        out.push(MarkerAt {
            range: i..end,
            marker,
        });
    }
    out
}

// The bytes of the entry the values and the sums hold as they were given, and
// apart from them those of the forms: all are read on the text with its kept
// markers held back as gaps, the text the mask hides them on, and the windows
// are read back into the raw text. A text value is met with its own carriage
// returns and free of them, and its span then covers the returns between its
// lines, so the value stays one span and its markers count for nothing.
fn entry_spans(
    values: &Values,
    sums: Option<&sums::Sums>,
    raw: &str,
) -> (Vec<std::ops::Range<usize>>, Vec<std::ops::Range<usize>>) {
    let mut shifts: Vec<(usize, usize)> = Vec::new();
    let guarded = guarded(raw, &mut shifts);
    let mut spans = Vec::new();
    if let Values::Steps(steps) = values {
        let given = || steps.iter().filter(|step| !step.is_form());
        spans.extend(given().flat_map(|step| step.spans(&guarded)));
        if guarded.contains('\r') {
            let (free, returns) = plain_ends(&guarded, false);
            let found = given().flat_map(|step| match step {
                Step::Text(v) if v.contains('\r') => Step::Text(v.replace('\r', "")).spans(&free),
                step => step.spans(&free),
            });
            spans.extend(found.map(|r| returns.window(&r)));
        }
    }
    if let Some(sums) = sums {
        spans.extend(sums.spans(&guarded, false));
    }
    let in_raw = |spans: Vec<std::ops::Range<usize>>| {
        let spans = spans.into_iter().map(|r| map_guarded(r, &shifts));
        spans.filter(|r| r.end > r.start).collect()
    };
    let forms = form_spans(values, sums, &guarded, false);
    (in_raw(spans), in_raw(forms))
}

// The windows of the forms of the values in a text whose markers are gaps, and
// what is met of values and sums where the text is read with other line ends:
// without its returns, and with each of its line ends, a return alone among
// them, as a plain break. A value of several lines has a form with plain
// breaks, so it is met whatever line ends it was given with and the text
// shows. These windows are found apart from those of the values as they were
// given: they are hidden beside them, and none takes the place of another.
fn form_spans(
    values: &Values,
    sums: Option<&sums::Sums>,
    guarded: &str,
    lines: bool,
) -> Vec<std::ops::Range<usize>> {
    #[cfg(test)]
    if line_end_tests::WITHOUT_FORMS.with(std::cell::Cell::get) {
        return Vec::new();
    }
    let Values::Steps(steps) = values else {
        return Vec::new();
    };
    let forms = steps.iter().filter(|step| step.is_form());
    let mut spans: Vec<_> = forms.flat_map(|step| step.spans(guarded)).collect();
    if let Some(sums) = sums {
        spans.extend(sums.form_spans(guarded));
    }
    let mut read = |breaks: bool| {
        let (text, returns) = plain_ends(guarded, breaks);
        let mut found: Vec<_> = steps.iter().flat_map(|step| step.spans(&text)).collect();
        if let Some(sums) = sums {
            found.extend(sums.spans(&text, lines));
            found.extend(sums.form_spans(&text));
        }
        spans.extend(found.iter().map(|r| returns.window(r)));
    };
    if guarded.contains('\r') {
        read(false);
    }
    if lone_return(guarded) {
        read(true);
    }
    spans
}

// Whether a return stands in the text that no line break follows.
fn lone_return(s: &str) -> bool {
    let b = s.as_bytes();
    s.match_indices('\r')
        .any(|(at, _)| b.get(at + 1) != Some(&b'\n'))
}

// The text with each marker it keeps written as one gap, recording after
// each gap its offset in the guarded text and the bytes the markers have
// added to the raw text before it.
fn guarded(s: &str, shifts: &mut Vec<(usize, usize)>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut from = 0;
    let mut i = 0;
    let mut extra = 0;
    while i < s.len() {
        match kept_marker(s, i) {
            Some(end) => {
                out.push_str(&s[from..i]);
                let g = out.len();
                out.push(MARKER_GAP);
                extra += end - i - MARKER_GAP.len_utf8();
                shifts.push((g, extra));
                from = end;
                i = end;
            }
            None => i += 1,
        }
    }
    out.push_str(&s[from..]);
    out
}

// The bytes of the raw text a window of the guarded text stood on.
fn map_guarded(r: std::ops::Range<usize>, shifts: &[(usize, usize)]) -> std::ops::Range<usize> {
    let shift_at = |p: usize| match shifts.partition_point(|(g, _)| *g < p) {
        0 => 0,
        n => shifts[n - 1].1,
    };
    r.start + shift_at(r.start)..r.end + shift_at(r.end)
}

// The text with every carriage return removed, each span's byte range read
// through the removal: a range shrinks by the carriage returns inside it
// and moves left by the ones before it.
fn without_cr(
    text: &str,
    spans: Vec<std::ops::Range<usize>>,
) -> (String, Vec<std::ops::Range<usize>>) {
    if !text.contains('\r') {
        return (text.to_string(), spans);
    }
    let crs: Vec<usize> = text
        .bytes()
        .enumerate()
        .filter(|(_, b)| *b == b'\r')
        .map(|(i, _)| i)
        .collect();
    let before = |p: usize| crs.partition_point(|c| *c < p);
    let out: String = text.chars().filter(|c| *c != '\r').collect();
    let spans = spans
        .into_iter()
        .map(|r| (r.start - before(r.start))..(r.end - before(r.end)))
        .filter(|r| r.end > r.start)
        .collect();
    (out, spans)
}

// The console entry's line as its speaker wrote it, its time and speaker
// taken off: a plain copy of the prefix rule of crate::secret, built on its
// public columns, so the seed can read a written file without the core
// handing the rule out. A law pins it against key_body_line, so the two
// copies cannot drift.
fn entry_text(s: &str) -> &str {
    let b = s.as_bytes();
    let time = b.len() >= 9
        && b[..2].iter().all(u8::is_ascii_digit)
        && b[2] == b':'
        && b[3..5].iter().all(u8::is_ascii_digit)
        && b[5] == b':'
        && b[6..8].iter().all(u8::is_ascii_digit)
        && b[8] == b' ';
    if !time {
        return s;
    }
    if b.get(crate::secret::ENTRY_PREFIX_COLUMNS - 1) == Some(&b' ') {
        return &s[crate::secret::ENTRY_PREFIX_COLUMNS..];
    }
    let after_speaker = b[9..]
        .iter()
        .position(|c| *c == b' ')
        .map_or(b.len(), |p| 9 + p);
    let text = b[after_speaker..]
        .iter()
        .position(|c| *c != b' ')
        .map_or(b.len(), |p| after_speaker + p);
    if text >= crate::secret::ENTRY_PREFIX_COLUMNS {
        &s[text..]
    } else {
        s
    }
}

// A raw line shaped as a key's body line: a run of sixteen or more of the
// base64 alphabet, or a last run of it with no letter before it.
fn key_shaped(line: &str) -> bool {
    let b = line.trim().as_bytes();
    let last = b.iter().rev().take_while(|c| base64(**c)).count();
    b.split(|c| !base64(*c)).any(|run| run.len() >= 16)
        || last > 0 && !b[..b.len() - last].iter().any(u8::is_ascii_alphabetic)
}

/// The lines of a window masked as one whole: what the single-string rule of
/// [`crate::secret`] does when a key is one string, a tail reader needs when
/// it keeps lines. A header whose footer is not on its line opens a block:
/// the line keeps its header, and the lines through the footer's line answer
/// `***`. A footer met with no open block mutes from the segment's start, the
/// window's first line or just after the last closed block, through itself:
/// the window can start inside a key, and its body lines have no shape of
/// their own to be caught by. A leading run of the key's body lines at the
/// window's start mutes the same way before any marker, and a plain line
/// ends the run; leading blanks, trailing blanks and the console line's
/// time-and-speaker prefix do not hide a body line. A line that holds a
/// mark the writing mask left in place of what it hid is part of the run
/// too: the file holds the writing mask's output, and the line is judged by
/// its mark, not by what the mark left of it. A footer met in the run does
/// not end it. A line whose stars follow a key's body line mutes with the
/// run of the key's lines before it, wherever it stands in the window.
/// A header the write-time mask hid behind stars opens a block when the
/// stars end the line: the mask saw only its entry, and the key may go on
/// in a later one; stars with text after them are a key the rule closed
/// within its entry, and open nothing. A footer sharing its line with a new
/// header closes the block and opens the new one. A footer of another type
/// than the open header's does not close it: the block, that footer and
/// what follows mute on, as the whole-string rule hides them too. #4056.
/// A block the window never ends mutes to the window's end. The state is
/// the open block's type words and a start index, so the buffer is the
/// caller's window, which both tail readers bound. #4019.
///
/// The second value is that state at the window's end, for a reader that
/// stopped short of it: `Some(i)` says the window ends inside a run of
/// blank and body lines that no footer has met, or inside a block from
/// where it opened; `None` says every run closed before the end. A reader
/// that can read on reads on and asks again. A reader that cannot, as a
/// search at its byte cap cannot, mutes from there and answers the rest as
/// it always did: a run a plain line closed is closed at the cap too, and
/// a plain log keeps its answers. #4093.
pub fn mask_lines(lines: &[String]) -> (Vec<String>, Option<usize>) {
    mask_lines_by(lines, &mask_line)
}

fn mask_lines_by(lines: &[String], mask: &dyn Fn(&str) -> String) -> (Vec<String>, Option<usize>) {
    // Read as the mask reads a text: a format character inside a marker
    // does not hide it from the rule.
    let lines: Vec<String> = lines.iter().map(|l| without_format(l)).collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut open_label: Option<String> = None;
    let mut seg_start = 0;
    let mut open_from = 0;
    let mut leading = true;
    for (i, line) in lines.iter().enumerate() {
        if let Some(label) = &open_label {
            out.push("***".to_string());
            if crate::secret::line_footer(line).is_some_and(|foot| foot == *label) {
                // A new header on the closing line opens the next block.
                open_label = crate::secret::open_block_label(line);
                if open_label.is_some() {
                    open_from = i + 1;
                } else {
                    seg_start = i + 1;
                }
            }
        } else if crate::secret::block_end(line) {
            for muted in &mut out[seg_start..] {
                *muted = "***".to_string();
            }
            out.push("***".to_string());
            open_label = crate::secret::open_block_label(line);
            if open_label.is_some() {
                open_from = i + 1;
            } else {
                seg_start = i + 1;
            }
        } else if let Some(label) = crate::secret::open_block_label(line) {
            open_label = Some(label);
            open_from = i + 1;
            leading = false;
            out.push(mask(line));
        } else if leading && run_line(&lines, i) {
            // The window starts inside a key: its body lines, the lines the
            // writing mask marked and blank lines mute until a plain line or
            // a marker ends the run.
            out.push(if blank(line) {
                line.clone()
            } else {
                "***".to_string()
            });
        } else if cut_body(&lines, i) {
            // Stars after a key's body: the line mutes with the run of the
            // key's lines before it.
            let mut from = out.len();
            while from > seg_start && run_line(&lines, from - 1) {
                from -= 1;
            }
            for muted in &mut out[from..] {
                *muted = "***".to_string();
            }
            out.push("***".to_string());
            leading = false;
        } else {
            leading = false;
            out.push(mask(line));
        }
    }
    // The tail probe. An open block is open from where it opened. A run of
    // blank and body lines that reaches the window's end could still be a
    // key: that is the one reading on asks about, and the one a reader at
    // its cap mutes. A run a plain line closed is closed, and a plain line
    // at the window's end reads as the plain log it is. A run that ends in
    // a body line reaches back over the lines the writing mask marked.
    let tail = if open_label.is_some() {
        Some(open_from)
    } else if lines
        .last()
        .is_some_and(|l| blank(l) || body_line(&lines, lines.len() - 1))
    {
        let mut start = lines.len() - 1;
        while start > seg_start && run_line(&lines, start - 1) {
            start -= 1;
        }
        Some(start)
    } else {
        None
    };
    for i in lines_of_values(&ENV_SECRETS.whole, SUMS.get(), &lines) {
        out[i] = "***".to_string();
    }
    (out, tail)
}

// The lines of a window on which a value that has a line end stands, its first and its last
// among them. Such a value is looked for by the text of all its lines, as they stand one
// behind the other in the window.
fn lines_of_values(
    values: &Values,
    sums: Option<&sums::Sums>,
    lines: &[String],
) -> std::collections::BTreeSet<usize> {
    let text = lines.join("\n");
    let mut spans = form_spans(values, sums, &text, false);
    if let Values::Steps(steps) = values {
        let given = steps.iter().filter(|step| !step.is_form());
        spans.extend(given.flat_map(|step| step.spans(&text)));
    }
    spans.extend(sums.iter().flat_map(|sums| sums.spans(&text, false)));
    spans.retain(|span| text[span.clone()].contains('\n'));
    if spans.is_empty() {
        return Default::default();
    }
    // By the lengths of the lines: one that was given with a line end in it is one line.
    let next = |at: &mut usize, line: &String| Some(std::mem::replace(at, *at + line.len() + 1));
    let starts: Vec<usize> = lines.iter().scan(0, next).collect();
    let line_at = |at: usize| starts.partition_point(|start| *start <= at) - 1;
    let touched = spans.iter().map(|r| line_at(r.start)..=line_at(r.end - 1));
    touched.flatten().collect()
}

// A blank line: nothing but white space, the CR of a CRLF file included.
fn blank(line: &str) -> bool {
    line.trim_end().is_empty()
}

// A line of a run at a window's start or end: blank, a key's body line, a
// line the writer marked, or the line a clip mark follows, which the clip
// may have cut.
fn run_line(lines: &[String], i: usize) -> bool {
    let line = &lines[i];
    blank(line)
        || body_line(lines, i)
        || written_mark(line)
        || lines
            .get(i + 1)
            .is_some_and(|next| next.trim() == CLIP_MARK)
}

// A line whose stars follow a run of base64 as long as a key's body line,
// or follow a body line on the line before.
fn cut_body(lines: &[String], i: usize) -> bool {
    let line = &lines[i];
    line.contains("***")
        && (body_before_stars(line) || line.contains(KEY_END) || i > 0 && body_line(lines, i - 1))
}

fn body_before_stars(line: &str) -> bool {
    let Some(at) = line.find("***") else {
        return false;
    };
    let run = line[..at].bytes().rev().take_while(|&c| base64(c)).count();
    crate::secret::key_body_line(&line[at - run..at], false)
}

// What the writer leaves of a line that is left out and that a reader would take for the
// end of a key: by it the reader mutes the lines before. No two secrets that stand side by
// side are masked to this.
const KEY_END: &str = "*** (the end of a key) ***";

// `made`, the first lines of the entry `written`, without the lines `found`, or without
// all where the entry has not as many lines as the text it was written of. It has as many
// lines as before, and each tells the reader of the file what the line there told it of a
// key: its markers, and that a key ends there.
fn entry_without(
    found: &[std::ops::Range<usize>],
    as_many: bool,
    written: &str,
    made: &str,
) -> String {
    let (made, clip) = match made.strip_suffix(CLIP_MARK) {
        Some(kept) if kept.ends_with('\n') => (&kept[..kept.len() - 1], true),
        _ => (made, false),
    };
    let old: Vec<String> = written.split('\n').map(String::from).collect();
    let is_out = |n: usize| {
        let next = found.get(found.partition_point(|lines| lines.end <= n));
        !as_many || next.is_some_and(|lines| lines.start <= n)
    };
    let mut new: Vec<String> = Vec::with_capacity(old.len());
    for ((n, made), line) in made.split('\n').enumerate().zip(&old) {
        new.push(match is_out(n) {
            true => escapes::stars(line),
            false => made.to_string(),
        });
        if crate::secret::block_end(line) && !crate::secret::block_end(&new[n]) {
            // What is left of a footer behind stars.
            let from = line.rfind("***").unwrap_or(line.len());
            new[n] = line[from..].to_string();
        } else if cut_body(&old, n) && !cut_body(&new, n) {
            let markers = Some(escapes::stars(line)).filter(|line| !markers(line).is_empty());
            new[n] = KEY_END.to_string() + &markers.unwrap_or_default();
        }
    }
    if clip {
        new.push(CLIP_MARK.to_string());
    }
    new.join("\n")
}

// A key's body line, the line before it read too.
fn body_line(lines: &[String], i: usize) -> bool {
    let after_body = i > 0 && crate::secret::key_body_line(&lines[i - 1], false);
    crate::secret::key_body_line(&lines[i], after_body)
}

fn base64(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=')
}

// The texts the mask writes in place of what it hides.
const FORMS: [&str; 3] = ["***", "[private name]", "[private address]"];

// The line the console writes where it cut an entry's text.
const CLIP_MARK: &str = "[...]";

// Whether the writer left one of its marks on the line: a text the mask
// writes, the clip's mark, a run of stars the clip cut short at the line's
// end, or what a later pass left of a text the mask wrote. A line with a
// key's header in it is a block the rule closed, judged by its header.
fn written_mark(line: &str) -> bool {
    !line.contains("-----BEGIN ")
        && (FORMS.iter().any(|form| line.contains(form))
            || line.trim() == CLIP_MARK
            || line.trim_end().ends_with('*')
            || mark_left(line))
}

// What a pass or the clip can leave of a text the mask wrote: one or two
// stars beside a base64 character, or a bracket without its pair that ends
// a cut piece of a bracketed text.
fn mark_left(line: &str) -> bool {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let run = b[i..].iter().take_while(|&&c| c == b'*').count();
        if (1..3).contains(&run)
            && ((i > 0 && base64(b[i - 1])) || b.get(i + run).is_some_and(|&c| base64(c)))
        {
            return true;
        }
        i += run.max(1);
    }
    let pieces = |form: &str| {
        let inner = &form.as_bytes()[1..form.len() - 1];
        (0..b.len()).any(|i| match b[i] {
            b'[' if !b[i..].contains(&b']') => {
                let kept = b[i + 1..]
                    .iter()
                    .zip(inner)
                    .take_while(|(c, f)| c == f)
                    .count();
                (1..inner.len()).contains(&kept)
            }
            b']' if !b[..i].contains(&b'[') => {
                let kept = b[..i]
                    .iter()
                    .rev()
                    .zip(inner.iter().rev())
                    .take_while(|(c, f)| c == f)
                    .count();
                (1..inner.len()).contains(&kept)
            }
            _ => false,
        })
    };
    FORMS
        .iter()
        .filter(|form| form.starts_with('['))
        .any(|form| pieces(form))
}

// The literal values the mask hides: the values this program was started with
// whose names say they are secret, and the provider keys the host's models.json
// holds as literals. Each is hidden as literal text wherever it appears,
// whatever surrounds it, so a value printed without its name is hidden too. A
// literal key is in no setting, so it is read from the file, once for the run.
// Nothing here may panic: a LazyLock that panicked is poisoned, and every
// later mask() call in the process would panic with it. The read of the file
// and the parse of the text cannot panic: a failure adds nothing. Nor can the
// build of the patterns: a build that fails leaves the mask unbuilt, and
// mask() then hides the whole text, see secret_values. The environment is
// read with vars_os, so no variable's bytes panic it: see secret_env_vars.
static ENV_SECRETS: LazyLock<Masks> = LazyLock::new(|| {
    let host = host_secrets();
    secret_masks(given_vars(&host), &host.values)
});

// The secrets of the host's files: the settings among them whose names say
// they are secret, and the values that stand without a name.
#[derive(Default)]
struct HostSecrets {
    named: Vec<(String, String)>,
    values: Vec<String>,
    // How many secrets of the files of lines are not among them.
    left_out: usize,
}

// Read once for the run: models.json where Pi reads it, and the files of the
// factory's own folder. Nothing here may panic: it runs inside the LazyLock
// above.
fn host_secrets() -> HostSecrets {
    let mut host = home().map(|h| kept_secrets(&h)).unwrap_or_default();
    host.values.extend(model_values());
    if host.left_out > 0 && LEFT_OUT_SAID.set(()).is_ok() {
        // Not eprintln, which panics on a standard error that is closed.
        let _ = writeln!(std::io::stderr(), "{}", left_out_words(host.left_out));
    }
    host
}

// Said once by a program, whoever asks first.
static LEFT_OUT_SAID: OnceLock<()> = OnceLock::new();

// How many, never which.
fn left_out_words(many: usize) -> String {
    format!(
        "tehas: the mask of the logs leaves out {many} secrets of the files in ~/.config/tehas: it holds the {MOST_KEPT} longest, each of {LONGEST_KEPT} bytes at most"
    )
}

// The variables of the process and the settings of the host's files, as one
// list to the rule that keeps the secret ones.
fn given_vars(host: &HostSecrets) -> impl Iterator<Item = (String, String)> + '_ {
    secret_env_vars()
        .into_iter()
        .chain(host.named.iter().cloned())
}

// The most values the files of lines add, each word of a list and each line
// of a value of several lines one: a program given more sums than
// sums::MOST_SUMS does not start, and no file may bring that about.
const MOST_KEPT: usize = 64;

// The longest value of a file, in bytes: a token is some hundred.
const LONGEST_KEPT: usize = 8 * 1024;

// The secrets of the files under a home that crate::kept names. A file of a
// key block adds none: the key block rule knows it by its shape. Where the
// files of lines hold more than fit, the longest are taken: those are the
// tokens, and the short ones the words a person chose.
fn kept_secrets(home: &Path) -> HostSecrets {
    let mut host = HostSecrets::default();
    let mut found: Vec<(String, String)> = Vec::new();
    for file in kept::FILES {
        let text = || read_text(&file.of_home(home)).unwrap_or_default();
        match file.holds() {
            Holds::Value => host.values.extend(literal(&text())),
            Holds::Models => host.values.extend(model_key_values(&text())),
            Holds::Lines => {
                for (name, value) in crate::env_file::assigned(&text()) {
                    if !secret_name(&name) {
                        continue;
                    }
                    if is_list(&name) {
                        let words = value.split_whitespace();
                        found.extend(words.map(|word| (name.clone(), word.to_string())));
                    } else {
                        found.push((name, value));
                    }
                }
            }
            Holds::Block | Holds::Nothing(_) => {}
        }
    }
    // One the mask would not hide anyway takes no place and is no loss here.
    found.retain(|(_, value)| !stands_bare(value));
    found.sort_by(|a, b| {
        Reverse(a.1.len())
            .cmp(&Reverse(b.1.len()))
            .then(a.1.cmp(&b.1))
    });
    found.dedup_by(|a, b| a.1 == b.1);
    let mut left = MOST_KEPT;
    for (name, value) in found {
        let places = value.lines().count();
        if value.len() > LONGEST_KEPT || places > left {
            host.left_out += 1;
            continue;
        }
        left -= places;
        host.named.push((name, value));
    }
    let escaped: Vec<String> = host
        .values
        .iter()
        .chain(host.named.iter().map(|(_, value)| value))
        .filter(|value| !stands_bare(value))
        .filter_map(|value| json_escaped(value))
        .collect();
    host.values.extend(escaped);
    host
}

// A value as it stands inside a JSON string, when that is not the value
// itself: a quote, a backslash, a tab or a line end is written with a
// backslash. The log of an agent's session is JSON.
fn json_escaped(value: &str) -> Option<String> {
    let value = without_format(value);
    let value = value.trim();
    let string = serde_json::to_string(value).ok()?;
    let inner = string.strip_prefix('"')?.strip_suffix('"')?;
    (inner != value).then(|| inner.to_string())
}

// A setting whose value is a list of secrets, split at white space.
fn is_list(name: &str) -> bool {
    name.to_ascii_uppercase().ends_with("KEYS")
}

/// Whether the mask leaves `value` as it stands wherever a log prints it
/// bare: it is shorter than the shortest value the mask hides, or a piece of
/// what every key holds. For a command that takes a secret, to say so.
pub fn stands_bare(value: &str) -> bool {
    kept(vec![without_format(value)]).is_empty()
}

// The secret-named variables of the process's environment, as text: the
// pairs secret_list keeps. Read with vars_os, where vars() would panic on
// any bytes that are no text. The name is asked in its lossy form, so a
// secret-named variable is kept whatever the bytes of its name: the words
// that make a name secret stand in the lossy text too, and a name that
// holds none of them keeps nothing. A value that is no text under a
// secret name is kept in its lossy form, the form any print of it would
// show, so the mask hides what a print of the secret would leak.
fn secret_env_vars() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.to_string_lossy().into_owned();
            if !secret_name(&name) {
                return None;
            }
            Some((name, value.to_string_lossy().into_owned()))
        })
        .collect()
}

// The name of the host's file under a home, as models::host_path writes it:
// .pi/agent/models.json. The mask keeps that one name, as the loader does.
fn models_of_home(home: &Path) -> PathBuf {
    home.join(".pi/agent/models.json")
}

// The home of a process that has one, read the way the dispatcher's reader of
// the same file reads it: a HOME that is not text names no file. An empty HOME
// is no file either: it would make the path relative to the working directory,
// which is not the host's.
fn home() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

// A host's file is a few KiB of providers, models and compat blocks; over the
// bound it is refused as any host read of it is.
const MODELS_BYTES: u64 = crate::file::READ_BOUND;

// Once per run, with the mask: a missing, unreadable, oversized or linked file
// holds nothing, and that is no error.
fn read_models_of_home(home: &Path) -> Option<String> {
    read_text(&models_of_home(home))
}

fn read_text(file: &Path) -> Option<String> {
    let (bytes, _) = read_regular(file, MODELS_BYTES).ok()?;
    String::from_utf8(bytes).ok()
}

/// The files that the mask takes secrets from and that are there and cannot be
/// read, by the rule the mask reads them by. It passes over such a file without
/// a word, so a server that shows logs to others asks here before it starts.
/// With no home to look in it names the first of them, as none can be read.
pub fn unreadable_sources() -> Vec<PathBuf> {
    match home() {
        Some(home) => unreadable_of(&home),
        None => vec![models_of_home(Path::new("~"))],
    }
}

fn unreadable_of(home: &Path) -> Vec<PathBuf> {
    let kept = kept::FILES.map(|file| (file.of_home(home), file.holds()));
    let models = (models_of_home(home), Holds::Models);
    kept.into_iter()
        .chain([models])
        .filter(|(file, holds)| match (holds, read_text(file)) {
            (Holds::Block | Holds::Nothing(_), _) => false,
            // As `model_key_values` reads it, which other readers of JSON are
            // laxer than.
            (Holds::Models, Some(text)) => {
                serde_json::from_str::<serde_json::Value>(&text).is_err()
            }
            (Holds::Value | Holds::Lines, Some(_)) => false,
            (_, None) => !is_missing(file),
        })
        .map(|(file, _)| file)
        .collect()
}

/// The files that the words of a server's mask come from, there or not: the
/// secret values and the names of the host. `account` is the home of the
/// account and `instance` the folder of the instance's settings, which may be the
/// factory's own. A file whose secret the mask knows by its form has no word in it.
pub fn sources(account: &Path, instance: &Path) -> Vec<PathBuf> {
    let has_words =
        |file: &kept::Kept| matches!(file.holds(), Holds::Value | Holds::Lines | Holds::Models);
    let own = kept::FILES.into_iter().filter(has_words);
    let mut files: Vec<PathBuf> = own.map(|file| file.of_home(account)).collect();
    // Of an instance's own folder only this one is loaded as it stands.
    files.push(kept::Folder::instance(instance).file(kept::INSTANCE_ENV));
    files.push(models_of_home(account));
    // The bot's email.
    files.extend([".gitconfig", ".config/git/config"].map(|name| account.join(name)));
    files.sort();
    files.dedup();
    files
}

fn is_missing(file: &Path) -> bool {
    std::fs::symlink_metadata(file).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

// A value that stands in a file as text: trimmed, without its format
// characters, as the mask reads a text. None for a value that holds white
// space, which the mask of a log read line by line could never match in the
// whole, and for one out of the bounds.
fn literal(text: &str) -> Option<String> {
    let text = without_format(text);
    let text = text.trim();
    (!text.chars().any(char::is_whitespace)
        && (SHORTEST_SECRET..=LONGEST_KEY).contains(&text.chars().count()))
    .then(|| text.to_string())
}

// The text to take keys from: the host's file.
fn model_values() -> Vec<String> {
    model_key_values(host_text())
}

// What the file of the host holds, read once for the run. Nothing here may
// panic: it runs inside the LazyLock above.
fn host_text() -> &'static String {
    HOST_TEXT.get_or_init(|| {
        home()
            .and_then(|h| read_models_of_home(&h))
            .unwrap_or_default()
    })
}

// Set by host_text, the first time the mask is asked for a value.
static HOST_TEXT: OnceLock<String> = OnceLock::new();

// Past these the file is no longer a provider list, and the patterns of the
// mask would grow with it, once per run.
const MOST_KEYS: usize = 64;
const LONGEST_KEY: usize = 512;

/// The apiKey and backupApiKey written as literals in the models.json text:
/// a value that starts with `$` names a variable, whose value the environment
/// already gives, and one that holds white space is a value the mask could
/// never match in the whole, since the MCP server masks a log line by line.
/// A literal is held without its format characters, as the mask reads the
/// text, so a key pasted with one is kept and hidden. models::keys_ok
/// refuses a value that holds `$` or `!` at the load of the commands that check
/// it; this is the net for the programs that do not, and it keeps only the `$`
/// half, because a short word such as "unused" is a supported literal.
/// Text is the argument, so the rule is tested without a file.
fn model_key_values(text: &str) -> Vec<String> {
    let Ok(file) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(providers) = file.get("providers").and_then(|p| p.as_object()) else {
        return Vec::new();
    };
    let mut values: Vec<String> = Vec::new();
    'providers: for provider in providers.values() {
        for name in ["apiKey", "backupApiKey"] {
            if values.len() == MOST_KEYS {
                break 'providers;
            }
            let value = provider.get(name).and_then(|v| v.as_str());
            values.extend(value.and_then(literal).filter(|v| !v.starts_with('$')));
        }
    }
    values
}

// The type words of the private keys the key block rule hides, as their
// markers write them.
const KEY_LABELS: [&str; 8] = [
    "PRIVATE KEY",
    "RSA PRIVATE KEY",
    "EC PRIVATE KEY",
    "DSA PRIVATE KEY",
    "OPENSSH PRIVATE KEY",
    "ENCRYPTED PRIVATE KEY",
    "PGP PRIVATE KEY BLOCK",
    "PGP SECRET KEY BLOCK",
];

// The first body line every OpenSSH key of a kind shares, the format's own
// header.
const SHARED_KEY_LINES: [&str; 8] = [
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW",
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAABFwAAAAdzc2gtcn",
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAABlwAAAAdzc2gtcn",
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAACFwAAAAdzc2gtcn",
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAaAAAABNlY2RzYS",
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAiAAAABNlY2RzYS",
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAArAAAABNlY2RzYS",
    "b3BlbnNzaC1rZXktdjEAAAAACmFlczI1Ni1jdHIAAAAGYmNyeXB0AAAAGAAA",
];

// The start of the first body line every PEM key of a kind shares, the
// DER header before the key's own bytes. Defence only: the read back of the
// line mask does not rest on this list, a line the writing mask marked is
// part of a key's run whatever was held.
const SHARED_PEM_LINES: [&str; 50] = [
    "MIIEuQIBADANBgkqhkiG9w0BAQEFAASCBKMwggSfAgEAAoIBAQ",
    "MIIEugIBADANBgkqhkiG9w0BAQEFAASCBKQwggSgAgEAAoIBAQ",
    "MIIEuwIBADANBgkqhkiG9w0BAQEFAASCBKUwggShAgEAAoIBAQ",
    "MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQ",
    "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQ",
    "MIIEvgIBADANBgkqhkiG9w0BAQEFAASCBKgwggSkAgEAAoIBAQ",
    "MIIEvwIBADANBgkqhkiG9w0BAQEFAASCBKkwggSlAgEAAoIBAQ",
    "MIIEwAIBADANBgkqhkiG9w0BAQEFAASCBKowggSmAgEAAoIBAQ",
    "MIIG+wIBADANBgkqhkiG9w0BAQEFAASCBuUwggbhAgEAAoIBgQ",
    "MIIG/AIBADANBgkqhkiG9w0BAQEFAASCBuYwggbiAgEAAoIBgQ",
    "MIIG/QIBADANBgkqhkiG9w0BAQEFAASCBucwggbjAgEAAoIBgQ",
    "MIIG/gIBADANBgkqhkiG9w0BAQEFAASCBugwggbkAgEAAoIBgQ",
    "MIIG/wIBADANBgkqhkiG9w0BAQEFAASCBukwggblAgEAAoIBgQ",
    "MIIHAAIBADANBgkqhkiG9w0BAQEFAASCBuowggbmAgEAAoIBgQ",
    "MIIJQAIBADANBgkqhkiG9w0BAQEFAASCCSowggkmAgEAAoICAQ",
    "MIIJQQIBADANBgkqhkiG9w0BAQEFAASCCSswggknAgEAAoICAQ",
    "MIIJQgIBADANBgkqhkiG9w0BAQEFAASCCSwwggkoAgEAAoICAQ",
    "MIIJQwIBADANBgkqhkiG9w0BAQEFAASCCS0wggkpAgEAAoICAQ",
    "MIIJRAIBADANBgkqhkiG9w0BAQEFAASCCS4wggkqAgEAAoICAQ",
    "MIIJRQIBADANBgkqhkiG9w0BAQEFAASCCS8wggkrAgEAAoICAQ",
    "MIIEnwIBAAKCAQEA",
    "MIIEoAIBAAKCAQEA",
    "MIIEoQIBAAKCAQEA",
    "MIIEogIBAAKCAQEA",
    "MIIEowIBAAKCAQEA",
    "MIIEpAIBAAKCAQEA",
    "MIIEpQIBAAKCAQEA",
    "MIIEpgIBAAKCAQEA",
    "MIIG4QIBAAKCAYEA",
    "MIIG4gIBAAKCAYEA",
    "MIIG4wIBAAKCAYEA",
    "MIIG5AIBAAKCAYEA",
    "MIIG5QIBAAKCAYEA",
    "MIIG5gIBAAKCAYEA",
    "MIIJJgIBAAKCAgEA",
    "MIIJJwIBAAKCAgEA",
    "MIIJKAIBAAKCAgEA",
    "MIIJKQIBAAKCAgEA",
    "MIIJKgIBAAKCAgEA",
    "MIIJKwIBAAKCAgEA",
    "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg",
    "MIG2AgEAMBAGByqGSM49AgEGBSuBBAAiBIGeMIGbAgEBBD",
    "MIHuAgEAMBAGByqGSM49AgEGBSuBBAAjBIHWMIHTAgEBBE",
    "MC4CAQAwBQYDK2VwBCIEI",
    "MHcCAQEEI",
    "MIGkAgEBBD",
    "MIHcAgEBBE",
    "MIIFJTBfBgkqhkiG9w0BBQ0wUjAxBgkqhkiG9w0BBQwwJAQQ",
    "MIIFNTBfBgkqhkiG9w0BBQ0wUjAxBgkqhkiG9w0BBQwwJAQQ",
    "MIIFHDBOBgkqhkiG9w0BBQ0wQTApBgkqhkiG9w0BBQwwHAQI",
];

/// Whether a value, read without its format characters, is in whole no
/// secret of its own but a piece of what every key of a kind holds: a piece
/// of a key block's marker, as written or as the mask writes it, a run of
/// dashes, or a piece of a body line every key of a kind shares. A longer
/// value that holds such a piece is a secret of its own.
fn marker_piece(v: &str) -> bool {
    v.chars().all(|c| c == '-')
        || SHARED_KEY_LINES
            .iter()
            .chain(&SHARED_PEM_LINES)
            .any(|line| line.contains(v))
        || key_markers().any(|marker| marker.contains(v))
}

// The markers of the keys the rule hides, as written and as the mask writes
// them.
fn key_markers() -> impl Iterator<Item = String> {
    KEY_LABELS.iter().flat_map(|label| {
        [
            format!("-----BEGIN {label}-----***"),
            format!("-----END {label}-----"),
        ]
    })
}

// Whether a private name, read as the mask reads it and in any case, is a
// piece of a key's marker or of the lines a key's header is followed by.
fn marker_name(name: &str) -> bool {
    let name = without_format(name).to_lowercase();
    key_markers()
        .chain(["Proc-Type: ".to_string(), "DEK-Info: ".to_string()])
        .any(|marker| marker.to_lowercase().contains(&name))
}

/// The secret values: those of the environment and of the host's files whose
/// names say they are secret, and the values that stand without a name, the
/// literals of models.json among them. Both are
/// trimmed and measured here, by the one bound, so a list a caller brings is no
/// different from one read from the environment. The longest first, so a value
/// that holds another is hidden whole. A setting whose name ends in KEYS is a
/// list split at white space, as TEHAS_MCP_KEYS is, and each of its words is a
/// value of its own too. None is held that is in whole a piece of what
/// every key of a kind holds, see marker_piece. A value is held without its format
/// characters, as the mask reads the text, so one pasted with such a
/// character is hidden, and as the key block rule leaves it: the text
/// between its blocks, the text the mask hides values on.
///
/// Each line of a value of several lines is held too, for the mask of a
/// log's lines alone: a log read line by line never shows the value whole.
/// The whole text masks do not hold them.
fn secret_list(vars: impl Iterator<Item = (String, String)>, models: &[String]) -> Held {
    secret_list_of(vars, models, &Folders::of_env())
}

// The same with the folders given that a console file names in their shape alone.
fn secret_list_of(
    vars: impl Iterator<Item = (String, String)>,
    models: &[String],
    folders: &Folders,
) -> Held {
    let given: Vec<(bool, String)> = vars
        .filter(|(name, _)| secret_name(name))
        .map(|(name, value)| (is_list(&name), without_format(&value)))
        .chain(models.iter().map(|value| (false, without_format(value))))
        .collect();
    let mut whole: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for (list, value) in given {
        let pieces = left_by_blocks(&value);
        if list {
            let words = pieces.iter().flat_map(|piece| piece.split_whitespace());
            whole.extend(words.map(str::to_string).collect::<Vec<_>>());
        }
        whole.extend(pieces);
        if value.trim().contains('\n') {
            lines.extend(value.lines().map(str::to_string));
        }
    }
    let ends = whole.iter().flat_map(|value| line_end_forms(value));
    let forms = kept(ends.collect());
    let (whole, lines) = (longest_first(kept(whole)), longest_first(kept(lines)));
    // One step over all that is held, so that no form is left without the one that a
    // file has it in. The bound was asked of the value: its form with `~` can be shorter.
    let held = whole.iter().chain(&lines).chain(&forms);
    let in_files = held.flat_map(|value| folders.forms_in_files(value));
    let in_files = as_masked(in_files.filter(|form| !marker_piece(form)).collect());
    let forms: Vec<String> = forms.into_iter().filter(|v| !whole.contains(v)).collect();
    let is_new = |v: &String| !whole.contains(v) && !forms.contains(v);
    let in_files = in_files.into_iter().filter(is_new).collect();
    let lines = (lines.into_iter())
        .filter(|line| !whole.contains(line))
        .collect();
    Held {
        whole,
        lines,
        forms,
        in_files,
    }
}

// The values trimmed, and those the bound keeps.
fn kept(values: Vec<String>) -> Vec<String> {
    let kept = values
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|v| v.chars().count() >= SHORTEST_SECRET && !marker_piece(v));
    as_masked(kept.collect())
}

// Each of the values, and each as the key block rule and the kept markers leave
// the text it is hidden from, so a value that holds a marker is still matched whole.
fn as_masked(kept: Vec<String>) -> Vec<String> {
    let mut all = kept.clone();
    for value in kept {
        let (guarded, _) = guard_markers(&value);
        if guarded != value {
            all.push(guarded);
        }
    }
    longest_first(all)
}

// The other forms a value of several lines is held in, none for one of one
// line: with plain breaks and without its returns, as form_spans reads a
// text, and as a JSON text writes it with either line end.
fn line_end_forms(value: &str) -> Vec<String> {
    let value = value.trim();
    if !value.contains(['\n', '\r']) {
        return Vec::new();
    }
    let plain = value.replace("\r\n", "\n").replace('\r', "\n");
    let written = [plain.clone(), plain.replace('\n', "\r\n")];
    let written = written.iter().filter_map(|value| json_escaped(value));
    written
        .chain([value.replace('\r', ""), plain.clone()])
        .collect()
}

// A text with its line ends written as plain breaks, or without its carriage
// returns, and the returns left out of it.
fn plain_ends(s: &str, breaks: bool) -> (String, Returns) {
    let mut out = String::with_capacity(s.len());
    let mut returns = Vec::new();
    let mut from = 0;
    for (at, _) in s.match_indices('\r') {
        out.push_str(&s[from..at]);
        if breaks && s.as_bytes().get(at + 1) != Some(&b'\n') {
            out.push('\n');
        } else {
            returns.push(out.len());
        }
        from = at + 1;
    }
    out.push_str(&s[from..]);
    (out, Returns(returns))
}

// The returns left out of a text, each as the place in the text without them
// of the byte that follows it.
struct Returns(Vec<usize>);

impl Returns {
    // The place in the text as it was of a window, not empty, of the text
    // without them.
    fn window(&self, r: &std::ops::Range<usize>) -> std::ops::Range<usize> {
        let place = |at: usize| at + self.0.partition_point(|p| *p <= at);
        place(r.start)..place(r.end - 1) + 1
    }
}

// A value as the key block rule leaves it: the pieces of text between its
// blocks. The mask hides values on the text between the blocks it finds.
fn left_by_blocks(value: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut from = 0;
    for (start, _, end) in key_blocks(value) {
        pieces.push(value[from..start].to_string());
        from = end;
    }
    pieces.push(value[from..].to_string());
    pieces
}

// The longest first, each once: equal values sit together, so dedup leaves
// each once.
fn longest_first(mut values: Vec<String>) -> Vec<String> {
    values.sort_by(|a, b| {
        Reverse(a.len())
            .cmp(&Reverse(b.len()))
            .then_with(|| a.cmp(b))
    });
    values.dedup();
    values
}

/// What the mask holds: the values every mask hides, and the lines of a
/// value of several lines that only the mask of a log's lines hides.
struct Held {
    whole: Vec<String>,
    lines: Vec<String>,
    // The other forms of the values, for every mask: line_end_forms.
    forms: Vec<String>,
    // Those of the values, the lines and the forms that have a folder in them which a
    // served file names in another way, for every mask: Folders::forms_in_files.
    in_files: Vec<String>,
}

impl Held {
    fn both(&self) -> Vec<String> {
        longest_first(self.whole.iter().chain(&self.lines).cloned().collect())
    }

    fn all_forms(&self) -> Vec<String> {
        longest_first(self.forms.iter().chain(&self.in_files).cloned().collect())
    }
}

/// The values of the whole text masks, and those of the line mask.
struct Masks {
    whole: Values,
    lines: Values,
    // The bytes of the longest value of the whole text masks, as it was given
    // and in any form.
    given: usize,
    longest: usize,
    // How far past a line end the whole text masks must read: read::reach.
    reach: usize,
    // The values of the whole text masks in each form.
    all: Vec<String>,
}

// The regex crate's own default size limit of a compiled pattern, written
// here so the bound below is measured against it.
const PATTERN_LIMIT: usize = 10 * (1 << 20);
// The escaped bytes of one pattern: a compiled literal takes some tens of
// bytes per byte, so a pattern of this many stays well under the limit. A
// value longer than this alone is hidden as plain text.
const GROUP_BYTES: usize = 32 * 1024;

/// The secret values as the mask hides them, the longest first, so a value
/// that holds another is hidden whole: alternations bounded by GROUP_BYTES,
/// and as plain text a value too long for one. Unbuilt when a pattern could
/// not be built, and then the mask hides the whole text.
enum Values {
    Steps(Vec<Step>),
    Unbuilt,
}

enum Step {
    Pattern(Regex),
    Text(String),
    // A step of the forms of the values, which form_spans finds.
    Form(Box<Step>),
}

impl Step {
    fn is_form(&self) -> bool {
        matches!(self, Step::Form(_))
    }

    /// Where the step's values stand in a text, in order and apart. A value that
    /// starts inside another one is found too, and the two are one stretch.
    fn spans(&self, s: &str) -> Vec<std::ops::Range<usize>> {
        match self {
            Step::Pattern(p) => met(s, |at| p.find_at(s, at).map(|m| m.range())),
            Step::Text(v) => met(s, |at| {
                let start = at + s[at..].find(v.as_str())?;
                Some(start..start + v.len())
            }),
            Step::Form(step) => step.spans(s),
        }
    }
}

#[cfg(test)]
impl Values {
    /// The text with every value as it was given as `***`, the gaps where the
    /// markers stand left where they are; None when the mask was not built.
    fn hide(&self, s: &str) -> Option<String> {
        let mut text = Trace::of(s, 0);
        hide_in_turn(self, None, &mut text, false)?;
        Some(text.into_text())
    }
}

// All that `next` finds in `s`, each asked for from the character behind the start of the
// one before it, so that one which starts inside another is found. Those that overlap
// are one.
fn met(
    s: &str,
    next: impl Fn(usize) -> Option<std::ops::Range<usize>>,
) -> Vec<std::ops::Range<usize>> {
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(span) = next(at) {
        let Some(first) = s[span.start..].chars().next() else {
            break;
        };
        at = span.start + first.len_utf8();
        spans.push(span);
    }
    apart(spans)
}

fn build(alternation: &str) -> Option<Regex> {
    regex::RegexBuilder::new(alternation)
        .size_limit(PATTERN_LIMIT)
        .build()
        .ok()
}

fn secret_masks(vars: impl Iterator<Item = (String, String)>, models: &[String]) -> Masks {
    let held = secret_list(vars, models);
    let whole = held_values(&held.whole, &held.all_forms(), &build);
    let longest = |of: &[String]| of.iter().map(String::len).max().unwrap_or(0);
    let given = longest(&held.whole);
    Masks {
        given,
        longest: given.max(longest(&held.all_forms())),
        reach: read::reach(&held, &whole),
        whole,
        lines: held_values(&held.both(), &held.all_forms(), &build),
        all: [&held.whole[..], &held.all_forms()].concat(),
    }
}

#[cfg(test)]
fn secret_values(vars: impl Iterator<Item = (String, String)>, models: &[String]) -> Values {
    secret_values_by(vars, models, &build)
}

/// secret_values with the build of each pattern given.
#[cfg(test)]
fn secret_values_by(
    vars: impl Iterator<Item = (String, String)>,
    models: &[String],
    build: &dyn Fn(&str) -> Option<Regex>,
) -> Values {
    let held = secret_list(vars, models);
    held_values(&held.whole, &held.all_forms(), build)
}

// The steps of the values, and those of their forms after them.
fn held_values(list: &[String], forms: &[String], build: &dyn Fn(&str) -> Option<Regex>) -> Values {
    match (values_by(list, build), values_by(forms, build)) {
        (Values::Steps(mut steps), Values::Steps(forms)) => {
            let forms = forms.into_iter().map(|step| Step::Form(Box::new(step)));
            steps.extend(forms);
            Values::Steps(steps)
        }
        _ => Values::Unbuilt,
    }
}

fn values_by(list: &[String], build: &dyn Fn(&str) -> Option<Regex>) -> Values {
    let mut steps = Vec::new();
    let mut group: Vec<String> = Vec::new();
    let mut bytes = 0;
    for value in list.iter().cloned() {
        let escaped = regex::escape(&value);
        if bytes + escaped.len() > GROUP_BYTES && !group.is_empty() {
            let Some(p) = build(&group.join("|")) else {
                return Values::Unbuilt;
            };
            steps.push(Step::Pattern(p));
            group.clear();
            bytes = 0;
        }
        if escaped.len() > GROUP_BYTES {
            steps.push(Step::Text(value));
        } else {
            bytes += escaped.len();
            group.push(escaped);
        }
    }
    if !group.is_empty() {
        let Some(p) = build(&group.join("|")) else {
            return Values::Unbuilt;
        };
        steps.push(Step::Pattern(p));
    }
    Values::Steps(steps)
}

/// The secret values this process masks, as a line of their salted sums for a
/// program that is to mask them without holding them: the MCP server. The
/// salt is the caller's, fresh for each start. Each line of a value of
/// several lines that secret_list holds is one more value of the line, and
/// counts toward the most a line may carry.
///
/// Every value the mask holds is in it, a short one too. Whoever reads the
/// line can guess a short one back from its sum, and a fresh salt does not
/// stop that: the manual asks for secrets of 20 characters or more.
pub fn sums_line(salt: &[u8; 16]) -> String {
    let host = host_secrets();
    summed(secret_list(given_vars(&host), &host.values), salt)
}

// The forms of a value are in the line as long as it has room for them, the
// shortest first: they never make it one that sums::parse refuses, and none
// takes the place of a value or of a line. Those of the served files come after the
// others and take the place of none of them.
fn summed(held: Held, salt: &[u8; 16]) -> String {
    let Held {
        whole,
        lines,
        forms,
        in_files,
    } = held;
    let mut room = sums::MOST_SUMS.saturating_sub(whole.len() + lines.len());
    let mut fitting = |mut forms: Vec<String>| {
        forms.retain(|form| form.len() <= sums::LONGEST_VALUE);
        // The shortest are the last.
        forms.drain(..forms.len().saturating_sub(room));
        room -= forms.len();
        forms
    };
    let forms = [fitting(forms), fitting(in_files)].concat();
    sums::line_with(&whole, &lines, &forms, salt)
}

/// How many values a line of sums_line hides everywhere. One that JSON writes
/// in another way counts for each of the two.
pub fn values_in(line: &str) -> usize {
    sums::values_in(line)
}

/// The same for values a caller brings, through the same bound.
pub fn sums_line_of(values: &[String], salt: &[u8; 16]) -> String {
    summed(secret_list(std::iter::empty(), values), salt)
}

/// Sets the sums for the rest of the run, from a line of sums_line. Once: the
/// first call wins. A line that is not one is refused, naming what is wrong.
pub fn set_sums(line: &str) -> Result<(), String> {
    let _ = SUMS.set(sums::parse(line)?);
    Ok(())
}

// The values a program was given as sums; none in a program that holds them.
static SUMS: OnceLock<sums::Sums> = OnceLock::new();

// Names the host knows and an agent can print: the host aliases, the model
// host, the bot's email. tehas work gives them with --private.
static PRIVATE: OnceLock<Option<Regex>> = OnceLock::new();

// A shorter name would mask ordinary words.
const SHORTEST_PRIVATE: usize = 4;

/// The host part of a model endpoint's url.
fn url_host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    }
}

/// The names the host knows that an agent can print, for a mask to hide: the
/// host aliases of PI_ENSEMBLE_HOST_ALIASES, the host of every endpoint of
/// every provider the agents use, and the bot's email. They are names, not
/// secrets, so they may go on a command line; a token never does.
pub fn host_names(models_file: &str, email: &str) -> Vec<String> {
    let aliases = std::env::var("PI_ENSEMBLE_HOST_ALIASES").unwrap_or_default();
    let file = crate::models::ModelFile::read(models_file);
    names_of(&aliases, &file, &crate::models::used(), email)
}

fn names_of(
    aliases: &str,
    file: &crate::models::ModelFile,
    used: &[(String, String)],
    email: &str,
) -> Vec<String> {
    let mut names: Vec<&str> = vec![];
    for pair in aliases.lines().next().unwrap_or("").split(',') {
        match pair.split_once([':', '=']) {
            Some((a, b)) => names.extend([a, b.trim_start_matches('[').trim_end_matches(']')]),
            None => names.push(pair),
        }
    }
    let urls: Vec<String> = used
        .iter()
        .flat_map(|(p, _)| [file.url(p, "main"), file.url(p, "backup")])
        .collect();
    names.extend(
        urls.iter()
            .flat_map(|u| u.split('\n'))
            .map(|line| url_host(line.trim_matches([' ', '\t']))),
    );
    names.push(email);
    names
        .into_iter()
        .filter(|n| n.chars().count() >= SHORTEST_PRIVATE)
        .map(String::from)
        .collect()
}

/// One pattern of the names, matched as text in any case, the longest first
/// so that a name is not masked in part. None when no name is kept. A name
/// that holds a character of the mask's own texts is refused: the names are
/// hidden after the values, on the text the values pass wrote. Two names are
/// no secret to hide and are left out before the refusal: the bot's noreply
/// email that `tehas setup` writes as git's identity, a public address whose
/// bracket is part of it, and a name that is a piece of a key's marker or of
/// the lines its header is followed by, a word the mask must keep.
fn private_names(names: &[String]) -> Result<Option<Regex>, String> {
    // The bot's noreply email of the git identity is a public address, and
    // its bracket is part of the address: it joins no masked name and stops
    // no command. Every other name with a bracket is refused as today.
    const BOT_EMAIL: &str = "[bot]@users.noreply.github.com";
    let given: Vec<&str> = names
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.ends_with(BOT_EMAIL))
        .collect();
    if given.iter().any(|n| n.contains(['*', '[', ']'])) {
        return Err(
            "console: --private: a name holds `*`, `[` or `]`, which the mask writes".to_string(),
        );
    }
    let own = FORMS.join(" ");
    let mut kept: Vec<&str> = given
        .into_iter()
        .filter(|n| n.chars().count() >= SHORTEST_PRIVATE)
        // A name in the mask's own words would mask what the mask wrote.
        .filter(|n| !own.to_lowercase().contains(&n.to_lowercase()))
        // A host may be named for a piece of a key's marker: the word is one
        // the mask keeps, so the name masks nothing and stops nothing.
        .filter(|n| !marker_name(n))
        .collect();
    if kept.is_empty() {
        return Ok(None);
    }
    kept.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let alternation: Vec<String> = kept.iter().map(|n| regex::escape(n)).collect();
    Regex::new(&format!("(?i){}", alternation.join("|")))
        .map(Some)
        .map_err(|e| format!("console: --private: {e}"))
}

/// Sets the names for the rest of the run. Once: the first call wins.
pub fn set_private(names: &[String]) -> Result<(), String> {
    let _ = PRIVATE.set(private_names(names)?);
    Ok(())
}

#[cfg(test)]
fn hide(names: Option<&Regex>, s: &str) -> String {
    let mut text = Trace::of(s, 0);
    if let Some(names) = names {
        hide_names(&mut text, names);
    }
    text.into_text()
}

#[cfg(test)]
fn hide_sums(sums: &sums::Sums, s: &str, lines: bool) -> String {
    let mut text = Trace::of(s, 0);
    text.replace(&stars(s, in_order(sums.spans(s, lines))));
    text.into_text()
}

#[cfg(test)]
mod tests {
    use super::{
        mask, mask_lines, model_key_values, models_of_home, read_models_of_home, secret_values,
        MODELS_BYTES,
    };
    use crate::testdir::TestDir;
    use std::path::Path;

    // The pattern of the secret values is a LazyLock, so HOME cannot be
    // repointed within a process: the tests of the file go through the same
    // builders the mask does, with the home as an argument, and the console's
    // own tests run it as a child with a HOME of its own.
    // Built here, not written out: scripts/check-generic.sh reads this file too.
    fn ip(parts: [u8; 4]) -> String {
        parts.map(|p| p.to_string()).join(".")
    }

    #[test]
    fn masks_a_fine_grained_github_token() {
        let out = mask("token is github_pat_ABC123DEF456GHI789JOK012 and done");
        assert_eq!(out, "token is github_pat_*** and done");
    }

    #[test]
    fn masks_classic_github_tokens() {
        for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"] {
            assert_eq!(
                mask(&format!("x={prefix}ABCDEFGHIJKLMNOPQRSTUVWXYZ")),
                format!("x={prefix}***")
            );
        }
    }

    #[test]
    fn does_not_mask_a_short_or_incomplete_github_token_prefix() {
        // Fewer than the entry's least length, 16 with the prefix: the
        // prefix is not a real token.
        assert_eq!(mask("github_pat_abc"), "github_pat_abc");
        assert_eq!(mask("the ghs_ prefix"), "the ghs_ prefix");
    }

    #[test]
    fn masks_an_installation_token_that_holds_a_jwt() {
        let token = "ghs_1234567_eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
        for (text, masked) in [
            (format!("is {token}"), "is ghs_***"),
            (format!("is \"{token}\" ok"), "is \"ghs_***\" ok"),
            (format!("GH_TOKEN={token} x"), "GH_TOKEN=*** x"),
            (format!("Bearer {token} x"), "Bearer ghs_*** x"),
            (
                format!("https://bot:{token}@github.com/a/b"),
                "https://bot:***@github.com/a/b",
            ),
        ] {
            assert_eq!(mask(&text), masked);
            assert_eq!(mask(masked), masked, "a second mask changes nothing");
        }
    }

    #[test]
    fn masks_the_password_in_a_postgres_url() {
        assert_eq!(
            mask("DB=postgres://tehas:supersecretvalue@db:5432/prod"),
            "DB=postgres://tehas:***@db:5432/prod"
        );
        assert_eq!(
            mask("DB=postgresql://user:hunter2@host:5432/db"),
            "DB=postgresql://user:***@host:5432/db"
        );
    }

    #[test]
    fn masks_key_value_secrets_for_token_like_names() {
        assert_eq!(mask("FOO_TOKEN=abcdef123456"), "FOO_TOKEN=***");
        assert_eq!(
            mask("DATABASE_PASSWORD=hunter2 x"),
            "DATABASE_PASSWORD=*** x"
        );
        assert_eq!(mask("GH_TOKEN=ghp_whatever"), "GH_TOKEN=***");
        assert_eq!(mask("CF_API_KEY=s3cr3t"), "CF_API_KEY=***");
    }

    #[test]
    fn a_secret_ends_at_white_space_of_any_kind() {
        assert_eq!(mask("A_TOKEN=abc\tnext"), "A_TOKEN=***\tnext");
        assert_eq!(mask("A_TOKEN=abc\u{a0}next"), "A_TOKEN=***\u{a0}next");
        assert_eq!(mask("A_SECRET=päivää and"), "A_SECRET=*** and");
    }

    #[test]
    fn masks_a_token_glued_to_a_letter_or_a_digit() {
        let token = format!("ghp_{}", "A".repeat(36));
        assert_eq!(
            mask(&format!("GITHUB_TOKEN%3D{token}&x=1")),
            "GITHUB_TOKEN%3Dghp_***&x=1"
        );
        assert_eq!(mask(&format!("x9{token}")), "x9ghp_***");
    }

    #[test]
    fn a_format_character_does_not_hide_a_token() {
        let token = format!("ghp_{}\u{200b}{}", "A".repeat(10), "B".repeat(26));
        assert_eq!(mask(&format!("is {token} ok")), "is ghp_*** ok");
        assert_eq!(mask("gh\u{2060}p_ABCDEFGHIJKLMNOPQRSTUVWXYZ"), "ghp_***");
        assert_eq!(mask("a\u{feff}b"), "ab");
    }

    #[test]
    fn masks_a_key_in_json() {
        assert_eq!(
            mask(r#"{"apiKey": "sk-abc123", "baseUrl": "http://models/v1"}"#),
            r#"{"apiKey": "***", "baseUrl": "http://models/v1"}"#
        );
        assert_eq!(mask(r#"{"api_key":"sk-abc"}"#), r#"{"api_key":"***"}"#);
    }

    #[test]
    fn masks_a_bearer_token() {
        assert_eq!(
            mask("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.e30.abc next"),
            "Authorization: Bearer *** next"
        );
        assert_eq!(
            mask("authorization: bearer abcdefghijklmnopqrstuv=="),
            "authorization: bearer ***"
        );
    }

    #[test]
    fn masks_the_password_in_any_url() {
        assert_eq!(mask("mysql://u:p4ss@db:3306/x"), "mysql://u:***@db:3306/x");
        assert_eq!(mask("redis://:p4ss@cache:6379"), "redis://:***@cache:6379");
        assert_eq!(
            mask("https://bot:hunter2@git.example/r.git"),
            "https://bot:***@git.example/r.git"
        );
    }

    #[test]
    fn masks_a_secret_named_in_lower_case() {
        assert_eq!(mask("token=abc123 rest"), "token=*** rest");
        assert_eq!(mask("password: hunter2"), "password: ***");
        assert_eq!(mask("--client-secret=xyz"), "--client-secret=***");
        assert_eq!(mask("?access_token=abc&page=2"), "?access_token=***&page=2");
    }

    #[test]
    fn masks_any_upper_case_name_with_key_in_it() {
        assert_eq!(
            mask("TEHAS_MODEL_KEY_MAIN=abcdef0123456789 x"),
            "TEHAS_MODEL_KEY_MAIN=*** x"
        );
        assert_eq!(mask("SIGNING_KEY=s3cr3t"), "SIGNING_KEY=***");
        assert_eq!(mask("A_CREDENTIAL=xyz"), "A_CREDENTIAL=***");
    }

    #[test]
    fn masks_every_shape_the_store_refuses() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
        for (text, masked) in [
            (
                format!("slack xoxb-{} no", "1".repeat(12)),
                "slack xoxb-*** no".to_string(),
            ),
            (
                format!("aws AKIA{} no", "B".repeat(16)),
                "aws AKIA*** no".to_string(),
            ),
            (format!("jwt {jwt} no"), "jwt eyJ*** no".to_string()),
            (
                "-----BEGIN EC PRIVATE KEY-----\nMHcCAQEE\n-----END EC PRIVATE KEY-----"
                    .to_string(),
                "-----BEGIN EC PRIVATE KEY-----***".to_string(),
            ),
        ] {
            assert!(crate::secret::secret(text.as_bytes()), "{text}");
            assert_eq!(mask(&text), masked);
            assert!(!crate::secret::secret(mask(&text).as_bytes()), "{text}");
        }
    }

    #[test]
    fn masks_a_provider_shaped_key() {
        let key = format!("sk-{}", "a1B2".repeat(8));
        assert_eq!(mask(&format!("key is {key} ok")), "key is sk-*** ok");
        assert_eq!(mask(&format!("sk-ant-{}", "x".repeat(30))), "sk-***");
        assert_eq!(mask("a task-oriented run"), "a task-oriented run");
        assert_eq!(mask("sk-short"), "sk-short");
    }

    // The tail readers keep lines and mask them one by one, so a key that
    // crosses lines needs the one owner to answer for the window too. #4019.

    #[test]
    fn masks_a_key_across_the_lines_of_a_window() {
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----",
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=",
            "-----END EC PRIVATE KEY-----",
        ];
        let out = mask_lines(&lines.map(String::from)).0;
        assert_eq!(
            out,
            vec![
                "-----BEGIN EC PRIVATE KEY-----***".to_string(),
                "***".to_string(),
                "***".to_string(),
                "***".to_string(),
            ],
        );
        let joined = out.join("\n");
        assert!(!joined.contains("MHcCAQEE"), "{joined}");
        assert!(!joined.contains("dGVzdGluZ2xpbmVz"), "{joined}");
    }

    #[test]
    fn a_mismatched_footer_closes_no_block_and_the_key_mutes_on() {
        // #4056. A footer whose type words differ from the open header's is
        // no closing of that block: the body, that footer and what stands
        // after it mute on to the end of the window, as the whole-string
        // rule hides them too. A rule that let an RSA footer close an EC
        // block answered whatever stood after that footer: the hole.
        for (head, foot) in [
            (
                "-----BEGIN EC PRIVATE KEY-----",
                "-----END RSA PRIVATE KEY-----",
            ),
            (
                "-----BEGIN RSA PRIVATE KEY-----",
                "-----END EC PRIVATE KEY-----",
            ),
        ] {
            let lines = [
                head.to_string(),
                "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
                foot.to_string(),
                "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=".to_string(),
            ];
            let (out, tail) = mask_lines(&lines);
            assert_eq!(
                out,
                vec![
                    format!("{head}***"),
                    "***".to_string(),
                    "***".to_string(),
                    "***".to_string(),
                ],
            );
            // The window ends inside the block, from where it opened: a
            // reader at its cap mutes the rest.
            assert_eq!(tail, Some(1));
        }
    }

    #[test]
    fn a_matching_footer_still_closes_the_block_of_its_header() {
        // The pairing is equality, not a ban: the footer of the header's own
        // words closes, and the plain log below the block answers. #4056.
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "-----END RSA PRIVATE KEY-----".to_string(),
            "-----END EC PRIVATE KEY-----".to_string(),
            "the cycle is running".to_string(),
        ];
        let (out, tail) = mask_lines(&lines);
        assert_eq!(out[0], "-----BEGIN EC PRIVATE KEY-----***");
        assert!(out[1..4].iter().all(|l| l == "***"), "{out:?}");
        assert_eq!(out[4], "the cycle is running");
        assert_eq!(tail, None);
    }

    #[test]
    fn an_orphan_footer_mutes_the_window_above_it() {
        // The window can start inside a key: body lines and a footer, with
        // no header before them. The muting starts at the window's first line.
        let lines = [
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "-----END EC PRIVATE KEY-----".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "***".to_string(),
                "***".to_string(),
                "the cycle is running".to_string(),
            ],
        );
    }

    #[test]
    fn an_unterminated_block_masks_to_the_end_of_the_window() {
        let lines = [
            "key -----BEGIN PRIVATE KEY-----".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRn".to_string(),
            "and the file stops mid-key".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "key -----BEGIN PRIVATE KEY-----***".to_string(),
                "***".to_string(),
                "***".to_string(),
            ],
        );
    }

    #[test]
    fn a_whole_key_on_one_line_mutes_itself_only() {
        // A header and its footer on one line are the whole-string rule's:
        // the lines above it are logs and stay.
        let lines = [
            "the cycle started".to_string(),
            "-----BEGIN RSA PRIVATE KEY-----TVh5Z2lmd2FiMTIzNDU=-----END RSA PRIVATE KEY-----"
                .to_string(),
            "done".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "the cycle started".to_string(),
                "-----BEGIN RSA PRIVATE KEY-----***".to_string(),
                "done".to_string(),
            ],
        );
    }

    // A header written as stars is a block the whole-string rule masked at
    // write time, and the key may go on in a LATER entry whose lines the
    // write-time mask never saw: such a header opens a block, and only stars
    // with text after them, a key the rule closed within its entry, do not.
    // #4019 review round.

    #[test]
    fn a_masked_header_with_no_footer_in_the_window_mutes_to_the_end() {
        let key = format!("sk-{}", "a1B2".repeat(8));
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----***".to_string(),
            "nothing secret here".to_string(),
            format!("key is {key} ok"),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "-----BEGIN EC PRIVATE KEY-----***".to_string(),
                "***".to_string(),
                "***".to_string(),
            ],
        );
    }

    #[test]
    fn a_masked_header_mutes_through_a_footer_that_comes_later() {
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----***".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "-----END EC PRIVATE KEY-----".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "-----BEGIN EC PRIVATE KEY-----***".to_string(),
                "***".to_string(),
                "***".to_string(),
                "the cycle is running".to_string(),
            ],
        );
    }

    #[test]
    fn an_indented_masked_header_opens_a_block_too() {
        // The further lines of an entry are indented in the file, so a
        // masked header can meet the rule behind the indent.
        let lines = [
            "                    -----BEGIN EC PRIVATE KEY-----***".to_string(),
            "the cycle is running".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[1], "***");
    }

    #[test]
    fn a_key_closed_within_its_entry_masks_nothing_after_it() {
        // Stars with text after them are the whole-string rule's own work on
        // a key it saw whole: the footer was eaten into the stars, the key
        // ended inside its entry, and the log lines that follow are logs.
        let lines = [
            "-----BEGIN RSA PRIVATE KEY-----*** the key was shown here".to_string(),
            "the cycle is running".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[0], lines[0]);
        assert_eq!(out[1], "the cycle is running");
    }

    // The bounded read cuts whole lines and drops the one it cut: a window
    // can start on a body entry's own first line, time and speaker before
    // the base64, with the header already gone above the read. Judged whole,
    // such a line ends the leading run and the key prints from there on;
    // judged after the time-and-speaker columns it is body. #4030 round.

    #[test]
    fn a_window_starting_on_a_prefixed_body_line_mutes_to_its_end() {
        let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
        let lines = [
            format!("00:00:01 agent      {body}"),
            format!("{}{body}", " ".repeat(crate::secret::ENTRY_PREFIX_COLUMNS)),
            format!("00:00:02 agent      {body}"),
        ];
        let out = mask_lines(&lines).0;
        assert!(out.iter().all(|l| l == "***"), "{out:?}");
    }

    #[test]
    fn a_trailing_space_or_tab_does_not_end_the_leading_run() {
        let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
        let lines = [
            format!("{body} "),
            format!("{body}\t"),
            "plain log line here".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[0], "***");
        assert_eq!(out[1], "***");
        assert_eq!(out[2], "plain log line here");
    }

    // A footer sharing its line with a new header, as when PEM files are
    // concatenated without a newline: the block closes and a new one opens
    // on that line, in both states. #4030 review round.

    #[test]
    fn a_footer_with_a_new_header_on_its_line_closes_and_reopens() {
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----",
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "-----END EC PRIVATE KEY----------BEGIN RSA PRIVATE KEY-----",
            "TVh5Z2lmd2FiMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWZ=",
            "-----END RSA PRIVATE KEY-----",
            "done",
        ];
        let out = mask_lines(&lines.map(String::from)).0;
        let joined = out.join("\n");
        assert!(!joined.contains("MHcCAQEE"), "{joined}");
        assert!(!joined.contains("TVh5Z2lmd2Fi"), "{joined}");
        assert_eq!(out[2], "***");
        assert_eq!(out[4], "***");
        assert_eq!(out[5], "done");
    }

    #[test]
    fn an_orphan_footer_with_a_new_header_on_its_line_mutes_above_and_reopens() {
        let lines = [
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "-----END RSA PRIVATE KEY----------BEGIN EC PRIVATE KEY-----",
            "TVh5Z2lmd2FiMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWZ=",
            "-----END EC PRIVATE KEY-----",
        ];
        let out = mask_lines(&lines.map(String::from)).0;
        let joined = out.join("\n");
        assert!(!joined.contains("MHcCAQEE"), "{joined}");
        assert!(!joined.contains("TVh5Z2lmd2Fi"), "{joined}");
        assert!(out.iter().all(|l| l == "***"), "{joined}");
    }

    #[test]
    fn a_malformed_footer_after_the_header_on_its_line_leaves_the_block_open() {
        // The whole-string rule sees no footer in "-----END x" and masks to
        // the end; the line rule answers the same: the block stays open.
        let lines = [
            "key -----BEGIN RSA PRIVATE KEY----- and -----END x here".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRn".to_string(),
        ];
        let out = mask_lines(&lines).0;
        let joined = out.join("\n");
        assert!(!joined.contains("MHcCAQEE"), "{joined}");
        assert_eq!(out[1], "***");
    }

    #[test]
    fn a_leading_run_of_body_lines_is_masked_until_a_plain_line() {
        // The window can start inside a key with neither marker in it: a
        // run of key-body-shaped lines at its start mutes, and a plain log
        // line ends the run.
        let lines = [
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "***".to_string(),
                "***".to_string(),
                "the cycle is running".to_string(),
            ],
        );
    }

    #[test]
    fn indented_and_cr_terminated_body_lines_start_the_run() {
        // A console file indents the further lines of an entry and a file's
        // line can end with a CR: the run must still read them as body.
        let lines = [
            "                    MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=\r".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "***".to_string(),
                "***".to_string(),
                "the cycle is running".to_string(),
            ],
        );
    }

    #[test]
    fn a_short_last_line_inside_an_open_block_is_masked_too() {
        // Inside an open block the state masks every line: a last line too
        // short to be a body line does not print under a key.
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "abc".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[0], "-----BEGIN EC PRIVATE KEY-----***");
        assert_eq!(out[1], "***");
        assert_eq!(out[2], "***");
    }

    #[test]
    fn a_plain_log_line_ends_the_leading_run() {
        // Spaces and punctuation end the run: a plain log is not masked, and
        // a body-shaped line after it is a log too, until a header opens.
        let lines = [
            "the cycle started".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "-----BEGIN EC PRIVATE KEY-----".to_string(),
            "TVh5Z2lmd2FiMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWZ=".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[0], "the cycle started");
        assert_eq!(
            out[1],
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        );
        assert_eq!(out[2], "-----BEGIN EC PRIVATE KEY-----***");
        assert_eq!(out[3], "***");
    }

    #[test]
    fn a_line_the_writing_mask_marked_keeps_a_run_going_and_a_plain_line_ends_it() {
        let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
        let lines = [
            body.to_string(),
            "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=".to_string(),
            "Gc5Jv8TLm2PT8rN5***".to_string(),
            "after".to_string(),
            "the cycle is running".to_string(),
            "-----BEGIN EC PRIVATE KEY-----".to_string(),
            body.to_string(),
        ];
        let (out, tail) = mask_lines(&lines);
        assert_eq!(out[..3], ["***"; 3]);
        assert_eq!(out[3..5], ["after", "the cycle is running"]);
        assert_eq!(out[5], "-----BEGIN EC PRIVATE KEY-----***");
        assert_eq!(out[6], "***");
        assert_eq!(tail, Some(6));
        let (out, tail) = mask_lines(&lines[..5]);
        assert_eq!(out, ["***", "***", "***", "after", "the cycle is running"]);
        assert_eq!(tail, None);
        let (out, tail) = mask_lines(&lines[2..5]);
        assert_eq!(out, ["***", "after", "the cycle is running"]);
        assert_eq!(tail, None);
    }

    // The tail probe answers one question about the window's end: whether
    // it stands open, for the reader that can read on and for the one that
    // cannot, which mutes from where the tail opens. A plain log with a
    // blank line and a commit SHA closes its runs at the stop: the probe
    // sees it closed. #4093.

    #[test]
    fn the_tail_probe_sees_a_plain_log_with_a_blank_and_a_sha_line_closed() {
        let lines = [
            "needle one".to_string(),
            String::new(),
            "needle two".to_string(),
            "3f789abcdef0123456789abcdef0123456789ab".to_string(),
            "needle three".to_string(),
        ];
        assert_eq!(mask_lines(&lines).1, None);
        let lines = [
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(mask_lines(&lines).1, None);
    }

    #[test]
    fn the_tail_probe_opens_at_the_run_that_reaches_the_window_end() {
        let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
        let lines = [
            "saw one".to_string(),
            "saw two".to_string(),
            body.to_string(),
        ];
        assert_eq!(mask_lines(&lines).1, Some(2));
        let lines = ["saw one".to_string(), body.to_string(), String::new()];
        assert_eq!(mask_lines(&lines).1, Some(1));
    }

    #[test]
    fn the_tail_probe_of_an_open_block_names_where_the_block_opened() {
        let lines = [
            "-----BEGIN OPENSSH PRIVATE KEY-----".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
        ];
        assert_eq!(mask_lines(&lines).1, Some(1));
    }

    #[test]
    fn hides_secret_values_of_the_environment_as_text() {
        let vars = vec![
            (
                "TEHAS_MODEL_KEY_MAIN".to_string(),
                "Zq9xLm2Pw8Rt".to_string(),
            ),
            ("SOME_TOKEN".to_string(), "short".to_string()),
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ];
        let values = secret_values(vars.into_iter(), &[]);
        let out = hidden(&values, "got Zq9xLm2Pw8Rt back, PATH=/usr/bin:/bin");
        assert_eq!(out, "got *** back, PATH=/usr/bin:/bin");
        assert_eq!(hidden(&values, "short"), "short");
        assert!(no_values(&secret_values(std::iter::empty(), &[])));
        // A value the caller brings goes through the same bound as one of the
        // environment: trimmed, and kept only at the shortest secret or longer.
        let (kept, short) = (key(9), key(7));
        let given = [format!(" {kept} "), short.clone()];
        let values = secret_values(std::iter::empty(), &given);
        assert_eq!(
            hidden(&values, &format!("{kept} and {short}")),
            format!("*** and {short}")
        );
    }

    // The text as mask() masks it with the secret values of `vars`.
    fn masked(vars: &[(&str, &str)], text: &str) -> String {
        let vars = vars.iter().map(|(n, v)| (n.to_string(), v.to_string()));
        super::mask_with(&super::secret_values(vars, &[]), text)
    }

    // The text with the secret values of a list hidden, and only those.
    fn hidden(values: &super::Values, text: &str) -> String {
        values.hide(text).expect("the mask is built")
    }

    fn no_values(values: &super::Values) -> bool {
        matches!(values, super::Values::Steps(steps) if steps.is_empty())
    }

    #[test]
    fn a_group_at_its_bound_builds_within_the_limit() {
        // The worst escape and characters of several bytes, one group full.
        let unit = "a.*+?()[]{}|^$\\é€𝄞";
        let mut value = String::new();
        while regex::escape(&format!("{value}{unit}")).len() <= super::GROUP_BYTES {
            value.push_str(unit);
        }
        let values = [value.clone(), format!("{}x", &value[1..])];
        let built = super::secret_values(std::iter::empty(), &values);
        let super::Values::Steps(steps) = &built else {
            panic!("the mask is not built");
        };
        assert_eq!(steps.len(), 2);
        assert!(steps.iter().all(|s| matches!(s, super::Step::Pattern(_))));
        assert_eq!(hidden(&built, &format!("<{value}>")), "<***>");
    }

    #[test]
    fn many_values_keep_every_value_masked() {
        let values: Vec<String> = (0..10_000).map(|n| format!("Vq{n:06}Hx{n:06}")).collect();
        let built = super::secret_values(std::iter::empty(), &values);
        let super::Values::Steps(steps) = &built else {
            panic!("the mask is not built");
        };
        assert!(steps.len() > 1, "{}", steps.len());
        let text: Vec<&str> = values.iter().map(String::as_str).collect();
        let out = hidden(&built, &text.join(" "));
        assert_eq!(out, vec!["***"; values.len()].join(" "));
    }

    // A value of `n` bytes cycled from `seed`.
    fn long(seed: &str, n: usize) -> String {
        seed.chars().cycle().take(n).collect()
    }

    #[test]
    fn large_values_keep_every_value_masked() {
        let (a, b) = (
            long("Mv6Ht2Wq8Pj4Xz1Kc9Rb5Ns3Ld7", 131_000),
            long("Gf3Yd8Sx1Tn6Ce4Bu9Ha2Ok7Ej5", 131_000),
        );
        let short = "Rk4Wm9Qs2Vx7Tz3Np";
        let vars = [("A_TOKEN", a.as_str()), ("B_SECRET", b.as_str())];
        let vars = [&vars[..], &[("GH_TOKEN", short)]].concat();
        let out = masked(&vars, &format!("x {a} y {b} z {short} w"));
        assert_eq!(out, "x *** y *** z *** w");
    }

    #[test]
    fn a_value_that_holds_another_is_hidden_whole() {
        let short = "Jt5Lr8Dw2Fy6Mb3Kq";
        let holder = format!(
            "{}{short}{}",
            long("Mv6Ht2Wq8Pj4Xz1Kc9Rb5Ns3Ld7", 70_000),
            long("Pb7Ns2Xq5Lw9Hd3", 61_000)
        );
        let other = long("Gf3Yd8Sx1Tn6Ce4Bu9Ha2Ok7Ej5", 131_000);
        let vars = [
            ("A_TOKEN", holder.as_str()),
            ("B_SECRET", other.as_str()),
            ("C_TOKEN", short),
        ];
        let out = masked(&vars, &format!("<{holder}> <{short}> <{other}>"));
        assert_eq!(out, "<***> <***> <***>");
    }

    /// Values that run into each other are hidden to the last character, whichever of
    /// them is taken first and whether the mask holds them or their sums.
    #[test]
    fn values_that_overlap_are_hidden_whole() {
        let long = format!("tail-9{}", "x".repeat(super::GROUP_BYTES));
        let laws: [(&[&str], &str); 7] = [
            // The end of the first is the front of the second, the longer one first or last.
            (
                &["made-up-tail-9", "tail-9-of-another"],
                "made-up-tail-9-of-another",
            ),
            (
                &["made-up-longer-tail-9", "tail-9-of-it"],
                "made-up-longer-tail-9-of-it",
            ),
            // Three in a chain, and one that runs into itself.
            (
                &["one-two-", "two-three-", "three-four"],
                "one-two-three-four",
            ),
            (&["ab-ab-ab-"], "ab-ab-ab-ab-ab-"),
            // One held inside the first, which starts another.
            (
                &["made-up-inner-9", "inner-9", "9-of-another"],
                "made-up-inner-9-of-another",
            ),
            // Characters of more than one byte.
            (
                &["made-up-\u{e4}\u{f6}", "\u{e4}\u{f6}-of-another"],
                "made-up-\u{e4}\u{f6}-of-another",
            ),
            // A value too long for a pattern, behind one of a pattern.
            (&["made-up-tail-9", &long], &format!("made-up-{long}")),
        ];
        for (given, text) in laws {
            let names: Vec<_> = (0..given.len()).map(|i| format!("V{i}_TOKEN")).collect();
            let vars = names.iter().map(String::as_str).zip(given.iter().copied());
            let vars: Vec<_> = vars.collect();
            let text = format!("before {text} behind");
            assert_eq!(masked(&vars, &text), "before *** behind", "{given:?}");
            if given.iter().any(|v| v.len() > super::GROUP_BYTES) {
                continue;
            }
            // Each of them once as a sum, beside the rest as they were given.
            for i in 0..given.len() {
                let sum = super::sums::line(&[given[i].to_string()], &[], &[7; 16]);
                let sums = super::sums::parse(&sum).unwrap();
                let rest = vars.iter().enumerate().filter(|(j, _)| *j != i);
                let rest = rest.map(|(_, (k, v))| (k.to_string(), v.to_string()));
                let mut seen = super::Trace::of(&text, 0);
                super::hide_in_turn(&secret_values(rest, &[]), Some(&sums), &mut seen, false);
                assert_eq!(
                    seen.into_text(),
                    "before *** behind",
                    "{given:?}, {i} as a sum"
                );
            }
        }
        // Two that only touch stay two.
        let two = [("A_TOKEN", "made-up-one"), ("B_TOKEN", "made-up-two")];
        assert_eq!(masked(&two, "made-up-onemade-up-two"), "******");
    }

    #[test]
    fn a_mask_that_cannot_be_built_answers_a_fixed_text() {
        let (one, two) = ("Wd3Nq8Lx5Hs2Tk9Bv", "Cy7Pm4Rz1Gf6Uj3Ae");
        let vars = [("A_TOKEN", one), ("B_SECRET", two)];
        let vars = vars.iter().map(|(n, v)| (n.to_string(), v.to_string()));
        let unbuilt = super::secret_values_by(vars, &[], &|_| None);
        let out = super::mask_with(&unbuilt, &format!("said {one} and {two}"));
        assert_eq!(out, "*** (the mask could not be built)");
    }

    #[test]
    fn each_key_of_a_list_setting_is_hidden_alone() {
        let (one, two) = (key(32), format!("{}x", key(32)));
        let vars = vec![("TEHAS_MCP_KEYS".to_string(), format!("{one}\t{two}\n"))];
        let values = secret_values(vars.into_iter(), &[]);
        assert_eq!(
            hidden(&values, &format!("a {two} b {one} c")),
            "a *** b *** c"
        );
        // Any other setting is one value: a word of it alone is no secret.
        let vars = vec![("SOME_TOKEN".to_string(), format!("{one} {two}"))];
        let values = secret_values(vars.into_iter(), &[]);
        assert_eq!(hidden(&values, &one), one);
    }

    #[test]
    fn a_value_given_as_a_sum_is_masked_bare() {
        // The process's own sums: no other test's text holds this value.
        let value = "Hq7vNc3Xs9Jd2Wr5Tb4L";
        let line = super::sums_line_of(&[format!(" {value} "), "short".to_string()], &[7; 16]);
        assert!(!line.contains(value));
        assert_eq!(line.split(' ').count(), 2);
        super::set_sums(&line).unwrap();
        assert_eq!(mask(&format!("said {value}\n")), "said ***\n");
        assert!(super::set_sums("not a line").is_err());
    }

    #[test]
    fn a_value_that_holds_a_format_character_is_hidden_as_the_mask_sees_it() {
        // A key pasted with a byte order mark, and one with a zero width
        // space inside: the mask strips both from the text it reads.
        let (lead, inside) = (
            "\u{feff}9f3a7c21b6e04d58a1c2",
            "Rk4Wm9Qs\u{200b}2Vx7Tz3Np5Lc",
        );
        let vars = [("API_SECRET", lead), ("GH_TOKEN", inside)];
        for value in [lead, inside] {
            let seen: String = value.chars().filter(|c| !super::is_format(*c)).collect();
            for text in [value, seen.as_str()] {
                assert_eq!(masked(&vars, &format!("got {text} end")), "got *** end");
            }
            let line = super::sums_line_of(&[value.to_string()], &[3; 16]);
            let sums = super::sums::parse(&line).expect("one value is taken");
            assert_eq!(
                super::hide_sums(&sums, &format!("got {seen} end"), false),
                "got *** end"
            );
        }
    }

    #[test]
    fn a_value_that_holds_a_format_character_is_summed_as_the_mask_sees_it() {
        let mut out = Vec::new();
        for value in [
            "\u{feff}9f3a7c21b6e04d58a1c2",
            "Rk4Wm9Qs\u{200b}2Vx7Tz3Np5Lc",
        ] {
            let line = super::sums_line_of(&[value.to_string()], &[9; 16]);
            let sums = super::sums::parse(&line).expect("one value is taken");
            let seen = super::without_format(value);
            out.push(super::hide_sums(&sums, &format!("got {seen} end"), false));
        }
        assert_eq!(out, ["got *** end"; 2]);
    }

    #[test]
    fn a_value_of_several_lines_is_hidden_whole() {
        let whole = "Zq9xLm2Pw8RtYb4K\nWn3Hd7Fs1Gc5Jv8T";
        let vars = [("A_SECRET", whole)];
        assert_eq!(masked(&vars, &format!("got {whole} end")), "got *** end");
        let sums = super::sums::parse(&super::sums_line_of(&[whole.to_string()], &[4; 16]))
            .expect("the value is taken");
        assert_eq!(
            super::hide_sums(&sums, &format!("got {whole} end"), false),
            "got *** end"
        );
    }

    // A key of the given type words and body lines, as a file holds it.
    fn armored(words: &str, body: &[&str]) -> String {
        format!(
            "-----BEGIN {words}-----\n{}\n-----END {words}-----",
            body.join("\n")
        )
    }

    // A key under a secret name and another key in the text: the first must
    // not hide the markers the shape rule opens the second by.
    fn rsa_keys() -> (String, String, [&'static str; 2]) {
        let held = armored(
            "RSA PRIVATE KEY",
            &[
                "MIIEowIBAAKCAQEAq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9",
                "Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1",
            ],
        );
        let body = [
            "MIIEpAIBAAKCAQEAzQ7xWn3Hd7Fs1Gc5Jv8TLm2P",
            "T8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8",
        ];
        (held, armored("RSA PRIVATE KEY", &body), body)
    }

    fn pgp_keys() -> (String, String, [&'static str; 2]) {
        let held = armored(
            "PGP PRIVATE KEY BLOCK",
            &[
                "",
                "lQOYBGVa7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1",
                "Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1Bn4Mq8We3R",
                "=Xy3Q",
            ],
        );
        let body = [
            "lQOYBGVb9Wn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9",
            "kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8Zq9xRt4Yb6Nm",
        ];
        let other = armored("PGP PRIVATE KEY BLOCK", &["", body[0], body[1], "=Pk7L"]);
        (held, other, body)
    }

    fn shows_none(out: &str, body: &[&str]) {
        for line in body {
            assert!(!out.contains(line), "{out}");
        }
    }

    // The console mask, with the key held as a value and with it unset.
    fn the_console_mask_finds_another_key(
        name: &str,
        (held, other, body): (String, String, [&str; 2]),
    ) {
        let text = format!("log: {other}\nafter");
        let alone = masked(&[], &text);
        let with = masked(&[(name, &held)], &text);
        shows_none(&alone, &body);
        shows_none(&with, &body);
        assert_eq!(with, alone);
    }

    // The MCP server's mask: the sums, as mask_with runs them.
    fn the_sums_mask_finds_another_key((held, other, body): (String, String, [&str; 2])) {
        let text = format!("log: {other}\nafter");
        let line = super::sums_line_of(&[held], &[6; 16]);
        let out = sums_masked(&line, &text);
        shows_none(&out, &body);
        assert_eq!(out, masked(&[], &text));
    }

    #[test]
    fn a_pem_key_under_a_secret_name_leaves_another_key_to_the_shape_rule() {
        let keys = rsa_keys();
        let text = format!("log: {}\nafter", keys.1);
        assert_eq!(
            masked(&[("DEPLOY_KEY", &keys.0)], &text),
            "log: -----BEGIN RSA PRIVATE KEY-----***\nafter"
        );
        the_console_mask_finds_another_key("DEPLOY_KEY", keys);
    }

    #[test]
    fn a_pem_key_given_as_sums_leaves_another_key_to_the_shape_rule() {
        the_sums_mask_finds_another_key(rsa_keys());
    }

    #[test]
    fn a_pgp_key_under_a_secret_name_leaves_another_key_to_the_shape_rule() {
        the_console_mask_finds_another_key("SIGNING_KEY", pgp_keys());
    }

    #[test]
    fn a_literal_key_pasted_with_a_byte_order_mark_is_hidden() {
        let value = "Zt5Qp8Wm2Lx7Rk4NdF3H";
        let text = models_with(&format!("{{\"p\": {{\"apiKey\": \"\\ufeff{value}\"}}}}"));
        let models = model_key_values(&text);
        let values = secret_values(std::iter::empty(), &models);
        let sums = super::sums::parse(&super::sums_line_of(&models, &[8; 16]))
            .expect("one value is taken");
        let mut out = Vec::new();
        for shown in [format!("\u{feff}{value}"), value.to_string()] {
            let said = format!("got {shown} end");
            out.push(super::mask_with(&values, &said));
            let seen: String = said.chars().filter(|c| !super::is_format(*c)).collect();
            out.push(super::hide_sums(&sums, &seen, false));
        }
        assert_eq!(out, ["got *** end"; 4]);
    }

    #[test]
    fn a_pgp_key_given_as_sums_leaves_another_key_to_the_shape_rule() {
        the_sums_mask_finds_another_key(pgp_keys());
    }

    // The first body line of every unencrypted ed25519 key in OpenSSH format.
    const OPENSSH_FIRST: &str =
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW";

    // An OpenSSH key held under a secret name, and the body of another.
    fn openssh_keys() -> (String, [&'static str; 4]) {
        let held = armored(
            "OPENSSH PRIVATE KEY",
            &[
                OPENSSH_FIRST,
                "QyNTUxOQAAACBq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5AAAAJhLm2Pw8",
                "Rt9xZq4KbYWn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8Zq9",
                "AAAEDq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5==",
            ],
        );
        let body = [
            OPENSSH_FIRST,
            "QyNTUxOQAAACDzQ7xWn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1AAAAJhXs4Kd7",
            "Wq2Lm9Pb7Ns2Xq5Lw9Hd3Mv6Ht2Wq8Pj4Xz1Kc9Rb5Ns3Ld7Gf3Yd8Sx1Tn6Ce4Bu9Ha2",
            "AAAEDzQ7xWn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1==",
        ];
        (held, body)
    }

    // The other key printed with its newlines removed, `gap` between its
    // header and its body.
    fn openssh_on_one_line(body: &[&str], gap: &str) -> String {
        format!(
            "log: -----BEGIN OPENSSH PRIVATE KEY-----{gap}{}-----END OPENSSH PRIVATE KEY----- after",
            body.concat()
        )
    }

    const OPENSSH_HIDDEN: &str = "log: -----BEGIN OPENSSH PRIVATE KEY-----*** after";

    // The MCP server's mask of a text: the mask with the values given as
    // sums.
    fn sums_masked(line: &str, text: &str) -> String {
        let sums = super::sums::parse(line).expect("the values are taken");
        super::mask_by(&no_values_at_all(), Some(&sums), text, false)
    }

    fn no_values_at_all() -> super::Values {
        super::Values::Steps(Vec::new())
    }

    #[test]
    fn a_key_under_a_secret_name_leaves_another_key_on_one_line_to_the_shape_rule() {
        let (held, body) = openssh_keys();
        let out = masked(&[("DEPLOY_KEY", &held)], &openssh_on_one_line(&body, ""));
        shows_none(&out, &body);
        assert_eq!(out, OPENSSH_HIDDEN);
    }

    #[test]
    fn a_key_given_as_sums_leaves_another_key_on_one_line_to_the_shape_rule() {
        let (held, body) = openssh_keys();
        let line = super::sums_line_of(&[held], &[6; 16]);
        let out = sums_masked(&line, &openssh_on_one_line(&body, ""));
        shows_none(&out, &body);
        assert_eq!(out, OPENSSH_HIDDEN);
    }

    #[test]
    fn a_format_character_between_the_header_and_body_of_another_key_hides_nothing() {
        let (held, body) = openssh_keys();
        let text = openssh_on_one_line(&body, "\u{200b}");
        let line = super::sums_line_of(std::slice::from_ref(&held), &[6; 16]);
        let out = [
            masked(&[("DEPLOY_KEY", &held)], &text),
            sums_masked(&line, &text),
        ];
        for o in &out {
            shows_none(o, &body);
        }
        assert_eq!(out, [OPENSSH_HIDDEN; 2]);
    }

    #[test]
    fn a_key_in_a_list_setting_leaves_another_key_to_the_shape_rule() {
        let (held, other, body) = rsa_keys();
        let text = format!("log: {other}\nafter");
        let vars = [("DEPLOY_KEYS".to_string(), held.clone())];
        let list = super::secret_list(vars.into_iter(), &[]);
        let line = super::sums::line(&list.whole, &list.lines, &[6; 16]);
        let out = [
            masked(&[("DEPLOY_KEYS", &held)], &text),
            sums_masked(&line, &text),
        ];
        for o in &out {
            shows_none(o, &body);
        }
        assert_eq!(out, ["log: -----BEGIN RSA PRIVATE KEY-----***\nafter"; 2]);
    }

    #[test]
    fn a_short_value_beside_many_long_ones_stays_masked() {
        let short = key(20);
        let mut values: Vec<String> = (0..511)
            .map(|n| format!("{n:04}{}", "Tq8Rv3Lz6Hn1".repeat(417)))
            .collect();
        values.push(short.clone());
        let line = super::sums_line_of(&values, &[5; 16]);
        let sums = super::sums::parse(&line).expect("512 values are taken");
        assert_eq!(
            super::hide_sums(&sums, &format!("<{short}>"), false),
            "<***>"
        );
        assert_eq!(
            super::hide_sums(&sums, &format!("<{}>", values[0]), false),
            "<***>"
        );
    }

    // models.json of the host that runs this test would join the mask too, so
    // a rule of it is tested on the text of a file.
    fn models_with(providers: &str) -> String {
        format!("{{\"providers\": {providers}}}")
    }

    // The keys this mask hides, built here and not written out: a literal of
    // one would name the very words it must leave alone.
    fn key(n: usize) -> String {
        "wY3tKp9mRx7Lq2Zb8Nd4Fc5Vg1"
            .chars()
            .cycle()
            .take(n)
            .collect()
    }

    fn write_models(home: &Path, text: &str) {
        let file = models_of_home(home);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
    }

    #[test]
    fn a_literal_key_of_the_host_file_is_a_value_the_mask_hides() {
        let home = TestDir::new("host");
        std::fs::create_dir_all(models_of_home(&home).parent().unwrap()).unwrap();
        let (main, backup, kept) = (key(13), key(14), key(15));
        std::fs::write(
            models_of_home(&home),
            models_with(&format!(
                "{{\"main\": {{\"apiKey\": \"{main}\", \"backupApiKey\": \"{backup}\"}}, \"fleet\": {{\"apiKey\": \"{kept}\"}}}}"
            )),
        )
        .unwrap();
        let read = read_models_of_home(&home).expect("the file of the host is read");
        let values = model_key_values(&read);
        let pattern = secret_values(std::iter::empty(), &values);
        assert_eq!(
            hidden(&pattern, &format!("printed: {main} {backup} {kept}")),
            "printed: *** *** ***"
        );
        // No file at all is no error, and hides nothing beyond the environment.
        let _ = std::fs::remove_dir_all(&home);
        assert!(read_models_of_home(&home).is_none());
        assert!(model_key_values(&read_models_of_home(&home).unwrap_or_default()).is_empty());
    }

    #[test]
    fn a_file_that_is_no_file_a_link_or_over_the_bound_is_read_as_none() {
        // The failure of the read is none, and none is "nothing to add":
        // what the mask hides does not depend on the file being good.
        let home = TestDir::new("mask-refused");
        assert!(read_models_of_home(&home).is_none());
        write_models(&home, "not json at all");
        assert_eq!(
            read_models_of_home(&home).as_deref(),
            Some("not json at all")
        );
        assert!(model_key_values(&read_models_of_home(&home).unwrap()).is_empty());
        // A link: the mask reads no file through one, whatever it holds. The
        // name of the host's file is taken from HOME, so the link sits where
        // the file would, and holds the keys of the host it points at.
        let models = models_of_home(&home);
        std::fs::remove_file(&models).unwrap();
        let real = home.join("real.json");
        std::fs::write(
            &real,
            models_with(&format!("{{\"main\": {{\"apiKey\": \"{}\"}}}}", key(12))),
        )
        .unwrap();
        std::os::unix::fs::symlink(&real, &models).unwrap();
        assert!(read_models_of_home(&home).is_none());
        assert!(model_key_values(&read_models_of_home(&home).unwrap_or_default()).is_empty());
        // The directory in its place, and a file over the bound.
        std::fs::remove_file(&models).unwrap();
        std::fs::create_dir(&models).unwrap();
        assert!(read_models_of_home(&home).is_none());
        std::fs::remove_dir(&models).unwrap();
        let f = std::fs::File::create(&models).unwrap();
        f.set_len(MODELS_BYTES + 1).unwrap();
        drop(f);
        assert!(read_models_of_home(&home).is_none());
        // Bytes that are not text are no file, and not a mask that hides less.
        std::fs::write(&models, [0xff, 0xfe]).unwrap();
        assert!(read_models_of_home(&home).is_none());
    }

    #[test]
    fn text_that_is_no_file_adds_nothing() {
        // The reading of the host's file takes what it holds and nothing else:
        // no file at all is empty text, and that is no error.
        assert!(model_key_values("").is_empty());
        assert!(model_key_values("   ").is_empty());
    }

    #[test]
    fn a_literal_key_of_models_json_is_kept() {
        // A reference and a short value join nothing, whatever provider they
        // are in; the other cases here cover them.
        let (main, backup, spare) = (key(12), key(13), key(14));
        let text = models_with(&format!(
            r#"{{"main": {{"apiKey": "{main}", "backupApiKey": "{backup}"}},
                 "other": {{"apiKey": "{spare}", "backupApiKey": "$TEHAS_MODEL_KEY_FLEET"}},
                 "spare": {{"apiKey": "unused"}}}}"#
        ));
        let values = model_key_values(&text);
        assert_eq!(values, [main.clone(), backup.clone(), spare.clone()]);
        let values = secret_values(std::iter::empty(), &values);
        assert_eq!(
            hidden(
                &values,
                &format!("got {main} and {backup} and {spare} back")
            ),
            "got *** and *** and *** back"
        );
    }

    #[test]
    fn a_reference_a_short_value_and_a_file_that_is_not_json_add_nothing() {
        // A value that starts with $ names a variable: its value is in the
        // environment, which the mask already reads.
        let text = models_with(r#"{"main": {"apiKey": "$TEHAS_MODEL_KEY_MAIN"}}"#);
        assert!(model_key_values(&text).is_empty());
        // A shorter value would mask ordinary words: 7 characters are kept
        // out, as for the environment.
        let text = models_with(&format!(
            "{{\"main\": {{\"apiKey\": \"{}\", \"backupApiKey\": \"{}\"}}}}",
            key(7),
            key(8)
        ));
        assert_eq!(model_key_values(&text), [key(8)]);
        // The same key written for two providers is kept once by the pattern,
        // and one that only differs in white space is the same value as its
        // neighbour.
        let text = models_with(&format!(
            "{{\"a\": {{\"apiKey\": \"{same}\"}}, \"b\": {{\"backupApiKey\": \" {same} \"}}}}",
            same = key(9)
        ));
        assert_eq!(model_key_values(&text), [key(9), key(9)]);
        let pattern = secret_values(std::iter::empty(), &model_key_values(&text));
        assert_eq!(hidden(&pattern, &key(9)), "***");
        // A value padded with white space is the key it holds, and a `$` that
        // the padding hides is still a reference: it joins nothing.
        let padded = models_with(&format!(
            "{{\"a\": {{\"apiKey\": \" {padded} \"}}}}",
            padded = key(9)
        ));
        assert_eq!(model_key_values(&padded), [key(9)]);
        let reference = models_with("{\"a\": {\"apiKey\": \" $TEHAS_MODEL_KEY_MAIN \"}}");
        assert!(model_key_values(&reference).is_empty());
        // One that holds a line the mask of a log read line by line could
        // never match.
        assert!(model_key_values(&models_with(&format!(
            "{{\"a\": {{\"apiKey\": \"{}\\n{}\"}}}}",
            key(9),
            key(9)
        )))
        .is_empty());
        // One that holds a character the mask strips first is kept without it.
        assert_eq!(
            model_key_values(&models_with(&format!(
                "{{\"a\": {{\"apiKey\": \"{}\\u200b{}\"}}}}",
                key(9),
                key(9)
            ))),
            [format!("{}{}", key(9), key(9))]
        );
        assert!(model_key_values("not json at all").is_empty());
        // Providers are not an object, and there is no providers at all.
        assert!(model_key_values(r#"{"providers": []}"#).is_empty());
        assert!(model_key_values(r#"{"providers": null}"#).is_empty());
        assert!(model_key_values(r#"{"models": []}"#).is_empty());
        // A provider that is not an object holds no keys for anybody.
        assert!(model_key_values(r#"{"providers":{"main":[]}}"#).is_empty());
        assert!(model_key_values(r#"{"providers":{"main":"x"}}"#).is_empty());
        // A key that is not a string, for either of the two names, and a
        // provider that has no keys.
        let text = models_with(r#"{"main": {"apiKey": 7}, "other": {}}"#);
        assert!(model_key_values(&text).is_empty());
        let text = models_with(r#"{"main": {"backupApiKey": ["a"]}}"#);
        assert!(model_key_values(&text).is_empty());
        // White space that would bring a value under the shortest secret.
        let text = models_with(&format!("{{\"a\": {{\"apiKey\": \"   {}   \"}}}}", key(7)));
        assert!(model_key_values(&text).is_empty());
        // A long list of providers gives the mask at most MOST_KEYS values.
        let many: Vec<String> = (0..(super::MOST_KEYS + 20))
            .map(|n| {
                // Each key of each provider is its own word, so no two of
                // them are the same value.
                let seed: String = format!("p{n}QxW")
                    .chars()
                    .filter(|c| c.is_alphabetic())
                    .collect();
                let seed: String = seed
                    .chars()
                    .flat_map(|c| [c, c.to_ascii_lowercase()])
                    .collect();
                format!(
                    "\"p{n}\": {{\"apiKey\": \"{}\"}}",
                    seed.chars().cycle().take(12).collect::<String>()
                )
            })
            .collect();
        let text = models_with(&format!("{{{}}}", many.join(",")));
        assert_eq!(model_key_values(&text).len(), super::MOST_KEYS);
        // The whole of a pattern is built from what the file holds, so the cap
        // is what keeps the first mask() of a process cheap.
        let values = model_key_values(&text);
        assert_eq!(
            hidden(&secret_values(std::iter::empty(), &values), &values[0]),
            "***"
        );
    }

    #[test]
    fn the_longer_of_two_keys_of_models_json_is_masked_whole() {
        let short = key(8);
        let long = key(10);
        let text = models_with(&format!(
            r#"{{"a": {{"apiKey": "{short}"}}, "b": {{"backupApiKey": "{long}"}}}}"#
        ));
        let values = secret_values(std::iter::empty(), &model_key_values(&text));
        assert_eq!(hidden(&values, &long), "***");
    }

    #[test]
    fn leaves_prose_and_counts_alone() {
        for s in [
            "max_tokens: 4096",
            r#"{"totalTokens": 120, "input_tokens": 7}"#,
            "the bearer of bad news",
            "laughs_at_everything_and_nothing",
            "a token is a word, a secret is kept",
            "the password field is empty",
            "http://host:8080/path@v1",
        ] {
            assert_eq!(mask(s), s);
        }
    }

    #[test]
    fn leaves_ordinary_text_untouched() {
        let plain = "no secrets here, just a postgres://user@host:5432/db url";
        assert_eq!(mask(plain), plain);
    }

    #[test]
    fn masks_private_network_addresses() {
        assert_eq!(
            mask(&format!("models {} ok", ip([10, 1, 2, 3]))),
            "models [private address] ok"
        );
        assert_eq!(
            mask(&format!("{}:8086", ip([192, 168, 1, 10]))),
            "[private address]:8086"
        );
        assert_eq!(
            mask(&format!("at {}.", ip([172, 16, 0, 5]))),
            "at [private address]."
        );
        assert_eq!(mask(&ip([172, 31, 255, 1])), "[private address]");
        assert_eq!(
            mask(&format!("host_{}", ip([100, 100, 2, 3]))),
            "host_[private address]"
        );
        assert_eq!(mask(&ip([169, 254, 1, 1])), "[private address]");
        assert_eq!(
            mask(&format!(
                "{}:8086",
                ["node", "tail1234", "ts", "net"].join(".")
            )),
            "[private name]:8086"
        );
    }

    #[test]
    fn masks_unique_local_ipv6_addresses() {
        let address = ["fd7a", "115c", "a1e0", "", "1"].join(":");
        assert_eq!(
            mask(&format!("at [{address}]:80")),
            "at [[private address]]:80"
        );
        assert_eq!(mask(&address.to_uppercase()), "[private address]");
        // Not the end of a longer run of hexadecimal, and not a time.
        for s in [
            format!("0{address}"),
            format!("a:{address}"),
            ["fd12", "30"].join(":"),
        ] {
            assert_eq!(mask(&s), s);
        }
    }

    #[test]
    fn an_address_beside_another_or_inside_a_number_is_judged_alone() {
        let (a, b) = (ip([10, 0, 0, 1]), ip([10, 0, 0, 2]));
        assert_eq!(
            mask(&format!("{a} {b}")),
            "[private address] [private address]"
        );
        assert_eq!(
            mask(&format!("{a}:{b}")),
            "[private address]:[private address]"
        );
        for s in [format!("1.{a}"), format!("5{a}"), format!(".{a}")] {
            assert_eq!(mask(&s), s);
        }
        assert_eq!(mask(&format!("{a}.{b}")), format!("[private address].{b}"));
        assert_eq!(mask(&format!("ä{a}ä")), "ä[private address]ä");
    }

    #[test]
    fn masks_every_address_on_a_line() {
        let line = format!(
            "{} then {},{}",
            ip([10, 0, 0, 1]),
            ip([10, 0, 0, 2]),
            ip([192, 168, 0, 3])
        );
        assert_eq!(
            mask(&line),
            "[private address] then [private address],[private address]"
        );
    }

    #[test]
    fn leaves_public_and_documentation_addresses_and_versions_alone() {
        for s in [
            "192.0.2.7",
            "8.8.8.8",
            "172.32.0.1",
            "100.128.0.1",
            "version 1.10.2.3",
            "210.1.2.3",
            "127.0.0.1",
        ] {
            assert_eq!(mask(s), s);
        }
        // An address that runs on into more digits is a longer number.
        let long = format!("{}456", ip([10, 1, 2, 3]));
        assert_eq!(mask(&long), long);
    }
}

#[cfg(test)]
mod private_tests {
    use super::{hide, private_names};

    fn names(given: &[&str]) -> Vec<String> {
        given.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_name_the_host_knows_is_masked_wherever_it_is() {
        let known = private_names(&names(&["models.lan", "bot@example.com"])).unwrap();
        assert_eq!(
            hide(
                known.as_ref(),
                "curl http://models.lan:8086/v1 by bot@example.com."
            ),
            "curl http://[private name]:8086/v1 by [private name]."
        );
    }

    #[test]
    fn a_name_is_masked_in_any_case_and_as_text_not_a_pattern() {
        let known = private_names(&names(&["a.b-c"])).unwrap();
        assert_eq!(hide(known.as_ref(), "A.B-C axb-c"), "[private name] axb-c");
    }

    #[test]
    fn the_longer_of_two_names_is_masked_whole() {
        let known = private_names(&names(&["gpu1", "gpu1.lan"])).unwrap();
        assert_eq!(hide(known.as_ref(), "at gpu1.lan"), "at [private name]");
    }

    #[test]
    fn short_and_empty_names_are_left_out() {
        assert!(private_names(&names(&["", "abc", "  "])).unwrap().is_none());
        let known = private_names(&names(&["abc", "host1"])).unwrap();
        assert_eq!(hide(known.as_ref(), "abc host1"), "abc [private name]");
    }

    #[test]
    fn a_name_in_the_mask_s_own_words_is_left_out() {
        let known = private_names(&names(&["private", "name"])).unwrap();
        assert!(known.is_none());
    }

    #[test]
    fn without_names_nothing_changes() {
        assert_eq!(hide(None, "models.lan"), "models.lan");
    }

    #[test]
    fn a_bot_email_the_setup_writes_is_left_out_and_refuses_nothing() {
        let bot = "42+dana[bot]@users.noreply.github.com";
        let known = private_names(&names(&[bot])).expect("the bot email of the setup is no stop");
        assert!(known.is_none(), "the bot email stands as a masked name");
        assert_eq!(
            hide(known.as_ref(), &format!("commit by {bot}")),
            format!("commit by {bot}")
        );
    }

    #[test]
    fn a_bot_email_beside_a_host_name_leaves_the_host_masked() {
        let bot = "42+dana[bot]@users.noreply.github.com";
        let known = private_names(&names(&["host1", bot])).expect("the bot email is no stop");
        assert_eq!(
            hide(known.as_ref(), &format!("on host1, commit by {bot}")),
            format!("on [private name], commit by {bot}")
        );
    }

    #[test]
    fn a_name_that_is_a_piece_of_a_marker_is_left_out_not_a_stop() {
        let known = private_names(&names(&["open", "info", "block", "host1"]))
            .expect("a piece of a marker as a host name is no stop");
        assert_eq!(
            hide(
                known.as_ref(),
                "the model host open, info and block on host1"
            ),
            "the model host open, info and block on [private name]"
        );
    }
}

#[cfg(test)]
mod host_name_tests {
    use super::{names_of, url_host};
    use crate::models::ModelFile;

    #[test]
    fn a_host_name_is_the_host_of_a_url_of_any_shape() {
        for (url, host) in [
            ("http://models.lan:8086/v1", "models.lan"),
            ("https://user:pw@models.lan/v1", "models.lan"),
            ("http://[::1]:8080/v1", "::1"),
            ("http://[2001:db8::1]/v1", "2001:db8::1"),
            ("models.lan:8086", "models.lan"),
            ("https://a@b@models.lan:1/", "models.lan"),
            ("", ""),
        ] {
            assert_eq!(url_host(url), host, "{url}");
        }
    }

    #[test]
    fn every_line_of_an_endpoint_is_a_name() {
        let file = ModelFile {
            json: serde_json::json!({"providers": {
                "p": {"baseUrl": "http://one.lan/v1\n\thttp://two.lan/v1 "}}}),
        };
        let used = [("p".to_string(), "a".to_string())];
        assert_eq!(names_of("", &file, &used, ""), ["one.lan", "two.lan"]);
    }

    #[test]
    fn the_names_are_those_of_four_characters_or_more_in_order() {
        let file = ModelFile {
            json: serde_json::json!({"providers": {
                "p": {"baseUrl": "http://models.lan:1/v1", "backupBaseUrl": "http://[2001:db8::1]/v1"},
                "q": {"baseUrl": "http://abc/v1"},
                "r": {"baseUrl": "http://unused.lan/v1"}}}),
        };
        let used = [
            ("p".to_string(), "a".to_string()),
            ("p".to_string(), "b".to_string()),
            ("q".to_string(), "c".to_string()),
        ];
        assert_eq!(
            names_of("gpu1:192.0.2.9:x,ab,,solo", &file, &used, "bot@example.com"),
            [
                "gpu1",
                "192.0.2.9:x",
                "solo",
                "models.lan",
                "2001:db8::1",
                "models.lan",
                "2001:db8::1",
                "bot@example.com"
            ]
        );
        // Docker's other two forms of a pair give the same two names.
        assert_eq!(
            names_of("gpu2=192.0.2.7,gpu3:[2001:db8::3]", &file, &[], ""),
            ["gpu2", "192.0.2.7", "gpu3", "2001:db8::3"]
        );
    }
}
