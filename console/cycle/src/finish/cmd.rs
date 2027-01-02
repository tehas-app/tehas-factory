//! The commands of one `finish` run.
//!
//! A run asks git and no other program. A host's git is found once, before
//! anything is asked of it, and every call runs under a bound of its own in time
//! and in memory ([`crate::host_git::by`]): a
//! fetch, a rebase and a push are seconds, and one that has stopped is one
//! that did not happen. What a run once asked of the command line client it
//! asks of its ports; a host refuses a call that names the tool. A case
//! hands the rules a host of its own, so the rules of `finish` are read
//! without a network and without a token.
//!
//! Every call of git is asked of the run's own repository and never of the
//! workspace a cycle's container wrote (see [`super::run`]). The pins of
//! [`PINS`] stay on every call as a second guard.

use super::sender::{Sandbox, Sender};
use crate::host_git::{by, signalled, stays_here, Call, REMOTE, SCRUBBED, STOP_GRACE};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tehas_core::broken_off;
use tehas_core::git_pins::PINS;
use tehas_core::sandbox::DOCKER;
use tehas_core::text::masked;

/// How long one call may take before its process group is signalled.
pub const BOUND: Duration = Duration::from_secs(600);

/// How long docker may take for one question, and to end a container.
const ASKED: Duration = Duration::from_secs(30);

/// How long it may take to end one when the run was stopped, and again to say that
/// it is gone, and then to leave: who stops a run waits [`tehas_core::call::GRACE`] for all of it.
const ENDED: Duration = Duration::from_secs(2);
const LEFT: Duration = Duration::from_secs(1);

/// How often a container is asked to end that docker does not know, and the time
/// between: a call that was ended may have asked for it a moment before.
const ENDS: u32 = 3;
const AGAIN: Duration = Duration::from_millis(250);

/// How long a call that outlived [`BOUND`] gets to leave after TERM.
pub const GRACE: Duration = Duration::from_secs(10);

/// How much of one stream a call may say: what a run reads is a name, a count
/// and a URL. A stream past this is read to its end and dropped.
pub(crate) const KEPT: u64 = 1 << 16;

/// `ETXTBSY`, the kernel's answer to a `posix_spawn` of a file that some process
/// still holds open for writing: a program cannot be execed while a writer of it
/// lives. A run puts one program of its own on disk, the body of the draft, and a
/// case of `finish` stages a stub of `gh`, so the exec of a just-written file is
/// on this command's path.
///
/// The writer is usually not the process that wrote the file. A process forked
/// between the write and the exec holds a copy of every descriptor its parent had
/// then, and one of them can still be the script: the test harness holds the write
/// end of its children's streams this way, which is why a case that stages a
/// program and runs it at once fails now and then and never fails on its own.
///
/// The refusal clears when the last writer closes, so the ask is repeated rather
/// than given back as a call that could not be run. The span is bounded, as
/// everything else of a call is: a program held by a writer that never closes is a
/// hung host, and a run that waited on it would be a step of the poll that stopped
/// reporting.
const BUSY: i32 = 26;
const BUSY_ASKS: u32 = 20;
const BUSY_WAIT: Duration = Duration::from_millis(50);

/// What a command answered: its exit status and what it printed. A status of
/// None is a command that could not be run, did not end in its bound, or was
/// ended by a signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub status: Option<i32>,
    pub out: String,
    pub err: String,
    /// The run's own line of the call, where it has one: it ended it, could not make it, or
    /// got nothing but a process left behind. No word of the program is in it.
    pub ours: Option<String>,
}

impl Done {
    pub fn ok(&self) -> bool {
        self.status == Some(0)
    }

    /// What the run says of a call that it ended at its bound of time.
    pub(super) fn late(&self) -> Option<&str> {
        let line = self.ours.as_deref()?;
        (self.status.is_none() && line.ends_with(LATE)).then_some(line)
    }

    /// What a person is told of the call, and a log: the run's own line of it, or what
    /// [`broken_off::told`] says of the command's words. None where there is nothing to tell.
    pub fn said(&self) -> Option<String> {
        self.first_line()?;
        let all = || broken_off::told(format!("{}\n{}", self.err, self.out).as_bytes());
        Some(self.ours.as_deref().map_or_else(all, masked))
    }

    /// The first line that the command said on either stream, each masked whole before the
    /// line is taken. For a caller that decides by it and shows none of it.
    pub(super) fn first_line(&self) -> Option<String> {
        let (err, out) = (masked(&self.err), masked(&self.out));
        err.lines()
            .chain(out.lines())
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(str::to_string)
    }
}

/// The last words of the line of a call that was ended at its bound of time.
const LATE: &str = " s and was stopped";

/// The first words of a call that was ended because the run has no more room.
pub(super) const GROWN: &str = "the run wrote more than it has room for";

/// The answer to a call that says it reads and does not.
const WRITES: &str = "a call of git that writes was asked as one that reads";

/// What a call says that was not made, or was ended, because the run stops.
const STOPPED: &str = "the finish was stopped";

/// The answer of a call that could not be run at all: nothing to read, and a
/// line that says why.
pub(crate) fn missing(why: &str) -> Done {
    Done {
        status: None,
        out: String::new(),
        err: why.to_string(),
        ours: Some(why.to_string()),
    }
}

/// The programs a run asks, and the way its own scratch goes away. A host's
/// asks git of its own; a case's answers from a repository of its own.
pub trait Host {
    /// Ask `program` with `args`. The run gives only the name `git`; a call
    /// of git is given the pins of [`PINS`] as the first of its `args`,
    /// because they decide what a run does and not only how it is asked.
    /// `dir` is the directory to ask in: the run's repository. `call` says that
    /// it only reads there, or has the limit of the run's folder: past it the
    /// call is ended and says [`GROWN`].
    fn run(&mut self, program: &str, args: &[String], dir: &Path, call: Call) -> Done;

    /// The ids of the running containers that have `workspace` mounted, one a
    /// line, as docker prints them.
    fn holders(&mut self, workspace: &Path) -> Done;

    /// Why this host cannot read a workspace, if it cannot. Asked before the
    /// run makes its folder or asks the code host.
    fn unready(&mut self) -> Option<String>;

    /// The words with which git starts its sending side on `workspace`.
    fn sender(&self, workspace: &Path) -> String;

    /// End what [`Host::sender`] started and a call that failed may have left.
    fn end_sender(&mut self);

    /// Take the run's scratch away, the one thing every path does. It stays where
    /// docker does not say that the run's container is gone: the folder names the
    /// container, and the next sweep ends both.
    fn clean(&mut self, dir: &Path);

    /// The flag that a signal to the run sets. No call is made once it is set.
    fn stop(&self) -> Arc<AtomicBool>;
}

/// The program of a host: git, found once before anything is asked of it. A
/// host that does not find it is refused before the run begins. The code host
/// answers what a run once asked of the command line client through the
/// ports, so the tool is nowhere on a run's path, and a call that names it is
/// the refusal.
#[derive(Debug)]
pub struct Live {
    git: String,
    docker: String,
    sender: Sender,
    stop: Arc<AtomicBool>,
}

impl Live {
    /// The program of the host as it is: `git`, found on the `PATH` value
    /// `path`, as the wiring reads it from the environment, and the container in
    /// which the workspace is read. The tool of the
    /// command line client is looked up nowhere: the ports serve what it
    /// used to answer.
    pub fn on_path(path: &str, reader: Sandbox) -> Result<Live, String> {
        Ok(Live {
            git: found_in(path, "git")?,
            docker: DOCKER.to_string(),
            sender: Sender::Container(reader),
            stop: Arc::default(),
        })
    }

    /// The same host aimed at a program of the caller's own. A case needs it:
    /// the rules of a run are decided from what a program printed, and only the
    /// host a run is really given takes that from the streams of a child.
    #[cfg(test)]
    pub fn aimed_at(git: &Path) -> Live {
        Live {
            git: git.display().to_string(),
            // No container has the workspace of a case.
            docker: "true".to_string(),
            sender: Sender::Plain,
            stop: Arc::default(),
        }
    }

    /// This host for a case: no container has its workspace or reads it, and
    /// the machine's docker is not asked.
    #[cfg(test)]
    pub fn with_no_container(self) -> Live {
        Live {
            docker: "true".to_string(),
            sender: Sender::Plain,
            ..self
        }
    }

    /// This host with `docker` in the place of the machine's.
    #[cfg(test)]
    pub fn with_docker(self, docker: &Path) -> Live {
        Live {
            docker: docker.display().to_string(),
            ..self
        }
    }

    /// How long docker may take over the end of this run.
    fn time_to_end(&self) -> Duration {
        if self.stop.load(Ordering::SeqCst) {
            ENDED
        } else {
            ASKED
        }
    }

    /// One question of docker, or the end of a container, which a stop of the
    /// run does not keep from being asked where `stop` is not the run's.
    fn ask_docker(
        &self,
        args: &[String],
        bound: Duration,
        grace: Duration,
        stop: &AtomicBool,
    ) -> Done {
        let call = Call::Reads(crate::host_git::Read::Refs);
        let docker = plain(&self.docker, args);
        until(
            &self.docker,
            docker,
            Path::new("/"),
            bound,
            grace,
            stop,
            call,
        )
    }
}

impl Host for Live {
    fn run(&mut self, program: &str, args: &[String], dir: &Path, call: Call) -> Done {
        let program = match program {
            // A call that reached the host without the pins was built around
            // `git` outside `asked`, and is refused rather than run: the pins
            // are part of what git is asked, not a courtesy of the host.
            "git" if !asked_of_git(args) => {
                return missing("a call of git was asked without the pins")
            }
            "git" if !call.is_of(args) => return missing(WRITES),
            "git" => {
                let git = || {
                    let mut cmd = by(|program| Command::new(program), &self.git, dir);
                    cmd.args(&args[PINS.len()..]);
                    if !args.iter().any(|a| REMOTE.contains(&&**a)) {
                        stays_here(&mut cmd);
                    }
                    cmd
                };
                return until(&self.git, git, dir, BOUND, GRACE, &self.stop, call);
            }
            // The tool is nowhere on a run's path: a call that names it is
            // the refusal, in the words a found-and-missing lookup has
            // always said. The ports answer what the run really asks.
            "gh" => return missing("gh is not on PATH"),
            "" => return missing("no program was named"),
            other => other,
        };
        let made = plain(program, args);
        until(program, made, dir, BOUND, GRACE, &self.stop, call)
    }

    fn holders(&mut self, workspace: &Path) -> Done {
        self.ask_docker(&who_has(workspace), ASKED, GRACE, &self.stop)
    }

    fn unready(&mut self) -> Option<String> {
        let reader = self.sender.container()?;
        let args = ["image", "inspect", "--format", "{{.Id}}", &reader.image].map(String::from);
        reader.unusable(&self.ask_docker(&args, ASKED, GRACE, &self.stop))
    }

    fn sender(&self, workspace: &Path) -> String {
        self.sender.words(&self.docker, workspace)
    }

    fn end_sender(&mut self) {
        let Some(reader) = self.sender.container() else {
            return;
        };
        let args = ["rm", "-f", &reader.name].map(String::from);
        let last = Instant::now() + self.time_to_end();
        for ask in 1..=ENDS {
            let left = last.saturating_duration_since(Instant::now());
            let done = self.ask_docker(&args, left, LEFT, &AtomicBool::new(false));
            // Docker names the container it took away, and no other.
            if !done.out.trim().is_empty() || ask == ENDS || Instant::now() + AGAIN >= last {
                return;
            }
            std::thread::sleep(AGAIN);
        }
    }

    fn clean(&mut self, dir: &Path) {
        if let Some(reader) = self.sender.container() {
            let there =
                tehas_core::sandbox::containers_within(&self.docker, self.time_to_end(), LEFT);
            if there.is_none_or(|all| all.contains(&reader.name)) {
                return;
            }
        }
        if dir_exists(dir) {
            tehas_core::finish_folder::remove(dir);
        }
    }

    fn stop(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }
}

/// The words that ask docker for the running containers with `workspace` among
/// their mounts. Docker keeps the name it was given, which may lead through a
/// link, so the folder's real name is asked for as well.
pub(super) fn who_has(workspace: &Path) -> Vec<String> {
    let mut args = ["ps", "--quiet", "--no-trunc"].map(String::from).to_vec();
    let real = workspace.canonicalize().ok();
    for named in [Some(workspace), real.as_deref()].into_iter().flatten() {
        args.push("--filter".to_string());
        args.push(format!("volume={}", named.display()));
    }
    args
}

/// The words of a call of git, the pins of [`PINS`] before everything else: one
/// place builds them, so no call of git is asked without them. They
/// are `args` and not the command's environment, because the tree's own config
/// is what they answer, and `args` is what the host hands the program.
pub fn asked(words: Vec<String>) -> Vec<String> {
    let mut all: Vec<String> = PINS.iter().map(|s| s.to_string()).collect();
    all.extend(words);
    all
}

/// Whether a call's words carry the pins: what a host reads to know that what
/// it was given is a call of git it should answer, and what a case reads to see
/// that a run asked with them.
pub fn asked_of_git(args: &[String]) -> bool {
    args.len() >= PINS.len() && args.iter().zip(PINS).all(|(a, pin)| a == pin)
}

/// Whether a path is a directory, a link's own entry and all.
pub fn dir_exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

/// The first directory of the `PATH` value `path` holding `name` as
/// something runnable, as `command -v` answers.
fn found_in(path: &str, name: &str) -> Result<String, String> {
    path.split(':')
        .find_map(|dir| {
            let p = Path::new(dir).join(name);
            tehas_core::file::runnable(&p).then(|| p.display().to_string())
        })
        .ok_or_else(|| format!("{name} is not on PATH"))
}

/// One of a command's streams, read on a thread of its own as it is written.
/// The first [`KEPT`] bytes are kept and the rest is read and dropped, so a child
/// never stops on a full pipe. What was kept is in `text` at any moment, for a
/// stream whose end never comes.
struct Stream {
    text: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    done: std::sync::mpsc::Receiver<()>,
    failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

fn bounded_stream<S: std::io::Read + Send + 'static>(stream: Option<S>) -> Option<Stream> {
    let mut s = stream?;
    let text = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (tx, done) = std::sync::mpsc::channel();
    let kept = std::sync::Arc::clone(&text);
    let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let broke = std::sync::Arc::clone(&failed);
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match s.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let Ok(mut t) = kept.lock() else { break };
                    let room = (KEPT as usize).saturating_sub(t.len());
                    t.extend_from_slice(&buf[..n.min(room)]);
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => {
                    broke.store(true, std::sync::atomic::Ordering::SeqCst);
                    break;
                }
            }
        }
        let _ = tx.send(());
    });
    Some(Stream { text, done, failed })
}

/// What a stream said by `until`. A stream still open then is one a process
/// outside the call's reach holds, and is not waited for: the call has ended.
/// The answer says whether the stream reached its end, and is None when the
/// stream could not be read: that is not an empty answer.
fn taken(s: Option<Stream>, until: Instant) -> Option<(String, bool)> {
    let Some(s) = s else {
        return Some((String::new(), true));
    };
    let left = until.saturating_duration_since(Instant::now());
    let ended = s.done.recv_timeout(left).is_ok();
    if s.failed.load(std::sync::atomic::Ordering::SeqCst) {
        return None;
    }
    let text = s
        .text
        .lock()
        .map(|t| String::from_utf8_lossy(&t).into_owned())
        .ok()?;
    Some((text, ended))
}

/// [`until`] with nothing that stops it.
#[cfg(test)]
pub(super) fn within(
    program: &str,
    args: &[String],
    dir: &Path,
    bound: Duration,
    grace: Duration,
) -> Done {
    let stop = AtomicBool::new(false);
    let call = Call::Reads(crate::host_git::Read::Refs);
    until(
        program,
        plain(program, args),
        dir,
        bound,
        grace,
        &stop,
        call,
    )
}

/// [`within`], for a run that `stop` ends.
#[cfg(test)]
pub(super) fn stoppable(
    program: &str,
    args: &[String],
    dir: &Path,
    bound: Duration,
    stop: &AtomicBool,
) -> Done {
    let call = Call::Reads(crate::host_git::Read::Refs);
    until(program, plain(program, args), dir, bound, bound, stop, call)
}

/// A program that is no git, with its words.
fn plain<'a>(program: &'a str, args: &'a [String]) -> impl Fn() -> Command + 'a {
    move || {
        let mut cmd = Command::new(program);
        cmd.args(args);
        cmd
    }
}

/// The command that `made` makes, asked again while its program is held by a
/// writer: see [`BUSY`]. `program` is its name in the answer.
fn until(
    program: &str,
    made: impl Fn() -> Command,
    dir: &Path,
    bound: Duration,
    grace: Duration,
    stop: &AtomicBool,
    call: Call,
) -> Done {
    let mut asks = 0;
    loop {
        match once(program, made(), dir, bound, grace, stop, call) {
            Ok(done) => return done,
            Err(why) if why.busy && asks < BUSY_ASKS => {
                asks += 1;
                std::thread::sleep(BUSY_WAIT);
            }
            Err(why) => return missing(&format!("{program} could not be run: {}", why.said)),
        }
    }
}

/// Why a program did not begin, in words for a person, and whether a writer holds it.
struct Unrun {
    said: String,
    busy: bool,
}

/// The first words of the program that gives git its memory when it could not
/// start git, and the statuses it ends with then.
const NOT_STARTED: &str = "prlimit: failed to execute ";
const NOT_STARTED_RC: [Option<i32>; 2] = [Some(126), Some(127)];

/// One command in `dir`, its standard input closed, both streams read as they
/// are written, and its process group ended when it outlives `bound`, when
/// `stop` is set or when `call` has written past its limit. After the call ends,
/// its streams get `grace` to reach their end; one that does not is cut there, and
/// the answer says so.
fn once(
    program: &str,
    mut cmd: Command,
    dir: &Path,
    bound: Duration,
    mut grace: Duration,
    stop: &AtomicBool,
    call: Call,
) -> Result<Done, Unrun> {
    let over = || stop.load(Ordering::SeqCst);
    if over() {
        return Ok(missing(STOPPED));
    }
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        // Both streams are taken from the child and read as they are written, so
        // a child never stops on a full pipe and the run reads the name, the
        // count or the URL it asked for. A stream left to the terminal would be
        // seen by nobody, and every rule of a run would decide from nothing.
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    for name in SCRUBBED {
        cmd.env_remove(name);
    }
    let mut watch = call.watch();
    let mut child = cmd.spawn().map_err(|e| Unrun {
        busy: e.raw_os_error() == Some(BUSY),
        said: e.to_string(),
    })?;
    // Both streams are read on a thread of their own: a child that filled one
    // while the other was still being read would never reach its end.
    let out = bounded_stream(child.stdout.take());
    let err = bounded_stream(child.stderr.take());
    let group = format!("-{}", child.id());
    let last = Instant::now() + bound;
    // TERM to the group and KILL after the grace, as `timeout -k` does: gh's and
    // git's own helpers go with them.
    let signalled = |signal: &str| signalled(signal, &group);
    let name = Path::new(program)
        .file_name()
        .map_or(program.into(), |n| n.to_string_lossy());
    // Whether the run stopped the call at its bound. A status of None alone does
    // not say so: a program that died of a signal has no code either.
    let mut grown = false;
    let (status, stopped) = loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                // It may have written the most since the last look.
                grown = watch.as_mut().is_some_and(|w| w.over());
                break (s.code().filter(|_| !grown), false);
            }
            Ok(None)
                if over() || Instant::now() >= last || {
                    grown = watch.as_mut().is_some_and(|w| w.over_now());
                    grown
                } =>
            {
                if over() {
                    grace = grace.min(STOP_GRACE);
                }
                signalled("-TERM");
                let gone = Instant::now() + grace;
                while Instant::now() < gone && matches!(child.try_wait(), Ok(None)) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                signalled("-KILL");
                let _ = child.wait();
                break (None, true);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(missing(&format!("it could not be waited for: {e}")));
            }
        }
    };
    let drained = Instant::now() + grace;
    let (Some((out, out_ended)), Some((mut err, err_ended))) =
        (taken(out, drained), taken(err, drained))
    else {
        return Ok(missing(&format!("{program}'s answer could not be read")));
    };
    if NOT_STARTED_RC.contains(&status) {
        if let Some(said) = err.strip_prefix(NOT_STARTED) {
            return Err(Unrun {
                busy: said.contains("Text file busy"),
                // git itself can end so, and say so: these are another program's words.
                said: broken_off::told(said.as_bytes()),
            });
        }
    }
    let held = !(out_ended && err_ended);
    let left = || format!("{name} left a process that held its output open; it was not waited for");
    let silent = out.trim().is_empty() && err.trim().is_empty();
    let ours = if stopped && over() {
        Some(STOPPED.to_string())
    } else if grown {
        Some(GROWN.to_string())
    } else {
        // It names the call, as a refusal quotes it.
        stopped.then(|| format!("{name} did not end within {}{LATE}", bound.as_secs()))
    };
    if let Some(ours) = &ours {
        err = format!("{ours}\n{err}");
    }
    if held {
        if !err.is_empty() && !err.ends_with('\n') {
            err.push('\n');
        }
        err.push_str(&format!("{}\n", left()));
    }
    let ours = ours.or_else(|| (held && silent).then(left));
    Ok(Done {
        status,
        out,
        err,
        ours,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The host of a live run asks the machine's docker; the cases' do not.
    #[test]
    fn a_live_host_asks_docker() {
        let path = std::env::var("PATH").unwrap();
        let reader = Sandbox {
            image: "img".into(),
            user: "1:1".into(),
            name: "n".into(),
            build: "b".into(),
        };
        let host = Live::on_path(&path, reader).unwrap();
        assert_eq!(host.docker, tehas_core::testing::DOCKER_BIN);
        // One docker for its questions and for the line that git gives to a shell.
        let line = host.sender(Path::new("/w"));
        let (first, rest) = line.split_once(' ').unwrap();
        assert_eq!(first, tehas_core::install::quoted(DOCKER));
        let other = host.with_docker(Path::new("/other/docker"));
        let quoted = tehas_core::install::quoted("/other/docker");
        assert_eq!(other.sender(Path::new("/w")), format!("{quoted} {rest}"));
    }
}
