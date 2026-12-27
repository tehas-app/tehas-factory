//! `api graphql` with the two questions pi-rukas v1.0.0 asks for the
//! container's own comments on an issue, each matched on its exact text; any
//! other question is refused. An exception that ends when pi-rukas asks the
//! program's own face, `blueprint comments N --mine`
//! (tehas-app/tehas-factory#5666, phase 4): this file goes with it.
//!
//! The second question names comments by their ids alone, and the port has
//! them by their issue. So each id that the first is answered with carries
//! the issue's number, and nothing is kept between the two.

use serde_json::{json, Value};
use tehas_ports::{BlueprintNo, Outcome, ALL_MAX};

use super::issue::written;
use super::line::{digits, project, Flag, Given, Job, Line, Stop};
use crate::calls;
use crate::native::same;
use crate::words::json_line;

/// The ids of an issue's comments, and which are the asker's.
const IDS: &str = "query($owner:String!,$repo:String!,$number:Int!,$before:String){repository(owner:$owner,name:$repo){issue(number:$number){comments(last:100,before:$before){nodes{id viewerDidAuthor} pageInfo{hasPreviousPage startCursor}}}}}";
/// The texts of the comments with these ids.
const TEXTS: &str = "query($ids:[ID!]!){nodes(ids:$ids){... on IssueComment{body}}}";

/// The comments of one answer, the number that [`IDS`] asks for, and the most
/// ids that one question names.
const PAGE: usize = 100;

/// What an id of ours begins with.
const OURS: &str = "tehas-forge";

pub(super) const LINES: &[Line] = &[Line {
    id: "api-graphql",
    words: &["api", "graphql"],
    about: false,
    flags: &[
        Flag::with("--hostname"),
        Flag {
            many: true,
            ..Flag::must("-f")
        },
        Flag::with("-F"),
    ],
    read: Some(asked),
}];

/// The host of `--hostname` is not looked at: the answer is of the
/// container's own project, which the first question has to name.
fn asked(given: &Given<'_>) -> Option<Job> {
    let host = given.value("--hostname");
    if host.is_some_and(|h| h.is_empty() || h.contains(['/', ' '])) {
        return None;
    }
    let fields: Option<Vec<_>> = given.values("-f").map(|f| f.split_once('=')).collect();
    let mut fields = fields?;
    match one(&mut fields, "query")?? {
        IDS => ids(given, fields),
        TEXTS if given.value("-F").is_none() => texts(&fields),
        _ => None,
    }
}

/// Takes the field `name` out of `fields`: its value, or None in it where it
/// is not there. None where it stands twice.
fn one<'a>(fields: &mut Vec<(&'a str, &'a str)>, name: &str) -> Option<Option<&'a str>> {
    let at = |fields: &[(&str, &str)]| fields.iter().position(|(n, _)| *n == name);
    let value = at(fields).map(|n| fields.remove(n).1);
    at(fields).is_none().then_some(value)
}

fn ids<'a>(given: &Given<'a>, mut fields: Vec<(&'a str, &'a str)>) -> Option<Job> {
    let (owner, repo) = (one(&mut fields, "owner")??, one(&mut fields, "repo")??);
    let asked = format!("{owner}/{repo}");
    project(&asked)?;
    let no = BlueprintNo::new(digits(given.value("-F")?.strip_prefix("number=")?)?)?;
    // A cursor of ours is how many older comments there are. One of them that
    // is deleted meanwhile moves the page and fails nothing.
    let before = match one(&mut fields, "before")? {
        None => usize::MAX,
        Some(cursor) => usize::try_from(digits(cursor)?).ok()?,
    };
    if !fields.is_empty() {
        return None;
    }
    Some(Box::new(move |asks| {
        asks.own(&asked)?;
        let me = asks.ask(calls::me())?;
        let all = asks.ask(calls::comments(no, ALL_MAX))?;
        let end = before.min(all.items().len());
        let start = end.saturating_sub(PAGE);
        let nodes = all.items()[start..end].iter().map(|c| {
            let own = c.author.as_ref().is_some_and(|by| same(by, &me));
            let id = format!("{OURS}:{}:{}", no.get(), c.id.as_str());
            json!({"id": id, "viewerDidAuthor": own})
        });
        let nodes: Vec<Value> = nodes.collect();
        let cursor = (start < end).then(|| start.to_string());
        let page = json!({"hasPreviousPage": start > 0, "startCursor": cursor});
        let comments = json!({"nodes": nodes, "pageInfo": page});
        Ok(json_line(&json!({
            "data": {"repository": {"issue": {"comments": comments}}}
        })))
    }))
}

fn texts(fields: &[(&str, &str)]) -> Option<Job> {
    let named = fields.iter().map(|(name, id)| {
        let ours = id.strip_prefix(OURS)?.strip_prefix(':')?;
        let (no, id) = ours.split_once(':')?;
        (*name == "ids[]" && !id.is_empty()).then_some((digits(no)?, id.to_string()))
    });
    let named = named.collect::<Option<Vec<(u64, String)>>>()?;
    let no = named.first()?.0;
    if named.len() > PAGE || named.iter().any(|(n, _)| *n != no) {
        return None;
    }
    let no = BlueprintNo::new(no)?;
    Some(Box::new(move |asks| {
        let (all, call) = asks.told(calls::comments(no, ALL_MAX))?;
        let mut nodes = Vec::new();
        for (_, id) in &named {
            let found = all.items().iter().find(|c| c.id.as_str() == id);
            let found = found.ok_or_else(|| Stop::outcome(call, Outcome::NotFound))?;
            nodes.push(json!({"body": written(found, call)?}));
        }
        Ok(json_line(&json!({"data": {"nodes": nodes}})))
    }))
}
