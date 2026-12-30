//! The commands a plugin's fetch runs, behind one seam so the tests answer
//! for git. [`Host`] runs them; a test's [`Exec`] records them and says what
//! each answered. Here too are the fixed settings of a read of a clone
//! ([`local_git`]) and the blob reader ([`Blobs`]), which the narrow view
//! and the core's answers to a run's `git.*` calls share, so the rules of a
//! fixed git run are written once.

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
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
    /// What it said on standard error, cut to its last lines, as a person is shown it.
    pub err: String,
    /// The same as it came, where the mask hides something in it. See [`Done::words`].
    pub as_it_came: Option<Unshown>,
    /// Why it failed, in the host's own words, where the host knows: shown
    /// whole, in place of `err`.
    pub why: Option<String>,
    /// The bound it was ended at. Nothing of its answer is kept then.
    pub over: Option<Over>,
}

/// Words that are looked at and never shown.
#[derive(Clone, PartialEq, Eq)]
pub struct Unshown(String);

impl std::fmt::Debug for Unshown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

impl Done {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).trim_end().to_string()
    }

    /// What it said on standard error, for a caller that decides by it: a mask changes no
    /// decision. A text that is shown or kept is made of `err`.
    pub fn words(&self) -> &str {
        self.as_it_came.as_ref().map_or(&self.err, |came| &came.0)
    }

    /// The end told in words of the host's own: nothing of the program's is left.
    pub fn told(&mut self, why: String) {
        self.why = Some(why);
        self.err = String::new();
        self.as_it_came = None;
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

/// The most of standard error kept.
const ERR_MAX: usize = 4096;

/// The most of standard error held for the mask, which needs a value whole.
const ERR_HELD: usize = 64 << 10;

/// How much of the front is never shown, of masked words whose start was let
/// go: they can begin inside a value, a private key or another of several
/// lines, which the mask knows only whole. No value a program is given is
/// near this long.
const ERR_FRONT: usize = 32 << 10;

/// What is said where nothing past that front is left.
const ERR_UNSHOWN: &str = "it said too much to show the end of it";

/// The end of what a program said on standard error.
struct Said {
    end: Vec<u8>,
    /// Whether what came before it was let go.
    cut: bool,
}

/// The words of `said` a person reads: its end where the mask, which reads all that is
/// held, hides nothing in it, and else the words of a fixed list that stand in it and
/// that the mask leaves, with the end as it came beside them.
fn last_of(said: &Said) -> (String, Option<Unshown>) {
    let s = String::from_utf8_lossy(&said.end);
    let masked = crate::text::masked(&s);
    // Behind a start that was let go no invisible character counts, as many of
    // them could push the front out of its place.
    let visible = |c: &char| !crate::textcheck::invisible(*c);
    let s: String = match said.cut {
        true => s.chars().filter(visible).collect(),
        false => s.into_owned(),
    };
    let s = s.trim_end();
    let mut at = s.len().saturating_sub(ERR_MAX);
    if said.cut {
        at = at.max(ERR_FRONT);
        if at >= s.len() {
            return (ERR_UNSHOWN.to_string(), None);
        }
    }
    while !s.is_char_boundary(at) {
        at += 1;
    }
    let end = &s[at..];
    let read: String = end.chars().filter(visible).collect();
    if masked.trim_end().ends_with(&read) {
        return (end.to_string(), None);
    }
    let words = {
        let said = crate::end_fault::words(end);
        let from = masked.len().saturating_sub(ERR_MAX);
        let left = crate::end_fault::words(&masked[masked.ceil_char_boundary(from)..]);
        let both = said
            .split(", ")
            .filter(|w| left.split(", ").any(|l| l == *w));
        both.collect::<Vec<_>>().join(", ")
    };
    let shown = if words.is_empty() {
        "***".to_string()
    } else {
        format!("*** ({words})")
    };
    (shown, Some(Unshown(end.to_string())))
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

/// The end of what `from` gives, [`ERR_HELD`] bytes or more: a pack of a few
/// kilobytes can make git say gigabytes, and all of it is never held.
fn end_of(from: &mut dyn Read) -> io::Result<Said> {
    let (mut kept, mut cut) = (Vec::new(), false);
    let mut buf = vec![0; 16 << 10];
    loop {
        match from.read(&mut buf) {
            Ok(0) => return Ok(Said { end: kept, cut }),
            Ok(n) => {
                let over = kept.len().saturating_sub(ERR_HELD);
                cut |= over > 0;
                kept.drain(..over);
                kept.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// The answer `from` gives, no more of it held than `within` lets.
fn answer(from: &mut ChildStdout, within: Option<Within>) -> io::Result<Result<Vec<u8>, Over>> {
    let mut got = Vec::new();
    let Some(Within { until, most }) = within else {
        return from.read_to_end(&mut got).map(|_| Ok(got));
    };
    let mut buf = vec![0; 64 << 10];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let left = Timespec::try_from(left).map_err(|_| io::ErrorKind::InvalidInput)?;
        let mut fds = [PollFd::new(&*from, PollFlags::IN)];
        let read = match poll(&mut fds, Some(&left)) {
            Ok(0) => return Ok(Err(Over::Late)),
            Ok(_) => from.read(&mut buf),
            Err(e) => Err(e.into()),
        };
        match read {
            Ok(0) => return Ok(Ok(got)),
            Ok(n) if got.len() + n > most => return Ok(Err(Over::Long)),
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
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

/// How a program ended, its answer, and the end of what it said on standard
/// error.
type Ran = (ExitStatus, Result<Vec<u8>, Over>, Said);

/// The program run to its end, or to the bound it passes.
fn ran(mut c: Command, within: Option<Within>) -> io::Result<Ran> {
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (mut pipe, err) = (child.stdout.take(), child.stderr.take());
    // Side by side: a program waits when either pipe is full.
    let (out, err) = std::thread::scope(|s| {
        let err = s.spawn(|| {
            let none = Said {
                end: Vec::new(),
                cut: false,
            };
            err.map_or(Ok(none), |mut e| end_of(&mut e))
        });
        let mut out = pipe
            .as_mut()
            .map_or(Ok(Ok(Vec::new())), |o| answer(o, within));
        if let Some(Within { until, .. }) = within {
            // One that closed its answer can run on.
            if matches!(out, Ok(Ok(_))) && !matches!(ends(&mut child, until), Ok(true)) {
                out = Ok(Err(Over::Late));
            }
            if !matches!(out, Ok(Ok(_))) {
                let _gone = child.kill();
            }
        }
        // Only now: a shell whose word the closed pipe ends begins its next.
        // And before the join: a word still at the full pipe holds the other.
        drop(pipe);
        let broke = |_| Err(io::Error::other("its words could not be read"));
        (out, err.join().unwrap_or_else(broke))
    });
    let status = child.wait()?;
    Ok((status, out?, err?))
}

/// The host's own programs.
pub struct Host;

impl Exec for Host {
    fn run(&mut self, cmd: &Cmd) -> Done {
        let stopped = |over: Over| Done {
            over: Some(over),
            err: format!("{}: ended at its bound", cmd.program),
            ..Done::default()
        };
        if cmd.within.is_some_and(|w| Instant::now() >= w.until) {
            return stopped(Over::Late);
        }
        match ran(command(cmd), cmd.within) {
            Ok((_, Err(over), _)) => stopped(over),
            Ok((status, Ok(out), err)) => {
                let (err, as_it_came) = last_of(&err);
                Done {
                    ok: status.success(),
                    exit: status.code(),
                    signal: status.signal(),
                    out,
                    err,
                    as_it_came,
                    ..Done::default()
                }
            }
            Err(e) => Done {
                err: format!("{}: {e}", cmd.program),
                ..Done::default()
            },
        }
    }

    fn run_all(&mut self, cmds: &[Cmd]) -> Vec<Done> {
        std::thread::scope(|s| {
            let running: Vec<_> = cmds.iter().map(|c| s.spawn(|| Host.run(c))).collect();
            running
                .into_iter()
                .map(|r| {
                    r.join().unwrap_or_else(|_| Done {
                        err: "its run broke off".to_string(),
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
        .ok_or_else(|| format!("{object} is not a blob: {}", head.trim_end()))?;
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

    pub fn fails(err: &str) -> Done {
        Done {
            err: err.to_string(),
            ..Done::default()
        }
    }

    /// A program that ended with 1 and said what the mask hides something in.
    pub fn hides(err: &str) -> Done {
        Done {
            exit: Some(1),
            err: "***".to_string(),
            as_it_came: Some(super::Unshown(err.to_string())),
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
            err: err.to_string(),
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
mod tests {
    use super::*;

    /// What a program says is masked before it is cut, and where its start was
    /// let go inside a value, no part of that value is shown.
    #[test]
    fn no_value_is_shown_in_part_where_what_a_program_says_is_cut() {
        let shown = |said: &str| last_of(&end_of(&mut said.as_bytes()).unwrap()).0;
        let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
        // Where only the shown end is cut, and where the reads end beside it. An end that
        // begins behind the value is shown, and none that holds a part of it.
        for before in 0..token.len() + 3 {
            let fill = "x".repeat((32 << 10) - ERR_MAX - before - 1);
            let rest = "y".repeat(ERR_MAX + before - token.len());
            let want = if rest.len() + 1 < ERR_MAX {
                "***"
            } else {
                "yyy"
            };
            for said in [format!("{token} {rest}"), format!("{fill} {token} {rest}")] {
                let kept = shown(&said);
                assert!(!kept.contains(&token[32..]), "{before}: {}", &kept[..60]);
                assert!(kept.ends_with(want), "{before}");
            }
        }
        // What is held begins inside a private key, or inside one long line.
        let inner = "madeUpKeyLine0123456789\n".repeat(200);
        let kind = "PRIVATE KEY";
        let key = format!("-----BEGIN {kind}-----\n{inner}-----END {kind}-----\n");
        let line = format!("{} ", "madeUpKeyLine".repeat(400));
        let blank = "\n".repeat(ERR_HELD - 1000);
        let value = format!("API_TOKEN={}", "madeUpValue".repeat((ERR_HELD - 1000) / 11));
        for front in [&key, &line] {
            for (back, end) in [
                (&blank, "\nfatal: last"),
                (&blank, ""),
                (&value, "\nfatal: last"),
            ] {
                let all = format!("{front}{back}{end}").into_bytes();
                let from = all.len() - ERR_HELD;
                assert!(from > 20 && from < front.len(), "it begins inside");
                let said = Said {
                    end: all[from..].to_vec(),
                    cut: true,
                };
                let kept = last_of(&said).0;
                assert!(!kept.contains("madeUp"), "{}", &kept[..60.min(kept.len())]);
            }
        }
        // Nor with invisible characters between its letters: they fill the
        // front, and the value would stand behind it.
        let sparse = inner.chars().flat_map(|c| [c, '\u{200b}', '\u{200b}']);
        let sparse = format!("{}{}", String::from_iter(sparse), "z\n".repeat(1500));
        assert!(sparse.len() > ERR_FRONT + 3000 && sparse.len() < ERR_FRONT + ERR_MAX);
        let sparse = Said {
            end: sparse.into(),
            cut: true,
        };
        assert_eq!(last_of(&sparse).0, ERR_UNSHOWN);
        let gone = Said {
            end: format!("{inner}{}", " ".repeat(ERR_HELD)).into(),
            cut: true,
        };
        assert_eq!(last_of(&gone).0, ERR_UNSHOWN);
    }

    /// A caller that decides by the words has them as they came; no text made of the end
    /// has the value.
    #[test]
    fn a_hidden_end_is_there_for_a_decision_and_in_no_text() {
        let said = "https://robot:madeUp0123456789@git.example/a.git: No space left on device";
        let mut done = Host.run(&Cmd::new(
            "sh",
            vec!["-c".into(), format!("echo 'fatal: {said}' >&2; exit 1")],
        ));
        assert_eq!(done.words(), format!("fatal: {said}"));
        assert_eq!(done.err, "***");
        assert!(!format!("{done:?}").contains("madeUp"), "{done:?}");
        done.told("no space".into());
        assert_eq!((done.words(), &*done.err), ("", ""));
        let plain = Host.run(&Cmd::new("sh", vec!["-c".into(), "echo no >&2".into()]));
        assert_eq!((plain.words(), plain.as_it_came.is_none()), ("no", true));
    }

    /// Where a value is hidden the words of a fault are still said, and no other.
    #[test]
    fn a_hidden_end_says_the_words_of_its_fault() {
        let shown = |said: &str| last_of(&end_of(&mut said.as_bytes()).unwrap()).0;
        let at = "https://robot:madeUp0123456789@git.example/a.git";
        assert_eq!(
            shown(&format!(
                "fatal: unable to access '{at}': Could not resolve host: git.example\n"
            )),
            "*** (Could not resolve host)"
        );
        assert_eq!(shown(&format!("fatal: no '{at}'\n")), "***");
        // Nor one that stood before the end, which the masked text has room for.
        let far = format!("timeout {at} {}", "a line\n".repeat(ERR_MAX / 7));
        assert_eq!(shown(&format!("{far} '{at}'")), "***");
        // A word that the mask hides is not said either.
        assert_eq!(shown("fatal: API_TOKEN=timeout-4417\n"), "***");
    }

    #[test]
    fn the_end_of_what_a_program_says_is_kept_and_the_rest_is_never_held() {
        let mut long = io::repeat(b'x').take(64 << 20).chain(&b"\nfatal: last"[..]);
        let kept = end_of(&mut long).unwrap();
        assert!(kept.cut && kept.end.ends_with(b"x\nfatal: last"));
        assert!(kept.end.len() >= ERR_HELD && kept.end.capacity() < 256 << 10);
        let shown = |said: &str| last_of(&end_of(&mut said.as_bytes()).unwrap()).0;
        assert_eq!(shown("fatal: all of it\n"), "fatal: all of it");
        let long = shown(&format!("{}fatal: last", "a line\n".repeat(20_000)));
        assert!(long.len() == ERR_MAX && long.ends_with("a line\nfatal: last"));
        // Both pipes are read at once, past what either holds.
        let both = "head -c 1000000 /dev/zero >&2; head -c 1000000 /dev/zero; echo e >&2; exit 3";
        let done = Host.run(&Cmd::new("sh", vec!["-c".into(), both.into()]));
        assert_eq!((done.out.len(), done.exit), (1_000_000, Some(3)));
        assert!(done.err.len() <= ERR_MAX && done.err.ends_with("\0e"));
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
        assert_eq!((done.over, done.why), (Some(Over::Late), None));
    }
}
