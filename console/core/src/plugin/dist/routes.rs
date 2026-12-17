//! An adapter's route table at `dist/routes.json` (#3301): mapping 1 of the
//! adapter's port, as `api/adapter-routes.schema.json` describes it. The
//! plugin renders it and its release carries it; the factory reads it only
//! from the released package, by its vetted hash (#3345). Vetting reads it
//! as data, every object closed, and holds it to the schema's words and
//! patterns; a test holds this reader and the schema to the same samples.
//! A field left out is absent, and a `null` is refused in every field, as
//! the schema refuses it, and so is a port method or an intent field
//! given twice, and a variable a route declares twice. A graphql route
//! names a persisted operation of `dist/operations.json` (#3341), and
//! `methods` lists each port method's
//! routes; vetting holds the two files to each other. Beyond the schema,
//! vetting refuses what the wasm gate holds back: a route of no persisted
//! operation at the GraphQL endpoint, and a search route with free text
//! besides one `q`, each read on the path decoded whole; a route of kind
//! GraphQL that declares a query key; and a path that climbs above its
//! root.
//!
//! `read`, private to core, runs every check vetting runs on the file and
//! gives the table back as typed data, so vetting and the host read a
//! table one way. The host reads an adapter's table and operations
//! together through [`super::read_adapter`], which holds the two files to
//! each other as vetting does, and reads a table no other way.

use super::operations::OperationType;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

/// Where an adapter's release carries its route table: the one file of
/// `dist/` that is neither code, a page nor a module.
pub const ROUTES: &str = "dist/routes.json";

/// A route table `read` took: every field as the file holds it, a field
/// left out as None or empty. Only `read` makes one, and outside core
/// only [`super::read_adapter`] gives one. Serde does not build one, so
/// no check is skipped:
///
/// ```compile_fail
/// use tehas_core::plugin::dist::routes::RouteTable;
/// let _ = serde_json::from_slice::<RouteTable>(b"{}");
/// ```
///
/// The same names, read through the pair read, do compile:
///
/// ```
/// use tehas_core::plugin::dist::{read_adapter, routes::RouteTable};
/// let a = read_adapter(b"{}", None).ok();
/// let t: Option<&RouteTable> = a.as_ref().map(|a| a.routes());
/// assert_eq!(t, None);
/// let _ = serde_json::from_slice::<serde_json::Value>(b"{}");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RouteTable {
    /// The mapping the table is written for: 1.
    pub(crate) mapping: u8,
    /// The hosts the adapter's routes send to.
    pub origins: Vec<Origin>,
    /// The adapter's routes.
    pub routes: Vec<Route>,
    /// Each port method by its name, such as `tickets.extras`.
    pub methods: Option<BTreeMap<String, PortMethod>>,
}

/// What one port method may send: the schema's one definition of
/// `methods`, kept whole so its shape can change in one place.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PortMethod {
    /// Whose token a call of this method carries.
    pub credential: Credential,
    /// How many writes one call may make.
    pub writes: u32,
    /// The operations of the table's routes it may send.
    pub operations: Vec<String>,
    /// A write method's typed intent: each field by its name, with its ty.
    pub(crate) intent: Option<BTreeMap<String, String>>,
}

/// A host the adapter's routes send to, by the id they name it with.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Origin {
    /// The id the routes name this host with.
    pub id: String,
    /// The host's name, as the routes address it.
    pub host: String,
    /// Whose token a call to this host carries.
    pub credential: Credential,
}

words! {
    /// Whose token a call carries: the factory's, the person's, none, or
    /// one of the credential ports': the App's own, which only the last
    /// trusted hop signs, and the one taken from an earlier answer of
    /// the same call (DS1 3.2). The host's port gate carries none of the
    /// last two: the credential ports answer those rows.
    pub enum Credential, read as CredentialWord in "lowercase" {
        Factory,
        Person,
        None,
        App,
        Taken,
    }
}

/// One route of the table: an operation the adapter may send, where and
/// how.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Route {
    /// The route's name, which for a graphql route is its document's own.
    pub operation: String,
    /// What the route sends.
    pub kind: RouteKind,
    /// A graphql route's operation type: a query when left out.
    pub op_type: Option<OperationType>,
    /// The route's HTTP method, when the table names one.
    pub method: Option<Method>,
    /// The route's path, when the table names one.
    pub path: Option<String>,
    /// The id of one of the table's origins.
    pub origin: String,
    /// Each query key with its ty, in the table's order.
    pub keys: Vec<(String, String)>,
    /// The pools of calls the route counts against.
    pub(crate) pools: Vec<Pool>,
    /// Whose token the route's call carries, as the route itself says.
    pub(crate) credential: Credential,
    /// The media type the route asks for.
    pub(crate) accept: Option<String>,
    /// The table's word for how large an answer is.
    pub(crate) expect_size: Option<String>,
    /// The table's word for how far the route pages.
    pub(crate) limit: Option<String>,
    /// What the route waits for, when the table gives it a `when`.
    pub(crate) when: Option<When>,
    /// The route's variables.
    pub variables: Vec<Variable>,
}

words! {
    /// What a route sends: a REST call, a persisted GraphQL operation, or
    /// a write to a sink.
    pub enum RouteKind, read as RouteKindWord in "lowercase" {
        Rest,
        Graphql,
        Sink,
    }
}

words! {
    /// A route's HTTP method.
    pub enum Method, read as MethodWord in "UPPERCASE" {
        Get,
        Post,
        Patch,
        Put,
        Delete,
    }
}

words! {
    /// A pool of calls a route counts against.
    pub(crate) enum Pool, read as PoolWord in "lowercase" {
        Calls,
        Priced,
        Search,
        Writes,
    }
}

/// A route sent only after the operation `after` answered `status`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct When {
    /// The operation whose answer the route waits for.
    pub(crate) after: String,
    /// The status of that answer.
    pub(crate) status: u16,
}

/// A variable of a route, by its name, with its ty and where its value
/// comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Variable {
    /// The variable's name, which is also the name of the argument or
    /// intent field its value is taken from.
    pub name: String,
    /// A ty word of host/docs/contract.md, as the table writes it.
    pub ty: String,
    /// Where the variable's value comes from.
    pub source: Source,
}

words! {
    /// Where a variable's value comes from, as the table names it.
    pub enum Source, read as SourceWord in "lowercase" {
        /// The host's instance, such as its repository.
        Instance,
        /// The port call's argument of the variable's name.
        Argument,
        /// A field of the typed intent core sends with the call.
        Intent,
        /// The component gives it, held to its type. Never on a write.
        Adapter,
    }
}

/// What serde reads: private, so only [`super::read`] builds the types
/// above, and named as before so a refusal of the shape reads the same.
mod wire {
    use super::{present, unique, CredentialWord, MethodWord, PoolWord, RouteKindWord, SourceWord};
    use crate::plugin::dist::operations::OperationWord;
    use serde::Deserialize;
    use std::collections::BTreeMap;

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Table {
        mapping: u8,
        origins: Vec<Origin>,
        routes: Vec<Route>,
        #[serde(default, deserialize_with = "unique")]
        methods: Option<BTreeMap<String, PortMethod>>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PortMethod {
        credential: CredentialWord,
        writes: u32,
        operations: Vec<String>,
        #[serde(default, deserialize_with = "unique")]
        intent: Option<BTreeMap<String, String>>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Origin {
        id: String,
        host: String,
        credential: CredentialWord,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Route {
        operation: String,
        kind: RouteKindWord,
        #[serde(default, deserialize_with = "present")]
        #[serde(rename = "type")]
        op_type: Option<OperationWord>,
        #[serde(default, deserialize_with = "present")]
        method: Option<MethodWord>,
        #[serde(default, deserialize_with = "present")]
        path: Option<String>,
        origin: String,
        #[serde(default)]
        keys: Vec<(String, String)>,
        pools: Vec<PoolWord>,
        credential: CredentialWord,
        #[serde(default, deserialize_with = "present")]
        accept: Option<String>,
        #[serde(default, deserialize_with = "present")]
        expect_size: Option<String>,
        #[serde(default, deserialize_with = "present")]
        limit: Option<String>,
        #[serde(default, deserialize_with = "present")]
        when: Option<When>,
        #[serde(default)]
        variables: Vec<Variable>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct When {
        after: String,
        status: u16,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Variable {
        name: String,
        ty: String,
        source: SourceWord,
    }

    pub(super) fn table(bytes: &[u8]) -> serde_json::Result<super::RouteTable> {
        let t: Table = serde_json::from_slice(bytes)?;
        let origins = t.origins.into_iter().map(|o| super::Origin {
            id: o.id,
            host: o.host,
            credential: o.credential.into(),
        });
        let methods = t.methods.map(|m| {
            m.into_iter()
                .map(|(name, m)| {
                    let m = super::PortMethod {
                        credential: m.credential.into(),
                        writes: m.writes,
                        operations: m.operations,
                        intent: m.intent,
                    };
                    (name, m)
                })
                .collect()
        });
        Ok(super::RouteTable {
            mapping: t.mapping,
            origins: origins.collect(),
            routes: t.routes.into_iter().map(route).collect(),
            methods,
        })
    }

    fn route(r: Route) -> super::Route {
        let variables = r.variables.into_iter().map(|v| super::Variable {
            name: v.name,
            ty: v.ty,
            source: v.source.into(),
        });
        super::Route {
            operation: r.operation,
            kind: r.kind.into(),
            op_type: r.op_type.map(Into::into),
            method: r.method.map(Into::into),
            path: r.path,
            origin: r.origin,
            keys: r.keys,
            pools: r.pools.into_iter().map(Into::into).collect(),
            credential: r.credential.into(),
            accept: r.accept,
            expect_size: r.expect_size,
            limit: r.limit,
            when: r.when.map(|w| super::When {
                after: w.after,
                status: w.status,
            }),
            variables: variables.collect(),
        }
    }
}

/// An optional field that is there holds a value: a `null` is refused, as
/// no type of the schema allows it, and only a field left out is absent.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// An optional map that is there, each key given once: serde would keep
/// the last of a key given twice, and the signed bytes read one way.
fn unique<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<BTreeMap<String, T>>, D::Error> {
    struct Once<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Once<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a map")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<BTreeMap<String, T>, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((k, v)) = a.next_entry::<String, T>()? {
                match out.entry(k) {
                    Entry::Occupied(e) => {
                        return Err(de::Error::custom(format_args!(
                            "the key {} is given twice",
                            super::super::shown(e.key(), false)
                        )))
                    }
                    Entry::Vacant(e) => {
                        e.insert(v);
                    }
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Once(PhantomData)).map(Some)
}

/// A word of the shape `first` then `rest`, each byte by its test.
fn word(s: &str, first: fn(u8) -> bool, rest: fn(u8) -> bool) -> bool {
    let mut b = s.bytes();
    b.next().is_some_and(first) && b.all(rest)
}

fn lower(b: u8) -> bool {
    b.is_ascii_lowercase()
}

/// `^[a-z][a-z0-9-]*$`: an origin's id.
fn id(s: &str) -> bool {
    word(s, lower, |b| lower(b) || b.is_ascii_digit() || b == b'-')
}

/// `^[A-Za-z][A-Za-z0-9_.]*$`: an operation, which for a graphql route is
/// its document's own name.
fn operation(s: &str) -> bool {
    word(
        s,
        |b| b.is_ascii_alphabetic(),
        |b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.',
    )
}

/// `^[a-z][a-z-]*\.[a-z_]+$`: a port method, such as
/// `code-host-writes.mark_change`.
fn port_method(s: &str) -> bool {
    s.split_once('.').is_some_and(|(port, method)| {
        word(port, lower, |b| lower(b) || b == b'-')
            && !method.is_empty()
            && method.bytes().all(|b| lower(b) || b == b'_')
    })
}

/// A variable's type, as host/docs/contract.md lists the words: one of
/// them, or `list(` one of them `)`, each with an optional `?` after it for
/// a value that may be null. `text(max)` takes a `max` of 1 or more, with
/// no leading 0.
fn ty(s: &str) -> bool {
    let s = s.strip_suffix('?').unwrap_or(s);
    let s = match s.strip_prefix("list(").and_then(|r| r.strip_suffix(')')) {
        Some(item) => item.strip_suffix('?').unwrap_or(item),
        None => s,
    };
    if let Some(max) = s.strip_prefix("text(").and_then(|r| r.strip_suffix(')')) {
        return word(max, |b| matches!(b, b'1'..=b'9'), |b| b.is_ascii_digit())
            && max.parse::<u32>().is_ok();
    }
    matches!(
        s,
        "number" | "bigid" | "sha" | "ref" | "tag" | "label" | "login" | "datetime" | "bool" | "id"
    )
}

/// `s` percent-decoded where a `%` is followed by two hex digits; any
/// other byte is kept.
fn decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(h) if c == b'%' => {
                out.push(h);
                i += 3;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether segment `s` names `word` in any case: `word`, then nothing or
/// a character no name holds, such as `;`. A copy of the wasm gate's test,
/// which core cannot reach.
fn names(s: &str, word: &str) -> bool {
    s.get(..word.len())
        .is_some_and(|h| h.eq_ignore_ascii_case(word))
        && !s[word.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
}

/// The segments of `path` as a server may read it: the whole path
/// percent-decoded, as the wasm gate decodes it, then split at `/`, each
/// `.` dropped and each `..` taking back the segment before it, and the
/// empty segments at the end dropped. None when a `..` climbs above the
/// root. A private copy for core: the gate itself refuses an escaped `/`
/// and any dot segment outright.
fn plain_segments(path: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for s in decoded(path).split('/').skip(1) {
        match s {
            "." => {}
            ".." => {
                out.pop()?;
            }
            _ => out.push(s.to_string()),
        }
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    Some(out)
}

/// Whether a key's type is free text: `text(max)`, alone, in a list or
/// with a `?`.
fn free_text(ty: &str) -> bool {
    let ty = ty.to_ascii_lowercase();
    let ty = ty.strip_prefix("list(").unwrap_or(&ty);
    ty.starts_with("text(")
}

/// Whether query key `k` of ty word `ty` is one of the two words of a
/// search's order, `sort` and `order`, of a text. The gate holds each of
/// them, at a request, to its own words: a search may order by the time
/// it was made or last changed, and up or down.
fn order_words(k: &str, ty: &str) -> bool {
    matches!(k, "sort" | "order") && free_text(ty)
}

/// Why route `r` would send what the wasm gate holds back: a route of no
/// persisted operation at the GraphQL endpoint, a route of kind GraphQL
/// that declares a query key, a search route with free text the search
/// rule does not hold and that is no word of the order, or a path of any
/// kind that climbs above its root. Its filled `q` stays the gate's.
fn unheld(r: &Route) -> Option<&'static str> {
    let segments = match r.path.as_deref().map(plain_segments) {
        Some(None) => return Some("a route's path climbs above its root"),
        Some(Some(s)) => s,
        None => Vec::new(),
    };
    if r.kind == RouteKind::Graphql {
        return (!r.keys.is_empty()).then_some("a route of kind GraphQL takes no query key");
    }
    if segments.last().is_some_and(|s| names(s, "graphql")) {
        return Some(
            "only a route of kind GraphQL, of a persisted operation, sends to the GraphQL endpoint",
        );
    }
    let held = |(n, (k, ty)): (usize, &(String, String))| {
        (k == "q" || order_words(k, ty) || !(free_text(ty) || k.eq_ignore_ascii_case("q")))
            && !r.keys[..n].iter().any(|(j, _)| j == k)
    };
    if segments.iter().any(|s| names(s, "search")) && !r.keys.iter().enumerate().all(held) {
        return Some("a search route takes no free text but one q, and each key once");
    }
    None
}

/// Why `bytes` is not a route table of mapping 1, or None when it is.
#[cfg(test)]
pub(crate) fn refused(bytes: &[u8]) -> Option<String> {
    read(bytes).err()
}

/// The route table `bytes` holds, held to every check vetting runs on the
/// file alone, or why it is not one. The host reads a table only through
/// [`super::read_adapter`], with its operations.
pub(crate) fn read(bytes: &[u8]) -> Result<RouteTable, String> {
    let t = wire::table(bytes).map_err(|e| {
        format!(
            "not the route table api/adapter-routes.schema.json describes: {}",
            super::super::shown(&e.to_string(), false)
        )
    })?;
    let say = |why: &str| Err(format!("{why}, as api/adapter-routes.schema.json has it"));
    if t.mapping != 1 {
        return say("mapping is 1");
    }
    if t.origins.is_empty() || t.routes.is_empty() {
        return say("origins and routes each hold one or more");
    }
    for o in &t.origins {
        if !id(&o.id) {
            return say("an origin's id is a-z, then a-z, 0-9 and -");
        }
        let host = |b: u8| lower(b) || b.is_ascii_digit() || b == b'.' || b == b'-';
        if o.host.is_empty() || !o.host.bytes().all(host) {
            return say("an origin's host is a-z, 0-9, . and -");
        }
    }
    for r in &t.routes {
        if !operation(&r.operation) || r.when.as_ref().is_some_and(|w| !operation(&w.after)) {
            return say("an operation is A-Z or a-z, then those, 0-9, _ and .");
        }
        if r.op_type.is_some() && r.kind != RouteKind::Graphql {
            return say("only a route of kind GraphQL has a type");
        }
        if !id(&r.origin) {
            return say("a route's origin is a-z, then a-z, 0-9 and -");
        }
        if r.path.as_ref().is_some_and(|p| !p.starts_with('/')) {
            return say("a route's path starts with /");
        }
        if r.pools.is_empty() {
            return say("a route names one or more pools");
        }
        let key = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if r.keys
            .iter()
            .any(|(k, _)| !word(k, |b| b.is_ascii_alphabetic() || b == b'_', key))
        {
            return say("a key's name is A-Z, a-z and _, then those and 0-9");
        }
        if r.when
            .as_ref()
            .is_some_and(|w| !(100..=599).contains(&w.status))
        {
            return say("a status is 100 to 599");
        }
        let name = |b: u8| lower(b) || b.is_ascii_digit() || b == b'_';
        if r.variables.iter().any(|v| !word(&v.name, lower, name)) {
            return say("a variable's name is a-z, then a-z, 0-9 and _");
        }
        if r.variables.iter().any(|v| !ty(&v.ty)) {
            return say("a variable's ty is a word of host/docs/contract.md");
        }
        let mut declared = std::collections::BTreeSet::new();
        if let Some(v) = r.variables.iter().find(|v| !declared.insert(&v.name)) {
            return Err(format!(
                "a route declares the variable {} twice",
                super::super::shown(&v.name, true)
            ));
        }
        if let Some(why) = unheld(r) {
            return Err(why.to_string());
        }
    }
    for (name, m) in t.methods.iter().flatten() {
        if !port_method(name) {
            return say("a port method is a-z, then a-z and -, a ., then a-z and _");
        }
        if m.operations.is_empty() {
            return say("a port method names one or more operations");
        }
        if m.operations.iter().any(|o| !operation(o)) {
            return say("an operation is A-Z or a-z, then those, 0-9, _ and .");
        }
        let mut seen = std::collections::BTreeSet::new();
        if !m.operations.iter().all(|o| seen.insert(o)) {
            return say("a port method names each operation once");
        }
        if !m
            .operations
            .iter()
            .all(|o| t.routes.iter().any(|r| r.operation == *o))
        {
            return say("a port method names only operations of the table's routes");
        }
        if m.writes == 0 && m.intent.is_some() {
            return say("a port method of no writes has no intent");
        }
        for (field, ty_word) in m.intent.iter().flatten() {
            if !word(field, lower, |b| {
                lower(b) || b.is_ascii_digit() || b == b'_'
            }) {
                return say("an intent field's name is a-z, then a-z, 0-9 and _");
            }
            if !ty(ty_word) {
                return say("an intent field's ty is a word of host/docs/contract.md");
            }
        }
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::{read, Credential, Method, OperationType, Pool, RouteKind, Source};
    use crate::plugin::schema::{api, closed, fits};
    use serde_json::{json, Value};

    /// Every table of these tests goes through both readers: `read`
    /// refuses what `refused` refuses, in the same words, and takes the
    /// rest.
    fn refused(bytes: &[u8]) -> Option<String> {
        let said = super::refused(bytes);
        assert_eq!(
            read(bytes).err(),
            said,
            "{}",
            String::from_utf8_lossy(bytes)
        );
        said
    }

    /// A read of the schema's sample gives back each of its values.
    #[test]
    fn a_read_gives_back_the_table_s_values() {
        let t = read(api("adapter-routes.sample.json").to_string().as_bytes()).unwrap();
        assert_eq!(t.mapping, 1);
        let origins: Vec<_> = t
            .origins
            .iter()
            .map(|o| (o.id.as_str(), o.host.as_str(), o.credential))
            .collect();
        assert_eq!(
            origins,
            [
                ("api", "api.example.com", Credential::Factory),
                ("assets", "objects.example.com", Credential::None)
            ]
        );
        let [get, post, extras] = &t.routes[..] else {
            panic!("{:?}", t.routes)
        };
        assert_eq!(
            (get.operation.as_str(), get.kind, get.op_type, get.method),
            ("issues.get", RouteKind::Rest, None, Some(Method::Get))
        );
        assert_eq!(get.path.as_deref(), Some("/items/{owner}/{number}"));
        assert_eq!(get.origin, "api");
        assert_eq!(get.keys, [("number".to_string(), "number".to_string())]);
        assert_eq!(get.pools, [Pool::Calls]);
        assert_eq!(get.credential, Credential::Factory);
        assert_eq!(
            (
                get.accept.as_deref(),
                get.expect_size.as_deref(),
                get.limit.as_deref()
            ),
            (Some("application/json"), Some("small"), Some("one page"))
        );
        let when = get.when.as_ref().unwrap();
        assert_eq!((when.after.as_str(), when.status), ("issues.list", 304));
        let vars: Vec<_> = get
            .variables
            .iter()
            .map(|v| (v.name.as_str(), v.ty.as_str(), v.source))
            .collect();
        assert_eq!(vars, [("owner", "login", Source::Instance)]);
        assert_eq!(
            (post.operation.as_str(), post.kind, post.path.as_deref()),
            ("events.post", RouteKind::Sink, None)
        );
        assert_eq!(post.origin, "api");
        assert!(post.keys.is_empty() && post.variables.is_empty() && post.when.is_none());
        assert_eq!(post.pools, [Pool::Priced, Pool::Calls]);
        assert_eq!(post.credential, Credential::Person);
        assert_eq!(
            (extras.operation.as_str(), extras.kind, extras.op_type),
            (
                "TicketExtras",
                RouteKind::Graphql,
                Some(OperationType::Query)
            )
        );
        assert_eq!(
            (
                extras.method,
                extras.path.as_deref(),
                extras.origin.as_str()
            ),
            (Some(Method::Post), Some(endpoint().as_str()), "api")
        );
        assert!(extras.keys.is_empty());
        let vars: Vec<_> = extras
            .variables
            .iter()
            .map(|v| (v.name.as_str(), v.ty.as_str(), v.source))
            .collect();
        assert_eq!(vars, [("number", "number?", Source::Argument)]);
        let methods = t.methods.as_ref().unwrap();
        let names: Vec<_> = methods.keys().map(String::as_str).collect();
        assert_eq!(names, ["code-host-writes.mark_change", "tickets.extras"]);
        let read_m = &methods["tickets.extras"];
        assert_eq!((read_m.credential, read_m.writes), (Credential::Factory, 0));
        assert_eq!(read_m.operations, ["issues.get", "TicketExtras"]);
        assert_eq!(read_m.intent, None);
        let write_m = &methods["code-host-writes.mark_change"];
        assert_eq!(
            (write_m.credential, write_m.writes),
            (Credential::Person, 2)
        );
        assert_eq!(write_m.operations, ["events.post"]);
        let intent: Vec<_> = write_m
            .intent
            .iter()
            .flatten()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(intent, [("change", "number"), ("mark", "label")]);
    }

    /// A field left out reads as absent: a table of no methods, a route of
    /// no type, and a variable of the intent.
    #[test]
    fn a_field_left_out_reads_as_absent() {
        let mut t = api("adapter-routes.sample.json");
        t.as_object_mut().unwrap().remove("methods");
        t["routes"][2].as_object_mut().unwrap().remove("type");
        t["routes"][0]["variables"][0]["source"] = json!("intent");
        let got = read(t.to_string().as_bytes()).unwrap();
        assert_eq!(got.methods, None);
        assert_eq!(got.routes[2].op_type, None);
        assert_eq!(got.routes[0].variables[0].source, Source::Intent);
    }

    /// Each change the schema refuses, the reader refuses too, and the
    /// sample of api/, a table of every field the schema has, fits both.
    #[test]
    fn the_reader_and_the_schema_take_the_same_tables() {
        let schema = api("adapter-routes.schema.json");
        closed(&schema);
        let sample = api("adapter-routes.sample.json");
        let t = sample.clone();
        // Puts `v` at `at`, an object's field or an array's item, which may
        // be new.
        let set = |t: &mut Value, at: &str, v| {
            let (up, key) = at.rsplit_once('/').unwrap();
            let up = t.pointer_mut(up).unwrap();
            match key.parse::<usize>() {
                Ok(i) if up.is_array() => up[i] = v,
                _ => up[key] = v,
            }
        };
        assert!(fits(&t, &schema));
        assert_eq!(refused(t.to_string().as_bytes()), None);
        // Only added to: a table of before #3341, of no type and no methods,
        // still fits both, and so do a GraphQL document's own names.
        let mut before = t.clone();
        before.as_object_mut().unwrap().remove("methods");
        before["routes"][2].as_object_mut().unwrap().remove("type");
        for name in ["BoardMoreFiles", "code_host.releases", "tickets.notes"] {
            before["routes"][2]["operation"] = json!(name);
            before["routes"][0]["when"]["after"] = json!(name);
            assert!(fits(&before, &schema), "the schema left {name}");
            assert_eq!(refused(before.to_string().as_bytes()), None, "{name}");
        }
        // A variable's value may come from the call's typed intent.
        let mut by_intent = t.clone();
        by_intent["routes"][0]["variables"][0]["source"] = json!("intent");
        assert!(fits(&by_intent, &schema));
        assert_eq!(refused(by_intent.to_string().as_bytes()), None);
        let bent = [
            ("/mapping", json!(2)),
            ("/origins", json!([])),
            ("/routes", json!([])),
            ("/origins/0/id", json!("Api")),
            ("/origins/0/host", json!("api.example.com:443")),
            ("/origins/0/credential", json!("nobody")),
            ("/routes/0/operation", json!("9issues.get")),
            ("/routes/0/operation", json!("issues-get")),
            ("/routes/0/type", json!("query")),
            ("/routes/2/type", json!("subscription")),
            ("/routes/0/kind", json!("soap")),
            ("/routes/0/method", json!("HEAD")),
            ("/routes/0/path", json!("repos")),
            ("/routes/0/origin", json!("9api")),
            ("/routes/0/keys", json!([["9n", "u64"]])),
            ("/routes/0/pools", json!([])),
            ("/routes/0/when/status", json!(600)),
            ("/routes/0/when/after", json!("_issues")),
            ("/routes/0/variables/0/name", json!("Owner")),
            ("/routes/0/variables/0/source", json!("env")),
            ("/methods", json!([])),
            ("/methods/tickets.extras/credential", json!("nobody")),
            ("/methods/tickets.extras/writes", json!(-1)),
            ("/methods/tickets.extras/writes", json!(1u64 << 32)),
            ("/methods/tickets.extras/writes", json!("0")),
            ("/methods/tickets.extras/operations", json!([])),
            (
                "/methods/tickets.extras/operations",
                json!(["issues.get", "issues.get"]),
            ),
            (
                "/methods/tickets.extras/operations/1",
                json!("Ticket Extras"),
            ),
            (
                "/methods/tickets.extras/operations/1",
                json!("_TicketExtras"),
            ),
            (
                "/methods/tickets.extras/intent",
                json!({"change": "number"}),
            ),
            ("/methods/code-host-writes.mark_change/intent", json!([])),
            (
                "/methods/code-host-writes.mark_change/intent",
                json!("number"),
            ),
            (
                "/methods/code-host-writes.mark_change/intent/Change",
                json!("number"),
            ),
            (
                "/methods/code-host-writes.mark_change/intent/9change",
                json!("number"),
            ),
            (
                "/methods/code-host-writes.mark_change/intent/change",
                json!(7),
            ),
        ];
        for (at, v) in bent {
            let mut t = sample.clone();
            set(&mut t, at, v);
            assert!(!fits(&t, &schema), "the schema took {at}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took {at}"
            );
        }
        // The credential ports' own words: the App's and the taken one,
        // read alike by the schema and the reader.
        for word in ["app", "taken"] {
            for at in [
                "/origins/0/credential",
                "/methods/tickets.extras/credential",
            ] {
                let mut t = sample.clone();
                set(&mut t, at, json!(word));
                assert!(
                    fits(&t, &schema),
                    "the schema refuses the credential {word}"
                );
                assert_eq!(
                    refused(t.to_string().as_bytes()),
                    None,
                    "the reader refuses the credential {word}"
                );
            }
        }
        for at in [
            "/routes/0/method",
            "/routes/0/path",
            "/routes/0/keys",
            "/routes/0/accept",
            "/routes/0/expect_size",
            "/routes/0/limit",
            "/routes/0/when",
            "/routes/0/variables",
            "/routes/2/type",
            "/methods",
            "/methods/code-host-writes.mark_change/intent",
            "/methods/code-host-writes.mark_change/intent/mark",
        ] {
            let mut t = sample.clone();
            *t.pointer_mut(at).unwrap() = Value::Null;
            assert!(!fits(&t, &schema), "the schema took null at {at}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took null at {at}"
            );
        }
        for (at, key) in [
            ("", "extra"),
            ("/origins/0", "port"),
            ("/routes/0", "body"),
            ("/routes/0/when", "then"),
            ("/routes/0/variables/0", "default"),
            ("/methods/tickets.extras", "answer"),
            ("/methods/code-host-writes.mark_change", "answer"),
        ] {
            let mut t = sample.clone();
            t.pointer_mut(at).unwrap()[key] = json!("x");
            assert!(!fits(&t, &schema), "the schema took {key} at {at:?}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took {key} at {at:?}"
            );
        }
        for field in ["credential", "writes", "operations"] {
            let mut t = sample.clone();
            t["methods"]["tickets.extras"]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(!fits(&t, &schema), "the schema took a method of no {field}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took a method of no {field}"
            );
        }
        for name in [
            "tickets",
            "Tickets.extras",
            "tickets.Extras",
            "tickets.",
            ".extras",
            "-t.x",
            "tickets.extras.more",
        ] {
            let mut t = sample.clone();
            t["methods"][name] = t["methods"]["tickets.extras"].clone();
            assert!(!fits(&t, &schema), "the schema took the method {name}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took the method {name}"
            );
        }
        for bytes in [&b"not json"[..], b"[]", b"{\"mapping\": 1}"] {
            assert!(
                refused(bytes).is_some(),
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    /// A refusal of the shape reads as it did before the typed read: serde
    /// names the private struct it reads, not the public one.
    #[test]
    fn a_refusal_of_the_shape_reads_as_before() {
        let why = refused(b"1").unwrap_or_default();
        assert!(
            why.starts_with(
                "not the route table api/adapter-routes.schema.json describes: \"invalid type: integer `1`, expected struct "
            ),
            "{why}"
        );
    }

    /// A name the file gives twice would read two ways, the last one
    /// winning: a port method, an intent field and a route's variable are
    /// each refused.
    #[test]
    fn a_name_given_twice_is_refused() {
        let sample = api("adapter-routes.sample.json");
        let s = sample.to_string();
        let m = sample["methods"]["tickets.extras"].to_string();
        let methods = s.replacen(
            "\"methods\":{",
            &format!("\"methods\":{{\"tickets.extras\":{m},"),
            1,
        );
        let intent = s.replacen("\"intent\":{", "\"intent\":{\"mark\":\"number\",", 1);
        for (t, key) in [(methods, "tickets.extras"), (intent, "mark")] {
            assert_ne!(t, s);
            let why = refused(t.as_bytes()).unwrap_or_default();
            let want = format!(
                "not the route table api/adapter-routes.schema.json describes: \"the key \\\"{key}\\\" is given twice"
            );
            assert!(why.starts_with(&want), "{why}");
        }
        let mut t = sample.clone();
        t["routes"][2]["variables"] = json!([
            {"name": "number", "ty": "number?", "source": "argument"},
            {"name": "number", "ty": "number", "source": "intent"}
        ]);
        assert_eq!(
            refused(t.to_string().as_bytes()).as_deref(),
            Some("a route declares the variable number twice")
        );
    }

    /// What the schema leaves to the reader: a variable's ty and an intent
    /// field's are words of the contract's list, and a port method names
    /// only the table's routes.
    #[test]
    fn the_reader_holds_the_words_and_names_the_schema_leaves_open() {
        let sample = api("adapter-routes.sample.json");
        let said = |t: &Value| refused(t.to_string().as_bytes());
        for word in [
            "number",
            "bigid",
            "sha",
            "ref",
            "tag",
            "label",
            "login",
            "datetime",
            "bool",
            "id",
            "text(1)",
            "text(4294967295)",
            "number?",
            "list(label)",
            "list(label?)",
            "list(id)?",
            "list(text(255)?)?",
        ] {
            let mut t = sample.clone();
            t["routes"][0]["variables"][0]["ty"] = json!(word);
            assert_eq!(said(&t), None, "{word}");
        }
        for word in [
            "",
            "string",
            "u64",
            "Number",
            "number??",
            "?number",
            "text",
            "text()",
            "text(0)",
            "text(05)",
            "text(+5)",
            "text(4294967296)",
            "list()",
            "list(list(label))",
            "list(label",
            "list(string)",
            "number ",
            "bool?x",
        ] {
            let mut t = sample.clone();
            t["routes"][0]["variables"][0]["ty"] = json!(word);
            assert_eq!(
                said(&t).as_deref(),
                Some("a variable's ty is a word of host/docs/contract.md, as api/adapter-routes.schema.json has it"),
                "{word:?}"
            );
        }
        let mut t = sample.clone();
        t["methods"]["code-host-writes.mark_change"]["intent"]["mark"] = json!("string");
        assert_eq!(
            said(&t).as_deref(),
            Some("an intent field's ty is a word of host/docs/contract.md, as api/adapter-routes.schema.json has it")
        );
        let mut t = sample.clone();
        t["methods"]["tickets.extras"]["operations"][1] = json!("TicketNotes");
        assert_eq!(
            said(&t).as_deref(),
            Some("a port method names only operations of the table's routes, as api/adapter-routes.schema.json has it")
        );
    }

    /// The sample with its first route, of kind rest, at `path` with `keys`.
    fn rest_at(path: &str, keys: &[(&str, &str)]) -> Option<String> {
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["path"] = json!(path);
        t["routes"][0]["keys"] = json!(keys);
        refused(t.to_string().as_bytes())
    }

    const ENDPOINT: &str =
        "only a route of kind GraphQL, of a persisted operation, sends to the GraphQL endpoint";
    const SEARCH: &str = "a search route takes no free text but one q, and each key once";

    /// The path of the sample's route of kind GraphQL.
    fn endpoint() -> String {
        api("adapter-routes.sample.json")["routes"][2]["path"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn a_plain_route_at_the_graphql_endpoint_is_refused() {
        let no_keys: &[(&str, &str)] = &[];
        for path in [
            endpoint(),
            "/GraphQL/".to_string(),
            "/%67raphql".to_string(),
            "/%47RAPHQL".to_string(),
            format!("{};x", endpoint()),
            format!("/api{}", endpoint()),
        ] {
            assert_eq!(rest_at(&path, no_keys).as_deref(), Some(ENDPOINT), "{path}");
        }
    }

    #[test]
    fn a_sink_at_the_graphql_endpoint_is_refused() {
        let mut t = api("adapter-routes.sample.json");
        t["routes"][1]["path"] = json!(endpoint());
        assert_eq!(refused(t.to_string().as_bytes()).as_deref(), Some(ENDPOINT));
    }

    #[test]
    fn a_graphql_route_at_the_graphql_endpoint_and_routes_beside_it_pass() {
        let mut t = api("adapter-routes.sample.json");
        for path in [
            endpoint(),
            "/GraphQL/".to_string(),
            "/%67raphql".to_string(),
        ] {
            t["routes"][2]["path"] = json!(path);
            assert_eq!(refused(t.to_string().as_bytes()), None, "{path}");
        }
        for path in [
            format!("{}x", endpoint()),
            format!("{}_x", endpoint()),
            format!("{}/x", endpoint()),
            "/items/{owner}/{number}".to_string(),
        ] {
            assert_eq!(rest_at(&path, &[]), None, "{path}");
        }
    }

    /// A route of kind GraphQL sends a persisted operation, its text and
    /// variables the host's: a query key in its URL is text the gate never
    /// reads, so a route that declares one is refused at load, at the
    /// endpoint or at a search path. The sample's, of no key, loads.
    #[test]
    fn a_graphql_route_that_declares_a_key_is_refused() {
        const KEYED: &str = "a route of kind GraphQL takes no query key";
        let keyed: &[&[(&str, &str)]] = &[
            &[("query", "text(4096)")],
            &[("variables", "text(4096)")],
            &[("operationName", "text(64)")],
            &[("number", "number")],
        ];
        for path in [endpoint(), "/operations".to_string()] {
            for keys in keyed {
                let mut t = api("adapter-routes.sample.json");
                t["routes"][2]["path"] = json!(path);
                t["routes"][2]["keys"] = json!(keys);
                assert_eq!(
                    refused(t.to_string().as_bytes()).as_deref(),
                    Some(KEYED),
                    "{path} {keys:?}"
                );
            }
        }
        let mut t = api("adapter-routes.sample.json");
        t["routes"][2]["path"] = json!("/search/issues");
        t["routes"][2]["keys"] = json!([["q", "text(256)"], ["title", "text(10)"]]);
        assert_eq!(refused(t.to_string().as_bytes()).as_deref(), Some(KEYED));
        let mut t = api("adapter-routes.sample.json");
        t["routes"][2]["keys"] = json!([]);
        assert_eq!(refused(t.to_string().as_bytes()), None);
    }

    #[test]
    fn a_search_route_with_a_text_key_besides_q_is_refused() {
        let cases: &[&[(&str, &str)]] = &[
            &[("q", "text(256)"), ("state", "text(10)")],
            &[("q", "text(256)"), ("title", "text(10)?")],
            &[("q", "text(256)"), ("labels", "list(text(10))")],
            &[("title", "text(10)")],
        ];
        for keys in cases {
            assert_eq!(
                rest_at("/search/issues", keys).as_deref(),
                Some(SEARCH),
                "{keys:?}"
            );
        }
    }

    #[test]
    fn a_search_route_with_q_in_another_case_is_refused() {
        let cases: &[&[(&str, &str)]] = &[&[("Q", "text(256)")], &[("Q", "number")]];
        for keys in cases {
            assert_eq!(
                rest_at("/search/issues", keys).as_deref(),
                Some(SEARCH),
                "{keys:?}"
            );
        }
    }

    #[test]
    fn a_search_route_with_a_key_given_twice_is_refused() {
        let cases: &[&[(&str, &str)]] = &[
            &[("q", "text(256)"), ("q", "text(256)")],
            &[("q", "text(256)"), ("page", "number"), ("page", "number")],
        ];
        for keys in cases {
            assert_eq!(
                rest_at("/search/issues", keys).as_deref(),
                Some(SEARCH),
                "{keys:?}"
            );
        }
    }

    #[test]
    fn a_search_segment_in_any_spelling_is_a_search() {
        let keys = &[("q", "text(256)"), ("title", "text(10)")];
        for path in [
            "/search;x/issues",
            "/Search/issues",
            "/%73earch/issues",
            "/api/v3/SEARCH/issues/",
        ] {
            assert_eq!(rest_at(path, keys).as_deref(), Some(SEARCH), "{path}");
        }
    }

    #[test]
    fn a_search_route_with_only_q_and_routes_of_no_search_pass() {
        let cases: &[&[(&str, &str)]] = &[
            &[("q", "text(256)")],
            &[
                ("q", "text(256)"),
                ("page", "number"),
                ("per_page", "number"),
            ],
            &[],
        ];
        for keys in cases {
            assert_eq!(rest_at("/search/issues", keys), None, "{keys:?}");
        }
        let text = &[("title", "text(10)"), ("Q", "number")];
        for path in [
            "/items/{owner}/{name}/notes",
            "/searches/issues",
            "/research",
        ] {
            assert_eq!(rest_at(path, text), None, "{path}");
        }
    }

    const CLIMB: &str = "a route's path climbs above its root";

    /// The path read whole: decoded, its `.` dropped and each `..` taken
    /// back, then split, so an escaped `/` or a step up hides no segment.
    #[test]
    fn an_escaped_slash_or_a_step_up_hides_no_endpoint() {
        let word = &endpoint()[1..];
        for path in [
            format!("/%2F{word}"),
            format!("/%2f{word}"),
            format!("/x/..%2F{word}"),
            format!("/x/y/%2E%2E/..%2F{word}"),
            format!("{}/.", endpoint()),
            format!("{}/%2e/", endpoint()),
            format!("{}/x/..", endpoint()),
        ] {
            assert_eq!(rest_at(&path, &[]).as_deref(), Some(ENDPOINT), "{path}");
        }
    }

    #[test]
    fn an_escaped_slash_or_a_step_up_hides_no_search() {
        let keys = &[("q", "text(256)"), ("title", "text(10)")];
        for path in [
            "/x/..%2Fsearch/issues",
            "/a/%2E%2E/%2Fsearch/issues",
            "/%2Fsearch/issues",
            "/x/%2e/..%2fsearch",
        ] {
            assert_eq!(rest_at(path, keys).as_deref(), Some(SEARCH), "{path}");
        }
    }

    #[test]
    fn a_path_that_climbs_above_its_root_is_refused() {
        for path in [
            format!("/%2e%2e{}", endpoint()),
            "/..".to_string(),
            "/x/../..".to_string(),
            "/x/%2E%2E%2F%2e%2e/items".to_string(),
        ] {
            assert_eq!(rest_at(&path, &[]).as_deref(), Some(CLIMB), "{path}");
        }
        // Of every kind: a sink and a route of kind GraphQL too.
        for n in [1, 2] {
            let mut t = api("adapter-routes.sample.json");
            t["routes"][n]["path"] = json!(format!("/x/%2E%2E/..{}", endpoint()));
            assert_eq!(
                refused(t.to_string().as_bytes()).as_deref(),
                Some(CLIMB),
                "route {n}"
            );
        }
    }

    /// An escaped `/` that names no endpoint or search passes, and so does
    /// a segment a `..` takes back.
    #[test]
    fn a_decoded_path_of_no_endpoint_or_search_passes() {
        let text = &[("title", "text(10)"), ("Q", "number")];
        for path in [
            "/items/%2Fx/notes".to_string(),
            "/items/a%2Fb/%2e/notes".to_string(),
            "/search/..%2Fitems".to_string(),
            "/x/%2E%2E/search%2F..".to_string(),
            format!("{}/..%2Fitems", endpoint()),
        ] {
            assert_eq!(rest_at(&path, text), None, "{path}");
        }
    }

    /// Every route table in the tree still loads: the schema's sample.
    /// The built-in GitHub adapter is native and carries no routes.json.
    #[test]
    fn every_route_table_in_the_tree_loads() {
        let sample = api("adapter-routes.sample.json");
        assert_eq!(refused(sample.to_string().as_bytes()), None);
    }

    /// The operation names the GitHub adapter's table holds, all 63, fit
    /// the schema and the reader, and so do names the 2.0 pattern took,
    /// such as a..b and a.; a leading digit, _ or ., a dash, a space and
    /// an empty name do not.
    #[test]
    fn the_operation_pattern_takes_the_adapter_names_and_every_older_one() {
        let schema = api("adapter-routes.schema.json");
        let mut t = api("adapter-routes.sample.json");
        t.as_object_mut().unwrap().remove("methods");
        let takes = |t: &Value| fits(t, &schema) && refused(t.to_string().as_bytes()).is_none();
        let adapter = [
            "tickets.notes",
            "code_host.releases",
            "labels.create",
            "labels.update",
            "BoardMoreFiles",
            "BoardOnePull",
            "BoardOnePullClosers",
            "BoardPulls",
            "BoardPullsFiles",
            "BodiesHistory",
            "BodyEdit",
            "Branch",
            "BranchChecks",
            "ChangeComments",
            "ChangeEdits",
            "ChangeEditsComments",
            "ChangeRepository",
            "ClosedMarked",
            "ClosedSince",
            "CommentEdits",
            "CommentsHistory",
            "ForgeIssueTypes",
            "ForgeTypeEvents",
            "IssueBlockers",
            "IssueEvents",
            "IssueEventsLast",
            "IssueFirst",
            "IssueFirstLast",
            "IssueFirstWhole",
            "IssueList",
            "IssueMentions",
            "IssueParents",
            "IssueParts",
            "IssueTypes",
            "IssuesWithClosers",
            "Items",
            "ItemsWithState",
            "Label",
            "LabelsHeld",
            "LabelsWithIds",
            "OneTag",
            "OpenWork",
            "OpenWorkChanges",
            "OpenWorkEvents",
            "OpenWorkEventsChanges",
            "PullEvents",
            "PullEventsLast",
            "PullsByNumber",
            "PullsByNumberBodies",
            "PullsByNumberViewer",
            "PullsByNumberViewerBodies",
            "PullsList",
            "PullsListBodies",
            "PullsListViewer",
            "PullsListViewerBodies",
            "Repository",
            "SearchCount",
            "SearchIssues",
            "SearchIssuesPage",
            "Tags",
            "Viewer",
            "code_host.download",
            "code_host.release_download",
        ];
        assert_eq!(adapter.len(), 63);
        for name in adapter.into_iter().chain(["a..b", "a.", "issues.get"]) {
            t["routes"][2]["operation"] = json!(name);
            assert!(takes(&t), "{name}");
        }
        for name in ["9Items", "_Items", ".items", "Issue-List", "Issue List", ""] {
            t["routes"][2]["operation"] = json!(name);
            assert!(!fits(&t, &schema), "the schema took {name:?}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took {name:?}"
            );
        }
    }

    /// A key the table does not know, a word none of its own and a key
    /// given twice are copied from the file into the reason: quoted, every
    /// character that does not print escaped, and cut.
    #[test]
    fn a_parse_error_shows_the_file_s_text_escaped_and_cut() {
        let k = format!("\u{1b}[2J\u{202e}{}\u{200b}", "x".repeat(200));
        let sample = api("adapter-routes.sample.json");
        let mut unknown = sample.clone();
        unknown[k.as_str()] = json!(1);
        let mut word = sample.clone();
        word["origins"][0]["credential"] = json!(k);
        let twice = sample.to_string().replacen(
            "\"intent\":{",
            "\"intent\":{\"\\u001bk\":\"number\",\"\\u001bk\":\"number\",",
            1,
        );
        let mut got = Vec::new();
        for (what, t) in [
            ("an unknown key", unknown.to_string()),
            ("an unknown word", word.to_string()),
            ("a key given twice", twice),
        ] {
            match refused(t.as_bytes()) {
                None => got.push(format!("{what}: read")),
                Some(why) => {
                    got.extend(super::super::super::unruly(&why).map(|e| format!("{what}: {e}")))
                }
            }
        }
        assert!(got.is_empty(), "{got:#?}");
    }
}
