//! A key and a line of its own under a list setting, and another key in a
//! text: the key block rule runs before the secret values are hidden, so the
//! other key prints no body line, and the line mask hides each line of the
//! setting's own value. The mask reads the environment once, inside a
//! LazyLock, so the test sets the variable before the first mask and stands
//! alone in its own binary.
#![cfg(feature = "mask")]

const OWN: [&str; 3] = [
    "passphrase Zt5Qp8Wm2Lx7Rk4N",
    "MIIFHDBOBgkqhkiG9w0BBQ0wQTApBgkqhkiG9w0BBQwwHAQIq7Zt5Qp8Wm2LAgIIA",
    "x7Rk4NdF3Hs9Vb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1Bn4Mq8We3RtY",
];

const OTHER: [&str; 2] = [
    "MIIFHDBOBgkqhkiG9w0BBQ0wQTApBgkqhkiG9w0BBQwwHAQIzQ7xWn3Hd7FsAgIIA",
    "1Gc5Jv8TLm2PT8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8Zq9xRt4Yb6Nm",
];

fn armored(body: &[&str]) -> String {
    format!(
        "-----BEGIN ENCRYPTED PRIVATE KEY-----\n{}\n-----END ENCRYPTED PRIVATE KEY-----",
        body.join("\n")
    )
}

fn lines(text: &str) -> Vec<String> {
    text.split('\n').map(String::from).collect()
}

#[test]
fn a_key_under_a_list_setting_leaves_another_key_hidden_and_its_own_lines_too() {
    std::env::set_var("DEPLOY_KEYS", format!("{}\n{}", OWN[0], armored(&OWN[1..])));
    let text = format!("log: {}\nafter", armored(&OTHER));
    assert_eq!(
        tehas_core::mask::mask(&text),
        "log: -----BEGIN ENCRYPTED PRIVATE KEY-----***\nafter"
    );
    let read = tehas_core::mask::mask_lines(&lines(&text)).0.join("\n");
    for line in OTHER {
        assert!(!read.contains(line), "{read}");
    }
    for line in OWN {
        let read = tehas_core::mask::mask_lines(&lines(&format!("printed:\n{line}\ndone"))).0;
        assert_eq!(read, ["printed:", "***", "done"]);
    }
}
