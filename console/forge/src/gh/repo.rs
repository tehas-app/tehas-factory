//! `repo view`.

use serde_json::json;

use super::line::{Asks, Flag, Given, Job, Line, Object, Stop};
use crate::calls;
use crate::words::{json_line, one_line};

pub(super) const LINES: &[Line] = &[Line {
    id: "repo-view",
    words: &["repo", "view"],
    about: false,
    flags: &[Flag::must("--json"), Flag::with("--jq")],
    read: Some(view),
}];

const OF_FACTS: &[&str] = &["defaultBranchRef", "nameWithOwner"];
const OF_WAYS: &[&str] = &[
    "mergeCommitAllowed",
    "rebaseMergeAllowed",
    "squashMergeAllowed",
];
/// The project's page, as the site gives it: an address made up here would
/// be a guess.
const URL: &str = "url";

fn view(given: &Given<'_>) -> Option<Job> {
    let known = [OF_FACTS, OF_WAYS, &[URL]].concat();
    let fields = given.fields(&known)?;
    match given.value("--jq") {
        None => Some(Box::new(move |asks| json(&fields, asks))),
        Some(".defaultBranchRef.name") if fields.contains(&"defaultBranchRef") => {
            Some(Box::new(|asks| {
                let facts = asks.ask(calls::facts())?;
                Ok(format!("{}\n", one_line(facts.default_branch.as_str())))
            }))
        }
        Some(_) => None,
    }
}

fn json(fields: &[&str], asks: &mut Asks<'_, '_>) -> Result<String, Stop> {
    let mut all = Object::new();
    if fields.iter().any(|f| OF_FACTS.contains(f)) {
        let facts = asks.ask(calls::facts())?;
        let branch = facts.default_branch.as_str();
        all.insert("defaultBranchRef", json!({ "name": branch }));
        all.insert("nameWithOwner", json!(facts.name.as_str()));
    }
    if fields.iter().any(|f| OF_WAYS.contains(f)) {
        let ways = asks.ask(calls::merge_ways())?;
        all.insert("mergeCommitAllowed", json!(ways.merge));
        all.insert("rebaseMergeAllowed", json!(ways.rebase));
        all.insert("squashMergeAllowed", json!(ways.squash));
    }
    if fields.contains(&URL) {
        match asks.ask(calls::project_page())? {
            Some(link) => {
                all.insert(URL, json!(link.as_str()));
            }
            None => asks.left_out = Some("url, for the adapter gives no address of the project"),
        }
    }
    all.retain(|name, _| fields.contains(name));
    Ok(json_line(&all))
}
