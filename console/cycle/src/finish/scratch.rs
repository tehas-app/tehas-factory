//! The folder one run works in, made and held: see [`tehas_core::finish_folder`],
//! which also finds the ones that killed runs left.

use crate::lock;
use std::fs::File;
use std::path::PathBuf;
use std::time::Duration;
use tehas_core::finish_folder::{name, LOCK};

/// Where one run's scratch lives: beside the kept workspace, so the tree of the
/// run and the repository it is a worktree of are on one filesystem, and under
/// names of the issue's own that no other program writes.
pub struct Scratch {
    parent: PathBuf,
    name: String,
}

/// A folder of a run and the lock that says somebody works in it.
pub struct Taken {
    pub path: PathBuf,
    _lock: Option<File>,
}

impl Scratch {
    /// `<parent>/<name>` is the work directory and `<name>` the issue's own
    /// prefix: `<name>.finish.<pid>` is the run's tree. The process number
    /// keeps two runs of one issue out of one another's tree.
    pub fn new(parent: PathBuf, name: String) -> Scratch {
        Scratch { parent, name }
    }

    /// The run's own directory, made now: a run has a tree before it has used
    /// one, and a tree it cannot make is a refusal and not a push.
    pub fn dir(&self) -> Result<Taken, String> {
        std::fs::create_dir_all(&self.parent)
            .map_err(|e| format!("{}: {e}", self.parent.display()))?;
        let path = self.parent.join(name(&self.name, std::process::id()));
        std::fs::create_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let held = lock::take(&path.join(LOCK), Duration::ZERO)?
            .ok_or_else(|| format!("{} is held by another run", path.display()))?;
        lock::hand_down(&held)?;
        Ok(Taken {
            path,
            _lock: Some(held),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use tehas_core::testdir::TestDir;

    fn left(works: &Path) -> Vec<String> {
        tehas_core::finish_folder::left(works, "widget")
            .into_iter()
            .map(|t| t.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    /// As old as a folder is whose number may be another process's by now.
    fn age(file: &Path) {
        let old = std::time::SystemTime::now() - Duration::from_secs(120);
        let file = File::options().append(true).open(file).unwrap();
        file.set_modified(old).unwrap();
    }

    #[test]
    fn a_folder_is_left_when_the_last_process_that_works_in_it_is_gone() {
        let d = TestDir::new("finish-left");
        let taken = Scratch::new(d.to_path_buf(), "widget-7".into())
            .dir()
            .unwrap();
        let name = format!("widget-7.finish.{}", std::process::id());
        age(&taken.path.join(LOCK));
        assert_eq!(left(&d), Vec::<String>::new());
        // A program the run started works on when the run itself is gone.
        let mut works_on = Command::new("sleep")
            .arg("60")
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        drop(taken);
        assert_eq!(left(&d), Vec::<String>::new());
        works_on.kill().unwrap();
        works_on.wait().unwrap();
        // The number is this process's, which holds the folder no more: a number
        // used again. A program of another test may hold the lock for a moment.
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while left(&d).is_empty() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(left(&d), [name]);
    }
}
