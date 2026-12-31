//! The commands a plugin's fetch runs, behind one seam so the tests answer
//! for git. [`Host`] runs them; a test's [`Exec`] records them and says what
//! each answered. Here too are the fixed settings of a read of a clone
//! ([`local_git`]) and the blob reader ([`Blobs`]), which the narrow view
//! and the core's answers to a run's `git.*` calls share, so the rules of a
//! fixed git run are written once.

use crate::broken_off;
use crate::call::AFTER;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};
use tehas_ports::Secret;

/// How a command's git is given the host's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Git {
    /// Not git: the environment as it is.
    No,
    /// The fetch: no `GIT_*` of the environment, and no prompt, so only the
    /// host's own config, with its credential helper, speaks for it, unless
    /// the command is lent an account. No redirect of the address it asks is
    /// followed, whatever that config allows for it.
    Fetch,
    /// A read of the repository: no config of the host or the system
    /// but a file the repository's own includes, and the settings of
    /// [`PINNED`] over the repository's own, so no program those settings
    /// name runs, and nothing is fetched.
    Local,
    /// A question to a repository as nobody, or with the account the command
    /// is lent alone: no config of the host, the
    /// system or a repository, no account from a `.netrc` or a program that
    /// is asked for one, and no prompt.
    Stranger,
}

/// An account for one repository, lent to the git of one command. It goes by
/// the environment, never by the argv, and git sends it to that address
/// alone.
#[derive(Clone, Debug)]
pub struct Lent {
    /// The repository's address, as the command's git is given it.
    url: String,
    /// The header git sends.
    header: Secret,
}

impl Lent {
    pub fn new(url: &str, user: &str, token: &Secret) -> Lent {
        let pair = format!("{user}:{}", token.expose());
        let pair = crate::file::base64(pair.as_bytes());
        Lent {
            url: url.to_string(),
            header: Secret::new(format!("Authorization: Basic {pair}")),
        }
    }

    /// git's settings for it, over the host's own. Those of `http` name the
    /// address, as git takes the closer name before the later setting: a
    /// redirect the host allows for the code host would carry the header on.
    /// Nothing else is tried when the repository refuses it, and nothing of
    /// git's runs on with it when the fetch has ended.
    fn settings(&self) -> [(String, &str); 7] {
        let http = |key: &str| format!("http.{}.{key}", self.url);
        [
            ("credential.helper".to_string(), ""),
            ("maintenance.auto".to_string(), "false"),
            (http("followRedirects"), "false"),
            (http("sslVerify"), "true"),
            (http("proactiveAuth"), "none"),
            (http("extraHeader"), ""),
            (http("extraHeader"), self.header.expose()),
        ]
    }
}

#[derive(Clone, Debug)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    pub git: Git,
    /// The repository a git that goes out asks.
    pub asks: Option<String>,
    /// The account it goes with, for [`Git::Fetch`] and [`Git::Stranger`].
    pub lent: Option<Lent>,
    /// What it may take, held while it runs.
    pub within: Option<Within>,
}

/// The bounds of one command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Within {
    /// When it has to have ended.
    pub until: Instant,
    /// The most bytes of its answer.
    pub most: usize,
}

/// The bound of [`Within`] that a command passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Late,
    Long,
}

impl Cmd {
    pub fn new(program: &str, args: Vec<String>) -> Cmd {
        Cmd {
            program: program.to_string(),
            args,
            git: Git::No,
            asks: None,
            lent: None,
            within: None,
        }
    }

    pub fn git(git: Git, args: Vec<String>) -> Cmd {
        Cmd {
            git,
            ..Cmd::new("git", args)
        }
    }

    /// The command as a person can give it to a shell, and as whom: without what stands in
    /// front of it and without git's settings. None where a word of it does not print as it is.
    pub fn by_hand(&self) -> Option<String> {
        let ahead = |w: &&String| {
            ["timeout", "env", "prlimit"].contains(&&***w)
                || w.starts_with("--")
                || w.contains('=')
                || w.bytes().all(|b| b.is_ascii_digit())
        };
        let mut words = std::iter::once(&self.program).chain(&self.args);
        let mut line = Vec::new();
        let first = words.find(|w| !ahead(w))?;
        for word in std::iter::once(first).chain(words) {
            if !word.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
                return None;
            }
            if self.git != Git::No && line.last().is_some_and(|last| last == "-c") {
                line.pop();
                continue;
            }
            let bare = |b: u8| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b);
            line.push(if !word.is_empty() && word.bytes().all(bare) {
                word.clone()
            } else {
                format!("'{}'", word.replace('\'', r"'\''"))
            });
        }
        // Another account, or none, gets another answer.
        let account = match (&self.lent, self.git) {
            (Some(_), _) => " and with the account of the adapter's app",
            (None, Git::Stranger) => " and without an account",
            (None, _) => "",
        };
        let line = crate::text::masked(&line.join(" "));
        Some(format!("by hand, as the user of tehas{account}: {line}"))
    }

    /// The command as one line, for a test or a log.
    pub fn line(&self) -> String {
        let mut words = vec![self.program.clone()];
        words.extend(self.args.iter().cloned());
        words.join(" ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Done {
    pub ok: bool,
    /// The program's exit code: None when it could not be started or a
    /// signal took it, which no answer of its own ever is.
    pub exit: Option<i32>,
    /// The signal that ended the program, where one did.
    pub signal: Option<i32>,
    pub out: Vec<u8>,
    /// What it said on standard error. A person reads [`Done::told`].
    pub said: Said,
    /// [`Cmd::by_hand`] of its command.
    pub by_hand: Option<String>,
    /// Why it failed, in the host's own words, where the host knows: shown
    /// whole, in place of `said`.
    pub why: Option<String>,
    /// The bound it was ended at. Nothing of its answer is kept then.
    pub over: Option<Over>,
}

/// The end of what a program said on standard error, looked at and never shown.
///
/// No text for a person is made of it but by [`Done::told`]. A program can cut its own words
/// or break off, or a helper of it can, and nobody sees it: curl holds a message in 256
/// bytes, git in 4096. The mask knows a value only whole, so it hides no part of one.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Said {
    words: String,
    /// Whether both of its streams were read to their end.
    ended: bool,
}

impl std::fmt::Debug for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

impl Done {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).trim_end().to_string()
    }

    /// The same with no command named, where its file is gone when a person reads why, or
    /// where it reads a clone whose own settings would count for that person.
    pub fn without_command(self) -> Done {
        Done {
            by_hand: None,
            ..self
        }
    }

    /// What it said on standard error, for a caller that decides by it and shows none of it.
    pub fn words_as_said(&self) -> &str {
        &self.said.words
    }

    /// Whether it is known to have said nothing: a program that it left running may still.
    pub fn silent(&self) -> bool {
        self.said.ended && self.said.words.is_empty()
    }

    /// Why it failed, as a person is told it: in the host's own words where the host knows,
    /// and else by the faults of a fixed list that it named, with the command to read the
    /// rest by.
    pub fn told(&self) -> String {
        if let Some(why) = &self.why {
            return why.clone();
        }
        let told = broken_off::told(self.said.words.as_bytes());
        match &self.by_hand {
            Some(line) => format!("{told}; {line}"),
            None => told,
        }
    }
}

pub trait Exec {
    fn run(&mut self, cmd: &Cmd) -> Done;

    /// Each command's end, in their order. The host runs them side by side,
    /// so together they take as long as the slowest.
    fn run_all(&mut self, cmds: &[Cmd]) -> Vec<Done> {
        cmds.iter().map(|c| self.run(c)).collect()
    }
}

/// The most of standard error held: a pack of a few kilobytes can make git say gigabytes.
const ERR_HELD: usize = 64 << 10;

/// The next `piece` behind `end`, of which [`ERR_HELD`] bytes at most stay.
fn hears(end: &mut Vec<u8>, piece: &[u8]) {
    let over = end.len().saturating_sub(ERR_HELD);
    end.drain(..over);
    end.extend_from_slice(piece);
}

/// The settings every local read runs with, over the repository's own
/// config. They are given as `GIT_CONFIG_COUNT`, which wins over every
/// config file, an included one too, as `-c` does; only a `-c` of the
/// argv wins over them. Each turns off a program a config can name, or
/// pins what an answer is read from:
const PINNED: [(&str, &str); 24] = [
    // No hook, no file system monitor and no attributes file the config
    // names.
    ("core.hooksPath", "/dev/null"),
    ("core.fsmonitor", "false"),
    ("core.attributesFile", "/dev/null"),
    // No pager, editor or prompt: empty, or `:`, is none.
    ("core.pager", ""),
    ("core.editor", ":"),
    ("sequence.editor", ":"),
    ("core.askPass", ""),
    // No external diff; the diff rows pass `--no-ext-diff` as well.
    ("diff.external", ""),
    // No signature is checked, and no checker could be run.
    ("log.showSignature", "false"),
    ("gpg.program", "/dev/null"),
    ("gpg.ssh.program", "/dev/null"),
    ("gpg.x509.program", "/dev/null"),
    // The root commit lists its paths.
    ("log.showRoot", "true"),
    // No transport: a fetch, a lazy one too, finds none allowed, and no
    // helper or command of one runs. A protocol's own setting wins over
    // `protocol.allow`, so each is named.
    ("credential.helper", ""),
    ("core.sshCommand", ""),
    // git keeps the first `core.gitProxy` it reads, the clone's own: the
    // protocol pins keep the proxy out.
    ("core.gitProxy", "none"),
    ("protocol.allow", "never"),
    ("protocol.file.allow", "never"),
    ("protocol.git.allow", "never"),
    ("protocol.ssh.allow", "never"),
    ("protocol.http.allow", "never"),
    ("protocol.https.allow", "never"),
    ("protocol.ext.allow", "never"),
    ("protocol.fd.allow", "never"),
];

/// The [`Command`] of `cmd`: a git run loses the environment's `GIT_*`
/// and gets no prompt. A local read gets no config of the host's or the
/// system's, [`PINNED`] over the repository's own, no protocol at all
/// (`GIT_ALLOW_PROTOCOL` empty, which no config overrides) and no lazy
/// fetch of a missing object.
pub fn command(cmd: &Cmd) -> Command {
    let mut c = Command::new(&cmd.program);
    c.args(&cmd.args).stdin(Stdio::null());
    if cmd.git != Git::No {
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("GIT_") {
                c.env_remove(&k);
            }
        }
        // Its words are read, so they are the ones it is written with.
        c.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C");
    }
    if cmd.git == Git::Stranger {
        // git reads `.netrc` under HOME with every config off, asks
        // SSH_ASKPASS for https too unless GIT_ASKPASS is set, and takes the
        // config of a repository it stands in.
        c.env_remove("SSH_ASKPASS")
            .env("GIT_ASKPASS", "")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_DIR", "/dev/null")
            .env("HOME", "/dev/null");
    }
    if let (Git::Fetch | Git::Stranger, Some(lent)) = (cmd.git, &cmd.lent) {
        // No program is asked for an account in its place, and no trace that
        // the host's config names writes it down.
        c.env_remove("SSH_ASKPASS").env("GIT_ASKPASS", "");
        for trace in ["GIT_TRACE2", "GIT_TRACE2_EVENT", "GIT_TRACE2_PERF"] {
            c.env(trace, "0");
        }
        settings(&mut c, &lent.settings());
    } else if let (Git::Fetch, Some(url)) = (cmd.git, &cmd.asks) {
        // The general setting on the command line loses to one that the
        // host's config has for the address.
        settings(&mut c, &[(format!("http.{url}.followRedirects"), "false")]);
    }
    if cmd.git == Git::Local {
        c.env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_NO_LAZY_FETCH", "1");
        settings(&mut c, &PINNED);
        #[cfg(test)]
        record(&c);
    }
    c
}

/// Gives git `all` by the environment, over every config file.
fn settings(c: &mut Command, all: &[(impl AsRef<str>, &str)]) {
    c.env("GIT_CONFIG_COUNT", all.len().to_string());
    for (i, (key, value)) in all.iter().enumerate() {
        c.env(format!("GIT_CONFIG_KEY_{i}"), key.as_ref())
            .env(format!("GIT_CONFIG_VALUE_{i}"), value);
    }
}

/// The next piece of a stream, without waiting: `poll` said that there is something, or
/// that it is closed. Nothing where it is closed, and then the stream goes too.
fn piece<'b>(from: &mut Option<impl Read>, buf: &'b mut [u8]) -> io::Result<&'b [u8]> {
    let read = from.as_mut().map_or(Ok(0), |from| from.read(buf));
    match read {
        Ok(0) => *from = None,
        Ok(n) => return Ok(&buf[..n]),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
        Err(e) => return Err(e),
    }
    Ok(&[])
}

/// Why an answer is none, though the program ended well.
const HELD: &str = "a program that it left running holds its answer, which may not be whole";

/// How often a program is looked at while it says nothing.
const LOOK: Duration = Duration::from_millis(50);

/// The most that is taken of standard error at once.
const ERR_READ: usize = 16 << 10;

/// Which of the two streams have something to read or are closed, `wait` at most.
fn ready<A: AsFd, B: AsFd>(
    out: Option<&A>,
    err: Option<&B>,
    wait: Duration,
) -> io::Result<(bool, bool)> {
    let wait = Timespec::try_from(wait).map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut fds: Vec<PollFd> = Vec::with_capacity(2);
    fds.extend(out.map(|fd| PollFd::new(fd, PollFlags::IN)));
    fds.extend(err.map(|fd| PollFd::new(fd, PollFlags::IN)));
    match poll(&mut fds, Some(&wait)) {
        Ok(_) => {}
        Err(rustix::io::Errno::INTR) => return Ok((false, false)),
        Err(e) => return Err(e.into()),
    }
    let mut said = fds.iter().map(|fd| !fd.revents().is_empty());
    let first = out.is_some() && said.next().unwrap_or(false);
    Ok((first, err.is_some() && said.next().unwrap_or(false)))
}

/// The answer of a program and what it said on standard error, or the bound that it passed.
type Heard = Result<(Vec<u8>, Said), Over>;

/// Both streams of a program, each until it is closed.
type Pipes = (Option<ChildStdout>, Option<ChildStderr>);

/// Both streams of `child`, side by side: a program waits when either pipe is full. They
/// are read until both are closed, or until the program has ended and [`AFTER`] is over:
/// what it left running may hold them for as long as it likes. What the program itself
/// said is in the pipes when it ends. Of the answer no more is held than `within` lets,
/// and of standard error the end, as [`hears`] has it.
///
/// Err also where a program that ended well left its answer open to another one: nobody
/// can say whether it is whole, so no caller gets it. One that failed keeps its status.
///
/// At a bound the pipes are still open: who called ends the program first.
fn heard(child: &mut Child, pipes: &mut Pipes, within: Option<Within>) -> io::Result<Heard> {
    let (out, err) = pipes;
    let (mut got, mut end) = (Vec::new(), Vec::new());
    let mut buf = vec![0; 64 << 10];
    let (mut ended, mut looked) = (None, Instant::now());
    while out.is_some() || err.is_some() {
        let left = within.map(|w| w.until.saturating_duration_since(Instant::now()));
        if left.is_some_and(|left| left.is_zero()) {
            // It ended in time with a whole answer, and another program has its errors.
            if out.is_none() && child.try_wait()?.is_some() {
                break;
            }
            return Ok(Err(Over::Late));
        }
        let wait = left.map_or(LOOK, |left| left.min(LOOK));
        let (answers, says) = ready(out.as_ref(), err.as_ref(), wait)?;
        if answers {
            got.extend_from_slice(piece(out, &mut buf)?);
            if within.is_some_and(|w| got.len() > w.most) {
                return Ok(Err(Over::Long));
            }
        }
        if says {
            hears(&mut end, piece(err, &mut buf[..ERR_READ])?);
        }
        if ended.is_none() && looked.elapsed() >= LOOK {
            ended = child.try_wait()?.map(|status| (Instant::now(), status));
            looked = Instant::now();
        }
        let Some((_, status)) = ended.filter(|(at, _)| at.elapsed() >= AFTER) else {
            continue;
        };
        if status.success() && out.is_some() {
            return Err(io::Error::other(HELD));
        }
        break;
    }
    let said = Said {
        words: String::from_utf8_lossy(&end).trim_end().to_string(),
        ended: out.is_none() && err.is_none(),
    };
    Ok(Ok((got, said)))
}

/// Whether `child` ends by `until`.
fn ends(child: &mut Child, until: Instant) -> io::Result<bool> {
    // Most end with their answer, and a commit is read by thousands of them.
    let mut nap = Duration::from_micros(20);
    while child.try_wait()?.is_none() {
        if Instant::now() >= until {
            return Ok(false);
        }
        std::thread::sleep(nap);
        nap = (nap * 2).min(Duration::from_millis(1));
    }
    Ok(true)
}

/// The program run to its end, or to the bound it passes.
fn ran(mut c: Command, within: Option<Within>) -> io::Result<(ExitStatus, Heard)> {
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let mut pipes = (child.stdout.take(), child.stderr.take());
    let heard = heard(&mut child, &mut pipes, within);
    let mut heard = match heard {
        Ok(heard) => heard,
        Err(e) => {
            let _gone = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    };
    if let Some(Within { until, .. }) = within {
        // One that closed its answer can run on.
        if heard.is_ok() && !matches!(ends(&mut child, until), Ok(true)) {
            heard = Err(Over::Late);
        }
        if heard.is_err() {
            let _gone = child.kill();
        }
    }
    // Only now: a shell whose word the closed pipe ends begins its next.
    drop(pipes);
    Ok((child.wait()?, heard))
}

/// The host's own programs.
pub struct Host;

impl Exec for Host {
    fn run(&mut self, cmd: &Cmd) -> Done {
        let failed = |why: String, over| Done {
            why: Some(format!("{}: {why}", cmd.program)),
            over,
            ..Done::default()
        };
        let stopped = |over| failed("ended at its bound".to_string(), Some(over));
        if cmd.within.is_some_and(|w| Instant::now() >= w.until) {
            return stopped(Over::Late);
        }
        match ran(command(cmd), cmd.within) {
            Ok((_, Err(over))) => stopped(over),
            Ok((status, Ok((out, said)))) => Done {
                ok: status.success(),
                exit: status.code(),
                signal: status.signal(),
                out,
                said,
                by_hand: cmd.by_hand(),
                ..Done::default()
            },
            Err(e) => failed(e.to_string(), None),
        }
    }

    fn run_all(&mut self, cmds: &[Cmd]) -> Vec<Done> {
        std::thread::scope(|s| {
            let running: Vec<_> = cmds.iter().map(|c| s.spawn(|| Host.run(c))).collect();
            running
                .into_iter()
                .map(|r| {
                    r.join().unwrap_or_else(|_| Done {
                        why: Some("its run broke off".to_string()),
                        ..Done::default()
                    })
                })
                .collect()
        })
    }
}

/// git on the clone with its fixed settings, then `args`: no replaced
/// objects, no pager, the work tree the clone itself, `safe.directory` the
/// clone alone, and (by [`Git::Local`]) no config of the host or the
/// system and the settings of [`PINNED`]. The work tree is an option, not
/// a `-c core.worktree`, which the clone's own config overrides, so git
/// starts at the top of the clone and names every path from there. A
/// clone with no work tree is made its own by it: a row that reads the
/// work tree asks first.
pub fn local_git(clone: &Path, args: &[&str]) -> Cmd {
    let c = clone.display().to_string();
    let mut all = vec![
        "--no-replace-objects".to_string(),
        "--no-pager".to_string(),
        "-C".to_string(),
        c.clone(),
        "--work-tree=.".to_string(),
        "-c".to_string(),
        format!("safe.directory={c}"),
    ];
    all.extend(args.iter().map(|a| a.to_string()));
    Cmd::git(Git::Local, all)
}

/// `git cat-file --batch` on the clone: one blob at a time, streamed.
pub struct Blobs {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Blobs {
    pub fn open(clone: &Path) -> Result<Blobs, String> {
        let mut child = command(&local_git(clone, &["cat-file", "--batch"]))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot read the blobs: {e}"))?;
        let input = child.stdin.take();
        let output = child.stdout.take().map(BufReader::new);
        match (input, output) {
            (Some(i), Some(o)) => Ok(Blobs {
                child,
                input: Some(i),
                output: o,
            }),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                Err("the blob reader has no pipes".to_string())
            }
        }
    }

    /// The blob `object` into `to`. Ok(false): it is longer than `max`, and
    /// nothing of it was written. Err: not a blob, or git stopped.
    pub fn read(&mut self, object: &str, max: u64, to: &mut dyn Write) -> Result<bool, String> {
        let fail = |e: io::Error| format!("blob {object}: {e}");
        let input = self.input.as_mut().ok_or("the blob reader is closed")?;
        input
            .write_all(format!("{object}\n").as_bytes())
            .and_then(|()| input.flush())
            .map_err(fail)?;
        let mut head = String::new();
        self.output.read_line(&mut head).map_err(fail)?;
        let words: Vec<&str> = head.trim_end().split(' ').collect();
        let size = match words.as_slice() {
            [o, "blob", size] if *o == object => size.parse::<u64>().ok(),
            _ => None,
        }
        .ok_or_else(|| format!("{object} is not a blob"))?;
        let body = (&mut self.output).take(size);
        let kept = size <= max;
        let copied = if kept {
            io::copy(&mut { body }, to)
        } else {
            io::copy(&mut { body }, &mut io::sink())
        }
        .map_err(fail)?;
        let mut end = [0u8; 1];
        self.output.read_exact(&mut end).map_err(fail)?;
        if copied != size || end != *b"\n" {
            return Err(format!("blob {object} cut short"));
        }
        Ok(kept)
    }
}

impl Drop for Blobs {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(any(test, feature = "testing"))]
pub mod fake {
    //! An [`Exec`] that answers from a list: the first rule whose words the
    //! command's line holds answers it, and a command no rule names fails.

    use super::*;

    #[derive(Default)]
    pub struct Fake {
        /// What a line holds, the answer, and how many more times it gives
        /// it: None, always.
        pub rules: Vec<(String, Done, Option<u32>)>,
        pub ran: Vec<String>,
    }

    pub fn ok(out: &str) -> Done {
        Done {
            ok: true,
            exit: Some(0),
            out: out.as_bytes().to_vec(),
            ..Done::default()
        }
    }

    /// What a program said that has ended.
    pub fn said(words: &str) -> Said {
        Said {
            words: words.to_string(),
            ended: true,
        }
    }

    pub fn fails(err: &str) -> Done {
        Done {
            said: said(err),
            ..Done::default()
        }
    }

    /// A command that was ended at a bound.
    pub fn stopped(over: Over) -> Done {
        Done {
            over: Some(over),
            ..Done::default()
        }
    }

    /// A command that answered this exit code, with these words: 0 is ok
    /// and every other code is not. Where a rule's answer is read from
    /// the code alone, a law gives it here.
    pub fn exited(exit: i32, out: &str, err: &str) -> Done {
        Done {
            ok: exit == 0,
            exit: Some(exit),
            out: out.as_bytes().to_vec(),
            said: said(err),
            ..Done::default()
        }
    }

    impl Fake {
        pub fn new() -> Fake {
            Fake::default()
        }

        /// A rule first in the list, so it answers before the ones given
        /// earlier.
        pub fn on(&mut self, holds: &str, done: Done) -> &mut Fake {
            self.rules.insert(0, (holds.to_string(), done, None));
            self
        }

        /// [`Fake::on`] for the next `n` lines that hold it only.
        pub fn times(&mut self, holds: &str, done: Done, n: u32) -> &mut Fake {
            self.rules.insert(0, (holds.to_string(), done, Some(n)));
            self
        }

        fn answer(&mut self, line: &str) -> Done {
            let rule = self
                .rules
                .iter_mut()
                .find(|(h, _, n)| line.contains(h.as_str()) && *n != Some(0));
            match rule {
                Some((_, d, n)) => {
                    if let Some(n) = n {
                        *n -= 1;
                    }
                    d.clone()
                }
                None => fails("no rule"),
            }
        }

        pub fn ran_any(&self, holds: &str) -> bool {
            self.ran.iter().any(|l| l.contains(holds))
        }

        /// Whether a command was run as the word that starts a command,
        /// not merely held somewhere in a line: a path of no interest
        /// cannot make this true. `timeout <n>` in front, and the sides
        /// of a `from | to`, are words of no interest either.
        pub fn ran_cmd(&self, cmd: &str) -> bool {
            self.ran.iter().any(|l| {
                l.split(" | ").any(|side| {
                    let mut words = side.split_whitespace();
                    if words.next() == Some("timeout") {
                        words.next();
                    }
                    words.next() == Some(cmd)
                })
            })
        }
    }

    impl Exec for Fake {
        fn run(&mut self, cmd: &Cmd) -> Done {
            let line = cmd.line();
            self.ran.push(line.clone());
            self.answer(&line)
        }
    }
}

/// A local read [`command`] made: its argv and the environment it set.
#[cfg(test)]
type Made = (Vec<String>, Vec<(String, Option<String>)>);

#[cfg(test)]
thread_local! {
    /// Every local read [`command`] made on this thread, for the sweep of
    /// the tests.
    static MADE: std::cell::RefCell<Vec<Made>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn record(c: &Command) {
    let text = |s: &std::ffi::OsStr| s.to_string_lossy().into_owned();
    let args = c.get_args().map(text).collect();
    let envs = c.get_envs().map(|(k, v)| (text(k), v.map(text))).collect();
    MADE.with(|m| m.borrow_mut().push((args, envs)));
}

/// What [`command`] made since the last take.
#[cfg(test)]
fn take_made() -> Vec<Made> {
    MADE.with(|m| m.take())
}

#[cfg(test)]
mod unshown_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// What a person is told of its words, without the command.
    fn told(done: &Done) -> String {
        done.clone().without_command().told()
    }

    fn shell(line: &str) -> Cmd {
        Cmd::new("sh", vec!["-c".into(), line.into()])
    }

    /// Whichever program said it and however it ended, and also a text that has every sign
    /// of a whole one. Who decides by the words has them as they came.
    #[test]
    fn nothing_of_what_a_program_says_is_shown() {
        for git in [Git::No, Git::Local, Git::Fetch, Git::Stranger] {
            for end in ["exit 0", "exit 1", "exit 128", "exit 137", "kill -KILL $$"] {
                let cmd = shell(&format!("echo 'fatal: first' >&2; {end}"));
                let done = Host.run(&Cmd { git, ..cmd });
                assert_eq!(told(&done), broken_off::NOT_SHOWN, "{git:?} {end}");
                assert_eq!(done.words_as_said(), "fatal: first", "{git:?} {end}");
            }
        }
        let done = Host.run(&shell(
            "echo \"no 'https://robot:madeUp01@git.example': Connection refused\" >&2; exit 1",
        ));
        assert_eq!(told(&done), "Connection refused (rest hidden)");
        assert!(!format!("{:?}", done.said).contains("madeUp"));
    }

    /// The real ones that cut their own words: curl holds a message in 256 bytes, git in
    /// 4096, and each ends the line itself. curl fails here before it asks anybody.
    #[test]
    fn no_piece_of_a_value_is_shown_where_a_program_cuts_its_own_words() {
        let value = "madeUp0123456789".repeat(16);
        let proxy = format!("https_proxy=bogus://robot:{value}@proxy.example:1");
        let curl = [
            "60",
            "env",
            &proxy,
            "curl",
            "-q",
            "--silent",
            "--show-error",
            "--fail",
            "https://a.invalid/x",
        ];
        let lines = format!("{value}\n").repeat(40);
        let git = ["cat-file", "-e", &lines].map(String::from).to_vec();
        for cmd in [
            Cmd::new("timeout", curl.map(String::from).to_vec()),
            Cmd::git(Git::Local, git),
        ] {
            let done = Host.run(&cmd);
            assert!(
                done.words_as_said().contains("madeUp"),
                "it says none of it"
            );
            let told = done.told();
            assert!(!done.ok && !told.contains("madeUp"), "{told}");
        }
    }

    /// A person reads the command that says the rest: git's own settings and what stands in
    /// front of it left out, as a shell takes it, or none.
    #[test]
    fn the_command_is_named_as_a_person_can_give_it() {
        use crate::testing::GIT_BIN;
        let by_hand = |git, program: &str, args: &[&str]| {
            let args = args.iter().map(|a| a.to_string()).collect();
            Cmd {
                git,
                ..Cmd::new(program, args)
            }
            .by_hand()
        };
        let args = [
            "10",
            "env",
            "LC_ALL=C",
            "prlimit",
            "--core=0",
            GIT_BIN,
            "--git-dir=/x/store",
            "-c",
            "protocol.allow=never",
            "ls-tree",
            "c0ffee",
            "--",
            "a $(b) 'c'",
            "",
        ];
        let want = r"--git-dir=/x/store ls-tree c0ffee -- 'a $(b) '\''c'\''' ''";
        let want = format!("by hand, as the user of tehas: {GIT_BIN} {want}");
        assert_eq!(by_hand(Git::Local, "timeout", &args), Some(want));
        assert_eq!(
            by_hand(Git::No, "sh", &["-c", "x"]).as_deref(),
            Some("by hand, as the user of tehas: sh -c x")
        );
        let told = by_hand(
            Git::Local,
            GIT_BIN,
            &["ls-remote", "https://robot:madeUp01@git.example/a"],
        );
        assert!(told.is_some_and(|told| !told.contains("madeUp01")));
        for odd in ["a\x1b[2J", "a\nb", "\u{202e}a"] {
            assert_eq!(
                by_hand(Git::Local, GIT_BIN, &["show", odd]),
                None,
                "{odd:?}"
            );
        }
        let done = Host.run(&shell("echo no >&2; exit 1"));
        let want = "its own words are not shown; by hand, as the user of tehas: sh -c 'echo no >&2; exit 1'";
        assert_eq!(done.told(), want);
        let mut asks = Cmd::git(Git::Stranger, vec!["ls-remote".into()]);
        let whose = |cmd: &Cmd| cmd.by_hand().unwrap();
        assert!(whose(&asks).contains("without an account: "));
        asks.lent = Some(Lent::new(
            "https://h.example/a",
            "u",
            &Secret::new("madeUp01"),
        ));
        assert!(whose(&asks).contains("the account of the adapter's app: "));
        let gone = Host.run(&Cmd::new("/nonexistent/x", vec![]));
        assert!(gone.told().starts_with("/nonexistent/x: "), "{gone:?}");
    }

    #[test]
    fn the_end_of_what_a_program_says_is_kept_and_the_rest_is_never_held() {
        let mut end = Vec::new();
        for _ in 0..4096 {
            hears(&mut end, &[b'x'; ERR_READ]);
        }
        hears(&mut end, b"\nfatal: last");
        assert!(end.ends_with(b"x\nfatal: last"));
        assert!(end.len() >= ERR_HELD && end.capacity() < 256 << 10);
        // Both pipes are read at once, past what either holds.
        let both = "head -c 1000000 /dev/zero >&2; head -c 1000000 /dev/zero; echo e >&2; exit 3";
        let done = Host.run(&shell(both));
        assert_eq!((done.out.len(), done.exit), (1_000_000, Some(3)));
        assert_eq!(told(&done), broken_off::NOT_SHOWN);
        assert!(done.words_as_said().ends_with("\0e"));
    }

    /// What the program said is read to its end also where it has ended before the first
    /// read, and more of it is in the pipe than one read takes.
    #[test]
    fn what_is_in_the_pipe_when_the_program_has_ended_is_read_to_its_end() {
        use rustix::process::{waitid, Pid, WaitId, WaitIdOptions};
        let says = "read go; head -c 300000 /dev/zero; printf why >&2; exit 3";
        let mut child = Command::new("sh")
            .args(["-c", says])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Room for all of it, so that it ends with nobody reading.
        rustix::pipe::fcntl_setpipe_size(child.stdout.as_ref().unwrap(), 512 << 10).unwrap();
        child.stdin.take().unwrap().write_all(b"go\n").unwrap();
        let ended = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
        waitid(WaitId::Pid(Pid::from_child(&child)), ended).unwrap();
        let mut pipes = (child.stdout.take(), child.stderr.take());
        let (out, said) = heard(&mut child, &mut pipes, None).unwrap().unwrap();
        assert_eq!((out.len(), &*said.words), (300_000, "why"));
        assert_eq!(child.wait().unwrap().code(), Some(3));
    }

    /// A read that a signal broke off is asked again, and any other failure is told:
    /// taken for a break too, it would be asked for ever.
    #[test]
    fn a_read_that_fails_is_told_and_one_that_was_broken_off_is_not() {
        struct Fails(io::ErrorKind);
        impl Read for Fails {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(self.0.into())
            }
        }
        let mut buf = [0; 8];
        let mut broken_off = Some(Fails(io::ErrorKind::Interrupted));
        assert!(piece(&mut broken_off, &mut buf).unwrap().is_empty());
        assert!(broken_off.is_some(), "it is read on");
        let mut failed = Some(Fails(io::ErrorKind::BrokenPipe));
        let why = piece(&mut failed, &mut buf).unwrap_err();
        assert_eq!(why.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn a_git_command_loses_the_git_variables_and_a_read_the_hosts_config() {
        let fetch = command(&Cmd::git(Git::Fetch, vec!["version".into()]));
        let envs: Vec<_> = fetch.get_envs().collect();
        assert!(envs.contains(&("GIT_TERMINAL_PROMPT".as_ref(), Some("0".as_ref()))));
        // Removed (None) when the caller has it set, never given a value.
        assert!(!envs
            .iter()
            .any(|(k, v)| *k == "GIT_CONFIG_GLOBAL" && v.is_some()));
        let read = command(&Cmd::git(Git::Local, vec!["version".into()]));
        let envs: Vec<_> = read.get_envs().collect();
        assert!(envs.contains(&("GIT_CONFIG_GLOBAL".as_ref(), Some("/dev/null".as_ref()))));
        assert!(envs.contains(&("GIT_CONFIG_NOSYSTEM".as_ref(), Some("1".as_ref()))));
        // A fetch keeps the host's own config, its protocols and helpers.
        let fetch = command(&Cmd::git(Git::Fetch, vec!["version".into()]));
        assert!(!fetch
            .get_envs()
            .any(|(k, v)| k == "GIT_CONFIG_COUNT" && v.is_some()));
    }

    #[test]
    fn a_question_as_nobody_takes_no_account_and_no_config_from_the_host() {
        let ask = command(&Cmd::git(Git::Stranger, vec!["version".into()]));
        let envs: Vec<_> = ask.get_envs().collect();
        for (key, value) in [
            ("GIT_TERMINAL_PROMPT", Some("0")),
            ("GIT_ASKPASS", Some("")),
            ("SSH_ASKPASS", None),
            ("GIT_CONFIG_NOSYSTEM", Some("1")),
            ("GIT_CONFIG_GLOBAL", Some("/dev/null")),
            ("GIT_DIR", Some("/dev/null")),
            ("HOME", Some("/dev/null")),
        ] {
            assert!(
                envs.contains(&(key.as_ref(), value.map(|v| v.as_ref()))),
                "{key}"
            );
        }
        // The fetch keeps the host's home, with its config and its account.
        let fetch = command(&Cmd::git(Git::Fetch, vec!["version".into()]));
        assert!(!fetch.get_envs().any(|(k, _)| k == "HOME"));
    }

    #[test]
    fn an_account_goes_by_the_environment_to_its_address_alone_and_is_never_shown() {
        let token = Secret::new("test-token");
        let url = "https://h.example/a/b";
        for (git, given) in [
            (Git::Fetch, true),
            (Git::Stranger, true),
            (Git::Local, false),
        ] {
            let cmd = Cmd {
                lent: Some(Lent::new(url, "test-u", &token)),
                ..Cmd::git(git, vec!["version".into()])
            };
            let made = command(&cmd);
            let env = |key: &str| {
                let mut all = made.get_envs();
                let got = all.find(|(k, _)| *k == key).and_then(|(_, v)| v);
                got.map(|v| v.to_string_lossy().into_owned())
            };
            let header = "Authorization: Basic dGVzdC11OnRlc3QtdG9rZW4=";
            if given {
                assert_eq!(env("GIT_CONFIG_COUNT").as_deref(), Some("7"));
                for (n, key, value) in [
                    (0, "credential.helper", ""),
                    (1, "maintenance.auto", "false"),
                    (2, "http.https://h.example/a/b.followRedirects", "false"),
                    (3, "http.https://h.example/a/b.sslVerify", "true"),
                    (4, "http.https://h.example/a/b.proactiveAuth", "none"),
                    (5, "http.https://h.example/a/b.extraHeader", ""),
                    (6, "http.https://h.example/a/b.extraHeader", header),
                ] {
                    assert_eq!(env(&format!("GIT_CONFIG_KEY_{n}")).as_deref(), Some(key));
                    let got = env(&format!("GIT_CONFIG_VALUE_{n}"));
                    assert_eq!(got.as_deref(), Some(value));
                }
                assert_eq!(env("GIT_ASKPASS").as_deref(), Some(""));
                for trace in ["GIT_TRACE2", "GIT_TRACE2_EVENT", "GIT_TRACE2_PERF"] {
                    assert_eq!(env(trace).as_deref(), Some("0"), "{trace}");
                }
            } else {
                assert!(!made.get_envs().any(|(_, v)| v == Some(header.as_ref())));
            }
            assert!(!made
                .get_args()
                .any(|a| a.to_string_lossy().contains("dGVzd")));
            let shown = format!("{cmd:?} {}", cmd.line());
            assert!(
                !shown.contains("test-token") && !shown.contains("dGVzd"),
                "{shown}"
            );
        }
    }

    #[test]
    fn the_host_runs_commands_side_by_side_and_keeps_their_order() {
        let say = |after: &str, word: &str| {
            let line = format!("sleep {after}; echo {word}");
            Cmd::new("sh", vec!["-c".into(), line])
        };
        // Each waits for a file that only the other one makes.
        let dir = std::env::temp_dir().join(format!("tehas-exec-all-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let meet = |mine: &str, other: &str| {
            let d = dir.display();
            let line = format!(
                "touch {d}/{mine}; for i in $(seq 200); do [ -e {d}/{other} ] && echo {mine} && exit 0; sleep 0.05; done; exit 1"
            );
            Cmd::new("sh", vec!["-c".into(), line])
        };
        let met = Host.run_all(&[meet("a", "b"), meet("b", "a")]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((met[0].text(), met[1].text()), ("a".into(), "b".into()));
        let two = Host.run_all(&[say("0.2", "slow"), say("0", "fast")]);
        assert_eq!(
            (two[0].text(), two[1].text()),
            ("slow".into(), "fast".into())
        );
        assert!(Host.run_all(&[]).is_empty());
    }

    /// A clone of two commits whose work tree changes a file, in a new
    /// directory under the temporary one, removed when dropped.
    struct Clone(std::path::PathBuf);

    impl Drop for Clone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn clone() -> Clone {
        let dir = std::env::temp_dir().join(format!("tehas-exec-sweep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        let clone = Clone(dir);
        let git = |args: &[&str]| {
            let out = crate::testing::git()
                .arg("-C")
                .arg(&clone.0)
                .args(["-c", "user.name=A", "-c", "user.email=a@example.invalid"])
                .args(args)
                .output()
                .expect("git runs");
            assert!(out.status.success(), "{args:?}: {out:?}");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&["init", "-q", "-b", "main"]);
        for text in ["one\n", "two\n"] {
            std::fs::write(clone.0.join("a.txt"), text).expect("a file");
            git(&["add", "-A"]);
            git(&["commit", "-q", "-m", "A commit"]);
        }
        let head = git(&["rev-parse", "HEAD"]);
        git(&["update-ref", "refs/remotes/origin/main", &head]);
        git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ]);
        std::fs::write(clone.0.join("a.txt"), "three\n").expect("a file");
        clone
    }

    /// Law: every git run the answers to a run's `git.*` calls make, the
    /// blob reader's too, is made by [`command`] with the settings of
    /// [`local_git`], no config of the host or the system, no protocol,
    /// no lazy fetch and every setting of [`PINNED`]; a log asks for no
    /// signature.
    #[test]
    fn every_git_run_of_the_answers_carries_the_pinned_settings() {
        use crate::plugin::channel::{Reply, Request};
        use crate::plugin::gitcall::respond;
        use crate::plugin::narrow::Rules;
        let c = clone();
        let run = String::from_utf8(Host.run(&local_git(&c.0, &["rev-parse", "HEAD"])).out)
            .expect("text")
            .trim()
            .to_string();
        let blob = String::from_utf8(Host.run(&local_git(&c.0, &["rev-parse", "HEAD:a.txt"])).out)
            .expect("text")
            .trim()
            .to_string();
        let rules = Rules::new(&[]).expect("the rules");
        let s = |t: &str| t.to_string();
        let requests = [
            Request::Head,
            Request::DefaultBranch,
            Request::Diff {
                base: s("HEAD~1"),
                head: s("HEAD"),
            },
            Request::Show {
                rev: s("HEAD"),
                path: s("a.txt"),
            },
            Request::Tree {
                rev: s("HEAD"),
                path: s(""),
            },
            Request::Blob { sha: blob },
            Request::IsAncestor {
                ancestor: s("HEAD~1"),
                rev: s("HEAD"),
            },
            Request::Status,
            Request::Log {
                rev: s("HEAD"),
                path: Some(s("a.txt")),
                max: 5,
            },
            Request::Files { rev: s("HEAD") },
        ];
        take_made();
        for request in &requests {
            let reply = respond(&c.0, &run, &rules, request);
            assert!(matches!(reply, Reply::Answer(_)), "{request:?}: {reply:?}");
            let made = take_made();
            assert!(!made.is_empty(), "{request:?} made no git run");
            for (args, envs) in made {
                let set = |k: &str, v: &str| {
                    envs.iter()
                        .any(|(ek, ev)| ek == k && ev.as_deref() == Some(v))
                };
                let at = c.0.display().to_string();
                assert_eq!(
                    args[..5],
                    [
                        s("--no-replace-objects"),
                        s("--no-pager"),
                        s("-C"),
                        at.clone(),
                        s("--work-tree=.")
                    ],
                    "{args:?}"
                );
                assert_eq!(args[5..7], [s("-c"), format!("safe.directory={at}")]);
                for (k, v) in [
                    ("GIT_CONFIG_NOSYSTEM", "1"),
                    ("GIT_CONFIG_GLOBAL", "/dev/null"),
                    ("GIT_ALLOW_PROTOCOL", ""),
                    ("GIT_NO_LAZY_FETCH", "1"),
                    ("GIT_TERMINAL_PROMPT", "0"),
                ] {
                    assert!(set(k, v), "{args:?} lacks {k}");
                }
                assert!(set("GIT_CONFIG_COUNT", &PINNED.len().to_string()));
                for (i, (k, v)) in PINNED.iter().enumerate() {
                    assert!(set(&format!("GIT_CONFIG_KEY_{i}"), k), "{args:?} lacks {k}");
                    assert!(set(&format!("GIT_CONFIG_VALUE_{i}"), v), "{args:?}: {k}");
                }
                if args.iter().any(|a| a == "log") {
                    assert!(args.iter().any(|a| a == "--no-show-signature"), "{args:?}");
                }
            }
        }
    }

    #[test]
    fn the_host_says_when_a_program_cannot_be_run() {
        assert!(!Host.run(&Cmd::new("/nonexistent/x", vec![])).ok);
    }

    #[test]
    fn the_host_carries_the_exit_code_and_none_for_a_program_that_never_started() {
        let started = Host.run(&Cmd::new("/bin/true", vec![]));
        assert!(started.ok);
        assert_eq!(started.exit, Some(0), "the code the program answered with");
        let failed = Host.run(&Cmd::new("/bin/false", vec![]));
        assert!(!failed.ok);
        assert_eq!(failed.exit, Some(1), "its own refusal is its code");
        let gone = Host.run(&Cmd::new("/nonexistent/x", vec![]));
        assert_eq!(gone.exit, None, "a program that never started has no code");
        let killed = Host.run(&shell("kill -KILL $$"));
        assert_eq!((killed.exit, killed.signal), (None, Some(9)));
        assert_eq!((failed.signal, gone.signal), (None, None));
    }

    fn sh(line: String, within: Within) -> Done {
        Host.run(&Cmd {
            within: Some(within),
            ..Cmd::new("sh", vec!["-c".into(), line])
        })
    }

    fn in_time(most: usize) -> Within {
        Within {
            until: Instant::now() + Duration::from_secs(60),
            most,
        }
    }

    /// Ended while it writes, not measured once it is held: the program does
    /// not come to its next word.
    #[test]
    fn an_answer_past_its_size_ends_the_program_while_it_writes() {
        let d = crate::testdir::TestDir::new("exec-long");
        let after = d.join("after");
        let line = format!("head -c 5000000 /dev/zero; : >'{}'", after.display());
        let done = sh(line, in_time(100_000));
        assert_eq!((done.over, done.ok), (Some(Over::Long), false));
        assert!(done.out.is_empty() && !after.exists());
        let whole = sh("head -c 100000 /dev/zero".into(), in_time(100_000));
        assert_eq!((whole.over, whole.out.len()), (None, 100_000));
    }

    /// The same at its time, for a program that is still writing then.
    #[test]
    fn a_program_ended_at_its_time_does_not_come_to_its_next_word() {
        let d = crate::testdir::TestDir::new("exec-late");
        let after = d.join("after");
        let words = "(while echo x; do sleep 0.01; done)";
        let until = Instant::now() + Duration::from_millis(300);
        let line = format!("{words}; : >'{}'", after.display());
        let done = sh(
            line,
            Within {
                until,
                most: 100_000,
            },
        );
        assert_eq!((done.over, done.ok), (Some(Over::Late), false));
        assert!(!after.exists());
    }

    #[test]
    fn a_program_ends_at_its_time_also_when_it_has_closed_its_answer() {
        for line in ["exec sleep 40", "exec sleep 40 >&-"] {
            let begun = Instant::now();
            let until = begun + Duration::from_millis(300);
            let done = sh(line.into(), Within { until, most: 1 });
            assert_eq!((done.over, done.ok), (Some(Over::Late), false), "{line}");
            assert!(begun.elapsed() < Duration::from_secs(20), "{line}");
        }
    }

    /// What a program left running holds nobody up, on either stream, with a limit and
    /// without one, and what the program itself said is there.
    #[test]
    fn what_a_program_left_running_is_not_waited_for() {
        let begun = Instant::now();
        let left = [
            "sleep 90 & echo out; echo why >&2; exit 3",
            "sleep 90 >/dev/null & echo out; echo why >&2; exit 3",
            "sleep 90 2>/dev/null & echo out; echo why >&2; exit 3",
            "for i in $(seq 900); do echo more >&2; sleep 0.1; done & echo out; exit 3",
        ];
        let mut cmds = Vec::new();
        for line in left {
            let bare = Cmd::new("sh", vec!["-c".into(), line.into()]);
            let within = Some(in_time(100));
            cmds.extend([bare.clone(), Cmd { within, ..bare }]);
        }
        for (done, cmd) in Host.run_all(&cmds).iter().zip(&cmds) {
            let line = cmd.line();
            assert_eq!((done.exit, done.over), (Some(3), None), "{line}: {done:?}");
            assert_eq!(done.text(), "out", "{line}");
            assert_eq!(told(done), broken_off::NOT_SHOWN, "{line}");
            let words = done.words_as_said();
            assert!(words.contains("why") || words.contains("more"), "{line}");
        }
        // One that ended well: its answer counts where nobody else holds it, and is none
        // where another program may still add to it. One that ends soon after is waited for.
        let well = |line: &str| Cmd::new("sh", vec!["-c".into(), line.into()]);
        let held = Host.run_all(&[
            well("sleep 90 >/dev/null & echo out"),
            well("sleep 90 2>/dev/null & echo out"),
            well("{ sleep 0.3; echo late; } & echo out"),
        ]);
        assert_eq!((held[0].ok, held[0].text()), (true, "out".into()));
        // It said nothing, and may still: that is no silence to decide by.
        assert!(!held[0].silent() && held[2].silent(), "{held:?}");
        assert_eq!((held[2].ok, held[2].text()), (true, "out\nlate".into()));
        let none = &held[1];
        assert_eq!(
            (none.ok, none.exit, none.text()),
            (false, None, String::new())
        );
        assert!(none.told().ends_with(HELD), "{none:?}");
        // A limit that comes before those five seconds makes it late, and not whole.
        let until = Instant::now() + Duration::from_secs(2);
        let within = Some(Within { until, most: 100 });
        let late = Cmd {
            within,
            ..well("sleep 90 2>/dev/null & echo out")
        };
        let late = &Host.run_all(&[late])[0];
        let said = (late.ok, late.over, late.text());
        assert_eq!(said, (false, Some(Over::Late), String::new()));
        assert!(
            begun.elapsed() < Duration::from_secs(50),
            "{:?}",
            begun.elapsed()
        );
    }

    /// At the limit a whole answer counts, though another program still holds the errors.
    #[test]
    fn a_whole_answer_is_not_late_where_its_errors_are_held() {
        let ask = || {
            let until = Instant::now() + Duration::from_secs(3);
            let line = "sleep 90 >/dev/null & echo out; echo why >&2; exit 3";
            sh(line.into(), Within { until, most: 100 })
        };
        // On a busy host a shell can begin after its limit, so it is asked again.
        let mut asked = (0..5).map(|_| ask());
        let done = asked.find(|done| done.over.is_none()).expect("in time");
        assert_eq!((done.exit, &*done.text()), (Some(3), "out"));
        assert_eq!((done.words_as_said(), done.silent()), ("why", false));
    }

    /// One that is ended at its time or at its size: nothing of its words is given.
    #[test]
    fn a_program_ended_at_a_bound_is_told_by_the_host() {
        for (line, over) in [("exec sleep 90", Over::Late), ("exec yes", Over::Long)] {
            let until = Instant::now() + Duration::from_secs(2);
            let within = Within { until, most: 100 };
            let done = sh(format!("echo 'no madeUp01' >&2; {line}"), within);
            assert_eq!((done.over, done.words_as_said()), (Some(over), ""));
            assert_eq!(done.told(), "sh: ended at its bound");
        }
    }

    #[test]
    fn nothing_is_started_once_the_time_is_over() {
        // Starting it would fail, and say so.
        let done = Host.run(&Cmd {
            within: Some(Within {
                until: Instant::now(),
                most: 1,
            }),
            ..Cmd::new("no-such-program-of-tehas", Vec::new())
        });
        let why = "no-such-program-of-tehas: ended at its bound";
        assert_eq!((done.over, &*done.told()), (Some(Over::Late), why));
    }
}
