//! A text of a run made one line or one word, for a record, a page or a
//! database, with nothing of a secret left in it. The order is one: find the
//! values in the text as it came, hide them, make the text one line, mask that
//! line as [`mask`] does, filter it, and cut it. A program that filters or
//! cuts first gives the mask a text it cannot read any more.
//!
//! The mask holds a value with the line ends the environment gave it, and the
//! text may show it with others: with returns, or escaped inside a JSON text up
//! to twice. So the text is read in each such form. No form is chosen: each
//! is searched whole, on the text as it came, and what any of them finds is
//! hidden at its place in the text. One form's find cannot take another's
//! away.
//!
//! The masks of a line run after that, and a value hidden first can take away
//! what one of them knows its own find by. So they also run on the line with
//! nothing hidden before them, and a word shown more often than there is
//! hidden too. What they hide of that line stays hidden at its place, a sign
//! as well as a word.
//!
//! The mask also holds a value of several lines in other forms than it was
//! given in. What only such a form finds is hidden beside all that, at its
//! place in the text and at the end, so it takes nothing from any of these
//! passes.
//!
//! A program that shows the line leaves some characters of it out, such as a
//! line separator. All of the above reads a text as it came and as each such
//! program shows it. What any of these readings hides is hidden, at its place.
//!
//! Behind all this the text is read once more for values with the escapes of a JSON text,
//! as [`escapes`] reads them. A line with one that is not hidden at its place is left out.
//!
//! The text read is bounded, and so are the forms, so a text costs what its
//! size at most allows, whatever stands in it.

use super::{
    apart, entry_spans, escapes, in_order, is_format, sums::Sums, trace::Trace, traced, Values,
    ENV_SECRETS, SUMS, UNBUILT,
};
use crate::grammar::APPROVAL_HOWS;
use crate::outcome::STATUSES;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The word kept for a name the mask hid whole, as a setting that is not said
/// is "[withheld]". So a step or a failure whose name is hidden is still one.
pub const WITHHELD: &str = "withheld";

/// The words of a run the factory's programs decide by or name themselves and
/// that no list of the core holds: the other ways a run starts, caps, kinds of
/// failure and steps. The runner's own words are an open set; one that is not
/// here goes through the mask, which leaves a plain word as it is.
const OTHER_WORDS: [&str; 34] = [
    "hand",
    "refine",
    "cap",
    "provider",
    "provider-outage",
    "verify-failed",
    "step-failed",
    "child-timeout",
    "awaiting-human-merge",
    "lens-fix-reposition",
    "round-cap",
    "process-limit",
    "container-killed",
    "wall-clock",
    "stall",
    "disk",
    "runner-never-started",
    "signal",
    "deadline",
    "turns",
    "quiet",
    "no-spec",
    "setup",
    "red-test-gap",
    "specify",
    "explore",
    "develop",
    "build",
    "verify",
    "review",
    "commit-pr",
    "ready",
    "ci",
    "driver",
];

/// Whether a word is one the factory publishes, or two of them as a cap names
/// its step. It is no secret and is compared, so it stands also when the mask
/// cannot be built.
pub(super) fn published(s: &str) -> bool {
    s.split(':')
        .all(|w| STATUSES.contains(&w) || APPROVAL_HOWS.contains(&w) || OTHER_WORDS.contains(&w))
}

/// The values a program hides, and the longest of them in bytes: as it was
/// given, and in any form.
#[derive(Clone, Copy)]
struct Held<'a> {
    values: &'a Values,
    sums: Option<&'a Sums>,
    given: usize,
    longest: usize,
}

fn held() -> Held<'static> {
    let sums = SUMS.get();
    Held {
        values: &ENV_SECRETS.whole,
        sums,
        given: ENV_SECRETS.given.max(sums.map_or(0, Sums::longest_given)),
        longest: ENV_SECRETS.longest.max(sums.map_or(0, Sums::longest)),
    }
}

/// A text as one masked line of about `most` characters, which the caller
/// filters and cuts: enough of the text is read for them.
pub fn one_line(text: &str, most: usize) -> String {
    masked_by(held(), text, most)
}

/// The whole of a text as one line, as the masks leave it by what stands there. None
/// where it holds a value with escapes that they do not hide.
pub(super) fn one_line_as_it_stands(text: &str) -> Option<String> {
    let line = line_by(held(), text, usize::MAX, ONE_LINE);
    escaped(held(), text, &line, ONE_LINE.left_out)
        .is_empty()
        .then_some(line.text)
}

/// The same for a program with masks of its own: `masks` hides on a line all
/// that they hide, [`MaskedLine::mask`] among them. Nothing is shown at a place
/// that `masks` alone hide.
pub fn one_line_by(text: &str, most: usize, masks: &dyn Fn(&mut MaskedLine)) -> String {
    by_masks(held(), text, most, masks)
}

fn by_masks(held: Held, text: &str, most: usize, masks: &dyn Fn(&mut MaskedLine)) -> String {
    let line = by_masks_as_it_stands(held, text, most, masks);
    line_read(held, text, line, ONE_LINE.left_out)
}

fn by_masks_as_it_stands(
    held: Held,
    text: &str,
    most: usize,
    masks: &dyn Fn(&mut MaskedLine),
) -> Line {
    let way = Way {
        read: &|c| Some(spaced(c)),
        left_out: ONE_LINE.left_out,
    };
    hidden_by(held, text, most, &way, &|trace| {
        let mut line = MaskedLine { held, trace };
        masks(&mut line);
        line.trace
    })
}

/// A line on its way through the masks of a program. It keeps the places that
/// each of them hid.
pub struct MaskedLine<'a> {
    held: Held<'a>,
    trace: Trace,
}

impl MaskedLine<'_> {
    /// A line as it came.
    #[cfg(any(test, feature = "testing"))]
    pub fn of(line: &str) -> MaskedLine<'static> {
        MaskedLine {
            held: held(),
            trace: Trace::of(line, 0),
        }
    }

    /// The line as the masks left it so far.
    pub fn text(&self) -> &str {
        self.trace.text()
    }

    /// Hides each stretch of the line behind the name beside it. They are in
    /// order and apart.
    pub fn hide(&mut self, places: &[(Range<usize>, &str)]) {
        self.trace.replace(places);
    }

    /// Hides what [`super::mask`] hides on a line, without the characters that
    /// it does not read.
    pub fn mask(&mut self) {
        let chars = self.text().char_indices();
        let unread = chars.filter(|(_, c)| is_format(*c));
        let unread = unread.map(|(at, c)| at..at + c.len_utf8()).collect();
        self.trace.leave_out(unread);
        self.trace = masked_line(self.held, &self.trace);
    }
}

/// The first `most` characters of a text of several lines, masked the same way,
/// with the line ends it came with.
///
/// Of a long run without white space that passes what is read, the start is
/// shown, as its cut end stands `most` characters or more behind the last one
/// shown. A part of a value can stand at that end, so this is safe only while no
/// value, however it is escaped, is longer than `most`. Where the longest value
/// known is, the run is left out whole.
pub fn text(text: &str, most: usize) -> String {
    text_by(held(), text, most)
}

/// The same, and beside it the text with no line left out for a value with escapes: by
/// that one a caller that cuts once more knows where its cut falls.
pub(crate) fn text_to_cut(text: &str, most: usize) -> (String, String) {
    text_both(held(), text, most)
}

fn text_by(held: Held, text: &str, most: usize) -> String {
    text_both(held, text, most).0
}

fn text_both(held: Held, text: &str, most: usize) -> (String, String) {
    let masked = |text| line_by(held, text, most, LINES);
    let mut out = masked(text);
    let keep = room(most);
    let fits = held.longest.saturating_mul(STRETCH) <= most;
    if fits && text.len() > keep && out.text.chars().nth(most).is_none() {
        // The bound fell into a long run without white space, which was left
        // out whole. Its start is shown when its end, where half a secret may
        // stand, is as far behind what is shown as that is long.
        let all = masked(&text[..text.floor_char_boundary(keep)]);
        let stays = |c: &char| !LINES.left_out.iter().any(|out| out(*c));
        if all
            .text
            .chars()
            .skip(most)
            .filter(stays)
            .nth(most)
            .is_some()
        {
            out = all;
        }
    }
    let found = escaped(held, text, &out, LINES.left_out);
    let as_many = escapes::ends(&text[..out.end]) == escapes::ends(&out.text);
    // Cut before a line is left out, so no text behind the cut takes its room.
    let cut: String = out.text.chars().take(most).collect();
    let out = escapes::without(&found, as_many, cut.clone());
    (out.chars().take(most).collect(), cut)
}

/// Whether a program that shows a masked text leaves the character out.
type LeftOut = fn(char) -> bool;

/// How a character is written, as one line has it or as it came, and what the
/// programs that show the text leave out of it: one list for each program that
/// leaves out more.
#[derive(Clone, Copy)]
struct Show {
    show: fn(char) -> char,
    left_out: &'static [LeftOut],
}

const LINES: Show = Show {
    show: |c| c,
    left_out: &[crate::text::hidden, |c| c == '\r' || crate::text::hidden(c)],
};

fn spaced(c: char) -> char {
    if c.is_control() {
        ' '
    } else {
        c
    }
}

/// A control character is a space here, which stays.
const ONE_LINE: Show = Show {
    show: spaced,
    left_out: &[|c| crate::text::hidden(spaced(c))],
};

/// A line of which a word is filtered. That takes out the spaces too, so what
/// is left out goes by the characters as they came.
const WORD: Show = Show {
    left_out: LINES.left_out,
    ..ONE_LINE
};

/// How the masks read a text: each character as they are given it, if they
/// are, and what is left out later.
struct Way<'a> {
    read: &'a dyn Fn(char) -> Option<char>,
    left_out: &'static [LeftOut],
}

impl Way<'_> {
    /// What each later reading of the text leaves out: none for a text that
    /// the masks were given as it will be shown.
    fn later(&self, text: &str) -> impl Iterator<Item = LeftOut> + '_ {
        let mut there = vec![false; self.left_out.len()];
        for c in text.chars() {
            let first = self.left_out.iter().position(|out| out(c));
            if let Some(n) = first.filter(|_| (self.read)(c).is_some()) {
                there[n] = true;
            }
        }
        let all = self.left_out.iter().zip(there);
        all.filter(|(_, there)| *there).map(|(out, _)| *out)
    }
}

/// A name or another word of a run: masked, filtered by `keep` and cut at
/// `most` characters. None when it has no character `keep` takes, and
/// [`WITHHELD`] when the mask left none, or could not be built.
pub fn word(text: &str, keep: fn(char) -> bool, most: usize) -> Option<String> {
    word_by(held(), text, keep, most)
}

fn masked_by(held: Held, text: &str, most: usize) -> String {
    let line = line_by(held, text, most, ONE_LINE);
    line_read(held, text, line, ONE_LINE.left_out)
}

/// One line, so a value with escapes that is not hidden at its place leaves none of it.
fn line_read(held: Held, text: &str, line: Line, left_out: &[LeftOut]) -> String {
    if escaped(held, text, &line, left_out).is_empty() {
        line.text
    } else {
        "***".to_string()
    }
}

/// The lines of `text` that hold a value with escapes, start in what `line` was made of,
/// and are not all hidden there at their places. A value is looked for in the text as it
/// came and without each of `left_out`: a character that is left out later can part it.
fn escaped(held: Held, text: &str, line: &Line, left_out: &[LeftOut]) -> Vec<Range<usize>> {
    // One that starts in what is kept is read whole.
    let read = held.longest.saturating_mul(escapes::ESCAPED) + 64;
    let text = &text[..text.floor_char_boundary(line.end.saturating_add(read))];
    let lines = |text: &str, end: usize, hidden: Vec<Range<usize>>| {
        #[cfg(test)]
        tests::passed(text.len());
        // Two that touch are one place: nothing between them is shown.
        let hidden = in_order(hidden);
        escapes::lines(held.values, held.sums, text, false, (end, &hidden))
    };
    let mut found = lines(text, line.end, line.hidden.clone());
    // A text with no escape has none without a character either.
    if text.contains('\\') {
        for out in left_out.iter().filter(|out| text.contains(**out)) {
            // No line end is left out, so a line has the same number there.
            let shown = Form::by(text, |c| Some(c).filter(|c| *c == '\n' || !out(*c)));
            let end = shown.from.partition_point(|from| *from < line.end);
            found.extend(lines(&shown.text, end, shown.places(&line.hidden)));
        }
    }
    apart(found)
}

/// A text as the masks leave it by what they read in it, how much of the text was kept
/// for it, and the places they hid there, in order and apart.
struct Line {
    text: String,
    end: usize,
    hidden: Vec<Range<usize>>,
}

impl Line {
    /// Of a text of which no part can be kept.
    fn none() -> Line {
        Line {
            text: "***".to_string(),
            end: 0,
            hidden: Vec::new(),
        }
    }
}

fn line_by(held: Held, text: &str, most: usize, show: Show) -> Line {
    let way = Way {
        read: &|c| Some((show.show)(c)).filter(|c| !is_format(*c)),
        left_out: show.left_out,
    };
    hidden_by(held, text, most, &way, &|line| masked_line(held, &line))
}

/// A line as the mask leaves it.
fn masked_line(held: Held, line: &Trace) -> Trace {
    match traced(held.values, held.sums, line.text(), false) {
        Some((masked, _)) => line.then(&masked),
        None => {
            let mut out = line.clone();
            out.replace(&[(0..line.text().len(), UNBUILT)]);
            out
        }
    }
}

/// The kept part of a text, each character as `way` reads it, without what
/// `masks` hide of it and without every value in any form. What any reading
/// hides is hidden.
fn hidden_by(
    held: Held,
    text: &str,
    most: usize,
    way: &Way,
    masks: &dyn Fn(Trace) -> Trace,
) -> Line {
    let Some(Kept { text, readings }) = kept(held, text, most, way) else {
        return Line::none();
    };
    let mut readings = readings.iter();
    let masked = |reading: &Reading| {
        let left_out = reading.left_out;
        let read = |c| (way.read)(c).filter(|_| !left_out(c));
        Masked::of(Form::by(text, read), reading, masks)
    };
    let Some(mut first) = readings.next().map(masked) else {
        return Line::none();
    };
    let end = text.len();
    if readings.len() == 0 {
        return first.written(end);
    }
    let known = first.settled();
    let shown = |at: usize| {
        let next = known.get(known.partition_point(|r| r.end <= at));
        next.is_none_or(|r| at < r.start)
    };
    for reading in readings {
        // White space tells nothing, so it stays where it was shown.
        let told = |c: char| {
            let read = (way.read)(c).filter(|_| !(reading.left_out)(c));
            read.is_some_and(|c| !c.is_whitespace() && !is_format(c))
        };
        let mut more = masked(reading).hidden();
        more.retain(|r| {
            let mut chars = text[r.clone()].char_indices();
            chars.any(|(at, c)| told(c) && shown(r.start + at))
        });
        first.beside.extend(first.line.places(&more));
    }
    first.written(end)
}

/// A line that the masks went over, and what is hidden beside that. The places
/// are the line's.
struct Masked {
    line: Form,
    out: Trace,
    beside: Vec<Range<usize>>,
}

impl Masked {
    fn of(line: Form, reading: &Reading, masks: &dyn Fn(Trace) -> Trace) -> Masked {
        let masks = |line: Trace| {
            #[cfg(test)]
            tests::passed(line.text().len());
            masks(line)
        };
        let plain = Trace::of(&line.text, 0);
        let mut out = masks(plain.clone());
        let mut beside = line.places(&reading.forms);
        if !reading.given.is_empty() {
            let by_masks: Vec<_> = out.places().collect();
            let mut hidden = plain;
            hidden.replace(&starred(line.places(&reading.given)));
            let hidden = masks(hidden);
            let more = shown_more(hidden.text(), out.text());
            out = hidden;
            // What the masks hide here too is not hidden once more.
            let mut places: Vec<Range<usize>> = Vec::new();
            for place in out.places() {
                match places.last_mut() {
                    Some(last) if place.start <= last.end => last.end = last.end.max(place.end),
                    _ => places.push(place),
                }
            }
            out.unmark(&by_masks);
            out.replace(&starred(more));
            beside.extend(by_masks.into_iter().filter(|r| {
                let first = places.partition_point(|p| p.end < r.end);
                places.get(first).is_none_or(|p| p.start > r.start)
            }));
        }
        Masked { line, out, beside }
    }

    /// The line as it is written, of the first `end` bytes of a text.
    fn written(self, end: usize) -> Line {
        Line {
            hidden: self.hidden(),
            text: self.out.hiding(&self.line.text, self.beside),
            end,
        }
    }

    /// The places it hides in the text as it came, in order and apart.
    fn hidden(&self) -> Vec<Range<usize>> {
        self.in_text(self.out.places())
    }

    /// The same with the markers, which stand whatever another reading hides.
    fn settled(&self) -> Vec<Range<usize>> {
        self.in_text(self.out.places().chain(self.out.markers()))
    }

    fn in_text(&self, places: impl Iterator<Item = Range<usize>>) -> Vec<Range<usize>> {
        let places = places.chain(self.beside.iter().cloned());
        let places = places.filter(|r| !r.is_empty());
        apart(places.map(|r| self.line.place(r)).collect())
    }
}

fn starred(places: Vec<Range<usize>>) -> Vec<(Range<usize>, &'static str)> {
    places.into_iter().map(|place| (place, "***")).collect()
}

/// `text` with each of the places as `***`, which are in order and apart.
#[cfg(test)]
fn with_stars(text: &str, places: &[Range<usize>]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for place in places {
        out += &text[from..place.start];
        out += "***";
        from = place.end;
    }
    out + &text[from..]
}

/// Where `line` shows a word more often than `other` does, alone or inside
/// another word.
fn shown_more(line: &str, other: &str) -> Vec<Range<usize>> {
    let in_word = |c: char| c.is_alphanumeric();
    let words = |s| str::split(s, move |c| !in_word(c)).filter(|w| !w.is_empty());
    // Only a word that stands in one of these can be shown more often, so the
    // others are not counted in the whole text.
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for w in words(other) {
        *left.entry(w).or_default() += 1;
    }
    let mut new = String::new();
    for w in words(line) {
        match left.get_mut(w).filter(|n| **n > 0) {
            Some(n) => *n -= 1,
            None => new = new + w + " ",
        }
    }
    if new.is_empty() {
        return Vec::new();
    }
    let shown = |s: &str, w: &str| s.matches(w).count();
    let more: BTreeSet<&str> = words(line)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|w| new.contains(w))
        .filter(|w| shown(line, w) > shown(other, w))
        .collect();
    let mut out = Vec::new();
    let mut from = 0;
    while from < line.len() {
        let rest = &line[from..];
        let word = rest.starts_with(in_word);
        let len = rest.find(|c| in_word(c) != word).unwrap_or(rest.len());
        if more.contains(&rest[..len]) {
            out.push(from..from + len);
        }
        from += len;
    }
    out
}

fn word_by(held: Held, text: &str, keep: fn(char) -> bool, most: usize) -> Option<String> {
    let filtered = |s: &str| -> Option<String> {
        let w: String = s.chars().filter(|c| keep(*c)).take(most).collect();
        (!w.is_empty()).then_some(w)
    };
    let as_came = filtered(text)?;
    if published(text) {
        return Some(as_came);
    }
    let masked = match held.values {
        Values::Unbuilt => None,
        Values::Steps(_) => {
            let line = line_by(held, text, most, WORD);
            filtered(&line_read(held, text, line, WORD.left_out))
        }
    };
    Some(masked.unwrap_or_else(|| WITHHELD.to_string()))
}

/// The bytes of a text that are kept when it is longer than may be read: far
/// more than the characters asked for, as a hidden value takes room too.
fn room(most: usize) -> usize {
    most.saturating_mul(16).max(4096)
}

/// The most bytes one byte of a value takes in a text that is read here: a
/// line end of two, each escaped twice.
const STRETCH: usize = 6;

/// The part of a text that is kept, and its readings: as it came, and as it
/// will be shown where that is another text.
struct Kept<'a> {
    text: &'a str,
    readings: Vec<Reading>,
}

/// What a reading leaves out, and the places of the text to hide by it, in
/// order and apart: those of the values as they were given, and those of their
/// forms.
struct Reading {
    left_out: LeftOut,
    given: Vec<Range<usize>>,
    forms: Vec<Range<usize>>,
}

impl Reading {
    fn of(held: Held, text: &str, left_out: LeftOut) -> Reading {
        let read = |c| Some(c).filter(|c| !is_format(*c) && !left_out(*c));
        let (given, forms) = hidden(held, Form::by(text, read));
        Reading {
            left_out,
            given,
            forms,
        }
    }

    /// The text as it came, and each later reading of it.
    fn all(held: Held, text: &str, way: &Way) -> Vec<Reading> {
        let as_came: LeftOut = |_| false;
        let all = std::iter::once(as_came).chain(way.later(text));
        all.map(|left_out| {
            #[cfg(test)]
            tests::read();
            Reading::of(held, text, left_out)
        })
        .collect()
    }
}

/// Where `bytes` of the characters that every reading reads end, from `at` on: what
/// is left out later makes no value longer than it is. None when they take more
/// than [`WIDE`] times their room.
fn reach(text: &str, at: usize, bytes: usize, way: &Way) -> Option<usize> {
    let from = text.floor_char_boundary(at);
    let most = from.saturating_add(bytes.saturating_mul(WIDE));
    let mut left = bytes;
    for (n, c) in text[from..].char_indices() {
        if left == 0 {
            return Some(from + n);
        }
        if from + n >= most {
            return None;
        }
        if !is_format(c) && !way.left_out.iter().any(|out| out(c)) {
            left = left.saturating_sub(c.len_utf8());
        }
    }
    Some(text.len())
}

/// The most that is read for a byte that stays.
const WIDE: usize = 16;

/// None when no part of the text can be kept.
fn kept<'a>(held: Held, text: &'a str, most: usize, way: &Way) -> Option<Kept<'a>> {
    // A value that starts in the kept part ends in the part that is read, so
    // it is found whole. What is kept goes by the values as they were given.
    let keep = room(most);
    let read = |longest: usize| {
        let bytes = longest.saturating_mul(STRETCH).saturating_add(64);
        reach(text, keep, bytes, way)
    };
    let cut = text.len() > read(held.given)?;
    let text = &text[..read(held.longest)?];
    let mut readings = Reading::all(held, text, way);
    let end = if cut {
        end_of_kept(text, keep, &readings)
    } else {
        text.len()
    };
    if end == 0 && !text.is_empty() {
        return None;
    }
    for reading in &mut readings {
        for spans in [&mut reading.given, &mut reading.forms] {
            spans.retain_mut(|s| {
                s.end = s.end.min(end);
                s.start < s.end
            });
        }
    }
    let text = &text[..end];
    Some(Kept { text, readings })
}

/// Where the kept part of a longer text ends: before the last white space in
/// it, so no token is cut in two and shown in part because the mask does not
/// know its half; or behind the hidden value that stands there. White space
/// that a reading leaves out is none. 0 when it has no white space, and then
/// none of it is kept.
fn end_of_kept(text: &str, keep: usize, readings: &[Reading]) -> usize {
    let given = readings.iter().take(1).flat_map(|r| &r.given);
    let over = |at: usize| given.clone().find(|s| s.start <= at && at < s.end);
    let gap = |c: char| c.is_whitespace() && !readings.iter().any(|r| (r.left_out)(c));
    let keep = text.floor_char_boundary(keep);
    if let Some(span) = over(keep) {
        return span.end;
    }
    let at = text[..keep].rfind(gap).unwrap_or(0);
    over(at).map_or(at, |span| span.end)
}

/// The places of a text to hide: each value as it was given, whatever form the
/// text is in, and what only the other forms of the values find.
fn hidden(held: Held, text: Form) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let (mut given, mut others) = (Vec::new(), Vec::new());
    for form in forms(text) {
        #[cfg(test)]
        tests::passed(form.text.len());
        let (as_given, in_forms) = entry_spans(held.values, held.sums, &form.text);
        given.extend(as_given.into_iter().map(|s| form.place(s)));
        others.extend(in_forms.into_iter().map(|s| form.place(s)));
    }
    (apart(given), apart(others))
}

/// A text in another form, and where each byte of it stood in the text as it
/// came.
#[derive(Default)]
struct Form {
    text: String,
    from: Vec<usize>,
    to: Vec<usize>,
}

/// How often the escapes of a JSON text are read: once for a text inside one,
/// and once more for one inside that.
const LEVELS: usize = 2;

/// Every form a text is searched in: as it came and with its escapes read,
/// and each of these with line ends of one kind, or none. At most five for
/// each of the three.
fn forms(text: Form) -> Vec<Form> {
    let mut read = vec![text];
    for _ in 0..LEVELS {
        match read.last().and_then(Form::unescaped) {
            Some(form) => read.push(form),
            None => break,
        }
    }
    let mut out = Vec::new();
    for form in read {
        if form.text.contains(['\n', '\r']) {
            out.extend(["\n", "\r\n", r"\n"].map(|end| form.with_ends(end)));
        }
        if form.text.contains(char::is_control) {
            out.push(form.spaced());
        }
        out.push(form);
    }
    out
}

impl Form {
    fn push(&mut self, c: char, place: Range<usize>) {
        self.text.push(c);
        for _ in 0..c.len_utf8() {
            self.from.push(place.start);
            self.to.push(place.end);
        }
    }

    fn place(&self, span: Range<usize>) -> Range<usize> {
        self.from[span.start]..self.to[span.end - 1]
    }

    fn by(text: &str, read: impl Fn(char) -> Option<char>) -> Form {
        let mut out = Form::default();
        for (at, c) in text.char_indices() {
            if let Some(read) = read(c) {
                out.push(read, at..at + c.len_utf8());
            }
        }
        out
    }

    /// Its characters, each with the place it has in the text as it came.
    fn chars(&self) -> impl Iterator<Item = (char, Range<usize>)> + '_ {
        self.text
            .char_indices()
            .map(|(at, c)| (c, self.from[at]..self.to[at]))
    }

    /// Where places of the text as it came stand in this one.
    fn places(&self, spans: &[Range<usize>]) -> Vec<Range<usize>> {
        let at = |place: usize| self.from.partition_point(|from| *from < place);
        spans.iter().map(|s| at(s.start)..at(s.end)).collect()
    }

    fn spaced(&self) -> Form {
        let mut out = Form::default();
        for (c, place) in self.chars() {
            out.push(spaced(c), place);
        }
        out
    }

    /// Every line end, of one character or two, written as `end`.
    fn with_ends(&self, end: &str) -> Form {
        let mut out = Form::default();
        let mut chars = self.chars().peekable();
        while let Some((c, mut place)) = chars.next() {
            if c != '\r' && c != '\n' {
                out.push(c, place);
                continue;
            }
            if c == '\r' {
                if let Some((_, second)) = chars.next_if(|(c, _)| *c == '\n') {
                    place.end = second.end;
                }
            }
            for c in end.chars() {
                out.push(c, place.clone());
            }
        }
        out
    }

    /// The escapes of a JSON text read. None when it has none.
    fn unescaped(&self) -> Option<Form> {
        if !self.text.contains('\\') {
            return None;
        }
        let mut out = Form::default();
        let mut at = 0;
        while let Some(c) = self.text[at..].chars().next() {
            let after = at + c.len_utf8();
            let read = if c == '\\' {
                escape(&self.text[after..])
            } else {
                None
            };
            let (c, end) = read.map_or((c, after), |(c, more)| (c, after + more));
            if !is_format(c) {
                out.push(c, self.from[at]..self.to[end - 1]);
            }
            at = end;
        }
        Some(out)
    }
}

/// A text as it came, and with its escapes read as often as [`LEVELS`] says.
pub(super) fn with_escapes_read(text: &str) -> Vec<String> {
    let mut read = vec![Form::by(text, Some)];
    for _ in 0..LEVELS {
        match read.last().and_then(Form::unescaped) {
            Some(form) => read.push(form),
            None => break,
        }
    }
    read.into_iter().map(|form| form.text).collect()
}

/// The character an escape stands for, by what follows its backslash, and the
/// bytes it takes there.
fn escape(after: &str) -> Option<(char, usize)> {
    let c = match after.chars().next()? {
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        c @ ('"' | '/' | '\\' | '\'') => c,
        'u' => {
            let hex = after.get(1..5)?;
            let code = u32::from_str_radix(hex, 16).ok()?;
            return char::from_u32(code).map(|c| (c, 5));
        }
        _ => return None,
    };
    Some((c, 1))
}

/// A text of one line and one of several, cut at `most`, as the masks leave it by what
/// stands there and as the doors give it.
#[cfg(test)]
pub(super) fn both(
    (values, sums, longest): (&Values, Option<&Sums>, usize),
    text: &str,
    most: usize,
) -> [(&'static str, String, String); 2] {
    let held = Held {
        values,
        sums,
        given: longest,
        longest,
    };
    let without = |door: &dyn Fn(Held, &str) -> String| escapes::unread(|| door(held, text));
    let one = |held: Held, text: &str| masked_by(held, text, most);
    let lines = |held: Held, text: &str| text_by(held, text, most);
    [
        ("one line", without(&one), one(held, text)),
        ("several lines", without(&lines), lines(held, text)),
    ]
}

/// What a way out made of a text: the line it read, what it wrote, and the line
/// with the values hidden as they were given, and in any form.
#[cfg(test)]
pub(super) struct Hidden {
    pub(super) way: &'static str,
    pub(super) line: String,
    pub(super) out: String,
    pub(super) held: [String; 2],
    pub(super) keep: fn(char) -> bool,
}

/// A text of less than the room in each way out of this module, cut at `most`
/// characters as its callers do.
#[cfg(test)]
pub(super) fn masked_ways(
    values: &Values,
    sums: Option<&Sums>,
    longest: usize,
    text: &str,
    most: usize,
) -> Vec<Hidden> {
    let held = Held {
        values,
        sums,
        given: longest,
        longest,
    };
    let mask = |line: &mut MaskedLine| line.mask();
    let any: fn(char) -> bool = |_| true;
    let no_blank: fn(char) -> bool = |c| c != ' ';
    let Reading { given, forms, .. } = Reading::of(held, text, |_| false);
    let all = apart([given.clone(), forms].concat());
    let made = |way, show: Show, keep, out: String| {
        let line = Form::by(text, |c| Some((show.show)(c)).filter(|c| !is_format(*c)));
        let hidden = |spans: &[Range<usize>]| with_stars(&line.text, &line.places(spans));
        let held = [hidden(&given), hidden(&all)];
        let line = line.text;
        let out = out.chars().take(most).collect();
        Hidden {
            way,
            line,
            out,
            held,
            keep,
        }
    };
    let word = word_by(held, text, no_blank, most).expect("a word");
    vec![
        made("one_line", ONE_LINE, any, masked_by(held, text, most)),
        made(
            "one_line_by",
            ONE_LINE,
            any,
            by_masks(held, text, most, &mask),
        ),
        made("line_by", LINES, any, line_by(held, text, most, LINES).text),
        made("text", LINES, any, text_by(held, text, most)),
        made("word", ONE_LINE, no_blank, word),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::{secret_values, sums_line_of};
    use super::*;
    use std::cell::Cell;

    thread_local! {
        /// The passes over a text since the last look, and their bytes.
        static PASSED: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
        /// The readings of a text since the last look.
        static READ: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn read() {
        READ.with(|n| n.set(n.get() + 1));
    }

    pub(super) fn passed(bytes: usize) {
        PASSED.with(|p| p.set((p.get().0 + 1, p.get().1 + bytes)));
    }

    const TWO: &str = "first-half-4417\nsecond-half-9026";
    const RETURNS: &str = "upper-part-2210\r\nlower-part-8834";
    const WRITTEN: &str = r"left-part-5508\nright-part-6619";
    const DOCUMENT: &str = "{\n  \"password\": \"inner-1203\",\n  \"account\": \"robot-3345\"\n}";
    const SIGNS: &str = "Tr0ub4dor!&3x$zz9";

    /// One of many short lines, which grows most when its ends are escaped, and
    /// with white space, where a text can be cut.
    fn many() -> String {
        (10..90).map(|n| format!("e{n} f\n")).collect::<String>() + "e90"
    }

    fn values() -> Values {
        let vars = [
            ("A_SECRET", TWO),
            ("B_SECRET", RETURNS),
            ("C_SECRET", WRITTEN),
            ("D_SECRET", DOCUMENT),
            ("E_SECRET", SIGNS),
            ("F_SECRET", r"dom\table-5521"),
            ("G_SECRET", "wide open door"),
            ("H_SECRET", "5521\nmore-7733"),
            ("I_SECRET", &many()),
        ];
        let vars = vars.map(|(k, v)| (k.to_string(), v.to_string()));
        secret_values(vars.into_iter(), &[])
    }

    impl<'a> Held<'a> {
        fn of(values: &'a Values, sums: Option<&'a Sums>, longest: usize) -> Self {
            Held {
                values,
                sums,
                given: longest,
                longest,
            }
        }
    }

    fn with<T>(run: impl Fn(Held) -> T) -> T {
        let values = values();
        run(Held::of(&values, None, many().len()))
    }

    fn line(text: &str) -> String {
        with(|held| masked_by(held, text, 200))
    }

    fn in_word(c: char) -> bool {
        c.is_ascii_alphanumeric() || "_.:-".contains(c)
    }

    #[test]
    fn a_value_is_hidden_with_its_line_ends_in_any_form() {
        for value in [TWO, RETURNS, &WRITTEN.replace(r"\n", "\n")] {
            let plain = value.replace("\r\n", "\n");
            for end in ["\n", "\r\n", "\r", r"\n", r"\r\n", r"\\n", r"\u000a"] {
                let text = format!("a {} b", plain.replace('\n', end));
                assert_eq!(line(&text), "a *** b", "{text:?}");
            }
        }
        assert_eq!(line(&format!("a {WRITTEN} b")), "a *** b");
        assert_eq!(line("a wide\topen\ndoor b"), "a *** b");
        // Characters that nobody sees are not in the value.
        let unseen = "a first-\u{200b}half-4417\r\nsecond-\u{2060}half-9026 b";
        assert_eq!(line(unseen), "a *** b");
    }

    #[test]
    fn a_value_inside_a_json_text_is_hidden_whole() {
        let once = serde_json::to_string(DOCUMENT).unwrap();
        let twice = serde_json::to_string(&once).unwrap();
        assert_eq!(line(&format!("no parse of {once}")), "no parse of \"***\"");
        assert_eq!(
            line(&format!("no parse of {twice}")),
            r#"no parse of "\"***\"""#
        );
        assert_eq!(line(r"as Tr0ub4dor!\u00263x$zz9 here"), "as *** here");
    }

    /// No form is chosen, so nothing else in the text can keep a form from
    /// hiding what it finds.
    #[test]
    fn what_one_form_finds_stays_hidden_whatever_stands_beside_it() {
        let escaped = TWO.replace('\n', r"\n");
        let addresses = |n: usize| {
            let one = |i: usize| [10, 1, 0, i].map(|o| o.to_string()).join(".");
            (1..=n).map(one).collect::<Vec<_>>().join(" ")
        };
        for n in 0..9 {
            let text = format!("x \"{escaped}\" {}", addresses(n));
            let want = format!("x \"***\"{}", " [private address]".repeat(n));
            assert_eq!(line(&text).trim_end(), want);
        }
        // Two values, each whole in a form of its own.
        let text = format!(r"dom\table-5521 and {escaped}");
        assert_eq!(line(&text), "*** and ***");
        // Two that share a part, each whole in a form the other is not in.
        let text = r"at dom\table-5521\nmore-7733 refused";
        assert_eq!(line(text), "at *** refused");
        // One beside another.
        let text = "wide open door-first-half-4417\r\nsecond-half-9026.";
        assert_eq!(line(text), "***-***.");
    }

    /// Another form of a value may stand over the name an assignment is known
    /// by, and hold the word that stands behind the name, so that no count of
    /// the words tells it.
    #[test]
    fn a_form_over_the_name_of_an_assignment_leaves_what_stands_behind_it_hidden() {
        // Its line ends are of two kinds, so a text of one kind has a form.
        let value = "first-9w\r\npart-4417\nMY_TO".to_string();
        let values = secret_values([("A_SECRET".to_string(), value.clone())].into_iter(), &[]);
        let sums = sums_line_of(&[value], &[6; 16]);
        let sums = super::super::sums::parse(&sums).unwrap();
        let none = secret_values(std::iter::empty(), &[]);
        for (values, sums) in [(&values, None), (&none, Some(&sums))] {
            let held = Held::of(values, sums, 29);
            for end in ["\n", "\r\n", r"\n"] {
                let raw = format!("a first-9w{end}part-4417{end}MY_TOKEN=9w b");
                let want = "a ***KEN=*** b";
                assert_eq!(masked_by(held, &raw, 200), want, "{raw:?}");
                assert_eq!(text_by(held, &raw, 200), want, "{raw:?}");
                let shown = word_by(held, &raw, |c| c != ' ', 200);
                assert_eq!(shown.unwrap(), want.replace(' ', ""), "{raw:?}");
            }
        }
    }

    /// So may the value as it was given, and then signs that no count of the
    /// words sees stand behind the name.
    #[test]
    fn what_the_masks_hide_of_a_text_stays_hidden_beside_a_value() {
        let vars = [("A_SECRET".to_string(), "part-4417\nMY_TO".to_string())];
        let values = secret_values(vars.into_iter(), &[]);
        let held = Held::of(&values, None, 15);
        for (raw, want) in [
            (r"a part-4417\nMY_TOKEN=!-+-! b", "a ***KEN=*** b"),
            (r"a part-4417\nMY_TOKEN=9w!w9 b !", "a ***KEN=*** b !"),
            (
                concat!(r"a part-4417\nMY_TOKEN, 10.", "1.2.3"),
                "a ***KEN, [private address]",
            ),
            // The value stands in a key, which is hidden with its footer.
            (
                concat!(
                    r"a -----BEGIN RSA PRIVATE KEY-----part-4417\nMY_TO",
                    "-----END RSA PRIVATE KEY----- b"
                ),
                "a -----BEGIN *** *** ***-----****** b",
            ),
        ] {
            assert_eq!(masked_by(held, raw, 200), want, "{raw:?}");
            assert_eq!(text_by(held, raw, 200), want, "{raw:?}");
        }
    }

    #[test]
    fn what_a_later_pass_hides_around_a_value_goes_with_it() {
        let two = TWO.replace('\n', r"\n");
        for (text, want) in [
            (format!("password={two}-and-more next"), "password=*** next"),
            (
                format!("ghp_abcdefghijklmnop{two}-more next"),
                "ghp_******-more next",
            ),
        ] {
            assert_eq!(line(&text), want, "{text}");
        }
    }

    #[test]
    fn a_word_is_filtered_and_cut_after_the_mask() {
        with(|held| {
            let word = |s: &str, most| word_by(held, s, in_word, most);
            assert_eq!(word("develop", 40).as_deref(), Some("develop"));
            assert_eq!(
                word("scripts/x.sh --a", 40).as_deref(),
                Some("scriptsx.sh--a")
            );
            assert_eq!(word(&format!("retry {TWO}"), 40).as_deref(), Some("retry"));
            assert_eq!(word(&format!("retry {TWO}"), 8).as_deref(), Some("retry"));
            assert_eq!(word(SIGNS, 40).as_deref(), Some(WITHHELD));
            assert_eq!(word("/ /", 40), None);
            assert_eq!(word("", 40), None);
        });
    }

    #[test]
    fn a_published_word_stands_when_the_mask_is_not_built() {
        let unbuilt = Held::of(&Values::Unbuilt, None, 0);
        let word = |s: &str| word_by(unbuilt, s, in_word, 40);
        for w in STATUSES.iter().chain(&APPROVAL_HOWS).chain(&OTHER_WORDS) {
            assert_eq!(word(w).as_deref(), Some(*w));
            assert_eq!(line(w), *w);
        }
        let cap = "child-timeout:develop";
        assert_eq!(word(cap).as_deref(), Some(cap));
        for other in [
            "made-up-step",
            "X=1 ./verify",
            "develop ",
            "develop:made-up",
        ] {
            assert_eq!(word(other).as_deref(), Some(WITHHELD));
        }
        assert_eq!(masked_by(unbuilt, "a cause", 200), super::super::UNBUILT);
    }

    #[test]
    fn a_text_without_a_secret_is_only_made_one_line() {
        for raw in [r"cannot open C:\new\table", r#"{\"error\":\"no route\"}"#] {
            assert_eq!(line(raw), raw);
        }
        assert_eq!(line("one\nanother\r\nthird"), "one another  third");
    }

    #[test]
    fn a_text_of_several_lines_keeps_its_ends_and_no_value() {
        let text = |raw: &str| with(|held| text_by(held, raw, 200));
        let plain = "# Head\r\n\r\n- [ ] one\n\ttwo\n```\ncode\n```\n";
        assert_eq!(text(plain), plain);
        for end in ["\n", "\r\n", r"\n", r"\\n"] {
            let raw = format!("{plain}{}\nlast\n", TWO.replace('\n', end));
            assert_eq!(text(&raw), format!("{plain}***\nlast\n"), "{end:?}");
        }
    }

    /// A text that takes `bytes` of the room and shows little: a password.
    fn small(bytes: usize) -> String {
        let (head, tail) = ("https://robot:", "@host/ ");
        format!(
            "{head}{}{tail}",
            "7".repeat(bytes - head.len() - tail.len())
        )
    }

    #[test]
    fn a_long_run_without_white_space_is_shown_unless_its_cut_end_would_be() {
        // Its longest value fits in what is shown, escaped too.
        let vars = [("A_SECRET".to_string(), TWO.to_string())];
        let values = secret_values(vars.into_iter(), &[]);
        let held = Held::of(&values, None, TWO.len());
        let text = |raw: &str| text_by(held, raw, 200);
        let run = "u".repeat(50_000);
        let want = format!("a line\n{}", &run[..193]);
        assert_eq!(text(&format!("a line\n{run}")), want);
        // The bound is in sight, and a secret across it would be shown in part.
        let url = format!("https://robot:hidden{}@host/", "7".repeat(40));
        for (secret, piece) in [(TWO, "first"), (&url, "hidden")] {
            for at in 6..30 {
                let got = text(&format!("{}{secret}{run}", small(4096 - at)));
                assert!(got.starts_with("https://robot:***@host/"), "{got}");
                assert!(!got.contains(piece), "{at}: {got}");
                // The cut end stands no further behind what is shown than it
                // is long.
                let near = "x".repeat(170);
                let got = text(&format!("{}{near}{secret}{run}", small(3926 - at)));
                assert!(!got.contains(piece), "{at}: {got}");
            }
        }
    }

    #[test]
    fn a_long_run_is_left_out_where_a_value_is_longer_than_what_is_shown() {
        // The second is longer only by its escapes, as a line end takes six.
        let tall: Vec<String> = (0..60).map(|n| format!("e{}", n % 10)).collect();
        let tall = tall.join("\n");
        for (value, raw) in [
            (many(), many()),
            (tall.clone(), tall.replace('\n', r"\\r\\n")),
        ] {
            let vars = [("A_SECRET".to_string(), value.clone())];
            let values = secret_values(vars.into_iter(), &[]);
            let held = Held::of(&values, None, value.len());
            for at in 1..raw.len() {
                let raw = format!("{}{raw}{}", small(4096 - at), "u".repeat(50_000));
                let got = text_by(held, &raw, 200);
                assert!(got.starts_with("https://robot:***@host/"), "{got}");
                assert!(!got.contains("e1"), "{at}: {got}");
            }
        }
    }

    /// A value of many lines is longer with returns than it was given. A text
    /// whose length lies between what is read for the one and for the other is
    /// kept as far as one longer than both, and a value across the end of the
    /// kept part shows no part, in either form.
    #[test]
    fn a_text_is_cut_by_the_length_of_its_values_as_they_were_given() {
        let (value, returns) = (many(), many().replace('\n', "\r\n"));
        let vars = [("A_SECRET".to_string(), value.clone())];
        let values = secret_values(vars.into_iter(), &[]);
        let held = Held {
            values: &values,
            sums: None,
            given: value.len(),
            longest: returns.len(),
        };
        let read = |longest: usize| room(200) + longest * STRETCH + 64;
        let (short, long) = (read(value.len()), read(returns.len()));
        let walk = "walk on ".repeat(2_000);
        assert_eq!(masked_by(held, &walk[..short], 200), walk[..short]);
        for len in [short + 1, (short + long) / 2, long, long + 1] {
            let kept = masked_by(held, &walk[..len], 200);
            assert_eq!(kept, walk[..room(200) - 1], "{len} bytes");
            for raw in [&value, &returns] {
                for at in 1..raw.len() {
                    let head = &walk[..room(200) - at];
                    let text = format!("{head}{raw}{}", &walk[..len - head.len() - raw.len()]);
                    let got = masked_by(held, &text, 200);
                    assert_eq!(got, format!("{head}***"), "{at} of {len}");
                }
            }
        }
    }

    /// A comment too costs what its bound allows, whatever an agent wrote.
    #[test]
    fn a_comment_of_any_size_takes_a_bounded_number_of_passes() {
        for unit in ["ask @alice\r\n", r"a\/b\n ", "a", "\r\n", "<!-- - [ ] "] {
            let text = unit.repeat(5_000_000 / unit.len());
            for max in [300, 60_000] {
                PASSED.with(|p| p.set((0, 0)));
                let said = crate::question::q_clean(&text, max);
                assert!(said.chars().count() <= max);
                let (passes, bytes) = PASSED.with(Cell::get);
                // Its returns are left out later, so it is read twice.
                let readings = 1 + usize::from(unit.contains('\r'));
                assert!(passes <= 34 * readings, "{passes} passes");
                // A number of its own: a pass over the whole text is 5 MB.
                assert!(bytes <= 15_000_000 * readings, "{bytes} bytes");
            }
        }
    }

    /// A text is read once more only where it holds a character that is left out
    /// of it later and that the masks were given.
    #[test]
    fn a_text_is_read_again_only_for_what_is_left_out_of_it_later() {
        let mask = |line: &mut MaskedLine| line.mask();
        with(|held| {
            let read = |way: &dyn Fn(&str) -> String, text: &str| {
                READ.with(|n| n.set(0));
                way(text);
                READ.with(Cell::get)
            };
            let text = |s: &str| text_by(held, s, 200);
            let line = |s: &str| masked_by(held, s, 200);
            let line_by = |s: &str| by_masks(held, s, 200, &mask);
            let word = |s: &str| word_by(held, s, in_word, 200).unwrap();
            for (raw, want) in [
                ("a plain log\tof two\nlines, \u{e4}\u{f6} \u{1f600}", [1; 4]),
                (TWO, [1; 4]),
                ("zero\u{200b}width", [1; 4]),
                // No mask of a line reads this one, but those of a caller do.
                ("soft\u{ad}hyphen", [1, 1, 2, 1]),
                ("a line\u{2028}separator", [2; 4]),
                ("\u{1b}[31mred\u{1b}[0m", [2, 1, 1, 2]),
                ("two\r\nlines", [2, 1, 1, 2]),
                ("\u{1b}[31mred\u{1b}[0m\r\n", [3, 1, 1, 3]),
            ] {
                let ways: [&dyn Fn(&str) -> String; 4] = [&text, &line, &line_by, &word];
                assert_eq!(ways.map(|way| read(way, raw)), want, "{raw:?}");
            }
        });
    }

    /// The words of a long text are counted in the whole of it only where
    /// something is new, and what is new is found inside another word too.
    #[test]
    fn a_word_is_hidden_where_it_shows_more_often_than_it_did() {
        for (line, other, want) in [
            ("a b c", "c b a", "a b c"),
            ("a b b", "a b", "a *** ***"),
            ("ab a", "ab", "ab ***"),
            ("ab a", "ab xa", "ab a"),
            ("ab", "a b", "***"),
            ("a ab", "a b", "*** ***"),
            ("", "a", ""),
        ] {
            assert_eq!(
                with_stars(line, &shown_more(line, other)),
                want,
                "{line:?} {other:?}"
            );
        }
    }

    /// A text's cost is bounded by what is asked for, not by its size or by
    /// what stands in it: so many passes, and so many bytes.
    #[test]
    fn a_text_of_any_size_takes_a_bounded_number_of_passes() {
        let mut deep = TWO.to_string();
        for _ in 0..12 {
            deep = serde_json::to_string(&deep).unwrap();
        }
        for unit in [&deep, r"password=a\/b ", "x\r\n\\n ", "a", "\n", r"\n"] {
            let text = unit.repeat(5_000_000 / unit.len());
            PASSED.with(|p| p.set((0, 0)));
            line(&text);
            let (passes, bytes) = PASSED.with(Cell::get);
            assert!(passes <= 17, "{passes} passes");
            // A number of its own, not the code's bound: of five million.
            assert!(bytes <= 300_000, "{bytes} bytes");
        }
    }

    #[test]
    fn the_bound_of_a_text_leaves_no_part_of_a_value_or_a_token() {
        // A number of its own: with another bound this law looks at no place.
        let keep = 4096;
        assert_eq!(room(10), keep);
        let escaped = TWO.replace('\n', r"\\n");
        let token = "ghp_abcdefghijklmnopqrstuvwxyz123456";
        let read = keep + many().len() * STRETCH + 64;
        for value in [TWO, &escaped, token, SIGNS, "wide\topen\tdoor"] {
            for at in (keep - 90..keep + 4).chain(read - 60..read + 20) {
                let text = format!("{}{value} {}", "- ".repeat(at / 2), "z ".repeat(4000));
                let got = with(|held| masked_by(held, &text, 10));
                for part in [
                    "first", "half", "44", "sec", "90", "abc", "456", "Tr0", "zz9", "wid", "ope",
                    "doo",
                ] {
                    assert!(!got.contains(part), "{at}: {}", &got[got.len() - 60..]);
                }
            }
        }
        // One that takes the more room the more its ends are escaped.
        for end in ["\n", "\r\n", r"\\n", r"\\r\\n"] {
            let value = many().replace('\n', end);
            for at in (keep - 500..keep).step_by(7) {
                let text = format!("{}{value} {}", "- ".repeat(at / 2), "z ".repeat(4000));
                let got = with(|held| masked_by(held, &text, 10));
                assert!(
                    !got.contains("e1"),
                    "{at} {end:?}: {}",
                    &got[got.len() - 90..]
                );
            }
        }
        // One run without white space has no place to be cut at.
        assert_eq!(line(&"a".repeat(50_000)), "***");
    }
}
