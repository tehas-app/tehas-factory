//! The mask held against fixed texts. What stands behind each was written down once and
//! by no mask of this commit, so a pass that takes from another what it goes by is seen
//! here. Every value is made up.

use super::{mask_by, mask_lines_by, mask_with, secret_masks};

/// Secrets that are known by the name before them or by their shape, with an `@` in them,
/// alone, behind a word and a colon, and behind an address. A `~` is taken out first: no
/// file of the repository may hold a private address whole.
const NAMED: [(&str, &str); 29] = [
    ("password=@Fg7.hunter2 end", "password=*** end"),
    ("DB_PASSWORD=pa@ss.word9 end", "DB_PASSWORD=*** end"),
    ("token: p@ss77xx, next", "token: ***, next"),
    (r#""apiKey": "k@y-made-up"}"#, r#""apiKey": "***"}"#),
    ("web:password=@Fg7.hunter2 end", "web:password=*** end"),
    ("web:DB_PASSWORD=pa@ss.word9 end", "web:DB_PASSWORD=*** end"),
    ("web:token: p@ss77xx, next", "web:token: ***, next"),
    (r#"web:"apiKey": "k@y-made-up"}"#, r#"web:"apiKey": "***"}"#),
    ("env:password=@Fg7.hunter2 end", "env:password=*** end"),
    ("env:DB_PASSWORD=pa@ss.word9 end", "env:DB_PASSWORD=*** end"),
    ("env:token: p@ss77xx, next", "env:token: ***, next"),
    (r#"env:"apiKey": "k@y-made-up"}"#, r#"env:"apiKey": "***"}"#),
    (
        "https://u:q@h.example/?password=@Fg7.hunter2 end",
        "https://u:***@h.example/?password=*** end",
    ),
    (
        "https://u:q@h.example/?DB_PASSWORD=pa@ss.word9 end",
        "https://u:***@h.example/?DB_PASSWORD=*** end",
    ),
    (
        "https://u:q@h.example/?token: p@ss77xx, next",
        "https://u:***@h.example/?token: ***, next",
    ),
    (
        r#"https://u:q@h.example/?"apiKey": "k@y-made-up"}"#,
        r#"https://u:***@h.example/?"apiKey": "***"}"#,
    ),
    (
        "mail bob@h.example: password=@Fg7.hunter2 end",
        "mail bob@h.example: password=*** end",
    ),
    (
        "mail bob@h.example: DB_PASSWORD=pa@ss.word9 end",
        "mail bob@h.example: DB_PASSWORD=*** end",
    ),
    (
        "mail bob@h.example: token: p@ss77xx, next",
        "mail bob@h.example: token: ***, next",
    ),
    (
        r#"mail bob@h.example: "apiKey": "k@y-made-up"}"#,
        r#"mail bob@h.example: "apiKey": "***"}"#,
    ),
    (
        "Authorization: Bearer madeUp0123456789value end",
        "Authorization: Bearer *** end",
    ),
    (
        "https://u:pa55word@h.example/a.git",
        "https://u:***@h.example/a.git",
    ),
    (
        "git@h.example:acme/widget.git",
        "git@h.example:acme/widget.git",
    ),
    (
        "from 10.~1.2.3 to 192.~168.4.5",
        "from [private address] to [private address]",
    ),
    ("fd12~:3456::1 up", "[private address] up"),
    ("box.made-up.ts.~net is down", "[private name] is down"),
    ("v1.10.2.3 stays", "v1.10.2.3 stays"),
    ("npm:react@18.2.0", "npm:react@18.2.0"),
    ("password: two words", "password: *** words"),
];

/// Texts with the values of [`held`] in them, character for character.
const HELD: [(&str, &str); 11] = [
    ("x plain-value-4417 y", "x *** y"),
    ("a=plain-value-4417@h.example", "a=***@h.example"),
    ("token=plain-value-4417@x end", "token=*** end"),
    ("x 4417-tail-9026 y", "x *** y"),
    (r#"x say "it" 77\x y"#, "x *** y"),
    ("x line-one-3310\nline-two-8825 y", "x *** y"),
    ("plain-value-44174417-tail-9026", "******"),
    ("plain-value-4417 4417-tail-9026", "*** ***"),
    (
        "web:password=plain-value-4417@h.example",
        "web:password=***",
    ),
    (
        "https://u:plain-value-4417@h.example/a.git",
        "https://u:***@h.example/a.git",
    ),
    (
        "k plain-value-4417\nk say \"it\" 77\\x\nk",
        "k ***\nk ***\nk",
    ),
];

/// A value with its escapes.
const ESCAPED: &str = r#"x say \"it\" 77\\x y"#;

fn held() -> Vec<(String, String)> {
    let values = [
        "plain-value-4417",
        "4417-tail-9026",
        r#"say "it" 77\x"#,
        "line-one-3310\nline-two-8825",
    ];
    let named = |(n, value): (usize, &&str)| (format!("MADEUP_{n}_SECRET"), value.to_string());
    values.iter().enumerate().map(named).collect()
}

/// A text is masked as it is written down here, to the letter.
#[test]
fn each_fixed_text_is_masked_as_it_stands_here() {
    for (vars, texts) in [(Vec::new(), &NAMED[..]), (held(), &HELD[..])] {
        let masks = secret_masks(vars.into_iter(), &[]);
        for (text, fixed) in texts {
            let text = &text.replace('~', "");
            assert_eq!(mask_with(&masks.whole, text), *fixed, "{text}");
            if text.contains('\n') || fixed == text {
                continue;
            }
            let by = |line: &str| mask_by(&masks.lines, None, line, true);
            let lines = mask_lines_by(std::slice::from_ref(text), &by).0;
            assert_eq!(lines, [*fixed], "{text}");
        }
    }
}

#[test]
fn a_value_with_escapes_is_hidden() {
    let masks = secret_masks(held().into_iter(), &[]);
    assert_eq!(mask_with(&masks.whole, ESCAPED), "***");
}
