//! The mask reads a text as the programs that show it do, without the
//! characters they leave out. Every value here is made up.

use super::whole::{masked_ways, Hidden};
use super::{secret_masks, sums, sums_line_of};
use crate::testing::{spread, spread_by};
use crate::text::disarm;

const GIVEN: &str = "Zq9xLm2Pw8RtYb4K";
const LINES: &str = "first-half-4417\nsecond-half-9026";

/// The texts to hide, each alone in a text: a token by its shape, two given
/// values, an assignment and a private address.
fn secrets() -> [String; 5] {
    [
        "ghp_abcdefghijklmnopqrstuvwxyz0123456789".into(),
        GIVEN.into(),
        LINES.into(),
        "MY_TOKEN=made-up-9w".into(),
        [10, 1, 2, 3].map(|n: u8| n.to_string()).join("."),
    ]
}

/// A text as it is wanted: what a later reading hides is stars, whatever it is.
fn starred(plain: &str) -> String {
    let names = ["[private address]", "[privateaddress]"];
    names
        .iter()
        .fold(plain.to_string(), |s, name| s.replace(name, "***"))
}

/// The text in each way out, by the values and by their sums alone.
fn ways(text: &str, most: usize) -> Vec<Hidden> {
    ways_of(&[GIVEN, LINES].map(String::from), text, most)
}

fn ways_of(values: &[String], text: &str, most: usize) -> Vec<Hidden> {
    let given = secret_masks(std::iter::empty(), values);
    let none = secret_masks(std::iter::empty(), &[]);
    let sums = sums::parse(&sums_line_of(values, &[6; 16])).expect("the values are taken");
    let mut all = masked_ways(&given.whole, None, given.longest, text, most);
    all.extend(masked_ways(
        &none.whole,
        Some(&sums),
        given.longest,
        text,
        most,
    ));
    all
}

#[test]
fn a_value_is_hidden_with_any_character_that_is_left_out_later() {
    for secret in secrets() {
        let plain = ways(&format!("at {secret} it"), 4000);
        let all = spread(&secret);
        // The list itself is asked, and it names these.
        for c in ['\0', '\u{1b}', '\u{85}', '\u{ad}', '\u{2028}', '\u{2029}'] {
            assert!(all.iter().any(|(named, _)| *named == c), "{c:?}");
        }
        for (c, within) in all {
            for (out, plain) in ways(&format!("at {within} it"), 4000).iter().zip(&plain) {
                let way = out.way;
                let shown = disarm(&out.out);
                // One line has a space for a control character, and it stays.
                if c.is_control() && way.starts_with("one_line") {
                    assert!(!shown.contains(&secret), "{way}, {c:?}: {shown}");
                } else {
                    assert_eq!(starred(&shown), starred(&plain.out), "{way}, {c:?}");
                }
            }
        }
    }
}

/// A comment leaves out the returns too.
#[test]
fn a_value_is_hidden_with_returns_that_are_left_out_later() {
    let left_out = |s: &str| disarm(s).replace('\r', "");
    for secret in secrets() {
        let plain = ways(&format!("at {secret} it"), 4000);
        for between in ["\r", "\r\u{2028}", "\0\r"] {
            let text = format!(
                "at {} it",
                secret.split("").collect::<Vec<_>>().join(between)
            );
            for (out, plain) in ways(&text, 4000).iter().zip(&plain) {
                if !out.way.starts_with("one_line") {
                    let shown = starred(&left_out(&out.out));
                    assert_eq!(shown, starred(&plain.out), "{}, {between:?}", out.way);
                }
            }
        }
    }
}

/// The places of both readings are hidden, each with its own mark.
#[test]
fn what_each_reading_hides_is_hidden_at_its_place() {
    let address = &secrets()[4];
    for c in ['\u{2028}', '\u{2029}'] {
        // With the digit before it the address is a longer number.
        let text = format!("2{c}{address} and Zq9xLm2P{c}w8RtYb4K");
        for out in ways(&text, 4000) {
            let want = format!("2{c}[private address] and ***");
            let want: String = want.chars().filter(|c| (out.keep)(*c)).collect();
            assert_eq!(out.out, want, "{}", out.way);
        }
    }
}

#[test]
fn a_text_with_nothing_to_hide_stays_as_it_came() {
    for text in [
        "\u{1b}[31mred\u{1b}[0m and \u{1b}[1mbold\u{1b}[0m\n",
        " 10%\r 55%\r100%\r\ndone\r\n",
        "a\u{2028}b\u{2029}c\0d\u{85}e\tf",
        // Behind the header of a key stands nothing but white space.
        "-----BEGIN RSA PRIV\u{2028}ATE KEY-----\r\n\n",
        "-----BEGIN RSA PRIV\u{2028}ATE KEY-----\n-----END RSA PRIVATE KEY-----\n",
    ] {
        for out in ways(text, 4000) {
            let as_came: String = out.line.chars().filter(|c| (out.keep)(*c)).collect();
            assert_eq!(out.out, as_came, "{}", out.way);
        }
    }
    // What stands beside a hidden place stays too, such as a colour, and so does
    // the name that is written for an address.
    let [token, _, _, _, address] = &secrets();
    for (text, want) in [
        (
            format!("\u{1b}[31m{GIVEN}\u{1b}[0m\r\n"),
            "\u{1b}[31m***\u{1b}[0m\r\n",
        ),
        (
            format!("\u{1b}[31m {address} \u{1b}[0m"),
            "\u{1b}[31m [private address] \u{1b}[0m",
        ),
        (format!("{token}\u{1b}{GIVEN}"), "ghp_***\u{1b}***"),
    ] {
        for out in ways(&text, 4000).iter().filter(|out| out.way == "text") {
            assert_eq!(out.out, want);
        }
    }
}

/// Two values with a character between them are one value without it. Both are
/// hidden as the text came, so the character stays.
#[test]
fn a_character_between_two_hidden_places_stays() {
    let two = ["Hq7vNc3Xs9Jd", "Tb4LpWm8Zx6R"];
    let values = [two[0].to_string(), two[1].to_string(), two.concat()];
    for c in ['\u{2028}', '\u{1b}'] {
        for out in ways_of(&values, &two.join(&c.to_string()), 4000) {
            if out.way == "text" {
                assert_eq!(out.out, format!("***{c}***"));
            }
        }
    }
}

/// The text with nothing left in it that a comment leaves out.
fn as_shown(out: &Hidden) -> String {
    disarm(&out.out).replace('\r', "")
}

/// Each character that is left out later, and whether a line has a space for it.
const LEFT_OUT: [(char, bool); 3] = [('\u{2028}', false), ('\u{1b}', true), ('\r', true)];

#[test]
fn no_part_of_a_value_stands_where_a_text_is_cut() {
    for (c, spaced) in LEFT_OUT {
        let text = format!("at {} it", spread_by(GIVEN, c));
        for most in 1..text.chars().count() + 2 {
            let ways = ways(&text, most);
            for out in ways
                .iter()
                .filter(|w| !(spaced && w.way.starts_with("one_line")))
            {
                let shown = as_shown(out);
                assert!(
                    !shown.contains("Zq"),
                    "{}, {c:?} to {most}: {shown}",
                    out.way
                );
            }
        }
    }
}

/// A text that takes `bytes` of what is read and shows little: a password.
fn small(bytes: usize) -> String {
    let (head, tail) = ("https://robot:", "@host/ ");
    let rest = bytes - head.len() - tail.len();
    format!("{head}{}{tail}", "7".repeat(rest))
}

/// The end of what is read of a long text stands inside a password, a value
/// and one of two lines, each with characters that are left out later.
#[test]
fn no_part_of_a_value_stands_where_the_reading_of_a_text_ends() {
    // A number of its own: with another bound this law looks at no place.
    let keep = 4096;
    let rest = "z ".repeat(4000);
    for (c, spaced) in LEFT_OUT {
        let url = format!("https://robot:Zq{c}{}@host/", "8".repeat(40));
        for value in [url, spread_by(GIVEN, c), spread_by(LINES, c)] {
            for at in 1..value.len() {
                let text = format!("{}{value} {rest}", small(keep - at));
                for out in ways(&text, 200) {
                    if spaced && out.way.starts_with("one_line") {
                        continue;
                    }
                    let shown = as_shown(&out);
                    assert!(shown.starts_with("https:"), "{}: {shown}", out.way);
                    for part in ["Zq", "fir", "441", "sec"] {
                        assert!(!shown.contains(part), "{}, {c:?} at {at}: {shown}", out.way);
                    }
                }
            }
        }
    }
}

/// A value of two lines that is far wider than it is long, over the same place.
/// What is wider still leaves nothing of the text.
#[test]
fn a_value_is_as_long_as_it_is_shown_where_the_reading_of_a_text_ends() {
    let keep = 4096;
    let rest = "z ".repeat(4000);
    let mut whole = 0;
    for (c, spaced) in LEFT_OUT {
        for many in [7, 11, 40, 400] {
            let between = c.to_string().repeat(many);
            let value = LINES.split("").collect::<Vec<_>>().join(&between);
            for at in (1..value.len()).step_by(1 + value.len() / 97) {
                let at = value.floor_char_boundary(at);
                if at + 40 > keep {
                    continue;
                }
                let text = format!("{}{value} {rest}", small(keep - at));
                for out in ways(&text, 200) {
                    if spaced && out.way.starts_with("one_line") {
                        continue;
                    }
                    let shown = as_shown(&out);
                    whole += usize::from(shown.starts_with("https:"));
                    for part in ["fir", "441", "sec", "902"] {
                        assert!(
                            !shown.contains(part),
                            "{}, {many} {c:?} at {at}: {shown}",
                            out.way
                        );
                    }
                }
            }
        }
    }
    assert!(whole > 0, "no text was kept");
}

/// Past the most that is read for each byte, nothing of the text is kept.
#[test]
fn a_value_wider_than_what_is_read_leaves_nothing_of_the_text() {
    let keep = 4096;
    let value = format!("hEad-5521\n{}", "k7".repeat(54));
    let rest = "z ".repeat(20_000);
    for (c, spaced) in LEFT_OUT {
        // The first line ends before the room does, and the value far behind it.
        let many = 200 / c.len_utf8();
        let between = c.to_string().repeat(many);
        let wide = value.split("").collect::<Vec<_>>().join(&between);
        let first = wide.find('\n').unwrap();
        assert!(first + 40 < keep && wide.len() > 5 * keep);
        for at in (first + 1..keep - 40).step_by(211) {
            let at = wide.floor_char_boundary(at);
            let text = format!("{}{wide} {rest}", small(keep - at));
            for out in ways_of(std::slice::from_ref(&value), &text, 200) {
                if spaced && out.way.starts_with("one_line") {
                    continue;
                }
                let shown = as_shown(&out);
                for part in ["hEad", "5521", "k7k7"] {
                    assert!(!shown.contains(part), "{}, {c:?} at {at}: {shown}", out.way);
                }
            }
        }
    }
}

/// A long run is shown when its cut end is far behind what is shown, and what
/// is left out later makes nothing far.
#[test]
fn what_is_left_out_later_does_not_count_behind_a_long_run() {
    let run = "u".repeat(50_000);
    for c in ['\u{2028}', '\u{2029}'] {
        let between = c.to_string().repeat(40);
        let wide = GIVEN.split("").collect::<Vec<_>>().join(&between);
        for letters in 12..16 {
            let text = format!("{}{wide}{run}", small(4096 - letters * 121));
            for out in ways(&text, 250).iter().filter(|out| out.way == "text") {
                let shown = as_shown(out);
                assert!(shown.starts_with("https://robot:***@host/"), "{shown}");
                assert!(!shown.contains("Zq"), "{letters} letters: {shown}");
            }
        }
    }
}
