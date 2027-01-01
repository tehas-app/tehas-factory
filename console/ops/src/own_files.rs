//! What a folder with the name of build output is. It goes only when it is known to be
//! build output, and each doubt keeps it: [`OwnFiles::known`] alone makes a
//! [`BuildOutput`], and nothing removes a folder as one but that value. In this file a
//! look that failed is an error with its reason and never "nothing there"
//! (`console/tests/own_files_law.rs`).
//!
//! An agent has worked in the tree, so git is not started in its repository, whose
//! settings can name programs. It stands in an empty one made for the question, and
//! reads two things of the tree as data: its index, and its `.gitignore` files. The agent
//! can have written both, so the host's own checkout is asked as well which files the
//! commits had that this tree started from: what either of them tracks is the project's.
//! git is asked twice, for silence proves nothing: which files are the project's own, and
//! by name which folders are ignored.

use std::collections::HashMap;
use std::fs::{self, DirBuilder, FileType};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tehas_core::call;
use tehas_core::file::read_regular;
use tehas_core::git_call::{self, At};
use tehas_core::issue_folders::Right;
use tehas_core::started_from;
use tehas_core::sum::sha1_hex;

/// How long git may take for one answer.
const BOUND: Duration = Duration::from_secs(70);

/// The most that is read of an index.
const INDEX_MOST: u64 = 1 << 29;

/// A folder that is known to be build output.
#[derive(Debug)]
pub struct BuildOutput(PathBuf);

impl BuildOutput {
    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn remove(&self, right: &Right) -> io::Result<bool> {
        right.remove(&self.0)
    }
}

/// What stands at `path`, no link followed; None when nothing does.
fn kind(path: &Path) -> Result<Option<FileType>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m.file_type())),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(unseen(path, &e)),
    }
}

fn unseen(path: &Path, e: &io::Error) -> String {
    format!("{} cannot be looked at: {e}", path.display())
}

/// What git said to `ask`, name by name. A warning, a late end and an answer that was not
/// read to its end are no answer.
fn names(ask: Command) -> Result<Vec<String>, String> {
    let said = call::read(ask, BOUND);
    if !said.whole() || said.truncated || !said.err.trim().is_empty() {
        let why = said.err.lines().next().unwrap_or("no whole answer");
        return Err(format!("git: {why}"));
    }
    let named = said.out.split('\0').filter(|p| !p.is_empty());
    Ok(named.map(str::to_string).collect())
}

/// The files that the commits had which `tree`, one of `issue`, started from, as
/// `checkout`, the host's own of the project, has them. `confined` starts git with
/// nothing of the caller's environment.
pub fn at_start(
    home: &Path,
    checkout: &Path,
    issue: u64,
    tree: &Path,
    confined: impl Fn(&str) -> Command,
) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    for commit in started_from::read(home, issue, tree)? {
        let mut ask = git_call::by(&confined, At::Checkout(checkout));
        ask.env("GIT_NO_LAZY_FETCH", "1");
        ask.args(["--no-replace-objects", "ls-tree", "-r", "-z", "--full-tree"]);
        ask.args(["--name-only", &format!("{commit}^{{commit}}")]);
        let none = format!("{} does not give the files of {commit}", checkout.display());
        let had = names(ask).map_err(|why| format!("{none}: {why}"))?;
        if had.is_empty() {
            return Err(none);
        }
        files.extend(had);
    }
    Ok(files)
}

/// Those of `own` that are not at their place below `root`: gone, or in a folder that is
/// gone or is no plain one, as a link is.
fn missing_of(root: &Path, own: &[String]) -> Result<Vec<String>, String> {
    let mut folders: HashMap<&str, bool> = HashMap::new();
    let mut missing = Vec::new();
    for name in own {
        let mut there = true;
        for (end, _) in name.match_indices('/') {
            let above = &name[..end];
            there = match folders.get(above) {
                Some(there) => *there,
                None => {
                    let plain = kind(&root.join(above))?.filter(FileType::is_dir);
                    folders.insert(above, plain.is_some());
                    plain.is_some()
                }
            };
            if !there {
                break;
            }
        }
        if !there || kind(&root.join(name))?.is_none() {
            missing.push(name.clone());
        }
    }
    Ok(missing)
}

/// What is known of one tree: the files that are the project's own, and the folders that
/// git ignores, both below its root and in the order of their bytes. A repository inside
/// the tree is one entry of its own.
pub struct OwnFiles {
    root: PathBuf,
    own: Vec<String>,
    missing: Vec<String>,
    ignored: Vec<String>,
    mounts: Vec<PathBuf>,
}

impl OwnFiles {
    /// Asked of the tree at `root`, with the files of its `start`. It is `tree`, a tree of
    /// the issue, or a worktree that a cycle made in that one.
    pub fn of(
        root: &Path,
        tree: &Path,
        start: Vec<String>,
        confined: impl Fn(&str) -> Command,
    ) -> Result<OwnFiles, String> {
        if !root.is_absolute() || !kind(root)?.is_some_and(|t| t.is_dir()) {
            return Err("it is no plain folder".into());
        }
        let index = index_of(root, tree)?;
        rules_are_files(root)?;
        let empty = Empty::new().map_err(|e| format!("no folder for the question: {e}"))?;
        let told = |git: &str| {
            let mut cmd = confined(git);
            cmd.env("GIT_INDEX_FILE", &index);
            cmd
        };
        let ask = |which: &[&str]| {
            let mut ask = git_call::by(told, At::Bare(&empty.0));
            // git lists what is below the folder that it is started in.
            ask.current_dir(root).arg("--work-tree").arg(root);
            ask.args(["ls-files", "-z", "--exclude-standard"]);
            ask.args(which);
            names(ask)
        };
        let mut own = ask(&["--cached", "--others"])?;
        for name in &mut own {
            name.truncate(name.trim_end_matches('/').len());
        }
        own.extend(start);
        own.sort_unstable();
        own.dedup();
        let missing = missing_of(root, &own)?;
        let named = ask(&["--others", "--ignored", "--directory"])?;
        let folders = named.iter().filter_map(|p| p.strip_suffix('/'));
        let mut ignored: Vec<String> = folders.map(str::to_string).collect();
        ignored.sort_unstable();
        let mounts = Path::new("/proc/self/mountinfo");
        let mounts = fs::read(mounts).map_err(|e| unseen(mounts, &e))?;
        Ok(OwnFiles {
            root: root.to_path_buf(),
            own,
            missing,
            ignored,
            mounts: mounts_in(&mounts)?,
        })
    }

    /// The first of the project's own that the folder `below` holds, or that holds it, as
    /// a repository inside the tree does.
    fn at(&self, below: &str) -> Option<&str> {
        let inside = format!("{below}/");
        let next = self.own.partition_point(|p| *p < inside);
        let held = self.own.get(next).filter(|p| p.starts_with(&inside));
        held.map(String::as_str).or_else(|| among(&self.own, below))
    }

    /// A file of the project's own that is not at its place and may have come to the folder
    /// `dir`, by its name alone or with folders of its path: `web/src/a.rs` as
    /// `web/target/a.rs` or `web/target/src/a.rs`.
    fn moved_to(&self, dir: &Path) -> Result<Option<&str>, String> {
        for gone in &self.missing {
            let below = gone.match_indices('/').map(|(at, _)| &gone[at + 1..]);
            for part in below.chain([gone.as_str()]) {
                if kind(&dir.join(part))?.is_some() {
                    return Ok(Some(gone));
                }
            }
        }
        Ok(None)
    }

    /// The folder `dir` of the tree as build output: git names it, or one around it, as
    /// ignored, nothing in it is the project's own or may have been moved there, no
    /// repository lies in it or around it, nothing is mounted in it, and all of it could be looked at. Err: why it stays.
    pub fn known(&self, dir: &Path) -> Result<BuildOutput, String> {
        let below = dir.strip_prefix(&self.root).map_err(|e| e.to_string())?;
        if below.as_os_str().is_empty() {
            return Err("it is the tree itself".into());
        }
        // A byte that is no text reads as this character in what git says.
        let name = below.to_str().filter(|name| !name.contains('\u{fffd}'));
        let name = name.ok_or("its name cannot be compared")?;
        if let Some(own) = self.at(name) {
            return Err(format!("git tracks {own} or does not ignore it"));
        }
        if among(&self.ignored, name).is_none() {
            return Err("git does not name it as ignored".into());
        }
        if let Some(moved) = self.moved_to(dir)? {
            return Err(format!(
                "{moved} is not at its place, and one like it is here"
            ));
        }
        for up in below.ancestors().skip(1) {
            let git = self.root.join(up).join(".git");
            if !up.as_os_str().is_empty() && kind(&git)?.is_some() {
                return Err("it lies in a repository of its own".into());
            }
        }
        let real = fs::canonicalize(dir).map_err(|e| unseen(dir, &e))?;
        if let Some(at) = self.mounts.iter().find(|at| at.starts_with(&real)) {
            return Err(format!("something is mounted at {}", at.display()));
        }
        holds_no_repository(dir)?;
        Ok(BuildOutput(dir.to_path_buf()))
    }
}

/// `below`, or the first folder around it, that stands in the sorted `all`.
fn among<'a>(all: &'a [String], below: &str) -> Option<&'a str> {
    let ends = below.match_indices('/').map(|(at, _)| at);
    let mut ends = ends.chain([below.len()]);
    ends.find_map(
        |end| match all.binary_search_by(|p| (**p).cmp(&below[..end])) {
            Ok(at) => Some(all[at].as_str()),
            Err(_) => None,
        },
    )
}

/// Whether all of `dir` can be looked at, no link followed, and holds no repository,
/// neither one with a checkout nor a bare one, and nothing that is no file, folder or link.
fn holds_no_repository(dir: &Path) -> Result<(), String> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut bare = 0;
        for entry in fs::read_dir(&dir).map_err(|e| unseen(&dir, &e))? {
            let entry = entry.map_err(|e| unseen(&dir, &e))?;
            let (path, name) = (entry.path(), entry.file_name());
            let is = entry.file_type().map_err(|e| unseen(&path, &e))?;
            let part = [("HEAD", false), ("objects", true), ("refs", true)];
            bare += usize::from(part.iter().any(|(n, d)| name == *n && is.is_dir() == *d));
            if name == ".git" || bare == part.len() {
                return Err("a repository of its own lies in it".into());
            }
            if name.to_str().is_none() {
                return Err(format!("the name {} is no text", path.display()));
            }
            if is.is_dir() {
                stack.push(path);
            } else if !is.is_file() && !is.is_symlink() {
                return Err(format!("{} is no file and no folder", path.display()));
            }
        }
    }
    Ok(())
}

/// Whether each `.gitignore` of the tree is a file, or a folder, which has no rules: git
/// waits for ever on a pipe, and warns of a link.
fn rules_are_files(root: &Path) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        // One that is shut is shut for git too, which warns where it has to look in.
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let entry = entry.map_err(|e| unseen(&dir, &e))?;
            let (path, name) = (entry.path(), entry.file_name());
            let is = entry.file_type().map_err(|e| unseen(&path, &e))?;
            if name == ".gitignore" && !is.is_file() && !is.is_dir() {
                return Err(format!("{} is no file", path.display()));
            }
            if is.is_dir() && name != ".git" {
                stack.push(path);
            }
        }
    }
    Ok(())
}

/// The folders at which something is mounted, of the text of a `mountinfo`.
fn mounts_in(text: &[u8]) -> Result<Vec<PathBuf>, String> {
    let lines = text.split(|c| *c == b'\n').filter(|l| !l.is_empty());
    let at = |line: &[u8]| {
        let field = line.split(|c| *c == b' ').nth(4)?;
        let mut path = Vec::new();
        let mut rest = field;
        while let Some((first, after)) = rest.split_first() {
            // A blank, a tab, a line end and a backslash stand there as octal digits.
            let code = after.get(..3).filter(|_| *first == b'\\');
            let digits = code.filter(|c| c.iter().all(|d| (b'0'..=b'7').contains(d)));
            let coded = digits.map(|c| c.iter().fold(0u32, |n, d| n * 8 + u32::from(d - b'0')));
            path.push(coded.map_or(*first, |n| n as u8));
            rest = if coded.is_some() { &after[3..] } else { after };
        }
        let path = PathBuf::from(std::ffi::OsString::from_vec(path));
        path.is_absolute().then_some(path)
    };
    let all: Option<Vec<PathBuf>> = lines.map(at).collect();
    all.filter(|all| !all.is_empty())
        .ok_or_else(|| "what is mounted cannot be read".into())
}

/// The index of the tree at `root`, whole: of its own repository, or, for a worktree that
/// a cycle made, of the record that `tree` has of it. A cycle makes its worktrees in its
/// container, so the path that `.git` names is not one of the host. The record is taken
/// by its name, and only where it names this worktree back. No link is followed.
fn index_of(root: &Path, tree: &Path) -> Result<PathBuf, String> {
    let is_dir = |p: &Path| Ok::<_, String>(kind(p)?.is_some_and(|t| t.is_dir()));
    let dotgit = root.join(".git");
    let gitdir = if is_dir(&dotgit)? {
        dotgit
    } else {
        let below = root.strip_prefix(tree).map_err(|e| e.to_string())?;
        let line = first_line(&dotgit)?;
        let named = line
            .strip_prefix(b"gitdir: ")
            .ok_or("its .git names no record")?;
        let named = Path::new(std::ffi::OsStr::from_bytes(named));
        let Some(Component::Normal(name)) = named.components().next_back() else {
            return Err("its .git names no record".into());
        };
        let records = tree.join(".git/worktrees");
        let record = records.join(name);
        if !is_dir(&tree.join(".git"))? || !is_dir(&records)? || !is_dir(&record)? {
            return Err("its record is not in the workspace".into());
        }
        let back = first_line(&record.join("gitdir"))?;
        let back = Path::new(std::ffi::OsStr::from_bytes(&back));
        if below.as_os_str().is_empty() || !back.ends_with(below.join(".git")) {
            return Err("its record is of another worktree".into());
        }
        record
    };
    for entry in fs::read_dir(&gitdir).map_err(|e| unseen(&gitdir, &e))? {
        let name = entry.map_err(|e| unseen(&gitdir, &e))?.file_name();
        if name == "index.lock" {
            return Err("git was cut off while it wrote its index".into());
        }
        if name.as_bytes().starts_with(b"sharedindex.") {
            return Err("its index is split in two files".into());
        }
    }
    let index = gitdir.join("index");
    let read = read_regular(&index, INDEX_MOST);
    let (bytes, _) = read.map_err(|_| "its index cannot be read")?;
    index_is_whole(&bytes)?;
    Ok(index)
}

/// git takes an index that was cut off without a word, and then lacks files that it
/// tracks, so the sum at its end is looked at here.
fn index_is_whole(bytes: &[u8]) -> Result<(), String> {
    let (all, sum) = (bytes.split_last_chunk::<20>()).ok_or("its index is not whole")?;
    if *sum == [0; 20] {
        return Err("its index has no checksum: git's index.skipHash is on".into());
    }
    let sum: String = sum.iter().map(|b| format!("{b:02x}")).collect();
    match sha1_hex(all) == Some(sum) {
        true => Ok(()),
        false => Err("its index is not whole".into()),
    }
}

fn first_line(file: &Path) -> Result<Vec<u8>, String> {
    let read = read_regular(file, 4096);
    let (mut text, _) = read.map_err(|_| format!("{} cannot be read", file.display()))?;
    text.truncate(text.iter().position(|c| *c == b'\n').unwrap_or(text.len()));
    Ok(text)
}

/// An empty repository for one question, gone with the value.
struct Empty(PathBuf);

const EMPTY: &str = "tehas-clean-git.";

impl Empty {
    fn new() -> io::Result<Empty> {
        let made = |p: &Path| DirBuilder::new().mode(0o700).create(p);
        Empty::sweep(&std::env::temp_dir(), rustix::process::geteuid().as_raw());
        let pid = std::process::id();
        let name = |i| Ok(format!("{EMPTY}{pid}.{i}"));
        let empty = Empty(tehas_core::file::fresh(
            &std::env::temp_dir(),
            1000,
            name,
            made,
        )?);
        made(&empty.0.join("objects"))?;
        made(&empty.0.join("refs"))?;
        fs::write(empty.0.join("HEAD"), "ref: refs/heads/none\n")?;
        Ok(empty)
    }

    /// Those of a run that was killed gone from `temp`, where every account can put a name:
    /// what is no plain folder of the account `me` is left alone.
    fn sweep(temp: &Path, me: u32) {
        for entry in fs::read_dir(temp).into_iter().flatten() {
            let Ok(entry) = entry else { continue };
            let name = entry.file_name();
            let pid = name.to_str().and_then(|n| n.strip_prefix(EMPTY));
            let pid = pid.and_then(|rest| rest.split('.').next()?.parse::<u32>().ok());
            let left = pid.is_some_and(|pid| !Path::new(&format!("/proc/{pid}")).exists());
            // No link is followed.
            let ours = |m: fs::Metadata| m.is_dir() && m.uid() == me;
            if left && entry.metadata().is_ok_and(ours) {
                drop(Empty(entry.path()));
            }
        }
    }
}

impl Drop for Empty {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("HEAD"));
        for dir in ["objects", "refs", ""] {
            let _ = fs::remove_dir(self.0.join(dir));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tehas_core::testdir::TestDir;

    /// An index of no files, as git writes one.
    fn index() -> Vec<u8> {
        let head = b"DIRC\0\0\0\x02\0\0\0\0";
        let sum = sha1_hex(head).unwrap();
        let byte = |i: usize| u8::from_str_radix(&sum[i * 2..i * 2 + 2], 16).unwrap();
        head.iter().copied().chain((0..20).map(byte)).collect()
    }

    /// The harm: an agent leads the question to an index outside its tree, or to that of
    /// another worktree.
    #[test]
    fn the_record_of_a_worktree_is_read_behind_no_link_and_names_it_back() {
        let dir = TestDir::new("own-files-record");
        let (tree, records) = (dir.join("widget-7"), dir.join("elsewhere"));
        let root = tree.join("made/one");
        for made in [&root, &tree.join(".git"), &records.join("one")] {
            fs::create_dir_all(made).unwrap();
        }
        // The path of the container, which is none here.
        fs::write(root.join(".git"), "gitdir: /w/.git/worktrees/one\n").unwrap();
        fs::write(records.join("one/index"), index()).unwrap();
        fs::write(records.join("one/gitdir"), "/w/made/one/.git\n").unwrap();
        let link = tree.join(".git/worktrees");
        symlink(&records, &link).unwrap();
        assert!(index_of(&root, &tree).is_err());
        fs::remove_file(&link).unwrap();
        fs::rename(&records, &link).unwrap();
        assert_eq!(index_of(&root, &tree), Ok(link.join("one/index")));
        for back in ["/w/made/two/.git\n", "/w/one/.git\n", ""] {
            fs::write(link.join("one/gitdir"), back).unwrap();
            let why = index_of(&root, &tree).unwrap_err();
            assert_eq!(why, "its record is of another worktree", "{back}");
        }
        fs::write(link.join("one/gitdir"), "/w/made/one/.git\n").unwrap();
        // The same where the tree's own repository is the link.
        fs::rename(tree.join(".git"), dir.join("moved")).unwrap();
        symlink(dir.join("moved"), tree.join(".git")).unwrap();
        assert!(index_of(&root, &tree).is_err());
    }

    /// The harm: a link in the place of the tree leads the question, and then the removal,
    /// to a folder that is not of the issue; and a relative path is of whoever asks.
    #[test]
    fn a_tree_that_is_a_link_or_has_no_whole_path_is_not_asked() {
        let dir = TestDir::new("own-files-root");
        let tree = dir.join("widget-7");
        fs::create_dir_all(tree.join(".git")).unwrap();
        fs::write(tree.join(".git/index"), index()).unwrap();
        let link = dir.join("link");
        symlink(&tree, &link).unwrap();
        for root in [&link, Path::new("."), &dir.join("none")] {
            let no = OwnFiles::of(root, root, Vec::new(), |_| panic!("git was asked"));
            assert_eq!(no.err().as_deref(), Some("it is no plain folder"));
        }
    }

    /// The harm: a place that cannot be looked at is taken for one where nothing is.
    #[test]
    fn what_cannot_be_looked_at_is_not_nothing() {
        let dir = TestDir::new("own-files-kind");
        fs::write(dir.join("file"), "x").unwrap();
        for nothing in ["none", "none/below", "file/below"] {
            assert_eq!(kind(&dir.join(nothing)), Ok(None), "{nothing}");
        }
        let no = kind(&dir.join("n".repeat(300))).unwrap_err();
        assert!(no.contains("cannot be looked at"), "{no}");
    }

    /// The harm: git reads an index that was cut off, ends with 0 and lacks files.
    #[test]
    fn an_index_is_believed_only_whole() {
        let whole = index();
        assert_eq!(index_is_whole(&whole), Ok(()));
        for cut in 0..whole.len() {
            assert!(index_is_whole(&whole[..cut]).is_err(), "{cut}");
        }
        let mut no_sum = whole.clone();
        no_sum[12..].fill(0);
        assert!(index_is_whole(&no_sum).unwrap_err().contains("skipHash"));
        let mut other = whole;
        other[7] = 3;
        assert!(index_is_whole(&other).is_err());
    }

    #[test]
    fn a_folder_with_something_mounted_in_it_stays() {
        let text = b"22 1 8:1 / / rw - ext4 /dev/a rw\n23 22 8:1 /x /w/a\\040b/target/in rw - ext4 /dev/a rw\n";
        let mounts = mounts_in(text).unwrap();
        assert_eq!(mounts, [Path::new("/"), Path::new("/w/a b/target/in")]);
        for bad in [&b""[..], b"22 1 8:1", b"22 1 8:1 / relative rw\n"] {
            assert!(mounts_in(bad).is_err());
        }
        let dir = TestDir::new("own-files-mount");
        let root = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(root.join("target/in")).unwrap();
        let known = |mounts: Vec<PathBuf>| {
            let own = OwnFiles {
                root: root.clone(),
                own: Vec::new(),
                missing: Vec::new(),
                ignored: vec!["target".into()],
                mounts,
            };
            own.known(&root.join("target")).map(|_| ())
        };
        assert_eq!(known(vec!["/".into(), root.join("other")]), Ok(()));
        for at in ["target", "target/in"] {
            assert!(known(vec![root.join(at)]).unwrap_err().contains("mounted"));
        }
    }

    /// The harm: a git that failed without a word, or was cut off, has said "nothing".
    #[test]
    fn an_answer_of_git_counts_only_when_it_is_whole() {
        let git = |script: &str| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            names(cmd)
        };
        let both = vec!["a".to_string(), "b c".to_string()];
        assert_eq!(git("printf 'a\\0b c\\0'"), Ok(both));
        for bad in [
            "printf 'a\\0'; exit 1",
            "printf 'a\\0'; kill -9 $$",
            "printf 'a\\0'; echo 'warning: x' >&2",
        ] {
            assert!(git(bad).is_err(), "{bad}");
        }
    }

    /// A folder with many folders in it is no repository for that.
    #[test]
    fn only_the_three_parts_together_are_a_bare_repository() {
        let dir = TestDir::new("own-files-bare");
        for made in ["debug", "release", "doc", "tmp", "objects", "refs"] {
            fs::create_dir_all(dir.join(made)).unwrap();
        }
        fs::write(dir.join("app"), "x").unwrap();
        symlink("app", dir.join("link")).unwrap();
        assert_eq!(holds_no_repository(dir.path()), Ok(()));
        // A folder by that name is no part of one.
        fs::create_dir(dir.join("HEAD")).unwrap();
        assert_eq!(holds_no_repository(dir.path()), Ok(()));
        fs::remove_dir(dir.join("HEAD")).unwrap();
        fs::write(dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert!(holds_no_repository(dir.path()).is_err());
    }

    /// The harm: git says nothing of a folder, and that is taken for "nothing of the
    /// project's in it".
    #[test]
    fn a_folder_that_git_does_not_name_as_ignored_stays() {
        let dir = TestDir::new("own-files-silent");
        let root = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(root.join("a/target")).unwrap();
        let known = |ignored: &str| {
            let own = OwnFiles {
                root: root.clone(),
                own: Vec::new(),
                missing: Vec::new(),
                ignored: vec![ignored.into()],
                mounts: Vec::new(),
            };
            own.known(&root.join("a/target")).map(|_| ())
        };
        assert_eq!(known("a/target"), Ok(()));
        assert_eq!(known("a"), Ok(()));
        for other in ["target", "a/targe", "a/target/x", "a/target2"] {
            let why = known(other).unwrap_err();
            assert_eq!(why, "git does not name it as ignored", "{other}");
        }
    }

    /// The harm: each question leaves a folder behind, and the cleaner fills the disk.
    #[test]
    fn the_repository_of_a_question_goes_with_it_and_that_of_a_killed_run_with_the_next() {
        // No process has this number.
        let left = std::env::temp_dir().join(format!("{EMPTY}{}.0", u32::MAX));
        fs::create_dir_all(left.join("objects")).unwrap();
        let empty = Empty::new().unwrap();
        assert!(!left.exists());
        let made = empty.0.clone();
        assert!(made.join("HEAD").is_file());
        drop(empty);
        assert!(!made.exists());
    }

    /// The harm: the temp folder is everybody's, and a name put there leads the sweep to
    /// the HEAD of a repository, or to the folder of another account.
    #[test]
    fn the_sweep_takes_away_only_a_plain_folder_of_its_own_account() {
        let dir = TestDir::new("own-files-sweep");
        let (temp, repo) = (dir.join("temp"), dir.join("repo"));
        let me = rustix::process::geteuid().as_raw();
        // No process has these numbers.
        let at = |n: u32| temp.join(format!("{EMPTY}{}.0", u32::MAX - n));
        for made in [&repo, &at(0)] {
            fs::create_dir_all(made).unwrap();
            fs::write(made.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        }
        symlink(&repo, at(1)).unwrap();
        fs::write(at(2), "x").unwrap();
        Empty::sweep(&temp, me + 1);
        assert!(at(0).join("HEAD").is_file(), "another account's");
        Empty::sweep(&temp, me);
        assert!(!at(0).exists());
        assert!(repo.join("HEAD").is_file() && at(1).is_symlink(), "a link");
        assert!(at(2).is_file(), "no folder");
    }
}
