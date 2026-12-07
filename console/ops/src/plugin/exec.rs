//! The commands a plugin's fetch runs, behind one seam so the tests answer
//! for git. [`Host`] runs them; a test's [`Exec`] records them and says what
//! each answered.

use std::process::{Command, Stdio};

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

pub(crate) fn command(cmd: &Cmd) -> Command {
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
