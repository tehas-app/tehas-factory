//! git as the host runs it over commits nobody has read: what every call is
//! pinned to, how much a tree may be before a call writes it to the disk, and
//! how long all of it may take. `merge` lays out a merge with it, `finish` the
//! branch of a stopped cycle, and `conflict` merges the two sides of a refresh.
//!
//! Three bounds, each over everything of its kind: what is written
//! ([`MOST_ENTRIES`], [`MOST_PARTS`], [`MOST_BYTES`]) is counted before the first
//! of it, the time is one [`Pace`] for every call and every loop, and a call of
//! git has [`memory`].
//!
//! A count is of what git holds. What git writes is another number: a rebase
//! writes a file anew for each commit. So a call of a finish or of a refresh's
//! check is a [`Call`]: one of the few that only read ([`Read`]), or one that
//! writes, and then its folder has a [`Limit`] and is watched.
//!
//! [`by`] is the one place of a cycle that starts git over such commits, so no
//! call goes without its memory and its pins.
//! `console/xtask/tests/git_starts.rs` names every other place.

use std::io::{self, BufRead, BufReader, Read as _};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tehas_core::git_pins;

/// No program of the config but git's own: attributes are read from an empty tree
/// and from no file of the account, the driver of a merge that no attribute names
/// is git's, and no signature of a commit is asked about. A commit
/// names a filter, a merge driver or an encoding for its own files in
/// `.gitattributes`, and the config of the host says which program a name
/// starts. What is left is `info/attributes` of the repository, which git reads
/// in any case ([`own_attributes`]), and the system's file, which is the host's.
pub const NO_ATTRIBUTES: [&str; 7] = [
    "--attr-source=4b825dc642cb6eb9a060e54bf8d69288fbee4904",
    "-c",
    "core.attributesFile=/dev/null",
    "-c",
    "merge.default=text",
    "-c",
    "log.showSignature=false",
];

/// What keeps the memory of a call to its work. git else starts a thread for each
/// processor, and each has data of its own: on a large host those alone come near
/// [`MEMORY`].
pub const SPARING: [&str; 10] = [
    "-c",
    "pack.threads=4",
    "-c",
    "index.threads=4",
    "-c",
    "checkout.workers=1",
    "-c",
    "pack.windowMemory=64m",
    "-c",
    "pack.deltaCacheSize=64m",
];

/// What a call is stripped of: names of the environment that point git at another
/// repository or another config than the one it is asked of, that run something
/// in the place of its helpers, that name who commits, or that hold a token. The
/// token is the credential helper's to find: the factory acts as the factory.
pub const SCRUBBED: [&str; 21] = [
    "GIT_DIR",
    "GIT_COMMON_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_NAMESPACE",
    "GIT_CONFIG",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMITTER_NAME",
    "GIT_COMMITTER_EMAIL",
    "GIT_TERMINAL_PROMPT",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
    "GIT_PAGER",
    "PAGER",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "BASH_ENV",
    "ENV",
];

/// The most a tree may hold. An entry is a file, a link, a submodule or a folder,
/// an empty folder too: each costs the disk an inode. The bytes are those of the
/// files, of the links and of every path, which an index and a list hold. This
/// project's own tree is 5 142 entries, 9 parts deep, and 62 MB.
pub const MOST_ENTRIES: u64 = 50_000;
pub const MOST_BYTES: u64 = 512 << 20;

/// How many times a bound a tree is counted on past it, so a refusal can say how
/// much the tree is and a listing without an end is still left.
const FAR: u64 = 10;

/// The most parts of one path. A folder that is very deep cannot be removed
/// again.
pub const MOST_PARTS: usize = 40;

/// The longest path, and the longest name in it that a file system takes: a path
/// of the kernel's has 4096 bytes, the folder of the merge in front among them.
const LONGEST_PATH: usize = 3000;
const LONGEST_NAME: usize = 255;

/// The longest line of a listing that is read.
const LONGEST_LINE: u64 = 4 * 1024;

/// The most memory one call of git may take, in bytes, for its own data, and each
/// git that it starts as much again. A merge takes six times the size of a text
/// file that both sides changed, and more where the lines are short.
const MEMORY: u64 = 2 << 30;

/// The part of a host's memory that one call may take where that is less than
/// [`MEMORY`]. `tehas.slice` leaves a quarter of the host to all that is no
/// container, and a push or a fetch has up to three large gits at once.
const SHARE: u64 = 12;

/// The host that is taken for one that does not say what it has.
const SMALL_HOST: u64 = 8 << 30;

/// What one call may take on this host.
fn memory() -> u64 {
    static OF_HOST: OnceLock<u64> = OnceLock::new();
    *OF_HOST.get_or_init(|| memory_on(std::fs::read_to_string("/proc/meminfo").ok().as_deref()))
}

/// The same of the host whose `/proc/meminfo` says `text`.
fn memory_on(text: Option<&str>) -> u64 {
    let total = text.and_then(|text| {
        let line = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
        let kib = line.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()?;
        kib.checked_mul(1024).filter(|bytes| *bytes > 0)
    });
    (total.unwrap_or(SMALL_HOST) / SHARE).min(MEMORY)
}

/// How long a call under way gets to leave after a stop. Who stops the cycle
/// gives it [`tehas_core::call::GRACE`], in which its folder has to go as well.
pub const STOP_GRACE: Duration = Duration::from_secs(3);

/// How often a call under way looks whether it is to stop.
const LOOKS: Duration = Duration::from_millis(50);

/// The time that is left for what the host does about one pull request, and the
/// flag that says the cycle is to stop.
pub struct Pace<'a> {
    until: Instant,
    stop: &'a AtomicBool,
}

/// Why no more is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Halt {
    Stopped,
    Late,
}

impl<'a> Pace<'a> {
    pub fn new(left: Duration, stop: &'a AtomicBool) -> Pace<'a> {
        Pace {
            until: Instant::now() + left,
            stop,
        }
    }

    pub fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Whether the time has been over for [`STOP_GRACE`], in which a call ends by
    /// its own `timeout`.
    fn long_over(&self) -> bool {
        self.until.elapsed() >= STOP_GRACE
    }

    /// Asked before and after each call and in each long loop.
    pub fn check(&self) -> Result<(), Halt> {
        if self.stopped() {
            Err(Halt::Stopped)
        } else if self.left().is_zero() {
            Err(Halt::Late)
        } else {
            Ok(())
        }
    }

    /// git in the repository `repo`, for the time that is left.
    pub fn git(&self, repo: &Path) -> Command {
        // `timeout` takes 0 for no bound.
        let left = format!("{:.3}", self.left().as_secs_f64().max(0.001));
        behind("timeout", &left, repo)
    }
}

/// How long git may take to say its version, or the names of the settings' hooks.
const ASKED: &str = "30";

/// `git`, a name or a path, in the repository `repo`, over commits that nobody
/// has read: in its memory, with its pins, with nothing to read, and with its
/// words in the one language that [`needs_memory`] knows. `start` is given the
/// name of a program and makes the command that ends with it, so a caller puts a
/// `timeout` or a folder of its own there. The program puts git in its own place,
/// so a signal reaches git. No replacement of an object is read, which a fetch
/// can bring.
pub fn by(start: impl FnOnce(&str) -> Command, git: &str, repo: &Path) -> Command {
    let mut cmd = in_memory(start("prlimit"), git);
    cmd.arg("-C").arg(repo);
    let asks = || {
        let mut ask = asks(git);
        ask.arg("-C").arg(repo);
        ask
    };
    git_pins::pins(git, asks).put(&mut cmd);
    cmd.args(SPARING)
        .arg("--no-replace-objects")
        .stdin(Stdio::null());
    cmd
}

/// `cmd`, which ends with the program that gives git its memory, up to `git` and
/// with the environment of every call.
fn in_memory(mut cmd: Command, git: &str) -> Command {
    cmd.arg(format!("--data={}", memory()))
        .arg(git)
        .env("LC_ALL", "C");
    for name in SCRUBBED {
        cmd.env_remove(name);
    }
    cmd
}

/// `git` for a question about git itself.
fn asks(git: &str) -> Command {
    in_memory(timed("timeout", ASKED, "prlimit"), git)
}

/// `program` under `wait` for `seconds`.
fn timed(wait: &str, seconds: &str, program: &str) -> Command {
    let mut cmd = Command::new(wait);
    cmd.args(["-k", "10", seconds, program]);
    cmd
}

/// The words of a call that asks another repository for something. Every other one
/// is about what lies here.
pub const REMOTE: [&str; 3] = ["fetch", "push", "ls-remote"];

/// Keep `cmd` to the repository it is asked of: git reaches no other, whatever the
/// settings it reads there say of an object that is missing.
pub fn stays_here(cmd: &mut Command) {
    cmd.env("GIT_ALLOW_PROTOCOL", "");
}

/// [`by`] under `wait` for `seconds`: `timeout`, or what a test puts in its place.
/// The call stays here.
pub fn behind(wait: &str, seconds: &str, repo: &Path) -> Command {
    let mut cmd = by(|program| timed(wait, seconds, program), "git", repo);
    stays_here(&mut cmd);
    cmd
}

/// What a call says that met [`memory`], from what git wrote on its error stream:
/// how much it asked for, where git says it, and the bound. git's own lines alone
/// count, since others quote the subject of a commit.
pub fn needs_memory(err: &str) -> Option<String> {
    let line = err.lines().find_map(|line| {
        let of = ["fatal: ", "error: "].iter();
        let said = of.filter_map(|lead| line.strip_prefix(lead)).next()?;
        let zlib = said.starts_with("inflate") || said.starts_with("deflate");
        let met = said.starts_with("Out of memory, ")
            || said.ends_with(": Cannot allocate memory")
            || zlib && said.contains("out of memory");
        met.then_some(said)
    })?;
    let more = line
        .split_once("(tried to allocate ")
        .and_then(|(_, n)| n.split_once(" bytes)")?.0.parse::<u64>().ok())
        .map_or("more".to_string(), |n| {
            format!("{} MiB more", n.div_ceil(1 << 20))
        });
    let most = memory() >> 20;
    Some(format!(
        "git asked for {more}, and one call of it may hold {most} MiB"
    ))
}

/// The calls that only read the repository they are asked of. A verb that is not
/// here writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Read {
    /// The names of the config that match an expression.
    Names,
    /// One value of the account's own settings.
    Account,
    Refs,
    Commits,
    Commit,
    RemoteRefs,
    Files,
    Tree,
    Objects,
}

impl Read {
    /// The words of the call, before those of its caller.
    pub fn words(self) -> &'static [&'static str] {
        match self {
            Read::Names => &["config", "-z", "--name-only", "--get-regexp"],
            Read::Account => &["config", "--global", "--get"],
            Read::Refs => &["for-each-ref"],
            Read::Commits => &["rev-list"],
            Read::Commit => &["rev-parse", "--verify", "--quiet"],
            Read::RemoteRefs => &["ls-remote"],
            Read::Files => &["ls-files"],
            Read::Tree => &["ls-tree"],
            Read::Objects => &["cat-file"],
        }
    }
}

/// What a call may do to the folder it is asked in.
#[derive(Clone, Copy)]
pub enum Call<'a> {
    Reads(Read),
    Writes(&'a Limit),
}

impl Call<'_> {
    /// Whether `args` are of this kind: a call that is to read says the words of
    /// its [`Read`].
    pub fn is_of(&self, args: &[String]) -> bool {
        match self {
            Call::Reads(read) => {
                let words = read.words();
                args.windows(words.len()).any(|some| some == words)
            }
            Call::Writes(_) => true,
        }
    }

    pub fn watch(&self) -> Option<Watch<'_>> {
        match self {
            Call::Reads(_) => None,
            Call::Writes(limit) => Some(limit.watch()),
        }
    }
}

/// The most that a folder may hold, whichever calls write into it.
#[derive(Debug)]
pub struct Limit {
    dir: PathBuf,
    most: Room,
}

impl Limit {
    pub fn new(dir: &Path, most: Room) -> Limit {
        Limit {
            dir: dir.to_path_buf(),
            most,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn most(&self) -> Room {
        self.most
    }

    /// From now on `room` beside what the folder holds, for all that comes. One
    /// that cannot be read gets no more.
    pub fn grant(&mut self, room: Room) {
        if let Ok(now) = held(&self.dir) {
            self.most = now.and(room);
        }
    }

    /// `room` more than before, for what was counted by itself.
    pub fn add(&mut self, room: Room) {
        self.most = self.most.and(room);
    }

    pub fn watch(&self) -> Watch<'_> {
        Watch {
            limit: self,
            next: Instant::now(),
            free: None,
            room: 0,
        }
    }
}

/// The longest wait between two looks at a folder, and the least that the disk
/// has to lose before one is made early.
const LOOKS_AT: Duration = Duration::from_secs(1);
const LOST: u64 = 16 << 20;

/// The looks at the folder of one call.
pub struct Watch<'a> {
    limit: &'a Limit,
    next: Instant,
    /// What the disk had free at the last look, and the folder had left.
    free: Option<u64>,
    room: u64,
}

impl Watch<'_> {
    /// Whether the folder holds more than it may, or cannot be read.
    pub fn over(&mut self) -> bool {
        let began = Instant::now();
        self.free = free(&self.limit.dir);
        let most = self.limit.most;
        let now = held(&self.limit.dir).ok();
        self.room = now.map_or(0, |now| most.bytes.saturating_sub(now.bytes));
        let wait = (began.elapsed() * 4).clamp(LOOKS_AT / 5, LOOKS_AT);
        self.next = Instant::now() + wait;
        now.is_none_or(|now| now.entries > most.entries || now.bytes > most.bytes)
    }

    /// [`Watch::over`] when it is time for a look, or when the disk has lost half
    /// of what the folder had left: what is written between two looks is seen
    /// there without reading the folder.
    pub fn over_now(&mut self) -> bool {
        let lost = early(self.free, free(&self.limit.dir), self.room);
        (lost || Instant::now() >= self.next) && self.over()
    }
}

/// Whether a disk that had `then` free and has `now` lost more than half of `room`.
fn early(then: Option<u64>, now: Option<u64>, room: u64) -> bool {
    let lost = then.zip(now).map_or(0, |(t, n)| t.saturating_sub(n));
    lost > (room / 2).max(LOST)
}

/// The free bytes of the disk that `dir` is on.
fn free(dir: &Path) -> Option<u64> {
    let of = rustix::fs::statvfs(dir).ok()?;
    Some(of.f_bavail.saturating_mul(of.f_frsize))
}

/// What a folder holds, each file and folder of it at any depth. One that goes
/// while it is read is not there.
fn held(dir: &Path) -> io::Result<Room> {
    let gone = |e: &io::Error| {
        matches!(
            e.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        )
    };
    let mut all = Room {
        entries: 0,
        bytes: 0,
    };
    let mut todo = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        let entries = match std::fs::read_dir(&at) {
            Err(e) if gone(&e) => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let of = match entry.metadata() {
                Err(e) if gone(&e) => continue,
                of => of?,
            };
            all.entries += 1;
            if of.is_dir() {
                todo.push(entry.path());
            } else {
                all.bytes = all.bytes.saturating_add(of.len());
            }
        }
    }
    Ok(all)
}

/// The `rc` of a call that a signal ended.
pub const NO_STATUS: i32 = -1;

/// What a call answered.
pub struct Said {
    pub rc: i32,
    pub out: Vec<u8>,
    pub err: Vec<u8>,
}

/// The most of a call's error stream that is kept.
const KEPT_ERR: u64 = 64 * 1024;

/// Run `cmd` and take what it prints, None when that is more than `most` bytes:
/// its pipe is closed then, which ends it, and nothing past the bound is held. A
/// stop of `pace` ends it as well.
pub fn answered(cmd: Command, most: u64, pace: &Pace) -> io::Result<Option<Said>> {
    Ok(answered_in(cmd, most, pace, None)?.unwrap_or(None))
}

/// [`answered`] for a call that writes into a folder with a limit. None when it
/// wrote more than that, which ends it too.
pub fn answered_in(
    mut cmd: Command,
    most: u64,
    pace: &Pace,
    mut watch: Option<Watch>,
) -> io::Result<Option<Option<Said>>> {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    let err = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut kept = vec![];
        if let Some(mut err) = err {
            let _ = err.by_ref().take(KEPT_ERR).read_to_end(&mut kept);
            let _ = io::copy(&mut err, &mut io::sink());
        }
        kept
    });
    // Both streams are read to their ends under the watch: a helper of git that
    // outlives it may hold either.
    let (read, ended, grown) = watched(&mut child, pace, watch.as_mut(), |child| {
        let mut out = vec![];
        if let Some(from) = child.stdout.take() {
            from.take(most + 1).read_to_end(&mut out)?;
        }
        io::Result::Ok((out, reader.join().unwrap_or_default()))
    });
    let (out, err) = read?;
    if grown || watch.is_some_and(|mut w| w.over()) {
        return Ok(None);
    }
    let over = out.len() as u64 > most;
    let rc = ended?.code().unwrap_or(NO_STATUS);
    Ok(Some((!over).then_some(Said { rc, out, err })))
}

/// Run `cmd` and give what it prints to `read` as it comes, for an answer that is
/// too long to be held. None when git or `read` did not end well.
pub fn read_by<T>(
    mut cmd: Command,
    pace: &Pace,
    read: impl FnOnce(&mut dyn BufRead) -> io::Result<T>,
) -> io::Result<Option<T>> {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    let (got, ended, _) = watched(&mut child, pace, None, |child| {
        let out = child.stdout.take()?;
        read(&mut BufReader::new(out)).ok()
    });
    Ok(got.filter(|_| ended.is_ok_and(|s| s.success())))
}

/// Take what `child` says with `read` and wait for its end. `child` leads a
/// process group, which gets a TERM when `pace` is stopped or long over or the
/// folder of `watch` holds too much, and a KILL when it is still there
/// [`STOP_GRACE`] later: a git that says nothing would hold the read, and so would
/// a helper that git started as its `timeout` ended it. The last answer says
/// whether it was the folder.
fn watched<T>(
    child: &mut Child,
    pace: &Pace,
    mut watch: Option<&mut Watch>,
    read: impl FnOnce(&mut Child) -> T,
) -> (T, io::Result<ExitStatus>, bool) {
    let group = format!("-{}", child.id());
    let (ended, end) = channel::<()>();
    std::thread::scope(|threads| {
        let watcher = threads.spawn(move || {
            let lives = |wait| end.recv_timeout(wait) == Err(RecvTimeoutError::Timeout);
            while lives(LOOKS) {
                let grown = watch.as_mut().is_some_and(|w| w.over_now());
                if grown || pace.stopped() || pace.long_over() {
                    signalled("-TERM", &group);
                    if lives(STOP_GRACE) {
                        signalled("-KILL", &group);
                    }
                    return grown;
                }
            }
            false
        });
        let (read, status) = {
            // It goes with this block, so the thread ends whatever `read` does.
            let _ended = ended;
            (read(child), child.wait())
        };
        (read, status, watcher.join().unwrap_or(true))
    })
}

/// Send `signal` to the process group `group`, a number with a `-` before it.
pub fn signalled(signal: &str, group: &str) {
    let _ = Command::new("kill")
        .args([signal, "--", group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Why a tree is not taken.
#[derive(Debug, PartialEq)]
pub enum NoTree {
    /// It is larger than a tree may be, in words that name no path.
    Large(String),
    /// Its listing could not be read.
    Unread,
}

/// What a tree holds, or may hold: its files, links, submodules and folders, and
/// its bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub entries: u64,
    pub bytes: u64,
}

impl Room {
    /// The bounds of a tree that is judged by itself.
    pub const OWN: Room = Room {
        entries: MOST_ENTRIES,
        bytes: MOST_BYTES,
    };

    /// No bound, for a tree that the project itself holds.
    const ANY: Room = Room {
        entries: u64::MAX,
        bytes: u64::MAX,
    };

    fn and(self, more: Room) -> Room {
        Room {
            entries: self.entries.saturating_add(more.entries),
            bytes: self.bytes.saturating_add(more.bytes),
        }
    }

    /// Room for the project as it is at `commit`, whatever its size, and for as
    /// much again as a tree by itself may hold. A large project goes through,
    /// and what a branch brings to it has the same bound as anywhere.
    pub fn beside(repo: &Path, commit: &str, pace: &Pace) -> Result<Room, NoTree> {
        let own = listed(repo, commit, 0, Room::ANY, pace)?;
        Ok(own.and(Room::OWN))
    }
}

/// Whether the tree of `commit` in `repo` is within the bounds, with `beside`
/// bytes that are written as well.
pub fn fits(repo: &Path, commit: &str, beside: u64, pace: &Pace) -> Result<(), NoTree> {
    listed(repo, commit, beside, Room::OWN, pace).map(|_| ())
}

/// [`fits`] for a tree that has `most` room.
pub fn fits_in(repo: &Path, commit: &str, most: Room, pace: &Pace) -> Result<(), NoTree> {
    listed(repo, commit, 0, most, pace).map(|_| ())
}

/// What the tree of `commit` holds, when that is within `most`. Asked before
/// anything writes it out or reads it into an index: a few objects of some
/// kilobytes can name a tree of many gigabytes, or of folders alone. The listing
/// is read as it comes and none of it is kept.
fn listed(repo: &Path, commit: &str, beside: u64, most: Room, pace: &Pace) -> Result<Room, NoTree> {
    let mut child = pace
        .git(repo)
        .args(Read::Tree.words())
        .args(["-r", "-t", "-l", "-z", "--full-tree", commit])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|_| NoTree::Unread)?;
    let (judged, ended, _) = watched(&mut child, pace, None, |child| match child.stdout.take() {
        Some(out) => counted(BufReader::new(out), most, beside, || pace.check().is_ok()),
        None => Err(NoTree::Unread),
    });
    let ended = ended.is_ok_and(|s| s.success());
    let held = judged?;
    if ended {
        Ok(held)
    } else {
        Err(NoTree::Unread)
    }
}

/// Count a listing of `git ls-tree -r -t -l -z`, which names each folder too, an
/// empty one as well, until it ends or is [`FAR`] past a bound. The bytes are
/// counted from `beside`. `go` says whether there is still time.
fn counted(
    mut from: impl BufRead,
    most: Room,
    beside: u64,
    go: impl Fn() -> bool,
) -> Result<Room, NoTree> {
    let large = |why: &str| Err(NoTree::Large(why.to_string()));
    let mut line = vec![];
    let mut held = Room {
        entries: 0,
        bytes: beside,
    };
    let over = |held: Room, least: &str| {
        let mib = |bytes: u64| bytes.div_ceil(1 << 20);
        if held.bytes > most.bytes {
            return large(&format!(
                "it is more than {} MiB: {least}{} MiB",
                most.bytes >> 20,
                mib(held.bytes)
            ));
        }
        large(&format!(
            "it has more than {} files and folders: {least}{}",
            most.entries, held.entries
        ))
    };
    loop {
        let past = held.bytes > most.bytes || held.entries > most.entries;
        if held.bytes / FAR > most.bytes || held.entries / FAR > most.entries {
            return over(held, "at least ");
        }
        if held.entries.is_multiple_of(1000) && !go() {
            return Err(NoTree::Unread);
        }
        line.clear();
        let mut one = from.by_ref().take(LONGEST_LINE);
        let read = one.read_until(0, &mut line).map_err(|_| NoTree::Unread)?;
        if read == 0 {
            return if past { over(held, "") } else { Ok(held) };
        }
        if line.pop() != Some(0) {
            return match read as u64 {
                LONGEST_LINE => large("a path of it is too long"),
                _ => Err(NoTree::Unread),
            };
        }
        let tab = line.iter().position(|b| *b == b'\t');
        let (meta, path) = line.split_at(tab.ok_or(NoTree::Unread)?);
        let mut parts = path[1..].split(|b| *b == b'/');
        if path.len() > LONGEST_PATH || parts.any(|p| p.len() > LONGEST_NAME) {
            return large("a path of it is too long");
        }
        if path.iter().filter(|b| **b == b'/').count() >= MOST_PARTS {
            return large(&format!("a path of it has more than {MOST_PARTS} parts"));
        }
        let meta = std::str::from_utf8(meta).map_err(|_| NoTree::Unread)?;
        let of = meta.split_whitespace().nth(3).ok_or(NoTree::Unread)?;
        // A folder and a submodule have no size here.
        let of: u64 = match of {
            "-" => 0,
            of => of.parse().map_err(|_| NoTree::Unread)?,
        };
        if meta.starts_with("120000") && of > LONGEST_PATH as u64 {
            return large("a link of it is too long");
        }
        held.entries += 1;
        held.bytes = held
            .bytes
            .saturating_add(of)
            .saturating_add(path.len() as u64);
    }
}

/// The repository's own `info/attributes`, when it says anything. No option of
/// git leaves it unread, so a caller that must have no attributes stops at it.
pub fn own_attributes(git_path: PathBuf) -> bool {
    match std::fs::read(git_path) {
        Ok(text) => text
            .split(|b| *b == b'\n')
            .map(<[u8]>::trim_ascii)
            .any(|l| !l.is_empty() && !l.starts_with(b"#")),
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testing::GIT_BIN;

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    fn line(size: &str, path: &str) -> String {
        format!("100644 blob {ID} {size:>7}\t{path}\0")
    }

    #[test]
    fn a_listing_is_counted_until_it_is_too_large() {
        let most = Room {
            entries: 3,
            bytes: 100,
        };
        let go = || true;
        let read = |text: &str| counted(text.as_bytes(), most, 0, go);
        let count = |text: &str| read(text).map(|_| ());
        let folder = format!("040000 tree {ID}       -\td\0");
        let sub = format!("160000 commit {ID}       -\ts\0");
        let three = [&line("50", "a"), &folder, &sub].map(|l| &l[..]).concat();
        let held = Room {
            entries: 3,
            bytes: 56,
        };
        assert_eq!(read(&three), Ok(held));
        assert_eq!(count(""), Ok(()));
        let large = |text: &str, part: &str| match count(text) {
            Err(NoTree::Large(why)) => assert!(why.contains(part), "{why}"),
            other => panic!("{part}: {other:?}"),
        };
        // Each kind is an entry: a file, a link, a folder and a submodule.
        for one in [
            &line("0", "f"),
            &folder,
            &sub,
            &line("0", "l").replace("100644", "120000"),
        ] {
            large(&one.repeat(4), "more than 3 files and folders: 4");
        }
        large(&[line("50", "a"), line("51", "b")].concat(), "MiB");
        large(&line(&u64::MAX.to_string(), "a").repeat(2), "at least");
        // The paths are bytes too, and so is what is written beside the tree.
        large(&line("0", &"p".repeat(200)), "MiB");
        assert!(counted(line("50", "a").as_bytes(), most, 60, go).is_err());
        large(&line("1", &"p".repeat(9000)), "too long");
        large(&line("1", &"p".repeat(LONGEST_NAME + 1)), "too long");
        large(&line("1", &"p/".repeat(LONGEST_PATH / 2 + 1)), "too long");
        large(&line("3001", "l").replace("100644", "120000"), "a link");
        let deep = |parts: usize| line("1", &vec!["d"; parts].join("/"));
        assert_eq!(count(&deep(MOST_PARTS)), Ok(()));
        large(&deep(MOST_PARTS + 1), "parts");
        // What cannot be read is no small tree.
        for bad in [
            &three[..three.len() - 1],
            "100644 blob\ta\0",
            "a b c x\tp\0",
            "a b c 1 p\0",
        ] {
            assert_eq!(count(bad), Err(NoTree::Unread), "{bad:?}");
        }
        // The rest of a listing that is too large is not read.
        let mut left = io::Cursor::new(line("0", "a").repeat(1000));
        assert!(counted(&mut left, most, 0, go).is_err());
        assert!(left.position() < 5000, "{}", left.position());
        // Nor is one whose time is over.
        assert_eq!(
            counted(three.as_bytes(), Room::ANY, 0, || false),
            Err(NoTree::Unread)
        );
    }

    #[test]
    fn a_pace_ends_by_its_time_and_by_a_stop() {
        let stop = AtomicBool::new(false);
        assert_eq!(Pace::new(Duration::from_secs(9), &stop).check(), Ok(()));
        let late = Pace::new(Duration::ZERO, &stop);
        assert_eq!(late.check(), Err(Halt::Late));
        // A call of a pace that is over ends at once.
        let began = Instant::now();
        let mut cmd = late.git(&std::env::temp_dir());
        cmd.args(["-c", "alias.wait=!sleep 20", "wait"]);
        assert_ne!(answered(cmd, 100, &late).unwrap().unwrap().rc, 0);
        assert!(began.elapsed() < Duration::from_secs(10));
        stop.store(true, Ordering::SeqCst);
        assert_eq!(
            Pace::new(Duration::from_secs(9), &stop).check(),
            Err(Halt::Stopped)
        );
    }

    #[test]
    fn what_is_written_beside_a_tree_counts() {
        let d = tehas_core::testdir::TestDir::new("fits");
        let stop = AtomicBool::new(false);
        let pace = Pace::new(Duration::from_secs(60), &stop);
        let git = |args: &[&str]| {
            let out = pace.git(d.path()).args(args).output();
            String::from_utf8(out.unwrap().stdout).unwrap()
        };
        git(&["init", "-q"]);
        std::fs::write(d.join("a"), "a").unwrap();
        git(&["add", "a"]);
        let tree = git(&["write-tree"]);
        let fits = |beside| fits(d.path(), tree.trim(), beside, &pace);
        assert_eq!(fits(0), Ok(()));
        assert!(matches!(fits(MOST_BYTES), Err(NoTree::Large(_))));
        // The room beside a project is its own size and the bounds on top.
        let room = Room::beside(d.path(), tree.trim(), &pace).unwrap();
        assert_eq!(room.entries, MOST_ENTRIES + 1);
        assert_eq!(room.bytes, MOST_BYTES + 3);
        assert_eq!(fits_in(d.path(), tree.trim(), room, &pace), Ok(()));
    }

    #[test]
    fn a_disk_that_fills_is_looked_at_before_its_time() {
        let mib = |n: u64| Some(n << 20);
        assert!(early(mib(900), mib(600), 512 << 20));
        assert!(!early(mib(900), mib(700), 512 << 20));
        assert!(!early(mib(900), mib(890), 0));
        assert!(!early(mib(600), mib(900), 0) && !early(None, mib(1), 0));
    }

    #[test]
    fn a_call_of_git_has_a_bound_of_memory() {
        let stop = AtomicBool::new(false);
        let mut cmd = Pace::new(Duration::from_secs(20), &stop).git(&std::env::temp_dir());
        cmd.args([
            "-c",
            "alias.data=!prlimit --data -o SOFT --noheadings",
            "data",
        ]);
        let said = cmd.output().unwrap();
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        assert_eq!(said.trim(), memory().to_string());
    }

    #[test]
    fn a_call_reaches_no_other_repository() {
        let stop = AtomicBool::new(false);
        let mut cmd = Pace::new(Duration::from_secs(20), &stop).git(&std::env::temp_dir());
        let d = tehas_core::testdir::TestDir::new("stays-here");
        cmd.args(["-c", "protocol.allow=always", "ls-remote"]);
        let said = cmd.arg(d.path()).output().unwrap();
        let said = String::from_utf8_lossy(&said.stderr).into_owned();
        assert!(said.contains("transport 'file' not allowed"), "{said}");
    }

    #[test]
    fn a_small_host_gives_a_call_of_git_a_part_of_its_memory() {
        let mib = |text: &str| memory_on(Some(text)) >> 20;
        let host = |gib: u64| mib(&format!("MemFree: 1 kB\nMemTotal: {} kB\n", gib << 20));
        assert_eq!([8, 11, 15, 32, 128].map(host), [682, 938, 1280, 2048, 2048]);
        // One that does not say it is taken for a small one.
        for text in [
            "",
            "MemTotal: x kB\n",
            "MemTotal: 0 kB\n",
            "MemTotal: 9 MB\n",
        ] {
            assert_eq!(mib(text), host(8), "{text}");
        }
        assert_eq!(memory_on(None) >> 20, host(8));
    }

    #[test]
    fn a_call_that_met_its_memory_is_known_by_git_s_own_line() {
        let both = format!("one call of it may hold {} MiB", memory() >> 20);
        for (said, more) in [
            (
                "fatal: Out of memory, malloc failed (tried to allocate 3145729 bytes)",
                "4 MiB more",
            ),
            (
                "Rebasing (1/2)\nfatal: Out of memory, realloc failed\n",
                "more",
            ),
            (
                "error: Out of memory, malloc failed (tried to allocate 9 bytes)",
                "1 MiB more",
            ),
            ("fatal: mmap failed: Cannot allocate memory", "more"),
            ("error: inflate: out of memory", "more"),
        ] {
            let want = format!("git asked for {more}, and {both}");
            assert_eq!(needs_memory(said), Some(want), "{said}");
        }
        for other in [
            "",
            "error: could not apply 1234567... Out of memory, malloc failed",
            "Could not apply 1234567... fatal: Out of memory, ",
            "remote: fatal: Out of memory, malloc failed",
            "fatal: 'x' does not appear to be a git repository",
        ] {
            assert_eq!(needs_memory(other), None, "{other}");
        }
    }

    /// The pins win over the config, in git and in what it starts.
    #[test]
    fn a_call_and_what_it_starts_keep_the_pins() {
        let stop = AtomicBool::new(false);
        let pace = Pace::new(Duration::from_secs(20), &stop);
        let names: Vec<&str> = SPARING.iter().filter(|w| **w != "-c").copied().collect();
        for pin in names {
            let (key, value) = pin.split_once('=').unwrap();
            let mut cmd = pace.git(&std::env::temp_dir());
            cmd.env("GIT_CONFIG_COUNT", "1")
                .env("GIT_CONFIG_KEY_0", key)
                .env("GIT_CONFIG_VALUE_0", "77");
            let ask = format!("alias.ask=!{GIT_BIN} config --get {key}; echo $LC_ALL");
            let said = cmd.args(["-c", &ask, "ask"]).output().unwrap();
            let said = String::from_utf8_lossy(&said.stdout).into_owned();
            assert_eq!(said, format!("{value}\nC\n"), "{pin}");
        }
    }

    /// The settings of a newer git can name hooks, and each of them is turned off.
    #[test]
    fn a_call_has_the_pins_of_the_settings_it_reads() {
        let d = tehas_core::testdir::TestDir::new("named-hooks");
        let git = d.join("newer");
        let text = r#"#!/bin/sh
case " $* " in
  *" --version "*) echo git version 2.54.0;;
  *" config --name-only "*) [ "$1 $2" = "-C $REPO" ] && printf 'hook.a=b.command\0';;
  *) echo "$TEHAS_HOOK_OFF $*";;
esac
"#;
        let text = text.replace("$REPO", &d.display().to_string());
        tehas_core::testing::write_exe(&git, text).unwrap();
        let mut cmd = by(|p| Command::new(p), &git.display().to_string(), d.path());
        let said = cmd.arg("status").output().unwrap();
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        assert!(said.starts_with("false -C "), "{said}");
        let off = "--config-env=hook.a=b.enabled=TEHAS_HOOK_OFF ";
        assert!(said.contains(off), "{said}");
        assert!(said.contains(&git_pins::PINS.join(" ")), "{said}");
    }

    #[test]
    fn an_answer_past_its_bound_is_not_held() {
        let stop = AtomicBool::new(false);
        let pace = Pace::new(Duration::from_secs(60), &stop);
        let said = |script: &str, most| {
            let mut cmd = Command::new("timeout");
            cmd.args(["-k", "5", "20", "sh", "-c", script]);
            answered(cmd, most, &pace).unwrap()
        };
        let one = said("echo out; echo err >&2; exit 3", 4).unwrap();
        assert_eq!(
            (one.rc, &one.out[..], &one.err[..]),
            (3, &b"out\n"[..], &b"err\n"[..])
        );
        assert!(said("exec cat /dev/zero", 1000).is_none());
        let loud = said("head -c 300000 /dev/zero >&2", 10).unwrap();
        assert_eq!((loud.rc, loud.err.len() as u64), (0, KEPT_ERR));
    }

    /// A git that says nothing would be waited for to the end of its time.
    #[test]
    fn a_stop_ends_a_git_that_is_under_way_and_says_nothing() {
        // One that heeds a TERM, and one that has to be killed.
        for (trap, most) in [("", 2), ("trap '' TERM; ", 8)] {
            let stop = AtomicBool::new(false);
            let pace = Pace::new(Duration::from_secs(20), &stop);
            let mut cmd = pace.git(&std::env::temp_dir());
            let alias = format!("alias.wait=!{trap}while :; do sleep 0.1; done");
            cmd.args(["-c", &alias, "wait"]);
            let took = std::thread::scope(|s| {
                let call = s.spawn(|| {
                    let said = answered(cmd, 100, &pace);
                    (said.unwrap().map(|s| s.rc), Instant::now())
                });
                std::thread::sleep(Duration::from_millis(500));
                let asked = Instant::now();
                stop.store(true, Ordering::SeqCst);
                let (rc, ended) = call.join().unwrap();
                assert_ne!(rc, Some(0));
                ended.duration_since(asked)
            });
            assert!(took < Duration::from_secs(most), "{trap:?}: {took:?}");
        }
    }

    /// A helper of git that a TERM did not end holds the streams after git is gone.
    #[test]
    fn a_helper_that_outlives_the_time_is_ended() {
        let stop = AtomicBool::new(false);
        for (trap, most) in [("", 6), ("trap '' TERM; ", 10)] {
            let pace = Pace::new(Duration::ZERO, &stop);
            let mut cmd = Command::new("sh");
            cmd.args(["-c", &format!("({trap}sleep 20) & exit 3")]);
            let began = Instant::now();
            let said = answered(cmd, 100, &pace).unwrap().unwrap();
            assert_eq!(said.rc, 3);
            let took = began.elapsed();
            assert!(took < Duration::from_secs(most), "{trap:?}: {took:?}");
        }
    }

    /// A call whose time is over ends by its own `timeout`: the group is signalled
    /// [`STOP_GRACE`] later, and what heeds the signal has as long again.
    #[test]
    fn a_call_whose_time_is_over_has_its_grace_before_it_is_ended() {
        let stop = AtomicBool::new(false);
        let said = |script: &str| {
            let pace = Pace::new(Duration::ZERO, &stop);
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            let said = answered(cmd, 100, &pace).unwrap().unwrap();
            (said.rc, String::from_utf8(said.out).unwrap())
        };
        let own = said("trap 'echo cut; exit 1' TERM; sleep 1; echo whole");
        assert_eq!(own, (0, "whole\n".to_string()));
        let trap = "trap 'sleep 1; echo left; exit 0' TERM";
        let left = said(&format!("{trap}; while :; do sleep 0.1; done"));
        assert_eq!(left, (0, "left\n".to_string()));
        assert_eq!(said("sleep 20").0, NO_STATUS);
    }

    /// Nor is the listing of a tree read on.
    #[test]
    fn a_stop_ends_a_listing_that_hangs() {
        let stop = AtomicBool::new(true);
        let pace = Pace::new(Duration::from_secs(20), &stop);
        let mut child = Command::new("sleep")
            .arg("20")
            .stdout(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        let began = Instant::now();
        let (said, ended, _) = watched(&mut child, &pace, None, |child| {
            let out = child.stdout.take().unwrap();
            counted(BufReader::new(out), Room::OWN, 0, || true)
        });
        assert!(began.elapsed() < Duration::from_secs(8));
        assert!(said.is_ok() && !ended.unwrap().success());
    }
}
