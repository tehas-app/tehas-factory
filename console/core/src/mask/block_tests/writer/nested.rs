//! The open key keeps its label: a header met while a key is open leaves
//! that key open, and a footer of another key's words closes nothing. Only
//! the open key's own footer closes it, and a key of its own words opened
//! inside it closes with its own footer.

use super::*;

// The keys of the laws, by their place in `keys`.
const PGP: usize = 9;
const EC: usize = 8;

// A key of the open label, made of its own lines.
fn rsa(seed: u64) -> Made {
    made(
        &Spec {
            words: "RSA PRIVATE KEY",
            starts: &["MIIEpAIBAAKCAQEA"],
            lines: 8,
            width: 64,
            seed,
            own: &[],
            check: None,
        },
        Last::One,
    )
}

// The key as one entry holds it whole.
fn whole(m: &Made) -> String {
    printout(m, 0, Footer::InLast).join("\n")
}

fn header(m: &Made) -> String {
    format!("log: -----BEGIN {}-----", m.words)
}

fn footer(m: &Made) -> String {
    format!("-----END {}-----", m.words)
}

// The line of no key of the layout, which the file must show after the key
// closed: printed there, it says no key stands open.
const PROBE: &str = "0123456789abcdef";

// The law of one layout: the file holds no line of any key's body, no
// window of it prints one, and the last entry, a body line of a key no
// layout holds, prints: the writer and a writer started again from the file
// it wrote are left with no key open.
fn layout(entries: &[String], all: &[&Made], expect: &[&str], what: &str, probe_shown: bool) {
    let body = all
        .iter()
        .flat_map(|m| m.body.iter().cloned())
        .collect::<Vec<_>>();
    let line = PROBE.to_string();
    let mut entries = entries.to_vec();
    entries.push(line.clone());
    let bare = setup(&[], &[]);
    for sums in [false, true] {
        for restart in [false, true] {
            let file = written(&bare, sums, &entries, restart);
            let found = shown_body(&file, &body);
            assert!(found.is_none(), "{what} {sums} {restart}: {file:?}");
            if probe_shown {
                assert!(
                    file.iter().any(|l| l.contains(&line)),
                    "{what} {sums} {restart}: the last entry is muted: {file:?}"
                );
            } else {
                assert!(
                    !file.iter().any(|l| l.contains(&line)),
                    "{what} {sums} {restart}: the last entry prints while a key is open: {file:?}"
                );
            }
            for from in 0..file.len() {
                for to in from + 1..=file.len() {
                    let out =
                        mask_lines_by(&file[from..to], &|l| mask_by(&none(), None, l, true)).0;
                    let found = shown_body(&out, &body);
                    assert!(
                        found.is_none(),
                        "{what} {sums} {restart}, {from}..{to}: {out:?}"
                    );
                }
            }
            if !restart && !expect.is_empty() {
                // A line written with a leading space stands where an entry's
                // text goes on under its own: it carries no prefix.
                let want: Vec<String> = expect
                    .iter()
                    .map(|l| match l.strip_prefix(' ') {
                        Some(l) => format!(
                            "{:columns$}{l}",
                            "",
                            columns = crate::secret::ENTRY_PREFIX_COLUMNS
                        ),
                        None => format!(
                            "{:w$} {l}",
                            "12:00:00 log",
                            w = crate::secret::ENTRY_PREFIX_COLUMNS - 1
                        ),
                    })
                    .collect();
                assert_eq!(file[..want.len()], want[..], "{what}");
            }
        }
    }
}

#[test]
fn a_key_whole_of_another_label_inside_an_open_key_keeps_the_open_key() {
    let outer = rsa(301);
    let inner = &keys(Last::One)[EC];
    let body = |a: usize, b: usize| outer.body[a..b].join("\n");
    let entries = vec![
        format!("{}\n{}", header(&outer), body(0, 2)),
        whole(inner),
        "agent b: build ok".to_string(),
        format!("{}\n{}", body(2, outer.body.len()), footer(&outer)),
        "done".to_string(),
    ];
    layout(
        &entries,
        &[&outer, inner],
        &[
            "log: -----BEGIN RSA PRIVATE KEY-----***",
            " ***",
            "-----BEGIN EC PRIVATE KEY-----***",
            " ***",
            " -----END EC PRIVATE KEY-----",
            "agent b: build ok",
            "***",
            " -----END RSA PRIVATE KEY-----",
            "done",
        ],
        "EC inside RSA",
        true,
    );
}

#[test]
fn a_key_whole_of_the_open_label_inside_an_open_key_keeps_the_open_key() {
    let outer = rsa(307);
    let inner = rsa(311);
    let body = |a: usize, b: usize| outer.body[a..b].join("\n");
    let entries = vec![
        format!("{}\n{}", header(&outer), body(0, 2)),
        whole(&inner),
        "agent b: build ok".to_string(),
        format!("{}\n{}", body(2, outer.body.len()), footer(&outer)),
        "done".to_string(),
    ];
    layout(
        &entries,
        &[&outer, &inner],
        &[
            "log: -----BEGIN RSA PRIVATE KEY-----***",
            " ***",
            "-----BEGIN RSA PRIVATE KEY-----***",
            " ***",
            " -----END RSA PRIVATE KEY-----",
            "agent b: build ok",
            "***",
            " -----END RSA PRIVATE KEY-----",
            "done",
        ],
        "RSA inside RSA",
        true,
    );
}

#[test]
fn a_key_whole_of_another_label_inside_one_entry_of_an_open_key_keeps_it() {
    let outer = rsa(313);
    let inner = &keys(Last::One)[EC];
    let body = |a: usize, b: usize| outer.body[a..b].join("\n");
    let entries = vec![
        format!("{}\n{}\n{}", header(&outer), body(0, 2), whole(inner)),
        format!("{}\n{}", body(2, outer.body.len()), footer(&outer)),
        "done".to_string(),
    ];
    layout(
        &entries,
        &[&outer, inner],
        &[
            "log: -----BEGIN RSA PRIVATE KEY-----***",
            " ***",
            " -----BEGIN EC PRIVATE KEY-----***",
            " ***",
            " -----END EC PRIVATE KEY-----",
            "***",
            " -----END RSA PRIVATE KEY-----",
            "done",
        ],
        "EC inside one entry",
        true,
    );
}

#[test]
fn a_key_whole_of_the_open_label_inside_one_entry_of_an_open_key_keeps_it() {
    let outer = rsa(317);
    let inner = rsa(331);
    let body = |a: usize, b: usize| outer.body[a..b].join("\n");
    let entries = vec![
        format!("{}\n{}\n{}", header(&outer), body(0, 2), whole(&inner)),
        format!("{}\n{}", body(2, outer.body.len()), footer(&outer)),
        "done".to_string(),
    ];
    layout(
        &entries,
        &[&outer, &inner],
        &[
            "log: -----BEGIN RSA PRIVATE KEY-----***",
            " ***",
            " -----BEGIN RSA PRIVATE KEY-----***",
            " ***",
            " -----END RSA PRIVATE KEY-----",
            "***",
            " -----END RSA PRIVATE KEY-----",
            "done",
        ],
        "RSA inside one entry",
        true,
    );
}

#[test]
fn a_key_of_a_third_label_nested_two_deep_keeps_the_outer_key() {
    let outer = rsa(337);
    let all = keys(Last::One);
    let middle = &all[PGP];
    let inner = &all[EC];
    let body = |a: usize, b: usize| outer.body[a..b].join("\n");
    let lines = printout(middle, 0, Footer::Absent);
    let at = lines.len() - middle.body.len();
    let entries = vec![
        format!("{}\n{}", header(&outer), body(0, 1)),
        lines[..at + 1].join("\n"),
        whole(inner),
        lines[at + 1..].join("\n"),
        format!("{}\n{}", body(1, outer.body.len()), footer(&outer)),
        "done".to_string(),
    ];
    layout(
        &entries,
        &[&outer, middle, inner],
        &[
            "log: -----BEGIN RSA PRIVATE KEY-----***",
            " ***",
            "-----BEGIN PGP PRIVATE KEY BLOCK-----***",
            " ***",
            " ",
            " ***",
            "-----BEGIN EC PRIVATE KEY-----***",
            " ***",
            " -----END EC PRIVATE KEY-----",
            "***",
            "***",
            " -----END RSA PRIVATE KEY-----",
            "***",
            "***",
        ],
        "EC inside PGP inside RSA",
        false,
    );
}
