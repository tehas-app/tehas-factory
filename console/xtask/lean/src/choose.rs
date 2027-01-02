//! Which test targets a roster runs. With the branch the work targets, those
//! of the crates in which a file changed since the merge base with it,
//! committed or not: the crate itself, not the crates that depend on it. A
//! change to the workspace's own build files ([`builds_all`]) runs every
//! target. A change that touches no crate runs [`QUICK`], for lean takes a
//! roster that names no test for a hand-back. With no branch, or no merge
//! base with it, every target, as before; and every target too when the
//! choice cannot be made.
//!
//! Lean runs the roster at the head and then, when a test failed there, in a
//! worktree of the base, and a test that failed at the head must have run at
//! the base too. The base has no change of its own, so the head leaves the
//! targets it chose in the repository's git folder, which every worktree
//! shares, under its commit, and a roster adds to its own choice those of the
//! commits that are it or descend from it. Runs from one base at once add each
//! other's: more at the base, never fewer, and never less than a checkout's
//! own change, committed or not.
//!
//! A checkout in which nothing differs from the merge base and nothing is
//! untracked, with no choice of a head after it, has nothing to compare: its
//! work is in the base already, HEAD itself or a branch that holds it. The
//! roster refuses it rather than pass over nothing. The base's own run is
//! such a checkout, and it finds the head's choice; a change not yet
//! committed is the change.

use crate::lean::{module_files, Target};
use crate::workspace;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The laws a roster runs when a change touches no crate, 35 tests: each fast
/// and stable, reading only what the tree holds, with no program started, no
/// network, no clock and no file written.
pub const QUICK: &[(&str, &str)] = &[
    // The events' envelope in JSON, the wire every crate reads and writes.
    ("tehas-core", "events_json"),
    // The drafts check refuses the texts the planner posted: the tree's files.
    ("tehas-core", "real_drafts"),
    // The frozen command list of the forge face, api/forge/subset.toml.
    ("tehas-core", "forge_subset"),
    // The mask of secrets in what is printed, each in a program of its own.
    ("tehas-core", "mask_env"),
    ("tehas-core", "mask_pem_env"),
    ("tehas-core", "mask_keys_env"),
    // The freeze rule an adapter outside the ports meets.
    ("tehas-ports", "build"),
    // The read laws of the ports against the fake, and the fakes they catch.
    ("tehas-ports", "reads"),
];

/// The folder in git's own, shared by the worktrees, of the heads' choices.
const RECORDS: &str = "tehas-lean-roster";

/// A head's choice is read for a day: the base run starts when the head's
/// ends, and a choice too old to read leaves the base with fewer.
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// The targets the roster runs in the checkout `root`, measured against the
/// branch `base`; every target without one. Why not, when there is nothing
/// to compare.
pub fn roster<'a>(
    root: &Path,
    all: &'a [Target],
    base: Option<&str>,
) -> Result<Vec<&'a Target>, String> {
    let Some(base) = base else {
        return Ok(all.iter().collect());
    };
    if let Some(why) = nothing_to_compare(root, base) {
        return Err(why);
    }
    Ok(match choose(root, all, base) {
        Ok((chosen, which)) => {
            eprintln!(
                "lean-roster: {} of {} targets, {which}",
                chosen.len(),
                all.len()
            );
            chosen
        }
        Err(why) => {
            eprintln!("lean-roster: every target: {why}");
            all.iter().collect()
        }
    })
}

/// Why `root` has nothing to compare with `base`: nothing differs from the
/// merge base with it, nothing is untracked, and no head after HEAD left a
/// choice. None when git cannot say, for the choice then runs every target.
fn nothing_to_compare(root: &Path, base: &str) -> Option<String> {
    let head = git(root, &["rev-parse", "HEAD"]).ok()?;
    let from = git(root, &["merge-base", "HEAD", base]).ok()?;
    let changed = git(root, &["diff", "--name-only", "--no-renames", "-z", &from]).ok()?;
    let others = git(root, &["ls-files", "-z", "--others", "--exclude-standard"]).ok()?;
    let common = git(root, &["rev-parse", "--git-common-dir"]).ok()?;
    let records = root.join(common).join(RECORDS);
    let empty = changed.is_empty() && others.is_empty();
    (empty && recorded(root, &records, &head).is_empty()).then(|| {
        format!(
            "the work is already in {base}: nothing differs from the merge base \
             with it, so there is nothing to compare"
        )
    })
}

/// The targets of the crates this checkout changed, and those the heads after
/// this commit chose; and why. Once the merge base is found, the choice is
/// written for the base whatever it is: when the choice cannot be made, every
/// target, which the head then runs; and when the record cannot be written,
/// every target is tried once more, so the base never reads a smaller one.
fn choose<'a>(
    root: &Path,
    all: &'a [Target],
    base: &str,
) -> Result<(Vec<&'a Target>, String), String> {
    let from = git(root, &["merge-base", "HEAD", base])
        .map_err(|e| format!("there is no merge base with {base}: {e}"))?;
    let head = git(root, &["rev-parse", "HEAD"])?;
    let records = Path::new(&git(root, &["rev-parse", "--git-common-dir"])?).join(RECORDS);
    let records = root.join(records);
    let (chosen, which) = match since(root, all, &from, &records, &head) {
        Ok(choice) => choice,
        Err(why) => (all.iter().collect(), format!("every target: {why}")),
    };
    if head != from {
        let lines = |v: &[&Target]| -> String { v.iter().map(|t| name(t) + "\n").collect() };
        if let Err(e) = write(&records, &head, &lines(&chosen)) {
            if chosen.len() != all.len() {
                let _ = write(&records, &head, &lines(&all.iter().collect::<Vec<_>>()));
            }
            return Err(format!("{}: {e}", records.display()));
        }
    }
    Ok((chosen, which))
}

/// The targets of the crates changed since `from`, committed or not, and
/// those the heads after `head` chose; and why. A file that moved changed
/// both places, and git quotes a name that is not ASCII but with `-z`.
fn since<'a>(
    root: &Path,
    all: &'a [Target],
    from: &str,
    records: &Path,
    head: &str,
) -> Result<(Vec<&'a Target>, String), String> {
    let diff = crate::git::git(root, &["diff", "--name-only", "--no-renames", "-z", from])?;
    let others = crate::git::git(root, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let names = diff.split('\0').chain(others.split('\0'));
    let changed: Vec<String> = names.filter(|f| !f.is_empty()).map(String::from).collect();
    if let Some(file) = changed.iter().find(|f| builds_all(f)) {
        let which = format!("every target: {file} builds every crate");
        return Ok((all.iter().collect(), which));
    }
    let json = workspace::cargo_metadata(root).ok_or("cargo metadata failed")?;
    let folders = workspace::folders(&json).ok_or("cargo metadata names no folders")?;
    let crates = touched(root, all, &folders, &changed);
    let named = recorded(root, records, head);
    let chosen = pick(all, &crates, &named, QUICK);
    let which = match (crates.is_empty(), named.is_empty()) {
        (true, true) => "the quick laws: the change touches no crate".to_string(),
        (true, false) => "those the heads after this commit ran".to_string(),
        (false, _) => format!("the crates {}", Vec::from_iter(crates).join(" ")),
    };
    Ok((chosen, which))
}

/// The files of the workspace's own build, which every crate is built by: its
/// manifest, which is the root package's too, its lock, and the settings of
/// cargo, nextest and clippy. The gate's changed mode runs the whole
/// workspace for them (console/xtask/src/select.rs).
pub fn builds_all(file: &str) -> bool {
    let whole = [
        "console/Cargo.toml",
        "console/Cargo.lock",
        "console/clippy.toml",
    ];
    let folders = ["console/.config/", "console/.cargo/", ".cargo/"];
    whole.contains(&file) || folders.iter().any(|f| file.starts_with(f))
}

/// A target as a record names it.
fn name(t: &Target) -> String {
    format!("{}::{}", t.package, t.target)
}

/// The packages of the `changed` files: the deepest package folder that
/// holds a file, where the root package, `console`, holds only its `src/` and
/// `tests/`; and the package of each target that is the file or reads it.
pub fn touched(
    root: &Path,
    all: &[Target],
    folders: &[(String, String)],
    changed: &[String],
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut read: Option<HashMap<PathBuf, Vec<&str>>> = None;
    for file in changed {
        let holds = |(_, dir): &&(String, String)| match dir.as_str() {
            "console" => file.starts_with("console/src/") || file.starts_with("console/tests/"),
            dir => file.strip_prefix(dir).is_some_and(|r| r.starts_with('/')),
        };
        let deepest = folders.iter().filter(holds).max_by_key(|(_, d)| d.len());
        out.extend(deepest.map(|(p, _)| p.clone()));
        if !file.ends_with(".rs") {
            continue;
        }
        let read = read.get_or_insert_with(|| readers(root, all));
        if let Ok(at) = root.join(file).canonicalize() {
            out.extend(read.get(&at).into_iter().flatten().map(|p| p.to_string()));
        }
    }
    out
}

/// Each file of a target and of the modules it reads, with their packages.
fn readers<'a>(root: &Path, all: &'a [Target]) -> HashMap<PathBuf, Vec<&'a str>> {
    let mut out: HashMap<PathBuf, Vec<&str>> = HashMap::new();
    for t in all {
        let main = root.join(&t.file);
        let own = main.canonicalize().into_iter();
        for f in own.chain(module_files(&main)) {
            out.entry(f).or_default().push(&t.package);
        }
    }
    out
}

/// The targets of `crates` and those `named`; with none, those of `quick` the
/// workspace has; with none of those either, every target.
pub fn pick<'a>(
    all: &'a [Target],
    crates: &BTreeSet<String>,
    named: &BTreeSet<String>,
    quick: &[(&str, &str)],
) -> Vec<&'a Target> {
    let of = |t: &&Target| crates.contains(&t.package) || named.contains(&name(t));
    let is_quick = |t: &&Target| quick.contains(&(t.package.as_str(), t.target.as_str()));
    let mut chosen: Vec<&Target> = all.iter().filter(of).collect();
    if chosen.is_empty() {
        chosen = all.iter().filter(is_quick).collect();
    }
    if chosen.is_empty() {
        chosen = all.iter().collect();
    }
    chosen
}

/// The targets the heads that descend from `head`, or are it, chose. Those
/// older than [`KEPT`] are removed.
fn recorded(root: &Path, records: &Path, head: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(records) else {
        return out;
    };
    for e in entries.flatten() {
        let path = e.path();
        let age = e.metadata().and_then(|m| m.modified()).ok();
        let age = age.and_then(|at| SystemTime::now().duration_since(at).ok());
        if age.is_none_or(|age| age > KEPT) {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.')
            || git(root, &["merge-base", "--is-ancestor", head, &name]).is_err()
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        out.extend(text.lines().map(String::from));
    }
    out
}

/// `text` into `dir/name` whole: a reader at the same time sees the old or
/// the new.
fn write(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let new = dir.join(format!(".{name}.{}", std::process::id()));
    std::fs::write(&new, text)?;
    std::fs::rename(&new, dir.join(name))
}

/// What `git` in `root` printed, trimmed, or what it said when it failed.
fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    crate::git::git(root, args).map(|out| out.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(package: &str, target: &str, file: &str) -> Target {
        Target {
            package: package.into(),
            target: target.into(),
            file: file.into(),
        }
    }

    fn folders() -> Vec<(String, String)> {
        [
            ("console", "console"),
            ("tehas-xtask", "console/xtask"),
            ("tehas-lean", "console/xtask/lean"),
            ("tehas-core", "console/core"),
        ]
        .map(|(p, d)| (p.to_string(), d.to_string()))
        .to_vec()
    }

    fn touched_by(files: &[&str]) -> Vec<String> {
        let all = [t(
            "tehas-lean",
            "roster",
            "console/xtask/tests/lean/roster.rs",
        )];
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        let root = Path::new("/no/such/checkout");
        Vec::from_iter(touched(root, &all, &folders(), &files))
    }

    #[test]
    fn a_file_is_in_the_deepest_package_that_holds_it_and_none_that_depends_on_it() {
        assert_eq!(
            touched_by(&["console/xtask/lean/src/lean.rs"]),
            ["tehas-lean"]
        );
        assert_eq!(
            touched_by(&["console/xtask/src/select.rs"]),
            ["tehas-xtask"]
        );
        assert_eq!(touched_by(&["console/core/src/lib.rs"]), ["tehas-core"]);
        assert_eq!(touched_by(&["console/corefile"]), Vec::<String>::new());
    }

    #[test]
    fn the_root_package_holds_only_its_source_and_its_tests() {
        assert_eq!(touched_by(&["console/src/main.rs"]), ["console"]);
        assert_eq!(touched_by(&["console/tests/x.rs"]), ["console"]);
        for file in [
            "console/Cargo.lock",
            "console/README.md",
            "docs/a.md",
            "scripts/x.sh",
        ] {
            assert_eq!(touched_by(&[file]), Vec::<String>::new(), "{file}");
        }
    }

    #[test]
    fn the_workspace_build_files_build_every_crate() {
        for file in [
            "console/Cargo.toml",
            "console/Cargo.lock",
            "console/clippy.toml",
            "console/.config/nextest.toml",
            ".cargo/config.toml",
        ] {
            assert!(builds_all(file), "{file}");
        }
        for file in [
            "console/a/Cargo.toml",
            "console/src/main.rs",
            "docs/Cargo.lock",
        ] {
            assert!(!builds_all(file), "{file}");
        }
    }

    #[test]
    fn a_change_with_no_crate_runs_the_quick_laws_or_every_target_when_none_is_there() {
        let all = [
            t("a", "ok", "a.rs"),
            t("a", "slow", "s.rs"),
            t("b", "ok", "b.rs"),
        ];
        let names = |v: Vec<&Target>| {
            v.iter()
                .map(|t| format!("{}::{}", t.package, t.target))
                .collect::<Vec<_>>()
        };
        let none = BTreeSet::new();
        assert_eq!(names(pick(&all, &none, &none, &[("a", "ok")])), ["a::ok"]);
        assert_eq!(
            names(pick(&all, &none, &none, &[("z", "ok")])),
            ["a::ok", "a::slow", "b::ok"]
        );
        let b = BTreeSet::from(["b".to_string()]);
        assert_eq!(names(pick(&all, &b, &none, &[("a", "ok")])), ["b::ok"]);
        let c = BTreeSet::from(["c".to_string()]);
        assert_eq!(
            names(pick(&all, &c, &none, &[("a", "ok")])),
            ["a::ok"],
            "a crate of no tests"
        );
        let slow = BTreeSet::from(["a::slow".to_string()]);
        assert_eq!(names(pick(&all, &none, &slow, &[("a", "ok")])), ["a::slow"]);
        assert_eq!(
            names(pick(&all, &b, &slow, &[("a", "ok")])),
            ["a::slow", "b::ok"]
        );
    }

    /// Lean hands back a roster of no test, and a quick law that is gone
    /// leaves fewer: each one named is a target of the workspace, and they
    /// hold some 20 to 50 tests.
    #[test]
    fn the_quick_laws_are_targets_of_the_workspace_with_20_to_50_tests() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let all = workspace::targets(&root).expect("cargo metadata of the workspace");
        let mut tests = 0;
        for (package, target) in QUICK {
            let found = all
                .iter()
                .find(|t| t.package == *package && t.target == *target);
            let t = found.unwrap_or_else(|| panic!("{package}::{target} is no target"));
            let src = std::fs::read_to_string(root.join(&t.file)).unwrap();
            tests += src.matches("#[test]").count();
        }
        assert!((20..=50).contains(&tests), "{tests} tests");
    }
}
