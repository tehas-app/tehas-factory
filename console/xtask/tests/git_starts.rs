//! Where git is started on a host, a scope at a time: each scope has one owner,
//! through which its calls go, and names every other place that holds git's name
//! and why it may. It is red for a place that nobody named, and for a name whose
//! place is gone.
//!
//! A place is a text of the product's Rust: the program's name or a path that
//! ends with it, so also the one a constant or a variable is given, and a command
//! line that begins with it. Tests are not the product. What is not found is a
//! name put together from parts.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::path::Path;
use tehas_core::testing::GIT_BIN;

/// The folder of a scope, the file that starts its git, and the other places with
/// the reason they stand: the file, the function or constant, and what stands there,
/// where `~` is git's name.
struct Scope {
    folder: &'static str,
    owner: &'static str,
    others: &'static [(&'static str, &'static [Place<'static>])],
}
type Place<'a> = (&'a str, &'a str, &'a str);

const SCOPES: &[Scope] = &[Scope {
    folder: "console/cycle/src",
    // `by` starts it, and `behind` names it to `by`.
    owner: "console/cycle/src/host_git.rs",
    others: &[
        (
            "a finish: `Live::run` gives the program it found to `host_git::by`",
            &[
                ("console/cycle/src/finish/cmd.rs", "on_path", "~"),
                ("console/cycle/src/finish/cmd.rs", "run", "~"),
                ("console/cycle/src/finish/cmd.rs", "run", "~"),
                ("console/cycle/src/finish/cmd.rs", "run", "~"),
                ("console/cycle/src/finish/run.rs", "git", "~"),
            ],
        ),
        (
            "a merge of one file, which git starts inside the memory of its call",
            &[(
                "console/cycle/src/finish/programs.rs",
                "merge",
                "driver = \"~ merge-file{flags}",
            )],
        ),
        (
            "the host's own clone and the settings of its account",
            &[
                ("console/cycle/src/index.rs", "clone_at_base", "~"),
                ("console/cycle/src/index.rs", "clone_at_base", "~"),
                ("console/cycle/src/index.rs", "here", "~"),
                ("console/cycle/src/prepare.rs", "git_identity", "~"),
                ("console/cycle/src/prepare.rs", "git_out", "~"),
                ("console/cycle/src/work.rs", "git_email", "~"),
            ],
        ),
        (
            "in a container",
            &[("console/cycle/src/sandbox.rs", "smoke_run", "cd /tmp && ~")],
        ),
        (
            "words that are read or said, and never run",
            &[
                (
                    "console/cycle/src/conflict.rs",
                    "read",
                    "~ merge-tree could not",
                ),
                (
                    "console/cycle/src/conflict.rs",
                    "knows_merge_tree",
                    "usage: ~ merge-tree",
                ),
            ],
        ),
    ],
}];

/// The places of a file, as [`Place`] has them.
type Found = Vec<(String, String, String)>;

/// Whether a text is git's name, a path that ends with it, or holds a command line
/// of git: its name as a word of its own with an option or a verb behind it.
fn starts_git(text: &str) -> bool {
    if text == GIT_BIN || text.ends_with("/git") {
        return true;
    }
    const VERBS: [&str; 34] = [
        "add",
        "apply",
        "bundle",
        "cat-file",
        "checkout",
        "clone",
        "commit",
        "config",
        "diff",
        "fetch",
        "for-each-ref",
        "gc",
        "init",
        "log",
        "ls-files",
        "ls-remote",
        "ls-tree",
        "merge",
        "merge-base",
        "merge-file",
        "merge-tree",
        "pull",
        "push",
        "rebase",
        "remote",
        "repack",
        "reset",
        "rev-list",
        "rev-parse",
        "show",
        "status",
        "submodule",
        "upload-pack",
        "worktree",
    ];
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || "'\"`(){};|&".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    words.windows(2).any(|two| {
        let named = two[0] == GIT_BIN || two[0].ends_with("/git") || two[0].ends_with("=git");
        named && (two[1].starts_with('-') || VERBS.contains(&two[1]))
    })
}

fn text_of(token: &TokenTree) -> Option<String> {
    let TokenTree::Literal(lit) = token else {
        return None;
    };
    match syn::parse_str::<syn::Lit>(&lit.to_string()).ok()? {
        syn::Lit::Str(s) => Some(s.value()),
        syn::Lit::ByteStr(b) => Some(String::from_utf8_lossy(&b.value()).into_owned()),
        syn::Lit::CStr(c) => Some(c.value().to_string_lossy().into_owned()),
        _ => None,
    }
}

/// The attribute that leaves an item out of every build but a test's.
fn tests_only(attribute: &TokenTree) -> bool {
    let TokenTree::Group(g) = attribute else {
        return false;
    };
    let word = g.stream().to_string().replace(' ', "");
    g.delimiter() == Delimiter::Bracket
        && (word == "cfg(test)" || word.starts_with("cfg(all(test,") && word.ends_with("))"))
}

/// The texts of `tokens` that start git, each with the function or constant around
/// it, and the names of the modules in files of their own that are tests.
fn read(
    tokens: TokenStream,
    around: &str,
    places: &mut Vec<(String, String)>,
    tests: &mut Vec<String>,
) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let (mut name, mut test) = (around.to_string(), false);
    for (i, token) in tokens.iter().enumerate() {
        let before = |n: usize| i.checked_sub(n).map(|at| tokens[at].to_string());
        match token {
            TokenTree::Ident(word) => match before(1).as_deref() {
                Some("fn" | "const" | "static") if before(2).as_deref() != Some("'") => {
                    name = word.to_string();
                }
                Some("mod") if test => tests.push(word.to_string()),
                _ => {}
            },
            TokenTree::Group(g) => {
                // A comment of the documentation is one as well.
                let inner = before(1).as_deref() == Some("!") && before(2).as_deref() == Some("#");
                if inner || before(1).as_deref() == Some("#") {
                    test |= tests_only(token);
                    continue;
                }
                if !test {
                    read(g.stream(), &name, places, tests);
                }
                if g.delimiter() == Delimiter::Brace {
                    (name, test) = (around.to_string(), false);
                }
            }
            TokenTree::Punct(p) if p.as_char() == ';' => {
                (name, test) = (around.to_string(), false);
            }
            TokenTree::Punct(p) if p.as_char() == ',' => test = false,
            token => {
                let text = text_of(token).filter(|t| !test && starts_git(t));
                places.extend(text.map(|t| (name.clone(), t)));
            }
        }
    }
}

/// The first four words of a text, enough to know it by.
fn short(text: &str) -> String {
    let named = |w: &str| match w.trim_start_matches('"') == GIT_BIN {
        true => w.replace(GIT_BIN, "~"),
        false => w.to_string(),
    };
    let words: Vec<String> = text.split_whitespace().take(4).map(named).collect();
    words.join(" ")
}

/// The places of the Rust files of a scope, but for its owner's own. A module that
/// is declared as a test's is one, with the files below it.
fn found(scope: &Scope, files: &[(String, String)]) -> Found {
    let (mut found, mut tests) = (Found::new(), vec![]);
    for (file, text) in files.iter().filter(|(f, _)| f.starts_with(scope.folder)) {
        let (mut places, mut mods) = (vec![], vec![]);
        let tokens = text.parse().unwrap_or_else(|e| panic!("{file}: {e}"));
        read(tokens, "", &mut places, &mut mods);
        let (dir, base) = file.rsplit_once('/').unwrap();
        let below = match base {
            "mod.rs" | "lib.rs" | "main.rs" => dir.to_string(),
            _ => file.trim_end_matches(".rs").to_string(),
        };
        tests.extend(mods.into_iter().map(|m| format!("{below}/{m}")));
        if file != scope.owner {
            let named = |(item, text): (String, String)| (file.clone(), item, short(&text));
            found.extend(places.into_iter().map(named));
        }
    }
    let of_test = |file: &str| {
        let is = |t: &String| file == format!("{t}.rs") || file.starts_with(&format!("{t}/"));
        tests.iter().any(is)
    };
    found.retain(|(file, ..)| !of_test(file));
    found
}

/// What is wrong with these files, a line for each.
fn wrong(files: &[(String, String)]) -> Vec<String> {
    let mut wrong = vec![];
    for scope in SCOPES {
        let owned = files.iter().any(|(f, _)| f == scope.owner);
        assert!(owned, "{} is not there", scope.owner);
        let mut left: Vec<&Place> = scope.others.iter().flat_map(|(_, p)| *p).collect();
        for (file, item, text) in found(scope, files) {
            match left.iter().position(|p| **p == (&*file, &*item, &*text)) {
                Some(at) => drop(left.remove(at)),
                None => wrong.push(format!(
                    "not through {}, and not named: {file}, {item}: {text}",
                    scope.owner
                )),
            }
        }
        wrong.extend(left.iter().map(|p| format!("named and not there: {p:?}")));
    }
    wrong
}

/// The Rust files of the scopes.
fn tree() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![];
    for scope in SCOPES {
        let mut todo = vec![scope.folder.to_string()];
        while let Some(dir) = todo.pop() {
            for entry in std::fs::read_dir(root.join(&dir)).unwrap().flatten() {
                let name = format!("{dir}/{}", entry.file_name().to_string_lossy());
                if entry.path().is_dir() {
                    todo.push(name);
                } else if name.ends_with(".rs") {
                    files.push((name, std::fs::read_to_string(entry.path()).unwrap()));
                }
            }
        }
    }
    files
}

#[test]
fn git_is_started_by_the_owner_of_a_scope_and_where_the_scope_says() {
    let wrong = wrong(&tree());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_place_that_nobody_named_is_red() {
    let files = tree();
    let new = |text: &str| {
        let mut files = files.clone();
        // `~` stands for the name.
        let text = text.replace('~', GIT_BIN);
        files.push(("console/cycle/src/new.rs".to_string(), text));
        wrong(&files)
    };
    for text in [
        r#"fn f() { Command::new("~").arg("status"); }"#,
        r#"fn f() { Command::new("timeout").args(["60", "~", "gc"]); }"#,
        r#"const PROGRAM: &str = "/usr/bin/~"; fn f() { Command::new(PROGRAM); }"#,
        r#"fn f() { Command::new("sh").args(["-c", "cd /x && ~ status"]); }"#,
        r#"fn f() { Command::new("sh").arg("GIT=~ -C x"); }"#,
        r##"fn f() { run!(r#"exec /opt/bin/~ fetch origin"#); }"##,
        r#"fn f() { Command::new(OsStr::from_bytes(b"~")); }"#,
        r#"#[cfg(any(test, unix))] fn f() { Command::new("~"); }"#,
        r#"#[cfg(not(test))] fn f() { Command::new("~"); }"#,
        r#"#[cfg(test)] use x::y; fn f() { Command::new("~"); }"#,
        r#"#[cfg(test)] mod tests { } fn f() { Command::new("~"); }"#,
    ] {
        let said = new(text);
        assert_eq!(said.len(), 1, "{text}: {said:?}");
        assert!(said[0].contains("cycle/src/new.rs, "), "{said:?}");
    }
    for text in [
        r#"#[cfg(test)] mod tests { fn f() { Command::new("~"); } }"#,
        r#"//! ~ status
        /// ~ fetch
        fn f() { say("the git of this host is old"); }"#,
    ] {
        assert_eq!(new(text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_second_place_beside_a_named_one_and_a_name_without_a_place_are_red() {
    let changed = |from: &str, to: &str| {
        let mut files = tree();
        let at = |f: &&mut (String, String)| f.0 == "console/cycle/src/work.rs";
        let file = files.iter_mut().find(at).unwrap();
        assert_eq!(file.1.matches(from).count(), 1, "{from}");
        file.1 = file.1.replace(from, to);
        wrong(&files)
    };
    let one = &format!("Command::new({GIT_BIN:?})");
    let twice = changed(one, &format!("{one}.arg({GIT_BIN:?})"));
    assert!(
        twice.len() == 1 && twice[0].starts_with("not through"),
        "{twice:?}"
    );
    let gone = changed(one, "Command::new(program)");
    assert!(
        gone.len() == 1 && gone[0].starts_with("named and not"),
        "{gone:?}"
    );
}

#[test]
fn a_file_of_a_test_s_module_is_no_place() {
    let git = &format!("fn f() {{ Command::new({GIT_BIN:?}); }}");
    let of = |name: &str, text: &str| (format!("console/cycle/src/{name}"), text.to_string());
    let files = [
        of("new.rs", "#[cfg(test)]\nmod near;\nmod part;"),
        of("new/near.rs", &format!("mod deep; {git}")),
        of("new/near/deep.rs", git),
        of("new/part.rs", git),
    ];
    let files: Vec<String> = found(&SCOPES[0], &files).into_iter().map(|p| p.0).collect();
    assert_eq!(files, ["console/cycle/src/new/part.rs"]);
}
