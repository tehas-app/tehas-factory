//! tehas_load: from the environment a command starts with to the one it runs
//! under. Whatever a refused load had done by then stays done, as a login
//! shell needs: env.sh goes on to read the GitHub App's names after a refusal.
//!
//! - instance.env is authoritative. Settings of the same name in the
//!   environment are dropped; only the names of `KEPT` stay, and from
//!   ~/.config/tehas/env the model endpoints' tokens, TEHAS_MODEL_KEY_*.
//!   instance.env that sets a token is refused: it is in a repository.
//! - PI_RUKAS_FOLLOW may be set in instance.env, over the line of versions.env.
//! - Loading runs no git command, makes no network call and writes nothing.
//! - TEHAS_ADAPTER_APP_ID names the GitHub App the factory acts as, and is the
//!   only setting that does; the load refuses without it, unless
//!   TEHAS_ADAPTER_UPSTREAM names an upstream: the factory's tokens come
//!   through the adapter host then, and no App is needed. The app's login is
//!   not a setting: state/github/login holds it, one line, `<slug>[bot]`, and
//!   the load gives it to TEHAS_BOT_LOGIN and TEHAS_MILLWRIGHT_LOGIN. Without
//!   the file the load sets neither until the first mint writes it. Neither
//!   is a setting: an instance that sets one, or
//!   TEHAS_GITHUB_APP_INSTALLATION, is refused as a row of
//!   api/renames-1.0.tsv (renamed.rs). With an upstream named the load makes
//!   one exception for TEHAS_BOT_LOGIN: its line in instance.env is read, in
//!   place of the file, and must have the shape `<slug>[bot]`. TEHAS_MILLWRIGHT_APP, `<slug>[bot]`, names a second app the factory
//!   trusts as its millwright: the load gives it to TEHAS_MILLWRIGHT_LOGIN
//!   over the factory's own login, and TEHAS_BOT_LOGIN stays the factory's.
//!   GH_TOKEN in ~/.config/tehas/env or in instance.env, GH_CYCLE_TOKEN and
//!   TEHAS_CYCLE_LOGIN stop the load. A TEHAS_FIXER_* name stops it too, and so does every
//!   setting tehas 1.0 renamed or removed (renamed.rs).
//! - Nothing falls back to a project: a setting with no generic default stays
//!   unset until a command requires it.

use super::renamed;
use super::rules::{self, When, HOST, ROLES, SWITCH_WORDS, TABLE};
use crate::features;
use crate::home::State;
use crate::kept::{self, Folder, Kept};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The names of the two families the environment may give: the home, the
/// instance directory, the tests' hooks, the poll's word to tehasbot status
/// and its token to the gh of the commands it runs (#965), the two words a cycle hands down (tehas-cycle@.service, tehasbot cycle to
/// tehas work), and what the host chooses in ~/.config/tehas/env, which env.sh
/// reads before a load.
pub(super) const KEPT: &[&str] = &[
    "TEHAS_HOME",
    "TEHAS_INSTANCE_DIR",
    "TEHAS_WORK_CMD",
    "TEHAS_STATUS_CMD",
    "TEHAS_CONSOLE",
    "TEHAS_CONSOLE_CMD",
    "TEHAS_INDEX_CMD",
    "TEHAS_PLAN_CMD",
    "TEHAS_PLAN_START_CMD",
    "TEHAS_INDEX_START_CMD",
    "TEHAS_INDEX_LOCK_WAIT",
    "TEHAS_DEV_LOCK_WAIT",
    "TEHAS_DEV_TOKEN_WAIT",
    "TEHAS_CYCLE_START_CMD",
    "TEHAS_CYCLE_STOP_CMD",
    "TEHAS_CYCLE_START_WAIT",
    "TEHAS_CGROUP_ROOT",
    "TEHAS_SLICE_WAIT",
    "TEHAS_DISK_WAIT",
    "TEHAS_PREFLIGHT_WAIT",
    "TEHAS_STOP_WAIT",
    "TEHAS_FETCH_WAIT",
    "TEHAS_CHECK_WAIT",
    "TEHAS_CONSOLE_WAIT",
    "TEHAS_WORK_GRACE",
    "TEHAS_WATCH_TICK",
    "TEHAS_WATCH_CLOCK",
    "TEHAS_CAPS_WAIT",
    "TEHAS_TEXT_WAIT",
    "TEHAS_BUILD_TIMEOUT",
    "TEHAS_CYCLE_RETRY_WAIT",
    "TEHAS_CYCLE_STOP_GH_WAIT",
    "TEHAS_CYCLE_FROM",
    "TEHAS_CYCLE_ATTEMPT",
    "TEHAS_TIDY_CMD",
    "TEHAS_FINISH_CMD",
    "TEHAS_DISPATCH_CMD",
    "TEHAS_HEALTH_CMD",
    "TEHAS_ANALYTICS_WAIT",
    "TEHAS_FROM_POLL",
    "TEHAS_GH_TOKEN",
    "TEHAS_ADAPTER_API",
    "TEHAS_ADAPTER_APP_KEY",
    "TEHAS_ADAPTER_RENEW_EVERY",
    // The 2.1 names of the five adapter settings, kept for carried_settings.
    "TEHAS_GITHUB_APP_ID",
    "TEHAS_GITHUB_RENEW_EVERY",
    "TEHAS_GITHUB_APP_KEY",
    "TEHAS_GITHUB_API",
    "TEHAS_GITHUB_WRITES_LOG",
    "TEHAS_MANAGER_NAME",
    "TEHAS_MANAGER_VERSION",
    "TEHAS_MCP",
    "TEHAS_MCP_KEYS",
    "TEHAS_MCP_DASHBOARD_KEYS",
    "TEHAS_MCP_CHECKOUT",
    "TEHAS_READ_SERVER",
    "TEHAS_SETTINGS_CMD",
    // The adapter host's socket directory, which the operator gives each
    // program that takes its ports (adapter-api/src/operator.rs).
    "TEHAS_ADAPTER_SOCK_DIR",
    // The tests' answers of the store (store/src/call.rs), which a release
    // build of the store never reads.
    "TEHAS_TEST_STORE_ANSWERS",
    // The building features a test turns on (core/src/features.rs), from the
    // environment only: `test_only` refuses it in a file.
    "TEHAS_TEST_FEATURES",
    // What keeps a test's callers on the gh on their PATH
    // (core/src/features.rs), from the environment only, as above.
    "TEHAS_TEST_GH_STUB",
    // The tests' resolver (adapter-api/src/names.rs), which only a build with
    // debug assertions reads, so a program a test runs asks no real resolver.
    "TEHAS_TEST_RESOLVER",
    // The live run's record of served calls (adapter-api/src/record.rs), so a
    // record switched on for a command stays on for what it runs. Unset or
    // empty is off.
    "TEHAS_LIVE_CALLS",
    // The cycle's mark (adapter-api/src/sockets.rs CYCLE_MARK), which
    // tehas-cycle sets for every program it starts: a `tehasbot status` or
    // other verb it runs loads its settings before it opens the operator's
    // site, and that site picks the cycles' socket by this mark. Swept, the
    // cycle's calls would ride the console's socket.
    "TEHAS_CYCLE_MARK",
    // The dispatcher's mark (adapter-api/src/sockets.rs DISPATCH_MARK),
    // which tehas-dispatch sets on the runs of its poll it starts: the
    // poll's `tehasbot status` loads its settings before it opens the
    // operator's site, and that site picks the dispatcher's socket by this
    // mark. Swept, the poll's calls would ride the console's socket.
    "TEHAS_DISPATCH_MARK",
];

/// The names an earlier version read are refused, not ignored: a line that
/// does nothing in an instance file is a mistake the operator sees. The order
/// picks which of two retired lines is reported.
const RETIRED: [&str; 12] = [
    "TEHAS_FIXER_LOGIN",
    "TEHAS_FIXER_MAX_RETRIES",
    "TEHAS_FIXER_MAX_PLAN_ANSWERS",
    "TEHAS_CLONES",
    "TEHAS_WORK_CPUS",
    "TEHAS_WORK_MEMORY",
    "TEHAS_DISPATCHER",
    "TEHAS_THEME",
    "TEHAS_LAYOUT",
    "TEHAS_LOW_GATE",
    "TEHAS_LOW_GATE_WAIT",
    "TEHAS_PRIORITY_FIELD",
];

/// Whether `name` is one an earlier version read, refused now (`RETIRED`).
pub(super) fn retired(name: &str) -> bool {
    RETIRED.contains(&name)
}

const PROTOLAB: &str = "the Protolab was removed in 2.0";

/// The names of features 2.x took out, each with why. Unlike `RETIRED`, a
/// line of one loads: a 1.4.x instance must never fail to load (the owner,
/// 2026-11-22). The load warns once and drops the name, so no command reads
/// it: the update's carry reads the value of the one kept name once, which
/// is why that line stays.
/// The closing clause of the load's warning for a name gone for good: the
/// instance may drop the line at once.
const REMOVED: &str = "remove it from the instance";

/// The closing clause for a name the first update reads once
/// (console/ops/src/update/carry.rs): what waited on it is told then.
const REMOVED_AFTER: &str = "remove it from the instance once an update has finished";

/// The one name whose line must stay a little longer: the update's carry of
/// a live pause reads it once, on the first update that finishes without
/// error (it writes `state/pause-carried`). Deleting the line before that
/// run carries nothing and lets a host paused only by the label start cycles
/// again.
const KEEP_UNTIL_FIRST_UPDATE: &str =
    "keep the line until an update has finished without error (state/pause-carried exists), for its carry of a live pause reads it once, then remove it";

pub(super) const IGNORED: &[(&str, &str, &str)] = &[
    (
        "TEHAS_REVIEW",
        "the review loop left core in 2.0 and returns as a plugin",
        REMOVED,
    ),
    (
        "TEHAS_REVIEW_REPO",
        "the review loop left core in 2.0 and returns as a plugin",
        REMOVED,
    ),
    (
        "TEHAS_ENERGY",
        "energy use left core in 2.0 and returns as a plugin",
        REMOVED,
    ),
    (
        "TEHAS_ENERGY_URL",
        "energy use left core in 2.0 and returns as a plugin",
        REMOVED,
    ),
    (
        "TEHAS_ENERGY_SOURCE_URL",
        "energy use left core in 2.0 and returns as a plugin",
        REMOVED,
    ),
    (
        "TEHAS_WIKI",
        "the product wiki left core in 2.0 and returns as a plugin",
        REMOVED,
    ),
    (
        "TEHAS_SPEC_PIPE",
        "the spec mark, an issue's `Spec:` line, was dropped in 2.0",
        REMOVED,
    ),
    ("TEHAS_OUTSOURCE", "outsource was dropped in 2.0", REMOVED),
    (
        "TEHAS_OUTSOURCE_TIMEOUT",
        "outsource was dropped in 2.0",
        REMOVED,
    ),
    ("TEHAS_OUTSOURCE_GRACE", "outsource was dropped in 2.0", REMOVED),
    (
        "TEHAS_OUTSOURCE_RETRIES",
        "outsource was dropped in 2.0",
        REMOVED,
    ),
    ("TEHAS_OUTSOURCE_REST", "outsource was dropped in 2.0", REMOVED),
    ("TEHAS_OUTSOURCE_REPOS", "outsource was dropped in 2.0", REMOVED),
    (
        "TEHAS_OUTSOURCE_CONTRACTORS",
        "outsource was dropped in 2.0",
        REMOVED,
    ),
    ("TEHAS_OUTSOURCE_JOIN_TTL", "outsource was dropped in 2.0", REMOVED),
    (
        "TEHAS_OUTSOURCE_PROXY_ADDR",
        "outsource was dropped in 2.0",
        REMOVED,
    ),
    (
        "TEHAS_OUTSOURCE_PROXY_IDLE",
        "outsource was dropped in 2.0",
        REMOVED,
    ),
    (
        "TEHAS_TOP",
        "the host panel left core in 2.0 and returns as a plugin",
        REMOVED,
    ),
    ("TEHAS_PROTOLAB_URL", PROTOLAB, REMOVED),
    ("TEHAS_PROTOLAB_ZIP_URL", PROTOLAB, REMOVED),
    ("TEHAS_PROTOLAB_ZIP_HOSTS", PROTOLAB, REMOVED),
    ("TEHAS_PROTOTYPE_FILE", PROTOLAB, REMOVED),
    ("TEHAS_WORK_DESCRIBE", GIVEN, REMOVED),
    ("TEHAS_WORK_FILES", GIVEN, REMOVED),
    ("TEHAS_WORK_ZIPS", GIVEN, REMOVED),
    ("TEHAS_WORK_COMMENTS", GIVEN, REMOVED),
    (
        "TEHAS_MILLWRIGHT_MAX_RETRIES",
        "the millwright's grant left in 2.0: a program starts work for a person only through tehas start",
        REMOVED,
    ),
    (
        "TEHAS_MILLWRIGHT_FEED",
        "the millwright's grant left in 2.0: a program starts work for a person only through tehas start",
        REMOVED,
    ),
    (
        "TEHAS_MILLWRIGHT_MAX_FEEDS",
        "the millwright's grant left in 2.0: a program starts work for a person only through tehas start",
        REMOVED,
    ),
    (
        "TEHAS_PLUGIN_LIMITS",
        "the 1.x plugin container left in 2.1, and nothing reads its limits",
        REMOVED,
    ),
    (
        "TEHAS_PLUGIN_MODEL_DAY",
        "the 1.x plugin run's day of model tokens left in 2.1, and nothing counts it",
        REMOVED,
    ),
    (
        "TEHAS_CONTROL_ISSUE",
        "pause is the host flag alone since 2.0 (tehas pause, tehas resume), and the pause label on that issue no longer pauses",
        KEEP_UNTIL_FIRST_UPDATE,
    ),
    (
        "TEHAS_DESIGN",
        "the site has one design since 2.4",
        REMOVED,
    ),
    (
        "TEHAS_COMMENT_APPROVAL",
        "from 2.4 a comment approves no start: an account named in TEHAS_ALLOWED_LABELERS applies tehas:ready",
        REMOVED_AFTER,
    ),
    ("TEHAS_SITE_INDEXING", UNLISTED, REMOVED),
    ("TEHAS_SITE_ANALYTICS_SRC", UNCOUNTED, REMOVED),
    ("TEHAS_SITE_ANALYTICS_NAME", UNCOUNTED, REMOVED),
    ("TEHAS_SITE_ANALYTICS_COOKIE", UNCOUNTED, REMOVED),
];

const UNLISTED: &str = "since 2.4 the pages always ask search engines not to list them";

const UNCOUNTED: &str = "the site counts no visitors since 2.4";

const GIVEN: &str = "this kind of attachment left core in 2.0 and returns as the given plugin";

/// The kinds of `TEHAS_ISSUE_TYPES` 2.0 took out, each with why. A pair of
/// one loads, warned of once and dropped, like a name of `IGNORED`.
const IGNORED_KINDS: &[(&str, &str)] = &[("prototype", PROTOLAB)];

/// Whether `name` is one the load warns of and drops (`IGNORED`).
pub(super) fn ignored(name: &str) -> bool {
    IGNORED.iter().any(|(n, _, _)| *n == name)
}

/// Why the load drops `name`, when it is one of `IGNORED`.
pub fn ignored_why(name: &str) -> Option<&'static str> {
    IGNORED
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, why, _)| *why)
}

/// The reason of the config-check's `dropped` line for a name: its why, and
/// for a name whose line must stay, the keep clause too. A name gone for
/// good carries no closing: the instance may drop its line at once.
pub fn dropped_reason(name: &str) -> Option<String> {
    IGNORED
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, why, closing)| {
            if *closing == REMOVED {
                (*why).to_string()
            } else {
                format!("{why}; {closing}")
            }
        })
}

/// The names of `IGNORED`, for a check that every one is covered.
pub fn ignored_list() -> impl Iterator<Item = &'static str> {
    IGNORED.iter().map(|(n, _, _)| *n)
}

/// The names the lines of `text` set, each once, in the order of their first
/// line. The lines are read as text, not run.
pub fn names_in(text: &[u8]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in text.split(|b| *b == b'\n') {
        let line = bare_line(line);
        let Some(at) = line.iter().position(|b| *b == b'=') else {
            continue;
        };
        let name = String::from_utf8_lossy(&line[..at]).into_owned();
        if is_name(name.as_bytes()) && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// What the shell of the source sets for itself. BASH_ENV is not given to it:
/// that file would run in the shell that reads the settings.
const SHELL_OWN: [&str; 5] = ["_", "PWD", "OLDPWD", "SHLVL", "BASH_ENV"];

/// A shell's variables as bytes, and which of them this load has set.
#[derive(Clone, Default)]
pub struct Vars {
    map: BTreeMap<Vec<u8>, Vec<u8>>,
    set: BTreeSet<Vec<u8>>,
}

impl Vars {
    pub fn new(vars: impl IntoIterator<Item = (Vec<u8>, Vec<u8>)>) -> Vars {
        Vars {
            map: vars.into_iter().collect(),
            set: BTreeSet::new(),
        }
    }
    pub fn is_set(&self, name: &str) -> bool {
        self.map.contains_key(name.as_bytes())
    }
    /// The value as text, empty when it is unset. A byte that is no text in a
    /// value breaks every rule that could read it. A renamed name of the
    /// carry table also answers under its old one (carry.rs): the new name
    /// wins when both stand, and the load is where the old one is said of.
    pub fn text(&self, name: &str) -> String {
        let got = |n: &str| {
            self.map
                .get(n.as_bytes())
                .map(|v| String::from_utf8_lossy(v).into_owned())
        };
        let back = || crate::carry::carried_new(name).and_then(|row| got(row.old));
        got(name).or_else(back).unwrap_or_default()
    }
    pub fn set(&mut self, name: &str, value: impl Into<Vec<u8>>) {
        self.put(name.as_bytes().to_vec(), value.into());
    }
    fn put(&mut self, name: Vec<u8>, value: Vec<u8>) {
        self.set.insert(name.clone());
        self.map.insert(name, value);
    }
    pub fn unset(&mut self, name: &[u8]) {
        self.map.remove(name);
        self.set.remove(name);
    }
    /// What a child is given as its environment, in the order of the names.
    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &[u8])> {
        self.map.iter().map(|(k, v)| (k.as_slice(), v.as_slice()))
    }
    fn prefixed(&self, prefix: &str) -> Vec<String> {
        self.map
            .keys()
            .filter(|k| k.starts_with(prefix.as_bytes()))
            .map(|k| String::from_utf8_lossy(k).into_owned())
            .collect()
    }
}

/// What a load needs of the host.
pub trait Host {
    /// The file's bytes, or None when it cannot be opened. A file that opens
    /// and cannot be read is empty.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// instance.env run as shell with these variables as its environment.
    fn source(&mut self, file: &str, env: &Vars) -> Sourced;
    /// What nproc says, or 1.
    fn cpus(&mut self) -> i64;
    /// One line for standard error, without its `tehas: `.
    fn warn(&mut self, line: &str);
}

/// The exported variables after the source, and whether it ended well.
pub struct Sourced {
    pub vars: Vec<(Vec<u8>, Vec<u8>)>,
    pub ok: bool,
}

fn has(vars: &Vars, name: &str) -> bool {
    !vars.text(name).is_empty()
}

/// Where the instance's settings are: the environment, else the first line of
/// ~/.config/tehas/instance-dir, else ~/.config/tehas.
pub fn instance_dir(vars: &Vars, host: &dyn Host) -> Folder {
    let dir = vars.text("TEHAS_INSTANCE_DIR");
    if !dir.is_empty() {
        return Folder::instance(dir);
    }
    let line = host
        .read(&in_config(vars, kept::INSTANCE_DIR))
        .map(|bytes| {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let first = text.split('\n').next().unwrap_or("");
            first.trim_matches([' ', '\t']).to_string()
        });
    line.filter(|l| !l.is_empty())
        .map_or_else(|| config(vars), Folder::instance)
}

/// The factory's own folder, for the home the variables name.
fn config(vars: &Vars) -> Folder {
    Folder::of_home(Path::new(&vars.text("HOME")))
}

/// The path of a file of that folder, as text.
fn in_config(vars: &Vars, file: Kept) -> String {
    config(vars).file(file).display().to_string()
}

fn sweep(vars: &mut Vars) {
    let dropped: Vec<Vec<u8>> = vars
        .map
        .keys()
        .filter(|k| {
            let name = k.as_slice();
            (name.starts_with(b"TEHAS_") || name.starts_with(b"PI_ENSEMBLE_"))
                && !name.starts_with(b"TEHAS_MODEL_KEY_")
                && !KEPT.iter().any(|kept| kept.as_bytes() == name)
        })
        .cloned()
        .collect();
    for name in dropped {
        vars.unset(&name);
    }
}

/// A token in the instance directory would be in its repository. The lines are
/// read as text, not run: a hostile line needs a reader that does not execute
/// it.
fn scan(text: &[u8], file: &str) -> Result<(), String> {
    for line in text.split(|b| *b == b'\n') {
        let line = bare_line(line);
        if line.starts_with(b"TEHAS_MODEL_KEY_") {
            return Err(format!(
                "{file} sets a TEHAS_MODEL_KEY_ token: put it in ~/.config/tehas/env"
            ));
        }
        if line.starts_with(b"TEHAS_MCP_KEYS=") || line.starts_with(b"TEHAS_MCP_DASHBOARD_KEYS=") {
            return Err(format!(
                "{file} sets MCP keys: put TEHAS_MCP_KEYS and TEHAS_MCP_DASHBOARD_KEYS in ~/.config/tehas/env"
            ));
        }
    }
    Ok(())
}

/// The test variables turn on a feature still being built or held, or keep the
/// callers on the gh stub. A test sets them in the environment it starts a
/// program with; a factory's files may not.
fn test_only(vars: &Vars, host: &dyn Host, instance: &[u8], file: &str) -> Result<(), String> {
    let creds_file = credential_file(vars);
    let creds = host.read(&creds_file).unwrap_or_default();
    for (text, name) in [(instance, file), (&creds[..], creds_file.as_str())] {
        for var in [features::TEST_VAR, features::GH_STUB_VAR] {
            if assigns(text, var) {
                return Err(format!(
                    "{name} sets {var}: it is for the tests only, take the line out"
                ));
            }
        }
    }
    Ok(())
}

/// A line without the blanks and the `export` before the name.
pub(crate) fn bare_line(line: &[u8]) -> Vec<u8> {
    let space = |b: &u8| matches!(*b, b' ' | b'\t' | 0x0b | 0x0c | b'\r');
    let strip = |line: &[u8]| match line.iter().position(|b| !space(b)) {
        Some(at) => line[at..].to_vec(),
        None => Vec::new(),
    };
    let line = strip(line);
    strip(line.strip_prefix(b"export ").unwrap_or(&line))
}

/// Whether a file's text has a line that sets `name`.
fn assigns(text: &[u8], name: &str) -> bool {
    let head = format!("{name}=");
    text.split(|b| *b == b'\n')
        .any(|line| bare_line(line).starts_with(head.as_bytes()))
}

/// What the file changed, so a name it left alone stays as it was: not this
/// load's to export.
fn take(vars: &mut Vars, sourced: Vec<(Vec<u8>, Vec<u8>)>) {
    let own = |name: &[u8]| SHELL_OWN.iter().any(|own| own.as_bytes() == name);
    let after: BTreeMap<_, _> = sourced.into_iter().filter(|(k, _)| !own(k)).collect();
    let gone: Vec<Vec<u8>> = vars
        .map
        .keys()
        .filter(|k| !own(k) && is_name(k) && !after.contains_key(*k))
        .cloned()
        .collect();
    for name in gone {
        vars.unset(&name);
    }
    for (name, value) in after {
        if vars.map.get(&name) != Some(&value) {
            vars.put(name, value);
        }
    }
}

/// A name a shell can hold.
pub fn is_name(name: &[u8]) -> bool {
    !name.is_empty()
        && !name[0].is_ascii_digit()
        && name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// A name pi-rukas does not read would reach the container and be ignored, and
/// that role would run on PI_ENSEMBLE_SUBAGENT_MODEL without a word, so it is
/// refused. So is a provider without its model: pi-rukas ignores it. A role
/// model with no provider of its own gets PI_ENSEMBLE_SUBAGENT_PROVIDER,
/// because Pi cannot find a custom provider's model by its id alone. An empty
/// line is not a setting: the name goes, so no container is given it.
fn role_models(vars: &mut Vars, file: &str) -> Result<(), String> {
    let roles = format!(" {} ", ROLES.join(" "));
    let families = [
        ("PI_ENSEMBLE_MODEL_", vars.prefixed("PI_ENSEMBLE_MODEL_")),
        (
            "PI_ENSEMBLE_PROVIDER_",
            vars.prefixed("PI_ENSEMBLE_PROVIDER_"),
        ),
    ];
    for (prefix, names) in families {
        for name in names {
            let role = &name[prefix.len()..];
            if !roles.contains(&format!(" {role} ")) {
                return Err(format!(
                    "{name} names no role pi-rukas gives a model to; the roles are{roles} (see {file})"
                ));
            }
            if !has(vars, &name) {
                vars.unset(name.as_bytes());
                continue;
            }
            valid(vars, &name, file)?;
        }
    }
    let provider = vars.text("PI_ENSEMBLE_SUBAGENT_PROVIDER");
    for role in ROLES {
        let (m, p) = (
            format!("PI_ENSEMBLE_MODEL_{role}"),
            format!("PI_ENSEMBLE_PROVIDER_{role}"),
        );
        if !has(vars, &m) && has(vars, &p) {
            return Err(format!(
                "{p} is set and {m} is not: pi-rukas ignores a provider without its model (see {file})"
            ));
        }
        if has(vars, &m) && !has(vars, &p) && !provider.is_empty() {
            vars.set(&p, provider.clone());
        }
    }
    Ok(())
}

/// The reason each refused name of the old way to give the factory an account
/// stops the load with: GH_TOKEN in the factory's credential file,
/// GH_CYCLE_TOKEN and TEHAS_CYCLE_LOGIN.
const NO_LONGER_USED: &str = "is no longer used: the factory acts as the adapter's app. Run tehas setup --new-app or give --app-id and --app-key-file.";

/// Where the factory's own credentials are kept, besides the instance.
fn credential_file(vars: &Vars) -> String {
    in_config(vars, kept::ENV)
}

/// A personal token or a cycle token as the factory's account is refused.
/// GH_TOKEN counts in the factory's credential file and in instance.env
/// (`file`), whose line would give every command the load serves a token
/// in the App's place (tehas-app/tehas-factory#5568); in the environment
/// it is not the load's, as other tools read it there.
fn tokens(vars: &Vars, host: &dyn Host, instance: &[u8], file: &str) -> Result<(), String> {
    if assigns(instance, "GH_TOKEN") {
        return Err(format!(
            "GH_TOKEN {NO_LONGER_USED} Take the GH_TOKEN line out of {file}: a token there would act in the App's place."
        ));
    }
    let creds = host.read(&credential_file(vars)).unwrap_or_default();
    let named = [
        ("GH_TOKEN", assigns(&creds, "GH_TOKEN")),
        (
            "GH_CYCLE_TOKEN",
            assigns(&creds, "GH_CYCLE_TOKEN") || assigns(instance, "GH_CYCLE_TOKEN"),
        ),
        ("TEHAS_CYCLE_LOGIN", vars.is_set("TEHAS_CYCLE_LOGIN")),
    ];
    match named.iter().find(|(_, set)| *set) {
        Some((name, _)) => Err(format!("{name} {NO_LONGER_USED}")),
        None => Ok(()),
    }
}

/// The login the app has, from state/github/login, is the bot and the
/// millwright. Without the file neither is set. TEHAS_MILLWRIGHT_APP, when the
/// instance sets it, is the millwright, with or without the file. With an
/// upstream named and a TEHAS_BOT_LOGIN line in instance.env, the line gives
/// both logins in place of the file: the bot is the upstream's bot.
fn app_login(vars: &mut Vars, host: &mut dyn Host, file: &str) -> Result<(), String> {
    if upstream_named(vars) && vars.is_set("TEHAS_BOT_LOGIN") {
        let login = vars.text("TEHAS_BOT_LOGIN");
        if !bot_login_shape(&login) {
            return Err(format!(
                "TEHAS_BOT_LOGIN is not valid: expected the login of the adapter's app, <slug>[bot] (see {file})"
            ));
        }
        vars.set("TEHAS_MILLWRIGHT_LOGIN", login);
    } else {
        // Joined as text, not as a Path: an empty home that instance.env set
        // still names /state/github/login, not a path under the cwd.
        let path = format!("{}/{}", vars.text("TEHAS_HOME"), State::BotLogin.relative());
        // The file's first line, trimmed: what the readers judge, and
        // what the upstream word is said of even when it names no login
        // of any shape. An absent file, and one whose first line is
        // empty, stay quiet.
        let first = host
            .read(&path)
            .as_deref()
            .and_then(|text| {
                String::from_utf8_lossy(text)
                    .lines()
                    .next()
                    .map(str::to_string)
            })
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty());
        if let Some(login) = first {
            if upstream_named(vars) {
                // One shape for the bot login: with an upstream named a
                // file login of the App's shape answers as the manager's
                // line would, so the load exports it and says once that
                // the factory acts as that App era login until its
                // manager writes the line. A first line of no App's
                // shape, a person's login and a line with inner spaces
                // included, answers no bot to the readers, so the load
                // exports none either and says that once too, naming the
                // setting and the file and never the raw value.
                if bot_login_shape(&login) {
                    host.warn(&format!(
                        "TEHAS_BOT_LOGIN is not set: the factory acts as the adapter's app login {login} from state/github/login until its manager writes the TEHAS_BOT_LOGIN line"
                    ));
                    vars.set("TEHAS_BOT_LOGIN", login.clone());
                    vars.set("TEHAS_MILLWRIGHT_LOGIN", login);
                } else {
                    host.warn(
                        "TEHAS_BOT_LOGIN is not set and state/github/login holds no login of the adapter's app: the factory acts as no bot until its manager writes the line",
                    );
                }
            } else if let Some(login) = super::login_of(login.as_bytes()) {
                // Without an upstream the file answers as ever: only a
                // login of the App's own shape, and quietly.
                vars.set("TEHAS_BOT_LOGIN", login.clone());
                vars.set("TEHAS_MILLWRIGHT_LOGIN", login);
            }
        }
    }
    // A second app the factory trusts as its millwright, in place of its own
    // login. A value of another shape is left to the rules to refuse.
    let second = vars.text("TEHAS_MILLWRIGHT_APP");
    if let Some(login) = super::login_of(second.as_bytes()) {
        vars.set("TEHAS_MILLWRIGHT_LOGIN", login);
    }
    Ok(())
}

/// The shape of the bot login the upstream's manager writes: letters, digits
/// and single hyphens, up to 39, then `[bot]`. Stricter than the app-login
/// rule the line sits under (rules.rs): the line names the account the
/// factory acts as through the upstream, and a GitHub App's slug is at most
/// 39 characters, with no hyphens run together and none at the ends. The
/// published rule is the wider login shape; this is the shape of an App.
/// The load holds the manager's line and the file's login to this one
/// (`app_login`), so no reader parts from the load on who the bot is.
pub(crate) fn bot_login_shape(login: &str) -> bool {
    login.strip_suffix("[bot]").is_some_and(|slug| {
        !slug.is_empty()
            && slug.len() <= 39
            && rules::is_login(slug)
            && !slug.contains("--")
            && !slug.ends_with('-')
    })
}

fn retired_names(vars: &mut Vars, file: &str) -> Result<(), String> {
    for name in RETIRED {
        if !vars.is_set(name) {
            continue;
        }
        // The values that ask for what this version does: an earlier version
        // read 0 and a blank line alike as no clones, rust or a blank line as
        // the Rust poll, and beesknees26 and business were the default design,
        // so the line stays loadable.
        let value = vars.text(name);
        if matches!(
            (name, value.as_str()),
            ("TEHAS_CLONES", "0" | "")
                | ("TEHAS_DISPATCHER", "rust" | "")
                | ("TEHAS_THEME", "beesknees26" | "")
                | ("TEHAS_LAYOUT", "business" | "")
                | (
                    "TEHAS_LOW_GATE" | "TEHAS_LOW_GATE_WAIT" | "TEHAS_PRIORITY_FIELD",
                    ""
                )
        ) {
            vars.unset(name.as_bytes());
            continue;
        }
        const SLICE: &str = "the limit around all containers is /etc/systemd/system/tehas.slice";
        let reason = match name {
            "TEHAS_CLONES" => "is set and this version of tehas has no database clones".to_string(),
            "TEHAS_WORK_CPUS" => {
                format!("is set and this version of tehas has no CPU budget to set: {SLICE}")
            }
            "TEHAS_WORK_MEMORY" => {
                format!("is set and this version of tehas has no memory budget to set: {SLICE}")
            }
            "TEHAS_DISPATCHER" => "is set and this version of tehas has no bash poll: every poll is tehas-dispatch, so take the line out".to_string(),
            "TEHAS_THEME" => "is no longer read: the site has one design, so take the line out".to_string(),
            "TEHAS_LOW_GATE" | "TEHAS_LOW_GATE_WAIT" | "TEHAS_PRIORITY_FIELD" => "is no longer read: tehas order sets the order ready issues start in, so take the line out".to_string(),
            "TEHAS_LAYOUT" => "is no longer read: the front page is the plain dashboard, so take the line out".to_string(),
            "TEHAS_FIXER_LOGIN" => "is no longer read: the millwright is the login of the adapter's app, or the app TEHAS_MILLWRIGHT_APP names, so take the line out".to_string(),
            "TEHAS_FIXER_MAX_RETRIES" => "is no longer read: the millwright's grant left in 2.0, so take the line out".to_string(),
            _ => format!(
                "is no longer read: rename it TEHAS_MILLWRIGHT_{}",
                name.strip_prefix("TEHAS_FIXER_").unwrap_or(name)
            ),
        };
        return Err(format!("{name} {reason} (see {file})"));
    }
    Ok(())
}

/// One warning for each name of `list` the instance set, and every one of
/// them dropped, set or not.
fn ignored_names(vars: &mut Vars, host: &mut dyn Host, list: &[(&str, &str, &str)]) {
    for (name, why, removal) in list {
        if vars.is_set(name) {
            host.warn(&format!("{name} is no longer read: {why}; {removal}"));
        }
        vars.unset(name.as_bytes());
    }
}

/// 2.2 renamed the five adapter settings. A 2.1 instance that still names
/// them the old way is still read, with the row's notice, the new name winning
/// when both stand, which is said where the two differ; the old name is
/// retired after the read. Public for `tehas setup`, which reads instance.env
/// before any load and must take the same value of it.
pub fn carried_settings(vars: &mut Vars, warn: &mut dyn FnMut(&str)) {
    for row in crate::carry::rows() {
        if row.kind != "setting" || !vars.is_set(row.old) {
            continue;
        }
        warn(&row.notice());
        let held = |name: &str| vars.map.get(name.as_bytes()).cloned();
        let old = held(row.old).unwrap_or_default();
        match held(row.new) {
            None => vars.put(row.new.as_bytes().to_vec(), old),
            Some(new) if new != old => warn(&format!(
                "{0} and {1} are both set and differ: {1} is used; keep the right value under {1} and take the line of {0} out",
                row.old, row.new
            )),
            Some(_) => {}
        }
        vars.unset(row.old.as_bytes());
    }
}

/// One warning for each name the instance gave that starts with `TEHAS_` and
/// names no setting, no internal name and no name tehas once read: a name
/// nothing reads is a mistake the operator should see. It never stops the
/// load: a 1.4.x instance holds names this release never knew, and it must
/// load. The sweep has dropped the environment's other names, so what is set
/// and unknown came from instance.env.
fn unknown_names(vars: &Vars, host: &mut dyn Host) {
    for name in vars.prefixed("TEHAS_") {
        if !super::unruled::known(&name) {
            host.warn(&format!(
                "{name} is no setting tehas reads: nothing uses it; remove it from the instance"
            ));
        }
    }
}

/// Each pair of `TEHAS_ISSUE_TYPES` that maps a kind of `list` warned of once
/// and dropped. A value left with no pair is unset.
fn ignored_kinds(vars: &mut Vars, host: &mut dyn Host, list: &[(&str, &str)]) {
    let name = crate::kinds::SETTING;
    if !vars.is_set(name) {
        return;
    }
    let value = vars.text(name);
    let mut kept: Vec<&str> = Vec::new();
    let mut dropped = false;
    for pair in value.split(' ').filter(|p| !p.is_empty()) {
        let word = pair.split_once('=').map_or("", |(w, _)| w);
        match list.iter().find(|(k, _)| *k == word) {
            Some((kind, why)) => {
                host.warn(&format!(
                    "{name} maps {kind}, which is no longer read: {why}; remove the pair from the instance"
                ));
                dropped = true;
            }
            None => kept.push(pair),
        }
    }
    match (dropped, kept.is_empty()) {
        (false, _) => {}
        (true, true) => vars.unset(name.as_bytes()),
        (true, false) => vars.set(name, kept.join(" ")),
    }
}

/// A row of api/renames-1.0.tsv still set stops the load, the instance's
/// first and then the credential file's. A value that loads quietly
/// ([`renamed::quiet`]) is dropped. The credential file is read as text: its
/// names are not the instance's, and a renamed one there is swept before the
/// instance is sourced.
fn renamed(vars: &mut Vars, host: &dyn Host, file: &str) -> Result<(), String> {
    let upstream = upstream_named(vars);
    for row in renamed::rows() {
        if !vars.is_set(row.old) {
            continue;
        }
        // The bot's login: with an upstream named the line the factory's
        // manager writes is read in place of state/github/login (app_login).
        if upstream && renamed::read_when_upstream(row.old) {
            continue;
        }
        if renamed::quiet(row.old, &vars.text(row.old)) {
            vars.unset(row.old.as_bytes());
            continue;
        }
        return Err(format!("{} (see {file})", row.why()));
    }
    // The credential file is the host's, not the manager's: no line of it
    // is read, with an upstream named or not.
    let creds_file = credential_file(vars);
    let creds = host.read(&creds_file).unwrap_or_default();
    match renamed::found_in(&creds, &creds_file, false)
        .into_iter()
        .next()
    {
        Some(line) => Err(line),
        None => Ok(()),
    }
}

/// `export NAME=${NAME:-default}`.
fn or_default(vars: &mut Vars, name: &str, default: String) {
    let value = vars.map.get(name.as_bytes()).filter(|v| !v.is_empty());
    let value = value.cloned().unwrap_or(default.into_bytes());
    vars.set(name, value);
}

/// Derived and optional settings. The one host read, nproc, is made only when
/// the instance names no ceiling: by default a cycle per CPU, less one for the
/// host. The floor of the review cap is three: room for every cycle and two
/// pull requests that wait for a review, and a concurrency that is no number
/// leaves that floor. Agents get neither the host Docker socket nor SSH keys:
/// that is not a setting.
fn defaults(vars: &mut Vars, host: &mut dyn Host, uid: &str) {
    if has(vars, "TEHAS_REPO") {
        let repo = vars.text("TEHAS_REPO");
        let name = repo.rsplit('/').next().unwrap_or("").to_string();
        let home = vars.text("TEHAS_HOME");
        or_default(vars, "TEHAS_WORK_REPO", format!("{home}/repos/{name}"));
        // Where a cycle works, as its container sees it. On the host the tree
        // is $TEHAS_WORK_DIR-<issue>, a fresh clone that tehas work makes for
        // each cycle and the only tree that cycle's container can write.
        vars.set("TEHAS_WORK_DIR", format!("{home}/work/{name}"));
    }
    for setting in TABLE {
        if let Some(default) = setting.default {
            or_default(vars, setting.name, default.to_string());
        }
    }
    let gate = rules::gate_default(&vars.text("TEHAS_HOST_ADDR"));
    or_default(vars, "TEHAS_PLUGIN_GATE_ADDR", gate);
    let ceiling = if has(vars, "TEHAS_MAX_CYCLES") {
        String::new()
    } else {
        host.cpus().saturating_sub(1).max(1).to_string()
    };
    or_default(vars, "TEHAS_MAX_CYCLES", ceiling);
    let tickets = vars.text("TEHAS_MAX_CYCLES");
    let awaiting = if rules::is_count(&tickets) {
        tickets.parse::<u64>().unwrap_or(0) + 2
    } else {
        3
    };
    or_default(vars, "TEHAS_MAX_AWAITING", awaiting.to_string());
    or_default(
        vars,
        "TEHAS_PLAN_TIMEOUT",
        rules::PLAN_TIMEOUT_MAX.to_string(),
    );
    or_default(
        vars,
        "TEHAS_CHILD_TIMEOUT",
        rules::CHILD_TIMEOUT_MAX.to_string(),
    );
    or_default(
        vars,
        "PI_ENSEMBLE_IMAGE",
        format!("tehas/pi-rukas:uid{uid}"),
    );
    or_default(vars, "PI_ENSEMBLE_HOST_ALIASES", String::new());
    // pi-rukas reads this name, and its own default is more than one, so it is
    // always told.
    let concurrency = vars.text("TEHAS_WORKSTREAMS");
    vars.set("PI_ENSEMBLE_MAX_WORKSTREAMS", concurrency);
    // pi-rukas reads the bound of a gate in ms under three names: a
    // workstream's gate, the gate on the combined tree, and the suite tier
    // that runs the full command on the combined tree. A gate refused below
    // is not passed on.
    let verify = vars.text("TEHAS_VERIFY_TIMEOUT");
    if rules::is_count(&verify) {
        let ms = (verify.parse::<u64>().unwrap_or(0) * 1000).to_string();
        vars.set("PI_ENSEMBLE_VERIFY_TIMEOUT_MS", ms.clone());
        vars.set("PI_ENSEMBLE_INTEGRATION_VERIFY_TIMEOUT_MS", ms.clone());
        vars.set("PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS", ms);
    }
    vars.set("PI_ENSEMBLE_NO_DOCKER_SOCKET", "1");
    vars.set("PI_ENSEMBLE_NO_SSH", "1");
}

fn valid(vars: &Vars, name: &str, file: &str) -> Result<(), String> {
    rules::check(name, &vars.text(name))
        .map_err(|why| format!("{name} is not valid: {why} (see {file})"))
}

/// The settings of `when` given that hold a value before the load's
/// defaults: what the instance gave, not what the load worked out, such as a
/// TEHAS_WORK_REPO made from a home that is itself refused later.
fn given(vars: &Vars) -> BTreeSet<&'static str> {
    TABLE
        .iter()
        .filter(|s| s.when == When::Given && has(vars, s.name))
        .map(|s| s.name)
        .collect()
}

fn check_values(vars: &Vars, given: &BTreeSet<&str>, file: &str) -> Result<(), String> {
    for setting in TABLE {
        let asked = match setting.when {
            When::Always => true,
            When::Given => given.contains(setting.name),
            When::Named => vars.is_set(setting.name),
            When::Required => false,
        };
        if asked {
            valid(vars, setting.name, file)?;
        }
    }
    Ok(())
}

/// Every selector, checked already, that holds a word naming nothing: the
/// line goes out, so every reader sees the setting unset. The 2.0 manual
/// documented `TEHAS_ADAPTER=off` as the default, and 2.1.0 refused the
/// documented line, so an instance that copied it ran no command until a
/// person edited instance.env (tehas-app/tehas-factory#5110).
fn selectors(vars: &mut Vars) {
    for setting in TABLE {
        if !matches!(setting.rule, rules::Rule::Selector) || !has(vars, setting.name) {
            continue;
        }
        if rules::selector_names_nothing(&vars.text(setting.name)) {
            vars.unset(setting.name.as_bytes());
        }
    }
}

/// Every switch, checked already, exported in the form of its default, which
/// is the form its readers compare with: `1` and `0`, or `on` and `off` for
/// TEHAS_ANALYTICS.
fn switches(vars: &mut Vars) {
    for setting in TABLE {
        if rules::words(setting.name) != Some(&SWITCH_WORDS[..]) {
            continue;
        }
        let Some(on) = rules::switch(&vars.text(setting.name)) else {
            continue;
        };
        let words = match setting.default {
            Some("on" | "off") => ("on", "off"),
            _ => ("1", "0"),
        };
        let value = if on { words.0 } else { words.1 };
        if vars.text(setting.name) != value {
            vars.set(setting.name, value);
        }
    }
}

/// The settings of the host (rules::HOST) that hold a value, each against its
/// rule, named with where it is given: `file`, the instance's, when `text`, its
/// bytes, sets it. A refusal never shows the value: a token or a key may be
/// one.
fn host_values(vars: &Vars, text: &[u8], file: &str) -> Result<(), String> {
    let mut names: Vec<String> = HOST
        .iter()
        .filter(|s| !s.name.starts_with(rules::MODEL_KEY))
        .map(|s| s.name.to_string())
        .collect();
    names.extend(vars.prefixed(rules::MODEL_KEY));
    for name in names.iter().filter(|n| has(vars, n)) {
        if let Err(why) = rules::check(name, &vars.text(name)) {
            let place = match name.as_str() {
                _ if assigns(text, name) => file.to_string(),
                "TEHAS_HOME" => "the environment".to_string(),
                "TEHAS_INSTANCE_DIR" => {
                    format!("the environment or {}", in_config(vars, kept::INSTANCE_DIR))
                }
                _ => credential_file(vars),
            };
            return Err(format!("{name} is not valid: {why} (see {place})"));
        }
    }
    Ok(())
}

/// The switches of the host, checked already, in the words their readers
/// compare with: the two servers read theirs as `1` or `0`.
fn host_switches(vars: &mut Vars) {
    for name in ["TEHAS_MCP", "TEHAS_READ_SERVER"] {
        if let Some(on) = rules::switch(&vars.text(name)) {
            let word = if on { "1" } else { "0" };
            if vars.text(name) != word {
                vars.set(name, word);
            }
        }
    }
}

/// An entry for a setting the instance no longer has is a workaround removed
/// by half.
fn workarounds(vars: &Vars, file: &str) -> Result<(), String> {
    for entry in vars.text("TEHAS_RUKAS_WORKAROUNDS").split_whitespace() {
        let name = entry.rsplit_once('@').map_or(entry, |(name, _)| name);
        if name == "TEHAS_RUKAS_WORKAROUNDS" || !has(vars, name) {
            return Err(format!(
                "TEHAS_RUKAS_WORKAROUNDS names {name}, which is not set: remove its entry (see {file})"
            ));
        }
    }
    Ok(())
}

/// Each grants line of the family TEHAS_PLUGIN_GRANTS_<NAME> against its
/// rule. An empty line is not a setting: the name goes.
fn plugin_grants(vars: &mut Vars, file: &str) -> Result<(), String> {
    for name in vars.prefixed(crate::plugin::GRANTS) {
        if !has(vars, &name) {
            vars.unset(name.as_bytes());
            continue;
        }
        valid(vars, &name, file)?;
    }
    Ok(())
}

/// Each origins line of the family TEHAS_PLUGIN_ORIGINS_<NAME> against
/// its rule. An empty line is not a setting: the name goes.
fn plugin_origins(vars: &mut Vars, file: &str) -> Result<(), String> {
    for name in vars.prefixed(rules::PLUGIN_ORIGINS) {
        if !has(vars, &name) {
            vars.unset(name.as_bytes());
            continue;
        }
        valid(vars, &name, file)?;
    }
    Ok(())
}

/// The plugin settings that mean something only together. Each line has
/// passed its rule.
fn plugins_together(vars: &Vars, file: &str) -> Result<(), String> {
    let pins =
        crate::plugin::entries_of(&vars.text("TEHAS_PLUGINS"), usize::MAX).unwrap_or_default();
    // The bound of the count is the instance's: at TEHAS_PLUGINS_MAX the
    // lines load, one over them they do not, and the reason names the setting.
    let max = vars
        .text("TEHAS_PLUGINS_MAX")
        .parse()
        .unwrap_or(crate::plugin::MAX_DEFAULT);
    if pins.len() > max {
        return Err(format!(
            "TEHAS_PLUGINS names {} plugins, more than the {max} of TEHAS_PLUGINS_MAX (see {file})",
            pins.len()
        ));
    }
    // A disabled name must be a plugin of the pins: turning off a thing the
    // factory does not have is a line an operator meant for another name.
    for name in crate::plugin::off_list(&vars.text("TEHAS_PLUGINS_OFF")).unwrap_or_default() {
        if !pins.iter().any(|p| p.name == name) {
            return Err(format!(
                "TEHAS_PLUGINS_OFF names {name}, which TEHAS_PLUGINS does not name: take the name out of TEHAS_PLUGINS_OFF or add the plugin to TEHAS_PLUGINS (see {file})"
            ));
        }
    }
    let mut web: Option<(String, String)> = None;
    for name in vars.prefixed(crate::plugin::GRANTS) {
        let Some(pin) = pins
            .iter()
            .find(|p| crate::plugin::grants_setting(&p.name) == name)
        else {
            return Err(format!(
                "{name} names no plugin of TEHAS_PLUGINS: a grants line is TEHAS_PLUGIN_GRANTS_ and the plugin's name in upper case (see {file})"
            ));
        };
        let grants = crate::plugin::grants(&vars.text(&name))
            .map_err(|why| format!("{name} is not valid: {why} (see {file})"))?;
        let shown = grants
            .caps
            .iter()
            .find(|c| matches!(c, crate::plugin::Cap::View | crate::plugin::Cap::Action(_)));
        if let (None, Some(cap)) = (&web, shown) {
            web = Some((pin.name.clone(), cap.ask()));
        }
    }
    let Some((plugin, cap)) = web else {
        return Ok(());
    };
    let domain = vars.text("TEHAS_DOMAIN");
    if domain.is_empty() {
        return Err(format!(
            "{plugin} is granted {cap} and TEHAS_DOMAIN is not set: a plugin's view and its actions are served only at a name of the domain, behind a sign-in over https (see {file})"
        ));
    }
    if !has(vars, "TEHAS_PLUGIN_ACCESS") {
        return Err(format!(
            "{plugin} is granted {cap} and TEHAS_PLUGIN_ACCESS is not set: name the least permission on TEHAS_REPO that lets a person in, read, triage, write, maintain or admin (see {file})"
        ));
    }
    let one_level = vars.text("TEHAS_EDGE_ONE_LEVEL") == "1";
    let names = crate::plugin::edge_names(&pins, &domain, one_level);
    if let Some(name) = crate::plugin::twice(&names) {
        return Err(format!(
            "two plugins would be served at {name}: rename one in TEHAS_PLUGINS (see {file})"
        ));
    }
    Ok(())
}

/// Whether this value of TEHAS_ADAPTER_UPSTREAM names an upstream: not
/// empty and not the word its rule holds for none. The one decision of
/// the setting: the load, its bot login reading, the setup run and the
/// refused list all ask this function, so none of them can part from the
/// others on what an upstream is.
pub fn names_upstream(value: &str) -> bool {
    !value.is_empty()
        && !TABLE.iter().any(|s| {
            s.name == "TEHAS_ADAPTER_UPSTREAM"
                && matches!(s.rule, rules::Rule::Upstream(none) if none == value)
        })
}

/// Whether the instance names an upstream, by the one decision.
fn upstream_named(vars: &Vars) -> bool {
    names_upstream(&vars.text("TEHAS_ADAPTER_UPSTREAM"))
}

fn number(vars: &Vars, name: &str) -> u64 {
    vars.text(name).parse().unwrap_or(0)
}

/// Settings that only mean something together. Each of the numbers here has
/// passed its rule, so no comparison reads a failed parse as no refusal.
fn together(vars: &Vars, file: &str) -> Result<(), String> {
    let on = |name: &str| vars.text(name) == "1";
    let some = |name: &str| has(vars, name);
    workarounds(vars, file)?;
    // With an upstream named the factory's tokens come through the adapter
    // host: no GitHub App is needed, and none is asked for.
    if !some("TEHAS_ADAPTER_APP_ID") && !upstream_named(vars) {
        return Err(format!(
            "TEHAS_ADAPTER_APP_ID is not set: run tehas setup --new-app, or give --app-id and --app-key-file (see {file})"
        ));
    }
    let (cert, key) = (
        "TEHAS_ADAPTER_UPSTREAM_CERT",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
    );
    if upstream_named(vars) {
        for (name, give) in [
            (
                "TEHAS_ADAPTER_UPSTREAM_SPKI",
                "one or two sha256 pins of the upstream's server key",
            ),
            (
                cert,
                "the absolute path of the client certificate the adapter host presents to the upstream",
            ),
            (key, "the absolute path of that certificate's key"),
        ] {
            if !some(name) {
                return Err(format!(
                    "TEHAS_ADAPTER_UPSTREAM names an upstream and {name} is not set: give {give} (see {file})"
                ));
            }
        }
    }
    // A pin line with no upstream named is a stale line: the load stops on
    // it naming both settings, before the certificate pair is asked.
    if !upstream_named(vars) && some("TEHAS_ADAPTER_UPSTREAM_SPKI") {
        return Err(format!(
            "TEHAS_ADAPTER_UPSTREAM_SPKI is set and TEHAS_ADAPTER_UPSTREAM names no upstream: name the upstream or take the line out (see {file})"
        ));
    }
    for (set, unset) in [(cert, key), (key, cert)] {
        if some(set) && !some(unset) {
            return Err(format!(
                "{set} is set and {unset} is not set: give both or neither (see {file})"
            ));
        }
    }
    // One axis of parallelism: several cycles of one workstream, or one cycle
    // of several. Both would multiply the agents and the gates on the same
    // CPUs.
    let (streams, tickets) = (
        number(vars, "TEHAS_WORKSTREAMS"),
        number(vars, "TEHAS_MAX_CYCLES"),
    );
    if streams > 1 && tickets > 1 {
        return Err(format!(
            "TEHAS_WORKSTREAMS ({streams}) and TEHAS_MAX_CYCLES ({tickets}) are both above 1: choose one, several issues at a time with one workstream each, or one issue at a time with TEHAS_MAX_CYCLES=1 (see {file})"
        ));
    }
    // The cycle's time bounds in the order they must sit in: the gate under
    // the stall that must not fire while a gate prints nothing, one child at
    // or under the whole cycle, and the cycle under what the unit outlives.
    // Each is refused, not clamped.
    let (stall, verify, child, work, plan) = (
        number(vars, "TEHAS_WORK_STALL"),
        number(vars, "TEHAS_VERIFY_TIMEOUT"),
        number(vars, "TEHAS_CHILD_TIMEOUT"),
        number(vars, "TEHAS_WORK_TIMEOUT"),
        number(vars, "TEHAS_PLAN_TIMEOUT"),
    );
    if stall <= verify {
        return Err(format!(
            "TEHAS_WORK_STALL ({stall}) is not longer than TEHAS_VERIFY_TIMEOUT ({verify}): a gate that prints nothing would be stopped as stalled (see {file})"
        ));
    }
    if child > work {
        return Err(format!(
            "TEHAS_CHILD_TIMEOUT ({child}) is more than TEHAS_WORK_TIMEOUT ({work}): a child that outlives its cycle is one tehas stopped too late (see {file})"
        ));
    }
    let max = rules::WORK_TIMEOUT_MAX;
    if work > max {
        return Err(format!(
            "TEHAS_WORK_TIMEOUT ({work}) is more than {max}: tehas-cycle@.service stops a cycle after 8 hours, and the stop and the report need the hour after the limit (see {file})"
        ));
    }
    let max = rules::PLAN_TIMEOUT_MAX;
    if plan > max {
        return Err(format!(
            "TEHAS_PLAN_TIMEOUT ({plan}) is more than {max}: a planning turn may take at most two hours, and while one runs no other planning turn starts (see {file})"
        ));
    }
    // One level under the domain's parent needs a parent: example.org has
    // none that is a name of ours.
    if on("TEHAS_EDGE_ONE_LEVEL") && vars.text("TEHAS_DOMAIN").matches('.').count() < 2 {
        return Err(format!(
            "TEHAS_EDGE_ONE_LEVEL is on and TEHAS_DOMAIN is not a subdomain such as demo.example.org: its names are already one level deep (see {file})"
        ));
    }
    plugins_together(vars, file)?;
    if on("TEHAS_PREVIEWS") && !some("TEHAS_DOMAIN") {
        return Err(format!(
            "TEHAS_PREVIEWS is on and TEHAS_DOMAIN is not set: a preview has no address without it (see {file})"
        ));
    }
    Ok(())
}

/// What only a good load sets: the three sizes in MiB, for the df figures of
/// dispatch, clean and preview, and the dashboard's lab host name, which
/// follows the edge's unless the instance named one.
fn last(vars: &mut Vars) {
    for name in [
        "TEHAS_PREVIEW_MIN_FREE",
        "TEHAS_CYCLE_MIN_FREE",
        "TEHAS_CLEAN_MIN_FREE",
        "TEHAS_CYCLE_STOP_FREE",
        "TEHAS_SCRATCH_MAX",
    ] {
        let mb = rules::mem_mb(&vars.text(name)).unwrap_or_default();
        vars.set(&format!("{name}_MB"), mb);
    }
}

/// The opening of a load: `vars` as instance.env leaves them, run by its shell,
/// before any name is judged or dropped. The file and its text.
fn run_instance(vars: &mut Vars, host: &mut dyn Host) -> Result<(String, Vec<u8>), String> {
    or_default(vars, "TEHAS_HOME", format!("{}/tehas", vars.text("HOME")));
    let instance = instance_dir(vars, host);
    let dir = instance.bare_path().display().to_string();
    let file = instance.file(kept::INSTANCE_ENV).display().to_string();
    let Some(text) = host.read(&file) else {
        return Err(format!(
            "no instance.env in {dir} (run tehas setup, or copy instances/example and fill it in)"
        ));
    };
    sweep(vars);
    vars.set("TEHAS_INSTANCE_DIR", dir);
    scan(&text, &file)?;
    test_only(vars, host, &text, &file)?;
    let sourced = host.source(&file, vars);
    // No list at all: the file ended the shell before it was asked for one.
    if !sourced.vars.is_empty() {
        take(vars, sourced.vars);
    }
    if !sourced.ok {
        return Err(format!("{file} could not be read as shell"));
    }
    Ok((file, text))
}

/// What instance.env gives `name`, a name of `IGNORED` too: the load's own
/// opening, ended before the load drops a name. None where the file leaves it
/// unset or empty. For the update alone, which reads a setting that went.
pub fn given_by_instance(
    vars: &mut Vars,
    host: &mut dyn Host,
    name: &str,
) -> Result<Option<String>, String> {
    run_instance(vars, host)?;
    Ok(Some(vars.text(name)).filter(|value| !value.is_empty()))
}

/// tehas_load. Err is the line for standard error, without its `tehas: `.
/// `vars` holds what the load had done either way.
pub fn load(vars: &mut Vars, host: &mut dyn Host, uid: &str) -> Result<(), String> {
    let (file, text) = run_instance(vars, host)?;
    carried_settings(vars, &mut |line| host.warn(line));
    role_models(vars, &file)?;
    tokens(vars, host, &text, &file)?;
    retired_names(vars, &file)?;
    ignored_names(vars, host, IGNORED);
    ignored_kinds(vars, host, IGNORED_KINDS);
    unknown_names(vars, host);
    renamed(vars, host, &file)?;
    // The given set is what the instance gave, taken here: after
    // app_login it would hold the login the load worked out of
    // state/github/login, and the rules row would then check the file's
    // answer as if the manager had written the line.
    let gave = given(vars);
    // Whether the instance named a driver at all: the load's default fills
    // the setting in either way, and only a line of it is a request.
    let driver_said = has(vars, "TEHAS_DRIVER");
    app_login(vars, host, &file)?;
    // Asked before the defaults fill the feature's settings in; said after the
    // values are checked, so a malformed one is named as such first.
    let set = |name: &str| match name.strip_suffix(rules::FAMILY) {
        Some(front) => vars.prefixed(front).into_iter().find(|n| has(vars, n)),
        None => has(vars, name).then(|| name.to_string()),
    };
    let building = features::refuse_building_settings(&set, &|name| vars.text(name));
    defaults(vars, host, uid);
    check_values(vars, &gave, &file)?;
    selectors(vars);
    plugin_grants(vars, &file)?;
    plugin_origins(vars, &file)?;
    host_values(vars, &text, &file)?;
    switches(vars);
    host_switches(vars);
    features::refuse_building(&|name| vars.text(name)).map_err(|why| {
        // The reason begins with the setting. One of the host stands in its
        // own file, unless the instance's sets it.
        let host_set =
            |s: &&rules::Setting| why.split(' ').next() == Some(s.name) && !assigns(&text, s.name);
        match HOST.iter().find(host_set) {
            Some(_) => format!("{why} (see {})", credential_file(vars)),
            None => format!("{why} (see {file})"),
        }
    })?;
    building.map_err(|why| format!("{why} (see {file})"))?;
    // Lean is the only driver since 2.4: the switch has no off state, so a
    // line that says off is a mistake the operator sees, like a retired name.
    if rules::switch(&vars.text("TEHAS_LEAN")) == Some(false) {
        return Err(format!(
            "TEHAS_LEAN is off and lean has been the only driver since 2.4: take the line out or set it to on (see {file})"
        ));
    }
    // Classic keeps its name in the rules file as an inert word, and a line
    // that asks for it is what the operator sees, like a line of `off`.
    if driver_said && vars.text("TEHAS_DRIVER") == "classic" {
        return Err(format!(
            "TEHAS_DRIVER is classic and lean has been the only driver since 2.4: take the line out or set it to lean (see {file})"
        ));
    }
    together(vars, &file)?;
    last(vars);
    Ok(())
}

/// Every setting a command could require that holds no value of its rule, with
/// why, for tehas_require to read. An empty one is tehas_require's to name.
pub fn bad(vars: &Vars) -> Vec<(String, String)> {
    let roles = ["PI_ENSEMBLE_MODEL_", "PI_ENSEMBLE_PROVIDER_"]
        .iter()
        .flat_map(|prefix| vars.prefixed(prefix));
    // The bot login row checks the line the manager wrote, the same
    // given set check_values uses: with an upstream named and the
    // instance giving the line. A login the load worked out of
    // state/github/login is the load's own answer, named once there;
    // it is no entry of the script a shell evals.
    let gave = given(vars);
    let asked =
        |name: &str| name != "TEHAS_BOT_LOGIN" || (upstream_named(vars) && gave.contains(name));
    TABLE
        .iter()
        .map(|s| s.name.to_string())
        .chain(roles)
        .filter(|name| has(vars, name))
        .filter(|name| asked(name))
        .filter_map(|name| {
            let why = rules::check(&name, &vars.text(&name)).err()?;
            Some((name, why))
        })
        .collect()
}

/// `value` as one word of a shell's input.
fn quote(out: &mut Vec<u8>, value: &[u8]) {
    out.push(b'\'');
    for byte in value {
        if *byte == b'\'' {
            out.extend_from_slice(b"'\\''");
        } else {
            out.push(*byte);
        }
    }
    out.push(b'\'');
}

/// A name and its value, as bytes.
type Pair<'a> = (&'a [u8], &'a [u8]);

/// What the load dropped from `start`, and what it set.
pub fn changes<'a>(start: &'a Vars, vars: &'a Vars) -> (Vec<&'a [u8]>, Vec<Pair<'a>>) {
    let dropped = start
        .map
        .keys()
        .filter(|name| !vars.map.contains_key(*name) && is_name(name))
        .map(Vec::as_slice)
        .collect();
    let set = vars
        .set
        .iter()
        .filter(|name| is_name(name))
        .filter_map(|name| Some((name.as_slice(), vars.map.get(name)?.as_slice())))
        .collect();
    (dropped, set)
}

/// The lines that take a shell from `start` to `vars`, for it to eval: what
/// the load dropped, what it set, `_tehas_bad`, and `_tehas_required`: the
/// settings an instance has to set itself, so no command of the shell holds a
/// copy of them.
pub fn script(start: &Vars, vars: &Vars) -> Vec<u8> {
    let mut out = Vec::new();
    let (dropped, set) = changes(start, vars);
    for name in dropped {
        out.extend_from_slice(b"unset -v ");
        out.extend_from_slice(name);
        out.push(b'\n');
    }
    for (name, value) in set {
        out.extend_from_slice(b"export ");
        out.extend_from_slice(name);
        out.push(b'=');
        quote(&mut out, value);
        out.push(b'\n');
    }
    out.extend_from_slice(b"declare -gA _tehas_bad\n_tehas_bad=(");
    for (name, why) in bad(vars) {
        out.extend_from_slice(format!("[{name}]=").as_bytes());
        quote(&mut out, why.as_bytes());
        out.push(b' ');
    }
    out.extend_from_slice(b")\n");
    out.extend_from_slice(b"_tehas_required=(");
    for name in super::INSTANCE_SETTINGS {
        out.extend_from_slice(name.as_bytes());
        out.push(b' ');
    }
    out.extend_from_slice(b")\n_tehas_loaded=1\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::login_of;

    const FILE: &str = "/i/instance.env";
    const MINIMAL: [&str; 5] = [
        "TEHAS_ADAPTER_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
    ];

    /// A host whose instance.env is the lines given, each KEY=value, which
    /// the source adds to the environment it is handed, as `set -a` would.
    struct Fake {
        lines: Vec<String>,
        text: Option<Vec<u8>>,
        pointer: Option<Vec<u8>>,
        cpus: i64,
        cpus_asked: u32,
        ok: bool,
        ended: bool,
        /// Files other than instance.env, by path.
        files: BTreeMap<String, Vec<u8>>,
        warned: Vec<String>,
    }

    impl Fake {
        fn new(lines: &[&str]) -> Fake {
            let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            Fake {
                text: Some(lines.join("\n").into_bytes()),
                lines,
                pointer: None,
                cpus: 8,
                cpus_asked: 0,
                ok: true,
                ended: false,
                files: BTreeMap::new(),
                warned: Vec::new(),
            }
        }
        fn file(mut self, path: &str, text: &str) -> Fake {
            self.files
                .insert(path.to_string(), text.as_bytes().to_vec());
            self
        }
        fn with(extra: &[&str]) -> Fake {
            Fake::new(&[&MINIMAL[..], extra].concat())
        }
    }

    impl Host for Fake {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            if path.ends_with("instance-dir") {
                return self.pointer.clone();
            }
            if path.ends_with("/env") || path.ends_with(State::BotLogin.relative()) {
                return self.files.get(path).cloned();
            }
            self.text.clone()
        }
        fn source(&mut self, _file: &str, env: &Vars) -> Sourced {
            let mut vars: BTreeMap<Vec<u8>, Vec<u8>> =
                env.iter().map(|(k, v)| (k.to_vec(), v.to_vec())).collect();
            for line in &self.lines {
                let (k, v) = line.split_once('=').unwrap();
                vars.insert(k.as_bytes().to_vec(), v.as_bytes().to_vec());
            }
            vars.insert(b"_".to_vec(), b"/usr/bin/env".to_vec());
            vars.insert(b"SHLVL".to_vec(), b"9".to_vec());
            if self.ended {
                vars.clear();
            }
            Sourced {
                vars: vars.into_iter().collect(),
                ok: self.ok,
            }
        }
        fn cpus(&mut self) -> i64 {
            self.cpus_asked += 1;
            self.cpus
        }
        fn warn(&mut self, line: &str) {
            self.warned.push(line.to_string());
        }
    }

    fn start(pairs: &[(&str, &str)]) -> Vars {
        let mut all = vec![
            ("HOME", "/h"),
            ("TEHAS_INSTANCE_DIR", "/i"),
            ("PATH", "/bin"),
        ];
        all.extend_from_slice(pairs);
        Vars::new(
            all.iter()
                .map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec())),
        )
    }

    fn run(host: &mut Fake) -> (Vars, Result<(), String>) {
        let mut vars = start(&[]);
        let got = load(&mut vars, host, "1000");
        (vars, got)
    }
    fn loads(extra: &[&str]) -> Vars {
        let (vars, got) = run(&mut Fake::with(extra));
        assert_eq!(got, Ok(()));
        vars
    }
    fn refused(extra: &[&str]) -> String {
        run(&mut Fake::with(extra)).1.unwrap_err()
    }

    #[test]
    fn the_checkout_is_checked_as_the_instance_gave_it_and_not_as_derived() {
        assert_eq!(
            refused(&["TEHAS_WORK_REPO=repos/app"]),
            "TEHAS_WORK_REPO is not valid: expected an absolute path (see /i/instance.env)"
        );
        // A checkout made from a relative home is not named: the home is, as
        // the host setting it is.
        let mut vars = start(&[("TEHAS_HOME", "tehas-home")]);
        assert_eq!(
            load(&mut vars, &mut Fake::with(&[]), "1000"),
            Err("TEHAS_HOME is not valid: expected an absolute path (see the environment)".into())
        );
        assert!(vars.text("TEHAS_WORK_REPO").starts_with("tehas-home/"));
    }

    #[test]
    fn a_host_setting_is_checked_where_the_host_gives_it() {
        let key = "abcdefghijklmnopqrstuvwxyz012345";
        let host_file = "(see /h/.config/tehas/env)";
        for (name, value, why) in [
            (
                "TEHAS_MCP_KEYS",
                "short",
                "key 1 is not at least 32 characters of A-Za-z0-9_-",
            ),
            ("TEHAS_MCP", "yes", "expected on or off"),
            (
                "TEHAS_MODEL_KEY_MAIN",
                "sk-one two",
                "expected one word of printable characters, with no quote, backslash, $ or backtick",
            ),
        ] {
            let mut vars = start(&[(name, value)]);
            let got = load(&mut vars, &mut Fake::with(&[]), "1000").unwrap_err();
            assert_eq!(got, format!("{name} is not valid: {why} {host_file}"));
            assert!(!got.contains(value), "{got}");
        }
        assert_eq!(
            load(
                &mut start(&[("TEHAS_INSTANCE_DIR", "i")]),
                &mut Fake::with(&[]),
                "1000"
            ),
            Err("TEHAS_INSTANCE_DIR is not valid: expected an absolute path (see the environment or /h/.config/tehas/instance-dir)".into())
        );
        // Good values load, and the MCP switch reaches its reader as 1 or 0.
        let mut vars = start(&[
            ("TEHAS_MCP", "on"),
            ("TEHAS_MCP_KEYS", key),
            ("TEHAS_MODEL_KEY_MAIN", "sk-abc+/="),
        ]);
        assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1000"), Ok(()));
        assert_eq!(vars.text("TEHAS_MCP"), "1");
        let mut vars = start(&[("TEHAS_MCP", "off"), ("TEHAS_MODEL_KEY_X", "")]);
        assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1000"), Ok(()));
        assert_eq!(vars.text("TEHAS_MCP"), "0");
    }

    /// The switch of the read interface is the host's: off and unset load, and
    /// on is refused while the feature is building, with the host's file.
    #[test]
    fn the_read_server_is_refused_on_and_loads_off() {
        for off in ["off", "0", ""] {
            let mut vars = start(&[("TEHAS_READ_SERVER", off)]);
            assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1000"), Ok(()));
            let word = if off.is_empty() { "" } else { "0" };
            assert_eq!(vars.text("TEHAS_READ_SERVER"), word);
        }
        assert_eq!(
            load(
                &mut start(&[("TEHAS_READ_SERVER", "on")]),
                &mut Fake::with(&[]),
                "1000"
            ),
            Err("TEHAS_READ_SERVER is on and read-interface is still being built in this release: set it to off or take the line out (see /h/.config/tehas/env)".into())
        );
    }

    #[test]
    fn a_minimal_instance_loads_with_every_default() {
        let vars = loads(&[]);
        for (name, value) in [
            ("TEHAS_HOME", "/h/tehas"),
            ("TEHAS_WORK_REPO", "/h/tehas/repos/widget"),
            ("TEHAS_WORK_DIR", "/h/tehas/work/widget"),
            ("TEHAS_WORKSTREAMS", "1"),
            ("TEHAS_MAX_CYCLES", "7"),
            ("TEHAS_MAX_AWAITING", "9"),
            ("TEHAS_PLAN_TIMEOUT", "7200"),
            ("TEHAS_CHILD_TIMEOUT", "7200"),
            ("PI_ENSEMBLE_IMAGE", "tehas/pi-rukas:uid1000"),
            ("PI_ENSEMBLE_MAX_WORKSTREAMS", "1"),
            ("PI_ENSEMBLE_VERIFY_TIMEOUT_MS", "1800000"),
            ("PI_ENSEMBLE_INTEGRATION_VERIFY_TIMEOUT_MS", "1800000"),
            ("PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS", "1800000"),
            ("PI_ENSEMBLE_NO_DOCKER_SOCKET", "1"),
            ("PI_ENSEMBLE_NO_SSH", "1"),
            ("TEHAS_PREVIEW_MIN_FREE_MB", "5120"),
            ("TEHAS_CYCLE_MIN_FREE_MB", "10240"),
            ("TEHAS_CLEAN_MIN_FREE_MB", "30720"),
            ("TEHAS_CYCLE_STOP_FREE_MB", "5120"),
            ("TEHAS_SCRATCH_MAX_MB", "20480"),
        ] {
            assert_eq!(vars.text(name), value, "{name}");
        }
        assert!(vars.is_set("TEHAS_SIZE_MAX_FILES"));
    }

    #[test]
    fn an_empty_line_takes_the_default() {
        let vars = loads(&[
            "TEHAS_PLAN_TIMEOUT=",
            "TEHAS_CHILD_TIMEOUT=",
            "TEHAS_SITE_CONSOLE=",
        ]);
        assert_eq!(vars.text("TEHAS_PLAN_TIMEOUT"), "7200");
        assert_eq!(vars.text("TEHAS_CHILD_TIMEOUT"), "7200");
        assert_eq!(vars.text("TEHAS_SITE_CONSOLE"), "0");
    }

    /// Each case ends with the same setting loaded and never with a refusal.
    #[test]
    fn two_ids_of_the_app_that_differ_are_said_by_name_and_the_new_one_is_used() {
        const OLD: &str = "TEHAS_GITHUB_APP_ID";
        const NEW: &str = "TEHAS_ADAPTER_APP_ID";
        let line = format!("{OLD} and {NEW} are both set and differ: {NEW} is used; keep the right value under {NEW} and take the line of {OLD} out");
        for (old, new, used, said) in [
            (Some("700001"), Some("700002"), "700002", true),
            (Some("700002"), Some("700002"), "700002", false),
            (Some("700001"), None, "700001", false),
            (None, Some("700002"), "700002", false),
        ] {
            let given = |name: &str, id: Option<&str>| id.map(|id| format!("{name}={id}"));
            let lines: Vec<String> = [given(OLD, old), given(NEW, new)]
                .into_iter()
                .flatten()
                .collect();
            // MINIMAL without the id it names itself.
            let mut all: Vec<&str> = MINIMAL
                .iter()
                .copied()
                .filter(|l| !l.starts_with(NEW))
                .collect();
            all.extend(lines.iter().map(String::as_str));
            let mut host = Fake::new(&all);
            let (vars, got) = run(&mut host);
            assert_eq!(got, Ok(()), "{lines:?}");
            assert_eq!(vars.text(NEW), used, "{lines:?}");
            let differ: Vec<&String> = host
                .warned
                .iter()
                .filter(|w| w.contains("differ"))
                .collect();
            assert_eq!(differ, vec![&line; usize::from(said)], "{lines:?}");
            assert!(
                host.warned.iter().all(|w| !w.contains("70000")),
                "{:?}",
                host.warned
            );
        }
    }

    #[test]
    fn lean_is_on_when_unset_and_only_a_line_of_off_stops_the_load() {
        // Lean ships in 2.4: unset is on, on loads, and only off is refused.
        assert_eq!(loads(&[]).text("TEHAS_LEAN"), "1");
        assert_eq!(loads(&["TEHAS_LEAN=on"]).text("TEHAS_LEAN"), "1");
        assert_eq!(loads(&["TEHAS_LEAN=1"]).text("TEHAS_LEAN"), "1");
        assert_eq!(loads(&["TEHAS_DRIVER=lean"]).text("TEHAS_LEAN"), "1");
        let off = format!("TEHAS_LEAN is off and lean has been the only driver since 2.4: take the line out or set it to on (see {FILE})");
        for line in ["TEHAS_LEAN=off", "TEHAS_LEAN=0"] {
            assert_eq!(refused(&[line]), off, "{line}");
        }
        // A value outside the switch words is refused as a bad value, as any
        // other switch's.
        assert!(
            refused(&["TEHAS_LEAN=yes"]).starts_with("TEHAS_LEAN is not valid: expected on or off")
        );
        // A lean default loads: the driver word and the switch stand together.
        let vars = loads(&["TEHAS_DRIVER=lean"]);
        assert_eq!(vars.text("TEHAS_LEAN"), "1");
        assert_eq!(vars.text("TEHAS_DRIVER"), "lean");
    }

    #[test]
    fn the_review_loops_settings_load_with_a_warning_and_are_dropped() {
        let mut vars = start(&[]);
        let mut host = Fake::with(&["TEHAS_REVIEW=on", "TEHAS_REVIEW_REPO=acme/backlog"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert!(!vars.is_set("TEHAS_REVIEW"));
        assert!(!vars.is_set("TEHAS_REVIEW_REPO"));
        for name in ["TEHAS_REVIEW", "TEHAS_REVIEW_REPO"] {
            assert!(
                host.warned.iter().any(|w| w.starts_with(&format!(
                    "{name} is no longer read: the review loop left core in 2.0"
                ))),
                "{:?}",
                host.warned
            );
        }
    }

    #[test]
    fn an_unknown_name_warns_once_and_the_load_still_holds() {
        let mut vars = start(&[]);
        let mut host = Fake::with(&["TEHAS_FUTURE_SWITCH=on", "TEHAS_FUTURE_SWITCH=off"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert_eq!(
            host.warned,
            ["TEHAS_FUTURE_SWITCH is no setting tehas reads: nothing uses it; remove it from the instance"]
        );
        // Never a refusal and never smaller: the name stays as the instance
        // gave it, so a 1.4.x instance loses nothing and still loads.
        assert_eq!(vars.text("TEHAS_FUTURE_SWITCH"), "off");
    }

    #[test]
    fn a_name_tehas_knows_never_warns_of_itself() {
        let mut vars = start(&[]);
        // A ruled name, a retired one, a dropped one, and a name of another
        // program's family: none of them says anything unknown.
        let mut host = Fake::with(&[
            "TEHAS_ADAPTER=",
            "TEHAS_ADAPTER_UPSTREAM=",
            "TEHAS_PLUGIN_ORIGINS_FLOORPLAN=",
            "TEHAS_DISPATCHER=rust",
            "TEHAS_OUTSOURCE=on",
            "PI_ENSEMBLE_FUTURE=1",
        ]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert!(
            host.warned.iter().all(|w| !w.ends_with(
                " is no setting tehas reads: nothing uses it; remove it from the instance"
            )),
            "{:?}",
            host.warned
        );
    }

    const PIN: &str = "0123456789abcdef0123456789abcdef01234567";
    /// A sha256 of the upstream's server key, as its pins hold it.
    const SPKI: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    fn plugins_line() -> String {
        format!("TEHAS_PLUGINS=floorplan=https://github.com/tehas-app/tehas-plugin-floorplan@{PIN}")
    }

    /// A load with plugins turned on by the test variable.
    fn plugged(extra: &[&str]) -> (Vars, Result<(), String>) {
        let mut vars = start(&[(crate::features::TEST_VAR, "plugins")]);
        let got = load(&mut vars, &mut Fake::with(extra), "1000");
        (vars, got)
    }
    fn plugged_refused(extra: &[&str]) -> String {
        plugged(extra).1.unwrap_err()
    }

    #[test]
    fn plugins_follow_their_switch_at_the_load() {
        // The hold is lifted: on loads as any other switch, with no test
        // variable and in a release.
        for value in ["on", "1"] {
            let vars = loads(&[&format!("TEHAS_PLUGIN={value}")]);
            assert_eq!(vars.text("TEHAS_PLUGIN"), "1", "{value}");
        }
        for value in ["off", "0", ""] {
            let vars = loads(&[&format!("TEHAS_PLUGIN={value}")]);
            assert_eq!(vars.text("TEHAS_PLUGIN"), "0", "{value}");
        }
        assert_eq!(loads(&[]).text("TEHAS_PLUGIN"), "0");
        // Off, with an empty grants line: it loads, and the line is unset.
        let vars = loads(&["TEHAS_PLUGIN=off", "TEHAS_PLUGIN_GRANTS_X="]);
        assert_eq!(vars.text("TEHAS_PLUGIN"), "0");
        assert!(!vars.is_set("TEHAS_PLUGIN_GRANTS_X"));
        // A malformed grants line alone is refused by its rule.
        assert!(refused(&["TEHAS_PLUGIN_GRANTS_X=view"])
            .starts_with("TEHAS_PLUGIN_GRANTS_X is not valid: expected the plugin's whole commit"));
    }

    /// Each own setting of plugins, a well formed line and a malformed one.
    fn plugin_lines() -> [(&'static str, String, &'static str); 6] {
        [
            ("TEHAS_PLUGINS", plugins_line(), "x"),
            ("TEHAS_PLUGINS_MAX", "TEHAS_PLUGINS_MAX=5".into(), "five"),
            (
                "TEHAS_PLUGINS_OFF",
                "TEHAS_PLUGINS_OFF=floorplan".into(),
                "Floor Plan",
            ),
            (
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN",
                format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={PIN} product"),
                "view",
            ),
            (
                "TEHAS_PLUGIN_ACCESS",
                "TEHAS_PLUGIN_ACCESS=write".into(),
                "owner",
            ),
            (
                "TEHAS_PLUGIN_GATE_ADDR",
                "TEHAS_PLUGIN_GATE_ADDR=127.0.0.1:8611".into(),
                "not an address",
            ),
        ]
    }

    #[test]
    fn a_release_refuses_a_malformed_plugin_setting_by_its_rule() {
        for (name, _, bad) in plugin_lines() {
            let why = rules::check(name, bad).expect_err(name);
            let line = format!("{name}={bad}");
            // A line of the pins beside it, so only the malformed one is wrong.
            let pins = plugins_line();
            let extra: Vec<&str> = if name == "TEHAS_PLUGINS" {
                vec![&line]
            } else {
                vec![&pins, &line]
            };
            assert_eq!(
                refused(&extra),
                format!("{name} is not valid: {why} (see {FILE})"),
                "{line}"
            );
        }
    }

    #[test]
    fn a_release_loads_a_well_formed_plugin_setting_and_it_turns_nothing_on() {
        let lines = plugin_lines();
        let pins = plugins_line();
        for (name, line, _) in &lines {
            let (vars, got) = run(&mut Fake::with(&[&pins, line]));
            assert_eq!(got, Ok(()), "{name}");
            assert!(
                !crate::features::on_in("plugins", &|n| vars.text(n)),
                "{name}"
            );
        }
        let all: Vec<&str> = lines.iter().map(|(_, l, _)| l.as_str()).collect();
        let (vars, got) = run(&mut Fake::with(&all));
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_PLUGIN"), "0");
        let get = |n: &str| vars.text(n);
        assert!(!crate::features::on_in("plugins", &get));
        assert_eq!(crate::features::installs_in(&get).1.len(), 0);
    }

    #[test]
    fn the_adapter_selector_loads_unset_empty_and_the_default_name_alone() {
        // Every other text refuses with the one line naming the name it
        // takes, and the name is the entry's own, not its label (tehas-app/tehas-factory#5094).
        let why = "expected no value or the one this release names, github; take the line out to run the default this release names";
        let pin = format!("plugin:github@{PIN}");
        for value in [
            "on",
            "1",
            "builtin",
            "GitHub",
            "GitHub ",
            " github",
            "plugin:github",
            pin.as_str(),
        ] {
            let want = format!("TEHAS_ADAPTER is not valid: {why} (see {FILE})");
            assert_eq!(refused(&[&format!("TEHAS_ADAPTER={value}")]), want);
            // A test that names the adapter changes nothing: the rule
            // refuses the value before the registry is asked.
            let mut vars = start(&[(crate::features::TEST_VAR, "adapter")]);
            let line = format!("TEHAS_ADAPTER={value}");
            let got = load(&mut vars, &mut Fake::with(&[&line]), "1000");
            assert_eq!(got, Err(want));
        }
        // Unset or empty loads, and the load writes no value of its own.
        let vars = loads(&["TEHAS_ADAPTER="]);
        assert!(!vars.is_set("TEHAS_ADAPTER") || vars.text("TEHAS_ADAPTER").is_empty());
        let vars = loads(&[]);
        assert!(!vars.is_set("TEHAS_ADAPTER"));
        // The words the 2.0 manual wrote for the default load as unset,
        // each of them, alone and with a test that names the adapter
        // (tehas-app/tehas-factory#5110).
        for value in ["off", "0"] {
            let vars = loads(&[&format!("TEHAS_ADAPTER={value}")]);
            assert!(!vars.is_set("TEHAS_ADAPTER"), "TEHAS_ADAPTER={value}");
            assert!(
                vars.text("TEHAS_ADAPTER").is_empty(),
                "TEHAS_ADAPTER={value}"
            );
            let mut vars = start(&[(crate::features::TEST_VAR, "adapter")]);
            let line = format!("TEHAS_ADAPTER={value}");
            assert_eq!(load(&mut vars, &mut Fake::with(&[&line]), "1000"), Ok(()));
            assert!(!vars.is_set("TEHAS_ADAPTER"), "TEHAS_ADAPTER={value}");
            // The feature reads as on, as it does with the line unset.
            assert!(crate::features::on_in("adapter", &|n| vars.text(n)));
        }
        // The one plugin name of the default loads, and choosing it does
        // what empty does: the adapter is on, as it is with the line out.
        let chosen = crate::features::release_adapter_plugin(
            include_bytes!("../../../../api/plugins-default"),
            include_str!("../../../../api/adapter/component.pin"),
        )
        .expect("the release's default entries name their adapter");
        let line = format!("TEHAS_ADAPTER={chosen}");
        let vars = loads(&[&line]);
        assert_eq!(vars.text("TEHAS_ADAPTER"), chosen);
        assert!(crate::features::on_in("adapter", &|n| vars.text(n)));
    }

    /// The client certificate and its key a named upstream needs.
    const CERT: &str = "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt";
    const KEY: &str = "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key";

    /// The pair rule's words for an upstream named without its pins.
    fn no_pins() -> String {
        format!("TEHAS_ADAPTER_UPSTREAM names an upstream and TEHAS_ADAPTER_UPSTREAM_SPKI is not set: give one or two sha256 pins of the upstream's server key (see {FILE})")
    }

    #[test]
    fn the_adapter_upstream_settings_load_in_a_release_and_an_upstream_needs_its_pins() {
        let cert = "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt";
        let key = "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key";
        // Pins with no upstream named stop the load, naming both settings.
        let pins = format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}");
        assert_eq!(
            refused(&[&pins]),
            format!("TEHAS_ADAPTER_UPSTREAM_SPKI is set and TEHAS_ADAPTER_UPSTREAM names no upstream: name the upstream or take the line out (see {FILE})")
        );
        // The certificate and its key load as a pair.
        loads(&[cert, key]);
        for name in [
            "TEHAS_ADAPTER_UPSTREAM_SPKI",
            "TEHAS_ADAPTER_UPSTREAM_CERT",
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
        ] {
            // A malformed value is named by its rule.
            let space = format!("{name}=two words");
            assert!(
                refused(&[&space]).starts_with(&format!("{name} is not valid: ")),
                "{space}"
            );
        }
        let url = "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org:8443";
        assert_eq!(refused(&[url]), no_pins());
        // Naming the adapter changes nothing of it.
        let mut vars = start(&[(crate::features::TEST_VAR, "adapter")]);
        let got = load(&mut vars, &mut Fake::with(&[url]), "1000");
        assert_eq!(got, Err(no_pins()));
        // Lines left empty load.
        loads(&[
            "TEHAS_ADAPTER=",
            "TEHAS_ADAPTER_UPSTREAM=",
            "TEHAS_PLUGIN_ORIGINS_FLOORPLAN=",
        ]);
    }

    /// An instance that names an upstream with its pins, its client
    /// certificate and that certificate's key loads in a release; the
    /// egress refusals and the origins stop it, naming adapter-egress,
    /// until a test turns that on.
    #[test]
    fn a_release_loads_an_upstream_with_one_or_two_pins_and_its_certificate() {
        let url = "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org";
        let other = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let one = format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}");
        let two = format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI} {other}");
        let cert = "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt";
        let key = "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key";
        for lines in [
            vec![url, one.as_str(), cert, key],
            vec![url, two.as_str(), cert, key],
        ] {
            let vars = loads(&lines);
            assert_eq!(
                vars.text("TEHAS_ADAPTER_UPSTREAM"),
                "https://adapter.example.org",
                "{lines:?}"
            );
        }
        for line in [
            "TEHAS_ADAPTER_EGRESS_DENY=pypi.org",
            "TEHAS_PLUGIN_ORIGINS_FLOORPLAN=https://github.com/acme/floorplan@0123abcd",
        ] {
            let name = line.split('=').next().unwrap();
            assert_eq!(
                refused(&[line]),
                format!("{name} is set and adapter-egress is still being built in this release: take the line out (see {FILE})")
            );
            let mut vars = start(&[(crate::features::TEST_VAR, "adapter-egress")]);
            let got = load(&mut vars, &mut Fake::with(&[line]), "1000");
            assert_eq!(got, Ok(()), "{line}");
        }
    }

    #[test]
    fn the_egress_settings_stop_a_release_load_naming_their_feature() {
        // The family: one line per plugin, refused by the line the instance
        // has, as the update names it.
        for (name, value) in [
            ("TEHAS_ADAPTER_EGRESS_DENY", "pypi.org"),
            (
                "TEHAS_PLUGIN_ORIGINS_FLOORPLAN",
                "https://github.com/acme/floorplan@0123abcd",
            ),
        ] {
            assert_eq!(
                refused(&[&format!("{name}={value}")]),
                format!("{name} is set and adapter-egress is still being built in this release: take the line out (see {FILE})")
            );
        }
        // A malformed value is named as such before the feature.
        let space = "TEHAS_ADAPTER_EGRESS_DENY=two words";
        assert!(
            refused(&[space]).starts_with("TEHAS_ADAPTER_EGRESS_DENY is not valid: "),
            "{space}"
        );
    }

    /// A malformed origins line is refused by its own rule before the
    /// building feature is asked, naming the setting and never the value.
    /// A well formed line still stops a release naming adapter-egress,
    /// and loads when a test turns that feature on.
    #[test]
    fn a_malformed_origins_line_is_named_by_its_rule_before_the_feature() {
        let malformed = "TEHAS_PLUGIN_ORIGINS_FLOORPLAN=two words";
        let got = refused(&[malformed]);
        assert!(
            got.starts_with("TEHAS_PLUGIN_ORIGINS_FLOORPLAN is not valid: "),
            "{got}"
        );
        assert!(!got.contains("two words"), "{got}");
        assert!(!got.contains("adapter-egress"), "{got}");
        let line = "TEHAS_PLUGIN_ORIGINS_FLOORPLAN=https://github.com/acme/floorplan@0123abcd";
        assert_eq!(
            refused(&[line]),
            format!("TEHAS_PLUGIN_ORIGINS_FLOORPLAN is set and adapter-egress is still being built in this release: take the line out (see {FILE})")
        );
        // With the feature on, the rule still refuses a malformed line
        // and the well formed one loads.
        for line in [malformed, line] {
            let mut vars = start(&[(crate::features::TEST_VAR, "adapter-egress")]);
            let got = load(&mut vars, &mut Fake::with(&[line]), "1000");
            if line == malformed {
                let Err(why) = got else {
                    panic!("{line}: the rule takes it");
                };
                assert!(
                    why.starts_with("TEHAS_PLUGIN_ORIGINS_FLOORPLAN is not valid: "),
                    "{why}"
                );
            } else {
                assert_eq!(got, Ok(()), "{line}");
            }
        }
    }

    /// A malformed upstream or pin is refused by its rule before the
    /// feature is asked, naming the setting and never the value.
    #[test]
    fn a_malformed_upstream_setting_is_named_by_its_rule_and_not_shown() {
        let other = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let equal = format!("{SPKI} {SPKI}");
        for (name, value) in [
            ("TEHAS_ADAPTER_UPSTREAM", "adapter.example.org:8443"),
            ("TEHAS_ADAPTER_UPSTREAM", "http://adapter.example.org"),
            ("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org/"),
            (
                "TEHAS_ADAPTER_UPSTREAM",
                "https://adapter.example.org:08443",
            ),
            ("TEHAS_ADAPTER_UPSTREAM_SPKI", "d6iRzK+9Y8kUY2zPp0a2rw=="),
            ("TEHAS_ADAPTER_UPSTREAM_SPKI", equal.as_str()),
            ("TEHAS_ADAPTER_UPSTREAM_SPKI", &other[1..]),
        ] {
            let why = rules::check(name, value).expect_err(value);
            let got = refused(&[&format!("{name}={value}")]);
            assert_eq!(got, format!("{name} is not valid: {why} (see {FILE})"));
            assert!(!got.contains(value), "{got}");
        }
    }

    /// Every example of the upstream's settings through the load, beside
    /// a well formed other half: taken where the rule takes it, and
    /// otherwise refused by its rule, naming the setting and never the
    /// value, in a release too. An upstream example that names none
    /// beside the pin line meets the pins stop instead.
    #[test]
    fn the_load_holds_every_example_of_the_upstream_settings() {
        use crate::settings::upstream_tests::{EXAMPLES, UPSTREAM};
        let url = "https://adapter.example.org";
        for (name, value, taken) in EXAMPLES {
            let line = format!("{name}={value}");
            let other = if *name == UPSTREAM {
                format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}")
            } else {
                format!("TEHAS_ADAPTER_UPSTREAM={url}")
            };
            let got = upstream_load(&[&line, &other, CERT, KEY]);
            if *name == UPSTREAM && *taken && !names_upstream(value) {
                // The companion pin line stands with no upstream named.
                assert_eq!(
                    got,
                    Err(format!("TEHAS_ADAPTER_UPSTREAM_SPKI is set and TEHAS_ADAPTER_UPSTREAM names no upstream: name the upstream or take the line out (see {FILE})")),
                    "{line}"
                );
                continue;
            }
            if *taken {
                assert_eq!(got, Ok(()), "{line}");
                continue;
            }
            let Err(why) = rules::check(name, value) else {
                panic!("{line}: the rule takes it");
            };
            if value.is_empty() {
                // An empty pin set is no pins: the pair rule's case.
                assert!(got.is_err_and(|e| e.contains(" is not set: ")), "{line}");
                continue;
            }
            let want = format!("{name} is not valid: {why} (see {FILE})");
            assert_eq!(got, Err(want.clone()), "{line}");
            assert_eq!(refused(&[&line]), want, "{line}");
            if value.len() > 3 {
                assert!(!want.contains(value), "{line}");
            }
        }
    }

    /// `direct` loads in a release as unset and empty do: no building
    /// refusal, no pair rule, and the line stays as the instance gave it.
    #[test]
    fn a_release_loads_direct_as_no_upstream() {
        for line in ["TEHAS_ADAPTER_UPSTREAM=direct", "TEHAS_ADAPTER_UPSTREAM="] {
            let vars = loads(&[line]);
            assert!(crate::features::on_in("adapter-upstream", &|n| vars.text(n)));
        }
        let vars = loads(&["TEHAS_ADAPTER_UPSTREAM=direct"]);
        assert_eq!(vars.text("TEHAS_ADAPTER_UPSTREAM"), "direct");
        // The adapter's selector is another setting: it takes no word.
        assert!(refused(&["TEHAS_ADAPTER=direct"]).starts_with("TEHAS_ADAPTER is not valid: "));
    }

    /// A load of `lines` beside the minimal instance, with no test
    /// variable: adapter-upstream has shipped, so its settings meet their
    /// rules in a release.
    fn upstream_load(lines: &[&str]) -> Result<(), String> {
        run(&mut Fake::with(lines)).1
    }

    #[test]
    fn an_upstream_without_its_pins_stops_the_load_naming_both() {
        let why = format!("TEHAS_ADAPTER_UPSTREAM names an upstream and TEHAS_ADAPTER_UPSTREAM_SPKI is not set: give one or two sha256 pins of the upstream's server key (see {FILE})");
        let url = "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org";
        assert_eq!(upstream_load(&[url]), Err(why.clone()));
        assert_eq!(
            upstream_load(&[url, "TEHAS_ADAPTER_UPSTREAM_SPKI="]),
            Err(why)
        );
        let pins = format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}");
        assert_eq!(upstream_load(&[url, &pins, CERT, KEY]), Ok(()));
        // No upstream asks for no pins.
        for none in ["", "direct"] {
            let line = format!("TEHAS_ADAPTER_UPSTREAM={none}");
            assert_eq!(upstream_load(&[&line]), Ok(()), "{line}");
        }
        assert_eq!(upstream_load(&[]), Ok(()));
    }

    /// Pins with no upstream named, unset, empty or `direct`, stop the
    /// load naming both settings and never echo the pin value; an empty
    /// pin line is the same as unset, the four together load, and the
    /// pins stop the load before the certificate pair is asked.
    #[test]
    fn pins_with_no_upstream_named_stop_the_load_naming_both() {
        let why = format!("TEHAS_ADAPTER_UPSTREAM_SPKI is set and TEHAS_ADAPTER_UPSTREAM names no upstream: name the upstream or take the line out (see {FILE})");
        let pins = format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}");
        assert_eq!(upstream_load(&[&pins]), Err(why.clone()));
        for none in ["", "direct"] {
            let line = format!("TEHAS_ADAPTER_UPSTREAM={none}");
            assert_eq!(upstream_load(&[&line, &pins]), Err(why.clone()), "{line}");
        }
        let got = upstream_load(&[&pins]).unwrap_err();
        assert!(!got.contains(SPKI), "{got}");
        // An empty pin line is the same as unset.
        assert_eq!(upstream_load(&["TEHAS_ADAPTER_UPSTREAM_SPKI="]), Ok(()));
        // The four together load.
        let url = "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org";
        assert_eq!(upstream_load(&[url, &pins, CERT, KEY]), Ok(()));
        // The pins stop the load before the certificate pair is asked.
        assert_eq!(upstream_load(&[&pins, CERT, KEY]), Err(why));
    }

    /// A named upstream needs its pins, its client certificate and that
    /// certificate's key; the certificate and the key each need the other,
    /// with no upstream too.
    #[test]
    fn an_upstream_needs_its_certificate_and_its_key_and_the_two_go_together() {
        let url = "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org";
        let pins = format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}");
        let pins = pins.as_str();
        let cert = "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt";
        let key = "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key";
        let named = |missing: &str, give: &str| {
            Err(format!("TEHAS_ADAPTER_UPSTREAM names an upstream and {missing} is not set: give {give} (see {FILE})"))
        };
        let crt =
            "the absolute path of the client certificate the adapter host presents to the upstream";
        let crt_key = "the absolute path of that certificate's key";
        assert_eq!(
            upstream_load(&[url, pins]),
            named("TEHAS_ADAPTER_UPSTREAM_CERT", crt)
        );
        assert_eq!(
            upstream_load(&[url, pins, cert]),
            named("TEHAS_ADAPTER_UPSTREAM_CERT_KEY", crt_key)
        );
        assert_eq!(
            upstream_load(&[url, pins, key]),
            named("TEHAS_ADAPTER_UPSTREAM_CERT", crt)
        );
        let alone = |set: &str, unset: &str| {
            Err(format!(
                "{set} is set and {unset} is not set: give both or neither (see {FILE})"
            ))
        };
        assert_eq!(
            upstream_load(&[cert]),
            alone(
                "TEHAS_ADAPTER_UPSTREAM_CERT",
                "TEHAS_ADAPTER_UPSTREAM_CERT_KEY"
            )
        );
        assert_eq!(
            upstream_load(&[key]),
            alone(
                "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
                "TEHAS_ADAPTER_UPSTREAM_CERT"
            )
        );
        let direct = "TEHAS_ADAPTER_UPSTREAM=direct";
        assert_eq!(upstream_load(&[direct, cert, key]), Ok(()));
        assert_eq!(upstream_load(&[url, pins, cert, key]), Ok(()));
    }

    /// What a release says first: a malformed value by its shape, then an
    /// upstream named without its pins.
    #[test]
    fn a_release_names_a_malformed_upstream_first_and_then_the_missing_pins() {
        let url = "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org";
        let pins = format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}");
        // A malformed upstream, with its pins or without.
        let bad = "TEHAS_ADAPTER_UPSTREAM=adapter.example.org:8443";
        for lines in [vec![bad], vec![bad, pins.as_str()]] {
            assert!(
                refused(&lines).starts_with("TEHAS_ADAPTER_UPSTREAM is not valid: "),
                "{lines:?}"
            );
        }
        // A well formed upstream with malformed pins.
        assert!(refused(&[url, "TEHAS_ADAPTER_UPSTREAM_SPKI=x"])
            .starts_with("TEHAS_ADAPTER_UPSTREAM_SPKI is not valid: "),);
        // A well formed upstream with no pins, and one with all it needs.
        assert_eq!(refused(&[url]), no_pins());
        loads(&[url, &pins, CERT, KEY]);
    }

    #[test]
    fn the_upstream_and_the_origins_load_where_a_test_turns_adapter_egress_on() {
        let mut vars = start(&[(crate::features::TEST_VAR, "adapter-egress")]);
        let mut host = Fake::with(&[
            "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org:8443",
            &format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}"),
            CERT,
            KEY,
            "TEHAS_PLUGIN_ORIGINS_FLOORPLAN=https://github.com/acme/floorplan@0123abcd",
        ]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert_eq!(
            vars.text("TEHAS_ADAPTER_UPSTREAM"),
            "https://adapter.example.org:8443"
        );
    }

    #[test]
    fn plugins_load_with_their_lines_where_a_test_turns_them_on() {
        let line = plugins_line();
        let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={PIN} view product model:2000000 action:refresh hook:after:change.offered");
        let (vars, got) = plugged(&[
            "TEHAS_PLUGIN=on",
            &line,
            &grants,
            "TEHAS_PLUGIN_ACCESS=write",
            "TEHAS_DOMAIN=example.org",
        ]);
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_PLUGIN"), "1");
        // A plugin with no grants line, or grants for another commit, loads:
        // it is refused at the update, not here.
        let other = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={} product", "f".repeat(40));
        assert_eq!(plugged(&["TEHAS_PLUGIN=on", &line]).1, Ok(()));
        assert_eq!(plugged(&["TEHAS_PLUGIN=on", &line, &other]).1, Ok(()));
    }

    #[test]
    fn a_version_loads_with_its_grants_and_another_tag_stops_every_command() {
        let at = |tag: &str| format!("TEHAS_PLUGINS=floorplan=https://h.example/x@{tag}");
        let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={PIN} product");
        assert_eq!(plugged(&[&at("v1.2.0"), &grants]).1, Ok(()));
        // Nobody granted it yet: the update says so, not the load.
        assert_eq!(plugged(&[&at("v1.2.0")]).1, Ok(()));
        assert_eq!(
            plugged(&[&at("v1.2.0"), "TEHAS_PLUGINS_OFF=floorplan"]).1,
            Ok(())
        );
        for tag in ["main", "v1.2", "release-1.2.0"] {
            let why = plugged_refused(&[&at(tag), &grants]);
            assert!(why.contains("or a version's tag"), "{tag}: {why}");
        }
    }

    #[test]
    fn a_plugin_address_that_can_name_another_repository_stops_the_load() {
        let at = |path: &str| format!("TEHAS_PLUGINS=floorplan=https://h.example/{path}@{PIN}");
        let why = plugged_refused(&[&at("one/../two/x")]);
        assert!(
            why.starts_with("TEHAS_PLUGINS is not valid: floorplan: "),
            "{why}"
        );
        assert!(why.contains("write https://h.example/two/x"), "{why}");
        assert_eq!(plugged(&[&at("two/x/")]).1, Ok(()));
    }

    #[test]
    fn a_grants_line_names_a_plugin_of_the_pins() {
        let line = plugins_line();
        let stray = format!("TEHAS_PLUGIN_GRANTS_MAP={PIN} product");
        let why = format!("TEHAS_PLUGIN_GRANTS_MAP names no plugin of TEHAS_PLUGINS: a grants line is TEHAS_PLUGIN_GRANTS_ and the plugin's name in upper case (see {FILE})");
        assert_eq!(plugged_refused(&[&line, &stray]), why);
        let lower = format!("TEHAS_PLUGIN_GRANTS_floorplan={PIN} product");
        assert!(plugged_refused(&[&line, &lower])
            .starts_with("TEHAS_PLUGIN_GRANTS_floorplan names no plugin of TEHAS_PLUGINS"));
    }

    #[test]
    fn the_max_line_bounds_the_pins_at_its_bound_and_one_over_refuses() {
        let many: Vec<String> = (0..3)
            .map(|n| format!("p{n}=https://h.example/{n}@{PIN}"))
            .collect();
        let two = format!("TEHAS_PLUGINS={}", many[..2].join(" "));
        let three = format!("TEHAS_PLUGINS={}", many.join(" "));
        assert_eq!(plugged(&[&two, "TEHAS_PLUGINS_MAX=2"]).1, Ok(()));
        assert_eq!(plugged(&[&three, "TEHAS_PLUGINS_MAX=3"]).1, Ok(()));
        assert_eq!(
            plugged_refused(&[&three, "TEHAS_PLUGINS_MAX=2"]),
            format!(
                "TEHAS_PLUGINS names 3 plugins, more than the 2 of TEHAS_PLUGINS_MAX (see {FILE})"
            )
        );
        // With no line the row's default of 42 holds, so these load.
        assert_eq!(plugged(&[&three]).1, Ok(()));
    }

    #[test]
    fn an_off_name_must_be_a_plugin_of_the_pins() {
        let line = plugins_line();
        assert_eq!(
            plugged_refused(&[&line, "TEHAS_PLUGINS_OFF=stats"]),
            format!("TEHAS_PLUGINS_OFF names stats, which TEHAS_PLUGINS does not name: take the name out of TEHAS_PLUGINS_OFF or add the plugin to TEHAS_PLUGINS (see {FILE})")
        );
        assert_eq!(plugged(&[&line, "TEHAS_PLUGINS_OFF=floorplan"]).1, Ok(()));
        assert_eq!(plugged(&[&line, "TEHAS_PLUGINS_OFF="]).1, Ok(()));
    }

    #[test]
    fn a_plugin_named_with_a_secret_word_stops_the_load() {
        let line = format!("TEHAS_PLUGINS=token=https://h.example/x@{PIN}");
        assert_eq!(
            plugged_refused(&[&line]),
            format!("TEHAS_PLUGINS is not valid: token is a word tehas-industry takes for a secret in a setting's name, so it would refuse TEHAS_PLUGIN_GRANTS_TOKEN: choose another name (see {FILE})")
        );
        let stray = format!("TEHAS_PLUGIN_GRANTS_KEY={PIN} product");
        assert!(plugged_refused(&[&plugins_line(), &stray])
            .starts_with("TEHAS_PLUGIN_GRANTS_KEY names no plugin of TEHAS_PLUGINS"));
    }

    #[test]
    fn a_grant_of_a_later_tehas_stops_the_load_naming_the_word() {
        let line = plugins_line();
        let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={PIN} product net:api.example.org");
        assert_eq!(
            plugged_refused(&[&line, &grants]),
            format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN is not valid: net:api.example.org is reserved for plugins v2 (see {FILE})")
        );
    }

    #[test]
    fn a_grant_of_the_merge_stops_the_load() {
        let line = plugins_line();
        let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={PIN} product merge");
        assert_eq!(
            plugged_refused(&[&line, &grants]),
            format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN is not valid: merge is reserved: the merge is a person's, and no plugin is granted it in this release (see {FILE})")
        );
    }

    #[test]
    fn a_view_or_an_action_needs_the_domain_and_the_access() {
        let line = plugins_line();
        for cap in ["view", "action:refresh"] {
            let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={PIN} product {cap}");
            assert_eq!(
                plugged_refused(&[&line, &grants, "TEHAS_PLUGIN_ACCESS=write"]),
                format!("floorplan is granted {cap} and TEHAS_DOMAIN is not set: a plugin's view and its actions are served only at a name of the domain, behind a sign-in over https (see {FILE})")
            );
            assert_eq!(
                plugged_refused(&[&line, &grants, "TEHAS_DOMAIN=example.org"]),
                format!("floorplan is granted {cap} and TEHAS_PLUGIN_ACCESS is not set: name the least permission on TEHAS_REPO that lets a person in, read, triage, write, maintain or admin (see {FILE})")
            );
            let (_, got) = plugged(&[
                &line,
                &grants,
                "TEHAS_DOMAIN=demo.example.org",
                "TEHAS_EDGE_ONE_LEVEL=on",
                "TEHAS_PLUGIN_ACCESS=read",
            ]);
            assert_eq!(got, Ok(()));
        }
        // Neither is needed by a plugin that shows nothing.
        let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={PIN} product model:10");
        assert_eq!(plugged(&[&line, &grants]).1, Ok(()));
    }

    #[test]
    fn a_file_that_sets_the_test_variable_stops_the_load() {
        let got = refused(&["TEHAS_LEAN=on", "TEHAS_TEST_FEATURES=lean"]);
        assert_eq!(
            got,
            format!("{FILE} sets TEHAS_TEST_FEATURES: it is for the tests only, take the line out")
        );
        let mut host =
            Fake::with(&[]).file("/h/.config/tehas/env", "export TEHAS_TEST_FEATURES=lean\n");
        let got = load(&mut start(&[]), &mut host, "1000").unwrap_err();
        assert_eq!(
            got,
            "/h/.config/tehas/env sets TEHAS_TEST_FEATURES: it is for the tests only, take the line out"
        );
    }

    #[test]
    fn a_file_that_sets_the_gh_stub_stops_the_load_and_the_environment_keeps_it() {
        let var = crate::features::GH_STUB_VAR;
        let got = refused(&[&format!("{var}=1")]);
        assert_eq!(
            got,
            format!("{FILE} sets {var}: it is for the tests only, take the line out")
        );
        let mut host = Fake::with(&[]).file("/h/.config/tehas/env", &format!("export {var}=1\n"));
        let got = load(&mut start(&[]), &mut host, "1000").unwrap_err();
        assert_eq!(
            got,
            format!("/h/.config/tehas/env sets {var}: it is for the tests only, take the line out")
        );
        // From the environment it survives the load, for the programs the
        // command starts.
        let mut vars = start(&[(var, "1")]);
        assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1000"), Ok(()));
        assert_eq!(vars.text(var), "1");
    }

    #[test]
    fn the_test_variable_comes_from_the_environment_and_turns_it_on() {
        let mut vars = start(&[(crate::features::TEST_VAR, "lean")]);
        let mut host = Fake::with(&["TEHAS_LEAN=on"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert_eq!(vars.text("TEHAS_LEAN"), "1");
        assert_eq!(vars.text(crate::features::TEST_VAR), "lean");
    }

    #[test]
    fn a_switch_is_exported_in_the_form_its_readers_know() {
        let vars = loads(&[
            "TEHAS_WORK_IMAGES=on",
            "TEHAS_PREVIEWS=off",
            "TEHAS_ANALYTICS=0",
        ]);
        assert_eq!(vars.text("TEHAS_WORK_IMAGES"), "1");
        // The docs server serves the consoles only for a 1.
        assert_eq!(loads(&[]).text("TEHAS_SITE_CONSOLE"), "0");
        assert_eq!(
            loads(&["TEHAS_SITE_CONSOLE=on"]).text("TEHAS_SITE_CONSOLE"),
            "1"
        );
        assert_eq!(vars.text("TEHAS_PREVIEWS"), "0");
        assert_eq!(vars.text("TEHAS_ANALYTICS"), "off");
        assert_eq!(loads(&["TEHAS_ANALYTICS=1"]).text("TEHAS_ANALYTICS"), "on");
        assert_eq!(loads(&[]).text("TEHAS_ANALYTICS"), "on");
        // The rules between switches read the value after it is brought to form.
        let got = refused(&["TEHAS_PREVIEWS=on"]);
        assert!(
            got.starts_with("TEHAS_PREVIEWS is on and TEHAS_DOMAIN is not set"),
            "{got}"
        );
        loads(&["TEHAS_PREVIEWS=off"]);
    }

    #[test]
    fn the_energy_settings_of_a_1_4_host_load_and_are_not_read() {
        // Energy use left core in 2.0: any value, from the host or the
        // instance, loads, and nothing reads it.
        for name in [
            "TEHAS_ENERGY",
            "TEHAS_ENERGY_URL",
            "TEHAS_ENERGY_SOURCE_URL",
        ] {
            for value in ["on", "off", "viiwork", "gateway.lan/v1", ""] {
                let mut vars = start(&[(name, value)]);
                assert_eq!(
                    load(&mut vars, &mut Fake::with(&[]), "1000"),
                    Ok(()),
                    "{name}={value}"
                );
                assert!(!vars.is_set(name), "{name}={value}");
            }
            let mut host = Fake::with(&[]).file("/h/.config/tehas/env", &format!("{name}=solar\n"));
            assert_eq!(load(&mut start(&[]), &mut host, "1000"), Ok(()), "{name}");
            let mut host = Fake::with(&[&format!("{name}=solar")]);
            let mut vars = start(&[]);
            assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()), "{name}");
            assert!(!vars.is_set(name), "{name}");
            assert_eq!(
                host.warned,
                [format!(
                    "{name} is no longer read: energy use left core in 2.0 and returns as a plugin; remove it from the instance"
                )]
            );
        }
        assert_eq!(
            refused(&["TEHAS_MCP=yes"]),
            format!("TEHAS_MCP is not valid: expected on or off (see {FILE})")
        );
    }

    #[test]
    fn the_outsource_settings_of_a_1_4_instance_load_and_are_not_read() {
        // Outsource was dropped in 2.0: any value, on included, from the
        // instance or the environment, loads, and nothing reads it.
        for name in [
            "TEHAS_OUTSOURCE",
            "TEHAS_OUTSOURCE_TIMEOUT",
            "TEHAS_OUTSOURCE_GRACE",
            "TEHAS_OUTSOURCE_RETRIES",
            "TEHAS_OUTSOURCE_REST",
            "TEHAS_OUTSOURCE_REPOS",
            "TEHAS_OUTSOURCE_CONTRACTORS",
            "TEHAS_OUTSOURCE_JOIN_TTL",
            "TEHAS_OUTSOURCE_PROXY_ADDR",
            "TEHAS_OUTSOURCE_PROXY_IDLE",
        ] {
            for value in ["on", "off", "0", "600", "acme/widget", "127.0.0.1:8090", ""] {
                let mut vars = start(&[(name, value)]);
                assert_eq!(
                    load(&mut vars, &mut Fake::with(&[]), "1000"),
                    Ok(()),
                    "{name}={value}"
                );
                assert!(!vars.is_set(name), "{name}={value}");
                let mut host = Fake::with(&[&format!("{name}={value}")]);
                let mut vars = start(&[]);
                assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()), "{name}={value}");
                assert!(!vars.is_set(name), "{name}={value}");
                assert_eq!(
                    host.warned,
                    [format!(
                        "{name} is no longer read: outsource was dropped in 2.0; remove it from the instance"
                    )],
                    "{name}={value}"
                );
            }
        }
        // All of them in one instance: one warning each, and the load holds.
        let mut host = Fake::with(&[
            "TEHAS_OUTSOURCE=off",
            "TEHAS_OUTSOURCE_REPOS=",
            "TEHAS_OUTSOURCE_PROXY_IDLE=60",
            "TEHAS_OUTSOURCE_TIMEOUT=61",
        ]);
        assert_eq!(load(&mut start(&[]), &mut host, "1000"), Ok(()));
        assert_eq!(host.warned.len(), 4);
    }

    #[test]
    fn a_line_of_the_design_loads_warns_once_and_is_not_read() {
        for value in ["pixel", "beesknees26", "paper", "Pixel", "'two words'", ""] {
            let mut vars = start(&[]);
            let mut host = Fake::with(&[&format!("TEHAS_DESIGN={value}")]);
            assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()), "{value}");
            assert_eq!(
                host.warned,
                ["TEHAS_DESIGN is no longer read: the site has one design since 2.4; remove it from the instance"],
                "{value}"
            );
            assert!(!vars.is_set("TEHAS_DESIGN"), "{value}");
        }
        assert!(!loads(&[]).is_set("TEHAS_DESIGN"));
    }

    /// Any value, one that 2.3 refused too, and the script's address without
    /// the site's name beside it.
    #[test]
    fn a_line_of_the_visitor_counts_or_the_listing_loads_warns_once_and_is_not_read() {
        let listing = "since 2.4 the pages always ask search engines not to list them";
        let counts = "the site counts no visitors since 2.4";
        for (name, why, values) in [
            (
                "TEHAS_SITE_INDEXING",
                listing,
                ["on", "1", "off", "yes", ""],
            ),
            (
                "TEHAS_SITE_ANALYTICS_SRC",
                counts,
                [
                    "https://a.example/x.js",
                    "http://a.example/x.js",
                    "x\" onload=\"y",
                    "two words",
                    "",
                ],
            ),
            (
                "TEHAS_SITE_ANALYTICS_NAME",
                counts,
                ["widget", "two words", "a<b", "1", ""],
            ),
            (
                "TEHAS_SITE_ANALYTICS_COOKIE",
                counts,
                ["on", "0", "yes", "maybe", ""],
            ),
        ] {
            for value in values {
                let mut vars = start(&[]);
                let mut host = Fake::with(&[&format!("{name}={value}")]);
                assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()), "{name}={value}");
                assert_eq!(
                    host.warned,
                    [format!(
                        "{name} is no longer read: {why}; remove it from the instance"
                    )],
                    "{name}={value}"
                );
                assert!(!vars.is_set(name), "{name}={value}");
            }
            assert!(!loads(&[]).is_set(name), "{name}");
        }
    }

    #[test]
    fn the_driver_default_is_lean_and_a_line_of_classic_is_refused() {
        // Lean is the release's one driver: an unset value, an empty one,
        // and the word lean all load as lean.
        assert_eq!(loads(&[]).text("TEHAS_DRIVER"), "lean");
        assert_eq!(loads(&["TEHAS_DRIVER="]).text("TEHAS_DRIVER"), "lean");
        assert_eq!(loads(&["TEHAS_DRIVER=lean"]).text("TEHAS_DRIVER"), "lean");
        // The word stays in the rules file as an inert name, and a line that
        // asks for it is refused the way a line of `TEHAS_LEAN=off` is.
        assert_eq!(
            refused(&["TEHAS_DRIVER=classic"]),
            format!(
                "TEHAS_DRIVER is classic and lean has been the only driver since 2.4: take the line out or set it to lean (see {FILE})"
            )
        );
        for bad in ["Lean", "work-lean", "both"] {
            assert_eq!(
                refused(&[&format!("TEHAS_DRIVER={bad}")]),
                format!("TEHAS_DRIVER is not valid: expected classic or lean (see {FILE})")
            );
        }
    }

    #[test]
    fn every_roles_supplier_is_github_unless_the_instance_says_another() {
        for name in ["TEHAS_CODE_HOST", "TEHAS_ISSUES", "TEHAS_TICKETS"] {
            assert_eq!(loads(&[]).text(name), "github");
            assert_eq!(loads(&[&format!("{name}=")]).text(name), "github");
            assert_eq!(loads(&[&format!("{name}=github")]).text(name), "github");
            for bad in ["jira", "gitlab", "GitHub"] {
                assert_eq!(
                    refused(&[&format!("{name}={bad}")]),
                    format!("{name} is not valid: expected github: others are not built in this release (see {FILE})")
                );
            }
        }
    }

    /// One selector serves every role (plugin spec 2.0.0, 10.1): a name of
    /// a selector per role is no setting, so it warns as unknown and picks
    /// nothing.
    #[test]
    fn a_selector_per_role_is_an_unknown_name() {
        for name in [
            "TEHAS_ADAPTER_CODE_HOST",
            "TEHAS_ADAPTER_ISSUES",
            "TEHAS_ADAPTER_TICKETS",
        ] {
            let mut vars = start(&[]);
            let mut host = Fake::with(&[&format!("{name}=github")]);
            assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
            assert_eq!(
                host.warned,
                [format!(
                    "{name} is no setting tehas reads: nothing uses it; remove it from the instance"
                )]
            );
        }
    }

    #[test]
    fn a_renewal_period_is_whole_seconds_or_left_out() {
        assert_eq!(loads(&[]).text("TEHAS_ADAPTER_RENEW_EVERY"), "");
        assert_eq!(
            loads(&["TEHAS_ADAPTER_RENEW_EVERY=600"]).text("TEHAS_ADAPTER_RENEW_EVERY"),
            "600"
        );
        for typo in ["5m", "0", "300s"] {
            assert_eq!(
                refused(&[&format!("TEHAS_ADAPTER_RENEW_EVERY={typo}")]),
                format!("TEHAS_ADAPTER_RENEW_EVERY is not valid: expected a positive whole number (see {FILE})")
            );
        }
    }

    #[test]
    fn a_ceiling_the_instance_names_asks_no_host() {
        let mut host = Fake::with(&["TEHAS_MAX_CYCLES=4"]);
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_MAX_AWAITING"), "6");
        assert_eq!(host.cpus_asked, 0);
    }

    #[test]
    fn a_host_of_one_cpu_runs_one_cycle() {
        for cpus in [1, 0, -3] {
            let mut host = Fake::with(&[]);
            host.cpus = cpus;
            let (vars, _) = run(&mut host);
            assert_eq!(vars.text("TEHAS_MAX_CYCLES"), "1");
        }
    }

    #[test]
    fn a_concurrency_that_is_no_number_leaves_the_floor_of_three() {
        let mut host = Fake::with(&["TEHAS_MAX_CYCLES=two"]);
        let (vars, got) = run(&mut host);
        assert!(got
            .unwrap_err()
            .starts_with("TEHAS_MAX_CYCLES is not valid"));
        assert_eq!(vars.text("TEHAS_MAX_AWAITING"), "3");
    }

    #[test]
    fn the_environment_gives_only_the_kept_names() {
        let mut vars = start(&[
            ("TEHAS_REPO", "other/thing"),
            ("TEHAS_SITE_CONSOLE", "1"),
            ("PI_ENSEMBLE_DEBUG", "1"),
            ("TEHAS_WORK_CMD", "fake-work"),
            ("TEHAS_MODEL_KEY_FLEET", "t0"),
            ("PI_RUKAS_FOLLOW", "release"),
            ("TEHAS_MANAGER_VERSION", "v0.9.0"),
            ("TEHAS_MANAGER_NAME", "industry"),
        ]);
        let before = vars.clone();
        assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1"), Ok(()));
        assert_eq!(vars.text("TEHAS_REPO"), "acme/widget");
        assert_eq!(vars.text("TEHAS_SITE_CONSOLE"), "0");
        assert!(!vars.is_set("PI_ENSEMBLE_DEBUG"));
        assert_eq!(vars.text("TEHAS_WORK_CMD"), "fake-work");
        assert_eq!(vars.text("TEHAS_MODEL_KEY_FLEET"), "t0");
        assert_eq!(vars.text("PI_RUKAS_FOLLOW"), "release");
        assert_eq!(vars.text("TEHAS_MANAGER_VERSION"), "v0.9.0");
        assert_eq!(vars.text("TEHAS_MANAGER_NAME"), "industry");
        let text = String::from_utf8(script(&before, &vars)).unwrap();
        assert!(text.contains("unset -v PI_ENSEMBLE_DEBUG\n"), "{text}");
        assert!(!text.contains("TEHAS_WORK_CMD"), "{text}");
        assert!(!text.contains("SHLVL"), "{text}");
        assert!(!text.contains("export _="), "{text}");
    }

    #[test]
    fn the_polls_token_survives_the_sweep() {
        let mut vars = start(&[("TEHAS_GH_TOKEN", "ghs_poll")]);
        let before = vars.clone();
        assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1"), Ok(()));
        assert_eq!(vars.text("TEHAS_GH_TOKEN"), "ghs_poll");
        let text = String::from_utf8(script(&before, &vars)).unwrap();
        assert!(!text.contains("TEHAS_GH_TOKEN"), "{text}");
    }

    #[test]
    fn the_live_record_survives_the_sweep() {
        let mut vars = start(&[
            ("TEHAS_LIVE_CALLS", "/run/live/calls.tsv"),
            ("TEHAS_ASSIGNEE", "acme-dev"),
        ]);
        let before = vars.clone();
        assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1"), Ok(()));
        assert_eq!(vars.text("TEHAS_LIVE_CALLS"), "/run/live/calls.tsv");
        assert_ne!(vars.text("TEHAS_ASSIGNEE"), "acme-dev");
        let text = String::from_utf8(script(&before, &vars)).unwrap();
        assert!(!text.contains("TEHAS_LIVE_CALLS"), "{text}");
    }

    #[test]
    fn the_cycles_mark_survives_the_sweep() {
        let mut vars = start(&[
            ("TEHAS_CYCLE_MARK", "cycle.sock"),
            ("TEHAS_ASSIGNEE", "acme-dev"),
        ]);
        let before = vars.clone();
        assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1"), Ok(()));
        assert_eq!(
            vars.text("TEHAS_CYCLE_MARK"),
            "cycle.sock",
            "the load swept the cycle's mark away"
        );
        assert_ne!(vars.text("TEHAS_ASSIGNEE"), "acme-dev");
        let text = String::from_utf8(script(&before, &vars)).unwrap();
        assert!(!text.contains("TEHAS_CYCLE_MARK"), "{text}");
    }

    #[test]
    fn the_dispatchers_mark_survives_the_sweep() {
        let mut vars = start(&[
            ("TEHAS_DISPATCH_MARK", "dispatch.sock"),
            ("TEHAS_ASSIGNEE", "acme-dev"),
        ]);
        let before = vars.clone();
        assert_eq!(load(&mut vars, &mut Fake::with(&[]), "1"), Ok(()));
        assert_eq!(
            vars.text("TEHAS_DISPATCH_MARK"),
            "dispatch.sock",
            "the load swept the dispatcher's mark away"
        );
        assert_ne!(vars.text("TEHAS_ASSIGNEE"), "acme-dev");
        let text = String::from_utf8(script(&before, &vars)).unwrap();
        assert!(!text.contains("TEHAS_DISPATCH_MARK"), "{text}");
    }

    #[test]
    fn no_instance_file_is_refused_before_the_sweep() {
        let mut host = Fake::new(&[]);
        host.text = None;
        let mut vars = start(&[("TEHAS_REPO", "other/thing")]);
        let got = load(&mut vars, &mut host, "1");
        assert_eq!(
            got.unwrap_err(),
            "no instance.env in /i (run tehas setup, or copy instances/example and fill it in)"
        );
        assert_eq!(vars.text("TEHAS_REPO"), "other/thing");
        assert_eq!(vars.text("TEHAS_HOME"), "/h/tehas");
    }

    #[test]
    fn the_pointer_file_names_the_instance_or_the_config_is_it() {
        let mut host = Fake::with(&[]);
        host.pointer = Some(b"  /elsewhere  \nmore\n".to_vec());
        let home_only = || Vars::new([(b"HOME".to_vec(), b"/h".to_vec())]);
        let mut vars = home_only();
        assert_eq!(load(&mut vars, &mut host, "1"), Ok(()));
        assert_eq!(vars.text("TEHAS_INSTANCE_DIR"), "/elsewhere");
        host.pointer = Some(b"\n".to_vec());
        let mut vars = home_only();
        assert_eq!(load(&mut vars, &mut host, "1"), Ok(()));
        assert_eq!(vars.text("TEHAS_INSTANCE_DIR"), "/h/.config/tehas");
    }

    #[test]
    fn a_token_in_the_instance_is_refused_and_never_named() {
        for line in [
            "TEHAS_MODEL_KEY_X=sekret",
            "  export   TEHAS_MODEL_KEY_X=sekret",
            "\texport TEHAS_MODEL_KEY_X",
        ] {
            let got = scan(line.as_bytes(), FILE).unwrap_err();
            assert_eq!(
                got,
                "/i/instance.env sets a TEHAS_MODEL_KEY_ token: put it in ~/.config/tehas/env"
            );
        }
        for line in [
            "TEHAS_MCP_KEYS=sekret",
            "export TEHAS_MCP_DASHBOARD_KEYS=sekret",
        ] {
            let got = scan(line.as_bytes(), FILE).unwrap_err();
            assert!(got.ends_with("sets MCP keys: put TEHAS_MCP_KEYS and TEHAS_MCP_DASHBOARD_KEYS in ~/.config/tehas/env"));
            assert!(!got.contains("sekret"));
        }
        assert_eq!(
            scan(b"# TEHAS_MODEL_KEY_X=1\nTEHAS_MCP_KEYS\n", FILE),
            Ok(())
        );
        assert_eq!(scan(b"exportTEHAS_MCP_KEYS=1\n", FILE), Ok(()));
    }

    #[test]
    fn a_token_is_not_given_to_the_source() {
        struct NoSource;
        impl Host for NoSource {
            fn read(&self, _: &str) -> Option<Vec<u8>> {
                Some(b"TEHAS_MODEL_KEY_X=1\n".to_vec())
            }
            fn source(&mut self, _: &str, _: &Vars) -> Sourced {
                panic!("the file was run")
            }
            fn cpus(&mut self) -> i64 {
                1
            }
            fn warn(&mut self, _: &str) {}
        }
        let mut vars = start(&[]);
        assert!(load(&mut vars, &mut NoSource, "1").is_err());
    }

    #[test]
    fn a_file_that_fails_as_shell_keeps_what_it_set() {
        let mut host = Fake::with(&[]);
        host.ok = false;
        let (vars, got) = run(&mut host);
        assert_eq!(
            got.unwrap_err(),
            "/i/instance.env could not be read as shell"
        );
        assert_eq!(vars.text("TEHAS_REPO"), "acme/widget");
        assert!(!vars.is_set("TEHAS_SITE_CONSOLE"));
    }

    #[test]
    fn a_file_that_ended_its_shell_is_refused_and_takes_nothing_away() {
        let mut host = Fake::with(&[]);
        host.ok = false;
        host.ended = true;
        let (vars, got) = run(&mut host);
        assert!(got.is_err());
        assert_eq!(vars.text("PATH"), "/bin");
    }

    #[test]
    fn what_a_file_unsets_goes() {
        let mut vars = start(&[("EDITOR", "vi")]);
        take(&mut vars, vec![(b"PATH".to_vec(), b"/x".to_vec())]);
        assert!(!vars.is_set("EDITOR"));
        assert_eq!(vars.text("PATH"), "/x");
    }

    #[test]
    fn a_role_model_gets_the_subagent_provider_unless_it_names_its_own() {
        let vars = loads(&[
            "PI_ENSEMBLE_MODEL_OPS=small",
            "PI_ENSEMBLE_MODEL_DEVELOPER=big",
            "PI_ENSEMBLE_PROVIDER_DEVELOPER=other",
        ]);
        assert_eq!(vars.text("PI_ENSEMBLE_PROVIDER_OPS"), "test-provider");
        assert_eq!(vars.text("PI_ENSEMBLE_PROVIDER_DEVELOPER"), "other");
    }

    #[test]
    fn an_empty_role_model_is_not_set() {
        let vars = loads(&["PI_ENSEMBLE_MODEL_DEVELOPER="]);
        assert!(!vars.is_set("PI_ENSEMBLE_MODEL_DEVELOPER"));
    }

    #[test]
    fn a_role_pi_rukas_does_not_know_is_refused() {
        let roles = "DEVELOPER OPS EXPLORE ADVERSARIAL_DEVELOPER CODE_REVIEW_SPECIALIST";
        for name in [
            "PI_ENSEMBLE_MODEL_REVIEWER",
            "PI_ENSEMBLE_MODEL_",
            "PI_ENSEMBLE_PROVIDER_",
            "PI_ENSEMBLE_MODEL_developer",
        ] {
            assert_eq!(
                refused(&[&format!("{name}=m")]),
                format!("{name} names no role pi-rukas gives a model to; the roles are {roles}  (see {FILE})")
            );
        }
    }

    #[test]
    fn a_provider_needs_its_model() {
        assert_eq!(
            refused(&["PI_ENSEMBLE_PROVIDER_OPS=p"]),
            format!("PI_ENSEMBLE_PROVIDER_OPS is set and PI_ENSEMBLE_MODEL_OPS is not: pi-rukas ignores a provider without its model (see {FILE})")
        );
    }

    #[test]
    fn a_role_model_of_two_words_is_refused() {
        assert_eq!(
            refused(&["PI_ENSEMBLE_MODEL_EXPLORE=two words"]),
            format!("PI_ENSEMBLE_MODEL_EXPLORE is not valid: expected one word (see {FILE})")
        );
    }

    #[test]
    fn a_retired_name_is_refused_or_taken_as_what_it_asked_for() {
        assert_eq!(
            refused(&["TEHAS_FIXER_LOGIN="]),
            format!("TEHAS_FIXER_LOGIN is no longer read: the millwright is the login of the adapter's app, or the app TEHAS_MILLWRIGHT_APP names, so take the line out (see {FILE})")
        );
        assert_eq!(
            refused(&["TEHAS_FIXER_MAX_RETRIES=3"]),
            format!("TEHAS_FIXER_MAX_RETRIES is no longer read: the millwright's grant left in 2.0, so take the line out (see {FILE})")
        );
        assert_eq!(
            refused(&["TEHAS_WORK_MEMORY=8g", "TEHAS_CLONES=1"]),
            format!(
                "TEHAS_CLONES is set and this version of tehas has no database clones (see {FILE})"
            )
        );
        assert_eq!(
            refused(&["TEHAS_DISPATCHER=bash"]),
            format!("TEHAS_DISPATCHER is set and this version of tehas has no bash poll: every poll is tehas-dispatch, so take the line out (see {FILE})")
        );
        for line in [
            "TEHAS_CLONES=",
            "TEHAS_CLONES=0",
            "TEHAS_DISPATCHER=",
            "TEHAS_DISPATCHER=rust",
            "TEHAS_THEME=",
            "TEHAS_THEME=beesknees26",
            "TEHAS_LAYOUT=",
            "TEHAS_LAYOUT=business",
            "TEHAS_LOW_GATE=",
            "TEHAS_PRIORITY_FIELD=",
            "TEHAS_REFRESH_CONFLICTS=",
            "TEHAS_REFRESH_CONFLICTS=0",
            "TEHAS_REFRESH_CONFLICTS=1",
            "TEHAS_REFRESH_EVERY=",
            "TEHAS_REFRESH_EVERY=1",
            "TEHAS_REFRESH_EVERY=1440",
            "TEHAS_OVERLAP_HOLD=",
            "TEHAS_OVERLAP_HOLD=0",
        ] {
            let vars = loads(&[line]);
            assert!(!vars.is_set(line.split('=').next().unwrap()));
        }
        for (line, why) in [
            (
                "TEHAS_THEME=pixel",
                "is no longer read: the site has one design, so take the line out",
            ),
            (
                "TEHAS_PRIORITY_FIELD=Priority",
                "is no longer read: tehas order sets the order ready issues start in, so take the line out",
            ),
            (
                "TEHAS_LOW_GATE=/x/gate",
                "is no longer read: tehas order sets the order ready issues start in, so take the line out",
            ),
            (
                "TEHAS_REFRESH_CONFLICTS=yes",
                "is no longer read: the timed refresh scan is removed and tehas refresh --pr N asks for the refresh of one pull request, so take the line out",
            ),
            (
                "TEHAS_REFRESH_EVERY=010",
                "is no longer read: the timed refresh scan is removed and tehas refresh --pr N asks for the refresh of one pull request, so take the line out",
            ),
            (
                "TEHAS_REFRESH_EVERY=+10",
                "is no longer read: the timed refresh scan is removed and tehas refresh --pr N asks for the refresh of one pull request, so take the line out",
            ),
            (
                "TEHAS_REFRESH_EVERY=+1",
                "is no longer read: the timed refresh scan is removed and tehas refresh --pr N asks for the refresh of one pull request, so take the line out",
                ),
            (
                "TEHAS_OVERLAP_HOLD=1",
                "is no longer read: a host holds an issue out of the start order with tehas order set --only, so take the line out",
            ),
            (
                "TEHAS_LAYOUT=floor",
                "is no longer read: the front page is the plain dashboard, so take the line out",
            ),
        ] {
            assert_eq!(
                refused(&[line]),
                format!("{} {} (see {FILE})", line.split('=').next().unwrap(), why)
            );
        }
    }

    #[test]
    fn the_first_setting_of_the_table_is_the_one_told() {
        assert!(refused(&["TEHAS_SITE_CONSOLE=2", "TEHAS_READ_ONLY=9"])
            .starts_with("TEHAS_SITE_CONSOLE"));
        assert!(refused(&["TEHAS_READ_ONLY=9", "TEHAS_BRANCH=a b"]).starts_with("TEHAS_READ_ONLY"));
    }

    #[test]
    fn what_a_load_requires_later_does_not_refuse_it() {
        let (vars, got) = run(&mut Fake::with(&[
            "TEHAS_REPO=widget",
            "TEHAS_ALLOWED_LABELERS=alice ",
        ]));
        assert_eq!(got, Ok(()));
        let found: Vec<(String, String)> = bad(&vars);
        let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["TEHAS_REPO", "TEHAS_ALLOWED_LABELERS"]);
        assert_eq!(found[0].1, "expected owner/name");
    }

    #[test]
    fn an_optional_setting_is_checked_only_when_it_is_there() {
        loads(&[
            "TEHAS_BRANCH=",
            "TEHAS_BUILD_TIMEOUT=",
            "TEHAS_UPDATE_FROM=",
        ]);
        assert!(refused(&["TEHAS_BUILD_TIMEOUT=0"]).starts_with("TEHAS_BUILD_TIMEOUT is not valid"));
        assert!(refused(&["PI_RUKAS_FOLLOW="]).starts_with("PI_RUKAS_FOLLOW is not valid"));
    }

    #[test]
    fn the_settings_that_only_mean_something_together() {
        for (lines, want) in [
            (
                &["TEHAS_RUKAS_WORKAROUNDS=TEHAS_X@1.2"][..],
                "TEHAS_RUKAS_WORKAROUNDS names TEHAS_X, which is not set: remove its entry",
            ),
            (
                &["TEHAS_RUKAS_WORKAROUNDS=TEHAS_RUKAS_WORKAROUNDS@1.2"][..],
                "TEHAS_RUKAS_WORKAROUNDS names TEHAS_RUKAS_WORKAROUNDS, which is not set",
            ),
            (
                &["TEHAS_WORKSTREAMS=2", "TEHAS_MAX_CYCLES=3"][..],
                "TEHAS_WORKSTREAMS (2) and TEHAS_MAX_CYCLES (3) are both above 1",
            ),
            (
                &["TEHAS_WORK_STALL=1800"][..],
                "TEHAS_WORK_STALL (1800) is not longer than TEHAS_VERIFY_TIMEOUT (1800)",
            ),
            (
                &["TEHAS_WORK_TIMEOUT=3600", "TEHAS_CHILD_TIMEOUT=3601"][..],
                "TEHAS_CHILD_TIMEOUT (3601) is more than TEHAS_WORK_TIMEOUT (3600)",
            ),
            (
                &["TEHAS_WORK_TIMEOUT=25201"][..],
                "TEHAS_WORK_TIMEOUT (25201) is more than 25200",
            ),
            (
                &["TEHAS_PLAN_TIMEOUT=7201"][..],
                "TEHAS_PLAN_TIMEOUT (7201) is more than 7200",
            ),
            (
                &["TEHAS_PREVIEWS=1"][..],
                "TEHAS_PREVIEWS is on and TEHAS_DOMAIN is not set",
            ),
            (
                &["TEHAS_DOMAIN=example.org", "TEHAS_EDGE_ONE_LEVEL=1"][..],
                "TEHAS_EDGE_ONE_LEVEL is on and TEHAS_DOMAIN is not a subdomain",
            ),
        ] {
            let got = refused(lines);
            assert!(got.starts_with(want), "{got}");
            assert!(got.ends_with(&format!("(see {FILE})")), "{got}");
        }
    }

    #[test]
    fn a_workaround_for_a_setting_the_instance_has_loads() {
        loads(&[
            "PI_ENSEMBLE_COMMENT_RETENTION=0",
            "TEHAS_RUKAS_WORKAROUNDS=PI_ENSEMBLE_COMMENT_RETENTION@0.12.80",
        ]);
    }

    const REFUSAL: &str = "is no longer used: the factory acts as the adapter's app. Run tehas setup --new-app or give --app-id and --app-key-file.";
    fn login() -> String {
        format!("/h/tehas/{}", State::BotLogin.relative())
    }

    #[test]
    fn every_setting_row_of_the_renames_file_is_refused() {
        for row in renamed::rows()
            .into_iter()
            .filter(|r| !renamed::quiet(r.old, "x"))
        {
            let line = format!("{}=x", row.old);
            let got = refused(&[&line]);
            assert_eq!(got, format!("{} (see {FILE})", row.why()));
            assert!(got.starts_with(&format!("{} is no longer read: ", row.old)));
            if !row.new.is_empty() {
                assert!(got.contains(&format!(" renamed it {} (", row.new)), "{got}");
            }
            // The credential file is read too, and named.
            let mut host = Fake::with(&[]).file("/h/.config/tehas/env", &format!("{line}\n"));
            assert_eq!(
                run(&mut host).1.unwrap_err(),
                format!("{} (see /h/.config/tehas/env)", row.why())
            );
        }
    }

    #[test]
    fn the_managers_version_under_its_old_name_is_dropped_not_refused() {
        let vars = loads(&["TEHAS_INDUSTRY_VERSION=v0.9.0"]);
        assert!(!vars.is_set("TEHAS_INDUSTRY_VERSION"));
        assert!(!vars.is_set("TEHAS_MANAGER_VERSION"));
        let mut host =
            Fake::with(&[]).file("/h/.config/tehas/env", "TEHAS_INDUSTRY_VERSION=v0.9.0\n");
        assert_eq!(run(&mut host).1, Ok(()));
    }

    #[test]
    fn a_removed_line_that_asks_for_what_this_version_does_loads() {
        for line in [
            "TEHAS_IMPROVE_REPO=",
            "TEHAS_IMPROVE_RUKAS_REPO=",
            "TEHAS_IMPROVE_RUKAS_SKIP=",
            "TEHAS_IMPROVE_RUKAS_SKIP=0",
            "TEHAS_IMPROVE_MAX_OPEN=",
            "TEHAS_CYCLE_REPORT=",
            "TEHAS_EASY_MERGE=",
            "TEHAS_EASY_MERGE=0",
        ] {
            let vars = loads(&[line]);
            assert!(!vars.is_set(line.split('=').next().unwrap()), "{line}");
        }
        assert!(
            refused(&["TEHAS_EASY_MERGE=1"]).starts_with("TEHAS_EASY_MERGE is no longer read: ")
        );
        assert!(refused(&["TEHAS_BOT_LOGIN="]).starts_with("TEHAS_BOT_LOGIN is no longer read: "));
    }

    #[test]
    fn a_renamed_setting_is_in_no_list_of_names_this_version_reads() {
        for row in renamed::rows() {
            // One name is both: the bot login line is refused by the
            // renames row with no upstream and read as a setting with
            // one, so its rule lives in TABLE beside the row.
            let both = renamed::read_when_upstream(row.old);
            assert!(
                both || !TABLE.iter().any(|s| s.name == row.old),
                "{} is in TABLE",
                row.old
            );
            assert!(!KEPT.contains(&row.old), "{} is in KEPT", row.old);
            assert!(!RETIRED.contains(&row.old), "{} is in RETIRED", row.old);
            if !row.new.is_empty() {
                // Read, or said by its own notice where 2.4 ignores it.
                let known = TABLE.iter().any(|s| s.name == row.new)
                    || KEPT.contains(&row.new)
                    || IGNORED.iter().any(|(name, ..)| *name == row.new);
                assert!(
                    known,
                    "{} renames to {}, which the load does not know",
                    row.old, row.new
                );
            }
        }
    }

    #[test]
    fn the_app_names_the_bot_and_the_millwright() {
        let mut host = Fake::with(&[]).file(&login(), "new[bot]\n");
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert!(host.warned.is_empty(), "{:?}", host.warned);
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), "new[bot]");
        assert_eq!(vars.text("TEHAS_MILLWRIGHT_LOGIN"), "new[bot]");
    }

    #[test]
    fn an_empty_home_from_the_instance_reads_the_login_from_the_root() {
        let mut host = Fake::with(&["TEHAS_HOME="])
            .file(&format!("/{}", State::BotLogin.relative()), "new[bot]\n");
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), "new[bot]");
    }

    #[test]
    fn a_second_app_is_the_millwright_and_the_bot_stays_the_factorys() {
        let mut host =
            Fake::with(&["TEHAS_MILLWRIGHT_APP=acme-mill[bot]"]).file(&login(), "acme-app[bot]\n");
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert!(host.warned.is_empty(), "{:?}", host.warned);
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), "acme-app[bot]");
        assert_eq!(vars.text("TEHAS_MILLWRIGHT_LOGIN"), "acme-mill[bot]");
        // Before the first mint writes the login file there is no bot yet,
        // and the millwright is already the second app.
        let mut host = Fake::with(&["TEHAS_MILLWRIGHT_APP=acme-mill[bot]"]);
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert!(!vars.is_set("TEHAS_BOT_LOGIN"));
        assert_eq!(vars.text("TEHAS_MILLWRIGHT_LOGIN"), "acme-mill[bot]");
    }

    #[test]
    fn a_millwright_app_that_is_no_apps_login_is_refused() {
        let got = refused(&["TEHAS_MILLWRIGHT_APP=acme-mill"]);
        assert!(
            got.starts_with(
                "TEHAS_MILLWRIGHT_APP is not valid: expected the login of a GitHub App"
            ),
            "{got}"
        );
    }

    #[test]
    fn without_the_login_file_the_loader_sets_no_login() {
        let mut host = Fake::with(&[]);
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert!(!vars.is_set("TEHAS_BOT_LOGIN"));
        assert!(!vars.is_set("TEHAS_MILLWRIGHT_LOGIN"));
        assert!(host.warned.is_empty());
        let mut host = Fake::with(&[]).file(&login(), "\n");
        let (vars, _) = run(&mut host);
        assert!(!vars.is_set("TEHAS_BOT_LOGIN"));
    }

    #[test]
    fn token_settings_are_refused() {
        let file = |text: &str| Fake::with(&[]).file("/h/.config/tehas/env", text);
        let got = run(&mut file("GH_TOKEN=ghp_x\n")).1.unwrap_err();
        assert_eq!(got, format!("GH_TOKEN {REFUSAL}"));
        let got = run(&mut file("export GH_TOKEN=ghp_x\n")).1.unwrap_err();
        assert_eq!(got, format!("GH_TOKEN {REFUSAL}"));
        let got = run(&mut file("GH_CYCLE_TOKEN=ghp_x\n")).1.unwrap_err();
        assert_eq!(got, format!("GH_CYCLE_TOKEN {REFUSAL}"));
        assert_eq!(
            refused(&["GH_CYCLE_TOKEN=ghp_x"]),
            format!("GH_CYCLE_TOKEN {REFUSAL}")
        );
        assert_eq!(
            refused(&["TEHAS_CYCLE_LOGIN=acme-cycle"]),
            format!("TEHAS_CYCLE_LOGIN {REFUSAL}")
        );
    }

    /// tehas-app/tehas-factory#5568: a GH_TOKEN line in instance.env is
    /// refused with the file named, as plain or exported, so no command
    /// the load serves acts with it in the App's place.
    #[test]
    fn a_gh_token_in_instance_env_is_refused_with_the_file_named() {
        let words = format!(
            "GH_TOKEN {REFUSAL} Take the GH_TOKEN line out of {FILE}: a token there would act in the App's place."
        );
        assert_eq!(refused(&["GH_TOKEN=ghp_x"]), words);
        assert_eq!(refused(&["export GH_TOKEN=ghp_x"]), words);
        // A comment that names it is no line of it.
        run(&mut Fake::with(&["# GH_TOKEN=x"])).1.unwrap();
    }

    #[test]
    fn a_gh_token_outside_the_credential_file_is_not_the_factorys() {
        let mut vars = start(&[("GH_TOKEN", "ghp_other")]);
        let mut host = Fake::with(&[]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        run(&mut Fake::with(&[]).file(
            "/h/.config/tehas/env",
            "# GH_TOKEN=x\nTEHAS_MODEL_KEY_A=1\n",
        ))
        .1
        .unwrap();
    }

    #[test]
    fn app_id_is_required() {
        let mut host = Fake::new(&MINIMAL[1..]);
        let got = run(&mut host).1.unwrap_err();
        assert!(
            got.starts_with("TEHAS_ADAPTER_APP_ID is not set: run tehas setup"),
            "{got}"
        );
        assert!(got.ends_with(&format!("(see {FILE})")), "{got}");
    }

    /// The upstream's four lines: an https upstream, its pin, its client
    /// certificate and that certificate's key.
    fn upstream_four() -> Vec<String> {
        vec![
            "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org".to_string(),
            format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}"),
            CERT.to_string(),
            KEY.to_string(),
        ]
    }

    /// The minimal lines with the upstream's four and `extra`. `no_app`
    /// takes the App ID line out.
    fn upstream_instance(extra: &[&str], no_app: bool) -> Vec<String> {
        let base: &[&str] = if no_app { &MINIMAL[1..] } else { &MINIMAL };
        let mut all: Vec<String> = base.iter().map(|l| l.to_string()).collect();
        all.extend(upstream_four());
        all.extend(extra.iter().map(|l| l.to_string()));
        all
    }

    fn refs(lines: &[String]) -> Vec<&str> {
        lines.iter().map(String::as_str).collect()
    }

    /// With an upstream named the factory's tokens come through the
    /// adapter host: the load needs no TEHAS_ADAPTER_APP_ID. Without one it
    /// still does, `direct` and an empty line naming no upstream.
    #[test]
    fn an_upstream_named_loads_without_the_app_id() {
        let lines = upstream_instance(&[], true);
        let (vars, got) = run(&mut Fake::new(&refs(&lines)));
        assert_eq!(got, Ok(()));
        assert_eq!(
            vars.text("TEHAS_ADAPTER_UPSTREAM"),
            "https://adapter.example.org"
        );
        for none in ["direct", ""] {
            let line = format!("TEHAS_ADAPTER_UPSTREAM={none}");
            let mut base: Vec<String> = MINIMAL[1..].iter().map(|l| l.to_string()).collect();
            base.push(line);
            let got = run(&mut Fake::new(&refs(&base))).1.unwrap_err();
            assert!(
                got.starts_with("TEHAS_ADAPTER_APP_ID is not set: run tehas setup"),
                "{got}"
            );
            assert!(got.ends_with(&format!("(see {FILE})")), "{got}");
        }
    }

    /// An upstream named and the App ID set together load: the pair is
    /// accepted, and the id is read while it stands; with an upstream
    /// named no ask enters the App, whose mint answers no token there.
    #[test]
    fn an_upstream_and_the_app_id_load_together() {
        let lines = upstream_instance(&[], false);
        let (vars, got) = run(&mut Fake::new(&refs(&lines)));
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_ADAPTER_APP_ID"), "1");
    }

    /// With an upstream named the line the factory's manager writes gives
    /// the bot and the millwright their login, in place of
    /// state/github/login; TEHAS_MILLWRIGHT_APP still wins for the
    /// millwright, and the last line that sets the name wins.
    #[test]
    fn an_upstream_named_reads_the_bot_login_line() {
        let mut host = Fake::new(&refs(&upstream_instance(
            &["TEHAS_BOT_LOGIN=acme-gateway[bot]"],
            false,
        )))
        .file(&login(), "old-app[bot]\n");
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), "acme-gateway[bot]");
        assert_eq!(vars.text("TEHAS_MILLWRIGHT_LOGIN"), "acme-gateway[bot]");
        let vars = loads_upstream(&[
            "TEHAS_BOT_LOGIN=acme-gateway[bot]",
            "TEHAS_MILLWRIGHT_APP=acme-mill[bot]",
        ]);
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), "acme-gateway[bot]");
        assert_eq!(vars.text("TEHAS_MILLWRIGHT_LOGIN"), "acme-mill[bot]");
        // The last line that sets it wins, as a shell sourcing the file
        // reads it.
        let vars = loads_upstream(&[
            "TEHAS_BOT_LOGIN=not-a-bot",
            "TEHAS_BOT_LOGIN=acme-gateway[bot]",
        ]);
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), "acme-gateway[bot]");
        let got = refused_upstream(&[
            "TEHAS_BOT_LOGIN=acme-gateway[bot]",
            "TEHAS_BOT_LOGIN=not-a-bot",
        ]);
        assert!(got.starts_with("TEHAS_BOT_LOGIN is not valid: "), "{got}");
        // A slug of 39 characters is the bound of the shape.
        let slug = "a".repeat(39);
        let vars = loads_upstream(&[&format!("TEHAS_BOT_LOGIN={slug}[bot]")]);
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), format!("{slug}[bot]"));
    }

    fn loads_upstream(extra: &[&str]) -> Vars {
        let lines = upstream_instance(extra, false);
        let (vars, got) = run(&mut Fake::new(&refs(&lines)));
        assert_eq!(got, Ok(()));
        vars
    }

    fn refused_upstream(extra: &[&str]) -> String {
        let lines = upstream_instance(extra, false);
        run(&mut Fake::new(&refs(&lines))).1.unwrap_err()
    }

    /// A malformed line with an upstream named stops the load with the
    /// setting named and the value never echoed.
    #[test]
    fn an_upstream_named_refuses_a_malformed_bot_login() {
        let forty = "a".repeat(40);
        let long = format!("{forty}[bot]");
        for value in [
            "acme",            // no [bot]
            "ac me[bot]",      // a space
            long.as_str(),     // over the bound of the slug
            "",                // empty
            "acme\"[bot]",     // a quote inside the value
            "acme[bot]\nrest", // a newline in the value
            "a--b[bot]",       // hyphens run together are not single
            "-ab[bot]",        // a slug does not start with a hyphen
            "ab-[bot]",        // a slug does not end with one
        ] {
            let got = refused_upstream(&[&format!("TEHAS_BOT_LOGIN={value}")]);
            assert_eq!(
                got,
                "TEHAS_BOT_LOGIN is not valid: expected the login of the adapter's app, <slug>[bot] (see /i/instance.env)"
            );
            if value.len() > 3 {
                assert!(!got.contains(value), "{value:?} echoed in {got}");
            }
        }
    }

    /// With an upstream named and no line, the login file answers as
    /// today; with neither, the load sets nothing and does not stop.
    #[test]
    fn an_upstream_named_without_the_line_keeps_the_state_file() {
        let mut host =
            Fake::new(&refs(&upstream_instance(&[], false))).file(&login(), "old-app[bot]\n");
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), "old-app[bot]");
        assert_eq!(vars.text("TEHAS_MILLWRIGHT_LOGIN"), "old-app[bot]");
        let (vars, got) = run(&mut Fake::new(&refs(&upstream_instance(&[], false))));
        assert_eq!(got, Ok(()));
        assert!(!vars.is_set("TEHAS_BOT_LOGIN"));
        assert!(!vars.is_set("TEHAS_MILLWRIGHT_LOGIN"));
    }

    /// The same decision answers the bot login line everywhere: `direct`
    /// and an empty line name no upstream, so with the line set the load
    /// stops with the renames words exactly as it does when no upstream
    /// line is there at all. A value the rule refuses but that is neither
    /// empty nor `direct` names an upstream: the line is then read, and
    /// the load stops on the upstream's own refusal, or on the line's
    /// shape when the value of the line fails it.
    #[test]
    fn the_upstream_value_decides_the_bot_login_line_alone() {
        let renames = "TEHAS_BOT_LOGIN is no longer read: the bot is the GitHub App's login, kept in state/github/login, so take the line out (see /i/instance.env)";
        for none in ["direct", ""] {
            let line = format!("TEHAS_ADAPTER_UPSTREAM={none}");
            let got = refused_upstream(&[line.as_str(), "TEHAS_BOT_LOGIN=acme-gateway[bot]"]);
            assert_eq!(got, renames, "TEHAS_ADAPTER_UPSTREAM={none}");
        }
        for odd in [" direct", "DIRECT"] {
            let line = format!("TEHAS_ADAPTER_UPSTREAM={odd}");
            let got = refused_upstream(&[line.as_str(), "TEHAS_BOT_LOGIN=acme-gateway[bot]"]);
            assert!(
                got.starts_with("TEHAS_ADAPTER_UPSTREAM is not valid: "),
                "{odd:?}: {got}"
            );
            let bad = refused_upstream(&[line.as_str(), "TEHAS_BOT_LOGIN=not a bot"]);
            assert!(
                bad.starts_with("TEHAS_BOT_LOGIN is not valid: "),
                "{odd:?}: {bad}"
            );
        }
    }

    /// The script a shell evals stays what it was before the bot login
    /// row: a login kept in state/github/login is the load's own answer,
    /// not a line the instance gave, so with no upstream named it is
    /// exported and holds no `_tehas_bad` entry. The manager's line is
    /// the instance's own: a malformed one with an upstream named stops
    /// the load and joins the bad list as any refused line does.
    #[test]
    fn the_script_of_a_no_upstream_file_login_holds_no_bot_login_entry() {
        let mut host = Fake::with(&[]).file(&login(), "acme_app[bot]\n");
        let before = start(&[]);
        let mut vars = before.clone();
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        let text = String::from_utf8_lossy(&script(&before, &vars)).into_owned();
        assert!(
            text.contains("export TEHAS_BOT_LOGIN='acme_app[bot]'"),
            "the file answers the login: {text}"
        );
        assert!(
            text.contains("_tehas_bad=()"),
            "the file's login is no entry of the bad list: {text}"
        );
        // The line the manager wrote is checked as given: a malformed
        // one with an upstream named is refused by the load and listed.
        let lines = upstream_instance(&["TEHAS_BOT_LOGIN=acme\"[bot]"], false);
        let mut host = Fake::new(&refs(&lines));
        let before = start(&[]);
        let mut vars = before.clone();
        assert!(load(&mut vars, &mut host, "1000").is_err());
        let text = String::from_utf8_lossy(&script(&before, &vars)).into_owned();
        assert!(
            text.contains("[TEHAS_BOT_LOGIN]="),
            "the refused line the instance gave is a bad entry: {text}"
        );
    }

    /// What the rules table checks is what the instance gave: the line the
    /// manager wrote. A login the load worked out of state/github/login
    /// never reaches the row, and loads exactly as at the base: without
    /// an upstream the file answers as ever, and with one named and no
    /// line the load does not stop on the file's login. The same value
    /// written in instance.env as a line is refused, naming the setting
    /// and the file.
    #[test]
    fn the_rules_row_checks_the_line_the_manager_wrote_not_the_file() {
        for odd in ["acme_app[bot]", "acme.app[bot]"] {
            let file = format!("{odd}\n");
            // No upstream: the file's login gives the bot and the
            // millwright, as at the base, and nothing is said.
            let mut host = Fake::with(&[]).file(&login(), &file);
            let (vars, got) = run(&mut host);
            assert_eq!(got, Ok(()), "{odd}: the file's login loads as at the base");
            assert_eq!(vars.text("TEHAS_BOT_LOGIN"), odd);
            assert_eq!(vars.text("TEHAS_MILLWRIGHT_LOGIN"), odd);
            assert!(host.warned.is_empty(), "{odd}: {:?} said", host.warned);
            // An upstream named and no line: the same file loads, the
            // load does not stop on the file's login.
            let mut host = Fake::new(&refs(&upstream_instance(&[], false))).file(&login(), &file);
            let got = run(&mut host).1;
            assert_eq!(got, Ok(()), "{odd}: no line, no stop");
            // The same value as a line the manager wrote is refused, the
            // setting named and the file, the value never echoed.
            let got = refused_upstream(&[&format!("TEHAS_BOT_LOGIN={odd}")]);
            assert_eq!(
                got,
                "TEHAS_BOT_LOGIN is not valid: expected the login of the adapter's app, <slug>[bot] (see /i/instance.env)"
            );
        }
        // A file login of the ordinary shape stays silent without an
        // upstream too.
        let mut host = Fake::with(&[]).file(&login(), "old-app[bot]\n");
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_BOT_LOGIN"), "old-app[bot]");
        assert!(host.warned.is_empty(), "{:?}", host.warned);
    }

    #[test]
    fn millwright_may_be_the_bot() {
        let vars = Fake::with(&["TEHAS_ALLOWED_LABELERS=alice"]).file(&login(), "acme-app[bot]\n");
        let (vars, got) = run(&mut { vars });
        assert_eq!(got, Ok(()));
        assert_eq!(
            vars.text("TEHAS_BOT_LOGIN"),
            vars.text("TEHAS_MILLWRIGHT_LOGIN")
        );
    }

    #[test]
    fn the_login_of_the_app_is_one_line_slug_and_bot() {
        assert_eq!(login_of(b"acme[bot]\n"), Some("acme[bot]".to_string()));
        for bad in ["", "\n", "acme", "[bot]", "a b[bot]"] {
            assert_eq!(login_of(bad.as_bytes()), None, "{bad:?}");
        }
    }

    #[test]
    fn the_gate_listens_on_the_host_address_by_default() {
        assert_eq!(loads(&[]).text("TEHAS_PLUGIN_GATE_ADDR"), "127.0.0.1:8095");
        let private = std::net::Ipv4Addr::new(10, 0, 0, 7);
        let line = format!("TEHAS_HOST_ADDR={private}");
        let vars = loads(&[line.as_str()]);
        assert_eq!(
            vars.text("TEHAS_PLUGIN_GATE_ADDR"),
            format!("{private}:8095")
        );
        // Every address is no address for the gate: it keeps to the loopback.
        let vars = loads(&["TEHAS_HOST_ADDR=0.0.0.0"]);
        assert_eq!(vars.text("TEHAS_PLUGIN_GATE_ADDR"), "127.0.0.1:8095");
    }

    #[test]
    fn a_refused_load_keeps_its_defaults_and_not_what_comes_last() {
        let (vars, got) = run(&mut Fake::with(&[
            "TEHAS_PREVIEWS=1",
            "TEHAS_ADAPTER_APP_ID=7",
        ]));
        assert!(got.is_err());
        assert_eq!(vars.text("TEHAS_ADAPTER_APP_ID"), "7");
        assert_eq!(vars.text("TEHAS_SITE_CONSOLE"), "0");
        assert!(!vars.is_set("TEHAS_CYCLE_MIN_FREE_MB"));
    }

    #[test]
    fn the_script_quotes_a_value_as_one_word() {
        let before = start(&[]);
        let mut vars = before.clone();
        vars.set("TEHAS_X", "it's a $HOME\n`line`");
        vars.set("TEHAS_Y", vec![0xff, b'a']);
        vars.unset(b"PATH");
        let text = script(&before, &vars);
        let text = String::from_utf8_lossy(&text);
        assert!(
            text.contains("export TEHAS_X='it'\\''s a $HOME\n`line`'\n"),
            "{text}"
        );
        assert!(text.contains("unset -v PATH\n"), "{text}");
        assert!(script(&before, &vars).windows(2).any(|w| w == [0xff, b'a']));
    }

    #[test]
    fn the_script_says_nothing_of_a_name_no_shell_can_hold() {
        let before = Vars::new([
            (b"BASH_FUNC_x%%".to_vec(), b"() { :; }".to_vec()),
            (b"a.b".to_vec(), b"1".to_vec()),
        ]);
        let mut vars = before.clone();
        vars.unset(b"a.b");
        vars.put(b"1x".to_vec(), b"1".to_vec());
        let text = script(&before, &vars);
        assert_eq!(
            String::from_utf8_lossy(&text),
            "declare -gA _tehas_bad\n_tehas_bad=()\n_tehas_required=(TEHAS_REPO TEHAS_ALLOWED_LABELERS PI_ENSEMBLE_SUBAGENT_MODEL PI_ENSEMBLE_SUBAGENT_PROVIDER )\n_tehas_loaded=1\n"
        );
    }

    #[test]
    fn the_script_hands_the_shell_the_settings_an_instance_has_to_set() {
        let text = String::from_utf8_lossy(&script(&start(&[]), &start(&[]))).into_owned();
        let line = text
            .lines()
            .find(|l| l.starts_with("_tehas_required=("))
            .unwrap();
        let names: Vec<&str> = line
            .trim_start_matches("_tehas_required=(")
            .trim_end_matches(')')
            .split(' ')
            .filter(|n| !n.is_empty())
            .collect();
        assert_eq!(names, crate::settings::INSTANCE_SETTINGS, "{text}");
    }

    #[test]
    fn the_map_of_what_is_bad_is_quoted() {
        let mut vars = start(&[]);
        vars.set("TEHAS_REPO", "widget");
        let text = script(&start(&[]), &vars);
        let text = String::from_utf8_lossy(&text);
        assert!(
            text.contains("_tehas_bad=([TEHAS_REPO]='expected owner/name' )\n"),
            "{text}"
        );
    }

    /// Settings the example instance names whose rule lives with the program
    /// that reads them, not in the table.
    const RULED_ELSEWHERE: [&str; 4] = [
        // A default of this load: the sandbox image.
        "PI_ENSEMBLE_IMAGE",
        // pi-rukas reads it in the container.
        "PI_ENSEMBLE_REVIEW_THRESHOLD",
        // A pin of versions.env, read by core/src/rukas.rs.
        "PI_RUKAS_IMAGE_DIGEST",
        // A knob of a run, read before the load (ops/src/update/wait.rs).
        "TEHAS_UPDATE_LOCK_WAIT",
    ];

    /// The names the example instance's files set, commented out or not.
    fn example_names() -> BTreeSet<String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../instances/example");
        let mut names = BTreeSet::new();
        for file in ["instance.env", "optional.env"] {
            let text = std::fs::read_to_string(dir.join(file)).unwrap();
            for line in text.lines() {
                let line = line.strip_prefix('#').unwrap_or(line);
                let Some((name, _)) = line.split_once('=') else {
                    continue;
                };
                let shaped = name.starts_with(|c: char| c.is_ascii_uppercase())
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
                if shaped {
                    names.insert(name.to_string());
                }
            }
        }
        names
    }

    #[test]
    fn every_setting_the_example_names_has_a_rule() {
        let names = example_names();
        assert!(names.contains("TEHAS_REPO"), "{names:?}");
        let in_table = |n: &str| TABLE.iter().any(|s| s.name == n);
        let missing: Vec<&String> = names
            .iter()
            .filter(|name| {
                let role = ["PI_ENSEMBLE_MODEL_", "PI_ENSEMBLE_PROVIDER_"]
                    .iter()
                    .any(|p| name.strip_prefix(p).is_some_and(|r| ROLES.contains(&r)));
                let family = name.starts_with(crate::plugin::GRANTS)
                    || name.starts_with(rules::PLUGIN_ORIGINS);
                !(in_table(name) || role || family || RULED_ELSEWHERE.contains(&name.as_str()))
            })
            .collect();
        assert!(
            missing.is_empty(),
            "in instances/example with no row in settings/rules.rs: {missing:?}"
        );
        for name in RULED_ELSEWHERE {
            assert!(
                !in_table(name),
                "{name} has a row: take it out of RULED_ELSEWHERE"
            );
            assert!(
                names.contains(name),
                "{name} is no longer in instances/example"
            );
        }
    }

    const GONE: &[(&str, &str, &str)] =
        &[("TEHAS_GONE", "the gone feature left core in 2.0", REMOVED)];

    /// `ignored_names` returns nothing to refuse with, and the rest of the
    /// load passes a name no row rules.
    #[test]
    fn an_ignored_name_loads() {
        let mut vars = start(&[]);
        let mut host = Fake::with(&["TEHAS_GONE=on"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
    }

    #[test]
    fn the_attachment_kinds_that_left_core_load_with_a_warning() {
        let given = [
            "TEHAS_WORK_IMAGES=1",
            "TEHAS_WORK_DESCRIBE=1",
            "TEHAS_WORK_FILES=1",
            "TEHAS_WORK_ZIPS=1",
            "TEHAS_WORK_COMMENTS=1",
        ];
        let mut host = Fake::with(&given);
        let (vars, got) = run(&mut host);
        assert_eq!(got, Ok(()));
        assert_eq!(vars.text("TEHAS_WORK_IMAGES"), "1");
        assert_eq!(host.warned.len(), 4, "{:?}", host.warned);
        for name in &given[1..] {
            let name = name.split('=').next().unwrap();
            assert!(!vars.is_set(name), "{name}");
            assert!(
                host.warned
                    .iter()
                    .any(|w| w.starts_with(&format!("{name} is no longer read: {GIVEN}"))),
                "{name}: {:?}",
                host.warned
            );
        }
    }

    #[test]
    fn a_line_of_the_product_wiki_loads_warns_and_is_not_read() {
        let mut vars = start(&[]);
        let mut host = Fake::with(&["TEHAS_WIKI=on"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert_eq!(
            host.warned,
            ["TEHAS_WIKI is no longer read: the product wiki left core in 2.0 and returns as a plugin; remove it from the instance"]
        );
        assert!(!vars.is_set("TEHAS_WIKI"));
    }

    #[test]
    fn a_line_of_the_spec_pipe_loads_warns_and_is_not_read() {
        let mut vars = start(&[]);
        let mut host = Fake::with(&["TEHAS_SPEC_PIPE=on"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert_eq!(
            host.warned,
            ["TEHAS_SPEC_PIPE is no longer read: the spec mark, an issue's `Spec:` line, was dropped in 2.0; remove it from the instance"]
        );
        assert!(!vars.is_set("TEHAS_SPEC_PIPE"));
    }

    #[test]
    fn a_line_of_the_control_issue_loads_warns_and_is_not_read() {
        for value in ["1", "7", "0", "abc"] {
            let mut vars = start(&[]);
            let mut host = Fake::with(&[&format!("TEHAS_CONTROL_ISSUE={value}")]);
            assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()), "{value}");
            assert_eq!(
                host.warned,
                ["TEHAS_CONTROL_ISSUE is no longer read: pause is the host flag alone since 2.0 (tehas pause, tehas resume), and the pause label on that issue no longer pauses; keep the line until an update has finished without error (state/pause-carried exists), for its carry of a live pause reads it once, then remove it"],
                "{value}"
            );
            assert!(!vars.is_set("TEHAS_CONTROL_ISSUE"), "{value}");
        }
    }

    /// Any value loads: each is named in one line and leaves no setting.
    #[test]
    fn a_line_of_the_comment_approval_loads_warns_once_and_is_not_read() {
        for value in ["on", "off", "1", "0", "maybe", "'a b'", ""] {
            let mut vars = start(&[]);
            let mut host = Fake::with(&[&format!("TEHAS_COMMENT_APPROVAL={value}")]);
            assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()), "{value}");
            assert_eq!(
                host.warned,
                ["TEHAS_COMMENT_APPROVAL is no longer read: from 2.4 a comment approves no start: an account named in TEHAS_ALLOWED_LABELERS applies tehas:ready; remove it from the instance once an update has finished"],
                "{value}"
            );
            assert!(!vars.is_set("TEHAS_COMMENT_APPROVAL"), "{value}");
        }
    }

    /// The update is given the value of a name the load drops, with no warning;
    /// a file that gives none, or that no shell reads, gives none.
    #[test]
    fn a_dropped_name_is_given_to_the_update_before_the_load_drops_it() {
        let name = "TEHAS_COMMENT_APPROVAL";
        for (line, want) in [
            ("TEHAS_COMMENT_APPROVAL=on", Some("on")),
            ("TEHAS_COMMENT_APPROVAL=", None),
            ("TEHAS_DESIGN=pixel", None),
        ] {
            let mut host = Fake::with(&[line]);
            let got = given_by_instance(&mut start(&[]), &mut host, name);
            assert_eq!(got, Ok(want.map(str::to_string)), "{line}");
            assert!(host.warned.is_empty(), "{line}: {:?}", host.warned);
        }
        // The environment's own is swept, as at every load.
        let mut vars = start(&[(name, "on")]);
        let got = given_by_instance(&mut vars, &mut Fake::with(&[]), name);
        assert_eq!(got, Ok(None));
        let mut host = Fake::with(&["TEHAS_COMMENT_APPROVAL=on"]);
        host.ok = false;
        assert!(given_by_instance(&mut start(&[]), &mut host, name).is_err());
    }

    /// The danger the words hold off: a host that deletes the line before
    /// the update that writes the carry's marker carries no pause the label
    /// made, and cycles start again. The warning must tell the operator to
    /// keep it, not to drop it at once.
    #[test]
    fn the_control_issue_warning_tells_the_operator_to_keep_the_line_a_while() {
        let mut vars = start(&[]);
        let mut host = Fake::with(&["TEHAS_CONTROL_ISSUE=7"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        let line = host.warned.first().expect("the load warned once");
        assert!(
            line.contains("keep the line until an update has finished without error"),
            "{line}"
        );
        assert!(line.contains("then remove it"), "{line}");
        assert!(
            !line.contains("remove it from the instance"),
            "{line} still says to delete the line at once"
        );
    }

    #[test]
    fn a_line_of_the_host_panel_loads_warns_and_is_not_read() {
        for value in ["1", "on", "0", "9"] {
            let mut vars = start(&[]);
            let mut host = Fake::with(&[&format!("TEHAS_TOP={value}")]);
            assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()), "{value}");
            assert_eq!(
                host.warned,
                ["TEHAS_TOP is no longer read: the host panel left core in 2.0 and returns as a plugin; remove it from the instance"]
            );
            assert!(!vars.is_set("TEHAS_TOP"), "{value}");
        }
    }

    #[test]
    fn the_protolabs_lines_load_warn_each_once_and_are_not_read() {
        let lines = [
            "TEHAS_DOMAIN=example.org",
            "TEHAS_PROTOLAB_URL=https://lab.example",
            "TEHAS_PROTOLAB_ZIP_URL=on",
            "TEHAS_PROTOLAB_ZIP_HOSTS=files.example.org",
            "TEHAS_PROTOTYPE_FILE=on",
        ];
        let mut vars = start(&[]);
        let mut host = Fake::with(&lines);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        let names: Vec<&str> = lines[1..]
            .iter()
            .map(|l| l.split('=').next().unwrap())
            .collect();
        let warned: Vec<String> = names
            .iter()
            .map(|n| {
                format!("{n} is no longer read: the Protolab was removed in 2.0; remove it from the instance")
            })
            .collect();
        assert_eq!(host.warned, warned);
        for name in names {
            assert!(!vars.is_set(name), "{name}");
        }
    }

    #[test]
    fn a_pair_of_the_prototype_kind_loads_warns_once_and_is_dropped() {
        let warning = "TEHAS_ISSUE_TYPES maps prototype, which is no longer read: the Protolab was removed in 2.0; remove the pair from the instance";
        let mut vars = start(&[]);
        let mut host =
            Fake::with(&["TEHAS_ISSUE_TYPES=improvement=Improvement prototype=Prototype"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert_eq!(host.warned, [warning]);
        assert_eq!(vars.text("TEHAS_ISSUE_TYPES"), "improvement=Improvement");

        let mut vars = start(&[]);
        let mut host = Fake::with(&["TEHAS_ISSUE_TYPES=prototype=Prototype"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert_eq!(host.warned, [warning]);
        assert!(!vars.is_set("TEHAS_ISSUE_TYPES"));

        let mut vars = start(&[]);
        let mut host = Fake::with(&["TEHAS_ISSUE_TYPES=improvement=Improvement"]);
        assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()));
        assert!(host.warned.is_empty(), "{:?}", host.warned);
        assert_eq!(vars.text("TEHAS_ISSUE_TYPES"), "improvement=Improvement");
    }

    #[test]
    fn an_ignored_name_warns_once() {
        let mut vars = start(&[("TEHAS_GONE", "on")]);
        let mut host = Fake::new(&[]);
        ignored_names(&mut vars, &mut host, GONE);
        assert_eq!(
            host.warned,
            ["TEHAS_GONE is no longer read: the gone feature left core in 2.0; remove it from the instance"]
        );
        let mut quiet = start(&[]);
        let mut host = Fake::new(&[]);
        ignored_names(&mut quiet, &mut host, GONE);
        assert!(host.warned.is_empty(), "{:?}", host.warned);
    }

    #[test]
    fn an_ignored_name_is_not_read() {
        let mut vars = start(&[("TEHAS_GONE", "on")]);
        let mut host = Fake::new(&[]);
        ignored_names(&mut vars, &mut host, GONE);
        assert!(!vars.is_set("TEHAS_GONE"));
        assert!(!String::from_utf8_lossy(&script(&start(&[]), &vars)).contains("TEHAS_GONE"));
    }

    /// A 1.4.x instance that set the millwright's grant loads on 2.0: each
    /// line is said once and dropped.
    #[test]
    fn the_millwrights_grant_settings_load_warn_and_are_dropped() {
        for line in [
            "TEHAS_MILLWRIGHT_MAX_RETRIES=3",
            "TEHAS_MILLWRIGHT_FEED=on",
            "TEHAS_MILLWRIGHT_MAX_FEEDS=4",
        ] {
            let name = line.split('=').next().unwrap();
            let mut vars = start(&[]);
            let mut host = Fake::with(&[line]);
            assert_eq!(load(&mut vars, &mut host, "1000"), Ok(()), "{line}");
            assert!(!vars.is_set(name), "{line}");
            assert_eq!(
                host.warned,
                [format!("{name} is no longer read: the millwright's grant left in 2.0: a program starts work for a person only through tehas start; remove it from the instance")],
                "{line}"
            );
        }
    }

    #[test]
    fn names_in_reads_each_name_a_line_sets_once_in_order() {
        let text = b"# TEHAS_COMMENT=1\nTEHAS_REPO=a/b\n  export TEHAS_MCP=1\nnot a line\nTEHAS_REPO=c/d\n1BAD=x\n";
        assert_eq!(names_in(text), ["TEHAS_REPO", "TEHAS_MCP"]);
    }

    /// The names v1.4.0's rules table accepted (api/settings-1.4.0.txt).
    const V1_4_0: &str = include_str!("../../../../api/settings-1.4.0.txt");

    #[test]
    fn every_setting_v1_4_0_accepted_is_kept_or_dropped_with_a_warning_never_refused() {
        let rows: Vec<&str> = V1_4_0
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        let (mut instance, mut host, mut dropped) = (0, 0, Vec::new());
        for row in rows {
            let (name, table) = match row.strip_prefix("host ") {
                Some(name) => {
                    host += 1;
                    (name, HOST)
                }
                None => {
                    instance += 1;
                    (row, TABLE)
                }
            };
            if !table.iter().any(|s| s.name == name) {
                // A carry row is a third home: still read under the old name.
                let carried = crate::carry::carried(name).is_some();
                assert!(carried || ignored(name), "{name} not in any home");
                assert!(!carried || KEPT.contains(&name), "{name} unswept");
                dropped.extend((!carried).then_some(name));
            }
            assert!(!retired(name), "{name} loaded on v1.4.0 and is refused now");
            assert!(
                !renamed::rows().iter().any(|r| r.old == name),
                "{name} loaded on v1.4.0 and is a renamed row now"
            );
        }
        assert_eq!((instance, host), (101, 10));
        // What 2.x dropped of v1.4.0's is all of IGNORED: a name on it that
        // v1.4.0 never read would be a warning for a line no config holds.
        // The one name beside them came with 2.0 and is ignored from 2.4.
        let later = "TEHAS_COMMENT_APPROVAL";
        assert!(ignored(later) && !dropped.contains(&later));
        dropped.sort_unstable();
        let mut all: Vec<&str> = IGNORED.iter().map(|(n, _, _)| *n).collect();
        all.retain(|n| *n != later);
        all.sort_unstable();
        assert_eq!(dropped, all);
    }

    #[test]
    fn ignored_why_gives_the_tables_reason_and_nothing_for_another_name() {
        for (name, why, _) in IGNORED {
            assert_eq!(ignored_why(name), Some(*why));
        }
        assert_eq!(ignored_list().count(), IGNORED.len());
        assert_eq!(ignored_why("TEHAS_REPO"), None);
    }

    #[test]
    fn an_ignored_name_is_neither_a_setting_nor_kept_nor_retired() {
        for (name, why, removal) in IGNORED {
            assert!(!why.is_empty(), "{name} gives no reason");
            assert!(!removal.is_empty(), "{name} gives no removal word");
            assert!(
                !TABLE.iter().any(|s| s.name == *name),
                "{name} is ignored and in TABLE"
            );
            assert!(!KEPT.contains(name), "{name} is ignored and in KEPT");
            assert!(!RETIRED.contains(name), "{name} is ignored and retired");
            assert!(!RULED_ELSEWHERE.contains(name), "{name} is ignored");
        }
    }

    #[test]
    fn a_retired_name_is_neither_a_setting_nor_kept() {
        for name in RETIRED {
            assert!(
                !TABLE.iter().any(|s| s.name == name),
                "{name} is retired and in TABLE"
            );
            assert!(!KEPT.contains(&name), "{name} is retired and in KEPT");
            assert!(!RULED_ELSEWHERE.contains(&name), "{name} is retired");
        }
    }
}
