//! The law of the table: a file of the folder has a row.
//!
//! In Rust the type holds it. A path in the folder comes from a `Folder` and
//! a row, and the compiler refuses a name joined onto a `Folder` and the
//! folder's own name outside kept.rs. The law reads the sources as text for
//! the ways around the type: the folder's name written out, the path of a
//! row's file turned into another in the same statement, and each use of
//! `bare_path`, which is counted here by file.
//!
//! In the shell, the units, the manual and the instances it is a search of
//! the text, quotes taken off: every name after `.config/tehas/`, after the
//! instance directory, and after a variable that holds either.
//!
//! It does not see:
//! - a name joined onto a path that has left the type: one a counted
//!   `bare_path` handed on, one read from TEHAS_INSTANCE_DIR in Rust, or the
//!   parent of a row's file taken in a later statement;
//! - the folder's name put together from pieces when the program runs;
//! - in the shell, a file written after a `cd` into the folder, a variable
//!   set by `read`, an argument or a function, and a name that is itself a
//!   variable;
//! - a file a program outside this repository writes.

use super::*;
use regex::Regex;
use std::collections::BTreeSet;
use std::process::Command;

/// Written after the folder's name in a page, and no file: an instance
/// directory of a person's own.
const FOLDERS: [&str; 1] = ["instance"];

/// Who asks for the folder itself, how often, and what for. A new use is
/// read by a person: the path it gives joins any name.
const BARE: [(&str, usize); 5] = [
    // The instance directory, set in the environment for what is started.
    ("console/core/src/settings/load.rs", 1),
    // The folder a refused file is in, named and asked for its owner.
    ("console/ops/src/update/findings.rs", 2),
    // The instance directory, for its annexes and its vouched set, and to
    // find the door of the instance's operator.
    ("console/ops/src/plugin.rs", 3),
    // The two folders made and named, and the instance's kept for the steps.
    ("console/ops/src/setup.rs", 9),
    // The folder named and asked for its mode.
    ("console/plugin-gate/src/main.rs", 2),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The files of the repository the law reads: tracked by git, or all under
/// the folders where the sources came without it.
fn sources() -> Vec<String> {
    let find = [
        "find",
        "console",
        "host",
        "lib",
        "libexec",
        "bin",
        "instances",
        "scripts",
        "install.sh",
        "bootstrap.sh",
        "-name",
        "target",
        "-prune",
        "-o",
        "-type",
        "f",
        "-print",
    ];
    let out = Command::new(find[0])
        .args(&find[1..])
        .current_dir(root())
        .output()
        .expect("find runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.lines()
        .filter(|f| !test_source(f))
        .filter(|f| {
            let name = f.rsplit('/').next().unwrap_or("");
            [".rs", ".sh", ".md", ".env", ".service"]
                .iter()
                .any(|end| name.ends_with(end))
                || !name.contains('.') && !f.starts_with("console/")
        })
        .map(str::to_string)
        .collect()
}

/// A Rust file of tests alone: by a folder of its path or by its own name,
/// each read whole.
fn test_source(file: &str) -> bool {
    let Some(path) = file.strip_suffix(".rs") else {
        return false;
    };
    let Some((_, at)) = path.split_once("/src/") else {
        return true;
    };
    at.split('/').any(|part| {
        [
            "test", "tests", "testdir", "testenv", "testing", "laws", "fuzz", "fixtures",
        ]
        .contains(&part)
            || part.ends_with("_tests")
            || part.ends_with("_laws")
    })
}

/// The text before a file's own test module.
fn shipped(text: &str) -> &str {
    let tests = Regex::new(r"#\[cfg\(test\)\]\s*mod \w+ \{").unwrap();
    tests.find(text).map_or(text, |at| &text[..at.start()])
}

/// The names `text` uses in the folder.
fn names(file: &str, text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut add = |pattern: &str, text: &str| {
        let name = Regex::new(&format!("{pattern}/+([A-Za-z0-9_][A-Za-z0-9_.-]*)")).unwrap();
        for at in name.captures_iter(text) {
            found.insert(at[1].trim_end_matches('.').to_string());
        }
    };
    if file.ends_with(".rs") {
        add(r"\.config/tehas", text);
        return found;
    }
    let text = &text.replace(['"', '\''], "");
    add(r"\.config\}?/tehas", text);
    add(r"\$\(tehas_instance_dir\)", text);
    for variable in holders(text) {
        add(&format!(r"\$(?:\{{{variable}\b[^}}]*\}}|{variable})"), text);
    }
    found
}

/// The variables of a shell text that hold the folder or the instance
/// directory: those set to it, and those set to one that holds it.
fn holders(text: &str) -> BTreeSet<String> {
    let set = Regex::new(r"\b([A-Za-z_][A-Za-z0-9_]*)=(\S+)").unwrap();
    let folder = Regex::new(r"(?:\.config\}?/tehas\}?|\$\(tehas_instance_dir\))/?$").unwrap();
    let variable = Regex::new(r"^\$\{?([A-Za-z_][A-Za-z0-9_]*)\}?/?$").unwrap();
    let mut found = BTreeSet::from(["TEHAS_INSTANCE_DIR".to_string()]);
    loop {
        let before = found.len();
        for at in set.captures_iter(text) {
            let value = at[2].trim_end_matches(';');
            if folder.is_match(value)
                || variable
                    .captures(value)
                    .is_some_and(|v| found.contains(&v[1]))
            {
                found.insert(at[1].to_string());
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// The ways around the type a Rust text takes, but for `bare_path`.
fn around(text: &str) -> Vec<String> {
    let turned = Regex::new(
        r"kept::[A-Z][A-Z_]*\b[^;{}]*?\.(?:with_file_name|with_extension|parent|join)\(",
    )
    .unwrap();
    let by_hand = text.lines().filter(|line| {
        !line.trim_start().starts_with("//")
            && line
                .replace("~/.config/tehas", "")
                .contains(".config/tehas")
    });
    by_hand
        .map(|line| line.trim().to_string())
        .chain(turned.find_iter(text).map(|at| at.as_str().to_string()))
        .collect()
}

fn strangers(file: &str, text: &str) -> Vec<String> {
    names(file, text)
        .into_iter()
        .filter(|name| known(name).is_none() && !FOLDERS.contains(&name.as_str()))
        .collect()
}

#[test]
fn every_name_the_sources_use_in_the_folder_has_a_row() {
    let files = sources();
    let mut seen = BTreeSet::new();
    let mut bad = Vec::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(root().join(file)) else {
            continue;
        };
        let text = if file.ends_with(".rs") {
            shipped(&text)
        } else {
            &text
        };
        seen.extend(names(file, text));
        bad.extend(
            strangers(file, text)
                .into_iter()
                .map(|name| format!("{file}: {name}")),
        );
    }
    // The reach of the scan itself: the shell's, the manual's and Rust's.
    for name in ["adapter-sock.env", "deploy_key", "env", "instance.env"] {
        assert!(
            seen.contains(name),
            "the scan of {} files lost {name}",
            files.len()
        );
    }
    assert!(
        bad.is_empty(),
        "a file of ~/.config/tehas with no row in console/core/src/kept.rs, which says what it holds: {bad:#?}"
    );
}

#[test]
fn the_law_sees_a_new_writer_in_the_shell_in_each_form() {
    for text in [
        "printf '%s\\n' \"$token\" >\"$HOME/.config/tehas/fresh-token\"\n",
        "conf=$HOME/.config/tehas; printf '%s' \"$token\" >\"$conf/fresh-token\"\n",
        "conf=\"$HOME/.config/tehas\"\nat=${conf}\nprintf x >\"${at}/fresh-token\"\n",
        "printf '%s' \"$token\" >\"$HOME\"/.config/tehas/\"fresh-token\"\n",
        "cat >'/home/x/.config/tehas/fresh-token'\n",
        "cat >\"${XDG_CONFIG_HOME:-$HOME/.config}/tehas/fresh-token\"\n",
        "cat >\"$(tehas_instance_dir)/fresh-token\"\n",
        "local dir=${1:-$HOME/.config/tehas}\ncat >\"${dir:?}/fresh-token\"\n",
        "instance=$TEHAS_INSTANCE_DIR\ncat >\"$instance/fresh-token\"\n",
    ] {
        assert_eq!(strangers("install.sh", text), ["fresh-token"], "{text}");
    }
    // Another folder's variable is not the folder's.
    let other = "conf=$HOME/.config/other\ncat >\"$conf/fresh-token\"\n";
    assert!(strangers("install.sh", other).is_empty());
}

/// What the compiler lets pass. The forms that join a name onto the folder
/// itself, `kept::dir(home).join(name)` and a constant in the place of the
/// name, do not build: `Folder` has no `join`.
#[test]
fn the_law_sees_each_way_around_the_type() {
    for text in [
        "fs::write(home.join(\".config/tehas/fresh-token\"), t);\n",
        "let at = home.join(\".config/tehas\");\n",
        "format!(\"{}/.config/tehas/fresh-token\", home)\n",
        "fs::write(kept::ENV.of_home(h).with_file_name(\"fresh-token\"), t);\n",
        "let at = folder.file(kept::ENV)\n    .parent()\n    .map(|dir| dir.join(FRESH));\n",
    ] {
        assert_eq!(around(text).len(), 1, "{text}");
    }
    let table = "let env = folder.file(kept::ENV);\nlet at = other.join(\"x\");\n// .config/tehas\nsay(\"see ~/.config/tehas\");\n";
    assert!(around(table).is_empty());
}

#[test]
fn no_rust_source_goes_around_the_type() {
    let mut bad = Vec::new();
    let mut bare = Vec::new();
    for file in sources() {
        if !file.ends_with(".rs") || file == "console/core/src/kept.rs" {
            continue;
        }
        let text = std::fs::read_to_string(root().join(&file)).unwrap();
        let text = shipped(&text);
        bad.extend(around(text).into_iter().map(|at| format!("{file}: {at}")));
        let uses = text.matches("bare_path").count();
        if uses > 0 {
            bare.push((file, uses));
        }
    }
    assert!(
        bad.is_empty(),
        "take the path from tehas_core::kept::Folder and a row: {bad:#?}"
    );
    bare.sort();
    let mut known: Vec<(String, usize)> = BARE
        .iter()
        .map(|(file, n)| (file.to_string(), *n))
        .collect();
    known.sort();
    assert_eq!(bare, known, "who asks for the folder itself, see BARE");
}

/// The folder's name is this module's alone, or the type holds nothing.
#[test]
fn the_folders_name_is_not_public() {
    let source = include_str!("../kept.rs");
    assert!(source.contains("\nconst DIR: &str = \".config/tehas\";"));
    let public =
        Regex::new(r"pub (?:const )?fn (\w+)\([^)]*\) -> (?:PathBuf|&Path|&str|&'static str)")
            .unwrap();
    let gives: Vec<&str> = public
        .captures_iter(source)
        .map(|at| at.get(1).unwrap().as_str())
        .collect();
    assert_eq!(gives, ["name", "within", "of_home", "file", "bare_path"]);
}

#[test]
fn a_file_of_tests_is_known_by_whole_names() {
    for file in [
        "console/dispatch/src/gatestep.rs",
        "console/ops/src/latest.rs",
        "console/core/src/contests/list.rs",
    ] {
        assert!(!test_source(file), "{file}");
    }
    for file in [
        "console/tests/it/mask_kept.rs",
        "console/core/src/kept/tests.rs",
        "console/core/src/mask/kept_tests.rs",
        "console/dispatch/src/apply_tests/owed.rs",
    ] {
        assert!(test_source(file), "{file}");
    }
    let read = sources();
    assert!(read.iter().any(|f| f == "console/dispatch/src/gatestep.rs"));
}

#[test]
fn every_row_is_in_the_table_once() {
    let source = include_str!("../kept.rs");
    let rows = source.matches(": Kept = Kept::new(").count();
    assert_eq!(rows, FILES.len(), "a row is left out of FILES");
    let names: BTreeSet<&str> = FILES.iter().map(Kept::name).collect();
    assert_eq!(names.len(), FILES.len());
}

/// A file the factory still opens under its older name has a row by that
/// name, which holds the same.
#[test]
fn an_older_name_has_a_row_that_holds_the_same() {
    let mut pairs = 0;
    for row in crate::carry::text_rows() {
        if let Some(new) = known(row.new) {
            let old = known(row.old).unwrap_or_else(|| panic!("no row for {}", row.old));
            assert_eq!(old.holds(), new.holds(), "{}", row.old);
            pairs += 1;
        }
    }
    assert_eq!(pairs, 3);
}
