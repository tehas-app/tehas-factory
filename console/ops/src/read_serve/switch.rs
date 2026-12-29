//! Whether the read interface was switched off since its server started. A
//! program keeps the environment that it was started with, so the look asks again
//! what a start would be given: a shell sources `~/.config/tehas/env`, as
//! host/env.sh does, and then instance.env, as the load does. No second reader of
//! shell can part from it. What the setting says is judged here alone, for a
//! start, for the look and for the health file.
//!
//! The files are sourced at each look, and not only when they have changed, for a
//! line of them may source another one. The units of the factory's timers do the
//! same each minute.

use std::env;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{memfd_create, MemfdFlags, OFlags};
use rustix::process::{kill_process_group, pidfd_open, Pid, PidfdFlags, Signal};
use tehas_core::kept::{self, Folder};
use tehas_core::settings::rules;

pub(super) const NAME: &str = "TEHAS_READ_SERVER";

/// The names of its own environment that the shell is given.
const PASSED: [&str; 9] = [
    "PATH",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "TMPDIR",
    "XDG_RUNTIME_DIR",
    "TEHAS_HOME",
    "TEHAS_INSTANCE_DIR",
];

/// How long the two files have.
const WITHIN: Duration = Duration::from_secs(10);
/// The most bytes of a file that is sourced, and of an answer.
const FILE_MOST: u64 = 1024 * 1024;
const ANSWER_MOST: usize = 4096;
/// How long a shell that was killed has to be gone.
const GONE_WITHIN: Duration = Duration::from_secs(2);

/// `bash -c FIRST <any> <env> <instance.env> <THEN> <LAST> <name>`. The answer goes
/// to the standard output, which is a file in memory: a program that a file leaves
/// running may hold it, and nobody waits for that. The file does not see it, or one
/// that uses the same number would take it away. The file may change the words of the
/// script, so they are kept first.
const FIRST: &str = r#"exec 3>&1 >/dev/null 2>&1 </dev/null
__tehas_file=$2 __tehas_then=$3 __tehas_last=$4 __tehas_name=$5
if [ -e "$1" ]; then set -a; . "$1" 3>&- || :; set +a; fi
unset BASH_ENV
builtin export "${!TEHAS_@}"
builtin exec "$BASH" -c "$__tehas_then" "$__tehas_file" "$__tehas_last" "$__tehas_name" >&3 3>&-
"#;

/// `$0` is instance.env. One that a shell cannot read to its end is refused by a
/// start.
const THEN: &str = r#"exec 3>&1 >/dev/null 2>&1 </dev/null
__tehas_last=$1 __tehas_name=$2
if [ -e "$0" ]; then set -a; . "$0" 3>&- || exit 1; set +a; fi
unset BASH_ENV
builtin exec "$BASH" -c "$__tehas_last" "$__tehas_name" >&3 3>&-
"#;

/// What a program is given of the name `$0`: `=` and its value, or `-`. The dot
/// says that it is whole.
const LAST: &str = r#"if [ -n "${!0+x}" ]; then printf '=%s.' "${!0}"; else printf -- '-.'; fi"#;

/// Whether `value` switches the interface on, None for a value that no switch
/// takes. Nothing is off.
pub(super) fn is_on(value: &str) -> Option<bool> {
    match value {
        "" => Some(false),
        value => rules::switch(value),
    }
}

/// The setting as this process was given it.
pub(crate) fn given() -> Option<bool> {
    is_on(&env::var(NAME).unwrap_or_default())
}

/// What a start would be given of the setting.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Said {
    Value(String),
    /// It is not set.
    Nothing,
    /// A file cannot be read, ends the shell or takes too long. A new start judges
    /// that.
    Unknown,
}

/// The setting as the next start has it.
pub struct Switch {
    account: PathBuf,
    /// In the order of a start.
    files: [PathBuf; 2],
    /// The shell in which a person started the server had the setting, and no
    /// file: a start there has it again, before the files are read.
    is_from_shell: bool,
}

impl Switch {
    /// For the account whose home is `account`, with the settings in `instance`.
    pub fn of(account: &Path, instance: &Path) -> Switch {
        let mut switch = Switch {
            account: account.to_path_buf(),
            files: [
                kept::ENV.of_home(account),
                Folder::instance(instance).file(kept::INSTANCE_ENV),
            ],
            is_from_shell: false,
        };
        switch.is_from_shell = switch.said() == Said::Nothing;
        switch
    }

    pub fn is_off(&self) -> bool {
        match self.said() {
            Said::Value(value) => is_on(&value) == Some(false),
            Said::Nothing => true,
            Said::Unknown => false,
        }
    }

    fn said(&self) -> Said {
        self.said_within(WITHIN)
    }

    fn said_within(&self, within: Duration) -> Said {
        if !self.files.iter().all(|file| can_be_sourced(file)) {
            return Said::Unknown;
        }
        let own = PASSED.iter().filter_map(|n| Some((n, env::var_os(n)?)));
        let mut shell = Command::new("bash");
        shell
            .args(["-c", FIRST, "bash"])
            .args(&self.files)
            .args([THEN, LAST, NAME])
            .env_clear()
            .envs(own)
            .env("HOME", &self.account);
        if self.is_from_shell {
            shell.env(NAME, "on");
        }
        let said = answer_of(&mut shell, within).unwrap_or_default();
        match said.strip_suffix('.') {
            Some("-") => Said::Nothing,
            Some(said) => said
                .strip_prefix('=')
                .map_or(Said::Unknown, |value| Said::Value(value.to_string())),
            None => Said::Unknown,
        }
    }
}

/// Whether there is no `file`, or a plain one of a bounded size that can be read,
/// through a link too. A pipe in its place is not waited for.
fn can_be_sourced(file: &Path) -> bool {
    let opened = File::options()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(file);
    match opened {
        Ok(opened) => opened
            .metadata()
            .is_ok_and(|found| found.is_file() && found.len() <= FILE_MOST),
        Err(e) => e.kind() == ErrorKind::NotFound,
    }
}

/// What `shell` wrote once it has ended, nothing when it takes longer than `within` or
/// writes more than an answer has.
/// It has a process group of its own, which is ended with it: what it leaves running
/// would else be one more with each look. A program that leaves the group stays, as
/// it does at a start.
fn answer_of(shell: &mut Command, within: Duration) -> io::Result<String> {
    let answer = File::from(memfd_create("tehas-read-switch", MemfdFlags::CLOEXEC)?);
    let mut shell = shell
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(answer.try_clone()?)
        .stderr(Stdio::null())
        .spawn()?;
    let group = Pid::from_child(&shell);
    let has_ended = ends(group, within);
    // Before it is waited for: until then nobody else can have its number.
    let _ = kill_process_group(group, Signal::KILL);
    // It may have left its group.
    let _ = shell.kill();
    // One that not even this ends is left: no look waits without an end.
    if ends(group, GONE_WITHIN)? {
        shell.wait()?;
    }
    if !has_ended? {
        return Ok(String::new());
    }
    // Once, and not to its end: a program outside the group may still write there.
    let mut said = [0; ANSWER_MOST + 1];
    let size = answer.read_at(&mut said, 0)?;
    if size > ANSWER_MOST {
        return Ok(String::new());
    }
    Ok(String::from_utf8_lossy(&said[..size]).into_owned())
}

fn ends(shell: Pid, within: Duration) -> io::Result<bool> {
    let handle = pidfd_open(shell, PidfdFlags::empty())?;
    let until = std::time::Instant::now() + within;
    loop {
        let left = until.saturating_duration_since(std::time::Instant::now());
        let left = Timespec::try_from(left).map_err(io::Error::other)?;
        match poll(&mut [PollFd::new(&handle, PollFlags::IN)], Some(&left)) {
            Ok(n) => return Ok(n > 0),
            Err(rustix::io::Errno::INTR) => {}
            Err(e) => return Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tehas_core::testdir::TestDir;

    /// An account whose two files have these texts, None for no file.
    fn put(dir: &TestDir, env: Option<&str>, instance: Option<&str>) {
        let env_file = kept::ENV.of_home(dir.path());
        fs::create_dir_all(env_file.parent().unwrap()).unwrap();
        let files = [(env_file, env), (dir.join("instance.env"), instance)];
        for (file, text) in files {
            let _ = fs::remove_file(&file);
            if let Some(text) = text {
                fs::write(file, text).unwrap();
            }
        }
    }

    const ON: &str = "export TEHAS_READ_SERVER=on\n";

    /// The harm: the port stays open after the setting was taken to off, or a
    /// line that only a start can judge closes it.
    #[test]
    fn a_line_that_says_off_or_is_gone_is_off_and_no_other() {
        let dir = TestDir::new("switch-file");
        put(&dir, Some(ON), Some("TEHAS_REPO=a/b\n"));
        let switch = Switch::of(dir.path(), dir.path());
        for (env, instance, is_off) in [
            (Some(ON), None, false),
            (Some("TEHAS_READ_SERVER=1\n"), None, false),
            (Some("TEHAS_READ_SERVER=off\n"), None, true),
            (Some("TEHAS_READ_SERVER='0'\n"), None, true),
            (
                Some("TEHAS_READ_SERVER=on\nTEHAS_READ_SERVER=off\n"),
                None,
                true,
            ),
            (Some("TEHAS_READ_SERVER=\n"), None, true),
            (Some("# TEHAS_READ_SERVER=on\n"), None, true),
            (None, None, true),
            (Some("TEHAS_READ_SERVER=maybe\n"), None, false),
            (Some("TEHAS_READ_SERVER=$OTHER\n"), None, true),
            (Some("OTHER=on\nTEHAS_READ_SERVER=$OTHER\n"), None, false),
            (Some("export \"TEHAS_READ_SERVER=off\"\n"), None, true),
            (Some("exit 0\n"), None, false),
            // A start reads instance.env after the other.
            (Some(ON), Some("TEHAS_READ_SERVER=off\n"), true),
            (Some("TEHAS_READ_SERVER=off\n"), Some(ON), false),
            (Some(ON), Some("TEHAS_READ_SERVER=\n"), true),
            (Some(ON), Some("TEHAS_READ_SERVER=$OTHER\n"), true),
            // A start refuses this one.
            (Some("TEHAS_READ_SERVER=off\n"), Some("false\n"), false),
        ] {
            put(&dir, env, instance);
            assert_eq!(switch.is_off(), is_off, "{env:?} {instance:?}");
        }
        // A folder has the name of the file.
        put(&dir, None, None);
        fs::create_dir(kept::ENV.of_home(dir.path())).unwrap();
        assert!(!switch.is_off());
    }

    /// Whether the program whose number a file wrote to `name` is gone, soon.
    fn is_ended(dir: &TestDir, name: &str) -> bool {
        let pid = fs::read_to_string(dir.join(name)).unwrap();
        let at = Path::new("/proc").join(pid.trim());
        let from = std::time::Instant::now();
        while at.exists() {
            if from.elapsed() > Duration::from_secs(10) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    /// The harm: a file that never ends holds up every look for good, and the port
    /// stays open.
    #[test]
    fn a_file_that_takes_too_long_says_nothing_and_ends_with_all_it_started() {
        let dir = TestDir::new("switch-slow");
        put(&dir, Some(ON), None);
        let switch = Switch::of(dir.path(), dir.path());
        let slow = "TEHAS_READ_SERVER=off\n\
             ( echo $BASHPID >\"$HOME/pid\"; exec sleep 300 ) &\n\
             trap '' TERM\nsleep 300\n";
        for (env, instance) in [(Some(slow), None), (Some(ON), Some(slow))] {
            put(&dir, env, instance);
            let from = std::time::Instant::now();
            assert_eq!(switch.said_within(Duration::from_secs(1)), Said::Unknown);
            assert!(from.elapsed() < Duration::from_secs(10));
            assert!(is_ended(&dir, "pid"), "{env:?}");
        }
    }

    /// The harm: a file without an end, behind a link too, fills the memory.
    #[test]
    fn a_file_that_is_no_plain_one_or_too_large_says_nothing() {
        let dir = TestDir::new("switch-large");
        put(&dir, Some(ON), None);
        let switch = Switch::of(dir.path(), dir.path());
        let env = kept::ENV.of_home(dir.path());
        for (size, said) in [(FILE_MOST, true), (FILE_MOST + 1, false)] {
            let mut text = "TEHAS_READ_SERVER=off\n".to_string();
            text += &"#".repeat(size as usize - text.len());
            fs::write(&env, text).unwrap();
            assert_eq!(switch.is_off(), said, "{size}");
        }
        fs::remove_file(&env).unwrap();
        std::os::unix::fs::symlink("/dev/zero", &env).unwrap();
        assert_eq!(switch.said(), Said::Unknown);
    }

    /// The harm: a program outside the group writes to the answer without an end, and
    /// the look reads for as long.
    #[test]
    fn an_answer_that_somebody_goes_on_writing_is_none() {
        struct Ended(String);
        impl Drop for Ended {
            fn drop(&mut self) {
                let _ = Command::new("kill").args(["-9", self.0.trim()]).status();
            }
        }
        let dir = TestDir::new("switch-writes");
        put(&dir, Some(ON), None);
        let switch = Switch::of(dir.path(), dir.path());
        // Bash keeps the closed number as 10; with -m the job has a group of its own.
        let text = "TEHAS_READ_SERVER=off\nset -m\n\
             ( echo $BASHPID >\"$HOME/pid\"; while :; do echo x >&10; done ) &\n\
             set +m\nsleep 0.5\n";
        put(&dir, Some(text), None);
        let from = std::time::Instant::now();
        let said = switch.said();
        let _ended = Ended(fs::read_to_string(dir.join("pid")).unwrap());
        assert_eq!(said, Said::Unknown);
        assert!(from.elapsed() < WITHIN);
    }

    /// The harm: a shell that is in another group by then is not ended, and the look
    /// waits for it.
    #[test]
    fn a_shell_that_left_its_group_is_ended_too() {
        let dir = TestDir::new("switch-group");
        put(&dir, Some(ON), None);
        let switch = Switch::of(dir.path(), dir.path());
        let leaves = "echo $$ >\"$HOME/pid\"\n\
             exec perl -e 'setpgrp(0, getppid()) or setpgrp(0, getpgrp(getppid())); sleep 300'\n";
        for (env, instance) in [(leaves, None), (ON, Some(leaves))] {
            put(&dir, Some(env), instance);
            let from = std::time::Instant::now();
            assert_eq!(switch.said_within(Duration::from_secs(1)), Said::Unknown);
            assert!(from.elapsed() < WITHIN);
            assert!(is_ended(&dir, "pid"), "{instance:?}");
        }
    }

    /// The harm: a pipe in the place of a file holds up every look for good.
    #[test]
    fn a_pipe_in_the_place_of_a_file_is_not_waited_for() {
        let dir = TestDir::new("switch-pipe");
        for name in [".config/tehas/env", "instance.env"] {
            put(&dir, Some(ON), Some("TEHAS_REPO=a/b\n"));
            let switch = Switch::of(dir.path(), dir.path());
            let file = match name {
                "instance.env" => dir.join(name),
                _ => kept::ENV.of_home(dir.path()),
            };
            fs::remove_file(&file).unwrap();
            assert!(Command::new("mkfifo")
                .arg(&file)
                .status()
                .unwrap()
                .success());
            let from = std::time::Instant::now();
            assert_eq!(switch.said(), Said::Unknown, "{name}");
            assert!(from.elapsed() < WITHIN, "{name}");
        }
    }

    /// The harm: a program that a file leaves running holds what the look reads, the
    /// look waits for it, and the port stays open. Each look leaves one more.
    #[test]
    fn a_program_that_a_file_leaves_running_is_not_waited_for_and_is_ended() {
        let dir = TestDir::new("switch-left");
        put(&dir, Some(ON), None);
        let switch = Switch::of(dir.path(), dir.path());
        for left in [
            "sleep 300 & echo $! >\"$HOME/pid\"",
            "( echo $BASHPID >\"$HOME/pid\"; sleep 300; : ) & sleep 0.2",
            "f() { echo $BASHPID >\"$HOME/pid\"; sleep 300; :; }; f & sleep 0.2",
            "coproc { echo $BASHPID >\"$HOME/pid\"; sleep 300; :; }; sleep 0.2",
        ] {
            let text = format!("TEHAS_READ_SERVER=off\n{left}\n");
            for (env, instance) in [(&text[..], None), (ON, Some(&text[..]))] {
                put(&dir, Some(env), instance);
                let from = std::time::Instant::now();
                assert!(switch.is_off(), "{left} {instance:?}");
                assert!(from.elapsed() < WITHIN, "{left} {instance:?}");
                assert!(is_ended(&dir, "pid"), "{left} {instance:?}");
            }
        }
    }

    /// A line may source another file, and that one changes alone.
    #[test]
    fn a_file_that_the_files_source_counts() {
        let dir = TestDir::new("switch-more");
        let more = dir.join("more");
        fs::write(&more, ON).unwrap();
        put(&dir, Some(". \"$HOME/more\"\n"), None);
        let switch = Switch::of(dir.path(), dir.path());
        assert!(!switch.is_off());
        fs::write(&more, "TEHAS_READ_SERVER=off\n").unwrap();
        assert!(switch.is_off());
    }

    /// The harm: a server that a person started with the setting in the shell
    /// ends at its first look, for no file ever had a line.
    #[test]
    fn a_setting_of_the_shell_is_ended_by_a_line_that_says_off_alone() {
        let dir = TestDir::new("switch-shell");
        put(&dir, Some("TEHAS_MCP=on\n"), None);
        let switch = Switch::of(dir.path(), dir.path());
        assert!(!switch.is_off());
        put(&dir, None, None);
        assert!(!switch.is_off());
        for off in ["TEHAS_READ_SERVER=off\n", "unset TEHAS_READ_SERVER\n"] {
            put(&dir, Some(off), None);
            assert!(switch.is_off(), "{off}");
        }
    }
}
