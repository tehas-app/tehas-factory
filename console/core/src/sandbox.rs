//! What a sandbox container is given, in one place so that a cycle, a planning
//! turn and a manual session cannot drift apart. AGENTS.md rule 4:
//! a change here is a security change, and test/fixtures/argv pins the result
//! word by word.
//!
//! A kind is a closed list and takes no free-form variable or mount. Not given
//! to any container, and not a setting: the Docker socket, SSH keys,
//! ~/.config/tehas, the product checkout, the rest of the host environment.
//! No container is given a GitHub token by name: its git signs from the two
//! files of the adapter directory ([`ADAPTER_DIR`]), and a container is given
//! only the model endpoints' tokens that models.json names, by name, never by
//! value. A container that pushes, or asks whether it can, is given a fresh
//! copy of the checkout ([`clone`]) that carries only the remote. Every
//! container is given the folder of its supervisor's socket read-only
//! ([`FORGE_DIR`]), with no token in it.
//!
//! Every list here is docker options, one word each.

use crate::git_call::{self, At};
use crate::home::{Home, TokenDir};
use crate::models::{self, ModelFile};
use crate::slice::{self, Load, Probe, Usable};
use std::env;
use std::fs;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Where a container has its own copy of the code index. A path inside the
/// container, not a setting. The host directory behind it belongs to one
/// container and goes with it.
pub const CACHE_DIR: &str = "/home/vscode/.tehas-cache";

/// Where a manual session has its cargo build output. A path off the image's
/// home would build into the container's layer, which the session throws away.
/// A cycle and a planning turn get no CARGO_TARGET_DIR: cargo builds in the
/// workspace, the read-write mount, so on the host's disk.
pub const TARGET_DIR: &str = "/home/vscode/.tehas-target";

// tehas setup asks the host's git for it too, and lib/adapter-app.sh gives a
// login shell's git the same key.
pub const HELPER_KEY: &str = "credential.https://github.com.helper";

// A cycle's own: `tehas work` gives these itself, or not at all, whatever the
// instance says. An instance's image directory would name a path no one mounted.
const CYCLE_LEAVES_OUT: [&str; 9] = [
    "PI_ENSEMBLE_EXTRA_IMAGE_DIRS",
    "PI_ENSEMBLE_HANDOFF_CHANNEL",
    "PI_ENSEMBLE_HANDOFF_TIMEOUT_MS",
    "PI_ENSEMBLE_CYCLE_DEADLINE",
    "PI_ENSEMBLE_CYCLE_BUDGET_MS",
    "PI_ENSEMBLE_VERIFY_CONCURRENCY",
    "PI_ENSEMBLE_SPAWN_TIMEOUT_MS",
    "PI_ENSEMBLE_LEAN_DIRECT_LAND",
    "PI_ENSEMBLE_LEAN_MERGE",
];

/// Lean may not merge. Every cycle starts with it, and only the instance's
/// `TEHAS_CYCLE_MERGE` with the repository's `"autoMerge": true` takes it away:
/// without it lean goes on to ask a model
/// whether the prose of AGENTS.md or CLAUDE.md gives leave to merge.
pub const NO_MERGE: &str = "PI_ENSEMBLE_LEAN_MERGE=never";

/// The instance's setting that lets its cycles merge.
pub const CYCLE_MERGE: &str = "TEHAS_CYCLE_MERGE";

/// The product's file that asks for it. Lean, the driver of every cycle, has its
/// checks from it too.
pub const WORK_FILE: &str = ".pi/work.json";

/// Whether the text of [`WORK_FILE`] asks that lean may merge: `"autoMerge":
/// true`. An empty text, no key and a text that does not read are all a no.
pub fn asks_for_merges(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .is_ok_and(|v| v["autoMerge"] == serde_json::Value::Bool(true))
}

/// The runner by its path in the image: the link to it on PATH does not find
/// its own source (pi-rukas v0.12.80).
pub const RUNNER: &str = "/opt/pi-rukas/bin/pi-rukas-headless";

/// The docker client, by the name every host has it under.
pub const DOCKER: &str = "docker";

/// The name of the container of the cycle of `issue`.
pub fn cycle_container(issue: u64) -> String {
    format!("tehas-work-{issue}")
}

/// The words that ask docker for the name of each container it has.
pub const LIST: [&str; 4] = ["ps", "-a", "--format", "{{.Names}}"];

/// How long docker may take to say which containers it has.
const LISTED: Duration = Duration::from_secs(10);

/// The names of the containers that docker has, at work or not. None where it does
/// not answer, which is not "none": a container may be at work in a workspace, so
/// a workspace goes only where docker says that its containers are gone.
pub fn containers(docker: &str) -> Option<Vec<String>> {
    containers_within(docker, LISTED, crate::call::GRACE)
}

/// [`containers`] for a caller with less time: `bound` for the answer, and `grace`
/// for a docker that has to be ended.
pub fn containers_within(docker: &str, bound: Duration, grace: Duration) -> Option<Vec<String>> {
    let said = asked(docker, &LIST.map(String::from), bound, grace);
    (said.ok() && !said.unread).then(|| said.out.lines().map(String::from).collect())
}

/// Docker asked for a container, or told to end one. No such client is given the host's
/// GH_TOKEN.
pub(crate) fn asked(
    docker: &str,
    words: &[String],
    bound: Duration,
    grace: Duration,
) -> crate::call::Ran {
    let mut cmd = Command::new(docker);
    cmd.args(words).env_remove("GH_TOKEN");
    crate::call::read_grace(cmd, bound, grace)
}

/// The name of the container of a planning turn of `issue`.
pub fn turn_container(issue: u64) -> String {
    format!("tehas-plan-{issue}")
}

/// The name of a container that works in the clone of a start of `issue`: the push check
/// and the install of the start that is the process `pid`.
pub fn helper_container(issue: u64, pid: u32) -> String {
    format!("tehas-prepare-{issue}-{pid}")
}

/// Whether `name` is a container of `issue`: of a cycle or a finish, each of which has
/// the workspace, or a helper of a start, which has its clone and its scratch. The whole
/// name counts: tehas-work-5 is not tehas-work-51.
pub fn is_container_of(name: &str, issue: u64) -> bool {
    let numbered = |of: &str| {
        let run = name
            .strip_prefix(of)
            .and_then(|n| n.strip_prefix(&format!("{issue}-")));
        run.is_some_and(|run| run.parse::<u32>().is_ok())
    };
    name == cycle_container(issue) || numbered("tehas-finish-") || numbered("tehas-prepare-")
}

/// The containers of `issue` that docker has, None as [`containers`] says it.
pub fn containers_of(docker: &str, issue: u64) -> Option<Vec<String>> {
    of(issue, containers(docker))
}

/// The most that [`containers_of_at_a_stop`] takes: `bound` and `grace`.
pub const LISTED_AT_A_STOP: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(1)];

/// [`containers_of`] for the end of a cycle that was stopped, which has seconds.
pub fn containers_of_at_a_stop(docker: &str, issue: u64) -> Option<Vec<String>> {
    let [bound, grace] = LISTED_AT_A_STOP;
    of(issue, containers_within(docker, bound, grace))
}

fn of(issue: u64, all: Option<Vec<String>>) -> Option<Vec<String>> {
    let mut all = all?;
    all.retain(|name| is_container_of(name, issue));
    Some(all)
}

/// The pull policy of every container of the sandbox image, right after `run`.
/// The image is built on the host, and its name is a Docker Hub name: an image
/// that is gone is a fault of the host, not a cue to pull a stranger's.
pub const NEVER_PULL: &str = "--pull=never";

/// The handoff allowance of a cycle, in seconds: the one budget its handoff has,
/// given to pi-rukas and kept clear of the stop by the deadline.
pub const HANDOFF_SECONDS: u64 = 480;

/// The containers that run an agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cycle,
    Turn,
    Session,
}

impl Kind {
    pub fn parse(word: &str) -> Option<Kind> {
        match word {
            "cycle" => Some(Kind::Cycle),
            "turn" => Some(Kind::Turn),
            "session" => Some(Kind::Session),
            _ => None,
        }
    }

    // The directory under $TEHAS_HOME of the app token a container reads. A
    // cycle gets its own token, narrowed to the product repository (#1814),
    // and a planning turn and a session get one of the same body in a
    // directory of their own. The app's own token goes to no container.
    fn app_dir(self) -> Option<&'static str> {
        match self {
            Kind::Turn | Kind::Session => Some(TokenDir::Session.relative()),
            Kind::Cycle => Some(TokenDir::Cycle.relative()),
        }
    }
}

/// Whose GitHub token a container acts with. `App`: its kind's, made from
/// the App, kept fresh by the host in the kind's token directory, which the
/// container is given read-only; no container is given a token by name.
/// `Caller`: for a session alone, the token its caller gave for the
/// login named (#3426), read only from that login's token directory, which
/// the factory names from the login itself. Never in the container's
/// environment and never on a command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    App,
    Caller(&'a str),
}

/// The most characters of a GitHub login.
const LOGIN_MAX: usize = 39;

/// Whether `login` may name a caller's token directory: a GitHub login as
/// tehas folds it, so one person has one directory.
pub fn caller_login_ok(login: &str) -> bool {
    !login.is_empty()
        && login.len() <= LOGIN_MAX
        && crate::settings::rules::is_login(login)
        && crate::accounts::folded(login) == login
}

/// The host directory of the token a container of `kind` reads, under
/// `home`: the one folder mounted at the adapter directory. Err is the line
/// for standard error.
fn token_source(kind: Kind, home: &str, token: Token) -> Result<Option<String>, String> {
    match token {
        Token::App => Ok(kind.app_dir().map(|dir| format!("{home}/{dir}"))),
        Token::Caller(_) if kind != Kind::Session => {
            Err("tehas: only a session is given a caller's token".to_string())
        }
        Token::Caller(login) if !caller_login_ok(login) => Err(format!(
            "tehas: not a login a token directory is named for: {login}"
        )),
        Token::Caller(login) => Ok(Some(
            Home::of_text(home)
                .login_token_dir(login)
                .display()
                .to_string(),
        )),
    }
}

/// Where a cycle's container has its issue relay, read and written by both
/// sides: host/sandbox/tehas-ask asks there and the host answers.
pub const RELAY_DIR: &str = "/run/tehas/relay";

/// Where a container has the folder of forge.sock, read-only: the
/// supervisor of its cycle, turn or session binds the socket there on the
/// host, and the container asks port methods through it. No token is mounted with it: the supervisor
/// keeps its tokens in its own memory and lends each call its own.
pub const FORGE_DIR: &str = "/run/tehas/forge";

/// The name of the supervisor's socket in [`FORGE_DIR`] and in its folder on
/// the host, `<state>/forge`.
pub const FORGE_SOCKET: &str = "forge.sock";

/// Where the image names the release its tehas-forge is of, in the words of
/// `docs/version.txt` on the host that built it (host/sandbox/build.sh).
pub const FORGE_RELEASE: &str = "/opt/tehas/forge/version.txt";

/// The switch `gh` leads to in an image that has both the kit's `gh` and
/// tehas-forge (host/sandbox/forge-switch): `TEHAS_GH=forge` runs tehas-forge,
/// any other word or none the kit's ([`gh_options`]). An alpha of 2.3 had one
/// at another path that passed no line on to the kit's `gh`: it is none.
pub const GH_SWITCH: &str = "/opt/tehas/forge/cli-switch";

/// Where a container has the two files of its origin's credential, the
/// secret and the name git sends with it, kept fresh by the host and read
/// by host/sandbox/tehas-git-credential and by the gh of the plugin's kit.
/// The one place a token is mounted at. The image's own age is asked first:
/// a start of a cycle, a planning turn or a dev session refuses an image that
/// carries no [`CREDENTIAL_HELPER`] with 78 and the name of the command that
/// builds the image, so a folder of today is never mounted into a git that
/// cannot read it (tehas-app/tehas-factory#5087).
pub const ADAPTER_DIR: &str = "/run/tehas/adapter";

/// The credential helper of a container's git, at its installed place in
/// the image. git runs it with the one origin of the vetted entry and the
/// verb; it answers from the two files of [`ADAPTER_DIR`] and nothing
/// else. The token of the host travels to no container: no kind of
/// container is given `GH_TOKEN`.
pub const CREDENTIAL_HELPER: &str = "/usr/local/bin/tehas-git-credential";

/// The release's own pin and default entries, compiled in: install.sh
/// installs no api/, so a host has no copy of them to read.
const ADAPTER_PIN: &str = include_str!("../../../api/adapter/component.pin");
const DEFAULT_ENTRIES: &[u8] = include_bytes!("../../../api/plugins-default");

/// The one origin a container's git may ask credentials for: the
/// `git_root` of the release's default adapter entry, its trailing slash
/// removed, as the helper of [`CREDENTIAL_HELPER`] takes it. The light
/// read: the pin through [`crate::features::AdapterPin::parse`], the
/// default entries through [`crate::plugin::vetted::parse_defaults`], and
/// the entry through [`crate::plugin::vetted::default_adapter`]. A pin
/// that does not read, entries that do not take, and an entry that names
/// no git root each hold the start of the cycle with the cause named:
/// git never runs with no origin. The helper line of a container reads it
/// through [`GitConfig::of`], and the helper of the host's own git
/// (`tehasbot git-credential`) answers for it alone.
pub fn adapter_origin() -> Result<String, String> {
    origin_of(ADAPTER_PIN, DEFAULT_ENTRIES)
}

/// The settle time of the release's adapter in seconds
/// (`adapter.settle_seconds` of its manifest, as its vetted entry carries
/// it): how long after the end of its call a write whose answer was lost
/// may still land or stay out of the site's reads. An entry that names
/// none, and one that does not read, give the longest: a write that waits
/// too long is late, one that waits too short is made twice.
pub fn settle_seconds() -> u64 {
    settle_seconds_of(ADAPTER_PIN, DEFAULT_ENTRIES)
}

fn settle_seconds_of(pin: &str, defaults: &[u8]) -> u64 {
    let entry = || {
        let pinned = crate::features::AdapterPin::parse(pin).ok()?;
        let read = crate::plugin::vetted::parse_defaults(defaults).ok()?;
        let one = crate::plugin::vetted::default_adapter(&read, &pinned).ok()?;
        one.entry.settle_seconds
    };
    entry().unwrap_or(tehas_plugin_manifest::shapes::SETTLE_SECONDS_MOST)
}

/// [`adapter_origin`] over given pin text and entries: the one reading,
/// asked of whatever bytes a law puts under it.
fn origin_of(pin: &str, defaults: &[u8]) -> Result<String, String> {
    let pinned = crate::features::AdapterPin::parse(pin)
        .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read = crate::plugin::vetted::parse_defaults(defaults)
        .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    let one = crate::plugin::vetted::default_adapter(&read, &pinned)
        .map_err(|why| format!("the release's adapter entry is held: {why}"))?;
    one.entry
        .git_root
        .as_deref()
        .map(|r| r.trim_end_matches('/').to_string())
        .filter(|r| !r.is_empty())
        .ok_or_else(|| {
            format!(
                "the default adapter entry of {} names no git root",
                one.plugin
            )
        })
}

/// The variable that holds the cycle's narrowed token between the host's
/// own commands: `tehas work` sets it to the app's narrowed cycle token
/// (#1814), and the fetch of an attachment takes it as the session's
/// token (#4986). It names no container: no container is given a GitHub
/// token by name; its git signs from the two files of [`ADAPTER_DIR`].
pub const CYCLE_TOKEN: &str = "GH_CYCLE_TOKEN";

/// The record of a sandbox that cannot push: `<home>/state/push-fault.json`,
/// one host fact with no issue in its name. The cycle supervisor writes it when
/// its push check is refused, the poll starts no cycle and no refresh while it
/// stands, the push probe takes it off or writes it fresh, and `tehasbot health`
/// reads it.
/// Every reader and writer of the file names it here.
pub const PUSH_FAULT: &str = crate::home::State::PushFault.relative();

/// The name of the push probe's container, and of the unit the poll runs it
/// in: one probe at a time, and a killed one leaves nothing without a name.
pub const PUSH_PROBE: &str = "tehas-push-probe";

/// A line of git's with the host's secrets replaced.
pub fn mask_line(line: &str) -> String {
    crate::mask::mask(line)
}

/// The record of a push fault: when it was found, the bot whose token was
/// tried, and why ([`push_refused`]).
pub fn push_fault_record(line: &str, at: i64, login: &str) -> String {
    serde_json::json!({
        "at": crate::time::iso(at),
        "login": login,
        "line": mask_line(line),
    })
    .to_string()
}

/// The push fault put on record, or taken off it with an empty line.
pub fn write_push_fault(home: &std::path::Path, line: &str, at: i64, login: &str) {
    let path = home.join(PUSH_FAULT);
    if line.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let doc = push_fault_record(line, at, login);
    let dir = path.parent().unwrap_or(home);
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    // The one name, so a leftover of a run killed mid-write cannot block the
    // next, and a reader never sees half of the record.
    let _ = crate::file::write_atomic(
        &path,
        format!("{doc}\n").as_bytes(),
        0o600,
        &crate::file::Temp::Predictable,
    );
}

/// What asking the sandbox whether it can push came to.
///
/// `ok` is the answer: the check ran and the push was accepted. `line` is why it was not,
/// in our own words ([`push_refused`]), empty when the check passed. `ran`
/// says whether the sandbox was asked at all: a host that could not write the
/// log, could not start `timeout`, or could not start the container it was
/// given learned nothing of the sandbox, and Part 1's rule says a check that
/// never ran records no fault, so the caller does not renew the hold on it.
#[derive(Debug)]
pub struct ProbeOutcome {
    pub ran: bool,
    pub ok: bool,
    pub line: String,
}

/// The one-line answer of a probe the host could not run at all, in the words
/// of the host rather than git's.
const COULD_NOT_RUN: &str = "the sandbox could not be asked whether it can push";

/// `timeout`'s own 127: it could not exec what it was given. A docker client
/// missing from the host's PATH answers with it before a container starts.
const NOT_EXECUTABLE: i32 = 127;

/// Whether the first words of a probe's log, or its exit code, are the host's
/// own rather than git's. `docker run` ends 125 when it could not start the
/// container, `timeout` 126 or 127 when it could not run the client. A missing
/// client, image or daemon is no push that git refused. A client that does not reach
/// its daemon ends 1, as a program in the container may, and says one of [`NO_DAEMON`].
/// A cycle's own check and the poll's probe both follow it.
pub fn host_words(line: &str, rc: i32) -> bool {
    matches!(rc, 125 | 126 | NOT_EXECUTABLE)
        || line.starts_with("timeout:")
        || line.starts_with("docker:")
        || line.starts_with("Unable to find image")
        || line.contains("Cannot connect to the Docker daemon")
        || NO_DAEMON.iter().any(|said| line.starts_with(said))
}

/// How docker's client of release 29 begins its line where the daemon's socket is not
/// there, and where this account may not open it. For a socket that nobody serves it still
/// says "Cannot connect to the Docker daemon".
const NO_DAEMON: [&str; 2] = [
    "failed to connect to the docker API at ",
    "permission denied while trying to connect to the docker API at ",
];

fn first_line(text: &str) -> &str {
    let mut lines = text.lines();
    lines.find(|l| !l.trim().is_empty()).unwrap_or_default()
}

/// The first line of what a call said, where it is the host's own ([`host_words`]) and not
/// git's: it decides as it came, and is given from the text that was masked whole.
pub fn host_refused(text: &[u8], rc: i32) -> Option<String> {
    let text = String::from_utf8_lossy(text);
    host_words(first_line(&text), rc).then(|| first_line(&crate::text::masked(&text)).to_string())
}

/// Why a push check that ran was refused, by the log it left: `state/push-fault.json` has
/// it, and the health page shows it to everybody who reaches the page. git spoke there,
/// signed in and over the network, and can be stopped in the middle of a word, so nothing
/// of its text is given: our own words alone ([`crate::broken_off`]).
pub fn push_refused(text: &[u8], rc: i32, bound: std::time::Duration) -> String {
    if matches!(rc, 124 | 137) {
        format!("the push check did not end within {}s", bound.as_secs())
    } else if text.trim_ascii().is_empty() {
        format!("the push check ended with exit {rc} and said nothing")
    } else {
        crate::broken_off::told(text)
    }
}

/// Ask the sandbox whether it can push, outside a cycle: `words` is the whole
/// command, [`push_check`]'s on a host, and the bound `timeout -k` gives the
/// cycle's own check. The docker client carries no GH_TOKEN: the check signs
/// from the two files of [`ADAPTER_DIR`], not from a variable. What it prints
/// goes to `log`, and [`push_refused`] says what is kept of it.
pub fn probe_push(
    words: &[String],
    bound: std::time::Duration,
    log: &std::path::Path,
) -> ProbeOutcome {
    let opened = std::fs::File::create(log).and_then(|f| Ok((f.try_clone()?, f)));
    let Ok((err, out)) = opened else {
        return ProbeOutcome {
            ran: false,
            ok: false,
            line: COULD_NOT_RUN.to_string(),
        };
    };
    let mut cmd = Command::new("timeout");
    // Each word its own argument, so a wait of 0 ("no bound") is timeout's own
    // no bound and not one long word its parser refuses.
    cmd.arg("-k");
    cmd.arg("10");
    cmd.arg(bound.as_secs().to_string());
    for w in words {
        cmd.arg(w);
    }
    cmd.stdin(Stdio::null());
    cmd.stdout(out);
    cmd.stderr(err);
    // The client of a check that signs from the adapter directory carries no
    // token of the host, under any name git or gh would read.
    cmd.env_remove("GH_TOKEN");
    // A child the host could not even start is no answer of the sandbox: it
    // records no fault, so the status is read here rather than folded into the
    // exit code of a check that ran.
    let rc = match cmd.status() {
        Ok(s) => s.code().unwrap_or(NOT_EXECUTABLE),
        Err(_) => {
            return ProbeOutcome {
                ran: false,
                ok: false,
                line: COULD_NOT_RUN.to_string(),
            }
        }
    };
    if rc == 0 {
        return ProbeOutcome {
            ran: true,
            ok: true,
            line: String::new(),
        };
    }
    let text = std::fs::read(log).unwrap_or_default();
    if let Some(line) = host_refused(&text, rc) {
        // The host could not ask: the words are `timeout`'s or docker's, not
        // git's, and Part 1's rule leaves a check that never ran without a
        // fault. The caller re-owes the probe instead of holding for another
        // wait on a fault of its own making.
        return ProbeOutcome {
            ran: false,
            ok: false,
            line,
        };
    }
    ProbeOutcome {
        ran: true,
        ok: false,
        line: push_refused(&text, rc, bound),
    }
}

fn pair(flag: &str, words: Vec<String>) -> Vec<String> {
    words
        .into_iter()
        .flat_map(|w| [flag.to_string(), w])
        .collect()
}

/// Whose name a container's git carries, and the tree it works in.
pub struct Identity<'a> {
    pub tree: &'a str,
    pub name: &'a str,
    pub email: &'a str,
}

/// The git configuration of a container as environment-level config: the pair
/// of each key, and `GIT_CONFIG_COUNT`, which says how many there are. Counting
/// them in one place is the point: git reads no `GIT_CONFIG_KEY_<i>` at or
/// above the count it is given, so a guard key added without the count would be
/// dropped and nothing would say so: the read-only guard of #608 would simply
/// not apply, and silently (#2247).
///
/// git takes the pairs as `GIT_CONFIG_KEY_<i>` and `GIT_CONFIG_VALUE_<i>`. A
/// pair is added only through [`GitConfig::add`], which gives it the index after
/// the last one, and [`GitConfig::count`] is how many are held: no index and no
/// count is a number typed beside a key, so a key cannot be added where the
/// count does not reach it. A test of what this keeps is
/// `the_count_is_the_number_of_keys_and_values`, below the tests of
/// [`env_options`].
#[derive(Default)]
pub struct GitConfig {
    pairs: Vec<(String, String)>,
}

impl GitConfig {
    /// The git configuration of a container: the pair of each key it is given.
    /// The four every container has: the credential helper of the image's taken
    /// away, then the installed helper of this line, asked with the one origin
    /// of the vetted entry, which answers from the two files of the adapter
    /// directory ([`ADAPTER_DIR`], [`CREDENTIAL_HELPER`], [`adapter_origin`]),
    /// and the identity of <who>. On a read-only instance (#608) the two keys
    /// that keep its pushes inside the workspace follow them, at the indexes
    /// the four leave. Err names why no container may start: git never runs
    /// with no origin.
    pub fn of(who: &Identity, read_only: bool) -> Result<Self, String> {
        let helper = format!("{CREDENTIAL_HELPER} {}", adapter_origin()?);
        Ok(of_with(who, read_only, &helper))
    }

    /// The pair of one key, at the index after the last one held.
    fn add(&mut self, key: &str, value: &str) {
        self.pairs.push((key.to_string(), value.to_string()));
    }

    /// How many keys git is told it has: the count it is given, and the number
    /// of pairs below it.
    pub fn count(&self) -> usize {
        self.pairs.len()
    }

    /// The key of index <n>, or none when the count does not reach it.
    pub fn key(&self, n: usize) -> Option<&str> {
        self.pairs.get(n).map(|(k, _)| k.as_str())
    }

    /// The value of index <n>, or none when the count does not reach it.
    pub fn value(&self, n: usize) -> Option<&str> {
        self.pairs.get(n).map(|(_, v)| v.as_str())
    }
}

/// [`GitConfig::of`] with the helper line given, so a law puts a word
/// under the helper key without leaning on the release's own bytes.
fn of_with(who: &Identity, read_only: bool, helper: &str) -> GitConfig {
    let mut c = GitConfig::default();
    c.add(HELPER_KEY, "");
    c.add(HELPER_KEY, helper);
    c.add("user.name", who.name);
    c.add("user.email", who.email);
    if read_only {
        // A push to origin lands in the workspace's own repository, which is
        // where the cycle's branch stays, and a push that names a URL of
        // github.com fails before it leaves the container.
        c.add("remote.origin.pushurl", who.tree);
        c.add(
            &format!("url.{NO_PUSH}.pushInsteadOf"),
            "https://github.com/",
        );
    }
    c
}

/// The words of one config: the count, then the key and value of every index
/// below it, in the order they were added. The count goes first, as the argv
/// goldens and the shell tests of the docker line read it.
fn git_config_words(c: &GitConfig) -> Vec<String> {
    let mut v = vec![format!("GIT_CONFIG_COUNT={}", c.count())];
    for (i, (k, val)) in c.pairs.iter().enumerate() {
        v.push(format!("GIT_CONFIG_KEY_{i}={k}"));
        v.push(format!("GIT_CONFIG_VALUE_{i}={val}"));
    }
    v
}

/// The -e options. The same variables as the pi-rukas wrapper sets, without the
/// host's whole environment: the PI_ENSEMBLE_* settings in `ensemble`, git's
/// configuration, and in `tokens` the model endpoints' tokens by name: Pi reads
/// "$TEHAS_MODEL_KEY_<NAME>" from its environment. No GitHub token by name: the
/// name of the variable that carried one stands in no kind's list; a
/// container's git signs from the two files of [`ADAPTER_DIR`].
///
/// git inside the sandbox has no configuration of its own: no credential helper
/// and no identity. Without the helper the driver commits but cannot push, and
/// a cycle parks after all the work is done. git is handed the installed
/// helper of [`CREDENTIAL_HELPER`], asked with the one origin of the vetted
/// entry, and an identity, as environment-level config: it outranks any file,
/// reaches every agent process, and writes nothing into the tree. Err names
/// why the start is held: git never runs with no origin.
pub fn env_options(
    kind: Kind,
    who: &Identity,
    ensemble: &[String],
    tokens: &[String],
) -> Result<Vec<String>, String> {
    let read_only = crate::read_only::on();
    env_options_of(kind, who, ensemble, tokens, read_only)
}

/// [`env_options`] with the host's read-only setting given, not read: the
/// tests ask for each mode without changing the process's environment, which
/// a test running beside them would read (#2311).
fn env_options_of(
    kind: Kind,
    who: &Identity,
    ensemble: &[String],
    tokens: &[String],
    read_only: bool,
) -> Result<Vec<String>, String> {
    let mut vars = Vec::new();
    vars.extend([
        "PI_ENSEMBLE_SANDBOX_MODE=1".to_string(),
        format!("PI_ENSEMBLE_WORKSPACE_ROOT={}", who.tree),
        format!("CBM_CACHE_DIR={CACHE_DIR}"),
    ]);
    vars.extend(git_config_words(&GitConfig::of(who, read_only)?));
    vars.push("GIT_TERMINAL_PROMPT=0".to_string());
    if read_only {
        // The setting itself: the gh of the plugin's kit refuses every call
        // that may write when its container is told it runs on a read-only
        // instance.
        vars.push(format!("{}=1", crate::read_only::NAME));
    }
    vars.extend_from_slice(ensemble);
    vars.extend_from_slice(tokens);
    if kind == Kind::Session {
        vars.push(format!("CARGO_TARGET_DIR={TARGET_DIR}"));
    }
    Ok(pair("-e", vars))
}

/// Which program a container's `gh` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gh {
    /// The one of the plugin's kit.
    Kit,
    /// tehas-forge.
    Forge,
}

/// The variable of [`GH_SWITCH`] for a container of `kind`, beside its
/// [`env_options`]: a cycle's and a planning turn's where `gh` is tehas-forge.
/// A dev session keeps the kit's.
pub fn gh_options(kind: Kind, gh: Gh) -> Vec<String> {
    match (kind, gh) {
        (Kind::Cycle | Kind::Turn, Gh::Forge) => pair("-e", vec!["TEHAS_GH=forge".to_string()]),
        (Kind::Session, _) | (_, Gh::Kit) => Vec::new(),
    }
}

/// Where a push to a URL of github.com goes on a read-only instance: nowhere a
/// push can land, so it fails before it leaves the container.
const NO_PUSH: &str = "file:///nonexistent/tehas-read-only/";

/// The PI_ENSEMBLE_* the host has set, in the order of its environment. Not the
/// settings of pi-rukas's own docker wrapper, which no container runs: the
/// image, the aliases (given as --add-host) and the socket and SSH switches.
/// The runner does not list them as inputs. A
/// session's image directory is its own command's to give, and an instance's
/// would name a path the container does not have.
pub fn ensemble(kind: Kind) -> Vec<String> {
    let names = env::vars_os().filter_map(|(name, _)| name.into_string().ok());
    names
        .filter(|name| name.starts_with("PI_ENSEMBLE_"))
        .filter(|name| {
            !matches!(
                name.as_str(),
                "PI_ENSEMBLE_IMAGE"
                    | "PI_ENSEMBLE_HOST_ALIASES"
                    | "PI_ENSEMBLE_NO_DOCKER_SOCKET"
                    | "PI_ENSEMBLE_NO_SSH"
            )
        })
        .filter(|name| kind != Kind::Session || name != "PI_ENSEMBLE_EXTRA_IMAGE_DIRS")
        .filter(|name| kind != Kind::Cycle || !CYCLE_LEAVES_OUT.contains(&name.as_str()))
        .collect()
}

/// The -e options only a cycle has. pi-rukas posts no handoff comment itself:
/// tehasbot cycle posts the one comment and labels the issue. `verify` is how
/// many gate runs it makes at once, `child_seconds` one child's bound and
/// `deadline` the time after which no step starts, in milliseconds since the
/// epoch, when there is room for one. Without the direct landing lean leaves
/// every pull request a draft; with it a certified one is ready. [`NO_MERGE`]
/// stays until the workspace is there to read the repository's `autoMerge` from,
/// and after it where the instance does not allow a merge.
pub fn cycle_variables(verify: &str, child_seconds: u64, deadline: Option<i64>) -> Vec<String> {
    let mut vars = vec![
        "PI_ENSEMBLE_HANDOFF_CHANNEL=host".to_string(),
        format!("PI_ENSEMBLE_HANDOFF_TIMEOUT_MS={}", HANDOFF_SECONDS * 1000),
        format!("PI_ENSEMBLE_VERIFY_CONCURRENCY={verify}"),
        format!("PI_ENSEMBLE_SPAWN_TIMEOUT_MS={}", child_seconds * 1000),
        "PI_ENSEMBLE_LEAN_DIRECT_LAND=1".to_string(),
        NO_MERGE.to_string(),
    ];
    vars.extend(deadline.map(|d| format!("PI_ENSEMBLE_CYCLE_DEADLINE={d}")));
    pair("-e", vars)
}

/// The container that asks whether the sandbox can push, before a cycle spends
/// an hour of model time: a dry run needs the same credentials a real push does
/// and creates nothing. It is outside the slice: a container of a few seconds.
/// `network` is the cycle's [`network`], so it reaches only what the cycle can.
/// `at` names the check's own three folders ( [`CheckMounts`] ): the workspace
/// at the path its container has and its place on the host, and the cycle's
/// credential folder, mounted read-only at [`ADAPTER_DIR`] beside the
/// workspace mount: the git of this check signs from the two files there as a
/// cycle's does.
pub fn push_check(
    security: &[String],
    user: &str,
    env: &[String],
    network: &[String],
    at: &CheckMounts,
    image: &str,
) -> Vec<String> {
    let mut w = short_run(security, user);
    w.extend_from_slice(env);
    w.extend_from_slice(network);
    w.extend(words(&[
        "-w",
        at.tree,
        "-v",
        &format!("{}:{}", at.host, at.tree),
    ]));
    w.extend(words(&[
        "-v",
        &format!("{}:{ADAPTER_DIR}:ro", at.credentials),
    ]));
    w.extend(words(&["--entrypoint", "git", image]));
    w.extend(words(&["push", "--dry-run", "origin"]));
    w.push("HEAD:refs/heads/tehas-preflight".to_string());
    w
}

/// The folders the push check is given: the workspace at the path its
/// container has (`tree`) and its place on the host (`host`), and the host's
/// folder of the cycle's two credential files, the name and the token
/// (`credentials`).
pub struct CheckMounts<'a> {
    pub tree: &'a str,
    pub host: &'a str,
    pub credentials: &'a str,
}

/// The container that installs the product's dependencies in a cycle's
/// workspace before the cycle starts: <script> is [`crate::install::script`].
/// It has the cycle's limits and the workspace at the cycle's path, and none of
/// the cycle's variables: an install runs code no one reviewed. `held` is the
/// cycle's limits and then its security options; `network` is the cycle's
/// [`network`], so it reaches only what the cycle can.
pub fn install_run(
    held: &[String],
    user: &str,
    network: &[String],
    tree: &str,
    host: &str,
    image: &str,
    script: &str,
) -> Vec<String> {
    let mut w = short_run(held, user);
    w.extend_from_slice(network);
    w.extend(words(&["-w", tree, "-v", &format!("{host}:{tree}")]));
    w.extend(words(&["--entrypoint", "bash", image]));
    w.extend(words(&["-c", script]));
    w
}

/// The memory of the container in which a finish has a kept workspace read, in MiB.
pub const READER_MIB: u64 = 1024;

/// The container in which a finish has a kept workspace read.
pub struct SendRun<'a> {
    /// Its name, by which it is ended ([`crate::finish_folder::container`]).
    pub name: &'a str,
    pub user: &'a str,
    /// The workspace's place on the host, and in the container.
    pub workspace: &'a str,
    pub image: &'a str,
    /// How many seconds it has.
    pub seconds: u64,
}

/// The container that sends a finish the commits of a kept workspace: `git` is
/// the words of git's sending side, which talks on its standard input and
/// output. A cycle wrote that workspace, so the container has it alone, to read
/// and at its own path, with no network, no capability and nothing to write to.
/// The whole workspace is mounted and not its `.git`, since docker follows a
/// link in the source of a mount. No log is kept: the output is a pack. It ends by
/// itself when its time is over, also when nobody is left who would end it. git
/// says its words there in the language that a finish reads.
pub fn send_run(c: &SendRun, git: &[&str]) -> Vec<String> {
    let mut held = words(&["-i", "--name", c.name, "--network", "none", "--read-only"]);
    held.extend(words(&["--cap-drop", "ALL"]));
    held.extend(words(&["--security-opt", "no-new-privileges:true"]));
    held.extend(words(&["--pids-limit", "64", "--memory"]));
    // The same again, for docker else gives as much swap on top.
    let most = format!("{READER_MIB}m");
    held.extend([most.clone(), "--memory-swap".to_string(), most]);
    held.extend(words(&["--log-driver", "none"]));
    let mut w = short_run(&held, c.user);
    w.extend(words(&["-e", "GIT_NO_LAZY_FETCH=1", "-e", "LC_ALL=C"]));
    w.extend(words(&["-v", &format!("{0}:{0}:ro", c.workspace)]));
    w.extend(words(&["--entrypoint", "timeout", c.image, "-k", "10"]));
    w.extend(words(&[&c.seconds.to_string(), "git"]));
    w.extend(words(git));
    w
}

/// What a cycle's container is started from, beside its image.
pub struct CycleRun<'a> {
    pub name: &'a str,
    pub limits: &'a [String],
    pub security: &'a [String],
    pub user: &'a str,
    pub cid_file: &'a str,
    pub tree: &'a str,
    pub mounts: &'a [String],
    /// The issue's images, read-only, and the variable that names them.
    pub images: &'a [String],
    pub env: &'a [String],
    pub hosts: &'a [String],
    pub image: &'a str,
    /// The runner's verb: `work-lean`, the verb of the one driver.
    pub verb: &'a str,
    pub issue: u64,
    pub flags: &'a [String],
}

/// The whole command of a cycle's container. It has an init: Pi collects only
/// its own children, and a process that outlives its parent would count against
/// the pids limit until the container ends.
pub fn cycle_run(c: &CycleRun) -> Vec<String> {
    let mut w = words(&[
        "docker", "run", NEVER_PULL, "--rm", "--init", "--name", c.name,
    ]);
    w.extend_from_slice(c.limits);
    w.extend_from_slice(c.security);
    w.extend(words(&[
        "--user",
        c.user,
        "--cidfile",
        c.cid_file,
        "-w",
        c.tree,
    ]));
    w.extend_from_slice(c.mounts);
    w.extend_from_slice(c.images);
    w.extend_from_slice(c.env);
    w.extend_from_slice(c.hosts);
    w.extend(words(&[c.image, RUNNER, c.verb, &c.issue.to_string()]));
    w.extend_from_slice(c.flags);
    w
}

/// What the one run of the coding agent that resolves a conflict is started
/// from.
pub struct ResolveRun<'a> {
    pub name: &'a str,
    pub cid_file: &'a str,
    pub limits: &'a [String],
    pub security: &'a [String],
    pub user: &'a str,
    pub network: &'a [String],
    /// The path of the merge in the container, and the directory it is.
    pub tree: &'a str,
    pub host: &'a str,
    /// The files that conflict, the only ones the run can write.
    pub files: &'a [String],
    /// The run's own models.json and settings.json, written anew
    /// ([`crate::models::plain`]), never the host's.
    pub models: &'a str,
    pub settings: &'a str,
    pub image: &'a str,
    pub provider: &'a str,
    pub model: &'a str,
    pub brief: &'a str,
}

/// The proxy variables docker's client can bring into a container, each in
/// lower case too.
const PROXIES: [&str; 5] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "FTP_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
];

/// The container that resolves a conflict. It is given the text of a merge and
/// no git, no token and no shell. Not the model's key either: the agent's read
/// tool is Pi's own process, so it reads every variable and every file Pi does.
/// The text of a merge can ask it to write what it read into a file: the tree is mounted read only and each
/// file that conflicts is mounted over it, so the kernel refuses a write to any
/// other, whatever the agent was told by the text it read. Project files that
/// would instruct the agent are left unread: one side of them is the request's.
pub fn resolve_run(c: &ResolveRun) -> Vec<String> {
    let pi = "/home/vscode/.pi/agent";
    let mut w = words(&[
        "docker", "run", NEVER_PULL, "--rm", "--init", "--name", c.name,
    ]);
    w.extend(words(&["--cidfile", c.cid_file]));
    w.extend_from_slice(c.limits);
    w.extend_from_slice(c.security);
    w.extend(words(&["--user", c.user, "-e", "HOME=/home/vscode"]));
    // Docker's client gives every container the proxies of its own settings,
    // an account in their addresses too, but for a name that is given here.
    // The network's own come after these and stand.
    let empty = PROXIES
        .iter()
        .flat_map(|n| [n.to_string(), n.to_lowercase()]);
    w.extend(pair("-e", empty.map(|n| format!("{n}=")).collect()));
    w.extend_from_slice(c.network);
    let bind = |file: &str, only: &str| {
        let (src, dst) = (format!("{}{file}", c.host), format!("{}{file}", c.tree));
        format!("type=bind,src={src},dst={dst}{only}")
    };
    let mut mounts = vec![bind("", ",readonly")];
    mounts.extend(c.files.iter().map(|f| bind(&format!("/{f}"), "")));
    w.extend(words(&["-w", c.tree]));
    w.extend(pair("--mount", mounts));
    w.extend(pair(
        "-v",
        vec![
            format!("{}:{pi}/models.json:ro", c.models),
            format!("{}:{pi}/settings.json:ro", c.settings),
        ],
    ));
    w.extend(words(&["--entrypoint", "pi", c.image]));
    w.extend(words(&[
        "--print",
        "--no-session",
        "--no-extensions",
        "--no-mcp",
        "--no-skills",
        "--no-prompt-templates",
        "--no-themes",
        "--no-context-files",
        "--no-approve",
        "--offline",
        "--tools",
        "read,edit,grep,find,ls",
    ]));
    if !c.provider.is_empty() {
        w.extend(words(&["--provider", c.provider]));
    }
    w.extend(words(&["--model", c.model, "--", c.brief]));
    w
}

/// The check of what an image supports.
pub fn capabilities(image: &str) -> Vec<String> {
    words(&[
        "docker",
        "run",
        NEVER_PULL,
        "--rm",
        "--init",
        image,
        RUNNER,
        "--capabilities",
    ])
}

/// The words that ask an image whether it carries the program at `path`: no mounts and
/// no variables, one file answering for itself. Its no is the status 3, which docker never
/// gives: 1 is also how docker ends when it does not reach its daemon, and what it says
/// then changes with its release.
fn program_present(image: &str, path: &str) -> Vec<String> {
    asks_image(image, "sh", ["-c", &format!("[ -x {path} ] || exit 3")])
}

/// The words that run `program` alone in the image, with no mount and no
/// variable.
fn asks_image(image: &str, program: &str, args: [&str; 2]) -> Vec<String> {
    let mut w = words(&[
        "docker",
        "run",
        NEVER_PULL,
        "--rm",
        "--entrypoint",
        program,
        image,
    ]);
    w.extend(words(&args));
    w
}

/// The question of the helper file, asked of the image before any start
/// that signs with it begins. An image of an older release carries no
/// [`CREDENTIAL_HELPER`]: the push check's git then prints not found and
/// `could not read Username`, a start takes that for a refused push and
/// writes `state/push-fault.json`, which then holds every start until a push
/// probe passes (tehas-app/tehas-factory#5087). Ok is the image's own
/// answer: true when the file stands, false when it does not. Err is the host failing to ask at all, its own words and
/// not the image's absence: every start that cannot reach its docker has
/// that question to answer elsewhere, and none of them stops a cycle for
/// a daemon it cannot reach here.
pub fn image_holds_helper(image: &str) -> Result<bool, String> {
    image_holds(image, CREDENTIAL_HELPER, "credential helper")
}

/// What `gh` is in an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageGh {
    /// [`GH_SWITCH`].
    Switch,
    /// The image has no switch: one of an older release, one built with no
    /// tehas-forge or with no kit's `gh`.
    None,
    /// A `gh` that stands before the switch on the path, as an instance's own
    /// layer may bring one: it runs whatever the container is given.
    Own,
}

/// The words that ask an image what its `gh` is, as a container of a cycle
/// finds it: 0 the switch, 3 no switch, 4 another program.
fn gh_present(image: &str) -> Vec<String> {
    let ask = format!(
        "[ -x {GH_SWITCH} ] || exit 3; [ \"$(readlink -f \"$(command -v gh)\")\" = {GH_SWITCH} ] || exit 4"
    );
    asks_image(image, "sh", ["-c", &ask])
}

/// What `gh` is in the image, asked as [`image_holds_helper`] asks. Err is a
/// host that cannot ask.
pub fn image_gh(image: &str) -> Result<ImageGh, String> {
    let what = "gh command";
    match image_asked(gh_present(image), what)? {
        0 => Ok(ImageGh::Switch),
        3 => Ok(ImageGh::None),
        4 => Ok(ImageGh::Own),
        rc => Err(oddly(what, rc)),
    }
}

fn image_holds(image: &str, path: &str, what: &str) -> Result<bool, String> {
    match image_asked(program_present(image, path), what)? {
        0 => Ok(true),
        3 => Ok(false),
        rc => Err(oddly(what, rc)),
    }
}

fn oddly(what: &str, rc: i32) -> String {
    format!("the image answered the question of its {what} oddly (exit {rc})")
}

/// The status of a question an image answers for itself, `words` whole.
fn image_asked(words: Vec<String>, what: &str) -> Result<i32, String> {
    let bound = std::time::Duration::from_secs(30);
    image_asked_within(words, what, bound, crate::call::GRACE)
}

fn image_asked_within(
    words: Vec<String>,
    what: &str,
    bound: std::time::Duration,
    grace: std::time::Duration,
) -> Result<i32, String> {
    let (program, args) = words.split_first().ok_or("no question was made")?;
    let mut cmd = Command::new(program);
    cmd.args(args);
    // The ask runs no git and signs nothing: the docker client of the
    // question carries no GH_TOKEN of the host's own environment
    // (tehas-app/tehas-factory#5087).
    cmd.env_remove("GH_TOKEN");
    let began = std::time::Instant::now();
    let ran = crate::call::read_grace(cmd, bound, grace);
    if ran.not_started() {
        return Err(ran.err);
    }
    // 137 is one that had to be ended by force, but before its time another ended it.
    let forced = ran.status == Some(137) && began.elapsed() >= bound;
    let Some(rc) = ran.status.filter(|_| !forced) else {
        return Err(format!(
            "the image did not answer the question of its {what} in time"
        ));
    };
    if let Some(line) = host_refused(ran.err.as_bytes(), rc) {
        return Err(if line.is_empty() {
            format!("the image could not be asked about its {what} (exit {rc})")
        } else {
            line
        });
    }
    Ok(rc)
}

/// The shape `TEHAS_CAPS_WAIT` accepts, in the words a refusal names.
const CAPS_WAIT_SHAPE: &str = "one to four plain digits with no leading zero";

/// The seconds a caps probe may take: the one reading of `TEHAS_CAPS_WAIT`,
/// kept beside the argv builder of [`capabilities`] it bounds. Unset gives
/// 120; a set value of one to four plain digits with no leading zero is that
/// many seconds; anything else set, empty included, is refused with the
/// shape, so no two commands read the same value differently. Every edge
/// that starts a probe asks here, before its first call, and stops with 78
/// on a refusal.
pub fn caps_wait() -> Result<u64, &'static str> {
    let Some(v) = env::var_os("TEHAS_CAPS_WAIT") else {
        return Ok(120);
    };
    // Present and not text is no wait either: like any other set value it
    // is refused, never read as the unset default.
    let Some(v) = v.to_str() else {
        return Err(CAPS_WAIT_SHAPE);
    };
    let shaped =
        (1..=4).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()) && !v.starts_with('0');
    if shaped {
        Ok(v.parse().unwrap_or(120))
    } else {
        Err(CAPS_WAIT_SHAPE)
    }
}

/// The start of a container that does one thing and is gone: what holds it, and
/// the user it runs as.
fn short_run(held: &[String], user: &str) -> Vec<String> {
    let mut w = words(&[DOCKER, "run", NEVER_PULL, "--rm"]);
    w.extend_from_slice(held);
    w.extend(words(&["--user", user, "-e", "HOME=/home/vscode"]));
    w
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}

/// `.a.b` as jq reads it: None where it would stop, on a value that is neither
/// an object nor null.
fn at<'a>(v: &'a serde_json::Value, path: &[&str]) -> Option<&'a serde_json::Value> {
    use serde_json::Value;
    static NULL: Value = Value::Null;
    let mut cur = v;
    for k in path {
        cur = match cur {
            Value::Object(o) => o.get(*k).unwrap_or(&NULL),
            Value::Null => &NULL,
            _ => return None,
        };
    }
    Some(cur)
}

fn merged(a: serde_json::Value, b: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match (a, b) {
        (Value::Object(mut a), Value::Object(b)) => {
            for (k, v) in b {
                let old = a.remove(&k).unwrap_or(Value::Null);
                a.insert(k, merged(old, v));
            }
            Value::Object(a)
        }
        (_, b) => b,
    }
}

/// The most of the product's .pi/settings.json that is read, in bytes.
const PROJECT_SETTINGS_MAX: u64 = 64 * 1024;

/// The product's .pi/settings.json in the workspace <host>, which a container
/// has written by now: None when there is none, Err when .pi or the file is a
/// link or something other than a plain file, or larger than the bound.
fn project_settings(host: &str) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    let dir = format!("{host}/.pi");
    let file = format!("{dir}/settings.json");
    let plain = |p: &str, dir: bool| {
        fs::symlink_metadata(p).map(|m| if dir { m.is_dir() } else { m.is_file() })
    };
    match (plain(&dir, true), plain(&file, false)) {
        (Err(_), _) | (Ok(true), Err(_)) => return Ok(None),
        (Ok(true), Ok(true)) => {}
        _ => return Err(format!("{file} is not a plain file")),
    }
    let not_read = || format!("{file} could not be read");
    let f = fs::File::open(&file).map_err(|_| not_read())?;
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err(format!("{file} is not a plain file"));
    }
    let mut text = Vec::new();
    f.take(PROJECT_SETTINGS_MAX + 1)
        .read_to_end(&mut text)
        .map_err(|_| not_read())?;
    if text.len() as u64 > PROJECT_SETTINGS_MAX {
        return Err(format!(
            "{file} is larger than {PROJECT_SETTINGS_MAX} bytes"
        ));
    }
    Ok(Some(text))
}

fn first_json(file: &str) -> Option<serde_json::Value> {
    first_json_of(&fs::read(file).ok()?)
}

fn first_json_of(text: &[u8]) -> Option<serde_json::Value> {
    use serde_json::Value;
    let mut all = serde_json::Deserializer::from_slice(text).into_iter::<Value>();
    let first = all.next().transpose().ok()?;
    match first.unwrap_or(Value::Null) {
        Value::Null | Value::Bool(false) => Some(Value::Object(Default::default())),
        v => Some(v),
    }
}

/// The provider and agent retry and timeout a container's Pi runs with, as one
/// line for the cycle's log: those of the host's settings.json, which a
/// container is given. Pi takes the product's own .pi/settings.json in <host>
/// only of a project that is trusted, and a cycle has nobody to ask: so it counts
/// here, merged the way Pi merges it, only where the host's file says that every
/// project is trusted. A value that is not set is Pi's default.
pub fn retry_line(host: &str) -> String {
    let global = format!("{}/settings.json", agent_dir());
    if !std::path::Path::new(&global).is_file() {
        return format!("provider retry: unknown, {global} is missing");
    }
    let not_json = |file: &str| format!("provider retry: unknown, {file} is not JSON");
    let Some(g) = first_json(&global).filter(|g| g.is_object()) else {
        return not_json(&global);
    };
    if g[TRUST.0] != TRUST.1 {
        return retry_fields(&g).unwrap_or_else(|| not_json(&global));
    }
    let project = format!("{host}/.pi/settings.json");
    let text = match project_settings(host) {
        Ok(text) => text.unwrap_or_default(),
        Err(why) => return format!("provider retry: unknown, {why}"),
    };
    let Some(p) = first_json_of(&text).filter(|p| p.is_object()) else {
        return not_json(&project);
    };
    retry_fields(&merged(g, p)).unwrap_or_else(|| not_json(&format!("{global} or {project}")))
}

/// The setting of Pi, and its value, that takes every project as trusted. Else Pi
/// asks a person, and leaves a product's own .pi/settings.json alone in a cycle.
const TRUST: (&str, &str) = ("defaultProjectTrust", "always");

/// Whether Pi reads a product's own .pi/settings.json in a cycle, by the
/// settings of Pi in `file`. A file that does not read trusts nothing.
pub fn cycles_read_the_product_settings(file: &std::path::Path) -> bool {
    first_json(&file.to_string_lossy()).is_some_and(|settings| settings[TRUST.0] == TRUST.1)
}

/// The settings of Pi on this host, which every container is given.
pub fn host_settings() -> std::path::PathBuf {
    format!("{}/settings.json", agent_dir()).into()
}

/// The line of retry_line from the merged settings; None when a key on a
/// path is under something that is not an object.
fn retry_fields(s: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    let v = |path: &[&str]| {
        at(s, path).map(|x| match x {
            Value::Null => "unset".to_string(),
            Value::String(t) => t.clone(),
            other => other.to_string(),
        })
    };
    let fields = [
        ("timeoutMs", v(&["retry", "provider", "timeoutMs"])),
        ("maxRetries", v(&["retry", "provider", "maxRetries"])),
        (
            "maxRetryDelayMs",
            v(&["retry", "provider", "maxRetryDelayMs"]),
        ),
        // Pi reads it at the top level alone: one nested under retry.provider,
        // as settings made for Pi 1.4 have it, is not in force.
        ("httpIdleTimeoutMs", v(&["httpIdleTimeoutMs"])),
        ("agentMaxRetries", v(&["retry", "maxRetries"])),
        ("agentBaseDelayMs", v(&["retry", "baseDelayMs"])),
        ("agentMaxDelayMs", v(&["retry", "maxAgentDelayMs"])),
    ];
    let mut line = "provider retry:".to_string();
    for (name, value) in fields {
        line.push_str(&format!(" {name}={}", value?));
    }
    Some(line)
}

/// The tokens models.json names that are set. Which names a key may give is
/// decided by models::key_names alone; this adds no rule of its own.
pub fn tokens() -> Vec<String> {
    let names = models::key_names(&ModelFile::read(&models::host_path()).json);
    names.into_iter().filter(|name| set(name)).collect()
}

fn set(name: &str) -> bool {
    env::var_os(name).is_some_and(|v| !v.is_empty())
}

/// The directories of one container. <tree> is the path inside the container
/// and <host> the directory mounted there. <state> is a host directory of this
/// container's own: its copy of the code index, its memory and its sessions go
/// under it. <runs> is the host directory of its transcripts. All are named by
/// the caller: there is no default that lets one container's writes be
/// another's input.
pub struct Paths<'a> {
    pub tree: &'a str,
    pub host: &'a str,
    pub state: &'a str,
    pub runs: &'a str,
}

/// The -v options. The two cache volumes pi-rukas mounts are not mounted: what
/// a container writes under its home, caches of packages among them, stays in
/// its own layer and goes when the container is removed. Pi's settings.json is
/// the one install.sh puts in ~/.pi/agent: its provider retry and timeout.
/// models.json is the container's own, <state>/models.json: the host's with
/// each provider on the endpoint picked now.
///
/// `app` is the host directory of the GitHub App's token when the instance
/// names an app: the container's git and gh read the token the host keeps
/// fresh there. Not the key, which stays in ~/.config/tehas. For a cycle
/// it is the directory of the narrowed cycle token, which the caller names.
pub fn mount_options(kind: Kind, p: &Paths, agent: &str, app: Option<&str>) -> Vec<String> {
    let (tree, host, state, runs) = (p.tree, p.host, p.state, p.runs);
    let pi = "/home/vscode/.pi/agent";
    let mut mounts = vec![
        format!("{host}:{tree}"),
        format!("{state}/cache:{CACHE_DIR}"),
        format!("{state}/memory:/home/vscode/.vipune"),
        format!("{state}/sessions:{pi}/sessions"),
        format!("{runs}:{pi}/ensemble-runs"),
        format!("{state}/models.json:{pi}/models.json:ro"),
        format!("{agent}/mcp.json:{pi}/mcp.json:ro"),
        format!("{agent}/settings.json:{pi}/settings.json:ro"),
    ];
    if let (Some(app), true) = (app, kind.app_dir().is_some()) {
        mounts.push(format!("{app}:{ADAPTER_DIR}:ro"));
    }
    // The forge supervisor's socket folder, read-only, each container's
    // own in its state, so none sees another's. A cycle's token reads
    // issues only; its issue writes also go to the host through the
    // relay's directory (console/cycle/src/relay.rs).
    mounts.push(format!("{state}/forge:{FORGE_DIR}:ro"));
    if kind == Kind::Cycle {
        mounts.push(format!("{state}/relay:{RELAY_DIR}"));
    }
    // After the shared list, so this is the one build output the session has.
    if kind == Kind::Session {
        mounts.push(format!("{state}/target:{TARGET_DIR}"));
    }
    pair("-v", mounts)
}

fn agent_dir() -> String {
    format!("{}/.pi/agent", env::var("HOME").unwrap_or_default())
}

/// Whether Pi's settings.json and models.json are there to be mounted, and the
/// tokens models.json names are set. Commands ask before they call Docker or
/// git or write anything: a missing file is a failure, not a default, since
/// Docker would make a root-owned directory in its place. Err is the line for
/// standard error.
pub fn settings_ok() -> Result<(), String> {
    let agent = agent_dir();
    for f in ["settings.json", "models.json"] {
        if !std::path::Path::new(&format!("{agent}/{f}")).is_file() {
            return Err(format!("tehas: no {agent}/{f}: run install.sh"));
        }
    }
    models::host_keys_ok().map_err(|e| format!("tehas: {e}"))
}

/// The -v options with what they name made on the host, because Docker would
/// create a missing mount source as a root-owned directory. The caller makes
/// <host>; the caller also writes <state>/models.json. Asks [`settings_ok`] again, and says
/// why on Err.
pub fn prepared_mounts(kind: Kind, p: &Paths) -> Result<Vec<String>, String> {
    prepared_mounts_with(kind, p, Token::App)
}

/// [`prepared_mounts`] of a container acting with `token`. A caller's token
/// directory is not made here: it is the one the token was written to, a
/// directory of this account, or the container is not started.
pub fn prepared_mounts_with(kind: Kind, p: &Paths, token: Token) -> Result<Vec<String>, String> {
    if [p.tree, p.host, p.state, p.runs]
        .iter()
        .any(|d| d.is_empty())
    {
        return Err(String::new());
    }
    settings_ok()?;
    let mut dirs = vec![
        p.runs.to_string(),
        format!("{}/cache", p.state),
        format!("{}/memory", p.state),
        format!("{}/sessions", p.state),
    ];
    forge_dir(&format!("{}/forge", p.state))?;
    if kind == Kind::Cycle {
        dirs.push(format!("{}/relay", p.state));
    }
    let app = token_source(kind, &env::var("TEHAS_HOME").unwrap_or_default(), token)?;
    match (&app, token) {
        (Some(dir), Token::Caller(_)) => {
            let made = fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir());
            if !made {
                return Err(format!("tehas: no token directory {dir}"));
            }
        }
        _ => dirs.extend(app.clone()),
    }
    for dir in dirs {
        fs::create_dir_all(&dir).map_err(|e| format!("tehas: cannot make {dir}: {e}"))?;
    }
    Ok(mount_options(kind, p, &agent_dir(), app.as_deref()))
}

/// The folder of forge.sock on the host, made 0700, or made so again where it
/// stands as a folder: the socket in it is the supervisor's alone. A link or
/// a file in its place is refused, never followed.
fn forge_dir(dir: &str) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let cannot = |e: std::io::Error| format!("tehas: cannot make {dir}: {e}");
    match fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() => {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(cannot)
        }
        Ok(_) => Err(format!("tehas: {dir} is not a folder")),
        Err(_) => fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(cannot),
    }
}

/// The account a container runs as, `<uid>:<gid>`, as `id` says it.
pub fn user() -> String {
    let id = |flag: &str| {
        Command::new("id")
            .arg(flag)
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim_end().to_string())
            .unwrap_or_default()
    };
    format!("{}:{}", id("-u"), id("-g"))
}

// One call of git, stdio as this program's. True when it succeeded.
fn ran(cmd: &mut Command) -> bool {
    cmd.status().is_ok_and(|s| s.success())
}

fn git(dir: &str) -> Command {
    git_call::git(At::Checkout(dir.as_ref()))
}

// What one git call printed, when it succeeded.
fn git_says(dir: &str, args: &[&str]) -> Option<String> {
    let out = git(dir).args(args).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .trim_end_matches('\n')
            .to_string()
    })
}

/// The address of a git remote without the secret that can stand in it. Whatever the scheme,
/// one that nobody thought of too, all that stands before the host goes. Two are told apart:
/// ssh, where the account stays and the password goes, and `file`, which has no host.
///
/// A scheme is what git reads as one, letters, digits and `+`, `-`, `.`, behind the names of
/// helpers, as in `http::https://`; else `://` stands in a path. git passes over a slash more
/// behind it. The login ends at the last `@` before the path, for a path can hold an `@` too.
/// Where no host stands before the path a password with a slash may have been cut there, and
/// all up to the last `@` is the login.
fn without_login(url: &str) -> String {
    let in_scheme = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    let is_address = |before: &str| before.split("::").all(|word| word.chars().all(in_scheme));
    let Some((before, rest)) = url.split_once("://").filter(|(b, _)| is_address(b)) else {
        return url.to_string();
    };
    let scheme = before.rsplit("::").next().unwrap_or_default();
    let is_one_of = |names: &[&str]| names.iter().any(|name| scheme.eq_ignore_ascii_case(name));
    if is_one_of(&["file"]) {
        return url.to_string();
    }
    let (slashes, rest) = rest.split_at(rest.len() - rest.trim_start_matches('/').len());
    let before_path = rest.find('/').unwrap_or(rest.len());
    let from = rest[..before_path].rfind('@').map_or(0, |at| at + 1);
    let host = &rest[from..before_path];
    let port = host.split_once(':').map(|(_, port)| port);
    let is_host =
        host.starts_with('[') || port.is_none_or(|port| port.bytes().all(|c| c.is_ascii_digit()));
    let at = if is_host {
        from.checked_sub(1)
    } else {
        rest.rfind('@')
    };
    let Some(at) = at else {
        return url.to_string();
    };
    let (login, host) = (&rest[..at], &rest[at + 1..]);
    let account = match is_one_of(&["ssh", "git+ssh", "ssh+git"]) {
        // The colon can be written as an escape.
        true => login.split(':').next().and_then(|a| a.split("%3A").next()),
        false => None,
    };
    let account = account.and_then(|a| a.split("%3a").next());
    match account.filter(|account| !account.is_empty()) {
        Some(account) => format!("{before}://{slashes}{account}@{host}"),
        None => format!("{before}://{slashes}{host}"),
    }
}

/// Make <tree>: a clone at the tip the product checkout <src> last fetched for
/// <branch>, with the product's address as origin, without a login that stands in it, for
/// a container reads the tree. Nothing is fetched from the network. It holds that branch
/// alone and `depth` commits of its history, all of it for 0 (crate::depth). A start runs
/// git in <tree> before a container is given it and not after: once a container has written
/// a tree, anything in it, hooks and git configuration included, may be an agent's. A finish
/// has its commits read in a container ([`send_run`]), and compares its files from a
/// repository of its own. The caller decides whether <tree> may be made.
pub fn clone(src: &str, tree: &str, branch: &str, depth: u32) -> bool {
    let tip = format!("refs/remotes/origin/{branch}");
    let verify = format!("{tip}^{{commit}}");
    let Some(base) = git_says(src, &["rev-parse", "-q", "--verify", &verify]) else {
        eprintln!("tehas: {src} has no origin/{branch}");
        return false;
    };
    let Some(url) = git_says(src, &["config", "--get", "remote.origin.url"]) else {
        return false;
    };
    let url = without_login(&url);
    let one = format!("+{tip}:{tip}");
    let upstream = format!("--set-upstream-to=origin/{branch}");
    let timed = |git: &str| {
        let mut cmd = Command::new("timeout");
        cmd.args([
            "-k",
            "10",
            &crate::depth::FETCH_WAIT.as_secs().to_string(),
            git,
        ]);
        cmd
    };
    ran(git_call::git(At::New).args(["init", "-q", "-b", branch, tree]))
        && ran(git(tree).args(["remote", "add", "origin", &url]))
        && ran(git_call::by(timed, At::Checkout(tree.as_ref()))
            .args(["fetch", "-q", "--no-tags"])
            .args(crate::depth::words(depth))
            .args([src, &one]))
        && ran(git(tree).args(["symbolic-ref", "refs/remotes/origin/HEAD", &tip]))
        && ran(git(tree).args(["checkout", "-q", "-B", branch, &base]))
        && ran(git(tree).args(["branch", "-q", &upstream, branch]))
}

/// Put the host's code index in <state>/cache, the copy this container is given.
/// The index is one sqlite file per tree that was indexed. Not copied: the
/// indexer's own logs, which a container has no use for, and what a run that was
/// stopped left behind (a staging file about half the size of the index it was
/// writing, read by nothing). A host that never indexed anything has nothing to
/// give: that is not a failure, and a container then searches by reading files.
pub fn seed(state: &str, index: &str) -> bool {
    let cache = format!("{state}/cache");
    if fs::create_dir_all(&cache).is_err() {
        return false;
    }
    let Ok(entries) = fs::read_dir(index) else {
        return !std::path::Path::new(index).is_dir();
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            !(name.starts_with('.')
                || name == "logs"
                || name.contains(".db.stage.")
                || name.ends_with(".tmp"))
        })
        .map(|e| e.path())
        .collect();
    files.sort();
    let copied = files.iter().all(|f| {
        Command::new("cp")
            .arg("-a")
            .arg(f)
            .arg(format!("{cache}/"))
            .status()
            .is_ok_and(|s| s.success())
    });
    if !copied {
        let _ = fs::remove_dir_all(&cache);
        let _ = fs::create_dir_all(&cache);
    }
    copied
}

/// Why a value is no PI_ENSEMBLE_HOST_ALIASES: the settings load says it too.
pub const ALIASES_WHY: &str =
    "expected name:address pairs separated by commas, such as models.example:192.0.2.10";

/// One pair: a host name, `:` or `=`, then an IPv4 or IPv6 address, the
/// IPv6 one bare or in brackets, or Docker's `host-gateway`. These are the
/// forms `docker run --add-host` takes; nothing else may reach its line.
fn alias(pair: &str) -> bool {
    let Some((name, address)) = pair.split_once([':', '=']) else {
        return false;
    };
    let v6 = |a: &str| a.parse::<std::net::Ipv6Addr>().is_ok();
    let bracketed = address
        .strip_prefix('[')
        .and_then(|a| a.strip_suffix(']'))
        .is_some_and(v6);
    let name_ok = !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
    name_ok
        && (address == "host-gateway"
            || address.parse::<std::net::Ipv4Addr>().is_ok()
            || v6(address)
            || bracketed)
}

/// The --add-host options: the names the sandbox cannot resolve by itself,
/// from PI_ENSEMBLE_HOST_ALIASES. The settings load checks the value with this
/// too, and a value it refuses starts no container.
pub fn hosts(aliases: &str) -> Result<Vec<String>, String> {
    let pairs: Vec<&str> = aliases.split(',').filter(|p| !p.is_empty()).collect();
    if !pairs.iter().all(|p| alias(p)) {
        return Err(ALIASES_WHY.to_string());
    }
    Ok(pairs.iter().map(|p| format!("--add-host={p}")).collect())
}

/// The network options of an agent's container: the --add-host options, and
/// with TEHAS_EGRESS=1 the internal network and the proxy of crate::egress,
/// which is started here if it is not up. Err is the line that says why the
/// proxy is not up: the container is not started on an open network instead.
pub fn network(aliases: &str) -> Result<Vec<String>, String> {
    let mut w =
        hosts(aliases).map_err(|why| crate::settings::invalid("PI_ENSEMBLE_HOST_ALIASES", &why))?;
    if crate::egress::on() {
        crate::egress::ensure(aliases)?;
        w.extend(crate::egress::options());
    }
    Ok(w)
}

/// What a container is not allowed to do, so that an agent's code cannot give
/// itself more of the host than it was given: every capability Docker grants
/// by default is taken away, and a program cannot gain rights through its mode
/// or file capabilities. The same ten words for a cycle, a planning turn, a
/// manual session and the push check before a cycle. host/docs/host.md
/// documents them in a table, and test/work_caps_test.sh compares that table
/// with what a command is given, so adding one option is an edit here, a row
/// there, and nothing else.
///
/// Only CHOWN and FOWNER are given back:
///
///   CHOWN    npm's install drops a package to the unprivileged user with
///            chown(2) and lchown(2), and Playwright's install of Chromium
///            copies a cache tree that way. Both run in a gate of the product.
///            Without it the gate fails on EPERM.
///   FOWNER   npm moves its staging directory onto its destination with rename,
///            and rename of a file one does not own is refused even when the
///            directory is writable. tar's unpack, cargo's install of a built
///            crate and a gate's own mv do the same.
///
/// Nothing else in the list is named. In particular:
///
///   SETUID, SETGID   nothing a cycle runs becomes another user. The image has
///                    no sudo, the container runs as one uid and tehas gives it
///                    no setuid program to reach another. Playwright's Chromium
///                    runs its own sandbox only with a capability that would
///                    let it make a setuid helper, and it is run with
///                    --no-sandbox instead, which pi-rukas's browser tool
///                    passes. no-new-privileges does not break anything a cycle
///                    does: it stops a program gaining rights, and nothing in
///                    the image is meant to have any.
///   NET_RAW          the agents answer over HTTP with curl and fetch through
///                    git, npm and cargo, none of which opens a raw socket. It
///                    is off Docker's own default list too.
///   SYS_ADMIN        the one capability that matters for a container's escape,
///                    and the one Chromium's sandbox would want. Nothing here
///                    mounts anything: tehas makes every mount on the host
///                    before it starts a container.
///
/// The root filesystem stays writable, unlike a preview's: a cycle's gate
/// installs into its own tree and its caches, and a read-only root would need
/// one --tmpfs per directory a tool writes in, which is a list nobody can pin.
/// One --tmpfs is given all the same, for /tmp: not to hide the root but to
/// bound it. The writable layer it replaces sits on the host's root disk with
/// no limit of its own; on 2026-10-20 one cycle filled the host's disk with a
/// log under /tmp and four others died with it. Why the bit stays exec, what
/// the container's own TMPDIR is, and what the size means are in the manual, at
/// "What a container may not do" in host/docs/host.md. The size is half the
/// container's --memory: tmpfs pages count against that limit and cannot be
/// reclaimed, so a /tmp as large as the limit ends in OOM kills of the agents
/// (#761). At half, a full /tmp is ENOSPC for its writer and the other half is
/// left to the processes. size=0 would be no bound at all, so a ceiling under
/// 10 MiB is no ceiling, and gives no options.
pub fn security(ceiling_mb: u64) -> Option<Vec<String>> {
    if !(10..=999_999_999).contains(&ceiling_mb) {
        return None;
    }
    let tmp = format!(
        "/tmp:rw,exec,nosuid,nodev,size={}m,mode=1777",
        ceiling_mb / 2
    );
    Some(
        [
            "--cap-drop",
            "ALL",
            "--cap-add",
            "CHOWN",
            "--cap-add",
            "FOWNER",
            "--security-opt",
            "no-new-privileges:true",
            "--tmpfs",
            &tmp,
        ]
        .map(String::from)
        .to_vec(),
    )
}

/// Which of a container's two lists is not the shape [`slice::limits`] and
/// [`security`] make.
#[derive(Debug, PartialEq, Eq)]
pub enum Misshaped {
    Limits,
    Security,
}

/// The one check of the words a container is started with, beside the code
/// that makes them: fourteen words of limits under tehas.slice, then the ten
/// security options with a /tmp of a size in whole megabytes that is no zero.
/// A list that drifted starts nothing (AGENTS.md rule 4).
pub fn shape(limits: &[String], security: &[String]) -> Result<(), Misshaped> {
    let l = limits;
    if l.len() != slice::LIMIT_WORDS || l[1] != "tehas.slice" || l[12] != "--cpu-shares" {
        return Err(Misshaped::Limits);
    }
    let s = security;
    let size = s.get(9).and_then(|w| {
        w.strip_prefix("/tmp:rw,exec,nosuid,nodev,size=")?
            .strip_suffix("m,mode=1777")
    });
    let fixed = [
        "--cap-drop",
        "ALL",
        "--cap-add",
        "CHOWN",
        "--cap-add",
        "FOWNER",
        "--security-opt",
        "no-new-privileges:true",
        "--tmpfs",
    ];
    let shaped = s.len() == 10
        && s[..9] == fixed
        && size.is_some_and(|m| {
            !m.is_empty() && m.bytes().all(|b| b.is_ascii_digit()) && !m.starts_with('0')
        });
    if shaped {
        Ok(())
    } else {
        Err(Misshaped::Security)
    }
}

/// What a container starts with, once the slice said it can be used.
#[derive(Debug, PartialEq)]
pub struct Taken {
    /// The fourteen words of its limits.
    pub limits: Vec<String>,
    /// The ten words of [`security`].
    pub security: Vec<String>,
    pub slice: Usable,
}

/// The limits and the security options from a reading of the host, or the
/// words a person is told, led by <who>. <what> names what does not start.
pub fn take(r: &impl Probe, load: &Load, who: &str, what: &str) -> Result<Taken, String> {
    let slice =
        slice::usable(r, &load.reserve, &load.containers).map_err(|why| format!("{who}: {why}"))?;
    taken(slice, load, who, what)
}

fn taken(slice: Usable, load: &Load, who: &str, what: &str) -> Result<Taken, String> {
    if let Some(line) = slice.capped() {
        eprintln!("{who}: {line}");
    }
    let limits = slice::limits(&slice, load)
        .ok_or_else(|| format!("{who}: the container limits could not be made, not starting"))?;
    let security = security(slice.ceiling_mb).ok_or_else(|| {
        format!("{who}: tehas_sandbox_security gave 0 words, wants 0: not starting {what}")
    })?;
    Ok(Taken {
        limits,
        security,
        slice,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// However an address is written, and whatever its scheme, one that there is not too: the
    /// name of a helper before it, slashes more, a port, an `@` in the path. What comes out has
    /// no secret, and the host and the path as they were. One without a login stays.
    #[test]
    fn no_form_of_an_address_keeps_its_secret() {
        let places = [
            "h.example/acme/widget.git",
            "h.example:8443/acme/wid@get",
            "[::1]:8443/acme/widget",
            "h.example",
        ];
        let logins = [
            "bot:made9up",
            "made9up",
            "made9up:",
            ":made9up",
            "bot%3Amade9up",
            "bot:x@made9up",
            "bot:ma/made9up",
            "bot:made9up?",
            "bot:made9up#",
            "\\bot:made9up",
        ];
        let web = ["http", "https", "HTTP", "ftp", "ftps", "GIT", "x-made.up+1"];
        let ssh = ["ssh", "git+ssh", "ssh+git"];
        let mut asked = 0;
        for before in ["", "http::", "HTTP::", "ftp::", "http::http::"] {
            for scheme in web.iter().chain(&ssh) {
                let is_ssh = ssh.contains(scheme);
                for slashes in ["//", "///", "////"] {
                    for place in places {
                        let start = format!("{before}{scheme}:{slashes}");
                        let bare = format!("{start}{place}");
                        assert_eq!(without_login(&bare), bare);
                        for login in logins {
                            // Before the host of ssh, or before the colon, stands an account.
                            if is_ssh && ["made9up", "made9up:"].contains(&login) {
                                continue;
                            }
                            let given = format!("{start}{login}@{place}");
                            let left = without_login(&given);
                            assert!(!left.contains("9up"), "{given}: {left}");
                            asked += 1;
                            // Behind a password with a slash nobody can tell a path from a host.
                            if !is_ssh && !(login.contains('/') && place.contains('@')) {
                                assert_eq!(left, bare, "{given}");
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(asked, 5 * 3 * 4 * (7 * 10 + 3 * 8));
    }

    /// ssh keeps its account in each of its spellings, and what is a path stays one.
    #[test]
    fn an_account_of_ssh_and_a_path_stay() {
        for scheme in ["ssh", "git+ssh", "ssh+git", "ssh::ssh"] {
            for slashes in ["//", "///"] {
                let kept = format!("{scheme}:{slashes}bot@h.example:22/a@b");
                for login in ["bot", "bot:made9up", "bot%3Amade9up", "bot%3amade9up"] {
                    let given = format!("{scheme}:{slashes}{login}@h.example:22/a@b");
                    assert_eq!(without_login(&given), kept, "{given}");
                }
            }
        }
        for path in [
            "git@h.example:a/b",
            "git@h.example:m/https://x@y/a",
            "h.example:https://x@y/a",
            "/srv/git/a@b",
            "/srv/http://a@b/w",
            "../http://a@b/w",
            "file:///a@b/w",
        ] {
            assert_eq!(without_login(path), path);
        }
    }

    /// No answer is None, and is never read as "none".
    #[test]
    fn a_docker_that_does_not_answer_is_told_from_one_with_no_container() {
        let dir = crate::testdir::TestDir::new("sandbox-containers");
        let docker = dir.join("stand-in");
        let at = docker.display().to_string();
        let names = |all: &[&str]| Some(all.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(containers(&at), None);
        for (says, of_seven) in [
            ("exit 1", None),
            ("echo tehas-work-7; exit 1", None),
            ("exec sleep 60", None),
            ("exit 0", names(&[])),
            (
                "printf '%s\\n' tehas-work-71 xtehas-work-7 tehas-finish-71-7 tehas-finish-7-x tehas-dev-7",
                names(&[]),
            ),
            (
                "printf '%s\\n' tehas-work-7 tehas-finish-7-41 other",
                names(&["tehas-work-7", "tehas-finish-7-41"]),
            ),
        ] {
            crate::testing::write_exe(&docker, format!("#!/bin/sh\n{says}\n")).unwrap();
            assert_eq!(containers_of(&at, 7), of_seven, "{says}");
        }
    }

    #[test]
    fn the_run_that_resolves_a_conflict_writes_its_files_alone() {
        let one = |w: &str| vec![w.to_string()];
        let run = resolve_run(&ResolveRun {
            name: "tehas-work-7",
            cid_file: "/c/7.cid",
            limits: &one("--memory=1g"),
            security: &one("--cap-drop=ALL"),
            user: "1:1",
            network: &one("--network=n"),
            tree: "/w",
            host: "/h",
            files: &one("src/a b.rs"),
            models: "/s/models.json",
            settings: "/a/settings.json",
            image: "img",
            provider: "p",
            model: "m",
            brief: "--do it",
        });
        assert_eq!(run[0], crate::testing::DOCKER_BIN);
        assert_eq!(
            run[1..].join(" "),
            "run --pull=never --rm --init --name tehas-work-7 --cidfile /c/7.cid \
             --memory=1g --cap-drop=ALL --user 1:1 -e HOME=/home/vscode \
             -e HTTP_PROXY= -e http_proxy= -e HTTPS_PROXY= -e https_proxy= \
             -e FTP_PROXY= -e ftp_proxy= -e ALL_PROXY= -e all_proxy= \
             -e NO_PROXY= -e no_proxy= --network=n -w /w \
             --mount type=bind,src=/h,dst=/w,readonly \
             --mount type=bind,src=/h/src/a b.rs,dst=/w/src/a b.rs \
             -v /s/models.json:/home/vscode/.pi/agent/models.json:ro \
             -v /a/settings.json:/home/vscode/.pi/agent/settings.json:ro \
             --entrypoint pi img --print --no-session --no-extensions --no-mcp \
             --no-skills --no-prompt-templates --no-themes --no-context-files \
             --no-approve --offline --tools read,edit,grep,find,ls \
             --provider p --model m -- --do it"
        );
    }

    /// git asks a code host with a token and can be stopped in the middle of it, where the
    /// mask does not know it: the health page shows the line to everybody.
    #[test]
    fn a_refused_push_is_told_in_our_own_words_alone() {
        let bound = std::time::Duration::from_secs(9);
        let told = |text: &str, rc| push_refused(text.as_bytes(), rc, bound);
        for cut in [
            "fatal: unable to access 'https://ghs_kV7qm2Z",
            "fatal: unable to access 'https://made0up2token@h/': Could not resolve host: h\n",
            "\nfatal: sent hunter2hunter\nmore\n",
        ] {
            for rc in [1, 128, 143] {
                let line = told(cut, rc);
                assert!(crate::broken_off::is_ours(&line), "{rc}: {line}");
            }
            let late = "the push check did not end within 9s";
            assert_eq!([told(cut, 124), told(cut, 137)], [late, late]);
        }
        let mute = "the push check ended with exit 128 and said nothing";
        assert_eq!(told(" \n\n", 128), mute);
        // The host's own line decides as it came.
        assert_eq!(host_refused(b"fatal: docker: no\n", 1), None);
        assert_eq!(host_refused(b"", 125), Some(String::new()));
    }

    /// The fault's record: the time as the ISO of the second given, the login as
    /// given, and git's line with the host's secrets replaced.
    #[test]
    fn the_push_fault_record_names_its_time_its_login_and_a_masked_line() {
        let doc = push_fault_record(
            "remote: Permission denied for ghp_SECRETSECRETSECRET",
            0,
            "tehas-bot",
        );
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap();
        assert_eq!(v["at"], "1970-01-01T00:00:00Z");
        assert_eq!(v["login"], "tehas-bot");
        assert!(
            v["line"]
                .as_str()
                .unwrap()
                .starts_with("remote: Permission denied for ghp_***"),
            "{doc}"
        );
    }

    /// The first program of a container does not heed a TERM that it does not
    /// handle, so a silent image is ended by force: that is no answer of its own.
    #[test]
    fn a_silent_image_is_told_as_out_of_time_and_not_by_a_status() {
        let ms = std::time::Duration::from_millis;
        let asked = |script: &str, bound| {
            let words = ["bash", "-c", script].map(String::from).to_vec();
            image_asked_within(words, "gh command", bound, ms(300))
        };
        let late = "the image did not answer the question of its gh command in time";
        for silent in ["trap '' TERM; while :; do sleep 0.1; done", "exec sleep 30"] {
            assert_eq!(asked(silent, ms(500)), Err(late.to_string()), "{silent}");
        }
        // One that another ended before its time is no silent one.
        let long = std::time::Duration::from_secs(60);
        assert_ne!(asked("kill -KILL $$", long), Err(late.to_string()));
        assert_eq!(asked("exit 1", long), Ok(1));
    }

    /// The law of the image that lacks the file: the image answers for
    /// itself, a start of every kind asks before it begins, and a host
    /// that cannot ask the image has that question nowhere: the words of
    /// docker or its daemon are not the absence of the file, and no start
    /// stops a cycle for a daemon it cannot reach here
    /// (tehas-app/tehas-factory#5087).
    #[test]
    fn an_image_without_the_helper_answers_no_and_the_host_that_cannot_ask_answers_err() {
        let d = crate::testdir::TestDir::new("helper-ask");
        let fake = d.join("docker");
        crate::testing::write_exe(
            &fake,
            "#!/bin/sh\ncase \"$*\" in\n *\"[ -x /usr/local/bin/tehas-git-credential ]\"*)\n   case \"$TEHAS_FAKE_IMAGE\" in\n     old) exit 3 ;;\n     new-words) echo 'docker says it in other words' >&2; exit 1 ;;\n     mute) exit 1 ;;\n     daemon) printf '%s\\n' 'Cannot connect to the Docker daemon at unix:///var/run/docker.sock.' >&2; exit 1 ;;\n     gone) printf '%s\\n' 'failed to connect to the docker API at unix:///var/run/docker.sock; check if the path is correct and if the daemon is running: dial unix /var/run/docker.sock: connect: no such file or directory' >&2; exit 1 ;;\n     shut) printf '%s\\n' 'permission denied while trying to connect to the docker API at unix:///var/run/docker.sock' >&2; exit 1 ;;\n     odd) exit 9 ;;\n     *) exit 0 ;;\n   esac ;;\nesac\nexit 0\n",
        )
        .unwrap();
        let old = std::env::var_os("PATH");
        std::env::set_var(
            "PATH",
            format!(
                "{}:{}",
                d.path().display(),
                old.clone().unwrap_or_default().to_string_lossy()
            ),
        );
        for (answer, want) in [("new", Ok(true)), ("old", Ok(false))] {
            std::env::set_var("TEHAS_FAKE_IMAGE", answer);
            assert_eq!(
                image_holds_helper("tehas/sandbox:t1"),
                want,
                "the image {answer} answers for itself"
            );
        }
        for answer in ["daemon", "gone", "shut", "new-words", "mute", "odd"] {
            std::env::set_var("TEHAS_FAKE_IMAGE", answer);
            assert!(
                image_holds_helper("tehas/sandbox:t1").is_err(),
                "the host's words of {answer} are no answer of the image"
            );
        }
        std::env::remove_var("TEHAS_FAKE_IMAGE");
        match old {
            Some(v) => std::env::set_var("PATH", v),
            None => std::env::remove_var("PATH"),
        }
    }

    /// A passing probe takes the file off; a refusal writes it fresh, and the
    /// probe's own word fills a log that git wrote nothing into.
    #[test]
    fn a_passing_probe_takes_the_fault_off_and_a_refusal_writes_it() {
        let d = crate::testdir::TestDir::new("push-fault-probe");
        let home = d.path();
        let log = d.join("log");

        // A stand-in that ends 0: the sandbox can push.
        let ok = d.join("ok");
        crate::testing::write_exe(&ok, "#!/bin/sh\nexit 0\n").unwrap();
        write_push_fault(home, "remote: denied", 1, "tehas-bot");
        assert!(home.join(PUSH_FAULT).is_file(), "the fault of the start");
        let r = probe_push(
            &[ok.to_string_lossy().into_owned()],
            std::time::Duration::from_secs(5),
            &log,
        );
        assert!(r.ran && r.ok, "{:?}", r);
        write_push_fault(home, "", 0, "tehas-bot");
        assert!(
            !home.join(PUSH_FAULT).exists(),
            "a check that passed leaves no fault"
        );

        // A stand-in that refuses and says why in git's words.
        let bad = d.join("bad");
        crate::testing::write_exe(
            &bad,
            "#!/bin/sh\nprintf '%s\\n' 'remote: Permission to acme/widget denied to tehas-bot' >&2\nexit 1\n",
        )
        .unwrap();
        let r = probe_push(
            &[bad.to_string_lossy().into_owned()],
            std::time::Duration::from_secs(5),
            &log,
        );
        assert!(r.ran && !r.ok, "{:?}", r);
        assert_eq!(r.line, "denied to (rest hidden)");
        write_push_fault(home, &r.line, 1, "tehas-bot");
        let v: serde_json::Value =
            serde_json::from_slice(&fs::read(home.join(PUSH_FAULT)).unwrap()).unwrap();
        assert_eq!(v["login"], "tehas-bot");
        assert_eq!(v["line"], r.line);

        // A check that wrote nothing is still a refusal: without a line of its
        // own it would read as no check having run.
        let mute = d.join("mute");
        crate::testing::write_exe(&mute, "#!/bin/sh\nexit 128\n").unwrap();
        let r = probe_push(
            &[mute.to_string_lossy().into_owned()],
            std::time::Duration::from_secs(5),
            &log,
        );
        assert!(r.ran && !r.ok && !r.line.is_empty(), "{:?}", r);

        // A probe the host could not run at all. `timeout` says so on the log and
        // ends 127; the words are the host's, not git's, and Part 1's rule leaves
        // such a check without a fault of the sandbox.
        let missing = d.join("missing");
        crate::testing::write_exe(
            &missing,
            "#!/bin/sh\nprintf '%s\\n' 'timeout: failed to run command: No such file or directory' >&2\nexit 127\n",
        )
        .unwrap();
        let r = probe_push(
            &[missing.to_string_lossy().into_owned()],
            std::time::Duration::from_secs(5),
            &log,
        );
        assert!(!r.ran && !r.ok, "{:?}", r);
        assert!(r.line.contains("No such file or directory"), "{:?}", r);

        // A container that could not start: the docker client's own words, or
        // `timeout` ending 127 because the client is not on the host at all.
        // Neither is a push git refused.
        for (name, body) in [
            (
                "no-image",
                "#!/bin/sh\nprintf '%s\\n' 'docker: Error response from daemon: No such image:' >&2\nexit 125\n",
            ),
            (
                "no-daemon",
                "#!/bin/sh\nprintf '%s\\n' 'Cannot connect to the Docker daemon at unix:///var/run/docker.sock.' >&2\nexit 1\n",
            ),
            (
                "no-socket",
                "#!/bin/sh\nprintf '%s\\n' 'failed to connect to the docker API at unix:///var/run/docker.sock; check if the path is correct and if the daemon is running' >&2\nexit 1\n",
            ),
            (
                "not-permitted",
                "#!/bin/sh\nprintf '%s\\n' 'permission denied while trying to connect to the docker API at unix:///var/run/docker.sock' >&2\nexit 1\n",
            ),
            (
                "no-client",
                "#!/bin/sh\nprintf '%s\\n' 'timeout: failed to run command 'docker': No such file or directory' >&2\nexit 127\n",
            ),
            (
                "not-executable",
                "#!/bin/sh\nprintf '%s\\n' 'timeout: command found but cannot be executed' >&2\nexit 126\n",
            ),
            (
                "silent-client",
                "#!/bin/sh\nexit 127\n",
            ),
        ] {
            let exe = d.join(name);
            crate::testing::write_exe(&exe, body).unwrap();
            let r = probe_push(
                &[exe.to_string_lossy().into_owned()],
                std::time::Duration::from_secs(5),
                &log,
            );
            assert!(!r.ran && !r.ok, "{name}: {:?}", r);
        }
    }

    #[test]
    fn the_products_settings_are_read_only_as_a_plain_file_of_a_bounded_size() {
        use std::os::unix::fs::symlink;
        let d = std::env::temp_dir().join(format!("tehas-project-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let ws = d.join("ws");
        fs::create_dir_all(&ws).unwrap();
        let host = ws.to_str().unwrap();
        assert_eq!(project_settings(host), Ok(None));
        fs::create_dir_all(ws.join(".pi")).unwrap();
        let file = ws.join(".pi/settings.json");
        fs::write(&file, "{}").unwrap();
        assert_eq!(project_settings(host), Ok(Some(b"{}".to_vec())));
        fs::write(&file, vec![b' '; PROJECT_SETTINGS_MAX as usize + 1]).unwrap();
        assert!(project_settings(host)
            .unwrap_err()
            .contains("is larger than"));
        fs::remove_file(&file).unwrap();
        fs::write(d.join("elsewhere.json"), "{}").unwrap();
        symlink(d.join("elsewhere.json"), &file).unwrap();
        assert!(project_settings(host)
            .unwrap_err()
            .contains("is not a plain file"));
        fs::remove_dir_all(ws.join(".pi")).unwrap();
        fs::create_dir_all(d.join("other")).unwrap();
        fs::write(d.join("other/settings.json"), "{}").unwrap();
        symlink(d.join("other"), ws.join(".pi")).unwrap();
        assert!(project_settings(host)
            .unwrap_err()
            .contains("is not a plain file"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_idle_timeout_is_the_top_level_s_and_a_nested_one_is_not_in_force() {
        use serde_json::json;
        let idle = |s: serde_json::Value| {
            let line = retry_fields(&s).unwrap();
            line.split(' ')
                .find_map(|w| w.strip_prefix("httpIdleTimeoutMs="))
                .unwrap()
                .to_string()
        };
        assert_eq!(idle(json!({"httpIdleTimeoutMs": 120000})), "120000");
        assert_eq!(
            idle(json!({"retry": {"provider": {"httpIdleTimeoutMs": 90000}}})),
            "unset"
        );
        assert_eq!(
            idle(json!({"httpIdleTimeoutMs": 5, "retry": {"provider": {"httpIdleTimeoutMs": 7}}})),
            "5"
        );
        assert_eq!(idle(json!({"retry": {"provider": {}}})), "unset");
        assert_eq!(idle(json!({})), "unset");
        assert_eq!(retry_fields(&json!({"retry": 1})), None);
    }

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    /// The read-only variables as a container's git takes them: a push to
    /// origin, whose URL is GitHub's, lands in the repository itself, with no
    /// network (a push that left would fail offline), and a push to a URL of
    /// github.com fails. The four keys are this git's own and the two guards are
    /// the container's, and the count is the number of pairs handed to git,
    /// derived, never typed, so a count too small for the keys is answered for
    /// by the pushes below instead of passed over (#2247).
    #[test]
    fn a_read_only_push_to_origin_stays_in_the_workspace_and_one_to_github_fails() {
        let d = crate::testdir::TestDir::new("read-only-push");
        let tree = d.join("widget");
        let t = tree.to_str().unwrap();
        let own: Vec<(String, String)> = [
            ("user.name", "A Bot"),
            ("user.email", "bot@example.org"),
            ("core.hooksPath", "/dev/null"),
            ("init.defaultBranch", "main"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        // What the container's git is given: its own four keys, then the two
        // guards. The test hands git the four of its own tree in their place and
        // the guards as the container is given them, at the indexes and with the
        // count that config says, so no index and no number is typed here.
        let container = GitConfig::of(
            &Identity {
                tree: t,
                name: WHO.name,
                email: WHO.email,
            },
            true,
        )
        .unwrap();
        let count = container.count();
        let git = |args: &[&str]| {
            let mut c = crate::testing::git();
            c.args(["-C", t]).args(args);
            c.env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default());
            c.envs([crate::testing::NO_SYSTEM])
                .env("HOME", d.join("home"))
                .env("GIT_TERMINAL_PROMPT", "0");
            // The receiving side of a local push is not given the keys, and
            // writes its reflog with this mail address instead of asking the
            // machine's resolver for the host's own name.
            c.env("EMAIL", crate::testing::EMAIL);
            c.env("GIT_CONFIG_COUNT", count.to_string());
            for (i, (k, v)) in own.iter().enumerate() {
                c.env(format!("GIT_CONFIG_KEY_{i}"), k.as_str())
                    .env(format!("GIT_CONFIG_VALUE_{i}"), v.as_str());
            }
            for i in own.len()..count {
                c.env(format!("GIT_CONFIG_KEY_{i}"), container.key(i).unwrap())
                    .env(format!("GIT_CONFIG_VALUE_{i}"), container.value(i).unwrap());
            }
            c.output().unwrap()
        };
        fs::create_dir_all(&tree).unwrap();
        assert!(git(&["init", "-q"]).status.success());
        git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/example-owner/example-product.git",
        ]);
        assert!(git(&["commit", "-q", "--allow-empty", "-m", "one"])
            .status
            .success());
        let pushed = git(&["push", "-q", "origin", "HEAD:refs/heads/feature/issue-7"]);
        assert!(
            pushed.status.success(),
            "{}",
            String::from_utf8_lossy(&pushed.stderr)
        );
        assert!(
            git(&["rev-parse", "-q", "--verify", "refs/heads/feature/issue-7"])
                .status
                .success()
        );
        let dry = git(&[
            "push",
            "--dry-run",
            "origin",
            "HEAD:refs/heads/tehas-preflight",
        ]);
        assert!(dry.status.success());
        let url = git(&[
            "push",
            "-q",
            "https://github.com/example-owner/example-product.git",
            "HEAD:refs/heads/x",
        ]);
        assert!(!url.status.success());
        assert!(String::from_utf8_lossy(&url.stderr).contains("nonexistent/tehas-read-only"));
    }

    /// The words a read-only container is given besides: the two guards after
    /// the four keys, at indexes 4 and 5, and the setting that names the mode.
    /// An `-e` option is two words, so the value of a name is the word after it.
    #[test]
    fn the_read_only_variables_follow_the_four_keys_and_name_the_setting() {
        assert_eq!(
            GitConfig::of(&WHO, false).unwrap().count(),
            4,
            "the four keys a container always has"
        );
        let env = env_in(Kind::Cycle, false);
        let read_only = env_in(Kind::Cycle, true);
        let at = |name: &str| {
            env_word(&read_only, name)
                .unwrap_or_else(|| panic!("no {name} in a read-only container"))
        };
        assert_eq!(at("GIT_CONFIG_KEY_4"), "remote.origin.pushurl");
        assert_eq!(at("GIT_CONFIG_VALUE_4"), WHO.tree);
        assert!(at("GIT_CONFIG_KEY_5").starts_with("url.file:///nonexistent/"));
        assert_eq!(at("GIT_CONFIG_VALUE_5"), "https://github.com/");
        assert_eq!(at(crate::read_only::NAME), "1");
        // A container of an instance that writes has none of them.
        assert!(!env.iter().any(|w| w.contains("pushurl")));
    }

    /// The value a container is given for <name>, read the way docker reads an
    /// `-e` option: the word after `-e name=`.
    fn env_word<'a>(env: &'a [String], name: &str) -> Option<&'a str> {
        let at = format!("{name}=");
        env.iter()
            .enumerate()
            .find(|(i, w)| **w == "-e" && env.get(i + 1).is_some_and(|v| v.starts_with(&at)))
            .and_then(|(i, _)| env.get(i + 1))
            .map(|w| w.strip_prefix(&at).unwrap())
    }

    /// The invariant of `GIT_CONFIG_COUNT` (#2247): git reads no
    /// `GIT_CONFIG_KEY_<i>` at or above the count it is given, so a count one
    /// too small drops a guard key and says nothing. A container's count is the
    /// number of keys and of values it is given, in both modes, and every index
    /// below it has both a key and a value while the index at the count has
    /// neither. The count and the names are read back from the words the
    /// container is given, so nothing here retypes them.
    #[test]
    fn the_count_is_the_number_of_keys_and_values() {
        for read_only in [false, true] {
            let env = env_in(Kind::Cycle, read_only);
            // The name of every `-e` option, each of its two words.
            let names: Vec<&str> = env
                .iter()
                .enumerate()
                .filter(|(_, w)| **w == "-e")
                .filter_map(|(i, _)| env.get(i + 1))
                .map(|w| w.split_once('=').map_or(w.as_str(), |(n, _)| n))
                .collect();
            let given = |name: &str| names.iter().filter(|n| **n == name).count();
            let keys = || {
                names
                    .iter()
                    .filter(|n| n.starts_with("GIT_CONFIG_KEY_"))
                    .count()
            };
            let values = || {
                names
                    .iter()
                    .filter(|n| n.starts_with("GIT_CONFIG_VALUE_"))
                    .count()
            };
            let count: usize = env_word(&env, "GIT_CONFIG_COUNT")
                .and_then(|n| n.parse().ok())
                .expect("a container is given a count");
            assert_eq!(
                count,
                keys(),
                "read_only {read_only}: the count is not the number of keys"
            );
            assert_eq!(
                count,
                values(),
                "read_only {read_only}: the count is not the number of values"
            );
            for i in 0..count {
                assert!(
                    names.contains(&format!("GIT_CONFIG_KEY_{i}").as_str()),
                    "read_only {read_only}: no key {i} below the count"
                );
                assert!(
                    names.contains(&format!("GIT_CONFIG_VALUE_{i}").as_str()),
                    "read_only {read_only}: no value {i} below the count"
                );
            }
            // A pair at the index of the count is a pair git would never read.
            assert_eq!(given(&format!("GIT_CONFIG_KEY_{count}")), 0);
            assert_eq!(given(&format!("GIT_CONFIG_VALUE_{count}")), 0);
        }
    }

    const WHO: Identity = Identity {
        tree: "/w/widget",
        name: "A Bot",
        email: "bot@example.com",
    };

    // The whole list of a kind, literally: what test/fixtures/argv holds for
    // the same inputs. name holds a space, so it is compared by word.
    // Of an instance that writes, whatever the environment of the test process.
    fn env_of(kind: Kind) -> Vec<String> {
        env_in(kind, false)
    }

    fn env_in(kind: Kind, read_only: bool) -> Vec<String> {
        env_options_of(
            kind,
            &WHO,
            &["PI_ENSEMBLE_SUBAGENT_MODEL".to_string()],
            &["TEHAS_MODEL_KEY_MAIN".to_string()],
            read_only,
        )
        .expect("the release's adapter entry names an origin")
    }

    fn shared_env() -> Vec<String> {
        let mut e = words(
            "-e PI_ENSEMBLE_SANDBOX_MODE=1 -e PI_ENSEMBLE_WORKSPACE_ROOT=/w/widget \
             -e CBM_CACHE_DIR=/home/vscode/.tehas-cache -e GIT_CONFIG_COUNT=4 \
             -e GIT_CONFIG_KEY_0=credential.https://github.com.helper -e GIT_CONFIG_VALUE_0= \
             -e GIT_CONFIG_KEY_1=credential.https://github.com.helper",
        );
        e.extend([
            "-e".to_string(),
            format!("GIT_CONFIG_VALUE_1={CREDENTIAL_HELPER} https://github.com"),
        ]);
        e.extend(words("-e GIT_CONFIG_KEY_2=user.name"));
        e.extend(["-e", "GIT_CONFIG_VALUE_2=A Bot"].map(String::from));
        e.extend(words(
            "-e GIT_CONFIG_KEY_3=user.email -e GIT_CONFIG_VALUE_3=bot@example.com \
             -e GIT_TERMINAL_PROMPT=0 -e PI_ENSEMBLE_SUBAGENT_MODEL -e TEHAS_MODEL_KEY_MAIN",
        ));
        e
    }

    /// The name of the variable that once carried the token into a container
    /// stands in no kind's list: no agent process of any kind holds a GitHub
    /// token in its environment, and no `-e` option names it.
    #[test]
    fn no_kind_is_given_the_token_by_name() {
        for kind in [Kind::Cycle, Kind::Turn, Kind::Session] {
            let env = env_of(kind);
            for (i, w) in env.iter().enumerate() {
                if w == "-e" {
                    let name = env.get(i + 1).expect("a value after -e");
                    let name = name.split_once('=').map_or(name.as_str(), |(n, _)| n);
                    assert_ne!(name, "GH_TOKEN", "{kind:?}");
                }
            }
        }
    }

    #[test]
    fn a_cycle_and_a_turn_are_given_the_same_list_first_to_last() {
        let want = shared_env();
        assert_eq!(env_of(Kind::Cycle), want);
        assert_eq!(env_of(Kind::Turn), want);
    }

    /// The helper git is handed is the installed one of the image, asked with
    /// the one origin of the vetted entry: the helper of
    /// [`CREDENTIAL_HELPER`] answers from the two files of [`ADAPTER_DIR`]
    /// alone, for that origin and no other.
    #[test]
    fn the_helper_is_the_installed_one_asked_with_the_one_origin() {
        let env = env_of(Kind::Cycle);
        assert_eq!(env_word(&env, "GIT_CONFIG_KEY_0"), Some(HELPER_KEY));
        assert_eq!(env_word(&env, "GIT_CONFIG_VALUE_0"), Some(""));
        assert_eq!(env_word(&env, "GIT_CONFIG_KEY_1"), Some(HELPER_KEY));
        assert_eq!(
            env_word(&env, "GIT_CONFIG_VALUE_1"),
            Some(&format!("{CREDENTIAL_HELPER} {}", adapter_origin().unwrap())[..])
        );
    }

    /// `gh` is tehas-forge in a cycle's and a planning turn's container where
    /// the start chose it, by the one variable, and in no session's. No list of
    /// [`env_options`] names the variable.
    #[test]
    fn a_cycle_and_a_turn_alone_are_given_tehas_forge_as_gh() {
        let one = words("-e TEHAS_GH=forge");
        for (kind, want) in [
            (Kind::Cycle, one.clone()),
            (Kind::Turn, one),
            (Kind::Session, vec![]),
        ] {
            assert_eq!(gh_options(kind, Gh::Forge), want, "{kind:?}");
            assert_eq!(gh_options(kind, Gh::Kit), [""; 0], "{kind:?}");
            for read_only in [false, true] {
                let env = env_in(kind, read_only);
                assert!(!env.iter().any(|w| w.starts_with("TEHAS_GH")), "{kind:?}");
            }
        }
    }

    /// The question of an image's `gh`, answered by the very words in a shell of
    /// this machine: the switch where `gh` leads to it, none where it is not
    /// there, and another program that stands before it.
    #[test]
    fn an_image_says_what_its_gh_is() {
        use std::os::unix::fs::symlink;
        let d = crate::testdir::TestDir::new("image-gh");
        let (switch, own, gh) = (d.join("switch"), d.join("front/gh"), d.join("bin/gh"));
        let dir = |of: &std::path::Path| of.parent().unwrap().to_path_buf();
        let words = gh_present("tehas/sandbox:t1");
        assert_eq!(
            words[2..8],
            words_of("--pull=never --rm --entrypoint sh tehas/sandbox:t1 -c")
        );
        let script = words[8].replace(GH_SWITCH, &switch.display().to_string());
        let asked = || {
            let (own, gh) = (dir(&own), dir(&gh));
            let path = format!("{}:{}:/usr/bin:/bin", own.display(), gh.display());
            let mut sh = Command::new("/bin/sh");
            sh.args(["-c", &script]).env("PATH", path);
            sh.status().unwrap().code().unwrap()
        };
        fs::create_dir_all(dir(&own)).unwrap();
        fs::create_dir_all(dir(&gh)).unwrap();
        assert_eq!(asked(), 3);
        crate::testing::write_exe(&switch, "#!/bin/sh\n").unwrap();
        symlink(&switch, &gh).unwrap();
        assert_eq!(asked(), 0);
        crate::testing::write_exe(&own, "#!/bin/sh\n").unwrap();
        assert_eq!(asked(), 4);
        // A layer that replaced the link itself.
        fs::remove_file(&own).unwrap();
        fs::remove_file(&gh).unwrap();
        crate::testing::write_exe(&gh, "#!/bin/sh\n").unwrap();
        assert_eq!(asked(), 4);
    }

    fn words_of(text: &str) -> Vec<String> {
        text.split(' ').map(String::from).collect()
    }

    /// The origin is the one the release's vetted entry names, read the light
    /// way: pin, default entries, entry, git root, its trailing slash gone.
    #[test]
    fn the_origin_is_the_one_the_vetted_entry_names() {
        assert_eq!(adapter_origin().unwrap(), "https://github.com");
    }

    /// Each hold names its own cause: a pin that does not read, entries that
    /// do not take, and an entry that names no git root. A start refused this
    /// way says why, and git never runs with no origin.
    #[test]
    fn each_hold_of_the_origin_names_its_cause() {
        let why = origin_of("not a pin", DEFAULT_ENTRIES).unwrap_err();
        assert!(why.contains("pin does not read"), "{why}");
        let why = origin_of(ADAPTER_PIN, b"not entries").unwrap_err();
        assert!(why.contains("entries do not read"), "{why}");
        // The release's own entries with the git root taken off the adapter
        // entry: no origin to ask with, so the start is held.
        let mut doc: serde_json::Value = serde_json::from_slice(DEFAULT_ENTRIES).unwrap();
        let entries = doc["entries"].as_array_mut().unwrap();
        let adapter = entries
            .iter_mut()
            .find(|e| e["entry"]["git_root"].is_string())
            .expect("the default adapter entry");
        adapter["entry"]["git_root"] = serde_json::Value::Null;
        let why = origin_of(ADAPTER_PIN, &serde_json::to_vec(&doc).unwrap()).unwrap_err();
        assert!(why.contains("names no git root"), "{why}");
    }

    /// The settle time is the vetted entry's, as the release's own names it.
    /// One that names none, and entries or a pin that do not read, give the
    /// longest: too short a time makes a write twice.
    #[test]
    fn the_settle_time_is_the_entrys_and_the_longest_where_none_is_said() {
        let mut doc: serde_json::Value = serde_json::from_slice(DEFAULT_ENTRIES).unwrap();
        let mut with = |n: serde_json::Value| {
            for e in doc["entries"].as_array_mut().unwrap() {
                e["entry"]["settle_seconds"] = n.clone();
            }
            settle_seconds_of(ADAPTER_PIN, &serde_json::to_vec(&doc).unwrap())
        };
        assert_eq!(with(60.into()), 60);
        assert_eq!(with(serde_json::Value::Null), 600);
        assert_eq!(with(601.into()), 600, "an entry that is refused");
        assert_eq!(settle_seconds_of("not a pin", DEFAULT_ENTRIES), 600);
        assert_eq!(settle_seconds_of(ADAPTER_PIN, b"not entries"), 600);
    }

    #[test]
    fn the_review_loops_kind_left_with_the_loop() {
        assert_eq!(Kind::parse("review"), None);
    }

    #[test]
    fn the_product_wikis_kind_left_with_the_wiki() {
        assert_eq!(Kind::parse("wiki"), None);
    }

    #[test]
    fn a_session_is_given_its_build_output_last() {
        let mut want = shared_env();
        want.extend(words("-e CARGO_TARGET_DIR=/home/vscode/.tehas-target"));
        assert_eq!(env_of(Kind::Session), want);
    }

    #[test]
    fn a_login_names_a_token_directory_only_as_tehas_folds_it() {
        for good in ["alice", "a-b", "x1", &"a".repeat(39)] {
            assert!(caller_login_ok(good), "{good}");
        }
        for bad in [
            "",
            "Alice",
            "-a",
            "a/b",
            "../a",
            ".",
            "a.b",
            "a b",
            "a_b",
            &"a".repeat(40),
        ] {
            assert!(!caller_login_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn only_a_session_reads_a_callers_token_and_from_its_logins_directory() {
        assert_eq!(
            token_source(Kind::Session, "/h", Token::Caller("alice")),
            Ok(Some("/h/state/adapter-logins/alice".to_string()))
        );
        for kind in [Kind::Cycle, Kind::Turn] {
            assert_eq!(
                token_source(kind, "/h", Token::Caller("alice")),
                Err("tehas: only a session is given a caller's token".to_string()),
                "{kind:?}"
            );
        }
        for bad in ["Alice", "../alice", "a/b", ""] {
            assert!(token_source(Kind::Session, "/h", Token::Caller(bad)).is_err());
        }
        assert_eq!(
            token_source(Kind::Session, "/h", Token::App),
            Ok(Some("/h/state/adapter-session".to_string()))
        );
        assert_eq!(
            token_source(Kind::Cycle, "/h", Token::App),
            Ok(Some("/h/state/adapter-cycle".to_string()))
        );
    }

    /// The push check signs from the two files of [`ADAPTER_DIR`] as a
    /// cycle's git does: the credential folder is mounted there read-only,
    /// beside the workspace mount, and no `-e` option of the check names the
    /// variable that once carried a token.
    #[test]
    fn the_push_check_is_given_the_credential_folder_read_only_and_no_token_name() {
        let none: [String; 0] = [];
        let w = push_check(
            &none,
            "1000",
            &env_of(Kind::Cycle),
            &none,
            &CheckMounts {
                tree: "/w/widget",
                host: "/host/tree",
                credentials: "/h/state/adapter-cycle",
            },
            "img",
        );
        // The mount stands beside the workspace mount, and read-only.
        let at = w.iter().position(|x| x == "-v").unwrap();
        assert_eq!(w[at + 1], "/host/tree:/w/widget");
        assert_eq!(w[at + 2], "-v");
        assert_eq!(w[at + 3], "/h/state/adapter-cycle:/run/tehas/adapter:ro");
        assert!(w[at + 3].ends_with(":ro"));
        for (i, word) in w.iter().enumerate() {
            if word == "-e" {
                let name = w.get(i + 1).unwrap();
                let name = name.split_once('=').map_or(name.as_str(), |(n, _)| n);
                assert_ne!(name, "GH_TOKEN", "{w:?}");
            }
        }
        // The check is git pushing a dry run, as it was.
        assert_eq!(
            w[w.len() - 6..],
            words("git img push --dry-run origin HEAD:refs/heads/tehas-preflight")[..]
        );
    }

    /// Every word of the container that reads a kept workspace, in its order.
    /// A word more or less is a change of what an untrusted folder is read in.
    #[test]
    fn the_reader_of_a_kept_workspace_is_given_that_folder_to_read_and_nothing_else() {
        let run = SendRun {
            name: "tehas-finish-7-41",
            user: "1000:1001",
            workspace: "/h/work/a b-7",
            image: "img",
            seconds: 60,
        };
        let got = send_run(&run, &["-c", "a.b=*", "upload-pack"]);
        let want = [
            crate::testing::DOCKER_BIN,
            "run",
            "--pull=never",
            "--rm",
            "-i",
            "--name",
            "tehas-finish-7-41",
            "--network",
            "none",
            "--read-only",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges:true",
            "--pids-limit",
            "64",
            "--memory",
            "1024m",
            "--memory-swap",
            "1024m",
            "--log-driver",
            "none",
            "--user",
            "1000:1001",
            "-e",
            "HOME=/home/vscode",
            "-e",
            "GIT_NO_LAZY_FETCH=1",
            "-e",
            "LC_ALL=C",
            "-v",
            "/h/work/a b-7:/h/work/a b-7:ro",
            "--entrypoint",
            "timeout",
            "img",
            "-k",
            "10",
            "60",
            crate::testing::GIT_BIN,
            "-c",
            "a.b=*",
            "upload-pack",
        ];
        assert_eq!(got, want);
    }

    const PATHS: Paths = Paths {
        tree: "/in",
        host: "/out",
        state: "/s",
        runs: "/r",
    };

    const EIGHT: &str = "-v /out:/in -v /s/cache:/home/vscode/.tehas-cache \
        -v /s/memory:/home/vscode/.vipune -v /s/sessions:/home/vscode/.pi/agent/sessions \
        -v /r:/home/vscode/.pi/agent/ensemble-runs \
        -v /s/models.json:/home/vscode/.pi/agent/models.json:ro \
        -v /a/mcp.json:/home/vscode/.pi/agent/mcp.json:ro \
        -v /a/settings.json:/home/vscode/.pi/agent/settings.json:ro";

    /// The folder of forge.sock, from the container's own state, read-only:
    /// every kind has it, after the shared list and the token folder.
    const FORGE: &str = "-v /s/forge:/run/tehas/forge:ro";

    #[test]
    fn a_turn_has_the_eight_mounts_and_its_forge_folder_in_order() {
        assert_eq!(
            mount_options(Kind::Turn, &PATHS, "/a", None),
            words(&format!("{EIGHT} {FORGE}"))
        );
    }

    /// A cycle's two mounts of its own, the forge folder read-only and then
    /// the relay, as they follow the shared list and the token folder.
    const CYCLE_OWN: &str = "-v /s/forge:/run/tehas/forge:ro -v /s/relay:/run/tehas/relay";

    #[test]
    fn only_a_cycle_has_the_relay_and_it_is_its_own_state() {
        assert_eq!(
            mount_options(Kind::Cycle, &PATHS, "/a", None),
            words(&format!("{EIGHT} {CYCLE_OWN}"))
        );
        for kind in [Kind::Turn, Kind::Session] {
            let all = mount_options(kind, &PATHS, "/a", Some("/g")).join(" ");
            assert!(!all.contains("relay"), "{kind:?}");
        }
    }

    #[test]
    fn a_token_directory_is_read_only() {
        let want = format!("{EIGHT} -v /g:/run/tehas/adapter:ro");
        assert_eq!(
            mount_options(Kind::Turn, &PATHS, "/a", Some("/g")),
            words(&format!("{want} {FORGE}"))
        );
        assert_eq!(
            mount_options(Kind::Cycle, &PATHS, "/a", Some("/g")),
            words(&format!("{want} {CYCLE_OWN}"))
        );
    }

    /// Every kind's container is given the folder of forge.sock once, from
    /// its own state, read-only, after the token folder and before a cycle's
    /// relay and a session's build output.
    #[test]
    fn every_kind_has_its_forge_folder_once_read_only_before_its_own() {
        let own = [
            (Kind::Cycle, " -v /s/relay:/run/tehas/relay"),
            (Kind::Turn, ""),
            (Kind::Session, " -v /s/target:/home/vscode/.tehas-target"),
        ];
        for (kind, app) in own
            .iter()
            .flat_map(|&(kind, _)| [(kind, None), (kind, Some("/g"))])
        {
            let all = mount_options(kind, &PATHS, "/a", app);
            let at: Vec<usize> = (0..all.len())
                .filter(|&i| all[i].ends_with(":/run/tehas/forge:ro"))
                .collect();
            assert_eq!(at.len(), 1, "{all:?}");
            let i = at[0];
            assert_eq!(all[i], "/s/forge:/run/tehas/forge:ro");
            assert_eq!(all[i - 1], "-v");
            if let Some(token) = all
                .iter()
                .position(|w| w.ends_with(":/run/tehas/adapter:ro"))
            {
                assert!(token < i, "{all:?}");
            }
            let tail = own.iter().find(|(k, _)| *k == kind).expect("a kind").1;
            assert_eq!(
                &all[i..],
                &words(&format!("/s/forge:/run/tehas/forge:ro{tail}"))[..],
                "{kind:?}"
            );
        }
        assert_eq!(FORGE_DIR, "/run/tehas/forge");
        assert_eq!(FORGE_SOCKET, "forge.sock");
    }

    /// The forge folder is made 0700 by a cycle's prepared mounts, and made
    /// so again where it stands wider; a link in its place is refused.
    #[test]
    fn a_cycles_prepared_mounts_make_the_forge_folder_0700() {
        use std::os::unix::fs::PermissionsExt;
        let d = crate::testdir::TestDir::new("sandbox-forge-dir");
        let dir = d.join("forge");
        let dir = dir.to_string_lossy().into_owned();
        forge_dir(&dir).expect("made");
        let mode = |p: &str| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        forge_dir(&dir).expect("made again");
        assert_eq!(mode(&dir), 0o700);
        let link = d.join("link");
        std::os::unix::fs::symlink(d.join("elsewhere"), &link).unwrap();
        let link = link.to_string_lossy().into_owned();
        assert!(forge_dir(&link).is_err());
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(!d.join("elsewhere").exists());
    }

    /// The folder of a token is mounted once, at the place the helper and the
    /// kit's gh read: no container is given it at a second one.
    #[test]
    fn a_token_directory_is_mounted_at_one_place_alone() {
        for kind in [Kind::Cycle, Kind::Turn, Kind::Session] {
            let all = mount_options(kind, &PATHS, "/a", Some("/g"));
            let of: Vec<_> = all.iter().filter(|w| w.starts_with("/g:")).collect();
            assert_eq!(of, [&format!("/g:{ADAPTER_DIR}:ro")], "{kind:?}");
        }
    }

    #[test]
    fn a_container_reads_a_narrowed_token_never_the_apps() {
        assert_eq!(Kind::Cycle.app_dir(), Some(TokenDir::Cycle.relative()));
        assert_eq!(Kind::Turn.app_dir(), Some(TokenDir::Session.relative()));
        assert_eq!(Kind::Session.app_dir(), Some(TokenDir::Session.relative()));
        for kind in [Kind::Cycle, Kind::Turn, Kind::Session] {
            assert_ne!(kind.app_dir(), Some(TokenDir::App.relative()), "{kind:?}");
            assert_ne!(kind.app_dir(), Some(TokenDir::Lend.relative()), "{kind:?}");
        }
    }

    /// The token the supervisor lends its own calls stays on the host: no
    /// mount of a cycle, a turn or a session, on a person's token too, is
    /// `state/adapter-lend`, a folder in it or a folder above it.
    #[test]
    fn the_lends_folder_is_in_no_containers_mounts() {
        use std::path::Path;
        let lend = Home::of_text("/h").token_dir(TokenDir::Lend);
        assert_eq!(lend, Path::new("/h/state/adapter-lend"));
        for (kind, token) in [
            (Kind::Cycle, Token::App),
            (Kind::Turn, Token::App),
            (Kind::Session, Token::App),
            (Kind::Session, Token::Caller("pat")),
        ] {
            let app = token_source(kind, "/h", token).expect("a folder");
            let all = mount_options(kind, &PATHS, "/h/agent", app.as_deref());
            let sources: Vec<&Path> = all
                .iter()
                .filter(|w| *w != "-v")
                .filter_map(|w| w.split_once(':'))
                .map(|(from, _)| Path::new(from))
                .collect();
            assert!(sources.contains(&Path::new(app.as_deref().expect("a token"))));
            for from in sources {
                assert!(
                    !from.starts_with(&lend) && !lend.starts_with(from),
                    "{kind:?} is given {}",
                    from.display()
                );
            }
        }
    }

    #[test]
    fn a_sessions_build_output_comes_after_the_shared_list() {
        let want = format!(
            "{EIGHT} -v /g:/run/tehas/adapter:ro {FORGE} -v /s/target:/home/vscode/.tehas-target"
        );
        assert_eq!(
            mount_options(Kind::Session, &PATHS, "/a", Some("/g")),
            words(&want)
        );
    }

    #[test]
    fn nothing_that_controls_the_host_is_in_any_list() {
        for kind in [Kind::Cycle, Kind::Turn, Kind::Session] {
            let mut all = env_of(kind);
            all.extend(mount_options(kind, &PATHS, "/a", Some("/g")));
            let all = all.join(" ");
            for word in ["docker.sock", ".ssh", ".config/tehas", "--privileged"] {
                assert!(!all.contains(word), "{kind:?} has {word}");
            }
            // Only the folder of the supervisor's socket is named, never a
            // socket of the host, nor the marks and the folder by which a
            // program of the host finds the adapter host's sockets.
            for word in [
                FORGE_SOCKET,
                "cycle.sock",
                "console.sock",
                "TEHAS_CYCLE_MARK",
                "TEHAS_DISPATCH_MARK",
                "TEHAS_ADAPTER_SOCK_DIR",
                "TOKEN",
            ] {
                assert!(!all.contains(word), "{kind:?} has {word}");
            }
        }
    }

    #[test]
    fn the_seed_leaves_out_the_logs_and_what_a_stopped_run_left() {
        let at = crate::testdir::TestDir::new("sandbox-seed");
        let index = at.join("index");
        fs::create_dir_all(index.join("logs")).unwrap();
        for f in ["widget.db", "widget.db.stage.1", "other.tmp", "_config.db"] {
            fs::write(index.join(f), "x").unwrap();
        }
        let state = at.join("container").display().to_string();
        assert!(seed(&state, &index.display().to_string()));
        let mut got: Vec<String> = fs::read_dir(format!("{state}/cache"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        got.sort();
        assert_eq!(got, ["_config.db", "widget.db"]);
        assert!(seed(&state, &at.join("no-index").display().to_string()));
    }

    #[test]
    fn host_aliases_are_one_option_each() {
        assert_eq!(
            hosts("models:192.0.2.9,,b:192.0.2.10,v6:2001:db8::1,gw:host-gateway").unwrap(),
            [
                "--add-host=models:192.0.2.9",
                "--add-host=b:192.0.2.10",
                "--add-host=v6:2001:db8::1",
                "--add-host=gw:host-gateway"
            ]
        );
        // The two other forms Docker takes: `name=address`, and an IPv6
        // address in brackets.
        assert_eq!(
            hosts("a=192.0.2.9,b:[2001:db8::1],c=[2001:db8::2]").unwrap(),
            [
                "--add-host=a=192.0.2.9",
                "--add-host=b:[2001:db8::1]",
                "--add-host=c=[2001:db8::2]"
            ]
        );
        assert!(hosts("").unwrap().is_empty());
    }

    #[test]
    fn a_host_alias_that_is_no_name_and_address_is_refused() {
        for bad in [
            "models:192.0.2.8 extra",
            "models:192.0.2.8 --cap-add=SYS_ADMIN",
            "models",
            ":192.0.2.8",
            "models:",
            "models:999.0.2.8",
            "-models:192.0.2.8",
            "mod els:192.0.2.8",
            "models:192.0.2.8\nb:192.0.2.9",
            "models:example.org",
            "models:[192.0.2.8]",
            "models:[2001:db8::1",
            "models=",
            "=192.0.2.8",
        ] {
            assert_eq!(hosts(bad), Err(ALIASES_WHY.to_string()), "{bad}");
            assert!(network(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_security_options_are_the_ten_documented_words() {
        assert_eq!(
            security(2048).unwrap(),
            words(
                "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER \
                 --security-opt no-new-privileges:true \
                 --tmpfs /tmp:rw,exec,nosuid,nodev,size=1024m,mode=1777"
            )
        );
    }

    #[test]
    fn what_security_and_the_limits_make_is_the_one_shape_that_passes() {
        let fourteen = words(
            "--cgroup-parent tehas.slice --memory 2048m --memory-swap 2048m \
             --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024",
        );
        for ceiling in [10, 2048, 5478, 999_999_999] {
            assert_eq!(
                shape(&fourteen, &security(ceiling).unwrap()),
                Ok(()),
                "{ceiling}"
            );
        }
        let ten = security(2048).unwrap();
        for bad in [
            "",
            "--cgroup-parent tehas.slice --memory 2048m",
            "--cgroup-parent other.slice --memory 2048m --memory-swap 2048m \
             --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024",
            "--memory 2048m --cgroup-parent tehas.slice --memory-swap 2048m \
             --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024",
        ] {
            assert_eq!(shape(&words(bad), &ten), Err(Misshaped::Limits), "{bad}");
        }
        let lead = "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER \
                    --security-opt no-new-privileges:true --tmpfs";
        for bad in [
            String::new(),
            "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER \
             --security-opt no-new-privileges:true"
                .to_string(),
            "--cap-drop NET_RAW --cap-add CHOWN --cap-add FOWNER \
             --security-opt no-new-privileges:true \
             --tmpfs /tmp:rw,exec,nosuid,nodev,size=1024m,mode=1777"
                .to_string(),
            format!("{lead} /tmp:rw"),
            format!("{lead} /tmp:rw,exec,size=1024m,mode=1777"),
            format!("{lead} /tmp:rw,exec,nosuid,nodev,size=0m,mode=1777"),
            format!("{lead} /tmp:rw,exec,nosuid,nodev,size=01024m,mode=1777"),
            format!("{lead} /tmp:rw,exec,nosuid,nodev,size=12xm,mode=1777"),
            format!("{lead} /tmp:rw,exec,nosuid,nodev,size=m,mode=1777"),
            format!("{lead} /tmp:rw,exec,nosuid,nodev,size=1024m,mode=1777 --privileged"),
        ] {
            assert_eq!(
                shape(&fourteen, &words(&bad)),
                Err(Misshaped::Security),
                "{bad}"
            );
        }
    }

    // From test/work_caps_test.sh.
    #[test]
    fn the_tmp_tmpfs_is_half_the_ceiling_and_no_ceiling_gives_no_options() {
        for (ceiling, size) in [(2048, "1024m"), (5478, "2739m"), (10, "5m")] {
            let sec = security(ceiling).unwrap();
            assert!(sec[9].contains(&format!("size={size},")), "{ceiling}");
        }
        for ceiling in [0, 1, 9, 1_000_000_000] {
            assert_eq!(security(ceiling), None);
        }
    }

    fn host(max: &str) -> slice::Reading {
        slice::Reading {
            show: Some(slice::Show {
                fragment_path: "/etc/tehas.slice".into(),
                active_state: "active".into(),
                memory_max: max.into(),
            }),
            docker: Some("systemd 2".into()),
            controllers: Some("cpu memory pids".into()),
            cpus: Some("16".into()),
            root: "/sys/fs/cgroup".into(),
            ..slice::Reading::default()
        }
    }

    fn load() -> Load {
        Load {
            reserve: "2g".into(),
            containers: "4".into(),
            cycles: "4".into(),
            ..Load::default()
        }
    }

    #[test]
    fn a_good_host_gives_fourteen_words_and_ten() {
        let t = take(&host("8589934592"), &load(), "tehas work", "a cycle").unwrap();
        assert_eq!(t.limits.len(), 14);
        assert_eq!(t.limits[1], "tehas.slice");
        assert_eq!(t.limits[3], "2048m");
        assert_eq!(t.security.len(), 10);
        assert!(t.security[9].contains("size=1024m,"));
    }

    #[test]
    fn a_slice_that_cannot_be_used_says_why_after_the_command() {
        let mut r = host("8589934592");
        r.show = None;
        assert_eq!(
            take(&r, &load(), "tehas work", "a cycle"),
            Err("tehas work: systemctl gave no answer".to_string())
        );
    }

    #[test]
    fn a_concurrency_that_is_no_number_starts_nothing() {
        let mut l = load();
        l.cycles = String::new();
        assert_eq!(
            take(&host("8589934592"), &l, "tehas plan", "a turn"),
            Err("tehas plan: the container limits could not be made, not starting".to_string())
        );
    }

    #[test]
    fn a_ceiling_under_ten_mib_starts_nothing() {
        let mut l = load();
        l.reserve = "6m".into();
        assert_eq!(
            take(&host("33554432"), &l, "tehas plan", "a turn"),
            Err(
                "tehas plan: tehas_sandbox_security gave 0 words, wants 0: not starting a turn"
                    .to_string()
            )
        );
    }

    /// The one reading of the caps wait, every row of its table: unset
    /// waits the default; one to four plain digits without a leading zero
    /// wait that many seconds; anything else set, empty and bytes that are
    /// no text included, is refused with the shape it accepts.
    #[test]
    fn caps_wait_reads_its_one_shape() {
        use std::os::unix::ffi::OsStringExt;
        let shape = Err(CAPS_WAIT_SHAPE);
        std::env::remove_var("TEHAS_CAPS_WAIT");
        assert_eq!(caps_wait(), Ok(120), "unset waits the default");
        std::env::set_var(
            "TEHAS_CAPS_WAIT",
            std::ffi::OsString::from_vec(vec![0xff, 0xfe]),
        );
        assert_eq!(caps_wait(), shape, "bytes that are no text are refused");
        for (given, want) in [
            ("1", Ok(1)),
            ("5", Ok(5)),
            ("9999", Ok(9999)),
            ("", shape),
            ("0", shape),
            ("007", shape),
            ("0123", shape),
            ("-3", shape),
            ("abc", shape),
            ("+5", shape),
            ("999999999999", shape),
            ("5s", shape),
            ("100ms", shape),
            (" 5 ", shape),
            ("1.5", shape),
            ("10000", shape),
        ] {
            std::env::set_var("TEHAS_CAPS_WAIT", given);
            assert_eq!(caps_wait(), want, "{given:?}");
        }
        std::env::remove_var("TEHAS_CAPS_WAIT");
    }
}
