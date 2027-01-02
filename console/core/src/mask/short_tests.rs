//! A pattern is not given a text it cannot match in, and none it can match in
//! is kept from it. The texts are made up here, the same on every run.

use super::*;

/// The patterns of the shapes, each with the shortest texts it matches, one
/// for each byte that lets it search.
fn all() -> [(&'static Shape, Vec<String>); 7] {
    let token = "ABCD1234efgh5678";
    [
        (&URL_PASSWORD, vec!["a://:x@".into()]),
        (&SECRET_ASSIGNMENT, vec!["KEY=x".into()]),
        (&KEYED_SECRET, vec!["token:x".into(), "token=x".into()]),
        (
            &BEARER,
            vec![format!("bearer {token}"), format!("bearer\t{token}")],
        ),
        // Built here, not written out: scripts/check-generic.sh reads this file too.
        (
            &PRIVATE_IPV4,
            vec![[10, 1, 1, 1].map(|n| n.to_string()).join(".")],
        ),
        (&PRIVATE_IPV6, vec![["fd00", "", ""].join(":")]),
        (&TAILNET_NAME, vec![["a", "ts", "net"].join(".")]),
    ]
}

/// Pieces that make each shape when they stand in order, and that break it
/// when they do not.
#[rustfmt::skip]
const PIECES: [&str; 45] = [
    "a", "5", "é", "K", "ſ", " ", "\t", "\r", "\n", ".", ":", "=", "@", "/", "-", "_", "\"", "'",
    "\\", "*", "[", "]", "%", "\u{1b}[2K", "https://", "robot:", "pw9z", "host", "TOKEN", "MY_KEY",
    "apiKey", "password", "Bearer", "bearer ", "abcdefgh", "ABCD1234efgh5678", "10.", "192.168",
    "100.64", ".1.2", "fd00", "fe80", ":ab12:", ".ts", ".net",
];

fn next(seed: &mut u64) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 11) as usize
}

#[test]
fn each_byte_that_lets_a_pattern_search_does() {
    for (shape, texts) in all() {
        assert_eq!(shape.needs.len(), texts.len());
        for text in texts {
            assert!(shape.pattern.is_match(&text), "{text:?}");
            assert!(shape.on(&text).is_some(), "{text:?}");
            assert_ne!(mask(&text), text);
        }
    }
}

#[test]
fn a_text_a_pattern_matches_in_is_given_to_it() {
    let mut seed = 0x9e37_79b9_7f4a_7c15;
    let mut matched = [0; 7];
    for _ in 0..100_000 {
        let text: String = (0..1 + next(&mut seed) % 9)
            .map(|_| PIECES[next(&mut seed) % PIECES.len()])
            .collect();
        for (n, (shape, _)) in all().iter().enumerate() {
            if shape.pattern.is_match(&text) {
                matched[n] += 1;
                assert!(shape.on(&text).is_some(), "{} in {text:?}", shape.pattern);
            }
        }
    }
    assert!(matched.iter().all(|n| *n > 10), "{matched:?}");
}

#[test]
fn a_short_plain_line_is_given_to_no_pattern() {
    let searches = |lines: &[&str]| {
        let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        SEARCHES.with(|n| n.set(0));
        mask_lines(&lines);
        SEARCHES.with(std::cell::Cell::get)
    };
    assert_eq!(searches(&["plain", "", "5", "42%\r", "\u{1b}[2K", "é"]), 0);
    // The count counts: one pattern wants a `@`, two a dot.
    assert_eq!(searches(&["a@b"]), 1);
    assert_eq!(searches(&["."]), 2);
}

#[test]
fn no_ascii_character_is_a_format_character() {
    assert!(!('\0'..='\x7f').any(crate::textcheck::invisible));
}

#[test]
fn the_soft_hyphen_is_a_format_character() {
    assert!(is_format('\u{ad}'));
    let token = format!("ghp_{}", "a".repeat(36));
    let within = crate::testing::spread_by(&token, '\u{ad}');
    assert_eq!(mask(&format!("at {within} it\u{ad}")), "at ghp_*** it");
}
