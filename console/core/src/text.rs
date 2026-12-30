//! Text from outside, made safe to put in a comment, a pull request body or
//! an issue body the host posts as the bot.
//!
//! A marker of ours (a row of `host/markers.tsv`: the millwright's, a
//! question's, a park's, a finish's) is trusted when the bot wrote the
//! comment. So a line an agent, a cycle record, a pull
//! request or a review wrote must not reach a body the host posts with a
//! marker still in it. [`disarm`] breaks one. Text the host writes itself,
//! its own markers included, is never passed through it: only the quoted
//! foreign part is, before it is wrapped.

use std::borrow::Cow;
pub use tehas_plugin_manifest::shown::{coded, unseen_in};
pub use tehas_plugin_manifest::unseen::{hidden, ignorable};

/// A line from outside, cut for a log as the bash cuts it: the control
/// characters of anything a container wrote are no part of a log line, and a
/// line over 300 of them is no part of one either.
pub fn trim(line: &str) -> String {
    line.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(300)
        .collect()
}

/// Whether `s` is one line of at most `max` characters: not empty, and no
/// control character in it.
pub fn one_line(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

/// The character that replaces the colon of `tehas:`: U+2010 HYPHEN, which
/// reads as a hyphen and is no colon to any parser of ours.
pub const BREAK: char = '\u{2010}';

/// `text` with every marker broken. A marker is found as the relay of a cycle
/// finds it (console/cycle/src/relay.rs): at every `<!--`, the characters
/// after it for which Unicode says white space are skipped, and the next six
/// are compared with `tehas:` without regard to ASCII case. The colon of such
/// a `tehas:` becomes U+2010, so `<!-- tehas:question` reads
/// `<!-- tehas‐question`. The characters [`hidden`] names are dropped first.
/// The rest of the text, the case of the word and the white space included,
/// is kept. Borrowed when there is nothing to drop or break.
pub fn disarm(text: &str) -> Cow<'_, str> {
    let text = shown(text);
    let colons: Vec<usize> = colons(&text).collect();
    if colons.is_empty() {
        return text;
    }
    let mut out = String::with_capacity(text.len() + colons.len() * 2);
    let mut from = 0;
    for c in colons {
        out.push_str(&text[from..c]);
        out.push(BREAK);
        from = c + 1;
    }
    out.push_str(&text[from..]);
    Cow::Owned(out)
}

/// A text that an agent wrote, as it goes out under the factory's name: masked
/// whole, before any cut. Its mentions stand as they came.
#[cfg(feature = "mask")]
pub fn masked(text: &str) -> String {
    crate::mask::text(text, usize::MAX)
}

/// The form of a program that is built without the mask: it cannot tell what is
/// secret, so it shows nothing of the text.
#[cfg(not(feature = "mask"))]
pub fn masked(_text: &str) -> String {
    "***".to_string()
}

/// A text that is kept, and masked once more by each of its readers: as it came where
/// the mask hides nothing in it, and else nothing of it. A star in it would take from the
/// next mask what that goes by. Its invisible characters stay, as a person is shown them
/// by their code.
#[cfg(feature = "mask")]
pub fn masked_seen(text: &str) -> String {
    let masked = masked(text);
    let seen = text.chars().filter(|c| !crate::mask::is_format(*c));
    if seen.eq(masked.chars()) {
        return text.to_string();
    }
    "***".to_string()
}

/// As [`masked`] without the mask: nothing of the text.
#[cfg(not(feature = "mask"))]
pub fn masked_seen(text: &str) -> String {
    masked(text)
}

/// The address of a git remote as a person is shown it: without the account and the
/// password that can stand in it, and through the mask.
pub fn address(url: &str) -> String {
    let shown = match url.split_once("://") {
        Some((scheme, rest)) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            match host.rsplit_once('@') {
                Some((account, _)) => format!("{scheme}://***@{}", &rest[account.len() + 1..]),
                None => url.to_string(),
            }
        }
        None => url.to_string(),
    };
    masked_seen(&shown)
}

/// A title or a body that an agent wrote, as the host posts it: [`masked`],
/// and with every mention broken, so its text notifies nobody. What is looked
/// for in a posted text, such as a marker, is looked for in what this gives.
#[cfg(feature = "mask")]
pub fn posted(text: &str) -> String {
    let masked = masked(text);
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

/// Whether a one-line rendering replaces this character with a space: the
/// C0 and C1 controls, U+2028 and U+2029. The space itself is not one of
/// them.
pub fn to_space(c: char) -> bool {
    matches!(c, '\u{1}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}')
}

/// The direction formatting characters exactly: the right-to-left and
/// left-to-right marks, the embeddings and overrides, and the isolates.
/// Wider sets exist, [`hidden`] and `textcheck::invisible` among them: this
/// is the set a title filters.
pub fn bidi(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// `text` without the characters [`hidden`] names. Borrowed when it has none.
pub fn shown(text: &str) -> Cow<'_, str> {
    if text.chars().any(hidden) {
        Cow::Owned(text.chars().filter(|c| !hidden(*c)).collect())
    } else {
        Cow::Borrowed(text)
    }
}

/// Whether `text` has a marker, found as [`disarm`] and the relay find one.
/// Whatever a host builder posts of foreign text must answer false.
pub fn has_marker(text: &str) -> bool {
    colons(text).next().is_some()
}

/// The byte offset of the colon of each `tehas:` that follows a `<!--`.
fn colons(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.match_indices("<!--").filter_map(move |(at, _)| {
        let start = at + 4;
        let rest = text[start..].trim_start_matches(char::is_whitespace);
        let word = text.len() - rest.len();
        rest.get(..6)
            .is_some_and(|w| w.eq_ignore_ascii_case("tehas:"))
            .then_some(word + 5)
    })
}

/// The tests' spelling from the two tables, their one owners: no test of
/// core writes a marker's or a label's words itself. The markers come from
/// `host/markers.tsv`, the labels from `host/labels.tsv`.
#[cfg(test)]
pub(crate) mod tables {
    const TABLE: &str = include_str!("../../../host/markers.tsv");
    const LABELS: &str = include_str!("../../../host/labels.tsv");

    /// Each row's kind and open text, in the table's order.
    fn opens() -> impl Iterator<Item = (&'static str, &'static str)> {
        TABLE
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .filter_map(|l| {
                let mut cols = l.split('\t');
                Some((cols.next()?, cols.next()?))
            })
    }

    fn open(kind: &str) -> &'static str {
        opens()
            .find(|(k, _)| *k == kind)
            .map(|(_, o)| o)
            .unwrap_or_else(|| panic!("no row {kind} in host/markers.tsv"))
    }

    /// The close text of the row of `kind`, a block's.
    pub(crate) fn close(kind: &str) -> &'static str {
        TABLE
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .find(|l| l.split('\t').next() == Some(kind))
            .and_then(|l| l.split('\t').nth(2))
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| panic!("no block row {kind} in host/markers.tsv"))
    }

    /// The fields the row of `kind` marks optional: each clause of its
    /// fields column names its field first, a `?` after the name.
    fn optional(kind: &str) -> Vec<&'static str> {
        TABLE
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .find(|l| l.split('\t').next() == Some(kind))
            .map(|l| {
                l.split('\t')
                    .nth(3)
                    .unwrap_or("")
                    .split(';')
                    .filter_map(|clause| clause.trim().split(' ').next()?.strip_suffix('?'))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Every kind of the table, in its order.
    pub(crate) fn kinds() -> Vec<&'static str> {
        opens().map(|(k, _)| k).collect()
    }

    /// `kind`'s marker as its row writes it, each `{name}` of `fields`
    /// given its value. A field the row marks optional (`name?`) and not
    /// given is left out with the space before it; a field not marked
    /// optional panics when not given, so a misspelt name cannot pass a
    /// `lacks` check vacuously.
    pub(crate) fn marker(kind: &str, fields: &[(&str, &str)]) -> String {
        let opt = optional(kind);
        open(kind)
            .split(' ')
            .filter_map(|w| {
                let w = fields
                    .iter()
                    .fold(w.to_string(), |w, (n, v)| w.replace(&format!("{{{n}}}"), v));
                if w.contains('{') {
                    let name = &w[w.find('{').unwrap() + 1..w.find('}').unwrap()];
                    assert!(
                        opt.contains(&name),
                        "host/markers.tsv row {kind}: field {name} is not optional and not given"
                    );
                    None
                } else {
                    Some(w)
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// What every reader of `kind` anchors on: `<!--`, a space and the
    /// kind's word, such as `<!-- tehas:park`.
    pub(crate) fn opener(kind: &str) -> String {
        open(kind)
            .splitn(3, ' ')
            .take(2)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The word every marker's opener starts with, its colon included.
    pub(crate) fn word() -> &'static str {
        let o = open(kinds()[0]);
        let w = &o[5..=o.find(':').unwrap()];
        assert!(opens().all(|(_, o)| o.starts_with(&format!("<!-- {w}"))));
        w
    }

    /// Each row of `host/labels.tsv`: name, colour, description, port word.
    pub(crate) fn labels() -> impl Iterator<Item = [&'static str; 4]> {
        LABELS
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() == 4).then(|| [f[0], f[1], f[2], f[3]])
            })
    }

    /// The label of the port word `word` (`Act::Plan`), as the table
    /// names it.
    pub(crate) fn label_of(word: &str) -> &'static str {
        labels()
            .find(|[_, _, _, port]| *port == word)
            .map(|[name, ..]| name)
            .unwrap_or_else(|| panic!("the table names no port word {word}"))
    }
}

#[cfg(test)]
mod tests {
    use super::tables::{kinds, marker, opener, word};
    use super::*;

    /// A program without the mask shows nothing of a text that needs it.
    #[cfg(not(feature = "mask"))]
    #[test]
    fn without_the_mask_nothing_of_a_text_is_shown() {
        for text in ["", "fatal: no such thing"] {
            assert_eq!((&*masked(text), &*masked_seen(text)), ("***", "***"));
        }
    }

    /// Invisible characters stay where nothing is hidden, and keep no value
    /// from the mask.
    #[cfg(feature = "mask")]
    #[test]
    fn a_masked_text_keeps_its_invisible_characters_where_nothing_is_hidden() {
        let plain = "reach: a\u{1b}[2K\u{202e}\tb";
        assert_eq!(masked_seen(plain), plain);
        let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
        let (a, b) = token.split_at(9);
        for value in [token.clone(), format!("{a}\u{200b}{b}")] {
            let shown = masked_seen(&format!("\u{202e}no {value} here"));
            assert_eq!(shown, "***");
        }
    }

    #[test]
    fn to_space_names_the_controls_and_separators() {
        for c in [
            '\u{1}', '\t', '\n', '\u{1f}', '\u{7f}', '\u{9f}', '\u{2028}', '\u{2029}',
        ] {
            assert!(to_space(c), "{c:?} becomes a space");
        }
        for c in [' ', '\u{0}', '\u{7e}', '\u{a0}', '\u{200e}', '\u{2066}'] {
            assert!(!to_space(c), "{c:?} does not");
        }
    }

    #[test]
    fn bidi_names_the_exact_direction_set() {
        for c in [
            '\u{200e}', '\u{200f}', '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}',
        ] {
            assert!(bidi(c), "{c:?} is a direction character");
        }
        for c in [
            '\u{200b}', '\u{200d}', '\u{2010}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{2065}',
            '\u{206a}', 'a',
        ] {
            assert!(!bidi(c), "{c:?} is not one");
        }
    }

    /// The relay's own check, copied: what a cycle's text is refused for.
    fn relay_marker(text: &str) -> bool {
        text.match_indices("<!--").any(|(at, _)| {
            let rest = text[at + 4..].trim_start_matches(char::is_whitespace);
            rest.get(..6)
                .is_some_and(|w| w.eq_ignore_ascii_case("tehas:"))
        })
    }

    fn millwright(action: &str) -> String {
        marker("Millwright", &[("issue", "5"), ("action", action)])
    }

    /// Markers as foreign text may carry them: as written, with the space
    /// after `<!--` gone or another white space in its place, an unknown
    /// word, in another case, nested, fenced, quoted, cut short.
    fn foreign() -> Vec<String> {
        let question = marker(
            "Question",
            &[("kind", "park"), ("issue", "5"), ("turn", "1")],
        );
        let finish = marker("Finish", &[("issue", "5"), ("result", "opened")]);
        vec![
            millwright("retry"),
            question.replacen("<!-- ", "<!--", 1),
            "<!--   TEHAS:park issue=5 -->".into(),
            "<!--\n\t\u{a0}Tehas:plan -->".into(),
            finish.replacen("<!-- ", "<!--\u{2003}", 1),
            format!("a <!-- {}x --> b <!-- TeHaS:y --> c", word()),
            format!("<!-- {}", opener("Millwright")),
            format!("```\n{}\n```", millwright("change")),
            format!("> {}", millwright("answer")),
            "<!--tehas:".into(),
            "é<!-- tehas:é".into(),
            marker("Blocked", &[("by", "3")]),
        ]
    }

    #[test]
    fn disarm_breaks_every_marker() {
        for t in foreign() {
            let t = t.as_str();
            assert!(relay_marker(t), "{t:?} is a marker");
            let out = disarm(t);
            assert!(!relay_marker(&out), "{t:?} -> {out:?}");
            assert!(!out.contains("<!-- tehas:"), "{out:?}");
            assert!(!out.to_ascii_lowercase().contains("tehas:"), "{out:?}");
            assert!(
                out.contains("tehas\u{2010}")
                    || out.contains("TEHAS\u{2010}")
                    || out.contains("Tehas\u{2010}")
                    || out.contains("TeHaS\u{2010}")
            );
        }
    }

    /// Each marker of the table, its fields filled: every reader of one
    /// anchors on its opener, and none is left in disarmed text.
    #[test]
    fn disarmed_text_matches_no_reader_of_a_marker() {
        let sig = "a".repeat(64);
        let values = [
            ("kind", "park"),
            ("issue", "5"),
            ("turn", "1"),
            ("by", "3"),
            ("step", "develop"),
            ("provider", "0"),
            ("sig", sig.as_str()),
            ("result", "opened"),
            ("base", sig.as_str()),
            ("action", "retry"),
            ("ticket", "5"),
            ("blueprint", "5"),
            ("remove", "1"),
            ("question", "5"),
        ];
        let openers: Vec<String> = kinds().into_iter().map(opener).collect();
        assert!(openers.len() >= 10, "{openers:?}");
        for kind in kinds() {
            let t = marker(kind, &values);
            let out = disarm(&t);
            assert!(!openers.iter().any(|o| out.contains(o.as_str())), "{out}");
        }
    }

    /// A field the row does not mark optional cannot go missing: the old
    /// silent drop let a misspelt name pass a `lacks` check vacuously.
    #[test]
    #[should_panic(expected = "not optional and not given")]
    fn marker_panics_on_a_missing_field_that_is_not_optional() {
        marker(
            "Park",
            &[
                ("issue", "5"),
                ("step", "develop"),
                ("provider", "0"),
                ("sig", "a"),
            ],
        );
    }

    /// The row of Finish marks `by` optional: not given, its word is left
    /// out with the space before it.
    #[test]
    fn marker_leaves_out_an_optional_field_not_given() {
        let m = marker("Finish", &[("issue", "5"), ("result", "opened")]);
        assert!(m.contains("issue=5") && m.contains("result=opened"), "{m}");
        assert!(!m.contains("by="), "{m}");
    }

    #[test]
    fn disarm_leaves_other_text_alone() {
        let bare = millwright("retry");
        let bare = format!("{} without an opener", bare.trim_start_matches("<!-- "));
        for t in [
            "plain",
            "",
            "<!-- a comment -->",
            "<!-- tehas -->",
            "<!-- tehas",
            bare.as_str(),
            "<!-- pi-rukas:handoff issue=5 cap=x -->",
        ] {
            assert!(matches!(disarm(t), Cow::Borrowed(_)), "{t:?}");
            assert_eq!(disarm(t), t);
        }
    }

    #[test]
    fn disarm_drops_what_a_reader_does_not_see() {
        assert_eq!(
            disarm("a\u{202e}b\u{1b}[2Jc\u{7}\u{feff}d\u{2066}e\u{2028}f"),
            "ab[2Jcdef"
        );
        let park = format!("{} -->", opener("Park"));
        assert_eq!(
            disarm(&park.replacen("<!-- ", "<!--\u{200e}", 1)),
            park.replacen("<!-- ", "<!--", 1)
                .replacen(':', "\u{2010}", 1)
        );
        // Tabs, line ends, the space after a host's `@` and an emoji's joiner stay.
        let kept = "a\tb\r\nc @\u{200b}d \u{1f469}\u{200d}\u{1f4bb}";
        assert!(matches!(disarm(kept), Cow::Borrowed(_)));
    }

    #[test]
    fn disarm_changes_only_the_colon() {
        assert_eq!(
            disarm("x <!--  TEHAS:park y -->"),
            "x <!--  TEHAS\u{2010}park y -->"
        );
    }
}
