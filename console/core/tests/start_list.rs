//! The start list of the shipped programs: `scripts/start-list.py` reads
//! the constructions that can start a process outside the tests, the
//! xtask and the scripts outside the release, counts them per file, and
//! names every file against the pinned table `.tehas/start-list.toml`,
//! which carries the count and one line of why each. A place that appears
//! without its line, a file holding more or fewer starts than its pinned
//! count, and a line whose place starts nothing any more, all fail here.
//! The words of the check are the script's; this is the wire that makes
//! the suite say them.

use tehas_core::testing::GIT_BIN;

#[test]
fn the_start_list_holds_every_place_that_can_start_a_process() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|console| console.parent())
        .expect("the workspace root stands above the core");
    let said = std::process::Command::new("python3")
        .args(["-I", "scripts/start-list.py"])
        .current_dir(root)
        .output()
        .expect("python3 runs the start list check");
    assert!(
        said.status.success(),
        "the start list says: {}",
        String::from_utf8_lossy(&said.stderr)
    );
}

/// What `--list` names in a tree that holds these files.
fn listed(name: &str, files: &[(&str, &str)]) -> String {
    let d = tehas_core::testdir::TestDir::new(name);
    let run = |program: &str, args: &[&str]| {
        let out = std::process::Command::new(program)
            .args(args)
            .output()
            .expect("the program runs");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let root = d.path().to_str().expect("the path is plain text");
    for (file, text) in files {
        std::fs::write(d.join(file), text).expect("the file is written");
    }
    run(GIT_BIN, &["init", "-q", root]);
    run(GIT_BIN, &["-C", root, "add", "-A"]);
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/start-list.py");
    run("python3", &["-I", script, "--root", root, "--list"])
}

/// A run road named in a grouped import is a place as one named alone is,
/// on one line or on several; a group that names none is no place.
#[test]
fn a_run_road_in_a_grouped_import_is_a_place() {
    let said = listed(
        "start-list-grouped",
        &[
            ("alone.rs", "use tehas_core::call::run_full;\n"),
            ("line.rs", "use tehas_core::call::{run_full, GRACE};\n"),
            ("last.rs", "use crate::{call::{GRACE, run}, home};\n"),
            (
                "several.rs",
                "pub use tehas_core::call::{\n    gh_why, // a run_ word\n    wait,\n    run_quiet,\n};\n",
            ),
            (
                "none.rs",
                "use tehas_core::call::{\n    gh_why, // run_full\n    runs_of,\n};\nfn run() {}\n",
            ),
            (
                "gated.rs",
                "#[cfg(test)]\nmod tests {\n    use crate::call::{run, GRACE};\n}\n",
            ),
        ],
    );
    assert_eq!(said, "1\talone.rs\n1\tlast.rs\n1\tline.rs\n1\tseveral.rs\n");
}
