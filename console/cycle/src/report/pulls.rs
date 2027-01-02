//! The pull requests of the bot on a cycle's branch, and which of them speak
//! for the cycle. [`Pulls`] is made once and never changed after.

use super::{
    approval_used, opened_at_or_after, re, refresh_pr_of, said_branch, text, v, Ask, Report,
    CREATED,
};
use crate::facts::Facts;
use crate::runner::names_issue;
use serde_json::Value;

/// What the code host answered of the branch. An address is empty where there
/// is no such pull request.
pub(super) struct Pulls {
    /// The list could not be read.
    pub(super) unread: bool,
    /// The open one of this issue, and whether it is a draft.
    pub(super) open: String,
    pub(super) draft: bool,
    /// The commit at the head of the open one, as the list gave it.
    pub(super) head: String,
    /// The one that ended this cycle's branch, merged or closed: only where
    /// none is open.
    pub(super) merged: String,
    pub(super) closed: String,
    /// The sentence that the branch has a pull request of another issue.
    pub(super) foreign: String,
    /// Each address of the list with the number its digest carried.
    pub(super) numbers: Vec<(String, Option<u64>)>,
}

/// The pull requests on `branch`. The report gets what was asked, and what
/// could not be read.
pub(super) fn read(f: &Facts, branch: &str, ask: &mut dyn Ask, r: &mut Report) -> Pulls {
    // The bot's pull requests on the branch.
    let mut prs: Vec<Value> = vec![];
    let mut unread = false;
    if !branch.is_empty() {
        r.asked.push(format!("prs {branch}"));
        match ask.prs(branch) {
            Some(p) => prs = p,
            None => {
                unread = true;
                r.log.push(format!(
                    "WARN: the pull requests of {} could not be read",
                    said_branch(branch)
                ));
            }
        }
    }
    // An open pull request is the branch's live one whoever opened it: a
    // refresh or a later attempt pushes to it. A merged or closed one speaks
    // for this cycle only if this start opened it, or it is the pull request
    // this refresh was approved for (#1747).
    let refresh_of = approval_used(f)
        .map(refresh_pr_of)
        .and_then(|x| match x {
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) => Some(s),
            _ => None,
        })
        .filter(|n| re(r"^[1-9][0-9]{0,9}$", n))
        .unwrap_or_default();
    let url_of = |p: &Value| v(p.get("url").and_then(Value::as_str).unwrap_or(""));
    // The numbers of the list's pull requests are the ones their digests
    // carried: the port gave each entry its own number, so the report asks
    // the site nothing for a number and a failed call cannot lose one.
    let numbers: Vec<(String, Option<u64>)> = prs
        .iter()
        .map(|p| (url_of(p), p.get("number").and_then(Value::as_u64)))
        .collect();
    let number_is = |p: &Value, n: &str| {
        p.get("number")
            .and_then(Value::as_u64)
            .is_some_and(|no| no.to_string() == n)
    };
    let takes = |p: &Value, st: &str| {
        p.is_object()
            && text(p, "state").to_ascii_uppercase() == st
            && names_issue(p, f.issue)
            && (st == "OPEN" || opened_at_or_after(p, f.started) || number_is(p, &refresh_of))
            && p.get("url")
                .and_then(Value::as_str)
                .is_some_and(|u| re(r"^https://[A-Za-z0-9./_-]+$", u))
    };
    let taken = |st: &'static str| prs.iter().filter(move |p| takes(p, st));
    let open = taken("OPEN").next().map(url_of).unwrap_or_default();
    let draft = !open.is_empty()
        && prs.iter().any(|p| {
            p.get("url").and_then(Value::as_str) == Some(open.as_str())
                && p.get("isDraft").and_then(Value::as_bool) == Some(true)
        });
    let head = prs
        .iter()
        .find(|p| url_of(p) == open)
        .and_then(|p| p["headCommit"].as_str())
        .unwrap_or_default()
        .to_string();
    // An open pull request wins. A merged or closed one speaks only with no
    // open one, and only the newest of them: an older merge or close is not
    // the branch's end.
    let created = |p: &&Value| tehas_core::time::from_iso_jq(&text(p, CREATED));
    // Of two as new, the merged one: the last of the greatest.
    let newest = taken("CLOSED")
        .chain(taken("MERGED"))
        .max_by_key(created)
        .filter(|_| open.is_empty());
    let ended_in = |st: &str| {
        newest
            .filter(|p| text(p, "state").to_ascii_uppercase() == st)
            .map(url_of)
            .unwrap_or_default()
    };
    let merged = ended_in("MERGED");
    let closed = ended_in("CLOSED");
    let mine: Vec<bool> = prs
        .iter()
        .filter(|p| p.is_object())
        .map(|p| names_issue(p, f.issue))
        .collect();
    let foreign = if mine.iter().any(|m| !m) && !mine.iter().any(|m| *m) {
        format!(
            " The branch `{}` has a pull request of the bot that does not name this issue, so it is not taken as this cycle's.",
            said_branch(branch)
        )
    } else {
        String::new()
    };
    Pulls {
        unread,
        open,
        draft,
        head,
        merged,
        closed,
        foreign,
        numbers,
    }
}
