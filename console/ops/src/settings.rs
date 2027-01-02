//! The settings of the instance, for lib/config.sh to take over.
//!
//!   console settings load <euid> [<bash>]
//!
//! What tehas_load does, as lines for a shell to eval: standard output holds
//! the exports, whether the load was refused or not. Exit 78 when it was
//! refused, with its line on standard error, then every other line of
//! instance.env and ~/.config/tehas/env that sets a setting tehas 1.0 renamed
//! or removed or a line of a feature still being built ([`refused`]): the load
//! stops at the first, and an update names them all at once.
//!
//! instance.env is shell, so a shell of its own runs it, on the environment
//! this load leaves after its sweep. What the file prints itself is not shown:
//! standard output is what the caller evals. `<euid>` is the shell's
//! EUID, the default image's name; `<bash>` is the shell's BASH, so a load
//! needs nothing on PATH.
//!
//!   console settings valid <name> <value>
//!
//! Exit 1 with the reason on standard output when `value` is no value of
//! `name`. With no name and value, standard input holds pairs of NUL-ended
//! words, and each pair is answered with its status and reason, NUL-ended.
//!
//!   console settings words <name>
//!
//! The words a setting takes, for what ships to be held against them.
//!
//!   console settings require <euid> [<bash>]
//!
//! tehas_require_instance_settings: a load as above, then exit 78 with one line
//! on standard error unless every setting an instance has to set itself is set
//! and valid, and a `PI_RUKAS_FOLLOW` the load gives is a line this release's
//! sandbox image can run. Nothing goes to standard output.
//!
//!   console settings required
//!
//! The settings an instance has to set itself, one name per line: what
//! `require` checks, and what tehas_load hands a shell as _tehas_required.
//!
//!   console settings rules --json
//!
//! The rules a value of each setting is checked with, built from TABLE: what
//! api/settings-rules.json holds, for a tool with no factory to check
//! instance.env values. A rule's `reason` is what the check says for its
//! refused example.
//!
//!   console settings checkout | branch
//!
//! tehas_checkout and tehas_branch, as tehas_core holds them: 0, or 78 with the
//! line. The same test file holds them against lib/config.sh.
//!
//! [`load_here`] and [`require`] are tehas_load and tehas_require for this
//! program, `console run` their caller, and [`loaded`] both for a command with no
//! shell before it.

use rustix::fs::{memfd_create, MemfdFlags};
use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::process::{Command, Stdio};
use tehas_core::env_file::{self, Entry};
use tehas_core::exit;
use tehas_core::features;
use tehas_core::jq::{self, J};
use tehas_core::kept::{self, Folder};
use tehas_core::rukas::{self, Reach};
use tehas_core::sandbox;
use tehas_core::settings::load::{self, Host, Sourced, Vars};
use tehas_core::settings::renamed;
use tehas_core::settings::rules::{self, Setting, When, TABLE};
use tehas_core::settings::INSTANCE_SETTINGS;

/// fd 3 keeps the list from everything the file starts. `set -a` is off for the
/// list, so its own two names stay out of it. The list is made with builtins:
/// the file's PATH may hold nothing. Standard input is the file that keeps what
/// the shell says while it reads "$0" ([`complaint`]); it moves to fd 4, and
/// "$0" gets an empty standard input. What "$0" prints itself is thrown away.
/// The lines after it are not traced, whatever options "$0" leaves on.
const SOURCE: &str = r#"exec 3>&1 1>&2 4<&0 0</dev/null
set -a
if . "$0" >/dev/null 3>&- 2>&4 4>&-; then { set +axv; } 2>/dev/null; __tehas_rc=0; else { set +axv; } 2>/dev/null; __tehas_rc=1; fi
compgen -e | while IFS= read -r __tehas_n; do printf '%s=%s\0' "$__tehas_n" "${!__tehas_n}" >&3; done
exit "$__tehas_rc"
"#;

struct Real {
    bash: String,
    /// Where warnings go instead of standard error, when a caller keeps them.
    warned: Option<Vec<String>>,
    /// The shell said something while it read a file: what it left unset may be
    /// a line it could not run.
    complained: bool,
}

impl Host for Real {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let mut file = File::open(path).ok()?;
        let mut bytes = Vec::new();
        Some(file.read_to_end(&mut bytes).map_or(Vec::new(), |_| bytes))
    }

    fn source(&mut self, file: &str, vars: &Vars) -> Sourced {
        let env = vars
            .iter()
            .filter(|(name, _)| *name != b"BASH_ENV")
            .map(|(k, v)| (OsStr::from_bytes(k), OsStr::from_bytes(v)));
        // Both in memory, not a pipe: what the file leaves running may hold them open. A
        // background subshell of it has the list's too, whatever SOURCE closes: bash
        // keeps a copy of fd 3 for itself while it reads the file.
        let in_memory = |name: &str| {
            memfd_create(name, MemfdFlags::CLOEXEC)
                .map(File::from)
                .map_err(io::Error::from)
        };
        let whole = |file: &mut File| {
            let mut all = Vec::new();
            file.rewind().and_then(|()| file.read_to_end(&mut all))?;
            io::Result::Ok(all)
        };
        let done = in_memory("tehas-said").and_then(|said| {
            let mut list = in_memory("tehas-settings")?;
            let status = Command::new(&self.bash)
                .args(["-c", SOURCE, file])
                .env_clear()
                .envs(env)
                .stdin(said.try_clone()?)
                .stdout(list.try_clone()?)
                .stderr(Stdio::inherit())
                .status()?;
            Ok((status, whole(&mut list)?, said))
        });
        match done {
            Ok((status, list, mut said)) => {
                let read = whole(&mut said);
                let words = read.as_deref().unwrap_or_default();
                if read.is_err() || !words.is_empty() {
                    self.complained = true;
                    eprintln!("tehas: {}", complaint(file, words));
                }
                Sourced {
                    vars: pairs(&list),
                    ok: status.success() && !list.is_empty(),
                }
            }
            Err(_) => Sourced {
                vars: Vec::new(),
                ok: false,
            },
        }
    }

    fn warn(&mut self, line: &str) {
        match &mut self.warned {
            Some(kept) => kept.push(line.to_string()),
            None => eprintln!("tehas: {line}"),
        }
    }

    fn cpus(&mut self) -> i64 {
        let said = Command::new("nproc")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match said {
            Ok(said) if said.status.success() => String::from_utf8_lossy(&said.stdout)
                .trim()
                .parse()
                .unwrap_or(1),
            _ => 1,
        }
    }
}

/// What is said in place of `words`, the shell's own while it read `file`: the
/// numbers of the lines they are about and nothing else of them. host/env.sh says
/// the same of the files it reads itself.
fn complaint(file: &str, words: &[u8]) -> String {
    let lead = format!("{file}: ");
    let mut lines: Vec<u64> = String::from_utf8_lossy(words)
        .lines()
        // `<file>: line 2: ...`, the word for "line" in the person's language.
        .filter_map(|l| l.strip_prefix(&lead)?.split_once(' '))
        .filter_map(|(_, rest)| {
            let end = rest.find(|c: char| !c.is_ascii_digit())?;
            rest[..end].parse().ok()
        })
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let lines: Vec<String> = lines.iter().map(u64::to_string).collect();
    let at = match lines.as_slice() {
        [] => "about a line that is not NAME=value".to_string(),
        [one] => format!("at line {one}"),
        many => format!("at lines {}", many.join(", ")),
    };
    format!("{file}: the shell complained {at}; the text is not shown here")
}

/// NUL-ended NAME=value entries.
pub(crate) fn pairs(list: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    list.split(|b| *b == 0)
        .filter_map(|entry| {
            let at = entry.iter().position(|b| *b == b'=')?;
            Some((entry[..at].to_vec(), entry[at + 1..].to_vec()))
        })
        .collect()
}

/// The variables a load starts from.
pub(crate) fn this_environment() -> Vars {
    Vars::new(env::vars_os().map(|(k, v)| (k.into_vec(), v.into_vec())))
}

/// tehas_instance_dir.
pub(crate) fn instance_dir(vars: &Vars) -> Folder {
    let host = Real {
        bash: String::new(),
        warned: None,
        complained: false,
    };
    load::instance_dir(vars, &host)
}

/// A refused load's line, `tehas: ` and all, then every other row of
/// api/renames-1.0.tsv and every line of a feature still being built set in
/// `<dir>/instance.env` and `<config>/env`: the load stops at the first.
/// `bash` is the shell the load ran instance.env through.
pub(crate) fn refused(
    line: String,
    dir: &Folder,
    config: &Folder,
    loaded: &Vars,
    bash: &str,
) -> Vec<String> {
    let instance = dir.file(kept::INSTANCE_ENV).display().to_string();
    let sourced = sourced_instance(&instance, loaded, bash);
    let mut found = renamed_lines(&instance, config, &sourced);
    for line in building_lines(&instance, config, &sourced) {
        if !found.contains(&line) {
            found.push(line);
        }
    }
    if !found.contains(&line) {
        found.insert(0, line);
    }
    found
}

/// instance.env as its shell read it: what the load left when it got past
/// the source, else the file sourced once through the same host the load
/// reads it with. The load sweeps the environment before it sources, so a
/// setting name standing in the load's own variables came from the file.
/// Every instance.env line the list names is decided on these values, so
/// the list reads a line exactly where the load reads it, on a comment, a
/// quote or a repeated line alike.
fn sourced_instance(instance: &str, loaded: &Vars, bash: &str) -> Vars {
    if loaded.is_set("TEHAS_ADAPTER_UPSTREAM") {
        return loaded.clone();
    }
    let mut host = Real {
        bash: bash.to_string(),
        warned: None,
        complained: false,
    };
    // A file the load could not read sets nothing, and bash would print its
    // own error for it before the refusal.
    if host.read(instance).is_none() {
        return Vars::new([]);
    }
    Vars::new(host.source(instance, loaded).vars)
}

/// What `file` leaves set when the load's own shell runs it with `vars` as its
/// environment, or the load's words for a file no shell can read. For `tehas
/// setup`, which needs a path of instance.env before any load.
pub(crate) fn source_of(file: &str, vars: &Vars, bash: &str) -> Result<Vars, String> {
    let mut host = Real {
        bash: bash.to_string(),
        warned: None,
        complained: false,
    };
    let sourced = host.source(file, vars);
    if !sourced.ok {
        return Err(format!("{file} could not be read as shell"));
    }
    Ok(Vars::new(sourced.vars))
}

/// Every row of api/renames-1.0.tsv the instance and the credential file
/// still set with a value the load would not take quietly, as the load
/// words each. The instance's rows are decided from the values its sourced
/// instance.env left, never by a second text reader: the same values answer
/// `names_upstream`, so the list and the load cannot part on comments,
/// quotes or repeated lines (with an upstream named the bot login line the
/// manager writes is read, not refused (load.rs `renamed`), and telling the
/// operator to take it out would break the factory it stands on). The
/// credential file is the host's, and the load reads it as text, reading
/// no line of it, with an upstream named or not (load.rs `renamed` reads
/// it with false): every row set there is refused, the bot login row
/// included.
fn renamed_lines(instance: &str, config: &Folder, sourced: &Vars) -> Vec<String> {
    let upstream = load::names_upstream(&sourced.text("TEHAS_ADAPTER_UPSTREAM"));
    let mut found: Vec<String> = renamed::rows()
        .into_iter()
        .filter(|row| !(upstream && renamed::read_when_upstream(row.old)))
        .filter(|row| sourced.is_set(row.old) && !renamed::quiet(row.old, &sourced.text(row.old)))
        .map(|row| format!("tehas: {} (see {instance})", row.why()))
        .collect();
    let creds = config.file(kept::ENV).display().to_string();
    found.extend(
        renamed::found_in(&fs::read(&creds).unwrap_or_default(), &creds, false)
            .into_iter()
            .map(|line| format!("tehas: {line}")),
    );
    found
}

/// Every line of a building feature's the instance and the credential file
/// set, as the load words each: the instance's from the values its sourced
/// instance.env left (tehas_core::features::found_in_vars), the credential
/// file from its text, as the load reads that file as text.
fn building_lines(instance: &str, config: &Folder, sourced: &Vars) -> Vec<String> {
    let mut found: Vec<String> = features::found_in_vars(sourced, instance)
        .into_iter()
        .map(|line| format!("tehas: {line}"))
        .collect();
    let creds = config.file(kept::ENV).display().to_string();
    found.extend(
        features::found_in(&fs::read(&creds).unwrap_or_default(), &creds)
            .into_iter()
            .map(|line| format!("tehas: {line}")),
    );
    found
}

/// [`refused`] for a load that started from `start` and left `loaded`,
/// the line without its `tehas: `.
fn refused_from(start: &Vars, loaded: &Vars, line: &str, bash: &str) -> Vec<String> {
    let config = Folder::of_home(Path::new(&start.text("HOME")));
    refused(
        format!("tehas: {line}"),
        &instance_dir(start),
        &config,
        loaded,
        bash,
    )
}

/// tehas_load on `vars`, for a program that runs what follows itself. Err is
/// the line for standard error, without its `tehas: `.
pub(crate) fn load_into(vars: &mut Vars, uid: &str, bash: &str) -> Result<(), String> {
    let mut host = Real {
        bash: bash.to_string(),
        warned: None,
        complained: false,
    };
    load::load(vars, &mut host, uid)
}

/// What the load of this process's instance gives a switch it drops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    On,
    /// Off, or not set.
    Off,
    /// The words say why it is neither for certain.
    Unsure(&'static str),
}

/// What instance.env, run as the load runs it, gives the switch `name`, which
/// the load warns of and drops. No value is shown.
pub(crate) fn dropped_switch(name: &str) -> Result<Switch, String> {
    let mut host = Real {
        bash: "bash".to_string(),
        warned: None,
        complained: false,
    };
    let given = load::given_by_instance(&mut this_environment(), &mut host, name)?;
    Ok(match given.map(|value| rules::switch(&value)) {
        Some(Some(true)) => Switch::On,
        Some(None) => Switch::Unsure("it holds neither on nor off"),
        _ if host.complained => Switch::Unsure("the shell complained while it read instance.env"),
        Some(Some(false)) | None => Switch::Off,
    })
}

/// The host a load runs on, its warnings kept and not written: for a load
/// that checks settings a person has not yet written.
pub(crate) fn quiet_host(bash: &str) -> impl Host {
    Real {
        bash: bash.to_string(),
        warned: Some(Vec::new()),
        complained: false,
    }
}

/// [`load_into`], with the load's warnings kept in `warned` instead of
/// written, each without its `tehas: `.
pub(crate) fn load_keeping_warnings(
    vars: &mut Vars,
    uid: &str,
    bash: &str,
    warned: &mut Vec<String>,
) -> Result<(), String> {
    let mut host = Real {
        bash: bash.to_string(),
        warned: Some(Vec::new()),
        complained: false,
    };
    let got = load::load(vars, &mut host, uid);
    warned.extend(host.warned.unwrap_or_default());
    got
}

fn run_load(uid: &str, bash: &str) -> u8 {
    let start = this_environment();
    let mut vars = start.clone();
    let got = load_into(&mut vars, uid, bash);
    if io::stdout()
        .write_all(&load::script(&start, &vars))
        .is_err()
    {
        return exit::SETTINGS;
    }
    match got {
        Ok(()) => 0,
        Err(line) => {
            say_refused(&start, &vars, &line, bash);
            exit::SETTINGS
        }
    }
}

fn say_refused(start: &Vars, loaded: &Vars, line: &str, bash: &str) {
    for line in refused_from(start, loaded, line, bash) {
        eprintln!("{line}");
    }
}

fn run_require(uid: &str, bash: &str) -> u8 {
    let start = this_environment();
    let mut vars = start.clone();
    if let Err(line) = load_into(&mut vars, uid, bash) {
        say_refused(&start, &vars, &line, bash);
        return exit::SETTINGS;
    }
    match instance_refusal(&vars).or_else(|| crate::rukas::too_old(&vars)) {
        Some(line) => {
            eprintln!("{line}");
            exit::SETTINGS
        }
        None => 0,
    }
}

/// tehas_require_instance_settings on what a load left: what `require`,
/// install.sh and tehas setup refuse an instance for. The load alone, which
/// every poll and cycle runs, does not ask it.
pub(crate) fn instance_refusal(vars: &Vars) -> Option<String> {
    refusal(&INSTANCE_SETTINGS, vars).or_else(|| follow_refusal(vars))
}

/// The line for a loaded `PI_RUKAS_FOLLOW` whose newest release is older or
/// newer than what this release's sandbox image is built on (rukas::reach):
/// the host would take this release's programs with no image that can run
/// them. An update asks `require` of the tree it is about to run before it
/// switches, so a console that has no such check of its own is stopped here
/// by the release it would switch to.
fn follow_refusal(vars: &Vars) -> Option<String> {
    let follow = vars.text("PI_RUKAS_FOLLOW");
    let (major, minor) = rukas::LINES.floor;
    let (why, set) = match rukas::reach(&follow, &rukas::LINES) {
        Reach::Taken => return None,
        Reach::Below => (
            format!("a line whose newest release is older than the v{major}.{minor} the sandbox image of this release runs"),
            format!("release:{major}.{minor}"),
        ),
        Reach::Past => (
            "pi-rukas releases this version cannot build its sandbox image on".to_string(),
            rukas::LINES.follow.to_string(),
        ),
    };
    let dir = vars.text("TEHAS_INSTANCE_DIR");
    let file = tehas_core::settings::instance_file(&dir);
    Some(format!(
        "tehas: PI_RUKAS_FOLLOW={follow} follows {why}; drop the line to follow the pin this release carries, or, on a host that runs 2.4 already, set PI_RUKAS_FOLLOW={set} (see {file})"
    ))
}

// tehas_require: the first of `names` that is not set, or holds no value of its
// rule. A name set to spaces only counts as not set.
pub(crate) fn refusal(names: &[&str], vars: &Vars) -> Option<String> {
    let bad = load::bad(vars);
    let dir = vars.text("TEHAS_INSTANCE_DIR");
    let file = tehas_core::settings::instance_file(&dir);
    names.iter().find_map(|name| {
        if vars.text(name).trim_matches(' ').is_empty() {
            return Some(format!("tehas: {name} is not set (see {file})"));
        }
        let (_, reason) = bad.iter().find(|(bad, _)| bad == name)?;
        Some(format!(
            "tehas: {} (see {file})",
            tehas_core::settings::invalid(name, reason)
        ))
    })
}

/// tehas_load on this process's own environment, so all it starts is given the
/// settings. Call it before any thread. Err is the status, 78, the line said on
/// standard error. Ok is what was loaded, for [`require`].
pub fn load_here(uid: &str, bash: &str) -> Result<Vars, u8> {
    let start = this_environment();
    let mut vars = start.clone();
    let got = load_into(&mut vars, uid, bash);
    let (dropped, set) = load::changes(&start, &vars);
    for name in dropped {
        env::remove_var(OsStr::from_bytes(name));
    }
    for (name, value) in set {
        env::set_var(OsStr::from_bytes(name), OsStr::from_bytes(value));
    }
    match got {
        Ok(()) => Ok(vars),
        Err(line) => {
            say_refused(&start, &vars, &line, bash);
            Err(exit::SETTINGS)
        }
    }
}

/// The settings as the files have them now, for a step that has waited since
/// `start` was loaded. The process's own environment stays as it is, and a
/// warning is not said a second time.
pub(crate) fn read_again(start: &Vars) -> Result<Vars, String> {
    let uid = sandbox::user();
    let uid = uid.split(':').next().unwrap_or_default();
    let mut vars = start.clone();
    load_keeping_warnings(&mut vars, uid, "bash", &mut Vec::new())?;
    Ok(vars)
}

/// tehas_require on what [`load_here`] loaded.
pub fn require(names: &[&str], vars: &Vars) -> Result<(), u8> {
    match refusal(names, vars) {
        Some(line) => {
            eprintln!("{line}");
            Err(exit::SETTINGS)
        }
        None => Ok(()),
    }
}

/// tehas_load then tehas_require, for a command with no shell before it to say
/// who it runs as.
pub fn loaded(names: &[&str]) -> Result<(), u8> {
    let uid = sandbox::user();
    let uid = uid.split(':').next().unwrap_or_default();
    require(names, &load_here(uid, "bash")?)
}

/// The settings `tehas update` rewrites, each old name with its new one. 2.0
/// rewrites none: a setting is kept, dropped with a warning (`IGNORED` of
/// tehas_core's load) or refused. A rewrite table, when one is added, lives in
/// console/ops/src/update/rewrites.rs and is read here.
fn rewrites() -> &'static [(&'static str, &'static str)] {
    &[]
}

/// `cargo xtask config-check`: the settings of the instance directory `dir`
/// held against this version, as `tehas update` holds them before it installs
/// (update::findings::settings_findings), with no file's owner judged and
/// nothing of this machine's home read. One line for each setting the load
/// drops, as its own warning names it, one for each finding, then `pass` or
/// `fail`; true on a pass. A finding can hide the stages after it, so a fail
/// is run again once it is put right.
///
/// `env`, when given, is a file in the form of ~/.config/tehas/env that
/// stands for the host's ([`host_env`]). Its settings are given to the load
/// as env.sh gives that file's, and a name it holds as
/// [`env_file::REDACTED`] counts as set with its value unchecked.
pub fn config_check(dir: &str, env: Option<&str>, bash: &str) -> (Vec<String>, bool) {
    // The load takes an absolute path only.
    let dir = fs::canonicalize(dir).map_or_else(|_| dir.to_string(), |d| d.display().to_string());
    let text = fs::read(format!("{dir}/instance.env")).unwrap_or_default();
    let names = load::names_in(&text);
    let mut out = Vec::new();
    for (old, new) in rewrites() {
        if names.iter().any(|n| n == old) {
            out.push(format!("changed {old} -> {new}"));
        }
    }
    // A home that does not exist, so no credential file and no other file of
    // this machine takes part.
    let mut vars = Vars::new([
        (b"HOME".to_vec(), b"/nonexistent".to_vec()),
        (b"TEHAS_INSTANCE_DIR".to_vec(), dir.as_bytes().to_vec()),
    ]);
    let mut redacted = Vec::new();
    if let Some(file) = env {
        match host_env(file) {
            Ok(host) => {
                for (name, value) in host.values {
                    vars.set(&name, value);
                }
                redacted = host.redacted;
            }
            Err((name, why)) => {
                out.push(format!("fail {name}: {why}"));
                out.push("fail".to_string());
                return (out, false);
            }
        }
    }
    let uid = sandbox::user();
    let uid = uid.split(':').next().unwrap_or_default().to_string();
    let mut warned = Vec::new();
    let found = crate::update::findings::settings_findings(vars, bash, |vars| {
        load_keeping_warnings(vars, &uid, bash, &mut warned)
            .map_err(|line| format!("tehas: {line}"))?;
        // After the load, which would check the marker as a value.
        for name in &redacted {
            vars.set(name, env_file::REDACTED);
        }
        Ok(())
    });
    for line in &warned {
        let name = line.split(' ').next().unwrap_or_default();
        match load::dropped_reason(name) {
            Some(reason) => out.push(format!("dropped {name}: {reason}")),
            None => out.push(format!("warning: {line}")),
        }
    }
    for line in &found {
        let why = line.strip_prefix("tehas: ").unwrap_or(line);
        let name = named(why, &names);
        out.push(format!("fail {name}: {why}{}", managed(&name, why)));
    }
    let pass = found.is_empty();
    out.push(if pass { "pass" } else { "fail" }.to_string());
    (out, pass)
}

/// What a host env file gives [`config_check`]: the values for the load,
/// and the names that are set and not shown.
struct HostEnv {
    values: Vec<(String, String)>,
    redacted: Vec<String>,
}

/// The host env file `file`, read as tehas_core::env_file reads it. Each
/// name must be one the host's file may set (rules::in_host_env) and each
/// value one of its rule. TEHAS_HOME and TEHAS_INSTANCE_DIR are checked and
/// not given: the check reads nothing of a home and names its directory
/// itself. Err is the name to report and why, never a value; a name that does
/// not start as a setting's is reported by its line's number.
fn host_env(file: &str) -> Result<HostEnv, (String, String)> {
    let refuse = |name: &str, why: String| Err((name.to_string(), format!("{why} (see {file})")));
    let Ok(text) = fs::read_to_string(file) else {
        return refuse("env", "the file cannot be read as text".to_string());
    };
    let entries = match env_file::entries(&text) {
        Ok(entries) => entries,
        Err(why) => return refuse("env", why),
    };
    let mut host = HostEnv {
        values: Vec::new(),
        redacted: Vec::new(),
    };
    for (name, (line, entry)) in entries {
        if !rules::ours(&name) {
            return refuse(
                "env",
                format!("line {line} sets a name that is not a setting of ~/.config/tehas/env"),
            );
        }
        if !rules::in_host_env(&name) {
            return refuse(
                &name,
                format!("{name} is not a setting of ~/.config/tehas/env"),
            );
        }
        let value = match entry {
            Entry::Value(value) if value.is_empty() => continue,
            Entry::Value(value) => Some(value),
            Entry::Redacted => None,
        };
        if let Some(Err(why)) = value.as_ref().map(|v| rules::check(&name, v)) {
            return refuse(&name, tehas_core::settings::invalid(&name, &why));
        }
        if name == "TEHAS_HOME" || name == "TEHAS_INSTANCE_DIR" {
            continue;
        }
        match value {
            Some(value) => host.values.push((name, value)),
            None => host.redacted.push(name),
        }
    }
    Ok(host)
}

/// What a refusal of a required model setting that is not set adds: a
/// manager that renders instance.env for the factories it runs gives these
/// itself, so a directory it manages is checked as it pushes the file.
fn managed(name: &str, why: &str) -> &'static str {
    if name.starts_with("PI_ENSEMBLE_")
        && INSTANCE_SETTINGS.contains(&name)
        && why.starts_with(&format!("{name} is not set"))
    {
        "; a manager that renders instance.env supplies it, so check the instance.env it pushes"
    } else {
        ""
    }
}

/// The setting a refusal is about: the first word of it that the instance
/// sets, else its first word that is a setting's name, else the file it is
/// about: models.json when it names that file, else instance.env.
fn named(why: &str, names: &[String]) -> String {
    // A model that the list has not is the list's fault, though the line names a setting.
    if why.starts_with("models.json does not list ") {
        return "models.json".to_string();
    }
    let words: Vec<&str> = why
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .collect();
    words
        .iter()
        .find(|w| names.iter().any(|n| n == *w))
        .or_else(|| {
            words
                .iter()
                .find(|w| w.starts_with("TEHAS_") || w.starts_with("PI_ENSEMBLE_"))
        })
        .map_or_else(
            || {
                if why.contains("models.json") {
                    "models.json"
                } else {
                    "instance.env"
                }
                .to_string()
            },
            |w| w.to_string(),
        )
}

/// Why `value` is no value of the setting, through the mask: others show this answer.
fn why(name: &str, value: &str) -> Option<String> {
    let why = rules::check(name, value).err()?;
    Some(tehas_core::text::masked_seen(&why))
}

fn valid_stream() -> u8 {
    let mut input = Vec::new();
    if io::stdin().read_to_end(&mut input).is_err() {
        return 1;
    }
    let mut out = Vec::new();
    let words: Vec<&[u8]> = input.split(|b| *b == 0).collect();
    let (pairs, _) = words.as_chunks::<2>();
    for [name, value] in pairs {
        let (name, value) = (
            String::from_utf8_lossy(name),
            String::from_utf8_lossy(value),
        );
        let answer = match why(&name, &value) {
            Some(reason) => format!("1\0{reason}\0"),
            None => "0\0\0".to_string(),
        };
        out.extend_from_slice(answer.as_bytes());
    }
    u8::from(io::stdout().write_all(&out).is_err())
}

/// The word api/settings-rules.json gives a row's `when`.
fn when_word(when: When) -> &'static str {
    match when {
        When::Always => "always",
        When::Given => "given",
        When::Named => "named",
        When::Required => "required",
    }
}

fn strings(words: &[&str]) -> J {
    J::Arr(words.iter().map(|w| J::str(*w)).collect())
}

fn rule_row(setting: &Setting) -> J {
    let reason = rules::check(setting.name, setting.rule.refused_example())
        .err()
        .unwrap_or_default();
    let mut fields = vec![
        ("name", J::str(setting.name)),
        ("rule", J::str(setting.rule.name())),
        ("when", J::str(when_word(setting.when))),
        ("default", setting.default.map_or(J::Null, J::str)),
    ];
    if let Some(words) = rules::words(setting.name) {
        fields.push(("words", strings(words)));
    }
    fields.push(("reason", J::str(reason)));
    if tehas_core::features::building_setting(setting.name) {
        fields.push(("building", J::bool(true)));
    }
    jq::obj(fields)
}

/// What `rules --json` prints and api/settings-rules.json holds.
fn rules_json() -> String {
    let object = jq::obj(vec![
        ("api", J::int(1)),
        ("required", strings(&INSTANCE_SETTINGS)),
        ("roles", strings(&rules::ROLES)),
        ("settings", J::Arr(TABLE.iter().map(rule_row).collect())),
        ("host", J::Arr(rules::HOST.iter().map(rule_row).collect())),
    ]);
    format!("{}\n", object.pretty())
}

pub fn main(given: &[String]) -> u8 {
    let words: Vec<&str> = given.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["load", uid] => run_load(uid, "bash"),
        ["load", uid, bash] => run_load(uid, bash),
        ["require", uid] => run_require(uid, "bash"),
        ["require", uid, bash] => run_require(uid, bash),
        ["valid"] => valid_stream(),
        ["valid", name, value] => match why(name, value) {
            Some(reason) => {
                tehas_core::outln!("{reason}");
                1
            }
            None => 0,
        },
        ["words", name] => match rules::words(name) {
            Some(words) => {
                tehas_core::outln!("{}", words.join(" "));
                0
            }
            None => 1,
        },
        ["rules", "--json"] => {
            tehas_core::out!("{}", rules_json());
            0
        }
        ["required"] => {
            for name in INSTANCE_SETTINGS {
                tehas_core::outln!("{name}");
            }
            0
        }
        // The checkout and the branch, as tehas_core holds them, for
        // test/config_test.sh to hold against lib/config.sh.
        ["checkout"] => match tehas_core::settings::checkout() {
            Ok(()) => 0,
            Err(line) => {
                eprintln!("{line}");
                exit::SETTINGS
            }
        },
        ["branch"] => match tehas_core::settings::branch() {
            Ok(name) => {
                tehas_core::outln!("{name}");
                0
            }
            Err(line) => {
                eprintln!("{line}");
                exit::SETTINGS
            }
        },
        _ => {
            eprintln!(
                "usage: console settings load <euid> [<bash>] | require <euid> [<bash>] | valid [<name> <value>] | words <name> | rules --json | required | checkout | branch"
            );
            64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_a_shell_is_split_at_the_first_equals() {
        assert_eq!(
            pairs(b"A=1\0B=x=y\0C=\0"),
            [
                (b"A".to_vec(), b"1".to_vec()),
                (b"B".to_vec(), b"x=y".to_vec()),
                (b"C".to_vec(), Vec::new()),
            ]
        );
        assert!(pairs(b"").is_empty());
    }

    #[test]
    fn a_follow_line_this_releases_image_cannot_run_is_refused_with_the_line_to_set() {
        let vars = |follow: &str| {
            Vars::new([
                (b"TEHAS_INSTANCE_DIR".to_vec(), b"/srv/inst".to_vec()),
                (b"PI_RUKAS_FOLLOW".to_vec(), follow.as_bytes().to_vec()),
            ])
        };
        let line = follow_refusal(&vars("release:1.0")).unwrap();
        assert!(
            line.starts_with("tehas: PI_RUKAS_FOLLOW=release:1.0 "),
            "{line}"
        );
        assert!(line.contains("; drop the line to follow the pin this release carries, or, on a host that runs 2.4 already, set PI_RUKAS_FOLLOW=release:2.2 ("), "{line}");
        assert!(line.ends_with("(see /srv/inst/instance.env)"), "{line}");
        for past in ["release", "release:4", "release:4.1"] {
            assert_eq!(
                follow_refusal(&vars(past)).unwrap(),
                format!("tehas: PI_RUKAS_FOLLOW={past} follows pi-rukas releases this version cannot build its sandbox image on; drop the line to follow the pin this release carries, or, on a host that runs 2.4 already, set PI_RUKAS_FOLLOW=release:3.4 (see /srv/inst/instance.env)")
            );
        }
        for stands in [
            "release:2",
            "release:2.2",
            "release:3.0",
            "release:3.4",
            "branch:x",
            "commit:abc",
        ] {
            assert_eq!(follow_refusal(&vars(stands)), None, "{stands}");
        }
        assert_eq!(follow_refusal(&Vars::new([])), None);
    }

    #[test]
    fn a_required_setting_is_set_and_holds_a_value_of_its_rule() {
        let vars = |list: &[(&str, &str)]| {
            Vars::new(
                list.iter()
                    .map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec())),
            )
        };
        let good = vars(&[("TEHAS_REPO", "acme/widget")]);
        assert_eq!(refusal(&["TEHAS_REPO"], &good), None);
        for empty in ["", "   "] {
            assert_eq!(
                refusal(&["TEHAS_REPO"], &vars(&[("TEHAS_REPO", empty)])).unwrap(),
                "tehas: TEHAS_REPO is not set (see ?/instance.env)"
            );
        }
        let bad = vars(&[("TEHAS_REPO", "no"), ("TEHAS_INSTANCE_DIR", "/i")]);
        let said = refusal(&["TEHAS_REPO"], &bad).unwrap();
        assert!(
            said.starts_with("tehas: TEHAS_REPO is not valid: "),
            "{said}"
        );
        assert!(said.ends_with(" (see /i/instance.env)"), "{said}");
    }

    #[test]
    fn the_rules_are_the_file_a_release_carries() {
        assert_eq!(
            rules_json(),
            include_str!("../../../api/settings-rules.json"),
            "write api/settings-rules.json again: console settings rules --json"
        );
    }

    #[test]
    fn the_settings_of_the_host_are_published_beside_the_instance_ones() {
        let object = J::parse(&rules_json()).unwrap();
        let names: Vec<String> = object
            .get("host")
            .items()
            .iter()
            .map(|row| row.get("name").text())
            .collect();
        assert_eq!(names.len(), rules::HOST.len());
        for name in [
            "TEHAS_HOME",
            "TEHAS_MODEL_KEY_<NAME>",
            "TEHAS_UPDATE_LOCK_WAIT",
        ] {
            assert!(names.iter().any(|n| n == name), "{name}");
        }
    }

    #[test]
    fn a_row_is_marked_building_when_the_registry_builds_its_feature() {
        use tehas_core::features::{Stage, FEATURES};
        let object = J::parse(&rules_json()).unwrap();
        let mut marked: Vec<String> = object
            .get("settings")
            .items()
            .iter()
            .chain(object.get("host").items().iter())
            .filter(|row| !row.get("building").is_null())
            .map(|row| {
                assert!(row.get("building").is_true());
                row.get("name").text()
            })
            .collect();
        let mut building: Vec<String> = FEATURES
            .iter()
            .filter(|f| f.stage == Stage::Building)
            .flat_map(|f| std::iter::once(f.setting).chain(f.settings.iter().copied()))
            .map(str::to_string)
            .collect();
        marked.sort();
        building.sort();
        assert_eq!(marked, building);
    }

    #[test]
    fn a_reason_is_what_the_check_says_for_the_example() {
        let object = J::parse(&rules_json()).unwrap();
        let rows = object.get("settings").items();
        assert_eq!(rows.len(), TABLE.len());
        for (setting, row) in TABLE.iter().zip(rows) {
            assert_eq!(row.get("name").as_str(), Some(setting.name));
            let reason = row.get("reason").text();
            assert!(!reason.is_empty(), "{}", setting.name);
            assert_eq!(
                rules::check(setting.name, setting.rule.refused_example()),
                Err(reason),
                "{}",
                setting.name
            );
        }
    }

    #[test]
    fn a_line_with_two_lines_in_it_stays_one_value() {
        assert_eq!(pairs(b"A=1\n2\0"), [(b"A".to_vec(), b"1\n2".to_vec())]);
    }

    const PIN_A: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    const PIN_B: &str = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

    /// The refused lines of an instance that holds the four upstream lines,
    /// the bot login line the factory's manager writes, and a refusal of
    /// its own (the workarounds pair). The same reading that lets the load
    /// read the line keeps it out of the refused list: with an upstream
    /// named the bot login is not listed as no longer read.
    #[test]
    fn refused_does_not_list_the_bot_login_when_an_upstream_is_named() {
        let bot = "TEHAS_BOT_LOGIN is no longer read:";
        let found = refused_with("https://adapter.example.org");
        assert!(
            !found.iter().any(|l| l.contains(bot)),
            "the line the manager writes must not be listed: {found:?}"
        );
        assert!(
            found.iter().any(|l| l.contains("both above 1")),
            "the refusal the load stopped on is still said: {found:?}"
        );
    }

    /// `direct` and an empty line name no upstream: the refused list says
    /// the renames words for the bot login line exactly as it does when no
    /// upstream line is there at all. The values the rule refuses are
    /// listed as they read: the file's reader trims, so a value of a
    /// leading space is the none word, and `DIRECT` names an upstream.
    #[test]
    fn refused_says_the_renames_words_for_direct_and_empty_as_today() {
        let words = "tehas: TEHAS_BOT_LOGIN is no longer read: the bot is the GitHub App's login, kept in state/github/login, so take the line out";
        for none in ["direct", "", " direct"] {
            let found = refused_with(none);
            assert!(
                found.iter().any(|l| l.starts_with(words)),
                "TEHAS_ADAPTER_UPSTREAM={none:?} must give the renames words: {found:?}"
            );
        }
        let found = refused_with("DIRECT");
        assert!(
            !found.iter().any(|l| l.contains("TEHAS_BOT_LOGIN")),
            "DIRECT names an upstream: {found:?}"
        );
    }

    /// The credential file is the host's, not the manager's: the load
    /// reads no line of it, with an upstream named or not (load.rs
    /// `renamed`), so the refused list says the renames words for a bot
    /// login line there even when that file itself names an upstream.
    #[test]
    fn the_credential_file_keeps_the_bot_login_row_refused_as_the_load_does() {
        let d = tehas_core::testdir::TestDir::new("settings-refused-creds-bot-login");
        fs::create_dir_all(d.path().join("config")).unwrap();
        fs::write(
            d.path().join("instance.env"),
            "TEHAS_WORKSTREAMS=2\nTEHAS_MAX_CYCLES=2\n",
        )
        .unwrap();
        fs::write(
            d.path().join("config/env"),
            "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org\n\
             TEHAS_BOT_LOGIN=acme-gateway[bot]\n",
        )
        .unwrap();
        let found = refused_on(d.path());
        let words = "tehas: TEHAS_BOT_LOGIN is no longer read: the bot is the GitHub App's login, kept in state/github/login, so take the line out";
        assert!(
            found
                .iter()
                .any(|l| l.starts_with(words) && l.contains("config/env")),
            "the load stops on that row for the credential file: {found:?}"
        );
    }

    /// Whether an upstream is named is the load's one reading, not a
    /// second text reader: the list words the bot login row exactly where
    /// the load reads or refuses the line. A value with a trailing
    /// comment, a quoted none word with one, and an empty value before a
    /// comment all source to none, so the list says the renames words as
    /// it does with no upstream line at all; the last line that sets the
    /// name wins, as it does for the load, so a direct line followed by a
    /// real upstream names one and the row stays out of the list.
    #[test]
    fn the_refused_list_reads_the_upstream_as_the_load_reads_it() {
        let words = "tehas: TEHAS_BOT_LOGIN is no longer read: the bot is the GitHub App's login, kept in state/github/login, so take the line out";
        for odd in [
            "direct # none",
            "\"direct\" # none",
            " # none",
            "https://a.example\ndeclare TEHAS_ADAPTER_UPSTREAM=direct",
        ] {
            let found = refused_with(odd);
            assert!(
                found.iter().any(|l| l.starts_with(words)),
                "TEHAS_ADAPTER_UPSTREAM={odd:?} sources to none: {found:?}"
            );
        }
        let found = refused_with("direct\ndeclare TEHAS_ADAPTER_UPSTREAM=https://a.example");
        assert!(
            !found.iter().any(|l| l.contains("TEHAS_BOT_LOGIN")),
            "the last line names an upstream: {found:?}"
        );
    }

    /// A load that stopped before it sourced instance.env still gets the
    /// list from the file's own lines: the list sources the file once
    /// through the load's own host and asks `names_upstream` on that
    /// value, so an upstream factory whose load stopped at the token scan
    /// is never told to take out the manager's `TEHAS_BOT_LOGIN` line.
    #[test]
    fn the_refused_list_asks_the_file_when_the_load_stopped_before_sourcing() {
        let d = tehas_core::testdir::TestDir::new("settings-refused-before-source");
        fs::write(
            d.path().join("instance.env"),
            format!(
                "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org\n\
                 TEHAS_ADAPTER_UPSTREAM_SPKI=\"{PIN_A} {PIN_B}\"\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/tehas/adapter.crt\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/tehas/adapter.key\n\
                 TEHAS_BOT_LOGIN=acme-gateway[bot]\n\
                 TEHAS_MODEL_KEY_MAIN=sk-x\n"
            ),
        )
        .unwrap();
        let dir_name = d.path().as_os_str().as_bytes().to_vec();
        let mut vars = Vars::new([
            (b"HOME".to_vec(), dir_name.clone()),
            (b"TEHAS_INSTANCE_DIR".to_vec(), dir_name),
            (b"PATH".to_vec(), b"/usr/bin:/bin".to_vec()),
        ]);
        let got = load_into(&mut vars, "1000", "/bin/bash");
        assert!(
            got.is_err_and(|line| line.contains("TEHAS_MODEL_KEY_")),
            "the token line stops the load before it sources the file"
        );
        assert!(
            !vars.is_set("TEHAS_ADAPTER_UPSTREAM"),
            "the stopped load left no upstream behind"
        );
        let found = refused(
            "tehas: the stop's own line".to_string(),
            &Folder::instance(d.path()),
            &Folder::instance(d.path().join("config")),
            &vars,
            "/bin/bash",
        );
        assert!(
            !found.iter().any(|l| l.contains("TEHAS_BOT_LOGIN")),
            "the file names an upstream, so the line the load reads is not listed: {found:?}"
        );
    }

    /// The harm: a poll and an update stood still for as long as something that the
    /// settings file had put in the background went on.
    #[test]
    fn what_a_settings_file_leaves_running_is_not_waited_for() {
        let d = tehas_core::testdir::TestDir::new("settings-left");
        let file = d.join("settings.env");
        let path = std::env::var("PATH").unwrap();
        let begun = std::time::Instant::now();
        for left in [
            "sleep 60 &",
            "( sleep 60; : ) &",
            "for i in 1 2; do sleep 30; done &",
            "f() { sleep 60; :; }; f &",
        ] {
            fs::write(&file, format!("{left}\nTEHAS_REPO=acme/widget\n")).unwrap();
            let vars = Vars::new([(b"PATH".to_vec(), path.clone().into_bytes())]);
            let got = source_of(&file.to_string_lossy(), &vars, "bash").unwrap();
            assert_eq!(got.text("TEHAS_REPO"), "acme/widget", "{left}");
        }
        assert!(begun.elapsed().as_secs() < 25, "{:?}", begun.elapsed());
    }

    /// Every line the list names is decided from the values the load's
    /// own shell read, not by a second text reader: a removed renames row
    /// is listed exactly when the load, sourcing the same instance.env,
    /// reads it set to a value it would not take quietly. A value empty
    /// before a trailing comment, and an empty quoted value before one,
    /// source to none: the load drops the row quietly and the list does
    /// not name it. A quoted value before a comment is the value the
    /// shell took off its quotes, and the same values plain stay listed
    /// as today.
    #[test]
    fn the_refused_list_lists_a_renamed_line_exactly_where_the_sourced_load_reads_it() {
        let row = "TEHAS_EASY_MERGE";
        for (odd, listed) in [
            ("= # off", false),
            ("=\"\" # off", false),
            ("='1' # on", true),
            ("='0' # off", false),
            ("=1", true),
            ("=0", false),
        ] {
            let (got, found) = load_and_list(&format!("{row}{odd}"));
            let reads_set = got.as_ref().err().is_some_and(|why| why.contains(row));
            let names_line = found.iter().any(|l| l.contains(row));
            assert_eq!(
                names_line, reads_set,
                "{row}{odd}: load {got:?}, list {found:?}"
            );
            assert_eq!(
                names_line, listed,
                "{row}{odd}: load {got:?}, list {found:?}"
            );
        }
    }

    /// The same law for a building feature's own setting: the list names
    /// the line exactly when the load, sourcing the same instance.env,
    /// reads it set. An empty value before a comment, quoted or not,
    /// sources to none and goes unlisted; the value the shell keeps, with
    /// or without its quotes, is listed as the load refuses it.
    #[test]
    fn the_refused_list_lists_a_building_setting_exactly_where_the_sourced_load_reads_it() {
        let row = "TEHAS_ADAPTER_EGRESS_DENY";
        for (odd, listed) in [
            ("= # none", false),
            ("=\"\" # off", false),
            ("=\"pypi.org\" # list", true),
            ("='pypi.org' # list", true),
            ("=pypi.org", true),
        ] {
            let (got, found) = load_and_list(&format!("{row}{odd}"));
            let reads_set = got.as_ref().err().is_some_and(|why| why.contains(row));
            let names_line = found.iter().any(|l| l.contains(row));
            assert_eq!(
                names_line, reads_set,
                "{row}{odd}: load {got:?}, list {found:?}"
            );
            assert_eq!(
                names_line, listed,
                "{row}{odd}: load {got:?}, list {found:?}"
            );
        }
    }

    /// The load and the refused list over one instance.env, so the law's
    /// two readers see one file: the load runs first on the written body
    /// beside the pair the refused command stops on, and the list is made
    /// from what that load left. Err is the load's own line.
    fn load_and_list(body: &str) -> (Result<(), String>, Vec<String>) {
        let d = tehas_core::testdir::TestDir::new("settings-refused-lines");
        fs::write(
            d.path().join("instance.env"),
            format!("{body}\nTEHAS_WORKSTREAMS=2\nTEHAS_MAX_CYCLES=2\n"),
        )
        .unwrap();
        let dir_name = d.path().as_os_str().as_bytes().to_vec();
        let mut vars = Vars::new([
            (b"HOME".to_vec(), dir_name.clone()),
            (b"TEHAS_INSTANCE_DIR".to_vec(), dir_name),
            (b"PATH".to_vec(), b"/usr/bin:/bin".to_vec()),
        ]);
        let got = load_into(&mut vars, "1000", "/bin/bash");
        let line = got
            .clone()
            .err()
            .map_or_else(String::new, |why| format!("tehas: {why}"));
        let found = refused(
            line,
            &Folder::instance(d.path()),
            &Folder::instance(d.path().join("config")),
            &vars,
            "/bin/bash",
        );
        (got, found)
    }

    /// `refused` on an instance.env made of the four upstream lines (with
    /// `upstream` as TEHAS_ADAPTER_UPSTREAM, verbatim: a law may give an
    /// odd value or a second line), the bot login line and the pair the
    /// load refuses for another reason. The line is what the load stopped
    /// on.
    fn refused_with(upstream: &str) -> Vec<String> {
        let d = tehas_core::testdir::TestDir::new("settings-refused-bot-login");
        fs::write(
            d.path().join("instance.env"),
            format!(
                "TEHAS_ADAPTER_UPSTREAM={upstream}\n\
                 TEHAS_ADAPTER_UPSTREAM_SPKI=\"{PIN_A} {PIN_B}\"\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/tehas/adapter.crt\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/tehas/adapter.key\n\
                 TEHAS_BOT_LOGIN=acme-gateway[bot]\n\
                 TEHAS_WORKSTREAMS=2\n\
                 TEHAS_MAX_CYCLES=2\n"
            ),
        )
        .unwrap();
        refused_on(d.path())
    }

    /// The refused list as the refused command builds it: the instance's
    /// own load runs first, so the list is made from what that load left,
    /// and the line said is the pair the instance refuses on.
    fn refused_on(dir: &std::path::Path) -> Vec<String> {
        let dir_name = dir.as_os_str().as_bytes().to_vec();
        let mut vars = Vars::new([
            (b"HOME".to_vec(), dir_name.clone()),
            (b"TEHAS_INSTANCE_DIR".to_vec(), dir_name),
            (b"PATH".to_vec(), b"/usr/bin:/bin".to_vec()),
        ]);
        let _ = load_into(&mut vars, "1000", "/bin/bash");
        let line = "tehas: TEHAS_WORKSTREAMS (2) and TEHAS_MAX_CYCLES (2) are both above 1";
        refused(
            line.to_string(),
            &Folder::instance(dir),
            &Folder::instance(dir.join("config")),
            &vars,
            "/bin/bash",
        )
    }
}
