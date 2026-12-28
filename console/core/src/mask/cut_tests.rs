//! What is shown of a text that is cut holds no piece of a value the mask
//! holds, wherever the value came from and wherever the cut falls. Every value
//! here is made up.
//!
//! A piece is four characters in a row. The mask promises that nothing stays,
//! and four is the shortest that tells a value here from the words around it.

use crate::kept;
use crate::mask::{mask, one_line, text, word};
use crate::question::{q_clean, TURN_TEXT_MAX};
use crate::testdir::TestDir;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

const PIECE: usize = 4;

/// The bytes that are kept of a longer text. A number of its own: with another
/// bound these laws look at no place.
const KEEP: usize = 4096;

/// A value of 60 words, each of them once, so a piece of it is of it alone. The
/// mask takes 64 lines from the files at most.
fn value(between: &str) -> String {
    let words: Vec<String> = (100..160).map(|n| format!("k{n}q-w{n}x")).collect();
    words.join(between)
}

/// The values a law looks at, by name.
type Kinds = fn() -> Vec<(&'static str, String)>;

/// One without white space, one with blanks and one of several lines.
fn three() -> Vec<(&'static str, String)> {
    vec![
        ("none", value("")),
        ("blanks", value(" ")),
        ("lines", value("\n")),
    ]
}

/// The value as a text may show it: as it is, and with its line ends escaped.
fn shown(value: &str) -> Vec<String> {
    let mut forms = vec![value.to_string()];
    if value.contains('\n') {
        forms.extend(["\r\n", r"\n", r"\\r\\n"].map(|end| value.replace('\n', end)));
    }
    forms
}

/// Runs `look` with each of the values, in a process of its own: the mask
/// reads the files of a home once for a process. There a file under the home
/// holds the value and no setting does.
fn with_a_file(test: &str, kinds: Kinds, look: fn(&str)) {
    if let Ok(name) = std::env::var("MADEUP_KIND") {
        let kinds = kinds();
        let (_, value) = kinds.iter().find(|(kind, _)| *kind == name).unwrap();
        assert_eq!(mask(&format!("a {value} b")), "a *** b");
        return look(value);
    }
    let mut failed = String::new();
    for (name, value) in kinds() {
        let home = TestDir::new("mask-cut");
        fs::create_dir_all(kept::Folder::of_home(&home).bare_path()).unwrap();
        let line = format!("MADEUP_SECRET='{value}'\n");
        fs::write(kept::PRIVATE_ENV.of_home(&home), line).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("mask::cut_tests::{test}")])
            .env_clear()
            .env("HOME", home.as_os_str())
            .env("MADEUP_KIND", name)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        if !out.status.success() || !said.contains("1 passed") {
            failed += &format!("{name}: {said}");
        }
    }
    assert!(failed.is_empty(), "{failed}");
}

/// The pieces of a text, as it is or made one line.
fn pieces(s: &str) -> BTreeSet<String> {
    let line: Vec<char> = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    line.windows(PIECE).map(|w| w.iter().collect()).collect()
}

/// The first place where something shows a piece, by its name.
type Shown = BTreeMap<String, String>;

/// Looks at the value in each form with each number of its bytes before the
/// bound: `lead` gives what stands before it, of so many bytes, and `says`
/// what is shown of the text. A piece is one of the form as `kept` has it.
fn look_at(
    left: &mut Shown,
    value: &str,
    lead: (&str, &dyn Fn(usize) -> String),
    kept: fn(&str) -> String,
    says: &dyn Fn(&str) -> Vec<(&'static str, String)>,
) {
    for raw in shown(value) {
        let of = pieces(&kept(&raw));
        // The escapes change the length alone.
        for at in (1..raw.len()).step_by(if raw == value { 1 } else { 13 }) {
            let before = lead.1(KEEP - at);
            assert_eq!(before.len(), KEEP - at);
            // White space behind it, where a text can be cut, and none.
            for (after, rest) in [("blanks", " z".repeat(3000)), ("a run", "u".repeat(6000))] {
                for (name, got) in says(&format!("{before}{raw}{rest}")) {
                    if let Some(piece) = pieces(&got).intersection(&of).next() {
                        left.entry(format!("{name}, {} before, {after} behind", lead.0))
                            .or_insert_with(|| format!("{piece:?} at {at}"));
                    }
                }
            }
        }
    }
}

/// `bytes` of what a text shows as next to nothing: a password.
fn password(bytes: usize) -> String {
    let (head, tail) = ("https://robot:", "@host/ ");
    let Some(n) = bytes.checked_sub(head.len() + tail.len()) else {
        return " ".repeat(bytes);
    };
    format!("{head}{}{tail}", "7".repeat(n))
}

#[test]
fn a_text_of_hidden_values_shows_no_piece_of_one_at_its_bound() {
    let test = "a_text_of_hidden_values_shows_no_piece_of_one_at_its_bound";
    with_a_file(test, three, |value| {
        let says = |t: &str| vec![("one_line", one_line(t, 200)), ("text", text(t, 200))];
        let values = |bytes: usize| {
            let one = format!("{value} ");
            let many = one.repeat(bytes / one.len());
            many + &password(bytes % one.len())
        };
        let mut left = Shown::new();
        let as_is = |raw: &str| raw.to_string();
        look_at(&mut left, value, ("values", &values), as_is, &says);
        look_at(&mut left, value, ("a password", &password), as_is, &says);
        assert!(left.is_empty(), "{left:#?}");
    });
}

/// The characters that a word of the runner's keeps.
fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_.:-".contains(c)
}

/// A word drops what stands before the value, so the value is the first of it
/// that is seen, whatever is masked.
#[test]
fn a_word_shows_no_piece_of_a_value_behind_what_it_drops() {
    let test = "a_word_shows_no_piece_of_a_value_behind_what_it_drops";
    with_a_file(test, three, |value| {
        let says = |t: &str| vec![("word", word(t, in_word, 200).unwrap_or_default())];
        let mut left = Shown::new();
        for (name, unit) in [
            ("prose", "слово и дело, "),
            ("a rule", "─"),
            ("blanks", " "),
        ] {
            let lead = |bytes: usize| {
                let many = unit.repeat(bytes / unit.len());
                many + &" ".repeat(bytes % unit.len())
            };
            let kept = |raw: &str| raw.chars().filter(|c| in_word(*c)).collect();
            look_at(&mut left, value, (name, &lead), kept, &says);
        }
        assert!(left.is_empty(), "{left:#?}");
    });
}

/// The longest value a file may give takes nothing from a text that has white
/// space, whatever its size. A run without any that passes the bound is left
/// out, as half of such a value could stand at its end.
#[test]
fn the_longest_value_of_a_file_takes_nothing_from_an_ordinary_text() {
    let test = "the_longest_value_of_a_file_takes_nothing_from_an_ordinary_text";
    let longest = || vec![("8 KiB", "Zq7x".repeat(2048))];
    with_a_file(test, longest, |_| {
        let cut = |s: &str, most: usize| s.chars().take(most).collect::<String>();
        let words = "The build failed in the step of the tests. ";
        for unit in [words, "Näin kävi; 測試 失敗。 ", "a/b.rs:12 e\u{301} "] {
            for size in [unit.len(), 300, 4_000, 5_000, 70_000, 700_000] {
                let ordinary = unit.repeat(size.div_ceil(unit.len()));
                for most in [80, 200, 1_000, 4_000] {
                    let want = cut(&ordinary, most);
                    assert_eq!(cut(&one_line(&ordinary, most), most), want);
                    assert_eq!(text(&ordinary, most), want);
                    let named = |s: &str| cut(&s.replace(|c| !in_word(c), ""), most);
                    let word = word(&ordinary, in_word, most).unwrap_or_default();
                    // A word is made of what is kept of a longer text.
                    if ordinary.len() <= KEEP {
                        assert_eq!(word, named(&ordinary));
                    } else {
                        assert!(named(&ordinary).starts_with(&word) && word.len() >= most.min(200));
                    }
                }
                assert_eq!(q_clean(&ordinary, 60_000), cut(&ordinary, 60_000));
            }
        }
        // A run that is read whole is shown, and one that passes that not.
        let run = |n: usize| format!("A line.\n{}", "u".repeat(n));
        assert_eq!(text(&run(9_000), 200), cut(&run(9_000), 200));
        assert_eq!(text(&run(60_000), 200), "A line.");
        let (fits, over) = (16 * TURN_TEXT_MAX, 18 * TURN_TEXT_MAX);
        assert_eq!(q_clean(&run(fits), 100), cut(&run(fits), 100));
        assert_eq!(q_clean(&run(over), 100), "A line.");
    });
}
