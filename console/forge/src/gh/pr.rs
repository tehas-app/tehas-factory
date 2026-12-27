//! What `pr` reads.

use serde::Serialize;
use serde_json::json;
use tehas_core::time::iso;
use tehas_ports::{
    Branch, ChangeDigest, ChangeFilter, ChangeNo, ChangeState, ChangeStates, CheckStatus,
    Conclusion, Mergeable, NotMergeable, Verdict, ALL_MAX,
};

use super::issue::{comments_json, Author, Login};
use super::line::{Asks, Flag, Given, Job, Line, Object, Stop};
use super::{change, merge};
use crate::calls;
use crate::exit;
use crate::words::{json_line, one_line};

pub(super) const LINES: &[Line] = &[
    Line {
        id: "pr-view",
        words: &["pr", "view"],
        about: true,
        flags: &[Flag::REPO, Flag::must("--json"), Flag::with("--jq")],
        read: Some(view),
    },
    Line {
        id: "pr-view-current",
        words: &["pr", "view"],
        about: false,
        flags: &[Flag::REPO, Flag::must("--json")],
        read: Some(view_current),
    },
    Line {
        id: "pr-list",
        words: &["pr", "list"],
        about: false,
        flags: &[
            Flag::with("--state"),
            Flag::with("--head"),
            Flag::must("--limit"),
            Flag::must("--json"),
        ],
        read: Some(list),
    },
    Line {
        id: "pr-diff",
        words: &["pr", "diff"],
        about: true,
        flags: &[],
        read: Some(diff),
    },
    Line {
        id: "pr-checks",
        words: &["pr", "checks"],
        about: true,
        flags: &[Flag::REPO, Flag::with("--json")],
        read: Some(checks),
    },
];

const VIEW: &[&str] = &[
    "author",
    "baseRefName",
    "body",
    "createdAt",
    "headRefName",
    "headRefOid",
    "isCrossRepository",
    "isDraft",
    "labels",
    "mergeStateStatus",
    "mergeable",
    "number",
    "state",
    "title",
    "updatedAt",
    "url",
];

fn view(given: &Given<'_>) -> Option<Job> {
    let (no, repo) = (change::number(given)?, given.repo()?);
    let only = match (given.value("--json"), given.value("--jq")) {
        (Some("comments"), None) => Some(comments as fn(ChangeNo, &mut Asks<'_, '_>) -> _),
        (Some("reviews"), None) => Some(reviews as _),
        _ => None,
    };
    if let Some(only) = only {
        return Some(Box::new(move |asks| {
            asks.here(repo.as_deref())?;
            only(no, asks)
        }));
    }
    let fields = given.fields(VIEW)?;
    let alone = match given.value("--jq") {
        None => None,
        Some(".state") if fields.contains(&"state") => Some("state"),
        Some(".title") if fields.contains(&"title") => Some("title"),
        Some(_) => return None,
    };
    Some(Box::new(move |asks| {
        asks.here(repo.as_deref())?;
        let bodies = fields.contains(&"body");
        let (c, status) = match fields.contains(&"mergeStateStatus") {
            true => merge::told(no, bodies, asks)?,
            false => (change::one(no, bodies, asks)?, ""),
        };
        Ok(match alone {
            Some("state") => format!("{}\n", change::state(&c.state)),
            Some(_) => format!("{}\n", one_line(&c.title)),
            None => {
                let mut all = cells(&c, &fields, asks)?;
                if !status.is_empty() {
                    all.insert("mergeStateStatus", json!(status));
                }
                json_line(&all)
            }
        })
    }))
}

/// gh takes no `-R` without a number, and pi-rukas asks so: the end is gh's.
fn view_current(given: &Given<'_>) -> Option<Job> {
    let (repo, _) = (given.repo()?, given.fields(&["number"])?);
    Some(Box::new(move |asks| match repo {
        Some(_) => Err(Stop::Cannot(
            "usage",
            "argument required when using the --repo flag".to_string(),
        )),
        None => {
            let no = change::current(asks)?.no.get();
            Ok(json_line(&Object::from([("number", json!(no))])))
        }
    }))
}

fn comments(no: ChangeNo, asks: &mut Asks<'_, '_>) -> Result<String, Stop> {
    let (all, call) = asks.told(calls::conversation(no, ALL_MAX))?;
    comments_json(all.items(), call)
}

#[derive(Serialize)]
struct Reviews {
    reviews: Vec<Review>,
}

/// A review, its members in gh's order. The port has none of gh's `id`,
/// `authorAssociation`, `includesCreatedEdit`, `reactionGroups` and `commit`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Review {
    author: Login,
    body: String,
    submitted_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<&'static str>,
    url: String,
}

/// The port gives what the reviews say in one answer and their texts in
/// another. The two are of one list only where each review of one has its
/// writer and its time in the other: a verdict is never put to another's name.
fn reviews(no: ChangeNo, asks: &mut Asks<'_, '_>) -> Result<String, Stop> {
    let (change, call) = asks.told(calls::change(no, ALL_MAX))?;
    let texts = asks.ask(calls::reviews(no, ALL_MAX))?.into_items();
    let mut said = texts.iter().zip(&change.reviews);
    let same = said.all(|(text, r)| (&text.by, text.at) == (&r.by, r.at));
    if change.digest.no != no || texts.len() != change.reviews.len() || !same {
        return Err(Stop::inconsistent(call));
    }
    let mut reviews = Vec::with_capacity(texts.len());
    for (text, r) in texts.into_iter().zip(&change.reviews) {
        let state = match r.verdict {
            Verdict::Approved => Some("APPROVED"),
            Verdict::ChangesAsked => Some("CHANGES_REQUESTED"),
            Verdict::Commented => Some("COMMENTED"),
            _ => {
                asks.leave_out("the state of a review that the adapter has no word for, such as a dismissed one");
                None
            }
        };
        reviews.push(Review {
            author: Login::of(text.by.as_ref()),
            body: text.body,
            submitted_at: iso(text.at.secs()),
            state,
            url: text.link.as_str().to_string(),
        });
    }
    Ok(json_line(&Reviews { reviews }))
}

const LIST: &[&str] = &[
    "baseRefName",
    "body",
    "headRefName",
    "headRefOid",
    "headRepository",
    "isCrossRepository",
    "labels",
    "number",
    "state",
    "title",
    "url",
];

/// The newest first, as gh has them. gh counts a merged one as closed too.
fn list(given: &Given<'_>) -> Option<Job> {
    let (limit, fields) = (given.limit()?, given.fields(LIST)?);
    let (states, of): (_, fn(&ChangeState) -> bool) = match given.value("--state") {
        None | Some("open") => (ChangeStates::Open, |s| *s == ChangeState::Open),
        Some("merged") => (ChangeStates::Merged, |s| {
            matches!(s, ChangeState::Merged { .. })
        }),
        Some("closed") => (ChangeStates::All, |s| *s != ChangeState::Open),
        Some("all") => (ChangeStates::All, |_| true),
        Some(_) => return None,
    };
    let head = match given.value("--head") {
        None => None,
        Some(name) => Some(Branch::new(name).ok()?),
    };
    let filter = ChangeFilter {
        states,
        head,
        bodies: fields.contains(&"body"),
        ..ChangeFilter::default()
    };
    let limit = usize::try_from(limit.get()).ok()?;
    Some(Box::new(move |asks| {
        let (found, call) = asks.told(calls::changes(&filter, ALL_MAX))?;
        let mut found = found.into_items();
        let other = |c: &ChangeDigest| filter.head.as_ref().is_some_and(|h| *h != c.head);
        if found.iter().any(other) {
            return Err(Stop::inconsistent(call));
        }
        if filter.states == ChangeStates::All {
            found.retain(|c| of(&c.state));
        } else if found.iter().any(|c| !of(&c.state)) {
            return Err(Stop::inconsistent(call));
        }
        found.sort_by_key(|c| (c.created.secs(), c.no.get()));
        found.reverse();
        found.truncate(limit);
        let from = fields.contains(&"headRepository");
        let own = match from && found.iter().any(|c| !c.from_fork) {
            true => Some(asks.ask(calls::facts())?.name.as_str().to_string()),
            false => None,
        };
        let mut rows = Vec::with_capacity(found.len());
        for c in &found {
            let mut row = cells(c, &fields, asks)?;
            match &own {
                Some(whole) if !c.from_fork => {
                    let name = whole.rsplit('/').next();
                    row.insert(
                        "headRepository",
                        json!({ "name": name, "nameWithOwner": whole }),
                    );
                }
                _ if from => asks.leave_out(
                    "headRepository of a pull request from a fork, for the adapter does not name it",
                ),
                _ => (),
            }
            rows.push(row);
        }
        Ok(json_line(&rows))
    }))
}

/// The most of a diff that is read: what the host's side lets through.
const DIFF_MAX: u32 = 64 << 20;

/// Its bytes as they came, which need be no text. As gh does where nobody
/// looks at the output, a diff that could steer a terminal is not printed.
fn diff(given: &Given<'_>) -> Option<Job> {
    let no = change::number(given)?;
    Some(Box::new(move |asks| {
        let most = usize::try_from(DIFF_MAX).unwrap_or(usize::MAX);
        let bytes = asks.stream(calls::diff(no, u64::from(DIFF_MAX)), most)?;
        let c1 = |two: &[u8]| two[0] == 0xc2 && (0x80..0xa0).contains(&two[1]);
        if bytes.contains(&0x1b) || bytes.windows(2).any(c1) {
            return Err(Stop::Cannot(
                "refused",
                "the diff contains terminal escape sequences".to_string(),
            ));
        }
        asks.raw = bytes;
        Ok(String::new())
    }))
}

/// The checks of the pull request's head. As gh's, the status is 1 where one
/// failed and 8 where none did and one has not ended, but with `--json` it is
/// 0: gh prints the rows and leaves them to the reader.
fn checks(given: &Given<'_>) -> Option<Job> {
    let (no, repo) = (change::number(given)?, given.repo()?);
    let fields = match given.value("--json") {
        None => None,
        Some(_) => Some(given.fields(&["bucket", "name", "state"])?),
    };
    Some(Box::new(move |asks| {
        asks.here(repo.as_deref())?;
        let (c, checks) = merge::checks(no, asks)?;
        if checks.runs.is_empty() {
            let branch = one_line(c.head.as_str());
            return Err(Stop::Cannot(
                "not-found",
                format!("no checks reported on the '{branch}' branch"),
            ));
        }
        let mut rows: Vec<_> = checks.runs.iter().map(|r| (r, graded(r.status))).collect();
        if let Some(fields) = fields {
            let rows: Vec<Object> = rows
                .into_iter()
                .map(|(run, (bucket, state))| {
                    let mut row =
                        Object::from([("bucket", json!(bucket)), ("name", json!(run.name))]);
                    match state {
                        Some(state) => drop(row.insert("state", json!(state))),
                        None if fields.contains(&"state") => asks.leave_out(
                            "the state of a check whose conclusion the adapter has no word for",
                        ),
                        None => (),
                    }
                    row.retain(|name, _| fields.contains(name));
                    row
                })
                .collect();
            return Ok(json_line(&rows));
        }
        asks.leave_out("the time, the address and the description of each check");
        rows.sort_by_key(|(run, (bucket, _))| (*bucket != "fail", *bucket != "pending", &run.name));
        let mut out = String::new();
        for (run, (bucket, _)) in &rows {
            let said = if *bucket == "cancel" { "fail" } else { bucket };
            out.push_str(&format!("{}\t{said}\n", one_line(&run.name)));
        }
        let has = |what: &str| rows.iter().any(|(_, (bucket, _))| *bucket == what);
        asks.ends = match (has("fail"), has("pending")) {
            (true, _) => exit::FAILED,
            (false, true) => exit::PENDING,
            (false, false) => exit::OK,
        };
        Ok(out)
    }))
}

/// gh's bucket of a check and its state. A conclusion without a word is
/// pending, as gh has one it does not know, and never a pass.
fn graded(status: CheckStatus) -> (&'static str, Option<&'static str>) {
    match status {
        CheckStatus::Queued => ("pending", Some("QUEUED")),
        CheckStatus::Running => ("pending", Some("IN_PROGRESS")),
        CheckStatus::Done(Conclusion::Passed) => ("pass", Some("SUCCESS")),
        CheckStatus::Done(Conclusion::Failed) => ("fail", Some("FAILURE")),
        CheckStatus::Done(Conclusion::Cancelled) => ("cancel", Some("CANCELLED")),
        CheckStatus::Done(Conclusion::Skipped) => ("skipping", Some("SKIPPED")),
        CheckStatus::Done(_) => ("pending", None),
    }
}

/// The members of a change that a line asks for. What the adapter does not
/// give is left out, and said beside the answer.
fn cells(c: &ChangeDigest, fields: &[&str], asks: &mut Asks<'_, '_>) -> Result<Object, Stop> {
    let mut all = Object::from([
        ("author", json!(Author::of(c.author.as_ref()))),
        ("baseRefName", json!(c.base.as_str())),
        ("createdAt", json!(iso(c.created.secs()))),
        ("headRefName", json!(c.head.as_str())),
        ("headRefOid", json!(c.head_commit.as_str())),
        ("isCrossRepository", json!(c.from_fork)),
        ("isDraft", json!(c.draft)),
        ("mergeable", json!(mergeable(c.merge_state))),
        ("number", json!(c.no.get())),
        ("state", json!(change::state(&c.state))),
        ("title", json!(c.title)),
        ("updatedAt", json!(iso(c.updated.secs()))),
        ("url", json!(c.link.as_str())),
    ]);
    if fields.contains(&"body") {
        let body = c.body.as_ref();
        let body = body.ok_or_else(|| Stop::unread("the pull request came without its text"))?;
        all.insert("body", json!(body));
    }
    if fields.contains(&"labels") {
        // The port gives marks: tehas's own labels by what they mean, and
        // it does not say which it left out for a name no mark can have.
        asks.leave_out("labels, which were not asked for, since the adapter does not give them by name: there may be some");
    }
    all.retain(|name, _| fields.contains(name));
    Ok(all)
}

/// Whether a change conflicts with its base, which is all that gh's word
/// says: the port names a conflict before any other reason.
fn mergeable(state: Mergeable) -> &'static str {
    match state {
        Mergeable::No(NotMergeable::Conflict) => "CONFLICTING",
        Mergeable::Yes
        | Mergeable::No(
            NotMergeable::Behind
            | NotMergeable::Blocked
            | NotMergeable::ChecksFailing
            | NotMergeable::Draft
            | NotMergeable::ReviewWanted,
        ) => "MERGEABLE",
        // A reason this copy does not know may be a conflict.
        Mergeable::Unknown | Mergeable::No(_) => "UNKNOWN",
    }
}
