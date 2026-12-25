//! The plugins' part of `tehas update`: with the feature on, each plugin of
//! TEHAS_PLUGINS fetched and checked, its repository pruned to the pin's commit, and what is left of a
//! plugin taken out of the settings removed
//! (docs/specs/2026-11-21-plugins.md, guarantees 4 and 9). A plugin that is
//! refused is skipped, never the update; the caller exits 1 at the end.
//! A view not made at the pin goes, with the head its last refresh began at,
//! so the next tick refreshes the plugin at the pin.
//! Then the menu: each plugin ready with `menu` or the bare v1 word
//! `view` granted is listed in live/plugins.json with each view it is
//! granted, v1's `view` as a view that opens in the dock. A `view:<id>`
//! granted without `menu` is served but not listed. With the feature off
//! it runs nothing, and only takes the file away.
//! Then the signed vetted list of our own plugins: each signing repository
//! the release's `api/plugins-signers` names is asked for `plugins-v2.json`
//! and its bundle from its newest release, the candidate is staged beside
//! the stored one, and it takes its place only when it parses, `check`
//! answers for it against the allowed identities, and its serial is not
//! below the stored one, nor below that of the `plugins.json` a host before
//! 2.3 stored, which stays as it is. A candidate that fails one of these is discarded
//! and said, and the last known good stays; a list that cannot be fetched
//! is no news and nothing of the update is held by it. This release has no
//! signature check: the `check` its console gives answers for no list, so
//! none is accepted yet.

use super::exec::{Cmd, Exec};
use super::prepare::{self, prepare_view, Shown};
use super::{runs, take, versions};
use std::fs;
use std::path::Path;
use tehas_core::file::{write_atomic, Temp};
use tehas_core::home::{Home, Live, State as HomeState};
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::state::{State, Word};
use tehas_core::plugin::vetted::{
    self,
    pair::{LIST_FILE, OLDER_LIST_FILE},
};
use tehas_core::plugin::{self, is_name, needs, Cap, Pin, Pinned};
use tehas_core::settings::rules::switch;

/// What the step said, and whether a plugin was refused.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub lines: Vec<String>,
    pub refused: bool,
    /// Each plugin that this step built, and how it came out.
    pub came: Vec<Came>,
    /// What stands between a ready plugin and its being served, each with
    /// why: its enablement, the menu or the gate's restart.
    pub unapplied: Vec<String>,
}

/// How a plugin came out of the step: ready, or refused with why.
#[derive(Debug, PartialEq, Eq)]
pub struct Came {
    pub name: String,
    pub commit: String,
    pub refusal: Option<String>,
}

impl Said {
    /// A failure that leaves the host on what it had, said and kept.
    fn unapplied(&mut self, why: String) {
        self.lines.push(why.clone());
        self.unapplied.push(why);
    }
}

/// A plugin as `needs::resolve` reads it: the needs of its manifest at the
/// pin, when the pin is fetched, and what its grants give.
fn weighed(
    x: &mut dyn Exec,
    home: &Path,
    get: &dyn Fn(&str) -> String,
    pin: &Pin,
    state: needs::State,
) -> needs::Plugin {
    let grants = plugin::grants(&get(&plugin::grants_setting(&pin.name)))
        .ok()
        .filter(|g| g.commit == pin.commit);
    let caps = grants.map(|g| g.caps).unwrap_or_default();
    let needs = prepare::read(x, home, &pin.name, &pin.commit)
        .ok()
        .and_then(|r| r.manifest)
        .map(|m| m.v1.needs)
        .unwrap_or_default();
    needs::Plugin {
        name: pin.name.clone(),
        state,
        needs,
        granted: caps
            .iter()
            .filter_map(|c| match c {
                Cap::Needs(n) => Some(n.clone()),
                _ => None,
            })
            .collect(),
        offers: caps
            .iter()
            .filter_map(|c| match c {
                Cap::Skill(id) => Some(id.clone()),
                _ => None,
            })
            .collect(),
    }
}

/// The second weighing of needs, after the build loop: each built plugin as
/// its build came out, and each plugin the host keeps off weighed from the
/// enablement record, with the state the record gives. Left out of this
/// weighing, an off plugin read as missing from the settings and its
/// dependant was refused with "needs `x`, which is not in TEHAS_PLUGINS";
/// the plugin is in TEHAS_PLUGINS and turned off, and `resolve` names it by
/// that state: "needs `x`, which is off".
fn second_weighing<'a>(
    x: &mut dyn Exec,
    home: &Path,
    get: &dyn Fn(&str) -> String,
    built_states: &[(&Pin, State, Option<Shown>, Vec<Cap>)],
    kept_off: impl Iterator<Item = &'a Pin>,
    barred: &dyn Fn(&str) -> bool,
) -> Vec<needs::Plugin> {
    let mut weighing: Vec<needs::Plugin> = built_states
        .iter()
        .map(|(pin, s, _, _)| {
            let state = if s.state == Word::Ready {
                needs::State::Ready
            } else {
                needs::State::Refused
            };
            if barred(&pin.name) {
                return unread(&pin.name, state);
            }
            weighed(x, home, get, pin, state)
        })
        .collect();
    weighing.extend(kept_off.map(|pin| weighed(x, home, get, pin, needs::State::Off)));
    weighing
}

/// A plugin of the settings that nothing is read of, as the needs weigh it.
fn unread(name: &str, state: needs::State) -> needs::Plugin {
    needs::Plugin {
        name: name.to_string(),
        state,
        needs: Vec::new(),
        granted: Vec::new(),
        offers: Vec::new(),
    }
}

/// The versions that nobody has granted yet, as the needs weigh them: in
/// the settings, and never ready.
fn unpinned<'a>(
    pinned: &'a [Pinned],
    is_off: &'a dyn Fn(&str) -> bool,
) -> impl Iterator<Item = needs::Plugin> + 'a {
    let none = pinned.iter().filter(|p| p.pin.is_none());
    none.map(|p| {
        let state = if is_off(&p.entry.name) {
            needs::State::Off
        } else {
            needs::State::Refused
        };
        unread(&p.entry.name, state)
    })
}

/// The gate reads its settings once, at start. `try-restart` restarts it
/// only when it runs, so a changed setting applies and nothing starts it.
pub const GATE: &str = "tehas-plugin-gate.service";

/// With the feature on, the step also reads industry's vouched set from
/// the instance folder `instance` (2.2, "The embedded standing"), and the
/// annex folders industry pushes beside it, `annexes/<annex>/`: each
/// vouched plugin's standing is said, embedded or none with the reason,
/// and a refused file or folder is a finding with its reason. None of it
/// refuses a plugin of TEHAS_PLUGINS, so the update's exit is unchanged;
/// each of those is installed on its own and stands none. With the
/// feature off nothing of it is read.
pub fn step(
    x: &mut dyn Exec,
    home: &Path,
    instance: &Path,
    get: &dyn Fn(&str) -> String,
    fetch: &crate::ListFetch,
    check: &crate::ListCheck,
) -> Said {
    let mut said = Said::default();
    if !tehas_core::features::on_in("plugins", get) {
        menued(home, &[], &mut said);
        return said;
    }
    plugins(x, home, get, &mut said);
    let (uid, gid) = (crate::account::uid(), crate::account::gid());
    let (blessing, finding) = super::vouched::held(instance, &super::named(), uid);
    said.lines.extend(finding);
    said.lines
        .extend(super::annexes::read(instance, &blessing, uid, gid).lines);
    vetted(home, fetch, check, &mut said);
    if let Err(why) = regate(x) {
        said.unapplied(format!("plugins: {why}"));
    }
    said
}

/// The gate restarted, where it runs, so that it reads the settings again.
pub fn regate(x: &mut dyn Exec) -> Result<(), String> {
    let args = ["--user", "try-restart", GATE];
    let d = x.run(&Cmd::new(
        "systemctl",
        args.iter().map(|a| a.to_string()).collect(),
    ));
    if d.ok {
        return Ok(());
    }
    Err(format!("systemctl could not restart {GATE}: {}", d.err))
}

/// `live/plugins.json` as it is read back: its entries, each kept as it was.
#[derive(Default, serde::Deserialize)]
struct Menu {
    plugins: Vec<serde_json::Value>,
}

impl Menu {
    /// The menu of `home`, empty when it is not there or does not read.
    fn read(home: &Path) -> Menu {
        let text = fs::read(Home::new(home).live(Live::Plugins)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }
}

/// Whether this host still serves the plugin `name`, whatever the settings
/// say: its enablement record reads as on, or the menu names it.
pub fn serves(home: &Path, name: &str) -> bool {
    prepare::read_enablement(home, name).is_some_and(|e| e.enabled)
        || Menu::read(home).plugins.iter().any(|p| p["name"] == name)
}

/// The menu without the plugin `name`. One that does not read is taken away:
/// the next update writes it again.
pub fn unlisted(home: &Path, name: &str) -> Result<(), String> {
    let menu = Menu::read(home).plugins;
    let left: Vec<_> = menu.into_iter().filter(|p| p["name"] != name).collect();
    let mut said = Said::default();
    menued(home, &left, &mut said);
    said.lines.pop().map_or(Ok(()), Err)
}

/// The list's bundle, as the signing repository's release carries it.
const VETTED_BUNDLE_FILE: &str = "plugins-v2.json.sig";

/// The release's `api/plugins-signers`, read at build time beside the
/// other api release files: who may sign the list, and which repository of
/// theirs releases it.
const RELEASE_SIGNERS: &str = include_str!("../../../../api/plugins-signers");

/// The step's part of 4.1: fetch each signing repository's newest release
/// assets, stage the candidate, and let it replace the stored list only
/// when it parses, `check` answers for it, and its serial is not below the
/// stored one. The first candidate that passes is accepted and the rest of
/// the signers are not asked. A candidate that fails is discarded: the
/// last known good stays in force, the step says which check refused it,
/// and nothing of the update is held by it: a host off the network, or a
/// site under attack, cannot stop a factory.
///
/// When a stored file is there and does not read, the lowest serial to take
/// is not known, so nothing is asked and the way out is said.
fn vetted(home: &Path, fetch: &crate::ListFetch, check: &crate::ListCheck, said: &mut Said) {
    let stored = match super::Stored::read(home) {
        Ok(stored) => stored,
        Err(unread) => {
            said.lines.extend(unread.lines());
            return;
        }
    };
    let allowed = match vetted::parse_signers(RELEASE_SIGNERS.as_bytes()) {
        Ok(a) if !a.is_empty() => a,
        Ok(_) => {
            said.lines.push(
                "plugins: the release names no signer, so no vetted list is asked".to_string(),
            );
            return;
        }
        Err(why) => {
            said.lines.push(format!(
                "plugins: the release's signer file is refused, so no vetted list is asked: {why}"
            ));
            return;
        }
    };
    let at = Home::new(home);
    let (list_at, bundle_at) = (
        at.state(HomeState::VettedList),
        at.state(HomeState::VettedBundle),
    );
    let (staged_list, staged_bundle) = (
        at.state(HomeState::VettedListStaging),
        at.state(HomeState::VettedBundleStaging),
    );
    let floor = stored.floor();
    // The accepted list's own bytes are kept beside its serial: one serial
    // signs one list, so at the accepted serial a candidate must carry
    // the accepted list's bytes again, or one serial has signed two
    // lists (the equal serial floor of 4.1, as the core's accept rule
    // holds it; the accepted bytes again may verify, as that rule lets
    // the same list stand again). The older file of the same release has
    // the same serial and other bytes, so it is not asked here.
    for signer in &allowed {
        let named = |why: String| {
            format!(
                "plugins: the vetted list of {} is refused: {why}",
                signer.repository
            )
        };
        let list = fetch(&signer.repository, LIST_FILE);
        // A release with the older file alone is no outage, and is said.
        // The older file itself is not taken.
        if list == Err(crate::NoAsset::NotThere)
            && fetch(&signer.repository, OLDER_LIST_FILE).is_ok()
        {
            said.lines.push(format!(
                "plugins: the newest release of {} has {OLDER_LIST_FILE} and no {LIST_FILE}: the host keeps the list it has",
                signer.repository
            ));
        }
        let (list, bundle) = match list
            .and_then(|l| fetch(&signer.repository, VETTED_BUNDLE_FILE).map(|b| (l, b)))
        {
            Ok(pair) => pair,
            // Nothing came: the host keeps what it has and says nothing,
            // as 4.1 keeps a host on its last accepted list through any
            // outage of the list's site.
            Err(_) => continue,
        };
        // Fetched to a staging file first, as 4.1 asks: a run that dies
        // before the rename leaves the old list in force.
        if let Err(why) = stage(&staged_list, &staged_bundle, &list, &bundle) {
            said.lines
                .push(named(format!("the candidate was not staged: {why}")));
            continue;
        }
        let discard = |said: &mut Said, why: String| {
            for path in [&staged_list, &staged_bundle] {
                let _ = fs::remove_file(path);
            }
            said.lines.push(named(why));
        };
        let parsed = match vetted::parse(&list) {
            Ok(l) => l,
            Err(why) => {
                discard(said, why);
                continue;
            }
        };
        if let Err(why) = check(&list, &bundle, &allowed) {
            discard(said, why);
            continue;
        }
        if let Some(floor) = floor.filter(|f| parsed.serial < *f) {
            discard(
                said,
                format!("its serial {} is below the accepted {floor}", parsed.serial),
            );
            continue;
        }
        if let Some((kept, bytes)) = &stored.list {
            let kept = kept.serial;
            if parsed.serial == kept && *bytes != list {
                discard(
                    said,
                    format!("its serial {kept} equals the accepted {kept} but its bytes differ"),
                );
                continue;
            }
        }
        // The bundle first, the list last: the list's own bytes stand for
        // the accepted pair, so a run that dies between the two renames
        // leaves the old list and bundle, not half a new pair.
        match fs::rename(&staged_bundle, &bundle_at)
            .and_then(|()| fs::rename(&staged_list, &list_at))
        {
            Ok(()) => said.lines.push(format!(
                "plugins: the vetted list is accepted at serial {}",
                parsed.serial
            )),
            Err(why) => said.lines.push(format!(
                "plugins: the vetted list of {} was fetched and verified but not stored: {why}",
                signer.repository
            )),
        }
        return;
    }
}

/// The candidate into the staging paths, whole, under the accepted one.
fn stage(list: &Path, bundle: &Path, list_bytes: &[u8], bundle_bytes: &[u8]) -> Result<(), String> {
    let dir = list
        .parent()
        .ok_or_else(|| "the staging path carries no directory".to_string())?;
    fs::create_dir_all(dir)
        .and_then(|()| write_atomic(list, list_bytes, 0o644, &Temp::Predictable))
        .and_then(|()| write_atomic(bundle, bundle_bytes, 0o644, &Temp::Predictable))
        .map_err(|e| format!("{e}"))
}

fn plugins(x: &mut dyn Exec, home: &Path, get: &dyn Fn(&str) -> String, said: &mut Said) {
    let domain = get("TEHAS_DOMAIN");
    let one_level = switch(&get("TEHAS_EDGE_ONE_LEVEL")) == Some(true);
    let pinned = plugin::pinned_of(get, super::allowed(get)).unwrap_or_default();
    let pins: Vec<&Pin> = pinned.iter().filter_map(|p| p.pin.as_ref()).collect();
    // The host's record of the two lists: a plugin named on
    // TEHAS_PLUGINS_OFF keeps its files and its state, is not built here,
    // and its enablement says off, which is what the gate holds it by.
    // The step says each off plugin with the reason its record keeps,
    // before the built lines, so a person reading the update sees that
    // nothing of it is served. Its off line is no refusal.
    let off = plugin::off_list(&get("TEHAS_PLUGINS_OFF")).unwrap_or_default();
    let is_off = |name: &str| off.iter().any(|n| n == name);
    for name in pinned.iter().map(|p| &p.entry.name) {
        let want = if is_off(name) {
            Enablement::off("named in TEHAS_PLUGINS_OFF")
        } else {
            Enablement::on()
        };
        if prepare::read_enablement(home, name).as_ref() != Some(&want) {
            if let Err(e) = prepare::write_enablement(home, name, &want) {
                said.unapplied(format!("plugin {name}: enablement.json: {e}"));
            }
        }
        if is_off(name) {
            let reason = super::off_reason(prepare::read_enablement(home, name));
            said.lines.push(format!("plugin {name}: off: {reason}"));
        }
    }
    // A version that no grants line names a commit for: nothing of it runs,
    // and its folder stays.
    for p in pinned.iter().filter(|p| p.pin.is_none()) {
        if !is_off(&p.entry.name) {
            said.refused = true;
            said.lines.push(format!(
                "plugin {0}: refused and left off: {1}",
                p.entry.name,
                p.not_granted()
            ));
        }
    }
    let on = pinned.iter().filter(|p| !is_off(&p.entry.name));
    let settled = versions::settle(x, home, on, tehas_core::time::now());
    // Of a version its tag refuses nothing is read, its needs included.
    let barred = |name: &str| settled.iter().any(|v| v.name == name && v.tag.is_err());
    // Dependencies first, by the needs of each manifest a fetch already
    // brought; then the needs weighed again on what the builds came to. A
    // plugin the host keeps off weighs as off, from the record, in both
    // weightings, so a plugin that needs it says so instead of running on
    // a disabled dependency.
    let mut first: Vec<needs::Plugin> = pins
        .iter()
        .map(|&p| {
            if barred(&p.name) {
                return unread(&p.name, needs::State::Refused);
            }
            weighed(
                x,
                home,
                get,
                p,
                if is_off(&p.name) {
                    needs::State::Off
                } else {
                    needs::State::Ready
                },
            )
        })
        .collect();
    first.extend(unpinned(&pinned, &is_off));
    let mut states = Vec::new();
    for (name, _) in needs::resolve(&first) {
        let Some(&pin) = pins.iter().find(|p| p.name == name) else {
            continue;
        };
        if is_off(&pin.name) {
            if let Err(e) = take::clear(home, &pin.name) {
                said.lines.push(format!(
                    "plugin {}: what a take left could not be removed: {e}",
                    pin.name
                ));
            }
            continue;
        }
        let grants = plugin::grants(&get(&plugin::grants_setting(&pin.name))).ok();
        let was = prepare::read_state(home, &pin.name).map(|s| s.commit);
        let version = settled.iter().find(|v| v.name == pin.name);
        let made = prepare_view(x, home, pin, grants.as_ref(), version);
        let notes = made.says.iter();
        said.lines
            .extend(notes.map(|n| format!("plugin {}: {n}", pin.name)));
        match runs::forget_view(home, &pin.name, was.as_deref(), &pin.commit) {
            Ok(true) => said.lines.push(format!(
                "plugin {}: its view was made at another commit and is removed until a refresh at the pin",
                pin.name
            )),
            Ok(false) => {}
            Err(e) => said
                .lines
                .push(format!("plugin {}: its old view: {e}", pin.name)),
        }
        if let Err(why) = prepare::prune(x, home, pin) {
            said.lines.push(format!("plugin {}: {why}", pin.name));
        }
        let caps = grants.map(|g| g.caps).unwrap_or_default();
        states.push((pin, made.state, made.view, caps));
    }
    let mut built = second_weighing(
        x,
        home,
        get,
        &states,
        pins.iter().copied().filter(|p| is_off(&p.name)),
        &barred,
    );
    built.extend(unpinned(&pinned, &is_off));
    let whys = needs::resolve(&built);
    let mut menu = Vec::new();
    for (pin, mut s, shown, caps) in states {
        let why = whys
            .iter()
            .find(|(n, _)| *n == pin.name)
            .and_then(|(_, w)| w.clone());
        if let (Word::Ready, Some(why)) = (s.state, why) {
            s.state = Word::Refused;
            s.refusal = Some(why);
            if let Err(e) = prepare::write_state(home, &pin.name, &s) {
                said.lines
                    .push(format!("plugin {}: state.json: {e}", pin.name));
            }
        }
        // A view docks only for a plugin still ready once its needs are
        // weighed.
        if let (Word::Ready, Some(shown), false) = (s.state, shown, domain.is_empty()) {
            let base = plugin::view_url(&pin.name, &domain, one_level);
            if let Some(entry) = listed(&pin.name, &shown, &caps, &base) {
                menu.push(entry);
            }
        }
        said.came.push(Came {
            name: pin.name.clone(),
            commit: pin.commit.clone(),
            refusal: (s.state != Word::Ready).then(|| {
                let why = s.refusal.clone();
                why.unwrap_or_else(|| "no reason was kept".to_string())
            }),
        });
        let line = match (s.state, &s.refusal) {
            (Word::Ready, _) => format!("plugin {}: {}", pin.name, s.told()),
            (_, why) => {
                said.refused = true;
                format!(
                    "plugin {}: refused and left off: {}",
                    pin.name,
                    why.as_deref().unwrap_or("no reason was kept")
                )
            }
        };
        said.lines.push(line);
    }
    menued(home, &menu, said);
    let Ok(dirs) = fs::read_dir(prepare::root(home)) else {
        return;
    };
    let mut gone: Vec<String> = dirs
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_name(n) && !pinned.iter().any(|p| &p.entry.name == n))
        .collect();
    gone.sort();
    for name in gone {
        said.lines.push(match prepare::remove(home, &name) {
            Ok(()) => format!("plugin {name}: removed, as TEHAS_PLUGINS no longer names it"),
            Err(why) => {
                said.refused = true;
                format!("plugin {name}: not in TEHAS_PLUGINS and not all removed: {why}")
            }
        });
    }
}

/// The menu's entry of a ready plugin: its name and label, and each view
/// granted, v1's `view` as the view `view` at its folder `/`. A plugin is
/// considered only when granted `menu` or the bare v1 word `view`; the
/// bare word brings v1's view only, in place of a panel, and a
/// `view:<id>` is listed only when `menu` is granted, so no entry comes
/// of a plugin with neither, `menu` included, when no view is granted.
fn listed(name: &str, shown: &Shown, caps: &[Cap], base: &str) -> Option<serde_json::Value> {
    use tehas_core::plugin::manifest::Open;
    if !(caps.contains(&Cap::Menu) || caps.contains(&Cap::View)) {
        return None;
    }
    let menu = caps.contains(&Cap::Menu);
    let mut views = Vec::new();
    if let (Some(label), true) = (&shown.panel, caps.contains(&Cap::View)) {
        views.push(serde_json::json!({"id": "view", "label": label, "url": base, "open": "dock"}));
    }
    for v in &shown.views {
        if menu && caps.contains(&Cap::ViewOf(v.id.clone())) {
            let open = match v.open {
                Open::Dock => "dock",
                // A menu opens a view in the dock or a new tab only, so a
                // full view reaches the menu as a page: the view itself
                // decides how it covers the page once open.
                Open::Page | Open::Full => "page",
            };
            // The 2.2 view keeps no label and no folder: its id names its
            // /out folder (plugins.md:141), and the menu names it by that
            // until the menu contract gives it a label of its own.
            let url = format!("{}/{}", base.trim_end_matches('/'), v.id);
            views.push(serde_json::json!({"id": v.id, "label": v.id, "url": url, "open": open}));
        }
    }
    (!views.is_empty())
        .then(|| serde_json::json!({"name": name, "label": shown.label, "views": views}))
}

/// `live/plugins.json`: each ready plugin granted `menu` or the bare v1
/// word `view`, with the views the menu lists, or no file when there are
/// none.
/// Written whole through a new file and a rename, so the front pages
/// never read half of it.
fn menued(home: &Path, menu: &[serde_json::Value], said: &mut Said) {
    let file = Home::new(home).live(Live::Plugins);
    let written = if menu.is_empty() {
        match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        let text = format!("{}\n", serde_json::json!({"api": 1, "plugins": menu}));
        let new = file.with_file_name(format!("{}.new", Live::Plugins.name()));
        fs::create_dir_all(Home::new(home).live_dir())
            .and_then(|()| fs::write(&new, text))
            .and_then(|()| {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&new, fs::Permissions::from_mode(0o644))
            })
            .and_then(|()| fs::rename(&new, &file))
    };
    if let Err(e) = written {
        said.unapplied(format!("plugins: live/plugins.json was not written: {e}"));
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::exec::fake::{fails, ok, Fake};
    use super::super::prepare::tests::{commit_files, good, manifest, C, URL};
    use super::*;
    use crate::NoAsset;
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt;
    use tehas_core::plugin::vetted::AllowedIdentity;
    use tehas_core::testdir::TestDir;
    use tehas_core::testing::SYSTEMCTL_BIN;

    fn vars(pairs: &[(&str, String)]) -> impl Fn(&str) -> String {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        move |name: &str| map.get(name).cloned().unwrap_or_default()
    }

    fn on(more: &[(&str, String)]) -> impl Fn(&str) -> String {
        let mut all = vec![
            ("TEHAS_PLUGIN", "on".to_string()),
            (tehas_core::features::TEST_VAR, "plugins".to_string()),
        ];
        all.extend(more.iter().cloned());
        vars(&all)
    }

    /// The step as a law that does not care about the vetted list runs it:
    /// nothing is fetched and nothing verifies, so the stored list, if the
    /// home has one, stays as it is.
    fn step(x: &mut dyn Exec, home: &Path, instance: &Path, get: &dyn Fn(&str) -> String) -> Said {
        super::step(
            x,
            home,
            instance,
            get,
            &|_, _| Err(NoAsset::Failed("nothing is fetched".to_string())),
            &|_, _, _| Err("nothing verifies".to_string()),
        )
    }

    /// The signer repository the release's own file names.
    const SIGNER_REPO: &str = "tehas-app/tehas-plugins";

    /// A list of `serial` the reader holds: one plugin with one vetted
    /// commit. The hashes are made as the test runs, so no fixture here
    /// carries a long hexadecimal word of its own.
    fn list_json(serial: u64) -> String {
        let commit = "c".repeat(40);
        let hash = "a".repeat(64);
        serde_json::json!({
            "api": 1, "about": null, "serial": serial,
            "expires": "2030-01-01T00:00:00Z",
            "plugins": [{
                "name": "floorplan", "about": null, "repo": null,
                "asks": [], "model": false, "needs": {"tehas": "2.1"},
                "state": "vetted",
                "vetted": {
                    "repo": "tehas-app/tehas-plugin-floorplan",
                    "commit": commit, "version": "1.0.0",
                    "dist_sha256": hash, "manifest_sha256": hash,
                    "routes_sha256": null, "vendor": {}, "wasm": {},
                    "origins": null, "grants": [],
                    "policy": format!("{}@2.0.0", concat!("tehas", ":plugin")),
                    "tests": "passed", "blessed": false, "state": "vetted",
                    "at": "2026-12-01T00:00:00Z", "by": "vet.yml", "refusal": null
                }
            }]
        })
        .to_string()
    }

    /// The two assets of the newest release of the signer repository,
    /// answered from memory: another repository, or another file, answers
    /// nothing.
    fn fetcher(list: &[u8], bundle: &[u8]) -> impl Fn(&str, &str) -> Result<Vec<u8>, NoAsset> {
        let (list, bundle) = (list.to_vec(), bundle.to_vec());
        move |repo, name| {
            if repo != SIGNER_REPO {
                return Err(NoAsset::Failed("no such repository".to_string()));
            }
            match name {
                "plugins-v2.json" => Ok(list.to_vec()),
                "plugins-v2.json.sig" => Ok(bundle.to_vec()),
                _ => Err(NoAsset::NotThere),
            }
        }
    }

    /// The answer of a verifier that keeps everything it is handed.
    fn verifies(_: &[u8], _: &[u8], _: &[AllowedIdentity]) -> Result<(), String> {
        Ok(())
    }

    /// The bytes of the list the home holds, if it holds one.
    fn held_list(home: &Path) -> Option<Vec<u8>> {
        fs::read(Home::new(home).state(HomeState::VettedList)).ok()
    }

    /// The signer file this release ships reads as the one signer it
    /// names: the producer of the list, by its numeric repository id, with
    /// the two triggers that may sign.
    #[test]
    fn the_release_names_one_signer_that_reads() {
        let allowed = vetted::parse_signers(super::RELEASE_SIGNERS.as_bytes())
            .expect("the release's signer file reads");
        assert_eq!(allowed.len(), 1);
        assert_eq!(allowed[0].repository, SIGNER_REPO);
        assert_eq!(allowed[0].repository_id, "1468331042");
        assert!(allowed[0].triggers.contains(&vetted::Trigger::Push));
    }

    /// A fresh list that verifies takes the stored one's place: the bytes
    /// and bundle the host keeps are the candidate's, whole.
    #[test]
    fn a_fresh_verified_list_replaces_the_stored_one() {
        let home = TestDir::new("plugin-update-vetted-fresh");
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let first = list_json(3);
        let got = super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(first.as_bytes(), b"bundle one"),
            &verifies,
        );
        assert_eq!(held_list(&home).as_deref(), Some(first.as_bytes()));
        assert!(
            got.lines
                .iter()
                .any(|l| l == "plugins: the vetted list is accepted at serial 3"),
            "{:?}",
            got.lines
        );
        assert!(!got.refused);
        // A run with a higher serial replaces it again, list and bundle.
        let second = list_json(4);
        let got = super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(second.as_bytes(), b"bundle two"),
            &verifies,
        );
        assert_eq!(held_list(&home).as_deref(), Some(second.as_bytes()));
        assert!(
            got.lines
                .iter()
                .any(|l| l == "plugins: the vetted list is accepted at serial 4"),
            "{:?}",
            got.lines
        );
        assert_eq!(
            fs::read(Home::new(home.path()).state(HomeState::VettedBundle)).unwrap(),
            b"bundle two"
        );
        assert!(!Home::new(home.path())
            .state(HomeState::VettedListStaging)
            .exists());
    }

    /// A candidate whose signature check refuses it changes nothing: the
    /// old list stays, the staging is gone, and the step says why.
    #[test]
    fn a_bad_signature_keeps_the_old_list_and_says_why() {
        let home = TestDir::new("plugin-update-vetted-bad");
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let old = list_json(5);
        super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(old.as_bytes(), b"bundle old"),
            &verifies,
        );
        let fresh = list_json(6);
        let refuses = |_l: &[u8], _b: &[u8], _a: &[AllowedIdentity]| -> Result<(), String> {
            Err("the signature does not verify".to_string())
        };
        let got = super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(fresh.as_bytes(), b"bundle new"),
            &refuses,
        );
        assert_eq!(held_list(&home).as_deref(), Some(old.as_bytes()));
        assert!(
            got.lines.iter().any(|l| {
                l.starts_with("plugins: the vetted list of ")
                    && l.ends_with("is refused: the signature does not verify")
            }),
            "{:?}",
            got.lines
        );
        assert!(!Home::new(home.path())
            .state(HomeState::VettedListStaging)
            .exists());
        assert!(!Home::new(home.path())
            .state(HomeState::VettedBundleStaging)
            .exists());
        assert!(!got.refused);
    }

    /// A list that cannot be fetched is no news: the last known good
    /// stays, nothing of the update is held, and the step says nothing of
    /// it. A host off the network stays on what it has.
    #[test]
    fn an_absent_list_keeps_the_last_known_good() {
        let home = TestDir::new("plugin-update-vetted-absent");
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let old = list_json(2);
        super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(old.as_bytes(), b"bundle"),
            &verifies,
        );
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let missing = |_r: &str, _n: &str| -> Result<Vec<u8>, NoAsset> {
            Err(NoAsset::Failed("the site did not answer".to_string()))
        };
        let got = super::step(&mut x, &home, &home, &on(&[]), &missing, &verifies);
        assert_eq!(held_list(&home).as_deref(), Some(old.as_bytes()));
        assert!(
            !got.lines.iter().any(|l| l.contains("vetted list")),
            "{:?}",
            got.lines
        );
        assert!(!got.refused);
    }

    /// A list whose serial is below the accepted one is a rollback: a
    /// revocation travels in a newer list, never in an older one, so it is
    /// discarded with both serials named and the accepted list stays.
    #[test]
    fn a_list_below_the_accepted_serial_is_discarded() {
        let home = TestDir::new("plugin-update-vetted-lower");
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let good = list_json(7);
        super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(good.as_bytes(), b"bundle"),
            &verifies,
        );
        let older = list_json(5);
        let got = super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(older.as_bytes(), b"bundle old"),
            &verifies,
        );
        assert_eq!(held_list(&home).as_deref(), Some(good.as_bytes()));
        assert!(
            got.lines
                .iter()
                .any(|l| l.contains("its serial 5 is below the accepted 7")),
            "{:?}",
            got.lines
        );
        assert!(!Home::new(home.path())
            .state(HomeState::VettedListStaging)
            .exists());
    }

    /// One serial signs one list: at the accepted serial a candidate
    /// whose bytes differ from the accepted list's is the double signing
    /// the core's floor refuses (the same shape as the core's equal
    /// serial refusal of the accept rule), so the update's own floor
    /// refuses it too: discarded with both serials named, the staged
    /// pair removed, and the accepted pair stays in force.
    #[test]
    fn a_list_at_the_accepted_serial_with_other_bytes_is_discarded() {
        let home = TestDir::new("plugin-update-vetted-equal");
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let good = list_json(7);
        super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(good.as_bytes(), b"bundle"),
            &verifies,
        );
        // The same serial signed over other bytes: another list under the
        // very serial the host already accepted.
        let twin = good.replace(&"a".repeat(64), &"b".repeat(64));
        assert_ne!(twin, good);
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let got = super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(twin.as_bytes(), b"bundle twin"),
            &verifies,
        );
        assert_eq!(held_list(&home).as_deref(), Some(good.as_bytes()));
        assert!(
            got.lines
                .iter()
                .any(|l| l.contains("its serial 7 equals the accepted 7 but its bytes differ")),
            "{:?}",
            got.lines
        );
        assert!(!Home::new(home.path())
            .state(HomeState::VettedListStaging)
            .exists());
    }

    /// The accepted list may be fetched again: at the accepted serial the
    /// candidate that carries the accepted list's own bytes is that list,
    /// so it verifies and is stored as any fresh candidate is, and no
    /// floor speaks against it.
    #[test]
    fn the_accepted_list_at_the_accepted_serial_verifies_again() {
        let home = TestDir::new("plugin-update-vetted-equal-same");
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let good = list_json(7);
        super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(good.as_bytes(), b"bundle"),
            &verifies,
        );
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let got = super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(good.as_bytes(), b"bundle"),
            &verifies,
        );
        assert_eq!(held_list(&home).as_deref(), Some(good.as_bytes()));
        assert!(
            !got.lines.iter().any(|l| l.contains("vetted list of")
                && (l.contains("refused") || l.contains("below") || l.contains("bytes differ"))),
            "{:?}",
            got.lines
        );
        assert!(!got.refused);
    }

    /// What a host before 2.3 left in the home: its list and its bundle.
    fn from_older(home: &Path, list: &str) {
        let at = Home::new(home).state(HomeState::OlderVettedList);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(&at, list).unwrap();
        fs::write(at.with_file_name("plugins.json.sig"), "older bundle").unwrap();
    }

    /// The step over `home` with `list` as the new file of the release.
    fn offered(home: &Path, list: &str) -> Said {
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let fetch = fetcher(list.as_bytes(), b"bundle");
        super::step(&mut x, home, home, &on(&[]), &fetch, &verifies)
    }

    /// The upgrade from 2.2: the list that host accepted is the floor of the
    /// first new one. Below it is refused. At its serial the new file of
    /// that release has other bytes, and is accepted. The older files stay
    /// as they were, for a host that goes back.
    #[test]
    fn the_older_list_is_the_floor_of_the_first_new_one_and_stays() {
        let home = TestDir::new("plugin-update-vetted-upgrade");
        let older = list_json(7);
        from_older(&home, &older);
        let got = offered(&home, &list_json(6));
        assert_eq!(held_list(&home), None);
        assert!(
            got.lines
                .iter()
                .any(|l| l.contains("its serial 6 is below the accepted 7")),
            "{:?}",
            got.lines
        );
        let new = list_json(7).replace(&"a".repeat(64), &"b".repeat(64));
        let got = offered(&home, &new);
        assert!(
            got.lines
                .iter()
                .any(|l| l == "plugins: the vetted list is accepted at serial 7"),
            "{:?}",
            got.lines
        );
        assert_eq!(held_list(&home).as_deref(), Some(new.as_bytes()));
        let at = Home::new(home.path()).state(HomeState::OlderVettedList);
        assert_eq!(fs::read_to_string(&at).unwrap(), older);
        assert_eq!(
            fs::read_to_string(at.with_file_name("plugins.json.sig")).unwrap(),
            "older bundle"
        );
    }

    /// A host back from 2.2 with a newer list from there: the floor is the
    /// higher of its two serials, though it has a new list already.
    #[test]
    fn the_floor_is_the_higher_of_the_two_stored_serials() {
        let home = TestDir::new("plugin-update-vetted-forward");
        let kept = list_json(5);
        offered(&home, &kept);
        from_older(&home, &list_json(8));
        for low in [5, 7] {
            let got = offered(&home, &list_json(low));
            let why = format!("its serial {low} is below the accepted 8");
            assert!(
                got.lines.iter().any(|l| l.contains(&why)),
                "{:?}",
                got.lines
            );
            assert_eq!(held_list(&home).as_deref(), Some(kept.as_bytes()));
        }
        offered(&home, &list_json(8));
        assert_eq!(held_list(&home), Some(list_json(8).into_bytes()));
    }

    /// The older file is never taken in place of the new one. A release that
    /// has it alone is said; after any other failure the site is not asked
    /// again and nothing is said.
    #[test]
    fn a_release_with_the_older_file_alone_is_said_and_not_taken() {
        let home = TestDir::new("plugin-update-vetted-older-alone");
        for (miss, asks) in [
            (NoAsset::NotThere, 2),
            (NoAsset::Failed("timed out".to_string()), 1),
        ] {
            let asked = std::rc::Rc::new(std::cell::Cell::new(0));
            let (count, answer) = (asked.clone(), miss.clone());
            let fetch = move |_: &str, name: &str| match name {
                "plugins.json" | "plugins-v2.json" => {
                    count.set(count.get() + 1);
                    match name {
                        "plugins.json" => Ok(list_json(3).into_bytes()),
                        _ => Err(answer.clone()),
                    }
                }
                _ => Err(NoAsset::NotThere),
            };
            let mut x = Fake::new();
            x.on(SYSTEMCTL_BIN, ok(""));
            let got = super::step(&mut x, &home, &home, &on(&[]), &fetch, &verifies);
            assert_eq!(asked.get(), asks, "{miss:?}");
            let said = got
                .lines
                .iter()
                .any(|l| l.contains("has plugins.json and no plugins-v2.json"));
            assert_eq!(said, miss == NoAsset::NotThere, "{:?}", got.lines);
            assert!(!got.refused);
            assert_eq!(held_list(&home), None);
        }
    }

    /// What a law does to the file at a path.
    type Spoil = fn(&Path);

    /// The ways a stored file is there and gives no list, each made at its
    /// path whatever stood there.
    pub(in super::super) const SPOILS: [(&str, Spoil); 4] = [
        ("damaged", |at| {
            cleared(at);
            fs::write(at, "{ not a list").unwrap();
        }),
        ("empty", |at| {
            cleared(at);
            fs::write(at, "").unwrap();
        }),
        ("not a file", |at| {
            cleared(at);
            fs::create_dir(at).unwrap();
        }),
        ("a link to nothing", |at| {
            cleared(at);
            std::os::unix::fs::symlink("nowhere", at).unwrap();
        }),
    ];

    /// The way out a person takes: the file, whatever it is, is away.
    fn cleared(at: &Path) {
        match fs::symlink_metadata(at) {
            Ok(m) if m.is_dir() => fs::remove_dir(at).unwrap(),
            Ok(_) => fs::remove_file(at).unwrap(),
            Err(_) => {}
        }
    }

    fn says(said: &Said, words: &str) -> bool {
        said.lines.iter().any(|l| l.contains(words))
    }

    /// The whole road of a stored file that does not read. A new list, even
    /// one above every serial, is not asked for, and the lines name the file
    /// and the way out. The person moves it away. The serial of the other
    /// file holds as before, and the next signed list from there on is
    /// taken.
    #[test]
    fn a_stored_file_that_does_not_read_keeps_new_lists_out_until_a_person_acts() {
        for (lost, other) in [
            (HomeState::OlderVettedList, HomeState::VettedList),
            (HomeState::VettedList, HomeState::OlderVettedList),
        ] {
            for (what, spoil) in SPOILS {
                let home = TestDir::new("plugin-update-vetted-unread");
                let at = |file| Home::new(home.path()).state(file);
                fs::create_dir_all(at(lost).parent().unwrap()).unwrap();
                fs::write(at(other), list_json(5)).unwrap();
                spoil(&at(lost));
                let mut x = Fake::new();
                x.on(SYSTEMCTL_BIN, ok(""));
                let asked = |_: &str, _: &str| -> Result<Vec<u8>, NoAsset> {
                    panic!("a list was asked for")
                };
                let got = super::step(&mut x, &home, &home, &on(&[]), &asked, &verifies);
                let file = format!("plugins: {} does not read: ", at(lost).display());
                assert!(says(&got, &file), "{what}: {:?}", got.lines);
                assert!(says(&got, "no new one is taken"), "{:?}", got.lines);
                assert!(says(&got, "the way out: make the file readable"));
                assert!(says(&got, "forgets what the lost list withdrew"));
                assert!(says(&got, "The other file's serial 5 still holds"));
                assert!(!got.refused && got.unapplied.is_empty());
                assert!(fs::symlink_metadata(at(lost)).is_ok(), "{what}");
                assert_eq!(fs::read_to_string(at(other)).unwrap(), list_json(5));

                cleared(&at(lost));
                let got = offered(&home, &list_json(4));
                assert!(says(&got, "its serial 4 is below the accepted 5"));
                let got = offered(&home, &list_json(6));
                assert!(says(&got, "accepted at serial 6"), "{:?}", got.lines);
                assert_eq!(held_list(&home), Some(list_json(6).into_bytes()));
            }
        }
    }

    /// With no other file that reads there is no serial left after the way
    /// out, and the lines say so before a person takes it.
    #[test]
    fn a_way_out_that_leaves_no_serial_says_the_floor_begins_anew() {
        let home = TestDir::new("plugin-update-vetted-unread-alone");
        let at = |file| Home::new(home.path()).state(file);
        let files = [HomeState::VettedList, HomeState::OlderVettedList];
        fs::create_dir_all(at(files[0]).parent().unwrap()).unwrap();
        let anew = "No serial is left then: the floor begins anew with the next signed list";
        for file in files {
            fs::write(at(file), "{ not a list").unwrap();
            let got = offered(&home, &list_json(9));
            assert!(says(&got, anew), "{:?}", got.lines);
            assert!(!says(&got, "still holds") && !says(&got, "accepted at"));
        }
        // Both are lost now: one away is not enough, and is said again.
        let got = offered(&home, &list_json(9));
        assert!(says(&got, "move them away"), "{:?}", got.lines);
        cleared(&at(files[0]));
        assert!(says(&offered(&home, &list_json(9)), anew));
        cleared(&at(files[1]));
        let got = offered(&home, &list_json(1));
        assert!(says(&got, "accepted at serial 1"), "{:?}", got.lines);
    }

    /// No list is no stop: a plugin of the settings is built, ready and in
    /// the menu as with one, and the update refuses nothing for it.
    #[test]
    fn a_stored_file_that_does_not_read_stops_no_plugin() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan", "asks": ["product"]}"#;
        for (what, spoil) in SPOILS {
            let (home, mut x) = good("plugin-update-unread", &[("tehas-plugin.json", m)]);
            for (rule, answer) in [
                (SYSTEMCTL_BIN, ok("")),
                ("for-each-ref", ok("")),
                ("gc --prune=now", ok("")),
            ] {
                x.on(rule, answer);
            }
            let at = Home::new(home.path()).state(HomeState::VettedList);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            spoil(&at);
            let get = on(&[
                ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
                ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", format!("{C} product")),
            ]);
            let got = step(&mut x, &home, &home, &get);
            assert!(says(&got, "the way out"), "{what}: {:?}", got.lines);
            assert!(!got.refused && got.unapplied.is_empty(), "{what}");
            assert_eq!(got.lines[0], "plugin floorplan: ready");
            assert_eq!(got.came[0].refusal, None);
            let state = prepare::read_state(&home, "floorplan").unwrap();
            assert_eq!(state.state, Word::Ready);
            assert!(x.ran_any("try-restart"), "{what}: the gate starts again");
        }
    }

    /// Bytes that are no list under the reader's schema are refused the
    /// same way as a bad signature: discarded, said, and the stored list
    /// stays in force.
    #[test]
    fn bytes_that_are_no_list_are_discarded() {
        let home = TestDir::new("plugin-update-vetted-schema");
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let good = list_json(1);
        super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(good.as_bytes(), b"bundle"),
            &verifies,
        );
        let got = super::step(
            &mut x,
            &home,
            &home,
            &on(&[]),
            &fetcher(b"{ not a list", b"bundle"),
            &verifies,
        );
        assert_eq!(held_list(&home).as_deref(), Some(good.as_bytes()));
        assert!(
            got.lines.iter().any(|l| {
                l.starts_with("plugins: the vetted list of ") && l.contains("does not parse")
            }),
            "{:?}",
            got.lines
        );
    }

    /// A refused vouched set is a finding of the step, with its reason,
    /// and refuses nothing: the update's exit stays as it was. With the
    /// feature off the file is not read at all.
    #[test]
    fn a_refused_vouched_set_is_a_finding_and_no_refusal() {
        let home = TestDir::new("plugin-update-vouched");
        let instance = TestDir::new("plugin-update-vouched-instance");
        fs::write(instance.join("vouched.json"), "{\"Obeya\":{}}").unwrap();
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let said = step(&mut x, &home, &instance, &on(&[]));
        assert!(!said.refused);
        assert!(
            said.lines
                .iter()
                .any(|l| l.starts_with("plugins: the vouched set is refused")),
            "{:?}",
            said.lines
        );
        let mut x = Fake::new();
        assert_eq!(step(&mut x, &home, &instance, &vars(&[])), Said::default());
    }

    /// The annex folders industry pushes: each vouched plugin's standing
    /// said, a refused annex a finding with its reason, and neither a
    /// refusal of the update. With the feature off nothing is read.
    #[test]
    fn the_step_says_each_delivered_plugins_standing_and_refuses_nothing() {
        let home = TestDir::new("plugin-update-annexes");
        let instance = super::super::annexes_tests::world("plugin-update-annexes-instance");
        let mut x = Fake::new();
        x.on(SYSTEMCTL_BIN, ok(""));
        let said = step(&mut x, &home, &instance, &on(&[]));
        assert!(!said.refused);
        for line in [
            "plugin board of the annex obeya: stands embedded",
            "plugin panel of the annex obeya: stands embedded",
            "plugin cards of the annex kanban: stands embedded",
        ] {
            assert!(
                said.lines.iter().any(|l| l == line),
                "{line}: {:?}",
                said.lines
            );
        }
        let key = instance.join("annexes/obeya/key.pub");
        fs::set_permissions(&key, fs::Permissions::from_mode(0o666)).unwrap();
        let said = step(&mut x, &home, &instance, &on(&[]));
        assert!(!said.refused);
        assert!(
            said.lines.iter().any(|l| l
                == "plugins: the annex obeya is refused, so none of its plugins stands \
                    embedded: annexes/obeya/key.pub is writable by group or others"),
            "{:?}",
            said.lines
        );
        assert!(said
            .lines
            .iter()
            .any(|l| l == "plugin cards of the annex kanban: stands embedded"));
        let mut x = Fake::new();
        assert_eq!(step(&mut x, &home, &instance, &vars(&[])), Said::default());
    }

    #[test]
    fn with_the_feature_off_nothing_is_run() {
        let home = TestDir::new("plugin-update-off");
        let mut x = Fake::new();
        let get = vars(&[("TEHAS_PLUGINS", format!("floorplan={URL}@{C}"))]);
        assert_eq!(step(&mut x, &home, &home, &get), Said::default());
        assert!(x.ran.is_empty());
    }

    /// `needs` is a 1.x relation: the 2.2 table has no `needs` field, and a
    /// `needs:` ask is not a grant the reader knows, so naming one refuses
    /// the plugin at the read (the v1 weighed branch goes with the R9
    /// contract step).
    #[test]
    fn a_manifest_naming_needs_is_refused_at_the_read() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan", "asks": ["product", "needs:specs"]}"#;
        let (home, mut x) = good("plugin-update-needs", &[("tehas-plugin.json", m)]);
        x.on("systemctl", ok(""));
        x.on("for-each-ref", ok(""));
        x.on("gc --prune=now", ok(""));
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            (
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN",
                format!("{C} product needs:specs"),
            ),
        ]);
        let said = step(&mut x, &home, &home, &get);
        assert!(said.refused);
        assert!(
            said.lines[0].contains("needs:specs: is not a grant 2.0 knows"),
            "{:?}",
            said.lines
        );
        let s = prepare::read_state(&home, "floorplan").unwrap();
        assert_eq!(s.state, Word::Refused);
    }

    #[test]
    fn a_ready_plugin_is_said_and_a_refused_one_skipped_with_why() {
        let m = manifest(r#""product""#);
        let (home, mut x) = good("plugin-update", &[("tehas-plugin.json", &m)]);
        x.on("systemctl", ok(""));
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", format!("{C} product")),
        ]);
        x.on(
            "for-each-ref",
            ok(&format!("refs/tehas/{C}\nrefs/tehas/{}\n", "f".repeat(40))),
        );
        x.on("update-ref -d", ok(""));
        x.on("gc --prune=now", ok(""));
        assert_eq!(
            step(&mut x, &home, &home, &get),
            Said {
                lines: vec!["plugin floorplan: ready".to_string()],
                came: vec![Came {
                    name: "floorplan".to_string(),
                    commit: C.to_string(),
                    refusal: None,
                }],
                ..Said::default()
            }
        );
        assert!(x.ran_any(&format!("update-ref -d refs/tehas/{}", "f".repeat(40))));
        assert!(x.ran_any("gc --prune=now --quiet"));
        let get = on(&[("TEHAS_PLUGINS", format!("floorplan={URL}@{C}"))]);
        let said = step(&mut x, &home, &home, &get);
        assert!(said.refused);
        assert_eq!(
            said.lines,
            ["plugin floorplan: refused and left off: product is asked and not granted"]
        );
        let why = said.came[0].refusal.as_deref();
        assert_eq!(why, Some("product is asked and not granted"));
        assert_eq!(said.unapplied, [""; 0]);
        // A gate that keeps running on the old settings is no refusal, and
        // it is kept apart from the lines.
        x.rules.retain(|(what, _, _)| what != SYSTEMCTL_BIN);
        x.on(SYSTEMCTL_BIN, fails("test-bus"));
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(said.unapplied.len(), 1);
        assert!(said.lines.contains(&said.unapplied[0]));
    }

    /// The step over floorplan pinned at v1.2.0 and granted at C, with a
    /// manifest of `version`, its repository answering `tag`.
    fn version_step(x: &mut Fake, home: &Path, tag: tehas_core::plugin::exec::Done) -> Said {
        x.rules.retain(|(what, _, _)| what != "ls-remote");
        x.on("ls-remote", tag);
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@v1.2.0")),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", C.to_string()),
        ]);
        step(x, home, home, &get)
    }

    fn versioned(name: &str, version: &str) -> (TestDir, Fake) {
        let text = manifest("").replace("\"asks\"", &format!("{version}\"asks\""));
        let (home, mut x) = good(name, &[("tehas-plugin.json", &text)]);
        for what in [
            SYSTEMCTL_BIN,
            "for-each-ref",
            "update-ref -d",
            "gc --prune=now",
        ] {
            x.on(what, ok(""));
        }
        (home, x)
    }

    fn tag_at(commit: &str) -> tehas_core::plugin::exec::Done {
        ok(&format!("{commit}\tHEAD\n{commit}\trefs/tags/v1.2.0\n"))
    }

    #[test]
    fn a_version_at_the_granted_commit_is_ready_and_stands_through_a_silence() {
        let (home, mut x) = versioned("plugin-update-version", "\"version\": \"1.2.0\", ");
        let ready = "plugin floorplan: ready".to_string();
        assert_eq!(
            version_step(&mut x, &home, tag_at(C)).lines,
            std::slice::from_ref(&ready)
        );
        let said = version_step(&mut x, &home, fails("could not resolve host"));
        assert!(!said.refused, "{:?}", said.lines);
        assert_eq!(said.lines.len(), 2, "{:?}", said.lines);
        assert!(said.lines[0].contains("the tag v1.2.0 has not been checked since"));
        assert_eq!(said.lines[1], ready);
    }

    #[test]
    fn a_version_whose_tag_does_not_hold_is_off_and_nothing_of_it_is_fetched() {
        let other = "f".repeat(40);
        for (what, tag, says) in [
            ("moved", tag_at(&other), other.as_str()),
            ("gone", ok(&format!("{C}\tHEAD\n")), "has no tag v1.2.0"),
            ("silent", fails("no route"), "tehas plugin review floorplan"),
        ] {
            let name = format!("plugin-update-version-{what}");
            let (home, mut x) = versioned(&name, "\"version\": \"1.2.0\", ");
            let said = version_step(&mut x, &home, tag);
            assert!(said.refused, "{what}");
            let line = &said.lines[0];
            assert!(
                line.contains("refused and left off") && line.contains(says),
                "{line}"
            );
            assert!(!x.ran_any(" fetch "), "{what}");
            assert!(!x.ran_any("cat-file blob"), "{what}: nothing of it is read");
            let state = prepare::read_state(&home, "floorplan").unwrap();
            assert_eq!((state.state, state.commit.as_str()), (Word::Refused, C));
        }
    }

    #[test]
    fn a_manifest_of_another_version_than_the_tag_is_refused_and_one_of_none_is_said() {
        let (home, mut x) = versioned("plugin-update-version-other", "\"version\": \"1.3.0\", ");
        let said = version_step(&mut x, &home, tag_at(C));
        assert!(said.refused);
        let line = said.lines.join("\n");
        assert!(line.contains("v1.2.0") && line.contains("1.3.0"), "{line}");
        assert!(line.contains(&format!("floorplan={URL}@{C}")), "{line}");
        let (home, mut x) = versioned("plugin-update-version-none", "");
        let said = version_step(&mut x, &home, tag_at(C));
        assert!(!said.refused, "{:?}", said.lines);
        assert!(
            said.lines[0].contains("names no version"),
            "{:?}",
            said.lines
        );
    }

    #[test]
    fn a_version_nobody_granted_is_off_with_its_cure_and_keeps_its_folder() {
        let (home, mut x) = versioned("plugin-update-version-new", "");
        let get = on(&[("TEHAS_PLUGINS", format!("floorplan={URL}@v1.2.0"))]);
        let said = step(&mut x, &home, &home, &get);
        assert!(said.refused);
        assert_eq!(said.lines.len(), 1, "{:?}", said.lines);
        assert!(said.lines[0].contains("run tehas plugin review floorplan"));
        assert!(prepare::dir(&home, "floorplan").exists());
        assert!(!x.ran_any("ls-remote"), "there is no commit to hold it to");
    }

    #[test]
    fn a_refused_version_leaves_the_others_on_and_its_dependant_names_it() {
        for granted in [true, false] {
            let name = format!("plugin-update-version-beside-{granted}");
            let text = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan", "asks": []}"#;
            let (home, mut x) = good(&name, &[("tehas-plugin.json", text)]);
            for what in [
                SYSTEMCTL_BIN,
                "for-each-ref",
                "update-ref -d",
                "gc --prune=now",
            ] {
                x.on(what, ok(""));
            }
            x.on("ls-remote", ok(&format!("{C}\tHEAD\n")));
            let line = if granted { C } else { "" };
            let get = on(&[
                (
                    "TEHAS_PLUGINS",
                    format!("stats=https://h.example/s@v2.0.0 floorplan={URL}@{C}"),
                ),
                ("TEHAS_PLUGIN_GRANTS_STATS", line.to_string()),
                ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", C.to_string()),
            ]);
            let said = step(&mut x, &home, &home, &get);
            assert!(said.refused);
            assert!(
                said.lines
                    .iter()
                    .any(|l| l.starts_with("plugin stats: refused")),
                "{:?}",
                said.lines
            );
            let ready = "plugin floorplan: ready".to_string();
            assert!(said.lines.contains(&ready), "{:?}", said.lines);
        }
        let get = on(&[(
            "TEHAS_PLUGINS",
            "stats=https://h.example/s@v2.0.0".to_string(),
        )]);
        let pinned = plugin::pinned_of(&get, 4).unwrap();
        let mut all: Vec<_> = unpinned(&pinned, &|_| false).collect();
        let mut dependant = unread("floorplan", needs::State::Ready);
        dependant.needs = vec![needs::Need {
            name: "stats".to_string(),
            skills: Vec::new(),
        }];
        dependant.granted = vec!["stats".to_string()];
        all.push(dependant);
        let whys = needs::resolve(&all);
        let why = whys.iter().find(|(n, _)| n == "floorplan").unwrap();
        assert!(
            why.1
                .as_ref()
                .is_some_and(|w| w.contains("which is refused")),
            "{why:?}"
        );
    }

    #[test]
    fn a_version_the_host_keeps_off_is_not_asked_for() {
        let (home, mut x) = versioned("plugin-update-version-off", "");
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@v1.2.0")),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", C.to_string()),
            ("TEHAS_PLUGINS_OFF", "floorplan".to_string()),
        ]);
        assert!(!step(&mut x, &home, &home, &get).refused);
        assert!(!x.ran_any("ls-remote"));
    }

    #[test]
    fn a_plugin_taken_out_is_removed_and_a_stray_directory_name_left() {
        let (home, mut x) = good("plugin-update-gone", &[]);
        x.on("systemctl", ok(""));
        fs::create_dir_all(prepare::root(&home).join("not-a-name")).unwrap();
        let get = on(&[]);
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(
            said.lines,
            ["plugin floorplan: removed, as TEHAS_PLUGINS no longer names it"]
        );
        assert!(!said.refused);
        assert!(!prepare::dir(&home, "floorplan").exists());
        assert!(prepare::root(&home).join("not-a-name").exists());
    }

    #[test]
    fn a_running_gate_is_restarted_and_a_failure_said() {
        let (home, mut x) = good("plugin-update-gate", &[]);
        x.on(SYSTEMCTL_BIN, ok(""));
        let get = on(&[]);
        step(&mut x, &home, &home, &get);
        assert!(x.ran_any("systemctl --user try-restart tehas-plugin-gate.service"));
        let mut x = Fake::new();
        x.on("systemctl", fails("unit failed"));
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(
            said.lines,
            ["plugins: systemctl could not restart tehas-plugin-gate.service: unit failed"]
        );
        assert!(!said.refused);
        let mut x = Fake::new();
        step(&mut x, &home, &home, &vars(&[]));
        assert!(!x.ran_any("systemctl"));
    }

    fn menu_file(home: &Path) -> Option<serde_json::Value> {
        fs::read_to_string(Home::new(home).live(Live::Plugins))
            .ok()
            .map(|t| serde_json::from_str(&t).unwrap())
    }

    /// The line of a ready plugin that has a view.
    const READY: &str =
        "plugin floorplan: on, but not working: this tehas does not run a plugin's code yet";

    #[test]
    fn a_plugin_granted_menu_lists_its_granted_views() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
            "asks": ["menu", "view:map", "view:health", "view:debts"],
            "views": [
              {"id": "map", "entry": "dist/view/map.html", "open": "dock"},
              {"id": "health", "entry": "dist/view/health.html", "open": "page"},
              {"id": "debts", "entry": "dist/view/debts.html", "open": "page"}]}"#;
        let view = "<!doctype html><p>x</p>\n";
        let (home, mut x) = good(
            "plugin-update-menu",
            &[
                ("tehas-plugin.json", m),
                ("dist/view/map.html", view),
                ("dist/view/health.html", view),
                ("dist/view/debts.html", view),
            ],
        );
        x.on("systemctl", ok(""));
        x.on("for-each-ref", ok(&format!("refs/tehas/{C}\n")));
        x.on("gc --prune=now", ok(""));
        let set = |grants: &str| {
            on(&[
                ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
                ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", format!("{C} {grants}")),
                ("TEHAS_DOMAIN", "demo.example.org".to_string()),
                ("TEHAS_EDGE_ONE_LEVEL", "1".to_string()),
            ])
        };
        // The manifest asks for debts too; a grant without it refuses the plugin.
        let said = step(
            &mut x,
            &home,
            &home,
            &set("menu view:map view:health view:debts"),
        );
        assert_eq!(said.lines, [READY]);
        let base = "https://plugin-floorplan-demo.example.org";
        assert_eq!(
            menu_file(&home).unwrap(),
            serde_json::json!({"api": 1, "plugins": [{"name": "floorplan", "label": "Floorplan", "views": [
                {"id": "map", "label": "map", "url": format!("{base}/map"), "open": "dock"},
                {"id": "health", "label": "health", "url": format!("{base}/health"), "open": "page"},
                {"id": "debts", "label": "debts", "url": format!("{base}/debts"), "open": "page"}]}]})
        );
        let mode = fs::metadata(Home::new(home.path()).live(Live::Plugins))
            .unwrap()
            .permissions();
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
            0o644
        );
        // Refused at the pin, or the feature off: the file goes.
        let said = step(&mut x, &home, &home, &set("menu view:map"));
        assert!(said.refused);
        assert_eq!(menu_file(&home), None);
        step(
            &mut x,
            &home,
            &home,
            &set("menu view:map view:health view:debts"),
        );
        assert!(menu_file(&home).is_some());
        let off = on(&[("TEHAS_PLUGIN", "off".to_string())]);
        step(&mut x, &home, &home, &off);
        assert_eq!(menu_file(&home), None);
    }

    /// The one-view dock case, as the front page sees it: the 2.2 view is
    /// named by its id, and the entry goes when the plugin is refused.
    #[test]
    fn a_granted_dock_view_is_listed_and_goes_when_the_plugin_is_refused() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
            "asks": ["menu", "view:map"],
            "views": [{"id": "map", "entry": "dist/view/map.html", "open": "dock"}]}"#;
        let (home, mut x) = good(
            "plugin-update-view",
            &[
                ("tehas-plugin.json", m),
                ("dist/view/map.html", "<!doctype html><p>x</p>\n"),
            ],
        );
        x.on("systemctl", ok(""));
        x.on("for-each-ref", ok(&format!("refs/tehas/{C}\n")));
        x.on("gc --prune=now", ok(""));
        let domain = ("TEHAS_DOMAIN", "demo.example.org".to_string());
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            (
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN",
                format!("{C} menu view:map"),
            ),
            domain.clone(),
            ("TEHAS_EDGE_ONE_LEVEL", "1".to_string()),
        ]);
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(said.lines, [READY]);
        assert_eq!(
            menu_file(&home).unwrap(),
            serde_json::json!({"api": 1, "plugins": [{"name": "floorplan", "label": "Floorplan", "views": [
                {"id": "map", "label": "map", "url": "https://plugin-floorplan-demo.example.org/map", "open": "dock"}]}]})
        );
        // Not granted at the pin: refused, and its entry is taken away.
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            domain.clone(),
        ]);
        assert!(step(&mut x, &home, &home, &get).refused);
        assert_eq!(menu_file(&home), None);
    }

    /// A `view:<id>` granted without `menu` keeps the plugin ready and its
    /// view served behind the sign-in; only the menu entry is withheld.
    /// The bare v1 word `view` is the one grant that lists without `menu`
    /// (tehas-app/tehas-factory#4429, ruling A2).
    #[test]
    fn a_view_granted_without_menu_is_ready_and_not_listed() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
            "asks": ["view:map"],
            "views": [{"id": "map", "entry": "dist/view/map.html", "open": "dock"}]}"#;
        let (home, mut x) = good(
            "plugin-update-view-no-menu",
            &[
                ("tehas-plugin.json", m),
                ("dist/view/map.html", "<!doctype html><p>x</p>\n"),
            ],
        );
        x.on(SYSTEMCTL_BIN, ok(""));
        x.on("for-each-ref", ok(&format!("refs/tehas/{C}\n")));
        x.on("gc --prune=now", ok(""));
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", format!("{C} view:map")),
            ("TEHAS_DOMAIN", "demo.example.org".to_string()),
            ("TEHAS_EDGE_ONE_LEVEL", "1".to_string()),
        ]);
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(said.lines, [READY]);
        assert_eq!(menu_file(&home), None);
    }

    /// `listed` takes a plugin with `menu` or the bare v1 word `view`
    /// among its caps (tehas-app/tehas-factory#4429, ruling A2): a
    /// `view:<id>` alone gives None, `menu` alone gives None, the two
    /// together give the entry with the granted view, and the bare `view`
    /// alone gives v1's view, in the dock, in place of a panel.
    #[test]
    fn listed_takes_menu_or_the_bare_v1_view() {
        use tehas_core::plugin::manifest::{Open, View};
        let shown = Shown {
            label: "Floorplan".to_string(),
            panel: None,
            views: vec![View {
                id: "map".to_string(),
                entry: "dist/view/map.html".to_string(),
                open: Open::Dock,
                area: None,
                group: None,
                order: None,
            }],
        };
        let base = "https://plugin-floorplan-demo.example.org";
        let map = Cap::ViewOf("map".to_string());
        assert_eq!(
            listed("floorplan", &shown, std::slice::from_ref(&map), base),
            None
        );
        assert_eq!(listed("floorplan", &shown, &[Cap::Menu], base), None);
        assert_eq!(
            listed("floorplan", &shown, &[Cap::Menu, map], base),
            Some(serde_json::json!({
                "name": "floorplan",
                "label": "Floorplan",
                "views": [{"id": "map", "label": "map", "url": format!("{base}/map"), "open": "dock"}]
            }))
        );
        let v1 = Shown {
            panel: Some("Floorplan map".to_string()),
            ..shown.clone()
        };
        assert_eq!(
            listed("floorplan", &v1, &[Cap::View], base),
            Some(serde_json::json!({
                "name": "floorplan",
                "label": "Floorplan",
                "views": [{"id": "view", "label": "Floorplan map", "url": base, "open": "dock"}]
            }))
        );
    }

    /// The same rule read from its other side: the bare v1 word `view`
    /// lists v1's view only, and a `view:<id>` enters the entry only when
    /// `menu` is granted with it (tehas-app/tehas-factory#4429, ruling
    /// A2, round two).
    #[test]
    fn listed_lists_a_view_of_id_only_when_menu_is_granted() {
        use tehas_core::plugin::manifest::{Open, View};
        let shown = Shown {
            label: "Floorplan".to_string(),
            panel: None,
            views: vec![View {
                id: "map".to_string(),
                entry: "dist/view/map.html".to_string(),
                open: Open::Dock,
                area: None,
                group: None,
                order: None,
            }],
        };
        let base = "https://plugin-floorplan-demo.example.org";
        let map = Cap::ViewOf("map".to_string());
        // The bare word with a granted view of an id and no menu: the
        // word lists v1's view only, and there is none, so nothing lists.
        assert_eq!(
            listed("floorplan", &shown, &[Cap::View, map.clone()], base),
            None
        );
        // With a v1 panel: that view alone, not the view of an id.
        let v1 = Shown {
            panel: Some("Floorplan map".to_string()),
            ..shown.clone()
        };
        assert_eq!(
            listed("floorplan", &v1, &[Cap::View, map.clone()], base),
            Some(serde_json::json!({
                "name": "floorplan",
                "label": "Floorplan",
                "views": [{"id": "view", "label": "Floorplan map", "url": base, "open": "dock"}]
            }))
        );
        // Menu with the granted view of an id: that view is listed.
        assert_eq!(
            listed("floorplan", &shown, &[Cap::Menu, map], base),
            Some(serde_json::json!({
                "name": "floorplan",
                "label": "Floorplan",
                "views": [{"id": "map", "label": "map", "url": format!("{base}/map"), "open": "dock"}]
            }))
        );
    }

    /// The same rule through the real step: with the grants "view
    /// view:map" and no `menu`, and a manifest whose only view is the one
    /// of an id, the plugin is ready and its view served, but no entry
    /// reaches `live/plugins.json` (tehas-app/tehas-factory#4429, ruling
    /// A2, round two).
    #[test]
    fn a_bare_view_with_a_view_of_id_and_no_menu_writes_no_entry() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
            "asks": ["view", "view:map"],
            "views": [{"id": "map", "entry": "dist/view/map.html", "open": "dock"}]}"#;
        let (home, mut x) = good(
            "plugin-update-bare-view-no-menu",
            &[
                ("tehas-plugin.json", m),
                ("dist/view/map.html", "<!doctype html><p>x</p>\n"),
            ],
        );
        x.on(SYSTEMCTL_BIN, ok(""));
        x.on("for-each-ref", ok(&format!("refs/tehas/{C}\n")));
        x.on("gc --prune=now", ok(""));
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            (
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN",
                format!("{C} view view:map"),
            ),
            ("TEHAS_DOMAIN", "demo.example.org".to_string()),
            ("TEHAS_EDGE_ONE_LEVEL", "1".to_string()),
        ]);
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(said.lines, [READY]);
        assert_eq!(menu_file(&home), None);
    }

    /// `menu` with no view granted leaves the plugin ready but out of the
    /// menu: the entry names views, and there is none to name (ruling A2
    /// on tehas-app/tehas-factory#4429).
    #[test]
    fn a_plugin_granted_only_menu_is_ready_and_not_listed() {
        let m = manifest(r#""menu""#);
        let (home, mut x) = good("plugin-update-menu-no-view", &[("tehas-plugin.json", &m)]);
        x.on(SYSTEMCTL_BIN, ok(""));
        x.on("for-each-ref", ok(&format!("refs/tehas/{C}\n")));
        x.on("gc --prune=now", ok(""));
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", format!("{C} menu")),
            ("TEHAS_DOMAIN", "demo.example.org".to_string()),
            ("TEHAS_EDGE_ONE_LEVEL", "1".to_string()),
        ]);
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(said.lines, ["plugin floorplan: ready"]);
        assert_eq!(menu_file(&home), None);
    }

    #[test]
    fn a_pin_that_moved_takes_the_old_view_away() {
        let old = "1".repeat(40);
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
            "asks": ["view:map"],
            "views": [{"id": "map", "entry": "dist/view/map.html", "open": "dock"}]}"#;
        let (home, mut x) = good(
            "plugin-update-moved",
            &[
                ("tehas-plugin.json", m),
                ("dist/view/map.html", "<!doctype html><p>x</p>\n"),
            ],
        );
        x.on("systemctl", ok(""));
        x.on("for-each-ref", ok(&format!("refs/tehas/{C}\n")));
        x.on("gc --prune=now", ok(""));
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", format!("{C} view:map")),
        ]);
        // Fetched and refreshed at the old pin.
        let made = |at: &str| {
            let view = runs::view(&home, "floorplan");
            fs::create_dir_all(view.join("_tehas")).unwrap();
            fs::write(view.join("index.html"), "<p>map</p>").unwrap();
            fs::write(runs::view_commit(&view), format!("{at}\n")).unwrap();
        };
        prepare::write_state(
            &home,
            "floorplan",
            &tehas_core::plugin::state::State::new(Word::Ready, &old),
        )
        .unwrap();
        made(&old);
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(
            said.lines,
            [
                "plugin floorplan: its view was made at another commit and is removed until a refresh at the pin".to_string(),
                READY.to_string(),
            ]
        );
        assert!(!runs::view(&home, "floorplan").exists());
        // A view made at the pin stays.
        made(C);
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(said.lines, [READY]);
        assert_eq!(runs::view_made_at(&home, "floorplan").as_deref(), Some(C));
        // A view that says no commit, from before the record, goes too.
        fs::remove_file(runs::view_commit(&runs::view(&home, "floorplan"))).unwrap();
        step(&mut x, &home, &home, &get);
        assert!(!runs::view(&home, "floorplan").exists());
    }

    /// The off list through the update step: an off name keeps its files and
    /// its state, is not built, is recorded off with the reason a person
    /// reads, and is not in the menu; the other names are recorded on, built
    /// and listed. Out of the off list, its record flips to on and it builds.
    #[test]
    fn the_off_list_records_off_builds_nothing_and_the_other_name_stays_on() {
        let c2 = "1".repeat(40);
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
            "asks": ["menu", "view:map"],
            "views": [{"id": "map", "entry": "dist/view/map.html", "open": "dock"}]}"#;
        let gm = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "github", "label": "Github",
            "asks": ["menu", "view:map"],
            "views": [{"id": "map", "entry": "dist/view/map.html", "open": "dock"}]}"#;
        let view = "<!doctype html><p>x</p>\n";
        let (home, mut x) = good(
            "plugin-update-off-list",
            &[("tehas-plugin.json", m), ("dist/view/map.html", view)],
        );
        // The second plugin: its repository is there, at its own pin.
        let repo = prepare::dir(&home, "github").join("repo.git");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        commit_files(
            &mut x,
            &c2,
            &[("tehas-plugin.json", gm), ("dist/view/map.html", view)],
        );
        x.on(SYSTEMCTL_BIN, ok(""));
        x.on("for-each-ref", ok(&format!("refs/tehas/{C}\n")));
        x.on("update-ref -d", ok(""));
        x.on("gc --prune=now", ok(""));
        let both = format!("github={URL}@{c2} floorplan={URL}@{C}");
        let pins = |off: bool| {
            let mut more = vec![
                ("TEHAS_PLUGINS", both.clone()),
                (
                    "TEHAS_PLUGIN_GRANTS_FLOORPLAN",
                    format!("{C} menu view:map"),
                ),
                ("TEHAS_PLUGIN_GRANTS_GITHUB", format!("{c2} menu view:map")),
                ("TEHAS_DOMAIN", "demo.example.org".to_string()),
                ("TEHAS_EDGE_ONE_LEVEL", "1".to_string()),
            ];
            if off {
                more.push(("TEHAS_PLUGINS_OFF", "github".to_string()));
            }
            on(&more)
        };
        let menu_names = |home: &Path| -> Vec<String> {
            menu_file(home).unwrap()["plugins"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["name"].as_str().unwrap().to_string())
                .collect()
        };
        let said = step(&mut x, &home, &home, &pins(true));
        assert_eq!(
            said.lines,
            [
                "plugin github: off: named in TEHAS_PLUGINS_OFF".to_string(),
                READY.to_string(),
            ]
        );
        assert!(!said.refused);
        assert_eq!(
            prepare::read_enablement(&home, "github"),
            Some(Enablement::off("named in TEHAS_PLUGINS_OFF"))
        );
        assert_eq!(
            prepare::read_enablement(&home, "floorplan"),
            Some(Enablement::on())
        );
        // Not built: no state, and nothing of the build ran in its
        // repository. Weighing reads its manifest, which is reads only; a
        // build would fetch, prune the pin refs and collect.
        assert_eq!(prepare::read_state(&home, "github"), None);
        assert!(
            !x.ran.iter().any(|l| {
                l.contains("/github/")
                    && ["fetch --quiet", "for-each-ref", "update-ref", "gc --prune"]
                        .iter()
                        .any(|w| l.contains(w))
            }),
            "{:?}",
            x.ran
        );
        // Its files stay: the repository is where it was.
        assert!(repo.join("HEAD").is_file());
        assert_eq!(menu_names(&home), ["floorplan"]);
        // Out of the off list: the record flips to on, it builds, and its
        // entry joins the menu.
        let said = step(&mut x, &home, &home, &pins(false));
        assert_eq!(said.lines, [&*READY.replace("floorplan", "github"), READY]);
        assert!(!said.refused);
        assert_eq!(
            prepare::read_enablement(&home, "github"),
            Some(Enablement::on())
        );
        assert_eq!(
            prepare::read_state(&home, "github").unwrap().state,
            Word::Ready
        );
        assert_eq!(menu_names(&home), ["github", "floorplan"]);
    }

    /// A plugin the update had left ready when `TEHAS_PLUGINS_OFF` names it:
    /// its state.json is kept, nothing of it is built or menued, and the
    /// step says it off with the reason its record keeps. The off line is
    /// no refusal: the update is not held by a plugin kept off on purpose.
    #[test]
    fn an_off_plugin_says_off_with_its_reason_and_is_no_refusal() {
        let m = manifest(r#""view:map""#);
        let (home, mut x) = good("plugin-update-off-ready", &[("tehas-plugin.json", &m)]);
        x.on(SYSTEMCTL_BIN, ok(""));
        // The update had left it ready at the pin before the off list named
        // it: that record stays, and the listing's off word comes from the
        // enablement record, tested in plugin.rs.
        prepare::write_state(
            &home,
            "floorplan",
            &tehas_core::plugin::state::State::new(Word::Ready, C),
        )
        .unwrap();
        let get = on(&[
            ("TEHAS_PLUGINS", format!("floorplan={URL}@{C}")),
            ("TEHAS_PLUGIN_GRANTS_FLOORPLAN", format!("{C} view:map")),
            ("TEHAS_PLUGINS_OFF", "floorplan".to_string()),
        ]);
        let said = step(&mut x, &home, &home, &get);
        assert_eq!(
            said.lines,
            ["plugin floorplan: off: named in TEHAS_PLUGINS_OFF"]
        );
        assert!(!said.refused);
        assert_eq!(
            prepare::read_state(&home, "floorplan"),
            Some(tehas_core::plugin::state::State::new(Word::Ready, C))
        );
        assert_eq!(
            prepare::read_enablement(&home, "floorplan"),
            Some(Enablement::off("named in TEHAS_PLUGINS_OFF"))
        );
        // Nothing of it is served: no menu, and no build ran.
        assert_eq!(menu_file(&home), None);
        assert!(
            !x.ran.iter().any(|l| {
                l.contains("/floorplan/")
                    && ["fetch --quiet", "update-ref", "gc --prune"]
                        .iter()
                        .any(|w| l.contains(w))
            }),
            "{:?}",
            x.ran
        );
    }

    /// A plugin that sits in TEHAS_PLUGINS and TEHAS_PLUGINS_OFF at once is
    /// kept off, not missing: the second weighing of needs holds it by the
    /// record, so a dependant that needs it is refused as needing a plugin
    /// that is off, and never as needing one TEHAS_PLUGINS does not name.
    #[test]
    fn a_dependant_of_an_off_plugin_is_refused_as_off_not_as_missing() {
        let c2 = "1".repeat(40);
        let m = manifest(r#""product""#);
        let gm =
            r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "github", "label": "Github", "asks": []}"#;
        let (home, mut x) = good("plugin-update-off-needs", &[("tehas-plugin.json", &m)]);
        commit_files(&mut x, &c2, &[("tehas-plugin.json", gm)]);
        let gh = Pin {
            name: "github".into(),
            url: URL.into(),
            commit: c2.clone(),
        };
        let fp = Pin {
            name: "floorplan".into(),
            url: URL.into(),
            commit: C.into(),
        };
        // floorplan as the build loop left it; github kept off by the
        // record, which left it out of `states`, as the loop does.
        let states = vec![(&fp, State::new(Word::Ready, C), None, Vec::<Cap>::new())];
        let get = on(&[(
            "TEHAS_PLUGINS",
            format!("github={URL}@{c2} floorplan={URL}@{C}"),
        )]);
        let built = second_weighing(&mut x, &home, &get, &states, std::iter::once(&gh), &|_| {
            false
        });
        // The record puts the kept-off plugin in the weighing, weighed off.
        assert_eq!(
            built.iter().find(|p| p.name == "github").map(|p| p.state),
            Some(needs::State::Off),
            "an off dependency must weigh off, not stand out of the weighing"
        );
        // A dependant that needs it. The 2.2 reader reads no needs: they
        // went with the 1.x run path, so the need goes on the weighing by
        // hand, as the manifest's would.
        let needing = |p: &needs::Plugin| needs::Plugin {
            needs: vec![needs::Need {
                name: "github".into(),
                skills: vec![],
            }],
            granted: vec!["github".into()],
            ..p.clone()
        };
        let gh_built = built.iter().find(|p| p.name == "github").unwrap().clone();
        let fp_built = built.iter().find(|p| p.name == "floorplan").unwrap();
        let whys = needs::resolve(&[gh_built, needing(fp_built)]);
        assert_eq!(
            whys.iter()
                .find(|(n, _)| n == "floorplan")
                .and_then(|(_, w)| w.clone()),
            Some("needs `github`, which is off".to_string()),
            "{whys:?}"
        );
        // Out of the weighing, as before the record reached it, the same
        // dependant called the plugin missing: the wording this keeps out.
        let whys = needs::resolve(&[needing(fp_built)]);
        assert!(
            whys[0]
                .1
                .as_deref()
                .is_some_and(|w| w.contains("not in TEHAS_PLUGINS")),
            "{whys:?}"
        );
    }
}
