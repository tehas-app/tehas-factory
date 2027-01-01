//! The words of another program are looked at and never shown: a person is told of them by
//! [`super::Done::told`] alone. The type keeps them, and who looks at them is on a list, and
//! who looks at its answer. What no count sees: a caller on a list that shows what it looks
//! at in the place where it only compared. That is for who reads a change of these files.

use super::{fake, Done};
use crate::testing::product_code;
use std::collections::BTreeMap;
use std::path::Path;

/// Every product file of the workspace, and how often `asks` stands in it.
fn asked(asks: &str) -> BTreeMap<String, usize> {
    fn walk(folder: &Path, look: &mut dyn FnMut(&Path)) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            if path.is_dir() && !["tests", "target"].contains(&&*name) && !name.starts_with('.') {
                walk(&path, look);
            } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
                look(&path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let (mut found, mut read) = (BTreeMap::new(), 0);
    walk(root, &mut |file| {
        read += 1;
        let times = product_code(&std::fs::read_to_string(file).unwrap())
            .split(asks)
            .skip(1)
            .filter(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
            .count();
        if times > 0 {
            let name = file.strip_prefix(root).unwrap().display().to_string();
            found.insert(name, times);
        }
    });
    assert!(read > 200, "{read} files looked at");
    found
}

#[test]
fn who_looks_at_the_words_of_a_program_is_on_the_list() {
    let want = [
        // Each of them only compares.
        ("ops/src/plugin/account.rs", 2),
        ("ops/src/plugin/take.rs", 3),
        // Where they are given.
        ("core/src/plugin/exec.rs", 2),
        ("core/src/broken_off.rs", 2),
    ];
    let want = want.map(|(file, times)| (file.to_string(), times));
    // The name alone, so that a caller that hands the function on is seen too.
    assert_eq!(asked("words_as_said"), BTreeMap::from(want));
    // Only the lines that tehas itself writes are shown. The name alone, as above.
    let ours = [
        ("core/src/broken_off.rs", 2), // itself, and the line of the type that names it
        ("ops/src/update/push.rs", 1), // tehasbot adapter-token
    ];
    let ours = ours.map(|(file, times)| (file.to_string(), times));
    assert_eq!(asked("told_as_ours"), BTreeMap::from(ours));
}

/// The field that holds the words, in the file that alone can name it: a second way to them
/// would stand here.
#[test]
fn no_other_way_leads_to_the_words() {
    let ways = asked("self.words");
    assert_eq!(ways.get("core/src/broken_off.rs"), Some(&3), "{ways:?}");
}

/// An answer is another program's too. Each of these reads a name, a number or a file out of
/// it, or hands it on as what was asked for; a refusal says what was asked, and not it. Who
/// takes a `Done` apart by a pattern would pass by this list, so nobody does.
#[test]
fn who_looks_at_the_answer_of_a_program_is_on_the_list() {
    let mut runs = asked("dyn Exec");
    runs.append(&mut asked("Host.run"));
    let looks = |asks: &str| {
        let mut all = asked(asks);
        all.retain(|file, _| runs.contains_key(file));
        all
    };
    let list = |all: &[(&str, usize)]| -> BTreeMap<String, usize> {
        all.iter().map(|(file, n)| (file.to_string(), *n)).collect()
    };
    let out = [
        ("core/src/plugin/exec.rs", 1),
        ("core/src/plugin/narrow.rs", 1),
        ("dispatch/src/gatestep.rs", 4),
        ("ops/src/plugin/prepare.rs", 3),
        ("ops/src/plugin/review.rs", 4),
        ("ops/src/plugin/take.rs", 2),
        ("ops/src/update/entry.rs", 5),
    ];
    assert_eq!(looks(".out"), list(&out));
    let text = [
        ("ops/src/plugin/prepare.rs", 3),
        ("ops/src/plugin/raise.rs", 3),
        ("ops/src/plugin/versions.rs", 1),
    ];
    assert_eq!(looks(".text()"), list(&text));
    assert_eq!(looks("let Done"), BTreeMap::new());
}

#[test]
fn the_words_of_a_program_are_in_no_text_but_as_our_own() {
    let value = "https://robot:madeUp01@git.example";
    let done = Done {
        said: fake::said(&format!("fatal: '{value}': Connection refused")),
        ..Done::default()
    };
    assert_eq!(done.told(), "Connection refused (rest hidden)");
    assert_eq!(format!("{:?}", done.said), "***");
    assert!(!format!("{done:?}").contains("madeUp"));
}
