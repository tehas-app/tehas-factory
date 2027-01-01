//! A secret can stand in the wrong setting. No line by which the real program refuses the
//! value of a setting, or cannot use it, says a secret in it: every setting, by every
//! command that a person or another program gives a value to or that reads one by itself.

mod common;

use common::{built, root, World};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Once;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// One that looks like a token, one with signs, one of small letters alone, and one with
/// digits: the mask knows the first alone by its look.
fn secrets() -> [String; 4] {
    let looks = ["ghp", "_kV7qm2Zr9tLw4xB8nC3dF6gH1jK5pQ0sT7uY"].concat();
    let plain = ["kV7-qm2Zr9_tLw4x", "correcthorse", "hunter2hunter"];
    [looks, plain[0].into(), plain[1].into(), plain[2].into()]
}

struct Said {
    rc: i32,
    /// Standard output, but for the load's, which is what the shell sets.
    out: String,
    err: String,
}

struct Host {
    w: World,
    /// What a load of the example gives a command, by name.
    loaded: BTreeMap<String, String>,
}

impl Host {
    fn new(name: &str) -> Host {
        let w = World::new(name);
        fs::create_dir_all(w.t().join("h/.config/tehas")).unwrap();
        fs::create_dir_all(w.t().join("h/tehas")).unwrap();
        // Nothing of the machine but the shell and who runs it: no docker, no systemctl, no git.
        fs::create_dir_all(w.t().join("path")).unwrap();
        for tool in ["bash", "id"] {
            let at = w.t().join("path").join(tool);
            std::os::unix::fs::symlink(Path::new("/usr/bin").join(tool), at).unwrap();
        }
        // A folder that others may write in is refused before a setting is read.
        let config = w.t().join("h/.config/tehas");
        fs::set_permissions(config, fs::Permissions::from_mode(0o700)).unwrap();
        let mut host = Host {
            w,
            loaded: BTreeMap::new(),
        };
        host.settings("");
        let said = host.run(&["settings", "load", &uid(), "/usr/bin/bash"], &[]);
        assert_eq!(said.rc, 0, "{}", said.err);
        for line in said.out.lines() {
            let word = line.strip_prefix("export ").and_then(|l| l.split_once('='));
            if let Some((name, value)) = word {
                let value = value.trim_matches('\'').to_string();
                host.loaded.insert(name.to_string(), value);
            }
        }
        assert!(host.loaded.len() > 50, "{}", host.loaded.len());
        host
    }

    /// The example's instance.env with `more` at its end.
    fn settings(&self, more: &str) {
        let example = fs::read_to_string(root().join("instances/example/instance.env")).unwrap();
        let file = self.w.t().join("h/.config/tehas/instance.env");
        fs::write(&file, format!("{example}\n{more}\n")).unwrap();
        let models = fs::read(root().join("instances/example/models.json")).unwrap();
        fs::write(file.with_file_name("models.json"), models).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn run(&self, words: &[&str], env: &[(&str, &str)]) -> Said {
        let home = self.w.t().join("h");
        let out = Command::new(env!("CARGO_BIN_EXE_console"))
            .args(words)
            // A home that is no path is a folder where the program runs.
            .current_dir(&home)
            .env_clear()
            .env("PATH", self.w.t().join("path"))
            .env("HOME", &home)
            .env("TEHAS_HOME", home.join("tehas"))
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        Said {
            rc: out.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&out.stdout).into_owned(),
            err: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// `tehas config set <pair>`, as bin/tehas starts it.
    fn config_set(&self, pair: &str) -> Said {
        let libexec = self.w.t().join("path");
        let libexec = libexec.to_str().unwrap();
        let front = ["front", libexec, &uid(), "/usr/bin/bash", "tehas"];
        self.run(&[&front[..], &["config", "set", pair]].concat(), &[])
    }

    /// `words` as a unit or another command starts them: the loaded settings in the
    /// environment, and `value` in one of them.
    fn with(&self, words: &[&str], name: &str, value: &str) -> Said {
        let mut env: Vec<(&str, &str)> = (self.loaded.iter())
            .filter(|(n, _)| *n != "TEHAS_HOME")
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        env.push((name, value));
        self.run(words, &env)
    }
}

/// The settings of the release, and one of each that ends in a name.
fn names() -> Vec<String> {
    let mut out: Vec<String> = (published().into_keys())
        .map(|name| name.replace("<NAME>", "A").replace("<ROLE>", "OPS"))
        .collect();
    // It has no rule of its own: the cleaner reads it.
    out.push("PI_ENSEMBLE_IMAGE".to_string());
    // Nor has this one, and a hold of the poll says why it is refused.
    out.push("TEHAS_SLICE_WAIT".to_string());
    out
}

/// Every setting that the release names, with the name of its rule.
fn published() -> BTreeMap<String, String> {
    let text = fs::read_to_string(root().join("api/settings-rules.json")).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    let word = |row: &Value, key: &str| row[key].as_str().map(str::to_string);
    let lists = doc
        .as_object()
        .unwrap()
        .values()
        .filter_map(Value::as_array);
    let out: BTreeMap<_, _> = lists
        .flatten()
        .filter_map(|row| Some((word(row, "name")?, word(row, "rule")?)))
        .collect();
    assert!(out.len() > 90, "{}", out.len());
    out
}

/// Whether eight signs of `secret` in a row stand in `said`.
fn holds(said: &str, secret: &str) -> bool {
    (0..=secret.len() - 8).any(|at| said.contains(&secret[at..at + 8]))
}

/// The value alone, and where a word of the setting can stand.
fn ways(name: &str, secret: &str) -> Vec<String> {
    let plugin = |name: &str, at: &str| format!("{name}=https://{at}@{COMMIT}");
    let mut out = vec![secret.to_string(), format!("{secret} {secret}")];
    match name {
        "TEHAS_PLUGINS" => out.extend([
            plugin(secret, "h.example/x"),
            plugin(&format!("{secret}-"), "h.example/x"),
            plugin(secret, "h.example//x"),
            plugin("a", &format!("h.example//{secret}/x")),
            plugin("a", &format!("u:{secret}@h.example/x")),
            format!("a=https://h.example/x@{secret}"),
            [plugin(secret, "h.example/x"), plugin(secret, "h.example/y")].join(" "),
        ]),
        "TEHAS_PLUGINS_OFF" => out.push(format!("{secret}-")),
        "TEHAS_PLUGIN_GRANTS_A" => {
            for word in ["", "action:", "skill:", "view:", "net:", "tool:"] {
                out.push(format!("{COMMIT} {word}{secret}"));
                out.push(format!("{COMMIT} {word}{secret} {word}{secret}"));
            }
        }
        "TEHAS_ISSUE_TYPES" => {
            out.extend([format!("bug={secret}"), format!("improvement=a {secret}=b")]);
        }
        "TEHAS_CLEAN_DIRS" => out.push(format!(".pi.{secret}")),
        "PI_RUKAS_FOLLOW" => {
            out.extend(["release", "branch", "commit"].map(|kind| format!("{kind}:{secret}")));
        }
        _ => {}
    }
    out
}

/// The account that runs the test: a file of another is refused before it is read.
fn uid() -> String {
    use std::os::unix::fs::MetadataExt;
    fs::metadata("/proc/self").unwrap().uid().to_string()
}

/// What each command says of `value` in the setting `name`, by the command.
fn asked(host: &Host, uid: &str, name: &str, value: &str) -> Vec<(&'static str, Said)> {
    let bash = "/usr/bin/bash";
    let plugins = format!("TEHAS_PLUGINS='a=https://h.example/x@{COMMIT}'\n");
    let before = if name == "TEHAS_PLUGINS" {
        ""
    } else {
        &plugins
    };
    host.settings(&format!("{before}{name}='{value}'"));
    let mut out = vec![
        ("load", host.run(&["settings", "load", uid, bash], &[])),
        (
            "require",
            host.run(&["settings", "require", uid, bash], &[]),
        ),
        (
            "findings",
            host.run(&["update", "findings", uid, bash], &[]),
        ),
        ("valid", host.run(&["settings", "valid", name, value], &[])),
    ];
    // What the load gives the shell to set has the value. The rest is its own words.
    let words = out[0].1.out.lines().filter(|l| !l.starts_with("export "));
    out[0].1.out = words.collect::<Vec<_>>().join("\n");
    host.settings("");
    out.push(("slice", host.with(&["slice", "room", "0"], name, value)));
    out.push(("check-product", host.with(&["check-product"], name, value)));
    out.push(("disk", host.with(&["disk"], name, value)));
    if name == "TEHAS_VERIFY_TIMEOUT" {
        let words = ["check-product", "--sandbox"];
        out.push(("the gates' time", host.with(&words, name, value)));
    }
    if name == "PI_ENSEMBLE_IMAGE" {
        out.push(("clean", host.run(&["clean", "image", value], &[])));
    }
    if ["TEHAS_MAX_CYCLES", "TEHAS_SLICE_CONTAINERS"].contains(&name) {
        out.push(("config", host.config_set(&format!("{name}={value}"))));
    }
    out
}

#[test]
fn no_refusal_of_a_setting_says_a_secret_in_it() {
    let (names, uid) = (names(), uid());
    // How often each command refused, so that none is asked in vain, and what was found.
    let mut refused: BTreeMap<&str, usize> = BTreeMap::new();
    let mut found: Vec<String> = Vec::new();
    std::thread::scope(|s| {
        let parts: Vec<_> = (0..8)
            .map(|part| {
                let (names, uid) = (&names, &uid);
                s.spawn(move || {
                    let host = Host::new(&format!("settings-secret-{part}"));
                    let mut said = Vec::new();
                    for name in names.iter().skip(part).step_by(8) {
                        for secret in secrets() {
                            for value in ways(name, &secret) {
                                for (verb, its) in asked(&host, uid, name, &value) {
                                    let text = its.out + &its.err;
                                    let bad = holds(&text, &secret);
                                    let bad = bad.then(|| format!("{verb} {name}={value}: {text}"));
                                    let no = its.rc != 0 && verb == "valid" || text.contains(name);
                                    said.push((verb, no, bad));
                                }
                            }
                        }
                    }
                    said
                })
            })
            .collect();
        for (verb, no, bad) in parts.into_iter().flat_map(|p| p.join().unwrap()) {
            *refused.entry(verb).or_default() += usize::from(no);
            found.extend(bad);
        }
    });
    let many = found.len();
    assert!(found.is_empty(), "{many} of them:\n{}", found.join("\n"));
    for verb in ["load", "findings", "valid"] {
        assert!(
            refused.get(verb).copied().unwrap_or(0) > 200,
            "{verb}: {refused:?}"
        );
    }
    for verb in [
        "require",
        "slice",
        "check-product",
        "clean",
        "config",
        "disk",
        "the gates\' time",
    ] {
        assert!(
            refused.get(verb).copied().unwrap_or(0) > 0,
            "{verb}: {refused:?}"
        );
    }
}

/// Each command of the program, with words that bring it as far as its settings: asked
/// with nothing loaded before it but what a poll would give it.
const COMMANDS: &str = "\
check-product | clean image | disk | epics | tickets | flags | init-product | dev
rukas follow | rukas target release:1.0 https://code.example/o/r | sandbox status
preview --repo o/r --max 1 | settings load @U | settings require @U | settings checkout
settings branch | settings required | settings words TEHAS_LEAN | settings rules --json
settings valid TEHAS_LEAN on | setup check | slice room 0 | health | ids | label 1
state check | status | shipped | tidy | plan 1 | usage | update findings @U
update release | update checkout | update wait
tehas status | tehas disk | tehas state check | tehas limit 1 | tehas order
tehas blockers | tehas preview | tehas start 1 | tehas phase 1 | tehas question 1
tehas answer 1 --file /dev/null | tehas pause | tehas analytics | tehas top
tehas console | tehas api snapshot | tehas labels | tehas plugin list
tehas host-message | tehas remote status | tehas resume | tehas drain | tehas history
tehas export | tehas stop | tehas freeze | tehas thaw | tehas dev | tehas dev-login
tehas mcp | tehas version | tehas wake | tehas epics | tehas github writes
tehas read-cert show | tehas read-key list | tehas read confirm | tehasbot read
tehasbot health | tehasbot status | tehasbot mcp | tehasbot adapter-token
tehasbot github-token | tehasbot git-credential get | tehasbot github-writes
run tehas check-product | run tehas init-product | run tehas plan 1 | run tehas work 1
run tehas index | run tehas config list | run tehas plugin list | run tehas status
run tehasbot cycle 1 | run tehasbot push-probe | run tehasbot plugin-gate
run tehasbot clean --dry-run | run tehasbot dispatch | run tehasbot preview
run tehasbot refresh --pr 1 | front tehas status";

/// What may be said of a setting that no command can use, with the reason.
const SAID: [(&str, &str, &str); 2] = [
    // The folder that the whole program lives in: every path that a line names begins with it.
    ("", "TEHAS_HOME", "the folder of the installation"),
    // Any word can be a branch, and this is the command's whole answer.
    ("settings branch", "TEHAS_BRANCH", "the answer itself"),
];

/// The commands that the sources of the program know, in the words that start them.
fn in_the_sources() -> Vec<String> {
    let read = |file: &str| fs::read_to_string(root().join("console").join(file)).unwrap();
    // The text of one function: from its first line to the bracket that ends it.
    let body = |file: &str, begins: &str| {
        let text = read(file);
        let at = text
            .find(begins)
            .unwrap_or_else(|| panic!("{file}: no {begins}"));
        let end = text[at..].find("\n}\n").unwrap();
        text[at..at + end].to_string()
    };
    // The words in quotes before the arrow of each arm of a match.
    let arms = |text: &str, front: &str| -> Vec<String> {
        let mut out = Vec::new();
        for line in text.lines().map(str::trim) {
            let Some(rest) = line.strip_prefix(front).filter(|_| line.contains("=>")) else {
                continue;
            };
            let first = rest.split("=>").next().unwrap();
            out.extend(first.split('"').next().map(str::to_string));
        }
        out
    };
    let mut out = arms(&body("src/main.rs", "\nfn main() -> ExitCode {"), "Some(\"");
    for (of, begins, front) in [
        ("tehas", "pub fn tehas(given", "\""),
        ("tehasbot", "pub fn tehasbot(given", "Some(\""),
    ] {
        let words = arms(&body("src/commands.rs", begins), front);
        out.extend(words.iter().map(|word| format!("{of} {word}")));
    }
    for of in ["tehas", "tehasbot"] {
        let words = arms(
            &body("src/run.rs", "\nfn command("),
            &format!("[\"{of}\", \""),
        );
        out.extend(words.iter().map(|word| format!("run {of} {word}")));
    }
    let words = arms(&body("ops/src/settings.rs", "\npub fn main(given"), "[\"");
    out.extend(words.iter().map(|word| format!("settings {word}")));
    assert!(out.len() > 85, "{}: {out:?}", out.len());
    out
}

/// The programs that a command of the console gives its place to.
const BESIDE: [&str; 5] = [
    "store",
    "tehas-cycle",
    "tehas-dispatch",
    "tehas-mcp",
    "tehas-plugin-gate",
];

/// Puts those programs beside the console and in the home, where install.sh has both in one
/// folder, and makes the store's database: a command that finds none ends before a setting
/// is read, and was asked in vain.
fn install_the_programs(host: &Host) {
    static BUILT: [Once; 5] = [const { Once::new() }; 5];
    for (name, once) in BESIDE.iter().zip(&BUILT) {
        for folder in ["path", "h/tehas/libexec"] {
            let folder = host.w.t().join(folder);
            fs::create_dir_all(&folder).unwrap();
            tehas_core::testing::link_exe(built(name, once), folder.join(name)).unwrap();
        }
    }
    let home = host.w.t().join("h/tehas");
    let words = "init --version v0.0.0 --instance instance --repo acme/widget --commit";
    fs::create_dir_all(tehas_core::home::Home::new(&home).state_dir()).unwrap();
    let made = Command::new(home.join("libexec/store"))
        .args(words.split(' ').chain([COMMIT]))
        .env("TEHAS_HOME", &home)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

/// A command that reads its settings by itself has no load before it that refuses them.
/// Each command is asked with each setting of the release holding a made-up secret, and the
/// real program answers where it gives its place to one. A command that is new is a red
/// here: write it into [`COMMANDS`].
#[test]
fn each_command_is_asked_with_each_setting_and_says_no_secret() {
    let uid = uid();
    let commands: Vec<&str> = COMMANDS.split(['|', '\n']).map(str::trim).collect();
    for word in in_the_sources() {
        let starts = |c: &&str| *c == word || c.starts_with(&format!("{word} "));
        assert!(
            commands.iter().any(starts),
            "`console {word}` is asked by no test what it says of a refused setting"
        );
    }
    let secret = &secrets()[3];
    let names = names();
    let said = |part: usize| {
        let host = Host::new(&format!("settings-secret-each-{part}"));
        install_the_programs(&host);
        let (mut found, mut named) = (Vec::new(), 0);
        for command in commands.iter().skip(part).step_by(16) {
            let bash = "/usr/bin/bash";
            let libexec = host.w.t().join("path").display().to_string();
            let words: Vec<&str> = match command.split_once(' ') {
                Some((first @ ("run" | "front"), rest)) => [first, &libexec, &uid, bash]
                    .into_iter()
                    .chain(rest.split(' '))
                    .collect(),
                _ => command.split(' ').collect(),
            };
            let words: Vec<&str> = words
                .into_iter()
                .flat_map(|w| {
                    if w == "@U" {
                        vec![&*uid, bash]
                    } else {
                        vec![w]
                    }
                })
                .collect();
            for name in &names {
                if SAID
                    .iter()
                    .any(|(c, n, _)| n == name && command.starts_with(c))
                {
                    continue;
                }
                let its = host.with(&words, name, secret);
                // A load gives the shell the value to set.
                let out = its.out.lines().filter(|l| !l.starts_with("export "));
                let text = out.collect::<Vec<_>>().join("\n") + &its.err;
                named += usize::from(its.rc != 0 && text.contains(name.as_str()));
                let vain = [
                    "cannot run (run install.sh)",
                    "is not installed (run install.sh)",
                ];
                let vain = vain.iter().any(|w| text.contains(w))
                    || text.contains(": no tehas-") && text.contains("(run install.sh)");
                assert!(!vain, "{command} came to no program: {text}");
                if holds(&text, secret) {
                    found.push(format!("{command}, {name}: {text}"));
                }
            }
        }
        (found, named)
    };
    let all: Vec<_> = std::thread::scope(|s| {
        let said = &said;
        let parts: Vec<_> = (0..16).map(|part| s.spawn(move || said(part))).collect();
        parts.into_iter().map(|p| p.join().unwrap()).collect()
    });
    let found: Vec<String> = all.iter().flat_map(|(found, _)| found.clone()).collect();
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
    let named: usize = all.iter().map(|(_, named)| named).sum();
    assert!(named > 100, "{named}: they were asked in vain");
}

/// The gate as its unit starts it: a setting that it cannot use stops it with 78, by the
/// name of the setting and without the value.
#[test]
fn the_gate_stops_at_a_setting_and_says_no_secret_in_it() {
    static BUILT: Once = Once::new();
    let gate = built("tehas-plugin-gate", &BUILT);
    let secret = "hunter2hunter";
    for (name, value) in [
        ("TEHAS_REPO", secret.to_string()),
        ("TEHAS_PLUGIN_ACCESS", secret.to_string()),
        ("TEHAS_PLUGIN_GATE_ADDR", secret.to_string()),
        ("TEHAS_PLUGINS", secret.to_string()),
        (
            "TEHAS_PLUGINS",
            format!("a=https://u:{secret}@h.example/x@{COMMIT}"),
        ),
        ("TEHAS_PLUGINS_OFF", format!("{secret}-")),
        ("TEHAS_PLUGIN_GRANTS_A", format!("{COMMIT} {secret}")),
        (
            "TEHAS_PLUGIN_GRANTS_A",
            format!("{COMMIT} net:{secret} net:{secret}"),
        ),
    ] {
        let out = Command::new(&gate)
            .env_clear()
            .env("TEHAS_PLUGIN", "on")
            .env("TEHAS_HOME", "/no/such/home")
            .env("TEHAS_DOMAIN", "tehas.example")
            .env("TEHAS_REPO", "acme/widget")
            .env("TEHAS_PLUGIN_ACCESS", "read")
            .env("TEHAS_PLUGIN_GATE_ADDR", "127.0.0.1:8095")
            .env("TEHAS_PLUGINS", format!("a=https://h.example/x@{COMMIT}"))
            .env("TEHAS_PLUGIN_GRANTS_A", COMMIT)
            .env(name, &value)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = [out.stdout, out.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert_eq!(out.status.code(), Some(78), "{name}={value}: {said}");
        assert!(said.contains(name), "{name}={value}: {said}");
        assert!(!said.contains(secret), "{name}={value}: {said}");
    }
}

/// What `tehas setup` is given, by an option or by the files that it fills in from: the
/// refusal names what is wrong and not what was typed.
#[test]
fn setup_says_no_secret_that_it_refuses() {
    let host = Host::new("settings-secret-setup");
    let (uid, bash) = (uid(), "/usr/bin/bash");
    let libexec = host.w.t().join("path").display().to_string();
    let good = [
        ("--repo", "acme/widget"),
        ("--labelers", "alice"),
        ("--endpoint", "https://models.example/v1"),
    ];
    let ask = |option: &str, value: &str, env: &[(&str, &str)]| {
        let mut words = vec!["setup", "run", &libexec, &uid, bash, "--new-app"];
        for (o, v) in good {
            words.extend([o, if o == option { value } else { v }]);
        }
        if !good.iter().any(|(o, _)| *o == option) && !option.is_empty() {
            words.extend([option, value]);
        }
        host.run(&words, env)
    };
    let signs = |secret: &str| format!("{secret}!{secret}");
    for secret in secrets() {
        for option in [
            "--repo",
            "--labelers",
            "--endpoint",
            "--provider",
            "--model",
            "--app-name",
            "--app-owner",
            "--upstream",
            "--control-issue",
        ] {
            let said = ask(option, &signs(&secret), &[]);
            assert!(said.rc != 0, "{option}: {}", said.out + &said.err);
            let text = said.out + &said.err;
            assert!(!holds(&text, &secret), "{option}: {text}");
        }
        // Left in the shell beside an app of the options. The number is not said there: the
        // options' and the file's stand before it.
        let mut words = vec!["setup", "run", &libexec, &uid, bash];
        words.extend(good.iter().flat_map(|(o, v)| [*o, *v]));
        words.extend(["--app-id", "4242", "--app-key-file", "/dev/null"]);
        let said = host.run(&words, &[("TEHAS_ADAPTER_APP_KEY", &secret)]);
        let text = said.out + &said.err;
        assert!(said.rc != 0, "{text}");
        assert!(text.contains("has TEHAS_ADAPTER_APP_KEY set"), "{text}");
        assert!(!holds(&text, &secret), "{text}");
        // From the file, with no option that stands before it.
        for name in [
            "TEHAS_REPO",
            "TEHAS_ALLOWED_LABELERS",
            "TEHAS_ADAPTER_APP_ID",
            "TEHAS_ADAPTER_APP_KEY",
        ] {
            host.settings(&format!("{name}='{}'", signs(&secret)));
            let words = ["setup", "run", &libexec, &uid, bash];
            let said = host.run(&words, &[]);
            assert!(said.rc != 0, "{name}: {}", said.out + &said.err);
            let text = said.out + &said.err;
            assert!(!holds(&text, &secret), "{name}: {text}");
        }
        host.settings("");
    }
}

/// A command that lacks a setting sends the person to the file of the instance: it needs
/// two wrong settings at once, and no other test here gives two.
#[test]
fn a_setting_that_is_missing_is_told_without_the_folder_that_is_no_path() {
    let host = Host::new("settings-secret-missing");
    for secret in secrets() {
        for command in ["adapter-token", "github-token"] {
            let words = ["tehasbot", command];
            let said = host.run(&words, &[("TEHAS_INSTANCE_DIR", &secret)]);
            let text = said.out + &said.err;
            let wants = "is not set (see the instance.env of TEHAS_INSTANCE_DIR)";
            assert!(said.rc == 78 && text.contains(wants), "{command}: {text}");
            assert!(!holds(&text, &secret), "{command}: {text}");
        }
    }
}

/// Setup in a shell that names another folder than the factory's units read writes nothing.
#[test]
fn setup_refuses_a_folder_that_the_units_do_not_read_and_says_no_secret_in_it() {
    let host = Host::new("settings-secret-units");
    host.settings("");
    let (uid, bash) = (uid(), "/usr/bin/bash");
    let libexec = host.w.t().join("path").display().to_string();
    for secret in secrets() {
        let words = ["setup", "run", &libexec, &uid, bash];
        let said = host.run(&words, &[("TEHAS_INSTANCE_DIR", &secret)]);
        let text = said.out + &said.err;
        let wants =
            "TEHAS_INSTANCE_DIR of this shell is TEHAS_INSTANCE_DIR, and the factory's units read";
        assert!(said.rc != 0 && text.contains(wants), "{text}");
        assert!(text.contains("nothing was changed"), "{text}");
        assert!(!holds(&text, &secret), "{text}");
    }
}

/// What a person types after `config set` can be the value alone.
#[test]
fn config_set_says_no_word_that_holds_a_secret() {
    let host = Host::new("settings-secret-word");
    for secret in secrets() {
        for word in [
            secret.clone(),
            format!("{secret}=1"),
            format!("TEHAS_{secret}=1"),
        ] {
            let said = host.config_set(&word);
            assert_eq!(said.rc, 64, "{}", said.err);
            assert!(!holds(&(said.out + &said.err), &secret), "{word}");
        }
    }
    // One of capitals and digits alone has the signs of a setting's name.
    let capitals = "KQ7XZP2LM9RTW4BV";
    let said = host.config_set(&format!("{capitals}=1"));
    assert_eq!(said.rc, 64, "{}", said.err);
    assert!(said.err.contains("the name in argument 1"), "{}", said.err);
    assert!(!holds(&(said.out + &said.err), capitals));
}

/// A name of a plugin that keeps its rule can be a password too: it is said by its place.
#[test]
fn a_plugin_that_is_off_and_not_there_is_named_by_its_place() {
    let host = Host::new("settings-secret-off");
    host.settings(&format!(
        "TEHAS_PLUGINS='a=https://h.example/x@{COMMIT}'\nTEHAS_PLUGINS_OFF='a correcthorse'"
    ));
    let said = host.run(&["settings", "load", &uid(), "/usr/bin/bash"], &[]);
    assert_eq!(said.rc, 78);
    let want = "word 2 of TEHAS_PLUGINS_OFF names no plugin of TEHAS_PLUGINS";
    assert!(said.err.contains(want), "{}", said.err);
    assert!(!said.err.contains("correcthorse"), "{}", said.err);
}

/// The files of the programs and scripts that name a setting outside of a test, without
/// the two that hold the rules themselves.
fn readers() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut folders = vec![root().join("console"), root().join("lib")];
    folders.extend([root().join("libexec"), root().join("host/sandbox")]);
    let mut files = ["install.sh", "bootstrap.sh", "host/env.sh"]
        .map(|f| root().join(f))
        .to_vec();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let at = entry.unwrap().path();
            let name = at.file_name().unwrap().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".rs").unwrap_or(&name);
            let of_tests = ["tests", "testing", "testdir", "testenv", "_test"];
            let test = name == "target"
                || at.is_dir() && name.contains("test")
                || of_tests.iter().any(|end| stem.ends_with(end))
                || name.contains("fuzz");
            if test || name == "xtask" || name.contains("_laws") || name == "samples.rs" {
                continue;
            }
            if at.is_dir() {
                folders.push(at);
            } else {
                files.push(at);
            }
        }
    }
    for at in files {
        let name = at
            .strip_prefix(root())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let rust = name.ends_with(".rs");
        let rules = ["settings/rules.rs", "settings/unruled.rs"];
        if rules.iter().any(|r| name.ends_with(r)) || !(rust || !name.contains("console/")) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&at) else {
            continue;
        };
        let text = if rust {
            tehas_core::testing::product_code(&text)
        } else {
            text
        };
        let comment = if rust { "//" } else { "#" };
        let code = text
            .lines()
            .filter(|l| !l.trim_start().starts_with(comment));
        out.push((name, code.collect::<Vec<_>>().join("\n")));
    }
    out.sort();
    out
}

/// Each setting, how a line may say its value where tehas cannot use it, and each file
/// that names it. Where this is red for a new setting or a new file, look at what is said
/// there of the value: by tehas_core::settings::failed_word, named or folder. Then write
/// the row, which the failure prints.
#[test]
fn each_setting_has_a_row_that_says_who_names_it() {
    let sources = readers();
    let mut want = String::new();
    for (name, rule) in published() {
        let (stem, whole) = match name.split_once('<') {
            Some((stem, _)) => (stem, false),
            None => (name.as_str(), true),
        };
        let quoted = format!("\"{stem}{}", if whole { "\"" } else { "" });
        let named = |text: &str| {
            text.contains(&quoted)
                || ["$", "${"].iter().any(|front| {
                    text.match_indices(&format!("{front}{stem}"))
                        .any(|(at, m)| {
                            let next = text[at + m.len()..].chars().next().unwrap_or(' ');
                            !whole || !(next.is_ascii_alphanumeric() || next == '_')
                        })
                })
        };
        let of: Vec<&str> = (sources.iter())
            .filter(|(_, text)| named(text))
            .map(|(file, _)| file.as_str())
            .collect();
        let said = match rule.as_str() {
            // The one that is said as it stands, see SAID.
            "path" if name == "TEHAS_HOME" => "the folder of the installation",
            "path" | "scratch-dir" | "checkout" => "an absolute path",
            "repo" => "the name of a repository",
            "plugins" | "plugin-off" | "plugin-grants" | "issue-types" | "logins"
            | "workarounds" | "clean-dirs" | "egress-hosts" | "mcp-keys" | "spki-pins"
            | "host-aliases" => "a word by its place",
            "one-word" if name == "TEHAS_BRANCH" => "the name of a branch",
            "token" => "never",
            _ => "a short plain word",
        };
        let of = if of.is_empty() {
            "the rules alone".to_string()
        } else {
            of.join(" ")
        };
        want += &format!("{name} | {rule} | {said} | {of}\n");
    }
    let at = root().join("console/tests/fixtures/settings-said.txt");
    let have = fs::read_to_string(&at).unwrap_or_default();
    let new: Vec<&str> = want
        .lines()
        .filter(|l| !have.lines().any(|h| h == *l))
        .collect();
    let gone: Vec<&str> = have
        .lines()
        .filter(|l| !want.lines().any(|w| w == *l))
        .collect();
    let (new, gone) = (new.join("\n"), gone.join("\n"));
    assert!(
        have == want,
        "not in settings-said.txt:\n{new}\nnot so any more:\n{gone}"
    );
}
