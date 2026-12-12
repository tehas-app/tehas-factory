//! A second mask keeps the markers the first one wrote as they are.

use super::*;

// The values this law holds in the mask's settings, the lines each setting
// holds whole.
fn held() -> Vec<String> {
    let mut values = marker_pieces();
    values.extend(
        [
            "=\n-----E",
            "=\n-----END RSA PRIVATE KEY----",
            "KEY-----\naf",
            "-----\nafter",
            "```\n-----BEGIN",
            "1\t-----BEGIN",
            "<==\n-----BEGIN",
        ]
        .map(String::from),
    );
    for other in &OTHER {
        let footer = format!("-----END {}-----", other.words);
        let last = other.body[2];
        let end = &last[last.len() - 1..];
        values.push(format!("{end}\n{footer}"));
        values.push(format!("{end}\n{footer}\naf"));
    }
    values
}

// The markers the mask keeps as they are written in a masked text: a header
// it hid, with its stars, and a footer.
fn kept_markers(s: &str) -> Vec<String> {
    let marker = regex::Regex::new(r"-----BEGIN [A-Z ]+-----\*\*\*|-----END [A-Z ]+-----")
        .expect("a pattern");
    marker
        .find_iter(s)
        .map(|m| m.as_str().to_string())
        .collect()
}

#[test]
fn a_second_mask_keeps_every_hidden_header_and_footer_of_the_first() {
    let mut texts: Vec<String> = Vec::new();
    for other in &OTHER {
        let w = other.words;
        let [b0, b1, b2] = other.body;
        texts.extend(other.shown());
        for lead in ["```\n", "1\t", "<==\n", "id_rsa:1:", ""] {
            texts.push(format!("{lead}-----BEGIN {w}-----\n{b0}\n{b1}"));
        }
        texts.push(format!("{b2}\n-----END {w}-----\nafter"));
        texts.push(format!("***\n-----END {w}-----"));
        texts.push(format!("1\t***\n2\t-----END {w}-----\n3\tdone"));
    }
    for v in &held() {
        for s in holding(v) {
            for text in &texts {
                for (values, sums, lines) in [
                    (&s.masks.whole, None, false),
                    (&s.masks.lines, None, true),
                    (&none(), Some(&s.sums), false),
                    (&none(), Some(&s.sums), true),
                ] {
                    let once = mask_by(values, sums, text, lines);
                    let twice = mask_by(values, sums, &once, lines);
                    let kept = kept_markers(&once);
                    assert!(!kept.is_empty(), "{v:?} {text:?}: {once:?}");
                    assert_eq!(kept_markers(&twice), kept, "{v:?} {text:?}: {twice:?}");
                }
            }
        }
    }
}
