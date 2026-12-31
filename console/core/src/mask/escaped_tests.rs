//! A value that stands with the escapes of a JSON text leaves nothing of its line, at
//! every mask, and every other line is as the masks leave it by what stands there. Every
//! value here is made up.

use super::escapes::{self, ends};
use super::{
    as_it_stands, mask_by, mask_lines_by, read, secret_list, secret_masks, summed, sums, whole,
    KeyState, Masks,
};
use std::time::{Duration, Instant};

const VALUES: [&str; 7] = [
    "pa\"ss wo\"rd-4417",
    "caf\u{e9} au lait-4417",
    "back\\slash-4417 b",
    "wide \u{1f600} opened-4417",
    "tab\tbed-4417/value",
    "plain-value-4417",
    "\"-in quotes-4417\\",
];
const HEADER: &str = "-----BEGIN RSA PRIVATE KEY-----";
const FOOTER: &str = "-----END RSA PRIVATE KEY-----";
const BODY: &str = "MIIBOgIBAAJBAKj34GkxFhD90vcNLYLInFEX6Ppy1tPf";

/// A text as the stream leaves it, read and written in pieces.
fn in_pieces(
    values: &super::Values,
    sums: Option<&sums::Sums>,
    reach: usize,
    text: &str,
) -> String {
    let mut out = Vec::new();
    read::in_pieces(values, sums, reach, text, &mut out);
    String::from_utf8(out).unwrap()
}

/// Each character as `\u` and its number where `asked`, else as it is.
fn numbered(s: &str, upper: bool, asked: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if !asked(c) {
            out.push(c);
            continue;
        }
        for unit in c.encode_utf16(&mut [0; 2]) {
            out += &if upper {
                format!("\\u{unit:04X}")
            } else {
                format!("\\u{unit:04x}")
            };
        }
    }
    out
}

fn json(s: &str) -> String {
    let text = serde_json::to_string(s).unwrap();
    text[1..text.len() - 1].to_string()
}

/// The ways in which a JSON text can write a value.
fn written(value: &str) -> Vec<(&'static str, String)> {
    let ascii = |upper| numbered(&json(value), upper, |c| !c.is_ascii());
    let special = |c: char| !c.is_ascii_alphanumeric() && c != ' ' && c != '-';
    let all = |s: &str| numbered(s, false, |_| true);
    vec![
        ("json", json(value)),
        ("ascii", ascii(false)),
        ("ascii, upper", ascii(true)),
        ("slash", json(value).replace('/', "\\/")),
        ("by number", numbered(value, false, special)),
        ("all by number", numbered(value, true, |_| true)),
        ("json in json", json(&json(value))),
        ("ascii in json", json(&ascii(false))),
        ("numbers in json", json(&all(value))),
        ("numbers of numbers", all(&all(value))),
        (
            "backslashes by number",
            numbered(&json(value), false, |c| c == '\\'),
        ),
    ]
}

/// The masks of values as text, and of the same as sums alone.
struct Two {
    masks: Masks,
    none: Masks,
    sums: sums::Sums,
}

impl Two {
    fn of(values: &[String]) -> Two {
        let named = || values.iter().map(|v| ("A_SECRET".to_string(), v.clone()));
        let line = summed(secret_list(named(), &[]), &[6; 16]);
        Two {
            masks: secret_masks(named(), &[]),
            none: secret_masks(std::iter::empty(), &[]),
            sums: sums::parse(&line).expect("the values are taken"),
        }
    }

    fn each(&self) -> [(&Masks, Option<&sums::Sums>); 2] {
        [(&self.masks, None), (&self.none, Some(&self.sums))]
    }
}

/// A text at each door: its name, what the masks write by what stands there, and what
/// the door gives.
fn doors(two: &Two, text: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for (masks, sums) in two.each() {
        let Masks { whole, lines, .. } = masks;
        let given: Vec<String> = text.split('\n').map(String::from).collect();
        let by_line = |mask: &dyn Fn(&str) -> String| mask_lines_by(&given, mask).0.join("\n");
        let longest = masks.longest.max(sums.map_or(0, sums::Sums::longest));
        let as_whole = as_it_stands(whole, sums, text, false);
        let mut found = vec![
            ("text", as_whole.clone(), mask_by(whole, sums, text, false)),
            (
                "lines",
                by_line(&|l| as_it_stands(lines, sums, l, true)),
                by_line(&|l| mask_by(lines, sums, l, true)),
            ),
            (
                "entry",
                KeyState::new().entry_as_it_stands(whole, sums, text).text,
                KeyState::new().mask_entry_by(whole, sums, text),
            ),
            (
                "stream",
                as_whole,
                in_pieces(whole, sums, masks.reach, text),
            ),
        ];
        found.extend(whole::both((whole, sums, longest), text, 4000));
        let by = if sums.is_some() { ", sums" } else { "" };
        out.extend(
            found
                .into_iter()
                .map(|(d, old, new)| (format!("{d}{by}"), old, new)),
        );
    }
    out
}

fn starred(line: &str) -> String {
    let first = std::iter::once(0..1).collect::<Vec<_>>();
    escapes::without(&first, true, line.to_string())
}

/// Whether `new` stands for the line `old` that is left out: stars and its markers, or
/// what the entry of a file says beside them of the end of a key.
fn stands_for(old: &str, new: &str) -> bool {
    let of_key = new.strip_prefix(super::KEY_END);
    new == starred(old)
        || new == "***-----"
        || of_key.is_some_and(|rest| rest.is_empty() || rest == starred(old))
}

/// Whether `new` is `old` but for lines that are left out. How many are, or None.
fn left_out(old: &str, new: &str) -> Option<usize> {
    if ends(old) != ends(new) {
        return None;
    }
    let mut out = 0;
    for (old, new) in old.split('\n').zip(new.split('\n')) {
        if old != new {
            out += 1;
            if !stands_for(old, new) {
                return None;
            }
        }
    }
    Some(out)
}

/// Whether `new` says that the whole of `old` is left out, with its markers alone, or
/// as an entry of a file, which keeps its lines.
fn all_left_out(old: &str, new: &str) -> bool {
    if let Some(entry) = new.strip_prefix(&format!("{}\n", escapes::LEFT_OUT)) {
        let mut lines = old.split('\n').zip(entry.split('\n'));
        if ends(old) == ends(entry) && lines.all(|(old, new)| stands_for(old, new)) {
            return true;
        }
    }
    let mut lines = new.split('\n');
    lines
        .next()
        .is_some_and(|l| l.starts_with("*** (left out by the mask"))
        && lines.eq(old
            .split('\n')
            .filter(|l| l.contains("-----BEGIN ") || l.contains("-----END "))
            .map(starred)
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str))
}

/// Each value in each way at each door: its line is gone, or the value is at its place,
/// and the lines beside it stay.
#[test]
fn a_value_is_hidden_in_every_way_that_a_json_text_writes_it() {
    let (mut lines, mut places) = (0, 0);
    for value in VALUES {
        let two = Two::of(&[value.to_string()]);
        for (way, shown) in written(value) {
            if shown == value {
                continue;
            }
            for (before, after) in [("at ", " end"), ("{\"a\":\"at ", "\",\"b\":1}")] {
                let text = format!("one\n{before}{shown}{after}\ntwo");
                for (door, _, got) in doors(&two, &text) {
                    let told = || format!("{door}, {way}: {text:?}\n{got:?}");
                    if got == "one\n***\ntwo" || got == "***" {
                        lines += 1;
                        continue;
                    }
                    let want = format!("one\n{before}***{after}\ntwo").replace('\n', " ");
                    assert_eq!(got.replace('\n', " "), want, "{}", told());
                    assert!(door.contains("line"), "{}", told());
                    places += 1;
                }
            }
        }
    }
    assert!(lines > 900 && places > 100, "{lines} and {places}");
}

/// A value over several lines marks each line that it touches, with its line ends as
/// escapes or as they are.
#[test]
fn a_value_of_several_lines_leaves_none_of_the_lines_it_touches() {
    let value = "alpha \"4417\"\nbeta 9026\ngamma \"1183\"";
    let two = Two::of(&[value.to_string()]);
    let quoted = value.replace('"', "\\\"");
    let text = format!("one\nat {quoted} end\ntwo\nat {} end\nthree", json(value));
    let mut seen = 0;
    for (door, _, got) in doors(&two, &text) {
        if ["text", "entry", "stream"]
            .iter()
            .any(|d| door.starts_with(d))
        {
            assert_eq!(got, "one\n***\n***\n***\ntwo\nat *** end\nthree", "{door}");
            seen += 1;
        }
        for part in ["4417", "9026", "1183"] {
            assert!(!got.contains(part), "{door}: {got:?}");
        }
    }
    assert_eq!(seen, 6);
}

/// The end of a line that is left out stays as it was, its return too.
#[test]
fn a_line_that_is_left_out_keeps_its_return() {
    let two = Two::of(&[VALUES[0].to_string()]);
    let text = format!("one\r\nat {} end\r\ntwo", json(VALUES[0]));
    let mut seen = 0;
    for (door, _, got) in doors(&two, &text) {
        if ["text", "lines", "stream"]
            .iter()
            .any(|d| door.starts_with(d))
        {
            assert_eq!(got, "one\r\n***\r\ntwo", "{door}");
            seen += 1;
        }
    }
    assert_eq!(seen, 6);
}

/// A line is left out where the place of another value covers the start of one alone.
#[test]
fn a_value_that_is_hidden_in_part_leaves_none_of_its_line() {
    let (short, long) = ("pa\"ss-4417", "pa\"ss-4417\u{8}ob-9026");
    let two = Two::of(&[short.to_string(), long.to_string()]);
    let text = "one\nat pa\\\"ss-4417\\bob-9026 end";
    for (door, _, got) in doors(&two, text) {
        assert!(!got.contains("9026"), "{door}: {got:?}");
    }
    // The short one alone is hidden at its place there.
    let two = Two::of(&[short.to_string()]);
    let several = doors(&two, "at pa\\\"ss-4417 end");
    let several = several.iter().find(|(door, ..)| door == "several lines");
    assert_eq!(several.unwrap().2, "at *** end");
}

/// The same where the place hides the end alone, or the middle.
#[test]
fn a_value_that_reaches_over_either_edge_of_a_hidden_one_leaves_none_of_its_line() {
    let inner = "4417\"tail-9026";
    for (value, shown) in [
        ("corp\u{8}ob4417\"tail-9026", "corp\\bob4417\\\"tail-9026"),
        ("4417\"tail-9026\u{c}rank", "4417\\\"tail-9026\\frank"),
        (
            "ob\u{8}4417\"tail-9026\u{c}in",
            "ob\\b4417\\\"tail-9026\\fin",
        ),
    ] {
        let two = Two::of(&[inner.to_string(), value.to_string()]);
        for (door, old, got) in doors(&two, &format!("one\nat {shown} end")) {
            assert!(got == "one\n***" || got == "***", "{door}: {got:?}");
            // The inner one has a place of its own, and the outer one reaches over it.
            let part = ["corp", "rank", "ob\\b", "fin"]
                .iter()
                .any(|p| old.contains(p));
            assert!(part, "{door}: {old:?}");
        }
    }
}

/// A find and the places that are hidden are of one text and one cut: wherever the kept
/// part of a longer text ends, no part of a value is shown, also where a long run is
/// read a second time with an end of its own.
#[test]
fn a_find_across_the_cut_of_a_text_shows_no_part_of_its_value() {
    let value = "corp\u{8}ob4417\"tail-9026";
    let shown = "corp\\bob4417\\\"tail-9026";
    let two = Two::of(&[value.to_string(), "4417\"tail-9026".to_string()]);
    let keep = 4096;
    let mut seen = 0;
    for at in keep - shown.len() - 4..keep + 4 {
        // With white space around it, and as the start of a run without any.
        for (before, after) in [
            ("- ".repeat(at / 2), " z".repeat(4000)),
            (format!("{} ", "7".repeat(at)), "u".repeat(50_000)),
            ("x".repeat(at), "u".repeat(50_000)),
        ] {
            let text = format!("{before}{shown}{after}");
            for (masks, sums) in two.each() {
                let longest = masks.longest.max(two.sums.longest());
                for (door, old, new) in whole::both((&masks.whole, sums, longest), &text, 200) {
                    for part in ["corp", "ob44", "4417", "tail", "9026"] {
                        assert!(!new.contains(part), "{door} at {at}: {part}");
                    }
                    let gone = new.is_empty() || new.starts_with("***");
                    assert!(old.starts_with(&new) || gone, "{door} at {at}: {new:.80}");
                    seen += 1;
                }
            }
        }
    }
    assert!(seen > 300, "{seen}");
}

/// The kept part can end within a value that has a blank in it, and a long run can hold
/// one at its start, which is shown by the second reading alone.
#[test]
fn a_value_that_the_kept_part_ends_in_or_a_long_run_begins_with_is_not_shown() {
    let two = Two::of(&["corp\u{8}ob pass tail-9026".to_string()]);
    let shown = "corp\\bob pass tail-9026";
    let keep = 4096;
    let mut texts = Vec::new();
    for at in keep - shown.len() - 2..keep + 2 {
        // A password takes the room before it, so what follows it is shown.
        let (head, tail) = ("https://robot:", "@host/ ");
        let before = "7".repeat(at - head.len() - tail.len());
        texts.push(format!("{head}{before}{tail}{shown}{}", " z".repeat(4000)));
    }
    let run = Two::of(&["corp\u{8}ob-pass-9026".to_string()]);
    let start = format!("corp\\bob-pass-9026{}", "u".repeat(50_000));
    let cases = texts.iter().map(|text| (&two, text));
    let mut old_shows = [0, 0];
    for (two, text) in cases.chain(std::iter::once((&run, &start))) {
        for (masks, sums) in two.each() {
            let longest = masks.longest.max(two.sums.longest());
            for (door, old, new) in whole::both((&masks.whole, sums, longest), text, 200) {
                for part in ["corp", "ob ", "pass", "tail", "9026"] {
                    assert!(!new.contains(part), "{door}: {part} in {new:.90}");
                }
                old_shows[usize::from(text == &start)] += usize::from(old.contains("corp"));
            }
        }
    }
    // Without the reading of escapes the piece is met in both.
    assert!(old_shows.iter().all(|n| *n > 0), "{old_shows:?}");
}

/// What a record is given of a text is what the other masks give, or it is withheld.
#[test]
fn a_word_and_a_line_of_a_record_are_as_the_other_masks_give_them_or_withheld() {
    let name = "a_word_and_a_line_of_a_record_are_as_the_other_masks_give_them_or_withheld";
    let values = [
        "pa\"ss wo-4417",
        "corp\u{8}ob/4417",
        "lan\u{1f600}tern-9026",
    ];
    let named = |n: usize| format!("MADEUP_{n}_SECRET");
    // The mask reads the environment once, so the law has a program of its own.
    if std::env::var(named(0)).as_deref() != Ok(values[0]) {
        let mut program = std::process::Command::new(std::env::current_exe().unwrap());
        program.args(["--exact", &format!("mask::escaped_tests::{name}")]);
        program.env("HOME", "/nonexistent");
        for (n, value) in values.iter().enumerate() {
            program.env(named(n), value);
        }
        let out = program.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let in_word = |c: char| c.is_ascii_alphanumeric() || "_.:-".contains(c);
    let in_line = |c: char| c.is_ascii_alphanumeric() || " _.,:;/()=+-".contains(c);
    let made =
        |s: &str, most: usize| super::first(&super::one_line(s, most), in_line, most).to_string();
    let given = |text: &str| {
        [
            super::whole_word(text, in_word, 200),
            super::agreed(text, in_line, 200, &made),
        ]
    };
    // A value as it stands is hidden, and the rest of the line is given.
    let [word, line] = given("at pa\"ss wo-4417 end \"of\" it");
    assert_eq!(word, "withheld");
    let given_beside = line.starts_with("at ") && line.ends_with(" end \"of\" it");
    assert!(given_beside, "{line}");
    // One that is parted beside its escapes is read as its reader has it.
    assert_eq!(given("la n\\ud83d\\ude00tern-9026"), ["withheld"; 2]);
    let mut seed = 0x9026;
    let (mut same, mut withheld) = (0, 0);
    for _ in 0..4000 {
        let mut text = String::new();
        for _ in 0..1 + drawn(&mut seed, 5) {
            let value = values[drawn(&mut seed, values.len())];
            let ways = written(value);
            let way = &ways[drawn(&mut seed, ways.len())].1;
            text += match drawn(&mut seed, 8) {
                0 => value,
                1..=3 => way,
                4 => "MADEUP_TOKEN=",
                5 => " step ",
                6 => "\n",
                _ => "token@=",
            };
        }
        let old = escapes::unread(|| given(&text));
        for (old, new) in old.into_iter().zip(given(&text)) {
            assert!(
                new == old || new == "withheld",
                "{text:?}\nold {old:?}\nnew {new:?}"
            );
            if new == old {
                same += 1;
            } else {
                withheld += 1;
            }
        }
    }
    assert!(same > 500 && withheld > 500, "{same} and {withheld}");
}

/// A value that was given with returns is met with them as escapes.
#[test]
fn a_value_with_returns_is_hidden_with_its_returns_as_escapes() {
    let two = Two::of(&["upper \"2210\"\r\nlower-8834".to_string()]);
    let once = json("upper \"2210\"\r\nlower-8834");
    for shown in [json(&once), once] {
        for (door, _, got) in doors(&two, &format!("one\nat {shown} end\ntwo")) {
            for part in ["2210", "8834"] {
                assert!(!got.contains(part), "{door}: {got:?}");
            }
        }
    }
}

/// A value can hold a backslash and a letter that a JSON reader takes for one character,
/// in a text whose other escapes are read: both readings are looked in.
#[test]
fn a_backslash_of_a_value_that_looks_like_an_escape_hides_it_from_no_mask() {
    for (value, shown) in [
        ("a/dir\\frank-4417", "a\\/dir\\frank-4417"),
        ("a\"dir\\bob-4417", "a\\\"dir\\bob-4417"),
        ("a\"b\\ud83dx-4417", "a\\\"b\\ud83dx-4417"),
        ("\"q\"\nk1\\f-4417", "\\\"q\\\"\nk1\\f-4417"),
    ] {
        let two = Two::of(&[value.replace("\\\\", "\\")]);
        for (door, _, got) in doors(&two, &format!("one\nat {shown} end")) {
            assert!(!got.contains("4417"), "{door}: {shown:?}\n{got:?}");
        }
    }
}

/// The end of a window is cut where it is with no line left out, by bytes.
#[test]
fn a_line_left_out_makes_no_room_for_the_text_before_a_tail() {
    let lines = |s: &str| s.split('\n').map(String::from).collect::<Vec<_>>();
    for (masked, to_cut, most, want) in [
        ("one\ntwo\nthree", "one\ntwo\nthree", 99, "one\ntwo\nthree"),
        ("one\ntwo\nthree", "one\ntwo\nthree", 8, "wo\nthree"),
        ("one\ntwo\nthree", "one\ntwo\nthree", 5, "three"),
        ("one\ntwo\nthree", "one\ntwo\nthree", 0, ""),
        ("one\n***\nthree", "one\nlonger\nthree", 9, "***\nthree"),
        ("one\n***\nthree", "one\nlonger\nthree", 5, "three"),
        ("\u{e9}\u{e9}", "\u{e9}\u{e9}", 3, "\u{e9}"),
        ("", "", 5, ""),
    ] {
        let got = super::tail_of(&lines(masked), &lines(to_cut), most);
        assert_eq!(got, want, "{to_cut:?} {most}");
        let whole = to_cut;
        if masked == whole {
            let from = whole.len().saturating_sub(most);
            assert_eq!(got, whole[whole.ceil_char_boundary(from)..]);
        }
    }
}

/// The cut of a caller falls where it does with no line left out.
#[test]
fn a_line_left_out_makes_no_room_for_the_text_behind_a_cut() {
    for (said, cut, want) in [
        ("***\nb\nc", "aaaa\nb", "***\nb"),
        ("***\nbbbb\nc", "aaaa\nbb", "***\nbb"),
        ("***", "aaaa", "***"),
        ("***", "a", "*"),
        ("***\nb", "aaaa", "***"),
        ("a\n***", "a\nbbbbbb\nc", "a\n***"),
    ] {
        assert_eq!(super::within(said, cut), want, "{said:?} {cut:?}");
    }
}

/// What holds no value stays as it came, its escapes too.
#[test]
fn a_text_with_escapes_and_no_value_stays() {
    let text = r#"{"a":"C:\\dir\n\u00e9\/","b":"pa\"ss","c":"\ud83d\\\\\"}"#;
    let two = Two::of(&VALUES.map(String::from));
    for (door, _, got) in doors(&two, text) {
        assert_eq!(got, text, "{door}");
    }
}

/// Texts whose secret a rule finds by a name or a head beside a value.
fn told_by_a_name() -> Vec<(Vec<String>, String)> {
    [
        (
            "CORP\\bob\npass-4417",
            "login CORP\\bob\\npass-4417 refused",
        ),
        ("x/CORP\\bob-4417", "at x\\/CORP\\bob-4417 end"),
        ("x/CORP\\frank-4417", "at x\\/CORP\\frank-4417 end"),
        ("a\"b\\ud83dx-4417", "at a\\\"b\\ud83dx-4417 end"),
        (
            "mid/dle-4417",
            "MADEUP_TOKEN=front-mid\\/dle-4417-tail77 end",
        ),
        (
            "/run/made-up/db_password",
            "{\"\\/run\\/made-up\\/db_password\":\"hunter2-madeup\"}",
        ),
        (
            "madeup-77@host.example/x",
            "https://bob:front-madeup-77@host.example\\/x",
        ),
        ("pa\"ss wo-4417", "{\"password\":\"pa\\\"ss wo-4417\"}"),
        (
            "bad \u{1f600}\nhalf-4417",
            "bad \\ud83d\\ude00\nhalf-4417 then",
        ),
    ]
    .map(|(value, text)| (vec![value.to_string()], text.to_string()))
    .into()
}

/// A number below `most`, by a seed.
fn drawn(seed: &mut u64, most: usize) -> usize {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 33) as usize % most
}

const SHAPES: [&str; 15] = [
    "MADEUP_TOKEN=",
    "https://robot:",
    "@host.example/ ",
    "password: ",
    "\"apiKey\": \"",
    "Bearer ",
    "ghp_abcdefghijklmnopqrstuvwxyz0123456789",
    concat!("10.1", ".2.3 "),
    "x",
    "\n",
    "\r\n",
    "\n-----BEGIN RSA PRIVATE KEY-----\n",
    "\nMIIBOgIBAAJBAKj34GkxFhD90vcNLYLInFEX6Ppy1tPf\n",
    "\n-----END RSA PRIVATE KEY-----\n",
    "-----END RSA PRIVATE KEY----------BEGIN EC PRIVATE KEY-----***",
];

const PARTS: [&str; 18] = [
    "pass-word",
    "4417",
    "CORP\\",
    "bob:",
    "\"q\"",
    "caf\u{e9}",
    "/",
    "\t",
    "\u{1f600}",
    " ",
    "\\n",
    "\\",
    "b",
    "Zq9x",
    "\n",
    "u0041",
    "\\ud83d",
    "@",
];

fn some(seed: &mut u64, most: usize) -> String {
    let many = 1 + drawn(seed, most);
    let part = |_| PARTS[drawn(seed, PARTS.len())];
    (0..many).map(part).collect()
}

/// Values of which one can hold another, reach over its edge or be the same, and a text
/// of several lines with them, whole and in part, in many ways, among names, tokens and
/// the lines of a key.
pub(super) fn made_up(seed: &mut u64) -> (Vec<String>, String) {
    let first = format!("{}k1{}", some(seed, 4), some(seed, 4));
    let mut values = vec![first.clone()];
    for _ in 0..1 + drawn(seed, 3) {
        let at: Vec<usize> = first.char_indices().map(|(at, _)| at).collect();
        let at = at[drawn(seed, at.len())];
        values.push(match drawn(seed, 6) {
            0 => first[at..].to_string(),
            1 => first[..at].to_string(),
            2 => format!("{}{}", &first[at..], some(seed, 3)),
            3 => format!("{}{}", some(seed, 3), &first[..at]),
            4 => json(&first),
            _ => some(seed, 5),
        });
    }
    let text = text_of(seed, &values);
    (values, text)
}

pub(super) fn text_of(seed: &mut u64, values: &[String]) -> String {
    let mut text = String::new();
    for _ in 0..3 + drawn(seed, 9) {
        let value = &values[drawn(seed, values.len())];
        match drawn(seed, 12) {
            7..=9 => text += SHAPES[drawn(seed, SHAPES.len())],
            10 => text += "\n",
            0 => text += value,
            1 => text += &some(seed, 3),
            2 => text += "\\",
            3 => text += " and ",
            4 => {
                let at: Vec<usize> = value.char_indices().map(|(at, _)| at).collect();
                text += at
                    .get(drawn(seed, at.len().max(1)))
                    .map_or("", |at| &value[*at..]);
            }
            _ => {
                let ways = written(value);
                text += &ways[drawn(seed, ways.len())].1;
            }
        }
    }
    text
}

fn cases(mut seed: u64, many: usize) -> Vec<(Vec<String>, String)> {
    let mut cases = told_by_a_name();
    cases.extend((0..many).map(|_| made_up(&mut seed)));
    cases
}

/// The law of this step: a door gives each line as the masks leave it by what stands
/// there, or leaves it out, or leaves out the text and says so.
#[test]
fn a_door_gives_each_line_as_the_other_masks_wrote_it_or_leaves_it_out() {
    let (mut same, mut some, mut all) = (0, 0, 0);
    for (values, text) in cases(0x2026_1229, 1200) {
        let two = Two::of(&values);
        for (door, old, new) in doors(&two, &text) {
            let told = || format!("{door}: {values:?} in {text:?}\nold {old:?}\nnew {new:?}");
            if door.starts_with("stream") {
                // A piece of a stream is left out for itself.
                let whole = as_door(&two, &door, &text);
                assert!(new == whole || all_left_out(&old, &whole), "{}", told());
                continue;
            }
            if door.starts_with("one line") {
                assert!(new == old || new == "***", "{}", told());
                continue;
            }
            match left_out(&old, &new) {
                Some(0) => same += 1,
                Some(_) => some += 1,
                None => {
                    assert!(all_left_out(&old, &new), "{}", told());
                    assert_ne!(ends(&old), ends(&text), "{}", told());
                    all += 1;
                }
            }
        }
    }
    let told = format!("{same} the same, {some} with lines left out, {all} left out");
    assert!(same > 1000 && some > 1000 && all > 100, "{told}");
}

fn as_door(two: &Two, door: &str, text: &str) -> String {
    let (masks, sums) = two.each()[usize::from(door.ends_with("sums"))];
    mask_by(&masks.whole, sums, text, false)
}

/// The masks take line ends out and write none, so with as many in both, each line is
/// the one of its number: every line here begins with its own.
#[test]
fn with_as_many_line_ends_a_line_of_the_masks_is_the_line_of_the_text() {
    let (mut as_many, mut fewer) = (0, 0);
    for (values, text) in cases(0x1183, 1500) {
        let lines = text.split('\n').enumerate();
        let text: Vec<String> = lines.map(|(n, l)| format!("<{n}> {l}")).collect();
        let text = text.join("\n");
        let two = Two::of(&values);
        for (door, old, _) in doors(&two, &text) {
            if door.starts_with("one line") {
                continue;
            }
            assert!(ends(&old) <= ends(&text), "{door}: {text:?}\n{old:?}");
            if ends(&old) < ends(&text) {
                fewer += 1;
                continue;
            }
            as_many += 1;
            for (n, line) in old.split('\n').enumerate() {
                let number = line.strip_prefix('<').and_then(|l| l.split_once("> "));
                let number = number.and_then(|(at, _)| at.parse::<usize>().ok());
                let own = number.is_none_or(|at| at == n);
                assert!(own, "{door}: {text:?}\n{old:?}");
            }
        }
    }
    assert!(as_many > 1000 && fewer > 100, "{as_many} and {fewer}");
}

/// A text that was masked is masked again when it is read, by a program that may know
/// more values. It shows no line that it does not show without the step.
#[test]
fn a_second_mask_shows_no_more_for_a_line_that_the_first_left_out() {
    let mut seen = 0;
    for (n, (values, text)) in cases(0x4417, 1500).into_iter().enumerate() {
        let first = Two::of(&values[..1 + n % values.len()]);
        let second = Two::of(&values);
        for ((masks, sums), (later, later_sums)) in first.each().into_iter().zip(second.each()) {
            let old = KeyState::new()
                .entry_as_it_stands(&masks.whole, sums, &text)
                .text;
            let new = KeyState::new().mask_entry_by(&masks.whole, sums, &text);
            if left_out(&old, &new).is_none_or(|n| n == 0) {
                continue;
            }
            seen += 1;
            let again = |written: &str, by: &dyn Fn(&str) -> String| {
                let lines: Vec<String> = written.split('\n').map(String::from).collect();
                mask_lines_by(&lines, by).0.join("\n")
            };
            let old = again(&old, &|l| as_it_stands(&later.lines, later_sums, l, true));
            let new = again(&new, &|l| mask_by(&later.lines, later_sums, l, true));
            let told = || format!("{values:?} in {text:?}\nold {old:?}\nnew {new:?}");
            assert_eq!(ends(&old), ends(&new), "{}", told());
            for (old, new) in old.split('\n').zip(new.split('\n')) {
                let gone = new == "***" || new == starred(old);
                assert!(new == old || gone, "{}", told());
            }
        }
    }
    assert!(seen > 300, "{seen}");
}

/// A key that opens on a line that is left out, or in a text that is, stands open for
/// the reader of the file, and a footer there closes it.
#[test]
fn the_markers_of_a_key_stay_where_a_line_is_left_out() {
    let value = "pa\"ss-4417";
    let two = Two::of(&[value.to_string(), "first-half\nother-half".to_string()]);
    let shown = json(value);
    for joined in ["", "first-half\nother-half\n"] {
        for (masks, sums) in two.each() {
            let mut state = KeyState::new();
            let open = format!("{joined}at {shown} {HEADER}\n{BODY}");
            let first = state.mask_entry_by(&masks.whole, sums, &open);
            assert!(
                !first.contains("ss-4417") && !first.contains(BODY),
                "{first}"
            );
            assert!(KeyState::seeded(&first).step(BODY), "{first}");
            let close = format!("{joined}{BODY}\n  {FOOTER} {shown}\nafter");
            let second = state.mask_entry_by(&masks.whole, sums, &close);
            assert!(
                !second.contains("ss-4417") && !second.contains(BODY),
                "{second}"
            );
            let file = format!("{first}\n{second}");
            assert!(!KeyState::seeded(&file).step("after"), "{file}");
            let lines: Vec<String> = format!("{file}\nlast").lines().map(String::from).collect();
            let by = |l: &str| mask_by(&masks.lines, sums, l, true);
            let read = mask_lines_by(&lines, &by).0;
            assert_eq!(read.last().map(String::as_str), Some("last"), "{read:?}");
        }
    }
}

/// A log leaves out a line that is a part of a value.
#[test]
fn a_line_of_a_value_with_escapes_is_left_out_of_a_log() {
    let two = Two::of(&["one \"half\" 4417\ntwo \"halves\" 9026".to_string()]);
    for (door, _, got) in doors(&two, "one\nat two \\\"halves\\\" 9026 end") {
        if door.starts_with("lines") {
            assert_eq!(got, "one\n***", "{door}");
        }
    }
}

/// A character that no mask reads parts no value, as itself or as an escape.
#[test]
fn a_character_that_nobody_sees_parts_no_value() {
    let two = Two::of(&[VALUES[0].to_string()]);
    // As an escape of its own, and as itself, also within an escape.
    let mut texts = vec![];
    for c in ["\\u2063", "\\u200b", "\u{200b}", "\u{2063}"] {
        texts.push(format!("pa\\\"ss{c} wo\\\"rd-4417"));
    }
    for c in ["\u{200b}", "\u{2063}"] {
        texts.push(format!("pa\\{c}\"ss wo\\u00{c}22rd-4417"));
    }
    for shown in texts {
        for (door, _, got) in doors(&two, &format!("one\nat {shown} end")) {
            let one = door.starts_with("one line") && got == "***";
            let gone = got.starts_with("one") && !got.contains("4417");
            assert!(one || gone, "{door}: {shown:?}\n{got:?}");
        }
    }
    // One that stands in a value without an escape is for the other masks.
    let text = "at plain-\u{200b}value-4417 end\\n";
    for (door, _, got) in doors(&Two::of(&[VALUES[5].to_string()]), text) {
        assert_eq!(got, "at *** end\\n", "{door}");
    }
}

/// What is cut stays cut: a line that is left out makes no room for the text behind.
#[test]
fn no_text_behind_the_cut_is_shown_for_a_line_that_is_left_out() {
    let two = Two::of(&["corp\u{8}ob-4417".to_string()]);
    let text = format!("corp\\bob-4417 {}\nsecond\nthird", "word ".repeat(20));
    for (masks, sums) in two.each() {
        let longest = masks.longest.max(two.sums.longest());
        let shown = whole::both((&masks.whole, sums, longest), &text, 124);
        let (_, old, new) = &shown[1];
        assert!(
            old.contains("ob-4417") && old.ends_with("second\nth"),
            "{old:?}"
        );
        assert_eq!(new, "***\nsecond\nth");
    }
}

/// A stream waits for the end of a value whose line ends stand among escapes.
#[test]
fn a_stream_is_read_as_far_as_a_value_with_escapes_can_go() {
    let value = format!("{}\nbeta-9026", "\"\u{e9}".repeat(40));
    let masks = secret_masks(std::iter::once(("A_SECRET".into(), value.clone())), &[]);
    let twice = |line: &str| numbered(&numbered(line, false, |_| true), false, |_| true);
    let shown: Vec<String> = value.lines().map(twice).collect();
    let shown = shown.join("\n");
    // With little behind it, with more than the reader waits for, and with so much that
    // the line end within the value is the last with enough behind it.
    let last = format!("{}\ntwo\n", "x".repeat(masks.reach - 5));
    for more in ["two\n".to_string(), "two\n".repeat(masks.reach), last] {
        let text = format!("one\nat {shown} end\n{more}");
        let got = in_pieces(&masks.whole, None, masks.reach, &text);
        assert!(got == format!("one\n***\n***\n{more}"), "{}", more.len());
    }
}

/// Every line of a log goes through the reading of its escapes.
#[test]
fn a_long_line_of_backslashes_takes_a_bounded_time() {
    let two = Two::of(&VALUES.map(String::from));
    for unit in ["\\", "\\u", "\\\"", "\\ud83d", "\\\\u005c", "pa\\\"ss "] {
        let text = unit.repeat((1 << 20) / unit.len());
        let began = Instant::now();
        for (masks, sums) in two.each() {
            assert!(mask_by(&masks.whole, sums, &text, false) == text);
        }
        let took = began.elapsed();
        assert!(took < Duration::from_secs(20), "{unit:?}: {took:?}");
    }
}

/// A value too long for a pattern is looked for as plain text.
#[test]
fn a_very_long_value_is_hidden_with_escapes() {
    let long: String = (0..8000).map(|n| format!("\"{n}\"")).collect();
    assert!(long.len() > 40_000);
    let masks = secret_masks(std::iter::once(("A_SECRET".to_string(), long.clone())), &[]);
    let text = format!("one\nat {} end", json(&long));
    assert!(mask_by(&masks.whole, None, &text, false) == "one\n***");
}

/// A character that a program leaves out of what it shows can part a value with escapes.
/// This one is written by two numbers for one character, which only the reading here joins.
#[test]
fn a_value_with_escapes_that_a_later_step_joins_is_not_shown() {
    let value = "wide \u{1f600} opened-4417";
    let two = Two::of(&[value.to_string()]);
    for (masks, sums) in two.each() {
        for c in ['\u{1b}', '\r', '\u{202e}', '\u{2028}', '\0'] {
            let written = value.replace('\u{1f600}', "\\ud83d\\ude00");
            let parted = written.replacen("opened", &format!("op{c}ened"), 1);
            for shown in [&written, &parted] {
                let text = format!("one\nat {shown} end\nthree");
                let [one, lines] = whole::both((&masks.whole, sums, masks.longest), &text, 4000);
                assert!(lines.1.contains("4417"), "{c:?}: {lines:?}");
                assert_eq!(lines.2, "one\n***\nthree", "{c:?}");
                // One line has a space for a control character, which parts it for good.
                if shown == &written || !c.is_control() {
                    assert_eq!(one.2, "***", "{c:?}");
                }
            }
        }
    }
}
