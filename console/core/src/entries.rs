//! The entries of the signed vetted list and of the release's own
//! `api/plugins-default`: their types, their reader and the rules one entry
//! is held to by itself (plugin spec 2.0.0 part 4). What a host accepts and
//! runs of them is `plugin/vetted.rs`, above this. Nothing here reaches the
//! network, the disk or the clock.

use crate::time;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use tehas_plugin_manifest::caps::NAME_MAX;
use tehas_plugin_manifest::shapes::{
    git_host, is_container_host, is_docs, is_git_root, is_kit_name, is_token_prefix, TokenShape,
    SETTLE_SECONDS_MOST,
};
use tehas_plugin_manifest::shown::shown;

/// The serial of the signed list: increasing, and a candidate below the
/// accepted one is discarded (4.1). At the accepted serial the list may
/// only be the accepted list's own bytes.
pub type Serial = u64;

/// The state of one plugin's entry (part 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Word {
    /// Listed, with no commit through the pipeline yet.
    Building,
    /// The commit passed, and hosts may auto-approve it.
    Vetted,
    /// Kept off, with a reason.
    Refused,
    /// Was vetted, now withdrawn.
    Revoked,
}

/// What a vetted commit's entry binds: the exact manifest, artifact,
/// `routes.json`, policy and test result, as the signing job wrote them
/// (part 4). One shape, owned here: the release's default entries draw it
/// by reference (`api/plugins-default`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The repository the entry is of, owner and name.
    pub repo: String,
    /// The vetted commit: 40 hexadecimal characters.
    pub commit: String,
    /// The release the commit is: its tag without the `v`,
    /// `<major>.<minor>.<patch>`, with at most one pre-release suffix
    /// `-rc.N` or `-beta.N`, and, when it carries none, the manifest's
    /// own `version` at the commit. Named beside the commit, so a tag
    /// moved to another commit is refused (tehas-app/tehas-factory#4145).
    pub version: String,
    /// The sha256 of `dist/`, the hash an approval ties to:
    /// `sha256` of the reader of `dist/` of its files, not the hash of a package's
    /// index, which lists the manifest too.
    pub dist_sha256: String,
    /// The sha256 of the manifest.
    pub manifest_sha256: String,
    /// The sha256 of `routes.json`: the adapter's entry has it, an
    /// ordinary plugin's has none.
    pub routes_sha256: Option<String>,
    /// Each vendor library, with what the audit answered of its upstream.
    pub vendor: BTreeMap<String, Vendor>,
    /// Each WebAssembly module, hashed and rebuilt.
    pub wasm: BTreeMap<String, Wasm>,
    /// The modules and the source of a package built outside tehas,
    /// whose build cannot be repeated byte for byte: its modules are
    /// hashed, never rebuilt, and an entry carrying it is never blessed
    /// (the decision of 2026-12-16). None: every module of the entry is
    /// rebuilt.
    // Absent, never null: a host of 2.1 or 2.2 refuses a key it does not know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<External>,
    /// The network origins, with their credential flags: an adapter's
    /// entry has them, an ordinary plugin's has none.
    pub origins: Option<Vec<Origin>>,
    /// What people see, copied from the manifest: an adapter's entry
    /// has it, an ordinary plugin's has none.
    pub label: Option<String>,
    /// Each persisted document by the name of its operation, with the
    /// sha256 of its text: held when the reach persists, by an adapter's
    /// entry alone.
    pub operations: Option<BTreeMap<String, String>>,
    /// The provider knowledge, copied from the manifest byte for byte:
    /// an adapter's entry has it, an ordinary plugin's has none.
    pub reach: Option<tehas_ports::Reach>,
    /// The address of the adapter's own manual page.
    pub docs: Option<String>,
    /// The one address git may reach, ending on a `/` a shell reads as
    /// the end of the line. Its host is one of the entry's origins.
    pub git_root: Option<String>,
    /// The hosts a container may reach, each a lowercase domain.
    pub container_hosts: Option<Vec<String>>,
    /// The sha256 of the kit the adapter was built with.
    pub kit_sha256: Option<String>,
    /// The kit's names, each a word.
    pub kit_names: Option<Vec<String>>,
    /// The shapes of the adapter's tokens: what a token begins with,
    /// what it goes on with, and how long it is at the least.
    pub token_shapes: Option<Vec<TokenShape>>,
    /// The adapter's settle time in whole seconds, copied from the
    /// manifest: how long after the end of its call a write may still land
    /// or stay out of the site's reads. None where the manifest says none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settle_seconds: Option<u64>,
    /// The grants the vetted commit asks.
    pub grants: Vec<String>,
    /// The policy world and version, the plugin's or the adapter's,
    /// at one version.
    pub policy: String,
    /// The tests' word: the entry only stands when they passed.
    pub tests: String,
    /// The blessed mark, which the host takes only for a repository
    /// `api/plugins-blessed` names by its numeric repository id.
    pub blessed: bool,
    /// The state, equal to the row's own state.
    pub state: Word,
    /// When the entry was made, an ISO 8601 moment.
    pub at: String,
    /// Who made it.
    pub by: String,
    /// The reason a refused or revoked row carries.
    #[serde(default)]
    pub refusal: Option<String>,
}

impl Entry {
    /// How the entry's modules came to be: `External` when the entry
    /// flags a package built outside tehas, `Rebuilt` otherwise.
    pub fn provenance(&self) -> Provenance {
        match &self.external {
            Some(_) => Provenance::External,
            None => Provenance::Rebuilt,
        }
    }

    /// The hash the entry holds for the module `name`: the rebuilt map
    /// first, the external map beside it. One lookup, so a module of
    /// either provenance is held to its hash the same way: whatever the
    /// bytes go, they answer to the entry's hash of them and no other.
    pub fn module_sha256(&self, name: &str) -> Option<&str> {
        if let Some(w) = self.wasm.get(name) {
            return Some(w.sha256.as_str());
        }
        self.external
            .as_ref()
            .and_then(|x| x.wasm.get(name))
            .map(|w| w.sha256.as_str())
    }
}

/// A vendor library as the audit answered of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vendor {
    pub version: String,
    pub upstream: String,
    /// Whether the fetched upstream matched. A vetted entry's libraries
    /// all matched.
    pub matches: bool,
}

/// One WebAssembly module of a vetted commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wasm {
    pub sha256: String,
    /// Whether the audit rebuilt it and it matched: a core plugin's
    /// module is never binary only.
    pub rebuilt: bool,
}

/// What a package built outside tehas binds in place of rebuilt
/// modules: the modules by name, hashed, and the source they were built
/// from. A rebuild cannot be asked of such a package (its Wizer
/// snapshot's heap data differs between builds), so its modules stand on
/// their sha256 alone, with the source named beside them (the decision
/// of 2026-12-16). An entry carrying one is never blessed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct External {
    /// Each WebAssembly module by name and hash: no module named here
    /// is also named in the entry's `wasm`.
    pub wasm: BTreeMap<String, ExternalWasm>,
    /// The source the package was built from: `<repo>@<commit>`, owner
    /// and name at the 40-hex commit the build was made at.
    pub source: String,
}

/// One WebAssembly module of an external package: hashed, never rebuilt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalWasm {
    pub sha256: String,
}

/// How the modules of an accepted entry came to be. The one word for
/// both provenances, carried wherever the accepted entry's data runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provenance {
    /// Rebuilt from the entry's source and matched byte for byte.
    Rebuilt,
    /// Built outside tehas, not rebuilt: its modules stand on their
    /// sha256 alone.
    External,
}

/// One network origin an adapter's entry binds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub id: String,
    pub host: String,
    pub credential: bool,
}

/// One row of the list: a plugin and its entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plugin {
    /// The plugin's name: a lower-case word.
    pub name: String,
    pub about: Option<String>,
    /// The repository's address for showing; the entry's `repo` is the
    /// one the host checks.
    pub repo: Option<String>,
    /// The grants the listed manifest asks.
    pub asks: Vec<String>,
    pub model: bool,
    pub needs: Needs,
    pub state: Word,
    /// The vetted entry: none while the plugin is building or refused.
    pub vetted: Option<Entry>,
}

/// What a listed plugin needs of the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    /// The tehas version line the plugin needs.
    pub tehas: String,
}

/// The signed list itself, either file of a release.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VettedList {
    /// The file's api version, one.
    pub api: u8,
    pub about: Option<String>,
    /// Increasing with every signing.
    pub serial: Serial,
    /// When the list expires, an ISO 8601 moment. An expired list stays in
    /// force for what is approved and turns off auto-approval of new
    /// commits (4.1).
    pub expires: String,
    pub plugins: Vec<Plugin>,
}

/// The two policy worlds 4.1 admits. Written from `concat` so the host's
/// state labels keep their one owner in `host/labels.tsv`. Published so a
/// test that must shape an entry of a world asks this module for the word
/// instead of spelling it beside its owner.
pub const WORLD_PLUGIN: &str = concat!("tehas", ":plugin");
pub const WORLD_ADAPTER: &str = concat!("tehas", ":adapter");

/// True when an entry's policy words name the adapter's world. The word
/// keeps its one owner above: a reader asks, it does not spell.
pub fn policy_is_adapter(policy: &str) -> bool {
    Policy::parse(policy).is_some_and(|p| p.world == WORLD_ADAPTER)
}

/// Where a default entry names its reach, the reach keeps its own laws
/// and a persisted document names its operations: what taking the
/// adapter's entry always asked, kept whole for the reader that filters
/// by world and pin itself. An entry may name no reach while the table
/// still holds none: then there is nothing here to keep.
pub fn default_reach_is_kept(entry: &Entry) -> Result<(), String> {
    let Some(reach) = entry.reach.as_ref() else {
        return Ok(());
    };
    reach
        .check()
        .map_err(|why| format!("its reach is refused, {why}"))?;
    if reach.persisted.is_some() && !entry.operations.as_ref().is_some_and(|o| !o.is_empty()) {
        return Err("it persists a document with no operations named".to_string());
    }
    Ok(())
}

/// The policy world and version of an entry, one world at one version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    /// The plugin's world or the adapter's: one of the two consts above.
    pub world: String,
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Policy {
    /// The policy word back, None for any other shape.
    pub fn parse(word: &str) -> Option<Policy> {
        let (world, version) = word.split_once('@')?;
        if world != WORLD_PLUGIN && world != WORLD_ADAPTER {
            return None;
        }
        let mut parts = version.split('.');
        let mut whole = || parts.next()?.parse::<u64>().ok();
        let (Some(major), Some(minor), Some(patch), None) =
            (whole(), whole(), whole(), parts.next())
        else {
            return None;
        };
        Some(Policy {
            world: world.to_string(),
            major,
            minor,
            patch,
        })
    }
}

/// A sha256: 64 lower-case hexadecimal characters.
fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// A git commit: 40 lower-case hexadecimal characters.
fn is_commit(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// The most digits of one number of a version: nine, as the manifest's
/// `version` holds it, so every number fits 32 bits.
const VERSION_DIGITS_MAX: usize = 9;

/// The pre-release kind of a version: the three words a version may carry.
/// The ordering key of [`Version`] puts alpha below beta, beta below rc, and
/// all three below a version that carries neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pre {
    Alpha(u32),
    Beta(u32),
    Rc(u32),
}

/// A release's version as [`version_parts`] reads it: three whole numbers
/// and at most one pre-release. Ordered: a pre-release sorts below its
/// release, alpha below beta, beta below rc, and within a kind the number
/// compares as a number, so rc.2 is below rc.10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub(crate) major: u32,
    pub(crate) minor: u32,
    pub(crate) patch: u32,
    pub(crate) pre: Option<Pre>,
}

impl Version {
    /// The major number. The fields stay core's own, so a crate above core
    /// reads a version and cannot build one that [`version_parts`] refuses.
    pub fn major(&self) -> u32 {
        self.major
    }

    /// The minor number.
    pub fn minor(&self) -> u32 {
        self.minor
    }

    /// The patch number.
    pub fn patch(&self) -> u32 {
        self.patch
    }

    /// The pre-release, if the version has one.
    pub fn pre(&self) -> Option<Pre> {
        self.pre
    }

    /// The ordering key: the three numbers, then the pre-release kind
    /// below the release, alpha below beta, beta below rc, and its number
    /// last.
    fn order(&self) -> (u32, u32, u32, u8, u32) {
        let (kind, n) = match self.pre {
            Some(Pre::Alpha(n)) => (0, n),
            Some(Pre::Beta(n)) => (1, n),
            Some(Pre::Rc(n)) => (2, n),
            None => (3, 0),
        };
        (self.major, self.minor, self.patch, kind, n)
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.order().cmp(&other.order())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// A release's version, `<major>.<minor>.<patch>`, with at most one
/// pre-release suffix, `-alpha.N`, `-beta.N` or `-rc.N`. Lower case only,
/// and N is a whole number written by the same rule as the other parts.
/// Nothing else is accepted: no other pre-release word, no second suffix,
/// no `+build` and no `v`, so a version is written one way only. The one
/// reader of a version here: the entry's check, the release memory and the
/// tag against the manifest all ask it.
pub fn version_parts(s: &str) -> Option<Version> {
    let (numbers, pre) = match s.split_once('-') {
        Some((v, p)) => (v, Some(p)),
        None => (s, None),
    };
    let parts: Vec<&str> = numbers.split('.').collect();
    let [major, minor, patch] = parts.as_slice() else {
        return None;
    };
    let whole = |p: &str| -> Option<u32> {
        let ok = !p.is_empty()
            && p.len() <= VERSION_DIGITS_MAX
            && p.bytes().all(|b| b.is_ascii_digit())
            && (p.len() == 1 || !p.starts_with('0'));
        ok.then(|| p.parse().ok()).flatten()
    };
    let (Some(major), Some(minor), Some(patch)) = (whole(major), whole(minor), whole(patch)) else {
        return None;
    };
    let pre = match pre {
        None => None,
        Some(p) => {
            let (word, n) = p.split_once('.')?;
            let n = whole(n)?;
            match word {
                "alpha" => Some(Pre::Alpha(n)),
                "beta" => Some(Pre::Beta(n)),
                "rc" => Some(Pre::Rc(n)),
                _ => return None,
            }
        }
    };
    Some(Version {
        major,
        minor,
        patch,
        pre,
    })
}

/// A plugin name: a lower-case word, and the core's own limit.
fn is_plugin_name(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && s.len() <= NAME_MAX
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `owner/name`.
pub fn is_repo(s: &str) -> bool {
    let Some((owner, name)) = s.split_once('/') else {
        return false;
    };
    !owner.is_empty()
        && !name.is_empty()
        && !name.contains('/')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'/'))
}

fn is_hex_shape(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'/'))
}

/// The label a person sees: 1 to 24 characters, no control character
/// and no line break, no character a reader does not see
/// ([`crate::text::hidden`]) and none of `<`, `>`, `&`, `"` or the
/// backtick: the label goes into people's words and onto pages, so it
/// carries no markup a page would read and nothing a reader cannot see.
pub fn is_label(s: &str) -> bool {
    (1..=24).contains(&s.chars().count())
        && !s.chars().any(|c| {
            c.is_control() || crate::text::hidden(c) || matches!(c, '<' | '>' | '&' | '"' | '`')
        })
}

/// The name of a persisted operation: a letter, then word characters.
pub(crate) fn is_operation(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The most container hosts and kit names an entry may name, and the
/// most token shapes it may describe.
const HOSTS_MAX: usize = 8;
const TOKEN_SHAPES_MAX: usize = 16;
const TOKEN_LEAST: (u8, u8) = (10, 64);

/// Read the signed list's bytes, closed objects throughout: a key the
/// reader does not know is no list. The signature check runs before this
/// at the port; the serial rule runs beside it at `accept_candidate`.
pub fn parse(bytes: &[u8]) -> Result<VettedList, String> {
    let list: VettedList = serde_json::from_slice(bytes)
        .map_err(|e| format!("the list does not parse: {}", shown(&e.to_string(), false)))?;
    validate_list(&list)?;
    Ok(list)
}

fn validate_list(list: &VettedList) -> Result<(), String> {
    if list.api != 1 {
        return Err(format!("the list's api is {}, not 1", list.api));
    }
    if list.serial < 1 {
        return Err("the list carries no serial".to_string());
    }
    if time::from_iso(&list.expires).is_none() {
        return Err(format!(
            "the list's expires is not an ISO 8601 moment: {}",
            shown(&list.expires, false)
        ));
    }
    let mut names: BTreeSet<&str> = BTreeSet::new();
    for p in &list.plugins {
        if !is_plugin_name(&p.name) {
            return Err(format!(
                "the plugin name is not a word: {}",
                shown(&p.name, false)
            ));
        }
        let name = shown(&p.name, true);
        if !names.insert(&p.name) {
            return Err(format!("the plugin {name} is listed twice"));
        }
        match (p.state, &p.vetted) {
            (Word::Building | Word::Refused, None) => {}
            (Word::Vetted | Word::Revoked, Some(e)) => {
                if e.state != p.state {
                    return Err(format!(
                        "the plugin {name} says {} and its entry says {}",
                        word_str(p.state),
                        word_str(e.state)
                    ));
                }
                validate_entry(&p.name, e)?;
            }
            (state, other) => {
                return Err(if other.is_some() {
                    format!(
                        "the plugin {name} carries an entry while {}",
                        word_str(state)
                    )
                } else {
                    format!("the plugin {name} is {} with no entry", word_str(state))
                });
            }
        }
    }
    Ok(())
}

fn word_str(w: Word) -> &'static str {
    match w {
        Word::Building => "building",
        Word::Vetted => "vetted",
        Word::Refused => "refused",
        Word::Revoked => "revoked",
    }
}

fn validate_entry(plugin: &str, e: &Entry) -> Result<(), String> {
    let plugin = shown(plugin, true);
    let named = |what: &str, v: &str| {
        format!(
            "the plugin {plugin}'s entry names no {what}: {}",
            shown(v, false)
        )
    };
    if !is_repo(&e.repo) {
        return Err(format!(
            "the plugin {plugin}'s entry's repo is not owner and name: {}",
            shown(&e.repo, false)
        ));
    }
    if !is_commit(&e.commit) {
        return Err(named("commit", &e.commit));
    }
    if version_parts(&e.version).is_none() {
        return Err(format!(
            "the plugin {plugin}'s entry's version is not <major>.<minor>.<patch>: {}",
            shown(&e.version, false)
        ));
    }
    for (what, v) in [
        ("dist hash", &e.dist_sha256),
        ("manifest hash", &e.manifest_sha256),
    ] {
        if !is_sha256(v) {
            return Err(named(what, v));
        }
    }
    let policy = Policy::parse(&e.policy).ok_or_else(|| {
        format!(
            "the plugin {plugin}'s policy is not a world and version: {}",
            shown(&e.policy, false)
        )
    })?;
    let adapter = policy.world == WORLD_ADAPTER;
    if adapter != e.routes_sha256.is_some() {
        return Err(format!(
            "the plugin {plugin}'s routes hash {}",
            if adapter {
                "is missing"
            } else {
                "belongs to an adapter only"
            }
        ));
    }
    if let Some(h) = &e.routes_sha256 {
        if !is_sha256(h) {
            return Err(named("routes hash", h));
        }
    }
    if adapter != e.origins.is_some() {
        return Err(format!(
            "the plugin {plugin}'s origins {}",
            if adapter {
                "are missing"
            } else {
                "belong to an adapter only"
            }
        ));
    }
    if let Some(origins) = &e.origins {
        for o in origins {
            if o.id.is_empty() || !is_hex_shape(&o.host) {
                return Err(format!(
                    "the plugin {plugin}'s entry names an origin without an id or a host"
                ));
            }
        }
    }
    // The fields an adapter's entry declares beside its routes and
    // origins. An ordinary plugin's entry carries none of them.
    for (what, had) in [
        ("label", e.label.is_some()),
        ("operations", e.operations.is_some()),
        ("reach", e.reach.is_some()),
        ("docs", e.docs.is_some()),
        ("git root", e.git_root.is_some()),
        ("container hosts", e.container_hosts.is_some()),
        ("kit hash", e.kit_sha256.is_some()),
        ("kit names", e.kit_names.is_some()),
        ("token shapes", e.token_shapes.is_some()),
        ("settle time", e.settle_seconds.is_some()),
    ] {
        if had && !adapter {
            return Err(format!(
                "the plugin {plugin}'s entry names {what}, which belongs to an adapter only"
            ));
        }
    }
    if let Some(reach) = &e.reach {
        reach.check().map_err(|why| {
            format!("the plugin {plugin}'s entry is held: its reach is refused, {why}")
        })?;
    }
    if let Some(l) = &e.label {
        if !is_label(l) {
            return Err(named("label", l));
        }
    }
    if let Some(ops) = &e.operations {
        if ops.is_empty() {
            return Err(format!("the plugin {plugin}'s entry names no operation"));
        }
        for (name, hash) in ops {
            if !is_operation(name) || !is_sha256(hash) {
                return Err(format!(
                    "the plugin {plugin}'s entry names operation {} by no name and hash",
                    shown(name, false)
                ));
            }
        }
    }
    if let Some(d) = &e.docs {
        if !is_docs(d) {
            return Err(named("docs", d));
        }
    }
    if let Some(g) = &e.git_root {
        if !is_git_root(g) {
            return Err(named("git root", g));
        }
        let host = git_host(g).expect("a git root of a host");
        if !e
            .origins
            .iter()
            .flatten()
            .any(|o| o.host.eq_ignore_ascii_case(host))
        {
            return Err(format!(
                "the plugin {plugin}'s entry names a git root off its origins: {}",
                shown(g, false)
            ));
        }
    }
    if let Some(hosts) = &e.container_hosts {
        if hosts.is_empty()
            || hosts.len() > HOSTS_MAX
            || hosts.iter().any(|h| !is_container_host(h))
            || hosts
                .iter()
                .enumerate()
                .any(|(a, h)| hosts[a + 1..].iter().any(|o| o.eq_ignore_ascii_case(h)))
        {
            return Err(format!(
                "the plugin {plugin}'s entry names a container host it cannot hold"
            ));
        }
    }
    if let Some(h) = &e.kit_sha256 {
        if !is_sha256(h) {
            return Err(named("kit hash", h));
        }
    }
    if let Some(names) = &e.kit_names {
        if names.is_empty()
            || names.len() > HOSTS_MAX
            || names.iter().any(|n| !is_kit_name(n))
            || names
                .iter()
                .enumerate()
                .any(|(a, n)| names[a + 1..].contains(n))
        {
            return Err(format!(
                "the plugin {plugin}'s entry names a kit name it cannot hold"
            ));
        }
    }
    if let Some(shapes) = &e.token_shapes {
        if shapes.is_empty()
            || shapes.len() > TOKEN_SHAPES_MAX
            || shapes.iter().any(|s| {
                !is_token_prefix(&s.prefix) || !(TOKEN_LEAST.0..=TOKEN_LEAST.1).contains(&s.least)
            })
        {
            return Err(format!(
                "the plugin {plugin}'s entry names a token shape it cannot hold"
            ));
        }
    }
    if let Some(n) = e.settle_seconds {
        if !(1..=SETTLE_SECONDS_MOST).contains(&n) {
            return Err(format!(
                "the plugin {plugin}'s entry names a settle time of {n} seconds, not 1 to {SETTLE_SECONDS_MOST}"
            ));
        }
    }
    for (lib, v) in &e.vendor {
        if lib.is_empty() || v.version.is_empty() || !is_hex_shape(&v.upstream) || !v.matches {
            return Err(format!(
                "the plugin {plugin}'s library {} is not one the audit matched upstream",
                shown(lib, false)
            ));
        }
    }
    for (name, w) in &e.wasm {
        if name.is_empty() || !is_sha256(&w.sha256) || !w.rebuilt {
            return Err(format!(
                "the plugin {plugin}'s module {} is not hashed and rebuilt",
                shown(name, false)
            ));
        }
    }
    // The external package of a third-party entry (the decision of
    // 2026-12-16): its modules take the same name and hash checks as
    // the rebuilt ones, no module crosses the two maps, and the entry
    // is never blessed: the blessed mark speaks for a rebuild, which an
    // external package cannot show.
    if let Some(x) = &e.external {
        let pinned = x
            .source
            .split_once('@')
            .is_some_and(|(repo, commit)| is_repo(repo) && is_commit(commit));
        if !pinned {
            return Err(format!(
                "the plugin {plugin}'s external source is not a repository at a commit: {}",
                shown(&x.source, false)
            ));
        }
        if e.blessed {
            return Err(format!(
                "the plugin {plugin}'s entry is blessed and external at once: a package built outside tehas is never blessed"
            ));
        }
        for (name, w) in &x.wasm {
            if e.wasm.contains_key(name) {
                return Err(format!(
                    "the plugin {plugin}'s module {} is named rebuilt and external at once",
                    shown(name, false)
                ));
            }
            if name.is_empty() || !is_sha256(&w.sha256) {
                return Err(format!(
                    "the plugin {plugin}'s external module {} is not hashed",
                    shown(name, false)
                ));
            }
        }
    }
    if e.grants.iter().any(|g| g.is_empty()) {
        return Err(format!("the plugin {plugin}'s entry asks an empty grant"));
    }
    if e.tests != "passed" {
        return Err(format!(
            "the plugin {plugin}'s tests did not pass: {}",
            shown(&e.tests, false)
        ));
    }
    if time::from_iso(&e.at).is_none() {
        return Err(format!(
            "the plugin {plugin}'s entry has no time it was made at: {}",
            shown(&e.at, false)
        ));
    }
    if e.by.is_empty() {
        return Err(format!("the plugin {plugin}'s entry says nobody made it"));
    }
    Ok(())
}

/// One entry of `api/plugins-default`: the vetted entry of one blessed
/// plugin as this release ships it. It is taken through the signed
/// vetted list's own acceptance path, not through the release signature
/// alone (tehas-app/tehas-factory#4792): [`default_candidate`] gives
/// the entry a candidate list and [`take_release_default`] puts its
/// bytes to the port and holds the rules beside it. The serial is the
/// serial of the signed list the entry stands under: it starts at 1 and
/// rises with every change to the file, and the take honours the serial
/// floor with it. The entry's shape has one owner, this module; the
/// gate file draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefaultEntry {
    pub plugin: String,
    /// The serial of the signed list this entry stands under: 1 or up,
    /// rising with every change to the file. The take keeps it at or
    /// over the highest accepted serial, as any other candidate's.
    pub list_serial: Serial,
    /// When the list this entry stands under expires, an ISO 8601
    /// moment, when the file names one. None: the release ships the
    /// entry with no expiry, and the list it rides stands until
    /// [`NO_EXPIRY`], the module's farthest moment.
    #[serde(default)]
    pub expires: Option<String>,
    pub entry: Entry,
}

/// The moment the release's own default list stands until when its file
/// names no expiry: the farthest whole moment of the list's own ISO
/// shape. A release's entry stands while the release does, and a signed
/// list replaces it (tehas-app/tehas-factory#4792).
pub const NO_EXPIRY: &str = "9999-12-31T23:59:59Z";

/// The release's default entries, `api/plugins-default` read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    pub api: u8,
    pub entries: Vec<DefaultEntry>,
}

/// Read the release's default entries. They are gate material: closed
/// objects, every entry must stand as a list entry would, and no plugin
/// and commit stands twice: the row that would read it never takes the
/// first of two.
pub fn parse_defaults(bytes: &[u8]) -> Result<Defaults, String> {
    let d: Defaults = serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "the default entries do not parse: {}",
            shown(&e.to_string(), false)
        )
    })?;
    if d.api != 1 {
        return Err(format!("the default entries' api is {}, not 1", d.api));
    }
    let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
    for d in &d.entries {
        if !is_plugin_name(&d.plugin) {
            return Err(format!(
                "a default entry names no plugin: {}",
                shown(&d.plugin, false)
            ));
        }
        if d.list_serial < 1 {
            return Err(format!(
                "the default entry of {} names no list serial",
                shown(&d.plugin, true)
            ));
        }
        if let Some(until) = &d.expires {
            if time::from_iso(until).is_none() {
                return Err(format!(
                    "the default entry of {} names no moment its list expires: {}",
                    shown(&d.plugin, true),
                    shown(until, false)
                ));
            }
        }
        if !seen.insert((d.plugin.as_str(), d.entry.commit.as_str())) {
            return Err(format!(
                "the default entry of {} at its commit is there twice",
                shown(&d.plugin, true)
            ));
        }
        validate_entry(&d.plugin, &d.entry)?;
    }
    Ok(d)
}

/// The release's one default adapter: the entry whose policy world is
/// the adapter's and whose commit is the pin's. The pin is the release's
/// [`crate::features::AdapterPin`], read from `api/adapter/component.pin`
/// and parsed there, so pin and entry are kept to one commit. None or two
/// is an error that holds the host. The entry must name its label and its
/// reach; the reach must keep its laws; and where it persists a document
/// the entry must name its operations. The reason is always named.
pub fn default_adapter<'a>(
    defaults: &'a Defaults,
    pin: &crate::features::AdapterPin,
) -> Result<&'a DefaultEntry, String> {
    let found: Vec<&DefaultEntry> = defaults
        .entries
        .iter()
        .filter(|d| policy_is_adapter(&d.entry.policy) && d.entry.commit == pin.commit)
        .collect();
    let of = match found.len() {
        1 => found[0],
        0 => {
            return Err("the default entries name no adapter entry at the pin's commit".to_string())
        }
        n => {
            return Err(format!(
                "the default entries name {n} adapter entries at the pin's commit"
            ))
        }
    };
    let e = &of.entry;
    if !e.label.as_deref().is_some_and(is_label) {
        return Err(format!(
            "the default adapter entry of {} names no label",
            shown(&of.plugin, true)
        ));
    }
    let reach = e.reach.as_ref().ok_or_else(|| {
        format!(
            "the default adapter entry of {} names no reach",
            shown(&of.plugin, true)
        )
    })?;
    reach.check().map_err(|why| {
        format!(
            "the default adapter entry of {} is held: its reach is refused, {why}",
            shown(&of.plugin, true)
        )
    })?;
    if reach.persisted.is_some() && !e.operations.as_ref().is_some_and(|o| !o.is_empty()) {
        return Err(format!(
            "the default adapter entry of {} persists with no operations",
            shown(&of.plugin, true)
        ));
    }
    Ok(of)
}

/// The label of the release's default adapter entry, the word people's
/// texts read: the bytes of `api/plugins-default` read through
/// [`parse_defaults`], the one adapter entry among them asked for the
/// label it copied from its manifest, held to [`is_label`]. Each
/// refusal is the reader's own and names its reason: no adapter entry,
/// more than one, and an entry that names no usable label. There is no
/// fallback word: the host's take and the vetting tool refuse an
/// adapter entry with no label, so a release whose entry names none
/// has no name to give people, and says so.
pub fn default_adapter_label(bytes: &[u8]) -> Result<String, String> {
    let read = parse_defaults(bytes)?;
    let found: Vec<&DefaultEntry> = read
        .entries
        .iter()
        .filter(|d| policy_is_adapter(&d.entry.policy))
        .collect();
    let of = match found.len() {
        1 => found[0],
        0 => return Err("the default entries name no adapter entry".to_string()),
        n => return Err(format!("the default entries name {n} adapter entries")),
    };
    of.entry
        .label
        .clone()
        .filter(|l| is_label(l))
        .ok_or_else(|| {
            format!(
                "the default adapter entry of {} names no label",
                shown(&of.plugin, true)
            )
        })
}

/// The release's own default entries, `api/plugins-default`, compiled
/// in: install.sh installs no api/, so a program has no copy of them
/// to read.
const DEFAULT_ENTRIES: &[u8] = include_bytes!("../../../api/plugins-default");

/// The name of the release's adapter plugin as a person knows it: the
/// `label` of the release's default entry, compiled in, so it answers
/// before any host runs. The answer is the entry's own label under the
/// reader's rule, held on first call: this file keeps no word of its
/// own and asks no host and no socket, so it is there in setup, in a
/// failure and on a page. It is a name, never a comparison: nothing
/// branches on its value. An entry with no usable label answers
/// nothing: the call is refused with the reader's reason words, since
/// the host's take and the vetting tool refuse such an entry and no
/// fallback word stands in.
pub fn adapter_label() -> &'static str {
    static LABEL: OnceLock<String> = OnceLock::new();
    LABEL
        .get_or_init(|| {
            default_adapter_label(DEFAULT_ENTRIES).unwrap_or_else(|why| panic!("{why}"))
        })
        .as_str()
}

/// The shapes of the adapters' tokens in the release's default entries,
/// held on first call. None where the entries cannot be read, which a
/// reader takes as "any text may hold one", never as "no shapes". It does
/// not panic as [`adapter_label`] does: the mask asks it, and a mask that
/// panicked once would panic on every line after.
pub(crate) fn token_shapes() -> Option<&'static [TokenShape]> {
    static SHAPES: OnceLock<Option<Vec<TokenShape>>> = OnceLock::new();
    SHAPES
        .get_or_init(|| token_shapes_of(DEFAULT_ENTRIES))
        .as_deref()
}

/// The token shapes of every adapter entry in `bytes`, whatever its state
/// or its pin: a token outlives both. None when the entries do not parse,
/// when none is an adapter's, or when an adapter's names no shapes.
pub(crate) fn token_shapes_of(bytes: &[u8]) -> Option<Vec<TokenShape>> {
    let shapes = parse_defaults(bytes)
        .ok()?
        .entries
        .into_iter()
        .filter(|d| policy_is_adapter(&d.entry.policy))
        .map(|d| d.entry.token_shapes)
        .collect::<Option<Vec<_>>>()?
        .concat();
    (!shapes.is_empty()).then_some(shapes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The adapter's label for people's words is the compiled default
    /// entry's own label and nothing else: the answer is read over the
    /// compiled bytes, so it is the entry's label when the entry names
    /// a usable one, and the reader's own refusal, naming the entry,
    /// when it names none. There is no word of this file in the answer.
    #[test]
    fn the_label_is_the_shipped_entry_s() {
        let read = parse_defaults(DEFAULT_ENTRIES).expect("the shipped default entries read");
        let entries: Vec<&DefaultEntry> = read
            .entries
            .iter()
            .filter(|d| policy_is_adapter(&d.entry.policy))
            .collect();
        assert_eq!(
            entries.len(),
            1,
            "the compiled file gives one adapter entry"
        );
        match default_adapter_label(DEFAULT_ENTRIES) {
            Ok(label) => assert_eq!(
                Some(label.as_str()),
                entries[0].entry.label.as_deref(),
                "the answer is the compiled entry's own label"
            ),
            Err(why) => {
                assert!(
                    entries[0].entry.label.is_none(),
                    "only an entry with no label is refused: {why}"
                );
                assert!(why.contains("names no label"), "{why}");
            }
        }
    }
}
