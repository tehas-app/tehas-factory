//! A line the writing mask marked is judged by its mark when a key is read
//! back from the console's file.

use super::*;

// The openings of the first two body lines of keys made for the law.
const OPENSSH_RSA: [(&str, &str); 2] = [
    (
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAlwAAAAdzc2gtcn",
        "NhAAAAAwEAAQAAAIEA",
    ),
    (
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAEFwAAAAdzc2gtcn",
        "NhAAAAAwEAAQAABAEA",
    ),
];

#[test]
fn a_key_the_writing_mask_marked_stays_hidden_in_every_window() {
    for (seed, (first, second)) in OPENSSH_RSA.iter().enumerate() {
        let body = made_body(&[first, second], 12, 70, seed as u64 + 11);
        for s in holding(first) {
            for per in [1, 2] {
                for footer in [true, false] {
                    let entries = key_entries("OPENSSH PRIVATE KEY", &body, per, footer);
                    every_window_hidden(&s, &entries, &strs(&body), &format!("{per} {footer}"));
                }
            }
        }
    }
}

#[test]
fn a_run_of_lines_the_writing_mask_marked_mutes_and_a_plain_line_ends_it() {
    let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
    for (window, muted) in [
        (lines(&[body, "AbCd***", "Zq9x***Lm2P", "after"]), 3),
        (lines(&[body, "***", "[private name]", "after"]), 3),
        (lines(&[body, "", "\r", body, "after"]), 4),
    ] {
        let (out, tail) = mask_lines_by(&window, &|l| mask_by(&none(), None, l, true));
        for (i, line) in out.iter().enumerate() {
            if i < muted {
                assert!(
                    line == "***" || line.trim().is_empty(),
                    "{window:?}: {out:?}"
                );
            } else {
                assert_eq!(line, &window[i], "{window:?}");
            }
        }
        assert_eq!(tail, None, "{window:?}");
    }
}
