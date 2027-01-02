//! Name the checks a change needs, from the paths it touched. It is the
//! selection behind `scripts/verify.sh --changed`, the gate a developer runs
//! while working, and with `--light` behind `scripts/verify.sh --light`. The
//! full gate stays what CI and the runs after the merge run.
//!
//! Each path is relative to the root of the checkout. One line per check:
//!
//!   full <why>    the whole gate is needed; it is then the only line
//!   test <file>   a shell test file, test/*_test.sh
//!   node <file>   a front page test file, test/*_test.mjs
//!   cargo         the whole workspace's tests; then there is no crate line
//!   crate <name>  the tests of one crate of the workspace
//!   omit <file>   a heavy file left to the full gate (see below)
//!
//! How a path maps:
//!
//!   - scripts/test.sh, scripts/verify.sh, scripts/select-tests.sh, this crate
//!     and test/lib.sh: full.
//!   - A test file: itself.
//!   - console/: the crate the path is in and the crates that depend on it, and
//!     the shell tests that name console/ or take a program of the workspace
//!     from the run: one of the helpers of test/lib.sh that copy one in, or one
//!     of the variables in `BINS` below. The dependencies are those of `cargo
//!     metadata` on the tree as it stands, plus the list in `RUNS` below.
//!   - This crate's tests as well, for a crate that has a proof in the list of
//!     the Kani proofs (`kani::FILE`): they hold its sources to that list.
//!   - tehas-lean's tests as well, for .pi/work.json and for a path in a
//!     `tests` folder of a crate that `verify.testDirs` there does not name, or
//!     names and is gone: a law in them holds the two together.
//!   - This crate's tests as well, for a file of Rust: three of them read each
//!     such file of the workspace, whatever crate it is in (tests/git_starts.rs,
//!     git_tests.rs, product_code.rs).
//!   - cargo instead of crates when the path is in console/core/, is a manifest
//!     or the lock, is in no crate, or cargo cannot say what the crates are.
//!   - Every shell test file as well, for a path whose crate reaches `SETTINGS`
//!     below: every shell test loads the settings through the console beside
//!     it, so a change there is a change to all of them.
//!   - A helper under test/ or a fixture under test/fixtures/<name>/: the test
//!     files that name it. A changelog fragment, changelog.d/*: the test files
//!     that name changelog.d.
//!   - Any other path: the test files that name its file name as a word, or its
//!     directory when that has a slash in it (host/docs). A helper that names it
//!     brings in the test files that name the helper.
//!   - Nothing names it: no check for docs/ and the top-level *.md files, which
//!     are not installed, and full for anything else.
//!
//! The heavy integration files, test/install_*, test/update_*,
//! test/bootstrap_* and test/pack_release_test.sh, are left to the full gate
//! unless the change touches what they test directly: the file itself, a
//! helper it uses, or a path whose name starts its name (install.sh and
//! host/release/install for install_*, libexec/update for update_*,
//! bootstrap.sh for bootstrap_*, scripts/pack-release.sh). Reached only
//! through a shared library such as lib/config.sh, they are omitted and named
//! in an omit line.
//!
//! The light selection, `--light` (`scripts/verify.sh --light`, which the lean
//! driver runs as verify.full on a cycle's work before its pull request, never
//! the builder; the pull request's checks, the batches and the run after the
//! merge keep the rest), maps the same way but less:
//!
//!   - console/: only the crate the path is in, not those that depend on it;
//!     console/core/ is tehas-core alone. The programs of `RUNS` the wanted
//!     crates' tests run, and the Kani rule, stay. A manifest, the lock, a path
//!     in no crate: cargo, as above.
//!   - Tests: only those the change names directly, as for any other path: a
//!     changed test file, the test files that name a changed helper or
//!     fixture, those that name the file. Not those that name console/ or take
//!     a program, nor every shell test for a crate the settings reach, nor the
//!     tests that name only the path's directory; for a path under console/
//!     not the tests whose file name starts with its stem either (install.rs
//!     is not test/install_*_test.sh), heavy or not. A front page file, under
//!     host/fun/, as above: the tests, shell and node, that name its
//!     directory too, for they read its files by it.
//!   - A path no test names: no check at all, the gate's other steps alone.
//!     The gate's own files still ask for the full gate.
//!
//! When unsure it asks for more, never less. A test that reaches a file by a
//! name built at run time is missed here. So are these, which read many files
//! of the tree: of a change in another crate, the law in tehas-core that each
//! setting the sources read is ruled (settings/unruled.rs); of one in
//! analytics or plugin-host, the one clock (console/tests/time.rs); of a shell
//! file, git_starts.rs, unruled.rs and console/tests/store_paths.rs; and of any
//! file that does not bring the console's tests, console/tests/repo_name.rs.
//! The light selection misses this crate's three too. The plain gate has them
//! all. A batch's pull request, a push to a gated branch and the release gate
//! run it (.github/workflows/verify.yml, release-gate.yml). An ordinary pull
//! request runs --changed and the lean driver --light.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

/// <crate>:<crate of a program whose crate metadata does not name>. The tests
/// of the first run the program of the second, found beside the test binary. No
/// manifest says so, so metadata cannot: a change to the program needs those
/// tests, and those tests need the program built by the same cargo command, or
/// they run a stale one. A crate already named as a dependency of the other is
/// left out. test/select_test.sh holds the first of each pair to the crates
/// that look beside their own executable, and this module's tests hold each
/// pair that the sources name to this list or to metadata.
pub const RUNS: &[(&str, &str)] = &[
    ("console", "store"),
    ("console", "tehas-plugin-gate"),
    ("tehas-cycle", "store"),
    ("tehas-cycle", "console"),
    ("tehas-dispatch", "store"),
    ("tehas-dispatch", "console"),
    ("tehas-dispatch", "tehas-cycle"),
];

/// The settings of the lean driver, which name the `tests` folders.
const LEAN_SETTINGS: &str = ".pi/work.json";

/// The crate of the settings every shell test loads, through the console
/// beside it (test/lib.sh). A path in it, or in a crate it reaches, is a change
/// to the settings of every command, so it needs every shell test.
const SETTINGS: &str = "tehas-core";

/// The programs scripts/test.sh builds for the test files, each with the
/// variable that names it to them. A test file that reads one of them takes a
/// program of the workspace from the run, so a change under console/ needs it.
/// The list is the one that run builds, so test/select_test.sh holds it to it.
pub const BINS: &[(&str, &str)] = &[
    ("T_STORE_BIN", "store"),
    ("T_ATTACH_BIN", "attach"),
    ("T_DISPATCH_BIN", "tehas-dispatch"),
    ("T_CYCLE_BIN", "tehas-cycle"),
    ("T_CONSOLE_BIN", "console"),
    ("T_XTASK_BIN", "xtask"),
];

/// The workspace as metadata gives it: the crate of each directory, and the
/// crates that depend on each crate.
struct Crates {
    at: HashMap<String, String>,
    users: HashMap<String, Vec<String>>,
    /// <crate>: the crates of its own dependencies, of any kind.
    deps: HashMap<String, Vec<String>>,
}

fn read_crates(json: &str) -> Option<Crates> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let root = v.get("workspace_root")?.as_str()?;
    let mut at = HashMap::new();
    let mut known = HashSet::new();
    let mut users: HashMap<String, Vec<String>> = HashMap::new();
    let mut deps: HashMap<String, Vec<String>> = HashMap::new();
    for pkg in v.get("packages")?.as_array()? {
        let name = pkg.get("name")?.as_str()?;
        if name.is_empty() {
            return None;
        }
        let manifest = pkg.get("manifest_path")?.as_str()?;
        let rel = manifest.strip_prefix(root).unwrap_or(manifest);
        let rel = rel.strip_suffix("/Cargo.toml").unwrap_or(rel);
        at.insert(format!("console{rel}"), name.to_string());
        known.insert(name.to_string());
        for dep in pkg.get("dependencies")?.as_array()? {
            if !dep.get("path").is_some_and(|p| !p.is_null() && p != false) {
                continue;
            }
            let d = dep.get("name")?.as_str()?;
            users
                .entry(d.to_string())
                .or_default()
                .push(name.to_string());
            deps.entry(name.to_string())
                .or_default()
                .push(d.to_string());
        }
    }
    if !at.contains_key("console") {
        return None;
    }
    for (user, program) in RUNS {
        if !known.contains(*user) || !known.contains(*program) {
            return None;
        }
        users
            .entry(program.to_string())
            .or_default()
            .push(user.to_string());
    }
    Some(Crates { at, users, deps })
}

/// The crate a path under console/ is in, or None when only the whole
/// workspace will do: core/ is that too, except in the light selection. The
/// root package owns console/ itself, so only its two source directories count
/// as in it.
fn crate_of<'a>(crates: &'a Crates, p: &str, light: bool) -> Option<&'a String> {
    let rest = p.strip_prefix("console/")?;
    if (rest.starts_with("core/") && !light)
        || (rest.contains('/') && rest.ends_with("/Cargo.toml"))
    {
        return None;
    }
    if rest.starts_with("src/") || rest.starts_with("tests/") {
        return crates.at.get("console");
    }
    let (first, _) = rest.split_once('/')?;
    crates.at.get(&format!("console/{first}"))
}

/// Whether the list of the Kani proofs names one in the crate of the path `p`
/// under console/.
fn has_a_proof(root: &Path, p: &str) -> bool {
    let list = fs::read_to_string(root.join(crate::kani::FILE)).unwrap_or_default();
    let krate = p.strip_prefix("console/").and_then(|p| p.split_once('/'));
    krate.is_some_and(|(krate, _)| {
        list.lines()
            .any(|l| l.split_once('/').is_some_and(|(first, _)| first == krate))
    })
}

/// Whether the path `p` is for the law that holds `verify.testDirs` of the lean
/// settings to the `tests` folders of the crates: the settings themselves, or a
/// path in such a folder that they do not name, or that is gone and named.
/// Settings that do not read ask for it too.
fn has_a_tests_folder_to_name(root: &Path, p: &str) -> bool {
    if p == LEAN_SETTINGS {
        return true;
    }
    let Some(rest) = p.strip_prefix("console/") else {
        return false;
    };
    let folder = match rest.split('/').collect::<Vec<_>>()[..] {
        ["tests", _, ..] => "console/tests".to_string(),
        [krate, "tests", _, ..] => format!("console/{krate}/tests"),
        _ => return false,
    };
    let text = fs::read_to_string(root.join(LEAN_SETTINGS)).unwrap_or_default();
    let named = serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|v| {
        let dirs = v["verify"]["testDirs"].as_array();
        dirs.is_some_and(|dirs| dirs.iter().any(|d| *d == *folder))
    });
    named != root.join(&folder).is_dir()
}

fn want(crates: &Crates, wanted: &mut BTreeSet<String>, name: &str) {
    if !wanted.insert(name.to_string()) {
        return;
    }
    for d in crates.users.get(name).into_iter().flatten() {
        want(crates, wanted, d);
    }
}

fn base_name(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

/// A file name's stem as a test file's name starts with it: up to the first
/// dot, dashes as underscores.
fn stem(base: &str) -> String {
    base.split('.').next().unwrap_or("").replace('-', "_")
}

/// The shell pattern <start>*<end>.
fn between(file: &str, start: &str, end: &str) -> bool {
    file.len() >= start.len() + end.len() && file.starts_with(start) && file.ends_with(end)
}

/// <stem>_test.sh or <stem>_*_test.sh.
fn named_for(file: &str, stem: &str) -> bool {
    file == format!("{stem}_test.sh") || between(file, &format!("{stem}_"), "_test.sh")
}

/// Whether a test file takes a program of the workspace from the run: it calls
/// one of the helpers of test/lib.sh that copy one in, or names one of the
/// variables the run hands out. Only these names count, word-bounded: the bare
/// name of a program (console, store) is an ordinary word in a test's prose.
fn runs_a_program(t: &[u8]) -> bool {
    [
        "t_store",
        "t_attach",
        "t_dispatch",
        "t_cycle",
        "t_console",
        "t_verb",
    ]
    .iter()
    .chain(BINS.iter().map(|(var, _)| var))
    .any(|needle| has_word(t, needle.as_bytes()))
}

/// Whether <name> reaches <target> through the dependencies of metadata, or the
/// list of programs no manifest names. The directions of `want`: a crate reaches
/// the crates of its own dependencies and the programs it runs.
fn reaches(crates: &Crates, target: &str, name: &str) -> bool {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut todo = vec![name];
    while let Some(n) = todo.pop() {
        if n == target {
            return true;
        }
        if !seen.insert(n) {
            continue;
        }
        for (user, program) in RUNS {
            if *user == n {
                todo.push(program);
            }
        }
        for dep in crates.deps.get(n).into_iter().flatten() {
            todo.push(dep);
        }
    }
    false
}

fn heavy(f: &str) -> bool {
    let b = base_name(f);
    matches!(
        b,
        "update_test.sh" | "pack_release_test.sh" | "bootstrap_test.sh"
    ) || between(b, "install_", "_test.sh")
        || between(b, "update_", "_test.sh")
        || between(b, "bootstrap_", "_test.sh")
}

fn find(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() {
        return (0..=hay.len()).collect();
    }
    hay.windows(needle.len())
        .enumerate()
        .filter(|(_, w)| *w == needle)
        .map(|(i, _)| i)
        .collect()
}

fn word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// grep -wF: an occurrence with no word character on either side of it.
fn has_word(hay: &[u8], needle: &[u8]) -> bool {
    find(hay, needle).into_iter().any(|i| {
        let j = i + needle.len();
        (i == 0 || !word_byte(hay[i - 1])) && (j == hay.len() || !word_byte(hay[j]))
    })
}

fn has(hay: &[u8], needle: &str) -> bool {
    !find(hay, needle.as_bytes()).is_empty()
}

/// `tehas <base>` or `tehasbot <base>`, then no [a-z_-] on the line.
fn has_command(hay: &[u8], base: &str) -> bool {
    ["tehas ", "tehasbot "].iter().any(|run| {
        let needle = format!("{run}{base}");
        find(hay, needle.as_bytes())
            .into_iter()
            .any(|i| match hay.get(i + needle.len()) {
                None | Some(b'\n') => true,
                Some(b) => !(b.is_ascii_lowercase() || *b == b'_' || *b == b'-'),
            })
    })
}

/// The test files and the helpers under test/, read once each.
struct Suite<'r> {
    root: &'r Path,
    tests: Vec<String>,
    helpers: Vec<String>,
    text: HashMap<String, Vec<u8>>,
}

impl<'r> Suite<'r> {
    fn new(root: &'r Path) -> Suite<'r> {
        let mut names: Vec<String> = fs::read_dir(root.join("test"))
            .map(|d| {
                d.filter_map(|e| e.ok())
                    .filter(|e| e.path().is_file())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter(|n| !n.starts_with('.'))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        let tests = names
            .iter()
            .filter(|n| n.ends_with("_test.sh") || n.ends_with("_test.mjs"))
            .map(|n| format!("test/{n}"))
            .collect();
        let helpers = names
            .iter()
            .filter(|n| n.ends_with(".sh") && *n != "lib.sh" && !n.ends_with("_test.sh"))
            .map(|n| format!("test/{n}"))
            .collect();
        Suite {
            root,
            tests,
            helpers,
            text: HashMap::new(),
        }
    }

    fn text(&mut self, f: &str) -> &[u8] {
        if !self.text.contains_key(f) {
            let t = fs::read(self.root.join(f)).unwrap_or_default();
            self.text.insert(f.to_string(), t);
        }
        &self.text[f]
    }

    /// The files of <files> that name <p>. A command's bare name is a common
    /// word (install, update, work), so it counts only after its directory
    /// (libexec/update), after the command that runs it (tehas update), or as
    /// the start of a test file's name (update_release_test.sh), the last only
    /// <by_stem>. A file name with a dot in it is specific enough to count as a
    /// word on its own.
    fn names(&mut self, p: &str, files: &[String], by_stem: bool) -> Vec<String> {
        let base = base_name(p);
        let stem = stem(base);
        let parent = p
            .rsplit_once('/')
            .map(|(dir, _)| format!("{}/{base}", base_name(dir)));
        let command = p.starts_with("libexec/") || p.starts_with("bin/");
        let mut hit = Vec::new();
        for f in files {
            let t = self.text(f);
            if (base.contains('.') && has_word(t, base.as_bytes()))
                || parent.as_deref().is_some_and(|n| has(t, n))
                || (command
                    && (has_command(t, base) || has(t, "libexec/\"") || has(t, "libexec/$")))
            {
                hit.push(f.clone());
                continue;
            }
            let name = base_name(f);
            if by_stem && (named_for(name, &stem) || name == format!("{stem}_test.mjs")) {
                hit.push(f.clone());
            }
        }
        hit
    }

    /// The test files that name <p>, and those that name a helper that names
    /// it; a test file's name that starts with <p>'s stem counts only <by_stem>.
    fn naming(&mut self, p: &str, by_stem: bool) -> Vec<String> {
        let tests = self.tests.clone();
        let helpers = self.helpers.clone();
        let mut hit = self.names(p, &tests, by_stem);
        for h in self.names(p, &helpers, by_stem) {
            let word = base_name(&h).to_string();
            for f in &tests {
                if has_word(self.text(f), word.as_bytes()) {
                    hit.push(f.clone());
                }
            }
        }
        hit
    }
}

fn is_gate(p: &str) -> bool {
    matches!(
        p,
        "scripts/test.sh" | "scripts/verify.sh" | "scripts/select-tests.sh" | "test/lib.sh"
    ) || p.starts_with("console/xtask/")
}

/// The lines for <paths>, as the module's head says. <metadata> is asked at
/// most once, for the first path under console/.
pub fn select(
    root: &Path,
    paths: &[String],
    light: bool,
    metadata: impl FnOnce() -> Option<String>,
) -> Vec<String> {
    let mut suite = Suite::new(root);
    let mut picked: BTreeSet<String> = BTreeSet::new();
    let mut every_shell_test = false;
    let mut direct: HashSet<String> = HashSet::new();
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    let mut metadata = Some(metadata);
    let mut crates: Option<Crates> = None;
    let mut cargo = false;
    let full = |why: String| vec![format!("full {why}")];

    for p in paths {
        let p = p.strip_prefix("./").unwrap_or(p);
        if is_gate(p) {
            return full(format!("{p} is part of the gate itself"));
        }
        if has_a_tests_folder_to_name(root, p) {
            wanted.insert("tehas-lean".to_string());
        }
        if p.starts_with("test/") && (p.ends_with("_test.sh") || p.ends_with("_test.mjs")) {
            if root.join(p).is_file() {
                picked.insert(p.to_string());
            }
            direct.insert(p.to_string());
            continue;
        }
        if p.starts_with("console/") {
            if !cargo {
                if let Some(read) = metadata.take() {
                    crates = read().as_deref().and_then(read_crates);
                }
                match crates
                    .as_ref()
                    .and_then(|c| crate_of(c, p, light).map(|n| (c, n)))
                {
                    Some((_, name)) if light => {
                        wanted.insert(name.clone());
                        if has_a_proof(root, p) {
                            wanted.insert("tehas-xtask".to_string());
                        }
                    }
                    Some((c, name)) => {
                        // A crate the settings reach, by metadata or by the
                        // list above, changes the settings of every command.
                        if name == SETTINGS || reaches(c, SETTINGS, name) {
                            every_shell_test = true;
                        }
                        want(c, &mut wanted, name);
                        // Its laws read every file of Rust.
                        let law = p.ends_with(".rs") && c.at.contains_key("console/xtask");
                        if law || has_a_proof(root, p) {
                            want(c, &mut wanted, "tehas-xtask");
                        }
                    }
                    None => {
                        cargo = true;
                        every_shell_test = true;
                    }
                }
            }
            // The light selection takes the tests that name the file, below,
            // as for any other path.
            if !light {
                let tests = suite.tests.clone();
                for f in tests {
                    if every_shell_test && !f.ends_with(".mjs") {
                        picked.insert(f);
                        continue;
                    }
                    let t = suite.text(&f);
                    if has(t, "console/") || runs_a_program(t) {
                        picked.insert(f);
                    }
                }
                continue;
            }
        }
        let p = match p.strip_prefix("test/fixtures/") {
            Some(rest) => format!("test/fixtures/{}", rest.split('/').next().unwrap_or("")),
            None if p.starts_with("changelog.d/") => "changelog.d".to_string(),
            None => p.to_string(),
        };

        // The heavy files whose name starts with the path's, which it tests
        // directly. Not for a file of the light selection under console/: a
        // stem there (install.rs, update.rs) is a command's name, and the
        // tests of the command are not the file's; only a test that names
        // its path, or a test file the change touches, runs for it.
        let by_stem = !(light && p.starts_with("console/"));
        if by_stem {
            let own = stem(base_name(&p));
            for f in &suite.tests {
                if named_for(base_name(f), &own) {
                    direct.insert(f.clone());
                }
            }
        }
        let mut hit = suite.naming(&p, by_stem);
        if p.starts_with("test/") && p.ends_with(".sh") {
            direct.extend(hit.iter().cloned());
        }
        // The light selection keeps the directory rule for the front page
        // alone, whose tests read its files by their directory.
        if let Some((dir, _)) = p.rsplit_once('/') {
            if dir.contains('/') && (!light || p.starts_with("host/fun/")) {
                hit.extend(suite.naming(dir, true));
            }
        }
        if !hit.is_empty() {
            picked.extend(hit);
            continue;
        }
        if light || p.starts_with("docs/") || (p.ends_with(".md") && !p.contains('/')) {
            continue;
        }
        return full(format!("no test names {p}"));
    }

    let mut lines = Vec::new();
    if cargo {
        lines.push("cargo".to_string());
    } else if !wanted.is_empty() {
        // To the end: a program's crate can be the first of another pair.
        while let Some((_, program)) = RUNS
            .iter()
            .find(|(user, program)| wanted.contains(*user) && !wanted.contains(*program))
        {
            wanted.insert(program.to_string());
        }
        lines.extend(wanted.iter().map(|c| format!("crate {c}")));
    }
    for f in picked {
        let kind = if heavy(&f) && !direct.contains(&f) {
            "omit"
        } else if f.ends_with(".mjs") {
            "node"
        } else {
            "test"
        };
        lines.push(format!("{kind} {f}"));
    }
    lines
}

#[cfg(test)]
mod tests;
