//! The shapes lists of the two WIT packages, each written by one task from
//! the resolved WIT of its folder: `cargo xtask plugin-shapes --root <dir>`
//! writes api/wit/shapes-2.0.0.txt from api/wit, and `cargo xtask
//! adapter-shapes --root <dir>` writes api/adapter/shapes-3.1.0.txt from
//! api/adapter (the adapter's world with the http, log and blobs it
//! imports). Both are made by the same code, in blocks. A block is a head
//! line and its members, each member a line of its own indented by two
//! spaces, in the WIT's order: the package and its interfaces; each
//! interface and its items (each type, each use of another interface's
//! type, each function's signature); each record, variant, enum and flags
//! type and its members (a record's field, a variant's case, an enum's or a
//! flag's name); each world's imports and its exports.
//!
//! A head ends in the law of its block, which the list keeps:
//!
//! - `closed`: the members are exactly the listed ones, in their order.
//!   Every record, variant and flags type, every enum with no `unknown`
//!   case, every interface a world exports and every world's exports. A
//!   member added, taken out, changed or moved breaks a component built
//!   before it.
//! - `appends`: the listed members come first, in their order, and new
//!   members may follow them. An enum with an `unknown` case, which its
//!   readers already see later cases as.
//! - `grows`: the listed members stay, in their order, and new members may
//!   join them. The package's interfaces, every interface the worlds only
//!   import and every world's imports: an import is linked by its name, so
//!   one more breaks no component built before it.
//!
//! The law over the list: every listed block is still made by the WIT,
//! head for head, and its members keep its law. The drift test holds the
//! committed list to what the WIT makes now: until 2.1.0 the list is
//! written again freely, and from 2.1.0 the WIT changes only as the laws
//! allow, so the law alone holds the frozen blocks.
//!
//! A minor of the adapter's world keeps the list of the minor before it
//! beside its own, never written again (api/adapter/shapes-3.0.0.txt), and
//! the law of a minor holds it: a minor only adds. Every block of the
//! older list is still made and keeps its own law, save that an interface
//! a world exports may gain members (a function, a resource and its
//! methods, the use of a type); every member the older list holds stays,
//! as it was and in its order. A changed or removed member fails, and so
//! does a field or case added to a closed type.

use std::collections::BTreeSet;
use std::path::Path;

use wit_parser::{
    Function, FunctionKind, Handle, Resolve, Type, TypeDefKind, TypeId, TypeOwner, WorldItem,
};

/// A package whose shapes are listed: the folder of its WIT and its list,
/// under the root, and the first lines of the list, which name the package
/// and the task that writes it.
pub struct Package {
    wit: &'static str,
    out: &'static str,
    intro: &'static str,
}

/// The plugins' package, `tehas:plugin`.
pub const PLUGIN: Package = Package {
    wit: "api/wit",
    out: "api/wit/shapes-2.0.0.txt",
    intro: "\
# The shapes of the plugins' WIT package, written by
# `cargo xtask plugin-shapes --root .` from api/wit. Do not edit: change the
",
};

/// The adapter's package, `tehas:adapter`: its world and the interfaces
/// it imports, resolved together.
pub const ADAPTER: Package = Package {
    wit: "api/adapter",
    out: "api/adapter/shapes-3.1.0.txt",
    intro: "\
# The shapes of the adapter's WIT package, written by
# `cargo xtask adapter-shapes --root .` from api/adapter. Do not edit: change the
",
};

/// The rest of every list's header, after its package's first lines.
const HEADER: &str = "\
# WIT and run it again. In blocks: a head line and its members, each
# indented by two spaces, in the WIT's order. A head ends in its block's
# law. closed: the members are exactly these, in this order. appends: these
# come first, in this order, and new ones may follow. grows: these stay, in
# this order, and new ones may join. A law holds every block here to the
# WIT: a block the WIT no longer makes, or whose members break its law,
# fails it.
";

/// The law of a block, the last word of its head.
const CLOSED: &str = "closed";
const APPENDS: &str = "appends";
const GROWS: &str = "grows";

/// A head line and its members, in the WIT's order.
#[derive(Debug, PartialEq)]
struct Block {
    head: String,
    members: Vec<String>,
}

impl Block {
    fn new(head: String, law: &str) -> Block {
        Block {
            head: format!("{head}, {law}"),
            members: Vec::new(),
        }
    }
}

/// The shapes of the WIT under `dir`, in the WIT's order.
fn shapes_of(dir: &Path) -> Result<Vec<Block>, String> {
    let at = |e: String| format!("{}: {e}", dir.display());
    let mut resolve = Resolve::default();
    let (package, _) = resolve.push_dir(dir).map_err(|e| at(format!("{e:#}")))?;
    let r = &resolve;
    let p = &r.packages[package];
    let exported: BTreeSet<_> = p
        .worlds
        .values()
        .flat_map(|&w| r.worlds[w].exports.values())
        .filter_map(|item| match item {
            WorldItem::Interface { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    let mut top = Block::new(format!("package {}", p.name), GROWS);
    top.members = p
        .interfaces
        .keys()
        .map(|n| format!("interface {n}"))
        .collect();
    let mut out = vec![top];
    for (name, &id) in &p.interfaces {
        let law = if exported.contains(&id) {
            CLOSED
        } else {
            GROWS
        };
        let mut face_block = Block::new(format!("interface {name}"), law);
        let mut types = Vec::new();
        let face = &r.interfaces[id];
        for (t, &tid) in &face.types {
            let at = format!("{name}.{t}");
            let (line, block) = match &r.types[tid].kind {
                TypeDefKind::Record(rec) => {
                    let line = format!("{at} record");
                    let mut b = Block::new(line.clone(), CLOSED);
                    b.members = rec
                        .fields
                        .iter()
                        .map(|f| format!("{at}.{}: {}", f.name, ty(r, &f.ty)))
                        .collect();
                    (line, Some(b))
                }
                TypeDefKind::Variant(v) => {
                    let line = format!("{at} variant");
                    let mut b = Block::new(line.clone(), CLOSED);
                    b.members = v
                        .cases
                        .iter()
                        .map(|c| match &c.ty {
                            Some(x) => format!("{at}.{}({})", c.name, ty(r, x)),
                            None => format!("{at}.{}", c.name),
                        })
                        .collect();
                    (line, Some(b))
                }
                TypeDefKind::Enum(e) => {
                    let line = format!("{at} enum");
                    let open = e.cases.iter().any(|c| c.name == "unknown");
                    let mut b = Block::new(line.clone(), if open { APPENDS } else { CLOSED });
                    b.members = e.cases.iter().map(|c| format!("{at}.{}", c.name)).collect();
                    (line, Some(b))
                }
                TypeDefKind::Flags(f) => {
                    let line = format!("{at} flags");
                    let mut b = Block::new(line.clone(), CLOSED);
                    b.members = f.flags.iter().map(|c| format!("{at}.{}", c.name)).collect();
                    (line, Some(b))
                }
                TypeDefKind::Resource => (format!("{at} resource"), None),
                TypeDefKind::Type(x) => (format!("{at} = {}", ty(r, x)), None),
                _ => (format!("{at} = {}", anonymous(r, tid)), None),
            };
            face_block.members.push(line);
            types.extend(block);
        }
        for f in face.functions.values() {
            face_block
                .members
                .push(format!("{name}.{}", function(r, f)));
        }
        out.push(face_block);
        out.extend(types);
    }
    for (name, &id) in &p.worlds {
        let w = &r.worlds[id];
        for (way, law, items) in [
            ("imports", GROWS, &w.imports),
            ("exports", CLOSED, &w.exports),
        ] {
            let mut b = Block::new(format!("world {name} {way}"), law);
            b.members = items
                .values()
                .map(|item| match item {
                    WorldItem::Interface { id, .. } => {
                        r.interfaces[*id].name.clone().unwrap_or_default()
                    }
                    WorldItem::Function(f) => function(r, f),
                    WorldItem::Type { id, .. } => r.types[*id].name.clone().unwrap_or_default(),
                })
                .collect();
            out.push(b);
        }
    }
    Ok(out)
}

/// A function's name and signature, a resource's methods under it.
fn function(r: &Resolve, f: &Function) -> String {
    let kind = match f.kind {
        FunctionKind::Method(_) | FunctionKind::AsyncMethod(_) => "method",
        FunctionKind::Static(_) | FunctionKind::AsyncStatic(_) => "static",
        FunctionKind::Constructor(_) => "constructor",
        FunctionKind::Freestanding | FunctionKind::AsyncFreestanding => "func",
    };
    let owner = match f.kind {
        FunctionKind::Method(t)
        | FunctionKind::AsyncMethod(t)
        | FunctionKind::Static(t)
        | FunctionKind::AsyncStatic(t)
        | FunctionKind::Constructor(t) => {
            format!("{}.", r.types[t].name.clone().unwrap_or_default())
        }
        FunctionKind::Freestanding | FunctionKind::AsyncFreestanding => String::new(),
    };
    let params: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name, ty(r, &p.ty)))
        .collect();
    let result = f
        .result
        .as_ref()
        .map(|x| format!(" -> {}", ty(r, x)))
        .unwrap_or_default();
    format!(
        "{owner}{}: {kind}({}){result}",
        f.item_name(),
        params.join(", ")
    )
}

/// A type as a shape names it: a named type by its interface and name, an
/// unnamed one by what it is.
fn ty(r: &Resolve, t: &Type) -> String {
    match t {
        Type::Bool => "bool".into(),
        Type::U8 => "u8".into(),
        Type::U16 => "u16".into(),
        Type::U32 => "u32".into(),
        Type::U64 => "u64".into(),
        Type::S8 => "s8".into(),
        Type::S16 => "s16".into(),
        Type::S32 => "s32".into(),
        Type::S64 => "s64".into(),
        Type::F32 => "f32".into(),
        Type::F64 => "f64".into(),
        Type::Char => "char".into(),
        Type::String => "string".into(),
        Type::ErrorContext => "error-context".into(),
        Type::Id(id) => match &r.types[*id].name {
            Some(name) => match r.types[*id].owner {
                TypeOwner::Interface(i) => {
                    format!(
                        "{}.{name}",
                        r.interfaces[i].name.clone().unwrap_or_default()
                    )
                }
                TypeOwner::World(w) => format!("{}.{name}", r.worlds[w].name),
                TypeOwner::None => name.clone(),
            },
            None => anonymous(r, *id),
        },
    }
}

/// A type with no name of its own, by what it is.
fn anonymous(r: &Resolve, id: TypeId) -> String {
    let or = |x: &Option<Type>| x.as_ref().map_or("_".to_string(), |x| ty(r, x));
    match &r.types[id].kind {
        TypeDefKind::List(x) => format!("list<{}>", ty(r, x)),
        TypeDefKind::FixedLengthList(x, n) => format!("list<{}, {n}>", ty(r, x)),
        TypeDefKind::Map(k, v) => format!("map<{}, {}>", ty(r, k), ty(r, v)),
        TypeDefKind::Option(x) => format!("option<{}>", ty(r, x)),
        TypeDefKind::Result(x) => format!("result<{}, {}>", or(&x.ok), or(&x.err)),
        TypeDefKind::Tuple(x) => format!(
            "tuple<{}>",
            x.types
                .iter()
                .map(|t| ty(r, t))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypeDefKind::Handle(Handle::Own(t)) => format!("own<{}>", ty(r, &Type::Id(*t))),
        TypeDefKind::Handle(Handle::Borrow(t)) => format!("borrow<{}>", ty(r, &Type::Id(*t))),
        TypeDefKind::Future(x) => format!("future<{}>", or(x)),
        TypeDefKind::Stream(x) => format!("stream<{}>", or(x)),
        TypeDefKind::Type(x) => ty(r, x),
        other => format!("{other:?}"),
    }
}

/// The text of `package`'s list for the WIT under `dir`.
fn text_of(package: &Package, dir: &Path) -> Result<String, String> {
    let mut out = format!("{}{HEADER}", package.intro);
    for b in shapes_of(dir)? {
        out.push_str(&b.head);
        out.push('\n');
        for m in &b.members {
            out.push_str("  ");
            out.push_str(m);
            out.push('\n');
        }
    }
    Ok(out)
}

/// The blocks of a list, without its comments. A member before any head
/// is a block with an empty head, which no WIT makes.
#[cfg(test)]
fn listed(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        match line.strip_prefix("  ") {
            Some(member) => match out.last_mut() {
                Some(b) => b.members.push(member.to_string()),
                None => out.push(Block {
                    head: String::new(),
                    members: vec![member.to_string()],
                }),
            },
            None => out.push(Block {
                head: line.to_string(),
                members: Vec::new(),
            }),
        }
    }
    out
}

/// Whether `was` keeps its order inside `now`, with lines joining
/// anywhere.
#[cfg(test)]
fn kept_in(was: &[String], now: &[String]) -> bool {
    let mut now = now.iter();
    was.iter().all(|w| now.any(|n| n == w))
}

/// The law: the heads of the listed blocks of `text` that the WIT under
/// `dir` no longer makes, or whose members break the block's law, in the
/// list's order. None is the law kept.
#[cfg(test)]
pub fn missing(text: &str, dir: &Path) -> Result<Vec<String>, String> {
    broken(text, dir, false)
}

/// The law of a minor: the heads of the blocks of `text`, the older
/// minor's list, that the WIT under `dir` no longer makes or whose members
/// break the law of a minor, in the list's order. The package is matched
/// by its name, its version being the one thing a minor changes in it.
#[cfg(test)]
pub fn not_added(text: &str, dir: &Path) -> Result<Vec<String>, String> {
    broken(text, dir, true)
}

/// The listed blocks of `text` that break their law over the WIT under
/// `dir`; with `minor`, the law of a minor.
#[cfg(test)]
fn broken(text: &str, dir: &Path, minor: bool) -> Result<Vec<String>, String> {
    let now = shapes_of(dir)?;
    let package = |head: &str| head.starts_with("package ");
    Ok(listed(text)
        .into_iter()
        .filter(|was| {
            let Some(is) = now
                .iter()
                .find(|b| b.head == was.head || (minor && package(&b.head) && package(&was.head)))
            else {
                return true;
            };
            let law = was.head.rsplit(", ").next();
            if minor && law != is.head.rsplit(", ").next() {
                return true;
            }
            let kept = match law {
                Some(CLOSED) if minor && was.head.starts_with("interface ") => {
                    kept_in(&was.members, &is.members)
                }
                Some(CLOSED) => is.members == was.members,
                Some(APPENDS) => is.members.starts_with(&was.members),
                Some(GROWS) => kept_in(&was.members, &is.members),
                _ => false,
            };
            !kept
        })
        .map(|b| b.head)
        .collect())
}

/// `cargo xtask plugin-shapes --root <dir>` and `cargo xtask adapter-shapes
/// --root <dir>`: writes `package`'s list under `<dir>`.
pub fn write(package: &Package, root: &Path) -> Result<(), String> {
    let text = text_of(package, &root.join(package.wit))?;
    let out = root.join(package.out);
    std::fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// `package`'s committed list.
    fn committed_of(package: &Package) -> String {
        std::fs::read_to_string(root().join(package.out)).unwrap_or_default()
    }

    fn committed() -> String {
        committed_of(&PLUGIN)
    }

    /// The WIT of `package` copied to a folder of its own, with every
    /// `from` written as `to`, file by file; each `from` is in its file
    /// once.
    fn bent_in(package: &Package, changes: &[(&str, &str, &str)]) -> tehas_core::testdir::TestDir {
        let d = tehas_core::testdir::TestDir::new("shapes");
        for e in std::fs::read_dir(root().join(package.wit)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "wit") {
                let mut text = std::fs::read_to_string(&p).unwrap();
                for (file, from, to) in changes {
                    if p.file_name().unwrap() == *file {
                        assert_eq!(text.matches(from).count(), 1, "{from}");
                        text = text.replace(from, to);
                    }
                }
                std::fs::write(d.join(p.file_name().unwrap()), text).unwrap();
            }
        }
        d
    }

    /// The WIT of api/wit copied to a folder of its own, with `from`
    /// written as `to` in the file `file`.
    fn bent(file: &str, from: &str, to: &str) -> tehas_core::testdir::TestDir {
        bent_in(&PLUGIN, &[(file, from, to)])
    }

    /// The WIT with every `from` written as `to`, file by file.
    fn bent_all(changes: &[(&str, &str, &str)]) -> tehas_core::testdir::TestDir {
        bent_in(&PLUGIN, changes)
    }

    #[test]
    fn the_committed_list_is_what_plugin_shapes_writes() {
        let want = text_of(&PLUGIN, &root().join(PLUGIN.wit)).unwrap();
        assert!(
            committed() == want,
            "{} is not what api/wit makes: run `cargo xtask plugin-shapes --root .` and commit it",
            PLUGIN.out
        );
    }

    #[test]
    fn every_listed_block_is_one_the_wit_makes() {
        let gone = missing(&committed(), &root().join(PLUGIN.wit)).unwrap();
        assert_eq!(gone, Vec::<String>::new());
    }

    #[test]
    fn the_list_names_each_block_with_its_law_and_members() {
        let text = committed();
        let blocks = listed(&text);
        let block = |head: &str| {
            blocks
                .iter()
                .find(|b| b.head == head)
                .unwrap_or_else(|| panic!("{head}"))
                .members
                .clone()
        };
        assert!(blocks[0].head.starts_with("package "), "{}", blocks[0].head);
        assert!(blocks[0].head.ends_with(", grows"), "{}", blocks[0].head);
        assert_eq!(
            block("fs.entry record, closed"),
            ["fs.entry.path: string", "fs.entry.kind: fs.kind"]
        );
        assert_eq!(
            block("fs.file-stat record, closed"),
            [
                "fs.file-stat.kind: fs.kind",
                "fs.file-stat.size: f64",
                "fs.file-stat.mtime-ms: f64"
            ]
        );
        assert_eq!(
            block("fs.kind enum, closed"),
            ["fs.kind.file", "fs.kind.dir", "fs.kind.other"]
        );
        assert!(
            block("types.error variant, closed").contains(&"types.error.refused(string)".into())
        );
        assert_eq!(
            block("interface driver, closed"),
            [
                "driver.error = types.error",
                "driver.run: func(ctx: string) -> result<string, driver.error>"
            ]
        );
        assert!(block("interface tests, closed").contains(&"tests.case record".into()));
        let fs = block("interface fs, grows");
        assert!(fs.contains(&"fs.error = types.error".into()), "{fs:?}");
        assert!(fs.contains(&"fs.entry record".into()), "{fs:?}");
        assert!(block("interface wasm, grows").contains(&"wasm.module.copy-out: method(self: borrow<wasm.module>, offset: u32, len: u32) -> result<list<u8>, wasm.error>".into()));
        assert!(block("interface fake, grows").contains(&"fake.reset: func()".into()));
        assert_eq!(block("world plugin exports, closed"), ["driver"]);
        assert_eq!(
            block("world plugin-test exports, closed"),
            ["tests", "driver"]
        );
        assert!(block("world plugin imports, grows").contains(&"wasm".into()));
        assert!(block("world plugin-test imports, grows").contains(&"fake".into()));
    }

    #[test]
    fn swapped_fields_of_a_record_fail_the_law() {
        let d = bent(
            "plugin.wit",
            "  record entry {\n    path: string,\n    kind: kind,\n  }",
            "  record entry {\n    kind: kind,\n    path: string,\n  }",
        );
        assert_eq!(
            missing(&committed(), &d).unwrap(),
            ["fs.entry record, closed"]
        );
    }

    #[test]
    fn a_field_added_to_a_record_fails_the_law() {
        let d = bent(
            "plugin.wit",
            "    mtime-ms: f64,\n",
            "    mtime-ms: f64,\n    mode: u32,\n",
        );
        assert_eq!(
            missing(&committed(), &d).unwrap(),
            ["fs.file-stat record, closed"]
        );
    }

    #[test]
    fn a_function_added_to_an_export_fails_the_law() {
        let d = bent(
            "plugin.wit",
            "interface driver {\n",
            "interface driver {\n  stop: func();\n",
        );
        assert_eq!(
            missing(&committed(), &d).unwrap(),
            ["interface driver, closed"]
        );
    }

    #[test]
    fn a_removed_member_a_moved_case_and_a_grown_world_export_fail_the_law() {
        let d = bent("plugin.wit", "    mtime-ms: f64,\n", "");
        assert_eq!(
            missing(&committed(), &d).unwrap(),
            ["fs.file-stat record, closed"]
        );
        let d = bent(
            "plugin.wit",
            "enum kind { file, dir, other }",
            "enum kind { dir, file, other }",
        );
        assert_eq!(missing(&committed(), &d).unwrap(), ["fs.kind enum, closed"]);
        let d = bent(
            "plugin.wit",
            "  export driver;\n",
            "  export driver;\n  export log;\n",
        );
        assert_eq!(
            missing(&committed(), &d).unwrap(),
            [
                "interface log, grows",
                "world plugin exports, closed",
                "world plugin-test exports, closed"
            ]
        );
    }

    #[test]
    fn a_changed_signature_and_a_dropped_world_item_fail_the_law() {
        let d = bent(
            "plugin.wit",
            "run: func(ctx: string) -> result<string, error>;",
            "run: func(ctx: list<u8>) -> result<string, error>;",
        );
        assert_eq!(
            missing(&committed(), &d).unwrap(),
            ["interface driver, closed"]
        );
        let d = bent(
            "plugin.wit",
            "  read: func(path: string) -> result<list<u8>, error>;",
            "  read: func(path: string, max: u32) -> result<list<u8>, error>;",
        );
        assert_eq!(missing(&committed(), &d).unwrap(), ["interface fs, grows"]);
        let d = bent("plugin.wit", "  import wasm;\n", "");
        let gone = missing(&committed(), &d).unwrap();
        assert!(
            gone.contains(&"world plugin imports, grows".to_string()),
            "{gone:?}"
        );
    }

    #[test]
    fn a_function_added_to_an_import_and_a_world_import_keep_the_law() {
        let d = bent_all(&[
            (
                "plugin.wit",
                "interface log {\n",
                "interface clock {\n  now: func() -> f64;\n}\n\ninterface log {\n  flush: func();\n",
            ),
            ("plugin.wit", "  import log;\n", "  import log;\n  import clock;\n"),
        ]);
        assert_eq!(missing(&committed(), &d).unwrap(), Vec::<String>::new());
        let log = shapes_of(&d).unwrap();
        let log = log
            .iter()
            .find(|b| b.head == "interface log, grows")
            .unwrap();
        assert!(log.members.contains(&"log.flush: func()".to_string()));
    }

    #[test]
    fn an_enum_with_unknown_takes_cases_only_after_its_own() {
        let was = bent(
            "plugin.wit",
            "enum kind { file, dir, other }",
            "enum kind { file, dir, unknown }",
        );
        let text = text_of(&PLUGIN, &was).unwrap();
        assert!(text.contains("\nfs.kind enum, appends\n"), "{text}");
        assert_eq!(missing(&text, &was).unwrap(), Vec::<String>::new());
        let after = bent(
            "plugin.wit",
            "enum kind { file, dir, other }",
            "enum kind { file, dir, unknown, link }",
        );
        assert_eq!(missing(&text, &after).unwrap(), Vec::<String>::new());
        let before = bent(
            "plugin.wit",
            "enum kind { file, dir, other }",
            "enum kind { file, link, dir, unknown }",
        );
        assert_eq!(missing(&text, &before).unwrap(), ["fs.kind enum, appends"]);
    }

    #[test]
    fn a_member_with_no_head_or_a_head_with_no_law_fails_the_law() {
        let dir = root().join(PLUGIN.wit);
        assert_eq!(missing("  fs.kind.file\n", &dir).unwrap(), [""]);
        assert_eq!(
            missing("fs.kind enum\n  fs.kind.file\n", &dir).unwrap(),
            ["fs.kind enum"]
        );
    }

    /// The adapter's list, `api/adapter/shapes-3.1.0.txt`, and the list
    /// of the minor before it, `api/adapter/shapes-3.0.0.txt`.
    mod adapter {
        use super::*;

        fn committed() -> String {
            committed_of(&ADAPTER)
        }

        /// The list of the minor before this one, kept as it was written.
        const BASE: &str = "api/adapter/shapes-3.0.0.txt";

        fn base() -> String {
            std::fs::read_to_string(root().join(BASE)).unwrap()
        }

        #[test]
        fn the_list_names_the_worlds_version() {
            assert_eq!(
                ADAPTER.out,
                format!("api/adapter/shapes-{}.txt", crate::adapter_wit::VERSION)
            );
        }

        #[test]
        fn the_world_only_adds_to_the_list_of_3_0_0() {
            let base = base();
            let package = format!(
                "package {}, grows",
                tehas_core::plugin::manifest::adapter_world("3.0.0")
            );
            assert!(base.contains(&format!("\n{package}\n")), "{package}");
            let broken = not_added(&base, &root().join(ADAPTER.wit)).unwrap();
            assert_eq!(broken, Vec::<String>::new());
            // The same-version law would refuse the site's new members.
            let site = missing(&base, &root().join(ADAPTER.wit)).unwrap();
            assert_eq!(site, [package.as_str(), "interface site, closed"]);
        }

        #[test]
        fn a_removed_member_of_3_0_0_fails_the_law_of_a_minor() {
            for (file, from, head) in [
                (
                    "adapter.wit",
                    "  mark-name: func(mark: mark) -> string;\n",
                    "interface site, closed",
                ),
                (
                    "adapter.wit",
                    "    remote: func(access: access) -> result<git-remote, outcome>;\n",
                    "interface site, closed",
                ),
                (
                    "http.wit",
                    "    origin: string,\n",
                    "http.outbound record, closed",
                ),
                (
                    "log.wit",
                    "  log: func(line: string);\n",
                    "interface log, grows",
                ),
            ] {
                let d = bent(file, from, "");
                assert_eq!(not_added(&base(), &d).unwrap(), [head], "{from}");
            }
        }

        #[test]
        fn a_changed_member_of_3_0_0_fails_the_law_of_a_minor() {
            for (from, to, head) in [
                (
                    "closed-work: func(ask: board-ask, since: at, bound: bound)",
                    "closed-work: func(since: at, ask: board-ask, bound: bound)",
                    "interface site, closed",
                ),
                (
                    "  meter: func() -> list<meter-row>;",
                    "  meter: func() -> list<report>;",
                    "interface site, closed",
                ),
                (
                    "  enum port-name {\n    /// The tickets port.\n    tickets,",
                    "  enum port-name {\n    /// The tickets port.\n    ticket,",
                    "outcome.port-name enum, appends",
                ),
            ] {
                let d = bent("adapter.wit", from, to);
                assert_eq!(not_added(&base(), &d).unwrap(), [head], "{from}");
            }
        }

        #[test]
        fn a_field_or_case_added_to_a_closed_type_of_3_0_0_fails_the_law_of_a_minor() {
            let d = bent(
                "adapter.wit",
                "  record meter-row {\n",
                "  record meter-row {\n    rows: u32,\n",
            );
            assert_eq!(
                not_added(&base(), &d).unwrap(),
                ["outcome.meter-row record, closed"]
            );
            let d = bent(
                "adapter.wit",
                "  enum access {\n",
                "  enum access {\n    clone,\n",
            );
            assert_eq!(
                not_added(&base(), &d).unwrap(),
                ["outcome.access enum, closed"]
            );
        }

        #[test]
        fn a_function_or_resource_added_to_the_site_keeps_the_law_of_a_minor() {
            let d = bent(
                "adapter.wit",
                "  meter: func() -> list<meter-row>;\n",
                "  meter: func() -> list<meter-row>;\n  resource jobs {\n    count: func() -> u32;\n  }\n  ping: func();\n",
            );
            assert_eq!(not_added(&base(), &d).unwrap(), Vec::<String>::new());
            assert_eq!(
                missing(&committed(), &d).unwrap(),
                ["interface site, closed"]
            );
        }

        fn bent(file: &str, from: &str, to: &str) -> tehas_core::testdir::TestDir {
            bent_in(&ADAPTER, &[(file, from, to)])
        }

        #[test]
        fn the_committed_list_is_what_adapter_shapes_writes() {
            let want = text_of(&ADAPTER, &root().join(ADAPTER.wit)).unwrap();
            assert!(
                committed() == want,
                "{} is not what api/adapter makes: run `cargo xtask adapter-shapes --root .` and commit it",
                ADAPTER.out
            );
        }

        #[test]
        fn every_listed_block_is_one_the_wit_makes() {
            let gone = missing(&committed(), &root().join(ADAPTER.wit)).unwrap();
            assert_eq!(gone, Vec::<String>::new());
        }

        #[test]
        fn the_list_holds_the_world_its_imports_and_the_site() {
            let text = committed();
            assert!(
                text.starts_with(ADAPTER.intro),
                "the list names its package and task"
            );
            let blocks = listed(&text);
            let block = |head: &str| {
                blocks
                    .iter()
                    .find(|b| b.head == head)
                    .unwrap_or_else(|| panic!("{head}"))
                    .members
                    .clone()
            };
            // The package by its name and version, whose namespace the
            // label words keep to their one module.
            assert!(blocks[0].head.starts_with("package "), "{}", blocks[0].head);
            assert!(
                blocks[0].head.ends_with(":adapter@3.1.0, grows"),
                "{}",
                blocks[0].head
            );
            assert_eq!(
                block("world adapter imports, grows"),
                ["outcome", "http", "log", "blobs"]
            );
            assert_eq!(
                block("world adapter exports, closed"),
                ["site", "credential"]
            );
            // http as http.wit gives it, log as log.wit gives it.
            assert!(block("interface http, grows").contains(
                &"http.request: func(req: http.outbound) -> result<http.answer, http.error>".into()
            ));
            assert_eq!(
                block("http.outbound record, closed")[..3],
                [
                    "http.outbound.origin: string",
                    "http.outbound.method: string",
                    "http.outbound.path: string"
                ]
            );
            assert_eq!(
                block("interface log, grows"),
                ["log.log: func(line: string)"]
            );
            let site = block("interface site, closed");
            for line in [
                "site.board resource",
                "site.meter: func() -> list<site.meter-row>",
                "site.board.open: static(by: site.actor, caller: site.caller) -> result<own<site.board>, site.outcome>",
                "site.board.closed-work: method(self: borrow<site.board>, ask: site.board-ask, since: site.at, bound: site.bound) -> result<site.whole-tuple-ticket-key-result-work-item-outcome, site.outcome>",
            ] {
                assert!(site.contains(&line.to_string()), "{line}");
            }
        }

        #[test]
        fn a_removed_line_fails_the_law() {
            let d = bent("log.wit", "  log: func(line: string);\n", "");
            assert_eq!(missing(&committed(), &d).unwrap(), ["interface log, grows"]);
            let d = bent(
                "adapter.wit",
                "  mark-name: func(mark: mark) -> string;\n",
                "",
            );
            assert_eq!(
                missing(&committed(), &d).unwrap(),
                ["interface site, closed"]
            );
            let d = bent("http.wit", "    origin: string,\n", "");
            assert_eq!(
                missing(&committed(), &d).unwrap(),
                ["http.outbound record, closed"]
            );
        }

        #[test]
        fn a_changed_line_fails_the_law() {
            let d = bent(
                "adapter.wit",
                "closed-work: func(ask: board-ask, since: at, bound: bound)",
                "closed-work: func(since: at, ask: board-ask, bound: bound)",
            );
            assert_eq!(
                missing(&committed(), &d).unwrap(),
                ["interface site, closed"]
            );
            let d = bent(
                "log.wit",
                "  log: func(line: string);",
                "  log: func(line: list<u8>);",
            );
            assert_eq!(missing(&committed(), &d).unwrap(), ["interface log, grows"]);
        }

        #[test]
        fn an_import_that_grows_keeps_the_law() {
            let d = bent(
                "log.wit",
                "  log: func(line: string);\n",
                "  log: func(line: string);\n  flush: func();\n",
            );
            assert_eq!(missing(&committed(), &d).unwrap(), Vec::<String>::new());
        }
    }
}
