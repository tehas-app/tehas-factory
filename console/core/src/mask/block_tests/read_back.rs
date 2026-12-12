//! A key read back from the console's file stays hidden in every window
//! whatever is held, and the read back keeps the plain lines beside it.

use super::*;

// Every layout of a key: one or two body lines an entry, with its footer or
// without.
fn every_layout_hidden(s: &Setup, words: &str, body: &[String], what: &str) {
    for per in [1, 2] {
        for footer in [true, false] {
            let entries = key_entries(words, body, per, footer);
            every_window_hidden(s, &entries, &strs(body), &format!("{what} {per} {footer}"));
        }
    }
}

fn words_held(list: &str) -> Setup {
    setup(&[("DEPLOY_KEYS", list)], &[])
}

#[test]
fn a_key_stays_hidden_in_every_window_whatever_words_are_held() {
    let filler = "Zq9xLm2Pw8RtYb4K";
    let next = "ABCDEFGHIJKLMNOP";
    for (words, start, len) in [
        ("EC PRIVATE KEY", "MHcCAQEEIB", 9),
        ("PRIVATE KEY", "MC4CAQAwBQYDK2VwBCIEIE", 21),
    ] {
        let list: Vec<String> = next
            .chars()
            .map(|c| format!("{}{c}", &start[..len]))
            .collect();
        let s = words_held(&format!("{} {filler}", list.join(" ")));
        every_layout_hidden(&s, words, &made_body(&[start], 4, 64, 51), start);
    }
    let rsa = "MIIEvwIBADANBgkqhkiG9w0BAQEFAASCBKkwggSlAgEAAoIBAQ";
    let lists = [
        "AAoIBAQC AAoIBAQD Zq9xLm2Pw8RtYb4K",
        "gEAAoIBAQD QyNTUxOQAAAC Zq9xLm2Pw8RtYb4K",
    ];
    for (seed, next) in ["C", "D"].iter().enumerate() {
        let body = made_body(&[&format!("{rsa}{next}")], 8, 64, seed as u64 + 53);
        for list in lists {
            every_layout_hidden(&words_held(list), "PRIVATE KEY", &body, list);
        }
        for s in holding(&body[0][..51]) {
            every_layout_hidden(&s, "PRIVATE KEY", &body, rsa);
        }
    }
    let ecp8 = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg";
    let body = made_body(&[ecp8], 4, 64, 55);
    for s in holding(&body[0][..49]) {
        every_layout_hidden(&s, "PRIVATE KEY", &body, ecp8);
    }
    let ed = made_body(&[OPENSSH_FIRST, "QyNTUxOQAAACD"], 6, 70, 57);
    for s in [
        words_held("gEAAoIBAQD QyNTUxOQAAAC Zq9xLm2Pw8RtYb4K"),
        words_held("QyNTUxOQAAACD Zq9xLm2Pw8RtYb4K"),
        setup(&[("X_TOKEN", "QyNTUxOQAAAC")], &[]),
    ] {
        every_layout_hidden(&s, "OPENSSH PRIVATE KEY", &ed, "QyNTUxOQAAAC");
    }
    for (words, start) in [
        (
            "PRIVATE KEY",
            "MIISQgIBADANBgkqhkiG9w0BAQEFAASCEiwwghIoAgEAAoIEAQ",
        ),
        (
            "ENCRYPTED PRIVATE KEY",
            "MIIJtTBfBgkqhkiG9w0BBQ0wUjAxBgkqhkiG9w0BBQwwJAQQ",
        ),
        (
            "ENCRYPTED PRIVATE KEY",
            "MIH0MF8GCSqGSIb3DQEFDTBSMDEGCSqGSIb3DQEFDDAkBBC",
        ),
        ("PRIVATE KEY", "MIICXAIBADCCAjUGByqGSM44BAEwggIoAoIBAQ"),
        ("PRIVATE KEY", "MEcCAQAwBQYDK2VxBDsEO"),
    ] {
        let s = words_held(&format!("{start} {filler}"));
        every_layout_hidden(&s, words, &made_body(&[start], 6, 64, 59), start);
    }
}

#[test]
fn a_key_in_entries_stays_hidden_in_every_window_whatever_value_is_held() {
    for other in &OTHER {
        let w = other.words;
        let [b0, b1, b2] = other.body;
        let entries = [
            format!("log: -----BEGIN {w}-----"),
            format!("{b0}\n{b1}"),
            format!("{b2}\n-----END {w}-----\nafter"),
            "done".to_string(),
        ];
        let footer = format!("-----END {w}-----");
        let end = &b2[b2.len() - 1..];
        let mut values = vec!["=\n-----E".to_string(), format!("{end}\n{footer}\naf")];
        values.extend((1..=footer.len()).map(|k| format!("{end}\n{}", &footer[..k])));
        for v in values {
            for s in holding(&v) {
                every_window_hidden(&s, &entries, &other.body, &format!("{w} {v:?}"));
            }
        }
    }
}

#[test]
fn a_key_printed_with_lines_of_its_own_or_numbered_stays_hidden_in_every_window() {
    let bare = setup(&[], &[]);
    for other in &OTHER {
        let w = other.words;
        let [b0, b1, b2] = other.body;
        for lead in [
            format!("lines 2-3:\n{b0}\n{b1}"),
            format!("     2\t{b0}\n     3\t{b1}"),
            format!("2: {b0}\n3: {b1}"),
            format!("2:{b0}\n3:{b1}"),
        ] {
            let entries = [
                format!("log: -----BEGIN {w}-----"),
                lead,
                format!("{b2}\n-----END {w}-----"),
                "done".to_string(),
            ];
            every_window_hidden(&bare, &entries, &other.body, w);
        }
    }
    let body = made_body(&["MIIEpAIBAAKCAQEA"], 6, 64, 61);
    let mut window: Vec<String> = [
        "Proc-Type: 4,ENCRYPTED",
        "DEK-Info: AES-128-CBC,3F2A9C0D5E8B7A6F1E2D3C4B5A697887",
        "",
    ]
    .iter()
    .map(|l| l.to_string())
    .collect();
    window.extend(body.iter().cloned());
    window.push("done".to_string());
    for from in 0..window.len() {
        let (out, tail) = mask_lines_by(&window[from..], &|l| mask_by(&none(), None, l, true));
        let shown = &out[..tail.unwrap_or(out.len())];
        shows_none(&[shown.join("\n")], &strs(&body), &format!("from {from}"));
    }
    let short = lines_of(
        "Zq9xLm2Pw8RtYb4KWn3Hd7Fs1Gc5Jv8T\nT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df\nYd8Sx1Tn6Ce=\ndone",
    );
    let (out, tail) = mask_lines_by(&short, &|l| mask_by(&none(), None, l, true));
    assert_eq!((out, tail), (lines_of("***\n***\n***\ndone"), None));
}

#[test]
fn plain_lines_after_a_run_of_marked_lines_print_and_the_tail_is_closed() {
    let mask = |l: &str| mask_by(&none(), None, l, true);
    let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
    for (window, muted) in [
        ("TOKEN=***\nPASSWORD=***\nthe cycle is running\nstep two done", 2),
        (
            "12:00:00 agent      TOKEN=***\n                    PASSWORD=***\n12:00:01 agent      the cycle is running\n12:00:02 agent      step two done",
            2,
        ),
        ("Zq9xLm2Pw8RtYb4KWn3Hd7Fs\nabc***\nbuild ok\ntests ok", 2),
        ("0123456789abcdef0123456789abcdef01234567\npassword=***\nafter\nthe cycle is running", 2),
        (&format!("{body}\nx***\n-----END EC PRIVATE KEY-----\nafter the key\nthe cycle is running"), 3),
        (&format!("{body}\nAb***-\n-----END RSA PRIVATE KEY-----\nafter"), 3),
        (&format!("{body}\r\n\r\n{body}\nafter"), 3),
    ] {
        let window = lines_of(window);
        let (out, tail) = mask_lines_by(&window, &mask);
        let want: Vec<String> = (0..window.len())
            .map(|i| if i < muted { "***".to_string() } else { mask(&window[i]) })
            .collect();
        let blank = |l: &String| l.trim().is_empty();
        let same = out.iter().zip(&want).all(|(o, w)| o == w || (blank(o) && w == "***"));
        assert!(same, "{window:?}: {out:?}");
        assert_eq!(tail, None, "{window:?}");
    }
    // A key split over entries, then plain lines, its own and another's.
    let other = &OTHER[3];
    let w = other.words;
    let [b0, b1, b2] = other.body;
    for entries in [
        vec![
            format!("log: -----BEGIN {w}-----"),
            format!("{b0}\n{b1}"),
            format!("{b2}\n-----END {w}-----\nafter the key"),
            "the cycle is running".to_string(),
            "step two done".to_string(),
        ],
        vec![
            format!("log: -----BEGIN {w}-----"),
            "agent b: build ok".to_string(),
            format!("{b0}\n{b1}"),
            "agent b: tests ok".to_string(),
            format!("{b2}\n-----END {w}-----"),
            "agent a: all done".to_string(),
        ],
    ] {
        let written: Vec<String> = entries
            .iter()
            .flat_map(|e| console_lines(&mask_by(&none(), None, e, false)))
            .collect();
        let (out, tail) = mask_lines_by(&written, &mask);
        assert_eq!(tail, None);
        let last = entries.last().expect("entries");
        assert!(
            out.last().is_some_and(|l| l.ends_with(last.as_str())),
            "{out:?}"
        );
        shows_none(&[out.join("\n")], &other.body, w);
    }
}
