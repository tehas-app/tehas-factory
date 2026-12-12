//! A key's footer ends its key on read back in every window, whatever
//! value is held.

use super::*;

const WORDS: &str = "RSA PRIVATE KEY";

// A key's body with its last line ending in `end`.
fn body_ending(end: &str, seed: u64) -> Vec<String> {
    let mut body = made_body(&["MIIEpAIBAAKCAQEA"], 10, 64, seed);
    let last = body.pop().expect("a body");
    body.push(format!("{}{end}", last.trim_end_matches('=')));
    body
}

// The key's entries.
fn shapes(inner: &[String], per: usize) -> Vec<String> {
    let mut entries = vec![format!("log: -----BEGIN {WORDS}-----")];
    let (last, rest) = inner.split_last().expect("a body");
    entries.extend(rest.chunks(per).map(|c| c.join("\n")));
    entries.push(format!("{last}\n-----END {WORDS}-----\nafter the key"));
    entries.push("done".to_string());
    entries
}

// The values held.
fn cutting(end: &str) -> Vec<String> {
    let footer = format!("-----END {WORDS}-----");
    let mut values = vec!["=\n-----E".to_string()];
    for k in [1, 2, 3, 5, 6, 7, 9, 13, footer.len() - 1, footer.len()] {
        values.push(format!("{end}\n{}", &footer[..k]));
    }
    values.push(format!("{end}\n{footer}\naf"));
    values
}

#[test]
fn a_key_with_its_footer_stays_hidden_in_every_window() {
    for (seed, end) in ["x=", "xy==", "Q"].iter().enumerate() {
        let body = body_ending(end, seed as u64 + 41);
        let last = &end[end.len() - 1..];
        let plain: Vec<String> = std::iter::once("the cycle is running".to_string())
            .chain(body.iter().cloned())
            .collect();
        let own: Vec<String> = [
            "Proc-Type: 4,ENCRYPTED",
            "DEK-Info: AES-128-CBC,0F0D94D3BB09B33DF453045B9ECC3441",
            "",
        ]
        .iter()
        .map(|l| l.to_string())
        .chain(body.iter().cloned())
        .collect();
        for v in cutting(last) {
            for s in holding(&v) {
                for (inner, per) in [(&plain, 1), (&plain, 2), (&own, 3), (&own, 4)] {
                    let entries = shapes(inner, per);
                    every_window_hidden(&s, &entries, &strs(&body), &format!("{v:?} {per}"));
                }
            }
        }
    }
}
