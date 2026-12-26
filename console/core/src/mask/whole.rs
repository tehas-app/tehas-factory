//! A text of a run made one line or one word, for a record, a page or a
//! database, with nothing of a secret left in it. The order is one: find the
//! values in the text as it came, hide them, make the text one line, mask that
//! line as [`mask`] does, filter it, and cut it. A program that filters or
//! cuts first gives the mask a text it cannot read any more.
//!
//! The mask holds a value with the line ends the environment gave it, and the
//! text may show it with others: with returns, escaped inside a JSON text, or
//! as spaces. So the text is read in each such form. No form is chosen: each
//! is searched whole, on the text as it came, and what any of them finds is
//! hidden at its place in the text. One form's find cannot take another's
//! away.
//!
//! The masks of a line run after that, and a value hidden first can take away
//! what one of them knows its own find by. So they also run on the line with
//! nothing hidden before them, and a word shown more often than there is
//! hidden too. The line then shows no word that they hide by themselves.
//!
//! The text read is bounded, and so are the forms, so a text costs what its
//! size at most allows, whatever stands in it.

use super::{
    held_spans_by, is_format, mask_with, model_values, secret_env_vars, secret_list, sums::Sums,
    Values, ENV_SECRETS, SUMS,
};
use crate::grammar::APPROVAL_HOWS;
use crate::outcome::STATUSES;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::LazyLock;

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
fn published(s: &str) -> bool {
    s.split(':')
        .all(|w| STATUSES.contains(&w) || APPROVAL_HOWS.contains(&w) || OTHER_WORDS.contains(&w))
}

/// The values a program hides, and the longest of them in bytes.
#[derive(Clone, Copy)]
struct Held<'a> {
    values: &'a Values,
    sums: Option<&'a Sums>,
    longest: usize,
}

fn held() -> Held<'static> {
    static LONGEST: LazyLock<usize> = LazyLock::new(|| {
        let list = secret_list(secret_env_vars().into_iter(), &model_values());
        list.whole.iter().map(String::len).max().unwrap_or(0)
    });
    let sums = SUMS.get();
    Held {
        values: &ENV_SECRETS.whole,
        sums,
        longest: (*LONGEST).max(sums.map_or(0, Sums::longest)),
    }
}

/// A text as one masked line of about `most` characters, which the caller
/// filters and cuts: enough of the text is read for them.
pub fn one_line(text: &str, most: usize) -> String {
    masked_by(held(), text, most)
}

/// The same for a program with masks of its own: `masks` gives a line as they
/// all leave it, [`super::mask`] among them.
pub fn one_line_by(text: &str, most: usize, masks: &dyn Fn(&str) -> String) -> String {
    line_by(held(), text, most, masks)
}

/// A name or another word of a run: masked, filtered by `keep` and cut at
/// `most` characters. None when it has no character `keep` takes, and
/// [`WITHHELD`] when the mask left none, or could not be built.
pub fn word(text: &str, keep: fn(char) -> bool, most: usize) -> Option<String> {
    word_by(held(), text, keep, most)
}

fn masked_by(held: Held, text: &str, most: usize) -> String {
    line_by(held, text, most, &|line| mask_with(held.values, line))
}

fn line_by(held: Held, text: &str, most: usize, masks: &dyn Fn(&str) -> String) -> String {
    let masks = |line: &str| {
        #[cfg(test)]
        tests::passed(line.len());
        masks(line)
    };
    let (line, hidden) = joined(held, text, most);
    match hidden {
        None => masks(&line),
        Some(hidden) => no_more_than(&masks(&hidden), &masks(&line)),
    }
}

/// `line` with each word hidden that it shows more often than `other` does,
/// alone or inside another word.
fn no_more_than(line: &str, other: &str) -> String {
    let in_word = |c: char| c.is_alphanumeric();
    let shown = |s: &str, w: &str| s.matches(w).count();
    let more: BTreeSet<&str> = line
        .split(|c| !in_word(c))
        .filter(|w| !w.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|w| shown(line, w) > shown(other, w))
        .collect();
    let mut out = String::with_capacity(line.len());
    let mut from = 0;
    while from < line.len() {
        let rest = &line[from..];
        let word = rest.starts_with(in_word);
        let len = rest.find(|c| in_word(c) != word).unwrap_or(rest.len());
        let part = &rest[..len];
        out.push_str(if more.contains(part) { "***" } else { part });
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
        Values::Steps(_) => filtered(&masked_by(held, text, most)),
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

/// The kept part of a text as one line, and the same with its values hidden
/// when it has any.
fn joined(held: Held, text: &str, most: usize) -> (String, Option<String>) {
    // A value that starts in the kept part ends in the part that is read, so
    // it is found whole.
    let keep = room(most);
    let read = keep.saturating_add(held.longest.saturating_mul(STRETCH) + 64);
    let cut = text.len() > read;
    let text = if cut {
        &text[..text.floor_char_boundary(read)]
    } else {
        text
    };
    let hidden = hidden(held, text);
    let end = if cut {
        end_of_kept(text, keep, &hidden)
    } else {
        text.len()
    };
    if end == 0 && !text.is_empty() {
        return ("***".to_string(), None);
    }
    let one_line = |part: &str| -> String {
        part.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect()
    };
    let line = one_line(&text[..end]);
    if hidden.is_empty() {
        return (line, None);
    }
    let mut out = String::with_capacity(end);
    let mut from = 0;
    for span in hidden.iter().take_while(|s| s.start < end) {
        out += &one_line(&text[from..span.start]);
        out += "***";
        from = span.end;
    }
    out += &one_line(&text[from.min(end)..end]);
    (line, Some(out))
}

/// Where the kept part of a longer text ends: before the last white space in
/// it, so no token is cut in two and shown in part because the mask does not
/// know its half; or behind the hidden value that stands there. 0 when it has
/// no white space, and then none of it is kept.
fn end_of_kept(text: &str, keep: usize, hidden: &[Range<usize>]) -> usize {
    let over = |at: usize| hidden.iter().find(|s| s.start <= at && at < s.end);
    let keep = text.floor_char_boundary(keep);
    if let Some(span) = over(keep) {
        return span.end;
    }
    let at = text[..keep].rfind(char::is_whitespace).unwrap_or(0);
    over(at).map_or(at, |span| span.end)
}

/// The places of `text` to hide, in order and apart: each value in any form.
fn hidden(held: Held, text: &str) -> Vec<Range<usize>> {
    let mut spans: Vec<Range<usize>> = Vec::new();
    for form in forms(text) {
        #[cfg(test)]
        tests::passed(form.text.len());
        let found = held_spans_by(held.values, held.sums, &form.text);
        spans.extend(found.into_iter().map(|s| form.place(s)));
    }
    spans.sort_by_key(|s| s.start);
    let mut apart: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        match apart.last_mut() {
            Some(last) if span.start < last.end => last.end = last.end.max(span.end),
            _ => apart.push(span),
        }
    }
    apart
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
fn forms(text: &str) -> Vec<Form> {
    let mut read = vec![Form::of(text)];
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

    /// The text without its format characters, as the mask reads one.
    fn of(text: &str) -> Form {
        Self::by(text, |c| (!is_format(c)).then_some(c))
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

    fn spaced(&self) -> Form {
        let mut out = Form::default();
        for (c, place) in self.chars() {
            out.push(if c.is_control() { ' ' } else { c }, place);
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

#[cfg(test)]
mod tests {
    use super::super::secret_values;
    use super::*;
    use std::cell::Cell;

    thread_local! {
        /// The passes over a text since the last look, and their bytes.
        static PASSED: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }

    pub(super) fn passed(bytes: usize) {
        PASSED.with(|p| p.set((p.get().0 + 1, p.get().1 + bytes)));
    }

    const TWO: &str = "first-half-4417\nsecond-half-9026";
    const RETURNS: &str = "upper-part-2210\r\nlower-part-8834";
    const WRITTEN: &str = r"left-part-5508\nright-part-6619";
    const DOCUMENT: &str = "{\n  \"password\": \"inner-1203\",\n  \"account\": \"robot-3345\"\n}";
    const SIGNS: &str = "Tr0ub4dor!&3x$zz9";

    fn values() -> Values {
        let vars = [
            ("A_SECRET", TWO),
            ("B_SECRET", RETURNS),
            ("C_SECRET", WRITTEN),
            ("D_SECRET", DOCUMENT),
            ("E_SECRET", SIGNS),
            ("F_SECRET", r"dom\table-5521"),
            ("G_SECRET", "wide open door"),
        ];
        let vars = vars.map(|(k, v)| (k.to_string(), v.to_string()));
        secret_values(vars.into_iter(), &[])
    }

    fn with<T>(run: impl Fn(Held) -> T) -> T {
        let values = values();
        run(Held {
            values: &values,
            sums: None,
            longest: 64,
        })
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
        // One that ends inside another's place.
        let text = "wide open door-first-half-4417\r\nsecond-half-9026.";
        assert_eq!(line(text), "***-***.");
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
        let unbuilt = Held {
            values: &Values::Unbuilt,
            sums: None,
            longest: 0,
        };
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

    /// A text's cost is bounded by what is asked for, not by its size or by
    /// what stands in it: so many passes, and so many bytes.
    #[test]
    fn a_text_of_any_size_takes_a_bounded_number_of_passes() {
        let mut deep = TWO.to_string();
        for _ in 0..12 {
            deep = serde_json::to_string(&deep).unwrap();
        }
        let read = room(200) + 64 * STRETCH + 64;
        for unit in [&deep, r"password=a\/b ", "x\r\n\\n ", "a", "\n", r"\n"] {
            let text = unit.repeat(5_000_000 / unit.len());
            PASSED.with(|p| p.set((0, 0)));
            line(&text);
            let (passes, bytes) = PASSED.with(Cell::get);
            assert!(passes <= 17, "{passes} passes");
            // A line end written as two characters is the most a form grows.
            assert!(bytes <= 17 * 2 * read, "{bytes} bytes");
        }
    }

    #[test]
    fn the_bound_of_a_text_leaves_no_part_of_a_value_or_a_token() {
        let keep = room(10);
        let escaped = TWO.replace('\n', r"\\n");
        let token = "ghp_abcdefghijklmnopqrstuvwxyz123456";
        for value in [TWO, &escaped, token, SIGNS, "wide\topen\tdoor"] {
            for at in (keep - 90..keep + 4).chain(keep + 380..keep + 460) {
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
        // One run without white space has no place to be cut at.
        assert_eq!(line(&"a".repeat(50_000)), "***");
    }
}
