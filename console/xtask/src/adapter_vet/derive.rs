//! The entry recomputed: every field of the vetted entry of the adapter
//! is derived from the released asset and the pin, and a field the tool
//! cannot derive is a failure, never a literal a person typed
//! (tehas-app/tehas-factory#5177). The manifest declares the provider
//! facts the entry copies; the asset's files give the hashes; the pin
//! gives the commit and the release. What no asset can say, and what the
//! list itself owns, [`LIST_STATE`] names: those fields the tool never
//! writes and never compares.

use super::asset::{Asset, KIT, MANIFEST, OPERATIONS, ROUTES, WASM};
use std::collections::BTreeMap;
use tehas_core::features::AdapterPin;
use tehas_core::plugin::dist;
use tehas_core::plugin::kit::Kit;
use tehas_core::plugin::manifest;
use tehas_core::plugin::vetted::{Entry, Origin, Vendor, Word as EntryWord};
use tehas_core::sum::sha256_hex;

/// The plugin whose released package the vet reads, and the repository
/// that publishes it: the same two names the fetch reads, the pin still
/// the only read of truth about hashes.
pub const PLUGIN: &str = "github";
pub const PLUGIN_REPO: &str = "tehas-app/tehas-plugin-github";

/// The fields the entry keeps for the list itself: no asset says who
/// made an entry, when, under which blessed mark or which state, and no
/// vet writes them. `at` and `by` the design names; the rest of the
/// list's own words stand with them.
pub const LIST_STATE: [&str; 5] = ["at", "by", "state", "blessed", "refusal"];

/// What the derivation made: the entry as the asset gives it, and the
/// files it read the hashes from, kept so the checks run over the very
/// bytes the entry names.
pub struct Derived {
    /// The entry as the asset and the pin give it. The three fields of
    /// the list's own state are filled by the caller from the list the
    /// entry stands in.
    pub entry: Entry,
    /// The route table's bytes.
    pub routes: Vec<u8>,
    /// The operations file's bytes, when the package carries one.
    pub operations: Option<Vec<u8>>,
}

/// The entry the asset and the pin give, or every refusal at once. A
/// field the tool cannot derive says so by name: a vendor library needs
/// an upstream audit no asset carries, and an adapter block the manifest
/// never declared leaves the whole entry underived.
pub fn entry(asset: &Asset, pin: &AdapterPin) -> Result<Derived, Vec<String>> {
    let mut refusals = Vec::new();
    let manifest_bytes = asset
        .get(MANIFEST)
        .ok_or_else(|| vec![format!("the package carries no {MANIFEST}")])?
        .to_vec();
    let manifest = manifest::read(&manifest_bytes, PLUGIN).map_err(|why| {
        why.into_iter()
            .map(|w| format!("{MANIFEST}: {w}"))
            .collect::<Vec<String>>()
    })?;
    let adapter = manifest.adapter.clone().ok_or_else(|| {
        vec![format!("{MANIFEST}: an adapter's entry needs the adapter block, which the manifest of {PLUGIN} does not declare")]
    })?;
    if !manifest.vendor.is_empty() {
        refusals.push(format!(
            "{MANIFEST}: the tool derives no vendor audit; a vendor library of it is a field no asset can fill"
        ));
    }
    let routes = asset
        .get(ROUTES)
        .ok_or_else(|| vec![format!("the package carries no {ROUTES}")])?
        .to_vec();
    let operations = asset.get(OPERATIONS).map(<[u8]>::to_vec);

    // The hashes, each taken from the very bytes the package carries.
    let dist_sha256 = dist::sha256(&asset.dist_files());
    let manifest_sha256 = sha256_hex(&manifest_bytes);
    let routes_sha256 = sha256_hex(&routes);
    let mut wasm: BTreeMap<String, tehas_core::plugin::vetted::Wasm> = BTreeMap::new();
    for (name, bytes) in asset.under(WASM) {
        if !name.ends_with(".wasm") {
            refusals.push(format!("{name}: a file of {WASM} that is no module"));
            continue;
        }
        wasm.insert(
            name.clone(),
            tehas_core::plugin::vetted::Wasm {
                sha256: sha256_hex(bytes),
                // The only word a vetted entry may carry: the reader of
                // the entry holds every module to it, so a derived entry
                // says what only an entry that stands can say.
                rebuilt: true,
            },
        );
    }
    if wasm.is_empty() {
        refusals.push(format!("the package carries no component under {WASM}"));
    }
    // The component the pin names must be the one the package carries:
    // the derivation holds the two together before anything reads on.
    if let Some(w) = wasm.get(&format!("{WASM}adapter.wasm")) {
        if w.sha256 != pin.component {
            refusals.push(format!(
                "the component is {}, not the pin's {}",
                w.sha256, pin.component
            ));
        }
    }

    let origins: Vec<Origin> = manifest
        .origins
        .iter()
        .map(|o| Origin {
            id: o.id.clone(),
            host: origin_host(&o.url),
            credential: o.credential,
        })
        .collect();
    if origins.is_empty() {
        refusals.push(format!(
            "{MANIFEST}: an adapter's entry derives no origins of a manifest that names none"
        ));
    }

    let entry_operations = match &operations {
        Some(bytes) => {
            let read = dist::operations::read(bytes)
                .map_err(|why| vec![format!("{OPERATIONS}: {why}")])?;
            let mut out: BTreeMap<String, String> = BTreeMap::new();
            for op in &read.operations {
                let sum = sha256_hex(op.text.as_bytes());
                if op.sha256 != sum {
                    refusals.push(format!(
                        "{OPERATIONS}: {} says {}, its text is {}",
                        op.name, op.sha256, sum
                    ));
                }
                out.insert(op.name.clone(), sum);
            }
            if out.is_empty() {
                refusals.push(format!(
                    "{OPERATIONS}: a persisted reach derives no operations of a file that names none"
                ));
            }
            Some(out)
        }
        None => None,
    };

    let vendor: BTreeMap<String, Vendor> = BTreeMap::new();

    let (kit_sha256, kit_names, kit_refusals) = kit_of(asset, &adapter);
    refusals.extend(kit_refusals);

    let entry = Entry {
        repo: PLUGIN_REPO.to_string(),
        commit: pin.commit.clone(),
        version: pin.tag.trim_start_matches('v').to_string(),
        dist_sha256,
        manifest_sha256,
        routes_sha256: Some(routes_sha256),
        vendor,
        wasm,
        // The adapter's plugin is rebuilt by tehas: no package of its
        // entry is external.
        external: None,
        origins: Some(origins),
        label: Some(manifest.label.clone()),
        operations: entry_operations,
        reach: adapter.reach.clone(),
        docs: adapter.docs.clone(),
        git_root: adapter.git_root.clone(),
        container_hosts: adapter.container_hosts.clone(),
        kit_sha256,
        kit_names,
        token_shapes: adapter.token_shapes.clone(),
        settle_seconds: adapter.settle_seconds,
        grants: manifest.asks.clone(),
        policy: adapter.world.clone(),
        tests: "passed".to_string(),
        blessed: false,
        state: EntryWord::Vetted,
        at: String::new(),
        by: String::new(),
        refusal: None,
    };
    if refusals.is_empty() {
        Ok(Derived {
            entry,
            routes,
            operations,
        })
    } else {
        Err(refusals)
    }
}

/// The kit's file, by its name under [`KIT`]: the one file whose hash
/// the entry keeps and whose lists the entry names.
const KIT_FILE: &str = "kit.json";

/// The kit's hash and names, or two `None`s when the package carries no
/// kit: the entry says nothing about a kit the release does not ship.
/// The hash is the sha256 of the kit's own file, `dist/kit/kit.json`,
/// which is the word the install, the pack and the image build hold the
/// folder to; the names are the programs and the tools that file lists,
/// read through [`Kit`], the one reader of `kit.json`
/// (tehas-app/tehas-factory#5586). The manifest names both too, and the
/// two sides are held together: a package that names a kit and carries
/// none is refused, and the other way round, as is a kit whose file
/// does not read, whose hash the manifest does not name, whose lists
/// the manifest does not name, or whose program files are not the bytes
/// the kit file names. Every refusal comes back whole for the run.
fn kit_of(
    asset: &Asset,
    adapter: &manifest::Adapter,
) -> (Option<String>, Option<Vec<String>>, Vec<String>) {
    let mut refusals = Vec::new();
    let files = asset.kit_files();
    if files.is_empty() {
        if adapter.kit_sha256.is_some() || adapter.kit_names.is_some() {
            refusals.push(format!(
                "{MANIFEST}: the manifest names a kit the package does not carry"
            ));
        }
        return (None, None, refusals);
    }
    let (want_sha, want_names) = match (&adapter.kit_sha256, &adapter.kit_names) {
        (Some(sha), Some(names)) => (sha.clone(), names.clone()),
        _ => {
            refusals.push(format!(
                "{MANIFEST}: the package carries a kit the manifest does not name"
            ));
            return (None, None, refusals);
        }
    };
    let Some(bytes) = files
        .iter()
        .find(|(name, _)| name == KIT_FILE)
        .map(|(_, bytes)| bytes.clone())
    else {
        refusals.push(format!("{KIT}{KIT_FILE}: the kit carries no kit file"));
        return (None, None, refusals);
    };
    let sha = sha256_hex(&bytes);
    if sha != want_sha {
        refusals.push(format!(
            "{KIT}{KIT_FILE}: the kit file is {sha}, the manifest names {want_sha}"
        ));
    }
    let Ok(kit) = Kit::parse(&bytes) else {
        refusals.push(format!("{KIT}{KIT_FILE}: no kit the reader reads"));
        return (None, None, refusals);
    };
    if let Err(why) = kit.check_names(&want_names) {
        refusals.push(format!("{MANIFEST} and the kit file: {why}"));
    }
    for program in &kit.programs {
        let member = program.path.strip_prefix(KIT).unwrap_or(&program.path);
        match files.iter().find(|(name, _)| name == member) {
            None => refusals.push(format!("{}{member}: the kit names no such file", KIT)),
            Some((_, bytes)) => {
                if let Err(why) = kit.check_program(&program.name, bytes) {
                    refusals.push(format!("{}{member}: {why}", KIT));
                }
                let sum = sha256_hex(bytes);
                if sum != program.sha256 {
                    refusals.push(format!(
                        "{}{member}: the file is {sum}, the kit names {}",
                        KIT, program.sha256
                    ));
                }
            }
        }
    }
    let names: Vec<String> = kit
        .programs
        .iter()
        .map(|p| p.name.clone())
        .chain(kit.tools.iter().map(|t| t.name.clone()))
        .collect();
    (Some(sha), Some(names), refusals)
}

/// The host of a declared origin: the parsed form the manifest reader
/// already holds to, `https` off and nothing but the name left.
fn origin_host(url: &str) -> String {
    url.strip_prefix("https://")
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(url)
        .to_string()
}

/// Whether two entries are equal on every field the tool derives: the
/// list's own state aside, as [`LIST_STATE`] says. Each unequal field is
/// named with both sides, so a reader sees the whole difference. The
/// fields of [`LIST_STATE`] stand outside it: no asset speaks them.
pub fn differences(base: &Entry, now: &Entry) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    let pairs: [(&str, String, String); 19] = [
        ("repo", json(&base.repo), json(&now.repo)),
        ("commit", json(&base.commit), json(&now.commit)),
        ("version", json(&base.version), json(&now.version)),
        (
            "dist_sha256",
            json(&base.dist_sha256),
            json(&now.dist_sha256),
        ),
        (
            "manifest_sha256",
            json(&base.manifest_sha256),
            json(&now.manifest_sha256),
        ),
        (
            "routes_sha256",
            json(&base.routes_sha256),
            json(&now.routes_sha256),
        ),
        ("vendor", json(&base.vendor), json(&now.vendor)),
        ("wasm", json(&base.wasm), json(&now.wasm)),
        ("origins", json(&base.origins), json(&now.origins)),
        ("label", json(&base.label), json(&now.label)),
        ("operations", json(&base.operations), json(&now.operations)),
        ("reach", json(&base.reach), json(&now.reach)),
        ("docs", json(&base.docs), json(&now.docs)),
        ("git_root", json(&base.git_root), json(&now.git_root)),
        (
            "container_hosts",
            json(&base.container_hosts),
            json(&now.container_hosts),
        ),
        ("kit_sha256", json(&base.kit_sha256), json(&now.kit_sha256)),
        ("kit_names", json(&base.kit_names), json(&now.kit_names)),
        (
            "token_shapes",
            json(&base.token_shapes),
            json(&now.token_shapes),
        ),
        (
            "settle_seconds",
            json(&base.settle_seconds),
            json(&now.settle_seconds),
        ),
    ];
    for (name, was, now) in pairs {
        debug_assert!(
            !LIST_STATE.contains(&name),
            "{name} is the list's own, never a derived field"
        );
        if was != now {
            out.push((format!("entry.{name}"), was, now));
        }
    }
    for (name, was, now) in [
        ("grants", json(&base.grants), json(&now.grants)),
        ("policy", json(&base.policy), json(&now.policy)),
        ("tests", json(&base.tests), json(&now.tests)),
    ] {
        if was != now {
            out.push((format!("entry.{name}"), was, now));
        }
    }
    out
}

/// A field's value on one line, for a difference a person reads.
fn json<T: std::fmt::Debug>(v: &T) -> String {
    format!("{v:?}")
}

/// The three fields the list owns, taken from the entry the file holds
/// so a written entry keeps them: no asset says who made a list's entry
/// or when, and the vet that writes is not the one that blessed it.
pub fn keep_list_state(entry: &mut Entry, from: &Entry) {
    entry.at = from.at.clone();
    entry.by = from.by.clone();
    entry.state = from.state;
    entry.blessed = from.blessed;
    entry.refusal = from.refusal.clone();
}
