use super::*;
use crate::testdir::TestDir;
use crate::testing::{tool_of_the_machine, DOCKER_BIN, GIT_BIN};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// A git for these cases: it reads words, settings and hooks as the version in
/// the file `version` does, and starts each hook that is left by writing its
/// name into `ran`. `keys` holds the settings' keys as git prints them, `hooks`
/// a line `<event> <name>` for each hook.
const STAND_IN: &str = r#"
d=$(dirname "$0"); off=$d/off.$$; : >"$off"; read -r now <"$d/version"
while :; do
  case ${1-} in
    -c) key=${2%%=*} value=${2#*=}; shift 2 ;;
    --config-env=*) spec=${1#--config-env=} key= value=; shift
      key=${spec%=*}; eval "value=\${${spec##*=}-missing}"
      [ "$value" != missing ] || exit 128 ;;
    --version) echo asked >>"$d/asked"; echo "git version $now"; exit ;;
    *) break ;;
  esac
  case $key=$value in hook.*.enabled=false) key=${key#hook.}; echo "${key%.enabled}" >>"$off" ;; esac
done
if [ "$1" = config ]; then
  echo config >>"$d/asked"; [ ! -e "$d/broken" ] || exit 128
  [ -s "$d/keys" ] && [ -z "${GIT_CONFIG-}" ] || exit 1
  cat "$d/keys"; exit
fi
own() { tr '\0' '\n' <"$d/keys" | sed -n 's/^hook\.\(.*\)\.[a-z]*$/\1/p' | grep -qxF -- "$1"; }
while read -r event name; do
  ! grep -qxF -- "$name" "$off" || continue
  case $now in 2.54.*) ;; *) own "$event" || ! grep -qxF -- "$event" "$off" || continue ;; esac
  echo "$event" >>"$d/ran"
done <"$d/hooks"
"#;

/// A question whose git left a helper running is answered in its time all the same.
#[test]
fn a_question_does_not_wait_for_a_helper() {
    let asked = |script: &str| {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", script]);
        let began = std::time::Instant::now();
        let said = answer_in(cmd, Duration::from_millis(500));
        assert!(began.elapsed() < Duration::from_secs(6), "{script}");
        said
    };
    let said = Some((Some(1), "said\n".to_string()));
    assert_eq!(asked("echo said; exit 1"), said);
    // What the helper had still to say is not known, so it is no answer.
    assert_eq!(asked("sleep 20 & echo said; exit 1"), None);
    assert_eq!(ASKED, Duration::from_secs(45));
    assert_eq!(asked("setsid sleep 8 & echo said"), None);
    assert_eq!(asked("echo said; sleep 20"), None);
    assert_eq!(asked("head -c 70000 /dev/zero"), None);
    assert_eq!(asked("printf '\\377'"), None);
}

struct Host(TestDir);

impl Host {
    /// A host with this git, and a repository whose settings hold these hooks,
    /// each an event and a name, and these other keys.
    fn new(version: &str, hooks: &[(&str, &str)], more: &[&str]) -> Host {
        let d = TestDir::new("git-pins");
        fs::write(d.join(GIT_BIN), STAND_IN).unwrap();
        fs::write(d.join("version"), format!("{version}\n")).unwrap();
        let mut keys = String::new();
        let mut lines = String::new();
        for (event, name) in hooks {
            keys += &format!("hook.{name}.event\0hook.{name}.command\0");
            lines += &format!("{event} {name}\n");
        }
        for key in more {
            keys += &format!("{key}\0");
        }
        fs::write(d.join("keys"), keys).unwrap();
        fs::write(d.join("hooks"), lines).unwrap();
        Host(d)
    }

    fn git(&self) -> Command {
        let mut cmd = Command::new("sh");
        cmd.arg(self.0.join(GIT_BIN));
        cmd
    }

    fn pins(&self) -> Pins {
        pins(&self.0.join(GIT_BIN).display().to_string(), || self.git())
    }

    fn lines(&self, file: &str) -> Vec<String> {
        let text = fs::read_to_string(self.0.join(file)).unwrap_or_default();
        text.lines().map(str::to_string).collect()
    }

    /// A call that starts each hook, with these pins or none: how it ended, and
    /// the events whose hook ran.
    fn commit(&self, pins: Option<&Pins>) -> (Option<i32>, Vec<String>) {
        let _ = fs::remove_file(self.0.join("ran"));
        let mut cmd = self.git();
        if let Some(pins) = pins {
            pins.put(&mut cmd);
        }
        let ended = cmd.arg("commit").status().unwrap();
        (ended.code(), self.lines("ran"))
    }
}

fn each_event() -> Vec<(&'static str, String)> {
    let named = |(n, event): (usize, &&'static str)| (*event, format!("own {n}=a.b"));
    EVENTS.iter().enumerate().map(named).collect()
}

#[test]
fn a_call_with_the_pins_runs_no_hook_that_the_settings_name() {
    let hooks = each_event();
    let hooks: Vec<(&str, &str)> = hooks.iter().map(|(e, n)| (*e, n.as_str())).collect();
    // A key of the settings that is named as an event is.
    let more = ["hook.pre-push.command", "hook.pre-commit.parallel"];
    for version in ["2.54.0", "2.55.1", "2.56.1", "2.57.0"] {
        for more in [&[][..], &more] {
            let host = Host::new(version, &hooks, more);
            assert_eq!(
                host.commit(None),
                (Some(0), EVENTS.iter().map(|e| e.to_string()).collect())
            );
            let none = (Some(0), vec![]);
            assert_eq!(host.commit(Some(&host.pins())), none, "{version} {more:?}");
        }
    }
}

#[test]
fn the_words_of_every_call_are_enough_for_a_git_that_reads_events() {
    let hooks = each_event();
    let hooks: Vec<(&str, &str)> = hooks.iter().map(|(e, n)| (*e, n.as_str())).collect();
    let host = Host::new("2.56.1", &hooks, &[]);
    let fixed = Pins {
        words: PINS.iter().map(|w| w.to_string()).collect(),
        named: false,
    };
    assert_eq!(host.commit(Some(&fixed)), (Some(0), vec![]));
}

#[test]
fn a_push_leaves_the_submodules_alone_whatever_the_settings_say() {
    let d = TestDir::new("git-pins-push");
    let git = |dir: &str, pins: &[&str], words: &[&str]| {
        let mut cmd = crate::testing::git();
        cmd.arg("-C").arg(d.path()).args(["-C", dir]);
        cmd.args(["-c", "user.name=t", "-c", "user.email=t@example.org"]);
        cmd.args(pins).args(words).output().unwrap()
    };
    let done = |dir: &str, words: &[&str]| {
        let out = git(dir, &[], words);
        assert!(out.status.success(), "{dir} {words:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let commit = ["commit", "-q", "--allow-empty", "-m", "a"];
    for bare in ["above.git", "part.git"] {
        done(".", &["init", "-q", "--bare", "-b", "main", bare]);
    }
    done(".", &["init", "-q", "-b", "main", "above"]);
    done(".", &["init", "-q", "-b", "main", "above/part"]);
    done("above", &["remote", "add", "origin", "../above.git"]);
    done("above/part", &["remote", "add", "origin", "../../part.git"]);
    done("above/part", &commit);
    done("above/part", &["push", "-q", "-u", "origin", "main"]);
    // git looks for submodules from the second commit on.
    done("above", &commit);
    done("above", &["push", "-q", "origin", "main"]);
    let pushed = done("part.git", &["rev-parse", "main"]);
    for setting in ["check", "on-demand"] {
        done("above", &["config", "push.recurseSubmodules", setting]);
        // A commit of the submodule that its upstream does not have.
        done("above/part", &commit);
        done("above", &["add", "part"]);
        done("above", &commit);
        let push = ["push", "-q", "origin", "main"];
        let pinned = git("above", PINS, &push);
        assert!(pinned.status.success(), "{setting}: {pinned:?}");
        assert_eq!(done("part.git", &["rev-parse", "main"]), pushed);
    }
    // Without the pins the same push looks: with `check` it is refused.
    done("above", &["config", "push.recurseSubmodules", "check"]);
    done("above/part", &commit);
    done("above", &["add", "part"]);
    done("above", &commit);
    let own = git("above", &[], &["push", "-q", "origin", "main"]);
    assert!(!own.status.success(), "{own:?}");
}

#[test]
fn a_hook_without_a_name_is_pinned_too() {
    let host = Host::new("2.54.0", &[], &["hook.event", "hook.command"]);
    let pins = host.pins();
    let last = pins.words().last().unwrap();
    assert_eq!(last, "--config-env=hook..enabled=TEHAS_HOOK_OFF");
}

#[test]
fn the_names_are_read_where_the_settings_can_name_hooks() {
    let hooks = [("pre-push", "mine")];
    for (version, asked) in [
        ("2.34.1", &["asked"][..]),
        ("2.53.0", &["asked"]),
        ("2.54.0", &["asked", "config", "config"]),
        ("2.56.1", &["asked", "config", "config"]),
        ("3.0.0", &["asked", "config", "config"]),
        ("of my own", &["asked", "config", "asked", "config"]),
    ] {
        let host = Host::new(version, &hooks, &[]);
        let (first, second) = (host.pins(), host.pins());
        assert_eq!(first, second);
        assert_eq!(host.lines("asked"), asked, "{version}");
        assert_eq!(
            first.words().len() > PINS.len(),
            asked.len() > 1,
            "{version}"
        );
        assert_eq!(first.words()[..PINS.len()], *PINS);
    }
}

#[test]
fn a_call_does_not_begin_where_the_names_cannot_be_read() {
    for version in ["2.54.0", "2.56.1"] {
        let host = Host::new(version, &[("pre-push", "mine")], &[]);
        fs::write(host.0.join("broken"), "").unwrap();
        assert_eq!(host.commit(Some(&host.pins())), (Some(128), vec![]));
        fs::remove_file(host.0.join("broken")).unwrap();
        let long = format!("hook.{}.event", "a".repeat(MOST as usize));
        fs::write(host.0.join("keys"), long).unwrap();
        assert_eq!(host.commit(Some(&host.pins())), (Some(128), vec![]));
        fs::write(host.0.join("keys"), b"hook.\xff.event\0").unwrap();
        assert_eq!(host.commit(Some(&host.pins())), (Some(128), vec![]));
    }
}

#[test]
fn a_caller_that_clears_the_environment_puts_the_pins_after_it() {
    let host = Host::new("2.54.0", &[("pre-push", "mine")], &[]);
    let start = || {
        let mut cmd = host.git();
        cmd.env_clear().env("PATH", "/usr/bin:/bin");
        cmd
    };
    let pins = pins(&host.0.join(GIT_BIN).display().to_string(), start);
    let mut cmd = start();
    pins.put(&mut cmd);
    assert_eq!(cmd.arg("commit").status().unwrap().code(), Some(0));
    assert_eq!(host.lines("ran"), [""; 0]);
}

#[test]
fn the_names_are_read_from_all_settings_whatever_file_the_environment_names() {
    let host = Host::new("2.54.0", &[("pre-push", "mine")], &[]);
    let start = || {
        let mut cmd = host.git();
        cmd.env("GIT_CONFIG", "/dev/null");
        cmd
    };
    let pins = pins(&host.0.join(GIT_BIN).display().to_string(), start);
    let last = pins.words().last().unwrap();
    assert_eq!(last, "--config-env=hook.mine.enabled=TEHAS_HOOK_OFF");
    assert_eq!(host.commit(Some(&pins)), (Some(0), vec![]));
}

#[test]
fn a_version_is_read_whatever_a_distribution_writes_behind_it() {
    for (said, version) in [
        ("git version 2.53.0\n", Some(Version(2, 53))),
        ("git version 2.43.0-1ubuntu7", Some(Version(2, 43))),
        ("git version 2.39.5 (Apple Git-154)", Some(Version(2, 39))),
        ("git version 2.54.0.windows.1", Some(Version(2, 54))),
        ("git version 2.56-rc1", Some(Version(2, 56))),
        ("git version 3.0.0", Some(Version(3, 0))),
        ("git version of my own", None),
        ("git version 2", None),
        ("git version 2.", None),
        ("2.53.0", None),
        ("", None),
    ] {
        assert_eq!(Version::read(said), version, "{said}");
    }
}

#[test]
fn a_git_is_tried_newer_or_not_read() {
    for (version, want) in [
        ("2.34.1", Standing::Tried(Version(2, 34))),
        ("2.53.0", Standing::Tried(Version(2, 53))),
        ("2.56.9", Standing::Tried(Version(2, 56))),
        ("2.57.0", Standing::Newer(Version(2, 57))),
        ("3.0.0", Standing::Newer(Version(3, 0))),
        ("of my own", Standing::Unread),
    ] {
        let host = Host::new(version, &[], &[]);
        let name = host.0.join(GIT_BIN).display().to_string();
        assert_eq!(standing(&name, || host.git()), want, "{version}");
    }
    let none = || Command::new("/nonexistent/git");
    assert_eq!(standing("/nonexistent/git", none), Standing::Unread);
}

const REAL: &str = include_str!("real_versions.sh");

/// The docker of this machine: under its name a test program finds a stand-in that refuses.
fn docker() -> PathBuf {
    tool_of_the_machine(DOCKER_BIN).expect("this machine has docker")
}

/// With the real versions, the oldest and the newest whose settings name hooks:
/// `cargo test -p tehas-core -- --ignored real_versions`. It needs docker and
/// the two images.
#[test]
#[ignore = "needs docker and the images alpine/git:v2.54.0 and alpine/git:latest"]
fn the_real_versions_run_no_hook_that_the_settings_name() {
    for tag in ["v2.54.0", "latest"] {
        let name = format!("tehas-git-pins-{}-{tag}", std::process::id());
        let started = Command::new(docker())
            .args([
                "run",
                "--rm",
                "--detach",
                "--network",
                "none",
                "--name",
                &name,
            ])
            .args(["--entrypoint", "sleep", &format!("alpine/git:{tag}"), "300"])
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(started.success(), "{tag}");
        let _gone = Gone(&name);
        let inside = |program: &[&str]| {
            let mut cmd = Command::new(docker());
            cmd.args(["exec", "-e", OFF, "-e"])
                .arg(format!("EVENTS={}", EVENTS.join(" ")))
                .arg(&name)
                .args(program);
            cmd
        };
        let each = |pins: Option<&Pins>| {
            let mut cmd = inside(&["sh", "-c", REAL, "sh", "each"]);
            if let Some(pins) = pins {
                pins.put(&mut cmd);
            }
            let out = cmd.output().unwrap();
            assert!(
                out.status.success(),
                "{tag}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap()
        };
        assert!(inside(&["sh", "-c", REAL, "sh", "plant"])
            .status()
            .unwrap()
            .success());
        let mut all: Vec<&str> = EVENTS.to_vec();
        all.sort();
        assert_eq!(each(None).lines().collect::<Vec<_>>(), all, "{tag}");
        let git = |dir: &Path| {
            let mut cmd = inside(&[GIT_BIN, "-C"]);
            cmd.arg(dir);
            cmd
        };
        let ask = || git(Path::new("/r"));
        let standing = standing(&name, ask);
        assert!(
            matches!(standing, Standing::Tried(_)),
            "{tag}: {standing:?}"
        );
        assert_eq!(each(Some(&pins(&name, ask))), "", "{tag}");
    }
}

struct Gone<'a>(&'a str);

impl Drop for Gone<'_> {
    fn drop(&mut self) {
        let _ = Command::new(docker())
            .args(["rm", "--force", self.0])
            .stdout(Stdio::null())
            .status();
    }
}
