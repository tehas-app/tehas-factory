use super::*;

fn file(industry: &str) -> String {
    format!("{{\"api\": 1, \"industry\": \"{industry}\"}}\n")
}

/// What the release `tag` that names `industry` is told, after a vX.Y.0 that
/// named `first`.
fn told(tag: &str, industry: &str, first: &str) -> Result<Option<String>, String> {
    held(tag, Some(&file(industry)), Some(&file(first)))
}

/// What the reader refuses the schema refuses too: console/tests/it/json_contract.rs.
#[test]
fn the_shipped_file_reads_and_another_shape_does_not() {
    let api = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api");
    let text = std::fs::read_to_string(api.join("requires.json")).unwrap();
    assert_eq!(text, file(&industry(&text).unwrap()), "one way to write it");
    // It is packed with its folder, and nothing takes it out again.
    let list = std::fs::read_to_string(api.join("../lib/release.list")).unwrap();
    let list = |section| crate::pack::release_list(&list, section);
    assert!(list("extra").iter().any(|e| e == "api"));
    assert!(!list("without").iter().any(|e| FILE.starts_with(e.as_str())));
    for bad in [
        r#"{"industry": "v2.4.0"}"#.to_string(),
        r#"{"api": 1}"#.to_string(),
        r#"{"api": 2, "industry": "v2.4.0"}"#.to_string(),
        r#"{"api": 1, "industry": "v2.4.0", "x": 1}"#.to_string(),
        file(""),
        file("2.4.0"),
        file("v2.4"),
        file("v2.04.0"),
        file("v2.4.0-alpha.01"),
        file("v2.4.0-dev.1"),
    ] {
        assert!(industry(&bad).is_err(), "{bad}");
    }
}

/// The order is that of semver: a number is a number, and a prerelease comes
/// before its release.
#[test]
fn a_patch_never_needs_less_than_the_first_release() {
    let order = [
        "v2.4.0-alpha.2",
        "v2.4.0-alpha.10",
        "v2.4.0-beta.1",
        "v2.4.0-rc.1",
        "v2.4.0",
        "v2.4.1-alpha.1",
        "v2.4.1",
        "v2.4.2",
        "v2.4.10",
    ];
    for (n, first) in order.iter().enumerate() {
        for (m, named) in order.iter().enumerate() {
            let got = told("v2.4.1-beta.1", named, first);
            assert_eq!(got.is_ok(), m >= n, "{first}, then {named}: {got:?}");
        }
    }
}

#[test]
fn a_release_names_an_industry_of_its_own_minor_and_a_final_a_final() {
    let named = |n: &str| Ok(Some(n.to_string()));
    for tag in ["v2.4.0-alpha.2", "v2.4.0-rc.1"] {
        assert_eq!(told(tag, "v2.4.0-alpha.1", ""), named("v2.4.0-alpha.1"));
    }
    assert_eq!(told("v2.4.0", "v2.4.0", ""), named("v2.4.0"));
    // A patch may need a later patch of industry than its own number.
    assert_eq!(told("v2.4.2", "v2.4.3", "v2.4.0"), named("v2.4.3"));
    for (tag, industry) in [("v2.4.0", "v2.4.0-rc.1"), ("v2.4.1", "v2.4.1-rc.1")] {
        let why = told(tag, industry, "v2.4.0").unwrap_err();
        assert!(
            why.contains("a final needs a final: set it to v2.4.0"),
            "{why}"
        );
    }
    for other in ["v2.3.9", "v2.5.0", "v3.4.0", "v1.4.0"] {
        assert!(told("v2.4.0-beta.1", other, "").is_err(), "{other}");
    }
}

/// A file that does not read is none, at the release and at vX.Y.0.
#[test]
fn a_release_without_a_file_that_reads_is_refused() {
    let good = file("v2.4.0");
    let long = format!("{}{good}", " ".repeat(MOST - good.len() + 1));
    assert!(
        held("v2.4.0", Some(&long[1..]), None).is_ok(),
        "at the most"
    );
    let bad = ["", "{", "\u{feff}{}", "{\"industry\": \"v2.4.0\"}", &long];
    assert!(held("v2.4.0", None, None).is_err());
    assert!(held("v2.4.1", Some(&good), None).is_err());
    for text in bad {
        assert!(held("v2.4.0", Some(text), None).is_err(), "{text}");
        assert!(held("v2.4.1", Some(&good), Some(text)).is_err(), "{text}");
    }
    assert!(held("v2.4.1", Some(&good), Some(&good)).is_ok());
    // From before the file there is none to hold.
    assert_eq!(held("v2.3.9", None, None), Ok(None));
    assert!(held("v3.0.0", None, None).is_err());
    assert!(held("notes", Some(&good), None).is_err());
}

/// What cannot be read is not told as a file that is missing, and an object put
/// in the place of another is not read for it.
#[test]
fn a_tag_that_is_not_here_and_a_file_that_is_not_there_are_told_apart() {
    let dir = tehas_core::testdir::TestDir::new("xtask-requires");
    let git = |args: &[&str]| {
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let all = [&who[..], &["-c", "commit.gpgsign=false"], args].concat();
        notes::git(&dir, &all).unwrap_or_else(|| panic!("git {args:?}"))
    };
    git(&["init", "--quiet", "-b", "main"]);
    git(&["commit", "--quiet", "--allow-empty", "-m", "none"]);
    git(&["tag", "v2.4.0-rc.1"]);
    std::fs::create_dir(dir.join("api")).unwrap();
    let commit = |text: &str, tag: &str| {
        std::fs::write(dir.join(FILE), text).unwrap();
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", tag]);
        git(&["tag", tag]);
    };
    let at = |tag: &str| held_at(&dir, tag, &format!("refs/tags/{tag}"));
    let refused = |why: &str| Err(No::Refused(why.to_string()));
    assert_eq!(
        at("v2.4.0-rc.1"),
        refused("v2.4.0-rc.1 has no api/requires.json")
    );
    commit(&file("v2.4.0"), "v2.4.1");
    let Err(No::Unread(why)) = at("v2.4.1") else {
        panic!("v2.4.0 is not here");
    };
    assert!(
        why.starts_with("this checkout has no v2.4.0: fetch the tags"),
        "{why}"
    );
    assert!(matches!(at("v2.4.0"), Err(No::Unread(_))));
    commit(&file("v2.4.0-rc.1"), "v2.4.0");
    let wrong = at("v2.4.0");
    assert!(matches!(&wrong, Err(No::Refused(why)) if why.contains("a final needs a final")));
    let blob = |tag: &str| {
        git(&["rev-parse", &format!("{tag}:{FILE}")])
            .trim()
            .to_string()
    };
    git(&["replace", &blob("v2.4.0"), &blob("v2.4.1")]);
    assert_eq!(at("v2.4.0"), wrong, "a replaced object is not read");
    git(&["replace", "-d", &blob("v2.4.0")]);
    // Its object is lost.
    let lost = blob("v2.4.0");
    let (folder, name) = lost.split_at(2);
    std::fs::remove_file(dir.join(".git/objects").join(folder).join(name)).unwrap();
    let Err(No::Unread(why)) = at("v2.4.0") else {
        panic!("the file cannot be read");
    };
    assert!(
        why.starts_with("git cannot read api/requires.json of v2.4.0"),
        "{why}"
    );
}
