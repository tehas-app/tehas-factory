//! The laws of the plugins' world, `api/wit/plugin.wit`
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, part 5, and the
//! floating file's part 5): its name and version, its major against the
//! manifest's, no 64-bit integers, one closed error, and its functions
//! against `api/wit/functions.txt`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use wit_parser::{
    Function, FunctionKind, Handle, InterfaceId, PackageId, Resolve, Type, TypeDefKind, TypeId,
    WorldId, WorldItem,
};

/// The error cases, closed: a driver's JS catches them by name.
const ERRORS: [&str; 7] = [
    "not-granted",
    "refused",
    "missing",
    "budget",
    "too-large",
    "timeout",
    "unavailable",
];

fn api() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api")
}

struct World {
    resolve: Resolve,
    package: PackageId,
}

fn world() -> World {
    let mut resolve = Resolve::new();
    let (package, _) = resolve
        .push_dir(api().join("wit"))
        .unwrap_or_else(|e| panic!("api/wit does not resolve: {e:?}"));
    World { resolve, package }
}

/// A world from text, to show what the laws see.
fn world_of(wit: &str) -> World {
    let mut resolve = Resolve::new();
    let package = resolve
        .push_str("test.wit", wit)
        .unwrap_or_else(|e| panic!("the WIT does not resolve: {e:?}"));
    World { resolve, package }
}

impl World {
    fn plugin(&self) -> WorldId {
        self.resolve
            .select_world(&[self.package], Some("plugin"))
            .expect("api/wit has no world plugin")
    }

    fn items(&self, export: bool) -> impl Iterator<Item = &WorldItem> {
        let world = &self.resolve.worlds[self.plugin()];
        let items = if export {
            &world.exports
        } else {
            &world.imports
        };
        items.values()
    }

    fn interfaces(&self, export: bool) -> Vec<InterfaceId> {
        self.items(export)
            .filter_map(|item| match item {
                WorldItem::Interface { id, .. } => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// `<interface>.<function>`, `<interface>.<resource>.<method>`, or
    /// `<function>` for one the world itself imports or exports.
    fn functions(&self, export: bool) -> Vec<(String, &Function)> {
        let mut out = Vec::new();
        for item in self.items(export) {
            let id = match item {
                WorldItem::Interface { id, .. } => *id,
                WorldItem::Function(f) => {
                    out.push((f.name.clone(), f));
                    continue;
                }
                WorldItem::Type { .. } => continue,
            };
            let iface = &self.resolve.interfaces[id];
            let name = iface.name.clone().expect("a named interface");
            for f in iface.functions.values() {
                let full = match f.kind {
                    FunctionKind::Freestanding => format!("{name}.{}", f.name),
                    _ => {
                        let owner = f.kind.resource().expect("a resource's function");
                        let resource = self.resolve.types[owner].name.clone().expect("named");
                        format!("{name}.{resource}.{}", f.item_name())
                    }
                };
                out.push((full, f));
            }
        }
        out
    }

    /// The one `error` the imports name, each `use` of it followed home.
    fn error(&self) -> TypeId {
        let types: BTreeSet<TypeId> = self
            .interfaces(false)
            .into_iter()
            .filter_map(|id| self.resolve.interfaces[id].types.get("error"))
            .map(|id| dealias(&self.resolve, *id))
            .collect();
        assert_eq!(types.len(), 1, "the imports name one `error`: {types:?}");
        types.into_iter().next().unwrap()
    }
}

fn names(found: Vec<(String, &Function)>) -> Vec<String> {
    found.into_iter().map(|(n, _)| n).collect()
}

#[test]
fn the_laws_see_the_world_s_own_functions() {
    let w = world_of(
        "package test:laws;
         world plugin {
           import now: func() -> u32;
           export run: func(ctx: string) -> string;
         }",
    );
    assert_eq!(names(w.functions(false)), ["now"]);
    assert_eq!(names(w.functions(true)), ["run"]);
}

#[test]
fn the_package_is_tehas_plugin_2_0_0_with_the_world_plugin() {
    let w = world();
    let name = &w.resolve.packages[w.package].name;
    let version = name.version.as_ref().map(ToString::to_string);
    assert_eq!(
        (
            name.namespace.as_str(),
            name.name.as_str(),
            version.as_deref()
        ),
        ("tehas", "plugin", Some("2.0.0"))
    );
    w.plugin();
}

#[derive(Deserialize)]
struct Schema {
    properties: Properties,
}

#[derive(Deserialize)]
struct Properties {
    plugin: Const,
}

#[derive(Deserialize)]
struct Const {
    #[serde(rename = "const")]
    value: u64,
}

#[test]
fn the_major_is_the_manifest_s_plugin() {
    let text = fs::read_to_string(api().join("plugin-manifest.schema.json")).unwrap();
    let schema: Schema = serde_json::from_str(&text).unwrap();
    let w = world();
    let version = w.resolve.packages[w.package]
        .name
        .version
        .clone()
        .expect("a versioned package");
    assert_eq!(version.major, schema.properties.plugin.value);
}

/// Every type a type definition holds directly. A held definition is itself
/// one of `resolve.types`, so walking them all reaches every type.
fn held(kind: &TypeDefKind) -> Vec<Type> {
    match kind {
        TypeDefKind::Record(r) => r.fields.iter().map(|f| f.ty).collect(),
        TypeDefKind::Tuple(t) => t.types.clone(),
        TypeDefKind::Variant(v) => v.cases.iter().filter_map(|c| c.ty).collect(),
        TypeDefKind::Result(r) => r.ok.into_iter().chain(r.err).collect(),
        TypeDefKind::Option(t) | TypeDefKind::List(t) | TypeDefKind::Type(t) => vec![*t],
        TypeDefKind::FixedLengthList(t, _) => vec![*t],
        TypeDefKind::Map(k, v) => vec![*k, *v],
        TypeDefKind::Future(t) | TypeDefKind::Stream(t) => t.iter().copied().collect(),
        TypeDefKind::Handle(Handle::Own(id) | Handle::Borrow(id)) => vec![Type::Id(*id)],
        TypeDefKind::Resource | TypeDefKind::Flags(_) | TypeDefKind::Enum(_) => vec![],
        TypeDefKind::Unknown => panic!("an unresolved type"),
    }
}

#[test]
fn no_type_is_a_64_bit_integer() {
    // jco maps them to bigint (part 5): sizes, counts and times are u32 or f64.
    let w = world();
    let mut found = Vec::new();
    for (_, def) in w.resolve.types.iter() {
        let at = def.name.clone().unwrap_or_else(|| def.kind.as_str().into());
        found.extend(held(&def.kind).into_iter().map(|t| (at.clone(), t)));
    }
    for (name, f) in w.functions(false).into_iter().chain(w.functions(true)) {
        found.extend(f.params.iter().map(|p| (name.clone(), p.ty)));
        found.extend(f.result.iter().map(|t| (name.clone(), *t)));
    }
    let wide: Vec<String> = found
        .into_iter()
        .filter(|(_, t)| matches!(t, Type::U64 | Type::S64))
        .map(|(at, _)| at)
        .collect();
    assert!(wide.is_empty(), "64-bit integers in {wide:?}");
}

#[test]
fn the_imported_functions_are_those_of_functions_txt() {
    let text = fs::read_to_string(api().join("wit/functions.txt")).unwrap();
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let odd: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| l.contains(|c: char| c.is_whitespace() || c == '#'))
        .collect();
    assert!(
        odd.is_empty(),
        "a line of functions.txt is one name: {odd:?}"
    );
    let listed: BTreeSet<&str> = lines.iter().copied().collect();
    assert_eq!(
        listed.len(),
        lines.len(),
        "functions.txt names a function twice"
    );
    let w = world();
    let found: BTreeSet<String> = w.functions(false).into_iter().map(|(n, _)| n).collect();
    let found: BTreeSet<&str> = found.iter().map(String::as_str).collect();
    assert_eq!(
        found, listed,
        "the world's imports against api/wit/functions.txt"
    );
}

#[test]
fn a_driver_exports_run_alone() {
    let w = world();
    let found: Vec<String> = w.functions(true).into_iter().map(|(n, _)| n).collect();
    assert_eq!(found, ["driver.run"]);
}

#[test]
fn the_error_is_closed() {
    let w = world();
    let TypeDefKind::Variant(v) = &w.resolve.types[w.error()].kind else {
        panic!("`error` is a variant");
    };
    let cases: Vec<&str> = v.cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(cases, ERRORS);
}

#[test]
fn every_error_case_says_when_it_is_returned() {
    let w = world();
    let TypeDefKind::Variant(v) = &w.resolve.types[w.error()].kind else {
        panic!("`error` is a variant");
    };
    let bare: Vec<&str> = v
        .cases
        .iter()
        .filter(|c| {
            c.docs
                .contents
                .as_deref()
                .is_none_or(|d| d.trim().is_empty())
        })
        .map(|c| c.name.as_str())
        .collect();
    assert!(bare.is_empty(), "error cases with no doc comment: {bare:?}");
}

#[test]
fn every_function_but_log_fails_with_the_error() {
    let w = world();
    let error = w.error();
    let mut wrong = Vec::new();
    for (name, f) in w.functions(false).into_iter().chain(w.functions(true)) {
        if name == "log.log" {
            assert!(f.result.is_none(), "log answers nothing");
            continue;
        }
        let err = match f.result {
            Some(Type::Id(id)) => match &w.resolve.types[id].kind {
                TypeDefKind::Result(r) => r.err,
                _ => None,
            },
            _ => None,
        };
        if !matches!(err, Some(Type::Id(id)) if dealias(&w.resolve, id) == error) {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "not result<_, error>: {wrong:?}");
}

/// The definition a `use` alias points at.
fn dealias(resolve: &Resolve, mut id: TypeId) -> TypeId {
    while let TypeDefKind::Type(Type::Id(next)) = resolve.types[id].kind {
        id = next;
    }
    id
}
