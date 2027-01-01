//! The commands `.pi/work.json` gives pi-rukas's lean driver: `lean-test` runs
//! one test target's file, `lean-roster` runs the test targets src/choose.rs
//! chooses, every one of the workspace without a base, and writes a JUnit
//! report of each test, which lean compares between the head and the base of
//! a run, and `lean-format` formats one
//! submitted test before lean freezes it.
//!
//! Lean freezes tests as files. A file is a test target of its own, or a
//! module of one, as each file of a crate's `tests/it/main.rs` is. A module
//! runs its own tests alone, by their whole names, only where nothing outside
//! it can lean on it: see `own_module`. Any other module is a shared file.
//! Running alone is a speed-up for the edit loop, it can miss what only
//! another module's tests see; scripts/verify.sh is the check. Nor does it
//! see tests that share one process under `cargo test`, where they run at
//! once.
//! The roster builds its targets in one `cargo test`, which runs them one
//! after another through src/program.rs: it keeps each program's output
//! apart, which ties a result to its target.
//!
//! A shared file, such as a `common/mod.rs`, has no run of its own. Lean hands
//! one over all the same: every `*.rs` in a folder of `verify.testDirs` is a
//! test to it, and when a run edits one, lean puts the older version back and
//! reads any status but 0 as an older test that now fails. So `lean-test` runs
//! the targets that read the file. One that fails shows that the code does not
//! do what the older file checked. One that does not build shows only that the
//! newer tests need the newer file, as they do after any helper is added, so it
//! does not count. What this does not see: a run that makes a shared file
//! weaker and gives it something new that every target reading it needs.
//!
//! A file that no target reads as a module ends with 64, which lean reads as a
//! failure, and a person looks. That is right for the one there is, the source
//! of `console/operator/tests/wasi_laws/wasidemo.wasm`: the tests read the
//! built file beside it, so no run of theirs says anything of the source.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs::{File, TryLockError};
use std::io::{Error, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use crate::places::{self, Places};
use crate::program::{self, Left};
use crate::scratch::{self, Scratch};
use crate::timed;
use crate::workspace;

/// A test target: `cargo test -p <package> --test <target>` runs `file`.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Target {
    pub package: String,
    pub target: String,
    /// Relative to the checkout, as console/dispatch/tests/poll.rs.
    pub file: String,
}

/// The target whose file is `file`. A module of another target's file is not
/// one: [`readers`] has the targets of such a file.
pub fn target<'a>(all: &'a [Target], file: &str) -> Result<&'a Target, String> {
    all.iter()
        .find(|t| t.file == file)
        .ok_or_else(|| format!("{file}: not a test target of the workspace"))
}

/// The targets that read `file` as a module, at any depth.
pub fn readers<'a>(root: &Path, all: &'a [Target], file: &str) -> Vec<&'a Target> {
    let Ok(file) = root.join(file).canonicalize() else {
        return Vec::new();
    };
    all.iter()
        .filter(|t| module_files(&root.join(&t.file)).contains(&file))
        .collect()
}

/// The files of the modules that the target file `main` declares, and of
/// theirs.
pub(crate) fn module_files(main: &Path) -> BTreeSet<PathBuf> {
    module_tree(main).into_keys().collect()
}

/// How a target reaches one file of its modules.
#[derive(Debug, Default)]
struct Reached {
    /// Each module path it is declared at: `one` for a `mod one;` of the
    /// target file, `one::deep` for a `mod deep;` of that.
    paths: Vec<Vec<String>>,
    /// Whether a declaration of it carries `#[macro_use]`.
    macro_use: bool,
}

/// [`module_files`], each with how the target reaches it.
fn module_tree(main: &Path) -> BTreeMap<PathBuf, Reached> {
    let mut seen = BTreeMap::new();
    // Each file with the folder that its modules are in, and its path.
    let mut todo = vec![(main.to_path_buf(), folder(main), Vec::new())];
    while let Some((file, dir, at_path)) = todo.pop() {
        let Ok(src) = std::fs::read_to_string(&file) else {
            continue;
        };
        for m in modules(&src) {
            let Some(at) = m.file(&folder(&file), &dir) else {
                continue;
            };
            let Ok(path) = at.canonicalize() else {
                continue;
            };
            // `x/mod.rs` and a file named by a path have their modules beside
            // them, `x.rs` has them in `x/`.
            let beside = m.path.is_some() || at.ends_with("mod.rs");
            let inner = match beside {
                true => folder(&at),
                false => at.with_extension(""),
            };
            let mut named = at_path.clone();
            named.push(m.name);
            let first = !seen.contains_key(&path);
            let reached: &mut Reached = seen.entry(path).or_default();
            reached.paths.push(named.clone());
            reached.macro_use |= m.macro_use;
            if first {
                todo.push((at, inner, named));
            }
        }
    }
    seen
}

/// The module of `file` in the one target that reads it, as `one::deep`,
/// where that module's own tests are all that a change of `file` can turn.
/// It fails closed: any doubt makes `file` a shared file, whose readers run
/// whole. So the module is reached at one module path, with no
/// `#[macro_use]`; it [`stands_alone`]; and no other file of the target has
/// its name as a word, but for the `mod <name>;` that declares it.
fn own_module<'a>(root: &Path, all: &'a [Target], file: &str) -> Option<(&'a Target, String)> {
    let file = root.join(file).canonicalize().ok()?;
    let mut found = all.iter().filter_map(|t| {
        let main = root.join(&t.file);
        let tree = module_tree(&main);
        tree.contains_key(&file).then_some((t, main, tree))
    });
    let (t, main, tree) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let me = &tree[&file];
    let [path] = me.paths.as_slice() else {
        return None;
    };
    // A parent mounted twice mounts this file twice; the tree walks it once.
    let above = |r: &Reached| r.paths.iter().any(|p| path.starts_with(p) && p != path);
    if tree.values().any(|r| above(r) && r.paths.len() > 1) {
        return None;
    }
    let read = |f: &Path| std::fs::read_to_string(f).unwrap_or_default();
    if me.macro_use || !stands_alone(&read(&file)) {
        return None;
    }
    let program = tree.keys().map(|f| read(f)).chain([read(&main)]);
    if program.into_iter().any(|src| mounts_unseen(&src)) {
        return None;
    }
    let (name, parent) = (&path[path.len() - 1], &path[..path.len() - 1]);
    let main_at = main.canonicalize().unwrap_or_else(|_| main.clone());
    let declares = |f: &Path| match parent.is_empty() {
        true => f == main_at,
        false => tree
            .get(f)
            .is_some_and(|r| r.paths.iter().any(|p| p == parent)),
    };
    let mut folders: BTreeSet<PathBuf> = tree.keys().map(|f| folder(f)).collect();
    folders.insert(tests_folder(&main));
    let shared = rust_files(&folders)
        .iter()
        .filter(|f| **f != file)
        .any(|f| {
            let src = read(f);
            let src = match declares(f) {
                true => undeclared(&src, name),
                false => src,
            };
            has_word(&src, name)
        });
    (!shared).then(|| (t, path.join("::")))
}

/// The `tests` folder that holds `main`, or its own folder.
fn tests_folder(main: &Path) -> PathBuf {
    let canonical = main.canonicalize().unwrap_or_else(|_| main.to_path_buf());
    let found = canonical
        .ancestors()
        .find(|d| d.file_name().is_some_and(|n| n == "tests"));
    found.map_or_else(|| folder(&canonical), Path::to_path_buf)
}

/// Every `*.rs` in `folders` and below them, but in a `target` folder.
fn rust_files(folders: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let mut todo: Vec<PathBuf> = folders.iter().cloned().collect();
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let (p, Ok(kind)) = (e.path(), e.file_type()) else {
                continue;
            };
            if kind.is_dir() && e.file_name() != "target" {
                todo.push(p);
            } else if kind.is_file() && p.extension().is_some_and(|x| x == "rs") {
                out.insert(p.canonicalize().unwrap_or(p));
            }
        }
    }
    out
}

/// Whether `src` can mount or take in code the module tree does not follow:
/// an `include!`, a `#[cfg_attr(..., path = ...)]` or an inline `mod x {`.
fn mounts_unseen(src: &str) -> bool {
    src.contains("include!(")
        || src.lines().any(|l| {
            let cfg_path = l.contains("cfg_attr(") && l.contains("path");
            let l = item_text(l);
            cfg_path || (l.starts_with("mod ") && l.contains('{'))
        })
}

/// A line of Rust with the attributes before it on the line, `pub`,
/// `pub(...)` and `unsafe` taken off.
fn item_text(l: &str) -> &str {
    let mut l = l.trim_start();
    while l.starts_with("#[") {
        let mut depth = 0;
        let end = l.char_indices().skip(1).find_map(|(i, c)| {
            depth += match c {
                '[' => 1,
                ']' => -1,
                _ => 0,
            };
            (depth == 0).then_some(i)
        });
        let Some(end) = end else { return l };
        l = l[end + 1..].trim_start();
    }
    let l = match l.strip_prefix("pub") {
        Some(p) if p.starts_with('(') => p.split_once(')').map_or(l, |(_, m)| m),
        Some(p) if p.starts_with(' ') => p,
        _ => l,
    };
    let l = l.trim_start();
    l.strip_prefix("unsafe ").unwrap_or(l).trim_start()
}

/// What a module may not name to run alone: switches of the whole process.
const PROCESS_WIDE: [&str; 8] = [
    "set_var",
    "remove_var",
    "set_current_dir",
    "set_hook",
    "take_hook",
    "force_fallback_walk",
    "umask",
    "setrlimit",
];

/// Whether the text of a module can change no test but its own: a leaf, with
/// a test, that makes no macro, implements nothing, holds no static, names no
/// other file by `#[path]`, takes in no Rust source and switches nothing of
/// the whole process.
fn stands_alone(src: &str) -> bool {
    let item = |l: &str, word: &str| {
        let l = item_text(l);
        l.strip_prefix(word)
            .is_some_and(|rest| rest.starts_with([' ', '<', '\t', '{']) || rest.is_empty())
    };
    let sources = ["include!(", "include_str!(", "include_bytes!("];
    let takes_rust = sources.iter().any(|way| {
        src.match_indices(way).any(|(i, _)| {
            let call = &src[i..];
            call[..call.find(')').unwrap_or(call.len())].contains(".rs\"")
        })
    });
    modules(src).is_empty()
        && src.contains("#[test]")
        && !src.contains("macro_rules!")
        && !src.contains("#[macro_export]")
        && !src.contains("#[path")
        && !src.contains("include!(")
        && !takes_rust
        && !PROCESS_WIDE.iter().any(|w| src.contains(w))
        && !src
            .lines()
            .any(|l| item(l, "impl") || item(l, "static") || item(l, "mod"))
}

/// `src` without the `mod <name>;` that declares the module, all else kept.
fn undeclared(src: &str, name: &str) -> String {
    let decl = format!("mod {name};");
    let ident = |c: char| c == '_' || c.is_ascii_alphanumeric();
    let mut out = String::new();
    let mut rest = src;
    while let Some(i) = rest.find(&decl) {
        let own = !rest[..i].ends_with(ident);
        out.push_str(&rest[..i]);
        if !own {
            out.push_str(&decl);
        }
        rest = &rest[i + decl.len()..];
    }
    out.push_str(rest);
    out
}

/// Whether `src` has `word` as a word of its own.
fn has_word(src: &str, word: &str) -> bool {
    let ident = |c: char| c == '_' || c.is_ascii_alphanumeric();
    src.match_indices(word)
        .any(|(i, _)| !src[..i].ends_with(ident) && !src[i + word.len()..].starts_with(ident))
}

/// What follows `cargo test` and the target for the run: with `module`, its
/// tests by their whole names.
fn run_args(module: Option<&str>, names: &[String]) -> Vec<String> {
    match module {
        None => Vec::new(),
        Some(_) => ["--", "--exact"]
            .map(String::from)
            .into_iter()
            .chain(names.iter().cloned())
            .collect(),
    }
}

/// The tests of `listed` in `module` or in a module of it.
fn in_module(listed: Vec<String>, module: &str) -> Vec<String> {
    let prefix = format!("{module}::");
    listed
        .into_iter()
        .filter(|n| n.starts_with(&prefix))
        .collect()
}

fn folder(file: &Path) -> PathBuf {
    file.parent().unwrap_or(Path::new("")).to_path_buf()
}

/// A `mod x;` line, with the `#[path]` above it.
#[derive(Debug, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub path: Option<String>,
    pub macro_use: bool,
}

impl Module {
    /// Its file, where there is one: its path from `beside`, the folder of the
    /// file that declares it, or `x.rs` or `x/mod.rs` in `dir`.
    fn file(&self, beside: &Path, dir: &Path) -> Option<PathBuf> {
        let at = match &self.path {
            Some(p) => vec![beside.join(p)],
            None => vec![
                dir.join(format!("{}.rs", self.name)),
                dir.join(&self.name).join("mod.rs"),
            ],
        };
        at.into_iter().find(|f| f.is_file())
    }
}

/// The modules `src` declares in files of their own.
pub fn modules(src: &str) -> Vec<Module> {
    let mut out = Vec::new();
    let (mut path, mut macro_use) = (None, false);
    for l in src.lines().map(str::trim) {
        if let Some(p) = l.strip_prefix("#[path = \"") {
            path = p.split('"').next().map(str::to_string);
            continue;
        }
        if l.starts_with("#[macro_use]") {
            macro_use = true;
            continue;
        }
        // Another attribute or a comment may stand between the two.
        if l.is_empty() || l.starts_with("#[") || l.starts_with("//") {
            continue;
        }
        let (path, macro_use) = (path.take(), std::mem::take(&mut macro_use));
        let l = match l.strip_prefix("pub") {
            Some(p) if p.starts_with('(') => p.split_once(") ").map_or(l, |(_, m)| m),
            Some(p) => p.trim_start(),
            None => l,
        };
        // A comment may follow on the line.
        let name = l.strip_prefix("mod ").and_then(|m| m.split_once(';'));
        let Some((name, _)) = name else { continue };
        let name = name.trim();
        if !name.is_empty() && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()) {
            out.push(Module {
                name: name.to_string(),
                path,
                macro_use,
            });
        }
    }
    out
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Outcome {
    Passed,
    Failed,
    Ignored,
}

/// One test as libtest reported it.
#[derive(Debug, PartialEq, Eq)]
pub struct Case {
    pub name: String,
    pub outcome: Outcome,
}

/// The `test <name> ... ok|FAILED|ignored` lines of one target's run, up to
/// what its failed tests wrote.
pub fn cases(stdout: &str) -> Vec<Case> {
    let mut out = Vec::new();
    for line in stdout.lines().take_while(|l| *l != "failures:") {
        let Some(rest) = line.trim().strip_prefix("test ") else {
            continue;
        };
        let Some((name, verdict)) = rest.rsplit_once(" ... ") else {
            continue;
        };
        let outcome = match verdict.split([' ', ',']).next() {
            Some("ok") => Outcome::Passed,
            Some("FAILED") => Outcome::Failed,
            Some("ignored") => Outcome::Ignored,
            _ => continue,
        };
        out.push(Case {
            name: name.to_string(),
            outcome,
        });
    }
    out
}

/// A JUnit report. Each test is named `<package>::<target>` and its libtest
/// path, the same in any checkout, so the head's run and the base's name it
/// alike. An ignored test is left out, since lean reads a skipped one as
/// passing. `times` are those of the programs, in the order of `runs`.
pub fn report(runs: &[(Target, Vec<Case>)], times: &[Duration]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n");
    for (at, (t, cases)) in runs.iter().enumerate() {
        let time = times.get(at).map_or(0.0, Duration::as_secs_f64);
        let ran: Vec<&Case> = cases
            .iter()
            .filter(|c| c.outcome != Outcome::Ignored)
            .collect();
        let class = esc(&format!("{}::{}", t.package, t.target));
        let failures = ran.iter().filter(|c| c.outcome == Outcome::Failed).count();
        let _ = writeln!(
            s,
            "<testsuite name=\"{class}\" tests=\"{}\" failures=\"{failures}\" time=\"{time:.1}\">",
            ran.len()
        );
        for c in ran {
            let _ = write!(
                s,
                "<testcase classname=\"{class}\" name=\"{}\"",
                esc(&c.name)
            );
            if c.outcome == Outcome::Failed {
                s.push_str("><failure message=\"failed\"/></testcase>\n");
            } else {
                s.push_str("/>\n");
            }
        }
        s.push_str("</testsuite>\n");
    }
    s.push_str("</testsuites>\n");
    s
}

fn esc(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The name of the test that stands for a target's build: passing when the
/// target built, failing when not. A Rust test path holds no parentheses, so
/// it names no real test. A build that breaks at the head and not at the base
/// is then a test that newly fails, which the builder can fix.
pub const BUILD: &str = "(build)";

/// How many tests a target's program names, the ignored ones too: libtest's
/// `running <n> tests`. None when it did not come to its tests.
fn named(stdout: &str) -> Option<usize> {
    stdout.lines().find_map(|l| {
        let n = l.trim_start().strip_prefix("running ")?;
        n.split(' ').next()?.parse().ok()
    })
}

/// Whether a target's run reached its tests.
pub fn built(stdout: &str) -> bool {
    named(stdout).is_some()
}

/// Whether a verdict's name is that of the test `listed`.
pub fn is(verdict: &str, listed: &str) -> bool {
    verdict.strip_suffix(" - should panic").unwrap_or(verdict) == listed
}

/// What a program that came to its tests leaves without a word, whatever it
/// ended with: a test that ends the process with 0 takes the others with it.
/// A verdict whose line a child of the test wrote into is missing too. `listed`
/// are the tests of the program by its own list, since a child may write lines
/// that look like verdicts.
fn missing(stdout: &str, listed: &[String]) -> Option<String> {
    let (named, cases) = (named(stdout)?, cases(stdout));
    let mut lost = listed.to_vec();
    lost.retain(|t| !cases.iter().any(|c| is(&c.name, t)));
    if named != listed.len() || !lost.is_empty() {
        let (n, some) = (lost.len(), lost[..lost.len().min(5)].join(", "));
        return Some(format!(
            "names {named} tests and gave no verdict of {n}: {some}"
        ));
    }
    let last = stdout.lines().any(|l| l.starts_with("test result: "));
    (!last).then(|| "ended before its last line".to_string())
}

/// The name of the test that stands for a target having tests, each with a
/// verdict, in every checkout alike, as [`BUILD`]. A program that names none
/// is red: a file that a missing feature empties would pass unseen. One whose
/// tests are all ignored passes, as its source gives each of them that mark.
pub const TESTS: &str = "(tests)";

/// The programs that may name no test, as `<package>::<target>`, each with why.
/// One that is gone or names tests again is red until it leaves the list.
const NO_TESTS: &[(&str, &str)] = &[];

/// [`TESTS`] of a program that names `named` tests, and stands in the list of
/// those that may name none or not.
fn has_tests(named: usize, listed: bool) -> Case {
    Case {
        name: TESTS.to_string(),
        outcome: match (named == 0) == listed {
            true => Outcome::Passed,
            false => Outcome::Failed,
        },
    }
}

/// The entries of `list` that are no target of `all`.
fn gone(list: &[(&str, &str)], all: &[Target]) -> Vec<Target> {
    list.iter()
        .filter_map(|(program, _)| program.split_once("::"))
        .filter(|(p, t)| !all.iter().any(|a| a.package == *p && a.target == *t))
        .map(|(package, target)| Target {
            package: package.into(),
            target: target.into(),
            file: String::new(),
        })
        .collect()
}

/// Builds in the checkout's own folder, whatever `CARGO_TARGET_DIR` says.
/// Lean runs the roster at the head and in a worktree of the base, and cargo
/// tells what to build again by file times alone: in one folder it would take
/// the base's build for the head's, which has older files.
fn cargo(root: &Path, command: &str) -> Command {
    let mut c = Command::new("cargo");
    c.args([command, "--locked", "--offline", "--manifest-path"])
        .arg(root.join("console/Cargo.toml"))
        .env("CARGO_TARGET_DIR", root.join("console/target"))
        .current_dir(root);
    c
}

fn cargo_test(root: &Path) -> Command {
    cargo(root, "test")
}

/// The empty file lean hands `verify.test` once before a run, to ask whether
/// the runner starts at all. Exit 0 answers yes.
pub const PROBE: &str = ".lean-runner-probe.test";

/// Whether `file` is lean's runner probe, in any directory.
pub fn is_probe(file: &str) -> bool {
    Path::new(file).file_name().and_then(|n| n.to_str()) == Some(PROBE)
}

/// `lean-test`: run the one file. Its status is cargo's. Lean's probe gets 0:
/// the workspace's targets were read, so the runner started.
pub fn run_test(root: &Path, all: &[Target], file: &str) -> u8 {
    if is_probe(file) {
        return 0;
    }
    let t = match target(all, file) {
        Ok(t) => t,
        Err(e) => {
            // A module of one target's tests: those of the module alone.
            if let Some((t, module)) = own_module(root, all, file) {
                return run_marked(root, all, t, Some(&module)).unwrap_or_else(|e| {
                    eprintln!("lean-test: could not run: {e}");
                    2
                });
            }
            let readers = readers(root, all, file);
            if readers.is_empty() {
                eprintln!("lean-test: {e}, and none reads it");
                return 64;
            }
            return run_readers(root, all, &readers, file);
        }
    };
    let path = root.join(file);
    let missing = std::fs::read_to_string(&path)
        .map(|src| missing_modules(&src, path.parent().unwrap_or(root)))
        .unwrap_or_default();
    if !missing.is_empty() {
        // Not the file's name: lean reads an exit that names the file as a
        // red test, and a test red for want of its own module is no proof.
        eprintln!(
            "lean-test: the test declares modules with no file: {}",
            missing.join(", ")
        );
        return 1;
    }
    run_marked(root, all, t, None).unwrap_or_else(|e| {
        eprintln!("lean-test: could not run: {e}");
        2
    })
}

/// How cargo is asked for `t` alone: with the features of the whole workspace,
/// as the roster builds it, or by its package where another target has its
/// name, as --test takes a name in every package.
fn selection<'a>(all: &[Target], t: &'a Target) -> Vec<&'a str> {
    let mut args = match all.iter().filter(|a| a.target == t.target).count() {
        0 | 1 => vec!["--workspace"],
        _ => vec!["-p", &t.package],
    };
    args.extend(["--test", &t.target]);
    args
}

/// With `module`, only the tests of that module and its own modules run.
fn run_marked(
    root: &Path,
    all: &[Target],
    t: &Target,
    module: Option<&str>,
) -> std::io::Result<u8> {
    let one = selection(all, t);
    let packages = BTreeSet::from([t.package.as_str()]);
    let mark = Mark::begin(root, &packages)?;
    let built = cargo_test(root)
        .args(&one)
        // On past an error, so that every program it makes is in the messages.
        .args(["--no-run", "--no-fail-fast"])
        .arg("--message-format=json-render-diagnostics")
        .output()?;
    let build = read_build(&String::from_utf8_lossy(&built.stdout));
    mark.built(&build, &packages)?;
    let listed = cargo_test(root)
        .args(&one)
        .args(["--", "--list"])
        .output()?;
    let mut names = program::listed_in(&listed.stdout);
    if let Some(module) = module {
        names = in_module(names, module);
    }
    let status = if built.status.success() && listed.status.success() && names.is_empty() {
        // Without the file's name, which cargo's words hold: lean would read a
        // red test, and this is no word on the code.
        eprintln!("lean-test: the program names no test, so it proves nothing");
        mark.clear()?;
        return Ok(2);
    } else {
        eprint!("{}", String::from_utf8_lossy(&built.stderr));
        match built.status.success() {
            true => {
                // A file and no pipe, which a child left behind would hold.
                let (status, said) = in_folder(|dir| {
                    let out = dir.join("out");
                    let mut cargo = cargo_test(root);
                    cargo.args(&one).args(run_args(module, &names));
                    let status = cargo.stdout(File::create(&out)?).status()?;
                    Ok((status, std::fs::read(out)?))
                })?;
                std::io::stdout().write_all(&said)?;
                let said = String::from_utf8_lossy(&said);
                let missing = missing(&said, &names).or_else(|| {
                    let none = named(&said).is_none();
                    none.then(|| "ended before its tests".to_string())
                });
                if let (true, Some(why)) = (status.success(), missing) {
                    // With the file's name: a red test to lean.
                    eprintln!("lean-test: {}: {why}", t.file);
                    mark.clear()?;
                    return Ok(1);
                }
                status
            }
            false => built.status,
        }
    };
    mark.clear()?;
    Ok(status.code().map_or(1, |c| u8::try_from(c).unwrap_or(1)))
}

/// The programs of a `lean-test`, named in the target folder until they are
/// removed. Lean writes the base's text of an edited test, runs it, and puts
/// the head's back with its old file time, by which cargo would take the
/// base's program for the head's. So each program is removed after its run, or
/// after a build that fails elsewhere in the package. Lean may kill that run
/// at any moment: `lean-test` and `lean-roster` clear what a run before them
/// left, before they build.
///
/// What is left: in the gate of a killed run lean goes on to `verify.fast` and
/// `verify.full`, and scripts/verify.sh reads no mark. It can then be red on
/// the older test, which costs a fix round for nothing. That gate is never
/// green, as lean could not judge the killed run.
struct Mark<'a> {
    root: &'a Path,
}

/// A line of the mark: a package whose build began, or a program it built.
const PACKAGE: &str = "package ";
const PROGRAM: &str = "program ";

fn mark_file(root: &Path) -> PathBuf {
    root.join("console/target/lean-test.mark")
}

impl<'a> Mark<'a> {
    /// Before the build, when no program has a name yet.
    fn begin(root: &'a Path, packages: &BTreeSet<&str>) -> std::io::Result<Mark<'a>> {
        let mark = Mark { root };
        mark.write(packages.iter().map(|p| format!("{PACKAGE}{p}")))?;
        Ok(mark)
    }

    /// What was built. After a build that is not whole, programs are built
    /// again by their package, under names not known yet: then the packages stay.
    fn built(&self, build: &Build, packages: &BTreeSet<&str>) -> std::io::Result<()> {
        let programs = build.programs.values();
        let programs = programs.map(|p| format!("{PROGRAM}{}", p.display()));
        let packages = packages.iter().filter(|_| !build.whole);
        self.write(programs.chain(packages.map(|p| format!("{PACKAGE}{p}"))))
    }

    /// In one step: a kill leaves the old lines or the new ones.
    fn write(&self, lines: impl Iterator<Item = String>) -> std::io::Result<()> {
        let new = self.root.join("console/target/lean-test.mark.new");
        // Made anew: a link that stands there would be written through.
        match std::fs::remove_file(&new) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            done => done?,
        }
        let text: String = lines.map(|l| l + "\n").collect();
        File::create_new(&new)?.write_all(text.as_bytes())?;
        std::fs::rename(new, mark_file(self.root))
    }

    fn clear(self) -> std::io::Result<()> {
        clear(self.root)
    }
}

/// How long one lean command waits for another in the same checkout.
const WAIT: Duration = Duration::from_secs(60);

/// The target folder for one lean command alone, cleared of what a killed
/// `lean-test` left. Held until the file is dropped or the process ends.
pub fn hold(root: &Path) -> std::io::Result<File> {
    hold_within(root, WAIT)
}

fn hold_within(root: &Path, wait: Duration) -> std::io::Result<File> {
    std::fs::create_dir_all(root.join("console/target"))?;
    let at = root.join("console/target/lean.lock");
    // As it is, never emptied: it may be a link.
    let lock = File::options().append(true).create(true).open(&at)?;
    let begun = Instant::now();
    while let Err(e) = lock.try_lock() {
        match e {
            TryLockError::Error(e) => return Err(e),
            TryLockError::WouldBlock if begun.elapsed() >= wait => {
                let at = at.display();
                return Err(Error::other(format!("another lean command holds {at}")));
            }
            TryLockError::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    clear(root)?;
    Ok(lock)
}

/// Removes what the mark names, then the mark. It stays when that fails, and
/// nothing may be built then.
fn clear(root: &Path) -> std::io::Result<()> {
    let mark = mark_file(root);
    let text = match std::fs::read_to_string(&mark) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        text => text?,
    };
    let target = root.join("console/target").canonicalize()?;
    let packages = workspace::cargo_metadata(root)
        .and_then(|json| workspace::packages(&json))
        .ok_or_else(|| Error::other("cargo metadata failed"))?;
    let lines: Option<Vec<Line>> = text.lines().map(|l| line(l, &target, &packages)).collect();
    let cleared = match lines {
        Some(lines) => lines.iter().try_for_each(|l| l.clear(root)),
        None => Err(Error::other(
            "it holds a line that lean-test does not write",
        )),
    };
    cleared
        .and_then(|()| std::fs::remove_file(&mark))
        .map_err(|e| {
            let mark = mark.display();
            Error::other(format!("cannot clear {mark}, a person may delete it: {e}"))
        })
}

/// What a line of the mark may have removed.
enum Line<'a> {
    Program(&'a Path),
    Package(&'a str),
}

/// A program by its absolute path whose real folder lies in `target`, or a
/// package of the workspace. Nothing else is a line.
fn line<'a>(line: &'a str, target: &Path, packages: &[String]) -> Option<Line<'a>> {
    if let Some(package) = line.strip_prefix(PACKAGE) {
        let known = packages.iter().any(|p| p == package);
        return known.then_some(Line::Package(package));
    }
    let program = Path::new(line.strip_prefix(PROGRAM)?);
    // The folder may be gone, with the program: then the nearest one there is.
    let folder = program
        .ancestors()
        .skip(1)
        .find_map(|d| d.canonicalize().ok())?;
    (program.is_absolute() && folder.starts_with(target)).then_some(Line::Program(program))
}

impl Line<'_> {
    fn clear(&self, root: &Path) -> std::io::Result<()> {
        match self {
            Line::Program(program) => match std::fs::remove_file(program) {
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
                done => done,
            },
            Line::Package(package) => {
                let out = cargo(root, "clean").args(["-p", package]).output()?;
                let why = String::from_utf8_lossy(&out.stderr);
                match out.status.success() {
                    true => Ok(()),
                    false => Err(Error::other(format!("cargo clean -p {package}: {why}"))),
                }
            }
        }
    }
}

/// What the run of a target that reads a shared file says of that file.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Reader {
    Passed,
    Failed,
    /// It did not compile with this version of the file: no word on the tests.
    NotBuilt,
}

/// [`Reader`] of a finished `cargo test`. Only a compile error is
/// [`Reader::NotBuilt`]: cargo that could not start its work is a failure, and
/// so is a test with no verdict.
pub fn reader(left: &Left) -> Reader {
    let (stdout, stderr) = (&left.stdout, &left.stderr);
    if left.ok && built(stdout) && missing(stdout, &left.tests).is_none() {
        Reader::Passed
    } else if !built(stdout) && stderr.contains("error: could not compile ") {
        Reader::NotBuilt
    } else {
        Reader::Failed
    }
}

/// `lean-test` of a shared file: run each target that reads it, built in one
/// go. 0 when none of them failed, 1 when one did, 2 when none did and one of
/// them names no test.
fn run_readers(root: &Path, all: &[Target], readers: &[&Target], file: &str) -> u8 {
    let names: BTreeSet<&str> = readers.iter().map(|t| t.target.as_str()).collect();
    // --test takes a name in every package.
    let asked: Vec<&Target> = all.iter().filter(|t| names.contains(&*t.target)).collect();
    let packages: BTreeSet<&str> = asked.iter().map(|t| t.package.as_str()).collect();
    let (scope, tests) = (["--workspace"], tests(&names));
    let said = in_folder(|dir| {
        let mark = Mark::begin(root, &packages)?;
        let mut cargo = cargo_test(root);
        cargo.args(["--no-run", "--no-fail-fast"]);
        let mut build = build(cargo, dir, &scope, &tests)?;
        mark.built(&build, &packages)?;
        run(root, &asked, &asked, dir, Limits::default(), &mut build)?;
        let (mut status, mut failed) = (0, false);
        for t in readers {
            let name = format!("{}::{}", t.package, t.target);
            let left = build.left(root, dir, t);
            // Cargo names each target it could not compile.
            let own = format!(
                "error: could not compile `{}` (test \"{}\")",
                t.package, t.target
            );
            let verdict = match left {
                Some(left) => (reader(&left), left),
                None if build.stderr.contains(&own) => (Reader::NotBuilt, Left::default()),
                None => {
                    let one = selection(all, t);
                    let out = cargo_test(root).args(&one).output()?;
                    let list = cargo_test(root).args(one).args(["--", "--list"]).output()?;
                    let left = Left {
                        tests: program::listed_in(&list.stdout),
                        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                        ok: out.status.success(),
                        ran: None,
                    };
                    (reader(&left), left)
                }
            };
            match verdict {
                (Reader::Passed, left) if named(&left.stdout) == Some(0) => {
                    eprintln!("lean-test: {name} names no test, so it proves nothing");
                    status = status.max(2);
                }
                (Reader::Passed, _) => eprintln!("lean-test: {name} passes with {file}"),
                (Reader::NotBuilt, _) => {
                    eprintln!("lean-test: {name} does not build with {file}, so it does not count");
                }
                (Reader::Failed, left) => {
                    let (stdout, stderr) = (left.stdout, left.stderr);
                    let why = missing(&stdout, &left.tests)
                        .map_or(String::new(), |why| format!(": it {why}"));
                    eprintln!("lean-test: {name} fails with {file}{why}\n{stdout}\n{stderr}");
                    failed = true;
                }
            }
        }
        mark.clear()?;
        Ok(if failed { 1 } else { status })
    });
    said.unwrap_or_else(|e| {
        eprintln!("lean-test: could not run: {e}");
        2
    })
}

fn tests<'a>(names: &BTreeSet<&'a str>) -> Vec<&'a str> {
    names.iter().flat_map(|n| ["--test", *n]).collect()
}

/// `f` with a new folder for what the programs leave, removed after it.
fn in_folder<T>(f: impl FnOnce(&Path) -> std::io::Result<T>) -> std::io::Result<T> {
    const NAME: &str = "tehas-lean-";
    let temp = std::env::temp_dir();
    scratch::forget_the_dead(&temp, NAME)?;
    let dir = temp.join(format!("{NAME}{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let done = f(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    done
}

/// The bounds of the test programs that cargo hands to src/program.rs.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Limits {
    /// How long one program may run.
    pub seconds: u64,
    /// How many run at once. None: as many as [`places::now`] finds room for
    /// when the build is done.
    pub at_once: Option<usize>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            seconds: 1200,
            at_once: None,
        }
    }
}

/// What cargo built.
#[derive(Default)]
struct Build {
    /// Each program by its source.
    programs: HashMap<PathBuf, PathBuf>,
    /// False when one did not build.
    whole: bool,
    stderr: String,
}

impl Build {
    /// What the program of `t` left in `dir`, when it ran.
    fn left(&self, root: &Path, dir: &Path, t: &Target) -> Option<Left> {
        program::left(dir, self.programs.get(&root.join(&t.file))?)
    }
}

/// Builds the targets that `scope` and `tests` name with `cargo`, all that it
/// can.
fn build(mut cargo: Command, dir: &Path, scope: &[&str], tests: &[&str]) -> std::io::Result<Build> {
    // Cargo may replace this very program when it builds the workspace, and
    // the mark of a killed run may have had it removed: by its process.
    std::fs::copy("/proc/self/exe", dir.join("runner"))?;
    let out = cargo
        .arg("--message-format=json-render-diagnostics")
        .args(scope)
        .args(tests)
        .output()?;
    let mut build = read_build(&String::from_utf8_lossy(&out.stdout));
    build.stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    Ok(build)
}

/// Cargo's messages, a JSON object on each line.
fn read_build(messages: &str) -> Build {
    let mut build = Build::default();
    for line in messages.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if v["reason"] == "build-finished" {
            build.whole = v["success"] == true;
        }
        if let (Some(src), Some(program)) =
            (v["target"]["src_path"].as_str(), v["executable"].as_str())
        {
            build
                .programs
                .insert(workspace::plain(src).into(), program.into());
        }
    }
    build
}

/// The targets that start before the others, with more tests at once: the
/// program that takes longest by far, and waits for most of it, would
/// otherwise end long after the rest. One that is no longer here changes
/// nothing.
const FIRST: &[&str] = &["dispatch_taken_off"];

/// Runs the programs of `asked`: those of laws on time alone, one program and
/// one test after another, then the others, some at once, those of [`FIRST`]
/// before the rest. Cargo hands each to src/program.rs, which leaves its output
/// in `dir`. Cargo runs none while one of them does not build. Gives the folder
/// their `TMPDIR` was, and how many ran at once.
fn run(
    root: &Path,
    asked: &[&Target],
    named: &[&Target],
    dir: &Path,
    limits: Limits,
    build: &mut Build,
) -> std::io::Result<(Scratch, Places)> {
    let scratch = Scratch::new(&std::env::temp_dir())?;
    let places = places::now(limits.at_once, scratch.dir());
    let at_once = places.at_once;
    let run = |scope: &[&str], tests: &[&str], threads: Option<usize>, at_once: usize| {
        let runner = [
            dir.join("runner").display().to_string(),
            program::COMMAND.to_string(),
            dir.display().to_string(),
            limits.seconds.to_string(),
            at_once.to_string(),
        ];
        // An argument and not a variable, which the tests' own cargo would take.
        let runner = format!("target.'cfg(all())'.runner={runner:?}");
        let mut cargo = cargo_test(root);
        cargo
            .args(["--no-fail-fast", "--config", &runner])
            .args(scope)
            .args(tests)
            .env("TMPDIR", scratch.dir());
        if let Some(n) = threads {
            cargo.env("RUST_TEST_THREADS", n.to_string());
        }
        cargo.output()
    };
    // Cargo builds a package's commands for its tests, so a target is good
    // when they have built too.
    let commands = match build.whole {
        true => Vec::new(),
        false => workspace::cargo_metadata(root)
            .and_then(|json| workspace::commands(&json))
            .unwrap_or_default(),
    };
    let built = |src: &Path| build.programs.contains_key(src);
    let good = |t: &&Target| {
        built(&root.join(&t.file))
            && commands
                .iter()
                .all(|(package, src)| *package != t.package || built(src))
    };
    // --test takes a name in every package, so a target that shares its name
    // with a broken one, asked or not, runs by its package.
    let broken: Vec<&Target> = named.iter().copied().filter(|t| !good(t)).collect();
    let (twins, alone): (Vec<&Target>, Vec<&Target>) = asked
        .iter()
        .copied()
        .filter(good)
        .partition(|t| broken.iter().any(|b| b.target == t.target));
    let names = || alone.iter().map(|t| t.target.as_str());
    let laws = timed::targets();
    let timed: BTreeSet<&str> = names().filter(|n| laws.contains(n)).collect();
    let (first, rest): (BTreeSet<&str>, BTreeSet<&str>) = names()
        .filter(|n| !laws.contains(n))
        .partition(|n| FIRST.contains(n));
    if !timed.is_empty() {
        // One place: each program waits until the one before it has ended.
        run(&["--workspace"], &tests(&timed), Some(1), 1)?;
        program::wait(dir, at_once)?;
    }
    for (names, threads) in [(first, Some(at_once)), (rest, None)] {
        if !names.is_empty() {
            run(&["--workspace"], &tests(&names), threads, at_once)?;
        }
    }
    program::wait(dir, at_once)?;
    for t in twins {
        // Built with other features: nothing else may run from the folder, and
        // the program has a name of its own.
        let (scope, tests) = (["-p", &*t.package], ["--test", &*t.target]);
        let out = cargo_test(root)
            .args(["--no-run", "--message-format=json-render-diagnostics"])
            .args(scope)
            .args(tests)
            .output()?;
        let own = read_build(&String::from_utf8_lossy(&out.stdout));
        build.programs.extend(own.programs);
        run(&scope, &tests, None, at_once)?;
        program::wait(dir, at_once)?;
    }
    Ok((scratch, places))
}

/// The package whose build recipe writes into its own folder and has cargo
/// watch what it wrote (console/adapter-api/build.rs). In a fresh checkout the
/// next command after that is told to build the package again, and all that
/// stands on it, while the tests run.
const WRITES: &str = "tehas-adapter-api";

/// Builds one target of [`WRITES`] ahead of the rest, so that its files stand
/// when the build of all begins, and stay as they are.
fn settle(root: &Path, all: &[Target]) -> std::io::Result<()> {
    let once = |t: &&Target| all.iter().filter(|a| a.target == t.target).count() == 1;
    if let Some(t) = all.iter().filter(|t| t.package == WRITES).find(once) {
        // One that does not build shows in the build of all.
        cargo_test(root)
            .args(["--workspace", "--no-run", "--test", &t.target])
            .output()?;
    }
    Ok(())
}

/// `lean-roster`: run the `asked` targets (src/choose.rs) and write the report. 0 when every test
/// passed, 1 when one failed or has no verdict or a target did not build, 2
/// when a built target failed with no failing test or the report could not be written: lean
/// reads that as a broken bench, not a verdict. A program that runs longer
/// than its limit is ended, and its unfinished tests failed.
pub fn run_roster(
    root: &Path,
    all: &[Target],
    asked: &[&Target],
    report_to: &Path,
    limits: Limits,
) -> u8 {
    let names: BTreeSet<&str> = asked.iter().map(|t| t.target.as_str()).collect();
    // --test takes a name in every package, so the build holds those of the
    // packages not asked too.
    let named: Vec<&Target> = all.iter().filter(|t| names.contains(&*t.target)).collect();
    let (scope, tests) = (["--workspace"], tests(&names));
    let begun = Instant::now();
    let status = in_folder(|dir| {
        settle(root, all)?;
        // The commands of every package, which tests look for beside their own
        // program: one that finds none builds it, with other features, in the
        // folder the others run from.
        let mut cargo = cargo(root, "build");
        cargo.args(["--bins", "--keep-going"]);
        let mut build = build(cargo, dir, &scope, &tests)?;
        if !build.whole {
            eprintln!("{}", build.stderr);
        }
        let built = begun.elapsed().as_secs();
        let (scratch, places) = run(root, asked, &named, dir, limits, &mut build)?;
        eprintln!(
            "lean-roster: built in {built} s, ran in {} s, {} programs at once ({})",
            begun.elapsed().as_secs() - built,
            places.at_once,
            places.why
        );
        Ok(write_report(
            root,
            all,
            asked,
            &build,
            dir,
            &scratch.left()?,
            report_to,
        ))
    });
    status.unwrap_or_else(|e| {
        eprintln!("lean-roster: {e}");
        2
    })
}

/// The programs that took longest and those that ended last, with their times
/// from the start of the first: what a roster's length hangs on.
fn slowest(asked: &[&Target], ran: &[Option<(SystemTime, Duration)>]) -> String {
    let mut rows: Vec<(SystemTime, Duration, &Target)> = ran
        .iter()
        .zip(asked)
        .filter_map(|(r, t)| r.map(|(begun, took)| (begun, took, *t)))
        .collect();
    let Some(first) = rows.iter().map(|r| r.0).min() else {
        return String::new();
    };
    let since = |at: SystemTime| at.duration_since(first).unwrap_or_default().as_secs();
    let mut s = String::new();
    let mut say = |what: &str, rows: &[(SystemTime, Duration, &Target)]| {
        let _ = writeln!(s, "lean-roster: {what}, in seconds from the first's start:");
        for (begun, took, t) in rows.iter().take(8) {
            let (from, to) = (since(*begun), since(*begun + *took));
            let _ = writeln!(s, "  {from} to {to}: {}::{}", t.package, t.target);
        }
    };
    rows.sort_by_key(|r| Reverse(r.1));
    say("took longest", &rows);
    rows.sort_by_key(|r| Reverse(r.0 + r.1));
    say("ended last", &rows);
    s
}

/// The suite and the name of the test that stands for the tests' scratch
/// folder, in every checkout alike: empty after the run.
const SCRATCH: (&str, &str) = ("lean-roster", "scratch");
const EMPTY: &str = "(nothing left)";

fn write_report(
    root: &Path,
    all: &[Target],
    asked: &[&Target],
    build: &Build,
    dir: &Path,
    left: &[String],
    report_to: &Path,
) -> u8 {
    let mut runs = Vec::new();
    let mut ran = Vec::new();
    let mut status = 0;
    for &t in asked {
        let out = build.left(root, dir, t).unwrap_or_default();
        let stdout = out.stdout;
        ran.push(out.ran);
        let mut cases = cases(&stdout);
        // Not what a child wrote.
        cases.retain(|c| out.tests.iter().any(|t| is(&c.name, t)));
        let ok = built(&stdout);
        cases.insert(
            0,
            Case {
                name: BUILD.to_string(),
                outcome: if ok { Outcome::Passed } else { Outcome::Failed },
            },
        );
        if !ok {
            eprintln!(
                "lean-roster: {}::{} did not build\n{}",
                t.package, t.target, out.stderr
            );
        }
        if let Some(n) = named(&stdout) {
            let program = format!("{}::{}", t.package, t.target);
            let listed = NO_TESTS.iter().any(|(p, _)| *p == program);
            let mut tests = has_tests(n, listed);
            if tests.outcome == Outcome::Failed {
                eprintln!(
                    "lean-roster: {program} names {n} tests, listed as one of none: {listed}"
                );
            }
            if let Some(why) = missing(&stdout, &out.tests) {
                eprintln!("lean-roster: {program} {why}\n{}", out.stderr);
                tests.outcome = Outcome::Failed;
            }
            cases.insert(1, tests);
        }
        if cases.iter().any(|c| c.outcome == Outcome::Failed) {
            status = status.max(1);
            // Libtest's own words of the failed tests.
            if let Some(at) = stdout.find("\nfailures:\n") {
                eprintln!("lean-roster: {}::{}{}", t.package, t.target, &stdout[at..]);
            }
        } else if !out.ok {
            eprintln!(
                "lean-roster: {}::{} failed with no failing test\n{}",
                t.package, t.target, out.stderr
            );
            status = 2;
        }
        runs.push((t.clone(), cases));
    }
    eprint!("{}{}", timed::said(&runs), slowest(asked, &ran));
    for t in gone(NO_TESTS, all) {
        eprintln!(
            "lean-roster: {}::{} is listed as a program of no tests and is gone",
            t.package, t.target
        );
        runs.push((t, vec![has_tests(1, true)]));
        status = status.max(1);
    }
    // A test that failed or was ended may have left it: red beside red.
    let leak = !left.is_empty();
    if leak {
        let left = left.join("\n");
        eprintln!("lean-roster: the tests left in their TMPDIR:\n{left}");
        status = status.max(1);
    }
    let scratch = Target {
        package: SCRATCH.0.into(),
        target: SCRATCH.1.into(),
        file: String::new(),
    };
    let outcome = if leak {
        Outcome::Failed
    } else {
        Outcome::Passed
    };
    let name = EMPTY.to_string();
    runs.push((scratch, vec![Case { name, outcome }]));
    let took = |r: &Option<(_, Duration)>| r.map_or(Duration::ZERO, |(_, took)| took);
    let times: Vec<Duration> = ran.iter().map(took).collect();
    if let Err(e) = std::fs::write(report_to, report(&runs, &times)) {
        eprintln!("lean-roster: {}: {e}", report_to.display());
        return 2;
    }
    status
}

/// The modules that `src`, a file in `dir`, declares and that have no file.
pub fn missing_modules(src: &str, dir: &Path) -> Vec<String> {
    modules(src)
        .into_iter()
        .filter(|m| m.file(dir, dir).is_none())
        .map(|m| m.name)
        .collect()
}

/// rustfmt calls standard input `<stdin>`; lean needs the file named.
pub fn name_stdin(stderr: &str, file: &str) -> String {
    stderr.replace("<stdin>", file)
}

/// `lean-format`: format `file` in place. rustfmt reads it on standard input,
/// so it does not follow the file's `mod x;` lines: a test naming a module it
/// has not written yet still formats, and no other file is written. 0
/// formatted, 1 rustfmt refused it (its errors on stderr, naming the file).
pub fn run_format(file: &Path) -> u8 {
    let src = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("lean-format: {}: {e}", file.display());
            return 64;
        }
    };
    let child = Command::new("rustfmt")
        .args(["--edition", "2021", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            eprintln!("lean-format: rustfmt: {e}");
            return 1;
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        if let Err(e) = stdin.write_all(&src) {
            eprintln!("lean-format: rustfmt: {e}");
            return 1;
        }
    }
    let out = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("lean-format: rustfmt: {e}");
            return 1;
        }
    };
    let name = file.display().to_string();
    eprint!(
        "{}",
        name_stdin(&String::from_utf8_lossy(&out.stderr), &name)
    );
    if !out.status.success() {
        return 1;
    }
    if out.stdout != src {
        if let Err(e) = std::fs::write(file, &out.stdout) {
            eprintln!("lean-format: {name}: {e}");
            return 1;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    fn t(package: &str, target: &str, file: &str) -> Target {
        Target {
            package: package.into(),
            target: target.into(),
            file: file.into(),
        }
    }

    fn all() -> Vec<Target> {
        vec![
            t("console", "surface", "console/tests/surface.rs"),
            t("tehas-dispatch", "poll", "console/dispatch/tests/poll.rs"),
            t("tehas-mcp", "mcp", "console/mcp/tests/mcp.rs"),
        ]
    }

    #[test]
    fn a_target_is_found_by_its_file() {
        let all = all();
        assert_eq!(
            target(&all, "console/dispatch/tests/poll.rs").unwrap(),
            &all[1]
        );
    }

    #[test]
    fn lean_s_runner_probe_passes_in_any_directory() {
        for f in [".lean-runner-probe.test", "console/.lean-runner-probe.test"] {
            assert!(is_probe(f), "{f}");
            assert_eq!(run_test(Path::new("/nonexistent"), &all(), f), 0, "{f}");
        }
        for f in [
            "console/tests/surface.rs",
            "lean-runner-probe.test",
            "x.lean-runner-probe.test",
        ] {
            assert!(!is_probe(f), "{f}");
        }
    }

    #[test]
    fn a_file_that_is_no_target_is_refused() {
        for f in [
            "console/dispatch/src/decide.rs",
            "console/mcp/tests/tools.rs",
            "console/dispatch/tests/poll",
            "poll.rs",
        ] {
            assert!(target(&all(), f).is_err(), "{f}");
        }
    }

    const OUT: &str = "
running 3 tests
test a_poll_reads ... ok
test a_poll_fails ... FAILED
test slow ... ignored, needs network
test result: FAILED. 1 passed; 1 failed; 1 ignored
";

    #[test]
    fn cases_are_the_test_lines() {
        let got: Vec<(String, Outcome)> = cases(OUT)
            .into_iter()
            .map(|c| (c.name, c.outcome))
            .collect();
        assert_eq!(
            got,
            [
                ("a_poll_reads".to_string(), Outcome::Passed),
                ("a_poll_fails".to_string(), Outcome::Failed),
                ("slow".to_string(), Outcome::Ignored),
            ]
        );
    }

    #[test]
    fn the_report_names_tests_by_package_and_target_and_leaves_out_ignored() {
        let r = report(
            &[(all()[1].clone(), cases(OUT))],
            &[Duration::from_millis(2_340)],
        );
        assert!(r.starts_with("<?xml"));
        assert!(r.contains("name=\"tehas-dispatch::poll\" tests=\"2\" failures=\"1\" time=\"2.3\""));
        assert!(r.contains("<testcase classname=\"tehas-dispatch::poll\" name=\"a_poll_reads\"/>"));
        assert!(r.contains(
            "<testcase classname=\"tehas-dispatch::poll\" name=\"a_poll_fails\"><failure"
        ));
        assert!(!r.contains("slow"));
        assert!(
            !r.contains("console/"),
            "no path, so head and base name a test alike"
        );
    }

    #[test]
    fn a_target_built_when_libtest_ran() {
        assert!(built(OUT));
        assert!(!built("error[E0425]: cannot find value `x`\n"));
        assert!(!built(""));
        let broken = vec![Case {
            name: BUILD.into(),
            outcome: Outcome::Failed,
        }];
        assert!(report(&[(t("p", "a", "f"), broken)], &[])
            .contains("<testcase classname=\"p::a\" name=\"(build)\"><failure"));
    }

    fn left(ok: bool, stdout: &str, stderr: &str) -> Left {
        Left {
            stdout: stdout.into(),
            stderr: stderr.into(),
            ok,
            tests: ["a_poll_reads", "a_poll_fails", "slow"]
                .map(String::from)
                .into(),
            ran: None,
        }
    }

    #[test]
    fn a_program_gives_each_test_a_verdict_and_a_last_line() {
        let tests = left(true, "", "").tests;
        assert_eq!(missing(OUT, &tests), None);
        assert_eq!(missing("error[E0425]", &tests), None, "it did not build");
        let lost = OUT.replace("test a_poll_reads ... ok", "test a_poll_reads ... hiok");
        // With the lines of a child, which make up the number.
        let more = lost.replace("test slow", "test of_a_child ... ok\ntest slow");
        for text in [&lost, &more] {
            let why = missing(text, &tests).unwrap();
            assert!(why.ends_with("no verdict of 1: a_poll_reads"), "{why}");
        }
        let more = OUT.replace("test slow", "test of_a_child ... ok\ntest slow");
        assert_eq!(missing(&more, &tests), None);
        assert!(missing(OUT, &tests[1..]).is_some(), "not the list of it");
        let short = OUT.split("test result").next().unwrap();
        assert!(missing(short, &tests).unwrap().contains("last line"));
        for text in [short, ""] {
            assert_eq!(reader(&left(true, text, "")), Reader::Failed);
        }
    }

    #[test]
    fn the_longest_and_the_last_are_named_with_their_times() {
        let at = |begun: u64, took: u64| {
            let begun = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 + begun);
            Some((begun, Duration::from_secs(took)))
        };
        let all = all();
        let all: Vec<&Target> = all.iter().collect();
        let said = slowest(&all, &[at(45, 15), None, at(0, 50)]);
        let lines: Vec<&str> = said.lines().collect();
        let (short, long) = ("  45 to 60: console::surface", "  0 to 50: tehas-mcp::mcp");
        assert!(lines[0].contains("took longest"), "{said}");
        assert_eq!(lines[1..3], [long, short]);
        assert!(lines[3].contains("ended last"), "{said}");
        assert_eq!(lines[4..], [short, long]);
        assert_eq!(slowest(&all, &[None, None, None]), "");
    }

    #[test]
    fn a_program_names_tests_or_stands_in_the_list_of_those_that_do_not() {
        assert_eq!(named(OUT), Some(3));
        assert_eq!(named("\nrunning 1 test\n"), Some(1));
        assert_eq!(named("\nrunning 0 tests\n"), Some(0));
        assert_eq!(named(""), None);
        for (named, listed, outcome) in [
            (3, false, Outcome::Passed),
            (0, false, Outcome::Failed),
            (0, true, Outcome::Passed),
            (3, true, Outcome::Failed),
        ] {
            assert_eq!(
                has_tests(named, listed).outcome,
                outcome,
                "{named} {listed}"
            );
        }
        let list = [("tehas-mcp::mcp", "why"), ("tehas-mcp::was", "why")];
        let left: Vec<String> = gone(&list, &all()).into_iter().map(|t| t.target).collect();
        assert_eq!(left, ["was"]);
    }

    #[test]
    fn a_second_command_waits_for_the_folder_and_not_for_ever() {
        let d = TestDir::new("lean-hold");
        let held = hold(&d).unwrap();
        let begun = Instant::now();
        let why = hold_within(&d, Duration::from_millis(200)).unwrap_err();
        assert!(why.to_string().contains("lean.lock"), "{why}");
        assert!(begun.elapsed() >= Duration::from_millis(200));
        drop(held);
        hold_within(&d, Duration::ZERO).unwrap();
    }

    #[test]
    fn a_module_the_test_names_must_exist() {
        let dir = std::env::temp_dir().join(format!("lean-mods-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("common")).unwrap();
        std::fs::write(dir.join("common/mod.rs"), "").unwrap();
        std::fs::write(dir.join("helper.rs"), "").unwrap();
        let src =
            "mod common;\npub mod helper;\nmod setup_dry;\nmod inline {}\n// mod commented;\n";
        assert_eq!(missing_modules(src, &dir), ["setup_dry"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn m(name: &str, path: Option<&str>) -> Module {
        Module {
            name: name.into(),
            path: path.map(str::to_string),
            macro_use: false,
        }
    }

    #[test]
    fn a_module_is_read_with_its_path_and_whoever_may_see_it() {
        let src = "#[path = \"plan/mod.rs\"]\n// Why.\n#[macro_use]\nmod plan;\n\
            pub(crate) mod seen; // so\npub mod open;\nmod inline {\n}\n\
            #[path = \"x.rs\"]\nfn f() {}\nmod after;\n";
        assert_eq!(
            modules(src),
            [
                Module {
                    macro_use: true,
                    ..m("plan", Some("plan/mod.rs"))
                },
                m("seen", None),
                m("open", None),
                m("after", None),
            ]
        );
    }

    #[test]
    fn a_module_with_a_path_is_looked_for_at_it() {
        let d = TestDir::new("lean-path");
        write(&d, "taken/epic.rs", "");
        let src = "#[path = \"taken/epic.rs\"]\nmod epic;\n#[path = \"taken/no.rs\"]\nmod no;\n";
        assert_eq!(missing_modules(src, &d), ["no"]);
    }

    /// Every test target of this workspace, so that a new way to name a module
    /// shows itself here and not in a lean run.
    #[test]
    fn no_test_target_of_the_workspace_is_refused_for_its_modules() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let json = workspace::cargo_metadata(&root).expect("cargo metadata answers");
        let all = workspace::test_targets(&json).expect("the test targets are read");
        assert!(all.len() > 200, "{} targets", all.len());
        let mut with_path = 0;
        let mut refused = Vec::new();
        for (_, _, file) in &all {
            let at = root.join(file);
            let src = std::fs::read_to_string(&at).unwrap();
            with_path += usize::from(src.contains("\n#[path = "));
            let missing = missing_modules(&src, at.parent().unwrap());
            if !missing.is_empty() {
                refused.push(format!("{file}: {}", missing.join(", ")));
            }
        }
        assert!(with_path > 0, "no target names a module by its path");
        assert!(refused.is_empty(), "{}", refused.join("\n"));
    }

    fn write(dir: &Path, file: &str, text: &str) {
        let at = dir.join(file);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }

    #[test]
    fn a_shared_file_is_read_by_the_targets_that_reach_it() {
        let d = TestDir::new("lean-readers");
        for (file, text) in [
            ("a/tests/one.rs", "mod common;\n"),
            ("a/tests/two.rs", "mod side;\n"),
            ("a/tests/common/mod.rs", "pub mod words;\n"),
            ("a/tests/common/words.rs", ""),
            ("a/tests/side.rs", "mod deep;\n"),
            ("a/tests/side/deep.rs", ""),
            ("a/tests/fixtures/none.rs", ""),
            (
                "b/tests/three.rs",
                "#[path = \"../../a/tests/common/mod.rs\"]\nmod common;\n",
            ),
        ] {
            write(&d, file, text);
        }
        let all = [
            t("a", "one", "a/tests/one.rs"),
            t("a", "two", "a/tests/two.rs"),
            t("b", "three", "b/tests/three.rs"),
        ];
        let of = |file: &str| -> Vec<&str> {
            readers(&d, &all, file).iter().map(|t| &*t.target).collect()
        };
        assert_eq!(of("a/tests/common/mod.rs"), ["one", "three"]);
        assert_eq!(of("a/tests/common/words.rs"), ["one", "three"]);
        assert_eq!(of("a/tests/side.rs"), ["two"]);
        assert_eq!(of("a/tests/side/deep.rs"), ["two"]);
        assert!(of("a/tests/fixtures/none.rs").is_empty());
        assert!(of("a/tests/gone.rs").is_empty());
    }

    #[test]
    fn a_module_runs_alone_only_where_nothing_outside_it_can_lean_on_it() {
        let d = TestDir::new("lean-own");
        let test = "#[test]\nfn t() {}\n";
        let main = "mod alone;\nmod alone_more;\nmod grouped1;\nmod grouped2;\n\
            mod user;\nmod globbed;\nmod globber;\nmod pair;\n\
            #[macro_use]\nmod mac;\nmod exported;\nmod quiet;\nmod twice;\n\
            #[path = \"twice.rs\"]\nmod again;\nmod plain;\nmod plain_user;\n\
            mod inherent;\nmod traited;\nmod held;\nmod mounted;\nmod host;\n\
            mod reexported; pub use reexported::*;\nmod pathed;\nmod includes;\n";
        let files = [
            ("a/tests/it/main.rs", main.to_string()),
            ("a/tests/it/alone.rs", format!("mod deep;\n{test}")),
            ("a/tests/it/alone/deep.rs", format!("use super::*;\n{test}")),
            ("a/tests/it/alone_more.rs", test.to_string()),
            ("a/tests/it/grouped1.rs", test.to_string()),
            ("a/tests/it/grouped2.rs", test.to_string()),
            (
                "a/tests/it/user.rs",
                "use crate::{grouped1, grouped2};\n".into(),
            ),
            ("a/tests/it/globbed.rs", format!("pub fn z() {{}}\n{test}")),
            (
                "a/tests/it/globber.rs",
                "use super::*;\nfn f() { globbed::z() }\n".into(),
            ),
            ("a/tests/it/pair.rs", "mod first;\nmod second;\n".into()),
            (
                "a/tests/it/pair/first.rs",
                format!("pub fn f() {{}}\n{test}"),
            ),
            (
                "a/tests/it/pair/second.rs",
                "fn g() { super::first::f() }\n".into(),
            ),
            (
                "a/tests/it/mac.rs",
                format!("macro_rules! m {{ () => {{}} }}\n{test}"),
            ),
            (
                "a/tests/it/exported.rs",
                format!("#[macro_export]\nmacro_rules! e {{ () => {{}} }}\n{test}"),
            ),
            ("a/tests/it/quiet.rs", "pub fn q() {}\n".into()),
            ("a/tests/it/twice.rs", test.to_string()),
            ("a/tests/it/plain.rs", format!("pub fn p() {{}}\n{test}")),
            ("a/tests/it/plain_user.rs", "use crate::plain::p;\n".into()),
            (
                "a/tests/it/inherent.rs",
                format!("impl crate::plain::P {{\n    fn more() {{}}\n}}\n{test}"),
            ),
            (
                "a/tests/it/traited.rs",
                format!("impl Default for crate::plain::P {{\n}}\n{test}"),
            ),
            (
                "a/tests/it/held.rs",
                format!("fn f() {{\n    static ONCE: u8 = 0;\n}}\n{test}"),
            ),
            ("a/tests/it/mounted.rs", test.to_string()),
            (
                "a/tests/it/host.rs",
                "#[path = \"mounted.rs\"]\nmod inner;\n".into(),
            ),
            ("a/tests/it/reexported.rs", test.to_string()),
            (
                "a/tests/it/pathed.rs",
                format!("#[path = \"x.rs\"]\nfn f() {{}}\n{test}"),
            ),
            (
                "a/tests/it/includes.rs",
                format!("const X: &str = include_str!(\"held.rs\");\n{test}"),
            ),
            (
                "b/tests/it/main.rs",
                "#[path = \"../../../a/tests/it/alone_more.rs\"]\nmod more;\n".into(),
            ),
            (
                "c/tests/own.rs",
                "mod common;\nmod apart;\nconst W: &str = common::W;\n".into(),
            ),
            ("c/tests/common/mod.rs", test.to_string()),
            ("c/tests/apart.rs", test.to_string()),
        ];
        for (file, text) in &files {
            write(&d, file, text);
        }
        let all = [
            t("a", "it", "a/tests/it/main.rs"),
            t("b", "it", "b/tests/it/main.rs"),
            t("c", "own", "c/tests/own.rs"),
        ];
        let own = |file: &str| -> Option<String> {
            own_module(&d, &all, &format!("a/tests/it/{file}")).map(|(t, m)| {
                assert_eq!(t.package, "a");
                m
            })
        };
        assert_eq!(own("alone/deep.rs").as_deref(), Some("alone::deep"));
        for (file, why) in [
            ("alone.rs", "it declares a module: no leaf"),
            ("inherent.rs", "an inherent impl of another module's type"),
            ("traited.rs", "a trait impl for another module's type"),
            ("held.rs", "it holds a static"),
            ("mounted.rs", "another module mounts it again by #[path]"),
            ("reexported.rs", "its declaring line re-exports it"),
            ("pathed.rs", "it names a file by #[path]"),
            ("includes.rs", "it takes in Rust source"),
            ("grouped1.rs", "a grouped import names it"),
            ("grouped2.rs", "a grouped import names it"),
            (
                "globbed.rs",
                "a glob of the crate root reaches it by its bare name",
            ),
            ("pair/first.rs", "a sibling reaches it through super::"),
            ("mac.rs", "its declaration has #[macro_use]"),
            ("exported.rs", "it exports a macro"),
            ("quiet.rs", "it has no test of its own"),
            ("twice.rs", "the target declares it twice"),
            ("plain.rs", "another module names it through crate::"),
            ("alone_more.rs", "two targets read it"),
            ("main.rs", "it is the target itself"),
            ("gone.rs", "there is no such file"),
        ] {
            assert_eq!(own(file), None, "{file}: {why}");
        }
        let c = |file: &str| own_module(&d, &all, file).map(|(_, m)| m);
        assert_eq!(
            c("c/tests/common/mod.rs"),
            None,
            "the file that declares it reads it"
        );
        assert_eq!(c("c/tests/apart.rs").as_deref(), Some("apart"));
        let readers = readers(&d, &all, "a/tests/it/plain.rs");
        assert_eq!(
            readers.iter().map(|t| &*t.package).collect::<Vec<_>>(),
            ["a"]
        );

        let listed = ["one::a", "one::deep::b", "one_more::c", "x::one::d"];
        let listed = listed.map(str::to_string).to_vec();
        assert_eq!(in_module(listed.clone(), "one"), ["one::a", "one::deep::b"]);
        assert_eq!(in_module(listed, "one::deep"), ["one::deep::b"]);
    }

    /// Whether `file` of the one program `files` make runs alone.
    fn alone_in(name: &str, files: &[(&str, &str)], file: &str) -> Option<String> {
        let d = TestDir::new(name);
        for (f, text) in files {
            write(&d, f, text);
        }
        let all = [t("a", "it", "a/tests/it/main.rs")];
        own_module(&d, &all, file).map(|(_, m)| m)
    }

    #[test]
    fn nothing_the_tree_does_not_follow_lets_a_module_run_alone() {
        let test = "#[test]\nfn t() {}\n";
        let solo = "a/tests/it/solo.rs";
        let clean = [("a/tests/it/main.rs", "mod solo;\n"), (solo, test)];
        assert_eq!(
            alone_in("lean-clean", &clean, solo).as_deref(),
            Some("solo")
        );

        let twice = [
            (
                "a/tests/it/main.rs",
                "mod p;\n#[path = \"p/mod.rs\"]\nmod q;\n",
            ),
            ("a/tests/it/p/mod.rs", "mod leaf;\n"),
            ("a/tests/it/p/leaf.rs", test),
        ];
        let leaf = "a/tests/it/p/leaf.rs";
        assert_eq!(
            alone_in("lean-twice", &twice, leaf),
            None,
            "its parent is mounted twice"
        );

        let with_solo = |main: &'static str, more: &'static [(&'static str, &'static str)]| {
            let mut files = vec![("a/tests/it/main.rs", main), (solo, test)];
            files.extend_from_slice(more);
            files
        };
        type Files = Vec<(&'static str, &'static str)>;
        let cases: [(&str, Files, &str); 4] = [
            (
                "lean-stray",
                with_solo(
                    "mod solo;\n",
                    &[("a/tests/it/stray.rs", "fn f() { crate::solo::g() }\n")],
                ),
                "a file the tree does not reach names it",
            ),
            (
                "lean-include",
                with_solo("mod solo;\ninclude!(\"more.txt\");\n", &[]),
                "the program takes in text by include!",
            ),
            (
                "lean-cfg-path",
                with_solo(
                    "mod solo;\n#[cfg_attr(unix, path = \"other.rs\")]\nmod x;\n",
                    &[],
                ),
                "a cfg_attr may mount another file",
            ),
            (
                "lean-inline",
                with_solo("mod solo;\nmod inline {\n    mod deeper;\n}\n", &[]),
                "an inline module may mount files",
            ),
        ];
        for (name, files, why) in cases {
            assert_eq!(alone_in(name, &files, solo), None, "{why}");
        }

        for (name, text, why) in [
            (
                "lean-env",
                "fn f() { std::env::set_var(\"A\", \"1\") }\n",
                "it sets the environment",
            ),
            (
                "lean-walk",
                "fn f() { Files::force_fallback_walk(true) }\n",
                "it forces the walk",
            ),
            (
                "lean-attr-impl",
                "#[cfg(unix)] impl crate::X {}\n",
                "an impl after an attribute",
            ),
            (
                "lean-attr-static",
                "#[cfg(unix)] static S: u8 = 0;\n",
                "a static after an attribute",
            ),
            (
                "lean-attr-mod",
                "#[cfg(test)] mod inner;\n",
                "a module after an attribute",
            ),
        ] {
            let body = format!("{text}{test}");
            let files = [("a/tests/it/main.rs", "mod solo;\n"), (solo, body.as_str())];
            assert_eq!(alone_in(name, &files, solo), None, "{why}");
        }
    }

    #[test]
    fn a_module_s_run_asks_for_its_tests_by_their_whole_names() {
        let names = ["one::a".to_string(), "one::deep::b".to_string()];
        assert_eq!(
            run_args(Some("one"), &names),
            ["--", "--exact", "one::a", "one::deep::b"]
        );
        assert!(run_args(None, &names).is_empty());
    }

    #[test]
    fn a_macro_use_is_read_with_its_module() {
        let src = "#[macro_use]\n#[path = \"p.rs\"]\nmod a;\nmod b;\n";
        let got = modules(src);
        assert_eq!(got.len(), 2);
        assert!(got[0].macro_use && got[0].path.as_deref() == Some("p.rs"));
        assert!(!got[1].macro_use);
    }

    #[test]
    fn a_reader_that_does_not_compile_is_no_failure_and_any_other_red_is_one() {
        let compile = "error[E0425]: cannot find function `x`\n\
            error: could not compile `tehas-dispatch` (test \"poll\") due to 1 previous error\n";
        assert_eq!(reader(&left(true, OUT, "")), Reader::Passed);
        assert_eq!(reader(&left(false, "", compile)), Reader::NotBuilt);
        assert_eq!(reader(&left(false, OUT, "")), Reader::Failed);
        for none in ["", "error: no matching package named `serde` found\n"] {
            assert_eq!(reader(&left(false, "", none)), Reader::Failed, "{none}");
        }
    }

    /// `verify.testDirs` of `.pi/work.json` against the `tests/` folders of the
    /// crates in `root`: those it does not name, and those it names that are
    /// not there.
    fn apart(root: &Path) -> (Vec<String>, Vec<String>) {
        let text = std::fs::read_to_string(root.join(".pi/work.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let named: BTreeSet<String> = v["verify"]["testDirs"]
            .as_array()
            .expect("verify.testDirs is a list")
            .iter()
            .map(|d| d.as_str().unwrap().to_string())
            .collect();
        let crates = std::fs::read_dir(root.join("console")).unwrap();
        let crates = crates.map(|e| format!("console/{}", e.unwrap().file_name().display()));
        let there: BTreeSet<String> = crates
            .chain(["console".to_string()])
            .filter(|c| root.join(c).join("Cargo.toml").is_file())
            .map(|c| format!("{c}/tests"))
            .filter(|t| root.join(t).is_dir())
            .collect();
        let less = |a: &BTreeSet<String>, b| a.difference(b).cloned().collect();
        (less(&there, &named), less(&named, &there))
    }

    #[test]
    fn the_lean_settings_name_every_tests_folder_of_a_crate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let (unnamed, gone) = apart(&root);
        assert!(
            unnamed.is_empty() && gone.is_empty(),
            "verify.testDirs of .pi/work.json does not name {unnamed:?}, and names {gone:?}, \
             which is not there. A person changes that file: say it in the pull request"
        );
    }

    #[test]
    fn a_crate_that_gets_a_tests_folder_is_seen() {
        let d = TestDir::new("lean-dirs");
        write(&d, "console/Cargo.toml", "");
        write(&d, "console/tests/x.rs", "");
        write(&d, "console/a/Cargo.toml", "");
        write(&d, "console/target/tests/x.rs", "");
        write(
            &d,
            ".pi/work.json",
            r#"{"verify":{"testDirs":["console/tests"]}}"#,
        );
        assert_eq!(apart(&d), (vec![], vec![]));
        write(&d, "console/a/tests/x.rs", "");
        assert_eq!(apart(&d), (vec!["console/a/tests".to_string()], vec![]));
        std::fs::remove_dir_all(d.join("console/tests")).unwrap();
        assert_eq!(apart(&d).1, ["console/tests"]);
    }

    #[test]
    fn a_format_error_names_the_file_not_stdin() {
        let e = "error: unclosed delimiter\n --> <stdin>:1:9\n";
        assert_eq!(
            name_stdin(e, "console/tests/AC1.rs"),
            "error: unclosed delimiter\n --> console/tests/AC1.rs:1:9\n"
        );
    }

    #[test]
    fn a_missing_file_is_a_usage_error() {
        assert_eq!(run_format(Path::new("/nonexistent/lean-format.rs")), 64);
    }

    #[test]
    fn names_are_escaped() {
        let c = vec![Case {
            name: "x<\"&\">".into(),
            outcome: Outcome::Passed,
        }];
        assert!(
            report(&[(t("p", "a", "f"), c)], &[]).contains("name=\"x&lt;&quot;&amp;&quot;&gt;\"")
        );
    }
}
