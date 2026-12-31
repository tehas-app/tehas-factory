//! The law of the folders of an issue: `tehas_core::issue_folders` and
//! `tehas_core::finish_folder` alone remove or move one. Every other place in the four
//! crates that work with them, and that could remove a folder, stands in the
//! table with what it takes. A new place is read before its line is written.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tehas_core::testing::product_code;

/// File, places, what they take.
const PLACES: &[(&str, usize, &str)] = &[
    (
        "core/src/sandbox.rs",
        1,
        "the copy of the code index that this start began and could not finish",
    ),
    ("core/src/testdir.rs", 2, "the folders of tests"),
    ("cycle/src/conflict.rs", 2, "its own scratch"),
    (
        "cycle/src/gives.rs",
        2,
        "the folder of images that this start fills, and a file of it",
    ),
    ("cycle/src/index.rs", 3, "the code index"),
    ("cycle/src/merge.rs", 1, "its own scratch"),
    ("cycle/src/pin.rs", 3, "pinned programs"),
    ("cycle/src/push_probe.rs", 1, "the clone of the push probe"),
    ("cycle/src/relay.rs", 2, "one ask in the relay's folder"),
    (
        "cycle/src/work.rs",
        2,
        "the images that this start could not finish",
    ),
    (
        "dispatch/src/apply/plan.rs",
        1,
        "what a planning session kept",
    ),
    (
        "dispatch/src/apply/stop.rs",
        1,
        "transcripts; folders of the issue go by the right before it",
    ),
    ("dispatch/src/apply/turn.rs", 1, "what a planning turn kept"),
    (
        "ops/src/clean.rs",
        3,
        "a session's build output, and what is of no issue: clones and logins",
    ),
    ("ops/src/edge.rs", 1, "the edge's own folders"),
    ("ops/src/github.rs", 1, "a token folder of the setup"),
    ("ops/src/plugin/enable.rs", 1, "a plugin's own folders"),
    ("ops/src/plugin/narrow.rs", 3, "a plugin's own folders"),
    ("ops/src/plugin/prepare.rs", 2, "a plugin's own folders"),
    ("ops/src/plugin/review.rs", 2, "a plugin's own folders"),
    ("ops/src/plugin/runs.rs", 3, "a plugin's own folders"),
    ("ops/src/setup.rs", 1, "its own scratch"),
    (
        "ops/src/stop.rs",
        1,
        "transcripts; folders of the issue go by the right before it",
    ),
    ("ops/src/update/carry.rs", 2, "an update's own folders"),
    ("ops/src/update/entry.rs", 1, "an update's own folders"),
    ("ops/src/update/files.rs", 2, "an update's own folders"),
    ("ops/src/update/host.rs", 1, "an update's own folders"),
    ("ops/src/update/judge.rs", 1, "an update's own folders"),
    ("ops/src/update/leftovers.rs", 1, "an update's own folders"),
    ("ops/src/update/release.rs", 7, "an update's own folders"),
    ("ops/src/update/run.rs", 1, "an update's own folders"),
];

/// The same in the crates of the console and of the attached plugins.
const PLACES_OF_THE_CONSOLE: &[(&str, usize, &str)] = &[
    (
        "attach/src/take.rs",
        1,
        "what a download is put in place of",
    ),
    (
        "src/attach.rs",
        1,
        "the images of a session or a planning turn",
    ),
    (
        "src/dev.rs",
        4,
        "a session's clone in the making, and its images",
    ),
    ("src/export.rs", 1, "the folder of an export"),
    ("src/login_token.rs", 1, "a login's token"),
    ("src/plan/start.rs", 1, "a planning session's own images"),
    ("src/plan/turn.rs", 1, "a planning session's own folders"),
    ("src/product.rs", 2, "its own scratch"),
    (
        "src/state.rs",
        2,
        "the folders of a backup that is put back, and its tokens",
    ),
];

/// The same for a rename, in the crate of the console too.
const RENAMES: &[(&str, usize, &str)] = &[
    ("core/src/end_fault.rs", 1, "a note"),
    ("core/src/file.rs", 1, "a file written whole"),
    ("core/src/label_pins.rs", 1, "a file of the state"),
    ("core/src/models.rs", 1, "a file of the state"),
    ("core/src/owed.rs", 1, "a note"),
    (
        "core/src/plugin/cache.rs",
        1,
        "a file of the plugins' cache",
    ),
    (
        "core/src/read_folder.rs",
        2,
        "the folder of a factory's reads",
    ),
    ("core/src/refresh.rs", 1, "a file of the state"),
    ("cycle/src/index.rs", 3, "files of the code index"),
    ("cycle/src/prepare.rs", 1, "the reason of a refusal"),
    ("cycle/src/watch.rs", 1, "a note"),
    ("cycle/src/work.rs", 1, "the manifest of the images"),
    ("ops/src/edge.rs", 2, "the edge's own folders"),
    ("ops/src/github.rs", 5, "files of a token"),
    ("ops/src/ids.rs", 1, "a file of the setup"),
    ("ops/src/plugin/enable.rs", 1, "a plugin's own folders"),
    ("ops/src/plugin/narrow.rs", 1, "a plugin's own folders"),
    ("ops/src/plugin/runs.rs", 3, "a plugin's own folders"),
    ("ops/src/plugin/take.rs", 2, "a plugin's own files"),
    ("ops/src/plugin/update.rs", 3, "a plugin's own files"),
    ("ops/src/sandbox.rs", 1, "a file of the sandbox image"),
    ("ops/src/setup.rs", 5, "files of the setup"),
    ("ops/src/setup/manifest.rs", 1, "a file of the setup"),
    ("ops/src/stop.rs", 1, "the marker of a stop"),
    ("ops/src/update/host.rs", 1, "an update's own folders"),
    ("ops/src/update/rehearsal.rs", 1, "an update's own files"),
    ("ops/src/update/release.rs", 2, "an update's own folders"),
    ("src/dev.rs", 1, "the clone of a session"),
    ("src/export.rs", 1, "the folder of an export"),
    ("src/now.rs", 1, "a file of the live view"),
    ("src/plan/start.rs", 1, "a file of a planning session"),
    ("src/plan/turn.rs", 2, "files of a planning session"),
    (
        "src/state.rs",
        7,
        "state, repos, live and mcp whole, and folders of tokens",
    ),
];

fn sources(dir: &Path, all: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        let name = e.file_name().into_string().unwrap();
        if path.is_dir() {
            if name != "fake" && !name.ends_with("tests") {
                sources(&path, all);
            }
        } else if name.ends_with(".rs") && !name.contains("tests") {
            all.push(path);
        }
    }
}

/// The lines outside the tests that have one of `words`.
fn places(text: &str, words: &[&str]) -> usize {
    let own = product_code(text);
    let code = own.lines().filter(|l| !l.trim_start().starts_with("//"));
    code.filter(|l| words.iter().any(|c| l.contains(c))).count()
}

/// The places with one of `words` in the crates `of` are those of `table`, but for the
/// two modules that own the folders.
fn stand_in(table: &[(&str, usize, &str)], of: &[&str], words: &[&str]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = Vec::new();
    for of in of {
        sources(&root.join(of).join("src"), &mut all);
    }
    let mut found = BTreeMap::new();
    for path in all {
        let path = path.strip_prefix(root).unwrap().components();
        let name: PathBuf = path.filter(|c| c.as_os_str() != ".").collect();
        let n = places(&fs::read_to_string(root.join(&name)).unwrap(), words);
        let name = name.display().to_string();
        let own = ["core/src/issue_folders.rs", "core/src/finish_folder.rs"];
        if n > 0 && !own.contains(&name.as_str()) {
            found.insert(name, n);
        }
    }
    let table: BTreeMap<String, usize> =
        table.iter().map(|(f, n, _)| (f.to_string(), *n)).collect();
    assert_eq!(found, table);
}

#[test]
fn nothing_else_removes_or_moves_a_folder_of_an_issue() {
    // By a call, or by a program that swaps, removes or moves one.
    let removes = ["remove_dir_all(", "renameat_with(", "\"-rf\"", "\"mv\""];
    stand_in(PLACES, &["core", "cycle", "ops", "dispatch"], &removes);
    stand_in(PLACES_OF_THE_CONSOLE, &[".", "attach"], &removes);
    let every = ["core", "cycle", "ops", "dispatch", "."];
    stand_in(RENAMES, &every, &["fs::rename("]);
}

/// The end of a turn has a way of its own to remove what a session keeps. The harm: it
/// takes the tree by it, with no question whether a container works there.
#[test]
fn a_turn_removes_by_its_own_way_what_a_session_keeps_alone() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/plan/turn.rs");
    let own = product_code(&fs::read_to_string(file).unwrap());
    let code = own.lines().filter(|l| !l.trim_start().starts_with("//"));
    let own_way = |l: &&str| {
        let l = l.replace("right.remove(", "").replace("env_remove(", "");
        l.contains("remove(") || l.contains("(remove)")
    };
    let what: Vec<&str> = code.filter(own_way).map(str::trim).collect();
    let known = [
        "fn remove(path: &str) -> io::Result<()> {",
        "let _ = remove(keep);",
        "remove(&new)?;",
        "remove(&new)?;",
        "if let Err(e) = copied.and_then(|()| remove(to)) {",
        "let _ = remove(&new);",
    ];
    assert_eq!(what, known);
}

/// Whose tree a workspace is, is asked in one place, of the record. Who removes one says
/// on what ground and is told what became of it.
#[test]
fn nothing_else_reads_the_record_of_a_workspace() {
    let every = ["core", "cycle", "ops", "dispatch", "."];
    let notes = ("core/src/cycle_notes.rs", 1, "its name");
    stand_in(&[notes], &every, &["Note::Tree"]);
    let grounds = [
        ("cycle/src/apply.rs", 1, "the end of a cycle"),
        ("dispatch/src/apply/stop.rs", 1, "the sweep of the poll"),
        ("ops/src/stop.rs", 1, "tehas stop"),
    ];
    stand_in(&grounds, &every, &[".remove_tree("]);
    let begins = [
        ("cycle/src/supervise.rs", 1, "tehasbot cycle"),
        ("cycle/src/work.rs", 1, "tehas work"),
    ];
    stand_in(&begins, &every, &["issue_folders::begin("]);
}

/// No name of such a folder is built anywhere else.
#[test]
fn nothing_else_knows_the_names() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = Vec::new();
    for of in ["core", "cycle", "ops", "dispatch", "."] {
        sources(&root.join(of).join("src"), &mut all);
    }
    for path in all {
        let text = fs::read_to_string(&path).unwrap();
        let own = product_code(&text);
        let code = own.lines().filter(|l| !l.trim_start().starts_with("//"));
        let knows = code.filter(|l| l.contains("before-retry") || l.contains("\".starting"));
        let name = path.strip_prefix(root).unwrap().display().to_string();
        if !name.ends_with("core/src/issue_folders.rs") {
            assert_eq!(knows.collect::<Vec<_>>(), [""; 0], "{name}");
        }
    }
}

/// Every place that ends a container, and what it ends. The name of a container says
/// which issue it is of and not whose it is, so one of an issue goes by the id that
/// `left_containers::ours` gave, or by the process that made it.
#[test]
fn a_container_of_an_issue_is_ended_by_the_id_that_shows_whose_it_is() {
    let every = ["core", "cycle", "ops", "dispatch", "."];
    let ends = [
        ("core/src/egress.rs", 1, "the egress relay"),
        (
            "core/src/left_containers.rs",
            1,
            "by its id: the poll, and a planning turn",
        ),
        ("cycle/src/attended.rs", 1, "its own run of the merge"),
        ("cycle/src/finish/cmd.rs", 1, "its own reader"),
        ("cycle/src/index.rs", 1, "the run of the code index"),
        ("cycle/src/prepare.rs", 1, "by its id: a start"),
        (
            "cycle/src/sandbox.rs",
            1,
            "its own smoke run, by its name, that docker did not start",
        ),
        (
            "dispatch/src/apply.rs",
            1,
            "by its id: of an issue marked as running, or a turn that was cut off",
        ),
        ("ops/src/mcp.rs", 1, "the MCP server"),
        ("ops/src/read_serve.rs", 3, "the reads' door"),
        ("ops/src/stop.rs", 1, "by its id: tehas stop"),
        ("ops/src/update/release.rs", 1, "an image"),
        ("src/dev.rs", 1, "a session"),
        ("src/preview/build.rs", 6, "previews and their images"),
        ("src/preview/run.rs", 2, "previews and their images"),
        ("src/preview/sweep.rs", 4, "previews and their images"),
    ];
    stand_in(&ends, &every, &["\"rm\""]);
    let stops = [
        ("cycle/src/watch.rs", 2, "its own cycle, by its name"),
        ("src/plan/turn.rs", 1, "a planning turn"),
        ("src/product.rs", 1, "its own run of a product's command"),
    ];
    stand_in(&stops, &every, &["[\"stop\", \"-t\"", "[\"kill\""]);
    let asks = [
        (
            "core/src/left_containers.rs",
            4,
            "itself, the poll, a dry one, and a planning turn",
        ),
        ("cycle/src/prepare.rs", 1, "a start"),
        (
            "dispatch/src/apply.rs",
            1,
            "of an issue marked as running, or a turn that was cut off",
        ),
        ("ops/src/stop.rs", 1, "tehas stop"),
    ];
    stand_in(&asks, &every, &[" ours(docker", "left_containers::ours("]);
}

/// Four rules make a start, and each asks first whether it would wait for a container or
/// for the gate: one that did not would hold the place of another issue poll after poll.
#[test]
fn every_rule_that_makes_a_start_asks_what_it_waits_for() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("dispatch/src/decide");
    let mut all = vec![root.with_extension("rs")];
    sources(&root, &mut all);
    let text = all.iter().map(|p| fs::read_to_string(p).unwrap());
    let text = text.map(|t| product_code(&t)).collect::<String>();
    let mut makers = Vec::new();
    // From one function to the next.
    for f in text
        .split("\n    fn ")
        .flat_map(|f| f.split("\n    pub(super) fn "))
    {
        let name = f.split('(').next().unwrap().trim().to_string();
        if f.contains("Some(Start {") || f.contains(" = Start {") {
            assert!(f.contains("waits_outside("), "{name}");
            makers.push(name);
        }
    }
    makers.sort();
    assert_eq!(
        makers,
        ["owed_start", "refresh_ok", "retry_start", "start_of"]
    );
}
