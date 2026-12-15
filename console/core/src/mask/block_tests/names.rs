//! A line with a mark the mask left on it is judged by its mark, and no
//! private name holds a character of the mask's forms or a piece of a
//! key's marker.

use super::*;

const OPENSSH_RSA: [(&str, &str); 2] = [
    (
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAlwAAAAdzc2gtcn",
        "BAAAAlwAAAAd",
    ),
    (
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAEFwAAAAdzc2gtcn",
        "BAAAEFwAAAAd",
    ),
];

#[test]
fn a_private_name_that_holds_a_character_of_the_mask_forms_is_refused() {
    for name in ["**zc2gtcn", "zc2g*tcn", "[zc2gtcn", "zc2gtcn]", "a[b]c"] {
        let why = super::super::private_names(&[name.to_string(), "build-host".to_string()])
            .expect_err(name);
        assert!(why.contains("--private"), "{why}");
    }
    assert!(super::super::private_names(&["zc2gtcn".to_string()]).is_ok());
}

#[test]
fn a_private_name_that_is_a_piece_of_a_key_marker_is_left_out() {
    for name in [
        "begin",
        "BEGIN",
        "openssh",
        "OpenSSH",
        "encrypted",
        "Proc-Type",
        "dek-info",
        "-----END",
        "-----BEGIN",
        "private key",
        "a private k",
        "pgp secret",
        "be\u{200b}gin",
        "  begin  ",
    ] {
        let re = super::super::private_names(&[name.to_string(), "build-host".to_string()])
            .expect(name);
        let re = re.expect("the host name stands, so the mask stands");
        assert!(
            re.is_match("go to build-host tonight"),
            "the host stopped being masked beside {name}"
        );
        assert!(
            !re.is_match(&format!("the word is {name} now")),
            "{name} was masked, though it is a piece of a marker"
        );
    }
    for name in ["build-host", "backend.local", "secure-host", "zc2gtcn"] {
        assert!(
            super::super::private_names(&[name.to_string()]).is_ok(),
            "{name}"
        );
    }
}

// The console's file of a key's entries, each masked with the values of `s`
// and then with a name pass over what the values pass wrote.
fn written(s: &Setup, name: &regex::Regex, entries: &[String]) -> Vec<String> {
    entries
        .iter()
        .flat_map(|e| {
            console_lines(&super::super::hide(
                Some(name),
                &mask_by(&s.masks.whole, None, e, false),
            ))
        })
        .collect()
}

#[test]
fn a_line_with_what_is_left_of_a_mask_form_keeps_the_key_hidden_in_every_window() {
    let name = regex::Regex::new(r"(?i)\*\*zc2gtcn").expect("a pattern");
    for (seed, (first, v)) in OPENSSH_RSA.iter().enumerate() {
        let body = made_body(&[first, "NhAAAAAwEAAQAA"], 12, 70, seed as u64 + 31);
        for s in holding(v) {
            for per in [1, 2] {
                for footer in [true, false] {
                    let entries = key_entries("OPENSSH PRIVATE KEY", &body, per, footer);
                    let lines = written(&s, &name, &entries);
                    assert!(
                        lines.iter().any(|l| l.contains("A*[private name]")),
                        "{lines:?}"
                    );
                    windows_hidden(&lines, &body[1..]);
                }
            }
        }
    }
    // What a later pass leaves of a run or a name, by hand.
    let body = made_body(&[], 8, 64, 37);
    for left in [
        "*",
        "**",
        "*x",
        "[priv",
        "[private addr",
        "ate name]",
        "ss]",
    ] {
        let mut lines = vec![format!("{}{left}{}", &body[0][..30], &body[0][40..])];
        lines.extend(body[1..].iter().cloned());
        lines.push("done".to_string());
        let lines: Vec<String> = lines.iter().flat_map(|l| console_lines(l)).collect();
        windows_hidden(&lines, &body[1..]);
    }
}

#[test]
fn a_line_with_brackets_or_stars_of_its_own_is_no_mark() {
    for line in [
        "[step develop] @developer ran the gate",
        "\u{1b}]0;evil\u{7} console line",
        "x[0] = 1",
        "rating: *** stars",
        "a * b",
        "[1, 2]",
    ] {
        let lines = vec![line.to_string(), "build ok".to_string()];
        let (out, tail) = mask_lines_by(&lines, &|l| mask_by(&none(), None, l, true));
        let first = if line.contains("***") { "***" } else { line };
        assert_eq!(out, [first, "build ok"], "{line:?}");
        assert_eq!(tail, None);
    }
}

fn windows_hidden(written: &[String], body: &[String]) {
    for from in 0..written.len() {
        for to in from + 1..=written.len() {
            let (out, tail) =
                mask_lines_by(&written[from..to], &|l| mask_by(&none(), None, l, true));
            let shown = &out[..tail.unwrap_or(out.len())];
            for line in body {
                for piece in line.as_bytes().windows(12) {
                    let piece = std::str::from_utf8(piece).expect("base64 is text");
                    assert!(
                        !shown.iter().any(|o| o.contains(piece)),
                        "{from}..{to}: {shown:?}"
                    );
                }
            }
        }
    }
}
