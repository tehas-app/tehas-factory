//! The lines of a text that hold a value with the escapes of a JSON text. A program can
//! write a character in many ways, so the text is read as a JSON reader reads it, once
//! and once more for a text inside another, and the values are looked for there.
//!
//! The other masks read the text as it came and are not told of a find: a star before
//! them could take away what one of their rules goes by. What they wrote is given with
//! each line that holds a find left out, so it shows what they show, or less.
//!
//! A long line is read a window at a time, and a find is two numbers, those that meet
//! joined, so neither costs more than a part of the line.

use super::{is_format, markers, sums::Sums, Step, Values};
use std::collections::VecDeque;
use std::ops::Range;

/// A character that was read, and where it stands in the text as it came.
type Read = (char, u32, u32);

/// What is done with a window: its text, and where each byte of it begins and ends.
type Look<'a> = dyn FnMut(&str, &[u32], &[u32]) + 'a;

/// The bytes of a window, and so of what is held of a text at once.
const WINDOW: usize = 256 << 10;

/// What stands for a text of which no line can be told from another.
pub(super) const LEFT_OUT: &str =
    "*** (left out by the mask: it holds a value written with escapes)";

/// The most bytes that one byte of a value takes with its escapes: the six of a number,
/// each of them by its number again.
pub(super) const ESCAPED: usize = 36;

/// The numbers of the lines of `text`, in order and apart, that hold a value with
/// escapes which starts before `upto` and does not lie whole within one of `hidden`,
/// the places that the other masks hide there, in order and apart. `lines` asks for the
/// lines of a value too, as [`Sums::spans`] does.
pub(super) fn lines(
    values: &Values,
    sums: Option<&Sums>,
    text: &str,
    lines: bool,
    (upto, hidden): (usize, &[Range<usize>]),
) -> Vec<Range<usize>> {
    let Some(mut found) = places(values, sums, text, lines) else {
        return std::iter::once(0..usize::MAX).collect();
    };
    let mut hidden = hidden.iter().peekable();
    found.retain(|place| {
        let place = place.start as usize..place.end as usize;
        while hidden.next_if(|span| span.end <= place.start).is_some() {}
        let over = |span: &&Range<usize>| span.start <= place.start && place.end <= span.end;
        place.start < upto && !hidden.peek().is_some_and(over)
    });
    lines_of(text, &found)
}

/// The lines of `text` that `places`, in order and apart, stand in.
pub(super) fn lines_of(text: &str, places: &[Range<u32>]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let (mut at, mut line) = (0, 0);
    for place in places {
        let (start, end) = (place.start as usize, place.end as usize);
        line += ends(&text[at..start]);
        let first = line;
        line += ends(&text[start..end]);
        at = end;
        match out.last_mut() {
            Some(last) if first <= last.end => last.end = line + 1,
            _ => out.push(first..line + 1),
        }
    }
    out
}

/// The line ends of `text`.
pub(super) fn ends(text: &str) -> usize {
    text.bytes().filter(|b| *b == b'\n').count()
}

/// `written`, what the other masks wrote for a text, without the lines `found` in it.
/// They write no line end and only take some out. So with `as_many` line ends in both,
/// a line of the one is the line of its number in the other; else all of it is left out.
/// The markers of a key stay, for a reader that goes by them.
pub(super) fn without(found: &[Range<usize>], as_many: bool, written: String) -> String {
    if found.is_empty() {
        return written;
    }
    let mut out = String::with_capacity(written.len().min(1 << 20));
    if !as_many {
        out += LEFT_OUT;
        for line in written.split('\n').filter(|l| !markers(l).is_empty()) {
            out.push('\n');
            out += &stars(line);
        }
        return out;
    }
    let mut found = found.iter().peekable();
    for (n, line) in written.split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        while found.next_if(|lines| lines.end <= n).is_some() {}
        if found.peek().is_some_and(|lines| lines.start <= n) {
            out += &stars(line);
        } else {
            out += line;
        }
    }
    out
}

/// `***` for each run of `line` between the markers of a key. White space alone stays:
/// a footer counts at the start of its line.
pub(super) fn stars(line: &str) -> String {
    let mut out = String::new();
    let (line, end) = match line.strip_suffix('\r') {
        Some(line) => (line, "\r"),
        None => (line, ""),
    };
    let mut from = 0;
    let run = |run: &str, out: &mut String| {
        *out += if run.trim().is_empty() { run } else { "***" };
    };
    for marker in markers(line) {
        // Two markers can share their dashes.
        if marker.range.start > from {
            run(&line[from..marker.range.start], &mut out);
        }
        out += &line[from.max(marker.range.start)..marker.range.end];
        from = marker.range.end;
    }
    run(&line[from..], &mut out);
    out + end
}

/// The places in `text`, in order and apart, of what is there with escapes alone. None
/// where the text is too long to be read.
pub(super) fn places(
    values: &Values,
    sums: Option<&Sums>,
    text: &str,
    lines: bool,
) -> Option<Vec<Range<u32>>> {
    let mut found = Found::default();
    // A mask that is not built shows nothing of a text.
    let Values::Steps(steps) = values else {
        return Some(Vec::new());
    };
    #[cfg(test)]
    if UNREAD.with(std::cell::Cell::get) {
        return Some(Vec::new());
    }
    if !text.contains('\\') || steps.is_empty() && sums.is_none() {
        return Some(Vec::new());
    }
    u32::try_from(text.len()).ok()?;
    let as_came = || {
        // One that nobody sees can stand within an escape too.
        let chars = text.char_indices().filter(|(_, c)| !is_format(*c));
        chars.map(|(at, c)| (c, at as u32, (at + c.len_utf8()) as u32))
    };
    let longest = steps.iter().map(longest);
    let longest = longest.chain(sums.map(Sums::longest)).max().unwrap_or(0);
    let mut look = |read: &str, from: &[u32], to: &[u32]| {
        let mut add = |span: Range<usize>| {
            let place = from[span.start]..to[span.end - 1];
            // What stands there plainly is for the other masks.
            let there = &text[place.start as usize..place.end as usize];
            let plain = there.chars().filter(|c| !is_format(*c));
            if !plain.eq(read[span].chars()) {
                found.add(place);
            }
        };
        for step in steps {
            step.spans(read).into_iter().for_each(&mut add);
        }
        if let Some(sums) = sums {
            sums.spans(read, lines).into_iter().for_each(&mut add);
            sums.form_spans(read).into_iter().for_each(&mut add);
        }
    };
    in_windows(Unescaped::of(as_came(), All), longest, &mut look);
    let twice = Unescaped::of(Unescaped::of(as_came(), All), All);
    in_windows(twice, longest, &mut look);
    // A value can have a backslash and a letter where a text has an escape: `\f` in the
    // name of a folder. Where one stands that few writers use, it is left standing too.
    if ["\\b", "\\f", "\\ud", "\\uD"]
        .iter()
        .any(|rare| text.contains(rare))
    {
        in_windows(Unescaped::of(as_came(), Common), longest, &mut look);
        let twice = Unescaped::of(Unescaped::of(as_came(), Common), Common);
        in_windows(twice, longest, &mut look);
    }
    Some(found.in_order())
}

/// The bytes of the longest value of a step, or more: a pattern is as long as that.
fn longest(step: &Step) -> usize {
    match step {
        Step::Pattern(p) => p.as_str().len(),
        Step::Text(v) => v.len(),
        Step::Form(step) => longest(step),
    }
}

/// A text with its escapes read, once and once more, where it has some.
pub(super) fn read(text: &str) -> Vec<String> {
    #[cfg(test)]
    if UNREAD.with(std::cell::Cell::get) {
        return Vec::new();
    }
    let as_came = || {
        let chars = text.chars().filter(|c| !is_format(*c));
        chars.map(|c| (c, 0, 0))
    };
    let once: String = Unescaped::of(as_came(), All).map(|read| read.0).collect();
    let twice = Unescaped::of(Unescaped::of(as_came(), All), All).map(|read| read.0);
    vec![once, twice.collect()]
}

/// `look` given the characters a window at a time, with the places of each byte. Each
/// window begins with the last `longest` bytes of the one before.
fn in_windows(mut read: impl Iterator<Item = Read>, longest: usize, look: &mut Look) {
    let most = WINDOW.max(longest.saturating_mul(2));
    let (mut text, mut from, mut to) = (String::new(), Vec::new(), Vec::new());
    loop {
        let next = read.next();
        if next.is_none() || text.len() >= most {
            look(&text, &from, &to);
            let cut = text.floor_char_boundary(text.len().saturating_sub(longest));
            text.drain(..cut);
            from.drain(..cut);
            to.drain(..cut);
        }
        let Some((c, start, end)) = next else {
            return;
        };
        text.push(c);
        from.extend(std::iter::repeat_n(start, c.len_utf8()));
        to.extend(std::iter::repeat_n(end, c.len_utf8()));
    }
}

/// Stretches, joined where they meet.
#[derive(Default)]
struct Found {
    places: Vec<Range<u32>>,
    joined: usize,
}

impl Found {
    fn add(&mut self, place: Range<u32>) {
        if let Some(last) = self.places.last_mut() {
            if place.start >= last.start && place.start <= last.end {
                last.end = last.end.max(place.end);
                return;
            }
        }
        if self.places.len() >= 2 * self.joined + 1024 {
            self.join();
        }
        self.places.push(place);
    }

    fn join(&mut self) {
        self.places.sort_unstable_by_key(|place| place.start);
        self.places.dedup_by(|next, last| {
            let meet = next.start <= last.end;
            if meet {
                last.end = last.end.max(next.end);
            }
            meet
        });
        self.joined = self.places.len();
    }

    fn in_order(mut self) -> Vec<Range<u32>> {
        self.join();
        self.places
    }
}

/// Characters with the escapes of a JSON text read, without what an escape stands for
/// that no mask reads.
struct Unescaped<I> {
    from: I,
    ahead: VecDeque<Read>,
    which: Which,
}

/// Which escapes are read: all, or all but `\b`, `\f` and the halves of a pair.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    All,
    Common,
}
use Which::{All, Common};

/// The most characters of an escape: two of `\u` and a number.
const ESCAPE: usize = 12;

impl<I: Iterator<Item = Read>> Unescaped<I> {
    fn of(from: I, which: Which) -> Self {
        let ahead = VecDeque::with_capacity(ESCAPE);
        Unescaped { from, ahead, which }
    }

    fn fill(&mut self, many: usize) {
        while self.ahead.len() < many {
            let Some(read) = self.from.next() else {
                return;
            };
            self.ahead.push_back(read);
        }
    }
}

impl<I: Iterator<Item = Read>> Iterator for Unescaped<I> {
    type Item = Read;

    fn next(&mut self) -> Option<Read> {
        loop {
            self.fill(1);
            let (c, start, end) = self.ahead.pop_front()?;
            if c != '\\' {
                return Some((c, start, end));
            }
            self.fill(ESCAPE - 1);
            let mut after = ['\0'; ESCAPE - 1];
            for (to, read) in after.iter_mut().zip(&self.ahead) {
                *to = read.0;
            }
            let rare = |c: char, more: usize| {
                matches!(c, '\u{8}' | '\u{c}') && more == 1
                    || c == char::REPLACEMENT_CHARACTER
                    || more == ESCAPE - 1
            };
            let found = escape(&after);
            let found = found.filter(|(c, more)| self.which == All || !rare(*c, *more));
            let Some((read, more)) = found else {
                return Some((c, start, end));
            };
            let last = self.ahead.drain(..more).next_back();
            if !is_format(read) {
                return Some((read, start, last.map_or(end, |last| last.2)));
            }
        }
    }
}

/// The character of the escape whose backslash stands before `after`, and how many
/// characters of `after` are of it.
fn escape(after: &[char; ESCAPE - 1]) -> Option<(char, usize)> {
    let c = match after[0] {
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'b' => '\u{8}',
        'f' => '\u{c}',
        c @ ('"' | '/' | '\\' | '\'') => c,
        'u' => return by_number(after),
        _ => return None,
    };
    Some((c, 1))
}

/// The character of an escape by its number, which two of them stand for together where
/// one number has no room for it. One without its other half stands for no character.
fn by_number(after: &[char; ESCAPE - 1]) -> Option<(char, usize)> {
    let hex = |at: usize| {
        let mut digits = after[at..at + 4].iter();
        digits.try_fold(0_u32, |number, c| Some(number * 16 + c.to_digit(16)?))
    };
    let first = hex(1)? as u16;
    let second = hex(7).filter(|_| after[5..7] == ['\\', 'u']);
    let halves = [first, second.unwrap_or(0) as u16];
    match char::decode_utf16(halves).next()? {
        Ok(c) => Some((c, if c.len_utf16() == 2 { 11 } else { 5 })),
        Err(_) => Some((char::REPLACEMENT_CHARACTER, 5)),
    }
}

#[cfg(test)]
thread_local! {
    static UNREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What `run` gives when no escape is read here: the other masks alone.
#[cfg(test)]
pub(super) fn unread<T>(run: impl FnOnce() -> T) -> T {
    UNREAD.with(|unread| unread.set(true));
    let out = run();
    UNREAD.with(|unread| unread.set(false));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_escape_is_read_as_the_character_it_stands_for() {
        for (after, want) in [
            ("n", Some(('\n', 1))),
            ("b", Some(('\u{8}', 1))),
            ("f", Some(('\u{c}', 1))),
            ("u00e9x", Some(('\u{e9}', 5))),
            (r"ud83d\ude00x", Some(('\u{1f600}', 11))),
            (r"ud83dx", Some((char::REPLACEMENT_CHARACTER, 5))),
            (r"ud83d\u0041", Some((char::REPLACEMENT_CHARACTER, 5))),
            (r"ud83d--de00", Some((char::REPLACEMENT_CHARACTER, 5))),
            (r"u0041\ude00", Some(('A', 5))),
            ("u+041", None),
            ("u00", None),
            ("x", None),
            ("", None),
        ] {
            let mut given = ['\0'; ESCAPE - 1];
            given
                .iter_mut()
                .zip(after.chars())
                .for_each(|(to, c)| *to = c);
            assert_eq!(escape(&given), want, "{after}");
        }
    }

    /// What is left of a line that is left out, and of a text of which no line is known.
    #[test]
    fn a_line_left_out_is_stars_between_the_markers_of_a_key() {
        let (open, foot) = (
            "-----BEGIN RSA PRIVATE KEY-----***",
            "-----END RSA PRIVATE KEY-----",
        );
        let shared = "-----END RSA PRIVATE KEY-----BEGIN EC PRIVATE KEY-----***";
        let cases = [
            ("a b".to_string(), "***".to_string()),
            (" ".to_string(), " ".to_string()),
            (format!("a {open}"), format!("***{open}")),
            (format!("{open} b"), format!("{open}***")),
            (
                format!("a {open} b {foot} c"),
                format!("***{open}***{foot}***"),
            ),
            (format!("  {foot} c\r"), format!("  {foot}***\r")),
            (format!("a {shared} b"), format!("***{shared}***")),
        ];
        let first = [0..1; 1];
        for (line, want) in &cases {
            assert_eq!(&without(&first, true, line.clone()), want, "{line:?}");
            let text = format!("{line}\nnext\n{line}");
            assert_eq!(
                without(&first, true, text.clone()),
                format!("{want}\nnext\n{line}")
            );
            let kept = if want.contains("-----") {
                format!("{LEFT_OUT}\n{want}\n{want}")
            } else {
                LEFT_OUT.to_string()
            };
            assert_eq!(without(&first, false, text), kept);
            assert_eq!(&without(&[], false, line.clone()), line);
        }
    }

    /// A value is met wherever a window ends, and stretches that meet are one.
    #[test]
    fn a_window_ends_anywhere_and_places_that_meet_are_one() {
        let step = Step::Pattern(super::super::regex("say \"it\" 4417"));
        let values = Values::Steps(vec![step]);
        let written = r#"say \"it\" 4417"#;
        for before in WINDOW - 30..WINDOW + 5 {
            let text = format!("{}{written}{written} {written}", "a".repeat(before));
            let (at, long) = (before as u32, written.len() as u32);
            let want = [at..at + 2 * long, at + 2 * long + 1..at + 3 * long + 1];
            assert_eq!(
                places(&values, None, &text, false).unwrap(),
                want,
                "{before}"
            );
        }
    }

    /// A value that starts where the kept part of a text ends is behind the cut, and one
    /// that starts a character before is in it.
    #[test]
    fn a_value_counts_from_its_first_character_before_the_cut() {
        let step = Step::Pattern(super::super::regex("say \"it\" 4417"));
        let values = Values::Steps(vec![step]);
        let text = r#"kept say \"it\" 4417"#;
        let found = |upto: usize| lines(&values, None, text, false, (upto, &[]));
        assert!(found(5).is_empty());
        assert_eq!(found(6), [0..1; 1]);
    }
}
