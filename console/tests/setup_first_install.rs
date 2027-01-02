//! `tehas setup` on a fresh host with an upstream named and no adapter
//! host yet, run as libexec/setup execs it: the console's `setup run`
//! beside this repository's real install.sh. setup runs install.sh twice;
//! the first run's first install takes the owed file away and leaves
//! env.sh, so the second run is the first install only by setup's word.

#[path = "update/mod.rs"]
mod common;

use common::*;
use std::fs;
use tehas_core::home::{Home, State};

const SPKI: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

/// `console setup run` as libexec/setup execs it, on a fresh home.
fn setup(h: &Host) -> Run {
    h.sh(&format!(
        "'{}' setup run '{}' \"$(id -u)\" \"$BASH\" --endpoint http://models.example/v1 --no-build",
        h.console().display(),
        h.checkout.join("libexec").display()
    ))
}

#[test]
fn the_second_install_of_a_fresh_upstream_setup_is_still_the_first() {
    let mut h = Host::new("setup-first");
    let th = s(&h.home);
    h.instance_with(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
        &format!("TEHAS_WORK_REPO={th}/work"),
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        &format!("TEHAS_ADAPTER_UPSTREAM_SPKI=\"{SPKI}\""),
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
    ]);
    h.real_platform();
    // A directory stands at the product's clone, so the run asks gh
    // for no clone and leaves it as it is.
    fs::create_dir_all(h.home.join("work/.git")).unwrap();
    h.stub(
        "curl",
        "cat >/dev/null\necho '{\"data\":[{\"id\":\"test-model\"}]}'",
    );
    let r = setup(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    let deferred = r
        .out
        .matches("tehas: the ids of the accounts are asked for again at the end of this install")
        .count();
    assert_eq!(
        deferred, 2,
        "both installs read the first install: {}",
        r.out
    );
    lacks(&r.out, "nothing was installed");
    // No host answers at the end either: each run says what does not count, the
    // second too, which finds nothing to copy.
    let (_, second) = r.out.rsplit_once("asked for again at the end").unwrap();
    has(second, "tehas is up to date");
    for run in r.out.split("asked for again at the end").skip(1) {
        has(run, "no user id of an account is recorded");
    }
    has(&r.out, "no adapter host answers yet");
    assert!(
        !Home::new(&h.home).state(State::FirstInstall).exists(),
        "the first install finished"
    );
}

/// What install.sh runs at its end where the ids could not be had at its
/// start: it asks once more, and says whether they are on record now. Where they
/// were had it asks nothing. Both of its ends run it.
#[test]
fn the_end_of_an_install_asks_for_the_ids_it_owes() {
    let h = Host::new("late-ids");
    let install = root().join("install.sh");
    let text = fs::read_to_string(&install).unwrap();
    let start = text.find("\nlate_ids() {\n").unwrap();
    let body = &text[start..start + text[start..].find("\n}\n").unwrap() + 3];
    assert_eq!(text.lines().filter(|l| l.trim() == "late_ids").count(), 2);
    for (owed, rc, asked, said) in [
        (
            75,
            0,
            "ids record\n",
            "first install: the ids of the accounts are recorded",
        ),
        (
            75,
            78,
            "ids record\n",
            "no user id of an account is recorded",
        ),
        (0, 0, "", ""),
    ] {
        let calls = h.join("ids-calls");
        fs::write(&calls, "").unwrap();
        let ask = format!(
            "#!/bin/sh\necho \"$*\" >>'{}'\nexit {rc}\n",
            calls.display()
        );
        tehas_core::testing::write_exe(h.join("steps"), ask).unwrap();
        let steps = h.join("steps");
        let r = h.sh(&format!(
            "TEHAS_HOME=/h ids_rc={owed} steps_console='{}'\n{body}late_ids",
            steps.display()
        ));
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(fs::read_to_string(&calls).unwrap(), asked, "{}", r.out);
        assert!(r.out.contains(said), "{}", r.out);
        assert_eq!(r.out.trim().is_empty(), said.is_empty(), "{}", r.out);
    }
}

/// install.sh's one git, on the product checkout: it still sets the default
/// branch, and runs no hook of the checkout. What the caller gives git by the
/// environment stands, and a folder of hooks named there does not come back.
#[test]
fn the_install_s_git_runs_no_hook_of_the_checkout() {
    let h = Host::new("install-set-head-hook");
    let text = fs::read_to_string(root().join("install.sh")).unwrap();
    let start = text.find("\npinned_git() {").unwrap();
    let from = text.find("\nif [ -z \"${TEHAS_BRANCH:-}\" ]").unwrap();
    let block = &text[start..from + text[from..].find("\nfi\n").unwrap() + 4];
    has(block, "remote set-head");
    let (work, ran) = (h.join("product"), h.join("hook-ran"));
    let hooks = work.join(".git/hooks");
    let made = h.sh(&format!(
        "cd '{}' && export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null && git init -q -b trunk up &&
        git -C up -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m one &&
        git clone -q up product && git -C product remote set-url origin far:up &&
        git -C product remote set-head origin -d",
        h.join("").display()
    ));
    assert_eq!(made.rc, 0, "{}", made.out);
    fs::create_dir_all(&hooks).unwrap();
    tehas_core::testing::write_exe(
        hooks.join("reference-transaction"),
        format!("#!/bin/sh\ntouch '{}'\n", ran.display()),
    )
    .unwrap();
    let env = format!(
        "export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null TEHAS_WORK_REPO='{}'
        export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0='url.{}/.insteadOf' GIT_CONFIG_VALUE_0=far:
        export GIT_CONFIG_PARAMETERS=\"'core.hooksPath'='{}'\"
        names_upstream() {{ return 1; }}
        unset TEHAS_BRANCH",
        work.display(),
        h.join("").display().to_string().trim_end_matches('/'),
        hooks.display()
    );
    let head = "git -C \"$TEHAS_WORK_REPO\" -c core.hooksPath=/dev/null";
    // git itself runs it.
    let r = h.sh(&format!(
        "{env}\ngit -C \"$TEHAS_WORK_REPO\" remote set-head origin -a && {head} remote set-head origin -d"
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(ran.exists(), "the fixture's hook does not run");
    fs::remove_file(&ran).unwrap();
    let r = h.sh(&format!(
        "{env}\n{block}\n{head} symbolic-ref refs/remotes/origin/HEAD"
    ));
    assert_eq!(r.out.trim(), "refs/remotes/origin/trunk");
    assert!(!ran.exists(), "the checkout's hook ran");
}

/// The one place install.sh looks the default branch up over the
/// network runs no git of the person's home on the upstream path: a
/// libcurl that ignores NETRC looks for `~/.netrc` in HOME, and the
/// person's netrc login must answer no 401 through this child. The call
/// goes with HOME at the empty directory of the run's own, the one the
/// console makes for its own git.
#[test]
fn the_upstream_install_runs_its_network_git_with_the_run_own_home() {
    let mut h = Host::new("install-set-head-home");
    let th = s(&h.home);
    h.instance_with(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
        &format!("TEHAS_WORK_REPO={th}/work"),
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        &format!("TEHAS_ADAPTER_UPSTREAM_SPKI=\"{SPKI}\""),
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
    ]);
    h.real_platform();
    // The product's clone stands, and TEHAS_BRANCH is named nowhere, so
    // install.sh makes its one network git call. The stub git writes what
    // it was asked and the home it stands in.
    fs::create_dir_all(h.home.join("work/.git")).unwrap();
    h.stub(
        "curl",
        "cat >/dev/null\necho '{\"data\":[{\"id\":\"test-model\"}]}'",
    );
    // rev-parse passes to the real git: install.sh records the platform's
    // commit with it, and an empty answer would stop the install before
    // the call this law reads.
    let real_git = std::process::Command::new("which")
        .arg(tehas_core::testing::GIT_BIN)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    assert!(!real_git.is_empty(), "a real git stands beside the stub");
    tehas_core::testing::write_exe(
        h.join("bin/git"),
        format!(
            "#!/bin/sh\ncase \"$*\" in\n  *rev-parse*) exec {real_git} \"$@\" ;;\nesac\n{{\n  echo \"GIT $*\"\n  echo \"HOME=$HOME\"\n  echo \"NETRC=${{NETRC:-}}\"\n}} >>\"$T/git-calls\"\nexit 0\n"
        ),
    )
    .unwrap();
    let r = setup(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    let log = fs::read_to_string(h.join("git-calls")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.ends_with("remote set-head origin -a"))
        .unwrap_or_else(|| panic!("install.sh made its network git call: {log}"));
    assert_eq!(
        lines[at + 1],
        format!(
            "HOME={}",
            Home::new(&h.home).state_dir().join("git-home").display()
        ),
        "the network git runs with the home of the run's own, not the person's: {log}"
    );
    assert_eq!(
        lines[at + 2],
        "NETRC=/dev/null",
        "the call also names the empty netrc: {log}"
    );
}

/// A record of served calls switched on for setup stays on for the
/// install.sh it runs from the swept variables, and so for the
/// `console ids record` that install.sh runs: the network git of
/// install.sh sees the word.
#[test]
fn the_install_setup_runs_keeps_the_live_record() {
    let mut h = Host::new("install-live-record");
    let th = s(&h.home);
    h.instance_with(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
        &format!("TEHAS_WORK_REPO={th}/work"),
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        &format!("TEHAS_ADAPTER_UPSTREAM_SPKI=\"{SPKI}\""),
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
    ]);
    h.real_platform();
    let record = s(&h.join("calls.tsv"));
    h.env("TEHAS_LIVE_CALLS", &record);
    fs::create_dir_all(h.home.join("work/.git")).unwrap();
    h.stub(
        "curl",
        "cat >/dev/null\necho '{\"data\":[{\"id\":\"test-model\"}]}'",
    );
    let real_git = std::process::Command::new("which")
        .arg(tehas_core::testing::GIT_BIN)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    assert!(!real_git.is_empty(), "a real git stands beside the stub");
    tehas_core::testing::write_exe(
        h.join("bin/git"),
        format!(
            "#!/bin/sh\ncase \"$*\" in\n  *rev-parse*) exec {real_git} \"$@\" ;;\nesac\n{{\n  echo \"GIT $*\"\n  echo \"LIVE=${{TEHAS_LIVE_CALLS-unset}}\"\n}} >>\"$T/git-calls\"\nexit 0\n"
        ),
    )
    .unwrap();
    let r = setup(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    let log = fs::read_to_string(h.join("git-calls")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.ends_with("remote set-head origin -a"))
        .unwrap_or_else(|| panic!("install.sh made its network git call: {log}"));
    assert_eq!(
        lines[at + 1],
        format!("LIVE={record}"),
        "install.sh run by setup keeps the record: {log}"
    );
}

/// The same call as `tehas update` reaches it: install.sh runs in the
/// person's whole environment, with no hygiene of setup's behind the
/// spawn (on the update path the record's guard has given the process
/// the person's own names back before install.sh starts). The
/// environment install.sh itself gives this git must make it a
/// hygienic one, whichever command spawned it: the stub git must see
/// the empty netrc, no global or system gitconfig and no prompt
/// setting, and none of the person's credential names: no netrc of
/// theirs, no `XDG_CONFIG_HOME` behind a credential helper, no askpass
/// program, no environment gitconfig pair, no agent and no ssh of
/// theirs.
#[test]
fn the_upstream_update_run_s_network_git_gets_no_credential_of_the_person() {
    let mut h = Host::new("install-set-head-update");
    let th = s(&h.home);
    h.instance_with(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
        &format!("TEHAS_WORK_REPO={th}/work"),
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        &format!("TEHAS_ADAPTER_UPSTREAM_SPKI=\"{SPKI}\""),
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
    ]);
    h.real_platform();
    // The model list install.sh wants beside the instance settings: on
    // a real host the console's setup wrote it; this law runs the
    // install's own call alone.
    fs::write(
        h.instance_dir().join("models.json"),
        "{\"providers\": {\"test-provider\": {\"models\": [{\"id\": \"test-model\"}]}}}\n",
    )
    .unwrap();
    fs::create_dir_all(h.home.join("work/.git")).unwrap();
    // The run's own git home, as `tehas setup` leaves it on the upstream
    // road: the record of ids, which asks no gh, makes none of its own.
    fs::create_dir_all(Home::new(&h.home).state_dir().join("git-home")).unwrap();
    h.stub(
        "curl",
        "cat >/dev/null\necho '{\"data\":[{\"id\":\"test-model\"}]}'",
    );
    // The person's own names, as an update's process holds them: a
    // netrc, an XDG gitconfig with a credential helper, askpass
    // programs, an environment gitconfig pair, an agent and an ssh of
    // their own. No hygiene of setup's stands behind this run: on the
    // update path install.sh is spawned with the process's own
    // environment, and this is the whole of it.
    let person = h.join("person");
    fs::create_dir_all(&person).unwrap();
    fs::write(
        person.join(".netrc"),
        "machine github.com login person password x\n",
    )
    .unwrap();
    fs::create_dir_all(person.join(".config/git")).unwrap();
    fs::write(
        person.join(".config/git/config"),
        "[credential]\n\thelper = store --file=/opt/personal/creds\n",
    )
    .unwrap();
    tehas_core::testing::write_exe(person.join("askpass"), "#!/bin/sh\necho x\n").unwrap();
    h.env("NETRC", &s(&person.join(".netrc")));
    h.env("XDG_CONFIG_HOME", &s(&person.join(".config")));
    h.env("GIT_ASKPASS", &s(&person.join("askpass")));
    h.env("SSH_ASKPASS", &s(&person.join("askpass")));
    h.env(
        "GIT_CONFIG_PARAMETERS",
        "'credential.helper'='store --file=/opt/personal/creds'",
    );
    h.env("GIT_CONFIG_COUNT", "1");
    h.env("GIT_CONFIG_KEY_0", "credential.helper");
    h.env("GIT_CONFIG_VALUE_0", "store --file=/opt/personal/creds");
    h.env("SSH_AUTH_SOCK", "/run/user/1000/vscode-ssh-auth");
    h.env("GIT_SSH", "/opt/personal/ssh");
    h.env("GIT_SSH_COMMAND", "ssh -o ProxyJump=person@example");
    // The factory's helper, as host/env.sh exports it for the login shell
    // (lib/adapter-app.sh): the pairs that give git the factory's own
    // credential helper. They are environment pairs too, and the ask of a
    // private repository authenticates through them.
    h.env("GIT_CONFIG_COUNT", "2");
    h.env("GIT_CONFIG_KEY_0", "credential.https://github.com.helper");
    h.env("GIT_CONFIG_VALUE_0", "");
    h.env("GIT_CONFIG_KEY_1", "credential.https://github.com.helper");
    h.env(
        "GIT_CONFIG_VALUE_1",
        &format!("!{}/bin/tehasbot git-credential", s(&h.home)),
    );
    // The stub git writes the environment it stands in, marking a name
    // the environment holds nothing for. rev-parse passes to the real
    // git, as the install records the platform's commit with it.
    let real_git = std::process::Command::new("which")
        .arg(tehas_core::testing::GIT_BIN)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    assert!(!real_git.is_empty(), "a real git stands beside the stub");
    tehas_core::testing::write_exe(
        h.join("bin/git"),
        format!(
            "#!/bin/sh\ncase \"$*\" in\n  *rev-parse*) exec {real_git} \"$@\" ;;\nesac\n{{\n  echo \"GIT $*\"\n  echo \"HOME=${{HOME-<unset>}}\"\n  echo \"NETRC=${{NETRC-<unset>}}\"\n  echo \"GIT_CONFIG_GLOBAL=${{GIT_CONFIG_GLOBAL-<unset>}}\"\n  echo \"GIT_CONFIG_NOSYSTEM=${{GIT_CONFIG_NOSYSTEM-<unset>}}\"\n  echo \"GIT_TERMINAL_PROMPT=${{GIT_TERMINAL_PROMPT-<unset>}}\"\n  echo \"XDG_CONFIG_HOME=${{XDG_CONFIG_HOME-<unset>}}\"\n  echo \"GIT_ASKPASS=${{GIT_ASKPASS-<unset>}}\"\n  echo \"SSH_ASKPASS=${{SSH_ASKPASS-<unset>}}\"\n  echo \"GIT_CONFIG_PARAMETERS=${{GIT_CONFIG_PARAMETERS-<unset>}}\"\n  echo \"GIT_CONFIG_COUNT=${{GIT_CONFIG_COUNT-<unset>}}\"\n  echo \"GIT_CONFIG_KEY_0=${{GIT_CONFIG_KEY_0-<unset>}}\"\n  echo \"GIT_CONFIG_VALUE_0=${{GIT_CONFIG_VALUE_0-<unset>}}\"\n  echo \"GIT_CONFIG_KEY_1=${{GIT_CONFIG_KEY_1-<unset>}}\"\n  echo \"GIT_CONFIG_VALUE_1=${{GIT_CONFIG_VALUE_1-<unset>}}\"\n  echo \"SSH_AUTH_SOCK=${{SSH_AUTH_SOCK-<unset>}}\"\n  echo \"GIT_SSH=${{GIT_SSH-<unset>}}\"\n  echo \"GIT_SSH_COMMAND=${{GIT_SSH_COMMAND-<unset>}}\"\n}} >>\"$T/git-calls\"\nexit 0\n"
        ),
    )
    .unwrap();
    // The platform's real install.sh, run as the update spawns it: its
    // own call, in the environment above, with no hygiene of setup's
    // behind it.
    let r = h.sh(&format!("'{}'", h.checkout.join("install.sh").display()));
    assert_eq!(
        r.rc, 0,
        "install.sh went through in the update's environment: {}",
        r.out
    );
    has(
        &r.out,
        "the ids of the accounts are asked for again at the end of this install",
    );
    lacks(&r.out, "the run's own git home is not at");
    let log = fs::read_to_string(h.join("git-calls")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    let at = lines
        .iter()
        .rposition(|l| l.ends_with("remote set-head origin -a"))
        .unwrap_or_else(|| {
            panic!(
                "install.sh made its network git call: {log}\nrun said: {}",
                r.out
            )
        });
    let want = |name: &str, value: &str, why: &str| {
        assert_eq!(
            lines[at + lines_of(name)],
            format!("{name}={value}"),
            "{why}: {log}"
        );
    };
    assert_eq!(
        lines[at + 1],
        format!(
            "HOME={}",
            Home::new(&h.home).state_dir().join("git-home").display()
        ),
        "the network git runs with the home of the run's own: {log}"
    );
    want(
        "NETRC",
        "/dev/null",
        "the person's netrc goes before this git",
    );
    want(
        "GIT_CONFIG_GLOBAL",
        "/dev/null",
        "no global gitconfig of the person's stands behind this git",
    );
    want(
        "GIT_CONFIG_NOSYSTEM",
        "1",
        "no system gitconfig answers this git",
    );
    want(
        "GIT_TERMINAL_PROMPT",
        "0",
        "this git asks the person nothing at a terminal",
    );
    for name in [
        "XDG_CONFIG_HOME",
        "GIT_ASKPASS",
        "SSH_ASKPASS",
        "GIT_CONFIG_PARAMETERS",
        "SSH_AUTH_SOCK",
        "GIT_SSH",
        "GIT_SSH_COMMAND",
    ] {
        want(
            name,
            "<unset>",
            &format!("no {name} of the person's reaches this git"),
        );
    }
    // The person's own pairs are gone and the factory's stand in their
    // place: the ask authenticates through tehasbot's helper, which is how
    // the factory gives git its credential on the upstream path.
    want(
        "GIT_CONFIG_COUNT",
        "2",
        "the factory's helper pairs stand with their count",
    );
    want(
        "GIT_CONFIG_KEY_0",
        "credential.https://github.com.helper",
        "the empty first value drops the helpers git's files name",
    );
    want("GIT_CONFIG_VALUE_0", "", "the first value is empty");
    want(
        "GIT_CONFIG_KEY_1",
        "credential.https://github.com.helper",
        "the factory's helper pair stands",
    );
    want(
        "GIT_CONFIG_VALUE_1",
        &format!("!{}/bin/tehasbot git-credential", s(&h.home)),
        "the default branch lookup authenticates through the factory's helper",
    );
}

/// The line of the stub git's record that names `name`, counted from the
/// call's own line.
fn lines_of(name: &str) -> usize {
    const NAMES: &[&str] = &[
        "HOME",
        "NETRC",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_NOSYSTEM",
        "GIT_TERMINAL_PROMPT",
        "XDG_CONFIG_HOME",
        "GIT_ASKPASS",
        "SSH_ASKPASS",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG_KEY_0",
        "GIT_CONFIG_VALUE_0",
        "GIT_CONFIG_KEY_1",
        "GIT_CONFIG_VALUE_1",
        "SSH_AUTH_SOCK",
        "GIT_SSH",
        "GIT_SSH_COMMAND",
    ];
    NAMES.iter().position(|n| *n == name).unwrap() + 1
}
