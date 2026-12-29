//! The secrets of the files the factory keeps under a home, as the mask
//! holds them. Every value here is made up.

use super::{
    build, held_values, kept_secrets, mask_by, models_of_home, secret_list, sums, unreadable_of,
    HostSecrets, Values, MODELS_BYTES,
};
use crate::kept::{self, Kept};
use crate::testdir::TestDir;
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::slice::from_ref;

/// The form of a client secret: 40 hex signs, as a commit's name has.
const SECRET: &str = "9f3a6c1e5b7d2048a1c4e6f8093b5d7f2a4c6e80";
const OLDER: &str = "17c0be5d92f84a36e1d7093bc58f2a640db91e73";
const COMMIT: &str = "4be19d70c3a8f2561e0d97b48c35fa2067d1e98b";

fn home(files: &[(Kept, &str)]) -> TestDir {
    let home = TestDir::new("mask-kept");
    fs::create_dir_all(kept::Folder::of_home(&home).bare_path()).unwrap();
    for (file, text) in files {
        fs::write(file.of_home(&home), text).unwrap();
    }
    home
}

fn values(host: &HostSecrets) -> Values {
    let held = secret_list(host.named.iter().cloned(), &host.values);
    held_values(&held.whole, &held.forms, &build)
}

/// The text as a program that holds the values masks it, and as one that is
/// given their sums alone does. They answer the same.
fn masked(host: &HostSecrets, text: &str) -> String {
    let held = secret_list(host.named.iter().cloned(), &host.values);
    let (whole, lines) = (held.whole.clone(), held.lines.clone());
    let line = super::summed(held, &[7; 16]);
    for value in whole.iter().chain(&lines) {
        assert!(!line.contains(value), "the sums hold a value");
    }
    let sums = sums::parse(&line).expect("a program given these sums starts");
    let none = Values::Steps(Vec::new());
    let by_value = mask_by(&values(host), None, text, false);
    let by_sum = mask_by(&none, Some(&sums), text, false);
    assert_eq!(by_value, by_sum, "the values and the sums hide the same");
    by_value
}

fn adds_nothing(host: &HostSecrets) -> bool {
    host.named.is_empty() && host.values.is_empty()
}

#[test]
fn a_client_secret_is_hidden_wherever_it_stands() {
    let home = home(&[(kept::CLIENT_SECRET, &format!("{SECRET}\n"))]);
    let host = kept_secrets(&home);
    for (text, want) in [
        (
            format!("the answer was {SECRET}, twice"),
            "the answer was ***, twice",
        ),
        (
            format!(r#"{{"value":"{SECRET}","n":1}}"#),
            r#"{"value":"***","n":1}"#,
        ),
        (
            format!("GET https://host.example/cb?s={SECRET}&n=1"),
            "GET https://host.example/cb?s=***&n=1",
        ),
        (format!("x{SECRET}y"), "x***y"),
    ] {
        assert_eq!(masked(&host, &text), want);
    }
    // Another run of 40 hex signs is a commit and stays.
    let text = format!("HEAD is now at {COMMIT} Merge");
    assert_eq!(masked(&host, &text), text);
}

#[test]
fn the_older_name_is_read_too_beside_the_new_one() {
    let alone = home(&[(kept::OLD_CLIENT_SECRET, OLDER)]);
    assert_eq!(masked(&kept_secrets(&alone), OLDER), "***");
    let both = home(&[
        (kept::CLIENT_SECRET, SECRET),
        (kept::OLD_CLIENT_SECRET, OLDER),
    ]);
    let text = format!("{SECRET} {OLDER}");
    assert_eq!(masked(&kept_secrets(&both), &text), "*** ***");
}

#[test]
fn white_space_around_a_value_is_no_part_of_it() {
    for text in [
        format!("{SECRET}\n"),
        format!("{SECRET}\r\n\r\n"),
        format!(" \t{SECRET} \t"),
        format!("\u{feff}{SECRET}\n"),
    ] {
        let host = kept_secrets(&home(&[(kept::CLIENT_SECRET, &text)]));
        assert_eq!(host.values, [SECRET], "{text:?}");
    }
    // Two words are no client secret, and neither is masked as one.
    let host = kept_secrets(&home(&[(kept::CLIENT_SECRET, "production values")]));
    assert!(adds_nothing(&host));
}

#[test]
fn a_value_under_the_shortest_stands_and_one_of_the_shortest_does_not() {
    let host = kept_secrets(&home(&[(kept::CLIENT_SECRET, "Zq7xW2p\n")]));
    assert_eq!(masked(&host, "got Zq7xW2p"), "got Zq7xW2p");
    let host = kept_secrets(&home(&[(kept::CLIENT_SECRET, "Zq7xW2pL\n")]));
    assert_eq!(masked(&host, "got Zq7xW2pL"), "got ***");
    // The question a command asks before it says so answers the same.
    assert!(super::stands_bare("Zq7xW2p") && super::stands_bare(" Zq7xW2p\n"));
    assert!(!super::stands_bare("Zq7xW2pL"));
}

#[test]
fn a_file_that_cannot_be_read_as_one_adds_nothing_and_stops_nothing() {
    let home = home(&[(kept::ENV, "export TEHAS_MODEL_KEY_MAIN=Hq7vNc3Xs9Jd2Wr5\n")]);
    let file = kept::CLIENT_SECRET.of_home(&home);
    let only_the_env = |why: &str| {
        let host = kept_secrets(&home);
        assert!(host.values.is_empty(), "{why}");
        assert_eq!(masked(&host, "got Hq7vNc3Xs9Jd2Wr5"), "got ***", "{why}");
    };
    only_the_env("no file");
    let real = home.join("elsewhere");
    fs::write(&real, SECRET).unwrap();
    symlink(&real, &file).unwrap();
    only_the_env("a link");
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    only_the_env("a folder");
    fs::remove_dir(&file).unwrap();
    fs::File::create(&file)
        .unwrap()
        .set_len(MODELS_BYTES + 1)
        .unwrap();
    only_the_env("a file over the bound");
    fs::write(&file, "Q".repeat(super::LONGEST_KEY + 1)).unwrap();
    only_the_env("a value over the bound");
    fs::write(&file, [SECRET.as_bytes(), &[0xff]].concat()).unwrap();
    only_the_env("no UTF-8");
    fs::write(&file, SECRET).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads a file of any mode, so only another account is asked.
    if fs::read(&file).is_err() {
        only_the_env("a file that may not be read");
    }
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        kept_secrets(&home).values,
        [SECRET],
        "the file itself is good"
    );
    assert!(adds_nothing(&kept_secrets(&home.join("no-such-home"))));
}

#[test]
fn a_file_of_lines_gives_the_values_whose_names_are_secret() {
    let env = concat!(
        "# the models\n",
        "export TEHAS_MODEL_KEY_MAIN='Hq7vNc3Xs9Jd2Wr5'\n",
        "TEHAS_MODEL_KEY_MAIN=Tb4LpWm8Zx6Rk1Fd # the one before\n",
        "TEHAS_MCP_KEYS=\"Jw3Ny7Gc5Vh2Qs9Pd Kt8Bm4Xf6Lr1Zc3Ug\"\n",
        "TEHAS_MCP=1\n",
        "TEHAS_ASSIGNEE=somebody-long\n",
    );
    let host = kept_secrets(&home(&[
        (kept::ENV, env),
        (
            kept::PRIVATE_ENV,
            "SITE_PASSWORD=Yd5Rn8Kx2Wq7Mj4T\nTEHAS_HOST_ADDR=192.0.2.44\n",
        ),
    ]));
    assert_eq!(
        masked(
            &host,
            "Hq7vNc3Xs9Jd2Wr5 Tb4LpWm8Zx6Rk1Fd, Kt8Bm4Xf6Lr1Zc3Ug; Yd5Rn8Kx2Wq7Mj4T"
        ),
        "*** ***, ***; ***"
    );
    let text = "asked somebody-long at 192.0.2.44";
    assert_eq!(masked(&host, text), text);
}

/// Every setting the example gives, the optional ones switched on: none of
/// their values becomes a word the mask hides, but for a name the rule of
/// the environment has always called secret.
#[test]
fn the_ordinary_settings_of_an_instance_stay_readable() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../instances/example");
    let mut text = String::new();
    for file in ["instance.env", "optional.env"] {
        for line in fs::read_to_string(root.join(file)).unwrap().lines() {
            let on = line.trim_start_matches(['#', ' ']);
            let name = on.split('=').next().unwrap_or("");
            let set = name.len() < on.len() && crate::settings::load::is_name(name.as_bytes());
            text.push_str(if set { on } else { line });
            text.push('\n');
        }
    }
    text.push_str("TEHAS_REPO=acme/widget-factory\nTEHAS_BRANCH=release-candidate\n");
    text.push_str("TEHAS_ALLOWED_LABELERS=\"alice-long-name bob-long-name\"\n");
    let settings = crate::env_file::assigned(&text);
    assert!(settings.len() > 40, "{} settings", settings.len());
    let host = kept_secrets(&home(&[(kept::INSTANCE_ENV, &text)]));
    let names: Vec<&str> = host.named.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["TEHAS_ADAPTER_UPSTREAM_CERT_KEY"]);
    let values = values(&host);
    for (name, value) in settings {
        if name != "TEHAS_ADAPTER_UPSTREAM_CERT_KEY" {
            let shown = format!("{name} is {value} here");
            assert_eq!(values.hide(&shown).as_deref(), Some(&shown[..]));
        }
    }
    let host = kept_secrets(&home(&[(kept::INSTANCE_ENV, "MY_TOKEN=Hq7vNc3Xs9Jd2Wr5")]));
    assert_eq!(masked(&host, "Hq7vNc3Xs9Jd2Wr5"), "***");
}

#[test]
fn a_key_written_out_in_the_folders_models_json_is_hidden() {
    let models = r#"{"providers":{"main":{"apiKey":"Hq7vNc3Xs9Jd2Wr5","baseUrl":"http://models.example/v1"},"other":{"apiKey":"unused"}}}"#;
    let host = kept_secrets(&home(&[(kept::MODELS, models)]));
    assert_eq!(host.values, ["Hq7vNc3Xs9Jd2Wr5"]);
}

/// More than fit: the longest are held, how many are not is counted, and the
/// program given the sums starts all the same.
#[test]
fn of_too_many_values_the_longest_are_held_and_the_rest_counted() {
    let long = |n: usize| format!("Hq7vNc3Xs9Jd2Wr5Tb4L-{n:05}");
    let words: Vec<String> = (0..65).map(long).collect();
    // One list of one more than fits, and a shorter value in another file.
    let env = format!("TEHAS_MCP_KEYS=\"{}\"\n", words.join(" "));
    let host = kept_secrets(&home(&[
        (kept::ENV, &env),
        (kept::PRIVATE_ENV, "SITE_PASSWORD=Yd5Rn8Kx2W\n"),
        (kept::CLIENT_SECRET, SECRET),
    ]));
    assert_eq!(host.named.len(), super::MOST_KEPT);
    assert_eq!(host.left_out, 2);
    let hidden = words.iter().filter(|w| masked(&host, w) == "***").count();
    assert_eq!(hidden, super::MOST_KEPT);
    assert_eq!(masked(&host, "Yd5Rn8Kx2W"), "Yd5Rn8Kx2W");
    assert_eq!(masked(&host, SECRET), "***", "it takes no place of theirs");
    // The same value in two files takes one place, one too short none.
    let env = format!("{env}SHORT_TOKEN=Zq7xW2p\n");
    let host = kept_secrets(&home(&[(kept::ENV, &env), (kept::PRIVATE_ENV, &env)]));
    assert_eq!(host.left_out, 1);
    // What is said names no value and no setting.
    let words = super::left_out_words(host.left_out);
    assert!(words.contains(" leaves out 1 secrets "), "{words}");
    assert!(
        !words.contains("Hq7v") && !words.contains("KEYS"),
        "{words}"
    );
}

#[test]
fn a_value_over_the_longest_is_left_out_and_counted() {
    let value = |n: usize| "Hq7vNc3Xs9".repeat(n / 10 + 1)[..n].to_string();
    for (n, left_out) in [(super::LONGEST_KEPT, 0), (super::LONGEST_KEPT + 1, 1)] {
        let env = format!("A_TOKEN={}\nB_TOKEN=Tb4LpWm8Zx6Rk1Fd\n", value(n));
        let host = kept_secrets(&home(&[(kept::ENV, &env)]));
        assert_eq!(host.left_out, left_out, "{n}");
        assert_eq!(host.named.len(), 2 - left_out, "{n}");
        assert_eq!(masked(&host, "Tb4LpWm8Zx6Rk1Fd"), "***");
    }
}

/// A log of a session is JSON, so a value stands in it as a string there is
/// written.
#[test]
fn a_value_is_hidden_as_json_writes_it_too() {
    let password = r#"Pa9"ss\word7Kq"#;
    let host = kept_secrets(&home(&[
        (kept::PRIVATE_ENV, &format!("SITE_PASSWORD='{password}'\n")),
        (kept::ENV, "TWO_TOKEN='Hq7vNc3Xs9\nJd2Wr5Tb4L'\n"),
        (kept::CLIENT_SECRET, r#"Yd5Rn8"Kx2Wq7Mj4T"#),
    ]));
    for value in [password, "Hq7vNc3Xs9\nJd2Wr5Tb4L", r#"Yd5Rn8"Kx2Wq7Mj4T"#] {
        let line = serde_json::json!({ "said": format!("it is {value}, so") }).to_string();
        assert_eq!(masked(&host, &line), r#"{"said":"it is ***, so"}"#);
        assert_eq!(
            masked(&host, &format!("it is {value}, so")),
            "it is ***, so"
        );
    }
    // A value JSON writes as it is adds no word.
    let host = kept_secrets(&home(&[(kept::CLIENT_SECRET, SECRET)]));
    assert_eq!(host.values, [SECRET]);
}

/// The line a program is given for its mask has a sum for every value the mask
/// holds, from the shortest on: whole, as JSON writes it with either line end,
/// and by its lines.
#[test]
fn a_short_value_has_its_sum_in_every_form() {
    let shortest = r#"Hq7"Nc3X"#;
    assert_eq!(shortest.len(), super::SHORTEST_SECRET);
    let (one_less, nineteen) = ("Zq7xW2p", "Yd5Rn8Kx2Wq7Mj4T3Vb");
    let env = format!(
        "A_PASSWORD='{shortest}'\nB_PASSWORD={nineteen}\nC_PASSWORD={one_less}\nD_TOKEN='Tb4LpWm8\nRk1FdZx6Q'\n"
    );
    let host = kept_secrets(&home(&[(kept::ENV, &env)]));
    for value in [shortest, r#"Hq7\"Nc3X"#, nineteen] {
        assert_eq!(
            masked(&host, &format!("it is {value}, so")),
            "it is ***, so"
        );
    }
    assert_eq!(masked(&host, one_less), one_less);
    let whole = [
        shortest,
        r#"Hq7\"Nc3X"#,
        nineteen,
        "Tb4LpWm8\nRk1FdZx6Q",
        r"Tb4LpWm8\nRk1FdZx6Q",
    ];
    let words = |line: &str| -> BTreeSet<String> { line.split(' ').map(String::from).collect() };
    let want = sums::line_with(
        &whole.map(String::from),
        &["Tb4LpWm8", "Rk1FdZx6Q"].map(String::from),
        &[r"Tb4LpWm8\r\nRk1FdZx6Q".to_string()],
        &[7; 16],
    );
    let held = secret_list(host.named.iter().cloned(), &host.values);
    assert_eq!(words(&super::summed(held, &[7; 16])), words(&want));
}

/// The keys add no value: the key block rule knows them by their shape.
#[test]
fn a_key_file_is_hidden_by_its_shape() {
    let body = "Qm7Xc2Vn9Lp4Rt6Yw8Zk1Jd3Hf5Gs0BaQm7Xc2Vn9Lp4Rt6Yw8Zk1Jd3Hf5Gs0Ba";
    for (file, words) in [
        (kept::APP_KEY, "RSA PRIVATE KEY"),
        (kept::OLD_APP_KEY, "RSA PRIVATE KEY"),
        (kept::DEPLOY_KEY, "OPENSSH PRIVATE KEY"),
    ] {
        let text = format!("-----BEGIN {words}-----\n{body}\n{body}\n-----END {words}-----\n");
        let host = kept_secrets(&home(&[(file, &text)]));
        assert!(adds_nothing(&host), "{}", file.name());
        let out = masked(&host, &format!("printed: {text}after"));
        assert!(!out.contains(body), "{out}");
        assert!(out.ends_with("after"), "{out}");
    }
}

#[test]
fn a_file_the_table_says_holds_no_secret_adds_none() {
    for file in kept::FILES {
        if matches!(file.holds(), kept::Holds::Nothing(_)) {
            let host = kept_secrets(&home(&[(file, &format!("A_TOKEN={SECRET}\n"))]));
            assert!(adds_nothing(&host), "{}", file.name());
        }
    }
}

/// The files of a home that hold secrets the mask reads.
fn sources(home: &Path) -> [PathBuf; 7] {
    [
        kept::ENV.of_home(home),
        kept::PRIVATE_ENV.of_home(home),
        kept::INSTANCE_ENV.of_home(home),
        kept::MODELS.of_home(home),
        kept::CLIENT_SECRET.of_home(home),
        kept::OLD_CLIENT_SECRET.of_home(home),
        models_of_home(home),
    ]
}

/// The harm: a log shows a secret of a file that the mask passed over without
/// a word, and nobody was told.
#[test]
fn a_file_of_secrets_that_is_there_and_cannot_be_read_is_named() {
    let home = home(&[]);
    fs::create_dir_all(models_of_home(&home).parent().unwrap()).unwrap();
    assert_eq!(unreadable_of(&home), [] as [PathBuf; 0]);
    for file in sources(&home) {
        fs::write(&file, "{}").unwrap();
    }
    assert_eq!(unreadable_of(&home), [] as [PathBuf; 0]);
    for file in sources(&home) {
        let named = |how: &str| assert_eq!(unreadable_of(&home), from_ref(&file), "{how}");
        fs::write(&file, [0xff, 0xfe]).unwrap();
        named("no text");
        fs::File::create(&file)
            .and_then(|f| f.set_len(MODELS_BYTES + 1))
            .unwrap();
        named("over the bound");
        fs::remove_file(&file).unwrap();
        symlink(home.join("nowhere"), &file).unwrap();
        named("a link");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        named("a folder");
        fs::remove_dir(&file).unwrap();
        fs::write(&file, "{}").unwrap();
    }
    if !rustix::process::geteuid().is_root() {
        for file in sources(&home) {
            fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        }
        assert_eq!(unreadable_of(&home).len(), sources(&home).len());
    }
}

/// The harm: a models.json with a broken line hides no key at all.
#[test]
fn a_models_file_that_is_no_json_is_named_and_a_file_without_secrets_is_not() {
    let home = home(&[
        (kept::MODELS, "{\"providers\": {"),
        (kept::ENV, "no json, and lines need none"),
        (kept::CLIENT_SECRET, SECRET),
    ]);
    fs::create_dir(kept::VOUCHED.of_home(&home)).unwrap();
    symlink("nowhere", kept::APP_KEY.of_home(&home)).unwrap();
    assert_eq!(unreadable_of(&home), [kept::MODELS.of_home(&home)]);
}

/// The harm: a models.json that is JSON to one reader and none to the mask
/// passes the start, and its keys are in no mask.
#[test]
fn a_models_file_that_the_mask_cannot_read_is_named() {
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    for more in ["1e999", "\"\\ud83d\"", &deep, "1"] {
        let text =
            format!("{{\"x\": {more}, \"providers\": {{\"p\": {{\"apiKey\": \"{SECRET}\"}}}}}}");
        let home = home(&[(kept::MODELS, &text)]);
        let is_held = !kept_secrets(&home).values.is_empty();
        let is_named = !unreadable_of(&home).is_empty();
        assert_eq!(is_named, !is_held, "{more}");
        assert_eq!(is_held, more == "1", "{more}");
    }
}

/// The harm: a folder that cannot be entered reads as one without files.
#[test]
fn a_folder_that_cannot_be_entered_is_no_missing_file() {
    if rustix::process::geteuid().is_root() {
        eprintln!("SKIPPED: root can enter every folder");
        return;
    }
    let home = home(&[]);
    let folder = kept::Folder::of_home(&home);
    let mode = |mode| fs::set_permissions(folder.bare_path(), fs::Permissions::from_mode(mode));
    mode(0o000).unwrap();
    let found = unreadable_of(&home);
    mode(0o700).unwrap();
    assert_eq!(found.len(), 6);
}
