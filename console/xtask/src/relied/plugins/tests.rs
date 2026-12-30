//! What is said of the entries the repository has, one member changed at a time.

use super::*;

const OURS: &str = include_str!("../../../../../api/plugins-default");

/// Our entries after `change`.
fn with(change: impl Fn(&mut Defaults)) -> String {
    let mut all = parse_defaults(OURS.as_bytes()).unwrap();
    change(&mut all);
    serde_json::to_string(&all).unwrap()
}

fn at(tag: &str, text: &str) -> Text {
    (tag.to_string(), Some(text.to_string()))
}

fn said(now: &str) -> Vec<String> {
    told("v2.4.3", Some(now), &[at("v2.4.0", OURS)]).unwrap()
}

#[test]
fn each_list_that_an_industry_compares_is_named() {
    type Change = fn(&mut Entry);
    let of: [(&str, Change); 5] = [
        ("operations", |e| {
            let all = e.operations.as_mut().unwrap();
            all.insert("New".to_string(), "0".repeat(64));
        }),
        ("reach", |e| {
            e.reach.as_mut().unwrap().exact.remove(0);
        }),
        ("origins", |e| {
            e.origins.as_mut().unwrap()[1].credential = true
        }),
        ("token_shapes", |e| {
            e.token_shapes.as_mut().unwrap()[0].least = 17
        }),
        ("git_root", |e| {
            let host = &e.origins.as_ref().unwrap()[0].host;
            e.git_root = Some(format!("https://{host}/"));
        }),
    ];
    for (name, change) in of {
        let told = said(&with(|all| change(&mut all.entries[0].entry)));
        assert_eq!(told.len(), 1, "{name}: {told:?}");
        let says = format!(" has other lists than v2.4.0 (`{name}`): an industry that carries the lists of such a release is upgraded first.");
        assert!(told[0].contains(&says), "{told:?}");
    }
    let two = said(&with(|all| {
        of[2].1(&mut all.entries[0].entry);
        of[0].1(&mut all.entries[0].entry);
    }));
    assert!(two[0].contains("(`operations`, `origins`)"), "{two:?}");
}

#[test]
fn a_new_version_with_the_same_lists_needs_no_industry_first() {
    let now = with(|all| all.entries[0].entry.version = "9.8.7".to_string());
    assert_eq!(
        said(&now),
        ["api/plugins-default: the plugin github, version 9.8.7, changed, and its lists are those of each final of the minor: for them no industry has to go first."]
    );
    assert_eq!(said(OURS), [""; 0]);
}

/// The way back: a patch with the plugin of vX.Y.0 again has other lists than the
/// patch between them, and an industry can carry those of either.
#[test]
fn a_patch_is_held_to_each_final_before_it() {
    let other = with(|all| all.entries[0].entry.token_shapes.as_mut().unwrap()[0].least = 17);
    let between = [at("v2.4.0", OURS), at("v2.4.1", &other)];
    let newer = with(|all| all.entries[0].entry.version = "9.8.7".to_string());
    for back in [OURS, &newer] {
        let told = told("v2.4.2", Some(back), &between).unwrap();
        assert_eq!(told.len(), 1, "{told:?}");
        let says = " has other lists than v2.4.1 (`token_shapes`): an industry ";
        assert!(told[0].contains(says), "{told:?}");
    }
    let third = with(|all| all.entries[0].entry.origins.as_mut().unwrap()[1].credential = true);
    let told = told("v2.4.2", Some(&third), &between).unwrap();
    let says = " than v2.4.0 (`origins`), v2.4.1 (`origins`, `token_shapes`): ";
    assert!(told[0].contains(says), "{told:?}");
}

#[test]
fn a_plugin_that_comes_or_goes_is_named() {
    let none = with(|all| all.entries.clear());
    let gone = said(&none);
    assert!(
        gone.len() == 1
            && gone[0]
                .contains("the plugin github is gone, has other lists than v2.4.0 (`operations`, "),
        "{gone:?}"
    );
    let come = told("v2.4.1", Some(OURS), &[at("v2.4.0", &none)]).unwrap();
    assert!(come[0].contains("the plugin github, version "), "{come:?}");
    assert!(come[0].contains("upgraded first"), "{come:?}");
}

/// Only an adapter's entry has lists: another plugin sends no industry first.
#[test]
fn a_plugin_that_is_no_adapter_changes_no_list() {
    let (all, plain) = (parse_defaults(OURS.as_bytes()).unwrap(), |e: &mut Entry| {
        e.operations = None;
        e.reach = None;
        e.origins = None;
        e.token_shapes = None;
        e.git_root = None;
    });
    let mut entry = all.entries[0].entry.clone();
    plain(&mut entry);
    assert_eq!(lists(&[], &[&entry]), [""; 0]);
    assert_eq!(lists(&[&entry], &[]), [""; 0]);
}

/// Nothing is guessed of what does not read.
#[test]
fn entries_that_do_not_read_are_refused() {
    for (now, was, says) in [
        (None, Some(OURS), "v2.4.1 has no api/plugins-default"),
        (Some(OURS), None, "v2.4.0 has no api/plugins-default"),
        (Some("{"), Some(OURS), "api/plugins-default of v2.4.1: "),
        (Some(OURS), Some("{"), "api/plugins-default of v2.4.0: "),
    ] {
        let first = ("v2.4.0".to_string(), was.map(str::to_string));
        let why = told("v2.4.1", now, &[first]).unwrap_err();
        assert!(why.starts_with(says), "{why}");
    }
}

/// The samples that an industry can hold its own comparison to as well. Each lays
/// members over our entry on both sides, null for one that is left out, and
/// names the lists that differ.
#[test]
fn the_samples_differ_as_they_say() {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Samples {
        api: u64,
        cases: Vec<Case>,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        name: String,
        then: serde_json::Map<String, serde_json::Value>,
        now: serde_json::Map<String, serde_json::Value>,
        differ: Vec<String>,
    }
    const SAMPLES: &str = include_str!("../../../../../api/plugins-lists.sample.json");
    let samples: Samples = serde_json::from_str(SAMPLES).unwrap();
    assert_eq!(samples.api, 1);
    let mut named = BTreeSet::new();
    for case in samples.cases {
        let side = |members: serde_json::Map<String, serde_json::Value>| {
            let ours = parse_defaults(OURS.as_bytes()).unwrap().entries.remove(0);
            let mut entry = serde_json::to_value(ours.entry).unwrap();
            entry.as_object_mut().unwrap().extend(members);
            serde_json::from_value::<Entry>(entry).unwrap()
        };
        let (then, now) = (side(case.then), side(case.now));
        assert_eq!(lists(&[&then], &[&now]), case.differ, "{}", case.name);
        named.extend(case.differ);
    }
    let all = ["git_root", "operations", "origins", "reach", "token_shapes"];
    assert_eq!(named, all.map(str::to_string).into());
}
