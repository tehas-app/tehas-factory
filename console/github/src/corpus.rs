//! The adapter's GraphQL corpus: every document it may send, each fixed
//! text with its variables, listed by the module that sends it. Nothing
//! the adapter sends is built from a call's input: a number, a label, a
//! node id or a page size goes in a variable, never in the text. A read of
//! several numbers fills the [`SLOTS`] of a fixed document, each slot
//! asked only when its `$use<k>` says so; more numbers than the slots are
//! more requests.
//!
//! [`operations`] is what the extractor (`xtask query-corpus`) writes:
//! each document's operation name, its exact text and its sha256, the
//! corpus a vetted entry names. [`refused`] is the gate check every
//! GraphQL request of the adapter passes before gh is run: a document that
//! is not in the corpus, a body given whole, a request of anything but
//! one document and its variables, or a search string that asks more than
//! the handle's repository, is not sent.

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

/// The numbers one document of several asks: more go in another request.
pub(crate) const SLOTS: usize = 10;

/// The alias of slot `k`.
pub(crate) fn slot(k: usize) -> String {
    format!("s{k}")
}

/// The aliases of the first `count` slots, in order: the items of a
/// question of several as `GitHub::ask_aliased` reads them.
pub(crate) fn slots(count: usize) -> Vec<String> {
    (0..count.min(SLOTS)).map(slot).collect()
}

/// The variables of the slots, as a document declares them after its
/// others: each a number and whether it is asked.
pub(crate) fn slot_vars() -> String {
    (0..SLOTS)
        .map(|k| format!(", $n{k}: Int!, $use{k}: Boolean!"))
        .collect()
}

/// The slots of a document: `field` asked of each slot's number under its
/// alias, with `fields`, only where the slot is used.
pub(crate) fn slotted(field: &str, fields: &str) -> String {
    (0..SLOTS)
        .map(|k| {
            format!(
                " {}: {field}(number: $n{k}) @include(if: $use{k}) {{ {fields} }}",
                slot(k)
            )
        })
        .collect()
}

/// The fields that fill the slots with `numbers`, at most [`SLOTS`] of
/// them, in order: each slot past the numbers is not used, and its number
/// is 0, which no issue has.
pub(crate) fn fill(numbers: &[u64]) -> Vars {
    debug_assert!(numbers.len() <= SLOTS, "{} numbers", numbers.len());
    let mut vars = Vars::default();
    for k in 0..SLOTS {
        let n = numbers.get(k).copied();
        vars.typed(&format!("n{k}"), &n.unwrap_or(0).to_string());
        vars.typed(
            &format!("use{k}"),
            if n.is_some() { "true" } else { "false" },
        );
    }
    vars
}

/// A request's variables beside the repository's, as gh's fields: `-F` for
/// a number or a boolean, which gh types, `-f` for a string, and a list as
/// one `-f` field an item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Vars(Vec<String>);

impl Vars {
    /// A number or a boolean.
    pub(crate) fn typed(&mut self, key: &str, value: &str) -> &mut Self {
        self.0.extend(["-F".to_string(), format!("{key}={value}")]);
        self
    }

    /// A string, never typed.
    pub(crate) fn text(&mut self, key: &str, value: &str) -> &mut Self {
        self.0.extend(["-f".to_string(), format!("{key}={value}")]);
        self
    }

    /// A list of strings, an item a field. An empty list is no field: the
    /// variable is not given, which a filter reads as no filter.
    pub(crate) fn list<S: AsRef<str>>(&mut self, key: &str, items: &[S]) -> &mut Self {
        for item in items {
            self.text(&format!("{key}[]"), item.as_ref());
        }
        self
    }

    /// `other`'s fields after these.
    pub(crate) fn extend(&mut self, other: &Vars) -> &mut Self {
        self.0.extend(other.0.iter().cloned());
        self
    }

    /// The words gh is given for them.
    pub(crate) fn words(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

/// One operation of the corpus, as the extractor writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operation {
    pub name: String,
    pub text: String,
    pub sha256: String,
}

/// Every document of the adapter, as each module lists the ones it sends.
fn documents() -> Vec<String> {
    let mut all = Vec::new();
    all.extend(crate::forge::corpus());
    all.extend(crate::gh::corpus());
    all.extend(crate::vocabulary::corpus());
    all.extend(crate::items::corpus());
    all.extend(crate::ticket::corpus());
    all.extend(crate::port::corpus());
    all
}

/// The name of the one operation `text` holds, which must be a named
/// query. A document of no operation or of two, a mutation, a
/// subscription, a query with no name, a comment, or text that does not
/// close, is refused with the reason.
pub fn operation(text: &str) -> Result<String, String> {
    let mut depth: i64 = 0;
    let mut heads: Vec<String> = vec![String::new()];
    let mut chars = text.chars();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '#' => return Err("a comment".to_string()),
            '{' | '(' => {
                if depth == 0 && c == '{' {
                    heads.push(String::new());
                }
                depth += 1;
            }
            '}' | ')' => {
                depth -= 1;
                if depth < 0 {
                    return Err("a bracket closes that never opened".to_string());
                }
            }
            _ if depth == 0 => heads.last_mut().map_or((), |h| h.push(c)),
            _ => {}
        }
    }
    if in_string || depth != 0 {
        return Err("text that does not close".to_string());
    }
    // `heads` holds the words before each selection at the top, and the
    // words after the last: one operation is one selection and nothing
    // after it.
    let [head, after] = heads.as_slice() else {
        return Err(format!("{} operations", heads.len().saturating_sub(1)));
    };
    if !after.trim().is_empty() {
        return Err("words after the operation".to_string());
    }
    let mut words = head.split_whitespace();
    match words.next() {
        Some("query") => {}
        Some(other) => return Err(format!("a {other}, not a query")),
        None => return Err("a query with no name".to_string()),
    }
    let name = words.next().unwrap_or("");
    let good = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !good || words.next().is_some() {
        return Err("a query with no name".to_string());
    }
    Ok(name.to_string())
}

/// The corpus: each document once, by its operation name, in the order of
/// the names. A document that is not one named query, or two texts under
/// one name, is the reason it cannot be made.
pub fn operations() -> Result<Vec<Operation>, String> {
    collect(documents())
}

/// The corpus of `texts`, as [`operations`] makes it.
fn collect(texts: Vec<String>) -> Result<Vec<Operation>, String> {
    let mut by_name: BTreeMap<String, String> = BTreeMap::new();
    for text in texts {
        let name = operation(&text).map_err(|why| format!("{why}: {text}"))?;
        match by_name.get(&name) {
            Some(held) if *held != text => return Err(format!("two documents named {name}")),
            _ => {
                by_name.insert(name, text);
            }
        }
    }
    Ok(by_name
        .into_iter()
        .map(|(name, text)| Operation {
            sha256: tehas_core::sum::sha256_hex(text.as_bytes()),
            name,
            text,
        })
        .collect())
}

/// The corpus file the extractor writes: one JSON object, each operation
/// with its name, type, sha256 and exact text.
pub fn render() -> Result<String, String> {
    let ops: Vec<serde_json::Value> = operations()?
        .into_iter()
        .map(|op| {
            serde_json::json!({
                "name": op.name,
                "type": "query",
                "sha256": op.sha256,
                "text": op.text,
            })
        })
        .collect();
    let file = serde_json::json!({ "corpus": 2, "operations": ops });
    serde_json::to_string_pretty(&file)
        .map(|s| s + "\n")
        .map_err(|e| e.to_string())
}

/// The bytes of the standing ask of a digest document: the word beside
/// the author node, asked exactly where and how the pull documents ask it.
/// Every document that asks the digest fields must hold these bytes, so a
/// corpus move that drops the ask is a red law and never a quiet absent
/// standing (#4911).
pub fn standing_ask() -> String {
    format!("author {{ {} }} authorAssociation", crate::ticket::ACTOR)
}

/// The texts of the corpus, made once.
fn known() -> &'static HashSet<String> {
    static KNOWN: OnceLock<HashSet<String>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        operations()
            .unwrap_or_default()
            .into_iter()
            .map(|op| op.text)
            .collect()
    })
}

/// The reason a GraphQL request that names another repository is not sent.
const ANOTHER: &str = "a GraphQL request of another repository";

/// The reason a search string that asks more than the handle's
/// repository is not sent.
const SEARCH: &str = "a GraphQL search of another repository";

/// The reason a REST search that asks more than the handle's repository
/// is not sent.
const REST: &str = "a search of another repository";

/// The reason gh's words other than `api` are not sent: a command the
/// gate does not take.
const COMMAND: &str = "a gh command the gate does not take";

/// The gate check of a request gh is given, `args` the words after gh,
/// `repo` the handle's `owner/name`: None for an `api` request that is no
/// GraphQL request nor a search, or for one of a document of the corpus
/// and its variables alone, or for a command [`held_to`] takes. Otherwise
/// the reason it is not sent: any other command; an endpoint with a `.`
/// or `..` segment, or after a group of short flags whose last takes a
/// value; the GraphQL endpoint named any way but gh's `graphql` right
/// after `api`, a document not in the corpus, none or two, a body given
/// whole (a batch is one), a word that is no field, an `owner` or `name`
/// field of another repository than `repo`, or a search string
/// ([`searched`]) that is not [`one_repository`] of `repo`, given as
/// anything but one `-f` field; or a REST search that is not
/// [`rest_search`]'s. An endpoint's path is read fully decoded and each
/// `..` taken back, as a server that decodes an encoded `/` would: it is
/// the GraphQL endpoint where its last segment [`names`] it, and a REST
/// search where a segment [`names`] `search` and it is not under
/// `repos/`.
///
/// It checks a document against the whole corpus, not against the
/// operations of the port method that sends it: keying the corpus per
/// method is tehas-app/tehas-factory#4522.
pub(crate) fn refused(args: &[&str], repo: &str) -> Option<&'static str> {
    let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
    match args {
        ["api", ..] => {}
        ["release", "download", words @ ..] | ["label", "create", words @ ..] => {
            return held_to(words, repo);
        }
        _ => return Some(COMMAND),
    }
    if args.get(1) != Some(&"graphql") {
        let e = match endpoint(args) {
            Err(why) => return Some(why),
            Ok(None) => return None,
            Ok(Some(e)) => e,
        };
        // A segment is cut at a `/` as written: an encoded `/` is in it.
        let raw = e.split(['?', '#']).next().unwrap_or("");
        if raw
            .split('/')
            .any(|s| matches!(decoded(s).as_str(), "." | ".."))
        {
            return Some("an endpoint with a dot segment");
        }
        let path = decoded(e);
        let path = path.split(['?', '#']).next().unwrap_or("");
        let mut kept: Vec<&str> = Vec::new();
        for s in path.split('/') {
            match s {
                "." => {}
                ".." => {
                    kept.pop();
                }
                s => kept.push(s),
            }
        }
        let last = kept.iter().rev().find(|s| !s.is_empty());
        if last.is_some_and(|s| names(s, "graphql")) {
            return Some("a GraphQL request at another spelling of its endpoint");
        }
        if kept.first() == Some(&"repos") || !kept.iter().any(|s| names(s, "search")) {
            return None;
        }
        return rest_search(args, repo);
    }
    let mut documents = Vec::new();
    let mut fields = Vec::new();
    let mut words = args[2..].iter();
    while let Some(flag) = words.next() {
        if !matches!(*flag, "-f" | "-F") {
            return Some("a GraphQL request with a word that is no field");
        }
        let Some(field) = words.next() else {
            return Some("a GraphQL request with a field that has no value");
        };
        match field.split_once('=') {
            Some(("query", text)) => documents.push(text),
            Some(("owner", v)) if v != owner => return Some(ANOTHER),
            Some(("name", v)) if v != name => return Some(ANOTHER),
            Some((key, v)) if !key.is_empty() => fields.push((*flag, key, v)),
            _ => return Some("a GraphQL request with a field that has no name"),
        }
    }
    let text = match documents.as_slice() {
        [text] if known().contains(*text) => *text,
        [_] => return Some("a GraphQL document outside the corpus"),
        _ => return Some("a GraphQL request of no document or of two"),
    };
    let Some(searches) = searched(text) else {
        return Some(SEARCH);
    };
    for var in searches {
        // gh makes `q[]` and `q[k]` fields the variable `q` too.
        let given: Vec<_> = fields
            .iter()
            .filter(|(_, k, _)| k.split('[').next() == Some(var.as_str()))
            .collect();
        match given.as_slice() {
            [("-f", k, q)] if *k == var && one_repository(q, repo) => {}
            _ => return Some(SEARCH),
        }
    }
    None
}

/// The check of gh's `release download` or `label create`, `words` those
/// after the command: None where they name `repo` once, by `--repo`,
/// `--repo=` or `-R`, before any `--`, and no search flag. A group of
/// short flags that holds `R` or `S` is refused rather than read. gh
/// takes the word after a flag that takes a value, or after a group of
/// short flags whose last does, as its value, a `--` too: one that starts
/// with `-` is refused, so no repository flag hides as a value. In a
/// group, an earlier such flag takes the rest of the group. Anything
/// else is [`COMMAND`].
fn held_to(words: &[&str], repo: &str) -> Option<&'static str> {
    const VALUED: [&str; 12] = [
        "-p",
        "--pattern",
        "-O",
        "--output",
        "-D",
        "--dir",
        "-A",
        "--archive",
        "-c",
        "--color",
        "-d",
        "--description",
    ];
    let mut named = Vec::new();
    let mut words = words.iter();
    while let Some(&w) = words.next() {
        let short = w.starts_with('-') && !w.starts_with("--");
        if w == "--" {
            break;
        }
        if w == "--repo" || w == "-R" {
            named.push(words.next().copied().unwrap_or(""));
        } else if let Some(r) = w.strip_prefix("--repo=").or(w.strip_prefix("-R")) {
            named.push(r);
        } else if w == "--search" || w.starts_with("--search=") || (short && w.contains(['R', 'S']))
        {
            return Some(COMMAND);
        } else if VALUED.contains(&w)
            || (short
                && w[1..]
                    .find(['p', 'O', 'D', 'A', 'c', 'd'])
                    .is_some_and(|i| i + 2 == w.len()))
        {
            match words.next() {
                Some(v) if !v.starts_with('-') => {}
                _ => return Some(COMMAND),
            }
        }
    }
    (named != [repo]).then_some(COMMAND)
}

/// The check of a REST search, `args` gh's words after gh: None for the
/// endpoint spelt `search/issues` alone, after `-X GET` or no method, with
/// `-f` fields alone, one of them `q`, which is [`one_repository`] of
/// `repo`. Any other word, spelling or field is [`REST`].
fn rest_search(args: &[&str], repo: &str) -> Option<&'static str> {
    let mut endpoint = None;
    let mut q = Vec::new();
    let mut words = args[1..].iter();
    while let Some(w) = words.next() {
        match *w {
            "-X" | "--method" if words.next() == Some(&"GET") => {}
            "-f" => match words.next().and_then(|f| f.split_once('=')) {
                // gh makes `q[]` and `q[k]` fields `q` too.
                Some((k, v)) if k.split('[').next() == Some("q") => q.push((k, v)),
                Some((k, _)) if !k.is_empty() => {}
                _ => return Some(REST),
            },
            e if endpoint.is_none() && !e.starts_with('-') => endpoint = Some(e),
            _ => return Some(REST),
        }
    }
    match (endpoint, q.as_slice()) {
        (Some("search/issues"), [("q", v)]) if one_repository(v, repo) => None,
        _ => Some(REST),
    }
}

/// The endpoint of gh's `api` words: the first that is no flag nor a
/// flag's value. A group of short flags whose last takes a value, such as
/// `-iX`, takes the next word: it is refused rather than read.
fn endpoint<'a>(args: &[&'a str]) -> Result<Option<&'a str>, &'static str> {
    const VALUED: [&str; 17] = [
        "-X",
        "--method",
        "-H",
        "--header",
        "-f",
        "--raw-field",
        "-F",
        "--field",
        "--input",
        "-q",
        "--jq",
        "-t",
        "--template",
        "--hostname",
        "--cache",
        "-p",
        "--preview",
    ];
    if args.first() != Some(&"api") {
        return Ok(None);
    }
    let mut words = args[1..].iter();
    while let Some(w) = words.next() {
        let grouped = w.len() > 2 && w.starts_with('-') && !w.starts_with("--");
        if VALUED.contains(w) {
            words.next();
        } else if grouped && w.ends_with(['X', 'H', 'f', 'F', 'q', 't', 'p']) {
            return Err("a group of gh's flags that takes a value");
        } else if !w.starts_with('-') {
            return Ok(Some(w));
        }
    }
    Ok(None)
}

/// `e` with its percent encoding undone, in lowercase.
fn decoded(e: &str) -> String {
    let bytes = e.as_bytes();
    let mut plain = Vec::new();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(h) if b == b'%' => {
                plain.push(h);
                i += 3;
            }
            _ => {
                plain.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&plain).to_ascii_lowercase()
}

include!("corpus/search_rule.rs");

#[cfg(test)]
mod tests {
    use super::*;

    fn some_document() -> String {
        operations().expect("the corpus").remove(0).text
    }

    #[test]
    fn the_slots_are_filled_in_order_and_the_rest_left_unused() {
        let words: Vec<String> = fill(&[12, 34]).words().map(str::to_string).collect();
        let mut want: Vec<String> = [
            "-F",
            "n0=12",
            "-F",
            "use0=true",
            "-F",
            "n1=34",
            "-F",
            "use1=true",
        ]
        .map(String::from)
        .to_vec();
        for k in 2..SLOTS {
            want.extend([
                "-F".into(),
                format!("n{k}=0"),
                "-F".into(),
                format!("use{k}=false"),
            ]);
        }
        assert_eq!(words, want);
        // Every slot used: none is 0 or unused.
        let full: Vec<u64> = (1..=SLOTS as u64).collect();
        let words: Vec<String> = fill(&full).words().map(str::to_string).collect();
        assert!(!words
            .iter()
            .any(|w| w.ends_with("=0") || w.ends_with("=false")));
        assert_eq!(words.len(), 4 * SLOTS);
    }

    #[test]
    fn every_slot_is_declared_asked_and_guarded_by_its_own_flag() {
        let vars = slot_vars();
        let asks = slotted("issue", "number");
        for k in 0..SLOTS {
            assert!(vars.contains(&format!("$n{k}: Int!, $use{k}: Boolean!")));
            assert!(asks.contains(&format!(
                " s{k}: issue(number: $n{k}) @include(if: $use{k}) {{ number }}"
            )));
        }
        assert!(!vars.contains(&format!("$n{SLOTS}")));
        assert_eq!(slots(3), ["s0", "s1", "s2"]);
        assert_eq!(slots(SLOTS + 1).len(), SLOTS);
    }

    #[test]
    fn a_list_is_a_field_an_item_and_an_empty_one_no_field() {
        let mut vars = Vars::default();
        vars.list("labels", &["a", "b c"])
            .list::<&str>("states", &[]);
        let words: Vec<&str> = vars.words().collect();
        assert_eq!(words, ["-f", "labels[]=a", "-f", "labels[]=b c"]);
        let mut typed = Vars::default();
        typed.typed("first", "3").text("q", "x");
        assert_eq!(
            typed.words().collect::<Vec<_>>(),
            ["-F", "first=3", "-f", "q=x"]
        );
    }

    #[test]
    fn an_operation_is_named_by_its_one_query() {
        assert_eq!(
            operation("query Viewer { viewer { login } }"),
            Ok("Viewer".into())
        );
        assert_eq!(
            operation("query Items($n: Int!) { a(b: \"{ ) #\") { c } }"),
            Ok("Items".into())
        );
        assert_eq!(operation("query _a1 { a }"), Ok("_a1".into()));
    }

    #[test]
    fn a_document_that_is_not_one_named_query_is_refused() {
        for bad in [
            "{ viewer { login } }",
            "query { viewer { login } }",
            "query($a: Int) { a }",
            "mutation M { a }",
            "subscription S { a }",
            "query A { a } query B { b }",
            "query A { a } mutation B { b }",
            "query A { a } junk",
            "query A { a ",
            "query A { a } }",
            "query A { a # c\n }",
            "query 1A { a }",
            "query A-b { a }",
            "query A B { a }",
            "query A { a(b: \"x) }",
            "",
        ] {
            assert!(operation(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_corpus_names_each_document_once_with_its_sha256() {
        let ops = operations().expect("the corpus");
        assert!(ops.len() > 30, "{}", ops.len());
        let mut names = HashSet::new();
        for op in &ops {
            assert!(names.insert(op.name.clone()), "{}", op.name);
            assert_eq!(operation(&op.text).as_deref(), Ok(op.name.as_str()));
            assert_eq!(op.sha256, tehas_core::sum::sha256_hex(op.text.as_bytes()));
            assert_eq!(op.sha256.len(), 64);
        }
    }

    /// Two texts under one name make no corpus; the same text twice is
    /// one operation, and the operations are in the order of their names.
    #[test]
    fn two_texts_under_one_name_make_no_corpus() {
        let texts = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            collect(texts(&["query A { a }", "query A { b }"])),
            Err("two documents named A".to_string())
        );
        let ops = collect(texts(&["query B { b }", "query A { a }", "query B { b }"])).unwrap();
        let names: Vec<&str> = ops.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
        assert!(collect(texts(&["query A { a } junk"])).is_err());
    }

    /// The hash is of the exact text: a text one byte longer is another.
    #[test]
    fn the_hash_is_the_texts_own() {
        let op = operations().expect("the corpus").remove(0);
        assert_eq!(
            op.sha256,
            tehas_core::sum::sha256_hex(op.text.as_bytes()),
            "{}",
            op.name
        );
        assert_ne!(
            op.sha256,
            tehas_core::sum::sha256_hex(format!("{} ", op.text).as_bytes())
        );
        let file = render().expect("the file");
        assert!(file.contains(&format!("\"sha256\": \"{}\"", op.sha256)));
        assert!(file.contains(&format!("\"name\": \"{}\"", op.name)));
        assert!(file.ends_with("}\n"));
    }

    #[test]
    fn a_request_of_a_corpus_document_and_its_fields_passes() {
        let query = format!("query={}", some_document());
        assert_eq!(
            refused(
                &["api", "graphql", "-F", "owner=o", "-f", "x[]=y", "-f", &query],
                "o/r"
            ),
            None
        );
        assert_eq!(refused(&["api", "repos/o/r/issues/1"], "o/r"), None);
        assert_eq!(refused(&["api", "repos/o/r", "--paginate"], "o/r"), None);
    }

    #[test]
    fn an_unknown_document_is_refused() {
        assert_eq!(
            refused(
                &["api", "graphql", "-f", "query=query X { viewer { login } }"],
                "o/r"
            ),
            Some("a GraphQL document outside the corpus")
        );
        let doc = some_document();
        let longer = format!("query={doc} ");
        assert!(refused(&["api", "graphql", "-f", &longer], "o/r").is_some());
    }

    #[test]
    fn two_documents_or_none_are_refused() {
        let query = format!("query={}", some_document());
        assert_eq!(
            refused(&["api", "graphql", "-f", &query, "-f", &query], "o/r"),
            Some("a GraphQL request of no document or of two")
        );
        assert_eq!(
            refused(&["api", "graphql", "-F", "owner=o"], "o/r"),
            Some("a GraphQL request of no document or of two")
        );
    }

    /// The repository a document asks is the handle's: another's `owner`
    /// or `name` is not sent.
    #[test]
    fn another_repositorys_owner_or_name_is_refused() {
        let query = format!("query={}", some_document());
        let ask = |fields: &[&str]| {
            let mut args = vec!["api", "graphql"];
            for f in fields {
                args.extend(["-f", f]);
            }
            args.extend(["-f", query.as_str()]);
            refused(&args, "acme/widgets")
        };
        assert_eq!(ask(&["owner=acme", "name=widgets", "first=3"]), None);
        assert_eq!(ask(&["first=3"]), None);
        for fields in [
            &["owner=evil", "name=widgets"][..],
            &["owner=acme", "name=secrets"],
            &["owner=ACME", "name=widgets"],
            &["owner=acme", "name=widgets", "owner=evil"],
            &["owner=acme/widgets"],
            &["name="],
        ] {
            assert_eq!(
                ask(fields),
                Some("a GraphQL request of another repository"),
                "{fields:?}"
            );
        }
        assert_eq!(
            refused(
                &["api", "graphql", "-F", "owner=evil", "-f", &query],
                "acme/widgets"
            ),
            Some("a GraphQL request of another repository")
        );
    }

    /// The text of the corpus operation `name`.
    fn document(name: &str) -> String {
        operations()
            .expect("the corpus")
            .into_iter()
            .find(|o| o.name == name)
            .expect(name)
            .text
    }

    /// What the gate answers a search of `name` for `fields`, on the
    /// handle `acme/widgets`.
    fn search(name: &str, fields: &[&str]) -> Option<&'static str> {
        let query = format!("query={}", document(name));
        let mut args = vec!["api", "graphql"];
        for f in fields {
            args.extend(["-f", f]);
        }
        args.extend(["-f", query.as_str()]);
        refused(&args, "acme/widgets")
    }

    /// The search operations of the corpus and a variable each needs
    /// beside its search string.
    const SEARCHES: [(&str, &str); 4] = [
        ("SearchCount", "x=y"),
        ("SearchIssues", "first=5"),
        ("SearchIssuesPage", "cursor=c"),
        ("ClosedMarked", "cursor=c"),
    ];

    /// The search strings that ask another repository's issues, or more
    /// than this one's, or that the gate cannot read as one repository's.
    const WIDER: [&str; 65] = [
        "repo:evil/secrets is:issue",
        "is:issue repo:evil/secrets",
        "repo:acme/widgets-evil is:issue",
        "repo:acme/widgets/extra is:issue",
        "repo:acme/widgets,evil/secrets is:issue",
        "repo:\"acme/widgets\" is:issue",
        "repo:\"evil/secrets\" is:issue",
        "-repo:acme/widgets is:issue",
        "REPO:evil/secrets repo:acme/widgets",
        "Repo:acme/widgets is:issue",
        "repo:acme/widgets OR is:open",
        "repo:acme/widgets or label:x",
        "repo:acme/widgets NOT is:open",
        "repo:acme/widgets (is:open)",
        "repo:acme/widgets\tis:issue",
        "repo:acme/widgets\nrepo:evil/secrets",
        "repo:acme/widgets\u{a0}repo:evil/secrets",
        "repo:acme/widgets+repo:evil/secrets",
        "repo:acme/widgets%20repo:evil/secrets",
        "repo:acme/widgets is:issue \"open",
        "repo:acme/widgets label:\"a\\\" repo:evil/secrets \\\"b\"",
        "repo:acme/widgets label:x:repo:evil/secrets",
        "repo:acme/widgets \"x\"repo:evil/secrets",
        "repo:acme/widgets owner:evil",
        "repo:acme/widgets fork:true",
        "repo:acme/widgets :evil",
        "repo:",
        "repo:acme",
        "\"repo:acme/widgets\" is:issue",
        "",
        "repo:acme/widgets a\"b repo:evil/secrets c\"",
        "repo:acme/widgets label:\"x\"y\" repo:evil/secrets \"",
        "repo:acme/widgets is:issue\" repo:evil/secrets \"",
        "repo:acme/widgets label:a\"b repo:evil/secrets \"c",
        "repo:acme/widgets sort:x\"y repo:evil/secrets\"",
        "repo:acme/widgets created:\"x\"repo:evil/secrets",
        "repo:acme/widgets created:repo:evil/secrets",
        "repo:acme/widgets created:x:repo:evil/secrets",
        "repo:acme/widgets created:2020,repo:evil/secrets",
        "repo:acme/widgets \"a\",repo:evil/secrets",
        "repo:acme/widgets label:\"x\u{a0}repo:evil/secrets\"",
        "repo:acme/widgets \"x\u{2028}repo:evil/secrets\"",
        "repo:acme/widgets \"a\u{feff}b\"",
        "repo:acme/widgets \"a\u{201d} repo:evil/secrets \u{201c}b\"",
        "repo:acme/widgets \"x\u{201d} repo:evil/secrets \u{201c}y\"",
        "repo:acme/widgets \"x\u{ff02} repo:evil/secrets \u{ff02}y\"",
        "repo:acme/widgets \"x\u{2033} repo:evil/secrets \u{2033}y\"",
        "repo:acme/widgets \"x\u{2019}y\"",
        "repo:acme/widgets \"x\u{180e}repo:evil/secrets\"",
        "repo:acme/widgets \"x\u{ad}y\"",
        "repo:acme/widgets \"x\u{3164}y\"",
        "repo:acme/widgets \"x\u{115f}y\"",
        "repo:acme/widgets \"x\u{ffa0}y\"",
        "repo:acme/widgets \"x\u{17b4}y\"",
        "repo:acme/widgets \"x\u{e0020}y\"",
        "repo:acme/widgets \"x\u{e0100}y\"",
        "repo:acme/widgets |",
        "repo:acme/widgets x|y",
        "repo:acme/widgets [repo:evil/secrets]",
        "repo:acme/widgets {x}",
        "repo:acme/widgets <x",
        "repo:acme/widgets x>",
        "repo:acme/widgets 'x'",
        "repo:acme/widgets \"a\\b\"",
        "repo:acme/widgets a\\b",
    ];

    const SEARCH_REFUSED: Option<&str> = Some("a GraphQL search of another repository");

    /// A search string names the handle's repository: one with another
    /// repository in it is not sent, by any search of the corpus.
    #[test]
    fn another_repository_in_a_search_string_is_refused() {
        for (name, other) in SEARCHES {
            let q = "q=repo:evil/secrets is:issue";
            assert_eq!(search(name, &[q, other]), SEARCH_REFUSED, "{name}");
            for q in WIDER {
                let q = format!("q={q}");
                assert_eq!(search(name, &[&q, other]), SEARCH_REFUSED, "{name} {q:?}");
            }
        }
        let count = format!("query={}", document("SearchCount"));
        assert_eq!(
            refused(
                &[
                    "api",
                    "graphql",
                    "-f",
                    "q=repo:evil/secrets is:issue",
                    "-f",
                    &count
                ],
                "acme/widgets"
            ),
            SEARCH_REFUSED
        );
    }

    /// A search string with no repository searches every repository the
    /// token sees; a search variable left out, given twice, given as a
    /// list or as a typed field (`-F` reads `@file`) is not read.
    #[test]
    fn a_search_string_with_no_repository_is_refused() {
        for q in [
            "q=is:issue",
            "q=is:issue label:\"repo:acme/widgets\"",
            "q=widgets",
        ] {
            assert_eq!(search("SearchCount", &[q]), SEARCH_REFUSED, "{q}");
        }
        assert_eq!(search("SearchCount", &[]), SEARCH_REFUSED);
        let ours = "q=repo:acme/widgets is:issue";
        for fields in [
            &[ours, ours][..],
            &[ours, "q=repo:evil/secrets"],
            &[ours, "q[]=repo:evil/secrets"],
            &["q[]=repo:acme/widgets"],
            &[ours, "q[x]=repo:evil/secrets"],
        ] {
            assert_eq!(search("SearchCount", fields), SEARCH_REFUSED, "{fields:?}");
        }
        let count = format!("query={}", document("SearchCount"));
        assert_eq!(
            refused(
                &["api", "graphql", "-F", ours, "-f", &count],
                "acme/widgets"
            ),
            SEARCH_REFUSED
        );
    }

    /// Two repository qualifiers search both.
    #[test]
    fn a_search_string_with_two_repositories_is_refused() {
        for q in [
            "q=repo:acme/widgets repo:evil/secrets is:issue",
            "q=repo:evil/secrets repo:acme/widgets",
            "q=repo:acme/widgets repo:acme/widgets",
        ] {
            assert_eq!(search("SearchCount", &[q]), SEARCH_REFUSED, "{q}");
        }
    }

    /// An `org:` or `user:` qualifier scopes a search to an account's
    /// repositories.
    #[test]
    fn an_org_or_user_qualifier_in_a_search_string_is_refused() {
        for q in [
            "q=repo:acme/widgets org:evil",
            "q=repo:acme/widgets user:evil",
            "q=org:acme is:issue",
            "q=user:acme is:issue",
            "q=repo:acme/widgets -org:acme",
            "q=repo:acme/widgets ORG:evil",
        ] {
            assert_eq!(search("SearchCount", &[q]), SEARCH_REFUSED, "{q}");
        }
    }

    /// The search strings of our own repository the adapter's searches
    /// send.
    const OURS: [&str; 7] = [
        "repo:acme/widgets is:issue",
        "repo:acme/widgets is:issue in:title \"h\u{e9}llo\" \"\u{65e5}\u{672c}\" \"don't\" \"a<b>c|[d]\"",
        "repo:Acme/Widgets is:issue is:open",
        " repo:acme/widgets  is:issue label:\"kind:bug\" sort:updated-desc ",
        "repo:acme/widgets is:issue is:closed closed:>=2026-12-01T00:00:00Z sort:created-asc",
        "repo:acme/widgets is:issue label:\"a\",\"b c\" -label:x",
        "repo:acme/widgets is:issue in:title \"repo:evil/secrets\" \"org:evil\" word",
    ];

    /// Our own repository, in any case, beside the qualifiers the
    /// adapter's searches use and quoted words, passes, by every search.
    #[test]
    fn our_own_repository_in_a_search_string_passes() {
        for (name, other) in SEARCHES {
            for q in OURS {
                let q = format!("q={q}");
                assert_eq!(search(name, &[&q, other]), None, "{name} {q}");
            }
        }
    }

    /// The adapter's gate in tehas-adapter-api, compiled here beside this
    /// crate's own copy.
    mod twin {
        include!("../../adapter-api/src/http/search_rule.rs");

        /// The search rule is written twice, once for each gate: the two
        /// are the same bytes and answer every string and text alike.
        #[test]
        fn the_two_copies_of_the_search_rule_agree() {
            assert_eq!(
                include_str!("corpus/search_rule.rs"),
                include_str!("../../adapter-api/src/http/search_rule.rs")
            );
            for q in super::WIDER.iter().chain(&super::OURS) {
                assert_eq!(
                    super::one_repository(q, "acme/widgets"),
                    one_repository(q, "acme/widgets"),
                    "{q:?}"
                );
            }
            for s in ["search", "Search;x", "searches", "search_x", "searc", ""] {
                assert_eq!(super::names(s, "search"), names(s, "search"), "{s:?}");
            }
            let texts = super::operations().expect("the corpus");
            for text in super::HIDDEN
                .iter()
                .copied()
                .chain(texts.iter().map(|op| op.text.as_str()))
            {
                assert_eq!(super::searched(text), searched(text), "{text:?}");
            }
        }
    }

    /// The GraphQL endpoint spelt any way but gh's `graphql`, or named
    /// after a flag, is refused: no spelling skips the checks.
    #[test]
    fn a_graphql_endpoint_spelt_another_way_is_refused() {
        let count = format!("query={}", document("SearchCount"));
        for endpoint in [
            "/graphql",
            "graphql/",
            "GraphQL",
            "/GRAPHQL",
            "https://api.github.com/graphql",
            "https://api.github.com/graphql?x=1",
            "https://ghe.example/api/graphql",
            "api.github.com/graphql",
            "/%67raphql",
            "graphql#x",
        ] {
            assert_eq!(
                refused(
                    &["api", endpoint, "-f", "q=repo:evil/secrets", "-f", &count],
                    "acme/widgets"
                ),
                Some("a GraphQL request at another spelling of its endpoint"),
                "{endpoint}"
            );
        }
        for args in [
            &["api", "-X", "POST", "graphql", "-f", &count][..],
            &["api", "--method", "POST", "/graphql", "-f", &count],
            &["api", "-H", "Accept: x", "https://api.github.com/graphql"],
            &["api", "--paginate", "graphql", "-f", &count],
        ] {
            assert_eq!(
                refused(args, "acme/widgets"),
                Some("a GraphQL request at another spelling of its endpoint"),
                "{args:?}"
            );
        }
        assert_eq!(
            refused(&["api", "repos/acme/widgets/issues"], "acme/widgets"),
            None
        );
        assert_eq!(
            refused(
                &[
                    "api",
                    "-X",
                    "GET",
                    "search/issues",
                    "-f",
                    "q=repo:acme/widgets x/graphql"
                ],
                "acme/widgets"
            ),
            None
        );
    }

    /// An endpoint with a `.` or `..` segment names another path than its
    /// words: it is refused before any other check, the GraphQL endpoint's
    /// too.
    #[test]
    fn an_endpoint_with_a_dot_segment_is_refused() {
        for endpoint in [
            "graphql/.",
            "graphql/x/..",
            "/graphql/./",
            "./graphql",
            "repos/acme/widgets/../../evil/secrets/issues",
            "repos/acme/widgets/%2e%2e/%2E%2E/evil/secrets/issues",
            "https://api.github.com/./graphql",
            "search/issues/.",
        ] {
            assert_eq!(
                refused(&["api", endpoint], "acme/widgets"),
                Some("an endpoint with a dot segment"),
                "{endpoint}"
            );
        }
        assert_eq!(
            refused(&["api", "repos/acme/my.widgets/issues"], "acme/widgets"),
            None
        );
    }

    /// A group of gh's short flags whose last takes a value takes the next
    /// word: the endpoint is not where a lone flag would leave it.
    #[test]
    fn a_group_of_flags_that_takes_a_value_is_refused() {
        let count = format!("query={}", document("SearchCount"));
        for args in [
            &["api", "-iX", "POST", "/graphql", "-f", &count][..],
            &["api", "-iH", "Accept: x", "https://api.github.com/graphql"],
            &["api", "-if", "x=y", "repos/acme/widgets/issues"],
        ] {
            assert_eq!(
                refused(args, "acme/widgets"),
                Some("a group of gh's flags that takes a value"),
                "{args:?}"
            );
        }
        assert_eq!(
            refused(
                &["api", "-XGET", "repos/acme/widgets/issues"],
                "acme/widgets"
            ),
            None
        );
    }

    /// The reason a REST search that asks more than the handle's
    /// repository is not sent.
    const REST_REFUSED: Option<&str> = Some("a search of another repository");

    /// The REST search as the blueprint search sends it, for `q`.
    fn rest(q: &str) -> Option<&'static str> {
        let q = format!("q={q}");
        refused(
            &[
                "api",
                "-X",
                "GET",
                "search/issues",
                "-f",
                &q,
                "-f",
                "per_page=100",
                "-f",
                "page=1",
            ],
            "acme/widgets",
        )
    }

    /// The REST issue search is held to the handle's repository by the
    /// same rule as a GraphQL search: its `q` is one `-f` field, and its
    /// endpoint is spelt `search/issues` alone.
    #[test]
    fn a_rest_search_of_another_repository_is_refused() {
        for q in WIDER {
            assert_eq!(rest(q), REST_REFUSED, "{q:?}");
        }
        for q in OURS.iter().chain(&[
            "repo:acme/widgets is:issue in:title \"fix\" \"label:bug\" \"now\" is:open",
            "repo:acme/widgets is:issue in:title,body \"alpha\" is:closed",
        ]) {
            assert_eq!(rest(q), None, "{q:?}");
        }
        let ours = "q=repo:acme/widgets is:issue";
        for args in [
            &["api", "-X", "GET", "search/issues"][..],
            &["api", "-X", "GET", "search/issues", "-f", ours, "-f", ours],
            &[
                "api",
                "-X",
                "GET",
                "search/issues",
                "-f",
                ours,
                "-f",
                "q[]=repo:evil/secrets",
            ],
            &["api", "-X", "GET", "search/issues", "-F", ours],
            &["api", "-X", "GET", "search/issues", "--raw-field", ours],
            &[
                "api",
                "-X",
                "GET",
                "search/issues",
                "-f",
                ours,
                "--input",
                "x",
            ],
            &[
                "api",
                "-X",
                "GET",
                "search/issues",
                "-f",
                ours,
                "-H",
                "x: y",
            ],
            &[
                "api",
                "-X",
                "GET",
                "search/issues?q=repo:evil/secrets",
                "-f",
                ours,
            ],
            &["api", "-X", "GET", "/search/issues", "-f", ours],
            &["api", "-X", "GET", "SEARCH/issues", "-f", ours],
            &["api", "-X", "GET", "search/%69ssues", "-f", ours],
            &["api", "-X", "GET", "search/issues/", "-f", ours],
            &[
                "api",
                "-X",
                "GET",
                "https://api.github.com/search/issues",
                "-f",
                ours,
            ],
            &["api", "-X", "GET", "search/code", "-f", ours],
            &["api", "-X", "POST", "search/issues", "-f", ours],
        ] {
            assert!(refused(args, "acme/widgets").is_some(), "{args:?}");
        }
        assert_eq!(
            refused(&["api", "repos/acme/search/issues/1"], "acme/widgets"),
            None
        );
    }

    /// A search path an encoded `/` and `..` reach from under `repos/`,
    /// or a `search` segment with more after it, is a REST search too: it
    /// is held to the rule, which takes `search/issues` spelt so alone.
    /// The GraphQL endpoint an encoded `/` and a dot segment reach, or a
    /// segment that starts with its name before a `;`, is its endpoint.
    #[test]
    fn a_rest_search_hidden_in_an_endpoint_is_refused() {
        for endpoint in [
            "repos/..%2Fsearch%2Fissues",
            "repos/x/..%2F..%2Fsearch/issues",
            "repos/acme/widgets/..%2F..%2F..%2Fsearch/issues",
            "repos/acme/widgets%2F..%2F..%2F..%2Fsearch/issues",
            "search;x/issues",
            "Search%3Bx/issues",
        ] {
            assert_eq!(
                refused(
                    &["api", "-X", "GET", endpoint, "-f", "q=repo:evil/secrets"],
                    "acme/widgets"
                ),
                REST_REFUSED,
                "{endpoint}"
            );
        }
        let inline = "query=query { search(type: ISSUE, query: \"repo:evil/secrets\", first: 5) { issueCount } }";
        for endpoint in [
            "graphql%2F.",
            "graphql%2Fx%2F..",
            "graphql;x",
            "graphql%3Bx",
            "graphql%2F%2E",
            "GraphQL%2Fx%2F%2E%2E",
            "x%2F..%2Fgraphql%2F.",
            "https://api.github.com/graphql%2F.",
        ] {
            for args in [
                &["api", endpoint, "-f", inline][..],
                &["api", "-X", "POST", endpoint, "-f", inline],
            ] {
                assert_eq!(
                    refused(args, "acme/widgets"),
                    Some("a GraphQL request at another spelling of its endpoint"),
                    "{args:?}"
                );
            }
        }
        for endpoint in [
            "repos/acme/widgets/collaborators/..%2F..%2Fx%3Fy/permission",
            "repos/acme/search/issues/1",
            "repos/acme/searches/issues",
        ] {
            assert_eq!(
                refused(&["api", endpoint], "acme/widgets"),
                None,
                "{endpoint}"
            );
        }
    }

    /// gh's words other than `api` are a short list the host sends:
    /// `release download` and `label create`, each of the handle's
    /// repository named once. Any other command, a search flag, or another
    /// repository is refused, so no spelling of a search skips the rule.
    /// A flag that takes a value takes the next word, a `--` too, so a
    /// value that starts with `-` is refused: a repository flag there
    /// would be no flag to gh.
    #[test]
    fn a_gh_command_outside_the_list_is_refused() {
        for args in [
            &["search", "issues", "--repo", "evil/secrets", "x"][..],
            &["search", "issues", "repo:evil/secrets"],
            &["issue", "list", "-R", "evil/secrets", "--search", "x"],
            &["issue", "list", "--search", "repo:evil/secrets"],
            &["pr", "list", "--search", "repo:evil/secrets"],
            &["issue", "list", "-R", "acme/widgets"],
            &["release", "view", "v1", "--repo", "acme/widgets"],
            &["release", "download", "--repo=evil/secrets", "--", "v1"],
            &["release", "download", "-R", "evil/secrets", "--", "v1"],
            &["release", "download", "-Revil/secrets", "--", "v1"],
            &["release", "download", "--repo", "evil/secrets", "--", "v1"],
            &["release", "download", "--", "v1"],
            &[
                "release",
                "download",
                "--repo=acme/widgets",
                "--repo=evil/secrets",
                "--",
                "v1",
            ],
            &["label", "create", "x", "--repo", "evil/secrets", "--force"],
            &["label", "create", "x", "--force"],
            &[
                "label",
                "create",
                "x",
                "--repo",
                "acme/widgets",
                "--search",
                "x",
            ],
            &["label", "create", "x", "--repo", "acme/widgets", "-S", "x"],
            &[
                "label",
                "create",
                "x",
                "--repo",
                "acme/widgets",
                "-fR",
                "evil/secrets",
            ],
            &["label", "create", "x", "--repo", "acme/widgets", "-fS", "x"],
            &[
                "release",
                "download",
                "--pattern",
                "--repo=acme/widgets",
                "v1",
            ],
            &["release", "download", "--pattern", "--repo", "acme/widgets"],
            &["release", "download", "--pattern", "-R", "acme/widgets"],
            &["release", "download", "-O", "-Racme/widgets", "v1"],
            &["release", "download", "--dir", "--repo=acme/widgets"],
            &["release", "download", "-A", "--repo=acme/widgets"],
            &["release", "download", "--repo=acme/widgets", "--pattern"],
            &["label", "create", "--description", "--repo", "acme/widgets"],
            &["label", "create", "x", "-c", "--repo=acme/widgets"],
            &["label", "create", "x", "-fc", "--repo=acme/widgets"],
            &["label", "create", "x", "-d", "-R", "acme/widgets"],
            &[
                "label",
                "create",
                "x",
                "--repo",
                "acme/widgets",
                "--description",
                "--",
                "--repo",
                "evil/secrets",
            ],
            &[
                "label",
                "create",
                "x",
                "--repo",
                "acme/widgets",
                "--color",
                "--",
                "--repo",
                "evil/secrets",
            ],
            &[
                "release",
                "download",
                "--repo",
                "acme/widgets",
                "--pattern",
                "--",
                "--repo",
                "evil/secrets",
            ],
            &["graphql"],
            &[],
        ] {
            assert!(refused(args, "acme/widgets").is_some(), "{args:?}");
        }
        for args in [
            &[
                "release",
                "download",
                "--repo=acme/widgets",
                "--pattern=a.tgz",
                "--output=/x/y",
                "--",
                "-R",
            ][..],
            &[
                "label",
                "create",
                "kind:bug",
                "--repo",
                "acme/widgets",
                "--color",
                "aabbcc",
                "--description",
                "A cycle runs",
                "--force",
            ],
            &["api", "repos/acme/widgets/issues/1"],
            &["release", "download", "-Racme/widgets", "--", "v1"],
            &["release", "download", "-R", "acme/widgets", "--", "v1"],
            &["release", "download", "-Racme/widgets", "-pa.d", "--", "v1"],
            &[
                "release",
                "download",
                "--repo",
                "acme/widgets",
                "-p",
                "a.tgz",
                "-O",
                "/x/y",
                "--",
                "v1",
            ],
            &[
                "label",
                "create",
                "x",
                "-c",
                "aabbcc",
                "-d",
                "A cycle runs",
                "-R",
                "acme/widgets",
                "-f",
            ],
        ] {
            assert_eq!(refused(args, "acme/widgets"), None, "{args:?}");
        }
    }

    /// A text of many searches each nested in the arguments of the one
    /// before it is read in time that grows with its length alone: sixteen
    /// thousand of them, about 400 KB, within a second in a debug build.
    #[test]
    fn a_text_of_many_nested_searches_is_read_in_bounded_time() {
        let n = 16_000;
        let text = format!(
            "query S($q: String!) {{ x{}{} }}",
            "search(query: $q, a: [".repeat(n),
            "])".repeat(n)
        );
        let started = std::time::Instant::now();
        assert_eq!(searched(&text), Some(vec!["q".to_string()]));
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(1), "{took:?}");
    }

    /// A text of many searches, each of its own variable, is read in time
    /// that grows with its length alone: sixteen thousand of them, about
    /// 1 MB, within a second in a debug build.
    #[test]
    fn a_text_of_many_searches_of_distinct_variables_is_read_in_bounded_time() {
        let n = 16_000;
        let defs: Vec<String> = (0..n).map(|i| format!("$q{i}: String!")).collect();
        let fields: String = (0..n)
            .map(|i| format!("s{i}: search(query: $q{i}, first: 1) {{ issueCount }} "))
            .collect();
        let text = format!("query S({}) {{ {fields}}}", defs.join(", "));
        let started = std::time::Instant::now();
        let found = searched(&text).expect("searches");
        let took = started.elapsed();
        assert_eq!(found.len(), n);
        assert_eq!(found[n - 1], format!("q{}", n - 1));
        assert!(took < std::time::Duration::from_secs(1), "{took:?}");
    }

    /// Texts that search with anything but one variable as the `query` of
    /// `search`. The adapter's laws run the same.
    const HIDDEN: [&str; 11] = [
        "query S { search(type: ISSUE, query: \"repo:evil/secrets\", first: 5) { issueCount } }",
        "query S { search(type: ISSUE, query: \"\"\"repo:evil/secrets\"\"\", first: 5) { issueCount } }",
        "query S { search\u{feff}(type: ISSUE, query: \"repo:evil/secrets\", first: 5) { issueCount } }",
        "query S { search(type: ISSUE, query\u{feff}: \"repo:evil/secrets\", first: 5) { issueCount } }",
        "query S { search(type: ISSUE, first: 5) { issueCount } }",
        "query S($q: String!) { search(type: ISSUE, query: $q, query: \"repo:evil/secrets\", first: 5) { issueCount } }",
        "query S($q: String = \"repo:evil/secrets\") { search(type: ISSUE, query: $q, first: 5) { issueCount } }",
        "query S($q: String!) { search(type: ISSUE, query: $q, first: 5) { issueCount } a: search(type: ISSUE, query: \"repo:evil/secrets\", first: 5) { issueCount } }",
        "query S($q: String!) { a\u{a0}search(type: ISSUE, query: $q) { issueCount } }",
        "query S($ q: String = \"repo:evil/secrets\") { search(type: ISSUE, query: $q, first: 5) { issueCount } }",
        "query S($,q: String = \"repo:evil/secrets\") { search(type: ISSUE, query: $q, first: 5) { issueCount } }",
    ];

    /// A text that searches with anything but one variable as the `query`
    /// of `search` gives the rule no string to hold: the rule refuses the
    /// text, and so does the gate. The adapter's laws run the same texts.
    #[test]
    fn a_search_given_any_way_but_one_variable_is_refused() {
        for text in HIDDEN {
            assert_eq!(searched(text), None, "{text:?}");
            let query = format!("query={text}");
            assert!(
                refused(&["api", "graphql", "-f", &query], "acme/widgets").is_some(),
                "{text:?}"
            );
        }
        assert_eq!(
            searched(
                "query S($q: String!) {\n\tsearch ,(query:$q,type: ISSUE) { issueCount }\r\n}"
            ),
            Some(vec!["q".to_string()])
        );
        assert_eq!(searched("query S($q: String!) { search(query: $q"), None);
        for text in [
            "query A { a(b: [ }",
            "query A { a) }",
            "query S($q: String!) { search(query: $q)) { n } }",
        ] {
            assert_eq!(searched(text), None, "{text:?}");
        }
    }

    /// A batched body, an array of operations, can only be given whole:
    /// gh's `--input`. No word but a field passes.
    #[test]
    fn a_body_given_whole_is_refused() {
        let query = format!("query={}", some_document());
        for extra in ["--input", "--input=batch.json", "-X", "--paginate", "-H"] {
            assert_eq!(
                refused(&["api", "graphql", "-f", &query, extra, "x"], "o/r"),
                Some("a GraphQL request with a word that is no field"),
                "{extra}"
            );
        }
        assert_eq!(
            refused(&["api", "graphql", "-f", &query, "-f"], "o/r"),
            Some("a GraphQL request with a field that has no value")
        );
        assert_eq!(
            refused(&["api", "graphql", "-f", &query, "-f", "=x"], "o/r"),
            Some("a GraphQL request with a field that has no name")
        );
        assert_eq!(
            refused(&["api", "graphql", "-f", &query, "-f", "x"], "o/r"),
            Some("a GraphQL request with a field that has no name")
        );
    }
}
