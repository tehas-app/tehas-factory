//! The corpus laws of the host's answer check. The walk classifies
//! response keys by name, so it is sound only while every object-valued
//! key of every corpus operation is classified: a test-only tokenizer
//! over the compiled-in corpus holds it to that. Every operation of
//! the corpus is
//! a query rooted at the instance's repository, at `search`, at `viewer`
//! or at `nodes(ids:)`, names no fragment spread, aliases no proof key,
//! classifies every response key, and selects its references' identity.
//! On top of it: the own replay of all 59 operations, a synthesized own
//! answer per operation that passes the host's request path byte equal,
//! and every recorded GraphQL answer of the factory's own tests among
//! them.

use std::collections::BTreeMap;

use serde_json::Value;

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::At;

use super::answer_tests::same_shape;
use super::table_tests::{given, loaded, ENDPOINT, REPO};
use super::Data;
use super::{
    checked_persisted_answer, connection_keys, limits, now_secs, operations, read_spans,
    refused_persisted_answer, Checked, CORPUS,
};
use crate::egress::config::mint::{read, Word};

/// The response keys the walk treats as reference positions: their nodes
/// compare against the root, and a foreign one passes as a stub alone.
const REFERENCE_KEYS: [&str; 9] = [
    "closingIssuesReferences",
    "closers",
    "closedByPullRequestsReferences",
    "blockedBy",
    "subIssues",
    "parent",
    "source",
    "closer",
    "blockingIssue",
];

/// The response keys of accounts: they carry an identity and prove
/// nothing.
const ACCOUNT_KEYS: [&str; 7] = [
    "author",
    "editor",
    "actor",
    "assignee",
    "assignees",
    "mergedBy",
    "tagger",
];

/// The keys the walk proves by the request's anchor: nodes reached by an
/// edge inside the instance's repository, named once beside the corpus.
const LINKED: &str = include_str!("fixtures/linked.json");

/// The linked keys of the table: its `"keys"` array of text. A table that
/// does not read, or is not an array of text, gives no keys: an
/// object-valued key of no other class then fails the law, so the law
/// reads its own table whole or not at all.
fn linked_keys() -> Vec<String> {
    match read(LINKED.as_bytes()) {
        Some(Word::Object(entries)) => match entries.iter().find(|(k, _)| k == "keys") {
            Some((_, Word::Array(items))) if items.iter().all(|i| matches!(i, Word::Text(_))) => {
                items
                    .iter()
                    .map(|i| match i {
                        Word::Text(t) => t.clone(),
                        _ => unreachable!("checked whole"),
                    })
                    .collect()
            }
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The keys an identity of a repository may carry.
const IDENTITY_KEYS: [&str; 2] = ["databaseId", "nameWithOwner"];

/// The keys of an account object, and the shape it may not pass.
const ACCOUNT_VALUE_KEYS: [&str; 4] = ["__typename", "login", "databaseId", "date"];

/// Whether a name is one the walk proves by: aliasing one of these to a
/// name outside the set, or a name outside it to one of these, hides a
/// proof or forges one.
fn proof_key(name: &str) -> bool {
    const PLAIN: [&str; 10] = [
        "nameWithOwner",
        "repository",
        "baseRepository",
        "headRepository",
        "id",
        "login",
        "owner",
        "viewer",
        "nodes",
        "search",
    ];
    PLAIN.contains(&name) || REFERENCE_KEYS.contains(&name)
}

/// Whether a name classifies as a linked node, an account, a reference,
/// an attribute, an identity or the shape of a connection. The root's
/// own keys are checked by their own law.
fn classified(name: &str) -> bool {
    let linked = linked_keys();
    linked.iter().any(|k| k == name)
        || ACCOUNT_KEYS.contains(&name)
        || REFERENCE_KEYS.contains(&name)
        || connection_keys().iter().any(|k| k == name)
        || IDENTITY_KEYS.contains(&name)
        || ["headRepository", "app"].contains(&name)
}

/// The operation names of the corpus by their proof group: every name of
/// the corpus is listed, and a new operation fails the law until someone
/// classifies it here. `A` is the anchored root the request proves, `N`
/// the ids by `nodes(ids:)`, `R` reference positions of stubs alone,
/// `V` the credential's own account.
const GROUPS: [(&str, &str); 59] = [
    ("BoardMoreFiles", "A"),
    ("BodiesHistory", "A"),
    ("BodyEdit", "A"),
    ("Branch", "A"),
    ("BranchChecks", "A"),
    ("ChangeRepository", "A"),
    ("ForgeIssueTypes", "A"),
    ("ForgeTypeEvents", "A"),
    ("IssueTypes", "A"),
    ("Items", "A"),
    ("ItemsWithState", "A"),
    ("Label", "A"),
    ("LabelsHeld", "A"),
    ("LabelsWithIds", "A"),
    ("OneTag", "A"),
    ("PullEvents", "A"),
    ("PullEventsLast", "A"),
    ("Repository", "A"),
    ("Tags", "A"),
    ("ChangeComments", "A N"),
    ("CommentEdits", "A N"),
    ("CommentsHistory", "A N"),
    ("BoardOnePull", "A R"),
    ("BoardPulls", "A R"),
    ("BoardPullsFiles", "A R"),
    ("ChangeEdits", "A R"),
    ("DeltaPulls", "A R"),
    ("DeltaPullsOldest", "A R"),
    ("IssueBlockers", "A R"),
    ("IssueEvents", "A R"),
    ("IssueEventsLast", "A R"),
    ("IssueFirst", "A R"),
    ("IssueFirstLast", "A R"),
    ("IssueFirstWhole", "A R"),
    ("IssueList", "A R"),
    ("IssueMentions", "A R"),
    ("IssueParents", "A R"),
    ("IssueParts", "A R"),
    ("OpenWork", "A R"),
    ("OpenWorkEvents", "A R"),
    ("PullsByNumber", "A R"),
    ("PullsByNumberBodies", "A R"),
    ("PullsList", "A R"),
    ("PullsListBodies", "A R"),
    ("ChangeEditsComments", "A N R"),
    ("PullsByNumberViewer", "A V R"),
    ("PullsByNumberViewerBodies", "A V R"),
    ("PullsListViewer", "A V R"),
    ("PullsListViewerBodies", "A V R"),
    ("BoardOnePullClosers", "A R-content"),
    ("ClosedSince", "A R-content"),
    ("IssuesWithClosers", "A R-content"),
    ("OpenWorkChanges", "A R-content"),
    ("OpenWorkEventsChanges", "A R-content"),
    ("SearchCount", "S"),
    ("SearchIssues", "S"),
    ("SearchIssuesPage", "S"),
    ("ClosedMarked", "S R-content"),
    ("Viewer", "V"),
];

// ---------------------------------------------------------------- the
// tokenizer: the corpus as the laws read it: fields, aliases,
// arguments, inline fragments and directives.

/// One field of a selection: its name, its alias as the answer sees it,
/// its arguments as written, and its selection where it holds an object.
struct Field {
    name: String,
    alias: Option<String>,
    args: Vec<(String, String)>,
    sel: Option<Selection>,
}

/// One inline fragment of a selection.
struct Fragment {
    ty: String,
    sel: Selection,
}

/// One branch of a selection: a field or an inline fragment.
enum Item {
    Field(Field),
    Fragment(Fragment),
}

type Selection = Vec<Item>;

/// One operation of the corpus as read.
struct Parsed {
    name: String,
    kind: String,
    /// The names of the declared variables, without their `$`.
    vars: Vec<String>,
    roots: Selection,
}

/// The key of a field as the answer names it.
fn key_of(f: &Field) -> &str {
    f.alias.as_deref().unwrap_or(&f.name)
}

struct Reader<'a> {
    t: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str) -> Reader<'a> {
        Reader {
            t: text.as_bytes(),
            i: 0,
        }
    }

    fn slice(&self, from: usize, to: usize) -> Result<&'a str, String> {
        std::str::from_utf8(&self.t[from..to]).map_err(|_| "the name is not text".to_string())
    }

    fn ws(&mut self) {
        while self.i < self.t.len() && matches!(self.t[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn peek(&mut self, c: u8) -> Result<bool, String> {
        self.ws();
        Ok(self.i < self.t.len() && self.t[self.i] == c)
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        if !self.peek(c)? {
            return Err(format!("expected {}", c as char));
        }
        self.i += 1;
        Ok(())
    }

    /// A name: letters, digits and `_`.
    fn name(&mut self) -> Result<String, String> {
        self.ws();
        let from = self.i;
        while self.i < self.t.len()
            && (self.t[self.i].is_ascii_alphanumeric() || self.t[self.i] == b'_')
        {
            self.i += 1;
        }
        if from == self.i {
            return Err("no name where one is asked".to_string());
        }
        Ok(self.slice(from, self.i)?.to_string())
    }

    /// A name only if one comes next.
    fn try_name(&mut self) -> Result<Option<String>, String> {
        self.ws();
        if self.i < self.t.len() && (self.t[self.i].is_ascii_alphabetic() || self.t[self.i] == b'_')
        {
            self.name().map(Some)
        } else {
            Ok(None)
        }
    }

    /// The value of an argument: a variable kept whole, anything else
    /// kept as a word.
    fn value(&mut self) -> Result<String, String> {
        self.ws();
        if self.peek(b'$')? {
            self.i += 1;
            let n = self.name()?;
            return Ok(format!("${n}"));
        }
        if self.peek(b'[')? || self.peek(b'{')? {
            let open = self.t[self.i];
            let close = if open == b'[' { b']' } else { b'}' };
            let mut depth = 0usize;
            while self.i < self.t.len() {
                if self.t[self.i] == open {
                    depth += 1;
                } else if self.t[self.i] == close {
                    depth -= 1;
                }
                self.i += 1;
                if depth == 0 {
                    break;
                }
            }
            return Ok("...".to_string());
        }
        let from = self.i;
        while self.i < self.t.len() && !matches!(self.t[self.i], b',' | b')' | b' ' | b'\n' | b'\t')
        {
            self.i += 1;
        }
        Ok(self.slice(from, self.i)?.to_string())
    }

    /// The arguments of a field, `(` name `:` value pairs `)`, if any.
    fn args(&mut self) -> Result<Vec<(String, String)>, String> {
        if !self.peek(b'(')? {
            return Ok(Vec::new());
        }
        self.expect(b'(')?;
        let mut out = Vec::new();
        loop {
            if self.peek(b')')? {
                self.expect(b')')?;
                return Ok(out);
            }
            let n = self.name()?;
            self.expect(b':')?;
            let v = self.value()?;
            out.push((n, v));
            if self.peek(b',')? {
                self.expect(b',')?;
            }
        }
    }

    /// The directives of a field, `@name(args)`, as many as come, read
    /// and dropped.
    fn directives(&mut self) -> Result<(), String> {
        while self.peek(b'@')? {
            self.expect(b'@')?;
            let _ = self.name()?;
            let _ = self.args()?;
        }
        Ok(())
    }

    /// A selection set `{ ... }` of fields and inline fragments. A named
    /// fragment spread is a failure of the law, read as one here.
    fn selection(&mut self) -> Result<Selection, String> {
        self.expect(b'{')?;
        let mut out = Selection::new();
        loop {
            if self.peek(b'}')? {
                self.expect(b'}')?;
                return Ok(out);
            }
            if self.peek(b'.')? {
                self.expect(b'.')?;
                self.expect(b'.')?;
                self.expect(b'.')?;
                if self.try_name()?.as_deref() == Some("on") {
                    let ty = self.name()?;
                    let _ = self.args()?;
                    self.directives()?;
                    let sel = self.selection()?;
                    out.push(Item::Fragment(Fragment { ty, sel }));
                } else {
                    let n = self.name()?;
                    return Err(format!("{n}: a named fragment spread"));
                }
                continue;
            }
            let first = self.name()?;
            let (alias, field) = if self.peek(b':')? {
                self.expect(b':')?;
                (Some(first), self.name()?)
            } else {
                (None, first)
            };
            let args = self.args()?;
            self.directives()?;
            let sel = if self.peek(b'{')? {
                Some(self.selection()?)
            } else {
                None
            };
            out.push(Item::Field(Field {
                name: field,
                alias,
                args,
                sel,
            }));
        }
    }

    /// One operation: `query Name($v: T, ...) { ... }`.
    fn operation(&mut self) -> Result<Parsed, String> {
        let kind = self.name()?;
        let name = self.name()?;
        let mut vars = Vec::new();
        if self.peek(b'(')? {
            self.expect(b'(')?;
            loop {
                if self.peek(b')')? {
                    self.expect(b')')?;
                    break;
                }
                if self.peek(b'$')? {
                    self.i += 1;
                    vars.push(self.name()?);
                    self.expect(b':')?;
                    let _ = self.value()?;
                    if self.peek(b'!')? {
                        self.i += 1;
                    }
                } else {
                    return Err("a variable of no $".to_string());
                }
                if self.peek(b',')? {
                    self.expect(b',')?;
                }
            }
        }
        let roots = self.selection()?;
        Ok(Parsed {
            name,
            kind,
            vars,
            roots,
        })
    }
}

/// The corpus, read once per law.
fn corpus() -> Result<Vec<Parsed>, String> {
    let read =
        operations::read(CORPUS).map_err(|why| format!("the corpus does not read: {why}"))?;
    read.operations
        .iter()
        .map(|o| {
            let mut r = Reader::new(&o.text);
            let p = r.operation().map_err(|why| format!("{}: {why}", o.name))?;
            if p.name != o.name {
                return Err(format!("{}: names itself {}", o.name, p.name));
            }
            Ok(p)
        })
        .collect()
}

/// The fields of a selection, inline fragments aside.
fn fields(sel: &Selection) -> Vec<(&str, &Field)> {
    sel.iter()
        .filter_map(|i| match i {
            Item::Field(f) => Some((key_of(f), f)),
            Item::Fragment(_) => None,
        })
        .collect()
}

/// Whether a selection holds a field of that name.
fn has(sel: &Selection, name: &str) -> bool {
    sel.iter().any(|i| match i {
        Item::Field(f) => f.name == name,
        Item::Fragment(_) => false,
    })
}

// ------------------------------------------------------- the law over
// every operation.

/// The identity a reference branch must select: `repository` or
/// `baseRepository` of `databaseId` and `nameWithOwner` alone.
fn identity_branch(sel: &Selection, why: &str) -> Result<(), String> {
    let id = fields(sel)
        .into_iter()
        .find(|(_, f)| f.name == "repository" || f.name == "baseRepository");
    let Some((_, f)) = id else {
        return Err(format!("{why}: no repository of its own"));
    };
    let Some(inner) = &f.sel else {
        return Err(format!("{why}: a repository of no selection"));
    };
    let keys: Vec<&str> = fields(inner).into_iter().map(|(k, _)| k).collect();
    if keys.len() != IDENTITY_KEYS.len() || !IDENTITY_KEYS.iter().all(|k| keys.contains(k)) {
        return Err(format!("{why}: its repository is {keys:?}"));
    }
    Ok(())
}

/// The reference law over one R field: a connection of the three keys
/// alone, whose nodes, or the object itself where it is no connection,
/// selects its repository's identity in every branch but the `Commit`.
fn reference_law(f: &Field, why: &str) -> Result<(), String> {
    let sel = f
        .sel
        .as_ref()
        .ok_or_else(|| format!("{why}: a reference of no selection"))?;
    let connection = has(sel, "nodes");
    let inner = if connection {
        let conn = connection_keys();
        let keys: Vec<&str> = fields(sel).into_iter().map(|(k, _)| k).collect();
        if !keys.iter().all(|k| conn.iter().any(|c| *c == **k)) {
            return Err(format!("{why}: a connection of {keys:?}"));
        }
        let nodes = fields(sel)
            .into_iter()
            .find(|(_, x)| x.name == "nodes")
            .ok_or_else(|| format!("{why}: no nodes"))?
            .1;
        nodes
            .sel
            .as_ref()
            .ok_or_else(|| format!("{why}: nodes of no selection"))?
    } else {
        sel
    };
    let fragments: Vec<&Fragment> = inner
        .iter()
        .filter_map(|i| match i {
            Item::Fragment(fr) if fr.ty != "Commit" => Some(fr),
            _ => None,
        })
        .collect();
    // A reference of scalars alone is a count and nothing else: no node
    // of another repository can sit in it. `ClosedMarked` counts its
    // sub-issues this way.
    if !connection
        && fragments.is_empty()
        && inner.iter().all(|i| match i {
            Item::Field(f) => f.sel.is_none(),
            Item::Fragment(_) => false,
        })
    {
        return Ok(());
    }
    if fragments.is_empty() {
        identity_branch(inner, why)?;
    } else {
        for fr in fragments {
            identity_branch(&fr.sel, &format!("{why} on {}", fr.ty))?;
        }
    }
    Ok(())
}

/// The rules of one selection, entered at `path`: every object-valued
/// key classified, no alias that is or shadows a proof key, references
/// selecting their identity, accounts of their keys alone. `root` says
/// the outermost selection of the operation, whose own keys the root law
/// has named.
fn walk_law(sel: &Selection, root: bool, path: &str) -> Result<(), String> {
    for item in sel {
        match item {
            Item::Fragment(fr) => {
                if ["repository", "baseRepository"].contains(&fr.ty.as_str()) {
                    return Err(format!("{path}... on {}", fr.ty));
                }
                walk_law(&fr.sel, false, &format!("{path}{}", fr.ty))?;
            }
            Item::Field(f) => {
                let key = key_of(f);
                let here = format!("{path}{key}");
                if let Some(a) = &f.alias {
                    if proof_key(a) != proof_key(&f.name) {
                        return Err(format!("{here}: {a} shadows a proof key"));
                    }
                }
                let Some(inner) = &f.sel else { continue };
                if !root && !classified(key) {
                    return Err(format!("{here}: an object-valued key of no class"));
                }
                if !root {
                    if ["repository", "baseRepository"].contains(&key) {
                        let keys: Vec<&str> = fields(inner).into_iter().map(|(k, _)| k).collect();
                        if !keys.iter().all(|k| IDENTITY_KEYS.contains(k)) {
                            return Err(format!("{here}: an identity of {keys:?}"));
                        }
                        continue;
                    }
                    if REFERENCE_KEYS.contains(&key) {
                        reference_law(f, &here)?;
                        continue;
                    }
                    if ACCOUNT_KEYS.contains(&key) {
                        let mut keys: Vec<&str> =
                            fields(inner).into_iter().map(|(k, _)| k).collect();
                        for item in inner {
                            if let Item::Fragment(fr) = item {
                                keys.extend(fields(&fr.sel).into_iter().map(|(k, _)| k));
                            }
                        }
                        let conn = connection_keys();
                        if !keys.iter().all(|k| {
                            ACCOUNT_VALUE_KEYS.contains(k) || conn.iter().any(|c| *c == **k)
                        }) {
                            return Err(format!("{here}: an account of {keys:?}"));
                        }
                        continue;
                    }
                }
                walk_law(inner, false, &format!("{here}/"))?;
            }
        }
    }
    Ok(())
}

/// The roots of one operation: the anchored repository, the search of
/// the searched `$q`, the viewer of no arguments, the nodes by `$ids`,
/// and nothing else.
fn root_law(p: &Parsed) -> Result<(), String> {
    let why = |m: &str| Err(format!("{}: {m}", p.name));
    let mut counts = [0usize; 4];
    for item in &p.roots {
        let Item::Field(f) = item else {
            return why("a fragment at the root");
        };
        match f.name.as_str() {
            "repository" => {
                counts[0] += 1;
                let want = [
                    ("owner".to_string(), "$owner".to_string()),
                    ("name".to_string(), "$name".to_string()),
                ];
                if f.args != want {
                    return why("a root repository of other arguments");
                }
                if !p.vars.iter().any(|v| v == "owner") || !p.vars.iter().any(|v| v == "name") {
                    return why("a root repository with undeclared locators");
                }
            }
            "search" => {
                counts[1] += 1;
                let q = f
                    .args
                    .iter()
                    .find(|(n, _)| n == "query")
                    .ok_or_else(|| format!("{}: a search of no query", p.name))?;
                if q.1 != "$q" || !p.vars.iter().any(|v| v == "q") {
                    return why("a search whose query is not the searched $q");
                }
            }
            "viewer" => {
                counts[2] += 1;
                if !f.args.is_empty() {
                    return why("a viewer of arguments");
                }
                let sel = f
                    .sel
                    .as_ref()
                    .ok_or_else(|| format!("{}: a viewer of no selection", p.name))?;
                let keys: Vec<&str> = fields(sel).into_iter().map(|(k, _)| k).collect();
                const V: [&str; 3] = ["login", "databaseId", "__typename"];
                if !keys.iter().all(|k| V.contains(k)) {
                    return why(&format!("a viewer of {keys:?}"));
                }
                if sel
                    .iter()
                    .any(|i| matches!(i, Item::Field(x) if x.sel.is_some()))
                {
                    return why("a viewer holding an object");
                }
            }
            "nodes" => {
                counts[3] += 1;
                if f.args != [("ids".to_string(), "$ids".to_string())] {
                    return why("a nodes of other arguments");
                }
                if !p.vars.iter().any(|v| v == "ids") {
                    return why("a nodes with undeclared ids");
                }
            }
            other => return why(&format!("a root of {other}")),
        }
    }
    if !(counts == [1, 0, 0, 0]
        || counts == [0, 1, 0, 0]
        || counts == [0, 0, 1, 0]
        || counts == [1, 0, 0, 1]
        || counts == [1, 0, 1, 0])
    {
        return why(&format!("roots of {counts:?}"));
    }
    Ok(())
}

/// The classification law: the corpus is the 59 operations the groups
/// list, each a query whose roots the request anchors, with no named
/// fragment spread, no alias that is or shadows a proof key, every
/// object-valued key classified, every reference branch selecting its
/// repository's identity, and a `viewer` of the viewer keys alone. A new
/// edge, a new operation or a mutation of the corpus fails here, not on
/// a host.
#[test]
fn every_operation_of_the_corpus_is_classified() {
    let ops = corpus().expect("the corpus reads");
    assert_eq!(ops.len(), GROUPS.len(), "the corpus is 59 operations");
    let listed: BTreeMap<&str, &str> = GROUPS.into_iter().collect();
    for p in &ops {
        let group = *listed
            .get(p.name.as_str())
            .unwrap_or_else(|| panic!("{}: an operation of no group", p.name));
        assert_eq!(p.kind, "query", "{}: not a query", p.name);
        root_law(p).unwrap_or_else(|why| panic!("{why}"));
        walk_law(&p.roots, true, "").unwrap_or_else(|why| panic!("{why}"));
        let keys = all_keys(&p.roots);
        if group.contains('N') {
            assert!(keys.iter().any(|k| k == "nodes"), "{}: of no nodes", p.name);
        }
        if group.contains('R') {
            assert!(
                keys.iter().any(|k| REFERENCE_KEYS.contains(&k.as_str())),
                "{}: of no reference",
                p.name
            );
        }
        if group.contains('V') {
            assert!(
                keys.iter().any(|k| k == "viewer"),
                "{}: of no viewer",
                p.name
            );
        }
    }
    for (name, _) in GROUPS {
        assert!(
            ops.iter().any(|p| p.name == name),
            "{name}: grouped of no corpus"
        );
    }
}

/// Every key an answer of `sel` may carry, fragments merged.
fn all_keys(sel: &Selection) -> Vec<String> {
    let mut out = Vec::new();
    for item in sel {
        match item {
            Item::Field(f) => {
                out.push(key_of(f).to_string());
                if let Some(inner) = &f.sel {
                    out.extend(all_keys(inner));
                }
            }
            Item::Fragment(fr) => out.extend(all_keys(&fr.sel)),
        }
    }
    out
}

// ------------------------------------------------------------ the own
// replay of all 59 operations.

/// The number that answers every `databaseId` of a synthesized answer,
/// the root's and every reference's: they are equal, so each reference
/// is proved by its number.
const ROOT_DB: u64 = 7001;

/// A wire that answers every request 200 with one fixed body.
struct Fixed(Vec<u8>);

impl Wire for Fixed {
    fn send(&mut self, _: &Outgoing<'_>) -> Result<Incoming, Fault> {
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: self.0.clone(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The host's answer path over `body`: the request of a persisted read
/// on the laws' table, and the answer it gets back.
fn through_host(body: &[u8]) -> Result<Vec<u8>, wh::Error> {
    let mut d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(std::sync::Arc::new(loaded())),
        Box::new(Fixed(body.to_vec())),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    let args = given(&[("number", &["7"])]);
    d.enter(Some(("board.open_change", &args)), At::new(now_secs() + 30));
    wh::Host::request(
        &mut d,
        wh::Outbound {
            origin: "api".to_string(),
            method: "POST".to_string(),
            path: ENDPOINT.to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: Some(b"{\"operation\":\"BoardOnePull\",\"variables\":{}}".to_vec()),
        },
    )
    .map(|a| a.body)
}

/// The scalars a synthesized own answer gives a field by its name, named
/// once beside the corpus. The laws' own proofs, the ids and the names
/// and the root's number, are words of the laws and stand in their code.
const SCALARS: &str = include_str!("fixtures/scalars.json");

/// A scalar of that name, as an own answer gives it: the table answers
/// the names the corpus uses for its shape, the laws answer their own.
fn scalar(name: &str) -> String {
    match name {
        "id" => "\"V_1\"".to_string(),
        "databaseId" => ROOT_DB.to_string(),
        "nameWithOwner" => format!("\"{REPO}\""),
        _ => {
            let table: serde_json::Value =
                serde_json::from_str(SCALARS).expect("the scalar table reads");
            match table.get("fields").and_then(|f| f.get(name)) {
                Some(v) => v.to_string(),
                None => "\"a\"".to_string(),
            }
        }
    }
}

/// The value a synthesized own answer gives the field `f`, as JSON text.
/// `root` says the outermost selection of the operation, where `nodes`
/// answers as ids none of them resolved.
fn field_value(f: &Field, root: bool) -> String {
    let Some(sel) = &f.sel else {
        return scalar(&f.name);
    };
    if root {
        if f.name == "nodes" {
            return "[null]".to_string();
        }
    } else if ACCOUNT_KEYS.contains(&f.name.as_str()) {
        return account_value(sel);
    } else if REFERENCE_KEYS.contains(&f.name.as_str()) {
        return reference_value(sel);
    } else if f.name == "nodes" {
        return format!("[{}]", node(sel));
    }
    let mut o = Vec::new();
    merge(&mut o, sel);
    joined(&o)
}

/// An account, or a connection of accounts, as an own answer gives it.
fn account_value(sel: &Selection) -> String {
    if is_connection(sel) {
        return connection_of(sel, account_object);
    }
    account_object(sel)
}

/// The account object of a selection: its account keys alone.
fn account_object(inner: &Selection) -> String {
    let mut o = Vec::new();
    for item in inner {
        if let Item::Field(f) = item {
            set(&mut o, key_of(f).to_string(), scalar(&f.name));
        }
    }
    joined(&o)
}

/// Whether a selection is the shape of a connection.
fn is_connection(sel: &Selection) -> bool {
    let conn = connection_keys();
    let keys: Vec<&str> = fields(sel).into_iter().map(|(k, _)| k).collect();
    keys.contains(&"nodes") && keys.iter().all(|k| conn.iter().any(|c| *c == **k))
}

/// A connection whose nodes answer as `of` gives them.
fn connection_of(sel: &Selection, of: fn(&Selection) -> String) -> String {
    let mut o = Vec::new();
    for item in fields(sel) {
        match item.1.name.as_str() {
            "nodes" => {
                let inner = item.1.sel.as_ref().expect("nodes of a selection");
                set(&mut o, "nodes".to_string(), format!("[{}]", of(inner)));
            }
            _ => {
                set(&mut o, item.0.to_string(), field_value(item.1, false));
            }
        }
    }
    joined(&o)
}

/// A reference position of the instance's own repository: every branch
/// of every fragment merged into one node, the identity proving it.
fn reference_value(sel: &Selection) -> String {
    if is_connection(sel) {
        return connection_of(sel, node);
    }
    node(sel)
}

/// One node of the instance: the fields and branches of a selection,
/// the `Commit` branch alone left out, every identity the root's number.
fn node(sel: &Selection) -> String {
    let mut o = Vec::new();
    merge(&mut o, sel);
    joined(&o)
}

/// The fields of `sel` merged into `o`, inline fragments merged into
/// their parent as an answer of one branch gives them.
fn merge(o: &mut Vec<(String, String)>, sel: &Selection) {
    for item in sel {
        match item {
            Item::Field(f) => {
                set(o, key_of(f).to_string(), field_value(f, false));
            }
            Item::Fragment(fr) if fr.ty != "Commit" => merge(o, &fr.sel),
            Item::Fragment(_) => {}
        }
    }
}

/// One key and value of an answer object: one name, the value the last
/// branch gave it, as the map kept it.
fn set(o: &mut Vec<(String, String)>, key: String, value: String) {
    o.retain(|(k, _)| *k != key);
    o.push((key, value));
}

/// The pairs of an object as JSON text.
fn joined(o: &[(String, String)]) -> String {
    let parts: Vec<String> = o.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
    format!("{{{}}}", parts.join(","))
}

/// The synthesized own answer of one operation: every field its
/// selection asks, the root anchored by the request, the references the
/// root's number proves, the viewer the credential's own account, and
/// the ids of `nodes(ids:)` none of them resolved, with their errors
/// beside them.
fn own_answer_of(p: &Parsed) -> String {
    let mut parts = Vec::new();
    let mut with_errors = false;
    for item in &p.roots {
        let Item::Field(f) = item else { continue };
        parts.push(format!("\"{}\":{}", key_of(f), field_value(f, true)));
        if f.name == "nodes" {
            with_errors = true;
        }
    }
    let mut top = format!("\"data\":{{{}}}", parts.join(","));
    if with_errors {
        top.push_str(",\"errors\":[{\"message\":\"Could not resolve to a node\"}]");
    }
    format!("{{{top}}}")
}

/// The own replay of all 59 operations: a synthesized own answer per
/// operation, from its parsed selection, passes the host's request path
/// byte equal. The four reads of `nodes(ids:)` answer as none of their
/// ids resolved, with their errors beside them, and pass.
#[test]
fn every_operation_replays_own_through_the_host() {
    let ops = corpus().expect("the corpus reads");
    assert_eq!(ops.len(), 59);
    for p in &ops {
        let body = own_answer_of(p);
        let why = refused_persisted_answer(body.as_bytes(), Some(REPO));
        assert_eq!(why, None, "{}: the own answer was held: {why:?}", p.name);
        let got = through_host(body.as_bytes()).expect("the own answer answers");
        assert_eq!(got, body.as_bytes(), "{}: not byte equal", p.name);
    }
}

/// Every name of the corpus has a replay case, and the shapes the issue
/// names are among them: the closers, the null nodes with their errors,
/// the viewer, the labels of their own ids, a fork and a renamed title.
#[test]
fn every_name_of_the_corpus_has_a_replay_case() {
    let ops = corpus().expect("the corpus reads");
    let names: Vec<&str> = ops.iter().map(|p| p.name.as_str()).collect();
    for (name, _) in GROUPS {
        assert!(names.contains(&name), "{name}: of no replay case");
    }
    for must in [
        "BoardOnePullClosers",
        "ChangeComments",
        "Viewer",
        "SearchIssues",
        "PullsList",
        "IssueFirstWhole",
    ] {
        assert!(names.contains(&must), "{must}: of no replay case");
    }
    let cc = ops
        .iter()
        .find(|p| p.name == "ChangeComments")
        .expect("one");
    let body = own_answer_of(cc);
    let read: Value = serde_json::from_str(&body).expect("the answer reads");
    assert_eq!(
        read["data"]["nodes"],
        serde_json::json!([null]),
        "ChangeComments answers null nodes"
    );
    assert!(
        read.get("errors").is_some(),
        "ChangeComments carries errors"
    );
    let si = ops.iter().find(|p| p.name == "SearchIssues").expect("one");
    let body = own_answer_of(si);
    let read: Value = serde_json::from_str(&body).expect("the answer reads");
    let labels = &read["data"]["search"]["nodes"][0]["labels"]["nodes"][0];
    assert!(
        labels.get("id").is_some(),
        "a search label carries its own id: {labels}"
    );
    let pl = ops.iter().find(|p| p.name == "PullsList").expect("one");
    let body = own_answer_of(pl);
    let read: Value = serde_json::from_str(&body).expect("the answer reads");
    let pull = &read["data"]["repository"]["pullRequests"]["nodes"][0];
    assert!(
        pull.get("headRepository").is_some(),
        "the pulls answer carries a fork: {pull}"
    );
    let ifw = ops
        .iter()
        .find(|p| p.name == "IssueFirstWhole")
        .expect("one");
    let body = own_answer_of(ifw);
    let read: Value = serde_json::from_str(&body).expect("the answer reads");
    let event = &read["data"]["repository"]["issue"]["events"]["nodes"][0];
    assert!(
        event.get("id").is_some(),
        "a labeled event carries its id: {event}"
    );
}

/// The recorded answers the host holds back, named in full and each
/// with the kind of why. `NO_JSON` bytes are no GraphQL answer at all:
/// the HTTP dumps, empty and truncated bodies, JSON arrays and notes
/// the factory's own tests recorded beside the answers. `RESOLVED_IDS`
/// carries the two answers with an item of `nodes(ids:)` the token
/// resolved: the ids come from the adapter, so no request anchored that
/// node, and the answer is refused whoever it is. `CLOSER_PAGES` are the
/// instance's own list reads whose page holds a closing pull request of
/// another repository: that closer arrives whole, past a stub's
/// coordinates, and one such node holds the whole read of its page.
/// A recorded file outside these names that the check holds back fails
/// the law, and so does a listed file that passes.
///
/// The bytes that are no JSON object at all, the rest fixtures, dumps
/// and bodies of the factory's own tests.
const NO_JSON: [&str; 232] = [
    "activity/branch-settled/branch-main.fail",
    "activity/branch-settled/repo.fail",
    "activity/branch/branch-forbidden.fail",
    "activity/branch/branch-gone.fail",
    "activity/branch/branch-limited.fail",
    "activity/branch/branch-server.fail",
    "activity/branch/branch-slow.fail",
    "activity/calls-spent/events-whole-first.fail",
    "activity/errors-beside-data/events-whole-first.fail",
    "activity/failed-question/events-whole-first.fail",
    "activity/forbidden/events-whole-first.fail",
    "activity/forbidden/pull.fail",
    "activity/issue/events-last-first.fail",
    "activity/issue/events-whole-first.fail",
    "activity/no-answer/events-last-first.fail",
    "activity/no-answer/events-whole-first.fail",
    "activity/no-answer/pull.fail",
    "activity/rate-limited/events-whole-first.fail",
    "activity/server-error/events-whole-first.fail",
    "activity/timeout/events-whole-first.fail",
    "anonymous/repos_tehas_app_tehas_rec_empty",
    "anonymous/repos_tehas_app_tehas_rec_empty_releases_latest",
    "anonymous/repos_tehas_app_tehas_rec_releases",
    "anonymous/repos_tehas_app_tehas_rec_releases_git_matching_refs_tags__per_page_100",
    "anonymous/repos_tehas_app_tehas_rec_releases_git_ref_tags_v1_1_0",
    "anonymous/repos_tehas_app_tehas_rec_releases_git_tags_6223b38d60aaf9f0d173d1019a5206f3e8222193",
    "anonymous/repos_tehas_app_tehas_rec_releases_many_releases_per_page_100",
    "anonymous/repos_tehas_app_tehas_rec_releases_releases_latest",
    "anonymous/repos_tehas_app_tehas_rec_releases_releases_per_page_100",
    "anonymous/repos_tehas_app_tehas_rec_releases_releases_tags_v1_1_0",
    "anonymous/repos_tehas_app_tehas_rec_releases_tags_per_page_100",
    "anonymous/repos_twitter_bootstrap_releases_latest",
    "anonymous/repositories_1473249969_releases_per_page_100_page_2",
    "anonymous/repositories_2126244_releases_latest",
    "blockers/live/as-blockers.fail",
    "board/cut-off/pulls-first.json",
    "board/data-and-errors/pulls-first.fail",
    "board/files-gone/files-40-Y3Vyc29yOnYyOpHOAAAAZA==.fail",
    "board/forbidden/pulls-first.fail",
    "board/not-found/pulls-first.fail",
    "board/rate-limited-query/pulls-first.fail",
    "board/rate-limited/pulls-first.fail",
    "board/second-page-fails/pulls-Y3Vyc29yOnYyOnBhZ2V1.fail",
    "board/server-error/pulls-first.fail",
    "board/timeout/pulls-first.fail",
    "closed/since-2026-03-04.fail",
    "closers/several-3.fail",
    "closers/several-4.fail",
    "closers/several-5.fail",
    "code-host/big/changes-OPEN_CLOSED_MERGED.fail",
    "code-host/delta/delta-comments-2026-01-01T00_10_00Z-1.json",
    "code-host/delta/delta-comments-2026-01-01T00_11_00Z-1.json",
    "code-host/delta/delta-comments-2026-01-01T00_20_00Z-1.json",
    "code-host/delta/delta-comments-2026-01-01T00_25_00Z-1.json",
    "code-host/delta/delta-comments-2026-01-01T00_30_00Z-1.json",
    "code-host/delta/delta-comments-2026-01-01T00_40_00Z-1.json",
    "code-host/delta/delta-comments-2026-01-01T00_42_00Z-1.json",
    "code-host/delta/delta-comments-2026-01-01T00_50_00Z-1.json",
    "code-host/delta/delta-comments-none-1.json",
    "code-host/down/changes-OPEN.fail",
    "code-host/down/checks-e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1-1.fail",
    "code-host/down/repo.fail",
    "code-host/forbidden/changes-OPEN.fail",
    "code-host/forbidden/checks-e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1-1.fail",
    "code-host/forbidden/repo.fail",
    "code-host/gone/changes-OPEN.fail",
    "code-host/gone/checks-e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1-1.fail",
    "code-host/gone/pulls.fail",
    "code-host/gone/repo.fail",
    "code-host/locked/changes-OPEN.fail",
    "code-host/locked/pulls.fail",
    "code-host/slow/changes-OPEN.fail",
    "code-host/slow/checks-e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1-1.fail",
    "code-host/slow/repo.fail",
    "code-host/spent/changes-OPEN.fail",
    "code-host/spent/checks-e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1-1.fail",
    "code-host/spent/repo.fail",
    "code-host/troubled/changes-OPEN.fail",
    "code-host/troubled/pulls.json",
    "code-host/widget/checks-e8e8e8e8e8e8e8e8e8e8e8e8e8e8e8e8e8e8e8e8-1.fail",
    "code-host/widget/numbers-21-99.fail",
    "edits/deleted-comment/node-IC_kwDOAbCdEf6VEd0001.null",
    "edits/forbidden/bodies.fail",
    "edits/forbidden/nodes.fail",
    "edits/item-error/issue-7.forbidden",
    "edits/live/bodies.fail",
    "edits/live/comment-7194481408.fail",
    "edits/live/nodes.fail",
    "edits/null-comment/node-IC_kwDOAbCdEf6VEd0001.silent",
    "edits/null-issue/issue-7.silent",
    "edits/rest-fails/comment-2501240001.fail",
    "edits/server-error/bodies.fail",
    "edits/server-error/nodes.fail",
    "edits/site/comments-7.json",
    "edits/timeout/bodies.fail",
    "edits/timeout/nodes.fail",
    "edits/unresolved/bodies.fail",
    "edits/unresolved/nodes.fail",
    "identity/assignee-Bob.fail",
    "identity/assignee-alice.json",
    "identity/assignee-carol.fail",
    "identity/assignee-olivia.fail",
    "identity/assignee-olivia2.json",
    "identity/login-down.fail",
    "identity/login-ghost.fail",
    "identity/me-cut.json",
    "identity/me-forbidden.fail",
    "identity/me-not-found.fail",
    "identity/me-rate-limit.fail",
    "identity/me-server.fail",
    "identity/me-signed-out.fail",
    "identity/me-timeout.fail",
    "identity/me-too-many.fail",
    "identity/permission-heidi.fail",
    "identity/permission-ivan.fail",
    "identity/permission-judy.json",
    "identity/permission-mallory.fail",
    "identity/permission-olivia.fail",
    "identity/permission-oscar.fail",
    "identity/permission-oscar2.fail",
    "identity/user-107.fail",
    "identity/user-113.fail",
    "identity/user-115.fail",
    "identity/user-119.fail",
    "identity/user-120.json",
    "issue-10/blockers.fail",
    "issue-10/events.fail",
    "issue-10/history.fail",
    "issue-10/issue.fail",
    "issue-10/parts.fail",
    "issue-11/events.fail",
    "issue-11/issue.fail",
    "issue-12/blockers.fail",
    "issue-12/events.fail",
    "issue-12/history.fail",
    "issue-12/issue.fail",
    "issue-12/parts.fail",
    "issue-13/issue.fail",
    "issue-14/blockers.fail",
    "issue-14/history.fail",
    "issue-14/issue.fail",
    "issue-14/parts.fail",
    "issue-17/ticket-cut.fail",
    "issue-17/ticket.fail",
    "issue-19/ticket-cut.json",
    "issue-20/unmark.fail",
    "issue-27/unmark.fail",
    "issue-2824/events.json",
    "issue-29/blockers.fail",
    "issue-29/history-back.fail",
    "issue-29/history.fail",
    "issue-29/parts.fail",
    "issue-31/events.json",
    "issue-7/events.json",
    "issue-8/events.json",
    "issue-8/issue.json",
    "issue-9/blockers.fail",
    "issue-9/events.fail",
    "issue-9/exists.fail",
    "issue-9/history-back.fail",
    "issue-9/history.fail",
    "issue-9/issue.fail",
    "issue-9/parts.fail",
    "numbers/closing-fails/issue-7.fail",
    "numbers/closing-gone/issue-13.fail",
    "numbers/gone/pull-99.fail",
    "prepare-one/create-fails/create.fail",
    "prepare-one/gone/label.fail",
    "prepare-one/missing/create.json",
    "prepare-one/mixed/create.json",
    "prepare-one/no-text/create.json",
    "prepare-one/other-case-fails/rename.fail",
    "prepare-one/rate-limited/label.fail",
    "prepare-one/server-error/label.fail",
    "prepare-one/wrong-colour/create.json",
    "prepare-one/wrong-text/create.json",
    "releases/fixture/download-tehas-v1.1.0-linux-x86_64.tar.gz.sha256.bin",
    "releases/fixture/release-v1.3.0.fail",
    "releases/fixture/release-v9.fail",
    "releases/fixture/releases-1.json",
    "releases/gone/latest.fail",
    "releases/gone/project.fail",
    "releases/many/releases-1.json",
    "releases/many/releases-2.json",
    "releases/none/latest.fail",
    "repository/here/live.source.md",
    "search/busy/page-1.fail",
    "search/cut/page-1.json",
    "search/hidden/page-1.fail",
    "search/limited/page-1.fail",
    "search/outage/page-1.fail",
    "search/private/page-1.fail",
    "search/slow/page-1.fail",
    "vocabulary/forbidden-named/labels-first.fail",
    "vocabulary/forbidden-named/types-first.fail",
    "vocabulary/forbidden/labels-first.fail",
    "vocabulary/forbidden/types-first.fail",
    "vocabulary/rate-limited/labels-first.fail",
    "vocabulary/rate-limited/types-first.fail",
    "vocabulary/second-page-fails/labels-MQ.fail",
    "vocabulary/second-page-fails/types-MQ.fail",
    "vocabulary/server-error/labels-first.fail",
    "vocabulary/server-error/types-first.fail",
    "vocabulary/timeout/labels-first.fail",
    "vocabulary/timeout/types-first.fail",
    "what/error-elsewhere/from-3.fail",
    "what/failed-no-errors/from-3.fail",
    "what/forbidden/from-3.fail",
    "what/found-and-error/from-3.fail",
    "what/inner-not-found/from-3.fail",
    "what/live/from-1.fail",
    "what/no-repository/from-3.fail",
    "what/not-found/from-3.fail",
    "what/one/from-999999999.fail",
    "what/other-error/from-3.fail",
    "what/question-error/from-3.fail",
    "what/rate-limited/from-3.fail",
    "what/server-error/from-3.fail",
    "what/signed-out/from-3.fail",
    "what/timeout/from-3.fail",
    "what/two-errors/from-3.fail",
    "work/forbidden-named/work-first.fail",
    "work/forbidden/work-first.fail",
    "work/marks-disagree/events-17.json",
    "work/parts-fail/issue-8-parts-Y3Vyc29yOnYyOjE=.fail",
    "work/queue/events-11.json",
    "work/queue/events-12.json",
    "work/queue/events-16.json",
    "work/queue/events-18.json",
    "work/rate-limited/work-first.fail",
    "work/server-error/work-first.fail",
    "work/timeout/work-first.fail",
];

/// The answers with a resolved item of `nodes(ids:)`, each with the
/// count of nodes the check holds in it, which its reason names.
const RESOLVED_IDS: [(&str, usize); 2] = [
    ("code-host/delta/delta-edits-Q29tbWVudDEwMg.json", 1),
    ("edits/live/nodes.answer.json", 1),
];

/// The own list reads held only by closing pull requests of another
/// repository that carry content: the host cuts each of those closers
/// down to its coordinates and the page then passes. Each file is
/// listed with the count of the nodes the host cuts in it. The
/// recorded bytes do not change on disk: the host cuts what the wire
/// answered, and the cut body is spliced from those same bytes.
const CLOSER_CUTS: [(&str, usize); 6] = [
    ("closed/since-2026-02-02-Y3Vyc29yOjI=.json", 1),
    ("closed/since-2026-02-02.json", 1),
    ("numbers/foreign-closer/pull-25-closers.json", 1),
    ("numbers/no-base-closer/pull-25-closers.json", 1),
    ("work/closing-big/work-first.json", 1),
    ("work/queue/work-first.json", 1),
];

/// The one page whose held nodes the cut cannot empty: an own pull
/// request's `closers` lists an issue of another repository carrying
/// `closedByPullRequestsReferences`, an issue is no closer, and only
/// closers are cut. The two foreign closers under its own issue would
/// cut, yet the foreign issue holds the whole read as before, and the
/// check names its three nodes.
const CLOSER_PAGES: [(&str, usize); 1] = [("numbers/refresh/pull-21-closers.json", 3)];

/// The recorded answers that replay byte equal: the walk proves exactly
/// this many, no more and none fewer.
const REPLAYED: usize = 472;

/// The value of `key` in an object, once: the first entry of the name, as
/// the strict reader kept a name that came twice.
fn find<'a>(entries: &'a [(String, Word)], key: &str) -> Option<&'a Word> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The repository the file's own root names: the instance its recording
/// ran against, or the laws' repository where its root carries no name.
fn recorded_repository(bytes: &[u8]) -> String {
    match read(bytes) {
        Some(Word::Object(top)) => match find(&top, "data") {
            Some(Word::Object(entries)) => match find(entries, "repository").and_then(|r| match r {
                Word::Object(r) => Some(r),
                _ => None,
            }) {
                Some(r) => match find(r, "nameWithOwner") {
                    Some(Word::Text(t)) => t.clone(),
                    _ => REPO.to_string(),
                },
                _ => REPO.to_string(),
            },
            _ => REPO.to_string(),
        },
        _ => REPO.to_string(),
    }
}

/// The recorded GraphQL answers of the factory's own tests, replayed as
/// the shapes GitHub really gives, against the repository their own root
/// names. Each either passes the host's request path byte equal,
/// exactly `REPLAYED` of them do, or is one of the named files above,
/// refused whole with exactly the reason named beside its name, or is
/// one of the `CLOSER_CUTS` files, which the check refuses as named and
/// the host then cuts to the closers' coordinates and passes. The walk
/// alone decides: no reading of the file votes on a refusal or a cut.
#[test]
fn every_recorded_graphql_answer_replays_through_the_host() {
    let base = format!("{}/../github/tests/recorded", env!("CARGO_MANIFEST_DIR"));
    let mut seen = 0;
    let mut held = 0;
    let mut cut_files = 0;
    for file in recorded_files(&base) {
        let bytes = std::fs::read(&file).expect("the answer reads");
        let name = file
            .strip_prefix(&base)
            .expect("a recorded file")
            .display()
            .to_string();
        let repository = recorded_repository(&bytes);
        let why = refused_persisted_answer(&bytes, Some(repository.as_str()));
        let (listed, expect) = if NO_JSON.iter().any(|f| *f == name) {
            (1, 0)
        } else if let Some((_, n)) = RESOLVED_IDS.iter().find(|(f, _)| *f == name) {
            (2, *n)
        } else if let Some((_, n)) = CLOSER_PAGES.iter().find(|(f, _)| *f == name) {
            (3, *n)
        } else if let Some((_, n)) = CLOSER_CUTS.iter().find(|(f, _)| *f == name) {
            (4, *n)
        } else {
            (0, 0)
        };
        match (why, listed) {
            (Some(why), 1) => {
                assert!(
                    why.contains("not the JSON of one"),
                    "{name}: held for another reason: {why}"
                );
                held += 1;
            }
            (Some(why), 2) | (Some(why), 3) => {
                let want = format!(
                    "the answer of a persisted read is held: {expect} {} of it cannot be proved the instance's",
                    if expect == 1 { "node" } else { "nodes" }
                );
                assert_eq!(why, want, "{name}: held for another reason");
                let err = through_host(&bytes)
                    .expect_err("the file that holds itself back is refused through the host");
                assert!(
                    matches!(err, wh::Error::RefusedAfterSend(_)),
                    "{err:?}: {name}: refused after the answer came"
                );
                held += 1;
            }
            (Some(why), 4) => {
                let want = format!(
                    "the answer of a persisted read is held: {expect} {} of it cannot be proved the instance's",
                    if expect == 1 { "node" } else { "nodes" }
                );
                assert_eq!(why, want, "{name}: held for another reason");
                let Checked::Cut { body, cut } =
                    checked_persisted_answer(&bytes, Some(repository.as_str()))
                else {
                    panic!("{name}: the foreign closers were not cut");
                };
                assert_eq!(cut, expect, "{name}: the count of nodes cut");
                let got = through_host(&bytes)
                    .unwrap_or_else(|e| panic!("{name}: the cut answer was refused: {e:?}"));
                assert_eq!(got, body, "{name}: the host cut another way");
                assert_ne!(got, bytes, "{name}: the answer passed uncut");
                assert_eq!(
                    refused_persisted_answer(&got, Some(repository.as_str())),
                    None,
                    "{name}: the cut body still holds an unproven node"
                );
                let whole: Value = serde_json::from_slice(&bytes)
                    .unwrap_or_else(|e| panic!("{name}: the answer is no JSON: {e}"));
                let cut_body: Value = serde_json::from_slice(&got)
                    .unwrap_or_else(|e| panic!("{name}: the cut body is no JSON: {e}"));
                assert!(
                    is_subsequence(&got, &bytes),
                    "{name}: the cut body is not spliced from the answer"
                );
                let root = whole
                    .get("data")
                    .and_then(|d| d.get("repository"))
                    .and_then(|r| r.get("databaseId"))
                    .and_then(Value::as_u64);
                cut_matches(&whole, &cut_body, root, &repository, &name);
                cut_files += 1;
            }
            (Some(why), _) => panic!("{name}: held unlooked for: {why}"),
            (None, 1) | (None, 2) | (None, 3) | (None, 4) => {
                panic!("{name}: listed as held, but it passed")
            }
            (None, _) => {
                seen += 1;
                let got = through_host(&bytes)
                    .unwrap_or_else(|e| panic!("{name}: the recorded answer failed: {e:?}"));
                assert_eq!(got, bytes, "{name}: not byte equal");
            }
        }
    }
    assert_eq!(seen, REPLAYED, "the recorded answers replay: {seen}");
    assert_eq!(
        cut_files,
        CLOSER_CUTS.len(),
        "the named files are exactly the cut ones"
    );
    assert_eq!(
        held,
        NO_JSON.len() + RESOLVED_IDS.len() + CLOSER_PAGES.len(),
        "the named files are exactly the held ones"
    );
}

/// Whether every byte of `cut` appears in `whole`, in order: the cut
/// deletes from the answer and never rewrites a byte of it, so the cut
/// body is the answer's own bytes with spans taken out.
fn is_subsequence(cut: &[u8], whole: &[u8]) -> bool {
    let mut at = 0;
    cut.iter()
        .all(|b| match whole[at..].iter().position(|w| w == b) {
            Some(i) => {
                at += i + 1;
                true
            }
            None => false,
        })
}

/// The keys a closer may keep when it is cut, and the keys its
/// identity may keep, named once beside the check's own lists.
const CUT_STUB_KEYS: [&str; 7] = [
    "__typename",
    "number",
    "state",
    "merged",
    "url",
    "repository",
    "baseRepository",
];

/// The cut answer against the answer as it came: outside the closers
/// the two read alike, and under each `closedByPullRequestsReferences`
/// an own node stands whole while a foreign one keeps coordinates
/// alone, each kept key reading as the answer gave it.
fn cut_matches(whole: &Value, cut: &Value, root: Option<u64>, repository: &str, name: &str) {
    match (whole, cut) {
        (Value::Object(w), Value::Object(c)) => {
            for (k, wv) in w {
                if k == "closedByPullRequestsReferences" {
                    closers_match(wv, c.get(k), root, repository, name);
                } else {
                    let cv = c
                        .get(k)
                        .unwrap_or_else(|| panic!("{name}: the cut lost {k}"));
                    cut_matches(wv, cv, root, repository, name);
                }
            }
        }
        (Value::Array(w), Value::Array(c)) => {
            assert_eq!(w.len(), c.len(), "{name}: the cut lost an item");
            for (wv, cv) in w.iter().zip(c) {
                cut_matches(wv, cv, root, repository, name);
            }
        }
        _ => assert_eq!(whole, cut, "{name}: the cut changed a value"),
    }
}

/// The connection around closers: its shape stands, and its nodes are
/// compared one by one.
fn closers_match(
    whole: &Value,
    cut: Option<&Value>,
    root: Option<u64>,
    repository: &str,
    name: &str,
) {
    let (Value::Object(w), Some(Value::Object(c))) = (whole, cut) else {
        panic!("{name}: the closers connection was not kept");
    };
    for (k, wv) in w {
        if k == "nodes" {
            let (Value::Array(wn), Some(Value::Array(cn))) = (wv, c.get("nodes")) else {
                panic!("{name}: the closers nodes were not kept");
            };
            assert_eq!(wn.len(), cn.len(), "{name}: a closer was lost");
            for (wv, cv) in wn.iter().zip(cn) {
                closer_match(wv, cv, root, repository, name);
            }
        } else {
            assert_eq!(Some(wv), c.get(k), "{name}: the connection changed");
        }
    }
}

/// One closer: the instance's own stands whole, and a foreign one, or
/// one whose repository is null, keeps its coordinate keys alone, each
/// value as the answer gave it and the identity as a number and a name
/// or a null.
fn closer_match(whole: &Value, cut: &Value, root: Option<u64>, repository: &str, name: &str) {
    let Value::Object(w) = whole else {
        assert_eq!(whole, cut, "{name}: a null closer changed");
        return;
    };
    let id = w
        .iter()
        .find(|(k, _)| *k == "repository" || *k == "baseRepository")
        .map(|(_, v)| v);
    let own = match id {
        Some(Value::Object(o)) => match (root, o.get("databaseId").and_then(Value::as_u64)) {
            (Some(here), Some(n)) => n == here,
            _ => o
                .get("nameWithOwner")
                .and_then(Value::as_str)
                .is_some_and(|n| n.eq_ignore_ascii_case(repository)),
        },
        _ => false,
    };
    if own {
        assert_eq!(whole, cut, "{name}: an own closer was cut");
        return;
    }
    let Value::Object(c) = cut else {
        panic!("{name}: a foreign closer is no object after the cut");
    };
    for (k, cv) in c {
        assert!(
            CUT_STUB_KEYS.contains(&k.as_str()),
            "{name}: the cut kept {k} of a foreign closer"
        );
        assert_eq!(
            w.get(k),
            Some(cv),
            "{name}: the cut changed the value of {k}"
        );
    }
    for (k, wv) in w {
        let keepable = (CUT_STUB_KEYS.contains(&k.as_str())
            && !(k == "repository" || k == "baseRepository"))
            || ((k == "repository" || k == "baseRepository")
                && match wv {
                    Value::Null => true,
                    Value::Object(o) => o.iter().all(|(k, v)| {
                        IDENTITY_KEYS.contains(&k.as_str()) && !v.is_object() && !v.is_array()
                    }),
                    _ => false,
                });
        if keepable {
            assert!(c.contains_key(k), "{name}: the cut dropped {k}");
        }
    }
    if let Some(Value::Object(o)) = c.get("repository").or(c.get("baseRepository")) {
        for k in o.keys() {
            assert!(
                IDENTITY_KEYS.contains(&k.as_str()),
                "{name}: the cut kept {k} in a closer's identity"
            );
        }
    }
}

/// The mint reader's results on its existing inputs stand where they
/// were, and the span reading the cut walks agrees with it: on every
/// recorded answer the two readers take or refuse together, and where
/// they take, the span tree reads the same answer as the word tree.
/// The cut added a reading beside the mint's and changed none of it.
#[test]
fn the_recorded_answers_read_alike_by_the_mint_and_the_span_reader() {
    let base = format!("{}/../github/tests/recorded", env!("CARGO_MANIFEST_DIR"));
    for file in recorded_files(&base) {
        let bytes = std::fs::read(&file).expect("the answer reads");
        let name = file
            .strip_prefix(&base)
            .expect("a recorded file")
            .display()
            .to_string();
        let words = read(&bytes);
        let spans = read_spans(&bytes);
        assert_eq!(
            words.is_some(),
            spans.is_some(),
            "{name}: the two readers disagree on taking the answer"
        );
        if let (Some(w), Some(s)) = (words, spans) {
            same_shape(&w, &s, &name);
        }
    }
}

/// Every file under `base`, recursively.
fn recorded_files(base: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![std::path::PathBuf::from(base)];
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(&dir).expect("the directory reads") {
            let e = e.expect("an entry");
            if e.file_type().expect("a type").is_dir() {
                todo.push(e.path());
            } else {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}
