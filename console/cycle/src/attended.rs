//! One run of a container that is watched to its end: it ends by itself, at its
//! time, or when the cycle is told to stop, and in every case the container is
//! gone before the answer is given. A container that may still be there could
//! still write what is read next, so that is an error and no end.
//!
//! A cycle that is killed outright cannot remove it. The container has the name
//! of the issue's own cycle for that: the poll's reap, `tehas stop` and the next
//! start of the issue remove what stands under it.

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The wait between two looks at the run.
const LOOK: Duration = Duration::from_millis(100);

/// How long the client may take to end once its container is removed.
const CLIENT: Duration = Duration::from_secs(5);

/// The seconds one removal may take, how often it is asked, and how long in all
/// of a docker that does not answer.
const REMOVAL: &str = "30";
const ASKS: usize = 20;
const SILENT: Duration = Duration::from_secs(45);

pub struct Attended<'a> {
    pub docker: &'a Path,
    pub name: &'a str,
    pub cid_file: &'a Path,
    pub wait: Duration,
    pub stop: &'a AtomicBool,
}

/// How the run ended, its container gone.
#[derive(Debug, PartialEq)]
pub enum End {
    Exit(i32),
    Late,
    Stopped,
}

impl Attended<'_> {
    fn told(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Run docker with `args`, which name the container and its cid file as this
    /// does. Err says what the host could not do.
    pub fn run(&self, args: &[String], log: fs::File) -> Result<End, String> {
        if self.told() {
            return Ok(End::Stopped);
        }
        self.remove(1)?;
        let _ = fs::remove_file(self.cid_file);
        let err = log
            .try_clone()
            .map_err(|e| format!("the log could not be opened: {e}"))?;
        // A group of its own: a stop of the cycle reaches the client through
        // `stop`, after the container.
        let mut client = Command::new(self.docker)
            .args(args)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(err)
            .spawn()
            .map_err(|e| format!("the container could not be started: {e}"))?;
        let end = self.watched(&mut client);
        let gone = self.end(&mut client, &end);
        let _ = fs::remove_file(self.cid_file);
        gone?;
        end
    }

    fn watched(&self, client: &mut Child) -> Result<End, String> {
        let began = Instant::now();
        loop {
            let done = client
                .try_wait()
                .map_err(|e| format!("the container could not be watched: {e}"))?;
            if self.told() {
                return Ok(End::Stopped);
            }
            if let Some(status) = done {
                return Ok(End::Exit(status.code().unwrap_or(-1)));
            }
            if began.elapsed() >= self.wait {
                return Ok(End::Late);
            }
            std::thread::sleep(LOOK);
        }
    }

    /// The container removed and its client ended. A client that was stopped can
    /// have asked for a container that is made after the first removal, so its
    /// absence is asked for twice.
    fn end(&self, client: &mut Child, how: &Result<End, String>) -> Result<(), String> {
        if matches!(how, Ok(End::Exit(_))) {
            return self.remove(1);
        }
        let first = self.remove(1);
        let began = Instant::now();
        while matches!(client.try_wait(), Ok(None)) && began.elapsed() < CLIENT {
            std::thread::sleep(LOOK);
        }
        let _ = client.kill();
        let _ = client.wait();
        first?;
        self.remove(2)
    }

    /// Ask docker to remove the container until it has said `times` times that
    /// there is none.
    fn remove(&self, times: usize) -> Result<(), String> {
        let (mut none, began) = (0, Instant::now());
        for _ in 0..ASKS {
            let out = Command::new("timeout")
                .args(["-k", "5", REMOVAL])
                .arg(self.docker)
                .args(["rm", "-f", self.name])
                .process_group(0)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("docker could not be asked: {e}"))?;
            // One that a signal ended is asked again: a stop of the unit reaches
            // every process of it.
            if began.elapsed() >= SILENT || matches!(out.status.code(), Some(125..=127)) {
                break;
            }
            if matches!(out.status.code(), None | Some(124 | 137 | 143)) {
                continue;
            }
            let said = String::from_utf8_lossy(&out.stderr);
            // Docker names what it removed, and may end with 0 for one that is
            // not there.
            if out.stdout.trim_ascii().is_empty()
                && (out.status.success() || said.contains("No such container"))
            {
                none += 1;
                if none == times {
                    return Ok(());
                }
            }
            std::thread::sleep(LOOK);
        }
        Err("docker did not say that the container is gone".into())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;
    use tehas_core::testdir::TestDir;

    /// A docker that holds one container as the file `up`: `run` makes it, writes
    /// the calls to `calls` and does `body`; `rm` removes it.
    pub(crate) fn docker(dir: &Path, body: &str) -> PathBuf {
        let at = dir.join("docker-stub");
        let here = dir.display();
        let text = format!(
            "#!/bin/sh\ncd '{here}' || exit 9\nprintf '%s\\n' \"$*\" >>calls\ncase \"$1\" in\nrm)\n  [ ! -e stuck ] || exit 1\n  if [ -e up ]; then rm up; echo \"$3\"; else echo 'No such container' >&2; fi ;;\nrun)\n  : >up\n  {body}\nesac\n"
        );
        tehas_core::testing::write_exe(&at, text).unwrap();
        at
    }

    /// The body of a run that ends when its container is removed.
    pub(crate) const LASTS: &str = "while [ -e up ]; do sleep 0.05; done ;;";

    fn ran(dir: &Path, body: &str, wait: u64, stop: &AtomicBool) -> Result<End, String> {
        let docker = docker(dir, body);
        let one = Attended {
            docker: &docker,
            name: "made-up",
            cid_file: &dir.join("cid"),
            wait: Duration::from_millis(wait),
            stop,
        };
        let log = fs::File::create(dir.join("log")).unwrap();
        one.run(&["run".into()], log)
    }

    const LONG: u64 = 20_000;

    #[test]
    fn a_run_ends_with_its_own_status() {
        let d = TestDir::new("attended");
        let no = AtomicBool::new(false);
        assert_eq!(ran(d.path(), "echo said ;;", LONG, &no), Ok(End::Exit(0)));
        assert_eq!(fs::read_to_string(d.join("log")).unwrap(), "said\n");
        assert_eq!(ran(d.path(), "exit 3 ;;", LONG, &no), Ok(End::Exit(3)));
        assert!(!d.join("up").exists());
    }

    #[test]
    fn a_late_run_leaves_no_container() {
        let d = TestDir::new("attended");
        let no = AtomicBool::new(false);
        assert_eq!(ran(d.path(), LASTS, 300, &no), Ok(End::Late));
        assert!(!d.join("up").exists());
    }

    #[test]
    fn a_stop_ends_the_run_and_its_container() {
        let d = TestDir::new("attended");
        let stop = AtomicBool::new(false);
        let end = std::thread::scope(|s| {
            s.spawn(|| {
                let began = Instant::now();
                while !d.join("up").exists() && began.elapsed() < Duration::from_secs(10) {
                    std::thread::sleep(LOOK);
                }
                stop.store(true, Ordering::SeqCst);
            });
            ran(d.path(), LASTS, LONG, &stop)
        });
        assert_eq!(end, Ok(End::Stopped));
        assert!(!d.join("up").exists());
        // Told before it began, it starts nothing.
        fs::remove_file(d.join("calls")).unwrap();
        assert_eq!(ran(d.path(), "true ;;", LONG, &stop), Ok(End::Stopped));
        assert!(!d.join("calls").exists());
    }

    #[test]
    fn a_container_that_may_still_be_there_is_no_end() {
        let d = TestDir::new("attended");
        let no = AtomicBool::new(false);
        let said = ran(d.path(), ": >stuck ;;", LONG, &no).unwrap_err();
        assert!(said.contains("is gone"), "{said}");
    }
}
