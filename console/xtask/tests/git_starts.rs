//! Where git is started on a host. Every file of the product's Rust and of its shell
//! belongs to one scope, and each scope has an owner, through which its calls go: the
//! host's own checkouts `tehas_core::git_call`, and a cycle's git over commits that
//! nobody has read `host_git`, which adds the memory. The table names each place that
//! holds git's name, the owner's own too, and why it may. It is red for a place that
//! nobody named, and for a name whose place is gone.
//!
//! In Rust a place is a text outside the tests: the program's name or a path that
//! ends with it, so also the one a constant or a variable is given, `-C`, or a
//! command line of git. In the shell it is the word git outside the function
//! `pinned_git`, whose text is one in every script and gives git the words that the
//! core does. In the cycle's scope each use of the core's owner is a place too, its
//! import as well, and is named. The tests, the development tasks and the fuzz
//! targets are not the product. What is not found is a name put together from parts.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use tehas_core::git_pins::{pins, TRIED};
use tehas_core::testing::GIT_BIN;

/// A folder, the file that starts its git, and the places of the folder with the
/// reason they stand: the file, the function or constant, and what stands there,
/// where `~` is git's name. A file belongs to the last scope whose folder holds it.
struct Scope {
    folder: &'static str,
    owner: &'static str,
    /// Whether a use of `git_call` is a place here, for another file is the owner.
    core_named: bool,
    places: &'static [(&'static str, &'static [Row])],
}
type Row = (&'static str, &'static str, &'static str);

const SCOPES: &[Scope] = &[
    Scope {
        folder: "",
        owner: "console/core/src/git_call.rs",
        core_named: false,
        places: &[
            (
                "the owner",
                &[
                    ("console/core/src/git_call.rs", "PROGRAM", "~"),
                    ("console/core/src/git_call.rs", "put", "-C"),
                    ("console/core/src/git_call.rs", "words_as", "-C"),
                ],
            ),
            (
                "the word as a value or a name, or the question for its version",
                &[
                    ("console/core/src/plugin/dist/link.rs", "INTERFACES", "~"),
                    ("console/core/src/settings/rules.rs", "TABLE", "~"),
                    ("console/ops/src/update/mod.rs", "pass", "~"),
                    ("console/ops/src/update/mod.rs", "prepare", "~"),
                    ("console/ops/src/update/release.rs", "source_seen", "~"),
                    ("console/ops/src/update/release.rs", "source_seen", "~"),
                    ("console/ops/src/update/release.rs", "source_seen", "~"),
                    ("bootstrap.sh", "", "~ jq curl openssl rsync"),
                    ("bootstrap.sh", "do_check", "~ curl openssl flock minisign"),
                    ("bootstrap.sh", "do_check", "~ >/dev/null 2>&1 || git_note"),
                    ("bootstrap.sh", "do_check", "~ --version)\""),
                    ("bootstrap.sh", "do_user", "~ jq curl unzip; do"),
                ],
            ),
            (
                "a test, in a module that stands within one of tests",
                &[(
                    "console/ops/src/github/tests/upstream_tests.rs",
                    "built_with",
                    "~",
                )],
            ),
            (
                "a plugin's own bare repository, under the longer pins of exec.rs and fetch.rs",
                &[
                    ("console/core/src/plugin/exec.rs", "git", "~"),
                    ("console/core/src/plugin/exec.rs", "local_git", "-C"),
                    ("console/core/src/plugin/fetch.rs", "PROGRAM", "~"),
                    ("console/dispatch/src/gatestep.rs", "git_read", "~"),
                ],
            ),
            (
                "in a container",
                &[
                    ("console/core/src/sandbox.rs", "push_check", "~"),
                    ("console/core/src/sandbox.rs", "send_run", "~"),
                ],
            ),
            (
                "words to a person or of an answer, which nothing runs",
                &[
                    (
                        "console/core/src/settings/unruled.rs",
                        "UNRULED",
                        "the place the container's credential",
                    ),
                    (
                        "console/ops/src/checkout.rs",
                        "steps",
                        "~ fetch origin failed",
                    ),
                    (
                        "console/ops/src/plugin/prepare.rs",
                        "init",
                        "~ init of {repo} failed:",
                    ),
                    (
                        "console/ops/src/plugin/prepare.rs",
                        "prune",
                        "~ gc failed: {}",
                    ),
                    (
                        "console/ops/src/setup.rs",
                        "token_of_the_command",
                        "the ~ credential helper is",
                    ),
                    (
                        "console/ops/src/update/checkout.rs",
                        "default_only",
                        "checkout: {checkout} does not know",
                    ),
                    (
                        "console/ops/src/update/checkout.rs",
                        "pull",
                        "checkout: ~ status failed in",
                    ),
                    (
                        "console/ops/src/update/push.rs",
                        "prove_of",
                        "~ push --dry-run (exit {rc})",
                    ),
                    (
                        "console/ops/src/update/root.rs",
                        "at",
                        "sudo ~ -C {PLACE} checkout",
                    ),
                    (
                        "console/ops/src/update/root.rs",
                        "worded",
                        "sudo ~ clone {address} {PLACE}",
                    ),
                    (
                        "console/ops/src/update/root.rs",
                        "worded",
                        "sudo ~ -C {PLACE} fetch",
                    ),
                    ("console/ports/src/ids.rs", "", "~ remote"),
                    (
                        "console/src/product.rs",
                        "checks",
                        "origin/HEAD is not set: run",
                    ),
                    (
                        "host/sandbox/tehas-git-credential",
                        "",
                        "~ asked with a line",
                    ),
                    ("install.sh", "", "~ commit, no COMMIT file"),
                ],
            ),
            (
                "the dispatcher's program, which `git_call` runs",
                &[("console/dispatch/src/poll.rs", "writer", "~")],
            ),
            (
                "tar's -C",
                &[
                    ("console/ops/src/update/release.rs", "unpack", "-C"),
                    ("console/src/state.rs", "pack", "-C"),
                    ("console/src/state.rs", "pack", "-C"),
                    ("console/src/state.rs", "pack", "-C"),
                    ("console/src/state.rs", "unpack", "-C"),
                ],
            ),
            (
                "a clone made anew, which nobody has written",
                &[(
                    "bootstrap.sh",
                    "install_rukas",
                    "~ clone --tags \"$PI_RUKAS_REPO\" \"$dir\"",
                )],
            ),
            (
                "the settings of the person who logs in, asked in / and not in a checkout",
                &[
                    ("host/login/tehas", "", "~ -C / config --get"),
                    ("host/login/tehas", "", "~ -C / config --get"),
                ],
            ),
        ],
    },
    Scope {
        folder: "console/cycle/src/",
        owner: "console/cycle/src/host_git.rs",
        core_named: true,
        places: &[
            (
                "through the core, for no commit of a cycle: the host's own clone, a tree \
                 that nobody has written yet, and the settings of the account",
                &[
                    ("console/cycle/src/index.rs", "", "git_call::{}"),
                    (
                        "console/cycle/src/index.rs",
                        "clone_at_base",
                        "git_call::git",
                    ),
                    (
                        "console/cycle/src/index.rs",
                        "clone_at_base",
                        "git_call::git",
                    ),
                    ("console/cycle/src/index.rs", "here", "git_call::git"),
                    ("console/cycle/src/prepare.rs", "", "git_call::{}"),
                    (
                        "console/cycle/src/prepare.rs",
                        "git_identity",
                        "git_call::global",
                    ),
                    ("console/cycle/src/prepare.rs", "git_out", "git_call::by"),
                    ("console/cycle/src/work.rs", "git_email", "git_call::global"),
                ],
            ),
            (
                "words to a person or of an answer, which nothing runs",
                &[
                    (
                        "console/cycle/src/conflict.rs",
                        "read",
                        "~ merge-tree could not be",
                    ),
                    (
                        "console/cycle/src/conflict.rs",
                        "knows_merge_tree",
                        "usage: ~ merge-tree",
                    ),
                ],
            ),
            (
                "a finish: `Live::run` gives the program it found to `host_git::by`",
                &[
                    ("console/cycle/src/finish/cmd.rs", "on_path", "~"),
                    ("console/cycle/src/finish/cmd.rs", "run", "~"),
                    ("console/cycle/src/finish/cmd.rs", "run", "~"),
                    ("console/cycle/src/finish/cmd.rs", "run", "~"),
                    ("console/cycle/src/finish/run.rs", "git", "-C"),
                    ("console/cycle/src/finish/run.rs", "git", "~"),
                ],
            ),
            (
                "a merge of one file, which git starts inside the memory of its call",
                &[(
                    "console/cycle/src/finish/programs.rs",
                    "merge",
                    "driver = \"~ merge-file{flags} %A",
                )],
            ),
            (
                "the owner",
                &[
                    ("console/cycle/src/host_git.rs", "by", "-C"),
                    ("console/cycle/src/host_git.rs", "by", "-C"),
                    ("console/cycle/src/host_git.rs", "behind", "~"),
                ],
            ),
            (
                "in a container",
                &[(
                    "console/cycle/src/sandbox.rs",
                    "smoke_run",
                    "cd /tmp && ~ init",
                )],
            ),
        ],
    },
];

/// The file, the function or constant, and what stands there.
type Place = (String, String, String);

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

fn command_line() -> Regex {
    Regex::new(
        r"(?:^|[^\w.$/-])(?:/[\w./-]*/)?git\s+(?:-|(?:add|am|apply|archive|bisect|blame|branch|bundle|cat-file|check-attr|check-ignore|checkout|checkout-index|cherry-pick|clean|clone|commit|commit-tree|config|count-objects|credential|describe|diff|diff-index|diff-tree|fetch|for-each-ref|fsck|gc|grep|hash-object|index-pack|init|lfs|log|ls-files|ls-remote|ls-tree|maintenance|merge|merge-base|merge-file|merge-tree|mv|notes|pack-refs|prune|pull|push|read-tree|rebase|receive-pack|reflog|remote|repack|replace|reset|restore|rev-list|rev-parse|revert|rm|shortlog|show|show-ref|sparse-checkout|stash|status|submodule|switch|symbolic-ref|tag|unpack-objects|update-index|update-ref|update-server-info|upload-pack|var|verify-pack|worktree|write-tree)\b)",
    )
    .unwrap()
}

/// What a file of Rust declares and holds outside its tests.
#[derive(Default)]
struct Read {
    places: Vec<(String, String)>,
    /// The uses of `git_call`: the item, and what is taken from it.
    core: Vec<(String, String)>,
    /// The modules in files of their own: the name, its `#[path]`, and whether
    /// they are tests alone.
    mods: Vec<(String, Option<String>, bool)>,
}

/// The text of a literal, None for one that is no text.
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

/// Whether an attribute leaves its item out of every build but a test's: `test`
/// alone or in an `all`, and not in an `any` or a `not`.
fn tests_only(attribute: &str) -> bool {
    let word = attribute.replace(' ', "");
    word == "cfg(test)" || (word.starts_with("cfg(all(test,") && word.ends_with("))"))
}

fn read_tokens(tokens: TokenStream, item: &str, line: &Regex, read: &mut Read) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let (mut name, mut gated, mut path) = (item.to_string(), false, None);
    let mut i = 0;
    while i < tokens.len() {
        // `'static` is no static.
        let lifetime = i > 0 && tokens[i - 1].to_string() == "'";
        let next = tokens.get(i + 1);
        match &tokens[i] {
            TokenTree::Punct(p) if p.as_char() == '#' => {
                let inner = matches!(next, Some(TokenTree::Punct(p)) if p.as_char() == '!');
                let at = i + 1 + usize::from(inner);
                if let Some(TokenTree::Group(g)) = tokens.get(at) {
                    if g.delimiter() == Delimiter::Bracket {
                        gated |= tests_only(&g.stream().to_string());
                        let words: Vec<TokenTree> = g.stream().into_iter().collect();
                        if words.first().is_some_and(|w| w.to_string() == "path") {
                            path = words.last().and_then(text_of);
                        }
                        i = at + 1;
                        continue;
                    }
                }
            }
            TokenTree::Ident(word) => {
                let word = word.to_string();
                if word == "git_call" && !gated {
                    let taken = match tokens.get(i + 3) {
                        Some(TokenTree::Group(_)) => "::{}".to_string(),
                        Some(what) if next.is_some_and(|n| n.to_string() == ":") => {
                            format!("::{what}")
                        }
                        _ => String::new(),
                    };
                    read.core.push((name.clone(), word.clone() + &taken));
                }
                if let Some(TokenTree::Ident(called)) = next {
                    if !lifetime && ["fn", "const", "static"].contains(&word.as_str()) {
                        name = called.to_string();
                    }
                    let ends = tokens.get(i + 2).map(ToString::to_string);
                    if word == "mod" && ends.as_deref() == Some(";") {
                        read.mods.push((called.to_string(), path.take(), gated));
                    }
                }
            }
            TokenTree::Group(g) => {
                if !gated {
                    read_tokens(g.stream(), &name, line, read);
                }
                if g.delimiter() == Delimiter::Brace {
                    (name, gated, path) = (item.to_string(), false, None);
                }
            }
            TokenTree::Punct(p) if matches!(p.as_char(), ';' | ',') => {
                gated = false;
                if p.as_char() == ';' {
                    (name, path) = (item.to_string(), None);
                }
            }
            token => {
                let found =
                    text_of(token).filter(|t| t == "-C" || starts_git(t) || line.is_match(t));
                if let (Some(text), false) = (found, gated) {
                    read.places.push((name.clone(), text));
                }
            }
        }
        i += 1;
    }
}

/// The files that the declaration of a module can mean.
fn files_of(file: &str, name: &str, path: Option<&str>) -> Vec<String> {
    let (dir, base) = file.rsplit_once('/').unwrap_or(("", file));
    if let Some(path) = path {
        return vec![format!("{dir}/{path}")];
    }
    let stem = base.trim_end_matches(".rs");
    let below = match stem {
        "mod" | "lib" | "main" => dir.to_string(),
        _ => format!("{dir}/{stem}"),
    };
    vec![
        format!("{below}/{name}.rs"),
        format!("{below}/{name}/mod.rs"),
    ]
}

/// The places of the Rust files.
fn in_rust(files: &[(String, String)]) -> Vec<Place> {
    let line = command_line();
    let mut reads = BTreeMap::new();
    for (file, text) in files {
        let product = file.ends_with(".rs")
            // A folder of tests in a crate's sources is one by its declaration.
            && !file.split("/src/").next().unwrap().contains("/tests/")
            && !["console/xtask/", "fuzz/", "tools/"]
                .iter()
                .any(|d| file.starts_with(d))
            // Behind the feature `testing`, which only tests ask for.
            && file != "console/core/src/testing.rs";
        if product {
            let tokens: TokenStream = text.parse().unwrap_or_else(|e| panic!("{file}: {e}"));
            let mut read = Read::default();
            read_tokens(tokens, "", &line, &mut read);
            reads.insert(file.clone(), read);
        }
    }
    // A module of a test's module is a test too.
    let mut tests: BTreeSet<String> = BTreeSet::new();
    loop {
        let before = tests.len();
        for (file, read) in &reads {
            for (name, path, gated) in &read.mods {
                if *gated || tests.contains(file) {
                    tests.extend(files_of(file, name, path.as_deref()));
                }
            }
        }
        if tests.len() == before {
            break;
        }
    }
    let mut places = vec![];
    for (file, read) in reads.into_iter().filter(|(f, _)| !tests.contains(f)) {
        for (item, text) in read.places {
            places.push((file.clone(), item, short(&text)));
        }
        if SCOPES[scope_of(&file)].core_named {
            let core = read.core.into_iter();
            places.extend(core.map(|(item, text)| (file.clone(), item, text)));
        }
    }
    places
}

/// The first words of a text, enough to know it by.
fn short(text: &str) -> String {
    let named = |w: &str| match w.trim_matches(|c| "\"`)".contains(c)) == GIT_BIN {
        true => w.replace(GIT_BIN, "~"),
        false => w.to_string(),
    };
    let words: Vec<String> = text.split_whitespace().take(5).map(named).collect();
    words.join(" ")
}

/// Whether a file is shell that is installed on a host or installs it, or a unit.
fn is_shell(file: &str, text: &str) -> bool {
    let top = file.split('/').next().unwrap_or("");
    if ["install.sh", "bootstrap.sh"].contains(&file) {
        return true;
    }
    let first = text.lines().next().unwrap_or("");
    let shell = Regex::new(r"^#!.*[/ ](?:ba|da|k|z)?sh\b").unwrap();
    ["bin", "lib", "libexec", "host"].contains(&top)
        && !file.starts_with("host/docs/")
        && (file.ends_with(".sh") || file.starts_with("host/systemd/") || shell.is_match(first))
}

/// The function of a script that starts git with the pins.
fn pinned_git(text: &str) -> Option<&str> {
    let from = text.find("\npinned_git() {")? + 1;
    let end = text[from..].find("\n}\n")? + 3;
    Some(&text[from..from + end])
}

/// The places of the shell, in the function that holds them.
fn in_shell(files: &[(String, String)]) -> Vec<Place> {
    let word =
        Regex::new(r"(?:^|[^\w.$/{}-]|:-|[^$]\{)(?:/[\w./-]*/)?(git)(?:$|[^\w./=-])").unwrap();
    // Words to a person. One that holds a command of its own is read.
    let said = Regex::new(r#"\b(?:die|echo|note|warn) "(?:[^"\\$`]|\\.|\$[^(])*""#).unwrap();
    let function = Regex::new(r"^(?:function\s+)?([\w-]+)\s*\(\)").unwrap();
    let mut places = vec![];
    for (file, text) in files.iter().filter(|(f, t)| is_shell(f, t)) {
        let mut name = String::new();
        let text = text.replacen(pinned_git(text).unwrap_or("\0"), "", 1);
        for line in text.replace("\\\n", " ").lines() {
            if let Some(found) = function.captures(line) {
                name = found[1].to_string();
            }
            if !line.trim_start().starts_with('#') {
                let line = said.replace_all(line, "");
                for found in word.captures_iter(&line) {
                    let rest = &line[found.get(1).unwrap().start()..];
                    places.push((file.clone(), name.clone(), short(rest)));
                }
            }
            if line == "}" || (function.is_match(line) && line.ends_with('}')) {
                name.clear();
            }
        }
    }
    places
}

/// The scope that a file belongs to.
fn scope_of(file: &str) -> usize {
    let holds = |s: &Scope| file.starts_with(s.folder);
    SCOPES.iter().rposition(holds).unwrap()
}

/// What is wrong with these files, a line for each.
fn wrong(files: &[(String, String)]) -> Vec<String> {
    let mut wrong = vec![];
    let mut left: Vec<(usize, &Row)> = vec![];
    for (at, scope) in SCOPES.iter().enumerate() {
        left.extend(scope.places.iter().flat_map(|(_, p)| *p).map(|p| (at, p)));
    }
    for (file, item, text) in in_rust(files).into_iter().chain(in_shell(files)) {
        let of = scope_of(&file);
        let named = |(at, p): &(usize, &Row)| *at == of && **p == (&*file, &*item, &*text);
        match left.iter().position(named) {
            Some(at) => drop(left.remove(at)),
            None => wrong.push(format!(
                "not through {}, and not named: {file}, {item}: {text}",
                SCOPES[of].owner
            )),
        }
    }
    wrong.extend(
        left.iter()
            .map(|(_, p)| format!("named and not there: {p:?}")),
    );
    let mut shells = files
        .iter()
        .filter(|(f, t)| is_shell(f, t))
        .filter_map(|(f, t)| Some((f, pinned_git(t)?)));
    if let Some((first, text)) = shells.next() {
        let other = shells.filter(|(_, t)| *t != text);
        wrong.extend(other.map(|(f, _)| format!("pinned_git is not one text: {first}, {f}")));
    }
    wrong
}

/// The files of the tree, those that git does not know yet too.
fn tree() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let listed = tehas_core::testing::git()
        .arg("-C")
        .arg(&root)
        .args(["ls-files", "-z", "--cached", "--others"])
        .arg("--exclude-standard")
        .output()
        .unwrap();
    assert!(listed.status.success());
    String::from_utf8(listed.stdout)
        .unwrap()
        .split('\0')
        .filter_map(|f| Some((f.to_string(), std::fs::read_to_string(root.join(f)).ok()?)))
        .collect()
}

#[test]
fn git_is_started_by_the_owner_of_a_scope_and_where_the_scope_says() {
    let files = tree();
    let read = |f: &str| files.iter().any(|(file, _)| file == f);
    assert!(SCOPES.iter().all(|s| read(s.owner)));
    assert!(read("install.sh") && read("host/sandbox/build.sh"));
    let wrong = wrong(&files);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The files with a place or the pins, for the cases below: the others hold nothing.
fn placed() -> Vec<(String, String)> {
    let named: BTreeSet<&str> = SCOPES
        .iter()
        .flat_map(|s| s.places)
        .flat_map(|(_, places)| places.iter().map(|(file, ..)| *file))
        .chain(["install.sh", "host/sandbox/build.sh"])
        .collect();
    let mut files = tree();
    files.retain(|(file, _)| named.contains(file.as_str()));
    assert_eq!(wrong(&files), Vec::<String>::new());
    files
}

/// The files with one of them changed, or made. `~` in what is new is git's name.
fn with(
    files: &[(String, String)],
    file: &str,
    change: impl Fn(&str) -> String,
) -> Vec<(String, String)> {
    let mut files = files.to_vec();
    match files.iter_mut().find(|(f, _)| f == file) {
        Some((_, text)) => {
            let changed = change(text);
            assert_ne!(*text, changed, "{file} is as it was");
            *text = changed;
        }
        None => files.push((file.to_string(), change(""))),
    }
    files
}

#[test]
fn a_place_of_the_rust_that_nobody_named_is_red_in_each_scope() {
    let files = placed();
    let said = |new: &str, text: &str| {
        // `~` stands for the name.
        wrong(&with(&files, new, |_| text.replace('~', GIT_BIN)))
    };
    for (new, owner) in [
        ("console/ops/src/new.rs", SCOPES[0].owner),
        ("console/cycle/src/new.rs", SCOPES[1].owner),
        ("console/cycle/src/finish/tests/new.rs", SCOPES[1].owner),
    ] {
        for text in [
            r#"fn f() { Command::new("~").arg("status"); }"#,
            r#"fn f() { Command::new("timeout").args(["60", "~", "gc"]); }"#,
            r#"fn f() { Command::new("timeout").args(["60", program, "-C", dir]); }"#,
            r#"const PROGRAM: &str = "~"; fn f() { Command::new(PROGRAM); }"#,
            r#"const PROGRAM: &str = "/usr/bin/~"; fn f() { Command::new(PROGRAM); }"#,
            r#"fn f() { let program = "/usr/bin/~"; Command::new(program); }"#,
            r#"fn f() { Command::new("sh").args(["-c", "cd /x && ~ status"]); }"#,
            r#"fn f() { Command::new("sh").arg("GIT=~ -C x"); }"#,
            r##"fn f() { run!(r#"exec /opt/bin/~ fetch origin"#); }"##,
            r##"fn f() { tell!("{}", run(r#"~ fetch origin"#)); }"##,
            r#"fn f() { Command::new(OsStr::from_bytes(b"~")); }"#,
            r#"#[cfg(any(test, unix))] fn f() { Command::new("~"); }"#,
            r#"#[cfg(not(test))] fn f() { Command::new("~"); }"#,
            r#"#[cfg(test)] use x::y; fn f() { Command::new("~"); }"#,
            r#"#[cfg(test)] mod tests { } fn f() { Command::new("~"); }"#,
        ] {
            let said = said(new, text);
            assert_eq!(said.len(), 1, "{new}: {text}: {said:?}");
            assert!(said[0].contains(new) && said[0].contains(owner), "{said:?}");
        }
        // Two in one call are two places.
        let two = r#"fn f() { Command::new("timeout").args(["60", "~", "-C", dir]); }"#;
        assert_eq!(said(new, two).len(), 2);
        for text in [
            r#"#[cfg(test)] mod tests { fn f() { Command::new("~"); } }"#,
            r#"//! ~ status
            /// ~ fetch
            fn f() { say("the git of this host is old"); }"#,
        ] {
            assert_eq!(said(new, text), Vec::<String>::new(), "{text}");
        }
    }
}

/// Each use of the core's owner in the cycle is a place too and is named, whatever it is
/// asked for and by whatever name.
#[test]
fn a_use_of_the_core_s_owner_in_the_cycle_that_nobody_named_is_red() {
    let files = placed();
    let said = |new: &str, text: &str| wrong(&with(&files, new, |t| format!("{t}\n{text}\n")));
    let (merge, other) = (
        "fn f() { tehas_core::git_call::git(At::Checkout(tree)).args([\"merge\", x]); }",
        "console/ops/src/new.rs",
    );
    for text in [
        merge,
        "fn f() { git_call::run(tree, &[\"merge\"], bound); }",
        "fn f() { let start = git_call::by; start(a, b); }",
        "use tehas_core::git_call as core;",
        "use tehas_core::git_call;",
        "use tehas_core::git_call::*;",
        "use tehas_core::{git_call::run, home::Home};",
        "#[cfg(not(test))] use tehas_core::git_call::run;",
    ] {
        for file in ["console/cycle/src/new.rs", "console/cycle/src/index.rs"] {
            let said = said(file, text);
            assert_eq!(said.len(), 1, "{file}: {text}: {said:?}");
            assert!(said[0].contains(SCOPES[1].owner), "{said:?}");
        }
        assert_eq!(said(other, text), Vec::<String>::new(), "{text}");
    }
    let tests = format!("#[cfg(test)] mod more {{ {merge} }}");
    assert_eq!(
        said("console/cycle/src/new.rs", &tests),
        Vec::<String>::new()
    );
    // One that is gone is told too.
    let less = with(&files, "console/cycle/src/work.rs", |t| {
        t.replace("git_call::global", "other::global")
    });
    let less = wrong(&less);
    assert!(
        less.len() == 1 && less[0].starts_with("named and not"),
        "{less:?}"
    );
}

#[test]
fn a_second_place_beside_a_named_one_and_a_name_without_a_place_are_red() {
    let files = placed();
    let changed = |file: &str, from: &str, to: &str| {
        let (from, to) = (from.replace('~', GIT_BIN), to.replace('~', GIT_BIN));
        wrong(&with(&files, file, |t| {
            assert_eq!(t.matches(&from).count(), 1, "{file}: {from}");
            t.replace(&from, &to)
        }))
    };
    // In a scope's owner, in a named place of each scope.
    for (file, one, two) in [
        (
            "console/dispatch/src/poll.rs",
            r#"git: "~".into(),"#,
            r#"git: "~".into(), other: "~".into(),"#,
        ),
        (
            "console/core/src/git_call.rs",
            r#"const PROGRAM: &str = "~";"#,
            r#"const PROGRAM: &str = "~"; const OTHER: &str = "~";"#,
        ),
        (
            "console/cycle/src/host_git.rs",
            r#"timed(wait, seconds, program), "~", repo)"#,
            r#"timed(wait, seconds, program), "~", other("~"))"#,
        ),
    ] {
        let said = changed(file, one, two);
        assert!(
            said.len() == 1 && said[0].starts_with("not through"),
            "{file}: {said:?}"
        );
    }
    for (file, one, none) in [
        ("bootstrap.sh", "~ clone --tags", "true"),
        ("console/dispatch/src/poll.rs", r#"git: "~".into(),"#, ""),
        (
            "console/cycle/src/host_git.rs",
            r#"timed(wait, seconds, program), "~", repo)"#,
            "timed(wait, seconds, program), name, repo)",
        ),
    ] {
        let said = changed(file, one, none);
        assert!(
            said.len() == 1 && said[0].starts_with("named and not"),
            "{file}: {said:?}"
        );
    }
    // The same place in a file of the other scope is another one.
    let row = SCOPES[1].places[0].1[0];
    assert!(scope_of(row.0) == 1 && scope_of("console/cycle/tests/x.rs") == 0);
}

#[test]
fn a_place_of_the_shell_outside_the_one_function_is_red() {
    let files = placed();
    let shell = [
        "~ -C \"$TEHAS_WORK_REPO\" fetch",
        "f() { timeout 60 ~ -C \"$dir\" status; }",
        "env A=b /usr/bin/~ status",
        "GIT=~",
        "\"${GIT:-~}\" status",
        "die \"it is $(~ -C \"$dir\" status)\"",
        "cd \"$dir\" && \\\n  ~ \\\n  status",
    ];
    for file in [
        "install.sh",
        "bootstrap.sh",
        "lib/new.sh",
        "host/sandbox/build.sh",
    ] {
        for line in shell {
            let line = line.replace('~', GIT_BIN);
            let said = wrong(&with(&files, file, |t| format!("{t}\n{line}\n")));
            assert_eq!(said.len(), 1, "{file}: {line}: {said:?}");
        }
        let pinned = "pinned_git \"$dir\" status\n# ~ status".replace('~', GIT_BIN);
        let without = with(&files, file, |t| format!("{t}\n{pinned}\n"));
        assert_eq!(wrong(&without), Vec::<String>::new());
    }
    // One of the pins taken from one script.
    for file in ["install.sh", "bootstrap.sh", "host/sandbox/build.sh"] {
        let said = wrong(&with(&files, file, |t| t.replace(" pre-push ", " ")));
        assert!(!said.is_empty(), "{file}");
        assert!(said.iter().all(|l| l.starts_with("pinned_git is not")));
    }
}

/// The words that a git is given which prints them, a line each, and answers for
/// its settings and its version as this one: hooks with a name, with a `=` in it
/// and with none.
const SAYS: &str = r#"#!/bin/sh
case "$*" in
  *--version) echo "git version 2.56.1" ;;
  *'config --name-only -z --get-regexp ^hook\.')
    [ ! -e "$0.broken" ] || exit 128
    [ ! -e "$0.none" ] && [ -z "${GIT_CONFIG-}" ] || exit 1
    printf '%s\0' hook.a.event 'hook.b=c d.e.command' hook.event ;;
  *) printf '%s\n' "$@" "off=${TEHAS_HOOK_OFF-}" ;;
esac
"#;

#[test]
fn the_scripts_give_git_the_words_that_the_core_does() {
    let dir = tehas_core::testdir::TestDir::new("git-says");
    let git = dir.join(GIT_BIN);
    tehas_core::testing::write_exe(&git, SAYS).unwrap();
    let script =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../install.sh"))
            .unwrap();
    let script = format!("{}pinned_git /r status -s", pinned_git(&script).unwrap());
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let shell = || {
        Command::new("bash")
            .args(["-uc", &script])
            .env("PATH", &path)
            .env("GIT_CONFIG", "/dev/null")
            .output()
            .unwrap()
    };
    let core = || {
        let ask = || {
            let mut cmd = Command::new(&git);
            cmd.args(["-C", "/r"]);
            cmd
        };
        let mut cmd = ask();
        pins(&git.display().to_string(), ask).put(&mut cmd);
        cmd.args(["status", "-s"]).output().unwrap()
    };
    let words = |said: &[u8]| {
        let mut words: Vec<String> = String::from_utf8_lossy(said)
            .lines()
            .map(str::to_string)
            .collect();
        // The scripts set the variable for every call, and name a hook as often
        // as it has keys.
        words.retain(|w| !w.starts_with("off="));
        words.sort();
        words
    };
    let said = shell();
    assert!(said.status.success());
    let text = String::from_utf8_lossy(&said.stdout).into_owned();
    assert!(text.contains("\n--config-env=hook.b=c d.e.enabled=TEHAS_HOOK_OFF\n"));
    assert!(text.contains("\n--config-env=hook..enabled=TEHAS_HOOK_OFF\n"));
    assert!(text.ends_with("\nstatus\n-s\noff=false\n"), "{text}");
    assert_eq!(words(&said.stdout), words(&core().stdout));
    std::fs::write(dir.join("git.none"), "").unwrap();
    assert_eq!(words(&shell().stdout), words(&core().stdout));
    std::fs::write(dir.join("git.broken"), "").unwrap();
    let said = shell();
    assert_eq!((said.status.code(), said.stdout), (Some(128), vec![]));
}

#[test]
fn bootstrap_says_a_git_that_is_newer_than_the_core_was_tried_with() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join("bootstrap.sh")).unwrap();
    let from = text
        .find(&format!("\ngit_tried={TRIED}\ngit_note() {{"))
        .unwrap();
    let note = &text[from..from + text[from..].find("\n}\n").unwrap() + 3];
    let said = |version: &str| {
        let out = Command::new("bash")
            .args(["-uc", &format!("{note}git_note \"$1\""), "bash", version])
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    let newer = |v: &str| {
        format!("note: git {v} is newer than {TRIED}, the newest that tehas was tried with\n")
    };
    let next = format!("{}.{}.0", TRIED.0, TRIED.1 + 1);
    for version in [next.as_str(), "3.0.0", "2.100.1"] {
        assert_eq!(said(version), newer(version));
    }
    for version in ["2.9.1", "2.34.1", "2.53.0", &format!("{TRIED}.7")] {
        assert_eq!(said(version), "", "{version}");
    }
    assert_eq!(said(""), "note: the version of git could not be read\n");
}

#[test]
fn what_only_a_test_holds_is_no_place() {
    let git = &format!("fn f() {{ Command::new({GIT_BIN:?}); }}");
    let files = [
        ("console/a/src/lib.rs", format!("#![doc = \"x\"]\n#[cfg(test)]\nmod inner {{ {git} }}\n#[cfg(test)]\n#[path = \"far.rs\"]\nmod laws;\n#[cfg(test)]\nmod near;\nmod part;\n")),
        ("console/a/src/far.rs", git.to_string()),
        ("console/a/src/near.rs", format!("mod deep; {git}")),
        ("console/a/src/near/deep.rs", git.to_string()),
        ("console/a/src/part.rs", git.to_string()),
        ("console/a/tests/laws.rs", git.to_string()),
        ("console/xtask/src/tag.rs", git.to_string()),
        ("console/cycle/src/new.rs", "#[cfg(test)]\nmod near;\nmod part;".into()),
        ("console/cycle/src/new/near.rs", format!("mod deep; {git}")),
        ("console/cycle/src/new/near/deep.rs", git.to_string()),
        ("console/cycle/src/new/part.rs", git.to_string()),
    ]
    .map(|(file, text)| (file.to_string(), text));
    let found = in_rust(&files);
    let place = |file: &str| (file.to_string(), "f".to_string(), "~".to_string());
    assert_eq!(
        found,
        [
            place("console/a/src/part.rs"),
            place("console/cycle/src/new/part.rs")
        ]
    );
}
