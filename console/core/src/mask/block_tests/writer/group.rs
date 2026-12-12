//! While a key is open the text of the entry goes through the masks of the
//! whole text as one text, so a value of several lines is matched whole
//! wherever its lines stand, and a value that holds a marker the mask keeps
//! is matched whole too.

use super::*;

// A value of three lines, one of them shaped as a key's line.
const KEYED: &str = "Zm9vYmFyYmF6cXV4cXV1eDEy";
const PLAIN_A: &str = "admin-login-name";
const PLAIN_B: &str = "open-sesame-word";

// The settings that hold a value of several lines: a list setting holds each
// of its words, and a literal of the host's file holds no text with white
// space in it.
fn env_holdings(value: &str) -> Vec<Setup> {
    vec![
        setup(&[("DEPLOY_SECRET", value)], &[]),
        setup(
            &[("DEPLOY_KEYS", &format!("{value} Zq9xLm2Pw8RtYb4K"))],
            &[],
        ),
    ]
}

// The value with its keyed line at `at` of its three lines.
fn value_with(at: usize) -> String {
    let mut lines = vec![PLAIN_A, PLAIN_B];
    lines.insert(at.min(2), KEYED);
    lines.join("\n")
}

// The file of the entry that prints `value`, after a line that opens a key
// with no footer of its own, and no window of it read back: none of `own`
// stands in any of them.
fn hidden_while_open(s: &Setup, value: &str, own: &[&str], what: &str) {
    let entries = vec![
        "./id_rsa:1:-----BEGIN RSA PRIVATE KEY-----".to_string(),
        format!("env dump:\n{value}\nend"),
        "done".to_string(),
    ];
    let own: Vec<String> = own.iter().map(|l| l.to_string()).collect();
    for sums in [false, true] {
        for restart in [false, true] {
            let file = written(s, sums, &entries, restart);
            let found = shown_body(&file, &own);
            assert!(found.is_none(), "{what} {sums} {restart}: {file:?}");
            for from in 0..file.len() {
                for to in from + 1..=file.len() {
                    let out =
                        mask_lines_by(&file[from..to], &|l| mask_by(&s.masks.lines, None, l, true))
                            .0;
                    let found = shown_body(&out, &own);
                    assert!(
                        found.is_none(),
                        "{what} {sums} {restart}, {from}..{to}: {out:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_value_of_several_lines_printed_while_a_key_is_open_is_hidden_whole() {
    for at in 0..3 {
        let value = value_with(at);
        for s in env_holdings(&value) {
            hidden_while_open(
                &s,
                &value,
                &[KEYED, PLAIN_A, PLAIN_B],
                &format!("keyed at {at}"),
            );
        }
    }
}

// The two lines of a value that holds a marker between them, and the marker
// of a key other than the one the layout has open.
const PIECES: [&str; 2] = ["Xy7qDeployUser", "Qz9secretToken"];

fn marker(footer: bool) -> &'static str {
    if footer {
        "-----END EC PRIVATE KEY-----"
    } else {
        "-----BEGIN EC PRIVATE KEY-----***"
    }
}

fn marker_value(footer: bool, joined: bool) -> String {
    let join = if joined { "" } else { "\n" };
    format!("{}{join}{}{join}{}", PIECES[0], marker(footer), PIECES[1])
}

// The whole text masks hide the value whole and keep the marker as it was
// written.
fn hidden_whole_by_the_text_masks(s: &Setup, value: &str, what: &str) {
    let text = format!("pw is\n{value}\nok");
    let outs = [
        mask_by(&s.masks.whole, None, &text, false),
        mask_by(&none(), Some(&s.sums), &text, false),
    ];
    for (path, out) in outs.iter().enumerate() {
        for piece in PIECES {
            assert!(!out.contains(piece), "{what}, text mask {path}: {out}");
        }
        assert!(
            out.contains(marker(true)) || out.contains(marker(false)),
            "{what}, text mask {path}: the marker went: {out}"
        );
    }
    // The mask of the log's lines reads each of its lines back hidden.
    let lines = lines_of(&text);
    let out = line_masked(&lines, &|l| mask_by(&s.masks.lines, None, l, true));
    shows_none(&[out], PIECES.as_slice(), what);
}

#[test]
fn a_value_of_several_lines_that_holds_a_key_marker_is_hidden_whole() {
    for footer in [true, false] {
        let value = marker_value(footer, false);
        for s in env_holdings(&value) {
            hidden_while_open(&s, &value, &PIECES, "while a key is open");
            hidden_whole_by_the_text_masks(&s, &value, "of several lines");
        }
    }
}

#[test]
fn a_value_of_one_line_that_holds_a_key_marker_is_hidden_whole() {
    for footer in [true, false] {
        let value = marker_value(footer, true);
        // A setting that holds words of a list cannot hold a line with a
        // marker in it: its words stand apart. The plain settings hold it.
        let holdings = [
            setup(&[("DEPLOY_SECRET", &value)], &[]),
            setup(&[("X_TOKEN", &value)], &[]),
        ];
        for s in &holdings {
            hidden_whole_by_the_text_masks(s, &value, "of one line");
        }
    }
}
