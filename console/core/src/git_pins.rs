//! What a call of git on this host is pinned to, and the newest git that this was
//! tried with: the one owner of both. No hook runs and no file system monitor, wherever the
//! repository or the account names them. The caller starts git its own way and
//! puts the [`Pins`] in front of its words.

use crate::call::{run_read, Caps};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

/// The words that stand for every call, and the events they name.
macro_rules! fixed {
    ($($event:literal)*) => {
        /// Every event of git's githooks page.
        pub const EVENTS: &[&str] = &[$($event),*];

        /// The words of every call: the folder of the hooks, the monitor, no way
        /// into the submodules, whose settings nobody reads here, and each event of
        /// the settings' hooks. A git that does not know a word leaves it.
        pub const PINS: &[&str] = &[
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "fetch.recurseSubmodules=false",
            "-c",
            "submodule.recurse=false",
            $("-c", concat!("hook.", $event, ".enabled=false")),*
        ];
    };
}

fixed! {
    "applypatch-msg" "pre-applypatch" "post-applypatch" "pre-commit"
    "pre-merge-commit" "prepare-commit-msg" "commit-msg" "post-commit"
    "pre-rebase" "post-checkout" "post-merge" "pre-push" "pre-receive" "update"
    "proc-receive" "post-receive" "post-update" "reference-transaction"
    "push-to-checkout" "pre-auto-gc" "post-rewrite" "sendemail-validate"
    "fsmonitor-watchman" "p4-changelist" "p4-prepare-changelist"
    "p4-post-changelist" "p4-pre-submit" "post-index-change"
}

/// The newest git that these pins were tried with.
pub const TRIED: Version = Version(2, 56);

/// The first git whose settings name hooks. From here on each is turned off by its
/// name, in the newer ones too that know a word for an event: that word counts for
/// nothing where the settings also hold a hook of the event's name.
const NAMED: Version = Version(2, 54);

/// A version of git: its first two numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}", self.0, self.1)
    }
}

impl Version {
    /// The version in what `git --version` says, whatever a distribution writes
    /// behind the numbers.
    pub fn read(said: &str) -> Option<Version> {
        let mut parts = said.trim().strip_prefix("git version ")?.splitn(3, '.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?;
        let end = minor.find(|c: char| !c.is_ascii_digit());
        let minor = minor[..end.unwrap_or(minor.len())].parse().ok()?;
        Some(Version(major, minor))
    }
}

/// What the host's git is to tehas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    /// [`TRIED`] or older.
    Tried(Version),
    /// Newer than [`TRIED`].
    Newer(Version),
    /// git did not say a version that can be read. [`pins`] take it for one whose
    /// settings name hooks.
    Unread,
}

/// What the git named `git` is to tehas. `ask` makes a command that ends with
/// the program, as for [`pins`].
pub fn standing(git: &str, ask: impl Fn() -> Command) -> Standing {
    match version(git, &ask) {
        None => Standing::Unread,
        Some(v) if v > TRIED => Standing::Newer(v),
        Some(v) => Standing::Tried(v),
    }
}

/// The version of `git`, asked once a process. No answer is not kept.
fn version(git: &str, ask: &dyn Fn() -> Command) -> Option<Version> {
    static KNOWN: Mutex<BTreeMap<String, Version>> = Mutex::new(BTreeMap::new());
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = known().get(git) {
        return Some(*v);
    }
    let mut ask = ask();
    ask.arg("--version");
    let (status, said) = answer(ask)?;
    let v = Version::read(&said).filter(|_| status == Some(0))?;
    known().insert(git.to_string(), v);
    Some(v)
}

/// The variable that holds `false` for the words that name a hook of the
/// settings. A name may hold a `=`, which `-c` would take for the end of it.
const OFF: &str = "TEHAS_HOOK_OFF";

/// The words of a call whose repository's hooks could not be read: git looks for
/// the variable, does not find it and ends with 128.
const UNREAD: &str = "--config-env=hook.tehas.enabled=TEHAS_COULD_NOT_READ_THE_HOOK_NAMES";

/// The pins of one call.
#[derive(Debug, PartialEq)]
pub struct Pins {
    words: Vec<String>,
    named: bool,
}

impl Pins {
    /// The words, which stand between git and its verb.
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// What the environment of the call holds for the words. A caller that
    /// clears the environment sets this after it.
    pub fn env(&self) -> &'static [(&'static str, &'static str)] {
        if self.named {
            &[(OFF, "false")]
        } else {
            &[]
        }
    }

    /// Both, on a command that ends with git or with words of git's own.
    pub fn put(&self, cmd: &mut Command) {
        cmd.args(&self.words).envs(self.env().iter().copied());
    }
}

/// The pins of a call of `git`, a name or a path. `ask` makes that call as far as
/// the repository it is asked about: the program with what stands in front of
/// it, the caller's environment, and `-C <dir>` or `--git-dir=<dir>`. It is used
/// for the version, once a process, and for a git whose settings name hooks to
/// read their names, which starts none.
pub fn pins(git: &str, ask: impl Fn() -> Command) -> Pins {
    let mut words: Vec<String> = PINS.iter().map(|w| w.to_string()).collect();
    if version(git, &ask).is_some_and(|v| v < NAMED) {
        return Pins {
            words,
            named: false,
        };
    }
    let names = names(ask());
    match &names {
        Some(names) => {
            words.extend(
                names
                    .iter()
                    .map(|name| format!("--config-env=hook.{name}.enabled={OFF}")),
            );
        }
        None => words.push(UNREAD.to_string()),
    }
    Pins {
        words,
        named: names.is_some_and(|n| !n.is_empty()),
    }
}

/// The names of the hooks that the settings hold, or None where they could not
/// all be read. A key without a name belongs to the hook with the empty one.
/// `git config` alone takes GIT_CONFIG for the one file to read, so it is not told.
fn names(mut ask: Command) -> Option<BTreeSet<String>> {
    ask.env_remove("GIT_CONFIG");
    ask.args(["config", "--name-only", "-z", "--get-regexp", r"^hook\."]);
    let (status, said) = answer(ask)?;
    // 1 says that no key matches.
    if !matches!(status, Some(0 | 1)) {
        return None;
    }
    let keys = said.split('\0').filter_map(|key| key.strip_prefix("hook."));
    Some(
        keys.map(|key| {
            key.rsplit_once('.')
                .map_or("", |(name, _)| name)
                .to_string()
        })
        .collect(),
    )
}

/// The most that an answer may be.
const MOST: u64 = 64 << 10;

/// How long a question may take, the end of its own `timeout` included.
const ASKED: Duration = Duration::from_secs(45);

/// How a question ended and what it said: None where it did not start, did not end
/// in its time, said more than [`MOST`] or said what is no text.
fn answer(cmd: Command) -> Option<(Option<i32>, String)> {
    answer_in(cmd, ASKED)
}

fn answer_in(cmd: Command, bound: Duration) -> Option<(Option<i32>, String)> {
    let caps = Caps {
        bound,
        grace: Duration::from_secs(3),
        ceiling: Some(MOST),
    };
    let ended = run_read(cmd, None, caps)?;
    if ended.out.over || !ended.out.read {
        return None;
    }
    let said = String::from_utf8(ended.out.bytes).ok()?;
    Some((Some(ended.status?), said))
}

#[cfg(test)]
mod tests;
