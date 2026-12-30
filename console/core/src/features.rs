//! The feature registry: every optional feature, whether this release ships it
//! or is still building it, and the setting that turns it on: a switch, or a
//! selector, which is on unset or empty, and whose rule says what other
//! values it takes. A building feature cannot be on: the settings load
//! refuses its switch set to on, or its selector given a value, with 78, and
//! `tehas api --json` lists it in `flags` as false and not in `features`.
//! Promoting one to shipped only adds.
//!
//! A shipped feature may be held: its word is in `features` and its settings
//! are public, but a release refuses its switch set to on, with 78 and a
//! reason that says the release does not turn it on, and holds it off. Its
//! own settings are checked by their rules and do nothing. No feature is
//! held: the release that shipped plugins held them off, and the release
//! now lifting that hold turns them on with their switch.
//!
//! A test turns a building feature on by naming it in [`TEST_VAR`], in the
//! environment it starts a program with. A build with debug assertions, the
//! tests', reads it, and so does a lab build, which `install.sh --lab-build`
//! makes with [`LAB_VAR`] on and debug assertions off: it reads none of the
//! tests' other hooks. A release never reads it, and the load refuses the
//! variable in instance.env and in ~/.config/tehas/env.

use std::path::Path;

use crate::settings::load::Vars;
use crate::settings::rules::switch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Building,
    Shipped,
}

/// How a feature's setting turns it on. Internal: not a public word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// `on` or `off` (`1` or `0`), off by default.
    Switch,
    /// No switch: the setting names a choice, and unset or empty is on with
    /// the choice the release names as its default. While the feature is
    /// building the load refuses any value; a value taken later names
    /// another choice and never turns the feature off.
    Selector,
}

pub struct Feature {
    /// The word of `flags`, and of `features` once shipped.
    pub name: &'static str,
    pub stage: Stage,
    /// The instance setting that turns it on, of the feature's [`Shape`].
    pub setting: &'static str,
    pub shape: Shape,
    /// The feature's own settings beside its switch. While it is building the
    /// load refuses a line that sets one.
    pub settings: &'static [&'static str],
    /// The release that registered it.
    pub since: &'static str,
    /// The programs of the workspace install.sh builds and installs only while
    /// the feature is on, and a release packs beside the others.
    pub programs: &'static [&'static str],
    /// The units of host/systemd install.sh installs only while it is on.
    pub units: &'static [&'static str],
}

/// Where the adapter host reads its component, under the directory of its
/// program: a release packs it there and install.sh puts it there.
pub const ADAPTER_COMPONENT: &str = "adapter/adapter.wasm";

/// Where the adapter host reads its route table, under the directory of
/// its program: beside the component, under the `dist/` name the plugin's
/// release carries it at ([`crate::plugin::dist::routes::ROUTES`]). A
/// release packs it there and install.sh puts it there; a host with no
/// table has no wire and refuses every request of its component as off
/// its routes.
pub const ADAPTER_ROUTES: &str = "adapter/dist/routes.json";

/// Where the adapter host reads the persisted operations beside its route
/// table, under the directory of its program, as
/// [`ADAPTER_ROUTES`], carried at the name of
/// [`crate::plugin::dist::operations::OPERATIONS`].
pub const ADAPTER_OPERATIONS: &str = "adapter/dist/operations.json";

/// The folder of the release's kit, under the tree as under the home: the
/// pack lays it beside the component when the pinned package carries one,
/// the install holds it to the entry before its first write, and the sandbox
/// build hands it to the image as a context of its own.
pub const ADAPTER_KIT: &str = "libexec/adapter/kit";

/// Where the release carries the adapter's pin, under the tree's `api/`:
/// read by the pack, and by the install, which holds the kit folder to the
/// entry of the component it pins.
pub const ADAPTER_PIN_FILE: &str = "api/adapter/component.pin";

/// Where the release carries the default vetted entries, under `api/`: the
/// entry beside the pin, whose `kit_sha256` names the kit ([`ADAPTER_KIT`]).
pub const PLUGINS_DEFAULT: &str = "api/plugins-default";

/// What api/adapter/component.pin names of the adapter's plugin release:
/// its tag, its commit, and the sha256 of its release asset and of the
/// component inside it.
#[derive(Debug, PartialEq, Eq)]
pub struct AdapterPin {
    pub tag: String,
    pub commit: String,
    pub asset: String,
    pub component: String,
}

impl AdapterPin {
    /// The pin's text: `tag=`, `commit=`, `asset-sha256=` and
    /// `component-sha256=`, one line each in that order and nothing else,
    /// the commit 40 lowercase hex and each hash 64.
    pub fn parse(text: &str) -> Result<AdapterPin, String> {
        const KEYS: [&str; 4] = ["tag", "commit", "asset-sha256", "component-sha256"];
        let Some(body) = text.strip_suffix('\n') else {
            return Err("the last line has no newline".into());
        };
        let lines: Vec<&str> = body.split('\n').collect();
        if lines.len() != KEYS.len() {
            return Err(format!(
                "{} lines, and a pin is four: {}",
                lines.len(),
                KEYS.join(", ")
            ));
        }
        let mut values: [String; 4] = Default::default();
        for ((line, key), slot) in lines.iter().zip(KEYS).zip(&mut values) {
            let Some(value) = line.strip_prefix(key).and_then(|r| r.strip_prefix('=')) else {
                return Err(format!("{line:?} is not the {key}= line"));
            };
            let (ok, want) = match key {
                "tag" => (
                    crate::version::is_tag(value),
                    "a tag of the plugin, vX.Y.Z or a prerelease of one",
                ),
                "commit" => (crate::grammar::commit_id(value), "40 lowercase hex digits"),
                _ => (
                    crate::grammar::is_hex(value, 64, 64),
                    "64 lowercase hex digits",
                ),
            };
            if !ok {
                return Err(format!("{key} is {value:?}, not {want}"));
            }
            *slot = value.to_string();
        }
        let [tag, commit, asset, component] = values;
        Ok(AdapterPin {
            tag,
            commit,
            asset,
            component,
        })
    }
}

/// The one plugin name the release's default entries hold: the file names
/// the adapter's plugin, and the code carries none of its own. None when
/// the entries name no plugin or name two, as none is then singled out.
fn sole_plugin(read: &crate::plugin::vetted::Defaults) -> Option<String> {
    let mut names: Vec<&str> = read.entries.iter().map(|d| d.plugin.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    (names.len() == 1).then(|| names[0].to_string())
}

/// The plugin the release's default entries name as their adapter: the
/// vetted rule's one entry at the pin where it answers, and the file's one
/// plugin name where it does not. The code carries no adapter name of its
/// own; entries that single none out are an error that says why. `pin` is
/// the release's `api/adapter/component.pin` and `defaults` its
/// `api/plugins-default`, each caller's own copy.
pub fn release_adapter_plugin(defaults: &[u8], pin: &str) -> Result<String, String> {
    let pinned = AdapterPin::parse(pin)
        .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read = crate::plugin::vetted::parse_defaults(defaults)
        .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    adapter_plugin(&read, &pinned)
}

/// The hosts of the release's default adapter entry, in the entry's order:
/// what a caller on the direct path brings to the host it dials (spec
/// 10.3). A pin, entries or entry that do not read, and an entry that
/// names no origin, are each an Err naming why.
pub(crate) fn entry_hosts(defaults: &[u8], pin: &str) -> Result<Vec<String>, String> {
    let pinned = AdapterPin::parse(pin)
        .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read = crate::plugin::vetted::parse_defaults(defaults)
        .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    let one = crate::plugin::vetted::default_adapter(&read, &pinned)
        .map_err(|why| format!("the release's adapter entry is held: {why}"))?;
    let hosts: Vec<String> = one
        .entry
        .origins
        .iter()
        .flatten()
        .map(|origin| origin.host.clone())
        .collect();
    if hosts.is_empty() {
        return Err(format!(
            "the default adapter entry of {} names no origin",
            one.plugin
        ));
    }
    Ok(hosts)
}

/// [`entry_hosts`] over the release's own pin and default entries.
pub fn release_entry_hosts() -> Result<Vec<String>, String> {
    entry_hosts(
        include_bytes!("../../../api/plugins-default"),
        include_str!("../../../api/adapter/component.pin"),
    )
}

/// [`release_adapter_plugin`] over entries and a pin already read.
fn adapter_plugin(
    read: &crate::plugin::vetted::Defaults,
    pinned: &AdapterPin,
) -> Result<String, String> {
    crate::plugin::vetted::default_adapter(read, pinned)
        .map(|d| d.plugin.clone())
        .or_else(|why| {
            sole_plugin(read).ok_or(format!(
                "the release's default entries name no entry of the adapter's plugin: {why}"
            ))
        })
}

/// The name the vetted entry gives the adapter's WebAssembly module.
const ADAPTER_WASM: &str = "dist/wasm/adapter.wasm";

/// The routes hash the host holds the installed routes file to, from the
/// release's own entry: why the adapter is held when the release itself
/// gives the host nothing to hold. `pin` is the release's
/// `api/adapter/component.pin` and `defaults` its `api/plugins-default`:
/// the adapter host passes its own compiled-in copies, the pack the files
/// of the tree it packs, and a law its own. `component_sha` is the sha256
/// of the installed component's own bytes. The entry is not used straight
/// from the file: it is taken through the vetted list's own acceptance
/// path ([`crate::plugin::vetted::take_release_default`],
/// tehas-app/tehas-factory#4792) — the verifier port (the release's own
/// bytes' verifier, which answers for those bytes and nothing else)
/// must answer for the list the entry rides, and the accept rule's
/// serial floor and equal-serial check and the revocation merge run
/// beside it. The newest entry of the adapter's plugin that is not
/// revoked is the one taken; an unsigned list is refused, and with no
/// entry left the adapter is held with the cause named. The checks run
/// in this order: the release's pin and its default entry are one
/// release (another commit or version, or a component the entry does not
/// name, holds the adapter: a build that ships them apart is refused);
/// the installed component is the release's pinned one (another holds
/// the adapter, whatever bytes it reads as); and the routes file is the
/// entry's (its hash is given back for the reader to hold the file
/// to, and the entry's reach beside it, the reach the gate judges every
/// call of the table against). An entry of no routes hash holds the
/// adapter too, and the table is never loaded. An entry whose reach
/// declares no search rule gives the load no rule to judge a corpus
/// operation's search with: no operation of its table loads.
pub fn release_routes_sha256(
    pin: &str,
    defaults: &[u8],
    component_sha: &str,
) -> Result<(String, Option<tehas_ports::Reach>), String> {
    let entry = release_entry(pin, defaults, component_sha)?;
    let routes_sha256 = entry
        .routes_sha256
        .clone()
        .ok_or_else(|| "the release's vetted entry names no routes hash".to_string())?;
    Ok((routes_sha256, entry.reach.clone()))
}

/// The vetted entry of the release's pin and default entries, taken through
/// [`crate::plugin::vetted::take_release_default`] and held to both: one
/// release, the pin's component named by the entry and installed. The packer
/// holds its kit to the entry's `kit_sha256` through this, refusing with the
/// same words as a route table.
pub fn release_entry(
    pin: &str,
    defaults: &[u8],
    component_sha: &str,
) -> Result<crate::plugin::vetted::Entry, String> {
    let pinned = AdapterPin::parse(pin)
        .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read = crate::plugin::vetted::parse_defaults(defaults)
        .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    // The plugin is named by the entries, never by this code, so the holds
    // below keep their words for a file that names no adapter at all.
    let plugin = adapter_plugin(&read, &pinned)?;
    use crate::plugin::vetted::{AcceptedRecord, Now, TakeCase, TakeRefusal};
    let port = crate::plugin::vetted::ReleaseDefaultVerifier::new(&read, &plugin);
    let taken = crate::plugin::vetted::take_release_default(
        &port,
        &TakeCase {
            defaults: &read,
            plugin: &plugin,
            bundle: &[],
            allowed: &[],
            accepted: &AcceptedRecord::initial(),
            now: Now(0),
        },
    )
    .map_err(|why| match why {
        TakeRefusal::NoEntry =>
            "the release's default entries name no entry of the adapter's plugin".to_string(),
        TakeRefusal::AllRevoked =>
            "the release's default entry of the adapter's plugin is revoked: no entry is left to run"
                .to_string(),
        TakeRefusal::Discard(d) =>
            format!("the release's default entry is refused from the vetted list: {d}"),
    })?;
    let entry = taken.entry;
    if entry.commit != pinned.commit {
        return Err(
            "the release's adapter pin and its default entry name another commit".to_string(),
        );
    }
    if pinned.tag.strip_prefix('v') != Some(entry.version.as_str()) {
        return Err(
            "the release's adapter pin and its default entry name another version".to_string(),
        );
    }
    // One lookup over the entry's rebuilt and external maps alike: a
    // module of either provenance answers to the entry's hash of it
    // here, and none is checked by a weaker path of its own.
    let wasm = entry.module_sha256(ADAPTER_WASM).ok_or(format!(
        "the release's default entry names no {ADAPTER_WASM}"
    ))?;
    if wasm != pinned.component {
        return Err(
            "the release's default entry names another component than its adapter pin".to_string(),
        );
    }
    if component_sha != pinned.component {
        return Err("the component's sha256 is not the one this release pins".to_string());
    }
    Ok(entry)
}

/// Why an install from a checkout leaves the adapter out while it is on, as
/// install, status and health say it.
pub const ADAPTER_LEFT_OUT: &str = "tehas-adapter is not installed: the adapter is on, but this tree carries no adapter component, which only a release carries";

/// Why an install leaves the adapter out when a tree that is no release (one
/// is refused whole, ops/src/update/way.rs) carries the component but not the
/// table the host reads beside it: the host would
/// run without a wire and refuse every request of the component as off
/// its routes (tehas-app/tehas-factory#5102), so no part of the adapter
/// is installed.
pub const ADAPTER_TABLE_LEFT_OUT: &str = "tehas-adapter is not installed: the adapter is on, but this tree carries no route table beside the component, which only a release carries";

/// Why the adapter host of `tree`, a release's or a home, has not all it
/// reads beside its program, None when it has: the component, its route
/// table and its operations go together, as a host given the component
/// alone has no wire and refuses every request of it as off its routes
/// (tehas-app/tehas-factory#5102).
pub fn adapter_left_out(tree: &Path) -> Option<&'static str> {
    [
        (ADAPTER_COMPONENT, ADAPTER_LEFT_OUT),
        (ADAPTER_ROUTES, ADAPTER_TABLE_LEFT_OUT),
        (ADAPTER_OPERATIONS, ADAPTER_TABLE_LEFT_OUT),
    ]
    .into_iter()
    .find(|(file, _)| !tree.join("libexec").join(file).is_file())
    .map(|(_, why)| why)
}

pub const FEATURES: &[Feature] = &[
    // docs/specs/2026-11-21-plugins.md: the gate's program and unit. A
    // release held it off; the release that lifted it turns it on with
    // TEHAS_PLUGIN.
    Feature {
        name: "plugins",
        stage: Stage::Shipped,
        setting: "TEHAS_PLUGIN",
        shape: Shape::Switch,
        settings: &[
            "TEHAS_PLUGINS",
            "TEHAS_PLUGINS_MAX",
            "TEHAS_PLUGINS_OFF",
            "TEHAS_PLUGIN_GRANTS_<NAME>",
            "TEHAS_PLUGIN_ACCESS",
            "TEHAS_PLUGIN_GATE_ADDR",
            "TEHAS_PLUGIN_COMPONENT_MAX",
        ],
        since: "v1.2.0",
        programs: &["tehas-plugin-gate"],
        units: &["tehas-plugin-gate.service"],
    },
    // The adapter: the adapter host runs the adapter the selector names,
    // and unset or empty names the one the release ships as its default.
    // Its selector takes that default's one name and nothing else
    // (settings/rules.rs). The host's
    // program is built, a release packs it and install.sh installs it
    // while the adapter is on and the tree carries its component, but it
    // has no unit yet.
    Feature {
        name: "adapter",
        stage: Stage::Shipped,
        setting: "TEHAS_ADAPTER",
        shape: Shape::Selector,
        settings: &[],
        since: "v2.0.0-beta.1",
        programs: &["tehas-adapter"],
        units: &[],
    },
    // The adapter's upstream and its pinning, reserved under `adapter` since
    // 2.0 (hence its since). Its selector names the upstream; unset, empty
    // or `direct` names none, and the adapter speaks to GitHub directly. Its
    // own settings are the upstream's pins and the client certificate, each
    // checked by its rule (settings/rules.rs). It has no program of its
    // own: the adapter host is the adapter's.
    Feature {
        name: "adapter-upstream",
        stage: Stage::Shipped,
        setting: "TEHAS_ADAPTER_UPSTREAM",
        shape: Shape::Selector,
        settings: &[
            "TEHAS_ADAPTER_UPSTREAM_SPKI",
            "TEHAS_ADAPTER_UPSTREAM_CERT",
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
        ],
        since: "v2.0.0-beta.1",
        programs: &[],
        units: &[],
    },
    // Ships in 2.4, and on: the only driver since then. A line of
    // `TEHAS_LEAN=off` is refused by the load, not by this registry. It
    // stands after the three features 2.1 ships so that its word follows
    // theirs at the end of `features`, which is only added to.
    Feature {
        name: "lean",
        stage: Stage::Shipped,
        setting: "TEHAS_LEAN",
        shape: Shape::Switch,
        settings: &[],
        since: "v1.0.0-alpha.3",
        programs: &[],
        units: &[],
    },
    // Work orders (#4290): the optional `workOrder` an industry gives a
    // cycle, on the events, status, history, export and the MCP answers.
    // 2.1 has the shape only: nothing fills the field yet, and the switch
    // only reserves the word.
    Feature {
        name: "work-orders",
        stage: Stage::Building,
        setting: "TEHAS_WORK_ORDERS",
        shape: Shape::Switch,
        settings: &[],
        since: "v2.1.0-alpha.3",
        programs: &[],
        units: &[],
    },
    // The runner commands of 2.1, which hand a prepared attempt to a runner
    // outside the factory: `tehas remote`, its objects in
    // api/remote-*.schema.json and its settings. Shapes only: no attempt is
    // offered, taken or run yet, so every command of it stops with 78.
    Feature {
        name: "remote-runner",
        stage: Stage::Building,
        setting: "TEHAS_REMOTE_RUNNER",
        shape: Shape::Switch,
        settings: &[
            "TEHAS_PLACEMENT",
            "TEHAS_REMOTE_ROOM",
            "TEHAS_LOCAL_SLOTS",
            "TEHAS_REMOTE_CHECKIN_S",
        ],
        since: "v2.1.0-alpha.3",
        programs: &[],
        units: &[],
    },
    // The hosts the adapter's egress refuses and each plugin's origin:
    // reserved under `adapter` since 2.0 and part of `adapter-upstream`
    // until it shipped. Still being built: a line of either, or the switch
    // on, stops every command with 78. Last, so the keys of `flags` only
    // grow at the end.
    Feature {
        name: "adapter-egress",
        stage: Stage::Building,
        setting: "TEHAS_ADAPTER_EGRESS",
        shape: Shape::Switch,
        settings: &["TEHAS_ADAPTER_EGRESS_DENY", "TEHAS_PLUGIN_ORIGINS_<NAME>"],
        since: "v2.1.0-beta.3",
        programs: &[],
        units: &[],
    },
    // The read interface of 2.4: plain JSON over HTTPS for programs that
    // read a factory (docs/specs/2026-12-24-read-interface.md). Its switch
    // is a host setting, as TEHAS_MCP is. Its program and its unit are always
    // installed, as the MCP server's are, so the row names neither. The
    // commands for its keys work without the switch, so that the keys can be
    // made first.
    Feature {
        name: "read-interface",
        stage: Stage::Shipped,
        setting: "TEHAS_READ_SERVER",
        shape: Shape::Switch,
        settings: &[],
        since: "v2.4.0-alpha.1",
        programs: &[],
        units: &[],
    },
];

/// The internal variable that lets a test turn building features on: their
/// names, one space apart.
pub const TEST_VAR: &str = "TEHAS_TEST_FEATURES";

/// The internal variable that keeps a test's or a lab's callers on the gh on
/// their PATH rather than the adapter host: any value but blank. Read only
/// where [`TEST_VAR`] is, by [`gh_stub_in`]; a release never reads it, and
/// the load refuses it in instance.env and in ~/.config/tehas/env. It goes
/// with the suites that need it.
pub const GH_STUB_VAR: &str = "TEHAS_TEST_GH_STUB";

/// Whether [`GH_STUB_VAR`], as `get` gives it, keeps the callers on the gh on
/// their PATH: set and not blank, in a build that reads [`TEST_VAR`]. False
/// in every release, whatever the environment holds.
pub fn gh_stub_in(get: &dyn Fn(&str) -> String) -> bool {
    gh_stub_with(get, reads_test_var())
}

/// `tested` is whether this build reads [`TEST_VAR`].
fn gh_stub_with(get: &dyn Fn(&str) -> String, tested: bool) -> bool {
    tested && !get(GH_STUB_VAR).trim().is_empty()
}

/// The variable the host's own units give a caller the adapter host's
/// socket directory in. They give it where the plugin part is installed
/// (`bootstrap.sh plugins <user>` writes each caller's drop in); elsewhere
/// they give none and the callers are refused or told, asked no GitHub of
/// their own. The adapter API
/// reads the same name as its `operator::SOCK_DIR`; the dispatcher's tests
/// hold the two equal.
pub const ADAPTER_SOCK_VAR: &str = "TEHAS_ADAPTER_SOCK_DIR";

/// The line of a command that finds no site to ask for `what`: this account
/// has no adapter host. Root's step for the plugins sets it up, and a person
/// can leave it out after `tehas setup`, so the line gives the step itself.
pub fn no_site(what: &str) -> String {
    no_site_on(what, &|name| std::env::var(name).unwrap_or_default())
}

fn no_site_on(what: &str, var: &dyn Fn(&str) -> String) -> String {
    let cure = if industry_runs(var) {
        INDUSTRY_WRITES_IT
    } else {
        "run root's step for its user: sudo /opt/tehas/bootstrap.sh plugins <user> --repo \
         <owner/name>. Where /opt/tehas is missing, host/docs/bootstrap.md makes it"
    };
    format!("no site serves {what}: the adapter host of this instance is not set up: {cure}")
}

/// What a person does on a factory that an industry runs, where no step is
/// done by hand: the industry writes the instance's files and installs them.
pub(crate) const INDUSTRY_WRITES_IT: &str = "run on the industry's host, with this factory's \
    name: sudo industry factory create <name>";

/// Whether an industry runs this factory, by the settings it writes.
pub(crate) fn industry_runs(var: &dyn Fn(&str) -> String) -> bool {
    !(var("TEHAS_MANAGER_NAME").is_empty() && var("TEHAS_MANAGER_VERSION").is_empty())
}

/// The lookup the callers build over the process's environment for the
/// adapter branch: reads with `var_os`, so a value set to bytes that are
/// no text is a set value too, given back with those bytes replaced. The
/// operator's own check (`tehas_adapter_api::operator::sock_dir`) then
/// refuses such a value by name: a set value is never read as unset.
pub fn env_lookup(name: &str) -> Option<String> {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

/// Whether a caller takes the adapter host: not under the gh stub, the
/// adapter on so that install.sh installs its program, that program in
/// `home`'s libexec, and [`ADAPTER_SOCK_VAR`] present in `lookup`. Present
/// counts whatever its bytes: the callers look it up with [`env_lookup`],
/// and only unset is no host. Present but empty counts too: the caller's
/// preflight then stops with 78.
pub fn adapter_host_in(lookup: &dyn Fn(&str) -> Option<String>, home: Option<&Path>) -> bool {
    let get = |name: &str| lookup(name).unwrap_or_default();
    !gh_stub_in(&get) && adapter_installed_in(lookup, home) && lookup(ADAPTER_SOCK_VAR).is_some()
}

/// Whether an adapter host exists for this home at all: the feature set
/// installs `tehas-adapter` and the program stands in the home's libexec.
/// This is the installed-and-on half of [`adapter_host_in`], for a caller
/// that settles the socket directory its own way: a caller takes the
/// adapter host only where this holds and it has a directory to ask there.
pub fn adapter_installed_in(lookup: &dyn Fn(&str) -> Option<String>, home: Option<&Path>) -> bool {
    let get = |name: &str| lookup(name).unwrap_or_default();
    installs_in(&get).0.contains(&"tehas-adapter")
        && home.is_some_and(|home| home.join("libexec").join("tehas-adapter").is_file())
}

/// The adapter plugin a `TEHAS_ADAPTER` value names, a value of the planned
/// pin form `plugin:<name>@<commit>`: the plugin's name and its whole
/// commit, `None` for any other value. The name follows the plugins'
/// grammar ([`crate::plugin::is_name`]) and the commit is 40 lower-case hex
/// digits ([`crate::grammar::commit_id`]). The selector's rule is the owner
/// of what the load takes, and today it takes the release's default name
/// alone: this parse is the pin form the wiring beside the rule reads to
/// refuse a value that is neither empty nor that name, never the load.
pub fn adapter_named(value: &str) -> Option<(String, String)> {
    let body = value.strip_prefix("plugin:")?;
    let (name, commit) = body.split_once('@')?;
    if !crate::plugin::is_name(name) || !crate::grammar::commit_id(commit) {
        return None;
    }
    Some((name.to_string(), commit.to_string()))
}

/// Where the adapter host's socket directory for this instance is, the
/// three answers a caller of the adapter host acts on: `Ok(Some(dir))`
/// names the directory its operator is asked at, `Ok(None)` means this
/// instance has no adapter host and the caller stops without asking
/// GitHub, as the poll's callers do, and `Err` is the line naming what
/// stands in the way, so a person can act on it.
///
/// (a) `TEHAS_ADAPTER_SOCK_DIR`, set and naming a directory in `lookup`:
///     that directory, any spaces about the value trimmed away. A value
///     that is empty or only spaces counts as unset for the environment;
///     a blank value in the drop in is refused by name under (b). (b)
///     Else the drop in that
///     `bootstrap.sh plugins` leaves for the dispatcher's unit,
///     `HOME`/.config/systemd/user/tehas-dispatch.service.d/
///     tehas-adapter.conf, read from the person's home as `lookup` gives
///     it: the directory its `Environment` line names, spaces about it
///     trimmed; a drop in that
///     cannot be read, that names no `TEHAS_ADAPTER_SOCK_DIR`, or that
///     names a blank one, is refused by name. Only the one form that
///     `bootstrap.sh` writes is read, `Environment=TEHAS_ADAPTER_SOCK_DIR=
///     <dir>`: any other form of the line is refused by name. (c) Else,
///     with no drop in: no adapter host for this instance. The plugin
///     part is what serves an instance with an adapter host: every
///     release install carries the adapter's program in libexec, so
///     that program alone is no evidence and the drop in is the one left.
pub fn adapter_sock_dir(lookup: &dyn Fn(&str) -> Option<String>) -> Result<Option<String>, String> {
    if let Some(dir) = lookup(ADAPTER_SOCK_VAR)
        .map(|dir| dir.trim().to_string())
        .filter(|dir| !dir.is_empty())
    {
        return Ok(Some(dir));
    }
    // (b) The drop in of the dispatcher's unit, under the person's home:
    // the units take the directory from that file, and a run from a login
    // shell asks the same file when the environment names nothing.
    let Some(home) = lookup("HOME").filter(|home| !home.is_empty()) else {
        return Ok(None);
    };
    let drop_in = std::path::Path::new(&home)
        .join(".config/systemd/user/tehas-dispatch.service.d")
        .join("tehas-adapter.conf");
    // What stands where the drop in should be is itself the answer only
    // when it says it is gone: a directory on the path that gives no
    // search, and a link whose target is gone, are not an absent drop in.
    // Only the plain NotFound is the absence; every other failed sight,
    // and every failed read of an entry that was sighted, is the refusal
    // by name, so no half-seen drop in sends the caller to gh.
    match std::fs::symlink_metadata(&drop_in) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(refuse_the_drop_in(&drop_in, "cannot be read")),
        Ok(_) => {}
    }
    let text = std::fs::read_to_string(&drop_in)
        .map_err(|_| refuse_the_drop_in(&drop_in, "cannot be read"))?;
    // The line the units take the directory from, last one wins as the
    // unit manager reads the file; one pair of surrounding double quotes
    // comes off the value, the only wrapping such a line can carry.
    let named = text.lines().rev().find_map(|line| {
        line.trim()
            .strip_prefix("Environment=TEHAS_ADAPTER_SOCK_DIR=")
            .map(|value| value.trim().trim_matches('"').trim().to_string())
    });
    match named {
        None => Err(refuse_the_drop_in(
            &drop_in,
            "names no TEHAS_ADAPTER_SOCK_DIR",
        )),
        Some(dir) if dir.trim().is_empty() => Err(refuse_the_drop_in(
            &drop_in,
            "names a blank TEHAS_ADAPTER_SOCK_DIR",
        )),
        Some(dir) => Ok(Some(dir)),
    }
}

/// The reason a drop in that stands where the units' directory should be
/// named gives none: the line names the file itself, the setting it should
/// hold, and the directory the units take there. It never sends the person
/// to unset the environment: on this branch that is no way to read GitHub.
pub fn refuse_the_drop_in(path: &std::path::Path, said: &str) -> String {
    format!(
        "{}: the drop in of the tehas dispatcher unit at {} {said}; the tehas units take the adapter host's socket directory in that file, under /var/lib/tehas/<id>/sock; fix it and run again",
        ADAPTER_SOCK_VAR,
        path.display(),
    )
}

/// Whether the direct path may answer from this environment, the law that
/// keeps a factory behind an industry from being taken for a standalone
/// one. The instance's own file is what tells the truth of an upstream to
/// a plain shell that carries no environment of its own, as the drop in
/// does for the socket directory: `instance.env` in the directory the
/// settings library names (the environment's name of it, else the first
/// line of the person's pointer file, else the default folder), the last
/// line that sets the name read with the renamed reader and judged by the
/// one decision that names an upstream. Ok when no file names one and
/// when none stands to be read; Err with the line naming the file when it
/// names an upstream the stamp could not be made from, so the command
/// refuses and says what is missing rather than dial the entry direct.
pub fn direct_allowed(lookup: &dyn Fn(&str) -> Option<String>) -> Result<(), String> {
    let var = |name: &str| lookup(name).unwrap_or_default().into_bytes();
    let vars = crate::settings::load::Vars::new([
        (b"HOME".to_vec(), var("HOME")),
        (b"TEHAS_INSTANCE_DIR".to_vec(), var("TEHAS_INSTANCE_DIR")),
    ]);
    // A shell that names none itself, as the setting's own rule reads it,
    // chose the direct path knowingly: the file is asked only where the
    // shell knows nothing of an upstream.
    let named = lookup("TEHAS_ADAPTER_UPSTREAM").unwrap_or_default();
    if !named.trim().is_empty() && !crate::settings::load::names_upstream(&named) {
        return Ok(());
    }
    let dir = crate::settings::load::instance_dir(&vars, &ReadFiles);
    let file = dir.file(crate::kept::INSTANCE_ENV);
    let read = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => {
            return Err(format!(
                "{}: the instance's own file cannot be read; fix it and run again",
                file.display()
            ))
        }
    };
    let value =
        crate::settings::renamed::value_in(&read, "TEHAS_ADAPTER_UPSTREAM").unwrap_or_default();
    if crate::settings::load::names_upstream(&value) {
        return Err(format!(
            "TEHAS_ADAPTER_UPSTREAM: {} names the upstream of this instance, which this shell carries nothing of; source the instance's env.sh, or run the command under tehas, so the stamp can be made",
            file.display()
        ));
    }
    Ok(())
}

/// The settings library's host as the direct-path rule asks it: only the
/// read of a file, which is all `instance_dir` reaches for.
struct ReadFiles;

impl crate::settings::load::Host for ReadFiles {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }
    fn source(
        &mut self,
        _file: &str,
        _env: &crate::settings::load::Vars,
    ) -> crate::settings::load::Sourced {
        unreachable!("the direct-path rule sources no file")
    }
    fn cpus(&mut self) -> i64 {
        1
    }
    fn warn(&mut self, _line: &str) {}
}

/// The variable `install.sh --lab-build` sets to `on` while cargo builds, and
/// every other run of it to `off`. Read when this crate is compiled, never
/// while a program runs; rustc names it in the build's dependencies, so cargo
/// builds again when it changes.
pub const LAB_VAR: &str = "TEHAS_LAB_BUILD";

/// Whether `install.sh --lab-build` made this program.
pub fn lab_build() -> bool {
    lab_marker(option_env!("TEHAS_LAB_BUILD"))
}

fn lab_marker(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether this build reads [`TEST_VAR`]: the tests' builds and a lab build.
fn reads_test_var() -> bool {
    reads(cfg!(debug_assertions), option_env!("TEHAS_LAB_BUILD"))
}

/// `debug` is whether the build has debug assertions, `marker` [`LAB_VAR`] as
/// it was when it was compiled.
fn reads(debug: bool, marker: Option<&str>) -> bool {
    debug || lab_marker(marker)
}

/// The shipped features a release holds off: only a test that names one
/// in [`TEST_VAR`] turns it on. The release that lifted plugins emptied
/// this; a later release may hold another feature by naming it here.
const HELD: &[&str] = &[];

fn find(name: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.name == name)
}

fn held(feature: &Feature) -> bool {
    HELD.contains(&feature.name)
}

/// Whether a release turns the feature on when its setting asks: shipped
/// and not held.
fn released(feature: &Feature) -> bool {
    feature.stage == Stage::Shipped && !held(feature)
}

fn usable(feature: &Feature, get: &dyn Fn(&str) -> String) -> bool {
    usable_in(feature, get, reads_test_var())
}

/// `tested` is whether this build reads [`TEST_VAR`].
fn usable_in(feature: &Feature, get: &dyn Fn(&str) -> String, tested: bool) -> bool {
    released(feature)
        || tested
            && get(TEST_VAR)
                .split_whitespace()
                .any(|word| word == feature.name)
}

/// Whether the feature's setting, as `get` gives it, turns it on: a switch
/// set to on, or a selector that names nothing or, once released, names a
/// value its rule takes.
fn turned_on(feature: &Feature, get: &dyn Fn(&str) -> String) -> bool {
    let value = get(feature.setting);
    match feature.shape {
        Shape::Switch => switch(&value) == Some(true),
        Shape::Selector => {
            names_nothing(feature, &value)
                || (released(feature)
                    && crate::settings::rules::check(feature.setting, &value).is_ok())
        }
    }
}

/// Whether the line `value` of a feature's setting asks for it while it is
/// still being built or held: a switch set to on, or a selector that names
/// something.
fn asks(feature: &Feature, value: &str) -> bool {
    match feature.shape {
        Shape::Switch => switch(value) == Some(true),
        Shape::Selector => !names_nothing(feature, value),
    }
}

/// Whether a selector's `value` names nothing: unset and empty always
/// do; the feature's setting may hold the rule that names a word for
/// none, which the load's one decision on the value,
/// [`crate::settings::load::names_upstream`], answers, or it may hold a
/// plain selector, whose words [`crate::settings::rules::selector_names_nothing`]
/// answers. The check of the row and the decision on the value together
/// are the registry's half of the one decision: the load, the setup run
/// and the update's list answer the same question at the same function,
/// so no reader can part from another on what an upstream is or on what
/// a selector names.
fn names_nothing(feature: &Feature, value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    match crate::settings::rules::TABLE
        .iter()
        .find(|s| s.name == feature.setting)
        .map(|s| s.rule)
    {
        Some(crate::settings::rules::Rule::Upstream(_)) => {
            !crate::settings::load::names_upstream(value)
        }
        Some(crate::settings::rules::Rule::Selector) => {
            crate::settings::rules::selector_names_nothing(value)
        }
        _ => false,
    }
}

/// The reason the load gives for a building or held feature's setting
/// `asks`, without the file.
fn asked(feature: &Feature) -> String {
    if feature.stage == Stage::Shipped {
        return match feature.shape {
            Shape::Switch => format!(
                "{} is on and this release does not turn {} on: set it to off or take the line out",
                feature.setting, feature.name
            ),
            Shape::Selector => format!(
                "{} is set and this release does not turn {} on: take the line out",
                feature.setting, feature.name
            ),
        };
    }
    match feature.shape {
        Shape::Switch => format!(
            "{} is on and {} is still being built in this release: set it to off or take the line out",
            feature.setting, feature.name
        ),
        Shape::Selector => format!(
            "{} is set and {} is still being built in this release: take the line out",
            feature.setting, feature.name
        ),
    }
}

/// [`on`] over the variables `get` gives, for the load, which reads its own.
pub fn on_in(name: &str, get: &dyn Fn(&str) -> String) -> bool {
    find(name).is_some_and(|f| usable(f, get) && turned_on(f, get))
}

/// Whether the feature is usable here and its setting turns it on. A name
/// the registry does not hold is off.
pub fn on(name: &str) -> bool {
    on_in(name, &env)
}

/// Every registered feature and whether it is on, in the registry's order.
pub fn flags() -> Vec<(&'static str, bool)> {
    FEATURES.iter().map(|f| (f.name, on(f.name))).collect()
}

/// The programs and the units of the features that are on, in the
/// registry's order: what install.sh installs besides its own list.
pub fn installs_in(get: &dyn Fn(&str) -> String) -> (Vec<&'static str>, Vec<&'static str>) {
    let on: Vec<&Feature> = FEATURES.iter().filter(|f| on_in(f.name, get)).collect();
    (
        on.iter().flat_map(|f| f.programs.iter().copied()).collect(),
        on.iter().flat_map(|f| f.units.iter().copied()).collect(),
    )
}

/// The units any feature installs, whether it is on or not.
pub fn units() -> impl Iterator<Item = &'static str> {
    FEATURES.iter().flat_map(|f| f.units.iter().copied())
}

/// Whether `unit` is a service a timer of `units` starts: it is installed with
/// the timer, but neither enabled nor restarted on its own, which would run
/// its job off schedule.
pub fn timed(unit: &str, units: &[&str]) -> bool {
    unit.strip_suffix(".service")
        .is_some_and(|stem| units.contains(&format!("{stem}.timer").as_str()))
}

/// Whether `unit` is a template, `<name>@.<type>`: it runs only as an
/// instance something starts, so it is installed but never enabled or
/// restarted by name.
pub fn template(unit: &str) -> bool {
    unit.split_once('.')
        .is_some_and(|(stem, _)| stem.ends_with('@'))
}

/// The names of the shipped features: the words they add to `features`.
pub fn shipped() -> Vec<&'static str> {
    FEATURES
        .iter()
        .filter(|f| f.stage == Stage::Shipped)
        .map(|f| f.name)
        .collect()
}

/// Whether the setting is the switch or one of the own settings of a feature
/// this release is still building: a row api/settings-rules.json marks
/// `building`, which is not contract.
pub fn building_setting(name: &str) -> bool {
    FEATURES
        .iter()
        .filter(|f| f.stage == Stage::Building)
        .any(|f| f.setting == name || f.settings.contains(&name))
}

/// A building or held feature's switch set to on, or its selector given a
/// value, as the load refuses it. Err is the reason, without the file.
pub fn refuse_building(get: &dyn Fn(&str) -> String) -> Result<(), String> {
    match FEATURES
        .iter()
        .find(|f| !usable(f, get) && asks(f, &get(f.setting)))
    {
        Some(f) => Err(asked(f)),
        None => Ok(()),
    }
}

/// A line that sets one of a building feature's own settings, as the load
/// refuses it: the feature leaves no setting in use while it is building.
/// `set` answers `Some` with the name to refuse by when the instance gave
/// the name a value; for a family's row (`rules::FAMILY`), by one of the
/// real names the instance set, so the refusal names the line the instance
/// has, as the update's list does. Err is the reason, without the file.
/// A held feature's own settings are not refused: their rules check them.
pub fn refuse_building_settings(
    set: &dyn Fn(&str) -> Option<String>,
    get: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    refuse_settings_of(FEATURES, set, get, reads_test_var())
}

/// [`refuse_building_settings`] over `features`; `tested` is whether this
/// build reads [`TEST_VAR`].
fn refuse_settings_of(
    features: &[Feature],
    set: &dyn Fn(&str) -> Option<String>,
    get: &dyn Fn(&str) -> String,
    tested: bool,
) -> Result<(), String> {
    let building = features
        .iter()
        .filter(|f| f.stage == Stage::Building && !usable_in(f, get, tested));
    for f in building {
        if let Some(name) = f.settings.iter().find_map(|row| set(row)) {
            return Err(format!(
                "{name} is set and {} is still being built in this release: take the line out",
                f.name
            ));
        }
    }
    Ok(())
}

/// Every line of `text`, a file named `file`, that the load refuses for a
/// feature still being built or held: its switch set on, or one of a
/// building feature's own settings given a value. One line each, as the load
/// words it, so an update names them all at once.
pub fn found_in(text: &[u8], file: &str) -> Vec<String> {
    found_in_with(text, file, &env)
}

fn found_in_with(text: &[u8], file: &str, get: &dyn Fn(&str) -> String) -> Vec<String> {
    found_in_of(FEATURES, text, file, get, reads_test_var())
}

/// [`found_in`] over the values a load left after it sourced the file,
/// rather than the file's text: instance.env is shell, and a list that
/// reads its lines by trimming text is a second reader the load can part
/// from on a comment, a quote or a repeated line. `values` is what that
/// source left; `file` is the name the lines say.
pub fn found_in_vars(values: &Vars, file: &str) -> Vec<String> {
    let value = |name: &str| values.is_set(name).then(|| values.text(name));
    // A family's row stands for each name of it the sourced values set.
    let names = |row: &str| -> Vec<String> {
        let Some(front) = row.strip_suffix(crate::settings::rules::FAMILY) else {
            return vec![row.to_string()];
        };
        let front = front.as_bytes();
        let mut names: Vec<String> = values
            .iter()
            .filter(|(k, _)| k.len() > front.len() && k.starts_with(front))
            .map(|(k, _)| String::from_utf8_lossy(k).into_owned())
            .collect();
        names.sort();
        names.dedup();
        names
    };
    found_decided(FEATURES, file, &env, reads_test_var(), &value, &names)
}

/// [`found_in`] over `features`; `tested` is whether this build reads
/// [`TEST_VAR`].
fn found_in_of(
    features: &[Feature],
    text: &[u8],
    file: &str,
    get: &dyn Fn(&str) -> String,
    tested: bool,
) -> Vec<String> {
    let value = |name: &str| crate::settings::renamed::value_in(text, name);
    // A family's row stands for each name of it the file sets.
    let names = |row: &str| -> Vec<String> {
        let Some(front) = row.strip_suffix(crate::settings::rules::FAMILY) else {
            return vec![row.to_string()];
        };
        let mut names: Vec<String> = text
            .split(|b| *b == b'\n')
            .filter_map(|line| {
                let line = crate::settings::load::bare_line(line);
                let name = line.split(|b| *b == b'=').next()?;
                let name = String::from_utf8_lossy(name).into_owned();
                (name.len() > front.len() && name.starts_with(front)).then_some(name)
            })
            .collect();
        names.sort();
        names.dedup();
        names
    };
    found_decided(features, file, get, tested, &value, &names)
}

/// The lines of one reading of the values: `value` answers the value a name
/// holds, None when the reading leaves the name out, and `names` answers the
/// real names a family row stands for. `file` is the name said in the lines.
fn found_decided(
    features: &[Feature],
    file: &str,
    get: &dyn Fn(&str) -> String,
    tested: bool,
    value: &dyn Fn(&str) -> Option<String>,
    names: &dyn Fn(&str) -> Vec<String>,
) -> Vec<String> {
    let mut found = Vec::new();
    for f in features.iter().filter(|f| !usable_in(f, get, tested)) {
        if asks(f, &value(f.setting).unwrap_or_default()) {
            found.push(format!("{} (see {file})", asked(f)));
        }
        if f.stage == Stage::Shipped {
            continue;
        }
        let set = f.settings.iter().flat_map(|row| names(row));
        for name in set.filter(|n| value(n).is_some_and(|v| !v.is_empty())) {
            found.push(format!(
                "{name} is set and {} is still being built in this release: take the line out (see {file})",
                f.name
            ));
        }
    }
    found
}

/// Why `what` cannot run while the feature is not on, or Ok when it is. The
/// words every refusal of a part of a feature says, so the load, the poll and
/// a command name the feature and its switch the same way.
pub fn needs(name: &str, what: &str, get: &dyn Fn(&str) -> String) -> Result<(), String> {
    let Some(f) = find(name) else {
        return Err(format!(
            "{what} needs {name}, which this release does not have"
        ));
    };
    if on_in(name, get) {
        Ok(())
    } else if !usable(f, get) && f.stage == Stage::Shipped {
        Err(format!(
            "{what} needs the feature {name}, and this release does not turn {name} on"
        ))
    } else if !usable(f, get) {
        Err(format!(
            "{what} needs the feature {name}, and {name} is still being built in this release"
        ))
    } else {
        Err(match f.shape {
            Shape::Switch => format!("{what} needs the feature {name}: set {}=on", f.setting),
            Shape::Selector => format!(
                "{what} needs the feature {name}: take the {} line out",
                f.setting
            ),
        })
    }
}

/// What [`TEST_VAR`] comes to, for health and `tehas status`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tested {
    /// Whether this build reads it.
    pub read: bool,
    /// Whether this is a lab build ([`lab_build`]).
    pub lab: bool,
    /// Whether it is set and not blank.
    pub set: bool,
    /// The features it names that a release does not turn on, building or
    /// held, in the registry's order.
    pub features: Vec<&'static str>,
}

/// [`Tested`] in this environment: None while the variable is unset or blank
/// and this is no lab build, so the tests' own builds say nothing of it. A
/// release reads it never; a build with debug assertions or a lab build,
/// always.
pub fn test_features() -> Option<Tested> {
    test_features_in(&env, reads_test_var(), lab_build())
}

/// [`test_features`] over the variables `get` gives; `read` is whether this
/// build reads [`TEST_VAR`] and `lab` whether it is a lab build.
pub fn test_features_in(get: &dyn Fn(&str) -> String, read: bool, lab: bool) -> Option<Tested> {
    let value = get(TEST_VAR);
    let set = !value.trim().is_empty();
    if !set && !lab {
        return None;
    }
    let features = FEATURES
        .iter()
        .filter(|f| !released(f) && value.split_whitespace().any(|w| w == f.name))
        .map(|f| f.name)
        .collect();
    Some(Tested {
        read,
        lab,
        set,
        features,
    })
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> String {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name: &str| map.get(name).cloned().unwrap_or_default()
    }

    fn tested(read: bool, lab: bool, set: bool, features: &[&'static str]) -> Option<Tested> {
        Some(Tested {
            read,
            lab,
            set,
            features: features.to_vec(),
        })
    }

    /// A factory of its own is sent to root's step, and one that an industry
    /// runs to the industry's command and to no step by hand.
    #[test]
    fn what_finds_no_site_names_the_step_of_its_kind_of_factory() {
        let said = |set: &str| {
            let var = |name: &str| if name == set { "x" } else { "" }.to_string();
            no_site_on("the ticket reads", &var)
        };
        let start = "no site serves the ticket reads: ";
        let own = said("");
        assert!(own.starts_with(start), "{own}");
        let step = "sudo /opt/tehas/bootstrap.sh plugins <user> --repo <owner/name>";
        assert!(own.contains(step), "{own}");
        assert!(!own.contains("industry"), "{own}");
        for name in ["TEHAS_MANAGER_NAME", "TEHAS_MANAGER_VERSION"] {
            let run = said(name);
            assert!(run.starts_with(start), "{run}");
            assert!(
                run.ends_with(": sudo industry factory create <name>"),
                "{run}"
            );
            assert!(!run.contains("bootstrap.sh"), "{run}");
        }
    }

    #[test]
    fn the_test_variable_is_reported_only_when_set_and_names_only_building_features() {
        assert_eq!(test_features_in(&vars(&[]), true, false), None);
        assert_eq!(
            test_features_in(&vars(&[(TEST_VAR, " ")]), true, false),
            None
        );
        // Plugins has lifted and lean ships in 2.4: naming either names no
        // feature a release does not turn on, so only the building feature
        // is listed.
        assert_eq!(
            test_features_in(
                &vars(&[(TEST_VAR, "plugins nothing lean work-orders")]),
                true,
                false
            ),
            tested(true, false, true, &["work-orders"])
        );
        // A release does not read it, and says what it names all the same.
        assert_eq!(
            test_features_in(&vars(&[(TEST_VAR, "work-orders")]), false, false),
            tested(false, false, true, &["work-orders"])
        );
        assert_eq!(
            test_features_in(&vars(&[(TEST_VAR, "nothing")]), true, false),
            tested(true, false, true, &[])
        );
    }

    #[test]
    fn a_lab_build_is_reported_with_the_test_variable_unset() {
        assert_eq!(
            test_features_in(&vars(&[]), true, true),
            tested(true, true, false, &[])
        );
        assert_eq!(
            test_features_in(&vars(&[(TEST_VAR, "work-orders")]), true, true),
            tested(true, true, true, &["work-orders"])
        );
        // Naming lifted plugins alone asks for nothing a release holds off.
        assert_eq!(
            test_features_in(&vars(&[(TEST_VAR, "plugins")]), true, true),
            tested(true, true, true, &[])
        );
    }

    #[test]
    fn only_the_word_on_marks_a_lab_build() {
        assert!(lab_marker(Some("on")));
        for other in [None, Some(""), Some("off"), Some("true"), Some(" on")] {
            assert!(!lab_marker(other), "{other:?}");
        }
    }

    #[test]
    fn install_and_the_release_name_the_lab_variable_this_crate_reads() {
        let this = include_str!("features.rs");
        assert!(this.contains(&format!("option_env!(\"{LAB_VAR}\")")));
        // Every run of install.sh says on or off, so the caller's environment
        // never decides; the release builds with it unset.
        let install = include_str!("../../../install.sh");
        assert!(install.contains(&format!("{LAB_VAR}=\"$lab\"")));
        let release = include_str!("../../../.github/workflows/release.yml");
        assert!(release.contains("scripts/build-programs.sh"));
        let build = include_str!("../../../scripts/build-programs.sh");
        let unset = build.find(&format!("unset {LAB_VAR}\n"));
        let cargo = build.find("cargo build --release");
        assert!(
            matches!((unset, cargo), (Some(u), Some(b)) if u < b),
            "scripts/build-programs.sh unsets {LAB_VAR} before it builds"
        );
    }

    #[test]
    fn a_lab_build_reads_the_test_variable_and_a_release_does_not() {
        let get = vars(&[(TEST_VAR, "work-orders")]);
        let orders = find("work-orders").unwrap();
        assert!(usable_in(orders, &get, reads(false, Some("on"))));
        assert!(usable_in(orders, &get, reads(true, None)));
        assert!(!usable_in(orders, &get, reads(false, Some("off"))));
        assert!(!usable_in(orders, &get, reads(false, None)));
        // Plugins has lifted: a release turns it on without the variable.
        let plugins = find("plugins").unwrap();
        assert!(usable_in(plugins, &vars(&[]), false));
    }

    #[test]
    fn the_contract_page_says_what_each_feature_leaves_visible_while_it_is_off() {
        let page = include_str!("../../../host/docs/contract.md");
        for f in FEATURES {
            let heading = format!("\n### {}\n", f.name);
            assert!(page.contains(&heading), "contract.md has no {heading:?}");
        }
    }

    /// The row of a setting: of an instance, or of the host.
    fn row_of(name: &str) -> Option<&'static crate::settings::rules::Setting> {
        use crate::settings::rules::{HOST, TABLE};
        TABLE.iter().chain(HOST).find(|s| s.name == name)
    }

    #[test]
    fn every_feature_has_a_lower_case_word_and_a_tehas_switch() {
        let mut names: Vec<&str> = FEATURES.iter().map(|f| f.name).collect();
        for f in FEATURES {
            assert!(!f.name.is_empty());
            assert!(f.name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
            assert!(f.setting.starts_with("TEHAS_"), "{}", f.setting);
            assert!(crate::version::is_tag(f.since), "{}", f.since);
            assert!(
                row_of(f.setting).is_some(),
                "{} has no row in a settings table",
                f.setting
            );
        }
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), FEATURES.len());
    }

    #[test]
    fn a_building_setting_is_a_building_features_switch_or_own_setting() {
        for name in [
            "TEHAS_WORK_ORDERS",
            "TEHAS_PLACEMENT",
            "TEHAS_ADAPTER_EGRESS",
            "TEHAS_ADAPTER_EGRESS_DENY",
        ] {
            assert!(building_setting(name), "{name}");
        }
        for name in [
            "TEHAS_REPO",
            "TEHAS_DRIVER",
            "TEHAS_LEAN",
            "TEHAS_NOPE",
            "TEHAS_PLUGIN",
            "TEHAS_PLUGINS",
            "TEHAS_ADAPTER",
            "TEHAS_ADAPTER_UPSTREAM",
            "TEHAS_ADAPTER_UPSTREAM_SPKI",
            "TEHAS_ADAPTER_UPSTREAM_CERT",
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
        ] {
            assert!(!building_setting(name), "{name}");
        }
    }

    #[test]
    fn lean_ships_and_follows_its_switch_in_every_build() {
        let name = "lean";
        assert_eq!(find(name).map(|f| f.stage), Some(Stage::Shipped));
        assert!(shipped().contains(&name));
        for value in ["on", "1"] {
            assert!(on_in(name, &vars(&[("TEHAS_LEAN", value)])), "{value}");
        }
        for value in ["off", "0", ""] {
            assert!(!on_in(name, &vars(&[("TEHAS_LEAN", value)])), "{value}");
        }
        // A shipped switch is no refusal, and the test variable names nothing.
        assert_eq!(refuse_building(&vars(&[("TEHAS_LEAN", "on")])), Ok(()));
        assert_eq!(refuse_building(&vars(&[])), Ok(()));
    }

    /// The reason a held shipped feature's switch is refused, without the
    /// file: what [`asked`] says of a shipped switch, which is what a
    /// release gives a feature it names in HELD. Plugins lifted in this
    /// release, so the words wait for the next held feature.
    const HELD: &str = "TEHAS_PLUGIN is on and this release does not turn plugins on: set it to off or take the line out";

    /// The plugins row as it was while plugins was building, so the rules
    /// of a building feature stay held by plugins' own names.
    fn building_plugins() -> Feature {
        Feature {
            stage: Stage::Building,
            ..*find("plugins").unwrap()
        }
    }

    /// `.tehas/features.toml` is the standard's record of the features and
    /// this registry is what tehas runs by: they name the same ones, in the
    /// same state.
    #[test]
    fn the_record_of_the_features_and_the_registry_agree() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tehas/features.toml");
        let record: toml::Table = std::fs::read_to_string(file).unwrap().parse().unwrap();
        let recorded: BTreeMap<&str, &str> = record["features"]
            .as_table()
            .unwrap()
            .iter()
            .map(|(name, f)| (name.as_str(), f["state"].as_str().unwrap()))
            .collect();
        let here: BTreeMap<&str, &str> = FEATURES
            .iter()
            .map(|f| match f.stage {
                Stage::Building => (f.name, "building"),
                Stage::Shipped => (f.name, "shipped"),
            })
            .collect();
        assert_eq!(
            recorded, here,
            "write .tehas/jigs/specs/feature/<name>.toml, then tehas-jig apply"
        );
    }

    #[test]
    fn what_has_shipped_is_named_in_the_registrys_order() {
        for name in [
            "plugins",
            "adapter",
            "adapter-upstream",
            "lean",
            "read-interface",
        ] {
            assert_eq!(find(name).map(|f| f.stage), Some(Stage::Shipped), "{name}");
            assert!(!building_setting(find(name).unwrap().setting), "{name}");
        }
        assert_eq!(
            shipped(),
            [
                "plugins",
                "adapter",
                "adapter-upstream",
                "lean",
                "read-interface"
            ]
        );
        assert_eq!(find("adapter").unwrap().programs, ["tehas-adapter"]);
        assert_eq!(find("adapter").unwrap().units, &[] as &[&str]);
        for f in ["plugins", "adapter-upstream"] {
            for setting in find(f).unwrap().settings {
                assert!(!building_setting(setting), "{setting}");
            }
        }
    }

    #[test]
    fn the_held_words_wait_for_the_next_shipped_feature_a_release_holds() {
        // HELD is empty: no feature is held in this release. The held
        // words are what asked says of a shipped switch, so the next
        // feature named in HELD is refused with them.
        assert!(super::HELD.is_empty());
        assert_eq!(asked(find("plugins").unwrap()), HELD.to_string());
        let reason = asked(find("plugins").unwrap());
        assert!(reason.contains("TEHAS_PLUGIN") && reason.contains("plugins"));
        assert!(!reason.contains("still being built"));
    }

    #[test]
    fn a_release_turns_plugins_on_with_its_switch() {
        let plugins = find("plugins").unwrap();
        for value in ["on", "1"] {
            let get = vars(&[("TEHAS_PLUGIN", value)]);
            // The hold is lifted: the load refuses nothing and the switch
            // rules in a release as it does in a test.
            assert_eq!(refuse_building(&get), Ok(()), "{value}");
            assert!(on_with("plugins", &get, false), "{value}");
            assert!(usable_in(plugins, &get, false));
            assert_eq!(needs("plugins", "tehas plugin", &get), Ok(()));
            // Naming the lifted feature in the test variable changes nothing.
            let named = vars(&[("TEHAS_PLUGIN", value), (TEST_VAR, "plugins")]);
            assert!(on_with("plugins", &named, true), "{value}");
            assert_eq!(refuse_building(&named), Ok(()));
        }
        for value in ["off", "0", ""] {
            let get = vars(&[("TEHAS_PLUGIN", value)]);
            assert_eq!(refuse_building(&get), Ok(()), "{value}");
            assert!(!on_with("plugins", &get, false), "{value}");
            assert!(!on_with("plugins", &get, true), "{value}");
            assert_eq!(
                needs("plugins", "tehas plugin", &get),
                Err("tehas plugin needs the feature plugins: set TEHAS_PLUGIN=on".to_string())
            );
        }
        assert_eq!(refuse_building(&vars(&[])), Ok(()));
        assert!(flags().contains(&("plugins", false)));
        // The gate is a program and a unit of the feature: the switch alone
        // installs both, and off installs neither.
        let on = installs_in(&vars(&[("TEHAS_PLUGIN", "on")]));
        assert_eq!(on.0, ["tehas-plugin-gate", "tehas-adapter"]);
        assert_eq!(on.1, ["tehas-plugin-gate.service"]);
        assert_eq!(installs_in(&vars(&[("TEHAS_PLUGIN", "off")])).1.len(), 0);
    }

    #[test]
    fn the_own_settings_of_plugins_are_checked_by_their_rules_not_the_registry() {
        for setting in find("plugins").unwrap().settings {
            let real = if setting.ends_with(crate::settings::rules::FAMILY) {
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN"
            } else {
                setting
            };
            let set = |n: &str| (n == *setting).then(|| real.to_string());
            assert_eq!(
                refuse_building_settings(&set, &vars(&[])),
                Ok(()),
                "{setting}"
            );
        }
        // The update names nothing of plugins, the switch lifted and the
        // settings checked by their own rules.
        let text = b"TEHAS_REPO=acme/widget\nexport TEHAS_PLUGIN=on\nTEHAS_PLUGINS='floorplan'\nTEHAS_PLUGIN_GRANTS_FLOORPLAN='0123 view'\n";
        assert!(found_in_with(text, "/i/instance.env", &vars(&[])).is_empty());
        assert!(found_in_with(text, "f", &vars(&[(TEST_VAR, "plugins")])).is_empty());
    }

    #[test]
    fn a_building_copy_of_plugins_keeps_the_building_words() {
        let copy = building_plugins();
        assert_eq!(
            asked(&copy),
            "TEHAS_PLUGIN is on and plugins is still being built in this release: set it to off or take the line out"
        );
        let on = vars(&[("TEHAS_PLUGIN", "on")]);
        assert!(asks(&copy, "on") && asks(&copy, "1") && !asks(&copy, "off"));
        assert!(!usable_in(&copy, &on, true));
        assert!(!usable_in(&copy, &on, false));
        let named = vars(&[("TEHAS_PLUGIN", "on"), (TEST_VAR, "plugins")]);
        assert!(usable_in(&copy, &named, true));
        assert!(!usable_in(&copy, &named, false));
    }

    #[test]
    fn a_building_copy_of_plugins_refuses_its_switch_and_every_own_setting() {
        let copy = [building_plugins()];
        let none = vars(&[]);
        for setting in copy[0].settings {
            let real = if setting.ends_with(crate::settings::rules::FAMILY) {
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN"
            } else {
                setting
            };
            let set = |n: &str| (n == *setting).then(|| real.to_string());
            assert_eq!(
                refuse_settings_of(&copy, &set, &none, true),
                Err(format!("{real} is set and plugins is still being built in this release: take the line out"))
            );
            let tested = vars(&[(TEST_VAR, "plugins")]);
            assert_eq!(refuse_settings_of(&copy, &set, &tested, true), Ok(()));
            assert!(refuse_settings_of(&copy, &set, &tested, false).is_err());
        }
        let text = b"TEHAS_REPO=acme/widget\nexport TEHAS_PLUGIN=on\nTEHAS_PLUGIN_GRANTS_FLOORPLAN='0123 view'\nTEHAS_PLUGIN_GRANTS_B=\nTEHAS_PLUGIN_GRANTS_=x\n# TEHAS_PLUGIN_GRANTS_C=x\n";
        assert_eq!(
            found_in_of(&copy, text, "/i/instance.env", &none, true),
            [
                "TEHAS_PLUGIN is on and plugins is still being built in this release: set it to off or take the line out (see /i/instance.env)",
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN is set and plugins is still being built in this release: take the line out (see /i/instance.env)",
            ]
        );
        let tested = vars(&[(TEST_VAR, "plugins")]);
        assert!(found_in_of(&copy, text, "/i/instance.env", &tested, true).is_empty());
    }

    #[test]
    fn the_adapter_is_shipped_and_its_registry_refuses_no_value() {
        let name = "adapter";
        let adapter = find(name).unwrap();
        assert_eq!(adapter.shape, Shape::Selector);
        assert_eq!(adapter.settings, &[] as &[&str]);
        assert!(shipped().contains(&name));
        assert!(flags().contains(&(name, true)));
        assert!(!building_setting("TEHAS_ADAPTER"));
        // The registry refuses no value: the rule does (settings/rules.rs).
        for value in ["on", "off", "1", "0", "builtin", "plugin:github@0123"] {
            assert_eq!(
                refuse_building(&vars(&[("TEHAS_ADAPTER", value)])),
                Ok(()),
                "{value}"
            );
        }
        assert!(found_in_with(b"TEHAS_ADAPTER=on\n", "f", &vars(&[])).is_empty());
        assert_eq!(installs_in(&vars(&[])), (vec!["tehas-adapter"], vec![]));
        assert_eq!(needs(name, "x", &vars(&[])), Ok(()));
    }

    #[test]
    fn the_adapter_host_program_is_the_adapters_and_not_its_upstreams() {
        assert_eq!(find("adapter").unwrap().programs, ["tehas-adapter"]);
        assert_eq!(find("adapter-upstream").unwrap().programs, [] as [&str; 0]);
        // Named with the selector unset or empty, the adapter installs it.
        for pairs in [
            &[(TEST_VAR, "adapter")][..],
            &[(TEST_VAR, "adapter"), ("TEHAS_ADAPTER", "")][..],
        ] {
            assert_eq!(
                installs_in(&vars(pairs)),
                (vec!["tehas-adapter"], vec![]),
                "{pairs:?}"
            );
        }
        // The selector given a value turns the adapter off: nothing for it.
        let refused = vars(&[(TEST_VAR, "adapter"), ("TEHAS_ADAPTER", "on")]);
        assert_eq!(installs_in(&refused), (vec![], vec![]));
        // Naming only the upstream adds nothing to what the adapter installs.
        let upstream = vars(&[(TEST_VAR, "adapter-upstream")]);
        assert_eq!(installs_in(&upstream), installs_in(&vars(&[])));
    }

    #[test]
    fn the_adapter_host_is_taken_only_installed_and_with_its_socket_directory_named() {
        let home = std::env::temp_dir().join(format!("fe-{}-home", std::process::id()));
        std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
        std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
        let bare = std::env::temp_dir().join(format!("fe-{}-bare", std::process::id()));
        let lookup = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| v.to_string())
            }
        };
        // (variables, home, taken). Set but empty is taken: the caller's
        // preflight stops on it. Only unset is direct.
        type Row<'a> = (
            &'static [(&'static str, &'static str)],
            Option<&'a Path>,
            bool,
        );
        let cases: &[Row] = &[
            (
                &[(GH_STUB_VAR, "1"), (ADAPTER_SOCK_VAR, "/run/x")],
                Some(&home),
                false,
            ),
            (&[(ADAPTER_SOCK_VAR, "/run/x")], Some(&bare), false),
            (&[(ADAPTER_SOCK_VAR, "/run/x")], None, false),
            (&[], Some(&home), false),
            (
                &[(ADAPTER_SOCK_VAR, "/run/x"), ("TEHAS_ADAPTER", "on")],
                Some(&home),
                false,
            ),
            (&[(ADAPTER_SOCK_VAR, "/run/x")], Some(&home), true),
            (&[(ADAPTER_SOCK_VAR, "")], Some(&home), true),
            (&[(ADAPTER_SOCK_VAR, " ")], Some(&home), true),
        ];
        for (pairs, at, want) in cases {
            assert_eq!(
                adapter_host_in(&lookup(pairs), *at),
                *want,
                "{pairs:?} {at:?}"
            );
        }
        // Set, not UTF-8: taken. The row sets variables, so it stands
        // alone in its own binary, tests/adapter_env_lookup.rs.
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The installed-and-on half of [`adapter_host_in`] on its own: the
    /// feature set installs `tehas-adapter` and the program is the home's,
    /// with the socket directory nowhere in the question.
    #[test]
    fn the_adapter_host_is_installed_when_the_feature_and_the_program_are_there() {
        let home = std::env::temp_dir().join(format!("fe-{}-inhalf", std::process::id()));
        std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
        std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
        let bare = std::env::temp_dir().join(format!("fe-{}-inhalf-bare", std::process::id()));
        let lookup = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| v.to_string())
            }
        };
        // (variables, home, installed). A selector given a value turns the
        // adapter off, and then its program is no adapter host.
        type Row<'a> = (
            &'static [(&'static str, &'static str)],
            Option<&'a Path>,
            bool,
        );
        let cases: &[Row] = &[
            (&[], Some(&home), true),
            (&[], Some(&bare), false),
            (&[], None, false),
            (&[("TEHAS_ADAPTER", "on")], Some(&home), false),
            (&[(ADAPTER_SOCK_VAR, "/run/x")], Some(&home), true),
        ];
        for (pairs, at, want) in cases {
            assert_eq!(
                adapter_installed_in(&lookup(pairs), *at),
                *want,
                "{pairs:?} {at:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// [`on_in`] for a build that reads [`TEST_VAR`] (`tested`) or not.
    fn on_with(name: &str, get: &dyn Fn(&str) -> String, tested: bool) -> bool {
        find(name).is_some_and(|f| usable_in(f, get, tested) && turned_on(f, get))
    }

    /// The variables of a case, then whether the feature is on in a test or
    /// lab build, and in a release.
    type Case<'a> = (&'a [(&'a str, &'a str)], bool, bool);

    #[test]
    fn the_adapter_is_on_with_the_selector_unset_or_empty_in_every_build() {
        let named = (TEST_VAR, "adapter");
        let cases: &[Case] = &[
            // (variables, in a test or lab build, in a release)
            (&[], true, true),
            (&[("TEHAS_ADAPTER", "")], true, true),
            (&[named], true, true),
            (&[named, ("TEHAS_ADAPTER", "")], true, true),
            (&[("TEHAS_ADAPTER", "on")], false, false),
            (&[named, ("TEHAS_ADAPTER", "1")], false, false),
            // The words the 2.0 manual wrote for the default behave as
            // unset in every reader (tehas-app/tehas-factory#5110).
            (&[("TEHAS_ADAPTER", "off")], true, true),
            (&[("TEHAS_ADAPTER", "0")], true, true),
            (&[("TEHAS_ADAPTER", "plugin:github@0123")], false, false),
            (&[(TEST_VAR, "plugins")], true, true),
            (&[(TEST_VAR, "adapter-upstream")], true, true),
        ];
        for (pairs, tested, release) in cases {
            let get = vars(pairs);
            assert_eq!(
                on_with("adapter", &get, true),
                *tested,
                "test build {pairs:?}"
            );
            assert_eq!(
                on_with("adapter", &get, false),
                *release,
                "release {pairs:?}"
            );
        }
        assert!(on_in("adapter", &vars(&[])));
        assert!(on_in("adapter", &vars(&[("TEHAS_ADAPTER", "")])));
        // Choosing the default does what empty does: the one plugin name
        // of the default, read from the release's default entries and its
        // pin, keeps the feature on in every build too (tehas-app/tehas-factory#5094).
        let chosen = release_adapter_plugin(
            include_bytes!("../../../api/plugins-default"),
            include_str!("../../../api/adapter/component.pin"),
        )
        .expect("the release's default entries name their adapter");
        assert!(on_with(
            "adapter",
            &vars(&[("TEHAS_ADAPTER", chosen.as_str())]),
            true
        ));
        assert!(on_with(
            "adapter",
            &vars(&[("TEHAS_ADAPTER", chosen.as_str())]),
            false
        ));
    }

    #[test]
    fn a_selector_feature_needs_its_line_taken_out() {
        let tested = vars(&[("TEHAS_ADAPTER", "on")]);
        assert_eq!(
            needs("adapter", "the adapter host", &tested),
            Err(
                "the adapter host needs the feature adapter: take the TEHAS_ADAPTER line out"
                    .to_string()
            )
        );
        assert_eq!(
            needs("adapter", "x", &vars(&[(TEST_VAR, "adapter")])),
            Ok(())
        );
    }

    #[test]
    fn adapter_upstream_has_shipped_and_refuses_none_of_its_names() {
        let name = "adapter-upstream";
        let shipped = shipped();
        let at = shipped.iter().position(|n| *n == name);
        let adapter = shipped.iter().position(|n| *n == "adapter");
        assert!(
            matches!((adapter, at), (Some(a), Some(u)) if u == a + 1),
            "{shipped:?}"
        );
        let upstream = find(name).unwrap();
        assert_eq!(upstream.stage, Stage::Shipped);
        assert_eq!(
            (upstream.setting, upstream.shape, upstream.since),
            ("TEHAS_ADAPTER_UPSTREAM", Shape::Selector, "v2.0.0-beta.1")
        );
        assert_eq!(
            upstream.settings,
            [
                "TEHAS_ADAPTER_UPSTREAM_SPKI",
                "TEHAS_ADAPTER_UPSTREAM_CERT",
                "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
            ]
        );
        assert_eq!(upstream.programs, [] as [&str; 0]);
        assert_eq!(upstream.units, [] as [&str; 0]);
        let lines = [
            ("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org:8443"),
            ("TEHAS_ADAPTER_UPSTREAM_SPKI", "0123"),
            ("TEHAS_ADAPTER_UPSTREAM_CERT", "/h/adapter.crt"),
            ("TEHAS_ADAPTER_UPSTREAM_CERT_KEY", "/h/adapter.key"),
        ];
        for (setting, _) in lines {
            assert!(!building_setting(setting), "{setting}");
            let set = |n: &str| (n == setting).then(|| n.to_string());
            assert_eq!(
                refuse_building_settings(&set, &vars(&[])),
                Ok(()),
                "{setting}"
            );
        }
        // The selector naming an upstream is its rule's to check.
        assert_eq!(refuse_building(&vars(&lines[..1])), Ok(()));
        assert_eq!(refuse_building(&vars(&lines)), Ok(()));
        let all = |n: &str| lines.iter().any(|(k, _)| *k == n).then(|| n.to_string());
        assert_eq!(refuse_building_settings(&all, &vars(&lines)), Ok(()));
        let text = b"TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org:8443\nTEHAS_ADAPTER_UPSTREAM_SPKI=0123\nTEHAS_ADAPTER_UPSTREAM_CERT=/h/adapter.crt\nTEHAS_ADAPTER_UPSTREAM_CERT_KEY=/h/adapter.key\n";
        assert!(found_in_with(text, "f", &vars(&[])).is_empty());
        // It installs nothing beside what is installed without it.
        assert_eq!(installs_in(&vars(&lines)), installs_in(&vars(&[])));
    }

    /// `direct` names no upstream, as unset and empty do: no reader of the
    /// registry takes it as a value of the selector.
    #[test]
    fn direct_is_no_upstream_to_every_reader_of_the_registry() {
        let name = "adapter-upstream";
        let tested = |value: &str| on_in(name, &vars(&[("TEHAS_ADAPTER_UPSTREAM", value)]));
        for none in ["", "direct"] {
            let set = vars(&[("TEHAS_ADAPTER_UPSTREAM", none)]);
            assert_eq!(refuse_building(&set), Ok(()), "{none:?}");
            assert!(tested(none), "{none:?}");
            let line = format!("TEHAS_ADAPTER_UPSTREAM={none}\n");
            assert!(
                found_in_with(line.as_bytes(), "f", &vars(&[])).is_empty(),
                "{none:?}"
            );
        }
        assert!(tested("") && tested("https://adapter.example.org"));
        let upstream = vars(&[("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org")]);
        assert_eq!(refuse_building(&upstream), Ok(()));
        // The adapter's own selector takes no word: `direct` is refused there.
        let adapter = vars(&[("TEHAS_ADAPTER", "direct")]);
        assert!(!on_in("adapter", &adapter));
    }

    /// A shipped selector is on with any value its rule takes: naming a
    /// choice never turns the feature off.
    #[test]
    fn a_shipped_selector_is_on_with_every_value_its_rule_takes() {
        let name = "adapter-upstream";
        for value in ["", "direct", "https://adapter.example.org:8443"] {
            let get = vars(&[("TEHAS_ADAPTER_UPSTREAM", value)]);
            assert!(on_with(name, &get, true), "test build {value:?}");
            assert!(on_with(name, &get, false), "release {value:?}");
        }
        assert!(on_with(name, &vars(&[]), false));
        // The adapter's rule takes the one name of the release's default
        // and nothing else: on with that name as with the empty line, off
        // for every other text (tehas-app/tehas-factory#5094).
        for value in ["", "on", "direct", "builtin", "plugin:github@0123"] {
            let get = vars(&[("TEHAS_ADAPTER", value)]);
            assert_eq!(
                on_with("adapter", &get, false),
                value.is_empty(),
                "{value:?}"
            );
        }
        let chosen = release_adapter_plugin(
            include_bytes!("../../../api/plugins-default"),
            include_str!("../../../api/adapter/component.pin"),
        )
        .expect("the release's default entries name their adapter");
        let get = vars(&[("TEHAS_ADAPTER", chosen.as_str())]);
        assert!(on_with("adapter", &get, false), "release {chosen:?}");
        assert!(on_with("adapter", &get, true), "test build {chosen:?}");
        assert!(on_with("adapter", &vars(&[]), false));
    }

    /// The one reading of the upstream feature, for every reader the
    /// table can hand: at each value the rule table hands the registry,
    /// what `flags` reports, what the feature adds to the install list,
    /// what `needs` says and whether the feature reads as on all agree
    /// with each other and with the contract's flag sentence: the
    /// release has the feature with every value its rule takes, named
    /// or not. A malformed value is the load's to stop on before any
    /// reader sees it, so the registry never reads the feature as asked
    /// for: the needs wording a building selector would get, the line
    /// taken out, is pinned all the same.
    #[test]
    fn the_upstream_reads_on_in_every_reader_at_every_value_the_table_hands_it() {
        let name = "adapter-upstream";
        let contract = include_str!("../../../host/docs/contract.md")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            contract.contains("`flags.adapter-upstream` reports that this release has the feature, and `TEHAS_ADAPTER_UPSTREAM` says which upstream the adapter host speaks to."),
            "contract.md does not say what the flag reports"
        );
        let base = installs_in(&vars(&[]));
        // The release's own reading, with no line: flags and on agree.
        assert!(flags().contains(&(name, true)));
        assert!(on_in(name, &vars(&[])));
        for value in ["", "direct", "https://a.example"] {
            let get = vars(&[("TEHAS_ADAPTER_UPSTREAM", value)]);
            assert!(on_in(name, &get), "{value:?}");
            assert_eq!(
                needs(name, "the upstream", &get),
                Ok(()),
                "{value:?} reads on, so it needs nothing"
            );
            assert_eq!(installs_in(&get), base, "{value:?}");
        }
        // The rule refuses a malformed value, so the load stops before
        // any reader of the registry sees it. The registry's own answer
        // on such a value is the building wording, the line out.
        let malformed = "https://192.0.2.4";
        assert!(crate::settings::rules::check("TEHAS_ADAPTER_UPSTREAM", malformed).is_err());
        let get = vars(&[("TEHAS_ADAPTER_UPSTREAM", malformed)]);
        assert!(!on_in(name, &get), "{malformed:?}");
        assert_eq!(
            needs(name, "the upstream", &get),
            Err(format!(
                "the upstream needs the feature {name}: take the TEHAS_ADAPTER_UPSTREAM line out"
            ))
        );
        assert_eq!(installs_in(&get), base);
    }

    /// The registry's names-none reading and the load's `names_upstream`
    /// answer alike on every kind of value: one decision, asked in two
    /// places, can never part.
    #[test]
    fn the_registry_and_the_load_answer_the_upstream_naming_none_alike() {
        let feature = find("adapter-upstream").unwrap();
        for value in [
            "",
            "direct",
            "https://a.example",
            "https://localhost",
            "https://gw.localhost",
            "DIRECT",
            " https://a.example",
            "https://192.0.2.4",
        ] {
            assert_eq!(
                names_nothing(feature, value),
                !crate::settings::load::names_upstream(value),
                "{value:?}"
            );
        }
    }

    #[test]
    fn adapter_egress_is_building_and_refuses_its_switch_the_deny_and_the_origins() {
        let name = "adapter-egress";
        let on = ("TEHAS_ADAPTER_EGRESS", "on");
        assert_eq!(
            refuse_building(&vars(&[on])),
            Err("TEHAS_ADAPTER_EGRESS is on and adapter-egress is still being built in this release: set it to off or take the line out".to_string())
        );
        assert_eq!(refuse_building(&vars(&[on, (TEST_VAR, name)])), Ok(()));
        for value in ["off", "0", ""] {
            let get = vars(&[("TEHAS_ADAPTER_EGRESS", value)]);
            assert_eq!(refuse_building(&get), Ok(()), "{value}");
        }
        assert!(building_setting("TEHAS_ADAPTER_EGRESS"));
        // Naming the adapter or its upstream leaves them refused.
        let adapter = vars(&[(TEST_VAR, "adapter adapter-upstream")]);
        let tested = vars(&[(TEST_VAR, name)]);
        for (setting, real) in [
            ("TEHAS_ADAPTER_EGRESS_DENY", "TEHAS_ADAPTER_EGRESS_DENY"),
            (
                "TEHAS_PLUGIN_ORIGINS_<NAME>",
                "TEHAS_PLUGIN_ORIGINS_FLOORPLAN",
            ),
        ] {
            assert!(building_setting(setting), "{setting}");
            let set = |n: &str| (n == setting).then(|| real.to_string());
            let why = format!("{real} is set and adapter-egress is still being built in this release: take the line out");
            assert_eq!(refuse_building_settings(&set, &vars(&[])), Err(why.clone()));
            assert_eq!(refuse_building_settings(&set, &adapter), Err(why));
            assert_eq!(refuse_building_settings(&set, &tested), Ok(()));
        }
        assert!(!shipped().contains(&name));
        assert!(flags().contains(&(name, false)));
        let egress = find(name).unwrap();
        assert_eq!(
            (egress.stage, egress.setting, egress.shape, egress.since),
            (
                Stage::Building,
                "TEHAS_ADAPTER_EGRESS",
                Shape::Switch,
                "v2.1.0-beta.3"
            )
        );
        assert_eq!(
            egress.settings,
            ["TEHAS_ADAPTER_EGRESS_DENY", "TEHAS_PLUGIN_ORIGINS_<NAME>"]
        );
        // It installs nothing beside what is installed without it.
        let switched = vars(&[on, (TEST_VAR, name)]);
        assert_eq!(installs_in(&switched), installs_in(&vars(&[])));
    }

    #[test]
    fn work_orders_is_building_and_follows_its_switch_only_in_a_test() {
        let name = "work-orders";
        assert_eq!(find(name).map(|f| f.stage), Some(Stage::Building));
        assert!(!shipped().contains(&name));
        assert!(flags().contains(&(name, false)));
        assert!(!on_in(name, &vars(&[("TEHAS_WORK_ORDERS", "on")])));
        assert!(building_setting("TEHAS_WORK_ORDERS"));
        assert_eq!(
            refuse_building(&vars(&[("TEHAS_WORK_ORDERS", "on")])),
            Err("TEHAS_WORK_ORDERS is on and work-orders is still being built in this release: set it to off or take the line out".to_string())
        );
        assert_eq!(
            refuse_building(&vars(&[("TEHAS_WORK_ORDERS", "off")])),
            Ok(())
        );
        let tested = vars(&[("TEHAS_WORK_ORDERS", "on"), (TEST_VAR, name)]);
        assert!(on_in(name, &tested));
        assert_eq!(refuse_building(&tested), Ok(()));
        // It installs nothing beside what is installed without it.
        assert_eq!(installs_in(&tested), installs_in(&vars(&[])));
    }

    #[test]
    fn remote_runner_is_building_and_refuses_its_switch_and_every_setting() {
        let name = "remote-runner";
        assert_eq!(find(name).map(|f| f.stage), Some(Stage::Building));
        assert!(!shipped().contains(&name));
        assert!(!on_in(name, &vars(&[("TEHAS_REMOTE_RUNNER", "on")])));
        assert!(flags().contains(&(name, false)));
        assert_eq!(
            refuse_building(&vars(&[("TEHAS_REMOTE_RUNNER", "on")])),
            Err("TEHAS_REMOTE_RUNNER is on and remote-runner is still being built in this release: set it to off or take the line out".to_string())
        );
        assert_eq!(
            refuse_building(&vars(&[("TEHAS_REMOTE_RUNNER", "off")])),
            Ok(())
        );
        let tested = vars(&[("TEHAS_REMOTE_RUNNER", "on"), (TEST_VAR, name)]);
        assert!(on_in(name, &tested));
        for setting in [
            "TEHAS_PLACEMENT",
            "TEHAS_REMOTE_ROOM",
            "TEHAS_LOCAL_SLOTS",
            "TEHAS_REMOTE_CHECKIN_S",
        ] {
            assert!(building_setting(setting), "{setting}");
            let set = |n: &str| (n == setting).then(|| n.to_string());
            assert_eq!(
                refuse_building_settings(&set, &vars(&[])),
                Err(format!("{setting} is set and remote-runner is still being built in this release: take the line out"))
            );
            assert_eq!(refuse_building_settings(&set, &tested), Ok(()));
        }
        assert_eq!(
            needs(name, "tehas remote", &vars(&[])),
            Err("tehas remote needs the feature remote-runner, and remote-runner is still being built in this release".to_string())
        );
        // It installs nothing beside what is installed without it.
        assert_eq!(installs_in(&tested), installs_in(&vars(&[])));
    }

    #[test]
    fn every_line_of_a_reserved_adapter_setting_in_a_file_is_found() {
        let text = b"TEHAS_REPO=acme/widget\nexport TEHAS_ADAPTER_UPSTREAM='https://adapter.example:8443'\nTEHAS_ADAPTER_EGRESS_DENY=pypi.org\nTEHAS_PLUGIN_ORIGINS_FLOORPLAN=https://github.com/acme/floorplan@0123abcd\n# TEHAS_ADAPTER=on\n";
        // The upstream has shipped: its line is its rule's to check.
        let egress = [
            "TEHAS_ADAPTER_EGRESS_DENY is set and adapter-egress is still being built in this release: take the line out (see /i/instance.env)",
            "TEHAS_PLUGIN_ORIGINS_FLOORPLAN is set and adapter-egress is still being built in this release: take the line out (see /i/instance.env)",
        ];
        for named in ["", "adapter", "adapter-upstream"] {
            let get = vars(&[(TEST_VAR, named)]);
            assert_eq!(
                found_in_with(text, "/i/instance.env", &get),
                egress,
                "{named}"
            );
        }
        assert!(found_in_with(
            text,
            "/i/instance.env",
            &vars(&[(TEST_VAR, "adapter-egress")])
        )
        .is_empty());
        // The adapter has shipped: its selector's line is its rule's to refuse.
        let any = b"TEHAS_ADAPTER=on\nTEHAS_REPO=acme/widget\n";
        assert!(found_in_with(any, "f", &vars(&[])).is_empty());
    }

    #[test]
    fn the_gh_stub_is_read_in_a_test_or_lab_build_and_never_in_a_release() {
        let set = vars(&[(GH_STUB_VAR, "1")]);
        assert!(gh_stub_with(&set, reads(true, None)));
        assert!(gh_stub_with(&set, reads(false, Some("on"))));
        assert!(!gh_stub_with(&set, reads(false, None)));
        assert!(!gh_stub_with(&set, reads(false, Some("off"))));
        for blank in ["", " ", "\t"] {
            let get = vars(&[(GH_STUB_VAR, blank)]);
            assert!(!gh_stub_with(&get, true), "{blank:?}");
        }
        assert!(!gh_stub_with(&vars(&[]), true));
        // This build has debug assertions: it reads the variable.
        assert!(gh_stub_in(&set));
        // It names no feature and turns none on.
        assert_eq!(GH_STUB_VAR, "TEHAS_TEST_GH_STUB");
        assert!(FEATURES
            .iter()
            .all(|f| f.setting != GH_STUB_VAR && !f.settings.contains(&GH_STUB_VAR)));
        assert_eq!(test_features_in(&set, true, false), None);
    }

    #[test]
    fn a_service_its_timer_starts_is_timed() {
        let units = ["tehas-wiki.service", "tehas-wiki.timer"];
        assert!(timed("tehas-wiki.service", &units));
        assert!(!timed("tehas-wiki.timer", &units));
        assert!(!timed("tehas-wiki.service", &["tehas-wiki.service"]));
        assert!(!timed(
            "tehas-plugin-gate.service",
            &["tehas-plugin-gate.service"]
        ));
    }

    #[test]
    fn every_line_of_a_building_feature_in_a_file_is_found() {
        let text = b"TEHAS_REPO=acme/widget\nexport TEHAS_REMOTE_RUNNER=on\nTEHAS_PLACEMENT='remote'\nTEHAS_LEAN=off\n";
        assert_eq!(
            found_in_with(text, "/i/instance.env", &vars(&[])),
            [
                "TEHAS_REMOTE_RUNNER is on and remote-runner is still being built in this release: set it to off or take the line out (see /i/instance.env)",
                "TEHAS_PLACEMENT is set and remote-runner is still being built in this release: take the line out (see /i/instance.env)",
            ]
        );
        let tested = vars(&[(TEST_VAR, "remote-runner")]);
        assert!(found_in_with(text, "/i/instance.env", &tested).is_empty());
        assert!(found_in_with(b"TEHAS_REMOTE_RUNNER=0\n", "f", &vars(&[])).is_empty());
    }

    /// What the shell leaves is what the list finds: a switch its source
    /// set to on is found, a value the source left empty is no line, a
    /// quoted value is found with the quotes the shell took off, and a
    /// family's row stands for each sourced name of it that holds a value.
    #[test]
    fn the_sourced_values_found_in_vars_read_as_the_shell_left_them() {
        let why = |name: &str| {
            format!("{name} is set and adapter-egress is still being built in this release: take the line out (see /i/instance.env)")
        };
        let mut on = Vars::new([]);
        on.set("TEHAS_ADAPTER_EGRESS", "on");
        assert_eq!(
            found_in_vars(&on, "/i/instance.env"),
            ["TEHAS_ADAPTER_EGRESS is on and adapter-egress is still being built in this release: set it to off or take the line out (see /i/instance.env)"]
        );
        let mut none = Vars::new([]);
        none.set("TEHAS_ADAPTER_EGRESS", "off");
        none.set("TEHAS_ADAPTER_EGRESS_DENY", "");
        none.set("TEHAS_PLUGIN_ORIGINS_FLOORPLAN", "");
        assert!(found_in_vars(&none, "/i/instance.env").is_empty());
        let mut set = Vars::new([]);
        set.set("TEHAS_ADAPTER_EGRESS_DENY", "pypi.org");
        set.set(
            "TEHAS_PLUGIN_ORIGINS_FLOORPLAN",
            "https://github.com/acme/floorplan@0123abcd",
        );
        assert_eq!(
            found_in_vars(&set, "/i/instance.env"),
            [
                why("TEHAS_ADAPTER_EGRESS_DENY"),
                why("TEHAS_PLUGIN_ORIGINS_FLOORPLAN")
            ]
        );
        // A value the source set to spaces is a value: the load refuses
        // it too, so the list names it.
        let mut empty_file = Vars::new([]);
        empty_file.set("TEHAS_ADAPTER_EGRESS_DENY", " ");
        assert_eq!(
            found_in_vars(&empty_file, "/i/instance.env"),
            [why("TEHAS_ADAPTER_EGRESS_DENY")]
        );
    }

    #[test]
    fn a_part_that_needs_a_feature_names_it_and_its_switch() {
        let what = "TEHAS_DRIVER=lean";
        // Lean ships in 2.4: its switch says the word, test variable or not.
        assert_eq!(needs("lean", what, &vars(&[("TEHAS_LEAN", "on")])), Ok(()));
        assert_eq!(needs("lean", what, &vars(&[("TEHAS_LEAN", "1")])), Ok(()));
        assert_eq!(
            needs("lean", what, &vars(&[("TEHAS_LEAN", "off")])),
            Err("TEHAS_DRIVER=lean needs the feature lean: set TEHAS_LEAN=on".to_string())
        );
        let tested = vars(&[("TEHAS_LEAN", "on"), (TEST_VAR, "lean")]);
        assert_eq!(needs("lean", what, &tested), Ok(()));
        assert_eq!(
            needs("nope", what, &tested),
            Err("TEHAS_DRIVER=lean needs nope, which this release does not have".to_string())
        );
    }

    #[test]
    fn a_building_feature_is_off_whatever_its_switch_says() {
        for value in ["on", "1", "off", "0", ""] {
            let get = vars(&[("TEHAS_WORK_ORDERS", value)]);
            assert!(!on_in("work-orders", &get), "{value}");
        }
    }

    #[test]
    fn the_test_variable_lets_a_building_feature_follow_its_switch() {
        for (value, want) in [("on", true), ("1", true), ("off", false), ("0", false)] {
            let get = vars(&[
                ("TEHAS_WORK_ORDERS", value),
                (TEST_VAR, "other work-orders"),
            ]);
            assert_eq!(on_in("work-orders", &get), want, "{value}");
        }
        let get = vars(&[("TEHAS_WORK_ORDERS", "on"), (TEST_VAR, "work-ordersx")]);
        assert!(!on_in("work-orders", &get));
    }

    #[test]
    fn a_release_build_ignores_the_test_variable() {
        let orders = find("work-orders").unwrap();
        let get = vars(&[("TEHAS_WORK_ORDERS", "on"), (TEST_VAR, "work-orders")]);
        assert!(!usable_in(orders, &get, false));
        assert!(usable_in(orders, &get, true));
        // Plugins has lifted: it follows its switch in a release whatever
        // the variable names.
        let plugins = find("plugins").unwrap();
        assert!(usable_in(plugins, &vars(&[(TEST_VAR, "nothing")]), false));
    }

    #[test]
    fn a_name_the_registry_does_not_hold_is_off() {
        let get = vars(&[("TEHAS_NOPE", "on"), (TEST_VAR, "nope")]);
        assert!(!on_in("nope", &get));
    }

    #[test]
    fn the_load_refuses_a_building_feature_set_on() {
        for value in ["on", "1"] {
            let got = refuse_building(&vars(&[("TEHAS_WORK_ORDERS", value)]));
            assert_eq!(
                got,
                Err("TEHAS_WORK_ORDERS is on and work-orders is still being built in this release: set it to off or take the line out".to_string())
            );
        }
        for value in ["off", "0", ""] {
            assert_eq!(
                refuse_building(&vars(&[("TEHAS_WORK_ORDERS", value)])),
                Ok(())
            );
        }
        let tested = vars(&[("TEHAS_WORK_ORDERS", "on"), (TEST_VAR, "work-orders")]);
        assert_eq!(refuse_building(&tested), Ok(()));
    }

    #[test]
    fn the_load_refuses_a_building_features_own_setting() {
        let set = |names: &'static [&'static str]| {
            move |name: &str| names.contains(&name).then(|| name.to_string())
        };
        assert_eq!(
            refuse_building_settings(&set(&["TEHAS_PLACEMENT"]), &vars(&[])),
            Err("TEHAS_PLACEMENT is set and remote-runner is still being built in this release: take the line out".to_string())
        );
        assert_eq!(refuse_building_settings(&set(&[]), &vars(&[])), Ok(()));
        // A test that can turn the feature on may set its settings with it off.
        let tested = vars(&[(TEST_VAR, "remote-runner")]);
        let both = set(&["TEHAS_REMOTE_ROOM", "TEHAS_PLACEMENT"]);
        assert_eq!(refuse_building_settings(&both, &tested), Ok(()));
    }

    #[test]
    fn every_setting_of_a_feature_is_ruled() {
        for f in FEATURES {
            for name in f.settings {
                assert!(
                    crate::settings::rules::TABLE
                        .iter()
                        .any(|s| s.name == *name),
                    "{name} has no row in the settings table"
                );
            }
        }
        // Every ruled name under a feature's setting is the setting or one
        // of the settings of a feature. A family's row may belong to another
        // feature: TEHAS_PLUGIN_ORIGINS_<NAME> reads the plugins' names but
        // belongs to adapter-egress, which builds the read for it. The 2.2
        // rename put the App's id and the renew cadence under the adapter's
        // prefix: a carried row's new name counts as listed, for the map
        // named it, the loaders read it beside its old name, and the old
        // names are still read with a deprecation notice (carry.rs).
        for s in crate::settings::rules::TABLE {
            if FEATURES
                .iter()
                .any(|f| s.name.starts_with(&format!("{}_", f.setting)))
            {
                assert!(
                    FEATURES
                        .iter()
                        .any(|f| f.setting == s.name || f.settings.contains(&s.name))
                        || crate::carry::rows().iter().any(|r| r.new == s.name),
                    "{} is not listed",
                    s.name
                );
            }
        }
    }

    #[test]
    fn a_feature_installs_nothing_while_it_is_off() {
        // The adapter is on wherever its selector is unset.
        let adapter: (Vec<&str>, Vec<&str>) = (vec!["tehas-adapter"], vec![]);
        assert_eq!(installs_in(&vars(&[])), adapter);
        // Plugins off is off in a test build too: naming it in the variable
        // turns nothing on while its switch is off.
        let off = vars(&[("TEHAS_PLUGIN", "off"), (TEST_VAR, "plugins")]);
        assert_eq!(installs_in(&off), adapter);
        let other = vars(&[("TEHAS_ADAPTER", "builtin")]);
        assert_eq!(installs_in(&other), (vec![], vec![]));
        assert_eq!(units().collect::<Vec<_>>(), ["tehas-plugin-gate.service"]);
    }

    #[test]
    fn plugins_install_their_gate_only_while_on() {
        // The switch alone turns the feature on in a release: no test
        // variable is read for it.
        let (programs, units) = installs_in(&vars(&[("TEHAS_PLUGIN", "on")]));
        assert_eq!(programs, ["tehas-plugin-gate", "tehas-adapter"]);
        assert_eq!(units, ["tehas-plugin-gate.service"]);
        // The gate is a service of its own: neither a timer's nor a template.
        assert!(!timed("tehas-plugin-gate.service", &units));
        assert!(!template("tehas-plugin-gate.service"));
        assert_eq!(
            installs_in(&vars(&[("TEHAS_PLUGIN", "off")])).0,
            ["tehas-adapter"]
        );
    }

    #[test]
    fn a_timers_service_is_timed_and_a_template_is_named_by_its_at() {
        let units = [
            "tehas-tick.timer",
            "tehas-tick.service",
            "tehas-run@.service",
        ];
        assert!(timed("tehas-tick.service", &units));
        assert!(!timed("tehas-run@.service", &units));
        assert!(template("tehas-run@.service"));
        for u in ["tehas-tick.timer", "tehas-cycle.service", "a@b.service"] {
            assert!(!template(u), "{u}");
        }
    }

    #[test]
    fn every_unit_a_feature_installs_is_a_file_of_host_systemd() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/systemd");
        for unit in units() {
            assert!(dir.join(unit).is_file(), "host/systemd/{unit}");
        }
    }

    #[test]
    fn flags_name_every_feature_in_order() {
        let names: Vec<&str> = flags().iter().map(|(n, _)| *n).collect();
        let want: Vec<&str> = FEATURES.iter().map(|f| f.name).collect();
        assert_eq!(names, want);
    }

    fn building() -> impl Iterator<Item = &'static Feature> {
        FEATURES.iter().filter(|f| f.stage == Stage::Building)
    }

    /// The switch and the own settings of every building feature.
    fn building_names() -> Vec<&'static str> {
        building()
            .flat_map(|f| std::iter::once(f.setting).chain(f.settings.iter().copied()))
            .collect()
    }

    /// Labels older than the building feature that now reads them. Each is in
    /// the feature's section of contract.md.
    const KEPT_LABELS: [(&str, &str); 1] = [("lean", "tehas:lean")];

    #[test]
    fn no_building_feature_adds_a_label() {
        let mut labels: Vec<&str> = crate::text::tables::labels()
            .map(|[name, ..]| name)
            .filter(|n| !n.is_empty())
            .collect();
        labels.extend(crate::label_pins::GRANTING);
        labels.push(crate::kinds::Kind::Improvement.label());
        let page = include_str!("../../../host/docs/contract.md");
        for f in building() {
            let own = |label: &str| {
                label.strip_prefix("tehas:").is_some_and(|word| {
                    word == f.name
                        || word.starts_with(&format!("{}-", f.name))
                        || word.starts_with(&format!("{}:", f.name))
                })
            };
            for label in labels.iter().filter(|l| own(l)) {
                assert!(
                    KEPT_LABELS.contains(&(f.name, label)),
                    "{label} is a label of {}, which is still being built",
                    f.name
                );
            }
        }
        for (name, label) in KEPT_LABELS {
            assert!(labels.contains(&label), "{label} is no label");
            let start = page
                .find(&format!("\n### {name}\n"))
                .unwrap_or_else(|| panic!("contract.md has no section {name}"));
            let section = &page[start + 1..];
            let section = &section[..section.find("\n#").unwrap_or(section.len())];
            assert!(
                section.contains(&format!("`{label}`")),
                "contract.md does not say {name} keeps {label}"
            );
        }
    }

    #[test]
    fn read_interface_has_shipped_and_its_switch_is_the_hosts() {
        let name = "read-interface";
        assert_eq!(find(name).map(|f| f.stage), Some(Stage::Shipped));
        // Registered last, so the keys of flags only grow at the end.
        assert_eq!(FEATURES.last().map(|f| f.name), Some(name));
        assert!(crate::settings::rules::in_host_env("TEHAS_READ_SERVER"));
        assert_eq!(
            refuse_building(&vars(&[("TEHAS_READ_SERVER", "on")])),
            Ok(())
        );
        for off in ["", "off", "0"] {
            assert_eq!(
                refuse_building(&vars(&[("TEHAS_READ_SERVER", off)])),
                Ok(())
            );
        }
        let tested = vars(&[("TEHAS_READ_SERVER", "on"), (TEST_VAR, name)]);
        assert!(on_in(name, &tested));
    }

    #[test]
    fn a_building_features_switch_defaults_to_off_and_a_selector_to_nothing() {
        use crate::settings::rules::When;
        for f in building() {
            let row = row_of(f.setting).unwrap();
            match f.shape {
                // A setting of the host has no default: unset is off.
                Shape::Switch if crate::settings::rules::in_host_env(f.setting) => {
                    assert_eq!(row.default, None, "{}", f.setting);
                }
                Shape::Switch => {
                    assert_eq!(row.default.and_then(switch), Some(false), "{}", f.setting);
                }
                Shape::Selector => {
                    assert_eq!(row.default, None, "{}", f.setting);
                    assert!(row.when == When::Given, "{}", f.setting);
                }
            }
        }
    }

    #[test]
    fn no_rename_an_update_names_moves_a_value_onto_a_building_feature() {
        let names = building_names();
        let table = include_str!("../../../api/renames-1.0.tsv");
        for line in table.lines().skip(1) {
            let fields: Vec<&str> = line.split('\t').collect();
            for field in fields.iter().skip(1).take(2) {
                let key = field.split('=').next().unwrap_or_default();
                assert!(!names.contains(&key), "api/renames-1.0.tsv: {line}");
            }
        }
    }

    /// The update and the manual point at these files for an example line.
    #[test]
    fn the_example_instance_switches_no_building_feature_on() {
        let names = building_names();
        let switches: Vec<&str> = building()
            .filter(|f| f.shape == Shape::Switch)
            .map(|f| f.setting)
            .collect();
        // The example chooses no adapter: it leaves the selector empty.
        let selectors: Vec<&str> = crate::settings::rules::TABLE
            .iter()
            .filter(|s| matches!(s.rule, crate::settings::rules::Rule::Selector))
            .map(|s| s.name)
            .collect();
        for text in [
            include_str!("../../../instances/example/instance.env"),
            include_str!("../../../instances/example/optional.env"),
        ] {
            for line in text.lines() {
                let commented = line.starts_with('#');
                let rest = line.trim_start_matches('#').trim_start();
                let rest = rest.strip_prefix("export ").unwrap_or(rest);
                let Some((key, value)) = rest.split_once('=') else {
                    continue;
                };
                if !names.contains(&key) {
                    continue;
                }
                assert!(commented, "the example sets {key}: {line}");
                if switches.contains(&key) {
                    assert_eq!(switch(value), Some(false), "{line}");
                }
                if selectors.contains(&key) {
                    assert_eq!(value, "", "the example gives {key} a value: {line}");
                }
            }
        }
    }

    const SHIPPED_PIN: &str = include_str!("../../../api/adapter/component.pin");
    const SHIPPED_DEFAULTS: &[u8] = include_bytes!("../../../api/plugins-default");

    /// The hosts a direct path caller brings are the origins of the
    /// checked entry, in the entry's order: no list written by hand.
    #[test]
    fn the_entry_hosts_are_the_origins_of_the_checked_entry() {
        let hosts = entry_hosts(SHIPPED_DEFAULTS, SHIPPED_PIN)
            .expect("the release's entry names its origins");
        let read =
            crate::plugin::vetted::parse_defaults(SHIPPED_DEFAULTS).expect("the entries read");
        let pinned = AdapterPin::parse(SHIPPED_PIN).expect("the pin reads");
        let one = crate::plugin::vetted::default_adapter(&read, &pinned)
            .expect("the release's default entries name their adapter");
        let origins = one
            .entry
            .origins
            .clone()
            .expect("an adapter entry names its origins");
        let want: Vec<String> = origins.iter().map(|origin| origin.host.clone()).collect();
        assert_eq!(hosts, want, "the hosts of the entry, in the entry's order");
    }

    /// An entry that names no origin is an Err saying so: its caller
    /// says its own line rather than handing out a lender of no hosts.
    #[test]
    fn an_entry_that_names_no_origin_is_said() {
        let mut all: serde_json::Value =
            serde_json::from_slice(SHIPPED_DEFAULTS).expect("the entries read");
        // Origins and the git root stand together: the read holds an
        // entry whose root leaves no origin, so both go.
        all["entries"][0]["entry"]["origins"] = serde_json::json!([]);
        all["entries"][0]["entry"]["git_root"] = serde_json::Value::Null;
        let why = entry_hosts(
            &serde_json::to_vec(&all).expect("the table writes"),
            SHIPPED_PIN,
        )
        .expect_err("an entry of no origins is no hosts");
        assert!(why.contains("names no origin"), "{why}");
    }
}
