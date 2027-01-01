//! Name the checks a change needs, from the paths it touched. It is the
//! selection behind `scripts/verify.sh --changed`, the gate a developer runs
//! while working. The full gate stays what the driver and CI run.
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
//! When unsure it asks for more, never less. A test that reaches a file by a
//! name built at run time is missed here; the full gate the driver and CI run
//! still has it.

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
/// workspace will do. The root package owns console/ itself, so only its two
/// source directories count as in it.
fn crate_of<'a>(crates: &'a Crates, p: &str) -> Option<&'a String> {
    let rest = p.strip_prefix("console/")?;
    if rest.starts_with("core/") || (rest.contains('/') && rest.ends_with("/Cargo.toml")) {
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
    /// the start of a test file's name (update_release_test.sh). A file name
    /// with a dot in it is specific enough to count as a word on its own.
    fn names(&mut self, p: &str, files: &[String]) -> Vec<String> {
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
            if named_for(name, &stem) || name == format!("{stem}_test.mjs") {
                hit.push(f.clone());
            }
        }
        hit
    }

    /// The test files that name <p>, and those that name a helper that names
    /// it.
    fn naming(&mut self, p: &str) -> Vec<String> {
        let tests = self.tests.clone();
        let helpers = self.helpers.clone();
        let mut hit = self.names(p, &tests);
        for h in self.names(p, &helpers) {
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
                match crates.as_ref().and_then(|c| crate_of(c, p).map(|n| (c, n))) {
                    Some((c, name)) => {
                        // A crate the settings reach, by metadata or by the
                        // list above, changes the settings of every command.
                        if name == SETTINGS || reaches(c, SETTINGS, name) {
                            every_shell_test = true;
                        }
                        want(c, &mut wanted, name);
                        if has_a_proof(root, p) {
                            want(c, &mut wanted, "tehas-xtask");
                        }
                    }
                    None => {
                        cargo = true;
                        every_shell_test = true;
                    }
                }
            }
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
        let p = match p.strip_prefix("test/fixtures/") {
            Some(rest) => format!("test/fixtures/{}", rest.split('/').next().unwrap_or("")),
            None if p.starts_with("changelog.d/") => "changelog.d".to_string(),
            None => p.to_string(),
        };

        // The heavy files whose name starts with the path's, which it tests
        // directly.
        let own = stem(base_name(&p));
        for f in &suite.tests {
            if named_for(base_name(f), &own) {
                direct.insert(f.clone());
            }
        }
        let mut hit = suite.naming(&p);
        if p.starts_with("test/") && p.ends_with(".sh") {
            direct.extend(hit.iter().cloned());
        }
        if let Some((dir, _)) = p.rsplit_once('/') {
            if dir.contains('/') {
                hit.extend(suite.naming(dir));
            }
        }
        if !hit.is_empty() {
            picked.extend(hit);
            continue;
        }
        if p.starts_with("docs/") || (p.ends_with(".md") && !p.contains('/')) {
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

/// What a step of the gate reads, for `xtask cached-step` (src/cached_step.rs):
/// the paths, the tools and the settings whose change makes a kept pass of it
/// stale. The other way round from `select`, which says what steps a path
/// feeds, and wider: a path left out here is a pass kept for a tree it was
/// never run on, one put in too many only a run that was not needed.
pub(crate) struct Step {
    /// git pathspecs, from the root of the checkout. A plain path that git
    /// ignores, the names list, is read as a file.
    pub(crate) inputs: Vec<String>,
    /// Each run with --version; the words a command line splits into.
    pub(crate) tools: &'static [&'static str],
    pub(crate) env: &'static [&'static str],
    /// Why a pass of it is never kept, or None.
    pub(crate) never: Option<&'static str>,
    /// A nextest filter of the tests of the step that are never kept, which
    /// the caller runs apart.
    pub(crate) apart: Option<&'static str>,
}

/// The file nobody commits that the gate reads when it is there.
const NAMES: &str = "scripts/check-generic.names";

/// The laws that use this host's own service manager, which say SKIPPED where
/// there is none: what they pass on says nothing of the next run. The same
/// filter stands in console/.config/nextest.toml, which a test holds to this.
const HOST_LAWS: &str = "(package(tehas-operator) & binary(gate_real_laws)) \
    | (package(tehas-adapter) & test(=child_tests::a_fenced_child_writes_its_served_call_to_the_record))";

const CARGO_TOOLS: &[&str] = &["cargo", "rustc", "cargo nextest", "git"];
const CARGO_ENV: &[&str] = &[
    "CI",
    "TEHAS_USER_UNITS_REQUIRED",
    "TEHAS_TEST_SPEED",
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
];

/// Whether a shell test file reads the other test files, by the words that
/// find them. What it reads that way is among its inputs.
fn reads_tests(text: &str, own: &str) -> bool {
    let text = text.replace(own, "");
    [
        "_test.", "ls-files", "test/*", "test/\"", "/test\"", "/test/$", "\"test\"",
    ]
    .iter()
    .any(|w| text.contains(w))
}

/// The step called `name`, or None for a name this knows nothing of:
///
///   workspace-tests, documentation-tests  the workspace's tests: the whole
///       tree, for some of them read every tracked file (console/tests/repo_name.rs)
///   test/<file>_test.sh  one shell test file: the whole tree but the other
///       test files, unless it reads them; the heavy files are never kept
///   front-page-tests  the node tests: test/ without the shell tests, and
///       what they load, host/, api/, the gate's page of console/plugin and
///       the fuzz corpora
pub(crate) fn step(root: &Path, name: &str) -> Option<Step> {
    let whole = || vec![".".to_string(), NAMES.to_string()];
    let step = |inputs, tools, env| Step {
        inputs,
        tools,
        env,
        never: None,
        apart: None,
    };
    match name {
        "workspace-tests" => Some(Step {
            apart: Some(HOST_LAWS),
            ..step(whole(), CARGO_TOOLS, CARGO_ENV)
        }),
        "documentation-tests" => Some(step(whole(), CARGO_TOOLS, CARGO_ENV)),
        "front-page-tests" => Some(step(
            ["test/", ":(exclude,glob)test/*_test.sh", "host/", "api/"]
                .into_iter()
                .chain(["console/plugin/", "fuzz/corpora/"])
                .map(String::from)
                .collect(),
            &["node"],
            &["CI"],
        )),
        _ if name.starts_with("test/")
            && name.ends_with("_test.sh")
            && !name[5..].contains('/') =>
        {
            let text = fs::read_to_string(root.join(name)).ok()?;
            let mut inputs = whole();
            if !reads_tests(&text, base_name(name)) {
                let others = Suite::new(root).tests;
                inputs.extend(
                    others
                        .into_iter()
                        .filter(|t| t != name)
                        .map(|t| format!(":(exclude,literal){t}")),
                );
            }
            let tools = &[
                "bash",
                "git",
                "jq",
                "shellcheck",
                "cargo",
                "rustc",
                "node",
                "python3",
            ];
            let env = &["CI", "TEHAS_TEST_STRICT", "TEHAS_USER_UNITS_REQUIRED"];
            let never = heavy(name)
                .then_some("a heavy file, which installs, updates or bootstraps: it always runs");
            Some(Step {
                never,
                ..step(inputs, tools, env)
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
