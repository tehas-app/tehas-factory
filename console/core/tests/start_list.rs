//! The start list of the shipped programs: `scripts/start-list.py` reads
//! the constructions that can start a process outside the tests, the
//! xtask and the scripts outside the release, counts them per file, and
//! names every file against the pinned table `.tehas/start-list.toml`,
//! which carries the count and one line of why each. A place that appears
//! without its line, a file holding more or fewer starts than its pinned
//! count, and a line whose place starts nothing any more, all fail here.
//! Its gh list, the table's `[gh]` part, names the places that can start
//! gh or call GitHub's API, in the Rust and the shell of the release, and
//! fails the same way. The words of the check are the script's; this is
//! the wire that makes the suite say them.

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

/// A program run to its end, refused unless it ends 0. git has none of the machine's
/// settings from here: the shared maker is behind a feature that this crate, tested
/// alone, does not have.
fn ran(program: &str, args: &[&str]) -> std::process::Output {
    let out = std::process::Command::new(program)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("the program runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

/// A tree of git that holds these files, each added.
fn tree(name: &str, files: &[(&str, &str)]) -> tehas_core::testdir::TestDir {
    let d = tehas_core::testdir::TestDir::new(name);
    for (file, text) in files {
        let place = d.join(file);
        if let Some(dir) = place.parent() {
            std::fs::create_dir_all(dir).expect("the folder is made");
        }
        std::fs::write(place, text).expect("the file is written");
    }
    let root = d.path().to_str().expect("the path is plain text");
    ran("git", &["init", "-q", root]);
    ran("git", &["-C", root, "add", "-A"]);
    d
}

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/start-list.py");

/// The check in the tree at `root`, with these words after its own.
fn check(root: &std::path::Path, words: &[&str]) -> std::process::Output {
    let root = root.to_str().expect("the path is plain text");
    std::process::Command::new("python3")
        .args(["-I", SCRIPT, "--root", root])
        .args(words)
        .output()
        .expect("python3 runs the start list check")
}

/// What `--list` names in a tree that holds these files.
fn listed(name: &str, files: &[(&str, &str)]) -> String {
    let d = tree(name, files);
    let out = check(d.path(), &["--list"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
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

/// A place of gh is a start that names gh, and a line of the release's
/// shell that names gh's program. A start that only refuses gh, a test, a
/// comment, a file of no shell and a page of the manual are none. The
/// other forms the check reads, a file that names GitHub's API and a
/// shell line that gives gh its words, are held by the law above on the
/// tree itself, whose gh list names a place of each.
#[test]
fn a_place_of_gh_is_named_in_the_rust_and_the_shell_of_the_release() {
    let said = listed(
        "start-list-gh",
        &[
            (
                "asks.rs",
                "fn ask(w: &[String]) { call::run(\"gh\", w, B); }\n",
            ),
            (
                "refuses.rs",
                "fn run(p: &str) {\n    if p == \"gh\" {\n        return;\n    }\n    Command::new(p);\n}\n",
            ),
            (
                "tested.rs",
                "fn git() { Command::new(\"git\"); }\n#[cfg(test)]\nmod tests {\n    fn gh() { call::run(\"gh\", &[], B); }\n}\n",
            ),
            (
                "bin/tool",
                "#!/usr/bin/env bash\n# not $HOME/bin/gh here\nexec \"$HOME/bin/gh\" \"$@\"\n",
            ),
            ("lib/fetch.sh", "install -m 755 x \"$HOME/bin/gh\"\n"),
            ("host/docs/page.md", "exec \"$HOME/bin/gh\"\n"),
            ("host/plain", "exec \"$HOME/bin/gh\"\n"),
        ],
    );
    assert_eq!(
        said,
        "1\tasks.rs\n1\trefuses.rs\n1\ttested.rs\n\
         gh\t1\tasks.rs\ngh\t1\tbin/tool\ngh\t1\tlib/fetch.sh\n"
    );
}

/// A place of gh that `[gh]` does not name fails, and so does a count of
/// it that the place no longer holds; named with its count, it holds.
#[test]
fn a_place_of_gh_fails_until_the_gh_list_names_it_with_its_count() {
    let asks = "fn ask(w: &[String]) { call::run(\"gh\", w, B); }\n";
    let starts = "\"asks.rs\" = { count = 1, why = \"asks gh\" }\n";
    let said = |name: &str, gh: &str| {
        let table = format!("{starts}{gh}");
        let d = tree(
            name,
            &[("asks.rs", asks), (".tehas/start-list.toml", &table)],
        );
        let out = check(d.path(), &[]);
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (code, err) = said("start-list-gh-new", "");
    assert_eq!(code, Some(1));
    assert!(
        err.contains("asks.rs can start gh or call GitHub's API and [gh] does not name it"),
        "{err}"
    );
    let (code, err) = said(
        "start-list-gh-more",
        "[gh]\n\"asks.rs\" = { count = 2, why = \"asks gh\" }\n",
    );
    assert_eq!(code, Some(1));
    assert!(
        err.contains("asks.rs holds 1 places of gh and the table pins 2: take the number down"),
        "{err}"
    );
    let (code, err) = said(
        "start-list-gh-named",
        "[gh]\n\"asks.rs\" = { count = 1, why = \"asks gh\" }\n",
    );
    assert_eq!(code, Some(0), "{err}");
}

/// A read of what a program prints is a place, whatever way it is read after: its
/// whole output taken, a pipe given for it, or a pipe made. The pipe of a standard
/// input, a test and a comment are none, and neither are the two files that hold the
/// shared reads.
#[test]
fn a_read_of_what_a_program_prints_is_a_place() {
    let said = listed(
        "start-list-reads",
        &[
            ("all.rs", "fn a() {\n    cmd\n        .output()\n        .ok();\n}\n"),
            (
                "piped.rs",
                "fn a() {\n    cmd.stdin(Stdio::piped())\n        .stdout(Stdio::piped())\n        .stderr(process::Stdio::piped());\n}\n",
            ),
            ("named.rs", "fn a() {\n    let to = Stdio::piped();\n}\n"),
            (
                "shipped.rs",
                "#[cfg(not(test))]\nfn a() {\n    Command::output(&mut cmd);\n}\n",
            ),
            ("made.rs", "fn a() {\n    let (from, to) = std::io::pipe()?;\n}\n"),
            (
                "none.rs",
                "// cmd.output()\nfn a() {\n    cmd.stdin(Stdio::piped()).status();\n}\n#[cfg(test)]\nmod tests {\n    fn b() { cmd.output(); }\n}\n",
            ),
            ("console/core/src/call.rs", "fn a() {\n    cmd.output();\n}\n"),
            ("console/core/src/git_call.rs", "fn a() {\n    cmd.output();\n}\n"),
        ],
    );
    assert_eq!(
        said,
        "reads\t1\tall.rs\nreads\t1\tmade.rs\nreads\t1\tnamed.rs\nreads\t2\tpiped.rs\n\
         reads\t1\tshipped.rs\n"
    );
}

/// A new read fails until it goes through the shared ones or `[reads]` names it with
/// its count, and a line that names none any more fails too.
#[test]
fn a_new_read_of_a_program_fails_until_the_reads_list_names_it() {
    let reads = "fn a() {\n    cmd.output();\n}\n";
    let said = |name: &str, file: &str, table: &str| {
        let d = tree(
            name,
            &[("reads.rs", file), (".tehas/start-list.toml", table)],
        );
        let out = check(d.path(), &[]);
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        (out.status.code(), err)
    };
    let row = |count: u32| format!("[reads]\n\"reads.rs\" = {{ count = {count}, why = \"id\" }}\n");
    let (code, err) = said("start-list-reads-new", reads, "");
    assert_eq!(code, Some(1));
    assert!(
        err.contains("reads.rs reads what a program prints"),
        "{err}"
    );
    let (code, err) = said("start-list-reads-named", reads, &row(1));
    assert_eq!(code, Some(0), "{err}");
    let twice = format!("{reads}{}", reads.replace("a()", "b()"));
    let (code, err) = said("start-list-reads-more", &twice, &row(1));
    assert_eq!(code, Some(1));
    assert!(err.contains("a new read in a file"), "{err}");
    let (code, err) = said("start-list-reads-gone", "fn a() {}\n", &row(1));
    assert_eq!(code, Some(1));
    assert!(err.contains("take its line"), "{err}");
}
