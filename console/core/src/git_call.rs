//! The one place that starts git on this host. A call says what it is asked
//! about, and that says how it begins: on a checkout, with the hooks and the file
//! system monitor turned off, and no way into the submodules; in no repository, with
//! no setting of one read. The other programs that settings name are the person's own
//! and run: ssh, a credential helper, gpg, a filter, a merge driver. git
//! reads the settings of the folder it is started in all the same, and one it
//! cannot read ends the question with nothing.
//! `console/xtask/tests/git_starts.rs` holds that nothing else starts git, but
//! for the places it names.

use crate::call::{self, Ran};
use crate::git_pins::{pins, Pins};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

const PROGRAM: &str = "git";

/// The environment of a git that stands in no repository, wherever it was
/// started and whatever repository the environment names. The second holds the
/// settings, so without it the first is undone.
const NO_REPOSITORY: [(&str, &str); 2] =
    [("GIT_DIR", "/dev/null"), ("GIT_COMMON_DIR", "/dev/null")];

/// What a call of git is asked about.
#[derive(Clone, Copy)]
pub enum At<'a> {
    /// The checkout in this folder.
    Checkout(&'a Path),
    /// The repository that is this folder itself, with no checkout.
    Bare(&'a Path),
    /// The repository that the words to come make: `init`, `clone`.
    New,
    /// No repository: an address, or the person's own settings.
    Nowhere,
}

impl At<'_> {
    /// `cmd`, which ends with git, as far as the repository.
    fn put(self, cmd: &mut Command) {
        match self {
            At::Checkout(dir) => cmd.arg("-C").arg(dir),
            At::Bare(dir) => cmd.arg("--git-dir").arg(dir),
            At::New => cmd,
            At::Nowhere => cmd.envs(NO_REPOSITORY),
        };
    }
}

/// git at `at`, for the words of the question to follow.
pub fn git(at: At) -> Command {
    by(|git| Command::new(git), at)
}

/// The same git started the caller's way: `start` is given the name of the
/// program and makes the command that ends with it, behind a `timeout` or with
/// an environment of its own. It makes the questions before the call too, so
/// what the environment says of a repository or of settings is set in it, and
/// nothing is cleared after it.
pub fn by(start: impl Fn(&str) -> Command, at: At) -> Command {
    let ask = || {
        let mut cmd = start(PROGRAM);
        at.put(&mut cmd);
        cmd
    };
    let mut cmd = ask();
    if !matches!(at, At::Nowhere) {
        pins(PROGRAM, ask).put(&mut cmd);
    }
    cmd
}

/// git in the checkout `dir`, run to its end or its bound.
pub fn run(dir: &Path, args: &[&str], bound: Duration) -> Ran {
    run_as(PROGRAM, dir, args, bound)
}

/// The same for a caller that is told its program, `git`. The questions before
/// the call have the bound too, and never more than their own.
pub fn run_as(git: &str, dir: &Path, args: &[&str], bound: Duration) -> Ran {
    let (words, pins) = words_as(git, dir, args, bound);
    call::run_input_env(git, &words, None, bound, pins.env())
}

/// The same with nothing read of it: how it ended, None past its bound. A program
/// that git leaves running holds no caller.
pub fn quiet_as(
    git: &str,
    dir: &Path,
    args: &[&str],
    bound: Duration,
    grace: Duration,
) -> Option<i32> {
    let (words, pins) = words_as(git, dir, args, bound);
    call::run_grace_env(git, &words, None, bound, grace, pins.env())
}

/// The words of git in the checkout `dir`, and the pins that stand in them.
fn words_as(git: &str, dir: &Path, args: &[&str], bound: Duration) -> (Vec<String>, Pins) {
    let at = At::Checkout(dir);
    let pins = pins(git, || {
        let mut cmd = Command::new("timeout");
        cmd.args(["-k", "10", &bound.as_secs().to_string(), git]);
        at.put(&mut cmd);
        cmd
    });
    let mut words = vec!["-C".to_string(), dir.to_string_lossy().into_owned()];
    words.extend_from_slice(pins.words());
    words.extend(args.iter().map(|a| a.to_string()));
    (words, pins)
}

/// git asked about no repository, run to its end or its bound.
pub fn run_nowhere(args: &[&str], bound: Duration) -> Ran {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    call::run_input_env(PROGRAM, &args, None, bound, &NO_REPOSITORY)
}

/// What the person's own git settings hold for `key`, empty when nothing.
/// git's complaint goes where `complaint` says.
pub fn global(key: &str, complaint: Stdio) -> String {
    git(At::Nowhere)
        .args(["config", "--global", key])
        .stdin(Stdio::null())
        .stderr(complaint)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim_end_matches('\n')
                .to_string()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use std::fs;

    #[test]
    fn a_caller_s_own_program_is_given_the_pins_and_the_names_of_the_settings() {
        let t = TestDir::new("git-call-as");
        let git = t.join("mine");
        let text = "#!/bin/sh\ncase \"$*\" in\n\
            *--version) echo 'git version 2.56.1' ;;\n\
            *--get-regexp*) printf 'hook.a=b.event\\0' ;;\n\
            *) echo \"$TEHAS_HOOK_OFF $*\" ;;\nesac\n";
        crate::testing::write_exe(&git, text).unwrap();
        let bound = Duration::from_secs(20);
        let ran = run_as(&git.display().to_string(), t.path(), &["status"], bound);
        let pins = crate::git_pins::PINS.join(" ");
        let name = "--config-env=hook.a=b.enabled=TEHAS_HOOK_OFF";
        let want = format!("false -C {} {pins} {name} status\n", t.path().display());
        assert_eq!((ran.status, ran.out), (Some(0), want));
    }

    #[test]
    fn a_quiet_call_has_the_same_words_and_waits_for_git_alone_to_its_bound() {
        let t = TestDir::new("git-call-quiet");
        let git = t.join("mine");
        // What it leaves running has the streams and is in no group of git's.
        let text = "#!/bin/sh\nd=${0%/*}\ncase \"$*\" in\n\
            *--version) echo 'git version 2.56.1' ;;\n\
            *--get-regexp*) printf 'hook.a=b.event\\0' ;;\n\
            *' slow') exec sleep 60 ;;\n\
            *) echo \"$TEHAS_HOOK_OFF $*\" >\"$d/asked\"\n\
            setsid sleep 60 &\n echo $! >\"$d/left\"\n exit 3 ;;\nesac\n";
        crate::testing::write_exe(&git, text).unwrap();
        let (bound, grace) = (Duration::from_secs(50), Duration::from_secs(1));
        let began = std::time::Instant::now();
        let git = git.display().to_string();
        let ended = quiet_as(&git, t.path(), &["fetch"], bound, grace);
        let took = began.elapsed();
        let left = fs::read_to_string(t.join("left")).unwrap();
        let there = Command::new("kill").arg(left.trim()).status().unwrap();
        let pins = crate::git_pins::PINS.join(" ");
        let name = "--config-env=hook.a=b.enabled=TEHAS_HOOK_OFF";
        let want = format!("false -C {} {pins} {name} fetch\n", t.path().display());
        assert_eq!(fs::read_to_string(t.join("asked")).unwrap(), want);
        assert_eq!(ended, Some(3));
        assert!(there.success() && took < bound, "{took:?}");
        let short = Duration::from_secs(1);
        assert_eq!(quiet_as(&git, t.path(), &["slow"], short, grace), None);
        assert!(began.elapsed() < bound, "{:?}", began.elapsed());
    }

    /// Not a law of its own: the test below starts it in a folder it made.
    #[test]
    fn the_child_reads_the_person_s_settings() {
        if std::env::var_os("LAW_GIT_CALL").is_some() {
            // A test program names no file of the person's, and this one asks for it.
            std::env::remove_var("GIT_CONFIG_GLOBAL");
            crate::outln!("said {:?}", global("user.email", Stdio::null()));
        }
    }

    // The mask hides the address this reads, so a folder whose settings are
    // broken must not empty it.
    #[test]
    fn a_broken_repository_around_it_hides_nothing_of_the_person_s_settings() {
        let t = TestDir::new("git-call");
        let here = t.join("here");
        fs::create_dir_all(here.join(".git/objects")).unwrap();
        fs::create_dir_all(here.join(".git/refs")).unwrap();
        fs::write(here.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(here.join(".git/config"), "[broken").unwrap();
        fs::write(t.join(".gitconfig"), "[user]\n\temail = ada@example.org\n").unwrap();
        let asked = |vars: &[(&str, &str)]| {
            let out = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "--nocapture"])
                .arg("git_call::tests::the_child_reads_the_person_s_settings")
                .current_dir(&here)
                .env("LAW_GIT_CALL", "1")
                .env("HOME", t.path())
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("GIT_CONFIG_GLOBAL")
                .envs(vars.iter().copied())
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        for vars in [&[][..], &[("GIT_DIR", ".git"), ("GIT_COMMON_DIR", ".git")]] {
            let said = asked(vars);
            assert!(
                said.contains("said \"ada@example.org\""),
                "{vars:?}: {said}"
            );
        }
    }
}
