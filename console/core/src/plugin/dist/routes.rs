//! An adapter's route table at `dist/routes.json` (#3301): mapping 1 of
//! the adapter's port, as `api/adapter-routes.schema.json` describes it.
//! The plugin renders it and its release carries it; the factory reads it
//! only from the released package, by its vetted hash (#3345). Vetting
//! reads it as data, every object closed, and holds it to the schema's
//! words and patterns; a test holds this reader and the schema to the
//! same samples. A field left out is absent, and a `null` is refused in
//! every field, as the schema refuses it, and so is a port method or an
//! intent field given twice, and a variable a route declares twice. A
//! graphql route names a persisted operation of `dist/operations.json`
//! (#3341), and `methods` lists each port method's routes; vetting holds
//! the two files to each other. Beyond the schema, vetting refuses a route
//! of kind GraphQL that declares a query key, a path that climbs above
//! its root, and a write whose variables the component gives: the source
//! word `adapter` stands on a read alone. A variable may carry words
//! rows: pairs of a kind the caller's rule makes and the site's word it
//! stands for, held to the kinds the rule allows and refused on a
//! variable the call does not fill. Which path a route may take is no
//! word of this file: it is the reach's, and the fit of a table inside
//! its reach runs beside this read, in [`super::read_adapter`].
//!
//! `read`, private to core, runs every check vetting runs on the file and
//! gives the table back as typed data, so vetting and the host read a
//! table one way. The host reads an adapter's table and operations
//! together through [`super::read_adapter`], which holds the two files to
//! each other as vetting does, fits them to the entry's reach, and reads
//! a table no other way.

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
/// let a = read_adapter(b"{}", None, None).ok();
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
    /// The media type the route asks for. Public beside `path` and
    /// `method`: the host walls its downloads by the words the row
    /// itself names (tehas-app/tehas-factory#5557).
    pub accept: Option<String>,
    /// The table's word for how large an answer is. Public beside
    /// `accept`, for the same wall.
    pub expect_size: Option<String>,
    /// The table's word for how far the route pages.
    pub(crate) limit: Option<String>,
    /// What the route waits for, when the table gives it a `when`.
    pub(crate) when: Option<When>,
    /// The route's variables.
    pub variables: Vec<Variable>,
}

impl Route {
    /// Whose token the route's call carries, as the route itself says.
    /// The vet asks it of a row the credential ports answer alone: the
    /// table's methods name no such method, so the route's own word is
    /// the credential's only witness outside the reader.
    pub fn credential(&self) -> Credential {
        self.credential
    }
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

/// A variable of a route, by its name, with its ty, where its value
/// comes from, and the rows that turn the caller's words into the site's.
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
    /// The rows that turn each word of the call into the site's word, in
    /// the table's order. None where the variable fills verbatim.
    pub words: Vec<Word>,
}

/// One words row of a variable: the caller's kind word and the site's
/// word it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Word {
    /// The kind the caller's rule makes, in the word the call gives it:
    /// a word of the happened kinds of `api/adapter/adapter.wit`.
    pub kind: String,
    /// The site's word the row stands for.
    pub word: String,
}

words! {
    /// Where a variable's value comes from, as the table names it. One
    /// meaning everywhere: `instance`, `argument` and `intent` are filled
    /// by the host, and `adapter` is given by the component and held to
    /// its type. A rest route where the component gives the value says
    /// `adapter`, never `argument`; `read` refuses a variable the
    /// component gives on a write, and the fit refuses one in the path of
    /// a write under a root that the reach's `chosen` does not name. The
    /// two credential words, `taken` and `holder`, are read so the
    /// vocabulary stands whole, and `read` admits a route that binds
    /// either only as one of the credential ports' own rows, held to its
    /// five bounds: the ports answer those rows, only the vetted entry's
    /// exact rows send them, and the host loads them and never plans one.
    pub enum Source, read as SourceWord in "lowercase" {
        /// The host's instance, such as its repository.
        Instance,
        /// The port call's argument of the variable's name.
        Argument,
        /// A field of the typed intent core sends with the call.
        Intent,
        /// The component gives it, held to its type. Never on a write.
        Adapter,
        /// The figure the write takes from the answer of a read this
        /// very call made. It stands on a write alone, typed number, on
        /// the one remove route and variable the vetted entry's reach
        /// names as its carrier; `read` holds every other bound, and the
        /// host holds the send to the call's own reading.
        Carried,
        /// The figure the call took from an earlier answer of the same
        /// call. The credential ports answer it and it never reaches the
        /// component: `read` reads the word, so the vocabulary stands
        /// whole with the schema's, and admits it only on a row of the
        /// credential ports.
        Taken,
        /// The App's own id and secret, which its holder gives into the
        /// body of a write alone. Read like the taken word and admitted
        /// by `read` the same way, on a post of no credential alone: the
        /// holder's own value, which the component never sends.
        Holder,
    }
}

impl Source {
    /// The word this source is read as. A test holds the words of every
    /// variant to the enum of `api/adapter-routes.schema.json`: schema
    /// and reader name one vocabulary. The match is exhaustive on
    /// purpose: a new variant stops the build until its word joins it.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Instance => "instance",
            Self::Argument => "argument",
            Self::Intent => "intent",
            Self::Adapter => "adapter",
            Self::Carried => "carried",
            Self::Taken => "taken",
            Self::Holder => "holder",
        }
    }
}

/// The words that name a repository or an account: a carried figure
/// never wears one of these names, as the plugin's table law holds its
/// one figure to no locator's name either.
const LOCATORS: [&str; 7] = ["owner", "name", "repo", "org", "user", "account", "login"];

/// The four credential words: the values the host fills with its own,
/// the instance's word and the credential ports' client, code and link,
/// as the plugin's table of its credential routes binds each to one
/// route. The host fills each whole, so each stands bare alone: never
/// inside a list, never with a `?`, never as the ty of an intent field
/// or of a query key, and only on a variable whose source the host fills itself.
const CREDENTIAL_WORDS: [&str; 4] = ["word", "client", "code", "link"];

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
        #[serde(default)]
        words: Vec<Word>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Word {
        kind: String,
        word: String,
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
            words: v
                .words
                .into_iter()
                .map(|w| super::Word {
                    kind: w.kind,
                    word: w.word,
                })
                .collect(),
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
/// no leading 0. The four credential words of [`CREDENTIAL_WORDS`] stand
/// bare alone: the host fills each whole, so none wears `?` and none
/// stands inside a list.
fn ty(s: &str) -> bool {
    if CREDENTIAL_WORDS.contains(&s) {
        return true;
    }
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
        "number"
            | "bigid"
            | "sha"
            | "ref"
            | "tag"
            | "filename"
            | "label"
            | "login"
            | "datetime"
            | "bool"
            | "cursor"
    )
}

/// The kinds a words row may name: the words of the happened kinds of
/// `api/adapter/adapter.wit`, which the caller's rule makes. The list is
/// closed and fails closed, as the route kind's is: a row of a kind the
/// rule does not name needs a newer factory.
fn row_kind(s: &str) -> bool {
    matches!(
        s,
        "marked"
            | "unmarked"
            | "kind"
            | "priority"
            | "blocker-added"
            | "blocker-removed"
            | "assigned"
            | "unassigned"
            | "targeted"
            | "retitled"
            | "closed"
            | "reopened"
            | "unknown"
    )
}

/// `s` percent-decoded where a `%` is followed by two hex digits; any
/// other byte is kept. Shared with the fit beside it.
pub fn decoded(s: &str) -> String {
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
/// which core cannot reach. Shared with the fit beside it, which asks it
/// of the reach's persisted word.
pub fn names(s: &str, word: &str) -> bool {
    s.get(..word.len())
        .is_some_and(|h| h.eq_ignore_ascii_case(word))
        && !s[word.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
}

/// The segments of `path` as a server may read it: the whole path
/// percent-decoded, as the wasm gate decodes it, then split at `/`, each
/// `.` dropped and each `..` taking back the segment before it, and the
/// empty segments at the end dropped. None when a `..` climbs above the
/// root. A private copy for core: the gate itself refuses an escaped `/`
/// and any dot segment outright. Shared with the fit beside it, which
/// reads a route's path as the gate would.
pub fn plain_segments(path: &str) -> Option<Vec<String>> {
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

/// Why route `r` would send what the load holds back: a path of any kind
/// that climbs above its root, or a route of kind GraphQL that declares a
/// query key. Which path a route may take, and which keys a search route
/// takes, are the reach's and the gate's, read on the path decoded whole;
/// the reader of a table names no path word of its own.
fn unheld(r: &Route) -> Option<&'static str> {
    if r.path
        .as_deref()
        .is_some_and(|p| plain_segments(p).is_none())
    {
        return Some("a route's path climbs above its root");
    }
    if r.kind == RouteKind::Graphql && !r.keys.is_empty() {
        return Some("a route of kind GraphQL takes no query key");
    }
    None
}

/// Whether route `r` changes what the supplier holds: a mutation, or a
/// route of no persisted operation that asks by a write method. A sink
/// asks by none and writes as its method says. The fit reads it for the
/// laws of the write path, and the host for the ports that read.
pub fn writes(r: &Route) -> bool {
    match r.kind {
        RouteKind::Graphql => r.op_type == Some(OperationType::Mutation),
        _ => r.method.is_some_and(|m| {
            matches!(
                m,
                Method::Post | Method::Patch | Method::Put | Method::Delete
            )
        }),
    }
}

/// Whether route `r` binds a taken or holder value: a figure of an
/// earlier answer of the same call, or the holder's assertion. Such a
/// route is never planned and never sent of the component's call: the
/// host leaves it out of the plan by these very words, and the fit
/// passes a naming method over for routes of this kind alone. One
/// function answers the question, so the fit and the plan can not part.
pub fn is_ports_row(r: &Route) -> bool {
    r.variables
        .iter()
        .any(|v| matches!(v.source, Source::Taken | Source::Holder))
}

/// Whether route `r` is one of the credential ports' own, wholly: it
/// binds a taken figure or a holder value, asks by the App's credential
/// or a taken one, or names one of the ports' operations. The host
/// loads such a route and leaves it out of every plan: the ports answer
/// it from the vetted entry's exact rows alone, and the component's
/// call never carries it. The fit keeps its narrow question,
/// [`is_ports_row`]: it passes a naming method over for routes that
/// bind such a value alone, so a component method naming any other
/// route of the ports is still refused.
pub fn is_ports_route(r: &Route) -> bool {
    is_ports_row(r)
        || matches!(r.credential, Credential::App | Credential::Taken)
        || r.operation.starts_with("credentials.")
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
        if r.keys.iter().any(|(_, ty_word)| !ty(ty_word)) {
            return say("a key's ty is a word of host/docs/contract.md");
        }
        // A key's value comes from the plugin's request, none from the host.
        if (r.keys.iter()).any(|(_, ty)| CREDENTIAL_WORDS.contains(&ty.as_str())) {
            return say("a key's ty names no credential word of the host");
        }
        if r.when
            .as_ref()
            .is_some_and(|w| !(100..=599).contains(&w.status))
        {
            return say("a status is 100 to 599");
        }
        let name = |b: u8| lower(b) || b.is_ascii_digit() || b == b'_' || b == b'-';
        if r.variables.iter().any(|v| !word(&v.name, lower, name)) {
            return say("a variable's name is a-z, then a-z, 0-9, _ and -");
        }
        if r.variables.iter().any(|v| !ty(&v.ty)) {
            return say("a variable's ty is a word of host/docs/contract.md");
        }
        // The four credential words are the host's to fill: their values
        // are the instance's own word and the credential ports' client,
        // code and link, which the ports answer and nothing else gives.
        // A variable of one stands on the instance, the taken figure or
        // the holder alone. The call's argument, the call's intent and
        // the component's word each refuse the whole table, fail closed,
        // with a reason of its own naming route and variable.
        if let Some(v) = r.variables.iter().find(|v| {
            CREDENTIAL_WORDS.contains(&v.ty.as_str())
                && !matches!(v.source, Source::Instance | Source::Taken | Source::Holder)
        }) {
            return Err(format!(
                "{}: {}: a credential word is the host's to fill",
                super::super::shown(&r.operation, true),
                super::super::shown(&v.name, true)
            ));
        }
        let site_word = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_';
        if r.variables.iter().any(|v| {
            v.words
                .iter()
                .any(|w| !word(&w.word, |b| b.is_ascii_uppercase(), site_word))
        }) {
            return say("a word row's word is A-Z, then A-Z, 0-9 and _");
        }
        if r.variables
            .iter()
            .any(|v| v.words.iter().any(|w| !row_kind(&w.kind)))
        {
            return say("a word row's kind is a happened kind of api/adapter/adapter.wit");
        }
        for v in &r.variables {
            // Rows turn the words of the call: only a variable the call
            // fills, of source argument or intent, stands with rows.
            // The list names the sources the call fills, negated, so a
            // source word added to the enumeration later is refused by
            // default.
            if !v.words.is_empty() && !matches!(v.source, Source::Argument | Source::Intent) {
                return Err(format!(
                    "{}: words rows stand on a variable the call fills",
                    super::super::shown(&r.operation, true)
                ));
            }
            let mut rows = std::collections::BTreeSet::new();
            if let Some(w) = v.words.iter().find(|w| !rows.insert((&w.kind, &w.word))) {
                return Err(format!(
                    "the variable {} gives the row {} of {} twice",
                    super::super::shown(&v.name, true),
                    super::super::shown(&w.kind, true),
                    super::super::shown(&w.word, true)
                ));
            }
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
        // The fourth source word holds its one meaning: the component
        // gives a value, held to its type. A persisted route answers by
        // its document alone, so the component gives no value there on a
        // mutation: what a write of no persisted operation puts in its
        // path is the fit's law, read beside the reach that names the
        // chosen writes.
        if r.kind == RouteKind::Graphql
            && writes(r)
            && r.variables.iter().any(|v| v.source == Source::Adapter)
        {
            return Err(format!(
                "{}: the component gives no value on a mutation",
                super::super::shown(&r.operation, true)
            ));
        }
        // The fifth source word holds its one meaning: the write takes
        // the figure from the answer of a read this very call made. It
        // is no general licence. The word stands on a route that writes
        // alone, never on a route of kind GraphQL, on one variable of
        // the table alone, typed number, of a name that is no locator's
        // and the very name the route's own path binds. A second
        // carrier, a text carrier, a carrier of a locator's name, a
        // carrier on a read, and a carrier the path does not bind each
        // refuse the whole mapping, fail closed: elsewhere the word
        // could stand for another item's figure. Which route the table
        // may carry is the reach's, named beside this read.
        for v in r.variables.iter().filter(|v| v.source == Source::Carried) {
            if r.kind == RouteKind::Graphql {
                return Err(format!(
                    "{}: a route of kind GraphQL carries no figure",
                    super::super::shown(&r.operation, true)
                ));
            }
            if !writes(r) {
                return Err(format!(
                    "{}: no read route carries a figure",
                    super::super::shown(&r.operation, true)
                ));
            }
            if v.ty != "number" {
                return Err(format!(
                    "{}: {}: a carried figure is a number",
                    super::super::shown(&r.operation, true),
                    super::super::shown(&v.name, true)
                ));
            }
            if LOCATORS.contains(&v.name.as_str()) {
                return Err(format!(
                    "{}: {}: a locator's name carries no figure",
                    super::super::shown(&r.operation, true),
                    super::super::shown(&v.name, true)
                ));
            }
            let bound = format!("{{{}}}", v.name);
            if !r
                .path
                .as_deref()
                .is_some_and(|p| p.split('/').any(|s| s == bound))
            {
                return Err(format!(
                    "{}: {}: the path binds no figure of its name",
                    super::super::shown(&r.operation, true),
                    super::super::shown(&v.name, true)
                ));
            }
        }
        // A route binds a taken figure or a holder value only as one of
        // the credential ports' own rows: the ports answer them, only
        // the vetted entry's exact rows send them, and the host loads
        // them and never plans one. The reader admits such a row under
        // five bounds, each refusal with a reason of its own and a law
        // of its own, fail closed: the row is of the kind rest, never
        // the persisted one; its credential is the App's, the taken one
        // or none, never the factory's and never the person's; its
        // operation is one of the credentials' or it carries the taken
        // credential itself; no variable of it takes a value the call
        // or the component gives; and a holder value stands on a post
        // of no credential alone, out of the path. The two arms inside
        // the host's plan keep the hold whole for every other route.
        if r.variables
            .iter()
            .any(|v| matches!(v.source, Source::Taken | Source::Holder))
        {
            // The standing read's one exception, judged by the method
            // (DS7 3.4, tehas-app/tehas-factory#5243): the permission
            // route of the standing pair carries the factory's
            // credential, is named by the standing port method, and its
            // only taken value is the login `account-login`, the figure
            // the account read filled. The host reads that row itself,
            // beside the credential rows, and the entry's row of the
            // standing method holds it. Every other taken value on
            // every other route meets these refusals as now.
            let standing_read = r.kind == RouteKind::Rest
                && r.credential == Credential::Factory
                && !r.variables.iter().any(|v| v.source == Source::Holder)
                && r.variables
                    .iter()
                    .all(|v| v.source != Source::Taken || v.name == "account-login")
                && r.variables
                    .iter()
                    .any(|v| v.source == Source::Taken && v.name == "account-login")
                && t.methods.iter().flatten().any(|(name, m)| {
                    name == "identity.standing" && m.operations.contains(&r.operation)
                });
            if r.kind != RouteKind::Rest {
                return Err(format!(
                    "{}: a ports' row is of the kind rest alone",
                    super::super::shown(&r.operation, true)
                ));
            }
            if matches!(r.credential, Credential::Factory | Credential::Person) && !standing_read {
                return Err(format!(
                    "{}: a ports' row carries the factory's or the person's credential",
                    super::super::shown(&r.operation, true)
                ));
            }
            if !r.operation.starts_with("credentials.")
                && r.credential != Credential::Taken
                && !standing_read
            {
                return Err(format!(
                    "{}: a ports' row names no credentials operation and carries no taken credential",
                    super::super::shown(&r.operation, true)
                ));
            }
            if let Some(v) = r.variables.iter().find(|v| {
                matches!(
                    v.source,
                    Source::Adapter | Source::Argument | Source::Intent | Source::Carried
                )
            }) {
                return Err(format!(
                    "{}: {}: a ports' row fills no value the call or the component gives",
                    super::super::shown(&r.operation, true),
                    super::super::shown(&v.name, true)
                ));
            }
            if let Some(v) = r.variables.iter().find(|v| v.source == Source::Holder) {
                let bound = format!("{{{}}}", v.name);
                if r.method != Some(Method::Post)
                    || r.credential != Credential::None
                    || r.path
                        .as_deref()
                        .is_some_and(|p| p.split('/').any(|s| s == bound))
                {
                    return Err(format!(
                        "{}: {}: a holder value stands on a post of no credential alone, out of the path",
                        super::super::shown(&r.operation, true),
                        super::super::shown(&v.name, true)
                    ));
                }
            }
        }
    }
    // One carrier in the table, as one path row stands in the carrier
    // table: a second figure, here or on another route, refuses the
    // whole mapping.
    if t.routes
        .iter()
        .flat_map(|r| &r.variables)
        .filter(|v| v.source == Source::Carried)
        .count()
        > 1
    {
        return Err("the table carries one figure on the one named remove route".to_string());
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
            // An intent field is the call's own value: none of the four
            // credential words, which the host fills alone, stands as
            // its ty.
            if CREDENTIAL_WORDS.contains(&ty_word.as_str()) {
                return say("an intent field's ty names no credential word of the host");
            }
        }
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::{read, Credential, Method, OperationType, Pool, RouteKind, Source, Word};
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
            .map(|v| (v.name.as_str(), v.ty.as_str(), v.source, v.words.clone()))
            .collect();
        assert_eq!(
            vars,
            [(
                "number",
                "number?",
                Source::Argument,
                vec![
                    Word {
                        kind: "closed".to_string(),
                        word: "CLOSED_EVENT".to_string(),
                    },
                    Word {
                        kind: "reopened".to_string(),
                        word: "REOPENED_EVENT".to_string(),
                    },
                ]
            )]
        );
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
        t["routes"][2]["variables"][0]
            .as_object_mut()
            .unwrap()
            .remove("words");
        t["routes"][0]["variables"][0]["source"] = json!("intent");
        let got = read(t.to_string().as_bytes()).unwrap();
        assert_eq!(got.methods, None);
        assert_eq!(got.routes[2].op_type, None);
        assert!(got.routes[2].variables[0].words.is_empty());
        assert_eq!(got.routes[0].variables[0].source, Source::Intent);
    }

    /// The schema's enumeration of a variable's source and the reader's
    /// variants name one vocabulary: the lists are equal word for word,
    /// every word of the schema reads as the variant it names, and no
    /// other word reads. The component's word, `adapter`, is pinned here
    /// as much as the three the host fills.
    #[test]
    fn the_schema_names_the_sources_the_reader_reads() {
        let schema = api("adapter-routes.schema.json");
        let at = "/properties/routes/items/properties/variables/items/properties/source/enum";
        let words: Vec<&str> = schema
            .pointer(at)
            .expect("the schema enumerates a variable's source")
            .as_array()
            .expect("the enumeration is a list")
            .iter()
            .map(|w| w.as_str().expect("the enumeration holds words"))
            .collect();
        let read: Vec<&str> = [
            Source::Instance,
            Source::Argument,
            Source::Intent,
            Source::Adapter,
            Source::Carried,
            Source::Taken,
            Source::Holder,
        ]
        .into_iter()
        .map(Source::word)
        .collect();
        assert_eq!(words, read, "schema and reader name one vocabulary");
        // Every word of the schema reads as a table's variable, and no
        // word outside it does. `carried` is no word to stand in
        // anywhere: the reader holds it to the one bound carrier, so it
        // is read on the carrier row by `the_carried_word_stands_on_the_
        // one_bound_carrier_alone` and takes here only its place in the
        // vocabulary. The two credential words are read too, and a row
        // that binds one stands only as a ports' row: each of them
        // appears on the plain sample only in
        // `a_taken_value_on_another_route_is_refused` and its holder
        // twin, where the refusal is the point.
        for word in words
            .iter()
            .filter(|w| !["carried", "taken", "holder"].contains(w))
            .chain(std::iter::once(&"component"))
        {
            let mut t = api("adapter-routes.sample.json");
            t["routes"][0]["variables"][0]["source"] = json!(word);
            let held = refused(t.to_string().as_bytes());
            if *word == "component" {
                assert!(held.is_some(), "the reader took a source of no variant");
            } else {
                assert_eq!(held, None, "the reader refused its own word {word}");
            }
        }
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
            ("/routes/0/variables/0/name", json!("-owner")),
            ("/routes/0/variables/0/source", json!("env")),
            (
                "/routes/2/variables/0/words",
                json!({"kind": "closed", "word": "CLOSED_EVENT"}),
            ),
            ("/routes/2/variables/0/words/0", json!("closed")),
            ("/routes/2/variables/0/words/1", json!({"kind": "closed"})),
            ("/routes/2/variables/0/words/0/kind", json!("Closed")),
            ("/routes/2/variables/0/words/0/word", json!("closed_event")),
            ("/routes/2/variables/0/words/0/word", json!(7)),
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
            "/routes/2/variables/0/words",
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
            ("/routes/2/variables/0", "turn"),
            ("/routes/2/variables/0/words/0", "as"),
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

    /// The four credential words are the host's to fill: the instance's
    /// own word and the credential ports' client, code and link. A
    /// variable of one stands on the instance, the taken figure or the
    /// holder alone; the call's argument, the call's intent and the
    /// component's word each refuse the whole table, with a reason of
    /// its own naming route and variable.
    #[test]
    fn a_credential_word_at_another_source_is_refused() {
        let sample = api("adapter-routes.sample.json");
        for word in ["word", "client", "code", "link"] {
            for source in ["argument", "adapter", "intent"] {
                let mut t = sample.clone();
                t["routes"][0]["variables"][0]["ty"] = json!(word);
                t["routes"][0]["variables"][0]["source"] = json!(source);
                assert_eq!(
                    refused(t.to_string().as_bytes()).as_deref(),
                    Some("issues.get: owner: a credential word is the host's to fill"),
                    "{word} at {source}"
                );
            }
        }
    }

    /// The host fills each credential word whole: the bare word is the
    /// only form a table may give, so none stands inside a list and none
    /// wears a `?`. Every dressed form reads as no word of the contract's
    /// list, fail closed.
    #[test]
    fn a_credential_word_wears_no_list_and_no_question() {
        for word in ["word", "client", "code", "link"] {
            for dressed in [
                format!("list({word})"),
                format!("list({word}?)"),
                format!("{word}?"),
            ] {
                let mut t = api("adapter-routes.sample.json");
                t["routes"][0]["variables"][0]["ty"] = json!(&dressed);
                assert_eq!(
                    refused(t.to_string().as_bytes()).as_deref(),
                    Some(
                        "a variable's ty is a word of host/docs/contract.md, as api/adapter-routes.schema.json has it"
                    ),
                    "{dressed}"
                );
            }
        }
    }

    /// An intent field is a value of the call, given with the typed
    /// intent: none of the four credential words, which the host fills
    /// alone, stands as an intent field's ty.
    #[test]
    fn an_intent_field_takes_no_credential_word() {
        for word in ["word", "client", "code", "link"] {
            let mut t = api("adapter-routes.sample.json");
            t["methods"]["code-host-writes.mark_change"]["intent"]["mark"] = json!(&word);
            assert_eq!(
                refused(t.to_string().as_bytes()).as_deref(),
                Some(
                    "an intent field's ty names no credential word of the host, as api/adapter-routes.schema.json has it"
                ),
                "{word}"
            );
        }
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
            "filename",
            "label",
            "login",
            "datetime",
            "bool",
            "cursor",
            "text(1)",
            "text(4294967295)",
            "number?",
            "cursor?",
            "list(cursor)",
            "list(label)",
            "list(label?)",
            "list(text(255)?)?",
            "word",
            "client",
            "code",
            "link",
        ] {
            let mut t = sample.clone();
            t["routes"][0]["variables"][0]["ty"] = json!(word);
            assert_eq!(said(&t), None, "{word}");
        }
        for word in [
            "",
            "string",
            "id",
            "list(id)?",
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
            "words",
            "clients",
            "codes",
            "links",
            "filenames",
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
        // The list a word row's kind is held to: every kind the caller's
        // rule makes reads, and no other word does, however well the
        // schema shapes it.
        let schema = api("adapter-routes.schema.json");
        for word in [
            "marked",
            "unmarked",
            "kind",
            "priority",
            "blocker-added",
            "blocker-removed",
            "assigned",
            "unassigned",
            "targeted",
            "retitled",
            "closed",
            "reopened",
            "unknown",
        ] {
            let mut t = sample.clone();
            t["routes"][2]["variables"][0]["words"][0]["kind"] = json!(word);
            assert!(fits(&t, &schema), "the schema left the kind {word}");
            assert_eq!(said(&t), None, "{word}");
        }
        for word in ["labelling", "closed-", "unknown-kind", "targetedd"] {
            let mut t = sample.clone();
            t["routes"][2]["variables"][0]["words"][0]["kind"] = json!(word);
            assert!(
                fits(&t, &schema),
                "the schema refused a kind of its own shape: {word}"
            );
            assert_eq!(
                said(&t).as_deref(),
                Some("a word row's kind is a happened kind of api/adapter/adapter.wit, as api/adapter-routes.schema.json has it"),
                "{word:?}"
            );
        }
    }

    /// Rows turn the words of the call: they stand on a variable the call
    /// fills, and nowhere else. Two rows of one kind stand for the two
    /// words it turns into; the same row twice would send the word twice.
    #[test]
    fn words_rows_stand_where_the_call_fills_the_variable() {
        let rows = |t: &Value, at: &str, source: &str| {
            let mut t = t.clone();
            t.pointer_mut(at).unwrap()["source"] = json!(source);
            t.pointer_mut(at).unwrap()["words"] =
                json!([{"kind": "closed", "word": "CLOSED_EVENT"}]);
            refused(t.to_string().as_bytes())
        };
        let sample = api("adapter-routes.sample.json");
        let held = Some("issues.get: words rows stand on a variable the call fills");
        for source in ["instance", "adapter", "carried", "taken", "holder"] {
            assert_eq!(
                rows(&sample, "/routes/0/variables/0", source).as_deref(),
                held,
                "{source}"
            );
        }
        for source in ["argument", "intent"] {
            assert_eq!(
                rows(&sample, "/routes/0/variables/0", source),
                None,
                "{source}"
            );
        }
        let mut t = sample.clone();
        t["routes"][2]["variables"][0]["words"] = json!([
            {"kind": "targeted", "word": "MILESTONED_EVENT"},
            {"kind": "targeted", "word": "DEMILESTONED_EVENT"}
        ]);
        assert_eq!(
            refused(t.to_string().as_bytes()),
            None,
            "one kind, two words"
        );
        let mut t = sample.clone();
        t["routes"][2]["variables"][0]["words"] = json!([
            {"kind": "closed", "word": "CLOSED_EVENT"},
            {"kind": "closed", "word": "CLOSED_EVENT"}
        ]);
        assert_eq!(
            refused(t.to_string().as_bytes()).as_deref(),
            Some("the variable number gives the row closed of CLOSED_EVENT twice")
        );
    }

    /// The sample with its first route, of kind rest, at `path` with `keys`.
    fn rest_at(path: &str, keys: &[(&str, &str)]) -> Option<String> {
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["path"] = json!(path);
        t["routes"][0]["keys"] = json!(keys);
        refused(t.to_string().as_bytes())
    }

    /// A query key's type is held to the same words as a variable's,
    /// after its name has been checked.
    #[test]
    fn a_key_takes_a_word_of_the_contract() {
        const WHY: &str = "a key's ty is a word of host/docs/contract.md, as api/adapter-routes.schema.json has it";
        for keys in [
            &[("q", "text(256)"), ("about", "string")][..],
            &[("q", "text(256)"), ("title", " text(10)")][..],
            &[("q", "text(256)"), ("title", "Text (10)")][..],
        ] {
            for path in ["/search/issues", "/items/{owner}"] {
                let said = rest_at(path, keys);
                assert_eq!(said.as_deref(), Some(WHY), "{path} {keys:?}");
            }
        }
        assert_eq!(
            rest_at(
                "/search/issues",
                &[("q", "text(256)"), ("title", "text(10)")]
            ),
            None
        );
        assert_eq!(
            rest_at("/search/issues", &[("9title", "string")]).as_deref(),
            Some(
                "a key's name is A-Z, a-z and _, then those and 0-9, as api/adapter-routes.schema.json has it"
            )
        );
        assert_eq!(
            refused(api("adapter-routes.sample.json").to_string().as_bytes()),
            None
        );
    }

    /// The host fills its four words itself: a key's type is none of them, at any path.
    #[test]
    fn a_key_takes_no_credential_word() {
        const WHY: &str = "a key's ty names no credential word of the host, as api/adapter-routes.schema.json has it";
        for word in ["word", "client", "code", "link"] {
            for path in ["/search/issues", "/items/{owner}"] {
                let said = rest_at(path, &[("q", "text(256)"), ("title", word)]);
                assert_eq!(said.as_deref(), Some(WHY), "{word} at {path}");
            }
        }
    }

    /// The path of the sample's route of kind GraphQL.
    fn endpoint() -> String {
        api("adapter-routes.sample.json")["routes"][2]["path"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// The reader of a table names no path word of its own: which path
    /// takes which place, and which keys a search route takes, are the
    /// reach's and the gate's, read with the entry's words. A table of
    /// the sample's shape loads whatever its paths and keys say; the fit
    /// beside the read refuses one that strays from the reach.
    #[test]
    fn the_reader_names_no_path_word_of_its_own() {
        let mut t = api("adapter-routes.sample.json");
        for path in [
            endpoint(),
            "/GraphQL/".to_string(),
            "/%67raphql".to_string(),
            "/items/{owner}/{number}".to_string(),
        ] {
            t["routes"][2]["path"] = json!(path);
            assert_eq!(refused(t.to_string().as_bytes()), None, "{path}");
        }
        let free = &[("q", "text(256)"), ("title", "text(10)")];
        for path in [
            "/search/issues".to_string(),
            format!("{}x", endpoint()),
            format!("{}/x", endpoint()),
            "/GraphQL/".to_string(),
            format!("/api{}", endpoint()),
        ] {
            assert_eq!(rest_at(&path, free), None, "{path}");
            assert_eq!(rest_at(&path, &[]), None, "{path} of no key");
        }
        // A sink at any path passes the reader too: the fit is the one
        // that must find it a root, a row, or an origin of no credential.
        let mut t = api("adapter-routes.sample.json");
        t["routes"][1]["path"] = json!(endpoint());
        assert_eq!(refused(t.to_string().as_bytes()), None);
    }

    /// The vocabulary of the source column is one: every word of the
    /// schema's enum is a variant of the reader, and every variant's word
    /// is in the schema. `adapter` is a word of both, and the fourth.
    #[test]
    fn the_source_words_of_the_schema_are_the_readers() {
        use super::Source;
        let schema = api("adapter-routes.schema.json");
        let listed: Vec<String> = schema
            .pointer("/properties/routes/items/properties/variables/items/properties/source/enum")
            .expect("the schema lists its source words")
            .as_array()
            .expect("the list is one")
            .iter()
            .map(|w| w.as_str().expect("a word").to_string())
            .collect();
        let variants = [
            Source::Instance,
            Source::Argument,
            Source::Intent,
            Source::Adapter,
            Source::Carried,
            Source::Taken,
            Source::Holder,
        ];
        let words: Vec<String> = variants.iter().map(|v| v.word().to_string()).collect();
        assert_eq!(listed, words, "schema and reader name one vocabulary");
        for word in &listed {
            // The reader reads each schema word, and reads it as the
            // variant whose word it is.
            let read: super::SourceWord =
                serde_json::from_value(json!(word)).expect("the reader takes the schema word");
            assert_eq!(Source::from(read).word(), word, "{word}");
        }
    }

    /// The fourth word's discipline, held where every reader of the
    /// table passes: a persisted route answers by its document alone, so
    /// the component gives no value there on a mutation. A route of no
    /// persisted operation loads with the component's word in its path:
    /// which writes may carry it is the fit's law, read beside the reach
    /// that names the chosen writes, and the table_tests hold it.
    #[test]
    fn the_component_gives_no_value_on_a_mutation() {
        // The sample's read of kind rest, of method GET, already names a
        // variable: `adapter` on it loads, and so does a sink that asks
        // by no method of its own.
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["variables"][0]["source"] = json!("adapter");
        assert_eq!(refused(t.to_string().as_bytes()), None, "adapter on a read");
        for route in [0, 1] {
            // The sample's read, and its sink: each made a write by POST
            // with a variable the component gives. The reader loads
            // them: it names no path word, and the fit is the one that
            // knows the chosen list.
            let mut t = api("adapter-routes.sample.json");
            t["routes"][route]["method"] = json!("POST");
            t["routes"][route]["variables"] =
                json!([{"name": "item", "ty": "number", "source": "adapter"}]);
            assert_eq!(
                refused(t.to_string().as_bytes()),
                None,
                "route {route} of the component's word"
            );
        }
        // The persisted write, the sample's own document made a mutation,
        // is refused with a variable the component gives and loads with
        // the call's own.
        let mut t = api("adapter-routes.sample.json");
        t["routes"][2]["type"] = json!("mutation");
        t["routes"][2]["variables"] =
            json!([{"name": "number", "ty": "number?", "source": "adapter"}]);
        let why = refused(t.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.contains("the component gives no value on a mutation"),
            "{why}"
        );
        t["routes"][2]["variables"] =
            json!([{"name": "number", "ty": "number?", "source": "argument"}]);
        assert_eq!(
            refused(t.to_string().as_bytes()),
            None,
            "a mutation of the call's argument"
        );
    }

    /// The alpha.5 table's one carrier row: the remove of an issue's
    /// waiting list, whose path carries the figure the call reads of the
    /// blocking issue (tehas-app/tehas-plugin-github#208). The sample
    /// with its first route made that row, and of no methods: the load
    /// reads routes and operations, and the methods go with them.
    fn carrier_table() -> Value {
        let mut t = api("adapter-routes.sample.json");
        t.as_object_mut().unwrap().remove("methods");
        t["routes"][0] = json!({
            "operation": "issues.unwait",
            "kind": "rest",
            "method": "DELETE",
            "path": "/repos/{owner}/{repo}/issues/{no}/dependencies/blocked_by/{issue_id}",
            "origin": "api",
            "pools": ["writes"],
            "credential": "factory",
            "variables": [
                {"name": "owner", "ty": "text(100)", "source": "instance"},
                {"name": "repo", "ty": "text(100)", "source": "instance"},
                {"name": "no", "ty": "number", "source": "intent"},
                {"name": "issue_id", "ty": "number", "source": "carried"}
            ]
        });
        t
    }

    /// The carrier's load laws, both ways, the plugin's table law read
    /// whole: the word stands on the one named remove route alone, on
    /// one variable typed number, of the very name its path binds and
    /// never a locator's, on a write alone. The shipped alpha.5 row
    /// validates against the schema and loads; a second figure, a text
    /// figure, a figure of a locator's name, a figure on a read, a
    /// figure the path does not bind, and a figure on a route of kind
    /// GraphQL each refuse the whole mapping, fail closed.
    #[test]
    fn the_carried_word_stands_on_the_one_bound_carrier_alone() {
        let schema = api("adapter-routes.schema.json");
        let t = carrier_table();
        assert!(fits(&t, &schema), "the schema left the carrier row");
        assert_eq!(
            refused(t.to_string().as_bytes()),
            None,
            "the shipped table's one carrier row loads whole"
        );
        // A second figure, on another route: one carrier stands in the
        // table, as one path row stands in the carrier table.
        let mut second = carrier_table();
        let again = second["routes"][0].clone();
        second["routes"]
            .as_array_mut()
            .expect("a list of routes")
            .push(again);
        second["routes"][1]["operation"] = json!("issues.unwaitAgain");
        assert_eq!(
            refused(second.to_string().as_bytes()).as_deref(),
            Some("the table carries one figure on the one named remove route")
        );
        // A figure of no number type.
        let mut soft = carrier_table();
        soft["routes"][0]["variables"][3]["ty"] = json!("text(8)");
        let why = refused(soft.to_string().as_bytes()).unwrap_or_default();
        assert!(why.contains("a carried figure is a number"), "{why}");
        // A figure of a locator's name.
        let mut locator = carrier_table();
        locator["routes"][0]["path"] =
            json!("/repos/{owner}/{repo}/issues/{no}/dependencies/blocked_by/{user}");
        locator["routes"][0]["variables"][3]["name"] = json!("user");
        let why = refused(locator.to_string().as_bytes()).unwrap_or_default();
        assert!(why.contains("a locator's name carries no figure"), "{why}");
        // A figure on a read: no read route carries.
        let mut read = carrier_table();
        read["routes"][0]["method"] = json!("GET");
        read["routes"][0]["pools"] = json!(["calls"]);
        let why = refused(read.to_string().as_bytes()).unwrap_or_default();
        assert!(why.contains("no read route carries a figure"), "{why}");
        // A figure the path does not bind: the figure is the position's
        // very name, and a variable of another name could stand for
        // another item's figure.
        let mut unbound = carrier_table();
        unbound["routes"][0]["variables"][3]["name"] = json!("blocker");
        let why = refused(unbound.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.contains("the path binds no figure of its name"),
            "{why}"
        );
        // A figure on a route of kind GraphQL: a persisted route
        // answers by its document and carries none.
        let mut persisted = carrier_table();
        persisted["routes"][2]["variables"] =
            json!([{"name": "issue_id", "ty": "number", "source": "carried"}]);
        let why = refused(persisted.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.contains("a route of kind GraphQL carries no figure"),
            "{why}"
        );
    }

    /// The credential ports' words are read, so the vocabulary stands
    /// whole with the schema's, and a route that binds one is refused
    /// unless it is one of the ports' own rows: the sample's read of the
    /// factory's credential that binds a taken figure refuses the whole
    /// table, naming the route and the credential it wears.
    #[test]
    fn a_taken_value_on_another_route_is_refused() {
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["variables"][0]["source"] = json!("taken");
        assert_eq!(
            refused(t.to_string().as_bytes()).as_deref(),
            Some("issues.get: a ports' row carries the factory's or the person's credential")
        );
    }

    /// Its twin for the holder word: the row stands only where the
    /// bounds let it, and a read of the factory's credential is no such
    /// place. Each word refuses alone, with a reason naming its own kind
    /// of row and nothing else.
    #[test]
    fn a_holder_value_on_another_route_is_refused() {
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["variables"][0]["source"] = json!("holder");
        assert_eq!(
            refused(t.to_string().as_bytes()).as_deref(),
            Some("issues.get: a ports' row carries the factory's or the person's credential")
        );
    }

    /// The first bound, rest alone: a persisted route answers by its
    /// document and binds no ports' row.
    #[test]
    fn a_ports_row_is_of_the_kind_rest_alone() {
        let mut t = api("adapter-routes.sample.json");
        t["routes"][2]["variables"] = json!([{"name": "grant", "ty": "number", "source": "taken"}]);
        let why = refused(t.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.ends_with("a ports' row is of the kind rest alone"),
            "{why}"
        );
    }

    /// The third bound: a rest row of none's credential must be one of
    /// the credentials' own operations; the taken credential itself
    /// stands beside the prefix, as the identity port gives it.
    #[test]
    fn a_ports_row_names_a_credentials_operation_or_wears_the_taken_credential() {
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["credential"] = json!("none");
        t["routes"][0]["variables"] = json!([{"name": "grant", "ty": "number", "source": "taken"}]);
        let why = refused(t.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.contains("names no credentials operation and carries no taken credential"),
            "{why}"
        );
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["credential"] = json!("taken");
        t["routes"][0]["variables"] = json!([{"name": "grant", "ty": "number", "source": "taken"}]);
        assert_eq!(
            refused(t.to_string().as_bytes()),
            None,
            "the taken credential alone admits the row"
        );
    }

    /// The fourth bound: no variable of the row takes a value the call
    /// or the component gives; the component's word, the call's argument
    /// and intent, and the carried figure each refuse the whole table.
    #[test]
    fn a_ports_row_fills_no_value_the_call_or_the_component_gives() {
        for word in ["adapter", "argument", "intent"] {
            let mut t = api("adapter-routes.sample.json");
            t["routes"][0]["credential"] = json!("none");
            t["routes"][0]["operation"] = json!("credentials.sneaky");
            t["routes"][0]["variables"] = json!([
                {"name": "grant", "ty": "number", "source": "taken"},
                {"name": "who", "ty": "login", "source": word}
            ]);
            let why = refused(t.to_string().as_bytes()).unwrap_or_default();
            assert!(
                why.contains("a ports' row fills no value the call or the component gives"),
                "{word}: {why}"
            );
        }
        // The carried figure reaches the row only past its own strict
        // hold, the one bound number of a write the path binds; the row
        // still fills no such value.
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["method"] = json!("POST");
        t["routes"][0]["credential"] = json!("none");
        t["routes"][0]["operation"] = json!("credentials.sneaky");
        t["routes"][0]["path"] = json!("/items/{owner}/{who}");
        t["routes"][0]["variables"] = json!([
            {"name": "grant", "ty": "number", "source": "taken"},
            {"name": "who", "ty": "number", "source": "carried"}
        ]);
        let why = refused(t.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.contains("a ports' row fills no value the call or the component gives"),
            "carried: {why}"
        );
    }

    /// The fifth bound: a holder value stands on a post of no credential
    /// alone, out of the path. A get, another credential and a path that
    /// binds the holder's own name each refuse the whole table.
    #[test]
    fn a_holder_value_stands_on_a_post_of_no_credential_alone() {
        let holder = || {
            let mut t = api("adapter-routes.sample.json");
            t["routes"][0]["operation"] = json!("credentials.exchange");
            t["routes"][0]["credential"] = json!("none");
            t["routes"][0]["method"] = json!("POST");
            t["routes"][0]["path"] = json!("/login/oauth/access_token");
            t["routes"][0]["variables"] =
                json!([{"name": "client-id", "ty": "client", "source": "holder"}]);
            t
        };
        let mut t = holder();
        t["routes"][0]["method"] = json!("GET");
        let why = refused(t.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.contains("a holder value stands on a post of no credential alone, out of the path"),
            "{why}"
        );
        let mut t = holder();
        t["routes"][0]["credential"] = json!("app");
        let why = refused(t.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.contains("a holder value stands on a post of no credential alone, out of the path"),
            "{why}"
        );
        let mut t = holder();
        t["routes"][0]["path"] = json!("/login/oauth/{client-id}");
        let why = refused(t.to_string().as_bytes()).unwrap_or_default();
        assert!(
            why.contains("a holder value stands on a post of no credential alone, out of the path"),
            "{why}"
        );
    }

    /// The admitted shape, as the published table gives it: the exchange
    /// post of none's credential with the holder's client words and the
    /// taken code, the mint post under the App's credential with its
    /// taken figure, and the identity read under the taken credential
    /// with its taken login. Each reads whole.
    #[test]
    fn the_ports_rows_of_the_published_shape_read() {
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["operation"] = json!("credentials.exchange");
        t["routes"][0]["credential"] = json!("none");
        t["routes"][0]["method"] = json!("POST");
        t["routes"][0]["path"] = json!("/login/oauth/access_token");
        t["routes"][0]["variables"] = json!([
            {"name": "client-id", "ty": "client", "source": "holder"},
            {"name": "client-secret", "ty": "client", "source": "holder"},
            {"name": "code", "ty": "code", "source": "taken"}
        ]);
        t["methods"]["tickets.extras"]["operations"][0] = json!("credentials.exchange");
        assert_eq!(refused(t.to_string().as_bytes()), None, "the exchange post");
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["operation"] = json!("credentials.token");
        t["routes"][0]["credential"] = json!("app");
        t["routes"][0]["method"] = json!("POST");
        t["routes"][0]["path"] = json!("/login/oauth/token");
        t["routes"][0]["variables"] = json!([{"name": "grant", "ty": "number", "source": "taken"}]);
        t["methods"]["tickets.extras"]["operations"][0] = json!("credentials.token");
        assert_eq!(refused(t.to_string().as_bytes()), None, "the mint post");
        let mut t = api("adapter-routes.sample.json");
        t["routes"][0]["operation"] = json!("identity.standing_permission");
        t["routes"][0]["credential"] = json!("taken");
        t["routes"][0]["variables"] =
            json!([{"name": "account-login", "ty": "login", "source": "taken"}]);
        t["methods"]["tickets.extras"]["operations"][0] = json!("identity.standing_permission");
        assert_eq!(refused(t.to_string().as_bytes()), None, "the identity read");
    }

    /// Each plain source still reads on every route: the four the host
    /// and the component fill stand together on the sample's read, and
    /// the carried word on the one bound carrier row. The two credential
    /// words read too, and a row that binds one stands only as a ports'
    /// row, held by the bounds in the laws beside this one.
    #[test]
    fn every_admitted_source_but_the_two_credential_words_reads() {
        for word in ["instance", "argument", "intent", "adapter"] {
            let mut t = api("adapter-routes.sample.json");
            t["routes"][0]["variables"][0]["source"] = json!(word);
            assert_eq!(refused(t.to_string().as_bytes()), None, "{word}");
        }
        let mut whole = api("adapter-routes.sample.json");
        whole["routes"][0]["variables"] = json!([
            {"name": "owner", "ty": "login", "source": "instance"},
            {"name": "number", "ty": "number", "source": "argument"},
            {"name": "mark", "ty": "label", "source": "intent"},
            {"name": "item", "ty": "text(8)", "source": "adapter"}
        ]);
        assert_eq!(
            refused(whole.to_string().as_bytes()),
            None,
            "the four together"
        );
        assert_eq!(
            refused(carrier_table().to_string().as_bytes()),
            None,
            "the carried word on its one row"
        );
    }

    /// The plugin's credential rows name their variables with a hyphen
    /// after the first letter: the bot's account read asks
    /// `account-login`, the sign in's client pair `client-id` and
    /// `client-secret`, and the factory reads that very table through
    /// [`super::read_adapter`]. So a name hyphenated in its body reads,
    /// schema and reader alike: the sample with such a name fits the
    /// schema and is not refused. The bent list above holds the twin: a
    /// name beginning with a hyphen, refused by both.
    #[test]
    fn a_variable_name_hyphenated_after_its_first_letter_reads() {
        let schema = api("adapter-routes.schema.json");
        for name in ["account-login", "client-id", "client-secret"] {
            let mut t = api("adapter-routes.sample.json");
            t["routes"][0]["variables"][0]["name"] = json!(name);
            assert!(fits(&t, &schema), "the schema left {name}");
            assert_eq!(refused(t.to_string().as_bytes()), None, "{name}");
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
    fn a_search_route_takes_whatever_keys_the_table_gives_it() {
        // The reader names no search word: which keys a search row takes,
        // and the one `q` among them, are the reach's and the gate's.
        let cases: &[&[(&str, &str)]] = &[
            &[("q", "text(256)")],
            &[("q", "text(256)"), ("state", "text(10)")],
            &[("q", "text(256)"), ("Q", "number")],
            &[("q", "text(256)"), ("page", "number"), ("page", "number")],
            &[("title", "text(10)")],
            &[],
        ];
        for keys in cases {
            assert_eq!(rest_at("/search/issues", keys), None, "{keys:?}");
        }
    }

    const CLIMB: &str = "a route's path climbs above its root";

    /// The path read whole: decoded, its `.` dropped and each `..` taken
    /// back, then split, so an escaped `/` hides no segment. The fit
    /// reads a route's path the same whole way, so an escape names no
    /// word of the reach plain that the path did not carry; the reader of
    /// the file loads them all.
    #[test]
    fn an_escaped_slash_hides_nothing_from_the_readers() {
        let word = &endpoint()[1..];
        for path in [
            format!("/%2F{word}"),
            format!("/%2f{word}"),
            format!("/x/..%2F{word}"),
            "/x/..%2Fsearch/issues".to_string(),
            "/%2Fsearch/issues".to_string(),
            "/x/%2e/..%2fsearch".to_string(),
            format!("{}/.", endpoint()),
            format!("{}/%2e/", endpoint()),
            format!("{}/x/..", endpoint()),
        ] {
            assert_eq!(rest_at(&path, &[("q", "text(256)")]), None, "{path}");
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
