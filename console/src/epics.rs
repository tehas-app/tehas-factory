//! The open epics of the repository, for the dashboard's epics panel.
//!
//!   console epics <owner/name> <out>
//!
//! An epic is an open issue with sub-issues, GitHub's own links, as the
//! dispatcher reads them (dispatch/src/decide.rs, epic_ok). This reads the open
//! issues a page at a time with gh, keeps the ones with sub-issues and writes
//! <out>, live/epics.json:
//!
//!   {generatedAt, repo, epics: [{number, title, url, total, completed, more,
//!     subIssues: [{number, title, url, state}]}], unlinked: [number]}
//!
//! Newest epic first; the sub-issues in the order the epic gives them, with
//! `state` "open" or "closed". `total` and `completed` are GitHub's count of
//! all of them. Only sub-issues of this repository are listed, the first
//! hundred: `more` is how many of the count are not, so a sub-issue elsewhere,
//! perhaps in a private repository, is never named on the public page. A closed
//! epic is not read, so it leaves the file at the next run.
//!
//! `unlinked` is the open issues labelled `epic` with no sub-issues, newest
//! first: the label is a person's word or the poll's (dispatch/src/decide/epic.rs),
//! the links are what makes the epic, and `tehasbot health` warns about these.
//!
//! The file is written whole or not at all. A read that fails, or an answer
//! with errors or without the list, writes nothing and leaves the file there.
//!
//! `tehas epics [--json]` prints the same document on the terminal: one read
//! of the same pages, the same builder, and a line per epic in text mode.
//!
//! Exit: 0 written or printed; 1 GitHub gave no whole answer, or the file
//! could not be written; 64 usage; 78 without a repository setting.

use serde::de::{Deserializer, IgnoredAny};
use serde::{Deserialize, Serialize};
use std::env;
use std::path::Path;
use tehas_core::file::Temp;
use tehas_core::{call, time};

/// At most this many pages of open issues are read: a thousand.
const PAGES: usize = 10;

const QUERY: &str = r#"query($owner: String!, $name: String!, $cursor: String) {
  repository(owner: $owner, name: $name) {
    issues(states: OPEN, first: 100, after: $cursor, orderBy: {field: CREATED_AT, direction: DESC}) {
      pageInfo { hasNextPage endCursor }
      nodes {
        number title url
        labels(first: 50) { nodes { name } }
        subIssuesSummary { total completed }
        subIssues(first: 100) { nodes { number title url state repository { nameWithOwner } } }
      }
    }
  }
}"#;

/// The document of live/epics.json, and what `tehas epics --json` prints.
/// Its fields sit in the order the file's keys sort to, so the typed write
/// reproduces the pinned bytes of the old untyped one.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    epics: Vec<Epic>,
    generated_at: String,
    repo: String,
    unlinked: Vec<u64>,
}

/// One epic with its sub-issues, the fields of the file in their sorted order.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Epic {
    completed: u64,
    more: u64,
    number: u64,
    sub_issues: Vec<SubIssue>,
    title: String,
    total: u64,
    url: String,
}

/// A sub-issue of the repository itself, as the file names it.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct SubIssue {
    number: u64,
    state: &'static str,
    title: String,
    url: String,
}

/// The answer of one page read: the issue nodes, and the shape that says the
/// answer is whole. A field of a wrong type is a bad answer and refuses the
/// page; what reads as no value is a field that is absent or null, as
/// GitHub's GraphQL says absent with null, and a number written as a string
/// is read. What is no whole answer is no list of issues at all, or an
/// answer that is no JSON.
#[derive(Deserialize)]
struct Answer {
    /// Present in any form, null included, means GitHub said no.
    #[serde(default, deserialize_with = "present")]
    errors: bool,
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    repository: Option<Repository>,
}

#[derive(Deserialize)]
struct Repository {
    issues: Option<Issues>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Issues {
    page_info: Option<PageInfo>,
    /// Absent or no list is no whole answer: the read says so.
    #[serde(default, deserialize_with = "list_or_nothing")]
    nodes: Option<Vec<Node>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    #[serde(default, deserialize_with = "bool_or_false")]
    has_next_page: bool,
    #[serde(default, deserialize_with = "string_or_nothing")]
    end_cursor: Option<String>,
}

/// One open issue, as the query answers it. Every field is optional in the
/// same shapes the old untyped read left out: a node with no number joins
/// neither list, a label of no name labels nothing.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    #[serde(default, deserialize_with = "number_or_nothing")]
    number: Option<u64>,
    #[serde(default, deserialize_with = "string_or_nothing")]
    title: Option<String>,
    #[serde(default, deserialize_with = "string_or_nothing")]
    url: Option<String>,
    #[serde(default)]
    labels: Option<Labels>,
    #[serde(rename = "subIssuesSummary", default)]
    summary: Option<Summary>,
    #[serde(rename = "subIssues", default)]
    sub_issues: Option<SubList>,
}

#[derive(Deserialize)]
struct Labels {
    #[serde(default, deserialize_with = "list_or_nothing")]
    nodes: Option<Vec<Label>>,
}

#[derive(Deserialize)]
struct Label {
    #[serde(default, deserialize_with = "string_or_nothing")]
    name: Option<String>,
}

#[derive(Deserialize)]
struct Summary {
    #[serde(default, deserialize_with = "number_or_nothing")]
    total: Option<u64>,
    #[serde(default, deserialize_with = "number_or_nothing")]
    completed: Option<u64>,
}

#[derive(Deserialize)]
struct SubList {
    #[serde(default, deserialize_with = "list_or_nothing")]
    nodes: Option<Vec<SubNode>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubNode {
    #[serde(default, deserialize_with = "number_or_nothing")]
    number: Option<u64>,
    #[serde(default, deserialize_with = "string_or_nothing")]
    title: Option<String>,
    #[serde(default, deserialize_with = "string_or_nothing")]
    url: Option<String>,
    #[serde(default, deserialize_with = "string_or_nothing")]
    state: Option<String>,
    #[serde(default)]
    repository: Option<RepoRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepoRef {
    #[serde(default, deserialize_with = "string_or_nothing")]
    name_with_owner: Option<String>,
}

impl Node {
    /// GitHub's count of all sub-issues: no summary and no number count none.
    fn total(&self) -> u64 {
        self.summary.as_ref().and_then(|s| s.total).unwrap_or(0)
    }

    fn labelled(&self, label: &str) -> bool {
        self.labels
            .as_ref()
            .and_then(|l| l.nodes.as_ref())
            .is_some_and(|l| l.iter().any(|x| x.name.as_deref() == Some(label)))
    }
}

/// The title or url of a node, in the file's words: a wrong type is empty,
/// and the text is cut at three hundred characters.
fn cut(t: &Option<String>) -> String {
    t.as_deref().unwrap_or("").chars().take(300).collect()
}

/// A field that is there in any form, null included.
fn present<'de, D>(d: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    IgnoredAny::deserialize(d)?;
    Ok(true)
}

// How the answer's scalars are read: a number written as a string is
// read; a field of a wrong type is a bad answer and refuses the page; and a
// field that is absent or null reads as no value, as GitHub's GraphQL says
// absent with null; it is never a silently invented default. Nodes of no
// number join neither list, as the old untyped read left them out.

/// A JSON list, or no list when the field is null; another type, and nodes
/// of the wrong shape, refuse the whole read: an answer whose list is not a
/// list is no whole answer.
fn list_or_nothing<'de, D, T>(d: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct List<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for List<T> {
        type Value = Option<Vec<T>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a list")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Option<Vec<T>>, A::Error> {
            let mut out = Vec::new();
            while let Some(x) = seq.next_element::<T>()? {
                out.push(x);
            }
            Ok(Some(out))
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Option<Vec<T>>, E> {
            Ok(None)
        }
    }
    d.deserialize_any(List(std::marker::PhantomData))
}

/// A JSON number, or one written as a string; null is no number, and a bool
/// or a float is a bad answer.
fn number_or_nothing<'de, D>(d: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    struct Number;
    impl<'de> serde::de::Visitor<'de> for Number {
        type Value = Option<u64>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a number")
        }
        fn visit_u64<E: serde::de::Error>(self, n: u64) -> Result<Option<u64>, E> {
            Ok(Some(n))
        }
        fn visit_i64<E: serde::de::Error>(self, n: i64) -> Result<Option<u64>, E> {
            match u64::try_from(n) {
                Ok(n) => Ok(Some(n)),
                Err(_) => Err(E::custom("a number below zero")),
            }
        }
        fn visit_str<E: serde::de::Error>(self, s: &str) -> Result<Option<u64>, E> {
            match s.parse::<u64>() {
                Ok(n) => Ok(Some(n)),
                Err(_) => Err(E::custom("a number written wrong")),
            }
        }
        fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Option<u64>, E> {
            Err(E::custom("a bool where a number sits"))
        }
        fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Option<u64>, E> {
            Err(E::custom("a fraction where a number sits"))
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Option<u64>, E> {
            Ok(None)
        }
    }
    d.deserialize_any(Number)
}

/// A JSON string; null is no string, and a number or a bool is a bad answer.
fn string_or_nothing<'de, D>(d: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    struct Stringish;
    impl<'de> serde::de::Visitor<'de> for Stringish {
        type Value = Option<String>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a string")
        }
        fn visit_str<E: serde::de::Error>(self, s: &str) -> Result<Option<String>, E> {
            Ok(Some(s.to_string()))
        }
        fn visit_string<E: serde::de::Error>(self, s: String) -> Result<Option<String>, E> {
            Ok(Some(s))
        }
        fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Option<String>, E> {
            Err(E::custom("a bool where a word sits"))
        }
        fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Option<String>, E> {
            Err(E::custom("a number where a word sits"))
        }
        fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Option<String>, E> {
            Err(E::custom("a number where a word sits"))
        }
        fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Option<String>, E> {
            Err(E::custom("a fraction where a word sits"))
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Option<String>, E> {
            Ok(None)
        }
    }
    d.deserialize_any(Stringish)
}

/// A JSON bool; null reads as no next page, and another type is a bad answer.
fn bool_or_false<'de, D>(d: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    struct Boolish;
    impl<'de> serde::de::Visitor<'de> for Boolish {
        type Value = bool;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a bool")
        }
        fn visit_bool<E: serde::de::Error>(self, b: bool) -> Result<bool, E> {
            Ok(b)
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<bool, E> {
            Ok(false)
        }
    }
    d.deserialize_any(Boolish)
}

pub fn main(given: &[String]) -> u8 {
    let [repo, out] = given else {
        eprintln!("usage: console epics <owner/name> <out>");
        return 64;
    };
    let Some((owner, name)) = repo.split_once('/') else {
        eprintln!("console epics: {repo} is not owner/name");
        return 64;
    };
    let nodes = match read(|cursor| gh(owner, name, cursor)) {
        Ok(nodes) => nodes,
        Err(why) => {
            eprintln!("console epics: {why}, live/epics.json left as it was");
            return 1;
        }
    };
    let doc = epics(repo, &nodes, &time::iso(time::now()));
    let body = match serde_json::to_string(&doc) {
        Ok(body) => body,
        Err(e) => {
            eprintln!("console epics: the document does not print: {e}");
            return 1;
        }
    };
    match put(Path::new(out), &format!("{body}\n")) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("console epics: {out} not written: {e}");
            1
        }
    }
}

const USAGE: &str = "usage: tehas epics [--json]";

/// Whether the arguments ask for `--json`, or 64 with the usage.
pub fn words(given: &[String]) -> Result<bool, u8> {
    crate::commands::json_only(given).inspect_err(|_| {
        eprintln!("{USAGE}");
    })
}

/// The document `tehas epics --json` prints: one read of the pages `ask`
/// answers, mapped by the builder that writes the live file, so the command
/// and the panel's file never read or build apart.
fn document(
    repo: &str,
    ask: impl FnMut(Option<&str>) -> Result<String, String>,
    now: &str,
) -> Result<Document, String> {
    Ok(epics(repo, &read(ask)?, now))
}

/// The text mode's lines: one per epic, newest first, and the unlinked
/// numbers when there are any.
fn lines(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = doc
        .epics
        .iter()
        .map(|e| {
            let elsewhere = if e.more > 0 {
                format!(", {} elsewhere", e.more)
            } else {
                String::new()
            };
            format!(
                "#{} {} ({}/{}{}) {}",
                e.number, e.title, e.completed, e.total, elsewhere, e.url
            )
        })
        .collect();
    if !doc.unlinked.is_empty() {
        let unlinked: Vec<String> = doc.unlinked.iter().map(|n| n.to_string()).collect();
        out.push(format!("unlinked: {}", unlinked.join(", ")));
    }
    out
}

/// `tehas epics [--json]`: the open epics on stdout, from the host's gh.
pub fn command(given: &[String]) -> u8 {
    let json = match words(given) {
        Ok(j) => j,
        Err(rc) => return rc,
    };
    let repo = env::var("TEHAS_REPO").unwrap_or_default();
    if repo.is_empty() {
        eprintln!("tehas epics: TEHAS_REPO is not set");
        return 78;
    }
    let Some((owner, name)) = repo.split_once('/') else {
        eprintln!("tehas epics: {repo} is not owner/name");
        return 64;
    };
    let doc = match document(&repo, |c| gh(owner, name, c), &time::iso(time::now())) {
        Ok(doc) => doc,
        Err(why) => {
            eprintln!("tehas epics: {why}");
            return 1;
        }
    };
    if json {
        match serde_json::to_string(&doc) {
            Ok(body) => tehas_core::outln!("{body}"),
            Err(e) => {
                eprintln!("tehas epics: the document does not print: {e}");
                return 1;
            }
        }
    } else {
        for line in lines(&doc) {
            tehas_core::outln!("{line}");
        }
    }
    0
}

fn gh(owner: &str, name: &str, cursor: Option<&str>) -> Result<String, String> {
    let mut args = vec![
        "api".to_string(),
        "graphql".to_string(),
        "-f".to_string(),
        format!("query={QUERY}"),
        "-f".to_string(),
        format!("owner={owner}"),
        "-f".to_string(),
        format!("name={name}"),
    ];
    if let Some(c) = cursor {
        args.extend(["-f".to_string(), format!("cursor={c}")]);
    }
    let out = call::run("gh", &args, call::GH_BOUND);
    if !out.ok() {
        return Err("GitHub did not answer".into());
    }
    Ok(out.out)
}

/// The issue nodes of every page `ask` answers, given the cursor of the next.
fn read(mut ask: impl FnMut(Option<&str>) -> Result<String, String>) -> Result<Vec<Node>, String> {
    let mut nodes = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..PAGES {
        let page: Answer = serde_json::from_str(&ask(cursor.as_deref())?)
            .map_err(|_| "the answer is no JSON".to_string())?;
        if page.errors {
            return Err("the answer carries errors".into());
        }
        let issues = page
            .data
            .and_then(|d| d.repository.and_then(|r| r.issues))
            .ok_or("the answer holds no list of issues")?;
        let list = issues.nodes.ok_or("the answer holds no list of issues")?;
        nodes.extend(list);
        let next = issues
            .page_info
            .filter(|p| p.has_next_page)
            .and_then(|p| p.end_cursor);
        match next {
            Some(c) => cursor = Some(c),
            None => break,
        }
    }
    Ok(nodes)
}

/// The file: the nodes with sub-issues, newest first.
fn epics(repo: &str, nodes: &[Node], now: &str) -> Document {
    let mut list: Vec<Epic> = nodes
        .iter()
        .filter_map(|n| {
            let number = n.number?;
            let summary = n.summary.as_ref()?;
            let total = summary.total.unwrap_or(0);
            if total == 0 {
                return None;
            }
            let subs: Vec<SubIssue> = n
                .sub_issues
                .as_ref()
                .and_then(|s| s.nodes.as_ref())
                .into_iter()
                .flatten()
                .filter(|s| {
                    s.repository
                        .as_ref()
                        .and_then(|r| r.name_with_owner.as_deref())
                        == Some(repo)
                })
                .filter_map(|s| {
                    let state = match s.state.as_deref() {
                        Some("OPEN") => "open",
                        Some("CLOSED") => "closed",
                        _ => return None,
                    };
                    Some(SubIssue {
                        number: s.number?,
                        title: cut(&s.title),
                        url: cut(&s.url),
                        state,
                    })
                })
                .collect();
            Some(Epic {
                completed: summary.completed.unwrap_or(0).min(total),
                more: total.saturating_sub(subs.len() as u64),
                number,
                sub_issues: subs,
                title: cut(&n.title),
                total,
                url: cut(&n.url),
            })
        })
        .collect();
    list.sort_by_key(|e| std::cmp::Reverse(e.number));
    let mut unlinked: Vec<u64> = nodes
        .iter()
        .filter(|n| n.total() == 0 && n.labelled(EPIC_LABEL))
        .filter_map(|n| n.number)
        .collect();
    unlinked.sort_unstable_by(|a, b| b.cmp(a));
    Document {
        epics: list,
        generated_at: now.to_string(),
        repo: repo.to_string(),
        unlinked,
    }
}

/// The label that says an issue is an epic, for people.
const EPIC_LABEL: &str = "epic";

/// Writes the file whole: a side file renamed into place. The edge serves no
/// *.new, so a half-written file is never public.
fn put(out: &Path, body: &str) -> std::io::Result<()> {
    tehas_core::file::write_atomic(out, body.as_bytes(), 0o644, &Temp::Pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const REPO: &str = "acme/widget";

    /// One node, as the query would answer it.
    fn node(raw: &str) -> Node {
        serde_json::from_str(raw).unwrap()
    }

    fn sub(n: u64, state: &str) -> String {
        format!(
            r#"{{"number":{n},"title":"Sub {n}","url":"https://github.com/{REPO}/issues/{n}","state":"{state}","repository":{{"nameWithOwner":"{REPO}"}}}}"#
        )
    }

    fn issue_raw(n: u64, total: u64, completed: u64, subs: Vec<String>) -> String {
        format!(
            r#"{{"number":{n},"title":"Issue {n}","url":"https://github.com/{REPO}/issues/{n}","subIssuesSummary":{{"total":{total},"completed":{completed}}},"subIssues":{{"nodes":[{}]}}}}"#,
            subs.join(",")
        )
    }

    fn issue(n: u64, total: u64, completed: u64, subs: Vec<String>) -> Node {
        node(&issue_raw(n, total, completed, subs))
    }

    /// An issue of no sub-issues, labelled epic by a person.
    fn labelled_raw(n: u64) -> String {
        format!(
            r#"{{"number":{n},"title":"Issue {n}","url":"https://github.com/{REPO}/issues/{n}","labels":{{"nodes":[{{"name":"{EPIC_LABEL}"}}]}},"subIssuesSummary":{{"total":0,"completed":0}},"subIssues":{{"nodes":[]}}}}"#
        )
    }

    fn page(nodes: Vec<String>, next: Option<&str>) -> String {
        let cursor = match next {
            Some(c) => format!(r#""{c}""#),
            None => "null".to_string(),
        };
        format!(
            r#"{{"data":{{"repository":{{"issues":{{"pageInfo":{{"hasNextPage":{},"endCursor":{cursor}}},"nodes":[{}]}}}}}}}}"#,
            next.is_some(),
            nodes.join(",")
        )
    }

    #[test]
    fn an_issue_with_sub_issues_is_an_epic_and_one_without_is_not() {
        let nodes = [
            issue(10, 2, 1, vec![sub(11, "CLOSED"), sub(12, "OPEN")]),
            issue(13, 0, 0, vec![]),
        ];
        let f = epics(REPO, &nodes, "2026-10-29T10:00:00Z");
        assert_eq!(f.generated_at, "2026-10-29T10:00:00Z");
        assert_eq!(f.repo, REPO);
        assert_eq!(f.epics.len(), 1);
        assert_eq!(f.epics[0].number, 10);
        assert_eq!(f.epics[0].total, 2);
        assert_eq!(f.epics[0].completed, 1);
        assert_eq!(f.epics[0].more, 0);
        assert_eq!(
            f.epics[0].sub_issues,
            vec![
                SubIssue {
                    number: 11,
                    state: "closed",
                    title: "Sub 11".into(),
                    url: "https://github.com/acme/widget/issues/11".into(),
                },
                SubIssue {
                    number: 12,
                    state: "open",
                    title: "Sub 12".into(),
                    url: "https://github.com/acme/widget/issues/12".into(),
                },
            ]
        );
    }

    #[test]
    fn an_issue_labelled_epic_with_no_sub_issues_is_unlinked() {
        let labelled_two = |n: u64| {
            node(&format!(
                r#"{{"number":{n},"title":"Issue {n}","url":"u{n}","labels":{{"nodes":[{{"name":"bug"}},{{"name":"{EPIC_LABEL}"}}]}},"subIssuesSummary":{{"total":0,"completed":0}},"subIssues":{{"nodes":[]}}}}"#
            ))
        };
        let nodes = [
            node(&format!(
                r#"{{"number":10,"title":"Issue 10","url":"u10","labels":{{"nodes":[{{"name":"bug"}},{{"name":"{EPIC_LABEL}"}}]}},"subIssuesSummary":{{"total":1,"completed":0}},"subIssues":{{"nodes":[{}]}}}}"#,
                sub(11, "OPEN")
            )),
            labelled_two(13),
            issue(14, 0, 0, vec![]),
            node(
                r#"{"number":4,"title":"Issue 4","url":"u4","labels":{"nodes":[{"name":"bug"},{"name":"epic"}]}}"#,
            ),
        ];
        let f = epics(REPO, &nodes, "t");
        assert_eq!(f.unlinked, [13, 4]);
        let listed: Vec<u64> = f.epics.iter().map(|e| e.number).collect();
        assert_eq!(listed, [10], "the label puts no issue on the panel");
        assert!(epics(REPO, &[], "t").unlinked.is_empty());
    }

    #[test]
    fn epics_are_newest_first_and_sub_issues_keep_their_order() {
        let nodes = [
            issue(5, 2, 0, vec![sub(9, "OPEN"), sub(7, "OPEN")]),
            issue(8, 1, 0, vec![sub(6, "OPEN")]),
        ];
        let f = epics(REPO, &nodes, "t");
        let numbers: Vec<u64> = f.epics.iter().map(|e| e.number).collect();
        assert_eq!(numbers, [8, 5]);
        assert_eq!(f.epics[1].sub_issues[0].number, 9);
    }

    #[test]
    fn a_sub_issue_of_another_repository_is_counted_and_not_named() {
        let other = r#"{"number":3,"title":"Sub 3","url":"https://github.com/acme/widget/issues/3","state":"OPEN","repository":{"nameWithOwner":"acme/secret"}}"#;
        let f = epics(
            REPO,
            &[issue(10, 3, 0, vec![sub(11, "OPEN"), other.to_string()])],
            "t",
        );
        assert_eq!(f.epics[0].sub_issues.len(), 1);
        assert_eq!(f.epics[0].more, 2);
        assert!(!serde_json::to_string(&f).unwrap().contains("secret"));
    }

    #[test]
    fn odd_nodes_are_left_out() {
        let nodes = [
            node(r#"{"title": "no number", "subIssuesSummary": {"total": 1}}"#),
            node(r#"{"number": 4, "title": "no summary"}"#),
            issue(
                10,
                1,
                5,
                vec![
                    r#"{"number":1,"state":"MERGED","repository":{"nameWithOwner":"acme/widget"}}"#
                        .to_string(),
                ],
            ),
        ];
        let f = epics(REPO, &nodes, "t");
        assert_eq!(f.epics.len(), 1);
        assert_eq!(f.epics[0].completed, 1, "completed is never over total");
        assert!(f.epics[0].sub_issues.is_empty());
    }

    // The file is tehas's own output: its bytes are pinned, so a move of the
    // read behind it changes none.
    #[test]
    fn the_file_keeps_its_bytes() {
        let other = r#"{"number":3,"title":"Sub 3","url":"https://github.com/acme/widget/issues/3","state":"CLOSED","repository":{"nameWithOwner":"acme/secret"}}"#;
        let nodes = [
            issue(
                10,
                3,
                2,
                vec![sub(11, "CLOSED"), sub(12, "OPEN"), other.to_string()],
            ),
            node(&labelled_raw(13)),
            issue(14, 1, 0, vec![sub(15, "OPEN")]),
        ];
        assert_eq!(
            format!(
                "{}\n",
                serde_json::to_string(&epics(REPO, &nodes, "2026-10-29T10:00:00Z")).unwrap()
            ),
            include_str!("../tests/fixtures/epics/epics.json")
        );
    }

    fn w(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn it_takes_json_alone() {
        assert_eq!(words(&[]), Ok(false));
        assert_eq!(words(&w(&[crate::commands::JSON_FLAG])), Ok(true));
        for bad in [
            &["--soon"][..],
            &[crate::commands::JSON_FLAG, crate::commands::JSON_FLAG],
            &[""],
            &["now"],
        ] {
            assert_eq!(words(&w(bad)), Err(64), "{bad:?}");
        }
    }

    #[test]
    fn the_document_is_the_read_and_the_builder_together() {
        let raws = vec![
            issue_raw(10, 1, 0, vec![sub(11, "OPEN")]),
            issue_raw(4, 0, 0, vec![]),
        ];
        let ask = |_c: Option<&str>| Ok::<String, String>(page(raws.clone(), None));
        let nodes: Vec<Node> = raws.iter().map(|r| node(r)).collect();
        assert_eq!(document(REPO, ask, "t").unwrap(), epics(REPO, &nodes, "t"));
    }

    // The object tehas epics --json prints is the sample beside the schema.
    // The page is the one the glue test stubs (tests/epics.rs): the sample is
    // written from it, its own urls, so the committed sample names no host.
    #[test]
    fn the_command_document_is_the_sample() {
        let u_sub = |n: u64, state: &str| {
            format!(
                r#"{{"number":{n},"title":"Sub {n}","url":"u{n}","state":"{state}","repository":{{"nameWithOwner":"{REPO}"}}}}"#
            )
        };
        let u_issue = |n: u64, total: u64, completed: u64, subs: Vec<String>| {
            format!(
                r#"{{"number":{n},"title":"Issue {n}","url":"u{n}","subIssuesSummary":{{"total":{total},"completed":{completed}}},"subIssues":{{"nodes":[{}]}}}}"#,
                subs.join(",")
            )
        };
        let unlinked = format!(
            r#"{{"number":13,"title":"Issue 13","url":"u13","labels":{{"nodes":[{{"name":"{EPIC_LABEL}"}}]}},"subIssuesSummary":{{"total":0,"completed":0}},"subIssues":{{"nodes":[]}}}}"#
        );
        let raws = vec![
            u_issue(20, 3, 2, vec![u_sub(21, "CLOSED"), u_sub(22, "OPEN")]),
            unlinked,
            u_issue(9, 1, 0, vec![u_sub(10, "OPEN")]),
        ];
        let ask = |_c: Option<&str>| Ok::<String, String>(page(raws.clone(), None));
        let doc = document(REPO, ask, "2026-11-05T09:00:00Z").unwrap();
        let sample: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../api/epics.sample.json"
        )))
        .unwrap();
        assert_eq!(
            serde_json::to_string(&doc).unwrap(),
            serde_json::to_string(&sample).unwrap()
        );
    }

    #[test]
    fn the_text_mode_prints_one_line_per_epic_then_the_unlinked() {
        let doc = Document {
            epics: vec![
                Epic {
                    completed: 2,
                    more: 1,
                    number: 20,
                    sub_issues: vec![],
                    title: "Issue 20".into(),
                    total: 3,
                    url: "u20".into(),
                },
                Epic {
                    completed: 1,
                    more: 0,
                    number: 9,
                    sub_issues: vec![],
                    title: "Issue 9".into(),
                    total: 1,
                    url: "u9".into(),
                },
            ],
            generated_at: "t".into(),
            repo: REPO.into(),
            unlinked: vec![13, 4],
        };
        assert_eq!(
            lines(&doc),
            [
                "#20 Issue 20 (2/3, 1 elsewhere) u20",
                "#9 Issue 9 (1/1) u9",
                "unlinked: 13, 4"
            ]
        );
        let none = Document {
            epics: vec![],
            generated_at: "t".into(),
            repo: REPO.into(),
            unlinked: vec![],
        };
        assert_eq!(lines(&none), Vec::<String>::new());
    }

    // The read's leniency: a number written as a string is read.
    #[test]
    fn a_number_written_as_a_string_is_read() {
        let n = node(
            r#"{"number":"10","title":"Issue 10","url":"u10","subIssuesSummary":{"total":"2","completed":"1"},"subIssues":{"nodes":[{"number":"11","title":"Sub 11","url":"u11","state":"OPEN","repository":{"nameWithOwner":"acme/widget"}}]}}"#,
        );
        let f = epics(REPO, &[n], "t");
        assert_eq!(f.epics[0].number, 10);
        assert_eq!(f.epics[0].total, 2);
        assert_eq!(f.epics[0].completed, 1);
        assert_eq!(f.epics[0].sub_issues[0].number, 11);
    }

    // And leniency ends there: a field of a wrong type is a bad answer and
    // refuses the page, never an invented default. Absent and null fields
    // read as no value, as GitHub's GraphQL says absent with null.
    #[test]
    fn a_malformed_field_refuses_the_answer() {
        let answer = |node_raw: &str| {
            format!(
                r#"{{"data":{{"repository":{{"issues":{{"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{}]}}}}}}}}"#,
                node_raw
            )
        };
        for bad in [
            r#"{"number":10,"subIssuesSummary":{"total":true}}"#,
            r#"{"number":"ten","subIssuesSummary":{"total":1}}"#,
            r#"{"number":10,"title":7,"subIssuesSummary":{"total":1}}"#,
            r#"{"number":10,"subIssuesSummary":{"total":1.5}}"#,
            r#"{"number":-5,"subIssuesSummary":{"total":1}}"#,
        ] {
            let whole = answer(bad);
            assert!(
                read(|_| Ok(whole.clone())).is_err(),
                "{bad} must refuse the answer"
            );
        }
    }

    #[test]
    fn a_list_that_is_not_a_list_is_no_whole_answer() {
        assert!(
            read(|_| Ok(r#"{"data":{"repository":{"issues":{"nodes":"all"}}}}"#.to_string()))
                .is_err()
        );
        // null is GitHub's absent: no nodes is no list, which is no whole answer.
        assert!(
            read(|_| Ok(r#"{"data":{"repository":{"issues":{"nodes":null}}}}"#.to_string()))
                .is_err()
        );
    }

    #[test]
    fn every_page_is_read_with_the_cursor_of_the_one_before() {
        let mut asked = Vec::new();
        let nodes = read(|c| {
            asked.push(c.map(str::to_string));
            Ok(match c {
                None => page(vec![issue_raw(2, 0, 0, vec![])], Some("A")),
                _ => page(vec![issue_raw(1, 0, 0, vec![])], None),
            })
        })
        .unwrap();
        assert_eq!(asked, [None, Some("A".to_string())]);
        assert_eq!(nodes.len(), 2);
    }

    #[test]
    fn the_pages_stop_at_the_bound() {
        let mut n = 0;
        read(|_| {
            n += 1;
            Ok(page(vec![], Some("again")))
        })
        .unwrap();
        assert_eq!(n, PAGES);
    }

    #[test]
    fn no_whole_answer_is_an_error() {
        for answer in [
            "",
            "{}",
            r#"{"errors":[{"message":"x"}],"data":null}"#,
            r#"{"data":{"repository":null}}"#,
        ] {
            assert!(read(|_| Ok(answer.to_string())).is_err(), "{answer}");
        }
        assert!(read(|_| Err("down".into())).is_err());
        let mut n = 0;
        let r = read(|_| {
            n += 1;
            if n == 1 {
                Ok(page(vec![], Some("A")))
            } else {
                Err("down".into())
            }
        });
        assert!(r.is_err(), "a later page that fails fails the read");
    }

    #[test]
    fn the_file_is_put_whole() {
        let dir = tehas_core::testdir::TestDir::new("epics");
        let out = dir.join("epics.json");
        put(&out, "{}\n").unwrap();
        assert_eq!(fs::read_to_string(&out).unwrap(), "{}\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
}
