//! A private name is no piece of a key's marker, and the console's writer,
//! with names and values held, leaves no line of a key's body in its file
//! or in any window of it read back. The names and values are set once for
//! a process, so the law stands alone in its own binary.
#![cfg(feature = "mask")]

use tehas_core::mask::{mask, mask_lines, KeyState};

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

// A key's body made fresh for the law: lines of `width` characters drawn
// from `seed`, the first opening as `start` gives.
fn made_body(start: &str, lines: usize, width: usize, seed: u64) -> Vec<String> {
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        char::from(BASE64[(x >> 58) as usize])
    };
    (0..lines)
        .map(|i| {
            let mut line = if i == 0 {
                start.to_string()
            } else {
                String::new()
            };
            while line.len() < width {
                line.push(next());
            }
            line
        })
        .collect()
}

// An entry's text as the console's file holds it.
fn console_lines(text: &str) -> Vec<String> {
    let columns = tehas_core::secret::ENTRY_PREFIX_COLUMNS;
    text.split('\n')
        .enumerate()
        .map(|(i, line)| match i {
            0 => format!("{:w$} {line}", "12:00:00 log", w = columns - 1),
            _ => format!("{:columns$}{line}", ""),
        })
        .collect()
}

fn shown_body<'a>(out: &'a [String], body: &[String]) -> Option<&'a String> {
    out.iter().find(|o| {
        body.iter().any(|line| {
            line.as_bytes()
                .windows(16)
                .any(|p| o.contains(std::str::from_utf8(p).expect("base64 is text")))
        })
    })
}

#[test]
fn a_key_written_with_names_and_values_held_leaves_no_body_line() {
    std::env::set_var("X_TOKEN", "```\n-----BEGIN");
    std::env::set_var(
        "DEPLOY_KEYS",
        "1\t-----BEGIN <==\n-----BEGIN Zq9xLm2Pw8RtYb4K",
    );
    let w = "RSA PRIVATE KEY";
    let body = made_body("MIIEpAIBAAKCAQEA", 10, 64, 301);
    // A bracketed name is still refused, and the refusal keeps the names
    // below the first ones the process sets.
    let refused =
        tehas_core::mask::set_private(&["host[key]".to_string(), "build-host".to_string()]);
    assert!(refused.expect_err("a bracketed name").contains("--private"));
    let names: Vec<String> = ["AAAA", &body[8][20..30], "MIIEpAIBAAKCAQEA", "build-host"]
        .map(String::from)
        .to_vec();
    tehas_core::mask::set_private(&names).expect("names of no marker");
    let header = format!("-----BEGIN {w}-----");
    let footer = format!("-----END {w}-----");
    let b = |r: std::ops::Range<usize>| body[r].join("\n");
    for entries in [
        vec![
            "I will look at the key file.".to_string(),
            header.clone(),
            "Now the next lines.".to_string(),
            b(0..9),
            "That is enough of it.".to_string(),
        ],
        vec![
            format!("```\n{header}"),
            "agent b: build ok".to_string(),
            b(0..9),
            format!("{}\n{footer}\nafter the key", body[9]),
            "done".to_string(),
        ],
        vec![
            format!("1\t{header}"),
            b(0..2),
            "agent b: build ok".to_string(),
            b(2..4),
            "agent b: tests ok".to_string(),
            format!("{}\n{footer}", b(4..10)),
            "done".to_string(),
        ],
    ] {
        let mut state = KeyState::new();
        let file: Vec<String> = entries
            .iter()
            .flat_map(|e| console_lines(&mask(&state.mask_entry(e))))
            .collect();
        assert!(shown_body(&file, &body).is_none(), "{file:?}");
        for from in 0..file.len() {
            for to in from + 1..=file.len() {
                let out = mask_lines(&file[from..to]).0;
                assert!(shown_body(&out, &body).is_none(), "{from}..{to}: {out:?}");
            }
        }
    }
    // A piece of a key's marker is left out of the list, not a stop.
    for n in ["begin", "openssh", "-----END", "ENCRYPTED"] {
        tehas_core::mask::set_private(&[n.to_string(), "build-host".to_string()])
            .expect("a piece of a marker stops nothing");
    }
}
