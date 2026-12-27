//! The console's writer holds one key state for its file, decided on each
//! entry's raw text before any mask: the file holds no line of the body of
//! a key printed over entries, and every window of it read back prints
//! none. A raw log read from its start prints none either.

use super::*;
use crate::mask::KeyState;

/// A key made for the laws: its type words, the lines after its header
/// that hold no secret, and its body.
struct Made {
    words: &'static str,
    own: Vec<String>,
    body: Vec<String>,
}

/// How a key's last body line ends.
#[derive(Clone, Copy, Debug)]
enum Last {
    One,
    Two,
    Bare,
}

const LASTS: [Last; 3] = [Last::One, Last::Two, Last::Bare];

/// What a key is made from: its type words, the openings of its first
/// body lines, its lines and their width, the seed of the rest, its own
/// lines, and a last line of its armor's own.
struct Spec {
    words: &'static str,
    starts: &'static [&'static str],
    lines: usize,
    width: usize,
    seed: u64,
    own: &'static [&'static str],
    check: Option<&'static str>,
}

fn made(spec: &Spec, last: Last) -> Made {
    let mut body = made_body(spec.starts, spec.lines, spec.width, spec.seed);
    let stem = body
        .pop()
        .expect("a body")
        .trim_end_matches('=')
        .to_string();
    body.push(match last {
        Last::One => format!("{stem}="),
        Last::Two => format!("{}==", &stem[..stem.len() - 1]),
        Last::Bare => stem[..12].to_string(),
    });
    body.extend(spec.check.map(str::to_string));
    Made {
        words: spec.words,
        own: spec.own.iter().map(|l| l.to_string()).collect(),
        body,
    }
}

const PLAIN: Spec = Spec {
    words: "",
    starts: &[],
    lines: 0,
    width: 64,
    seed: 0,
    own: &[],
    check: None,
};

const SPECS: [Spec; 10] = [
    Spec {
        words: "OPENSSH PRIVATE KEY",
        starts: &[
            "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAlwAAAAdzc2gtcn",
            "NhAAAAAwEAAQAAAIEA",
        ],
        lines: 15,
        width: 70,
        seed: 101,
        ..PLAIN
    },
    Spec {
        words: "OPENSSH PRIVATE KEY",
        starts: &[
            "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAABFwAAAAdzc2gtcn",
            "NhAAAAAwEAAQAAAQEA",
        ],
        lines: 27,
        width: 70,
        seed: 103,
        ..PLAIN
    },
    Spec {
        words: "OPENSSH PRIVATE KEY",
        starts: &[
            "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAEFwAAAAdzc2gtcn",
            "NhAAAAAwEAAQAABAEA",
        ],
        lines: 94,
        width: 70,
        seed: 107,
        ..PLAIN
    },
    Spec {
        words: "OPENSSH PRIVATE KEY",
        starts: &[
            "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW",
            "QyNTUxOQAAAC",
        ],
        lines: 5,
        width: 70,
        seed: 109,
        ..PLAIN
    },
    Spec {
        words: "PRIVATE KEY",
        starts: &["MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQ"],
        lines: 26,
        seed: 113,
        ..PLAIN
    },
    Spec {
        words: "ENCRYPTED PRIVATE KEY",
        starts: &["MIIFHDBOBgkqhkiG9w0BBQ0wQTApBgkqhkiG9w0BBQwwHAQI"],
        lines: 29,
        seed: 127,
        ..PLAIN
    },
    Spec {
        words: "RSA PRIVATE KEY",
        starts: &["MIIEpAIBAAKCAQEA"],
        lines: 25,
        seed: 131,
        ..PLAIN
    },
    Spec {
        words: "RSA PRIVATE KEY",
        lines: 25,
        seed: 137,
        own: &[
            "Proc-Type: 4,ENCRYPTED",
            "DEK-Info: AES-128-CBC,0F0D94D3BB09B33DF453045B9ECC3441",
            "",
        ],
        ..PLAIN
    },
    Spec {
        words: "EC PRIVATE KEY",
        starts: &["MHcCAQEEI"],
        lines: 3,
        seed: 139,
        ..PLAIN
    },
    Spec {
        words: "PGP PRIVATE KEY BLOCK",
        starts: &["lQOYBF"],
        lines: 30,
        seed: 149,
        own: &["Comment: made for the law", ""],
        check: Some("=Tq7x"),
        ..PLAIN
    },
];

/// The keys of the laws, each made fresh with its last line ending so.
fn keys(last: Last) -> Vec<Made> {
    SPECS.iter().map(|spec| made(spec, last)).collect()
}

/// The forms a tool numbers a printed line in.
const NUMBERED: usize = 6;

fn numbered(form: usize, n: usize, line: &str) -> String {
    match form {
        1 => format!("{n:6}\t{line}"),
        2 => format!("{n}:{line}"),
        3 => format!("{n}-{line}"),
        4 => format!("{n:4} │ {line}"),
        5 => format!("{n:7} {line}"),
        _ => line.to_string(),
    }
}

/// Where a key's footer is printed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Footer {
    InLast,
    Own,
    Absent,
}

const FOOTERS: [Footer; 3] = [Footer::InLast, Footer::Own, Footer::Absent];

/// The key as a tool prints it: header, its own lines, body and footer.
fn printout(m: &Made, form: usize, footer: Footer) -> Vec<String> {
    let mut lines = vec![format!("-----BEGIN {}-----", m.words)];
    lines.extend(m.own.iter().cloned());
    lines.extend(m.body.iter().cloned());
    if footer != Footer::Absent {
        lines.push(format!("-----END {}-----", m.words));
    }
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| numbered(form, i + 1, l))
        .collect()
}

/// The kinds of text an entry holds a piece of the printout in.
const KINDS: usize = 3;

fn kind(k: usize, chunk: &str) -> String {
    match k {
        1 => format!("```\n{chunk}\n```"),
        2 => format!("I will look at the key file.\n{chunk}"),
        _ => chunk.to_string(),
    }
}

/// The printout cut into entries at `cuts`, each of kind `k`, another
/// speaker's line between them or not, then plain lines.
fn entries(
    lines: &[String],
    footer: Footer,
    cuts: &[usize],
    k: usize,
    between: bool,
) -> Vec<String> {
    let (lines, own) = match footer {
        Footer::Own => (&lines[..lines.len() - 1], lines.last()),
        _ => (lines, None),
    };
    let mut bounds = vec![0];
    bounds.extend(cuts.iter().copied().filter(|c| *c > 0 && *c < lines.len()));
    bounds.push(lines.len());
    let mut chunks: Vec<String> = bounds
        .windows(2)
        .map(|w| lines[w[0]..w[1]].join("\n"))
        .collect();
    chunks.extend(own.cloned());
    let mut out = Vec::new();
    for (i, chunk) in chunks.iter().enumerate() {
        if i > 0 && between {
            out.push("agent b: build ok".to_string());
        }
        out.push(kind(k, chunk));
    }
    out.push("the cycle is running".to_string());
    out.push("done".to_string());
    out
}

/// A console file written entry by entry: the writer's key state masks
/// each entry's raw text, and the entry is masked once more as it is
/// formatted. `restart` starts a new writer before every entry, seeded
/// from the file as it stands.
fn written(s: &Setup, sums: bool, entries: &[String], restart: bool) -> Vec<String> {
    let bare = none();
    let (values, sums) = if sums {
        (&bare, Some(&s.sums))
    } else {
        (&s.masks.whole, None)
    };
    let mask = |t: &str| mask_by(values, sums, t, false);
    let mut state = KeyState::new();
    let mut file: Vec<String> = Vec::new();
    for raw in entries {
        if restart {
            let mut text = file.join("\n");
            text.push('\n');
            state = KeyState::seeded(&text);
        }
        let text = state.mask_entry_by(values, sums, raw);
        file.extend(console_lines(&mask(&text)));
    }
    file
}

/// The first line of `out` that holds a piece of a body line, the whole of
/// a short one, as a body line is checked.
fn shown_body<'a>(out: &'a [String], body: &[String]) -> Option<&'a String> {
    out.iter().find(|o| {
        body.iter().any(|line| {
            if line.len() < 16 {
                o.contains(line.as_str())
            } else {
                line.as_bytes()
                    .windows(16)
                    .any(|p| o.contains(std::str::from_utf8(p).expect("base64 is text")))
            }
        })
    })
}

/// A source of numbers for the samples of the laws: the same each run.
struct Draw(u64);

impl Draw {
    fn new(seed: u64) -> Self {
        Draw(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// The cuts of a printout of `n` lines into one to four entries: every cut
/// into one and two, and `sampled` drawn cuts into three and into four.
fn cuts(n: usize, draw: &mut Draw, sampled: usize) -> Vec<Vec<usize>> {
    let mut all = vec![Vec::new()];
    all.extend((1..n).map(|c| vec![c]));
    for k in [2, 3] {
        for _ in 0..sampled {
            let mut c: Vec<usize> = (0..k).map(|_| 1 + draw.below(n - 1)).collect();
            c.sort_unstable();
            c.dedup();
            all.push(c);
        }
    }
    all
}

/// One printout of a key: the form its lines are numbered in, where its
/// footer is, the cuts into entries and their kind, another speaker's line
/// between them, and a writer started again before each.
#[derive(Debug)]
struct Case {
    form: usize,
    footer: Footer,
    cut: Vec<usize>,
    kind: usize,
    between: bool,
    restart: bool,
}

impl Case {
    fn entries(&self, m: &Made) -> Vec<String> {
        let lines = printout(m, self.form, self.footer);
        entries(&lines, self.footer, &self.cut, self.kind, self.between)
    }

    /// What the written file shows of the key's body, if anything.
    fn leak(&self, s: &Setup, sums: bool, m: &Made) -> Option<String> {
        let file = written(s, sums, &self.entries(m), self.restart);
        shown_body(&file, &m.body).map(|l| format!("{l:?} in {file:?}"))
    }

    /// A case drawn for a key of `n` printed lines.
    fn drawn(draw: &mut Draw, n: usize, restart: bool) -> Case {
        let mut cut: Vec<usize> = (0..draw.below(4)).map(|_| 1 + draw.below(n - 1)).collect();
        cut.sort_unstable();
        Case {
            form: draw.below(NUMBERED),
            footer: FOOTERS[draw.below(3)],
            cut,
            kind: draw.below(KINDS),
            between: draw.below(2) == 1,
            restart,
        }
    }
}

#[test]
fn a_key_written_over_entries_leaves_no_body_line_in_the_file() {
    let bare = setup(&[], &[]);
    let mut draw = Draw::new(7);
    for last in LASTS {
        for m in keys(last) {
            let n = printout(&m, 0, Footer::InLast).len();
            for cut in cuts(n, &mut draw, 4) {
                for form in 0..NUMBERED {
                    for footer in FOOTERS {
                        let case = Case {
                            form,
                            footer,
                            cut: cut.clone(),
                            kind: draw.below(KINDS),
                            between: draw.below(2) == 1,
                            restart: draw.below(2) == 1,
                        };
                        let found = case.leak(&bare, false, &m);
                        assert!(
                            found.is_none(),
                            "{} {last:?} {case:?}: {}",
                            m.words,
                            found.unwrap_or_default()
                        );
                    }
                }
            }
        }
    }
}

/// The values held in the laws: every value, word and literal of the
/// earlier laws, and the starts of the keys' own lines.
fn held_values() -> Vec<String> {
    let mut values = marker_pieces();
    values.extend(
        [
            "AAoIBAQC AAoIBAQD",
            "gEAAoIBAQD QyNTUxOQAAAC",
            "QyNTUxOQAAAC",
            "=\n-----E",
            "=\n-----END RSA PRIVATE KEY----",
            "KEY-----\naf",
            "-----\nafter",
            "```\n-----BEGIN",
            "1\t-----BEGIN",
            "<==\n-----BEGIN",
            "BAAAAlwAAAAd",
            "BAAAEFwAAAAd",
            "dzc2gtcn\nNhAAAAAwEAAQAA",
        ]
        .map(String::from),
    );
    for m in keys(Last::One) {
        let footer = format!("-----END {}-----", m.words);
        let last = m.body.last().expect("a body");
        let end = &last[last.len() - 1..];
        values.push(format!("{end}\n{footer}"));
        values.push(format!("{end}\n{footer}\naf"));
        values.push(m.body[0][..16].to_string());
        values.push(m.body[0].clone());
    }
    values
}

#[test]
fn a_key_written_over_entries_leaves_no_body_line_in_the_file_whatever_is_held() {
    let mut draw = Draw::new(11);
    for v in &held_values() {
        for s in holding(v) {
            for sums in [false, true] {
                for restart in [false, true] {
                    for _ in 0..8 {
                        let last = LASTS[draw.below(3)];
                        let all = keys(last);
                        let m = &all[draw.below(all.len())];
                        let n = printout(m, 0, Footer::InLast).len();
                        let case = Case::drawn(&mut draw, n, restart);
                        let found = case.leak(&s, sums, m);
                        assert!(
                            found.is_none(),
                            "{v:?} {sums} {} {last:?} {case:?}: {}",
                            m.words,
                            found.unwrap_or_default()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn every_window_of_a_written_console_prints_no_body_line() {
    let mut draw = Draw::new(13);
    let mut settings = vec![setup(&[], &[])];
    for v in [
        "=\n-----E",
        "KEY-----\naf",
        "```\n-----BEGIN",
        "BAAAAlwAAAAd",
    ] {
        settings.extend(holding(v));
    }
    for s in &settings {
        for last in LASTS {
            for m in keys(last).iter().filter(|m| m.body.len() <= 30) {
                for restart in [false, true] {
                    let n = printout(m, 0, Footer::InLast).len();
                    let case = Case::drawn(&mut draw, n, restart);
                    let file = written(s, false, &case.entries(m), restart);
                    for from in 0..file.len() {
                        for to in from + 1..=file.len() {
                            let out = mask_lines_by(&file[from..to], &|l| {
                                mask_by(&s.masks.lines, None, l, true)
                            })
                            .0;
                            let found = shown_body(&out, &m.body);
                            assert!(
                                found.is_none(),
                                "{} {last:?} {case:?}, {from}..{to}: {found:?}",
                                m.words
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_raw_log_read_from_its_start_prints_no_body_line() {
    let bare = setup(&[], &[]);
    for last in LASTS {
        for m in keys(last) {
            let forms = if m.body.len() > 30 { 2 } else { NUMBERED };
            for form in 0..forms {
                for footer in [Footer::InLast, Footer::Absent] {
                    for between in [false, true] {
                        let mut log = vec!["the cycle is running".to_string()];
                        for (i, line) in printout(&m, form, footer).into_iter().enumerate() {
                            if between && i % 4 == 2 {
                                log.push("agent b: build ok".to_string());
                            }
                            log.push(line);
                        }
                        log.push("done".to_string());
                        for j in 1..=log.len() {
                            let out = mask_lines_by(&log[..j], &|l| {
                                mask_by(&bare.masks.lines, None, l, true)
                            })
                            .0;
                            let found = shown_body(&out, &m.body);
                            assert!(
                                found.is_none(),
                                "{} {last:?} {form} {footer:?} {between} 0..{j}: {found:?}",
                                m.words
                            );
                        }
                    }
                }
            }
        }
    }
}

// The bytes of two sums windows that overlap in an entry are one run of
// stars: the writer hides the union of the sums spans it is given, so on
// an entry written from sums no byte of any value stands in the file.
#[test]
fn two_overlapping_sums_windows_write_one_run_of_stars() {
    let a = "Zq9xLm2PAAAAKq9x";
    let b = "Kq9xWm2Pw8RtYb5LmN0pQr7s";
    let mut models = literal(a);
    models.extend(literal(b));
    let s = setup(&[], &models);
    let mut state = KeyState::new();
    let file = state.mask_entry_by(
        &none(),
        Some(&s.sums),
        &format!("got {a}Wm2Pw8RtYb5LmN0pQr7s end"),
    );
    shows_none(
        &[file],
        &[a, b, "Wm2Pw8RtYb5LmN0pQr7s"],
        "the writer with sums",
    );
}

// Chains of two to four held values drawn from one fixed seed, printed in
// one text so their windows overlap, nest and touch, at mixed and equal
// lengths: on every sums path no byte of any value stands. The values are
// capitals and digits and the text beside them is lower case, so any
// capital or digit in what a sums path writes is a byte of a value.
#[test]
fn no_byte_of_an_overlapping_chain_of_held_values_prints_on_a_sums_path() {
    fn rungs(alphabet: &[char], draw: &mut Draw, n: usize) -> String {
        (0..n)
            .map(|_| alphabet[draw.below(alphabet.len())])
            .collect()
    }
    let alphabet: Vec<char> = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".chars().collect();
    let mut draw = Draw::new(0x2026_1211);
    for case in 0..300 {
        let count = 2 + draw.below(3);
        let mut values: Vec<String> = Vec::new();
        let mut chain = String::new();
        for k in 0..count {
            let (value, over) = match draw.below(4) {
                0 if k > 0 => {
                    // A piece cut from the value before, printed again in
                    // full: its window stands where it is printed and
                    // wholly inside the window of that value too.
                    let last = values.last().expect("a value before this one");
                    let room = last.len().saturating_sub(12).max(1);
                    let from = draw.below(room);
                    let len = 8 + draw.below(room + 5);
                    (last[from..from + len.min(last.len() - from)].to_string(), 0)
                }
                _ => {
                    // A value printed glued to the text: its head is the
                    // tail of the text so far, so its window opens inside
                    // the window before it by up to five bytes, and at
                    // equal lengths of the neighbours the later window
                    // starts inside the earlier one.
                    let over = if chain.is_empty() {
                        0
                    } else {
                        draw.below(6).min(chain.len())
                    };
                    let head = chain[chain.len() - over..].to_string();
                    let n = 12 + draw.below(9);
                    (format!("{head}{}", rungs(&alphabet, &mut draw, n)), over)
                }
            };
            chain.push_str(&value[over..]);
            values.push(value);
        }
        let mut models = Vec::new();
        for v in &values {
            models.extend(literal(v));
        }
        assert_eq!(models.len(), values.len(), "case {case}: a value lost");
        let s = setup(&[], &models);
        let text = format!("got {chain} end");
        assert!(
            !s.sums.spans(&text, false).is_empty(),
            "case {case}: the sums matched no window"
        );
        for (path, out) in sums_paths(&s, &text).into_iter().enumerate() {
            assert!(
                out.contains("***"),
                "case {case}, path {path}, nothing hidden: {out}"
            );
            assert!(
                !out.chars()
                    .any(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
                "case {case}, path {path}: {out}"
            );
        }
    }
}

/// The processor time this thread has used so far. A thread that waits for a
/// processor uses none, so a busy machine adds nothing to what a law reads.
fn processor_time() -> std::time::Duration {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").expect("the thread's time");
    let nanos = stat.split(' ').next().and_then(|n| n.parse().ok());
    std::time::Duration::from_nanos(nanos.expect("a count of nanoseconds"))
}

/// Holds a write to its length: `entry(n)` writes an entry of `n` lines, and
/// one of `4 * n` must take under five times as long, `n` doubling from
/// 10000 until the short write takes 30 ms or `n` reaches 1280000. The least
/// of some writes of each is taken, in turn, and a round over the bound is
/// measured again: work beside the law can slow a round, a walk that grows
/// with the square is over in every one. The long entry's text is returned.
fn grows_at_its_length<W: Fn() -> String>(what: &str, entry: impl Fn(usize) -> W) -> String {
    const ROUNDS: usize = 3;
    const TIMES: usize = 3;
    let timed = |write: &W| {
        let start = processor_time();
        let text = write();
        (text, processor_time() - start)
    };
    let mut n = 10_000;
    let mut short = entry(n);
    while timed(&short).1.as_millis() < 30 && n < 1_280_000 {
        n *= 2;
        short = entry(n);
    }
    let long = entry(4 * n);
    for round in 1..=ROUNDS {
        let mut text = String::new();
        let [mut quarter, mut whole] = [std::time::Duration::MAX; 2];
        for _ in 0..TIMES {
            quarter = quarter.min(timed(&short).1);
            let (written, took) = timed(&long);
            whole = whole.min(took);
            text = written;
        }
        eprintln!(
            "round {round}: {} lines {what} took {whole:?}, the {n}-line entry {quarter:?}, {:.2} times",
            4 * n,
            whole.as_secs_f64() / quarter.as_secs_f64()
        );
        if whole < quarter * 5 {
            return text;
        }
    }
    panic!("an entry {what} took five times its quarter or more in each of {ROUNDS} rounds");
}

// One held value covering a whole entry, with a second value on each
// line: the cursor walk drops a span once it has ended, so the long span
// costs one visit per line it covers and the entry is written in its
// length, not in the square of it. The law times an entry against one of
// its quarter length, the sizes growing until the short run is long enough
// to time: a walk of the live spans costs about four times for four times
// the lines, and a walk that revisits every span on every line was measured
// at about fourteen, which misses the bound with room.
#[test]
fn a_held_value_over_a_whole_entry_is_written_at_its_length() {
    let short = "Qz9plainValue4242";
    let text = grows_at_its_length("under one long held value", |n| {
        let body = (0..n)
            .map(|i| format!("Zt7Vm4Qp9Xe{i:05}Kq2W pull {short} ok"))
            .collect::<Vec<String>>()
            .join("\n");
        let values = secret_values(
            [
                ("OTHER_SECRET".to_string(), short.to_string()),
                ("LONG_SECRET".to_string(), body.clone()),
            ]
            .into_iter(),
            &[],
        );
        move || KeyState::new().mask_entry_by(&values, None, &body)
    });
    assert!(!text.contains(short), "a held value printed");
    assert!(
        !text.contains("Zt7Vm4Qp9Xe00000Kq2W"),
        "the long value printed"
    );
}

// The held spans of an entry are sorted once and the walk carries a cursor
// as the lines advance: an entry four times as long costs about four times
// as much, the sizes growing until the short run is long enough to time.
// A walk that revisits every span on every line was measured at about nine
// times as much, and misses the bound with room.
#[test]
fn a_long_entry_of_held_values_is_written_at_its_length() {
    let value = "Qz9plainValue4242";
    let s = setup(&[("OTHER_SECRET", value)], &[]);
    let values = &s.masks.whole;
    let text = grows_at_its_length("each holding a value", |n| {
        let entry = (0..n)
            .map(|i| format!("pull {i}% Qz9plainValue4242 ok"))
            .collect::<Vec<String>>()
            .join("\n");
        move || KeyState::new().mask_entry_by(values, None, &entry)
    });
    assert!(!text.contains("Qz9plainValue4242"), "a held value printed");
}

// The seed's private copy of the console prefix rule must cut where the
// reader's rule cuts: both read the same file lines, and a drift would hand
// one of them a different text to judge.
#[test]
fn the_seeds_prefix_copy_cuts_where_the_readers_rule_cuts() {
    let speakers = [
        "log",
        "coder",
        "  result",
        "  ! error",
        "agent with a name reaching past the column",
        "agent with a name reaching just to it",
        "agent-with-no-space-reaching-past-it",
        "[private name]",
    ];
    let texts = [
        "a plain line stands",
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAlwAAAAdzc2gtcn",
        "-----BEGIN RSA PRIVATE KEY-----",
        "-----END RSA PRIVATE KEY-----",
    ];
    for who in speakers {
        for text in texts {
            let field = format!("12:00:00 {who}");
            let head = format!(
                "{:w$} {text}",
                field,
                w = crate::secret::ENTRY_PREFIX_COLUMNS - 1
            );
            if field.len() < crate::secret::ENTRY_PREFIX_COLUMNS {
                // A field the formatter pads stands its text at the columns,
                // and both copies cut at them.
                assert_eq!(
                    crate::mask::entry_text(&head),
                    text,
                    "the copy cut elsewhere: {head:?}"
                );
            }
            // Whatever the cut, the two copies make the same cut, so the
            // seed and the readers judge the same text.
            for after in [false, true] {
                assert_eq!(
                    crate::secret::key_body_line(&head, after),
                    crate::secret::key_body_line(crate::mask::entry_text(&head), after),
                    "the copies read different bodies: {head:?}"
                );
            }
        }
    }
}

mod group;
mod inputs;
mod interleavings;
mod nested;
mod seams;
mod shown;
