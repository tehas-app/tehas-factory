//! The mask's private names hold no character of the mask's own forms, and
//! a key stays hidden when the console's file is read back in any window,
//! with names and values held. The names
//! are set once for a process, so the law stands alone in its own binary.
#![cfg(feature = "mask")]

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

// A key's body made fresh for the law: lines of `width` characters drawn
// from `seed`, the first lines opening as `starts` gives.
fn made_body(starts: &[&str], lines: usize, width: usize, seed: u64) -> Vec<String> {
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        char::from(BASE64[(x >> 58) as usize])
    };
    (0..lines)
        .map(|i| {
            let mut line = starts.get(i).copied().unwrap_or("").to_string();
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

fn hidden_in_every_window(written: &[String], body: &[String], what: &str) {
    for from in 0..written.len() {
        for to in from + 1..=written.len() {
            let (out, tail) = tehas_core::mask::mask_lines(&written[from..to]);
            let shown = &out[..tail.unwrap_or(out.len())];
            for line in body {
                for piece in line.as_bytes().windows(12) {
                    let piece = std::str::from_utf8(piece).expect("base64 is text");
                    assert!(
                        !shown.iter().any(|o| o.contains(piece)),
                        "{what}, {from}..{to}: {shown:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_key_the_mask_writes_names_and_values_into_stays_hidden_when_read_back() {
    std::env::set_var("X_TOKEN", "BAAAAlwAAAAd");
    std::env::set_var("DEPLOY_KEYS", "BAAAEFwAAAAd Zq9xLm2Pw8RtYb4K");
    let names: Vec<String> = [
        "MIIEpAIBAAKCAQEA",
        "ANBgkqhkiG9w0BAQEFAASC",
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmU",
    ]
    .map(String::from)
    .to_vec();
    let mut with_stars = names.clone();
    with_stars.push("**zc2gtcn".to_string());
    let refused = tehas_core::mask::set_private(&with_stars);
    // Set once: when the names above were refused, these are the names.
    tehas_core::mask::set_private(&names).expect("names of no mask form");
    let openssh = "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAA";
    for (seed, (words, first, second)) in [
        (
            "OPENSSH PRIVATE KEY",
            format!("{openssh}AlwAAAAdzc2gtcn"),
            "NhAAAAAwEAAQAAAIEA",
        ),
        (
            "OPENSSH PRIVATE KEY",
            format!("{openssh}EFwAAAAdzc2gtcn"),
            "NhAAAAAwEAAQAABAEA",
        ),
        (
            "OPENSSH PRIVATE KEY",
            format!("{openssh}AMwAAAAtzc2gtZW"),
            "QyNTUxOQAAACD",
        ),
        (
            "PRIVATE KEY",
            "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQ".to_string(),
            "",
        ),
        ("RSA PRIVATE KEY", "MIIEpAIBAAKCAQEA".to_string(), ""),
    ]
    .iter()
    .enumerate()
    {
        let body = made_body(&[first.as_str(), second], 8, 70, seed as u64 + 71);
        for per in [1, 2] {
            for footer in [true, false] {
                let mut entries = vec![format!("log: -----BEGIN {words}-----")];
                entries.extend(body.chunks(per).map(|c| c.join("\n")));
                if footer {
                    entries.push(format!("-----END {words}-----"));
                }
                entries.push("done".to_string());
                let written: Vec<String> = entries
                    .iter()
                    .flat_map(|e| console_lines(&tehas_core::mask::mask(e)))
                    .collect();
                hidden_in_every_window(&written, &body[1..], &format!("{words} {per} {footer}"));
            }
        }
    }
    let why = refused.expect_err("a name that holds a mask form is refused");
    assert!(why.contains("--private"), "{why}");
}
