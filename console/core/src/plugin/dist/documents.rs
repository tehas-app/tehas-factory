//! The corpus laws' reader of a GraphQL document: the parser the corpus
//! laws of the neutral host run over (tehas-app/tehas-factory#5177), with
//! its words taken from the vetted entry's `reach.answers`. The plugin
//! renders the documents and its release carries them; the vetting tool
//! reads each one before a host ever holds it, and a document that breaks
//! a law is refused there, not on a host.
//!
//! [`parse`] reads one operation whole: fields, aliases, arguments, inline
//! fragments and directives. A named fragment spread is refused, so what
//! the walk sees is what the document says, with no name to look up.
//! [`laws`] runs the laws over one parsed document: one named operation,
//! every root a key of the answers' roots, an own root anchored by
//! variables the route fills from the instance, a found root searching one
//! held variable, a self root of no argument, an ids root named by one
//! declared list, every object-valued key classified, no alias that hides
//! or forges a proof key, and every reference selecting its identity.
//!
//! The host does not link this module: it walks answers, not documents.
//! Only the vetting tool reads documents with it.

use tehas_ports::{Answers, Search};

/// One field of a selection: its name, its alias as the answer sees it,
/// its arguments as written, and its selection where it holds an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// The field's own name.
    pub name: String,
    /// The alias, the key the answer names the field by.
    pub alias: Option<String>,
    /// The arguments as written: a variable kept whole as `$name`,
    /// anything else kept as one word.
    pub args: Vec<(String, String)>,
    /// The selection, where the field holds an object.
    pub sel: Option<Selection>,
}

/// One inline fragment of a selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fragment {
    /// The type named after `on`.
    pub ty: String,
    /// The fragment's selection.
    pub sel: Selection,
}

/// One branch of a selection: a field or an inline fragment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// A field.
    Field(Field),
    /// An inline fragment.
    Fragment(Fragment),
}

/// One selection: fields and inline fragments, in order.
pub type Selection = Vec<Item>;

/// One operation, as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// The operation's own name.
    pub name: String,
    /// The operation type word: `query` stands, and nothing else does.
    pub kind: String,
    /// The names of the declared variables, without their `$`.
    pub vars: Vec<String>,
    /// The root selection.
    pub roots: Selection,
}

impl Document {
    /// Whether the document declares that variable.
    pub fn holds(&self, var: &str) -> bool {
        self.vars.iter().any(|v| v == var)
    }

    /// Every key an answer of the document may carry, fragments merged,
    /// each read by its answer key.
    pub fn all_keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect_keys(&self.roots, &mut out);
        out
    }
}

fn collect_keys(sel: &Selection, out: &mut Vec<String>) {
    for item in sel {
        match item {
            Item::Field(f) => {
                out.push(key_of(f).to_string());
                if let Some(inner) = &f.sel {
                    collect_keys(inner, out);
                }
            }
            Item::Fragment(fr) => collect_keys(&fr.sel, out),
        }
    }
}

/// The key of a field as the answer names it.
pub fn key_of(f: &Field) -> &str {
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

    /// The value of an argument: a variable kept whole as `$name`, a list
    /// or an object kept as `...`, anything else kept as one word.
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

    /// One operation: `kind Name($v: T, ...) { ... }`.
    fn operation(&mut self) -> Result<Document, String> {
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
        Ok(Document {
            name,
            kind,
            vars,
            roots,
        })
    }
}

/// One document of the corpus, read whole. The first refusal names the
/// why: a document that does not read is no document of the corpus.
pub fn parse(text: &str) -> Result<Document, String> {
    let mut r = Reader::new(text);
    let doc = r.operation()?;
    r.ws();
    if r.i != r.t.len() {
        return Err("text stands after the operation".to_string());
    }
    Ok(doc)
}

/// The fields of a selection, inline fragments aside.
fn fields(sel: &Selection) -> Vec<(&str, &Field)> {
    sel.iter()
        .filter_map(|item| match item {
            Item::Field(f) => Some((key_of(f), f)),
            Item::Fragment(_) => None,
        })
        .collect()
}

/// The words the laws know a key by: every name the answer check reads
/// with. An object-valued key of no class names nothing the walk knows,
/// so it would pass as whatever its shape looks like.
fn classified(a: &Answers, name: &str) -> bool {
    a.roots.keys().any(|k| k == name)
        || a.data == name
        || a.items == name
        || a.cut.as_deref() == Some(name)
        || holds(&a.references, name)
        || holds(&a.accounts, name)
        || holds(&a.account_keys, name)
        || holds(&a.self_keys, name)
        || holds(&a.stub_keys, name)
        || holds(&a.bare_keys, name)
        || holds(&a.connection, name)
        || holds(&a.linked, name)
        || holds(&a.identity.at, name)
        || a.identity.number == name
        || a.identity.name == name
}

/// The words a reference to them is a proof: aliasing one of these to a
/// name outside the set, or a name outside it to one of these, hides a
/// proof or forges one.
fn proof_key(a: &Answers, name: &str) -> bool {
    a.roots.keys().any(|k| k == name)
        || a.items == name
        || holds(&a.references, name)
        || holds(&a.identity.at, name)
        || a.identity.number == name
        || a.identity.name == name
}

fn holds(list: &[String], name: &str) -> bool {
    list.iter().any(|w| w == name)
}

/// Why one operation of the corpus is refused, each reason a line
/// `<name>: <why>`. The words are the entry's: the answers give the
/// classes, the search gives the held variable, and `instance` names the
/// variables the route fills from the instance. An empty list means the
/// document keeps every law.
pub fn laws(
    doc: &Document,
    answers: &Answers,
    search: Option<&Search>,
    instance: &[String],
) -> Vec<String> {
    let why = |m: &str| format!("{}: {m}", doc.name);
    let mut out = Vec::new();
    if doc.kind != "query" {
        out.push(why(&format!("a {} and no query", doc.kind)));
        return out;
    }
    if doc.roots.is_empty() {
        out.push(why("no root of its own"));
        return out;
    }
    for item in &doc.roots {
        let Item::Field(f) = item else {
            out.push(why("a fragment at the root"));
            continue;
        };
        let class = match answers.roots.get(key_of(f)) {
            Some(c) => *c,
            None => {
                out.push(why(&format!("a root of no class: {}", key_of(f))));
                continue;
            }
        };
        match class {
            tehas_ports::AnswerRoot::Own => root_own(doc, f, instance, &mut out),
            tehas_ports::AnswerRoot::Found => root_found(doc, f, search, &mut out),
            tehas_ports::AnswerRoot::This => {
                if !f.args.is_empty() {
                    out.push(why("a self root of arguments"));
                }
            }
            tehas_ports::AnswerRoot::Ids => {
                if f.args.len() != 1 {
                    out.push(why("an ids root of other than one argument"));
                    continue;
                }
                if let Some(var) = declared(&f.args[0].1) {
                    if !doc.holds(var) {
                        out.push(why("an ids root of an undeclared list"));
                    }
                } else {
                    out.push(why("an ids root of no declared list"));
                }
            }
        }
    }
    walk(doc, &doc.roots, true, "", answers, &mut out);
    out
}

/// The own root: anchored by variables the route fills from the instance
/// alone. With no argument the request named nothing, and the answer's
/// own words would name the repository.
fn root_own(doc: &Document, f: &Field, instance: &[String], out: &mut Vec<String>) {
    let why = |m: &str| format!("{}: {m}", doc.name);
    if f.args.is_empty() {
        out.push(why("an own root of no argument to anchor it"));
        return;
    }
    for (name, value) in &f.args {
        match declared(value) {
            Some(var) if instance.iter().any(|v| v == var) => {}
            Some(var) => out.push(why(&format!(
                "an own root anchored by {name}: ${var}, which its route fills of no instance"
            ))),
            None => out.push(why(&format!(
                "an own root anchored by {name}: {}, no variable",
                shown_value(value)
            ))),
        }
    }
}

/// The found root: the search of one held variable, named by the
/// reach's search rule, and whatever plain arguments the search may
/// carry beside it.
fn root_found(doc: &Document, f: &Field, search: Option<&Search>, out: &mut Vec<String>) {
    let why = |m: &str| format!("{}: {m}", doc.name);
    let Some(s) = search else {
        out.push(why("a found root with no search rule to hold it"));
        return;
    };
    if let Some(field) = &s.field {
        if f.name != *field {
            out.push(why(&format!(
                "a found root of {}, no search field {field}",
                f.name
            )));
        }
    }
    let Some(argument) = &s.argument else {
        // The reach names no argument of its own: the law stays as it
        // is, one argument alone, the searched variable.
        if f.args.len() != 1 {
            out.push(why("a found root of other than one search"));
            return;
        }
        match declared(&f.args[0].1) {
            Some(var) if doc.holds(var) => {}
            Some(var) => out.push(why(&format!("a found root searched by undeclared ${var}"))),
            None => out.push(why(&format!(
                "a found root searched by {}, no variable",
                shown_value(&f.args[0].1)
            ))),
        }
        return;
    };
    // A search may carry other arguments: exactly one argument bears
    // the name the reach gives its search, and it holds the searched
    // variable, a declared one. Every other argument is a plain
    // literal or a declared variable that is not that one — the
    // searched word rides its argument alone.
    let searched: Vec<&(String, String)> = f.args.iter().filter(|(n, _)| n == argument).collect();
    let [one] = searched.as_slice() else {
        out.push(why(&format!(
            "a found root of {} arguments named {argument}, the search rides one argument alone",
            searched.len()
        )));
        return;
    };
    let var = match declared(&one.1) {
        Some(var) if doc.holds(var) => var,
        Some(var) => {
            out.push(why(&format!("a found root searched by undeclared ${var}")));
            return;
        }
        None => {
            out.push(why(&format!(
                "a found root searched by {}, no variable",
                shown_value(&one.1)
            )));
            return;
        }
    };
    for (name, value) in &f.args {
        if name == argument {
            continue;
        }
        match declared(value) {
            None => {}
            Some(v) if v == var => out.push(why(&format!(
                "a found root of ${v} in {name} beside its own search argument"
            ))),
            Some(v) if doc.holds(v) => {}
            Some(v) => out.push(why(&format!("a found root of undeclared ${v} in {name}"))),
        }
    }
}

/// The variable a value gives, if it is one: `$name` read whole.
fn declared(value: &str) -> Option<&str> {
    value.strip_prefix('$').filter(|v| !v.is_empty())
}

fn shown_value(v: &str) -> String {
    format!("`{v}`")
}

/// The rules of one selection, entered at `path`: no alias that is or
/// shadows a proof key, every object-valued key classified, references
/// selecting their identity. `root` says the outermost selection of the
/// operation, whose own keys the root laws have named.
fn walk(
    doc: &Document,
    sel: &Selection,
    root: bool,
    path: &str,
    a: &Answers,
    out: &mut Vec<String>,
) {
    let why = |m: String| format!("{}: {m}", doc.name);
    for item in sel {
        match item {
            Item::Fragment(fr) => {
                walk(
                    doc,
                    &fr.sel,
                    false,
                    &format!("{path}... on {}", fr.ty),
                    a,
                    out,
                );
            }
            Item::Field(f) => {
                let key = key_of(f);
                let here = format!("{path}{key}");
                if let Some(alias) = &f.alias {
                    if proof_key(a, alias) != proof_key(a, &f.name) {
                        out.push(why(format!("{here}: {alias} shadows a proof key")));
                    }
                }
                let Some(inner) = &f.sel else { continue };
                if !root && !classified(a, key) {
                    out.push(why(format!("{here}: an object-valued key of no class")));
                    continue;
                }
                if !root && holds(&a.references, key) {
                    reference_law(doc, f, &here, a, out);
                    continue;
                }
                walk(doc, inner, false, &format!("{here}/"), a, out);
            }
        }
    }
}

/// The reference law over one field: a connection whose items, or the
/// object itself where it is no connection, select their identity in
/// every branch. A reference of scalars alone is a count and nothing
/// else: no node of another repository can sit in it.
fn reference_law(doc: &Document, f: &Field, path: &str, a: &Answers, out: &mut Vec<String>) {
    let why = |m: String| format!("{}: {m}", doc.name);
    let Some(sel) = &f.sel else { return };
    let items = fields(sel)
        .into_iter()
        .find(|(_, x)| x.name == a.items)
        .map(|(_, x)| x);
    let inner = if let Some(items) = items {
        // A connection of the items and their shape alone: any other key
        // of it would ride beside the nodes unclassified.
        for (k, _) in fields(sel) {
            if !classified(a, k) {
                out.push(why(format!("{path}: a connection of {k}")));
            }
        }
        let Some(sel) = &items.sel else {
            out.push(why(format!("{path}: a connection of no items")));
            return;
        };
        sel
    } else {
        sel
    };
    let connection = items.is_some();
    let fragments: Vec<&Fragment> = inner
        .iter()
        .filter_map(|i| match i {
            Item::Fragment(fr) => Some(fr),
            _ => None,
        })
        .collect();
    if !connection
        && fragments.is_empty()
        && inner.iter().all(|i| match i {
            Item::Field(x) => x.sel.is_none(),
            Item::Fragment(_) => false,
        })
    {
        return;
    }
    if fragments.is_empty() {
        identity_branch(doc, inner, path, a, out);
    } else {
        // The fields that stand beside the fragments are keys of each
        // branch too: a word no branch can answer for rides every
        // branch of the reference alike.
        let beside: Vec<&Item> = inner
            .iter()
            .filter(|i| matches!(i, Item::Field(_)))
            .collect();
        for fr in fragments {
            let mut sel = fr.sel.clone();
            for item in &beside {
                sel.push((*item).clone());
            }
            identity_branch(doc, &sel, &format!("{path} on {}", fr.ty), a, out);
        }
    }
}

/// The identity a reference branch must select: one of the answer's
/// address fields, of the identity's own keys alone.
fn identity_branch(
    doc: &Document,
    sel: &Selection,
    path: &str,
    a: &Answers,
    out: &mut Vec<String>,
) {
    let why = |m: String| format!("{}: {m}", doc.name);
    let id = fields(sel)
        .into_iter()
        .find(|(_, f)| holds(&a.identity.at, &f.name));
    let Some((_, f)) = id else {
        // A branch of no identity stands when every key of it is one
        // of the answers' bare figures and none of them holds a
        // selection: that is what the host's own answer walk does at
        // run time with a node of no identity, which answers by its
        // bare figures alone. Empty bare figures loosen nothing — a
        // branch then has no word to stand on — and the stub keys are
        // not taken in: a stub without its identity stays refused.
        let own = fields(sel);
        if !own.is_empty()
            && own
                .iter()
                .all(|(k, x)| x.sel.is_none() && holds(&a.bare_keys, k))
        {
            return;
        }
        out.push(why(format!("{path}: no identity of its own")));
        return;
    };
    let Some(inner) = &f.sel else {
        out.push(why(format!("{path}: an identity of no selection")));
        return;
    };
    let keys: Vec<&str> = fields(inner).into_iter().map(|(k, _)| k).collect();
    if !keys
        .iter()
        .all(|k| *k == a.identity.name || *k == a.identity.number)
        || keys.is_empty()
    {
        out.push(why(format!("{path}: its identity is {keys:?}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use tehas_ports::{AnswerIdentity, AnswerRoot, Answers, Search};

    /// The fixture answers: one invented provider, no word of a real one.
    fn answers() -> Answers {
        Answers {
            data: "data".to_string(),
            roots: BTreeMap::from([
                ("shed".to_string(), AnswerRoot::Own),
                ("seek".to_string(), AnswerRoot::Found),
                ("keeper".to_string(), AnswerRoot::This),
                ("stalls".to_string(), AnswerRoot::Ids),
            ]),
            identity: AnswerIdentity {
                at: vec!["yard".to_string()],
                number: "shedId".to_string(),
                name: "shedPath".to_string(),
            },
            references: vec!["ledgers".to_string()],
            accounts: vec!["warden".to_string()],
            account_keys: vec!["keeperName".to_string()],
            self_keys: vec!["mine".to_string()],
            stub_keys: vec!["stub".to_string()],
            bare_keys: vec!["bare".to_string()],
            connection: vec!["nextPart".to_string(), "edges".to_string()],
            items: "nodes".to_string(),
            linked: vec!["beside".to_string()],
            cut: None,
        }
    }

    fn search() -> Search {
        Search {
            scope: "shed".to_string(),
            plain: vec!["state".to_string()],
            dated: vec![],
            refused: vec!["OR".to_string()],
            field: Some("seek".to_string()),
            argument: Some("text".to_string()),
            key: Some("q".to_string()),
            order: None,
        }
    }

    fn laws_of(text: &str, instance: &[&str]) -> Vec<String> {
        let doc = parse(text).expect("the fixture document parses");
        let instance: Vec<String> = instance.iter().map(|v| v.to_string()).collect();
        laws(&doc, &answers(), Some(&search()), &instance)
    }

    const OWN: &str = "query Keep($owner: String!, $name: String!) { shed(owner: $owner, name: $name) { shedId shedPath } }";

    #[test]
    fn a_query_of_the_instance_reads_and_keeps_every_law() {
        assert_eq!(laws_of(OWN, &["owner", "name"]), Vec::<String>::new());
        let doc = parse(OWN).unwrap();
        assert_eq!(doc.name, "Keep");
        assert_eq!(doc.vars, ["owner", "name"]);
    }

    #[test]
    fn the_parser_keeps_aliases_arguments_and_inline_fragments() {
        let doc = parse(
            "query Q($o: String!, $n: String!) { shed(owner: $o, name: $n) { mine: shedId ... on Yard { weight } } }",
        )
        .unwrap();
        assert_eq!(doc.vars, ["o", "n"]);
        let Item::Field(f) = &doc.roots[0] else {
            panic!("the root is a field");
        };
        assert_eq!(f.args[0], ("owner".to_string(), "$o".to_string()));
        let Item::Field(mine) = &f.sel.as_ref().unwrap()[0] else {
            panic!("the first branch is a field");
        };
        assert_eq!(mine.alias.as_deref(), Some("mine"));
        assert!(matches!(f.sel.as_ref().unwrap()[1], Item::Fragment(_)));
    }

    #[test]
    fn a_named_fragment_spread_does_not_read() {
        assert!(parse("query Q { shed { ... parts } }").is_err());
    }

    #[test]
    fn text_after_the_operation_is_refused() {
        assert!(parse("query Q { shed { shedId } } trailing").is_err());
    }

    #[test]
    fn a_mutation_is_no_operation_of_the_corpus() {
        let got = laws_of("mutation Shut($owner: String!, $name: String!) { shed(owner: $owner, name: $name) { shedId } }", &["owner", "name"]);
        assert!(got.iter().any(|l| l.contains("no query")), "{got:?}");
    }

    #[test]
    fn a_root_of_no_class_is_refused() {
        let got = laws_of("query Q { thing { shedId } }", &[]);
        assert!(
            got.iter().any(|l| l.contains("a root of no class")),
            "{got:?}"
        );
    }

    #[test]
    fn an_own_root_of_a_variable_its_route_fills_from_no_instance_is_refused() {
        let got = laws_of(OWN, &["owner"]);
        assert!(got.iter().any(|l| l.contains("no instance")), "{got:?}");
    }

    #[test]
    fn an_own_root_of_no_argument_is_refused() {
        let got = laws_of("query Q { shed { shedId } }", &["owner", "name"]);
        assert!(
            got.iter().any(|l| l.contains("no argument to anchor it")),
            "{got:?}"
        );
    }

    #[test]
    fn a_found_root_carries_its_search_beside_plain_arguments() {
        // The ruled truth of the search: exactly one argument bears the
        // name the reach gives its search, and it holds the searched
        // variable, a declared one. Every other argument is a plain
        // literal or a declared variable that is not that one.
        let held = "query Q($text: String!) { seek(text: $text) { shedId } }";
        assert_eq!(laws_of(held, &[]), Vec::<String>::new());
        let paged = "query Q($text: String!, $cursor: String) { seek(type: ISSUE, text: $text, first: 100, after: $cursor) { shedId } }";
        assert_eq!(laws_of(paged, &[]), Vec::<String>::new());
        let missing = "query Q($text: String!) { seek(first: 100) { shedId } }";
        let got = laws_of(missing, &[]);
        assert!(
            got.iter().any(|l| l.contains("0 arguments named text")),
            "{got:?}"
        );
        let twice = "query Q($text: String!) { seek(text: $text, text: $text) { shedId } }";
        let got = laws_of(twice, &[]);
        assert!(
            got.iter().any(|l| l.contains("2 arguments named text")),
            "{got:?}"
        );
        let literal = "query Q($text: String!) { seek(text: \"is:open\", first: 5) { shedId } }";
        let got = laws_of(literal, &[]);
        assert!(got.iter().any(|l| l.contains("no variable")), "{got:?}");
        let twice_word = "query Q($text: String!) { seek(text: $text, after: $text) { shedId } }";
        let got = laws_of(twice_word, &[]);
        assert!(
            got.iter()
                .any(|l| l.contains("beside its own search argument")),
            "{got:?}"
        );
        let idle = "query Q($text: String!) { seek(text: $text, after: $gone) { shedId } }";
        let got = laws_of(idle, &[]);
        assert!(
            got.iter().any(|l| l.contains("undeclared $gone")),
            "{got:?}"
        );
    }

    #[test]
    fn a_reference_branch_of_bare_figures_alone_needs_no_identity() {
        // The closer of the Commit shape, of bare figures: a branch
        // with no identity stands when every key of it is one of the
        // answers' bare figures and holds no selection, as the host's
        // own answer walk takes such a node at run time. The fields
        // beside the fragments are keys of each branch; empty bare
        // figures loosen nothing; a stub of no identity stays refused,
        // and the stub keys are not taken in beside the bare ones.
        let kept = "query Q { shed(owner: $o, name: $n) { shedId shedPath ledgers { ... on Commit { bare } } } }";
        assert_eq!(laws_of(kept, &["o", "n"]), Vec::<String>::new());
        let titled = "query Q { shed(owner: $o, name: $n) { shedId shedPath ledgers { title ... on Commit { bare } } } }";
        let got = laws_of(titled, &["o", "n"]);
        assert!(
            got.iter().any(|l| l.contains("no identity of its own")),
            "{got:?}"
        );
        let object = "query Q { shed(owner: $o, name: $n) { shedId shedPath ledgers { ... on Commit { bare { shedId } } } } }";
        let got = laws_of(object, &["o", "n"]);
        assert!(
            got.iter().any(|l| l.contains("no identity of its own")),
            "{got:?}"
        );
        let stubbed = "query Q { shed(owner: $o, name: $n) { shedId shedPath ledgers { ... on Commit { stub } } } }";
        let got = laws_of(stubbed, &["o", "n"]);
        assert!(
            got.iter().any(|l| l.contains("no identity of its own")),
            "{got:?}"
        );
        // Empty bare figures loosen nothing: the very branch that stood
        // has then no word to stand on.
        let mut a = answers();
        a.bare_keys.clear();
        let doc = parse(kept).expect("the closer reads");
        let got = laws(
            &doc,
            &a,
            Some(&search()),
            &["o".to_string(), "n".to_string()],
        );
        assert!(
            got.iter().any(|l| l.contains("no identity of its own")),
            "{got:?}"
        );
    }

    #[test]
    fn a_found_root_of_an_undeclared_variable_is_refused() {
        let got = laws_of("query Q { seek(text: $gone) { shedId } }", &[]);
        assert!(got.iter().any(|l| l.contains("undeclared")), "{got:?}");
    }

    #[test]
    fn a_self_root_holds_no_argument() {
        assert_eq!(
            laws_of("query Q { keeper { shedId } }", &[]),
            Vec::<String>::new()
        );
        let got = laws_of("query Q($o: String) { keeper(by: $o) { shedId } }", &["o"]);
        assert!(
            got.iter().any(|l| l.contains("a self root of arguments")),
            "{got:?}"
        );
    }

    #[test]
    fn an_object_valued_key_of_no_class_is_refused() {
        let got = laws_of(
            "query Q { shed(owner: $o, name: $n) { shedId shedPath odd { shedId } } }",
            &["o", "n"],
        );
        assert!(got.iter().any(|l| l.contains("of no class")), "{got:?}");
    }

    #[test]
    fn an_alias_that_shadows_a_proof_key_is_refused() {
        let got = laws_of(
            "query Q { shed(owner: $o, name: $n) { shedId shedPath fake: shedPath } }",
            &["o", "n"],
        );
        assert!(got.iter().any(|l| l.contains("shadows")), "{got:?}");
    }

    #[test]
    fn a_reference_selects_its_identity() {
        let kept = "query Q { shed(owner: $o, name: $n) { shedId shedPath ledgers { nodes { yard { shedId shedPath } } } } }";
        assert_eq!(laws_of(kept, &["o", "n"]), Vec::<String>::new());
        let forged = "query Q { shed(owner: $o, name: $n) { shedId shedPath ledgers { nodes { shedId shedPath } } } }";
        let got = laws_of(forged, &["o", "n"]);
        assert!(
            got.iter().any(|l| l.contains("no identity of its own")),
            "{got:?}"
        );
        let wider = "query Q { shed(owner: $o, name: $n) { shedId shedPath ledgers { nodes { yard { shedId shedPath odd } } } } }";
        let got = laws_of(wider, &["o", "n"]);
        assert!(got.iter().any(|l| l.contains("its identity is")), "{got:?}");
    }

    #[test]
    fn a_reference_of_scalars_alone_counts() {
        let got = laws_of(
            "query Q { shed(owner: $o, name: $n) { shedId shedPath ledgers { totalCount } } }",
            &["o", "n"],
        );
        assert_eq!(got, Vec::<String>::new());
    }

    #[test]
    fn an_ids_root_names_its_list_from_the_declaration() {
        let kept = "query Q($ids: [ID!]!) { stalls(ids: $ids) { shedId shedPath } }";
        assert_eq!(laws_of(kept, &[]), Vec::<String>::new());
        let got = laws_of("query Q { stalls(ids: [1, 2]) { shedId } }", &[]);
        assert!(
            got.iter().any(|l| l.contains("no declared list")),
            "{got:?}"
        );
    }

    #[test]
    fn every_key_of_a_read_document_is_listed() {
        let doc = parse(OWN).unwrap();
        let keys = doc.all_keys();
        assert!(keys.iter().any(|k| k == "shed"));
        assert!(keys.iter().any(|k| k == "shedId"));
    }
}
