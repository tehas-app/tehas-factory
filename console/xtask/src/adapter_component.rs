//! `cargo xtask adapter-component --root <dir> --component <file>
//! [--routes <file> --operations <file>]`: holds a built component to the
//! adapter's world without running it
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.1's check of the
//! built component and 10.2's "Imports, what the host provides, and
//! nothing else"). With the table and its operations, it holds them too:
//! the table to the routes hash the default entry of `--root` names for
//! the pinned component, and the pair through the host's own reader
//! (`tehas_core::plugin::dist::read_adapter`), as the pack holds what it
//! packs (console/xtask/src/pack.rs, #5102).
//!
//! The world first: `world adapter` as api/adapter under `<dir>` resolves
//! it, its http from http.wit. Its imports must be the ones the host's
//! import check allows; else the check and the world disagree, and no
//! component of it is approved.
//!
//! Then the names of the imports, by the host's own check
//! (`tehas_adapter_api::imports`), the one the loader runs before it
//! instantiates a component, so the task and the host's door never hold two
//! rules. A missing http and an extra import are both refused. Then the
//! names of the exports: exactly the world's, the site.
//!
//! Then the types, as `wasm-tools component targets` holds them
//! (tehas-app/tehas-factory#4415 and tehas-app/tehas-factory#4401): each
//! import and export the component names is resolved and held to the
//! world's interface of that name. An import is the interface's own shape,
//! or less of it: each function and type it asks of the host is one the
//! world's interface has, of the same type, so an http import of another
//! interface's shape is refused. The site gives every function and type of
//! the world's site, each of the world's type, its resources the ones its
//! functions take; it may give more, as a subtype does. A site that misses
//! a function, or is an empty instance, is refused, and the refusal names
//! what it misses.
//!
//! A component of the world's older minor, 3.0.0, is held to the world as
//! 3.0.0 gave it: api/adapter without what 3.1.0 added
//! (`tehas_adapter_api::minor`, the one owner the host's typed view reads
//! too), its names at 3.0.0. Such a component loads under this host, and
//! the host answers what it lacks `refused` of `unsupported`.
//!
//! Then the package the component was taken out of, when it is there: the
//! gates keep `<plugin>-<tag>.plugin.tgz` in the folder they unpack
//! `dist/wasm/adapter.wasm` into. It is held to its entry in
//! api/plugins-default by the check `tehas update` makes of it on a host,
//! so an entry no host could update with never ships.
//!
//! Exit: 0 held; 1 a file that does not read (the component, the world,
//! the default entries); 2 a component, a world or a package it refuses;
//! 64 an argument it does not know.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tehas_adapter_api::{imports, minor};
use tehas_ops::update::entry;
use wasmtime::component::types::{self, ComponentFunc, ComponentItem, Type};
use wasmtime::component::{Component, ResourceType};
use wasmtime::Engine;
use wit_parser::{Function, Interface, Resolve, TypeDefKind, TypeId, WorldId, WorldItem};

/// The folder of the adapter's WIT, under the root.
const WIT: &str = "api/adapter";

/// Where a package holds its component.
const COMPONENT: &str = "dist/wasm/adapter.wasm";

/// The release's default entries, under the root.
const DEFAULTS: &str = "api/plugins-default";

/// The world a component is held to.
const WORLD: &str = "adapter";

/// Why a component is not approved.
#[derive(Debug)]
enum Refusal {
    /// A file did not read, or the bytes are no component.
    Unread(String),
    /// The component, or the world, is refused.
    Refused(String),
}

impl Refusal {
    fn code(&self) -> u8 {
        match self {
            Refusal::Unread(_) => 1,
            Refusal::Refused(_) => 2,
        }
    }

    fn text(&self) -> &str {
        match self {
            Refusal::Unread(t) | Refusal::Refused(t) => t,
        }
    }
}

/// The root, the component, and the route table and its operations beside
/// it in the plugin package when they are given, or None for any argument
/// it does not know. The table and its operations come together: the host
/// reads both beside the component, and a check of one without the other
/// reads less than the host reads.
fn parse(args: &[String]) -> Option<(PathBuf, PathBuf, Option<PathBuf>, Option<PathBuf>)> {
    let mut root = None;
    let mut component = None;
    let mut routes = None;
    let mut operations = None;
    let mut rest = args;
    while let Some((first, tail)) = rest.split_first() {
        match (first.as_str(), tail) {
            ("--root", [dir, tail @ ..]) if root.is_none() && !dir.is_empty() => {
                root = Some(PathBuf::from(dir));
                rest = tail;
            }
            ("--component", [file, tail @ ..]) if component.is_none() && !file.is_empty() => {
                component = Some(PathBuf::from(file));
                rest = tail;
            }
            ("--routes", [file, tail @ ..]) if routes.is_none() && !file.is_empty() => {
                routes = Some(PathBuf::from(file));
                rest = tail;
            }
            ("--operations", [file, tail @ ..]) if operations.is_none() && !file.is_empty() => {
                operations = Some(PathBuf::from(file));
                rest = tail;
            }
            _ => return None,
        }
    }
    if routes.is_some() != operations.is_some() {
        return None;
    }
    Some((root?, component?, routes, operations))
}

/// The task: `args` after its name.
pub fn run(args: &[String]) -> ExitCode {
    let Some((root, file, routes, operations)) = parse(args) else {
        eprintln!(
            "xtask: usage: xtask adapter-component --root <dir> --component <file> \
             [--routes <file> --operations <file>]"
        );
        return ExitCode::from(64);
    };
    let held = std::fs::read(&file)
        .map_err(|e| Refusal::Unread(format!("{}: {e}", file.display())))
        .and_then(|bytes| {
            check(&root, &bytes).and_then(|()| match (&routes, &operations) {
                (Some(r), Some(o)) => table(&root, &bytes, r, o),
                _ => Ok(()),
            })
        })
        .and_then(|()| packages(&root, &file));
    match held {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!(
                "xtask: adapter-component: {}: {}",
                file.display(),
                why.text()
            );
            ExitCode::from(why.code())
        }
    }
}

/// Why the route table `routes` and the operations `operations` are not the
/// pair the host reads beside this component: the table is not the one the
/// release's default entry names for the component its pin pins, or the two
/// do not read together as the host reads them. The same checks the pack
/// makes (console/xtask/src/pack.rs) and the host makes at its start,
/// through core's one reader (#5102).
fn table(root: &Path, component: &[u8], routes: &Path, operations: &Path) -> Result<(), Refusal> {
    let read = |p: &Path| -> Result<Vec<u8>, Refusal> {
        std::fs::read(p).map_err(|e| Refusal::Unread(format!("{}: {e}", p.display())))
    };
    let pin_path = root.join("api/adapter/component.pin");
    let pin = std::fs::read_to_string(&pin_path)
        .map_err(|e| Refusal::Unread(format!("{}: {e}", pin_path.display())))?;
    let defaults = read(&root.join("api/plugins-default"))?;
    let (want, _) = tehas_core::features::release_routes_sha256(
        &pin,
        &defaults,
        &tehas_core::sum::sha256_hex(component),
    )
    .map_err(Refusal::Refused)?;
    let routes = read(routes)?;
    let given = tehas_core::sum::sha256_hex(&routes);
    if given != want {
        return Err(Refusal::Refused(format!(
            "the route table is sha256 {given}, and the release's default entry names {want} for the pinned component"
        )));
    }
    let operations = read(operations)?;
    tehas_core::plugin::dist::read_adapter(&routes, Some(&operations), None)
        .map_err(Refusal::Refused)?;
    Ok(())
}

/// Holds each package beside the component `file` to its entry among the
/// default entries under `root`. A package that is not there is not asked
/// for: pack-release is given the component alone.
fn packages(root: &Path, file: &Path) -> Result<(), Refusal> {
    let Some(dir) = file
        .ends_with(COMPONENT)
        .then(|| file.ancestors().nth(Path::new(COMPONENT).iter().count()))
        .flatten()
    else {
        return Ok(());
    };
    let unread = |why: String| Refusal::Unread(format!("{DEFAULTS}: {why}"));
    let bytes = std::fs::read(root.join(DEFAULTS)).map_err(|e| unread(e.to_string()))?;
    let defaults = tehas_core::plugin::vetted::parse_defaults(&bytes).map_err(unread)?;
    for d in &defaults.entries {
        let (_, package) = entry::package_of(&d.plugin, &d.entry.version);
        if !dir.join(&package).is_file() {
            continue;
        }
        entry::stands(
            dir,
            &package,
            &d.entry.dist_sha256,
            &mut tehas_core::plugin::exec::Host,
        )
        .map_err(|whys| Refusal::Refused(whys.join("; ")))?;
        tehas_core::outln!(
            "xtask: adapter-component: {package} is the package its default entry names"
        );
    }
    Ok(())
}

/// The check of `run` for pack-release: why the component `bytes` is not
/// of the world under `root`, if it is not.
pub(crate) fn held(root: &Path, bytes: &[u8]) -> Result<(), String> {
    check(root, bytes).map_err(|why| why.text().to_string())
}

/// Holds the component `bytes` to the world under `root`.
fn check(root: &Path, bytes: &[u8]) -> Result<(), Refusal> {
    let (resolve, world) = resolved(&root.join(WIT))?;
    let (imported, exported) = sides(&resolve, world);
    let mut allowed: Vec<&str> = imports::WORLD.to_vec();
    allowed.sort_unstable();
    if imported != allowed {
        return Err(Refusal::Refused(format!(
            "the world imports {}, and the host's import check allows {}: \
             no component of a world the check does not hold is approved (10.2)",
            imported.join(", "),
            allowed.join(", ")
        )));
    }
    let engine = Engine::default();
    let component = Component::from_binary(&engine, bytes)
        .map_err(|e| Refusal::Unread(format!("the bytes are no component: {e:#}")))?;
    imports::check(&component, &engine).map_err(|e| Refusal::Refused(e.to_string()))?;
    let version = imports::version_of(&component, &engine).unwrap_or(imports::VERSION);
    let (resolve, world) = if version == imports::VERSION {
        (resolve, world)
    } else {
        resolved_at(&root.join(WIT), version)?
    };
    let want: Vec<String> = exported
        .iter()
        .map(|e| imports::import_at(e, version))
        .collect();
    let ty = component.component_type();
    let mut have: Vec<String> = ty
        .exports(&engine)
        .map(|(name, _)| name.to_string())
        .collect();
    have.sort_unstable();
    let extra: Vec<&str> = have
        .iter()
        .filter(|h| !want.contains(h))
        .map(String::as_str)
        .collect();
    let missing: Vec<&str> = want
        .iter()
        .filter(|w| !have.contains(w))
        .map(String::as_str)
        .collect();
    let mut why = Vec::new();
    if !extra.is_empty() {
        why.push(format!(
            "exports {}, which the world does not name",
            extra.join(", ")
        ));
    }
    if !missing.is_empty() {
        why.push(format!(
            "exports no {}, which the world asks of an adapter",
            missing.join(", ")
        ));
    }
    if why.is_empty() {
        why = shaped(&resolve, world, &engine, &ty);
    }
    if why.is_empty() {
        return Ok(());
    }
    Err(Refusal::Refused(format!(
        "the adapter {} (10.2)",
        why.join(", and ")
    )))
}

/// The most names a refusal lists of one kind; the rest it counts.
const LISTED: usize = 8;

/// `names` for a refusal: the first `LISTED`, and how many more.
fn listed(names: &[&str]) -> String {
    let shown = names[..names.len().min(LISTED)].join(", ");
    match names.len().saturating_sub(LISTED) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Why the component of type `ty` is not of the world's types, each item
/// it imports or exports held to the world's interface of that name. An
/// import asks only what the interface has, each of its type; an export
/// gives all of it, each of its type, and may give more, as a subtype does.
fn shaped(
    resolve: &Resolve,
    world: WorldId,
    engine: &Engine,
    ty: &types::Component,
) -> Vec<String> {
    let w = &resolve.worlds[world];
    // Each interface of the world the component names: its name, whether
    // it is imported, and what the component's item resolves to.
    let mut named = Vec::new();
    for (side, imported) in [(&w.imports, true), (&w.exports, false)] {
        for (key, item) in side {
            let WorldItem::Interface { id, .. } = item else {
                continue;
            };
            let name = resolve.name_world_key(key);
            let found = if imported {
                ty.get_import(engine, &name)
            } else {
                ty.get_export(engine, &name)
            };
            if let Some(found) = found {
                named.push((*id, name, imported, found.ty));
            }
        }
    }
    let mut shapes = Shapes {
        resolve,
        resources: Vec::new(),
    };
    for (id, _, _, item) in &named {
        if let ComponentItem::ComponentInstance(instance) = item {
            for (name, found) in instance.exports(engine) {
                if let (ComponentItem::Resource(r), Some(t)) =
                    (found.ty, resolve.interfaces[*id].types.get(name))
                {
                    let t = shapes.definition(*t);
                    shapes.resources.push((t, r));
                }
            }
        }
    }
    let mut why = Vec::new();
    for (id, name, imported, item) in &named {
        let iface = &resolve.interfaces[*id];
        let side = if *imported { "imports" } else { "exports" };
        let ComponentItem::ComponentInstance(instance) = item else {
            why.push(format!("{side} {name} as no instance"));
            continue;
        };
        let mut off = Vec::new();
        let mut extra = Vec::new();
        let mut missing = Vec::new();
        if *imported {
            for (item, found) in instance.exports(engine) {
                match shapes.item(iface, item, &found.ty) {
                    None => extra.push(item),
                    Some(false) => off.push(item),
                    Some(true) => {}
                }
            }
        } else {
            let wanted = iface.functions.keys().chain(iface.types.keys());
            for item in wanted {
                match instance.get_export(engine, item) {
                    None => missing.push(item.as_str()),
                    Some(found) if shapes.item(iface, item, &found.ty) != Some(true) => {
                        off.push(item.as_str())
                    }
                    Some(_) => {}
                }
            }
        }
        let of = iface.name.as_deref().unwrap_or_default();
        if !extra.is_empty() {
            why.push(format!(
                "{side} {name} with {}, which the world's {of} does not have",
                listed(&extra)
            ));
        }
        if !missing.is_empty() {
            why.push(format!(
                "{side} {name} without {}, which the world's {of} has",
                listed(&missing)
            ));
        }
        if !off.is_empty() {
            why.push(format!(
                "{side} {name} whose {} is not of the world's type",
                listed(&off)
            ));
        }
    }
    why
}

/// The world's types beside a component's: the resource the component
/// gives for each of the world's.
struct Shapes<'a> {
    resolve: &'a Resolve,
    resources: Vec<(TypeId, ResourceType)>,
}

impl Shapes<'_> {
    /// The type `id` names, through its aliases (a `use` among them).
    fn definition(&self, mut id: TypeId) -> TypeId {
        while let TypeDefKind::Type(wit_parser::Type::Id(next)) = self.resolve.types[id].kind {
            id = next;
        }
        id
    }

    /// Whether `have` is the item `name` of `iface`, or None where `iface`
    /// has no item of that name.
    fn item(&self, iface: &Interface, name: &str, have: &ComponentItem) -> Option<bool> {
        if let Some(want) = iface.functions.get(name) {
            return Some(matches!(have, ComponentItem::ComponentFunc(f) if self.func(want, f)));
        }
        let want = *iface.types.get(name)?;
        Some(match have {
            ComponentItem::Type(t) => self.def(want, t),
            ComponentItem::Resource(r) => self.resource(want) == Some(*r),
            _ => false,
        })
    }

    /// The resource the component gives for the world's resource `id`.
    fn resource(&self, id: TypeId) -> Option<ResourceType> {
        let id = self.definition(id);
        if !matches!(self.resolve.types[id].kind, TypeDefKind::Resource) {
            return None;
        }
        self.resources
            .iter()
            .find(|(r, _)| *r == id)
            .map(|(_, t)| *t)
    }

    fn func(&self, want: &Function, have: &ComponentFunc) -> bool {
        have.async_() == want.kind.is_async()
            && have.params().len() == want.params.len()
            && have
                .params()
                .zip(&want.params)
                .all(|((name, h), w)| name == w.name && self.ty(&w.ty, &h))
            && self.maybe(
                want.result.as_ref(),
                have.results().next(),
                have.results().len() <= 1,
            )
    }

    /// Whether `have` is `want`, both or neither there, and `fits` besides.
    fn maybe(&self, want: Option<&wit_parser::Type>, have: Option<Type>, fits: bool) -> bool {
        fits && match (want, have) {
            (None, None) => true,
            (Some(w), Some(h)) => self.ty(w, &h),
            _ => false,
        }
    }

    fn ty(&self, want: &wit_parser::Type, have: &Type) -> bool {
        use wit_parser::Type as W;
        match (want, have) {
            (W::Id(id), _) => self.def(*id, have),
            (W::Bool, Type::Bool)
            | (W::U8, Type::U8)
            | (W::U16, Type::U16)
            | (W::U32, Type::U32)
            | (W::U64, Type::U64)
            | (W::S8, Type::S8)
            | (W::S16, Type::S16)
            | (W::S32, Type::S32)
            | (W::S64, Type::S64)
            | (W::F32, Type::Float32)
            | (W::F64, Type::Float64)
            | (W::Char, Type::Char)
            | (W::String, Type::String)
            | (W::ErrorContext, Type::ErrorContext) => true,
            _ => false,
        }
    }

    fn def(&self, id: TypeId, have: &Type) -> bool {
        use wit_parser::Handle;
        match (&self.resolve.types[id].kind, have) {
            (TypeDefKind::Type(t), _) => self.ty(t, have),
            (TypeDefKind::Record(w), Type::Record(h)) => {
                h.fields().len() == w.fields.len()
                    && h.fields()
                        .zip(&w.fields)
                        .all(|(h, w)| h.name == w.name && self.ty(&w.ty, &h.ty))
            }
            (TypeDefKind::Tuple(w), Type::Tuple(h)) => {
                h.types().len() == w.types.len()
                    && h.types().zip(&w.types).all(|(h, w)| self.ty(w, &h))
            }
            (TypeDefKind::Variant(w), Type::Variant(h)) => {
                h.cases().len() == w.cases.len()
                    && h.cases()
                        .zip(&w.cases)
                        .all(|(h, w)| h.name == w.name && self.maybe(w.ty.as_ref(), h.ty, true))
            }
            (TypeDefKind::Enum(w), Type::Enum(h)) => w.cases.iter().map(|c| &c.name).eq(h.names()),
            (TypeDefKind::Flags(w), Type::Flags(h)) => {
                w.flags.iter().map(|f| &f.name).eq(h.names())
            }
            (TypeDefKind::Option(w), Type::Option(h)) => self.ty(w, &h.ty()),
            (TypeDefKind::Result(w), Type::Result(h)) => {
                self.maybe(w.ok.as_ref(), h.ok(), true) && self.maybe(w.err.as_ref(), h.err(), true)
            }
            (TypeDefKind::List(w), Type::List(h)) => self.ty(w, &h.ty()),
            (TypeDefKind::Map(k, v), Type::Map(h)) => {
                self.ty(k, &h.key()) && self.ty(v, &h.value())
            }
            (TypeDefKind::FixedLengthList(w, n), Type::FixedLengthList(h)) => {
                h.len() == *n && self.ty(w, &h.ty())
            }
            (TypeDefKind::Future(w), Type::Future(h)) => self.maybe(w.as_ref(), h.ty(), true),
            (TypeDefKind::Stream(w), Type::Stream(h)) => self.maybe(w.as_ref(), h.ty(), true),
            (TypeDefKind::Handle(Handle::Own(w)), Type::Own(h))
            | (TypeDefKind::Handle(Handle::Borrow(w)), Type::Borrow(h)) => {
                self.resource(*w) == Some(*h)
            }
            _ => false,
        }
    }
}

/// The world `world adapter` as the WIT under `dir` resolves it.
fn resolved(dir: &Path) -> Result<(Resolve, WorldId), Refusal> {
    let unread = |e: String| Refusal::Unread(format!("{}: {e}", dir.display()));
    let mut resolve = Resolve::default();
    let (package, _) = resolve
        .push_dir(dir)
        .map_err(|e| unread(format!("{e:#}")))?;
    let world = resolve
        .select_world(&[package], Some(WORLD))
        .map_err(|e| unread(format!("{e:#}")))?;
    Ok((resolve, world))
}

/// The world under `dir` as the older minor `version` gave it, read in
/// memory: `adapter.wit` without what the minor after it added, and the
/// package named at `version`.
fn resolved_at(dir: &Path, version: &str) -> Result<(Resolve, WorldId), Refusal> {
    let unread = |e: String| Refusal::Unread(format!("{}: {e}", dir.display()));
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| unread(e.to_string()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "wit"))
        .collect();
    files.sort();
    let mut map = wit_parser::SourceMap::new();
    for path in files {
        let mut text = std::fs::read_to_string(&path).map_err(|e| unread(e.to_string()))?;
        if path.file_name().is_some_and(|n| n == "adapter.wit") {
            text = minor::older(&text).map_err(Refusal::Refused)?;
        }
        let text = text.replace(&format!("@{}", imports::VERSION), &format!("@{version}"));
        map.push(&path, text);
    }
    let group = map.parse().map_err(|(_, e)| unread(e.to_string()))?;
    let mut resolve = Resolve::default();
    let package = resolve
        .push_group(group)
        .map_err(|e| unread(format!("{e:#}")))?;
    let world = resolve
        .select_world(&[package], Some(WORLD))
        .map_err(|e| unread(format!("{e:#}")))?;
    Ok((resolve, world))
}

/// The interfaces `world adapter` imports and exports, each side sorted,
/// as the WIT under `dir` resolves them.
#[cfg(test)]
fn world_of(dir: &Path) -> Result<(Vec<String>, Vec<String>), Refusal> {
    let (resolve, world) = resolved(dir)?;
    Ok(sides(&resolve, world))
}

/// The names of the interfaces `world` imports and exports, each side
/// sorted.
fn sides(resolve: &Resolve, world: WorldId) -> (Vec<String>, Vec<String>) {
    let w = &resolve.worlds[world];
    let side = |keys: Vec<&wit_parser::WorldKey>| -> Vec<String> {
        let mut out: Vec<String> = keys
            .into_iter()
            .map(|k| match k {
                wit_parser::WorldKey::Interface(id) => {
                    resolve.interfaces[*id].name.clone().unwrap_or_default()
                }
                wit_parser::WorldKey::Name(name) => format!("{name} of its own"),
            })
            .collect();
        out.sort_unstable();
        out
    };
    (
        side(w.imports.keys().collect()),
        side(w.exports.keys().collect()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    // The fixture components, each a file under tests/fixtures named for
    // what it proves, read in as data so their interface words live there.
    const OF_THE_WORLD: &str = include_str!("../tests/fixtures/component-of-the-world.wat");
    /// The component of the world as 3.0.0 gave it, the older minor.
    const OF_THE_WORLD_3_0_0: &str =
        include_str!("../tests/fixtures/component-of-the-world-3.0.0.wat");
    const MISSING_HTTP: &str = include_str!("../tests/fixtures/component-missing-http.wat");
    const EXTRA_IMPORT: &str = include_str!("../tests/fixtures/component-extra-import.wat");
    const EXTRA_EXPORT: &str = include_str!("../tests/fixtures/component-extra-export.wat");
    const NO_EXPORT: &str = include_str!("../tests/fixtures/component-no-export.wat");
    const SITE_EXPORT_EMPTY: &str =
        include_str!("../tests/fixtures/component-site-export-empty.wat");

    /// The component of the world, its one line that holds `has` left out.
    fn of_the_world_without(has: &str) -> String {
        let lines: Vec<&str> = OF_THE_WORLD.lines().filter(|l| !l.contains(has)).collect();
        assert_eq!(lines.len() + 1, OF_THE_WORLD.lines().count(), "{has}");
        lines.join("\n")
    }

    /// http-import-mistyped: the component of the world whose http import
    /// carries the log's function too, which the world's http does not have.
    fn http_import_mistyped() -> String {
        let import = OF_THE_WORLD
            .find(&format!("(import \"{}\"", imports::import_of("http")))
            .unwrap();
        let request = OF_THE_WORLD[..import].rfind("\"request\" (func").unwrap();
        let end = request + OF_THE_WORLD[request..].find('\n').unwrap();
        format!(
            "{}\n      (type $line (func (param \"line\" string)))\n      \
             (export \"log\" (func (type $line))){}",
            &OF_THE_WORLD[..end],
            &OF_THE_WORLD[end..]
        )
    }

    /// What the check says of the WAT `text` against the world under `root`.
    fn checked_in(root: &Path, text: &str) -> Result<(), Refusal> {
        let bytes = wat::parse_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        check(root, &bytes)
    }

    fn checked(text: &str) -> Result<(), Refusal> {
        checked_in(&root(), text)
    }

    /// The check refuses `text` with exit 2 and names each of `named`.
    fn refused_naming(text: &str, named: &[&str]) {
        let why = checked(text).expect_err("the check refuses it");
        assert_eq!(why.code(), 2, "{why:?}");
        for name in named {
            assert!(why.text().contains(name), "{why:?} does not name {name}");
        }
    }

    /// The check refuses `text` with exit 2 for its one defect: it names
    /// each of `named` and names none of `cleared`, so a fixture stands
    /// refused for what its header names and for nothing else.
    fn refused_for_its_own(text: &str, named: &[&str], cleared: &[&str]) {
        let why = checked(text).expect_err("the check refuses it");
        assert_eq!(why.code(), 2, "{why:?}");
        for name in named {
            assert!(why.text().contains(name), "{why:?} does not name {name}");
        }
        for name in cleared {
            assert!(!why.text().contains(name), "{why:?} names {name}");
        }
    }

    #[test]
    fn the_arguments_are_a_root_a_component_and_maybe_a_table() {
        assert_eq!(
            parse(&words(&["--root", ".", "--component", "a.wasm"])),
            Some((".".into(), "a.wasm".into(), None, None))
        );
        assert_eq!(
            parse(&words(&["--component", "a.wasm", "--root", "."])),
            Some((".".into(), "a.wasm".into(), None, None))
        );
        assert_eq!(
            parse(&words(&[
                "--root",
                ".",
                "--component",
                "a.wasm",
                "--routes",
                "r.json",
                "--operations",
                "o.json",
            ])),
            Some((
                ".".into(),
                "a.wasm".into(),
                Some("r.json".into()),
                Some("o.json".into())
            ))
        );
        for bad in [
            &[][..],
            &["--root"],
            &["--component"],
            &["--root", "."],
            &["--component", "a.wasm"],
            &["--root", "", "--component", "a.wasm"],
            &["--root", ".", "--root", ".", "--component", "a.wasm"],
            &["--root", ".", "--component", "a.wasm", "more"],
            // The table and its operations come together: the host reads
            // both beside the component.
            &["--root", ".", "--component", "a.wasm", "--routes", "r.json"],
            &[
                "--root",
                ".",
                "--component",
                "a.wasm",
                "--operations",
                "o.json",
            ],
        ] {
            assert_eq!(parse(&words(bad)), None, "{bad:?}");
        }
    }

    /// The route table and the persisted operations as the github plugin's
    /// release carries them: the same fixture files the packer's laws read.
    const TABLE: &str =
        include_str!("../../adapter/tests/fixtures/recorded/github-replay/routes.json");
    const OPS: &str =
        include_str!("../../adapter/tests/fixtures/recorded/github-replay/operations.json");

    /// The commit of the plugin's release this root names.
    const RELEASED: &str = "692efffd6569326a15f4e35f997bc8b429f9b562";

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// A root with the world, a pin and a default entry naming the
    /// component of the world and the table of the fixtures, and the table
    /// and its operations beside them: the shape the release gate hands the
    /// task after it unpacked the checked package.
    fn table_root() -> tehas_core::testdir::TestDir {
        let d = tehas_core::testdir::TestDir::new("adapter-component-table");
        std::fs::create_dir_all(d.join(WIT)).unwrap();
        for e in std::fs::read_dir(root().join(WIT)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "wit") {
                std::fs::copy(&p, d.join(WIT).join(p.file_name().unwrap())).unwrap();
            }
        }
        std::fs::create_dir_all(d.join("api/adapter")).unwrap();
        let component = sha(&wat::parse_str(OF_THE_WORLD).unwrap());
        let mut all: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(root().join("api/plugins-default")).unwrap(),
        )
        .unwrap();
        let entry = all["entries"][0]["entry"].as_object_mut().unwrap();
        entry["version"] = serde_json::json!("1.0.0-rc.2");
        entry["commit"] = serde_json::json!(RELEASED);
        entry["routes_sha256"] = serde_json::json!(sha(TABLE.as_bytes()));
        entry["wasm"]["dist/wasm/adapter.wasm"]["sha256"] = serde_json::json!(component);
        std::fs::write(d.join("api/plugins-default"), all.to_string()).unwrap();
        std::fs::write(
            d.join("api/adapter/component.pin"),
            format!(
                "tag=v1.0.0-rc.2\ncommit={RELEASED}\nasset-sha256={}\ncomponent-sha256={component}\n",
                "a".repeat(64)
            ),
        )
        .unwrap();
        std::fs::write(d.join("routes.json"), TABLE).unwrap();
        std::fs::write(d.join("operations.json"), OPS).unwrap();
        d
    }

    /// The task's table check over the root, on the component of the world.
    fn table_checked(d: &tehas_core::testdir::TestDir) -> Result<(), Refusal> {
        let bytes = wat::parse_str(OF_THE_WORLD).unwrap();
        table(
            &d.join("."),
            &bytes,
            &d.join("routes.json"),
            &d.join("operations.json"),
        )
    }

    #[test]
    fn a_table_and_operations_the_release_names_read_beside_the_component() {
        let d = table_root();
        table_checked(&d).expect("the pair the release's entry names");
    }

    #[test]
    fn a_table_the_default_entry_does_not_name_is_refused() {
        let d = table_root();
        std::fs::write(
            d.join("routes.json"),
            TABLE.replace("api.github.com", "api.github.comm"),
        )
        .unwrap();
        let why = table_checked(&d).expect_err("a table of another release");
        assert_eq!(why.code(), 2, "{why:?}");
        assert!(
            why.text().contains("the release's default entry names"),
            "{why:?}"
        );
    }

    #[test]
    fn operations_the_host_would_refuse_are_refused() {
        let d = table_root();
        std::fs::write(
            d.join("operations.json"),
            OPS.replace("\"corpus\": 2", "\"corpus\": 1"),
        )
        .unwrap();
        let why = table_checked(&d).expect_err("a list the host would refuse");
        assert_eq!(why.code(), 2, "{why:?}");
        assert!(why.text().contains("corpus is 2"), "{why:?}");
    }

    #[test]
    fn a_table_file_that_does_not_read_is_said_as_one() {
        let d = table_root();
        std::fs::remove_file(d.join("routes.json")).unwrap();
        let why = table_checked(&d).expect_err("no table to read");
        assert_eq!(why.code(), 1, "{why:?}");
    }

    #[test]
    fn a_component_of_the_world_passes() {
        checked(OF_THE_WORLD).expect("the world's imports and its site pass");
    }

    #[test]
    fn a_component_missing_http_is_refused() {
        refused_for_its_own(
            MISSING_HTTP,
            &["imports no", &imports::import_of("http")],
            &["credential"],
        );
    }

    #[test]
    fn a_component_with_an_extra_import_is_refused() {
        refused_for_its_own(
            EXTRA_IMPORT,
            &[&imports::import_of("ledger")],
            &["credential"],
        );
    }

    #[test]
    fn a_component_with_an_extra_export_is_refused() {
        refused_for_its_own(
            EXTRA_EXPORT,
            &[
                "which the world does not name",
                &imports::import_of("back-door"),
            ],
            &["credential"],
        );
    }

    #[test]
    fn a_component_with_no_site_is_refused() {
        // The world asks both exports, so its sentence names both.
        refused_for_its_own(
            NO_EXPORT,
            &[
                "exports no",
                &imports::import_of("credential"),
                &imports::import_of("site"),
            ],
            &[],
        );
    }

    #[test]
    fn a_component_missing_a_function_of_the_site_is_refused() {
        // The site's name, as a component of an older world exports it,
        // without one of the world's functions.
        let text = of_the_world_without("\"realms\" (func");
        refused_naming(
            &text,
            &["exports", &imports::import_of("site"), "without", "realms"],
        );
    }

    #[test]
    fn a_component_of_3_0_0_is_held_to_the_world_as_3_0_0_gave_it() {
        assert!(OF_THE_WORLD_3_0_0.contains(&imports::import_at("site", "3.0.0")));
        checked(OF_THE_WORLD_3_0_0).expect("a component of the older minor passes");
        // What it had stays owed: without one of its functions it is refused.
        let lines: Vec<&str> = (OF_THE_WORLD_3_0_0.lines())
            .filter(|l| !l.contains("\"[method]code-host.remote\" (func"))
            .collect();
        assert_eq!(lines.len() + 1, OF_THE_WORLD_3_0_0.lines().count());
        let why = checked(&lines.join("\n")).expect_err("a function of 3.0.0 is missing");
        assert_eq!(why.code(), 2, "{why:?}");
        for name in [
            &imports::import_at("site", "3.0.0"),
            "without",
            "code-host.remote",
        ] {
            assert!(why.text().contains(name), "{why:?} does not name {name}");
        }
    }

    #[test]
    fn a_component_of_3_1_0_without_what_3_1_0_added_is_refused() {
        let text = of_the_world_without("\"[method]runs.list-runs\" (func");
        refused_naming(
            &text,
            &[
                "exports",
                &imports::import_of("site"),
                "without",
                "runs.list-runs",
            ],
        );
    }

    #[test]
    fn a_component_whose_http_import_is_mistyped_is_refused() {
        let text = http_import_mistyped();
        refused_naming(&text, &["imports", &imports::import_of("http"), "log"]);
    }

    #[test]
    fn a_component_whose_site_export_is_empty_is_refused() {
        // The credential export stands whole, so the emptiness of the site
        // is the one thing the refusal names.
        refused_for_its_own(
            SITE_EXPORT_EMPTY,
            &["exports", &imports::import_of("site"), "without", "realms"],
            &["credential"],
        );
    }

    #[test]
    fn bytes_that_are_no_component_do_not_read() {
        let why = check(&root(), b"not a component").expect_err("no component");
        assert_eq!(why.code(), 1, "{why:?}");
    }

    #[test]
    fn the_world_is_the_one_the_import_check_holds() {
        let (imported, exported) = world_of(&root().join(WIT)).unwrap();
        let mut allowed = imports::WORLD.to_vec();
        allowed.sort_unstable();
        assert_eq!(imported, allowed);
        assert_eq!(exported, ["credential", "site"]);
    }

    /// The adapter's WIT under a root of its own, with `from` written as
    /// `to` in adapter.wit.
    fn bent(from: &str, to: &str) -> tehas_core::testdir::TestDir {
        let d = tehas_core::testdir::TestDir::new("adapter-component");
        std::fs::create_dir_all(d.join(WIT)).unwrap();
        for e in std::fs::read_dir(root().join(WIT)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "wit") {
                let mut text = std::fs::read_to_string(&p).unwrap();
                if p.file_name().unwrap() == "adapter.wit" {
                    assert_eq!(text.matches(from).count(), 1, "{from}");
                    text = text.replace(from, to);
                }
                std::fs::write(d.join(WIT).join(p.file_name().unwrap()), text).unwrap();
            }
        }
        d
    }

    #[test]
    fn a_world_the_import_check_does_not_hold_approves_no_component() {
        // A world with no http: the site goes too, since the site's sinks
        // name http's request and the world would import it again.
        let d = bent(
            "world adapter {\n  import outcome;\n  import http;\n  import log;\n  import blobs;\n  export site;\n  export credential;\n}",
            "world adapter {\n  import outcome;\n  import log;\n}",
        );
        let (imported, _) = world_of(&d.join(WIT)).unwrap();
        assert_eq!(imported, ["log", "outcome"]);
        let why = checked_in(&d, OF_THE_WORLD).expect_err("a world with no http");
        assert_eq!(why.code(), 2, "{why:?}");
        assert!(
            why.text().contains("the host's import check allows"),
            "{why:?}"
        );
        // A world that imports one more than the check allows.
        let d = bent(
            "world adapter {\n  import outcome;\n",
            "interface ledger {\n  spend: func();\n}\n\nworld adapter {\n  import ledger;\n  import outcome;\n",
        );
        let why = checked_in(&d, OF_THE_WORLD).expect_err("a world that imports more");
        assert_eq!(why.code(), 2, "{why:?}");
        assert!(why.text().contains("ledger"), "{why:?}");
    }

    #[test]
    fn a_site_function_of_another_type_is_refused() {
        // The world's realms bent to answer strings: the component's
        // realms, of the world before it, answers another type.
        let d = bent(
            "realms: func() -> list<realm>;",
            "realms: func() -> list<string>;",
        );
        let why = checked_in(&d, OF_THE_WORLD).expect_err("realms of another type");
        assert_eq!(why.code(), 2, "{why:?}");
        assert!(
            why.text()
                .contains("whose realms is not of the world's type"),
            "{why:?}"
        );
    }

    #[test]
    fn a_world_that_does_not_resolve_does_not_read() {
        let d = tehas_core::testdir::TestDir::new("adapter-component");
        let why = checked_in(&d, OF_THE_WORLD).expect_err("no world");
        assert_eq!(why.code(), 1, "{why:?}");
    }

    /// A package of `files` with its index, beside the component unpacked
    /// from it, as the gates lay them, and a root whose one default entry
    /// names the package and the dist hash that `hash` draws of it: the
    /// root, and the component's path.
    fn laid(
        files: &[(&str, &[u8])],
        hash: impl Fn(&[(String, Vec<u8>)], &str) -> String,
    ) -> (tehas_core::testdir::TestDir, PathBuf) {
        let d = tehas_core::testdir::TestDir::new("adapter-package");
        let index: String = files
            .iter()
            .map(|(name, bytes)| format!("{}  {name}\n", tehas_core::sum::sha256_hex(bytes)))
            .collect();
        let at = d.join("package");
        for (name, bytes) in files
            .iter()
            .copied()
            .chain([("tehas-package.sha256", index.as_bytes())])
        {
            let to = at.join(name);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, bytes).unwrap();
        }
        let packed = std::process::Command::new("tar")
            .arg("-czf")
            .arg(at.join("github-v1.2.3.plugin.tgz"))
            .arg("-C")
            .arg(&at)
            .args(["dist", "tehas-package.sha256", "tehas-plugin.json"])
            .status()
            .unwrap();
        assert!(packed.success());
        let dist: Vec<(String, Vec<u8>)> = files
            .iter()
            .filter(|(name, _)| name.starts_with("dist/"))
            .map(|(name, bytes)| (name.to_string(), bytes.to_vec()))
            .collect();
        let mut defaults: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root().join(DEFAULTS)).unwrap()).unwrap();
        defaults["entries"][0]["entry"]["version"] = "1.2.3".into();
        defaults["entries"][0]["entry"]["dist_sha256"] = hash(&dist, &index).into();
        std::fs::create_dir_all(d.join("root/api")).unwrap();
        std::fs::write(d.join("root").join(DEFAULTS), defaults.to_string()).unwrap();
        let component = at.join(COMPONENT);
        (d, component)
    }

    const PACKAGE: [(&str, &[u8]); 3] = [
        ("dist/routes.json", b"{}\n"),
        (COMPONENT, b"the component\n"),
        ("tehas-plugin.json", b"{\"name\":\"github\"}\n"),
    ];

    #[test]
    fn a_package_stands_beside_its_component_by_the_hash_of_its_dist() {
        let (d, component) = laid(&PACKAGE, |dist, _| tehas_core::plugin::dist::sha256(dist));
        packages(&d.join("root"), &component).expect("the entry names the dist");
    }

    #[test]
    fn an_entry_of_the_hash_of_the_package_index_is_refused() {
        let (d, component) = laid(&PACKAGE, |_, index| {
            tehas_core::sum::sha256_hex(index.as_bytes())
        });
        let why = packages(&d.join("root"), &component).expect_err("the index is not the dist");
        assert_eq!(why.code(), 2, "{why:?}");
        assert!(why.text().contains("does not match the entry's"), "{why:?}");
    }

    #[test]
    fn a_component_with_no_package_beside_it_asks_for_none() {
        let (d, component) = laid(&PACKAGE, |_, _| "0".repeat(64));
        std::fs::remove_file(d.join("package/github-v1.2.3.plugin.tgz")).unwrap();
        packages(&d.join("root"), &component).expect("no package to hold");
        packages(&d.join("root"), &d.join("adapter.wasm")).expect("a component on its own");
    }

    /// The two gates lay the package where `packages` looks for it, so the
    /// release's own entry is held to the published package at every gate.
    #[test]
    fn the_gates_keep_the_package_beside_the_component_they_hold() {
        for workflow in ["verify.yml", "release-gate.yml"] {
            let text =
                std::fs::read_to_string(root().join(".github/workflows").join(workflow)).unwrap();
            for line in [
                "tgz=$dir/github-$tag.plugin.tgz\n",
                "tar -xzf \"$tgz\" -C \"$dir\" --no-same-owner dist/wasm/adapter.wasm dist/routes.json dist/operations.json\n",
                "adapter-component --root . --component \"$dir/dist/wasm/adapter.wasm\" \\\n            --routes \"$dir/dist/routes.json\" --operations \"$dir/dist/operations.json\"\n",
            ] {
                assert!(text.contains(line), "{workflow}: {line}");
            }
        }
    }
}
