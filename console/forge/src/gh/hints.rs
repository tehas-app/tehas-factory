//! The next step for a line that this face does not take: what the asker can
//! type in its place, or who does it. Each line named here is one that a row
//! takes, with N, FILE, BRANCH, COMMIT and WORDS for what is the asker's.

const LOG: &str = "The log of a run is not served here: `gh pr checks N` names the checks that failed; run the project's own checks in the workspace";
const ISSUE: &str = "Ask `gh issue view N --json number,title,body,state`";
const ISSUES: &str = "Ask `gh issue list --limit 30 --json number,title,state,url`";
const CHANGE: &str = "Ask `gh pr view N --json number,title,body,state`";
const CHANGES: &str = "Ask `gh pr list --limit 30 --json number,title,state,url`";
const REPO: &str = "Ask `gh repo view --json nameWithOwner,defaultBranchRef,url`";
const RUN: &str = "Ask `gh run view N --json status,conclusion`";
const PERSON: &str =
    "A person does that: say it in a comment, `gh issue comment N --body-file FILE`";

/// The next step after the refused line `said`, by its first words; None where
/// there is none to name.
pub fn next(said: &[&str]) -> Option<&'static str> {
    let has = |flag: &str| said.iter().any(|w| w.split('=').next() == Some(flag));
    let first = said.first().copied().unwrap_or_default();
    let second = said.get(1).copied().unwrap_or_default();
    let next = match (first, second) {
        ("issue", "view") => ISSUE,
        ("issue", "list") => ISSUES,
        ("issue", "create") => {
            "Put the text in a file: `gh issue create --title TITLE --body-file FILE`"
        }
        ("issue", "comment") => "Put the text in a file: `gh issue comment N --body-file FILE`",
        ("issue", "edit") => "Change one thing a line: `gh issue edit N --body-file FILE`",
        ("pr", "view") => CHANGE,
        ("pr", "list") => CHANGES,
        ("pr", "checks") => "Ask `gh pr checks N`, and again after a pause",
        ("pr", "create") => "Give a title and a text: `gh pr create --title TITLE --body-file FILE`",
        ("pr", "comment") => "Put the text in a file: `gh pr comment N --body-file FILE`",
        ("pr", "edit") => "Change one thing a line: `gh pr edit N --body-file FILE`",
        ("pr", "merge") => "Ask `gh pr view N --json headRefOid`, then name that commit whole: `gh pr merge N --squash --match-head-commit COMMIT`",
        ("pr", "ready") => "Give the plain number, in a cycle: `gh pr ready N` or `gh pr ready N --undo`",
        ("issue", "close" | "reopen" | "delete") | ("pr", "close" | "reopen" | "review") => PERSON,
        ("repo", "view") => REPO,
        ("run", "list") => {
            "Ask `gh run list --branch BRANCH --limit 1 --json status,conclusion,databaseId,url`"
        }
        ("run", "view") if has("--log") || has("--log-failed") => LOG,
        ("run", "view" | "watch") => RUN,
        ("label", "list") => "Ask `gh label list --limit 100 --json name`",
        ("label", _) => "The labels of a cycle are set by a person or its host",
        ("search", _) => {
            "Ask `gh issue list --search WORDS --limit 30 --json number,title,state,url`"
        }
        ("api", path) => return of_path(path),
        _ => return None,
    };
    Some(next)
}

/// The same for a path of the site's own interface.
fn of_path(path: &str) -> Option<&'static str> {
    let path = path.split('?').next().unwrap_or_default();
    let mut parts = path.trim_matches('/').split('/');
    if parts.next() != Some("repos") {
        return None;
    }
    let parts: Vec<&str> = parts.skip(2).collect();
    match parts[..] {
        [] => Some(REPO),
        ["issues"] => Some(ISSUES),
        ["issues", _] => Some(ISSUE),
        ["issues", _, "comments"] => Some("Ask `gh issue view N --json comments`"),
        ["pulls"] => Some(CHANGES),
        ["pulls", _] => Some(CHANGE),
        ["actions", "runs", _, "jobs" | "logs"] | ["actions", "jobs", ..] => Some(LOG),
        ["actions", "runs", _] => Some(RUN),
        _ => None,
    }
}
