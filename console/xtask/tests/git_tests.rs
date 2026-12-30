//! How the tests start git: through `tehas_core::testing::git`, which reads none of
//! the machine's settings. A test that starts it another way passes on one machine and
//! is red on the next, whose settings name a filter, a signature, a hook or a template
//! (tehas-app/tehas-factory#6124).
//!
//! Read is every file of Rust below console/. A place is `Command::new` with git's
//! name, a path in a `bin` that ends with it, or `GIT_BIN`, in whatever crate's words. The places
//! below are no tests: they are the development tasks, whose git is the person's own.
//! The product's own places are held by `git_starts.rs`. What is not found is a git in
//! a text that a shell runs, or behind a variable: such a test gives the shell the two
//! variables itself.
//!
//! Nor is Python read. `scripts/api_changes_test.py` and `scripts/architecture_test.py`
//! start git with the machine's settings and stay so here, for they are copies of the
//! coding standard's: tehas-app/tehas-standard#230.

use proc_macro2::{TokenStream, TokenTree};
use std::collections::BTreeMap;
use std::path::Path;
use tehas_core::testing::{git, GIT_BIN};

/// The files with places that are no tests, and how many each has.
const NO_TESTS: [(&str, usize); 5] = [
    // The shared maker.
    ("console/core/src/testing.rs", 1),
    ("console/xtask/src/adapter_vet.rs", 1),
    ("console/xtask/src/deploy.rs", 1),
    ("console/xtask/src/notes.rs", 1),
    ("console/xtask/src/tag.rs", 6),
];

/// Whether the words in the brackets of `Command::new` are git's name.
fn names_git(words: TokenStream) -> bool {
    let words: Vec<TokenTree> = words.into_iter().collect();
    match words.last() {
        Some(TokenTree::Ident(last)) => last == "GIT_BIN",
        Some(TokenTree::Literal(text)) if words.len() == 1 => {
            let text = text.to_string();
            let text = text.trim_matches('"');
            text == GIT_BIN || text.ends_with("/bin/git")
        }
        _ => false,
    }
}

/// How often `tokens` start git beside the shared maker.
fn places(tokens: TokenStream) -> usize {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let mut found = 0;
    for (n, token) in tokens.iter().enumerate() {
        let TokenTree::Group(group) = token else {
            continue;
        };
        let before = |back: usize| n.checked_sub(back).map(|at| tokens[at].to_string());
        let made = before(1).as_deref() == Some("new") && before(4).as_deref() == Some("Command");
        found += usize::from(made && names_git(group.stream()));
        found += places(group.stream());
    }
    found
}

/// What is wrong with these files, a line for each.
fn wrong(files: &[(String, String)]) -> Vec<String> {
    let mut left: BTreeMap<&str, usize> = NO_TESTS.into_iter().collect();
    let mut wrong = Vec::new();
    for (file, text) in files {
        let tokens: TokenStream = text.parse().unwrap_or_else(|e| panic!("{file}: {e}"));
        let (has, may) = (places(tokens), left.remove(&**file).unwrap_or(0));
        if has != may {
            wrong.push(format!(
                "{file} starts git {has} times beside tehas_core::testing::git, and {may} are named"
            ));
        }
    }
    wrong.extend(left.keys().map(|file| format!("{file} is named and gone")));
    wrong
}

/// The files of Rust below console/, those that git does not know yet too.
fn tree() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let listed = git()
        .arg("-C")
        .arg(&root)
        .args(["ls-files", "-z", "--cached", "--others"])
        .args(["--exclude-standard", "--", "console/*.rs"])
        .output()
        .unwrap();
    assert!(listed.status.success());
    String::from_utf8(listed.stdout)
        .unwrap()
        .split_terminator('\0')
        .filter_map(|f| Some((f.to_string(), std::fs::read_to_string(root.join(f)).ok()?)))
        .collect()
}

#[test]
fn a_test_starts_git_through_the_shared_maker() {
    let files = tree();
    assert!(files.len() > 500, "{} files", files.len());
    let wrong = wrong(&files);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Each way that a test may start it is found, in a new file and in a named one.
#[test]
fn a_new_test_that_starts_git_itself_is_red() {
    let new = "console/ops/src/new.rs";
    for (text, found) in [
        (r#"Command::new("~")"#, 1),
        (r#"std::process::Command::new("~").arg("init")"#, 1),
        (r#"Command::new("/usr/bin/~")"#, 1),
        ("Command::new(GIT_BIN)", 1),
        ("Command::new(tehas_core::testing::GIT_BIN)", 1),
        ("Command::new(\n    crate::testing::GIT_BIN\n)", 1),
        (r#"run(Command::new("~"), Command::new(GIT_BIN))"#, 2),
        (r#"assert!(Command::new("~").status().is_ok())"#, 1),
        (r#"tehas_core::testing::git().arg("init")"#, 0),
        (r#"Command::new("sh")"#, 0),
        (r#"Command::new("/nonexistent/~")"#, 0),
        (r#"say("Command::new(GIT_BIN)")"#, 0),
        ("Command::new(program)", 0),
    ] {
        let text = format!("fn f() {{ {}; }}", text.replace('~', GIT_BIN));
        let at = places(text.parse().unwrap());
        assert_eq!(at, found, "{text}");
        let said = wrong(&[(new.to_string(), text.clone())]);
        let said = said.iter().filter(|l| l.contains(new)).count();
        assert_eq!(said, usize::from(found > 0), "{text}");
    }
}
