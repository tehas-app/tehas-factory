//! The key block rule runs before secret values are hidden, on every path:
//! the console mask, the line mask, and the mask of values given as sums.

use super::{
    mask_by, mask_lines_by, secret_list, secret_masks, secret_values, sums, KeyState, Masks, Values,
};

// The first body line of every unencrypted ed25519 key in OpenSSH format.
const OPENSSH_FIRST: &str =
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW";

/// A key: its type words and its body lines.
struct Key {
    words: &'static str,
    body: [&'static str; 3],
}

impl Key {
    fn armored(&self) -> String {
        format!(
            "-----BEGIN {w}-----\n{}\n-----END {w}-----",
            self.body.join("\n"),
            w = self.words
        )
    }

    // The ways a text holds the key: on its lines, on one line, and split by
    // a format character inside its header and between its header and body.
    fn shown(&self) -> Vec<String> {
        let w = self.words;
        let one = self.body.concat();
        vec![
            format!("log: {}\nafter", self.armored()),
            format!("log: -----BEGIN {w}-----{one}-----END {w}----- after"),
            format!("log: {}\nafter", self.armored()).replacen("BEGIN", "BE\u{200b}GIN", 1),
            format!("log: -----BEGIN {w}-----\u{200b}{one}-----END {w}----- after"),
            format!(
                "log: -----BEGIN {}-----{one}-----END {w}----- after",
                w.replacen(' ', "\u{200b} ", 1)
            ),
        ]
    }
}

// Held under a secret name in the laws.
const HELD: [Key; 4] = [
    Key {
        words: "OPENSSH PRIVATE KEY",
        body: [
            OPENSSH_FIRST,
            "QyNTUxOQAAACBq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5AAAAJhLm2Pw8",
            "AAAEDq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5==",
        ],
    },
    Key {
        words: "PRIVATE KEY",
        body: [
            "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQCq7Zt5Qp8Wm2Lx",
            "7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1Bn4Mq8We3RtYb",
            "Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8Zq9xRt=",
        ],
    },
    Key {
        words: "ENCRYPTED PRIVATE KEY",
        body: [
            "MIIFHDBOBgkqhkiG9w0BBQ0wQTApBgkqhkiG9w0BBQwwHAQIq7Zt5Qp8Wm2LAgIIA",
            "x7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1Bn4Mq8We3RtY",
            "b4KWn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8=",
        ],
    },
    Key {
        words: "RSA PRIVATE KEY",
        body: [
            "MIIEowIBAAKCAQEAq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd",
            "Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1Bn4Mq8We3RtYb4KWn3Hd7Fs1",
            "Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8Zq9xRt4Yb6Nm=",
        ],
    },
];

// Another key of each kind, in the text.
const OTHER: [Key; 4] = [
    Key {
        words: "OPENSSH PRIVATE KEY",
        body: [
            OPENSSH_FIRST,
            "QyNTUxOQAAACDzQ7xWn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1AAAAJhXs4Kd7",
            "AAAEDzQ7xWn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1==",
        ],
    },
    Key {
        words: "PRIVATE KEY",
        body: [
            "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQDzQ7xWn3Hd7Fs1",
            "Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8Zq9xRt4Yb6NmP",
            "Wq2Lm9Pb7Ns2Xq5Lw9Hd3Mv6Ht2Wq8Pj4Xz1Kc9Rb5Ns3Ld7Gf3Yd8Sx1Tn6Ce=",
        ],
    },
    Key {
        words: "ENCRYPTED PRIVATE KEY",
        body: [
            "MIIFHDBOBgkqhkiG9w0BBQ0wQTApBgkqhkiG9w0BBQwwHAQIzQ7xWn3Hd7FsAgIIA",
            "1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8Zq9xRt4Yb6Nm",
            "Pw8RtYb4KZq9xLm2Pw8RtYb4KWn3Hd7Fs1Gc5Jv8TQyNTUxOQAAACDzQ7xWn3H=",
        ],
    },
    Key {
        words: "RSA PRIVATE KEY",
        body: [
            "MIIEpAIBAAKCAQEAzQ7xWn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui",
            "T8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8Zq9xRt4Yb6NmPw8RtYb4KZq9",
            "xLm2Pw8RtYb4KWn3Hd7Fs1Gc5Jv8TQyNTUxOQAAACDzQ7xWn3Hd7Fs1Gc5Jv8T=",
        ],
    },
];

/// The values of some settings and literals, as each path holds them.
struct Setup {
    masks: Masks,
    sums: sums::Sums,
}

fn setup(vars: &[(&str, &str)], models: &[String]) -> Setup {
    let vars = || vars.iter().map(|(n, v)| (n.to_string(), v.to_string()));
    let held = secret_list(vars(), models);
    let line = sums::line_with(&held.whole, &held.lines, &held.forms, &[6; 16]);
    Setup {
        masks: secret_masks(vars(), models),
        sums: sums::parse(&line).expect("the values are taken"),
    }
}

fn none() -> Values {
    Values::Steps(Vec::new())
}

fn lines_of(text: &str) -> Vec<String> {
    text.split('\n').map(String::from).collect()
}

// The line mask of a text read line by line, joined again.
fn line_masked(lines: &[String], mask: &dyn Fn(&str) -> String) -> String {
    mask_lines_by(lines, mask).0.join("\n")
}

/// The text through the console mask, the line mask, and both again with
/// the values given as sums, as the MCP server holds them.
fn every_path(s: &Setup, text: &str) -> [String; 4] {
    let lines = lines_of(text);
    [
        mask_by(&s.masks.whole, None, text, false),
        line_masked(&lines, &|l| mask_by(&s.masks.lines, None, l, true)),
        mask_by(&none(), Some(&s.sums), text, false),
        line_masked(&lines, &|l| mask_by(&none(), Some(&s.sums), l, true)),
    ]
}

fn shows_none(outs: &[String], body: &[&str], what: &str) {
    for (path, out) in outs.iter().enumerate() {
        for line in body {
            assert!(!out.contains(line), "{what}, path {path}: {out}");
        }
    }
}

// Every other key, in every way a text holds it, prints no body line on any
// path.
fn every_other_key_hidden(s: &Setup, what: &str) {
    for other in &OTHER {
        for text in other.shown() {
            shows_none(&every_path(s, &text), &other.body, what);
        }
    }
}

#[test]
fn the_block_rule_runs_before_the_values_on_every_path() {
    for key in &HELD {
        for name in ["DEPLOY_KEY", "DEPLOY_KEYS"] {
            let held = key.armored();
            let s = setup(&[(name, &held)], &[]);
            every_other_key_hidden(&s, &format!("{name} = {}", key.words));
        }
    }
}

#[test]
fn a_hidden_block_keeps_the_text_the_rule_writes() {
    let bare = setup(&[], &[]);
    for key in &HELD {
        for name in ["DEPLOY_KEY", "DEPLOY_KEYS"] {
            let s = setup(&[(name, &key.armored())], &[]);
            for other in &OTHER {
                for text in other.shown() {
                    assert_eq!(every_path(&s, &text), every_path(&bare, &text), "{text}");
                }
            }
        }
    }
    let other = &OTHER[3];
    assert_eq!(
        every_path(&bare, &other.shown()[0]),
        [
            "log: -----BEGIN RSA PRIVATE KEY-----***\nafter",
            "log: -----BEGIN RSA PRIVATE KEY-----***\n***\n***\n***\n***\nafter",
            "log: -----BEGIN RSA PRIVATE KEY-----***\nafter",
            "log: -----BEGIN RSA PRIVATE KEY-----***\n***\n***\n***\n***\nafter",
        ]
    );
}

#[test]
fn the_line_mask_reads_a_marker_as_the_mask_reads_it() {
    for other in &OTHER {
        let header = format!("log: -----BE\u{200b}GIN {}-----", other.words);
        // The window ends inside the key, before its footer.
        let lines: Vec<String> = std::iter::once(header)
            .chain(other.body.iter().map(|l| l.to_string()))
            .collect();
        let out = line_masked(&lines, &|l| mask_by(&none(), None, l, true));
        shows_none(&[out], &other.body, other.words);
    }
}

// Every other key printed line by line, each line its own entry of the
// console, and the console's file read back from any line by the line mask:
// no body line prints.
fn every_other_key_hidden_read_back(s: &Setup, what: &str) {
    let bare = none();
    for other in &OTHER {
        let entries = lines_of(&format!("log: {}\nafter", other.armored()));
        for (values, sums) in [(&s.masks.whole, None), (&bare, Some(&s.sums))] {
            let written: Vec<String> = entries
                .iter()
                .map(|e| mask_by(values, sums, e, false))
                .collect();
            for from in 0..written.len() {
                let out = line_masked(&written[from..], &|l| {
                    mask_by(&s.masks.lines, None, l, true)
                });
                shows_none(&[out], &other.body, &format!("{what}, from {from}"));
            }
        }
    }
}

#[test]
fn a_key_written_entry_by_entry_and_read_back_prints_no_body_line() {
    for key in &HELD {
        for name in ["DEPLOY_KEY", "DEPLOY_KEYS"] {
            let s = setup(&[(name, &key.armored())], &[]);
            every_other_key_hidden_read_back(&s, &format!("{name} = {}", key.words));
        }
    }
}
// Pieces of what every key of a kind holds.
fn marker_pieces() -> Vec<String> {
    let mut pieces: Vec<String> = [
        "-----BEGIN",
        "-----BEGIN RSA PRIVATE KEY-----",
        "BEGIN RSA PRIVATE",
        "PRIVATE KEY",
        "ENCRYPTED",
        "OPENSSH PRIVATE",
        "KEY-----",
        "-----END",
        "PGP SECRET KEY BLOCK",
        "----BEGIN",
        "----END RSA",
        "--------",
        OPENSSH_FIRST,
        &OPENSSH_FIRST[4..40],
    ]
    .map(String::from)
    .to_vec();
    pieces.push("-\u{200b}----BEGIN".to_string());
    pieces.push("ENCRY\u{200b}PTED".to_string());
    pieces.push("PRI\u{200b}VATE KEY".to_string());
    pieces
}

// A models.json of one provider whose literal key is `value`.
fn literal(value: &str) -> Vec<String> {
    let text = serde_json::json!({"providers": {"p": {"apiKey": value}}}).to_string();
    super::model_key_values(&text)
}

#[test]
fn a_held_value_is_never_in_whole_a_piece_of_what_every_key_holds() {
    for piece in marker_pieces() {
        let list = format!("{piece} Zq9xLm2Pw8RtYb4K");
        for (vars, models) in [
            (vec![("X_TOKEN", piece.as_str())], Vec::new()),
            (vec![("DEPLOY_KEYS", piece.as_str())], Vec::new()),
            (vec![("DEPLOY_KEYS", list.as_str())], Vec::new()),
            (
                vec![("DEPLOY_SECRET", &format!("{piece}\nZq9xLm2Pw8RtYb4K"))],
                Vec::new(),
            ),
            (Vec::new(), literal(&piece)),
        ] {
            let held = secret_list(
                vars.iter().map(|(n, v)| (n.to_string(), v.to_string())),
                &models,
            );
            let seen = super::without_format(&piece);
            for v in held.whole.iter().chain(&held.lines) {
                assert!(!seen.contains(v.as_str()), "{piece:?} holds {v:?}");
            }
        }
    }
}

#[test]
fn a_masked_header_keeps_its_text_with_any_value_held() {
    let header = "log: -----BEGIN RSA PRIVATE KEY-----***";
    for piece in marker_pieces() {
        for s in [
            setup(&[("X_TOKEN", &piece)], &[]),
            setup(
                &[("DEPLOY_KEYS", &format!("{piece} Zq9xLm2Pw8RtYb4K"))],
                &[],
            ),
            setup(&[], &literal(&piece)),
        ] {
            for out in every_path(&s, header) {
                assert_eq!(out, header, "{piece:?}");
            }
        }
    }
}
// A value of several lines: a line of a setting, a passphrase, and a key.
fn several(key: &Key) -> String {
    format!(
        "user=deploy-bot-7\npassphrase Zt5Qp8Wm2Lx7Rk4N\n{}",
        key.armored()
    )
}

fn own_lines(key: &Key) -> Vec<String> {
    let mut lines = vec![
        "user=deploy-bot-7".to_string(),
        "passphrase Zt5Qp8Wm2Lx7Rk4N".to_string(),
    ];
    lines.extend(
        key.body
            .iter()
            .filter(|l| **l != OPENSSH_FIRST)
            .map(|l| l.to_string()),
    );
    lines
}

#[test]
fn the_line_mask_hides_each_line_of_a_value_of_several_lines() {
    for key in &HELD {
        for name in ["DEPLOY_KEY", "DEPLOY_KEYS"] {
            let value = several(key);
            let s = setup(&[(name, &value)], &[]);
            let own = own_lines(key);
            let own: Vec<&str> = own.iter().map(String::as_str).collect();
            // The value printed whole, after a plain line, and each line alone.
            let mut texts = vec![format!("printed:\n{value}\ndone")];
            texts.extend(own.iter().map(|l| format!("printed:\n{l}\ndone")));
            texts.push(format!("printed:\n{}\ndone", own.join("\n")));
            for text in &texts {
                let outs = every_path(&s, text);
                shows_none(&outs[1..2], &own, name);
                shows_none(&outs[3..4], &own, name);
            }
            // The whole text masks hide the value as a whole.
            let outs = every_path(&s, &format!("printed:\n{value}\ndone"));
            shows_none(&outs[0..1], &own, name);
            shows_none(&outs[2..3], &own, name);
            every_other_key_hidden(&s, name);
        }
    }
}

#[test]
fn the_whole_text_masks_hold_no_line_of_a_value_of_its_own() {
    for key in &HELD {
        let held = secret_list([("DEPLOY_KEY".to_string(), several(key))].into_iter(), &[]);
        for line in own_lines(key) {
            assert!(!held.whole.contains(&line), "{line}");
            assert!(held.lines.contains(&line), "{line}");
        }
        assert!(!held
            .whole
            .iter()
            .chain(&held.lines)
            .any(|v| v == OPENSSH_FIRST));
    }
}

#[test]
fn each_line_held_counts_as_one_value_of_the_sums() {
    let value = "Zq9xLm2Pw8RtYb4K7Hd3\nWn3Hd7Fs1Gc5Jv8T2Lx9\nTk9Bv4Rz1Gf6Uj3Ae5Qp";
    let line = super::sums_line_of(&[value.to_string()], &[2; 16]);
    // The salt, the value whole and as JSON writes it with either line end,
    // and each of its three lines.
    assert_eq!(line.split(' ').count(), 7);
    assert!(sums::parse(&line).is_ok());
    let many: Vec<String> = (0..600).map(|n| format!("Lq{n:08}Hx{n:08}")).collect();
    let line = super::sums_line_of(&[many.join("\n")], &[2; 16]);
    assert_eq!(line.split(' ').count(), 602);
    assert_eq!(
        sums::parse(&line).map(|_| ()).unwrap_err(),
        "more than 512 values"
    );
}
// Settings and models.json literals, held together.
type Given = (Vec<(&'static str, String)>, Vec<String>);

// Every other key prints no body line on any path, read whole or read back.
#[test]
fn every_other_key_stays_hidden_whatever_is_held() {
    let mut held: Vec<Given> = Vec::new();
    for key in &HELD {
        for name in ["DEPLOY_KEY", "DEPLOY_KEYS"] {
            held.push((vec![(name, key.armored())], Vec::new()));
            held.push((vec![(name, several(key))], Vec::new()));
        }
    }
    for piece in marker_pieces() {
        held.push((vec![("X_TOKEN", piece.clone())], Vec::new()));
        held.push((vec![("DEPLOY_KEYS", piece.clone())], Vec::new()));
        held.push((
            vec![("DEPLOY_KEYS", format!("{piece} Zq9xLm2Pw8RtYb4K"))],
            Vec::new(),
        ));
        held.push((Vec::new(), literal(&piece)));
    }
    for (vars, models) in &held {
        let vars: Vec<(&str, &str)> = vars.iter().map(|(n, v)| (*n, v.as_str())).collect();
        let s = setup(&vars, models);
        let what = format!("{vars:?} {models:?}");
        every_other_key_hidden(&s, &what);
        every_other_key_hidden_read_back(&s, &what);
    }
}

// A key whose own markers are not the rule's, in a secret setting.
const SSH2_BODY: [&str; 2] = [
    "Lm9TrW4qZx7KdP2vYb8NcH3sJf6GtR1aEw5UoI0pQyXzBnMlKjHgFdSaPoIuYtRe",
    "Wq2Lm9Pb7Ns2Xq5Lw9Hd3Mv6Ht2Wq8Pj4Xz1Kc9Rb5Ns3Ld7Gf3Yd8Sx1Tn6CeQ",
];

fn ssh2() -> String {
    format!(
        "---- BEGIN SSH2 ENCRYPTED PRIVATE KEY ----\nComment: \"rsa-key\"\n{}\n{}\n---- END SSH2 ENCRYPTED PRIVATE KEY ----",
        SSH2_BODY[0], SSH2_BODY[1]
    )
}

#[test]
fn a_secret_value_is_hidden_whole_on_every_path() {
    for value in ["Xq7v----Rk4NdF3Hs9", "Xk9----Rt4pLm2Qz"] {
        for s in [
            setup(&[("DB_PASSWORD", value)], &[]),
            setup(&[("X_PASSWORD", value)], &[]),
            setup(&[], &literal(value)),
        ] {
            shows_none(
                &every_path(&s, &format!("got {value} end")),
                &[value],
                value,
            );
        }
    }
    let key = ssh2();
    let s = setup(&[("SSH_PRIVATE_KEY", &key)], &[]);
    shows_none(
        &every_path(&s, &format!("cat:\n{key}\ndone")),
        &SSH2_BODY,
        "SSH_PRIVATE_KEY",
    );
}

// Two held values of different lengths in one text, the shorter standing
// first: the hide of the sums keeps every window it was given, whatever
// order the windows arrive in, overlapping ones as their union, so the
// shorter value hides too, whole and by the line.
#[test]
fn the_shorter_of_two_values_of_different_lengths_hides_where_it_stands() {
    let a = "Zq9xLm2Pw8RtYb4K";
    let b = "Kq9xWm2Pw8RtYb5LmN0pQr7s";
    let mut models = literal(a);
    models.extend(literal(b));
    let s = setup(&[], &models);
    for text in [
        format!("values: {a} {b}"),
        format!("{{\"user\": \"{a}\", \"note\": \"{b}\"}}"),
        format!("values: {a}\nmore {b}"),
    ] {
        shows_none(&sums_paths(&s, &text), &[a, b], "the shorter value first");
    }
}

// The sums paths of a text: the whole mask, the mask of its lines, and the
// writer with the sums, as an entry of the console file would be written.
fn sums_paths(s: &Setup, text: &str) -> [String; 3] {
    let lines = lines_of(text);
    [
        mask_by(&none(), Some(&s.sums), text, false),
        line_masked(&lines, &|l| mask_by(&none(), Some(&s.sums), l, true)),
        KeyState::new().mask_entry_by(&none(), Some(&s.sums), text),
    ]
}

// Two held values whose sums windows overlap in one text: the sums give
// every window they match and the hide writes their union, so on the sums
// paths no byte of either value stands.
#[test]
fn two_values_whose_sums_windows_overlap_hide_as_their_union() {
    for (a, b, tail) in [
        (
            "Zq9xLm2PAAAAKq9x",
            "Kq9xWm2Pw8RtYb5LmN0pQr7s",
            "Wm2Pw8RtYb5LmN0pQr7s",
        ),
        (
            "Zq9xLm2Pw8RtYb4K",
            "Yb4KQw7eRt5yUi3oPa1sDf6g",
            "Qw7eRt5yUi3oPa1sDf6g",
        ),
        (
            "Zq9xLm2Pw8RtYb4K",
            "Yb4KWm2Pw8RtYb5LmN0pQr7s",
            "Wm2Pw8RtYb5LmN0pQr7s",
        ),
        (
            "abcdKq9x",
            "Kq9xWm2Pw8RtYb5LmN0pQr7s",
            "Wm2Pw8RtYb5LmN0pQr7s",
        ),
    ] {
        let mut models = literal(a);
        models.extend(literal(b));
        let s = setup(&[], &models);
        shows_none(
            &sums_paths(&s, &format!("got {a}{tail} end")),
            &[a, b, tail],
            "two overlapping windows",
        );
    }
}

// A held value whose head is the tail of another held value: the two
// sums windows overlap, the hide writes their union, and on the sums
// paths no byte of either value stands.
#[test]
fn a_held_value_whose_head_another_values_tail_carries_hides_whole() {
    let word = "Kp4zXc8Vb3Nt";
    let token = "Vb3Nt6Yh1Ju5Kp2wQr8sLm7";
    let mut models = literal(word);
    models.extend(literal(token));
    let s = setup(&[], &models);
    shows_none(
        &sums_paths(&s, &format!("got {word}{}", &token[5..])),
        &[word, token, &token[5..]],
        "a value glued to a held word",
    );
}

// Windows chained by overlaps, each reaching past the one before it: the
// hide writes their union, so no window of the chain leaves a run of its
// value in the clear.
#[test]
fn windows_chained_by_overlaps_hide_as_their_union() {
    let a = "Rt5Yq7Wm2Pb3Ns";
    let b = "Pb3Ns4Xc8Vb3Nt6";
    let c = "Vb3Nt6Yh1Ju0Kp4z";
    let mut models = literal(a);
    models.extend(literal(b));
    models.extend(literal(c));
    let s = setup(&[], &models);
    shows_none(
        &sums_paths(&s, &format!("got {a}4Xc8Vb3Nt6Yh1Ju0Kp4z end")),
        &[a, b, c, "4Xc8"],
        "windows chained by overlaps",
    );
}

// A window standing wholly inside another hides with it: the union is the
// wider window, and nothing of the narrower value prints either.
#[test]
fn a_window_nested_wholly_in_another_hides_with_it() {
    let a = "Wm8Tq2Yk5Rn7Xe3Jv6";
    let b = "Yk5Rn7Xe3J";
    let c = "Hb4Lp9Km2Tq6Xc";
    let mut models = literal(a);
    models.extend(literal(b));
    models.extend(literal(c));
    let s = setup(&[], &models);
    shows_none(
        &sums_paths(&s, &format!("log {a} mid {c} end")),
        &[a, b, c],
        "a window nested in another",
    );
}

// Two windows standing wholly inside a third, as one text prints three
// held values at once: the union is the wider window and all three hide.
#[test]
fn two_windows_nested_in_a_third_hide_with_it() {
    let a = "Dq5Wm8Tq2Yk5Rn7Xe3Jv6Hc";
    let b = "Dq5Wm8Tq2";
    let c = "Yk5Rn7Xe3Jv6";
    let mut models = literal(a);
    models.extend(literal(b));
    models.extend(literal(c));
    let s = setup(&[], &models);
    shows_none(
        &sums_paths(&s, &format!("log {a} end")),
        &[a, b, c],
        "two windows in a third",
    );
}

// Windows that start as one: the longer covers the shorter and a third
// reaching past both, so the union is one run and nothing prints.
#[test]
fn windows_with_equal_starts_hide_as_their_union() {
    let a = "Ka9Qw2Xe7Tz";
    let b = "Ka9Qw2Xe7TzRt5Y";
    let c = "TzRt5YUi3oPm";
    let mut models = literal(a);
    models.extend(literal(b));
    models.extend(literal(c));
    let s = setup(&[], &models);
    shows_none(
        &sums_paths(&s, &format!("say {b}Ui3oPm ok")),
        &[a, b, c, "Ui3oPm"],
        "windows with equal starts",
    );
}

// Windows that touch, each ending where the next begins: the union is one
// run over all of them and no piece of any value prints.
#[test]
fn windows_that_touch_hide_as_their_union() {
    let a = "Jm6Qz3Xw9Kp2";
    let b = "Rb5Nc8Td4Vg7Y";
    let c = "Hn2Fk8Ws5Lq3";
    let mut models = literal(a);
    models.extend(literal(b));
    models.extend(literal(c));
    let s = setup(&[], &models);
    shows_none(
        &sums_paths(&s, &format!("log {a}{b}{c} end")),
        &[a, b, c],
        "windows that touch",
    );
}

// A value printed twice and a third reaching past the second copy: every
// window of the repeated value hides, and so does the reaching one.
#[test]
fn a_repeated_window_hides_its_value_wherever_it_stands() {
    let v = "Dq8Zt2Hm5Rc7Yk";
    let w = "Rc7YkPb3Ns4Xc8Vb";
    let mut models = literal(v);
    models.extend(literal(w));
    let s = setup(&[], &models);
    shows_none(
        &sums_paths(&s, &format!("log {v} and {v}Pb3Ns4Xc8Vb end")),
        &[v, w, "Pb3Ns4Xc8Vb", "Hm5Rc7Yk"],
        "a window repeated",
    );
}

// Two held values of one length whose windows overlap: every window the
// sums match is given to the hide, of every length, so the union covers
// the later value too and no byte of it stands on a sums path.
#[test]
fn two_held_values_of_one_length_whose_windows_overlap_hide_as_their_union() {
    for (a, shared, rest) in [
        ("Zq9xLm2PAAAAKq9x", 4usize, "Wm2Pw8RtYb5L"),
        ("Zq9xLm2PAAAAKq9xYb4K", 4, "Wm2Pw8RtYb5LmN0p"),
        (
            "Qw7eRt5yUi3oPa1sDf6gHj8kLz2xCv4bNm9Kp7Vz",
            6,
            "Rk4Wq8Yt2Zx6Vn0Bm3Lc7Hs1Td5Gj9Fb2X",
        ),
    ] {
        assert_eq!(shared + rest.len(), a.len());
        let b = format!("{}{}", &a[a.len() - shared..], rest);
        assert_eq!(b.len(), a.len());
        let mut models = literal(a);
        models.extend(literal(&b));
        let s = setup(&[], &models);
        shows_none(
            &sums_paths(&s, &format!("got {a}{rest} end")),
            &[a, &b, rest],
            "two values of one length",
        );
    }
}

// An equal length chain of three values, each head the tail of the value
// before it: every window of the chain is given, the union covers the
// chain, and no byte of the middle value stands on a sums path.
#[test]
fn a_chain_of_three_values_of_one_length_hides_as_its_union() {
    let a = "Hq3Tn7Wm2Pb5Ks8d";
    let b = "Ks8dRt4Xc6Vb9Nf2";
    let c = "9Nf2Lk5Jm8Qz1Wq6";
    assert_eq!([a.len(), b.len(), c.len()], [16usize, 16, 16]);
    let mut models = literal(a);
    models.extend(literal(b));
    models.extend(literal(c));
    let s = setup(&[], &models);
    shows_none(
        &sums_paths(&s, &format!("got {a}{}{} end", &b[4..], &c[4..])),
        &[a, b, c, &b[4..12], &c[4..]],
        "a chain of three of one length",
    );
}

#[test]
fn a_key_block_is_found_before_any_other_shape() {
    let bare = setup(&[], &[]);
    for lead in [
        "sk-AAAAAAAAAAAAAAAAAAAAAAAA",
        "xoxb-1234567890",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0",
    ] {
        for other in &OTHER {
            for text in other.shown() {
                let text = text.replacen("log: ", &format!("log: {lead}"), 1);
                shows_none(&every_path(&bare, &text), &other.body, lead);
            }
            // Written entry by entry and read back from any line.
            let entries = lines_of(&format!("log: {lead}{}\nafter", other.armored()));
            let written: Vec<String> = entries
                .iter()
                .map(|e| mask_by(&none(), None, e, false))
                .collect();
            for from in 0..written.len() {
                let out = line_masked(&written[from..], &|l| mask_by(&none(), None, l, true));
                shows_none(&[out], &other.body, &format!("{lead}, from {from}"));
            }
        }
    }
}

#[test]
fn a_key_read_back_in_any_window_prints_no_body_line() {
    let s = setup(
        &[(
            "DEPLOY_KEYS",
            "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC Zq9xLm2Pw8RtYb4K",
        )],
        &[],
    );
    let bare = none();
    for other in &OTHER {
        let entries = lines_of(&format!("log: {}\nafter", other.armored()));
        for (values, sums) in [(&s.masks.whole, None), (&bare, Some(&s.sums))] {
            let written: Vec<String> = entries
                .iter()
                .map(|e| mask_by(values, sums, e, false))
                .collect();
            for from in 0..written.len() {
                for to in from + 1..=written.len() {
                    let out = line_masked(&written[from..to], &|l| {
                        mask_by(&s.masks.lines, None, l, true)
                    });
                    let own = [&other.body[0][32..], other.body[1], other.body[2]];
                    shows_none(&[out], &own, &format!("{from}..{to}"));
                }
            }
        }
    }
}

/// A key with the length of a start of one of its body lines.
struct SharedStart {
    words: &'static str,
    body: &'static [&'static str],
    line: usize,
    start: usize,
}

const SHARED_STARTS: [SharedStart; 7] = [
    SharedStart {
        words: "EC PRIVATE KEY",
        body: &[
            "MHcCAQEEIBq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4UoaoAoGCCqGSM49",
            "AwEHoUQDQgAEk7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1B",
            "Wn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw==",
        ],
        line: 0,
        start: 9,
    },
    SharedStart {
        words: "EC PRIVATE KEY",
        body: &[
            "MHcCAQEEIBq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4UoaoAoGCCqGSM49",
            "AwEHoUQDQgAEk7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1B",
            "Wn3Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw==",
        ],
        line: 1,
        start: 12,
    },
    SharedStart {
        words: "PRIVATE KEY",
        body: &[
            "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgEq7Zt5Qp8Wm2Lx7R",
            "k4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1Bn4Mq8We3RtYbWn3",
            "d7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2J",
        ],
        line: 0,
        start: 48,
    },
    SharedStart {
        words: "PRIVATE KEY",
        body: &["MC4CAQAwBQYDK2VwBCIEIE9q7Zt5Qp8Wm2Lx7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo"],
        line: 0,
        start: 21,
    },
    SharedStart {
        words: OTHER[1].words,
        body: &OTHER[1].body,
        line: 0,
        start: 50,
    },
    SharedStart {
        words: OTHER[3].words,
        body: &OTHER[3].body,
        line: 0,
        start: 16,
    },
    SharedStart {
        words: OTHER[0].words,
        body: &OTHER[0].body,
        line: 1,
        start: 12,
    },
];

// An entry's text as the console's file holds it: the time and the speaker
// on its first line, its further lines indented under the text.
fn console_lines(text: &str) -> Vec<String> {
    let columns = crate::secret::ENTRY_PREFIX_COLUMNS;
    text.split('\n')
        .enumerate()
        .map(|(i, line)| match i {
            0 => format!("{:w$} {line}", "12:00:00 log", w = columns - 1),
            _ => format!("{:columns$}{line}", ""),
        })
        .collect()
}

// The console's file of these entries, read back in every window by the line
// mask, a reader at its cap muting from the tail: no piece of a body line
// prints.
fn every_window_hidden(s: &Setup, entries: &[String], body: &[&str], what: &str) {
    let bare = none();
    for (values, sums) in [(&s.masks.whole, None), (&bare, Some(&s.sums))] {
        let written: Vec<String> = entries
            .iter()
            .flat_map(|e| console_lines(&mask_by(values, sums, e, false)))
            .collect();
        for from in 0..written.len() {
            for to in from + 1..=written.len() {
                let (out, tail) = mask_lines_by(&written[from..to], &|l| {
                    mask_by(&s.masks.lines, None, l, true)
                });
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
}

// Settings and a literal holding `v`.
fn holding(v: &str) -> Vec<Setup> {
    vec![
        setup(&[("X_TOKEN", v)], &[]),
        setup(&[("DEPLOY_KEYS", &format!("{v} Zq9xLm2Pw8RtYb4K"))], &[]),
        setup(&[], &literal(v)),
    ]
}

#[test]
fn every_window_of_a_key_read_back_stays_hidden_whatever_value_is_held() {
    for key in &SHARED_STARTS {
        let line = key.body[key.line];
        let w = key.words;
        for v in [&line[..key.start], &line[..key.start + 1]] {
            for s in holding(v) {
                for footer in [true, false] {
                    let mut entries = vec![format!("log: -----BEGIN {w}-----")];
                    entries.extend(key.body.iter().map(|l| l.to_string()));
                    if footer {
                        entries.push(format!("-----END {w}-----"));
                    }
                    entries.push("done".to_string());
                    every_window_hidden(&s, &entries, key.body, &format!("{w} {v}"));
                }
            }
        }
    }
}

#[test]
fn every_window_of_a_key_written_in_entries_stays_hidden_whatever_is_held() {
    for other in &OTHER {
        let w = other.words;
        let [b0, b1, b2] = other.body;
        let entries = [
            format!("log: -----BEGIN {w}-----"),
            format!("{b0}\n{b1}"),
            format!("{b2}\n-----END {w}-----\nafter"),
            "done".to_string(),
        ];
        for k in 1..=2 {
            let v = format!("{}\n-----END {w}-----", &b2[b2.len() - k..]);
            for s in holding(&v) {
                every_window_hidden(&s, &entries, &other.body, &format!("{w} {v:?}"));
            }
        }
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// A key's body made fresh for a law: `lines` lines of `width` characters
/// drawn from `seed`, the first lines opening as `starts` gives, the last
/// one half as long and padded.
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
            let last = i + 1 == lines;
            let len = if last { width / 2 } else { width };
            let mut line = starts.get(i).copied().unwrap_or("").to_string();
            while line.len() < len - usize::from(last) {
                line.push(next());
            }
            if last {
                line.push('=');
            }
            line
        })
        .collect()
}

/// A key printed in pieces: its header alone, `per` body lines an entry,
/// its footer or not, then a plain line.
fn key_entries(words: &str, body: &[String], per: usize, footer: bool) -> Vec<String> {
    let mut entries = vec![format!("log: -----BEGIN {words}-----")];
    entries.extend(body.chunks(per).map(|c| c.join("\n")));
    if footer {
        entries.push(format!("-----END {words}-----"));
    }
    entries.push("done".to_string());
    entries
}

fn strs(lines: &[String]) -> Vec<&str> {
    lines.iter().map(String::as_str).collect()
}

mod clip;
mod footer;
mod markers;
mod marks;
mod names;
mod read_back;
mod writer;
