//! What a held value can do to the key state, and what it cannot: markers
//! inside a held span are hidden with it and count for nothing, and a span
//! that only meets a marker in part stands aside from it. A line is read to
//! its last marker: a marker that does not count is skipped, never a stop,
//! and a header standing after it on the same line still opens its key.

use super::*;

// The RSA key of the laws, made fresh.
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

// The ways a text can hold a value: an assignment, a settings line, a JSON
// member, an export, and the value between its own words. The models hold
// only what has no white space, so the models go with the forms that have
// none; the environment goes with all of them.
fn forms(v: &str) -> Vec<(String, bool)> {
    vec![
        (format!("X_TOKEN={v}"), true),
        (format!("name:{v}"), true),
        (format!("{{\"key\":\"{v}\"}}"), true),
        (format!("export X_TOKEN={v}"), false),
        (format!("{v}tail9"), true),
    ]
}

// The entry layout of the held-value laws: the open key split over three
// entries, the held text in the middle one.
fn amid(open: &Made, said: &str) -> Vec<String> {
    let mid = open.body.len() / 2;
    vec![
        format!(
            "log: -----BEGIN {}-----\n{}",
            open.words,
            open.body[..mid].join("\n")
        ),
        said.to_string(),
        format!(
            "{}\n-----END {}-----",
            open.body[mid..].join("\n"),
            open.words
        ),
        "done".to_string(),
    ]
}

// The file's last line printed under no key: a plain line says where the
// open keys ended.
fn plain_prints(file: &[String], plain: &str) -> bool {
    file.iter().any(|l| l.contains(plain))
}

#[test]
fn a_held_value_holding_a_footer_or_a_header_moves_no_key() {
    let all = keys(Last::One);
    let ec = &all[8];
    let marks = [
        format!("-----END {}-----", "RSA PRIVATE KEY"),
        format!("-----END {}-----", ec.words),
        format!("-----END {}-----\nlog said\nlast9", "RSA PRIVATE KEY"),
        format!("x-----END {}-----y", "RSA PRIVATE KEY"),
    ];
    for mark in &marks {
        for (form, models) in forms(mark) {
            for sums in [false, true] {
                let open = rsa(401);
                let body: Vec<String> = open.body.clone();
                let _ = models;
                // A text that holds a marker is held by the environment:
                // what the models hold has no white space in it by the
                // literal rule, and every marker's words have some.
                let s = setup(&[("X_TOKEN", form.as_str())], &[]);
                {
                    let file = written(&s, sums, &amid(&open, &form), false);
                    assert!(
                        shown_body(&file, &body).is_none(),
                        "{mark:?} {form:?} {sums}: {file:?}"
                    );
                    assert!(
                        !file.iter().any(|l| l.contains("tail9")
                            || l.contains(&format!("-----BEGIN {}", ec.words))
                            || l.contains(&format!("-----END {}", ec.words))),
                        "the held text prints: {mark:?} {form:?} {sums}: {file:?}"
                    );
                    // The key closed with its own footer: the file's plain
                    // line prints, and the seed agrees with the writer.
                    assert!(
                        plain_prints(&file, "done"),
                        "{mark:?} {form:?} {sums}: {file:?}"
                    );
                    let mut text = file.join("\n");
                    text.push('\n');
                    let mut seed = KeyState::seeded(&text);
                    assert!(
                        !seed.step("a plain line after the key"),
                        "the seed holds a key open that the writer closed: {mark:?} {form:?} {sums}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_held_value_with_its_own_footer_at_a_line_start_closes_nothing() {
    let open = rsa(403);
    let body = open.body.clone();
    // The footer stands alone on its line inside the value: the whole value
    // is one span, and a marker wholly inside one span counts for nothing.
    let form = format!("X_TOKEN=-----END {}-----\nsecond9", "RSA PRIVATE KEY");
    for sums in [false, true] {
        let s = setup(&[("X_TOKEN", form.as_str())], &[]);
        let file = written(&s, sums, &amid(&open, &form), false);
        assert!(
            shown_body(&file, &body).is_none(),
            "{form:?} {sums}: {file:?}"
        );
        // A footer of the entry after the value closes the key: the
        // value's own footer must not have closed it, or the lines of
        // the last entry would print.
        assert!(plain_prints(&file, "done"), "{form:?} {sums}: {file:?}");
    }
}

#[test]
fn a_held_value_cut_out_of_a_body_line_stars_the_whole_line() {
    let all = keys(Last::One);
    let ssh = &all[0];
    let body = ssh.body.clone();
    // The cut holds the middle of a body line, leaving fifteen bytes at
    // each end: no run of them reaches the length of a body run, and the
    // state reads the raw line, so the whole line is written as stars.
    let value = body[1][15..body[1].len() - 15].to_string();
    let front = body[1][..15].to_string();
    let back = body[1][body[1].len() - 15..].to_string();
    let header = format!("log: -----BEGIN {}-----", ssh.words);
    let entries = vec![
        format!("{header}\n{}", body[0]),
        format!("{}\n{}", body[1], body[2]),
        format!("{}\n-----END {}-----", body[3], ssh.words),
    ];
    for sums in [false, true] {
        for s in holding(&value) {
            let file = written(&s, sums, &entries, false);
            assert!(
                shown_body(&file, &body).is_none(),
                "{value:?} {sums}: {file:?}"
            );
            assert!(
                !file.iter().any(|l| l.contains(&front) || l.contains(&back)),
                "a piece of the cut line printed: {value:?} {sums}: {file:?}"
            );
        }
    }
}

// A value of several lines held with plain breaks, printed with the breaks
// of a Windows file: the carriage-return free form of a value is held
// beside its own, so its lines stand as one span and the footer of the
// open key inside the value counts for nothing.
#[test]
fn a_value_held_without_carriage_returns_hides_whole_when_printed_with_them() {
    let open = rsa(423);
    let body = open.body.clone();
    let value = "Qz9firstLine77\n-----END RSA PRIVATE KEY-----\nsecondLine99x";
    let said = format!("env dump:\r\n{}\r\ndone", value.replace('\n', "\r\n"));
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
        said,
        format!("{}\n-----END RSA PRIVATE KEY-----", body[1..].join("\n")),
        "done".to_string(),
    ];
    let s = setup(&[("X_TOKEN", value)], &[]);
    for restart in [false, true] {
        let file = written(&s, false, &entries, restart);
        assert!(
            shown_body(&file, &body).is_none(),
            "{value:?} {restart}: {file:?}"
        );
        assert!(
            !file
                .iter()
                .any(|l| l.contains("Qz9firstLine77") || l.contains("secondLine99x")),
            "the held value printed: {value:?} {restart}: {file:?}"
        );
    }
}

#[test]
fn a_value_ending_in_dashes_glued_to_a_header_leaves_the_header_count() {
    let open = rsa(407);
    // The value's last dashes stand where its header's first ones begin:
    // the span is cut back to the marker, the marker counts and is written,
    // and the rest of the span stars.
    let value = "S3cretValue12-----".to_string();
    let raw = format!("{value}BEGIN RSA PRIVATE KEY-----");
    for sums in [false, true] {
        for s in holding(&value) {
            let mut state = KeyState::new();
            let text = state.mask_entry_by(&s.masks.whole, None, &raw);
            assert!(
                text.contains("-----BEGIN RSA PRIVATE KEY-----***"),
                "{value:?} {sums}: {text:?}"
            );
            assert!(
                !text.contains("S3cretValue12"),
                "{value:?} {sums}: {text:?}"
            );
            assert!(
                state.step(&open.body[1]),
                "the glued header opened nothing: {value:?} {sums}"
            );
        }
    }
}

#[test]
fn a_value_wholly_covering_a_footer_hides_it_and_closes_nothing() {
    let open = rsa(409);
    let body = open.body.clone();
    // The footer stands inside the value, and the value ends in dashes: the
    // whole marker is inside one span, hidden with it and counted for
    // nothing.
    let value = format!("S3cretValue12-----END {}-----", "RSA PRIVATE KEY");
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
        format!("said: {value}"),
        format!("{}\n-----END RSA PRIVATE KEY-----", body[1..].join("\n")),
        "done".to_string(),
    ];
    for sums in [false, true] {
        let s = setup(&[("X_TOKEN", value.as_str())], &[]);
        let file = written(&s, sums, &entries, false);
        assert!(
            shown_body(&file, &body).is_none(),
            "{value:?} {sums}: {file:?}"
        );
        assert!(
            !file.iter().any(|l| l.contains("S3cretValue12")),
            "the held value prints: {value:?} {sums}: {file:?}"
        );
        assert!(plain_prints(&file, "done"), "{value:?} {sums}: {file:?}");
    }
}

#[test]
fn a_value_holding_a_whole_header_opens_nothing() {
    let all = keys(Last::One);
    let ec = &all[8];
    // Words in lower case are no marker's words: the value is held whole,
    // stands hidden, and its shaped header opens nothing.
    let value = format!(
        "note{{-----begin {}-----}}note",
        ec.words.to_ascii_lowercase()
    );
    let entries = vec![format!("said: {value}"), "done".to_string()];
    for sums in [false, true] {
        let s = setup(&[("X_TOKEN", value.as_str())], &[]);
        {
            let file = written(&s, sums, &entries, false);
            assert!(
                !file
                    .iter()
                    .any(|l| l.contains(&format!("-----BEGIN {}", ec.words))),
                "the held header printed: {value:?} {sums}: {file:?}"
            );
            let mut text = file.join("\n");
            text.push('\n');
            let mut seed = KeyState::seeded(&text);
            assert!(
                !seed.step("a plain line"),
                "the held header opened a key in the seed: {value:?} {sums}"
            );
        }
    }
}

#[test]
fn a_footer_of_another_speaker_behind_a_prefix_closes_nothing() {
    let open = rsa(411);
    let body = open.body.clone();
    // A grep, an rg or a source quote puts a path before the footer: it is
    // no footer at its line's start, closes nothing, and stars with the
    // rest of its line while a key stands open.
    let said = "key.pem:-----END RSA PRIVATE KEY-----".to_string();
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
        said.clone(),
        body[1].to_string(),
        format!("{}\n-----END RSA PRIVATE KEY-----", body[2..].join("\n")),
        "done".to_string(),
    ];
    for sums in [false, true] {
        let bare = setup(&[], &[]);
        let file = written(&bare, sums, &entries, false);
        assert!(
            shown_body(&file, &body).is_none(),
            "{said:?} {sums}: {file:?}"
        );
        assert!(
            !file.iter().any(|l| l.contains("key.pem")),
            "the grep-hit footer printed: {said:?} {sums}: {file:?}"
        );
        assert!(plain_prints(&file, "done"), "{said:?} {sums}: {file:?}");
    }
}

#[test]
fn a_footer_at_its_line_start_from_a_key_file_closes_the_key() {
    let open = rsa(413);
    let body = open.body.clone();
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
        "-----END RSA PRIVATE KEY-----".to_string(),
        "done".to_string(),
    ];
    for sums in [false, true] {
        let bare = setup(&[], &[]);
        let file = written(&bare, sums, &entries, false);
        assert!(shown_body(&file, &body).is_none(), "{sums}: {file:?}");
        assert!(plain_prints(&file, "done"), "{sums}: {file:?}");
    }
}

#[test]
fn a_key_on_one_line_with_escaped_breaks_keeps_its_key_open() {
    let body = keys(Last::One)[0].body.clone();
    // A PEM printed into JSON, env or YAML keeps its breaks as text: the
    // header stands mid-line and counts, the footer does not stand at a
    // line start and closes nothing, and what follows is muted.
    let one = format!(
        "{{\"text\": \"-----BEGIN OPENSSH PRIVATE KEY-----\\n{}\\n-----END OPENSSH PRIVATE KEY-----\"}}",
        body.join("\\n")
    );
    let entries = vec![one, body[1].clone(), "done".to_string()];
    for sums in [false, true] {
        let bare = setup(&[], &[]);
        let file = written(&bare, sums, &entries, false);
        assert!(shown_body(&file, &body).is_none(), "{sums}: {file:?}");
    }
}

#[test]
fn a_carriage_return_inside_a_footer_does_not_blind_the_state() {
    let all = keys(Last::One);
    let ec = &all[8];
    let body = ec.body.clone();
    // The carriage returns of a file read on Windows can fall inside a
    // marker: read without them, the footer still closes its key.
    let broken = "-----END EC PRIVA\rTE KEY-----".to_string();
    let entries = vec![
        format!("log: -----BEGIN {}-----\n{}", ec.words, body[0]),
        broken.clone(),
        "done".to_string(),
    ];
    for sums in [false, true] {
        let bare = setup(&[], &[]);
        let file = written(&bare, sums, &entries, false);
        assert!(
            shown_body(&file, &body).is_none(),
            "{broken:?} {sums}: {file:?}"
        );
        assert!(plain_prints(&file, "done"), "{broken:?} {sums}: {file:?}");
    }
}

#[test]
fn the_shared_dashes_of_a_footer_and_a_header_are_both_read() {
    // Five dashes stand at the end of the footer and the start of the
    // header: a reader that takes one marker per line misses the second.
    let junction = "-----END RSA PRIVATE KEY-----BEGIN EC PRIVATE KEY-----".to_string();
    let mut state = KeyState::new();
    assert!(
        !state.step("log: -----BEGIN RSA PRIVATE KEY-----"),
        "the answer before a key opened"
    );
    assert!(state.step(&junction), "the junction left no key open");
    let ec_body = keys(Last::One)[8].body[1].clone();
    assert!(state.step(&ec_body), "the junction's header opened no key");
    assert!(
        !state.step("-----END EC PRIVATE KEY-----"),
        "the EC footer found no open key"
    );
    assert!(
        !state.step("a plain line"),
        "a key stayed open past its footer"
    );
    for sums in [false, true] {
        let bare = setup(&[], &[]);
        let file = written(
            &bare,
            sums,
            &[
                "log: -----BEGIN RSA PRIVATE KEY-----".to_string(),
                junction.clone(),
                "0123456789abcdef".to_string(),
            ],
            false,
        );
        assert!(
            file.last().is_some_and(|l| l.ends_with("***")),
            "the junction let a plain line print: {sums}: {file:?}"
        );
    }
}

#[test]
fn a_footer_met_in_part_by_a_span_stands_behind_the_span() {
    let open = rsa(417);
    let body = open.body.clone();
    // The value's last bytes reach into the footer that follows: the span
    // ends where the marker begins and the footer, no longer standing at
    // its line's start of its own, closes nothing while a key is open.
    let value = "reaches-----END RSA PR".to_string();
    let raw = format!("said {value}IVATE KEY-----");
    for sums in [false, true] {
        for s in holding(value.as_str()) {
            let (values, sums_of) = if sums {
                (&none(), Some(&s.sums))
            } else {
                (&s.masks.whole, None)
            };
            let mut state = KeyState::new();
            state.step("log: -----BEGIN RSA PRIVATE KEY-----");
            state.mask_entry_by(values, sums_of, &raw);
            assert!(
                state.step(&body[0]),
                "the met-in-part footer closed the open key: {value:?}, sums {sums}"
            );
        }
    }
}

// A footer behind a path on its line counts for nothing: a header that
// follows it on the same line still opens its key, and the writer, the seed
// started again from the file and the step all hold the key, so no body
// line of it prints.
#[test]
fn a_header_after_a_footer_behind_a_prefix_opens_its_key() {
    let ec = &keys(Last::One)[8];
    let body = ec.body.clone();
    let junction = "a.pem:-----END RSA PRIVATE KEY----------BEGIN EC PRIVATE KEY-----";
    let entries = vec![
        junction.to_string(),
        body[..2].join("\n"),
        format!("{}\n-----END EC PRIVATE KEY-----", body[2..].join("\n")),
        "done".to_string(),
    ];
    let bare = setup(&[], &[]);
    for restart in [false, true] {
        let file = written(&bare, false, &entries, restart);
        assert!(shown_body(&file, &body).is_none(), "{restart}: {file:?}");
    }
    let file = written(&bare, false, &entries, false);
    let mut text = file[..1].join("\n");
    text.push('\n');
    let mut seed = KeyState::seeded(&text);
    assert!(
        seed.step(&body[0]),
        "the seed lost a header behind the prefixed footer: {file:?}"
    );
    let mut state = KeyState::new();
    assert!(!state.step(junction), "the junction line answered open");
    assert!(
        state.step(&body[0]),
        "a header behind the prefixed footer opened no key"
    );
}

// The same with the footer set in words instead of a path: the line holds
// two markers, the first of them counted for nothing, and the second opens
// its key all the same.
#[test]
fn a_header_after_a_footer_written_in_words_opens_its_key() {
    let ec = &keys(Last::One)[8];
    let body = ec.body.clone();
    let line = "note: -----END RSA PRIVATE KEY----- then -----BEGIN EC PRIVATE KEY-----";
    let entries = vec![
        line.to_string(),
        body[..2].join("\n"),
        format!("{}\n-----END EC PRIVATE KEY-----", body[2..].join("\n")),
        "done".to_string(),
    ];
    let bare = setup(&[], &[]);
    for restart in [false, true] {
        let file = written(&bare, false, &entries, restart);
        assert!(shown_body(&file, &body).is_none(), "{restart}: {file:?}");
    }
    let mut state = KeyState::new();
    assert!(!state.step(line), "the line answered open before it");
    assert!(
        state.step(&body[0]),
        "a header after the footer in words opened no key"
    );
}

// Two keys crossed over the entries, one line of a third speaker holding a
// footer of nothing and the second key's header: no body line of
// either stands in the file, and the seed started again holds what the
// writer holds.
#[test]
fn a_header_after_a_stray_footer_between_crossed_keys_hides_their_bodies() {
    let a = rsa(421);
    let ec = &keys(Last::One)[8];
    let entries = vec![
        format!("agent a: -----BEGIN RSA PRIVATE KEY-----\n{}", a.body[0]),
        "agent b: x -----END EC PRIVATE KEY----- -----BEGIN EC PRIVATE KEY-----".to_string(),
        format!(
            "{}\n{}\n-----END RSA PRIVATE KEY-----",
            a.body[1], a.body[2]
        ),
        "agent c: build ok".to_string(),
        ec.body.join("\n"),
        "-----END EC PRIVATE KEY-----".to_string(),
        "done".to_string(),
    ];
    let bare = setup(&[], &[]);
    for restart in [false, true] {
        let file = written(&bare, false, &entries, restart);
        assert!(
            shown_body(&file, &a.body)
                .or_else(|| shown_body(&file, &ec.body))
                .is_none(),
            "{restart}: {file:?}"
        );
    }
}

// The footer stands inside a held value and a header follows the value on
// its line: the hidden marker is skipped, that header opens its key, the
// value stays hidden, and the body of the key prints nowhere, with the
// values as sums the same as whole.
#[test]
fn a_header_after_a_footer_held_in_a_value_opens_its_key() {
    let ec = &keys(Last::One)[8];
    let body = ec.body.clone();
    let value = "Xy7q-----END RSA PRIVATE KEY-----Qz9secretword";
    let entries = vec![
        format!("X_TOKEN={value} key: -----BEGIN EC PRIVATE KEY-----"),
        body[..2].join("\n"),
        format!("{}\n-----END EC PRIVATE KEY-----", body[2..].join("\n")),
        "done".to_string(),
    ];
    let s = setup(&[("X_TOKEN", value)], &[]);
    for sums in [false, true] {
        for restart in [false, true] {
            let file = written(&s, sums, &entries, restart);
            assert!(
                shown_body(&file, &body).is_none(),
                "{sums} {restart}: {file:?}"
            );
            assert!(
                !file.iter().any(|l| l.contains("Qz9secretword")),
                "the held value printed: {sums} {restart}: {file:?}"
            );
        }
    }
}

#[test]
fn unbuilt_values_write_the_entry_as_unbuilt_with_its_key_open() {
    let open = rsa(419);
    let mut state = KeyState::new();
    let raw = format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", open.body[0]);
    let text = state.mask_entry_by(&Values::Unbuilt, None, &raw);
    assert!(text.contains("***"), "{text:?}");
    assert!(
        !text.contains(&open.body[0][..24]),
        "the unbuilt entry printed body: {text:?}"
    );
    assert!(
        state.step(&open.body[1]),
        "the unbuilt entry left no key open"
    );
}
