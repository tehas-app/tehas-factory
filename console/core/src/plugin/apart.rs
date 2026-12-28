//! A plugin's JavaScript is parsed in a process apart. The parser, and
//! each walk of its tree, goes one call deeper with each level the code
//! nests, and Rust ends the whole program when a stack runs out: no caller
//! can catch it. So the program that asks starts itself again, gives the
//! files over standard input and reads one typed answer from standard
//! output. No end of a reader but its whole answer is ever a pass, and
//! each says whose fault it was ([`Unread`]): what the plugin's code did
//! is a refusal, and what the host did says nothing against the plugin.
//!
//! The reader is a wall against a crash and no sandbox: it runs as the
//! same account.
//!
//! The parses are the pure functions of [`super::dist`]. Every program
//! that calls [`vet`], [`link`] or [`reaches`] asks [`asked`] first thing
//! in its `main`; one that does not is refused every plugin.

use super::dist::{self, link as joiner, Vetted};
use super::{hosts, manifest, shown};
use crate::text::coded;
use crate::{exit, stack};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::process::{
    getrlimit, kill_process_group, set_parent_process_death_signal, setrlimit, waitid, Pid,
    Resource, Rlimit, Signal, WaitId, WaitIdOptions,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeSet, VecDeque};
use std::io::{self, Read, Write};
use std::marker::PhantomData;
use std::os::unix::process::CommandExt;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// The word that makes a program the reader. No person runs it, and no
/// usage names it.
const WORD: &str = "read-plugin-code";

/// The longest one reading may take. A whole `dist/` at its caps takes
/// seconds; a reader that hangs may not hold an update for longer.
pub const WITHIN: Duration = Duration::from_secs(120);

/// The seconds of a processor the reader may use, half of [`WITHIN`]: code
/// that uses them up is too slow, by its own doing. A reader that is late
/// before that had less than half a processor, which is the host's.
const PROCESSOR: u64 = 60;
/// The signal that ends a reader at [`PROCESSOR`], `SIGXCPU`. The kernel
/// ends it by `SIGKILL` at the hard limit, a little above.
const USED_UP: i32 = 24;
const HARDER: u64 = 5;

/// The status of a reader whose parse panicked. A panic anywhere else ends
/// it with Rust's own, 101, which says nothing of the code.
const PANICKED: u8 = 70;

/// The stack a plugin's code is vetted on. It is the smallest any reader of
/// the same file has, so code that vetting took is never too deep for the
/// joiner: that one has [`JOIN_STACK`], and the dispatcher of a release
/// before this one, which parsed on its main thread, had 8 MiB.
const VET_STACK: usize = 4 << 20;
/// The stack the joiner reads the same code on, for the dispatcher and the
/// operator.
const JOIN_STACK: usize = 16 << 20;
const _: () = assert!(VET_STACK * 4 <= JOIN_STACK);

/// The most memory the reader may map, its stack and what the allocator
/// keeps back among it. The densest code measured, one file of 8 MiB, maps
/// 1.2 GiB, and a whole `dist/` at its caps adds a quarter of one.
const MEMORY: u64 = 2 << 30;

/// The most bytes of a frame's head and of its body. The largest body is a
/// whole `dist/`.
const HEAD_MAX: u64 = 16 << 20;
const BODY_MAX: u64 = 256 << 20;

/// What stands last in a list of refusals that was cut.
pub const MORE: &str = "it breaks more rules than are listed here";

/// What the reader is asked.
#[derive(Serialize, Deserialize)]
enum Ask {
    /// [`dist::vet`] for the plugin `name` of the manifest text `manifest`.
    /// The body is the bytes of `files`, one after the other, each of the
    /// length given.
    Vet {
        name: String,
        manifest: String,
        files: Vec<(String, usize)>,
    },
    /// [`joiner::link`].
    Link {
        entry: String,
        package: String,
        version: String,
    },
    /// [`joiner::reaches`].
    Reaches { entry: String },
}

/// What the reader says.
#[derive(Serialize, Deserialize)]
enum Said {
    /// The host holds its memory lower than [`MEMORY`], so the code alone
    /// is not to blame where it runs out. Said before all else.
    Tight,
    /// It begins to read this file.
    Begins(String),
    /// It needs the text of this file, which it then reads. The reply's
    /// head says whether there is one, and its body is the text. A walk
    /// asks for a file once, for no more than [`joiner::FILES_MAX`], and for
    /// none after one that is not there: a reader that does is not heard on.
    Wants(String),
    /// The refusals of vetting. This and those below end the reading.
    Vetted(Vec<String>),
    /// The join; the joined source is the body.
    Linked(Result<(), String>),
    Reached(Result<Vec<String>, String>),
}

/// Why a reading came to no answer, in words of one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The plugin's code ended the reader or used up its processor time.
    Code(String),
    /// Anything else: nothing is known of the code.
    Host(String),
}

impl From<Unread> for String {
    fn from(u: Unread) -> String {
        match u {
            Unread::Code(why) | Unread::Host(why) => why,
        }
    }
}

/// [`dist::vet`] of the plugin `name`, whose manifest is the JSON text
/// `manifest`, as the plugin wrote it. The hash is made here, of the bytes
/// the caller holds. Err: this host could not read the code, with why;
/// nothing is known of it.
pub fn vet(
    name: &str,
    manifest: &str,
    files: &[(String, Vec<u8>)],
    within: Duration,
) -> Result<Vetted, String> {
    vet_by(own(), name, manifest, files, within)
}

/// [`vet`] by the reader `command`.
fn vet_by(
    command: Command,
    name: &str,
    manifest: &str,
    files: &[(String, Vec<u8>)],
    within: Duration,
) -> Result<Vetted, String> {
    let ask = Ask::Vet {
        name: name.to_string(),
        manifest: manifest.to_string(),
        files: files.iter().map(|(p, b)| (p.clone(), b.len())).collect(),
    };
    let body = files.iter().map(|(_, b)| b.as_slice());
    let refusals = match converse(command, &ask, body, &|_| None, within) {
        Ok((Said::Vetted(refusals), ..)) => refusals.iter().map(|r| coded(r)).collect(),
        Ok(_) => return Err(unreadable()),
        Err(Unread::Code(why)) => vec![why],
        Err(Unread::Host(why)) => return Err(why),
    };
    Ok(Vetted {
        sha256: dist::sha256(files),
        refusals,
    })
}

/// [`joiner::link`].
pub fn link(
    entry: &str,
    package: &str,
    version: &str,
    file: &dyn Fn(&str) -> Option<String>,
    within: Duration,
) -> Result<String, String> {
    let ask = Ask::Link {
        entry: entry.to_string(),
        package: package.to_string(),
        version: version.to_string(),
    };
    match converse(own(), &ask, [], file, within)? {
        (Said::Linked(joined), source, _) => {
            joined.map_err(|why| coded(&why))?;
            String::from_utf8(source).map_err(|_| unreadable())
        }
        _ => Err(unreadable()),
    }
}

/// [`joiner::reaches`].
pub fn reaches(
    entry: &str,
    file: &dyn Fn(&str) -> Option<String>,
    within: Duration,
) -> Result<Vec<String>, String> {
    reaches_by(own(), entry, file, within)
}

/// [`reaches`] by the reader `command`. Its list is taken only where it is
/// what the walk gives: every file it asked for and was given, each once,
/// in the order of their names, the entry among them.
fn reaches_by(
    command: Command,
    entry: &str,
    file: &dyn Fn(&str) -> Option<String>,
    within: Duration,
) -> Result<Vec<String>, String> {
    let ask = Ask::Reaches {
        entry: entry.to_string(),
    };
    match converse(command, &ask, [], file, within)? {
        (Said::Reached(Err(why)), ..) => Err(coded(&why)),
        (Said::Reached(Ok(paths)), _, given)
            if !given.missing && given.paths.contains(entry) && paths.iter().eq(&given.paths) =>
        {
            Ok(paths)
        }
        _ => Err(unreadable()),
    }
}

/// Whether `program` is a reader of plugin code: its `main` asks [`asked`].
/// For the laws of each program that reads.
#[cfg(any(test, feature = "testing"))]
pub fn reads(program: &Path) -> Result<(), String> {
    let file = |_: &str| Some("export {};".to_string());
    reaches_by(reader_in(program), "dist/a.js", &file, WITHIN).map(|_| ())
}

const TIGHT: &str = "the reader was given less memory than it asks for: a limit of this host";
const UNREADABLE: &str = "the reader's answer does not read";
const TOO_MUCH: &str = "its files and their names are more than one reading takes";

/// The words of a reading that came to no answer, naming the file it was at
/// when it had begun one. The name is the reader's word: it stands as it is
/// only where each character of it prints.
fn unread(at: Option<&str>, why: &str) -> String {
    let at = at.map_or(dist::DIST.to_string(), |path| {
        shown(path, path.bytes().all(|b| b.is_ascii_graphic()))
    });
    format!("{at}: could not be read as JavaScript: {why}")
}

fn unreadable() -> String {
    unread(None, UNREADABLE)
}

/// This program again, as the reader. By the kernel's link to the running
/// program: an update replaces the file while the program runs.
fn own() -> Command {
    reader_in(Path::new("/proc/self/exe"))
}

fn reader_in(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.arg0("tehas-reader").arg(WORD);
    c
}

/// The files a reader asked for in one conversation.
#[derive(Default)]
struct Given {
    paths: BTreeSet<String>,
    /// Whether the last of them was not there.
    missing: bool,
}

/// Asks the reader `command`, answers what it wants through `file`, and
/// gives its last word, that one's body and the files it asked for.
fn converse<'a>(
    mut command: Command,
    ask: &Ask,
    body: impl IntoIterator<Item = &'a [u8]>,
    file: &dyn Fn(&str) -> Option<String>,
    within: Duration,
) -> Result<(Said, Vec<u8>, Given), Unread> {
    let until = Instant::now() + within;
    let mut at: Option<String> = None;
    let mut tight = false;
    let body: Vec<&[u8]> = body.into_iter().collect();
    // What the reader would not hear is no start of one. The plugin's files
    // and their names are all that can be so long.
    let first = framed(ask, body.iter().map(|b| b.len()).sum())
        .map_err(|e| Stopped::Io(e).unread(None, within, false))?;
    if first.first_chunk().is_none_or(|l| lengths(l).is_err()) {
        return Err(Unread::Code(unread(None, TOO_MUCH)));
    }
    let child = command
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| {
            Unread::Host(unread(
                None,
                &format!("the reader could not be started: {e}"),
            ))
        })?;
    let mut reader = Reader::of(child, until).map_err(|e| e.unread(None, within, false))?;
    reader.out.push_back(Cow::Owned(first));
    reader.out.extend(body.into_iter().map(Cow::Borrowed));
    let mut given = Given::default();
    let mut talk = || -> Result<(Said, Vec<u8>), Stopped> {
        loop {
            match reader.hear()? {
                (Said::Tight, _) => tight = true,
                (Said::Begins(path), _) => at = Some(path),
                (Said::Wants(path), _) => {
                    let full = given.paths.len() >= joiner::FILES_MAX;
                    if given.missing || full || !given.paths.insert(path.clone()) {
                        return Err(Stopped::Unreadable);
                    }
                    let text = file(&path);
                    given.missing = text.is_none();
                    at = Some(path);
                    reader.say(&text.is_some(), text.as_ref().map_or(0, String::len))?;
                    let text = text.unwrap_or_default().into_bytes();
                    reader.out.push_back(Cow::Owned(text));
                }
                last => {
                    reader.over()?;
                    return Ok(last);
                }
            }
        }
    };
    match talk() {
        Ok((last, body)) => Ok((last, body, given)),
        Err(e) => Err(e.unread(at.as_deref(), within, tight)),
    }
}

/// Why a reading came to no answer.
enum Stopped {
    Late,
    Ended {
        signal: Option<i32>,
        status: Option<i32>,
    },
    Unreadable,
    Io(io::Error),
}

impl From<io::Error> for Stopped {
    fn from(e: io::Error) -> Stopped {
        Stopped::Io(e)
    }
}

impl Stopped {
    /// Whose fault it was, and the words. `tight`: the host held the
    /// reader's memory lower than its own bound.
    fn unread(&self, at: Option<&str>, within: Duration, tight: bool) -> Unread {
        let code = |why: &str| Unread::Code(unread(at, why));
        let host = |why: &str| Unread::Host(unread(at, why));
        match self {
            Stopped::Late => host(&format!(
                "the reader took over {} seconds: this host may be busy",
                within.as_secs()
            )),
            Stopped::Ended { signal, status } => match (*signal, *status) {
                (Some(6 | 11), _) if tight => host(TIGHT),
                (_, Some(n)) if tight && n == i32::from(PANICKED) => host(TIGHT),
                // SIGABRT and SIGSEGV: a stack or the memory ran out.
                (Some(n @ (6 | 11)), _) => code(&format!(
                    "it ended the reader by signal {n}, as code that nests too deep or needs too much memory does"
                )),
                (Some(USED_UP), _) => code(&format!(
                    "it took over {PROCESSOR} seconds of a processor"
                )),
                (Some(n), _) => host(&format!("the reader was ended by signal {n}")),
                (_, Some(n)) if n == i32::from(PANICKED) => code("it broke the parser"),
                (_, Some(0)) => host("the reader ended with no answer"),
                (_, n) => host(&format!(
                    "the reader ended with status {}",
                    n.unwrap_or(-1)
                )),
            },
            Stopped::Unreadable => host(UNREADABLE),
            Stopped::Io(e) => host(&format!("the reader could not be asked: {e}")),
        }
    }
}

/// The started reader and its two pipes, killed when dropped with every
/// process of its group, and waited for. It never leaves the thread that started it: the kernel ends a
/// reader with that thread, not with the program ([`bounded`]). Both pipes
/// are served by one poll, so neither side waits on a full pipe of the
/// other.
struct Reader<'a> {
    child: Child,
    to: Option<ChildStdin>,
    from: ChildStdout,
    /// What is still to be written, and how much of the first is.
    out: VecDeque<Cow<'a, [u8]>>,
    written: usize,
    got: Vec<u8>,
    until: Instant,
    /// Not `Send`.
    stays: PhantomData<*const ()>,
}

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        // Not waited for before this, so the group's number is still its own.
        let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl<'a> Reader<'a> {
    fn of(mut child: Child, until: Instant) -> Result<Reader<'a>, Stopped> {
        let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Stopped::Io(io::Error::other("it has no pipes")));
        };
        let reader = Reader {
            child,
            to: Some(to),
            from,
            out: VecDeque::new(),
            written: 0,
            got: Vec::new(),
            until,
            stays: PhantomData,
        };
        if let Some(to) = &reader.to {
            rustix::io::ioctl_fionbio(to, true).map_err(io::Error::from)?;
        }
        rustix::io::ioctl_fionbio(&reader.from, true).map_err(io::Error::from)?;
        Ok(reader)
    }

    /// Puts a frame of this head and a body of `len` bytes in line.
    fn say(&mut self, head: &impl Serialize, len: usize) -> Result<(), Stopped> {
        self.out.push_back(Cow::Owned(framed(head, len)?));
        Ok(())
    }

    /// The next frame it says.
    fn hear(&mut self) -> Result<(Said, Vec<u8>), Stopped> {
        loop {
            if let Some(frame) = whole(&mut self.got).map_err(|_| Stopped::Unreadable)? {
                return Ok(frame);
            }
            if !self.turn()? {
                return Err(self.ended()?);
            }
        }
    }

    /// Whether it ended well after its last word, with nothing more said.
    fn over(&mut self) -> Result<(), Stopped> {
        self.to = None;
        while self.got.is_empty() {
            if !self.turn()? {
                return match self.ended()? {
                    Stopped::Ended {
                        status: Some(0), ..
                    } => Ok(()),
                    other => Err(other),
                };
            }
        }
        Err(Stopped::Unreadable)
    }

    /// One wait for either pipe, and what it can carry then. False: the
    /// reader closed its answer.
    fn turn(&mut self) -> Result<bool, Stopped> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Stopped::Late);
        }
        let left = Timespec::try_from(left).map_err(|_| io::Error::other("its time"))?;
        let (hears, takes) = {
            let mut fds = vec![PollFd::new(&self.from, PollFlags::IN)];
            if let Some(to) = self.to.as_ref().filter(|_| !self.out.is_empty()) {
                fds.push(PollFd::new(to, PollFlags::OUT));
            }
            match poll(&mut fds, Some(&left)) {
                Ok(_) => {}
                Err(rustix::io::Errno::INTR) => return Ok(true),
                Err(e) => return Err(io::Error::from(e).into()),
            }
            let ready = |n: usize| fds.get(n).is_some_and(|f| !f.revents().is_empty());
            (ready(0), ready(1))
        };
        if takes {
            self.write();
        }
        if !hears {
            return Ok(true);
        }
        let mut buf = [0; 64 << 10];
        match self.from.read(&mut buf) {
            Ok(0) => Ok(false),
            Ok(n) => {
                self.got.extend_from_slice(&buf[..n]);
                Ok(true)
            }
            Err(e) if again(&e) => Ok(true),
            Err(e) => Err(e.into()),
        }
    }

    /// Writes what the pipe takes. A reader that stopped listening is known
    /// by its end, not by the broken pipe.
    fn write(&mut self) {
        while let (Some(to), Some(first)) = (&mut self.to, self.out.front()) {
            if self.written == first.len() {
                self.out.pop_front();
                self.written = 0;
                continue;
            }
            match to.write(&first[self.written..]) {
                Ok(n) => self.written += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if again(&e) => return,
                Err(_) => {
                    self.to = None;
                    self.out.clear();
                    self.written = 0;
                }
            }
        }
    }

    /// How the reader ended, once it closed its answer. It is left to be
    /// waited for.
    fn ended(&mut self) -> Result<Stopped, Stopped> {
        self.to = None;
        let mut nap = Duration::from_micros(20);
        loop {
            let how = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
            let pid = Pid::from_child(&self.child);
            match waitid(WaitId::Pid(pid), how) {
                Ok(Some(end)) => {
                    return Ok(Stopped::Ended {
                        signal: end.terminating_signal(),
                        status: end.exit_status(),
                    })
                }
                Ok(None) | Err(rustix::io::Errno::INTR) => {}
                Err(e) => return Err(io::Error::from(e).into()),
            }
            if Instant::now() >= self.until {
                return Err(Stopped::Late);
            }
            std::thread::sleep(nap);
            nap = (nap * 2).min(Duration::from_millis(1));
        }
    }
}

fn again(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
    )
}

/// A frame up to its body: the lengths of the head and the body, eight
/// bytes each, and the head as JSON.
fn framed(head: &impl Serialize, body: usize) -> io::Result<Vec<u8>> {
    let head = serde_json::to_vec(head)?;
    let mut out = Vec::with_capacity(16 + head.len());
    out.extend_from_slice(&(head.len() as u64).to_le_bytes());
    out.extend_from_slice(&(body as u64).to_le_bytes());
    out.extend_from_slice(&head);
    Ok(out)
}

/// The lengths a frame begins with, each within its bound.
fn lengths(first: &[u8; 16]) -> io::Result<(usize, usize)> {
    let (head, body) = first.split_at(8);
    let of = |b: &[u8]| b.try_into().map_or(u64::MAX, u64::from_le_bytes);
    let (head, body) = (of(head), of(body));
    if head > HEAD_MAX || body > BODY_MAX {
        return Err(io::Error::other("a frame over its bound"));
    }
    Ok((head as usize, body as usize))
}

/// The frame `got` begins with, taken out of it. None: not all of it is
/// there yet.
fn whole<T: DeserializeOwned>(got: &mut Vec<u8>) -> io::Result<Option<(T, Vec<u8>)>> {
    let Some(first) = got.first_chunk::<16>() else {
        return Ok(None);
    };
    let (head, body) = lengths(first)?;
    let (body_at, end) = (16 + head, 16 + head + body);
    if got.len() < end {
        return Ok(None);
    }
    let said = serde_json::from_slice(&got[16..body_at])?;
    let body = got[body_at..end].to_vec();
    got.drain(..end);
    Ok(Some((said, body)))
}

/// The exit of this program where it was started as the reader; None where
/// it was not.
pub fn asked() -> Option<u8> {
    let mut words = std::env::args_os().skip(1);
    let reader = words.next().is_some_and(|w| w == WORD) && words.next().is_none();
    reader.then(|| answered().unwrap_or(exit::FAILED))
}

/// The reader: one ask from standard input, its answer on standard output,
/// and its exit.
fn answered() -> io::Result<u8> {
    if bounded()? {
        said(&Said::Tight, "")?;
    }
    let (ask, body) = heard::<Ask>()?;
    let size = match ask {
        Ask::Vet { .. } => VET_STACK,
        Ask::Link { .. } | Ask::Reaches { .. } => JOIN_STACK,
    };
    let done = stack::on(size, || {
        std::panic::catch_unwind(AssertUnwindSafe(|| read(ask, &body)))
    });
    match done.ok_or_else(|| io::Error::other("no thread to read on"))? {
        Ok(read) => read.map(|()| exit::OK),
        Err(_) => Ok(PANICKED),
    }
}

/// No reader without the caller that started it: the kernel ends it with
/// that one, in the middle of a parse too. No descriptor of the caller's,
/// no core dump, no more of a processor than [`PROCESSOR`] and of memory
/// than [`MEMORY`]. Where the host holds it lower already, that stays.
/// Whether it does so for the memory.
fn bounded() -> io::Result<bool> {
    set_parent_process_death_signal(Some(Signal::KILL))?;
    // A caller that went before that was set hears nothing any more.
    let out = io::stdout();
    let mut fds = [PollFd::new(&out, PollFlags::empty())];
    poll(&mut fds, Some(&Timespec::default()))?;
    if fds[0].revents().contains(PollFlags::ERR) {
        return Err(io::ErrorKind::BrokenPipe.into());
    }
    close_inherited()?;
    let lower = |of: Resource, soft: u64, hard: u64| -> io::Result<bool> {
        let held = getrlimit(of).maximum.unwrap_or(u64::MAX);
        let limit = Rlimit {
            current: Some(soft.min(held)),
            maximum: Some(hard.min(held)),
        };
        setrlimit(of, limit)?;
        Ok(held < soft)
    };
    lower(Resource::Core, 0, 0)?;
    lower(Resource::Cpu, PROCESSOR, PROCESSOR + HARDER)?;
    lower(Resource::As, MEMORY, MEMORY)
}

/// Closes what the caller had open, a lock that a shell handed it among
/// them. A descriptor Rust opened is closed by the start itself.
fn close_inherited() -> io::Result<()> {
    let mut open: Vec<i32> = Vec::new();
    for entry in std::fs::read_dir("/proc/self/fd")? {
        open.extend(
            entry?
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<i32>().ok()),
        );
    }
    // The folder's own is closed by now.
    let there = |fd: &i32| std::fs::symlink_metadata(format!("/proc/self/fd/{fd}")).is_ok();
    for fd in open.into_iter().filter(|fd| *fd > 2 && there(fd)) {
        // SAFETY: this is the first thing the program does, on its one
        // thread, and nothing of it owns a descriptor over 2, so each of
        // these is open and nobody's. No dependency has a safe call that
        // closes a number.
        unsafe { rustix::io::close(fd) };
    }
    Ok(())
}

/// The answer to `ask`, said.
fn read(ask: Ask, body: &[u8]) -> io::Result<()> {
    match ask {
        Ask::Vet {
            name,
            manifest,
            files,
        } => {
            let m = manifest::read(manifest.as_bytes(), &name)
                .map_err(|_| io::Error::other("the manifest does not read"))?;
            let mut rest = body;
            let mut given = Vec::new();
            for (path, len) in files {
                let (bytes, after) = rest
                    .split_at_checked(len)
                    .ok_or(io::ErrorKind::UnexpectedEof)?;
                given.push((path, bytes.to_vec()));
                rest = after;
            }
            let mut broke = Ok(());
            let vetted = dist::vet_telling(&m, &given, hosts::shipped(), &mut |path| {
                if broke.is_ok() {
                    broke = said(&Said::Begins(path.to_string()), "");
                }
            });
            broke?;
            said(&Said::Vetted(cut(vetted.refusals)?), "")
        }
        Ask::Link {
            entry,
            package,
            version,
        } => match joiner::link(&entry, &package, &version, &wanted) {
            Ok(source) => said(&Said::Linked(Ok(())), &source),
            Err(why) => said(&Said::Linked(Err(why)), ""),
        },
        Ask::Reaches { entry } => said(&Said::Reached(joiner::reaches(&entry, &wanted)), ""),
    }
}

/// As many of the `refusals` as one answer holds. Where that is not all of
/// them, the last says so.
fn cut(mut refusals: Vec<String>) -> io::Result<Vec<String>> {
    // The answer's own word and the last line are far shorter than this.
    let mut room = HEAD_MAX as usize - (1 << 10);
    for n in 0..refusals.len() {
        let takes = serde_json::to_vec(&refusals[n])?.len() + 1;
        if takes > room {
            refusals.truncate(n);
            refusals.push(MORE.to_string());
            break;
        }
        room -= takes;
    }
    Ok(refusals)
}

/// The text of `path` from the program that asked. Without that program
/// there is nothing left to answer.
fn wanted(path: &str) -> Option<String> {
    let reply = said(&Said::Wants(path.to_string()), "").and_then(|()| heard::<bool>());
    let Ok((there, text)) = reply else {
        std::process::exit(exit::FAILED.into());
    };
    String::from_utf8(text).ok().filter(|_| there)
}

fn said(head: &Said, body: &str) -> io::Result<()> {
    let mut to = io::stdout().lock();
    to.write_all(&framed(head, body.len())?)?;
    to.write_all(body.as_bytes())?;
    to.flush()
}

fn heard<T: DeserializeOwned>() -> io::Result<(T, Vec<u8>)> {
    let mut from = io::stdin().lock();
    let mut first = [0; 16];
    from.read_exact(&mut first)?;
    let (head, body) = lengths(&first)?;
    let mut head = vec![0; head];
    from.read_exact(&mut head)?;
    let mut rest = vec![0; body];
    from.read_exact(&mut rest)?;
    Ok((serde_json::from_slice(&head)?, rest))
}

#[cfg(test)]
mod tests;
