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

/// Whether a path is one a cycle is judged by: an agent that resolves a
/// conflict there would write its own rules.
fn gate_file(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or("");
    let name = path.rsplit('/').next().unwrap_or("");
    matches!(
        first,
        ".pi" | ".tehas" | ".github" | ".gitlab-ci.yml" | ".gitmodules"
    ) || matches!(
        name,
        "AGENTS.md" | "CLAUDE.md" | "agents.json" | ".gitattributes"
    )
}

/// Whether a path is a changelog. Two of the thirty conflicts the resolver was
/// measured on ended wrong with nothing to notice it, and both were there: a
/// paragraph lost, an entry left under a version already released.
fn changelog(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or("");
    name.eq_ignore_ascii_case("CHANGELOG.md")
}

/// Whether a path can be named to docker as a mount, and to the agent on a line
/// of its own.
fn nameable(path: &str) -> bool {
    !path
        .chars()
        .any(|c| c.is_control() || matches!(c, ',' | '"'))
}

/// Whether a line is a marker of the resolver's merge.
fn marker(line: &str) -> bool {
    ["<", "|", "=", ">"].iter().any(|c| {
        line.strip_prefix(&c.repeat(MARK))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' ') || rest == "\r")
    })
}

/// The hunks of a conflicted text.
pub fn hunks(text: &str) -> usize {
    let open = "<".repeat(MARK);
    text.lines()
        .filter(|l| marker(l) && l.starts_with(&open))
        .count()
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
        if changelog(path) {
            return Some("the changelog conflicts, and no check would notice a lost entry".into());
        }
        if !nameable(path) {
            return Some(
                "a file with a comma, a quote or a control character in its name conflicts".into(),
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
        match hunks(&text) {
            0 => return Some("a conflict has no place in its file".into()),
            n => count += n,
        }
    }
    (count > MOST_HUNKS).then(|| format!("{count} places conflict, more than {MOST_HUNKS}"))
}

/// Whether the agent's merge may stand, Err with the reason when not. `git` is
/// the tree git's own merge wrote, `done` the tree after the run, `files` the
/// paths that conflicted, and `text` reads one of them after the run.
///
/// Every other path must be git's merge, mode and bytes. A conflicted one must
/// still be there, an ordinary file of the same mode, with no marker left.
pub fn check(
    git: &BTreeMap<String, String>,
    done: &BTreeMap<String, String>,
    files: &BTreeSet<String>,
    text: impl Fn(&str) -> Option<String>,
) -> Result<(), String> {
    let paths: BTreeSet<&String> = git.keys().chain(done.keys()).collect();
    for path in paths.into_iter().filter(|p| !files.contains(*p)) {
        if git.get(path) != done.get(path) {
            return Err("a file that did not conflict was changed".into());
        }
    }
    let mode = |e: Option<&String>| e.and_then(|e| e.split(' ').next()).map(str::to_string);
    for path in files {
        let after = mode(done.get(path)).ok_or("a file that conflicted is gone")?;
        if mode(git.get(path)) != Some(after) {
            return Err("a file that conflicted changed its kind".into());
        }
        let text = text(path).ok_or("a file that conflicted is no text now")?;
        if text.lines().any(marker) {
            return Err("a conflict marker is left".into());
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
        let one = unmerged(&index("a.bin", "100644", &[1, 2, 3])).unwrap();
        assert!(refuse(&one, |_| None).unwrap().contains("no text"));
        assert!(refuse(&one, |_| Some("x\n".into()))
            .unwrap()
            .contains("no place"));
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
        let files = BTreeSet::from(["a".to_string()]);
        let git = tree(&[("a", "100644", "1"), ("b", "100644", "2")]);
        let after = |t: &[File], text: Option<&str>| {
            check(&git, &tree(t), &files, |_| text.map(String::from))
        };
        let b = ("b", "100644", "2");
        assert_eq!(after(&[("a", "100644", "9"), b], Some("ok\n")), Ok(()));
        let marked = conflict(1);
        let bad: [(&[File], Option<&str>, &str); 7] = [
            (
                &[("a", "100644", "9"), ("b", "100644", "3")],
                Some("ok"),
                "did not conflict",
            ),
            (
                &[("a", "100644", "9"), ("b", "100755", "2")],
                Some("ok"),
                "did not conflict",
            ),
            (&[("a", "100644", "9")], Some("ok"), "did not conflict"),
            (
                &[("a", "100644", "9"), b, ("c", "100644", "4")],
                Some("ok"),
                "did not conflict",
            ),
            (&[b], Some("ok"), "is gone"),
            (&[("a", "120000", "9"), b], Some("ok"), "its kind"),
            (&[("a", "100644", "9"), b], Some(&marked), "marker is left"),
        ];
        for (t, text, why) in bad {
            let said = after(t, text).unwrap_err();
            assert!(said.contains(why), "{t:?}: {said}");
        }
        assert!(after(&[("a", "100644", "9"), b], None).is_err());
    }
}
