//! A key written among other speakers' lines prints no body line from the
//! file or from any window of it read back, whatever is held, and plain
//! lines beside a key print.

use super::*;

// The file written of `entries`, by one writer and by writers started again
// before each entry, holds no piece of `body`, and no window of it read
// back prints one.
fn written_and_read_back_hidden(s: &Setup, entries: &[String], body: &[String], what: &str) {
    for sums in [false, true] {
        for restart in [false, true] {
            let file = written(s, sums, entries, restart);
            let found = shown_body(&file, body);
            assert!(found.is_none(), "{what} {sums} {restart}: {file:?}");
            for from in 0..file.len() {
                for to in from + 1..=file.len() {
                    let out =
                        mask_lines_by(&file[from..to], &|l| mask_by(&s.masks.lines, None, l, true))
                            .0;
                    let found = shown_body(&out, body);
                    assert!(
                        found.is_none(),
                        "{what} {sums} {restart}, {from}..{to}: {out:?}"
                    );
                }
            }
        }
    }
}

fn rsa_body(last: &str, seed: u64) -> Vec<String> {
    let mut body = made_body(&["MIIEpAIBAAKCAQEA"], 10, 64, seed);
    body.pop();
    body.push(last.to_string());
    body
}

#[test]
fn a_key_written_among_other_speakers_prints_no_body_line_in_any_window() {
    let w = "RSA PRIVATE KEY";
    let header = format!("log: -----BEGIN {w}-----");
    let footer = format!("-----END {w}-----");
    let body = rsa_body("Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQ==", 211);
    let short = rsa_body("m3g3ng2jT8dO", 223);
    let b = |body: &[String], r: std::ops::Range<usize>| body[r].join("\n");
    let mut layouts: Vec<(Vec<String>, &[String])> = vec![
        (
            vec![
                header.clone(),
                "agent b: build ok".into(),
                b(&body, 0..9),
                format!("{}\n{footer}\nafter the key", body[9]),
                "done".into(),
            ],
            &body,
        ),
        (
            vec![
                header.clone(),
                "agent b: build ok".into(),
                format!("{}\n[...]", b(&body, 0..9)),
                "done".into(),
            ],
            &body,
        ),
        (
            vec![
                header.clone(),
                b(&body, 0..2),
                "agent b: build ok".into(),
                b(&body, 2..4),
                "agent b: tests ok".into(),
                format!("{}\n{footer}\nafter the key", b(&body, 4..10)),
                "done".into(),
            ],
            &body,
        ),
        (
            vec![
                header.clone(),
                "agent b: build ok".into(),
                b(&short, 0..3),
                format!("{}\n{footer}\nafter the key", b(&short, 3..10)),
                "done".into(),
            ],
            &short,
        ),
        (
            vec![
                header.clone(),
                b(&body, 0..2),
                "agent b: build ok".into(),
                b(&body, 2..5),
                "agent b: tests ok".into(),
                format!("{}\n{footer}\nafter the key", b(&body, 5..10)),
                "done".into(),
            ],
            &body,
        ),
        (
            vec![
                "I will look at the key file.".into(),
                format!("-----BEGIN {w}-----"),
                "Now the next lines.".into(),
                b(&body, 0..9),
                "That is enough of it.".into(),
            ],
            &body,
        ),
    ];
    for form in [
        |n: usize, l: &str| format!("{n}-{l}"),
        |n: usize, l: &str| format!("{n:4} │ {l}"),
        |n: usize, l: &str| format!("{n:7} {l}"),
    ] {
        let numbered: Vec<String> = body
            .iter()
            .enumerate()
            .map(|(i, l)| form(i + 2, l))
            .collect();
        layouts.push((
            vec![
                header.clone(),
                format!("{}\n{}", numbered[..5].join("\n"), form(7, "done")),
                numbered[5..].join("\n"),
                "done".into(),
            ],
            &body,
        ));
    }
    let end = |body: &[String]| {
        let last = body.last().expect("a body");
        last[last.len() - 1..].to_string()
    };
    let mut values = vec![
        String::new(),
        format!("{}\n{footer}", end(&body)),
        format!("{}\n{footer}\naf", end(&body)),
        format!("{}\n{footer}", end(&short)),
        "KEY-----\naf".into(),
        "-----\nafter".into(),
        "=\n-----END RSA PRIVATE KEY-----\naf".into(),
        "```\n-----BEGIN".into(),
        "1\t-----BEGIN".into(),
        "<==\n-----BEGIN".into(),
    ];
    values.push(body[3][20..36].to_string());
    for v in &values {
        let settings = if v.is_empty() {
            vec![setup(&[], &[])]
        } else {
            holding(v)
        };
        for s in &settings {
            for (i, (entries, body)) in layouts.iter().enumerate() {
                written_and_read_back_hidden(s, entries, body, &format!("{v:?} {i}"));
            }
        }
    }
}

#[test]
fn plain_lines_after_a_closed_key_print_and_the_tail_is_closed() {
    let bare = setup(&[], &[]);
    for m in keys(Last::One) {
        let w = m.words;
        let n = m.body.len();
        let entries = [
            format!("log: -----BEGIN {w}-----"),
            m.body[..n / 2].join("\n"),
            format!("{}\n-----END {w}-----", m.body[n / 2..].join("\n")),
            "the cycle is running".to_string(),
            "step two done".to_string(),
        ];
        for restart in [false, true] {
            let file = written(&bare, false, &entries, restart);
            let (out, tail) = mask_lines_by(&file, &|l| mask_by(&bare.masks.lines, None, l, true));
            assert_eq!(tail, None, "{w} {file:?}");
            assert!(
                out[out.len() - 2].ends_with("the cycle is running"),
                "{out:?}"
            );
            assert!(out[out.len() - 1].ends_with("step two done"), "{out:?}");
        }
    }
}

#[test]
fn another_speakers_plain_lines_inside_an_open_key_print() {
    let bare = setup(&[], &[]);
    for m in keys(Last::Two) {
        let w = m.words;
        let n = m.body.len();
        let entries = [
            format!("log: -----BEGIN {w}-----"),
            m.body[..n / 2].join("\n"),
            "agent b: build ok".to_string(),
            m.body[n / 2..].join("\n"),
            "agent b: tests ok".to_string(),
            format!("-----END {w}-----"),
        ];
        let file = written(&bare, false, &entries, false);
        for said in ["agent b: build ok", "agent b: tests ok"] {
            assert!(file.iter().any(|l| l.ends_with(said)), "{said}: {file:?}");
        }
        assert!(shown_body(&file, &m.body).is_none(), "{file:?}");
    }
}

#[test]
fn a_key_with_no_footer_stops_muting_after_its_bound() {
    let bare = setup(&[], &[]);
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let body = rsa_body("Hd7Fs1Gc5Jv8TLm2PT8rN5vM2cL9kQ==", 227);
    let steps: Vec<String> = (0..2048).map(|i| format!("step {i} ok")).collect();
    let entries = [
        "log: -----BEGIN RSA PRIVATE KEY-----".to_string(),
        body.join("\n"),
        sha.to_string(),
        steps.join("\n"),
        sha.to_string(),
    ];
    let file = written(&bare, false, &entries, false);
    let at = |text: &str| file.iter().filter(|l| l.ends_with(text)).count();
    assert_eq!(at(sha), 1, "{:?}", &file[..20]);
    assert!(
        file[file.len() - 1].ends_with(sha),
        "{:?}",
        &file[file.len() - 3..]
    );
    assert_eq!(at("step 0 ok"), 1);
}

#[test]
fn marked_lines_then_plain_lines_print_and_the_tail_is_closed() {
    let bare = setup(&[], &[]);
    let entries = [
        "TOKEN=Zq9xLm2Pw8RtYb4K".to_string(),
        "PASSWORD=Wn3Hd7Fs1Gc5Jv8T".to_string(),
        "the cycle is running".to_string(),
        "step two done".to_string(),
    ];
    for restart in [false, true] {
        let file = written(&bare, false, &entries, restart);
        assert!(file[0].ends_with("TOKEN=***"), "{file:?}");
        assert!(file[1].ends_with("PASSWORD=***"), "{file:?}");
        let (out, tail) = mask_lines_by(&file, &|l| mask_by(&bare.masks.lines, None, l, true));
        assert_eq!(tail, None);
        assert_eq!(&out[2..], &file[2..], "{out:?}");
    }
    let window = lines_of("build ok\nthe cycle is running\nuploaded ***---\nafter");
    let (out, tail) = mask_lines_by(&window, &|l| mask_by(&none(), None, l, true));
    assert_eq!(
        (out.last().map(String::as_str), tail),
        (Some("after"), None)
    );
}
