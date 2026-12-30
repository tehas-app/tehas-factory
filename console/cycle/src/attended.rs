//! One run of a container that is watched to its end: it ends by itself, at its
//! time, or when the cycle is told to stop, and in every case the container is
//! gone before the answer is given. A container that may still be there could
//! still write what is read next, so that is an error and no end.
//!
//! A cycle that is killed outright cannot remove it. The container has the name
//! of the issue's own cycle for that: the poll's reap, `tehas stop` and the next
//! start of the issue remove what stands under it.

use std::fs;
use std::io::{BufReader, PipeReader, PipeWriter, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tehas_core::call;

/// The wait between two looks at the run.
const LOOK: Duration = Duration::from_millis(100);

/// How long the client may take to end once its container is removed.
const CLIENT: Duration = Duration::from_secs(5);

/// How long what the run said may take to be written once its client is gone.
const LOG: Duration = Duration::from_secs(10);

/// The most of what the run says that is kept, in bytes.
const MOST_LOG: u64 = 4 << 20;

/// The seconds one removal may take, how often it is asked, and how long in all
/// of a docker that does not answer.
const REMOVAL: Duration = Duration::from_secs(30);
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

/// One pipe for both streams of the client: its end to read, and two to write.
fn pipe() -> std::io::Result<(PipeReader, PipeWriter, PipeWriter)> {
    let (said, out) = std::io::pipe()?;
    let err = out.try_clone()?;
    Ok((said, out, err))
}

impl Attended<'_> {
    fn told(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Run docker with `args`, which name the container and its cid file as this
    /// does. What it says goes to `log`, masked before it is written. Err says what the host could not do.
    pub fn run(&self, args: &[String], log: fs::File) -> Result<End, String> {
        if self.told() {
            return Ok(End::Stopped);
        }
        self.remove(1)?;
        let _ = fs::remove_file(self.cid_file);
        let (said, out, err) = pipe().map_err(|e| format!("the log could not be opened: {e}"))?;
        // A group of its own: a stop of the cycle reaches the client through
        // `stop`, after the container.
        let mut client = Command::new(self.docker)
            .args(args)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .spawn()
            .map_err(|e| format!("the container could not be started: {e}"))?;
        let (wrote, written) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut said, mut log) = (said, log);
            let mut first = BufReader::new(said.by_ref().take(MOST_LOG));
            let _ = tehas_core::mask::mask_stream(&mut first, &mut log);
            // The rest is read, so the run does not wait on a full pipe.
            if std::io::copy(&mut said, &mut std::io::sink()).is_ok_and(|n| n > 0) {
                let _ = writeln!(log, "\ntehas work: the run said more, which is not kept");
            }
            let _ = wrote.send(());
        });
        let end = self.watched(&mut client);
        let gone = self.end(&mut client, &end);
        let _ = fs::remove_file(self.cid_file);
        let _ = written.recv_timeout(LOG);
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
            let mut cmd = Command::new(self.docker);
            cmd.args(["rm", "-f", self.name]);
            let ran = call::read_grace(cmd, REMOVAL, Duration::from_secs(5));
            if ran.not_started() {
                return Err(format!("docker could not be asked: {}", ran.err));
            }
            // One that a signal ended is asked again: a stop of the unit reaches
            // every process of it.
            if began.elapsed() >= SILENT || matches!(ran.status, Some(125..=127)) {
                break;
            }
            if ran.unread || matches!(ran.status, None | Some(124 | 137 | 143)) {
                continue;
            }
            // Docker names what it removed, and may end with 0 for one that is
            // not there.
            if ran.out.trim().is_empty() && (ran.ok() || ran.err.contains("No such container")) {
                none += 1;
                if none == times {
                    return Ok(());
                }
            } else {
                none = 0;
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
    /// the calls to `calls` and does `body`; `rm` removes it. For each line of a
    /// file `later` the container is made once more, after docker has said that
    /// there is none.
    pub(crate) fn docker(dir: &Path, body: &str) -> PathBuf {
        let at = dir.join("docker-stub");
        let here = dir.display();
        let text = format!(
            "#!/bin/sh\ncd '{here}' || exit 9\nprintf '%s\\n' \"$*\" >>calls\ncase \"$1\" in\nrm)\n  [ ! -e stuck ] || exit 1\n  if [ -e up ]; then rm up; echo \"$3\"; else echo 'No such container' >&2; if [ -s later ]; then sed -i 1d later; : >up; fi; fi ;;\nrun)\n  : >up\n  {body}\nesac\n"
        );
        tehas_core::testing::write_exe(&at, text).unwrap();
        at
    }

    /// The body of a run that ends when its container is removed. Nobody removes
    /// it once the test itself was killed, so it ends after a minute too, which
    /// is longer than any test waits.
    pub(crate) const LASTS: &str =
        "n=0; while [ -e up ] && [ $n -lt 1200 ]; do n=$((n + 1)); sleep 0.05; done ;;";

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

    /// The stub alone, with a sleep that takes no time.
    #[test]
    fn a_run_whose_test_was_killed_ends_by_itself() {
        let d = TestDir::new("attended");
        let docker = docker(d.path(), &format!("sleep() {{ :; }}; {LASTS}"));
        let ended = Command::new("timeout")
            .arg("20")
            .arg(docker)
            .arg("run")
            .status()
            .unwrap();
        assert!(ended.success(), "{ended}");
        assert!(d.join("up").exists());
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

    /// What each answer to a removal comes to, and how often docker was asked: the
    /// second answer is always that there is no such container.
    #[test]
    fn a_removal_believes_what_docker_said_itself() {
        const NONE: &str = "echo 'No such container' >&2; exit 1";
        for (first, gone, asked) in [
            (NONE, true, 1),
            ("exit 0", true, 1),
            // One that was ended by a signal is asked again, whatever it had said.
            ("echo 'No such container' >&2; exit 143", true, 2),
            ("echo made-up", true, 2),
            // Docker cannot be asked: once is enough.
            ("exit 125", false, 1),
            ("exit 127", false, 1),
        ] {
            let d = TestDir::new("attended-removal");
            let docker = d.join("docker-stub");
            let here = d.path().display();
            let text = format!(
                "#!/bin/sh\ncd '{here}' || exit 9\necho x >>calls\n[ \"$(wc -l <calls)\" = 1 ] || {{ {NONE}; }}\n{first}\n"
            );
            tehas_core::testing::write_exe(&docker, text).unwrap();
            let one = Attended {
                docker: &docker,
                name: "made-up",
                cid_file: &d.join("cid"),
                wait: LOOK,
                stop: &AtomicBool::new(false),
            };
            assert_eq!(one.remove(1).is_ok(), gone, "{first}");
            let calls = fs::read_to_string(d.join("calls")).unwrap();
            assert_eq!(calls.lines().count(), asked, "{first}");
        }
    }

    #[test]
    fn a_container_made_after_docker_said_there_is_none_is_removed() {
        let d = TestDir::new("attended");
        let no = AtomicBool::new(false);
        // The client of a late run asks for one more as it goes.
        let body = LASTS.replace(" ;;", "; printf 'a\\nb\\n' >later ;;");
        assert_eq!(ran(d.path(), &body, 300, &no), Ok(End::Late));
        assert_eq!(fs::read_to_string(d.join("later")).unwrap(), "");
        assert!(!d.join("up").exists());
    }

    #[test]
    fn a_cid_file_left_by_another_cycle_goes_before_the_run() {
        let d = TestDir::new("attended");
        fs::write(d.join("cid"), "c0ffee\n").unwrap();
        // Docker refuses a cid file that is there, and writes its own.
        let body = "[ ! -e cid ] || exit 125; echo new >cid ;;";
        let no = AtomicBool::new(false);
        assert_eq!(ran(d.path(), body, LONG, &no), Ok(End::Exit(0)));
        assert!(!d.join("cid").exists());
    }

    #[test]
    fn what_the_run_said_is_masked_in_the_log() {
        let secret = "made-up-secret-of-the-log-01";
        let name = "attended::tests::what_the_run_said_is_masked_in_the_log";
        if !crate::testenv::has_secret(name, secret) {
            return;
        }
        let d = TestDir::new("attended");
        let body = format!("echo 'it is {secret} here'; echo 'and {secret}' >&2 ;;");
        let no = AtomicBool::new(false);
        assert_eq!(ran(d.path(), &body, LONG, &no), Ok(End::Exit(0)));
        let log = fs::read_to_string(d.join("log")).unwrap();
        assert!(log.contains("it is ") && log.contains("and "), "{log}");
        assert!(!log.contains(secret), "{log}");
    }

    #[test]
    fn what_the_run_says_is_kept_up_to_a_bound() {
        let d = TestDir::new("attended");
        let no = AtomicBool::new(false);
        let body = format!("yes made-up | head -c {} ;;", 3 * MOST_LOG);
        assert_eq!(ran(d.path(), &body, LONG, &no), Ok(End::Exit(0)));
        let size = fs::metadata(d.join("log")).unwrap().len();
        assert!((MOST_LOG / 2..MOST_LOG + 100).contains(&size), "{size}");
    }
}
