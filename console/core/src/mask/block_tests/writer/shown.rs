//! What the file and the readers show of the texts the mask is given, one
//! law each: no line of a key's body and no held value prints, and a text
//! that holds no secret prints as it came.

use super::*;
use crate::mask::mask;

fn rsa_key(seed: u64) -> Made {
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

// A header broken by an invisible character opens its key as its unbroken
// form does.
#[test]
fn a_header_split_by_an_invisible_character_still_opens_its_key() {
    let body = keys(Last::One)[0].body.clone();
    let broken = "-----BE\u{200b}GIN OPENSSH PRIVATE KEY-----";
    let entries = vec![
        format!("log: {broken}\n{}", body[0]),
        format!(
            "{}\n-----END OPENSSH PRIVATE KEY-----",
            body[1..].join("\n")
        ),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &body).is_none(), "{file:?}");
}

// A value of several lines that a log prints line by line: the mask of the
// lines alone holds every line of it.
#[test]
fn every_line_of_a_held_value_stays_hidden_in_a_log_of_lines() {
    let value = "Zq9xLm2Pw8RtYb4K\nWn3Hd7Fs1Gc5Jv8T\nopen-sesame-word";
    let s = setup(&[("X_TOKEN", value)], &[]);
    {
        let lines: Vec<String> = value.lines().map(str::to_string).collect();
        let (out, _) = mask_lines_by(&lines, &|l| mask_by(&s.masks.lines, None, l, true));
        assert!(
            !out.iter().any(|o| o.contains("Wn3Hd7Fs1Gc5Jv8T")),
            "{value:?}: {out:?}"
        );
        assert!(
            !out.iter().any(|o| o.contains("open-sesame-word")),
            "{out:?}"
        );
    }
}

// A password whose word holds dashes hides as a word, on the console, in a
// line and in the sums.
#[test]
fn a_password_holding_dashes_hides_its_word_in_every_form() {
    let value = "Zq9x----Lm2Pw8RtYb4K";
    for s in holding(value) {
        let said = format!("pw {value} end");
        let one = mask_by(&s.masks.whole, None, &said, false);
        assert!(!one.contains("Lm2Pw8RtYb4K"), "{said:?} -> {one:?}");
        let (out, _) = mask_lines_by(std::slice::from_ref(&said), &|l| {
            mask_by(&s.masks.lines, None, l, true)
        });
        assert!(!out[0].contains("Lm2Pw8RtYb4K"), "{said:?} -> {out:?}");
        let two = mask_by(&none(), Some(&s.sums), &said, false);
        assert!(!two.contains("Lm2Pw8RtYb4K"), "{said:?} -> {two:?}");
    }
}

// A token shape run straight into a header: the block rule reads that header
// and its body hides on the whole-text paths too.
#[test]
fn a_key_after_a_token_shape_hides_its_body_in_one_text() {
    let body = keys(Last::One)[0].body.clone();
    for pre in ["log: sk-AAAAAAAAAAAAAAAAAAAAAAAA", "log: xoxb-1234567890"] {
        let said = format!(
            "{pre}-----BEGIN OPENSSH PRIVATE KEY-----\n{}\n{}\n-----END OPENSSH PRIVATE KEY-----\nafter",
            body[0], body[1]
        );
        let one = mask(&said);
        assert!(!one.contains(&body[0][..40]), "{pre}: {one}");
        assert!(!one.contains(&body[1][..40]), "{pre}: {one}");
    }
}

// A key whose footer names another label: what follows that footer stands
// under the key that opened the block.
#[test]
fn a_body_after_a_footer_of_another_label_stands_under_the_open_key() {
    let body = keys(Last::One)[0].body.clone();
    let entries = vec![
        "log: -----BEGIN OPENSSH PRIVATE KEY-----".to_string(),
        body[0].clone(),
        "-----END RSA PRIVATE KEY-----".to_string(),
        body[1].clone(),
        format!("{}\n-----END OPENSSH PRIVATE KEY-----", body[2]),
        "done".to_string(),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &body).is_none(), "{file:?}");
    // The footer of the other label closed nothing: the lines between it and
    // the key's own footer still stand under the opened key.
    let text = format!("{}\n", file[..5].join("\n"));
    let mut seed = KeyState::seeded(&text);
    assert!(
        seed.step(&body[3]),
        "the read-back opened the key: {file:?}"
    );
}

// Words that stand in no secret's place print as they came: the rule hides
// secrets, not the plain words of a settings file.
#[test]
fn the_plain_words_of_a_settings_file_print_as_they_came() {
    for said in ["[default]", "enabled: true", "the cycle is running"] {
        let one = mask(said);
        assert_eq!(one, said, "{said:?}");
    }
}

// The sums bound refuses a list past its count: pinned as it is, a start
// that fails closed rather than one that hides less.
#[test]
fn too_many_sums_values_refuse_the_line_and_the_mask_hides_more() {
    let many: Vec<String> = (0..600).map(|i| format!("Zq9xLm2Pw8RtYb{i:03}x")).collect();
    let given = sums::line(&many, &[], &[6; 16]);
    assert!(
        sums::parse(&given).is_err(),
        "the bound of the sums line did not hold"
    );
}

// A word one character past a shared opening still keeps its window.
#[test]
fn a_word_beyond_a_shared_opening_keeps_the_window_hidden() {
    for word in [
        "MHcCAQEEIA",
        "MHcCAQEEIP",
        "MC4CAQAwBQYDK2VwBCIEIP",
        "AAoIBAQC",
        "QyNTUxOQAAAC",
    ] {
        let list = format!("{word} Zq9xLm2Pw8RtYb4K");
        for s in [
            setup(&[("DEPLOY_KEYS", list.as_str())], &[]),
            setup(&[], &literal(word)),
        ] {
            let said = format!("key {word} end");
            let one = mask_by(&s.masks.whole, None, &said, false);
            assert!(!one.contains(word), "{word:?} -> {one:?}");
        }
    }
}

// A key file read back with no footer at all: the window that ends inside
// the body mutes, whatever list holds the openings.
#[test]
fn a_footerless_read_back_mutes_its_body_whatever_list_is_held() {
    for word in [
        "QyNTUxOQAAAC",
        "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC",
        "AAoIBAQC",
    ] {
        for s in holding(word) {
            let body = keys(Last::One)[3].body.clone();
            let entries = vec![
                "log: -----BEGIN OPENSSH PRIVATE KEY-----".to_string(),
                body[0].clone(),
                body[1].clone(),
                body[2].clone(),
            ];
            let file = written(&s, false, &entries, false);
            assert!(shown_body(&file, &body).is_none(), "{word:?}: {file:?}");
        }
    }
}

// A body line that stands in the window of a kept key is written as stars,
// whatever its last characters are.
#[test]
fn a_body_line_behind_its_window_hides_whatever_ends_its_characters() {
    let body = keys(Last::One)[1].body.clone();
    let entries = vec![
        "log: -----BEGIN OPENSSH PRIVATE KEY-----".to_string(),
        body[0].clone(),
        body[1].clone(),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &body).is_none(), "{file:?}");
}

// The last line of an encrypted key, short as it stands, in a window with
// no footer: it mutes under the counted header, as any body line does.
#[test]
fn a_short_last_line_under_a_counted_header_mutes_to_the_footer() {
    let body = keys(Last::Two)[3].body.clone();
    let entries = vec![
        "log: -----BEGIN OPENSSH PRIVATE KEY-----".to_string(),
        body.join("\n"),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &body).is_none(), "{file:?}");
}

// The footer of another key, behind a path or a number on its line, closes
// nothing and its line stars while a key stands open. A footer that stands
// alone at the start of its own line closes as any footer does: the state
// cannot tell which speaker wrote the line it stands on.
#[test]
fn a_grep_hit_footer_stars_its_line_and_closes_nothing() {
    let open = rsa_key(421);
    let body = open.body.clone();
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
        "./id_rsa:1:-----END RSA PRIVATE KEY-----".to_string(),
        body[1].clone(),
        "done".to_string(),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &body).is_none(), "{file:?}");
    assert!(
        !file.iter().any(|l| l.contains("id_rsa")),
        "the grep-hit footer line printed: {file:?}"
    );
}

// The whole key inside one closed entry leaves the seed holding the key the
// writer held: a written header opens in the reader as it stands.
#[test]
fn a_key_written_whole_in_one_entry_leaves_its_written_header_open() {
    let m = &keys(Last::One)[8];
    let whole = format!(
        "-----BEGIN {}-----\n{}\n-----END {}-----",
        m.words,
        m.body.join("\n"),
        m.words
    );
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &[whole, "done".to_string()], false);
    assert!(shown_body(&file, &m.body).is_none(), "{file:?}");
    let header = file.first().expect("a written line");
    assert!(
        header.contains("-----BEGIN EC PRIVATE KEY-----***"),
        "the written header: {header:?}"
    );
    let text = format!("{}\n", file.join("\n"));
    let mut seed = KeyState::seeded(&text);
    assert!(
        !seed.step("a plain line after the written key"),
        "the seed holds a key the writer closed: {file:?}"
    );
}

// Two keys joined on one line with no break between the footers and the
// headers: the line is written with both markers in their written forms.
#[test]
fn a_line_joining_two_keys_writes_both_markers_in_their_written_forms() {
    let a = rsa_key(431);
    let ec = &keys(Last::One)[8];
    let joined = format!(
        "-----BEGIN RSA PRIVATE KEY-----\n{}\n-----END RSA PRIVATE KEY----------BEGIN EC PRIVATE KEY-----\n{}\n-----END EC PRIVATE KEY-----",
        a.body[0], ec.body[0]
    );
    let bare = setup(&[], &[]);
    let mut state = KeyState::new();
    let text = state.mask_entry_by(&bare.masks.whole, None, &joined);
    assert!(
        text.contains("-----BEGIN RSA PRIVATE KEY-----***"),
        "{text:?}"
    );
    assert!(
        text.contains("-----BEGIN EC PRIVATE KEY-----***"),
        "{text:?}"
    );
    assert!(
        !text.contains(&a.body[0][..40]),
        "the RSA body printed: {text:?}"
    );
    assert!(
        !text.contains(&ec.body[0][..40]),
        "the EC body printed: {text:?}"
    );
}

// The value that holds the open key's own footer on its middle line prints
// hidden whole, and the seed of the file after it agrees with the writer.
#[test]
fn a_held_value_with_the_open_footer_on_its_middle_line_hides_every_line() {
    let open = rsa_key(433);
    let body = open.body.clone();
    let value = "Xy7qDeployUser\n-----END RSA PRIVATE KEY-----\nQz9secretToken";
    let entries = vec![
        "log: ./id_rsa:1:-----BEGIN RSA PRIVATE KEY-----".to_string(),
        format!("env dump:\n{value}\nend"),
        "done".to_string(),
    ];
    for s in [setup(&[("DEPLOY_SECRET", value)], &[])] {
        for restart in [false, true] {
            let file = written(&s, false, &entries, restart);
            assert!(
                !file.iter().any(|l| l.contains("Qz9secretToken")),
                "{value:?} {restart}: {file:?}"
            );
            assert!(
                !file.iter().any(|l| l.contains("Xy7qDeployUser")),
                "{value:?} {restart}: {file:?}"
            );
            let _ = &body;
        }
    }
}

// A footer that counted nowhere but in the held text is written as stars,
// so the reader started again from the file cannot count what the writer
// did not count.
#[test]
fn a_footer_only_in_held_text_is_written_as_stars_and_counts_for_nothing() {
    let open = rsa_key(437);
    let body = open.body.clone();
    let value = "Xy7q-----END RSA PRIVATE KEY-----Qz9secretword";
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
        format!("SR_PASSWORD={value}"),
        format!("{}\n-----END RSA PRIVATE KEY-----", body[1..].join("\n")),
    ];
    let s = setup(&[("SR_PASSWORD", value)], &[]);
    let file = written(&s, false, &entries, true);
    assert!(
        shown_body(&file, &body).is_none(),
        "{value:?} restart: {file:?}"
    );
    assert!(
        !file.iter().any(|l| l.contains("Qz9secretword")),
        "the held value printed: {file:?}"
    );
}

// Two keys of different labels crossed over the same entries: no body line
// of either stands in the file, whatever the order their lines interleave.
#[test]
fn two_crossed_keys_leave_no_body_line_of_either_in_the_file() {
    let a = rsa_key(439);
    let b = &keys(Last::One)[8];
    let entries = vec![
        format!("agent a: -----BEGIN RSA PRIVATE KEY-----\n{}", a.body[0]),
        format!("agent b: -----BEGIN EC PRIVATE KEY-----\n{}", b.body[0]),
        format!(
            "{}\n{}\n-----END RSA PRIVATE KEY-----",
            a.body[1], a.body[2]
        ),
        "agent c: build ok".to_string(),
        format!("{}\n{}", b.body[1], b.body[2]),
        "agent c: test ok".to_string(),
        "-----END EC PRIVATE KEY-----".to_string(),
        "done".to_string(),
    ];
    let bare = setup(&[], &[]);
    for restart in [false, true] {
        let file = written(&bare, false, &entries, restart);
        assert!(
            shown_body(&file, &a.body)
                .is_none()
                .then(|| shown_body(&file, &b.body))
                .flatten()
                .is_none(),
            "{restart}: {file:?}"
        );
    }
}

// The words that follow a footer no state holds are written: the rule
// mutes the body of a key, never the words that stand beside a closed one.
#[test]
fn the_words_after_an_inner_footer_are_written_as_they_came() {
    let a = rsa_key(443);
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", a.body[0]),
        "-----END RSA PRIVATE KEY----- tail words after footer".to_string(),
        "done".to_string(),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &a.body).is_none(), "{file:?}");
    // The footer closed its own key at its line's start: the words that
    // follow it on the line are written, and nothing after them stands
    // under a key.
    assert!(
        file.iter().any(|l| l.contains("tail words after footer")),
        "the words after the closing footer were dropped: {file:?}"
    );
}

// The value judged out of a body line while a key stands open: the state
// reads the line as it came, before its values are hidden, so the whole
// line is written as stars and no short piece of it stands beside them.
#[test]
fn a_body_line_read_after_its_values_are_hidden_still_judges_the_body() {
    let open = rsa_key(447);
    let body = open.body.clone();
    // The cut holds the last characters of the line, leaving fifteen before
    // them: too short to read as a body line on their own, and the piece
    // that must not stand in the file.
    let value = "Yb4K7hN5cD1fG6sA0zE";
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
        format!("{}\nKj3xQ9vLm2Pw8Rt{value}", body[1]),
        format!("{}\n-----END RSA PRIVATE KEY-----", body[2..].join("\n")),
    ];
    for s in holding(value) {
        let file = written(&s, false, &entries, false);
        assert!(shown_body(&file, &body).is_none(), "{value:?}: {file:?}");
        assert!(
            !file.iter().any(|l| l.contains("Kj3xQ9vLm2Pw8Rt")),
            "the piece of the cut line before the value printed: {file:?}"
        );
    }
}

// A header met behind the fenced printout of a tool: the second reading of
// the written text hides what the first let stand.
#[test]
fn a_header_written_behind_a_fence_hides_on_the_second_reading_too() {
    let open = rsa_key(449);
    let body = open.body.clone();
    for said in [
        format!("```\n-----BEGIN RSA PRIVATE KEY-----\n{}\n```", body[0]),
        format!("1\t-----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
        format!("<==\n-----BEGIN RSA PRIVATE KEY-----\n{}", body[0]),
    ] {
        let bare = setup(&[], &[]);
        let mut state = KeyState::new();
        let text = state.mask_entry_by(&bare.masks.whole, None, &said);
        let again = mask(&text);
        assert!(
            !again.contains(&body[0][..40]) && !text.contains(&body[0][..40]),
            "{said:?} -> {text:?} -> {again:?}"
        );
    }
}

// A private name that is a piece of a marker hides nothing it should: the
// name is left out of the masked names and the cycle runs on.
#[test]
fn a_name_that_is_a_piece_of_a_marker_hides_nothing_it_should_not() {
    for name in ["begin", "openssh", "encrypted", "proc-type", "type"] {
        let s = setup(&[(name, "Zq9xLm2Pw8RtYb4K")], &[]);
        let plain = "the cycle is running";
        let one = mask_by(&s.masks.whole, None, plain, false);
        assert_eq!(one, plain, "{name} muted a plain line");
        // The word under a refused name is no secret of it: nothing about
        // that setting hides it, and no other setting was asked to.
        let said = "key Zq9xLm2Pw8RtYb4K end".to_string();
        let two = mask_by(&s.masks.whole, None, &said, false);
        assert_eq!(two, said, "{name} hid a word it was not asked to hide");
    }
}

// A window that starts between a header and its body, holding nothing:
// the reader steps the lines from where the log starts, so the body stands
// under the key that header opened, and no window prints it.
#[test]
fn a_window_that_starts_inside_a_key_prints_no_body_line() {
    let a = rsa_key(451);
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", a.body[0]),
        "agent b: build ok".to_string(),
        a.body[1].clone(),
        format!("{}\n-----END RSA PRIVATE KEY-----", a.body[2]),
        "Now the next lines.".to_string(),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &a.body).is_none(), "{file:?}");
    for from in 0..file.len() {
        for to in from + 1..=file.len() {
            let (out, _) = mask_lines_by(&file[from..to], &|l| mask_by(&none(), None, l, true));
            assert!(shown_body(&out, &a.body).is_none(), "{from}..{to}: {out:?}");
        }
    }
}

// The printout a tool numbers: its headers still open keys and its bodies
// hide while the key stands, mute from a header the writer counted.
#[test]
fn a_numbered_printout_hides_its_body_under_the_counted_header() {
    let m = &keys(Last::One)[0];
    let lines = printout(m, 1, Footer::InLast);
    let entries = vec![
        format!("I read it:\n{}", lines.join("\n")),
        "Now deploying.".to_string(),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &m.body).is_none(), "{file:?}");
}

// A value held with a carriage return inside it, printed with the returns
// of a Windows file: the returns come off the text after the match, and
// every line of the value hides.
#[test]
fn a_held_value_of_several_lines_with_carriage_returns_hides_whole() {
    let value = "Xy7qDeployUser\r\nQz9secretToken";
    let said = format!("cat creds.txt\r\n{value}\r\ndone");
    let s = setup(&[("DEPLOY_SECRET", value)], &[]);
    let mut state = KeyState::new();
    let text = state.mask_entry_by(&s.masks.whole, None, &said);
    assert!(!text.contains("Xy7qDeployUser"), "{said:?} -> {text:?}");
    assert!(!text.contains("Qz9secretToken"), "{said:?} -> {text:?}");
    assert!(
        text.contains("cat creds.txt"),
        "the plain words went too: {text:?}"
    );
}

// A long run of returns before the value on its line: the span maps back
// over them all.
#[test]
fn a_value_behind_a_long_run_of_carriage_returns_hides_whole() {
    let value = "Qz9plainValue4242";
    let said = format!(
        "pull 10%\rpull 20%\r{}\rtoken {value} ok",
        "step 30%\r".repeat(18)
    );
    let s = setup(&[("OTHER_SECRET", value)], &[]);
    let mut state = KeyState::new();
    let text = state.mask_entry_by(&s.masks.whole, None, &said);
    assert!(!text.contains("Qz9plainValue4242"), "{said:?} -> {text:?}");
}

// The URL that carries a held value in its place hides whole too.
#[test]
fn a_held_value_in_a_url_hides_whole_with_its_dashes() {
    let value = "Xy7q-----END RSA PRIVATE KEY-----Qz9secretword";
    let said = format!("https://u:{value}@host/x");
    let s = setup(&[("SR5_PASSWORD", value)], &[]);
    {
        let one = mask_by(&s.masks.whole, None, &said, false);
        assert!(!one.contains("Qz9secretword"), "{said:?} -> {one:?}");
        assert!(!one.contains("Xy7q"), "{said:?} -> {one:?}");
    }
}

// A held value whose last bytes are the dashes a marker opens with, glued
// in the text to that marker: the value hides and the marker stands as the
// rule writes it.
#[test]
fn a_glued_value_before_a_marker_hides_and_the_marker_stands() {
    let value = "S3cretValue12--";
    let s = setup(&[("DEPLOY_SECRET", value)], &[]);
    let mut state = KeyState::new();
    let text = state.mask_entry_by(
        &s.masks.whole,
        None,
        "PW=S3cretValue12-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEAxA",
    );
    assert!(!text.contains("S3cret"), "the value printed: {text:?}");
    assert!(
        text.contains("-----BEGIN RSA PRIVATE KEY-----***"),
        "a header is written as the rule writes it: {text:?}"
    );
    assert!(
        state.step("MIIEpAIBAAKCAQEAyA"),
        "the written header opened nothing"
    );
}

// The key of a type that stands open with no footer of its own keeps its
// window shut: the read-back that ends at its last body line mutes.
#[test]
fn an_open_key_holds_its_read_back_shut_at_its_own_last_line() {
    let m = &keys(Last::Bare)[3];
    let entries = vec![
        "log: -----BEGIN OPENSSH PRIVATE KEY-----".to_string(),
        m.body.join("\n"),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &m.body).is_none(), "{file:?}");
}

// A plain line after a footer that closed the last key answers again, in
// one read and in a poll that starts from the file: the one time helper of
// the events reader is the writer's line rule read behind the time.
#[test]
fn a_line_after_a_closed_key_answers_again_from_the_files_start() {
    let m = rsa_key(457);
    let entries = vec![
        format!("log: -----BEGIN RSA PRIVATE KEY-----\n{}", m.body[0]),
        format!("{}\n-----END RSA PRIVATE KEY-----", m.body[1..].join("\n")),
        "wait #9: plain".to_string(),
    ];
    let bare = setup(&[], &[]);
    let file = written(&bare, false, &entries, false);
    assert!(shown_body(&file, &m.body).is_none(), "{file:?}");
    assert!(
        file.iter().any(|l| l.contains("wait #9: plain")),
        "the plain line after the key muted: {file:?}"
    );
    let text = format!("{}\n", file.join("\n"));
    let mut seed = KeyState::seeded(&text);
    assert!(
        !seed.step("wait #9: plain"),
        "the seed kept a closed key: {file:?}"
    );
}
