//! What tehas's own conflict resolver may take, and what it may have changed.
//!
//! Lean refuses a pull request that conflicts with its branch, so tehas makes
//! the merge commit itself: git merges, one run of the coding agent edits the
//! files git could not merge, and this module judges both ends of that run.
//! Nothing here asks the agent whether it did well. [`refuse`] says before the
//! run which conflicts wait for a person, and [`check`] says after it whether
//! the merge is git's own in every file that did not conflict.
//!
//! There is no rule that settles a conflict without the agent. "Both sides only
//! added lines, so keep both" was measured on this repository's own merges:
//! of 451 such files 28 in a hundred ended with one side's text dropped or
//! changed, and a page of the manual has no test that would notice.

use std::collections::{BTreeMap, BTreeSet};

/// The length of the resolver's conflict markers, longer than git's own seven,
/// so a file that holds such a line as its text is not read as a conflict.
pub const MARK: usize = 31;

/// The most files and the most hunks the resolver takes; more wait for a
/// person.
pub const MOST_FILES: usize = 10;
pub const MOST_HUNKS: usize = 30;

/// One file git could not merge: the object of each side that the index holds
/// (the base, ours, theirs), and whether one of them is no ordinary file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    pub ids: [Option<String>; 3],
    odd: bool,
    /// Whether one of them can be run.
    runs: bool,
}

impl Sides {
    /// Whether both sides of the merge still hold the file.
    pub fn both(&self) -> bool {
        self.ids[1].is_some() && self.ids[2].is_some()
    }
}

/// The files of `git ls-files -u -z`, or of `git merge-tree -z` after its first
/// word, by path. None for a line of another
/// shape: an answer that cannot be read is no list of nothing.
pub fn unmerged(text: &str) -> Option<BTreeMap<String, Sides>> {
    let mut out: BTreeMap<String, Sides> = BTreeMap::new();
    for line in text.split('\0').filter(|l| !l.is_empty()) {
        let (meta, path) = line.split_once('\t')?;
        let mut words = meta.split(' ');
        let (mode, id, stage) = (words.next()?, words.next()?, words.next()?);
        if !tehas_core::grammar::commit_id(id) || path.is_empty() || words.next().is_some() {
            return None;
        }
        let side = match stage {
            "1" => 0,
            "2" => 1,
            "3" => 2,
            _ => return None,
        };
        let sides = out.entry(path.to_string()).or_default();
        sides.ids[side] = Some(id.to_string());
        sides.odd |= !matches!(mode, "100644" | "100755");
        sides.runs |= mode == "100755";
    }
    Some(out)
}

/// The entries of `git ls-tree -r -z`, each path with its mode and object.
/// None for a line of another shape.
pub fn entries(text: &str) -> Option<BTreeMap<String, String>> {
    text.split('\0')
        .filter(|l| !l.is_empty())
        .map(|line| {
            let (meta, path) = line.split_once('\t')?;
            (!path.is_empty() && meta.split(' ').count() == 3)
                .then(|| (path.to_string(), meta.to_string()))
        })
        .collect()
}

/// Whether a path is one a cycle is judged by, or one that tells an agent or git
/// what to do: an agent that resolves a conflict there would write its own rules.
/// In any case of the letters, since some file systems and tools take none.
fn gate_file(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or("");
    path.split('/')
        .any(|part| matches!(part, ".pi" | ".tehas" | ".github" | ".gitlab-ci.yml"))
        || matches!(
            name,
            "agents.md"
                | "claude.md"
                | "claude.local.md"
                | "skill.md"
                | "agents.json"
                | "codeowners"
                | ".gitattributes"
                | ".gitmodules"
                | ".lfsconfig"
        )
}

/// The folders whose files a tool runs or is set by.
const RUN_FOLDERS: [&str; 9] = [
    ".cargo",
    ".husky",
    ".githooks",
    ".lefthook",
    ".claude",
    ".vscode",
    ".devcontainer",
    ".circleci",
    ".gitlab",
];

/// File names, up to their first dot, that a build or a tool runs from.
const RUN_STEMS: [&str; 13] = [
    "dockerfile",
    "containerfile",
    "makefile",
    "gnumakefile",
    "jenkinsfile",
    "justfile",
    "rakefile",
    "taskfile",
    "gulpfile",
    "gruntfile",
    "lefthook",
    "rust-toolchain",
    "gradlew",
];

/// File names a build or a tool runs from. An install's own are in
/// `tehas_core::install`.
const RUN_NAMES: [&str; 26] = [
    "build.rs",
    "cmakelists.txt",
    "setup.py",
    "setup.cfg",
    "conftest.py",
    "tox.ini",
    "noxfile.py",
    "pom.xml",
    "gradle.properties",
    "gradle-wrapper.properties",
    "flake.nix",
    "flake.lock",
    "mise.toml",
    ".mise.toml",
    ".tool-versions",
    ".justfile",
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    ".pnpmfile.cjs",
    ".envrc",
    ".pre-commit-config.yaml",
    ".overcommit.yml",
    ".lefthook.yml",
    ".lefthook.yaml",
    ".lefthook.toml",
];

/// Endings of files a shell, a build or systemd runs.
const RUN_ENDS: [&str; 24] = [
    "sh",
    "bash",
    "zsh",
    "fish",
    "ksh",
    "ps1",
    "bat",
    "cmd",
    "mk",
    "dockerfile",
    "gradle",
    "kts",
    "rake",
    "gemspec",
    "nix",
    "service",
    "timer",
    "socket",
    "path",
    "target",
    "mount",
    "automount",
    "slice",
    "swap",
];

/// Whether a path tells a build, a package manager or a tool what to run: the
/// next gate would do what the agent wrote there before a person has read it.
/// A lock file is one too, since it names where code is fetched from, and a
/// model cannot work out a checksum. Test sources and the scripts of a language
/// are not here: a gate runs them as well, and its container holds nothing.
fn runs_code(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let stem = name.split('.').next().unwrap_or("");
    let last = name.rsplit_once('.').map_or("", |(_, end)| end);
    let script = matches!(last, "js" | "cjs" | "mjs" | "ts" | "cts" | "mts");
    // `vite.config.ts` and `.eslintrc.cjs` are run by the tool they set.
    let own = name.starts_with('.') && name.contains("rc.");
    let set_by_script = script && (name.contains(".config.") || own);
    let compose = matches!(stem, "compose" | "docker-compose") && matches!(last, "yml" | "yaml");
    folders
        .split('/')
        // A drop-in of a unit of systemd stands in `<unit>.d`.
        .any(|f| RUN_FOLDERS.contains(&f) || f.ends_with(".service.d") || f.ends_with(".timer.d"))
        || tehas_core::install::decides(name)
        || RUN_STEMS.contains(&stem)
        || RUN_NAMES.contains(&name)
        || (name.contains('.') && RUN_ENDS.contains(&last))
        || set_by_script
        || compose
}

/// Whether a file is a script by its first line, which says what runs it.
pub fn is_script(bytes: &[u8]) -> bool {
    bytes.starts_with(b"#!")
}

/// Why a file that is run waits for a person.
pub const RUN: &str = "a file that a build or a gate runs conflicts";

/// Whether git's own words name a conflict that no line of a file holds: a
/// folder split in two, a file where a folder is. `words` is what `git merge-tree
/// -z` prints behind its list of files. None for words of another shape. Only
/// the two kinds named here are taken, so one of a later git waits for a person.
pub fn told_elsewhere(words: &str) -> Option<bool> {
    let mut parts = words.split('\0');
    let mut other = false;
    loop {
        let count = parts.next()?;
        if count.is_empty() {
            return parts.next().is_none().then_some(other);
        }
        for _ in 0..count.parse::<usize>().ok()? {
            parts.next()?;
        }
        other |= !matches!(parts.next()?, "Auto-merging" | "CONFLICT (contents)");
        parts.next()?;
    }
}

/// Whether a path is a changelog. Two of the thirty conflicts the resolver was
/// measured on ended wrong with nothing to notice it, and both were there: a
/// paragraph lost, an entry left under a version already released.
fn changelog(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    let (stem, end) = name.split_once('.').unwrap_or((&name, ""));
    matches!(stem, "changelog" | "changes" | "history") && matches!(end, "" | "md" | "txt" | "rst")
}

/// Whether a path can be named to docker as a mount, and to the agent on a line
/// of its own that shows what it is.
fn nameable(path: &str) -> bool {
    !path.ends_with(' ')
        && !path
            .chars()
            .any(|c| matches!(c, ',' | '"') || tehas_core::text::to_space(c) || !shown(c))
}

fn shown(c: char) -> bool {
    !c.is_control() && !tehas_core::text::hidden(c)
}

/// Whether a line is a marker of the resolver's merge.
fn marker(line: &str) -> bool {
    // Nearly every line of a long text ends here.
    if line.len() < MARK {
        return false;
    }
    ["<", "|", "=", ">"].iter().any(|c| {
        line.strip_prefix(&c.repeat(MARK))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' ') || rest == "\r")
    })
}

/// Whether a text of a side holds a marker of the resolver's as its own line:
/// the places that conflict could not be told from it.
pub fn holds_marker(text: &str) -> bool {
    text.lines().any(marker)
}

/// The text of a conflicted file outside its hunks, in its order: one piece
/// before the first, one after each. None when the markers do not stand as git
/// writes them.
fn outside(text: &str) -> Option<Vec<&str>> {
    // The markers of a hunk, in order.
    const TURN: [char; 4] = ['<', '|', '=', '>'];
    let (mut pieces, mut from, mut at, mut next) = (vec![], 0, 0, 0);
    for line in text.split_inclusive('\n') {
        let end = at + line.len();
        if marker(line.trim_end_matches('\n')) {
            if !line.starts_with(TURN[next]) {
                return None;
            }
            match next {
                0 => pieces.push(&text[from..at]),
                3 => from = end,
                _ => {}
            }
            next = (next + 1) % TURN.len();
        }
        at = end;
    }
    pieces.push(&text[from..]);
    (next == 0).then_some(pieces)
}

/// The hunks of a conflicted text, 0 when it has none that can be read.
pub fn hunks(text: &str) -> usize {
    outside(text).map_or(0, |pieces| pieces.len() - 1)
}

/// Whether `done` is the conflicted text `marked` with nothing but its hunks
/// replaced: each piece outside them stands there byte for byte, as whole
/// lines, in its order.
///
/// A right merge sometimes needs a line beside a hunk, an import that both sides
/// brought for one. That is refused too and waits for a person: a bound of some
/// lines around a hunk would be room for a change nobody asked for, and git's
/// `--diff3` already leaves in the hunk what both sides changed alike at its
/// edges.
fn only_hunks_changed(marked: &str, done: &str) -> bool {
    let Some(pieces) = outside(marked) else {
        return false;
    };
    let (Some((first, rest)), true) = (pieces.split_first(), pieces.len() > 1) else {
        return false;
    };
    let Some((last, middle)) = rest.split_last() else {
        return false;
    };
    let starts_line = |at: usize| at == 0 || done.as_bytes()[at - 1] == b'\n';
    if !done.starts_with(first) || !done.ends_with(last) {
        return false;
    }
    let end = done.len() - last.len();
    let mut at = first.len();
    // The first line a piece fits at leaves the most room for those after it.
    // Every piece ends its line, so `at` is always the start of one, and the
    // search is for the piece behind a line end: one pass over the text for all.
    for piece in middle {
        if at == 0 && done.starts_with(piece) {
            at = piece.len();
            continue;
        }
        let from = at.saturating_sub(1);
        match done[from..].find(&format!("\n{piece}")) {
            Some(n) => at = from + n + 1 + piece.len(),
            None => return false,
        }
    }
    at <= end && (last.is_empty() || starts_line(end))
}

/// Why a conflict waits for a person, None when the resolver takes it. `files`
/// are the files git could not merge, and `text` reads one as the merge left
/// it, None when it is no text.
pub fn refuse(
    files: &BTreeMap<String, Sides>,
    text: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    if files.is_empty() {
        return Some("git names no file that conflicts".into());
    }
    if files.len() > MOST_FILES {
        return Some(format!(
            "{} files conflict, more than {MOST_FILES}",
            files.len()
        ));
    }
    let mut count = 0;
    for (path, sides) in files {
        if gate_file(path) {
            return Some("a file that cycles are judged by conflicts".into());
        }
        if runs_code(path) || sides.runs {
            return Some(RUN.into());
        }
        if changelog(path) {
            return Some("the changelog conflicts, and no check would notice a lost entry".into());
        }
        if !nameable(path) {
            return Some(
                "a file with a comma, a quote, a control character or a space at the end of its name conflicts".into(),
            );
        }
        if sides.odd {
            return Some("a link or a submodule conflicts".into());
        }
        if !sides.both() {
            return Some("one side deleted or renamed a file the other changed".into());
        }
        let Some(text) = text(path) else {
            return Some("a file that is no text conflicts".into());
        };
        if is_script(text.as_bytes()) {
            return Some(RUN.into());
        }
        match hunks(&text) {
            0 => return Some("a conflict has no place in its file".into()),
            n => count += n,
        }
    }
    (count > MOST_HUNKS).then(|| format!("{count} places conflict, more than {MOST_HUNKS}"))
}

/// Whether the agent's merge may stand, Err with the reason when not. `git` is
/// the tree git's own merge wrote, `done` the tree after the run, `files` the
/// paths that conflicted, each with the marked text the run was given, and `text`
/// reads one of them after the run.
///
/// Every other path must be git's merge, mode and bytes. A conflicted one must
/// still be there, an ordinary file of the same mode, with no marker left and
/// nothing changed outside its hunks.
pub fn check(
    git: &BTreeMap<String, String>,
    done: &BTreeMap<String, String>,
    files: &BTreeMap<String, String>,
    text: impl Fn(&str) -> Option<String>,
) -> Result<(), String> {
    let paths: BTreeSet<&String> = git.keys().chain(done.keys()).collect();
    for path in paths.into_iter().filter(|p| !files.contains_key(*p)) {
        if git.get(path) != done.get(path) {
            return Err("a file that did not conflict was changed".into());
        }
    }
    let mode = |e: Option<&String>| e.and_then(|e| e.split(' ').next()).map(str::to_string);
    for (path, marked) in files {
        let after = mode(done.get(path)).ok_or("a file that conflicted is gone")?;
        if mode(git.get(path)) != Some(after) {
            return Err("a file that conflicted changed its kind".into());
        }
        let text = text(path).ok_or("a file that conflicted is no text now")?;
        if holds_marker(&text) {
            return Err("a conflict marker is left".into());
        }
        if !only_hunks_changed(marked, &text) {
            return Err("a line outside the places that conflict was changed".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    fn conflict(hunks: usize) -> String {
        let m = |c: &str, w: &str| format!("{}{w}\n", c.repeat(MARK));
        let one = [
            &m("<", " ours"),
            "a\n",
            &m("|", " base"),
            &m("=", ""),
            "b\n",
            &m(">", " theirs"),
        ]
        .concat();
        format!("top\n{}end\n", one.repeat(hunks))
    }

    fn index(path: &str, mode: &str, stages: &[u8]) -> String {
        stages
            .iter()
            .map(|s| format!("{mode} {ID} {s}\t{path}\0"))
            .collect()
    }

    fn refused(index: &str, text: &str) -> Option<String> {
        refuse(&unmerged(index).unwrap(), |_| Some(text.to_string()))
    }

    #[test]
    fn an_ordinary_conflict_is_taken() {
        for stages in [&[1, 2, 3][..], &[2, 3]] {
            let i = index("src/a b.rs", "100644", stages);
            assert_eq!(refused(&i, &conflict(2)), None);
        }
    }

    #[test]
    fn what_a_person_decides_is_refused() {
        let cases = [
            (".pi/work.json", "100644", &[1, 2, 3][..], "judged by"),
            (
                ".github/workflows/ci.yml",
                "100644",
                &[1, 2, 3],
                "judged by",
            ),
            (
                ".tehas/architecture.toml",
                "100644",
                &[1, 2, 3],
                "judged by",
            ),
            ("docs/AGENTS.md", "100644", &[1, 2, 3], "judged by"),
            ("docs/CHANGELOG.md", "100644", &[1, 2, 3], "the changelog"),
            ("Changes.md", "100644", &[1, 2, 3], "the changelog"),
            ("a/HISTORY.md", "100644", &[1, 2, 3], "the changelog"),
            ("CHANGES", "100644", &[1, 2, 3], "the changelog"),
            ("a/build.rs", "100644", &[1, 2, 3], "a gate runs"),
            ("a/Cargo.toml", "100644", &[1, 2, 3], "a gate runs"),
            ("Cargo.lock", "100644", &[1, 2, 3], "a gate runs"),
            ("ui/package.json", "100644", &[1, 2, 3], "a gate runs"),
            ("package-lock.json", "100644", &[1, 2, 3], "a gate runs"),
            ("makefile", "100644", &[1, 2, 3], "a gate runs"),
            ("rules.mk", "100644", &[1, 2, 3], "a gate runs"),
            ("a/Dockerfile", "100644", &[1, 2, 3], "a gate runs"),
            ("base.Dockerfile", "100644", &[1, 2, 3], "a gate runs"),
            ("Dockerfile.dev", "100644", &[1, 2, 3], "a gate runs"),
            ("test/a_test.sh", "100644", &[1, 2, 3], "a gate runs"),
            ("a/.cargo/config.toml", "100644", &[1, 2, 3], "a gate runs"),
            ("bin/tool", "100755", &[1, 2, 3], "a gate runs"),
            ("a/claude.md", "100644", &[1, 2, 3], "judged by"),
            ("sub/.pi/work.json", "100644", &[1, 2, 3], "judged by"),
            (".GitHub/a", "100644", &[1, 2, 3], "judged by"),
            ("docs/CODEOWNERS", "100644", &[1, 2, 3], "judged by"),
            ("a/SKILL.md", "100644", &[1, 2, 3], "judged by"),
            (".lfsconfig", "100644", &[1, 2, 3], "judged by"),
            ("docs/a.md ", "100644", &[1, 2, 3], "a space at the end"),
            ("a\u{202e}b.rs", "100644", &[1, 2, 3], "a comma"),
            ("a\u{2028}b.rs", "100644", &[1, 2, 3], "a comma"),
            ("a,b.rs", "100644", &[1, 2, 3], "a comma"),
            ("a\nb.rs", "100644", &[1, 2, 3], "a comma"),
            ("lib", "120000", &[1, 2, 3], "a link"),
            ("vendor/x", "160000", &[1, 2, 3], "a link"),
            ("a.rs", "100644", &[1, 2], "deleted or renamed"),
            ("a.rs", "100644", &[1, 3], "deleted or renamed"),
            ("a.rs", "100644", &[1], "deleted or renamed"),
        ];
        for (path, mode, stages, why) in cases {
            let said = refused(&index(path, mode, stages), &conflict(1)).unwrap();
            assert!(said.contains(why), "{path} {stages:?}: {said}");
            // The reason reaches a comment, and a path is the request's text.
            assert!(!said.contains(path), "{said}");
        }
        for path in [
            "uv.lock",
            "poetry.lock",
            "go.sum",
            "go.mod",
            "Gemfile.lock",
            "Gemfile",
            "composer.lock",
            "composer.json",
            "pyproject.toml",
            "yarn.lock",
            "ui/bun.lockb",
            ".githooks/pre-commit",
            "lefthook.yml",
            ".husky/pre-push",
            "vite.config.ts",
            "compose.yml",
            "docker-compose.dev.yaml",
            "requirements.txt",
            "requirements-dev.txt",
            "a/jest.config.mjs",
            ".eslintrc.cjs",
            "units/a.service",
            "units/a.timer",
            "units/a.service.d/b.conf",
            "app/build.gradle",
            "build.gradle.kts",
            "pom.xml",
            "Rakefile",
            "tox.ini",
            "noxfile.py",
            "setup.cfg",
            "Taskfile.yml",
            ".justfile",
            "flake.nix",
            ".mise.toml",
            "a.ps1",
            "a.bat",
            "a.zsh",
        ] {
            let i = index(path, "100644", &[1, 2, 3]);
            assert_eq!(refused(&i, &conflict(1)).as_deref(), Some(RUN), "{path}");
        }
        for path in [
            "src/path.rs",
            "docs/service",
            "src/compose.rs",
            "src/grpc.ts",
            "src/src.ts",
            "src/arc.old.ts",
            "docs/requirements.md",
            "tools/a.py",
            "web/a.js",
            "test/a_tests.rs",
            "src/changes.rs",
            "changelog.d/7.md",
            "docs/build.md",
            "a b.rs",
        ] {
            let i = index(path, "100644", &[1, 2, 3]);
            assert_eq!(refused(&i, &conflict(1)), None, "{path}");
        }
        let one = unmerged(&index("a.bin", "100644", &[1, 2, 3])).unwrap();
        assert!(refuse(&one, |_| None).unwrap().contains("no text"));
        assert!(refuse(&one, |_| Some("x\n".into()))
            .unwrap()
            .contains("no place"));
        let script = format!("#!/bin/sh\n{}", conflict(1));
        assert!(refuse(&one, |_| Some(script.clone()))
            .unwrap()
            .contains("a gate runs"));
        assert!(refuse(&BTreeMap::new(), |_| None).is_some());
    }

    #[test]
    fn the_bounds_count_files_and_places() {
        let many = |n: usize| -> String {
            (0..n)
                .map(|i| index(&format!("f{i}"), "100644", &[1, 2, 3]))
                .collect()
        };
        assert_eq!(refused(&many(MOST_FILES), &conflict(3)), None);
        assert!(refused(&many(MOST_FILES + 1), &conflict(1))
            .unwrap()
            .contains("files conflict"));
        assert!(refused(&many(1), &conflict(MOST_HUNKS + 1))
            .unwrap()
            .contains("places conflict"));
    }

    #[test]
    fn a_shorter_marker_is_the_text_of_the_file() {
        let seven = "<<<<<<< ours\n=======\n>>>>>>> theirs\n";
        assert_eq!(hunks(seven), 0);
        assert_eq!(hunks(&conflict(3)), 3);
        assert!(!marker(&"=".repeat(MARK + 1)));
        assert!(marker(&format!("{}\r", "=".repeat(MARK))));
    }

    #[test]
    fn an_index_or_a_tree_of_another_shape_is_not_read() {
        for bad in ["x\0", "100644 abc 1\ta\0", &format!("100644 {ID} 4\ta\0")] {
            assert_eq!(unmerged(bad), None, "{bad}");
        }
        assert_eq!(entries("100644 blob\ta\0"), None);
        assert_eq!(unmerged("").unwrap().len(), 0);
    }

    /// A path, its mode and its object.
    type File<'a> = (&'a str, &'a str, &'a str);

    fn tree(files: &[File]) -> BTreeMap<String, String> {
        let text: String = files
            .iter()
            .map(|(p, mode, id)| format!("{mode} blob {id}\t{p}\0"))
            .collect();
        entries(&text).unwrap()
    }

    #[test]
    fn only_the_files_that_conflicted_may_differ_from_git_s_own_merge() {
        let files = BTreeMap::from([("a".to_string(), conflict(1))]);
        let git = tree(&[("a", "100644", "1"), ("b", "100644", "2")]);
        let after = |t: &[File], text: Option<&str>| {
            check(&git, &tree(t), &files, |_| text.map(String::from))
        };
        let b = ("b", "100644", "2");
        assert_eq!(
            after(&[("a", "100644", "9"), b], Some("top\nok\nend\n")),
            Ok(())
        );
        let marked = conflict(1);
        let bad: [(&[File], Option<&str>, &str); 7] = [
            (
                &[("a", "100644", "9"), ("b", "100644", "3")],
                Some("top\nok\nend\n"),
                "did not conflict",
            ),
            (
                &[("a", "100644", "9"), ("b", "100755", "2")],
                Some("top\nok\nend\n"),
                "did not conflict",
            ),
            (
                &[("a", "100644", "9")],
                Some("top\nok\nend\n"),
                "did not conflict",
            ),
            (
                &[("a", "100644", "9"), b, ("c", "100644", "4")],
                Some("top\nok\nend\n"),
                "did not conflict",
            ),
            (&[b], Some("top\nok\nend\n"), "is gone"),
            (
                &[("a", "120000", "9"), b],
                Some("top\nok\nend\n"),
                "its kind",
            ),
            (&[("a", "100644", "9"), b], Some(&marked), "marker is left"),
        ];
        for (t, text, why) in bad {
            let said = after(t, text).unwrap_err();
            assert!(said.contains(why), "{t:?}: {said}");
        }
        assert!(after(&[("a", "100644", "9"), b], None).is_err());
    }

    #[test]
    fn a_conflict_told_in_words_alone_is_seen() {
        let word = |kind: &str| format!("1\0a\0{kind}\0{kind} a\n\0");
        let known = [word("Auto-merging"), word("CONFLICT (contents)")].concat();
        assert_eq!(told_elsewhere(""), Some(false));
        assert_eq!(told_elsewhere(&known), Some(false));
        for kind in [
            "CONFLICT (directory rename unclear split)",
            "CONFLICT (file/directory)",
            "one of a later git",
        ] {
            let words = format!("{known}2\0a\0b\0{kind}\0{kind}\n\0");
            assert_eq!(told_elsewhere(&words), Some(true), "{kind}");
        }
        for bad in ["1\0a\0", "x\0a\0b\0c\0", "1\0a\0Auto-merging\0x"] {
            assert_eq!(told_elsewhere(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_change_outside_a_hunk_is_seen() {
        // Two hunks with "mid" between them.
        let one = conflict(1);
        let hunk = one.strip_prefix("top\n").unwrap().strip_suffix("end\n");
        let marked = format!("top\n{0}mid\n{0}end\n", hunk.unwrap());
        assert_eq!(hunks(&marked), 2);
        for good in [
            "top\nx\nmid\ny\nend\n",
            "top\nmid\nend\n",
            "top\nmid\nx\nmid\nend\n",
        ] {
            assert!(only_hunks_changed(&marked, good), "{good}");
        }
        for bad in [
            "Top\nx\nmid\ny\nend\n",
            "new\ntop\nx\nmid\ny\nend\n",
            "top\nx\ny\nend\n",
            "top\nx\nmid \ny\nend\n",
            "top\nx\nnot mid\ny\nend\n",
            "top\nx\nmid\nthe end\n",
            "top\nx\nmid\ny\nend\nnew\n",
            "top\nx\nmid\ny\nend",
            "top\nx\nmid\r\ny\nend\n",
            "top\nend\n",
            "",
        ] {
            assert!(!only_hunks_changed(&marked, bad), "{bad}");
        }
        // Two blank lines between two hunks, as Python asks for them.
        let marked = format!("def a():\n{0}\n\n{0}    return 1\n", hunk.unwrap());
        for good in [
            "def a():\n    return 2\n\n\ndef c():\n    return 1\n",
            "def a():\n\n\n    return 1\n",
            "def a():\n\u{e4}\n\n\n\u{e4}\n    return 1\n",
        ] {
            assert!(only_hunks_changed(&marked, good), "{good}");
        }
        let one_blank = "def a():\n    return 2\n\ndef c():\n    return 1\n";
        assert!(!only_hunks_changed(&marked, one_blank));
        // A long piece that nearly fits at every line, as an attacker sets it.
        let lines = "\n".repeat(400_000);
        let (near, piece) = (format!("{lines}y\n"), format!("{lines}x\n"));
        let marked = format!("top\n{0}{piece}{0}end\n", hunk.unwrap());
        let began = std::time::Instant::now();
        let good = format!("top\n{near}{piece}end\n");
        assert!(only_hunks_changed(&marked, &good));
        assert!(!only_hunks_changed(
            &marked,
            &format!("top\n{near}{near}end\n")
        ));
        assert!(began.elapsed().as_millis() < 1500, "{:?}", began.elapsed());
        // A hunk at each edge of the file has nothing around it.
        assert!(only_hunks_changed(hunk.unwrap(), "x"));
        assert!(!only_hunks_changed("no hunk\n", "no hunk\n"));
        // Markers out of their order are no hunks.
        let odd = format!("{}\n{}", "=".repeat(MARK), conflict(1));
        assert_eq!(hunks(&odd), 0);
        assert!(!only_hunks_changed(&odd, "top\nend\n"));
    }
}
