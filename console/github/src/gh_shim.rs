//! The host's gh shim (host/shim/gh): which call is a write, and the line a
//! write leaves in the write log.
//!
//!   console gh <real gh> <log> [words]
//!
//! The shim takes the token and execs this. A call this does not know as a
//! write is a read and execs the real gh at once: no copy of a stream and no
//! line. A write runs gh, keeps its error stream to read GitHub's status from,
//! and appends one tab-separated line to <log>: the time in UTC, the kind
//! (`api POST`, `issue comment`, ...), the repository, the issue or PR number,
//! gh's exit status, and 403 or 429 when gh's error stream says so, else `-`.
//! Nothing else reaches the line: not the token, not a body, not a field value.
//! `gh api graphql` always posts, so it is told by the operation at the start
//! of its query: a mutation is a write of kind `api POST` (#792). Only a
//! query given plain after a field flag is a document this rule reads: a
//! document carried by `--input` or asked for from a file or standard input
//! is no text the rule can read, and the ask is a write. The ask is
//! the bare word `graphql` wherever it stands among the call's words: a
//! method word before or after it hides nothing, and only a word the call
//! carries as a flag's value says nothing. The header flags (`-H`,
//! `--header`) and the host flag (`--hostname`) cannot turn a read into a
//! write: each is a read flag, with the value it takes. A long flag this
//! does not know, an abbreviation of a known one included, is a write too:
//! what it carries cannot be told, so the call decides as a write.
//!
//! On a read-only instance (TEHAS_READ_ONLY=1, #608) only the calls [`reads`]
//! knows run; every other one, a write or a command it does not know, is
//! refused, says what it would have been, and exits 0. An `api` call that is
//! not known to write, and that the guard cannot account for word by word, is
//! not run either and ends 64 with a line that says why: a script must not
//! take its empty output for GitHub's answer. So ends a graphql query that
//! holds the word mutation in its text and is not seen to be one.
//!
//! A log that cannot be written changes nothing of gh's result: one word about
//! it comes on the error stream after gh's own.
//!
//! A write GitHub refused for a rate limit (#649 part 2) is sent once more, and
//! only that call: the first answer is thrown away, and after
//! TEHAS_GH_RETRY_WAIT seconds [60] the same words go to gh again. Each attempt
//! is a line of the log. gh shows no Retry-After, and GitHub asks for a minute
//! when it names none. A write that reads standard input (`-`, or a word that
//! ends in `@-` or `=-`) is sent once, because its input cannot be read twice.
//! So is a write made at a terminal (standard input or output is one): gh's
//! output stays the terminal, so gh can still prompt, open an editor and print
//! as it goes, and a person sees a rate limit at once. Only a write whose output
//! is no terminal has that output held until the last attempt. Nothing is
//! shared between calls, so a call that waits holds up no other. A caller
//! with TEHAS_GH_RETRY=0 has every write sent once: tehas's own Rust runners
//! set it, so their bound is never spent in this wait.
//!
//! Exit: gh's own; 64 no real gh or no log named, or an `api` call that a
//! read-only instance cannot account for; 127 gh cannot be run.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, IsTerminal as _, Write as _};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;
use tehas_core::grammar::all_digits;
use tehas_core::time;

const USAGE: &str = "usage: console gh <real gh> <log> [words]";

/// What a write is: its kind, and the repository and number it names, each
/// empty when the arguments do not say.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Write {
    pub kind: String,
    pub repo: String,
    pub number: String,
}

/// The write a call makes, or None for a read. From the arguments alone.
pub(crate) fn classify(args: &[String]) -> Option<Write> {
    let (kind, repo, number) = match args.first().map(String::as_str) {
        Some("api") => api(args)?,
        Some(cmd @ ("issue" | "pr" | "label")) => verb(cmd, args)?,
        _ => return None,
    };
    Some(Write { kind, repo, number })
}

// gh decides its own method: -X wins, a call with fields and no method posts,
// a call with neither is a read. graphql always posts, so the first word of
// its document says everything (#792): the ask is the bare word graphql
// wherever it stands, and a method word before or after it changes nothing
// of that; only the word a flag carries as its value says nothing. The
// document is the value of the field named query that stands last, as -f
// gives it: -F gives a variable, which is no document, so an assignment
// through the variable flag marks the ask a write on either side of the
// flag. The header flags (-H, --header) and the host flag (--hostname)
// carry a value and cannot make a read write: each is inert, its value
// saying nothing of its own. A long flag the rule does
// not know, an abbreviation of a known one included, decides as a write:
// what it carries cannot be told.
fn api(args: &[String]) -> Option<(String, String, String)> {
    let mut path = "";
    let mut method = String::new();
    let mut repo = String::new();
    let mut fields = false;
    let mut graphql = false;
    let mut unknown = false;
    let mut query = "";
    let mut query_seen = false;
    let mut var_query = false;
    let mut input_seen = false;
    let mut prev = "";
    for a in args {
        let a = a.as_str();
        let given = matches!(prev, "-f" | "--field" | "--raw-field");
        let after_var_flag = prev == "-F";
        // The word is a flag's value when the word before it names a flag
        // that takes one: as a value it says nothing of its own.
        let as_value = matches!(
            prev,
            "-R" | "--repo"
                | "-X"
                | "--method"
                | "-f"
                | "--field"
                | "-F"
                | "--raw-field"
                | "--input"
                | "--jq"
                | "--template"
                | "--cache"
                | "-H"
                | "--header"
                | "--hostname"
        ) || short_takes_value(prev);
        match prev {
            "-R" | "--repo" => repo = a.to_string(),
            "-X" | "--method" => method = a.to_string(),
            _ => {}
        }
        prev = a;
        if let Some((flag, value)) = short(a) {
            if value.is_empty() {
                // The value is the next word, read as the separate form is.
                prev = flag;
                fields |= flag != "-X";
            } else if flag == "-X" {
                method = value.to_string();
            } else {
                fields = true;
                if let Some(q) = value.strip_prefix("query=") {
                    if flag == "-f" {
                        // The document is the query assignment that stands
                        // last, so each one replaces the value before it.
                        query = q;
                        query_seen = true;
                    } else {
                        // An assignment through the variable flag: the rule
                        // reads no document there, so the ask is a write.
                        var_query = true;
                    }
                }
            }
        } else if let Some(m) = a.strip_prefix("--method=") {
            method = m.to_string();
        } else if let Some(r) = a.strip_prefix("-R=").or_else(|| a.strip_prefix("--repo=")) {
            repo = r.to_string();
        } else if a == "graphql" && !as_value {
            graphql = true;
        } else if a == "--input" {
            fields = true;
            input_seen = true;
        } else if matches!(a, "--field" | "--raw-field") {
            fields = true;
        } else if let Some(v) = ["--field=", "--raw-field=", "--input="]
            .iter()
            .find_map(|p| a.strip_prefix(p))
        {
            fields = true;
            if a.starts_with("--input=") {
                input_seen = true;
            } else if let Some(q) = v.strip_prefix("query=") {
                query = q;
                query_seen = true;
            }
        } else if a.starts_with("--") && !as_value && !known_long(a) {
            unknown = true;
        } else if let Some(q) = a.strip_prefix("query=") {
            if given {
                query = q;
                query_seen = true;
            } else if after_var_flag {
                var_query = true;
            }
        } else if a.starts_with(|c: char| c.is_ascii_alphabetic())
            && a.contains('/')
            && !as_value
            && path.is_empty()
        {
            path = a;
        }
    }
    if unknown {
        let (path_repo, number) = from_path(path);
        if repo.is_empty() {
            repo = path_repo;
        }
        return Some(("api POST".to_string(), repo, number));
    }
    if graphql {
        // The ask always posts, so it is a read only when the rule can see
        // its document: the document is the assignment that stands last,
        // and one carried by --input, asked for from a file (`@file`) or
        // from standard input (`-`), or arriving through the variable flag,
        // is a write unless the query text the rule keeps is visible to the
        // rule and names no mutation. What the rule cannot read, it cannot
        // call a read.
        let visible =
            query_seen && !input_seen && !var_query && !query.starts_with('@') && query != "-";
        if !visible || mutation(query) {
            return Some(("api POST".to_string(), repo, String::new()));
        }
        return None;
    }
    let kind = match method.to_uppercase().as_str() {
        "" if fields => "api POST".to_string(),
        "" => return None,
        m => format!("api {m}"),
    };
    let (path_repo, number) = from_path(path);
    if repo.is_empty() {
        repo = path_repo;
    }
    Some((kind, repo, number))
}

// The words gh reads as a boolean: the whole of what may stand after the
// equals sign of a boolean flag.
const BOOL_WORDS: [&str; 12] = [
    "1", "0", "t", "f", "T", "F", "true", "false", "TRUE", "FALSE", "True", "False",
];

// The long flags the rule reads, exactly: the field, method and input forms
// and the repository, with the value joined or not; and the api flags that
// shape only the answer and never the request: the filter, the template and
// the age, whose value cannot change the request, joined or not, and paging,
// the answer headers and silence, which gh takes only with a word of the
// list above. The header and the host carry a value that cannot make a read
// write, so they are read flags too, joined or not. An abbreviation of any
// of them is not on the list, and so is no long flag the rule reads.
fn known_long(a: &str) -> bool {
    matches!(
        a,
        "--field"
            | "--raw-field"
            | "--input"
            | "--method"
            | "--repo"
            | "--jq"
            | "--template"
            | "--cache"
            | "--paginate"
            | "--include"
            | "--silent"
            | "--header"
            | "--hostname"
    ) || [
        "--field=",
        "--raw-field=",
        "--input=",
        "--method=",
        "--repo=",
        "--jq=",
        "--template=",
        "--cache=",
        "--header=",
        "--hostname=",
    ]
    .iter()
    .any(|p| a.starts_with(p))
        || ["--paginate=", "--include=", "--silent="]
            .iter()
            .any(|p| a.strip_prefix(p).is_some_and(|v| BOOL_WORDS.contains(&v)))
}

// A short word of the filter or the template family that takes its value
// from the next word: one letter after the i letters, q or t, and nothing
// else in the word. Such a flag carries the word that stands behind it,
// whatever that word spells.
fn short_takes_value(a: &str) -> bool {
    match a.strip_prefix('-').filter(|r| !r.starts_with('-')) {
        Some(rest) => matches!(rest.trim_start_matches('i'), "q" | "t"),
        None => false,
    }
}

// -X, -f or -F as gh reads a word of short options: after any number of -i,
// which takes no value, with the value attached, after an `=` or not, or
// empty when it is the next word. None for any other word.
fn short(a: &str) -> Option<(&'static str, &str)> {
    let rest = a.strip_prefix('-').filter(|r| !r.starts_with('-'))?;
    let rest = rest.trim_start_matches('i');
    let flag = match rest.chars().next()? {
        'X' => "-X",
        'f' => "-f",
        'F' => "-F",
        _ => return None,
    };
    let value = &rest[1..];
    Some((flag, value.strip_prefix('=').unwrap_or(value)))
}

// The operation is the first word of the document, or its second when the
// first is the name it carries. The document's body begins at its first quote
// or bracket, so no word of it stands as the operation, and each word is read
// whole: `mutations` is not `mutation`.
fn mutation(query: &str) -> bool {
    let head = query.split(['"', '\'', '[', '{', '(']).next().unwrap_or("");
    head.split([' ', '\t', '\n', '\r'])
        .filter(|w| !w.is_empty())
        .take(2)
        .any(|w| w.to_lowercase() == "mutation")
}

// repos/<owner>/<name> names the repository, and the word after issues/ or
// pulls/ the number. A query string says nothing; a leading slash names no
// segment.
fn from_path(path: &str) -> (String, String) {
    let p = path.strip_prefix('/').unwrap_or(path);
    let p = p.split(['?', '\n']).next().unwrap_or("");
    let p = p.strip_suffix('/').unwrap_or(p);
    let segs: Vec<&str> = if p.is_empty() {
        Vec::new()
    } else {
        p.split('/').collect()
    };
    let mut repo = String::new();
    let mut number = String::new();
    for (k, s) in segs.iter().enumerate() {
        if repo.is_empty() && *s == "repos" && segs.len() >= k + 3 {
            repo = format!("{}/{}", segs[k + 1], segs[k + 2]);
        }
        if number.is_empty() && k > 0 && matches!(segs[k - 1], "issues" | "pulls") && all_digits(s)
        {
            number = s.to_string();
        }
    }
    (repo, number)
}

// The verb is the word after the command, and the number the first word of
// only digits after it. A label names no issue or PR, so it carries none.
fn verb(cmd: &str, args: &[String]) -> Option<(String, String, String)> {
    let v = args.get(1)?;
    if !matches!(
        v.as_str(),
        "comment" | "edit" | "create" | "close" | "reopen" | "ready" | "merge" | "delete"
    ) {
        return None;
    }
    let mut repo = String::new();
    let mut number = String::new();
    let mut prev = "";
    for a in &args[2..] {
        if matches!(prev, "-R" | "--repo") {
            repo = a.clone();
        }
        prev = a;
        if let Some(r) = a.strip_prefix("-R=").or_else(|| a.strip_prefix("--repo=")) {
            repo = r.to_string();
        }
        if cmd != "label" && number.is_empty() && all_digits(a) {
            number = a.clone();
        }
    }
    Some((format!("{cmd} {v}"), repo, number))
}

/// 403 or 429 when gh's error stream says so, 403 first; else `-`.
pub(crate) fn marker(stderr: &[u8]) -> &'static str {
    let has = |n: &[u8]| stderr.windows(n.len()).any(|w| w == n);
    if has(b"HTTP 403") {
        "403"
    } else if has(b"HTTP 429") {
        "429"
    } else {
        "-"
    }
}

/// The log's line: six fields, each one word, so no tab or newline of an odd
/// argument takes a field or a line of its own.
pub(crate) fn line(at: i64, w: &Write, rc: i32, marker: &str) -> String {
    let field = |s: &str| {
        if s.is_empty() {
            "-".to_string()
        } else {
            s.replace(['\t', '\n'], " ")
        }
    };
    format!(
        "{}\t{}\t{}\t{}\t{rc}\t{marker}\n",
        time::iso(at),
        field(&w.kind),
        field(&w.repo),
        field(&w.number)
    )
}

/// Whether a call only reads, as a read-only instance (#608) lets it run: a
/// short list, the same as host/sandbox/gh-shim, and anything else counts as
/// a write, so a command gh adds later is refused too. `gh api` is told by
/// [`guard`].
pub(crate) fn reads(args: &[String]) -> bool {
    let a = |k: usize| args.get(k).map(String::as_str).unwrap_or("");
    match (a(0), a(1)) {
        ("search" | "--version" | "version", _) => true,
        ("api", _) => guard(args) == Guard::Reads,
        (cmd, v) => matches!(
            (cmd, v),
            ("issue", "view" | "list" | "status")
                | ("pr", "view" | "list" | "status" | "checks" | "diff")
                | ("repo", "view" | "clone")
                | ("label", "list")
                | ("run", "view" | "list")
                | ("release", "view" | "list" | "download")
                | ("auth", "status" | "token" | "git-credential" | "setup-git")
        ),
    }
}

/// What a read-only instance makes of a `gh api` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Guard {
    Reads,
    /// Known to write: told as any refused write.
    Writes,
    /// Not known to write, and not accounted for: the words say why.
    Held(&'static str),
}

// What a flag of `gh api` does with the value it takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Method,
    Header,
    /// `--raw-field` and `-f`.
    Field,
    /// `--field`.
    Filled,
    /// `-F`: a variable, which is no document.
    Typed,
    Input,
    /// What shapes the answer, or names its host: it says nothing of the call.
    Shape,
}

const HEADER_UNREAD: &str = "it carries a header that cannot be read";

/// The rule of host/sandbox/gh-shim for `gh api`, word for word. It reads with
/// `-X GET`, with no method and no field, or as a graphql query given plain
/// that names no mutation, with POST or no method. A plain header, a host and a
/// preview leave a read a read; a header that carries a login does not pass.
///
/// The words are read as gh reads them. A flag that takes a value takes it
/// joined, after an equals sign, or from the next word. A short word is a
/// cluster: the i's take no value, and the first other letter takes what is
/// left of the word, a leading `=` let go, or the next word.
pub(crate) fn guard(args: &[String]) -> Guard {
    let mut method = "";
    let mut query = "";
    let (mut fields, mut input, mut var_query) = (false, false, false);
    let (mut graphql, mut mutation, mut unknown) = (false, false, false);
    let (mut asks, mut named, mut path) = (false, false, false);
    let mut bad = None;
    // The flag whose value is the next word.
    let mut want: Option<Takes> = None;
    for a in args.iter().map(String::as_str) {
        let mut value = "";
        let mut kind = want.take();
        if kind.is_some() {
            value = a;
        } else if a.starts_with("--") {
            let (name, joined) = match a.split_once('=') {
                Some((name, v)) => (name, Some(v)),
                None => (a, None),
            };
            kind = match name {
                "--method" => Some(Takes::Method),
                "--header" => Some(Takes::Header),
                "--raw-field" => Some(Takes::Field),
                "--field" => Some(Takes::Filled),
                "--input" => Some(Takes::Input),
                "--jq" | "--template" | "--cache" | "--hostname" | "--preview" => {
                    Some(Takes::Shape)
                }
                // A boolean takes no next word, and reads only bare or with a
                // value a boolean parser takes.
                "--paginate" | "--include" | "--silent" => {
                    unknown |= joined.is_some_and(|v| !BOOL_WORDS.contains(&v));
                    None
                }
                // A long word this rule does not know cannot be read.
                _ => {
                    unknown = true;
                    None
                }
            };
            match joined {
                Some(v) => value = v,
                None => want = kind,
            }
        } else if let Some(word) = a.strip_prefix('-').filter(|w| !w.is_empty()) {
            let word = word.trim_start_matches('i');
            let boolean = |w: &str| w.strip_prefix('=').is_some_and(|v| BOOL_WORDS.contains(&v));
            kind = match word.chars().next() {
                Some('X') => Some(Takes::Method),
                Some('H') => Some(Takes::Header),
                Some('f') => Some(Takes::Field),
                Some('F') => Some(Takes::Typed),
                Some('q' | 't' | 'p') => Some(Takes::Shape),
                None => None,
                // Nor can a letter it does not know.
                Some(_) => {
                    unknown |= !boolean(word);
                    None
                }
            };
            if kind.is_some() {
                value = &word[1..];
                if value.is_empty() {
                    want = kind;
                } else if value.len() > 1 {
                    value = value.strip_prefix('=').unwrap_or(value);
                }
            }
        } else if a == "graphql" {
            // It speaks only as a word of its own.
            graphql = true;
        }
        // A plain header says nothing more; any other holds the call, and the
        // first reason stands.
        if kind == Some(Takes::Header) && want.is_none() {
            match header(value) {
                None => continue,
                why => bad = bad.or(why),
            }
        }
        if kind == Some(Takes::Shape) {
            continue;
        }
        // A mutation word speaks against a GET and a graphql ask wherever else
        // it stands, but not in the value of a field with a plain name other
        // than query: gh sends that as a variable or a parameter, or as the
        // name of one operation of the query, which is read here itself.
        let field = matches!(kind, Some(Takes::Field | Takes::Filled | Takes::Typed));
        let said = if field {
            plain_name(value).unwrap_or(value)
        } else {
            a
        };
        if said.to_ascii_lowercase().contains("mutation") {
            let document = value.strip_prefix("query=").filter(|q| !q.starts_with('@'));
            match document {
                _ if kind.is_none() && is_path(a) => path = true,
                _ if kind.is_none() => mutation = true,
                Some(_) if field => named = true,
                // In another field, or in the name of a file, it is a word
                // this rule cannot account for.
                _ => unknown = true,
            }
        }
        if want.is_some() {
            continue;
        }
        match kind {
            // An empty method is no method this rule can read.
            Some(Takes::Method) => method = if value.is_empty() { "none" } else { value },
            Some(Takes::Input) => (input, fields) = (true, true),
            // The query that stands last is the one gh sends. One that this
            // rule does not read as it stands holds the ask.
            Some(takes @ (Takes::Field | Takes::Filled | Takes::Typed)) => {
                fields = true;
                if let Some(q) = value.strip_prefix("query=") {
                    query = q;
                    asks = named && mutates(q);
                    var_query |= takes == Takes::Typed || takes == Takes::Filled && filled_in(q);
                }
            }
            _ => {}
        }
    }
    // A flag at the end that still wants its value cannot be read.
    match want {
        None => {}
        Some(Takes::Header) => bad = bad.or(Some(HEADER_UNREAD)),
        Some(_) => unknown = true,
    }
    if let Some(why) = bad {
        return Guard::Held(why);
    }
    // Beside a graphql ask a path is one word too many.
    unknown |= graphql && path;
    let mut method = method.to_ascii_uppercase();
    // gh posts a graphql ask with no method given, so POST says nothing more.
    if graphql && method == "POST" {
        method.clear();
    }
    // With any other method only a document that begins with the word is told as
    // a mutation.
    let begins = query
        .get(..8)
        .is_some_and(|word| word.eq_ignore_ascii_case("mutation"));
    mutation |= asks && (method.is_empty() || begins);
    let reads = match method.as_str() {
        "GET" => !graphql && !mutation && !named && !unknown,
        "" if graphql => {
            let plain = !query.is_empty() && !query.starts_with('@') && query != "-";
            plain && !mutation && !named && !input && !var_query && !unknown
        }
        "" => !fields && !unknown,
        _ => false,
    };
    // What is known to write: a method that writes, a field or a body with no
    // method named, and an ask that names a mutation.
    let writes = matches!(method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE")
        || method.is_empty() && fields && !graphql
        || graphql && mutation;
    if reads {
        Guard::Reads
    } else if writes {
        Guard::Writes
    } else if graphql && named && method.is_empty() {
        Guard::Held(
            "the text of its query holds the word mutation: give such a name as a field, -F name=...",
        )
    } else {
        Guard::Held("this guard cannot account for every word of it")
    }
}

// Whether the word is a path, which names what a GET reads, as it does with no
// method given. The word graphql, however its path is spelled, is no such path.
fn is_path(word: &str) -> bool {
    let p = word.split(['?', '#']).next().unwrap_or("");
    let p = p.strip_suffix('/').unwrap_or(p);
    let graphql = |p: &str| p == "graphql" || p.ends_with("/graphql");
    let asks = matches!(p, "graphql" | "/graphql")
        || p.split_once("//").is_some_and(|(_, rest)| graphql(rest));
    word.contains('/') && !word.starts_with('-') && !asks
}

// Whether an operation of a graphql document is a mutation: the first word of
// the document, or of what stands after the brace that ends an operation or a
// fragment. Blanks, commas, comments and a byte order mark before it say
// nothing. A document this cannot follow to its end is told as none.
fn mutates(document: &str) -> bool {
    let (mut t, mut open, mut first) = (document, 0, true);
    loop {
        if first {
            t = t.trim_start_matches([' ', ',', '\t', '\r', '\n', '\u{feff}']);
            let end = t
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(t.len());
            if t[..end].eq_ignore_ascii_case("mutation") {
                return true;
            }
            first = t.starts_with('#');
        }
        let Some(at) = t.find(['#', '"', '{', '}', '(', ')', '[', ']']) else {
            return false;
        };
        let mark = t.as_bytes()[at];
        t = &t[at + 1..];
        match mark {
            b'#' => match t.split_once(['\n', '\r']) {
                Some((_, rest)) => t = rest,
                None => return false,
            },
            b'"' => {
                let block = t.strip_prefix("\"\"");
                let end = if block.is_some() { "\"\"\"" } else { "\"" };
                match block.unwrap_or(t).split_once(end) {
                    Some((text, rest)) if !text.contains('\\') => t = rest,
                    _ => return false,
                }
            }
            b'{' | b'(' | b'[' => open += 1,
            _ if open == 0 => return false,
            _ => {
                open -= 1;
                first = open == 0 && mark == b'}';
            }
        }
    }
}

// The name of a field that is plain, letters, digits, underscores and dashes,
// and is not query; None for any other field.
fn plain_name(field: &str) -> Option<&str> {
    let (name, _) = field.split_once('=')?;
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    (!name.is_empty() && name != "query" && name.chars().all(plain)).then_some(name)
}

// Why a header does not pass; None for a plain one: a name of letters, digits
// and dashes that begins with a letter, a colon, and a value on the same line.
fn header(word: &str) -> Option<&'static str> {
    let name = match word.split_once(':') {
        Some((name, _)) if !word.contains('\n') => name,
        _ => return Some(HEADER_UNREAD),
    };
    if !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Some(HEADER_UNREAD);
    }
    let name = name.to_ascii_lowercase();
    let has = |words: [&str; 2]| words.iter().any(|w| name.contains(w));
    if has(["method", "override"]) {
        Some("it carries a header that does not pass here")
    } else if has(["authorization", "cookie"]) {
        Some("it carries a header with a login of its own")
    } else {
        None
    }
}

// Whether the value holds a name that gh knows.
fn filled_in(value: &str) -> bool {
    ["owner", "repo", "branch"].iter().any(|name| {
        value.contains(&format!("{{{name}}}"))
            || value
                .split(&format!(":{name}"))
                .skip(1)
                .any(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
    })
}

// The line of a held call. The second word may be a flag with a value joined
// to it: the line names the endpoint alone, never what a flag carries.
fn held(args: &[String]) -> Option<String> {
    let why = match (args.first().map(String::as_str), guard(args)) {
        (Some("api"), Guard::Held(why)) => why,
        _ => return None,
    };
    let named = match args.get(1).map_or("", String::as_str) {
        flag if flag.starts_with('-') => "with flags",
        endpoint => endpoint,
    };
    Some(format!("gh api {named}; not run, {why}"))
}

// A call no kind of write names, told by its first two words and the
// repository it gives: `gh release create o/r`.
fn other(args: &[String]) -> Write {
    let mut repo = String::new();
    let mut prev = "";
    for a in args {
        if matches!(prev, "-R" | "--repo") {
            repo = a.clone();
        }
        prev = a;
        if let Some(r) = a.strip_prefix("-R=").or_else(|| a.strip_prefix("--repo=")) {
            repo = r.to_string();
        }
    }
    let kind: Vec<&str> = args
        .iter()
        .take(2)
        .map(String::as_str)
        .take_while(|w| !w.starts_with('-'))
        .collect();
    Write {
        kind: kind.join(" "),
        repo,
        number: String::new(),
    }
}

/// What a refused write was, in the words of its log line: `gh issue edit
/// o/r#7`, with no number or repository when the call names none.
pub(crate) fn refused(w: &Write) -> String {
    let mut s = format!("gh {}", w.kind);
    if !w.repo.is_empty() {
        s.push(' ');
        s.push_str(&w.repo);
    }
    if !w.number.is_empty() {
        s.push_str(if w.repo.is_empty() { " #" } else { "#" });
        s.push_str(&w.number);
    }
    s
}

/// GitHub refused the call for a rate limit: gh failed and its error stream
/// says 429, or 403 and a limit's words (`forge::limit_said`), which GitHub
/// puts on lines of their own. Never the words alone: a write sent again
/// after a later step of it failed can make a second issue.
pub(crate) fn rate_limited(rc: i32, stderr: &[u8]) -> bool {
    let text = String::from_utf8_lossy(stderr);
    let low = text.to_lowercase();
    rc != 0
        && (low.contains("http 429")
            || low.contains("http 403") && tehas_core::forge::limit_said(&text).is_some())
}

/// A call that reads standard input, which a second attempt could not read.
pub(crate) fn reads_stdin(args: &[String]) -> bool {
    args.iter()
        .any(|a| a == "-" || a.ends_with("@-") || a.ends_with("=-"))
}

/// Whether a write may be sent a second time, its output held back until then:
/// not when it reads standard input, and not when standard input or output is
/// a terminal, where gh prompts only while its output is the terminal itself.
pub(crate) fn may_resend(args: &[String], stdin_tty: bool, stdout_tty: bool) -> bool {
    !stdin_tty && !stdout_tty && !reads_stdin(args)
}

/// Whether the caller lets a rate-limited write be sent again: not when
/// TEHAS_GH_RETRY is 0.
pub(crate) fn retry_on(given: Option<&str>) -> bool {
    given.map(str::trim) != Some("0")
}

/// The pause before the second attempt: TEHAS_GH_RETRY_WAIT in seconds, or a
/// minute when it is unset or no number.
pub(crate) fn retry_wait(given: Option<&str>) -> Duration {
    Duration::from_secs(given.and_then(|w| w.trim().parse().ok()).unwrap_or(60))
}

fn append(log: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = log.parent() {
        let _ = fs::create_dir_all(dir);
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)?
        .write_all(text.as_bytes())
}

// One attempt of a write: gh's error stream is always kept, its output only
// when a second attempt may follow and the first answer must not reach the
// caller. The line goes to the log at once; whether it could be written is
// the bool.
fn attempt(
    gh: &OsString,
    words: &[OsString],
    w: &Write,
    log: &Path,
    keep: bool,
) -> io::Result<(i32, Output, bool)> {
    let out = Command::new(gh)
        .args(words)
        .stdin(Stdio::inherit())
        .stdout(if keep {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|child| child.wait_with_output())?;
    let rc = out
        .status
        .code()
        .unwrap_or_else(|| 128 + out.status.signal().unwrap_or(0));
    let logged = append(log, &line(time::now(), w, rc, marker(&out.stderr))).is_ok();
    Ok((rc, out, logged))
}

pub fn main(given: &[OsString]) -> u8 {
    let [gh, log, words @ ..] = given else {
        let _ = writeln!(io::stderr(), "{USAGE}");
        return 64;
    };
    let args: Vec<String> = words
        .iter()
        .map(|w| w.to_string_lossy().into_owned())
        .collect();
    let w = classify(&args);
    // A read-only instance (#608): a call that is not a known read is not run
    // and leaves no line in the write log, which counts what reached GitHub.
    // Its caller goes on as after a write that answered nothing.
    // An api call the guard cannot account for is no write it can name, so it
    // ends with a status that is no success.
    if !reads(&args) {
        let held = held(&args);
        let rc = if held.is_some() { 64 } else { 0 };
        let what =
            held.unwrap_or_else(|| w.as_ref().map_or_else(|| refused(&other(&args)), refused));
        if tehas_core::read_only::refuse(&what) {
            return rc;
        }
    }
    let Some(w) = w else {
        let e = Command::new(gh).args(words).exec();
        let _ = writeln!(io::stderr(), "gh: {}: {e}", Path::new(gh).display());
        return 127;
    };
    let log = Path::new(log);
    let cannot = |e: io::Error| {
        let _ = writeln!(io::stderr(), "gh: {}: {e}", Path::new(gh).display());
        127
    };
    let again = retry_on(
        std::env::var(tehas_core::forge::GH_NO_RETRY.0)
            .ok()
            .as_deref(),
    ) && may_resend(&args, io::stdin().is_terminal(), io::stdout().is_terminal());
    let (mut rc, mut out, mut logged) = match attempt(gh, words, &w, log, again) {
        Ok(first) => first,
        Err(e) => return cannot(e),
    };
    let mut err = io::stderr();
    if again && rate_limited(rc, &out.stderr) {
        let wait = retry_wait(std::env::var("TEHAS_GH_RETRY_WAIT").ok().as_deref());
        let _ = writeln!(
            err,
            "gh: rate limited, trying once more in {} s",
            wait.as_secs()
        );
        std::thread::sleep(wait);
        let first_logged = logged;
        (rc, out, logged) = match attempt(gh, words, &w, log, false) {
            Ok(second) => second,
            Err(e) => return cannot(e),
        };
        logged &= first_logged;
    }
    let _ = io::stdout().write_all(&out.stdout);
    let _ = err.write_all(&out.stderr);
    if !logged {
        let _ = writeln!(
            err,
            "gh: the write log {} could not be written",
            log.display()
        );
    }
    u8::try_from(rc).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(words: &[&str]) -> Option<Write> {
        classify(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>())
    }

    fn w(kind: &str, repo: &str, number: &str) -> Option<Write> {
        Some(Write {
            kind: kind.into(),
            repo: repo.into(),
            number: number.into(),
        })
    }

    #[test]
    fn a_refused_write_is_named_by_its_kind_repository_and_number() {
        let r = |words: &[&str]| refused(&c(words).unwrap());
        assert_eq!(
            r(&["issue", "edit", "7", "-R", "o/r", "--add-label", "x"]),
            "gh issue edit o/r#7"
        );
        assert_eq!(
            r(&["label", "create", "x", "-R", "o/r"]),
            "gh label create o/r"
        );
        assert_eq!(r(&["pr", "comment", "3"]), "gh pr comment #3");
        assert_eq!(r(&["api", "-X", "PATCH", "user"]), "gh api PATCH");
    }

    #[test]
    fn read_only_runs_only_the_known_reads() {
        let r = |words: &[&str]| reads(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        for words in [
            &["issue", "view", "12"][..],
            &["pr", "checks", "3"],
            &["repo", "view", "o/r"],
            &["release", "view", "improve", "--repo", "o/r"],
            &["api", "repos/o/r"],
            &["api", "-X", "GET", "repos/o/r/issues"],
            &["api", "graphql", "-f", "query=query { viewer { login } }"],
            &["auth", "git-credential"],
            // `tehas setup` clones the product and sets up git's credentials.
            &["repo", "clone", "o/r", "/tmp/r"],
            &["auth", "setup-git"],
            &["search", "issues", "x"],
        ] {
            assert!(r(words), "{words:?}");
        }
        for words in [
            &["release", "create", "improve", "--prerelease"][..],
            &[
                "release",
                "upload",
                "improve",
                "a.log",
                "--repo",
                "o/r",
                "--clobber",
            ],
            &["release", "edit", "improve"],
            &["release", "delete", "improve"],
            &["repo", "create", "o/r"],
            &["workflow", "run", "ci.yml"],
            &["secret", "set", "X"],
            &["issue", "comment", "7"],
            &["api", "-X", "POST", "repos/o/r/issues"],
            &["api", "graphql", "-f", "query=mutation { x }"],
            &[],
        ] {
            assert!(!r(words), "{words:?}");
        }
    }

    const NAMED: Guard = Guard::Held(
        "the text of its query holds the word mutation: give such a name as a field, -F name=...",
    );

    // The api calls below are lines of words, split at each space.
    fn told(call: &str) -> Guard {
        guard(&call.split(' ').map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn the_guard_reads_what_a_read_may_carry() {
        for call in [
            "api repos/o/r",
            "api -X GET repos/o/r/pulls -f state=open",
            "api repos/o/r/issues -iiX GET -f state=open",
            "api repos/o/r/issues -X=GET -f state=open",
            "api repos/o/r/pulls/7 -H Accept:application/vnd.github.diff",
            "api repos/o/r/pulls/7 -HAccept:application/vnd.github.diff",
            "api -iH Accept:x -H X-GitHub-Api-Version:2022-11-28 repos/o/r",
            "api --header=Accept:x --hostname ghe.example.com repos/o/r",
            "api repos/o/r --preview corsair,nebula",
            "api repos/o/r -pcorsair --paginate --include=false",
            "api repos/o/r -i=true",
            "api repos/o/r -q.files",
            "api repos/o/r -q=.full_name",
            "api repos/o/r -tXf",
            "api -X GET search/code -f q=x --jq .mutation",
            "api graphql -f query=query{x} -q .data.__schema.mutationType",
            "api graphql -F owner=o -F number=7 -f query=query{x}",
            "api graphql --field query=query{a:repository(x:1){id}}",
        ] {
            assert_eq!(told(call), Guard::Reads, "{call}");
        }
    }

    #[test]
    fn the_guard_tells_a_call_known_to_write_whatever_else_it_carries() {
        for call in [
            "api repos/o/r/issues -f body=hi --verbose",
            "api -X POST repos/o/r/issues --slurp",
            "api -XPATCH -HAccept:x repos/o/r/issues/7",
            "api --method=DELETE --hostname=ghe.example.com repos/o/r",
            "api graphql --hostname ghe.example.com -f query=mutation{x}",
            "api graphql --jq .mutation -f query=mutation{x}",
        ] {
            assert_eq!(told(call), Guard::Writes, "{call}");
        }
    }

    #[test]
    fn the_guard_holds_a_call_it_cannot_account_for() {
        for call in [
            "api repos/o/r --verbose",
            "api repos/o/r --slurp",
            "api repos/o/r -X GET -h",
            "api repos/o/r -i=x",
            "api repos/o/r --",
            "api repos/o/r --jq",
            "api repos/o/r --method",
            "api -X HEAD repos/o/r",
            "api graphql --input q.json",
            "api graphql -f query=@q.graphql",
            "api graphql -F query=query{x}",
            "api repos/o/r -H",
            "api repos/o/r -H Accept",
            "api repos/o/r --header=",
            "api repos/o/r -H :x",
            "api repos/o/r -H @headers.txt",
            "api repos/o/r -H Authorization:x",
            "api repos/o/r -X GET --header cookie:a=b",
        ] {
            assert!(matches!(told(call), Guard::Held(_)), "{call}");
        }
        // The line never prints what a flag carries.
        let a = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let line = held(&a(&["api", "-HAuthorization:not-a-secret", "repos/o/r"])).unwrap();
        assert!(line.contains("login") && !line.contains("secret"), "{line}");
        assert_eq!(held(&a(&["issue", "edit", "7"])), None);
        assert_eq!(held(&[]), None);
    }

    #[test]
    fn the_guard_reads_a_project_or_a_branch_of_any_name() {
        for call in [
            "api graphql -F owner=acme -F name=mutation-lab -F number=7 -f query=query{x}",
            "api graphql --raw-field=name=Mutation --field head=fix-mutation -f query=query{x}",
            "api graphql -iiFname=mutation-lab -f=head=mutation=x -f query=query{x}",
            "api graphql -f name=mutation-lab -F name=mutation-lab -f query=query{x}",
            "api graphql -F name=@mutation.txt -F head={branch}-mutation -f query=query{x}",
            "api graphql -f operationName=mutationTypes -f query=query{x}",
            "api -X GET repos/o/r/pulls -f head=acme:fix-mutation",
            "api -X GET repos/o/r/commits/x/check-runs -f check_name=mutation-tests",
            "api -X GET search/issues -f q=mutation",
        ] {
            assert_eq!(told(call), Guard::Reads, "{call}");
        }
        for call in [
            "api graphql -F name=mutation-lab -f query=mutation{x}",
            "api graphql -F name=mutation-lab -F query=mutation{x}",
            "api repos/o/r/issues -f title=mutation-lab",
            "api -X POST repos/o/r/issues -f title=mutation-lab",
        ] {
            assert_eq!(told(call), Guard::Writes, "{call}");
        }
        for call in [
            "api graphql -f names[]=mutation-lab -f query=query{x}",
            "api graphql -f a[query]=mutation-lab -f query=query{x}",
            "api graphql -f query[]=mutation-lab -f query=query{x}",
            "api graphql -f =name=mutation-lab -f query=query{x}",
            "api graphql -f mutation-lab -f query=query{x}",
            "api graphql -f mutation-lab=x -f query=query{x}",
            "api graphql -f query=@mutation.graphql",
            "api graphql --input mutation.json",
            "api graphql -F name=mutation-lab -f query=@q.graphql",
            "api graphql -F name=mutation-lab -f query=query{x} --verbose",
            "api -X GET repos/o/r/pulls -f heads[]=mutation-lab",
            "api -X GET repos/o/r/pulls -f query=mutation-lab",
        ] {
            assert!(matches!(told(call), Guard::Held(_)), "{call}");
        }
    }

    #[test]
    fn the_guard_reads_a_path_of_any_name_with_a_get() {
        for call in [
            "api -X GET repos/acme/mutation-lab/pulls",
            "api repos/acme/widget/branches/fix-mutation -XGET",
            "api --method=get search/issues?q=mutation",
            "api -iX=GET /repos/{owner}/{repo}/branches/Mutation -f per_page=5",
            "api -X POST -X GET repos/acme/mutation-lab/pulls",
            "api -X GET https://api.github.com/repos/acme/mutation-lab",
            "api -X GET repos/acme/graphql-mutation-lab/pulls",
            "api repos/acme/mutation-lab/pulls",
        ] {
            assert_eq!(told(call), Guard::Reads, "{call}");
        }
        for call in [
            "api -X GET -X POST repos/acme/mutation-lab/pulls",
            "api -iXPATCH repos/acme/mutation-lab/pulls/7",
            "api repos/acme/mutation-lab/issues -f title=x",
            "api repos/acme/mutation-lab/issues --input body.json",
            "api -fX=GET repos/acme/mutation-lab/issues",
        ] {
            assert_eq!(told(call), Guard::Writes, "{call}");
        }
        for call in [
            "api -X GET mutation",
            "api -X GET graphql?query=mutation{x}",
            "api -X GET /graphql?query=mutation{x}",
            "api -X GET /graphql/?query=mutation{x/y}",
            "api -X GET https://api.github.com/graphql?query=mutation{x}",
            "api -X GET graphql repos/acme/mutation-lab",
            "api graphql repos/acme/mutation-lab -f query=query{x}",
            "api -X GET /graphql -f query=mutation{x}",
            "api -X GET repos/acme/mutation-lab -f query=query{mutation}",
            "api -X GET repos/acme/mutation-lab --verbose",
            "api -X GET repos/acme/mutation-lab -H X-HTTP-Method-Override:POST",
            "api -X HEAD repos/acme/mutation-lab",
            "api -X GET repos/acme/widget --input mutation/x.json",
            "api -X GET repos/acme/widget --mutation/x",
        ] {
            assert!(matches!(told(call), Guard::Held(_)), "{call}");
        }
    }

    #[test]
    fn the_guard_holds_a_query_with_the_word_in_its_text_and_says_what_to_do() {
        let ask = |q: &str| {
            let words = ["api", "graphql", "-f", &format!("query={q}")];
            guard(&words.map(str::to_string))
        };
        for q in [
            "query{repository(name:\"mutation-lab\",owner:\"acme\"){id}}",
            "{__schema{mutationType{name}}}",
            "query{a(b:\"} mutation {\"){id}} query B{x}",
            "query{a(b:\"\"\"} \" mutation {\"\"\"){id}}",
            "query{x} # mutation{x}",
            "# mutation{x}\nquery{x}",
            "fragment F on Mutation{x} query{x}",
            "mutationType{x}",
            // Not followed to its end.
            "query{a(b:\"\\\"\"){id}} mutation{x}",
            "query{x}} mutation{x}",
            "query{a(b:\"x){id}} mutation{x}",
        ] {
            assert_eq!(ask(q), NAMED, "{q}");
        }
        for q in [
            "mutation{x}",
            "Mutation",
            "\u{feff} ,\t\r\n# a note\r#\n,mutation M{x}",
            "query A{x} mutation B{y}",
            "{a(b:[{c:\"}\"}]){id}}# }\n,mutation B{y}",
            "fragment F on T{a{b}} query A($v:T={a:1}){x(y:\"\")} mutation{y}",
            "query{a(b:\"\"\"{ \" {\"\"\"){id}} mutation{y}",
        ] {
            assert_eq!(ask(q), Guard::Writes, "{q}");
        }
        for call in [
            "api graphql -F query=query{mutation}",
            "api graphql --input q.json -f query=query{mutation}",
            "api graphql -f query=query{mutation} -f query=query{x}",
            "api graphql -f query=mutation{x} -f query=query{x}",
            "api graphql -f query=mutation{x} -f query=@q.graphql",
            "api -X GET graphql -f query=query{mutation}",
            "api -X GET graphql -f query=query{x}mutation{y}",
            "api graphql -f query=,mutation{x} -X GET",
        ] {
            assert!(matches!(told(call), Guard::Held(_)), "{call}");
        }
    }

    #[test]
    fn the_guard_takes_a_post_beside_graphql_for_no_method() {
        for call in [
            "api graphql -X POST -f query=query{x}",
            "api graphql -f query=query{x} --method POST",
            "api -XPOST graphql -F name=mutation-lab -f query=query{x}",
            "api --method=post graphql -f query={x}",
            "api -iX=POST graphql -f query=query{x}",
            "api graphql -X PUT -X POST -f query=query{x}",
            "api graphql -X GET -X POST -f query=query{x}",
        ] {
            assert_eq!(told(call), Guard::Reads, "{call}");
        }
        for call in [
            "api graphql -X POST -f query=mutation{x}",
            "api -XPOST graphql -F query=mutation{x}",
            "api graphql -X POST -f query=query{x} -f query=mutation{x}",
            "api graphql -X POST -X PUT -f query=query{x}",
            "api graphql -X PUT -f query=query{x}",
            "api graphql -X PATCH -f query=query{x}",
            "api graphql -X DELETE -f query=query{x}",
            "api -X POST /graphql -f query=query{x}",
            "api -X POST repos/o/r/issues -f query=query{x}",
            "api -X POST repos/o/r/issues -q graphql -f query=query{x}",
        ] {
            assert_eq!(told(call), Guard::Writes, "{call}");
        }
        assert_eq!(
            told("api graphql -X POST -f query=query{mutationType}"),
            NAMED
        );
        for call in [
            "api graphql -X POST",
            "api graphql -X POST -F query=query{x}",
            "api graphql -X POST -f query=@q.graphql",
            "api graphql -X POST --input q.json",
            "api graphql -X POST --input q.json -f query=query{x}",
            "api graphql -X POST -f query=query{x} --verbose",
            "api graphql -X POSTS -f query=query{x}",
            "api graphql --method= -f query=query{x}",
            "api graphql -X POST -X GET -f query=query{x}",
            "api graphql -X POST -H X-HTTP-Method-Override:PUT -f query=query{x}",
        ] {
            assert!(matches!(told(call), Guard::Held(_)), "{call}");
        }
    }

    #[test]
    fn a_refused_call_no_write_names_is_told_by_its_first_words() {
        let o = |words: &[&str]| {
            refused(&other(
                &words.iter().map(|w| w.to_string()).collect::<Vec<_>>(),
            ))
        };
        assert_eq!(
            o(&[
                "release",
                "upload",
                "improve",
                "a.log",
                "--repo",
                "o/r",
                "--clobber"
            ]),
            "gh release upload o/r"
        );
        assert_eq!(
            o(&["release", "create", "improve", "--prerelease"]),
            "gh release create"
        );
        assert_eq!(o(&["workflow", "-R=o/r", "x"]), "gh workflow o/r");
    }

    #[test]
    fn an_issue_comment_is_a_write_with_its_repository_and_number() {
        assert_eq!(
            c(&["issue", "comment", "12", "-R", "o/r", "--body", "secret"]),
            w("issue comment", "o/r", "12")
        );
    }

    #[test]
    fn an_api_write_names_the_repository_and_number_of_its_path() {
        assert_eq!(
            c(&[
                "api",
                "-X",
                "POST",
                "repos/o/r/issues/12/labels",
                "-f",
                "labels[]=x"
            ]),
            w("api POST", "o/r", "12")
        );
    }

    #[test]
    fn fields_and_no_method_post() {
        assert_eq!(
            c(&["api", "repos/o/r/issues/7/comments", "-f", "body=hello"]),
            w("api POST", "o/r", "7")
        );
        assert_eq!(
            c(&["api", "repos/a/b/git/refs", "-F", "name=x"]),
            w("api POST", "a/b", "")
        );
        assert_eq!(c(&["api", "repos/o/r"]), None);
    }

    #[test]
    fn the_method_forms_name_the_same_kind() {
        assert_eq!(c(&["api", "-XPUT", "repos/a/b"]), w("api PUT", "a/b", ""));
        assert_eq!(
            c(&["api", "--method=PUT", "repos/a/b"]),
            w("api PUT", "a/b", "")
        );
        assert_eq!(c(&["api", "-Xput", "repos/a/b"]), w("api PUT", "a/b", ""));
        assert_eq!(
            c(&["api", "--method=delete", "repos/a/b"]),
            w("api DELETE", "a/b", "")
        );
        assert_eq!(
            c(&["api", "-X", "DELETE", "repos/a/b"]),
            w("api DELETE", "a/b", "")
        );
        assert_eq!(
            c(&["api", "-X=POST", "repos/a/b"]),
            w("api POST", "a/b", "")
        );
        assert_eq!(
            c(&["api", "-iXPATCH", "repos/a/b"]),
            w("api PATCH", "a/b", "")
        );
        assert_eq!(
            c(&["api", "-iX", "PUT", "repos/a/b"]),
            w("api PUT", "a/b", "")
        );
        assert_eq!(c(&["api", "-X=GET", "repos/a/b"]), w("api GET", "a/b", ""));
    }

    #[test]
    fn the_field_forms_post_alike() {
        for words in [
            &["api", "repos/o/r/issues/7/comments", "-fbody=x"][..],
            &["api", "repos/o/r/issues/7/comments", "-f=body=x"],
            &["api", "repos/o/r/issues/7/comments", "-Fbody=x"],
            &["api", "repos/o/r/issues/7/comments", "-ifbody=x"],
            &["api", "repos/o/r/issues/7/comments", "-iF", "body=x"],
            &["api", "repos/o/r/issues/7/comments", "--field=body=x"],
            &["api", "repos/o/r/issues/7/comments", "--raw-field=body=x"],
            &["api", "repos/o/r/issues/7/comments", "--input=file"],
        ] {
            assert_eq!(c(words), w("api POST", "o/r", "7"), "{words:?}");
            assert!(!reads(
                &words.iter().map(|s| s.to_string()).collect::<Vec<_>>()
            ));
        }
        // -i alone, or another short option, is no field.
        assert_eq!(c(&["api", "-i", "repos/o/r"]), None);
        assert_eq!(c(&["api", "-HAccept:x", "repos/o/r"]), None);
    }

    #[test]
    fn a_graphql_mutation_is_seen_in_the_attached_forms_too() {
        for words in [
            &["api", "graphql", "-fquery=mutation { a }"][..],
            &["api", "graphql", "-f=query=mutation { a }"],
            &["api", "graphql", "--raw-field=query=mutation { a }"],
        ] {
            assert_eq!(c(words), w("api POST", "", ""), "{words:?}");
        }
        assert_eq!(c(&["api", "graphql", "-fquery=query { a }"]), None);
    }

    #[test]
    fn reads_are_no_writes() {
        for words in [
            &["issue", "view", "12"][..],
            &["api", "repos/o/r"],
            &["pr", "view", "3", "--repo", "o/r"],
            &["issue", "list", "--repo", "o/r"],
            &["pr", "status"],
            &["label", "list", "--repo", "o/r"],
            &["label", "get", "tehas:ready"],
            &["auth", "status"],
            &["auth", "git-credential"],
            &[],
        ] {
            assert_eq!(c(words), None, "{words:?}");
        }
    }

    #[test]
    fn the_kinds_are_the_two_words_of_the_call() {
        assert_eq!(
            c(&["pr", "comment", "8", "-R", "o/r"]),
            w("pr comment", "o/r", "8")
        );
        assert_eq!(
            c(&["issue", "create", "--repo", "o/r", "--title", "T"]),
            w("issue create", "o/r", "")
        );
        assert_eq!(c(&["issue", "close", "3"]), w("issue close", "", "3"));
        assert_eq!(
            c(&["pr", "reopen", "11", "--repo=o/r"]),
            w("pr reopen", "o/r", "11")
        );
        assert_eq!(c(&["pr", "ready", "6"]), w("pr ready", "", "6"));
        assert_eq!(
            c(&["pr", "merge", "5", "--repo", "o/r"]),
            w("pr merge", "o/r", "5")
        );
        assert_eq!(
            c(&["issue", "edit", "4", "-R", "o/r", "--title", "T"]),
            w("issue edit", "o/r", "4")
        );
        assert_eq!(
            c(&["label", "create", "tehas:ready", "--repo", "o/r"]),
            w("label create", "o/r", "")
        );
        assert_eq!(
            c(&["label", "edit", "tehas:ready", "--repo", "o/r"]),
            w("label edit", "o/r", "")
        );
        assert_eq!(
            c(&["label", "delete", "tehas:ready", "-R", "o/r"]),
            w("label delete", "o/r", "")
        );
        assert_eq!(c(&["label", "create", "42"]), w("label create", "", ""));
    }

    #[test]
    fn the_number_is_a_word_of_only_digits() {
        // A word that only ends in a digit is no number, so a title never
        // reaches the line.
        assert_eq!(
            c(&["issue", "create", "--title", "v2"]),
            w("issue create", "", "")
        );
        assert_eq!(
            c(&["issue", "comment", "1a2", "7"]),
            w("issue comment", "", "7")
        );
    }

    #[test]
    fn graphql_queries_are_reads() {
        for q in [
            "query { viewer { login } }",
            "query($owner: String!, $name: String!) {\n  repository(owner: $owner, name: $name) { pullRequests(states: OPEN, first: 100) { nodes { mutation } } } }",
            "query AddLabel { addLabels(subjectId: \"x\") { clientMutationId } }",
            "AddLabel { addLabels(subjectId: \"x\") { clientMutationId } }",
            "fragment F on Issue { mutation }",
            "{ viewer { mutationField } }",
            "mutations { x }",
        ] {
            let query = format!("query={q}");
            assert_eq!(c(&["api", "graphql", "-f", &query]), None, "{q}");
        }
        assert_eq!(
            c(&[
                "api",
                "graphql",
                "-F",
                "owner=o",
                "-F",
                "name=r",
                "-f",
                "query=query { a }"
            ]),
            None
        );
        // -F gives a variable, which is no document: with no document the
        // rule can see, the ask is a write, whether or not the variable's
        // value spells one.
        assert_eq!(
            c(&["api", "graphql", "-F", "query=query { a }"]),
            w("api POST", "", "")
        );
        assert_eq!(
            c(&["api", "graphql", "-F", "query=mutation { x }"]),
            w("api POST", "", "")
        );
        assert_eq!(
            c(&[
                "api",
                "graphql",
                "-f",
                "q=repo:o/r is:issue is:closed",
                "-f",
                "query=query { a }"
            ]),
            None
        );
        assert_eq!(
            c(&["api", "graphql", "-XPOST", "-f", "query=query { a }"]),
            None
        );
    }

    #[test]
    fn graphql_mutations_are_api_posts() {
        for q in [
            "mutation { x }",
            "MUTATION { x }",
            "\n    AddLabelling\n\n    mutation\n    ($o: String!) {\n      setLabels(subjectId: $o) { clientMutationId }\n    }",
            "mutation($n: Int!) {\n      addLabels(subjectId: $n, labelIds: [\"mutation\"]) { clientMutationId }\n    }",
            "AddLabel mutation($n: Int!) { updateLabels(subjectId: $n) { x } }",
        ] {
            let query = format!("query={q}");
            assert_eq!(c(&["api", "graphql", "-f", &query]), w("api POST", "", ""), "{q}");
        }
    }

    #[test]
    fn a_mutation_is_a_write_behind_the_method_words_too() {
        // The graphql ask is told by its word wherever it stands: a method
        // word ahead of it must not hide a mutation.
        for words in [
            &["api", "-XGET", "graphql", "-f", "query=mutation { a }"][..],
            &["api", "-XGET", "graphql", "-fquery=mutation { a }"],
            &["api", "-XGET", "graphql", "--field=query=mutation { a }"],
            &[
                "api",
                "-XGET",
                "graphql",
                "--raw-field=query=mutation { a }",
            ],
            &["api", "-X", "GET", "graphql", "-f", "query=mutation { a }"],
            &["api", "--method=GET", "graphql", "-fquery=mutation { a }"],
        ] {
            assert_eq!(c(words), w("api POST", "", ""), "{words:?}");
            assert!(
                !reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                "{words:?}"
            );
        }
    }

    #[test]
    fn a_graphql_query_reads_whatever_the_method_words_say() {
        // The decision of a graphql ask is its document alone: method words
        // before or after the ask say nothing of it, and each word of the
        // document is read whole.
        for words in [
            &["api", "-X", "POST", "graphql", "-f", "query=query { a }"][..],
            &["api", "-XPOST", "graphql", "-fquery=query { a }"],
            &["api", "graphql", "-X", "POST", "-f", "query=query { a }"],
            &[
                "api",
                "--method=DELETE",
                "graphql",
                "--field=query=query { a }",
            ],
            &["api", "-XGET", "graphql", "-f", "query=mutations { x }"],
        ] {
            assert_eq!(c(words), None, "{words:?}");
        }
    }

    #[test]
    fn a_graphql_query_the_rule_cannot_read_is_a_write() {
        // The ask always posts, so it reads only when the rule can see its
        // document: a document asked for from a file (`@file`) or from
        // standard input (`-`), or carried by --input, decides as a write
        // even when the words beside it spell a plain query. What the rule
        // cannot read, it cannot call a read.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for words in [
            &["api", "graphql", "-f", "query=@evil.graphql"][..],
            &["api", "graphql", "--field", "query=@evil.graphql"],
            &["api", "graphql", "--raw-field=query=@-"],
            &["api", "graphql", "-f", "query=-"],
            &["api", "graphql", "--input", "q.json"],
            &["api", "graphql", "--input=q.json"],
            &["api", "graphql", "--input", "-"],
            &["api", "graphql", "-if", "query=@evil.graphql"],
            &[
                "api",
                "graphql",
                "--input",
                "q.json",
                "-f",
                "query=query { viewer { login } }",
            ],
            &[
                "api",
                "graphql",
                "--input=q.json",
                "-f",
                "query=query { viewer { login } }",
            ],
            &[
                "api",
                "graphql",
                "-f",
                "query=@evil.graphql",
                "-X",
                "GET",
                "repos/acme/widget",
            ],
        ] {
            assert_eq!(c(words), w("api POST", "", ""), "{words:?}");
            assert!(!r(words), "{words:?}");
        }
        // A document the rule can see keeps answering as a read in every
        // form it is given, and a plain path reads as it does today.
        for words in [
            &["api", "graphql", "-f", "query=query { viewer { login } }"][..],
            &["api", "graphql", "--field=query=query { viewer { login } }"],
            &[
                "api",
                "graphql",
                "--field",
                "query=query { viewer { login } }",
            ],
            &[
                "api",
                "graphql",
                "--raw-field",
                "query=query { viewer { login } }",
            ],
            &["api", "repos/o/r"],
        ] {
            assert_eq!(c(words), None, "{words:?}");
            assert!(r(words), "{words:?}");
        }
    }

    #[test]
    fn the_last_query_assignment_is_the_document_the_rule_reads() {
        // gh sends the document of the query assignment that stands last,
        // so the at sign, the bare dash and the mutation guards are tried
        // against that value, never against an earlier word that merely
        // looked plain. An assignment that arrives through the variable
        // flag marks the ask a write on either side of the flag: the rule
        // reads no document there.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for words in [
            &[
                "api",
                "graphql",
                "-f",
                "query=query { viewer { login } }",
                "-f",
                "query=@evil.graphql",
            ][..],
            &[
                "api",
                "graphql",
                "-f",
                "query=query { viewer { login } }",
                "-f",
                "query=-",
            ],
            &[
                "api",
                "graphql",
                "-f",
                "query=query { viewer { login } }",
                "--field=query=@evil.graphql",
            ],
            &[
                "api",
                "graphql",
                "-f",
                "query=query { viewer { login } }",
                "-F",
                "query=@evil.graphql",
            ],
            &[
                "api",
                "graphql",
                "-f",
                "query=query { viewer { login } }",
                "-Fquery=@evil.graphql",
            ],
            &[
                "api",
                "graphql",
                "-f",
                "query=query { viewer { login } }",
                "-F",
                "query=name",
            ],
        ] {
            assert_eq!(c(words), w("api POST", "", ""), "{words:?}");
            assert!(!r(words), "{words:?}");
        }
        // A plain document that a hidden first assignment stands behind is
        // still the document gh sends, and reads.
        for words in [
            &[
                "api",
                "graphql",
                "-f",
                "query=@evil.graphql",
                "-f",
                "query=query { viewer { login } }",
            ][..],
            &[
                "api",
                "graphql",
                "-f",
                "query=-",
                "-fquery=query { viewer { login } }",
            ],
        ] {
            assert_eq!(c(words), None, "{words:?}");
            assert!(r(words), "{words:?}");
        }
    }

    #[test]
    fn a_long_flag_the_rule_cannot_read_is_a_write() {
        // A long flag the rule does not know, an abbreviation of a known one
        // included, decides as a write: the rule cannot tell what it carries.
        for (words, repo, number) in [
            (&["api", "repos/o/r", "--frobnicate=x"][..], "o/r", ""),
            (&["api", "repos/o/r", "--frobnicate"], "o/r", ""),
            (&["api", "--meth=POST", "repos/a/b"], "a/b", ""),
            (
                &["api", "repos/o/r/issues/7/comments", "--inp=file"],
                "o/r",
                "7",
            ),
            (
                &["api", "repos/o/r/issues/7/comments", "--raw-fi=field=a"],
                "o/r",
                "7",
            ),
        ] {
            assert_eq!(c(words), w("api POST", repo, number), "{words:?}");
            assert!(
                !reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                "{words:?}"
            );
        }
    }

    #[test]
    fn the_lookups_that_filter_their_answer_read() {
        // The host's own account lookups ask a login for its id through the
        // filter flag, the value separate or joined: what the filter holds
        // cannot change the request.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for words in [
            &["api", "users/octocat", "--jq", ".id"][..],
            &["api", "users/octocat", "--jq=.id"],
        ] {
            assert_eq!(c(words), None, "{words:?}");
            assert!(r(words), "{words:?}");
        }
    }

    #[test]
    fn the_flags_that_only_shape_the_answer_read() {
        // The api flags that shape the answer and nothing else: the filter,
        // the template and the age carry a value, joined or not, and paging,
        // the answer headers and silence take a word gh reads as a boolean.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for words in [
            &["api", "repos/o/r", "--template", "t"][..],
            &["api", "repos/o/r", "--template=t"],
            &["api", "repos/o/r", "-t", "t"],
            &["api", "repos/o/r", "-tt"],
            &["api", "repos/o/r", "--cache", "30"],
            &["api", "repos/o/r", "--cache=30"],
            &["api", "repos/o/r", "--paginate"],
            &["api", "repos/o/r", "--paginate=true"],
            &["api", "repos/o/r", "--include"],
            &["api", "repos/o/r", "--include=t"],
            &["api", "repos/o/r", "-i"],
            &["api", "repos/o/r", "--silent"],
        ] {
            assert_eq!(c(words), None, "{words:?}");
            assert!(r(words), "{words:?}");
        }
    }

    #[test]
    fn a_short_cluster_that_carries_nothing_stays_inert() {
        // The short reader takes the method and the fields from the letters
        // X, f and F after the i letters it skips, so a cluster carrying
        // none of them says nothing, and one carrying a letter of its own
        // decides as it does today.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(c(&["api", "-iq", ".id"]), None);
        assert!(r(&["api", "-iq", ".id"]));
        assert_eq!(c(&["api", "-if", "x"]), w("api POST", "", ""));
        assert_eq!(
            c(&["api", "-iXPOST", "repos/a/b"]),
            w("api POST", "a/b", "")
        );
    }

    #[test]
    fn a_flag_shape_the_list_cannot_answer_stays_a_write() {
        // What the list holds only as a shape: an attached value that is no
        // word gh reads as a boolean, an abbreviation of a listed flag, and
        // the earlier unknown word. None is a flag gh would take, so what
        // it carries cannot be told and the call is a write.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for (words, repo, number) in [
            (&["api", "repos/o/r", "--paginate=@-"][..], "o/r", ""),
            (&["api", "repos/o/r", "--paginate=x"], "o/r", ""),
            (&["api", "repos/o/r", "--include=@-"], "o/r", ""),
            (&["api", "repos/o/r", "--silent=@-"], "o/r", ""),
            (&["api", "repos/o/r", "--temp"], "o/r", ""),
            (&["api", "repos/o/r", "--temp=x"], "o/r", ""),
            (&["api", "repos/o/r", "--pag"], "o/r", ""),
            (&["api", "repos/o/r", "--pag=1"], "o/r", ""),
            (&["api", "repos/o/r", "--cach", "30"], "o/r", ""),
            (&["api", "repos/o/r", "--silen"], "o/r", ""),
            // Abbreviations of the header and host flags stay unknown.
            (&["api", "repos/o/r", "--heade", "Accept:x"], "o/r", ""),
            (&["api", "repos/o/r", "--hostnam", "example.com"], "o/r", ""),
            (&["api", "repos/o/r", "--frobnicate=x"], "o/r", ""),
        ] {
            assert_eq!(c(words), w("api POST", repo, number), "{words:?}");
            assert!(!r(words), "{words:?}");
        }
    }

    #[test]
    fn the_header_and_host_flags_read_with_their_values() {
        // A read that carries a header or names a host is still a read:
        // the value is the flag's and says nothing of its own, so a header
        // whose value holds a slash is no path (tehas-app/tehas-factory#5110).
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for words in [
            &["api", "repos/o/r", "-H", "Accept:x"][..],
            &[
                "api",
                "repos/o/r",
                "-H",
                "Accept:application/vnd.github+json",
            ],
            &["api", "repos/o/r", "-HAccept:application/vnd.github+json"],
            &[
                "api",
                "repos/o/r",
                "--header",
                "Accept:application/vnd.github+json",
            ],
            &[
                "api",
                "repos/o/r",
                "--header=Accept:application/vnd.github+json",
            ],
            &["api", "repos/o/r", "--hostname", "ghe.example.com"],
            &["api", "repos/o/r", "--hostname=ghe.example.com"],
            &[
                "api",
                "--hostname",
                "ghe.example.com",
                "-X",
                "GET",
                "repos/o/r",
            ],
            &["api", "repos/o/r", "-X", "GET", "--header", "Accept:x"],
        ] {
            assert!(r(words), "{words:?}");
        }
        // The values say nothing of their own: a word after a read flag is
        // carried by it, and a header with a slash names no repository.
        assert_eq!(c(&["api", "repos/o/r", "-H", "Accept:a/b"]), None);
        assert_eq!(c(&["api", "repos/o/r", "--header", "Accept:a/b"]), None);
        assert_eq!(c(&["api", "-H", "Accept:a/b", "repos/o/r"]), None);
        assert_eq!(
            c(&["api", "repos/o/r", "--hostname", "ghe.example.com"]),
            None
        );
        assert_eq!(
            c(&[
                "api",
                "--hostname",
                "ghe.example.com",
                "-X",
                "GET",
                "repos/o/r"
            ]),
            w("api GET", "o/r", "")
        );
    }

    #[test]
    fn a_write_behind_the_header_and_host_flags_is_still_a_write() {
        // A genuine write stays a write with its headers and host: a method
        // or a field decides the call wherever a read flag stands beside it.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for (words, kind, repo, number) in [
            (
                &["api", "-H", "Accept:x", "-f", "body=hi", "repos/o/r"][..],
                "api POST",
                "o/r",
                "",
            ),
            (
                &["api", "--header", "Accept:x", "-X", "POST", "repos/o/r"],
                "api POST",
                "o/r",
                "",
            ),
            (
                &[
                    "api",
                    "--hostname",
                    "ghe.example.com",
                    "-X",
                    "POST",
                    "repos/o/r",
                ],
                "api POST",
                "o/r",
                "",
            ),
            (
                &[
                    "api",
                    "--hostname",
                    "ghe.example.com",
                    "repos/o/r/issues/7/comments",
                    "-f",
                    "body=x",
                ],
                "api POST",
                "o/r",
                "7",
            ),
            (
                &["api", "--header=Accept:x", "repos/o/r", "-X", "DELETE"],
                "api DELETE",
                "o/r",
                "",
            ),
        ] {
            assert_eq!(c(words), w(kind, repo, number), "{words:?}");
            assert!(!r(words), "{words:?}");
        }
        // The method words keep naming their kind beside a header or a host.
        assert_eq!(
            c(&["api", "--header", "Accept:x", "-X", "PATCH", "repos/o/r"]),
            w("api PATCH", "o/r", "")
        );
        assert_eq!(
            c(&[
                "api",
                "--hostname",
                "ghe.example.com",
                "-X",
                "DELETE",
                "repos/o/r/labels/x"
            ]),
            w("api DELETE", "o/r", "")
        );
    }

    #[test]
    fn a_teller_behind_the_shaping_flags_still_tells() {
        // A field or a mutation behind a flag that shapes the answer is
        // still a write.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for (words, repo, number) in [
            (
                &["api", "repos/x/y", "--paginate", "-f", "body=hi"][..],
                "x/y",
                "",
            ),
            (
                &["api", "--jq", ".id", "graphql", "-f", "query=mutation{x}"],
                "",
                "",
            ),
            (
                &[
                    "api",
                    "repos/o/r",
                    "--paginate",
                    "--silent",
                    "--field",
                    "body=hi",
                ],
                "o/r",
                "",
            ),
        ] {
            assert_eq!(c(words), w("api POST", repo, number), "{words:?}");
            assert!(!r(words), "{words:?}");
        }
    }

    #[test]
    fn a_graphql_word_a_flag_carries_as_its_value_says_nothing_of_its_own() {
        // The word after a flag that takes its value from the next word is
        // carried by that flag and says nothing of its own: a filter, a
        // template or an age asked for the word graphql is a shaped read,
        // and the field and method words beside it decide the call.
        let r = |words: &[&str]| reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for (words, repo) in [
            (
                &["api", "repos/o/r", "--jq", "graphql", "-f", "body=x"][..],
                "o/r",
            ),
            (
                &["api", "repos/o/r", "--template", "graphql", "-f", "body=x"],
                "o/r",
            ),
            (
                &["api", "repos/o/r", "--cache", "graphql", "-f", "body=x"],
                "o/r",
            ),
            (
                &["api", "repos/o/r", "-q", "graphql", "-f", "body=x"],
                "o/r",
            ),
            (
                &["api", "repos/o/r", "-t", "graphql", "-f", "body=x"],
                "o/r",
            ),
            (
                &["api", "repos/o/r", "-iq", "graphql", "-f", "body=x"],
                "o/r",
            ),
            (
                &["api", "repos/o/r", "--jq", "graphql", "--method", "POST"],
                "o/r",
            ),
        ] {
            assert_eq!(c(words), w("api POST", repo, ""), "{words:?}");
            assert!(!r(words), "{words:?}");
        }
        // The same shaped asks keep answering, and a method word beside
        // them names the kind as it does without the value word.
        assert_eq!(c(&["api", "repos/o/r", "--jq", "graphql"]), None);
        assert_eq!(c(&["api", "repos/o/r", "--template", "graphql"]), None);
        assert_eq!(c(&["api", "repos/o/r", "--cache", "graphql"]), None);
        assert_eq!(c(&["api", "repos/o/r", "-q", "graphql"]), None);
        assert_eq!(
            c(&["api", "repos/o/r", "--jq", "graphql", "--method", "GET"]),
            w("api GET", "o/r", "")
        );
        assert_eq!(
            c(&["api", "repos/o/r", "-q", "graphql", "-X", "GET"]),
            w("api GET", "o/r", "")
        );
        assert!(r(&["api", "repos/o/r", "--jq", "graphql"]));
        assert!(r(&[
            "api",
            "repos/o/r",
            "--jq",
            "graphql",
            "--method",
            "GET"
        ]));
    }

    #[test]
    fn the_known_shapes_keep_answering() {
        // The reads the rule keeps answer as they do today, the exact field,
        // method and input forms classify as they do today, and the read safe
        // list stands.
        assert_eq!(c(&["api", "repos/o/r"]), None);
        assert_eq!(
            c(&["api", "-X", "GET", "repos/o/r/issues"]),
            w("api GET", "o/r", "")
        );
        assert_eq!(
            c(&["api", "--method=GET", "repos/a/b"]),
            w("api GET", "a/b", "")
        );
        assert_eq!(
            c(&["api", "--method", "GET", "repos/a/b"]),
            w("api GET", "a/b", "")
        );
        for words in [
            &["api", "repos/o/r/issues/7/comments", "-f", "body=x"][..],
            &[
                "api",
                "repos/o/r/issues/7/comments",
                "-fquery=mutation { a }",
            ],
            &["api", "repos/o/r/issues/7/comments", "--field=body=x"],
            &["api", "repos/o/r/issues/7/comments", "--raw-field=body=x"],
            &["api", "repos/o/r/issues/7/comments", "--input=file"],
            &["api", "-R", "x/y", "-X", "POST", "repos/o/r"],
        ] {
            assert!(
                !reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                "{words:?}"
            );
        }
        for words in [
            &["api", "repos/o/r"][..],
            &["api", "-X", "GET", "repos/o/r/issues"],
            &["api", "graphql", "-f", "query=query { viewer { login } }"],
        ] {
            assert!(
                reads(&words.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                "{words:?}"
            );
        }
        // The mutation word keeps its whole word law wherever it stands.
        assert_eq!(c(&["api", "graphql", "-f", "query=mutations { x }"]), None);
        assert_eq!(
            c(&["api", "graphql", "-f", "query=mutation { x }"]),
            w("api POST", "", "")
        );
    }

    #[test]
    fn a_rest_call_is_told_by_its_method_and_fields() {
        assert_eq!(
            c(&["api", "repos/o/r/branches", "-f", "query=mutation { x }"]),
            w("api POST", "o/r", "")
        );
        assert_eq!(
            c(&[
                "api",
                "-X",
                "POST",
                "repos/o/r/issues/12/comments?mutation=1",
                "-f",
                "body=x"
            ]),
            w("api POST", "o/r", "12")
        );
        assert_eq!(
            c(&["api", "-X", "PATCH", "repos/o/r/pulls/9/"]),
            w("api PATCH", "o/r", "9")
        );
        assert_eq!(
            c(&["api", "-X", "POST", "repos/o/r", "-R", "x/y"]),
            w("api POST", "x/y", "")
        );
    }

    #[test]
    fn a_rate_limit_is_a_failed_429_or_a_403_that_says_so() {
        assert!(rate_limited(1, b"HTTP 429: Too Many Requests"));
        assert!(rate_limited(
            1,
            b"HTTP 403: Forbidden\nAPI rate limit exceeded for installation"
        ));
        assert!(rate_limited(
            1,
            b"http 403: You have exceeded a secondary RATE LIMIT"
        ));
        assert!(!rate_limited(
            1,
            b"HTTP 403: Resource not accessible by integration"
        ));
        assert!(rate_limited(
            1,
            b"API rate limit exceeded for installation\nHTTP 403: Forbidden"
        ));
        // The words alone, or with another status, are no retry.
        assert!(!rate_limited(
            1,
            b"GraphQL: API rate limit exceeded for installation ID 1"
        ));
        assert!(!rate_limited(1, b"label 'Rate Limit' not found"));
        assert!(!rate_limited(1, b"HTTP 404: rate limit docs not found"));
        assert!(!rate_limited(1, b"HTTP 404: Not Found"));
        assert!(!rate_limited(0, b"HTTP 429"));
    }

    #[test]
    fn a_call_that_reads_standard_input_is_sent_once() {
        let s = |w: &[&str]| reads_stdin(&w.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        assert!(s(&["issue", "comment", "3", "--body-file", "-"]));
        assert!(s(&["api", "repos/o/r/issues/3/comments", "--input", "-"]));
        assert!(s(&["api", "repos/o/r/issues/3/comments", "-F", "body=@-"]));
        assert!(s(&["issue", "comment", "3", "--body-file=-"]));
        assert!(s(&["api", "repos/o/r/issues/3/comments", "--input=-"]));
        assert!(!s(&["issue", "comment", "3", "--body", "a - b"]));
        assert!(!s(&["api", "-X", "DELETE", "repos/o/r/labels/x"]));
    }

    #[test]
    fn a_write_at_a_terminal_is_sent_once_with_its_output_left_alone() {
        let a = |w: &[&str]| w.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let pr = a(&["pr", "create", "-R", "o/r"]);
        assert!(may_resend(&pr, false, false));
        assert!(!may_resend(&pr, true, false));
        assert!(!may_resend(&pr, false, true));
        assert!(!may_resend(&pr, true, true));
        assert!(!may_resend(
            &a(&["issue", "comment", "3", "--body-file", "-"]),
            false,
            false
        ));
    }

    #[test]
    fn a_caller_with_tehas_gh_retry_0_has_its_write_sent_once() {
        assert!(retry_on(None));
        assert!(retry_on(Some("1")));
        assert!(retry_on(Some("")));
        assert!(!retry_on(Some("0")));
        assert!(!retry_on(Some(" 0\n")));
    }

    #[test]
    fn the_wait_is_a_minute_unless_named() {
        assert_eq!(retry_wait(None), Duration::from_secs(60));
        assert_eq!(retry_wait(Some("0")), Duration::ZERO);
        assert_eq!(retry_wait(Some("5")), Duration::from_secs(5));
        assert_eq!(retry_wait(Some("soon")), Duration::from_secs(60));
        assert_eq!(retry_wait(Some("-1")), Duration::from_secs(60));
    }

    #[test]
    fn the_marker_is_403_before_429() {
        assert_eq!(marker(b"HTTP 429: Too Many Requests"), "429");
        assert_eq!(
            marker(b"HTTP 403: Resource not accessible by integration"),
            "403"
        );
        assert_eq!(marker(b"HTTP 403: forbidden\nHTTP 429: too many"), "403");
        assert_eq!(marker(b"HTTP 404: Not Found"), "-");
        assert_eq!(marker(b""), "-");
    }

    #[test]
    fn the_line_has_six_fields_of_one_word_each() {
        let l = line(
            0,
            &Write {
                kind: "issue comment".into(),
                repo: "o/\tr\nx".into(),
                number: String::new(),
            },
            1,
            "429",
        );
        assert_eq!(
            l,
            "1970-01-01T00:00:00Z\tissue comment\to/ r x\t-\t1\t429\n"
        );
    }
}
