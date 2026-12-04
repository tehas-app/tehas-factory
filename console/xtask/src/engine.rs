//! engine-check: the check .github/workflows/engine.yml runs on the plugin
//! engine it built, before the engine is attested and published.
//!
//! The engine imports the interfaces of the `tehas:plugin` world plus
//! `wasi:random`, `wasi:clocks` and `wasi:io/poll`, and nothing else
//! (operator spec, part 1, "checked with `wasm-tools component wit`"). The
//! check reads that listing of the engine's root world and refuses:
//!
//! - an import that is not an interface the `plugin` world of api/wit
//!   imports, at api/wit's version, nor an interface of the `wasi:random` or
//!   `wasi:clocks` packages, nor `wasi:io/poll`. The tests' own interfaces
//!   (`fake`) are in the same package and are refused, and so is an import
//!   of a function or an interface of the engine's own;
//! - an export that is not the world's (`driver`) nor jco's
//!   `script-loader`, through which the operator loads a plugin's text;
//! - an engine that does not export the world's `driver`.
//!
//! A listing that does not parse, or has no root world, is an error: nothing
//! the check cannot read passes. The engine is published under its sha256,
//! which is what the operator pins.
//!
//! Usage: xtask engine-check --wit <dir> --listing <file> --engine <file>
//!   --wit      the WIT of the `plugin` world, api/wit
//!   --listing  what `wasm-tools component wit <engine>` printed
//!   --engine   the engine, whose name is printed
//!
//! Prints `tehas-engine-<sha256>.wasm`. Exit: 0 the engine passes; 1 a
//! refusal, each on its own line of stderr, or a file that cannot be read;
//! 64 usage.

use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;
use wit_parser::{Resolve, WorldId, WorldKey};

/// The world the engine is built for, and the one `wasm-tools component wit`
/// names a component's own.
const WORLD: &str = "plugin";
const ROOT: &str = "root";

/// The export through which the operator loads a plugin's script.
const LOADER: &str = "jco:script-engine/script-loader@";

const USAGE: &str = "xtask: usage: xtask engine-check --wit <dir> --listing <file> --engine <file>";

/// What the `plugin` world of api/wit lets the engine import and export:
/// each as `<namespace>:<package>/<interface>@<version>`.
pub struct Allowed {
    pub imports: BTreeSet<String>,
    pub exports: BTreeSet<String>,
}

/// The interfaces the `plugin` world of the WIT in `wit` imports and exports.
pub fn allowed(wit: &Path) -> Result<Allowed, String> {
    let at = |e: String| format!("{}: {e}", wit.display());
    let mut resolve = Resolve::default();
    let (package, _) = resolve.push_dir(wit).map_err(|e| at(format!("{e:#}")))?;
    let world = resolve
        .select_world(&[package], Some(WORLD))
        .map_err(|e| at(format!("{e:#}")))?;
    let names = |keys: Vec<&WorldKey>| -> Result<BTreeSet<String>, String> {
        keys.into_iter()
            .map(|key| {
                interface(&resolve, key)
                    .ok_or_else(|| at(format!("{WORLD}: an item that is no interface")))
            })
            .collect()
    };
    let w = &resolve.worlds[world];
    Ok(Allowed {
        imports: names(w.imports.keys().collect())?,
        exports: names(w.exports.keys().collect())?,
    })
}

/// Each import and export of the listing's root world the engine may not
/// have, and each export of the world it lacks, as a line. An error when the
/// listing does not parse or names no root world.
pub fn refusals(listing: &str, allowed: &Allowed) -> Result<Vec<String>, String> {
    let mut resolve = Resolve::default();
    let package = resolve
        .push_source("listing", listing)
        .map_err(|e| format!("the listing does not parse: {e:#}"))?;
    let world: WorldId = resolve
        .select_world(&[package], Some(ROOT))
        .map_err(|e| format!("the listing has no {ROOT} world: {e:#}"))?;
    let w = &resolve.worlds[world];
    let mut out = Vec::new();
    for key in w.imports.keys() {
        match interface(&resolve, key) {
            Some(id) if allowed.imports.contains(&id) || wasi(&id) => {}
            Some(id) => out.push(format!(
                "import {id}: not the plugin world's, nor wasi:random, wasi:clocks or wasi:io/poll"
            )),
            None => out.push(format!(
                "import {}: an import of the engine's own",
                resolve.name_world_key(key)
            )),
        }
    }
    let mut exported = BTreeSet::new();
    for key in w.exports.keys() {
        match interface(&resolve, key) {
            Some(id) if allowed.exports.contains(&id) => {
                exported.insert(id);
            }
            Some(id) if id.starts_with(LOADER) => {}
            Some(id) => out.push(format!(
                "export {id}: not the plugin world's, nor jco's script-loader"
            )),
            None => out.push(format!(
                "export {}: an export of the engine's own",
                resolve.name_world_key(key)
            )),
        }
    }
    for id in allowed.exports.difference(&exported) {
        out.push(format!(
            "export {id}: the plugin world's, and the engine does not export it"
        ));
    }
    Ok(out)
}

/// The name the engine is published under: its sha256.
pub fn name(engine: &[u8]) -> String {
    let sum: String = Sha256::digest(engine)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("tehas-engine-{sum}.wasm")
}

/// The command: the engine's name, or the exit code and what to say.
pub fn check(args: &[String]) -> Result<String, (u8, String)> {
    let [f1, wit, f2, listing, f3, engine] = args else {
        return Err((64, USAGE.into()));
    };
    if (f1.as_str(), f2.as_str(), f3.as_str()) != ("--wit", "--listing", "--engine") {
        return Err((64, USAGE.into()));
    }
    let read =
        |p: &str| std::fs::read(p).map_err(|e| (1, format!("xtask: engine-check: {p}: {e}")));
    let text = String::from_utf8(read(listing)?)
        .map_err(|_| (1, format!("xtask: engine-check: {listing}: not UTF-8")))?;
    let bytes = read(engine)?;
    let allowed = allowed(Path::new(wit)).map_err(|e| (1, format!("xtask: engine-check: {e}")))?;
    let refused =
        refusals(&text, &allowed).map_err(|e| (1, format!("xtask: engine-check: {e}")))?;
    if !refused.is_empty() {
        return Err((
            1,
            format!("xtask: engine-check: refused:\n{}", refused.join("\n")),
        ));
    }
    Ok(name(&bytes))
}

/// `<namespace>:<package>/<interface>@<version>` of an interface key, or
/// nothing for a function or an interface of the world's own.
fn interface(resolve: &Resolve, key: &WorldKey) -> Option<String> {
    match key {
        WorldKey::Interface(id) => resolve.id_of(*id),
        WorldKey::Name(_) => None,
    }
}

/// An interface of `wasi:random` or `wasi:clocks`, or `wasi:io/poll`, at
/// any version.
fn wasi(id: &str) -> bool {
    let path = id.split_once('@').map_or(id, |(path, _version)| path);
    matches!(
        path.split_once('/'),
        Some(("wasi:random" | "wasi:clocks", _)) | Some(("wasi:io", "poll"))
    )
}

#[cfg(test)]
mod tests;
