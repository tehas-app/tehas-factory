//! The action journal of section 5 of the state store's spec: what a poll
//! meant to write on GitHub or the host, written before the call and settled
//! after it, so a poll that died between two writes can be read afterwards.
//! The dispatcher in Rust is the one caller (#254).
//!
//!   store poll-begin
//!     The poll's row in polls, dated now: what an action names as the poll
//!     that intended it. A second poll in the same second shares the row.
//!   store journal-record --poll <at> --kind <kind> --issue <n> --args <json>
//!                        --before <at>
//!     One action, intended: the whole call in --args (a JSON object), the
//!     read it rests on in --before. {"action":N}.
//!   store journal-record --poll <at> --write <json> --args <json> --before <at>
//!     The same for a `Write` of the ports, with its bodies summed: kept as
//!     the `write` field of --args, its kind the write's word and its issue
//!     the ticket, blueprint or change it names. A write that names no such
//!     number is refused. Nothing is recorded while an open row of the same
//!     project, an intended one too, holds the write: one that sets the same
//!     state otherwise, edits the same item or merges the same change.
//!     {"held":{"action":N,"ended":T}} then names the row whose call ends last
//!     of all that hold it, and when. The look and the record are one step.
//!   store journal-attempt --action N
//!     The step just before the call: intended becomes attempted, and no other
//!     state does.
//!   store journal-settle --action N (--result <result> | --abandoned)
//!                        [--evidence <json>]
//!     After the call: ok or empty is done, read-failed or timed-out is
//!     failed. unknown is a call GitHub may have taken (a timeout, a 5xx):
//!     the row stays open as unknown, with no settled time, until a read
//!     settles it (#1754). --abandoned is the settling poll's word for an
//!     action whose fresh read says it did not happen and need not.
//!   store journal-settle --action N --never-sent
//!     The settling poll's word for a row that was never attempted: abandoned,
//!     from intended alone, in one step. Whoever wrote it, still alive, is then
//!     refused the attempt and sends nothing.
//!   store journal-settle --action N --for-person
//!     The settling poll's word for an open action no read can settle: it
//!     stays open, and a person may settle it.
//!   store journal-settle --action N (--made | --not-made)
//!     What a person says of such an action (src/by_hand.rs); the next poll
//!     settles it by that. It answers a plain line, and refuses whatever the
//!     program can still settle.
//!   store journal-open
//!     The actions intended, attempted or unknown, oldest first. A row
//!     whose stored args do not read as a JSON object carries
//!     `"args_unreadable": true` and no `args`, so a reader cannot take the
//!     absent arguments for empty ones. `evidence` is what the sender said
//!     of a lost call, when it ended among it. `"again": true` where the same
//!     write was attempted after the row, or is open beside it: a read that
//!     finds it may see either.

use crate::verbs::{self, j, line, list, obj, refuse, Args, Fail, Kind, Q};
use rusqlite::{params, OptionalExtension};
use serde_json::Value;
use std::path::Path;
use tehas_core::journal::settle::ended_of;
use tehas_core::journal::{issue_of, waits_for, ISSUE_MAX};
use tehas_ports::{Write, WriteKind};

/// The kinds of section 5's table, and the three a planning session's end
/// writes: an issue's body, a sub-issue link and a close. The refreshing mark
/// on and off a pull request is `change-mark` and `change-unmark`;
/// `refresh-begin` and `refresh-end` are its 1.x words, still read in the
/// rows written before the update. Then the words of the writes of the
/// ports that 1.x had none for (T4.4).
pub const KINDS: [&str; 41] = [
    "label-add",
    "label-remove",
    "label-remove-only",
    "comment-post",
    "comment-edit",
    "container-start",
    "unit-stop",
    "refresh-begin",
    "refresh-end",
    "change-mark",
    "change-unmark",
    "issue-edit",
    "sub-issue-add",
    "issue-close",
    "ticket-reopen",
    "ticket-file",
    "ticket-kind",
    "ticket-priority",
    "ticket-wait",
    "ticket-unwait",
    "ticket-assign",
    "part-remove",
    "target-new",
    "target-edit",
    "ticket-target",
    "marks-prepare",
    "mark-ensure",
    "blueprint-open",
    "blueprint-close",
    "change-open",
    "change-comment",
    "change-close",
    "change-merge",
    "change-merge-as",
    "change-draft",
    "change-propose",
    "tag-make",
    "status-set",
    "release-new",
    "release-upload",
    "release-publish",
];

/// The word a write's row holds, the 1.x word where it had one. None for a
/// kind the journal does not record: a change's edit, which has no word,
/// and an unknown write, which is never sent. Every kind is named,
/// so a new one is decided here.
pub fn word(kind: WriteKind) -> Option<&'static str> {
    use WriteKind as K;
    Some(match kind {
        K::Mark => "label-add",
        K::Unmark => "label-remove",
        K::Close => "issue-close",
        K::TicketNote | K::Comment => "comment-post",
        K::EditComment => "comment-edit",
        K::EditTicket | K::EditBlueprint => "issue-edit",
        K::AddPart => "sub-issue-add",
        K::FileTicket => "ticket-file",
        K::SetKind => "ticket-kind",
        K::WaitOn => "ticket-wait",
        K::StopWaiting => "ticket-unwait",
        K::Assign => "ticket-assign",
        K::NewTarget => "target-new",
        K::EditTarget => "target-edit",
        K::SetTarget => "ticket-target",
        K::Prepare => "marks-prepare",
        K::EnsureMark => "mark-ensure",
        K::OpenBlueprint => "blueprint-open",
        K::OpenChange => "change-open",
        K::CommentChange => "change-comment",
        K::CloseChange => "change-close",
        K::Merge => "change-merge",
        K::MergeAs => "change-merge-as",
        K::SetDraft => "change-draft",
        K::Propose => "change-propose",
        K::Tag => "tag-make",
        K::MarkChange => "change-mark",
        K::UnmarkChange => "change-unmark",
        K::EditChange | K::Unknown => return None,
        // The ports may add a kind (`non_exhaustive`): not recorded, so
        // not sent, until it is named above.
        _ => return None,
    })
}

/// A write the journal records: one it has a word for, with every body
/// summed. A marker's fields are kept as they are: the driver makes them,
/// and the ticket shows them.
fn a_write(s: &str) -> Option<(Write, &'static str)> {
    let w: Write = serde_json::from_str(&object(s)?).ok()?;
    let kind = word(w.kind())?;
    w.summed(|_| None).ok()?;
    Some((w, kind))
}

/// The typed results of every external call (section 3), and `unknown`: a
/// call GitHub may have taken, which a read settles later.
const RESULTS: [&str; 5] = ["ok", "empty", "read-failed", "timed-out", "unknown"];

/// The most of --args or --evidence taken: a comment's body is 65,536
/// characters at most on GitHub, and four bytes a character at worst.
const JSON_BOUND: usize = 300_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Call {
    Begin,
    Record(Record),
    Attempt(i64),
    Settle(Settle),
    NeverSent(i64),
    ForPerson(i64),
    ByHand { action: i64, made: bool },
    Open,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Record {
    pub poll: i64,
    pub kind: &'static str,
    pub issue: i64,
    pub args: String,
    pub before: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Settle {
    pub action: i64,
    /// None for --abandoned.
    pub result: Option<&'static str>,
    pub evidence: Option<String>,
}

/// A JSON object, written back compact.
fn object(s: &str) -> Option<String> {
    if s.len() > JSON_BOUND {
        return None;
    }
    match serde_json::from_str::<Value>(s) {
        Ok(v @ Value::Object(_)) => Some(v.to_string()),
        _ => None,
    }
}

fn one_of(list: &'static [&'static str]) -> impl Fn(&str) -> Option<&'static str> {
    move |s| list.iter().find(|k| **k == s).copied()
}

pub fn parse(name: &str, rest: &[String]) -> Option<Result<Call, String>> {
    Some(match name {
        "poll-begin" => Args::parse("poll-begin", rest, &[], false).map(|_| Call::Begin),
        "journal-record" => Args::parse(
            "journal-record",
            rest,
            &[
                ("--poll", Kind::Value),
                ("--kind", Kind::Value),
                ("--issue", Kind::Value),
                ("--args", Kind::Value),
                ("--before", Kind::Value),
                ("--write", Kind::Value),
            ],
            false,
        )
        .and_then(|a| {
            if a.has("--write") {
                return record_write(&a);
            }
            Ok(Call::Record(Record {
                poll: a.strict_need("--poll", "a Unix time", verbs::unix)?,
                kind: a.strict_need(
                    "--kind",
                    &format!("one of {}", KINDS.join(", ")),
                    one_of(&KINDS),
                )?,
                issue: a.strict_need("--issue", "an issue number", verbs::number)?,
                args: a.strict_need("--args", "a JSON object", object)?,
                before: a.strict_need("--before", "a Unix time", verbs::unix)?,
            }))
        }),
        "journal-attempt" => {
            Args::parse("journal-attempt", rest, &[("--action", Kind::Value)], false).and_then(
                |a| {
                    Ok(Call::Attempt(a.strict_need(
                        "--action",
                        "an action number",
                        verbs::number,
                    )?))
                },
            )
        }
        "journal-settle" => Args::parse(
            "journal-settle",
            rest,
            &[
                ("--action", Kind::Value),
                ("--result", Kind::Value),
                ("--abandoned", Kind::Switch),
                ("--evidence", Kind::Value),
                ("--never-sent", Kind::Switch),
                ("--for-person", Kind::Switch),
                ("--made", Kind::Switch),
                ("--not-made", Kind::Switch),
            ],
            false,
        )
        .and_then(|a| {
            let one = ["--never-sent", "--for-person", "--made", "--not-made"];
            if let Some(flag) = one.into_iter().find(|f| a.has(f)) {
                let others = ["--result", "--abandoned", "--evidence"];
                if one.iter().chain(&others).any(|f| *f != flag && a.has(f)) {
                    return Err(a.usage(flag, "is taken with --action alone"));
                }
                let action = a.strict_need("--action", "an action number", verbs::number)?;
                return Ok(match flag {
                    "--never-sent" => Call::NeverSent(action),
                    "--for-person" => Call::ForPerson(action),
                    _ => Call::ByHand {
                        action,
                        made: flag == "--made",
                    },
                });
            }
            let result = a.strict(
                "--result",
                &format!("one of {}", RESULTS.join(", ")),
                one_of(&RESULTS),
            )?;
            match (result.is_some(), a.has("--abandoned")) {
                (true, true) => return Err(a.usage("--abandoned", "is not taken with --result")),
                (false, false) => {
                    return Err(a.usage(
                        "--result",
                        "or --abandoned is required, or --never-sent for a row never attempted; a person gives --made or --not-made",
                    ))
                }
                _ => {}
            }
            Ok(Call::Settle(Settle {
                action: a.strict_need("--action", "an action number", verbs::number)?,
                result,
                evidence: a.strict("--evidence", "a JSON object", object)?,
            }))
        }),
        "journal-open" => Args::parse("journal-open", rest, &[], false).map(|_| Call::Open),
        _ => return None,
    })
}

/// `journal-record --write`: the write kept in its arguments.
fn record_write(a: &Args) -> Result<Call, String> {
    a.only(
        &["--poll", "--write", "--args", "--before", "--issue"],
        "--write",
    )?;
    let (write, kind) = a.strict_need("--write", "a write the journal records", a_write)?;
    let args = a.strict_need("--args", "a JSON object", object)?;
    let mut args: serde_json::Map<String, Value> =
        serde_json::from_str(&args).map_err(|_| a.usage("--args", "is not a JSON object"))?;
    if args.contains_key("write") {
        return Err(a.usage("--args", "holds a write already"));
    }
    let kept = serde_json::to_value(&write).map_err(|_| a.usage("--write", "cannot be kept"))?;
    args.insert("write".into(), kept);
    Ok(Call::Record(Record {
        poll: a.strict_need("--poll", "a Unix time", verbs::unix)?,
        kind,
        issue: row_issue(a, &write)?,
        args: Value::Object(args).to_string(),
        before: a.strict_need("--before", "a Unix time", verbs::unix)?,
    }))
}

/// The issue a write's row is keyed by: the number the write names, or
/// for a write on a comment, which names none (`EditComment`), the
/// `--issue` its caller gives, the item the comment is on. `--issue` is
/// refused beside a write that names its own, and a write that names none
/// and is given none is refused, so it is not sent.
fn row_issue(a: &Args, write: &Write) -> Result<i64, String> {
    let given = a.strict("--issue", "an issue number", |s| {
        verbs::number(s).filter(|n| (1..=ISSUE_MAX).contains(n))
    })?;
    match (issue_of(write), given) {
        (Some(_), Some(_)) => {
            Err(a.usage("--issue", "is not taken with a write that names its issue"))
        }
        (Some(n), None) => Ok(n),
        (None, Some(n)) if matches!(write, Write::EditComment { .. }) => Ok(n),
        (None, Some(_)) => Err(a.usage("--issue", "is taken only with a comment's edit")),
        (None, None) => Err(a.usage("--write", "names no issue the journal keys a row by")),
    }
}

pub fn run(home: &Path, call: &Call, now: i64) -> Result<String, Fail> {
    match call {
        Call::Begin => begin(home, now),
        Call::Record(r) => record(home, r, now),
        Call::Attempt(id) => attempt(home, *id, now),
        Call::Settle(s) => settle(home, s, now),
        Call::NeverSent(id) => never_sent(home, *id, now),
        Call::ForPerson(id) => for_person(home, *id),
        Call::ByHand { action, made } => crate::by_hand::settle(home, *action, *made, now),
        Call::Open => open(home),
    }
}

fn begin(home: &Path, now: i64) -> Result<String, Fail> {
    // The poll's one check of the whole file, before its other writes.
    verbs::write_checked(home, |c| {
        c.execute(
            "INSERT OR IGNORE INTO polls (at, lock_taken_at) VALUES (?1, ?1)",
            [now],
        )
        .q()
    })?;
    Ok(line("poll-begin", &[("at", j(now))]))
}

/// The open row that holds the write of `args`, as (row, end of its call); of
/// several, the one whose call ends last. An intended one may still be sent:
/// it counts as a call that began when it was recorded.
fn holder(c: &rusqlite::Connection, args: &str) -> Result<Option<(i64, i64)>, Fail> {
    let read = |args: &str| -> Option<(Value, Write)> {
        let args: Value = serde_json::from_str(args).ok()?;
        let write = serde_json::from_value(args.get("write")?.clone()).ok()?;
        Some((args.get("repo").cloned().unwrap_or_default(), write))
    };
    let Some((repo, write)) = read(args) else {
        return Ok(None);
    };
    let mut q = c
        .prepare(
            "SELECT id, args_json, coalesce(attempted_at, intended_at), evidence_json
             FROM actions WHERE state IN ('intended','attempted','unknown')",
        )
        .q()?;
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<String>>(3)?,
            ))
        })
        .q()?;
    let mut last = None;
    for row in rows {
        let (id, args, began, evidence) = row.q()?;
        if !read(&args).is_some_and(|(of, earlier)| of == repo && waits_for(&write, &earlier)) {
            continue;
        }
        let said = evidence
            .and_then(|e| serde_json::from_str::<Value>(&e).ok())
            .and_then(|e| e.get("ended").and_then(Value::as_i64));
        let ended = ended_of(began, said);
        if last.is_none_or(|(_, end)| ended >= end) {
            last = Some((id, ended));
        }
    }
    Ok(last)
}

fn record(home: &Path, r: &Record, now: i64) -> Result<String, Fail> {
    let id = verbs::write(home, |c| {
        let known: bool = c
            .query_row("SELECT count(*) FROM polls WHERE at = ?1", [r.poll], |x| {
                x.get::<_, i64>(0)
            })
            .q()?
            > 0;
        if !known {
            return Err(refuse(
                "poll",
                r.poll,
                "is not on record; run poll-begin first",
            ));
        }
        if let Some(held) = holder(c, &r.args)? {
            return Ok(Err(held));
        }
        c.execute(
            "INSERT INTO actions (poll_at, kind, issue, args_json, before_snapshot, state, intended_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'intended', ?6)",
            params![r.poll, r.kind, r.issue, r.args, r.before, now],
        )
        .q()?;
        let id = c.last_insert_rowid();
        c.execute(
            "INSERT INTO journal (action, at, step) VALUES (?1, ?2, 'intended')",
            params![id, now],
        )
        .q()?;
        Ok(Ok(id))
    })?;
    let said = match id {
        Ok(id) => ("action", j(id)),
        Err((row, ended)) => ("held", obj(&[("action", j(row)), ("ended", j(ended))])),
    };
    Ok(line("journal-record", &[said]))
}

/// The state of an action, or the refusal for one that is not on record.
fn state(c: &rusqlite::Connection, id: i64) -> Result<String, Fail> {
    c.query_row("SELECT state FROM actions WHERE id = ?1", [id], |r| {
        r.get(0)
    })
    .optional()
    .q()?
    .ok_or_else(|| refuse("action", id, "is not on record"))
}

fn attempt(home: &Path, id: i64, now: i64) -> Result<String, Fail> {
    verbs::write(home, |c| {
        let was = state(c, id)?;
        if was != "intended" {
            return Err(refuse("action", id, &format!("is {was}, not intended")));
        }
        c.execute(
            "UPDATE actions SET state = 'attempted', attempted_at = ?2 WHERE id = ?1",
            params![id, now],
        )
        .q()?;
        c.execute(
            "INSERT INTO journal (action, at, step) VALUES (?1, ?2, 'attempt')",
            params![id, now],
        )
        .q()
    })?;
    Ok(line(
        "journal-attempt",
        &[("action", j(id)), ("state", j("attempted"))],
    ))
}

fn settle(home: &Path, s: &Settle, now: i64) -> Result<String, Fail> {
    let to = match s.result {
        Some("ok" | "empty") => "done",
        Some("unknown") => "unknown",
        Some(_) => "failed",
        None => "abandoned",
    };
    // An unknown end leaves the row open: no time, no result, until a read.
    let (at, result) = if to == "unknown" {
        (None, None)
    } else {
        (Some(now), s.result)
    };
    verbs::write(home, |c| {
        let was = state(c, s.action)?;
        if !matches!(was.as_str(), "intended" | "attempted" | "unknown") {
            return Err(refuse(
                "action",
                s.action,
                &format!("is settled already ({was})"),
            ));
        }
        if was == "unknown" && to == "unknown" {
            return Err(refuse(
                "action",
                s.action,
                "is unknown already; a read settles it",
            ));
        }
        // A result is a call's, and a call is made only once attempted.
        if was == "intended" && s.result.is_some() {
            return Err(refuse(
                "action",
                s.action,
                "was never attempted, so it has no result; --never-sent closes it",
            ));
        }
        c.execute(
            "UPDATE actions SET state = ?2, settled_at = ?3, result = ?4,
               evidence_json = coalesce(?5, evidence_json)
             WHERE id = ?1",
            params![s.action, to, at, result, s.evidence],
        )
        .q()?;
        c.execute(
            "INSERT INTO journal (action, at, step, detail) VALUES (?1, ?2, 'settle', ?3)",
            params![s.action, now, s.result.unwrap_or("abandoned")],
        )
        .q()
    })?;
    Ok(line(
        "journal-settle",
        &[
            ("action", j(s.action)),
            ("state", j(to)),
            ("result", j(result)),
        ],
    ))
}

/// Closes a row that was never attempted, and no other.
fn never_sent(home: &Path, id: i64, now: i64) -> Result<String, Fail> {
    verbs::write(home, |c| {
        let was = state(c, id)?;
        if was != "intended" {
            return Err(refuse("action", id, &format!("is {was}, not intended")));
        }
        c.execute(
            "UPDATE actions SET state = 'abandoned', settled_at = ?2 WHERE id = ?1",
            params![id, now],
        )
        .q()?;
        c.execute(
            "INSERT INTO journal (action, at, step, detail) VALUES (?1, ?2, 'settle', 'never sent')",
            params![id, now],
        )
        .q()
    })?;
    Ok(line(
        "journal-settle",
        &[("action", j(id)), ("state", j("abandoned"))],
    ))
}

/// Marks an open action as one a person may settle.
fn for_person(home: &Path, id: i64) -> Result<String, Fail> {
    verbs::write(home, |c| {
        let was = state(c, id)?;
        if !matches!(was.as_str(), "attempted" | "unknown") {
            return Err(refuse(
                "action",
                id,
                &format!("is {was}: no person settles it"),
            ));
        }
        // What a person said of it already stands.
        c.execute(
            "UPDATE actions SET evidence_json =
               json_set(CASE WHEN json_valid(evidence_json) THEN evidence_json ELSE '{}' END,
                        '$.person', json('true'))
             WHERE id = ?1 AND NOT (json_valid(evidence_json)
               AND coalesce(json_type(evidence_json, '$.person'), '') = 'text')",
            [id],
        )
        .q()
    })?;
    Ok(line("journal-settle", &[("action", j(id))]))
}

fn open(home: &Path) -> Result<String, Fail> {
    verbs::look(home, |c| {
        let mut q = c
            .prepare(
                "SELECT id, poll_at, kind, issue, args_json, before_snapshot, state,
                        intended_at, attempted_at, evidence_json,
                        CASE WHEN json_valid(args_json) THEN EXISTS (
                          SELECT 1 FROM actions b
                          WHERE b.id <> actions.id AND b.kind = actions.kind
                            AND b.issue = actions.issue AND b.attempted_at IS NOT NULL
                            AND (b.id > actions.id OR b.state IN ('attempted','unknown'))
                            AND CASE WHEN json_valid(b.args_json)
                              THEN json_extract(b.args_json, '$.write')
                                 = json_extract(actions.args_json, '$.write')
                              ELSE 0 END)
                        ELSE 0 END
                 FROM actions WHERE state IN ('intended','attempted','unknown')
                 ORDER BY intended_at, id",
            )
            .q()?;
        let rows = q
            .query_map([], |r| {
                let args: String = r.get(4)?;
                let mut row = vec![
                    ("id", j(r.get::<_, i64>(0)?)),
                    ("poll_at", j(r.get::<_, i64>(1)?)),
                    ("kind", j(r.get::<_, String>(2)?)),
                    ("issue", j(r.get::<_, i64>(3)?)),
                ];
                // An argument blob that is not a JSON object is said, not read
                // as null: the caller that settles cannot tell an unreadable
                // row from one whose action took no arguments.
                match serde_json::from_str::<Value>(&args) {
                    Ok(v @ Value::Object(_)) => row.push(("args", v.to_string())),
                    _ => row.push(("args_unreadable", "true".to_string())),
                }
                row.extend([
                    ("before", j(r.get::<_, i64>(5)?)),
                    ("state", j(r.get::<_, String>(6)?)),
                    ("intended_at", j(r.get::<_, i64>(7)?)),
                    ("attempted_at", j(r.get::<_, Option<i64>>(8)?)),
                ]);
                // What its sender said of a call whose end is unknown.
                let evidence = r.get::<_, Option<String>>(9)?;
                if let Some(Ok(v @ Value::Object(_))) =
                    evidence.as_deref().map(serde_json::from_str::<Value>)
                {
                    row.push(("evidence", v.to_string()));
                }
                // The same write is under way beside this one, or went after.
                if r.get::<_, bool>(10)? {
                    row.push(("again", "true".to_string()));
                }
                Ok(obj(&row))
            })
            .q()?
            .collect::<Result<Vec<_>, _>>()
            .q()?;
        Ok(line("journal-open", &[("actions", list(&rows))]))
    })
}
