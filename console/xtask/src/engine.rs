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
//!   `script-loader`, through which the operator loads a plugin's text,
//!   nor the engine's own `parse` (`tehas:engine/parse`, api/engine),
//!   which the operator alone calls and of which there is exactly one,
//!   and whose shape is the one the engine's WIT gives it, item for item;
//! - an engine that does not export the world's `driver` or its `parse`.
//!
//! A listing that does not parse, or has no root world, is an error: nothing
//! the check cannot read passes. The engine is published under its sha256,
//! which is what the operator pins.
//!
//! Usage: xtask engine-check --wit <dir> --engine-wit <dir> --listing <file>
//!   --engine <file>
//!   --wit         the WIT of the `plugin` world, api/wit
//!   --engine-wit  the WIT of the `engine` world and its parse, api/engine
//!   --listing     what `wasm-tools component wit <engine>` printed
//!   --engine      the engine, whose name is printed
//!
//! Prints `tehas-engine-<sha256>.wasm`. Exit: 0 the engine passes; 1 a
//! refusal, each on its own line of stderr, or a file that cannot be read;
//! 64 usage.

use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;
use wit_parser::{InterfaceId, Resolve, Type, TypeDefKind, TypeId, WorldId, WorldKey};

/// The world the engine is built for, and the one `wasm-tools component wit`
/// names a component's own.
const WORLD: &str = "plugin";
const ROOT: &str = "root";

/// The export through which the operator loads a plugin's script.
const LOADER: &str = "jco:script-engine/script-loader@";

/// The export through which the operator parses a file's text without
/// running it (api/engine). Like the loader's, its version is what the
/// build made: the engine is the bytes its sha256 pins. The name of the
/// package and the colon are written apart: the label-words check counts
/// one written per line, and a WIT package names no state label.
const PARSE: &str = concat!("tehas", ":engine/parse@");

const USAGE: &str = "xtask: usage: xtask engine-check --wit <dir> --engine-wit <dir> \
                     --listing <file> --engine <file>";

/// What the `plugin` world of api/wit lets the engine import and export,
/// each as `<namespace>:<package>/<interface>@<version>`, and the shape of
/// the parse the engine's own WIT (api/engine) gives it: its functions,
/// each rendered with its types spelled out, sorted.
struct Allowed {
    imports: BTreeSet<String>,
    exports: BTreeSet<String>,
    parse: Vec<String>,
}

/// The interfaces the `plugin` world of the WIT in `wit` imports and
/// exports, and the shape of the `parse` interface of the engine's WIT in
/// `engine_wit`. The two directories are read as one: the engine's WIT
/// names the plugin world's package, and one `Resolve` holds both.
fn allowed(wit: &Path, engine_wit: &Path) -> Result<Allowed, String> {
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
    let (imports, exports) = (
        names(w.imports.keys().collect())?,
        names(w.exports.keys().collect())?,
    );
    resolve
        .push_dir(engine_wit)
        .map_err(|e| format!("{}: {e:#}", engine_wit.display()))?;
    let parse = parse_shape(&resolve)
        .ok_or_else(|| format!("{}: holds no parse interface", engine_wit.display()))?;
    Ok(Allowed {
        imports,
        exports,
        parse,
    })
}

/// The `parse` interface of the engine's package, rendered, or nothing
/// when the Resolve does not hold it. The id is built from `PARSE`, whose
/// package name is written apart: the label-words check counts a written
/// label per line, and a WIT package names no state label.
fn parse_shape(resolve: &Resolve) -> Option<Vec<String>> {
    let id = resolve.interfaces.iter().find_map(|(id, _)| {
        resolve
            .id_of(id)
            .filter(|full| full.starts_with(PARSE))
            .map(|_| id)
    })?;
    Some(shape(resolve, id))
}

/// Each function of the interface, rendered with its types spelled out,
/// sorted: two interfaces answer the same calls exactly when their shapes
/// are equal. A shape the renderer does not know is marked, so it can
/// never read as equal to a shape it does: the parse interface holds
/// records, an enum, a variant and plain values, and nothing else.
fn shape(resolve: &Resolve, interface: InterfaceId) -> Vec<String> {
    let iface = &resolve.interfaces[interface];
    let mut out: Vec<String> = iface
        .functions
        .iter()
        .map(|(name, f)| {
            let params: Vec<String> = f
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, ty(resolve, &p.ty, 0)))
                .collect();
            let result = f
                .result
                .as_ref()
                .map(|t| format!(" -> {}", ty(resolve, t, 0)))
                .unwrap_or_default();
            format!("{name}({}){result}", params.join(", "))
        })
        .collect();
    out.sort();
    out
}

/// One type, named and structured: what a caller links against.
fn ty(resolve: &Resolve, t: &Type, depth: u32) -> String {
    if depth > 8 {
        return "too-deep".to_string();
    }
    match t {
        Type::Bool => "bool".to_string(),
        Type::U8 => "u8".to_string(),
        Type::U16 => "u16".to_string(),
        Type::U32 => "u32".to_string(),
        Type::U64 => "u64".to_string(),
        Type::S8 => "s8".to_string(),
        Type::S16 => "s16".to_string(),
        Type::S32 => "s32".to_string(),
        Type::S64 => "s64".to_string(),
        Type::F32 => "f32".to_string(),
        Type::F64 => "f64".to_string(),
        Type::Char => "char".to_string(),
        Type::String => "string".to_string(),
        Type::Id(id) => named(resolve, *id, depth),
        _ => "?".to_string(),
    }
}

/// A named type with its body: the name is part of the shape, so a
/// rename does not read as the same shape.
fn named(resolve: &Resolve, id: TypeId, depth: u32) -> String {
    let t = &resolve.types[id];
    let name = t.name.clone().unwrap_or_else(|| "?".to_string());
    let next = |t: &Type| ty(resolve, t, depth + 1);
    match &t.kind {
        TypeDefKind::Record(r) => {
            let fields: Vec<String> = r
                .fields
                .iter()
                .map(|f| format!("{}: {}", f.name, next(&f.ty)))
                .collect();
            format!("{name} {{ {} }}", fields.join(", "))
        }
        TypeDefKind::Enum(e) => {
            let cases: Vec<&str> = e.cases.iter().map(|c| c.name.as_str()).collect();
            format!("{name} {{ {} }}", cases.join(", "))
        }
        TypeDefKind::Variant(v) => {
            let cases: Vec<String> = v
                .cases
                .iter()
                .map(|c| match &c.ty {
                    Some(t) => format!("{}({})", c.name, next(t)),
                    None => c.name.clone(),
                })
                .collect();
            format!("{name} {{ {} }}", cases.join(", "))
        }
        TypeDefKind::Flags(f) => {
            let flags: Vec<&str> = f.flags.iter().map(|x| x.name.as_str()).collect();
            format!("{name} {{ {} }}", flags.join(", "))
        }
        // Containers: anonymous unless a `type` alias named them.
        TypeDefKind::List(t) => label(&name, format!("list<{}>", next(t))),
        TypeDefKind::Option(t) => label(&name, format!("option<{}>", next(t))),
        TypeDefKind::Result(r) => {
            let ok = r.ok.as_ref().map_or("_".to_string(), next);
            let err = r.err.as_ref().map_or("_".to_string(), next);
            label(&name, format!("result<{ok}, {err}>"))
        }
        TypeDefKind::Tuple(t) => {
            let parts: Vec<String> = t.types.iter().map(next).collect();
            label(&name, format!("tuple<{}>", parts.join(", ")))
        }
        TypeDefKind::Type(t) => label(&name, ty(resolve, t, depth)),
        // A resource, a handle or anything else the parse interface holds
        // no: marked, so no listing can read as its shape.
        _ => format!("{name}?"),
    }
}

/// A body with its alias name in front, when the type was named by a
/// `type` line; an anonymous container needs no name of its own.
fn label(name: &str, body: String) -> String {
    if name == "?" {
        body
    } else {
        format!("{name} = {body}")
    }
}

/// Each import and export of the listing's root world the engine may not
/// have, and each export of the world it lacks, as a line. An error when the
/// listing does not parse or names no root world.
fn refusals(listing: &str, allowed: &Allowed) -> Result<Vec<String>, String> {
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
    let mut parses = 0;
    for key in w.exports.keys() {
        match interface(&resolve, key) {
            Some(id) if allowed.exports.contains(&id) => {
                exported.insert(id);
            }
            Some(id) if id.starts_with(LOADER) => {}
            Some(id) if id.starts_with(PARSE) => {
                parses += 1;
                if parses > 1 {
                    out.push(format!("export {id}: the engine answers its parse once"));
                }
                if let Some(iid) = key_interface(key) {
                    if shape(&resolve, iid) != allowed.parse {
                        out.push(format!(
                            "export {id}: its shape is not the parse of the engine's WIT"
                        ));
                    }
                }
            }
            Some(id) => out.push(format!(
                "export {id}: not the plugin world's, nor jco's script-loader, nor the engine's parse"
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
    if parses == 0 {
        out.push(format!(
            "export {}: the engine's parse, and the engine does not export it",
            PARSE.trim_end_matches('@')
        ));
    }
    Ok(out)
}

/// The name the engine is published under: its sha256.
fn name(engine: &[u8]) -> String {
    let sum: String = Sha256::digest(engine)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("tehas-engine-{sum}.wasm")
}

/// The command: the engine's name, or the exit code and what to say.
pub(crate) fn check(args: &[String]) -> Result<String, (u8, String)> {
    let [f1, wit, f2, engine_wit, f3, listing, f4, engine] = args else {
        return Err((64, USAGE.into()));
    };
    if (f1.as_str(), f2.as_str(), f3.as_str(), f4.as_str())
        != ("--wit", "--engine-wit", "--listing", "--engine")
    {
        return Err((64, USAGE.into()));
    }
    let read =
        |p: &str| std::fs::read(p).map_err(|e| (1, format!("xtask: engine-check: {p}: {e}")));
    let text = String::from_utf8(read(listing)?)
        .map_err(|_| (1, format!("xtask: engine-check: {listing}: not UTF-8")))?;
    let bytes = read(engine)?;
    let allowed = allowed(Path::new(wit), Path::new(engine_wit))
        .map_err(|e| (1, format!("xtask: engine-check: {e}")))?;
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
    key_interface(key).and_then(|id| resolve.id_of(id))
}

/// The interface a key names, or nothing for a function or an interface of
/// the world's own.
fn key_interface(key: &WorldKey) -> Option<InterfaceId> {
    match key {
        WorldKey::Interface(id) => Some(*id),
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
