//! The product's history, in memory: a line of commits, each with its whole
//! tree, and the narrow view's left-out paths, gone at every commit. A
//! commit's sha and a blob's are made from their contents, so the same
//! arranging gives the same answers.

use std::collections::{BTreeMap, BTreeSet};

use super::{missing, Fake};
use crate::bindings::tehas::plugin::git::{Change, ChangeKind, Commit, ObjectKind, TreeEntry};
use crate::bindings::tehas::plugin::types::Error;
use crate::grant::{refused, RepoPath, Rev, Sha};
use crate::port::Git;

/// The branch the fake's history is on.
const DEFAULT_BRANCH: &str = "main";

/// A commit a test adds (`fake.commit`).
#[derive(Clone, Debug, PartialEq)]
pub struct CommitSpec {
    pub subject: String,
    pub author: String,
    /// Seconds since the Unix epoch.
    pub time: f64,
    pub changes: Vec<FileChange>,
}

/// A change to one file in a commit: its new bytes, or none to remove it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileChange {
    pub path: String,
    pub data: Option<Vec<u8>>,
}

#[derive(Debug, Default)]
pub(super) struct History {
    commits: Vec<Stored>,
    left_out: Vec<Vec<String>>,
    changes: Vec<Change>,
}

#[derive(Debug)]
struct Stored {
    sha: String,
    subject: String,
    author: String,
    time: f64,
    paths: Vec<String>,
    tree: BTreeMap<String, Vec<u8>>,
}

impl History {
    /// Whether the narrow view leaves out this path of the product.
    pub(super) fn left_out(&self, parts: &[String]) -> bool {
        self.left_out.iter().any(|out| parts.starts_with(out))
    }

    fn shown(&self, path: &str) -> bool {
        let parts: Vec<String> = path.split('/').map(str::to_string).collect();
        !self.left_out(&parts)
    }

    fn head(&self) -> Result<usize, Error> {
        self.commits
            .len()
            .checked_sub(1)
            .ok_or_else(|| missing("the history has no commits"))
    }

    /// A revision's commit: `HEAD`, the default branch or a sha of at
    /// least four digits, then `~<n>` and `^` steps back along the line.
    fn resolve(&self, rev: &Rev) -> Result<usize, Error> {
        let text = rev.as_str();
        let none = || missing(format!("no commit {text}"));
        let split = text.find(['~', '^']).unwrap_or(text.len());
        let (base, mut steps) = text.split_at(split);
        let mut at = match base {
            "HEAD" | DEFAULT_BRANCH => self.head()?,
            sha if sha.len() >= 4 => {
                let mut found = self
                    .commits
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.sha.starts_with(sha));
                match (found.next(), found.next()) {
                    (Some((n, _)), None) => n,
                    _ => return Err(none()),
                }
            }
            _ => return Err(none()),
        };
        while !steps.is_empty() {
            let (back, rest) = if let Some(rest) = steps.strip_prefix('^') {
                (1, rest)
            } else {
                let rest = &steps[1..];
                let digits = rest
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(rest.len());
                let n = if digits == 0 {
                    1
                } else {
                    rest[..digits].parse().map_err(|_| none())?
                };
                (n, &rest[digits..])
            };
            at = at.checked_sub(back).ok_or_else(none)?;
            steps = rest;
        }
        Ok(at)
    }

    /// A commit's tree, in the narrow view.
    fn tree(&self, at: usize) -> BTreeMap<&str, &[u8]> {
        self.commits[at]
            .tree
            .iter()
            .filter(|(p, _)| self.shown(p))
            .map(|(p, d)| (p.as_str(), d.as_slice()))
            .collect()
    }

    fn view(&self, path: &RepoPath) -> Result<(), Error> {
        if self.left_out(path.as_rel().parts()) {
            Err(refused(format!("{} is left out", path.as_rel().joined())))
        } else {
            Ok(())
        }
    }
}

impl Fake {
    /// Adds a commit on top of the history and makes it the head
    /// (`fake.commit`). The product's files follow the head. Answers its
    /// sha.
    pub fn commit(&mut self, spec: CommitSpec) -> Result<String, Error> {
        let mut tree = self
            .history
            .commits
            .last()
            .map(|c| c.tree.clone())
            .unwrap_or_default();
        let parent = self.history.commits.last().map(|c| c.sha.clone());
        let mut hashed: Vec<Vec<u8>> = vec![
            b"commit".to_vec(),
            parent.unwrap_or_default().into_bytes(),
            spec.subject.clone().into_bytes(),
            spec.author.clone().into_bytes(),
            spec.time.to_bits().to_le_bytes().to_vec(),
        ];
        let mut paths = Vec::new();
        for change in spec.changes {
            let path = RepoPath::parse(&change.path)?;
            if path.as_rel().parts().is_empty() {
                return Err(refused("a change names no file"));
            }
            let path = path.as_rel().joined();
            let product = format!("/product/{path}");
            hashed.push(path.clone().into_bytes());
            match change.data {
                Some(data) => {
                    hashed.push(data.clone());
                    self.files.insert(product, data.clone());
                    tree.insert(path.clone(), data);
                }
                None => {
                    self.files.remove(&product);
                    tree.remove(&path);
                }
            }
            paths.push(path);
        }
        let sha = hex40(&hashed);
        self.history.commits.push(Stored {
            sha: sha.clone(),
            subject: spec.subject,
            author: spec.author,
            time: spec.time,
            paths,
            tree,
        });
        Ok(sha)
    }

    /// Leaves a path of the product out of the narrow view at every commit
    /// (`fake.leave-out`), as a secret file is left out.
    pub fn leave_out(&mut self, path: &str) -> Result<(), Error> {
        let path = RepoPath::parse(path)?;
        if path.as_rel().parts().is_empty() {
            return Err(refused("the product's root cannot be left out"));
        }
        self.history.left_out.push(path.as_rel().parts().to_vec());
        Ok(())
    }

    /// A change of the clone against its head, for `git.status`.
    pub fn changed(&mut self, path: &str, kind: ChangeKind) -> Result<(), Error> {
        let path = RepoPath::parse(path)?;
        self.history.changes.push(Change {
            path: path.as_rel().joined(),
            kind,
        });
        Ok(())
    }
}

impl Git for Fake {
    fn head(&mut self) -> Result<String, Error> {
        self.failing("git.head")?;
        let at = self.history.head()?;
        Ok(self.history.commits[at].sha.clone())
    }

    fn default_branch(&mut self) -> Result<String, Error> {
        self.failing("git.default-branch")?;
        Ok(DEFAULT_BRANCH.to_string())
    }

    fn diff(&mut self, base: &Rev, head: &Rev) -> Result<String, Error> {
        self.failing("git.diff")?;
        let h = &self.history;
        let (old, new) = (h.tree(h.resolve(base)?), h.tree(h.resolve(head)?));
        let paths: BTreeSet<&str> = old.keys().chain(new.keys()).copied().collect();
        let mut out = String::new();
        for path in paths {
            let (a, b) = (old.get(path), new.get(path));
            if a != b {
                out.push_str(&file_diff(path, a.copied(), b.copied()));
            }
        }
        Ok(out)
    }

    fn show(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<u8>, Error> {
        self.failing("git.show")?;
        let at = self.history.resolve(rev)?;
        self.history.view(path)?;
        let file = path.as_rel().joined();
        match self.history.commits[at].tree.get(&file) {
            Some(data) => Ok(data.clone()),
            None => Err(missing(format!("no file {file} at {}", rev.as_str()))),
        }
    }

    fn tree(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<TreeEntry>, Error> {
        self.failing("git.tree")?;
        let at = self.history.resolve(rev)?;
        self.history.view(path)?;
        let tree = self.history.tree(at);
        let dir = path.as_rel().joined();
        if tree.contains_key(dir.as_str()) {
            return Err(refused(format!("{dir} is not a directory")));
        }
        let below = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut entries: BTreeMap<String, TreeEntry> = BTreeMap::new();
        for (file, data) in &tree {
            let Some(rest) = file.strip_prefix(&below) else {
                continue;
            };
            let entry = match rest.split_once('/') {
                None => TreeEntry {
                    path: file.to_string(),
                    kind: ObjectKind::Blob,
                    sha: blob_sha(data),
                },
                Some((sub, _)) => {
                    let sub = format!("{below}{sub}");
                    let listing: Vec<Vec<u8>> = tree
                        .iter()
                        .filter(|(p, _)| p.starts_with(&format!("{sub}/")))
                        .map(|(p, d)| [p.as_bytes(), d].concat())
                        .collect();
                    TreeEntry {
                        sha: hex40(&[&[b"tree".to_vec()], &listing[..]].concat()),
                        path: sub,
                        kind: ObjectKind::Tree,
                    }
                }
            };
            entries.insert(entry.path.clone(), entry);
        }
        if entries.is_empty() && !dir.is_empty() {
            return Err(missing(format!("no directory {dir} at {}", rev.as_str())));
        }
        Ok(entries.into_values().collect())
    }

    fn blob(&mut self, sha: &Sha) -> Result<Vec<u8>, Error> {
        self.failing("git.blob")?;
        let h = &self.history;
        (0..h.commits.len())
            .flat_map(|at| h.tree(at).into_values())
            .find(|data| blob_sha(data) == sha.as_str())
            .map(<[u8]>::to_vec)
            .ok_or_else(|| missing(format!("no blob {}", sha.as_str())))
    }

    fn is_ancestor(&mut self, ancestor: &Rev, rev: &Rev) -> Result<bool, Error> {
        self.failing("git.is-ancestor")?;
        Ok(self.history.resolve(ancestor)? <= self.history.resolve(rev)?)
    }

    fn status(&mut self) -> Result<Vec<Change>, Error> {
        self.failing("git.status")?;
        let h = &self.history;
        Ok(h.changes
            .iter()
            .filter(|c| h.shown(&c.path))
            .cloned()
            .collect())
    }

    fn log(&mut self, rev: &Rev, path: Option<&RepoPath>, max: u32) -> Result<Vec<Commit>, Error> {
        self.failing("git.log")?;
        let h = &self.history;
        let at = h.resolve(rev)?;
        if let Some(path) = path {
            h.view(path)?;
        }
        let touches = |p: &str| match path {
            None => true,
            Some(path) => {
                let parts: Vec<String> = p.split('/').map(str::to_string).collect();
                parts.starts_with(path.as_rel().parts())
            }
        };
        Ok(h.commits[..=at]
            .iter()
            .rev()
            .map(|c| Commit {
                sha: c.sha.clone(),
                subject: c.subject.clone(),
                author: c.author.clone(),
                time: c.time,
                paths: c.paths.iter().filter(|p| h.shown(p)).cloned().collect(),
            })
            .filter(|c| path.is_none() || c.paths.iter().any(|p| touches(p)))
            .take(max as usize)
            .collect())
    }

    fn files(&mut self, rev: &Rev) -> Result<Vec<String>, Error> {
        self.failing("git.files")?;
        let at = self.history.resolve(rev)?;
        Ok(self
            .history
            .tree(at)
            .into_keys()
            .map(str::to_string)
            .collect())
    }
}

/// One file's change as a unified diff, the whole file one hunk.
fn file_diff(path: &str, old: Option<&[u8]>, new: Option<&[u8]>) -> String {
    let lines = |data: Option<&[u8]>| -> Vec<String> {
        data.map(|d| {
            String::from_utf8_lossy(d)
                .lines()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
    };
    let (a, b) = (lines(old), lines(new));
    let side = |data: Option<&[u8]>, prefix: &str| match data {
        Some(_) => format!("{prefix}/{path}"),
        None => "/dev/null".to_string(),
    };
    let range = |n: usize| {
        if n == 0 {
            "0,0".to_string()
        } else {
            format!("1,{n}")
        }
    };
    let mut out = format!(
        "diff --git a/{path} b/{path}\n--- {}\n+++ {}\n@@ -{} +{} @@\n",
        side(old, "a"),
        side(new, "b"),
        range(a.len()),
        range(b.len())
    );
    for line in &a {
        out.push_str(&format!("-{line}\n"));
    }
    for line in &b {
        out.push_str(&format!("+{line}\n"));
    }
    out
}

fn blob_sha(data: &[u8]) -> String {
    hex40(&[b"blob".to_vec(), data.to_vec()])
}

/// Forty hex digits made from the parts: three FNV-1a sums, so the same
/// parts always give the same name. A name, not a checksum.
fn hex40(parts: &[Vec<u8>]) -> String {
    let mut out = String::new();
    for seed in 0u64..3 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ seed;
        for part in parts {
            for &b in part.iter().chain(&[0xff]) {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
        out.push_str(&format!("{h:016x}"));
    }
    out.truncate(40);
    out
}
