//! No way out of the mask shows a place of a text that the masks alone hide,
//! or where a value stands. The texts are made up here, the same on every run,
//! and so is every value in them.

use super::whole::{masked_ways, Hidden};
use super::{
    mask_by, mask_lines_by, read, secret_masks, sums, sums_line_of, without_format, KeyState,
    Masks, Values,
};
use crate::testing::{cut_shows_no_more, shows_no_more};

/// Where a text is cut: far behind its end, and inside it.
const MOST: [usize; 3] = [4000, 5, 40];

const NAMES: [&str; 2] = ["[private address]", "[private name]"];

/// Values and a text. The value of the first three stands over the name of an
/// assignment, and what the assignment holds stands in the value too, or reads
/// as what a mask writes.
const CASES: [(&str, &str); 8] = [
    (
        "first-9w\r\npart-4417\nMY_TO",
        "a first-9w\npart-4417\nMY_TOKEN=!-+-!/%$ b",
    ),
    (
        "first-9w\r\npart-4417\nMY_TO",
        "a first-9w\npart-4417\nMY_TOKEN=[part] b",
    ),
    ("qKEN=9w+\r\nx7\nMY_TO", "a qKEN=9w+\nx7\nMY_TOKEN=9w b"),
    (
        "first-9w\r\npart-4417\nMY_TO",
        "a first-9w\npart-4417\nMY_TOKEN=9w b",
    ),
    (
        "part-4417\nMY_TO",
        "a part-4417\\nMY_TOKEN=!-+-! part-4417 b",
    ),
    (
        "one-4417\r\npass@h",
        "a one-4417\npass@ho\u{200b}st one-4417 b",
    ),
    (
        "first-9w\r\npart-4417\n-----BEGIN RSA",
        "a first-9w\r\npart-4417\r\n-----BEGIN RSA PRIVATE KEY-----\u{200b}",
    ),
    ("one-4417\nhttps://u:pa", "a one-4417\r\nhttps://u:pa55@h b"),
];

const PARTS: [&str; 16] = [
    "opt=",
    "KEN=",
    "first",
    "9w",
    "!-",
    "part-4417",
    " ",
    "[part]",
    "x7",
    "+",
    "\"",
    "***",
    "\u{200b}",
    "TOKEN=",
    "é",
    ": ",
];

/// What a mask wrote, with stars alone where it left a text out and said so.
pub(super) fn without_notice(out: &str) -> String {
    use super::escapes::LEFT_OUT;
    if out.len() > 3 && LEFT_OUT.starts_with(out) {
        return "***".to_string();
    }
    let out = out.replace(&format!("{LEFT_OUT}\n"), "***");
    out.replace(LEFT_OUT, "***").replace(super::KEY_END, "***")
}

struct Numbers(u64);

impl Numbers {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn made(&mut self, parts: &[&str], least: usize, most: usize) -> String {
        let n = least + self.below(most - least);
        (0..n).map(|_| parts[self.below(parts.len())]).collect()
    }
}

/// Two values that end in the start of what a mask knows a secret by, and a
/// text that shows them with other line ends and goes on with the rest of it.
fn made_up(numbers: &mut Numbers) -> (Vec<String>, String) {
    const SPLIT: [[&str; 2]; 8] = [
        ["MY_TO", "KEN="],
        ["pass@h", "ost "],
        ["https://us", "er:pass-9w@host/ "],
        ["pass", "word: "],
        ["Bea", "rer first9wpart4417 "],
        [" 10.", concat!("1.", "2.3 ")],
        ["-----BEGIN RSA", " PRIVATE KEY-----"],
        ["ghp_ABCDEFGH", "IJKLMNOPQRSTUVWXYZ0123456789 "],
    ];
    const ENDS: [&str; 6] = ["\n", "\r\n", "\r", r"\n", r"\r\n", " "];
    let mut values = Vec::new();
    let mut text = "a ".to_string();
    for _ in 0..2 {
        let [start, rest] = SPLIT[numbers.below(SPLIT.len())];
        let lines = [
            format!("q7{}", numbers.made(&PARTS, 2, 5)),
            numbers.made(&PARTS, 1, 4),
            start.to_string(),
        ];
        let ends = [["\n", "\n"], ["\r\n", "\n"], ["\r\n", "\r\n"]][numbers.below(3)];
        let end = ENDS[numbers.below(ENDS.len())];
        values.push([&lines[0], ends[0], &lines[1], ends[1], &lines[2]].concat());
        text += &lines.join(end);
        text += rest;
        text += &numbers.made(&PARTS, 1, 4);
        text += [" ", "\n", " b "][numbers.below(3)];
    }
    (values, text)
}

/// The ways out that show more at a place than the masks alone, or show a
/// value, each with what it wrote.
fn broken(
    masks: &Masks,
    values: [&Values; 2],
    sums: Option<&sums::Sums>,
    text: &str,
) -> Vec<String> {
    let [whole, by_line] = values;
    let mut broken = Vec::new();
    // `most` is where the way out was cut, if it was.
    let mut check =
        |way: &str, most: usize, keep: fn(char) -> bool, line: &str, out: &str, than: &str| {
            // Its own words for a text that it leaves out show nothing.
            let out = &without_notice(out);
            // An entry has no returns, and a mask reads no format character.
            let read = |s: &str| -> String {
                let s = without_format(s).replace('\r', "");
                s.chars().filter(|c| keep(*c)).collect()
            };
            // Nor does any way write one.
            let unread = out.contains(super::is_format);
            let names = NAMES.map(read);
            let names = names.each_ref().map(String::as_str);
            let cut = out.chars().count() == most;
            let holds = if cut {
                cut_shows_no_more
            } else {
                shows_no_more
            };
            if unread || !holds(&read(line), &read(out), &read(than), &names) {
                broken.push(format!(
                    "{way} to {most}: {out:?}\n  for {than:?}\n  of {text:?}"
                ));
            }
        };
    let alone = |run: &dyn Fn() -> String| {
        super::line_end_tests::WITHOUT_FORMS.with(|w| w.set(true));
        let out = super::escapes::unread(run);
        super::line_end_tests::WITHOUT_FORMS.with(|w| w.set(false));
        out
    };
    let entries = |parts: &[&str]| {
        let mut state = KeyState::new();
        let mut write = |part: &&str| state.mask_entry_by(whole, sums, part);
        parts.iter().map(&mut write).collect::<Vec<_>>().join("\n")
    };
    let half = text.floor_char_boundary(text.len() / 2);
    let (one, two) = text.split_at(half);
    let stream = || {
        let mut out = Vec::new();
        read::in_pieces(whole, sums, masks.reach, text, &mut out);
        String::from_utf8(out).unwrap()
    };
    let lines: Vec<String> = text.split('\n').map(String::from).collect();
    let log = || {
        let mask = |line: &str| mask_by(by_line, sums, line, true);
        mask_lines_by(&lines, &mask).0.join("\n")
    };
    let mask = |s: &str| mask_by(whole, sums, s, false);
    let ways: [(&str, &dyn Fn() -> String); 5] = [
        ("mask", &|| mask(text)),
        ("entry", &|| entries(&[text])),
        ("two entries", &|| entries(&[one, two])),
        ("stream", &stream),
        ("lines", &log),
    ];
    for (way, run) in ways {
        let line = match way {
            "two entries" => &format!("{one}\n{two}"),
            _ => text,
        };
        check(way, usize::MAX, |_| true, line, &run(), &alone(run));
    }
    let longest = masks.longest;
    let ways = |most| masked_ways(whole, sums, longest, text, most);
    for (most, ways) in MOST
        .iter()
        .flat_map(|m| ways(*m).into_iter().map(|w| (*m, w)))
    {
        let Hidden {
            way,
            line,
            out,
            held,
            keep,
        } = ways;
        // The masks on the line as it came, and with the values hidden first.
        check(way, most, keep, &line, &out, &alone(&|| mask(&line)));
        check(way, most, keep, &line, &out, &alone(&|| mask(&held[0])));
        // A key's header stands as it is written, in a value too.
        if !text.contains("-----") {
            check(way, most, keep, &line, &out, &held[1]);
        }
    }
    broken
}

fn broken_with(values: &[String], text: &str) -> Vec<String> {
    let masks = secret_masks(std::iter::empty(), values);
    let none = secret_masks(std::iter::empty(), &[]);
    let sums = sums::parse(&sums_line_of(values, &[6; 16])).expect("the values are taken");
    let mut all = broken(&masks, [&masks.whole, &masks.lines], None, text);
    let by_sums = broken(&masks, [&none.whole, &none.lines], Some(&sums), text);
    all.extend(by_sums.into_iter().map(|b| format!("sums, {b}")));
    all
}

#[test]
fn a_value_over_what_a_mask_knows_a_secret_by_shows_no_place_more() {
    let mut found = Vec::new();
    for (value, text) in CASES {
        found.extend(broken_with(&[value.to_string()], text));
    }
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
}

/// The ways out that a program shows with a place in them that the masks hide
/// of the text without the characters it leaves out.
fn broken_when_shown(values: &[String], text: &str) -> Vec<String> {
    let masks = secret_masks(std::iter::empty(), values);
    let ways = |text: &str| masked_ways(&masks.whole, None, masks.longest, text, MOST[0]);
    let hidden = crate::text::hidden;
    let programs: [fn(char) -> bool; 2] = [hidden, |c| c == '\r' || crate::text::hidden(c)];
    let mut broken = Vec::new();
    for (n, left_out) in programs.into_iter().enumerate() {
        let without = |s: &str| s.chars().filter(|c| !left_out(*c)).collect::<String>();
        for (at, out) in ways(text).into_iter().enumerate() {
            let one_line = out.way.starts_with("one_line");
            if one_line && n > 0 {
                continue;
            }
            // A line has a space for a control character, which stays.
            let stays = |c: char| !left_out(c) || one_line && c.is_control();
            let as_shown: String = text.chars().filter(|c| stays(*c)).collect();
            // By its places alone: a line that is left out whole has none to compare.
            let as_shown = &super::escapes::unread(|| ways(&as_shown))[at];
            let line: String = as_shown.line.chars().filter(|c| (out.keep)(*c)).collect();
            let shown = without(&without_notice(&out.out));
            let names = NAMES.map(|name| name.replace(|c| !(out.keep)(c), ""));
            let names = names.each_ref().map(String::as_str);
            if !shows_no_more(&line, &shown, &without_notice(&as_shown.out), &names) {
                broken.push(format!(
                    "{}: {shown:?}\n  for {:?}\n  of {text:?}",
                    out.way, as_shown.out
                ));
            }
        }
    }
    broken
}

/// The same texts with characters in them that are left out later. No place is
/// shown that the masks hide of the text as it came, or as it will be shown.
#[test]
fn no_way_out_shows_a_place_that_the_masks_hide_of_what_is_shown_later() {
    const LEFT_OUT: [&str; 8] = [
        "\u{2028}", "\u{2029}", "\0", "\u{1b}", "\u{85}", "\r", "\u{ad}", "\u{202e}",
    ];
    let mut numbers = Numbers(0x2828_1b1b_1234_7777);
    let mut found = Vec::new();
    for _ in 0..400 {
        let (values, mut text) = made_up(&mut numbers);
        for _ in 0..1 + numbers.below(6) {
            let at = text.floor_char_boundary(numbers.below(text.len()));
            text.insert_str(at, LEFT_OUT[numbers.below(LEFT_OUT.len())]);
        }
        let mut broken = broken_with(&values, &text);
        broken.extend(broken_when_shown(&values, &text));
        found.extend(
            broken
                .into_iter()
                .map(|b| format!("{b}\n  with {values:?}")),
        );
    }
    found.sort_by_key(String::len);
    let first = found[..found.len().min(6)].join("\n");
    assert!(found.is_empty(), "{}, the shortest:\n{first}", found.len());
}

#[test]
fn no_way_out_shows_a_place_that_the_masks_alone_hide() {
    let mut numbers = Numbers(0x5151_7777_1234_9999);
    let mut found = Vec::new();
    for _ in 0..400 {
        let (values, text) = made_up(&mut numbers);
        let broken = broken_with(&values, &text);
        found.extend(
            broken
                .into_iter()
                .map(|b| format!("{b}\n  with {values:?}")),
        );
    }
    found.sort_by_key(String::len);
    let first = found[..found.len().min(4)].join("\n");
    assert!(found.is_empty(), "{}, the shortest:\n{first}", found.len());
}
