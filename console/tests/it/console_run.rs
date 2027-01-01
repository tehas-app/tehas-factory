//! `console run`, the way into every command under the settings: the order of
//! the check, the load and the verb, and that bad settings stop each command
//! with 78 before GitHub, Docker or git and before any write (rule 2). Run as
//! a host runs it: bin/tehas and bin/tehasbot of a tree with this build's
//! console and tehas-dispatch in libexec/, and gh, docker and git stubbed to
//! fail. Moved from test/console_run_test.sh.

use crate::common;

use common::{built, has, lacks, root, run, Run, MINIMAL};
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, link_exe, write_exe};

/// A tree as install.sh leaves it, a scratch home and the stubs. The
/// instance names no GitHub App of its own (the shell's T_APP_WORLD=0): the
/// home stays empty, so a write shows.
struct Host {
    t: TestDir,
    tree: PathBuf,
    home: PathBuf,
    bash: String,
    instance: RefCell<bool>,
    env: RefCell<Vec<(String, String)>>,
}

/// A program on the PATH of the tests, by its path.
fn which(name: &str) -> String {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("/usr/bin/{name}"))
}

fn dispatch_binary() -> PathBuf {
    static BUILT: Once = Once::new();
    built("tehas-dispatch", &BUILT)
}

impl Host {
    fn new(name: &str) -> Host {
        let t = TestDir::new(&format!("console-run-{name}"));
        for d in ["bin", "calls", "deny", "tmp", "tree/bin", "tree/libexec"] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        let tree = t.join("tree");
        std::os::unix::fs::symlink(root().join("lib"), tree.join("lib")).unwrap();
        for f in ["tehas", "tehasbot"] {
            copy_exe(root().join("bin").join(f), tree.join("bin").join(f)).unwrap();
        }
        for e in fs::read_dir(root().join("libexec")).unwrap() {
            let e = e.unwrap();
            copy_exe(e.path(), tree.join("libexec").join(e.file_name())).unwrap();
        }
        let console = Path::new(env!("CARGO_BIN_EXE_console"));
        link_exe(console, tree.join("libexec/console")).unwrap();
        link_exe(dispatch_binary(), tree.join("libexec/tehas-dispatch")).unwrap();
        link_exe(console, t.join("console-bin")).unwrap();
        let h = Host {
            home: t.join("home/tehas"),
            tree,
            bash: which("bash"),
            t,
            instance: RefCell::new(false),
            env: RefCell::new(vec![]),
        };
        for name in tehas_core::testing::DENIED {
            write_exe(
                h.t.join("deny").join(name),
                format!(
                    "#!{}\necho \"{name} $*\" >>\"$T/denied\"\necho \"no stub stands in for {name}\" >&2\nexit 97\n",
                    h.bash
                ),
            )
            .unwrap();
        }
        for tool in tehas_core::testing::UNREACHED {
            h.stub(tool, "exit 1");
        }
        h.reset();
        h
    }

    /// The home is gone, the calls are forgotten, no variables are set and
    /// the instance is the minimal one.
    fn reset(&self) {
        let _ = fs::remove_dir_all(&self.home);
        let calls = self.t.join("calls");
        let _ = fs::remove_dir_all(&calls);
        fs::create_dir_all(calls).unwrap();
        self.env.borrow_mut().clear();
        self.instance(MINIMAL);
    }

    /// instance.env, as given (t_instance).
    fn instance(&self, lines: &[&str]) {
        let dir = self.t.join("instance");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let mut text = lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        fs::write(dir.join("instance.env"), text).unwrap();
        *self.instance.borrow_mut() = true;
    }

    /// The minimal instance, with more settings after it.
    fn minimal(&self, more: &[&str]) {
        let mut lines = MINIMAL.to_vec();
        lines.extend_from_slice(more);
        self.instance(&lines);
    }

    /// No instance directory, and none named to a run (t_no_instance).
    fn no_instance(&self) {
        *self.instance.borrow_mut() = false;
        fs::remove_dir_all(self.t.join("instance")).unwrap();
    }

    /// The variables of every later run until reset() (T_ENV).
    fn set_env(&self, pairs: &[(&str, &str)]) {
        *self.env.borrow_mut() = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
    }

    /// A stub on the PATH of a run that records its arguments, then runs
    /// `body` (t_stub).
    fn stub(&self, name: &str, body: &str) {
        write_exe(
            self.t.join("bin").join(name),
            format!(
                "#!{}\nprintf '%s\\n' \"$*\" >>\"$T/calls/{name}\"\n{body}\n",
                self.bash
            ),
        )
        .unwrap();
    }

    /// What a stub was called with, one call per line.
    fn calls(&self, name: &str) -> String {
        fs::read_to_string(self.t.join("calls").join(name)).unwrap_or_default()
    }

    /// `tehas` of the tree, as a shell word.
    fn tehas(&self) -> String {
        self.tree.join("bin/tehas").display().to_string()
    }

    /// `tehasbot` of the tree, as a shell word.
    fn bot(&self) -> String {
        self.tree.join("bin/tehasbot").display().to_string()
    }

    /// A command of bin/ of the tree with its words, as the shell's list
    /// names it: "tehas state pack -".
    fn cmd(&self, command: &str) -> Run {
        self.sh(&format!("{}/bin/{command}", self.tree.display()))
    }

    /// A bash snippet in the environment of a run (t_run).
    fn sh(&self, snippet: &str) -> Run {
        let mut c = Command::new(&self.bash);
        c.args(["-c", snippet])
            .env_clear()
            .env(
                "PATH",
                format!(
                    "{}:{}:{}",
                    self.t.join("bin").display(),
                    self.t.join("deny").display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .env("HOME", self.t.join("home"))
            .env("TEHAS_HOME", &self.home)
            .env("T", self.t.path())
            .env("T_ROOT", root())
            .env("CARGO_TARGET_DIR", self.t.join("target"))
            .env("TEHAS_SETTINGS_CMD", self.t.join("console-bin"))
            .env("TEHAS_TEST_STORE_ANSWERS", self.t.join("store-answers"))
            .env("TMPDIR", self.t.join("tmp"));
        if *self.instance.borrow() {
            c.env("TEHAS_INSTANCE_DIR", self.t.join("instance"));
        }
        c.envs(self.env.borrow().iter().map(|(k, v)| (k, v)));
        run(c)
    }

    /// Nothing outside was asked and nothing was written.
    #[track_caller]
    fn untouched(&self) {
        let calls: String = tehas_core::testing::UNREACHED
            .iter()
            .map(|tool| self.calls(tool))
            .collect();
        assert_eq!(calls, "");
        assert_eq!(entries(&self.home), 0, "the home holds files");
    }

    /// A program at `path` that records the umask it runs under and its words.
    fn recording(&self, path: &Path) {
        write_exe(
            path,
            "#!/usr/bin/env bash\numask >>\"$T/calls/umask\"\nprintf \"%s\\n\" \"$*\" >>\"$T/calls/console\"\n",
        )
        .unwrap();
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let denied = fs::read_to_string(self.t.join("denied")).unwrap_or_default();
        assert!(denied.is_empty(), "no stub stands in for:\n{denied}");
    }
}

/// The files and directories under `dir`, 0 when there is no `dir`.
fn entries(dir: &Path) -> usize {
    let Ok(read) = fs::read_dir(dir) else {
        return 0;
    };
    read.map(|e| {
        let e = e.unwrap();
        let below = if e.file_type().unwrap().is_dir() {
            entries(&e.path())
        } else {
            0
        };
        1 + below
    })
    .sum()
}

#[track_caller]
fn rc(r: &Run, want: i32) {
    assert_eq!(r.rc, want, "the exit of a run that printed:\n{}", r.out);
}

/// One test per row: `name: arguments of check;`.
macro_rules! cases {
    ($check:ident { $($name:ident: $($arg:expr),+;)* }) => {
        $(
            #[test]
            fn $name() {
                $check($($arg),+);
            }
        )*
    };
}

// Every command that went through a script or with-settings, with no
// instance.env, a setting no rule allows and an instance file that ends its
// shell.

fn with_no_instance_env(command: &str) {
    let h = Host::new("no-instance");
    h.no_instance();
    let r = h.cmd(command);
    rc(&r, 78);
    has(&r.out, "no instance.env");
    h.untouched();
}

fn with_a_setting_no_rule_allows(command: &str) {
    let h = Host::new("no-rule");
    h.minimal(&["TEHAS_ANALYTICS=sometimes"]);
    let r = h.cmd(command);
    rc(&r, 78);
    has(&r.out, "TEHAS_ANALYTICS");
    h.untouched();
}

fn with_an_instance_file_that_ends_its_shell(command: &str) {
    let h = Host::new("ends-shell");
    h.minimal(&["exit 3"]);
    let r = h.cmd(command);
    rc(&r, 78);
    has(&r.out, "could not be read as shell");
    h.untouched();
}

/// A made-up word, in each form a line of a settings file can hold it, with
/// whether the shell complains of the line.
const WORD: &str = "Made0Up1Word2";
const FORMS: [(&str, bool); 9] = [
    ("Made0Up1Word2=", false),
    ("Made0Up1Word2==", false),
    ("Made0Up1Word2+=", false),
    ("Made0Up1Word2", true),
    ("=Made0Up1Word2", true),
    ("9Made0Up1Word2=", true),
    ("ab+Made0Up1Word2/12=", true),
    ("Made0Up1Word2(x", true),
    ("Made0Up1Word2 && Made0Up1Word2", true),
];

const NOT_SHOWN: &str = "the text is not shown here";
const NO_NUMBER: &str = "about a line that is not NAME=value";

/// The load of instance.env says the line's number and never the line, and a
/// setting after the line is loaded as before.
#[test]
fn the_words_of_the_shell_about_instance_env_are_not_shown() {
    let h = Host::new("words-instance");
    let load = ". \"$T_ROOT/lib/config.sh\"; tehas_load; echo \"rc=$? cycles=$TEHAS_MAX_CYCLES\"";
    let file = h.t.join("instance/instance.env");
    let at = MINIMAL.len() + 1;
    for (form, complains) in FORMS {
        h.minimal(&[form, "TEHAS_MAX_CYCLES=1"]);
        let r = h.sh(load);
        lacks(&r.out, WORD);
        let said = format!(
            "tehas: {}: the shell complained at line {at}; {NOT_SHOWN}",
            file.display()
        );
        assert_eq!(r.out.contains(&said), complains, "{form}: {}", r.out);
        // A line that is no shell at all ends the reading of the file there.
        if !form.contains('(') {
            has(&r.out, "rc=0 cycles=1");
        }
    }
    // The way of every command, whose output a unit's log keeps.
    h.minimal(&[WORD, "TEHAS_MAX_CYCLES=1", WORD]);
    let r = h.sh(&format!("{} preview", h.bot()));
    lacks(&r.out, WORD);
    has(&r.out, &format!("complained at lines {at}, {}; ", at + 2));
    // Words with no line of the file, and a file that says nothing.
    h.minimal(&["echo Made0Up1Word2 >&2", "TEHAS_MAX_CYCLES=1"]);
    let r = h.sh(load);
    lacks(&r.out, WORD);
    has(
        &r.out,
        &format!("the shell complained {NO_NUMBER}; {NOT_SHOWN}"),
    );
    h.minimal(&["TEHAS_MAX_CYCLES=1"]);
    assert_eq!(h.sh(load).out.trim(), "rc=0 cycles=1");
}

/// host/env.sh, which a login shell and every unit read, says the same of the
/// two files it reads itself, at a terminal too, and sets what they set.
#[test]
fn the_words_of_the_shell_about_a_file_of_env_sh_are_not_shown() {
    let h = Host::new("words-env");
    let config = h.t.join("home/.config/tehas");
    fs::create_dir_all(&config).unwrap();
    let env_sh = root().join("host/env.sh");
    let read = format!(
        ". '{}'; echo \"rc=$? set=$TEHAS_MODEL_KEY_A,$MORE left=$(compgen -A function _tehas_c)$_tehas_words\"",
        env_sh.display()
    );
    let plain = "TEHAS_MODEL_KEY_A=one\n";
    for name in ["env", "adapter-sock.env"] {
        let file = config.join(name);
        for (form, complains) in FORMS {
            for shell in ["", "--norc -i "] {
                for other in ["env", "adapter-sock.env"] {
                    fs::write(config.join(other), plain).unwrap();
                }
                fs::write(&file, format!("{plain}{form}\nMORE=two\n")).unwrap();
                let r = h.sh(&format!(
                    "'{}' {shell}-c '{}'",
                    h.bash,
                    read.replace('\'', "'\\''")
                ));
                lacks(&r.out, WORD);
                // A shell at a terminal numbers only a line it cannot parse.
                let at = if shell.is_empty() || form.contains('(') {
                    "at line 2"
                } else {
                    NO_NUMBER
                };
                let said = format!(
                    "tehas: {}: the shell complained {at}; {NOT_SHOWN}",
                    file.display()
                );
                assert_eq!(r.out.contains(&said), complains, "{shell}{form}: {}", r.out);
                let more = if form.contains('(') { "" } else { "two" };
                let set = format!("rc=0 set=one,{more} left=");
                assert!(r.out.lines().any(|l| l == set), "{shell}{form}: {}", r.out);
            }
        }
        fs::write(&file, plain).unwrap();
    }
    let r = h.sh(&read);
    assert_eq!(
        r.out.trim(),
        "rc=0 set=one, left=",
        "good files say nothing"
    );
}

/// What instance.env prints itself is on neither output, and what it sets loads.
#[test]
fn what_instance_env_prints_itself_is_not_shown() {
    let h = Host::new("prints-instance");
    h.set_env(&[("TEHAS_MODEL_KEY_A", WORD)]);
    h.minimal(&["export", "echo Made0Up1Word2", "TEHAS_MAX_CYCLES=1"]);
    let r =
        h.sh(". \"$T_ROOT/lib/config.sh\"; tehas_load; echo \"rc=$? cycles=$TEHAS_MAX_CYCLES\"");
    assert_eq!(r.out.trim(), "rc=0 cycles=1");
}

/// The loader's own lines are not traced, whether the file ends well or not.
#[test]
fn the_loaders_own_lines_are_not_traced() {
    let h = Host::new("trace");
    h.set_env(&[("TEHAS_MODEL_KEY_A", WORD)]);
    let load = ". \"$T_ROOT/lib/config.sh\"; tehas_load; echo \"rc=$? cycles=$TEHAS_MAX_CYCLES\"";
    for (last, rc) in [
        ("TEHAS_MAX_CYCLES=1", "rc=0 cycles=1"),
        ("false", "rc=78 cycles=1"),
    ] {
        for option in ["set -x", "set -v"] {
            h.minimal(&["TEHAS_MAX_CYCLES=1", option, last]);
            let r = h.sh(load);
            let own = |l: &str| l == rc || l.starts_with("tehas: ");
            assert!(r.out.lines().all(own), "{option} {last}: {}", r.out);
            has(&r.out, rc);
        }
    }
}

/// host/env.sh sourced by a shell of its own with `options`, its files `env`
/// and `adapter-sock.env` as given, `before` and `after` around it.
fn env_sh(h: &Host, files: [&str; 2], options: &str, before: &str, after: &str) -> Run {
    let config = h.t.join("home/.config/tehas");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("env"), files[0]).unwrap();
    fs::write(config.join("adapter-sock.env"), files[1]).unwrap();
    let script = h.t.join("script.sh");
    let env_sh = root().join("host/env.sh");
    let text = format!("{before}\n. '{}'\n{after}\n", env_sh.display());
    fs::write(&script, text).unwrap();
    h.sh(&format!("'{}' {options} '{}'", h.bash, script.display()))
}

/// The same of the two files host/env.sh reads itself, and what each sets
/// reaches the programs the shell starts.
#[test]
fn env_sh_shows_nothing_its_files_print_and_exports_what_they_set() {
    let h = Host::new("prints-env");
    let child = "bash -c 'echo \"more=$MORE ${TEHAS_MODEL_KEY_A:+set}\"'";
    for prints in ["", "export\necho Made0Up1Word2\n"] {
        let text = format!("MORE=two\nTEHAS_MODEL_KEY_A=Made0Up1Word2\n{prints}");
        for files in [[text.as_str(), ""], ["", text.as_str()]] {
            let r = env_sh(&h, files, "", "", child);
            assert_eq!(r.out.trim(), "more=two set", "{files:?}");
        }
    }
}

/// Where the file for the shell's words cannot be taken away, it stays empty.
#[test]
fn env_sh_keeps_no_words_in_a_file_that_stays() {
    let h = Host::new("env-stays");
    let kept = h.t.join("words");
    fs::create_dir_all(&kept).unwrap();
    h.stub("rm", "exit 1");
    h.set_env(&[("XDG_RUNTIME_DIR", &kept.to_string_lossy())]);
    let text = format!("{WORD}\nMORE=two\n");
    let after = "echo \"more=$MORE\"; printf '%s\\n' /proc/self/fd/*";
    let r = env_sh(&h, [&text, ""], "", "", after);
    has(&r.out, "more=two");
    lacks(&r.out, WORD);
    lacks(&r.out, "/proc/self/fd/10");
    let mut files = fs::read_dir(&kept).unwrap().map(|e| e.unwrap().path());
    assert!(files.all(|f| fs::read_to_string(f).unwrap().is_empty()));
    assert_ne!(fs::read_dir(&kept).unwrap().count(), 0, "a file that stays");
}

/// A file that ends the shell is named, with the shell's own exit status, and
/// an exit trap of the caller or of the file is left as it is.
#[test]
fn env_sh_names_a_file_that_ends_the_shell() {
    let h = Host::new("env-ends");
    let ended = "ended the shell; the text is not shown here";
    for line in [
        "exit 3",
        ": ${Made0Up1Word2:?}",
        "set -e\nfalse || (exit 5)",
        "set -u\n: $Made0Up1Word2",
    ] {
        let text = format!("{line}\n");
        for (files, name) in [
            ([text.as_str(), ""], "env"),
            (["", text.as_str()], "adapter-sock.env"),
        ] {
            let r = env_sh(&h, files, "", "", "echo on");
            let file = h.t.join("home/.config/tehas").join(name);
            // What a script that only sources the file ends with: `-c` gives
            // another number for some of them.
            let plain = h.t.join("plain.sh");
            fs::write(&plain, format!(". '{}'\n", file.display())).unwrap();
            let status = h.sh(&format!("'{}' '{}'", h.bash, plain.display())).rc;
            assert_ne!(status, 0, "{line}");
            rc(&r, status);
            assert_eq!(r.out.trim(), format!("tehas: {} {ended}", file.display()));
            // The caller's own trap runs, and ours does not.
            let r = env_sh(&h, files, "", "trap 'echo theirs' EXIT", "echo on");
            rc(&r, status);
            assert_eq!(r.out.trim(), "theirs", "{line}");
        }
    }
    let r = env_sh(&h, ["exit 3\n", ""], "--norc -i", "", "echo on");
    rc(&r, 3);
    has(&r.out, ended);
    let trap = "trap 'echo theirs' EXIT";
    for options in ["", "--norc -i"] {
        for (file, before) in [("A=1\n", trap), (&*format!("{trap}\n"), "")] {
            let r = env_sh(&h, [file, "B=2\n"], options, before, "echo on; exit 4");
            rc(&r, 4);
            lacks(&r.out, ended);
            let said: Vec<&str> = r.out.lines().filter(|l| !l.starts_with("bash: ")).collect();
            assert!(
                said.ends_with(&["on", "theirs"]),
                "{options} {file}: {}",
                r.out
            );
        }
    }
}

/// host/env.sh leaves the person's shell its options, its functions, its open
/// files and its variables, but for what the files set and `sock_env`.
#[test]
fn env_sh_leaves_nothing_of_its_own_in_the_shell() {
    let h = Host::new("env-leftovers");
    let config = h.t.join("home/.config/tehas");
    fs::create_dir_all(&config).unwrap();
    // `false ||` keeps the status good under `set -e` and says a word.
    let text = "TEHAS_MODEL_KEY_A=one\nfalse || echo word >&2\nMORE=two\n";
    for name in ["env", "adapter-sock.env"] {
        fs::write(config.join(name), text).unwrap();
    }
    let snippet = format!(
        r#"seen() {{ compgen -A function; set -o; shopt -p || true; printf '%s\n' /proc/self/fd/*; trap -p; }}
vars=$(compgen -v) a=$(seen) b='' new=''
. '{}'
rc=$?
b=$(seen)
[ "$a" = "$b" ] || {{ echo CHANGED; diff <(echo "$a") <(echo "$b") || true; }}
for v in $(compgen -v); do case " $(echo $vars) " in *" $v "*) ;; *) new="$new $v" ;; esac; done
echo "rc=$rc new=$new""#,
        root().join("host/env.sh").display()
    );
    let script = h.t.join("leftovers.sh");
    fs::write(&script, snippet).unwrap();
    for options in ["", "-eu", "-C", "--norc -i"] {
        let r = h.sh(&format!("'{}' {options} '{}'", h.bash, script.display()));
        lacks(&r.out, "CHANGED");
        for name in ["env", "adapter-sock.env"] {
            has(
                &r.out,
                &format!("tehas/{name}: the shell complained {NO_NUMBER}; "),
            );
        }
        let line = r.out.lines().find(|l| l.starts_with("rc=")).unwrap_or("");
        let (rc, new) = line.split_once(" new=").unwrap_or(("", ""));
        assert_eq!(rc, "rc=0", "{options}: {}", r.out);
        let mut new: Vec<&str> = new.split_whitespace().collect();
        new.retain(|n| !["PIPESTATUS", "vars", "a", "b", "new", "rc", "v"].contains(n));
        new.sort_unstable();
        assert_eq!(
            new,
            ["MORE", "TEHAS_MODEL_KEY_A", "sock_env"],
            "{options}: {}",
            r.out
        );
    }
}

/// What each command cannot run without, and the name it stops on.
fn with_no_tehas_repo(command: &str) {
    let h = Host::new("no-repo");
    h.instance(&[
        "TEHAS_ADAPTER_APP_ID=1",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
    ]);
    let r = h.cmd(command);
    rc(&r, 78);
    has(&r.out, "TEHAS_REPO is not set (see ");
    h.untouched();
}

/// The commands that write or call GitHub stop on any of the three settings
/// of the instance, missing or malformed, before the write or the call.
fn writer_with(command: &str, setting: &str, says: &str) {
    let h = Host::new("writer");
    h.minimal(&[setting]);
    let r = h.cmd(command);
    rc(&r, 78);
    has(&r.out, says);
    h.untouched();
}

#[test]
fn a_refresh_with_no_tehas_dispatch_to_run_is_78_and_says_to_install() {
    let h = Host::new("refresh-no-dispatch");
    for words in ["--pr 50", "--pr 50 --json", ""] {
        h.reset();
        let none = h.t.join("no-dispatch");
        h.set_env(&[("TEHAS_DISPATCH_CMD", &none.to_string_lossy())]);
        let r = h.sh(&format!("{} refresh {words}", h.tehas()));
        rc(&r, 78);
        has(&r.out, "cannot run (run install.sh)");
        h.untouched();
    }
}

#[test]
fn an_order_with_no_state_store_is_78_and_says_to_install_as_history_is() {
    let h = Host::new("order-no-store");
    for words in ["", "--json", "set --issues 5", "clear"] {
        let r = h.sh(&format!("{} order {words}", h.tehas()));
        rc(&r, 78);
        has(&r.out, "no state store");
    }
    h.untouched();
}

#[test]
fn a_refresh_stops_on_the_settings_it_needs() {
    let h = Host::new("refresh-settings");
    h.instance(&["TEHAS_ADAPTER_APP_ID=1", "TEHAS_ALLOWED_LABELERS=alice"]);
    let r = h.sh(&format!("{} refresh --pr 50", h.bot()));
    rc(&r, 78);
    has(&r.out, "TEHAS_REPO is not set (see ");
    h.untouched();
}

#[test]
fn tehasbot_improve_is_gone_an_unknown_command_64_and_the_settings_are_not_read() {
    let h = Host::new("improve");
    h.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    let r = h.sh(&format!("{} improve", h.bot()));
    rc(&r, 64);
    has(&r.out, "unknown command: improve");
    lacks(&r.out, "settings were read");
    h.untouched();
}

#[test]
fn refresh_with_no_pr_n_is_64_before_the_settings_are_read() {
    let h = Host::new("refresh-no-pr");
    h.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    let r = h.sh(&format!("{} refresh", h.bot()));
    rc(&r, 64);
    has(
        &r.out,
        "tehas refresh: --pr takes the number of one pull request",
    );
    lacks(&r.out, "settings were read");
    h.untouched();
}

#[test]
fn tehas_refresh_the_public_name_is_64_before_the_settings_are_read_too() {
    let h = Host::new("refresh-public");
    h.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    let r = h.sh(&format!("{} refresh", h.tehas()));
    rc(&r, 64);
    has(
        &r.out,
        "tehas refresh: --pr takes the number of one pull request",
    );
    lacks(&r.out, "settings were read");
    h.untouched();
}

#[test]
fn tehas_github_check_with_another_word_is_64_before_the_settings_are_read() {
    let h = Host::new("github-check");
    h.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    let r = h.sh(&format!("{} github check --print", h.tehas()));
    rc(&r, 64);
    lacks(&r.out, "settings were read");
    h.untouched();
}

#[test]
fn the_carried_token_verb_answers_as_the_new_verb_with_its_notice() {
    let h = Host::new("token-carry");
    h.no_instance();
    let new = h.cmd("tehasbot adapter-token");
    let old = h.cmd("tehasbot github-token");
    rc(&new, 78);
    rc(&old, 78);
    has(&new.out, "no instance.env");
    has(
        &old.out,
        "command `github-token` is deprecated since 2.2: use `adapter-token`.",
    );
    let answered: Vec<&str> = old
        .out
        .lines()
        .filter(|l| !l.contains("is deprecated since"))
        .collect();
    assert_eq!(
        answered.join("\n"),
        new.out,
        "the old verb answers as the new one"
    );
    h.untouched();
}

#[test]
fn the_dead_writes_verb_refuses_both_its_old_words_with_plain_words_and_a_one() {
    let h = Host::new("writes-refused");
    let (tehas, bot) = (h.tehas(), h.bot());
    for given in [
        format!("{tehas} github writes"),
        format!("{bot} github-writes"),
    ] {
        let r = h.sh(&given);
        rc(&r, 1);
        has(
            &r.out,
            "the factory no longer keeps a list of the writes of a gh shim: the operator adapter makes them",
        );
    }
    h.untouched();
}

/// The old name draws nothing and reads nothing, with each flag it had, with
/// live files to draw and with no home: one line on standard error, exit 0.
#[test]
fn the_dead_screen_says_one_line_and_draws_nothing_with_any_of_its_flags() {
    let h = Host::new("top-dead");
    h.no_instance();
    let tehas = h.tehas();
    let said = "tehas top: this command shows nothing any more, and its name goes in 3.0: \
                tehas status shows the factory, its queue and its cycles, tehas console <issue> \
                one cycle, and the system's own top the load of the host";
    let each = || {
        for words in [
            "top",
            "top --once",
            "top --json",
            "top --every 5",
            "top --once --every 5",
            "top --help",
            "help top",
        ] {
            let r = h.sh(&format!("{tehas} {words} 2>/dev/null"));
            assert_eq!(r.out, "", "{words} on standard output");
            rc(&r, 0);
            let r = h.sh(&format!("{tehas} {words} 2>&1 >/dev/null"));
            rc(&r, 0);
            assert_eq!(r.out, said, "{words} on standard error");
        }
    };
    let live = tehas_core::home::Home::new(&h.home).live_dir();
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join("console-7.txt"), "one\n").unwrap();
    each();
    assert_eq!(entries(&live), 1, "the live files are as they were");
    fs::remove_dir_all(&h.home).unwrap();
    each();
    h.untouched();
}

#[test]
fn the_carried_check_word_answers_as_the_new_check_word_for_word_and_in_exit() {
    let h = Host::new("check-carry");
    let tehas = h.tehas();
    let new = h.sh(&format!("{tehas} adapter check"));
    let old = h.sh(&format!("{tehas} github check"));
    assert_eq!(old.rc, new.rc, "one exit for both words");
    has(
        &old.out,
        "command `tehas github` is deprecated since 2.2: use `tehas adapter`.",
    );
    let answered: Vec<&str> = old
        .out
        .lines()
        .filter(|l| !l.contains("is deprecated since"))
        .collect();
    assert_eq!(
        answered.join("\n"),
        new.out,
        "the old word answers as the new one"
    );
    h.untouched();
}

#[test]
fn the_check_before_setup_says_only_its_own_words() {
    let h = Host::new("check-no-setup");
    h.no_instance();
    let r = h.sh(&format!("{} adapter check", h.tehas()));
    rc(&r, 78);
    assert!(
        r.out.starts_with("tehas: no instance.env in "),
        "the first line is the clean one: {}",
        r.out
    );
    lacks(&r.out, "No such file or directory");
    h.untouched();
}

#[test]
fn an_instance_with_previews_off_is_78_and_says_so() {
    let h = Host::new("previews-off");
    let r = h.sh(&format!("{} preview", h.bot()));
    rc(&r, 78);
    assert_eq!(
        r.out,
        "tehas: TEHAS_PREVIEWS is not 1: this instance has no previews"
    );
    h.untouched();
}

// A bad argument is 64 and a text 0, whatever the settings hold.
#[test]
fn a_check_that_refuses_is_its_own_status_and_the_settings_are_not_read() {
    let h = Host::new("check-refuses");
    h.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    let (tehas, bot) = (h.tehas(), h.bot());
    for bad in [
        format!("{tehas} limit show"),
        format!("{tehas} pause a b"),
        format!("{tehas} stop"),
        format!("{tehas} check-product --what"),
        format!("{tehas} init-product --what"),
        format!("{tehas} dispatch --dryrun"),
        format!("{bot} dispatch --dry-run --help"),
        format!("{bot} preview --what"),
        format!("{bot} clean --what"),
        format!("{bot} adapter-token --print"),
        format!("{bot} refresh --what"),
    ] {
        let r = h.sh(&bad);
        rc(&r, 64);
        lacks(&r.out, "settings were read");
    }
    h.untouched();
}

#[test]
fn a_check_that_was_the_whole_answer_ends_0_and_neither_the_settings_nor_the_verb_are_reached() {
    let h = Host::new("check-answers");
    h.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    let (tehas, bot) = (h.tehas(), h.bot());
    for help in [
        format!("{tehas} stop 5 --help"),
        format!("{bot} dispatch --help"),
        format!("{bot} clean -h"),
        format!("{bot} refresh --help"),
    ] {
        let r = h.sh(&help);
        rc(&r, 0);
        lacks(&r.out, "settings were read");
    }
    h.untouched();
}

#[test]
fn a_word_that_is_not_text_is_refused_by_the_check_of_its_command_else_as_text() {
    let h = Host::new("not-text");
    let r = h.sh(&format!(r"{} stop $'\xff'", h.tehas()));
    rc(&r, 64);
    let r = h.sh(&format!(r"{} limit set $'\xff'", h.tehas()));
    rc(&r, 2);
    has(&r.out, "console: an argument is not UTF-8");
    h.untouched();
}

#[test]
fn the_status_is_the_verbs() {
    let h = Host::new("status");
    let r = h.sh(&format!("{} api --json", h.tehas()));
    rc(&r, 0);
    let r = h.sh(&format!("{} refresh --what", h.bot()));
    rc(&r, 64);
}

// What a command starts has what a shell's load exports, no more and no fewer.
#[test]
fn the_poll_is_given_what_a_shells_load_exports_no_more_and_no_fewer() {
    let h = Host::new("poll-env");
    h.stub(
        "env-of-a-child",
        r#"env -0 | sort -z | tr "\0" "\n" | grep -E "^(TEHAS|PI_ENSEMBLE|PI_RUKAS|GH_|GIT_)" | grep -v "^TEHAS_DISPATCH_CMD=" >"$T/child-env""#,
    );
    let checkout = h.home.join("repos/widget");
    h.minimal(&[
        "TEHAS_REFRESH_SLOTS=2",
        "SOMETHING_ELSE=x",
        &format!("TEHAS_WORK_REPO={}", checkout.display()),
    ]);
    fs::create_dir_all(&checkout).unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/widget.git",
        ],
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    ] {
        let out = tehas_core::testing::git()
            .arg("-C")
            .arg(&checkout)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    }
    fs::remove_file(h.t.join("bin/git")).unwrap();
    let child = h.t.join("bin/env-of-a-child");
    h.set_env(&[
        ("TEHAS_DISPATCH_CMD", &child.to_string_lossy()),
        ("TEHAS_STALE", "old"),
        ("PI_ENSEMBLE_STALE", "old"),
    ]);
    let r = h.sh(&format!("{} dispatch", h.tehas()));
    rc(&r, 0);
    let child_env = fs::read_to_string(h.t.join("child-env")).unwrap();
    lacks(&child_env, "STALE");
    has(&child_env, "TEHAS_REPO=acme/widget");
    has(&child_env, "PI_ENSEMBLE_IMAGE=");
    h.sh(&format!(
        r#". '{}/lib/config.sh'; tehas_load; env -0 | sort -z | tr '\0' '\n' | grep -E '^(TEHAS|PI_ENSEMBLE|PI_RUKAS|GH_|GIT_)' | grep -v '^TEHAS_DISPATCH_CMD=' >'{}/shell-env'"#,
        root().display(),
        h.t.display()
    ));
    let shell_env = fs::read_to_string(h.t.join("shell-env")).unwrap();
    assert_eq!(shell_env, child_env);
}

// The two the shell hands in, and the tree the console was told it stands in.
#[test]
fn tehas_and_tehasbot_hand_the_front_their_libexec_the_uid_and_the_bash_and_every_word() {
    let h = Host::new("front-words");
    let other = h.t.join("other");
    h.recording(&other);
    h.set_env(&[("TEHAS_CONSOLE", &other.to_string_lossy())]);
    let r = h.sh(&format!(
        r#"{} limit set --reason 'a b' && {} clean --dry-run && echo "$EUID $BASH""#,
        h.tehas(),
        h.bot()
    ));
    rc(&r, 0);
    let say = r.out.rsplit('\n').next().unwrap();
    let (uid, bash) = (
        say.rsplit_once(' ').unwrap().0,
        say.split_once(' ').unwrap().1,
    );
    let tree = h.tree.display();
    assert_eq!(
        h.calls("console").trim_end_matches('\n'),
        format!(
            "front {tree}/libexec {uid} {bash} tehas limit set --reason a b\nfront {tree}/libexec {uid} {bash} tehasbot clean --dry-run"
        )
    );
}

#[test]
fn the_previews_are_written_by_a_umask_their_server_can_read() {
    let h = Host::new("umask");
    let other = h.t.join("other");
    h.recording(&other);
    h.set_env(&[("TEHAS_CONSOLE", &other.to_string_lossy())]);
    let bot = h.bot();
    h.sh(&format!("umask 077; {bot} preview; {bot} clean"));
    assert_eq!(h.calls("umask").trim_end_matches('\n'), "0022\n0077");
}

#[test]
fn a_reader_that_left_before_the_text_is_141_as_for_every_command_and_says_nothing() {
    let h = Host::new("reader-left");
    let r = h.sh(&format!(
        "(sleep 0.2; {} help dispatch; echo $? >&2) | true",
        h.tehas()
    ));
    assert_eq!(r.out, "141");
    let r = h.sh(&format!(
        "(sleep 0.2; {} dispatch --help; echo $? >&2) | true",
        h.bot()
    ));
    assert_eq!(r.out, "141");
}

#[test]
fn no_console_is_78_names_the_command_and_the_fix_and_reads_nothing() {
    let h = Host::new("no-console");
    h.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    fs::rename(h.tree.join("libexec/console"), h.t.join("held")).unwrap();
    let tree = h.tree.display();
    let r = h.sh(&format!("{} limit show", h.tehas()));
    rc(&r, 78);
    assert_eq!(
        r.out,
        format!("tehas: no console at {tree}/libexec/console: run install.sh")
    );
    let r = h.sh(&format!("{} refresh", h.bot()));
    rc(&r, 78);
    assert_eq!(
        r.out,
        format!("tehasbot: no console at {tree}/libexec/console: run install.sh")
    );
}

cases!(with_no_instance_env {
    tehas_state_pack_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas state pack -";
    tehas_limit_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas limit";
    tehas_pause_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas pause";
    tehas_resume_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas resume";
    tehas_api_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas api";
    tehas_labels_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas labels";
    tehas_analytics_copy_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas analytics copy --to copy.db";
    tehas_drain_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas drain";
    tehas_history_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas history";
    tehas_stop_7_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas stop 7";
    tehas_mcp_serve_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas mcp serve";
    tehas_dispatch_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas dispatch";
    tehas_check_product_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas check-product";
    tehas_init_product_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehas init-product";
    tehasbot_health_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot health";
    tehasbot_status_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot status";
    tehasbot_mcp_serve_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot mcp serve";
    tehasbot_read_serve_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot read serve";
    tehasbot_dispatch_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot dispatch";
    tehasbot_preview_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot preview";
    tehasbot_refresh_pr_50_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot refresh --pr 50";
    tehasbot_clean_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot clean";
    tehasbot_github_token_with_no_instance_env_is_78_and_calls_and_writes_nothing: "tehasbot adapter-token";
});

cases!(with_a_setting_no_rule_allows {
    tehas_state_pack_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas state pack -";
    tehas_limit_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas limit";
    tehas_pause_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas pause";
    tehas_resume_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas resume";
    tehas_api_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas api";
    tehas_labels_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas labels";
    tehas_analytics_copy_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas analytics copy --to copy.db";
    tehas_drain_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas drain";
    tehas_history_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas history";
    tehas_stop_7_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas stop 7";
    tehas_mcp_serve_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas mcp serve";
    tehas_dispatch_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas dispatch";
    tehas_check_product_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas check-product";
    tehas_init_product_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehas init-product";
    tehasbot_health_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot health";
    tehasbot_status_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot status";
    tehasbot_mcp_serve_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot mcp serve";
    tehasbot_read_serve_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot read serve";
    tehasbot_dispatch_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot dispatch";
    tehasbot_preview_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot preview";
    tehasbot_refresh_pr_50_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot refresh --pr 50";
    tehasbot_clean_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot clean";
    tehasbot_github_token_with_a_setting_no_rule_allows_is_78_and_calls_and_writes_nothing: "tehasbot adapter-token";
});

cases!(with_an_instance_file_that_ends_its_shell {
    tehas_state_pack_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas state pack -";
    tehas_limit_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas limit";
    tehas_pause_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas pause";
    tehas_resume_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas resume";
    tehas_api_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas api";
    tehas_labels_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas labels";
    tehas_analytics_copy_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas analytics copy --to copy.db";
    tehas_drain_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas drain";
    tehas_history_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas history";
    tehas_stop_7_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas stop 7";
    tehas_mcp_serve_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas mcp serve";
    tehas_dispatch_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas dispatch";
    tehas_check_product_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas check-product";
    tehas_init_product_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehas init-product";
    tehasbot_health_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot health";
    tehasbot_status_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot status";
    tehasbot_mcp_serve_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot mcp serve";
    tehasbot_read_serve_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot read serve";
    tehasbot_dispatch_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot dispatch";
    tehasbot_preview_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot preview";
    tehasbot_refresh_pr_50_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot refresh --pr 50";
    tehasbot_clean_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot clean";
    tehasbot_github_token_with_an_instance_file_that_ends_its_shell_is_78_and_calls_and_writes_nothing: "tehasbot adapter-token";
});

cases!(with_no_tehas_repo {
    tehas_api_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas api";
    tehas_labels_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas labels";
    tehas_history_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas history";
    tehas_resume_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas resume";
    tehasbot_status_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehasbot status";
    tehas_dispatch_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas dispatch";
    tehasbot_dispatch_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehasbot dispatch";
    tehas_check_product_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas check-product";
    tehas_init_product_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas init-product";
    tehasbot_preview_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehasbot preview";
    tehasbot_clean_with_no_tehas_repo_is_78_and_calls_and_writes_nothing: "tehasbot clean";
});

cases!(writer_with {
    tehas_start_5_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas start 5", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_start_5_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas start 5", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_start_5_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas start 5", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_start_5_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas start 5", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_limit_set_cycles_2_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas limit set --cycles 2", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_limit_set_cycles_2_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas limit set --cycles 2", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_limit_set_cycles_2_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas limit set --cycles 2", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_limit_set_cycles_2_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas limit set --cycles 2", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_limit_clear_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas limit clear", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_limit_clear_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas limit clear", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_limit_clear_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas limit clear", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_limit_clear_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas limit clear", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_order_set_issues_5_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas order set --issues 5", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_order_set_issues_5_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas order set --issues 5", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_order_set_issues_5_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas order set --issues 5", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_order_set_issues_5_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas order set --issues 5", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_order_clear_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas order clear", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_order_clear_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas order clear", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_order_clear_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas order clear", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_order_clear_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas order clear", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_host_message_set_up_level_info_text_hi_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas host-message set up --level info --text hi", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_host_message_set_up_level_info_text_hi_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas host-message set up --level info --text hi", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_host_message_set_up_level_info_text_hi_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas host-message set up --level info --text hi", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_host_message_set_up_level_info_text_hi_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas host-message set up --level info --text hi", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_freeze_5_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas freeze 5", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_freeze_5_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas freeze 5", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_freeze_5_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas freeze 5", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_freeze_5_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas freeze 5", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_thaw_5_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas thaw 5", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_thaw_5_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas thaw 5", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_thaw_5_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas thaw 5", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_thaw_5_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas thaw 5", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_pause_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas pause", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_pause_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas pause", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_pause_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas pause", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_pause_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas pause", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_drain_with_tehas_repo_bad_is_78_and_calls_and_writes_nothing: "tehas drain", "TEHAS_REPO=bad", "TEHAS_REPO is not ";
    tehas_drain_with_tehas_repo_is_78_and_calls_and_writes_nothing: "tehas drain", "TEHAS_REPO=", "TEHAS_REPO is not ";
    tehas_drain_with_tehas_allowed_labelers_alice_bob_is_78_and_calls_and_writes_nothing: "tehas drain", "TEHAS_ALLOWED_LABELERS='alice  bob'", "TEHAS_ALLOWED_LABELERS is not ";
    tehas_drain_with_tehas_allowed_labelers_is_78_and_calls_and_writes_nothing: "tehas drain", "TEHAS_ALLOWED_LABELERS=", "TEHAS_ALLOWED_LABELERS is not ";
});
