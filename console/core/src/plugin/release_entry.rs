//! The adapter's own entry of the release, taken through the signed list's
//! rules: the pin and the default entries that ship together are held to
//! each other and to the installed component before a hash of theirs is used.

use super::vetted::{
    take_release_default, AcceptedRecord, Now, ReleaseDefaultVerifier, TakeCase, TakeRefusal,
};
use crate::entries::{parse_defaults, Entry};
use crate::features::{adapter_plugin, AdapterPin};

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
pub fn release_entry(pin: &str, defaults: &[u8], component_sha: &str) -> Result<Entry, String> {
    let pinned = AdapterPin::parse(pin)
        .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read = parse_defaults(defaults)
        .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    // The plugin is named by the entries, never by this code, so the holds
    // below keep their words for a file that names no adapter at all.
    let plugin = adapter_plugin(&read, &pinned)?;
    let port = ReleaseDefaultVerifier::new(&read, &plugin);
    let taken = take_release_default(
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
