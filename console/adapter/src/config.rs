//! What the adapter host needs to start, read once and fail closed: the
//! socket directory it binds, the component it runs, the spool of the
//! fetch-only run, and the peer every served connection must show (10.5).
//!
//! Nothing but the instance's repository and its upstream comes of a
//! person's settings. On the host every name is what
//! the instance's bootstrap made: the process runs as `tehas-ad-` and the
//! id it carries names its run directory under `/var/lib/tehas`, the
//! record under `/etc/tehas/instances` names the instance directory, and
//! the unit's rendered [`LOGIN_UID`] names the login user whose callers it
//! serves. The host asks the instance directory nothing, and the settings
//! it holds: the unit's home hides both, so a stat of either could only
//! ever stop the host. The four internal names below that
//! stand in for paths ([`SOCK_DIR`], [`INSTANCE_RECORD`], [`COMPONENT`]
//! and [`RUN`]) exist for a test or a development run to stand in for the
//! bootstrap layout; the units set none of them, and the host's unit
//! reads no environment file (10.5). [`LOGIN_UID`] is the fifth name and
//! the one the instance's unit renders in: without it the host has no
//! callers to serve. The host reads four settings from its environment,
//! the `Environment=` lines of its unit: the instance's repository,
//! `TEHAS_REPO`, which the route table's calls name, so a host with a
//! table and no repository holds the adapter; the upstream every
//! request leaves through, `TEHAS_ADAPTER_UPSTREAM`, with its pinned keys,
//! `TEHAS_ADAPTER_UPSTREAM_SPKI` (`egress::config`); and the uids that
//! the agent's own socket admits, [`AGENT_UID`], which the unit of
//! the rows that have one renders in, and whose absence leaves the host
//! with no agent socket. It reads two
//! credentials, the upstream's client certificate and its key, from the
//! directory systemd loads them into, `CREDENTIALS_DIRECTORY`, on the
//! upstream path alone. A setting of the upstream path that is no UTF-8,
//! or one that does not read, stops the host: never read as unset, which
//! is the direct path. The host never reads the login user's home: the
//! settings, the state store and the keys live there, and the unit hides
//! it besides.
//!
//! The child host reads none of these names: [`child`] makes its config
//! from its arguments alone (design DS4 3.2), and the child refuses to
//! run with any of them in its environment.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::peer::Peer;

mod sock_dir_laws;

/// The directory whose sockets the host binds: the same operator name the
/// callers take their sockets from (`operator::SOCK_DIR`). The unit sets
/// none: the host answers for its own instance, and a test gives a
/// directory of its own.
pub const SOCK_DIR: &str = "TEHAS_ADAPTER_SOCK_DIR";
/// The record of the instance id, in place of `/etc/tehas/instances/<id>`.
pub const INSTANCE_RECORD: &str = "TEHAS_ADAPTER_INSTANCE_RECORD";
/// The adapter component, in place of the one beside the program.
pub const COMPONENT: &str = "TEHAS_ADAPTER_COMPONENT";
/// The run directory, in place of `/var/lib/tehas/<id>`.
pub const RUN: &str = "TEHAS_ADAPTER_RUN";
/// The uid of the instance's login user, which the instance's unit renders
/// in: the host runs as its own user, with the home and the instance
/// directory hidden, so this, and not a stat of either, names its callers.
pub const LOGIN_UID: &str = "TEHAS_ADAPTER_LOGIN_UID";
/// The uid of the agent that has a socket of its own, `agent.sock`,
/// which the unit of the rows that have one renders in: the host admits
/// that uid on the agent's socket alone, and binds the socket nowhere
/// else and not at all when the setting is absent. It may name up to
/// [`MAX_AGENT_UIDS`] uids, one space between two: the socket admits each.
///
/// The host does not know `TEHAS_READ_ONLY`: the factory's own programs
/// hold it, so an agent that writes its own frames to this socket can
/// write from a read-only instance. A uid may be the login user's own
/// only where `/etc/group` does not list that user in `tehas-<id>`, the
/// group the other sockets ask for; `bootstrap.sh plugins` lists it, so an
/// instance it made gives the agent a uid of its own.
pub const AGENT_UID: &str = "TEHAS_ADAPTER_AGENT_UID";
/// The most uids [`AGENT_UID`] may name: far past the users of one host,
/// and short enough that a list pasted in by mistake stops the host.
///
/// It is no count of connections. All the uids share the
/// [`MAX_AGENT`](tehas_adapter_api::sockets::MAX_AGENT) connections the
/// socket holds at once, and one user may hold them all. A caller past
/// them does not wait: its connection is closed unread, which it reads as
/// a host that is not there.
pub const MAX_AGENT_UIDS: usize = 64;

/// Where the instance records live on a host.
const RECORDS: &str = "/etc/tehas/instances";
/// Where the run directories of the instances live on a host.
const RUNS: &str = "/var/lib/tehas";
/// The prefix of the adapter host's own user name.
const USER_PREFIX: &str = "tehas-ad-";
/// The instance's repository: the existing setting of that name, the one
/// the route table's calls name (10.3: the repository is the host's).
const REPO: &str = "TEHAS_REPO";
/// The upstream every request leaves through (`egress::config`).
const UPSTREAM: &str = "TEHAS_ADAPTER_UPSTREAM";
/// The upstream's pinned keys (`egress::config`).
const UPSTREAM_SPKI: &str = "TEHAS_ADAPTER_UPSTREAM_SPKI";

/// What the host was told to be: every path it touches, and the peer it
/// serves. The `load` of it makes no change anywhere.
#[derive(Clone, Debug)]
pub struct Config {
    /// The id of this instance, the eight hex digits the record names it
    /// by.
    pub id: String,
    /// The directory of the five caller sockets, which the host binds.
    pub sock_dir: PathBuf,
    /// The adapter's component, beside the program on a host.
    pub component: PathBuf,
    /// The instance's run directory: `fetch` and `staged` live in it.
    pub run: PathBuf,
    /// The peer every served connection must show.
    pub peer: Peer,
    /// The `/etc/group` text the peer check reads the instance's group
    /// from.
    pub group_text: String,
    /// The instance's repository, `owner/name`: the existing setting
    /// `TEHAS_REPO`, as the host's environment gives it, trimmed. None
    /// where it is not given; the host then holds an adapter whose route
    /// table is installed (`host::Runtime::open`).
    pub repo: Option<String>,
    /// The upstream every request leaves through, as its settings name it;
    /// None on the direct path.
    pub upstream: Option<crate::egress::config::Upstream>,
    /// Whether this host is the one the instance's settings row names:
    /// the setting `TEHAS_ADAPTER_FOR`, which the unit of the settings
    /// row's host writes with the single word `files`. The settings
    /// row's host alone takes a `for` project on a credential call, on
    /// `app` and on a `files` mint alone (tehas-app/tehas-factory#5179).
    pub settings_row: bool,
    /// The agent's own socket, Some where the unit names the agent's uid
    /// ([`AGENT_UID`]) and None where it does not: unset, the host binds
    /// no agent socket anywhere.
    pub agent: Option<Agent>,
}

/// The agent's own socket, as the unit's [`AGENT_UID`] names it: the uids
/// it admits alone, and the folder of its own it stands in, beside the
/// socket folder and not in it, so the agent never sees the five.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    /// The uids the socket admits, and root beside them: no other account.
    pub uids: Vec<u32>,
    /// The folder the socket is bound in: `agent` under the run
    /// directory, the sibling of the socket folder.
    pub dir: PathBuf,
}

/// The user of the uid `uid`, as `/etc/passwd` text gives it: the name
/// of its row.
pub fn user_of(passwd: &str, uid: u32) -> Option<String> {
    for line in passwd.lines() {
        let cells: Vec<&str> = line.split(':').collect();
        if cells.get(2).and_then(|c| c.parse::<u32>().ok()) == Some(uid) {
            return cells.first().map(|name| name.to_string());
        }
    }
    None
}

/// The instance directory the record text names: its first line, trimmed
/// of spaces and tabs, a plain absolute path, as the record's writer
/// keeps it.
pub fn instance_dir(record: &str) -> Option<String> {
    let line = record
        .lines()
        .next()?
        .trim_matches(|c| c == ' ' || c == '\t');
    (!line.is_empty() && line.starts_with('/'))
        .then(|| line.to_string())
        .filter(|path| !path.contains("//") && !path.ends_with('/'))
}

/// The component beside the program, where the unit binds it read-only.
fn component_beside(exe: &Path) -> Option<PathBuf> {
    Some(exe.parent()?.join(tehas_core::features::ADAPTER_COMPONENT))
}

/// The uids `value` names, one space between two: one at least, each once,
/// [`MAX_AGENT_UIDS`] at most. Of several, each is an account of `passwd`;
/// one alone is taken as it is.
fn agent_uids(value: &str, passwd: &str) -> Result<Vec<u32>, String> {
    let words: Vec<&str> = value.trim().split(' ').collect();
    if words.len() > MAX_AGENT_UIDS {
        return Err(format!(
            "the {AGENT_UID} {value} the unit gave names more than {MAX_AGENT_UIDS} uids"
        ));
    }
    let mut uids = Vec::with_capacity(words.len());
    for word in &words {
        if word.is_empty() && words.len() > 1 {
            return Err(format!(
                "the {AGENT_UID} {value} the unit gave has an empty place: one space stands between two uids"
            ));
        }
        // One word is told as the unit gave it, a word of a list alone.
        let told = if words.len() == 1 { value } else { word };
        let uid = word.parse::<u32>().map_err(|why| {
            format!("the {AGENT_UID} {told} the unit gave does not read as a uid: {why}")
        })?;
        if uids.contains(&uid) {
            return Err(format!(
                "the {AGENT_UID} {value} the unit gave names the uid {uid} twice"
            ));
        }
        uids.push(uid);
    }
    if uids.len() > 1 {
        if let Some(uid) = uids.iter().find(|uid| user_of(passwd, **uid).is_none()) {
            return Err(format!(
                "the {AGENT_UID} {value} the unit gave names the uid {uid}, which is no account in the passwd"
            ));
        }
    }
    Ok(uids)
}

/// The config of `lookup`, the host running as `own_uid`, with the
/// system's `passwd` and `group` texts given, so the rule is one pure
/// function of what the host sees. Every miss is the host's word of why
/// it stops before it binds, fetches or writes anything (hard rule 2).
pub fn load(
    lookup: &dyn Fn(&str) -> Option<String>,
    own_uid: u32,
    passwd: &str,
    group: &str,
) -> Result<Config, String> {
    let own = user_of(passwd, own_uid)
        .ok_or_else(|| format!("uid {own_uid} is no account in the passwd"))?;
    let derived = own
        .strip_prefix(USER_PREFIX)
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|id| (id.to_string(), PathBuf::from(format!("{RUNS}/{id}/sock"))));
    let (id, sock_dir) = match lookup(SOCK_DIR) {
        Some(dir) if !dir.trim().is_empty() => {
            let dir = PathBuf::from(dir.trim());
            let id = dir
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .filter(|n| !n.is_empty())
                .ok_or_else(|| format!("{} names no instance directory", dir.display()))?
                .to_string();
            (id, dir)
        }
        _ => derived.ok_or_else(|| {
            format!(
                "{own} is no adapter host user (its name must be {USER_PREFIX}<id>) and no {SOCK_DIR} was given"
            )
        })?,
    };
    let record = match lookup(INSTANCE_RECORD) {
        Some(path) if !path.trim().is_empty() => PathBuf::from(path.trim()),
        _ => PathBuf::from(format!("{RECORDS}/{id}")),
    };
    let record_text = std::fs::read_to_string(&record).map_err(|why| {
        format!(
            "the instance record {} does not read: {why}",
            record.display()
        )
    })?;
    instance_dir(&record_text)
        .ok_or_else(|| format!("the instance record {} is malformed", record.display()))?;
    // The login user comes from the unit, not from a stat: its home and the
    // instance directory are hidden from this process, and the settings are
    // in them (10.5). Absent or no number stops the host as a bad record
    // does.
    let login_uid = lookup(LOGIN_UID)
        .ok_or_else(|| format!("no {LOGIN_UID} was given: the instance's unit renders it"))?;
    let login_uid = login_uid.trim().parse::<u32>().map_err(|why| {
        format!("the {LOGIN_UID} {login_uid} the unit gave does not read as a uid: {why}")
    })?;
    let login_name = user_of(passwd, login_uid).ok_or_else(|| {
        format!("the login user {login_uid} the unit gave is no account in the passwd")
    })?;
    let sockets = std::fs::metadata(&sock_dir).map_err(|why| {
        format!(
            "the socket directory {} does not answer: {why}",
            sock_dir.display()
        )
    })?;
    let peer = Peer::Login {
        login_uid,
        login_name,
        group: format!("tehas-{id}"),
        group_gid: sockets.gid(),
    };
    let run = match lookup(RUN) {
        Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir.trim()),
        _ => sock_dir
            .parent()
            .ok_or_else(|| format!("{} has no parent", sock_dir.display()))?
            .to_path_buf(),
    };
    let component = match lookup(COMPONENT) {
        Some(path) if !path.trim().is_empty() => PathBuf::from(path.trim()),
        _ => component_beside(&std::env::current_exe().map_err(|why| {
            format!("the program cannot say where it is, and no {COMPONENT} was given: {why}")
        })?)
        .ok_or_else(|| "the program sits where no component can sit beside it".to_string())?,
    };
    let repo = lookup(REPO)
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty());
    let upstream = crate::egress::config::load(lookup)?;
    // The settings row's host is told by its unit alone, with the one
    // word `files`: any other value stops the host before it binds, and
    // a host not told is not the settings row's.
    let settings_row = match lookup("TEHAS_ADAPTER_FOR") {
        None => false,
        Some(word) if word.trim() == "files" => true,
        Some(word) => {
            return Err(format!(
                "TEHAS_ADAPTER_FOR {word} is no setting of this host"
            ));
        }
    };
    // The agent's own socket is bound where the unit names the agent's
    // uid and nowhere else: unset, the host has no agent socket; a word
    // that is no uid stops the host before it binds, fetches or writes
    // anything, never read as unset (hard rule 2).
    let agent = match lookup(AGENT_UID) {
        None => None,
        Some(word) => Some(Agent {
            uids: agent_uids(&word, passwd)?,
            dir: run.join("agent"),
        }),
    };
    Ok(Config {
        settings_row,
        id,
        sock_dir,
        component,
        run,
        peer,
        group_text: group.to_string(),
        repo,
        upstream,
        agent,
    })
}

/// The words of `tehas-adapter --child`, read from the command line
/// alone (design DS4 3.2): the one socket the child binds, the
/// repositories it serves (each with a folder of its own under `dir`),
/// and the private directory the child made for them.
#[derive(Clone, Debug)]
pub struct ChildArgs {
    /// The one socket the child binds, by the name its caller gave.
    pub socket: tehas_adapter_api::sockets::Socket,
    /// The repositories it was asked for, in the order given.
    pub projects: Vec<tehas_ports::RepoName>,
    /// The directory the child made of its own, mode 700: the folders of
    /// the projects, and the sockets in them, live under it.
    pub dir: PathBuf,
}

/// The config of the child named by `args`, running as `own_uid`. The
/// child reads no setting of the environment and no record of the host:
/// its words are the arguments, its peer is the account that started it,
/// and it names no upstream, so its mint port answers as a host with
/// none does (DS4 3.2, 3.3). The directory must stand: the child made it
/// itself, mode 700, of its own; one it did not make is refused before
/// anything is bound, as [`load`] refuses what it cannot trust.
pub fn child(args: &ChildArgs, own_uid: u32) -> Result<Config, String> {
    if args.projects.is_empty() {
        return Err("no --for was given: the child serves only what it is told".to_string());
    }
    let meta = std::fs::symlink_metadata(&args.dir).map_err(|why| {
        format!(
            "the child's directory {} does not answer: {why}",
            args.dir.display()
        )
    })?;
    if !meta.file_type().is_dir() || meta.uid() != own_uid || meta.mode() & 0o077 != 0 {
        return Err(format!(
            "{} is no directory of the child's own (its own, mode 700)",
            args.dir.display()
        ));
    }
    let component = component_beside(&std::env::current_exe().map_err(|why| {
        format!("the program cannot say where it is, and no component stands beside it: {why}")
    })?)
    .ok_or_else(|| "the program sits where no component can sit beside it".to_string())?;
    // A child of one repository names it to its component, as the
    // service names the instance's; a child asked for more than one
    // names none, and a table that binds the instance word holds. The
    // child's caller starts one child per repository it asks (DS4 3.2).
    let repo = (args.projects.len() == 1).then(|| args.projects[0].as_str().to_string());
    Ok(Config {
        id: "child".to_string(),
        sock_dir: args.dir.clone(),
        component,
        run: args.dir.clone(),
        peer: Peer::Own { uid: own_uid },
        group_text: String::new(),
        repo,
        upstream: None,
        settings_row: false,
        // The child serves the account that started it and its own
        // socket alone: no unit names an agent to a child.
        agent: None,
    })
}

/// [`load`] over the process's environment and the system's own texts.
pub fn from_env(own_uid: u32) -> Result<Config, String> {
    let sock_dir = sock_dir_laws::read(std::env::var_os(SOCK_DIR))?;
    // A setting of the upstream path that is no UTF-8 stops the host: read
    // as unset, it would be the direct path. The agent's uid reads the
    // same way: as unset it would bind no socket, and a host that should
    // hold one would hold none. The credentials' directory is
    // read on the upstream path alone, where one that is no UTF-8 reads as
    // none and stops the host there.
    for name in [UPSTREAM, UPSTREAM_SPKI, AGENT_UID] {
        if let Err(std::env::VarError::NotUnicode(_)) = std::env::var(name) {
            return Err(format!("{name} is not UTF-8"));
        }
    }
    let read = |path: &str| {
        std::fs::read_to_string(path).map_err(|why| format!("{path} does not read: {why}"))
    };
    load(
        &|name| {
            if name == SOCK_DIR {
                sock_dir.clone()
            } else {
                setting(&|n| std::env::var(n).ok(), name)
            }
        },
        own_uid,
        &read("/etc/passwd")?,
        &read("/etc/group")?,
    )
}

/// The setting `name` as the host reads it from its environment, `var`.
/// The upstream and its pinned keys are read as they are, so their own
/// reader refuses a value of spaces alone: read as unset, it would be the
/// direct path. Every other setting of spaces alone is read as unset, but
/// for the socket directory, which [`sock_dir_laws::read`] refuses before.
fn setting(var: &dyn Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    let value = var(name);
    if name == UPSTREAM || name == UPSTREAM_SPKI {
        return value;
    }
    value.filter(|v| !v.trim().is_empty())
}

#[cfg(test)]
mod agent_tests;

#[cfg(test)]
mod child_tests;

#[cfg(test)]
mod env_tests;
