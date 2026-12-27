//! adapter-wit: `api/adapter/adapter.wit`, the adapter's world
//! `tehas:adapter@3.1.0`, written from the traits and types of
//! `console/ports` (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.2).
//! No type is written twice by hand: the ports own each one, and the gate
//! fails when the committed WIT is not what this writes.
//!
//! The shapes, as the ports write them:
//! - a struct of fields is a `record`; a struct of one field, an `opaque!`
//!   or a `checked!` id is a `type` of what it holds;
//! - an enum of names alone is an `enum`, any other a `variant`, and a case
//!   of fields its own record, `<enum>-<case>`. An enum that may grow ends
//!   in `Unknown`, so its WIT ends in `unknown`;
//! - a generic type is written once for each use, named by its arguments:
//!   `Took<Tag>` is `took-tag`;
//! - a type that holds itself in a `Box` holds `<type>-inner` there, the
//!   type written again without the cases that hold it: WIT has no
//!   recursive type;
//! - no `u64` crosses (part 5): a `u64`, and a `number!`, is its decimal
//!   text;
//! - the ports' types are the public ones of `lib.rs` and the modules it
//!   re-exports whole;
//! - every type is in the imported `outcome`, the world's one type owner.
//!   `site` exports `Site`'s methods and one resource for each handle,
//!   which `open` makes as the site's method does;
//! - a resource holds its own trait's methods and not a supertrait that
//!   is another handle (the host pairs a write handle with the read
//!   handle it opens for the same actor and caller), and `take-reports`
//!   comes from `Reports` once for every resource, answering its ok type;
//! - a method named `open`, the constructor's name, is written
//!   `open-<item>`, its trait's name less `Writes` (`BlueprintWrites::open`
//!   is `open-blueprint`);
//! - a method named as its resource, which the component model does not
//!   allow beside the resource's own name, is written `list-<name>`
//!   (`people` of `People` is `list-people`);
//! - a sink, a `&mut dyn Write` argument, is not written: the method
//!   answers the request to make, `result<outbound, outcome>` with
//!   `outbound` from `http`, and the host sends it and streams the answer
//!   to the caller (10.2). Its answer in the ports is `Did`;
//! - the files a write sends, a `&dyn Blobs` argument, are not written:
//!   the adapter reads them through the imported `blobs`, by the sums the
//!   call names (10.2);
//! - a `Remote` crosses as its URL, `git-remote`: it holds a credential,
//!   which the host fills (10.2), and no secret crosses.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use syn::{Attribute, Fields, FnArg, Item, ReturnType, TraitItem, Type, TypeParamBound};

/// The file written, relative to the repository.
pub const OUT: &str = "api/adapter/adapter.wit";

/// The world's version: a minor adds, a major breaks an adapter (10.2).
pub const VERSION: &str = "3.1.0";

/// The package the WIT declares, named as the manifest reader names it.
pub fn package() -> String {
    tehas_core::plugin::manifest::adapter_world(VERSION)
}

/// The ports' sources, relative to the repository.
const PORTS_SRC: &str = "console/ports/src";

/// What of the ports the world holds.
pub struct World {
    /// Each handle in the world: the trait, and the method of `Site` that
    /// makes it.
    pub handles: &'static [(&'static str, &'static str)],
    /// The methods of `Site` the world holds besides its handles.
    pub site: &'static [&'static str],
    /// Methods core answers itself, never asked of an adapter.
    pub cores: &'static [(&'static str, &'static str)],
    /// Methods not in the world yet, which the shim refuses
    /// `Refused(Unsupported)` until they join.
    pub later: &'static [(&'static str, &'static str)],
    /// Cases of the ports' enums not in the world yet. The host reads its
    /// typed exports with each enum's cases exact, so a case added within
    /// a major would stop a component of an older minor from loading: such
    /// a case waits for the next major, and the host answers it as the
    /// enum's `unknown`.
    pub held_cases: &'static [(&'static str, &'static str)],
    /// The interfaces the world imports, in its order: `outcome`, written
    /// here, and those written by hand beside it (`http.wit`, `log.wit`,
    /// `blobs.wit`). A fifth file stands beside them, `credential.wit`:
    /// the credential interface of the ports' `Credentials`, written by
    /// hand the same way, which this writer leaves alone and the tools
    /// read with the others. It joins the world's exports with the pass
    /// that lands the socket answering its calls.
    pub imports: &'static [&'static str],
}

/// The world as it stands. The handles join one at a time; each holds its
/// trait's methods whole.
pub const PORTS: World = World {
    handles: &[
        ("Identity", "identity"),
        ("Tickets", "tickets"),
        ("TicketWrites", "ticket_writes"),
        ("Blueprints", "blueprints"),
        ("BlueprintWrites", "blueprint_writes"),
        ("CodeHost", "code_host"),
        ("CodeHostWrites", "code_host_writes"),
        ("Board", "board"),
        ("Runs", "runs"),
    ],
    site: &[
        "configure_instance",
        "realms",
        "meter",
        "mark_name",
        "marker_text",
        "names_in",
        "project_of",
        "page",
        "holds_marker",
        "commit_email",
    ],
    // No secret crosses into the engine (10.2): core mints the tokens and
    // keeps a person's sign-in, and the credential port answers those
    // calls outside the world (tehas-app/tehas-factory#5179), so no
    // identity token method is a core any more. A deadline is the host's
    // too: the view `until` makes carries it, and the http gate refuses a
    // request past it with `timeout(no)`. How a merge lands is the
    // host's to say too: it reads `merges_as` from the component's export
    // list, so nothing is sent and a 3.0.0 component never exports it.
    cores: &[("Site", "until"), ("CodeHostWrites", "merges_as")],
    later: &[
        // The code host's public fact, asked of identity by the plugin
        // gate: host only for all of 2.x (tehas-app/tehas-factory#3325),
        // the adapter host answers public, and no 2.x minor joins it to
        // the world, so the shim's `Refused(Unsupported)` is the standing
        // answer, not a waiting room.
        ("Identity", "public"),
    ],
    // The runs port names itself in the ports, and the host stamps the
    // reports of a runs handle with it; a component names it at 4.0.0.
    held_cases: &[("PortName", "Runs")],
    // The type owner, the one way to the network (10.3), the pass's log,
    // and the files the write call in flight was given. More imports join
    // as minors when their host side lands: an older component imports
    // less than the host links.
    imports: &["outcome", "http", "log", "blobs"],
};

const HEADER: &str = "\
// The adapter's world, tehas:adapter: what an adapter plugin implements and
// what the host gives it (docs/specs/2026-11-25-plugins-2.0.0-operator.md,
// 10.2). Written by `cargo xtask adapter-wit --root .` from console/ports.
// Do not edit: change the ports and run it again.
";

/// WIT's own words, which a name escapes with `%`.
const KEYWORDS: &[&str] = &[
    "as",
    "async",
    "bool",
    "borrow",
    "char",
    "constructor",
    "enum",
    "export",
    "f32",
    "f64",
    "flags",
    "from",
    "func",
    "future",
    "import",
    "include",
    "interface",
    "list",
    "option",
    "own",
    "package",
    "record",
    "resource",
    "result",
    "s16",
    "s32",
    "s64",
    "s8",
    "static",
    "stream",
    "string",
    "tuple",
    "type",
    "u16",
    "u32",
    "u64",
    "u8",
    "use",
    "variant",
    "with",
    "world",
];

/// A type the ports define, as the source writes it.
enum Def {
    Struct(syn::ItemStruct),
    Enum(syn::ItemEnum),
    Alias(syn::ItemType),
    /// An `opaque!` or `checked!` id: text.
    Id(Vec<Attribute>),
    /// A `number!`: a `NonZeroU64`, so its decimal text.
    Number(Vec<Attribute>),
    /// Two definitions of one name: an error if the world reaches it.
    Twice,
}

/// The ports' sources, read.
struct Ports {
    defs: BTreeMap<String, Def>,
    traits: BTreeMap<String, syn::ItemTrait>,
}

fn cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg")
            && a.parse_args::<syn::Meta>()
                .is_ok_and(|m| m.path().is_ident("test"))
    })
}

fn public(vis: &syn::Visibility) -> bool {
    matches!(vis, syn::Visibility::Public(_))
}

impl Ports {
    fn read(sources: &[(String, String)]) -> Result<Ports, String> {
        let mut ports = Ports {
            defs: BTreeMap::new(),
            traits: BTreeMap::new(),
        };
        for (name, text) in sources {
            let file = syn::parse_file(text).map_err(|e| format!("{name}: {e}"))?;
            ports.items(&file.items);
        }
        Ok(ports)
    }

    fn items(&mut self, items: &[Item]) {
        for item in items {
            match item {
                // A type the crate keeps to itself is no port type.
                Item::Struct(s) if public(&s.vis) => {
                    self.def(s.ident.to_string(), Def::Struct(s.clone()))
                }
                Item::Enum(e) if public(&e.vis) => {
                    self.def(e.ident.to_string(), Def::Enum(e.clone()))
                }
                Item::Type(t) if public(&t.vis) => {
                    self.def(t.ident.to_string(), Def::Alias(t.clone()))
                }
                Item::Trait(t) => {
                    self.traits.insert(t.ident.to_string(), t.clone());
                }
                Item::Macro(m)
                    if m.mac.path.is_ident("opaque")
                        || m.mac.path.is_ident("checked")
                        || m.mac.path.is_ident("number") =>
                {
                    let parse = |input: syn::parse::ParseStream| {
                        let attrs = input.call(Attribute::parse_outer)?;
                        let ident: syn::Ident = input.parse()?;
                        let _rest: proc_macro2::TokenStream = input.parse()?;
                        Ok((attrs, ident))
                    };
                    if let Ok((attrs, ident)) =
                        syn::parse::Parser::parse2(parse, m.mac.tokens.clone())
                    {
                        let def = if m.mac.path.is_ident("number") {
                            Def::Number(attrs)
                        } else {
                            Def::Id(attrs)
                        };
                        self.def(ident.to_string(), def);
                    }
                }
                // A closed set: the macro writes the enum, its `Unknown`
                // arm and its closed list from one declaration, so each
                // set joins the ports' defs from the same line (#3325).
                Item::Macro(m) if m.mac.path.is_ident("closed_set") => {
                    let parse = |input: syn::parse::ParseStream| {
                        let attrs = input.call(Attribute::parse_outer)?;
                        let ident: syn::Ident = input.parse()?;
                        let body;
                        syn::braced!(body in input);
                        let mut variants = Vec::new();
                        while !body.is_empty() {
                            let vattrs = body.call(Attribute::parse_outer)?;
                            let vid: syn::Ident = body.parse()?;
                            body.parse::<syn::Token![,]>()?;
                            variants.push(syn::Variant {
                                attrs: vattrs,
                                ident: vid,
                                fields: Fields::Unit,
                                discriminant: None,
                            });
                        }
                        input.parse::<syn::Token![,]>()?;
                        let unknown: syn::LitStr = input.parse()?;
                        input.parse::<Option<syn::Token![,]>>()?;
                        let docs = syn::parse::Parser::parse2(
                            Attribute::parse_outer,
                            quote::quote!(#[doc = #unknown]),
                        )?;
                        let doc = docs
                            .into_iter()
                            .next()
                            .ok_or_else(|| input.error("the closed set names no Unknown arm"))?;
                        Ok((attrs, ident, variants, unknown, doc))
                    };
                    if let Ok((attrs, ident, mut variants, unknown, doc)) =
                        syn::parse::Parser::parse2(parse, m.mac.tokens.clone())
                    {
                        let name = ident.to_string();
                        variants.push(syn::Variant {
                            attrs: vec![doc],
                            ident: syn::Ident::new("Unknown", unknown.span()),
                            fields: Fields::Unit,
                            discriminant: None,
                        });
                        self.def(
                            name,
                            Def::Enum(syn::ItemEnum {
                                attrs,
                                vis: syn::Visibility::Public(Default::default()),
                                enum_token: Default::default(),
                                ident,
                                generics: Default::default(),
                                brace_token: Default::default(),
                                variants: variants.into_iter().collect(),
                            }),
                        )
                    }
                }
                Item::Mod(m) if !cfg_test(&m.attrs) => {
                    if let Some((_, inner)) = &m.content {
                        self.items(inner);
                    }
                }
                _ => {}
            }
        }
    }

    fn def(&mut self, name: String, def: Def) {
        self.defs
            .entry(name)
            .and_modify(|d| *d = Def::Twice)
            .or_insert(def);
    }
}

/// `CodeHost` and `code_host` both as `code-host`, escaped where WIT
/// would read it as its own word.
fn kebab(name: &str) -> String {
    let name = name.strip_prefix("r#").unwrap_or(name);
    let mut out = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if c == '_' {
            out.push('-');
            prev_lower = false;
        } else if c.is_ascii_uppercase() {
            if prev_lower {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
            prev_lower = false;
        } else {
            out.push(c);
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        }
    }
    if KEYWORDS.contains(&out.as_str()) {
        format!("%{out}")
    } else {
        out
    }
}

/// The doc lines of `attrs`, as `///` lines at `indent`.
fn docs(attrs: &[Attribute], indent: &str) -> String {
    let mut out = String::new();
    for a in attrs {
        if !a.path().is_ident("doc") {
            continue;
        }
        if let syn::Meta::NameValue(nv) = &a.meta {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(s),
                ..
            }) = &nv.value
            {
                let text = s.value();
                // A bare `///` is one empty line, which `lines` gives none of.
                let lines: Vec<&str> = if text.is_empty() {
                    vec![""]
                } else {
                    text.lines().collect()
                };
                for line in lines {
                    let line = line.strip_prefix(' ').unwrap_or(line).trim_end();
                    if line.is_empty() {
                        out.push_str(&format!("{indent}///\n"));
                    } else {
                        out.push_str(&format!("{indent}/// {line}\n"));
                    }
                }
            }
        }
    }
    out
}

/// The writer of one world: what it has reached, and the names a function
/// of `site` uses.
struct Writer<'a> {
    ports: &'a Ports,
    world: &'a World,
    reached: RefCell<BTreeSet<String>>,
    used: RefCell<BTreeSet<String>>,
    /// Each use of a generic port type, by the WIT name it is written
    /// under: the type, and its arguments.
    uses: RefCell<BTreeMap<String, (String, Vec<Type>)>>,
    /// The type being written, and each type written again without the
    /// cases that hold it: WIT has no recursive type.
    writing: RefCell<String>,
    inner: RefCell<BTreeMap<String, String>>,
    /// Whether a method of `site` is a sink, so `site` uses `outbound`.
    sinks: RefCell<bool>,
    /// Whether a method drops its files, so the world must import `blobs`.
    blobs: RefCell<bool>,
}

/// The constructor's name, which no method of a resource may take.
const OPEN: &str = "open";

/// What a sink answers in place of the ports' `Did`.
const SINK: &str = "result<outbound, outcome>";

/// What the writer says of a sink, after the method's own docs.
const SINK_DOCS: &str = "A sink: the adapter answers the request that fetches the bytes, and the\n\
                         host sends it through the gate on the call's route and streams the\n\
                         answer to the caller (10.2). The component never holds the bytes.";

/// What the writer says of a write that sends files, after its own docs.
const BLOBS_DOCS: &str =
    "Its files are not arguments: the adapter reads them through `blobs`, by\n\
                          the sums the call names, while the call is in flight (10.2).";

/// Whether `ty` is a sink: a `&mut dyn Write` the method writes into.
fn sink(ty: &Type) -> bool {
    let Type::Reference(r) = ty else { return false };
    let Type::TraitObject(t) = &*r.elem else {
        return false;
    };
    r.mutability.is_some()
        && t.bounds.iter().any(|b| match b {
            TypeParamBound::Trait(t) => last(&t.path).is_some_and(|s| s.ident == "Write"),
            _ => false,
        })
}

/// Whether `ty` is the files a write sends: a `&dyn Blobs`, read through
/// the imported `blobs` and never written.
fn blobs(ty: &Type) -> bool {
    let Type::Reference(r) = ty else { return false };
    let Type::TraitObject(t) = &*r.elem else {
        return false;
    };
    r.mutability.is_none()
        && t.bounds.iter().any(|b| match b {
            TypeParamBound::Trait(t) => last(&t.path).is_some_and(|s| s.ident == "Blobs"),
            _ => false,
        })
}

/// A port type that crosses as another: a `Remote` holds a credential, so
/// it crosses as its URL and the host fills the credential (10.2).
const CROSSES_AS: &[(&str, &str)] = &[("Remote", "GitRemote")];

/// Each line of `text` as a `///` line at `indent`.
fn doc_lines(text: &str, indent: &str) -> String {
    text.lines().map(|l| format!("{indent}/// {l}\n")).collect()
}

fn last(path: &syn::Path) -> Option<&syn::PathSegment> {
    path.segments.last()
}

fn args(seg: &syn::PathSegment) -> Vec<&Type> {
    match &seg.arguments {
        syn::PathArguments::AngleBracketed(a) => a
            .args
            .iter()
            .filter_map(|g| match g {
                syn::GenericArgument::Type(t) => Some(t),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether a case's fields hold a `Box` of `name`.
fn holds(fields: &Fields, name: &str) -> bool {
    use quote::ToTokens;
    let text = fields.to_token_stream().to_string().replace(' ', "");
    text.contains(&format!("Box<{name}>"))
}

/// A WIT type as the words of a name: `list<tuple<a, b>>` as
/// `list-tuple-a-b`.
fn words(wit: &str) -> String {
    wit.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn show(ty: &Type) -> String {
    quote_type(ty).replace(' ', "")
}

fn quote_type(ty: &Type) -> String {
    use quote::ToTokens;
    ty.to_token_stream().to_string()
}

/// `ty` with each named parameter of an alias put in its place.
fn substitute(ty: &Type, with: &BTreeMap<String, Type>) -> Type {
    let mut ty = ty.clone();
    struct Sub<'a>(&'a BTreeMap<String, Type>);
    impl syn::visit_mut::VisitMut for Sub<'_> {
        fn visit_type_mut(&mut self, t: &mut Type) {
            if let Type::Path(p) = t {
                if p.qself.is_none() && p.path.segments.len() == 1 {
                    if let Some(to) = self.0.get(&p.path.segments[0].ident.to_string()) {
                        *t = to.clone();
                        return;
                    }
                }
            }
            syn::visit_mut::visit_type_mut(self, t);
        }
    }
    syn::visit_mut::VisitMut::visit_type_mut(&mut Sub(with), &mut ty);
    ty
}

impl Writer<'_> {
    /// The WIT of a Rust type, marking each port type it names as reached.
    fn ty(&self, ty: &Type) -> Result<String, String> {
        match ty {
            Type::Reference(r) => self.ty(&r.elem),
            Type::Paren(p) => self.ty(&p.elem),
            Type::Group(g) => self.ty(&g.elem),
            Type::Slice(s) => Ok(format!("list<{}>", self.ty(&s.elem)?)),
            Type::Tuple(t) if t.elems.is_empty() => Err("a bare ()".into()),
            Type::Tuple(t) => {
                let parts: Result<Vec<String>, String> =
                    t.elems.iter().map(|e| self.ty(e)).collect();
                Ok(format!("tuple<{}>", parts?.join(", ")))
            }
            Type::Path(p) if p.qself.is_none() => self.path(ty, &p.path),
            Type::TraitObject(_) | Type::ImplTrait(_) => self.handle(ty),
            _ => Err(format!("no WIT for {}", show(ty))),
        }
    }

    fn path(&self, whole: &Type, path: &syn::Path) -> Result<String, String> {
        let Some(seg) = last(path) else {
            return Err(format!("no WIT for {}", show(whole)));
        };
        let name = seg.ident.to_string();
        let a = args(seg);
        let simple = match name.as_str() {
            "String" | "str" => Some("string"),
            "bool" => Some("bool"),
            "u8" => Some("u8"),
            "u16" => Some("u16"),
            "u32" | "NonZeroU32" => Some("u32"),
            "i8" => Some("s8"),
            "i16" => Some("s16"),
            "i32" => Some("s32"),
            "i64" => Some("s64"),
            "f64" => Some("f64"),
            // Part 5: no u64. A number that may pass 2^32 is its text.
            "u64" | "NonZeroU64" => Some("string"),
            _ => None,
        };
        if let Some(s) = simple {
            return Ok(s.to_string());
        }
        if let Some((_, to)) = CROSSES_AS.iter().find(|(from, _)| *from == name) {
            if !a.is_empty() {
                return Err(format!("no WIT for {}", show(whole)));
            }
            let to: Type = syn::parse_str(to).map_err(|e| format!("{to}: {e}"))?;
            return self.ty(&to);
        }
        match (name.as_str(), a.as_slice()) {
            ("Option", [t]) => return Ok(format!("option<{}>", self.ty(t)?)),
            ("Vec", [t]) => return Ok(format!("list<{}>", self.ty(t)?)),
            ("Box", [Type::Path(t)])
                if last(&t.path).is_some_and(|s| s.ident == self.writing.borrow().as_str()) =>
            {
                let rust = self.writing.borrow().clone();
                let wit = format!("{}-inner", kebab(&rust));
                self.inner.borrow_mut().insert(wit.clone(), rust);
                self.reached.borrow_mut().insert(wit.clone());
                return Ok(wit);
            }
            ("Box", [t]) => return self.ty(t),
            ("Result", [ok, err]) => {
                let err = self.ty(err)?;
                return match ok {
                    Type::Tuple(t) if t.elems.is_empty() => Ok(format!("result<_, {err}>")),
                    ok => Ok(format!("result<{}, {err}>", self.ty(ok)?)),
                };
            }
            _ => {}
        }
        match self.ports.defs.get(&name) {
            Some(Def::Alias(alias)) => {
                let params: Vec<String> = alias
                    .generics
                    .type_params()
                    .map(|p| p.ident.to_string())
                    .collect();
                if params.len() != a.len() {
                    return Err(format!("no WIT for {}", show(whole)));
                }
                let with = params
                    .into_iter()
                    .zip(a.iter().map(|t| (*t).clone()))
                    .collect();
                self.ty(&substitute(&alias.ty, &with))
            }
            Some(Def::Twice) => Err(format!("{name} is defined twice in the ports")),
            Some(Def::Struct(syn::ItemStruct { generics, .. }))
            | Some(Def::Enum(syn::ItemEnum { generics, .. }))
                if !generics.params.is_empty() =>
            {
                if generics.type_params().count() != a.len() || a.is_empty() {
                    return Err(format!("no WIT for the generic {}", show(whole)));
                }
                let mut wit = kebab(&name);
                for t in &a {
                    let arg = self.ty(t)?;
                    wit.push('-');
                    wit.push_str(&words(&arg));
                }
                self.uses.borrow_mut().insert(
                    wit.clone(),
                    (name.clone(), a.iter().map(|t| (*t).clone()).collect()),
                );
                self.reached.borrow_mut().insert(wit.clone());
                self.used.borrow_mut().insert(wit.clone());
                Ok(wit)
            }
            Some(_) if a.is_empty() => {
                self.reached.borrow_mut().insert(name.clone());
                self.used.borrow_mut().insert(kebab(&name));
                Ok(kebab(&name))
            }
            _ => Err(format!("no WIT for {}", show(whole))),
        }
    }

    /// A `dyn` handle the world holds: its resource.
    fn handle(&self, ty: &Type) -> Result<String, String> {
        let bounds = match ty {
            Type::TraitObject(t) => &t.bounds,
            Type::ImplTrait(t) => &t.bounds,
            _ => return Err(format!("no WIT for {}", show(ty))),
        };
        for b in bounds {
            if let TypeParamBound::Trait(t) = b {
                let name = last(&t.path)
                    .map(|s| s.ident.to_string())
                    .unwrap_or_default();
                if let Some((_, _)) = self.world.handles.iter().find(|(h, _)| *h == name) {
                    return Ok(kebab(&name));
                }
            }
        }
        Err(format!("no WIT for {}", show(ty)))
    }

    /// `name: func(...) -> ...;`, from a trait method, at `indent`.
    fn func(&self, name: &str, sig: &syn::Signature, kind: &str) -> Result<String, String> {
        if !sig.generics.params.is_empty() {
            return Err(format!("{name}: a generic method has no WIT"));
        }
        let mut params = Vec::new();
        let mut sinks = false;
        for input in &sig.inputs {
            if let FnArg::Typed(t) = input {
                let syn::Pat::Ident(id) = &*t.pat else {
                    return Err(format!("{name}: an argument without a name"));
                };
                if blobs(&t.ty) {
                    *self.blobs.borrow_mut() = true;
                    continue;
                }
                if sink(&t.ty) {
                    if sinks {
                        return Err(format!("{name}: two sinks"));
                    }
                    sinks = true;
                    continue;
                }
                let ty = self
                    .ty(&t.ty)
                    .map_err(|e| format!("{name}({}): {e}", id.ident))?;
                params.push(format!("{}: {ty}", kebab(&id.ident.to_string())));
            }
        }
        let ret = match &sig.output {
            ReturnType::Default if sinks => return Err(format!("{name}: a sink answers Did")),
            ReturnType::Default => String::new(),
            ReturnType::Type(_, t) => {
                let ty = match self.bare(name, t) {
                    Some(ok) => ok,
                    None => self.ty(t).map_err(|e| format!("{name}: {e}"))?,
                };
                if sinks {
                    if ty != "result<_, outcome>" {
                        return Err(format!("{name}: a sink answers Did, not {ty}"));
                    }
                    *self.sinks.borrow_mut() = true;
                    format!(" -> {SINK}")
                } else {
                    format!(" -> {ty}")
                }
            }
        };
        Ok(format!(
            "{}: {kind}func({}){ret};",
            kebab(name),
            params.join(", ")
        ))
    }

    /// The ok type of a `Got` the world holds bare: whether a call gave
    /// an answer is the world's to carry, not the adapter's to answer.
    fn bare(&self, name: &str, t: &Type) -> Option<String> {
        if !matches!(name, "take_reports" | "attachments_in") {
            return None;
        }
        let ty = self.ty(t).ok()?;
        Some(
            ty.strip_prefix("result<")?
                .strip_suffix(", outcome>")?
                .to_string(),
        )
    }

    fn trait_of(&self, name: &str) -> Result<&syn::ItemTrait, String> {
        self.ports
            .traits
            .get(name)
            .ok_or_else(|| format!("no trait {name} in the ports"))
    }

    /// A trait's methods, its supertraits' first, as WIT lines at `indent`.
    fn methods(&self, name: &str, indent: &str, out: &mut String) -> Result<(), String> {
        let t = self.trait_of(name)?;
        for sup in &t.supertraits {
            if let TypeParamBound::Trait(b) = sup {
                let sup = last(&b.path)
                    .map(|s| s.ident.to_string())
                    .unwrap_or_default();
                // A write resource holds its own trait's methods alone:
                // the read handle it stands beside owns its trait. The
                // site's template gives every resource `take-reports`,
                // so `Reports` is never written through a chain.
                if sup == "Reports" || self.world.handles.iter().any(|(h, _)| *h == sup) {
                    continue;
                }
                if self.ports.traits.contains_key(&sup) {
                    self.methods(&sup, indent, out)?;
                }
            }
        }
        for item in &t.items {
            let TraitItem::Fn(f) = item else { continue };
            let method = f.sig.ident.to_string();
            if self.world.cores.contains(&(name, method.as_str()))
                || self.world.later.contains(&(name, method.as_str()))
            {
                continue;
            }
            // The constructor holds `open`: the method is named for what
            // it opens.
            let written = if method == OPEN {
                format!("{OPEN}_{}", name.strip_suffix("Writes").unwrap_or(name))
            } else if kebab(&method) == kebab(name) {
                format!("list_{method}")
            } else {
                method.clone()
            };
            let line = self.func(&written, &f.sig, "")?;
            out.push_str(&docs(&f.attrs, indent));
            if line.ends_with(&format!("-> {SINK};")) {
                out.push_str(&format!("{indent}///\n"));
                out.push_str(&doc_lines(SINK_DOCS, indent));
            }
            let sends = f.sig.inputs.iter().any(|i| match i {
                FnArg::Typed(t) => blobs(&t.ty),
                FnArg::Receiver(_) => false,
            });
            if sends {
                out.push_str(&format!("{indent}///\n"));
                out.push_str(&doc_lines(BLOBS_DOCS, indent));
            }
            out.push_str(&format!("{indent}{line}\n"));
        }
        Ok(())
    }

    fn site(&self) -> Result<String, String> {
        let site = self.trait_of("Site")?;
        let method = |name: &str| {
            site.items
                .iter()
                .find_map(|i| match i {
                    TraitItem::Fn(f) if f.sig.ident == name => Some(f),
                    _ => None,
                })
                .ok_or_else(|| format!("no method {name} of Site"))
        };
        let mut body = String::new();
        for name in self.world.site {
            let f = method(name)?;
            body.push('\n');
            body.push_str(&docs(&f.attrs, "  "));
            body.push_str(&format!("  {}\n", self.func(name, &f.sig, "")?));
        }
        let reports = self.trait_of("Reports")?;
        let take = reports
            .items
            .iter()
            .find_map(|i| match i {
                TraitItem::Fn(f) if f.sig.ident == "take_reports" => Some(f),
                _ => None,
            })
            .ok_or_else(|| "no method take_reports of Reports".to_string())?;
        for (handle, maker) in self.world.handles {
            let t = self.trait_of(handle)?;
            let f = method(maker)?;
            body.push('\n');
            body.push_str(&docs(&t.attrs, "  "));
            body.push_str(&format!("  resource {} {{\n", kebab(handle)));
            body.push_str(&docs(&f.attrs, "    "));
            body.push_str(&format!("    {}\n", self.func("open", &f.sig, "static ")?));
            body.push_str(&docs(&take.attrs, "    "));
            body.push_str(&format!(
                "    {}\n",
                self.func("take_reports", &take.sig, "")?
            ));
            self.methods(handle, "    ", &mut body)?;
            body.push_str("  }\n");
        }
        let used: Vec<String> = self.used.borrow().iter().cloned().collect();
        let http = if *self.sinks.borrow() {
            "  use http.{outbound};\n"
        } else {
            ""
        };
        Ok(format!(
            "/// What an adapter implements: the site's own answers, and one\n\
             /// resource for each handle it makes.\n\
             interface site {{\n  use outcome.{{{}}};\n{http}{body}}}\n",
            used.join(", ")
        ))
    }

    /// Every type reached, and each one it reaches, as WIT at two spaces.
    fn types(&self) -> Result<String, String> {
        let mut written: BTreeMap<String, String> = BTreeMap::new();
        loop {
            let next = self
                .reached
                .borrow()
                .iter()
                .find(|n| !written.contains_key(&kebab(n)))
                .cloned();
            let Some(name) = next else { break };
            for (key, text) in self.def(&name)? {
                written.insert(key, text);
            }
        }
        Ok(written.into_values().collect::<Vec<_>>().join("\n"))
    }

    /// The WIT of one port type: itself, and any record a case of it holds.
    /// A use of a generic type is the type with its arguments in place.
    fn def(&self, name: &str) -> Result<Vec<(String, String)>, String> {
        let used = self.uses.borrow().get(name).cloned();
        let inner = self.inner.borrow().get(name).cloned();
        let (wit, rust, with, again) = match (used, inner) {
            (Some((rust, args)), _) => (name.to_string(), rust, Some(args), false),
            (None, Some(rust)) => (name.to_string(), rust, None, true),
            (None, None) => (kebab(name), name.to_string(), None, false),
        };
        *self.writing.borrow_mut() = rust.clone();
        let name = rust.as_str();
        let def = self
            .ports
            .defs
            .get(name)
            .ok_or_else(|| format!("no type {name} in the ports"))?;
        let generics = match def {
            Def::Struct(s) => Some(&s.generics),
            Def::Enum(e) => Some(&e.generics),
            _ => None,
        };
        let with: BTreeMap<String, Type> = match (generics, with) {
            (Some(g), Some(args)) => g
                .type_params()
                .map(|p| p.ident.to_string())
                .zip(args)
                .collect(),
            _ => BTreeMap::new(),
        };
        let of = |ty: &Type| self.ty(&substitute(ty, &with));
        let mut out = Vec::new();
        match def {
            Def::Id(attrs) | Def::Number(attrs) => out.push((
                wit.clone(),
                format!("{}  type {wit} = string;\n", docs(attrs, "  ")),
            )),
            Def::Struct(s) => match &s.fields {
                Fields::Named(f) => {
                    let mut text = format!("{}  record {wit} {{\n", docs(&s.attrs, "  "));
                    for field in &f.named {
                        let id = field
                            .ident
                            .as_ref()
                            .map(|i| i.to_string())
                            .unwrap_or_default();
                        let ty = of(&field.ty).map_err(|e| format!("{name}.{id}: {e}"))?;
                        text.push_str(&docs(&field.attrs, "    "));
                        text.push_str(&format!("    {}: {ty},\n", kebab(&id)));
                    }
                    text.push_str("  }\n");
                    out.push((wit.clone(), text));
                }
                Fields::Unnamed(f) if f.unnamed.len() == 1 => {
                    let ty = of(&f.unnamed[0].ty).map_err(|e| format!("{name}: {e}"))?;
                    out.push((
                        wit.clone(),
                        format!("{}  type {wit} = {ty};\n", docs(&s.attrs, "  ")),
                    ));
                }
                _ => return Err(format!("no WIT for the struct {name}")),
            },
            Def::Enum(e) => {
                let unit = e.variants.iter().all(|v| matches!(v.fields, Fields::Unit));
                let kind = if unit { "enum" } else { "variant" };
                let mut text = format!("{}  {kind} {wit} {{\n", docs(&e.attrs, "  "));
                for v in &e.variants {
                    // Written again, a type leaves out each case that
                    // holds it.
                    if again && holds(&v.fields, name) {
                        continue;
                    }
                    if (self.world.held_cases.iter()).any(|(e, c)| *e == name && v.ident == *c) {
                        continue;
                    }
                    let case = kebab(&v.ident.to_string());
                    text.push_str(&docs(&v.attrs, "    "));
                    match &v.fields {
                        Fields::Unit => text.push_str(&format!("    {case},\n")),
                        Fields::Unnamed(f) => {
                            let parts: Result<Vec<String>, String> =
                                f.unnamed.iter().map(|x| of(&x.ty)).collect();
                            let parts = parts.map_err(|e| format!("{name}::{}: {e}", v.ident))?;
                            let ty = if parts.len() == 1 {
                                parts[0].clone()
                            } else {
                                format!("tuple<{}>", parts.join(", "))
                            };
                            text.push_str(&format!("    {case}({ty}),\n"));
                        }
                        Fields::Named(f) => {
                            let owner = if again { kebab(name) } else { wit.clone() };
                            let record = format!("{owner}-{}", case.trim_start_matches('%'));
                            text.push_str(&format!("    {case}({record}),\n"));
                            let mut r = format!("{}  record {record} {{\n", docs(&v.attrs, "  "));
                            for field in &f.named {
                                let id = field
                                    .ident
                                    .as_ref()
                                    .map(|i| i.to_string())
                                    .unwrap_or_default();
                                let ty = of(&field.ty)
                                    .map_err(|e| format!("{name}::{}.{id}: {e}", v.ident))?;
                                r.push_str(&docs(&field.attrs, "    "));
                                r.push_str(&format!("    {}: {ty},\n", kebab(&id)));
                            }
                            r.push_str("  }\n");
                            out.push((record, r));
                        }
                    }
                }
                text.push_str("  }\n");
                out.push((wit.clone(), text));
            }
            Def::Alias(_) => return Err(format!("no WIT for the alias {name} alone")),
            Def::Twice => return Err(format!("{name} is defined twice in the ports")),
        }
        Ok(out)
    }
}

/// The WIT of `world` from the ports' sources, each a file's name and text.
pub fn render(world: &World, sources: &[(String, String)]) -> Result<String, String> {
    let ports = Ports::read(sources)?;
    let w = Writer {
        ports: &ports,
        world,
        reached: RefCell::new(BTreeSet::new()),
        used: RefCell::new(BTreeSet::new()),
        uses: RefCell::new(BTreeMap::new()),
        writing: RefCell::new(String::new()),
        inner: RefCell::new(BTreeMap::new()),
        sinks: RefCell::new(false),
        blobs: RefCell::new(false),
    };
    let site = w.site()?;
    if *w.sinks.borrow() && !world.imports.contains(&"http") {
        return Err("a sink answers an http outbound, and the world imports no http".into());
    }
    if *w.blobs.borrow() && !world.imports.contains(&"blobs") {
        return Err("a write reads its files through blobs, and the world imports no blobs".into());
    }
    let types = w.types()?;
    let imports: String = world
        .imports
        .iter()
        .map(|i| format!("  import {i};\n"))
        .collect();
    Ok(format!(
        "{HEADER}\npackage {};\n\n\
         /// The ports' types, each written once, for both ways across. The\n\
         /// world's one type owner: it holds no function.\n\
         interface outcome {{\n{types}}}\n\n\
         {site}\n\
         /// An adapter plugin's world: it exports the site and imports only\n\
         /// what the host gives it. The credential interface is the factory's\n\
         /// copy beside this file; the plugin exports it from the first build\n\
         /// and refuses every call of it, never answering a credential call\n\
         /// itself (tehas-factory#3325 fills what it will serve).\n\
         world adapter {{\n{imports}  export site;\n  export credential;\n}}\n",
        package()
    ))
}

/// Every `.rs` file under `dir`, by its path from `dir`, sorted.
fn sources(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let entries = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        for entry in entries {
            let path = entry.map_err(|e| format!("{}: {e}", d.display()))?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                let name = path
                    .strip_prefix(dir)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                out.push((name, text));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The ports' own files: `lib.rs` and each module it re-exports whole
/// (`pub use m::*`). `events`, `fake` and `laws` are named by their module
/// and are no port types.
fn exported(sources: Vec<(String, String)>) -> Result<Vec<(String, String)>, String> {
    let lib = sources
        .iter()
        .find(|(name, _)| name == "lib.rs")
        .ok_or("no lib.rs in the ports")?;
    let file = syn::parse_file(&lib.1).map_err(|e| format!("lib.rs: {e}"))?;
    let mut keep = BTreeSet::from(["lib.rs".to_string()]);
    for item in &file.items {
        if let Item::Use(u) = item {
            if let (syn::Visibility::Public(_), syn::UseTree::Path(p)) = (&u.vis, &u.tree) {
                if matches!(&*p.tree, syn::UseTree::Glob(_)) {
                    keep.insert(format!("{}.rs", p.ident));
                }
            }
        }
    }
    Ok(sources
        .into_iter()
        .filter(|(name, _)| keep.contains(name))
        .collect())
}

/// The WIT of the world from `console/ports/src` under `root`.
pub fn generate(root: &Path) -> Result<String, String> {
    render(&PORTS, &exported(sources(&root.join(PORTS_SRC))?)?)
}

/// `cargo xtask adapter-wit --check --root <dir>`: holds `OUT` under
/// `<dir>` against what the tree renders, byte for byte, and writes
/// nothing. A component is built against the held world, so a drift here
/// is a drift between the host's door and the component's build.
pub fn check(root: &Path) -> Result<(), String> {
    let text = generate(root)?;
    let out = root.join(OUT);
    match std::fs::read(&out) {
        Ok(held) if held == text.as_bytes() => Ok(()),
        Ok(_) => Err(format!(
            "{} is not the world the tree renders; write it with xtask adapter-wit --root {}",
            out.display(),
            root.display()
        )),
        Err(e) => Err(format!("{}: {e}", out.display())),
    }
}

/// `cargo xtask adapter-wit --root <dir>`: writes `OUT` under `<dir>`.
pub fn write(root: &Path) -> Result<(), String> {
    let text = generate(root)?;
    let out = root.join(OUT);
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))
}

#[cfg(test)]
mod tests;
