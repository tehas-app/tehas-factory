//! api/forge/commands.txt is the program's own verb table, and the rows of
//! api/commands.txt that are a container's are the lines of
//! api/forge/subset.toml, marked as building until a container is given them.

use std::collections::{BTreeMap, BTreeSet};

use tehas_core::sandbox::{env_options, Identity, Kind};
use tehas_forge::native::{help, verbs};

use crate::common::read;

#[test]
fn the_list_of_commands_is_the_verb_table() {
    let file = read("api/forge/commands.txt");
    let listed: Vec<&str> = file
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let table: Vec<String> = verbs()
        .iter()
        .map(|v| {
            let flags: String = v.flags.iter().map(|f| format!(" --{}", f.name)).collect();
            format!("{} {}{flags}", v.noun, v.verb)
        })
        .collect();
    assert_eq!(listed, table);
    assert!(table.is_sorted(), "the rows are in order");
    for v in verbs() {
        assert!(
            v.flags.is_sorted_by_key(|f| f.name),
            "{} {}",
            v.noun,
            v.verb
        );
        assert!(v.flags.iter().all(|f| !f.name.starts_with('-')));
        assert!(help().contains(&format!("  {} {}", v.noun, v.verb)));
    }
}

/// The variable that chooses a container's `gh`, host/sandbox/forge-switch.
const SWITCH: &str = "TEHAS_GH";

/// The mark of a row that is not public yet.
const MARK: &str = " building=tehas-forge";

/// The two names of the flag that says the project.
const REPO: [&str; 2] = ["-R", "--repo"];

/// The rows api/commands.txt is to have of api/forge/subset.toml, without
/// their mark: the switch, then each command with the flags of its lines of
/// phase 1. A line refused until phase 4 names its command and no flag.
fn rows(subset: &str) -> Vec<String> {
    let mut commands: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for row in subset.split("[[line]]").skip(1) {
        let of = |key: &str| {
            let value = row.lines().find_map(|l| l.strip_prefix(key));
            value.unwrap_or_else(|| panic!("no {key}in {row}"))
        };
        // What stands behind the line's shape is said of it, not typed. A
        // comma with no space behind it stands between the fields asked.
        let line = of("line = ").trim_matches('"');
        let line = line.split("; ").flat_map(|l| l.split(", ")).next().unwrap();
        let words: Vec<&str> = line
            .split([' ', '[', ']', '(', ')', '|'])
            .filter(|w| !w.is_empty())
            .collect();
        let name = words
            .iter()
            .take_while(|w| w.bytes().all(|b| b.is_ascii_lowercase()));
        let command = std::iter::once(&"gh").chain(name).copied();
        let command = command.collect::<Vec<_>>().join(" ");
        let flags = commands.entry(command).or_default();
        if of("phase = ") == "1" {
            flags.extend(words.iter().filter(|w| w.starts_with('-')));
            // One flag of two names, whichever of them the line was seen with.
            if REPO.iter().any(|name| flags.contains(name)) {
                flags.extend(REPO);
            }
        }
    }
    let commands = commands.into_iter().map(|(command, flags)| {
        let words: Vec<&str> = std::iter::once(command.as_str()).chain(flags).collect();
        words.join(" ")
    });
    std::iter::once(SWITCH.to_string())
        .chain(commands)
        .collect()
}

/// What is wrong with the container's rows of `commands`, one line each.
/// `given` is whether a container is given the switch.
fn wrong(commands: &str, subset: &str, given: bool) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut listed = Vec::new();
    for line in commands.lines() {
        let ours = matches!(line.split(' ').next(), Some("gh" | SWITCH));
        if line.starts_with('#') || !(ours || line.contains(MARK)) {
            continue;
        }
        let row = line.strip_suffix(MARK);
        match (row, given) {
            (None, false) => wrong.push(format!("{line}: not marked, and no container has it")),
            (Some(_), true) => wrong.push(format!("{line}: marked, and a container has it")),
            _ => {}
        }
        listed.push(row.unwrap_or(line).to_string());
    }
    let rows = rows(subset);
    let differ = |a: &[String], b: &[String], why: &str| -> Vec<String> {
        let only = a.iter().filter(|row| !b.contains(row));
        only.map(|row| format!("{row}: {why}")).collect()
    };
    wrong.extend(differ(&rows, &listed, "not in api/commands.txt"));
    wrong.extend(differ(&listed, &rows, "no line of the subset"));
    if wrong.is_empty() && listed != rows {
        wrong.push("the rows are out of order, or one is there twice".to_string());
    }
    wrong
}

/// Whether a container of any kind is given the switch.
fn a_container_has_the_switch() -> bool {
    let who = Identity {
        tree: "/w/widget",
        name: "tehas",
        email: "tehas@example.com",
    };
    [Kind::Cycle, Kind::Turn, Kind::Session]
        .iter()
        .flat_map(|kind| env_options(*kind, &who, &[], &[]).unwrap())
        .any(|word| word.split('=').next() == Some(SWITCH))
}

#[test]
fn the_rows_of_a_container_are_the_subsets_and_marked_until_one_has_them() {
    let wrong = wrong(
        &read("api/commands.txt"),
        &read("api/forge/subset.toml"),
        a_container_has_the_switch(),
    );
    assert!(
        wrong.is_empty(),
        "api/commands.txt, the rows of a container:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_row_out_of_step_with_the_subset_or_the_link_is_named() {
    let subset = r#"
[[line]]
line = "pr view N --json state,title [-R O/R] [--jq .state | --jq .title]"
phase = 1

[[line]]
line = "pr view --json number [-R O/R], for the current --branch"
phase = 1

[[line]]
line = "run view N --log-failed"
phase = 4
"#;
    let good = "TEHAS_GH building=tehas-forge\n\
                gh pr view --jq --json --repo -R building=tehas-forge\n\
                gh run view building=tehas-forge\n";
    let shipped = good.replace(MARK, "");
    let none: [&str; 0] = [];
    assert_eq!(wrong(good, subset, false), none);
    assert_eq!(wrong(&shipped, subset, true), none);
    assert_eq!(wrong(good, subset, true).len(), 3);
    assert_eq!(wrong(&shipped, subset, false).len(), 3);
    let bare = good.replacen(MARK, "", 1);
    assert_eq!(
        wrong(&bare, subset, false),
        ["TEHAS_GH: not marked, and no container has it"]
    );
    let gone = good.replace("gh run view building=tehas-forge\n", "");
    assert_eq!(
        wrong(&gone, subset, false),
        ["gh run view: not in api/commands.txt"]
    );
    let more = format!("{good}gh run watch{MARK}\n");
    assert_eq!(
        wrong(&more, subset, false),
        ["gh run watch: no line of the subset"]
    );
    let other = format!("{good}status --json{MARK}\n");
    assert_eq!(
        wrong(&other, subset, false),
        ["status --json: no line of the subset"]
    );
    let twice = format!("{good}gh run view{MARK}\n");
    assert_eq!(
        wrong(&twice, subset, false),
        ["the rows are out of order, or one is there twice"]
    );
}
