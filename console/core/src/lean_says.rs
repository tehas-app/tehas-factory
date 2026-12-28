//! What the lean driver cannot deliver of a `pi-spec v1` block, said while a
//! person can still change the text: under a drafted plan, and with the start
//! of a cycle. It only says: no start is refused for it, and the fields stay
//! pi-rukas's to judge.
//!
//! The paths are pi-rukas's own rule for the test files a lean run may not
//! keep: `directTestFileProblem` in `extension/src/lean-direct-fold.ts` of
//! v3.0.0, with its document exception. The test folders a project names in
//! `.pi/work.json` are not read here. In a criterion's prose few false alarms
//! matter more than every wording, so a sentence is named only when it asks
//! for a test and says such a place.

use crate::plan::{spec_text, text_of};
use serde_json::Value;

/// Whether pi-rukas takes back the test files a lean run writes. It goes, with
/// what `lib/issue-brief.md`, `lib/refine-brief.md` and the manual say of it,
/// the day pi-rukas keeps them (trail-openers/pi-rukas#3115).
const TAKES_TESTS_BACK: bool = true;

/// What stands in for [`warning`] where there is no room for its lines. The
/// comment of a cycle's start has room for them.
pub const SHORT: &str = "The lean driver cannot deliver all of the `pi-spec v1` block as it is written. The comment of a cycle's start says what.";

/// The most lines one block gets; the rest are counted.
const MOST_LINES: usize = 5;
/// The most characters of a path that are repeated, and of a criterion's id.
const PATH_MAX: usize = 100;
const ID_MAX: usize = 8;
/// The most characters of a criterion and paths of a scope that are read.
const TEXT_MAX: usize = 4_000;
const PATHS_MAX: usize = 200;

/// What a person reads of the block in `body`: a sentence and a line for each
/// criterion, the scope and the size where there is something to say, or
/// nothing. Of the block it repeats only ids and paths of plain characters,
/// so none of its markup reaches a comment; the writer masks it.
pub fn warning(body: &str) -> Option<String> {
    let spec: Value = serde_json::from_str(&spec_text(body)?).ok()?;
    let mut lines = Vec::new();
    // First, so the count of lines never leaves it out.
    if spec.get("size").and_then(Value::as_str) == Some("L") {
        lines.push(
            "- The size is `L`, too large for one run: the driver refuses it. Split the issue."
                .to_string(),
        );
    }
    // The paths the criteria named, and whether the last criterion did.
    let mut named: Vec<String> = Vec::new();
    let mut before = false;
    let criteria = spec.get("criteria").and_then(Value::as_array);
    for (i, c) in criteria.into_iter().flatten().enumerate() {
        let text: String = text_of(c.get("text")).chars().take(TEXT_MAX).collect();
        let place = test_place(&text, before).filter(|_| TAKES_TESTS_BACK);
        before = place.is_some();
        let mut line = String::new();
        if let Some(place) = place {
            line += &format!(" {} be missing and the pull request can stay a draft for it. Write what can be seen to happen, or ask for a test beside the source.", asks(&place));
            named.push(place);
        }
        if c.get("verify").and_then(Value::as_str) == Some("manual") {
            line += if line.is_empty() {
                " is"
            } else {
                " It is also"
            };
            line += " `manual`: the run cannot check it, so the pull request stays a draft. Write `test`, or `command` with the command that checks it.";
        }
        if !line.is_empty() {
            lines.push(format!("- {}{line}", id_of(&text_of(c.get("id")), i + 1)));
        }
    }
    let paths: Vec<String> = spec
        .pointer("/scope/paths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(PATHS_MAX)
        .filter_map(|p| p.as_str().map(|p| p.trim().to_string()))
        .filter(|p| TAKES_TESTS_BACK && taken_back(p) && !named.contains(p))
        .collect();
    if let Some(first) = paths.first() {
        let place = match (plain(first), paths.len()) {
            (None, _) => String::new(),
            (Some(p), 1) => format!(" in {p}"),
            (Some(p), n) => format!(" in {p} and {} more", n - 1),
        };
        lines.push(format!("- The scope names tests{place}: changes to them will be taken back, and where the issue cannot be done without them it ends with a person. Take them out of the scope, or change them yourself."));
    }
    if lines.is_empty() {
        return None;
    }
    let left = lines.len().saturating_sub(MOST_LINES);
    lines.truncate(MOST_LINES);
    if left > 0 {
        lines.push(format!("- And {left} more of this kind."));
    }
    Some(format!(
        "The lean driver cannot deliver all of the `pi-spec v1` block as it is written:\n\n{}",
        lines.join("\n")
    ))
}

/// The criterion's id where it is one word of letters and digits, else its
/// place in the list.
fn id_of(id: &str, nth: usize) -> String {
    let plain = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if plain && id.len() <= ID_MAX {
        id.to_string()
    } else {
        format!("Criterion {nth}")
    }
}

/// A path as a line repeats it, or nothing where it is long or holds a
/// character that could be more than a path.
fn plain(path: &str) -> Option<String> {
    let ok = |b: u8| b.is_ascii_alphanumeric() || b"/._-*".contains(&b);
    (!path.is_empty() && path.len() <= PATH_MAX && path.bytes().all(ok))
        .then(|| format!("`{path}`"))
}

/// What the criterion does with the place, up to "will". A file that only
/// its name makes a test file may be a script: nobody says that it is a test.
fn asks(place: &str) -> String {
    let by_name = !place.split('/').any(is_test_folder);
    let (does, what) = match plain(place) {
        Some(p) if by_name => (format!("names the test file {p}"), "the change"),
        Some(p) => (format!("asks for a test at {p}"), "the test"),
        None => ("asks for a test in a tests folder".to_string(), "the test"),
    };
    format!("{does}. The driver takes back what a run writes there, so {what} will")
}

/// Where a criterion asks for a test that is taken back: the path, or nothing
/// between its quotes when the words name a tests folder without one. `before`
/// says that the criterion before this one named such a place, which is what
/// "the same file" then means.
fn test_place(text: &str, before: bool) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .split_inclusive(|w| {
            w.trim_end_matches(['`', '"', '\'', ')'])
                .ends_with(['.', ';', '?', '!'])
        })
        .find_map(|sentence| place_in(sentence, before))
}

fn place_in(sentence: &[&str], before: bool) -> Option<String> {
    let bare: Vec<&str> = sentence.iter().map(|w| bare(w)).collect();
    let low: Vec<String> = bare.iter().map(|w| w.to_lowercase()).collect();
    let is = |i: usize, of: &[&str]| low.get(i).is_some_and(|w| of.contains(&w.as_str()));
    let any = |of: &[&str]| (0..low.len()).any(|i| is(i, of));
    // Tests that are there, or that nobody asks for.
    let denied = (0..low.len()).any(|i| {
        (is(i, &["no", "without", "existing", "present", "old"])
            && (is(i + 1, TESTS) || is(i + 2, TESTS)))
            || is(i, &["none"])
            || (is(i, &["not"]) && is(i + 1, &["in", "at", "under"]))
            || (is(i, &["beside"]) && (is(i + 1, &["source"]) || is(i + 2, &["source"])))
    });
    let holds = any(&["tests", "cases"])
        && any(&["pass", "stay", "still", "remain", "unchanged"])
        && !any(&["new", "a", "test"]);
    if denied || holds || !any(TESTS) {
        return None;
    }
    let path = (0..bare.len()).find(|&i| {
        let not = i > 0 && is(i - 1, &["not"]);
        !not && reads_as_path(bare[i]) && taken_back(bare[i])
    });
    if let Some(i) = path {
        return Some(bare[i].to_string());
    }
    let folder = (0..low.len()).any(|i| {
        is(i, &["test", "tests", "__tests__"])
            && is(i + 1, &["folder", "directory", "folders", "directories"])
            && (i.saturating_sub(4)..i).any(|j| is(j, &["in", "into", "under", "inside"]))
            && (0..i).any(|j| is(j, TESTS))
    });
    let same = before && (0..low.len()).any(|i| is(i, &["same"]) && is(i + 1, &["file"]));
    (folder || same).then(String::new)
}

/// The words that ask for a test. A path is none of them.
const TESTS: &[&str] = &["test", "tests", "tested", "case", "cases", "law", "laws"];

/// A word without the quotes, brackets and stops around it.
fn bare(word: &str) -> &str {
    let quotes = |c: char| "`'\"()[]{}<>*,:;!?".contains(c);
    let w = word.trim_matches(quotes).trim_end_matches('.');
    let w = w.trim_matches(quotes);
    w.strip_prefix("./").unwrap_or(w)
}

/// Whether a word of prose is a path and not two words with a slash, an
/// address, or the name of a setting such as `verify.test`.
fn reads_as_path(word: &str) -> bool {
    if word.contains("://") {
        return false;
    }
    let base = word.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let ext = base.rsplit_once('.').map(|(_, ext)| ext);
    let file = ext.is_some_and(|e| !e.is_empty() && !TEST_WORDS.iter().any(|t| same(t, e)));
    match word.matches('/').count() {
        0 => file,
        1 => file || word.ends_with('/') || is_test_folder(base),
        _ => true,
    }
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

const TEST_WORDS: [&str; 4] = ["test", "tests", "spec", "specs"];

/// `SELF_TEST_DIR`: a folder whose name is a test folder's.
fn is_test_folder(name: &str) -> bool {
    same(name, "__tests__") || TEST_WORDS.iter().any(|t| same(t, name))
}

/// Whether pi-rukas takes back what a run writes at `path`, a file or a folder
/// as a scope names one.
fn taken_back(path: &str) -> bool {
    let path = path.strip_prefix("./").unwrap_or(path);
    let folder = path.trim_end_matches('/');
    let mut dirs: Vec<&str> = folder.split('/').collect();
    let base = dirs.pop().unwrap_or("");
    // A name with no stop in it, or with a slash after it, is a folder's: of
    // documents, when a page in it would be one.
    let file = base.contains('.') && !path.ends_with('/');
    let document = if file {
        is_document(&dirs, base)
    } else {
        is_document(&[dirs.as_slice(), &[base]].concat(), "page.md")
    };
    // `TEST_BASENAME`: test or spec as a part of a file's own name. A
    // folder is a test folder only by its whole name.
    let named = file
        && base
            .split(['.', '_', '-'])
            .any(|part| TEST_WORDS.iter().any(|t| same(t, part)));
    let inside = is_test_folder(base) || dirs.iter().any(|d| is_test_folder(d));
    // `SELF_TEST_SUPPORT`.
    let low = base.to_ascii_lowercase();
    let support = low == "conftest.py"
        || low.ends_with(".snap")
        || low.split_once(".cy.").is_some_and(|(_, e)| !e.is_empty());
    (!document && (named || inside)) || (file && support)
}

/// `isDocument`: prose at the root or under a documentation folder, and in no
/// folder of tests or of their data.
fn is_document(dirs: &[&str], base: &str) -> bool {
    const PROSE: [&str; 7] = ["md", "mdx", "markdown", "rst", "adoc", "asciidoc", "org"];
    const DOCS: [&str; 7] = ["doc", "docs", "documentation", "adr", "adrs", "rfc", "rfcs"];
    const DATA: [&str; 16] = [
        "test",
        "tests",
        "doctest",
        "doctests",
        "testdata",
        "testcase",
        "testcases",
        "e2e",
        "fixture",
        "fixtures",
        "snapshot",
        "snapshots",
        "golden",
        "goldens",
        "cassette",
        "cassettes",
    ];
    let is = |of: &[&str], w: &str| of.iter().any(|o| same(o, w));
    let prose = base.rsplit_once('.').is_some_and(|(_, e)| is(&PROSE, e));
    let data = dirs
        .iter()
        .any(|d| d.split(['.', '_', '-']).any(|part| is(&DATA, part)));
    let place = dirs.is_empty()
        || dirs
            .iter()
            .enumerate()
            .take_while(|(i, _)| *i == 0 || !is(&["spec", "specs"], dirs[i - 1]))
            .any(|(i, d)| {
                is(&DOCS, d)
                    || (same(d, "architecture")
                        && dirs.get(i + 1).is_some_and(|n| same(n, "decisions")))
            });
    prose && place && !data
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn block(spec: impl std::fmt::Display) -> String {
        format!("Why.\n\n```pi-spec v1\n{spec}\n```\n")
    }

    fn of(texts: &[&str], paths: &[&str]) -> Option<String> {
        let criteria: Vec<Value> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| json!({"id": format!("AC{}", i + 1), "text": t, "verify": "test"}))
            .collect();
        warning(&block(
            json!({"problem": "p", "criteria": criteria, "scope": {"paths": paths}, "size": "S"}),
        ))
    }

    /// The criteria of the run this was seen in.
    const SOCK: [&str; 3] = [
        "Started with TEHAS_ADAPTER_SOCK_DIR set but empty, or of white space alone, tehas-adapter ends with 78 before it binds a socket, and its line on stderr says `TEHAS_ADAPTER_SOCK_DIR is set but empty`. Today the value reads as unset. A test in console/adapter/tests/adapter_host_laws.rs that starts the program shows it.",
        "Started with TEHAS_ADAPTER_SOCK_DIR set to bytes that are no UTF-8, tehas-adapter ends with 78 before it binds a socket, and its line on stderr says `TEHAS_ADAPTER_SOCK_DIR is not readable as text`. A test in the same file shows it.",
        "With TEHAS_ADAPTER_SOCK_DIR not set the host derives the directory from its account's name as before, and the other settings of white space alone still read as unset. The existing tests of console/adapter pass unchanged.",
    ];

    #[test]
    fn a_criterion_that_asks_for_a_test_in_a_tests_folder_is_named() {
        let paths = [
            "console/adapter/src/config.rs",
            "console/adapter/tests/adapter_host_laws.rs",
            "changelog.d",
        ];
        assert_eq!(
            of(&SOCK, &paths).unwrap(),
            "The lean driver cannot deliver all of the `pi-spec v1` block as it is written:\n\n\
             - AC1 asks for a test at `console/adapter/tests/adapter_host_laws.rs`. The driver takes back what a run writes there, so the test will be missing and the pull request can stay a draft for it. Write what can be seen to happen, or ask for a test beside the source.\n\
             - AC2 asks for a test in a tests folder. The driver takes back what a run writes there, so the test will be missing and the pull request can stay a draft for it. Write what can be seen to happen, or ask for a test beside the source."
        );
    }

    #[test]
    fn the_wordings_that_ask_for_such_a_test_are_named() {
        for text in [
            "A test in the tests folder shows it.",
            "It ends 1. New tests under the crate's `tests` directory show it.",
            "`test/work_test.sh` (new) has a case that sends no flag.",
            "A case in src/parse.test.ts reads the empty file.",
            "A test in console/a/tests/b.rs shows that the file is unchanged.",
        ] {
            assert!(of(&[text], &[]).is_some(), "{text}");
        }
    }

    #[test]
    fn a_scope_of_test_files_is_named_in_one_line() {
        let said = of(
            &["The tests and the sample api/refresh.failed.json say the new one, and no test is taken out."],
            &["console/dispatch/tests/dispatch_refresh.rs", "test/", "api/refresh.failed.json"],
        );
        assert_eq!(
            said.unwrap().split_once("\n\n").unwrap().1,
            "- The scope names tests in `console/dispatch/tests/dispatch_refresh.rs` and 1 more: changes to them will be taken back, and where the issue cannot be done without them it ends with a person. Take them out of the scope, or change them yourself."
        );
    }

    #[test]
    fn harmless_wordings_say_nothing() {
        let texts = [
            "The existing tests pass.",
            "The existing tests in console/adapter/tests pass unchanged.",
            "The tests in console/adapter/tests still pass.",
            "Tests beside the source show it.",
            "A test beside the source of console/core/src/plan.rs holds it, not in console/core/tests/.",
            "A law in console/core/src/plan_laws.rs holds it.",
            "A test in the same file shows it.",
            "No test in console/core/tests/ is needed.",
            "The spec is docs/specs/2026-11-21-product-needs.md, and a test holds it.",
            "`verify.test` runs a test for each file.",
            "A test/command criterion is a test of its own.",
            "The runner starts in a test directory of its own.",
            "The latest contest in src/attestation.rs has a test.",
            "A test beside the source in src/a.rs reads tests/data/a.json.",
            "A test beside its source, src/a.rs, reads tests/data/a.json.",
            "A test in src/a.rs, not tests/a.rs, holds it.",
            "A test holds console/core/src/mask/block_tests as it is.",
        ];
        for text in texts {
            assert_eq!(of(&[text], &[]), None, "{text}");
        }
        let paths = [
            "docs/specs",
            "docs/specs/a.md",
            "docs/testing.md",
            "console/adapter-api/src/http.rs",
            "tools/engine/laws.mjs",
            "changelog.d",
        ];
        assert_eq!(of(&["It works."], &paths), None);
    }

    #[test]
    fn the_rule_for_a_path_is_pi_rukas_s() {
        for path in [
            "test/a.sh",
            "a/Tests/b.rs",
            "a/__tests__/b.ts",
            "specs/login.md",
            "a/spec/b.rb",
            "src/a_test.go",
            "src/tests.rs",
            "src/a.spec.ts",
            "scripts/test-lines.max",
            "conftest.py",
            "a/b.snap",
            "a/b.cy.ts",
            "docs/tests/a.md",
            "console/adapter/tests",
            "src/test",
            "src/test/",
            "a/specs/",
            "scripts/select-tests.sh",
        ] {
            assert!(taken_back(path), "{path}");
        }
        for path in [
            "src/a_laws.rs",
            "src/latest.rs",
            "test-plan.md",
            "docs/spec.md",
            "docs/specs/a.md",
            "src/testing.rs",
            "src",
            "console/core/src/mask/block_tests",
            "console/dispatch/src/apply_tests",
            "src/spec-parser/",
            "src/spec-parser/read.rs",
            "src/spec.d/",
        ] {
            assert!(!taken_back(path), "{path}");
        }
    }

    /// Every path of this repository: a folder is taken back only for a test
    /// folder's name on it, and a file for that or for its own name.
    #[test]
    fn no_folder_of_this_repository_is_called_tests_for_a_part_of_its_name() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut open = vec![String::new()];
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        while let Some(dir) = open.pop() {
            for e in std::fs::read_dir(root.join(&dir)).unwrap() {
                let e = e.unwrap();
                let name = e.file_name().to_string_lossy().into_owned();
                if [".git", "target", "node_modules"].contains(&name.as_str()) {
                    continue;
                }
                let path = format!("{dir}{name}");
                if e.file_type().unwrap().is_dir() {
                    open.push(format!("{path}/"));
                    folders.push(path);
                } else {
                    files.push(path);
                }
            }
        }
        let inside = |p: &str| p.split('/').any(is_test_folder);
        for folder in &folders {
            let want = inside(folder) && !folder.starts_with("docs/");
            for path in [folder.clone(), format!("{folder}/")] {
                assert_eq!(taken_back(&path), want, "{path}");
            }
        }
        for file in files.iter().filter(|f| taken_back(f) && !inside(f)) {
            let base = file.rsplit('/').next().unwrap().to_ascii_lowercase();
            let own = ["test", "spec", ".snap", ".cy."];
            assert!(own.iter().any(|w| base.contains(w)), "{file}");
        }
        for seen in ["console/core/src/mask/block_tests", "test", "docs/specs"] {
            assert!(folders.iter().any(|f| f == seen), "{seen}");
        }
    }

    #[test]
    fn a_file_only_its_name_makes_a_test_file_is_not_said_to_be_a_test() {
        let said = of(
            &["scripts/select-tests.sh names the new file, and a test file names it too."],
            &[],
        );
        assert!(said.unwrap().contains(
            "- AC1 names the test file `scripts/select-tests.sh`. The driver takes back what a run writes there, so the change will be missing and "
        ));
    }

    #[test]
    fn a_criterion_nobody_can_check_and_a_size_too_large_are_named() {
        let said = warning(&block(json!({
            "criteria": [{"id": "AC1", "text": "It looks right.", "verify": "manual"}],
            "size": "L"
        })))
        .unwrap();
        assert!(
            said.contains(
                "- AC1 is `manual`: the run cannot check it, so the pull request stays a draft."
            ),
            "{said}"
        );
        assert!(
            said.contains(
                "- The size is `L`, too large for one run: the driver refuses it. Split the issue."
            ),
            "{said}"
        );
    }

    #[test]
    fn a_criterion_that_is_manual_too_reads_as_two_sentences() {
        let c = json!({"id": "AC1", "text": "A test in tests/a.rs shows it.", "verify": "manual"});
        let said = warning(&block(json!({"criteria": [c]}))).unwrap();
        assert!(said.contains("- AC1 asks for a test at `tests/a.rs`. "));
        assert!(
            said.contains(" beside the source. It is also `manual`: "),
            "{said}"
        );
    }

    #[test]
    fn a_size_too_large_is_said_however_many_criteria_are_named() {
        let c = json!({"id": "AC1", "text": "It looks right.", "verify": "manual"});
        let said = warning(&block(json!({"criteria": vec![c; 9], "size": "L"}))).unwrap();
        assert!(said.contains("\n\n- The size is `L`"), "{said}");
        assert!(said.ends_with("- And 5 more of this kind."), "{said}");
    }

    #[test]
    fn a_body_with_no_block_or_a_block_of_another_shape_says_nothing() {
        for body in [
            "A test in tests/a.rs shows it.".to_string(),
            block(json!([1, 2])),
            block(json!("x")),
            block(json!({"criteria": {"a": 1}, "scope": [], "size": 3})),
            block(json!({"criteria": [null, 4, {"text": 5}], "scope": {"paths": [1, null]}})),
        ] {
            assert_eq!(warning(&body), None, "{body}");
        }
    }

    #[test]
    fn a_hostile_block_reaches_no_reader() {
        let bad = [
            "tests/<!--a:mark-->.rs",
            "tests/@alice/x.rs",
            "tests/`\u{202e}```x.rs",
            "tests/[x](https://evil.example)",
        ];
        for path in bad {
            let criteria = json!([{"id": "<!-- a:mark -->", "text": format!("A test in {path} shows it."), "verify": "manual"}]);
            let said = warning(&block(
                json!({"criteria": criteria, "scope": {"paths": [path, "tests/\n\n```\n# x"]}}),
            ))
            .unwrap();
            assert!(said.contains("- Criterion 1 "), "{said}");
            for mark in ["<!--", "@", "```", "\u{202e}", "](", "# x"] {
                assert!(!said.contains(mark), "{mark}: {said}");
            }
        }
        // However many criteria and however long, the lines stay few.
        let long = format!("A test in tests/a/{} shows it.", "x".repeat(9_000));
        let texts = vec![long.as_str(); 400];
        let said = of(&texts, &["tests/a.rs"]).unwrap();
        assert!(said.chars().count() < 2_500, "{}", said.chars().count());
        assert!(said.ends_with("- And 396 more of this kind."), "{said}");
    }
}
