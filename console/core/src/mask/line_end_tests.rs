//! A value of several lines is hidden whatever line ends it is held with and
//! whatever line ends the text shows it with. Every value here is made up.

use super::{
    mask_by, secret_list, secret_masks, summed, sums, sums_line_of, KeyState, Masks, Values,
};
use std::cell::Cell;

const LINES: [&str; 4] = ["alpha-4417", "beta 9026", "", "gamma-1183"];

/// The lines with each way to end them: a break, a return and a break, a
/// return alone, and several of these.
fn ended() -> Vec<String> {
    let ends = [
        ["\n", "\n", "\n"],
        ["\r\n", "\r\n", "\r\n"],
        ["\r\n", "\n", "\n"],
        ["\n", "\r\n", "\n"],
        ["\n", "\r\n", "\r\n"],
        ["\r", "\r", "\r"],
        ["\r", "\r\n", "\n"],
    ];
    let join = |[a, b, c]: [&str; 3]| {
        let [one, two, three, four] = LINES;
        format!("{one}{a}{two}{b}{three}{c}{four}")
    };
    ends.map(join).to_vec()
}

/// The text as the mask and the console's entry write it, with the values as
/// text and as sums.
fn paths(value: &str, text: &str) -> [(&'static str, String); 4] {
    let given = [value.to_string()];
    let vars = || std::iter::once(("MADEUP_SECRET".to_string(), given[0].clone()));
    let whole = secret_masks(vars(), &[]).whole;
    let none = secret_masks(std::iter::empty(), &[]).whole;
    let line = summed(secret_list(vars(), &[]), &[6; 16]);
    let sums = sums::parse(&line).expect("the value is taken");
    [
        ("mask", mask_by(&whole, None, text, false)),
        ("mask, sums", mask_by(&none, Some(&sums), text, false)),
        ("entry", KeyState::new().mask_entry_by(&whole, None, text)),
        (
            "entry, sums",
            KeyState::new().mask_entry_by(&none, Some(&sums), text),
        ),
    ]
}

#[test]
fn a_value_of_several_lines_is_hidden_with_any_line_ends() {
    for held in ended() {
        // With a line end more behind it, as a file has one.
        for more in ["", "\n", "\r\n", "\r"] {
            let value = format!("{held}{more}");
            for shown in ended() {
                for end in ["\n", "\r\n"] {
                    let text = format!("one{end}a {shown} b{end}{shown}{end}two{end}");
                    for (path, got) in paths(&value, &text) {
                        let why = format!("{path}: {value:?} in {text:?}");
                        if path.starts_with("mask") {
                            let want = format!("one{end}a *** b{end}***{end}two{end}");
                            assert_eq!(got, want, "{why}");
                        } else {
                            // An entry has no returns, and its lines stay.
                            let got: Vec<&str> = got.split('\n').collect();
                            assert_eq!((got[0], got[got.len() - 2]), ("one", "two"), "{why}");
                            let left = got[1..got.len() - 2].concat().replace('*', "");
                            assert_eq!(left, "a  b", "{why}");
                        }
                    }
                }
            }
        }
    }
}

/// A text that holds no value comes out as it was, returns and all. The entry
/// writes it as one that holds no value does.
#[test]
fn an_ordinary_text_keeps_its_returns() {
    let text = "a line\r\nanother\n\r\n\r\nalpha-4417\r\nbeta 9026\r\n10%\r20%\rdone\r\n\tend\r";
    let none = secret_masks(std::iter::empty(), &[]).whole;
    let entry = KeyState::new().mask_entry_by(&none, None, text);
    assert_eq!(entry.replace('\r', ""), text.replace('\r', ""));
    for value in ended() {
        for (path, got) in paths(&value, text) {
            let want = if path.starts_with("mask") {
                text
            } else {
                &entry
            };
            assert_eq!(got, want, "{path}");
        }
    }
}

/// The values as text, in the mask of a text and in that of a log's line, and
/// their sums.
fn held(values: &[&str]) -> (Masks, sums::Sums) {
    let values: Vec<String> = values.iter().map(|v| v.to_string()).collect();
    let sums = sums::parse(&sums_line_of(&values, &[6; 16])).expect("the values are taken");
    (secret_masks(std::iter::empty(), &values), sums)
}

/// A form of one value takes nothing from another value.
#[test]
fn a_value_stays_hidden_whole_beside_a_form_of_another() {
    let (one, two) = ("user-one\r\nabcd1234", "abcd1234EFGH");
    for values in [[one, two], [two, one]] {
        let (masks, sums) = held(&values);
        let none = secret_masks(std::iter::empty(), &[]).whole;
        for end in ["\n", "\r\n", "\r"] {
            let text = format!("a user-one{end}abcd1234EFGH b");
            for (whole, sums) in [(&masks.whole, None), (&none, Some(&sums))] {
                assert_eq!(mask_by(whole, sums, &text, false), "a *** b", "{end:?}");
                let entry = KeyState::new().mask_entry_by(whole, sums, &text);
                assert!(
                    !entry.contains("abcd") && !entry.contains("EFGH"),
                    "{entry}"
                );
            }
        }
        // One line of a log that holds both, the first as JSON writes it.
        let line = r"a user-one\nabcd1234EFGH b";
        assert_eq!(mask_by(&masks.lines, None, line, true), "a *** b");
        assert_eq!(mask_by(&none, Some(&sums), line, true), "a *** b");
    }
}

/// A form takes nothing from a rule that runs after the values: the name that
/// a shape needs may stand in the form.
#[test]
fn a_shape_hides_beside_a_form_what_it_hides_without_it() {
    let (masks, sums) = held(&["DB_TOKEN=abc12345\nUSER=bob"]);
    let none = secret_masks(std::iter::empty(), &[]).whole;
    let json = r#"a "DB_TOKEN=abc12345\nUSER=bob\nSECRET_KEY_BASE=zz99zz99" b"#;
    for (whole, sums) in [(&masks.whole, None), (&none, Some(&sums))] {
        assert_eq!(mask_by(whole, sums, json, false), r#"a "*** b"#);
        let entry = KeyState::new().mask_entry_by(whole, sums, json);
        assert_eq!(entry, r#"a "*** b"#);
    }
}

thread_local! {
    /// The mask without its forms: what the values as they were given, the
    /// shapes, the names and the key block rule hide.
    pub(super) static WITHOUT_FORMS: Cell<bool> = const { Cell::new(false) };
}

/// The text in each path of the mask: whole, an entry, and read in pieces.
fn each_path(values: &Values, sums: Option<&sums::Sums>, reach: usize, text: &str) -> [String; 3] {
    let mut stream = Vec::new();
    super::read::in_pieces(values, sums, reach, text, &mut stream);
    [
        mask_by(values, sums, text, false),
        KeyState::new().mask_entry_by(values, sums, text),
        String::from_utf8(stream).unwrap(),
    ]
}

/// What a text shows: all but what the mask writes.
fn shown(text: &str) -> String {
    let mut text = text.replace(['*', '\r', '\n'], "");
    for name in ["[private name]", "[private address]"] {
        text = text.replace(name, "");
    }
    text
}

/// Whether `less` is `more` with some of its characters left out.
fn shows_no_more(less: &str, more: &str) -> bool {
    let mut more = more.chars();
    less.chars().all(|c| more.any(|m| m == c))
}

/// A small generator of the same numbers on every run.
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

/// Three values, and a text of parts of them, of line ends, and of what the
/// other rules hide.
fn made_up(numbers: &mut Numbers) -> (Vec<String>, String) {
    const OF_VALUES: [&str; 11] = [
        "ab12",
        "cd34",
        "\n",
        "\r\n",
        "\r",
        r"\n",
        r"\r\n",
        "ef 56",
        "TOKEN=",
        "\"",
        "https://u:",
    ];
    const OTHERS: [&str; 12] = [
        concat!("ghp_", "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"),
        "SECRET_KEY_BASE=",
        "password: ",
        "pass@host ",
        "bearer ",
        "abcdefgh12345678",
        concat!(" 10.", "1.2.3 "),
        concat!(" made.up.ts", ".net "),
        "-----BEGIN RSA PRIVATE KEY-----",
        "-----END RSA PRIVATE KEY-----",
        "-----BEGIN RSA PRIVATE KEY-----***",
        "MIIBOgIBAAJBAKj34GkxFhD90vcNLYLInFEX6Ppy1tPf",
    ];
    let mut parts = OF_VALUES.to_vec();
    parts.extend(OTHERS);
    let values: Vec<String> = (0..3).map(|_| numbers.made(&OF_VALUES, 3, 7)).collect();
    let mut text = "x ".to_string();
    for value in &values {
        text += &numbers.made(&parts, 0, 7);
        // The value with other line ends, or as a JSON text has it.
        let plain = value.replace("\r\n", "\n").replace('\r', "\n");
        text += &match numbers.below(4) {
            0 => plain,
            1 => plain.replace('\n', "\r\n"),
            2 => plain.replace('\n', r"\n"),
            _ => value.clone(),
        };
    }
    text += &numbers.made(&parts, 0, 7);
    if numbers.below(4) == 0 {
        // Long enough for the stream to cut it.
        text += &"\na plain line\r\nand one more".repeat(40);
    }
    (values, text)
}

/// All that the mask hides without the forms is hidden with them, by every
/// path and whatever rule hides it, on 3,000 made-up texts, with the values
/// as text and as sums.
#[test]
fn the_forms_of_values_only_add_to_what_is_hidden() {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    let none = secret_masks(std::iter::empty(), &[]).whole;
    let (mut hidden, mut more, mut whole) = (0, 0, 0);
    for case in 0..3_000 {
        let (values, text) = made_up(&mut numbers);
        let refs: Vec<&str> = values.iter().map(String::as_str).collect();
        let (masks, sums) = held(&refs);
        for (values_held, sums) in [(&masks.whole, None), (&none, Some(&sums))] {
            WITHOUT_FORMS.with(|w| w.set(true));
            let was = super::escapes::unread(|| each_path(values_held, sums, masks.reach, &text));
            WITHOUT_FORMS.with(|w| w.set(false));
            let is = each_path(values_held, sums, masks.reach, &text);
            for (path, (is, was)) in is.iter().zip(&was).enumerate() {
                let why = || format!("{case}, {path}: {values:?} in {text:?}\n{was:?}\n{is:?}");
                assert!(
                    shows_no_more(&shown(&super::place_tests::without_notice(is)), &shown(was)),
                    "{}",
                    why()
                );
                hidden += usize::from(shown(was).len() < shown(&text).len());
                more += usize::from(shown(is).len() < shown(was).len());
            }
            // The stream writes what the whole text does. Where that is left out it has
            // written the pieces before, which hold nothing of a value.
            let left_out = is[0].contains(super::escapes::LEFT_OUT);
            assert!(
                left_out || is[0] == is[2],
                "{case}: {values:?} in {text:?}\n{:?}\n{:?}",
                is[0],
                is[2]
            );
            whole += usize::from(!left_out);
        }
    }
    assert!(hidden > 6_000 && more > 1_000, "{hidden}, {more}");
    assert!(whole > 3_000, "{whole} of 6,000 compared");
}

/// Returns beside a value change nothing of how it is written.
#[test]
fn values_that_touch_are_written_the_same_beside_returns() {
    let text = |end: &str| format!("a alpha-4417alpha-4417 b{end}");
    let plain = paths(LINES[0], &text("\n"));
    let returns = paths(LINES[0], &text("\r\n"));
    for ((path, plain), (_, got)) in plain.iter().zip(&returns) {
        assert!(!plain.contains(LINES[0]), "{path}");
        assert_eq!(got.replace('\r', ""), *plain, "{path}");
    }
}

/// A JSON text writes a line end out, as `\n` or as `\r\n`.
#[test]
fn a_value_of_several_lines_is_hidden_where_its_line_ends_are_written_out() {
    for value in ended() {
        for end in [r"\n", r"\r\n"] {
            let shown = LINES.join(end);
            let text = format!(r#"{{"said":"a {shown} b","n":1}}"#);
            for (path, got) in paths(&value, &text) {
                assert_eq!(
                    got, r#"{"said":"a *** b","n":1}"#,
                    "{path}: {value:?}, {end}"
                );
            }
        }
    }
}

/// A key block is hidden by its header, with any line ends and beside a value.
#[test]
fn a_key_block_is_hidden_by_its_header_with_any_line_ends() {
    let key = "-----BEGIN RSA PRIVATE KEY-----\n\
               MIIBOgIBAAJBAKj34GkxFhD90vcNLYLInFEX6Ppy1tPf\n\
               -----END RSA PRIVATE KEY-----";
    for end in ["\n", "\r\n", "\r"] {
        let text = format!("one\n{key}\n{}\ntwo", LINES.join("\n")).replace('\n', end);
        for (path, got) in paths(&LINES.join("\n"), &text) {
            if path.starts_with("mask") {
                let want = "one\n-----BEGIN RSA PRIVATE KEY-----***\n***\ntwo";
                assert_eq!(got, want.replace('\n', end), "{path}, {end:?}");
            } else {
                assert!(got.contains("-----BEGIN RSA PRIVATE KEY-----***"), "{path}");
                assert!(
                    !got.contains("MIIB") && !got.contains("4417"),
                    "{path}: {got}"
                );
            }
        }
    }
}

/// The sums of a value's forms leave room for every value: a line of sums that
/// is read back without them is read back with them.
#[test]
fn the_forms_of_a_value_never_fill_the_line_of_the_sums() {
    let words = |values: &[String]| {
        let line = sums_line_of(values, &[4; 16]);
        assert_eq!(sums::parse(&line).map(|_| ()), Ok(()));
        line.split(' ').count() - 1
    };
    // Each is five: whole, two lines, and two ways to write it in JSON.
    let values = |n: usize| -> Vec<String> {
        let value = |n| format!("first-{n:05}\nother-{n:05}");
        (0..n).map(value).collect()
    };
    assert_eq!(words(&values(100)), 500);
    assert_eq!(words(&values(150)), sums::MOST_SUMS);
    assert_eq!(words(&values(170)), sums::MOST_SUMS);
    // The longest value there can be, whose written forms are longer.
    let long = "a".repeat(sums::LONGEST_VALUE - 12) + "\nother-line-";
    assert_eq!(long.len(), sums::LONGEST_VALUE);
    assert_eq!(words(&[long]), 3);
    // A line of one value that is a form of another keeps its place.
    let mut full = values(150);
    full.push("first-00000\\nother-00000\nlast-line-9".to_string());
    let line = sums_line_of(&full, &[4; 16]);
    let one = sums_line_of(&full[150..], &[4; 16]);
    for word in one.split(' ').filter(|word| word.ends_with(":line")) {
        assert!(line.split(' ').any(|w| w == word), "{word}");
    }
}
