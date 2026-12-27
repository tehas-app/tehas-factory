//! The approval verbs: approval-record, approval-current, approval-view,
//! approval-hosts, approval-consumed and approval-used. An
//! issue has at most one unused approval; the current one is the used row with the highest
//! `used_by`. Order never depends on `at`, which mixes GitHub's clock with the
//! host's.

use crate::verbs::{self, j, line, obj, refuse, row_json, stub, Args, Fail, Kind, Q};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::{Path, PathBuf};
// The remaining how words are `tehas_core::grammar`'s, the one owner, read
// here as what the verbs take and the rows carry.
use tehas_core::grammar::{APPROVED, HOST};

#[derive(Debug, PartialEq, Eq)]
pub enum Call {
    Record(Box<Record>),
    Undo { issue: i64, at: i64, keep: bool },
    Current { issue: i64 },
    View { issue: i64, want: Option<i64> },
    Hosts,
    Consumed,
    Used,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Record {
    pub issue: i64,
    pub at: i64,
    pub by: String,
    pub how: &'static str,
    pub label: String,
    pub body_sha: String,
    pub title_sha: Option<String>,
    pub comment_id: Option<i64>,
    pub refresh: Option<(i64, String)>,
    pub input: Option<PathBuf>,
    /// A refresh start that ran as an easy merge (#1031). Only a `refresh` row
    /// takes it, and one that says 1 has had the one easy merge its approval is
    /// owed.
    pub easy: bool,
    /// The label event a person's label start rests on, and the label's id:
    /// given together, with `--how approved` alone, and the row's proof is
    /// `event`. For a comment start they hold the comment's id and the
    /// label's id.
    pub event: Option<(String, String)>,
    /// The word to write the row's proof as: `event`, `host` or `comment`.
    /// The claim gives it; left out, the proof is derived from `how` and the
    /// event pair, as before.
    pub proof: Option<&'static str>,
    /// The newest time of a granting label's event the start used up. Only
    /// a start on a label event gives it.
    pub consumed_through: Option<i64>,
    /// What `body_sha` sums: `raw` for the text as the site holds it, None
    /// for a form not on record.
    pub body_form: Option<&'static str>,
    /// The `at` of the root row a retry row rests on: given with
    /// `--how outage-retry` alone. The row's proof, event id and label id
    /// are copied from that row, which must be a proven row; the retry row
    /// is no base of its own.
    pub rests_issue_at: Option<i64>,
}

/// The word a millwright's start is written as: the one in
/// `tehas_core::grammar`, which analytics' marks and the MCP server's filter
/// read too. Each reader of it is pinned to the core word by a test of its
/// own: `mcp/tests/sessions.rs`, `analytics`' `plan_how_words` and the word's
/// own case in `core`'s `grammar`.
pub const MILLWRIGHT: &str = tehas_core::grammar::MILLWRIGHT;

/// The keys `--input-file` may hold: what the cycle is given with the
/// approval. Each list is a JSON array and `refresh_of` an object or null;
/// the readers check the entries. `driver` names the word of a start's
/// driver: since 2.4 every start writes one, and a row that names none is
/// from before it existed, which readers take as lean. The old driver's word
/// is still accepted here and refused by the reader of starts. `driver_by` is written
/// only when it is `BY_DEFAULT`: the host's default chose lean, and no label
/// did.
const INPUT_LISTS: [&str; 2] = ["links", "retry_context"];
const INPUT_BOUND: u64 = tehas_core::file::READ_BOUND;
/// The last edit of the text the start was decided on, an object: the cycle
/// holds the one it reads to it.
const LAST_EDIT: &str = tehas_core::approval::LastEdit::KEY;
/// The key that says the start's decision saw the attention label on a
/// label list read whole, and this approval answers it. Only true is
/// written: a start without it may not take the label off.
pub const ATTENTION: &str = "attention";
const BY_DEFAULT: &str = tehas_core::driver::BY_DEFAULT;

/// The kinds of approval a person gave, which a millwright or refresh start rests on.
/// The host's approval is one of them. `outage-retry` is not: a retry row is no
/// base of its own, it points at its root with `rests_issue_at`.
const BASES: &str = "('approved', 'host', 'answer', 'reply')";

/// The hows of this release: what `approval-record` takes, in the order a
/// refusal prints them (the case in `verbs_tests.rs` pins that string). The
/// words are `tehas_core::grammar::APPROVAL_HOWS`, the one owner, and each
/// pair holds the word twice: no old spelling stands beside it.
const CURRENT_HOWS: [(&str, &str); tehas_core::grammar::APPROVAL_HOWS.len()] =
    how_pairs(tehas_core::grammar::APPROVAL_HOWS);

/// The `Args::word` pairs of a set of words, each holding the word twice.
const fn how_pairs<const N: usize>(words: [&'static str; N]) -> [(&'static str, &'static str); N] {
    let mut pairs = [("", ""); N];
    let mut i = 0;
    while i < N {
        pairs[i] = (words[i], words[i]);
        i += 1;
    }
    pairs
}

/// Whether `how` names the millwright's start.
pub fn is_millwright(how: &str) -> bool {
    how == MILLWRIGHT
}

/// The arguments of `approval-current` as the read of `store batch` takes them:
/// the issue, refused by the verb's own grammar. The line of a refusal is the
/// one the single call prints, so a batch and a call made alone answer alike.
pub fn read_approval_current(rest: &[String]) -> Option<Result<i64, String>> {
    Some(Args::parse("approval-current", rest, &[], true).and_then(|a| a.issue()))
}

pub fn parse(name: &str, rest: &[String]) -> Option<Result<Call, String>> {
    Some(match name {
        "approval-record" => record_args(rest),
        "approval-current" => Args::parse("approval-current", rest, &[], true)
            .and_then(|a| Ok(Call::Current { issue: a.issue()? })),
        "approval-hosts" => Args::parse("approval-hosts", rest, &[], false).map(|_| Call::Hosts),
        "approval-consumed" => {
            Args::parse("approval-consumed", rest, &[], false).map(|_| Call::Consumed)
        }
        "approval-used" => Args::parse("approval-used", rest, &[], false).map(|_| Call::Used),
        "approval-view" => Args::parse("approval-view", rest, &[("--attempt", Kind::Value)], true)
            .and_then(|a| {
                Ok(Call::View {
                    issue: a.issue()?,
                    want: a.strict("--attempt", "the number of a start", verbs::start_number)?,
                })
            }),
        _ => return None,
    })
}

fn approval_label(s: &str) -> Option<String> {
    let t = s.strip_prefix("tehas:")?;
    let b = t.as_bytes();
    let ok = !b.is_empty()
        && b.len() <= 40
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-');
    ok.then(|| s.to_string())
}

/// A site's node id, of a label event or a label: letters, digits, `_`,
/// `-` and `=`, at most 100.
pub(crate) fn node_id(s: &str) -> Option<String> {
    let ok = (1..=100).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'='));
    ok.then(|| s.to_string())
}

fn record_args(rest: &[String]) -> Result<Call, String> {
    let a = Args::parse(
        "approval-record",
        rest,
        &[
            ("--at", Kind::Value),
            ("--by", Kind::Value),
            ("--how", Kind::Value),
            ("--label", Kind::Value),
            ("--body-sha", Kind::Value),
            ("--title-sha", Kind::Value),
            ("--comment-id", Kind::Value),
            ("--refresh-pr", Kind::Value),
            ("--refresh-head", Kind::Value),
            ("--input-file", Kind::Value),
            ("--event-id", Kind::Value),
            ("--label-id", Kind::Value),
            ("--proof", Kind::Value),
            ("--consumed-through", Kind::Value),
            ("--rests-issue-at", Kind::Value),
            ("--easy", Kind::Switch),
            ("--body-form", Kind::Value),
            ("--undo", Kind::Switch),
            ("--keep-mark", Kind::Switch),
        ],
        true,
    )?;
    let issue = a.issue()?;
    let at = a.strict_need("--at", "a Unix time", verbs::unix)?;
    if a.has("--undo") {
        a.only(&["--undo", "--at", "--keep-mark"], "--undo")?;
        return Ok(Call::Undo {
            issue,
            at,
            keep: a.has("--keep-mark"),
        });
    }
    if a.has("--keep-mark") {
        return Err(a.usage("--keep-mark", "is given only with --undo"));
    }
    a.need("--how")?;
    let how = a.word("--how", &CURRENT_HOWS)?.expect("--how was given");
    let by = a.strict_need("--by", "an account", verbs::account)?;
    let body_sha = a.strict_need("--body-sha", "a sha256", verbs::sha256)?;
    let title_sha = a.strict("--title-sha", "a sha256", verbs::sha256)?;
    let comment_id = a.strict("--comment-id", "a comment id", verbs::comment_id)?;
    let pr = a.strict("--refresh-pr", "a number", verbs::number)?;
    let head = a.strict("--refresh-head", "a head sha", verbs::head_sha)?;
    let input = a.path("--input-file")?;
    let event_id = a.strict("--event-id", "a label event's id", node_id)?;
    let label_id = a.strict("--label-id", "a label's id", node_id)?;
    let consumed_through = a.strict("--consumed-through", "a Unix time", verbs::unix)?;
    let event = match (event_id, label_id) {
        (Some(e), Some(l)) => Some((e, l)),
        (None, None) => None,
        (Some(_), None) => return Err(a.usage("--label-id", "is required with --event-id")),
        (None, Some(_)) => return Err(a.usage("--event-id", "is required with --label-id")),
    };
    if event.is_some() && how != APPROVED {
        return Err(a.usage(
            "--event-id",
            &format!("is given only with --how {APPROVED}"),
        ));
    }
    if consumed_through.is_some() && event.is_none() {
        return Err(a.usage("--consumed-through", "is given only with --event-id"));
    }
    let body_form = a.word("--body-form", &[("raw", "raw")])?;
    // The word the claim names for the row's proof. Left out, the proof is
    // derived as before; given, it must fit the how and the event pair, so
    // no caller writes a proof its row cannot mean.
    let proof = a.strict("--proof", "event, host or comment", proof_word)?;
    if let Some(w) = proof {
        let use_event =
            w == tehas_core::approval::PROOF_EVENT || w == tehas_core::approval::PROOF_COMMENT;
        if use_event && event.is_none() {
            return Err(a.usage(
                "--proof",
                &format!("{w} is given only with --event-id and --label-id"),
            ));
        }
        if w == tehas_core::approval::PROOF_HOST && how != HOST {
            return Err(a.usage("--proof", &format!("host is given only with --how {HOST}")));
        }
        if w == tehas_core::approval::PROOF_COMMENT && how != APPROVED {
            return Err(a.usage(
                "--proof",
                &format!("comment is given only with --how {APPROVED}"),
            ));
        }
        if w == tehas_core::approval::PROOF_COMMENT && consumed_through.is_some() {
            return Err(a.usage("--consumed-through", "is given only with a label event"));
        }
    }
    // A retry row is no base of its own: it names the root row it rests on,
    // and the store copies the root's proof to it. Nothing else takes the flag.
    let rests_issue_at = a.strict("--rests-issue-at", "a Unix time", verbs::unix)?;
    if rests_issue_at.is_some() && how != "outage-retry" {
        return Err(a.usage("--rests-issue-at", "is given only with --how outage-retry"));
    }
    if rests_issue_at.is_none() && how == "outage-retry" {
        return Err(a.usage("--rests-issue-at", "is required with --how outage-retry"));
    }
    // The mark of an easy merge belongs to a refresh and to nothing else: a
    // row of another how is no approval that was owed one, and taking the flag
    // for one would let a caller write a fact it cannot mean.
    let easy = a.has("--easy");
    if easy && how != "refresh" {
        return Err(a.usage("--easy", "is given only with --how refresh"));
    }
    let refresh = match (pr, head) {
        (Some(pr), Some(head)) => Some((pr, head)),
        (None, None) => None,
        (Some(_), None) => return Err(a.usage("--refresh-head", "is required with --refresh-pr")),
        (None, Some(_)) => return Err(a.usage("--refresh-pr", "is required with --refresh-head")),
    };
    if (how == "refresh") != refresh.is_some() {
        return Err(a.usage(
            "--refresh-pr",
            "and --refresh-head are given exactly with --how refresh",
        ));
    }
    let labelled = how == APPROVED || is_millwright(how);
    let label = match a.value("--label") {
        Some(v) => Some(approval_label(v).ok_or_else(|| {
            a.usage(
                "--label",
                &format!("is not a tehas:* label: {}", verbs::shown(v)),
            )
        })?),
        None => None,
    };
    let label = match label {
        Some(l) if labelled => l,
        None if !labelled => how.to_string(),
        Some(_) => return Err(a.usage("--label", &format!("is not taken with --how {how}"))),
        None => return Err(a.usage("--label", &format!("is required with --how {how}"))),
    };
    Ok(Call::Record(Box::new(Record {
        issue,
        at,
        by,
        how,
        label,
        body_sha,
        title_sha,
        comment_id,
        refresh,
        input,
        easy,
        event,
        proof,
        consumed_through,
        body_form,
        rests_issue_at,
    })))
}

/// A proof word: one of the three `tehas_core::approval` names.
fn proof_word(s: &str) -> Option<&'static str> {
    [
        tehas_core::approval::PROOF_EVENT,
        tehas_core::approval::PROOF_HOST,
        tehas_core::approval::PROOF_COMMENT,
    ]
    .into_iter()
    .find(|w| *w == s)
}

/// The inputs as stored: the file's JSON object, with only the known keys and
/// each of its type, written again compactly.
fn read_input(path: &Path, issue: i64) -> Result<String, Fail> {
    let text = verbs::read_text(path, INPUT_BOUND, "1 MiB", issue, "input", "the input")?;
    let bad = |why: &str| refuse("input", issue, &format!("the input {why}"));
    let v: Value = serde_json::from_str(&text).map_err(|_| bad("is not JSON"))?;
    let Value::Object(map) = &v else {
        return Err(bad("is not a JSON object"));
    };
    for (key, value) in map {
        let fits = if INPUT_LISTS.contains(&key.as_str()) {
            value.is_array()
        } else if key == "refresh_of" {
            value.is_object() || value.is_null()
        } else if key == "driver" {
            // The old driver's word stays accepted as an inert name: the
            // store keeps the rows an upgrade brings, and the reader of
            // starts is what refuses a record that names it.
            value.as_str().is_some_and(|s| {
                tehas_core::driver::Driver::named(s).is_some()
                    || s == tehas_core::driver::CLASSIC_WORD
            })
        } else if key == LAST_EDIT {
            value.is_object()
        } else if key == ATTENTION {
            value == &Value::Bool(true)
        } else if key == "driver_by" {
            value == BY_DEFAULT
        } else {
            return Err(bad(&format!(
                "holds a key it may not: {}",
                verbs::shown(key)
            )));
        };
        if !fits {
            return Err(bad(&format!("holds {key} of another type")));
        }
    }
    Ok(v.to_string())
}

pub fn run(home: &Path, call: &Call) -> Result<String, Fail> {
    match call {
        Call::Record(r) => record(home, r, r.body_form),
        Call::Undo { issue, at, keep } => undo(home, *issue, *at, *keep),
        Call::Current { issue } => verbs::look(home, |c| current(c, *issue)),
        Call::View { issue, want } => view(home, *issue, *want),
        Call::Hosts => verbs::look(home, |c| hosts(home, c)),
        Call::Consumed => verbs::look(home, consumed),
        Call::Used => verbs::look(home, used),
    }
}

/// What a row's proof is: the word the claim gave it, or the host's own
/// start, a label event, or none. The words belong to
/// `tehas_core::approval`.
fn proof(r: &Record) -> Option<&'static str> {
    r.proof.or(if r.how == HOST {
        Some(tehas_core::approval::PROOF_HOST)
    } else {
        r.event.as_ref().map(|_| tehas_core::approval::PROOF_EVENT)
    })
}

/// `approval-consumed`: for each issue a start used up applications of, the
/// newest time it used up, the lowest issue first. Rows a start ran on and
/// rows kept for the mark alone are read alike.
fn consumed(c: &Connection) -> Result<String, Fail> {
    let mut q = c
        .prepare(
            "SELECT issue, max(consumed_through) FROM approvals
             WHERE consumed_through IS NOT NULL GROUP BY issue ORDER BY issue",
        )
        .q()?;
    let rows = q
        .query_map([], |r| {
            Ok(obj(&[
                ("issue", j(r.get::<_, i64>(0)?)),
                ("through", j(r.get::<_, i64>(1)?)),
            ]))
        })
        .q()?
        .collect::<Result<Vec<_>, _>>()
        .q()?;
    Ok(line(
        "approval-consumed",
        &[("consumed", format!("[{}]", rows.join(",")))],
    ))
}

/// `approval-used`: the comment ids of the approval comments that started
/// something, lowest issue first. The rows are the ones recorded with the
/// proof of a comment; a used comment id approves nothing again, even after
/// a copy of the store is put back.
/// Beside them, each issue's newest start: a comment written at or before
/// it approves nothing.
fn used(c: &Connection) -> Result<String, Fail> {
    let mut q = c
        .prepare(
            "SELECT issue, event_id FROM approvals
             WHERE proof = ?1 AND event_id IS NOT NULL AND used_at IS NOT NULL
             ORDER BY issue, at",
        )
        .q()?;
    let rows = q
        .query_map([tehas_core::approval::PROOF_COMMENT], |r| {
            Ok(obj(&[
                ("issue", j(r.get::<_, i64>(0)?)),
                ("id", j(r.get::<_, String>(1)?)),
            ]))
        })
        .q()?
        .collect::<Result<Vec<_>, _>>()
        .q()?;
    let mut q = c
        .prepare("SELECT issue, started_at FROM cycles ORDER BY issue")
        .q()?;
    let starts = q
        .query_map([], |r| {
            Ok(obj(&[
                ("issue", j(r.get::<_, i64>(0)?)),
                ("at", j(r.get::<_, i64>(1)?)),
            ]))
        })
        .q()?
        .collect::<Result<Vec<_>, _>>()
        .q()?;
    Ok(line(
        "approval-used",
        &[
            ("used", format!("[{}]", rows.join(","))),
            ("starts", format!("[{}]", starts.join(","))),
        ],
    ))
}

const COLUMNS: &str = "issue, at, by_account, how, label, body_sha256, title_sha256, comment_id,
  refresh_pr, refresh_head, used_at, used_by, input_json, easy, proof, event_id";
const NAMES: [&str; 12] = [
    "issue",
    "at",
    "by",
    "how",
    "label",
    "body_sha256",
    "title_sha256",
    "comment_id",
    "refresh_pr",
    "refresh_head",
    "used_at",
    "used_by",
];

/// The 0/1 column of an approval's row, read apart from the names that are
/// answered as they are stored: 1 becomes JSON true and 0 becomes false, as the
/// other flags of a row are (#1031).
const EASY: &str = "easy";

fn approval_json(
    c: &Connection,
    filter: &str,
    args: impl rusqlite::Params,
) -> Result<String, Fail> {
    let sql = format!("SELECT {COLUMNS} FROM approvals WHERE {filter} LIMIT 1");
    let row = c
        .query_row(&sql, args, |r| {
            Ok((
                row_json(r, &NAMES)?,
                r.get::<_, Option<String>>(NAMES.len())?,
                // The flag is asked as a bool, not as the integer it is stored
                // as: row_json answers what is in the column, and this one is
                // a yes or a no.
                r.get::<_, bool>(NAMES.len() + 1)?,
                // The proof is named and answered on its own: a row with none
                // holds no proof key, as the reader of no proof and the reader
                // of an older store both read its absence.
                r.get::<_, Option<String>>(NAMES.len() + 2)?,
                r.get::<_, Option<String>>(NAMES.len() + 3)?,
            ))
        })
        .optional()
        .q()?;
    let Some((mut p, input, easy, proof, event)) = row else {
        return Ok("null".to_string());
    };
    // Written by this store as JSON; one that does not parse is damage.
    let input = match input {
        None => "null".to_string(),
        Some(t) => serde_json::from_str::<Value>(&t)
            .map_err(|_| {
                crate::line(crate::db::DbError::Corrupt(
                    "an approval's input_json is not JSON".to_string(),
                ))
            })?
            .to_string(),
    };
    p.push(("input", input));
    p.push((EASY, j(easy)));
    // A row of no proof holds no proof key: a reader of no proof and a reader
    // of an older store both read its absence as no proof.
    if let Some(t) = proof {
        p.push(("proof", j(t)));
    }
    if let Some(t) = event {
        p.push(("event_id", j(t)));
    }
    Ok(obj(&p))
}

/// Writes the approval with `body_form`, what its `body_sha256` sums.
pub(crate) fn record(home: &Path, r: &Record, body_form: Option<&str>) -> Result<String, Fail> {
    let input = match &r.input {
        Some(p) => Some(read_input(p, r.issue)?),
        None => None,
    };
    verbs::write(home, |c| {
        stub(c, r.issue)?;
        let used: bool = c
            .query_row(
                "SELECT count(*) > 0 FROM approvals WHERE issue = ?1 AND at = ?2 AND used_at IS NOT NULL",
                params![r.issue, r.at],
                |x| x.get(0),
            )
            .q()?;
        if used {
            return Err(refuse(
                "used",
                r.issue,
                &format!("the approval at {} has started a cycle", r.at),
            ));
        }
        // A retry row rests on its root: the row it names must stand and be
        // proven, and its proof, event id and label id are the row's own. The
        // proof of a row is thus never what a caller gave for it alone. The
        // read is before the pruning below, and the pruning keeps the root.
        let root = match r.rests_issue_at {
            Some(t) => {
                let root = c
                    .query_row(
                        "SELECT proof, event_id, label_id FROM approvals
                         WHERE issue = ?1 AND at = ?2",
                        params![r.issue, t],
                        |x| {
                            Ok((
                                x.get::<_, Option<String>>(0)?,
                                x.get::<_, Option<String>>(1)?,
                                x.get::<_, Option<String>>(2)?,
                            ))
                        },
                    )
                    .optional()
                    .q()?
                    .ok_or_else(|| {
                        refuse(
                            "unproven",
                            r.issue,
                            &format!("there is no row to rest on at {}", t),
                        )
                    })?;
                if !tehas_core::approval::proven(root.0.as_deref()) {
                    return Err(refuse(
                        "unproven",
                        r.issue,
                        "the row it would rest on has no proof",
                    ));
                }
                Some(root)
            }
            None => None,
        };
        c.execute(
            "DELETE FROM approvals WHERE issue = ?1 AND used_at IS NULL AND at <> ?2
               AND at <> ?3",
            params![r.issue, r.at, r.rests_issue_at.unwrap_or(-1)],
        )
        .q()?;
        let (pr, head) = match &r.refresh {
            Some((pr, head)) => (Some(*pr), Some(head.as_str())),
            None => (None, None),
        };
        let (event_e, event_l, proof_v) = match (&root, &r.event) {
            (Some((p, e, l)), _) => (e.clone(), l.clone(), p.clone()),
            (None, _) => (
                r.event.as_ref().map(|e| e.0.clone()),
                r.event.as_ref().map(|e| e.1.clone()),
                proof(r).map(str::to_string),
            ),
        };
        c.execute(
            "INSERT INTO approvals (issue, at, by_account, how, label, body_sha256, title_sha256,
               comment_id, refresh_pr, refresh_head, used_at, used_by, input_json, easy,
               body_form, event_id, label_id, proof, consumed_through, rests_issue_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, NULL, ?11, ?12, ?13, ?14,
               ?15, ?16, ?17, ?18)
             ON CONFLICT (issue, at) DO UPDATE SET by_account = excluded.by_account,
               how = excluded.how, label = excluded.label, body_sha256 = excluded.body_sha256,
               title_sha256 = excluded.title_sha256, comment_id = excluded.comment_id,
               refresh_pr = excluded.refresh_pr, refresh_head = excluded.refresh_head,
               used_at = NULL, used_by = NULL, input_json = excluded.input_json,
               easy = excluded.easy, body_form = excluded.body_form,
               event_id = excluded.event_id, label_id = excluded.label_id,
               proof = excluded.proof, consumed_through = excluded.consumed_through,
               rests_issue_at = excluded.rests_issue_at",
            params![
                r.issue,
                r.at,
                r.by,
                r.how,
                r.label,
                r.body_sha,
                r.title_sha,
                r.comment_id,
                pr,
                head,
                input,
                r.easy,
                body_form,
                event_e,
                event_l,
                proof_v,
                r.consumed_through,
                r.rests_issue_at,
            ],
        )
        .q()?;
        Ok(line(
            "approval-record",
            &[(
                "approval",
                approval_json(c, "issue = ?1 AND at = ?2", params![r.issue, r.at])?,
            )],
        ))
    })
}

/// `approval-record --undo`: the approval this poll recorded, off the
/// record. With `keep`, the row that holds the issue's newest consumed mark
/// is not deleted: as `delete_used` does, it is taken out of every start's
/// reach, used and of no start, so the undo of a unit that did not come up
/// cannot let the same approval start again when the label's unmark failed
/// too. A row that holds no mark has nothing to keep and goes.
fn undo(home: &Path, issue: i64, at: i64, keep: bool) -> Result<String, Fail> {
    verbs::write(home, |c| {
        let kept = if keep {
            c.execute(
                "UPDATE approvals SET used_at = at WHERE issue = ?1 AND at = ?2
                   AND used_at IS NULL AND used_by IS NULL
                   AND consumed_through = (SELECT max(consumed_through) FROM approvals
                                            WHERE issue = ?1)",
                params![issue, at],
            )
            .q()?
        } else {
            0
        };
        let n = c
            .execute(
                "DELETE FROM approvals WHERE issue = ?1 AND at = ?2 AND used_at IS NULL",
                params![issue, at],
            )
            .q()?;
        Ok(line("approval-record", &[("undone", j(n > 0 || kept > 0))]))
    })
}

/// `approval-hosts`: the host's approvals no cycle has used yet, the oldest
/// issue first, and the cycles running on one, which is what the poll and
/// `tehas status` read of them. Each cycle carries its lock's state: an open
/// record whose lock is free is a cycle killed before it could report.
fn hosts(home: &Path, c: &Connection) -> Result<String, Fail> {
    let mut q = c
        .prepare(
            "SELECT issue, at, body_sha256, title_sha256 FROM approvals
             WHERE how = ?1 AND used_at IS NULL ORDER BY issue, at",
        )
        .q()?;
    let waiting = q
        .query_map([HOST], |r| {
            Ok(obj(&[
                ("issue", j(r.get::<_, i64>(0)?)),
                ("at", j(r.get::<_, i64>(1)?)),
                ("body_sha256", j(r.get::<_, String>(2)?)),
                (
                    "title_sha256",
                    r.get::<_, Option<String>>(3)?.map_or("null".to_string(), j),
                ),
            ]))
        })
        .q()?
        .collect::<Result<Vec<_>, _>>()
        .q()?;
    let mut q = c
        .prepare(
            "SELECT issue, started_at FROM cycles WHERE how = ?1 AND ended_at IS NULL
             ORDER BY issue",
        )
        .q()?;
    let running = q
        .query_map([HOST], |r| {
            let issue = r.get::<_, i64>(0)?;
            Ok(obj(&[
                ("issue", j(issue)),
                ("started_at", j(r.get::<_, i64>(1)?)),
                ("lock", j(crate::lock::probe(home, issue, true).state())),
            ]))
        })
        .q()?
        .collect::<Result<Vec<_>, _>>()
        .q()?;
    Ok(line(
        "approval-hosts",
        &[
            ("waiting", format!("[{}]", waiting.join(","))),
            ("running", format!("[{}]", running.join(","))),
        ],
    ))
}

/// The person's approval the current one rests on: `(at, by, how, body_sha256,
/// used_by, proof, label, used_at, event_id)`, from used rows only.
type Base = (
    i64,
    String,
    String,
    String,
    i64,
    Option<String>,
    String,
    i64,
    Option<String>,
);

fn current_used_by(c: &Connection, issue: i64) -> Result<Option<(i64, String)>, Fail> {
    c.query_row(
        "SELECT used_by, how FROM approvals WHERE issue = ?1 AND used_by IS NOT NULL
         ORDER BY used_by DESC LIMIT 1",
        [issue],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .q()
}

fn rests_on(c: &Connection, issue: i64, last: Option<i64>) -> Result<Option<Base>, Fail> {
    // The attempt of the last start and the word it ran under. The history holds a
    // row for every cycle the issue ran, while the keeping deletes the approvals of
    // the starts the base no longer rests on, so the history is what says which start
    // ran last; the word of a start whose own row stands is read from that row, and
    // `started_how` is what the start wrote before its row went (#1751).
    //
    // The history is asked last, and the newest used row before it: the dispatcher
    // records the approval of a start before the unit writes the start itself, so a
    // record whose newest row is one no cycle has taken yet answers its start off
    // that row. Read as no start at all it would answer no base, and the dispatcher
    // drops a refresh whose record names no base (#1751).
    //
    // A read that fails is said, not taken for no row: read as none it would answer
    // no base, which is the answer a record with no start gives.
    let attempt = match last {
        Some(a) => Some(a),
        None => current_used_by(c, issue)?.map(|(a, _)| a),
    };
    let Some(attempt) = attempt else {
        return Ok(None);
    };
    let own = c
        .query_row(
            "SELECT CASE WHEN used_by IS NOT NULL THEN how ELSE started_how END
             FROM approvals WHERE issue = ?1 AND (used_by = ?2 OR started_by = ?2)",
            params![issue, attempt],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .q()?;
    let how = match own {
        Some(how) => how,
        None => c
            .query_row(
                "SELECT how FROM cycle_history WHERE issue = ?1 AND attempt = ?2",
                params![issue, attempt],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .q()?
            .flatten()
            .unwrap_or_default(),
    };
    let below = if is_millwright(&how) || how == "refresh" {
        attempt - 1
    } else {
        attempt
    };
    c.query_row(
        &format!(
            "SELECT at, by_account, how, body_sha256, used_by, proof, label, used_at,
                    event_id FROM approvals
             WHERE issue = ?1 AND used_by IS NOT NULL AND used_by <= ?2 AND how IN {BASES}
             ORDER BY used_by DESC LIMIT 1"
        ),
        params![issue, below],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        },
    )
    .optional()
    .q()
}

/// Run by cycle-start after it used an approval: what stays is what
/// approval-current reads, the base and the starts on it, and every easy merge
/// the record still answers (#1751).
pub fn retain(c: &Connection, issue: i64) -> Result<(), Fail> {
    let keep_from = match rests_on(c, issue, last_start(c, issue)?.map(|(a, _)| a))? {
        Some(base) => base.4,
        None => match current_used_by(c, issue)? {
            Some((top, _)) => top,
            None => return Ok(()),
        },
    };
    delete_used(c, issue, keep_from)
}

/// Deletes the used approvals of `issue` below the start `below`, but for
/// the rows of an easy merge `EASY_KEPT` keeps. The row that holds the
/// issue's newest consumed mark is not deleted: it is taken out of every
/// start's reach instead, used and of no start, so no start, base or record
/// reads it and the mark still says what a start used up. Older such rows
/// go. A row of an approval comment is taken out of reach the same way and
/// never goes: its comment id is what `approval-used` names.
pub(crate) fn delete_used(c: &Connection, issue: i64, below: i64) -> Result<(), Fail> {
    let comment = tehas_core::approval::PROOF_COMMENT;
    let doomed =
        format!("issue = ?1 AND used_by IS NOT NULL AND used_by < ?2 AND NOT ({EASY_KEPT})");
    c.execute(
        &format!(
            "UPDATE approvals SET used_by = NULL WHERE {doomed}
               AND (proof IS ?3
                    OR consumed_through = (SELECT max(consumed_through) FROM approvals
                                            WHERE issue = ?1))"
        ),
        params![issue, below, comment],
    )
    .q()?;
    c.execute(
        &format!("DELETE FROM approvals WHERE {doomed}"),
        params![issue, below],
    )
    .q()?;
    c.execute(
        "DELETE FROM approvals WHERE issue = ?1 AND used_by IS NULL AND used_at IS NOT NULL
           AND proof IS NOT ?2
           AND (consumed_through IS NULL
                OR consumed_through < (SELECT max(consumed_through) FROM approvals
                                        WHERE issue = ?1))",
        params![issue, comment],
    )
    .q()?;
    Ok(())
}

/// Whether the cycle of an approval has had its report's end written: `cycle_history`
/// holds a reported row for every cycle the issue ended with a report. This is what makes the row of an
/// easy merge the only one the keeping of a later start holds beyond the base --
/// the row of a merge whose cycle has ended says all the record needs, and the
/// keeping drops the row itself.
///
/// The mark is read from `started_how` and `easy`, the words `cycle-start` stamps
/// on the row it runs on, and not from `started_by`: an approval is a refresh row
/// of the merge whatever the number of the start that ran on it.
///
/// Read against `cycles`, not the end's own row of `cycle_history`: the end of a
/// cycle writes that row and deletes the used approvals in one transaction, so a
/// row the same call inserted would answer this before the delete runs and leave
/// nothing for the read of #1751 to answer `easy` off. The open row of the cycle
/// carries the same attempt and is not touched by the end.
pub const EASY_KEPT: &str = "easy = 1 AND started_how = 'refresh'
     AND NOT EXISTS (SELECT 1 FROM cycle_history h
                       JOIN cycles c ON c.issue = h.issue AND c.attempt = h.attempt
                      WHERE h.issue = approvals.issue
                        AND h.attempt = approvals.started_by AND h.reported = 1)";

/// Whether the start of an approval ran: false for one that ended as `push-fault`,
/// whose sandbox was refused its push before anything of the refresh began. Such a
/// start spends neither a refresh nor the easy merge.
const RAN: &str = "NOT EXISTS (SELECT 1 FROM cycle_history h
                       WHERE h.issue = approvals.issue AND h.status = 'push-fault'
                         AND h.attempt = coalesce(approvals.used_by, approvals.started_by))";

/// The refreshes started on the base above `floor`. The words of each start are
/// the ones it wrote on the approval it ran -- `started_by` and `started_how` -- so a record that ran its refreshes
/// keeps counting them after the keeping has deleted the rows they ran on (#1751).
///
/// A start is an approval the dispatcher took: `cycle-start` names the row it ran on
/// and stamps when it took it, so an approval of neither word is one no start has run
/// -- the approval a refresh is owed, which the dispatcher records before it asks the
/// store anything (#1751). It counts nowhere. Read as a refresh, it would answer the
/// refreshes of a record that ran none as one, and the dispatcher drops a refresh
/// whose record does not say how many there were.
fn refreshes(c: &Connection, issue: i64, floor: i64) -> Result<i64, Fail> {
    c.query_row(
        &format!(
            "SELECT count(*) FROM approvals
         WHERE issue = ?1 AND how = 'refresh'
           AND (used_by IS NOT NULL OR started_by IS NOT NULL)
           AND (CASE WHEN used_by IS NOT NULL THEN used_by ELSE started_by END) > ?2
           AND {RAN}"
        ),
        params![issue, floor],
        |r| r.get::<_, i64>(0),
    )
    .q()
}

/// Whether the one easy merge this approval is owed has been had: 1 when a start on
/// the base above `floor` was a refresh that ran as one (#1031). A refresh row of an
/// older store keeps `easy` 0, which is the right answer for it: what it ran was a
/// full cycle, so no easy merge was spent on it.
///
/// A start is an approval the dispatcher took, which is what `starts` reads too: the
/// row of the refresh a poll is about to start is written before the poll asks, so an
/// approval of neither word is no start and has spent no easy merge. Read as one, the
/// row the poll is about to start would spend the easy merge of the base under itself
/// and the poll would be told its own refresh had already run (#1751).
fn easy_had(c: &Connection, issue: i64, floor: i64) -> Result<bool, Fail> {
    c.query_row(
        &format!(
            "SELECT count(*) > 0 FROM approvals
         WHERE issue = ?1 AND how = 'refresh' AND easy = 1
           AND (used_by IS NOT NULL OR started_by IS NOT NULL)
           AND (CASE WHEN used_by IS NOT NULL THEN used_by ELSE started_by END) > ?2
           AND {RAN}"
        ),
        params![issue, floor],
        |r| r.get::<_, bool>(0),
    )
    .q()
}

/// The last start the record holds: the newest row of `cycle_history` a report
/// wrote, whose `how` is the word the start ran under. A line the store wrote for a
/// start with no report (a refused start, `tehas stop`, a lost cycle, T11.3) is no
/// start here, as before 2.0, when no such line was written. The keeping of a later start deletes the approvals of
/// the starts the base no longer rests on, so the history is the record that says which
/// start ran last; a store of schema 1 has no word for a row, which is no start the
/// rules of an old record can use (#1751).
fn last_start(c: &Connection, issue: i64) -> Result<Option<(i64, String)>, Fail> {
    c.query_row(
        "SELECT attempt, how FROM cycle_history
         WHERE issue = ?1 AND how IS NOT NULL AND reported = 1 ORDER BY seq DESC LIMIT 1",
        [issue],
        |r| {
            Ok((
                r.get(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ))
        },
    )
    .optional()
    .q()
}

/// `approval-current <issue>`: the approval of the issue's latest start. The
/// single call reads it through `verbs::look`; `verbs::look_many` hands it the
/// connection of the batch.
pub(crate) fn current(c: &Connection, issue: i64) -> Result<String, Fail> {
    let unused = approval_json(
        c,
        "issue = ?1 AND used_at IS NULL ORDER BY at DESC",
        [issue],
    )?;
    let cur = approval_json(
        c,
        "issue = ?1 AND used_by IS NOT NULL ORDER BY used_by DESC",
        [issue],
    )?;
    // The last start of the record, read off the history: the keeping of a later
    // start deletes the approval of the one before it, so the history is what says
    // which start ran last and what kind it ran as (#1751).
    let last = last_start(c, issue)?;
    let base = rests_on(c, issue, last.as_ref().map(|(a, _)| *a))?;
    // The counts and the mark of the base are taken over every start the issue ever
    // ran, not over the rows the keeping left: the row of an easy merge that pushed
    // is gone by the time the next poll asks, and a record that forgot it would owe
    // the approval a second easy merge it never spent (#1751).
    let floor = base.as_ref().map_or(0, |b| b.4);
    let refreshes = refreshes(c, issue, floor)?;
    // Whether the base has had its one easy merge, read whether the approvals of the
    // starts still stand or the keeping has deleted them and left the mark behind,
    // which is the read #1751 is for.
    let easy = easy_had(c, issue, floor)?;
    let base = base.map_or(
        "null".to_string(),
        |(at, by, how, sha, used_by, proof, label, used_at, event)| {
            let mut p = vec![
                ("at", j(at)),
                ("by", j(by)),
                ("how", j(how)),
                ("body_sha256", j(sha)),
                ("used_by", j(used_by)),
                ("label", j(label)),
                ("used_at", j(used_at)),
            ];
            if let Some(t) = proof {
                p.push(("proof", j(t)));
            }
            if let Some(t) = event {
                p.push(("event_id", j(t)));
            }
            obj(&p)
        },
    );
    Ok(line(
        "approval-current",
        &[
            ("approval", unused),
            ("current", cur),
            ("rests_on", base),
            ("refreshes", j(refreshes)),
            // Whether the one easy merge of this approval has been had: 1 when
            // a refresh start on it ran as one. The read the dispatcher asks
            // before it starts a second easy merge.
            ("easy", j(easy)),
        ],
    ))
}

/// `approval-view <issue> [--attempt <n>]`: `view_of` of what approval-current
/// answers.
fn view(home: &Path, issue: i64, want: Option<i64>) -> Result<String, Fail> {
    let answer = verbs::parsed(&verbs::look(home, |c| current(c, issue))?)?;
    Ok(line("approval-view", &[("view", view_of(&answer, want)?)]))
}

/// What a reader may take as no retry context: none, or nothing in it. A true
/// is no list of anything.
fn holds_nothing(v: &Value) -> Result<bool, Fail> {
    match v {
        Value::Null | Value::Bool(false) => Ok(true),
        Value::Array(a) => Ok(a.is_empty()),
        Value::Object(o) => Ok(o.is_empty()),
        Value::String(s) => Ok(s.is_empty()),
        Value::Number(n) => Ok(n.as_f64() == Some(0.0)),
        Value::Bool(true) => Err(verbs::damaged("an approval's retry_context is true")),
    }
}

/// The approval of an approval-current answer as the dispatcher wrote
/// `.approved.json`: its inputs, the driver it bound, and for a millwright's or
/// a refresh start the approval it rests on, and for a refresh the refreshes
/// counted on that. A refresh names the person's approval: its own `at` is
/// when the dispatcher decided (D5). With `want`, only the approval that start
/// used.
pub fn view_of(answer: &Value, want: Option<i64>) -> Result<String, Fail> {
    let c = &answer["current"];
    if c.is_null() {
        return Ok("null".to_string());
    }
    if !c.is_object() {
        return Err(verbs::damaged("an approval on record is not an object"));
    }
    if want.is_some_and(|w| c["used_by"].as_i64() != Some(w)) {
        return Ok("null".to_string());
    }
    let none = serde_json::Map::new();
    let input = match verbs::given(&c["input"]) {
        None => &none,
        Some(Value::Object(m)) => m,
        Some(_) => return Err(verbs::damaged("an approval's input is not an object")),
    };
    let at_input = |key: &str| input.get(key).unwrap_or(&Value::Null);
    let base = &answer["rests_on"];
    let base_at = match base.is_null() {
        true => None,
        false => Some(j(verbs::view_time(&base["at"])?)),
    };
    let rests_on = base_at.as_ref().map_or("null".to_string(), |at| {
        let mut p = vec![
            ("at", at.clone()),
            ("by", base["by"].to_string()),
            ("how", base["how"].to_string()),
            ("body_sha256", base["body_sha256"].to_string()),
        ];
        if !base["proof"].is_null() {
            p.push(("proof", base["proof"].to_string()));
        }
        obj(&p)
    });
    let how = match c["how"].as_str() {
        Some(how) => how,
        None => return Err(verbs::damaged("an approval on record has no how")),
    };
    let (at, by) = match (&base_at, how == "refresh") {
        (Some(at), true) => (at.clone(), base["by"].to_string()),
        _ => (j(verbs::view_time(&c["at"])?), c["by"].to_string()),
    };
    let mut p = vec![
        ("at", at),
        ("by", by),
        ("how", j(how)),
        ("body_sha256", c["body_sha256"].to_string()),
        (
            "links",
            verbs::given(at_input("links")).map_or("[]".to_string(), Value::to_string),
        ),
    ];
    if !c["title_sha256"].is_null() {
        p.push(("title_sha256", c["title_sha256"].to_string()));
    }
    if !at_input("driver").is_null() {
        p.push(("driver", at_input("driver").to_string()));
    }
    if !at_input("driver_by").is_null() {
        p.push(("driver_by", at_input("driver_by").to_string()));
    }
    if !at_input(LAST_EDIT).is_null() {
        p.push((LAST_EDIT, at_input(LAST_EDIT).to_string()));
    }
    if !holds_nothing(at_input("retry_context"))? {
        p.push(("retry_context", at_input("retry_context").to_string()));
    }
    // A derived row (the retry of a parked cycle) is no base of its own: the
    // cycle reads the root it points at, as the millwright's and the refresh's
    // read the base they rest on.
    if matches!(how, MILLWRIGHT | "refresh" | "outage-retry") {
        p.push(("rests_on", rests_on));
    }
    if how == "refresh" {
        p.push(("refreshes", answer["refreshes"].to_string()));
        p.push(("refresh_of", at_input("refresh_of").to_string()));
    }
    if !c["proof"].is_null() {
        p.push(("proof", c["proof"].to_string()));
    }
    Ok(obj(&p))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hows `approval-record` takes are the set core's `grammar` owns,
    /// each pair holding the word twice, in the order a refusal prints them.
    #[test]
    fn the_current_hows_are_the_words_of_the_one_owner() {
        let words: Vec<&str> = CURRENT_HOWS
            .iter()
            .map(|(word, alias)| {
                assert_eq!(word, alias);
                *word
            })
            .collect();
        assert_eq!(words, tehas_core::grammar::APPROVAL_HOWS.to_vec());
    }
}
