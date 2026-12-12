//! The corpus laws of the host's answer check
//! (tehas-app/tehas-factory#4610). The walk classifies response keys by
//! name, so it is sound only while every object-valued key of every
//! corpus operation is classified: a test-only tokenizer over the
//! compiled-in corpus holds it to that. Every operation of the corpus is
//! a query rooted at the instance's repository, at `search`, at `viewer`
//! or at `nodes(ids:)`, names no fragment spread, aliases no proof key,
//! classifies every response key, and selects its references' identity.
//! On top of it: the own replay of all 57 operations, a synthesized own
//! answer per operation that passes the host's request path byte equal,
//! and every recorded GraphQL answer of the factory's own tests among
//! them.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::At;

use super::table_tests::{given, loaded, ENDPOINT, REPO};
use super::{limits, now_secs, operations, refused_persisted_answer, CORPUS};
use super::Data;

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
    "author", "editor", "actor", "assignee", "assignees", "mergedBy", "tagger",
];

/// The keys the walk proves by the request's anchor: nodes reached by an
/// edge inside the instance's repository.
const LINKED_KEYS: &[&str] = &[
    "issue",
    "pullRequest",
    "issues",
    "pullRequests",
    "labels",
    "label",
    "milestone",
    "issueType",
    "issueTypes",
    "timelineItems",
    "events",
    "renames",
    "closes",
    "mentions",
    "files",
    "userContentEdits",
    "comments",
    "ref",
    "refs",
    "target",
    "checkSuites",
    "checkRuns",
    "workflowRun",
    "workflow",
    "status",
    "contexts",
    "commit",
    "mergeCommit",
    "afterCommit",
    "s0",
    "s1",
    "s2",
    "s3",
    "s4",
    "s5",
    "s6",
    "s7",
    "s8",
    "s9",
];

/// The keys of a connection around a list of nodes.
const CONNECTION_KEYS: [&str; 3] = ["totalCount", "pageInfo", "nodes"];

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
    LINKED_KEYS.contains(&name)
        || ACCOUNT_KEYS.contains(&name)
        || REFERENCE_KEYS.contains(&name)
        || CONNECTION_KEYS.contains(&name)
        || IDENTITY_KEYS.contains(&name)
        || ["headRepository", "app"].contains(&name)
}

/// The operation names of the corpus by their proof group: every name of
/// the corpus is listed, and a new operation fails the law until someone
/// classifies it here. `A` is the anchored root the request proves, `N`
/// the ids by `nodes(ids:)`, `R` reference positions of stubs alone,
/// `V` the credential's own account.
const GROUPS: [(&str, &str); 57] = [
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
        std::str::from_utf8(&self.t[from..to])
            .map_err(|_| "the name is not text".to_string())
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
        while self.i < self.t.len()
            && !matches!(self.t[self.i], b',' | b')' | b' ' | b'\n' | b'\t')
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
            let p = r
                .operation()
                .map_err(|why| format!("{}: {why}", o.name))?;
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
        let keys: Vec<&str> = fields(sel).into_iter().map(|(k, _)| k).collect();
        if !keys.iter().all(|k| CONNECTION_KEYS.contains(k)) {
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
                        if !keys.iter().all(|k| {
                            ACCOUNT_VALUE_KEYS.contains(k) || CONNECTION_KEYS.contains(k)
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
                if sel.iter().any(|i| matches!(i, Item::Field(x) if x.sel.is_some())) {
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

/// The classification law: the corpus is the 57 operations the groups
/// list, each a query whose roots the request anchors, with no named
/// fragment spread, no alias that is or shadows a proof key, every
/// object-valued key classified, every reference branch selecting its
/// repository's identity, and a `viewer` of the viewer keys alone. A new
/// edge, a new operation or a mutation of the corpus fails here, not on
/// a host.
#[test]
fn every_operation_of_the_corpus_is_classified() {
    let ops = corpus().expect("the corpus reads");
    assert_eq!(ops.len(), GROUPS.len(), "the corpus is 57 operations");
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
            assert!(
                keys.iter().any(|k| k == "nodes"),
                "{}: of no nodes",
                p.name
            );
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
// replay of all 57 operations.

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

/// A scalar of that name, as an own answer gives it.
fn scalar(name: &str) -> Value {
    match name {
        "id" => Value::String("V_1".to_string()),
        "databaseId" => serde_json::json!(ROOT_DB),
        "nameWithOwner" => Value::String(REPO.to_string()),
        "login" => Value::String("tehas-bot".to_string()),
        "hasNextPage" => Value::Bool(false),
        "totalCount" => serde_json::json!(1),
        "number" => serde_json::json!(7),
        _ => Value::String("a".to_string()),
    }
}

/// The value a synthesized own answer gives the field `f`. `root` says
/// the outermost selection of the operation, where `nodes` answers as
/// ids none of them resolved.
fn field_value(f: &Field, root: bool) -> Value {
    let Some(sel) = &f.sel else {
        return scalar(&f.name);
    };
    if root {
        if f.name == "nodes" {
            return Value::Array(vec![Value::Null]);
        }
    } else if ACCOUNT_KEYS.contains(&f.name.as_str()) {
        return account_value(sel);
    } else if REFERENCE_KEYS.contains(&f.name.as_str()) {
        return reference_value(sel);
    } else if f.name == "nodes" {
        return Value::Array(vec![node(sel)]);
    }
    let mut o = Map::new();
    merge(&mut o, sel);
    Value::Object(o)
}

/// An account, or a connection of accounts, as an own answer gives it.
fn account_value(sel: &Selection) -> Value {
    if is_connection(sel) {
        return connection_of(sel, |inner| account_object(inner));
    }
    account_object(sel)
}

/// The account object of a selection: its account keys alone.
fn account_object(inner: &Selection) -> Value {
    let mut o = Map::new();
    for item in inner {
        if let Item::Field(f) = item {
            o.insert(key_of(f).to_string(), scalar(&f.name));
        }
    }
    Value::Object(o)
}

/// Whether a selection is the shape of a connection.
fn is_connection(sel: &Selection) -> bool {
    let keys: Vec<&str> = fields(sel).into_iter().map(|(k, _)| k).collect();
    keys.contains(&"nodes") && keys.iter().all(|k| CONNECTION_KEYS.contains(k))
}

/// A connection whose nodes answer as `of` gives them.
fn connection_of(sel: &Selection, of: impl Fn(&Selection) -> Value) -> Value {
    let mut o = Map::new();
    for item in fields(sel) {
        match item.1.name.as_str() {
            "nodes" => {
                let inner = item.1.sel.as_ref().expect("nodes of a selection");
                o.insert("nodes".to_string(), Value::Array(vec![of(inner)]));
            }
            _ => {
                o.insert(item.0.to_string(), field_value(item.1, false));
            }
        }
    }
    Value::Object(o)
}

/// A reference position of the instance's own repository: every branch
/// of every fragment merged into one node, the identity proving it.
fn reference_value(sel: &Selection) -> Value {
    if is_connection(sel) {
        return connection_of(sel, |inner| node(inner));
    }
    node(sel)
}

/// One node of the instance: the fields and branches of a selection,
/// the `Commit` branch alone left out, every identity the root's number.
fn node(sel: &Selection) -> Value {
    let mut o = Map::new();
    merge(&mut o, sel);
    Value::Object(o)
}

/// The fields of `sel` merged into `o`, inline fragments merged into
/// their parent as an answer of one branch gives them.
fn merge(o: &mut Map<String, Value>, sel: &Selection) {
    for item in sel {
        match item {
            Item::Field(f) => {
                o.insert(key_of(f).to_string(), field_value(f, false));
            }
            Item::Fragment(fr) if fr.ty != "Commit" => merge(o, &fr.sel),
            Item::Fragment(_) => {}
        }
    }
}

/// The synthesized own answer of one operation: every field its
/// selection asks, the root anchored by the request, the references the
/// root's number proves, the viewer the credential's own account, and
/// the ids of `nodes(ids:)` none of them resolved, with their errors
/// beside them.
fn own_answer_of(p: &Parsed) -> String {
    let mut data = Map::new();
    let mut with_errors = false;
    for item in &p.roots {
        let Item::Field(f) = item else { continue };
        data.insert(key_of(f).to_string(), field_value(f, true));
        if f.name == "nodes" {
            with_errors = true;
        }
    }
    let mut top = Map::new();
    top.insert("data".to_string(), Value::Object(data));
    if with_errors {
        top.insert(
            "errors".to_string(),
            serde_json::json!([{"message": "Could not resolve to a node"}]),
        );
    }
    Value::Object(top).to_string()
}

/// The own replay of all 57 operations: a synthesized own answer per
/// operation, from its parsed selection, passes the host's request path
/// byte equal. The four reads of `nodes(ids:)` answer as none of their
/// ids resolved, with their errors beside them, and pass.
#[test]
fn every_operation_replays_own_through_the_host() {
    let ops = corpus().expect("the corpus reads");
    assert_eq!(ops.len(), 57);
    for p in &ops {
        let body = own_answer_of(p);
        let why = refused_persisted_answer(body.as_bytes(), Some(REPO));
        assert_eq!(
            why, None,
            "{}: the own answer was held: {why:?}",
            p.name
        );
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
    assert!(read.get("errors").is_some(), "ChangeComments carries errors");
    let si = ops
        .iter()
        .find(|p| p.name == "SearchIssues")
        .expect("one");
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

/// The recorded GraphQL answers of the factory's own tests, replayed as
/// the shapes GitHub really gives, against the repository their own root
/// names. Each either passes the host's request path byte equal, or is
/// refused whole; and the answer of which the refusal is right is named
/// by a reading of the file alone, apart from the walk: a resolved item
/// of `nodes(ids:)`, or a node of another repository that carries more
/// than a stub's coordinates.
#[test]
fn every_recorded_graphql_answer_replays_through_the_host() {
    let base = format!(
        "{}/../github/tests/recorded",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut seen = 0;
    let mut held = 0;
    for file in recorded_files(&base) {
        let bytes = std::fs::read(&file).expect("the answer reads");
        let Ok(top) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let Some(data) = top.get("data") else {
            continue;
        };
        if !data.is_object() && !data.is_null() {
            continue;
        }
        seen += 1;
        // The root is anchored by the request: the repository its answer
        // names is the instance the file was recorded against.
        let repository = data
            .get("repository")
            .and_then(|r| r.get("nameWithOwner"))
            .and_then(Value::as_str)
            .unwrap_or(REPO);
        let unproven = unprovable_shape(data, repository);
        let why = refused_persisted_answer(&bytes, Some(repository));
        if unproven {
            let reason = why
                .clone()
                .unwrap_or_else(|| panic!("{}: an unprovable shape passed", file.display()));
            assert!(reason.contains("cannot be proved"), "{reason}");
            let err = through_host(&bytes).expect_err("the unprovable shape is refused");
            assert!(
                matches!(err, wh::Error::RefusedAfterSend(_)),
                "{err:?}: refused after the answer came"
            );
            held += 1;
            continue;
        }
        assert_eq!(
            why, None,
            "{}: the recorded answer was held: {why:?}",
            file.display()
        );
        let got = through_host(&bytes)
            .unwrap_or_else(|e| panic!("{}: the recorded answer failed: {e:?}", file.display()));
        assert_eq!(got, bytes, "{}: not byte equal", file.display());
    }
    assert!(seen >= 300, "the recorded answers replay: {seen}");
    assert!(held > 0, "the unprovable shapes are among them");
}

/// The reading of the file alone, the walk's rules to check it by: a
/// resolved item of `nodes(ids:)`, a foreign reference beyond a stub, an
/// account beyond its keys, a root of no anchor, or an identity met
/// under an anchored node that names another repository. `here` is the
/// root's own number, and `repository` its name.
fn unprovable_shape(data: &Value, repository: &str) -> bool {
    let Value::Object(data) = data else {
        return !data.is_null();
    };
    for (key, value) in data {
        match key.as_str() {
            "repository" => {
                let Value::Object(repo) = value else {
                    if !value.is_null() {
                        return true;
                    }
                    continue;
                };
                let here = repo
                    .get("databaseId")
                    .and_then(|d| d.as_u64());
                for (k, v) in repo {
                    if matches!(k.as_str(), "repository" | "baseRepository" | "nameWithOwner") {
                        continue;
                    }
                    if unprovable_entry(k, v, here, repository) {
                        return true;
                    }
                }
            }
            "search" => {
                if !value.is_null() && unprovable_value(value, None, repository) {
                    return true;
                }
            }
            "viewer" => {
                if let Value::Object(v) = value {
                    let keys = v.keys().all(|k| VIEWER_KEYS.contains(&k.as_str()));
                    let scalars = v.values().all(|x| !x.is_object() && !x.is_array());
                    if !keys || !scalars {
                        return true;
                    }
                } else if !value.is_null() {
                    return true;
                }
            }
            "nodes" => {
                if let Value::Array(items) = value {
                    if items.iter().any(|i| !i.is_null()) {
                        return true;
                    }
                } else if !value.is_null() {
                    return true;
                }
            }
            _ => return true,
        }
    }
    false
}

/// Whether the value under an anchored node holds an unprovable shape.
fn unprovable_value(value: &Value, here: Option<u64>, repository: &str) -> bool {
    match value {
        Value::Object(entries) => entries
            .iter()
            .any(|(k, v)| unprovable_entry(k, v, here, repository)),
        Value::Array(items) => items
            .iter()
            .any(|i| unprovable_value(i, here, repository)),
        _ => false,
    }
}

/// Whether one key and value of an anchored node holds an unprovable
/// shape.
fn unprovable_entry(key: &str, value: &Value, here: Option<u64>, repository: &str) -> bool {
    if REFERENCE_KEYS.contains(&key) {
        return unprovable_reference(value, here, repository);
    }
    if ACCOUNT_KEYS.contains(&key) {
        return unprovable_account(value);
    }
    match key {
        "repository" | "baseRepository" => {
            !identity_own(value, here, repository)
        }
        "nameWithOwner" => !matches!(value, Value::String(t) if t.eq_ignore_ascii_case(repository)),
        _ => unprovable_value(value, here, repository),
    }
}

/// Whether a reference position holds a foreign node beyond a stub.
fn unprovable_reference(value: &Value, here: Option<u64>, repository: &str) -> bool {
    match value {
        Value::Null => false,
        Value::Object(entries) => {
            let connection = entries.keys().all(|k| CONNECTION_KEYS.contains(&k.as_str()));
            if connection {
                match entries.get("nodes") {
                    Some(Value::Array(items)) => items
                        .iter()
                        .any(|i| unprovable_reference_node(i, here, repository)),
                    Some(Value::Null) | None => false,
                    _ => true,
                }
            } else {
                unprovable_reference_node(value, here, repository)
            }
        }
        _ => true,
    }
}

/// Whether one node of a reference position is a foreign node beyond a
/// stub, or an own one that hides one under it.
fn unprovable_reference_node(item: &Value, here: Option<u64>, repository: &str) -> bool {
    let Value::Object(entries) = item else {
        return !item.is_null();
    };
    let id = entries
        .iter()
        .find(|(k, _)| *k == "repository" || *k == "baseRepository");
    match id {
        Some((_, v)) if identity_own(v, here, repository) => unprovable_value(item, here, repository),
        Some((_, v)) => {
            let stub = entries.keys().all(|k| STUB_KEYS.contains(&k.as_str()))
                && matches!(v, Value::Object(id) if id.keys().all(|k| IDENTITY_KEYS.contains(&k.as_str())));
            !stub
        }
        None => {
            let commit = entries.keys().all(|k| COMMIT_KEYS.contains(&k.as_str()));
            let stub = entries.keys().all(|k| STUB_KEYS.contains(&k.as_str()));
            !commit && !stub
        }
    }
}

/// Whether an account carries more than its own keys.
fn unprovable_account(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Object(entries) => {
            if entries.keys().all(|k| ACCOUNT_VALUE_KEYS.contains(&k.as_str())) {
                false
            } else if entries.keys().all(|k| CONNECTION_KEYS.contains(&k.as_str())) {
                match entries.get("nodes") {
                    Some(Value::Array(items)) => items.iter().any(unprovable_account),
                    Some(Value::Null) | None => false,
                    _ => true,
                }
            } else {
                true
            }
        }
        _ => true,
    }
}

/// Whether `value` is the identity of the instance's own repository.
fn identity_own(value: &Value, here: Option<u64>, repository: &str) -> bool {
    let Value::Object(entries) = value else {
        return false;
    };
    if !entries.keys().all(|k| IDENTITY_KEYS.contains(&k.as_str())) {
        return false;
    }
    let db = entries.get("databaseId").and_then(|d| d.as_u64());
    if let (Some(here), Some(db)) = (here, db) {
        return db == here;
    }
    matches!(
        entries.get("nameWithOwner"),
        Some(Value::String(t)) if t.eq_ignore_ascii_case(repository)
    )
}

/// The viewer keys, the stub keys and the commit keys, as the walk
/// names them; the oracle reads the files by the same sets.
const VIEWER_KEYS: [&str; 3] = ["login", "databaseId", "__typename"];
const STUB_KEYS: [&str; 7] = [
    "__typename",
    "number",
    "state",
    "merged",
    "url",
    "repository",
    "baseRepository",
];
const COMMIT_KEYS: [&str; 2] = ["__typename", "oid"];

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
