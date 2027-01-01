//! `tehas plugin`: the plugins of this factory, console/src/usage/plugin.txt.
//! With the feature off the list still answers, and every other verb but
//! check says so and exits 78; with `TEHAS_PLUGIN=on` the verbs run their
//! real work. `tehas
//! plugin` reads the settings and what `tehas update`
//! left in `~/tehas/plugins/<name>/state.json`; `tehas plugin review`
//! fetches a commit and reads it for a person to grant. `test` runs a
//! plugin's built tests on the operator against the fakes (test.rs).

mod account;
mod annexes;
// The laws of the annex folders, declared here rather than inside annexes
// so that the listing's and the update's laws reach the world they build
// with no module made wider than this one.
#[cfg(test)]
#[path = "plugin/annexes/tests.rs"]
mod annexes_tests;
mod change;
mod check;
mod enable;
mod forget;
mod raise;
/// The command seam lives in the core crate, beside the core's answers to
/// a run's channel that run git through it.
pub use tehas_core::plugin::exec;
pub mod narrow;
mod pack;
pub mod prepare;
mod ready;
mod review;
pub mod runs;
mod skills;
mod take;
mod test;
pub mod versions;
mod vet;
mod views;
mod vouched;
pub use test::OPERATOR;
pub mod update;

use serde_json::Value;
use std::env;
use std::path::{Path, PathBuf};
use tehas_core::features::AdapterPin;
use tehas_core::jq::{obj, J};
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::state::{Refusal, State, Word};
use tehas_core::plugin::version_pin::{self, Record};
use tehas_core::plugin::vetted::{Blessing, VettedList};
use tehas_core::plugin::{self, Pin};
use tehas_core::text::{coded, hidden, ignorable, masked_seen};
use tehas_core::verb::Verb;
use tehas_core::{exit, features, outln};

const USAGE: &str = "usage: tehas plugin [--json] | tehas plugin review <name> [<commit>|<version>] [--json] | tehas plugin skills [--chat <chat>] [--json] | tehas plugin views [--json] | tehas plugin check <dir> [--json] | tehas plugin enable <address>[@<version>|@<commit>] [--tokens <number>] [--yes <commit>] | tehas plugin disable <name> [--yes <commit>] | tehas plugin remove <name> [--yes <commit>] | tehas plugin update <name> [<version>|<commit>] [--tokens <number>] [--yes <commit>] | tehas plugin take <name> <commit> | tehas plugin test <dir> [--filter <text>] [--json]";

/// The flag that asks for one JSON object.
const JSON: &str = "--json";

/// What the arguments ask for.
#[derive(Debug, PartialEq)]
pub enum Words {
    List {
        json: bool,
    },
    Review {
        name: String,
        commit: Option<String>,
        json: bool,
    },
    Skills {
        chat: Option<String>,
        json: bool,
    },
    Views {
        json: bool,
    },
    Check {
        dir: String,
        json: bool,
    },
    Take {
        name: String,
        commit: String,
    },
    Test {
        dir: String,
        filter: Option<String>,
        json: bool,
    },
    Update {
        name: String,
        /// The version or the commit; None: the newest final release.
        to: Option<String>,
        /// The commit that `--yes` names.
        yes: Option<String>,
        /// The tokens a run may spend.
        tokens: Option<u64>,
    },
    Enable {
        url: String,
        /// The version or the commit; None: the newest final release.
        at: Option<String>,
        yes: Option<String>,
        tokens: Option<u64>,
    },
    Change {
        verb: change::Verb,
        name: String,
        /// The commit that `--yes` names.
        yes: Option<String>,
    },
}

/// `--yes <commit>` and `--tokens <number>`, each once and in either order.
/// None: anything else is there.
fn yes_and_tokens(flags: &[&String]) -> Option<(Option<String>, Option<u64>)> {
    let (mut yes, mut tokens) = (None, None);
    for pair in flags.chunks(2) {
        match pair {
            [flag, commit]
                if *flag == "--yes" && yes.is_none() && tehas_core::grammar::commit_id(commit) =>
            {
                yes = Some(commit.to_string());
            }
            [flag, n] if *flag == "--tokens" && tokens.is_none() => {
                tokens = Some(plugin::review::tokens(n)?);
            }
            _ => return None,
        }
    }
    Some((yes, tokens))
}

/// What the arguments ask for, or 64 with the usage.
pub fn words(given: &[String]) -> Result<Words, u8> {
    let usage = || {
        eprintln!("{USAGE}");
        exit::USAGE
    };
    let (json, rest): (Vec<&String>, Vec<&String>) = given.iter().partition(|w| *w == JSON);
    if json.len() > 1 {
        return Err(usage());
    }
    let json = json.len() == 1;
    match rest.as_slice() {
        [] => Ok(Words::List { json }),
        [verb, name] if *verb == "review" && plugin::is_name(name) => Ok(Words::Review {
            name: name.to_string(),
            commit: None,
            json,
        }),
        [verb, name, commit]
            if *verb == "review"
                && plugin::is_name(name)
                && (tehas_core::grammar::commit_id(commit) || version_pin::is_tag(commit)) =>
        {
            Ok(Words::Review {
                name: name.to_string(),
                commit: Some(commit.to_string()),
                json,
            })
        }
        [verb] if *verb == "skills" => Ok(Words::Skills { chat: None, json }),
        [verb] if *verb == "views" => Ok(Words::Views { json }),
        // The wizard's chat is gone from 2.1 (tehas-app/tehas-factory#4886):
        // asking for it is a bad argument that says so, not the bare usage.
        // Deprecated for removal in v3.0, when the name is any word off the
        // grammar.
        [verb, flag, chat]
            if *verb == "skills" && *flag == "--chat" && *chat == plugin::manifest::GONE_CHAT =>
        {
            eprintln!(
                "tehas plugin skills: the {chat} chat is gone: 2.1 drops industry's ticket wizard, so no skill shows there"
            );
            Err(exit::USAGE)
        }
        [verb, flag, chat] if *verb == "skills" && *flag == "--chat" && skills::is_chat(chat) => {
            Ok(Words::Skills {
                chat: Some(chat.to_string()),
                json,
            })
        }
        [verb, dir] if *verb == "check" && !dir.is_empty() => Ok(Words::Check {
            dir: dir.to_string(),
            json,
        }),
        [verb, name, commit]
            if *verb == "take"
                && !json
                && plugin::is_name(name)
                && tehas_core::grammar::commit_id(commit) =>
        {
            Ok(Words::Take {
                name: name.to_string(),
                commit: commit.to_string(),
            })
        }
        [verb, name, rest @ ..] if *verb == "update" && !json && plugin::is_name(name) => {
            let commit = tehas_core::grammar::commit_id;
            let (to, flags) = match rest {
                [to, flags @ ..] if commit(to) || version_pin::is_tag(to) => {
                    (Some(to.to_string()), flags)
                }
                flags => (None, flags),
            };
            let (yes, tokens) = yes_and_tokens(flags).ok_or_else(usage)?;
            Ok(Words::Update {
                name: name.to_string(),
                to,
                yes,
                tokens,
            })
        }
        [verb, word, flags @ ..] if *verb == "enable" && !json && !word.starts_with('-') => {
            let (yes, tokens) = yes_and_tokens(flags).ok_or_else(usage)?;
            let (url, at) = enable::address(word).map_err(|why| {
                eprintln!("tehas plugin enable: {why}");
                exit::USAGE
            })?;
            Ok(Words::Enable {
                url,
                at,
                yes,
                tokens,
            })
        }
        [verb, name, yes @ ..]
            if !json && plugin::is_name(name) && change::Verb::of(verb).is_some() =>
        {
            let yes = match yes {
                [] => None,
                [flag, commit] if *flag == "--yes" && tehas_core::grammar::commit_id(commit) => {
                    Some(commit.to_string())
                }
                _ => return Err(usage()),
            };
            let verb = change::Verb::of(verb).ok_or_else(usage)?;
            let name = name.to_string();
            Ok(Words::Change { verb, name, yes })
        }
        [verb, dir] if *verb == "test" && !dir.is_empty() => Ok(Words::Test {
            dir: dir.to_string(),
            filter: None,
            json,
        }),
        [verb, dir, flag, filter]
            if *verb == "test" && !dir.is_empty() && *flag == "--filter" && !filter.is_empty() =>
        {
            Ok(Words::Test {
                dir: dir.to_string(),
                filter: Some(filter.to_string()),
                json,
            })
        }
        _ => Err(usage()),
    }
}

/// `tehas plugin check <dir>`: no settings, no home, no feature switch, so a
/// plugin's author runs it anywhere tehas unpacks. 0 kept; 1 this host could
/// not read its code, which says nothing of the plugin; 3 refused, a folder
/// with no manifest that can be read among them.
fn check_main(dir: &str, json_out: bool, operator: Option<&std::path::Path>) -> u8 {
    let c = match check::check(std::path::Path::new(dir), operator) {
        Ok(c) => c,
        Err(why) => {
            eprintln!("tehas plugin check: {}", coded(&why.to_string()));
            return match why {
                prepare::Unread::No(_) => exit::NO,
                _ => exit::FAILED,
            };
        }
    };
    if json_out {
        match c.json() {
            Ok(j) => outln!("{j}"),
            Err(why) => {
                eprintln!("tehas plugin check: the answer could not be written: {why}");
                return exit::FAILED;
            }
        }
    } else {
        for line in c.text() {
            outln!("{line}");
        }
    }
    for (line, why) in &c.left {
        let why = coded(why);
        eprintln!("tehas plugin check: not checked here: {line}: {why}");
    }
    if c.refusals().is_empty() {
        exit::OK
    } else {
        exit::NO
    }
}

/// One plugin as the command shows it.
#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub pin: Pin,
    /// What its grants line grants at the pin: nothing when the line is for
    /// another commit or there is none.
    pub grants: Vec<String>,
    /// What `tehas update` left for the pin's commit.
    pub state: State,
    /// The newest run in the state store, as `runs::last_and_today` gives it.
    pub last: Option<Value>,
    /// The model tokens of its runs that started today, UTC.
    pub tokens_today: u64,
    /// The sha256 of the package's own checksum file `tehas-package.sha256`,
    /// the value a release pins. None: not an adapter, or the package is not
    /// read. No source yet: the fetch is by git and reads no package.
    pub package_sha256: Option<String>,
    /// The serial of the vetted list the host accepted, or, before it has
    /// accepted a signed list, the list_serial of the release's default
    /// entry it runs the adapter by. None: neither covers the plugin.
    pub vetted_serial: Option<i64>,
    /// The standing vetted entry of the plugin at the row's commit flags
    /// a package built outside tehas: the listing says `external` beside
    /// the name, and only such a row of `--json` has the field.
    pub external: bool,
    /// Named on `TEHAS_PLUGINS_OFF`, and the reason its enablement record
    /// keeps. The listing says off with it, whatever state.json holds: the
    /// host serves nothing of the plugin. None: not named there.
    off: Option<String>,
    /// The annex a delivered plugin came in. None: a plugin of
    /// TEHAS_PLUGINS, installed on its own.
    annex: Option<String>,
    /// Why the plugin does not stand embedded. None: it stands embedded.
    standing_why: Option<Refusal>,
    /// The version it is pinned at. None: it is pinned at a commit, or
    /// TEHAS_PLUGINS does not name it.
    version: Option<Versioned>,
    kind: Kind,
}

/// The version of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Versioned {
    /// The tag, with its `v`.
    tag: String,
    /// What a person is told of the tag: since when it was not checked.
    /// None: nothing needs saying.
    note: Option<String>,
}

/// What a row is: a plugin, or the adapter this release pins, with the pin
/// when it could be read.
#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Plugin,
    Adapter(Option<AdapterPin>),
}

/// The release's own pin of the adapter, read at build time: install.sh
/// installs no api/, so a host has no copy of it to read.
pub(crate) const RELEASE_PIN: &str = include_str!("../../../api/adapter/component.pin");

/// The adapter a release runs with TEHAS_ADAPTER unset or empty, as the
/// entries beside the pin name it. The code carries no name of its own;
/// entries that single no adapter out name nothing, and the reason says
/// why.
pub(crate) fn default_adapter() -> Result<String, String> {
    tehas_core::features::release_adapter_plugin(RELEASE_DEFAULTS.as_bytes(), RELEASE_PIN)
}

/// Why the adapter does not stand as a plugin.
const RUN_BY_THE_HOST: &str = "the adapter this release pins, which the adapter host runs";

/// Why a plugin of TEHAS_PLUGINS has no embedded standing (2.2, "The
/// embedded standing"): it is installed on its own, and only a plugin an
/// annex package delivered can stand embedded, whatever its manifest
/// says.
const ON_ITS_OWN: &str =
    "installed on its own: only a plugin an annex package delivered stands embedded";

/// What the store's runs of a plugin come to: its last run and today's tokens.
pub type Runs<'a> = &'a dyn Fn(&str) -> (Option<Value>, u64);

/// How many plugins the instance allows: TEHAS_PLUGINS_MAX as the load left
/// it, the default when the reader has no setting to ask.
pub(crate) fn allowed(get: &dyn Fn(&str) -> String) -> usize {
    get("TEHAS_PLUGINS_MAX")
        .parse()
        .unwrap_or(plugin::MAX_DEFAULT)
}

/// The plugins of the settings `get` gives, which the load has checked, the
/// state `state` reads of each, what `runs` reads of its runs and the
/// enablement `enablement` reads of each. A plugin named on
/// `TEHAS_PLUGINS_OFF` reads as off, with the reason its record keeps,
/// whatever its state holds.
pub fn rows(
    get: &dyn Fn(&str) -> String,
    state: &dyn Fn(&str) -> Option<State>,
    runs: Runs,
    enablement: &dyn Fn(&str) -> Option<Enablement>,
) -> Vec<Row> {
    let pinned = plugin::pinned_of(get, allowed(get)).unwrap_or_default();
    let off = plugin::off_list(&get("TEHAS_PLUGINS_OFF")).unwrap_or_default();
    let is_off = |name: &str| off.iter().any(|n| n == name);
    pinned
        .into_iter()
        .map(|p| {
            let version = p.version().map(|tag| Versioned {
                tag: tag.to_string(),
                note: None,
            });
            let refusal = match &p.pin {
                None => Some(p.not_granted()),
                Some(_) => None,
            };
            // A version with no grants line has no commit to show.
            let pin = p.pin.unwrap_or_else(|| Pin {
                name: p.entry.name.clone(),
                url: p.entry.url.clone(),
                commit: String::new(),
            });
            let grants = plugin::grants(&get(&plugin::grants_setting(&pin.name))).ok();
            let other = "the grants are for another commit";
            let refusal = refusal.or_else(|| {
                let g = grants.as_ref()?;
                (g.commit != pin.commit).then(|| other.to_string())
            });
            let (last, tokens_today) = runs(&pin.name);
            let off = is_off(&pin.name).then(|| off_reason(enablement(&pin.name)));
            // No source yet for the package digest and the accepted vetted
            // serial of these rows: the fetch is by git and no release
            // package is read. Where a vetted serial is shown, the
            // approval question and the adapter's row read the stored list.
            let (state, grants) = match refusal {
                Some(why) => (State::refused(&pin.commit, why), Vec::new()),
                None => (
                    state(&pin.name)
                        .filter(|s| s.commit == pin.commit)
                        .unwrap_or_else(|| State::new(Word::Unbuilt, &pin.commit)),
                    grants.map(|g| g.words).unwrap_or_default(),
                ),
            };
            Row {
                off,
                state,
                pin,
                grants,
                last,
                tokens_today,
                package_sha256: None,
                vetted_serial: None,
                external: false,
                annex: None,
                standing_why: Some(Refusal::of(ON_ITS_OWN)),
                version,
                kind: Kind::Plugin,
            }
        })
        .collect()
}

/// The rows of the list: those of the settings, then `delivered`. `held`
/// is why no plugin can run here, None when the feature is on. While it is
/// held nothing of the home is read: no state, no enablement record and no
/// runs, so the store is not called, and every row is off with the reason,
/// a delivered one that stands too.
fn listed(
    held: Option<&str>,
    get: &dyn Fn(&str) -> String,
    state: &dyn Fn(&str) -> Option<State>,
    runs: Runs,
    enablement: &dyn Fn(&str) -> Option<Enablement>,
    delivered: Vec<Row>,
) -> Vec<Row> {
    let mut all = match held {
        None => rows(get, state, runs, enablement),
        Some(_) => rows(get, &|_| None, &|_| (None, 0), &|_| None),
    };
    all.extend(delivered);
    if let Some(why) = held {
        for row in &mut all {
            row.off = Some(why.to_string());
        }
    }
    all
}

/// The plugins the annex folders of `instance` deliver, read as `tehas
/// update` reads them (2.2, "The embedded standing"): one row for each
/// plugin of industry's vouched set, after those of TEHAS_PLUGINS. No set,
/// or a refused one, vouches for nothing and lists none. `uid` and `gid`
/// are this account's.
fn delivered(instance: &Path, uid: Option<u32>, gid: Option<u32>) -> Vec<Row> {
    let (blessing, _) = vouched::held(instance, &named(), uid);
    annexes::read(instance, &blessing, uid, gid)
        .plugins
        .into_iter()
        .map(|d| {
            let pin = Pin {
                name: d.name,
                url: String::new(),
                commit: d.commit,
            };
            // No grants line: while it stands it holds every grant its
            // manifest asks, which its standing gives.
            let (state, package_sha256, standing_why) = match d.standing {
                Ok(held) => {
                    let mut state = State::new(Word::Ready, &pin.commit);
                    state.manifest_sha256 = Some(held.manifest_sha256);
                    (state, Some(held.package_sha256), None)
                }
                Err(why) => {
                    let state = State::refused(&pin.commit, &*why);
                    let why = state.refusal.clone();
                    (state, None, why)
                }
            };
            Row {
                pin,
                grants: Vec::new(),
                state,
                last: None,
                tokens_today: 0,
                package_sha256,
                vetted_serial: None,
                external: false,
                off: None,
                annex: Some(d.annex),
                standing_why,
                version: None,
                kind: Kind::Plugin,
            }
        })
        .collect()
}

/// The adapter's row: the pin `pin` names and whether `home` has it
/// installed, shown under the serial `accepted` or the release's default
/// entry covers by plugin and commit. Ready only when the adapter host is
/// in libexec, the selector names nothing, and the component beside it has
/// the pinned sha256; anything else, a pin that does not parse among it, is
/// refused with the reason.
fn adapter_row(
    home: &Path,
    get: &dyn Fn(&str) -> String,
    pin: &str,
    accepted: Option<&VettedList>,
) -> Row {
    let pinned = AdapterPin::parse(pin);
    let commit = pinned
        .as_ref()
        .map(|p| p.commit.clone())
        .unwrap_or_default();
    // The row's name is the entry's: a release whose entries name no
    // adapter at its pin has no adapter to show, and the refusal says so.
    let (name, state) = match default_adapter() {
        Ok(name) => match adapter_refusal(home, get, &pinned, &name) {
            None => (name, State::new(Word::Ready, &commit)),
            Some(why) => (name, State::refused(&commit, why)),
        },
        Err(why) => (String::new(), State::refused(&commit, why)),
    };
    let vetted_serial = shown_serial(accepted, RELEASE_DEFAULTS, &name, &commit);
    // A list's row of the adapter's plugin is an ordinary plugin row: its
    // standing entry can flag an external package at the pinned commit,
    // and then this row says so like any other.
    let external = accepted
        .and_then(|l| vetted_entry(l, &name, &commit))
        .is_some_and(|e| e.external.is_some());
    Row {
        pin: Pin {
            name,
            url: String::new(),
            commit,
        },
        grants: Vec::new(),
        state,
        last: None,
        tokens_today: 0,
        package_sha256: None,
        vetted_serial,
        external,
        off: None,
        annex: None,
        standing_why: Some(Refusal::of(RUN_BY_THE_HOST)),
        version: None,
        kind: Kind::Adapter(pinned.ok()),
    }
}

/// Why the adapter named `name` is not ready, None when it is.
fn adapter_refusal(
    home: &Path,
    get: &dyn Fn(&str) -> String,
    pinned: &Result<AdapterPin, String>,
    name: &str,
) -> Option<String> {
    let pin = match pinned {
        Ok(pin) => pin,
        Err(why) => return Some(format!("this release's adapter pin cannot be read: {why}")),
    };
    if let Some(why) = named_refusal(&get("TEHAS_ADAPTER"), name, pin) {
        return Some(why);
    }
    let libexec = home.join("libexec");
    if let Some(why) = host_refusal(&libexec.join("tehas-adapter")) {
        return Some(why);
    }
    match component_sum(&libexec.join(features::ADAPTER_COMPONENT)) {
        Err(why) => Some(why),
        Ok(sum) if sum != pin.component => {
            Some("the component's sha256 is not the one this release pins".to_string())
        }
        Ok(_) => None,
    }
}

/// Why the `TEHAS_ADAPTER` line does not name the adapter this row serves,
/// None when it names it or names nothing: the row serves the plugin the
/// release's default entries name, so only that plugin at the commit the
/// pin holds is named here, and the words of a refusal name the setting
/// and what it accepts. A line that names nothing is read as unset, the
/// words the 2.0 manual wrote for the default among them
/// (tehas-app/tehas-factory#5110). The selector's rule takes the line
/// unset, empty, or naming the release's default adapter with its one
/// plugin name, the entry's own word and never its label, and choosing
/// that default does what empty does (tehas-app/tehas-factory#5094): the
/// name answers as if the line were not there. This is the row's half of
/// the expand wiring, the path the load opens beside the rule when the
/// contract step names the value.
fn named_refusal(named: &str, name: &str, pin: &AdapterPin) -> Option<String> {
    if tehas_core::settings::rules::selector_names_nothing(named)
        || tehas_core::features::release_adapter_plugin(RELEASE_DEFAULTS.as_bytes(), RELEASE_PIN)
            .is_ok_and(|plugin| plugin == named)
    {
        return None;
    }
    match features::adapter_named(named) {
        Some((named, commit)) if named == name && commit == pin.commit => None,
        Some((_, _)) => Some(format!(
            "TEHAS_ADAPTER names an adapter this release does not pin: expected the adapter this row serves, plugin:{name}@{}",
            pin.commit
        )),
        None => Some("TEHAS_ADAPTER names an adapter this release does not pin".to_string()),
    }
}

/// The most bytes of the adapter's component read: a larger one is
/// refused unread. The pinned component is under 2 MiB.
const COMPONENT_MAX: u64 = 64 << 20;

/// A file of libexec as the adapter's row reads it.
enum Plain {
    Missing,
    Link,
    /// A pipe, a folder, a device or anything else that is not a file.
    Other,
    Unreadable(std::io::ErrorKind),
    File(std::fs::File, std::fs::Metadata),
}

/// `path` opened once with no link followed, a pipe in its place not
/// holding the open, and judged on the handle that is read.
fn plain(path: &Path) -> Plain {
    use std::os::unix::fs::OpenOptionsExt;
    let file = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Plain::Missing,
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => return Plain::Link,
        Err(e) => return Plain::Unreadable(e.kind()),
    };
    match file.metadata() {
        Ok(m) if m.is_file() => Plain::File(file, m),
        Ok(_) => Plain::Other,
        Err(e) => Plain::Unreadable(e.kind()),
    }
}

/// Why the adapter host at `path` is not installed, None when it is: a
/// file of its own, as install.sh copies it, with a bit to execute it
/// and the ELF magic of the program the release builds. A link is
/// refused: the host reads the component beside the program it resolves
/// to, not the one this row hashes.
fn host_refusal(path: &Path) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let cannot =
        || Some("not installed: libexec/tehas-adapter is not a program that runs".to_string());
    match plain(path) {
        Plain::Missing => Some("not installed: libexec has no tehas-adapter".to_string()),
        Plain::Link => Some(
            "not installed: libexec/tehas-adapter is a link, and the host is a file of its own"
                .to_string(),
        ),
        Plain::File(mut file, meta) if meta.permissions().mode() & 0o111 != 0 => {
            let mut magic = [0u8; 4];
            match file.read_exact(&mut magic) {
                Ok(()) if &magic == b"\x7fELF" => None,
                _ => cannot(),
            }
        }
        Plain::File(..) | Plain::Other | Plain::Unreadable(_) => cannot(),
    }
}

/// The sha256 of the component at `path`, or why it is not read: only a
/// file of its own, of at most `COMPONENT_MAX` bytes, is hashed.
fn component_sum(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let shown = format!("libexec/{}", features::ADAPTER_COMPONENT);
    let unread = |kind: std::io::ErrorKind| format!("the component cannot be read: {kind}");
    let (file, meta) = match plain(path) {
        Plain::File(file, meta) => (file, meta),
        Plain::Missing => {
            return Err(format!(
                "the component is missing: libexec has no {}",
                features::ADAPTER_COMPONENT
            ))
        }
        Plain::Link => {
            return Err(format!(
                "the component is a link: {shown} is read only as a file"
            ))
        }
        Plain::Other => return Err(format!("the component is not a regular file: {shown}")),
        Plain::Unreadable(kind) => return Err(unread(kind)),
    };
    let too_large = || {
        format!(
            "the component is over {} MiB, too large to read",
            COMPONENT_MAX >> 20
        )
    };
    if meta.len() > COMPONENT_MAX {
        return Err(too_large());
    }
    // One byte more than the bound: a file that grew after the check is
    // refused too.
    let mut bytes = Vec::new();
    file.take(COMPONENT_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| unread(e.kind()))?;
    if bytes.len() as u64 > COMPONENT_MAX {
        return Err(too_large());
    }
    Ok(tehas_core::sum::sha256_hex(&bytes))
}

/// Whether a file of the instance folder industry pushes is held by
/// exactly one link: a hard link to another file of the account, or a
/// file unlinked while it is read, is refused. Judged on the handle that
/// is read, by the vouched set's reader and the annex folders' reader
/// alike.
fn one_link(nlink: u64) -> bool {
    nlink == 1
}

/// The blessing source of the release this program is built from: its
/// `api/plugins-blessed`, read at build time.
fn named() -> Blessing {
    blessed(include_str!("../../../api/plugins-blessed"))
}

/// The named list `text` as a blessing source; a list that does not parse
/// blesses nobody.
fn blessed(text: &str) -> Blessing {
    Blessing::from_list(text).unwrap_or_else(|_| Blessing::none())
}

/// The default entries this release ships, read at build time beside the
/// pin: install.sh installs no api/, so a host has no copy of them to read.
pub(crate) const RELEASE_DEFAULTS: &str = include_str!("../../../api/plugins-default");

/// The serial a row shows: the serial of the signed vetted list the host
/// accepted, only when that list has an entry of this plugin at this
/// commit; before that, the list_serial of the release's default entry of
/// the same plugin and commit; otherwise None. Two default entries of the
/// same plugin at the same commit are refused the file's way, never the
/// first of them. A defaults file that does not parse covers nothing, as a
/// blessed list that does not parse blesses nobody: never a guessed value.
fn shown_serial(
    accepted: Option<&VettedList>,
    defaults: &str,
    plugin: &str,
    commit: &str,
) -> Option<i64> {
    if let Some(list) = accepted.filter(|l| l.serial >= 1 && list_covers(l, plugin, commit)) {
        return Some(list.serial as i64);
    }
    tehas_core::plugin::vetted::parse_defaults(defaults.as_bytes())
        .ok()?
        .entries
        .into_iter()
        .find(|d| d.plugin == plugin && d.entry.commit == commit)
        .map(|d| d.list_serial as i64)
}

/// Whether `list` has a vetted entry of `plugin` at `commit`.
fn list_covers(list: &VettedList, plugin: &str, commit: &str) -> bool {
    list.plugins
        .iter()
        .any(|p| p.name == plugin && p.vetted.as_ref().is_some_and(|e| e.commit == commit))
}

/// The stored files of the signed vetted list, each None when the host has no
/// such file: the bytes under `state/vetted/`, read again through the reader
/// that let them in.
struct Stored {
    /// What a host before 2.3 stored.
    older: Option<VettedList>,
    /// The list of 2.3, with its own bytes.
    list: Option<(VettedList, Vec<u8>)>,
}

/// A stored file that is there and does not read, or no longer parses. It is
/// never taken for a file that is not there: what it withdrew, and the
/// lowest serial the host may take, are then not known.
#[derive(Debug)]
struct Unread {
    /// Each such file, with why.
    files: Vec<(PathBuf, String)>,
    /// The serial of the other file, when that one reads.
    known: Option<u64>,
}

impl Stored {
    fn read(home: &Path) -> Result<Stored, Unread> {
        use tehas_core::home::{Home, State};
        let mut files = Vec::new();
        let mut one = |file: State| {
            let at = Home::new(home).state(file);
            let read = match std::fs::read(&at) {
                // A link to nothing is there, and does not read.
                Err(_) if std::fs::symlink_metadata(&at).is_err_and(|e| gone(&e)) => return None,
                Err(e) => Err(e.to_string()),
                Ok(bytes) => tehas_core::plugin::vetted::parse(&bytes).map(|l| (l, bytes)),
            };
            read.map_err(|why| files.push((at, why))).ok()
        };
        let older = one(State::OlderVettedList).map(|(list, _)| list);
        let stored = Stored {
            older,
            list: one(State::VettedList),
        };
        if files.is_empty() {
            return Ok(stored);
        }
        let known = stored.floor();
        Err(Unread { files, known })
    }

    /// The serial no fetched list may be below: the higher of the two.
    fn floor(&self) -> Option<u64> {
        let list = self.list.as_ref().map(|(l, _)| l.serial);
        self.older.as_ref().map(|l| l.serial).max(list)
    }
}

fn gone(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound
}

impl Unread {
    /// Each file with why it does not read.
    fn files(&self) -> Vec<String> {
        self.files
            .iter()
            .map(|(at, why)| format!("{} does not read: {why}", at.display()))
            .collect()
    }

    /// What `tehas update` says: the files, what follows, and what a person
    /// can do. To move a file away is theirs alone, for it gives up what the
    /// file withdrew and its serial, and the words say what is left of both.
    fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .files()
            .into_iter()
            .map(|f| format!("plugins: {f}"))
            .collect();
        lines.push(
            "plugins: so no signed list is in force and no new one is taken, as the lowest serial to take is not known; plugins that run go on"
                .to_string(),
        );
        let (them, content, away) = match self.files.len() {
            1 => ("the file", "its content is", "it"),
            _ => ("the files", "their content is", "them"),
        };
        let left = match self.known {
            Some(n) => format!(
                "The other file's serial {n} still holds, and no list below it is taken, though the lost list may have had a higher one"
            ),
            None => "No serial is left then: the floor begins anew with the next signed list, whatever its serial".to_string(),
        };
        lines.push(format!(
            "plugins: the way out: make {them} readable and run tehas update again. Only if {content} lost, move {away} away first: the host then forgets what the lost list withdrew until it takes a new list. {left}"
        ));
        lines
    }
}

/// The accepted signed vetted list in force on the host. One that came from
/// 2.2 has the older file alone until its first list of 2.3, and both after
/// it. When either file does not read there is no list, and the host runs on
/// the release's defaults: never on the other file alone, which may still
/// have what the lost one withdrew.
fn stored_list(home: &Path) -> Result<Option<VettedList>, Unread> {
    let Stored { older, list } = Stored::read(home)?;
    Ok(match list {
        None => older,
        Some((list, _)) => Some(tehas_core::plugin::vetted::pair::in_force(
            list,
            older.as_ref(),
        )),
    })
}

/// [`stored_list`] for the command `what`: the one way every reader gets it.
/// A file that does not read is said on standard error, and is no list.
fn list_for(home: &Path, what: &str) -> Option<VettedList> {
    stored_list(home).unwrap_or_else(|unread| {
        for file in unread.files() {
            eprintln!("{what}: {file}");
        }
        eprintln!("{what}: so no signed list is in force; tehas update says the way out");
        None
    })
}

/// The list's vetted entry of `plugin` standing at `commit`: the entry the
/// approval question asks about, and what the listing shows the serial of.
/// An entry that has lost its standing answers nothing, as no entry.
fn vetted_entry<'a>(
    list: &'a VettedList,
    plugin: &str,
    commit: &str,
) -> Option<&'a tehas_core::plugin::vetted::Entry> {
    list.plugins
        .iter()
        .find(|p| p.name == plugin)?
        .vetted
        .as_ref()
        .filter(|e| e.state == tehas_core::plugin::vetted::Word::Vetted && e.commit == commit)
}

/// What the accepted signed vetted list answers of each row: external
/// when the list's standing entry of its plugin at its commit flags a
/// package built outside tehas, false everywhere else. An entry without
/// the flag and no entry at all cover nothing. One lookup per row.
fn mark_external(rows: &mut [Row], accepted: Option<&VettedList>) {
    for row in rows {
        row.external = accepted
            .as_ref()
            .and_then(|l| vetted_entry(l, &row.pin.name, &row.pin.commit))
            .is_some_and(|e| e.external.is_some());
    }
}

/// What the host kept of each row's version, told beside a plugin that is
/// ready: since when its tag was not checked, or why the next update may
/// refuse it. A refusal says its own reason.
fn mark_versions(rows: &mut [Row], kept: &dyn Fn(&str) -> Record) {
    for row in rows {
        let (Word::Ready, Some(v)) = (row.state.state, row.version.as_mut()) else {
            continue;
        };
        let stands = kept(&row.pin.name).stands(&row.pin.url, &v.tag, &row.pin.commit);
        v.note = stands.unwrap_or_else(|why| Some(format!("{why}; run tehas update")));
    }
}

/// Why a plugin named on `TEHAS_PLUGINS_OFF` is off, as its enablement
/// record keeps it. The words of the listing and of the update step. A
/// record that still reads as enabled means the next `tehas update` has
/// not rewritten it yet: the host still serves the plugin until it does.
fn off_reason(kept: Option<Enablement>) -> String {
    match kept {
        Some(e) if e.enabled => {
            "named in TEHAS_PLUGINS_OFF, not applied until tehas update".to_string()
        }
        Some(e) => e.why.unwrap_or_else(|| "no reason was kept".to_string()),
        None => "named in TEHAS_PLUGINS_OFF".to_string(),
    }
}

/// The runs of a plugin in the home's store; none when it cannot be read.
fn store_runs(home: &Path, name: &str) -> (Option<Value>, u64) {
    let since = tehas_core::time::now().div_euclid(86_400) * 86_400;
    let runs = Verb::PluginRuns {
        plugin: name.to_string(),
        no_calls: true,
    };
    match crate::store::call(home, &runs) {
        Ok(v) => {
            let runs = v["runs"].as_array().cloned().unwrap_or_default();
            runs::last_and_today(&runs, since)
        }
        Err(_) => (None, 0),
    }
}

fn text_or_null(s: &Option<String>) -> J {
    s.as_deref().map_or(J::Null, J::str)
}

fn last_json(l: &Value) -> J {
    let n = |k: &str| l[k].as_i64().map_or(J::Null, J::int);
    let s = |k: &str| l[k].as_str().map_or(J::Null, J::str);
    obj(vec![
        ("kind", s("kind")),
        ("trigger", s("trigger")),
        ("start", n("start")),
        ("end", n("end")),
        ("result", s("result")),
        ("tokens", n("tokens")),
    ])
}

/// The object of `--json`, api/plugin.schema.json.
pub fn json(rows: &[Row]) -> J {
    let plugins = rows
        .iter()
        .map(|r| {
            let mut fields = vec![
                ("name", J::str(&r.pin.name)),
                (
                    "kind",
                    J::str(match r.kind {
                        Kind::Plugin => "plugin",
                        Kind::Adapter(_) => "adapter",
                    }),
                ),
            ];
            // A delivered plugin: its annex, and no URL of its own.
            if let Some(annex) = &r.annex {
                fields.push(("annex", J::str(annex)));
            }
            fields.extend(vec![
                (
                    "url",
                    match (&r.annex, &r.kind) {
                        (None, Kind::Plugin) => J::str(&r.pin.url),
                        _ => J::Null,
                    },
                ),
                (
                    "commit",
                    match &r.kind {
                        Kind::Adapter(None) => J::Null,
                        _ if r.pin.commit.is_empty() => J::Null,
                        _ => J::str(&r.pin.commit),
                    },
                ),
            ]);
            if let Some(v) = &r.version {
                fields.push(("version", J::str(&v.tag)));
                fields.push(("version_note", text_or_null(&v.note)));
            }
            // The adapter: what the release's pin names of it.
            if let Kind::Adapter(pinned) = &r.kind {
                let of = |f: fn(&AdapterPin) -> &String| {
                    pinned.as_ref().map_or(J::Null, |p| J::str(f(p)))
                };
                fields.extend(vec![
                    ("tag", of(|p| &p.tag)),
                    ("asset_sha256", of(|p| &p.asset)),
                    ("component_sha256", of(|p| &p.component)),
                ]);
            }
            fields.extend(vec![
                (
                    "grants",
                    J::Arr(r.grants.iter().map(|g| J::str(g.as_str())).collect()),
                ),
                (
                    "state",
                    J::str(match &r.off {
                        Some(_) => "off",
                        None => r.state.state.word(),
                    }),
                ),
                (
                    "refusal",
                    match &r.off {
                        Some(why) => J::str(why),
                        None => r.state.refusal.as_deref().map_or(J::Null, J::str),
                    },
                ),
                ("manifest_sha256", text_or_null(&r.state.manifest_sha256)),
                ("package_sha256", text_or_null(&r.package_sha256)),
                ("vetted_serial", r.vetted_serial.map_or(J::Null, J::int)),
            ]);
            // Only where it is true: a released industry refuses the
            // adapter's row for a field it does not know.
            if r.external {
                fields.push(("external", J::bool(true)));
            }
            fields.extend(vec![
                (
                    "standing",
                    J::str(match &r.standing_why {
                        Some(_) => "none",
                        None => "embedded",
                    }),
                ),
                (
                    "standing_why",
                    r.standing_why.as_deref().map_or(J::Null, J::str),
                ),
                ("last_run", r.last.as_ref().map_or(J::Null, last_json)),
                ("tokens_today", J::int(r.tokens_today as i64)),
            ]);
            obj(fields)
        })
        .collect();
    // The name of the adapter this release runs, as its default entries
    // name it; a release whose entries name none says so with null.
    let adapter = default_adapter().map_or(J::Null, |name| J::str(&name));
    obj(vec![
        ("api", J::int(1)),
        ("adapter", adapter),
        ("plugins", J::Arr(plugins)),
    ])
}

/// The lines a person reads.
pub fn text(rows: &[Row]) -> Vec<String> {
    let (adapters, plugins): (Vec<&Row>, Vec<&Row>) = rows
        .iter()
        .partition(|r| matches!(r.kind, Kind::Adapter(_)));
    let mut lines = plugin_lines(&plugins);
    for r in adapters {
        let state = match &r.state.refusal {
            Some(why) => format!("{}: {}", r.state.state.word(), coded(why)),
            None => r.state.state.word().to_string(),
        };
        lines.push(match &r.kind {
            Kind::Adapter(Some(pin)) => format!(
                "{}\tadapter {}@{}\t{state}",
                r.pin.name, pin.tag, pin.commit
            ),
            _ => format!("{}\tadapter\t{state}", r.pin.name),
        });
    }
    lines
}

/// The lines of the plugins' rows.
fn plugin_lines(rows: &[&Row]) -> Vec<String> {
    if rows.is_empty() {
        return vec!["no plugins: TEHAS_PLUGINS names none".to_string()];
    }
    rows.iter()
        .map(|r| {
            let grants = if r.grants.is_empty() {
                "none".to_string()
            } else {
                r.grants.join(" ")
            };
            let state = match (&r.off, &r.state.refusal) {
                (Some(why), Some(refusal)) => {
                    format!("off: {why} (refused: {refusal})")
                }
                (Some(why), None) => format!("off: {why}"),
                (None, Some(why)) => format!("{}: {why}", r.state.state.word()),
                (None, None) => r.state.told(),
            };
            let state = coded(&state);
            if let Some(annex) = &r.annex {
                let standing = match r.standing_why {
                    Some(_) => "none",
                    None => "embedded",
                };
                return format!(
                    "{}\tannex {annex}@{}\t{state}\tstanding: {standing}",
                    r.pin.name, r.pin.commit
                );
            }
            let last = match &r.last {
                None => "last run: none".to_string(),
                Some(l) => format!(
                    "last run: {} {}, {}",
                    l["kind"].as_str().unwrap_or("?"),
                    l["trigger"].as_str().unwrap_or("?"),
                    l["result"].as_str().unwrap_or("running")
                ),
            };
            let named = if r.external {
                format!("{} external", r.pin.name)
            } else {
                r.pin.name.clone()
            };
            let at = match &r.version {
                None => r.pin.commit.clone(),
                Some(v) if r.pin.commit.is_empty() => v.tag.clone(),
                Some(v) => format!("{} ({})", v.tag, r.pin.commit),
            };
            let note = match r.version.as_ref().and_then(|v| v.note.as_ref()) {
                Some(note) => format!("; {}", coded(note)),
                None => String::new(),
            };
            format!(
                "{named}\t{}@{at}\t{state}{note}\tgrants: {grants}\t{last}\ttokens today: {}",
                r.pin.url, r.tokens_today
            )
        })
        .collect()
}

fn home() -> Option<PathBuf> {
    env::var_os("TEHAS_HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// The host's own names, for whether the model's endpoint is on it.
fn host_names() -> Vec<String> {
    let mut out = Vec::new();
    for file in ["/proc/sys/kernel/hostname", "/etc/hostname"] {
        if let Ok(n) = std::fs::read_to_string(file) {
            let n = n.trim().to_ascii_lowercase();
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// The commit a review reads.
struct Target {
    /// What runs now, to say what changed since: the commit itself when
    /// nothing is granted yet.
    pin: Pin,
    commit: String,
    /// The version whose tag names the commit.
    version: Option<String>,
    /// Whether TEHAS_PLUGINS names what is reviewed already.
    set: bool,
}

/// What `tehas plugin review` reads of `pinned`: `at`, a commit or a
/// version's tag, or without one what TEHAS_PLUGINS names. A tag is asked
/// for its commit now.
fn target(
    x: &mut dyn exec::Exec,
    home: &Path,
    pinned: &plugin::Pinned,
    at: Option<&str>,
    now: i64,
) -> Result<Target, String> {
    let e = &pinned.entry;
    let version = match at {
        Some(at) => version_pin::is_tag(at).then_some(at),
        None => pinned.version(),
    };
    let commit = match (version, at, &pinned.pin) {
        (Some(tag), _, _) => versions::named(x, home, (&e.name, &e.url, tag), now)?,
        (None, Some(commit), _) => commit.to_string(),
        (None, None, Some(pin)) => pin.commit.clone(),
        (None, None, None) => return Err(pinned.not_granted()),
    };
    let pin = pinned.pin.clone().unwrap_or_else(|| Pin {
        name: e.name.clone(),
        url: e.url.clone(),
        commit: commit.clone(),
    });
    let set = match &e.at {
        plugin::At::Version(tag) => version == Some(tag),
        plugin::At::Commit(c) => version.is_none() && *c == commit,
    };
    Ok(Target {
        set,
        pin,
        commit,
        version: version.map(str::to_string),
    })
}

fn review_main(
    home: &Path,
    get: &dyn Fn(&str) -> String,
    name: &str,
    at: Option<&str>,
    json_out: bool,
    operator: Option<&Path>,
) -> u8 {
    let pinned = plugin::pinned_of(get, allowed(get)).unwrap_or_default();
    let Some(pinned) = pinned.into_iter().find(|p| p.entry.name == name) else {
        eprintln!("tehas plugin review: TEHAS_PLUGINS names no plugin {name}: tehas plugin enable <address> shows the review of a new one before it asks");
        return exit::USAGE;
    };
    let mut host = exec::Host;
    let mut x = account::WithAccount::of_the_app(&mut host);
    let now = tehas_core::time::now();
    let Target {
        pin,
        commit,
        version,
        set,
    } = match target(&mut x, home, &pinned, at, now) {
        Ok(t) => t,
        Err(why) => {
            eprintln!("tehas plugin review: {}", coded(&why));
            return exit::FAILED;
        }
    };
    let models = tehas_core::models::ModelFile::read(&tehas_core::models::host_path());
    let names = host_names();
    // The approval question goes to the stored list, not a path of its
    // own: the entry of this plugin at this commit, when the update
    // accepted one.
    let accepted = list_for(home, "tehas plugin review");
    let entry = accepted
        .as_ref()
        .and_then(|l| vetted_entry(l, &pin.name, &commit));
    let given = review::Given {
        home,
        get,
        models: &models,
        names: &names,
        operator,
        vetted: entry,
    };
    let r = match review::review(&mut x, &given, &pin, &commit) {
        Ok(r) => review::Review {
            set,
            ..match &version {
                Some(tag) => r.of_version(tag),
                None => r,
            }
        },
        Err(why) => {
            eprintln!("tehas plugin review: {}", coded(&why));
            return exit::FAILED;
        }
    };
    if json_out {
        match r.json() {
            Ok(j) => outln!("{j}"),
            Err(why) => {
                eprintln!("tehas plugin review: the answer could not be written: {why}");
                return exit::FAILED;
            }
        }
    } else {
        for line in r.text() {
            outln!("{line}");
        }
    }
    for (line, why) in &r.left {
        let why = coded(why);
        eprintln!("tehas plugin review: not checked here: {line}: {why}");
    }
    if r.refusals().is_empty() {
        exit::OK
    } else {
        exit::NO
    }
}

/// A plugin moved to a version, or turned on at one.
enum Move<'a> {
    Update(raise::Asked<'a>),
    Enable(enable::Asked<'a>),
}

/// `tehas plugin update` and `tehas plugin enable`, with the host's models,
/// names and accepted list, as [`review_main`] has them.
fn moved(given: &change::Given, get: &dyn Fn(&str) -> String, by: &Caller, asked: Move) -> u8 {
    let home = given.home;
    let models = tehas_core::models::ModelFile::read(&tehas_core::models::host_path());
    let what = match &asked {
        Move::Update(_) => "tehas plugin update",
        Move::Enable(_) => "tehas plugin enable",
    };
    let accepted = list_for(home, what);
    let look = review::Given {
        home,
        get,
        models: &models,
        names: &host_names(),
        operator: by.operator,
        vetted: None,
    };
    let vetted = |name: &str, commit: &str| vetted_entry(accepted.as_ref()?, name, commit);
    let step: &mut raise::Step = &mut |x| step_now(x, given.start, home, by.fetch, by.check);
    let mut host = crate::settings::quiet_host(given.bash);
    let person = &mut raise::Person {
        ask: &mut change::ask,
        // The review is coded in its own text: this is a second guard, and
        // no law fails without it.
        tell: &mut |line| eprintln!("{}", coded(line)),
    };
    let mut bare = exec::Host;
    let x = &mut account::WithAccount::of_the_app(&mut bare);
    let with = (&look, &vetted as &raise::Vetted);
    let (what, done) = match asked {
        Move::Update(asked) => (
            format!("update: {}", asked.name),
            raise::run(x, &mut host, given, with, asked, person, step),
        ),
        Move::Enable(asked) => (
            format!("enable: {}", asked.url),
            enable::run(x, &mut host, given, with, asked, person, step),
        ),
    };
    match done {
        Ok(done) => {
            outln!("{done}");
            exit::OK
        }
        Err(crate::instance_file::Refused(rc, why)) => {
            eprintln!("tehas plugin {what}: {}", coded(&why));
            rc
        }
    }
}

/// What the program that runs `tehas plugin` brings: the operator's program,
/// who it runs as, the bash that reads the settings, and the network and the
/// verifier of the signed list.
#[derive(Clone, Copy)]
pub struct Caller<'a> {
    pub operator: Option<&'a Path>,
    pub uid: &'a str,
    pub bash: &'a str,
    pub fetch: &'a crate::ListFetch,
    pub check: &'a crate::ListCheck,
}

/// `tehas plugin`.
pub fn main(given: &[String], by: &Caller) -> u8 {
    let operator = by.operator;
    let asked = match words(given) {
        Ok(w) => w,
        Err(rc) => return rc,
    };
    let get = |name: &str| env::var(name).unwrap_or_default();
    // No settings: an author's folder on any machine. The check needs no
    // feature switch either; the tests run only with the feature on.
    let asked = match asked {
        Words::Check { dir, json } => return check_main(&dir, json, operator),
        Words::Test { dir, filter, json } => {
            return test::main(&dir, filter.as_deref(), json, &get, operator)
        }
        other => other,
    };
    let what = match asked {
        Words::List { .. } => "tehas plugin",
        Words::Review { .. } => "tehas plugin review",
        Words::Skills { .. } => "tehas plugin skills",
        Words::Views { .. } => "tehas plugin views",
        Words::Take { .. } => "tehas plugin take",
        Words::Update { .. } => "tehas plugin update",
        Words::Enable { .. } => "tehas plugin enable",
        Words::Change { verb, .. } => match verb {
            change::Verb::Disable => "tehas plugin disable",
            change::Verb::Remove => "tehas plugin remove",
        },
        Words::Check { .. } | Words::Test { .. } => return exit::USAGE,
    };
    // The list reads and answers while the feature is off, and `enable` turns
    // it on where this release can; every other verb needs it on. With TEHAS_PLUGIN=on the load takes the line and
    // every verb below runs its real work.
    let turned = |name: &str| match (&asked, name) {
        (Words::Enable { .. }, "TEHAS_PLUGIN") => "on".to_string(),
        _ => get(name),
    };
    let held = features::needs("plugins", what, &turned);
    if let (Err(why), false) = (&held, matches!(asked, Words::List { .. })) {
        eprintln!("{what}: {why}");
        return exit::SETTINGS;
    }
    let Some(home) = home() else {
        eprintln!("{what}: TEHAS_HOME is not set");
        return exit::SETTINGS;
    };
    match asked {
        Words::List { json: json_out } => {
            let instance = crate::settings::instance_dir(&crate::settings::this_environment());
            // The check above, in the words of a plugin's row.
            let held = features::needs("plugins", "this plugin", &get).err();
            let mut rows = listed(
                held.as_deref(),
                &get,
                &|name| prepare::read_state(&home, name),
                &|name| store_runs(&home, name),
                &|name| prepare::read_enablement(&home, name),
                delivered(
                    instance.bare_path(),
                    crate::account::uid(),
                    crate::account::gid(),
                ),
            );
            // The adapter's row reads its serial from the list the update
            // stored, through the same reader, when the host has one.
            // With the feature off no update looks at the list, so nothing
            // is said of it here either.
            let accepted = match &held {
                None => list_for(&home, what),
                Some(_) => stored_list(&home).ok().flatten(),
            };
            mark_external(&mut rows, accepted.as_ref());
            if held.is_none() {
                mark_versions(&mut rows, &|name| versions::read(&home, name));
            }
            rows.push(adapter_row(&home, &get, RELEASE_PIN, accepted.as_ref()));
            if json_out {
                outln!("{}", json(&rows).dump());
            } else {
                for line in text(&rows) {
                    outln!("{line}");
                }
            }
            exit::OK
        }
        Words::Review { name, commit, json } => {
            review_main(&home, &get, &name, commit.as_deref(), json, operator)
        }
        Words::Take { name, commit } => take::main(&home, &get, &name, &commit),
        Words::Update {
            name,
            to,
            yes,
            tokens,
        } => {
            let given = change::Given {
                home: &home,
                start: &crate::settings::this_environment(),
                uid: by.uid,
                bash: by.bash,
                forget: &|_, _| forget::Forgot::NoOperator,
            };
            let asked = raise::Asked {
                name: &name,
                to: to.as_deref(),
                yes: yes.as_deref(),
                tokens,
            };
            moved(&given, &get, by, Move::Update(asked))
        }
        Words::Enable {
            url,
            at,
            yes,
            tokens,
        } => {
            let given = change::Given {
                home: &home,
                start: &crate::settings::this_environment(),
                uid: by.uid,
                bash: by.bash,
                forget: &|_, _| forget::Forgot::NoOperator,
            };
            let asked = enable::Asked {
                url: &url,
                at: at.as_deref(),
                yes: yes.as_deref(),
                tokens,
            };
            moved(&given, &get, by, Move::Enable(asked))
        }
        Words::Change { verb, name, yes } => {
            let start = crate::settings::this_environment();
            let instance = crate::settings::instance_dir(&start);
            let given = change::Given {
                home: &home,
                start: &start,
                uid: by.uid,
                bash: by.bash,
                forget: &|name, url| forget::at_door(instance.bare_path(), name, url),
            };
            change::main(&given, &get, (verb, &name, yes.as_deref()))
        }
        // Answered above, before the settings.
        Words::Check { dir, json } => check_main(&dir, json, operator),
        Words::Test { dir, filter, json } => {
            test::main(&dir, filter.as_deref(), json, &get, operator)
        }
        Words::Skills { chat, json } => {
            let l = skills::list(&mut exec::Host, &home, &get, chat.as_deref());
            if json {
                outln!("{}", l.json().dump());
                for (name, why) in &l.left_out {
                    let why = coded(why);
                    eprintln!("tehas plugin skills: left out {name}: {why}");
                }
            } else {
                for line in l.text() {
                    outln!("{line}");
                }
            }
            exit::OK
        }
        Words::Views { json } => match views::list(&mut exec::Host, &home, &get) {
            Ok(l) => {
                if json {
                    outln!("{}", l.json().dump());
                } else {
                    for line in l.text() {
                        outln!("{line}");
                    }
                }
                exit::OK
            }
            Err(why) => {
                eprintln!("{what}: {}", coded(&why));
                exit::SETTINGS
            }
        },
    }
}

/// The plugins' step of `tehas update`, on the host.
/// The instance folder is where industry's push leaves the vouched set.
/// `fetch` answers for one asset of a signing repository's newest release,
/// and `check` answers for a fetched pair against the allowed identities:
/// the update's caller brings both, as it brings the network. The settings
/// are read again here, under the update's lock: a `tehas plugin disable` may
/// have written them after this run had loaded its own.
pub fn update_step(
    home: &Path,
    fetch: &crate::ListFetch,
    check: &crate::ListCheck,
) -> update::Said {
    let start = crate::settings::this_environment();
    let mut bare = exec::Host;
    let x = &mut account::WithAccount::of_the_app(&mut bare);
    step_now(x, &start, home, fetch, check)
}

/// [`update_step`] of a process that had loaded `start`.
fn step_now(
    x: &mut dyn exec::Exec,
    start: &tehas_core::settings::load::Vars,
    home: &Path,
    fetch: &crate::ListFetch,
    check: &crate::ListCheck,
) -> update::Said {
    let vars = match crate::settings::read_again(start) {
        Ok(vars) => vars,
        Err(why) => {
            return update::Said {
                lines: vec![format!(
                    "plugins: the settings are refused when read again, so no plugin was touched: {why}"
                )],
                refused: true,
                ..update::Said::default()
            }
        }
    };
    let get = |name: &str| vars.text(name);
    let instance = crate::settings::instance_dir(&vars);
    update::step(x, home, instance.bare_path(), &get, fetch, check)
}

/// The most characters a text a reason copies prints as between its
/// quotes, its escapes and the mark of a cut counted: the bound of
/// tehas-core's readers, whose rule this module holds a copy of.
const SHOWN_MAX: usize = 48;

/// A text a reason copies, as tehas-core's readers show it: quoted, every
/// character that does not print escaped, the zero width space and joiners
/// `hidden` lets through among them, and cut so that at most
/// [`SHOWN_MAX`] characters print, the last of them `…` when it is cut. It is
/// masked before the cut, which could leave a part of a value that no mask knows.
fn quoted(text: &str) -> String {
    quoted_to(text, SHOWN_MAX)
}

/// [`quoted`] with room for `max` characters.
fn quoted_to(text: &str, max: usize) -> String {
    let (pieces, over) = fit(masked_seen(text).chars(), max);
    format!("\"{}{}\"", pieces.concat(), if over { "…" } else { "" })
}

/// Text from a plugin, a git command or a folder as a reason shows it:
/// bare only when it passed a grammar check (`plain`) and fits the cut,
/// else as [`quoted`] shows it.
fn shown(text: &str, plain: bool) -> String {
    if plain && text.chars().count() <= SHOWN_MAX {
        text.to_string()
    } else {
        quoted(text)
    }
}

/// `path` read from an annex folder, under the fixed `prefix` of the reader's
/// own words, as a reason shows it: quoted whole, the prefix as it is and
/// the path by the rule of [`quoted`], but cut to keep its end, where the
/// entry at fault is, with the `…` at its start. A path is up to 16
/// folders deep.
fn under(prefix: &str, path: &str) -> String {
    let (mut pieces, over) = fit(masked_seen(path).chars().rev(), SHOWN_MAX);
    pieces.reverse();
    format!(
        "\"{prefix}/{}{}\"",
        if over { "…" } else { "" },
        pieces.concat()
    )
}

/// The printed form of each of `chars` while they fit in `room`, and
/// whether any is left out; when one is, they fit in `room - 1`, which
/// leaves a place for the mark.
fn fit(chars: impl Iterator<Item = char>, room: usize) -> (Vec<String>, bool) {
    let mut pieces = Vec::new();
    let mut n = 0;
    for c in chars {
        let p = printed(c);
        n += p.chars().count();
        pieces.push(p);
        if n > room {
            while n >= room {
                n -= pieces.pop().map_or(0, |p| p.chars().count());
            }
            return (pieces, true);
        }
    }
    (pieces, false)
}

/// One character as a reason prints it: escaped when it does not print,
/// else as it is.
fn printed(c: char) -> String {
    if !c.is_ascii() && (hidden(c) || ignorable(c) || blank(c)) {
        c.escape_unicode().to_string()
    } else {
        c.escape_debug().to_string()
    }
}

/// A character std may take for printable that prints blank: a space
/// other than U+0020, and the braille blank.
fn blank(c: char) -> bool {
    c.is_whitespace() || c == '\u{2800}'
}

/// Why `reason` breaks the rule of a copied text, or None when it keeps
/// it: no character that does not print shows raw, no run of letters and
/// digits is longer than the cut, and a cut shows its mark.
#[cfg(test)]
fn unruly(reason: &str) -> Option<String> {
    let raw =
        |c: char| c != ' ' && (c.is_control() || c.is_whitespace() || hidden(c) || ignorable(c));
    if let Some(c) = reason.chars().find(|&c| raw(c)) {
        return Some(format!("{c:?} prints raw: {reason:?}"));
    }
    let run = reason
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::len)
        .max()
        .unwrap_or(0);
    if run > 48 || !reason.contains('…') {
        return Some(format!("not cut: {reason:?}"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// The harm: a text is cut first, and the mask no longer knows what is left
    /// of a value, its end without its start or its start alone.
    #[test]
    fn a_copied_text_is_masked_before_it_is_cut() {
        let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
        let seen = |text: &str| (4..=token.len() - 8).any(|at| text.contains(&token[at..at + 8]));
        for before in 0..60 {
            for after in 0..60 {
                let (front, back) = ("d/".repeat(before), "/e".repeat(after));
                let text = format!("{front}{token}{back}");
                for shown in [quoted(&text), quoted_to(&text, 20), under("p", &text)] {
                    assert!(!seen(&shown), "{before} {after}: {shown}");
                }
            }
        }
        let long = "a-path-of-a-plugin/".repeat(4);
        assert_eq!(quoted("dist/x.js"), "\"dist/x.js\"");
        assert!(quoted(&long).ends_with("…\"") && under("p", &long).starts_with("\"p/…"));
    }
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use tehas_core::testdir::TestDir;

    #[test]
    fn take_is_given_a_name_and_a_whole_commit_and_nothing_else() {
        let given = |w: &[&str]| words(&w.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        let c = "a".repeat(40);
        let take = Words::Take {
            name: "floorplan".into(),
            commit: c.clone(),
        };
        assert_eq!(given(&["take", "floorplan", &c]), Ok(take));
        for bad in [
            &["take"][..],
            &["take", "floorplan"],
            &["take", "floorplan", &c[1..]],
            &["take", "floorplan", "v1.2.0"],
            &["take", "Floor-plan", &c],
            &["take", "floorplan", &c, "x"],
            &["take", "floorplan", &c, JSON],
        ] {
            assert_eq!(given(bad), Err(exit::USAGE), "{bad:?}");
        }
    }

    /// The plugins the annex folders deliver are listed after those of
    /// TEHAS_PLUGINS, each with its annex and no URL of its own: embedded
    /// and ready while it stands, none and refused with the reason when
    /// it does not (tehas-app/tehas-factory#4479).
    #[test]
    fn a_delivered_plugin_is_listed_with_its_annex_and_standing() {
        let instance = annexes_tests::world("plugin-list-annexes");
        let meta = std::fs::metadata(&instance).unwrap();
        let (uid, gid) = (Some(meta.uid()), Some(meta.gid()));
        let listed = |rows: &[Row]| -> serde_json::Value {
            serde_json::from_str(&json(rows).dump()).unwrap()
        };
        let rows = delivered(&instance, uid, gid);
        let all = listed(&rows);
        let plugins = all["plugins"].as_array().unwrap();
        let names: Vec<(&str, &str)> = plugins
            .iter()
            .map(|p| (p["annex"].as_str().unwrap(), p["name"].as_str().unwrap()))
            .collect();
        assert_eq!(
            names,
            [("kanban", "cards"), ("obeya", "panel"), ("obeya", "board")]
        );
        for p in plugins {
            assert_eq!(p["url"], serde_json::Value::Null);
            assert_eq!(p["commit"], PIN);
            assert_eq!(p["grants"], serde_json::json!([]));
            assert_eq!(p["state"], "ready");
            assert_eq!(p["refusal"], serde_json::Value::Null);
            assert_eq!(p["standing"], "embedded");
            assert_eq!(p["standing_why"], serde_json::Value::Null);
            assert!(p["manifest_sha256"].as_str().unwrap().len() == 64);
            assert!(p["package_sha256"].as_str().unwrap().len() == 64);
        }
        assert_eq!(
            text(&rows)[1],
            format!("panel\tannex obeya@{PIN}\tready\tstanding: embedded")
        );
        // The annex refused: each of its plugins none, with the reason.
        let key = instance.join("annexes/obeya/key.pub");
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o666)).unwrap();
        let rows = delivered(&instance, uid, gid);
        let all = listed(&rows);
        let why = "annexes/obeya/key.pub is writable by group or others";
        for p in &all["plugins"].as_array().unwrap()[1..] {
            assert_eq!(p["standing"], "none");
            assert_eq!(p["standing_why"], why);
            assert_eq!(p["state"], "refused");
            assert_eq!(p["refusal"], why);
            assert_eq!(p["package_sha256"], serde_json::Value::Null);
        }
        assert_eq!(all["plugins"][0]["standing"], "embedded");
        assert_eq!(
            text(&rows)[1],
            format!("panel\tannex obeya@{PIN}\trefused: {why}\tstanding: none")
        );
        let held = super::listed(
            Some("the plugins feature is off"),
            &vars(&[]),
            &none,
            &never,
            &no_record,
            delivered(&instance, uid, gid),
        );
        assert_eq!(
            text(&held)[1],
            format!("panel\tannex obeya@{PIN}\toff: the plugins feature is off (refused: {why})\tstanding: none")
        );
        let held_json: serde_json::Value = serde_json::from_str(&json(&held).dump()).unwrap();
        assert_eq!(held_json["plugins"][1]["state"], "off");
        assert_eq!(
            held_json["plugins"][1]["refusal"],
            "the plugins feature is off"
        );
        // A kept refusal is masked in both lists, a plugin's and an adapter's.
        let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
        // A character that is not seen does not keep the value from the mask.
        let mut rows = rows;
        let broken = format!("{}\u{200b}{}", &token[..9], &token[9..]);
        for (r, token) in rows.iter_mut().zip([&token, &broken, &token]) {
            r.state = State::refused(PIN, format!("no {token} here"));
            r.standing_why = Some(Refusal::of(token));
        }
        rows[2].kind = Kind::Adapter(None);
        for said in [text(&rows).join("\n"), json(&rows).dump()] {
            let bare = said.replace([' ', '"'], "");
            let refused = ["refused:***", "refusal:***"].map(|w| bare.matches(w).count());
            assert_eq!(refused.iter().sum::<usize>(), 3, "{said}");
            assert!(!said.contains(&token[4..20]), "{said}");
        }
        // The line of one that is off says its refusal beside, masked too.
        let off = Some("the plugins feature is off");
        let held = super::listed(off, &vars(&[]), &none, &never, &no_record, rows);
        let said = text(&held).join("\n");
        assert_eq!(said.matches("(refused: ***)").count(), 2, "{said}");
        assert!(!said.contains(&token[4..20]), "{said}");
        // Not vouched for at all: nothing listed.
        std::fs::remove_file(instance.join("vouched.json")).unwrap();
        assert!(delivered(&instance, uid, gid).is_empty());
    }

    /// With the feature off no plugin runs: a pin row and a delivered row
    /// that stands are both off, with the reason, whatever they would read.
    #[test]
    fn with_the_feature_off_every_plugin_is_off_with_the_reason() {
        let instance = annexes_tests::world("plugin-list-held");
        let meta = std::fs::metadata(&instance).unwrap();
        let standing = delivered(&instance, Some(meta.uid()), Some(meta.gid()));
        assert_eq!(standing[0].standing_why, None);
        assert_eq!(standing[0].state.state, Word::Ready);
        let line = format!("{PIN} view");
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", &line),
        ]);
        let why = features::needs("plugins", "this plugin", &get).unwrap_err();
        assert!(why.contains("set TEHAS_PLUGIN=on"), "{why}");
        let rows = listed(Some(&why), &get, &none, &never, &no_record, standing);
        let all: serde_json::Value = serde_json::from_str(&json(&rows).dump()).unwrap();
        let plugins = all["plugins"].as_array().unwrap();
        assert_eq!(plugins.len(), 4);
        for p in plugins {
            assert_eq!(p["state"], "off", "{p}");
            assert_eq!(p["refusal"], why.as_str(), "{p}");
        }
        assert_eq!(
            text(&rows)[0],
            format!(
                "floorplan\t{URL}@{PIN}\toff: {why}\tgrants: view\tlast run: none\ttokens today: 0"
            )
        );
        assert_eq!(
            text(&rows)[2],
            format!("panel\tannex obeya@{PIN}\toff: {why}\tstanding: embedded")
        );
    }

    /// A home with the adapter host and `component` installed where the
    /// host reads them, and a pin of four lines naming `pinned` as the
    /// component's sha256.
    fn adapter_home(name: &str, component: Option<&[u8]>, pinned: &str) -> (TestDir, String) {
        let home = TestDir::new(name);
        let libexec = home.join("libexec");
        std::fs::create_dir_all(libexec.join("adapter")).unwrap();
        std::fs::write(libexec.join("tehas-adapter"), b"\x7fELF the host").unwrap();
        std::fs::set_permissions(
            libexec.join("tehas-adapter"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        if let Some(bytes) = component {
            std::fs::write(libexec.join(features::ADAPTER_COMPONENT), bytes).unwrap();
        }
        let pin = format!(
            "tag=v1.0.0-rc.5\ncommit={PIN}\nasset-sha256={}\ncomponent-sha256={pinned}\n",
            "a".repeat(64)
        );
        (home, pin)
    }

    /// What `--json` prints of the adapter's row alone.
    fn adapter_dump(row: Row) -> String {
        json(&[row]).dump()
    }

    /// The adapter's row is ready when the adapter host and a component of
    /// the pinned sha256 are installed, and carries the pin's tag, commit
    /// and digests, no package digest and the kind adapter.
    #[test]
    fn the_adapter_is_ready_with_its_pin_when_its_component_is_the_pinned_one() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let (home, pin) = adapter_home("adapter-ready", Some(bytes), &sum);
        let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(adapter_row(
            home.path(),
            &vars(&[]),
            &pin,
            None,
        )))
        .unwrap();
        // The name the row and the listing carry is the entries' own.
        let name = default_adapter().expect("the release names its default adapter");
        assert_eq!(all["adapter"], name);
        let row = &all["plugins"][0];
        assert_eq!(row["kind"], "adapter");
        assert_eq!(row["name"], name);
        assert_eq!(row["state"], "ready", "{row}");
        assert_eq!(row["refusal"], serde_json::Value::Null);
        assert_eq!(row["tag"], "v1.0.0-rc.5");
        assert_eq!(row["commit"], PIN);
        assert_eq!(row["asset_sha256"], "a".repeat(64));
        assert_eq!(row["component_sha256"], sum);
        assert_eq!(row["package_sha256"], serde_json::Value::Null);
        assert_eq!(row["url"], serde_json::Value::Null);
        assert_eq!(row["grants"], serde_json::json!([]));
        assert_eq!(
            text(&[adapter_row(home.path(), &vars(&[]), &pin, None)]),
            [
                "no plugins: TEHAS_PLUGINS names none".to_string(),
                format!("{name}\tadapter v1.0.0-rc.5@{PIN}\tready")
            ]
        );
    }

    /// Anything short of the host and the pinned component installed is
    /// refused with the reason: no host, no component, another component.
    #[test]
    fn the_adapter_is_refused_with_the_reason_short_of_its_pinned_component() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let refusal = |home: &Path, pin: &str| {
            let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(adapter_row(
                home,
                &vars(&[]),
                pin,
                None,
            )))
            .unwrap();
            let row = all["plugins"][0].clone();
            assert_eq!(row["state"], "refused", "{row}");
            assert_eq!(row["kind"], "adapter");
            assert_eq!(row["commit"], PIN);
            row["refusal"].as_str().unwrap().to_string()
        };
        let (home, pin) = adapter_home("adapter-no-component", None, &sum);
        assert_eq!(
            refusal(home.path(), &pin),
            "the component is missing: libexec has no adapter/adapter.wasm"
        );
        let (home, pin) = adapter_home("adapter-other", Some(b"\0asm another"), &sum);
        let why = refusal(home.path(), &pin);
        assert_eq!(
            why,
            "the component's sha256 is not the one this release pins"
        );
        assert!(!why.contains(&sum));
        let (home, pin) = adapter_home("adapter-no-host", Some(bytes), &sum);
        std::fs::remove_file(home.join("libexec/tehas-adapter")).unwrap();
        assert_eq!(
            refusal(home.path(), &pin),
            "not installed: libexec has no tehas-adapter"
        );
        // An install from a checkout: nothing of the adapter in libexec.
        let bare = TestDir::new("adapter-checkout");
        assert_eq!(
            refusal(bare.path(), &pin),
            "not installed: libexec has no tehas-adapter"
        );
        // A selector that names an adapter, which the load refuses, is
        // refused here too.
        let (home, pin) = adapter_home("adapter-named", Some(bytes), &sum);
        let named = format!("plugin:{}", default_adapter().unwrap());
        let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(adapter_row(
            home.path(),
            &vars(&[("TEHAS_ADAPTER", &named)]),
            &pin,
            None,
        )))
        .unwrap();
        assert_eq!(all["plugins"][0]["state"], "refused");
        assert_eq!(all["adapter"], default_adapter().unwrap());
    }

    /// The adapter's row: its state and refusal, as `--json` prints them.
    fn adapter_state(home: &Path, pin: &str) -> (String, String) {
        let dump = adapter_dump(adapter_row(home, &vars(&[]), pin, None));
        let all: serde_json::Value = serde_json::from_str(&dump).unwrap();
        let row = &all["plugins"][0];
        (
            row["state"].as_str().unwrap().to_string(),
            row["refusal"].as_str().unwrap_or_default().to_string(),
        )
    }

    /// The component is read only as a file of its own, opened once and
    /// judged on the handle: a link, a pipe, a folder or a device in its
    /// place, or a file over the bound, is refused with the reason, never
    /// followed, waited on or hashed.
    #[test]
    fn the_adapter_component_is_read_only_as_a_bounded_file() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let refused = |why: &str| ("refused".to_string(), why.to_string());
        let at = |home: &TestDir| home.join("libexec").join(features::ADAPTER_COMPONENT);
        // A link to the pinned bytes.
        let (home, pin) = adapter_home("adapter-link", None, &sum);
        std::fs::write(home.join("elsewhere.wasm"), bytes).unwrap();
        std::os::unix::fs::symlink(home.join("elsewhere.wasm"), at(&home)).unwrap();
        assert_eq!(
            adapter_state(home.path(), &pin),
            refused("the component is a link: libexec/adapter/adapter.wasm is read only as a file")
        );
        // A pipe: refused at once, not waited on.
        let (home, pin) = adapter_home("adapter-fifo", None, &sum);
        let made = std::process::Command::new("mkfifo")
            .arg(at(&home))
            .status()
            .unwrap();
        assert!(made.success());
        let (tx, rx) = std::sync::mpsc::channel();
        let path = home.to_path_buf();
        std::thread::spawn(move || tx.send(adapter_state(&path, &pin)).unwrap());
        let not_a_file =
            refused("the component is not a regular file: libexec/adapter/adapter.wasm");
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(10)),
            Ok(not_a_file.clone())
        );
        // A folder.
        let (home, pin) = adapter_home("adapter-folder", None, &sum);
        std::fs::create_dir(at(&home)).unwrap();
        assert_eq!(adapter_state(home.path(), &pin), not_a_file);
        // A device, given to the reader itself: a test cannot make one in
        // a home.
        assert_eq!(
            component_sum(Path::new("/dev/null")),
            Err(not_a_file.1.clone())
        );
        // One byte over the bound, pinned by its own sha256: refused
        // unread.
        let over = vec![0u8; (COMPONENT_MAX + 1) as usize];
        let (home, pin) = adapter_home("adapter-big", None, &tehas_core::sum::sha256_hex(&over));
        drop(over);
        let file = std::fs::File::create(at(&home)).unwrap();
        file.set_len(COMPONENT_MAX + 1).unwrap();
        assert_eq!(
            adapter_state(home.path(), &pin),
            refused("the component is over 64 MiB, too large to read")
        );
        // The pinned bytes, a file of its own: ready.
        let (home, pin) = adapter_home("adapter-plain", Some(bytes), &sum);
        assert_eq!(adapter_state(home.path(), &pin).0, "ready");
    }

    /// The adapter host counts as installed only as a program of its own
    /// that can run: an empty file, a file that is no program, or a link
    /// in its place is not installed, whatever its mode.
    #[test]
    fn the_adapter_host_is_installed_only_as_a_program_of_its_own() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let host = |home: &TestDir| home.join("libexec/tehas-adapter");
        let cannot_run = (
            "refused".to_string(),
            "not installed: libexec/tehas-adapter is not a program that runs".to_string(),
        );
        for (name, content) in [("empty", &b""[..]), ("text", &b"echo hi\n"[..])] {
            let (home, pin) = adapter_home(&format!("adapter-host-{name}"), Some(bytes), &sum);
            std::fs::write(host(&home), content).unwrap();
            assert_eq!(adapter_state(home.path(), &pin), cannot_run, "{name}");
        }
        // A link to a program elsewhere: the host it starts reads the
        // component beside that program, not the one hashed here.
        let (home, pin) = adapter_home("adapter-host-link", Some(bytes), &sum);
        let elsewhere = home.join("elsewhere");
        std::fs::rename(host(&home), &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, host(&home)).unwrap();
        assert_eq!(
            adapter_state(home.path(), &pin),
            (
                "refused".to_string(),
                "not installed: libexec/tehas-adapter is a link, and the host is a file of its own"
                    .to_string()
            )
        );
    }

    /// A pin that cannot be read never makes the adapter ready: refused,
    /// with the reason and no pin values.
    #[test]
    fn an_unreadable_pin_refuses_the_adapter() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let (home, pin) = adapter_home("adapter-bad-pin", Some(bytes), &sum);
        let three: String = pin
            .lines()
            .filter(|l| !l.starts_with("commit="))
            .map(|l| format!("{l}\n"))
            .collect();
        for bad in [three.as_str(), "", "tag=v1\n"] {
            let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(adapter_row(
                home.path(),
                &vars(&[]),
                bad,
                None,
            )))
            .unwrap();
            let row = &all["plugins"][0];
            assert_eq!(row["state"], "refused", "{bad:?}");
            assert!(
                row["refusal"]
                    .as_str()
                    .unwrap()
                    .starts_with("this release's adapter pin cannot be read: "),
                "{row}"
            );
            for field in ["tag", "commit", "asset_sha256", "component_sha256"] {
                assert_eq!(row[field], serde_json::Value::Null, "{field}");
            }
        }
    }

    /// The shipped file is read as it stands: it parses, ships the one
    /// entry, and that entry covers the adapter this release pins. A file
    /// that does not parse fails this law, never a guessed value.
    #[test]
    fn the_shipped_default_entries_cover_the_adapter_this_release_pins() {
        let d = tehas_core::plugin::vetted::parse_defaults(RELEASE_DEFAULTS.as_bytes())
            .expect("the shipped default entries parse");
        assert_eq!(d.entries.len(), 1);
        let pin = AdapterPin::parse(RELEASE_PIN).expect("the pin parses");
        assert_eq!(d.entries[0].plugin, "github");
        assert_eq!(d.entries[0].entry.commit, pin.commit);
    }

    /// The name of the release's one default entry is the name of the row
    /// and of the listing: the row's name, the listing's `adapter` field
    /// and the line of the plain listing all take the plugin the entry
    /// names, not a word held in the code.
    #[test]
    fn the_adapter_row_names_the_release_default_entry() {
        let name = default_adapter().expect("the release names its default adapter");
        let home = TestDir::new("adapter-name-from-entries");
        let row = adapter_row(home.path(), &vars(&[]), RELEASE_PIN, None);
        assert_eq!(row.pin.name, name, "the row carries the entry's name");
        let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(row)).unwrap();
        assert_eq!(all["adapter"], name);
        assert_eq!(all["plugins"][0]["name"], name);
        let pin = AdapterPin::parse(RELEASE_PIN).expect("the pin parses");
        assert_eq!(
            text(&[adapter_row(home.path(), &vars(&[]), RELEASE_PIN, None)])[1],
            format!(
                "{name}\tadapter {}@{}\trefused: not installed: libexec has no tehas-adapter",
                pin.tag, pin.commit
            )
        );
    }

    /// A signed vetted list the host would have accepted: one row of
    /// `plugin` with its vetted entry at `commit`, under `serial`. The
    /// serial lookup reads the plugin and the commit and nothing else, so
    /// the entry's other words are the release's own.
    fn signed_list(serial: u64, plugin: &str, commit: &str) -> VettedList {
        use tehas_core::plugin::vetted::{Entry, Needs, Plugin, Word as ListWord};
        let shipped = tehas_core::plugin::vetted::parse_defaults(RELEASE_DEFAULTS.as_bytes())
            .expect("the shipped default entries parse")
            .entries
            .into_iter()
            .next()
            .expect("the release ships one entry")
            .entry;
        let entry = Entry {
            commit: commit.to_string(),
            ..shipped
        };
        VettedList {
            api: 1,
            about: None,
            serial,
            expires: "2027-12-31T00:00:00Z".to_string(),
            plugins: vec![Plugin {
                name: plugin.to_string(),
                about: None,
                repo: None,
                asks: Vec::new(),
                model: false,
                needs: Needs {
                    tehas: "2.1".to_string(),
                },
                state: ListWord::Vetted,
                vetted: Some(entry),
            }],
        }
    }

    /// The update stores the accepted list under `state/vetted/`; this is
    /// the reader that takes it out again: the stored bytes go through the
    /// same reader that let them in. No bytes, or bytes that no longer
    /// read, answer no list, never a guess.
    #[test]
    fn the_stored_list_is_read_back_or_there_is_no_list() {
        let home = TestDir::new("plugin-stored-list");
        assert!(
            stored_list(&home).unwrap().is_none(),
            "an empty home holds no list"
        );
        let at =
            tehas_core::home::Home::new(home.path()).state(tehas_core::home::State::VettedList);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        let commit = "f".repeat(40);
        let list = signed_list(9, "github", &commit);
        std::fs::write(&at, serde_json::to_vec(&list).unwrap()).unwrap();
        let read = stored_list(&home).unwrap().expect("the stored list reads");
        assert_eq!(read, list, "the stored list reads back whole");
        std::fs::write(&at, "no list at all").unwrap();
        assert!(
            stored_list(&home).is_err(),
            "bytes that do not read answer no list"
        );
    }

    /// Every reader gets its list from [`stored_list`]: the older file alone
    /// before the first new list, the new one after it, and what a newer
    /// older file blocks or drops once the host was back on 2.2. A new file
    /// that no longer reads is no list, never the older one.
    #[test]
    fn the_stored_list_is_read_out_of_both_files() {
        use tehas_core::home::{Home, State};
        let home = TestDir::new("plugin-stored-lists");
        let write = |file: State, bytes: &[u8]| {
            let at = Home::new(home.path()).state(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, bytes).unwrap();
        };
        let put = |file: State, list: &VettedList| write(file, &serde_json::to_vec(list).unwrap());
        let floor = || Stored::read(&home).unwrap().floor();
        assert_eq!(floor(), None);
        let commit = "f".repeat(40);
        let older = signed_list(9, "github", &"e".repeat(40));
        put(State::OlderVettedList, &older);
        assert_eq!(stored_list(&home).unwrap().as_ref(), Some(&older));
        let list = signed_list(9, "github", &commit);
        put(State::VettedList, &list);
        assert_eq!(stored_list(&home).unwrap().as_ref(), Some(&list));
        let mut back = signed_list(10, "github", &commit);
        back.plugins.clear();
        put(State::OlderVettedList, &back);
        let held = stored_list(&home).unwrap().expect("a list");
        assert!(vetted_entry(&held, "github", &commit).is_none());
        assert_eq!(floor(), Some(10));
        put(State::VettedList, &signed_list(10, "github", &commit));
        let held = stored_list(&home).unwrap().expect("a list");
        assert!(vetted_entry(&held, "github", &commit).is_some());
    }

    /// A stored file that is there and does not read, or does not parse, is
    /// no list, whatever the other one says. The older file here withdrew the
    /// plugin after the other vetted it: the other alone would vet it again.
    #[test]
    fn a_stored_file_that_does_not_read_is_no_list_and_not_an_absent_one() {
        use tehas_core::home::{Home, State};
        let commit = "f".repeat(40);
        let vetted = signed_list(5, "github", &commit);
        let mut withdrew = signed_list(6, "github", &commit);
        withdrew.plugins.clear();
        for lost in [State::OlderVettedList, State::VettedList] {
            let home = TestDir::new("plugin-stored-unread");
            let at = |file| Home::new(home.path()).state(file);
            std::fs::create_dir_all(at(lost).parent().unwrap()).unwrap();
            for (file, list) in [
                (State::VettedList, &vetted),
                (State::OlderVettedList, &withdrew),
            ] {
                std::fs::write(at(file), serde_json::to_vec(list).unwrap()).unwrap();
            }
            let held = stored_list(&home).unwrap().expect("a list");
            assert!(vetted_entry(&held, "github", &commit).is_none());
            let known = match lost {
                State::VettedList => 6,
                _ => 5,
            };
            for (what, spoil) in update::tests::SPOILS {
                spoil(&at(lost));
                let unread = stored_list(&home).expect_err(what);
                assert_eq!(unread.known, Some(known), "{what}");
                assert_eq!(unread.files.len(), 1, "{what}");
                assert_eq!(unread.files[0].0, at(lost), "{what}");
                assert!(list_for(&home, "a test").is_none(), "{what}");
            }
        }
    }

    /// The entry the approval question and the listing ask about: the
    /// list's entry of the plugin standing at the commit. Another commit,
    /// another plugin, or a withdrawn entry answers nothing, as no entry:
    /// the plugin then stands as one nothing has vetted.
    #[test]
    fn the_vetted_entry_answers_only_for_the_commit_it_stands_at() {
        let commit = "f".repeat(40);
        let list = signed_list(3, "github", &commit);
        assert!(
            vetted_entry(&list, "github", &commit).is_some(),
            "the standing entry at its commit answers"
        );
        assert!(
            vetted_entry(&list, "github", &"e".repeat(40)).is_none(),
            "another commit is no entry"
        );
        assert!(
            vetted_entry(&list, "obeya", &commit).is_none(),
            "another plugin is no entry"
        );
        let mut withdrawn = list.clone();
        withdrawn.plugins[0].vetted.as_mut().unwrap().state =
            tehas_core::plugin::vetted::Word::Revoked;
        assert!(
            vetted_entry(&withdrawn, "github", &commit).is_none(),
            "a withdrawn entry answers nothing"
        );
    }

    /// The serial a row shows: the accepted list's when it has an entry of
    /// the plugin at the commit, the release's default entry of the plugin
    /// and commit before that, and nothing when neither covers it. A file
    /// that does not parse covers nothing, and two matching default entries
    /// are refused, never the first of them.
    #[test]
    fn the_serial_shown_is_the_list_or_the_default_entry_or_none() {
        let pin = AdapterPin::parse(RELEASE_PIN).expect("the pin parses");
        assert_eq!(
            shown_serial(
                Some(&signed_list(7, "github", &pin.commit)),
                "",
                "github",
                &pin.commit
            ),
            Some(7),
            "the list's own serial, when its entry covers the commit"
        );
        assert_eq!(
            shown_serial(
                Some(&signed_list(7, "github", PIN)),
                RELEASE_DEFAULTS,
                "github",
                &pin.commit
            ),
            Some(1),
            "a list with no entry at the commit falls to the default entry"
        );
        assert_eq!(
            shown_serial(
                Some(&signed_list(0, "github", &pin.commit)),
                "",
                "github",
                &pin.commit
            ),
            None,
            "a list that carries no serial shows nothing"
        );
        assert_eq!(
            shown_serial(
                Some(&signed_list(7, "board", &pin.commit)),
                "",
                "github",
                &pin.commit
            ),
            None,
            "another plugin's list covers nothing"
        );
        assert_eq!(
            shown_serial(None, RELEASE_DEFAULTS, "github", &pin.commit),
            Some(1),
            "the defaults alone give the shipped serial"
        );
        assert_eq!(shown_serial(None, "", "github", &pin.commit), None);
        assert_eq!(
            shown_serial(None, "{ not json", "github", &pin.commit),
            None,
            "a file that does not parse covers nothing"
        );
        assert_eq!(
            shown_serial(None, RELEASE_DEFAULTS, "github", PIN),
            None,
            "a different commit shows no serial"
        );
        assert_eq!(
            shown_serial(None, RELEASE_DEFAULTS, "board", &pin.commit),
            None,
            "the adapter's entry covers no other plugin"
        );
        // The same plugin and commit twice in the file is refused the
        // file's way: the row shows neither, never the first of the two.
        let mut twice: serde_json::Value = serde_json::from_str(RELEASE_DEFAULTS).unwrap();
        let one = twice["entries"][0].clone();
        twice["entries"].as_array_mut().unwrap().push(one);
        assert_eq!(
            shown_serial(None, &twice.to_string(), "github", &pin.commit),
            None,
            "two matching default entries are refused, never first wins"
        );
    }

    /// The adapter's row shows the serial of the release's default entry,
    /// the accepted list's when its entry covers the pinned commit, and
    /// none for a commit neither covers.
    #[test]
    fn the_adapter_row_shows_the_release_default_serial() {
        let home = TestDir::new("adapter-default-serial");
        let row = adapter_row(home.path(), &vars(&[]), RELEASE_PIN, None);
        assert_eq!(row.vetted_serial, Some(1));
        let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(row)).unwrap();
        assert_eq!(all["plugins"][0]["vetted_serial"], 1);
        let pin = AdapterPin::parse(RELEASE_PIN).expect("the pin parses");
        let row = adapter_row(
            home.path(),
            &vars(&[]),
            RELEASE_PIN,
            Some(&signed_list(9, "github", &pin.commit)),
        );
        assert_eq!(
            row.vetted_serial,
            Some(9),
            "an accepted list that covers the commit gives its serial"
        );
        let row = adapter_row(
            home.path(),
            &vars(&[]),
            RELEASE_PIN,
            Some(&signed_list(9, "github", PIN)),
        );
        assert_eq!(
            row.vetted_serial,
            Some(1),
            "an accepted list that covers no commit falls to the default entry"
        );
        let (_, other) = adapter_home("adapter-other-serial", None, &"b".repeat(64));
        let row = adapter_row(home.path(), &vars(&[]), &other, None);
        assert_eq!(row.vetted_serial, None);
    }

    /// The adapter's row on the fake signed list, both arms of
    /// `shown_serial` at the row: the accepted list's own serial when its
    /// entry covers the pinned commit, and the release entry's
    /// `list_serial` when the list covers no commit, carries no serial,
    /// or there is no list at all.
    #[test]
    fn the_adapter_row_shows_the_accepted_serial_or_the_release_entry_one() {
        let home = TestDir::new("adapter-serial-arms");
        let pin = AdapterPin::parse(RELEASE_PIN).expect("the pin parses");
        let row = adapter_row(
            home.path(),
            &vars(&[]),
            RELEASE_PIN,
            Some(&signed_list(12, "github", &pin.commit)),
        );
        assert_eq!(
            row.vetted_serial,
            Some(12),
            "the accepted list's serial, when its entry covers the commit"
        );
        let row = adapter_row(
            home.path(),
            &vars(&[]),
            RELEASE_PIN,
            Some(&signed_list(12, "github", PIN)),
        );
        assert_eq!(
            row.vetted_serial,
            Some(1),
            "a list covering no commit falls to the release entry's serial"
        );
        let row = adapter_row(
            home.path(),
            &vars(&[]),
            RELEASE_PIN,
            Some(&signed_list(0, "github", &pin.commit)),
        );
        assert_eq!(
            row.vetted_serial,
            Some(1),
            "a list carrying no serial covers nothing and falls too"
        );
        let row = adapter_row(home.path(), &vars(&[]), RELEASE_PIN, None);
        assert_eq!(
            row.vetted_serial,
            Some(1),
            "no accepted list stands on the release entry alone"
        );
    }

    /// The pin of outcome five, from the listing's own bytes: the serial
    /// of the taken list is the adapter row's `vetted_serial` in
    /// `tehas plugin --json` — the serial of the stored signed list when
    /// its entry covers the pinned commit, and the release default
    /// entry's list serial until a signed list stands.
    #[test]
    fn the_listing_json_shows_the_taken_list_serial_on_the_adapter_row() {
        let home = TestDir::new("adapter-json-taken-serial");
        let pin = AdapterPin::parse(RELEASE_PIN).expect("the pin parses");
        // The release's own entry first: its file serial stands alone.
        let row = adapter_row(home.path(), &vars(&[]), RELEASE_PIN, None);
        let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(row)).unwrap();
        assert_eq!(
            all["plugins"][0]["vetted_serial"], 1,
            "the release default entry's list serial, before any signed list",
        );
        // The list the update stored under the state path is the taken
        // one: its serial is what the listing shows for the adapter.
        let taken = signed_list(12, "github", &pin.commit);
        let at =
            tehas_core::home::Home::new(home.path()).state(tehas_core::home::State::VettedList);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, serde_json::to_vec(&taken).unwrap()).unwrap();
        let stored = stored_list(&home).unwrap().expect("the stored list reads");
        let row = adapter_row(home.path(), &vars(&[]), RELEASE_PIN, Some(&stored));
        let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(row)).unwrap();
        assert_eq!(
            all["plugins"][0]["vetted_serial"], 12,
            "the serial of the taken list, as the listing shows it",
        );
    }

    /// The release's own pin is the source of the row: it parses, and the
    /// row's commit and asset digest are the pin's. The top level names the
    /// release's default with the selector unset, empty, or holding one of
    /// the words that name nothing (tehas-app/tehas-factory#5110).
    #[test]
    fn the_adapter_row_carries_the_releases_own_pin() {
        let pin = AdapterPin::parse(RELEASE_PIN).unwrap();
        for get in [
            vars(&[]),
            vars(&[("TEHAS_ADAPTER", "")]),
            vars(&[("TEHAS_ADAPTER", "off")]),
            vars(&[("TEHAS_ADAPTER", "0")]),
        ] {
            let home = TestDir::new("adapter-release-pin");
            let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(adapter_row(
                home.path(),
                &get,
                RELEASE_PIN,
                None,
            )))
            .unwrap();
            assert_eq!(all["adapter"], default_adapter().unwrap());
            let row = &all["plugins"][0];
            assert_eq!(row["commit"], pin.commit.as_str());
            assert_eq!(row["asset_sha256"], pin.asset.as_str());
            assert_eq!(row["component_sha256"], pin.component.as_str());
            assert_eq!(row["tag"], pin.tag.as_str());
            assert_eq!(row["package_sha256"], serde_json::Value::Null);
            assert_eq!(row["vetted_serial"], 1, "the release's entry covers it");
        }
    }

    /// A run whose setting names the host's installed adapter plugin goes
    /// to the plugin: the row serves the name (tehas-app/tehas-factory#3327).
    #[test]
    fn a_run_naming_the_installed_adapter_plugin_goes_to_the_plugin() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let (home, pin) = adapter_home("adapter-names-installed", Some(bytes), &sum);
        let name = default_adapter().expect("the release names its default adapter");
        let named = format!("plugin:{name}@{PIN}");
        let get = vars(&[("TEHAS_ADAPTER", &named)]);
        let row = adapter_row(home.path(), &get, &pin, None);
        assert_eq!(
            row.state.state,
            Word::Ready,
            "the row serves the named plugin: {:?}",
            row.state
        );
        assert_eq!(row.state.refusal, None);
    }

    /// A run whose setting names an adapter the host does not hold is
    /// refused with words naming the setting and what it accepts: another
    /// commit of the adapter plugin and another plugin's name. An unset
    /// run of the same home answers as its empty line does: naming
    /// changes no behaviour of an unset run
    /// (tehas-app/tehas-factory#3327).
    #[test]
    fn naming_an_adapter_that_is_not_installed_refuses_and_names_the_setting() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let other = "89abcdef0123456789abcdef0123456789abcdef";
        let (home, pin) = adapter_home("adapter-names-other", Some(bytes), &sum);
        let refusal = |value: &str| {
            let get = vars(&[("TEHAS_ADAPTER", value)]);
            let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(adapter_row(
                home.path(),
                &get,
                &pin,
                None,
            )))
            .unwrap();
            let row = &all["plugins"][0];
            assert_eq!(row["state"], "refused", "{row}");
            row["refusal"].as_str().unwrap().to_string()
        };
        let name = default_adapter().expect("the release names its default adapter");
        let accepted = format!("plugin:{name}@{PIN}");
        for value in [
            format!("plugin:{name}@{other}"),
            format!("plugin:stats@{PIN}"),
        ] {
            let why = refusal(&value);
            assert!(why.contains("TEHAS_ADAPTER"), "{why}");
            assert!(why.contains(&accepted), "names what is accepted: {why}");
        }
        // An unset run of the same home changes nothing: it answers as the
        // same home's empty line does, and both stay ready.
        let unset = adapter_dump(adapter_row(home.path(), &vars(&[]), &pin, None));
        let empty = adapter_dump(adapter_row(
            home.path(),
            &vars(&[("TEHAS_ADAPTER", "")]),
            &pin,
            None,
        ));
        assert_eq!(unset, empty);
        let all: serde_json::Value = serde_json::from_str(&unset).unwrap();
        assert_eq!(all["plugins"][0]["state"], "ready", "{unset}");
    }

    /// The built-in answer, byte for byte: an unset or empty selector is
    /// the row of today's release, every field in place, and choosing the
    /// release's default by its one name is the line taken out, the very
    /// same bytes (tehas-app/tehas-factory#3327, tehas-app/tehas-factory#5094).
    #[test]
    fn the_builtin_answer_of_an_unset_run_is_byte_identical_to_today() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let (home, pin) = adapter_home("adapter-builtin-bytes", Some(bytes), &sum);
        let want = "{\"api\":1,\"adapter\":\"github\",\"plugins\":[{\"name\":\"github\",\"kind\":\"adapter\",\"url\":null,\"commit\":\"0123456789abcdef0123456789abcdef01234567\",\"tag\":\"v1.0.0-rc.5\",\"asset_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"component_sha256\":\"ca58606aaa70d3a19ee787de5b8a93483818d28feb9ceb2af86f64deab0d24c1\",\"grants\":[],\"state\":\"ready\",\"refusal\":null,\"manifest_sha256\":null,\"package_sha256\":null,\"vetted_serial\":null,\"standing\":\"none\",\"standing_why\":\"the adapter this release pins, which the adapter host runs\",\"last_run\":null,\"tokens_today\":0}]}";
        // Choosing the default does what empty does: the one plugin name
        // of the default answers byte for byte as if the line were not
        // there.
        let chosen = default_adapter().expect("the release's default entries name their adapter");
        for get in [
            vars(&[]),
            vars(&[("TEHAS_ADAPTER", "")]),
            vars(&[("TEHAS_ADAPTER", chosen.as_str())]),
        ] {
            assert_eq!(
                adapter_dump(adapter_row(home.path(), &get, &pin, None)),
                want
            );
        }
        // A home short of the component: the refused row's answer too.
        let (bare, pin) = adapter_home("adapter-builtin-bytes-bare", None, &sum);
        let want_refused = "{\"api\":1,\"adapter\":\"github\",\"plugins\":[{\"name\":\"github\",\"kind\":\"adapter\",\"url\":null,\"commit\":\"0123456789abcdef0123456789abcdef01234567\",\"tag\":\"v1.0.0-rc.5\",\"asset_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"component_sha256\":\"ca58606aaa70d3a19ee787de5b8a93483818d28feb9ceb2af86f64deab0d24c1\",\"grants\":[],\"state\":\"refused\",\"refusal\":\"the component is missing: libexec has no adapter/adapter.wasm\",\"manifest_sha256\":null,\"package_sha256\":null,\"vetted_serial\":null,\"standing\":\"none\",\"standing_why\":\"the adapter this release pins, which the adapter host runs\",\"last_run\":null,\"tokens_today\":0}]}";
        assert_eq!(
            adapter_dump(adapter_row(bare.path(), &vars(&[]), &pin, None)),
            want_refused
        );
        // The branch is still the caller's own: with the program and the
        // socket directory named it is the adapter host, without it the
        // run reads GitHub directly.
        let with_sock =
            |name: &str| (name == features::ADAPTER_SOCK_VAR).then(|| "/run/x".to_string());
        assert!(features::adapter_host_in(&with_sock, Some(home.path())));
        assert!(!features::adapter_host_in(&|_| None, Some(home.path())));
    }

    /// Every plugin row is of the kind plugin and carries none of the
    /// adapter's pin fields.
    #[test]
    fn every_plugin_row_is_of_the_kind_plugin() {
        let get = vars(&[("TEHAS_PLUGINS", &floorplan())]);
        let instance = annexes_tests::world("plugin-list-kind");
        let meta = std::fs::metadata(&instance).unwrap();
        let mut all = rows(&get, &none, &never, &no_record);
        all.extend(delivered(&instance, Some(meta.uid()), Some(meta.gid())));
        let listed: serde_json::Value = serde_json::from_str(&json(&all).dump()).unwrap();
        let plugins = listed["plugins"].as_array().unwrap();
        assert_eq!(plugins.len(), 4);
        for p in plugins {
            assert_eq!(p["kind"], "plugin", "{p}");
            for field in ["tag", "asset_sha256", "component_sha256"] {
                assert!(p.get(field).is_none(), "{field} in {p}");
            }
        }
    }

    /// The list with the feature off, as `--json` prints it: the plugin off
    /// and the adapter ready, against `api/plugin.adapter.json`.
    #[test]
    fn the_list_with_the_feature_off_prints_the_adapter_sample() {
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let (home, pin) = adapter_home("adapter-sample", Some(bytes), &sum);
        let line =
            format!("{PIN} view product model:2000000 action:refresh hook:after:change.offered");
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", &line),
        ]);
        let why = features::needs("plugins", "this plugin", &get).unwrap_err();
        let mut all = listed(Some(&why), &get, &none, &never, &no_record, Vec::new());
        all.push(adapter_row(home.path(), &get, &pin, None));
        assert_eq!(json(&all), sample("adapter"));
    }

    #[test]
    fn the_releases_named_list_parses_and_one_that_does_not_blesses_nobody() {
        assert!(Blessing::from_list(include_str!("../../../api/plugins-blessed")).is_ok());
        assert_eq!(
            named(),
            blessed(include_str!("../../../api/plugins-blessed"))
        );
        assert!(blessed("1468331042\n").names("1468331042"));
        assert_eq!(blessed("1468331042\nnot an id\n"), Blessing::none());
        // A node id is no numeric repository id: the file blesses nobody.
        assert_eq!(blessed("R_kgDOH3xk7c\n"), Blessing::none());
    }

    const PIN: &str = "0123456789abcdef0123456789abcdef01234567";
    const URL: &str = "https://github.com/tehas-app/tehas-plugin-floorplan";

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> String {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name: &str| map.get(name).cloned().unwrap_or_default()
    }

    fn sample(name: &str) -> J {
        let file = format!(
            "{}/../../api/plugin.{name}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        J::parse(&std::fs::read_to_string(&file).unwrap()).unwrap()
    }

    fn floorplan() -> String {
        format!("floorplan={URL}@{PIN}")
    }

    /// The bytes of a component the tests install, and a pin of them.
    const COMPONENT: &[u8] = b"\0asm the component";

    fn test_pin() -> String {
        format!(
            "tag=v1.0.0-rc.5\ncommit={PIN}\nasset-sha256={}\ncomponent-sha256={}\n",
            "a".repeat(64),
            tehas_core::sum::sha256_hex(COMPONENT)
        )
    }

    /// The rows, and after them the adapter's as an install from a
    /// checkout lists it: refused, not installed.
    fn with_adapter(mut rows: Vec<Row>) -> Vec<Row> {
        let home = TestDir::new("adapter-checkout-row");
        rows.push(adapter_row(home.path(), &vars(&[]), &test_pin(), None));
        rows
    }

    fn none(_: &str) -> Option<State> {
        None
    }

    fn never(_: &str) -> (Option<Value>, u64) {
        (None, 0)
    }

    fn no_record(_: &str) -> Option<Enablement> {
        None
    }

    /// With the feature off the list reads nothing of the home: no state
    /// `tehas update` left, no enablement record and no runs, so it never
    /// calls the store. With the feature on it reads each.
    #[test]
    fn with_the_feature_off_the_list_reads_nothing_of_the_home() {
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGINS_OFF", "floorplan"),
        ]);
        let rows = listed(
            Some("off with the feature"),
            &get,
            &|_| panic!("the state was read"),
            &|_| panic!("the store was called"),
            &|_| panic!("an enablement record was read"),
            Vec::new(),
        );
        assert_eq!(rows.len(), 1);
        let read = std::cell::RefCell::new(Vec::new());
        let rows = listed(
            None,
            &get,
            &|_| {
                read.borrow_mut().push("state");
                None
            },
            &|_| {
                read.borrow_mut().push("runs");
                (None, 0)
            },
            &|_| {
                read.borrow_mut().push("enablement");
                None
            },
            Vec::new(),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(*read.borrow(), ["runs", "enablement", "state"]);
    }

    fn words_of(given: &[&str]) -> Result<Words, u8> {
        words(&given.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_words_are_a_list_or_a_review() {
        assert_eq!(words_of(&[]), Ok(Words::List { json: false }));
        assert_eq!(words_of(&[JSON]), Ok(Words::List { json: true }));
        assert_eq!(words_of(&["--json", "--json"]), Err(64));
        assert_eq!(
            words_of(&["review", "floorplan"]),
            Ok(Words::Review {
                name: "floorplan".into(),
                commit: None,
                json: false
            })
        );
        assert_eq!(
            words_of(&["review", "floorplan", PIN, "--json"]),
            Ok(Words::Review {
                name: "floorplan".into(),
                commit: Some(PIN.into()),
                json: true
            })
        );
        for tag in ["v1.2.0", "v1.2.0-rc.1"] {
            assert_eq!(
                words_of(&["review", "floorplan", tag]),
                Ok(Words::Review {
                    name: "floorplan".into(),
                    commit: Some(tag.into()),
                    json: false
                })
            );
        }
        for none in ["main", "v1.2", "1.2.0"] {
            assert_eq!(words_of(&["review", "floorplan", none]), Err(64), "{none}");
        }
        assert_eq!(words_of(&["review"]), Err(64));
        assert_eq!(words_of(&["review", "Floor"]), Err(64));
        assert_eq!(words_of(&["review", "floorplan", "0123abc"]), Err(64));
        assert_eq!(words_of(&["review", "floorplan", PIN, "x"]), Err(64));
        assert_eq!(words_of(&["run", "floorplan"]), Err(64));
    }

    /// A manifest the reader refuses is the command's 3, never 78: 78 is a
    /// setting's, and a plugin's bad manifest is not a broken host. Both the
    /// major refusal and a rule refusal reach it, with the counter-assertion
    /// of a manifest of the table exiting 0.
    #[test]
    fn a_refused_manifest_is_no_and_never_the_settings_code() {
        let dir = TestDir::new("plugin-check-exit");
        let at = dir.path().to_str().unwrap();
        std::fs::write(
            dir.join("tehas-plugin.json"),
            r#"{"plugin": 1, "spec": "1.0.0-r0", "name": "floorplan", "label": "Floorplan", "asks": []}"#,
        )
        .unwrap();
        let c = check::check(dir.path(), None).unwrap();
        assert_eq!(
            c.refusals(),
            ["tehas-plugin.json: plugin is 1: this tehas reads manifest version 2"]
        );
        assert_eq!(check_main(at, false, None), exit::NO);
        assert_ne!(check_main(at, false, None), exit::SETTINGS);
        // A rule of the table refused at the ask is the same code.
        std::fs::write(
            dir.join("tehas-plugin.json"),
            r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan", "asks": ["weather"]}"#,
        )
        .unwrap();
        assert_eq!(check_main(at, false, None), exit::NO);
        // And a manifest of the table is kept.
        std::fs::write(
            dir.join("tehas-plugin.json"),
            r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan", "asks": []}"#,
        )
        .unwrap();
        assert_eq!(check_main(at, false, None), exit::OK);
        // A folder with no manifest at all is refused too, not a crash.
        let bare = TestDir::new("plugin-check-bare");
        assert_eq!(
            check_main(bare.path().to_str().unwrap(), false, None),
            exit::NO
        );
    }

    #[test]
    fn the_check_words_take_one_folder() {
        assert_eq!(
            words_of(&["check", "plugin-dir"]),
            Ok(Words::Check {
                dir: "plugin-dir".into(),
                json: false
            })
        );
        assert_eq!(
            words_of(&["check", ".", "--json"]),
            Ok(Words::Check {
                dir: ".".into(),
                json: true
            })
        );
        assert_eq!(words_of(&["check"]), Err(64));
        assert_eq!(words_of(&["check", "a", "b"]), Err(64));
    }

    #[test]
    fn the_test_words_take_one_folder_and_a_filter() {
        let test = |dir: &str, filter: Option<&str>, json| {
            Ok(Words::Test {
                dir: dir.into(),
                filter: filter.map(str::to_string),
                json,
            })
        };
        assert_eq!(words_of(&["test", "p"]), test("p", None, false));
        assert_eq!(words_of(&["test", "p", JSON]), test("p", None, true));
        assert_eq!(
            words_of(&["test", "p", "--filter", "map", JSON]),
            test("p", Some("map"), true)
        );
        assert_eq!(
            words_of(&[JSON, "test", "p", "--filter", "map"]),
            test("p", Some("map"), true)
        );
        for bad in [
            &["test"][..],
            &["test", "p", "--filter"],
            &["test", "p", "--filter", ""],
            &["test", "p", "q"],
            &["test", "p", "--filter", "a", "b"],
        ] {
            assert_eq!(words_of(bad), Err(64), "{bad:?}");
        }
    }

    #[test]
    fn the_views_words_take_json_alone() {
        assert_eq!(words_of(&["views"]), Ok(Words::Views { json: false }));
        let json = Ok(Words::Views { json: true });
        assert_eq!(words_of(&["views", "--json"]), json);
        assert_eq!(words_of(&["views", "floorplan"]), Err(64));
        assert_eq!(words_of(&["views", "--menu"]), Err(64));
        assert_eq!(words_of(&["views", "--json", "--json"]), Err(64));
        assert!(USAGE.contains("tehas plugin views [--json] |"), "{USAGE}");
    }

    #[test]
    fn the_skills_words_take_one_chat_or_none() {
        assert_eq!(
            words_of(&["skills"]),
            Ok(Words::Skills {
                chat: None,
                json: false
            })
        );
        assert_eq!(
            words_of(&["skills", "--chat", "assistant", "--json"]),
            Ok(Words::Skills {
                chat: Some("assistant".into()),
                json: true
            })
        );
        // 2.1 drops the wizard's chat (tehas-app/tehas-factory#4886): asking
        // for it is a bad argument. Deprecated for removal in v3.0.
        assert_eq!(words_of(&["skills", "--chat", "wizard"]), Err(64));
        assert_eq!(
            words_of(&["skills", "--chat", "plugin"]),
            Ok(Words::Skills {
                chat: Some("plugin".into()),
                json: false
            })
        );
        // #4479: an annex's chat is named by the annex's name, so any name
        // of the grammar passes and the usage says `<chat>`, not a list.
        assert_eq!(
            words_of(&["skills", "--chat", "obeya"]),
            Ok(Words::Skills {
                chat: Some("obeya".into()),
                json: false
            })
        );
        assert_eq!(
            words_of(&["skills", "--chat", "bodyshop"]),
            Ok(Words::Skills {
                chat: Some("bodyshop".into()),
                json: false
            })
        );
        assert!(USAGE.contains("[--chat <chat>]"), "{USAGE}");
        assert_eq!(words_of(&["skills", "--chat", "Slack"]), Err(64));
        assert_eq!(words_of(&["skills", "--chat", "a_b"]), Err(64));
        assert_eq!(words_of(&["skills", "--chat", "annex"]), Err(64));
        assert_eq!(words_of(&["skills", "--chat"]), Err(64));
        assert_eq!(words_of(&["skills", "floorplan"]), Err(64));
    }

    #[test]
    fn no_plugin_is_the_empty_sample() {
        let rows = rows(&vars(&[]), &none, &never, &no_record);
        assert_eq!(text(&rows), ["no plugins: TEHAS_PLUGINS names none"]);
        assert_eq!(json(&with_adapter(rows)), sample("empty"));
    }

    #[test]
    fn a_plugin_granted_at_its_pin_is_unbuilt_with_its_grants() {
        let line =
            format!("{PIN} view product model:2000000 action:refresh hook:after:change.offered");
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", &line),
        ]);
        let rows = rows(&get, &none, &never, &no_record);
        assert_eq!(
            text(&rows),
            [format!("floorplan\t{URL}@{PIN}\tunbuilt\tgrants: view product model:2000000 action:refresh hook:after:change.offered\tlast run: none\ttokens today: 0")]
        );
        assert_eq!(json(&with_adapter(rows)), sample("sample"));
    }

    #[test]
    fn a_review_reads_the_commit_a_tag_names_and_nothing_without_an_answer() {
        use super::exec::fake::{fails, ok, Fake};
        let other = "f".repeat(40);
        let of = |at: &str, grants: &str| {
            let at = format!("floorplan={URL}@{at}");
            let get = vars(&[
                ("TEHAS_PLUGINS", &at),
                ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", grants),
            ]);
            plugin::pinned_of(&get, 4).unwrap().remove(0)
        };
        let home = TestDir::new("plugin-review-target");
        let mut x = Fake::new();
        let tag = |c: &str| ok(&format!("{c}\tHEAD\n{c}\trefs/tags/v1.2.0\n"));
        x.on("ls-remote", tag(&other));
        // The version set, granted at another commit: what runs is the pin.
        let t = target(&mut x, &home, &of("v1.2.0", PIN), None, 7).unwrap();
        assert_eq!((t.pin.commit.as_str(), &t.commit), (PIN, &other));
        assert_eq!((t.version.as_deref(), t.set), (Some("v1.2.0"), true));
        let kept = versions::read(&home, "floorplan");
        assert_eq!(kept.stands(URL, "v1.2.0", &other), Ok(None), "it is kept");
        // Nothing granted yet, and a version asked of a commit pin.
        let t = target(&mut x, &home, &of("v1.2.0", ""), None, 7).unwrap();
        assert_eq!(t.pin.commit, other);
        let t = target(&mut x, &home, &of(PIN, ""), Some("v1.2.0"), 7).unwrap();
        assert_eq!((t.pin.commit.as_str(), &t.commit), (PIN, &other));
        // A commit asks no tag.
        let mut quiet = Fake::new();
        let t = target(&mut quiet, &home, &of("v1.2.0", PIN), Some(PIN), 7).unwrap();
        assert_eq!((t.commit.as_str(), t.version, t.set), (PIN, None, false));
        let t = target(&mut quiet, &home, &of("v1.2.0", ""), Some(PIN), 7).unwrap();
        assert!(!t.set, "the setting names a tag, not this commit");
        assert!(
            target(&mut quiet, &home, &of(PIN, ""), None, 7)
                .unwrap()
                .set
        );
        assert!(!quiet.ran_any("ls-remote"));
        // An answer that cannot be kept is none: the folder is a file.
        let shut = TestDir::new("plugin-review-shut");
        std::fs::create_dir_all(prepare::root(&shut)).unwrap();
        std::fs::write(prepare::dir(&shut, "floorplan"), "").unwrap();
        let why = target(&mut x, &shut, &of("v1.2.0", PIN), None, 7).err();
        assert!(
            why.as_ref()
                .is_some_and(|w| w.contains("could not be written")),
            "{why:?}"
        );
        for (answer, says) in [
            (ok(&format!("{PIN}\tHEAD\n")), "has no tag v1.2.0"),
            (fails("no route"), tehas_core::broken_off::NOT_SHOWN),
        ] {
            let mut x = Fake::new();
            x.on("ls-remote", answer);
            let why = target(&mut x, &home, &of("v1.2.0", PIN), None, 7).err();
            assert!(why.as_ref().is_some_and(|w| w.contains(says)), "{why:?}");
        }
    }

    /// The one plugin's row when it is pinned at v1.2.0.
    fn version_rows(line: &str, state: &dyn Fn(&str) -> Option<State>, kept: &Record) -> Vec<Row> {
        let at = format!("floorplan={URL}@v1.2.0");
        let get = vars(&[
            ("TEHAS_PLUGINS", &at),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", line),
        ]);
        let mut rows = rows(&get, state, &never, &no_record);
        mark_versions(&mut rows, &|_| kept.clone());
        rows
    }

    #[test]
    fn a_version_is_shown_beside_its_commit_with_what_is_known_of_its_tag() {
        use tehas_core::plugin::version_pin::Tag;
        let ready = |_: &str| Some(State::new(Word::Ready, PIN));
        let shown = |kept: &Record| {
            let rows = version_rows(PIN, &ready, kept);
            (text(&rows).remove(0), json(&rows).dump())
        };
        let mut kept = Record::default();
        let (line, all) = shown(&kept);
        let start = format!("floorplan\t{URL}@v1.2.0 ({PIN})\tready; ");
        assert!(line.starts_with(&start), "{line}");
        assert!(
            line.contains(&format!("at the granted commit {PIN}; run tehas update")),
            "{line}"
        );
        assert!(all.contains(r#""version":"v1.2.0""#), "{all}");
        assert!(all.contains(&format!(r#""commit":"{PIN}""#)), "{all}");
        kept.keep(URL, "v1.2.0", &Tag::At(PIN.to_string()), 0);
        let (line, all) = shown(&kept);
        assert!(
            line.contains(&format!("({PIN})\tready\tgrants: ")),
            "{line}"
        );
        assert!(all.contains(r#""version_note":null"#), "{all}");
        let mut moved = kept.clone();
        moved.keep(URL, "v1.2.0", &Tag::At("f".repeat(40)), 7);
        let (line, _) = shown(&moved);
        assert!(line.contains("is at the commit ffff"), "{line}");
        kept.keep(URL, "v1.2.0", &Tag::Silent("no route".to_string()), 86_400);
        let (line, all) = shown(&kept);
        let since = "has not been checked since 1970-01-02";
        assert!(line.contains(since) && all.contains(since), "{line} {all}");
    }

    #[test]
    fn a_version_nobody_granted_is_listed_with_no_commit_and_its_cure() {
        let rows = version_rows("", &none, &Record::default());
        let line = text(&rows).remove(0);
        let start = format!("floorplan\t{URL}@v1.2.0\trefused: ");
        assert!(line.starts_with(&start), "{line}");
        assert!(line.contains("run tehas plugin review floorplan"), "{line}");
        let all = json(&rows).dump();
        assert!(all.contains(r#""commit":null"#), "{all}");
        assert!(all.contains(r#""state":"refused""#), "{all}");
    }

    #[test]
    fn the_state_update_left_for_the_pin_is_shown() {
        let line =
            format!("{PIN} view product model:2000000 action:refresh hook:after:change.offered");
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", &line),
        ]);
        let ready = |_: &str| {
            let mut s = State::new(Word::Ready, PIN);
            s.manifest_sha256 = Some("c".repeat(64));
            Some(s)
        };
        let ran = |_: &str| {
            let last = serde_json::json!({"kind": "refresh", "trigger": "timer", "start": 1763700000, "end": 1763700600, "result": "done", "tokens": 120000});
            (Some(last), 120000)
        };
        // The list the host accepted covers this row with an external
        // entry: the row reads ready and says external, as the sample
        // beside it does.
        let mut list = signed_list(3, "floorplan", PIN);
        flag_external(&mut list);
        let mut external = rows(&get, &ready, &ran, &no_record);
        mark_external(&mut external, Some(&list));
        assert_eq!(json(&with_adapter(external)), sample("ready"));
        assert!(text(&rows(&get, &ready, &ran, &no_record))[0]
            .ends_with("\tlast run: refresh timer, done\ttokens today: 120000"));
        let refused = |_: &str| Some(State::refused(PIN, "view is asked and not granted"));
        assert_eq!(
            text(&rows(&get, &refused, &never, &no_record))[0],
            format!("floorplan\t{URL}@{PIN}\trefused: view is asked and not granted\tgrants: view product model:2000000 action:refresh hook:after:change.offered\tlast run: none\ttokens today: 0")
        );
        let old = |_: &str| Some(State::new(Word::Ready, &"f".repeat(40)));
        assert_eq!(
            rows(&get, &old, &never, &no_record)[0].state.state,
            Word::Unbuilt
        );
    }

    #[test]
    fn grants_for_another_commit_refuse_the_plugin() {
        let other = format!("{} view", "f".repeat(40));
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", &other),
        ]);
        let ready = |_: &str| Some(State::new(Word::Ready, PIN));
        let rows = rows(&get, &ready, &never, &no_record);
        assert_eq!(rows[0].state.state, Word::Refused);
        assert!(rows[0].grants.is_empty());
        assert_eq!(
            text(&rows),
            [format!(
                "floorplan\t{URL}@{PIN}\trefused: the grants are for another commit\tgrants: none\tlast run: none\ttokens today: 0"
            )]
        );
        assert_eq!(json(&with_adapter(rows)), sample("refused"));
    }

    /// `rows` leaves the digest and the serial null: no source yet. The
    /// printer shows both once a later step fills the row.
    #[test]
    fn the_json_shows_a_package_digest_and_a_vetted_serial() {
        let r = Row {
            pin: Pin {
                name: "floorplan".into(),
                url: URL.into(),
                commit: PIN.into(),
            },
            grants: vec!["view".into()],
            state: State::new(Word::Ready, PIN),
            last: None,
            tokens_today: 0,
            package_sha256: Some("a".repeat(64)),
            vetted_serial: Some(7),
            external: false,
            off: None,
            annex: None,
            standing_why: Some(Refusal::of(ON_ITS_OWN)),
            version: None,
            kind: Kind::Plugin,
        };
        let want = format!(
            r#"{{"api":1,"adapter":"github","plugins":[{{"name":"floorplan","kind":"plugin","url":"{URL}","commit":"{PIN}","grants":["view"],"state":"ready","refusal":null,"manifest_sha256":null,"package_sha256":"{}","vetted_serial":7,"standing":"none","standing_why":"{ON_ITS_OWN}","last_run":null,"tokens_today":0}}]}}"#,
            "a".repeat(64)
        );
        assert_eq!(json(std::slice::from_ref(&r)), J::parse(&want).unwrap());
    }

    /// A row whose standing vetted entry flags a package built outside
    /// tehas says `external` beside the name; an ordinary row says what
    /// it always said.
    #[test]
    fn the_listing_says_external_beside_an_external_plugin() {
        let row = |external: bool| Row {
            pin: Pin {
                name: "floorplan".into(),
                url: URL.into(),
                commit: PIN.into(),
            },
            grants: vec!["view".into()],
            state: State::new(Word::Ready, PIN),
            last: None,
            tokens_today: 0,
            package_sha256: None,
            vetted_serial: Some(7),
            external,
            off: None,
            annex: None,
            standing_why: Some(Refusal::of(ON_ITS_OWN)),
            version: None,
            kind: Kind::Plugin,
        };
        let lines = text(std::slice::from_ref(&row(true)));
        assert!(lines[0].starts_with("floorplan external\t"), "{lines:?}");
        let lines = text(std::slice::from_ref(&row(false)));
        assert!(lines[0].starts_with("floorplan\t"), "{lines:?}");
    }

    /// The entry of `list`'s plugin flags a package built outside tehas,
    /// unblessed as such an entry is: the same lookup the listing uses.
    fn flag_external(list: &mut VettedList) {
        let e = list.plugins[0].vetted.as_mut().unwrap();
        e.blessed = false;
        e.external = Some(tehas_core::plugin::vetted::External {
            wasm: std::collections::BTreeMap::from([(
                "floorplan.wasm".to_string(),
                tehas_core::plugin::vetted::ExternalWasm {
                    sha256: "e".repeat(64),
                },
            )]),
            source: format!("acme/tehas-plugin-floorplan@{}", e.commit),
        });
    }

    /// `--json` prints `external` beside `vetted_serial`, of the same
    /// answer the listing gives beside the name: true where the accepted
    /// list's standing entry carries the external flag, and no field at
    /// all where the entry lacks it and where no entry covers the row.
    #[test]
    fn the_json_prints_external_beside_the_vetted_serial() {
        let get = vars(&[("TEHAS_PLUGINS", &floorplan())]);
        let dumped =
            |rows: &[Row]| serde_json::from_str::<serde_json::Value>(&json(rows).dump()).unwrap();
        // The accepted entry flags a package built outside tehas.
        let mut list = signed_list(4, "floorplan", PIN);
        flag_external(&mut list);
        let mut marked = rows(&get, &none, &never, &no_record);
        mark_external(&mut marked, Some(&list));
        assert_eq!(
            dumped(&marked)["plugins"][0]["external"],
            serde_json::json!(true)
        );
        assert!(
            json(&marked)
                .dump()
                .contains("\"vetted_serial\":null,\"external\":true"),
            "beside vetted_serial: {}",
            json(&marked).dump()
        );
        assert!(
            text(&marked)[0].starts_with("floorplan external\t"),
            "{:?}",
            text(&marked)
        );
        // A standing entry without the flag: no field, and the name plain.
        let mut plain = rows(&get, &none, &never, &no_record);
        mark_external(&mut plain, Some(&signed_list(4, "floorplan", PIN)));
        assert_eq!(dumped(&plain)["plugins"][0].get("external"), None);
        assert!(
            text(&plain)[0].starts_with("floorplan\t"),
            "{:?}",
            text(&plain)
        );
        // Another plugin's list, and no list at all, cover nothing.
        let mut plain = rows(&get, &none, &never, &no_record);
        mark_external(&mut plain, Some(&signed_list(4, "board", PIN)));
        assert_eq!(dumped(&plain)["plugins"][0].get("external"), None);
        mark_external(&mut plain, None);
        assert_eq!(dumped(&plain)["plugins"][0].get("external"), None);
        assert!(
            text(&plain)[0].starts_with("floorplan\t"),
            "{:?}",
            text(&plain)
        );
    }

    /// The adapter's row is covered like any plugin: an accepted standing
    /// entry of the adapter's plugin at the pinned commit that flags an
    /// external package makes its `external` true, and one without the
    /// flag leaves it out.
    #[test]
    fn the_adapter_row_is_external_under_an_accepted_external_entry() {
        let home = TestDir::new("adapter-external-row");
        let pin = AdapterPin::parse(RELEASE_PIN).expect("the pin parses");
        let adapter = default_adapter().expect("the release's default entries name their adapter");
        let mut list = signed_list(9, &adapter, &pin.commit);
        flag_external(&mut list);
        let row = adapter_row(home.path(), &vars(&[]), RELEASE_PIN, Some(&list));
        assert!(row.external, "the accepted entry flags the pinned commit");
        let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(row)).unwrap();
        assert_eq!(all["plugins"][0]["external"], serde_json::json!(true));
        let row = adapter_row(
            home.path(),
            &vars(&[]),
            RELEASE_PIN,
            Some(&signed_list(9, &adapter, &pin.commit)),
        );
        assert!(!row.external, "an entry without the flag covers nothing");
        let all = serde_json::from_str::<serde_json::Value>(&adapter_dump(row)).unwrap();
        assert_eq!(all["plugins"][0].get("external"), None);
    }

    /// The adapter's row, ready, refused, under an accepted list or with a
    /// pin that cannot be read, has no field the schema of 2.2 does not
    /// know: api/plugin.schema.json of the tag v2.2.1, kept beside
    /// tehas-core's tests. Only an external adapter's row has one.
    #[test]
    fn the_adapter_row_has_no_field_the_schema_of_2_2_does_not_know() {
        let old: serde_json::Value = serde_json::from_str(include_str!(
            "../../core/src/plugin/schema/plugin.schema.2.2.json"
        ))
        .unwrap();
        let known = &old["properties"]["plugins"]["items"]["properties"];
        let bytes = b"\0asm the component";
        let sum = tehas_core::sum::sha256_hex(bytes);
        let (home, pin) = adapter_home("adapter-fields-2-2", Some(bytes), &sum);
        let (bare, _) = adapter_home("adapter-fields-2-2-bare", None, &sum);
        let commit = AdapterPin::parse(&pin).expect("the pin parses").commit;
        let list = signed_list(9, &default_adapter().unwrap(), &commit);
        let get = vars(&[]);
        for (what, row) in [
            ("ready", adapter_row(home.path(), &get, &pin, None)),
            ("listed", adapter_row(home.path(), &get, &pin, Some(&list))),
            ("refused", adapter_row(bare.path(), &get, &pin, None)),
            ("no pin", adapter_row(home.path(), &get, "", None)),
        ] {
            let all: serde_json::Value = serde_json::from_str(&adapter_dump(row)).unwrap();
            let row = all["plugins"][0].as_object().unwrap();
            let unknown: Vec<_> = row.keys().filter(|k| known.get(k).is_none()).collect();
            assert!(
                unknown.is_empty(),
                "{what}: 2.2 does not know {unknown:?}. A released industry (2.1.0, 2.2.0) \
                 refuses the adapter's row for one unknown field"
            );
        }
    }

    #[test]
    fn a_plugin_with_no_grants_line_grants_nothing() {
        let rows = rows(
            &vars(&[("TEHAS_PLUGINS", &floorplan())]),
            &none,
            &never,
            &no_record,
        );
        assert_eq!(rows[0].state.state, Word::Unbuilt);
        assert!(rows[0].grants.is_empty());
    }

    /// A plugin named on `TEHAS_PLUGINS_OFF` keeps its state.json, but the
    /// listing reads it as off with the reason its enablement record keeps:
    /// the host serves nothing of it. A name not on the list reads as its
    /// state, unchanged.
    #[test]
    fn a_plugin_named_off_is_listed_off_with_the_reason_its_record_keeps() {
        let ready = |_: &str| {
            let mut s = State::new(Word::Ready, PIN);
            s.manifest_sha256 = Some("c".repeat(64));
            Some(s)
        };
        let kept = |_: &str| Some(Enablement::off("the operator held it back"));
        let want = |state: &str, refusal: &str| {
            let refusal = if refusal.is_empty() {
                "null".to_string()
            } else {
                format!("\"{refusal}\"")
            };
            format!(
                r#"{{"api":1,"adapter":"github","plugins":[{{"name":"floorplan","kind":"plugin","url":"{URL}","commit":"{PIN}","grants":[],"state":"{state}","refusal":{refusal},"manifest_sha256":"{}","package_sha256":null,"vetted_serial":null,"standing":"none","standing_why":"{ON_ITS_OWN}","last_run":null,"tokens_today":0}}]}}"#,
                "c".repeat(64)
            )
        };
        let named = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGINS_OFF", "floorplan"),
        ]);
        let listed = rows(&named, &ready, &never, &kept);
        assert_eq!(
            text(&listed),
            [format!("floorplan\t{URL}@{PIN}\toff: the operator held it back\tgrants: none\tlast run: none\ttokens today: 0")]
        );
        assert_eq!(
            json(&listed),
            J::parse(&want("off", "the operator held it back")).unwrap()
        );
        let refused = |_: &str| {
            let mut s = State::refused(PIN, "the manifest is refused");
            s.manifest_sha256 = Some("c".repeat(64));
            Some(s)
        };
        let both = rows(&named, &refused, &never, &kept);
        assert_eq!(
            text(&both),
            [format!("floorplan\t{URL}@{PIN}\toff: the operator held it back (refused: the manifest is refused)\tgrants: none\tlast run: none\ttokens today: 0")]
        );
        assert_eq!(json(&both).dump(), want("off", "the operator held it back"));
        // Not named on the off list: the same state and record read ready.
        let not_named = rows(
            &vars(&[("TEHAS_PLUGINS", &floorplan())]),
            &ready,
            &never,
            &kept,
        );
        assert_eq!(
            text(&not_named),
            [format!(
                "floorplan\t{URL}@{PIN}\tready\tgrants: none\tlast run: none\ttokens today: 0"
            )]
        );
        assert_eq!(json(&not_named), J::parse(&want("ready", "")).unwrap());
    }

    /// A plugin named on the setting with no record keeps the shape of the
    /// ready sample and reads off with the words of the setting: the
    /// listing's `--json` against `api/plugin.off.json`.
    #[test]
    fn a_plugin_named_off_prints_the_off_sample() {
        let line =
            format!("{PIN} view product model:2000000 action:refresh hook:after:change.offered");
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", &line),
            ("TEHAS_PLUGINS_OFF", "floorplan"),
        ]);
        let ready = |_: &str| {
            let mut s = State::new(Word::Ready, PIN);
            s.manifest_sha256 = Some("c".repeat(64));
            Some(s)
        };
        let ran = |_: &str| {
            let last = serde_json::json!({"kind": "refresh", "trigger": "timer", "start": 1763700000, "end": 1763700600, "result": "done", "tokens": 120000});
            (Some(last), 120000)
        };
        assert_eq!(
            json(&with_adapter(rows(&get, &ready, &ran, &no_record))),
            sample("off")
        );
    }

    /// The name decides, and the record only keeps the reason: no record
    /// falls back to the setting's own words, and a record that keeps no
    /// reason says so.
    #[test]
    fn the_off_reason_falls_back_to_the_setting_and_to_a_missing_reason() {
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGINS_OFF", "floorplan"),
        ]);
        let lines =
            |kept: &dyn Fn(&str) -> Option<Enablement>| text(&rows(&get, &none, &never, kept));
        assert!(
            lines(&no_record)[0].contains("\toff: named in TEHAS_PLUGINS_OFF\t"),
            "{:?}",
            lines(&no_record)
        );
        let bare = |_: &str| {
            Some(Enablement {
                enabled: false,
                why: None,
            })
        };
        assert!(
            lines(&bare)[0].contains("\toff: no reason was kept\t"),
            "{:?}",
            lines(&bare)
        );
        // A record of on names the setting and says the update has not
        // applied it yet: the host still serves the plugin until it does.
        let on = |_: &str| Some(Enablement::on());
        assert!(
            lines(&on)[0]
                .contains("\toff: named in TEHAS_PLUGINS_OFF, not applied until tehas update\t"),
            "{:?}",
            lines(&on)
        );
    }

    /// A plugin named on the setting whose record still reads as enabled
    /// lists the setting's words with the pending note, in text and in the
    /// json refusal.
    #[test]
    fn a_plugin_named_off_whose_record_reads_enabled_says_not_applied_yet() {
        let get = vars(&[
            ("TEHAS_PLUGINS", &floorplan()),
            ("TEHAS_PLUGINS_OFF", "floorplan"),
        ]);
        let on = |_: &str| Some(Enablement::on());
        let rows = rows(&get, &none, &never, &on);
        assert!(
            text(&rows)[0]
                .contains("\toff: named in TEHAS_PLUGINS_OFF, not applied until tehas update\t"),
            "{:?}",
            text(&rows)
        );
        let row = json(&rows).get("plugins").items()[0].clone();
        assert_eq!(row.get("state").as_str(), Some("off"));
        assert_eq!(
            row.get("refusal").as_str(),
            Some("named in TEHAS_PLUGINS_OFF, not applied until tehas update")
        );
    }

    /// The reason of a refusal can hold a text of the plugin: the list shows
    /// its codes and keeps its own columns, and `--json` gives the text.
    #[test]
    fn a_reason_that_hides_a_character_is_listed_by_its_code() {
        let get = vars(&[("TEHAS_PLUGIN", "on"), ("TEHAS_PLUGINS", &floorplan())]);
        let why = "reach: a\u{1b}[2K\u{202e}\tb";
        let list = rows(
            &get,
            &|_| Some(State::refused(PIN, why)),
            &never,
            &no_record,
        );
        let line = &text(&list)[0];
        assert!(
            line.contains("\trefused: reach: a\\u{1b}[2K\\u{202e}\\tb\t"),
            "{line}"
        );
        let j: Value = serde_json::from_str(&json(&list).dump()).unwrap();
        assert_eq!(j["plugins"][0]["refusal"], why);
    }
}
