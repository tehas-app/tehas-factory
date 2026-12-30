//! A text that a reader filters to some characters: masked as it came and as the
//! reader will have it, and shown only when the two agree. And what is shown holds no
//! held value, both read alike, also with other characters between those of the value
//! that the reading drops, as long as it leaves enough of them: see [`holds`].

use super::whole::{one_line, published, with_escapes_read, word, WITHHELD};
use super::{ENV_SECRETS, SHORTEST_SECRET};

/// A text as one word: masked as it came, then filtered to the characters of `keep`,
/// then cut, and given whole or not at all. "" when it has no such character, and
/// [`WITHHELD`] for one that is not given. The factory's own words come out as they
/// are.
pub fn whole_word(s: &str, keep: fn(char) -> bool, most: usize) -> String {
    agreed(s, keep, most, &|s, most| {
        word(s, keep, most).unwrap_or_default()
    })
}

/// The start of `s` with at most `most` characters of `keep`.
pub fn first(s: &str, keep: fn(char) -> bool, most: usize) -> &str {
    let mut kept = s.char_indices().filter(|(_, c)| keep(*c));
    kept.nth(most).map_or(s, |(at, _)| &s[..at])
}

/// What the readers of a word in a record keep of it, each a set of its own: a
/// cap's, without `/`; a step's, without `:` too; and a kind's.
const LATER: [fn(char) -> bool; 3] = [
    |c| c != '/',
    |c| c != '/' && c != ':',
    |c| c.is_ascii_lowercase() || c == '-',
];

/// What `made` gives of the text, when each reading of it agrees, and else
/// [`WITHHELD`]. A reading is the characters of `keep`, its lines joined
/// without the blanks at their ends, or with one between them. It agrees when
/// the mask leaves it as it is, or leaves what `made` does but for the blanks.
/// A word, whose `keep` has no blank, is given whole or not at all, and is read
/// as each of [`LATER`] too. A text longer than `most` shows nothing that stood
/// behind its first `most` characters of `keep`. None shows a value that is held, as
/// [`holds`] reads both.
pub fn agreed(
    s: &str,
    keep: fn(char) -> bool,
    most: usize,
    made: &dyn Fn(&str, usize) -> String,
) -> String {
    let word = !keep(' ');
    let filtered = s.chars().all(keep);
    let head = first(s, keep, most);
    let long = head.len() < s.len();
    let made_of = |s: &str| match made(s, most) {
        whole if long && !word => in_both(whole, &made(head, most)),
        whole => whole,
    };
    // More than is read for `most` characters, so what stands at their end is
    // read whole. The cut comes last.
    let read = most.saturating_mul(16).max(4096).saturating_add(1 << 16);
    let text = &s[..s.floor_char_boundary(read)];
    let kept = |s: &str| -> String { s.chars().filter(|c| keep(*c)).collect() };
    let left = |s: &str| kept(s).replace(' ', "");
    let masked = made(text, usize::MAX);
    // A word is given whole or not at all, so it is read as it came.
    let given = if word { text } else { &masked };
    let own = word && published(s);
    if !own && holds_a_value(given, keep) {
        return WITHHELD.to_string();
    }
    if filtered && !word {
        return made_of(s);
    }
    let shown = left(&masked);
    let mut agreed = !word || shown == left(text);
    if !filtered {
        let lines: Vec<String> = text.split('\n').map(|l| kept(l).trim().into()).collect();
        for reading in [lines.concat(), lines.join(" ")] {
            let masked = left(&one_line(&reading, usize::MAX));
            agreed &= masked == left(&reading) || (!word && masked == shown);
        }
    }
    let clean = |s: &str| one_line(s, usize::MAX) == s;
    // A word of the factory's own that is also a value is not clean, and stays.
    if word && agreed && clean(&kept(text)) {
        agreed = LATER.iter().all(|later| {
            let reading: String = kept(text).chars().filter(|c| later(*c)).collect();
            clean(&reading)
        });
    }
    if agreed {
        made_of(s)
    } else {
        WITHHELD.to_string()
    }
}

/// Whether a text that is given to a reader of the characters of `keep` holds a value
/// of the mask still, however its characters are parted.
pub fn holds_a_value(text: &str, keep: fn(char) -> bool) -> bool {
    holds(&ENV_SECRETS.all, text, keep)
}

/// Whether `text` holds one of the values when both are read alike: without white
/// space and control characters; by letters and digits alone; as the characters of
/// `keep` but the blanks; and a word as each of [`LATER`] too. An escape in the text is
/// read as the character it stands for as well. A reading that leaves fewer characters
/// of a value than the shortest that is held has tells nothing, and is not asked.
fn holds(values: &[String], text: &str, keep: fn(char) -> bool) -> bool {
    let visible = |c: char| !c.is_whitespace() && !c.is_control();
    let of_reader = |c: char| keep(c) && c != ' ';
    let later = LATER.iter().filter(|_| !keep(' '));
    let later = later.map(|later| move |c: char| keep(c) && later(c));
    let texts = with_escapes_read(text);
    let read_as = |reads: &dyn Fn(char) -> bool| {
        let as_read = |s: &str| s.chars().filter(|c| reads(*c)).collect::<String>();
        let texts: Vec<String> = texts.iter().map(|text| as_read(text)).collect();
        let most = texts.iter().map(String::len).max().unwrap_or(0);
        values.iter().any(|value| {
            let short = value.chars().filter(|c| reads(*c)).take(SHORTEST_SECRET);
            if short.count() < SHORTEST_SECRET {
                return false;
            }
            let value = as_read(value);
            value.len() <= most && texts.iter().any(|text| text.contains(&value))
        })
    };
    let mut later = later.map(|reads| read_as(&reads));
    read_as(&visible)
        || read_as(&char::is_alphanumeric)
        || read_as(&of_reader)
        || later.any(|holds| holds)
}

/// The start that `whole` and `head` have in common, and the stars that `whole`
/// has there.
fn in_both(whole: String, head: &str) -> String {
    let same = |((_, a), b): &((usize, char), char)| a == b;
    let common = whole.char_indices().zip(head.chars()).take_while(same);
    let mut end = common.last().map_or(0, |((at, c), _)| at + c.len_utf8());
    if whole[end..].starts_with("***") {
        end += 3;
    }
    if end == 0 || whole == WITHHELD {
        return WITHHELD.to_string();
    }
    whole[..end].to_string()
}
