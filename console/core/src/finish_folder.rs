//! The folder a finish works in, `<name>-<issue>.finish.<pid>` beside the kept
//! workspace, and how one that a killed run left is told from one in use.
//!
//! The number alone does not say that the run still lives, since a number is
//! used again. So the run holds a lock on a file in the folder and hands it down
//! to every git it starts: the lock is free only when the last of them is gone.
//! The run makes its folder in `tehas-cycle`; the cleaner, the poll's sweep and
//! `tehas stop` take away what is left, the container of that run with it.

use crate::left_containers;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Between the name of a workspace and the number of the run's process.
const OF: &str = ".finish.";

/// The program that a finish is.
const PROGRAM: &str = "tehas-cycle";

/// The file in the folder that the run holds.
pub const LOCK: &str = "lock";

/// A run makes its folder, then the lock, then takes it. A folder whose number
/// is a living process's is left alone for this long, so none is taken between.
const YOUNG: Duration = Duration::from_secs(60);

/// The name of the folder of the run `pid` for the workspace `workspace`.
pub fn name(workspace: &str, pid: u32) -> String {
    format!("{workspace}{OF}{pid}")
}

/// The name of the container in which the run `pid` has the workspace of `issue`
/// read. It is made with the run's own number, so what a killed run left is
/// found by its folder.
pub fn container(issue: u64, pid: u32) -> String {
    format!("tehas-finish-{issue}-{pid}")
}

/// How long docker may take to end one container.
const ENDED: Duration = Duration::from_secs(30);

/// A folder that a killed run left. It is held for as long as this value is, so
/// no other takes it as well.
pub struct Left {
    pub issue: u64,
    pub path: PathBuf,
    pid: u32,
    _lock: Option<File>,
}

impl Left {
    /// The name of the container of the run.
    pub fn container(&self) -> String {
        container(self.issue, self.pid)
    }

    /// End the container of the run, asked before its folder goes, since the
    /// folder names it. There is none as a rule: it ends with its run. The folder
    /// goes where docker says after this that the container is gone
    /// ([`crate::sandbox::containers`]). One that is not shown to be of this factory is
    /// left alone ([`crate::left_containers::ours`]).
    pub fn end_container(&self, docker: &str) {
        let works = self.path.parent().unwrap_or(Path::new(""));
        if let Ok(id) = left_containers::ours(docker, &self.container(), self.issue, works) {
            crate::call::run(docker, &["rm".into(), "-f".into(), id], ENDED);
        }
    }
}

/// The folder `dir` of a run gone, for the run itself and for who found it left, once
/// docker says that its container is gone.
pub fn remove(dir: &Path) -> bool {
    flatten(dir);
    std::fs::remove_dir_all(dir).is_ok()
}

/// How many folders deep a run's folder is read before the next is brought up. A
/// path stays shorter than a system call takes, whatever its names.
const DEEP: usize = 8;

/// Bring the folders of `dir` that lie deep in it up to its top, before it is
/// removed: a removal holds a file open for each folder on its way down. A link is
/// moved with its folder and never followed.
pub fn flatten(dir: &Path) {
    let mut todo = vec![(dir.to_path_buf(), 0)];
    let mut names = (0u64..).map(|n| dir.join(format!("flat.{n}")));
    while let Some((at, depth)) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        let is_dir = |e: &std::fs::DirEntry| e.file_type().is_ok_and(|t| t.is_dir());
        let below: Vec<PathBuf> = entries.flatten().filter(is_dir).map(|e| e.path()).collect();
        for path in below {
            if depth < DEEP {
                todo.push((path, depth + 1));
                continue;
            }
            let free = names.find(|n| std::fs::symlink_metadata(n).is_err());
            if let Some(up) = free.filter(|up| std::fs::rename(&path, up).is_ok()) {
                todo.push((up, 1));
            }
        }
    }
}

/// The folders in `works` that a finish of the project `base` left when it was
/// killed: no process of the run is there any more.
pub fn left(works: &Path, base: &str) -> Vec<Left> {
    let Ok(entries) = std::fs::read_dir(works) else {
        return Vec::new();
    };
    let mut found: Vec<Left> = entries
        .flatten()
        .filter_map(|e| {
            let (issue, pid) = run_of(e.file_name().to_str()?, base)?;
            let path = e.path();
            let lock = gone(&path, pid)?;
            Some(Left {
                issue,
                path,
                pid,
                _lock: lock,
            })
        })
        .collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// The process of a finish of `issue` that works now, by its folder in `works`.
pub fn at_work(works: &Path, base: &str, issue: u64) -> Option<u32> {
    let entries = std::fs::read_dir(works).ok()?;
    entries.flatten().find_map(|e| {
        let (of, pid) = run_of(e.file_name().to_str()?, base)?;
        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
        (of == issue && comm.trim() == PROGRAM).then_some(pid)
    })
}

/// The folder of a run for the workspace `workspace` that `path` is or lies in.
pub fn root_of(path: &Path, workspace: &Path) -> Option<PathBuf> {
    let base = workspace.file_name()?.to_str()?;
    let below = path.strip_prefix(workspace.parent()?).ok()?;
    let name = below.components().next()?.as_os_str().to_str()?;
    let pid = name.strip_prefix(base)?.strip_prefix(OF)?;
    let plain = !pid.starts_with(['0', '+']) && pid.parse::<u32>().is_ok();
    plain.then(|| workspace.with_file_name(name))
}

/// The issue and the process number of a run's folder.
fn run_of(name: &str, base: &str) -> Option<(u64, u32)> {
    let (workspace, pid) = workspace_of(name)?;
    let issue = workspace.strip_prefix(base)?.strip_prefix('-')?;
    let issue = (!issue.starts_with(['0', '+'])).then(|| issue.parse().ok());
    Some((issue.flatten()?, pid))
}

/// The name of the workspace that the run of the folder `name` is for, and its process.
pub fn workspace_of(name: &str) -> Option<(&str, u32)> {
    let (workspace, pid) = name.rsplit_once(OF)?;
    let pid = (!pid.starts_with(['0', '+'])).then(|| pid.parse().ok());
    Some((workspace, pid.flatten()?))
}

/// Whether the run of a folder is gone, with the lock it held.
fn gone(path: &Path, pid: u32) -> Option<Option<File>> {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let file = path.join(LOCK);
    let lives = Path::new("/proc").join(pid.to_string()).exists();
    match std::fs::symlink_metadata(&file) {
        Ok(m) if m.is_file() => {
            let young = m
                .modified()
                .is_ok_and(|t| t.elapsed().map_or(true, |age| age < YOUNG));
            if lives && young {
                return None;
            }
            // Taken by the name it has, never made: a folder on its way out
            // gets no new file.
            let held = File::open(&file).ok()?;
            held.try_lock().ok()?;
            Some(Some(held))
        }
        // No run of before this lock had one, and one just begun has none yet.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !(lives && is_finish(pid)) => {
            Some(None)
        }
        _ => None,
    }
}

/// Whether the process `pid` is a program of this name, so not another one that
/// got the number later.
fn is_finish(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).map_or(true, |name| name.trim() == PROGRAM)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use std::process::Command;

    fn names(works: &Path) -> Vec<String> {
        let name = |t: Left| t.path.file_name().unwrap().to_string_lossy().into_owned();
        left(works, "widget").into_iter().map(name).collect()
    }

    /// A number that no process has.
    fn no_process() -> u32 {
        let mut gone = Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        gone.id()
    }

    #[test]
    fn a_folder_with_no_lock_goes_by_its_number() {
        let d = TestDir::new("finish-unlocked");
        let (me, no) = (std::process::id(), no_process());
        // This process lives and is no finish, as one that got the number later.
        for name in [
            format!("widget-7.finish.{no}"),
            format!("widget-8.finish.{me}"),
        ] {
            std::fs::create_dir(d.join(&name)).unwrap();
        }
        let both = names(&d);
        assert_eq!(both.len(), 2, "{both:?}");
        // One just begun, whose lock is made and not taken yet.
        std::fs::write(d.join(format!("widget-8.finish.{me}")).join(LOCK), "").unwrap();
        assert_eq!(names(&d), [format!("widget-7.finish.{no}")]);
    }

    #[test]
    fn a_folder_of_any_depth_is_brought_up_and_no_link_is_followed() {
        let d = TestDir::new("finish-flat");
        let (top, other) = (d.join("top"), d.join("other"));
        std::fs::create_dir_all(other.join("x/y")).unwrap();
        // Two halves, for one name of all of it is longer than a call takes.
        let half: PathBuf = std::iter::repeat_n("a-name-of-ten", 200).collect();
        std::fs::create_dir_all(d.join("low").join(&half)).unwrap();
        std::fs::write(d.join("low").join(&half).join("file"), "").unwrap();
        std::os::unix::fs::symlink(&other, d.join("low").join(&half).join("link")).unwrap();
        std::fs::create_dir_all(top.join(&half)).unwrap();
        std::fs::create_dir(top.join("flat.0")).unwrap();
        std::fs::rename(d.join("low"), top.join(&half).join("low")).unwrap();
        flatten(&top);
        let mut deepest = 0;
        let mut todo = vec![(top.clone(), 0)];
        while let Some((at, depth)) = todo.pop() {
            deepest = deepest.max(depth);
            for e in std::fs::read_dir(at).unwrap().flatten() {
                if e.file_type().unwrap().is_dir() {
                    todo.push((e.path(), depth + 1));
                }
            }
        }
        assert!(deepest <= DEEP + 1, "{deepest}");
        std::fs::remove_dir_all(&top).unwrap();
        assert!(other.join("x/y").is_dir());
    }

    #[test]
    fn nothing_but_a_folder_of_a_run_is_left() {
        let d = TestDir::new("finish-names");
        let no = no_process();
        for name in [
            format!("widget-7.finish.{no}x"),
            format!("widget-07.finish.{no}"),
            format!("widget-x.finish.{no}"),
            format!("gadget-7.finish.{no}"),
            "widget-7.finish.".into(),
            "widget-7".into(),
            "widget-7.before-retry".into(),
        ] {
            std::fs::create_dir(d.join(name)).unwrap();
        }
        std::fs::write(d.join(format!("widget-9.finish.{no}")), "").unwrap();
        let link = d.join(format!("widget-10.finish.{no}"));
        std::os::unix::fs::symlink(d.join("widget-7"), link).unwrap();
        // A lock that is a link is nobody's word.
        let linked = d.join(format!("widget-11.finish.{no}"));
        std::fs::create_dir(&linked).unwrap();
        std::os::unix::fs::symlink("/dev/null", linked.join(LOCK)).unwrap();
        assert_eq!(names(&d), Vec::<String>::new());
    }
}
