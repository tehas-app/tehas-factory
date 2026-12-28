//! The searches of the shapes that a text cannot need are left out, and what
//! is written stays the same.

use super::*;

/// The shapes with every pattern searched, whatever the text holds.
fn searched_all(s: &str) -> String {
    let s = crate::secret::hide(s);
    let s = URL_PASSWORD.replace_all(&s, "${1}***@");
    let s = SECRET_ASSIGNMENT.replace_all(&s, "${1}***");
    let s = KEYED_SECRET.replace_all(&s, "${1}***");
    let s = BEARER.replace_all(&s, "${1}***");
    let s = PRIVATE_IPV4.replace_all(&s, private_address);
    let s = PRIVATE_IPV6.replace_all(&s, private_address);
    let s = TAILNET_NAME.replace_all(&s, "[private name]");
    hide(PRIVATE.get().and_then(Option::as_ref), &s)
}

/// Pieces that make each shape when they stand in order, and that break it
/// when they do not.
const PIECES: [&str; 46] = [
    "a", "5", "é", "K", "ſ", " ", "\t", "\r", "\n", ".", ":", "=", "@", "/", "-", "_", "\"", "'",
    "\\", "*", "[", "]", "%", "\u{1b}[2K", "https://", "robot:", "pw9z", "host", "TOKEN", "MY_KEY",
    "apiKey", "password", "Bearer", "bearer ", "abcdefgh", "ABCD1234efgh5678", "10.", "192.168",
    "100.64", ".1.2", "fd00", "fe80", "::1", ":ab12", ".ts.net", "box-1",
];

fn next(seed: &mut u64) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 11) as usize
}

#[test]
fn a_search_left_out_would_have_found_nothing() {
    let mut seed = 0x9e37_79b9_7f4a_7c15;
    let mut hidden = 0;
    for _ in 0..200_000 {
        let text: String = (0..1 + next(&mut seed) % 9)
            .map(|_| PIECES[next(&mut seed) % PIECES.len()])
            .collect();
        let all = searched_all(&text);
        hidden += usize::from(all != text);
        assert_eq!(shapes(&text), all, "{text:?}");
    }
    assert!(hidden > 1_000, "only {hidden} texts held a shape");
    // Each shape alone, the shortest text that holds it.
    for text in [
        "a://:x@",
        "KEY=x",
        "token:x",
        "bearer ABCD1234efgh5678",
        "bearer\tABCD1234efgh5678",
        "10.1.1.1",
        "fd00::",
        "a.ts.net",
    ] {
        assert_ne!(shapes(text), text);
        assert_eq!(shapes(text), searched_all(text));
    }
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
