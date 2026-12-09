//! The commands a plugin's fetch runs, behind one seam so the tests answer
//! for git. [`Host`] runs them; a test's [`Exec`] records them and says what
//! each answered. Here too are the fixed settings of a read of a clone
//! ([`local_git`]) and the blob reader ([`Blobs`]), which the narrow view
//! and the core's answers to a run's `git.*` calls share, so the rules of a
//! fixed git run are written once.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// How a command's git is given the host's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Git {
    /// Not git: the environment as it is.
    No,
    /// The fetch: no `GIT_*` of the environment, and no prompt, so only the
    /// host's own config, with its credential helper, speaks for it.
    Fetch,
    /// A read of the repository: no config of the host or the system either,
    /// so no filter or helper of theirs runs.
    Local,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    pub git: Git,
}

impl Cmd {
    pub fn new(program: &str, args: Vec<String>) -> Cmd {
        Cmd {
            program: program.to_string(),
            args,
            git: Git::No,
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
    pub out: Vec<u8>,
    /// What it said on standard error, cut to its last lines.
    pub err: String,
}

impl Done {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).trim_end().to_string()
    }
}

pub trait Exec {
    fn run(&mut self, cmd: &Cmd) -> Done;
}

/// The most of standard error kept.
const ERR_MAX: usize = 4096;

fn last_of(err: &[u8]) -> String {
    let s = String::from_utf8_lossy(err);
    let s = s.trim_end();
    let mut at = s.len().saturating_sub(ERR_MAX);
    while !s.is_char_boundary(at) {
        at += 1;
    }
    s[at..].to_string()
}

/// The [`Command`] of `cmd`: a git run loses the environment's `GIT_*`
/// and gets no prompt, and a local read no config of the host's or the
/// system's, so only the repository's own speaks.
pub fn command(cmd: &Cmd) -> Command {
    let mut c = Command::new(&cmd.program);
    c.args(&cmd.args).stdin(Stdio::null());
    if cmd.git != Git::No {
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("GIT_") {
                c.env_remove(&k);
            }
        }
        c.env("GIT_TERMINAL_PROMPT", "0");
    }
    if cmd.git == Git::Local {
        c.env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null");
    }
    c
}

/// The host's own programs.
pub struct Host;

impl Exec for Host {
    fn run(&mut self, cmd: &Cmd) -> Done {
        match command(cmd).output() {
            Ok(o) => Done {
                ok: o.status.success(),
                out: o.stdout,
                err: last_of(&o.stderr),
            },
            Err(e) => Done {
                ok: false,
                out: Vec::new(),
                err: format!("{}: {e}", cmd.program),
            },
        }
    }
}

/// git on the clone with its fixed settings, then `args`: no replaced
/// objects, the work tree the clone itself, `safe.directory` the clone
/// alone, no hooks and no file system monitor, and (by [`Git::Local`]) no
/// config of the host or the system. The work tree is an option, not a
/// `-c core.worktree`, which the clone's own config overrides, so git
/// starts at the top of the clone and names every path from there.
pub fn local_git(clone: &Path, args: &[&str]) -> Cmd {
    let c = clone.display().to_string();
    let mut all = vec![
        "--no-replace-objects".to_string(),
        "-C".to_string(),
        c.clone(),
        "--work-tree=.".to_string(),
        "-c".to_string(),
        format!("safe.directory={c}"),
        "-c".to_string(),
        "core.hooksPath=/dev/null".to_string(),
        "-c".to_string(),
        "core.fsmonitor=false".to_string(),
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
            out: out.as_bytes().to_vec(),
            err: String::new(),
        }
    }

    pub fn fails(err: &str) -> Done {
        Done {
            ok: false,
            out: Vec::new(),
            err: err.to_string(),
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

        /// Whether a line was passed the git ref as a whole word: the
        /// ref itself, its `+` form, the `<ref>/head` of a pull request
        /// in either form, and each as the source of a fetch refspec.
        pub fn ran_ref(&self, reference: &str) -> bool {
            let forms = [
                reference.to_string(),
                format!("+{reference}"),
                format!("{reference}/head"),
                format!("+{reference}/head"),
            ];
            self.ran.iter().any(|l| {
                l.split_whitespace().any(|word| {
                    let source = word.split(':').next().unwrap_or(word);
                    forms.iter().any(|f| source == f)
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

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn the_host_says_when_a_program_cannot_be_run() {
        assert!(!Host.run(&Cmd::new("/nonexistent/x", vec![])).ok);
    }
}
