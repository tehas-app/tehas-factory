//! What `pr` writes: a change, its text, a comment and its merge. Each line
//! makes one write at most, and makes it once.

use tehas_ports::{
    Account, AccountKind, Body, Branch, ChangeDigest, ChangeFilter, ChangeNo, ChangeState,
    ChangeStates, CommitId, MergeHow, NewChange, Outcome, Refusal, Sent, ALL_MAX,
};

use super::change::{number, one};
use super::issue_writes::address;
use super::line::{Asks, Flag, Given, Job, Line, Stop};
use crate::calls;
use crate::exit::End;
use crate::native::same;
use crate::words::{one_line, unseen};

/// The words a merge begins with.
pub(super) const MERGE: &[&str] = &["pr", "merge"];

/// The name of the end of a merge that the code host refuses.
const UNMERGEABLE: &str = concat!("refused not-", "mer", "geable");

pub(super) const LINES: &[Line] = &[
    Line {
        id: "pr-create",
        words: &["pr", "create"],
        about: false,
        flags: &[
            Flag::must("--title"),
            Flag::with("--head"),
            Flag::with("--base"),
            Flag::with("--body-file"),
            Flag::with("--body"),
            Flag::bare("--draft"),
        ],
        read: Some(create),
    },
    Line {
        id: "pr-edit",
        words: &["pr", "edit"],
        about: true,
        flags: &[
            Flag::with("--body-file"),
            Flag::with("--add-label"),
            Flag::with("--remove-label"),
        ],
        read: Some(edit),
    },
    Line {
        id: "pr-ready",
        words: &["pr", "ready"],
        about: true,
        flags: &[Flag::bare("--undo")],
        read: Some(ready),
    },
    Line {
        id: "pr-merge",
        words: MERGE,
        about: true,
        flags: &[
            Flag::bare("--squash"),
            Flag::bare("--merge"),
            Flag::bare("--rebase"),
            Flag::bare("--delete-branch"),
            Flag::with("--subject"),
            Flag::must("--match-head-commit"),
        ],
        read: Some(merge),
    },
    Line {
        id: "pr-comment",
        words: &["pr", "comment"],
        about: true,
        flags: &[Flag::must("--body-file")],
        read: Some(comment),
    },
];

/// Opens a change from a branch of this project. `--head BASE...HEAD` names
/// both branches, as pi-rukas writes it; no branch's name has two dots.
fn create(given: &Given<'_>) -> Option<Job> {
    let title = given.value("--title")?.to_string();
    let (head, base) = match (given.value("--head"), given.value("--base")) {
        (Some(both), base) => match both.split_once("...") {
            Some((into, from)) if base.is_none() => (Some(from), Some(into)),
            Some(_) => return None,
            None => (Some(both), base),
        },
        (None, base) => (None, base),
    };
    let named = |name: Option<&str>| name.map(Branch::new).transpose().ok();
    let (head, base) = (named(head)?, named(base)?);
    let text = |flag| given.value(flag).map(str::to_string);
    let (path, body) = match (text("--body-file"), text("--body")) {
        (Some(path), None) => (Some(path), String::new()),
        (None, Some(body)) => (None, body),
        _ => return None,
    };
    let draft = given.value("--draft").is_some();
    Some(Box::new(move |asks| {
        if title.is_empty() {
            return Err(Stop::Cannot("usage", "title can't be blank".to_string()));
        }
        let body = match &path {
            Some(path) => asks.body(path)?,
            None => body,
        };
        let head = head.map_or_else(|| asks.branch(), Ok)?;
        let base = match base {
            Some(base) => base,
            None => asks.ask(calls::facts())?.default_branch,
        };
        let (from, into) = (one_line(head.as_str()), one_line(base.as_str()));
        if head == base {
            let why = format!("head branch \"{from}\" is the same as base branch \"{into}\", cannot create a pull request");
            return Err(Stop::Cannot("usage", why));
        }
        if let Some(there) = opened(&head, &base, asks)? {
            let at = one_line(there.link.as_str());
            let why = format!(
                "a pull request for branch \"{from}\" into branch \"{into}\" already exists: {at}"
            );
            return Err(Stop::Cannot("refused exists", why));
        }
        let new = NewChange {
            head,
            base,
            title,
            body: Body::Text(body),
            draft,
            closes: Vec::new(),
        };
        match asks.ask(calls::open_change(&new)) {
            Ok(posted) => Ok(address(posted.link.as_str())),
            // The site does not say which input it is; mostly it is the branch.
            Err(Stop::Ended(_, end)) if invalid(&end) => Err(Stop::Cannot(
                "refused invalid",
                format!("did not open a pull request: the branch \"{from}\" may not be on the code host, or have no commit that \"{into}\" lacks: push it, then ask again. Else the title or the text is not valid, for example for a tehas marker in it"),
            )),
            Err(stop) => Err(stop),
        }
    }))
}

/// The open change from `head` into `base`, which gh looks for too before it
/// opens one.
fn opened(
    head: &Branch,
    base: &Branch,
    asks: &mut Asks<'_, '_>,
) -> Result<Option<ChangeDigest>, Stop> {
    let filter = ChangeFilter {
        states: ChangeStates::Open,
        head: Some(head.clone()),
        ..ChangeFilter::default()
    };
    let found = asks.ask(calls::changes(&filter, ALL_MAX))?;
    let mut found = found.into_items().into_iter();
    Ok(found.find(|c| !c.from_fork && c.head == *head && c.base == *base))
}

/// One change a line, as the subset has it.
fn edit(given: &Given<'_>) -> Option<Job> {
    let no = number(given)?;
    let labels = ["--add-label", "--remove-label"].map(|flag| given.value(flag).is_some());
    match (given.value("--body-file"), labels) {
        (Some(path), [false, false]) => {
            let path = path.to_string();
            Some(Box::new(move |asks| {
                let body = asks.body(&path)?;
                let link = asks.ask(calls::edit_change(no, &body))?;
                Ok(address(link.as_str()))
            }))
        }
        (None, [true, false] | [false, true]) => {
            let why = "no container's supervisor lets a pull request's labels be changed yet";
            Some(Box::new(move |_| Err(Stop::Unsupported(why))))
        }
        _ => None,
    }
}

fn comment(given: &Given<'_>) -> Option<Job> {
    let no = number(given)?;
    let path = given.value("--body-file")?.to_string();
    Some(Box::new(move |asks| {
        let body = asks.body(&path)?;
        let posted = asks.ask(calls::comment_change(no, &body))?;
        Ok(address(posted.link.as_str()))
    }))
}

/// Refused until an adapter serves `set-draft`; then only this refusal goes.
fn ready(given: &Given<'_>) -> Option<Job> {
    number(given)?;
    let why = "the code host's adapter makes no pull request a draft or ready for review yet";
    Some(Box::new(move |_| Err(Stop::Unsupported(why))))
}

/// A merge as the line asks for it.
struct Merge {
    no: ChangeNo,
    pin: CommitId,
    how: MergeHow,
    subject: Option<String>,
    drop_head: bool,
}

/// The pin has to be a whole commit id: the port compares, it does not
/// complete.
fn merge(given: &Given<'_>) -> Option<Job> {
    let ways = [
        ("--squash", MergeHow::Squash),
        ("--merge", MergeHow::Merge),
        ("--rebase", MergeHow::Rebase),
    ];
    let mut ways = ways.iter().filter(|(flag, _)| given.value(flag).is_some());
    let (Some((_, how)), None) = (ways.next(), ways.next()) else {
        return None;
    };
    let pin = given.value("--match-head-commit")?.to_ascii_lowercase();
    if pin.len() != 40 && pin.len() != 64 {
        return None;
    }
    let ask = Merge {
        no: number(given)?,
        pin: CommitId::new(&pin).ok()?,
        how: *how,
        subject: given.value("--subject").map(str::to_string),
        drop_head: given.value("--delete-branch").is_some(),
    };
    Some(Box::new(move |asks| merged(&ask, asks)))
}

/// Merges into the base the change has as it is read, and only at the pin.
/// The merge is sent once. gh prints nothing of it where no terminal is.
fn merged(ask: &Merge, asks: &mut Asks<'_, '_>) -> Result<String, Stop> {
    let change = one(ask.no, false, asks)?;
    if change.head_commit != ask.pin {
        return Err(Stop::Cannot(
            "conflict head-moved",
            format!(
                "did not merge #{}: its head does not match --match-head-commit, so nothing was merged",
                ask.no.get()
            ),
        ));
    }
    if matches!(change.state, ChangeState::Merged { .. }) {
        asks.notes.push(format!(
            "#{} was already merged at this head; nothing was merged or deleted",
            ask.no.get()
        ));
        return Ok(String::new());
    }
    subject(ask, &change, asks)?;
    // gh merges a change of a fork too and leaves its branch, which the port
    // would refuse to drop with nothing merged.
    let drop_head = ask.drop_head && !change.from_fork;
    let made = calls::merge_as(
        ask.no,
        &ask.pin,
        &change.base,
        ask.how,
        ask.subject.as_deref(),
        drop_head,
    );
    let left = match asks.ask(made) {
        Ok(left) => left,
        Err(Stop::Ended(call, end)) if lost(&end) => {
            if !landed(ask, &change.base, asks) {
                return Err(Stop::Ended(call, end));
            }
            asks.notes.push(format!(
                "the merge's answer was lost; a read after it says #{} is merged at this head into {}. Its branch may still stand",
                ask.no.get(),
                one_line(change.base.as_str())
            ));
            return Ok(String::new());
        }
        Err(stop) if stop.forbidden() && !factorys(&change) => {
            let why = format!(
                "did not merge #{}: the factory's own account did not open it, and a cycle merges no other. A person merges it",
                ask.no.get()
            );
            return Err(Stop::Cannot("forbidden", why));
        }
        Err(Stop::Ended(_, end)) if unmergeable(&end) => {
            // The port has one word for all of the site's reasons.
            let no = ask.no.get();
            let why = format!(
                "did not merge #{no}: the code host refuses it. `gh pr view {no} --json mergeStateStatus,isDraft` says more"
            );
            return Err(Stop::Cannot(UNMERGEABLE, why));
        }
        Err(stop) => return Err(stop),
    };
    if let Some(branch) = left {
        asks.notes.push(format!(
            "merged; its branch {} was not deleted, or may still stand",
            one_line(branch.as_str())
        ));
    } else if ask.drop_head && change.from_fork {
        asks.notes
            .push("merged; its branch is in another project and was not deleted".to_string());
    }
    Ok(String::new())
}

/// Whether `ask` may set its subject. A subject may close issues and stands
/// in the history for good, and pi-rukas takes it from the change's title,
/// which its author wrote. So none is set on a change of anybody but the
/// factory and the asker, whatever it says.
fn subject(ask: &Merge, change: &ChangeDigest, asks: &mut Asks<'_, '_>) -> Result<(), Stop> {
    let Some(subject) = &ask.subject else {
        return Ok(());
    };
    let refused = |why: &str| Stop::Cannot("refused", format!("{why}; nothing was merged"));
    if subject.trim().is_empty() || subject.contains(unseen) {
        return Err(refused(
            "the subject is empty, or has a line's end or an invisible character in it",
        ));
    }
    if own(change.author.as_ref(), asks)? {
        return Ok(());
    }
    Err(refused(
        "--subject is not taken for a pull request that another account opened, for it may be that account's title",
    ))
}

/// Whether the factory's own account opened `change`, as the host asks it
/// before a cycle's merge.
fn factorys(change: &ChangeDigest) -> bool {
    let author = change.author.as_ref();
    author.is_some_and(|by| by.kind == AccountKind::Ours)
}

fn own(author: Option<&Account>, asks: &mut Asks<'_, '_>) -> Result<bool, Stop> {
    match author {
        None => Ok(false),
        Some(by) if by.kind == AccountKind::Ours => Ok(true),
        Some(by) => Ok(same(by, &asks.ask(calls::me())?)),
    }
}

/// Whether `end` says that an input is not valid.
fn invalid(end: &End) -> bool {
    let invalid = Outcome::Refused(Refusal::Invalid);
    matches!(end, End::Outcome { outcome, .. } if *outcome == invalid)
}

/// Whether `end` says that the code host refuses the merge.
fn unmergeable(end: &End) -> bool {
    let refused = Outcome::Refused(Refusal::NotMergeable);
    matches!(end, End::Outcome { outcome, .. } if *outcome == refused)
}

/// Whether the write may have been made, for all `end` says.
fn lost(end: &End) -> bool {
    matches!(
        end,
        End::NoReply
            | End::Outcome {
                outcome: Outcome::Unread(_)
                    | Outcome::Unavailable {
                        sent: Sent::Maybe,
                        ..
                    },
                ..
            }
    )
}

/// One read after a merge whose answer was lost: whether the change is merged
/// as `ask` asked. Any other answer leaves the merge as not known, an open
/// change too, for the merge may still land.
fn landed(ask: &Merge, base: &Branch, asks: &mut Asks<'_, '_>) -> bool {
    asks.again();
    one(ask.no, false, asks).is_ok_and(|now| {
        matches!(now.state, ChangeState::Merged { .. })
            && now.head_commit == ask.pin
            && now.base == *base
    })
}
