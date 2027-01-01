//! What the record of a cycle and the analytics are given of a runner's text holds
//! no value of the environment, when the text and the value are both read as the
//! reader has them. Many values, all made up, with signs that the readers drop, and
//! each kind of break at each place of them. A test binary of its own: the mask
//! reads the environment once.

use tehas_core::mask::{whole_word, WITHHELD};
use tehas_cycle::runner::{in_reason, line, reason, word};

/// The fewest characters of a value that a reading must leave to tell it.
const LEAST: usize = 8;

/// A value of small letters and digits.
const KIND: &str = "quiet9lantern7door";

type Keep = fn(char) -> bool;

/// What the analytics keep of a word.
fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_.:-".contains(c)
}

fn in_step(c: char) -> bool {
    in_word(c) && c != ':'
}

struct Numbers(u64);

impl Numbers {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % most
    }
}

/// Values of eight to forty characters: letters and digits, and in most of them signs.
fn made_up() -> Vec<String> {
    const PLAIN: &[u8] = b"QWXZKJVqwxzkjv0123456789";
    const SIGNS: &[u8] = b"+/=!$&%#@~,;(){}?^|<>_.:-";
    let mut numbers = Numbers(0x4417_9026_7731);
    let mut values = Vec::new();
    for n in 0..90 {
        let signs = [0, 6, 2][n % 3];
        let value = (0..8 + numbers.below(33)).map(|_| {
            let of = if signs > 0 && numbers.below(signs) == 0 {
                SIGNS
            } else {
                PLAIN
            };
            of[numbers.below(of.len())] as char
        });
        values.push(value.collect());
    }
    values
}

const BLANKS: [&str; 6] = [" ", "\t", "\n", "\r\n", "\u{2028}", "\u{1b}"];
const OTHERS: [&str; 13] = [
    "\\b",
    "\\f",
    "\\ud83d\\ude00",
    "\\ud83d",
    "\\n",
    "\\t",
    "/",
    "\"",
    "'",
    "*",
    "\\\n",
    "\u{e9}",
    "\u{200b}",
];

fn left(s: &str, keep: Keep) -> String {
    s.chars().filter(|c| keep(*c) && *c != ' ').collect()
}

#[test]
fn nothing_given_of_a_text_holds_a_value_as_the_reader_has_it() {
    let values = made_up();
    std::env::set_var("HOME", "/nonexistent");
    for (n, value) in values.iter().enumerate() {
        std::env::set_var(format!("MADEUP_{n}_SECRET"), value);
    }
    let lines = "first+half/4417!\nsecond+half/9026=";
    std::env::set_var("MADEUP_LINES_SECRET", lines);
    std::env::set_var("MADEUP_KIND_SECRET", KIND);
    // One that is also a word of the factory's own, which is no secret.
    std::env::set_var("MADEUP_OWN_SECRET", "runner-never-started");
    // One with the folder of the account in it, which a served file has as `~`.
    std::env::set_var("MADEUP_FOLDER_SECRET", "/nonexistent/keys-9026/4417-lamp");
    std::env::set_var("MADEUP_ESCAPED_SECRET", "corp\u{8}ob/4417-lamp");
    std::env::set_var("MADEUP_WIDE_SECRET", "lantern\u{1f600}9door7lamp");
    // One of which two letters are left, which tell of nothing.
    std::env::set_var("MADEUP_SIGNS_SECRET", "+a/=!b$%");

    let words: [(&str, Keep); 2] = [("word", in_word), ("step", in_step)];
    let mut told = 0;
    let mut check = |value: &str, text: &str, blank: bool| {
        for (name, keep) in words {
            // With a blank between, the value is there with all of its signs.
            if !blank && left(value, keep).len() < LEAST {
                continue;
            }
            told += 1;
            assert_eq!(whole_word(text, keep, 200), WITHHELD, "{name} of {text:?}");
            assert_eq!(word(text, keep, 200), WITHHELD, "{name} of {text:?}");
        }
        let bare = |s: &str| left(s, |c| c.is_ascii_alphanumeric());
        if bare(value).len() < LEAST {
            return;
        }
        for given in [line(text, in_reason, 200), reason(text)] {
            assert!(
                !bare(&given).contains(&bare(value)),
                "{given:?} of {text:?}"
            );
        }
    };
    for value in &values {
        let places: Vec<usize> = value.char_indices().map(|(at, _)| at).skip(1).collect();
        for (between, blank) in BLANKS
            .map(|b| (b, true))
            .into_iter()
            .chain(OTHERS.map(|b| (b, false)))
        {
            for at in &places {
                let broken = format!("{}{between}{}", &value[..*at], &value[*at..]);
                check(value, &broken, blank);
            }
            let all: Vec<String> = value.chars().map(String::from).collect();
            check(value, &format!("run {} it", all.join(between)), blank);
        }
    }
    for ends in [" ", "", "\t", "\r\n", "\\n", "\n    "] {
        check(lines, &lines.replace('\n', ends), true);
    }
    // A value is asked in each form in which a served file can hold it, parted too.
    let served = "~/keys-9026/4417-lamp";
    check(served, served, true);
    for (between, at) in BLANKS
        .iter()
        .flat_map(|b| (1..served.len()).map(move |at| (b, at)))
    {
        let parted = format!("{}{between}{}", &served[..at], &served[at..]);
        check(served, &parted, true);
    }
    assert!(told > 20_000, "{told}");

    // A kind is read again by its small letters alone, so what the next reader drops
    // parts nothing either.
    for at in 1..KIND.len() {
        let parted = format!("{}X{}", &KIND[..at], &KIND[at..]);
        assert_eq!(whole_word(&parted, in_word, 200), WITHHELD, "{parted}");
    }

    for own in [
        "explore",
        "develop",
        "commit-pr",
        "adversarial-review",
        "code-review-specialist",
        "verify-failed:develop",
        "awaiting-human-merge",
        "scripts-verify.sh--fast",
        "0.12.80",
        "v1.2.3",
        "claude-opus-5-6",
        "handoff",
        "runner-never-started",
        "stable",
    ] {
        assert_eq!(whole_word(own, in_word, 200), own);
    }
    // One that only its escapes tell leaves a line withheld, and not empty.
    let told = "at corp\\bob\\/4417-lamp end";
    assert_eq!(line(told, in_reason, 200), WITHHELD);
    // And one that is parted beside its escapes.
    for parted in [
        "lan tern\\ud83d\\ude009door7lamp",
        "lan/tern\\u005cud83d\\u005cude009door7lamp",
    ] {
        assert_eq!(line(parted, in_reason, 200), WITHHELD, "{parted}");
        assert_eq!(whole_word(parted, in_word, 200), WITHHELD, "{parted}");
    }
    let said = "The gate ended with 1: scripts/verify.sh (cut), see step 4 of 7.";
    assert_eq!(line(said, in_reason, 200), said);
}
